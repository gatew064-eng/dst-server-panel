//! The loader and both VM images are embedded in the manager. Repair never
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
        if r.uses_campfire() {
            self.root.join(catalog::CAMPFIRE_DIR)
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
    pub(crate) fn install_campfire(&self) -> Any<()> {
        if !cfg!(target_os = "linux") {
            return Err("营火版仅支持原生 Linux x86-64 专服".into());
        }
        self.write_pair(
            self.root.join(catalog::CAMPFIRE_DIR),
            [IMAGE[0], CAMPFIRE],
            [catalog::LIBS[0], catalog::CAMPFIRE_LIB],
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
        self.package_image(false)
    }
    pub(crate) fn package_image(&self, campfire: bool) -> Package {
        self.check_image(campfire, &mut None)
    }
    pub(crate) fn package_pair(&self) -> (Package, Package) {
        // One snapshot per UI request. Never carry the executable digest
        // across requests or into the launch check of either world.
        let mut game = None;
        (
            self.check_image(false, &mut game),
            self.check_image(true, &mut game),
        )
    }
    fn check_image(&self, campfire: bool, _game: &mut Option<(u64, String)>) -> Package {
        let version = if campfire {
            CAMPFIRE_VM_VERSION
        } else {
            SJ_VERSION
        };
        let mut out = Package {
            version: version.into(),
            ..Default::default()
        };
        if campfire && !cfg!(target_os = "linux") {
            out.issue = "营火版仅支持原生 Linux x86-64 专服".into();
            return out;
        }
        let dir = if campfire {
            self.root.join(catalog::CAMPFIRE_DIR)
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
        r.engine = GameEngine::Stock;
        assert!(!r.uses_campfire());
    }
}
