//! Shared Linux supervisor. An instance owns only the two children it started.
use camp_core::*;
use std::{
    fs::{self, File},
    io::{self, Read, Seek, SeekFrom, Write},
    os::unix::process::CommandExt,
    path::PathBuf,
    process::{Child, Command, Stdio},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
pub type R<T> = Result<T, Box<dyn std::error::Error + Send + Sync>>;
use crate::catalog::{self, GAME};
use crate::resources;
pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
pub struct Paths {
    pub sj_dir: PathBuf,
    pub game: PathBuf,
    pub root: PathBuf,
    pub guest: bool,
    pub skip_mod_update: bool,
}
impl Paths {
    pub fn folder(&self, r: &Room) -> PathBuf {
        if self.guest {
            self.root.join("Camp/World")
        } else {
            self.root.join("rooms").join(r.folder())
        }
    }
    fn log(&self, r: &Room, i: usize) -> PathBuf {
        self.root
            .join("logs")
            .join(format!("{}-{}.log", r.id, WORLDS[i]))
    }
    fn prepare(&self, r: &Room) -> R<String> {
        if !self.game.join(GAME).is_file() {
            return Err("未找到官方 Linux x64 服务端".into());
        }
        fs::create_dir_all(self.root.join("logs"))?;
        Ok(match r.engine {
            GameEngine::StarveJit => catalog::identify(&self.game, &self.sj_dir)?,
            GameEngine::Stock => catalog::reported(&self.game),
        })
    }

    // Launch the real executable directly. Only the selected child receives
    // the Linux preload, never SteamCMD, the panel or another room.
    fn game_command(&self, engine: GameEngine, build: &str) -> R<Command> {
        let exe = self.game.join(GAME);
        let bin = exe.parent().ok_or("缺少 bin64")?;
        let mut cmd = Command::new(&exe);
        cmd.current_dir(bin);
        if !self.guest {
            cmd.process_group(0);
        }
        for (var, _) in std::env::vars_os() {
            let key = var.to_string_lossy();
            if key.starts_with("STARVEJIT_") || key.starts_with("DST_RUST_") {
                cmd.env_remove(var);
            }
        }
        cmd.env_remove("LD_PRELOAD").env_remove("LD_AUDIT");
        let mut libs = vec![
            bin.join("lib64"),
            bin.to_path_buf(),
            self.game.join("linux64"),
        ];
        if engine == GameEngine::StarveJit {
            if catalog::identify(&self.game, &self.sj_dir)? != build {
                return Err("分片启动期间专服发生更新，请保存并重启房间".into());
            }
            catalog::loader_path(&self.sj_dir)?;
            catalog::verify(&self.sj_dir)?;
            libs.insert(0, self.sj_dir.clone());
            cmd.env("LD_PRELOAD", self.sj_dir.join(SJ_LIBS[0]))
                .env("STARVEJIT_DST_JIT", "1")
                .env("STARVEJIT_DST_PLUGINS", "0")
                .env("STARVEJIT_REPORTS", "0");
        }
        cmd.env("LD_LIBRARY_PATH", std::env::join_paths(libs)?);
        Ok(cmd)
    }
}
fn read_num(src: &str, field: &str) -> u64 {
    src.lines()
        .find_map(|s| s.strip_prefix(field))
        .and_then(|s| s.split_whitespace().next())
        .and_then(|s| s.parse().ok())
        .unwrap_or(0)
}
fn load(pid: u32) -> (u64, u64, Option<u64>, Option<usize>) {
    let txt = fs::read_to_string(format!("/proc/{pid}/stat")).unwrap_or_default();
    let (ticks, cpu) = txt
        .rsplit_once(") ")
        .map(|(_, s)| {
            // Field 3 follows the final ') '. utime + stime are 14 and
            // 15. The last CPU of the process leader is field 39.
            let mut f = s.split_ascii_whitespace();
            let user = f.nth(11).and_then(|v| v.parse::<u64>().ok()).unwrap_or(0);
            let sys = f.next().and_then(|v| v.parse::<u64>().ok()).unwrap_or(0);
            (
                user.saturating_add(sys),
                f.nth(23).and_then(|v| v.parse().ok()),
            )
        })
        .unwrap_or_default();
    let txt = fs::read_to_string(format!("/proc/{pid}/schedstat")).unwrap_or_default();
    let mut f = txt.split_ascii_whitespace();
    let ns = f.next().and_then(|v| v.parse().ok()).unwrap_or(0);
    let queued = f.next().and_then(|v| v.parse().ok());
    (ticks, ns, queued, cpu)
}
// Only a launch receipt from this shard can confirm the selected engine.
// A world reaching "ready", an installed library or a log mentioning a
// mod name containing "StarveJIT" is not such a receipt.
fn observe(s: &mut Shard, line: &str, build: &str) {
    // The resource worker may finish after the world is ready. Its numeric
    // counters are informational only and cannot promote the JIT load state.
    if s.resource_requested {
        if let Some(receipt) = line.strip_prefix("[camp-native] ") {
            match receipt {
                "enabled 1" => s.resource_enabled = Some(true),
                "enabled 0" | "unsupported build 1" => s.resource_enabled = Some(false),
                "resource archive role 2" if s.resource_enabled == Some(true) => {
                    s.resource_received = true;
                }
                _ if s.resource_enabled == Some(true) => {
                    if let Some(n) = receipt.strip_prefix("packed net saving KiB ") {
                        if let Ok(kib) = n.parse::<u32>() {
                            s.resource_saved_kib = Some(kib);
                        }
                    } else if let Some(n) = receipt.strip_prefix("resource archive exact records ")
                    {
                        if let Ok(records) = n.parse::<u32>() {
                            s.resource_archive_records = Some(records);
                        }
                    }
                }
                _ => {}
            }
            return;
        }
    }
    if s.engine == LoadState::Stock || s.state != "starting" {
        return;
    }
    if let Some(data) = line.strip_prefix("[StarveJIT] Injected into DST Dedicated Server (build ")
    {
        if let Some((id, rest)) = data.split_once("): ") {
            if let Some((count, flag)) =
                rest.split_once(" Lua 5.1 C API entrypoints redirected -> StarveJIT (JIT=")
            {
                if id == build
                    && count.parse::<u32>().is_ok_and(|n| n > 0)
                    && matches!(flag, "ON)" | "OFF)")
                {
                    s.detected_build = id.to_owned();
                    s.engine = if flag == "ON)" {
                        LoadState::Enabled
                    } else {
                        LoadState::Disabled
                    };
                    s.engine_note = format!("专服 {id} · 已接管 {count} 个 Lua 接口");
                } else {
                    s.engine = LoadState::Rejected;
                    s.engine_note = "回执中的构建或 Lua 接口数异常".into();
                }
            }
        }
    } else if let Some(data) = line.strip_prefix("[StarveJIT] Engine opts (Linux Server ") {
        if let Some((id, details)) = data.split_once("): ") {
            s.native_opts = id == build
                && !details.is_empty()
                && !details.contains("disabled")
                && !details.contains("failed");
        }
    } else if line.starts_with("[StarveJIT] Abort inject:")
        || line.starts_with("[StarveJIT] mprotect RWX failed")
        || (line.starts_with("ERROR: ld.so:") && line.contains("libstarvejit_dst.so"))
    {
        s.engine = LoadState::Rejected;
        s.engine_note = "引擎加载失败，请检查安装或停服切回原版".into();
    }
}
#[cfg(test)]
#[test]
fn native_receipts_are_optional_and_independent_of_jit() {
    let mut s = Shard {
        engine: LoadState::Pending,
        state: "running".into(),
        ..Default::default()
    };
    observe(&mut s, "[camp-native] enabled 1", "768999");
    assert_eq!(s.resource_enabled, None);
    s.resource_requested = true;
    observe(&mut s, "[camp-native] enabled 1", "768999");
    observe(&mut s, "[camp-native] packed net saving KiB 512", "768999");
    observe(&mut s, "[camp-native] resource archive role 1", "768999");
    assert!(!s.resource_received);
    observe(&mut s, "[camp-native] resource archive role 2", "768999");
    observe(
        &mut s,
        "[camp-native] resource archive exact records 52",
        "768999",
    );
    observe(
        &mut s,
        "[camp-native] resource archive exact records -1",
        "768999",
    );
    assert!(s.resource_received);
    assert_eq!(s.resource_archive_records, Some(52));
    assert_eq!(s.resource_saved_kib, Some(512));
    assert_eq!(s.engine, LoadState::Pending);
}

// All bundled variants use the upstream loader. Its JIT=ON message does not say
// which VM actually satisfied the dependency. Check the executable mappings
// once per launch, against the exact files this supervisor just verified.
fn mapped_campfire(pid: u32, dir: &std::path::Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    if !matches!(
        dir.file_name().and_then(|p| p.to_str()),
        Some(
            catalog::CAMPFIRE_DIR
                | catalog::BASE_DIR
                | catalog::MEMORY_DIR
                | catalog::SIMULATION_DIR
                | catalog::QUERY_DIR
                | catalog::SCENE_DIR
                | catalog::MOTION_DIR
                | catalog::HUNT_DIR
                | catalog::FLOW_DIR
                | catalog::DELTA_DIR
                | catalog::CYCLE_DIR
                | catalog::PULSE_DIR
                | catalog::RANGE_DIR
                | catalog::TIMER_DIR
                | catalog::NURSERY_DIR
                | catalog::BRIDGE_DIR
                | catalog::RELEASE320_DIR
                | catalog::PREVIEW321_DIR
        )
    ) {
        return false;
    }
    let Ok(maps) = fs::read_to_string(format!("/proc/{pid}/maps")) else {
        return false;
    };
    SJ_LIBS.iter().all(|file| {
        let Ok(path) = fs::canonicalize(dir.join(file)) else {
            return false;
        };
        let Ok(meta) = fs::metadata(&path) else {
            return false;
        };
        let Some(name) = path.to_str() else {
            return false;
        };
        maps.lines()
            .filter(|line| line.ends_with(name))
            .any(|line| {
                let mut cols = line.split_ascii_whitespace();
                cols.nth(1)
                    .is_some_and(|v| v.as_bytes().get(2) == Some(&b'x'))
                    && cols.nth(2).and_then(|v| v.parse::<u64>().ok()) == Some(meta.ino())
                    && cols.next() == Some(name)
            })
    })
}
struct Process {
    child: Child,
    out: File,
    sample: Instant,
    ticks: u64,
    ns: u64,
    queued: Option<u64>,
    last_cpu: Option<usize>,
    readings: crate::telemetry::Readings,
    start: Instant,
    last_check: Instant,
    last_memory: Option<Instant>,
    frag: String,
    closing: bool,
    udp_failed: bool,
}
impl Process {
    fn send(&mut self, str: &str) -> io::Result<()> {
        let input = self.child.stdin.as_mut().ok_or(io::ErrorKind::BrokenPipe)?;
        writeln!(input, "{str}")?;
        input.flush()
    }
    fn inspect(
        &mut self,
        s: &mut Shard,
        r: &Room,
        i: usize,
        build: &str,
        scanned: &mut bool,
    ) -> io::Result<()> {
        self.readings.refresh(s);
        let pid = self.child.id();
        let dt = self.sample.elapsed().as_secs_f64();
        if dt >= 1.0 {
            let (ticks, ns, queued, last_cpu) = load(pid);
            s.cpu_sampled = self.ns > 0 && ns >= self.ns;
            self.last_cpu = last_cpu;
            s.wait = queued
                .zip(self.queued)
                .and_then(|(n, p)| n.checked_sub(p))
                .map(|delta| (delta as f64 / (1_000_000. * dt)).min(1000.).round() / 10.);
            self.queued = queued;
            let hz = unsafe { libc::sysconf(libc::_SC_CLK_TCK) }.max(1) as f64;
            s.cpu = (ticks.saturating_sub(self.ticks) as f64 * 1000.0 / (hz * dt)).round() / 10.;
            s.main = if s.cpu_sampled {
                (ns.saturating_sub(self.ns) as f64 / (1_000_000. * dt))
                    .min(1000.)
                    .round()
                    / 10.
            } else {
                0.
            };
            self.sample = Instant::now();
            self.ticks = ticks;
            self.ns = ns;
            // Walking the page tables is expensive on a modded process.
            // Sample CPU frequently, memory on its own slower clock.
            let seconds = resources::sample_period(s.paused, s.state == "starting");
            // Don't walk both multi-mod address spaces in one burst.
            // Under contention defer one pass by at most four seconds.
            let due = self.last_memory.map(|last| last.elapsed().as_secs());
            if !*scanned
                && due.is_none_or(|age| {
                    age >= seconds
                        && (s.main < 85. && s.wait.unwrap_or(0.) < 5. || age >= seconds + 4)
                })
            {
                *scanned = true;
                self.last_memory = Some(Instant::now());
                if let Ok(text) = fs::read_to_string(format!("/proc/{pid}/smaps_rollup")) {
                    let mib = |kb: u64| (kb as f64 / 102.4).round() / 10.;
                    s.pss = mib(read_num(&text, "Pss:"));
                    s.private_mib =
                        mib(read_num(&text, "Private_Clean:") + read_num(&text, "Private_Dirty:"));
                    s.swap_mib = mib(read_num(&text, "SwapPss:"));
                    s.memory_at = now();
                }
            }
        }
        let end = self.out.metadata()?.len();
        let pos = self.out.stream_position()?;
        if end == pos {
            return self.maybe_query(s);
        }
        // Preserve the early receipt across a burst of MOD startup output.
        if pos == 0 && end > 524288 && s.engine == LoadState::Pending {
            let mut prefix = vec![0; 32768];
            self.out.read_exact(&mut prefix)?;
            for line in String::from_utf8_lossy(&prefix).lines() {
                observe(s, line.trim(), build);
            }
        }
        if end < pos || end > pos + 524288 {
            self.out.seek(SeekFrom::Start(end.saturating_sub(524288)))?;
            self.frag.clear();
        }
        let bytes = if end < pos {
            end.min(524288)
        } else {
            (end - pos).min(524288)
        };
        let mut part = Vec::with_capacity(bytes as usize);
        Read::by_ref(&mut self.out)
            .take(bytes)
            .read_to_end(&mut part)?;
        let mut chunk = std::mem::take(&mut self.frag);
        chunk.push_str(&String::from_utf8_lossy(&part));
        if !chunk.ends_with('\n') {
            let j = chunk.rfind('\n').map(|n| n + 1).unwrap_or(0);
            self.frag = chunk.split_off(j);
            if self.frag.len() > 8192 {
                self.frag.clear()
            }
        }
        for l in chunk.lines() {
            let line = l.trim();
            if line.is_empty() {
                continue;
            }
            if self.readings.ingest(line, s, i) {
                continue;
            }
            observe(s, line, build);
            // This is only a registration message, never proof that a
            // player can get through the provider's UDP firewall.
            if i == 0
                && !r.offline
                && !r.lan
                && !s.registered
                && line
                    .rsplit_once("]: ")
                    .map_or(line, |(_, msg)| msg)
                    .starts_with("Server registered via ")
            {
                s.registered = true;
            }
            if line.contains("Sim paused") {
                self.readings.pause_transition(s);
                s.paused = true
            }
            if line.contains("Sim unpaused") {
                if s.paused {
                    self.readings.pause_transition(s);
                    self.last_check = Instant::now() - Duration::from_secs(20);
                    self.last_memory = None;
                }
                s.paused = false
            }
            // A binding failure can reset the game back to its frontend
            // without ending its process. This is not a long world load.
            if s.state == "starting"
                && line.ends_with("Unhandled exception during server startup: RakNet UDP startup failed: SOCKET_PORT_ALREADY_IN_USE (5)")
            {
                self.udp_failed = true;
                s.state = "failed".into();
            }
            if s.state == "starting"
                && (if i == 1 {
                    line.contains("secondary shard LUA is now ready!")
                } else {
                    line.contains("Validating portal")
                        || line.contains("Sim paused")
                        || line.contains("Sim unpaused")
                        || line.contains("Master shard LUA is now ready")
                        || line.contains("Dedicated Server started")
                        || line.contains("Server registered via")
                })
            {
                if s.engine == LoadState::Pending {
                    s.engine = LoadState::Unconfirmed;
                    s.engine_note = "游戏已就绪，未收到该分片的引擎加载回执".into();
                }
                s.state = "ready".into()
            }
            let lower = line.to_ascii_lowercase();
            if [
                "token",
                "password",
                "cluster_key",
                "auth_ticket",
                "session ticket",
            ]
            .iter()
            .any(|w| lower.contains(w))
            {
                continue;
            }
            let mut safe = line.to_owned();
            for k in [&r.password, &r.token, &r.shard_key] {
                if !k.is_empty() && safe.contains(k) {
                    safe = safe.replace(k, REDACT)
                }
            }
            let logs = std::sync::Arc::make_mut(&mut s.logs);
            if logs.len() == 28 {
                logs.remove(0);
            }
            logs.push(safe.chars().take(230).collect());
        }
        self.maybe_query(s)
    }
    fn maybe_query(&mut self, s: &Shard) -> io::Result<()> {
        if s.state == "ready"
            && !self.closing
            && self.last_check.elapsed()
                >= Duration::from_secs(if s.paused && s.days.is_some() && s.players.is_empty() {
                    48
                } else {
                    16
                })
        {
            self.query()?;
        }
        Ok(())
    }
    fn query(&mut self) -> io::Result<()> {
        self.last_check = Instant::now();
        let request = self.readings.query();
        self.send(&request)
    }
    fn close(&mut self, ready: bool) -> io::Result<()> {
        if self.closing || !ready {
            return Ok(());
        }
        self.send("c_shutdown(true)")?;
        self.closing = true;
        Ok(())
    }
}
pub struct Engine<'a> {
    paths: Paths,
    room: &'a Room,
    child: [Option<Process>; 2],
    pub state: Status,
    since: Instant,
    resource_pair: u64,
    cave_wanted: bool,
    exiting: bool,
    fault: String,
    manual: String,
    pending_save: Option<(Instant, [Option<String>; 2])>,
    placement: crate::placement::Placement,
}
impl<'a> Engine<'a> {
    pub fn poll_interval(&self) -> Duration {
        let idle = self.state.phase == "running"
            && self.pending_save.is_none()
            && self
                .state
                .shards
                .iter()
                .filter(|s| s.pid != 0)
                .all(|s| s.paused && s.players.is_empty());
        Duration::from_secs(if idle { 4 } else { 2 })
    }
    pub fn begin(p: Paths, r: &'a Room) -> R<Self> {
        let version = p.prepare(r)?;
        let st = Status {
            tuning: resources::profile(r, p.guest),
            room: r.id,
            active: true,
            phase: "starting".into(),
            message: "正在启动地面".into(),
            version,
            cpus: std::thread::available_parallelism()
                .map(|x| x.get() as u32)
                .unwrap_or(1),
            shards: WORLDS
                .iter()
                .map(|name| Shard {
                    name: name.to_string(),
                    state: "stopped".into(),
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        };
        let mut en = Self {
            paths: p,
            // Per-launch namespace, never derived from a login or cluster key.
            resource_pair: std::hash::BuildHasher::hash_one(
                &std::collections::hash_map::RandomState::new(),
                r.id,
            ),
            cave_wanted: r.caves,
            room: r,
            child: [None, None],
            state: st,
            since: Instant::now(),
            exiting: false,
            fault: String::new(),
            manual: String::new(),
            pending_save: None,
            placement: Default::default(),
        };
        en.spawn(0)?;
        Ok(en)
    }
    fn spawn(&mut self, i: usize) -> R<()> {
        let p = &self.paths;
        // Catch a port already held by another program or by the first
        // shard before allocating the second game process. The game itself
        // still owns the binding, so also handle a subsequent startup race.
        let port = self.room.world[i].port;
        let bind = if p.guest {
            std::net::Ipv4Addr::LOCALHOST
        } else {
            std::net::Ipv4Addr::UNSPECIFIED
        };
        if let Err(e) = std::net::UdpSocket::bind((bind, port)) {
            if e.kind() == io::ErrorKind::AddrInUse {
                return Err(format!(
                    "{} 游戏端口 UDP {port} 已被占用，请在世界设置中更换端口",
                    WORLDS[i]
                )
                .into());
            }
        }
        let path = p.log(self.room, i);
        let old = path.with_extension("prev.log");
        if path.exists() {
            fs::rename(&path, old)?
        }
        let log = File::create(&path)?;
        let read = File::open(&path)?;
        let mut cmd = p.game_command(self.room.engine, &self.state.version)?;
        resources::tune(&mut cmd, self.state.tuning);
        let resource_requested =
            resources::native_resources(self.room, p.guest, &self.state.version)
                && catalog::resource_lib(&p.sj_dir).is_some();
        if resource_requested {
            // game_command verified both files and the exact executable.
            let preload = std::env::join_paths([
                p.sj_dir.join(SJ_LIBS[0]),
                p.sj_dir.join(catalog::RESOURCE_FILE),
            ])?;
            cmd.env("LD_PRELOAD", preload).env("DST_RUST_NATIVE", "1");
            if self.cave_wanted {
                let side = if i == 0 { 'M' } else { 'C' };
                cmd.env(
                    "DST_RUST_PEER",
                    format!("{side}{:016x}", self.resource_pair),
                );
            }
        }
        if let Some(workers) = resources::physics_team(self.room, p.guest, self.state.cpus) {
            cmd.env("STARVEJIT_DST_OPT_BULLET_THREADS", workers.to_string());
        }
        if !p.guest && p.skip_mod_update {
            // The native preflight has already filled the shared UGC directory.
            cmd.arg("-skip_update_server_mods");
        }
        if p.guest || self.room.offline {
            cmd.args(["-offline", "-disabledatacollection"]);
        }
        if p.guest {
            cmd.args(["-bind_ip", "127.0.0.1"])
                .uid(1000)
                .gid(1000)
                .env("HOME", "/srv/home");
        }
        let name = if p.guest {
            "World".to_string()
        } else {
            self.room.folder()
        };
        cmd.arg("-console")
            .arg("-persistent_storage_root")
            .arg(&p.root)
            .args([
                "-conf_dir",
                if p.guest { "Camp" } else { "rooms" },
                "-cluster",
                &name,
                "-shard",
                WORLDS[i],
                "-ugc_directory",
            ])
            .arg(if p.guest {
                p.root.join("home/ugc")
            } else {
                p.root.join("ugc")
            })
            .stdin(Stdio::piped())
            .stderr(log.try_clone()?)
            .stdout(log);
        let child = cmd.spawn()?;
        let pid = child.id();
        self.child[i] = Some(Process {
            child,
            out: read,
            start: Instant::now(),
            sample: Instant::now(),
            ticks: 0,
            last_memory: None,
            ns: 0,
            queued: None,
            last_cpu: None,
            readings: Default::default(),
            closing: false,
            udp_failed: false,
            last_check: Instant::now() - Duration::from_secs(20),
            frag: String::new(),
        });
        self.state.shards[i] = Shard {
            name: WORLDS[i].into(),
            state: "starting".into(),
            pid,
            game_port: port,
            resource_requested,
            engine: if self.room.engine == GameEngine::Stock {
                LoadState::Stock
            } else {
                LoadState::Pending
            },
            ..Default::default()
        };
        Ok(())
    }
    fn snapshots(&self) -> [Option<String>; 2] {
        std::array::from_fn(|i| {
            let dir = self
                .paths
                .folder(self.room)
                .join(WORLDS[i])
                .join("save/session");
            let mut latest = None;
            for s in fs::read_dir(dir).ok()?.flatten() {
                if let Ok(iter) = fs::read_dir(s.path()) {
                    for f in iter.flatten() {
                        let name = f.file_name().to_string_lossy().into_owned();
                        if !name
                            .strip_suffix(".meta")
                            .is_some_and(|v| !v.is_empty() && v.bytes().all(|b| b.is_ascii_digit()))
                        {
                            continue;
                        }
                        if let Ok(at) = f.metadata().and_then(|m| m.modified()) {
                            if latest.as_ref().is_none_or(|(t, _)| at > *t) {
                                latest = Some((at, name))
                            }
                        }
                    }
                }
            }
            latest.map(|(_, n)| n)
        })
    }
    pub fn command(&mut self, act: &Action) -> R<()> {
        if act.op == "status" {
            return Ok(());
        }
        self.manual.clear();
        if act.op == "stop" {
            self.exiting = true;
            self.cave_wanted = false;
            return Ok(());
        }
        if self.exiting {
            return Err("正在关闭房间".into());
        }
        match act.op.as_str() {
            "stop-shard" if act.world == "Caves" => {
                if !self.state.shards[1].players.is_empty() {
                    return Err("洞穴仍有玩家，请先让玩家回到地面".into());
                }
                self.cave_wanted = false;
            }
            "start-shard" if self.room.caves && act.world == "Caves" => {
                self.cave_wanted = true;
                self.fault.clear()
            }
            "players" => {
                for (i, p) in self.child.iter_mut().enumerate() {
                    if self.state.shards[i].state == "ready" {
                        if let Some(p) = p {
                            p.query()?
                        }
                    }
                }
            }
            "save" | "announce" | "kick" => {
                let target = if act.op == "kick" && act.world == "Caves" {
                    1
                } else {
                    0
                };
                if self.state.shards[target].state != "ready" {
                    return Err("请等待世界就绪".into());
                }
                let code = match act.op.as_str() {
                    "save" => {
                        self.pending_save = Some((Instant::now(), self.snapshots()));
                        "c_save()".into()
                    }
                    "announce"
                        if !act.text.is_empty()
                            && act.text.chars().count() <= 180
                            && !act.text.chars().any(char::is_control) =>
                    {
                        format!("TheNet:Announce({})", quoted(&act.text))
                    }
                    "kick"
                        if act.text.starts_with("KU_")
                            && valid_key(&act.text)
                            && self.state.shards[target]
                                .players
                                .iter()
                                .any(|p| p.id == act.text) =>
                    {
                        format!("TheNet:Kick({})", quoted(&act.text))
                    }
                    _ => return Err("无效的操作参数或目标玩家已离线".into()),
                };
                self.child[target]
                    .as_mut()
                    .ok_or("世界未运行")?
                    .send(&code)?;
                self.manual = match act.op.as_str() {
                    "save" => "正在等待新快照",
                    "announce" => "公告已发往地面控制台",
                    _ => "已发送移出指令",
                }
                .into();
            }
            _ => return Err("此操作不可用".into()),
        }
        Ok(())
    }
    pub fn step(&mut self) -> &Status {
        self.state.uptime = self.since.elapsed().as_secs();
        let mem = fs::read_to_string("/proc/meminfo").unwrap_or_default();
        self.state.total_mib = read_num(&mem, "MemTotal:") / 1024;
        self.state.free_mib = read_num(&mem, "MemAvailable:") / 1024;
        let mut scanned = false;
        for i in 0..2 {
            let Some(proc) = self.child[i].as_mut() else {
                continue;
            };
            let shard = &mut self.state.shards[i];
            if let Err(e) = proc.inspect(shard, self.room, i, &self.state.version, &mut scanned) {
                self.manual = e.to_string()
            }
            if self.room.uses_campfire()
                && shard.engine == LoadState::Enabled
                && !shard.campfire_loaded
            {
                if mapped_campfire(shard.pid, &self.paths.sj_dir) {
                    shard.campfire_loaded = true;
                    shard.engine_note.push_str(" · 已核对营火版加载器和虚拟机");
                } else {
                    shard.engine = LoadState::Unconfirmed;
                    shard.engine_note =
                        "收到 JIT 回执，未确认营火版运行库，暂不纳入版本对比".into();
                }
            }
            if proc.udp_failed && !proc.closing {
                self.fault = format!(
                    "{} 报告 UDP 端口被占用，请检查游戏端口 {} 和分片端口",
                    WORLDS[i], self.room.world[i].port
                );
                self.cave_wanted = false;
                if i == 0 {
                    self.exiting = true;
                }
                // The game has returned to its console without a world.
                // Request normal shutdown instead of a signal or a kill.
                if let Err(e) = proc.close(true) {
                    self.manual = e.to_string();
                }
            }
            if proc.start.elapsed().as_secs() > 1200 && shard.state == "starting" && !proc.closing {
                self.manual = "加载时间较长，请查看世界日志".into()
            }
            if let Ok(Some(rc)) = proc.child.try_wait() {
                let unexpected = !proc.closing && !self.exiting;
                if unexpected && !proc.udp_failed {
                    self.fault = format!("{} 意外退出 ({rc})，请查看日志", WORLDS[i]);
                }
                *shard = Shard {
                    name: shard.name.clone(),
                    logs: std::mem::take(&mut shard.logs),
                    state: if unexpected || proc.udp_failed {
                        "failed"
                    } else {
                        "stopped"
                    }
                    .into(),
                    ..Default::default()
                };
                self.child[i] = None;
                if i == 0 {
                    self.exiting = true
                }
                self.cave_wanted = false;
            }
        }
        self.state.compatibility = self
            .state
            .shards
            .iter()
            .filter(|s| {
                s.pid != 0
                    && matches!(
                        s.engine,
                        LoadState::Disabled | LoadState::Rejected | LoadState::Unconfirmed
                    )
            })
            .map(|s| format!("{} · {}。{}", s.name, s.engine.label(), s.engine_note))
            .collect::<Vec<_>>()
            .join(" / ");
        if let Some((since, before)) = &self.pending_save {
            let current = self.snapshots();
            if current[0].is_some()
                && current[0] != before[0]
                && (self.child[1].is_none() || current[0] == current[1])
            {
                self.state.last_save = Some(now());
                self.manual = "新快照已写入".into();
                self.pending_save = None;
            } else if since.elapsed().as_secs() > 50 {
                self.manual = "还未确认快照，请查看日志".into();
                self.pending_save = None
            }
        }
        if !self.exiting
            && self.cave_wanted
            && self.child[1].is_none()
            && self.state.shards[0].state == "ready"
        {
            if let Err(e) = self.spawn(1) {
                self.cave_wanted = false;
                self.fault = format!("启动洞穴失败 · {e}");
            }
        }
        if !self.cave_wanted || self.exiting {
            let idx = if self.child[1].is_some() { 1 } else { 0 };
            if idx == 1 || self.exiting {
                if let Some(c) = self.child[idx].as_mut() {
                    let s = &mut self.state.shards[idx];
                    if let Err(e) = c.close(s.state == "ready" || c.start.elapsed().as_secs() > 300)
                    {
                        self.manual = e.to_string()
                    }
                    if c.closing {
                        s.state = "stopping".into()
                    }
                }
            }
        }
        let (phase, note) = if self.exiting {
            if self.child.iter().all(Option::is_none) {
                self.state.active = false;
                if self.fault.is_empty() {
                    ("stopped", "已关闭")
                } else {
                    ("failed", self.fault.as_str())
                }
            } else {
                ("stopping", "正在保存并关闭世界")
            }
        } else if !self.fault.is_empty() {
            ("partial", self.fault.as_str())
        } else if self.state.shards[0].state != "ready" {
            ("starting", "正在加载地面")
        } else if self.cave_wanted && self.state.shards[1].state != "ready" {
            ("starting", "正在加载洞穴")
        } else if !self.cave_wanted && self.child[1].is_some() {
            ("partial", "正在关闭洞穴")
        } else if self.room.caves && !self.cave_wanted {
            ("partial", "仅地面在运行")
        } else {
            ("running", "世界已就绪")
        };
        self.state.phase = phase.into();
        // Use the game's own roster. Never run a frame task on an empty
        // server, nor on a paused or stopping shard.
        if !self.paths.guest && !self.exiting {
            let occupied = self
                .state
                .shards
                .iter()
                .any(|s| !s.players.is_empty() && s.roster_age.is_some_and(|age| age <= 40));
            for (proc, s) in self.child.iter_mut().zip(&mut self.state.shards) {
                if let Some(proc) = proc.as_mut().filter(|p| !p.closing && s.state == "ready") {
                    if let Some(cmd) = proc
                        .readings
                        .watch(occupied && !s.paused, s.campfire_loaded)
                    {
                        s.frames = None;
                        let _ = proc.send(cmd);
                    }
                }
            }
        }
        if (self.room.split_threads || self.room.auto_threads)
            && self.room.engine == GameEngine::StarveJit
            && self.room.caves
            && !self.paths.guest
        {
            let ids = std::array::from_fn(|i| self.child[i].as_ref().map_or(0, |p| p.child.id()));
            let loads = self.room.auto_threads.then(|| {
                std::array::from_fn(|i| {
                    let shard = &self.state.shards[i];
                    if !shard.cpu_sampled || shard.paused {
                        return crate::placement::Load::default();
                    }
                    crate::placement::Load {
                        main: shard.main,
                        queued: shard.wait.unwrap_or(0.),
                        last_cpu: self.child[i].as_ref().and_then(|p| p.last_cpu),
                    }
                })
            });
            if let Some(note) = self.placement.update(
                &mut crate::placement::Linux,
                ids,
                phase == "running",
                self.state.cpus,
                loads,
                self.state.uptime,
            ) {
                self.state.placement = note;
            }
        }
        self.state.message = if !self.manual.is_empty() && !self.exiting {
            self.manual.clone()
        } else {
            note.into()
        };
        &self.state
    }
}
