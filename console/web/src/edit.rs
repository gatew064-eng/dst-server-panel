use super::*;

fn field(s: &mut Page, k: &str, v: String, b: bool) -> bool {
    let r = &mut s.room;
    let i = s.world;
    let mut changed = true;
    let mut redraw = false;
    match k {
        "login" | "text" => {
            s.text = v;
            changed = false
        }
        "title" => {
            s.title = v;
            changed = false
        }
        "role" => {
            s.role = v;
            changed = false
        }
        "param_key" | "param_value" | "param_kind" => {
            changed = false;
            if let Some(p) = s.parameter.as_mut() {
                match k {
                    "param_key" => p.key = v,
                    "param_kind" => {
                        p.kind = v;
                        if p.kind == "bool" && !matches!(p.value.as_str(), "true" | "false") {
                            p.value = "true".into();
                        }
                        redraw = true
                    }
                    _ => p.value = v,
                }
            }
        }
        "option_group" => {
            s.option_group = v;
            s.option_page = 0;
            changed = false;
            redraw = true;
        }
        "shop_term" => {
            s.shop_term = v;
            changed = false;
        }
        "shop_sort" => {
            s.shop_sort = v;
            changed = false;
        }
        "mod_id" => {
            s.mod_id = v;
            s.option_search.clear();
            s.option_page = 0;
            s.option_group.clear();
            s.configured_only = false;
            s.options.clear();
            s.options_state.clear();
            changed = false
        }
        "mod_name" => {
            s.mod_name = v;
            changed = false
        }
        "mod_body" => {
            s.mod_body = v;
            changed = false
        }
        "preview" => {
            s.preview = v;
            changed = false;
            redraw = true
        }
        "name" => r.name = v,
        "description" => r.description = v,
        "language" => r.language = v,
        "password" => {
            r.password = if v.is_empty()
                && s.summary
                    .rooms
                    .iter()
                    .any(|it| it.id == r.id && it.password == REDACT)
            {
                REDACT.into()
            } else {
                v
            }
        }
        "token" => {
            r.token = if v.is_empty()
                && s.summary
                    .rooms
                    .iter()
                    .any(|it| it.id == r.id && it.token == REDACT)
            {
                REDACT.into()
            } else {
                v
            }
        }
        "shard_key" => r.shard_key = if v.is_empty() { REDACT.into() } else { v },
        "players" => r.players = v.parse().unwrap_or(0),
        "slots" => r.whitelist_slots = v.parse().unwrap_or(255),
        "tick" => r.tick = v.parse().unwrap_or(0),
        "snapshots" => r.snapshot_count = v.parse().unwrap_or(0),
        "master_port" => r.master_port = v.parse().unwrap_or(0),
        "port" => r.world[i].port = v.parse().unwrap_or(0),
        "steam_port" => r.world[i].steam_port = v.parse().unwrap_or(0),
        "auth_port" => r.world[i].auth_port = v.parse().unwrap_or(0),
        "mode" => {
            if r.world[0].level.is_none() {
                r.world[0].preset = match v.as_str() {
                    "endless" => "ENDLESS",
                    "wilderness" => "WILDERNESS",
                    "relaxed" => "RELAXED",
                    "lightsout" => "LIGHTS_OUT",
                    _ => "SURVIVAL_TOGETHER",
                }
                .into();
            }
            r.mode = v;
            redraw = true;
        }
        "intention" => r.intention = v,
        "pvp" => r.pvp = b,
        "pause" => r.pause = b,
        "voting" => r.voting = b,
        "lan" => r.lan = b,
        "offline" => r.offline = b,
        "steam_group" => r.steam_group = v,
        "group_only" => r.group_only = b,
        "group_admins" => r.group_admins = b,
        "caves" => {
            r.caves = b;
            if !b {
                s.world = 0
            }
            redraw = true;
        }
        "seeded" => {
            r.seeded = b;
            redraw = true
        }
        "same_mods" => {
            s.mod_marks = None;
            r.same_mods = b;
            s.world = 0;
            redraw = true
        }
        "preset" => {
            if s.locked() || s.route != "world" || s.room.world[i].level.is_some() {
                return false;
            }
            s.room.world[i].preset = v;
            s.dirty = s.creating || !s.summary.rooms.iter().any(|r| r == &s.room);
            return true;
        }
        "auto_mods" => {
            r.auto_mods = b;
            redraw = true;
        }
        "backup_on_start" => r.backup_on_start = b,
        "cores" => r.cores = v.parse().unwrap_or(0),
        "memory" => r.memory = v.parse().unwrap_or(0),
        _ if k.starts_with("listvalue-") => {
            changed = false;
            if let Some(item) = k[10..].parse::<usize>().ok().and_then(|i| s.options.get(i)) {
                if let Ok(mut cfg) = serde_json::from_str::<ModConfig>(&s.mod_body) {
                    let values: Vec<String> = v
                        .lines()
                        .map(str::trim)
                        .filter(|t| !t.is_empty())
                        .map(str::to_owned)
                        .collect();
                    if item.list_defaults.as_ref() == Some(&values) {
                        cfg.remove(&item.key);
                    } else {
                        cfg.insert(item.key.clone(), Value::from(values));
                    }
                    if let Ok(raw) = serde_json::to_string_pretty(&cfg) {
                        s.mod_body = raw;
                    }
                }
            }
        }
        _ if k.starts_with("option-") => {
            changed = false;
            if let Some(item) = k[7..].parse::<usize>().ok().and_then(|i| s.options.get(i)) {
                if let Ok(mut values) =
                    serde_json::from_str::<std::collections::BTreeMap<String, Value>>(&s.mod_body)
                {
                    if let Some((_, value)) =
                        v.parse::<usize>().ok().and_then(|i| item.choices.get(i))
                    {
                        values.insert(item.key.clone(), value.clone());
                    } else {
                        values.remove(&item.key);
                    }
                    s.mod_body = serde_json::to_string_pretty(&values).unwrap_or_default();
                }
            }
        }
        _ if k.starts_with("enabled-") => {
            if let Some(m) = r.mods.iter_mut().find(|m| m.id == k[8..]) {
                if r.same_mods || i == 0 {
                    m.master = b;
                    if r.same_mods {
                        m.caves = b
                    }
                } else {
                    m.caves = b
                }
            }
            redraw = true;
        }
        _ if k.starts_with("keyroom-") => {
            if let Ok(id) = k[8..].parse() {
                s.group.retain(|v| *v != id);
                if b {
                    s.group.push(id)
                }
            }
            changed = false
        }
        _ => changed = false,
    }
    if changed {
        s.dirty = true
    }
    redraw
}
fn assign(key: String, v: String, checked: bool) {
    if state(|s| field(s, &key, v, checked)) {
        draw()
    } else {
        update_savebar()
    }
}
pub(crate) fn update_savebar() {
    let (dirty, busy) = state(|s| (s.dirty, s.busy));
    let d = doc();
    if let Some(el) = d.get_element_by_id("unsaved") {
        el.set_class_name(if dirty { "unsaved show" } else { "unsaved" });
        for id in ["save", "save-start", "undo"] {
            if let Some(el) = d.get_element_by_id(id) {
                if dirty && !busy {
                    let _ = el.remove_attribute("disabled");
                } else {
                    let _ = el.set_attribute("disabled", "");
                }
            }
        }
    }
}
pub fn input(e: Event) {
    let Some(el) = e.target().and_then(|v| v.dyn_into::<Element>().ok()) else {
        return;
    };
    let Some(key) = el.get_attribute("data-input") else {
        return;
    };
    if let Some(n) = el.dyn_ref::<HtmlInputElement>() {
        if key == "jump" {
            if let Some(out) = doc().get_element_by_id("jump-results") {
                out.set_inner_html(&state(|s| {
                    s.text = n.value();
                    views::navigation::matches(s).into_string()
                }));
                out.set_scroll_top(0);
            }
            return;
        }
        if key == "world_search" {
            state(|s| s.world_search = n.value());
            views::worlds::filter_results();
            return;
        }
        if key == "option_search" || key == "mod_search" {
            let options = key == "option_search";
            state(|s| {
                if options {
                    s.option_search = n.value();
                    s.option_page = 0;
                } else {
                    s.mod_search = n.value();
                    if let Some(m) = s.mod_marks.as_mut() {
                        m.clear();
                    }
                    s.mod_page = 0;
                }
            });
            views::replace_results(options);
            return;
        }
        if !matches!(n.type_().as_str(), "file" | "checkbox" | "radio") {
            assign(key, n.value(), false)
        }
    } else if let Some(n) = el.dyn_ref::<web_sys::HtmlTextAreaElement>() {
        if let Some(index) = key
            .strip_prefix("listvalue-")
            .and_then(|x| x.parse::<usize>().ok())
        {
            let text = n.value();
            let configured = state(|s| {
                s.options
                    .get(index)
                    .and_then(|o| o.list_defaults.as_ref())
                    .is_none_or(|default| {
                        text.lines()
                            .map(str::trim)
                            .filter(|v| !v.is_empty())
                            .ne(default.iter().map(String::as_str))
                    })
            });
            if let Ok(Some(label)) = n.closest("label.field") {
                let _ = label
                    .set_attribute("data-configured", if configured { "true" } else { "false" });
            }
            assign(key, text, false)
        } else {
            assign(key, n.value(), false)
        }
    }
}
pub fn change(e: Event) {
    let Some(el) = e.target().and_then(|v| v.dyn_into::<Element>().ok()) else {
        return;
    };
    let Some(key) = el.get_attribute("data-input") else {
        return;
    };
    if let Some(n) = el.dyn_ref::<web_sys::HtmlSelectElement>() {
        if let Some(k) = key.strip_prefix("opt-") {
            views::worlds::change("world-pick", k, &n.value());
            return;
        }
        if key.starts_with("option-") {
            let custom = !n.value().is_empty();
            assign(key, n.value(), false);
            if !custom && state(|s| s.configured_only) {
                views::replace_results(true);
            } else if let Ok(Some(label)) = n.closest("label.field") {
                let _ =
                    label.set_attribute("data-configured", if custom { "true" } else { "false" });
            }
            return;
        }
        if key == "mod_order" {
            state(|s| {
                s.mod_order = n.value().parse::<u8>().unwrap_or(0).min(4);
                if let Some(m) = s.mod_marks.as_mut() {
                    m.clear();
                }
                s.mod_page = 0;
            });
            views::replace_results(false);
            return;
        }
        if key == "shop_sort" {
            assign(key, n.value(), false);
            click("shop-search", "1");
            return;
        }
        if key == "select-room" {
            click("select", &n.value());
            return;
        }
        assign(key, n.value(), false)
    } else if let Some(n) = el.dyn_ref::<HtmlInputElement>() {
        if n.type_() == "checkbox" {
            assign(key.clone(), n.value(), n.checked())
        }
        if key == "mod_id" {
            load_options()
        }
        if n.type_() == "file" {
            if let Some(file) = n.files().and_then(|files| files.get(0)) {
                n.set_value("");
                upload(file)
            }
        }
    }
}
fn load_options() {
    let id = state(|s| workshop_number(&s.mod_id).to_string());
    if !workshop_id(&id) {
        return;
    }
    state(|s| {
        s.options_state = "正在读取本机模组…".into();
        s.options.clear()
    });
    spawn_local(async move {
        let lang = state(|s| s.room.language.clone());
        let opts: Web<ModSheet> = read(&format!("options/{id}?lang={lang}")).await;
        let ok = state(|s| {
            if s.modal != "mod" || workshop_number(&s.mod_id) != id {
                return false;
            }
            match opts {
                Err(e) => {
                    s.options.clear();
                    s.options_state = e;
                }
                Ok(result) => {
                    s.options = result.options;
                    let count = s.options.len();
                    let label = match result.source.as_str() {
                        "dynamic" => "动态识别",
                        "static" => "静态识别",
                        _ => "已识别",
                    };
                    s.options_state = if count == 0 {
                        result.note
                    } else {
                        let extra = if result.cached { " · 已缓存" } else { "" };
                        format!(
                            "{label} {count} 项{extra}。{}",
                            if result.note.is_empty() {
                                "未修改的选项沿用模组默认值。"
                            } else {
                                &result.note
                            }
                        )
                    };
                }
            }
            true
        });
        if ok {
            draw()
        }
    })
}
fn modal(kind: &str, id: &str) {
    state(|s| {
        s.clear_dialog();
        s.modal = kind.into();
        s.selection = id.into();
        match kind {
            "mod" => {
                s.mod_body = "{}".into();
                if let Some(m) = s.room.mods.iter().find(|m| m.id == id) {
                    s.mod_id = m.id.clone();
                    s.mod_name = m.name.clone();
                    let config = if s.world == 1 && !s.room.same_mods {
                        m.cave_config.as_ref().unwrap_or(&m.config)
                    } else {
                        &m.config
                    };
                    s.mod_body = serde_json::to_string_pretty(config).unwrap_or_default();
                }
            }
            "member" => {
                s.role = "admin".into();
                if let Some(m) = s.room.members.iter().find(|m| m.id == id) {
                    s.title = m.name.clone();
                    s.text = m.id.clone();
                    s.role = m.role.clone();
                } else if !id.is_empty() {
                    s.text = id.into();
                    if let Some(p) = s
                        .status
                        .shards
                        .iter()
                        .flat_map(|v| v.players.iter())
                        .find(|p| p.id == id)
                    {
                        s.title = p.name.clone();
                    }
                }
            }
            "key" => {
                s.role = "viewer".into();
                if s.room.id != 0 {
                    s.group.push(s.room.id)
                }
            }
            "preview" => s.preview = "cluster.ini".into(),
            "lua-world" | "lua-mod" => {
                let name = if kind == "lua-mod" {
                    "modoverrides.lua"
                } else if s.room.world[s.world].level.is_some() {
                    "leveldataoverride.lua"
                } else {
                    "worldgenoverride.lua"
                };
                s.text = public_files(&s.room, false)
                    .get(&format!("{}/{name}", WORLDS[s.world]))
                    .cloned()
                    .unwrap_or_default();
            }
            _ => {}
        }
    });
    draw()
}
fn confirm(act: &str, key: &str) {
    state(|s| {
        s.clear_dialog();
        s.modal = "confirm".into();
        s.action = act.into();
        s.selection = key.into()
    });
    draw()
}
type ModConfig = std::collections::BTreeMap<String, Value>;

fn parameter_action(s: &mut Page, act: &str, id: &str) -> Web<()> {
    if s.modal != "mod" || s.mod_advanced {
        return Err("请先打开参数表单".into());
    }
    let mut data: ModConfig =
        serde_json::from_str(&s.mod_body).map_err(|_| "请先修正 JSON 格式")?;
    match act {
        "param-cancel" => {
            s.parameter = None;
            return Ok(());
        }
        "param-add" | "param-edit" => {
            let source = (act == "param-edit").then(|| id.to_owned());
            let (kind, value) = match source.as_ref().and_then(|key| data.get(key)) {
                Some(Value::Bool(v)) => ("bool", v.to_string()),
                Some(Value::Number(v)) => ("number", v.to_string()),
                Some(Value::String(v)) => ("text", v.clone()),
                Some(_) => return Err("嵌套参数请使用高级 JSON".into()),
                None => ("bool", "true".into()),
            };
            s.parameter = Some(Parameter {
                source,
                key: id.into(),
                kind: kind.into(),
                value,
            });
            return Ok(());
        }
        "param-remove" => {
            data.remove(id);
        }
        "param-save" => {
            let Some(p) = s.parameter.as_ref() else {
                return Ok(());
            };
            let key = p.key.trim();
            if key.is_empty() || key.len() > 160 || key.chars().any(char::is_control) {
                return Err("请填写有效的模组参数名".into());
            }
            if p.source.as_deref() != Some(key)
                && (data.contains_key(key) || s.options.iter().any(|v| v.key == key))
            {
                return Err("已有同名参数，请直接修改原选项".into());
            }
            let value = match p.kind.as_str() {
                "bool" => Value::Bool(p.value.parse().map_err(|_| "请选择开关状态")?),
                "number" => Value::Number(p.value.trim().parse().map_err(|_| "请填写有效数字")?),
                "text" => Value::String(p.value.clone()),
                _ => return Err("请选择参数类型".into()),
            };
            if let Some(k) = &p.source {
                data.remove(k);
            }
            data.insert(key.into(), value);
            s.parameter = None;
        }
        _ => return Err("未知操作".into()),
    }
    s.mod_body = serde_json::to_string_pretty(&data).map_err(|_| "写入参数失败")?;
    Ok(())
}
fn apply_editor() -> Web<()> {
    state(|s| {
        let mut r = s.room.clone();
        match s.modal.as_str() {
            "mod" => {
                if s.parameter.is_some() {
                    parameter_action(s, "param-save", "")?;
                }
                let id = workshop_number(&s.mod_id);
                if !workshop_id(id) {
                    return Err("请填写有效的创意工坊编号或链接".into());
                }
                if r.mods.iter().any(|m| m.id == id && m.id != s.selection) {
                    return Err("此模组已在列表中".into());
                }
                let cfg: std::collections::BTreeMap<String, Value> =
                    serde_json::from_str(s.mod_body.trim())
                        .map_err(|e| format!("模组参数需要 JSON 对象 · {e}"))?;
                let mut name = s.mod_name.trim().to_string();
                if name.is_empty() {
                    name = BUNDLED
                        .iter()
                        .find(|m| m.0 == id)
                        .map(|x| x.1.to_string())
                        .unwrap_or_default()
                }
                let cave = s.world == 1 && !r.same_mods;
                if let Some(m) = r.mods.iter_mut().find(|m| m.id == s.selection) {
                    m.id = id.into();
                    m.name = name;
                    if cave {
                        m.cave_config = Some(cfg.into())
                    } else {
                        if !r.same_mods && m.cave_config.is_none() {
                            m.cave_config = Some(m.config.clone());
                        }
                        m.config = cfg.into()
                    }
                } else {
                    let (config, cave_config) = if cave {
                        (Default::default(), Some(cfg.into()))
                    } else {
                        (cfg.into(), None)
                    };
                    r.mods.push(Mod {
                        id: id.into(),
                        name,
                        master: !cave,
                        caves: cave || r.same_mods,
                        config,
                        cave_config,
                    });
                }
            }
            "member" => {
                let id = s.text.trim();
                if !valid_key(id) || !id.starts_with("KU_") || id.len() < 6 {
                    return Err("请输入以 KU_ 开头的玩家编号".into());
                }
                if r.members.iter().any(|m| m.id == id && m.id != s.selection) {
                    return Err("此玩家已在名单中".into());
                }
                r.members.retain(|m| m.id != s.selection);
                r.members.push(Member {
                    id: id.into(),
                    name: s.title.trim().into(),
                    role: s.role.clone(),
                });
            }
            "lua-world" => world_table(&mut r.world[s.world], &s.text, s.world)?,
            "lua-mod" => mod_table(&mut r, &s.text, s.world)?,
            _ => return Err("此编辑器已经关闭".into()),
        }
        validate_room(&r)?;
        s.room = r;
        s.dirty = true;
        s.clear_dialog();
        Ok(())
    })
}
fn browse(page: u32) {
    let query = state(|s| {
        if s.shop_pending || !s.owner() {
            return None;
        }
        s.shop_open = true;
        s.shop_pending = true;
        s.shop_message.clear();
        Some((
            s.key.clone(),
            WorkshopQuery {
                term: s.shop_term.trim().to_string(),
                page,
                sort: s.shop_sort.clone(),
            },
        ))
    });
    let Some((key, q)) = query else { return };
    draw();
    spawn_local(async move {
        let result = send::<WorkshopPage>("workshop/search", &q).await;
        let show = state(|s| {
            if s.key != key {
                return false;
            }
            s.shop_pending = false;
            match result {
                Ok(page) => {
                    s.shop_page = Some(page);
                    s.shop_last_term = q.term;
                    s.shop_message.clear();
                }
                Err(e) => {
                    s.shop_page = None;
                    s.shop_message = e;
                }
            }
            s.route == "mods" && s.shop_open && s.modal.is_empty()
        });
        if show {
            draw();
            win().scroll_to_with_x_and_y(0., 0.)
        }
    });
}
fn shop_add(id: &str) {
    let info = state(|s| {
        if s.locked()
            || s.summary.maintenance.busy
            || s.busy
            || s.dirty
            || s.creating
            || !s.summary.active.is_empty()
        {
            return None;
        }
        let target = if !s.room.caves {
            "master"
        } else if s.room.same_mods {
            "both"
        } else if s.world == 1 {
            "caves"
        } else {
            "master"
        };
        let hit = s.shop_page.as_ref()?.hits.iter().find(|v| v.id == id)?;
        let request = AddItem {
            id: id.into(),
            revision: s.room.revision,
            target: target.into(),
        };
        Some((s.room.id, s.world, request, s.summary.lab, hit.info.clone()))
    });
    let Some((room, world, req, lab, hit)) = info else {
        return;
    };
    if lab {
        let result = state(|s| {
            let mut draft = s.room.clone();
            draft.add_workshop_item(&req)?;
            s.room = draft;
            s.summary.maintenance.library.insert(req.id.clone(), hit);
            if let Some(item) = s
                .room
                .mods
                .iter_mut()
                .find(|v| v.id == req.id && v.name.is_empty())
            {
                if let Some(info) = s.summary.maintenance.library.get(&req.id) {
                    item.name = info.title.chars().take(100).collect();
                }
            }
            s.shop_open = false;
            s.mod_filter = 0;
            s.mod_search.clear();
            s.dirty = true;
            Ok::<(), String>(())
        });
        match result {
            Ok(()) => toast("已加入草稿。下载和开服请使用 Ubuntu 面板。", false),
            Err(e) => toast(e, true),
        }
        return;
    }
    task(async move {
        let _: Maintenance = send(&format!("workshop/add/{room}"), &req).await?;
        reload(room, "mods").await?;
        state(|s| {
            s.world = world;
            s.shop_open = true;
            s.mod_filter = 0;
            s.mod_search.clear()
        });
        Ok(String::new())
    });
}
fn maintain(op: &str) {
    let (room, hash) = state(|s| {
        (
            s.room.id,
            s.summary
                .maintenance
                .release
                .as_ref()
                .map(|v| v.sha256.clone())
                .unwrap_or_default(),
        )
    });
    let mut action = Action::named(op);
    if op == "install" {
        action.text = state(|s| s.download_profile.clone());
    }
    if op == "upgrade" {
        action.text = hash;
    }
    let switching = matches!(op, "panel-update" | "panel-rollback");
    if switching {
        action.text = state(|s| {
            let panel = &s.summary.maintenance.panel;
            if op == "panel-rollback" {
                panel.previous.clone()
            } else {
                panel
                    .release
                    .as_ref()
                    .map(|r| r.sha256.clone())
                    .unwrap_or_default()
            }
        });
    }
    task(async move {
        let current: Maintenance = send(&format!("maintenance/{room}"), &action).await?;
        if switching {
            remember("camp-return", "updates");
            state(|s| {
                s.panel_switch = true;
                s.route = "updates".into();
                s.summary.maintenance.busy = current.busy;
                s.summary.maintenance.stage = current.stage;
                s.summary.maintenance.op = current.op;
                s.summary.maintenance.panel = current.panel;
                s.summary.maintenance.cancellable = current.cancellable;
            });
            return Ok(String::new());
        }
        reload(
            room,
            if action.op == "details" {
                "mods"
            } else {
                "updates"
            },
        )
        .await?;
        Ok(String::new())
    });
}
fn handle_submit() {
    let (mode, key, id, t, role, name, group) = state(|s| {
        (
            s.modal.clone(),
            s.selection.clone(),
            s.room.id,
            s.text.clone(),
            s.role.clone(),
            s.title.clone(),
            s.group.clone(),
        )
    });
    match mode.as_str() {
        "mod" | "member" | "lua-mod" | "lua-world" => match apply_editor() {
            Ok(()) => {
                if mode == "mod" {
                    state(|s| {
                        s.mod_search.clear();
                        s.mod_filter = 0;
                    });
                }
                toast("已更新草稿，保存后写入房间", false)
            }
            Err(e) => toast(e, true),
        },
        "announce" | "backup" => {
            if mode == "announce" && t.trim().is_empty() {
                toast("请填写公告内容", true);
                return;
            }
            execute(
                id,
                Action {
                    op: mode,
                    text: t.trim().into(),
                    ..Default::default()
                },
            )
        }
        "key" => task(async move {
            let res: Value = send(
                "keys",
                &MemberKey {
                    name: name.trim().into(),
                    rooms: group,
                    role,
                    ..Default::default()
                },
            )
            .await?;
            state(|s| {
                s.modal = "issued".into();
                s.text = res["secret"].as_str().unwrap_or_default().to_string()
            });
            load_keys().await?;
            Ok(String::new())
        }),
        "confirm" => {
            let action = state(|s| {
                let action = s.action.clone();
                s.clear_dialog();
                action
            });
            match action.as_str() {
                "install" | "upgrade" | "rollback" | "cancel" | "panel-update"
                | "panel-rollback" => maintain(&action),
                "repair-bundled" => click("repair-confirmed", ""),
                "remove-mod" | "remove-member" | "preset-reset" => {
                    state(|s| {
                        if action == "remove-mod" {
                            s.room.mods.retain(|m| m.id != key)
                        } else if action == "remove-member" {
                            s.room.members.retain(|m| m.id != key)
                        } else {
                            let w = &mut s.room.world[s.world];
                            w.level = None;
                            w.options.clear();
                        }
                        s.dirty = true;
                    });
                    draw()
                }
                "revoke" => task(async move {
                    let _: Value = send(&format!("revoke/{key}"), &()).await?;
                    load_keys().await?;
                    Ok("授权已撤销".into())
                }),
                "exit" => task(async move {
                    let _: Value = send("exit", &()).await?;
                    login_reset();
                    Ok("管理台正在安全退出，可重新运行 dst-console 打开".into())
                }),
                "drop" => {
                    let (next, value) = key.split_once(':').unwrap_or((&key, ""));
                    state(|s| {
                        let id = s.room.id;
                        s.choose(id)
                    });
                    click(next, value)
                }
                "kick" => {
                    let (world, user) = key.split_once(':').unwrap_or(("Master", ""));
                    execute(
                        id,
                        Action {
                            op: action,
                            world: world.into(),
                            text: user.into(),
                        },
                    )
                }
                "restore" => execute(
                    id,
                    Action {
                        op: action,
                        text: key,
                        ..Default::default()
                    },
                ),
                "stop-shard" => execute(
                    id,
                    Action {
                        op: action,
                        world: "Caves".into(),
                        text: String::new(),
                    },
                ),
                _ => execute(key.parse().unwrap_or(id), Action::named(&action)),
            }
        }
        _ => {}
    }
}
pub fn click(act: &str, id: &str) {
    if act == "appearance" || act == "fold" {
        if let Some(root) = doc().document_element() {
            let (prop, key, value) = if act == "appearance" {
                (
                    "data-theme",
                    "campfire-appearance",
                    if id == "dark" { "dark" } else { "light" },
                )
            } else {
                let collapsed = root.get_attribute("data-rail").as_deref() == Some("compact");
                (
                    "data-rail",
                    "campfire-sidebar",
                    if collapsed { "full" } else { "compact" },
                )
            };
            let _ = root.set_attribute(prop, value);
            if let Ok(Some(storage)) = win().local_storage() {
                let _ = storage.set_item(key, value);
            }
        }
        return;
    }
    if state(|s| s.busy) && act != "dismiss" {
        return;
    }
    if state(|s| s.panel_switch)
        && !matches!(act, "dismiss" | "close" | "submit" | "logout")
        && !(act == "maintain" && id == "cancel")
    {
        return;
    }
    let (current, dirty) = state(|s| (s.room.id, s.dirty));
    let outside = matches!(
        act,
        "select" | "new" | "logout" | "refresh" | "import" | "undo" | "start" | "export"
    ) || act == "go"
        && !matches!(id, "engine" | "settings" | "world" | "mods" | "players")
        || act == "world" && state(|s| s.route != "world")
        || act == "go" && id == "players" && state(|s| s.creating);
    if dirty && outside {
        confirm("drop", &format!("{act}:{id}"));
        return;
    }
    match act {
        "jump" if state(|s| s.auth && s.modal.is_empty()) => {
            state(|s| {
                s.drawer = false;
                s.clear_dialog();
                s.modal = "jump".into();
            });
            draw();
        }
        "login" => login(state(|s| s.text.clone())),
        "logout" => {
            login_reset();
            draw()
        }
        "dismiss" => {
            state(|s| s.toast.clear());
            if let Some(el) = doc().get_element_by_id("toast") {
                el.remove();
            }
        }
        "close" => {
            let jump = state(|s| s.modal == "jump");
            state(|s| {
                s.clear_dialog();
                s.drawer = false;
            });
            draw();
            if jump {
                focus_element(".jump-toggle");
            }
        }
        "drawer" => {
            state(|s| s.drawer = !s.drawer);
            draw()
        }
        "refresh" => refresh(),
        "network" => {
            state(|s| s.network_open = !s.network_open);
            draw()
        }
        "inspect-network" => inspect_network(),
        "network-settings" => {
            state(|s| {
                s.route = "settings".into();
                s.tab = 1;
                s.drawer = false;
            });
            win().scroll_to_with_x_and_y(0., 0.);
            draw()
        }
        "public-draft" => {
            state(|s| {
                if !s.locked() && !s.summary.lab {
                    s.room.offline = false;
                    s.room.lan = false;
                    s.dirty = true;
                }
            });
            draw();
        }
        "set-tuning" => {
            state(|s| {
                if s.locked() || s.summary.lab || s.room.engine != GameEngine::StarveJit {
                    return;
                }
                let mode = s.room.tuning;
                match id {
                    "balanced" => s.room.tuning = Tuning::from_switches(!mode.cpu(), mode.memory()),
                    "compact" => s.room.tuning = Tuning::from_switches(mode.cpu(), !mode.memory()),
                    "dual" | "standard" => {
                        s.room.tuning = if id == "dual" {
                            Tuning::Combined
                        } else {
                            Tuning::Standard
                        };
                        s.room.auto_threads = id == "dual" && s.room.caves;
                        s.room.split_threads = false;
                    }
                    "auto" | "fixed" | "system" if s.room.caves => {
                        s.room.auto_threads = id == "auto";
                        s.room.split_threads = id == "fixed";
                    }
                    _ => return,
                };
                s.dirty = s.creating || !s.summary.rooms.iter().any(|old| old == &s.room);
            });
            draw()
        }
        "set-engine" => {
            state(|s| {
                if s.locked()
                    || !matches!(
                        id,
                        "stock"
                            | "starvejit"
                            | "campfire"
                            | "campfire-preview"
                            | "campfire-memory"
                            | "campfire-simulation"
                            | "campfire-query"
                            | "campfire-scene"
                            | "campfire-motion"
                            | "campfire-hunt"
                            | "campfire-flow"
                            | "campfire-delta"
                            | "campfire-cycle"
                            | "campfire-pulse"
                            | "campfire-range"
                            | "campfire-timer"
                            | "campfire-nursery"
                            | "campfire-bridge"
                            | "campfire-release320"
                            | "campfire-preview321"
                    )
                    || (s.summary.lab && id.starts_with("campfire"))
                {
                    return;
                }
                let next = if id == "stock" {
                    GameEngine::Stock
                } else {
                    GameEngine::StarveJit
                };
                let enhanced = id.starts_with("campfire");
                let preview321 = id == "campfire-preview321";
                // A rollback to 3.2.0 can use its bundled release slot.
                let release320 = preview321 || id == "campfire-release320";
                let bridge = id == "campfire-bridge";
                let nursery = bridge || id == "campfire-nursery";
                let timer = nursery || id == "campfire-timer";
                let range = timer || id == "campfire-range";
                let pulse = range || id == "campfire-pulse";
                let cycle = pulse || id == "campfire-cycle";
                let delta = cycle || id == "campfire-delta";
                // A panel rollback to v3.1.5 can read the legacy selection.
                let flow = release320 || delta || id == "campfire-flow";
                let hunt = flow || id == "campfire-hunt";
                let motion = hunt || id == "campfire-motion";
                let scene = motion || id == "campfire-scene";
                let query = scene || id == "campfire-query";
                let simulation = query || id == "campfire-simulation";
                let memory = simulation || id == "campfire-memory";
                let preview = memory || id == "campfire-preview";
                if s.room.engine != next
                    || s.room.campfire_vm != enhanced
                    || s.room.campfire_preview != preview
                    || s.room.campfire_memory != memory
                    || s.room.campfire_simulation != simulation
                    || s.room.campfire_query != query
                    || s.room.campfire_scene != scene
                    || s.room.campfire_motion != motion
                    || s.room.campfire_hunt != hunt
                    || s.room.campfire_flow != flow
                    || s.room.campfire_delta != delta
                    || s.room.campfire_cycle != cycle
                    || s.room.campfire_pulse != pulse
                    || s.room.campfire_range != range
                    || s.room.campfire_timer != timer
                    || s.room.campfire_nursery != nursery
                    || s.room.campfire_bridge != bridge
                    || s.room.campfire_release320 != release320
                    || s.room.campfire_preview321 != preview321
                {
                    s.room.campfire_preview = preview;
                    s.room.campfire_memory = memory;
                    s.room.campfire_simulation = simulation;
                    s.room.campfire_query = query;
                    s.room.campfire_scene = scene;
                    s.room.campfire_motion = motion;
                    s.room.campfire_hunt = hunt;
                    s.room.campfire_flow = flow;
                    s.room.campfire_delta = delta;
                    s.room.campfire_cycle = cycle;
                    s.room.campfire_pulse = pulse;
                    s.room.campfire_range = range;
                    s.room.campfire_timer = timer;
                    s.room.campfire_nursery = nursery;
                    s.room.campfire_bridge = bridge;
                    s.room.campfire_release320 = release320;
                    s.room.campfire_preview321 = preview321;
                    s.room.engine = next;
                    s.room.campfire_vm = enhanced;
                    s.dirty = s.creating || !s.summary.rooms.iter().any(|old| old == &s.room);
                }
            });
            draw();
        }
        "shop-open" => {
            state(|s| {
                s.mod_marks = None;
                s.shop_open = id == "browse"
            });
            draw()
        }
        "shop-search" => browse(id.parse().unwrap_or(1)),
        "shop-add" => shop_add(id),
        "shop-config" => {
            state(|s| s.shop_open = false);
            modal("mod", id);
            load_options()
        }
        "mod-page" | "option-page" => {
            let page = id.parse::<usize>().unwrap_or_default();
            let options = act == "option-page";
            state(|s| {
                if options {
                    s.option_page = page
                } else {
                    if let Some(m) = s.mod_marks.as_mut() {
                        m.clear();
                    }
                    s.mod_page = page
                }
            });
            views::replace_results(options);
            let id = if options {
                "option-results"
            } else {
                "mod-results"
            };
            if let Some(node) = doc().get_element_by_id(id) {
                node.scroll_into_view();
            }
        }
        "only-set" => {
            state(|s| {
                s.configured_only = !s.configured_only;
                s.option_page = 0;
            });
            draw();
            focus_element(".only-set");
        }
        "mod-mark" | "mod-batch" => {
            if state(|s| views::workshop::batch(s, act, id)) {
                if act == "mod-mark" || id == "page" {
                    views::replace_results(false);
                    if act == "mod-mark" && workshop_id(id) {
                        focus_element(&format!(r#"[data-act="mod-mark"][data-id="{id}"]"#));
                    } else {
                        focus_element("[data-act=mod-batch][data-id=page]");
                    }
                } else {
                    draw();
                }
            }
        }
        "pick-bool" => {
            let Some((n, v)) = id.split_once(':') else {
                return;
            };
            let Ok(idx) = n.parse::<usize>() else { return };
            if state(|s| {
                s.modal == "mod"
                    && !s.locked()
                    && !s.mod_advanced
                    && s.options.get(idx).is_some_and(views::dialogs::binary)
                    && matches!(v, "0" | "1" | "default")
            }) {
                assign(
                    format!("option-{idx}"),
                    if v == "default" {
                        String::new()
                    } else {
                        v.to_string()
                    },
                    false,
                );
                views::replace_results(true);
                focus_element(&format!(r#"[data-act="pick-bool"][data-id="{idx}:{v}"]"#));
            }
        }
        "world-next" | "world-prev" | "world-reset" => views::worlds::change(act, id, ""),
        "world-group" | "world-custom" | "world-clear" => {
            state(|s| {
                if act == "world-custom" {
                    s.world_custom = !s.world_custom;
                } else {
                    s.world_search.clear();
                    s.world_custom = false;
                    if act == "world-group" {
                        s.world_group = id.parse::<usize>().unwrap_or(0).min(7);
                    }
                }
            });
            draw();
            if act == "world-clear" {
                focus_element("[data-input=world_search]");
            } else if act == "world-group" {
                if win().scroll_y().unwrap_or_default() > 320.0 {
                    if let Some(results) = doc().get_element_by_id("world-results") {
                        results.scroll_into_view();
                    }
                }
                focus_element(&format!(
                    r#"[data-act=world-group][data-id="{}"]"#,
                    state(|s| s.world_group)
                ))
            }
        }
        "mod-filter" => {
            state(|s| {
                if let Some(m) = s.mod_marks.as_mut() {
                    m.clear();
                }
                s.mod_filter = id.parse::<usize>().unwrap_or(0).min(4);
                s.mod_page = 0;
            });
            draw();
        }
        "mod-view" => {
            state(|s| s.mod_compact = id == "list");
            if let Ok(Some(storage)) = win().local_storage() {
                let _ = storage.set_item(
                    "campfire-mod-view",
                    if id == "list" { "list" } else { "grid" },
                );
            }
            draw();
        }
        "quality" => {
            let chosen = usize::from(id == "1");
            state(|s| s.quality_tab = chosen);
            if let Ok(Some(t)) = doc().query_selector(".perf-results") {
                let _ = t.set_attribute("data-tab", &chosen.to_string());
                for idx in 0..2 {
                    if let Ok(Some(b)) =
                        doc().query_selector(&format!(r#".quality-nav [data-id="{idx}"]"#))
                    {
                        b.set_class_name(if idx == chosen { "chosen" } else { "" });
                        let _ = b.set_attribute(
                            "aria-pressed",
                            if idx == chosen { "true" } else { "false" },
                        );
                    }
                }
            }
        }
        "log-filter" => {
            state(|s| s.log_filter = id.parse::<usize>().unwrap_or(0).min(2));
            draw();
        }
        "steam-profile"
            if matches!(id, "auto" | "http1" | "stock")
                && state(|s| s.owner() && !s.summary.maintenance.busy) =>
        {
            state(|s| s.download_profile = id.into());
            draw();
        }
        "maintain" if state(|s| s.owner() && !s.dirty) => {
            if matches!(
                id,
                "upgrade" | "rollback" | "cancel" | "panel-update" | "panel-rollback"
            ) || (id == "install" && state(|s| s.summary.ready))
            {
                confirm(id, "")
            } else {
                maintain(id)
            }
        }
        "repair-campfire"
            if state(|s| {
                s.owner() && !s.dirty && !s.summary.lab && s.summary.active.is_empty()
            }) =>
        {
            let Some(build) = state(|s| s.room.campfire_build()) else {
                return;
            };
            task(async move {
                let route = match build {
                    CampfireBuild::Preview => "engine/repair-campfire-preview",
                    CampfireBuild::Memory => "engine/repair-campfire-memory",
                    CampfireBuild::Simulation => "engine/repair-campfire-simulation",
                    CampfireBuild::Query => "engine/repair-campfire-query",
                    CampfireBuild::Scene => "engine/repair-campfire-scene",
                    CampfireBuild::Motion => "engine/repair-campfire-motion",
                    CampfireBuild::Hunt => "engine/repair-campfire-hunt",
                    CampfireBuild::Flow => "engine/repair-campfire-flow",
                    CampfireBuild::Delta => "engine/repair-campfire-delta",
                    CampfireBuild::Cycle => "engine/repair-campfire-cycle",
                    CampfireBuild::Pulse => "engine/repair-campfire-pulse",
                    CampfireBuild::Range => "engine/repair-campfire-range",
                    CampfireBuild::Timer => "engine/repair-campfire-timer",
                    CampfireBuild::Nursery => "engine/repair-campfire-nursery",
                    CampfireBuild::Bridge => "engine/repair-campfire-bridge",
                    CampfireBuild::Release320 => "engine/repair-campfire-release320",
                    CampfireBuild::Preview321 => "engine/repair-campfire-preview321",
                    CampfireBuild::Base => "engine/repair-campfire",
                };
                let package: Package = send(route, &Action::named("repair")).await?;
                state(|s| match build {
                    CampfireBuild::Preview => s.summary.campfire_preview = package,
                    CampfireBuild::Memory => s.summary.campfire_memory = package,
                    CampfireBuild::Simulation => s.summary.campfire_simulation = package,
                    CampfireBuild::Query => s.summary.campfire_query = package,
                    CampfireBuild::Scene => s.summary.campfire_scene = package,
                    CampfireBuild::Motion => s.summary.campfire_motion = package,
                    CampfireBuild::Hunt => s.summary.campfire_hunt = package,
                    CampfireBuild::Flow => s.summary.campfire_flow = package,
                    CampfireBuild::Delta => s.summary.campfire_delta = package,
                    CampfireBuild::Cycle => s.summary.campfire_cycle = package,
                    CampfireBuild::Pulse => s.summary.campfire_pulse = package,
                    CampfireBuild::Range => s.summary.campfire_range = package,
                    CampfireBuild::Timer => s.summary.campfire_timer = package,
                    CampfireBuild::Nursery => s.summary.campfire_nursery = package,
                    CampfireBuild::Bridge => s.summary.campfire_bridge = package,
                    CampfireBuild::Release320 => s.summary.campfire_release320 = package,
                    CampfireBuild::Preview321 => s.summary.campfire_preview321 = package,
                    CampfireBuild::Base => s.summary.campfire = package,
                });
                Ok("已校验并恢复营火版运行库，上游版保持不变".into())
            })
        }
        "repair" if state(|s| s.owner() && !s.dirty) => {
            if state(|s| s.summary.package.version != SJ_VERSION) {
                confirm("repair-bundled", "")
            } else {
                click("repair-confirmed", "")
            }
        }
        "repair-confirmed" if state(|s| s.owner() && !s.dirty && s.summary.active.is_empty()) => {
            task(async move {
                let package: Package = send("engine/repair", &Action::named("repair")).await?;
                state(|s| {
                    s.summary.package = package;
                    s.summary.maintenance.release = None;
                });
                Ok("已从内置包重新安装并校验 StarveJIT".into())
            })
        }
        "go" | "world" => {
            state(|s| {
                let world_group = if s.modal == "jump" && id == "world" {
                    match s.text.trim() {
                        "地图" | "世界生成" => 1,
                        "环境" | "天气" | "季节" => 2,
                        "资源" => 3,
                        "生物" => 4,
                        "威胁" => 5,
                        "规则" => 6,
                        "端口" => 7,
                        _ => 0,
                    }
                } else {
                    0
                };
                s.drawer = false;
                s.clear_dialog();
                s.mod_marks = None;
                s.route = if act == "world" { "world" } else { id }.into();
                if s.route == "world" {
                    s.world_search.clear();
                    s.world_group = world_group;
                    s.world_custom = false;
                }
                s.last_poll = 0.;
                s.tab = 0;
                s.world = if act == "world" {
                    id.parse::<usize>().unwrap_or_default().min(1)
                } else {
                    0
                };
            });
            win().scroll_to_with_x_and_y(0., 0.);
            if id == "logs" {
                let (room, serial) = state(|s| (s.room.id, s.serial));
                task(async move {
                    update(room, serial).await?;
                    Ok(String::new())
                })
            } else if id == "access" {
                task(async {
                    load_keys().await?;
                    Ok(String::new())
                })
            } else {
                draw()
            }
        }
        "select" => {
            let number = id.parse().unwrap_or_default();
            task(async move {
                reload(number, "overview").await?;
                win().scroll_to_with_x_and_y(0., 0.);
                Ok(String::new())
            })
        }
        "new" => {
            state(|s| {
                let mut r = Room::new(s.summary.suggested_id);
                r.id = 0;
                s.room = r;
                s.status = Status::stopped(0);
                s.dirty = true;
                s.creating = true;
                s.route = "settings".into();
                s.tab = 0;
                s.world = 0;
                s.serial += 1;
            });
            win().scroll_to_with_x_and_y(0., 0.);
            draw()
        }
        "undo" => {
            state(|s| {
                let id = s.room.id;
                s.choose(id);
                if id == 0 {
                    s.route = "rooms".into()
                }
            });
            draw()
        }
        "tab" | "shard" | "log-shard" => {
            let n = id.parse::<usize>().unwrap_or_default();
            state(|s| match act {
                "tab" => s.tab = n,
                "shard" => {
                    s.mod_marks = None;
                    s.mod_page = 0;
                    s.world = n.min(1)
                }
                _ => s.log_shard = n.min(1),
            });
            draw()
        }
        "toggle-archive" => {
            state(|s| s.show_archived = !s.show_archived);
            draw()
        }
        "store" => save(),
        "store-start" if state(|s| s.owner() && s.dirty && !s.active()) => save_room(true),
        "import" => {
            if let Some(n) = doc().get_element_by_id("file") {
                if let Some(i) = n.dyn_ref::<HtmlInputElement>() {
                    i.click()
                }
            }
        }
        "download" => download(id == "private"),
        "start" | "clone" | "save" | "players" | "unarchive" => {
            execute(id.parse().unwrap_or(current), Action::named(act))
        }
        "start-shard" => execute(
            current,
            Action {
                op: act.into(),
                world: "Caves".into(),
                text: String::new(),
            },
        ),
        "stop" | "restart" | "stop-shard" | "remove-mod" | "remove-member" | "restore"
        | "archive" | "kick" | "revoke" | "exit" | "preset-reset" => confirm(act, id),
        "copy" => {
            let text = state(|s| {
                if s.modal == "preview" {
                    public_files(&s.room, false)
                        .get(&s.preview)
                        .cloned()
                        .unwrap_or_default()
                } else {
                    s.text.clone()
                }
            });
            let c = win().navigator().clipboard().write_text(&text);
            spawn_local(async move {
                if JsFuture::from(c).await.is_ok() {
                    toast("已复制到剪贴板", false)
                } else {
                    toast("浏览器禁止复制，请手动选择文本", true)
                }
            })
        }
        "submit" => handle_submit(),
        "mod" => {
            state(|s| s.toast.clear());
            modal("mod", id);
            if !id.is_empty() {
                load_options()
            }
        }
        "list-reset" => {
            state(|s| {
                if let Some(item) = id.parse::<usize>().ok().and_then(|n| s.options.get(n)) {
                    if let Ok(mut data) = serde_json::from_str::<ModConfig>(&s.mod_body) {
                        data.remove(&item.key);
                        s.mod_body = serde_json::to_string_pretty(&data).unwrap_or_default();
                    }
                }
            });
            draw()
        }
        _ if act.starts_with("param-") => match state(|s| parameter_action(s, act, id)) {
            Ok(()) => draw(),
            Err(e) => toast(e, true),
        },
        "advanced-mod" => {
            if state(|s| {
                s.mod_advanced
                    && serde_json::from_str::<std::collections::BTreeMap<String, Value>>(
                        &s.mod_body,
                    )
                    .is_err()
            }) {
                toast("请先修正 JSON 格式", true);
                return;
            }
            state(|s| s.mod_advanced = !s.mod_advanced);
            draw()
        }
        "builtin" => {
            modal("mod", "");
            state(|s| {
                s.mod_id = id.into();
                s.mod_name = BUNDLED
                    .iter()
                    .find(|v| v.0 == id)
                    .map(|v| v.1.to_owned())
                    .unwrap_or_default()
            });
            draw();
            load_options()
        }
        "clear" => {
            state(|s| {
                match id {
                    "password" => s.room.password.clear(),
                    "token" => s.room.token.clear(),
                    _ => s.room.shard_key.clear(),
                };
                s.dirty = true
            });
            draw()
        }
        "export" | "member" | "key" | "preview" | "lua-world" | "lua-mod" | "backup"
        | "announce" | "info" => modal(act, id),
        _ => {}
    }
}
