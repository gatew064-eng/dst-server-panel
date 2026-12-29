//! Console-side readings. Fixed one-line commands, no user input, no
//! modifications to game files, network settings or existing Lua functions.
use camp_core::{valid_key, FrameWindow, Player, Shard, WORLDS};
use std::time::Instant;

// The enhanced VM supplies a native simulation-tick callback. Older engines
// report the number of advancing ticks too. Discard coarse clocks that
// jump by whole seconds while hundreds of simulation steps are executed.
const WATCH_NATIVE: &str = r#"pcall(function()local w,k,s=TheWorld,"_campfire_gaps_21",starvejit local g,f=s.campfire_frames,s.campfire_tick if type(g)~="function"or type(f)~="function"then return end local o=rawget(w,k)if o then o(true)end local j=w:DoPeriodicTask(0,f)g(true,true)rawset(w,k,function(z)if z then j:Cancel()g(false)rawset(w,k,nil)else print("CAMP_FRAME",g(true,true))end end)end)"#;
const WATCH: &str = r#"pcall(function()local w,k,g=TheWorld,"_campfire_gaps_21",GetTimeReal if rawget(w,k)then return end local t,n,l,s,p,d,c=nil,0,0,0,0,0,0 local j=w:DoPeriodicTask(0,function()local b,r=pcall(g)if b and type(r)=="number"then if t then local a=r-t n=n+1 d=d+a if a>0 then c=c+1 end if a>=50 then l=l+1 end if a>=100 then s=s+1 end if a>p then p=a end end t=r end end)rawset(w,k,function(z)if z then j:Cancel()rawset(w,k,nil)else print("CAMP_FRAME",n,l,s,p,d,c)n,l,s,p,d,c=0,0,0,0,0,0 end end)end)"#;
const UNWATCH: &str =
    r#"pcall(function() local f=rawget(TheWorld,"_campfire_gaps_21") if f then f(true) end end)"#;
const QUERY: &str = r#"if TheWorld then local q,w=$SEQ,TheWorld local u=w.state print("CAMP_BEGIN",q,u.cycles+1,u.season or "-")for _,v in pairs(TheNet:GetClientTable()or{})do if v.userid and not v.dedicated then print("CAMP_PLAYER",v.userid,v.prefab or "-",tonumber(v.ping) or -1,(string.gsub(v.name or "?","%c"," ")))end end local b,k=pcall(function()return collectgarbage("count")end)if b and k then print("CAMP_HEAP",k)end local f=rawget(w,"_campfire_gaps_21")if f then pcall(f,false)end print("CAMP_END",q)end"#;

#[derive(Default)]
struct Batch {
    day: u32,
    season: Option<u8>,
    players: Vec<Player>,
    lua: Option<f64>,
    frames: Option<FrameWindow>,
}

#[derive(Default)]
pub struct Readings {
    sent: u64,
    batch: Option<Batch>,
    last: Option<Instant>,
    watching: bool,
    native: bool,
    discard: bool,
    missed: u8,
}
impl Readings {
    pub fn query(&mut self) -> String {
        self.sent += 1;
        self.batch = None;
        QUERY.replace("$SEQ", &self.sent.to_string())
    }
    pub fn pause_transition(&mut self, s: &mut Shard) {
        self.discard = true;
        s.frames = None;
    }
    pub fn refresh(&mut self, s: &mut Shard) {
        s.roster_age = self
            .last
            .map(|t| t.elapsed().as_secs().min(u32::MAX as u64) as u32);
        if s.paused || s.roster_age.is_none_or(|age| age > 40) {
            s.frames = None;
            for p in &mut s.players {
                p.ping_ms = None;
            }
        }
    }
    // Only arm during occupied sessions, including an empty but simulating
    // second world. Don't install a new task for each console poll.
    pub fn watch(&mut self, active: bool, enhanced: bool) -> Option<&'static str> {
        let native = active && enhanced;
        if active == self.watching && self.native == native && (!active || self.missed < 3) {
            return None;
        }
        self.watching = active;
        self.missed = 0;
        self.native = native;
        Some(if native {
            WATCH_NATIVE
        } else if active {
            WATCH
        } else {
            UNWATCH
        })
    }
    pub fn ingest(&mut self, line: &str, s: &mut Shard, i: usize) -> bool {
        if !line.contains("CAMP_") && !line.contains("_campfire_gaps_21") {
            return false;
        }
        // Accept a console timestamp but never parse a quoted command or
        // a player chat message containing one of these labels.
        let row = line
            .strip_prefix('[')
            .and_then(|v| v.split_once("]:"))
            .filter(|(time, _)| {
                time.bytes()
                    .all(|v| v.is_ascii_digit() || v == b':' || v == b'.')
            })
            .map_or(line, |(_, v)| v.trim_start());
        let Some((key, tail)) = row.split_once('\t') else {
            return true;
        };
        if key == "CAMP_BEGIN" {
            let Some((seq, detail)) = tail.split_once('\t') else {
                return true;
            };
            let (d, name) = detail.split_once('\t').unwrap_or((detail, ""));
            let season = ["autumn", "winter", "spring", "summer"]
                .iter()
                .position(|s| *s == name.trim())
                .map(|i| i as u8);
            if seq.parse::<u64>().ok() == Some(self.sent) && self.sent > s.roster_seq {
                self.batch = d
                    .trim()
                    .parse::<u32>()
                    .ok()
                    .filter(|d| *d > 0)
                    .map(|day| Batch {
                        day,
                        season,
                        ..Default::default()
                    });
            }
            return true;
        }
        if key == "CAMP_END" {
            if tail.trim().parse::<u64>().ok() != Some(self.sent) {
                return true;
            }
            if let Some(b) = self.batch.take() {
                s.days = Some(b.day);
                s.season = b.season;
                s.players = b.players;
                s.lua_mib = b.lua;
                s.roster_seq = self.sent;
                self.last = Some(Instant::now());
                if self.watching && b.frames.is_none() {
                    self.missed = self.missed.saturating_add(1);
                } else {
                    self.missed = 0;
                }
                s.frames = if self.discard || s.paused || !self.watching {
                    None
                } else {
                    b.frames
                };
                self.discard = s.paused;
                self.refresh(s);
            }
            return true;
        }
        let Some(b) = self.batch.as_mut() else {
            return true;
        };
        match key {
            "CAMP_HEAP" => {
                b.lua = tail
                    .trim()
                    .parse::<f64>()
                    .ok()
                    .filter(|v| v.is_finite() && *v > 0. && *v < 1.0e12)
                    .map(|kib| (kib / 102.4).round() / 10.)
            }
            "CAMP_FRAME" => b.frames = parse_frames(tail),
            "CAMP_PLAYER" => {
                let mut vals = tail.splitn(4, '\t');
                if let (Some(id), Some(prefab), Some(ping), Some(name)) =
                    (vals.next(), vals.next(), vals.next(), vals.next())
                {
                    if id.starts_with("KU_")
                        && valid_key(id)
                        && b.players.len() < 64
                        && !b.players.iter().any(|p| p.id == id)
                    {
                        b.players.push(Player {
                            id: id.into(),
                            name: name.chars().take(60).collect(),
                            prefab: prefab.chars().take(40).collect(),
                            world: WORLDS[i].into(),
                            ping_ms: ping
                                .parse::<f64>()
                                .ok()
                                .filter(|v| v.is_finite() && *v >= 1. && *v <= 60000.)
                                .map(|v| v.round() as u32),
                        });
                    }
                }
            }
            _ => (),
        }
        true
    }
}
fn parse_frames(text: &str) -> Option<FrameWindow> {
    let mut f = text.split_ascii_whitespace();
    let total = f.next()?.parse::<u32>().ok()?;
    let long = f.next()?.parse().ok()?;
    let severe = f.next()?.parse().ok()?;
    let peak_ms = f.next()?.parse::<f64>().ok()?;
    let span_ms = f.next()?.parse::<f64>().ok()?;
    let advancing = match f.next() {
        Some(n) => n.parse::<u32>().ok()?,
        None => total,
    };
    // Legacy engines send five numbers, the Lua fallback sends six.
    // Keep unknown costs distinct from a measured zero.
    let thread = match f.next() {
        None => None,
        Some(low) => {
            let below_8ms = low.parse::<u32>().ok()?;
            let at_least_16ms = f.next()?.parse::<u32>().ok()?;
            let peak_us = f.next()?.parse::<u32>().ok()?;
            if below_8ms.checked_add(at_least_16ms)? > long
                || (long == 0 && peak_us != 0)
                || (long != 0 && (below_8ms == long) != (peak_us < 8_000))
                || (at_least_16ms > 0) != (peak_us >= 16_000)
                || f64::from(peak_us) > (peak_ms + 3.) * 1000.
            {
                return None;
            }
            Some(camp_core::FrameCost { below_8ms, at_least_16ms, peak_us })
        }
    };
    if f.next().is_some()
        || advancing > total
        || advancing < total.div_ceil(2)
        || (total >= 10 && span_ms < 10. * f64::from(total))
        || span_ms < 50. * (f64::from(long) + f64::from(severe))
        || total == 0
        || total > 6000
        || severe > long
        || long > total
        || !(1.0..=60000.).contains(&span_ms)
        || !(0.0..=span_ms).contains(&peak_ms)
        || (long > 0) != (peak_ms >= 50.)
        || (severe > 0) != (peak_ms >= 100.)
    {
        return None;
    }
    Some(FrameWindow {
        total,
        long,
        severe,
        peak_ms: peak_ms.round() as u32,
        span_ms: span_ms.round() as u32,
        thread,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lua51_one_task_atomic_roster_and_pause_exclusion() {
        let vm = mlua::Lua::new();
        vm.load(
            r#"
            now=0 lines={} installs=0
            function GetTimeReal() return now end
            TheWorld={state={cycles=57,season="spring"}}
            function TheWorld:DoPeriodicTask(dt,f)
                assert(dt==0) cb=f installs=installs+1
                return {Cancel=function() cb=nil end}
            end
            TheNet={GetClientTable=function()
                return {{userid="KU_A",name="Player",ping=82,prefab="a"},
                        {userid="KU_B",name="Missing",ping=-1}, {userid="KU_H",dedicated=true}}
            end}
            function print(...) table.insert(lines,"[00:01:12]: "..table.concat({...},"\t")) end
        "#,
        )
        .exec()
        .unwrap();
        let mut r = Readings::default();
        let mut s = Shard::default();
        let install = r.watch(true, false).unwrap();
        assert!(r.watch(true, false).is_none());
        vm.load(install).exec().unwrap();
        vm.load(install).exec().unwrap();
        vm.load("assert(installs==1) for _,d in ipairs({0,33,50,100,34}) do now=now+d cb() end")
            .exec()
            .unwrap();
        let query = r.query();
        assert!(install.len() < 512 && query.len() < 512);
        vm.load(&query).exec().unwrap();
        let lines = vm.globals().get::<Vec<String>>("lines").unwrap();
        for line in &lines[..lines.len() - 1] {
            r.ingest(line, &mut s, 0);
        }
        assert!(s.players.is_empty());
        r.ingest(lines.last().unwrap(), &mut s, 0);
        assert_eq!(
            (
                s.days,
                s.players.len(),
                s.players[0].ping_ms,
                s.players[1].ping_ms
            ),
            (Some(58), 2, Some(82), None)
        );
        assert_eq!(
            s.frames,
            Some(FrameWindow {
                total: 4,
                long: 2,
                severe: 1,
                peak_ms: 100,
                span_ms: 217,
                thread: None,
            })
        );
        assert!(s.lua_mib.is_some());
        assert_eq!(s.season, Some(2));
        r.pause_transition(&mut s);
        vm.load("lines={} now=now+5000 cb()").exec().unwrap();
        vm.load(r.query()).exec().unwrap();
        for line in vm.globals().get::<Vec<String>>("lines").unwrap() {
            r.ingest(&line, &mut s, 0);
        }
        assert!(s.frames.is_none());
        vm.load(r.watch(false, false).unwrap()).exec().unwrap();
        vm.load("assert(cb==nil)").exec().unwrap();
        assert!(parse_frames("8 2 3 450 1000").is_none());
        assert!(parse_frames("601 1 1 1000 1000 1").is_none());
        assert!(parse_frames("120 2 2 1000 2000 2").is_none());
        assert!(parse_frames("600 1 1 1000 1000").is_none());
        assert_eq!(parse_frames("600 1 1 121 20004").unwrap().thread, None);
        let sample = parse_frames("480 5 1 104 16000 480 3 1 17300").unwrap();
        assert_eq!(sample.thread.unwrap().peak_us, 17300);
        assert!(parse_frames("480 0 0 39 16000 480 0 0 0").is_some());
        assert!(parse_frames("480 1 0 67 16000 480 1 1 18000").is_none());
        assert!(parse_frames("480 2 0 66 16000 480 0 0 20000").is_none());
        vm.load(
            r#"lines={} calls=0 starvejit={campfire_tick=function() steps=steps+1 end,campfire_frames=function(active)
            if active then calls=calls+1 return 480,2,1,124,16000 end
            calls=-1
        end}"#,
        )
        .exec()
        .unwrap();
        let native = r.watch(true, true).unwrap();
        assert!(native.len() < 512);
        vm.load(native).exec().unwrap();
        vm.load("assert(cb==starvejit.campfire_tick) steps=0 cb() assert(steps==1)")
            .exec()
            .unwrap();
        vm.load(r.query()).exec().unwrap();
        for line in vm.globals().get::<Vec<String>>("lines").unwrap() {
            r.ingest(&line, &mut s, 0);
        }
        assert_eq!(s.frames.unwrap().total, 480);
        vm.load(r.watch(false, true).unwrap()).exec().unwrap();
        vm.load("assert(installs==2 and cb==nil and calls==-1)")
            .exec()
            .unwrap();
    }
}
