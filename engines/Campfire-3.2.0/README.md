# 营火引擎 3.2.0

面向 Ubuntu x86_64 的可选服务端引擎。与面板 v3.2.0 一起发布。沿用 StarveJIT v1.2.12 的 LuaJIT 基础，保留旧引擎独立目录。游戏脚本、模组和存档不随包分发。

[双世界对照及限制](../../docs/Campfire-3.2.0-comparison.md) · [内核短测](../../docs/Campfire-3.2.0-offline.csv) · [StarveJIT 改造记录](../../docs/StarveJIT-progress.md) · [HyperCore 参考范围](../../docs/HyperCore-query.md)

## 代码导览

| 入口 | 作用与边界 |
| --- | --- |
| [tree.rs](tree.rs)、[schedule.rs](schedule.rs)、[active.rs](active.rs) | 同级行为树节点复用字段位置提示，逐次核对键和范围。保留嵌套调用、方法覆盖和回调顺序。 |
| [kernel.rs](kernel.rs)、[engine.patch](engine.patch) 里的 `lj_tab.c` | 只使用已脱离原存储的表尾。值、迭代目录和可选查找索引独立安排。保留键的固定偏移，外部分配最多一块。 |
| [engine.patch](engine.patch) 里的 `lj_str.c`、`lj_str.h` | 对确实能跨到较小分配规格的长字符串复用可重算的内部字段。保留相等判断、重建索引及字符串内容。 |
| [nursery.rs](nursery.rs) | 按物理槽宽预计算小数组可用的内联布局。完整回收后消耗本轮需求计数，按可重用空间限制预热。 |
| [spatial.rs](spatial.rs)、[window.rs](window.rs)、[path_queue.rs](path_queue.rs) | 沿用 3.1 系列的查询预筛、变化检查与寻路参数处理。普通生物异步寻路仍使用游戏原生队列。 |
| [native](native) | 与 3.1.5 相同的可选资源库。两个世界只共享通过逐字节比较的只读压缩数据，不能共享可写 Lua 状态。 |

## 构建

使用 Linux x86_64、Git、GNU Make、C 编译器和支持 Rust 裸函数的工具链。在本目录选择尚不存在的输出目录。

```bash
bash build.sh campfire "$PWD/out-campfire-3.2.0"
```

脚本取 [StarveJIT v1.2.12 的固定提交](https://github.com/f1sherb0y/StarveJIT/tree/b238f7c615f1eea7d01355f233d0e7856ce90f18)，应用完整补丁，编译原生库。不同工具链的产物摘要可能不同。随附面板使用[运行库清单](../../docs/Campfire-3.2.0-libraries.json)核对成套文件。

## 可选的短检查

设置 `CHECK_SHORT=1` 会额外编译并运行普通查询、临时表、垃圾回收、私有表和长字符串检查。默认关闭。如需检查行为树，再通过 `CAMPFIRE_SCRIPT_DIR` 指定自己持有的原版游戏脚本目录，里面应有 `class.lua`、`behaviourtree.lua`、`brain.lua` 和 `stategraph.lua`。只使用可信的原版脚本，这些文件会被当作 Lua 代码执行。

```bash
CHECK_SHORT=1 bash build.sh campfire "$PWD/out-short-3.2.0"
```

此次交付的运行库经交叉编译。独立检查使用本机持有的原版脚本和模拟时钟，另在隔离 Ubuntu 虚拟机启动真实游戏专服。报告给出了两个不同的对照基线。原生构建脚本没有在另一台 Ubuntu 编译机从头重跑。启动时请使用同版配套的虚拟机、加载器和资源库。
