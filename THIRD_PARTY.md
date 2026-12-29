# 第三方来源与文件校验

营火管理台通过独立进程运行用户已安装的官方专服。源码包与运行包均不包括 Klei 专服、Steam、玩家存档、工坊文件或 Ubuntu 虚拟机。房间、分片、模组、备份等管理流程参考 [DMP](https://github.com/miracleEverywhere/dst-management-platform-api)。运行时无需部署 DMP 后端或连接其数据库。

[HyperCore Server 公开说明](https://github.com/wangxu1428/DST-HyperSmooth-240FPS/releases/tag/server-v2.0.0-beta1)提供了候选预筛与空间查询的设计参考。相关代码在营火中独立实现，发行包未包含 HyperCore 二进制。[参考范围和验证记录](docs/HyperCore-query.md)。

[营火 3.2.1](engines/Campfire-3.2.1/README.md) 继续基于 StarveJIT v1.2.12 的同一固定提交。虚拟机、加载器和可选资源库均有改动，沿用下列上游许可与署名。[完整补丁](engines/Campfire-3.2.1/engine.patch) · [运行库摘要](docs/Campfire-3.2.1-libraries.json)。

[营火 3.2.0](engines/Campfire-3.2.0/README.md) 及 3.1.6 至 3.1.12 历史预览均基于同一 [StarveJIT 固定提交](https://github.com/f1sherb0y/StarveJIT/tree/b238f7c615f1eea7d01355f233d0e7856ce90f18)。相关授权与 3.1.5 一致，保留原资源库。[3.2.0 完整补丁](engines/Campfire-3.2.0/engine.patch) · [运行库摘要](docs/Campfire-3.2.0-libraries.json)。参见[增量查询预览](docs/Campfire-3.1.6.md)、[主循环预览](docs/Campfire-3.1.7.md)、[AI 调度预览](docs/Campfire-3.1.8.md)、[范围查询预览](docs/Campfire-3.1.9.md)、[行为树与唤醒预览](docs/Campfire-3.1.10.md)、[临时内存与回收预览](docs/Campfire-3.1.11.md)和[行为树 JIT 与内存预览](docs/Campfire-3.1.12.md)。

## 云端管理入口

- 云端 HTTPS 由 [tokio-rustls](https://github.com/rustls/tokio-rustls)、[rustls](https://github.com/rustls/rustls)、[ring](https://github.com/briansmith/ring) 和 [hyper](https://github.com/hyperium/hyper) 提供。操作系统的 OpenSSL 命令行用于安装期间的证书生成与检查。
- 一行安装使用 [GitHub Releases 的稳定附件地址](https://docs.github.com/en/repositories/releasing-projects-on-github/linking-to-releases)。发布的安装脚本包含配套 Linux 运行包的 SHA-256。脚本不会把管理员密钥写入浏览器地址。

## 模组解析和远程连接

- 2.5.1 的模组管理截图来自营火面板，房间和操作状态为演示数据。缩略图取自 Steam 创意工坊各条目，权利归原作者或相应权利人所有。运行时由浏览器向 Steam 请求，安装包没有单独内置模组封面库。
  - [Cherry Forest](https://steamcommunity.com/sharedfiles/filedetails/?id=1289779251) · [Epic Healthbar](https://steamcommunity.com/sharedfiles/filedetails/?id=1185229307) · [Global Positions](https://steamcommunity.com/sharedfiles/filedetails/?id=378160973)
  - [Smart Minisign](https://steamcommunity.com/sharedfiles/filedetails/?id=1595631294) · [Extra Equip Slots](https://steamcommunity.com/sharedfiles/filedetails/?id=375850593) · [Wormhole Marks](https://steamcommunity.com/sharedfiles/filedetails/?id=362175979)
  - [Show Me](https://steamcommunity.com/sharedfiles/filedetails/?id=666155465) · [Craft Pot](https://steamcommunity.com/sharedfiles/filedetails/?id=727774324) · [No Thermal Stone Durability](https://steamcommunity.com/sharedfiles/filedetails/?id=466732225)
- 界面交互参考 DMP 前端的[世界配置](https://github.com/miracleEverywhere/dst-management-platform-web/blob/cdeb8d56dff6a661756562110552776fba34be8f/src/views/game/components/base/levelDataSetting.vue)和[模组清单](https://github.com/miracleEverywhere/dst-management-platform-web/blob/cdeb8d56dff6a661756562110552776fba34be8f/src/views/game/components/mod/modTable.vue)。营火的分类、图标调档与批量操作由 Rust 实现。世界设置按照游戏 `map/customize.lua` 里的选项及图集关系匹配。界面中的原版世界图标来自用户已安装的 Don’t Starve Together 专服，相关美术权利归 Klei Entertainment 及相应权利人所有。仓库和安装包展示面板截图，未附带游戏图集、独立贴图库或 DMP 的图标文件。
- 管理功能参考 DMP 的[工坊搜索](https://github.com/miracleEverywhere/dst-management-platform-api/blob/master/service/mod/steam.go)、[配置管理](https://github.com/miracleEverywhere/dst-management-platform-api/blob/master/service/mod/config.go)和[受限 Lua 环境](https://github.com/miracleEverywhere/dst-management-platform-api/blob/master/utils/safeLua.go)。营火未打包 DMP 服务、密钥或数据库。独立实现的关键词搜索读取 [Steam 公开工坊](https://steamcommunity.com/workshop/browse/?appid=322330) 返回的结构化数据。
- [mlua](https://github.com/mlua-rs/mlua) 及其原生绑定使用 MIT 许可。通过 lua-src 构建的 [Lua 5.1](https://www.lua.org/manual/5.1/) 用于选项解析子进程。[Lua 5.1 许可文件](licenses/Lua-5.1.txt)。与游戏使用的 StarveJIT 分别运行。
- 连接器调用用户操作系统的 [OpenSSH 客户端](https://man.openbsd.org/ssh.1) 和 [SCP](https://man.openbsd.org/scp.1)，没有随包分发 OpenSSH。

## SteamCMD 与创意工坊

通过 [Valve SteamCMD](https://developer.valvesoftware.com/wiki/SteamCMD) 匿名安装专服并下载公开工坊内容。管理器内没有打包 SteamCMD。若系统中没有现成安装，首次使用会从 [Valve CDN](https://steamcdn-a.akamaihd.net/client/installer/steamcmd_linux.tar.gz) 获取 Linux 引导包并核对 SHA-256 `cebf0046bfd08cf45da6bc094ae47aa39ebf4155e5ede41373b579b8f1071e7c`。如上游更换文件，请使用已安装的系统 SteamCMD，或在核对新版发行文件后更新引导包摘要。

已保存模组的资料来自 Steam Web API 的 GetPublishedFileDetails。文档截图展示的工坊条目、名称和预览图属于各自作者。发布包不附带模组本体。查询正式版和安装新引擎通过 GitHub 的 [Releases API](https://docs.github.com/en/rest/releases/releases) 进行。核验依据来自同一上游发布者，不提供独立的代码审计或签名保证。

## StarveJIT

[StarveJIT v1.2.12 发布页](https://github.com/f1sherb0y/StarveJIT/releases/tag/v1.2.12) · [Linux x64 专服原始压缩包](https://github.com/f1sherb0y/StarveJIT/releases/download/v1.2.12/StarveJIT-v1.2.12-linux-x64-dst-server.tar.gz) · [固定版本构建记录](https://github.com/f1sherb0y/StarveJIT/tree/b238f7c615f1eea7d01355f233d0e7856ce90f18/dst/builds)

| 来自上游的文件 | SHA-256 |
| --- | --- |
| `StarveJIT-v1.2.12-linux-x64-dst-server.tar.gz` | `a1792d5f04b75e71b0743bff17fcf0249a06435ed721c1a07b729c1770384eb1` |
| `libstarvejit_dst.so` | `5ada05bcfd600f9ff64aebcd2b855aed9dfc9c4d818211e38ee54e983c617d5d` |
| `libstarvejit.so` | `01439c681057ec14fc88498c799775e8101d1ad031c0f1027b6d813129ed698d` |

上游版内嵌的两个动态库来自上述压缩包，未修改二进制。无须运行上游安装脚本。两种 StarveJIT 运行方式都显式设置 `STARVEJIT_REPORTS=0`。

### 营火版的修改

营火版 3.0.0 和更早版本复用上表的原始 `libstarvejit_dst.so`。独立的 `libstarvejit.so` 由营火项目从 [StarveJIT 的固定提交](https://github.com/f1sherb0y/StarveJIT/tree/b238f7c615f1eea7d01355f233d0e7856ce90f18/vm) 修改并编译，加入 Rust 辅助函数，调整字段查询、方法 JIT、回收与内存分配。该变体由营火项目独立发布和维护。

- 营火 3.1.0、3.1.1、3.1.2、3.1.3、3.1.4 和 3.1.5 预览引擎从同一提交重新构建 Linux 加载器和虚拟机，包含营火的 Rust 实现。资源库在六版中相同。各版本目录内的 `engine.patch` 记录相对于上游的完整变动，沿用 StarveJIT、LuaJIT 和资源库的授权声明。[3.1.0 与 3.1.1 运行库 SHA-256](docs/Campfire-3.1.0-libraries.json) · [3.1.2 运行库 SHA-256](docs/Campfire-3.1.2-libraries.json) · [3.1.3 运行库 SHA-256](docs/Campfire-3.1.3-libraries.json) · [3.1.4 运行库 SHA-256](docs/Campfire-3.1.4-libraries.json) · [3.1.5 运行库 SHA-256](docs/Campfire-3.1.5-libraries.json)。
- [HyperCore Server](https://steamcommunity.com/sharedfiles/filedetails/?id=3843479810) 仅作为性能设计参考。未包含作者的二进制、模组、源代码或素材。
- 低配优化版 v3.0.0 的 `libstarvejit.so` 共 1,766,552 字节，SHA-256 为 `5b431eaebd2ceb21e9520adf185caa98710724e588a90d42afd00afc83ddee8d`。对应的 `libcamp_resources.so` 共 36,272 字节，SHA-256 为 `a8ad2bcee0efbc71df040a6e3a5553839fca90cf454b5dce5af668c2135222fc`。[补丁与 Rust 源码](https://github.com/gatew064-eng/dst-server-panel/tree/v3.0.0/engines/Campfire-3.0.0)。
- 资源库通过系统的 `liblz4.so.1` 动态调用 [LZ4](https://github.com/lz4/lz4)。发行包未包含该系统库。
- 性能版 v2.6.7 的 `libstarvejit.so` 共 1,728,864 字节，SHA-256 为 `b2898bd2f0d4dbb4eeb347b60195817ee133dece15475ad0386b6c394a3453ea`。[补丁与 Rust 源码](https://github.com/gatew064-eng/dst-server-panel/tree/v3.0.0/engines/Campfire-2.6.7)。
- 经典版 v2.3.0 虚拟机共 1,643,088 字节，SHA-256 为 `2aa93107393d7f0cc3121230289befff6e64d3dc45401ba698ed0e46a973f2ab`。
- [源码补丁、Rust 实现和构建步骤](https://github.com/gatew064-eng/dst-server-panel/tree/v2.3.0/engines/Campfire-2.3.0) · [运行说明](docs/ENGINE.md)

- [StarveJIT 授权与声明](licenses/StarveJIT.txt)
- [LuaJIT、Lua 与 dlmalloc 声明](licenses/LuaJIT.txt)
- [Rust 第三方依赖授权文本](licenses/Rust-dependencies.txt) · [Apache License 2.0](licenses/Apache-2.0.txt)

## 已登记的官方专服程序

只比较本机 `bin64/dontstarve_dedicated_server_nullrenderer_x64` 的大小与完整摘要。下表用于验证兼容性，不附带程序。

| Linux 构建号 | 字节数 | SHA-256 |
| --- | ---: | --- |
| 768999 | 5470496 | `41e08e03ebc7e14dfb0f14c0460e3ba56fe6e4c9383055db5db7a3c77ae7e5d9` |
| 768736 | 5458208 | `6069f400f291232bab428e6ef16fcb77684c3c34bf7fe51948a8f337365f5dd1` |
| 768513 | 5458208 | `54605000b7be85a92d1dea73e027233f44d16c897ab687c3a17927e2d2a685b3` |
| 765779 | 5445856 | `17fdacd3f5f6601f8a3ba95e0b0324db8d0164fdc8da01f12dc7da7a950eaf67` |

第三方授权声明仅适用于各自组件。营火自身的代码使用 [MIT 许可证](LICENSE)。

## 公开下载线路

面板默认从 GitHub 获取发行信息。使用镜像时，安装脚本或备用版本信息可由 [jsDelivr](https://www.jsdelivr.com/) 分发，公开运行包可经 [gh-proxy.com](https://gh-proxy.com/) 和 [ghproxy.net](https://ghproxy.net/) 下载。第三方服务的可用性和缓存时效由各自运营者决定。服务器管理员可指定 HTTPS 前缀或选择仅使用 GitHub，详见[部署说明](docs/CONNECT.md)。

## 可选公网证书

`sudo campfire https` 调用主机上的 [Certbot](https://certbot.eff.org/) 使用 [Let’s Encrypt](https://letsencrypt.org/) 签发证书。Certbot 不打包进营火。仅在管理员选择此功能后使用，依赖签发机构的地址验证、公信证书透明度记录和续期服务。也可以导入已有的受信证书。
