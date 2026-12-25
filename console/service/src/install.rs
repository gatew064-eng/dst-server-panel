//! The two libraries are embedded verbatim in the manager. Repair never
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
        let dir = self.slot("");
        if dir.is_symlink() {
            return Err("引擎目录不能是符号链接".into());
        }
        for (data, (n, expected)) in IMAGE.into_iter().zip(catalog::LIBS) {
            if data.len() as u64 != n || format!("{:x}", Sha256::digest(data)) != expected {
                return Err("内嵌 StarveJIT 文件校验失败，请重新获取管理器".into());
            }
        }
        for (name, bytes) in SJ_LIBS.into_iter().zip(IMAGE) {
            storage::store(&dir.join(name), bytes)?;
        }
        self.select_engine(String::new())
    }
    pub(crate) fn restore_bundled(&self) -> Any<()> {
        self.install_engine()?;
        self.jobs.invalidate();
        Ok(())
    }
    pub(crate) fn package(&self) -> Package {
        let mut out = Package {
            version: SJ_VERSION.into(),
            ..Default::default()
        };
        let dir = self.sj_dir();
        if let Ok(s) = self.selection() {
            if let Some(k) = s.previous {
                if let Ok(m) = catalog::manifest(&self.slot(&k)) {
                    out.previous = m.version;
                }
            }
        }
        match catalog::manifest(&dir) {
            Ok(m) => {
                out.version = m.version;
                out.builds = m.games.into_iter().map(|g| g.0).collect();
            }
            Err(e) => {
                out.issue = e;
                return out;
            }
        }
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
            match catalog::identify(&self.game, &dir) {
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
