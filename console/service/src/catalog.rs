//! Verified Linux release metadata, shared by the native supervisor and the
//! offline guest. Hash the actual executable before either world is launched.
//! Sources: StarveJIT v1.2.12 artifact and dst/builds/<build>/build.json.
use camp_core::*;
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{self, Read},
    path::Path,
};

pub const GAME: &str = "bin64/dontstarve_dedicated_server_nullrenderer_x64";
pub const CAMPFIRE_DIR: &str = concat!("campfire-", camp_core::campfire_vm_version!());
pub const CAMPFIRE_LIB: (u64, &str) = (
    1643088,
    "2aa93107393d7f0cc3121230289befff6e64d3dc45401ba698ed0e46a973f2ab",
);
pub const LIBS: [(u64, &str); 2] = [
    (
        2130240,
        "5ada05bcfd600f9ff64aebcd2b855aed9dfc9c4d818211e38ee54e983c617d5d",
    ),
    (
        1297352,
        "01439c681057ec14fc88498c799775e8101d1ad031c0f1027b6d813129ed698d",
    ),
];
const SERVERS: [(&str, u64, &str); 4] = [
    (
        "768999",
        5470496,
        "41e08e03ebc7e14dfb0f14c0460e3ba56fe6e4c9383055db5db7a3c77ae7e5d9",
    ),
    (
        "768736",
        5458208,
        "6069f400f291232bab428e6ef16fcb77684c3c34bf7fe51948a8f337365f5dd1",
    ),
    (
        "768513",
        5458208,
        "54605000b7be85a92d1dea73e027233f44d16c897ab687c3a17927e2d2a685b3",
    ),
    (
        "765779",
        5445856,
        "17fdacd3f5f6601f8a3ba95e0b0324db8d0164fdc8da01f12dc7da7a950eaf67",
    ),
];
pub(crate) fn digest(path: &Path, size: u64) -> io::Result<String> {
    let mut reader = fs::File::open(path)?.take(size + 1);
    let mut hash = Sha256::new();
    if io::copy(&mut reader, &mut hash)? != size {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "文件大小变化，请等更新结束",
        ));
    }
    Ok(format!("{:x}", hash.finalize()))
}
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct Manifest {
    pub version: String,
    pub libs: [(u64, String); 2],
    pub games: Vec<(String, u64, String)>,
}
pub fn built_in() -> Manifest {
    Manifest {
        version: SJ_VERSION.into(),
        libs: LIBS.map(|(size, sha)| (size, sha.into())),
        games: SERVERS
            .into_iter()
            .map(|(id, n, h)| (id.into(), n, h.into()))
            .collect(),
    }
}
pub fn hash(b: &[u8]) -> String {
    format!("{:x}", Sha256::digest(b))
}
pub fn sha(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())
}
pub fn number(s: &str) -> bool {
    (5..=12).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_digit())
}
pub fn ver(s: &str) -> Option<[u32; 3]> {
    let mut parts = s.split('.');
    let mut nums = [0; 3];
    for n in &mut nums {
        let p = parts.next()?;
        if p.is_empty()
            || p.len() > 6
            || !p.bytes().all(|b| b.is_ascii_digit())
            || p.len() > 1 && p.starts_with('0')
        {
            return None;
        }
        *n = p.parse().ok()?;
    }
    parts.next().is_none().then_some(nums)
}
// Updated directories are addressed by the hash of their manifest. Neither
// a file dropped next to a stock install nor a missing pointer can add builds.
pub fn manifest(dir: &Path) -> Result<Manifest, String> {
    let name = dir.file_name().and_then(|n| n.to_str()).unwrap_or_default();
    if name == CAMPFIRE_DIR {
        // Same supported game binaries and unmodified upstream loader.
        // Upstream release selection never extends this compatibility list.
        let mut base = built_in();
        base.libs[1] = (CAMPFIRE_LIB.0, CAMPFIRE_LIB.1.into());
        return Ok(base);
    }
    if name == "engine" || name == format!("starvejit-{SJ_VERSION}") {
        return Ok(built_in());
    }
    if !sha(name) || dir.is_symlink() {
        return Err("引擎版本指针无效，可恢复内置版".into());
    }
    let file = dir.join("manifest.json");
    if file.is_symlink() || !file.is_file() || fs::metadata(&file).map_or(true, |m| m.len() > 65536)
    {
        return Err("引擎清单缺失或损坏".into());
    }
    let bytes = fs::read(file).map_err(|e| e.to_string())?;
    if hash(&bytes) != name {
        return Err("引擎清单摘要不匹配".into());
    }
    let m: Manifest = serde_json::from_slice(&bytes).map_err(|_| "引擎清单格式错误")?;
    if ver(&m.version).is_none()
        || m.games.is_empty()
        || m.games.len() > 24
        || m.games
            .iter()
            .any(|(id, n, h)| !number(id) || *n == 0 || *n > 128 << 20 || !sha(h))
        || m.libs
            .iter()
            .any(|(n, h)| *n < 64 || *n > 32 << 20 || !sha(h))
    {
        return Err("引擎清单内容不完整".into());
    }
    Ok(m)
}
pub fn verify(dir: &Path) -> Result<(), String> {
    if !dir.is_dir() || dir.is_symlink() {
        return Err("缺少 StarveJIT 安装目录，请在引擎页面修复".into());
    }
    for (name, (size, expected)) in SJ_LIBS.into_iter().zip(manifest(dir)?.libs) {
        let p = dir.join(name);
        if p.is_symlink()
            || !p.is_file()
            || digest(&p, size).as_deref().ok() != Some(expected.as_str())
        {
            return Err(format!("{name} 缺失或校验不符，请停服后恢复或切换版本"));
        }
    }
    Ok(())
}
#[cfg(unix)]
pub fn reported(root: &Path) -> String {
    fs::read_to_string(root.join("version.txt"))
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty() && s.len() <= 16 && s.bytes().all(|c| c.is_ascii_digit()))
        .unwrap_or_default()
}
#[cfg(unix)]
pub fn identify(root: &Path, dir: &Path) -> Result<String, String> {
    compatible(root, &manifest(dir)?)
}
#[cfg(unix)]
pub fn compatible(root: &Path, manifest: &Manifest) -> Result<String, String> {
    compatible_snapshot(root, manifest, &mut None)
}
#[cfg(unix)]
pub(super) fn compatible_snapshot(
    root: &Path,
    manifest: &Manifest,
    snapshot: &mut Option<(u64, String)>,
) -> Result<String, String> {
    let p = root.join(GAME);
    let meta = fs::metadata(&p).map_err(|_| "请先安装官方 Linux x64 专服")?;
    let size = meta.len();
    if meta.is_file() && manifest.games.iter().any(|s| s.1 == size) {
        if snapshot.as_ref().is_none_or(|(n, _)| *n != size) {
            let sha = digest(&p, size).map_err(|e| format!("读取专服失败 · {e}"))?;
            *snapshot = Some((size, sha));
        }
        if let Some(row) = manifest
            .games
            .iter()
            .find(|s| s.1 == size && snapshot.as_ref().is_some_and(|(_, sha)| &s.2 == sha))
        {
            return Ok(row.0.clone());
        }
    }
    let build = reported(root);
    let version = if build.is_empty() { "未知" } else { &build };
    Err(format!(
        "专服 {version} 与 StarveJIT {} 的已知程序摘要不匹配。请检查新版或切回官方原版。",
        manifest.version
    ))
}
#[cfg(unix)]
pub fn loader_path(dir: &Path) -> Result<(), String> {
    use std::os::unix::ffi::OsStrExt;
    if !dir.is_absolute()
        || dir
            .as_os_str()
            .as_bytes()
            .iter()
            .any(|v| *v == b':' || v.is_ascii_whitespace())
    {
        return Err("StarveJIT 的安装路径不能包含空白或冒号，请用 --data 指定其他目录".into());
    }
    Ok(())
}
