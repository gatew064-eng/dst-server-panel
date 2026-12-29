//! Per-room, bounded, anonymous history. Sampling is owned by the existing
//! supervisor, independent of browsers and the number of connected viewers.
use camp_core::*;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::VecDeque,
    fs,
    path::PathBuf,
    sync::Arc,
    time::{SystemTime, UNIX_EPOCH},
};

const DAYS: usize = 210;
const CASES: usize = 96;
const MAX_BYTES: u64 = 1024 * 1024;
const MIN_STAGE: u64 = 60;
type Fingerprint = [u8; 16];

fn finish(hasher: Sha256) -> Fingerprint {
    let mut result = [0; 16];
    result.copy_from_slice(&hasher.finalize()[..16]);
    result
}

// Hash only gameplay fields before the large trees are released. No temporary
// JSON copy, room credentials, names or player identifiers in these keys.
pub fn configuration(r: &Room) -> Fingerprint {
    let mut h = Sha256::new();
    let _ = serde_json::to_writer(
        &mut h,
        &(
            &r.mode,
            r.pvp,
            r.offline,
            r.lan,
            r.tick,
            r.caves,
            r.same_mods,
            r.players,
        ),
    );
    for w in r.world.iter().take(if r.caves { 2 } else { 1 }) {
        let _ = serde_json::to_writer(&mut h, &(&w.preset, &w.options, &w.level));
    }
    for m in r.enabled_mods() {
        let _ = serde_json::to_writer(
            &mut h,
            &(&m.id, m.master, m.caves, &m.config, &m.cave_config),
        );
    }
    finish(h)
}

pub fn environment(
    config: Fingerprint,
    st: &Status,
    engine: &str,
    mods: &[(u64, String)],
) -> Fingerprint {
    let mut h = Sha256::new();
    let _ = serde_json::to_writer(&mut h, &(config, &st.version, engine, mods, st.cpus));
    finish(h)
}

#[derive(Default, Clone, Copy, Serialize, Deserialize)]
struct Intervals {
    frames: u64,
    long: u64,
    severe: u64,
    worst: u32,
}
impl Intervals {
    fn add(&mut self, d: &Self) {
        self.frames = self.frames.saturating_add(d.frames);
        self.long = self.long.saturating_add(d.long);
        self.severe = self.severe.saturating_add(d.severe);
        self.worst = self.worst.max(d.worst);
    }
}

#[derive(Default, Clone, Serialize, Deserialize)]
struct Totals {
    secs: u64,
    main: f64,
    cpu: f64,
    pss: f64,
    // Preserve 2.1/2.2 on-disk totals on downgrade. Their time source
    // cannot be checked retroactively. Display only validated windows.
    #[serde(flatten)]
    previous: Intervals,
    #[serde(default)]
    checked: Intervals,
    ping_sum: u64,
    pings: u64,
    max_ping: u32,
}
impl Totals {
    fn add(&mut self, d: &Self) {
        self.secs = self.secs.saturating_add(d.secs);
        self.main += d.main;
        self.cpu += d.cpu;
        self.pss += d.pss;
        self.previous.add(&d.previous);
        self.checked.add(&d.checked);
        self.ping_sum = self.ping_sum.saturating_add(d.ping_sum);
        self.pings = self.pings.saturating_add(d.pings);
        self.max_ping = self.max_ping.max(d.max_ping);
    }
    fn avg(&self) -> Averages {
        let d = self.secs.max(1) as f64;
        let round = |n: f64| (n * 10.).round() / 10.;
        Averages {
            seconds: self.secs,
            main: round(self.main / d),
            cpu: round(self.cpu / d),
            pss: round(self.pss / d),
            frames: self.checked.frames,
            long: self.checked.long,
            severe: self.checked.severe,
            worst_ms: self.checked.worst,
            ping_ms: (self.pings > 0).then(|| round(self.ping_sum as f64 / self.pings as f64)),
            max_ping_ms: (self.pings > 0).then_some(self.max_ping),
        }
    }
}
#[derive(Default, Serialize, Deserialize)]
struct Day {
    day: u32,
    stats: Totals,
    four: Totals,
    season: Option<u8>,
    pss_peak: f64,
    swap_peak: f64,
    free_low: Option<u64>,
}

#[derive(Clone, Copy, Default, Serialize, Deserialize, PartialEq)]
struct Policy {
    engine: GameEngine,
    #[serde(default)]
    campfire_vm: bool,
    // In 2.2 the only enhanced VM was 2.2.0. Keep that history readable
    // and compare it under the same upstream ABI and game fingerprint.
    #[serde(default)]
    campfire_version: [u32; 3],
    tuning: Tuning,
    auto: bool,
    fixed: bool,
}
impl Policy {
    fn of(r: &Room) -> Self {
        let enabled = r.engine == GameEngine::StarveJit && r.caves;
        Self {
            engine: r.engine,
            campfire_vm: r.uses_campfire(),
            campfire_version: r.campfire_build().map_or([0; 3], |build| {
                crate::catalog::ver(build.version()).expect("version of bundled VM")
            }),
            tuning: crate::resources::profile(r, false),
            auto: enabled && r.auto_threads,
            fixed: enabled && !r.auto_threads && r.split_threads,
        }
    }
    fn label(self) -> String {
        if self.engine == GameEngine::Stock {
            return "官方原版".into();
        }
        let mode = if self.auto {
            "自动分配"
        } else if self.fixed {
            "固定分核"
        } else {
            "系统调度"
        };
        let vm = if self.campfire_vm {
            let [major, minor, patch] = match self.campfire_version {
                [0, 0, 0] => [2, 2, 0],
                v => v,
            };
            format!("营火版 {major}.{minor}.{patch}")
        } else {
            String::from("上游版")
        };
        format!("{vm} · {} · {mode}", self.tuning.label())
    }
}

#[derive(Default, Serialize, Deserialize)]
struct Run {
    policy: Policy,
    stats: Totals,
}
impl Run {
    fn show(&self) -> Stage {
        Stage {
            label: self.policy.label(),
            avg: self.stats.avg(),
        }
    }
}
#[derive(Default, Serialize, Deserialize)]
struct Case {
    key: Fingerprint,
    split: [u8; 2],
    current: Run,
    before: Option<Run>,
}

#[derive(Default, Serialize, Deserialize)]
struct Archive {
    days: VecDeque<Day>,
    cases: VecDeque<Case>,
}
impl Archive {
    fn read(path: &std::path::Path) -> Option<Self> {
        if path.is_symlink() || path.parent()?.is_symlink() {
            return None;
        }
        let meta = fs::metadata(path).ok()?;
        if !meta.is_file() || meta.len() > MAX_BYTES {
            return None;
        }
        let a: Self = serde_json::from_slice(&fs::read(path).ok()?).ok()?;
        (a.days.len() <= DAYS && a.cases.len() <= CASES).then_some(a)
    }
    fn case(&mut self, key: Fingerprint, split: [u8; 2], policy: Policy) -> &mut Case {
        let pos = self
            .cases
            .iter()
            .rposition(|c| c.key == key && c.split == split);
        if pos != self.cases.len().checked_sub(1) || pos.is_none() {
            let row = pos
                .and_then(|n| self.cases.remove(n))
                .unwrap_or_else(|| Case {
                    key,
                    split,
                    ..Default::default()
                });
            if self.cases.len() >= CASES {
                self.cases.pop_front();
            }
            self.cases.push_back(row);
        }
        let c = self.cases.back_mut().expect("case just inserted");
        if c.current.policy != policy {
            let old = std::mem::replace(
                &mut c.current,
                Run {
                    policy,
                    ..Default::default()
                },
            );
            if old.stats.secs >= MIN_STAGE {
                c.before = Some(old);
            }
            if c.before.as_ref().is_some_and(|b| b.policy == policy) {
                c.before = None;
            }
        }
        c
    }
    fn day(&mut self, number: u32) -> &mut Day {
        // A rollback or regenerated world must not count previously seen days twice.
        if self.days.back().is_some_and(|d| number < d.day) {
            self.days.clear();
            self.cases.clear();
        }
        if !self.days.back().is_some_and(|d| d.day == number) {
            if self.days.len() >= DAYS {
                self.days.pop_front();
            }
            self.days.push_back(Day {
                day: number,
                ..Default::default()
            });
        }
        self.days.back_mut().expect("day just inserted")
    }
    fn dashboard(&self, key: Fingerprint, policy: Policy, split: Option<[u8; 2]>) -> Performance {
        let mut out = Performance {
            days: self.days.len() as u32,
            ..Default::default()
        };
        if let Some(c) = self.cases.iter().rev().find(|c| {
            c.key == key && c.current.policy == policy && split.is_none_or(|s| c.split == s)
        }) {
            out.distribution = c.split;
            out.before = c.before.as_ref().map(Run::show);
            out.current = Some(c.current.show());
        }
        let mut all = Totals::default();
        let mut four = Totals::default();
        let mut bin = Totals::default();
        let width = self.days.len().div_ceil(30).max(1);
        let mut first = 0;
        for (i, d) in self.days.iter().enumerate() {
            if i % width == 0 {
                first = d.day;
            }
            if d.four.secs > 0 {
                out.four_days += 1;
                four.add(&d.four);
                if let Some(n) = d.season.and_then(|i| out.season_days.get_mut(i as usize)) {
                    *n += 1;
                }
            }
            out.pss_peak = out.pss_peak.max(d.pss_peak);
            out.swap_peak = out.swap_peak.max(d.swap_peak);
            if let Some(low) = d.free_low {
                out.free_low = Some(out.free_low.unwrap_or(low).min(low));
            }
            all.add(&d.stats);
            bin.add(&d.stats);
            if (i + 1) % width == 0 || i + 1 == self.days.len() {
                let avg = bin.avg();
                out.series.push(Trend {
                    first,
                    last: d.day,
                    main: avg.main,
                    pss: avg.pss,
                    long_rate: avg.long_rate(),
                    ping: avg.ping_ms,
                });
                bin = Totals::default();
            }
        }
        out.total = all.avg();
        out.four = four.avg();
        out
    }
}

pub struct Recorder {
    path: PathBuf,
    data: Archive,
    key: Fingerprint,
    policy: Policy,
    count: usize,
    dirty: bool,
    save_failed: bool,
    last_flush: u64,
    last_view: u64,
    ready_since: Option<u64>,
    previous: u64,
    split: Option<[u8; 2]>,
    unconfirmed: bool,
    seq: [(u32, u64); 2],
    note: &'static str,
    revision: u64,
    view: Option<Arc<Performance>>,
}
impl Recorder {
    pub fn open(path: PathBuf, r: &Room, key: Fingerprint) -> Self {
        let data = Archive::read(&path);
        let failed = path.exists() && data.is_none();
        Self {
            path,
            data: data.unwrap_or_default(),
            key,
            policy: Policy::of(r),
            count: if r.caves { 2 } else { 1 },
            dirty: false,
            save_failed: failed,
            last_flush: 0,
            last_view: 0,
            ready_since: None,
            previous: 0,
            split: None,
            unconfirmed: false,
            seq: [(0, 0); 2],
            note: "",
            revision: 0,
            view: None,
        }
    }
    fn collect(&mut self, st: &Status, now: u64) -> Result<[u8; 2], &'static str> {
        let t = st.uptime;
        let dt = t.saturating_sub(std::mem::replace(&mut self.previous, t));
        if !st.active || st.phase != "running" || st.shards.len() < self.count {
            self.ready_since = None;
            return Err(if st.active {
                "等待世界就绪"
            } else {
                "已停服 · 上次采集"
            });
        }
        let shards = &st.shards[..self.count];
        if t.saturating_sub(*self.ready_since.get_or_insert(t)) < 30 {
            return Err("世界预热中 · 首 30 秒不计入对比");
        }
        let mut split = [0; 2];
        if shards.iter().all(|s| s.paused) {
            return Err("暂停中 · 保留上次采集");
        }
        for (i, s) in shards.iter().enumerate() {
            if s.pid == 0
                || s.state != "ready"
                || s.roster_age
                    .is_none_or(|a| a > if s.paused { 60 } else { 40 })
                || (s.paused && !s.players.is_empty())
            {
                return Err("等待完整玩家名单");
            }
            if i == 1
                && s.players
                    .iter()
                    .any(|p| shards[0].players.iter().any(|q| q.id == p.id))
            {
                return Err("玩家正在跨世界移动 · 暂缓对比");
            }
            if !s.cpu_sampled
                || s.pss <= 0.
                || s.memory_at == 0
                || now.saturating_sub(s.memory_at) > if s.paused { 50 } else { 30 }
            {
                return Err("等待两个采样周期内的 CPU 与内存读数");
            }
            split[i] = s.players.len().min(64) as u8;
        }
        let n = split[0] + split[1];
        if n == 0 {
            return Err("暂无玩家 · 空服不计入对比");
        }
        let day = shards[0].days.filter(|v| *v > 0).ok_or("等待游戏日读数")?;
        if dt == 0 {
            return Ok(split);
        }
        let stable = self.split == Some(split) && dt <= 6;
        let mut sample = Totals {
            secs: dt,
            ..Default::default()
        };
        let mut pss = 0.;
        let mut swap = 0.;
        for (i, s) in shards.iter().enumerate() {
            sample.main = sample.main.max(s.main);
            sample.cpu += s.cpu;
            pss += s.pss;
            swap += s.swap_mib;
            // Each console report is consumed once. A 16 s report must
            // never be counted again by the faster supervisor clock.
            let seq = (s.pid, s.roster_seq);
            let old = std::mem::replace(&mut self.seq[i], seq);
            if seq != old && !s.paused && stable && old.0 == s.pid {
                if let Some(f) = s.frames {
                    let gap = Intervals {
                        frames: f.total as u64,
                        long: f.long as u64,
                        severe: f.severe as u64,
                        worst: f.peak_ms,
                    };
                    sample.checked.add(&gap);
                    sample.previous.add(&gap);
                }
                for ping in s.players.iter().filter_map(|p| p.ping_ms) {
                    sample.pings += 1;
                    sample.ping_sum += ping as u64;
                    sample.max_ping = sample.max_ping.max(ping);
                }
            }
        }
        if !stable {
            return Ok(split);
        }
        sample.main *= dt as f64;
        sample.cpu *= dt as f64;
        sample.pss = pss * dt as f64;
        let d = self.data.day(day);
        d.stats.add(&sample);
        if n == 4 && self.count == 2 {
            d.four.add(&sample);
            d.season = shards[0].season.or(d.season);
        }
        d.pss_peak = d.pss_peak.max(pss);
        d.swap_peak = d.swap_peak.max(swap);
        if st.total_mib > 0 {
            d.free_low = Some(d.free_low.unwrap_or(st.free_mib).min(st.free_mib));
        }
        self.dirty = true;
        self.unconfirmed = shards.iter().any(|s| {
            (self.policy.campfire_vm && !s.campfire_loaded)
                || !matches!(
                    (self.policy.engine, s.engine),
                    (GameEngine::Stock, LoadState::Stock)
                        | (GameEngine::StarveJit, LoadState::Enabled)
                )
        });
        if !self.unconfirmed {
            self.data
                .case(self.key, split, self.policy)
                .current
                .stats
                .add(&sample);
        }
        Ok(split)
    }
    fn flush(&mut self) {
        if self.dirty {
            let ok = serde_json::to_vec(&self.data)
                .ok()
                .filter(|v| v.len() <= MAX_BYTES as usize)
                .is_some_and(|v| crate::storage::store(&self.path, &v).is_ok());
            self.save_failed = !ok;
            self.dirty = !ok;
        }
    }
    pub fn update(&mut self, st: &mut Status, now: u64) {
        let observation = self.collect(st, now);
        let note = observation
            .as_ref()
            .err()
            .copied()
            .unwrap_or(if self.unconfirmed {
                "缺少引擎加载确认 · 只记趋势，暂停策略对比"
            } else {
                ""
            });
        let split = observation.ok();
        let refresh = self.view.is_none() || self.note != note || self.split != split;
        self.note = note;
        self.split = split;
        if !st.active
            || st.uptime.saturating_sub(self.last_flush) >= 120
            || (refresh && split.is_none() && st.uptime.saturating_sub(self.last_flush) >= 30)
        {
            self.flush();
            self.last_flush = st.uptime;
        }
        if refresh || (self.dirty && st.uptime.saturating_sub(self.last_view) >= 16) || !st.active {
            let mut p = self.data.dashboard(self.key, self.policy, split);
            if self.unconfirmed {
                p.current = None;
                p.before = None;
            }
            p.note = note.into();
            p.save_failed = self.save_failed;
            self.view = Some(Arc::new(p));
            self.last_view = st.uptime;
            self.revision = (SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_millis() as u64)
                .max(self.revision + 1);
        }
        st.performance_revision = self.revision;
        st.performance = self.view.clone();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn live() -> Status {
        Status {
            phase: "running".into(),
            active: true,
            version: "test".into(),
            cpus: 2,
            total_mib: 3900,
            free_mib: 700,
            shards: (1..=2)
                .map(|pid| Shard {
                    pid,
                    days: Some(7),
                    state: "ready".into(),
                    engine: LoadState::Enabled,
                    cpu_sampled: true,
                    main: pid as f64 * 35.,
                    cpu: 50.,
                    pss: 1200.,
                    memory_at: 1000,
                    players: (0..2)
                        .map(|i| Player {
                            id: format!("KU_example{pid}_{i}"),
                            ping_ms: Some(70 + pid),
                            ..Default::default()
                        })
                        .collect(),
                    roster_age: Some(0),
                    frames: Some(FrameWindow {
                        total: 480,
                        long: 2,
                        severe: 1,
                        peak_ms: 107,
                        span_ms: 16000,
                    thread: None,
                    }),
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        }
    }
    fn sample(rec: &mut Recorder, st: &mut Status) {
        for sec in (0..=100).step_by(2) {
            st.uptime = sec;
            for s in &mut st.shards {
                s.memory_at = 1000 + sec;
                s.roster_seq = 1 + sec / 16;
            }
            rec.update(st, 1000 + sec);
        }
    }
    #[test]
    fn only_match_ready_sessions_and_count_each_report_once() {
        let path = std::env::temp_dir().join(format!(
            "campfire-summary-{}-{}.json",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let mut r = Room::new(9);
        r.caves = true;
        r.engine = GameEngine::StarveJit;
        let mut st = live();
        let conf = configuration(&r);
        let key = environment(conf, &st, "sj", &[]);
        let mut rec = Recorder::open(path.clone(), &r, key);
        sample(&mut rec, &mut st);
        let p = rec.data.dashboard(key, rec.policy, Some([2, 2]));
        assert_eq!(
            (
                p.total.frames,
                p.total.long,
                p.total.severe,
                p.total.worst_ms
            ),
            (4800, 20, 10, 107)
        );
        assert_eq!(
            (p.total.main, p.total.pss, p.total.ping_ms, p.four.seconds),
            (70., 2400., Some(71.5), 70)
        );
        st.uptime = 102;
        st.shards[0].paused = true;
        rec.update(&mut st, 1102);
        assert_eq!(rec.data.days[0].four.secs, p.four.seconds);
        assert_eq!(p.four.frames, p.total.frames);
        rec.flush();
        assert!(!rec.save_failed);
        assert!(!fs::read_to_string(&path).unwrap().contains("KU_example"));
        r.tuning = Tuning::Combined;
        r.auto_threads = true;
        assert_eq!(configuration(&r), conf);
        let mut rec = Recorder::open(path.clone(), &r, key);
        fs::remove_file(path).unwrap();
        st = live();
        st.shards[1].main = 60.;
        sample(&mut rec, &mut st);
        let view = rec.data.dashboard(key, rec.policy, Some([2, 2]));
        assert_eq!(view.before.unwrap().avg.main, 70.);
        assert_eq!(view.current.unwrap().avg.main, 60.);
        let prior = rec.policy;
        let mut older = serde_json::to_value(&rec.data.days[0].stats).unwrap();
        older.as_object_mut().unwrap().remove("checked");
        let old_stats: Totals = serde_json::from_value(older).unwrap();
        assert_eq!(old_stats.avg().frames, 0);
        assert!(old_stats.previous.frames > 0 && old_stats.avg().seconds > 0);
        assert!(old_stats.avg().pss > 0.);
        r.campfire_vm = true;
        assert_eq!(configuration(&r), conf);
        rec.policy = Policy::of(&r);
        assert!(prior != rec.policy);
        assert!(rec.policy.label().contains(CAMPFIRE_BASE_VERSION));
        let base = rec.policy;
        r.campfire_preview = true;
        assert_eq!(configuration(&r), conf);
        rec.policy = Policy::of(&r);
        assert!(rec.policy != base);
        assert!(rec.policy.label().contains(CAMPFIRE_VM_VERSION));
        let mut memory = r.clone();
        memory.campfire_memory = true;
        assert_eq!(configuration(&memory), conf);
        let memory_policy = Policy::of(&memory);
        assert!(memory_policy != rec.policy);
        assert!(memory_policy.label().contains(CAMPFIRE_MEMORY_VERSION));
        let mut old_record = serde_json::to_value(rec.policy).unwrap();
        old_record
            .as_object_mut()
            .unwrap()
            .remove("campfire_version");
        let legacy: Policy = serde_json::from_value(old_record).unwrap();
        let mut history = Archive::default();
        history.case(key, [2, 2], legacy).current.stats.secs = MIN_STAGE;
        let upgraded = history.case(key, [2, 2], rec.policy);
        assert_eq!(upgraded.current.stats.secs, 0);
        assert!(upgraded
            .before
            .as_ref()
            .unwrap()
            .policy
            .label()
            .starts_with("营火版 2.2.0"));
        assert!(history
            .dashboard(key, rec.policy, Some([4, 0]))
            .before
            .is_none());
        assert!(rec
            .data
            .case(key, [2, 2], rec.policy)
            .before
            .as_ref()
            .is_some_and(|b| b.policy == prior));
        assert!(rec
            .data
            .dashboard(key, rec.policy, Some([4, 0]))
            .before
            .is_none());
        let updated = environment(conf, &st, "sj", &[(77, "new".into())]);
        assert!(rec
            .data
            .dashboard(updated, rec.policy, None)
            .before
            .is_none());
        for day in 8..=220 {
            rec.data.day(day).four.secs = 12;
        }
        let trend = rec.data.dashboard(key, rec.policy, None);
        assert_eq!(
            (trend.days, trend.series.len(), trend.four.seconds),
            (210, 30, 2520)
        );
        rec.data.day(1);
        assert!(rec.data.cases.is_empty() && rec.data.days.len() == 1);
    }
}
