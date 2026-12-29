# 营火引擎 3.1.12

Ubuntu x86_64 本地预览。基于 3.1.11，修复二级 JIT 对原生行为树入口的频繁回退，调整高频临时表的预热页回收。保留原来的空间查询、资源共享和原生加载器。旧引擎独立可选。游戏脚本、模组和房间数据不随包分发。

[结果、代价与限制](../../docs/Campfire-3.1.12.md) · [原始记录](../../docs/Campfire-3.1.12-offline.csv) · [改造记录](../../docs/StarveJIT-progress.md)

| 位置 | 工作内容 |
| --- | --- |
| [engine.patch](engine.patch) 中的 `lj_ffrecord.c`、`lj_asm.c`、`lib_jit.c` | 只为识别出的原版行为树调用记录专用入口，传入实际闭包，沿用原有副作用标记和退出快照。未知来源、迭代器、环境或自定义方法仍可回退。 |
| [tree.rs](tree.rs) 与 [schedule.rs](schedule.rs) | 顺序验证同级叶节点，先记录后提交。通用遍历用占用位图追踪访问，保持保存状态和步进顺序。 |
| [nursery.rs](nursery.rs) 与 [kernel.rs](kernel.rs) | 按完整回收前后的用量规划热页。单块有活对象时也能识别连续空页。 |
| [engine.patch](engine.patch) 中的 `lj_gc.c`、`lj_dispatch.h`、`lj_tab.c` | 提供每个虚拟机独立的近期复用量，按原有预算归还完整页，调整小型数组空槽初始化。 |
| [checks](checks) | 原版脚本的本地驱动和临时表场景。可观察首次回收、第五次回收和空闲后的匿名 PSS。正式引擎不加载检查脚本。 |

## 构建

使用 Linux x86_64、Git、GNU Make、C 编译器和支持 Rust 裸函数的工具链。在本目录选择尚不存在的输出目录。

```bash
bash build.sh campfire "$PWD/out-campfire-3.1.12"
```

脚本取 [StarveJIT v1.2.12 的固定提交](https://github.com/f1sherb0y/StarveJIT/tree/b238f7c615f1eea7d01355f233d0e7856ce90f18)，应用完整补丁，编译原生库。不同工具链的产物摘要可能不同。随附面板使用[运行库清单](../../docs/Campfire-3.1.12-libraries.json)核对成套文件。

## 可选的短检查

设置 `CHECK_SHORT=1` 会额外编译并运行普通查询、临时表和垃圾回收检查。默认关闭。如需检查行为树，再通过 `CAMPFIRE_SCRIPT_DIR` 指定自己持有的原版游戏脚本目录，里面应有 `class.lua`、`behaviourtree.lua`、`brain.lua` 和 `stategraph.lua`。只使用可信的原版脚本，这些文件会被当作 Lua 代码执行。

```bash
CHECK_SHORT=1 bash build.sh campfire "$PWD/out-short-3.1.12"
```

随附报告来自隔离环境中的交叉编译版本。计时使用线程 CPU 时间。本轮只测 AI 和临时表，未重跑普通查询。驱动不需要房间配置。随附的构建入口将固定路径改为参数，未在原生 Ubuntu 构建机上另跑一轮。

`native_hooks` 只表示对应脚本闭包已经装入。报告中入口命中次数来自单独的诊断构建。CSV 的 `initial` 和 `delivery` 各自包含一份同轮 3.1.11 对照。复查数字使用 `delivery`，空白的内存快照表示该轮未采集。行为树使用模拟时钟，无法验证游戏原生时钟的实际加速。
