//! Shared navigation for the sidebar, narrow screens and keyboard search.
use super::*;

fn allowed(s: &Page, key: &str) -> bool {
    (!matches!(key, "access" | "backup" | "updates") || s.owner())
        && (matches!(key, "rooms" | "access" | "updates") || s.room.id != 0 || s.creating)
}
fn group(index: usize) -> &'static str {
    match index {
        0..=1 => "工作台",
        2..=6 => "房间管理",
        _ => "运维",
    }
}
fn brand() -> Markup {
    html! {
        div.brand{
            img width="44" height="44" src="/icon.svg" alt="";
            div{strong{"营火"} small{"CAMPFIRE"}}
        }
    }
}
fn theme() -> Markup {
    html! {
        div.appearance{
            (tool("appearance","dark","moon","切换至深色模式"))
            (tool("appearance","light","sun","切换至浅色模式"))
        }
    }
}
pub(super) fn entry(s: &Page) -> Markup {
    html! {
        main.entry{
            section.login{
                div.login-cover{
                    (brand())
                    div.welcome{
                        h2{"点起营火，" br; "等朋友们回来过冬。"}
                        p{"饥荒联机版专用服务器管理面板"}
                    }
                }
                div.login-main{
                    div.login-tools{(theme())}
                    div.login-form{
                        div.login-sign{img width="54" height="54" src="/icon.svg" alt="";}
                        h1{(if s.loading{"正在连接…"}else{"登录管理台"})}
                        p.login-sub{"管理房间、模组与世界存档"}
                        @if !s.loading{
                            label.field{
                                span{"管理密钥"}
                                div.credential{(icon("key"))
                                    input data-input="login" type="password" autocomplete="off" placeholder="粘贴你的访问密钥" value=(&s.text);
                                }
                            }
                            (button("login","","","登录营火","primary wide",false))
                            div.login-help{
                                (icon("info"))
                                div{
                                    strong{"找不到密钥？"}
                                    p{"管理员可在服务器终端运行 " code{"sudo campfire key"} " 查看。其他成员请向管理员索取。"}
                                }
                            }
                        }
                    }
                    small.login-version{"Campfire  /  v"(env!("CARGO_PKG_VERSION"))}
                }
            }
        }
    }
}
pub(super) fn rail(s: &Page) -> Markup {
    html! {
        aside id="site-rail" class=(if s.drawer{"rail shown"}else{"rail"}) aria-label="主菜单"{
            (brand())
            (tool("close","","x","收起菜单"))
            nav aria-label="面板页面"{
                @for (i,(key,img,name)) in NAV.iter().enumerate(){
                    @if matches!(i,0|2|7) && NAV[i..].iter().enumerate().take_while(|(j,_)|group(i+j)==group(i)).any(|(_,entry)|allowed(s,entry.0)){
                        div.nav-label{(group(i))}
                    }
                    @if allowed(s,key){
                        button type="button" class=(if s.route==*key{"nav selected"}else{"nav"}) data-act="go" data-id=(key)
                            title=(name) aria-label=(name) aria-current=(if s.route==*key{"page"}else{"false"}){
                            (icon(img)) span{(name)}
                            @if *key=="rooms"{small{(s.summary.room_index.len())}}
                            @if *key=="updates"&&s.summary.maintenance.busy{small{"进行中"}}
                        }
                    }
                }
            }
            div.rail-end{
                button.system data-act="info" title="运行环境" aria-label="查看运行环境"{
                    span.host-icon{(icon("machine")) i class=(if s.summary.ready{"lamp"}else{"lamp warnlamp"}){}}
                    span{strong{(if s.summary.lab{"Ubuntu 虚拟机"}else{"Ubuntu 原生"})}
                        small{(if !s.summary.ready{"查看未就绪原因"}else if s.summary.lab{"本地离线"}else{"本机管理"})}
                    }
                    (icon("right"))
                }
                div.rail-footer{span{"营火  v"(&s.summary.version)} (tool("logout","","logout","退出登录"))}
            }
        }
        @if s.drawer{button.scrim data-act="close" aria-label="关闭侧栏"{}}
    }
}
pub(super) fn top(s: &Page) -> Markup {
    html! {
        header.top{
            div.row.breadcrumb{
                div.hamburger{(tool("drawer","","menu","打开菜单"))}
                div.fold{(tool("fold","","sidebar","展开或收起侧栏"))}
                span.crumb{"管理台"} (icon("right")) strong{(label(&s.route))}
            }
            div.row.top-tools{
                button.tool.jump-toggle type="button" data-act="jump" title="快速前往 · Ctrl K" aria-label="快速前往" aria-keyshortcuts="Control+k Meta+k"{
                    (icon("search")) span{"快速前往"} kbd{"Ctrl K"}
                }
                @if !s.summary.room_index.is_empty(){
                    label.room-picker{(icon("room"))
                        select data-input="select-room" aria-label="切换房间"{
                            @if s.creating{option selected disabled{"正在新建房间"}}
                            @for r in &s.summary.room_index{option value=(r.id) selected[s.room.id==r.id]{(&r.name)}}
                        }(icon("down"))
                    }
                }
                (tool("refresh","","refresh","刷新当前页面"))
                (theme())
                div.divider{}
                button.profile data-act="info" title=(&s.summary.account) aria-label="账户与运行环境"{
                    span.avatar{(&s.summary.account.chars().next().unwrap_or('管'))} span{(&s.summary.account)}
                }
            }
        }
    }
}
pub(super) fn dock(s: &Page) -> Markup {
    // A room editor already has a sticky save bar. Never cover it.
    if s.room.id == 0
        || s.creating
        || matches!(
            s.route.as_str(),
            "engine" | "settings" | "world" | "mods" | "players"
        )
    {
        return html! {};
    }
    html! {
        div.dock role="navigation" aria-label="常用页面"{
            @for (key,glyph,name) in [("overview","home","概览"),("rooms","room","房间"),("mods","mods","模组"),("logs","logs","日志")]{
                button type="button" data-act="go" data-id=(key) aria-current=(if s.route==key{"page"}else{"false"}){(icon(glyph))(name)}
            }
            button type="button" data-act="drawer" aria-expanded=(s.drawer){(icon("menu"))"更多"}
        }
    }
}
fn keywords(key: &str) -> &'static str {
    match key {
        "overview" => "性能 玩家延迟 CPU 内存 长帧 首页",
        "engine" => "JIT 引擎优化 主线程 分配 内存",
        "settings" => "网络 权限 密码",
        "world" => "地面 洞穴 世界生成 端口 季节 资源 生物 威胁 环境 天气 地图 规则",
        "mods" => "mod 创意工坊 workshop",
        "updates" => "安装 升级 版本 下载 steamcmd",
        "backup" => "还原 存档",
        "players" => "名单 管理员 踢人",
        "access" => "成员 授权",
        _ => "",
    }
}
pub(crate) fn matches(s: &Page) -> Markup {
    let text = s.text.trim().to_lowercase();
    let mut found = 0;
    html! {
        @for (i,(key,glyph,name)) in NAV.iter().enumerate(){
            @if allowed(s,key) && format!("{name} {key} {}",keywords(key)).to_lowercase().contains(&text){
                @let _={found+=1;};
                button type="button" class="jump-item" data-act="go" data-id=(key){
                    (icon(glyph)) span{(name)} small{(group(i))} (icon("enter"))
                }
            }
        }
        @if found==0{ p.jump-empty{"没有找到页面，请换个关键词。"} }
    }
}
pub(super) fn jump(s: &Page) -> Markup {
    html! {
        div.overlay.jump-layer{
            section.dialog.jump-box role="dialog" aria-modal="true" aria-label="快速前往"{
                div.jump-search{
                    (icon("search"))
                    input type="search" data-input="jump" value=(&s.text) placeholder="输入页面名或关键词" aria-label="查找页面" autocomplete="off" maxlength="48";
                    (tool("close","","x","关闭搜索"))
                }
                div id="jump-results"{(matches(s))}
                div.jump-help{span{"↑ ↓ 选择"} span{"Enter 前往"} span{"Esc 关闭"}}
            }
        }
    }
}
