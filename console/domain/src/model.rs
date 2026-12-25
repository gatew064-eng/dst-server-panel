use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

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
    pub config: BTreeMap<String, serde_json::Value>,
    pub cave_config: Option<BTreeMap<String, serde_json::Value>>,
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
    pub seeded: bool,
    pub memory: u32,
    pub cores: u8,
    pub backup_on_start: bool,
    // Old rooms keep their existing update policy until their owner opts in.
    #[serde(default)]
    pub auto_mods: bool,
}
pub const SJ_VERSION: &str = "1.2.12";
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
    pub version: String,
    pub build: String,
    pub issue: String,
    pub builds: Vec<String>,
    pub previous: String,
}
impl Package {
    pub fn blocked(&self, engine: GameEngine) -> bool {
        engine == GameEngine::StarveJit && (!self.installed || !self.issue.is_empty())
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
        let mut r = self.clone();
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

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Player {
    pub name: String,
    pub id: String,
    pub prefab: String,
    pub world: String,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Shard {
    pub name: String,
    pub state: String,
    pub pid: u32,
    pub pss: f64,
    pub cpu: f64,
    pub main: f64,
    pub players: Vec<Player>,
    pub logs: Vec<String>,
    pub engine: LoadState,
    pub detected_build: String,
    pub engine_note: String,
    pub native_opts: bool,
    pub paused: bool,
    pub days: Option<u32>,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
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
    pub last_save: Option<u64>,
}
impl Status {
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
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Summary {
    pub lab: bool,
    pub ready: bool,
    pub location: String,
    pub version: String,
    pub rooms: Vec<Room>,
    pub active: Vec<u32>,
    pub backups: BTreeMap<u32, Vec<Backup>>,
    pub supported_mods: Vec<String>,
    pub availability: String,
    pub package: Package,
    pub maintenance: Maintenance,
    pub account: String,
    pub role: String,
    pub has_session: Vec<u32>,
    pub archived: Vec<Room>,
    pub suggested_id: u32,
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
