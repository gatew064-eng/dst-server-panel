//! Local SSH launcher. All connection prompts are handled by the user's
//! OpenSSH client. The only local TCP listener is its loopback forward.
use sha2::{Digest, Sha256};
use std::{
    env, fs,
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::Duration,
};
type Any<T> = Result<T, Box<dyn std::error::Error>>;
const REMOTE: &str = include_str!("deploy.sh");
const VERSION: &str = env!("CARGO_PKG_VERSION");
#[cfg(with_release)]
const ARCHIVE: &[u8] = include_bytes!(env!("CAMPFIRE_ARCHIVE"));
#[cfg(not(with_release))]
const ARCHIVE: &[u8] = &[];
const HELP:&str="Campfire-Connect 用户@主机 [--port 22] [-i 密钥文件] [--local-port 17371] [--open-only | --url HTTPS地址] [--no-open]\n不带参数可交互输入，--verify 查看内嵌 Ubuntu 包的校验值。";
fn openssh(name: &str) -> Any<Command> {
    #[cfg(windows)]
    let exe = PathBuf::from(env::var_os("SystemRoot").ok_or("找不到 Windows 系统目录")?)
        .join("System32/OpenSSH")
        .join(format!("{name}.exe"));
    #[cfg(not(windows))]
    let exe = PathBuf::from("/usr/bin").join(name);
    if !exe.is_file() {
        return Err("请先安装系统 OpenSSH 客户端。".into());
    }
    Ok(Command::new(exe))
}
fn open(url: &str) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        if let Some(dir) = env::var_os("SystemRoot") {
            let _ = Command::new(PathBuf::from(dir).join("explorer.exe"))
                .arg(url)
                .creation_flags(0x08000000)
                .spawn();
        }
    }
    #[cfg(not(windows))]
    {
        let _ = Command::new(if cfg!(target_os = "macos") {
            "open"
        } else {
            "xdg-open"
        })
        .arg(url)
        .spawn();
    }
}
fn ready(port: u16) -> bool {
    let Ok(mut stream) =
        TcpStream::connect_timeout(&([127, 0, 0, 1], port).into(), Duration::from_millis(300))
    else {
        return false;
    };
    let _ = stream.set_read_timeout(Some(Duration::from_millis(1400)));
    if write!(
        stream,
        "GET /identity HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n"
    )
    .is_err()
    {
        return false;
    }
    let mut buf = String::new();
    if stream.take(2048).read_to_string(&mut buf).is_err() {
        return false;
    }
    buf.starts_with("HTTP/1.1 200 ")
        && buf
            .split_once("\r\n\r\n")
            .is_some_and(|(_, v)| v.len() == 48 && v.bytes().all(|c| c.is_ascii_hexdigit()))
}
fn shell(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\"'\"'"))
}
struct Upload(PathBuf);
impl Drop for Upload {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}
fn path(s: &str) -> Any<PathBuf> {
    let path = Path::new(s).canonicalize()?;
    if !path.is_file() {
        return Err("指定的 SSH 文件不存在".into());
    }
    #[cfg(windows)]
    if let Some(rest) = path.to_str().and_then(|s| s.strip_prefix("\\\\?\\")) {
        return Ok(PathBuf::from(rest));
    }
    Ok(path)
}
fn connect() -> Any<()> {
    let mut args = env::args().skip(1);
    let mut port = None;
    let mut dest = String::new();
    let mut local = None;
    let mut no_open = false;
    let mut identity = None;
    let mut config = None;
    let mut remote_url = String::new();
    let mut only = false;
    let digest = format!("{:x}", Sha256::digest(ARCHIVE));
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--help" | "-h" => {
                println!("{HELP}");
                return Ok(());
            }
            "--verify" => {
                if ARCHIVE.is_empty() {
                    return Err("此开发构建未内嵌运行包".into());
                }
                println!(
                    "Campfire {VERSION} · Ubuntu x86-64 · {} bytes\nSHA256 {digest}",
                    ARCHIVE.len()
                );
                return Ok(());
            }
            "--port" | "-p" => port = Some(args.next().ok_or("缺少 SSH 端口")?.parse::<u16>()?),
            "--local-port" => local = Some(args.next().ok_or("缺少本地端口")?.parse::<u16>()?),
            "--url" => remote_url = args.next().ok_or("缺少 HTTPS 下载地址")?,
            "-i" => identity = Some(path(&args.next().ok_or("缺少 SSH 密钥路径")?)?),
            "-F" => config = Some(path(&args.next().ok_or("缺少 SSH 配置路径")?)?),
            "--no-open" => no_open = true,
            "--open-only" => only = true,
            _ if dest.is_empty() && !arg.starts_with('-') => dest = arg,
            _ => return Err(HELP.into()),
        }
    }
    if ARCHIVE.is_empty() {
        return Err("此开发构建不含运行包。请按编译说明设置 CAMPFIRE_RELEASE_TGZ。".into());
    }
    if dest.is_empty() {
        print!("Ubuntu SSH 用户@服务器地址（也可填 SSH 别名）  ");
        std::io::stdout().flush()?;
        std::io::stdin().read_line(&mut dest)?;
        dest = dest.trim().into()
    }
    if dest.is_empty()
        || dest.len() > 255
        || dest.starts_with('-')
        || dest.contains("@-")
        || dest.matches('@').count() > 1
        || dest.starts_with('@')
        || dest.ends_with('@')
        || !dest
            .bytes()
            .all(|x| x.is_ascii_alphanumeric() || b".-_@".contains(&x))
    {
        return Err("请输入 SSH 别名或 用户名@域名 / IPv4 地址。IPv6 请使用 SSH 别名。".into());
    }
    if dest.starts_with("root@") {
        return Err("请用普通用户运行营火。首次准备系统依赖时才调用 sudo。".into());
    }
    if port == Some(0) || local == Some(0) {
        return Err("端口范围 1 至 65535".into());
    }
    if !remote_url.is_empty()
        && (only
            || !remote_url.starts_with("https://")
            || remote_url.len() > 1000
            || remote_url.contains('@')
            || remote_url.contains('#')
            || remote_url.contains('?')
            || remote_url
                .chars()
                .any(|v| v.is_control() || v.is_whitespace()))
    {
        return Err("请指定不含凭据或查询参数的公开 HTTPS 地址，且不同时使用 --open-only。".into());
    }
    let listener = TcpListener::bind(("127.0.0.1", local.unwrap_or(17371))).or_else(|e| {
        if local.is_none() {
            TcpListener::bind(("127.0.0.1", 0))
        } else {
            Err(e)
        }
    })?;
    let local = listener.local_addr()?.port();
    let mut b = [0u8; 12];
    getrandom::getrandom(&mut b).map_err(|_| "本机随机数不可用")?;
    let token = b.iter().map(|x| format!("{x:02x}")).collect::<String>();
    let mode = if only {
        "open"
    } else if remote_url.is_empty() {
        "upload"
    } else {
        "url"
    };
    let prepare = |cmd: &mut Command, scp: bool| {
        if let Some(v) = &config {
            cmd.arg("-F").arg(v);
        }
        if let Some(v) = &identity {
            cmd.arg("-i").arg(v);
        }
        if let Some(p) = port {
            cmd.arg(if scp { "-P" } else { "-p" }).arg(p.to_string());
        }
        cmd.args([
            "-o",
            "ConnectTimeout=15",
            "-o",
            "ForwardAgent=no",
            "-o",
            "ForwardX11=no",
        ]);
    };
    if mode == "upload" {
        println!("将通过 SSH 上传内嵌的 Ubuntu 运行包，首次连接请核对主机指纹。");
        let name = format!(".campfire-{token}.tar.gz");
        let file = env::temp_dir().join(&name);
        let mut fd = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&file)?;
        let pending = Upload(file);
        fd.write_all(ARCHIVE)?;
        drop(fd);
        let mut cmd = openssh("scp")?;
        prepare(&mut cmd, true);
        let ok = cmd
            .current_dir(env::temp_dir())
            .arg(&name)
            .arg(format!("{dest}:{name}"))
            .status()?
            .success();
        drop(pending);
        if !ok {
            return Err("SSH 上传失败。请检查地址、权限、SFTP 及登录凭据。".into());
        }
    }
    let mut cmd = openssh("ssh")?;
    prepare(&mut cmd, false);
    let forward = format!("127.0.0.1:{local}:127.0.0.1:17370");
    cmd.args([
        "-tt",
        "-o",
        "ExitOnForwardFailure=yes",
        "-o",
        "ServerAliveInterval=25",
        "-o",
        "ServerAliveCountMax=3",
        "-L",
        &forward,
    ]);
    let command = format!(
        "exec bash -c {} -- {} {} {} {} {}",
        shell(&REMOTE.replace('\r', "")),
        mode,
        token,
        digest,
        VERSION,
        shell(&remote_url)
    );
    drop(listener);
    let mut tunnel = cmd
        .arg(&dest)
        .arg(command)
        .stdin(Stdio::inherit())
        .spawn()?;
    let mut opened = false;
    loop {
        if let Some(rc) = tunnel.try_wait()? {
            if !rc.success() || !opened {
                return Err("SSH 通道已关闭，请检查上方连接或安装提示。".into());
            }
            return Ok(());
        }
        if !opened && ready(local) && tunnel.try_wait()?.is_none() {
            let url = format!("http://127.0.0.1:{local}/");
            println!("\n管理面板  {url}");
            if !no_open {
                open(&url);
            }
            opened = true;
        }
        std::thread::sleep(Duration::from_millis(if opened { 500 } else { 850 }));
    }
}
fn main() {
    if let Err(e) = connect() {
        eprintln!("营火 · {e}");
        if env::args_os().len() == 1 {
            eprintln!("按回车结束。");
            let _ = std::io::stdin().read_line(&mut String::new());
        }
        std::process::exit(1)
    }
}
