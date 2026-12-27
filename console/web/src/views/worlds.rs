//! The visual editor changes only the selected shard's string overrides.
//! Values retained by the advanced Lua editor are never flattened to strings.
use super::settings::{num, preset_name, setting, CAVES, SURFACE};
use super::*;
mod catalog;
use catalog::{Choices, Entry, Group, GROUPS};

const TABS: [(&str, &str); 8] = [
    ("grid", "常用"),
    ("world", "地图"),
    ("sun", "环境"),
    ("tree", "资源"),
    ("paw", "生物"),
    ("claw", "威胁"),
    ("shield", "规则"),
    ("network", "端口"),
];
const QUICK: [[&str; 12]; 2] = [
    [
        "world_size",
        "start_location",
        "season_start",
        "beefalo",
        "autumn",
        "winter",
        "spring",
        "summer",
        "day",
        "weather",
        "wildfires",
        "hounds",
    ],
    [
        "world_size",
        "cavelight",
        "flower_cave",
        "mushtree",
        "bunnymen",
        "rocky",
        "bats",
        "worms",
        "earthquakes",
        "wormattacks",
        "acidrain_enabled",
        "lightfliers",
    ],
];
fn groups(i: usize) -> impl Iterator<Item = &'static Group> {
    GROUPS
        .iter()
        .filter(move |group| group.scope & (1 << i) != 0)
}
fn lookup(i: usize, key: &str) -> Option<&'static Entry> {
    groups(i).flat_map(|g| g.items).find(|item| item.0 == key)
}
fn advanced(w: &World) -> Option<&serde_json::Map<String, Value>> {
    w.level.as_ref()?.get("overrides")?.as_object()
}
fn lua_only(w: &World, key: &str) -> bool {
    advanced(w).is_some_and(|opts| opts.contains_key(key)) && !w.options.contains_key(key)
}
fn explicit(w: &World) -> usize {
    w.options.len()
        + advanced(w).map_or(0, |map| {
            map.keys()
                .filter(|key| !w.options.contains_key(*key))
                .count()
        })
}
fn frozen(s: &Page) -> bool {
    s.locked()
        || s.busy
        || s.summary.maintenance.busy && s.summary.maintenance.op == "add"
        || s.world == 1 && !s.room.caves
}
// This is a preview of the unmodified game preset, never a write-back.
// Imported level tables and third-party presets have no assumed defaults.
fn inherited(w: &World, key: &str) -> Option<&'static str> {
    if w.level.is_some() {
        return None;
    }
    Some(match (w.preset.as_str(), key) {
        ("RELAXED", "ghostsanitydrain" | "healthpenalty" | "resettime")
        | ("ENDLESS", "ghostsanitydrain" | "resettime")
        | ("WILDERNESS", "ghostenabled" | "ghostsanitydrain" | "resettime") => "none",
        ("RELAXED" | "ENDLESS", "portalresurection")
        | ("ENDLESS" | "WILDERNESS", "basicresource_regrowth")
        | ("RELAXED", "lessdamagetaken") => "always",
        ("RELAXED", "hunger" | "temperaturedamage" | "darkness") => "nonlethal",
        ("RELAXED", "hounds" | "shadowcreatures" | "brightmarecreatures") => "rare",
        ("RELAXED", "wildfires") => "never",
        ("WILDERNESS", "spawnmode") => "scatter",
        ("LIGHTS_OUT", "day") => "onlynight",
        ("LIGHTS_OUT", "start_location") => "darkness",
        (preset, _)
            if !matches!(
                preset,
                "SURVIVAL_TOGETHER"
                    | "RELAXED"
                    | "ENDLESS"
                    | "WILDERNESS"
                    | "LIGHTS_OUT"
                    | "DST_CAVE"
            ) =>
        {
            return None
        }
        (_, "acidrain_enabled" | "ghostenabled" | "ghostsanitydrain" | "healthpenalty") => "always",
        (_, "portalresurection" | "basicresource_regrowth" | "lessdamagetaken") => "none",
        (_, "spawnmode") => "fixed",
        _ => "default",
    })
}
fn adjacent(choices: Choices, anchor: Option<&str>, forward: bool) -> Option<&'static str> {
    let current = anchor?;
    let index = choices.iter().position(|v| v.0 == current)?;
    let next = if forward {
        index + 1
    } else {
        index.checked_sub(1)?
    };
    choices.get(next).map(|v| v.0)
}
pub(crate) fn apply(s: &mut Page, action: &str, key: &str, value: &str) -> bool {
    if s.route != "world" || !s.modal.is_empty() || frozen(s) {
        return false;
    }
    let i = s.world;
    let Some(&(_, _, _, choices)) = lookup(i, key) else {
        return false;
    };
    let w = &mut s.room.world[i];
    if lua_only(w, key) {
        return false;
    }
    let old = w.options.get(key).map(String::as_str);
    let next = match action {
        "world-prev" | "world-next" => {
            let Some(v) = adjacent(
                choices,
                old.or_else(|| inherited(w, key)),
                action == "world-next",
            ) else {
                return false;
            };
            v
        }
        "world-reset" => "",
        "world-pick" if value.is_empty() || choices.iter().any(|x| x.0 == value) => value,
        _ => return false,
    };
    if old.unwrap_or("") == next {
        return false;
    }
    if next.is_empty() {
        w.options.remove(key);
    } else {
        w.options.insert(key.to_owned(), next.to_owned());
    }
    s.dirty = s.creating || !s.summary.rooms.iter().any(|x| x == &s.room);
    true
}
fn picker(s: &Page) -> Markup {
    let r = &s.room;
    html! {
        div.tabs.world-picker.wg-switch role="group" aria-label="选择要设置的世界"{
            @for (index,english) in WORLDS.iter().enumerate() {
                @let w=&r.world[index];
                button type="button" data-act="shard" data-id=(index) aria-pressed=(index==s.world) class=(if index==s.world{"picked"}else{""}){
                    img class="panorama" alt="" src=(if index==0{"/master.webp"}else{"/caves.webp"});
                    span.picker-text{
                        strong{(icon(if index==0{"tree"}else{"cave"}))(world(index)) small{(english)}}
                        span{
                            @if index==1&&!r.caves{"未启用"}
                            @else{(if w.level.is_some(){"导入的世界"}else{preset_name(&w.preset)})" · UDP "(w.port)}
                        }
                    }
                    @if index==s.world{span.picker-current{(icon("check"))}}
                }
            }
        }
    }
}
pub(crate) fn editor(s: &Page) -> Markup {
    let r = &s.room;
    let i = s.world;
    let w = &r.world[i];
    let presets = if i == 0 { &SURFACE[..] } else { &CAVES[..] };
    html! {
        (picker(s))
        @if i==1 && !r.caves {
            article.panel.padded.wg-off{(illustration("skylight"))(setting("启用洞穴","开启后可以设置洞穴端口、资源与生物。","caves",false))}
        } @else {
            section.wg-tools aria-label="世界选项工具"{
                div.wg-bar{
                    @if w.level.is_some(){
                        span.wg-import{(icon("code"))"已导入完整世界"}
                    }@else{
                        label.wg-preset{(icon("map")) span{"地图预设"}
                            select data-input="preset" aria-label="地图预设"{
                                @if !presets.iter().any(|x|x.0==w.preset){option value=(&w.preset) selected{(&w.preset)}}
                                @for (key,name) in presets{
                                    option value=(key) selected[*key==w.preset]{(name)}
                                }
                            }
                        }
                    }
                    label.mod-search.wg-find{(icon("search"))
                        input type="search" data-input="world_search" value=(&s.world_search) placeholder="搜索全部选项或配置键" aria-label="搜索当前世界的所有选项" maxlength="80" autocomplete="off";
                    }
                    button.wg-custom type="button" data-act="world-custom" aria-pressed=(s.world_custom) title="跨分类查看已写入的选项"{
                        (icon("tune")) "已设置" small id="wg-count"{(explicit(w))}
                    }
                    (button("lua-world","","code","Lua 配置","wg-code small",frozen(s)))
                }
                div.wg-categories role="group" aria-label="选项分类"{
                    @for (n,(glyph,label)) in TABS.iter().enumerate() {
                        button type="button" data-act="world-group" data-id=(n) aria-pressed=(s.world_group==n && s.world_search.trim().is_empty() && !s.world_custom){
                            (icon(glyph)) (label)
                        }
                    }
                }
            }
            @if w.level.is_some(){
                div.wg-note{(icon("info"))span{"保留导入的高级参数。复杂值可在 Lua 配置中编辑。"}
                    (button("preset-reset","","refresh","改用标准预设","small",frozen(s)))}
            }
            div id="world-results"{(results(s))}
        }
    }
}
fn step(label: &str, key: &str, forward: bool, disabled: bool) -> Markup {
    let action = if forward { "world-next" } else { "world-prev" };
    let text = format!("{label} · {}", if forward { "下一档" } else { "上一档" });
    html! {
        button type="button" data-act=(action) data-id=(key) disabled[disabled] title=(&text) aria-label=(&text){(icon("right"))}
    }
}
fn card(s: &Page, item: &Entry) -> Markup {
    let &(key, label, glyph, choices) = item;
    let w = &s.room.world[s.world];
    let current = w.options.get(key).map(String::as_str);
    let preset = inherited(w, key);
    let anchor = current.or(preset);
    let preset_label = choices.iter().find(|c| Some(c.0) == preset).map(|c| c.1);
    let only_lua = lua_only(w, key);
    let custom = current.is_some() || only_lua;
    let locked = frozen(s);
    let legacy = current.is_some_and(|v| !choices.iter().any(|c| c.0 == v));
    html! {
        div.wg-tile data-key=(key) data-set=(custom) {
            div.wg-art aria-hidden="true"{(illustration(glyph))}
            div.wg-detail{
                div.wg-caption{
                    strong title=(format!("{label} · {key}")){(label)}
                    @if custom && !only_lua && !locked {
                        button type="button" class="wg-reset" data-act="world-reset" data-id=(key) aria-label=(format!("{label} · 恢复按预设")) title="移除此项设置，跟随预设"{(icon("refresh"))}
                    } @else if custom {span.wg-dot{}}
                }
                @if only_lua {
                    (button("lua-world","","code","Lua 自定义","small wg-open",locked))
                }@else{
                    div.wg-step {
                        (step(label,key,false,locked||adjacent(choices,anchor,false).is_none()))
                        label.wg-value{
                            select aria-label=(label) data-input=(format!("opt-{key}")) disabled[locked] title=(if legacy{current.unwrap_or("")}else{key}){
                                option value="" selected[current.is_none()]{
                                    @if let Some(v)=preset_label.filter(|&label|label!="默认"){"预设 · "(v)}
                                    @else{"按预设"}
                                }
                                @if legacy{option value=(current.unwrap_or("")) selected disabled{"保留 · "(current.unwrap_or(""))}}
                                @for &(v,name) in choices {
                                    option value=(v) selected[current==Some(v)]{(name)}
                                }
                            }
                            (icon("down"))
                        }
                        (step(label,key,true,locked||adjacent(choices,anchor,true).is_none()))
                    }
                }
            }
        }
    }
}
fn network(s: &Page) -> Markup {
    let w = &s.room.world[s.world];
    html! {
        article.panel.padded.wg-ports{
            div.wg-port-heading{
                (illustration("compass"))
                div{h2{(world(s.world))"网络端口"} p{"同一台服务器上运行的世界需要使用不同端口。"}}
            }
            div.grid3{
                (num("游戏端口 · UDP","port",w.port,1024,65535))
                (num("Steam 主服务器端口","steam_port",w.steam_port,1024,65535))
                (num("Steam 验证端口","auth_port",w.auth_port,1024,65535))
            }
        }
    }
}
fn section(s: &Page, title: &str, generation: bool, rows: &[&Entry]) -> Markup {
    if rows.is_empty() {
        return html! {};
    }
    html! {
        section.wg-section{
            div.wg-section-head{
                h2{(title) small{(rows.len())}}
                span class=(if generation{"wg-kind gen"}else{"wg-kind"}){(if generation{"仅新地图"}else{"世界设置"})}
            }
            div.wg-grid{@for row in rows{(card(s,row))}}
        }
    }
}
fn results(s: &Page) -> Markup {
    let i = s.world;
    let w = &s.room.world[i];
    let text = s.world_search.trim().to_lowercase();
    let filtering = !text.is_empty() || s.world_custom;
    if !filtering && s.world_group == 7 {
        return network(s);
    }
    let has_save = s.summary.has_session.contains(&s.room.id) || s.room.seeded;
    let mut sections: Vec<(&str, bool, Vec<&Entry>)> = Vec::new();
    let is_set = |k: &str| w.options.contains_key(k) || lua_only(w, k);
    if !filtering && s.world_group == 0 {
        let (generation, rules) = QUICK[i]
            .iter()
            .filter_map(|key| lookup(i, key))
            .partition::<Vec<_>, _>(|e| {
                groups(i).any(|g| g.generation && g.items.iter().any(|v| v.0 == e.0))
            });
        sections.push(("开局与地图", true, generation));
        sections.push((
            if i == 0 {
                "季节与环境"
            } else {
                "洞穴环境"
            },
            false,
            rules,
        ));
    } else {
        for group in groups(i).filter(|g| filtering || g.tab == s.world_group) {
            let all =
                text.is_empty() || group.title.contains(&text) || TABS[group.tab].1.contains(&text);
            let rows = group
                .items
                .iter()
                .filter(|item| {
                    (!s.world_custom || is_set(item.0))
                        && (all || item.0.contains(&text) || item.1.contains(&text))
                })
                .collect::<Vec<_>>();
            if !rows.is_empty() {
                sections.push((group.title, group.generation, rows));
            }
        }
    }
    let mut extra = Vec::new();
    if filtering {
        extra.extend(
            w.options
                .keys()
                .chain(
                    advanced(w)
                        .into_iter()
                        .flat_map(|o| o.keys())
                        .filter(|k| !w.options.contains_key(*k)),
                )
                .filter(|key| lookup(i, key).is_none() && key.to_lowercase().contains(&text)),
        );
    }
    let total: usize = sections.iter().map(|x| x.2.len()).sum::<usize>() + extra.len();
    let ports = !s.world_custom
        && !text.is_empty()
        && [
            "端口",
            "游戏端口",
            "steam",
            "port",
            "auth_port",
            "steam_port",
            "udp",
        ]
        .iter()
        .any(|l| l.contains(&text));
    html! {
        @if filtering {
            div.wg-matches{
                span role="status"{(if s.world_custom{"已设置"}else{"搜索结果"})" · "(total+if ports{3}else{0})" 项"}
                (button("world-clear","","x","清除筛选","small quiet",false))
            }
        }
        @if has_save && sections.iter().any(|g|g.1){
            div.wg-note{(icon("info"))span{"已有存档。地图生成选项仅对新地图生效。"}}
        }
        @if ports{(network(s))}
        @if total==0 && !ports {
            div.panel{(empty("search",if s.world_custom && text.is_empty(){"当前世界的选项均跟随预设"}else{"未找到匹配的世界选项"},"可切换世界或清除筛选。"))}
        }
        @for (title,generated,items) in sections{
            (section(s,title,generated,&items))
        }
        @if !extra.is_empty() {
            section.wg-section{
                div.wg-section-head{h2{"其他 Lua 参数" small{(extra.len())}}(button("lua-world","","code","查看配置","small",frozen(s)))}
                div.wg-grid{
                    @for key in extra {
                        div.wg-extra{
                            (illustration("scroll"))
                            div{strong{(key)} small{(w.options.get(key).map_or("Lua 自定义",String::as_str))}}
                        }
                    }
                }
                p.helper{"这些参数没有对应的可视化选项。保留原值，需要调整时请使用 Lua 配置。"}
            }
        }
    }
}
// Keep the search box mounted while typing, including during IME composition.
pub(crate) fn filter_results() {
    let d = doc();
    if let Some(node) = d.get_element_by_id("world-results") {
        let (html, chosen) = state(|s| {
            (
                results(s).into_string(),
                if !s.world_custom && s.world_search.trim().is_empty() {
                    Some(s.world_group)
                } else {
                    None
                },
            )
        });
        node.set_inner_html(&html);
        if let Ok(buttons) = d.query_selector_all("[data-act=world-group]") {
            for n in 0..buttons.length() {
                if let Some(button) = buttons
                    .item(n)
                    .and_then(|node| node.dyn_into::<Element>().ok())
                {
                    let _ = button.set_attribute(
                        "aria-pressed",
                        if chosen == Some(n as usize) {
                            "true"
                        } else {
                            "false"
                        },
                    );
                }
            }
        }
        freeze_fields(&d);
    }
}
pub(crate) fn change(action: &str, key: &str, value: &str) {
    let changed = state(|s| apply(s, action, key, value));
    if !changed {
        return;
    }
    let needs_filter =
        state(|s| s.world_custom && !s.room.world[s.world].options.contains_key(key));
    let d = doc();
    let selector = format!(r#".wg-tile[data-key="{key}"]"#);
    if needs_filter {
        filter_results();
    } else if let Ok(Some(node)) = d.query_selector(&selector) {
        node.set_outer_html(&state(|s| {
            card(s, lookup(s.world, key).unwrap()).into_string()
        }));
        let target = if matches!(action, "world-prev" | "world-next") {
            format!(r#"{selector} button[data-act="{action}"]:not(:disabled)"#)
        } else {
            format!("{selector} select")
        };
        if d.query_selector(&target).ok().flatten().is_some() {
            focus_element(&target)
        } else {
            focus_element(&format!("{selector} select"))
        }
    }
    if let Some(badge) = d.get_element_by_id("wg-count") {
        badge.set_text_content(Some(&state(|s| {
            explicit(&s.room.world[s.world]).to_string()
        })));
    }
    edit::update_savebar();
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn world_controls_only_change_explicit_overrides_on_the_selected_shard() {
        let mut s = Page {
            room: Room::new(1),
            route: "world".into(),
            ..Default::default()
        };
        s.summary.role = "owner".into();
        s.room.caves = true;
        s.room.world[0].preset = "LIGHTS_OUT".into();
        s.summary.rooms.push(s.room.clone());
        assert!(apply(&mut s, "world-prev", "day", ""));
        assert_eq!(s.room.world[0].options["day"], "onlydusk");
        assert!(apply(&mut s, "world-reset", "day", ""));
        assert!(!s.dirty);
        assert!(apply(
            &mut s,
            "world-pick",
            "season_start",
            "autumn|winter|spring|summer"
        ));
        assert!(!apply(&mut s, "world-next", "wormattacks", ""));
        s.world = 1;
        assert!(apply(&mut s, "world-pick", "wormattacks", "never"));
        assert!(apply(&mut s, "world-pick", "worms", "mostly"));
        assert!(validate_room(&s.room).is_ok());
        let out = public_files(&s.room, false);
        let master = &out["Master/worldgenoverride.lua"];
        let caves = &out["Caves/worldgenoverride.lua"];
        assert!(master.contains("autumn|winter|spring|summer") && !master.contains("wormattacks"));
        assert!(
            caves.contains("wormattacks")
                && caves.contains("mostly")
                && !caves.contains("season_start")
        );
        s.room.world[1].level = Some(std::collections::BTreeMap::from([(
            "overrides".into(),
            serde_json::json!({"flint":false,"a_mod":{"rare":2}}),
        )]));
        assert!(!apply(&mut s, "world-next", "flint", ""));
        assert!(apply(&mut s, "world-pick", "reeds", "often"));
        let out = public_files(&s.room, false);
        let caves = &out["Caves/leveldataoverride.lua"];
        assert!(caves.contains("a_mod") && caves.contains("false") && caves.contains("often"));
        s.summary.role = "viewer".into();
        assert!(!apply(&mut s, "world-reset", "worms", ""));
    }
    #[test]
    fn visual_catalog_has_unique_keys_and_bundled_art() {
        let atlas = include_str!("../../atlas.svg");
        for (i, quick) in QUICK.iter().enumerate() {
            let mut seen = std::collections::BTreeSet::new();
            for g in groups(i) {
                for &(k, _, art, choices) in g.items {
                    assert!(seen.insert(k), "{k}");
                    assert!(atlas.contains(&format!("id=\"{art}\"")), "{art}");
                    assert!(
                        choices
                            .iter()
                            .any(|c| Some(c.0) == inherited(&Room::new(1).world[i], k)),
                        "{k}"
                    );
                }
            }
            assert!(quick.iter().all(|k| seen.contains(k)));
        }
    }
}
