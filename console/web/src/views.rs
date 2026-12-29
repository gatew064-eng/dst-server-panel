use super::*;
use crate::art::icon;
use maud::{html, Markup};
pub(super) mod dialogs;
pub(super) mod navigation;
mod network;
mod performance;
mod settings;
mod updates;
pub(super) mod workshop;
pub(super) mod worlds;

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn large_mod_lists_preserve_real_indices_and_drafts() {
        let mut s = Page::default();
        s.summary.role = "owner".into();
        s.room.mods = (0..80)
            .map(|i| Mod {
                id: (10000000 + i).to_string(),
                name: format!("Mod{i}"),
                master: true,
                ..Default::default()
            })
            .collect();
        s.options = (0..200)
            .map(|i| ModOption {
                key: format!("key{i}"),
                title: format!("选项{i}"),
                choices: vec![("启用".into(), Value::Bool(true))],
                ..Default::default()
            })
            .collect();
        s.mod_body = "{}".into();
        assert_eq!(
            workshop::tiles(&s)
                .into_string()
                .matches("class=\"panel mod-tile")
                .count(),
            24
        );
        s.mod_search = "Mod79".into();
        assert!(workshop::tiles(&s).into_string().contains("10000079"));
        s.mod_search.clear();
        s.mod_order = 3;
        s.summary.maintenance.library.insert(
            "10000079".into(),
            WorkshopItem {
                bytes: 90,
                ..Default::default()
            },
        );
        let by_size = workshop::tiles(&s).into_string();
        assert!(by_size.find("10000079").unwrap() < by_size.find("10000000").unwrap());
        assert_eq!(s.room.mods[0].id, "10000000");
        s.option_page = 8;
        let mut values = std::collections::BTreeMap::new();
        values.insert("key199".into(), Value::Bool(true));
        let last = dialogs::options(&s, &values).into_string();
        assert!(last.contains("option-199") && last.contains("value=\"0\" selected"));
        assert_eq!(last.matches("data-input=\"option-").count(), 8);
        s.option_search = "key137".into();
        let hit = dialogs::options(&s, &values).into_string();
        assert!(hit.contains("option-137") && !hit.contains("option-199"));
        s.option_search.clear();
        s.configured_only = true;
        let set = dialogs::options(&s, &values).into_string();
        assert_eq!(set.matches("data-input=\"option-").count(), 1);
        assert!(set.contains("option-199"));
    }
    #[test]
    fn covers_only_show_the_exact_workshop_preview() {
        let mut s = Page::default();
        let id = "123456789";
        let image = "https://images.steamusercontent.com/ugc/12345/ABCDE/";
        s.room.mods.push(Mod {
            id: id.into(),
            name: "示例模组".into(),
            ..Default::default()
        });
        let text = workshop::tiles(&s).into_string();
        assert!(text.contains("示例模组") && text.contains("filedetails/?id=123456789"));
        assert!(!text.contains("mod-cover") && !text.contains("atlas.svg"));
        let mut item = WorkshopItem {
            preview: "https://example.invalid/ugc/12345/ABCDE/".into(),
            ..Default::default()
        };
        s.summary
            .maintenance
            .library
            .insert(id.into(), item.clone());
        assert!(!workshop::tiles(&s).into_string().contains("<img"));
        item.preview = image.into();
        s.shop_page = Some(WorkshopPage {
            hits: vec![WorkshopHit {
                id: "987654321".into(),
                info: item.clone(),
                ..Default::default()
            }],
            ..Default::default()
        });
        assert!(!workshop::tiles(&s).into_string().contains("<img"));
        s.shop_page.as_mut().unwrap().hits[0].id = id.into();
        assert!(workshop::tiles(&s).into_string().contains(image));
        s.shop_page = None;
        s.summary.maintenance.library.insert(id.into(), item);
        let html = workshop::tiles(&s).into_string();
        assert!(html.contains(&format!("<img src=\"{image}?")));
        assert!(!html.contains("atlas.svg"));
    }
    #[test]
    fn bulk_changes_are_limited_to_visible_mods_on_the_right_world() {
        let mut s = Page {
            room: Room::new(1),
            route: "mods".into(),
            ..Default::default()
        };
        s.summary.role = "owner".into();
        s.room.caves = true;
        s.room.same_mods = false;
        s.world = 1;
        s.room.mods = (0..28)
            .map(|i| Mod {
                id: (10000000 + i).to_string(),
                master: true,
                caves: true,
                ..Default::default()
            })
            .collect();
        s.summary.rooms.push(s.room.clone());
        assert!(workshop::batch(&mut s, "mod-batch", "open"));
        assert!(workshop::batch(&mut s, "mod-batch", "page"));
        assert_eq!(s.mod_marks.as_ref().unwrap().len(), 24);
        s.mod_search = "10000015".into();
        assert!(workshop::batch(&mut s, "mod-batch", "off"));
        assert!(s.room.mods.iter().all(|m| m.master));
        assert_eq!(s.room.mods.iter().filter(|m| !m.caves).count(), 1);
        assert!(!s.room.mods[15].caves);
        assert!(s.dirty && s.summary.rooms[0].mods[15].caves);
        s.status.active = true;
        assert!(!workshop::batch(&mut s, "mod-batch", "open"));
    }
    #[test]
    fn keyboard_navigation_respects_room_access() {
        let mut s = Page::default();
        s.summary.role = "viewer".into();
        s.room.id = 2;
        let pages = navigation::matches(&s).into_string();
        for key in ["updates", "access", "backup"] {
            assert!(!pages.contains(&format!("data-id=\"{key}\"")));
        }
        s.text = "MOD".into();
        assert!(navigation::matches(&s)
            .into_string()
            .contains("data-id=\"mods\""));
        s.room.id = 0;
        assert!(!navigation::matches(&s)
            .into_string()
            .contains("data-id=\"mods\""));
        s.text = "steamcmd".into();
        s.summary.role = "owner".into();
        assert!(navigation::matches(&s)
            .into_string()
            .contains("data-id=\"updates\""));
    }
    #[test]
    fn live_samples_leave_the_artwork_alone_but_transitions_redraw() {
        let mut s = Page::default();
        s.auth = true;
        s.summary.role = "owner".into();
        s.summary.ready = true;
        s.summary.package.installed = true;
        s.route = "overview".into();
        s.room.offline = false;
        s.room.lan = false;
        let first = page(&s).into_string();
        assert!(
            first.contains("公网模式") && first.contains("启动房间") && first.contains("联机检查")
        );
        s.route = "engine".into();
        s.dirty = true;
        let engine = page(&s).into_string();
        assert!(engine.contains("双核均衡") && engine.contains("保存并启动"));
        assert!(engine.contains("2 核 4G") && engine.contains("按负载自动分配"));
        s.status.active = true;
        s.status.phase = "running".into();
        s.status.shards.push(Shard {
            state: "ready".into(),
            pid: 1200,
            ..Default::default()
        });
        let mut sample = s.status.clone();
        sample.shards[0].main = 42.;
        sample.uptime += 2;
        assert!(same_overview(&s.status, &sample));
        let mut observed = Page::default();
        sample.shards[0].pss = 100.;
        observed.ingest(sample.clone());
        sample.shards[0].main = 0.;
        sample.shards[0].cpu_sampled = false;
        observed.ingest(sample.clone());
        assert!(observed.cpu_samples.is_empty());
        assert_eq!(observed.pss_samples.len(), 2);
        sample.shards[0].pid += 1;
        observed.ingest(sample.clone());
        assert_eq!(observed.pss_samples.len(), 1);
        sample.shards[0].pid -= 1;
        sample.shards[0].season = Some(2);
        assert!(!same_overview(&s.status, &sample));
        sample.shards[0].season = s.status.shards[0].season;
        sample.shards[0].campfire_loaded = true;
        assert!(!same_overview(&s.status, &sample));
        sample.shards[0].campfire_loaded = false;
        sample.shards[0].paused = true;
        assert!(!same_overview(&s.status, &sample));
    }
    #[test]
    fn home_shows_matched_changes_and_keeps_missing_samples_blank() {
        let mut s = Page::default();
        s.status.active = true;
        s.status.shards = vec![Shard {
            pid: 7,
            players: vec![Player {
                name: "One".into(),
                ping_ms: Some(56),
                ..Default::default()
            }],
            frames: Some(FrameWindow {
                total: 440,
                long: 3,
                severe: 1,
                peak_ms: 113,
                span_ms: 16010,
                thread: Some(FrameCost { below_8ms: 2, at_least_16ms: 1, peak_us: 20500 }),
            }),
            ..Default::default()
        }];
        let unpaired = performance::card(&s).into_string();
        assert!(
            unpaired.contains("还没有匹配")
                && unpaired.contains("56 ms")
                && unpaired.contains("113 ms")
                && unpaired.contains("20.5 ms")
        );
        let stage = |main| {
            Some(Stage {
                label: "test".into(),
                avg: Averages {
                    seconds: 84,
                    main,
                    ..Default::default()
                },
            })
        };
        s.status.performance = Some(std::sync::Arc::new(Performance {
            before: stage(68.),
            current: stage(57.5),
            distribution: [2, 2],
            ..Default::default()
        }));
        let paired = performance::card(&s).into_string();
        assert!(
            paired.contains("-10.5 点")
                && paired.contains("地面 2 人")
                && !paired.contains("0.0 ms")
        );
    }
}
const BATCH: usize = 24;
fn pager(action: &str, page: usize, total: usize) -> Markup {
    let count = total.div_ceil(BATCH);
    html! {
        @if count>1{
            div.mod-pager{
                small{"共 "(total)" 项 · 第 "(page+1)" / "(count)" 页"}
                (button(action,&page.saturating_sub(1).to_string(),"","上一页","small",page==0))
                (button(action,&(page+1).to_string(),"","下一页","small",page+1>=count))
            }
        }
    }
}
pub(super) fn replace_results(options: bool) {
    let id = if options {
        "option-results"
    } else {
        "mod-results"
    };
    if let Some(target) = doc().get_element_by_id(id) {
        let html = state(|s| {
            if options {
                dialogs::options(s, &serde_json::from_str(&s.mod_body).unwrap_or_default())
            } else {
                workshop::tiles(s)
            }
            .into_string()
        });
        target.set_inner_html(&html);
        if !options {
            freeze_fields(&doc())
        }
    }
}
const NAV: [(&str, &str, &str); 11] = [
    ("overview", "home", "运行概览"),
    ("rooms", "room", "房间列表"),
    ("engine", "cpu", "StarveJIT 引擎"),
    ("settings", "tune", "房间设置"),
    ("world", "world", "世界设置"),
    ("mods", "mods", "模组管理"),
    ("players", "users", "玩家管理"),
    ("updates", "download", "更新中心"),
    ("backup", "backup", "备份与恢复"),
    ("logs", "logs", "运行日志"),
    ("access", "shield", "访问管理"),
];
fn label(key: &str) -> &'static str {
    NAV.iter()
        .find(|n| n.0 == key)
        .map(|n| n.2)
        .unwrap_or("运行概览")
}
fn mode(key: &str) -> &'static str {
    match key {
        "relaxed" => "轻松",
        "endless" => "无尽",
        "wilderness" => "荒野",
        "lightsout" => "永夜",
        _ => "生存",
    }
}
fn role(key: &str) -> &'static str {
    match key {
        "viewer" => "只读",
        "operator" => "运维员",
        "admin" => "管理员",
        "reserved" => "白名单",
        "ban" => "黑名单",
        _ => "所有者",
    }
}
fn world(i: usize) -> &'static str {
    if i == 1 {
        "洞穴"
    } else {
        "地面"
    }
}
fn state_name(k: &str) -> &'static str {
    match k {
        "ready" | "running" => "运行中",
        "starting" => "启动中",
        "stopping" => "关闭中",
        "failed" => "运行异常",
        "partial" => "部分运行",
        "closed" => "未启用",
        "paused" => "空服暂停",
        _ => "已停止",
    }
}
fn badge(k: &str) -> Markup {
    html! {span class=(format!("badge {k}")){i{} (state_name(k))}}
}
fn button(op: &str, val: &str, icon_name: &str, text: &str, style: &str, disabled: bool) -> Markup {
    html! {button type="button" data-act=(op) data-id=(val) class=(format!("btn {style}")) disabled[disabled]{
        @if !icon_name.is_empty(){(icon(icon_name))} (text)
    }}
}
fn tool(op: &str, val: &str, key: &str, tip: &str) -> Markup {
    html! {button type="button" data-act=(op) data-id=(val) class="tool" title=(tip) aria-label=(tip){(icon(key))}}
}
fn tabset(action: &str, options: &[&str], selected: usize) -> Markup {
    html! {div.tabs{@for(i,name)in options.iter().enumerate(){
        button class=(if i==selected{"chosen"}else{""}) aria-pressed=(i==selected) type="button" data-act=(action) data-id=(i.to_string()){(name)}
    }}}
}
fn title(t: &str, detail: &str) -> Markup {
    html! {div.section-title{h2{(t)} @if !detail.is_empty(){p{(detail)}}}}
}
fn hint(t: &str, bad: bool) -> Markup {
    html! {div class=(if bad{"hint alert"}else{"hint"}){(icon(if bad{"warn"}else{"info"})) span{(t)}}}
}
fn empty(key: &str, header: &str, desc: &str) -> Markup {
    html! {div.empty{div.halo{(icon(key))} strong{(header)} @if !desc.is_empty(){p{(desc)}}}}
}
fn size(n: u64) -> String {
    if n >= 1 << 30 {
        format!("{:.2} GiB", n as f64 / 1073741824.)
    } else if n >= 1 << 20 {
        format!("{:.1} MiB", n as f64 / 1048576.)
    } else {
        format!("{:.1} KiB", n as f64 / 1024.)
    }
}
fn clock(secs: u64) -> String {
    let d = js_sys::Date::new(&JsValue::from_f64(secs as f64 * 1000.));
    format!(
        "{}-{:02}-{:02} {:02}:{:02}",
        d.get_full_year(),
        d.get_month() + 1,
        d.get_date(),
        d.get_hours(),
        d.get_minutes()
    )
}
fn uptime(v: u64) -> String {
    format!("{:02}:{:02}:{:02}", v / 3600, (v % 3600) / 60, v % 60)
}
fn players(s: &Page) -> Vec<&Player> {
    let mut p = std::collections::BTreeMap::new();
    for v in s.status.shards.iter().flat_map(|x| x.players.iter()) {
        p.insert(&v.id, v);
    }
    p.into_values().collect()
}
fn mods(r: &Room, i: usize) -> usize {
    r.mods
        .iter()
        .filter(|m| {
            if i == 0 || r.same_mods {
                m.master
            } else {
                m.caves
            }
        })
        .count()
}
fn page_title(s: &Page) -> Markup {
    let r = &s.room;
    let status = &s.status;
    let running = s.active();
    let busy = matches!(status.phase.as_str(), "starting" | "stopping");
    let header = if s.creating && s.route == "settings" {
        "创建房间"
    } else {
        label(&s.route)
    };
    html! {
        div class=(if s.route=="overview"{"page-head camp-banner"}else{"page-head"}){
            @if s.route=="overview"{img class="panorama" alt="" src="/camp.webp" fetchpriority="high";}
            div.heading{
                @if s.route=="overview"{
                    div.row{h1 title=(&r.name){(&r.name)} (badge(if running&&status.phase=="stopped"{"starting"}else{&status.phase}))}
                    div.subline{
                        span{(icon("world")) (mode(&r.mode))"模式"}
                        i{} span{(if r.caves{"双世界"}else{"仅地面"})}
                        i{} span{(if s.summary.lab||r.offline{"离线模式"}else if r.lan{"仅局域网"}else{"公网模式"})}
                        i{} span{"Cluster_"(r.id)}
                    }
                }@else{
                    h1{(header)}
                    @if s.route=="rooms"{p{(s.summary.room_index.len())" 个房间 · "(s.summary.active.len())" 个运行中"}}
                    @else if s.route=="updates"{p{"管理面板、专服、StarveJIT 和创意工坊模组"}}
                    @else if s.route=="access"{p{"管理此控制台的访问密钥与房间权限"}}
                    @else if s.creating{p{"创建后会为房间分配独立目录"}}
                    @else{p{(&r.name)" · Cluster_"(r.id)}}
                }
            }
            div.row.actions{
                @match s.route.as_str(){
                    "overview"=>@if s.control(){
                        @if running{
                            (button("save","","save","保存世界","primary",s.busy||busy))
                            (button("restart","","refresh","重启","glass",s.busy||busy))
                            (button("stop","","stop",if status.phase=="stopping"{"正在停服"}else{"停止房间"},"danger",s.busy||status.phase=="stopping"))
                        }@else{
                            (button("go","settings","tune","房间设置","glass",false))
                            (button("start","","play","启动房间","primary",s.busy||s.summary.maintenance.busy||!s.summary.ready||s.summary.package_for(r).blocked(r.engine)))
                        }
                    },
                    "updates"=>{ (button("go","overview","home","运行概览","",s.busy||s.room.id==0)) },
                    "engine"=>{(button("go","overview","home","运行概览","",s.busy))},
                    "rooms"=>@if s.owner(){
                        (button("toggle-archive","","archive",if s.show_archived{"全部房间"}else{"已归档"},"quiet",false))
                        (button("import","","upload","导入配置","",false))
                        (button("new","","plus","新建房间","primary",false))
                    },
                    "settings"|"world"|"mods"|"players"=>{
                        (button("preview","","code","文件预览","",false))
                        @if s.owner()&&!s.creating{(button("export","","download","导出配置","",false))}
                    },
                    "backup"=>@if s.owner(){(button("backup","","plus","创建备份","primary",s.active()||s.busy))},
                    "access"=>@if s.owner(){(button("key","","plus","新增授权","primary",false))},
                    "logs"=>@if s.control(){(button("announce","","broadcast","发送公告","primary",!s.active()||s.busy))},
                    _=>{}
                }
            }
        }
    }
}
pub fn page(s: &Page) -> Markup {
    html! {
        @if !s.auth{
            (navigation::entry(s))
        }@else{
            div.shell inert[!s.modal.is_empty()]{
                (navigation::rail(s))
                div.workspace{
                    (navigation::top(s))
                    main.content data-route=(&s.route){
                        (page_title(s))
                        @if s.unavailable&&!s.panel_switch{(hint("暂时无法连接管理服务，当前显示上次读取的状态。",true))}
                        @if !s.summary.ready&&s.route=="overview"{(hint(&s.summary.availability,true))}
                        @if s.owner()&&s.route!="updates"&&s.summary.maintenance.busy{
                            button.engine-ribbon data-act="go" data-id="updates" disabled[s.dirty]{(icon("download")) strong{(&s.summary.maintenance.stage)} span{"查看进度"}}
                        }
                        @if matches!(s.route.as_str(),"engine"|"settings"|"world"|"mods"|"players")&&s.locked(){
                            (hint(if s.active(){"房间正在运行，停止后可修改配置。"}else{"当前授权仅允许查看配置。"},false))
                        }
                        @match s.route.as_str(){
                            "updates" if s.owner()=>{(updates::center(s))},
                            "rooms"=>{(rooms(s))},
                            "engine"|"settings"|"world"|"mods"|"players"=>{(settings::form(s))},
                            "backup"=>{(backups(s))},
                            "logs"=>{(logs(s))},
                            "access"=>{(access(s))},
                            _=>{(overview(s))}
                        }
                    }
                }
                (navigation::dock(s))
            }
            input hidden type="file" id="file" data-input="file" accept=".zip,.json";
            @if s.modal=="jump"{(navigation::jump(s))}
            @else if !s.modal.is_empty(){(dialogs::dialog(s))}
            @if s.busy{div.busy role="progressbar"{}}
        }
        @if !s.toast.is_empty(){div id="toast" class=(if s.error{"toast bad"}else{"toast"}) role="status"{
            (icon(if s.error{"warn"}else{"check"})) span{(&s.toast)} (tool("dismiss","","x","关闭提示"))
        }}
    }
}
fn graph(samples: &[f64], id: &str, unit: &str) -> Markup {
    // Only observed, consecutive values go into a chart. A single point
    // does not make a trend, especially just after a restart.
    if samples.len() < 2 {
        return html! {};
    }
    use std::fmt::Write;
    let mut line = String::with_capacity(samples.len() * 13);
    let high = samples.iter().copied().fold(0f64, f64::max);
    let low = samples.iter().copied().fold(high, f64::min);
    let span = (high - low).max(high * 0.10).max(1.);
    let mid = (high + low) * 0.5;
    for (i, p) in samples.iter().enumerate() {
        let _ = write!(
            line,
            "{:.1},{:.1} ",
            100. * i as f64 / (samples.len() - 1) as f64,
            18. - (p - mid) / span * 26.
        );
    }
    let desc = format!(
        "最近 {} 次采样，范围 {low:.1}–{high:.1} {unit}",
        samples.len()
    );
    html! {
        svg class="spark" viewBox="0 0 100 38" preserveAspectRatio="none" role="img" aria-label=(&desc){
            title{(desc)}
            defs{linearGradient id=(&id) x1="0" y1="0" x2="0" y2="1"{
                stop offset="0%" stop-color="currentColor" stop-opacity=".28"{}
                stop offset="100%" stop-color="currentColor" stop-opacity="0"{}
            }}
            polygon points=(format!("0,38 {line}100,38")) fill=(format!("url(#{id})")){}
            polyline points=(&line) stroke="currentColor" stroke-width="1.8" fill="none" stroke-linecap="round" stroke-linejoin="round" vector-effect="non-scaling-stroke"{}
        }
    }
}
fn metric(key: &str, name: &str, value: &str, unit: &str, sub: &str, plot: Markup) -> Markup {
    html! {article class=(format!("metric panel {key}")){
        div.metric-heading{span.metric-icon{(icon(key))} span{(name)}}
        div.meter{strong{(value)} @if !unit.is_empty()&&value!="—"{small{(unit)}}}
        p title=(sub){(sub)}
        (plot)
    }}
}
fn player_bar(count: usize, max: u8) -> Markup {
    let slots = usize::from(max.min(12));
    let capacity = usize::from(max.max(1));
    let filled = if count >= capacity {
        slots
    } else {
        (count * slots)
            .div_ceil(capacity)
            .min(slots.saturating_sub(1))
    };
    html! {div.capacity aria-hidden="true"{
        @for i in 0..slots {
            i class=(if i < filled {"filled"} else {""}){}
        }
    }}
}
fn component_summary(s: &Page) -> String {
    let sj = s.room.engine == GameEngine::StarveJit;
    if !sj {
        return "官方原版".into();
    }
    if s.status.active {
        let yes = s
            .status
            .shards
            .iter()
            .filter(|w| {
                w.pid != 0
                    && w.engine == LoadState::Enabled
                    && (!s.room.uses_campfire() || w.campfire_loaded)
            })
            .count();
        let total = if s.room.caves { 2 } else { 1 };
        if yes == 0 && s.status.compatibility.is_empty() {
            return "等待分片确认".into();
        }
        return if s.room.uses_campfire() {
            format!(
                "{yes} / {total} 个分片已确认营火版 {} JIT",
                s.summary.package_for(&s.room).version
            )
        } else {
            format!("{yes} / {total} 个分片已确认 JIT 开启")
        };
    }
    let p = s.summary.package_for(&s.room);
    if p.blocked(s.room.engine) {
        return "引擎需要检查".into();
    }
    if s.summary.lab {
        "运行库已校验 · 启动时检测专服".into()
    } else {
        format!("已适配专服 {} · 待启动", p.build)
    }
}
fn engine_detail(s: &Page, i: usize) -> (&'static str, &'static str) {
    if i == 1 && !s.room.caves {
        return ("", "未启用");
    }
    if !s.status.active {
        return ("", "等待启动");
    }
    if let Some(sh) = s.status.shards.get(i).filter(|sh| sh.pid != 0) {
        if s.room.uses_campfire() && sh.engine == LoadState::Enabled {
            return if sh.campfire_loaded {
                ("on", "营火版 JIT 已开启")
            } else {
                ("", "等待营火版确认")
            };
        }
        let style = match sh.engine {
            LoadState::Enabled => "on",
            LoadState::Unconfirmed | LoadState::Disabled | LoadState::Rejected => "bad",
            _ => "",
        };
        return (style, sh.engine.label());
    }
    if s.status
        .shards
        .get(i)
        .is_some_and(|sh| sh.state == "failed")
    {
        ("bad", "启动失败")
    } else if s.status.phase == "partial" {
        ("", "已关闭")
    } else {
        ("", "等待启动")
    }
}
// Ordinary samples must not rebuild the sidebar, buttons, player list,
// network details, or the illustrated world cards. Repaint those on transitions.
pub(super) fn same_overview(a: &Status, b: &Status) -> bool {
    a.active
        && b.active
        && a.room == b.room
        && a.phase == b.phase
        && a.version == b.version
        && a.message == b.message
        && a.compatibility == b.compatibility
        && a.last_save == b.last_save
        && a.tuning == b.tuning
        && a.placement == b.placement
        && a.shards.len() == b.shards.len()
        && a.shards.iter().zip(&b.shards).all(|(a, b)| {
            a.pid == b.pid
                && a.state == b.state
                && a.engine == b.engine
                && a.campfire_loaded == b.campfire_loaded
                && a.resource_requested == b.resource_requested
                && a.resource_enabled == b.resource_enabled
                && a.resource_saved_kib == b.resource_saved_kib
                && a.resource_received == b.resource_received
                && a.resource_archive_records == b.resource_archive_records
                && a.season == b.season
                && a.paused == b.paused
                && a.players.len() == b.players.len()
                && a.players.iter().zip(&b.players).all(|(a, b)| {
                    a.id == b.id && a.name == b.name && a.prefab == b.prefab && a.world == b.world
                })
                && a.days == b.days
                && a.registered == b.registered
                && a.game_port == b.game_port
        })
}
pub(super) fn patch_metrics() -> bool {
    let d = doc();
    let Some(target) = d.get_element_by_id("live-metrics") else {
        return false;
    };
    target.set_inner_html(&state(|s| metrics(s).into_string()));
    if let Some(node) = d.get_element_by_id("live-performance") {
        let version = state(|s| performance::stamp(&s.status));
        if node.get_attribute("data-stamp").as_ref() != Some(&version) {
            let quality_focus = d
                .active_element()
                .is_some_and(|el| el.get_attribute("data-act").as_deref() == Some("quality"));
            node.set_inner_html(&state(|s| performance::card(s).into_string()));
            if quality_focus {
                focus_element(".quality-nav .chosen");
            }
            let _ = node.set_attribute("data-stamp", &version);
        }
    }
    for i in 0..2 {
        let Some(target) = d.get_element_by_id(&format!("live-world-{i}")) else {
            return false;
        };
        target.set_inner_html(&state(|s| world_stats(s, i).into_string()));
    }
    true
}
fn world_stats(s: &Page, i: usize) -> Markup {
    let r = &s.room;
    let a = s
        .status
        .shards
        .get(i)
        .filter(|x| s.status.active && x.pid != 0);
    html! {
        div{small{"游戏端口"} strong{(r.world[i].port)}}
        div{small{"已启用模组"} strong{(if i==1&&!r.caves{0}else{mods(r,i)})}}
        div{small{"主线程"} strong{(a.filter(|p|p.cpu_sampled||p.main>0.).map(|p|format!("{:.1}%",p.main)).unwrap_or_else(||"—".into()))}}
        div{small{"内存"} strong{(a.filter(|p|p.pss>0.).map(|p|format!("{:.0} MiB",p.pss)).unwrap_or_else(||"—".into()))}}
    }
}
fn metrics(s: &Page) -> Markup {
    let st = &s.status;
    let r = &s.room;
    let live = st.active;
    let count = players(s).len();
    let Readings {
        main,
        pss,
        total_cpu: total,
    } = Readings::from_status(st);
    html! {
            (metric("users","在线玩家",&count.to_string(),&format!("/ {}",r.players),if r.pause{"空服自动暂停"}else{"空服保持运行"},player_bar(count,r.players)))
            (metric("cpu","最忙主线程",&main.map_or_else(||"—".into(), |n|format!("{n:.1}")),"%",
                &if main.is_some(){format!("进程合计 {total:.1}%")}else{if r.caves{"地面与洞穴取较高值".into()}else{"地面模拟主线程".into()}},graph(&s.cpu_samples,"spark-cpu","%")))
            (metric("ram","游戏内存 · PSS",&pss.map_or_else(||"—".into(), |n|format!("{n:.0}")),"MiB",
                &if st.total_mib>0&&live{format!("系统可用 {} MiB",st.free_mib)}else{"共享内存按比例分摊".into()},graph(&s.pss_samples,"spark-ram","MiB")))
            (metric("clock","运行时长",&if live{uptime(st.uptime)}else{"—".into()},"",
                &if live{if !st.version.is_empty(){format!("游戏版本 {}",st.version)}else{st.message.clone()}}else if s.summary.lab{format!("{} 核 · {} MiB",r.cores,r.memory)}else{"等待启动".into()},html!{}))
    }
}
fn overview(s: &Page) -> Markup {
    let st = &s.status;
    let r = &s.room;
    let live = st.active;
    let count = players(s).len();
    let last = s.summary.backups.get(&r.id).and_then(|rows| rows.first());
    html! {
        @if !st.compatibility.is_empty()&&live{(hint(&st.compatibility,true))}
        @if matches!(st.phase.as_str(),"failed"|"partial"|"starting"|"stopping")||st.message.contains("快照")||st.message.contains("玩家"){
            (hint(&st.message,st.phase=="failed"))
        }
        @if !live && s.summary.package_for(r).blocked(r.engine) && s.summary.ready {
            (hint(&s.summary.package_for(r).issue,true))
        }
        section.metrics id="live-metrics" aria-label="房间指标"{(metrics(s))}
        div.section-row{
            h2{"世界状态"}
            div.row{
                (button("go","engine","cpu","引擎详情","quiet small",false))
                (button("go","world","tune","世界设置","quiet small",false))
            }
        }
        section.worlds{
            @for i in 0..2{
                @let off=i==1&&!r.caves;
                @let a=st.shards.get(i);
                @let w=&r.world[i];
                @let k=if off{"closed"}else if let Some(sh)=a{if sh.state=="ready"&&sh.paused{"paused"}else{sh.state.as_str()}}else{"stopped"};
                @let ready=matches!(k,"ready"|"paused");
                @let season=a.and_then(|p|p.season).and_then(|j|["秋季","冬季","春季","夏季"].get(j as usize).copied());
                article class=(if off{"panel scene disabled"}else{"panel scene"}){
                    div.banner{
                        img class="panorama" alt="" src=(if i==0{"/master.webp"}else{"/caves.webp"}) decoding="async";
                        div.map-title{
                            div.map-name{(icon(if i==0{"tree"}else{"cave"})) h3{(world(i))}span{(WORLDS[i])}}
                            div.map-day{
                                @if off{"洞穴尚未启用"}
                                @else{
                                    @if let Some(day)=a.and_then(|sh|sh.days){
                                        "第 "(day)" 天"
                                        @if let Some(season)=season{" · "(season)}
                                    }@else if w.level.is_some(){"自定义世界"}
                                    @else{(settings::preset_name(&w.preset))}
                                    @if let Some(sh)=a.filter(|_|ready&&live){" · "(sh.players.len())" 人在线"}
                                }
                            }
                        }
                        (badge(k))
                    }
                    div.map-body{
                        div.map-stats id=(format!("live-world-{i}")){(world_stats(s,i))}
                        div.map-actions{
                            @let (tone,status)=engine_detail(s,i);
                            div class=(format!("shard-engine {tone}")){
                                (icon("cpu")) span{(if off{"未加载"}else if !live{r.engine_label()}else{status})}
                                @if let Some(p)=a.filter(|p|live&&p.pid!=0&&!off){small{"PID "(p.pid)}}
                            }
                            div.row{
                                @if i==1&&s.control()&&live&&!off&&matches!(st.phase.as_str(),"running"|"partial"){
                                    @if ready{(button("stop-shard","","stop","关闭洞穴","quiet small",false))}
                                    @else if k=="stopped"||k=="failed"{(button("start-shard","","play","启动洞穴","quiet small",false))}
                                }
                                (button("world",&i.to_string(),"",if off{"去启用"}else{"设置"},"link small",false))
                                (icon("right"))
                            }
                        }
                    }
                }
            }
        }
        div class=(if s.network_open{"services expanded"}else{"services"}){
            button.panel.engine-ribbon.vm-summary type="button" data-act="go" data-id="engine"{
                span.engine-symbol{(icon("cpu"))}
                span.vm-copy{
                    strong{(r.engine_label()) @if r.engine==GameEngine::StarveJit{small{"v"(&s.summary.package_for(r).version)}}}
                    span.ribbon-detail{(component_summary(s)) @if r.engine==GameEngine::StarveJit&&!s.summary.lab{" · "(if live{st.tuning.label()}else{r.tuning.label()})}}
                }
                span.ribbon-action{(icon("right"))}
            }
            (network::card(s))
        }
        @if !s.summary.lab{
            section id="live-performance" data-stamp=(performance::stamp(st)){(performance::card(s))}
        }
        section.overview-lower{
            article.panel.padded{
                div.row.between{h2{"房间概况"} (button("go","settings","edit","编辑设置","quiet small",false))}
                dl.facts{
                    dt{"运行环境"} dd{(&s.summary.location)}
                    dt{"服务端引擎"} dd{(r.engine_label())}
                    @if live && !st.placement.is_empty(){dt{"主线程调度"} dd{(&st.placement)}}
                    @if let Some(save)=st.last_save{dt{"最近存档"} dd{(clock(save))}}
                    dt{"最近备份"} dd{(if let Some(b)=last{clock(b.at)}else if s.owner(){"暂无备份".into()}else{"仅管理员可见".into()})}
                }
            }
            article.panel.padded{
                div.row.between{h2{"在线玩家 " small.count{(count)}} (button("go","players","users","玩家管理","quiet small",false))}
                @if count==0{
                    div.blank-row{(icon("users"))span{(if live{"当前没有玩家在线"}else{"房间启动后显示在线玩家"})}}
                }@else{
                    div.roster{
                        @for p in players(s).into_iter().take(4){
                            div.row.between{
                                span.roster-name{span.avatar{(p.name.chars().next().unwrap_or('游'))}span{(&p.name)}}
                                small{(if p.world=="Master"{"地面"}else{"洞穴"})}
                            }
                        }
                    }
                }
            }
        }
    }
}
fn rooms(s: &Page) -> Markup {
    let list = if s.show_archived {
        &s.summary.archive_index
    } else {
        &s.summary.room_index
    };
    html! {
        @if s.show_archived{(hint("这里的房间已停止，配置、存档和备份都已保留。",false))}
        article.panel{
            @if list.is_empty(){(empty("room",if s.show_archived{"还没有归档房间"}else{"暂无可用房间"},if s.show_archived{""}else if s.owner(){"可以新建房间或导入配置包"}else{"请联系管理员为你分配房间"}))}
            @else{
                @for r in list{
                    @let id=r.id.to_string();
                    @let running=s.summary.active.contains(&r.id);
                    div.list-entry.room-entry{
                        div.list-key{
                            span.room-art{
                                img src=(if r.id==s.room.id{"/camp.webp"}else if r.caves{"/caves.webp"}else{"/master.webp"}) loading="lazy" alt="";
                            }
                            div{strong{(&r.name)}
                                @if r.id==s.room.id&&!s.show_archived{small.count{"当前"}}
                                p{"Cluster_"(r.id)" · "(mode(&r.mode))" · "(r.players)" 人 · "(if r.caves{"地面与洞穴"}else{"仅地面"})}
                            }
                        }
                        @if !s.show_archived{(badge(if s.status.room==r.id{&s.status.phase}else if running{"running"}else{"stopped"}))}
                        div.row{
                            @if s.show_archived{(button("unarchive",&id,"backup","恢复房间","",false))}
                            @else{
                                @if s.owner(){(tool("clone",&id,"copy","复制配置")) @if !running{(tool("archive",&id,"archive","归档房间"))}}
                                (button("select",&id,"","进入房间","small",false))
                            }
                        }
                    }
                }
            }
        }
        @if s.owner()&&!s.show_archived{
            div.helper{"支持营火 JSON 和包含 cluster.ini 的配置 ZIP。只导入房间设置、地图选项、模组参数及玩家名单，不导入存档。"}
        }
    }
}
fn backups(s: &Page) -> Markup {
    let items = s
        .summary
        .backups
        .get(&s.room.id)
        .map(|x| x.as_slice())
        .unwrap_or_default();
    html! {
        (hint(if s.active(){"请先停止当前房间再备份，保证两个世界的存档一致。"}else if s.summary.lab{"备份包含房间设置与已有的差分磁盘。恢复会创建新房间，依赖本机的 Ubuntu 基础磁盘。"}else{"备份将保存房间配置和地面、洞穴存档。恢复时自动创建新房间，不会覆盖当前进度。"},false))
        article.panel{
            div.panel-title{(title("备份记录",&format!("共 {} 份 · 启动前自动备份{}",items.len(),if s.room.backup_on_start{"已开启"}else{"已关闭"}))) (button("go","settings","tune","设置","quiet small",false))}
            @if items.is_empty(){(empty("backup","暂无备份","停止房间后可创建第一份备份"))}
            @for b in items{
                div.list-entry{div.list-key{span.tint{(icon("backup"))}div{strong{(&b.label)} p{(clock(b.at))" · "(size(b.bytes))}}}
                    (button("restore",&b.id,"backup","恢复为新房间","small",false))}
            }
        }
    }
}
fn logs(s: &Page) -> Markup {
    let selected = s.status.shards.get(s.log_shard);
    let kind = |line: &str| {
        let lower = line.to_ascii_lowercase();
        let error = ["error", "warning", "failed", "exception"]
            .iter()
            .any(|key| lower.contains(key));
        (error, lower.contains("starvejit") || lower.contains("jit="))
    };
    html! {
        article.panel.logcard{
            div.panel-title{
                (tabset("log-shard",&["地面","洞穴"],s.log_shard))
                (tabset("log-filter",&["全部","错误与警告","StarveJIT"],s.log_filter))
            }
            div.terminal-title{
                span{(icon("logs")) (if s.log_shard==0{"Master"}else{"Caves"}) " / server_log.txt"}
                small{(if s.active(){"约 3 秒刷新 · 最近 28 行"}else{"上次运行 · 最后 28 行"})}
            }
            div id="log" class="terminal" tabindex="0" role="region" aria-label="运行日志"{
                @if let Some(sh)=selected.filter(|sh|!sh.logs.is_empty()){
                    @let mut any=false;
                    @for l in sh.logs.iter(){
                        @let (err,jit)=kind(l);
                        @if s.log_filter==0 || s.log_filter==1&&err || s.log_filter==2&&jit {
                            @let _={any=true;};
                            div class=(if err{"log-err"}else if jit{"log-rust"}else{""}){(l)}
                        }
                    }
                    @if !any {div.log-empty{"最近的日志没有匹配项"}}
                }@else{div.log-empty{"等待服务端输出…"}}
            }
            @if !s.status.compatibility.is_empty(){(hint(&s.status.compatibility,true))}
            div.panel-title{small.muted{(&s.status.message)} @if s.control(){(button("save","","save","请求保存","small",!s.active()))}}
        }
    }
}
fn access(s: &Page) -> Markup {
    html! {
        article.panel{
            div.panel-title{(title("访问密钥","只读用户可查看状态与日志。运维员还可启停、保存、发布公告和移出玩家。"))}
            @if s.keys.is_empty(){(empty("key","未创建额外密钥","当前只有管理员可以访问管理台"))}
            @for key in &s.keys{
                div.list-entry{
                    div.list-key{span.tint{(icon("shield"))}div{strong{(&key.name)}p{(role(&key.role))" · "(key.rooms.iter().map(|id|format!("Cluster_{id}")).collect::<Vec<_>>().join("、"))}}}
                    (button("revoke",&key.id,"trash","撤销","small",false))
                }
            }
        }
        div.helper{"使用云端面板时，请从安装时显示的 HTTPS 地址登录。为每位成员单独创建密钥，勿分享管理员密钥。"}
    }
}
