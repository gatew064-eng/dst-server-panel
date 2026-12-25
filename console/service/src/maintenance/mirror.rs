//! Mirrors only transport public, already pinned GitHub artifacts. No panel
//! request can supply a URL. The preference is a root-owned local setting.
use super::{fetch, Any, Layout};
use crate::catalog;
use std::fs;
const PUBLIC: [&str; 2] = ["https://gh-proxy.com", "https://ghproxy.net"];

#[derive(Clone, Default)]
pub(super) enum Mode {
    #[default]
    Auto,
    Direct,
    Prefer(String),
}
fn prefix(s: &str) -> bool {
    let Some(rest) = s.strip_prefix("https://") else {
        return false;
    };
    let host = rest.split('/').next().unwrap_or("");
    if host.is_empty()
        || host.starts_with('-')
        || s.len() > 250
        || rest.contains("..")
        || rest.contains("//")
    {
        return false;
    }
    rest.bytes()
        .all(|c| c.is_ascii_alphanumeric() || b".-_:/~".contains(&c))
}
pub(super) fn mode() -> Mode {
    match fs::read_to_string("/etc/campfire/mirror") {
        Ok(raw) => match raw.trim().trim_end_matches('/') {
            "auto" => Mode::Auto,
            value if prefix(value) => Mode::Prefer(value.into()),
            _ => Mode::Direct,
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Mode::Auto,
        Err(_) => Mode::Direct,
    }
}
pub(super) fn label() -> String {
    match mode() {
        Mode::Auto => "自动换源".into(),
        Mode::Direct => "仅 GitHub".into(),
        Mode::Prefer(v) if PUBLIC.contains(&v.as_str()) => format!("{} 优先", &v[8..]),
        Mode::Prefer(_) => "自定义镜像优先".into(),
    }
}
pub(super) fn package(
    p: &Layout,
    github: &str,
    api: Option<String>,
    size: u64,
    hash: &str,
) -> Any<Vec<u8>> {
    let policy = mode();
    let mut routes = Vec::new();
    if let Mode::Prefer(prefix) = &policy {
        routes.push(("首选镜像", format!("{prefix}/{github}")));
    }
    routes.push(("GitHub", github.to_owned()));
    if let Some(url) = api {
        routes.push(("GitHub API", url));
    }
    if !matches!(policy, Mode::Direct) {
        for prefix in PUBLIC {
            if !matches!(&policy,Mode::Prefer(s) if s==prefix) {
                routes.push((&prefix[8..], format!("{prefix}/{github}")));
            }
        }
    }
    for (label, url) in routes {
        p.jobs.check()?;
        p.jobs.stage(format!("下载并校验发行包 · {label}"));
        match fetch::request(p, &url, "application/octet-stream", None, size) {
            Ok(bytes) if bytes.len() as u64 == size && catalog::hash(&bytes) == hash => {
                return Ok(bytes)
            }
            Ok(_) => p.jobs.stage(format!("{label} 大小或 SHA-256 不符，已丢弃")),
            Err(e) => {
                p.jobs.check()?;
                p.jobs.stage(format!("{label} 下载失败 · {e}"));
            }
        }
    }
    Err("所选线路未取得校验通过的发行包，当前版本未更改。请检查网络或在终端运行 sudo campfire mirror。".into())
}
