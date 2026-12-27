use super::*;
fn pill(text: &str, tone: &str) -> Markup {
    html! {span class=(format!("up-pill {tone}")){i{}(text)}}
}
fn item(
    icon_name: &str,
    heading: &str,
    sub: &str,
    state: Markup,
    buttons: Markup,
    detail: Markup,
) -> Markup {
    html! {
        section.up-item data-component=(icon_name){
            div.up-line{
                span class=(format!("up-icon {icon_name}")){@if icon_name=="download"{img src="/icon.svg" alt="" width="42" height="42";}@else{(icon(icon_name))}}
                div.up-label{div.row{h2{(heading)}(state)}p{(sub)}}
            }
            div.up-detail{(detail)}
            div.up-actions{(buttons)}
        }
    }
}
fn steam_controls(s: &Page) -> Markup {
    let job = &s.summary.maintenance;
    let current = if s.download_profile.is_empty() {
        "auto"
    } else {
        &s.download_profile
    };
    html! {
        @if job.busy && job.op=="install" {
            div.up-result.steam-download {
                div.row.between {strong{(&job.stage)} span{(&job.steam_mode)}}
                @if let Some(p)=&job.steam_progress {
                    progress max=(p.total) value=(p.done) aria-label=(&p.phase) {}
                    div.row.between {
                        span{(format!("{:.1} / {:.1} MiB",p.done as f64/1048576.,p.total as f64/1048576.))}
                        @if p.idle >= 16 {
                            span{(format!("已 {} 秒无进度，满 3 分钟将结束本次尝试",p.idle))}
                        } @else if p.rate>0 {
                            span{(format!("进度速率 {:.2} MiB/s · 预计还需 {} 分钟",p.rate as f64/1048576.,p.total.saturating_sub(p.done).div_ceil(p.rate).div_ceil(60).max(1)))}
                        }
                    }
                    @if p.phase=="下载专服" {p{"速率按 Steam 已处理字节估算，可能包含解压数据。关闭网页后下载继续。"}}
                    @else{p{"这一步主要使用本机磁盘。请等待完成。"}}
                }
            }
        } @else {
            div.up-fine.steam-select {
                span{"专服下载"}
                div.steam-presets role="group" aria-label="SteamCMD 下载方式" {
                    @for (id,label) in [("auto","多源加速"),("http1","兼容模式"),("stock","Steam 默认")] {
                        button type="button" data-act="steam-profile" data-id=(id) aria-pressed=(if current==id{"true"}else{"false"}) disabled[job.busy||s.busy]{(label)}
                    }
                }
                p{(match current {
                    "http1"=>"优先使用 HTTP/1.1 下载，适合多源模式频繁停顿的线路。",
                    "stock"=>"使用 SteamCMD 的原始连接设置，适合对比或回退。",
                    _=>"尝试更多 Steam 官方下载源，下载卡住时切换兼容模式重试一次。"
                })}
            }
        }
    }
}
pub(super) fn center(s: &Page) -> Markup {
    let j = &s.summary.maintenance;
    let cloud = &j.panel;
    let p = &s.summary.package;
    let frozen = j.busy || s.busy || !s.summary.active.is_empty();
    let lab = s.summary.lab;
    let ready = s.summary.ready;
    let room = &s.room;
    let all = room.enabled_mods().count();
    let have = room
        .enabled_mods()
        .filter(|m| j.mods.contains_key(&m.id))
        .count();
    let recover = s.summary.availability.contains("模组更新中断");
    let job = match j.op.as_str() {
        "panel-check" => "面板检查",
        "panel-update" => "面板更新",
        "panel-rollback" => "面板恢复",
        "install" => "专服安装",
        "check" => "版本检查",
        "details" => "工坊资料",
        "add" => "添加工坊模组",
        "mods" | "auto" => "工坊同步",
        "upgrade" => "引擎更新",
        "rollback" => "版本回退",
        _ => "维护记录",
    };
    let version = if !p.build.is_empty() {
        p.build.as_str()
    } else {
        &s.status.version
    };
    html! {
        @if lab{
            (hint("本机为离线演示环境，可以检查 StarveJIT 正式版。安装专服、同步工坊模组和切换引擎版本需在 Ubuntu 原生版操作。",false))
        }@else if !s.summary.active.is_empty()&&!j.busy{
            (hint("有房间正在运行，可以检查面板版本。更新前请先保存世界并停止所有房间。",false))
        }
        @if !s.summary.ready&&(lab||recover){(hint(&s.summary.availability,true))}
        article.up-panel{
            div.up-head{
                div.row{(icon("machine")) strong{(if lab{"Ubuntu 虚拟机"}else{"Ubuntu · x86-64"})}}
                span{(if lab{"本机离线".to_string()}else if j.disk_mib==0{"低优先级 · 串行下载".to_string()}else{format!("数据盘可用 {:.1} GiB",j.disk_mib as f64/1024.)})}
            }
            @if !lab {
                (item("download","营火管理面板",
                    &format!("当前 v{} · GitHub 正式版 · {}",s.summary.version,cloud.mirror),
                    if !cloud.managed {pill("手动部署","")}
                    else if s.panel_switch || !cloud.pending.is_empty(){pill("正在更新","doing")}
                    else if cloud.release.as_ref().is_some_and(|r|r.newer){pill("有新版本","warn")}
                    else if cloud.release.is_some(){pill("已是最新","ok")}
                    else{pill("云端托管","ok")},
                    html!{
                        @if cloud.managed{
                            (button("maintain","panel-check","refresh","检查更新","small",j.busy||s.busy||s.panel_switch))
                            (button("maintain","panel-update","download","一键更新","small primary",frozen||s.dirty||s.panel_switch||cloud.release.as_ref().is_some_and(|r|!r.newer)))
                        }
                    },
                    html!{
                        div.up-fine{
                            @if cloud.managed {
                                span{"只更新面板程序，保留存档、模组、配置和密钥。"}
                            }@else{
                                span{"手动运行的面板需通过终端升级。"}
                            }
                            a.shop-link href="https://github.com/gatew064-eng/dst-server-panel/releases/latest" target="_blank" rel="noopener noreferrer"{"发布说明"(icon("out"))}
                        }
                        @if cloud.managed && cloud.self_signed {
                            div.up-fine.camp-tls {
                                span{"当前为自签名证书，浏览器会提示身份未验证。"}
                                @if cloud.host_tools {code{"sudo campfire https"}}
                                a.shop-link href="https://github.com/gatew064-eng/dst-server-panel/blob/main/docs/CONNECT.md#公网证书" target="_blank" rel="noopener noreferrer"{(if cloud.host_tools{"证书说明"}else{"安装证书工具"})(icon("out"))}
                            }
                        }
                        @if let Some(r)=&cloud.release {
                            @if r.newer { div.up-result{
                                div{strong{"可更新至 v"(&r.version)}
                                    p{(format!("下载 {:.1} MiB · 切换时网页自动重连，验证失败将恢复原版",r.size as f64/1048576.))}
                                }
                            } }
                        }
                        @if !cloud.pending.is_empty()||s.panel_switch{
                            div.up-result{div{strong{"面板更新中"}
                                p{(if s.unavailable || !cloud.pending.is_empty() {"正在重新连接并验证登录，请保留此页面。"}else{&j.stage})}
                            }}
                        }@else if !cloud.notice.is_empty()||!cloud.previous.is_empty(){
                            div class=(if cloud.reverted{"up-result up-warning"}else{"up-result"}){
                                div{p{(if cloud.notice.is_empty(){"可恢复上个面板版本，世界进度保持不变。"}else{&cloud.notice})}}
                                @if !cloud.previous.is_empty(){
                                    (button("maintain","panel-rollback","backup",&format!("恢复 v{}",&cloud.previous),"small",frozen||s.dirty))
                                }
                            }
                        }
                    }
                ))
            }
            (item("machine","饥荒联机版专用服务器",
                &if lab{"沿用本机镜像中的 Linux 专服".to_string()}else if !ready{"通过 SteamCMD 匿名安装 · App 343050".to_string()}else{format!("构建 {version} · App 343050")},
                if ready{pill("已就绪","ok")}else if recover{pill("待恢复","warn")}else{pill("待安装","warn")},
                html!{
                    @if lab{(button("info","","info","环境信息","small",s.busy))}
                    @else{
                        (button("maintain","install",if ready{"refresh"}else{"download"},if ready{"更新专服"}else if s.summary.availability.contains("尚未完成"){"继续安装"}else{"一键安装"},if ready{"small"}else{"small primary"},frozen||!j.steam_hint.is_empty()||recover))
                    }
                },
                html!{
                    @if !lab{
                        div.up-fine{
                            span{(if j.steam_ready{"SteamCMD 已就绪"}else{"安装时自动准备 SteamCMD"})}
                            code{(&j.server_dir)}
                        }
                        (steam_controls(s))
                        @if !j.steam_hint.is_empty(){
                            div.up-warning{(&j.steam_hint)@if j.steam_hint.contains("Ubuntu"){
                                code{"sudo apt-get update && sudo apt-get install -y ca-certificates curl libc6-i386 lib32gcc-s1 lib32stdc++6"}
                            }}
                        }
                    }
                }
            ))
            (item("cpu","StarveJIT 上游版",
                &format!("当前 v{} · 内置 v{}",p.version,SJ_VERSION),
                if !p.installed{pill("待修复","warn")}else if !p.issue.is_empty()&&ready{pill("不匹配","warn")}else if lab||!ready{pill("运行库已校验","ok")}else{pill("兼容","ok")},
                html!{
                    @if !lab&&!p.previous.is_empty(){(button("maintain","rollback","backup",&format!("回退 v{}",p.previous),"small",frozen))}
                    (button("maintain","check","refresh","检查新版","small",frozen))
                },
                html!{
                    @if !lab {p.tuning-note{"这里仅管理上游版。营火版随面板发布，在房间的引擎设置中单独选择和修复。"}}
                    div.up-fine{span{"已支持的构建"}
                        a.shop-link href=(format!("https://github.com/f1sherb0y/StarveJIT/releases/tag/v{}",p.version)) target="_blank" rel="noopener noreferrer"{"官方发布页"(icon("out"))}
                        div.up-builds{
                            @for build in &p.builds{span class=(if build==version&&p.issue.is_empty(){"matched"}else{""}){(build)}}
                        }
                    }
                    @if !p.issue.is_empty()&&ready||!p.installed{
                        div.up-warning{(&p.issue)}
                    }
                    @if !p.installed{(button("repair","","refresh","恢复内置运行库","small",frozen))}
                    @if let Some(c)=&j.release{
                        div.up-result{
                            div{strong{"正式版 v"(&c.version)" · "(if c.newer{"发现新版"}else if c.version==p.version{"已是当前版本"}else{"保留本机版本"})}
                                p{(&c.message)}
                                @if c.newer{p{"支持构建 " (c.builds.join(" · "))}}
                            }
                            @if !lab&&c.newer{
                                (button("maintain","upgrade","download","安装新版","small primary",frozen||!c.compatible||!ready))
                            }
                        }
                    }
                }
            ))
            (item("mods","创意工坊",
                &if room.id==0{"创建房间后可同步模组".into()}else{format!("{} · 已安装 {have} / {all} 个启用的模组",room.name)},
                if lab{pill("离线镜像","")}else if room.auto_mods{pill("开服前同步","ok")}else{pill("手动同步","")},
                html!{
                    (button("go","mods","tune","模组管理","small",s.busy||room.id==0))
                    @if !lab{(button("maintain","mods","refresh",if recover{"恢复同步"}else{"立即同步"},"small",frozen||(!recover&&(!ready||all==0||!j.steam_hint.is_empty()))))}
                },
                html!{
                    @if all>0{
                        div.up-fine{
                            span{(if room.caves{"地面与洞穴合并清单"}else{"地面清单"})}
                            @if all>have{
                                span.up-missing{(all-have)" 个待下载"}
                            }@else{span{"文件已就绪"}}
                        }
                    }
                }
            ))
        }
        article.panel.up-log aria-live="polite"{
            div.up-head{
                div.row{(icon("clock"))strong{"最近任务"}}
                @if j.busy{(pill("执行中","doing"))}
                @else if !j.stage.is_empty(){(if j.failed{pill("未完成","warn")}else{pill("已完成","ok")})}
            }
            @if j.stage.is_empty(){
                p.up-idle{"暂无维护任务。安装和更新逐项执行，不会定时唤醒游戏进程。"}
            }@else{
                div.up-event{
                    div{
                        strong{(job)}
                        p class=(if j.failed{"up-error"}else{""}){(&j.stage)}
                    }
                    @if j.busy&&j.cancellable{(button("maintain","cancel","x","取消任务","small",s.busy))}
                }
                @if !j.entries.is_empty(){
                    ol.up-steps{
                        @for entry in j.entries.iter().rev().filter(|e|**e!=j.stage).take(4){li{(entry)}}
                    }
                }
            }
        }
    }
}
