//! Owner-initiated updates use only the public repository below. A client may
//! pin an observed digest, never a download URL, command or storage location.
use super::{fetch, Any, Layout};
use crate::{catalog, panel_boot};
use camp_core::{Action, PanelRelease};
use serde_json::Value;
use sha2::{Digest, Sha256};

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
        let r = parse(&fetch::json(p, &format!("{API}/releases/latest"))?)?;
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
        let data = fetch::request(
            p,
            &format!("{API}/releases/assets/{}", r.asset),
            "application/octet-stream",
            None,
            r.size,
        )?;
        p.jobs.check()?;
        if data.len() as u64 != r.size || format!("{:x}", Sha256::digest(&data)) != r.sha256 {
            return Err("运行包大小或 SHA-256 不一致，未更改当前版本".into());
        }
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
