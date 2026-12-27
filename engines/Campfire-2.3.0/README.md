# 营火版脚本虚拟机 2.3.0

由营火项目维护的可选 Linux x86-64 构建。使用 [StarveJIT v1.2.12](https://github.com/f1sherb0y/StarveJIT/tree/b238f7c615f1eea7d01355f233d0e7856ce90f18) 原始加载器。加载器、官方游戏和用户模组均无需打补丁。变更范围见[引擎说明与对照读数](../../docs/ENGINE.md)。

| 文件 | 用途 |
| --- | --- |
| [engine.patch](engine.patch) | 对固定提交 `b238f7c615f1eea7d01355f233d0e7856ce90f18` 的统一差异，限 `vm/src` |
| [kernel.rs](kernel.rs) | 独立编译的 Rust `no_std` 对象，提供 GC64 引用筛选、空闲链重建与连续空闲页面定位 |
| [libstarvejit.so](libstarvejit.so) | 面板实际嵌入的虚拟机，SHA-256 为 `2aa93107393d7f0cc3121230289befff6e64d3dc45401ba698ed0e46a973f2ab` |
| [build.sh](build.sh) | Linux 原生构建入口，可生成基线或营火版及与各自头文件匹配的对照程序 |
| [probe.c](probe.c) · [workload.lua](workload.lua) | 离线合成样本及槽位核算。面板不会编译或执行这两份文件 |

## 在 Linux 上独立复核

在 x86-64 Linux 上准备 Git、GNU Make、GCC、binutils、Rust 稳定版和 glibc 开发文件。进入本目录，分别指定两个尚不存在的输出目录。构建脚本从 GitHub 取固定版本，检查提交号，在临时工作目录应用补丁。构建完成后可断网运行样本。

```bash
bash build.sh baseline out-baseline
bash build.sh campfire out-campfire
for dir in out-baseline out-campfire; do
  (
    cd "$dir" || exit 1
    env -i PATH="$PATH" LD_LIBRARY_PATH="$PWD" LD_BIND_NOW=1 \
      STARVEJIT_REPORTS=0 STARVEJIT_DST_JIT=1 STARVEJIT_DST_PLUGINS=0 \
      STARVEJIT_JIT_FRAME_BUDGET_US=2500 STARVEJIT_MJIT_HOTFUNC=8 \
      STARVEJIT_SLAB_RESERVE_MB=8 STARVEJIT_MJIT_MAX_MB=64 \
      STARVEJIT_NO_MALLOPT=1 MALLOC_ARENA_MAX=2 \
      MALLOC_TRIM_THRESHOLD_=16777216 MALLOC_TOP_PAD_=2097152 \
      ./probe workload.lua
  )
done
```

对照程序直接访问对应 VM 的分配器结构。只与同一次构建的运行库配套使用。输入是本目录的合成脚本。成功时进程正常退出且 `checksum=76507500`。`lost_bytes` 对比空闲计数与实际链长，营火 2.3 出现差异即停止。`cold_slots_bytes` 包含整段暂时移出热链的空闲槽，`returned_pages` 只计其中已成功归还的完整 4 KiB 页。按各档可分配总量扣去空闲链计数、暂存槽位和未发放槽后，得到 `slots_bytes`。计数与链长不符时，该指标不能说明仍可复用的空间。RSS 来自 `/proc/self/smaps_rollup`。`ready_kib` 是执行一次上游空闲预热请求后的即时值。构建工具、分配器和运行时机都会影响读数。

## 发行构建记录

发布文件在 Windows 上交叉编译。上面的脚本供 Linux 原生构建使用，编译器和链接器不同会产生不同的二进制摘要。

- 使用 Rust 1.100.1，目标 `x86_64-unknown-linux-musl`，只输出位置无关的 `no_std` 目标文件，采用 `opt-level=3`、`panic=abort`、`overflow-checks=no`。该目标文件没有独立的 Rust 运行时。
- 使用 Zig 0.14.1 驱动 Clang。用上游 minilua、DynASM 和 buildvm 生成 Linux x64 GC64 汇编及运行库头，保留上游发布库的 `ROLLING` 版本符号。目标为 `x86_64-linux-gnu.2.31`，选项包括 `-DSTARVEJIT=1 -DLUAJIT_UNWIND_EXTERNAL -O2 -fPIC -fno-strict-aliasing`。
- 链接 `vm/src/Makefile` 中的核心与标准库单元、`lj_vm.S` 和 Rust 对象，设置 `-shared -Wl,-soname,libstarvejit.so -Wl,--no-undefined -s`。依赖 Linux 的 glibc、数学库、动态加载、线程与 GCC 展开库。无需在面板主机安装编译器。
- 两个变体使用相同的游戏构建校验清单。更换内嵌 VM 时应为新目录分配版本，按实际产物更新 `console/service/src/catalog.rs` 中的文件长度和摘要，再重编面板。不要直接覆盖运行中的分片文件。

修改保留 [StarveJIT](../../licenses/StarveJIT.txt) 和 [LuaJIT、Lua](../../licenses/LuaJIT.txt) 的上游许可与署名，营火新增实现沿用项目 [MIT 许可](../../LICENSE)。
