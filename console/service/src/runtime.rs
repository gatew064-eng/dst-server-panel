use crate::{Any, Layout};
use camp_core::*;
use std::{
    collections::BTreeMap,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{self, SyncSender},
        Arc, Mutex,
    },
    thread,
};
struct Handle {
    send: SyncSender<Action>,
    status: Arc<Mutex<Status>>,
    restart: Arc<AtomicBool>,
}
#[derive(Default)]
pub struct Runtime {
    rooms: Mutex<BTreeMap<u32, Handle>>,
}
impl Runtime {
    pub fn active(&self) -> Vec<u32> {
        self.rooms
            .lock()
            .unwrap()
            .iter()
            .filter(|(_, h)| h.status.lock().unwrap().active)
            .map(|(id, _)| *id)
            .collect()
    }
    pub fn status(&self, id: u32) -> Status {
        self.rooms
            .lock()
            .unwrap()
            .get(&id)
            .map(|h| h.status.lock().unwrap().clone())
            .unwrap_or_else(|| Status::stopped(id))
    }
    pub fn forget(&self, id: u32) {
        self.rooms.lock().unwrap().remove(&id);
    }
    pub fn start(&self, layout: &Layout, r: Room) -> Any<()> {
        if self.status(r.id).active {
            return Err("此房间已在运行".into());
        }
        layout.check_start(&r, &self.active())?;
        let lease = layout.jobs.enter()?;
        layout.sync_files(&r)?;
        #[cfg(target_os = "linux")]
        let config = crate::history::configuration(&r);
        // Linux launches from the files just committed. Backups copy those
        // files from disk. No game process needs the editor's object graph.
        #[cfg(target_os = "linux")]
        let r = crate::resources::launch_room(r);
        let dir = layout.clone();
        let id = r.id;
        let (send, events) = mpsc::sync_channel(20);
        let current = Arc::new(Mutex::new(Status {
            room: id,
            phase: "starting".into(),
            message: "正在准备启动".into(),
            active: true,
            ..Default::default()
        }));
        let restart = Arc::new(AtomicBool::new(false));
        let saved = Handle {
            send,
            status: current.clone(),
            restart: restart.clone(),
        };
        self.rooms.lock().unwrap().insert(id, saved);
        thread::spawn(move || {
            let _lease = lease;
            let push = |mut st: Status| {
                st.active = true;
                *current.lock().unwrap() = st;
            };
            loop {
                let run = (|| -> Any<Status> {
                    if r.backup_on_start && dir.has_save(&r) {
                        push(Status {
                            room: id,
                            phase: "starting".into(),
                            message: "正在进行启动前备份".into(),
                            ..Default::default()
                        });
                        dir.backup(&r, "启动前备份")?;
                    }
                    #[cfg(windows)]
                    {
                        crate::guest::run(&dir, &r, &events, push)
                    }
                    #[cfg(target_os = "linux")]
                    {
                        native(&dir, &r, &events, push, config)
                    }
                })();
                let mut end = match run {
                    Ok(done) => done,
                    Err(e) => {
                        let mut state = current.lock().unwrap().clone();
                        state.phase = "failed".into();
                        state.message = e.to_string();
                        state
                    }
                };
                if end.phase == "stopped" && restart.swap(false, Ordering::SeqCst) {
                    continue;
                }
                end.active = false;
                if let Ok(raw) = serde_json::to_vec(&end) {
                    let _ = crate::storage::store(
                        &dir.root.join("logs").join(format!("{id}.json")),
                        &raw,
                    );
                }
                *current.lock().unwrap() = end;
                break;
            }
        });
        Ok(())
    }
    pub fn send(&self, id: u32, mut a: Action) -> Any<()> {
        let rooms = self.rooms.lock().unwrap();
        let h = rooms.get(&id).ok_or("房间未运行")?;
        let mut st = h.status.lock().unwrap();
        if !st.active {
            return Err("房间未运行".into());
        }
        match a.op.as_str() {
            "stop" | "restart" => {
                let restarting = a.op == "restart";
                a.op = "stop".into();
                h.restart.store(restarting, Ordering::SeqCst);
                st.phase = "stopping".into();
                st.message = if restarting {
                    "正在安全重启"
                } else {
                    "等待保存并停服"
                }
                .into();
            }
            "start-shard" | "stop-shard"
                if a.world == "Caves" && st.shards.first().is_some_and(|s| s.state == "ready") =>
            {
                if a.op == "stop-shard" && st.shards.get(1).is_some_and(|s| !s.players.is_empty()) {
                    return Err("洞穴中还有玩家，暂时无法停用".into());
                }
            }
            "save" | "players" if st.shards.first().is_some_and(|s| s.state == "ready") => {}
            "announce"
                if !a.text.trim().is_empty()
                    && a.text.chars().count() <= 180
                    && !a.text.chars().any(char::is_control) => {}
            "kick"
                if valid_key(&a.text)
                    && a.text.starts_with("KU_")
                    && WORLDS.contains(&a.world.as_str()) => {}
            _ => return Err("当前状态下无法执行此操作，或输入无效".into()),
        }
        if a.world.len() > 12 || a.text.len() > 768 {
            return Err("指令内容过长".into());
        }
        h.send.try_send(a).map_err(|_| "管理队列繁忙，请稍后再试")?;
        Ok(())
    }
    pub fn shutdown(&self) {
        for id in self.active() {
            let _ = self.send(id, Action::named("stop"));
        }
    }
}
#[cfg(target_os = "linux")]
fn native(
    layout: &Layout,
    r: &Room,
    events: &mpsc::Receiver<Action>,
    mut push: impl FnMut(Status),
    config: [u8; 16],
) -> Any<Status> {
    use crate::engine::*;
    if r.auto_mods && r.enabled_mods().next().is_some() {
        push(Status {
            room: r.id,
            phase: "starting".into(),
            message: "开服前正在同步创意工坊".into(),
            ..Default::default()
        });
    }
    let prep = layout.before_launch(r);
    while let Ok(action) = events.try_recv() {
        if action.op == "stop" {
            return Ok(Status::stopped(r.id));
        }
    }
    let p = Paths {
        skip_mod_update: prep?,
        sj_dir: layout.room_engine_dir(r),
        game: layout.game.clone(),
        root: layout.root.clone(),
        guest: false,
    };
    let engine_id = if r.engine == GameEngine::StarveJit {
        crate::catalog::manifest(&p.sj_dir)?.version
    } else {
        String::from("stock")
    };
    let mut engine = Engine::begin(p, r)?;
    let key =
        crate::history::environment(config, &engine.state, &engine_id, &layout.mod_revisions(r));
    let mut history = crate::history::Recorder::open(
        layout
            .root
            .join("logs")
            .join(format!("performance-{}.json", r.id)),
        r,
        key,
    );
    loop {
        engine.step();
        history.update(&mut engine.state, now());
        let st = engine.state.clone();
        if !st.active {
            return Ok(st);
        }
        push(st);
        match events.recv_timeout(engine.poll_interval()) {
            Ok(a) => {
                if let Err(e) = engine.command(&a) {
                    let mut s = engine.state.clone();
                    s.message = e.to_string();
                    push(s);
                }
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                engine.command(&Action::named("stop"))?;
                thread::sleep(std::time::Duration::from_millis(300));
            }
            _ => {}
        }
    }
}
