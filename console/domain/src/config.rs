//! The browser and the server use exactly the same file generator.
use crate::*;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;
pub fn valid_key(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 48
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}
// Random starting seasons are combinations in DST, not the literal "random".
// Keep the generic key constraints for all other fields.
fn world_value(key: &str, value: &str) -> bool {
    valid_key(value)
        || (key == "season_start"
            && matches!(
                value,
                "autumn|spring" | "winter|summer" | "autumn|winter|spring|summer"
            ))
}
pub fn workshop_id(s: &str) -> bool {
    (5..=18).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_digit()) && !s.starts_with('0')
}
pub fn validate_room(r: &Room) -> Result<(), String> {
    let clean = |s: &str, max: usize| {
        s.chars().count() <= max && !s.chars().any(char::is_control) && s.trim() == s
    };
    if !clean(&r.name, 48) || r.name.is_empty() {
        return Err("房间名称需为 1 到 48 个字符，首尾不能有空格".into());
    }
    if !clean(&r.description, 300)
        || !clean(&r.password, 96)
        || !clean(&r.token, 1024)
        || !clean(&r.shard_key, 128)
    {
        return Err("描述或凭据超长，或包含换行和多余空格".into());
    }
    if !matches!(
        r.mode.as_str(),
        "survival" | "endless" | "wilderness" | "relaxed" | "lightsout"
    ) || !matches!(
        r.intention.as_str(),
        "social" | "cooperative" | "competitive" | "madness"
    ) || !matches!(r.language.as_str(), "zh" | "en" | "zht")
    {
        return Err("请选择有效的模式、风格和语言".into());
    }
    if !(1..=64).contains(&r.players)
        || r.whitelist_slots > r.players
        || !(1..=60).contains(&r.tick)
        || !(1..=99).contains(&r.snapshot_count)
    {
        return Err("人数、预留位、网络频率或快照数量不正确".into());
    }
    if r.steam_group.len() > 22
        || !r.steam_group.bytes().all(|b| b.is_ascii_digit())
        || r.group_only && r.steam_group.is_empty()
    {
        return Err("请填入正确的 Steam 群组 ID".into());
    }
    if !(1..=4).contains(&r.cores) || !(1536..=6144).contains(&r.memory) {
        return Err("请分配 1 到 4 核、1536 到 6144 MiB 内存".into());
    }
    let mut seen = BTreeSet::new();
    for p in r.ports() {
        if p < 1024 || !seen.insert(p) {
            return Err(format!("端口 {p} 重复或小于 1024"));
        }
    }
    for (i, w) in r.world.iter().enumerate() {
        if !(if i == 0 {
            matches!(
                w.preset.as_str(),
                "SURVIVAL_TOGETHER"
                    | "RELAXED"
                    | "ENDLESS"
                    | "WILDERNESS"
                    | "LIGHTS_OUT"
                    | "COMPLETE_DARKNESS"
            )
        } else {
            matches!(w.preset.as_str(), "DST_CAVE" | "DST_CAVE_PLUS")
        }) {
            return Err("地图预设与世界类型不匹配".into());
        }
        if w.level
            .as_ref()
            .is_some_and(|l| l.len() > 100 || l.values().any(|v| !json_ok(v, 0)))
        {
            return Err("完整世界设置过大或含有不支持的值".into());
        }
        if w.options.len() > 250
            || !w
                .options
                .iter()
                .all(|(k, v)| valid_key(k) && world_value(k, v))
        {
            return Err("地图选项的名称或取值无效".into());
        }
    }
    if r.mods.len() > 240 || r.members.len() > 500 {
        return Err("配置超出本地管理容量".into());
    }
    let mut ids = BTreeSet::new();
    for m in &r.mods {
        if !workshop_id(&m.id) || !ids.insert(&m.id) || !clean(&m.name, 100) {
            return Err("模组编号重复或信息无效".into());
        }
        for c in [Some(&m.config), m.cave_config.as_ref()]
            .into_iter()
            .flatten()
        {
            if c.len() > 250
                || !c
                    .iter()
                    .all(|(k, v)| !k.is_empty() && k.len() <= 160 && json_ok(v, 0))
            {
                return Err("模组选项过深或超过允许长度".into());
            }
        }
    }
    let mut users = BTreeSet::new();
    for u in &r.members {
        if !valid_key(&u.id)
            || !u.id.starts_with("KU_")
            || u.id.len() < 6
            || !clean(&u.name, 64)
            || !users.insert(&u.id)
            || !matches!(u.role.as_str(), "admin" | "reserved" | "ban")
        {
            return Err("请检查玩家的 KU_ 编号及重复记录".into());
        }
    }
    Ok(())
}
pub fn json_ok(v: &Value, depth: usize) -> bool {
    if depth > 7 {
        return false;
    }
    match v {
        Value::Null => false,
        Value::String(s) => s.len() <= 2048,
        Value::Object(m) => {
            m.len() < 256
                && m.iter()
                    .all(|(k, v)| k.len() <= 160 && json_ok(v, depth + 1))
        }
        Value::Array(a) => a.len() < 256 && a.iter().all(|v| json_ok(v, depth + 1)),
        _ => true,
    }
}
pub fn quoted(s: &str) -> String {
    let mut a = String::with_capacity(s.len() + 2);
    append_quoted(&mut a, s);
    a
}
fn append_quoted(a: &mut String, s: &str) {
    a.push('"');
    for c in s.chars() {
        match c {
            '"' => a.push_str("\\\""),
            '\\' => a.push_str("\\\\"),
            '\n' => a.push_str("\\n"),
            '\r' => a.push_str("\\r"),
            x if x.is_control() => {
                let _ = write!(a, "\\{:03}", x as u32);
            }
            x => a.push(x),
        }
    }
    a.push('"');
}
pub fn lua(v: &Value) -> String {
    let mut text = String::new();
    append_lua(&mut text, v);
    text
}
fn append_pairs<'a>(text: &mut String, entries: impl IntoIterator<Item = (&'a String, &'a Value)>) {
    text.push('{');
    for (index, (key, value)) in entries.into_iter().enumerate() {
        if index > 0 {
            text.push_str(", ")
        }
        text.push('[');
        append_quoted(text, key);
        text.push_str("] = ");
        append_lua(text, value);
    }
    text.push('}');
}
fn append_lua(text: &mut String, v: &Value) {
    match v {
        Value::String(s) => append_quoted(text, s),
        Value::Array(a) => {
            text.push('{');
            for (index, v) in a.iter().enumerate() {
                if index > 0 {
                    text.push_str(", ")
                }
                append_lua(text, v);
            }
            text.push('}');
        }
        Value::Object(m) => append_pairs(text, m),
        Value::Null => text.push_str("nil"),
        v => {
            let _ = write!(text, "{v}");
        }
    }
}
/// Files contain private values only inside the operator's private data directory.
pub fn files(r: &Room, local: bool) -> BTreeMap<String, String> {
    let mut result = BTreeMap::new();
    let mut ini=format!("[GAMEPLAY]\ngame_mode = {}\nmax_players = {}\npvp = {}\npause_when_empty = {}\nvote_enabled = {}\nvote_kick_enabled = {}\n\n[NETWORK]\ncluster_name = {}\ncluster_description = {}\ncluster_intention = {}\ncluster_password = {}\ncluster_language = {}\nlan_only_cluster = {}\noffline_cluster = {}\ntick_rate = {}\nwhitelist_slots = {}\n",match r.mode.as_str(){"relaxed"|"wilderness"|"lightsout"=>"survival",v=>v},r.players,r.pvp,r.pause,r.voting,r.voting,r.name,r.description,r.intention,r.password,r.language,local||r.lan,local||r.offline,r.tick,r.whitelist_slots);
    if !r.steam_group.is_empty() {
        let _ = write!(
            ini,
            "\n[STEAM]\nsteam_group_id = {}\nsteam_group_only = {}\nsteam_group_admins = {}\n",
            r.steam_group, r.group_only, r.group_admins
        );
    }
    let _=write!(ini,"\n[MISC]\nconsole_enabled = true\nmax_snapshots = {}\n\n[SHARD]\nshard_enabled = {}\nbind_ip = 127.0.0.1\nmaster_ip = 127.0.0.1\nmaster_port = {}\ncluster_key = {}\n",r.snapshot_count,r.caves,r.master_port,r.shard_key);
    result.insert("cluster.ini".into(), ini);
    if !local && !r.token.is_empty() {
        result.insert("cluster_token.txt".into(), r.token.clone());
    }
    for (i, world) in r.world.iter().enumerate() {
        if i == 1 && !r.caves {
            continue;
        }
        let n = WORLDS[i];
        result.insert(format!("{n}/server.ini"),format!("[NETWORK]\nserver_port = {}\n\n[SHARD]\nis_master = {}\nname = {n}\nid = {}\n\n[STEAM]\nmaster_server_port = {}\nauthentication_port = {}\n\n[ACCOUNT]\nencode_user_path = true\n",world.port,i==0,100+i,world.steam_port,world.auth_port));
        let mut gen=format!("return {{\n  override_enabled = true,\n  worldgen_preset = {},\n  settings_preset = {},\n  overrides = {{\n",quoted(&world.preset),quoted(&world.preset));
        for (k, v) in &world.options {
            let _ = writeln!(gen, "    [{}] = {},", quoted(k), quoted(v));
        }
        gen.push_str("  },\n}\n");
        if let Some(mut value) = world.level.clone() {
            let opts = value
                .entry("overrides".into())
                .or_insert_with(|| Value::Object(Default::default()));
            if let Some(map) = opts.as_object_mut() {
                map.retain(|_, v| !v.is_string());
                for (k, v) in &world.options {
                    map.insert(k.clone(), Value::String(v.clone()));
                }
            }
            let mut code = String::from("return ");
            append_pairs(&mut code, &value);
            code.push('\n');
            result.insert(format!("{n}/leveldataoverride.lua"), code);
        } else {
            result.insert(format!("{n}/worldgenoverride.lua"), gen);
        }
        if i == 1 && r.same_mods {
            if let Some(master) = result.get("Master/modoverrides.lua").cloned() {
                result.insert(format!("{n}/modoverrides.lua"), master);
                continue;
            }
        }
        let mut mods = String::from("return {\n");
        for m in &r.mods {
            if !(if i == 0 || r.same_mods {
                m.master
            } else {
                m.caves
            }) {
                continue;
            }
            let code = if local && built_in(&m.id) {
                format!("lab{}", m.id)
            } else {
                format!("workshop-{}", m.id)
            };
            let c = if i == 1 && !r.same_mods {
                m.cave_config.as_ref().unwrap_or(&m.config)
            } else {
                &m.config
            };
            let _ = write!(
                mods,
                "  [{}] = {{ enabled = true, configuration_options = ",
                quoted(&code)
            );
            append_pairs(&mut mods, c.iter());
            mods.push_str(" },\n");
        }
        mods.push_str("}\n");
        result.insert(format!("{n}/modoverrides.lua"), mods);
    }
    for (role, file) in [
        ("admin", "adminlist.txt"),
        ("reserved", "whitelist.txt"),
        ("ban", "blocklist.txt"),
    ] {
        result.insert(
            file.into(),
            r.members
                .iter()
                .filter(|m| m.role == role)
                .map(|m| format!("{}\n", m.id))
                .collect(),
        );
    }
    result
}
pub fn public_files(room: &Room, local: bool) -> BTreeMap<String, String> {
    let r = room.masked();
    let mut fs = files(&r, local);
    fs.remove("cluster_token.txt");
    fs
}
