use super::*;
use crate::art::{icon, landscape};
use maud::{html, Markup};
mod dialogs;
mod network;
mod performance;
mod settings;
mod updates;
mod workshop;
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
        s.option_page = 8;
        let mut values = std::collections::BTreeMap::new();
        values.insert("key199".into(), Value::Bool(true));
        let last = dialogs::options(&s, &values).into_string();
        assert!(last.contains("option-199") && last.contains("value=\"0\" selected"));
        assert_eq!(last.matches("data-input=\"option-").count(), 8);
        s.option_search = "key137".into();
        let hit = dialogs::options(&s, &values).into_string();
        assert!(hit.contains("option-137") && !hit.contains("option-199"));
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
            }),
            ..Default::default()
        }];
        let unpaired = performance::card(&s).into_string();
        assert!(
            unpaired.contains("还没有匹配")
                && unpaired.contains("56 ms")
                && unpaired.contains("113 ms")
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
        button class=(if i==selected{"chosen"}else{""}) type="button" data-act=(action) data-id=(i.to_string()){(name)}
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
        div.page-head{
            div.heading{
                @if s.route=="overview"{
                    div.row{h1{(&r.name)} (badge(if running&&status.phase=="stopped"{"starting"}else{&status.phase}))}
                    div.subline{span{(mode(&r.mode))"模式"} i{} span{(if r.caves{"双世界"}else{"仅地面"})} i{} span{(if s.summary.lab||r.offline{"离线"}else if r.lan{"仅局域网"}else{"公网模式"})} i{} span{"Cluster_"(r.id)}}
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
                            (button("save","","save","保存世界","",s.busy||busy))
                            (button("restart","","refresh","重启","",s.busy||busy))
                            (button("stop","","stop",if status.phase=="stopping"{"正在停服"}else{"停止房间"},"danger",s.busy||status.phase=="stopping"))
                        }@else{
                            (button("go","settings","tune","房间设置","",false))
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
fn navigation(s: &Page) -> Markup {
    html! {
        aside class=(if s.drawer{"rail shown"}else{"rail"}){
            div.brand{img src="/icon.svg" alt="" width="43" height="43";div{strong{"营火"} small{"StarveJIT 专服管理"}}}
            nav{
                @for(i,(key,img,name))in NAV.iter().enumerate(){
                    @if i==0||i==2||i==7{div.nav-label{(match i{0=>"工作台",2=>"房间管理",_=>"运维"})}}
                    @if (*key!="access"&&*key!="backup"&&*key!="updates"||s.owner())&&(*key=="rooms"||*key=="access"||*key=="updates"||s.room.id!=0||s.creating){
                        button class=(if s.route==*key{"nav selected"}else{"nav"}) data-act="go" data-id=(key){
                            (icon(img)) span{(name)}
                            @if *key=="rooms"{small{(s.summary.room_index.len())}}
                            @if *key=="updates"&&s.summary.maintenance.busy{small{"进行中"}}
                        }
                    }
                }
            }
            div.rail-end{
                button.system data-act="info" title="运行环境"{
                    div.row{span class=(if s.summary.ready{"lamp"}else{"lamp warnlamp"}){} strong{(if s.summary.lab{"Ubuntu 虚拟机"}else{"Ubuntu 原生"})}(icon("right"))}
                    small{(if !s.summary.ready{"查看未就绪原因"}else if s.summary.lab{"仅本机 · 离线模式"}else{"本机管理"})}
                }
                div.rail-footer{span{"Rust  ·  v"(&s.summary.version)} (tool("logout","","logout","退出登录"))}
            }
        }
        @if s.drawer{button.scrim data-act="close" aria-label="关闭侧栏"{}}
    }
}
fn top(s: &Page) -> Markup {
    html! {
        header.top{
            div.row.breadcrumb{div.hamburger{(tool("drawer","","menu","打开菜单"))} span.crumb{"管理台"} (icon("right")) strong{(label(&s.route))}}
            div.row.top-tools{
                @if !s.summary.room_index.is_empty(){
                    label.room-picker{(icon("room"))
                        select data-input="select-room" aria-label="切换房间"{
                            @if s.creating{option selected disabled{"正在新建房间"}}
                            @for r in &s.summary.room_index{option value=(r.id) selected[s.room.id==r.id]{(&r.name)}}
                        }(icon("down"))
                    }
                }
                (tool("refresh","","refresh","刷新当前页面"))
                div.divider{}
                button.profile data-act="info"{span.avatar{(&s.summary.account.chars().next().unwrap_or('管'))} span{(&s.summary.account)}}
            }
        }
    }
}
pub fn page(s: &Page) -> Markup {
    html! {
        @if !s.auth{
            main.entry{
                section.login{
                    div.login-cover{(landscape(false))}
                    div.login-main{
                        div.brand{img width="42" height="42" src="/icon.svg" alt="";div{strong{"营火"} small{"StarveJIT 专服管理"}}}
                        h1{(if s.loading{"正在连接…"}else{"登录管理台"})}
                        @if !s.loading{
                            label.field{span{"管理密钥"}input data-input="login" type="password" autocomplete="off" placeholder="粘贴你的访问密钥" value=(&s.text);}
                            (button("login","","key","登录","primary wide",false))
                            p.muted{"云端安装后，在服务器终端运行 sudo campfire key 查看管理员密钥。其他成员请向管理员索取密钥。"}
                        }
                    }
                }
            }
        }@else{
            div.shell{
                (navigation(s))
                div.workspace{
                    (top(s))
                    main.content{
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
            }
            input hidden type="file" id="file" data-input="file" accept=".zip,.json";
            @if !s.modal.is_empty(){(dialogs::dialog(s))}
            @if s.busy{div.busy role="progressbar"{}}
        }
        @if !s.toast.is_empty(){div id="toast" class=(if s.error{"toast bad"}else{"toast"}) role="status"{
            (icon(if s.error{"warn"}else{"check"})) span{(&s.toast)} (tool("dismiss","","x","关闭提示"))
        }}
    }
}
fn graph(s: &Page, idx: usize) -> Markup {
    if s.samples.len() < 2 || !s.status.active {
        return html! {};
    }
    let max = s.samples.iter().map(|p| p[idx]).fold(1f64, f64::max);
    use std::fmt::Write;
    let mut points = String::with_capacity(s.samples.len() * 12);
    for (i, p) in s.samples.iter().enumerate() {
        let _ = write!(
            points,
            "{:.1},{:.1} ",
            100. * i as f64 / (s.samples.len() - 1) as f64,
            29. - p[idx] / max * 24.
        );
    }
    html! {svg class="spark" viewBox="0 0 100 32" fill="none" aria-hidden="true"{polyline points=(points) stroke="currentColor" stroke-width="2"{}}}
}
fn metric(key: &str, name: &str, value: &str, unit: &str, sub: &str, plot: Markup) -> Markup {
    html! {article class=(format!("metric panel {key}")){
        div.row.between{span{(name)}div.metric-icon{(icon(key))}}
        div.meter{strong{(value)} small{(unit)} (plot)}
        p{(sub)}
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
            format!("{yes} / {total} 个分片已确认营火版 {CAMPFIRE_VM_VERSION} JIT")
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
// network details, or the two landscape SVGs. Repaint those on transitions.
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
            node.set_inner_html(&state(|s| performance::card(s).into_string()));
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
    let loaded = live && st.shards.iter().any(|v| v.pid != 0 && v.pss > 0.);
    let cpu_ready = live
        && st
            .shards
            .iter()
            .any(|v| v.pid != 0 && (v.cpu_sampled || v.main > 0.));
    let pss = st.shards.iter().map(|v| v.pss).sum::<f64>();
    let main = st.shards.iter().map(|v| v.main).fold(0., f64::max);
    let total = st.shards.iter().map(|v| v.cpu).sum::<f64>();
    html! {
            (metric("users","在线玩家",&count.to_string(),&format!("/ {}",r.players),if r.pause{"空服自动暂停"}else{"空服保持运行"},html!{}))
            (metric("cpu","最忙主线程",&if cpu_ready{format!("{main:.1}")}else{"—".into()},"%",
                &if cpu_ready{format!("进程合计 {total:.1}%")}else{if r.caves{"取两个世界中较高值".into()}else{"地面模拟主线程".into()}},graph(s,2)))
            (metric("ram","游戏内存 · PSS",&if loaded{format!("{pss:.0}")}else{"—".into()},"MiB",
                &if st.total_mib>0&&live{format!("系统可用 {} MiB",st.free_mib)}else{"按比例分摊共享页 · PSS".into()},graph(s,1)))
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
        section.metrics id="live-metrics"{(metrics(s))}
        (network::card(s))
        button.engine-ribbon type="button" data-act="go" data-id="engine"{
            span.engine-symbol{(icon("cpu"))}
            strong{(r.engine_label()) @if r.engine==GameEngine::StarveJit{small{"v"(&s.summary.package_for(r).version)}}}
            span.ribbon-detail{(component_summary(s)) @if r.engine==GameEngine::StarveJit&&!s.summary.lab {" · "(if live{st.tuning.label()}else{r.tuning.label()})}}
            span.ribbon-action{(if s.locked(){"引擎详情"}else{"切换引擎"})(icon("right"))}
        }
        @if !s.summary.lab{
            section id="live-performance" data-stamp=(performance::stamp(st)){(performance::card(s))}
        }
        div.section-row{h2{"世界状态"} (button("go","world","tune","世界设置","quiet small",false))}
        section.worlds{
            @for i in 0..2{
                @let off=i==1&&!r.caves;
                @let a=st.shards.get(i);
                @let w=&r.world[i];
                @let k=if off{"closed"}else if let Some(sh)=a{if sh.state=="ready"&&sh.paused{"paused"}else{sh.state.as_str()}}else{"stopped"};
                @let ready=matches!(k,"ready"|"paused");
                article class=(if off{"panel scene disabled"}else{"panel scene"}){
                    div.banner{
                        (landscape(i==1))
                        div.map-title{div.map-icon{(icon(if i==0{"tree"}else{"cave"}))}strong{(world(i))}span{(WORLDS[i])}}
                        (badge(k))
                    }
                    div.map-body{
                        div.map-stats id=(format!("live-world-{i}")){(world_stats(s,i))}
                        @if !off {
                            @let (tone,status)=engine_detail(s,i);
                            div class=(format!("shard-engine {tone}")){
                                span{(icon("cpu")) (if !live {r.engine_label()} else {status})}
                                @if let Some(p)=a.filter(|p|p.pid!=0) { small{"PID "(p.pid)} }
                                @else {small{"待启动"}}
                            }
                        }
                        div.row.between.map-actions{
                            span{(if off{"未启用洞穴".into()}else if let Some(d)=a.and_then(|p|p.days){format!("第 {d} 天")}else if w.level.is_some(){"自定义世界".into()}else{settings::preset_name(&w.preset).into()})}
                            div.row{
                                @if i==1&&s.control()&&live&&!off&&matches!(st.phase.as_str(),"running"|"partial"){
                                    @if ready{(button("stop-shard","","stop","关闭洞穴","quiet small",false))}
                                    @else if k=="stopped"||k=="failed"{(button("start-shard","","play","启动洞穴","quiet small",false))}
                                }
                                (button("world",&i.to_string(),"",if off{"去启用"}else{"查看设置"},"link small",false)) (icon("right"))
                            }
                        }
                    }
                }
            }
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
                            div.row.between{span{(&p.name)}small{(if p.world=="Master"{"地面"}else{"洞穴"})}}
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
                    div.list-entry{
                        div.list-key{span.tint{(icon("room"))}div{strong{(&r.name)} p{"Cluster_"(r.id)" · "(mode(&r.mode))" · "(r.players)" 人 · "(if r.caves{"地面与洞穴"}else{"仅地面"})}}}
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
    html! {
        article.panel.logcard{
            div.panel-title{
                (tabset("log-shard",&["地面","洞穴"],s.log_shard))
                small.muted{(if s.active(){"约 3 秒刷新 · 最近 28 行"}else{"上一次运行 · 最后 28 行"})}
            }
            div id="log" class="terminal"{
                @if let Some(sh)=selected.filter(|sh|!sh.logs.is_empty()){
                    @for l in sh.logs.iter(){
                        div class=(if l.contains("ERROR")||l.contains("Error"){"log-err"}else if l.contains("[StarveJIT"){"log-rust"}else{""}){(l)}
                    }
                }@else{"等待服务端输出…"}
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
