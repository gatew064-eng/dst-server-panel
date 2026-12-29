# 营火 3.1.8 · AI 调度预览

本地 Ubuntu x86_64 专服引擎，基于 [3.1.7](../Campfire-3.1.7/README.md)。随附的面板基于 3.1.5，需要在「选择引擎」中手动启用。已编译、链接，尚未运行验证。使用范围见[版本说明](../../docs/Campfire-3.1.8.md)。

## 代码入口

| 文件 | 作用 |
| --- | --- |
| [schedule.rs](schedule.rs) | 整理当前刻到期的脑和状态图实例，筛选清醒的生物，合并同一次组件调用中的重复读取，核对原生类注册表的槽位。 |
| [tree.rs](tree.rs) | 在行为树完成决策后准备状态保存、步进和重置。两组写入分别暂存，统一交还虚拟机处理垃圾回收写屏障。 |
| [path_queue.rs](path_queue.rs) | 接入真实寻路队列的状态查询、取消、端点转换与提交参数搬运。路径求解和结果所有权归游戏。 |
| [scripts.rs](scripts.rs) | 核对脚本的长度、内容指纹及修改点，仅对已知脚本的内存副本加入入口。 |
| [engine.patch](engine.patch) | 相对固定版本 StarveJIT 的累积补丁，包含上述函数的 VM、两级 JIT 和 Linux 加载器调用点。 |
| [rules.rs](rules.rs)、[spatial.rs](spatial.rs)、[tag_delta.rs](tag_delta.rs) | 沿用 3.1.7 的标签条件、空间查询和候选维护。 |
| [kernel.rs](kernel.rs)、[gc.rs](gc.rs)、[native](native) | 沿用私有表、闭包与字符串布局、增量回收和资源共享。 |

## 维护约束

- `camp_plan_wake` 先收集本刻名单，原生插入保留虚拟机自己的扩容和遍历规则。目标表与来源别名、元表或容量不适用时，在写入前转回 Lua。唤醒和清除到期桶仍在原来的游戏刻执行。
- `camp_collect_brains` 只准备已经由游戏分成两个阶段的 AI 更新名单。组件与状态图回调可能改变后续实体的状态，所以保留逐次检查。一级编译器只折叠没有其他执行入口的紧邻指令。
- `camp_tree_plan` 使用有界的栈内工作区。最多处理 192 个不同节点、暂存 256 条写入。低 16 位返回保存写入数加一，高 16 位返回步进写入数加一。零表示对应阶段必须由 Lua 完成。共享子树、循环、访问器和自定义方法均有回退路径。
- `camp_clear_direct` 只对核实过的原生绑定接受六个数值和一张通行能力表。调用会重新判断地形。未提供能力表、参数不适用以及绑定发生变化时继续使用原路径。普通生物的 `SubmitSearch` 仍交给游戏工作队列。[astar.rs](astar.rs) 提供的静态图算法具有独立的适用条件。
- 引擎沿用 `CAMPFIRE_STOCK_SCRIPTS=1` 开关。它跳过加载期的脚本改写。需要整体回退时应在面板中选择上一版本。

## 构建

使用 Linux x86_64、Git、GNU Make、C 编译器和支持 Rust 裸函数的工具链。在本目录选择尚不存在的输出目录。

```bash
bash build.sh campfire "$PWD/out-campfire-3.1.8"
```

脚本取 [StarveJIT v1.2.12 的固定提交](https://github.com/f1sherb0y/StarveJIT/tree/b238f7c615f1eea7d01355f233d0e7856ce90f18)，应用完整补丁，编译原生库。不同工具链的产物摘要可能不同。随附面板使用[运行库清单](../../docs/Campfire-3.1.8-libraries.json)核对成套文件。
