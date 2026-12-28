# 营火版 3.0.0 · 低配优化

本目录为独立构建的脚本引擎和可选资源库。StarveJIT 加载器保持上游版本。原生资源库只在受支持的 Linux 专服和省内存策略下启用。请先看[启用、回退、限制和实测](../../docs/ENGINE.md)及[来源和许可证](../../THIRD_PARTY.md)。

| 文件 | 用途 |
|---|---|
| `engine.patch`、`kernel.rs` | 固定上游版本的完整差异和 Rust 辅助函数 |
| `native/` | 资源分配、压缩、只读归档与按需恢复，包含独立检查入口 |
| `libstarvejit.so` | 发行虚拟机，SHA-256 为 `5b431eaebd2ceb21e9520adf185caa98710724e588a90d42afd00afc83ddee8d` |
| `libcamp_resources.so` | 发行资源库，SHA-256 为 `a8ad2bcee0efbc71df040a6e3a5553839fca90cf454b5dce5af668c2135222fc` |
| `measurements.csv`、`native-pages.csv` | 本轮专服三个取样点及资源库统计 |
| `object-samples.csv`、`hotspots.csv` | 对象独立样本和虚拟机采样热点 |
| `restore-check.csv` | 各次独立恢复检查的历史记录，机器及测试内容有差异 |

构建脚本的 `campfire` 模式应用全部补丁，`baseline` 构建固定提交的上游源码。不同工具链会产生不同的摘要。自编译版本只在独立目录使用，面板按发行库的确切字节校验。请勿直接覆盖运行库。

## 复现独立检查

### 原生资源

在隔离的 Ubuntu x86-64 环境，进入源码包 `engines/Campfire-3.0.0`。需有 glibc、Rust 1.88 或更高版本、GCC、liblz4 和支持用户态缺页的 Linux 内核。以下检查在普通用户下运行，不需要游戏文件。单独构建的检查程序手动分配合成数组，不会把测试入口编入运行库。

```bash
set -eu
work=$(mktemp -d)
rustc --edition 2021 --cfg camp_check --crate-type staticlib \
    --crate-name camp_native_check -C relocation-model=pic \
    -C opt-level=3 -C panic=abort -C codegen-units=1 -C overflow-checks=no \
    native/lib.rs -o "$work/check.a"
cc -Wl,-z,now -Wl,--gc-sections -Wl,-u,main -o "$work/check" \
    "$work/check.a" -ldl -lpthread
pair=$(printf '%016x' "$$")
DST_RUST_PEER="M$pair" "$work/check" &
m=$!
sleep .1
DST_RUST_PEER="C$pair" "$work/check"
wait "$m"
```

发布方应报告恢复 480 KiB，接收方应报告 3,552 KiB。接收方应有 `resource archive role 2` 和 `resource archive exact records 52`，并打印 48 次首次访问耗时的中位数、P95 与最大值。若启动时间差太大，可能只生成各自的归档。退出码正常只说明字节恢复和写入检查通过，是否共享还应核对角色和匹配块数。内核、调度、资源内容都会影响结果。

### Lua 虚拟机

进入源码包 `engines/Campfire-3.0.0`。Linux x86-64 需要 Git、Make、GCC、glibc 开发文件、binutils 和稳定版 Rust。脚本从 StarveJIT 的固定提交 `b238f7c615f1eea7d01355f233d0e7856ce90f18` 构建，并应用相应版本的补丁。使用尚不存在的输出目录。若需要复现额外的数据阶段，请准备自己信任的纯 Lua 返回表文件，命名为 `data.lua` 放在当前目录，并在运行下述命令之前设置 `CAMP_MOD_SAMPLE=1`。如果还要对照其他独立数据文件，按顺序将其命名为 `extra-1.lua`、`extra-2.lua` 等，最多 32 份。数据脚本须能在空环境下直接返回表。要同时检查多份配置，可添加 `options-1.lua` 到 `options-16.lua`，每份文件须能独立生成 `configuration_options`。可选脚本编译阶段按顺序放置 `code-1.lua` 至 `code-1024.lua`，仅调用 `loadfile` 编译并保留入口，不调用脚本。只在隔离环境处理可信文件。

```bash
bash build.sh campfire out-300
for dir in out-300; do
  if [ "${CAMP_MOD_SAMPLE:-0}" = 1 ]; then
    cp data.lua "$dir/" || exit 1
    for f in extra-*.lua options-*.lua code-*.lua; do
      if [ -f "$f" ]; then cp "$f" "$dir/" || exit 1; fi
    done
  fi
  (
    cd "$dir" || exit 1
    env -i PATH="$PATH" LD_LIBRARY_PATH="$PWD" LD_BIND_NOW=1 \
      CAMP_MOD_SAMPLE="${CAMP_MOD_SAMPLE:-0}" \
      STARVEJIT_REPORTS=0 STARVEJIT_DST_JIT=1 STARVEJIT_DST_PLUGINS=0 \
      STARVEJIT_JIT_FRAME_BUDGET_US=2500 STARVEJIT_MJIT_HOTFUNC=8 \
      STARVEJIT_SLAB_RESERVE_MB=8 STARVEJIT_MJIT_MAX_MB=64 \
      STARVEJIT_NO_MALLOPT=1 MALLOC_ARENA_MAX=2 \
      MALLOC_TRIM_THRESHOLD_=16777216 MALLOC_TOP_PAD_=2097152 \
      ./probe workload.lua
  ) || exit 1
done
```
