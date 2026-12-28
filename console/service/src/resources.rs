//! Resource policy for the game children. Nothing here changes the host,
//! other rooms, the panel, SteamCMD, the simulation or network tick rate.
use camp_core::Binding;

#[cfg(any(target_os = "linux", test))]
use camp_core::{GameEngine, Room, Tuning};

#[cfg(any(target_os = "linux", test))]
pub fn launch_room(mut room: Room) -> Room {
    room.members = Vec::new();
    room.description = String::new();
    for world in &mut room.world {
        world.options.clear();
        world.level = None;
    }
    // Pre-start sync and restart need IDs and per-shard enablement only.
    let empty = std::sync::Arc::default();
    for item in &mut room.mods {
        item.config = std::sync::Arc::clone(&empty);
        item.cave_config = None;
        item.name = String::new();
    }
    room
}

#[cfg(any(target_os = "linux", test))]
pub fn profile(room: &Room, guest: bool) -> Tuning {
    if !guest && room.engine == GameEngine::StarveJit {
        room.tuning
    } else {
        Tuning::Standard
    }
}

#[cfg(any(target_os = "linux", test))]
pub fn tune(cmd: &mut std::process::Command, policy: Tuning) {
    // These are compilation budgets, never limits on Lua execution time.
    // Do not alter GC behaviour, T2 promotion, table layout or callbacks.
    match policy {
        Tuning::Standard => (),
        Tuning::Balanced => {
            cmd.env("STARVEJIT_JIT_FRAME_BUDGET_US", "2500")
                .env("STARVEJIT_SLAB_RESERVE_MB", "16")
                .env("MALLOC_ARENA_MAX", "4");
        }
        Tuning::Compact | Tuning::Combined => {
            // Keep the legacy Compact behaviour. With both switches on,
            // spend the balanced budget on repeatedly used methods rather
            // than filling the smaller pool with one-off mod setup code.
            if policy == Tuning::Combined {
                cmd.env("STARVEJIT_JIT_FRAME_BUDGET_US", "2500")
                    .env("STARVEJIT_MJIT_HOTFUNC", "8");
            } else {
                cmd.env("STARVEJIT_JIT_FRAME_BUDGET_US", "2000");
            }
            // The upstream Linux injector otherwise asks glibc to keep large
            // arenas after transient bursts. Let glibc release them sooner.
            cmd.env("STARVEJIT_SLAB_RESERVE_MB", "8")
                .env("STARVEJIT_MJIT_MAX_MB", "64")
                .env("STARVEJIT_NO_MALLOPT", "1")
                .env("MALLOC_ARENA_MAX", "2")
                .env("MALLOC_TRIM_THRESHOLD_", "16777216")
                .env("MALLOC_TOP_PAD_", "2097152");
        }
    }
}

// The upstream Bullet pool uses the main thread plus three helpers per
// shard. A spinning barrier competes with the other world's main thread
// when there are fewer CPUs than workers. Reserve one simulation thread
// per world first, then share the remaining CPUs equally. The loader uses
// its original serial physics path for one worker. Do not change solver
// iterations, max substeps, sim speed or the CPU affinity policy.
#[cfg(any(target_os = "linux", test))]
pub fn physics_team(room: &Room, guest: bool, cpus: u32) -> Option<u32> {
    if guest || room.campfire_build() != Some(camp_core::CampfireBuild::Memory) {
        return None;
    }
    let worlds = if room.caves { 2 } else { 1 };
    let team = (cpus / worlds).clamp(1, 4);
    (team < 4).then_some(team)
}

#[cfg(any(target_os = "linux", test))]
pub fn sample_period(paused: bool, starting: bool) -> u64 {
    if starting {
        6
    } else if paused {
        30
    } else {
        12
    }
}

// A resource layout is tied to a verified server executable, never to
// workshop IDs. Other game builds retain their normal native allocator.
#[cfg(any(target_os = "linux", test))]
pub fn native_resources(room: &Room, guest: bool, build: &str) -> bool {
    build == "768999"
        && room.campfire_build() == Some(camp_core::CampfireBuild::Memory)
        && matches!(profile(room, guest), Tuning::Compact | Tuning::Combined)
}

// /proc/PID/net is shared by the whole network namespace. A matching port
// alone does not prove this shard owns it. Join the inode to the child's fds.
#[cfg(any(target_os = "linux", test))]
fn candidate(line: &str, port: u16) -> Option<(u64, Binding)> {
    let mut fields = line.split_ascii_whitespace();
    let (addr, hex) = fields.nth(1)?.split_once(':')?;
    if u16::from_str_radix(hex, 16).ok()? != port || fields.nth(1)? != "07" {
        return None;
    }
    let inode = fields.nth(5)?.parse::<u64>().ok()?;
    let local = match addr.len() {
        8 => std::net::Ipv4Addr::from(u32::from_str_radix(addr, 16).ok()?.to_le_bytes())
            .is_loopback(),
        32 => {
            let mut bytes = [0u8; 16];
            for (dst, part) in bytes
                .chunks_exact_mut(4)
                .zip(addr.as_bytes().chunks_exact(8))
            {
                dst.copy_from_slice(
                    &u32::from_str_radix(std::str::from_utf8(part).ok()?, 16)
                        .ok()?
                        .to_le_bytes(),
                );
            }
            let ip = std::net::Ipv6Addr::from(bytes);
            ip.is_loopback() || ip.to_ipv4_mapped().is_some_and(|v| v.is_loopback())
        }
        _ => return None,
    };
    Some((
        inode,
        if local {
            Binding::Local
        } else {
            Binding::Bound
        },
    ))
}

#[cfg(target_os = "linux")]
pub fn binding(pid: u32, port: u16) -> Binding {
    use std::{
        collections::BTreeMap,
        fs,
        io::{BufRead, BufReader},
    };
    let root = std::path::PathBuf::from(format!("/proc/{pid}"));
    let mut sockets = BTreeMap::new();
    for table in ["net/udp", "net/udp6"] {
        let file = match fs::File::open(root.join(table)) {
            Ok(file) => file,
            Err(e) if table == "net/udp6" && e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(_) => return Binding::Unknown,
        };
        for row in BufReader::new(file).lines().take(65537).enumerate() {
            let (n, Ok(line)) = row else {
                return Binding::Unknown;
            };
            if n == 65536 {
                return Binding::Unknown;
            }
            if let Some((inode, kind)) = candidate(&line, port) {
                sockets.insert(inode, kind);
            }
        }
    }
    if sockets.is_empty() {
        return Binding::Unbound;
    }
    let Ok(fds) = fs::read_dir(root.join("fd")) else {
        return Binding::Unknown;
    };
    let mut result = Binding::Unbound;
    for entry in fds {
        let link = match entry.and_then(|e| fs::read_link(e.path())) {
            Ok(link) => link,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(_) => return Binding::Unknown,
        };
        let Some(inode) = link
            .to_str()
            .and_then(|v| v.strip_prefix("socket:["))
            .and_then(|v| v.strip_suffix(']'))
            .and_then(|v| v.parse::<u64>().ok())
        else {
            continue;
        };
        match sockets.get(&inode) {
            Some(Binding::Bound) => return Binding::Bound,
            Some(Binding::Local) => result = Binding::Local,
            _ => (),
        }
    }
    result
}
#[cfg(not(target_os = "linux"))]
pub fn binding(_: u32, _: u16) -> Binding {
    Binding::Unknown
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn nested_mod_tables_round_trip_and_independent_caves_stay_independent() {
        let mut room = Room::demo();
        let config = std::sync::Arc::make_mut(&mut room.mods[0].config);
        config.insert(
            "first".into(),
            serde_json::json!({"n":12,"v":[true,"x\ny"]}),
        );
        let shared = camp_core::files(&room, false);
        assert_eq!(
            shared["Master/modoverrides.lua"],
            shared["Caves/modoverrides.lua"]
        );
        assert!(shared["Master/modoverrides.lua"]
            .contains(r#"["first"] = {["n"] = 12, ["v"] = {true, "x\ny"}}"#));
        room.same_mods = false;
        room.mods[0].cave_config = Some(Default::default());
        let raw = serde_json::to_vec(&room).unwrap();
        let restored: Room = serde_json::from_slice(&raw).unwrap();
        assert_eq!(room, restored);
        let separate = camp_core::files(&restored, false);
        assert_eq!(
            separate["Master/modoverrides.lua"],
            shared["Master/modoverrides.lua"]
        );
        assert!(!separate["Caves/modoverrides.lua"].contains("first"));
    }
    #[test]
    fn physics_team_respects_the_original_engine_and_world_count() {
        let mut r = Room::new(1);
        r.engine = GameEngine::StarveJit;
        r.caves = true;
        assert_eq!(physics_team(&r, false, 2), None);
        r.campfire_vm = true;
        r.campfire_preview = true;
        assert_eq!(physics_team(&r, false, 2), None);
        r.campfire_memory = true;
        assert_eq!(physics_team(&r, true, 2), None);
        assert_eq!(physics_team(&r, false, 1), Some(1));
        assert_eq!(physics_team(&r, false, 2), Some(1));
        assert_eq!(physics_team(&r, false, 4), Some(2));
        assert_eq!(physics_team(&r, false, 8), None);
        r.tuning = Tuning::Balanced;
        assert!(!native_resources(&r, false, "768999"));
        r.tuning = Tuning::Combined;
        assert!(native_resources(&r, false, "768999"));
        assert!(!native_resources(&r, true, "768999"));
        assert!(!native_resources(&r, false, "unknown"));
        r.caves = false;
        assert_eq!(physics_team(&r, false, 2), Some(2));
        r.engine = GameEngine::Stock;
        assert!(!native_resources(&r, false, "768999"));
        assert_eq!(physics_team(&r, false, 2), None);
    }

    #[test]
    fn legacy_and_stock_do_not_opt_in() {
        let mut r: Room = serde_json::from_str(r#"{"id":1,"engine":"starvejit"}"#).unwrap();
        assert_eq!(profile(&r, false), Tuning::Standard);
        r.tuning = Tuning::Compact;
        assert_eq!(profile(&r, true), Tuning::Standard);
        let mut cmd = std::process::Command::new("unused");
        tune(&mut cmd, profile(&r, false));
        assert!(cmd
            .get_envs()
            .any(|(name, value)| name == "STARVEJIT_SLAB_RESERVE_MB"
                && value == Some(std::ffi::OsStr::new("8"))));
        assert!(!r.auto_threads && !r.split_threads);
        r.tuning = Tuning::from_switches(true, true);
        let wire = serde_json::to_value(&r).unwrap();
        assert_eq!(wire["tuning"], "compact");
        assert_eq!(wire["balance_cpu"], true);
        assert_eq!(
            serde_json::from_value::<Room>(wire).unwrap().tuning,
            Tuning::Combined
        );
        let old: Room =
            serde_json::from_str(r#"{"id":2,"tuning":"compact","split_threads":true}"#).unwrap();
        assert!(old.split_threads && !old.auto_threads && old.tuning == Tuning::Compact);
        let mut paired = std::process::Command::new("unused");
        tune(&mut paired, profile(&r, false));
        for (key, val) in [
            ("STARVEJIT_JIT_FRAME_BUDGET_US", "2500"),
            ("STARVEJIT_MJIT_HOTFUNC", "8"),
            ("STARVEJIT_SLAB_RESERVE_MB", "8"),
            ("STARVEJIT_MJIT_MAX_MB", "64"),
            ("MALLOC_ARENA_MAX", "2"),
        ] {
            assert!(paired
                .get_envs()
                .any(|(k, v)| k == key && v == Some(std::ffi::OsStr::new(val))));
        }
        for mode in [
            Tuning::Standard,
            Tuning::Balanced,
            Tuning::Compact,
            Tuning::Combined,
        ] {
            assert_eq!(Tuning::from_switches(mode.cpu(), mode.memory()), mode);
        }
        r.engine = GameEngine::Stock;
        assert_eq!(profile(&r, false), Tuning::Standard);
        assert_eq!(
            (sample_period(false, false), sample_period(true, false)),
            (12, 30)
        );
    }
    #[test]
    fn mod_payload_dropped_after_sync_and_logs_shared() {
        let mut r = Room::demo();
        std::sync::Arc::make_mut(&mut r.mods[0].config)
            .insert("large".into(), serde_json::json!("v".repeat(100000)));
        let draft = r.clone();
        assert!(std::sync::Arc::ptr_eq(
            &draft.mods[0].config,
            &r.mods[0].config
        ));
        let old = r.enabled_mods().count();
        let r = launch_room(r);
        assert_eq!(r.enabled_mods().count(), old);
        assert!(r.mods[0].config.is_empty());
        let mut status = camp_core::Status::stopped(1);
        status.shards.push(camp_core::Shard {
            logs: std::sync::Arc::new(vec!["sample".into()]),
            ..Default::default()
        });
        let other = status.clone();
        assert!(std::sync::Arc::ptr_eq(
            &status.shards[0].logs,
            &other.shards[0].logs
        ));
        let lean = serde_json::to_value(other.without_logs()).unwrap();
        assert!(lean["shards"][0].get("logs").is_none());
        assert_eq!(status.shards[0].logs.len(), 1);
    }
    #[test]
    fn udp_namespace_requires_exact_port_and_inode() {
        let row="  30: 00000000:2B07 00000000:0000 07 00000000:00000000 00:00000000 00000000 1000 0 12345 2 0 0";
        assert_eq!(candidate(row, 11015), Some((12345, Binding::Bound)));
        assert_eq!(candidate(row, 11016), None);
        assert_eq!(
            candidate(&row.replace("00000000:2B07", "0100007F:2B07"), 11015),
            Some((12345, Binding::Local))
        );
        assert_eq!(
            candidate(
                &row.replace("00000000:2B07", "00000000000000000000000001000000:2B07"),
                11015
            ),
            Some((12345, Binding::Local))
        );
    }
}
