# 营火 3.1.10 · 行为树与唤醒预览

基于 [3.1.9](../Campfire-3.1.9/README.md) 的本地可选引擎，适用于 Ubuntu x86_64 专服。已编译、链接，尚未运行验证。[版本说明](../../docs/Campfire-3.1.10.md)列出了适用范围与回退方式。

## 代码入口

| 文件 | 作用 |
| --- | --- |
| [tree.rs](tree.rs) | 为完整状态保存、步进和优先级节点剩余分支的重置准备分阶段写入。 |
| [active.rs](active.rs) | 检查运行中分支的标准方法，汇总标准行为树的唤醒时间。 |
| [timer.rs](timer.rs) | 计算 AI 和状态图的目标刻，核对旧队列和当前归属。 |
| [callbacks.rs](callbacks.rs) | 为相邻的重复字段读取生成 x86-64 守卫和必要的接收对象复制指令。 |
| [scripts.rs](scripts.rs) | 识别原版脚本、插入可回退的内存入口，保持行号。 |
| [engine.patch](engine.patch) | 固定版 StarveJIT 的完整补丁。入口在 `vm/src/lib_jit.c`、`lj_lex.c`、`lj_parse.c` 和一级编译器 `mjit` 目录。 |
| [window.rs](window.rs)、[neighborhood.rs](neighborhood.rs)、[native](native) | 延续上一版的范围查询和共享资源。 |

## 维护约束

1. `camp_tree_plan` 的 `first` 为 0 时执行原有保存和步进。非零时从给定的 Lua 数组下标准备剩余兄弟节点的重置。限制为 192 个不同节点、256 条暂存写入。遇到超限、循环、未支持的重置或自定义访问器时，不发布该批重置。完整模式仍可独立提交保存阶段。
2. `camp_active_sleep` 只读当前树。最多处理 192 个活跃节点及 512 个子项。返回 0 时回退，1 表示休眠，2 表示等待指定秒数，允许零。仅在核实时间封装函数与只读模拟时钟后合并计时。所有候选都要通过检查，不能因为已有零等待就跳过后续的自定义函数。
3. `camp_due_tick` 保留浮点除法和取整次序。首次分配等待表、方法被覆盖、表有元方法或归属记录不完整时，由 Lua 继续处理。只有符合要求的旧条目才可交给虚拟机更新。虚拟机负责垃圾回收写屏障和目标表增长，写入开始后不重放操作。
4. `camp_emit_repeat` 依赖直接取值时 EDI 保存的目标槽号。可能调用 Lua 的动态查找返回时显式改为无效槽号。RAX 保持第一次的结果。只合并紧邻的相同字段读取，禁止越过回调、调试钩子或外部跳入点。Lua 的条件分支和实际调用仍执行。
5. `CAMPFIRE_STOCK_SCRIPTS=1` 允许跳过脚本改写，仍会保留独立的 JIT 和原生查询改动。要整体回退请选择上一个引擎。

## 构建

使用 Linux x86_64、Git、GNU Make、C 编译器和支持 Rust 裸函数的工具链。在本目录选择尚不存在的输出目录。

```bash
bash build.sh campfire "$PWD/out-campfire-3.1.10"
```

脚本取 [StarveJIT v1.2.12 的固定提交](https://github.com/f1sherb0y/StarveJIT/tree/b238f7c615f1eea7d01355f233d0e7856ce90f18)，应用完整补丁，编译原生库。不同工具链的产物摘要可能不同。随附面板使用[运行库清单](../../docs/Campfire-3.1.10-libraries.json)核对成套文件。
