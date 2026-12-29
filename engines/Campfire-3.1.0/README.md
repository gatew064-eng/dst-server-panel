# 营火引擎 3.1.0 预览版

这是面板 3.1.5 的独立可选引擎。原 3.0.0 低配版和上游 StarveJIT 的文件保持原样。该版本的三个 Linux 库必须配套使用。切换选项只决定下次启动的引擎，不改游戏文件、世界设置或模组内容。

[双世界对照与使用方法](../../docs/ENGINE-3.1-preview.md) · [双世界数据](../../docs/ENGINE-3.1-samples.csv) · [查询数据](../../docs/ENGINE-3.1-queries.csv) · [授权说明](../../THIRD_PARTY.md)

## 本次实现

| 文件 | 实际执行的工作 |
| --- | --- |
| `spatial.rs` | 用格子序号提示、邻接位置校验和指数查找定位列。只保存序号，每次读取当前格子。按原顺序计算四组浮点距离，保留原排序和同距处理。 |
| `spatial.rs` 与加载器 | 以实时标签建立短候选列表，未知摘要不占用索引名额。小格子延迟建索引，无标签查询在 Rust 中直接输出。按需计算标签摘要，未知值始终允许通过预筛。最终检查实时标签与移除标记。生物共享目标时仍执行原版和模组的仇恨、健康、目标分配回调。 |
| `navigation.rs` | 一次生成扇形尝试角度，保留奇偶次序、半圈边界与舍入行为。原版仍处理实际碰撞、船只、地形和成功后的返回值。 |
| `grid.rs` | 虚拟房间八邻接连通性。按首次入队去重，位图与 16 位队列一次分配。保留回调时序，仅在各次扩展之间运行 Rust。遇到可通行的越界格子时将已访问集合和待处理队列交还 Lua。 |
| `events.rs` | 最多四个普通函数的快照按原顺序放进 Lua 栈。多监听、特殊表及自定义迭代器可回到原流程。 |
| `gc.rs` | 大回收按剩余预算和刚完成的工作调整每批步数。跳过空字符串桶与稀疏强表中的纯标量节点。保留删除键处理、弱表、写屏障、终结器及显式回收。单个原子阶段仍可能超出预算。 |
| `kernel.rs`、`native/` | 保留 3.0 的常驻对象、字符串、资源压缩与跨世界只读归档。加载器通过配套资源库接口提交符合条件的数组。 |
| `scripts.rs`、`engine.patch` | 上游源码补丁及进程内的 Lua 编译适配。只识别经过核对的完整脚本，不写入专服或模组目录。 |

## 可玩性与兼容性边界

- 检查脚本文件名、完整长度、内容指纹和插入位置。仅匹配的 `simutil.lua`、`componentutil.lua`、`entityscript.lua` 使用编译适配。分块读取、脚本更新或内容不符时跳过相应适配。脚本指纹仅用于版本匹配，专服与引擎库仍按面板清单校验。
- 对普通探路支持 1 至 128 次整数尝试。虚拟房间最多处理 16,384 格，尺寸或坐标不适合时使用原流程。保留同一次搜索的回调顺序，多次搜索之间不缓存地形或通行结果。
- 没有替换 Klei 的原生 `SubmitSearch` 算法，没有降低 AI 更新频率或网络频率。对源码或调试栈有特殊要求的模组，可用进程环境变量 `CAMPFIRE_STOCK_SCRIPTS=1` 关闭这三项编译适配，或在面板停服后切回低配版 3.0.0。
- 资源压缩沿用原限制，需要匹配的 768999 Linux x86-64 专服、开启多模组省内存并满足系统能力检查。没有命中条件时不承诺相同的常驻内存。
- 参考 [HyperCore Server 的公开说明](https://steamcommunity.com/sharedfiles/filedetails/?id=3843479810)及[专服发布说明](https://github.com/wangxu1428/DST-HyperSmooth-240FPS/releases/tag/server-v2.0.0-beta1)中的索敌预筛、空间查询和回收方向。代码独立实现，未打包 HyperCore 的程序、模组或安装器。算法选择以当前可验证的专服接口为准。

## 构建与检查

在 Linux x86-64 上准备 Git、Make、GCC、glibc 开发文件、binutils、Rust 1.88 或更新版本。进入本目录并使用尚不存在的输出目录。

```bash
bash build.sh campfire /tmp/campfire-31-build
```

脚本固定 [StarveJIT v1.2.12 源码](https://github.com/f1sherb0y/StarveJIT/tree/b238f7c615f1eea7d01355f233d0e7856ce90f18)，应用完整补丁，编译虚拟机、四种专服配置的加载器和资源库。不同工具链的文件摘要可能不同，面板只装载清单内确切的文件，不能把自编译库直接覆盖到运行目录。

在上述命令前加 `CHECK_QUERY=1` 可同时构建并运行 `query-bench.c` 的小型查询对照。程序使用固定提交的开源测试夹具，无需游戏，不会启动房间。默认关闭。

独立 Rust 检查不需要游戏和网络。只将测试程序写入临时目录。

```bash
set -eu
dir=$(mktemp -d)
for module in spatial navigation grid gc events scripts; do
    rustc --edition 2021 --test -O "$module.rs" -o "$dir/$module"
    "$dir/$module" --quiet
done
```
