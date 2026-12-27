<p align="center">
  <img src="docs/campfire.png" width="100%" alt="营火 Campfire · 饥荒联机版专用服务器管理面板">
</p>

<h3 align="center">营火 2.3　·　点起营火，等朋友们回来过冬。</h3>

<p align="center">
  一行命令部署到 Ubuntu，在浏览器里管理地面、洞穴、创意工坊和存档。<br>
  Rust 面板，三种引擎选择。关掉电脑，朋友们也能继续冒险。
</p>

<p align="center">
  <a href="#快速安装"><strong>快速安装</strong></a>　·　
  <a href="#第一次开服">开服指南</a>　·　
  <a href="docs/LOW_SPEC.md">双核主机指南</a>　·　
  <a href="#联机与兼容性">联机兼容性</a>　·　
  <a href="#面板预览">面板预览</a>　·　
  <a href="https://github.com/gatew064-eng/dst-server-panel/releases/latest">下载正式版</a>
</p>

## 2.3　两个世界，留更多内存给冒险

**三个人在地面守家，一个人下洞探路。** 地面和洞穴各跑一份脚本，两个世界都要为大型模组腾出空间。2.3 修复了部分空闲内存无法再次利用的问题，让 JIT 在用到原生函数时才申请相应缓存。首页现在能直接对照升级前后的表现。

> **升级保留原来的引擎选择。** 已选营火版的房间下次启动使用 2.3.0。上游 StarveJIT 和官方原版房间均保留原来的运行方式。

| 想做什么 | 在哪操作 |
| --- | --- |
| 试用新引擎 | 保存世界、备份并停服。打开「StarveJIT 引擎」，选择 **StarveJIT · 营火版**，保存并启动。首页显示「2 / 2 个分片已确认营火版 2.3.0 JIT」后，两个世界均已核对。 |
| 同时优化 CPU 和内存 | 停服后打开「StarveJIT 引擎 → 套用 2 核 4G 预设」，再「保存并启动」。双世界预设会同时打开双核均衡、多模组省内存和自动分配。 |
| 看升级前后差多少 | 保持游戏、模组、资源策略与地面洞穴人数分布一致。两边各累计 60 秒有效游玩样本后，打开「运行概览 → 运行质量 → 优化前后对比」。2.2 的 CPU、内存和延迟数据可沿用，长帧从 2.3 起重新统计。 |
| 追踪一个长档 | 打开「运行概览 → 运行质量」。地面和洞穴分别显示长帧，四人时长和各季采样天数单独统计。关掉浏览器，服务器继续记录。 |

**双世界已在 Ubuntu 24.04 的 2 核 4 GiB 本地虚拟机中运行。** 6 个模组、空服不暂停，约 20 秒的对照中，两个游戏进程合计 PSS 比 2.2 少了 9.13 MiB。四人在低频云主机上流畅玩满两个完整四季仍是目标，尚无全程实测。

[引擎改动与实测](docs/ENGINE.md)　·　[双核主机实用指南](docs/LOW_SPEC.md)　·　[查看已验证范围](docs/VALIDATION.md)　·　[更新与回退](#更新与回退)

## 快速安装

在 **Ubuntu x86-64 云服务器** 的终端执行。需要 systemd、curl、CA 证书和 root 或 sudo 权限。本地电脑和手机只需浏览器。

**GitHub 直连**　获取最新正式版，运行包下载失败时自动换源。

```bash
curl -fsSL https://github.com/gatew064-eng/dst-server-panel/releases/latest/download/install.sh | bash
```

**镜像加速**　访问 GitHub 困难时，改用这条命令安装 v2.3.0。

```bash
curl -fsSL https://cdn.jsdelivr.net/gh/gatew064-eng/dst-server-panel@v2.3.0/install.sh | bash -s -- --mirror https://gh-proxy.com
```

两条命令任选其一。加速版通过 jsDelivr 获取脚本，优先从 gh-proxy.com 下载运行包。安装器会核对文件大小和 SHA-256。只使用你信任的脚本来源。

[自定义镜像与排错](docs/CONNECT.md)　·　[查看安装脚本](https://github.com/gatew064-eng/dst-server-panel/blob/main/install.sh)　·　[已有面板如何升级](#更新与回退)

## 第一次开服

| 步骤 | 操作 |
| --- | --- |
| **01　登录面板** | 安装结束后，终端会显示 HTTPS 地址、证书指纹和管理员密钥。建议只向自己的公网 IP 放行 TCP `17371`。打开地址，核对自签名证书指纹后登录。 |
| **02　安装专服** | 打开「更新中心 → 饥荒联机版专用服务器」，点击「一键安装」。SteamCMD 默认使用多源加速，线路不稳定可选择「兼容模式」。建议为游戏、模组和备份预留至少 10 GiB 磁盘空间。 |
| **03　开放房间** | 在「房间设置 → 网络与权限」填入 [Klei 服务器令牌](https://accounts.klei.com/account/game/servers?game=DontStarveTogether)，关闭「离线模式」。公开房间还需关闭「仅局域网」。按实际设置放行游戏 UDP 端口，首个房间默认地面 `11015`、洞穴 `11016`。 |
| **04　启动世界** | 在「StarveJIT 引擎」确认已选择 StarveJIT 并保存，回到「运行概览」点击「启动房间」。朋友在游戏内加入房间，管理员密钥只留给服主。 |

忘了地址或密钥，可以在服务器终端运行 `sudo campfire address` 或 `sudo campfire key`。使用弹性 IP、NAT 或自有域名时，请看[地址与证书设置](docs/CONNECT.md)。

### 在云服务器上使用

| 常见情况 | 建议操作 |
| --- | --- |
| 下载专服慢 | 在「更新中心」选「多源加速」。下载、校验和写盘各有进度，观察「下载专服」阶段的速率。[查看下载设置](docs/steam-download.png) |
| 浏览器提示不安全 | 默认是自签名证书。公网 IPv4 或域名可运行 `sudo campfire https` 申请受信证书。先阅读[证书条件](docs/CONNECT.md)。 |
| 关闭远程终端后打不开 | 运行 `sudo campfire doctor` 检查服务、监听端口和本机 HTTPS。若服务已停止或未自启，可运行 `sudo campfire repair`。 |

## 联机与兼容性

### 朋友需要安装 StarveJIT 吗？

**通常可以用原版客户端加入。** 营火只给云端的地面和洞穴进程加载 StarveJIT。根据[上游联机说明](https://github.com/f1sherb0y/StarveJIT/blob/v1.2.12/README.md#兼容性)和[伴生模组声明](https://github.com/f1sherb0y/StarveJIT/blob/v1.2.12/workshop/modinfo.lua#L38-L39)，队友无需订阅它。客户端和专服仍须使用相同的**游戏版本**，房间要求所有人安装的模组也要同步。

### 怎么确认引擎已启用？

在「运行概览 → 引擎详情」分别查看地面和洞穴。上游版需要收到当前分片的加载回执。营火版还要核对该进程实际映射的加载器和虚拟机，两项都通过才显示 **营火版 JIT 已开启**。单世界只需确认地面。安装成功和游戏就绪都不能单独证明 JIT 已启用。

营火版基于 StarveJIT v1.2.12，随面板更新。专服刚更新时，若营火版提示不兼容，可在「更新中心」查找匹配的上游版，或停服切回「官方原版」。

| 环境 | 当前验证范围 |
| --- | --- |
| 营火 2.3.0 | 本地 Ubuntu 24.04，2 核 4 GiB。官方专服 768999 离线双世界、六个模组，分别检查实际加载库、JIT 回执、读档与保存。详见[测量记录](docs/ENGINE.md)。 |
| Ubuntu 24.04.3 LTS · x86-64 | 1.x 曾在本地 2 核、4 GiB 虚拟机完成专服安装、面板升级、离线双世界启动、引擎加载、读档和保存。 |
| Ubuntu 22.04 LTS · x86-64 | 按系统依赖判断可用，本次未上机验证。新部署建议选 24.04 LTS。 |
| 公网多人联机 | 原版客户端加入、玩家往返洞穴、断线重连及四人长期游玩尚未在这套环境实测。 |

[查看验证记录](docs/VALIDATION.md)　·　[查看引擎实机截图](docs/engine.png)

## 面板预览

**地面与洞穴，一屏看清。** 分别查看两个世界的主线程占用、内存、游戏天数和引擎状态。下图是 v1.4.1 离线空房的实机画面，资源数字仅代表截图当时的状态。

![营火运行概览，地面和洞穴均已加载 StarveJIT](docs/running.png)

<details>
<summary><strong>创意工坊</strong>　搜索、下载和配置模组</summary>

按名称、编号或链接搜索，添加后可按分片启用，开服前同步。模组的动态选项由隔离的 Lua 进程读取，依赖游戏环境的复杂选项可能需要手动配置。请只启用可信模组。

![在创意工坊搜索和添加模组](docs/workshop.png)

[已安装模组](docs/library.png) · [动态参数](docs/dynamic.png) · [列表参数](docs/lists.png) · [手机界面](docs/workshop-phone.png)

</details>

<details>
<summary><strong>房间与备份</strong>　管理多个世界，给朋友分配权限</summary>

可以创建、复制或导入房间，独立设置地面与洞穴，备份和恢复世界。需要朋友协助管理时，可以给成员分配指定房间的只读或运维密钥。

[登录界面](docs/login.png) · [面板使用手册](docs/OPERATIONS.md)

</details>

## 更新与回退

**v1.4.0 及以上托管版**　保存世界并停止所有房间，在「更新中心 → 营火管理面板」点击「一键更新」。网页会自动重连。如果新版无法通过原密钥登录、房间读取和版本检查，服务会自动回退。成功后也可以在同一位置恢复上个面板版本。

**需要新版终端工具或旧面板无法访问 GitHub**　网页更新仅替换程序。要一并安装 v2.3.0 的证书、诊断和服务管理工具，先保存、备份并停止全部房间，等待下载结束或取消任务，再在已托管的服务器上执行下面一条命令。

```bash
curl -fsSL https://cdn.jsdelivr.net/gh/gatew064-eng/dst-server-panel@v2.3.0/install.sh | bash -s -- --mirror https://gh-proxy.com --upgrade
```

使用原地址和密钥登录。手动运行 `./start.sh` 的用户请先阅读[迁移说明](docs/CONNECT.md)。

面板更新保留存档、模组及参数、房间配置、备份、密钥和证书。游戏专服、模组和上游引擎分别更新。营火版虚拟机随面板发行。[更新与回退指南](docs/UPDATES.md)

## 低配主机建议

面板和网页打包成一个预编译程序，无需在云端安装 Rust、Node.js 或数据库。维护任务依次执行。双核 4 GiB 主机建议先开一个地面与洞穴并存的房间，再逐步添加模组，观察有玩家活动时的主线程和可用内存。能带多少人取决于处理器、世界规模和模组。

## 参考项目与致谢

感谢以下两个开源项目的作者和贡献者。它们分别为营火的服务器管理功能和游戏运行引擎提供了支持。

| 来源项目 | 营火如何使用 |
| --- | --- |
| [DMP · miracleEverywhere/dst-management-platform-api](https://github.com/miracleEverywhere/dst-management-platform-api) | 房间与分片管理、创意工坊搜索、模组配置和受限 Lua 解析流程参考了 DMP。营火用 Rust 独立实现这些管理功能，运行时无需部署 DMP 后端或数据库。 |
| [StarveJIT · f1sherb0y/StarveJIT](https://github.com/f1sherb0y/StarveJIT) | 营火内置 [StarveJIT v1.2.12 的 Linux x64 专服运行库](https://github.com/f1sherb0y/StarveJIT/releases/tag/v1.2.12) `libstarvejit.so` 和 `libstarvejit_dst.so`。上游版原样保留两份文件。营火版复用上游加载器，单独从源码编译修改过的虚拟机，加入 Rust 回收和数组扫描代码。 |

[查看参考代码、上游文件校验值和第三方许可证](THIRD_PARTY.md)

## 开发与许可

[编译说明](https://github.com/gatew064-eng/dst-server-panel/blob/main/console/README.md) · [发布新版](docs/UPDATES.md) · [验证记录](docs/VALIDATION.md) · [第三方来源](THIRD_PARTY.md) · [MIT 许可证](LICENSE)

营火管理器的原创代码使用 MIT 许可证。第三方内容保留各自许可证。项目不包含游戏本体、工坊模组、玩家存档或服务器令牌。
