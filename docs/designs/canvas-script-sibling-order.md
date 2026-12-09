# Canvas 脚本同级排序

## 1. 基准与接入点

Unity `Transform.GetSiblingIndex` 返回对象在直接同级列表中的位置。`SetSiblingIndex` 改变同级位置，Hierarchy 和 Layout Group 体现新顺序。本规格将同级移动引入 MEgine Canvas 脚本，限定在当前运行场景的 Canvas 子层级。越界、失效返回值和提交时机按下文定义。[Unity GetSiblingIndex](https://docs.unity3d.com/6000.0/Documentation/ScriptReference/Transform.GetSiblingIndex.html) · [Unity SetSiblingIndex](https://docs.unity3d.com/6000.0/Documentation/ScriptReference/Transform.SetSiblingIndex.html)

| 当前实现 | 接入要求 |
| --- | --- |
| `crates/me-ecs/src/hierarchy.rs` 的 `sibling_sort_key` 按 `SiblingIndex`、`SiblingOrdinal`、实体索引排序。缺少索引时使用实体索引，缺少序号时使用 `usize::MAX`。`crates/me-editor/src/canvas_ops.rs` 的作者态同级组取同父、带 `LocalTransform` 的实体，再按该键排序。 | 使用同一成员口径和排序键。脚本返回排序后的位置。作者态拖放可以执行换父与事务，脚本移动只提交运行时同级索引。 |
| `crates/me-ui-bridge/src/canvas.rs` 构建层级时按该键排序，活动节点按层级进入布局和绘制列表，常规命中逆序扫描节点。Canvas 根的排序另外受相机顺序、渲染模式、Canvas Sorting Order 和深度影响。 | 重排后重建受影响视图的布局、绘制与拾取数据。沿用现有 Canvas 优先级、遮罩、射线、活动和交互过滤。 |
| `crates/me-script/src/sdk_behavior.d.ts`、`host_api.js`、`host_api/dispatch.rs`、`host_api/web_dispatch.rs` 提供脚本桥接。`host_api/staging.rs` 在成功回调结束后提交 `StagedOp`。当前桥接无同级索引接口。 | 为 QuickJS 和 Web 增加等价的索引读写，读使用宿主快照，写进入现有回调提交队列。 |
| `crates/me-editor/src/scene_ops.rs` 在 Play 前保存作者场景和事务历史，Stop 时恢复并清除 Game 指针输入。`crates/me-scene/src/format.rs` 捕获和恢复场景顺序。 | 复用现有 Play 恢复流程，运行态重排使用已有 `SiblingIndex`，无需新增场景字段。 |

## 2. 脚本接口

两个方法放在行为回调的 `ctx` 上。`target` 必须显式传入，当前行为所属对象可用 `ctx.entity` 指定。

```ts
getSiblingIndex(target: EntityId | null): number | null;
setSiblingIndex(target: EntityId | null, index: number): boolean;
```

- `target` 必须是当前运行场景的完整 `EntityId`，含实体代次。目标须有 `LocalTransform`、可解析的直接父节点和一条无环的存活父链，且至少一个祖先具有 `UiCanvas`。带 `UiCanvas` 的实体本身和场景根不接受调用。普通容器可作为目标。允许直接引用其他 Canvas 子层级中的有效目标，移动范围始终由目标的直接父节点决定。
- 同级组取直接父节点下所有存活且带 `LocalTransform` 的实体，包括失活节点、非可绘制容器和嵌套 Canvas 实体。子孙节点不占本组位置。索引是从 `0` 开始的连续位置。归档的稀疏、重复和缺失索引仍按现有排序键解析。
- `index` 必须是 JavaScript 安全整数，按目标组当前长度钳制到 `[0, n-1]`。负数移到首位，超大整数移到末位，小数、字符串、`NaN`、无穷和超出安全整数范围的值无效。移动先移除目标，再将它插到钳制后的最终位置。中间节点依次补位，其他成员的相对顺序及目标子树的内部顺序保持。单成员组的所有合法写入都解析为 `0`。
- 作用域有效的调用中，`null`、省略参数、错误句柄形状、陈旧代次、失效父链、范围外目标和无效 `index`，按读 `null` 或写 `false` 返回。该调用不入队、无逐次警告，不影响同一回调里的合法写入。回调令牌检查沿用现有宿主规则。
- 写入返回 `true` 表示通过调用时校验并入队。提交时重查目标实体、范围和该目标入队时的直接父节点。目标失效或换父时丢弃该条，再按顺序处理后续命令。提交时用现有成员重新取序并钳制。钳制后位置相同也返回 `true`，提交时跳过写入和排序失效通知。同一回调中的后续命令仍可改变该条命令提交时的位置，因此入队时也应保留同值命令。

## 3. 提交、画面与输入

1. 回调中的 getter 读取回调入口的已提交顺序。setter 暂存命令，回调内重复读得到同一结果。回调成功后，宿主按调用顺序提交。回调异常或被宿主中止时，该回调的暂存命令随之丢弃。下一回调读取最近提交顺序，宿主须刷新受影响父组的脚本快照。
2. 每条实际移动将受影响的同级组写成 `0..n-1` 的 `SiblingIndex`，完成整组更新后才对外可见。保留 `SiblingOrdinal` 和 `ParentEntity`。涉及布局驱动的父组按现有布局规则重算槽位。独立 Canvas 的优先级、已有 Layout Group Reverse 规则和裁剪规则仍适用。
3. 已开始路由的指针样本使用其进入时的帧。脚本触发的重排从提交后的下一次 Canvas 重建生效。受影响视图必须在下一次取绘制数据或路由下一条指针样本前完成重建，包括同一宿主帧内的连续输入。绘制与拾取使用同一重建版本。重排本身不派发 Click，已产生的 Click 也不重新定向。
4. 对已按下的按钮，若其捕获仍符合现有有效性规则，仅改排序时保留按下接收者，重建可以更新 Hover。抬起时用新帧做命中，只有抬起命中的有效按钮与按下接收者相同，才派发一次 Click。只交换前后层导致接收者变化时，抬起结束原捕获且双方都不 Click。失活、裁剪、模态切换等导致捕获无效时，沿用现有取消路由。此处沿用 `crates/me-ui-bridge/src/canvas_pointer.rs` 的捕获校验及 `crates/me-ui/src/pointer.rs` 的 `ButtonPointer` 判定。
5. Editor Play 和独立 Player 的脚本均可改当前运行场景。Editor Stop 恢复进入 Play 前的作者同级顺序、父子关系、事务历史和 dirty 状态。丢弃运行期尚未提交的命令、Canvas 重建失效标记、旧快照和指针捕获。重新 Play 从作者顺序重建，并重新获取实体句柄。Play 中的排序不创建作者态 Undo 项、场景修改或 Prefab Override。运行时脚本重载沿用当前 Play 场景顺序，只有 Stop 或场景重建才从作者数据恢复。

## 4. 画面与 Click 真值

夹具采用 Overlay、`320×200` 物理像素、DPR 1、Canvas 缩放 1，左上为原点。父节点 `P` 与 `Q` 都填满 Canvas。按钮以相同轴对齐的 `UiImage` 和 `UiButton` 构成，开启射线和交互。四种视觉状态都使用相同纯色。无文字、边框、透明度、遮罩、布局驱动、模态或其他输入遮挡。背景为不透明黑。坐标区间左闭右开，采样取内部像素，颜色是 8 位 RGBA。

| 父组 | 节点与初始排序键首项 | 物理矩形与颜色 |
| --- | --- | --- |
| `P` | `A=10`、`B=30`、`C=70` | `A` 红 `[32,112)×[48,112)`，`B` 蓝 `[64,144)×[48,112)`。`C` 失活。 |
| `Q` | `D=4`、`E=20` | `D` 绿 `[192,272)×[48,112)`，`E` 黄 `[224,304)×[48,112)`。 |

红为 `(255,0,0,255)`，蓝为 `(0,0,255,255)`，绿为 `(0,255,0,255)`，黄为 `(255,255,0,255)`，黑为 `(0,0,0,255)`。采样 `p=(80,80)`、`q=(240,80)` 为两个重叠点。`(40,80)` 恒红、`(136,80)` 恒蓝、`(200,80)` 恒绿、`(296,80)` 恒黄、`(160,80)` 恒黑。普通 Click 真值通过同一点新发左键按下和抬起读取，每组清空事件计数。记录 Click 的目标稳定 ID 和次数，截图读目标像素。每个用例从初始夹具开始，除非该行指定接续步骤。

| 编号 | 操作 | 必须得到的结果 |
| --- | --- | --- |
| CSO-01 | 初次布局后读取 `A/B/C` 与 `D/E`，在 `p`、`q` 各新点一次。 | 索引 `0/1/2` 和 `0/1`。`p` 蓝、Click `[B]`。`q` 黄、Click `[E]`。固定采样点符合上文。 |
| CSO-02 | `setSiblingIndex(B, -9007199254740991)`，提交并重建。 | `true`。`P=[B,A,C]`。`p` 红、Click `[A]`，`q` 黄、Click `[E]`。固定采样点颜色与 CSO-01 相同。 |
| CSO-03 | `setSiblingIndex(A, 9007199254740991)`，提交并重建。 | `true`。`P=[B,C,A]`，`A=2`。`p` 红、Click `[A]`。`q` 黄、Click `[E]`。 |
| CSO-04 | `setSiblingIndex(B, 1)`。另用仅含一个子节点的有效父组分别写 `-1`、`999`。 | 三次均为 `true`。原排序键与 Canvas 失效计数保持原值。单节点索引为 `0`。`p` 蓝、Click `[B]`。 |
| CSO-05 | 从 `A` 上运行的脚本调用 `setSiblingIndex(E, 0)`。 | `true`。`Q=[E,D]`，`P=[A,B,C]`。五个父引用保持原值。`q` 绿、Click `[D]`。`p` 蓝、Click `[B]`。 |
| CSO-06 | `p` 按下，确认捕获 `B`，提交 `setSiblingIndex(B, 0)`，再在 `p` 抬起。随后再完整点击 `p` 一次。 | 重建后 `p` 红、命中 `A`，抬起前捕获仍是 `B`，无排序导致的 Cancel。第一次抬起 Click `[]` 且释放捕获，下一次 Click `[A]`。按下和抬起可位于同一宿主帧的不同输入样本。 |
| CSO-07 | `p` 按下捕获 `B`，移 `C` 到首位，重建后在 `p` 抬起。 | `P=[C,A,B]`。`p` 仍蓝，Click `[B]` 恰一次，随后无捕获。 |
| CSO-08 | Play 中执行 CSO-02，再在 `p` 按下捕获 `A`，未抬起时 Stop。重进 Play，脚本启动时只读索引，先注入孤立抬起，再完整点击。 | Stop 恢复 `[A,B,C]`、稀疏键 `10/30/70` 与父引用，场景文件散列、历史和 dirty 保持 Play 前值。重进首帧 `p` 蓝，索引 `0/1/2`。孤立抬起 Click `[]`，新点击 `[B]`。 |
| CSO-09 | 查询及写入 `null`、省略参数、错误句柄、回收后复用索引的旧句柄、场景根、Canvas 根和失效父链目标。对有效 `B` 写 `1.5`、`"0"`、`NaN`、`Infinity`、`9007199254740992`。每组失败之后在同一回调合法移 `A` 到末位。 | 无效目标读 `null`、写 `false`。错误索引写 `false`。陈旧代次不会移动复用索引的新实体。合法写照常提交，`P=[B,C,A]`。QuickJS 与 Web 返回值和行为一致。 |
| CSO-10 | 同一回调先读 `B`，依次写 `B→0`、`C→0`，再读 `B`。下一回调读取全组。另起夹具在写后抛出异常。 | 回调内两次均读 `1`，两次写均为 `true`。下一回调读到 `[C,B,A]`，重建后 `p` 红、Click `[A]`。异常夹具保持 `[A,B,C]`，`p` 蓝、Click `[B]`。 |
| CSO-11 | 将 `A/B` 的原始键首项都设为 `30` 并使 `SiblingOrdinal(A)<SiblingOrdinal(B)`。`C` 保持失活并移除其 `SiblingIndex`，使其实体索引大于 `30`。读取后移 `B→0`。 | 初始读 `0/1/2`，`p` 蓝。随后 `P=[B,A,C]`，同级键为 `0/1/2`，原 `SiblingOrdinal` 保留。`p` 红、Click `[A]`。 |
| CSO-12 | 在独立夹具给 `P` 配置无反转的 Horizontal Layout Group，`A/B` 固定宽 80，间距 0，左对齐，`C` 保持失活。比较 `B→0` 前后的槽位与第一个槽位中心。 | 槽位由 `[A,B]` 变为 `[B,A]`，第一个槽中心由红变蓝，新点击由 `[A]` 变为 `[B]`。画面和拾取须同时变化。 |
| CSO-13 | 用宿主级夹具在入队后、提交前分别移除 `B` 或将其换到 `Q`，队列内另含 `A→2`。 | `B` 的命令被丢弃，`A` 命令按提交时 `P=[A,C]` 钳制并得到 `[C,A]`。若 `B` 存活于 `Q`，它在 `Q` 的位置由夹具的换父决定。 |

程序接入后，以 QuickJS 与 Web 的共享脚本夹具校验索引和 Click 序列。Editor Play/Stop 隔离由 Editor 无头回放验证，Player 使用离屏表面验证画面与输入同步。验收抓帧和事件记录写入 `tmp/docs-artifacts/task_6106bc8e/`。像素和 Click 期望值取本表。
