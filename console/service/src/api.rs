//! A local-only HTTP API. UI and direct clients use the same role and room checks.
use crate::{storage, Any, Server};
use axum::{
    body::Bytes,
    extract::{DefaultBodyLimit, Path, Query, State},
    http::{header, HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use camp_core::*;
use serde::Serialize;
use serde_json::json;
use std::{
    fs,
    sync::{atomic::Ordering, Arc},
};
type App = Arc<Server>;
type Http = Result<Response, (StatusCode, String)>;
fn bad(e: impl std::fmt::Display) -> (StatusCode, String) {
    (StatusCode::BAD_REQUEST, e.to_string())
}
fn denied() -> (StatusCode, String) {
    (StatusCode::FORBIDDEN, "当前密钥无权执行此操作".to_owned())
}
pub(super) fn access(s: &Server, h: &HeaderMap) -> Result<MemberKey, (StatusCode, String)> {
    let Some(key) = h
        .get("X-Camp-Key")
        .and_then(|v| v.to_str().ok())
        .filter(|s| s.len() == 48 && s.bytes().all(|b| b.is_ascii_hexdigit()))
    else {
        return Err((StatusCode::UNAUTHORIZED, "请使用管理密钥登录".into()));
    };
    if key == s.key {
        return Ok(MemberKey {
            name: "服务器管理员".into(),
            role: "owner".into(),
            id: "owner".into(),
            rooms: vec![],
        });
    }
    if let Some((_, who)) = s
        .accounts
        .lock()
        .unwrap()
        .iter()
        .find(|(token, _)| token == key)
    {
        return Ok(who.clone());
    }
    Err((StatusCode::UNAUTHORIZED, "管理密钥无效或已撤销".into()))
}
fn owner(s: &Server, h: &HeaderMap) -> Result<(), (StatusCode, String)> {
    if access(s, h)?.role != "owner" {
        return Err(denied());
    }
    Ok(())
}
fn scoped(user: &MemberKey, id: u32) -> bool {
    user.role == "owner" || user.rooms.contains(&id)
}
fn data<T: Serialize>(res: Any<T>) -> Http {
    Ok(Json(res.map_err(bad)?).into_response())
}
async fn write<T: Serialize + Send + 'static>(
    s: App,
    f: impl FnOnce(&Server) -> Any<T> + Send + 'static,
) -> Http {
    if s.shutting_down.load(Ordering::SeqCst) {
        return Err(bad("服务正在关闭"));
    }
    let v = tokio::task::spawn_blocking(move || {
        let _lease = s.write_lock.lock().unwrap();
        if s.shutting_down.load(Ordering::SeqCst) {
            return Err("管理台正在关闭".into());
        }
        #[cfg(target_os = "linux")]
        if s.dir.jobs.panel_busy()
            || (crate::panel_boot::managed() && crate::panel_boot::in_trial()?)
        {
            return Err("管理面板正在切换版本，请稍后重试".into());
        }
        f(&s)
    })
    .await
    .map_err(bad)?;
    data(v)
}
#[derive(serde::Deserialize)]
struct StateQuery {
    focus: Option<u32>,
}
async fn state(State(s): State<App>, Query(query): Query<StateQuery>, h: HeaderMap) -> Http {
    let user = access(&s, &h)?;
    tokio::task::spawn_blocking(move || summary(&s, user, query.focus))
        .await
        .map_err(bad)?
}
fn summary(s: &Server, user: MemberKey, focus: Option<u32>) -> Http {
    let p = &s.dir;
    let visible = |id| scoped(&user, id);
    let (rows, room_index) = if focus.is_some() {
        p.focused(focus, visible, false).map_err(bad)?
    } else {
        (p.list_scoped(false, visible).map_err(bad)?, vec![])
    };
    let (archived, archive_index) = if user.role != "owner" {
        (vec![], vec![])
    } else if focus.is_some() {
        p.focused(None, visible, true).map_err(bad)?
    } else {
        (p.list(true).map_err(bad)?, vec![])
    };
    let mut backups = std::collections::BTreeMap::new();
    if user.role == "owner" {
        for r in &rows {
            backups.insert(r.id, p.backups(r.id).map_err(bad)?);
        }
    }
    let has_session = rows
        .iter()
        .filter(|r| p.has_save(r))
        .map(|r| r.id)
        .collect();
    let availability = p.available();
    let [
        package,
        campfire,
        campfire_preview,
        campfire_memory,
        campfire_simulation,
        campfire_query,
        campfire_scene,
        campfire_motion,
        campfire_hunt,
        campfire_flow,
        campfire_delta,
        campfire_cycle,
        campfire_pulse,
        campfire_range,
        campfire_timer,
        campfire_nursery,
        campfire_bridge,
        campfire_release320,
        campfire_preview321,
    ] = p.packages();
    let summary = Summary {
        lab: cfg!(windows),
        ready: availability.is_ok(),
        location: if cfg!(windows) {
            "Ubuntu 虚拟机 · 本地离线"
        } else {
            "Ubuntu · 原生"
        }
        .into(),
        version: env!("CARGO_PKG_VERSION").into(),
        maintenance: if user.role == "owner" {
            p.maintenance(&rows)
        } else {
            Maintenance {
                busy: p.jobs.busy(),
                ..Default::default()
            }
        },
        rooms: rows,
        room_index,
        archive_index,
        active: s
            .runtime
            .active()
            .into_iter()
            .filter(|id| scoped(&user, *id))
            .collect(),
        backups,
        supported_mods: if cfg!(windows) {
            BUNDLED.iter().map(|m| m.0.into()).collect()
        } else {
            vec![]
        },
        availability: availability
            .err()
            .map(|e| e.to_string())
            .unwrap_or_default(),
        archived,
        suggested_id: p.next_id().map_err(bad)?,
        account: user.name,
        role: user.role,
        has_session,
        package,
        campfire,
        campfire_preview,
        campfire_memory,
        campfire_simulation,
        campfire_query,
        campfire_scene,
        campfire_motion,
        campfire_hunt,
        campfire_flow,
        campfire_delta,
        campfire_cycle,
        campfire_pulse,
        campfire_range,
        campfire_timer,
        campfire_nursery,
        campfire_bridge,
        campfire_release320,
        campfire_preview321,
    };
    data(Ok(summary))
}
#[derive(serde::Deserialize)]
struct StatusQuery {
    view: Option<String>,
    seen: Option<u64>,
}
async fn status(
    State(s): State<App>,
    Path(id): Path<u32>,
    Query(query): Query<StatusQuery>,
    h: HeaderMap,
) -> Http {
    if !scoped(&access(&s, &h)?, id) {
        return Err(denied());
    }
    // A status poll needs no game settings or mod configuration.
    if !s.dir.conf(id, false).is_file() {
        return Err(bad("房间不存在或已经归档"));
    }
    let mut st = s.runtime.status(id);
    if !st.active && st.shards.is_empty() {
        if let Ok(raw) = fs::read(s.dir.root.join("logs").join(format!("{id}.json"))) {
            if let Ok(prev) = serde_json::from_slice::<Status>(&raw) {
                if !prev.active && prev.room == id {
                    st = prev
                }
            }
        }
    }
    if query.view.as_deref() == Some("live") && query.seen == Some(st.performance_revision) {
        st.performance = None;
    }
    data(Ok(if query.view.as_deref() == Some("live") {
        st.without_logs()
    } else {
        st
    }))
}
async fn sockets(State(s): State<App>, Path(id): Path<u32>, h: HeaderMap) -> Http {
    if !scoped(&access(&s, &h)?, id) {
        return Err(denied());
    }
    let status = s.runtime.status(id);
    if !status.active {
        return Err(bad("请在房间启动后检查游戏端口"));
    }
    // Only inspect the children of this room. No client-provided PID, IP or port.
    let checks = tokio::task::spawn_blocking(move || {
        status
            .shards
            .iter()
            .filter(|sh| sh.pid != 0 && sh.game_port != 0)
            .map(|sh| SocketCheck {
                pid: sh.pid,
                port: sh.game_port,
                binding: crate::resources::binding(sh.pid, sh.game_port),
            })
            .collect::<Vec<_>>()
    })
    .await
    .map_err(bad)?;
    data(Ok(checks))
}
async fn repair(State(s): State<App>, h: HeaderMap) -> Http {
    repair_vm(s, h, None).await
}
async fn repair_campfire(State(s): State<App>, h: HeaderMap) -> Http {
    repair_vm(s, h, Some(CampfireBuild::Base)).await
}
async fn repair_preview(State(s): State<App>, h: HeaderMap) -> Http {
    repair_vm(s, h, Some(CampfireBuild::Preview)).await
}
async fn repair_simulation(State(s): State<App>, h: HeaderMap) -> Http {
    repair_vm(s, h, Some(CampfireBuild::Simulation)).await
}
async fn repair_query(State(s): State<App>, h: HeaderMap) -> Http {
    repair_vm(s, h, Some(CampfireBuild::Query)).await
}
async fn repair_scene(State(s): State<App>, h: HeaderMap) -> Http {
    repair_vm(s, h, Some(CampfireBuild::Scene)).await
}
async fn repair_motion(State(s): State<App>, h: HeaderMap) -> Http {
    repair_vm(s, h, Some(CampfireBuild::Motion)).await
}
async fn repair_hunt(State(s): State<App>, h: HeaderMap) -> Http {
    repair_vm(s, h, Some(CampfireBuild::Hunt)).await
}
async fn repair_flow(State(s): State<App>, h: HeaderMap) -> Http {
    repair_vm(s, h, Some(CampfireBuild::Flow)).await
}
async fn repair_delta(State(s): State<App>, h: HeaderMap) -> Http {
    repair_vm(s, h, Some(CampfireBuild::Delta)).await
}
async fn repair_cycle(State(s): State<App>, h: HeaderMap) -> Http {
    repair_vm(s, h, Some(CampfireBuild::Cycle)).await
}
async fn repair_pulse(State(s): State<App>, h: HeaderMap) -> Http {
    repair_vm(s, h, Some(CampfireBuild::Pulse)).await
}
async fn repair_range(State(s): State<App>, h: HeaderMap) -> Http {
    repair_vm(s, h, Some(CampfireBuild::Range)).await
}
async fn repair_timer(State(s): State<App>, h: HeaderMap) -> Http {
    repair_vm(s, h, Some(CampfireBuild::Timer)).await
}
async fn repair_nursery(State(s): State<App>, h: HeaderMap) -> Http {
    repair_vm(s, h, Some(CampfireBuild::Nursery)).await
}
async fn repair_bridge(State(s): State<App>, h: HeaderMap) -> Http {
    repair_vm(s, h, Some(CampfireBuild::Bridge)).await
}
async fn repair_release320(State(s): State<App>, h: HeaderMap) -> Http {
    repair_vm(s, h, Some(CampfireBuild::Release320)).await
}
async fn repair_preview321(State(s): State<App>, h: HeaderMap) -> Http {
    repair_vm(s, h, Some(CampfireBuild::Preview321)).await
}
async fn repair_memory(State(s): State<App>, h: HeaderMap) -> Http {
    repair_vm(s, h, Some(CampfireBuild::Memory)).await
}
async fn repair_vm(s: App, h: HeaderMap, campfire: Option<CampfireBuild>) -> Http {
    owner(&s, &h)?;
    write(s, move |s| {
        if s.dir.jobs.busy() {
            return Err("维护任务尚未完成".into());
        }
        if !s.runtime.active().is_empty() {
            return Err("先停止所有房间，再修复引擎".into());
        }
        if let Some(build) = campfire {
            s.dir.install_campfire(build)?;
        } else {
            s.dir.restore_bundled()?;
        }
        Ok(s.dir.package_image(campfire))
    })
    .await
}
async fn save(State(s): State<App>, h: HeaderMap, Json(r): Json<Room>) -> Http {
    owner(&s, &h)?;
    write(s, move |s| {
        if s.dir.jobs.busy() && s.dir.jobs.status().room == r.id {
            return Err("当前房间正在维护".into());
        }
        if s.runtime.status(r.id).active {
            return Err("请先停服，再更改房间设置".into());
        }
        s.dir.save(r)
    })
    .await
}
async fn action(
    State(s): State<App>,
    Path(id): Path<u32>,
    h: HeaderMap,
    Json(a): Json<Action>,
) -> Http {
    let user = access(&s, &h)?;
    if !scoped(&user, id) || user.role == "viewer" {
        return Err(denied());
    }
    if user.role != "owner"
        && !matches!(
            a.op.as_str(),
            "start"
                | "stop"
                | "restart"
                | "players"
                | "save"
                | "announce"
                | "kick"
                | "start-shard"
                | "stop-shard"
        )
    {
        return Err(denied());
    }
    write(s, move |s| {
        let p = &s.dir;
        if p.jobs.busy()
            && !matches!(
                a.op.as_str(),
                "stop" | "players" | "save" | "announce" | "kick"
            )
        {
            return Err("请等待维护完成".into());
        }
        if a.op == "stop" {
            let _ = p.jobs.cancel(Some(id));
        }
        if !p.conf(id, a.op == "unarchive").is_file() {
            return Err("房间不存在或已经归档".into());
        }
        let live = s.runtime.status(id).active;
        let mut target = id;
        let msg = match a.op.as_str() {
            "start" => {
                let r = p.read(id, false)?;
                if !a.text.is_empty() && a.text.parse::<u64>().ok() != Some(r.revision) {
                    return Err("房间已被其他管理员更改，请刷新核对后再启动".into());
                }
                s.runtime.start(p, r)?;
                "正在启动房间"
            }
            "clone" => {
                target = p.clone_room(id, None)?.id;
                "已复制配置，使用新的默认端口和密钥"
            }
            "backup" if !live => {
                let r = p.read(id, false)?;
                p.backup(&r, &a.text)?;
                "配置和已有存档已备份"
            }
            "restore" => {
                target = p.clone_room(id, Some(&a.text))?.id;
                "已恢复为新房间，原房间未改动"
            }
            "archive" if !live => {
                p.read(id, false)?;
                p.archive(id, false)?;
                s.runtime.forget(id);
                target = 0;
                "已归档，配置和存档已保留"
            }
            "unarchive" => {
                p.read(id, true)?;
                p.archive(id, true)?;
                "已从归档中恢复房间"
            }
            "backup" | "archive" => return Err("请先停止此房间".into()),
            _ => {
                let msg = match a.op.as_str() {
                    "save" => "已请求保存，快照生成后更新状态",
                    "restart" => "已请求重启",
                    "stop" => "正在保存并关闭",
                    "announce" => "已提交公告",
                    "players" => "正在刷新玩家名单",
                    "kick" => "已提交移出操作",
                    "start-shard" => "正在启动洞穴",
                    "stop-shard" => "已请求关闭洞穴",
                    _ => return Err("不支持的操作".into()),
                };
                s.runtime.send(id, a)?;
                msg
            }
        };
        Ok(json!({"id":target,"message":msg}))
    })
    .await
}
async fn upload(State(s): State<App>, h: HeaderMap, bytes: Bytes) -> Http {
    owner(&s, &h)?;
    write(s, move |s| s.dir.save(storage::import(&bytes)?)).await
}
async fn export(State(s): State<App>, Path((id, kind)): Path<(u32, String)>, h: HeaderMap) -> Http {
    owner(&s, &h)?;
    if !matches!(kind.as_str(), "private" | "clean") {
        return Err(bad("未知导出选项"));
    }
    let r = s.dir.read(id, false).map_err(bad)?;
    let bytes = storage::export(r, kind == "private").map_err(bad)?;
    Ok(([(header::CONTENT_TYPE, "application/zip")], bytes).into_response())
}
async fn mod_fields(
    State(s): State<App>,
    Path(id): Path<String>,
    Query(query): Query<std::collections::BTreeMap<String, String>>,
    h: HeaderMap,
) -> Http {
    owner(&s, &h)?;
    let result = tokio::task::spawn_blocking(move || {
        crate::modinfo::options(&s.dir, &id, query.get("lang").map_or("zh", String::as_str))
    })
    .await
    .map_err(bad)?;
    data(result)
}
async fn keys(State(s): State<App>, h: HeaderMap) -> Http {
    owner(&s, &h)?;
    let keys: Vec<_> = s
        .accounts
        .lock()
        .unwrap()
        .iter()
        .map(|(_, w)| w.clone())
        .collect();
    data(Ok(keys))
}
async fn add_key(State(s): State<App>, h: HeaderMap, Json(mut info): Json<MemberKey>) -> Http {
    owner(&s, &h)?;
    write(s, move |s| {
        if info.rooms.is_empty()
            || !matches!(info.role.as_str(), "operator" | "viewer")
            || info.name.trim().is_empty()
            || info.name.chars().count() > 36
        {
            return Err("请填写名称、可管理的房间和角色".into());
        }
        for id in &info.rooms {
            s.dir.read(*id, false)?;
        }
        let token = storage::random()?;
        info.id = storage::random()?[..16].into();
        let mut entries = s.accounts.lock().unwrap();
        if entries.len() >= 60 {
            return Err("最多保留 60 个授权".into());
        }
        let mut next = entries.clone();
        next.push((token.clone(), info));
        storage::store(
            &s.dir.root.join("access/accounts.json"),
            &serde_json::to_vec(&next)?,
        )?;
        *entries = next;
        Ok(json!({"secret":token}))
    })
    .await
}
async fn revoke(State(s): State<App>, Path(id): Path<String>, h: HeaderMap) -> Http {
    owner(&s, &h)?;
    write(s, move |s| {
        let mut entries = s.accounts.lock().unwrap();
        let mut next = entries.clone();
        next.retain(|(_, x)| x.id != id);
        if next.len() == entries.len() {
            return Err("未找到此授权".into());
        }
        storage::store(
            &s.dir.root.join("access/accounts.json"),
            &serde_json::to_vec(&next)?,
        )?;
        *entries = next;
        Ok(json!({"ok":true}))
    })
    .await
}
async fn workshop_search(
    State(s): State<App>,
    h: HeaderMap,
    Json(query): Json<WorkshopQuery>,
) -> Http {
    owner(&s, &h)?;
    data(
        tokio::task::spawn_blocking(move || crate::maintenance::search(&s.dir, query))
            .await
            .map_err(bad)?,
    )
}
async fn workshop_add(
    State(s): State<App>,
    Path(id): Path<u32>,
    h: HeaderMap,
    Json(req): Json<AddItem>,
) -> Http {
    owner(&s, &h)?;
    write(s, move |s| {
        if !s.runtime.active().is_empty() {
            return Err("请先停止全部房间，再安装模组".into());
        }
        s.dir.add_download(id, req)
    })
    .await
}
async fn maintenance(State(s): State<App>, h: HeaderMap) -> Http {
    owner(&s, &h)?;
    data(Ok(s.dir.jobs.status()))
}
async fn maintain(
    State(s): State<App>,
    Path(id): Path<u32>,
    h: HeaderMap,
    Json(a): Json<Action>,
) -> Http {
    owner(&s, &h)?;
    if a.op == "cancel" {
        return data(s.dir.submit(id, a));
    }
    write(s, move |s| {
        if a.op != "panel-check" && !s.runtime.active().is_empty() {
            return Err("请先停止全部房间，再执行维护".into());
        }
        s.dir.submit(id, a)
    })
    .await
}
async fn exit(State(s): State<App>, h: HeaderMap) -> Http {
    owner(&s, &h)?;
    let _lock = s.write_lock.lock().unwrap();
    if s.dir.jobs.panel_busy() {
        return Err(bad("请等待面板更新结束"));
    }
    #[cfg(target_os = "linux")]
    if crate::panel_boot::managed() && crate::panel_boot::in_trial().map_err(bad)? {
        return Err(bad("正在验证管理服务"));
    }
    s.shutting_down.store(true, Ordering::SeqCst);
    s.exit.notify_one();
    data(Ok(json!({"ok":true})))
}
async fn world_icons(State(s): State<App>, h: HeaderMap) -> Http {
    let user = access(&s, &h)?;
    if user.role != "owner" && user.rooms.is_empty() {
        return Err(denied());
    }
    let gzip = h
        .get(header::ACCEPT_ENCODING)
        .and_then(|v| v.to_str().ok())
        .is_some_and(crate::accepts_gzip);
    let dir = s.dir.game.clone();
    let data = tokio::task::spawn_blocking(move || {
        // Keep extraction off the HTTP loop, and restrict its peak memory on small hosts.
        static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
        let _lock = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::world_icons::pack(&dir, gzip)
    })
    .await
    .map_err(bad)?;
    if data.is_empty() {
        return Ok(StatusCode::NO_CONTENT.into_response());
    }
    let mut res = ([(header::CONTENT_TYPE, "application/octet-stream")], data).into_response();
    if gzip {
        res.headers_mut()
            .insert(header::CONTENT_ENCODING, "gzip".parse().unwrap());
    }
    Ok(res)
}
pub fn router() -> Router<App> {
    Router::new()
        .route("/api/state", get(state))
        .route("/api/world-icons", get(world_icons))
        .route("/api/workshop/search", post(workshop_search))
        .route("/api/workshop/add/{id}", post(workshop_add))
        .route("/api/maintenance", get(maintenance))
        .route("/api/maintenance/{id}", post(maintain))
        .route("/api/engine/repair", post(repair))
        .route("/api/engine/repair-campfire", post(repair_campfire))
        .route("/api/engine/repair-campfire-preview", post(repair_preview))
        .route("/api/engine/repair-campfire-memory", post(repair_memory))
        .route("/api/engine/repair-campfire-query", post(repair_query))
        .route("/api/engine/repair-campfire-scene", post(repair_scene))
        .route("/api/engine/repair-campfire-motion", post(repair_motion))
        .route("/api/engine/repair-campfire-hunt", post(repair_hunt))
        .route("/api/engine/repair-campfire-flow", post(repair_flow))
        .route("/api/engine/repair-campfire-delta", post(repair_delta))
        .route("/api/engine/repair-campfire-cycle", post(repair_cycle))
        .route("/api/engine/repair-campfire-pulse", post(repair_pulse))
        .route("/api/engine/repair-campfire-range", post(repair_range))
        .route("/api/engine/repair-campfire-timer", post(repair_timer))
        .route("/api/engine/repair-campfire-nursery", post(repair_nursery))
        .route("/api/engine/repair-campfire-bridge", post(repair_bridge))
        .route("/api/engine/repair-campfire-release320", post(repair_release320))
        .route("/api/engine/repair-campfire-preview321", post(repair_preview321))
        .route(
            "/api/engine/repair-campfire-simulation",
            post(repair_simulation),
        )
        .route("/api/status/{id}", get(status))
        .route("/api/sockets/{id}", get(sockets))
        .route("/api/save", post(save))
        .route("/api/action/{id}", post(action))
        .route("/api/import", post(upload))
        .route("/api/export/{id}/{kind}", post(export))
        .route("/api/options/{id}", get(mod_fields))
        .route("/api/keys", get(keys).post(add_key))
        .route("/api/revoke/{id}", post(revoke))
        .route("/api/exit", post(exit))
        .layer(DefaultBodyLimit::max(5 * 1024 * 1024))
}
