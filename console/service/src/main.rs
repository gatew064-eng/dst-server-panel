//! Campfire. The full management process, including the browser client, ships in one executable.
mod api;
mod catalog;
#[cfg(target_os = "linux")]
mod engine;
#[cfg(windows)]
mod guest;
#[cfg(any(target_os = "linux", test))]
mod history;
#[cfg(target_os = "linux")]
mod https;
mod install;
mod maintenance;
mod modinfo;
mod options_vm;
#[cfg(target_os = "linux")]
mod panel_boot;
#[cfg(any(target_os = "linux", test))]
mod placement;
mod resources;
mod runtime;
mod storage;
#[cfg(any(target_os = "linux", test))]
mod telemetry;
use axum::{
    extract::Request,
    http::{header, StatusCode},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::get,
    Router,
};
use camp_core::MemberKey;
use std::{
    fs,
    io::{Read, Write},
    net::TcpStream,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    time::Duration,
};
type Any<T> = Result<T, Box<dyn std::error::Error + Send + Sync>>;
#[derive(Clone)]
struct Layout {
    root: PathBuf,
    vm: PathBuf,
    bin: PathBuf,
    game: PathBuf,
    jobs: Arc<maintenance::Jobs>,
}
struct Server {
    dir: Layout,
    key: String,
    accounts: Mutex<Vec<(String, MemberKey)>>,
    runtime: runtime::Runtime,
    write_lock: Mutex<()>,
    exit: tokio::sync::Notify,
    #[cfg(target_os = "linux")]
    requested_stop: AtomicBool,
    shutting_down: AtomicBool,
}
#[cfg(test)]
#[tokio::test]
async fn static_assets_revalidate_without_an_http_listener() {
    use std::io::Read;
    let req = Request::builder()
        .uri("/panel_bg.wasm")
        .header("accept-encoding", "br, gzip")
        .body(axum::body::Body::empty())
        .unwrap();
    let response = asset(req).await;
    assert_eq!(response.headers()[header::CONTENT_ENCODING], "gzip");
    let tag = response.headers()[header::ETAG].clone();
    let bytes = axum::body::to_bytes(response.into_body(), 2 << 20)
        .await
        .unwrap();
    let mut unpacked = Vec::new();
    flate2::read::GzDecoder::new(&bytes[..])
        .read_to_end(&mut unpacked)
        .unwrap();
    assert_eq!(
        unpacked.as_slice(),
        include_bytes!("../../dist/panel_bg.wasm")
    );
    let req = Request::builder()
        .uri("/panel_bg.wasm")
        .header(header::IF_NONE_MATCH, tag)
        .body(axum::body::Body::empty())
        .unwrap();
    assert_eq!(asset(req).await.status(), StatusCode::NOT_MODIFIED);
    assert!(!accepts_gzip("br, gzip;q=0"));
    for name in ["/camp.webp", "/master.webp", "/caves.webp"] {
        let req = Request::builder()
            .uri(name)
            .body(axum::body::Body::empty())
            .unwrap();
        let res = asset(req).await;
        assert_eq!(res.status(), StatusCode::OK);
        assert_eq!(res.headers()[header::CONTENT_TYPE], "image/webp");
        assert_eq!(
            res.headers()[header::CACHE_CONTROL],
            "private, max-age=86400"
        );
        let body = axum::body::to_bytes(res.into_body(), 512 * 1024)
            .await
            .unwrap();
        assert_eq!(&body[0..4], b"RIFF");
        assert_eq!(&body[8..12], b"WEBP");
    }
}
fn accepts_gzip(value: &str) -> bool {
    value.split(',').any(|encoding| {
        let mut parts = encoding.trim().split(';');
        parts
            .next()
            .is_some_and(|v| v.trim().eq_ignore_ascii_case("gzip"))
            && parts.all(|s| {
                s.trim().split_once('=').is_some_and(|(k, v)| {
                    k.trim().eq_ignore_ascii_case("q")
                        && v.trim().parse::<f32>().is_ok_and(|q| q > 0. && q <= 1.)
                })
            })
    })
}
async fn asset(req: Request) -> Response {
    macro_rules! asset_file {
        ($mime:literal,$path:literal,$name:literal) => {
            (
                $mime,
                &include_bytes!(concat!("../../", $path, "/", $name))[..],
                &include_bytes!(concat!(env!("OUT_DIR"), "/", $name, ".gz"))[..],
                include_str!(concat!(env!("OUT_DIR"), "/", $name, ".etag")),
            )
        };
    }
    let (mime, raw, packed, etag) = match req.uri().path() {
        "/" => asset_file!("text/html; charset=utf-8", "web", "index.html"),
        "/icon.svg" => asset_file!("image/svg+xml", "web", "icon.svg"),
        "/atlas.svg" => asset_file!("image/svg+xml", "web", "atlas.svg"),
        "/camp.webp" => asset_file!("image/webp", "web", "camp.webp"),
        "/master.webp" => asset_file!("image/webp", "web", "master.webp"),
        "/caves.webp" => asset_file!("image/webp", "web", "caves.webp"),
        "/panel.css" => asset_file!("text/css; charset=utf-8", "web", "panel.css"),
        "/boot.js" => asset_file!("text/javascript; charset=utf-8", "web", "boot.js"),
        "/panel.js" => asset_file!("text/javascript; charset=utf-8", "dist", "panel.js"),
        "/panel_bg.wasm" => asset_file!("application/wasm", "dist", "panel_bg.wasm"),
        _ => return StatusCode::NOT_FOUND.into_response(),
    };
    if !matches!(
        *req.method(),
        axum::http::Method::GET | axum::http::Method::HEAD
    ) {
        return StatusCode::METHOD_NOT_ALLOWED.into_response();
    }
    let gzip = packed.len() < raw.len()
        && req
            .headers()
            .get(header::ACCEPT_ENCODING)
            .and_then(|v| v.to_str().ok())
            .is_some_and(accepts_gzip);
    let current = req
        .headers()
        .get(header::IF_NONE_MATCH)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.split(',').any(|tag| tag.trim() == etag));
    let mut response = if current {
        StatusCode::NOT_MODIFIED.into_response()
    } else {
        (
            [(header::CONTENT_TYPE, mime)],
            if gzip { packed } else { raw },
        )
            .into_response()
    };
    let headers = response.headers_mut();
    headers.insert(header::ETAG, etag.parse().unwrap());
    headers.insert(header::VARY, "Accept-Encoding".parse().unwrap());
    // The three scenery assets contain no room data. Reuse them across
    // redraws. The app shell, WASM and scripts still revalidate on reload.
    let policy = if mime == "image/webp" {
        "private, max-age=86400"
    } else {
        "private, no-cache"
    };
    headers.insert(header::CACHE_CONTROL, policy.parse().unwrap());
    if gzip {
        headers.insert(header::CONTENT_ENCODING, "gzip".parse().unwrap());
    }
    response
}
async fn protect(req: Request, next: Next) -> Response {
    guarded(req, next, None).await
}
async fn guarded(req: Request, next: Next, public: Option<(&str, &Server)>) -> Response {
    let allowed = |v: &str| {
        matches!(v, "localhost" | "127.0.0.1")
            || v.split_once(':').is_some_and(|(n, p)| {
                matches!(n, "localhost" | "127.0.0.1") && p.parse::<u16>().is_ok()
            })
    };
    let host = req
        .headers()
        .get(header::HOST)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    let valid = match public {
        Some((authority, _)) => host.eq_ignore_ascii_case(authority),
        None => allowed(host),
    };
    let scheme = if public.is_some() { "https" } else { "http" };
    if !valid
        || req.headers().get_all(header::HOST).iter().count() != 1
        || req.headers().get_all(header::ORIGIN).iter().count() > 1
        || req
            .headers()
            .get(header::ORIGIN)
            .is_some_and(|o| o.as_bytes() != format!("{scheme}://{host}").as_bytes())
    {
        return StatusCode::FORBIDDEN.into_response();
    }
    // Reject unauthenticated API calls before extracting potentially large JSON
    // bodies. Individual handlers still enforce owner and per-room permissions.
    if let Some((_, server)) = public {
        if req.uri().path().starts_with("/api/") {
            if let Err(error) = api::access(server, req.headers()) {
                return error.into_response();
            }
        }
    }
    let api_path = req.uri().path().starts_with("/api/");
    let mut response = next.run(req).await;
    let h = response.headers_mut();
    h.insert(header::REFERRER_POLICY, "no-referrer".parse().unwrap());
    if api_path || !h.contains_key(header::CACHE_CONTROL) {
        h.insert(header::CACHE_CONTROL, "no-store".parse().unwrap());
    }
    h.insert(header::X_CONTENT_TYPE_OPTIONS, "nosniff".parse().unwrap());
    h.insert(header::X_FRAME_OPTIONS, "DENY".parse().unwrap());
    h.insert(header::CONTENT_SECURITY_POLICY,"default-src 'self'; img-src 'self' https://images.steamusercontent.com https://steamuserimages-a.akamaihd.net; object-src 'none'; frame-ancestors 'none'; script-src 'self' 'wasm-unsafe-eval'; style-src 'self' 'unsafe-inline'; base-uri 'none'; form-action 'self'; connect-src 'self'".parse().unwrap());
    response
}
#[cfg(windows)]
fn launch(port: u16, key: &str) {
    #[link(name = "shell32")]
    extern "system" {
        fn ShellExecuteW(
            win: usize,
            op: *const u16,
            file: *const u16,
            args: *const u16,
            dir: *const u16,
            show: i32,
        ) -> isize;
    }
    let url: Vec<u16> = format!("http://127.0.0.1:{port}/#{key}")
        .encode_utf16()
        .chain([0])
        .collect();
    let null = std::ptr::null();
    unsafe {
        ShellExecuteW(0, null, url.as_ptr(), null, null, 1);
    }
}
#[cfg(not(windows))]
fn launch(_: u16, _: &str) {}
fn same_instance(root: &Path, port: u16) -> Any<bool> {
    let expected = fs::read_to_string(root.join("instance.id"))?;
    let mut connection = TcpStream::connect(("127.0.0.1", port))?;
    connection.set_read_timeout(Some(Duration::from_secs(2)))?;
    write!(
        connection,
        "GET /identity HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n"
    )?;
    let mut body = String::new();
    connection.take(1024).read_to_string(&mut body)?;
    Ok(expected.len() == 48 && body.ends_with(&expected))
}
async fn shutdown(s: Arc<Server>) {
    #[cfg(target_os = "linux")]
    let mut term =
        tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()).expect("SIGTERM");
    #[cfg(target_os = "linux")]
    tokio::select! {
        _ = s.exit.notified() => {s.requested_stop.store(true,Ordering::SeqCst);},
        _ = s.dir.jobs.restart.notified() => {},
        _ = tokio::signal::ctrl_c() => {},
        _ = term.recv() => {},
    }
    #[cfg(windows)]
    tokio::select! {_=s.exit.notified()=>{},_=tokio::signal::ctrl_c()=>{}}
    s.shutting_down.store(true, Ordering::SeqCst);
}
async fn serve() -> Any<()> {
    let bin = std::env::current_exe()?
        .parent()
        .ok_or("缺少程序目录")?
        .to_path_buf();
    let project = bin.parent().unwrap_or(&bin);
    let work = project.join("../../work");
    let mut dir = Layout {
        bin: bin.clone(),
        game: PathBuf::new(),
        jobs: Arc::default(),
        root: if cfg!(windows) {
            work.join("campfire-v1")
        } else {
            project.join("data/campfire-v1")
        },
        vm: work.join("vm"),
    };
    let mut port = 17370u16;
    #[cfg(target_os = "linux")]
    let mut tls = None;
    let mut open = cfg!(windows);
    let mut args = std::env::args_os().skip(1);
    while let Some(a) = args.next() {
        let name = a.to_string_lossy();
        match name.as_ref() {
            "--no-open" => open = false,
            "--version" | "-V" => {
                println!(
                    "Campfire {} · 内置 StarveJIT {} · DST {}",
                    env!("CARGO_PKG_VERSION"),
                    camp_core::SJ_VERSION,
                    camp_core::SJ_BUILDS.join(", ")
                );
                return Ok(());
            }
            "--help" | "-h" => {
                println!("dst-console [--port 17370] [--data PATH] [--game PATH] [--vm PATH] [--no-open] [--version] (Linux: --https HOST CERT.pem KEY.pem)");
                return Ok(());
            }
            #[cfg(target_os = "linux")]
            "--https" => {
                let host = args
                    .next()
                    .ok_or("缺少 HTTPS 主机名")?
                    .into_string()
                    .map_err(|_| "HTTPS 主机名无效")?;
                let cert = PathBuf::from(args.next().ok_or("缺少证书路径")?);
                let key = PathBuf::from(args.next().ok_or("缺少私钥路径")?);
                tls = Some(https::Config::new(host, cert, key)?);
            }
            "--port" => port = args.next().ok_or("缺少端口")?.to_string_lossy().parse()?,
            "--data" | "--vm" | "--game" => {
                let path = std::path::absolute(args.next().ok_or("缺少路径")?)?;
                match name.as_ref() {
                    "--data" => dir.root = path,
                    "--game" => dir.game = path,
                    _ => dir.vm = path,
                }
            }
            _ => return Err(format!("无法识别的选项 {name}").into()),
        }
    }
    if port < 1024 {
        return Err("端口必须在 1024 至 65535 之间".into());
    }
    #[cfg(target_os = "linux")]
    if unsafe { libc::geteuid() } == 0 {
        return Err("请使用拥有游戏目录权限的普通用户运行，避免模组继承 root 权限".into());
    }
    // Protect new data (including lock and instance files) without changing
    // permissions on an existing directory supplied by the operator.
    #[cfg(unix)]
    unsafe {
        libc::umask(0o077);
    }
    fs::create_dir_all(&dir.root)?;
    dir.root = dir.root.canonicalize()?;
    if dir.game.as_os_str().is_empty() {
        let managed = dir.root.join("server");
        dir.game = if managed.exists() || !Path::new("/srv/dst").join(catalog::GAME).is_file() {
            managed
        } else {
            PathBuf::from("/srv/dst")
        };
    }
    let lock = fs::OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(false)
        .open(dir.root.join("console.lock"))?;
    if lock.try_lock().is_err() {
        if open && same_instance(&dir.root, port).unwrap_or(false) {
            launch(port, fs::read_to_string(dir.root.join("owner.key"))?.trim());
            return Ok(());
        }
        return Err("此数据目录已有管理台在运行".into());
    }
    // An explicit TLS listener replaces HTTP. There is no plaintext side port.
    #[cfg(target_os = "linux")]
    let cloud = tls.is_some();
    #[cfg(not(target_os = "linux"))]
    let cloud = false;
    let bind = if cloud { "0.0.0.0" } else { "127.0.0.1" };
    let listener = tokio::net::TcpListener::bind((bind, port)).await?;
    #[cfg(target_os = "linux")]
    let restoring =
        panel_boot::managed() && (dir.root.join("owner.key").exists() || panel_boot::in_trial()?);
    #[cfg(not(target_os = "linux"))]
    let restoring = false;
    let key = if restoring {
        dir.existing_key()?
    } else {
        dir.initialize()?
    };
    let instance = storage::random()?;
    storage::store(&dir.root.join("instance.id"), instance.as_bytes())?;
    let account_file = dir.root.join("access/accounts.json");
    let accounts = if account_file.exists() {
        serde_json::from_slice(&fs::read(account_file)?)?
    } else {
        vec![]
    };
    let s = Arc::new(Server {
        dir,
        key,
        accounts: Mutex::new(accounts),
        runtime: Default::default(),
        write_lock: Mutex::new(()),
        exit: Default::default(),
        #[cfg(target_os = "linux")]
        requested_stop: AtomicBool::new(false),
        shutting_down: AtomicBool::new(false),
    });
    let app = Router::new()
        .merge(api::router())
        .fallback(asset)
        .with_state(s.clone());
    if cloud {
        #[cfg(target_os = "linux")]
        https::serve(listener, app, tls.unwrap(), s.clone()).await?;
    } else {
        let app = app
            .route("/identity", get(move || async move { instance }))
            .layer(middleware::from_fn(protect));
        println!(
            "营火 · StarveJIT 专服管理台   http://127.0.0.1:{port}/\n密钥保存在 {}\n请按 Ctrl+C 安全退出。",
            s.dir.root.join("owner.key").display()
        );
        if open {
            launch(port, &s.key);
        }
        axum::serve(listener, app)
            .with_graceful_shutdown(shutdown(s.clone()))
            .await?;
    }
    s.dir.jobs.stop_all();
    s.runtime.shutdown();
    while !s.runtime.active().is_empty() || s.dir.jobs.busy() {
        tokio::time::sleep(Duration::from_millis(400)).await;
    }
    drop(lock);
    #[cfg(target_os = "linux")]
    if s.dir.jobs.restarting() {
        std::process::exit(75);
    }
    // A managed owner stop must remain deliberate, even under Restart=always.
    // Older units do not advertise this success status and still expect 0.
    #[cfg(target_os = "linux")]
    if s.requested_stop.load(Ordering::SeqCst)
        && panel_boot::managed()
        && std::env::var("CAMPFIRE_OWNER_STOP").as_deref() == Ok("76")
    {
        std::process::exit(76);
    }
    Ok(())
}
fn main() {
    #[cfg(target_os = "linux")]
    if let Some(result) = panel_boot::dispatch() {
        if let Err(err) = result {
            eprintln!("营火 · 面板启动器 · {err}");
            std::process::exit(1);
        }
        return;
    }
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--read-mod-options")) {
        std::process::exit(if options_vm::worker() { 0 } else { 1 });
    }
    run_panel()
}
#[tokio::main(worker_threads = 2)]
async fn run_panel() {
    if let Err(e) = serve().await {
        eprintln!("营火 · {e}");
        std::process::exit(1)
    }
}
