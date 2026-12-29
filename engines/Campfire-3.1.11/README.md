# 营火引擎 3.1.11

本地 Ubuntu x86_64 预览，在 3.1.10 上调整 Lua 临时数组、回收和普通查询。旧引擎继续独立可选。游戏脚本和玩家数据不随包分发。

[三项离线结果及限制](../../docs/Campfire-3.1.11.md) · [五段原始计时](../../docs/Campfire-3.1.11-offline.csv) · [StarveJIT 改造记录](../../docs/StarveJIT-progress.md)

| 位置 | 职责 |
| --- | --- |
| [nursery.rs](nursery.rs) | 检查连续死亡表的类型和存储形式，归还已验证的分配块，核算空闲块是否可以整组释放。无跨帧对象引用。 |
| [engine.patch](engine.patch) 中的 `lj_tab.c` 和 `lj_gc.c` | 使用真实规格选择数组布局，复用同类容量。虚拟机保留标记、终结、回收预算、代际边界和记账。 |
| [neighborhood.rs](neighborhood.rs) 和 [spatial.rs](spatial.rs) | 在已有快照空间内复用几何判定，短索引直接过滤。每次按当前实体状态输出。 |
| [checks](checks) | 本地短测的独立输入和驱动。正式引擎不会加载这些文件。 |

## 构建

使用 Linux x86_64、Git、GNU Make、C 编译器和支持 Rust 裸函数的工具链。在本目录选择尚不存在的输出目录。

```bash
bash build.sh campfire "$PWD/out-campfire-3.1.11"
```

脚本取 [StarveJIT v1.2.12 的固定提交](https://github.com/f1sherb0y/StarveJIT/tree/b238f7c615f1eea7d01355f233d0e7856ce90f18)，应用完整补丁，编译原生库。不同工具链的产物摘要可能不同。随附面板使用[运行库清单](../../docs/Campfire-3.1.11-libraries.json)核对成套文件。

## 可选的短检查

设置 `CHECK_SHORT=1` 会额外编译并运行普通查询、临时表和垃圾回收检查。默认关闭。如需检查行为树，再通过 `CAMPFIRE_SCRIPT_DIR` 指定自己持有的原版游戏脚本目录，里面应有 `class.lua`、`behaviourtree.lua`、`brain.lua` 和 `stategraph.lua`。只使用可信的原版脚本，这些文件会被当作 Lua 代码执行。

```bash
CHECK_SHORT=1 bash build.sh campfire "$PWD/out-short-3.1.11"
```

随附报告来自隔离环境中的交叉编译版本。计时使用线程 CPU 时间。普通查询检查在各版原生源码上构建，AI 和临时表检查加载各自的虚拟机。两种驱动都不需要房间配置。随附的构建入口将固定路径改为参数，未在原生 Ubuntu 构建机上另跑一轮。
