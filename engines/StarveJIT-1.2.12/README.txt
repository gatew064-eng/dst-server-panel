StarveJIT v1.2.12 — Linux x64 Dedicated Server Guide / 专用服安装说明
========================================================================

[中文说明]
Linux x86-64《饥荒联机版》专用服务器（Build 768999, 768736, 768513, 765779，64位）：
- 运行 bash install_linux.sh --server 安装到 ~/.local/share/StarveJIT，卸载时加 --uninstall。SteamCMD 可加 --server-dir "专服目录"。
- 使用封装脚本启动：./starvejit-dst-launch "<服务器可执行文件路径>" -cluster Cluster_1 -shard Master
- 或设置环境变量：LD_PRELOAD="<本目录>/libstarvejit_dst.so" ./dontstarve_dedicated_server_nullrenderer_x64 ...
- 卸载：移除上述启动前缀即可恢复原版。

------------------------------------------------------------------------

[English]
Linux x86-64 Don't Starve Together Dedicated Server (builds 768999, 768736, 768513, 765779, 64-bit):
- Run bash install_linux.sh --server to install in ~/.local/share/StarveJIT. Add --uninstall to remove. For SteamCMD use --server-dir "server directory".
- Wrapper:    ./starvejit-dst-launch "<path-to-server-bin>" -cluster Cluster_1 -shard Master
- LD_PRELOAD: LD_PRELOAD="<this-dir>/libstarvejit_dst.so" ./dontstarve_dedicated_server_nullrenderer_x64 ...
- Uninstall:  Remove the wrapper / LD_PRELOAD prefix.

GitHub: https://github.com/f1sherb0y/StarveJIT
License: MIT

默认开启故障上报，包含真实日志、Lua 局部变量、运行数据及崩溃现场，可能包含个人信息。
Crash reporting is enabled by default. Logs, Lua locals, runtime data and Linux backtraces and hang stacks can contain private information.
关闭 / Disable: StarveJIT/starvejit-reporter --disable
仅本进程关闭 / Disable for this process: STARVEJIT_REPORTS=0
https://github.com/f1sherb0y/StarveJIT/blob/main/docs/windows-crash-reporting.md
