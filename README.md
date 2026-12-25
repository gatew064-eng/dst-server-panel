# 营火 Campfire

**《饥荒联机版》专用服务器管理面板** · Ubuntu x86-64 · Rust / WebAssembly · MIT

在云服务器执行一行命令，就能用电脑或手机浏览器管理房间、地面与洞穴、创意工坊模组和 StarveJIT。关闭 SSH 后，面板与游戏继续运行。无需下载桌面客户端，也无需在服务器上安装 Rust、Node.js 或数据库。

[下载正式版](https://github.com/gatew064-eng/dst-server-panel/releases/latest) · [安装与排错](docs/CONNECT.md) · [面板使用手册](docs/OPERATIONS.md) · [版本更新与回退](docs/UPDATES.md) · [源码编译](https://github.com/gatew064-eng/dst-server-panel/blob/main/console/README.md) · [参考项目与致谢](#参考项目与致谢)

## 第一次安装

在 **Ubuntu 云服务器终端** 执行以下命令。支持 root 或具备 sudo 权限的账号，需要 systemd、curl 和 CA 证书。

```bash
curl -fsSL https://github.com/gatew064-eng/dst-server-panel/releases/latest/download/install.sh | bash
```

1. 等待安装器校验运行包、准备依赖并启动后台服务。终端会显示 **HTTPS 访问地址、证书指纹和首次登录密钥**。以后可用 `sudo campfire address` 和 `sudo campfire key` 再次查看。
2. 在云安全组和已启用的主机防火墙中放行 **TCP 17371**，建议只允许管理员的公网 IP。用浏览器打开终端打印的地址。默认使用自签名证书，首次登录前请核对 SHA-256 指纹。
3. 进入「更新中心 → 饥荒联机版专用服务器」，点击「一键安装」。游戏本体由 SteamCMD 单独下载。建议为专服、模组和备份预留至少 10 GiB 可用磁盘。
4. 在「房间设置」中填写 Klei 服务器令牌，关闭离线模式。公开房间还需关闭「仅局域网」。按房间设置放行游戏 UDP 端口，首个房间默认地面 11015、洞穴 11016。到「运行概览」启动房间。

使用弹性 IP、NAT 或自有域名时，可[指定访问地址和 HTTPS 证书](docs/CONNECT.md)。[查看安装脚本](https://github.com/gatew064-eng/dst-server-panel/blob/main/install.sh)。

## 更新营火面板

### 已经安装 v1.4.0 或更高版本

使用管理员密钥登录，在 **更新中心 → 营火管理面板** 点击 **一键更新**。可以先点「检查更新」查看版本和下载大小。检查时允许房间运行，切换版本前请保存世界、停止所有房间并保存其他标签页的草稿。

面板从本项目的 GitHub 正式版获取 Linux 运行包，校验后只提取面板程序。服务会短暂重启，网页自动重连。新版必须通过原管理员密钥登录、房间读取和版本检查，否则自动恢复上一版。成功更新后也可在同一位置手动恢复上一个面板版本。

**更新会保留地面与洞穴存档、模组及参数、房间配置、备份、管理员与成员密钥、访问地址和证书。** 游戏专服、工坊模组和已安装的 StarveJIT 引擎各自独立更新。

### 从 v1.3.0 升级

v1.3.0 还没有面板更新入口。使用原一键安装命令部署的用户，先备份并停止全部房间，然后在服务器终端执行一次以下命令。升级后用原地址和密钥登录，刷新页面即可看到新入口。

```bash
sudo campfire stop && curl -fsSL https://github.com/gatew064-eng/dst-server-panel/releases/latest/download/install.sh | bash
```

如果之前使用 `./start.sh` 手动运行，请先阅读[迁移说明](docs/CONNECT.md)，避免误用新目录。

## 面板预览

![营火更新中心，顶部可检查面板版本、一键更新或恢复上版](docs/upgrade.png)

图中的 v1.3.99 是演示回退机制使用的隔离测试版本。实际按钮显示本机上一次成功运行的版本。

| 功能 | 可在浏览器完成的操作 |
| --- | --- |
| 房间与世界 | 创建、复制和导入房间，独立设置地面与洞穴，查看分片状态、CPU、内存和日志 |
| 创意工坊 | 按名称、编号或链接搜索，添加并下载模组，按分片配置，开服前同步 |
| StarveJIT | 切换官方原版和 StarveJIT，检查适配的游戏构建，查看两个分片的实际加载回执 |
| 存档与权限 | 创建和恢复备份，管理玩家名单，为成员分配特定房间的只读或运维密钥 |

![创意工坊搜索与添加模组](docs/workshop.png)

[登录界面](docs/login.png) · [已安装模组](docs/library.png) · [动态参数](docs/dynamic.png) · [列表参数](docs/lists.png) · [手机界面](docs/workshop-phone.png)

## 低配服务器的使用建议

管理面板使用预编译的 Linux 程序，网页内嵌在同一个可执行文件中。维护任务串行执行，面板仅在管理员请求时访问 GitHub 检查自身版本。面向双核、4 GiB 主机，建议先开一个含地面和洞穴的房间，再根据单核负载和内存余量逐步添加模组。实际可承载人数取决于处理器、世界规模和模组。

内置 StarveJIT v1.2.12。遇到新游戏构建尚未适配的情况，可以停服后切回官方原版。模组动态设置由隔离的 Lua 解析进程读取。依赖真实游戏运行环境的复杂选项可能需要手动配置。请只启用可信模组。

## 参考项目与致谢

感谢以下两个开源项目的作者和贡献者。它们分别为营火的服务器管理功能和游戏运行引擎提供了支持。

| 来源项目 | 营火如何使用 |
| --- | --- |
| [DMP · miracleEverywhere/dst-management-platform-api](https://github.com/miracleEverywhere/dst-management-platform-api) | 房间与分片管理、创意工坊搜索、模组配置和受限 Lua 解析流程参考了 DMP。营火用 Rust 独立实现这些管理功能，运行时无需部署 DMP 后端或数据库。 |
| [StarveJIT · f1sherb0y/StarveJIT](https://github.com/f1sherb0y/StarveJIT) | 营火内置 [StarveJIT v1.2.12 的 Linux x64 专服运行库](https://github.com/f1sherb0y/StarveJIT/releases/tag/v1.2.12) `libstarvejit.so` 和 `libstarvejit_dst.so`。这两份文件来自上游原始发行包。营火负责版本管理、游戏构建兼容性检查、启动和分片加载状态展示。 |

[查看参考代码、上游文件校验值和第三方许可证](THIRD_PARTY.md)

## 开发与许可

[编译说明](https://github.com/gatew064-eng/dst-server-panel/blob/main/console/README.md) · [发布新版](docs/UPDATES.md) · [验证记录](docs/VALIDATION.md) · [第三方来源](THIRD_PARTY.md) · [MIT 许可证](LICENSE)

营火管理器的原创代码使用 MIT 许可证。第三方内容保留各自许可证。项目不包含游戏本体、工坊模组、玩家存档或服务器令牌。
