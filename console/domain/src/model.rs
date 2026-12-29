use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::Arc;

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct World {
    pub port: u16,
    pub auth_port: u16,
    pub steam_port: u16,
    pub preset: String,
    pub options: BTreeMap<String, String>,
    pub level: Option<BTreeMap<String, serde_json::Value>>,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Mod {
    pub id: String,
    pub name: String,
    pub master: bool,
    pub caves: bool,
    // Edits replace one immutable map. Copying a room draft shares the
    // unmodified JSON trees without changing the saved JSON schema.
    pub config: Arc<BTreeMap<String, serde_json::Value>>,
    pub cave_config: Option<Arc<BTreeMap<String, serde_json::Value>>>,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Member {
    pub id: String,
    pub name: String,
    pub role: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Room {
    pub id: u32,
    pub revision: u64,
    pub name: String,
    pub description: String,
    pub mode: String,
    pub intention: String,
    pub players: u8,
    pub pvp: bool,
    pub pause: bool,
    pub voting: bool,
    pub offline: bool,
    pub lan: bool,
    pub tick: u16,
    pub master_port: u16,
    pub language: String,
    pub caves: bool,
    pub world: [World; 2],
    pub same_mods: bool,
    pub mods: Vec<Mod>,
    pub members: Vec<Member>,
    pub whitelist_slots: u8,
    pub steam_group: String,
    pub group_only: bool,
    pub group_admins: bool,
    pub snapshot_count: u8,
    pub password: String,
    pub token: String,
    pub shard_key: String,
    // Legacy profiles missing this field stay on the official engine.
    #[serde(default)]
    pub engine: GameEngine,
    // Keep the v2.1 engine enum readable on rollback. Never opt a room
    // in by installing a panel update or changing the upstream selection.
    #[serde(default)]
    pub campfire_vm: bool,
    // Rooms saved by the 2.5.1 release keep their 2.3.0 VM until explicitly changed.
    #[serde(default)]
    pub campfire_preview: bool,
    // An explicit opt-in on top of the existing preview slot. The old
    // panel can still read these rooms and use its own preview image.
    #[serde(default)]
    pub campfire_memory: bool,
    // Only an explicit opt-in uses the matched 3.1 loader, VM and resources.
    // Older panels read the existing memory flag and safely select 3.0.
    #[serde(default)]
    pub campfire_simulation: bool,
    // Explicit leaf of the 3.1 choice. Existing simulation rooms stay on 3.1.0.
    #[serde(default)]
    pub campfire_query: bool,
    // 3.1.2 is opt-in. Readers without this field retain the 3.1.1 choice.
    #[serde(default)]
    pub campfire_scene: bool,
    // An older panel reading this room preserves the previous scene selection.
    #[serde(default)]
    pub campfire_motion: bool,
    // Opt in explicitly. Older readers still recognize the 3.1.3 parent.
    #[serde(default)]
    pub campfire_hunt: bool,
    // Missing fields retain the previously selected engine.
    #[serde(default)]
    pub campfire_flow: bool,
    // The local incremental-query preview is opt-in, even for Flow rooms.
    #[serde(default)]
    pub campfire_delta: bool,
    // Main-loop preview is opt-in even for incremental-query rooms.
    #[serde(default)]
    pub campfire_cycle: bool,
    // A room saved before the scheduler preview keeps its original build.
    #[serde(default)]
    pub campfire_pulse: bool,
    // Older rooms must never silently opt into the range query preview.
    #[serde(default)]
    pub campfire_range: bool,
    // Preserve the previous choice unless the room opted into the AI timer.
    #[serde(default)]
    pub campfire_timer: bool,
    // Rooms saved before 3.1.11 keep the engine selected by their owner.
    #[serde(default)]
    pub campfire_nursery: bool,
    #[serde(default)]
    pub campfire_bridge: bool,
    // Independent release choice. Previous room JSON has no such field.
    #[serde(default)]
    pub campfire_release320: bool,
    #[serde(default)]
    pub campfire_preview321: bool,
    // Missing in pre-2.0 rooms. A panel upgrade must not change game policy.
    #[serde(flatten, with = "stored_tuning")]
    pub tuning: Tuning,
    #[serde(default)]
    pub split_threads: bool,
    // Separate from the v2.0 opt-in fixed affinity flag. Auto takes precedence.
    #[serde(default)]
    pub auto_threads: bool,
    pub seeded: bool,
    pub memory: u32,
    pub cores: u8,
    pub backup_on_start: bool,
    // Old rooms keep their existing update policy until their owner opts in.
    #[serde(default)]
    pub auto_mods: bool,
}
pub const SJ_VERSION: &str = "1.2.12";
// The panel and the bundled VM ship independently. This literal also
// identifies the verified directory used at build time and on disk.
#[macro_export]
macro_rules! campfire_vm_version {
    () => {
        "2.6.7"
    };
}
pub const CAMPFIRE_VM_VERSION: &str = crate::campfire_vm_version!();
#[macro_export]
macro_rules! campfire_memory_version {
    () => {
        "3.0.0"
    };
}
pub const CAMPFIRE_MEMORY_VERSION: &str = crate::campfire_memory_version!();
#[macro_export]
macro_rules! campfire_simulation_version {
    () => {
        "3.1.0"
    };
}
pub const CAMPFIRE_SIMULATION_VERSION: &str = crate::campfire_simulation_version!();
#[macro_export]
macro_rules! campfire_query_version {
    () => {
        "3.1.1"
    };
}
pub const CAMPFIRE_QUERY_VERSION: &str = crate::campfire_query_version!();
#[macro_export]
macro_rules! campfire_scene_version {
    () => {
        "3.1.2"
    };
}
pub const CAMPFIRE_SCENE_VERSION: &str = crate::campfire_scene_version!();
#[macro_export]
macro_rules! campfire_motion_version {
    () => {
        "3.1.3"
    };
}
pub const CAMPFIRE_MOTION_VERSION: &str = crate::campfire_motion_version!();
#[macro_export]
macro_rules! campfire_hunt_version {
    () => {
        "3.1.4"
    };
}
pub const CAMPFIRE_HUNT_VERSION: &str = crate::campfire_hunt_version!();
#[macro_export]
macro_rules! campfire_flow_version {
    () => {
        "3.1.5"
    };
}
pub const CAMPFIRE_FLOW_VERSION: &str = crate::campfire_flow_version!();
#[macro_export]
macro_rules! campfire_delta_version {
    () => {
        "3.1.6"
    };
}
pub const CAMPFIRE_DELTA_VERSION: &str = crate::campfire_delta_version!();
#[macro_export]
macro_rules! campfire_cycle_version {
    () => {
        "3.1.7"
    };
}
pub const CAMPFIRE_CYCLE_VERSION: &str = crate::campfire_cycle_version!();
#[macro_export]
macro_rules! campfire_pulse_version {
    () => {
        "3.1.8"
    };
}
pub const CAMPFIRE_PULSE_VERSION: &str = crate::campfire_pulse_version!();
#[macro_export]
macro_rules! campfire_range_version {
    () => {
        "3.1.9"
    };
}
pub const CAMPFIRE_RANGE_VERSION: &str = crate::campfire_range_version!();
#[macro_export]
macro_rules! campfire_timer_version {
    () => {
        "3.1.10"
    };
}
pub const CAMPFIRE_TIMER_VERSION: &str = crate::campfire_timer_version!();
#[macro_export]
macro_rules! campfire_nursery_version {
    () => {
        "3.1.11"
    };
}
pub const CAMPFIRE_NURSERY_VERSION: &str = crate::campfire_nursery_version!();
#[macro_export]
macro_rules! campfire_bridge_version {
    () => {
        "3.1.12"
    };
}
pub const CAMPFIRE_BRIDGE_VERSION: &str = crate::campfire_bridge_version!();
#[macro_export]
macro_rules! campfire_release320_version {
    () => {
        "3.2.0"
    };
}
pub const CAMPFIRE_RELEASE320_VERSION: &str = crate::campfire_release320_version!();
#[macro_export]
macro_rules! campfire_preview321_version {
    () => {
        "3.2.1"
    };
}
pub const CAMPFIRE_PREVIEW321_VERSION: &str = crate::campfire_preview321_version!();
#[macro_export]
macro_rules! campfire_base_version {
    () => {
        "2.3.0"
    };
}
pub const CAMPFIRE_BASE_VERSION: &str = crate::campfire_base_version!();

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CampfireBuild {
    Base,
    Preview,
    Memory,
    Simulation,
    Query,
    Scene,
    Motion,
    Hunt,
    Flow,
    Delta,
    Cycle,
    Pulse,
    Range,
    Timer,
    Nursery,
    Bridge,
    Release320,
    Preview321,
}
impl CampfireBuild {
    pub fn version(self) -> &'static str {
        match self {
            Self::Base => CAMPFIRE_BASE_VERSION,
            Self::Preview => CAMPFIRE_VM_VERSION,
            Self::Memory => CAMPFIRE_MEMORY_VERSION,
            Self::Simulation => CAMPFIRE_SIMULATION_VERSION,
            Self::Query => CAMPFIRE_QUERY_VERSION,
            Self::Scene => CAMPFIRE_SCENE_VERSION,
            Self::Motion => CAMPFIRE_MOTION_VERSION,
            Self::Hunt => CAMPFIRE_HUNT_VERSION,
            Self::Flow => CAMPFIRE_FLOW_VERSION,
            Self::Delta => CAMPFIRE_DELTA_VERSION,
            Self::Cycle => CAMPFIRE_CYCLE_VERSION,
            Self::Pulse => CAMPFIRE_PULSE_VERSION,
            Self::Range => CAMPFIRE_RANGE_VERSION,
            Self::Timer => CAMPFIRE_TIMER_VERSION,
            Self::Nursery => CAMPFIRE_NURSERY_VERSION,
            Self::Bridge => CAMPFIRE_BRIDGE_VERSION,
            Self::Release320 => CAMPFIRE_RELEASE320_VERSION,
            Self::Preview321 => CAMPFIRE_PREVIEW321_VERSION,
        }
    }
}

// A v2.0 rollback must still be able to read a room saved with both
// switches on. Retain the recognized compact profile and add one flag.
mod stored_tuning {
    use super::Tuning;
    use serde::{Deserialize, Deserializer, Serialize, Serializer};
    #[derive(Default, Serialize, Deserialize)]
    #[serde(default)]
    struct Flags {
        tuning: Tuning,
        balance_cpu: bool,
    }
    pub fn serialize<S: Serializer>(mode: &Tuning, s: S) -> Result<S::Ok, S::Error> {
        let both = *mode == Tuning::Combined;
        Flags {
            tuning: if both { Tuning::Compact } else { *mode },
            balance_cpu: both,
        }
        .serialize(s)
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Tuning, D::Error> {
        let flags = Flags::deserialize(d)?;
        Ok(if flags.balance_cpu && flags.tuning == Tuning::Compact {
            Tuning::Combined
        } else {
            flags.tuning
        })
    }
}
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Tuning {
    #[default]
    Standard,
    Balanced,
    Compact,
    Combined,
}
impl Tuning {
    pub fn cpu(self) -> bool {
        matches!(self, Self::Balanced | Self::Combined)
    }
    pub fn memory(self) -> bool {
        matches!(self, Self::Compact | Self::Combined)
    }
    pub fn from_switches(cpu: bool, memory: bool) -> Self {
        match (cpu, memory) {
            (true, true) => Self::Combined,
            (true, false) => Self::Balanced,
            (false, true) => Self::Compact,
            (false, false) => Self::Standard,
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Standard => "引擎默认",
            Self::Balanced => "双核均衡",
            Self::Compact => "多模组省内存",
            Self::Combined => "双核均衡 + 多模组省内存",
        }
    }
    pub fn description(self) -> &'static str {
        match self {
            Self::Standard => "保留 StarveJIT 的默认编译和分配策略。",
            Self::Balanced => "每帧编译预算 2.5 ms，分散集中编译开销。每个世界预留 16 MiB。",
            Self::Compact => "沿用 2.0 的省内存设置。编译预算 2 ms，预留池 8 MiB，方法 JIT 代码池上限 64 MiB，优先归还空闲内存。",
            Self::Combined => "每帧编译预算 2.5 ms，低频函数延后编译。每个世界预留 8 MiB，方法 JIT 代码池上限 64 MiB，优先归还空闲内存。",
        }
    }
}
pub const SJ_BUILDS: &[&str] = &["768999", "768736", "768513", "765779"];
pub const SJ_LIBS: [&str; 2] = ["libstarvejit_dst.so", "libstarvejit.so"];
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum GameEngine {
    #[default]
    Stock,
    StarveJit,
}
impl GameEngine {
    pub fn label(self) -> &'static str {
        match self {
            Self::Stock => "官方原版",
            Self::StarveJit => "StarveJIT",
        }
    }
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Package {
    pub installed: bool,
    /// Dashboard only. The bundled archive will be verified before launch.
    pub deferred: bool,
    pub version: String,
    pub build: String,
    pub issue: String,
    pub builds: Vec<String>,
    pub previous: String,
}
impl Package {
    pub fn blocked(&self, engine: GameEngine) -> bool {
        engine == GameEngine::StarveJit
            && ((!self.installed && !self.deferred) || !self.issue.is_empty())
    }
}
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum LoadState {
    #[default]
    Pending,
    Stock,
    Enabled,
    Disabled,
    Rejected,
    Unconfirmed,
}
impl LoadState {
    pub fn label(self) -> &'static str {
        match self {
            Self::Pending => "等待引擎回执",
            Self::Stock => "官方原版",
            Self::Enabled => "StarveJIT 已加载 · JIT 开启",
            Self::Disabled => "StarveJIT 已加载 · JIT 关闭",
            Self::Rejected => "StarveJIT 加载失败",
            Self::Unconfirmed => "未确认加速 · 查看日志",
        }
    }
}
impl Default for Room {
    fn default() -> Self {
        Self::new(1)
    }
}
pub const WORLDS: [&str; 2] = ["Master", "Caves"];
pub const REDACT: &str = "••••••••";
pub const BUNDLED: [(&str, &str); 5] = [
    ("1185229307", "Epic Healthbar"),
    ("3220336495", "Cook Giant Crops"),
    ("378160973", "Global Positions"),
    ("1595631294", "Smart Minisign"),
    ("3153141705", "Pigman Tribe"),
];
pub fn built_in(id: &str) -> bool {
    BUNDLED.iter().any(|x| x.0 == id)
}
impl Room {
    pub fn uses_campfire(&self) -> bool {
        self.engine == GameEngine::StarveJit && self.campfire_vm
    }
    pub fn campfire_build(&self) -> Option<CampfireBuild> {
        if self.campfire_preview321 {
            return self.uses_campfire().then_some(CampfireBuild::Preview321);
        }
        if self.campfire_release320 {
            return self.uses_campfire().then_some(CampfireBuild::Release320);
        }
        self.uses_campfire()
            .then_some(if self.campfire_preview && self.campfire_memory {
                if self.campfire_simulation && self.campfire_query && self.campfire_scene {
                    if self.campfire_motion && self.campfire_hunt && self.campfire_flow {
                        if self.campfire_delta && self.campfire_cycle && self.campfire_pulse && self.campfire_range {
                            if self.campfire_timer && self.campfire_nursery && self.campfire_bridge {
                                CampfireBuild::Bridge
                            } else if self.campfire_timer && self.campfire_nursery {
                                CampfireBuild::Nursery
                            } else if self.campfire_timer {
                                CampfireBuild::Timer
                            } else {
                                CampfireBuild::Range
                            }
                        } else if self.campfire_delta && self.campfire_cycle && self.campfire_pulse {
                            CampfireBuild::Pulse
                        } else if self.campfire_delta && self.campfire_cycle {
                            CampfireBuild::Cycle
                        } else if self.campfire_delta {
                            CampfireBuild::Delta
                        } else {
                            CampfireBuild::Flow
                        }
                    } else if self.campfire_motion && self.campfire_hunt {
                        CampfireBuild::Hunt
                    } else if self.campfire_motion {
                        CampfireBuild::Motion
                    } else {
                        CampfireBuild::Scene
                    }
                } else if self.campfire_simulation && self.campfire_query {
                    CampfireBuild::Query
                } else if self.campfire_simulation {
                    CampfireBuild::Simulation
                } else {
                    CampfireBuild::Memory
                }
            } else if self.campfire_preview {
                CampfireBuild::Preview
            } else {
                CampfireBuild::Base
            })
    }
    pub fn supports_resource_sharing(&self) -> bool {
        matches!(
            self.campfire_build(),
            Some(
                CampfireBuild::Memory
                    | CampfireBuild::Simulation
                    | CampfireBuild::Query
                    | CampfireBuild::Scene
                    | CampfireBuild::Motion
                    | CampfireBuild::Hunt
                    | CampfireBuild::Flow
                    | CampfireBuild::Delta
                    | CampfireBuild::Cycle
                    | CampfireBuild::Pulse
                    | CampfireBuild::Range
                    | CampfireBuild::Timer
                    | CampfireBuild::Nursery
                    | CampfireBuild::Bridge
                    | CampfireBuild::Release320
                    | CampfireBuild::Preview321
            )
        )
    }
    pub fn engine_label(&self) -> &'static str {
        if self.uses_campfire() {
            "StarveJIT · 营火版"
        } else {
            self.engine.label()
        }
    }
    pub fn new(id: u32) -> Self {
        let slot = (id.saturating_sub(1) % 1000) as u16;
        let offset = slot * 4;
        // Keep room 1 and the established service ports. The first ten
        // pairs fit Klei's LAN discovery range (10998 through 11018).
        // Explicit server.ini ports and existing room files are unaffected.
        let game = match slot {
            0..=8 => 11015 - slot * 2,
            9 => 11017,
            _ => 11015 + offset,
        };
        let world = |i: u16| World {
            port: game + i,
            auth_port: 29567 + offset + i,
            steam_port: 23567 + offset + i,
            preset: if i == 0 {
                "SURVIVAL_TOGETHER"
            } else {
                "DST_CAVE"
            }
            .into(),
            options: BTreeMap::new(),
            level: None,
        };
        Self {
            id,
            revision: 0,
            name: format!("营火世界 {id:02}"),
            description: String::new(),
            mode: "survival".into(),
            intention: "cooperative".into(),
            players: 6,
            pvp: false,
            pause: true,
            voting: true,
            offline: true,
            lan: true,
            tick: 15,
            master_port: 17567 + offset,
            language: "zh".into(),
            caves: true,
            world: [world(0), world(1)],
            same_mods: true,
            mods: vec![],
            members: vec![],
            whitelist_slots: 0,
            steam_group: String::new(),
            group_only: false,
            group_admins: false,
            snapshot_count: 6,
            password: String::new(),
            token: String::new(),
            shard_key: String::new(),
            engine: GameEngine::StarveJit,
            campfire_vm: false,
            campfire_preview: false,
            campfire_memory: false,
            campfire_simulation: false,
            campfire_query: false,
            campfire_scene: false,
            campfire_motion: false,
            campfire_hunt: false,
            campfire_flow: false,
            campfire_delta: false,
            campfire_cycle: false,
            campfire_pulse: false,
            campfire_range: false,
            campfire_timer: false,
            campfire_nursery: false,
            campfire_bridge: false,
            campfire_release320: false,
            campfire_preview321: false,
            tuning: Tuning::Standard,
            split_threads: false,
            auto_threads: false,
            seeded: false,
            memory: 4096,
            cores: 2,
            backup_on_start: false,
            auto_mods: true,
        }
    }
    pub fn demo() -> Self {
        let mut x = Self::new(1);
        x.name = "松林营地".into();
        x.description = "地面与洞穴共用的生存世界".into();
        x.seeded = true;
        x.mods = BUNDLED
            .into_iter()
            .map(|(id, name)| Mod {
                id: id.into(),
                name: name.into(),
                master: true,
                caves: true,
                ..Mod::default()
            })
            .collect();
        x
    }
    pub fn masked(&self) -> Self {
        self.clone().into_masked()
    }
    pub fn into_masked(self) -> Self {
        let mut r = self;
        for s in [&mut r.password, &mut r.token, &mut r.shard_key] {
            if !s.is_empty() {
                *s = REDACT.into()
            }
        }
        r
    }
    pub fn unmask(&mut self, src: &Self) {
        for (a, b) in [
            (&mut self.password, &src.password),
            (&mut self.token, &src.token),
            (&mut self.shard_key, &src.shard_key),
        ] {
            if a == REDACT {
                *a = b.clone()
            }
        }
    }
    pub fn folder(&self) -> String {
        format!("Cluster_{}", self.id)
    }
    pub fn ports(&self) -> Vec<u16> {
        let mut a = vec![self.master_port];
        for w in self.world.iter().take(if self.caves { 2 } else { 1 }) {
            a.extend([w.port, w.auth_port, w.steam_port]);
        }
        a
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Player {
    pub name: String,
    pub id: String,
    pub prefab: String,
    pub world: String,
    pub ping_ms: Option<u32>,
}
/// Leader CPU between consecutive callbacks, restricted to gaps >=50 ms.
/// This identifies little or substantial compute. It does not infer a cause.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct FrameCost {
    pub below_8ms: u32,
    pub at_least_16ms: u32,
    pub peak_us: u32,
}
/// Gaps between consecutive world scheduler callbacks, in real milliseconds.
/// No rendering, network tick or client frame-rate inference.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct FrameWindow {
    pub total: u32,
    pub long: u32,
    pub severe: u32,
    pub peak_ms: u32,
    pub span_ms: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thread: Option<FrameCost>,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Shard {
    pub name: String,
    pub state: String,
    pub pid: u32,
    pub pss: f64,
    pub cpu: f64,
    pub main: f64,
    pub wait: Option<f64>,
    pub cpu_sampled: bool,
    pub players: Vec<Player>,
    pub roster_age: Option<u32>,
    pub roster_seq: u64,
    pub frames: Option<FrameWindow>,
    #[serde(skip_serializing_if = "empty_logs")]
    pub logs: Arc<Vec<String>>,
    pub game_port: u16,
    pub registered: bool,
    pub private_mib: f64,
    pub swap_mib: f64,
    pub lua_mib: Option<f64>,
    pub memory_at: u64,
    pub engine: LoadState,
    pub campfire_loaded: bool,
    pub detected_build: String,
    pub engine_note: String,
    pub native_opts: bool,
    pub resource_requested: bool,
    pub resource_enabled: Option<bool>,
    pub resource_saved_kib: Option<u32>,
    pub resource_received: bool,
    pub resource_archive_records: Option<u32>,
    pub paused: bool,
    pub days: Option<u32>,
    pub season: Option<u8>,
}
fn empty_logs(lines: &[String]) -> bool {
    lines.is_empty()
}
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Binding {
    #[default]
    Unknown,
    Unbound,
    Local,
    Bound,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct SocketCheck {
    pub pid: u32,
    pub port: u16,
    pub binding: Binding,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Status {
    pub room: u32,
    pub phase: String,
    pub message: String,
    pub uptime: u64,
    pub shards: Vec<Shard>,
    pub total_mib: u64,
    pub free_mib: u64,
    pub cpus: u32,
    pub version: String,
    pub compatibility: String,
    pub active: bool,
    pub tuning: Tuning,
    pub placement: String,
    pub performance_revision: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub performance: Option<Arc<crate::Performance>>,
    pub last_save: Option<u64>,
}
impl Status {
    pub fn without_logs(mut self) -> Self {
        for shard in &mut self.shards {
            if !shard.logs.is_empty() {
                shard.logs = Arc::default();
            }
        }
        self
    }
    pub fn stopped(id: u32) -> Self {
        Self {
            room: id,
            phase: "stopped".into(),
            message: "已关闭".into(),
            ..Self::default()
        }
    }
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Backup {
    pub id: String,
    pub at: u64,
    pub bytes: u64,
    pub label: String,
}
/// List entries have no editable world data. Selecting a room fetches its
/// full draft; an index row can never be submitted by the browser as a Room.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct RoomEntry {
    pub id: u32,
    pub name: String,
    pub mode: String,
    pub players: u8,
    pub caves: bool,
}
impl From<&Room> for RoomEntry {
    fn from(r: &Room) -> Self {
        Self {
            id: r.id,
            name: r.name.clone(),
            mode: r.mode.clone(),
            players: r.players,
            caves: r.caves,
        }
    }
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Summary {
    pub lab: bool,
    pub ready: bool,
    pub location: String,
    pub version: String,
    pub rooms: Vec<Room>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub room_index: Vec<RoomEntry>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub archive_index: Vec<RoomEntry>,
    pub active: Vec<u32>,
    pub backups: BTreeMap<u32, Vec<Backup>>,
    pub supported_mods: Vec<String>,
    pub availability: String,
    pub package: Package,
    pub campfire: Package,
    pub campfire_preview: Package,
    #[serde(default)]
    pub campfire_memory: Package,
    #[serde(default)]
    pub campfire_simulation: Package,
    #[serde(default)]
    pub campfire_query: Package,
    #[serde(default)]
    pub campfire_scene: Package,
    #[serde(default)]
    pub campfire_motion: Package,
    #[serde(default)]
    pub campfire_hunt: Package,
    #[serde(default)]
    pub campfire_flow: Package,
    #[serde(default)]
    pub campfire_delta: Package,
    #[serde(default)]
    pub campfire_cycle: Package,
    #[serde(default)]
    pub campfire_pulse: Package,
    #[serde(default)]
    pub campfire_range: Package,
    #[serde(default)]
    pub campfire_timer: Package,
    #[serde(default)]
    pub campfire_nursery: Package,
    #[serde(default)]
    pub campfire_bridge: Package,
    #[serde(default)]
    pub campfire_release320: Package,
    #[serde(default)]
    pub campfire_preview321: Package,
    pub maintenance: Maintenance,
    pub account: String,
    pub role: String,
    pub has_session: Vec<u32>,
    pub archived: Vec<Room>,
    pub suggested_id: u32,
}
impl Summary {
    pub fn package_for(&self, room: &Room) -> &Package {
        match room.campfire_build() {
            Some(CampfireBuild::Base) => &self.campfire,
            Some(CampfireBuild::Preview) => &self.campfire_preview,
            Some(CampfireBuild::Memory) => &self.campfire_memory,
            Some(CampfireBuild::Simulation) => &self.campfire_simulation,
            Some(CampfireBuild::Query) => &self.campfire_query,
            Some(CampfireBuild::Scene) => &self.campfire_scene,
            Some(CampfireBuild::Motion) => &self.campfire_motion,
            Some(CampfireBuild::Hunt) => &self.campfire_hunt,
            Some(CampfireBuild::Flow) => &self.campfire_flow,
            Some(CampfireBuild::Delta) => &self.campfire_delta,
            Some(CampfireBuild::Cycle) => &self.campfire_cycle,
            Some(CampfireBuild::Pulse) => &self.campfire_pulse,
            Some(CampfireBuild::Range) => &self.campfire_range,
            Some(CampfireBuild::Timer) => &self.campfire_timer,
            Some(CampfireBuild::Nursery) => &self.campfire_nursery,
            Some(CampfireBuild::Bridge) => &self.campfire_bridge,
            Some(CampfireBuild::Release320) => &self.campfire_release320,
            Some(CampfireBuild::Preview321) => &self.campfire_preview321,
            None => &self.package,
        }
    }
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Action {
    pub op: String,
    pub world: String,
    pub text: String,
}
impl Action {
    pub fn named(op: &str) -> Self {
        Self {
            op: op.into(),
            ..Self::default()
        }
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Reply {
    pub ok: bool,
    pub message: String,
    pub status: Option<Status>,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ModOption {
    pub key: String,
    pub title: String,
    pub group: String,
    pub list_defaults: Option<Vec<String>>,
    pub incomplete: bool,
    pub help: String,
    pub choices: Vec<(String, serde_json::Value)>,
    pub default: String,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct MemberKey {
    pub id: String,
    pub name: String,
    pub role: String,
    pub rooms: Vec<u32>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct Candidate {
    pub version: String,
    pub sha256: String,
    pub builds: Vec<String>,
    pub compatible: bool,
    pub newer: bool,
    pub message: String,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct PanelRelease {
    pub version: String,
    pub sha256: String,
    pub size: u64,
    pub asset: u64,
    pub newer: bool,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct PanelUpdate {
    pub mirror: String,
    pub self_signed: bool,
    pub host_tools: bool,
    pub managed: bool,
    pub running: String,
    pub previous: String,
    pub pending: String,
    pub notice: String,
    pub reverted: bool,
    pub release: Option<PanelRelease>,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct SteamProgress {
    pub phase: String,
    pub done: u64,
    pub total: u64,
    pub rate: u64,
    pub idle: u64,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct Maintenance {
    pub panel: PanelUpdate,
    pub steam_progress: Option<SteamProgress>,
    pub steam_mode: String,
    pub busy: bool,
    pub op: String,
    pub room: u32,
    pub stage: String,
    pub failed: bool,
    pub entries: Vec<String>,
    pub release: Option<Candidate>,
    pub server_dir: String,
    pub steam_ready: bool,
    pub steam_hint: String,
    pub disk_mib: u64,
    pub mods: BTreeMap<String, u64>,
    pub changed_mods: Vec<String>,
    pub item: String,
    pub library: BTreeMap<String, WorkshopItem>,
    pub cancellable: bool,
}
impl Room {
    pub fn enabled_mods(&self) -> impl Iterator<Item = &Mod> {
        self.mods
            .iter()
            .filter(|m| m.master || (self.caves && !self.same_mods && m.caves))
    }
}

#[derive(Default, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct WorkshopItem {
    pub title: String,
    pub preview: String,
    pub version: String,
    pub updated: u64,
    pub bytes: u64,
    pub revision: String,
    pub clients: bool,
    pub missing: bool,
    pub checked: u64,
}
pub fn steam_preview(url: &str) -> bool {
    [
        "https://images.steamusercontent.com/ugc/",
        "https://steamuserimages-a.akamaihd.net/ugc/",
    ]
    .iter()
    .any(|p| {
        url.strip_prefix(p).is_some_and(|id| {
            !id.is_empty()
                && id.len() < 240
                && id.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'/')
        })
    })
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ModSheet {
    pub options: Vec<ModOption>,
    pub source: String,
    pub note: String,
    pub cached: bool,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct WorkshopQuery {
    pub term: String,
    pub page: u32,
    pub sort: String,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct WorkshopPage {
    pub page: u32,
    pub last: u32,
    pub total: u32,
    pub hits: Vec<WorkshopHit>,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct WorkshopHit {
    pub id: String,
    pub info: WorkshopItem,
    pub description: String,
    pub subscriptions: u64,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct AddItem {
    pub id: String,
    pub revision: u64,
    pub target: String,
}
pub fn workshop_number(text: &str) -> &str {
    let raw = text.trim();
    if let Some((_, query)) = raw.split_once('?') {
        query
            .split('#')
            .next()
            .unwrap_or("")
            .split('&')
            .find_map(|s| s.strip_prefix("id="))
            .unwrap_or("")
    } else {
        raw.strip_prefix("workshop-").unwrap_or(raw)
    }
}

impl Room {
    pub fn add_workshop_item(&mut self, request: &AddItem) -> Result<(), String> {
        if request.revision != self.revision {
            return Err("房间配置已被修改，请先刷新".into());
        }
        if !crate::workshop_id(&request.id) {
            return Err("工坊编号无效".into());
        }
        if !matches!(
            (request.target.as_str(), self.same_mods, self.caves),
            ("both", true, true)
                | ("master", false, _)
                | ("master", true, false)
                | ("caves", false, true)
        ) {
            return Err("启用目标与当前世界设置不符，请刷新页面".into());
        }
        let pos = if let Some(i) = self.mods.iter().position(|m| m.id == request.id) {
            i
        } else {
            self.mods.push(Mod {
                id: request.id.clone(),
                ..Default::default()
            });
            self.mods.len() - 1
        };
        let entry = &mut self.mods[pos];
        if request.target != "caves" {
            entry.master = true
        }
        if request.target != "master" || self.same_mods {
            entry.caves = true
        }
        crate::validate_room(self)
    }
}
