//! Stable, unprivileged systemd entry points. No updater process stays running.
//! Only a successful local HTTPS probe makes a trial binary the active one.
use crate::{catalog, storage, Any};
use camp_core::PanelUpdate;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    env, fs,
    io::{Read, Write},
    os::unix::{fs::PermissionsExt, process::CommandExt},
    path::PathBuf,
    process::{Command, Stdio},
    time::{Duration, Instant},
};
const FACTORY: &str = "/opt/campfire/current/bin/dst-console";
const ROOT: &str = "/var/lib/campfire/panel-updates";
const FILE: &str = "selection.json";
const VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Clone, Serialize, Deserialize)]
struct Slot {
    version: String,
    // Empty only for the read-only binary installed by the terminal installer.
    hash: String,
}
#[derive(Serialize, Deserialize)]
struct Selection {
    factory: PathBuf,
    active: Slot,
    previous: Option<Slot>,
    pending: Option<Slot>,
    trial: bool,
    message: String,
    reverted: bool,
}
fn directory() -> Any<PathBuf> {
    let root = PathBuf::from(ROOT);
    if root.is_symlink() {
        return Err("更新目录不能是符号链接".into());
    }
    Ok(root)
}
impl Selection {
    fn load() -> Any<Self> {
        let factory = fs::canonicalize(FACTORY)?;
        let file = directory()?.join(FILE);
        if file.try_exists()? {
            if file.is_symlink() || !file.is_file() || fs::metadata(&file)?.len() > 16384 {
                return Err("版本记录异常".into());
            }
            let saved: Self = serde_json::from_slice(&fs::read(file)?)?;
            if saved.factory == factory {
                return Ok(saved);
            }
        }
        // A new root-installed factory supersedes older user-space selections.
        Ok(Self {
            factory,
            active: Slot {
                version: VERSION.into(),
                hash: String::new(),
            },
            previous: None,
            pending: None,
            trial: false,
            message: String::new(),
            reverted: false,
        })
    }
    fn save(&self) -> Any<()> {
        let dir = directory()?;
        storage::store(&dir.join(FILE), &serde_json::to_vec(self)?)?;
        fs::File::open(dir)?.sync_all()?;
        Ok(())
    }
    fn fallback(&mut self) -> Any<()> {
        let failed = self.pending.take().ok_or("缺少待验证的程序")?;
        let v = &failed.version;
        self.trial = false;
        self.reverted = true;
        self.message = format!(
            "v{v} 启动或校验失败，已自动恢复 v{}。详情见 sudo campfire logs。",
            self.active.version
        );
        eprintln!("{}", self.message);
        self.save()?;
        self.remove_unused(&failed);
        Ok(())
    }
    fn remove_unused(&self, slot: &Slot) {
        if !slot.hash.is_empty()
            && slot.hash != self.active.hash
            && !self.previous.as_ref().is_some_and(|s| s.hash == slot.hash)
        {
            if let Ok(path) = artifact(&slot.hash) {
                let _ = fs::remove_file(path);
            }
        }
    }
}
fn artifact(hash: &str) -> Any<PathBuf> {
    if !catalog::sha(hash) {
        return Err("版本文件摘要无效".into());
    }
    Ok(directory()?.join(format!("console-{hash}")))
}
fn verify(slot: &Slot) -> Any<PathBuf> {
    if catalog::ver(&slot.version).is_none() {
        return Err("版本号无效".into());
    }
    if slot.hash.is_empty() {
        return Ok(FACTORY.into());
    }
    let path = artifact(&slot.hash)?;
    let meta = fs::symlink_metadata(&path)?;
    if !meta.is_file() || meta.len() > 32 << 20 || meta.permissions().mode() & 0o100 == 0 {
        return Err("目标程序不可执行".into());
    }
    let mut sha = Sha256::new();
    std::io::copy(&mut fs::File::open(&path)?.take((32 << 20) + 1), &mut sha)?;
    if format!("{:x}", sha.finalize()) != slot.hash {
        return Err("目标程序摘要不一致".into());
    }
    Ok(path)
}
pub fn managed() -> bool {
    env::var_os("CAMPFIRE_MANAGED").as_deref() == Some(std::ffi::OsStr::new("1"))
}
pub fn in_trial() -> Any<bool> {
    Ok(Selection::load()?.pending.is_some())
}
pub fn describe(info: &mut PanelUpdate) {
    info.running = VERSION.into();
    if !managed() {
        return;
    }
    info.self_signed = std::path::Path::new("/etc/campfire/self-signed").exists();
    info.host_tools = std::path::Path::new("/usr/local/lib/campfire/network.sh").is_file();
    match Selection::load() {
        Ok(s) => {
            info.managed = true;
            info.previous = s.previous.map(|v| v.version).unwrap_or_default();
            info.pending = s.pending.map(|v| v.version).unwrap_or_default();
            info.notice = s.message;
            info.reverted = s.reverted;
        }
        Err(err) => {
            info.notice = format!("无法读取面板版本记录：{err}");
            info.reverted = true;
        }
    }
}
pub fn stage(version: &str, bytes: &[u8]) -> Any<()> {
    if !managed() || catalog::ver(version) <= catalog::ver(VERSION) {
        return Err("目标版本必须高于当前版本".into());
    }
    // Ignore all other tar members, including service scripts and room files.
    if bytes.len() < 64 || bytes[..6] != [0x7f, b'E', b'L', b'F', 2, 1] || bytes[18..20] != [62, 0]
    {
        return Err("下载内容不是 Linux x86-64 面板程序".into());
    }
    let mut s = Selection::load()?;
    if s.active.version != VERSION || s.pending.is_some() {
        return Err("面板已切换，请刷新页面".into());
    }
    let slot = Slot {
        version: version.into(),
        hash: format!("{:x}", Sha256::digest(bytes)),
    };
    let path = artifact(&slot.hash)?;
    if s.active.hash == slot.hash {
        return Err("新版程序与当前二进制相同".into());
    }
    storage::store(&path, bytes)?;
    fs::set_permissions(&path, fs::Permissions::from_mode(0o700))?;
    fs::File::open(&path)?.sync_all()?;
    s.pending = Some(slot);
    s.save()
}
pub fn rollback(expected: &str) -> Any<String> {
    if !managed() {
        return Err("只支持云端托管服务".into());
    }
    let mut s = Selection::load()?;
    let slot = s.previous.clone().ok_or("没有保留的上一版")?;
    if slot.version != expected || s.active.version != VERSION || s.pending.is_some() {
        return Err("可回退版本已改变，请刷新后重试".into());
    }
    verify(&slot)?;
    s.pending = Some(slot);
    s.save()?;
    Ok(expected.into())
}
fn launch(version_only: bool) -> Any<()> {
    let mut s = Selection::load()?;
    if !version_only {
        if s.trial {
            s.fallback()?;
        } else if s.pending.is_some() {
            // Persist before exec: a crash or power loss must not retry a bad build.
            s.trial = true;
            s.save()?;
        }
    }
    let mut path = None;
    if s.trial && !version_only {
        match verify(s.pending.as_ref().ok_or("试运行记录不完整")?) {
            Ok(p) => path = Some(p),
            Err(e) => {
                eprintln!("面板校验失败：{e}");
                s.fallback()?;
            }
        }
    }
    let path = match path {
        Some(path) => path,
        None => verify(&s.active)?,
    };
    let mut cmd = Command::new(path);
    if version_only {
        cmd.arg("--version");
    } else {
        cmd.args(env::args_os().skip(2))
            .env("CAMPFIRE_MANAGED", "1");
    }
    // Keep the same PID and systemd's normal SIGTERM semantics.
    Err(cmd.exec().into())
}
#[derive(Deserialize)]
struct Health {
    version: String,
}
fn probe(host: &str, port: u16, key: &str, version: &str) -> Any<bool> {
    // No redirects, proxies or external connection. Never put the key in argv.
    let mut child = Command::new("/usr/bin/curl")
        .args([
            "-q",
            "--silent",
            "--fail",
            "--noproxy",
            "*",
            "--proto",
            "=https",
            "--max-time",
            "3",
            "--max-filesize",
            "16777216",
            "--connect-to",
            &format!("{host}:{port}:127.0.0.1:{port}"),
            "--cacert",
            "/etc/campfire/panel.crt",
            "--header",
            "@-",
            "--",
            &format!("https://{host}:{port}/api/state"),
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()?;
    let sent = writeln!(
        child.stdin.take().ok_or("无法打开探测请求")?,
        "X-Camp-Key: {key}"
    );
    let output = child.wait_with_output()?;
    if sent.is_err() || !output.status.success() {
        return Ok(false);
    }
    let h = serde_json::from_slice::<Health>(&output.stdout)?;
    if h.version != version {
        return Err("实际运行版本与发布标签不符".into());
    }
    Ok(true)
}
fn confirm() -> Any<()> {
    let Some(next) = Selection::load()?.pending else {
        return Ok(());
    };
    let host = env::var("CAMPFIRE_HOST")?;
    let port: u16 = env::var("CAMPFIRE_PORT")?.parse()?;
    if !host
        .bytes()
        .all(|c| c.is_ascii_alphanumeric() || c == b'.' || c == b'-')
    {
        return Err("无效的监听地址".into());
    }
    let key = fs::read_to_string("/var/lib/campfire/data/owner.key")?;
    let key = key.trim();
    if key.len() != 48 || !key.bytes().all(|c| c.is_ascii_hexdigit()) {
        return Err("管理员密钥异常".into());
    }
    let end = Instant::now() + Duration::from_secs(18);
    while Instant::now() < end {
        let mut s = Selection::load()?;
        let Some(p) = s.pending.as_ref() else {
            return Ok(());
        };
        if s.trial
            && p.hash == next.hash
            && p.version == next.version
            && probe(&host, port, key, &next.version)?
        {
            let old = std::mem::replace(&mut s.active, next);
            s.pending = None;
            s.trial = false;
            s.reverted = false;
            s.message = format!(
                "已从 v{} 切换到 v{}，HTTPS 登录和房间读取正常。",
                old.version, s.active.version
            );
            let remove = s.previous.replace(old);
            s.save()?;
            if let Some(slot) = remove {
                s.remove_unused(&slot);
            }
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(350));
    }
    Err("新版 HTTPS 健康检查超时，将恢复原版".into())
}
pub fn dispatch() -> Option<Any<()>> {
    let flag = env::args_os().nth(1)?;
    let flag = flag.to_str()?;
    if !matches!(flag, "--panel-run" | "--panel-version" | "--panel-confirm") {
        return None;
    }
    if unsafe { libc::geteuid() } == 0 {
        return Some(Err("面板启动器拒绝以 root 运行".into()));
    }
    unsafe {
        libc::umask(0o077);
    }
    Some(match flag {
        "--panel-confirm" => confirm(),
        "--panel-version" => launch(true),
        _ => launch(false),
    })
}
