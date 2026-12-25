//! Owner-initiated updates use only the public repository below. A client may
//! pin an observed digest, never a download URL, command or storage location.
use super::{fetch, mirror, Any, Layout};
use crate::{catalog, panel_boot};
use camp_core::{Action, PanelRelease};
use serde_json::Value;

const API: &str = "https://api.github.com/repos/gatew064-eng/dst-server-panel";
const VERSION: &str = env!("CARGO_PKG_VERSION");
fn parse(v: &Value) -> Any<PanelRelease> {
    if v["draft"] != false || v["prerelease"] != false {
        return Err("仅支持已发布的 GitHub 正式版".into());
    }
    let version = v["tag_name"]
        .as_str()
        .and_then(|s| s.strip_prefix('v'))
        .filter(|s| catalog::ver(s).is_some())
        .ok_or("正式版标签应为 v主版本.次版本.修订号")?;
    let mut release = PanelRelease {
        version: version.into(),
        newer: catalog::ver(version) > catalog::ver(VERSION),
        ..Default::default()
    };
    if !release.newer {
        return Ok(release);
    }
    let name = format!("Campfire-{version}-Ubuntu-x86_64.tar.gz");
    let mut assets = v["assets"]
        .as_array()
        .ok_or("此版本没有 Linux 运行包")?
        .iter()
        .filter(|a| a["name"] == name);
    let asset = assets
        .next()
        .ok_or_else(|| format!("缺少 {name}，请等待发布者上传"))?;
    if assets.next().is_some() || asset["state"] != "uploaded" {
        return Err("Linux 运行包重复或未上传完成".into());
    }
    release.asset = asset["id"]
        .as_u64()
        .filter(|v| *v > 0)
        .ok_or("缺少附件编号")?;
    release.size = asset["size"]
        .as_u64()
        .filter(|n| *n > 0 && *n <= 32 << 20)
        .ok_or("运行包大小不支持")?;
    release.sha256 = asset["digest"]
        .as_str()
        .and_then(|s| s.strip_prefix("sha256:"))
        .filter(|s| catalog::sha(s))
        .ok_or("GitHub 未提供可信的 SHA-256 摘要，保持原版本")?
        .to_ascii_lowercase();
    Ok(release)
}
// Read a strict data record only, never evaluate downloaded shell code.
// This channel is independent of public/custom binary acceleration proxies.
fn index(bytes: &[u8]) -> Any<PanelRelease> {
    let mut rows = std::str::from_utf8(bytes)?
        .lines()
        .filter_map(|l| l.strip_prefix("# campfire-release-v1 "));
    let fields = rows
        .next()
        .ok_or("缺少营火版本信息")?
        .split_whitespace()
        .collect::<Vec<_>>();
    let [version, len, hash] = fields.as_slice() else {
        return Err("面板版本信息异常".into());
    };
    let size = len.parse::<u64>()?;
    if rows.next().is_some()
        || catalog::ver(version).is_none()
        || !catalog::sha(hash)
        || !(1..=32 << 20).contains(&size)
    {
        return Err("无法验证面板版本信息".into());
    }
    Ok(PanelRelease {
        version: version.to_string(),
        size,
        sha256: hash.to_ascii_lowercase(),
        newer: catalog::ver(version) > catalog::ver(VERSION),
        asset: 0,
    })
}
fn latest(p: &Layout) -> Any<PanelRelease> {
    match fetch::json(p, &format!("{API}/releases/latest")) {
        Ok(v) => return parse(&v),
        Err(e) if matches!(mirror::mode(), mirror::Mode::Direct) => return Err(e),
        Err(_) => p.jobs.check()?,
    }
    for (label, url) in [
        (
            "GitHub Raw",
            "https://raw.githubusercontent.com/gatew064-eng/dst-server-panel/main/install.sh",
        ),
        (
            "jsDelivr",
            "https://cdn.jsdelivr.net/gh/gatew064-eng/dst-server-panel@main/install.sh",
        ),
    ] {
        p.jobs.check()?;
        p.jobs.stage(format!("读取备用版本信息 · {label}"));
        if let Ok(offer) = fetch::request(p, url, "text/plain", None, 65536).and_then(|b| index(&b))
        {
            return Ok(offer);
        }
    }
    Err("GitHub 和备用版本信息均不可用，当前版本未更改".into())
}
pub(super) fn run(p: &Layout, action: &Action) -> Any<String> {
    if !panel_boot::managed() {
        return Err("请先用云端安装命令部署托管版".into());
    }
    if panel_boot::in_trial()? {
        return Err("正在验证面板版本，请稍后重试".into());
    }
    let version = if action.op == "panel-rollback" {
        p.jobs.commit()?;
        panel_boot::rollback(&action.text)?
    } else {
        p.jobs.stage("正在检查营火面板最新正式版");
        let r = latest(p)?;
        p.jobs.state.lock().unwrap().panel.release = Some(r.clone());
        if !r.newer {
            return Ok(format!("当前 v{VERSION} 已是最新或更高版本"));
        }
        if action.op == "panel-check" {
            return Ok(format!("发现面板新版 v{}", r.version));
        }
        if !action.text.is_empty() && action.text != r.sha256 {
            return Err("发布附件已更换，请重新确认版本后再更新".into());
        }
        p.jobs.stage(format!(
            "正在下载面板 v{}（{:.1} MiB）",
            r.version,
            r.size as f64 / 1048576.
        ));
        let url=format!("https://github.com/gatew064-eng/dst-server-panel/releases/download/v{0}/Campfire-{0}-Ubuntu-x86_64.tar.gz",r.version);
        let api = (r.asset > 0).then(|| format!("{API}/releases/assets/{}", r.asset));
        let data = mirror::package(p, &url, api, r.size, &r.sha256)?;
        p.jobs.check()?;
        p.jobs.stage("校验通过，正在提取面板程序");
        let name = format!("Campfire-{}/bin/dst-console", r.version);
        let files = fetch::extract(&data, &[&name])?;
        drop(data);
        p.jobs.commit()?;
        panel_boot::stage(&r.version, &files[0])?;
        r.version
    };
    p.jobs.request_restart();
    Ok(format!("正在切换至面板 v{version}，验证后将自动重连"))
}
