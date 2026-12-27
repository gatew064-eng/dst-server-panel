<h1 align="center">营火 · Campfire</h1>

<p align="center">
  <strong>饥荒联机版专用服务器管理面板</strong><br>
  一行命令部署到 Ubuntu。在电脑或手机上管理地面、洞穴、模组与存档。
</p>

<p align="center">
  <a href="#快速安装"><strong>快速安装</strong></a>　·　
  <a href="#第一次开服">开服指南</a>　·　
  <a href="docs/LOW_SPEC.md">双核主机指南</a>　·　
  <a href="#面板预览">面板预览</a>　·　
  <a href="#更新与回退">已有面板升级</a>　·　
  <a href="https://github.com/gatew064-eng/dst-server-panel/releases/latest">下载正式版</a>
</p>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/night-24.webp">
  <img src="docs/overview-24.webp" width="100%" alt="营火 2.4 运行概览。地面、洞穴、在线玩家、主线程和内存同屏显示，使用模拟数据。">
</picture>

<p align="center">
  <sub>营火 2.4 · 演示房间「松林湖畔」 · 图中玩家与性能数据均为模拟</sub>
</p>

## 2.4　从湖畔营地到地下洞穴

**朋友说游戏卡了，先打开「运行概览」。** 看看几个人在地面、几个人在洞穴，哪个世界的主线程最忙。往下滚动，就能对照两个世界的长帧和玩家延迟。没有读数的项目会留空，等下一次有效采样。

| 你想做什么 | 在哪操作 |
| --- | --- |
| 检查两个世界 | 首页分别显示地面与洞穴的天数、季节、端口、启用模组数和引擎状态。点「引擎详情」查看加载回执。 |
| 找到改过的模组参数 | 打开「模组管理 → 配置」，点「仅看已设置」。可同时筛选分组和关键词。模组排序只改变面板显示顺序。 |
| 快速去某个页面 | 点击顶栏放大镜，或按 `Ctrl K` / `⌘ K`。输入「端口」「备份」或「mod」，再按回车。手机底栏可以直接切换常用页面。 |
| 查看长期表现 | 在「运行质量」查看长帧、延迟、优化前后对比和各季采样。对照需要两组可比的有效游玩样本。[如何读懂数据](docs/LOW_SPEC.md) |

**面板 v2.4.0 沿用营火版引擎 v2.3.0 和上游 StarveJIT v1.2.12。** 从 2.3 更新时保留原来的引擎选择和房间设置，无需重新下载游戏。此版改进管理界面，未增加游戏性能实测。低频双核 4 GiB 云主机上的四人双世界长档仍需实际验证。

[查看登录页](docs/login-24.webp)　·　[手机预览](docs/mobile-24.webp)　·　[引擎实测](docs/ENGINE.md)　·　[更新记录](docs/UPDATES.md)

## 快速安装

在 **Ubuntu x86-64 云服务器** 的终端执行。需要 systemd、curl、CA 证书和 root 或 sudo 权限。本地电脑和手机只需浏览器。

**GitHub 直连**　获取最新正式版，运行包下载失败时自动换源。

```bash
curl -fsSL https://github.com/gatew064-eng/dst-server-panel/releases/latest/download/install.sh | bash
```

**镜像加速**　访问 GitHub 困难时，改用这条命令安装 v2.4.0。

```bash
curl -fsSL https://cdn.jsdelivr.net/gh/gatew064-eng/dst-server-panel@v2.4.0/install.sh | bash -s -- --mirror https://gh-proxy.com
```

两条命令任选其一。加速版通过 jsDelivr 获取脚本，优先从 gh-proxy.com 下载运行包。安装器会核对文件大小和 SHA-256。只使用你信任的脚本来源。

[自定义镜像与排错](docs/CONNECT.md)　·　[查看安装脚本](https://github.com/gatew064-eng/dst-server-panel/blob/main/install.sh)　·　[已有面板如何升级](#更新与回退)

## 第一次开服

| 步骤 | 操作 |
| --- | --- |
| **01　登录面板** | 安装结束后，终端会显示 HTTPS 地址、证书指纹和管理员密钥。建议只向自己的公网 IP 放行 TCP `17371`。打开地址，核对自签名证书指纹后登录。 |
| **02　安装专服** | 进入「更新中心 → 饥荒联机版专用服务器」，点击「一键安装」。SteamCMD 默认使用多源加速，线路不稳定可选择「兼容模式」。建议为游戏、模组和备份预留至少 10 GiB 磁盘空间。 |
| **03　开放房间** | 在「房间设置 → 网络与权限」填入 [Klei 服务器令牌](https://accounts.klei.com/account/game/servers?game=DontStarveTogether)，关闭「离线模式」。公开房间还需关闭「仅局域网」。按实际设置放行游戏 UDP 端口，首个房间默认地面 `11015`、洞穴 `11016`。 |
| **04　启动世界** | 在「StarveJIT 引擎」确认已选择 StarveJIT 并保存，回到「运行概览」点击「启动房间」。朋友在游戏内加入房间，管理员密钥只留给服主。 |

忘了地址或密钥，可以在服务器终端运行 `sudo campfire address` 或 `sudo campfire key`。使用弹性 IP、NAT 或自有域名时，请看[地址与证书设置](docs/CONNECT.md)。

### 在云服务器上使用

| 常见情况 | 建议操作 |
| --- | --- |
| 下载专服慢 | 在「更新中心」选「多源加速」。下载、校验和写盘各有进度，观察「下载专服」阶段的速率。[查看下载设置](docs/updates-24.webp) |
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
| 面板 2.4.0 | 离线构建并检查 Ubuntu x86-64 程序，浏览器使用模拟数据验证桌面与手机界面、只读权限和草稿保护。 |
| 营火 2.3.0 | 本地 Ubuntu 24.04，2 核 4 GiB。官方专服 768999 离线双世界、六个模组，分别检查实际加载库、JIT 回执、读档与保存。详见[测量记录](docs/ENGINE.md)。 |
| Ubuntu 24.04.3 LTS · x86-64 | 1.x 曾在本地 2 核、4 GiB 虚拟机完成专服安装、面板升级、离线双世界启动、引擎加载、读档和保存。 |
| Ubuntu 22.04 LTS · x86-64 | 按系统依赖判断可用，本次未上机验证。新部署建议选 24.04 LTS。 |
| 公网多人联机 | 原版客户端加入、玩家往返洞穴、断线重连及四人长期游玩尚未在这套环境实测。 |

[查看验证记录](docs/VALIDATION.md)　·　[查看早期版本的引擎实机截图](docs/engine.png)

## 面板预览

以下为 v2.4.0 网页在浏览器中的截图。演示房间、玩家、模组参数和监控数据用于展示界面。实际可用的模组选项以工坊条目和服务器解析结果为准。

<p align="center">
  <a href="docs/night-24.webp"><img width="75%" src="docs/night-24.webp" alt="深色主题的桌面概览"></a>
  <a href="docs/mobile-24.webp"><img width="21.25%" src="docs/mobile-24.webp" alt="手机概览和底部导航"></a>
</p>

### 模组管理

按启用状态、待处理项目、名称或工坊文件大小整理清单。尝试更改参数时，先应用到草稿，检查后保存。文件大小和游戏运行时的内存占用是不同的指标。

![我的模组和双世界启用状态](docs/mods-24.webp)

<details>
<summary><strong>查看大型模组配置</strong>　按关键词、分组和已设置的参数筛选</summary>

![只查看已有自定义值的模组选项](docs/options-24.webp)

仅展示能识别的配置项。依赖游戏环境的选项可能需要手动配置。[了解动态选项和高级编辑](docs/OPERATIONS.md)

</details>

<details>
<summary><strong>查看完整首页</strong>　长帧、在线玩家延迟与长期趋势</summary>

![运行质量与历史趋势示例，全部为模拟数据](docs/performance-24.webp)

</details>

[登录](docs/login-24.webp) · [世界设置](docs/world-24.webp) · [引擎选择](docs/engine-24.webp) · [更新中心](docs/updates-24.webp) · [操作手册](docs/OPERATIONS.md)

## 更新与回退

**v1.4.0 及以上托管版**　保存世界、停止所有房间并备份，等维护任务结束后，在「更新中心 → 营火管理面板」点击「一键更新」。网页会自动重连。如果新版无法通过原密钥登录、房间读取和版本检查，服务会自动回退。成功后也可以在同一位置恢复上个面板版本。

**需要新版终端工具或旧面板无法访问 GitHub**　网页更新仅替换程序。要一并安装 v2.4.0 的证书、诊断和服务管理工具，先保存世界、停止全部房间并备份，等待下载结束或取消任务，再在已托管的服务器上执行下面一条命令。

```bash
curl -fsSL https://cdn.jsdelivr.net/gh/gatew064-eng/dst-server-panel@v2.4.0/install.sh | bash -s -- --mirror https://gh-proxy.com --upgrade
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
