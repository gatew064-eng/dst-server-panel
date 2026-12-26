//! Metadata-only Lua 5.1 interpreter. Isolated from both the game VM and the
//! HTTP server. A killed interpreter can never unwind through either process.
use camp_core::{workshop_id, ModOption, ModSheet};
use mlua::{ChunkMode, HookTriggers, Lua, LuaOptions, StdLib, Table, Value as L, VmState};
use serde_json::Value;
use std::{
    cell::Cell,
    collections::{BTreeMap, BTreeSet},
    io::{Read, Write},
    process::{Command, Stdio},
    rc::Rc,
    time::{Duration, Instant},
};
#[derive(serde::Serialize, serde::Deserialize)]
pub struct Input {
    pub id: String,
    pub locale: String,
    pub code: Rc<String>,
    pub modules: BTreeMap<String, Rc<String>>,
}

impl Input {
    // Resolve a bounded set of literal Lua imports on the trusted side.
    // The worker never receives a directory handle or a path to the game.
    pub fn collect(&mut self, read: impl Fn(&str) -> Option<String>) {
        let mut bytes = self.code.len();
        let mut seen = BTreeSet::new();
        let mut queue = vec![self.code.clone()];
        while let Some(code) = queue.pop() {
            for call in ["modimport", "require", "dofile"] {
                for (start, _) in code.match_indices(call).take(64) {
                    let t = code[start + call.len()..].trim_start();
                    let t = t.strip_prefix('(').unwrap_or(t).trim_start();
                    let Some(q) = t.chars().next().filter(|c| matches!(c, '\'' | '"')) else {
                        continue;
                    };
                    let Some((id, _)) = t[1..].split_once(q) else {
                        continue;
                    };
                    if id.is_empty()
                        || id.len() > 126
                        || id.contains("..")
                        || id.starts_with('/')
                        || !id
                            .bytes()
                            .all(|b| b.is_ascii_alphanumeric() || b"_./-".contains(&b))
                        || !seen.insert(id.to_owned())
                    {
                        continue;
                    }
                    if seen.len() > 20 || self.modules.len() >= 12 || bytes >= 2 << 20 {
                        return;
                    }
                    let stem = id.strip_suffix(".lua").unwrap_or(id).replace('.', "/");
                    if stem.split('/').any(|p| {
                        p.is_empty() || matches!(p, "modmain" | "modworldgenmain" | "modinfo")
                    }) {
                        continue;
                    }
                    let path = format!("{stem}.lua");
                    let data = read(&path).or_else(|| {
                        if call == "require" {
                            read(&format!("scripts/{path}"))
                        } else {
                            None
                        }
                    });
                    if let Some(s) = data {
                        if bytes + s.len() > 2 << 20 {
                            continue;
                        }
                        bytes += s.len();
                        let s = Rc::new(s);
                        queue.push(s.clone());
                        self.modules.insert(id.into(), s);
                    }
                }
            }
        }
    }
}
const IN: u64 = 6 << 20;
const OUT: u64 = 2 << 20;
pub fn inspect(payload: Vec<u8>) -> Option<ModSheet> {
    if payload.len() > IN as usize {
        return None;
    }
    let mut cmd = Command::new(std::env::current_exe().ok()?);
    cmd.arg("--read-mod-options")
        .env_clear()
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
        if let Some(w) = std::env::var_os("SystemRoot") {
            cmd.env("SystemRoot", w);
        }
    }
    let mut child = cmd.spawn().ok()?;
    let mut stdin = child.stdin.take()?;
    let mut stdout = child.stdout.take()?.take(OUT + 1);
    // Drain concurrently so a large schema cannot block on the pipe.
    let io = std::thread::Builder::new()
        .name("camp-option-pipe".into())
        .spawn(move || {
            stdin.write_all(&payload).ok()?;
            drop(payload);
            drop(stdin);
            let mut out = vec![];
            stdout.read_to_end(&mut out).ok()?;
            if out.len() > OUT as usize {
                return None;
            }
            serde_json::from_slice::<ModSheet>(&out).ok()
        });
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(exit)) => {
                let out = io.ok()?.join().ok()?;
                return if exit.success() { out } else { None };
            }
            Ok(None) if io.is_ok() && start.elapsed() < Duration::from_millis(1800) => {
                std::thread::sleep(Duration::from_millis(12))
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                if let Ok(io) = io {
                    let _ = io.join();
                }
                return None;
            }
        }
    }
}
#[cfg(target_os = "linux")]
fn limits() -> bool {
    unsafe {
        libc::setpriority(libc::PRIO_PROCESS, 0, 10);
        if libc::prctl(libc::PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0) != 0 {
            return false;
        }
        libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL);
        for (kind, max) in [
            (libc::RLIMIT_CORE, 0),
            (libc::RLIMIT_CPU, 1),
            (libc::RLIMIT_FSIZE, 0),
            (libc::RLIMIT_NOFILE, 3),
            (libc::RLIMIT_AS, 144 << 20),
        ] {
            let cap = libc::rlimit {
                rlim_cur: max,
                rlim_max: max,
            };
            if libc::setrlimit(kind, &cap) != 0 {
                return false;
            }
        }
    }
    true
}
pub fn worker() -> bool {
    #[cfg(target_os = "linux")]
    if !limits() {
        return false;
    }
    let mut bytes = vec![];
    if std::io::stdin()
        .take(IN + 1)
        .read_to_end(&mut bytes)
        .is_err()
        || bytes.len() > IN as usize
    {
        return false;
    }
    let Ok(input) = serde_json::from_slice::<Input>(&bytes) else {
        return false;
    };
    drop(bytes);
    if !workshop_id(&input.id) || input.modules.len() > 12 {
        return false;
    }
    let Ok(sheet) = run(input) else { return false };
    let Ok(buf) = serde_json::to_vec(&sheet) else {
        return false;
    };
    buf.len() <= OUT as usize && std::io::stdout().write_all(&buf).is_ok()
}
fn rows(t: &Table, max: usize) -> Vec<Table> {
    let mut list = t
        .clone()
        .pairs::<L, L>()
        .take(max * 3)
        .filter_map(|pair| {
            let (k, L::Table(v)) = pair.ok()? else {
                return None;
            };
            let L::Integer(key) = k else { return None };
            (key >= 0).then_some((key, v))
        })
        .collect::<Vec<_>>();
    list.sort_unstable_by_key(|p| p.0);
    list.into_iter().take(max).map(|(_, v)| v).collect()
}
fn lang(t: &Table, locale: &str) -> Option<mlua::String> {
    let keys = match locale {
        "zh" => ["zh", "zhr", "chs", "zh_cn", "ch", "zht", "en"],
        "zht" => ["zht", "cht", "zh_tw", "zh", "zhr", "ch", "en"],
        _ => ["en", "english", "EN", "zh", "zht", "zhr", "ch"],
    };
    keys.iter().find_map(|k| t.raw_get::<mlua::String>(*k).ok())
}
fn label(t: &Table, key: &str, locale: &str, max: usize) -> String {
    let v = match t.raw_get::<L>(key) {
        Ok(L::String(v)) => Some(v),
        Ok(L::Table(v)) => lang(&v, locale),
        _ => None,
    };
    v.map_or_else(String::new, |s| {
        s.to_string_lossy()
            .trim()
            .chars()
            .filter(|c| !c.is_control())
            .take(max)
            .collect()
    })
}
fn datum(v: L, depth: usize, budget: &mut usize) -> Option<Value> {
    if *budget == 0 || depth > 4 {
        return None;
    }
    *budget -= 1;
    match v {
        L::Boolean(b) => Some(b.into()),
        L::Integer(n) => Some(n.into()),
        L::Number(n) if n.is_finite() => Some(n.into()),
        L::String(s) if s.as_bytes().len() <= 1024 => Some(s.to_str().ok()?.to_string().into()),
        L::Table(t) => {
            let mut obj = serde_json::Map::new();
            let mut arr = BTreeMap::new();
            for entry in t.pairs::<L, L>() {
                let (k, v) = entry.ok()?;
                let value = datum(v, depth + 1, budget)?;
                match k {
                    L::String(k) if k.as_bytes().len() <= 160 => {
                        obj.insert(k.to_str().ok()?.to_string(), value);
                    }
                    L::Integer(k) if k > 0 => {
                        arr.insert(k, value);
                    }
                    _ => return None,
                }
            }
            if arr.is_empty() {
                Some(Value::Object(obj))
            } else if obj.is_empty() && arr.keys().last() == Some(&(arr.len() as i64)) {
                Some(Value::Array(arr.into_values().collect()))
            } else {
                None
            }
        }
        _ => None,
    }
}
// Some modinfo tables supply a thunk for the table or for each choice
// list or default. Calls share the original instruction, heap and wall budgets.
// Never pretend that a live game registry exists for these callbacks.
fn field_value(t: &Table, name: &str) -> mlua::Result<L> {
    match t.raw_get::<L>(name)? {
        L::Function(f) => f.call::<L>(()),
        value => Ok(value),
    }
}
fn string_array(value: &Value) -> Option<Vec<String>> {
    let array = value.as_array()?;
    if array.len() > 255 {
        return None;
    }
    array
        .iter()
        .map(|v| {
            v.as_str()
                .filter(|t| !t.is_empty() && t.trim() == *t && !t.contains(['\n', '\r']))
                .map(str::to_owned)
        })
        .collect()
}
fn run(input: Input) -> mlua::Result<ModSheet> {
    let lua = Lua::new_with(
        StdLib::MATH | StdLib::STRING | StdLib::TABLE,
        LuaOptions::default(),
    )?;
    lua.set_memory_limit(24 << 20)?;
    let remaining = Cell::new(6000usize);
    lua.set_hook(
        HookTriggers::new().every_nth_instruction(1000),
        move |_, _| {
            let n = remaining.get();
            if n == 0 {
                return Err(mlua::Error::runtime("configuration instruction limit"));
            }
            remaining.set(n - 1);
            Ok(VmState::Continue)
        },
    )?;
    let base = lua.globals();
    let env = lua.create_table()?;
    for key in [
        "assert",
        "error",
        "type",
        "select",
        "next",
        "pairs",
        "ipairs",
        "unpack",
        "tostring",
        "tonumber",
        "rawequal",
        "rawget",
        "rawset",
        "setmetatable",
        "getmetatable",
        "pcall",
        "xpcall",
        "math",
        "string",
        "table",
        "_VERSION",
    ] {
        env.raw_set(key, base.raw_get::<L>(key)?)?;
    }
    env.raw_get::<Table>("string")?.raw_set("dump", L::Nil)?;
    env.raw_set("_G", env.clone())?;
    env.raw_set("GLOBAL", env.clone())?;
    env.raw_set("env", env.clone())?;
    env.raw_set("locale", input.locale.clone())?;
    env.raw_set("folder_name", format!("workshop-{}", input.id))?;
    // Neither the standard module loader nor IO, bytecode, the registry,
    // Lua debug interfaces or process/environment APIs are in this environment.
    let modules = lua.create_table()?;
    for (key, src) in input.modules {
        let f = lua
            .load(src.trim_start_matches('\u{feff}'))
            .set_mode(ChunkMode::Text)
            .set_environment(env.clone())
            .into_function();
        if let Ok(f) = f {
            modules.raw_set(key, f)?
        }
    }
    env.raw_set("__files", modules)?;
    lua.load(r#"
        local files, loaded = __files, {}
        __files=nil
        local function import(name)
            local f=files[name]
            if not f then error("unavailable metadata module") end
            return f(name)
        end
        function require(name)
            if loaded[name]==nil then
                loaded[name]=true
                local value=import(name)
                if value~=nil then loaded[name]=value end
            end
            return loaded[name]
        end
        modimport, dofile = import, import
        function print(...) end
        modname=folder_name
        function ChooseTranslationTable(t,key)
            if type(t)~="table" then return t end
            local selected=t[locale] or (locale=="zh" and (t.zhr or t.chs or t.zh_cn or t.ch or t.zht))
                or (locale=="zht" and (t.cht or t.zh_tw or t.zh)) or t.en or t.EN or t.zh or t[1]
            if key~=nil and type(selected)=="table" then return selected[key] end
            return selected
        end
        function IsDLCEnabled() return false end
        function IsDedicated() return true end
        function GetModConfigData() return nil end
        LanguageTranslator={defaultlang=locale}
        TheNet={GetLanguageCode=function() return locale end, GetIsServer=IsDedicated, IsDedicated=IsDedicated}
        table.unpack=unpack
        function table.contains(t, v) for _,x in pairs(t) do if x==v then return true end end return false end
        function table.count(t) local n=0 for _ in pairs(t) do n=n+1 end return n end
    "#).set_mode(ChunkMode::Text).set_environment(env.clone()).exec()?;
    let code = input.code.trim_start_matches('\u{feff}');
    let result = lua
        .load(code)
        .set_name("modinfo.lua")
        .set_environment(env.clone())
        .set_mode(ChunkMode::Text)
        .eval::<L>();
    let mut partial = result.is_err();
    let locale = &input.locale;
    let mut sources = vec![env.clone()];
    if let Ok(L::Table(t)) = result {
        sources.push(t)
    }
    let mut sheet = ModSheet::default();
    let mut seen = BTreeSet::new();
    let mut limit = 12000usize;
    let mut deferred = 0usize;
    for src in sources {
        for field in ["configuration_options", "complex_configuration_options"] {
            let list = match field_value(&src, field) {
                Ok(L::Table(t)) => t,
                Ok(L::Nil) => continue,
                _ => {
                    partial = true;
                    continue;
                }
            };
            let mut group = String::new();
            for item in rows(&list, 640) {
                if sheet.options.len() >= 500 || limit == 0 {
                    partial = true;
                    break;
                }
                let key = label(&item, "name", locale, 161);
                let title = label(&item, "label", locale, 128);
                if key.is_empty() || key.trim().is_empty() {
                    if !title.is_empty() {
                        group = title;
                    }
                    continue;
                }
                if key.len() > 160 || seen.contains(&key) {
                    continue;
                }
                let mut incomplete = false;
                let options = field_value(&item, "options");
                let mut choices = vec![];
                let choices_src = match options {
                    Ok(L::Table(t)) => rows(&t, 512),
                    Ok(L::Nil) => vec![],
                    _ => {
                        incomplete = true;
                        vec![]
                    }
                };
                // A common DST convention encodes a section heading as a
                // single empty choice with data/default zero. It is not a setting.
                if choices_src.len() == 1
                    && label(&choices_src[0], "description", locale, 160).is_empty()
                    && match choices_src[0].raw_get::<L>("data")? {
                        L::Integer(0) | L::Nil => true,
                        L::String(x) => x.as_bytes().is_empty(),
                        _ => false,
                    }
                {
                    group = if title.is_empty() { key } else { title };
                    continue;
                }
                for row in choices_src {
                    let Some(v) = datum(row.raw_get::<L>("data")?, 0, &mut limit) else {
                        continue;
                    };
                    let desc = label(&row, "description", locale, 160);
                    let desc = if desc.is_empty() {
                        match &v {
                            Value::String(t) => t.chars().take(100).collect(),
                            _ => v.to_string().chars().take(100).collect(),
                        }
                    } else {
                        desc
                    };
                    choices.push((desc, v));
                }
                let def = match field_value(&item, "default") {
                    Ok(v) => datum(v, 0, &mut limit),
                    Err(_) => {
                        incomplete = true;
                        None
                    }
                };
                let list_defaults = if choices.iter().any(|(_, v)| Some(v) == def.as_ref()) {
                    None
                } else {
                    def.as_ref().and_then(string_array)
                };
                if incomplete {
                    deferred += 1
                }
                if choices.is_empty() && list_defaults.is_none() {
                    continue;
                }
                if incomplete && list_defaults.is_none() && def.is_none() {
                    partial = true
                }

                let default = choices
                    .iter()
                    .find(|(_, v)| Some(v) == def.as_ref())
                    .map(|c| c.0.clone())
                    .unwrap_or_default();
                seen.insert(key.clone());
                let title = if title.is_empty() { key.clone() } else { title };
                sheet.options.push(ModOption {
                    key,
                    title,
                    choices,
                    default,
                    list_defaults,
                    incomplete,
                    group: group.clone(),
                    help: label(&item, "hover", locale, 320),
                });
            }
        }
    }
    sheet.source = (if partial {
        "partial"
    } else if sheet.options.is_empty() {
        "empty"
    } else {
        "dynamic"
    })
    .into();
    if partial {
        sheet.note = "脚本需要额外游戏环境或超过解析限制，以下仅显示已识别项。".into()
    } else if deferred > 0 {
        sheet.note=format!("{deferred} 项回调依赖游戏环境或未能执行。可编辑已读出的默认列表，缺失的值不会自动写入。");
    } else if sheet.options.is_empty() {
        sheet.note = "模组未提供可选参数，可沿用默认值或手动添加。".into()
    }
    Ok(sheet)
}
