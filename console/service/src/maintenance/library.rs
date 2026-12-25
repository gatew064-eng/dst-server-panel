//! Public metadata only. A room's Workshop IDs are the only request fields.
//! Metadata stays out of exported room settings. No image is downloaded by the service.
use super::{fetch, storage, Any, Layout};
use camp_core::*;
use std::{
    collections::BTreeMap,
    fs,
    time::{SystemTime, UNIX_EPOCH},
};
const META: &str = "https://api.steampowered.com/ISteamRemoteStorage/GetPublishedFileDetails/v1/";
type Items = BTreeMap<String, WorkshopItem>;

pub(super) fn cached(p: &Layout, rooms: &[Room]) -> Items {
    let root = p.root.join("item-info");
    let mut items = Items::new();
    if !root.is_dir() || root.is_symlink() {
        return items;
    }
    for m in rooms.iter().flat_map(|r| &r.mods) {
        if !workshop_id(&m.id) || items.contains_key(&m.id) {
            continue;
        }
        let file = root.join(format!("{}.json", m.id));
        if file.is_symlink() || fs::metadata(&file).map_or(true, |s| s.len() > 4096 || !s.is_file())
        {
            continue;
        }
        if let Some(mut info) = fs::read(file)
            .ok()
            .and_then(|s| serde_json::from_slice::<WorkshopItem>(&s).ok())
        {
            if !steam_preview(&info.preview) {
                info.preview.clear();
            }
            items.insert(m.id.clone(), info);
        }
    }
    items
}
pub(super) fn refresh(p: &Layout, room: &Room) -> Any<String> {
    let ids = room.mods.iter().map(|s| s.id.clone()).collect::<Vec<_>>();
    p.jobs
        .stage(format!("正在读取 {} 个模组的工坊资料", ids.len()));
    let list = metadata(p, &ids)?;
    let found = list.values().filter(|v| !v.missing).count();
    Ok(if found == ids.len() {
        format!("已更新 {found} 个模组的工坊资料")
    } else {
        format!("已读取 {found} 项，{} 项不可用", ids.len() - found)
    })
}
pub(super) fn metadata(p: &Layout, ids: &[String]) -> Any<Items> {
    let mut out = Items::new();
    let checked = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    for part in ids.chunks(32) {
        let mut request = format!("itemcount={}", part.len());
        for (i, id) in part.iter().enumerate() {
            if !workshop_id(id) {
                return Err("无效的模组编号".into());
            }
            request.push_str(&format!("&publishedfileids[{i}]={id}"));
        }
        let bytes = fetch::request(p, META, "application/json", Some(&request), 4 << 20)?;
        let data: serde_json::Value = serde_json::from_slice(&bytes)?;
        let rows = data["response"]["publishedfiledetails"]
            .as_array()
            .ok_or("创意工坊没有返回条目")?;
        for v in rows {
            let Some(id) = v["publishedfileid"].as_str() else {
                continue;
            };
            if !part.iter().any(|s| s == id) {
                continue;
            }
            let mut info = WorkshopItem {
                checked,
                ..Default::default()
            };
            if v["result"] != 1
                || v["consumer_app_id"] != 322330
                || v["banned"] == 1
                || v["banned"] == true
                || v["file_type"].as_u64().is_some_and(|n| n != 0)
            {
                info.missing = true;
            } else {
                info = details(v, checked);
            }
            out.insert(id.to_string(), info);
        }
        if !part.iter().all(|id| out.contains_key(id)) {
            return Err("工坊返回的资料不完整，请稍后重试".into());
        }
    }
    p.jobs.check()?;
    for (id, item) in &out {
        storage::store(
            &p.root.join("item-info").join(format!("{id}.json")),
            &serde_json::to_vec(item)?,
        )?;
    }
    Ok(out)
}

fn details(v: &serde_json::Value, checked: u64) -> WorkshopItem {
    let mut info = WorkshopItem {
        checked,
        ..Default::default()
    };
    let clean = |s: &str, n: usize| {
        s.trim()
            .chars()
            .filter(|c| !c.is_control())
            .take(n)
            .collect::<String>()
    };
    info.title = clean(v["title"].as_str().unwrap_or(""), 115);
    info.updated = v["time_updated"].as_u64().unwrap_or(0);
    info.revision = v["hcontent_file"]
        .as_str()
        .filter(|s| s.len() <= 24)
        .unwrap_or_default()
        .to_owned();
    info.bytes = v["file_size"]
        .as_u64()
        .or_else(|| v["file_size"].as_str().and_then(|s| s.parse().ok()))
        .unwrap_or(0);
    if let Some(url) = v["preview_url"]
        .as_str()
        .and_then(|v| v.split('?').next())
        .filter(|v| steam_preview(v))
    {
        info.preview = url.to_string();
    }
    if let Some(tags) = v["tags"].as_array() {
        for tag in tags.iter().filter_map(|x| x["tag"].as_str()) {
            if tag == "all_clients_require_mod" {
                info.clients = true;
            }
            if let Some(ver) = tag.strip_prefix("version:") {
                info.version = clean(ver, 24);
            }
        }
    }

    info
}
// Use only the public, server-rendered query for app 322330. No script,
// inline image or link from the page is executed or forwarded to the UI.
fn browse(raw: &str, page: u32) -> Any<WorkshopPage> {
    #[derive(serde::Deserialize)]
    struct Markup {
        #[serde(rename = "renderContext")]
        context: Context,
    }
    #[derive(serde::Deserialize)]
    struct Context {
        #[serde(rename = "queryData")]
        query: String,
    }
    let page_error = "Steam 未返回工坊搜索结果，可稍后重试，或直接粘贴工坊编号";
    let body = raw
        .split_once("id=\"valve-ssr-data\"")
        .and_then(|(_, v)| v.split_once('>'))
        .and_then(|(_, v)| v.split_once("</script>"))
        .ok_or(page_error)?
        .0;
    let env: Markup = serde_json::from_str(body).map_err(|_| page_error)?;
    let json: serde_json::Value =
        serde_json::from_str(&env.context.query).map_err(|_| page_error)?;
    let result = json["queries"]
        .as_array()
        .and_then(|items| {
            items.iter().find(|e| {
                let key = &e["queryKey"];
                key[0] == "workshop_browse"
                    && key[1]["appid"] == 322330
                    && key[1]["page"].as_u64().unwrap_or(1) == page as u64
            })
        })
        .ok_or(page_error)?;
    let data = &result["state"]["data"];
    if data["eresult"] != 1 {
        return Err(page_error.into());
    }
    let mut out = WorkshopPage {
        page,
        last: data["total_pages"].as_u64().unwrap_or(1).clamp(1, 1000) as u32,
        total: data["total_count"]
            .as_u64()
            .unwrap_or(0)
            .min(u32::MAX as u64) as u32,
        ..Default::default()
    };
    let Some(rows) = data["results"].as_array() else {
        if out.total == 0 {
            return Ok(out);
        }
        return Err(page_error.into());
    };
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    for v in rows.iter().take(60) {
        if v["consumer_appid"] != 322330
            || v["file_type"] != 0
            || v["banned"] == true
            || v["banned"] == 1
        {
            continue;
        }
        let Some(id) = v["publishedfileid"].as_str().filter(|v| workshop_id(v)) else {
            continue;
        };
        if out.hits.iter().any(|h| h.id == id) {
            continue;
        }
        let info = details(v, now);
        if info.title.is_empty() {
            continue;
        }
        let description = v["short_description"]
            .as_str()
            .unwrap_or("")
            .split_whitespace()
            .filter(|p| !p.starts_with("http") && !p.starts_with("[") && !p.starts_with("steam:"))
            .take(45)
            .collect::<Vec<_>>()
            .join(" ")
            .chars()
            .take(152)
            .collect();
        out.hits.push(WorkshopHit {
            id: id.into(),
            info,
            description,
            subscriptions: v["subscriptions"].as_u64().unwrap_or(0),
        });
    }
    Ok(out)
}
pub(crate) fn search(layout: &Layout, query: WorkshopQuery) -> Any<WorkshopPage> {
    use std::fmt::Write;
    static GATE: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _lease = GATE.try_lock().map_err(|_| "正在搜索，请稍后再试")?;
    let term = query.term.trim();
    if term.len() > 480 || term.chars().any(char::is_control) || !(1..=1000).contains(&query.page) {
        return Err("请缩短关键词或检查页码".into());
    }
    // Searches do not acquire the maintenance lock or cancel a download.
    let mut p = layout.clone();
    p.jobs = Default::default();
    let id = workshop_number(term);
    if workshop_id(id) {
        let info = metadata(&p, &[id.to_owned()])?
            .remove(id)
            .ok_or("未找到此条目")?;
        if info.missing {
            return Err("条目不可用，或不是饥荒联机版公开模组".into());
        }
        return Ok(WorkshopPage {
            page: 1,
            last: 1,
            total: 1,
            hits: vec![WorkshopHit {
                id: id.into(),
                info,
                ..Default::default()
            }],
        });
    }
    if term.starts_with("http:") || term.starts_with("https:") {
        return Err("无法提取工坊 ID，请粘贴单个模组的链接或数字编号".into());
    }
    let sort = match query.sort.as_str() {
        "popular" => "trend",
        "recent" => "mostrecent",
        "subscribed" => "totaluniquesubscribers",
        "relevance" | "" => {
            if term.is_empty() {
                "trend"
            } else {
                "textsearch"
            }
        }
        _ => return Err("无效的排序方式".into()),
    };
    let mut encoded = String::new();
    for b in term.bytes() {
        if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
            encoded.push(b as char)
        } else {
            write!(&mut encoded, "%{b:02X}")?
        }
    }
    let page = query.page;
    let url=format!("https://steamcommunity.com/workshop/browse/?appid=322330&searchtext={encoded}&browsesort={sort}&section=items&l=schinese&p={page}");
    let raw = fetch::request(&p, &url, "text/html", None, 2 << 20)?;
    browse(std::str::from_utf8(&raw)?, page)
}
