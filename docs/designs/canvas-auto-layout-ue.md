# Canvas 自动布局的 Inspector 与 Scene 编辑交互 UE 规格书

- **任务编号**：`task_87472a7e`
- **上游系统规格**：[canvas-auto-layout.md](canvas-auto-layout.md)（`task_6ff98eb9`，提交 `b103013`）
- **关联界面基线**：[canvas-2d-editor-ue.md](canvas-2d-editor-ue.md) · [canvas-render-modes-and-input-ue.md](canvas-render-modes-and-input-ue.md) · [unity-editor-alignment.md](unity-editor-alignment.md)
- **本地交互线框图（存放于 `tmp/`，不入库）**：
  - 容器与子项检视器及挂载入口：`tmp/docs-artifacts/canvas-auto-layout-ue/01-inspector-groups-and-element.svg`
  - 受控轴分流、Scene 手柄过滤与无损恢复：`tmp/docs-artifacts/canvas-auto-layout-ue/02-driven-axes-and-scene-gizmos.svg`
  - 多视口重排裁剪、反向重叠顺序与 `200px` 窄栏：`tmp/docs-artifacts/canvas-auto-layout-ue/03-viewport-reflow-overlap-and-narrow.svg`

---

## 1. 设计范围、模块拆分与公共视觉约定

### 1.1 核心交互目标

本规格严格承接 [canvas-auto-layout.md](canvas-auto-layout.md) 的两遍确定性求解与“运行时仅写共享 `CanvasNode`、严禁回写作者 `RectTransform`”原则，定义以下编辑器交互契约：
1. **添加与切换容器**：沿用现有 `UI` 创建菜单、`+ Add Component` 与组件标题栏菜单挂载 `UiLayoutGroup`（`Horizontal` / `Vertical` / `Grid` 互斥切换）及可选子项 `UiLayoutElement`。
2. **明确受布局控制的轴（Driven Axes）**：按直接父容器类型与 `child_control_width / height` 开关精确区分受控只读轴与自由可编辑轴，同步联动 `Fold_Rect` 字段态与 Scene `RectTool` 手柄。
3. **子项排序、激活跳过与反向排列重叠规则**：通过 `Hierarchy` 拖拽／按钮调整 `SiblingIndex`；明确 `reverse_arrangement` 仅翻转主轴排布位置，重叠子项的画家绘制与点击命中顺序始终遵循 `Hierarchy` 顺序。
4. **同源预览与无损恢复手动编辑**：Scene 与 Game 视口共用 `CanvasNode` 矩形驱动绘制、裁剪与命中；明确取消勾选容器 `Enabled`、移除组件、开启 `Ignore Layout`、`Ctrl+Z / Ctrl+Y`、视口缩放及 `Play / Stop` 下作者 `RectTransform` 的零污染恢复规则，并与显式“固化当前布局”命令严格隔离。

### 1.2 源码模块落位与行数门禁预算（严守 [check-arch.py](../../scripts/check-arch.py) 单文件 `<= 600` 行）

当前 `panels.rs`（`603` 行）与 `rect_tool.rs`（`575` 行）已接近架构门禁软上限，新增布局编辑交互必须按独立子模块拆分，仅在原入口做轻量函数委托：

| 职责模块 | 源码落位与拆分路径 | 职责边界 |
| --- | --- | --- |
| 容器与子项创建菜单 | [canvas_menus.rs](../../crates/me-editor/src/canvas_menus.rs) · [canvas_ops.rs](../../crates/me-editor/src/canvas_ops.rs) | 扩展 `UI` 创建子菜单、`Component > Layout` 子菜单及 `MoveSiblingUp / Down` 动作。 |
| 布局检视器与受控 `Fold_Rect` | 新增 `crates/me-editor/src/canvas_layout_ui.rs`（由 [inspector_2d.rs](../../crates/me-editor/src/inspector_2d.rs) 委托） | 渲染 `Fold_LayoutGroup`、`Fold_LayoutElement`、受控 `Fold_Rect` 逐轴锁定态、九宫对齐器及 `200px` 窄栏折行。 |
| 检视器命令、校验与固化事务 | 新增 `crates/me-editor/src/canvas_layout_actions.rs`（由 [inspector_2d_actions.rs](../../crates/me-editor/src/inspector_2d_actions.rs) 委托） | 处理类型无损切换、数值钳制、可选 `Option<f32>` 开关、组件移除及显式 `Bake Current Layout to Children` 批量事务。 |
| Hierarchy 微章委托 | [canvas_binding_ui.rs](../../crates/me-editor/src/canvas_binding_ui.rs) (`badge`) | 为容器追加 `HBox` / `VBox` / `Grid` 微章，为受控／脱离子项追加 `Ignore` / `Flex` / `Elem` 微章，零膨胀 `panels.rs`。 |
| Scene 布局辅助线与手柄过滤 | 新增 `crates/me-editor/src/rect_tool_layout.rs`（由 [rect_tool.rs](../../crates/me-editor/src/rect_tool.rs) 委托） | 绘制容器内边距虚线框（Padding Box）、槽位参考线、装饰胶囊，并按逐轴受控矩阵过滤 `RectTool` 可拖拽手柄。 |
| 离屏自动化验收 | 新增 `crates/me-editor/src/headless_canvas/auto_layout.rs` | 实现 `--verify-canvas-auto-layout`，覆盖 `L1`–`L12` 全部检视器、视口、命中、撤销与窄栏断言。 |

### 1.3 视觉令牌与装饰节点约定

- 复用 `theme_ext::pk`：主交互强调色 `pk::PINK (#F0507A)`、画布与内边距引导色 `pk::IC_CANVAS (#38BDF8)`、选中外框 `pk::RECT_OUTLINE (#FF8E26)`、**受布局驱动（Driven）边框／标识色 `pk::WARN (#F5A524)` 配深底 `#181A22`**、有效弹性／可编辑解锁提示 `pk::OK (#2FBF71)`、非法输入错误 `pk::ERR (#F04D58)`。
- 所有按钮、选择器、九宫格瓦片及视口辅助线内的纯展示子节点名称**必须包含 `"::"`**（如 `"LayoutAlign_3::dot"`、`"RectDrivenBanner::lbl"`、`"scene_view::layout::<bits>"`），确保点击命中与拖拽穿透不吞事件。

---

## 2. 添加容器、组件挂载与互斥切换交互

### 2.1 创建与挂载入口矩阵

| 入口路径 | 菜单项与控件节点 ID | 目标前置条件 | 生成／挂载结果（单笔 `TransactionBatch`） |
| --- | --- | --- | --- |
| `GameObject > UI` / `Hierarchy + > UI` / `Scene 右键 > UI` | `CreateUiHBoxBtn ("Horizontal Group")`<br/>`CreateUiVBoxBtn ("Vertical Group")`<br/>`CreateUiGridBtn ("Grid Group")` | 任意状态（若当前选中不在 `Canvas` 下且场景无激活 `Canvas`，自动先创建根 `Canvas`） | 新建含 `RectTransform`（默认 `stretch_rect` 或在父布局下为 `[200, 120]`）、半透底板 `UiImage` 与对应 `UiLayoutGroup` 的容器节点，自动选中并切至 `RectTool (T)`。 |
| `+ Add Component > Layout`（或顶栏 `Component > Layout`） | `Add2D_LayoutHorizontal`<br/>`Add2D_LayoutVertical`<br/>`Add2D_LayoutGrid` | 当前检视实体挂载 `RectTransform` | 若未挂 `UiLayoutGroup`：挂载对应 `LayoutGroupKind` 默认实例；**若已挂 `UiLayoutGroup`：执行无损类型切换**（保留公共 `enabled`、`padding`、`child_alignment`），不报错、不产生双组件。 |
| `+ Add Component > Layout` | `Add2D_LayoutElement ("Layout Element")` | 当前检视实体挂载 `RectTransform` 且**未挂载 `UiCanvas` 根**（画布根上该项置灰，提示 `"Canvas root is not arranged by a parent group"`） | 挂载 `UiLayoutElement::default()`（`ignore_layout = false`，6 个尺寸字段初始为 `None`），自动展开 `Fold_LayoutElement`。 |
| 受控子项 `Fold_Rect` 快捷入口 | `RectEditPrefSizeBtn ("Edit Preferred Size")` | 子项处于 `Horizontal / Vertical` 尺寸受控态 | 若未挂 `UiLayoutElement`：自动挂载并将当前受控轴的 `preferred_*` 初始化为 `Some(max(0.0, rect.size_delta[axis]))`；若已挂：确保对应受控轴 `preferred_*` 启用并聚焦其输入框。 |

### 2.2 同节点容器类型无损切换规则

在 `Fold_LayoutGroup` 内切换 `LayoutKindPickBtn`（`Horizontal` ↔ `Vertical` ↔ `Grid`）或通过 `Add Component` 选择另一容器类型时：
1. **公共字段 100% 保留**：`enabled`、`padding { left, right, top, bottom }`、`child_alignment` 原样继承至新变体。
2. **同构参数映射与草稿记忆**：
   - `Horizontal` ↔ `Vertical` 互切时：完整保留 `spacing`、`reverse_arrangement`、`child_control_width/height` 与 `child_force_expand_width/height`。
   - 切入 `Grid` 时：`Grid.spacing` 默认继承 `[linear_spacing, linear_spacing]`，`cell_size` 默认 `[100.0, 100.0]`；编辑器在会话期 `EditorState` 按实体缓存最近一次线性／网格专属草稿，同一会话内来回切换 `Horizontal -> Grid -> Horizontal` 不丢失此前调好的 `Control/Expand` 组合，且每次切换均为单笔 `Edit::LayoutGroup` 事务，支持 `Ctrl+Z` 精确回退。

---

## 3. Inspector 容器与子项配置面板规范

### 3.1 `Fold_LayoutGroup` 字段布局与状态表

组件标题栏固定为 `Fold_LayoutGroup`（显示动态标题 `"Horizontal Layout Group"` / `"Vertical Layout Group"` / `"Grid Layout Group"`，图标 `ic::LAYOUT_GRID`，色彩 `pk::IC_CANVAS`），右侧挂载菜单按钮 `CompMenu_LayoutGroup ("⋮")`。

```text
▾ ⊞ Horizontal Layout Group                                    [⋮]
  [x] Enabled                        Layout Kind  [Horizontal   ▾]
  Padding       [L  8 ] [R  8 ]
                [T  4 ] [B  4 ]
  Spacing       [8            ]
  Child Align   [■][□][□]
                [▣][□][□]  Middle Left
                [□][□][□]
  [ ] Reverse Arrangement
      Flips visual slot order only; draw & hit order follow Hierarchy
  Control Size  [x] Width    [x] Height
  Force Expand  [ ] Width    [x] Height
  ┌──────────────────────────────────────────────────────────────┐
  │ Inner: 564 × 32 px · 3 active children (1 inactive skipped)  │
  └──────────────────────────────────────────────────────────────┘
```

| 字段与控件节点 ID | 适用模式 | 默认值与合法域 | 非法输入与边界反馈 |
| --- | --- | --- | --- |
| `LayoutGroupEnableToggle` | 全部 | `true` | 置为 `false` 时标题旁显示 `"(Disabled)"` 灰字，下方参数保留可查看／可改，当帧所有子项立即还原各自作者 `RectTransform`。 |
| `LayoutKindPickBtn` | 全部 | `Horizontal` / `Vertical` / `Grid` | `OpenMenu::CanvasPicker` 三选一，单笔 `Edit::LayoutGroup` 提交。 |
| `CanvasEdit_LayoutPadLeft / Right / Top / Bottom` | 全部 | `0.0`（有限且 `>= 0.0`） | 键入负数提交时自动钳制为 `0.0` 并在底部短暂显示 `LayoutClampHint ("⚠ Negative padding clamped to 0")`；键入非数字标红 `pk::ERR` 拒绝覆盖。 |
| `LayoutAlign_0..LayoutAlign_8` | 全部 | `0` (`UpperLeft`) | `3×3` 九宫方位按钮（序：`UpperLeft, UpperCenter, UpperRight, MiddleLeft, MiddleCenter, MiddleRight, LowerLeft, LowerCenter, LowerRight`），激活格描边 `pk::IC_CANVAS` + 实心圆点，右侧同步显示可读名称。 |
| `CanvasEdit_LayoutSpacing` | `Horizontal` / `Vertical` | `0.0`（有限且 `>= 0.0`） | 负值钳制为 `0.0`。 |
| `LayoutReverseToggle` | `Horizontal` / `Vertical` | `false` | 下方常驻说明节点 `LayoutReverseHint`：`"Flips visual slot order only; draw & hit order follow Hierarchy"`。 |
| `LayoutCtrlWidthToggle` / `LayoutCtrlHeightToggle` | `Horizontal` / `Vertical` | `true` / `true` | 决定直接子项对应尺寸轴是否进入 Driven 只读态（详见第 4 节）。 |
| `LayoutExpandWidthToggle` / `LayoutExpandHeightToggle` | `Horizontal` / `Vertical` | `false` / `false` | 当某轴 `Control == false` 时，同轴 `Force Expand` 勾选框视觉半透置灰并附提示 `"(Requires Control Size)"`（序列化值保留不清零）。 |
| `CanvasEdit_LayoutCellX` / `CanvasEdit_LayoutCellY` | `Grid` | `100.0` / `100.0`（有限且 `> 0.0`） | 输入 `<= 0` 提交时钳制为 `1.0` 并显示琥珀提示 `"⚠ Cell Size must be > 0 (clamped to 1)"`。 |
| `CanvasEdit_LayoutGridSpaceX` / `CanvasEdit_LayoutGridSpaceY` | `Grid` | `0.0` / `0.0`（有限且 `>= 0.0`） | 负值钳制为 `0.0`。 |
| `LayoutStartCornerPickBtn` | `Grid` | `Upper Left` | 四选一：`Upper Left` / `Upper Right` / `Lower Left` / `Lower Right`。 |
| `LayoutStartAxisPickBtn` | `Grid` | `Horizontal` | 二选一：`Horizontal`（行优先填充）/ `Vertical`（列优先填充）。 |
| `LayoutConstraintPickBtn` + `CanvasEdit_LayoutConstraintCount` | `Grid` | `Flexible`（固定数默认 `2`，`>= 1`） | `Flexible` 时右侧整数框置灰显示 `"Auto"`；选 `Fixed Column Count` 或 `Fixed Row Count` 时激活整数框，输入 `< 1` 钳制为 `1`。 |
| `LayoutRuntimeSummary` / `LayoutOverflowHint` | 全部 | 运行期只读 | 实时展示扣减内边距后的 `Inner: <w> × <h> px`、参与排布激活子项数、跳过的隐藏／`Ignore` 子项数及 `Grid` 实际 `cols × rows`；当内容包络超出 `inner_size` 时追加 `LayoutOverflowHint`（若当前或祖先启用 `UiImage.clip_children`，显示 `"⚠ Content overflows container (clipped by UI Image)"`，否则显示 `"ℹ Content overflows container bounds"`）。 |

**`CompMenu_LayoutGroup ("⋮")` 下拉菜单项**：
1. `LayoutMenu_Reset ("Reset to Defaults")`：重置当前 `kind` 下全部参数为默认值（单笔可撤销事务）。
2. `LayoutMenu_BakeToRects ("Bake Current Layout to Children & Disable")`：**显式固化命令**（详见第 5.3 节）。
3. `LayoutMenu_Remove ("Remove Component")`：写入 `Edit::LayoutGroup(None)`，所有子项立即无损恢复原作者 `RectTransform`。

### 3.2 `Fold_LayoutElement` 子项覆盖面板与状态表

组件标题栏固定为 `Fold_LayoutElement ("Layout Element")`，右侧带 `CompMenu_LayoutElement ("⋮")`（含 `Reset` 与 `Remove Component`）。

| 控件节点 ID | 对应字段 | 交互行为与状态提示 |
| --- | --- | --- |
| `LayoutElemIgnoreToggle` | `ignore_layout: bool` | 勾选为 `true` 时，当前节点立即脱离父 `UiLayoutGroup` 槽位与间距，跳回自身作者 `RectTransform`；下方 6 行尺寸覆盖折叠置灰并显示 `LayoutElemIgnoredNote ("Element ignores parent layout; authored RectTransform is active")`。 |
| `LayoutElemMinWToggle` + `CanvasEdit_LayoutMinW`<br/>`LayoutElemMinHToggle` + `CanvasEdit_LayoutMinH` | `min_width / min_height: Option<f32>` | 未勾选（`None`）时输入框只读暗显回退值（叶子显示 `"Auto (0)"`，嵌套容器显示 `"Measured (<v>)"`）；勾选（`Some`）时默认填入当前回退值并开放 `>= 0.0` 编辑。 |
| `LayoutElemPrefWToggle` + `CanvasEdit_LayoutPrefW`<br/>`LayoutElemPrefHToggle` + `CanvasEdit_LayoutPrefH` | `preferred_width / preferred_height: Option<f32>` | 未勾选（`None`）时暗显回退值（叶子显示 `"Rect (<size_delta>)"`，嵌套容器显示 `"Measured (<v>)"`）；勾选后覆盖首选尺寸。当 `preferred < min` 时显示细灰提示 `"Effective preferred clamped to Min (<min>)"`。 |
| `LayoutElemFlexWToggle` + `CanvasEdit_LayoutFlexW`<br/>`LayoutElemFlexHToggle` + `CanvasEdit_LayoutFlexH` | `flexible_width / flexible_height: Option<f32>` | 未勾选（`None`）时暗显父容器回退权重（`child_force_expand == true` 显示 `"Group (1)"`，否则 `"Off (0)"`）；勾选后按显式权重 $f_i \ge 0$ 分配剩余空间（设为 `Some(0.0)` 可在父开启 `Force Expand` 时单独禁止该子项拉伸）。 |
| `LayoutGridIgnoreHint` | 诊断提示 | 当 `ignore_layout == false` 且直接父容器为启用态 `Grid Layout Group` 时显示琥珀提示：`"ℹ Size overrides ignored while parent is Grid Layout Group (Cell <cw>×<ch>); values preserved."` |

---

## 4. 受布局控制的轴识别（Driven Axes）与子项排序交互

### 4.1 受控判定条件与逐轴锁定矩阵

设当前检视实体为 $E$（含 `RectTransform` 且未挂载独立 `UiCanvas`）。当且仅当满足以下全部条件时，$E$ 处于**受父布局驱动态（Layout-Driven）**：
1. $E$ 的直接父实体 $P$ 存在且挂载 `UiLayoutGroup { enabled: true, kind, .. }`；
2. $E$ 自身处于场景激活态（`EditorState::is_entity_active(app, E) == true`）；
3. $E$ 未挂载 `UiLayoutElement`，或 `UiLayoutElement.ignore_layout == false`。

在受控态下，`Fold_Rect` **严禁将所有字段粗暴一刀切锁死**，必须按以下逐轴矩阵精确分流受控只读轴（显示 `CanvasNode` 实时求解值，描边 `pk::WARN` 半透底，前缀 `🔗`，禁止直接键入改写作者值）与自由可编辑轴（读写作者 `RectTransform`）：

| 父容器状态与开关组合 | `RectAnchorPresetBtn` 与 `Anchor Min / Max` | `Pos X` / `Pos Y`（含拉伸态 `Left/Right/Top/Bottom`） | `Width` (`RectWidth`) | `Height` (`RectHeight`) | `Pivot X / Y` 与 `Rotation Z` |
| --- | --- | --- | --- | --- | --- |
| **未受控**（无父组 / 父 `Enabled=false` / 子 `Ignore=true` / 子 `Inactive`） | **可编辑** | **可编辑**（读写作者偏移／边距） | **可编辑** | **可编辑** | **可编辑** |
| **`Horizontal / Vertical`**<br/>`Control W = true, Control H = true` | **受控锁定** | **双轴受控锁定**（实时显示运行期相对位置） | **受控锁定**（显示 `CanvasNode` 实时宽） | **受控锁定**（显示 `CanvasNode` 实时高） | **可编辑**（决定局部原点与绕轴旋转） |
| **`Horizontal / Vertical`**<br/>`Control W = false, Control H = true` | **受控锁定** | **双轴受控锁定** | **可编辑**（直接读写 `rect.size_delta.x`）* | **受控锁定**（显示 `CanvasNode` 实时高） | **可编辑** |
| **`Horizontal / Vertical`**<br/>`Control W = true, Control H = false` | **受控锁定** | **双轴受控锁定** | **受控锁定**（显示 `CanvasNode` 实时宽） | **可编辑**（直接读写 `rect.size_delta.y`）* | **可编辑** |
| **`Horizontal / Vertical`**<br/>`Control W = false, Control H = false` | **受控锁定** | **双轴受控锁定** | **可编辑**（读写 `size_delta.x`）* | **可编辑**（读写 `size_delta.y`）* | **可编辑** |
| **`Grid`**（任意配置） | **受控锁定** | **双轴受控锁定** | **受控锁定**（强制显示 `cell_size.x`） | **受控锁定**（强制显示 `cell_size.y`） | **可编辑** |

> \* **未受控尺寸轴遇到原拉伸锚点（`anchor_min[axis] < anchor_max[axis]`）的处理**：根据规格 §2.2 第 1 条，当 `child_control_<axis> == false` 时，子项在该轴使用自身 `RectTransform` 相对父容器求得的尺寸。若该子项此前被设为拉伸锚点，`Fold_Rect` 在该未受控轴展示实时求得尺寸并提供内联按钮 `RectConvertPointAnchorBtn ("Use Fixed Size")`（点击后将该轴 `anchor_min[axis] = anchor_max[axis] = 0.5` 并将当前有效宽／高写入 `size_delta[axis]`，合并为单笔可撤销事务），使用户无需先关父容器即可改为固定像素尺寸。

### 4.2 受控横幅 `RectDrivenBanner` 与作者原值保真展示

当 $E$ 处于受控态时，在 `Fold_Rect` 顶部插入 `RectDrivenBanner`：
1. **标题与受控轴清单**：
   - 全轴受控：`"🔗 Driven by '<ParentName>' (<Kind>) — Pos X/Y, Width, Height"`
   - 单轴解锁（如 `Control W = false`）：`"🔗 Driven by '<ParentName>' (<Kind>) — Locked: Pos X/Y, Height · Editable: Width"`
2. **作者原值透明可查**：在受控宽高行下方以 `10.5px pk::MUTED` 显示只读保真行 `RectAuthoredSummary`：`"Authored Rect preserved: Pos (<px>, <py>) · Size (<sw>, <sh>)"`，向用户直观证明视口缩放没有篡改底层场景数据。
3. **双快捷动作按钮**：
   - `RectSelectLayoutParentBtn ("Select Parent")`：在 Hierarchy 与 Inspector 立即跳转选中父容器 $P$。
   - `RectEditPrefSizeBtn ("Edit Preferred Size")`：仅在父为 `Horizontal / Vertical` 且至少一轴 `Control == true` 时显示，一键挂载或跳转至 `Fold_LayoutElement` 编辑首选尺寸。

### 4.3 调整子项顺序、激活态跳过与 `Reverse Arrangement` 重叠契约

1. **调整子项顺序的三种等价入口**（均调用 `canvas_ops::apply_sibling_order` 提交 `"Reorder Siblings"` 事务，不改子项 `RectTransform`）：
   - **Hierarchy 拖拽重排**：拖拽子项行在同父兄弟间上下插入（`drop_sibling`），蓝色插入线实时指示目标槽位。
   - **Inspector 快捷排序行**：当检视受控子项时，`RectDrivenBanner`（或 `Fold_LayoutElement` 顶部）提供紧凑排序行 `LayoutSiblingOrderRow`：显示 `"Slot #<k> of <N>"` + 按钮 `LayoutMovePrevBtn ("↑ Earlier")` 与 `LayoutMoveNextBtn ("↓ Later")`（首尾边界自动置灰）。
   - **键盘快捷键**：聚焦 `Hierarchy` 时按 `Alt+Up` / `Alt+Down`（调用 `state.move_sibling(app, -1 / +1)`），布局槽位当帧重排，`Ctrl+Z` 一步还原。
2. **禁用子项与 `Ignore Layout` 跳过反馈**：
   - 取消勾选子项 Inspector 顶部的实体激活框（`SceneActive(false)`，如夹具中的 `BtnHidden`）或勾选 `Ignore Layout`（如 `BadgeIgnore`）后，父容器当帧回收其槽位与间距，后续兄弟无跳变顺移补位。
   - `Hierarchy` 右侧微章（`canvas_binding_ui::badge`）同步反映角色：启用态容器显示 `"HBox"` / `"VBox"` / `"Grid"`（同时开启裁剪显示 `"Grid·Clip"`，禁用容器显示灰字 `"HBox·Off"`）；`ignore_layout == true` 子项显示琥珀色 `"Ignore"`；显式设置 `flexible > 0` 的子项显示绿色 `"Flex"`。
3. **`Reverse Arrangement` 下重叠子项的画家绘制与命中顺序不变式**：
   - 当 `Horizontal` 或 `Vertical` 开启 `reverse_arrangement = true`，且相邻子项因局部旋转（如两枚 `60×60` 子项绕中心旋转 `45°` 在交界点重叠）或未裁剪子装饰越界而发生像素重叠时：
     - **排布位置反转**：`SiblingIndex(0)` 排在主轴末端（右／下），`SiblingIndex(1)` 排在主轴起端（左／上）。
     - **绘制与命中顺序不反转**：`CanvasFrame::rebuild` 仍严格按 `sibling_sort_key` 升序发射 `CanvasNode`，因此 **`SiblingIndex(0)` 先绘制在底层、`SiblingIndex(1)` 后绘制在顶层**；`CanvasFrame::hit_test_detail` 与 `rect_tool::pick` 按 `nodes.iter().rev()` 逆序检测，**重叠区域始终优先命中顶层的 `SiblingIndex(1)`**，与视觉左右／上下对调无关。若需改变遮挡与命中先后，用户必须调整 `Hierarchy` 兄弟顺序。

---

## 5. Scene / Game 布局预览、受控手柄与恢复手动编辑闭环

### 5.1 Scene 与 Game 双视口同源预览与裁剪可视引导

1. **三路同源（绘制 · 裁剪 · 命中）**：Editor 的 Scene 视口（`view_id: 0`）、Game 视口（`view_id: 2`）及独立 Player 均只读取 `CanvasRuntime::layout_frame` 输出的 `CanvasNode` 矩形，绝不另起炉灶用作者 `RectTransform` 绘制编辑态图元。
2. **选中布局容器时的 Scene 辅助线（`rect_tool_layout.rs`，当 `state.show_gizmos == true`）**：
   - **橙色外框**：沿容器运行时 `local_rect` 绘制 `1.5px pk::RECT_OUTLINE (#FF8E26)` 外轮廓与容器自身可用的缩放／移动手柄。
   - **青色内边距虚线框（Padding Box）**：若 `padding` 任一边 `> 0`，在容器内缩 `(left, right, top, bottom)` 处绘制 `1px pk::IC_CANVAS (#38BDF8)` 虚线框，直观标出子项可用区 `inner_w × inner_h`。
   - **槽位分隔浅线与胶囊标题**：对参与排布的直接子项绘制 `1px rgba(56, 189, 248, 0.35)` 槽位细框；在容器左上角（复用 `OBS-01` `occupied` 防重叠表）绘制装饰标签 `"scene_view::layout::<bits>"`（如 `"Vertical · 2 items"` 或 `"Grid · 3×2"`）。
   - **实时响应式拖拽预览**：在 Scene 中拖拽容器自身的 `RectTool` 边角手柄缩放容器宽高时，内部嵌套的 `Horizontal` 弹性子项与 `Grid` 卡片**逐帧实时重排／折行**；松开鼠标仅提交容器实体自身的单笔 `Edit::Rect` 事务，所有后代子项的作者 `RectTransform` 保持 0 改动。
3. **溢出与裁剪引导**：当 `CardGrid` 等容器开启 `UiImage.clip_children = true` 且子项溢出（如 `400×210` 下第二行卡片底边 `y = 220` 超出容器裁剪线 `y = 180`）时，选中 `Card_4` 会同时绘制其完整的 `1.5px #FF8E26` 节点框与父容器 `1px #38BDF8` 裁剪虚线框，清晰呈现 `y ∈ [160, 180]` 可见可点、`y ∈ (180, 220]` 被裁不可点的边界。

### 5.2 受控子项在 Scene `RectTool (T)` 中的逐轴手柄过滤

选中受控子项 $E$ 时，`rect_tool::begin` 与辅助线绘制按第 4.1 节逐轴矩阵过滤手柄：
- **位置手柄（`RectHandle::Move`）**：始终禁用（内部拖拽不触发平移，仅在底部状态栏或轻提示回显 `"Position driven by '<ParentName>' — Reorder in Hierarchy or enable Ignore Layout"`）。
- **四角与四边缩放手柄（`RectHandle::Resize(x, y)`）**：
  - 若双轴尺寸均受控（`Control W=true, H=true` 或 `Grid`）：8 个缩放手柄全部禁用，四角改绘 `6×6px` 黑底琥珀边（`#F5A524`）锁定小方块。
  - 若仅单轴受控（如 `Control W=false, Control H=true`）：**开放未受控轴的两个边中点缩放手柄**（左右边 `(-1, 0)` 与 `(1, 0)`，绘制标准 `6×6px` 白底青边可拖手柄，拖拽直接沿局部轴更新 `rect.size_delta.x` 并提交单笔 `Edit::Rect`），其余受控边与四角手柄隐藏或绘锁定态。
  - 若双轴尺寸均未受控（`Control W=false, Control H=false`）：8 个边角缩放手柄全部开放，拖拽仅更新 `size_delta`（保持作者 `anchored_position` 不被无意义改写）。
- **局部 `Pivot` 圆柄与外延 `Rotate` 旋转柄**：始终保持开放可拖，支持单笔撤销重做。

### 5.3 撤销重做与恢复手动编辑的五条确定性路径

| 恢复／回退场景 | 用户触发动作 | ECS 作者数据与运行时状态变化 | `Ctrl+Z`（撤销）与 `Ctrl+Y`（重做）表现 |
| --- | --- | --- | --- |
| **1. 临时休眠容器（默认无损恢复）** | 取消勾选父容器 `LayoutGroupEnableToggle` (`true -> false`) | 写入单笔 `Edit::LayoutGroup`；父容器休眠，**全部子项当帧零损耗恢复各自原作者 `RectTransform`**，`Fold_Rect` 与 `RectTool` 全部解锁。 | `Ctrl+Z` 重新置 `enabled = true`，子项立即回到自动排布；`Ctrl+Y` 再次恢复作者值。 |
| **2. 移除容器组件（彻底回归手动）** | 点击 `CompMenu_LayoutGroup > Remove Component` | 写入单笔 `Edit::LayoutGroup(None)`；移除容器组件，全部子项立即恢复原作者 `RectTransform`。 | `Ctrl+Z` 完整找回原 `UiLayoutGroup`（含 `kind`、`padding`、`spacing`、`alignment` 等全部参数）并恢复自动排布。 |
| **3. 单子项脱离布局** | 勾选子项 `LayoutElemIgnoreToggle` (`false -> true`) | 写入单笔 `Edit::LayoutElement`；仅该子项恢复自身作者 `RectTransform` 并解锁全部手柄，其余兄弟当帧自动补齐空位。 | `Ctrl+Z` 置回 `ignore_layout = false`，子项重新归队排布。 |
| **4. 视口调窗与 Play / Stop 动态交互** | 改变视口尺寸（`640×360` ↔ `400×300` ↔ `400×210`）或在 Play 中点击 `BtnA` 激活 `BtnHidden` | 调窗仅更新 `CanvasFrame` 瞬态矩形，**`TransactionLog` 零新增、`scene_dirty` 不置位**；Play 激活 `BtnHidden` 触发实时重排，点击 `Stop` 从快照还原。 | `Stop` 后 `BtnHidden` 恢复禁用、所有子项矩形与选中态、Undo 栈、脏标 100% 回到进 Play 前状态。 |
| **5. 显式烘焙固化（唯一改写子项作者框的入口）** | 点击 `CompMenu_LayoutGroup > Bake Current Layout to Children & Disable` | 读取当前帧每个受控激活子项的 `CanvasNode.local_rect`，反算其在自身当前 `anchor_min/max` 与 `pivot` 下的精确 `(anchored_position, size_delta)`，连同父容器 `enabled = false` 打包进**同一 `TransactionBatch ("Bake Layout Group")`** 提交；固化后视觉位置 0 像素跳变，且所有子项转为自由手动编辑。 | `Ctrl+Z` **单步原子回退**：所有子项恢复烘焙前的原始作者 `RectTransform`，且父容器同步恢复 `enabled = true` 自动排布！ |

---

## 6. 窄栏与多分辨率自适应规范

对齐编辑器既有三档窗口基准（`1600×900` 标准、`1024×720` 紧凑、`880×640` 含 `200px..225px` 极窄 `Inspector`），`canvas_layout_ui.rs` 必须满足以下无截断布局规则：

1. **双级宽度断点（基于 `inspector_available_width(tree, body)`）**：
   - **宽栏（`>= 260px`）**：采用标准左标签右控件 `prop_row`；`Padding` 显示为右侧 `2×2` 双列输入框 `[L][R]` / `[T][B]`；`Child Alignment` 左侧 `3×3`（`22×22px` 瓦片）配右侧方位名；`Control Child Size` 与 `Force Expand` 同行排列 `[x] Width  [x] Height`。
   - **紧凑／极窄栏（`< 260px`，含 `200px` 极窄态）**：
     - 启用 `compact_inspector_section`，所有多控件属性行（`Layout Kind`、`Padding`、`Cell Size`、`Grid Spacing`、`Start Corner / Axis`、`Constraint`、`Min / Preferred / Flexible`）切换为**标签置顶 + 控件行居下**纵向叠放。
     - `Padding`、`Cell Size`、`Grid Spacing` 每行最多并排 2 个等宽可伸缩输入框（带单字母前缀 `L / R / T / B` 或 `X / Y`），单框最小宽 `>= 78px`。
     - `Child Alignment` 标题行合并显示 `"Child Alignment · <Name>"`，下方独立一行放置 `3×3`（`20×20px` 瓦片，总宽 `66px`）点阵，零横向挤压。
     - `Control Child Size` 与 `Force Expand` 勾选标签自动缩写为 `[x] W` 与 `[x] H`。
     - `RectDrivenBanner` 内快捷按钮 `Select Parent` 与 `Edit Pref Size` 在 `< 240px` 时自动并排等分一行（各宽 `(avail - 16) / 2`）或上下叠放。
2. **提示与警告文本逐词折行（严禁右越界或省略号丢失关键轴名）**：
   - `RectDrivenBanner`、`RectAuthoredSummary`、`LayoutReverseHint`、`LayoutRuntimeSummary`、`LayoutOverflowHint`、`LayoutGridIgnoreHint` 统一按 `wrap_width = (inspector_available_width(tree, body) - 16.0).max(120.0)` 逐词断行；首行固定为主键节点 ID，折行续行命名为 `<主键ID>::line_<k>`，确保在 `200px` 宽度下全部完整可读且 `right <= panel.right`。

---

## 7. 每种容器与嵌套布局的逐项走查步骤（`L1`–`L12`）

实现任务在 `--verify-canvas-auto-layout` 离屏自检及批次验收中，须按以下 `L1`–`L12` 步骤逐项核验（像素坐标基于 [canvas-auto-layout.md §5](canvas-auto-layout.md) 原创夹具，`ConstantPixelSize = 1.0`、`pixel_perfect = true`、容差 `0 px`）：

| 编号 | 走查主题 | 操作与输入步骤 | 预期界面、几何矩形与状态断言 |
| --- | --- | --- | --- |
| **L1** | 容器创建、互斥挂载与无损类型切换 | 1) 在空 2D 场景点 `CreateUiVBoxBtn` 创建容器；<br/>2) 设 `Padding = (10,10,10,10)`、`Child Alignment = MiddleCenter`；<br/>3) 切换 `LayoutKindPickBtn`：`Vertical -> Horizontal -> Grid -> Vertical` 并执行 `Ctrl+Z / Ctrl+Y`。 | 1) 自动补齐根 `Canvas` 并挂载 `UiLayoutGroup::Vertical`，单实体仅含一个 `UiLayoutGroup`；<br/>2) 三种模式切换全程保留 `Padding (10,10,10,10)` 与 `MiddleCenter`，切回 `Vertical` 恢复原 `Control/Expand` 开关；<br/>3) `Ctrl+Z / Ctrl+Y` 精确往返，无残留重复组件。 |
| **L2** | `Horizontal` 弹性分配、间距与九宫对齐 | 检视夹具 `HeaderRow`（`640×360` 下自身 `(30, 30, 580, 40)`，`padding (8,8,4,4)`，`spacing 8`，`MiddleLeft`）：核查 `BtnA`、`BtnHidden (Inactive)`、`SpacerFlex (flex_w=1)`、`BtnB` 的运行期矩形与修改 `spacing: 8 -> 16` 后的变化。 | 初始 `BtnHidden` 被跳过不占间距：`BtnA = (38, 34, 100, 32)`、`SpacerFlex = (146, 34, 368, 32)`、`BtnB = (522, 34, 80, 32)`；改 `spacing = 16` 后 `SpacerFlex` 宽缩减 `16 px` 至 `352`，`BtnB.x` 保持 `522`；`Ctrl+Z` 还原 `368`，且全部子项作者 `RectTransform` 零改写。 |
| **L3** | `Vertical` 外层嵌套测量与 `Ignore Layout` 脱离 | 检视 `RootColumn`（`640×360` 下 `(20, 20, 600, 320)`）：核查两遍求解下 `HeaderRow (pref_h=40)`、`CardGrid (pref_h=180, flex_h=1)` 与 `BadgeIgnore (ignore_layout=true)` 的矩形，随后切换 `BadgeIgnore` 的 `LayoutElemIgnoreToggle`。 | 初始 `BadgeIgnore` 位于右上角 `(592, 24, 24, 24)` 不占纵向槽位，`HeaderRow = (30, 30, 580, 40)`，`CardGrid = (30, 80, 580, 250)`；取消勾选 `Ignore Layout` 后 `BadgeIgnore` 进入纵向第 2 槽并挤压 `CardGrid`；按 `Ctrl+Z` 立即跳回 `(592, 24, 24, 24)` 且 `CardGrid` 恢复 `(30, 80, 580, 250)`。 |
| **L4** | `Grid` 规则网格配置与 `400×300` 响应式折行 | 检视 `CardGrid`（`cell [100, 60]`，`spacing [10, 10]`，`Flexible`）：<br/>1) 在 `640×360` 与 `400×300` 视口对比行列与点击命中；<br/>2) 在 `640×360` 将 `Constraint` 改为 `Fixed Column Count = 2`，再 `Ctrl+Z`；<br/>3) 给 `Card_0` 挂载 `Layout Element (Preferred W = 250)`。 | 1) `640×360` 下 `LayoutRuntimeSummary` 显示 `5 cols × 1 row`，`Card_4 = (480, 90, 100, 60)`，点击 `(530, 120)` 命中 `Card_4`；`400×300` 下自动折行为 `3 cols × 2 rows`，`Card_3 = (40, 160, 100, 60)`、`Card_4 = (150, 160, 100, 60)`，点击 `(200, 190)` 命中 `Card_4`；<br/>2) 设固定 `2` 列时变为 `2 cols × 3 rows`，`Ctrl+Z` 恢复 `Flexible`；<br/>3) `Card_0` 仍保持 `100×60` 且显示 `LayoutGridIgnoreHint`。 |
| **L5** | 受控轴识别（Driven Axes）与未受控轴手动缩放 | 1) 选中 `SpacerFlex`（父 `Control W=true, H=true`），检查 `Fold_Rect` 与 Scene `RectTool`；<br/>2) 选中 `HeaderRow` 取消勾选 `LayoutCtrlWidthToggle (Control W = false)`，再选中 `BtnA` 在 Inspector 与 Scene 拖拽左右边中点手柄将宽从 `100` 改为 `120`，最后两次 `Ctrl+Z`。 | 1) 全受控态下 `Anchor`、`Pos X/Y`、`Width (368)`、`Height (32)` 全部呈 `🔗` 受控只读，Scene 隐藏移动与缩放拖拽响应，仅开放 `Pivot` 与 `Rotate`；<br/>2) 置 `Control W = false` 后，`BtnA` 的 `Pos X/Y` 与 `Height` 仍受控锁定，但 **`RectWidth` 与 Scene 左右边中点手柄解锁可编辑**；改宽为 `120` 后右侧兄弟实时右移 `20 px`；两次 `Ctrl+Z` 依次还原 `BtnA` 宽度与 `Control W = true`。 |
| **L6** | `Layout Element` 可选字段开关与非法值钳制 | 选中 `BtnA`：取消勾选 `LayoutElemPrefWToggle` 观察回退显示，重新勾选并输入 `-20` 与 `"abc"`；在 `HeaderRow` 输入 `Padding Left = -5`。 | 取消勾选时显示暗色回退 `"Rect (100)"`；输入 `"abc"` 标红 `pk::ERR` 不覆盖原值；输入负数提交钳制为 `0` 并显示去重钳制提示。 |
| **L7** | `640×360` 子项动态激活重排（复验 §5.2） | 在 `640×360` 下（Play 模式或 `--simulate-click 88,50`）点击 `BtnA` 中心 `(88, 50)` 触发 `ToggleEntityActive(BtnHidden)`。 | `BtnHidden` 激活并出现在 `(146, 34, 100, 32)`（像素 `(196, 50)` 由绿色变为紫色）；`SpacerFlex` 自动右移并收缩至 `(254, 34, 260, 32)`；`BtnB` 保持 `(522, 34, 80, 32)` 不动。 |
| **L8** | `400×210` 溢出顺延与 `clip_children` 裁剪命中隔离（复验 §5.2） | 将视口调至 `400×210`（`CardGrid` 运行时框为 `(30, 80, 340, 100)`，底边裁剪线位于 `y = 180`，第二行 `Card_4` 理论框为 `(150, 160, 100, 60)` 跨过 `y = 180`），分别测试点击 `(200, 170)` 与 `(200, 195)`。 | `Card_4` 尺寸保持正数 `100×60` 不坍缩；Inspector `CardGrid` 显示 `LayoutOverflowHint ("clipped by UI Image")`；点击裁剪内 `(200, 170)` **命中 `Card_4`**；点击裁剪外 `(200, 195)` **不命中**且像素为底板背景色。 |
| **L9** | `Reverse Arrangement` 重叠子项的绘制与命中顺序核验 | 构造横向容器 `OverlapRow`（起点 `(0, 0)`，`padding = 0`，`spacing = 0`，`Control W/H = true`），内含两个 `60×60` 按钮子项 `Item_0`（蓝，`SiblingIndex(0)`）与 `Item_1`（红，`SiblingIndex(1)`），均设 `pivot = [0.5, 0.5]`、`rotation_degrees = 45°`（两菱形在 `(60, 30)` 重叠）：<br/>1) 在 `reverse_arrangement = false` 下采样 `(60, 30)` 像素并点击 `(60, 30)`；<br/>2) 勾选 `LayoutReverseToggle (reverse_arrangement = true)`，再次采样并点击 `(60, 30)`；<br/>3) 点击 `LayoutMoveNextBtn` 将 `Item_0` 移至 `Item_1` 之后，再次核验 `(60, 30)`。 | 1) `reverse = false`：`Item_0` 居左中心 `(30, 30)`，`Item_1` 居右中心 `(90, 30)`；重叠点 `(60, 30)` 绘制为红色 `Item_1` 且点击命中 `Item_1`；<br/>2) `reverse = true`：视觉槽位反转为 `Item_1` 居左 `(30, 30)`、`Item_0` 居右 `(90, 30)`，但 **重叠点 `(60, 30)` 仍绘制为红色 `Item_1` 在上，且 Scene 拾取与 Game 点击均仍命中 `Item_1`**；<br/>3) 调整 `Hierarchy` 使 `Item_0` 变为后序兄弟后，`(60, 30)` 方切换为蓝色 `Item_0` 在上并优先命中。 |
| **L10** | 关闭／移除容器与显式 Bake 的作者值恢复与撤销闭环 | 记录 `RootColumn`、`HeaderRow`、`CardGrid` 下全部子项初始作者 `RectTransform` 快照 $S_0$：<br/>1) 多次切换视口大小后对比 ECS 作者值；<br/>2) 取消勾选 `HeaderRow` 的 `Enabled` → 核对子项矩形 → `Ctrl+Z` → `Ctrl+Y` → `Ctrl+Z`；<br/>3) 执行 `CompMenu_LayoutGroup > Remove Component` → 核对子项矩形 → `Ctrl+Z`；<br/>4) 执行 `CompMenu_LayoutGroup > Bake Current Layout to Children & Disable` → 核对视觉零跳变且作者框已更新 → `Ctrl+Z`。 | 1) 调窗后全部子项作者 `RectTransform == S_0` 且 `scene_dirty == false`；<br/>2) `Enabled = false` 与 `Remove Component` 均使子项 100% 恢复 $S_0$，`Ctrl+Z` 完整找回容器参数与自动排布；<br/>3) 执行 `Bake` 后容器置 `Enabled = false` 且子项保持 `(38, 34, 100, 32)` 等排布位置可自由拖拽；按一次 `Ctrl+Z` 即原子回退至 $S_0$ + 启用态容器。 |
| **L11** | 保存重开、Play / Stop 恢复与旧 Canvas 零回归 | 1) 保存场景至临时副本并重新加载，核对 `UiLayoutGroup`、`UiLayoutElement` 与 `.meta` GUID；<br/>2) Editor 进入 Play 点击 `BtnA (88, 50)` 后点击 `Stop`；<br/>3) 运行既有无自动布局的旧 Canvas 场景（`--verify-canvas-editor`）。 | 1) 重开后组件字段、布局像素矩形与 GUID 100% 一致；<br/>2) `Stop` 后 `BtnHidden` 恢复禁用、`SpacerFlex` 回到 `368 px`、选中态与 Undo 栈无污染；<br/>3) 旧场景 `layout_group / layout_element` 读为 `None`，零行为回归。 |
| **L12** | 三档窗口与 `200px` 极窄 Inspector 布局核验 | 依次在 `1600×900`、`1024×720` 与 `880×640`（`Inspector` 内容宽约 `200px`）下分别检视 `HeaderRow`、`CardGrid` 与受控子项 `SpacerFlex`。 | 所有输入框、九宫格对齐器、勾选框与折行提示（`::line_<k>`）均满足 `node.right <= body.right`，无控件重叠、无右侧裁切、无省略号吞没受控轴名称。 |
