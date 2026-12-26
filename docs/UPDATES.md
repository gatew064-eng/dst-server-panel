# 面板更新与发行

## 服务器管理员

一键安装的 v1.4.0 及以上版本支持网页更新。使用所有者密钥进入「更新中心 → 营火管理面板」。检查新版不会停止房间。只有房间全部停止且没有其他维护任务时才能切换程序。如需保留正在编辑的内容，先保存各标签页的草稿。

| 操作 | 行为 |
| --- | --- |
| 检查更新 | 请求指定仓库最新正式版，对比三个数字组成的版本号，显示下载大小。不会定时联网。 |
| 一键更新 | 可直接确认，也可先检查。下载前再次查询正式版，按版本来源核对附件、下载大小和 SHA-256。已确认的摘要改变时停止并要求再次确认。 |
| 自动恢复 | 新版试运行时禁止更改房间。用原管理员密钥通过本地 HTTPS 请求房间状态，并检查程序版本。启动失败、版本不符或探测超时会恢复已确认的程序。 |
| 手动恢复 | 一次网页更新成功后会保留上一个版本。停服并点击「恢复 v…」，通过同样的启动验证后生效。仅回退面板程序，不回滚世界进度。 |

下载中断、校验不通过时旧服务继续运行。页面暂时断开时请保留标签页，重连后会加载配套的新前端。浏览器关闭后仍可用原地址和密钥登录。登录信息可用 `sudo campfire address` 和 `sudo campfire key` 查看。

### 下载线路与旧版迁移

v1.4.1 起，面板优先通过 GitHub 正式版 API 查询版本和校验信息。无法取得元数据且未启用 `direct` 时，面板会依次尝试仓库的 GitHub Raw 地址和 jsDelivr 缓存，只解析 `install.sh` 中的版本、文件长度与摘要记录，不执行脚本。公共或自定义加速地址只传输运行包，校验失败会丢弃文件并尝试下一条线路。所有线路均失败时保留正在运行的版本。

v1.4.0 的网页更新需要直连 GitHub。云主机无法直连时，先保存世界、备份并停止全部房间，运行 `sudo campfire stop`，再按[镜像安装说明](CONNECT.md)部署。网页更新保留原来的终端管理命令，旧版用户可在 `/etc/campfire/mirror` 设置优先线路。

### 从 1.x 更新到 2.0

已使用托管版 v1.4.x 的服务器，可在停止所有房间并完成备份后，从更新中心安装最新正式版。更新程序保留现有房间目录、模组、存档和服务设置。旧房间的资源策略沿用引擎默认，主线程分配保持关闭。选用新策略前请阅读[双核主机指南](LOW_SPEC.md)。回退旧面板后将不再识别这两项新设置，旧面板再次保存时可能丢弃这两项。

### 证书与常驻服务工具

面板内更新会获得 SteamCMD 下载模式和证书热加载功能。要安装新的系统命令和 systemd 服务配置，请先保存并停止所有房间，确认没有下载或其他维护任务后，在托管版服务器执行以下命令。它也适用于直接从 v1.4.1 升级。

```bash
curl -fsSL https://cdn.jsdelivr.net/gh/gatew064-eng/dst-server-panel@v2.0.0/install.sh | bash -s -- --mirror https://gh-proxy.com --upgrade
```

成功后运行 `sudo campfire doctor`。公网证书由服务器管理员按[部署说明](CONNECT.md)申请，面板不会自动开放端口或代为同意证书服务条款。

### 从 v1.3.0 升级一次

先停服并备份，再执行以下命令。没有运行中的面板时可直接运行管道部分。

```bash
sudo campfire stop && curl -fsSL https://github.com/gatew064-eng/dst-server-panel/releases/latest/download/install.sh | bash
```

原版的地址、端口、证书与数据目录会沿用。此次终端升级引入启动器。首次进入 v1.4.0 时没有网页回退记录。只有后续通过网页完成版本切换时才会显示恢复按钮。

### 文件与权限

- `/opt/campfire/current` 存放由管理员在终端安装的基础版本和启动器。systemd 的启动、试运行和验证均以 `campfire` 普通账号执行。网页无法请求任意 URL、命令或 sudo 操作。
- `/var/lib/campfire/panel-updates` 单独存放后续面板程序及版本记录。网页升级只提取预期路径下的常规可执行文件，不运行新包的部署脚本。初次安装的程序作为基础版本保留。
- `/var/lib/campfire/data` 包含世界、模组、房间、引擎选择、授权与备份。`/etc/campfire` 保存主机名、端口和证书。面板版本切换不迁移或还原这些业务数据。
- 如果下载失败，请在终端检查所用线路。更新服务异常时先查看 `sudo campfire status` 和 `sudo campfire logs`。运行 `sudo campfire version` 可查看已确认的面板版本。需要重新部署服务文件时请先停服、备份，再运行终端安装器。

## 维护者如何发布下一版

面板读取 [本仓库最新正式版](https://github.com/gatew064-eng/dst-server-panel/releases/latest)。正常情况下只识别正式版。备用版本信息来自主分支安装器，请勿把测试版或草稿版的摘要发布到主分支。请按以下约定发布，避免让用户下载到不完整的内容。

1. 修改 `console/Cargo.toml` 中的工作区版本号，例如 `2.0.1`。在 Ubuntu x86-64 的源码根目录运行以下命令。先按[编译说明](https://github.com/gatew064-eng/dst-server-panel/blob/main/console/README.md)准备 Rust、C 编译器和匹配的 wasm-bindgen。
2. 构建运行包和与之匹配的安装脚本。

```bash
cargo metadata --manifest-path console/Cargo.toml --format-version 1 >/dev/null
./console/build.sh
bash deploy/package.sh
cp out/install.sh install.sh
```

3. 核对程序版本、安装器中的压缩包摘要及本次兼容性。保留打包生成的 `# campfire-release-v1` 注释，确保主分支脚本的版本、字节数、SHA-256 与实际发行包一致。提交代码、Cargo.lock、网页构建结果和最新安装器，按版本创建标签，例如 `v2.0.1`。若维护源码校验清单，在提交前从暂存文件重新生成 `SHA256SUMS`。
4. 在 GitHub Releases 上创建草稿，上传下面的附件。文件名大小写必须一致。最后将其发布为 **Latest 正式版**。

| 示例文件名 | 用途 |
| --- | --- |
| `Campfire-2.0.1-Ubuntu-x86_64.tar.gz` | 面板和终端安装器共同使用的运行包。必须包含 `Campfire-2.0.1/bin/dst-console`。 |
| `install.sh` | 新安装和旧版终端迁移使用的入口，必须和运行包来自同一次打包。 |
| `Campfire-2.0.1-Ubuntu-x86_64.tar.gz.sha256` | 供手动下载用户核对安装包。 |
| `install.sh.sha256` | 可选的安装器校验文件。 |

面板使用 [GitHub 正式版 API](https://docs.github.com/en/rest/releases/releases#get-the-latest-release) 和[附件 API](https://docs.github.com/en/rest/releases/assets#get-a-release-asset)，要求附件带有 SHA-256 摘要。镜像方式依赖所选版本信息来源，下载和摘要由同一发布方提供，校验不能替代发布账号安全和代码审查。支持 `v主版本.次版本.修订号`，例如 `v2.0.1`。运行包压缩后最大 32 MiB，单个面板程序最大 32 MiB，解压文件总量最大 56 MiB。

**后续兼容性**　网页更新适合只需替换面板可执行文件的版本。需继续支持已有命令行参数、HTTPS 登录、版本状态接口、已有数据格式和更新记录。不要在启动探测之前执行不可逆的数据迁移。若新版本修改 systemd、启动器或系统依赖，需另行提供终端迁移步骤。发布到其他仓库时，同步修改安装脚本与面板更新源。

[首页](../README.md) · [部署说明](CONNECT.md)
