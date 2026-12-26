//! Resolve and cache installed metadata. Lua runs only in the restricted helper process.
use super::{Any, Layout};
use camp_core::{literal, workshop_id, ModOption};
use std::{
    fs::File,
    io::{Read, Seek, SeekFrom},
    path::Path,
};
const LIMIT: usize = 1024 * 1024;
fn text(data: Vec<u8>) -> Option<String> {
    String::from_utf8(data).ok()
}
fn file(path: &Path) -> Option<String> {
    if !path.is_file() || path.is_symlink() || path.metadata().ok()?.len() > LIMIT as u64 {
        return None;
    }
    let mut buf = Vec::new();
    File::open(path)
        .ok()?
        .take(LIMIT as u64)
        .read_to_end(&mut buf)
        .ok()?;
    text(buf)
}
// The bundled local archive is an uncompressed, read-only USTAR drive.
// Seek over the assets and take only the selected modinfo.lua.
fn archive(path: &Path, id: &str, name: &str) -> Option<String> {
    let mut f = File::open(path).ok()?;
    let target = format!("{id}/{name}");
    let len = f.metadata().ok()?.len();
    let mut pos = 0;
    let mut header = [0u8; 512];
    for _ in 0..50000 {
        if pos + 512 > len {
            return None;
        }
        f.seek(SeekFrom::Start(pos)).ok()?;
        f.read_exact(&mut header).ok()?;
        if header[0] == 0 {
            return None;
        }
        let key = &header[..header[..100].iter().position(|&b| b == 0).unwrap_or(100)];
        let size = u64::from_str_radix(
            std::str::from_utf8(&header[124..136])
                .ok()?
                .trim_matches(['\0', ' ']),
            8,
        )
        .ok()?;
        if key == target.as_bytes() && matches!(header[156], 0 | b'0') {
            if size > LIMIT as u64 {
                return None;
            }
            let mut data = vec![0; size as usize];
            f.read_exact(&mut data).ok()?;
            return text(data);
        }
        pos += 512 + size.div_ceil(512) * 512;
    }
    None
}
fn value(s: &str) -> Option<serde_json::Value> {
    let raw = s.trim();
    if let Ok(v) = literal(raw) {
        return Some(v);
    }
    // Some mods contain a local language selector. Only accept its literal
    // display strings; never evaluate a variable, condition or function.
    let (_, choices) = raw.split_once(" and ")?;
    let (a, b) = choices.split_once(" or ")?;
    let (x, y) = (literal(a.trim()).ok()?, literal(b.trim()).ok()?);
    let second = y.as_str()?;
    if second
        .chars()
        .any(|c| ('\u{4e00}'..='\u{9fff}').contains(&c))
    {
        Some(y)
    } else if x.is_string() {
        Some(x)
    } else {
        None
    }
}
fn display(s: &str) -> Option<String> {
    value(s).and_then(|v| v.as_str().map(|s| s.chars().take(100).collect()))
}
// Token boundaries prevent braces in comments or strings turning into options.
fn skip(s: &[u8], at: usize) -> Option<usize> {
    let q = s[at];
    if q == b'\'' || q == b'"' {
        let mut i = at + 1;
        while i < s.len() {
            if s[i] == q {
                return Some(i + 1);
            }
            if s[i] == b'\\' {
                i += 1
            }
            i += 1;
        }
        return Some(s.len());
    }
    let comment = s[at..].starts_with(b"--");
    let i = if comment { at + 2 } else { at };
    if s[i..].starts_with(b"[[") {
        return Some(
            s[i + 2..]
                .windows(2)
                .position(|w| w == b"]]")
                .map(|x| i + 4 + x)
                .unwrap_or(s.len()),
        );
    }
    if comment {
        return Some(
            s[i..]
                .iter()
                .position(|x| *x == b'\n')
                .map(|x| i + x)
                .unwrap_or(s.len()),
        );
    }
    None
}
fn table(body: &str) -> Vec<&str> {
    let mut res = vec![];
    let s = body.as_bytes();
    if s.first() != Some(&b'{') {
        return res;
    }
    let mut i = 1;
    let mut start = 1;
    let mut depth = 0;
    while i < s.len() && res.len() < 500 {
        if let Some(j) = skip(s, i) {
            if s[i..].starts_with(b"--") && body[start..i].trim().is_empty() {
                start = j
            }
            i = j;
            continue;
        }
        match s[i] {
            b'{' | b'(' | b'[' => depth += 1,
            b'}' | b',' | b';' if depth == 0 => {
                let field = body[start..i].trim();
                if !field.is_empty() {
                    res.push(field)
                }
                if s[i] == b'}' {
                    break;
                }
                start = i + 1;
            }
            b'}' | b')' | b']' => {
                if depth == 0 {
                    break;
                }
                depth -= 1;
            }
            _ => {}
        }
        i += 1;
    }
    res
}
fn prop<'a>(row: &[&'a str], key: &str) -> Option<&'a str> {
    row.iter()
        .filter_map(|f| f.split_once('='))
        .find(|p| p.0.trim() == key)
        .map(|p| p.1.trim())
}
fn parse(data: &str) -> Vec<ModOption> {
    let Some(table_src) = data
        .match_indices("configuration_options")
        .find_map(|(i, k)| {
            if !data[..i]
                .rsplit_once('\n')
                .map(|(_, tail)| tail)
                .unwrap_or(&data[..i])
                .trim()
                .is_empty()
            {
                return None;
            }
            let rhs = data[i + k.len()..]
                .trim_start()
                .strip_prefix('=')?
                .trim_start();
            rhs.starts_with('{').then_some(rhs)
        })
    else {
        return vec![];
    };
    let mut result = Vec::new();
    for item in table(table_src) {
        let props = table(item);
        let Some(key) = prop(&props, "name")
            .and_then(display)
            .filter(|s| !s.is_empty() && s.len() <= 160)
        else {
            continue;
        };
        if result.iter().any(|p: &ModOption| p.key == key) {
            continue;
        }
        let title = prop(&props, "label")
            .and_then(display)
            .unwrap_or_else(|| key.clone());
        let Some(choices) = prop(&props, "options") else {
            continue;
        };
        let mut opts = vec![];
        for choice in table(choices).into_iter().take(80) {
            let fields = table(choice);
            let Some(data) = prop(&fields, "data")
                .and_then(|v| literal(v).ok())
                .filter(|v| {
                    v.is_boolean() || v.is_number() || v.as_str().is_some_and(|s| s.len() <= 200)
                })
            else {
                continue;
            };
            let desc = prop(&fields, "description")
                .and_then(display)
                .unwrap_or_else(|| data.to_string());
            opts.push((desc, data));
        }
        if opts.is_empty() {
            continue;
        }
        let default = prop(&props, "default")
            .and_then(|v| literal(v).ok())
            .and_then(|d| {
                opts.iter()
                    .find(|(_, v)| *v == d)
                    .map(|(label, _)| label.clone())
            })
            .unwrap_or_default();
        result.push(ModOption {
            key,
            title,
            choices: opts,
            default,
            ..Default::default()
        });
        if result.len() == 120 {
            break;
        }
    }
    result
}

// Resolve only source belonging to this installed mod. No arbitrary paths are
// accepted by the HTTP API or the metadata worker.
fn source(layout: &Layout, id: &str, relative: &str) -> Option<String> {
    if cfg!(windows) {
        return archive(&layout.vm.join("mods.tar"), id, relative);
    }
    [
        layout.game.join(format!("mods/workshop-{id}")),
        layout.root.join(format!("ugc/content/322330/{id}")),
        layout
            .root
            .join(format!("ugc/steamapps/workshop/content/322330/{id}")),
        layout.root.join(format!("ugc/322330/{id}")),
        layout
            .game
            .join(format!("steamapps/workshop/content/322330/{id}")),
    ]
    .into_iter()
    .find_map(|root| {
        if root.is_symlink() || !root.join("modinfo.lua").is_file() {
            return None;
        }
        let mut p = root;
        for part in relative.split('/') {
            p.push(part);
            if p.is_symlink() {
                return None;
            }
        }
        file(&p)
    })
}
pub fn options(layout: &Layout, id: &str, locale: &str) -> Any<camp_core::ModSheet> {
    use crate::options_vm::{self, Input};
    use crate::storage;
    use camp_core::ModSheet;
    use sha2::{Digest, Sha256};
    use std::sync::Mutex;
    static GATE: Mutex<()> = Mutex::new(());
    if !workshop_id(id) {
        return Err("模组编号无效".into());
    }
    let _lock = GATE
        .try_lock()
        .map_err(|_| "正在读取另一个模组，请稍后再试")?;
    let Some(code) = source(layout, id, "modinfo.lua") else {
        return Ok(ModSheet {
            source: "missing".into(),
            note: "未找到已安装的模组。下载后重新打开配置即可识别选项。".into(),
            ..Default::default()
        });
    };
    let mut payload = Input {
        id: id.into(),
        locale: match locale {
            "en" => "en",
            "zht" => "zht",
            _ => "zh",
        }
        .into(),
        code: code.into(),
        modules: Default::default(),
    };
    payload.collect(|name| source(layout, id, name));
    // Hash the same bytes as the worker protocol, without keeping a second
    // encoded copy in memory when this schema is already on disk.
    let mut digest = Sha256::new();
    serde_json::to_writer(&mut digest, &payload)?;
    let hash = format!("{}-3-{:x}", env!("CARGO_PKG_VERSION"), digest.finalize());
    let root = layout.root.join("option-cache-v12");
    let path = root.join(format!("{id}-{}.json", payload.locale));
    if !root.is_symlink()
        && !path.is_symlink()
        && path
            .metadata()
            .is_ok_and(|f| f.is_file() && f.len() <= 2 << 20)
    {
        if let Some((stamp, mut sheet)) = std::fs::read(&path)
            .ok()
            .and_then(|v| serde_json::from_slice::<(String, ModSheet)>(&v).ok())
        {
            if stamp == hash {
                sheet.cached = true;
                return Ok(sheet);
            }
        }
    }
    let bytes = serde_json::to_vec(&payload)?;
    drop(payload.modules);
    let extracted = options_vm::inspect(bytes);
    let mut sheet = extracted.unwrap_or_else(|| ModSheet {
        source: "fallback".into(),
        note: "动态解析超时或受限，已尝试读取静态配置。".into(),
        ..Default::default()
    });
    if sheet.source != "dynamic" {
        let mut static_count = 0;
        let mut known: std::collections::BTreeSet<_> =
            sheet.options.iter().map(|v| v.key.clone()).collect();
        for item in parse(&payload.code) {
            if known.insert(item.key.clone()) {
                sheet.options.push(item);
                static_count += 1;
            }
        }
        if static_count > 0 {
            sheet.source = "static".into();
            sheet.note = "部分脚本无法在隔离环境下运行，已合并可识别的静态选项。".into();
        }
    }
    if matches!(sheet.source.as_str(), "dynamic" | "empty") && !root.is_symlink() {
        if let Ok(buf) = serde_json::to_vec(&(hash, &sheet)) {
            if buf.len() < 2 << 20 {
                let _ = storage::store(&path, &buf);
            }
        }
    }
    Ok(sheet)
}
