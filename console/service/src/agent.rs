//! The offline Ubuntu guest boots directly into this Rust init. No shell or arbitrary RPC.
mod catalog;
mod engine;
mod placement;
#[allow(dead_code)]
mod resources;
mod telemetry;
use camp_core::*;
use engine::{Engine, Paths, R};
use std::{
    fs,
    io::{self, BufRead, Write},
    os::unix::fs::chown,
    path::Path,
    process::{Command, Stdio},
    time::{Duration, Instant},
};
fn system(program: &str, args: &[&str]) -> R<()> {
    let r = Command::new(program)
        .args(args)
        .stdin(Stdio::inherit())
        .output()
        .map_err(|e| format!("{program} · {e}"))?;
    if !r.status.success() {
        return Err(format!(
            "{} · {}",
            program,
            String::from_utf8_lossy(&r.stderr).trim()
        )
        .into());
    }
    Ok(())
}
fn copy_tree(from: &Path, to: &Path) -> R<()> {
    fs::create_dir_all(to)?;
    for f in fs::read_dir(from)? {
        let entry = f?;
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_tree(&entry.path(), &target)?
        } else if entry.file_type()?.is_file() {
            fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}
fn mount() -> R<()> {
    std::env::set_var("PATH", "/usr/sbin:/usr/bin:/sbin:/bin:/");
    std::env::set_var("LC_ALL", "C");
    for (dir, kind) in [
        ("/dev", "devtmpfs"),
        ("/proc", "proc"),
        ("/sys", "sysfs"),
        ("/dev/shm", "tmpfs"),
        ("/dev/pts", "devpts"),
    ] {
        fs::create_dir_all(dir)?;
        system("mount", &["-t", kind, kind, dir])?;
    }
    for dir in ["/run", "/mnt", "/srv", "/root"] {
        fs::create_dir_all(dir)?;
    }
    fs::write("/etc/hosts", "127.0.0.1 localhost dstlab\n")?;
    fs::write("/proc/sys/kernel/hostname", "dstlab\n")?;
    for (file, line) in [
        (
            "/etc/passwd",
            "dst:x:1000:1000:Dedicated:/srv/home:/bin/bash",
        ),
        ("/etc/group", "dst:x:1000:"),
    ] {
        let mut f = fs::OpenOptions::new()
            .append(true)
            .create(true)
            .open(file)?;
        writeln!(f, "{line}")?;
    }
    system("ip", &["link", "set", "lo", "up"])?;
    if !Command::new("stty")
        .args(["-echo", "-onlcr"])
        .status()?
        .success()
    {
        return Err("串口初始化失败".into());
    }
    for _ in 0..100 {
        if Path::new("/dev/vda").exists() {
            break;
        }
        std::thread::sleep(Duration::from_millis(60));
    }
    system("mount", &["-o", "noatime", "/dev/vda", "/srv"])?;
    if !Path::new("/srv/installed").is_file() {
        return Err("离线基础镜像缺少安装标记".into());
    }
    Ok(())
}
fn prepare(r: &Room, p: &Paths) -> R<()> {
    let root = p.folder(r);
    fs::create_dir_all(&root)?;
    for i in 0..2 {
        let dest = root.join(WORLDS[i]).join("save");
        if r.seeded && !dest.exists() {
            copy_tree(&Path::new("/seed").join(WORLDS[i]).join("save"), &dest)?;
        }
    }
    let generated = files(r, true);
    for w in WORLDS {
        for fname in ["worldgenoverride.lua", "leveldataoverride.lua"] {
            let rel = format!("{w}/{fname}");
            let full = root.join(&rel);
            if !generated.contains_key(&rel) && full.is_file() {
                if full.is_symlink() || root.join(w).is_symlink() {
                    return Err("世界配置不能使用链接".into());
                }
                fs::remove_file(full)?;
            }
        }
    }
    for (name, body) in generated {
        let path = root.join(&name);
        let dir = path.parent().ok_or("配置路径错误")?;
        if dir != root && dir.is_symlink() {
            return Err("不允许分片目录为链接".into());
        }
        fs::create_dir_all(dir)?;
        if path.is_symlink() {
            return Err("不允许配置文件为链接".into());
        }
        fs::write(&path, body)?;
    }
    system("chown", &["-R", "1000:1000", "/srv/Camp/World"])?;
    chown("/srv/Camp", Some(1000), Some(1000))?;
    let mods = Path::new("/srv/dst/mods");
    if r.mods
        .iter()
        .any(|m| built_in(&m.id) && !mods.join(format!("lab{}", m.id)).is_dir())
    {
        let stage = mods.join(".camp-incoming");
        fs::create_dir_all(&stage)?;
        system(
            "tar",
            &[
                "xf",
                "/dev/vdb",
                "--no-same-owner",
                "-C",
                "/srv/dst/mods/.camp-incoming",
            ],
        )?;
        for (id, _) in BUNDLED {
            let target = mods.join(format!("lab{id}"));
            if !target.exists() {
                fs::rename(stage.join(id), target)?;
            }
        }
    }
    Ok(())
}
fn reply(st: &Status) -> R<()> {
    let mut output = io::stdout().lock();
    writeln!(output, "CAMP {}", serde_json::to_string(st)?)?;
    output.flush()?;
    Ok(())
}
fn run() -> R<()> {
    println!("CAMP_INIT");
    mount()?;
    println!("CAMP_MOUNTED");
    let mut room: Room = serde_json::from_slice(&fs::read("/rust/camp.json")?)?;
    validate_room(&room)?;
    room.token.clear();
    room.offline = true;
    room.lan = true;
    let p = Paths {
        sj_dir: "/rust/engine".into(),
        game: "/srv/dst".into(),
        root: "/srv".into(),
        guest: true,
        skip_mod_update: false,
    };
    let mut status = Status {
        room: room.id,
        phase: "starting".into(),
        active: true,
        message: "Ubuntu 已就绪，正在准备世界".into(),
        ..Default::default()
    };
    reply(&status)?;
    prepare(&room, &p)?;
    let mut engine = Engine::begin(p, &room)?;
    reply(engine.step())?;
    let input = io::stdin();
    let mut last = Instant::now();
    let mut stopping = false;
    loop {
        let mut poll = libc::pollfd {
            fd: 0,
            events: libc::POLLIN,
            revents: 0,
        };
        let rc = unsafe { libc::poll(&mut poll, 1, 1600) };
        let mut send = false;
        if rc > 0 && poll.revents & libc::POLLIN != 0 {
            let mut line = String::new();
            if input.lock().read_line(&mut line)? > 0 {
                if let Ok(action) = serde_json::from_str::<Action>(&line) {
                    last = Instant::now();
                    send = true;
                    if let Err(e) = engine.command(&action) {
                        status = engine.state.clone();
                        status.message = e.to_string();
                        reply(&status)?;
                        send = false;
                    }
                }
            }
        }
        if !stopping && last.elapsed().as_secs() > 80 {
            stopping = true;
            let _ = engine.command(&Action::named("stop"));
        }
        let st = engine.step();
        if send || !st.active {
            reply(st)?;
        }
        if !st.active {
            break;
        }
    }
    Ok(())
}
fn main() {
    if std::process::id() != 1 {
        eprintln!("dst-agent is the init of the private offline guest.");
        std::process::exit(2)
    }
    if let Err(e) = run() {
        eprintln!("AGENT_ERROR {e}");
        let _ = reply(&Status {
            phase: "failed".into(),
            message: e.to_string(),
            ..Default::default()
        });
    }
    std::thread::sleep(Duration::from_millis(300));
    unsafe {
        libc::sync();
    }
    let _ = system("umount", &["/srv"]);
    unsafe {
        libc::reboot(libc::RB_POWER_OFF);
    }
    loop {
        std::thread::park()
    }
}
