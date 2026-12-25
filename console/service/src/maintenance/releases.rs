//! Stable upstream releases. The UI never provides a URL, binary or command.
use super::{fetch, Any, Layout};
use crate::catalog;
use camp_core::*;
use serde_json::Value;
const API: &str = "https://api.github.com/repos/f1sherb0y/StarveJIT";
const RAW: &str = "https://raw.githubusercontent.com/f1sherb0y/StarveJIT";
#[derive(Clone)]
#[cfg_attr(all(windows, not(test)), allow(dead_code))]
struct Release {
    version: String,
    hash: String,
    asset: u64,
    size: u64,
    games: Vec<(String, u64, String)>,
}
fn parse_release(v: &Value) -> Any<Release> {
    if v["prerelease"] != false || v["draft"] != false {
        return Err("仅允许正式版本".into());
    }
    let ver = v["tag_name"]
        .as_str()
        .and_then(|x| x.strip_prefix('v'))
        .filter(|s| catalog::ver(s).is_some())
        .ok_or("正式版版本号无效")?;
    let name = format!("StarveJIT-v{ver}-linux-x64-dst-server.tar.gz");
    let files = v["assets"].as_array().ok_or("未提供运行库文件")?;
    let mut found = files.iter().filter(|f| f["name"] == name);
    let f = found.next().ok_or("此版本未提供 Linux x64 专服版")?;
    if found.next().is_some() || f["state"] != "uploaded" {
        return Err("发布文件有重复或尚未上传完成".into());
    }
    let hash = f["digest"]
        .as_str()
        .and_then(|s| s.strip_prefix("sha256:"))
        .filter(|s| catalog::sha(s))
        .ok_or("GitHub 未提供 SHA-256，拒绝安装")?
        .to_ascii_lowercase();
    let asset = f["id"]
        .as_u64()
        .filter(|v| *v > 0)
        .ok_or("缺少安装包编号")?;
    let size = f["size"]
        .as_u64()
        .filter(|s| *s > 0 && *s <= 16 << 20)
        .ok_or("发布包大小异常")?;
    if ver == SJ_VERSION
        && hash != "a1792d5f04b75e71b0743bff17fcf0249a06435ed721c1a07b729c1770384eb1"
    {
        return Err("内置版本的上游摘要发生变化，已拒绝替换".into());
    }
    Ok(Release {
        version: ver.into(),
        hash,
        asset,
        size,
        games: vec![],
    })
}
fn latest(p: &Layout) -> Any<Release> {
    p.jobs.stage("读取 StarveJIT 正式版本");
    let mut r = parse_release(&fetch::json(p, &format!("{API}/releases/latest"))?)?;
    // Skip five extra HTTP calls for the already pinned release.
    if r.version == SJ_VERSION {
        r.games = catalog::built_in().games;
        return Ok(r);
    }
    p.jobs.stage(format!("核对 v{} 的专服支持清单", r.version));
    let c = fetch::request(
        p,
        &format!("{API}/commits/v{}", r.version),
        "application/vnd.github.sha",
        None,
        1024,
    )?;
    let commit = std::str::from_utf8(&c)?.trim();
    if commit.len() != 40 || !commit.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("无法固定正式版提交".into());
    }
    let base = format!("{RAW}/{commit}/dst/builds");
    let active = fetch::json(p, &format!("{base}/active_build.json"))?;
    let mut builds = vec![active["active_build"].as_str().ok_or("缺少活动构建")?];
    if let Some(other) = active["compatibility_builds"].as_array() {
        for item in other {
            builds.push(item.as_str().ok_or("构建号格式错误")?)
        }
    }
    if builds.len() > 24 || !builds.iter().all(|id| catalog::number(id)) {
        return Err("构建清单异常".into());
    }
    for id in builds {
        let v = fetch::json(p, &format!("{base}/{id}/build.json"))?;
        let linux = &v["roles"]["linux_server"];
        if linux.is_null() {
            continue;
        }
        if v["build"] != id
            || linux["binary_name"] != "dontstarve_dedicated_server_nullrenderer_x64"
            || r.games.iter().any(|e| e.0 == id)
        {
            return Err("官方构建记录不匹配".into());
        }
        let size = linux["size_bytes"]
            .as_u64()
            .filter(|s| *s > 0 && *s <= 128 << 20)
            .ok_or("程序尺寸无效")?;
        let sha = linux["sha256"]
            .as_str()
            .filter(|s| catalog::sha(s))
            .ok_or("程序摘要无效")?;
        r.games.push((id.into(), size, sha.to_ascii_lowercase()));
    }
    if r.games.is_empty() {
        return Err("此版本没有 Linux 专服的可验证摘要".into());
    }
    Ok(r)
}
fn candidate(p: &Layout, r: &Release) -> Candidate {
    let installed = p.package().version;
    let mut c = Candidate {
        version: r.version.clone(),
        sha256: r.hash.clone(),
        newer: catalog::ver(&r.version) > catalog::ver(&installed),
        builds: r.games.iter().map(|s| s.0.clone()).collect(),
        ..Default::default()
    };
    #[cfg(unix)]
    {
        let mut m = catalog::built_in();
        m.version = r.version.clone();
        m.games = r.games.clone();
        match catalog::compatible(&p.game, &m) {
            Ok(id) => {
                c.compatible = true;
                c.message = format!("已核对专服 {id} 的程序摘要，兼容此版本");
            }
            Err(reason) => c.message = reason,
        }
    }
    #[cfg(windows)]
    {
        c.message = "离线镜像在启动时核对专服。请在 Ubuntu 原生版安装更新。".into();
    }
    c
}
pub(super) fn check(p: &Layout) -> Any<String> {
    let r = latest(p)?;
    let c = candidate(p, &r);
    let result = if c.newer {
        format!("发现正式版 v{}", c.version)
    } else if c.version == p.package().version {
        format!("当前已是正式版 v{}", c.version)
    } else {
        "本地版本较新，已阻止自动降级".into()
    };
    p.jobs.state.lock().unwrap().release = Some(c);
    Ok(result)
}
#[cfg(any(unix, test))]
fn unpack(r: &Release, data: &[u8]) -> Any<(catalog::Manifest, Vec<Vec<u8>>)> {
    if data.len() as u64 != r.size || catalog::hash(data) != r.hash {
        return Err("安装包摘要不匹配，已保留当前引擎".into());
    }
    let dir = format!("StarveJIT-v{}-linux-x64-dst-server", r.version);
    let names = [SJ_LIBS[0], SJ_LIBS[1], "LICENSE"].map(|s| format!("{dir}/{s}"));
    let files = fetch::extract(data, &names.each_ref().map(String::as_str))?;
    if files[..2]
        .iter()
        .any(|b| b.len() < 64 || !b.starts_with(b"\x7fELF\x02\x01") || b[16..20] != [3, 0, 62, 0])
    {
        return Err("解包得到的运行库并非 x86-64 ELF 共享库".into());
    }
    let m = catalog::Manifest {
        version: r.version.clone(),
        games: r.games.clone(),
        libs: [0, 1].map(|i| (files[i].len() as u64, catalog::hash(&files[i]))),
    };
    Ok((m, files))
}
#[cfg(unix)]
pub(super) fn upgrade(p: &Layout, expected: &str) -> Any<String> {
    use crate::storage;
    use std::fs;
    let selected = p.jobs.status().release.ok_or("请先检查更新")?;
    if !selected.newer || !selected.compatible || selected.sha256 != expected {
        return Err("请选择已核验并且兼容的新版".into());
    }
    // Recheck after the owner clicks install. An intervening release must be
    // reviewed rather than silently applying another build.
    let r = latest(p)?;
    if candidate(p, &r) != selected {
        return Err("版本或本机专服已变化，请重新检查".into());
    }
    p.jobs
        .stage(format!("下载 v{} 的 Linux x64 专服组件", r.version));
    let url = format!("{API}/releases/assets/{}", r.asset);
    let data=fetch::request(p,&url,"application/octet-stream",None,16<<20)
        .or_else(|_|{
            p.jobs.check()?;
            fetch::request(p,&format!("https://github.com/f1sherb0y/StarveJIT/releases/download/v{0}/StarveJIT-v{0}-linux-x64-dst-server.tar.gz",r.version),"application/octet-stream",None,16<<20)
        })?;
    p.jobs.stage("校验发布摘要、ELF 和专服构建");
    let (manifest, files) = unpack(&r, &data)?;
    let raw = serde_json::to_vec(&manifest)?;
    let key = catalog::hash(&raw);
    let dir = p.slot(&key);
    if !dir.try_exists()? {
        let temp = super::Scratch::new(&p.root)?;
        for (name, body) in [SJ_LIBS[0], SJ_LIBS[1], "LICENSE"].iter().zip(&files) {
            storage::store(&temp.0.join(name), body)?;
        }
        storage::store(&temp.0.join("manifest.json"), &raw)?;
        fs::rename(&temp.0, &dir)?;
    }
    catalog::verify(&dir)?;
    catalog::loader_path(&dir)?;
    catalog::identify(&p.game, &dir)?;
    p.jobs.commit()?;
    p.select_engine(key)?;
    p.jobs.invalidate();
    Ok(format!("已启用 StarveJIT v{}，保留上一个版本", r.version))
}

#[cfg(test)]
mod tests {
    use super::*;
    // Opt-in offline verification with the official release archive. No network.
    #[test]
    #[ignore = "set SJ_ARCHIVE to the pinned Linux x64 server tarball"]
    fn upstream_archive() {
        let mut raw = std::fs::read(std::env::var_os("SJ_ARCHIVE").unwrap()).unwrap();
        let item = serde_json::json!({"prerelease":false,"draft":false,"tag_name":"v1.2.12","assets":[{
            "name":"StarveJIT-v1.2.12-linux-x64-dst-server.tar.gz",
            "state":"uploaded","digest":format!("sha256:{}",catalog::hash(&raw)),"id":1,"size":raw.len()}]});
        let r = parse_release(&item).unwrap();
        assert_eq!(r.asset, 1);
        let (m, _) = unpack(&r, &raw).unwrap();
        assert_eq!(m.libs, catalog::built_in().libs);
        raw[0] ^= 1;
        assert!(unpack(&r, &raw).is_err());
    }
}
