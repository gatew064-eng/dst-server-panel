use super::settings::{input, select};
use super::*;
pub(crate) fn binary(o: &ModOption) -> bool {
    o.list_defaults.is_none()
        && o.choices.len() == 2
        && o.choices[0].1 != o.choices[1].1
        && o.choices.iter().all(|(label, value)| {
            value.is_boolean() && !label.trim().is_empty() && label.chars().count() <= 6
        })
}
pub(super) fn options(s: &Page, cfg: &std::collections::BTreeMap<String, Value>) -> Markup {
    let query = s.option_search.trim().to_lowercase();
    let matches: Vec<_> = s
        .options
        .iter()
        .enumerate()
        .filter(|(_, opt)| {
            (!s.configured_only || cfg.contains_key(&opt.key))
                && (s.option_group.is_empty() || opt.group == s.option_group)
                && (query.is_empty()
                    || format!("{} {} {} {}", opt.title, opt.key, opt.group, opt.help)
                        .to_lowercase()
                        .contains(&query))
        })
        .collect();
    let page = s.option_page.min(matches.len().saturating_sub(1) / BATCH);
    html! {
        (pager("option-page",page,matches.len()))
        div.grid2.option-list{
            @for &(i,opt) in matches.iter().skip(page*BATCH).take(BATCH){
                @let current=cfg.get(&opt.key);
                @let custom=current.is_some()&&!opt.choices.iter().any(|(_,v)|Some(v)==current);
                @if !custom && binary(opt) {
                    div.field.boolean-field data-configured=(current.is_some()){
                        @if !opt.group.is_empty(){small.option-group{(&opt.group)}}
                        span title=(&opt.key){(&opt.title)}
                        div.binary-switch role="group" aria-label=(&opt.title){
                            button type="button" data-act="pick-bool" data-id=(format!("{i}:default")) title=(format!("使用默认值 {}",opt.default)) aria-pressed=(current.is_none()){"默认"}
                            @for (idx,(label,value)) in opt.choices.iter().enumerate(){
                                button type="button" data-act="pick-bool" data-id=(format!("{i}:{idx}")) aria-pressed=(current==Some(value)){(label)}
                            }
                        }
                        @if !opt.default.is_empty(){small.bool-default{"默认 · "(&opt.default)}}
                        @if !opt.help.is_empty(){small.option-help title=(&opt.help){(&opt.help)}}
                    }
                }@else{
                label.field data-configured=(current.is_some()){
                    @if !opt.group.is_empty(){small.option-group{(&opt.group)}}
                    span title=(&opt.key){(&opt.title)}
                    @if let Some(defaults)=&opt.list_defaults{
                        @let lines=current.and_then(Value::as_array).and_then(|a|a.iter().map(|v|v.as_str().map(String::from)).collect::<Option<Vec<_>>>());
                        @if current.is_some()&&lines.is_none(){
                            small.option-help{"已有自定义结构。请使用高级 JSON 查看。"}
                        }@else{
                            textarea.option-values data-input=(format!("listvalue-{i}")) rows="5" spellcheck="false"{(lines.as_ref().unwrap_or(defaults).join("\n"))}
                            small.option-help{(if opt.incomplete{"候选项需要游戏环境。已读取默认列表，每行一项。"}else{"每行一个值，清空表示空列表。"})}
                            (button("list-reset",&i.to_string(),"refresh","恢复默认列表","small quiet",false))
                        }
                    }@else{
                    select data-input=(format!("option-{i}")){
                        option value="" selected[current.is_none()]{"默认" @if !opt.default.is_empty(){" · "(&opt.default)}}
                        @if custom{option disabled selected{"自定义值 · 查看高级 JSON"}}
                        @for (k,(name,v)) in opt.choices.iter().enumerate(){option value=(k) selected[current==Some(v)]{(name)}}
                    }
                    }
                    @if !opt.help.is_empty(){small.option-help title=(&opt.help){(&opt.help)}}
                }
                }
            }
        }
        @if matches.is_empty(){p.helper id="option-empty"{(if s.configured_only{"当前范围内没有单独设置的选项。"}else{"未找到匹配的配置项。"})}}
    }
}
fn confirm(key: &str) -> (&'static str, &'static str, &'static str) {
    match key{
        "panel-update"=>("更新营火管理面板","从项目的 GitHub 正式版下载并校验程序。只重启管理面板，存档、模组、房间配置和密钥保持不变。页面会自动重连，启动失败将恢复原版。","确认更新"),
        "panel-rollback"=>("恢复上一版面板","仅切换管理程序，保留现在的世界和设置。切换后页面会自动重连。","恢复版本"),
        "install"=>("更新官方专服","SteamCMD 将更新选定目录中的官方文件。更新后如暂不兼容 StarveJIT，可切回原版。已保存的房间和存档仍在数据目录中。","更新专服"),
        "upgrade"=>("安装 StarveJIT 正式版","核对下载摘要和当前游戏程序后切换。原版本会保留用于回退。","下载并安装"),
        "rollback"=>("恢复上一个引擎","仅在上一个版本仍支持当前专服时切换，保留房间和存档。","恢复版本"),
        "repair-bundled"=>("恢复内置引擎","将重新写入内置版本并切换运行库。若当前游戏构建不受支持，仍需切回原版。","恢复内置版"),
        "cancel"=>("取消本次任务","中断安装时将保留 Steam 下载进度。取消开服前同步也会中止本次启动。","取消任务"),
        "stop"=>("停止房间","将保存进度，依次关闭洞穴和地面。在线玩家会断开连接。","保存并停止"),
        "stop-shard"=>("关闭洞穴","洞穴停止期间传送门不可用，请先让所有玩家返回地面。地面继续运行，重新启动洞穴时可能发生进度同步。","关闭洞穴"),
        "restart"=>("重启房间","保存存档后重启两个已启用的世界。在线玩家会断开连接。","确认重启"),
        "archive"=>("归档房间","从房间列表中移出，保留配置、存档和备份。需要时可从已归档列表恢复。","确认归档"),
        "remove-mod"=>("移除模组","保存后，两个世界将同时移除此模组及其配置。已安装文件会保留。","移除模组"),
        "remove-member"=>("移除名单记录","将从当前房间的玩家名单中移除此记录。保存后生效。","确认移除"),
        "kick"=>("移出玩家","将断开选中玩家的连接，不会加入黑名单。","确认移出"),
        "drop"=>("放弃未保存的修改","继续操作会丢失当前草稿。要保留修改，请取消并保存配置。","放弃修改"),
        "revoke"=>("撤销访问密钥","使用该密钥的用户将无法继续操作管理台。","撤销授权"),
        "restore"=>("恢复为新房间","将复制此备份并使用新的分片密钥和默认端口。不会覆盖原房间，联网时请重新填写令牌。","确认恢复"),
        "exit"=>("退出管理服务","所有运行中的房间都会保存并关闭。若只想离开网页，请选「退出登录」。云端关闭后需在服务器运行 sudo campfire start。","安全退出"),
        "preset-reset"=>("恢复标准预设","将清除当前分片的世界生成设置，包括已导入的完整数据。不会删除存档。","恢复预设"),
        _=>("确认操作","请确认后继续。","确认")
    }
}
pub fn dialog(s: &Page) -> Markup {
    let mode = s.modal.as_str();
    let (caption, desc, yes) = match mode {
        "confirm" => confirm(&s.action),
        "backup" => ("新建备份", "保存当前配置和已有存档。", "创建备份"),
        "announce" => ("发布房间公告", "公告将发送到已启动的游戏房间。", "发送公告"),
        "member" => (
            if s.selection.is_empty() {
                "添加玩家"
            } else {
                "编辑玩家"
            },
            "",
            "应用到草稿",
        ),
        "mod" => (
            if s.selection.is_empty() {
                "添加模组"
            } else {
                "编辑模组"
            },
            "",
            "应用到草稿",
        ),
        "lua-mod" => (
            "批量编辑模组",
            "该表将替换当前世界的启用清单。只接受数据表，不能执行代码。",
            "应用到草稿",
        ),
        "lua-world" => (
            "编辑世界配置",
            "支持 worldgenoverride.lua 与 leveldataoverride.lua 的纯数据表。",
            "应用到草稿",
        ),
        "preview" => (
            "配置文件预览",
            "基于当前草稿生成标准目录内容。凭据已隐藏，本机虚拟机将强制使用离线模式和本地模组。",
            "",
        ),
        "export" => (
            "导出房间配置",
            "配置包包括房间配置、地图、模组参数和玩家名单。不包含游戏本体、模组文件和存档。",
            "",
        ),
        "key" => ("创建访问密钥", "请选择允许访问的房间。", "创建密钥"),
        "issued" => ("访问密钥已创建", "密钥仅此处显示一次，请妥善保管。", ""),
        "info" => ("管理服务", "", ""),
        _ => ("", "", ""),
    };
    let wide = matches!(mode, "lua-mod" | "lua-world" | "preview") || mode == "mod";
    html! {
        div.overlay{
            section class=(if wide{"dialog large"}else{"dialog"}) data-modal=(mode) role="dialog" aria-modal="true" aria-label=(caption){
                div.dialog-head{
                    @if mode=="mod"{
                        div.mod-dialog-title{
                            span{(illustration(if s.mod_id.is_empty(){"crate"}else{"book"}))}
                            div{h2{(caption)} @if !s.mod_name.is_empty(){p{(&s.mod_name)}}}
                        }
                    }@else{h2{(caption)}}
                    (tool("close","","x","关闭弹窗"))
                }
                div.dialog-body id="dialog-body"{
                    @if !desc.is_empty(){p.desc{(desc)}}
                    @match mode{
                        "backup"=>{(input("备份名称","text",&s.text,"选填，默认使用「手动备份」","text"))},
                        "announce"=>{label.field{span{"公告内容"}textarea data-input="text" maxlength="180" rows="4" placeholder="最多 180 字"{(&s.text)}}},
                        "member"=>{
                            (input("玩家编号","text",&s.text,"KU_…","text"))
                            (input("备注","title",&s.title,"选填","text"))
                            (select("名单类型","role",&[("admin","管理员"),("reserved","白名单"),("ban","黑名单")],&s.role))
                        },
                        "mod"=>{
                            div.grid2{
                                (input("创意工坊 ID 或链接","mod_id",&s.mod_id,"例如 1185229307","text"))
                                (input("显示名称","mod_name",&s.mod_name,"选填，可从工坊读取","text"))
                            }
                            div.param-head{
                                strong{(if s.room.same_mods&&s.room.caves{"地面 + 洞穴"}else{world(s.world)}) " · 模组参数"}
                                div.row{
                                    @if !s.mod_advanced&&s.parameter.is_none(){(button("param-add","","plus","添加参数","small",false))}
                                    (button("advanced-mod","","code",if s.mod_advanced{"返回表单"}else{"高级 JSON"},"small quiet",s.parameter.is_some()))
                                }
                            }
                            @if s.mod_advanced{
                                label.field{span{"模组参数 · JSON"}textarea.code rows="8" spellcheck="false" data-input="mod_body"{(&s.mod_body)}}
                                p.helper{"默认参数请保留 {}。可以填写文本、数字、布尔值、数组或嵌套对象。"}
                            }@else{
                                @let cfg=serde_json::from_str::<std::collections::BTreeMap<String,Value>>(&s.mod_body).unwrap_or_default();
                                @if let Some(p)=&s.parameter{
                                    div.param-form{
                                        div.param-fields{
                                            (input("参数名","param_key",&p.key,"与模组说明中的键名一致","text"))
                                            (select("类型","param_kind",&[("bool","开关"),("number","数字"),("text","文本")],&p.kind))
                                            @if p.kind=="bool"{
                                                (select("参数值","param_value",&[("true","开启"),("false","关闭")],&p.value))
                                            }@else{
                                                (input("参数值","param_value",&p.value,if p.kind=="number"{"例如 1.5"}else{"填写文本"},"text"))
                                            }
                                        }
                                        div.row{(button("param-cancel","","","取消编辑","small quiet",false))(button("param-save","","","写入参数","small",false))}
                                    }
                                }@else if !s.options_state.is_empty(){p.helper{(&s.options_state)}}
                                @else if s.options.is_empty()&&cfg.is_empty(){p.helper{"新添加的模组默认采用原始设置。同步后可读取模组支持的选项。"}}
                                @for (key,value) in cfg.iter().filter(|(key,_)|!s.options.iter().any(|v|v.key==**key)){
                                    @let label=match value{Value::Bool(true)=>"开启".to_owned(),Value::Bool(false)=>"关闭".to_owned(),Value::Number(n)=>n.to_string(),Value::String(v)=>v.clone(),_=>"嵌套参数 · 高级 JSON".to_owned()};
                                    div.param-entry{
                                        div{strong{(key)}p{(label)}}
                                        div.row{
                                            @if value.is_string()||value.is_boolean()||value.is_number(){(button("param-edit",key,"tune","编辑","small quiet",s.parameter.is_some()))}
                                            @if s.parameter.is_none(){(tool("param-remove",key,"trash","移除这个参数"))}
                                        }
                                    }
                                }
                                @if !s.options.is_empty(){
                                @if s.options.len()>=8{
                                    div.option-nav{
                                        label.mod-search{(icon("search"))input type="search" data-input="option_search" value=(&s.option_search) placeholder="搜索选项名、分组或参数键" aria-label="搜索配置选项" maxlength="96";}
                                        @if s.options.iter().any(|opt|!opt.group.is_empty()){
                                            select data-input="option_group" aria-label="配置分组"{
                                                option value="" selected[s.option_group.is_empty()]{"全部分组 · "(s.options.len())}
                                                @let mut groups=std::collections::BTreeSet::new();
                                                @for opt in &s.options{
                                                    @if !opt.group.is_empty()&&groups.insert(opt.group.as_str()){
                                                        option value=(&opt.group) selected[s.option_group==opt.group]{(&opt.group)}
                                                    }
                                                }
                                            }
                                        }@else{small{(s.options.len())" 个选项"}}
                                        button.only-set type="button" data-act="only-set" aria-pressed=(s.configured_only) title="仅显示已有自定义值的已识别选项"{
                                            (icon(if s.configured_only{"check"}else{"tune"}))"仅看已设置"
                                        }
                                    }
                                }
                                div id="option-results"{(options(s,&cfg))}
                                }
                            }
                        },
                        "lua-world"|"lua-mod"=>{
                            label.field{span{(world(s.world))" · "(if mode=="lua-mod"{"modoverrides.lua"}else{"世界数据"})}textarea.code rows="15" data-input="text" spellcheck="false"{(&s.text)}}
                        },
                        "preview"=>{
                            @let files=public_files(&s.room,false);
                            div.row.between{
                                select data-input="preview" aria-label="配置文件"{
                                    @for n in files.keys(){option value=(n) selected[*n==s.preview]{(n)}}
                                }
                                (button("copy","","copy","复制","small",false))
                            }
                            pre.code.preview{(files.get(&s.preview).map(String::as_str).filter(|s|!s.is_empty()).unwrap_or("空文件"))}
                        },
                        "export"=>{
                            div.choice{
                                h3{"分享配置"}p{"移除房间密码与令牌，生成新分片密钥，设置为仅局域网和离线。"}
                                (button("download","clean","download","下载安全副本","primary",false))
                            }
                            div.choice{
                                h3{"私有部署"}p{"保留联网设置、房间密码和 Klei 令牌，生成新分片密钥。请勿公开发送。"}
                                (button("download","private","key","下载含凭据的配置","",false))
                            }
                        },
                        "key"=>{
                            (input("授权名称","title",&s.title,"例如 值班管理员","text"))
                            (select("角色","role",&[("viewer","只读"),("operator","运维员")],&s.role))
                            div.checklist{
                                @for r in &s.summary.room_index{
                                    label{input type="checkbox" data-input=(format!("keyroom-{}",r.id)) checked[s.group.contains(&r.id)];(&r.name)}
                                }
                            }
                        },
                        "issued"=>{pre.code.keytext{(&s.text)}(button("copy","","copy","复制密钥","primary",false))},
                        "info"=>{
                            div.identity{img src="/icon.svg" alt="" width="44" height="44";div{h2{"营火 · StarveJIT 专服管理台"}p{"v"(&s.summary.version)" · Rust / WebAssembly"}}}
                            dl.facts{dt{"访问用户"}dd{(&s.summary.account)" · "(role(&s.summary.role))}
                                dt{"运行环境"}dd{(&s.summary.location)}dt{"游戏进程"}dd{"Klei 官方 Linux x64 服务端"}
                                dt{"可用性"}dd{(if s.summary.ready{"启动组件已就绪"}else{&s.summary.availability})}}
                            @if s.summary.lab{(hint("本机虚拟机不连接外网，不能接收远程玩家。Ubuntu 原生版可使用实际服务器和有效令牌。",false))}
                            @if s.owner()&&s.summary.maintenance.panel.managed{
                                (hint(if s.summary.maintenance.panel.host_tools{"由 systemd 在后台运行，退出登录不影响房间。在服务器终端运行 sudo campfire doctor 可检查外网访问设置。"}else{"由 systemd 在后台运行，退出登录不影响房间。"},false))
                            }
                            div.row.between{
                                (button("logout","","logout","退出登录","",false))
                                @if s.owner(){(button("exit","","stop","关闭管理服务","quiet",false))}
                            }
                        },
                        _=>{}
                    }
                }
                @if !yes.is_empty(){
                    div.dialog-foot{
                        (button("close","","","取消","",s.busy))
                        (button("submit","","",yes,if mode=="confirm"&&s.action!="restore"{"danger"}else{"primary"},s.busy))
                    }
                }
            }
        }
    }
}
