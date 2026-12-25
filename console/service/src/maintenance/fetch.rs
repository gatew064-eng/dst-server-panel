//! A fixed-endpoint HTTPS client backed by the OS curl. Output is spooled to
//! a private temporary directory, never loaded as an unbounded log in RAM.
use super::{Any, Jobs, Layout, Scratch};
use std::{
    fs::{self, File},
    io::{Read, Seek, SeekFrom},
    path::Path,
    process::{Command, Stdio},
    time::{Duration, Instant},
};

pub(super) fn tool(name: &str) -> Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let mut cmd = Command::new(
            std::path::PathBuf::from(
                std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into()),
            )
            .join("System32")
            .join(format!("{name}.exe")),
        );
        cmd.creation_flags(0x08000000);
        cmd
    }
    #[cfg(unix)]
    {
        Command::new(Path::new("/usr/bin").join(name))
    }
}
fn tail(f: &Path) -> String {
    let Ok(mut reader) = File::open(f) else {
        return String::new();
    };
    let size = reader.metadata().map_or(0, |m| m.len());
    let _ = reader.seek(SeekFrom::Start(size.saturating_sub(16384)));
    let mut bytes = Vec::new();
    let _ = reader.take(16384).read_to_end(&mut bytes);
    String::from_utf8_lossy(&bytes).into_owned()
}
#[derive(Debug)]
pub(super) struct SteamRetry(pub &'static str);
impl std::fmt::Display for SteamRetry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}，请检查 Steam 网络和磁盘后继续安装", self.0)
    }
}
impl std::error::Error for SteamRetry {}
pub(super) fn run(
    jobs: &Jobs,
    cmd: &mut Command,
    log: &Path,
    timeout: u64,
    name: &str,
) -> Any<String> {
    jobs.check()?;
    let fd = File::create(log)?;
    cmd.stdin(Stdio::null()).stdout(fd.try_clone()?).stderr(fd);
    for (key, _) in std::env::vars_os() {
        let k = key.to_string_lossy();
        if k.starts_with("STARVEJIT_")
            || k.starts_with("DST_RUST_")
            || matches!(k.as_ref(), "LD_PRELOAD" | "LD_AUDIT" | "LD_LIBRARY_PATH")
        {
            cmd.env_remove(key);
        }
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
        unsafe {
            cmd.pre_exec(|| {
                libc::setpriority(libc::PRIO_PROCESS, 0, 10);
                libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGTERM);
                Ok(())
            });
        }
    }
    let mut child = cmd.spawn().map_err(|e| format!("{name} 启动失败 · {e}"))?;
    let start = Instant::now();
    let mut report = 0;
    #[cfg(target_os = "linux")]
    let mut download = super::download::Progress::default();
    loop {
        if let Some(rc) = child.try_wait()? {
            jobs.check()?;
            let output = tail(log);
            if rc.success() {
                return Ok(output);
            }
            let n = rc.code().unwrap_or(-1);
            let detail = match (name, n) {
                ("curl", 6) => "域名解析失败",
                ("curl", 22) => "远端拒绝请求或文件不存在",
                ("curl", 28) => "网络请求超时",
                ("curl", 60) => "系统证书校验失败",
                ("curl", 63) => "下载超出大小限制",
                ("SteamCMD", _) if output.contains("No space") => "磁盘空间不足",
                ("SteamCMD", 8)
                    if !output.contains("No subscription")
                        && !output.contains("Disk write failure")
                        && !output.contains("Permission denied") =>
                {
                    return Err(SteamRetry("SteamCMD 返回 8").into())
                }
                ("SteamCMD", _) => "检查 Steam 连接、32 位依赖或剩余空间，可继续安装",
                _ => "请检查网络、磁盘与安装权限",
            };
            return Err(format!("{name} 返回 {n} · {detail}").into());
        }
        let elapsed = start.elapsed().as_secs();
        let overflow = fs::metadata(log).is_ok_and(|m| m.len() > 32 << 20);
        if jobs.check().is_err() || elapsed > timeout || overflow {
            #[cfg(unix)]
            unsafe {
                libc::kill(-(child.id() as i32), libc::SIGKILL);
            }
            let _ = child.kill();
            let _ = child.wait();
            jobs.check()?;
            return Err(if overflow {
                format!("{name} 输出异常，任务已停止")
            } else {
                format!("{name} 超时，可稍后重试")
            }
            .into());
        }
        if matches!(name, "SteamCMD" | "创意工坊") && elapsed > report + 3 {
            report = elapsed;
            let info = tail(log);
            let last = info
                .lines()
                .rev()
                .find(|s| !s.trim().is_empty())
                .unwrap_or("");
            if last.contains("Connecting anonymously") {
                jobs.stage("正在连接 Steam 匿名下载服务");
            } else if name == "创意工坊" {
                if let Some(id) = info
                    .rsplit_once("Downloading item ")
                    .and_then(|(_, s)| s.split_whitespace().next())
                    .filter(|s| camp_core::workshop_id(s))
                {
                    jobs.stage(format!("正在下载工坊条目 {id}"));
                }
            }
            #[cfg(target_os = "linux")]
            if name == "SteamCMD" && download.report(jobs, &info, elapsed) {
                jobs.check()?;
                // SteamCMD and any helper share this private process group.
                // Give Steam time to flush its manifest before the sole retry.
                let group = -(child.id() as i32);
                unsafe {
                    libc::kill(group, libc::SIGTERM);
                }
                let deadline = Instant::now() + Duration::from_secs(8);
                while child.try_wait()?.is_none() && Instant::now() < deadline {
                    std::thread::sleep(Duration::from_millis(150));
                }
                if child.try_wait()?.is_none() {
                    unsafe {
                        libc::kill(group, libc::SIGKILL);
                    }
                }
                let _ = child.wait();
                jobs.check()?;
                return Err(SteamRetry("专服下载连续 3 分钟无进度").into());
            }
            if let Some(p) = info
                .rsplit_once("progress: ")
                .and_then(|(_, s)| s.split_whitespace().next())
                .and_then(|s| s.parse::<f32>().ok())
                .filter(|v| (0.0..=100.0).contains(v))
            {
                if name == "创意工坊" {
                    jobs.stage(format!("SteamCMD · 当前阶段 {p:.1}%"));
                }
            }
        }
        std::thread::sleep(Duration::from_millis(if name == "curl" { 60 } else { 350 }));
    }
}
// URLs and request bodies are constructed only in trusted server code.
pub(super) fn request(
    layout: &Layout,
    url: &str,
    accept: &str,
    form: Option<&str>,
    limit: u64,
) -> Any<Vec<u8>> {
    let scratch = Scratch::new(&layout.root.join("downloads"))?;
    let dest = scratch.0.join("payload");
    let mut cmd = tool("curl");
    let timeout = if limit > 2 << 20 { 150 } else { 22 };
    cmd.args([
        "-q",
        "--proto",
        "=https",
        "--proto-redir",
        "=https",
        "--fail",
        "--silent",
        "--show-error",
        "--location",
        "--max-redirs",
        "5",
        "--connect-timeout",
        "9",
        "--speed-limit",
        "512",
        "--speed-time",
        "16",
        "--max-time",
        &timeout.to_string(),
        "--max-filesize",
        &limit.to_string(),
        "--user-agent",
        concat!("Campfire-DST/", env!("CARGO_PKG_VERSION")),
        "-H",
        &format!("Accept: {accept}"),
        "--output",
    ])
    .arg(&dest);
    if accept == "text/html" {
        cmd.arg("--compressed");
    }
    if let Some(data) = form {
        cmd.arg("--data").arg(data);
    }
    cmd.arg("--").arg(url);
    run(
        &layout.jobs,
        &mut cmd,
        &scratch.0.join("net.log"),
        timeout + 3,
        "curl",
    )?;
    let mut bytes = Vec::new();
    File::open(dest)?.take(limit + 1).read_to_end(&mut bytes)?;
    if bytes.is_empty() || bytes.len() as u64 > limit {
        return Err("远程文件为空或过大".into());
    }
    Ok(bytes)
}
pub(super) fn json(layout: &Layout, url: &str) -> Any<serde_json::Value> {
    Ok(serde_json::from_slice(&request(
        layout,
        url,
        "application/json",
        None,
        1 << 20,
    )?)?)
}
#[cfg(any(unix, test))]
pub(super) fn extract(raw: &[u8], names: &[&str]) -> Any<Vec<Vec<u8>>> {
    // Never interpret archive paths as paths on disk. Copy only exact regular
    // file members, checking every checksum, type, length and the gzip trailer.
    use flate2::read::GzDecoder;
    let mut stream = GzDecoder::new(raw).take(64 * 1024 * 1024 + 1);
    let mut files = vec![Vec::new(); names.len()];
    let mut h = [0u8; 512];
    let mut total = 0u64;
    for _ in 0..512 {
        stream.read_exact(&mut h)?;
        if h.iter().all(|v| *v == 0) {
            let mut rest = Vec::new();
            stream.take(65537).read_to_end(&mut rest)?;
            if rest.len() < 512
                || rest.len() > 65536
                || rest.iter().any(|&v| v != 0)
                || files.iter().any(Vec::is_empty)
            {
                return Err("压缩包尾部异常或缺少必要组件".into());
            }
            return Ok(files);
        }
        let oct = |data: &[u8]| -> Any<u64> {
            Ok(u64::from_str_radix(
                std::str::from_utf8(data)?.trim_matches(['\0', ' ']),
                8,
            )?)
        };
        let expected = oct(&h[148..156])?;
        h[148..156].fill(32);
        if h.iter().map(|&n| n as u64).sum::<u64>() != expected {
            return Err("归档头校验失败".into());
        }
        let size = oct(&h[124..136])?;
        if size > 32 << 20 || total + size > 56 << 20 {
            return Err("压缩包展开后超出限制".into());
        }
        total += size;
        let name = std::str::from_utf8(&h[..100])?.trim_end_matches('\0');
        if let Some(i) = names.iter().position(|n| *n == name) {
            if !matches!(h[156], 0 | b'0')
                || !files[i].is_empty()
                || size == 0
                || h[345..500].iter().any(|&n| n != 0)
            {
                return Err("组件不为普通文件或名称重复".into());
            }
            files[i].resize(size as usize, 0);
            stream.read_exact(&mut files[i])?;
        } else if std::io::copy(&mut stream.by_ref().take(size), &mut std::io::sink())? != size {
            return Err("压缩包不完整".into());
        }
        let padding = (512 - size % 512) % 512;
        stream.read_exact(&mut h[..padding as usize])?;
    }
    Err("压缩包条目异常".into())
}
