# 营火 3.1.7 · 主循环预览

面向 Ubuntu x86_64 双世界专服的本地开发版。基于 [3.1.6](../Campfire-3.1.6/README.md)。配套面板仍显示 3.1.5，需要在房间设置中明确选择此引擎。本轮只编译与打包，未进行运行验证。详见[版本说明](../../docs/Campfire-3.1.7.md)。

## 代码入口

| 源文件 | 主要职责 |
| --- | --- |
| [rules.rs](rules.rs)、[spatial.rs](spatial.rs)、[dense.rs](dense.rs)、[hunt.rs](hunt.rs) | 在单次查询中编译标签条件，按候选原序读取活标签。首次填充、稀疏索引、分组和分区路径使用同一组判断。 |
| [tag_delta.rs](tag_delta.rs)、[absence.rs](absence.rs)、[platform.rs](platform.rs) | 沿用新增标签、排除依据和登记平台的维护逻辑。复合过滤不访问短排除列表专用的缓存。 |
| [callbacks.rs](callbacks.rs) 与 [numeric.rs](numeric.rs) | 回调参数的 x86_64 机器码生成和数字桶索引的精确倒数表。 |
| [kernel.rs](kernel.rs) | 私有表连接编码、恢复、删除键遍历和热循环迭代器。 |
| [motion.rs](motion.rs) 与 [gc.rs](gc.rs) | 纯平移变换和增量回收时的分段引用筛选。 |
| [engine.patch](engine.patch) | 相对固定上游提交的完整补丁。包含 VM、一级编译器、跟踪 JIT 与 Linux 加载器调用点。 |
| [native](native) | 沿用 3.1.6 的共享资源实现。 |

## 维护要点

- `CampRules` 是单次调用的 224 字节栈内对象。标签编号可为零。冲突时核对完整键，重复条件合并作用位。短条件仍走原有分支。只有完整扫描才能更新未知标签摘要。
- `SJShape.private_links` 的低 7 位给出连接记录长度，高位表示外置。长度等于活键数时按秩直读，否则存放按原物理桶递增的二字节记录。删除键锚点紧随其后，不能被当成活字符串解引用。表头空间不足时整段外置。
- `camp_t2_first` 和 `camp_t2_next` 的返回位置由跟踪编译器预留。改动栈指针时要同步调整两个 TValue 的相对偏移，并保留约定的寄存器。零键、浮点正负零和带元表的表不能依靠地址猜测结果。
- `camp_hash_run` 只读普通强表的值和键。高 32 位表示本次消耗的节点数，低 32 位标出最后一组的待处理节点。标记、弱表以及删除键的最终决定由 VM 负责。

## 构建

在 Linux x86_64 环境准备 Git、GNU Make、C 编译器与支持 Rust 裸函数的工具链。默认使用两个编译任务。输出目录必须尚未存在。

```bash
bash build.sh campfire "$PWD/out-campfire-3.1.7"
```

脚本从 [StarveJIT v1.2.12](https://github.com/f1sherb0y/StarveJIT/tree/b238f7c615f1eea7d01355f233d0e7856ce90f18) 取固定提交并应用完整补丁。不同编译器和链接器生成的二进制摘要可能不同。配套面板按[运行库清单](../../docs/Campfire-3.1.7-libraries.json)检查每个版本。请勿把自编译文件直接覆盖到正在使用的目录。

设计参考 [HyperCore Server 公开说明](https://github.com/wangxu1428/DST-HyperSmooth-240FPS/releases/tag/server-v2.0.0-beta1)。没有分发其实现。其他来源和许可见[第三方说明](../../THIRD_PARTY.md)。
