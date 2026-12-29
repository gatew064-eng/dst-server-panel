//! Bundled loaders, VMs and optional resource libraries. Repair never
//! downloads executable content or touches the official server directory.
use crate::{catalog, storage, Any, Layout};
use camp_core::*;
use std::{borrow::Cow, fs, io::Read, path::PathBuf};
#[derive(Default, Clone, serde::Serialize, serde::Deserialize)]
struct Selection {
    active: String,
    previous: Option<String>,
}

const IMAGE: [&[u8]; 2] = [
    include_bytes!(concat!(env!("OUT_DIR"), "/1.2.12-libstarvejit_dst.so.gz")),
    include_bytes!(concat!(env!("OUT_DIR"), "/1.2.12-libstarvejit.so.gz")),
];
macro_rules! paired_library {
    ($version:expr, $name:literal) => {
        include_bytes!(concat!("../../../engines/Campfire-", $version, "/", $name))
    };
}
macro_rules! previous_library {
    ($version:expr, $name:literal) => {
        include_bytes!(concat!(env!("OUT_DIR"), "/", $version, "-", $name, ".gz"))
    };
}

fn inflate(src: &[u8], limit: usize) -> Any<Vec<u8>> {
    let mut decoder = flate2::bufread::GzDecoder::new(src);
    let mut buf = Vec::with_capacity(limit + 1);
    decoder.by_ref().take((limit + 1) as u64).read_to_end(&mut buf)?;
    if buf.len() > limit || !decoder.get_ref().is_empty() {
        return Err("内嵌运行库压缩数据异常".into());
    }
    Ok(buf)
}

// Archive instructions are generated at build time. No files on disk
// or downloaded data can act as a dictionary. There is no patch chain.
fn restore_archive(stream: &[u8], size: usize) -> Any<Vec<u8>> {
    const BAD: &str = "内嵌历史运行库数据异常";
    let (kind, mut ops) = stream.split_first().ok_or(BAD)?;
    let (image, spec) = match *kind {
        b'V' => (RELEASE320, catalog::RELEASE320_LIB),
        b'L' => (RELEASE320_LOADER, catalog::RELEASE320_LOADER),
        _ => return Err(BAD.into()),
    };
    let base = inflate(image, spec.0 as usize)?;
    if base.len() as u64 != spec.0 || catalog::hash(&base) != spec.1 {
        return Err(BAD.into());
    }
    let mut out = Vec::with_capacity(size);
    while !ops.is_empty() {
        let (word, rest) = ops.split_first_chunk::<4>().ok_or(BAD)?;
        let action = u32::from_le_bytes(*word);
        let n = (action & 0x7fff_ffff) as usize;
        if n == 0 || n > size - out.len() {
            return Err(BAD.into());
        }
        if action & 0x8000_0000 != 0 {
            let (off, rest) = rest.split_first_chunk::<4>().ok_or(BAD)?;
            let start = u32::from_le_bytes(*off) as usize;
            out.extend_from_slice(base.get(start..).and_then(|b| b.get(..n)).ok_or(BAD)?);
            ops = rest;
        } else {
            let (data, rest) = rest.split_at_checked(n).ok_or(BAD)?;
            out.extend_from_slice(data);
            ops = rest;
        }
    }
    if out.len() != size {
        return Err(BAD.into());
    }
    Ok(out)
}

// Validate the entire pair before the first write. Temporary buffers
// are never retained while serving pages or running rooms.
fn checked_image<'a>(src: &'a [u8], (size, digest): (u64, &str)) -> Any<Cow<'a, [u8]>> {
    if !(1..=32 << 20).contains(&size) {
        return Err("内嵌运行库大小无效".into());
    }
    let bytes = if src.starts_with(b"\x1f\x8b") {
        // 5-byte header and one literal length. Each 16+ byte match
        // costs 8 bytes plus at most one new 4-byte literal length.
        let buf = inflate(src, size as usize + 9)?;
        Cow::Owned(if let Some(ops) = buf.strip_prefix(b"CFD1") {
            restore_archive(ops, size as usize)?
        } else {
            buf
        })
    } else {
        Cow::Borrowed(src)
    };
    if bytes.len() as u64 != size || catalog::hash(&bytes) != digest {
        return Err("内嵌 StarveJIT 文件校验失败，请重新获取管理器".into());
    }
    Ok(bytes)
}
const SIMULATION: &[u8] =
    previous_library!(camp_core::campfire_simulation_version!(), "libstarvejit.so");
const SIMULATION_LOADER: &[u8] = previous_library!(
    camp_core::campfire_simulation_version!(),
    "libstarvejit_dst.so"
);
const SIMULATION_RESOURCES: &[u8] = paired_library!(
    camp_core::campfire_simulation_version!(),
    "libcamp_resources.so"
);
const QUERY: &[u8] = previous_library!(camp_core::campfire_query_version!(), "libstarvejit.so");
const QUERY_LOADER: &[u8] =
    previous_library!(camp_core::campfire_query_version!(), "libstarvejit_dst.so");
const QUERY_RESOURCES: &[u8] =
    paired_library!(camp_core::campfire_query_version!(), "libcamp_resources.so");
const SCENE: &[u8] = previous_library!(camp_core::campfire_scene_version!(), "libstarvejit.so");
const SCENE_LOADER: &[u8] =
    previous_library!(camp_core::campfire_scene_version!(), "libstarvejit_dst.so");
const SCENE_RESOURCES: &[u8] =
    paired_library!(camp_core::campfire_scene_version!(), "libcamp_resources.so");
const MOTION: &[u8] = previous_library!(camp_core::campfire_motion_version!(), "libstarvejit.so");
const MOTION_LOADER: &[u8] =
    previous_library!(camp_core::campfire_motion_version!(), "libstarvejit_dst.so");
const MOTION_RESOURCES: &[u8] =
    paired_library!(camp_core::campfire_motion_version!(), "libcamp_resources.so");
const HUNT: &[u8] = previous_library!(camp_core::campfire_hunt_version!(), "libstarvejit.so");
const HUNT_LOADER: &[u8] =
    previous_library!(camp_core::campfire_hunt_version!(), "libstarvejit_dst.so");
const HUNT_RESOURCES: &[u8] =
    paired_library!(camp_core::campfire_hunt_version!(), "libcamp_resources.so");
const FLOW: &[u8] = previous_library!(camp_core::campfire_flow_version!(), "libstarvejit.so");
const FLOW_LOADER: &[u8] =
    previous_library!(camp_core::campfire_flow_version!(), "libstarvejit_dst.so");
const FLOW_RESOURCES: &[u8] =
    paired_library!(camp_core::campfire_flow_version!(), "libcamp_resources.so");
const DELTA: &[u8] = previous_library!(camp_core::campfire_delta_version!(), "libstarvejit.so");
const DELTA_LOADER: &[u8] =
    previous_library!(camp_core::campfire_delta_version!(), "libstarvejit_dst.so");
const DELTA_RESOURCES: &[u8] =
    paired_library!(camp_core::campfire_delta_version!(), "libcamp_resources.so");
const CYCLE: &[u8] = previous_library!(camp_core::campfire_cycle_version!(), "libstarvejit.so");
const CYCLE_LOADER: &[u8] =
    previous_library!(camp_core::campfire_cycle_version!(), "libstarvejit_dst.so");
const CYCLE_RESOURCES: &[u8] =
    paired_library!(camp_core::campfire_cycle_version!(), "libcamp_resources.so");
const PULSE: &[u8] = previous_library!(camp_core::campfire_pulse_version!(), "libstarvejit.so");
const PULSE_LOADER: &[u8] =
    previous_library!(camp_core::campfire_pulse_version!(), "libstarvejit_dst.so");
const PULSE_RESOURCES: &[u8] =
    paired_library!(camp_core::campfire_pulse_version!(), "libcamp_resources.so");
const RANGE: &[u8] = previous_library!(camp_core::campfire_range_version!(), "libstarvejit.so");
const RANGE_LOADER: &[u8] =
    previous_library!(camp_core::campfire_range_version!(), "libstarvejit_dst.so");
const RANGE_RESOURCES: &[u8] =
    paired_library!(camp_core::campfire_range_version!(), "libcamp_resources.so");
const TIMER: &[u8] = previous_library!(camp_core::campfire_timer_version!(), "libstarvejit.so");
const TIMER_LOADER: &[u8] =
    previous_library!(camp_core::campfire_timer_version!(), "libstarvejit_dst.so");
const TIMER_RESOURCES: &[u8] =
    paired_library!(camp_core::campfire_timer_version!(), "libcamp_resources.so");
const NURSERY: &[u8] = previous_library!(camp_core::campfire_nursery_version!(), "libstarvejit.so");
const NURSERY_LOADER: &[u8] =
    previous_library!(camp_core::campfire_nursery_version!(), "libstarvejit_dst.so");
const NURSERY_RESOURCES: &[u8] =
    paired_library!(camp_core::campfire_nursery_version!(), "libcamp_resources.so");
const BRIDGE: &[u8] = previous_library!(camp_core::campfire_bridge_version!(), "libstarvejit.so");
const BRIDGE_LOADER: &[u8] =
    previous_library!(camp_core::campfire_bridge_version!(), "libstarvejit_dst.so");
const BRIDGE_RESOURCES: &[u8] =
    paired_library!(camp_core::campfire_bridge_version!(), "libcamp_resources.so");
const RELEASE320: &[u8] = previous_library!(camp_core::campfire_release320_version!(), "libstarvejit.so");
const RELEASE320_LOADER: &[u8] =
    previous_library!(camp_core::campfire_release320_version!(), "libstarvejit_dst.so");
const RELEASE320_RESOURCES: &[u8] =
    paired_library!(camp_core::campfire_release320_version!(), "libcamp_resources.so");
const PREVIEW321: &[u8] = previous_library!(camp_core::campfire_preview321_version!(), "libstarvejit.so");
const PREVIEW321_LOADER: &[u8] =
    previous_library!(camp_core::campfire_preview321_version!(), "libstarvejit_dst.so");
const PREVIEW321_RESOURCES: &[u8] =
    paired_library!(camp_core::campfire_preview321_version!(), "libcamp_resources.so");
const BASE: &[u8] = previous_library!(camp_core::campfire_base_version!(), "libstarvejit.so");
const MEMORY: &[u8] = previous_library!(camp_core::campfire_memory_version!(), "libstarvejit.so");
const RESOURCES: &[u8] = include_bytes!(concat!(
    "../../../engines/Campfire-",
    camp_core::campfire_memory_version!(),
    "/libcamp_resources.so"
));
const CAMPFIRE: &[u8] = previous_library!(camp_core::campfire_vm_version!(), "libstarvejit.so");
impl Layout {
    fn selection(&self) -> Result<Selection, String> {
        let path = self.root.join("engine-selection.json");
        if !path.try_exists().map_err(|e| e.to_string())? {
            return Ok(Selection::default());
        }
        if path.is_symlink() || fs::metadata(&path).map_or(true, |v| v.len() > 1024) {
            return Err("版本指针异常".into());
        }
        let s: Selection = serde_json::from_slice(&fs::read(path).map_err(|e| e.to_string())?)
            .map_err(|_| "版本选择文件损坏")?;
        if [&s.active]
            .into_iter()
            .chain(s.previous.iter())
            .any(|v| !v.is_empty() && !catalog::sha(v))
        {
            return Err("版本索引无效".into());
        }
        Ok(s)
    }
    pub(crate) fn slot(&self, id: &str) -> PathBuf {
        if id.is_empty() {
            return self.root.join(format!("starvejit-{SJ_VERSION}"));
        }
        if !catalog::sha(id) {
            return self.root.join("invalid-engine");
        }
        self.root.join(id)
    }
    pub(crate) fn sj_dir(&self) -> PathBuf {
        self.selection()
            .map(|s| self.slot(&s.active))
            .unwrap_or_else(|_| self.root.join("invalid-engine"))
    }
    #[cfg(target_os = "linux")]
    pub(crate) fn room_engine_dir(&self, r: &Room) -> PathBuf {
        if let Some(build) = r.campfire_build() {
            self.root.join(catalog::bundled(build).0)
        } else {
            self.sj_dir()
        }
    }
    pub(crate) fn select_engine(&self, id: String) -> Any<()> {
        let old = self.selection().unwrap_or_default();
        catalog::verify(&self.slot(&id))?;
        let previous = if old.active != id {
            Some(old.active)
        } else {
            old.previous
        };
        storage::store(
            &self.root.join("engine-selection.json"),
            &serde_json::to_vec(&Selection {
                active: id,
                previous,
            })?,
        )
    }
    #[cfg(unix)]
    pub(crate) fn rollback(&self) -> Any<String> {
        let id = self.selection()?.previous.ok_or("没有可恢复的版本")?;
        let dir = self.slot(&id);
        let manifest = catalog::manifest(&dir)?;
        catalog::compatible(&self.game, &manifest)?;
        self.select_engine(id)?;
        Ok(format!("已切回 StarveJIT {}", manifest.version))
    }
    pub(crate) fn install_engine(&self) -> Any<()> {
        self.write_pair(self.slot(""), IMAGE, catalog::LIBS)?;
        self.select_engine(String::new())
    }
    // Only a missing slot is eligible. Never silently replace a damaged
    // or partially installed slot. Repair requires the owner's action.
    fn missing_slot(&self, build: CampfireBuild) -> bool {
        let dir = self.root.join(catalog::bundled(build).0);
        matches!(
            fs::symlink_metadata(dir),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound
        )
    }
    pub(crate) fn prepare_campfire(&self, build: CampfireBuild) -> Any<()> {
        if cfg!(target_os = "linux") && self.missing_slot(build) {
            self.install_campfire(build)?;
        }
        Ok(())
    }
    pub(crate) fn install_campfire(&self, build: CampfireBuild) -> Any<()> {
        if !cfg!(target_os = "linux") {
            return Err("营火版仅支持原生 Linux x86-64 专服".into());
        }
        let (dir, lib) = catalog::bundled(build);
        let (image, loader, signature) = match build {
            CampfireBuild::Base => (BASE, IMAGE[0], catalog::LIBS[0]),
            CampfireBuild::Preview => (CAMPFIRE, IMAGE[0], catalog::LIBS[0]),
            CampfireBuild::Memory => (MEMORY, IMAGE[0], catalog::LIBS[0]),
            CampfireBuild::Simulation => {
                (SIMULATION, SIMULATION_LOADER, catalog::SIMULATION_LOADER)
            }
            CampfireBuild::Query => (QUERY, QUERY_LOADER, catalog::QUERY_LOADER),
            CampfireBuild::Scene => (SCENE, SCENE_LOADER, catalog::SCENE_LOADER),
            CampfireBuild::Motion => (MOTION, MOTION_LOADER, catalog::MOTION_LOADER),
            CampfireBuild::Hunt => (HUNT, HUNT_LOADER, catalog::HUNT_LOADER),
            CampfireBuild::Flow => (FLOW, FLOW_LOADER, catalog::FLOW_LOADER),
            CampfireBuild::Delta => (DELTA, DELTA_LOADER, catalog::DELTA_LOADER),
            CampfireBuild::Cycle => (CYCLE, CYCLE_LOADER, catalog::CYCLE_LOADER),
            CampfireBuild::Pulse => (PULSE, PULSE_LOADER, catalog::PULSE_LOADER),
            CampfireBuild::Range => (RANGE, RANGE_LOADER, catalog::RANGE_LOADER),
            CampfireBuild::Timer => (TIMER, TIMER_LOADER, catalog::TIMER_LOADER),
            CampfireBuild::Nursery => (NURSERY, NURSERY_LOADER, catalog::NURSERY_LOADER),
            CampfireBuild::Bridge => (BRIDGE, BRIDGE_LOADER, catalog::BRIDGE_LOADER),
            CampfireBuild::Release320 => (RELEASE320, RELEASE320_LOADER, catalog::RELEASE320_LOADER),
            CampfireBuild::Preview321 => (PREVIEW321, PREVIEW321_LOADER, catalog::PREVIEW321_LOADER),
        };
        self.write_pair(self.root.join(dir), [loader, image], [signature, lib])
    }
    fn write_pair(&self, dir: PathBuf, images: [&[u8]; 2], libs: [(u64, &str); 2]) -> Any<()> {
        if dir.is_symlink() {
            return Err("引擎目录不能是符号链接".into());
        }
        let loader = checked_image(images[0], libs[0])?;
        let vm = checked_image(images[1], libs[1])?;
        let images = [loader.as_ref(), vm.as_ref()];
        if let Some(expected) = catalog::resource_lib(&dir) {
            let data = if dir.ends_with(catalog::PREVIEW321_DIR) {
                PREVIEW321_RESOURCES
            } else if dir.ends_with(catalog::RELEASE320_DIR) {
                RELEASE320_RESOURCES
            } else if dir.ends_with(catalog::BRIDGE_DIR) {
                BRIDGE_RESOURCES
            } else if dir.ends_with(catalog::NURSERY_DIR) {
                NURSERY_RESOURCES
            } else if dir.ends_with(catalog::TIMER_DIR) {
                TIMER_RESOURCES
            } else if dir.ends_with(catalog::RANGE_DIR) {
                RANGE_RESOURCES
            } else if dir.ends_with(catalog::PULSE_DIR) {
                PULSE_RESOURCES
            } else if dir.ends_with(catalog::CYCLE_DIR) {
                CYCLE_RESOURCES
            } else if dir.ends_with(catalog::DELTA_DIR) {
                DELTA_RESOURCES
            } else if dir.ends_with(catalog::FLOW_DIR) {
                FLOW_RESOURCES
            } else if dir.ends_with(catalog::HUNT_DIR) {
                HUNT_RESOURCES
            } else if dir.ends_with(catalog::MOTION_DIR) {
                MOTION_RESOURCES
            } else if dir.ends_with(catalog::SCENE_DIR) {
                SCENE_RESOURCES
            } else if dir.ends_with(catalog::QUERY_DIR) {
                QUERY_RESOURCES
            } else if dir.ends_with(catalog::SIMULATION_DIR) {
                SIMULATION_RESOURCES
            } else {
                RESOURCES
            };
            if (data.len() as u64, catalog::hash(data).as_str()) != expected {
                return Err("营火原生资源库内嵌文件校验失败".into());
            }
            storage::store(&dir.join(catalog::RESOURCE_FILE), data)?;
        }
        for (name, bytes) in SJ_LIBS.into_iter().zip(images) {
            storage::store(&dir.join(name), bytes)?;
        }
        catalog::verify(&dir)?;
        Ok(())
    }
    pub(crate) fn restore_bundled(&self) -> Any<()> {
        self.install_engine()?;
        self.jobs.invalidate();
        Ok(())
    }
    pub(crate) fn package(&self) -> Package {
        self.package_image(None)
    }
    pub(crate) fn package_image(&self, build: Option<CampfireBuild>) -> Package {
        self.check_image(build, &mut None, false)
    }
    pub(crate) fn packages(&self) -> [Package; 19] {
        // One snapshot per UI request. Never carry the executable digest
        // across requests or into the launch check of either world.
        let mut game = None;
        [
            None,
            Some(CampfireBuild::Base),
            Some(CampfireBuild::Preview),
            Some(CampfireBuild::Memory),
            Some(CampfireBuild::Simulation),
            Some(CampfireBuild::Query),
            Some(CampfireBuild::Scene),
            Some(CampfireBuild::Motion),
            Some(CampfireBuild::Hunt),
            Some(CampfireBuild::Flow),
            Some(CampfireBuild::Delta),
            Some(CampfireBuild::Cycle),
            Some(CampfireBuild::Pulse),
            Some(CampfireBuild::Range),
            Some(CampfireBuild::Timer),
            Some(CampfireBuild::Nursery),
            Some(CampfireBuild::Bridge),
            Some(CampfireBuild::Release320),
            Some(CampfireBuild::Preview321),
        ]
        .map(|choice| self.check_image(choice, &mut game, true))
    }
    fn check_image(
        &self,
        build: Option<CampfireBuild>,
        _game: &mut Option<(u64, String)>,
        summary_only: bool,
    ) -> Package {
        let campfire = build.is_some();
        let version = build.map_or(SJ_VERSION, CampfireBuild::version);
        let mut out = Package {
            version: version.into(),
            ..Default::default()
        };
        if campfire && !cfg!(target_os = "linux") {
            out.issue = "营火版仅支持原生 Linux x86-64 专服".into();
            return out;
        }
        let dir = if let Some(selected) = build {
            self.root.join(catalog::bundled(selected).0)
        } else {
            self.sj_dir()
        };
        if !campfire {
            if let Ok(s) = self.selection() {
                if let Some(k) = s.previous {
                    if let Ok(m) = catalog::manifest(&self.slot(&k)) {
                        out.previous = m.version;
                    }
                }
            }
        }
        let manifest = match catalog::manifest(&dir) {
            Ok(m) => {
                if !campfire {
                    out.version = m.version.clone();
                }
                out.builds = m.games.iter().map(|g| g.0.clone()).collect();
                m
            }
            Err(e) => {
                out.issue = e;
                return out;
            }
        };
        #[cfg(not(unix))]
        let _ = manifest;
        if summary_only
            && build.is_some_and(|b| b != CampfireBuild::Release320 && self.missing_slot(b))
        {
            out.deferred = true;
        } else {
            let verification = if summary_only && campfire {
                catalog::verify_summary(&dir)
            } else {
                catalog::verify(&dir)
            };
            if let Err(e) = verification {
                out.issue = e;
                return out;
            }
            out.installed = true;
        }
        #[cfg(unix)]
        {
            if let Err(e) = catalog::loader_path(&dir) {
                out.issue = e;
                return out;
            }
            match catalog::compatible_snapshot(&self.game, &manifest, _game) {
                Ok(build) => out.build = build,
                Err(e) => {
                    out.issue = e;
                    out.build = catalog::reported(&self.game)
                }
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(target_os = "linux")]
    #[test]
    fn archives_are_lazy_but_launch_still_checks_every_file() {
        let root = std::env::temp_dir().join(format!("camp-archive-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let layout = Layout {
            root: root.clone(),
            game: root.join("no-game"),
            vm: Default::default(),
            bin: Default::default(),
            jobs: Default::default(),
        };
        let old = CampfireBuild::Bridge;
        let dir = root.join(catalog::bundled(old).0);
        let before = layout.check_image(Some(old), &mut None, true);
        assert!(before.deferred && !before.installed && !dir.exists());
        assert!(!layout.package_image(Some(old)).installed);
        layout.prepare_campfire(old).unwrap();
        let summary = layout.check_image(Some(old), &mut None, true);
        assert!(summary.installed && !summary.deferred);
        assert!(layout.package_image(Some(old)).installed);
        let file = dir.join(SJ_LIBS[1]);
        let mut bytes = fs::read(&file).unwrap();
        bytes[0] ^= 1;
        storage::store(&file, &bytes).unwrap();
        layout.prepare_campfire(old).unwrap();
        assert!(!layout.check_image(Some(old), &mut None, true).installed);
        assert!(!layout.package_image(Some(old)).installed);
        let trial = CampfireBuild::Preview321;
        let preview = root.join(catalog::PREVIEW321_DIR);
        assert!(layout.check_image(Some(trial), &mut None, true).deferred);
        assert!(!preview.exists());
        layout.prepare_campfire(trial).unwrap();
        assert!(layout.package_image(Some(trial)).installed);
        storage::store(&preview.join(catalog::RESOURCE_FILE), RELEASE320_RESOURCES).unwrap();
        assert!(!layout.package_image(Some(trial)).installed);
        assert!(!root.join(catalog::RELEASE320_DIR).exists());
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn independent_vm_preserves_old_room_format_and_build_list() {
        let legacy = r#"{"id":8,"engine":"starvejit","tuning":"compact","balance_cpu":true}"#;
        let mut r: Room = serde_json::from_str(legacy).unwrap();
        assert!(!r.uses_campfire());
        r.campfire_vm = true;
        let saved = serde_json::to_value(&r).unwrap();
        assert_eq!(saved["engine"], "starvejit");
        let copy: Room = serde_json::from_value(saved).unwrap();
        assert!(copy.uses_campfire() && copy.tuning == Tuning::Combined);
        let camp = catalog::manifest(std::path::Path::new(catalog::CAMPFIRE_DIR)).unwrap();
        assert_eq!(
            catalog::CAMPFIRE_DIR,
            format!("campfire-{CAMPFIRE_VM_VERSION}")
        );
        let upstream = catalog::built_in();
        assert_eq!(camp.games, upstream.games);
        assert_eq!(camp.libs[0], upstream.libs[0]);
        assert_ne!(camp.libs[1], upstream.libs[1]);
        let (size, hash) = &camp.libs[1];
        assert!(matches!(checked_image(CAMPFIRE, (*size, hash)).unwrap(), Cow::Owned(_)));
        assert_eq!(copy.campfire_build(), Some(CampfireBuild::Base));
        let base = catalog::manifest(std::path::Path::new(catalog::BASE_DIR)).unwrap();
        assert_eq!(base.games, upstream.games);
        let (size, hash) = &base.libs[1];
        assert!(matches!(checked_image(BASE, (*size, hash)).unwrap(), Cow::Owned(_)));
        assert_ne!(camp.libs[1], base.libs[1]);
        let legacy: Room =
            serde_json::from_str(r#"{"id":9,"engine":"starvejit","campfire_vm":true}"#).unwrap();
        assert_eq!(legacy.campfire_build(), Some(CampfireBuild::Base));
        assert_eq!(legacy.campfire_build().unwrap().version(), "2.3.0");
        r.campfire_preview = true;
        let preview: Room = serde_json::from_slice(&serde_json::to_vec(&r).unwrap()).unwrap();
        assert_eq!(preview.campfire_build(), Some(CampfireBuild::Preview));
        let mut summary = Summary::default();
        summary.campfire.version = CAMPFIRE_BASE_VERSION.into();
        summary.campfire_preview.version = CAMPFIRE_VM_VERSION.into();
        assert_eq!(summary.package_for(&legacy).version, CAMPFIRE_BASE_VERSION);
        assert_eq!(summary.package_for(&preview).version, CAMPFIRE_VM_VERSION);
        let old: Room = serde_json::from_str(
            r#"{"id":10,"engine":"starvejit","campfire_vm":true,"campfire_preview":true}"#,
        )
        .unwrap();
        assert_eq!(old.campfire_build(), Some(CampfireBuild::Preview));
        assert_eq!(old.campfire_build().unwrap().version(), "2.6.7");
        r.campfire_memory = true;
        let memory: Room = serde_json::from_value(serde_json::to_value(&r).unwrap()).unwrap();
        assert_eq!(memory.campfire_build(), Some(CampfireBuild::Memory));
        summary.campfire_memory.version = CAMPFIRE_MEMORY_VERSION.into();
        assert_eq!(
            summary.package_for(&memory).version,
            CAMPFIRE_MEMORY_VERSION
        );
        let (dir, lib) = catalog::bundled(CampfireBuild::Memory);
        assert_eq!(dir, format!("campfire-{CAMPFIRE_MEMORY_VERSION}"));
        assert!(matches!(checked_image(MEMORY, lib).unwrap(), Cow::Owned(_)));
        assert_eq!(catalog::RESOURCE_LIB.0, RESOURCES.len() as u64);
        assert_eq!(catalog::RESOURCE_LIB.1, catalog::hash(RESOURCES));
        let manifest = catalog::manifest(std::path::Path::new(dir)).unwrap();
        assert_eq!(manifest.libs[0], upstream.libs[0]);
        assert_eq!(manifest.games, upstream.games);
        assert_eq!(manifest.libs[1], (lib.0, lib.1.into()));
        r.campfire_simulation = true;
        let mut json = serde_json::to_value(&r).unwrap();
        let scene: Room = serde_json::from_value(json.clone()).unwrap();
        assert_eq!(scene.campfire_build(), Some(CampfireBuild::Simulation));
        assert!(scene.supports_resource_sharing());
        json.as_object_mut().unwrap().remove("campfire_simulation");
        let old: Room = serde_json::from_value(json).unwrap();
        assert_eq!(old.campfire_build(), Some(CampfireBuild::Memory));
        let path = std::path::Path::new(catalog::SIMULATION_DIR);
        let files = catalog::manifest(path).unwrap();
        assert_eq!(files.games, upstream.games);
        for (i, data) in [SIMULATION_LOADER, SIMULATION].into_iter().enumerate() {
            let (size, hash) = &files.libs[i];
            let raw = checked_image(data, (*size, hash)).unwrap();
            assert!(matches!(raw, Cow::Owned(_)));
            assert!(raw.starts_with(b"\x7fELF"));
        }
        let (len, hash) = catalog::resource_lib(path).unwrap();
        assert_eq!(len, SIMULATION_RESOURCES.len() as u64);
        assert_eq!(hash, catalog::hash(SIMULATION_RESOURCES));
        assert_ne!(files.libs[0], upstream.libs[0]);

        r.campfire_query = true;
        let mut saved = serde_json::to_value(&r).unwrap();
        let query: Room = serde_json::from_value(saved.clone()).unwrap();
        assert_eq!(query.campfire_build(), Some(CampfireBuild::Query));
        assert!(query.supports_resource_sharing());
        summary.campfire_query.version = CAMPFIRE_QUERY_VERSION.into();
        assert_eq!(summary.package_for(&query).version, "3.1.1");
        saved.as_object_mut().unwrap().remove("campfire_query");
        let previous: Room = serde_json::from_value(saved).unwrap();
        assert_eq!(previous.campfire_build(), Some(CampfireBuild::Simulation));
        let path = std::path::Path::new(catalog::QUERY_DIR);
        let paired = catalog::manifest(path).unwrap();
        assert_eq!(paired.games, upstream.games);
        assert_ne!(paired.libs[0], files.libs[0]);
        for (i, data) in [QUERY_LOADER, QUERY].into_iter().enumerate() {
            let (size, hash) = &paired.libs[i];
            let raw = checked_image(data, (*size, hash)).unwrap();
            assert!(matches!(raw, Cow::Owned(_)));
            assert!(raw.starts_with(b"\x7fELF"));
        }
        let (len, hash) = catalog::resource_lib(path).unwrap();
        assert_eq!(len, QUERY_RESOURCES.len() as u64);
        assert_eq!(hash, catalog::hash(QUERY_RESOURCES));

        r.campfire_scene = true;
        let mut saved = serde_json::to_value(&r).unwrap();
        assert_eq!(r.campfire_build(), Some(CampfireBuild::Scene));
        assert!(r.supports_resource_sharing());
        summary.campfire_scene.version = CAMPFIRE_SCENE_VERSION.into();
        assert_eq!(summary.package_for(&r).version, "3.1.2");
        saved.as_object_mut().unwrap().remove("campfire_scene");
        let old: Room = serde_json::from_value(saved).unwrap();
        assert_eq!(old.campfire_build(), Some(CampfireBuild::Query));
        let path = std::path::Path::new(catalog::SCENE_DIR);
        let scene = catalog::manifest(path).unwrap();
        assert_eq!(scene.games, upstream.games);
        assert_ne!(scene.libs[0], paired.libs[0]);
        for (i, data) in [SCENE_LOADER, SCENE].into_iter().enumerate() {
            let (size, hash) = &scene.libs[i];
            let raw = checked_image(data, (*size, hash)).unwrap();
            assert!(matches!(raw, Cow::Owned(_)));
            assert!(raw.starts_with(b"\x7fELF"));
        }
        assert_eq!(SCENE_RESOURCES, QUERY_RESOURCES);
        assert_eq!(catalog::resource_lib(path), Some(catalog::SIMULATION_RESOURCE));

        r.campfire_motion = true;
        let mut saved = serde_json::to_value(&r).unwrap();
        let restored: Room = serde_json::from_value(saved.clone()).unwrap();
        assert_eq!(restored.campfire_build(), Some(CampfireBuild::Motion));
        assert!(restored.supports_resource_sharing());
        summary.campfire_motion.version = CAMPFIRE_MOTION_VERSION.into();
        assert_eq!(summary.package_for(&restored).version, "3.1.3");
        saved.as_object_mut().unwrap().remove("campfire_motion");
        let old: Room = serde_json::from_value(saved).unwrap();
        assert_eq!(old.campfire_build(), Some(CampfireBuild::Scene));
        let path = std::path::Path::new(catalog::MOTION_DIR);
        let motion = catalog::manifest(path).unwrap();
        assert_eq!(motion.games, upstream.games);
        assert_ne!(motion.libs[0], scene.libs[0]);
        for (i, data) in [MOTION_LOADER, MOTION].into_iter().enumerate() {
            let (size, hash) = &motion.libs[i];
            let raw = checked_image(data, (*size, hash)).unwrap();
            assert!(matches!(raw, Cow::Owned(_)));
            assert!(raw.starts_with(b"\x7fELF"));
        }
        assert_eq!(MOTION_RESOURCES, SCENE_RESOURCES);
        assert_eq!(catalog::resource_lib(path), Some(catalog::SIMULATION_RESOURCE));
        r.campfire_hunt = true;
        let mut saved = serde_json::to_value(&r).unwrap();
        let restored: Room = serde_json::from_value(saved.clone()).unwrap();
        assert_eq!(restored.campfire_build(), Some(CampfireBuild::Hunt));
        assert!(restored.supports_resource_sharing());
        summary.campfire_hunt.version = CAMPFIRE_HUNT_VERSION.into();
        assert_eq!(summary.package_for(&restored).version, "3.1.4");
        saved.as_object_mut().unwrap().remove("campfire_hunt");
        let old: Room = serde_json::from_value(saved).unwrap();
        assert_eq!(old.campfire_build(), Some(CampfireBuild::Motion));
        let path = std::path::Path::new(catalog::HUNT_DIR);
        let hunt = catalog::manifest(path).unwrap();
        assert_eq!(hunt.games, upstream.games);
        assert_ne!(hunt.libs[0], motion.libs[0]);
        for (i, data) in [HUNT_LOADER, HUNT].into_iter().enumerate() {
            let (size, hash) = &hunt.libs[i];
            let raw = checked_image(data, (*size, hash)).unwrap();
            assert!(matches!(raw, Cow::Owned(_)));
            assert!(raw.starts_with(b"\x7fELF"));
        }
        assert_eq!(HUNT_RESOURCES, MOTION_RESOURCES);
        assert_eq!(catalog::resource_lib(path), Some(catalog::SIMULATION_RESOURCE));
        assert!(checked_image(&MOTION[..MOTION.len()-1], catalog::MOTION_LIB).is_err());
        assert!(checked_image(MOTION, catalog::HUNT_LIB).is_err());
        r.campfire_flow = true;
        let mut saved = serde_json::to_value(&r).unwrap();
        let restored: Room = serde_json::from_value(saved.clone()).unwrap();
        assert_eq!(restored.campfire_build(), Some(CampfireBuild::Flow));
        assert!(restored.supports_resource_sharing());
        summary.campfire_flow.version = CAMPFIRE_FLOW_VERSION.into();
        assert_eq!(summary.package_for(&restored).version, "3.1.5");
        saved.as_object_mut().unwrap().remove("campfire_flow");
        let old: Room = serde_json::from_value(saved).unwrap();
        assert_eq!(old.campfire_build(), Some(CampfireBuild::Hunt));
        let path = std::path::Path::new(catalog::FLOW_DIR);
        let flow = catalog::manifest(path).unwrap();
        assert_eq!(flow.games, upstream.games);
        assert_ne!(flow.libs[0], hunt.libs[0]);
        for (i, data) in [FLOW_LOADER, FLOW].into_iter().enumerate() {
            let (size, hash) = &flow.libs[i];
            let raw = checked_image(data, (*size, hash)).unwrap();
            assert!(matches!(raw, Cow::Owned(_)));
            assert!(raw.starts_with(b"\x7fELF"));
        }
        assert_eq!(FLOW_RESOURCES, HUNT_RESOURCES);
        assert_eq!(catalog::resource_lib(path), Some(catalog::SIMULATION_RESOURCE));
        assert!(checked_image(HUNT, catalog::FLOW_LIB).is_err());
        r.campfire_delta = true;
        let mut saved = serde_json::to_value(&r).unwrap();
        let restored: Room = serde_json::from_value(saved.clone()).unwrap();
        assert_eq!(restored.campfire_build(), Some(CampfireBuild::Delta));
        assert!(restored.supports_resource_sharing());
        summary.campfire_delta.version = CAMPFIRE_DELTA_VERSION.into();
        assert_eq!(summary.package_for(&restored).version, "3.1.6");
        saved.as_object_mut().unwrap().remove("campfire_delta");
        let old: Room = serde_json::from_value(saved).unwrap();
        assert_eq!(old.campfire_build(), Some(CampfireBuild::Flow));
        let path = std::path::Path::new(catalog::DELTA_DIR);
        let delta = catalog::manifest(path).unwrap();
        assert_eq!(delta.games, upstream.games);
        assert_ne!(delta.libs[0], flow.libs[0]);
        for (i, data) in [DELTA_LOADER, DELTA].into_iter().enumerate() {
            let (size, hash) = &delta.libs[i];
            let raw = checked_image(data, (*size, hash)).unwrap();
            assert!(matches!(raw, Cow::Owned(_)));
            assert!(raw.starts_with(b"\x7fELF"));
        }
        assert_eq!(DELTA_RESOURCES, FLOW_RESOURCES);
        assert_eq!(catalog::resource_lib(path), Some(catalog::SIMULATION_RESOURCE));
        assert!(checked_image(FLOW, catalog::DELTA_LIB).is_err());
        r.campfire_cycle = true;
        let mut saved = serde_json::to_value(&r).unwrap();
        let restored: Room = serde_json::from_value(saved.clone()).unwrap();
        assert_eq!(restored.campfire_build(), Some(CampfireBuild::Cycle));
        assert!(restored.supports_resource_sharing());
        summary.campfire_cycle.version = CAMPFIRE_CYCLE_VERSION.into();
        assert_eq!(summary.package_for(&restored).version, "3.1.7");
        saved.as_object_mut().unwrap().remove("campfire_cycle");
        let old: Room = serde_json::from_value(saved).unwrap();
        assert_eq!(old.campfire_build(), Some(CampfireBuild::Delta));
        let path = std::path::Path::new(catalog::CYCLE_DIR);
        let cycle = catalog::manifest(path).unwrap();
        assert_eq!(cycle.games, upstream.games);
        assert_ne!(cycle.libs[0], delta.libs[0]);
        for (i, data) in [CYCLE_LOADER, CYCLE].into_iter().enumerate() {
            let (size, hash) = &cycle.libs[i];
            let raw = checked_image(data, (*size, hash)).unwrap();
            assert!(matches!(raw, Cow::Owned(_)));
            assert!(raw.starts_with(b"\x7fELF"));
        }
        assert_eq!(CYCLE_RESOURCES, DELTA_RESOURCES);
        assert_eq!(catalog::resource_lib(path), Some(catalog::SIMULATION_RESOURCE));
        assert!(checked_image(DELTA, catalog::CYCLE_LIB).is_err());
        r.campfire_pulse = true;
        let mut saved = serde_json::to_value(&r).unwrap();
        let restored: Room = serde_json::from_value(saved.clone()).unwrap();
        assert_eq!(restored.campfire_build(), Some(CampfireBuild::Pulse));
        assert!(restored.supports_resource_sharing());
        summary.campfire_pulse.version = CAMPFIRE_PULSE_VERSION.into();
        assert_eq!(summary.package_for(&restored).version, "3.1.8");
        saved.as_object_mut().unwrap().remove("campfire_pulse");
        let old: Room = serde_json::from_value(saved).unwrap();
        assert_eq!(old.campfire_build(), Some(CampfireBuild::Cycle));
        let path = std::path::Path::new(catalog::PULSE_DIR);
        let pulse = catalog::manifest(path).unwrap();
        assert_eq!(pulse.games, upstream.games);
        assert_ne!(pulse.libs[0], cycle.libs[0]);
        for (i, data) in [PULSE_LOADER, PULSE].into_iter().enumerate() {
            let (size, hash) = &pulse.libs[i];
            let raw = checked_image(data, (*size, hash)).unwrap();
            assert!(matches!(raw, Cow::Owned(_)));
            assert!(raw.starts_with(b"\x7fELF"));
        }
        assert_eq!(PULSE_RESOURCES, CYCLE_RESOURCES);
        assert_eq!(catalog::resource_lib(path), Some(catalog::SIMULATION_RESOURCE));
        assert!(checked_image(CYCLE, catalog::PULSE_LIB).is_err());
        r.campfire_range = true;
        let mut saved = serde_json::to_value(&r).unwrap();
        let restored: Room = serde_json::from_value(saved.clone()).unwrap();
        assert_eq!(restored.campfire_build(), Some(CampfireBuild::Range));
        assert!(restored.supports_resource_sharing());
        summary.campfire_range.version = CAMPFIRE_RANGE_VERSION.into();
        assert_eq!(summary.package_for(&restored).version, "3.1.9");
        saved.as_object_mut().unwrap().remove("campfire_range");
        let old: Room = serde_json::from_value(saved).unwrap();
        assert_eq!(old.campfire_build(), Some(CampfireBuild::Pulse));
        let path = std::path::Path::new(catalog::RANGE_DIR);
        let range = catalog::manifest(path).unwrap();
        assert_eq!(range.games, upstream.games);
        assert_ne!(range.libs[0], pulse.libs[0]);
        for (i, data) in [RANGE_LOADER, RANGE].into_iter().enumerate() {
            let (size, hash) = &range.libs[i];
            let raw = checked_image(data, (*size, hash)).unwrap();
            assert!(matches!(raw, Cow::Owned(_)));
            assert!(raw.starts_with(b"\x7fELF"));
        }
        assert_eq!(RANGE_RESOURCES, PULSE_RESOURCES);
        assert_eq!(catalog::resource_lib(path), Some(catalog::SIMULATION_RESOURCE));
        assert_eq!(range.libs[1], pulse.libs[1]);
        assert!(checked_image(PULSE_LOADER, catalog::RANGE_LOADER).is_err());
        r.campfire_timer = true;
        let mut saved = serde_json::to_value(&r).unwrap();
        let restored: Room = serde_json::from_value(saved.clone()).unwrap();
        assert_eq!(restored.campfire_build(), Some(CampfireBuild::Timer));
        assert!(restored.supports_resource_sharing());
        summary.campfire_timer.version = CAMPFIRE_TIMER_VERSION.into();
        assert_eq!(summary.package_for(&restored).version, "3.1.10");
        saved.as_object_mut().unwrap().remove("campfire_timer");
        let old: Room = serde_json::from_value(saved).unwrap();
        assert_eq!(old.campfire_build(), Some(CampfireBuild::Range));
        let path = std::path::Path::new(catalog::TIMER_DIR);
        let timer = catalog::manifest(path).unwrap();
        assert_eq!(timer.games, upstream.games);
        assert_eq!(timer.libs[0], range.libs[0]);
        for (i, data) in [TIMER_LOADER, TIMER].into_iter().enumerate() {
            let (size, hash) = &timer.libs[i];
            let raw = checked_image(data, (*size, hash)).unwrap();
            assert!(matches!(raw, Cow::Owned(_)));
            assert!(raw.starts_with(b"\x7fELF"));
        }
        assert_eq!(TIMER_RESOURCES, RANGE_RESOURCES);
        assert_eq!(catalog::resource_lib(path), Some(catalog::SIMULATION_RESOURCE));
        assert_ne!(timer.libs[1], range.libs[1]);
        assert!(checked_image(RANGE, catalog::TIMER_LIB).is_err());
        r.campfire_nursery = true;
        let mut saved = serde_json::to_value(&r).unwrap();
        let restored: Room = serde_json::from_value(saved.clone()).unwrap();
        assert_eq!(restored.campfire_build(), Some(CampfireBuild::Nursery));
        assert!(restored.supports_resource_sharing());
        summary.campfire_nursery.version = CAMPFIRE_NURSERY_VERSION.into();
        assert_eq!(summary.package_for(&restored).version, "3.1.11");
        saved.as_object_mut().unwrap().remove("campfire_nursery");
        let old: Room = serde_json::from_value(saved).unwrap();
        assert_eq!(old.campfire_build(), Some(CampfireBuild::Timer));
        let path = std::path::Path::new(catalog::NURSERY_DIR);
        let nursery = catalog::manifest(path).unwrap();
        assert_eq!(nursery.games, upstream.games);
        assert_ne!(nursery.libs[0], timer.libs[0]);
        for (i, data) in [NURSERY_LOADER, NURSERY].into_iter().enumerate() {
            let (size, hash) = &nursery.libs[i];
            let raw = checked_image(data, (*size, hash)).unwrap();
            assert!(matches!(raw, Cow::Owned(_)));
            assert!(raw.starts_with(b"\x7fELF"));
        }
        assert_eq!(NURSERY_RESOURCES, TIMER_RESOURCES);
        assert_eq!(catalog::resource_lib(path), Some(catalog::SIMULATION_RESOURCE));
        assert_ne!(nursery.libs[1], timer.libs[1]);
        assert!(checked_image(TIMER, catalog::NURSERY_LIB).is_err());
        r.campfire_bridge = true;
        let mut saved = serde_json::to_value(&r).unwrap();
        let restored: Room = serde_json::from_value(saved.clone()).unwrap();
        assert_eq!(restored.campfire_build(), Some(CampfireBuild::Bridge));
        assert!(restored.supports_resource_sharing());
        summary.campfire_bridge.version = CAMPFIRE_BRIDGE_VERSION.into();
        assert_eq!(summary.package_for(&restored).version, "3.1.12");
        saved.as_object_mut().unwrap().remove("campfire_bridge");
        let old: Room = serde_json::from_value(saved).unwrap();
        assert_eq!(old.campfire_build(), Some(CampfireBuild::Nursery));
        let path = std::path::Path::new(catalog::BRIDGE_DIR);
        let bridge = catalog::manifest(path).unwrap();
        assert_eq!(bridge.games, upstream.games);
        assert_eq!(bridge.libs[0], nursery.libs[0]);
        for (i, data) in [BRIDGE_LOADER, BRIDGE].into_iter().enumerate() {
            let (size, hash) = &bridge.libs[i];
            let raw = checked_image(data, (*size, hash)).unwrap();
            assert!(matches!(raw, Cow::Owned(_)));
            assert!(raw.starts_with(b"\x7fELF"));
        }
        assert_eq!(BRIDGE_RESOURCES, NURSERY_RESOURCES);
        assert_eq!(catalog::resource_lib(path), Some(catalog::SIMULATION_RESOURCE));
        assert_ne!(bridge.libs[1], nursery.libs[1]);
        assert!(checked_image(NURSERY, catalog::BRIDGE_LIB).is_err());
        r.campfire_release320 = true;
        let mut saved = serde_json::to_value(&r).unwrap();
        let restored: Room = serde_json::from_value(saved.clone()).unwrap();
        assert_eq!(restored.campfire_build(), Some(CampfireBuild::Release320));
        assert!(restored.supports_resource_sharing());
        summary.campfire_release320.version = CAMPFIRE_RELEASE320_VERSION.into();
        assert_eq!(summary.package_for(&restored).version, "3.2.0");
        saved.as_object_mut().unwrap().remove("campfire_release320");
        let old: Room = serde_json::from_value(saved).unwrap();
        assert_eq!(old.campfire_build(), Some(CampfireBuild::Bridge));
        let path = std::path::Path::new(catalog::RELEASE320_DIR);
        let release320 = catalog::manifest(path).unwrap();
        assert_eq!(release320.games, upstream.games);
        assert_eq!(release320.libs[0], bridge.libs[0]);
        for (i, data) in [RELEASE320_LOADER, RELEASE320].into_iter().enumerate() {
            let (size, hash) = &release320.libs[i];
            let raw = checked_image(data, (*size, hash)).unwrap();
            assert!(matches!(raw, Cow::Owned(_)));
            assert!(raw.starts_with(b"\x7fELF"));
        }
        assert_eq!(RELEASE320_RESOURCES, BRIDGE_RESOURCES);
        assert_eq!(catalog::resource_lib(path), Some(catalog::SIMULATION_RESOURCE));
        assert_ne!(release320.libs[1], bridge.libs[1]);
        assert!(checked_image(BRIDGE, catalog::RELEASE320_LIB).is_err());
        r.campfire_preview321 = true;
        let mut saved = serde_json::to_value(&r).unwrap();
        let trial: Room = serde_json::from_value(saved.clone()).unwrap();
        assert_eq!(trial.campfire_build(), Some(CampfireBuild::Preview321));
        assert!(trial.supports_resource_sharing());
        summary.campfire_preview321.version = CAMPFIRE_PREVIEW321_VERSION.into();
        assert_eq!(summary.package_for(&trial).version, "3.2.1");
        saved.as_object_mut().unwrap().remove("campfire_preview321");
        let old: Room = serde_json::from_value(saved).unwrap();
        assert_eq!(old.campfire_build(), Some(CampfireBuild::Release320));
        let path = std::path::Path::new(catalog::PREVIEW321_DIR);
        let preview = catalog::manifest(path).unwrap();
        assert_eq!(preview.games, upstream.games);
        assert_eq!(catalog::resource_lib(path), Some(catalog::PREVIEW321_RESOURCE));
        assert!(checked_image(PREVIEW321_RESOURCES, catalog::PREVIEW321_RESOURCE).is_ok());
        assert!(checked_image(RELEASE320_RESOURCES, catalog::PREVIEW321_RESOURCE).is_err());
        for (i, data) in [PREVIEW321_LOADER, PREVIEW321].into_iter().enumerate() {
            let (size, hash) = &preview.libs[i];
            let raw = checked_image(data, (*size, hash)).unwrap();
            assert!(raw.starts_with(b"\x7fELF"));
            assert_ne!(preview.libs[i], release320.libs[i]);
        }
        r.campfire_preview321 = false;
        r.campfire_release320 = false;
        for (data, spec) in IMAGE.into_iter().zip(catalog::LIBS) {
            let lib = checked_image(data, spec).unwrap();
            assert!(lib.starts_with(b"\x7fELF"));
        }
        r.campfire_simulation = false;
        assert_eq!(r.campfire_build(), Some(CampfireBuild::Memory));
        r.engine = GameEngine::Stock;
        assert!(r.campfire_build().is_none());
        assert!(!r.uses_campfire());
    }
}
