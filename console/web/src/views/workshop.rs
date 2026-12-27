//! Workshop cards. A compact list, detailed grid and search share one draft.
use super::settings::toggle;
use super::*;

fn status(s: &Page, m: &Mod) -> (&'static str, &'static str, bool) {
    if s.summary.lab {
        return if built_in(&m.id) {
            ("本机已安装", "ok", false)
        } else {
            ("镜像未包含", "due", true)
        };
    }
    if !s.owner() {
        return ("仅查看", "", false);
    }
    let j = &s.summary.maintenance;
    let detail = j.library.get(&m.id);
    if detail.is_some_and(|v| v.missing) {
        return ("工坊不可用", "bad", true);
    }
    let Some(t) = j.mods.get(&m.id) else {
        return ("待下载", "due", true);
    };
    if *t == 0 {
        return ("已安装 · 待核对", "due", true);
    }
    if let Some(v) = detail {
        if v.updated != *t || j.changed_mods.contains(&m.id) {
            return ("有新版", "due", true);
        }
        return ("已同步", "ok", false);
    }
    ("已安装", "ok", false)
}
fn enabled(s: &Page, m: &Mod) -> bool {
    if s.world == 0 || s.room.same_mods {
        m.master
    } else {
        m.caves
    }
}
fn names(s: &Page, m: &Mod) -> String {
    format!(
        "{} {} {}",
        m.name,
        m.id,
        s.summary
            .maintenance
            .library
            .get(&m.id)
            .map_or("", |v| v.title.as_str())
    )
    .to_lowercase()
}
fn parameter_count(s: &Page, m: &Mod) -> usize {
    if s.world == 1 && s.room.caves && !s.room.same_mods {
        m.cave_config.as_ref().unwrap_or(&m.config).len()
    } else {
        m.config.len()
    }
}
// A thumbnail represents an exact Workshop entry. Without a usable Steam URL
// let the adjacent name and linked Workshop ID take the full width.
fn cover(id: &str, label: &str, preview: &str) -> Markup {
    html! {
        @if steam_preview(preview){
            a.mod-cover href=(format!("https://steamcommunity.com/sharedfiles/filedetails/?id={id}")) target="_blank" rel="noopener noreferrer" title="在 Steam 创意工坊中查看" aria-label=(format!("打开 {label} 的工坊页面")){
                img src=(format!("{preview}?imw=192&imh=192&ima=fit&impolicy=Letterbox")) alt="" loading="lazy" decoding="async" referrerpolicy="no-referrer";
            }
        }
    }
}

// Resource errors do not bubble. Remove only the failed link, leaving the
// independent text link (and the rest of the card) intact.
pub(crate) fn image_error(event: Event) {
    let Some(img) = event.target().and_then(|v| v.dyn_into::<Element>().ok()) else {
        return;
    };
    if img.tag_name() == "IMG" {
        if let Some(link) = img
            .parent_element()
            .filter(|p| p.class_name() == "mod-cover")
        {
            link.remove();
        }
    }
}

fn badges(m: &Mod, cave: bool, clients: bool) -> Markup {
    html! {
        div.mod-worlds{
            @if m.master{span.master-label{(icon("tree"))"地面"}}
            @if cave{span.cave-label{(icon("cave"))"洞穴"}}
            @if !m.master&&!cave{span.off-label{(icon("stop"))"已停用"}}
            @if clients{span.client-label title="客户端与服务器均需安装"{(icon("machine"))"客户端需装"}}
        }
    }
}
fn tile(s: &Page, m: &Mod) -> Markup {
    let info = s.summary.maintenance.library.get(&m.id);
    let active = enabled(s, m);
    let cave = s.room.caves && if s.room.same_mods { m.master } else { m.caves };
    let params = parameter_count(s, m);
    let picking = s.mod_marks.is_some() && !s.locked();
    let selected = s
        .mod_marks
        .as_ref()
        .is_some_and(|marks| marks.contains(&m.id));
    let remote = info.map_or("", |v| v.title.as_str());
    let label = if !m.name.is_empty() {
        &m.name
    } else if !remote.is_empty() {
        remote
    } else {
        "创意工坊模组"
    };
    let (text, tone, _) = status(s, m);
    let url = format!(
        "https://steamcommunity.com/sharedfiles/filedetails/?id={}",
        m.id
    );
    let preview = info
        .filter(|v| !v.missing && steam_preview(&v.preview))
        .map(|v| v.preview.as_str())
        .or_else(|| {
            // A search can supply a cover before saved metadata is refreshed.
            if info.is_some_and(|v| v.missing) {
                return None;
            }
            s.shop_page
                .as_ref()?
                .hits
                .iter()
                .find(|hit| hit.id == m.id && !hit.info.missing)
                .map(|hit| hit.info.preview.as_str())
        })
        .unwrap_or_default();
    let detail = info
        .filter(|v| !v.missing)
        .map(|v| {
            let mut parts = Vec::new();
            if !v.version.is_empty() {
                parts.push(format!("工坊 v{}", v.version))
            }
            if v.bytes > 0 {
                parts.push(size(v.bytes))
            }
            if !v.version.is_empty() && v.bytes == 0 && v.updated > 0 {
                parts.push(clock(v.updated).chars().take(10).collect())
            }
            parts.join(" · ")
        })
        .unwrap_or_default();
    html! {
        article class=(format!("panel mod-tile {}",if active{"on"}else{"off"})) data-selected=(selected) data-picking=(picking) data-mod=(&m.id){
            div.mod-info{
                (cover(&m.id,label,preview))
                div.mod-caption{
                    h3 title=(if remote.is_empty(){label}else{remote}){(label)}
                    a href=(&url) target="_blank" rel="noopener noreferrer" title="查看工坊条目"{(&m.id) (icon("out"))}
                    p title=(info.map_or_else(String::new, |v| {
                        let client = if v.clients{"客户端需要安装"}else{"参见工坊说明"};
                        if v.updated > 0 {format!("工坊更新于 {} · {client}",clock(v.updated))} else {client.to_owned()}
                    })){
                        @if !detail.is_empty(){(detail)}
                        @else if info.is_some_and(|v|v.missing){"条目不可用"}
                        @else{"暂无工坊资料"}
                    }
                }
                @if picking{
                    button type="button" class="mod-mark" data-act="mod-mark" data-id=(&m.id) aria-label=(format!("选择 {label}")) aria-pressed=(selected){
                        span{@if selected{(icon("check"))}}
                    }
                }@else{(toggle(&format!("enabled-{}",m.id),active,&format!("{label} · {}启用",if s.room.same_mods&&s.room.caves{"双世界"}else{world(s.world)})))}
            }
            (badges(m,cave,info.is_some_and(|v|v.clients)))
            div.mod-footer{
                span class=(format!("mod-health {tone}")){i{}(text)}
                div.mod-tools{
                    @if !picking{
                        button type="button" class="btn small quiet mod-configure" data-act="mod" data-id=(&m.id) disabled[s.locked()] title=(format!("当前世界有 {params} 项自定义参数")){
                            (icon("tune")) "配置" @if params>0{small{(params)}}
                        }
                        @if !s.locked(){(tool("remove-mod",&m.id,"trash","移除模组"))}
                    }@else{
                        small{(if selected{"已选择"}else{"点击选择"})}
                    }
                }
            }
        }
    }
}
pub(super) fn library(s: &Page) -> Markup {
    let job = &s.summary.maintenance;
    let r = &s.room;
    html! {
        div.panel.mod-hub{
            @if s.owner(){
                div.shop-tabs role="group" aria-label="模组来源"{
                    button type="button" data-act="shop-open" data-id="local" aria-pressed=(!s.shop_open){(icon("mods"))"我的模组" small{(r.mods.len())}}
                    button type="button" data-act="shop-open" data-id="browse" aria-pressed=(s.shop_open){(icon("search"))"创意工坊"}
                }
            }
            div.mod-prefs{
                div.mod-pref title=(if s.summary.lab{"导出至 Ubuntu 后生效"}else{"启动前自动下载新增和有变化的模组"}){
                    span{"开服前自动更新"}(toggle("auto_mods",r.auto_mods,"开服前自动更新"))
                }
                @if r.caves{
                    div.mod-pref title="启用后地面与洞穴使用相同的模组和参数"{
                        span{"双世界共用配置"}(toggle("same_mods",r.same_mods,"地面与洞穴共用配置"))
                    }
                }
            }
        }
        @if s.owner() && job.op=="add" && job.room==r.id && !job.busy && !job.stage.is_empty(){
            (hint(&job.stage,job.failed))
        }
        @if s.shop_open&&s.owner(){(store(s))}@else{(collection(s))}
    }
}
fn matches_filter(s: &Page, m: &Mod, mode: usize) -> bool {
    match mode {
        1 => enabled(s, m),
        2 => !enabled(s, m),
        3 => status(s, m).2,
        4 => parameter_count(s, m) > 0,
        _ => true,
    }
}
fn filters(s: &Page) -> Markup {
    let items = ["全部模组", "已启用", "已停用", "待处理", "有配置"];
    html! {
        div.library-switches role="group" aria-label="筛选我的模组"{
            @for (index, &text) in items.iter().enumerate(){
                @let count=s.room.mods.iter().filter(|m|matches_filter(s,m,index)).count();
                button type="button" data-act="mod-filter" data-id=(index) aria-pressed=(s.mod_filter==index) title=(match index{
                    3=>"有更新、未下载、待核对或条目不可用",
                    4=>"当前世界中带有自定义参数的模组",
                    _=>text,
                }){
                    span.filter-count{span{(text)}strong{(count)}}
                }
            }
        }
    }
}
fn matches(s: &Page) -> Vec<&Mod> {
    let query = s.mod_search.trim().to_lowercase();
    let mut found: Vec<_> = s
        .room
        .mods
        .iter()
        .filter(|m| {
            matches_filter(s, m, s.mod_filter) && (query.is_empty() || names(s, m).contains(&query))
        })
        .collect();
    // Sort references for display only. The room's mod order and IDs remain
    // stable when changing worlds, paging, editing or exporting the draft.
    match s.mod_order {
        1 => found.sort_by_key(|m| !status(s, m).2),
        2 => found.sort_by_key(|m| !enabled(s, m)),
        3 => found.sort_by_key(|m| {
            std::cmp::Reverse(
                s.summary
                    .maintenance
                    .library
                    .get(&m.id)
                    .map_or(0, |v| v.bytes),
            )
        }),
        4 => found.sort_by_cached_key(|m| {
            if m.name.is_empty() {
                s.summary
                    .maintenance
                    .library
                    .get(&m.id)
                    .map_or_else(|| m.id.clone(), |v| v.title.to_lowercase())
            } else {
                m.name.to_lowercase()
            }
        }),
        _ => {}
    }
    found
}
fn visible<'a>(found: &'a [&'a Mod], page: usize) -> &'a [&'a Mod] {
    let start = page.min(found.len().saturating_sub(1) / BATCH) * BATCH;
    &found[start..(start + BATCH).min(found.len())]
}
pub(crate) fn batch(s: &mut Page, act: &str, id: &str) -> bool {
    if s.route != "mods"
        || s.shop_open
        || s.locked()
        || s.busy
        || !s.modal.is_empty()
        || s.summary.maintenance.busy
    {
        return false;
    }
    if act == "mod-batch" && id == "open" {
        s.mod_marks = Some(Default::default());
        return true;
    }
    if act == "mod-batch" && id == "drop" {
        s.mod_marks = None;
        return true;
    }
    if s.mod_marks.is_none() {
        return false;
    }
    // Never let an earlier page, query or world contribute hidden targets.
    let visible_ids = visible(&matches(s), s.mod_page)
        .iter()
        .map(|m| m.id.clone())
        .collect::<std::collections::BTreeSet<_>>();
    let marks = s.mod_marks.as_mut().unwrap();
    marks.retain(|v| visible_ids.contains(v));
    match (act, id) {
        ("mod-mark", key) if visible_ids.contains(key) => {
            if !marks.remove(key) {
                marks.insert(key.to_owned());
            }
        }
        ("mod-batch", "page") => {
            if *marks == visible_ids {
                marks.clear()
            } else {
                *marks = visible_ids
            }
        }
        ("mod-batch", "on" | "off") if !marks.is_empty() => {
            let enable = id == "on";
            for m in &mut s.room.mods {
                if marks.contains(&m.id) {
                    if s.room.same_mods || s.world == 0 {
                        m.master = enable;
                    }
                    if s.room.same_mods || s.world == 1 {
                        m.caves = enable;
                    }
                }
            }
            s.mod_marks = None;
            s.dirty = s.creating || !s.summary.rooms.iter().any(|old| old == &s.room);
        }
        _ => return false,
    }
    true
}
pub(super) fn tiles(s: &Page) -> Markup {
    let found = matches(s);
    let page = s.mod_page.min(found.len().saturating_sub(1) / BATCH);
    let items = visible(&found, page);
    html! {
        @if let Some(marks)=&s.mod_marks{
            @let n=items.iter().filter(|m|marks.contains(&m.id)).count();
            div.batch-tools{
                div.batch-carrier{
                    (button("mod-batch","page","check",if n==items.len()&&n>0{"取消全选"}else{"全选本页"},"small",items.is_empty()))
                    span role="status"{"已选 "(n)" / "(items.len())" · "(if s.room.caves && s.room.same_mods{"双世界"}else{world(s.world)})}
                }
                div.row{
                    (button("mod-batch","on","play","启用","small primary",n==0))
                    (button("mod-batch","off","stop","停用","small",n==0))
                    (button("mod-batch","drop","x","取消","small quiet",false))
                }
            }
        }
        (pager("mod-page",page,found.len()))
        div class=(if s.mod_compact{"mod-grid compact"}else{"mod-grid"}){
            @for m in items{(tile(s,m))}
        }
        @if items.len()>6{(pager("mod-page",page,found.len()))}
        @if found.is_empty(){
            div.panel id="mods-empty"{(empty("search","没有匹配的模组","换个名称、工坊编号或筛选条件"))}
        }
    }
}
fn collection(s: &Page) -> Markup {
    let r = &s.room;
    let j = &s.summary.maintenance;
    let active = mods(r, s.world);
    let n = r.mods.len();
    let shared = r.same_mods && r.caves;
    let busy = s.dirty || s.busy || s.creating || j.busy || !s.summary.active.is_empty();
    let have_meta = r.mods.iter().all(|m| {
        j.library
            .get(&m.id)
            .is_some_and(|v| v.missing || steam_preview(&v.preview))
    });
    html! {
        div.mod-library{
            @if n>0{(filters(s))}
            @if s.summary.lab{div.mod-notice{(icon("info"))span{"离线镜像支持五个本地模组。查询工坊资料只读取公开信息，其他模组可导出至 Ubuntu 开服。"}}}
            div.mod-actions{
                @if !r.same_mods&&r.caves{(tabset("shard",&["地面","洞穴"],s.world))}
                @else{
                    h2{(icon("tree")) @if shared{(icon("cave"))}
                        (if shared{"地面与洞穴"}else{"地面模组"})
                        small{(active)" / "(n)" 已启用"}
                    }
                }
                div.row{
                    @if s.owner()&&n>0{
                        (button("maintain","details","refresh",if have_meta{"刷新资料"}else{"获取工坊封面"},"small",busy))
                        @if !s.summary.lab{(button("maintain","mods","download","立即同步","small",busy||r.enabled_mods().next().is_none()||!s.summary.ready))}
                    }
                    @if s.owner(){
                        (button("lua-mod","","code","Lua 编辑","small",s.locked()))
                        (button("mod","","plus","添加模组","small primary",s.locked()))
                    }
                }
            }
            @if j.op=="details"&&!j.busy&&j.failed{(hint(&j.stage,true))}
            @if n==0{
                article.panel{(empty("mods","还没有添加模组","输入工坊链接或编号，也可以批量导入 modoverrides.lua"))}
            }@else{
                div.mod-nav{
                    label.mod-search{(icon("search"))input type="search" data-input="mod_search" value=(&s.mod_search) maxlength="120" placeholder="搜索名称或工坊 ID" aria-label="搜索模组";}
                    @if s.owner() && !s.locked(){
                        (button("mod-batch",if s.mod_marks.is_some(){"drop"}else{"open"},"list",if s.mod_marks.is_some(){"退出批选"}else{"批量启停"},"small batch-open",s.busy||j.busy))
                    }
                    select.mod-order data-input="mod_order" aria-label="模组排序" title="只改变面板显示顺序"{
                        @for (k,name) in ["原始顺序","待处理优先","启用优先","文件从大到小","按名称排序"].iter().enumerate() {
                            option value=(k) selected[s.mod_order as usize==k]{(name)}
                        }
                    }
                    div.mod-layout{
                        @for (id,glyph,title,pressed) in [("grid","grid","卡片视图",!s.mod_compact),("list","list","列表视图",s.mod_compact)]{
                            button type="button" data-act="mod-view" data-id=(id) title=(title) aria-label=(title) aria-pressed=(pressed){(icon(glyph))}
                        }
                    }
                }
                div id="mod-results"{(tiles(s))}
            }
            @if s.summary.lab&&BUNDLED.iter().any(|(id,_)|!r.mods.iter().any(|m|m.id==*id)){
                div.helper{"本机可添加的模组"}
                div.chips{
                    @for(id,name)in BUNDLED{
                        @if !r.mods.iter().any(|m|m.id==id){button.btn.small data-act="builtin" data-id=(id) disabled[s.locked()]{(name)}}
                    }
                }
            }
        }
    }
}

fn pagination(s: &Page, p: &WorkshopPage) -> Markup {
    html! {
        @if p.last>1{
            div.shop-pager{
                (button("shop-search",&p.page.saturating_sub(1).to_string(),"","上一页","small",s.shop_pending||p.page<=1))
                span{(p.page)" / "(p.last)}
                (button("shop-search",&(p.page+1).to_string(),"","下一页","small",s.shop_pending||p.page>=p.last))
            }
        }
    }
}
fn result(s: &Page, hit: &WorkshopHit) -> Markup {
    let id = &hit.id;
    let info = &hit.info;
    let lab = s.summary.lab;
    let preview = if info.missing {
        ""
    } else if steam_preview(&info.preview) {
        &info.preview
    } else {
        s.summary
            .maintenance
            .library
            .get(id)
            .filter(|item| !item.missing)
            .map_or("", |item| item.preview.as_str())
    };
    let m = s.room.mods.iter().find(|m| m.id == *id);
    let selected = m.is_some_and(|m| enabled(s, m));
    let job = &s.summary.maintenance;
    let installed = job.mods.contains_key(id);
    let ready = selected && installed;
    let changed = !lab
        && job
            .mods
            .get(id)
            .is_some_and(|t| *t == 0 || *t != info.updated || job.changed_mods.contains(id));
    let doing = job.busy && job.op == "add" && job.item == *id;
    let frozen = s.locked()
        || s.dirty
        || s.busy
        || s.creating
        || job.busy
        || !s.summary.active.is_empty()
        || (!lab && !s.summary.ready);
    let url = format!("https://steamcommunity.com/sharedfiles/filedetails/?id={id}");
    let badge = if doing {
        "下载中"
    } else if changed {
        "待更新"
    } else if ready {
        "已启用"
    } else if installed {
        "已安装"
    } else if selected {
        "已添加"
    } else if m.is_some() {
        "已停用"
    } else {
        ""
    };
    let label = if lab {
        "加入草稿"
    } else if changed && selected {
        "更新下载"
    } else if selected {
        "下载模组"
    } else if installed && !changed {
        "一键启用"
    } else {
        "添加并下载"
    };
    html! {
        article.panel.shop-tile data-shop-id=(id){
            div.mod-info{
                (cover(id,&info.title,preview))
                div.mod-caption{
                    h3 title=(&info.title){(&info.title)}
                    a href=(&url) target="_blank" rel="noopener noreferrer"{(id)(icon("out"))}
                    p{
                        @if !info.version.is_empty(){"v"(&info.version)" · "}
                        @if info.bytes>0{(size(info.bytes))}@else if info.updated>0{(clock(info.updated).chars().take(10).collect::<String>())}
                    }
                }
            }
            p.shop-description{(if hit.description.is_empty(){if info.clients{"客户端与服务端均需安装"}else{"详细说明请查看创意工坊"}}else{hit.description.as_str()})}
            div.shop-bottom{
                div{
                    @if !badge.is_empty(){span class=(if changed{"mod-health due"}else{"mod-health ok"}){i{}(badge)}}
                    @else if hit.subscriptions>0{
                        span{(if hit.subscriptions>=10000{format!("{:.1} 万",hit.subscriptions as f64/10000.)}else{hit.subscriptions.to_string()})" 人订阅"}
                    }@else{span{"Steam 工坊"}}
                    @if info.clients{small{"客户端也需安装"}}
                }
                @if ready&&!changed{
                    (button("shop-config",id,"tune","配置","small",s.locked()||job.busy||s.busy))
                }@else{
                    (button("shop-add",id,if lab||installed&&!changed{"plus"}else{"download"},if doing{"下载中…"}else{label},"small primary",frozen||doing||lab&&selected))
                }
            }
        }
    }
}
fn store(s: &Page) -> Markup {
    let sort = if s.shop_sort.is_empty() {
        "relevance"
    } else {
        &s.shop_sort
    };
    let r = &s.room;
    let target = if r.same_mods && r.caves {
        "地面 + 洞穴"
    } else {
        world(s.world)
    };
    html! {
        section.panel.shop-bar{
            div.shop-line{
                label.mod-search{(icon("search"))input type="search" maxlength="160" placeholder="模组名称、工坊 ID 或链接" data-input="shop_term" aria-label="搜索创意工坊" value=(&s.shop_term);}
                select data-input="shop_sort" aria-label="搜索结果排序" disabled[s.shop_pending]{
                    @for (value,name) in [("relevance","综合排序"),("popular","近期热门"),("subscribed","订阅最多"),("recent","最新发布")]{
                        option value=(value) selected[value==sort]{(name)}
                    }
                }
                (button("shop-search","1","search",if s.shop_pending{"搜索中…"}else{"搜索工坊"},"primary",s.shop_pending))
            }
            div.shop-info{
                @if !r.same_mods&&r.caves{(tabset("shard",&["地面","洞穴"],s.world))}
                @else{span{(icon("grid"))(target)}}
                @if s.summary.lab{p{"本机演示可加入草稿。连接 Ubuntu 原生面板后可直接下载。"}}
                @else if !s.summary.ready{p{"请先到更新中心安装专服。"}}
                @else{p{"仅添加可信模组。下载完成后会自动保存并启用。"}}
            }
        }
        @if s.creating||s.dirty{(hint("保存房间配置后即可添加模组。",false))}
        @else if !s.summary.active.is_empty(){(hint("可继续浏览。下载前请先保存并停止全部房间。",false))}
        @if !s.shop_message.is_empty(){(hint(&s.shop_message,true))}
        @if s.shop_pending{
            div.panel.shop-empty{(empty("search","正在查询 Steam 创意工坊","只搜索饥荒联机版公开模组"))}
        }@else if let Some(p)=&s.shop_page{
            div.shop-results{
                h2{(if s.shop_last_term.is_empty(){"浏览模组".to_owned()}else{format!("“{}”",s.shop_last_term)})small{(p.total)" 个结果"}}
                (pagination(s,p))
            }
            @if p.hits.is_empty(){
                div.panel{(empty("search","没有找到公开模组","可尝试其他关键词，或直接粘贴单个模组链接"))}
            }@else{
                div.mod-grid.shop-grid{@for hit in &p.hits{(result(s,hit))}}
                div.shop-end{(pagination(s,p))}
            }
        }@else if s.shop_message.is_empty(){
            div.panel.shop-empty{
                div.shop-intro{
                    h2{"探索创意工坊"}
                    p{"输入模组名称、链接或 ID，也可以从近期热门开始。"}
                }
                (button("shop-search","1","grid","浏览热门模组","small",false))
            }
        }
    }
}
