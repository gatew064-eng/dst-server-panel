use super::*;
pub(super) fn input(label: &str, key: &str, value: &str, placeholder: &str, kind: &str) -> Markup {
    html! {label.field{span{(label)}input data-input=(key) type=(kind) value=(value) placeholder=(placeholder) autocomplete="off";}}
}
pub(super) fn num(label: &str, key: &str, value: impl ToString, min: u32, max: u32) -> Markup {
    html! {label.field{span{(label)}input data-input=(key) type="number" min=(min) max=(max) value=(value.to_string());}}
}
pub(super) fn select(label: &str, key: &str, opts: &[(&str, &str)], v: &str) -> Markup {
    html! {label.field{span{(label)}
        select data-input=(key){
            @if !opts.iter().any(|x|x.0==v){option value=(v) selected{(v)}}
            @for (k,n)in opts{option value=(k) selected[*k==v]{(n)}}
        }
    }}
}
pub(super) fn toggle(key: &str, checked: bool, label: &str) -> Markup {
    html! {label.switch{input type="checkbox" data-input=(key) checked[checked] aria-label=(label);span{}}}
}
pub(super) fn setting(name: &str, details: &str, key: &str, value: bool) -> Markup {
    html! {div.setting{div{strong{(name)}@if !details.is_empty(){p{(details)}}} (toggle(key,value,name))}}
}
fn secret(label: &str, k: &str, v: &str) -> Markup {
    html! {div.secret{
        (input(label,k,if v==REDACT{""}else{v},if v==REDACT{"已设置，留空保留"}else{"未设置"},"password"))
        @if !v.is_empty(){(button("clear",k,"x","清除","small quiet",false))}
    }}
}
const SURFACE: [(&str, &str); 5] = [
    ("SURVIVAL_TOGETHER", "标准生存"),
    ("RELAXED", "轻松"),
    ("ENDLESS", "无尽"),
    ("WILDERNESS", "荒野"),
    ("LIGHTS_OUT", "永夜"),
];
const CAVES: [(&str, &str); 1] = [("DST_CAVE", "标准洞穴")];
pub(super) fn preset_name(k: &str) -> &'static str {
    SURFACE
        .iter()
        .chain(CAVES.iter())
        .find(|x| x.0 == k)
        .map(|x| x.1)
        .unwrap_or("其他预设")
}
pub(super) fn form(s: &Page) -> Markup {
    html! {
        @if s.route=="players"{(online(s))}
        fieldset class=(if s.locked()||s.busy||(s.summary.maintenance.busy&&s.summary.maintenance.op=="add"){"frozen"}else{""}){
            @match s.route.as_str(){
                "settings"=>{(room(s))},
                "engine"=>{(engine(s))},
                "world"=>{(worlds(s))},
                "mods"=>{(super::workshop::library(s))},
                "players"=>{(members(s))},
                _=>{}
            }
        }
        @if s.owner()&&!s.active()&&!(s.route=="mods"&&s.shop_open&&!s.dirty){
            div.savebar{
                span id="unsaved" class=(if s.dirty{"unsaved show"}else{"unsaved"}){i{}"有未保存的修改"}
                div.row{
                    button.btn.quiet type="button" id="undo" data-act="undo" disabled[!s.dirty||s.busy]{(if s.creating{"取消创建"}else{"放弃修改"})}
                    button.btn.primary type="button" id="save" data-act="store" disabled[!s.dirty||s.busy]{(icon("save"))(if s.creating{"创建房间"}else{"保存配置"})}
                    @if s.summary.ready && !s.summary.maintenance.busy && !s.summary.package_for(&s.room).blocked(s.room.engine) {
                        button.btn type="button" id="save-start" data-act="store-start" disabled[!s.dirty||s.busy]{(icon("play"))"保存并启动"}
                    }
                }
            }
        }
    }
}
fn engine(s: &Page) -> Markup {
    let p = s.summary.package_for(&s.room);
    let current = s.room.engine;
    let campfire = s.room.uses_campfire();
    let chosen = if campfire {
        "campfire"
    } else if current == GameEngine::Stock {
        "stock"
    } else {
        "starvejit"
    };
    let locked = s.locked() || s.busy;
    let build = if s.status.active && !s.status.version.is_empty() {
        &s.status.version
    } else {
        &p.build
    };
    let w = if s.room.caves { 2 } else { 1 };
    html! {
        @if !s.status.compatibility.is_empty() && s.status.active { (hint(&s.status.compatibility,true)) }
        @if !p.issue.is_empty(){(hint(&p.issue,current==GameEngine::StarveJit))}
        article.panel.form-panel.sj-card{
            div.block{
                (title("选择引擎","地面与洞穴使用同一种引擎。保存后下次启动生效，原有地图、模组和玩家存档会保留。"))
                div class=(if s.summary.lab{"sj-choices"}else{"sj-choices with-campfire"}){
                    @for (id,name,ico,ver,note) in [
                        ("starvejit","StarveJIT 上游版","cpu",s.summary.package.version.as_str(),"使用上游发布的原版运行库，可在更新中心独立升级或回退。"),
                        ("campfire","StarveJIT · 营火版","ram",CAMPFIRE_VM_VERSION,"按需分配 JIT 缓存，复用实体事件字段名，回收模组释放的空闲内存页。独立选择，下次启动生效。"),
                        ("stock","官方原版","shield","","直接启动官方专服，适合游戏更新后或排查模组兼容问题。")
                    ]{
                      @if id!="campfire" || !s.summary.lab {
                        button type="button" class=(if chosen==id{"sj-choice chosen"}else{"sj-choice"})
                            data-act="set-engine" data-id=(id) aria-pressed=(chosen==id) disabled[locked]{
                            span.engine-symbol{@if id=="campfire"{img src="/icon.svg" width="36" height="36" alt="";}@else{(icon(ico))}}
                            span.sj-title{
                                strong{(name) @if !ver.is_empty(){small{" v"(ver)}}}
                                span{(note)}
                            }
                            span.sj-check{@if chosen==id{(icon("check"))}}
                        }
                      }
                    }
                }
                @if campfire {
                    p.tuning-note{"基于上游 v"(SJ_VERSION)"，使用独立运行库。建议先备份，在同一存档、模组和人数分布下对比。遇到兼容问题可停服切回上游版。"}
                }
            }
            @if current==GameEngine::StarveJit && !s.summary.lab {
                div.block{
                    (title("资源策略","CPU 和内存优化可以同时开启。预设会保留游戏逻辑、模组和网络更新频率。"))
                    @let mode=s.room.tuning;
                    div.tune-actions{
                        (button("set-tuning","dual","cpu","套用 2 核 4G 预设","small primary",locked))
                        (button("set-tuning","standard","refresh","恢复引擎默认与系统调度","small quiet",locked))
                    }
                    div.tuning-grid.dual{
                        @for (choice,key,on,desc) in [(Tuning::Balanced,"balanced",mode.cpu(),"为每个世界分摊机器码编译开销，减少大模组预热时的集中编译。"),(Tuning::Compact,"compact",mode.memory(),"缩小预留池和方法代码池，让分配器更早归还空闲内存。")] {
                            button type="button" class="sj-choice" data-act="set-tuning" data-id=(key) aria-pressed=(on) disabled[locked]{
                                span.strategy-symbol{(icon(if key=="balanced"{"cpu"}else{"ram"}))}
                                span.sj-title{strong{(choice.label())} span{(desc)}}
                                span.sj-check{@if on{(icon("check"))}}
                            }
                        }
                    }
                    div.tuning-note.policy-note{
                        (icon("info"))
                        div{strong{(mode.label())} " · "(mode.description())
                        @if campfire {" 营火版按近期分配量逐步预热。"}
                        " 预留上限与实际节省量不同。预热可能变慢，可在首页查看实际变化。"}
                    }
                    @if s.room.caves {
                        h3.tune-heading{"主线程分配"}
                        @let active=if s.room.auto_threads{"auto"}else if s.room.split_threads{"fixed"}else{"system"};
                        div.tuning-grid{
                            @for (key,label,note) in [("system","系统调度","交给 Linux 自行分配。"),("auto","按负载自动分配","两边持续繁忙时分核，单边繁忙或空闲时恢复系统调度。"),("fixed","固定分核","地面与洞穴各固定一核，适合两边长期都有负载。")] {
                                button type="button" class="sj-choice" data-act="set-tuning" data-id=(key) aria-pressed=(active==key) disabled[locked]{
                                    span.sj-title{strong{(label)} span{(note)}}
                                    span.sj-check{@if active==key{(icon("check"))}}
                                }
                            }
                        }
                        p.tuning-note{"仅在两个世界就绪且可用的逻辑 CPU 恰好为两颗时分核。预设会选择自动分配。"}
                        @if s.status.active && !s.status.placement.is_empty() {p.tuning-note{(&s.status.placement)}}
                    }
                }
            }
            div.block{
                (title("分片状态","仅在收到对应进程的加载回执后标记 JIT 已开启。"))
                div.sj-list{
                    @for i in 0..w{
                        @let (tone,status)=engine_detail(s,i);
                        @let shard=s.status.shards.get(i).filter(|x|s.status.active && x.pid!=0);
                        div.sj-row{
                            span.sj-world{(icon(if i==0{"tree"}else{"cave"}))(world(i)) small{(WORLDS[i])}}
                            div.sj-note{
                                strong class=(format!("sj-state {tone}")){(status)}
                                @if let Some(a)=shard{
                                    @if !a.engine_note.is_empty(){p{(&a.engine_note)}}
                                    @if a.native_opts && a.engine==LoadState::Enabled {p{"收到原生优化模块的启动日志"}}
                                    @if a.memory_at>0 {
                                        p{(format!("PSS {:.1} MiB · 私有 {:.1} MiB · 换出 {:.1} MiB",a.pss,a.private_mib,a.swap_mib))}
                                        p{(if let Some(mib)=a.lua_mib {format!("Lua 堆 {mib:.1} MiB")}else{"Lua 堆未报告".into()}) " · 内存采样 " (clock(a.memory_at))}
                                    }
                                }
                            }
                            @if let Some(a)=shard {small{"PID "(a.pid)}} @else {small{(s.room.engine_label())}}
                        }
                    }
                }
                @if s.status.active {
                    p.tuning-note{"Lua 堆包含于进程内存，不能与 PSS 相加。私有内存也包含游戏和引擎的数据，不能用来单独计算某个模组的开销。"}
                }
            }
            div.block{
                div.row.between.sj-install{
                    (title(if campfire{"营火版运行库"}else{"上游版运行库"},if campfire{"随面板更新，修复时保留上游版本选择。"}else{"检查正式版和专服兼容性，或从内置副本恢复运行库。"}))
                    @if s.owner(){div.row{
                        (button("go","updates","download","更新中心","small",s.dirty))
                        (button(if campfire{"repair-campfire"}else{"repair"},"","refresh",if campfire{"修复营火版"}else if p.version==SJ_VERSION{"修复引擎"}else{"恢复内置版"},"small",locked||s.dirty||!s.summary.active.is_empty()||s.summary.maintenance.busy))
                    }}
                }
                dl.facts{
                    dt{"安装校验"} dd{(if p.installed{"已通过 SHA-256 校验"}else{"待修复"})}
                    dt{"游戏版本"} dd{(if build.is_empty(){if s.summary.lab{"进入 Ubuntu 后自动检查"}else{"未识别"}}else{build.as_str()})}
                    dt{"支持版本"} dd{(p.builds.join(" · "))}
                    dt{"故障上报"} dd{"已关闭"}
                }
            }
        }
    }
}
fn room(s: &Page) -> Markup {
    let r = &s.room;
    html! {
        article.panel.form-panel.room-config data-tab=(s.tab){
            div.tabheader{
                (tabset("tab",&["基本设置","网络与权限","运行设置"],s.tab))
                span.rule-summary{(icon("room")) (if s.creating{"新房间草稿".into()}else{format!("Cluster_{}",r.id)})}
            }
            @match s.tab{
                0=>{
                    div.block{
                        (title("房间信息",""))
                        div.grid2{
                            (input("房间名称","name",&r.name,"输入名称","text"))
                            (secret("房间密码","password",&r.password))
                            div.full{(input("房间描述","description",&r.description,"显示在游戏内房间列表中","text"))}
                            (select("游戏模式","mode",&[("survival","生存"),("endless","无尽"),("wilderness","荒野"),("relaxed","轻松"),("lightsout","永夜")],&r.mode))
                            (select("游戏风格","intention",&[("social","社交"),("cooperative","合作"),("competitive","竞争"),("madness","疯狂")],&r.intention))
                            (num("玩家上限","players",r.players,1,64))
                            (select("房间语言","language",&[("zh","简体中文"),("zht","繁體中文"),("en","English")],&r.language))
                        }
                    }
                    div.block{
                        (title("游戏规则",""))
                        (setting("空服暂停","最后一名玩家离开后暂停世界模拟","pause",r.pause))
                        (setting("玩家对战","允许玩家相互攻击","pvp",r.pvp))
                        (setting("投票功能","允许投票与投票踢人","voting",r.voting))
                        (setting("开启洞穴","使用独立的 Caves 分片，关闭后保留已有存档","caves",r.caves))
                    }
                },
                1=>{
                    div.block{
                        (title("连接设置",""))
                        @if !s.summary.lab && (r.offline||r.lan) && !s.locked() {
                            div.public-draft{
                                span{"准备让朋友从公网加入？同时关闭离线模式和仅局域网，保存后生效。"}
                                (button("public-draft","","","切换到公网模式","small",false))
                            }
                        }
                        @if s.summary.lab{(hint("本机镜像没有外部网卡，始终离线运行。这里的联网选项用于导出和部署至原生 Ubuntu。",false))}
                        (setting("离线模式","联网开服需要 Klei 令牌","offline",r.offline))
                        (setting("仅局域网","不在公共房间列表展示","lan",r.lan))
                        div.grid2{
                            div.full{(secret("Klei 服务器令牌","token",&r.token))}
                            (num("主分片通信端口","master_port",r.master_port,1024,65535))
                            (secret("分片密钥","shard_key",&r.shard_key))
                            (num("网络更新频率（Hz）","tick",r.tick,1,60))
                            (num("白名单预留位","slots",r.whitelist_slots,0,r.players as u32))
                        }
                        p.helper{"更换凭据时输入新值，点击清除可移除密码或令牌。分片密钥清除后自动重建。"}
                    }
                    div.block{
                        (title("Steam 群组",""))
                        (input("群组 ID","steam_group",&r.steam_group,"选填 · 仅数字","text"))
                        (setting("仅群组成员可加入","","group_only",r.group_only))
                        (setting("授予群组管理员权限","","group_admins",r.group_admins))
                    }
                },
                _=>{
                    div.block{
                        (title("游戏引擎","进入 StarveJIT 引擎页，可查看分片加载情况或切换到官方原版。"))
                        div.row.between{strong{(r.engine_label())}(button("go","engine","cpu","选择引擎","small",false))}
                    }
                    @if s.summary.lab{
                        div.block{
                            (title("Ubuntu 虚拟机",if r.caves{"地面和洞穴各有一个主线程，建议至少分配 2 个虚拟 CPU。内存不足可能导致启动失败。"}else{"仅影响当前本机实例。分配过低可能无法完成启动。"}))
                            div.grid2{
                                (num("虚拟 CPU（核）","cores",r.cores,1,4))
                                (num("可用内存（MiB）","memory",r.memory,1536,6144))
                            }
                            @if !s.summary.has_session.contains(&r.id){
                                (setting("使用预生成存档","跳过首次生成地图，新的生成选项不会重建这个存档","seeded",r.seeded))
                            }
                        }
                    }
                    div.block{
                        (title("存档与备份",""))
                        (num("游戏内回滚快照上限","snapshots",r.snapshot_count,1,99))
                        (setting("启动前自动备份","有历史存档时保存一份副本，备份文件会占用本机磁盘","backup_on_start",r.backup_on_start))
                    }
                }
            }
        }
    }
}
const FREQ: [(&str, &str); 6] = [
    ("", "按预设"),
    ("never", "无"),
    ("rare", "较少"),
    ("default", "默认"),
    ("often", "较多"),
    ("always", "大量"),
];
const LENGTH: [(&str, &str); 8] = [
    ("", "按预设"),
    ("noseason", "关闭"),
    ("veryshortseason", "极短"),
    ("shortseason", "短"),
    ("default", "默认"),
    ("longseason", "长"),
    ("verylongseason", "极长"),
    ("random", "随机"),
];
fn opt(w: &World, key: &str, label: &str, choices: &[(&str, &str)]) -> Markup {
    let val = w.options.get(key).map(String::as_str).unwrap_or("");
    select(label, &format!("opt-{key}"), choices, val)
}
fn worlds(s: &Page) -> Markup {
    let r = &s.room;
    let i = s.world;
    let w = &r.world[i];
    html! {
        div.tabs.world-picker role="group" aria-label="选择要设置的世界"{
            @for (index,english) in WORLDS.iter().enumerate(){
                button type="button" data-act="shard" data-id=(index) aria-pressed=(index==i) class=(if index==i{"picked"}else{""}){
                    img class="panorama" alt="" src=(if index==0{"/master.webp"}else{"/caves.webp"});
                    span.picker-text{
                        strong{(icon(if index==0{"tree"}else{"cave"}))(world(index))}
                        small{(english) @if index==1 && !r.caves{" · 未启用"}}
                    }
                    @if index==i{span.picker-current{(icon("check"))}}
                }
            }
        }
        article.panel.form-panel.world-config{
            div.tabheader{
                h2{(world(i))"设置"}
                @if r.caves||i==0{(button("lua-world","","code","编辑 Lua 配置","small",s.locked()))}
            }
            @if i==1&&!r.caves{
                div.block{(setting("启用洞穴","启用后可以管理洞穴端口和地图","caves",r.caves))}
            }@else{
                div.block{
                    (title("世界端口","同一台服务器上同时运行的端口不可重复"))
                    div.grid3{
                        (num("游戏端口","port",w.port,1024,65535))
                        (num("Steam 主服务器端口","steam_port",w.steam_port,1024,65535))
                        (num("Steam 验证端口","auth_port",w.auth_port,1024,65535))
                    }
                }
                div.block{
                    (title("世界生成",""))
                    @if s.summary.has_session.contains(&r.id)||r.seeded{
                        (hint("当前使用已有或预生成存档。修改地图生成选项不会重建已有世界，如需新地图请在房间列表中复制配置后创建新存档。",false))
                    }
                    @if w.level.is_some(){
                        div.setting{div{strong{"已导入完整世界数据"} p{"保留高级参数。可在 Lua 配置中查看和修改。"}} (button("preset-reset","","refresh","改用标准预设","small",false))}
                    }
                    div.grid3{
                        @if w.level.is_none(){(select("地图预设","preset",if i==0{&SURFACE[..]}else{&CAVES[..]},&w.preset))}
                        (opt(w,"world_size","世界大小",&[("","按预设"),("small","小"),("medium","中"),("default","大"),("huge","巨大")]))
                        (opt(w,"branching","分支",&[("","按预设"),("never","无"),("least","最少"),("default","默认"),("most","最多")]))
                        (opt(w,"loop","环路",&[("","按预设"),("never","无"),("default","默认"),("always","总是")]))
                        @if i==0{
                            (opt(w,"roads","道路",&[("","按预设"),("never","无"),("default","默认")]))
                            (opt(w,"start_location","出生地点",&[("","按预设"),("default","默认"),("plus","加强"),("darkness","黑暗")]))
                        }
                    }
                }
                @if i==0{
                    div.block{
                        (title("季节与昼夜",""))
                        div.grid3{
                            (opt(w,"season_start","起始季节",&[("","按预设"),("default","秋季"),("winter","冬季"),("spring","春季"),("summer","夏季"),("random","随机")]))
                            (opt(w,"day","昼夜长短",&[("","按预设"),("default","默认"),("longday","长白天"),("longdusk","长黄昏"),("longnight","长夜晚"),("onlyday","永昼"),("onlynight","永夜")]))
                            @for(k,t)in[("autumn","秋季"),("winter","冬季"),("spring","春季"),("summer","夏季")]{(opt(w,k,t,&LENGTH))}
                        }
                    }
                }
                div.block{
                    (title("资源与生物","这些选项写入当前分片的 overrides。可通过 Lua 编辑器补充其他选项。"))
                    div.grid3{
                        @for(k,t)in[("grass","草"),("sapling","树苗"),("berrybush","浆果丛"),("flint","燧石"),("rock","岩石"),("spiders","蜘蛛")]{(opt(w,k,t,&FREQ))}
                        @if i==0{
                            @for(k,t)in[("trees","树木"),("beefalo","皮弗娄牛"),("pigs","猪人"),("rabbits","兔子"),("bees","蜜蜂"),("hounds","猎犬袭击")]{(opt(w,k,t,&FREQ))}
                        }@else{
                            @for(k,t)in[("bunnymen","兔人"),("bats","蝙蝠"),("slurper","缀食者"),("lightflier","荧光飞虫"),("rocky","石虾"),("worms","蠕虫袭击")]{(opt(w,k,t,&FREQ))}
                        }
                    }
                }
            }
        }
    }
}
fn online(s: &Page) -> Markup {
    let users = players(s);
    html! {
        article.panel{
            div.panel-title{
                div.row{h2{"在线玩家"} small.count{(users.len())" / "(s.room.players)}}
                div.row{
                    @if s.control(){
                        (button("players","","refresh","刷新名单","small",!s.active()||s.dirty))
                        (button("announce","","broadcast","发送公告","small",!s.active()||s.dirty))
                    }
                }
            }
            @if users.is_empty(){div.blank-row.compact{(icon("users"))"当前没有玩家在线"}}
            @for p in users{
                div.list-entry.player-entry{
                    div.list-key{
                        span.avatar{(p.name.chars().next().unwrap_or('游'))}
                        div{strong{(&p.name)} p{(&p.id) @if !p.prefab.is_empty(){" · "(&p.prefab)}}}
                    }
                    div.row.player-data{
                        @let cave=p.world=="Caves";
                        span.place{(icon(if cave{"cave"}else{"tree"}))(if cave{"洞穴"}else{"地面"})}
                        span.ping{(icon("pulse")) (p.ping_ms.map(|v|format!("{v} ms")).unwrap_or_else(||"—".into()))}
                        @if s.control(){(button("kick",&format!("{}:{}",p.world,p.id),"logout","移出","small",false))}
                    }
                }
            }
        }
    }
}
fn members(s: &Page) -> Markup {
    html! {
        article.panel{
            div.panel-title{
                (title("玩家名单","名单写入房间，开服后生效"))
                (button("member","","plus","添加玩家","primary small",s.locked()))
            }
            @if s.room.members.is_empty(){(empty("shield","还没有名单记录","使用 KU_ 开头的玩家编号，设置管理员、白名单和黑名单。"))}
            @for m in &s.room.members{
                div.list-entry{
                    div.list-key{span.tint{(icon("users"))}div{strong{(if m.name.is_empty(){&m.id}else{&m.name})}p{(&m.id)" · "(role(&m.role))}}}
                    @if !s.locked(){div.row{(tool("member",&m.id,"edit","编辑")) (tool("remove-member",&m.id,"trash","移除"))}}
                }
            }
        }
    }
}
