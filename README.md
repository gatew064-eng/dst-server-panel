<h1 align="center">营火 · Campfire</h1>

<p align="center">
  <strong>饥荒联机版专用服务器管理面板</strong><br>
  v3.2.1　·　Ubuntu 一行部署　·　用电脑和手机管理地面、洞穴、模组与存档
</p>

<p align="center">
  <a href="#快速安装"><strong>快速安装</strong></a>　·　
  <a href="#第一次开服">开服指南</a>　·　
  <a href="docs/LOW_SPEC.md">双核主机指南</a>　·　
  <a href="#面板预览">面板预览</a>　·　
  <a href="#更新与回退">已有面板升级</a>　·　
  <a href="https://github.com/gatew064-eng/dst-server-panel/releases/latest">下载正式版</a>
</p>

**[营火面板 v3.2.1 正式版](https://github.com/gatew064-eng/dst-server-panel/releases/tag/v3.2.1)**　首页可查看长间隔内的主线程用时。自动分核后如果排队持续加重，面板会恢复系统调度。

> **更新面板会保留房间原来的引擎。** 想试用营火引擎 3.2.1，请先备份并停服，在「StarveJIT 引擎 → 历史版本与开发预览」选择「营火版 · 双世界优化预览」。建议正式房间先沿用稳定的原配置。[更新与回退](docs/UPDATES.md)　·　[本次实测](docs/Campfire-3.2.1-comparison.md)

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/world-night-25.webp">
  <img src="docs/world-25.webp" width="100%" alt="营火世界设置。切换地面和洞穴，直接调整世界大小、四季长度、自燃与猎犬袭击。">
</picture>

<p align="center">
  <sub>营火 2.5.1　·　世界设置使用已安装专服的原版图标　·　房间为演示数据</sub>
</p>

## 2 核 4G，地面和洞穴一起开

同一份初始存档、地面与洞穴同开，加载五个模组。相对本轮重新测量的 3.2.0，3.2.1 引擎在整段离线短测中 CPU 低 **6.87%**，集中查询阶段低 **15.96%**，查询结束时两个游戏进程合计少用 **2.06 MiB**。

| 同轮离线短测 | 地面主线程 | 洞穴主线程 | 整服 CPU | 集中查询段 CPU | 结束时合计 PSS |
| --- | ---: | ---: | ---: | ---: | ---: |
| 营火 3.2.0 | 6.06% | 6.16% | 12.86% | 13.65% | 1,236.82 MiB |
| 营火 3.2.1 | 5.78% | 5.38% | 11.97% | 11.47% | 1,234.76 MiB |

**长间隔仍有回退。** 常规阶段，至少 50 ms 的回调间隔在地面从 22 次增至 35 次，洞穴从 25 次增至 68 次。洞穴这 68 次中主线程用时都低于 8 ms，具体等待原因未确定。查询结束时 Lua 堆比旧版多 1.83 MiB。建议先用存档副本观察自己的模组组合。

本地 Ubuntu 虚拟机分配 2 vCPU、4 GiB，专服 768999，地面与洞穴各加 80 只活跃兔子，实际在线 0 人。每个版本只取一次约 47 秒的样本。100% 表示一个逻辑核。PSS 按共享页分摊，未包含系统和面板。低频云主机四人连续两个完整四季的表现及实际公网延迟尚未验证。

**预设和引擎可以分开选。** 套用「2 核 4G 预设」可同时启用双核均衡和多模组省内存，双世界按负载自动分配主线程。省内存模式在符合条件时可跨世界共享只读资源。保存并启动后，分别核对地面和洞穴的加载回执与共享状态。

[完整测量与原始数据](docs/Campfire-3.2.1-comparison.md) · [引擎选择与限制](docs/ENGINE.md) · [StarveJIT 改造记录](docs/StarveJIT-progress.md) · [HyperCore 参考范围](docs/HyperCore-query.md) · [玩家客户端怎么选](docs/Campfire-client.md)

## 按游戏里的图标设置世界

**想缩短冬天，或是关掉地面自燃？** 进入「世界设置 → 地面 → 常用」，找到「冬季长度」或「自燃」。点左右箭头逐档调整，也可以点中间的值直接选择。点卡片右上角的还原按钮，就能让这一项重新跟随预设。

| 想做什么 | 在面板里怎么操作 |
| --- | --- |
| 分开配置两个世界 | 点击「地面」或「洞穴」，按中文名或配置键搜索。两边共收录 **181 个不同配置键**。标有「仅新地图」的选项只在生成地图时使用。 |
| 核对自己改过什么 | 点「已设置」，集中查看当前世界的显式设置。保存前用「文件预览」检查导出结果。 |
| 管理一长串模组 | 通过[工坊原始封面](docs/mods-25.webp)辨认模组，在「我的模组」按状态筛选，切换卡片或列表，批量启停当前页选中的模组。点「配置 → 仅看已设置」检查自定义参数。 |
| 在手机上调服 | 滚动时可以直接切换分类，底部保留保存入口。[看世界设置](docs/mobile-world-25.webp) · [看模组清单](docs/mobile-mods-25.webp) · [看参数筛选](docs/mobile-options-25.webp) |

图标来自本机已安装的饥荒联机版专服。面板根据游戏配置键、图集和纹理名匹配，只有已登录的管理界面能向服务请求。没有安装专服或缺少原图时，仍可用文字调档。

**已有房间**　升级面板保留原配置和引擎选择。主列表提供营火版、上游 StarveJIT 和官方原版。旧版可在「历史版本与开发预览」中选择。切换时无需重装游戏。

[更新指南](docs/UPDATES.md)　·　[使用手册](docs/OPERATIONS.md)　·　[引擎实测](docs/ENGINE.md)　·　[验证记录](docs/VALIDATION.md)

## 快速安装

在 **Ubuntu x86-64 云服务器** 的终端执行。需要 systemd、curl、CA 证书和 root 或 sudo 权限。本地电脑和手机只需浏览器。

**GitHub 直连**　获取最新正式版，运行包下载失败时自动换源。

```bash
curl -fsSL https://github.com/gatew064-eng/dst-server-panel/releases/latest/download/install.sh | bash
```

**镜像加速**　访问 GitHub 困难时，改用这条命令安装 v3.2.1。

```bash
curl -fsSL https://cdn.jsdelivr.net/gh/gatew064-eng/dst-server-panel@v3.2.1/install.sh | bash -s -- --mirror https://gh-proxy.com
```

两条命令任选其一。加速版通过 jsDelivr 获取脚本，优先从 gh-proxy.com 下载运行包。安装器会核对文件大小和 SHA-256。只使用你信任的脚本来源。

[自定义镜像与排错](docs/CONNECT.md)　·　[查看安装脚本](https://github.com/gatew064-eng/dst-server-panel/blob/main/install.sh)　·　[已有面板如何升级](#更新与回退)

## 第一次开服

| 步骤 | 操作 |
| --- | --- |
| **01　登录面板** | 安装结束后，终端会显示 HTTPS 地址、证书指纹和管理员密钥。建议只向自己的公网 IP 放行 TCP `17371`。打开地址，核对自签名证书指纹后登录。 |
| **02　安装专服** | 进入「更新中心 → 饥荒联机版专用服务器」，点击「一键安装」。SteamCMD 默认使用多源加速，线路不稳定可选择「兼容模式」。建议为游戏、模组和备份预留至少 10 GiB 磁盘空间。 |
| **03　开放房间** | 在「房间设置 → 网络与权限」填入 [Klei 服务器令牌](https://accounts.klei.com/account/game/servers?game=DontStarveTogether)，关闭「离线模式」。公开房间还需关闭「仅局域网」。按实际设置放行游戏 UDP 端口，首个房间默认地面 `11015`、洞穴 `11016`。 |
| **04　启动世界** | 在「StarveJIT 引擎」选择与专服兼容的引擎并保存，回到「运行概览」点击「启动房间」。朋友在游戏内加入房间，管理员密钥只留给服主。 |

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
| 面板 3.2.1 | 旧房间引擎选择、历史库按需安装、完整性检查、Ubuntu x86-64 离线启动入口与发行包。营火引擎须单独选择，详见[双世界对照](docs/Campfire-3.2.1-comparison.md)。 |
| 营火 3.0.0 | Ubuntu x86-64 专服 768999 双世界离线运行，核对 VM 接口、脚本校验、跨进程共享和尾页恢复。其他专服构建不启用该资源压缩路径。 |
| 面板 2.5.1 | 对照本地专服核对全部 181 个世界设置键的贴图映射。核对 9 个真实工坊条目的缩略图和缺图时的文字显示。 |
| 面板 2.5.0 | 离线构建 Ubuntu x86-64 程序，验证世界设置导出、模组批量启停和只读权限。手机截图来自浏览器模拟。 |
| 面板 2.4.0 | 离线构建并检查 Ubuntu x86-64 程序，浏览器使用模拟数据验证桌面与手机界面、只读权限和草稿保护。 |
| 营火 2.3.0 | 本地 Ubuntu 24.04，2 核 4 GiB。官方专服 768999 离线双世界、六个模组，分别检查实际加载库、JIT 回执、读档与保存。详见[测量记录](docs/ENGINE.md)。 |
| Ubuntu 24.04.3 LTS · x86-64 | 1.x 曾在本地 2 核、4 GiB 虚拟机完成专服安装、面板升级、离线双世界启动、引擎加载、读档和保存。 |
| Ubuntu 22.04 LTS · x86-64 | 按系统依赖判断可用，本次未上机验证。新部署建议选 24.04 LTS。 |
| 公网多人联机 | 原版客户端加入、玩家往返洞穴、断线重连及四人长期游玩尚未在这套环境实测。 |

[查看验证记录](docs/VALIDATION.md)　·　[查看早期版本的引擎实机截图](docs/engine.png)

## 面板预览

以下截图来自 2.5.1。房间、启停状态和参数为演示数据，2.5.1 的模组卡片展示[Steam 创意工坊作者的原始封面](THIRD_PARTY.md)。点击图片可以放大。可用的模组选项取决于工坊条目和服务器解析结果。

### 随身管理

<p align="center">
  <a href="docs/mobile-world-25.webp"><img width="31%" src="docs/mobile-world-25.webp" alt="手机上的地面与洞穴设置"></a>
  <a href="docs/mobile-mods-25.webp"><img width="31%" src="docs/mobile-mods-25.webp" alt="手机上的模组清单"></a>
  <a href="docs/mobile-options-25.webp"><img width="31%" src="docs/mobile-options-25.webp" alt="手机上的自定义参数筛选"></a>
</p>

### 模组管理

**自 v2.5.1 起只显示模组自己的 Steam 封面。** 卡片、列表和[创意工坊搜索结果](docs/workshop-25.webp)均按工坊 ID 匹配。没有封面或加载失败时，直接显示名称和可点击的工坊编号。已保存的模组可在「我的模组」点击「获取工坊封面」或「刷新资料」更新公开资料。

通过地面、洞穴和客户端标签确认模组用在哪一端。按名称或文件大小排序只影响清单显示。工坊文件大小不能用来估算游戏运行时的内存。

![模组卡片、状态筛选和批量启停入口](docs/mods-25.webp)

<details>
<summary><strong>批量启停与大型模组参数</strong>　查看选中范围、分组筛选和开关</summary>

![仅变更本页勾选的模组](docs/batch-25.webp)

![模组配置和自定义值](docs/options-25.webp)

[了解动态选项和高级编辑](docs/OPERATIONS.md)

</details>

<details>
<summary><strong>地面与洞穴</strong>　查看生物分类和深色模式</summary>

![生物分类的图标和调档控件](docs/animals-25.webp)

![洞穴设置](docs/caves-25.webp)

[浅色地面](docs/world-25.webp) · [深色地面](docs/world-night-25.webp)

</details>

**沿用的 2.4 页面**　[运行概览](docs/overview-24.webp) · [深色模式](docs/night-24.webp) · [运行质量与历史趋势](docs/performance-24.webp) · [登录](docs/login-24.webp) · [引擎选择](docs/engine-24.webp) · [更新中心](docs/updates-24.webp)

## 更新与回退

**v1.4.0 及以上托管版**　保存世界、停止所有房间并备份，等维护任务结束后，在「更新中心 → 营火管理面板」点击「一键更新」。网页会自动重连。如果新版无法通过原密钥登录、房间读取和版本检查，服务会自动回退。成功后也可以在同一位置恢复上个面板版本。

**需要新版终端工具或旧面板无法访问 GitHub**　网页更新仅替换程序。要一并安装 v3.2.1 的证书、诊断和服务管理工具，先保存世界、停止全部房间并备份，等待下载结束或取消任务，再在已托管的服务器上执行下面一条命令。

```bash
curl -fsSL https://cdn.jsdelivr.net/gh/gatew064-eng/dst-server-panel@v3.2.1/install.sh | bash -s -- --mirror https://gh-proxy.com --upgrade
```

使用原地址和密钥登录。手动运行 `./start.sh` 的用户请先阅读[迁移说明](docs/CONNECT.md)。

面板更新保留存档、模组及参数、房间配置、备份、密钥和证书。游戏专服、模组和上游引擎分别更新。营火版虚拟机随面板发行。[更新与回退指南](docs/UPDATES.md)

## 低配主机建议

面板和网页打包成一个预编译程序，无需在云端安装 Rust、Node.js 或数据库。维护任务依次执行。双核 4 GiB 主机建议先开一个地面与洞穴并存的房间，再逐步添加模组，观察有玩家活动时的主线程和可用内存。能带多少人取决于处理器、世界规模和模组。

## 参考项目与致谢

感谢 DMP、StarveJIT 和 HyperCore Server 的作者与贡献者。下表列出管理功能、运行库与优化思路各自的来源。

| 来源项目 | 营火如何使用 |
| --- | --- |
| [DMP · miracleEverywhere/dst-management-platform-api](https://github.com/miracleEverywhere/dst-management-platform-api) | 房间与分片管理、创意工坊搜索、模组配置和受限 Lua 解析流程参考了 DMP。2.5 也借鉴了其[世界图标与调档](https://github.com/miracleEverywhere/dst-management-platform-web/blob/cdeb8d56dff6a661756562110552776fba34be8f/src/views/game/components/base/levelDataSetting.vue)和[模组管理](https://github.com/miracleEverywhere/dst-management-platform-web/blob/cdeb8d56dff6a661756562110552776fba34be8f/src/views/game/components/mod/modTable.vue)的交互。营火用 Rust 独立实现这些管理功能，运行时无需部署 DMP 后端或数据库。 |
| [StarveJIT · f1sherb0y/StarveJIT](https://github.com/f1sherb0y/StarveJIT) | 营火内置 [StarveJIT v1.2.12 的 Linux x64 专服运行库](https://github.com/f1sherb0y/StarveJIT/releases/tag/v1.2.12) `libstarvejit.so` 和 `libstarvejit_dst.so`。上游版原样保留两份文件。营火 3.0.0 及更早版本复用上游加载器，3.1 系列从同一份固定源码重建配套的加载器与虚拟机，加入 Rust 查询、实体更新和可选的只读资源共享。 |
| [HyperCore Server · wangxu1428](https://github.com/wangxu1428/DST-HyperSmooth-240FPS/releases/tag/server-v2.0.0-beta1) | 参考其公开的候选预筛和空间查询思路，在营火的 Linux 引擎中独立实现。未打包 HyperCore 二进制。[具体范围与限制](docs/HyperCore-query.md) |

[查看参考代码、上游文件校验值和第三方许可证](THIRD_PARTY.md)

## 开发与许可

[编译说明](https://github.com/gatew064-eng/dst-server-panel/blob/main/console/README.md) · [发布新版](docs/UPDATES.md) · [验证记录](docs/VALIDATION.md) · [第三方来源](THIRD_PARTY.md) · [MIT 许可证](LICENSE)

营火管理器的原创代码使用 MIT 许可证。第三方内容保留各自许可证。项目不包含游戏本体、工坊模组、玩家存档或服务器令牌。
