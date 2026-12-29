# 营火 3.1.9 · 范围查询预览

基于 [3.1.8](../Campfire-3.1.8/README.md) 的 Ubuntu x86_64 本地可选引擎。已编译、链接，尚未运行验证。[版本说明](../../docs/Campfire-3.1.9.md)列出适用场景与回退方法。

## 代码入口

| 文件 | 作用 |
| --- | --- |
| [window.rs](window.rs)、[ordinary.rs](ordinary.rs) | 计算圆形范围在每列覆盖的行，按当前有序网格重新定位。 |
| [neighborhood.rs](neighborhood.rs) | 复用中等格子的坐标、距离与范围掩码，用移动记录标出需要重算的四元组。 |
| [spatial.rs](spatial.rs) | 合并稀疏候选的距离计算，在实体身份核实后同步位置。 |
| [absence.rs](absence.rs)、[tag_delta.rs](tag_delta.rs)、[rules.rs](rules.rs) | 复用排除标签的缺失记录，按新增标签失效，保留实时复核。 |
| [engine.patch](engine.patch) | 相对固定提交的完整补丁。Linux 入口在 `dst/opt/linux/15_spatial_findentities.inc`，包括快照选择、小格子扫描和单结果查表。 |
| [schedule.rs](schedule.rs)、[tree.rs](tree.rs)、[path_queue.rs](path_queue.rs) | 沿用 3.1.8 的组件、行为树与原生寻路队列处理。 |
| [kernel.rs](kernel.rs)、[gc.rs](gc.rs)、[native](native) | 保留 Lua 私有表、字符串、增量回收与资源共享。 |

## 维护约束

- `camp_query_window` 的键含 X、Z、半径平方、网格边长的实际浮点位模式以及四个有符号边界。行掩码只有 16 位。每列定位必须使用当次传入的网格。边界查询保留原先的半开区间和浮点计算顺序。
- `camp_near_hits` 仅处理已核实的 16 至 63 行完整快照。与密集分区互斥使用 `CampSectors`。替换快照和位置修复失败时必须清零首字段。允许重复计算少量行，不允许忽略移动通知。
- `camp_refit_rows` 先核对当前实体指针和 GUID。修复更新三轴坐标，并标记相应四元组。中心变化时全部重算。屏蔽尾组补齐位后，按行号递增过滤命中项。
- `indexed_distances` 只读取当前标签索引列出的行。结果仍走原有的排序和 Lua 对象查找。单结果分支使用当次的 `Ents` 表和对应的哈希参数。
- 关闭加载期脚本改写不会禁用原生查询。需要回退本轮改动时在面板中选回 3.1.8 或原先引擎。

## 构建

使用 Linux x86_64、Git、GNU Make、C 编译器和支持 Rust 裸函数的工具链。在本目录选择尚不存在的输出目录。

```bash
bash build.sh campfire "$PWD/out-campfire-3.1.9"
```

脚本取 [StarveJIT v1.2.12 的固定提交](https://github.com/f1sherb0y/StarveJIT/tree/b238f7c615f1eea7d01355f233d0e7856ce90f18)，应用完整补丁，编译原生库。不同工具链的产物摘要可能不同。随附面板使用[运行库清单](../../docs/Campfire-3.1.9-libraries.json)核对成套文件。
