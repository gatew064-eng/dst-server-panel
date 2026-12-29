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
pub const MEMORY_DIR: &str = concat!("campfire-", camp_core::campfire_memory_version!());
pub const SIMULATION_DIR: &str = concat!("campfire-", camp_core::campfire_simulation_version!());
pub const SIMULATION_LIB: (u64, &str) = (
    1777464,
    "f9df71d62209626e8d414338c2bb5312f02f091262a8a7ead2cf3b03382600b1",
);
pub const SIMULATION_LOADER: (u64, &str) = (
    2334160,
    "edd058d76df18a9b76653a5b56d4bc5b078a83c246095a8fd68cb3c38cb3b4b5",
);
pub const QUERY_DIR: &str = concat!("campfire-", camp_core::campfire_query_version!());
pub const QUERY_LIB: (u64, &str) = (
    1_779_608,
    "d294aafe73c4a22119630d895b4eb22d73f5e90316c979c944a647e546957ea2",
);
pub const QUERY_LOADER: (u64, &str) = (
    2_352_432,
    "21055b60cb69c1fd17c6346e9323481dfa05e967f37ebafce55c6352f420dfea",
);
pub const SCENE_DIR: &str = concat!("campfire-", camp_core::campfire_scene_version!());
pub const SCENE_LIB: (u64, &str) = (
    1_791_384,
    "b7de8b69f05c5c69015d86c088c0a6015208a91f08b2c97663f2f689228f4c15",
);
pub const SCENE_LOADER: (u64, &str) = (
    2_379_272,
    "dfb0a0e49e83d1a28de06db022670ab8e4bd8b8a068c366542620fc404e0de7d",
);
pub const MOTION_DIR: &str = concat!("campfire-", camp_core::campfire_motion_version!());
pub const MOTION_LIB: (u64, &str) = (
    1_794_568,
    "a5a326fce5d5e4b63a7d14ed37698af88517e98c0f0643650a527cada71f354c",
);
pub const MOTION_LOADER: (u64, &str) = (
    2_388_112,
    "061a9088468a69150e32b0f99dffe2a69a3f0a558367b9a4caf28421c95abca7",
);
pub const HUNT_DIR: &str = concat!("campfire-", camp_core::campfire_hunt_version!());
pub const HUNT_LIB: (u64, &str) = (
    1_797_272,
    "85ce2785953899afd6a30887490e3220824c02b714d6a410a1b491de2af0b67e",
);
pub const HUNT_LOADER: (u64, &str) = (
    2_428_336,
    "77ddf1d5abcaba2894f986fa4c9366a3fbfcf30a4e92b45ab1e456a34044d16d",
);
pub const FLOW_DIR: &str = concat!("campfire-", camp_core::campfire_flow_version!());
pub const FLOW_LIB: (u64, &str) = (
    1_795_144,
    "f1ea41a61075b88ba4e71486e85c0189b637211e2d8f5d00d4c9d213ff85f2a8",
);
pub const FLOW_LOADER: (u64, &str) = (
    2_435_552,
    "1e7dfee151547e15f571141011eaf958ffac268857f4d436d644707a005cb9f5",
);
pub const DELTA_DIR: &str = concat!("campfire-", camp_core::campfire_delta_version!());
pub const DELTA_LIB: (u64, &str) = (
    1_796_232,
    "a9b8363dbc63e5881e28ed05f4389c7db9ee68c7fad16770326c89399b42a50a",
);
pub const DELTA_LOADER: (u64, &str) = (
    2_448_448,
    "65b5ff593a69ac9d4bb1c5ab7c81ed65b820a33bcc9c78427fa00c3d0d0aec6e",
);
pub const CYCLE_DIR: &str = concat!("campfire-", camp_core::campfire_cycle_version!());
pub const CYCLE_LIB: (u64, &str) = (
    1_800_832,
    "46f138dbba91c557de6cb73474c7597a1bcdeda767b4281fe4b67f4587b99a62",
);
pub const CYCLE_LOADER: (u64, &str) = (
    2_455_456,
    "2e5102484e9bb03673549697433858c0ede02c0ce2069a377804457937b9b489",
);
pub const PULSE_DIR: &str = concat!("campfire-", camp_core::campfire_pulse_version!());
pub const PULSE_LIB: (u64, &str) = (
    1_824_352,
    "1d00100a24f08d04a067a0be0567740781e85c5c06500dd4972458da7d820989",
);
pub const PULSE_LOADER: (u64, &str) = (
    2_461_152,
    "75369755e16f2620150f3494091112b8694699e346c552ce6c8897ccfb898322",
);
pub const RANGE_DIR: &str = concat!("campfire-", camp_core::campfire_range_version!());
pub const RANGE_LIB: (u64, &str) = (
    1_824_352,
    "1d00100a24f08d04a067a0be0567740781e85c5c06500dd4972458da7d820989",
);
pub const RANGE_LOADER: (u64, &str) = (
    2_489_216,
    "8e44de89f055d6c160f2a528febcfac0762bac7b3a61ef748fbb8a7b7046335b",
);
pub const TIMER_DIR: &str = concat!("campfire-", camp_core::campfire_timer_version!());
pub const TIMER_LIB: (u64, &str) = (
    1_843_904,
    "a906c98cfa04e29f090286fc9f882da5bbd34786e784ffb555555d08592757a4",
);
pub const TIMER_LOADER: (u64, &str) = (
    2_489_216,
    "8e44de89f055d6c160f2a528febcfac0762bac7b3a61ef748fbb8a7b7046335b",
);
pub const NURSERY_DIR: &str = concat!("campfire-", camp_core::campfire_nursery_version!());
pub const NURSERY_LIB: (u64, &str) = (
    1_846_672,
    "de011819f84c4c1de9d8f46d4713d0c4b41cc7c022e78ab77d6aa3ba8537e053",
);
pub const NURSERY_LOADER: (u64, &str) = (
    2_492_480,
    "cf275ae2840cd64ac1eb9a31a6426979b77d676a6feb391379acd63d7059b70a",
);
pub const BRIDGE_DIR: &str = concat!("campfire-", camp_core::campfire_bridge_version!());
pub const BRIDGE_LIB: (u64, &str) = (
    1_854_816,
    "d68dee7bd7c5c82d88310aac8751c574d9e7a5ded5cec9bbaca7f80362dc61ea",
);
pub const BRIDGE_LOADER: (u64, &str) = (
    2_492_480,
    "cf275ae2840cd64ac1eb9a31a6426979b77d676a6feb391379acd63d7059b70a",
);
pub const RELEASE320_DIR: &str = concat!("campfire-", camp_core::campfire_release320_version!());
pub const RELEASE320_LIB: (u64, &str) = (
    1_856_352,
    "000b1051dd33d40b1d294eb475989a930fca0faa69516464af1e0abb974fd265",
);
pub const RELEASE320_LOADER: (u64, &str) = (
    2_492_480,
    "cf275ae2840cd64ac1eb9a31a6426979b77d676a6feb391379acd63d7059b70a",
);
pub const PREVIEW321_DIR: &str = concat!("campfire-", camp_core::campfire_preview321_version!());
pub const PREVIEW321_LIB: (u64, &str) = (
    1_860_416,
    "3af613e9cc7822ddf45f76ed4646167aa18b9b02a3bd5bc11d98660f94b45e95",
);
pub const PREVIEW321_LOADER: (u64, &str) = (
    2_493_600,
    "3d138d0fded185bc151abd731b5f354822edb0754faa0efe30554c087f063e45",
);
pub const PREVIEW321_RESOURCE: (u64, &str) = (
    36_824,
    "4a9d2a3dd5f45a227817916831c3b4440d5947da89b6e66b6ef3b87bca155c44",
);
pub const SIMULATION_RESOURCE: (u64, &str) = (
    36256,
    "8fc8065fa07bfd521c8c34c089a61a01a9382bebc5912c27d1638c67e637d600",
);
pub fn resource_lib(dir: &Path) -> Option<(u64, &'static str)> {
    match dir.file_name().and_then(|s| s.to_str()) {
        Some(MEMORY_DIR) => Some(RESOURCE_LIB),
        Some(PREVIEW321_DIR) => Some(PREVIEW321_RESOURCE),
        Some(SIMULATION_DIR | QUERY_DIR | SCENE_DIR | MOTION_DIR | HUNT_DIR | FLOW_DIR | DELTA_DIR | CYCLE_DIR | PULSE_DIR | RANGE_DIR | TIMER_DIR | NURSERY_DIR | BRIDGE_DIR | RELEASE320_DIR) => Some(SIMULATION_RESOURCE),
        _ => None,
    }
}
pub const RESOURCE_FILE: &str = "libcamp_resources.so";
pub const RESOURCE_LIB: (u64, &str) = (
    36_272,
    "a8ad2bcee0efbc71df040a6e3a5553839fca90cf454b5dce5af668c2135222fc",
);
pub const MEMORY_LIB: (u64, &str) = (
    1_766_552,
    "5b431eaebd2ceb21e9520adf185caa98710724e588a90d42afd00afc83ddee8d",
);
pub const BASE_DIR: &str = concat!("campfire-", camp_core::campfire_base_version!());
pub const CAMPFIRE_LIB: (u64, &str) = (
    1_728_864,
    "b2898bd2f0d4dbb4eeb347b60195817ee133dece15475ad0386b6c394a3453ea",
);
pub const BASE_LIB: (u64, &str) = (
    1_643_088,
    "2aa93107393d7f0cc3121230289befff6e64d3dc45401ba698ed0e46a973f2ab",
);
pub fn bundled(build: CampfireBuild) -> (&'static str, (u64, &'static str)) {
    match build {
        CampfireBuild::Base => (BASE_DIR, BASE_LIB),
        CampfireBuild::Preview => (CAMPFIRE_DIR, CAMPFIRE_LIB),
        CampfireBuild::Memory => (MEMORY_DIR, MEMORY_LIB),
        CampfireBuild::Simulation => (SIMULATION_DIR, SIMULATION_LIB),
        CampfireBuild::Query => (QUERY_DIR, QUERY_LIB),
        CampfireBuild::Scene => (SCENE_DIR, SCENE_LIB),
        CampfireBuild::Motion => (MOTION_DIR, MOTION_LIB),
        CampfireBuild::Hunt => (HUNT_DIR, HUNT_LIB),
        CampfireBuild::Flow => (FLOW_DIR, FLOW_LIB),
        CampfireBuild::Delta => (DELTA_DIR, DELTA_LIB),
        CampfireBuild::Cycle => (CYCLE_DIR, CYCLE_LIB),
        CampfireBuild::Pulse => (PULSE_DIR, PULSE_LIB),
        CampfireBuild::Range => (RANGE_DIR, RANGE_LIB),
        CampfireBuild::Timer => (TIMER_DIR, TIMER_LIB),
        CampfireBuild::Nursery => (NURSERY_DIR, NURSERY_LIB),
        CampfireBuild::Bridge => (BRIDGE_DIR, BRIDGE_LIB),
        CampfireBuild::Release320 => (RELEASE320_DIR, RELEASE320_LIB),
        CampfireBuild::Preview321 => (PREVIEW321_DIR, PREVIEW321_LIB),
    }
}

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
    if matches!(
        name,
        CAMPFIRE_DIR | BASE_DIR | MEMORY_DIR | SIMULATION_DIR | QUERY_DIR | SCENE_DIR | MOTION_DIR | HUNT_DIR | FLOW_DIR | DELTA_DIR | CYCLE_DIR | PULSE_DIR | RANGE_DIR | TIMER_DIR | NURSERY_DIR | BRIDGE_DIR | RELEASE320_DIR | PREVIEW321_DIR
    ) {
        // The game allowlist is shared. The 3.1+ family has paired loaders.
        // Upstream release selection never extends this compatibility list.
        let mut base = built_in();
        let (size, digest) = match name {
            BASE_DIR => BASE_LIB,
            MEMORY_DIR => MEMORY_LIB,
            SCENE_DIR => {
                base.libs[0] = (SCENE_LOADER.0, SCENE_LOADER.1.into());
                SCENE_LIB
            }
            MOTION_DIR => {
                base.libs[0] = (MOTION_LOADER.0, MOTION_LOADER.1.into());
                MOTION_LIB
            }
            HUNT_DIR => {
                base.libs[0] = (HUNT_LOADER.0, HUNT_LOADER.1.into());
                HUNT_LIB
            }
            FLOW_DIR => {
                base.libs[0] = (FLOW_LOADER.0, FLOW_LOADER.1.into());
                FLOW_LIB
            }
            DELTA_DIR => {
                base.libs[0] = (DELTA_LOADER.0, DELTA_LOADER.1.into());
                DELTA_LIB
            }
            CYCLE_DIR => {
                base.libs[0] = (CYCLE_LOADER.0, CYCLE_LOADER.1.into());
                CYCLE_LIB
            }
            PULSE_DIR => {
                base.libs[0] = (PULSE_LOADER.0, PULSE_LOADER.1.into());
                PULSE_LIB
            }
            RANGE_DIR => {
                base.libs[0] = (RANGE_LOADER.0, RANGE_LOADER.1.into());
                RANGE_LIB
            }
            TIMER_DIR => {
                base.libs[0] = (TIMER_LOADER.0, TIMER_LOADER.1.into());
                TIMER_LIB
            }
            NURSERY_DIR => {
                base.libs[0] = (NURSERY_LOADER.0, NURSERY_LOADER.1.into());
                NURSERY_LIB
            }
            BRIDGE_DIR => {
                base.libs[0] = (BRIDGE_LOADER.0, BRIDGE_LOADER.1.into());
                BRIDGE_LIB
            }
            RELEASE320_DIR => {
                base.libs[0] = (RELEASE320_LOADER.0, RELEASE320_LOADER.1.into());
                RELEASE320_LIB
            }
            PREVIEW321_DIR => {
                base.libs[0] = (PREVIEW321_LOADER.0, PREVIEW321_LOADER.1.into());
                PREVIEW321_LIB
            }
            QUERY_DIR => {
                base.libs[0] = (QUERY_LOADER.0, QUERY_LOADER.1.into());
                QUERY_LIB
            }
            SIMULATION_DIR => {
                base.libs[0] = (SIMULATION_LOADER.0, SIMULATION_LOADER.1.into());
                SIMULATION_LIB
            }
            _ => CAMPFIRE_LIB,
        };
        base.libs[1] = (size, digest.into());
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
// Only the read-only dashboard may reuse a digest for a built-in Campfire
// library. Launch, installer, repair, selection, the game executable and
// downloaded StarveJIT builds all keep their independent full verification.
#[cfg(target_os = "linux")]
mod summary_files {
    use super::{digest, fs, Path};
    use std::{
        collections::HashMap,
        os::unix::fs::MetadataExt,
        sync::{LazyLock, Mutex},
        time::{Duration, Instant},
    };

    #[derive(PartialEq, Eq)]
    struct Stamp {
        file: (u64, u64),
        bytes: u64,
        changed: (i64, i64),
        modified: (i64, i64),
    }

    fn stamp(path: &Path) -> Option<Stamp> {
        let m = fs::symlink_metadata(path).ok()?;
        m.is_file().then(|| Stamp {
            file: (m.dev(), m.ino()),
            bytes: m.len(),
            changed: (m.ctime(), m.ctime_nsec()),
            modified: (m.mtime(), m.mtime_nsec()),
        })
    }

    struct Recent {
        stamp: Stamp,
        digest: String,
        checked: Instant,
    }
    const TTL: Duration = Duration::from_secs(30);
    const LIMIT: usize = 64;
    type History = HashMap<(u64, u64), Recent>;
    static VERIFIED: LazyLock<Mutex<History>> = LazyLock::new(Mutex::default);

    pub(super) fn matches(path: &Path, size: u64, expected: &str) -> bool {
        let Some(meta) = stamp(path).filter(|s| s.bytes == size) else {
            return false;
        };
        if let Ok(history) = VERIFIED.lock() {
            if let Some(hit) = history.get(&meta.file) {
                if hit.checked.elapsed() < TTL && hit.stamp == meta && hit.digest == expected {
                    return true;
                }
            }
        }
        // Never keep the lock across I/O. Reject files changed while read.
        if digest(path, size).as_deref().ok() != Some(expected)
            || stamp(path).as_ref() != Some(&meta)
        {
            return false;
        }
        if let Ok(mut history) = VERIFIED.lock() {
            if history.len() >= LIMIT {
                history.retain(|_, item| item.checked.elapsed() < TTL);
                if history.len() >= LIMIT {
                    history.clear();
                }
            }
            history.insert(
                meta.file,
                Recent {
                    stamp: meta,
                    digest: expected.to_owned(),
                    checked: Instant::now(),
                },
            );
        }
        true
    }
}

fn library_matches(path: &Path, size: u64, expected: &str, summary_only: bool) -> bool {
    #[cfg(target_os = "linux")]
    if summary_only {
        return summary_files::matches(path, size, expected);
    }
    let _ = summary_only;
    !path.is_symlink()
        && path.is_file()
        && digest(path, size).as_deref().ok() == Some(expected)
}

pub fn verify(dir: &Path) -> Result<(), String> {
    verify_libraries(dir, false)
}

pub(super) fn verify_summary(dir: &Path) -> Result<(), String> {
    verify_libraries(dir, true)
}

fn verify_libraries(dir: &Path, summary_only: bool) -> Result<(), String> {
    if !dir.is_dir() || dir.is_symlink() {
        return Err("缺少 StarveJIT 安装目录，请在引擎页面修复".into());
    }
    for (name, (size, expected)) in SJ_LIBS.into_iter().zip(manifest(dir)?.libs) {
        let p = dir.join(name);
        if !library_matches(&p, size, &expected, summary_only) {
            return Err(format!("{name} 缺失或校验不符，请停服后恢复或切换版本"));
        }
    }
    if let Some((len, expected)) = resource_lib(dir) {
        let p = dir.join(RESOURCE_FILE);
        if !library_matches(&p, len, expected, summary_only) {
            return Err("营火原生资源库缺失或校验不符，请停服后修复所选营火版".into());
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
