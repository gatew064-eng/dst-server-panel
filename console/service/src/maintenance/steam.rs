//! Anonymous App 343050 install, as the owner of the data directory only.
use super::{download::Profile, fetch, storage, Any, Layout, Scratch};
use crate::catalog;
use std::{
    fs,
    os::unix::ffi::OsStrExt,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::Command,
};
const APP: &str = "343050";
const BOOT: &str = "https://steamcdn-a.akamaihd.net/client/installer/steamcmd_linux.tar.gz";
const DIGEST: &str = "cebf0046bfd08cf45da6bc094ae47aa39ebf4155e5ede41373b579b8f1071e7c";

pub(super) fn disk(p: &Path) -> u64 {
    let Ok(path) = std::ffi::CString::new(p.as_os_str().as_bytes()) else {
        return 0;
    };
    let mut buf = std::mem::MaybeUninit::<libc::statvfs>::uninit();
    unsafe {
        if libc::statvfs(path.as_ptr(), buf.as_mut_ptr()) != 0 {
            return 0;
        }
        let v = buf.assume_init();
        v.f_bavail.saturating_mul(v.f_frsize) / (1024 * 1024)
    }
}
pub(super) fn executable(p: &Layout) -> PathBuf {
    let local = p.root.join("steamcmd/steamcmd.sh");
    if local.is_file() {
        return local;
    }
    for sys in ["/usr/games/steamcmd", "/usr/bin/steamcmd"] {
        if Path::new(sys).is_file() {
            return sys.into();
        }
    }
    local
}
pub(super) fn prereqs(p: &Layout) -> Any<()> {
    if !Path::new("/usr/bin/curl").is_file() || !Path::new("/bin/bash").is_file() {
        return Err("缺少 curl 或 bash，请安装 Ubuntu 依赖".into());
    }
    if !Path::new("/lib/ld-linux.so.2").exists()
        || ![
            "/lib32/libgcc_s.so.1",
            "/usr/lib32/libgcc_s.so.1",
            "/lib/i386-linux-gnu/libgcc_s.so.1",
        ]
        .iter()
        .any(|v| Path::new(v).is_file())
    {
        return Err("SteamCMD 需要 Ubuntu 的 32 位运行库，请先安装下方依赖".into());
    }
    if !p.game.is_absolute()
        || p.game.is_symlink()
        || p.game.parent().is_none()
        || p.root.starts_with(&p.game)
        || p.game
            .as_os_str()
            .as_bytes()
            .iter()
            .any(|b| b.is_ascii_control() || *b == b'"')
    {
        return Err("请用 --game 指定独立的非链接专服目录".into());
    }
    Ok(())
}
pub(super) fn bootstrap(p: &Layout) -> Any<PathBuf> {
    let exe = executable(p);
    if exe.is_file() {
        return Ok(exe);
    }
    let target = p.root.join("steamcmd");
    if target.try_exists()? {
        return Err("SteamCMD 目录不完整，请先移走该目录或使用系统 SteamCMD".into());
    }
    p.jobs.stage("从 Valve 获取 SteamCMD");
    let raw = fetch::request(p, BOOT, "application/octet-stream", None, 8 << 20)?;
    if catalog::hash(&raw) != DIGEST {
        return Err("Valve 安装包已变化，未执行。请安装系统 SteamCMD 或更新营火".into());
    }
    let names = [
        "steamcmd.sh",
        "linux32/steamcmd",
        "linux32/steamerrorreporter",
        "linux32/libstdc++.so.6",
        "linux32/crashhandler.so",
    ];
    let files = fetch::extract(&raw, &names)?;
    let temp = Scratch::new(&p.root)?;
    for (name, bytes) in names.into_iter().zip(files) {
        let dst = temp.0.join(name);
        storage::store(&dst, &bytes)?;
        fs::set_permissions(dst, fs::Permissions::from_mode(0o700))?;
    }
    p.jobs.check()?;
    fs::rename(&temp.0, target)?;
    Ok(exe)
}
fn complete(p: &Layout) -> bool {
    let app =
        fs::read_to_string(p.game.join("steamapps/appmanifest_343050.acf")).unwrap_or_default();
    let has = |k: &str, v: &str| {
        app.lines().any(|line| {
            let mut cols = line.split_whitespace().map(|s| s.trim_matches('"'));
            cols.next() == Some(k) && cols.next() == Some(v)
        })
    };
    let bin = p.game.join(catalog::GAME);
    has("appid", APP)
        && has("StateFlags", "4")
        && bin.is_file()
        && fs::metadata(bin).is_ok_and(|v| v.permissions().mode() & 0o111 != 0)
        && p.game.join("data").is_dir()
        && !catalog::reported(&p.game).is_empty()
}
fn executable_hash(p: &Path) -> Option<String> {
    let file = p.join(catalog::GAME);
    let n = fs::metadata(&file).ok()?.len();
    if !(1..=128 << 20).contains(&n) {
        return None;
    }
    catalog::digest(&file, n).ok()
}
fn progress_log(s: &str) -> bool {
    s.contains("Success! App '343050'") || s.contains("Success! App 343050")
}
pub(super) fn install(p: &Layout, profile: Profile) -> Any<String> {
    prereqs(p)?;
    let marker = p.root.join("steam-installing");
    let resume = fs::read(&marker).ok();
    if resume
        .as_deref()
        .is_some_and(|path| path != p.game.as_os_str().as_bytes())
    {
        return Err("另一个专服目录尚未安装完成，请用原 --game 路径继续".into());
    }
    let installed = p.game.join(catalog::GAME).is_file();
    let fresh = !installed && resume.is_none();
    if fresh && p.game.exists() && fs::read_dir(&p.game)?.next().is_some() {
        return Err("目标目录非空且未识别出专服，请指定空目录".into());
    }
    fs::create_dir_all(&p.game).map_err(|e| format!("专服目录不可写，请检查 --game · {e}"))?;
    let real = p.game.canonicalize()?;
    if p.root.starts_with(&real)
        || real.parent().is_none()
        || p.root.join("rooms").starts_with(&real)
        || real.starts_with(p.root.join("rooms"))
        || real.starts_with(p.root.join("backups"))
    {
        return Err("请指定独立的专服安装目录".into());
    }
    let free = disk(&real);
    if free > 0 && free < if fresh { 6144 } else { 768 } {
        return Err(format!("安装目录仅余 {free} MiB，请清理磁盘空间").into());
    }
    let cmd_path = bootstrap(p)?;
    let scratch = Scratch::new(&p.root.join("downloads"))?;
    let home = p.root.join("steam-home");
    fs::create_dir_all(&home)?;
    let run = |mode: Profile| {
        p.jobs.state.lock().unwrap().steam_mode = mode.label().to_owned();
        let mut cmd = Command::new(&cmd_path);
        cmd.current_dir(&scratch.0)
            .env("HOME", &home)
            .env_remove("DEBUGGER")
            .args([
                "+@ShutdownOnFailedCommand",
                "1",
                "+@NoPromptForPassword",
                "1",
            ]);
        mode.apply(&mut cmd);
        cmd.arg("+force_install_dir")
            .arg(&real)
            .args(["+login", "anonymous", "+app_update", APP]);
        if fresh {
            cmd.arg("validate");
        }
        cmd.arg("+quit");
        fetch::run(
            &p.jobs,
            &mut cmd,
            &scratch.0.join("steam.log"),
            43200,
            "SteamCMD",
        )
    };
    p.jobs.stage(if fresh {
        "匿名安装官方专服 · App 343050"
    } else {
        "继续安装或更新官方专服 · App 343050"
    });
    p.jobs.check()?;
    let acf = real.join("steamapps/appmanifest_343050.acf");
    let previous = if installed && resume.is_none() && complete(p) {
        fs::read(&acf).ok().zip(executable_hash(&real))
    } else {
        None
    };
    storage::store(&marker, p.game.as_os_str().as_bytes())?;
    let mut result = run(profile);
    if let Some(err) = result
        .as_ref()
        .err()
        .and_then(|err| err.downcast_ref::<fetch::SteamRetry>())
    {
        let next = profile.retry();
        p.jobs.stage(format!(
            "{}，保留进度，3 秒后用{}重试一次",
            err.0,
            next.label()
        ));
        for _ in 0..12 {
            p.jobs.check()?;
            std::thread::sleep(std::time::Duration::from_millis(250));
        }
        p.jobs.check()?;
        result = run(next);
    }
    if !result.as_ref().is_ok_and(|out| progress_log(out)) || !complete(p) {
        let reason = result
            .err()
            .map(|e| e.to_string())
            .unwrap_or_else(|| "SteamCMD 未返回安装完成回执".into());
        if let Some((manifest, sha)) = previous {
            if complete(p)
                && fs::read(&acf).ok().as_ref() == Some(&manifest)
                && executable_hash(&real).as_deref() == Some(sha.as_str())
            {
                fs::remove_file(&marker)?;
                return Err(format!("{reason}。原专服的清单和程序未变，仍可启动").into());
            }
        }
        return Err(format!("{reason}。已保留下载进度，请继续安装").into());
    }
    p.jobs.commit()?;
    fs::remove_file(marker)?;
    p.jobs.stage("已确认 App 343050 完整，正在核对引擎版本");
    let pkg = p.package();
    if !pkg.issue.is_empty() {
        Ok(format!(
            "专服 {} 已安装 · {}",
            catalog::reported(&p.game),
            pkg.issue
        ))
    } else {
        Ok(format!(
            "专服 {} 已安装，与 StarveJIT {} 匹配",
            pkg.build, pkg.version
        ))
    }
}
