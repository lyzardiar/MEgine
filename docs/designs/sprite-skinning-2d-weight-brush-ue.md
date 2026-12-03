# 2D Sprite 蒙皮权重笔刷 Scene 状态图例

任务 `task_a0b4f719`。依据[权重笔刷规格](sprite-skinning-2d-weight-brush.md) §1、§4、WB-05，冻结于 `origin/agentcrew/task_3ad18886@979c114`。沿用 [Sprite Skin 2D 界面](sprite-skinning-2d-ue.md)的组件折叠区和 Scene 2D 叠加层。

## 1. 入口与控件

在 Edit Mode 的 Scene 2D 选中一个蒙皮实体。展开组件 Inspector 的 `Sprite Skin 2D`，在现有 `Show Bones` 和 `Mesh Wire` 下方放置 `Paint Weights`。入口始终可见，禁用时在下一行显示原因。激活后按钮显示 `Exit Paint Weights`，原位展开参数，Scene 状态区同步显示当前骨骼名称、ID 和工具状态。

| 顺序 | 控件 | 显示与操作 |
| --- | --- | --- |
| 1 | `Paint Weights` | 点击进入，激活后点击同一按钮退出。有笔画时退出会先取消整笔。 |
| 2 | `Joint` | 下拉选项和当前值均显示名称及 ID，如 `Forearm (#2)`。以 `joint_id` 选中，同名骨骼可按 ID 区分。进入时沿用当前 Rig 中仍有效的骨骼选择，否则选中列表首项。 |
| 3 | `Mode` | `Add`、`Subtract` 二选一，选中项同时有选中标记和文字。 |
| 4 | `Radius` | 数值框，整数 `1..=256`，默认 `8`，单位 `px`，以源切片像素计。 |
| 5 | `Strength` | 数值框，`0..=100%`，默认 `50%`，单位 `%`。 |

面板宽度 `≥ 240` 逻辑像素时，半径与强度同行。`< 240` 时，入口、骨骼、模式、半径、强度各占一行，标签与字段可继续上下堆叠。下拉菜单约束在可见区域，必要时纵向滚动。长名称可省略中段，ID 和完整名称分别通过固定后缀和展开详情读取。错误文字换行。沿组件已有滚动区和焦点规则操作，Tab 按表中顺序可达每个控件，聚焦项滚动至可见，保留单位和完整点击区。菜单、文本字段和工具栏消费各自的点击，笔画从未被覆盖的 Scene 内容区起笔。验收取 `220` 逻辑像素宽，并在 `239`／`240` 两侧检查切换。

## 2. Scene 视觉语法与状态图例

标记定位于绑定态顶点。笔刷以源切片像素生成悬停圆或笔画扫掠区域，范围、顶点和指针反投影使用同一映射。拖动时显示整条路径各段扫掠区域的并集外轮廓。相机缩放、父子变换、翻转、切片 pivot 和 PPU 变化时重新投影，非均匀变换后保留投影形状。裁剪于 Scene 内容区，叠加层位于场景画面之上、工具栏和弹层之下。绘制辅助层只进入 Scene。

| 图例符号 | 在 Scene 中的含义 |
| --- | --- |
| `•` 实心圆 | 当前顶点，用 `vN 数值` 显示当前目标权重。 |
| `○` 空心圆 | 位于范围内或边界、预计保持原值的顶点。边界贡献为零。 |
| `◆` 实心菱形 | 预计变化，用 `vN 旧值 → 预测值` 显示目标权重。 |
| 虚线闭合轮廓 | 悬停单点的范围。 |
| 实线闭合轮廓 | 当前整笔的范围。 |

标记和细线加高对比描边，图形与线型在灰度下可区分。状态区显示模式、骨骼名称和 ID，以及 `N vertices will change`，计数使用实际有改动的顶点。可见空间不足或顶点重叠时将明细放入 Scene 内的状态明细区，按顶点索引升序列出，必要时纵向滚动。普通数值可显示至三位小数并去尾零，若舍入使不同的旧值和预测值相同，增加显示精度。预测图形和数值读取正式笔画计算结果。

| 状态 | 触发与可见反馈 |
| --- | --- |
| 进入工具 | 点击 `Paint Weights`，参数展开，Scene 显示所选骨骼和 `Ready`。指针仍在 Inspector 时，Scene 只有绑定态顶点及当前数值。 |
| 悬停 | 指针移入 Scene 内容区，显示虚线闭合轮廓、单点预测和变化数。指针离开时清除该预测并显示当前权重。 |
| 拖动 | Scene 内容区内左键按下并捕获指针。轮廓切换为实线，按整笔更新菱形、数值和变化数。笔下锁定骨骼、模式、半径、强度和权重基准。有效绘制的左键优先于选取实体和拖动骨骼。释放时提交与最后预测一致的结果，有变化时对应一个 Rig 历史节点。 |
| 取消 | 活动笔画按 Esc，清除整笔轮廓、菱形及预测箭头，恢复笔下前权重，显示 `Stroke canceled` 并释放指针捕获。取消帧即便指针静止在有效区也保持已恢复的状态，下次指针移动才刷新悬停预测。失焦、离开视口、切实体／Rig／骨骼、进入 Play 或切换工具也取消。无活动笔画时 Esc 退出工具。 |
| 非法禁用 | `Paint Weights` 显示禁用，原因紧邻入口，活动工具遇到该状态时同步显示在 Scene 状态区。清除所有笔刷范围与预测标记，左键无法起笔。非法草稿示例为 `InvalidWeights · v0 · joint #1`，实际显示校验反馈的顶点和关节。 |

| 禁用条件 | 就地提示 |
| --- | --- |
| Play 或当前并非 Scene 2D | `Paint Weights requires Edit Mode` 或 `Open Scene 2D to paint weights` |
| 选择不满足条件、组件禁用或源引用无效 | `Select one Sprite Skin 2D entity`、`Enable Sprite Skin 2D`、`Assign a valid Sprite` 或 `Assign a valid Rig` |
| 无有效目标骨骼 | `Select a valid joint`，骨骼列表为空时显示 `No valid joints in Rig` |
| 投影不可逆 | `Cannot project brush · check Sprite transform` |
| Rig 草稿非法 | `InvalidWeights` 加校验定位，沿用现有 Rig Inspector 诊断与修复入口。 |

## 3. 固定笔画对照

使用 `TwoJointArm.spriterig.ron` 夹具、`Forearm (#2)`、`Add`、`Radius 8 px`、`Strength 50%`。笔画从切片 `(0,0)` 到 `(8,0)`。下表中的标记符号与 §2 对应，权重为目标骨骼权重。

| 状态 | 轮廓和计数 | 顶点明细 |
| --- | --- | --- |
| 进入工具 | 无轮廓，`Ready` | `• v0 0`、`• v1 0.5`、`• v2 1`、`• v3 0`、`• v4 0.5`、`• v5 1` |
| 悬停起点 | 虚线圆，圆心 `(160,80)`，半径 `20 px`，`1 vertex will change` | `◆ v0 0 → .5`、`○ v1 0.5`、`○ v3 0`，`v2`、`v4`、`v5` 显示当前值。 |
| 拖至终点 | 实线胶囊轮廓，半圆圆心 `(160,80)` 和 `(180,80)`，半径 `20 px`，切线在 `y=60`、`y=100`，`2 vertices will change` | `◆ v0 0 → .5`、`◆ v1 .5 → .75`、`○ v2 1`、`○ v3 0`、`○ v4 0.5`、`• v5 1` |
| 在终点按 Esc | `Stroke canceled`，无范围轮廓 | 六个顶点恢复进入工具时的实心圆和当前值。 |
| 注入非法草稿 | 禁用入口及 `InvalidWeights` 定位，显示当前测试故障的顶点／关节 | 无预测轮廓、菱形或变化箭头。 |

## 4. WB-05 离屏验收

使用共享验证单 `task_32427295` 冻结的 Release Editor、CLI、Player 和适配器，复用 WB-04 所用候选与产物指纹。离屏路径走正式 Inspector 和 Scene 输入，先点击入口取进入工具帧，再悬停、拖动并按 Esc 取对应帧，最后在工程副本注入非法草稿并捕获禁用帧。

```powershell
$candidate = 'tmp/shared-release-candidates/<shortSha>'
crew-build -- python scripts/verify-sprite-skin-weight-brush.py --binary-dir $candidate --out tmp/docs-artifacts/task_32427295/weight-brush
```

- 核对候选输出的 `scene/hover.png`、`scene/drag.png`、`scene/cancel.png`、`scene/invalid.png` 与 §3，结合 `report.json` 核对状态、UI 尺寸、顶点索引及 `before`／`after`。首次激活帧和窄栏操作证据由同一候选补采。窄栏以实际输入选中 `Forearm (#2)`，切换模式，编辑半径与强度，随后用夹具参数复现固定笔画。
- 确认在灰度下仍能凭虚线或实线、圆或菱形及数值辨认悬停、拖动与取消。非法态可读出具体原因，预测元素消失。Game 离屏帧无权重辅助元素，沿用 WB-04 的 Editor Game／Player 逐像素对账。
- 记录冻结候选提交和产物指纹、执行命令、适配器、设备尺寸和分项实测结论。原始证据留在 `tmp/docs-artifacts/`。
