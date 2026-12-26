//! Serialized maintenance work. No resident schedulers or periodic network requests.
//! The HTTP lock covers admission, not network I/O. Blocking work uses one
//! background thread, with commands bounded and isolated from the game.
use super::{storage, Any, Layout};
use camp_core::*;
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        Arc, Mutex,
    },
};
#[cfg(target_os = "linux")]
mod download;
mod fetch;
mod library;
#[cfg(unix)]
mod mirror;
pub(crate) use library::search;
#[cfg(target_os = "linux")]
mod panel;
mod releases;
#[cfg(target_os = "linux")]
mod steam;
#[cfg(target_os = "linux")]
mod workshop;
#[derive(Default)]
pub struct Jobs {
    state: Mutex<Maintenance>,
    cancelled: AtomicBool,
    closing: AtomicBool,
    rooms: AtomicUsize,
    #[cfg(target_os = "linux")]
    pub(crate) restart: tokio::sync::Notify,
    restarting: AtomicBool,
}
pub(crate) struct Lease(Arc<Jobs>);
impl Drop for Lease {
    fn drop(&mut self) {
        self.0.rooms.fetch_sub(1, Ordering::SeqCst);
    }
}
impl Jobs {
    pub fn enter(self: &Arc<Self>) -> Any<Lease> {
        let s = self.state.lock().unwrap();
        if s.busy || self.closing.load(Ordering::SeqCst) {
            return Err("维护期间暂时不能开服".into());
        }
        self.rooms.fetch_add(1, Ordering::SeqCst);
        Ok(Lease(self.clone()))
    }
    pub fn invalidate(&self) {
        self.state.lock().unwrap().release = None;
    }
    pub fn busy(&self) -> bool {
        self.state.lock().unwrap().busy
    }
    pub fn status(&self) -> Maintenance {
        let mut state = self.state.lock().unwrap().clone();
        #[cfg(target_os = "linux")]
        {
            crate::panel_boot::describe(&mut state.panel);
            state.panel.mirror = mirror::label();
        }
        #[cfg(not(target_os = "linux"))]
        {
            state.panel.running = env!("CARGO_PKG_VERSION").into();
        }
        state
    }
    pub fn restarting(&self) -> bool {
        self.restarting.load(Ordering::SeqCst)
    }
    pub fn panel_busy(&self) -> bool {
        let s = self.state.lock().unwrap();
        self.restarting() || s.busy && matches!(s.op.as_str(), "panel-update" | "panel-rollback")
    }
    #[cfg(target_os = "linux")]
    fn request_restart(&self) {
        self.restarting.store(true, Ordering::SeqCst);
        self.closing.store(true, Ordering::SeqCst);
        self.restart.notify_one();
    }
    pub fn stop_all(&self) {
        self.closing.store(true, Ordering::SeqCst);
        self.cancelled.store(true, Ordering::SeqCst);
    }
    pub fn cancel(&self, auto: Option<u32>) -> Any<()> {
        let mut s = self.state.lock().unwrap();
        if !s.busy || !s.cancellable || auto.is_some_and(|id| s.op != "auto" || s.room != id) {
            return Err("当前没有可取消的任务".into());
        }
        self.cancelled.store(true, Ordering::SeqCst);
        s.cancellable = false;
        s.stage = "正在取消，等待子进程退出".into();
        Ok(())
    }
    fn reserve(&self, op: &str, room: u32) -> Any<()> {
        let mut s = self.state.lock().unwrap();
        if s.busy || self.closing.load(Ordering::SeqCst) {
            return Err("已有任务正在执行".into());
        }
        let live = self.rooms.load(Ordering::SeqCst);
        if op != "panel-check" && live > usize::from(op == "auto") {
            return Err("请先停止全部房间，再维护共用文件".into());
        }
        self.cancelled.store(false, Ordering::SeqCst);
        let release = if op == "check" || op == "install" {
            None
        } else {
            s.release.take()
        };
        let mut panel = std::mem::take(&mut s.panel);
        if op == "panel-check" {
            panel.release = None;
        }
        *s = Maintenance {
            panel,
            op: op.into(),
            busy: true,
            cancellable: true,
            room,
            stage: "正在准备".into(),
            release,
            ..Default::default()
        };
        Ok(())
    }
    fn finish(&self, result: Result<String, String>) {
        let mut s = self.state.lock().unwrap();
        s.busy = false;
        s.cancellable = false;
        s.failed = result.is_err();
        s.steam_progress = None;
        s.stage = result.unwrap_or_else(|e| e);
        if s.stage.len() > 800 {
            s.stage = s.stage.chars().take(200).collect()
        }
    }
    fn stage(&self, msg: impl Into<String>) {
        let mut s = self.state.lock().unwrap();
        if self.cancelled.load(Ordering::SeqCst) && !s.cancellable {
            return;
        }
        s.steam_progress = None;
        let msg = msg.into();
        if s.entries.last() != Some(&msg) {
            if s.entries.len() >= 10 {
                s.entries.remove(0);
            }
            s.entries.push(msg.clone());
        }
        s.stage = msg;
    }
    fn check(&self) -> Any<()> {
        if self.cancelled.load(Ordering::SeqCst) || self.closing.load(Ordering::SeqCst) {
            Err("操作已取消".into())
        } else {
            Ok(())
        }
    }
    #[cfg(unix)]
    fn commit(&self) -> Any<()> {
        let mut s = self.state.lock().unwrap();
        self.check()?;
        s.cancellable = false;
        Ok(())
    }
}
struct Scratch(PathBuf);
impl Scratch {
    fn new(parent: &Path) -> Any<Self> {
        if parent.is_symlink() {
            return Err("临时目录不能是链接".into());
        }
        fs::create_dir_all(parent)?;
        let p = parent.join(format!(".job-{}", storage::random()?));
        fs::create_dir(&p)?;
        Ok(Self(p))
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
impl Layout {
    pub fn maintenance(&self, rooms: &[Room]) -> Maintenance {
        let mut s = self.jobs.status();
        s.library = library::cached(self, rooms);
        #[cfg(unix)]
        {
            s.server_dir = self.game.display().to_string();
            s.steam_ready = steam::executable(self).is_file();
            s.steam_hint = steam::prereqs(self)
                .err()
                .map(|e| e.to_string())
                .unwrap_or_default();
            s.disk_mib = steam::disk(&self.root);
            s.mods = workshop::inventory(self, rooms, &mut s);
        }
        #[cfg(windows)]
        {
            s.server_dir = "工作区 Ubuntu 离线镜像".into();
            for m in rooms
                .iter()
                .flat_map(|r| &r.mods)
                .filter(|m| built_in(&m.id))
            {
                s.mods.insert(m.id.clone(), 0);
            }
        }
        s
    }
    pub fn submit(&self, id: u32, action: Action) -> Any<Maintenance> {
        let op = action.op.as_str();
        if op == "cancel" {
            self.jobs.cancel(None)?;
            return Ok(self.jobs.status());
        }
        if !matches!(
            op,
            "install"
                | "mods"
                | "details"
                | "check"
                | "upgrade"
                | "rollback"
                | "panel-check"
                | "panel-update"
                | "panel-rollback"
        ) {
            return Err("未知维护操作".into());
        }
        if cfg!(windows) && !matches!(op, "check" | "details") {
            return Err("本机离线版仅可检查正式版，安装和更新请在原生 Ubuntu 上执行".into());
        }
        let room = if op == "details" {
            let r = self.read(id, false)?;
            validate_room(&r)?;
            if r.mods.is_empty() {
                return Err("请先添加模组并保存配置".into());
            }
            Some(r)
        } else if op == "mods" && !self.root.join("workshop/recovery.json").exists() {
            let r = self.read(id, false)?;
            validate_room(&r)?;
            if r.enabled_mods().next().is_none() {
                return Err("当前房间没有启用工坊模组".into());
            }
            Some(r)
        } else {
            None
        };
        self.jobs.reserve(op, id)?;
        let layout = self.clone();
        if let Err(e) = std::thread::Builder::new()
            .name("camp-maintenance".into())
            .spawn(move || {
                let result = layout
                    .run_maintenance(room, action)
                    .map_err(|e| e.to_string());
                layout.jobs.finish(result);
            })
        {
            self.jobs.finish(Err(e.to_string()));
            return Err(e.into());
        }
        Ok(self.jobs.status())
    }
    fn run_maintenance(&self, _room: Option<Room>, action: Action) -> Any<String> {
        self.jobs.check()?;
        match action.op.as_str() {
            #[cfg(target_os = "linux")]
            "panel-check" | "panel-update" | "panel-rollback" => panel::run(self, &action),
            "check" => releases::check(self),
            "details" => library::refresh(self, &_room.ok_or("无房间")?),
            #[cfg(unix)]
            "upgrade" => releases::upgrade(self, &action.text),
            #[cfg(unix)]
            "rollback" => {
                self.jobs.commit()?;
                let v = self.rollback()?;
                self.jobs.state.lock().unwrap().release = None;
                Ok(v)
            }
            #[cfg(unix)]
            "install" => steam::install(self, download::Profile::parse(&action.text)?),
            #[cfg(unix)]
            "mods" => {
                if let Some(room) = _room {
                    workshop::sync(self, &room, false)
                } else {
                    self.jobs.commit()?;
                    workshop::recover(self)?;
                    Ok("已完成中断的工坊文件切换".into())
                }
            }
            _ => Err("当前平台不支持此操作".into()),
        }
    }
    #[cfg(unix)]
    pub(crate) fn before_launch(&self, r: &Room) -> Any<bool> {
        if r.enabled_mods().next().is_none() {
            return Ok(false);
        }
        if !r.auto_mods {
            return Ok(workshop::synced(self, r));
        }
        match self.jobs.reserve("auto", r.id) {
            Ok(()) => (),
            Err(_) if self.jobs.rooms.load(Ordering::SeqCst) > 1 && workshop::present(self, r) => {
                return Ok(true)
            }
            Err(e) => return Err(e),
        }
        let result = workshop::sync(self, r, true).map_err(|e| e.to_string());
        self.jobs.finish(result.clone());
        result.map(|_| true).map_err(Into::into)
    }
    #[cfg(target_os = "linux")]
    pub(crate) fn mod_revisions(&self, r: &Room) -> Vec<(u64, String)> {
        workshop::revisions(self, r)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn selection_and_legacy_defaults() {
        let mut r = Room::new(1);
        r.same_mods = false;
        r.mods = vec![
            Mod {
                id: "11111".into(),
                master: true,
                caves: true,
                ..Default::default()
            },
            Mod {
                id: "22222".into(),
                caves: true,
                ..Default::default()
            },
            Mod {
                id: "33333".into(),
                ..Default::default()
            },
        ];
        assert_eq!(r.enabled_mods().count(), 2);
        r.caves = false;
        assert_eq!(r.enabled_mods().count(), 1);
        assert!(r.auto_mods);
        let prev: Room = serde_json::from_str(r#"{"id":1,"engine":"stock"}"#).unwrap();
        assert!(!prev.auto_mods && prev.engine == GameEngine::Stock);
        let jobs = Jobs::default();
        jobs.reserve("check", 1).unwrap();
        assert!(jobs.reserve("mods", 1).is_err());
        jobs.finish(Ok("ready".into()));
        assert!(!jobs.busy());
    }
}

impl Layout {
    pub fn add_download(&self, id: u32, request: AddItem) -> Any<Maintenance> {
        #[cfg(windows)]
        {
            let _ = (id, request);
            Err("Windows 为离线演示环境，请连接 Ubuntu 面板下载".into())
        }
        #[cfg(target_os = "linux")]
        {
            self.available()?;
            let mut room = self.read(id, false)?;
            room.add_workshop_item(&request)?;
            self.jobs.reserve("add", id)?;
            self.jobs.state.lock().unwrap().item = request.id.clone();
            let p = self.clone();
            let task = std::thread::Builder::new()
                .name("workshop-add".into())
                .spawn(move || {
                    let outcome = (|| -> Any<String> {
                        // Only fetch the requested item. Don't update unrelated mods
                        // or write an enabled entry into the room on download failure.
                        let mut subset = room.clone();
                        subset.mods.retain(|item| item.id == request.id);
                        workshop::sync(&p, &subset, false)?;
                        if !workshop::present(&p, &subset) {
                            return Err("未找到完整模组，房间配置保持不变".into());
                        }
                        p.jobs.commit()?;
                        p.jobs.stage("下载已核对，正在保存房间配置");
                        p.save(room)?;
                        Ok(format!("工坊 {} 已就绪并启用，可打开配置", request.id))
                    })();
                    p.jobs.finish(outcome.map_err(|e| e.to_string()));
                });
            if let Err(e) = task {
                self.jobs.finish(Err(e.to_string()));
                return Err(e.into());
            }
            Ok(self.jobs.status())
        }
    }
}
