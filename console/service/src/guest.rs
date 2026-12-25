//! Windows host side of the local Ubuntu mode. QEMU never writes to the supplied image.
use crate::{Any, Layout};
use camp_core::*;
use flate2::{write::GzEncoder, Compression};
use std::{
    fs::{self, File},
    io::{BufRead, BufReader, Read, Write},
    net::TcpListener,
    os::windows::process::CommandExt,
    path::Path,
    process::{Command, Stdio},
    sync::mpsc::{self, Receiver},
    thread,
    time::{Duration, Instant},
};
fn entry(buf: &mut Vec<u8>, serial: &mut usize, name: &str, body: &[u8], mode: usize) -> Any<()> {
    buf.extend_from_slice(b"070701");
    for val in [
        *serial,
        mode,
        0,
        0,
        1,
        0,
        body.len(),
        0,
        0,
        0,
        0,
        name.len() + 1,
        0,
    ] {
        write!(&mut *buf, "{val:08x}")?;
    }
    *serial += 1;
    buf.extend_from_slice(name.as_bytes());
    buf.push(0);
    while buf.len() % 4 != 0 {
        buf.push(0)
    }
    buf.extend_from_slice(body);
    while buf.len() % 4 != 0 {
        buf.push(0)
    }
    Ok(())
}
fn image(ctx: &Layout, room: &Room, target: &Path) -> Any<()> {
    let mut items = Vec::new();
    let mut serial = 945000;
    entry(&mut items, &mut serial, "rust", b"", 0o040755)?;
    entry(
        &mut items,
        &mut serial,
        "rust/dst-agent",
        &fs::read(ctx.bin.join("dst-agent"))?,
        0o100755,
    )?;
    if room.engine == GameEngine::StarveJit {
        entry(&mut items, &mut serial, "rust/engine", b"", 0o040755)?;
        for name in SJ_LIBS {
            entry(
                &mut items,
                &mut serial,
                &format!("rust/engine/{name}"),
                &fs::read(ctx.sj_dir().join(name))?,
                0o100644,
            )?;
        }
    }
    let mut local = room.clone();
    local.token.clear();
    local.lan = true;
    local.offline = true;
    entry(
        &mut items,
        &mut serial,
        "rust/camp.json",
        &serde_json::to_vec(&local)?,
        0o100600,
    )?;
    entry(&mut items, &mut serial, "TRAILER!!!", b"", 0)?;
    let mut src = File::open(ctx.vm.join("lab-init.gz"))?;
    let mut file = File::create(target)?;
    let len = std::io::copy(&mut src, &mut file)?;
    file.write_all(&[0; 3][..((4 - len % 4) % 4) as usize])?;
    let mut encoder = GzEncoder::new(file, Compression::fast());
    encoder.write_all(&items)?;
    encoder.finish()?.sync_all()?;
    Ok(())
}
fn qemu(ctx: &Layout, name: &str) -> Command {
    let mut cmd = Command::new(ctx.tools().join("qemu").join(name));
    cmd.creation_flags(0x08000000).stdin(Stdio::null());
    cmd
}
fn disk(ctx: &Layout, room: &Room) -> Any<()> {
    let base = ctx.root.join("ubuntu-base.qcow2");
    if !base.exists() {
        let tmp = base.with_extension("copy");
        fs::copy(ctx.vm.join("lab.qcow2"), &tmp)?;
        fs::rename(&tmp, &base)?;
    }
    let folder = ctx.machine(room.id);
    fs::create_dir_all(&folder)?;
    if !folder.join("disk.qcow2").exists() {
        let result = qemu(ctx, "qemu-img.exe")
            .current_dir(&folder)
            .args([
                "create",
                "-f",
                "qcow2",
                "-F",
                "qcow2",
                "-b",
                r"..\..\ubuntu-base.qcow2",
                "incoming.qcow2",
            ])
            .output()?;
        if !result.status.success() {
            return Err(format!(
                "无法建立房间差分磁盘 · {}",
                String::from_utf8_lossy(&result.stderr)
            )
            .into());
        }
        fs::rename(folder.join("incoming.qcow2"), folder.join("disk.qcow2"))?;
    }
    Ok(())
}
fn opts(p: &Path) -> String {
    p.to_string_lossy()
        .trim_start_matches(r"\\?\")
        .replace(',', ",,")
}
pub fn run(
    ctx: &Layout,
    room: &Room,
    steps: &Receiver<Action>,
    mut update: impl FnMut(Status),
) -> Any<Status> {
    let begin = Instant::now();
    let mut interim = Status {
        room: room.id,
        phase: "starting".into(),
        active: true,
        message: "正在准备 Ubuntu 差分磁盘".into(),
        ..Default::default()
    };
    update(interim.clone());
    disk(ctx, room)?;
    let folder = ctx.machine(room.id);
    let ramdisk = folder.join("boot.gz");
    image(ctx, room, &ramdisk)?;
    let socket = TcpListener::bind(("127.0.0.1", 0))?;
    socket.set_nonblocking(true)?;
    let mut output = File::create(folder.join("ubuntu.log"))?;
    let log = output.try_clone()?;
    let mut child = qemu(ctx, "qemu-system-x86_64.exe")
        .current_dir(&folder)
        .arg("-L")
        .arg(ctx.tools().join("qemu/share"))
        .args([
            "-machine",
            "pc",
            "-accel",
            "whpx",
            "-m",
            &room.memory.to_string(),
            "-smp",
            &room.cores.to_string(),
            "-no-reboot",
            "-display",
            "none",
            "-monitor",
            "none",
            "-serial",
            &format!("tcp:127.0.0.1:{}", socket.local_addr()?.port()),
            "-nic",
            "none",
        ])
        .arg("-kernel")
        .arg(
            ctx.tools()
                .join("noble-server-cloudimg-amd64-vmlinuz-generic"),
        )
        .args([
            "-initrd",
            "boot.gz",
            "-append",
            "console=ttyS0 loglevel=5 rdinit=/rust/dst-agent panic=1 reboot=t random.trust_cpu=on",
            "-drive",
            "if=virtio,file=disk.qcow2,format=qcow2,cache=writeback",
            "-drive",
            &format!(
                "if=virtio,file={},format=raw,readonly=on",
                opts(&ctx.vm.join("mods.tar"))
            ),
        ])
        .stdout(log.try_clone()?)
        .stderr(log)
        .spawn()?;
    interim.message = "正在启动 Ubuntu 虚拟机".into();
    update(interim.clone());
    let mut stream = loop {
        if let Ok((stream, _)) = socket.accept() {
            break stream;
        }
        if let Some(rc) = child.try_wait()? {
            return Err(format!("Ubuntu 启动失败 ({rc})，请查看实例的 ubuntu.log").into());
        }
        if begin.elapsed().as_secs() > 50 {
            let _ = child.kill();
            let _ = child.wait();
            return Err("Ubuntu 串口连接超时".into());
        }
        thread::sleep(Duration::from_millis(80));
    };
    drop(socket);
    // Windows inherits FIONBIO from the listening socket. The dedicated
    // reader must wait for the first kernel line, not exit on WouldBlock.
    stream.set_nonblocking(false)?;
    stream.set_nodelay(true)?;
    stream.set_write_timeout(Some(Duration::from_secs(3)))?;
    let incoming = stream.try_clone()?;
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let mut input = BufReader::new(incoming);
        loop {
            let mut line = Vec::new();
            match Read::by_ref(&mut input)
                .take(131072)
                .read_until(b'\n', &mut line)
            {
                Ok(0) => break,
                Ok(_) => {}
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(e) => {
                    let _ = writeln!(output, "Serial read ended: {e}");
                    break;
                }
            }
            let Ok(text) = std::str::from_utf8(&line) else {
                continue;
            };
            if let Some((_, json)) = text.split_once("CAMP ") {
                match serde_json::from_str::<Status>(json) {
                    Ok(st) => {
                        if tx.send(st).is_err() {
                            break;
                        }
                    }
                    Err(e) => {
                        let _ = writeln!(output, "invalid guest frame {e}");
                    }
                }
            } else {
                let _ = output.write_all(&line);
            }
        }
    });
    let mut ready = false;
    let mut done = None;
    let mut stop = false;
    let mut lost = false;
    let mut sent = Instant::now();
    let mut received = sent;
    loop {
        match rx.recv_timeout(Duration::from_millis(170)) {
            Ok(mut state) => {
                received = Instant::now();
                if !ready {
                    let _ = fs::remove_file(&ramdisk);
                    ready = true;
                }
                state.room = room.id;
                if !state.active {
                    done = Some(state.clone());
                    state.active = true;
                    state.phase = "stopping".into();
                    state.message = "正在同步磁盘并关闭 Ubuntu".into();
                }
                update(state);
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                if !lost && done.is_none() {
                    interim.message = "串口连接已关闭，等待虚拟机自动保存并退出".into();
                    interim.phase = "stopping".into();
                    update(interim.clone());
                }
                lost = true;
                thread::sleep(Duration::from_millis(240));
            }
        }
        if let Some(rc) = child.try_wait()? {
            while let Ok(mut state) = rx.recv_timeout(Duration::from_millis(250)) {
                state.room = room.id;
                if !state.active {
                    done = Some(state);
                }
            }
            let _ = fs::remove_file(&ramdisk);
            if let Some(result) = done {
                return Ok(result);
            }
            return Err(format!("Ubuntu 已退出 ({rc})，请查看实例的 ubuntu.log").into());
        }
        if lost {
            continue;
        }
        if !ready && begin.elapsed().as_secs() > 150 {
            let _ = child.kill();
            let _ = child.wait();
            let _ = fs::remove_file(&ramdisk);
            return Err("Ubuntu 启动未完成，请检查实例日志".into());
        }
        if done.is_some() {
            thread::sleep(Duration::from_millis(120));
            continue;
        }
        if !ready {
            if steps.try_iter().any(|cmd| cmd.op == "stop") {
                stop = true
            }
            continue;
        }
        let job = if stop {
            stop = false;
            Some(Action::named("stop"))
        } else {
            steps.try_recv().ok().or_else(|| {
                (sent.elapsed() >= Duration::from_millis(2600)).then(|| Action::named("status"))
            })
        };
        if let Some(job) = job {
            let mut body = serde_json::to_vec(&job)?;
            body.push(b'\n');
            for part in body.chunks(32) {
                if stream.write_all(part).is_err() {
                    break;
                }
                thread::sleep(Duration::from_millis(12));
            }
            sent = Instant::now();
        }
        if received.elapsed().as_secs() > 90 {
            interim.message = "等待 Ubuntu 响应，暂不允许写入配置".into();
            update(interim.clone());
            received = Instant::now();
        }
    }
}
