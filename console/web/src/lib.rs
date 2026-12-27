//! Campfire WebAssembly application. All views, validation, requests and interactions are Rust.
mod art;
mod edit;
mod views;
mod world_icons;
use camp_core::*;
use serde::{de::DeserializeOwned, Serialize};
use serde_json::Value;
use std::cell::RefCell;
use wasm_bindgen::{prelude::*, JsCast};
use wasm_bindgen_futures::{spawn_local, JsFuture};
use web_sys::{Document, Element, Event, HtmlInputElement, Request, RequestInit, Response, Window};

// Draft an extra scalar without ever evaluating a mod's Lua in the panel.
struct Parameter {
    source: Option<String>,
    key: String,
    kind: String,
    value: String,
}
#[derive(Default)]
pub(crate) struct Page {
    key: String,
    auth: bool,
    loading: bool,
    panel_switch: bool,
    download_profile: String,
    summary: Summary,
    icons: world_icons::Icons,
    room: Room,
    route: String,
    tab: usize,
    world: usize,
    world_group: usize,
    world_search: String,
    world_custom: bool,
    dirty: bool,
    creating: bool,
    busy: bool,
    polling: bool,
    last_poll: f64,
    network_open: bool,
    sockets: Vec<SocketCheck>,
    checked_at: u64,
    unavailable: bool,
    drawer: bool,
    status: Status,
    cpu_samples: Vec<f64>,
    pss_samples: Vec<f64>,
    modal: String,
    action: String,
    selection: String,
    aux: String,
    title: String,
    text: String,
    role: String,
    shop_open: bool,
    shop_term: String,
    shop_sort: String,
    shop_page: Option<WorkshopPage>,
    shop_last_term: String,
    shop_pending: bool,
    shop_message: String,
    option_search: String,
    option_group: String,
    option_page: usize,
    configured_only: bool,
    mod_search: String,
    mod_filter: usize,
    mod_marks: Option<std::collections::BTreeSet<String>>,
    mod_page: usize,
    mod_compact: bool,
    mod_order: u8,
    quality_tab: usize,
    log_filter: usize,
    mod_id: String,
    mod_name: String,
    mod_body: String,
    options: Vec<ModOption>,
    mod_advanced: bool,
    parameter: Option<Parameter>,
    options_state: String,
    preview: String,
    log_shard: usize,
    show_archived: bool,
    keys: Vec<MemberKey>,
    group: Vec<u32>,
    toast: String,
    error: bool,
    notice: u32,
    serial: u64,
}
impl Page {
    fn owner(&self) -> bool {
        self.summary.role == "owner"
    }
    fn control(&self) -> bool {
        self.summary.role != "viewer"
    }
    fn active(&self) -> bool {
        self.status.active || self.summary.active.contains(&self.room.id)
    }
    fn locked(&self) -> bool {
        !self.owner() || self.active()
    }
    fn choose(&mut self, id: u32) {
        let r = self
            .summary
            .rooms
            .iter()
            .find(|r| r.id == id)
            .or_else(|| self.summary.rooms.first())
            .cloned()
            .unwrap_or_else(|| Room::new(0));
        let new = r.id;
        self.network_open = false;
        self.sockets.clear();
        self.checked_at = 0;
        self.last_poll = 0.;
        if new != self.status.room {
            self.shop_open = false;
            self.mod_search.clear();
            self.mod_filter = 0;
            self.mod_page = 0;
            self.status = Status::stopped(new);
            self.clear_samples();
        }
        self.room = r;
        self.world = 0;
        self.mod_marks = None;
        self.world_group = 0;
        self.world_search.clear();
        self.world_custom = false;
        self.tab = 0;
        self.creating = false;
        self.dirty = false;
        self.drawer = false;
        self.clear_dialog();
        self.serial += 1;
        if self.room.id == 0 && self.route != "updates" {
            self.route = "rooms".into();
        }
    }
    fn clear_dialog(&mut self) {
        self.modal.clear();
        self.text.clear();
        self.title.clear();
        self.role.clear();
        self.action.clear();
        self.options = Vec::new();
        self.option_search.clear();
        self.option_group.clear();
        self.option_page = 0;
        self.configured_only = false;
        self.mod_advanced = false;
        self.parameter = None;
        self.options_state.clear();
        self.mod_id.clear();
        self.mod_name.clear();
        self.mod_body = String::new();
        self.selection.clear();
        self.aux.clear();
        self.preview = String::new();
        self.group.clear();
    }
    fn clear_samples(&mut self) {
        self.cpu_samples.clear();
        self.pss_samples.clear();
    }
    fn ingest(&mut self, mut v: Status) {
        if v.performance.is_none()
            && v.performance_revision != 0
            && self.status.room == v.room
            && self.status.performance_revision == v.performance_revision
        {
            v.performance = self.status.performance.clone();
        }
        if !v.active
            || !self.status.active
            || self.status.room != v.room
            || self.status.uptime > v.uptime
            || self
                .status
                .shards
                .iter()
                .map(|sh| sh.pid)
                .ne(v.shards.iter().map(|sh| sh.pid))
        {
            self.sockets.clear();
            self.clear_samples();
            self.checked_at = 0;
        }
        if v.active {
            self.mod_marks = None;
            if !self.summary.active.contains(&v.room) {
                self.summary.active.push(v.room)
            }
            let readings = Readings::from_status(&v);
            record_sample(&mut self.cpu_samples, readings.main);
            record_sample(&mut self.pss_samples, readings.pss);
        } else {
            self.summary.active.retain(|id| *id != v.room);
        }
        self.status = v
    }
}
// Per-metric windows must break on gaps. In particular, during startup
// process memory can be available before the first CPU interval.
fn record_sample(series: &mut Vec<f64>, value: Option<f64>) {
    if let Some(n) = value {
        series.push(n);
        if series.len() > 40 {
            series.remove(0);
        }
    } else {
        series.clear();
    }
}
#[derive(Default)]
struct Readings {
    main: Option<f64>,
    pss: Option<f64>,
    total_cpu: f64,
}
impl Readings {
    fn from_status(status: &Status) -> Self {
        let mut result = Self::default();
        if status.active {
            for sh in status.shards.iter().filter(|sh| sh.pid != 0) {
                result.total_cpu += sh.cpu;
                if sh.pss > 0. {
                    *result.pss.get_or_insert(0.) += sh.pss;
                }
                if sh.cpu_sampled || sh.main > 0. {
                    result.main = Some(result.main.unwrap_or(0.).max(sh.main));
                }
            }
        }
        result
    }
}
thread_local! {static STATE:RefCell<Page>=RefCell::new(Page{route:"overview".into(),room:Room::new(0),..Default::default()});}
fn state<R>(f: impl FnOnce(&mut Page) -> R) -> R {
    STATE.with(|s| f(&mut s.borrow_mut()))
}
fn win() -> Window {
    web_sys::window().unwrap()
}
fn doc() -> Document {
    win().document().unwrap()
}
fn local(k: &str) -> String {
    win()
        .session_storage()
        .ok()
        .flatten()
        .and_then(|s| s.get_item(k).ok())
        .flatten()
        .unwrap_or_default()
}
fn remember(k: &str, value: &str) {
    if let Ok(Some(store)) = win().session_storage() {
        let _ = if value.is_empty() {
            store.remove_item(k)
        } else {
            store.set_item(k, value)
        };
    }
}
fn freeze_fields(d: &Document) {
    if let Ok(all) =
        d.query_selector_all("fieldset.frozen :is(input:not([data-input=world_search]):not([data-input=mod_search]):not([data-input=shop_term]),select:not([data-input=shop_sort]):not([data-input=mod_order]),textarea,button:not(.tabs button):not([data-act=world-group]):not([data-act=world-custom]):not([data-act=world-clear]):not([data-act=mod-filter]):not([data-act=mod-view]):not([data-act=mod-page]):not([data-act^=shop-]))")
    {
        for n in 0..all.length() {
            if let Some(el) = all.item(n).and_then(|v| v.dyn_into::<Element>().ok()) {
                let _ = el.set_attribute("disabled", "");
            }
        }
    }
}
fn focus_element(selector: &str) {
    if let Ok(Some(el)) = doc().query_selector(selector) {
        if let Some(e) = el.dyn_ref::<web_sys::HtmlElement>() {
            let _ = e.focus();
        }
    }
}

fn cycle_controls(selector: &str, backward: bool) {
    let d = doc();
    let Ok(nodes) = d.query_selector_all(selector) else {
        return;
    };
    let inputs: Vec<_> = (0..nodes.length())
        .filter_map(|i| nodes.item(i)?.dyn_into::<web_sys::HtmlElement>().ok())
        .filter(|el| el.offset_width() > 0 && el.offset_height() > 0)
        .collect();
    let len = inputs.len();
    if len == 0 {
        return;
    }
    let active = d.active_element();
    let index = inputs
        .iter()
        .position(|el| Some(el.as_ref() as &Element) == active.as_ref());
    let next = match index {
        Some(i) if backward && i > 0 => i - 1,
        Some(i) if !backward && i + 1 < len => i + 1,
        _ if backward => len - 1,
        _ => 0,
    };
    if index != Some(next) {
        let _ = inputs[next].focus();
    }
}
fn draw() {
    let d = doc();
    let previous = d
        .active_element()
        .and_then(|el| el.get_attribute("data-input"));
    let old_log = d.get_element_by_id("log").map(|el| {
        (
            el.scroll_top(),
            el.scroll_height() - el.scroll_top() - el.client_height() < 25,
        )
    });
    let old_scroll = d.get_element_by_id("dialog-body").map(|x| x.scroll_top());
    let html = state(|s| views::page(s).into_string());
    if let Some(root) = d.get_element_by_id("app") {
        root.set_inner_html(&html)
    }
    freeze_fields(&d);
    world_icons::update();
    if let Some(log) = d.get_element_by_id("log") {
        if let Some((at, false)) = old_log {
            log.set_scroll_top(at)
        } else {
            log.set_scroll_top(log.scroll_height());
        }
    }
    if let (Some(el), Some(at)) = (d.get_element_by_id("dialog-body"), old_scroll) {
        el.set_scroll_top(at)
    }
    if state(|s| s.modal == "jump") {
        focus_element("[data-input=jump]");
        return;
    }
    let overlay = state(|s| !s.modal.is_empty());
    if let Some(f) = previous.filter(|n| {
        n.chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    }) {
        let selector = if overlay { ".dialog " } else { "" };
        focus_element(&format!(r#"{selector}[data-input="{f}"]"#));
    }
    if overlay
        && !d
            .active_element()
            .is_some_and(|e| e.closest(".dialog").ok().flatten().is_some())
    {
        focus_element(".dialog-head button");
    } else if state(|s| s.drawer) {
        focus_element(".rail .nav.selected");
    }
}
fn toast(msg: impl Into<String>, bad: bool) {
    let n = state(|s| {
        s.toast = msg.into();
        s.error = bad;
        s.notice += 1;
        s.notice
    });
    draw();
    let later = Closure::once_into_js(move || {
        if state(|s| {
            if s.notice == n {
                s.toast.clear();
                true
            } else {
                false
            }
        }) {
            if let Some(el) = doc().get_element_by_id("toast") {
                el.remove()
            }
        }
    });
    let _ = win().set_timeout_with_callback_and_timeout_and_arguments_0(
        later.unchecked_ref(),
        if bad { 6500 } else { 3400 },
    );
}
fn fail(msg: String) {
    state(|s| {
        s.busy = false;
        s.loading = false
    });
    toast(msg, true)
}
fn login_reset() {
    remember("camp-return", "");
    remember("camp-key", "");
    remember("camp-room", "");
    state(|s| {
        let serial = s.serial + 1;
        *s = Page {
            serial,
            route: "overview".into(),
            room: Room::new(0),
            ..Default::default()
        };
    });
}
type Web<T> = Result<T, String>;
fn js_err(err: JsValue) -> String {
    err.as_string()
        .unwrap_or_else(|| "暂时无法连接营火管理台，请检查服务状态".into())
}
async fn request(path: &str, body: Option<JsValue>) -> Web<Response> {
    let init = RequestInit::new();
    init.set_method(if body.is_some() { "POST" } else { "GET" });
    if let Some(v) = &body {
        init.set_body(v)
    }
    let r = Request::new_with_str_and_init(&format!("/api/{path}"), &init).map_err(js_err)?;
    r.headers()
        .set("X-Camp-Key", &state(|s| s.key.clone()))
        .map_err(js_err)?;
    if body.as_ref().is_some_and(JsValue::is_string) {
        r.headers()
            .set("Content-Type", "application/json")
            .map_err(js_err)?;
    }
    let res: Response = JsFuture::from(win().fetch_with_request(&r))
        .await
        .map_err(js_err)?
        .dyn_into()
        .map_err(js_err)?;
    if res.status() == 401 {
        login_reset();
    }
    if !res.ok() {
        let msg = response_text(&res).await?;
        return Err(if msg.is_empty() {
            format!("请求被拒绝 · {}", res.status())
        } else {
            msg.chars().take(220).collect()
        });
    }
    Ok(res)
}
async fn response_text(res: &Response) -> Web<String> {
    JsFuture::from(res.text().map_err(js_err)?)
        .await
        .map_err(js_err)?
        .as_string()
        .ok_or("无法读取响应".into())
}
async fn decode<T: DeserializeOwned>(res: Response) -> Web<T> {
    let text = response_text(&res).await?;
    serde_json::from_str(&text).map_err(|_| "管理台返回了无法识别的数据".into())
}
async fn read<T: DeserializeOwned>(path: &str) -> Web<T> {
    decode(request(path, None).await?).await
}
async fn send<T: DeserializeOwned>(path: &str, v: &impl Serialize) -> Web<T> {
    let json = serde_json::to_string(v).map_err(|_| "无法编码房间数据")?;
    decode(request(path, Some(json.into())).await?).await
}
// Only the log viewer needs the two log tails. Old clients can still use
// the unqualified endpoint to receive the original full status.
async fn update(id: u32, serial: u64) -> Web<bool> {
    if id == 0 {
        return Ok(false);
    }
    let logs = state(|s| s.route == "logs");
    let suffix = if logs {
        String::new()
    } else {
        let rev = state(|s| {
            if s.status.room == id && s.status.performance.is_some() {
                s.status.performance_revision
            } else {
                0
            }
        });
        format!("?view=live&seen={rev}")
    };
    let st: Status = read(&format!("status/{id}{suffix}")).await?;
    Ok(state(|s| {
        if s.serial == serial && s.room.id == id && (logs || s.route != "logs") {
            let metrics_only =
                s.route == "overview" && !s.unavailable && views::same_overview(&s.status, &st);
            s.ingest(st);
            return metrics_only;
        }
        false
    }))
}
async fn reload(id: u32, route: &str) -> Web<()> {
    let summary: Summary = read(&format!("state?focus={id}")).await?;
    let (id, seq) = state(|s| {
        s.auth = true;
        s.loading = false;
        s.summary = summary;
        s.route = if route == "overview" && !s.summary.ready && s.owner() && !s.summary.lab {
            "updates".into()
        } else {
            route.into()
        };
        s.choose(id);
        s.unavailable = false;
        remember("camp-key", &s.key);
        remember("camp-room", &s.room.id.to_string());
        (s.room.id, s.serial)
    });
    update(id, seq).await?;
    Ok(())
}
fn login(key: String) {
    if key.trim().is_empty() {
        toast("请填写管理密钥", true);
        return;
    }
    state(|s| {
        s.loading = true;
        s.key = key.trim().into();
        s.toast.clear()
    });
    draw();
    spawn_local(async move {
        let id = local("camp-room").parse().unwrap_or(0);
        let returning = local("camp-return") == "updates";
        match reload(id, if returning { "updates" } else { "overview" }).await {
            Ok(_) => {
                let switching = state(|s| {
                    let j = &s.summary.maintenance;
                    s.panel_switch = s.owner()
                        && (!j.panel.pending.is_empty()
                            || (j.busy
                                && matches!(j.op.as_str(), "panel-update" | "panel-rollback")));
                    if s.panel_switch {
                        s.route = "updates".into();
                    }
                    s.panel_switch
                });
                if !switching {
                    remember("camp-return", "");
                }
                draw()
            }
            Err(e) => fail(e),
        }
    })
}
fn task(f: impl std::future::Future<Output = Web<String>> + 'static) {
    if state(|s| {
        if s.busy {
            true
        } else {
            s.busy = true;
            s.toast.clear();
            false
        }
    }) {
        return;
    }
    draw();
    spawn_local(async move {
        let r = f.await;
        state(|s| s.busy = false);
        match r {
            Ok(msg) if msg.is_empty() => draw(),
            Ok(msg) => toast(msg, false),
            Err(e) => fail(e),
        }
    });
}
fn refresh() {
    let (id, route) = state(|s| (s.room.id, s.route.clone()));
    task(async move {
        reload(id, &route).await?;
        if route == "access" {
            load_keys().await?
        }
        Ok("已刷新".into())
    })
}
async fn load_keys() -> Web<()> {
    let keys: Vec<MemberKey> = read("keys").await?;
    state(|s| s.keys = keys);
    Ok(())
}
fn execute(id: u32, act: Action) {
    let route = state(|s| s.route.clone());
    task(async move {
        let res: Value = send(&format!("action/{id}"), &act).await?;
        let target = res["id"].as_u64().unwrap_or(id as u64) as u32;
        let next = match act.op.as_str() {
            "archive" | "unarchive" => "rooms",
            "restore" | "clone" => "settings",
            _ => &route,
        };
        if matches!(
            act.op.as_str(),
            "players" | "save" | "announce" | "kick" | "stop-shard" | "start-shard"
        ) && state(|s| s.room.id == target)
        {
            let seq = state(|s| s.serial);
            update(target, seq).await?;
        } else {
            reload(target, next).await?;
        }
        if act.op == "unarchive" {
            state(|s| s.show_archived = false)
        }
        Ok(res["message"].as_str().unwrap_or("已提交操作").to_string())
    })
}
fn save() {
    save_room(false)
}
fn save_room(start: bool) {
    let (r, route) = state(|s| (s.room.clone(), s.route.clone()));
    if let Err(e) = validate_room(&r) {
        toast(e, true);
        return;
    }
    task(async move {
        let saved: Room = send("save", &r).await?;
        if start {
            // Start with the exact revision we just wrote. A concurrent edit
            // must not silently start somebody else's configuration.
            let mut action = Action::named("start");
            action.text = saved.revision.to_string();
            let started: Web<Value> = send(&format!("action/{}", saved.id), &action).await;
            reload(saved.id, "overview")
                .await
                .map_err(|e| format!("配置已保存，请刷新确认房间状态 · {e}"))?;
            started.map_err(|e| format!("配置已保存，未能确认启动 · {e}"))?;
            return Ok("配置已保存，正在启动房间".into());
        }
        let next = if r.id == 0 { "overview" } else { &route };
        let (tab, world) = state(|s| (s.tab, s.world));
        reload(saved.id, next).await?;
        if r.id != 0 {
            state(|s| {
                s.tab = tab;
                s.world = world;
            })
        }
        Ok(if r.id == 0 {
            "房间已创建"
        } else {
            "配置已保存，房间仍处于停止状态"
        }
        .into())
    })
}
fn download(private: bool) {
    let id = state(|s| s.room.id);
    task(async move {
        let kind = if private { "private" } else { "clean" };
        let res = request(&format!("export/{id}/{kind}"), Some("{}".into())).await?;
        let blob: web_sys::Blob = JsFuture::from(res.blob().map_err(js_err)?)
            .await
            .map_err(js_err)?
            .dyn_into()
            .map_err(js_err)?;
        let url = web_sys::Url::create_object_url_with_blob(&blob).map_err(js_err)?;
        let a: web_sys::HtmlAnchorElement = doc()
            .create_element("a")
            .map_err(js_err)?
            .dyn_into()
            .map_err(|_| "浏览器不支持下载")?;
        a.set_href(&url);
        a.set_download(&format!("Cluster_{id}-{kind}.zip"));
        a.click();
        let later = Closure::once_into_js(move || {
            let _ = web_sys::Url::revoke_object_url(&url);
        });
        let _ = win()
            .set_timeout_with_callback_and_timeout_and_arguments_0(later.unchecked_ref(), 30000);
        state(|s| s.clear_dialog());
        Ok("已生成房间配置包".into())
    })
}
fn upload(file: web_sys::File) {
    if file.size() > 5. * 1024. * 1024. {
        toast("配置包请控制在 5 MiB 以内，不要包含存档和模组文件", true);
        return;
    }
    task(async move {
        let room: Room = decode(request("import", Some(file.into())).await?).await?;
        reload(room.id, "settings").await?;
        Ok("已导入为新房间，启动前请核对端口和模组".into())
    });
}
// Poll the lightweight owner endpoint while the service is being replaced.
// The old UI stays usable through brief network failures, then reloads the
// matching WebAssembly client exactly once, with the same session key.
async fn reconnect_panel(id: u32) {
    match read::<Maintenance>("maintenance").await {
        Ok(job) => {
            if !state(|s| s.auth && s.panel_switch) {
                return;
            }
            let finished = !job.busy && job.panel.pending.is_empty();
            if finished
                && !job.panel.running.is_empty()
                && state(|s| s.summary.version != job.panel.running)
            {
                remember("camp-return", "updates");
                let _ = win().location().reload();
                return;
            }
            state(|s| {
                let old = &mut s.summary.maintenance;
                old.stage = job.stage;
                old.op = job.op;
                old.failed = job.failed;
                old.entries = job.entries;
                old.cancellable = job.cancellable;
                old.busy = job.busy;
                old.panel = job.panel;
                s.unavailable = false;
                s.panel_switch = !finished;
            });
            if finished {
                remember("camp-return", "");
                let _ = reload(id, "updates").await;
            }
        }
        Err(_) => state(|s| s.unavailable = true),
    }
    state(|s| s.polling = false);
    draw()
}
fn inspect_network() {
    let (id, serial) = state(|s| (s.room.id, s.serial));
    task(async move {
        update(id, serial).await?;
        let checks: Vec<SocketCheck> = read(&format!("sockets/{id}")).await?;
        state(|s| {
            if s.room.id == id && s.serial == serial {
                s.sockets = checks;
                s.network_open = true;
                s.checked_at = (js_sys::Date::now() / 1000.) as u64;
            }
        });
        Ok(String::new())
    });
}
fn poll() {
    if doc().hidden() {
        return;
    }
    let run = state(|s| {
        if s.polling
            || s.busy
            || !s.auth
            || (s.room.id == 0 && s.route != "updates")
            || s.creating
            || s.dirty
            || !s.modal.is_empty()
            || !matches!(
                s.route.as_str(),
                "overview"
                    | "engine"
                    | "logs"
                    | "players"
                    | "rooms"
                    | "backup"
                    | "updates"
                    | "mods"
            )
        {
            return None;
        }
        // The foreground timer runs every 3.2 s. Jobs and transitions keep
        // full cadence, idle rooms and static pages skip redundant requests.
        let now = js_sys::Date::now();
        let interval = if s.panel_switch
            || s.unavailable
            || s.summary.maintenance.busy
            || matches!(s.status.phase.as_str(), "starting" | "stopping")
            || s.route == "logs"
        {
            0.
        } else if !s.active() && s.route != "updates" {
            15000.
        } else if !matches!(s.route.as_str(), "overview" | "players" | "updates")
            || (s.active()
                && s.status
                    .shards
                    .iter()
                    .filter(|a| a.pid != 0)
                    .all(|a| a.paused && a.players.is_empty()))
        {
            9000.
        } else {
            0.
        };
        if now >= s.last_poll && now - s.last_poll < interval {
            return None;
        }
        s.last_poll = now;
        s.polling = true;
        Some((s.room.id, s.serial, s.active()))
    });
    if let Some((id, seq, prev)) = run {
        spawn_local(async move {
            if state(|s| s.panel_switch) {
                reconnect_panel(id).await;
                return;
            }
            let res = update(id, seq).await;
            let mut refresh_jobs = false;
            let mut job_changed = false;
            let should_poll = state(|s| {
                s.owner()
                    && (s.route == "updates"
                        || s.summary.maintenance.busy
                        || s.status.phase == "starting")
            });
            if should_poll && res.is_ok() {
                if let Ok(job) = read::<Maintenance>("maintenance").await {
                    state(|s| {
                        if s.serial != seq || s.busy || s.dirty {
                            return;
                        }
                        let old = &mut s.summary.maintenance;
                        job_changed = old.item != job.item
                            || old.op != job.op
                            || old.busy != job.busy
                            || old.stage != job.stage
                            || old.steam_progress != job.steam_progress
                            || old.steam_mode != job.steam_mode
                            || old.cancellable != job.cancellable
                            || old.release != job.release
                            || old.panel != job.panel;
                        refresh_jobs = job_changed && !job.busy;
                        if job_changed {
                            old.busy = job.busy;
                            old.item = job.item;
                            old.op = job.op;
                            old.room = job.room;
                            old.cancellable = job.cancellable;
                            old.release = job.release;
                            old.panel = job.panel;
                            old.entries = job.entries;
                            old.failed = job.failed;
                            old.steam_mode = job.steam_mode;
                            old.steam_progress = job.steam_progress;
                            old.stage = job.stage;
                        }
                    });
                }
            }
            let reload_summary = state(|s| {
                s.auth
                    && s.serial == seq
                    && (refresh_jobs || prev != s.active())
                    && !s.dirty
                    && !s.busy
            });
            if reload_summary {
                if let Ok(summary) = read::<Summary>(&format!("state?focus={id}")).await {
                    state(|s| {
                        if s.serial == seq && !s.dirty {
                            if let Some(saved) = summary
                                .rooms
                                .iter()
                                .find(|r| r.id == id && r.revision != s.room.revision)
                            {
                                if s.modal.is_empty() {
                                    s.room = saved.clone();
                                }
                            }
                            s.summary = summary;
                        }
                    });
                }
            }
            let paint = state(|s| {
                s.polling = false;
                if s.serial != seq || s.busy || s.dirty || !s.modal.is_empty() {
                    return !s.auth;
                }
                let changed = s.unavailable != res.is_err();
                s.unavailable = res.is_err();
                ((matches!(s.route.as_str(), "overview" | "logs" | "engine" | "players")
                    && (prev || s.active()))
                    || (prev != s.active())
                    || changed
                    || job_changed)
                    && !s.drawer
            });
            if paint
                && (job_changed
                    || !doc().active_element().is_some_and(|el| {
                        matches!(el.tag_name().as_str(), "INPUT" | "TEXTAREA" | "SELECT")
                    }))
            {
                if !(matches!(res, Ok(true))
                    && !job_changed
                    && !reload_summary
                    && state(|s| s.route == "overview")
                    && views::patch_metrics())
                {
                    draw()
                }
            }
        });
    }
}
// Replacing the form can dispatch a nested change event for the field
// losing focus. Callbacks hold no mutable captures and can be re-entered.
fn listener(name: &str, handler: impl Fn(Event) + 'static) -> Web<()> {
    listen(name, false, handler)
}
fn listen(name: &str, capture: bool, handler: impl Fn(Event) + 'static) -> Web<()> {
    let cb = Closure::wrap(Box::new(handler) as Box<dyn Fn(Event)>);
    doc()
        .add_event_listener_with_callback_and_bool(name, cb.as_ref().unchecked_ref(), capture)
        .map_err(js_err)?;
    cb.forget();
    Ok(())
}
#[wasm_bindgen(start)]
pub fn start() -> Result<(), JsValue> {
    if let Ok(Some(storage)) = win().local_storage() {
        let compact = storage.get_item("campfire-mod-view").ok().flatten();
        state(|s| s.mod_compact = compact.as_deref() == Some("list"));
    }
    let hash = win().location().hash().unwrap_or_default();
    let key = if hash.len() > 1 {
        let _ = win()
            .history()?
            .replace_state_with_url(&JsValue::NULL, "", Some("/"));
        hash[1..].to_owned()
    } else {
        local("camp-key")
    };
    listen("error", true, views::workshop::image_error)?;
    listener("click", |e| {
        let Some(t) = e.target().and_then(|v| v.dyn_into::<Element>().ok()) else {
            return;
        };
        let Some(b) = t.closest("[data-act]").ok().flatten() else {
            return;
        };
        if b.has_attribute("disabled") || b.closest("fieldset[disabled]").ok().flatten().is_some() {
            return;
        }
        let value = b.get_attribute("data-id").unwrap_or_default();
        if let Some(act) = b.get_attribute("data-act") {
            e.prevent_default();
            edit::click(&act, &value);
        }
    })?;
    listener("input", edit::input)?;
    listener("change", edit::change)?;
    listener("keydown", |event| {
        let Some(e) = event.dyn_ref::<web_sys::KeyboardEvent>() else {
            return;
        };
        if e.key() == "Enter"
            && !e.is_composing()
            && e.target()
                .and_then(|v| v.dyn_into::<Element>().ok())
                .and_then(|el| el.get_attribute("data-input"))
                .as_deref()
                == Some("shop_term")
        {
            e.prevent_default();
            edit::click("shop-search", "1");
            return;
        }
        if e.is_composing() {
            return;
        }
        if (e.ctrl_key() || e.meta_key())
            && e.key().eq_ignore_ascii_case("k")
            && state(|s| s.auth && s.modal.is_empty() && !s.panel_switch && !s.busy)
        {
            e.prevent_default();
            edit::click("jump", "");
            return;
        }
        if e.key() == "Tab" && state(|s| !s.modal.is_empty() || s.drawer) {
            let controls = if state(|s| !s.modal.is_empty()) {
                ".dialog :is(input,select,textarea,button,a[href]):not(:disabled):not([tabindex='-1'])"
            } else if doc()
                .query_selector(".scrim")
                .ok()
                .flatten()
                .is_some_and(|el| el.client_width() > 0)
            {
                ".rail button:not(:disabled)"
            } else {
                // A resize can turn the mobile drawer into a permanently visible sidebar.
                return;
            };
            e.prevent_default();
            cycle_controls(controls, e.shift_key());
            return;
        }
        if state(|s| s.modal == "jump") {
            if matches!(e.key().as_str(), "ArrowUp" | "ArrowDown") {
                e.prevent_default();
                cycle_controls(".jump-item", e.key() == "ArrowUp");
                return;
            }
            if e.key() == "Enter"
                && doc()
                    .active_element()
                    .is_some_and(|el| el.get_attribute("data-input").as_deref() == Some("jump"))
            {
                e.prevent_default();
                if let Ok(Some(button)) = doc().query_selector(".jump-item") {
                    if let Some(id) = button.get_attribute("data-id") {
                        edit::click("go", &id)
                    }
                }
                return;
            }
        }
        if e.key() == "Escape" && state(|s| !s.modal.is_empty() || s.drawer) {
            e.prevent_default();
            edit::click("close", "");
            return;
        }
        if e.key() == "Enter"
            && !state(|s| s.auth || s.loading)
            && doc()
                .active_element()
                .is_some_and(|el| el.get_attribute("data-input").as_deref() == Some("login"))
        {
            e.prevent_default();
            edit::click("login", "");
        }
        if (e.ctrl_key() || e.meta_key())
            && e.key() == "s"
            && state(|s| s.dirty && !s.busy && s.modal.is_empty())
        {
            e.prevent_default();
            save()
        }
    })?;
    listener("visibilitychange", |_| {
        if !doc().hidden() {
            state(|s| s.last_poll = 0.);
            poll()
        }
    })?;
    let timer = Closure::wrap(Box::new(poll) as Box<dyn FnMut()>);
    win().set_interval_with_callback_and_timeout_and_arguments_0(
        timer.as_ref().unchecked_ref(),
        3200,
    )?;
    timer.forget();
    if key.is_empty() {
        draw()
    } else {
        login(key)
    }
    Ok(())
}
