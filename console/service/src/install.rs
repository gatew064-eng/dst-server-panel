//! The loader and all three VM images are embedded in the manager. Repair never
//! downloads executable content or touches the official server directory.
use crate::{catalog, storage, Any, Layout};
use camp_core::*;
use sha2::{Digest, Sha256};
use std::{fs, path::PathBuf};
#[derive(Default, Clone, serde::Serialize, serde::Deserialize)]
struct Selection {
    active: String,
    previous: Option<String>,
}

const IMAGE: [&[u8]; 2] = [
    include_bytes!("../../../engines/StarveJIT-1.2.12/libstarvejit_dst.so"),
    include_bytes!("../../../engines/StarveJIT-1.2.12/libstarvejit.so"),
];
const BASE: &[u8] = include_bytes!(concat!(
    "../../../engines/Campfire-",
    camp_core::campfire_base_version!(),
    "/libstarvejit.so"
));
const MEMORY: &[u8] = include_bytes!(concat!(
    "../../../engines/Campfire-",
    camp_core::campfire_memory_version!(),
    "/libstarvejit.so"
));
const RESOURCES: &[u8] = include_bytes!(concat!(
    "../../../engines/Campfire-",
    camp_core::campfire_memory_version!(),
    "/libcamp_resources.so"
));
const CAMPFIRE: &[u8] = include_bytes!(concat!(
    "../../../engines/Campfire-",
    camp_core::campfire_vm_version!(),
    "/libstarvejit.so"
));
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
    pub(crate) fn install_campfire(&self, build: CampfireBuild) -> Any<()> {
        if !cfg!(target_os = "linux") {
            return Err("营火版仅支持原生 Linux x86-64 专服".into());
        }
        let (dir, lib) = catalog::bundled(build);
        let image = match build {
            CampfireBuild::Base => BASE,
            CampfireBuild::Preview => CAMPFIRE,
            CampfireBuild::Memory => MEMORY,
        };
        self.write_pair(
            self.root.join(dir),
            [IMAGE[0], image],
            [catalog::LIBS[0], lib],
        )
    }
    fn write_pair(&self, dir: PathBuf, images: [&[u8]; 2], libs: [(u64, &str); 2]) -> Any<()> {
        if dir.is_symlink() {
            return Err("引擎目录不能是符号链接".into());
        }
        for (data, (n, expected)) in images.into_iter().zip(libs) {
            if data.len() as u64 != n || format!("{:x}", Sha256::digest(data)) != expected {
                return Err("内嵌 StarveJIT 文件校验失败，请重新获取管理器".into());
            }
        }
        if dir.file_name().and_then(|n| n.to_str()) == Some(catalog::MEMORY_DIR) {
            if (RESOURCES.len() as u64, catalog::hash(RESOURCES).as_str()) != catalog::RESOURCE_LIB {
                return Err("营火原生资源库内嵌文件校验失败".into());
            }
            storage::store(&dir.join(catalog::RESOURCE_FILE), RESOURCES)?;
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
        self.check_image(build, &mut None)
    }
    pub(crate) fn packages(&self) -> (Package, Package, Package, Package) {
        // One snapshot per UI request. Never carry the executable digest
        // across requests or into the launch check of either world.
        let mut game = None;
        (
            self.check_image(None, &mut game),
            self.check_image(Some(CampfireBuild::Base), &mut game),
            self.check_image(Some(CampfireBuild::Preview), &mut game),
            self.check_image(Some(CampfireBuild::Memory), &mut game),
        )
    }
    fn check_image(
        &self,
        build: Option<CampfireBuild>,
        _game: &mut Option<(u64, String)>,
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
        if let Err(e) = catalog::verify(&dir) {
            out.issue = e;
            return out;
        }
        out.installed = true;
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
        assert_eq!(
            camp.libs[1],
            (CAMPFIRE.len() as u64, catalog::hash(CAMPFIRE))
        );
        assert_eq!(copy.campfire_build(), Some(CampfireBuild::Base));
        let base = catalog::manifest(std::path::Path::new(catalog::BASE_DIR)).unwrap();
        assert_eq!(base.games, upstream.games);
        assert_eq!(base.libs[1], (BASE.len() as u64, catalog::hash(BASE)));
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
        ).unwrap();
        assert_eq!(old.campfire_build(), Some(CampfireBuild::Preview));
        assert_eq!(old.campfire_build().unwrap().version(), "2.6.7");
        r.campfire_memory = true;
        let memory: Room = serde_json::from_value(serde_json::to_value(&r).unwrap()).unwrap();
        assert_eq!(memory.campfire_build(), Some(CampfireBuild::Memory));
        summary.campfire_memory.version = CAMPFIRE_MEMORY_VERSION.into();
        assert_eq!(summary.package_for(&memory).version, CAMPFIRE_MEMORY_VERSION);
        let (dir, lib) = catalog::bundled(CampfireBuild::Memory);
        assert_eq!(dir, format!("campfire-{CAMPFIRE_MEMORY_VERSION}"));
        assert_eq!(lib.0, MEMORY.len() as u64);
        assert_eq!(lib.1, catalog::hash(MEMORY));
        assert_eq!(catalog::RESOURCE_LIB.0, RESOURCES.len() as u64);
        assert_eq!(catalog::RESOURCE_LIB.1, catalog::hash(RESOURCES));
        let manifest = catalog::manifest(std::path::Path::new(dir)).unwrap();
        assert_eq!(manifest.libs[0], upstream.libs[0]);
        assert_eq!(manifest.games, upstream.games);
        assert_eq!(manifest.libs[1], (lib.0, lib.1.into()));
        r.engine = GameEngine::Stock;
        assert!(r.campfire_build().is_none());
        assert!(!r.uses_campfire());
    }
}
