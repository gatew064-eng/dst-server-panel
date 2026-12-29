//! Running quality and policy comparison, rendered in the existing home page.
use super::*;

pub(super) fn stamp(st: &Status) -> String {
    use std::fmt::Write;
    let mut key = st.performance_revision.to_string();
    for s in &st.shards {
        let _ = write!(
            key,
            "-{}-{}-{}",
            s.roster_seq,
            s.frames.is_some(),
            s.roster_age.is_some_and(|age| age <= 40)
        );
    }
    key
}
fn duration(s: u64) -> String {
    if s >= 3600 {
        format!("{} 时 {} 分", s / 3600, s / 60 % 60)
    } else if s >= 60 {
        format!("{} 分 {} 秒", s / 60, s % 60)
    } else {
        format!("{s} 秒")
    }
}
fn number(n: Option<f64>, unit: &str) -> String {
    n.map(|v| format!("{v:.1}{unit}"))
        .unwrap_or_else(|| "—".into())
}
fn comparison_row(
    label: &str,
    unit: &str,
    old: Option<f64>,
    new: Option<f64>,
    ready: bool,
) -> Markup {
    let delta = old
        .zip(new)
        .filter(|_| ready)
        .map(|(a, b)| ((b - a) * 10.).round() / 10.);
    html! {
        tr{
            th scope="row"{(label)}
            td{(number(old,unit))}
            td{(number(new,unit))}
            td class=(match delta{Some(d) if d<0.=>"perf-down",Some(d) if d>0.=>"perf-up",_=>""}){
                @if let Some(value)=delta{
                    @if value==0.{"持平"}@else if unit=="%" {(format!("{value:+.1} 点"))} @else{(format!("{value:+.1}{unit}"))}
                }@else{"—"}
            }
        }
    }
}
fn comparison(p: &Performance) -> Markup {
    let old = p.before.as_ref().map(|s| &s.avg);
    let new = p.current.as_ref().map(|s| &s.avg);
    let done = old
        .zip(new)
        .is_some_and(|(a, b)| a.seconds >= 60 && b.seconds >= 60);
    html! {
        div.perf-compare{
            div.perf-title{
                h3{(icon("chart")) "优化前后对比"}
                @if p.current.is_some(){small{"地面 "(p.distribution[0])" 人 · 洞穴 "(p.distribution[1])" 人"}}
            }
            @if let Some(stage)=&p.current{
                p.perf-policy{
                    @if let Some(b)=&p.before{span{"切换前　"(&b.label)" · "(duration(b.avg.seconds))}}
                    span{"本策略　"(&stage.label)" · "(duration(stage.avg.seconds))}
                }
                div.perf-scroll{
                    table.perf-table{
                        thead{tr{th{"均值"} th{"切换前"} th{"本策略"} th{"变化"}}}
                        tbody{
                            (comparison_row("最忙主线程","%",old.map(|v|v.main),new.map(|v|v.main),done))
                            (comparison_row("进程 CPU","%",old.map(|v|v.cpu),new.map(|v|v.cpu),done))
                            (comparison_row("PSS"," MiB",old.map(|v|v.pss),new.map(|v|v.pss),done))
                            (comparison_row("长帧 / 千步","",old.and_then(Averages::long_rate),new.and_then(Averages::long_rate),done))
                            (comparison_row("玩家延迟"," ms",old.and_then(|v|v.ping_ms),new.and_then(|v|v.ping_ms),done))
                        }
                    }
                }
            }
            p.perf-foot{
                @if p.before.is_none(){
                    "还没有匹配的切换前记录。先用原策略有人游玩并累计 60 秒有效样本，停服切换策略后，以相同分片人数继续游玩。"
                }@else if !done{
                    "本策略累计 60 秒有效样本后显示变化。"
                }@else{
                    "营火版升级会分开统计。仅比较同房间、游戏版本、模组配置和分片人数下的样本。CPU 变化用百分点表示。战斗、基地规模和网络状况仍会影响结果。"
                }
            }
        }
    }
}

fn plot(series: &[Trend], label: &str, unit: &str, get: fn(&Trend) -> Option<f64>) -> Markup {
    let max = series.iter().filter_map(get).fold(1f64, f64::max);
    let width = (series.len().max(1) * 10) as f64;
    let latest = series.last().and_then(get);
    let initial = series.first().and_then(get);
    html! {
        div.perf-plot{
            span{(label)}
            @if series.len()>1 && series.iter().any(|t|get(t).is_some()){
                svg viewBox=(format!("0 0 {width} 28")) preserveAspectRatio="none" role="img" aria-label=(label){
                    @for (i,t) in series.iter().enumerate(){
                        @if let Some(v)=get(t){
                            @let h=(v/max*24.).max(1.);
                            rect x=(i*10) y=(format!("{:.1}",27.-h)) width="8" height=(format!("{h:.1}")){
                                title{(format!("第 {}–{} 天 · {}",t.first,t.last,number(Some(v),unit)))}
                            }
                        }
                    }
                }
            }@else{span.perf-line{}}
            strong{
                @if series.len()>1{small{(number(initial,""))" → "}}
                (number(latest,unit))
            }
        }
    }
}
fn trends(p: &Performance) -> Markup {
    html! {
        div.perf-trends{
            div.perf-title{
                h3{(icon("calendar")) "长期趋势"}
                @if let (Some(a),Some(b))=(p.series.first(),p.series.last()){small{"第 "(a.first)"–"(b.last)" 天 · "(p.days)" 个采样日"}}
            }
            div.perf-goal{
                div.row.between{
                    strong{"四人双世界 · "(duration(p.four.seconds))}
                    small{(p.four_days)" 天有样本"}
                }
                @if p.four.seconds>0{
                    @if p.season_days.iter().any(|n|*n>0){
                        div.season-grid{
                            @for (name,days) in ["秋季","冬季","春季","夏季"].iter().zip(p.season_days){
                                span title="当天有四人样本即计入一天"{i{}(name) strong{(days)}" 天"}
                            }
                        }
                    }
                    p{"四人均值 · 主线程 "(number(Some(p.four.main),"%"))" · PSS "(number(Some(p.four.pss)," MiB")) br;
                    "每千步长帧 "(number(p.four.long_rate()," 次"))" · 玩家延迟 "(number(p.four.ping_ms," ms"))}
                }
            }
            @if p.days==0 {
                p.perf-foot{"有人游玩时后台自动记录，退出浏览器后继续采集。保留最近 210 个采样日，四人时长单独累计。"}
            }@else{
                (plot(&p.series,"主线程","%",|t|Some(t.main)))
                (plot(&p.series,"游戏内存"," MiB",|t|Some(t.pss)))
                (plot(&p.series,"长帧 / 千步","",|t|t.long_rate))
                (plot(&p.series,"玩家延迟"," ms",|t|t.ping))
                p.perf-foot{
                    "全部人数合计 "(duration(p.total.seconds))"。PSS 峰值 "(format!("{:.0} MiB",p.pss_peak))
                    @if let Some(low)=p.free_low{"，系统最低可用 "(low)" MiB"}
                    "，Swap 峰值 "(format!("{:.1} MiB",p.swap_peak))"。"
                    @if p.total.frames>0{"严重长帧 "(p.total.severe)" 次，最长 "(p.total.worst_ms)" ms。"}
                    @if let Some(ping)=p.total.max_ping_ms{"最高玩家延迟 "(ping)" ms。"}
                }
            }
        }
    }
}

fn window(st: &Status, i: usize) -> Markup {
    let shard = st.shards.get(i).filter(|s| s.pid != 0 && st.active);
    let frames = shard.and_then(|s| s.frames);
    html! {
        div.perf-window{
            span{(icon(if i==0{"tree"}else{"cave"})) (world(i))"长帧"}
            @if let Some(f)=frames{
                strong{(f.long) small{" / "(f.total)" 步"}}
                small{(format!("最近 {:.1} 秒 · 严重 {} 次 · 最长 {} ms",f.span_ms as f64/1000.,f.severe,f.peak_ms))}
                @if let Some(cost) = f.thread.filter(|_| f.long > 0) {
                    small{(format!("长间隔内主线程用时 · 低于 8 ms 共 {} 次，至少 16 ms 共 {} 次，最高 {:.1} ms",cost.below_8ms,cost.at_least_16ms,cost.peak_us as f64/1000.))}
                }
            }@else{
                strong{"—"}
                small{(if shard.is_some_and(|s|s.paused){"世界已暂停"}else if shard.is_none(){"世界未运行"}else{"等待有效模拟间隔"})}
            }
        }
    }
}
pub(super) fn card(s: &Page) -> Markup {
    let st = &s.status;
    let empty = Performance::default();
    let p = st.performance.as_deref().unwrap_or(&empty);
    let roster = players(s);
    let visible = p.days != 0 || st.active;
    html! {
        article.panel.perf-panel{
            div.perf-heading{
                div.perf-title{
                    h2{(icon("pulse")) "运行质量"}
                    small{(if st.active {st.placement.as_str()}else if p.days>0{"上次运行记录"}else{"等待开服"})}
                }
                @if !p.note.is_empty() && st.active{small{(&p.note)}}
                @if p.save_failed{span.perf-up{"历史文件读写异常，当前数据可能仅在内存中"}}
            }
            @if visible{
                @if st.active{
                    div.perf-live{
                        (window(st,0))
                        @if s.room.caves{(window(st,1))}
                        div.perf-pings{
                            span{(icon("users")) "玩家延迟"}
                            @if roster.is_empty(){small{"等待玩家加入"}}@else{
                                div.perf-people{
                                    @for user in roster{
                                        div{
                                            span title=(&user.name){(&user.name)}
                                            strong{(user.ping_ms.map(|n|format!("{n} ms")).unwrap_or_else(||"—".into()))}
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                div.quality-nav{(tabset("quality",&["优化前后对比","长期趋势"],s.quality_tab))}
                div.perf-results data-tab=(s.quality_tab){(comparison(p))(trends(p))}
                p.perf-legend{(icon("info")) span{"模拟间隔 ≥ 50 ms 计长帧，≥ 100 ms 计严重长帧。仅统计 2.3 起通过时钟校验的窗口。延迟取自玩家表。横线表示缺少读数。趋势按游戏日汇总所有人数与策略。"}}
            }@else{
                p.perf-empty{"开服后在这里查看长帧、玩家延迟、优化前后对比和长期趋势。保留原策略先采集一分钟有效样本，可在切换策略后比较。"}
            }
        }
    }
}
