# 营火引擎 3.1.2 密集索敌预览

这是营火面板 3.1.5 的独立引擎。房间设置中选择「营火版 · 密集索敌预览」并保存，在下次启动时生效。已安装的 3.0.0、3.1.0、3.1.1 和上游版均保留。首次试用请先备份，回退时停服、选回原引擎再启动。加载器和虚拟机必须配套。Linux 资源库与 3.1.1 字节一致。

[运行范围与实测](../../docs/Campfire-3.1.2-comparison.md) · [六个采样点](../../docs/Campfire-3.1.2-comparison.csv) · [调用验证](../../docs/Campfire-3.1.2-integration.csv) · [运行库摘要](../../docs/Campfire-3.1.2-libraries.json) · [进度表](../../docs/StarveJIT-progress.md) · [授权](../../THIRD_PARTY.md)

## 运行原理

- `spatial.rs` 和 `dense.rs` 同时构建。最多 32 个候选走短列表。常见的单个必需标签用四路距离筛选，实时检查是否删除和标签是否匹配。超过 32 个候选时按占用率在分组与全格扫描间选择。每个格子最多 2048 项，原有 64 字节位置区可改作 512 位分组掩码。组内仍按快照顺序检查，没有共享某只生物的最终仇恨目标。
- 加载器重新读取全局 `Ents` 对应的槽、键、值和注册表引用，换表或重排后重新查找。脚本完整匹配、调用指令和迭代器都符合预期时，原版 `FindEntity` 可以直接接收零至四个已排序的结果。保留排除自身、可见性、模组回调与提前返回。其他调用继续拿到标准 Lua 表。
- `astar.rs` 为单位步长八邻接的有界 A*。使用切比雪夫距离、三个循环桶和节点内链接，支持降低代价及逐格回溯。每次搜索的内存由 Lua 托管，单格占 8 字节，最多 16384 格。只对这一轮询问未知格子，跨搜索不保留地图数据。
- `scripts.rs` 只给字节完全匹配的版本应用编译时适配。原版虚拟房间的判定函数及其依赖要通过来源、类型和环境检查。替换过的判定函数继续用 `grid.rs` 的有序遍历。超限、越界通行和不支持的参数保留回退。普通生物的异步 `SubmitSearch`、碰撞、船只、移动平台和动态障碍仍由游戏引擎处理。
- 原版行为树在 `SaveStatus`、`Step` 和 `Reset` 中展开一层调用。分别执行三个阶段，运行时重新读取子节点方法，替换的方法交由模组实现。没有调整更新频率。JIT 在 Linux 单数值模式的数组遍历中减少寄存器保存与恢复，混合表切换到哈希区时保留原迭代器。方法 JIT 在布局标识不匹配时检查实时键和槽位，私有表的前八个槽位也可以通过追踪 JIT 的实时键检查。没有把可回收描述符地址写入机器码。
- `gc.rs` 规划紧凑字符串桶的分批清扫。大回收每批最多 16 条非空链，回到 Lua 前用完扫描计划。小回收成批跨过没有修改的位图字，密集块只影响当前位置。标记、弱引用、终结器、显式回收和回收器的原子阶段仍遵循 VM 规则。长链或原子阶段仍可能超时。

## 边界与诊断

- 高级接口 `starvejit.campfire_astar(ox,oy,w,h,sx,sy,tx,ty)` 只适合纯判定的静态格图。坐标均为整数，起点必须可通行。返回闭包，先执行 `step()`。三项数字结果依次为当前格 x、y 和需要判断的掩码。按 dx 再 dy 从 -1 到 1 排序，略过中心。下次调用 `step(pass)` 时只传掩码中可通行的位。返回 `true,cost` 后用无参调用依次获取终点到起点坐标。返回 `false` 表示不可达，无返回值表示无法安全处理或已结束。
- 存在依赖调试栈、字节码、函数局部变量或副作用的特殊模组时，可用进程环境变量 `CAMPFIRE_STOCK_SCRIPTS=1` 关闭编译适配。此开关保留 VM 与查询内核。仅在诊断进程中设置 `CAMPFIRE_VERIFY_QUERY=1` 可打印首次分组和短结果调用的数目。
- 保留 [3.1.1 的资源共享条件](../Campfire-3.1.1/README.md)。例如专服 768999、Linux x86-64 原生模式、启用多模组省内存或组合策略且通过内核能力检查。虚拟机与可变实体数据分开存储。
- 参考 [HyperCore Server 的公开说明](https://steamcommunity.com/sharedfiles/filedetails/?id=3843479810)和[专服发布说明](https://github.com/wangxu1428/DST-HyperSmooth-240FPS/releases/tag/server-v2.0.0-beta1)。实现独立，不提供对方的程序或安装器。

## 构建与检查

在 Linux x86-64 上准备 Git、Make、GCC、glibc 开发文件、binutils、Rust 1.88 或更新版本。进入本目录并使用尚不存在的输出目录。

```bash
bash build.sh campfire /tmp/campfire-312-build
```

脚本固定 [StarveJIT v1.2.12 源码](https://github.com/f1sherb0y/StarveJIT/tree/b238f7c615f1eea7d01355f233d0e7856ce90f18)，应用完整补丁，编译虚拟机、四种专服配置的加载器和资源库。不同工具链的文件摘要可能不同，面板只装载清单内确切的文件，不能把自编译库直接覆盖到运行目录。

分组索引默认启用。`DENSE_INDEX=0` 可构建关闭分组的版本。`CHECK_DENSE=1` 可同时对照两条路径的结果校验值。

在上述命令前加 `CHECK_QUERY=1` 可同时构建并运行 `query-bench.c` 的小型查询对照。程序使用固定提交的开源测试夹具，无需游戏，不会启动房间。默认关闭。

执行构建产物中的 `./probe workload.lua` 可以校验表长、字段变更、闭包和迭代。可选地将 `CAMP_SIMUTIL_PATH` 设为已安装的 768999 版 `simutil.lua` 的路径，检查原版与特化版的回调次序。仅对自己信任的脚本使用，此文件作为 Lua 代码执行。源码包不含游戏脚本。

在本机有相应的游戏文件时，也可以把 `CAMP_TREE_PATH`、`CAMP_COMPONENT_PATH`、`CAMP_TILE_PATH` 分别指向原版 `behaviourtree.lua`、`componentutil.lua` 和 `tilegroups.lua`。这些文件只在本地离线检查时使用。

独立 Rust 检查不需要游戏和网络。只将测试程序写入临时目录。

```bash
set -eu
dir=$(mktemp -d)
for module in spatial navigation grid astar gc events scripts; do
    rustc --edition 2021 --test -O "$module.rs" -o "$dir/$module"
    "$dir/$module" --quiet
done
```
