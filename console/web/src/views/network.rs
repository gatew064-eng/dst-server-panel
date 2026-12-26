//! The panel can prove a local binding, never Internet reachability.
use super::*;

fn result(s: &Page, i: usize) -> (&'static str, &'static str) {
    let port = s.room.world[i].port;
    let Some(sh) = s
        .status
        .shards
        .get(i)
        .filter(|sh| s.status.active && sh.pid != 0)
    else {
        return ("", "未运行");
    };
    if sh.game_port != 0 && sh.game_port != port {
        return ("bad", "端口配置已变，请刷新");
    }
    match s
        .sockets
        .iter()
        .find(|v| v.pid == sh.pid && v.port == port)
        .map(|v| v.binding)
    {
        None if sh.state == "starting" => ("", "分片启动中"),
        None => ("", "等待检查"),
        Some(Binding::Unknown) => ("", "系统未提供端口信息"),
        Some(Binding::Local) => ("bad", "仅本机回环"),
        Some(Binding::Unbound) => ("bad", "未发现分片绑定"),
        Some(Binding::Bound) => ("ok", "本机已绑定"),
    }
}
pub(super) fn card(s: &Page) -> Markup {
    let r = &s.room;
    let st = &s.status;
    let primary = st.shards.first().filter(|sh| st.active && sh.pid != 0);
    let (name, details) = if s.summary.lab {
        ("本地离线环境", "此环境仅用于本机验证，无法通过公网加入。")
    } else if r.offline && r.lan {
        (
            "离线 · 仅局域网",
            "准备公网开服时，在网络与权限中关闭这两项。",
        )
    } else if r.offline {
        ("离线模式", "公网开服需要关闭离线模式。")
    } else if r.lan {
        ("仅局域网", "房间不会展示在公共房间列表中。")
    } else if !st.active {
        ("公网模式", "配置已保存，启动房间后再检查联机。")
    } else if primary.is_none_or(|sh| sh.state != "ready") {
        ("公网模式", "等待地面分片就绪后检查游戏端口。")
    } else if primary.is_some_and(|sh| sh.registered) {
        ("收到注册消息", "还需从另一条网络实际加入，验证公网连通性。")
    } else {
        (
            "公网模式",
            "暂未观察到注册消息，可查看日志并从外网尝试加入。",
        )
    };
    html! {
        section.panel.net-panel{
            div.net-summary{
                span.net-symbol{(icon("shield"))}
                div.net-copy{strong{(name)}p{(details)}}
                @if !s.summary.lab{
                    button.btn.small type="button" data-act="network" aria-expanded=(s.network_open) aria-controls="net-details"{
                        (if s.network_open{"收起"}else{"联机检查"})(icon(if s.network_open{"x"}else{"right"}))
                    }
                }
            }
            @if s.network_open && !s.summary.lab{
                @let location=win().location();
                @let port=location.port().ok().filter(|p|!p.is_empty()).unwrap_or_else(|| if location.protocol().as_deref()==Ok("https:"){"443".into()}else{"80".into()});
                div id="net-details"{
                    div.net-rows{
                        @for i in 0..(if r.caves {2}else{1}) {
                            @let (tone,value)=result(s,i);
                            div.net-binding{
                                span{(icon(if i==0{"tree"}else{"cave"}))(world(i))}
                                code{"UDP "(r.world[i].port)}
                                strong class=(tone){(value)}
                            }
                        }
                        div.net-binding{
                            span{(icon("shield"))"面板"}
                            code{"TCP "(port)}
                            strong{"仅管理员"}
                        }
                    }
                    div.net-help{
                        @if s.checked_at>0{p{"最近检查 "(clock(s.checked_at))"。端口结果仅代表当时的本地绑定。"}}
                        @if r.group_only{p class="net-alert"{"仅 Steam 群组成员可加入，请确认朋友在对应群组中。"}}
                        ol{
                            li{"公网房间需要关闭离线模式和仅局域网，保存并启动后等待世界就绪。"}
                            li{"安全组与主机防火墙需允许玩家来源访问上方游戏 UDP 端口。面板只供管理，分片通信端口 "(r.master_port)" 保持内网使用。"}
                            li{"请朋友使用不同网络，在游戏中搜索房间名或用地面端口直连。"
                                @if r.caves{"进服后再往返洞穴。"}
                                "本地端口检查无法验证云防火墙或账号认证。"}
                        }
                    }
                    div.net-actions{
                        (button("network-settings","","tune","网络与权限","small",false))
                        (button("go","logs","logs","运行日志","small",false))
                        (button("inspect-network","","refresh","检查本机端口","small primary",s.busy||!st.active||primary.is_none()))
                    }
                }
            }
        }
    }
}
