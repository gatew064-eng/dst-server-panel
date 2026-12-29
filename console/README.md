# 营火管理器源码

[使用与部署](../README.md) · [验证记录](../docs/VALIDATION.md) · [依赖与运行库来源](../THIRD_PARTY.md)

世界设置的交互位于 `web/src/views/worlds.rs`。增补 `web/src/views/worlds/catalog.rs` 时，核对专服 `map/customize.lua` 的配置键、作用范围、可选值及实际贴图名。名称前缀 `g/` 表示 `worldgen_customization`，`s/` 表示 `worldsettings_customization`。两套图集有重名项，不能混用。

`service/src/world_icons.rs` 仅读取当前游戏目录 `data/images` 下两套指定的 XML 和 KTEX 图集，不执行游戏脚本。登录后首次进入世界设置时，通过 `GET /api/world-icons` 取得 64 像素的 BC3 缩略图。浏览器中的 `web/src/world_icons.rs` 只绘制当前显示的选项，缺少素材时保留文字。不要将游戏图集加入仓库或安装包。

## 编译 Ubuntu 原生版

在解压后的源码包根目录执行。需要现代 Rust 稳定版（本次使用 1.100.1）、Cargo 和相应的系统链接工具。Lua 5.1 通过 mlua 的 vendored 特性静态构建，需 C 编译器、ar 和 make，Ubuntu 可安装 `build-essential`。跨编译 musl 时还需正确的 C 交叉工具链。第一次解析 Cargo.lock 需可访问依赖缓存或 crates.io。Web 代码用 Rust 编译，不需要 Node.js。源码包保留已生成的浏览器资源，首次构建可先复用。

```bash
REBUILD_WEB=0 ./console/build.sh
./bin/dst-console --version
./start.sh /srv/dst
```

修改网页或共享模型后完整重建。

```bash
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version 0.2.105 --locked
./console/build.sh
```

脚本面向 Linux x86-64，默认编译当前主机目标。本次发布的原生可执行文件用 `x86_64-unknown-linux-musl` 构建。预装目标后也可从 `console/` 目录用下面的命令生成相同目标类型。

```bash
cargo build --release --locked --target x86_64-unknown-linux-musl -p camp-service --bin dst-console
mkdir -p ../bin
install -m 755 target/x86_64-unknown-linux-musl/release/dst-console ../bin/dst-console
```

## 项目结构

`web/src/views/navigation.rs` 管理桌面侧栏、手机导航和快速搜索。`web/` 中的三张 WebP 插画、样式及 `dist/` 中的前端程序在构建时嵌入服务。更换插画时同步更新缓存验证信息，构建前端和打包服务后再发布。界面偏好保存在本机浏览器，服务端不增加主题配置。

浏览器请求 `/api/state?focus=<房间编号>` 获取授权范围内的房间索引和一份完整草稿，`/api/status/<编号>?view=live` 省略分片日志。2.1 的浏览器还会传递已缓存的 `seen=<performance_revision>`，同一房间版本未变时省略性能摘要。不带查询参数的接口保留完整响应。联机检查使用 `/api/sockets/<编号>`，只检查面板自行启动的进程。

`service/src/resources.rs` 实现分片启动参数、精简运行数据和 UDP 绑定核对。`service/src/placement.rs` 负责按负载或固定分配两个主线程及恢复原设置。`service/src/telemetry.rs` 按完整批次读取游戏控制台统计，`history.rs` 汇总有界历史，`web/src/views/performance.rs` 在首页渲染结果。`service/build.rs` 在构建时生成静态资源的 gzip 副本和内容校验标识。

| 路径 | 功能 |
| --- | --- |
| `domain/src/model.rs` | 房间、引擎模式、安装状态、分片回执及旧配置的默认值 |
| `domain/src/config.rs`、`transfer.rs` | 生成专服配置、导入标准文件和 Lua 数据表 |
| `service/src/main.rs`、`api.rs` | 回环 HTTP、面板嵌入、登录、房间权限和操作 |
| `service/src/https.rs` | 云端 TLS、Host 与 Origin 校验、连接数量和超时限制 |
| `service/src/catalog.rs`、`install.rs` | 识别支持的游戏二进制、核对和恢复内嵌动态库 |
| `service/src/runtime.rs`、`engine.rs` | 分片生命周期、子进程环境、日志回执、快照确认、CPU 与 PSS |
| `service/src/storage.rs`、`modinfo.rs` | 本地房间、备份、配置 ZIP、MOD 元数据、可选静态回退 |
| `service/src/maintenance.rs`、`maintenance/` | 后台任务互斥、取消、SteamCMD 引导、工坊公开资料与分批下载、引擎版本检查与切换 |
| `web/src/views/workshop.rs`、`dialogs.rs`、`updates.rs` | 模组卡片和紧凑视图、配置表单、更新中心 |
| `service/src/options_vm.rs` | 受限 Lua 5.1 子进程、指令和时间限制、类型保持和分组处理 |
| `service/src/connect.rs`、`deploy.sh` | SSH 传包、校验、启动、回环转发与本机浏览器入口 |
| `web/src/`、`web/panel.css` | Rust WebAssembly 面板与布局 |
| `service/src/guest.rs`、`agent.rs` | 此工作区的 Windows 离线实验环境与 Linux 来宾初始化程序。原生版不依赖虚拟机 |

启动路径按房间固定引擎，地面就绪后派生洞穴。每个分片启动前重新核验游戏构建及运行库，避免两次启动之间更新导致混用。仅为选择加速的游戏子进程设置 `LD_PRELOAD`、`STARVEJIT_DST_JIT=1`、`STARVEJIT_DST_PLUGINS=0`、`STARVEJIT_REPORTS=0`。原版清除继承的预加载和两代实验参数。加载状态来自对应进程本次启动的日志，不能据此计算实际热点编译率。

## 更新依赖

运行时的 HTTPS 请求调用系统 curl。SteamCMD 还需要 Ubuntu 的 32 位运行库。应用不调用系统包管理器。运行 `./start.sh --prepare` 或运行云端安装脚本时，终端会按需调用 sudo 安装依赖。

- 上游库位于 `../engines/StarveJIT-1.2.12`。营火 3.0.0 及更早版本沿用上游加载器。公开版旧房间保留[经典版 2.3.0](../engines/Campfire-2.3.0/README.md)，可另选[性能版 2.6.7](../engines/Campfire-2.6.7/README.md) 或[低配优化版 3.0.0](../engines/Campfire-3.0.0/README.md)。3.1.0 到 3.1.5 各自使用独立的加载器和虚拟机，首次安装或修复时解压并验证受支持的内置库。资源库与对应版本一起校验。[查询优化与实体更新](../docs/StarveJIT-progress.md) · [常规更新版源码](../engines/Campfire-3.1.5/README.md)。[原生库启用条件](../docs/ENGINE.md)。
- 从面板 2.4 起，工作区版本只表示面板版本。`domain/src/model.rs` 中的 各版的版本宏和 `CampfireBuild` 统一指定引擎的嵌入路径、安装目录和历史对照标签。当前运行库与上游加载器的文件长度和摘要在 `service/src/catalog.rs` 固定。升级时同时替换对应引擎目录并复核两份摘要。
- 2.3 通过世界调度器调用虚拟机原生计时函数。每个世界各有一份计数器，只在面板打开采样窗时累积。JIT 预算重置次数不参与计算。原版及上游版继续使用游戏控制台，过滤停滞时钟。历史读数单独保留，旧长帧不并入新口径。
- 营火版在独立路径校验和启动。`engine=starvejit` 配合 `campfire_vm=true` 才能启用。缺失此标志的旧房间继续使用原来的引擎。营火版额外核对两份运行库在分片的 `/proc/PID/maps` 中的可执行映射、文件路径和 inode。校验失败时不计入版本对比。
- 更换内嵌版本时先核对上游发布文件、两个库的实际摘要与对应平台的构建清单。同步调整 `catalog.rs`、`install.rs`、`model.rs` 和来源说明，再重编面板与服务。检查上游的回执格式是否仍然成立。不要放宽到仅检查 `version.txt`。
- 重新验证时只需使用独立数据目录，确认两个分片都就绪、手动存档有新快照、停止后切回官方原版能正常启动。勿将 `owner.key`、令牌、日志、私有 ZIP、存档或游戏二进制纳入源码发布。

## 发布 Linux 运行包

[发布流程和更新契约](../docs/UPDATES.md)。面板更新由 `service/src/maintenance/panel.rs` 负责校验下载，`service/src/panel_boot.rs` 负责以普通账号切换程序及验证启动。

在仓库根目录执行 `bash deploy/package.sh`。脚本读取已经构建的 `bin/dst-console`，收集许可文件、说明和管理脚本，在 `out/` 生成压缩包、校验文件和更新过摘要的 `install.sh`。请审阅生成的安装脚本，将其同步回仓库根目录并作为同名 Release 附件发布。脚本使用当前版本的正式标签获取对应压缩包。发布到 fork 时须同步修改脚本中的仓库名。

云端服务只需要 Linux 运行包。开发树保留旧版 Windows 实验入口和 SSH 连接器的源码，不参与云端安装。
