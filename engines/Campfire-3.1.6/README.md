# 营火 3.1.6 · 增量查询预览

面向 Ubuntu x86_64 双世界专服的本地开发版。基于 [3.1.5](../Campfire-3.1.5/README.md)，可在本地预览面板中独立选择。本轮只构建，未执行游戏或性能测试。适用范围与已知限制见[版本说明](../../docs/Campfire-3.1.6.md)。

## 源码入口

| 文件 | 工作 |
| --- | --- |
| [tag_delta.rs](tag_delta.rs) 与 [absence.rs](absence.rs) | 将标签变更映射到当前快照的行号，原位补入有序短表或稠密位图，只撤销相关行的排除依据。记录不全时保守回退。 |
| [spatial.rs](spatial.rs) 与 [hunt.rs](hunt.rs) | 同格移动修补分区位图和边界。查找标签时用整数寄存器核对当前位置，保留 JIT 调用约定。 |
| [platform.rs](platform.rs) 与 [ordinary.rs](ordinary.rs) | 使用当前快照、登记编号和时间戳筛除空查询。多条原生命中按原顺序成对取值。 |
| [replica.rs](replica.rs) 与 [kernel.rs](kernel.rs) | 两段短名称按实际字节验证，弱引用未命中时交回虚拟机进行字符串驻留。 |
| [engine.patch](engine.patch) | 在固定版本的 StarveJIT 上接入 Linux 加载器和 VM。包含 JIT 录制、增量标签记录、查询及 Lua 代理调用路径。 |
| [native](native) | 沿用上一版的资源共享、冷资源和大块分配实现。 |

### 维护约束

- 新增标签的历史只保存数字身份和标签键，禁止从中取回旧指针。只有在格子版本、成员范围、坐标和行序仍然有效时才允许修补。候选索引可多收，不可漏收，最终判断必须读当前实体。
- `SjFeTagIndex` 与 Rust `Index` 的布局由两边的编译期断言约束。启用 `CAMP_RUST_DENSE` 必须配套 `--cfg camp_dense_index`。32 项以内为行号，33 表示回到整格扫描。位图条目带有最高位标记。
- 坐标可能只改变高度。登记查询保留无序浮点比较的语义，存在非有限坐标时禁止用分区跳过该行。任何可能产生引擎状态更新的命中都交给原生登记查询。
- `camp_live_tag` 由不允许破坏浮点寄存器的直接调用使用。位置提示只包含下标，读取前总要核对当前长度。字符串弱引用在 VM 释放时清除。JIT 将短前缀拼接标记为可能分配和抛错的调用。

## 构建

在 Linux x86_64 环境准备 Git、GNU Make、C 编译器与支持 Rust 裸函数的工具链。默认使用两个编译任务。输出目录必须尚未存在。

```bash
bash build.sh campfire "$PWD/out-campfire-3.1.6"
```

脚本从 [StarveJIT v1.2.12](https://github.com/f1sherb0y/StarveJIT/tree/b238f7c615f1eea7d01355f233d0e7856ce90f18) 取固定提交并应用完整补丁。不同编译器和链接器生成的二进制摘要可能不同。配套面板按[运行库清单](../../docs/Campfire-3.1.6-libraries.json)检查每个版本。请勿把自编译文件直接覆盖到正在使用的目录。

设计参考 [HyperCore Server 公开说明](https://github.com/wangxu1428/DST-HyperSmooth-240FPS/releases/tag/server-v2.0.0-beta1)。没有分发其实现。其他来源和许可见[第三方说明](../../THIRD_PARTY.md)。
