use crate::{Any, Layout};
use camp_core::*;
use std::{
    collections::BTreeMap,
    fs::{self, OpenOptions},
    io::{Cursor, Read, Write},
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};
#[cfg(test)]
mod tests {
    #[test]
    fn room_index_filters_before_loading_and_only_one_draft_is_editable() {
        use std::fs;
        let root = std::env::temp_dir().join(format!("camp-index-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        fs::create_dir(root.join("state")).unwrap();
        let layout = crate::Layout {
            root: root.clone(),
            vm: Default::default(),
            bin: Default::default(),
            game: Default::default(),
            jobs: Default::default(),
        };
        for id in 1..=3 {
            let config = serde_json::json!({"id":id,"name":format!("Test {id}"),"players":4,"caves":true,"mods":[{"id":"1000001","master":true,"config":{"nested":[1,2,3]}}]});
            fs::write(layout.conf(id, false), serde_json::to_vec(&config).unwrap()).unwrap();
        }
        let (selected, index) = layout.focused(Some(3), |id| id != 2, false).unwrap();
        assert_eq!(index.iter().map(|e| e.id).collect::<Vec<_>>(), [1, 3]);
        assert_eq!(selected.len(), 1);
        assert_eq!(selected[0].id, 3);
        assert_eq!(selected[0].mods[0].config["nested"][2], 3);
        assert_eq!(
            layout.focused(Some(2), |id| id == 1, false).unwrap().0[0].id,
            1
        );
        for id in 1..=3 {
            fs::remove_file(layout.conf(id, false)).unwrap();
        }
        fs::remove_dir(root.join("state")).unwrap();
        fs::remove_dir(root).unwrap();
    }
}
pub fn random() -> Any<String> {
    let mut bytes = [0u8; 24];
    getrandom::getrandom(&mut bytes).map_err(|_| "系统随机数不可用")?;
    Ok(bytes.iter().map(|n| format!("{n:02x}")).collect())
}
pub fn store(path: &Path, body: &[u8]) -> Any<()> {
    let parent = path.parent().ok_or("无效的存储目录")?;
    if parent.is_symlink() || path.is_symlink() {
        return Err("拒绝写入符号链接".into());
    }
    fs::create_dir_all(parent)?;
    let tmp = parent.join(format!(".{}.part", random()?));
    let mut opts = OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let mut f = opts.open(&tmp)?;
    f.write_all(body)?;
    f.sync_all()?;
    drop(f);
    fs::rename(tmp, path)?;
    Ok(())
}
fn copy_folder(from: &Path, to: &Path) -> Any<u64> {
    if from.is_symlink() || to.is_symlink() {
        return Err("不支持备份链接目录".into());
    }
    let mut bytes = 0;
    if from.exists() {
        fs::create_dir_all(to)?;
        for file in fs::read_dir(from)? {
            let f = file?;
            let sub = to.join(f.file_name());
            let kind = f.file_type()?;
            if kind.is_file() {
                bytes += fs::copy(f.path(), sub)?;
            } else if kind.is_dir() {
                bytes += copy_folder(&f.path(), &sub)?
            } else {
                return Err("存档中包含非常规文件，备份已中止".into());
            }
        }
    }
    Ok(bytes)
}
impl Layout {
    pub fn tools(&self) -> PathBuf {
        self.vm.parent().unwrap_or(&self.vm).join("tools")
    }
    pub fn machine(&self, id: u32) -> PathBuf {
        self.root.join("machines").join(id.to_string())
    }
    pub fn cluster(&self, r: &Room) -> PathBuf {
        self.root.join("rooms").join(r.folder())
    }
    pub fn conf(&self, id: u32, archive: bool) -> PathBuf {
        self.root
            .join(if archive { "archived" } else { "state" })
            .join(format!("{id}.json"))
    }
    // A managed restart must never recreate a room, overwrite engine selection,
    // or silently replace the existing owner's key.
    pub fn existing_key(&self) -> Any<String> {
        let path = self.root.join("owner.key");
        let key = fs::read_to_string(path)?.trim().to_string();
        if key.len() != 48 || !key.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err("owner.key 长度或格式错误".into());
        }
        Ok(key)
    }
    pub fn initialize(&self) -> Any<String> {
        for dir in [
            "state", "archived", "rooms", "backups", "machines", "logs", "access",
        ] {
            fs::create_dir_all(self.root.join(dir))?;
        }
        let path = self.root.join("owner.key");
        if !path.exists() {
            store(&path, random()?.as_bytes())?;
        }
        let key = self.existing_key()?;
        if !self.root.join("engine-selection.json").exists() && !self.sj_dir().exists() {
            // Keep stock launch and configuration editing available even if
            // this directory is read-only or the engine cannot be installed.
            if let Err(err) = self.install_engine() {
                eprintln!("引擎未安装 · {err}");
            }
        }
        // Ubuntu upgrades can add this independent, inactive slot without
        // rewriting any existing room or the upstream version pointer.
        if cfg!(target_os = "linux") {
            for build in [
                CampfireBuild::Base,
                CampfireBuild::Preview,
                CampfireBuild::Memory,
                CampfireBuild::Simulation,
                CampfireBuild::Query,
                CampfireBuild::Scene,
                CampfireBuild::Motion,
                CampfireBuild::Hunt,
                CampfireBuild::Flow,
            ] {
                let (dir, _) = crate::catalog::bundled(build);
                if !self.root.join(dir).exists() {
                    if let Err(err) = self.install_campfire(build) {
                        eprintln!("营火版 {} 运行库未安装 · {err}", build.version());
                    }
                }
            }
        }
        if self.next_id()? == 1 {
            let r = if cfg!(windows) && self.available().is_ok() {
                Room::demo()
            } else {
                Room::new(1)
            };
            self.save(r)?;
        }
        Ok(key)
    }
    pub fn available(&self) -> Any<()> {
        if cfg!(windows) {
            for path in [
                self.vm.join("lab.qcow2"),
                self.vm.join("lab-init.gz"),
                self.vm.join("mods.tar"),
                self.tools().join("qemu/qemu-system-x86_64.exe"),
                self.tools().join("qemu/qemu-img.exe"),
                self.tools()
                    .join("noble-server-cloudimg-amd64-vmlinuz-generic"),
                self.bin.join("dst-agent"),
            ] {
                if !path.is_file() {
                    return Err(format!(
                        "未找到 {}，可先编辑并导出配置",
                        path.file_name().unwrap_or_default().to_string_lossy()
                    )
                    .into());
                }
            }
        } else if self.root.join("workshop/recovery.json").exists() {
            return Err("模组更新中断，请在更新中心重新同步，恢复后再启动".into());
        } else if self.root.join("steam-installing").exists() {
            return Err("专服安装尚未完成，请到更新中心继续安装".into());
        } else if !self.game.join(crate::catalog::GAME).is_file() {
            return Err("还没有安装 Linux 专服，可在更新中心一键安装".into());
        }
        Ok(())
    }
    pub fn check_start(&self, r: &Room, others: &[u32]) -> Any<()> {
        if self.jobs.busy() {
            return Err("维护任务正在进行，请等待完成".into());
        }
        self.available()?;
        validate_room(r)?;
        if r.engine == GameEngine::StarveJit {
            let package = self.package_image(r.campfire_build());
            if package.blocked(r.engine) {
                return Err(package.issue.into());
            }
        }
        if cfg!(windows) {
            if !others.is_empty() {
                return Err("本机一次运行一个 Ubuntu 实例，请先停止当前房间".into());
            }
            let unknown: Vec<_> = r
                .enabled_mods()
                .filter(|m| !built_in(&m.id))
                .map(|m| m.id.as_str())
                .collect();
            if !unknown.is_empty() {
                return Err(format!(
                    "离线镜像中没有模组 {}。请停用后再启动，或导出配置至联网 Ubuntu",
                    unknown.join("、")
                )
                .into());
            }
        } else {
            if !r.offline && r.token.is_empty() {
                return Err("在线房间需要有效的 Klei 服务器令牌".into());
            }
            for id in others {
                let other = self.read(*id, false)?;
                if let Some(port) = r.ports().iter().find(|p| other.ports().contains(p)) {
                    return Err(format!("端口 {port} 已由 {} 使用", other.name).into());
                }
            }
        }
        Ok(())
    }
    pub fn read(&self, id: u32, archived: bool) -> Any<Room> {
        let path = self.conf(id, archived);
        if !path.is_file() {
            return Err("房间不存在或已经归档".into());
        }
        let r: Room = serde_json::from_slice(&fs::read(path)?)?;
        if r.id != id {
            return Err("房间编号不一致".into());
        }
        Ok(r)
    }
    fn room_ids(&self, archived: bool) -> Any<Vec<u32>> {
        let mut ids = Vec::new();
        for entry in fs::read_dir(self.root.join(if archived { "archived" } else { "state" }))? {
            let path = entry?.path();
            if path.extension().is_some_and(|ext| ext == "json") {
                if let Some(id) = path
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .and_then(|s| s.parse::<u32>().ok())
                {
                    ids.push(id)
                }
            }
        }
        ids.sort_unstable();
        Ok(ids)
    }
    pub fn list_scoped(&self, archived: bool, visible: impl Fn(u32) -> bool) -> Any<Vec<Room>> {
        self.room_ids(archived)?
            .into_iter()
            .filter(|id| visible(*id))
            .map(|id| self.read(id, archived).map(Room::into_masked))
            .collect()
    }
    pub fn list(&self, archived: bool) -> Any<Vec<Room>> {
        self.list_scoped(archived, |_| true)
    }
    pub fn focused(
        &self,
        focus: Option<u32>,
        visible: impl Fn(u32) -> bool,
        archived: bool,
    ) -> Any<(Vec<Room>, Vec<RoomEntry>)> {
        let ids: Vec<_> = self
            .room_ids(archived)?
            .into_iter()
            .filter(|id| visible(*id))
            .collect();
        let selected = focus
            .filter(|id| ids.contains(id))
            .or_else(|| ids.first().copied());
        let mut rows = vec![];
        let mut index = Vec::with_capacity(ids.len());
        for id in ids {
            if !archived && Some(id) == selected {
                let room = self.read(id, false)?.into_masked();
                index.push(RoomEntry::from(&room));
                rows.push(room);
            } else {
                let file = std::fs::File::open(self.conf(id, archived))?;
                let entry: RoomEntry = serde_json::from_reader(std::io::BufReader::new(file))?;
                if entry.id != id {
                    return Err("房间编号不一致".into());
                }
                index.push(entry);
            }
        }
        Ok((rows, index))
    }
    pub fn next_id(&self) -> Any<u32> {
        let used = self
            .room_ids(false)?
            .into_iter()
            .chain(self.room_ids(true)?)
            .max()
            .unwrap_or(0);
        let mut id = used.checked_add(1).ok_or("编号已耗尽")?;
        while self.cluster(&Room::new(id)).exists() || self.machine(id).exists() {
            id = id.checked_add(1).ok_or("编号已耗尽")?;
        }
        Ok(id)
    }
    pub fn sync_files(&self, r: &Room) -> Any<()> {
        let dest = self.cluster(r);
        if dest.is_symlink() {
            return Err("房间目录不能是链接".into());
        }
        fs::create_dir_all(&dest)?;
        let body = files(r, cfg!(windows));
        for old in [
            "cluster_token.txt",
            "Master/leveldataoverride.lua",
            "Master/worldgenoverride.lua",
            "Caves/leveldataoverride.lua",
            "Caves/worldgenoverride.lua",
        ] {
            if !body.contains_key(old) && dest.join(old).is_file() {
                if dest.join(old).parent().is_some_and(|p| p.is_symlink()) {
                    return Err("不能写入链接目录".into());
                }
                fs::remove_file(dest.join(old))?;
            }
        }
        for (name, value) in body {
            store(&dest.join(name), value.as_bytes())?;
        }
        Ok(())
    }
    pub fn save(&self, mut r: Room) -> Any<Room> {
        if r.id == 0 {
            r.id = self.next_id()?;
            r.revision = 0
        }
        let path = self.conf(r.id, false);
        let old = if path.exists() {
            let prev = self.read(r.id, false)?;
            if prev.revision != r.revision {
                return Err("房间配置已更新，请重新加载后再保存".into());
            }
            r.unmask(&prev);
            if self.has_save(&prev) {
                r.seeded = prev.seeded;
            }
            Some(prev)
        } else {
            if r.id != self.next_id()? || r.revision != 0 {
                return Err("创建房间时编号不匹配".into());
            }
            if r.token == REDACT || r.password == REDACT {
                return Err("请重新输入新房间的密码或令牌".into());
            }
            r.shard_key.clear();
            None
        };
        if r.shard_key.is_empty() {
            r.shard_key = random()?;
        }
        r.revision = r.revision.checked_add(1).ok_or("版本号已耗尽")?;
        validate_room(&r)?;
        let body = serde_json::to_vec_pretty(&r)?;
        if let Err(e) = self.sync_files(&r).and_then(|_| store(&path, &body)) {
            if let Some(old) = old {
                let _ = self.sync_files(&old);
            }
            return Err(e);
        }
        Ok(r.into_masked())
    }
    pub fn has_save(&self, r: &Room) -> bool {
        if cfg!(windows) {
            self.machine(r.id).join("disk.qcow2").is_file()
        } else {
            self.cluster(r).join("Master/save/session").is_dir()
        }
    }
    pub fn backup_root(&self, id: u32) -> PathBuf {
        self.root.join("backups").join(id.to_string())
    }
    pub fn backups(&self, id: u32) -> Any<Vec<Backup>> {
        let mut result = Vec::<Backup>::new();
        let folder = self.backup_root(id);
        if folder.is_dir() {
            for e in fs::read_dir(folder)? {
                let path = e?.path().join("record.json");
                if path.is_file() {
                    result.push(serde_json::from_slice(&fs::read(path)?)?);
                }
            }
        }
        result.sort_by_key(|x| std::cmp::Reverse(x.at));
        Ok(result)
    }
    pub fn backup(&self, room: &Room, label: &str) -> Any<Backup> {
        let at = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs();
        let id = format!("{}-{}", at, &random()?[..8]);
        let dir = self.backup_root(room.id).join(&id);
        fs::create_dir_all(&dir)?;
        let mut bytes = fs::copy(self.conf(room.id, false), dir.join("room.json"))?;
        if cfg!(windows) {
            let disk = self.machine(room.id).join("disk.qcow2");
            if disk.is_file() {
                bytes += fs::copy(&disk, dir.join("disk.qcow2"))?;
            }
        } else {
            for world in WORLDS {
                bytes += copy_folder(
                    &self.cluster(room).join(world).join("save"),
                    &dir.join(world),
                )?;
            }
        }
        let record = Backup {
            id,
            at,
            bytes,
            label: if label.trim().is_empty() {
                "手动备份".into()
            } else {
                label.trim().chars().take(40).collect()
            },
        };
        store(&dir.join("record.json"), &serde_json::to_vec(&record)?)?;
        Ok(record)
    }
    pub fn clone_room(&self, id: u32, snapshot: Option<&str>) -> Any<Room> {
        let mut original = self.read(id, false)?;
        let mut copy_from = None;
        if let Some(key) = snapshot {
            if !valid_key(key) || !self.backups(id)?.iter().any(|b| b.id == key) {
                return Err("找不到所选备份".into());
            }
            let src = self.backup_root(id).join(key);
            original = serde_json::from_slice(&fs::read(src.join("room.json"))?)?;
            copy_from = Some(src);
        }
        let unused = self.next_id()?;
        let fresh = Room::new(unused);
        original.name = format!(
            "{} · {}",
            original.name.chars().take(38).collect::<String>(),
            if snapshot.is_some() {
                "恢复"
            } else {
                "副本"
            }
        );
        original.id = 0;
        original.revision = 0;
        original.shard_key.clear();
        original.token.clear();
        original.master_port = fresh.master_port;
        for (w, d) in original.world.iter_mut().zip(fresh.world) {
            w.port = d.port;
            w.steam_port = d.steam_port;
            w.auth_port = d.auth_port;
        }
        let r = self.save(original)?;
        if let Some(path) = copy_from {
            let result = (|| -> Any<()> {
                if cfg!(windows) {
                    if path.join("disk.qcow2").exists() {
                        let dir = self.machine(r.id);
                        fs::create_dir_all(&dir)?;
                        fs::copy(path.join("disk.qcow2"), dir.join("disk.part"))?;
                        fs::rename(dir.join("disk.part"), dir.join("disk.qcow2"))?;
                    }
                } else {
                    for world in WORLDS {
                        copy_folder(
                            &path.join(world),
                            &self.cluster(&r).join(world).join("save"),
                        )?;
                    }
                }
                Ok(())
            })();
            if let Err(e) = result {
                fs::rename(self.conf(r.id, false), self.conf(r.id, true))?;
                return Err(format!("恢复失败，已隔离本次副本。{e}").into());
            }
        }
        Ok(r)
    }
    pub fn archive(&self, id: u32, restore: bool) -> Any<()> {
        let src = self.conf(id, restore);
        let dest = self.conf(id, !restore);
        if !src.exists() || dest.exists() {
            return Err("房间状态不匹配".into());
        }
        fs::rename(src, dest)?;
        Ok(())
    }
}
/// A clean configuration export. Runtime saves, installed mods and credentials are excluded.
pub fn export(mut r: Room, private: bool) -> Any<Vec<u8>> {
    let cluster = r.folder();
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let opt = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated)
        .unix_permissions(0o600);
    if !private {
        r.token.clear();
        r.password.clear();
        r.lan = true;
        r.offline = true;
    }
    r.shard_key = random()?;
    let mut raw = files(&r, false);
    r.shard_key.clear();
    r.id = 0;
    r.revision = 0;
    r.seeded = false;
    raw.insert(
        "camp-room.json".to_string(),
        serde_json::to_string_pretty(&r)?,
    );
    for (name, text) in raw {
        zip.start_file(format!("{cluster}/{name}"), opt)?;
        zip.write_all(text.as_bytes())?;
    }
    Ok(zip.finish()?.into_inner())
}
pub fn import(bytes: &[u8]) -> Any<Room> {
    let mut room: Room = if bytes.starts_with(b"PK") {
        let mut zip = zip::ZipArchive::new(Cursor::new(bytes))?;
        if zip.len() > 6000 {
            return Err("文件过多，请仅导入一个房间的配置".into());
        }
        let mut parts = BTreeMap::new();
        let mut size = 0;
        for i in 0..zip.len() {
            let f = zip.by_index(i)?;
            if f.is_dir() {
                continue;
            }
            let path = f.enclosed_name().ok_or("压缩包路径无效")?;
            let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            let rel = match name {
                "cluster.ini" | "cluster_token.txt" | "adminlist.txt" | "whitelist.txt"
                | "blocklist.txt" | "camp-room.json" => name.to_owned(),
                "server.ini"
                | "worldgenoverride.lua"
                | "leveldataoverride.lua"
                | "modoverrides.lua" => {
                    let world = path
                        .parent()
                        .and_then(|p| p.file_name())
                        .and_then(|p| p.to_str())
                        .ok_or("缺少世界目录")?;
                    if !WORLDS.contains(&world) {
                        return Err(format!("当前仅支持 Master 和 Caves，发现 {world}").into());
                    }
                    format!("{world}/{name}")
                }
                _ => continue,
            };
            if f.size() > 2 * 1024 * 1024 {
                return Err("单个配置超过 2 MiB".into());
            }
            let mut s = String::new();
            f.take(2 * 1024 * 1024 + 1).read_to_string(&mut s)?;
            size += s.len();
            if s.len() > 2 * 1024 * 1024 || size > 4 * 1024 * 1024 {
                return Err("解压后配置过大".into());
            }
            if parts.insert(rel.clone(), s).is_some() {
                return Err(format!("压缩包含有多份 {rel}，请一次导入一个房间").into());
            }
        }
        if let Some(own) = parts.get("camp-room.json") {
            serde_json::from_str(own)?
        } else {
            from_cluster(&parts)?
        }
    } else {
        let v: serde_json::Value = serde_json::from_slice(bytes)
            .map_err(|_| "请选择营火 JSON 或一个包含 cluster.ini 的配置 ZIP")?;
        if v.get("world").is_none() || v.get("name").is_none() {
            return Err("JSON 缺少房间名称或世界配置".into());
        }
        serde_json::from_value(v)?
    };
    room.id = 0;
    room.revision = 0;
    room.shard_key.clear();
    room.seeded = false;
    if room.password == REDACT {
        room.password.clear()
    }
    if room.token == REDACT {
        room.token.clear()
    }
    validate_room(&room)?;
    Ok(room)
}
