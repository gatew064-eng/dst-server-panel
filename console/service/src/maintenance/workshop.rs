//! A private SteamCMD session downloads changed items before the game runs.
//! V1 mods live under mods/workshop-<id>, V2 under the explicit UGC path.
use super::{fetch, steam, storage, Any, Layout, Scratch};
use camp_core::*;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
    process::Command,
};

#[derive(Default, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
struct Stamp {
    updated: u64,
    revision: String,
}
type Index = BTreeMap<String, Stamp>;
fn index(p: &Layout) -> Index {
    let file = p.root.join("workshop/synced.json");
    if file.is_symlink() || fs::metadata(&file).map_or(true, |m| m.len() > 2 << 20) {
        return Index::new();
    }
    fs::read(file)
        .ok()
        .and_then(|s| serde_json::from_slice(&s).ok())
        .unwrap_or_default()
}
// Only include locally recorded revisions for mods used by this room.
// Do not poll the workshop from the performance recorder.
#[cfg(target_os = "linux")]
pub(super) fn revisions(p: &Layout, r: &Room) -> Vec<(u64, String)> {
    let mut saved = index(p);
    r.enabled_mods()
        .map(|m| {
            let stamp = saved.remove(&m.id).unwrap_or_default();
            (stamp.updated, stamp.revision)
        })
        .collect()
}
fn v1(game: &Path, id: &str) -> PathBuf {
    game.join("mods").join(format!("workshop-{id}"))
}
fn has_info(d: &Path) -> bool {
    let path = d.join("modinfo.lua");
    !d.is_symlink()
        && !path.is_symlink()
        && fs::metadata(path).is_ok_and(|m| m.is_file() && m.len() > 0)
}
fn v2(root: &Path, id: &str) -> bool {
    [
        "content/322330",
        "steamapps/workshop/content/322330",
        "322330",
    ]
    .iter()
    .any(|rel| has_info(&root.join(rel).join(id)))
}
fn installed(p: &Layout, id: &str) -> bool {
    workshop_id(id) && (v2(&p.root.join("ugc"), id) || has_info(&v1(&p.game, id)))
}
pub(super) fn inventory(p: &Layout, rooms: &[Room], s: &mut Maintenance) -> BTreeMap<String, u64> {
    let old = index(p);
    for (id, remote) in &s.library {
        if !remote.missing
            && old.get(id).is_some_and(|saved| {
                saved.updated != remote.updated || saved.revision != remote.revision
            })
        {
            s.changed_mods.push(id.clone());
        }
    }
    rooms
        .iter()
        .flat_map(|r| &r.mods)
        .filter(|m| installed(p, &m.id))
        .map(|m| (m.id.clone(), old.get(&m.id).map_or(0, |x| x.updated)))
        .collect()
}
pub(super) fn present(p: &Layout, r: &Room) -> bool {
    r.enabled_mods().all(|m| installed(p, &m.id))
}
pub(super) fn synced(p: &Layout, r: &Room) -> bool {
    let old = index(p);
    r.enabled_mods()
        .all(|m| old.contains_key(&m.id) && installed(p, &m.id))
}
fn metadata(p: &Layout, ids: &[String]) -> Any<Index> {
    Ok(super::library::metadata(p, ids)?
        .into_iter()
        .filter(|(_, v)| !v.missing && v.updated > 0)
        .map(|(k, v)| {
            (
                k,
                Stamp {
                    updated: v.updated,
                    revision: v.revision,
                },
            )
        })
        .collect())
}
fn copy_tree(p: &Layout, from: &Path, to: &Path, depth: u8) -> Any<()> {
    if depth > 48 || from.is_symlink() || to.is_symlink() {
        return Err("模组目录含有链接或嵌套过深，已保留原文件".into());
    }
    fs::create_dir(to)?;
    for item in fs::read_dir(from)? {
        p.jobs.check()?;
        let item = item?;
        let path = to.join(item.file_name());
        let kind = item.file_type()?;
        if kind.is_dir() {
            copy_tree(p, &item.path(), &path, depth + 1)?
        } else if kind.is_file() {
            fs::copy(item.path(), &path)?;
        } else {
            return Err("模组目录含不支持的文件类型".into());
        }
    }
    Ok(())
}
// Older Workshop items may be delivered as a legacy ZIP in a .bin file.
// Stream it into an empty private directory. Never unpack links, executable
// permissions, absolute paths or traversal components.
fn unpack_legacy(p: &Layout, dir: &Path, out: &Path) -> Any<()> {
    use std::io::{Read, Write};
    let file = fs::read_dir(dir)?
        .filter_map(Result::ok)
        .find(|f| {
            f.file_type().is_ok_and(|t| t.is_file())
                && matches!(
                    f.path().extension().and_then(|x| x.to_str()),
                    Some("zip" | "bin")
                )
        })
        .ok_or("条目缺少 modinfo.lua，也没有可用的旧版压缩文件")?;
    let mut archive = zip::ZipArchive::new(fs::File::open(file.path())?)?;
    if archive.len() > 30000 {
        return Err("旧版模组条目过多".into());
    }
    fs::create_dir_all(out)?;
    let mut remaining = 1024u64 * 1024 * 1024;
    for n in 0..archive.len() {
        p.jobs.check()?;
        let mut member = archive.by_index(n)?;
        let name = member.enclosed_name().ok_or("旧版模组路径无效")?;
        if name
            .components()
            .any(|v| !matches!(v, std::path::Component::Normal(_)))
            || name.components().count() > 40
            || member.is_symlink()
            || member.name().contains('\\')
            || member.size() > remaining
        {
            return Err("拒绝不安全或过大的旧版模组内容".into());
        }
        let path = out.join(name);
        if member.is_dir() {
            fs::create_dir_all(path)?;
            continue;
        }
        fs::create_dir_all(path.parent().ok_or("模组文件无父目录")?)?;
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)?;
        let size = member.size();
        let n = std::io::copy(&mut member.by_ref().take(size + 1), &mut file)?;
        if n != size {
            return Err("旧版模组解压长度不符".into());
        }
        file.flush()?;
        remaining -= n;
    }
    if !has_info(out) {
        return Err("旧版模组缺少 modinfo.lua".into());
    }
    Ok(())
}
fn download(p: &Layout, depot: &Path, needed: &[String]) -> Any<()> {
    steam::prereqs(p)?;
    let exe = steam::bootstrap(p)?;
    let home = p.root.join("steam-home");
    fs::create_dir_all(&home)?;
    let raw = depot.to_str().ok_or("请使用 UTF-8 数据目录")?;
    if raw.contains(['"', '\r', '\n']) {
        return Err("数据目录包含不支持的字符".into());
    }
    // One login, one Steam command at a time, regardless of the number of
    // shards. The only variable input in a workshop command is a numeric ID.
    let mut script=format!("@ShutdownOnFailedCommand 1\n@NoPromptForPassword 1\nforce_install_dir \"{raw}\"\nlogin anonymous\n");
    for id in needed {
        if !workshop_id(id) {
            return Err("无效的工坊编号".into());
        }
        script.push_str(&format!("workshop_download_item 322330 {id} validate\n"));
    }
    script.push_str("quit\n");
    let run = depot.join("workshop.txt");
    storage::store(&run, script.as_bytes())?;
    let mut cmd = Command::new(exe);
    cmd.current_dir(depot)
        .env("HOME", home)
        .env_remove("DEBUGGER")
        .arg("+runscript")
        .arg(&run);
    p.jobs
        .stage(format!("SteamCMD 串行下载 {} 个模组", needed.len()));
    let log = fetch::run(
        &p.jobs,
        &mut cmd,
        &depot.join("download.log"),
        3600,
        "创意工坊",
    )?;
    if log.contains("ERROR! Download item")
        || log.contains("Failed to download item")
        || log.contains("Login Failure")
    {
        return Err("Steam 拒绝下载，检查模组是否公开及网络状态。未切换现有缓存".into());
    }
    Ok(())
}
#[derive(serde::Serialize, serde::Deserialize)]
struct Journal {
    nonce: String,
    game: PathBuf,
    legacy: Vec<String>,
    v2: Vec<String>,
    records: Index,
}
fn move_one(from: &Path, to: &Path, backup: &Path) -> Any<()> {
    if from.is_symlink() || to.is_symlink() || backup.is_symlink() {
        return Err("模组目录不能是链接".into());
    }
    if from.is_dir() {
        if to.is_dir() {
            fs::rename(to, backup)?
        }
        fs::rename(from, to)?;
    }
    if !to.is_dir() {
        return Err("模组缓存不完整，请恢复磁盘或重新同步".into());
    }
    Ok(())
}
// Finish a previously verified transaction after an interrupted restart.
// All directory names are derived from private nonces and validated numeric IDs.
pub(super) fn recover(p: &Layout) -> Any<()> {
    let w = p.root.join("workshop");
    if w.is_symlink() {
        return Err("工坊目录不能为链接".into());
    }
    let path = w.join("recovery.json");
    if !path.try_exists()? {
        return Ok(());
    }
    if path.is_symlink() || fs::metadata(&path)?.len() > 4 << 20 {
        return Err("同步恢复文件异常".into());
    }
    let j: Journal = serde_json::from_slice(&fs::read(&path)?)?;
    if j.game != p.game
        || j.nonce.len() != 48
        || !j.nonce.bytes().all(|b| b.is_ascii_hexdigit())
        || j.legacy
            .iter()
            .chain(j.v2.iter())
            .any(|id| !workshop_id(id) || !j.records.contains_key(id))
        || j.records.keys().any(|id| !workshop_id(id))
    {
        return Err("恢复记录与当前专服目录不符".into());
    }
    let stage = w.join(format!("ready-{}", j.nonce));
    let old = p.game.join("mods").join(format!(".campfire-{}", j.nonce));
    if stage.is_symlink() || old.is_symlink() || p.game.join("mods").is_symlink() {
        return Err("恢复目标是链接".into());
    }
    let live = p.root.join("ugc");
    for dir in [
        live.clone(),
        live.join("content"),
        live.join("content/322330"),
    ] {
        if dir.is_symlink() {
            return Err("拒绝在链接目录切换工坊内容".into());
        }
        fs::create_dir_all(&dir)?;
    }
    // Rename just the changed IDs. Unchanged mod trees are never scanned,
    // duplicated or sent through the page cache on a selective update.
    for id in &j.v2 {
        move_one(
            &stage.join("ugc/content/322330").join(id),
            &live.join("content/322330").join(id),
            &stage.join(format!("old-{id}")),
        )?;
    }
    let acf = "appworkshop_322330.acf";
    let incoming = stage.join("ugc").join(acf);
    if incoming.is_file() && !incoming.is_symlink() {
        if live.join(acf).is_symlink() {
            return Err("拒绝替换链接形式的 Steam 清单".into());
        }
        fs::rename(incoming, live.join(acf))?;
    }
    for id in &j.legacy {
        move_one(
            &old.join(id),
            &v1(&p.game, id),
            &old.join(format!("old-{id}")),
        )?;
    }
    storage::store(&w.join("synced.json"), &serde_json::to_vec(&j.records)?)?;
    fs::remove_file(path)?;
    if !j.legacy.is_empty() {
        let _ = fs::remove_dir_all(old);
    }
    let _ = fs::remove_dir_all(stage);
    Ok(())
}
pub(super) fn sync(p: &Layout, r: &Room, auto: bool) -> Any<String> {
    let w = p.root.join("workshop");
    if w.is_symlink() || p.game.join("mods").is_symlink() {
        return Err("工坊目录不能是链接".into());
    }
    fs::create_dir_all(&w)?;
    let needs_recovery = w.join("recovery.json").is_file();
    if needs_recovery {
        p.jobs.stage("继续完成上次已校验的模组切换");
        recover(p)?;
    }
    p.available()?;
    let ids = r
        .enabled_mods()
        .map(|m| m.id.clone())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect::<Vec<_>>();
    if ids.is_empty() {
        return Ok("没有启用模组".into());
    }
    p.jobs
        .stage(format!("按工坊编号合并两个世界，共 {} 个模组", ids.len()));
    let mut records = index(p);
    let mut online = true;
    let meta = match metadata(p, &ids) {
        Ok(m) => m,
        Err(e) => {
            p.jobs.check()?;
            if p.jobs.status().op == "add" {
                return Err(format!("工坊信息核对失败，未修改房间 · {e}").into());
            }
            if auto && synced(p, r) {
                return Ok(format!("工坊检查不可用，使用上次已同步文件 · {e}"));
            }
            online = false;
            p.jobs.stage("公开接口不可用，改由 SteamCMD 校验下载");
            Index::new()
        }
    };
    let needed = ids
        .iter()
        .filter(|id| {
            !installed(p, id) || !meta.contains_key(*id) || records.get(*id) != meta.get(*id)
        })
        .cloned()
        .collect::<Vec<_>>();
    let changed = needed.len();
    if changed == 0 {
        return Ok(format!(
            "{} 个模组已是最新，本次无需启动下载进程",
            ids.len()
        ));
    }
    if online {
        if let Some(id) = ids.iter().find(|s| !meta.contains_key(*s)) {
            return Err(
                format!("工坊条目 {id} 已隐藏、已删除或不属于饥荒联机版，未更改现有缓存").into(),
            );
        }
    }
    p.jobs.stage(format!(
        "{} 个模组有变化或待核对，准备独立下载目录",
        changed
    ));
    if p.root.join("ugc").is_symlink() {
        return Err("UGC 缓存目录不能是链接".into());
    }
    let temp = Scratch::new(&w)?;
    let staged = temp.0.join("legacy");
    let incoming = temp.0.join("steamapps/workshop");
    let ugc = temp.0.join("ugc");
    let current = p.root.join("ugc");
    // Seed only the small ACF index. There are no old payloads in the staging
    // tree so a stale modinfo.lua cannot stand in for a completed download.
    let old_acf = current.join("appworkshop_322330.acf");
    if old_acf.is_file() && !old_acf.is_symlink() && fs::metadata(&old_acf)?.len() <= 8 << 20 {
        fs::create_dir_all(&incoming)?;
        fs::copy(old_acf, incoming.join("appworkshop_322330.acf"))?;
    }
    download(p, &temp.0, &needed)?;
    p.jobs.stage("按编号核对新下载的模组");
    fs::create_dir(&ugc)?;
    let content = ugc.join("content/322330");
    fs::create_dir_all(&content)?;
    let nonce = storage::random()?;
    let mut legacy = Vec::new();
    let mut v2 = Vec::new();
    for id in &needed {
        p.jobs.check()?;
        let src = incoming.join("content/322330").join(id);
        if !src.is_dir() || src.is_symlink() {
            return Err(format!("未取得工坊条目 {id}，请检查可见性及 Steam 连接").into());
        }
        if has_info(&src) {
            let dst = content.join(id);
            fs::rename(&src, &dst)?;
            v2.push(id.clone());
        } else {
            if v1(&p.game, id).exists() && !records.contains_key(id) {
                return Err(format!(
                    "检测到手工安装的 workshop-{id}。请先将原目录备份移出 mods 后重试"
                )
                .into());
            }
            unpack_legacy(p, &src, &v1(&staged, id)).map_err(|e| format!("工坊条目 {id} · {e}"))?;
            legacy.push(id.clone());
        }
        records.insert(id.clone(), meta.get(id).cloned().unwrap_or_default());
    }
    let acf = incoming.join("appworkshop_322330.acf");
    if acf.is_file() && !acf.is_symlink() {
        fs::copy(&acf, ugc.join("appworkshop_322330.acf"))?;
    }
    if !legacy.is_empty() {
        fs::create_dir_all(p.game.join("mods"))?
    }
    let dst_old = p.game.join("mods").join(format!(".campfire-{nonce}"));
    let stage = w.join(format!("ready-{nonce}"));
    let mut extra = None;
    if !legacy.is_empty() {
        let path = Scratch::new(&p.game.join("mods"))?;
        for id in &legacy {
            copy_tree(p, &v1(&staged, id), &path.0.join(id), 0)?;
        }
        extra = Some(path);
    }
    p.jobs.commit()?;
    let journal = Journal {
        nonce,
        game: p.game.clone(),
        legacy,
        v2,
        records,
    };
    fs::create_dir(&stage)?;
    fs::rename(&ugc, stage.join("ugc"))?;
    if let Some(g) = extra {
        fs::rename(&g.0, &dst_old)?;
    }
    storage::store(&w.join("recovery.json"), &serde_json::to_vec(&journal)?)?;
    recover(p)?;
    Ok(format!(
        "已同步 {} 个工坊模组 · 双世界共用一份缓存",
        ids.len()
    ))
}
