//! Data-only migration of Klei room configuration. Never evaluate user-supplied Lua.
use super::*;
use serde_json::{Map, Value};
use std::collections::BTreeMap;
type Result<T> = std::result::Result<T, String>;
struct Literal<'a> {
    bytes: &'a [u8],
    at: usize,
    entries: usize,
}
impl<'a> Literal<'a> {
    fn next(&self) -> u8 {
        self.bytes.get(self.at).copied().unwrap_or_default()
    }
    fn take(&mut self, c: u8) -> bool {
        if self.next() == c {
            self.at += 1;
            true
        } else {
            false
        }
    }
    fn expect(&mut self, c: u8) -> Result<()> {
        self.ws();
        if self.take(c) {
            Ok(())
        } else {
            Err(format!("第 {} 字节附近应为 {}", self.at + 1, c as char))
        }
    }
    fn ws(&mut self) {
        loop {
            while self.next().is_ascii_whitespace() {
                self.at += 1
            }
            if !self.bytes[self.at..].starts_with(b"--") {
                break;
            }
            while self.at < self.bytes.len() && self.next() != b'\n' {
                self.at += 1
            }
        }
    }
    fn ident(&mut self) -> String {
        let start = self.at;
        while self.next().is_ascii_alphanumeric() || self.next() == b'_' {
            self.at += 1
        }
        String::from_utf8_lossy(&self.bytes[start..self.at]).to_string()
    }
    fn string(&mut self) -> Result<String> {
        let q = self.next();
        self.at += 1;
        let mut s = Vec::new();
        while self.at < self.bytes.len() {
            if self.take(q) {
                return String::from_utf8(s).map_err(|_| "字符串需要 UTF-8 编码".into());
            }
            if self.take(b'\\') {
                if self.at >= self.bytes.len() {
                    break;
                }
                let c = self.next();
                self.at += 1;
                s.push(match c {
                    b'n' => b'\n',
                    b't' => b'\t',
                    b'r' => b'\r',
                    b'f' => 12,
                    b'v' => 11,
                    b'b' => 8,
                    b'a' => 7,
                    b'"' | b'\'' | b'\\' => c,
                    b'0'..=b'9' => {
                        let mut n = (c - b'0') as u16;
                        for _ in 0..2 {
                            if self.next().is_ascii_digit() {
                                n = 10 * n + (self.next() - b'0') as u16;
                                self.at += 1
                            } else {
                                break;
                            }
                        }
                        n.try_into().map_err(|_| "Lua 转义数值过大")?
                    }
                    _ => return Err("不支持此 Lua 转义写法".into()),
                })
            } else {
                s.push(self.next());
                self.at += 1
            }
        }
        Err("字符串缺少结束引号".into())
    }
    fn value(&mut self, depth: usize) -> Result<Value> {
        if depth > 12 || self.entries > 25000 {
            return Err("表格过深或配置过大".into());
        }
        self.ws();
        self.entries += 1;
        Ok(match self.next() {
            b'"' | b'\'' => Value::String(self.string()?),
            b'{' => {
                self.at += 1;
                let mut obj = Map::new();
                let mut arr = Vec::new();
                loop {
                    self.ws();
                    if self.take(b'}') {
                        break;
                    }
                    let mut key = None;
                    if self.take(b'[') {
                        let k = self.value(depth + 1)?;
                        match k {
                            Value::String(k) => key = Some(k),
                            Value::Number(n) if n.as_u64() == Some(arr.len() as u64 + 1) => {}
                            _ => return Err("仅支持文本键或从 1 开始的连续数组".into()),
                        }
                        self.expect(b']')?;
                        self.expect(b'=')?;
                    } else if self.next().is_ascii_alphabetic() || self.next() == b'_' {
                        let offset = self.at;
                        let name = self.ident();
                        self.ws();
                        if self.take(b'=') {
                            key = Some(name)
                        } else {
                            self.at = offset
                        }
                    }
                    let val = self.value(depth + 1)?;
                    if let Some(k) = key {
                        if obj.insert(k, val).is_some() {
                            return Err("发现重复的 Lua 表键".into());
                        }
                    } else {
                        arr.push(val)
                    }
                    self.ws();
                    if !self.take(b',') && !self.take(b';') {
                        self.expect(b'}')?;
                        break;
                    }
                }
                if arr.is_empty() {
                    Value::Object(obj)
                } else if obj.is_empty() {
                    Value::Array(arr)
                } else {
                    return Err("暂不支持混用数组和命名字段的 Lua 表".into());
                }
            }
            b'-' | b'0'..=b'9' => {
                let start = self.at;
                while matches!(self.next(), b'0'..=b'9' | b'+' | b'-' | b'.' | b'e' | b'E') {
                    self.at += 1
                }
                serde_json::from_slice(&self.bytes[start..self.at]).map_err(|_| "数字格式不正确")?
            }
            _ => match self.ident().as_str() {
                "true" => Value::Bool(true),
                "false" => Value::Bool(false),
                _ => {
                    return Err(format!(
                        "第 {} 字节附近含有不支持的值，仅接受 Lua 数据表",
                        self.at + 1
                    ))
                }
            },
        })
    }
}
pub fn literal(text: &str) -> Result<Value> {
    if text.len() > 4096 {
        return Err("字面量过大".into());
    }
    let mut p = Literal {
        bytes: text.as_bytes(),
        at: 0,
        entries: 0,
    };
    let v = p.value(0)?;
    p.ws();
    if p.at == p.bytes.len() {
        Ok(v)
    } else {
        Err("只允许常量".into())
    }
}
pub fn literal_table(text: &str) -> Result<BTreeMap<String, Value>> {
    if text.len() > 2 * 1024 * 1024 {
        return Err("配置文件过大".into());
    }
    let mut src = text.trim_start_matches('\u{feff}').trim();
    if let Some(rest) = src.strip_prefix("KLEI") {
        src = rest
            .trim_start()
            .trim_start_matches(|c: char| c.is_ascii_digit())
            .trim_start();
    }
    let mut p = Literal {
        bytes: src.as_bytes(),
        at: 0,
        entries: 0,
    };
    p.ws();
    if p.bytes[p.at..].starts_with(b"return") {
        p.at += 6;
    }
    let value = p.value(0)?;
    p.ws();
    p.take(b';');
    p.ws();
    if p.at != src.len() {
        return Err("数据表之后包含其他语句，已拒绝执行".into());
    }
    serde_json::from_value(value).map_err(|_| "需要以文本键为主的配置表".into())
}
pub fn world_table(world: &mut World, text: &str, index: usize) -> Result<()> {
    let mut values = literal_table(text)?;
    let opts = values
        .get("overrides")
        .and_then(Value::as_object)
        .ok_or("世界配置中未找到 overrides 数据表")?;
    let mut next = world.clone();
    next.options = opts
        .iter()
        .filter_map(|(k, v)| v.as_str().map(|v| (k.clone(), v.to_string())))
        .collect();
    let simple = values.keys().all(|k| {
        matches!(
            k.as_str(),
            "override_enabled" | "worldgen_preset" | "settings_preset" | "overrides"
        )
    }) && opts.len() == next.options.len()
        && values.get("worldgen_preset") == values.get("settings_preset")
        && values.get("override_enabled").and_then(Value::as_bool) == Some(true);
    if let Some(preset) = values.get("worldgen_preset").and_then(Value::as_str) {
        if (index == 1) != preset.starts_with("DST_CAVE") {
            return Err("预设与目标世界不一致".into());
        }
        if simple {
            next.preset = preset.into()
        }
    }
    if let Some(location) = values.get("location").and_then(Value::as_str) {
        if (index == 1) != (location == "cave") {
            return Err("地图位置与目标世界不一致".into());
        }
    }
    if let Some(map) = values.get_mut("overrides").and_then(Value::as_object_mut) {
        map.retain(|_, x| !x.is_string());
    }
    next.level = (!simple).then_some(values);
    *world = next;
    Ok(())
}
pub fn mod_table(room: &mut Room, text: &str, i: usize) -> Result<()> {
    let values = literal_table(text)?;
    let mut mods = room.mods.clone();
    for m in &mut mods {
        if i == 0 {
            m.master = false;
            if room.same_mods {
                m.caves = false
            }
        } else {
            m.caves = false
        }
    }
    for (key, data) in values {
        let enabled = data.get("enabled").and_then(Value::as_bool).unwrap_or(true);
        if key == "dst_rust" {
            continue;
        }
        let id = key
            .strip_prefix("workshop-")
            .or_else(|| key.strip_prefix("lab"))
            .unwrap_or(&key);
        if !workshop_id(id) {
            return Err(format!("模组 {key} 缺少创意工坊编号"));
        }
        if !data.is_object() {
            return Err("模组配置必须是数据表".into());
        }
        let config = if let Some(v) = data.get("configuration_options") {
            serde_json::from_value(v.clone()).map_err(|_| "模组参数的类型错误")?
        } else {
            BTreeMap::new()
        };
        let idx = mods.iter().position(|m| m.id == id).unwrap_or_else(|| {
            mods.push(Mod {
                id: id.into(),
                name: BUNDLED
                    .iter()
                    .find(|(id2, _)| *id2 == id)
                    .map(|v| v.1.to_string())
                    .unwrap_or_default(),
                ..Default::default()
            });
            mods.len() - 1
        });
        let m = &mut mods[idx];
        if i == 0 {
            m.master = enabled;
            m.config = config.into();
            if room.same_mods {
                m.caves = enabled;
                m.cave_config = None
            }
        } else {
            m.caves = enabled;
            m.cave_config = (config != *m.config).then(|| config.into())
        }
    }
    room.mods = mods;
    Ok(())
}
fn ini(text: &str) -> Result<BTreeMap<String, String>> {
    let mut map = BTreeMap::new();
    for line in text.trim_start_matches('\u{feff}').lines() {
        let t = line.trim();
        if t.is_empty() || t.starts_with(['[', '#', ';']) {
            continue;
        }
        let (k, v) = t.split_once('=').ok_or("INI 中存在缺少等号的配置")?;
        let name = k.trim().to_ascii_lowercase();
        if map.insert(name.clone(), v.trim().to_owned()).is_some() {
            return Err(format!("重复的 INI 设置 · {name}"));
        }
    }
    Ok(map)
}
macro_rules! parse {
    ($map:ident,$($name:literal=>$dest:expr),*$(,)?)=>{$(if let Some(v)=$map.get($name){$dest=v.parse().map_err(|_|format!("配置 {} 的值格式不正确",$name))?;})*}
}
pub fn from_cluster(parts: &BTreeMap<String, String>) -> Result<Room> {
    let settings = ini(parts.get("cluster.ini").ok_or("压缩包内缺少 cluster.ini")?)?;
    let mut r = Room::new(0);
    parse!(settings,"cluster_name"=>r.name,"cluster_language"=>r.language,"cluster_description"=>r.description,
        "cluster_intention"=>r.intention,"cluster_password"=>r.password,"game_mode"=>r.mode,"pvp"=>r.pvp,"vote_enabled"=>r.voting,
        "max_players"=>r.players,"pause_when_empty"=>r.pause,"offline_cluster"=>r.offline,"lan_only_cluster"=>r.lan,
        "tick_rate"=>r.tick,"whitelist_slots"=>r.whitelist_slots,"master_port"=>r.master_port,
        "max_snapshots"=>r.snapshot_count,"steam_group_id"=>r.steam_group,"steam_group_only"=>r.group_only,
        "steam_group_admins"=>r.group_admins);
    r.caves = parts.contains_key("Caves/server.ini");
    r.token = parts
        .get("cluster_token.txt")
        .map(|s| s.trim().to_string())
        .unwrap_or_default();
    r.same_mods =
        !r.caves || parts.get("Master/modoverrides.lua") == parts.get("Caves/modoverrides.lua");
    for (i, shard) in WORLDS.iter().enumerate() {
        if i == 1 && !r.caves {
            break;
        }
        let w = &mut r.world[i];
        if let Some(s) = parts.get(&format!("{shard}/server.ini")) {
            let server = ini(s)?;
            parse!(server,"server_port"=>w.port,"master_server_port"=>w.steam_port,"authentication_port"=>w.auth_port);
        }
        for file in ["leveldataoverride.lua", "worldgenoverride.lua"] {
            if let Some(data) = parts
                .get(&format!("{shard}/{file}"))
                .filter(|s| !s.trim().is_empty())
            {
                world_table(w, data, i).map_err(|e| format!("{shard}/{file} · {e}"))?;
                break;
            }
        }
        if let Some(data) = parts
            .get(&format!("{shard}/modoverrides.lua"))
            .filter(|s| !s.trim().is_empty())
        {
            mod_table(&mut r, data, i).map_err(|e| format!("{shard} 模组 · {e}"))?;
        }
    }
    for (file, role) in [
        ("adminlist.txt", "admin"),
        ("whitelist.txt", "reserved"),
        ("blocklist.txt", "ban"),
    ] {
        if let Some(body) = parts.get(file) {
            for line in body.lines().map(str::trim).filter(|s| !s.is_empty()) {
                r.members.push(Member {
                    id: line.to_string(),
                    role: role.into(),
                    ..Default::default()
                })
            }
        }
    }
    validate_room(&r)?;
    Ok(r)
}
