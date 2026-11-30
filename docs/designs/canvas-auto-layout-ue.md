# Canvas 自动布局的 Inspector 与 Scene 编辑交互 UE 规格书

- **任务编号**：`task_87472a7e` · 走查整改增补 `task_c0ca3dfd`（补充 `P2-1`、`P3-1`、`P3-2`）
- **上游系统规格与台账基线**：[canvas-auto-layout.md](canvas-auto-layout.md)（`task_6ff98eb9`，提交 `b103013`）· [testing-batches.md](../testing-batches.md)（固定候选 `0ebdf70`）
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

当前 `panels.rs`（`603` 行）、`rect_tool.rs`（`558` 行）与 `viewport_tabs.rs`（`512` 行）已接近或处于架构门禁软上限区间，新增及整改布局编辑与视口交互必须按子模块承载核心逻辑，在原入口保持轻量函数委托：

| 职责模块 | 源码落位与拆分路径 | 职责边界 |
| --- | --- | --- |
| 容器与子项创建菜单 | [canvas_menus.rs](../../crates/me-editor/src/canvas_menus.rs) · [canvas_ops.rs](../../crates/me-editor/src/canvas_ops.rs) | 扩展 `UI` 创建子菜单、`Component > Layout` 子菜单及 `MoveSiblingUp / Down` 动作。 |
| 布局检视器与受控 `Fold_Rect` | [canvas_layout_ui.rs](../../crates/me-editor/src/canvas_layout_ui.rs)（由 [inspector_2d.rs](../../crates/me-editor/src/inspector_2d.rs) 委托） | 渲染 `Fold_LayoutGroup`、`Fold_LayoutElement`、受控 `Fold_Rect` 逐轴锁定态、九宫对齐器及 `200px` 窄栏折行。 |
| 检视器命令、校验与固化事务 | [canvas_layout_actions.rs](../../crates/me-editor/src/canvas_layout_actions.rs)（由 [inspector_2d_actions.rs](../../crates/me-editor/src/inspector_2d_actions.rs) 委托） | 处理类型无损切换、数值钳制、可选 `Option<f32>` 开关、组件移除及显式 `Bake Current Layout to Children` 批量事务。 |
| Hierarchy 微章委托 | [canvas_binding_ui.rs](../../crates/me-editor/src/canvas_binding_ui.rs) (`badge`) | 为容器追加 `HBox` / `VBox` / `Grid` 微章，为受控／脱离子项追加 `Ignore` / `Flex` / `Elem` 微章，零膨胀 `panels.rs`。 |
| Scene Overlay 尺寸同步与投影（`P2-1`） | [game_input.rs](../../crates/me-editor/src/game_input.rs) · [rect_tool_projection.rs](../../crates/me-editor/src/rect_tool_projection.rs) · [canvas_preview.rs](../../crates/me-editor/src/canvas_preview.rs) | 维护权威 Game 逻辑参考槽与有效历史缓存，解耦 `ScreenSpaceOverlay` 逻辑尺寸求解与 Scene 相机平移缩放投影，保证 `rect_tool.rs` 严守 `<= 600` 行。 |
| Scene 布局辅助线、手柄过滤与矮视口提示（`P3-1`） | [rect_tool_layout.rs](../../crates/me-editor/src/rect_tool_layout.rs)（由 [rect_tool.rs](../../crates/me-editor/src/rect_tool.rs) 委托） | 绘制内边距虚线框、槽位线、装饰胶囊、逐轴受控手柄，以及带顶部浮条避让、`occupied` 占位与超矮视口降级的半透穿透受控位置提示条。 |
| 纯 Overlay 紧凑无相机提示与恢复（`P3-2`） | [viewport_tabs.rs](../../crates/me-editor/src/viewport_tabs.rs) · [control_actions.rs](../../crates/me-editor/src/control_actions.rs) | 区分空场景居中引导卡（`76px`）与纯 `ScreenSpaceOverlay` 无相机单行紧凑提示条（`26px`），保留 `GameNoCameraWarning` 与 `GameCreateCam2DBtn` 恢复闭环（保持 `viewport_tabs.rs <= 600` 行）。 |
| 离屏自动化验收 | [headless_canvas/auto_layout.rs](../../crates/me-editor/src/headless_canvas/auto_layout.rs) 及子模块 | 实现 `--verify-canvas-auto-layout`，覆盖 `L1`–`L16` 全部检视器、双视口尺寸回退、缩放投影、裁剪命中、矮视口提示、无相机恢复与窄栏断言。 |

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

## 5. Scene / Game 布局预览、受控手柄、视口提示与恢复闭环

### 5.1 Scene 与 Game 双视口同源预览与裁剪可视引导

1. **四路同源（Game · Scene Overlay · RectTool · Inspector）**：Editor 的 Game 视口（`view_id: 2`）、Scene 视口（`view_id: 0`）、Scene `RectTool`（辅助线与拾取）以及 Inspector 布局读数（`LayoutRuntimeSummary`、`LayoutOverflowHint`、`Fold_Rect` 受控值、`Bake`）均只读取基于**同一权威 Game 逻辑参考尺寸**求解的 `CanvasNode` 矩形，绝不用作者 `RectTransform` 或随 Scene 相机缩放变化的屏幕框另起炉灶重算折行（详见第 5.4 节）。
2. **选中布局容器时的 Scene 辅助线（`rect_tool_layout.rs`，当 `state.show_gizmos == true`）**：
   - **橙色外框**：沿容器运行时 `local_rect` 绘制 `1.5px pk::RECT_OUTLINE (#FF8E26)` 外轮廓与容器自身可用的缩放／移动手柄。
   - **青色内边距虚线框（Padding Box）**：若 `padding` 任一边 `> 0`，在容器内缩 `(left, right, top, bottom)` 处绘制 `1px pk::IC_CANVAS (#38BDF8)` 虚线框，直观标出子项可用区 `inner_w × inner_h`。
   - **槽位分隔浅线与胶囊标题**：对参与排布的直接子项绘制 `1px rgba(56, 189, 248, 0.35)` 槽位细框；在容器左上角（复用 `OBS-01` `occupied` 防重叠表）绘制装饰标签 `"scene_view::layout::<bits>"`（如 `"Vertical · 2 items"` 或 `"Grid · 3×2"`）。
   - **实时响应式拖拽预览**：在 Scene 中拖拽容器自身的 `RectTool` 边角手柄缩放容器宽高时，内部嵌套的 `Horizontal` 弹性子项与 `Grid` 卡片**逐帧实时重排／折行**；松开鼠标仅提交容器实体自身的单笔 `Edit::Rect` 事务，所有后代子项的作者 `RectTransform` 保持 0 改动。
3. **溢出与裁剪引导**：当 `CardGrid` 等容器开启 `UiImage.clip_children = true` 且子项溢出（如 `400×210` 下第二行卡片底边 `y = 220` 超出容器裁剪线 `y = 180`）时，选中 `Card_4` 会同时绘制其完整的 `1.5px #FF8E26` 节点框与父容器 `1px #38BDF8` 裁剪虚线框，清晰呈现 `y ∈ [160, 180]` 可见可点、`y ∈ (180, 220]` 被裁不可点的边界。

### 5.2 受控子项在 Scene `RectTool (T)` 中的逐轴手柄过滤

选中受控子项 $E$ 时，`rect_tool::begin` 与辅助线绘制按第 4.1 节逐轴矩阵过滤手柄：
- **位置手柄（`RectHandle::Move`）**：始终禁用（内部拖拽不触发平移，并按第 5.5 节矮视口安全区规范展示非阻断受控位置提示 `"scene_view::layout::position_hint"`）。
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

### 5.4 Scene Overlay 的 Game 逻辑尺寸来源、回退状态表与投影命中规则（`P2-1`）

#### 1. 求解与投影严格解耦原则
`me_ui::rect_layout::CanvasScaleSpec::solve` 由参考槽位逻辑宽高 $(G_w, G_h)$ 与 `dpi_scale`（$D_{\text{game}}$）唯一决定 `CanvasLayout { logical_size: [L_w, L_h], scale_factor }`。在编辑器中，`ScreenSpaceOverlay` 画布必须彻底切断“用 Scene 视口自身面板宽高或 Scene 相机缩放框充当 `window_slot` 去重算 `logical_size`”的错误耦合：
- **布局求解输入唯一**：在 `EditorState` 维护会话级权威参考槽 `last_valid_game_slot: Option<([f32; 2], [u32; 2], f32)>`（记录最近一次有效 Game 槽位宽高 `[G_w, G_h]`、渲染目标像素尺寸 `T_game = [W_t, H_t]` 与 `D_game = dpi_scale`）。Scene Overlay 渲染流（`CanvasPreview::prepare` 的 `id == 0` 路径，含纯 2D、含旋转子项如 `Overlap.mscene.ron` 及 3D 混合模式）、Scene `RectTool`（`viewport_frame` / `pick` / `begin` / `draw` / `focus`）以及共享 `CanvasRuntime`（驱动 Game 与 Inspector）统一读取同一权威参考槽 $S_{\text{ref}} = (G_w, G_h, T_{\text{game}}, D_{\text{game}})$ 求解 `logical_size = [L_w, L_h]` 与自动布局槽位。
- **Scene 相机只改投影不改布局**：平移（`cam_target`）、缩放（`cam_distance` / `ortho_height`）或旋转（`3D` 视角）Scene 编辑器相机，以及仅拖动分割条改变 `scene_view` 面板尺寸而未改变有效 Game 目标尺寸时，`logical_size`、`UiLayoutGroup` 行列折行（如固定 Game `400×210` 下 `CardGrid = 3 cols × 2 rows`）、`CanvasNode.local_rect` 与 `clip_chain` **保持 100% 恒定**；只有当实际有效 Game 目标尺寸变化时，四路消费端才在同帧同步重新求解折行。

#### 2. Scene Overlay 逻辑尺寸来源优先级与稳定回退状态表

| 优先级状态 | 精确触发条件 | `S_ref = ([G_w, G_h], T_game, D_game)` 取值规则 | 缓存与跨面板同步行为 |
| --- | --- | --- | --- |
| **S1 · 可见有效 Game 视口槽**<br/>*(常态双视口如 `2 by 3`)* | 当前帧 `UiTree` / `paint.viewports` 存在可见 `game_view`（`view_id: 2`），按 `state.game_aspect`（`Free` / `16:9` / `16:10` / `4:3` / `9:16`）算得 `gw >= 1.0 && gh >= 1.0` 且有限，`game_viewport_dimensions` 返回非零 `[W_t, H_t]`。 | 直接取实时 `([gw, gh], [W_t, H_t], game_viewport_metrics.dpi_scale)`。 | 实时覆盖更新 `last_valid_game_slot = Some(S_ref)`；改变窗口尺寸、拖动影响 `game_view` 的分割条或切换 `GameAspectBtn` 时，Game、Scene Overlay 与 Inspector 同帧重算折行，不标脏、不入 Undo 栈。 |
| **S2 · 离屏／测试显式同步覆盖**<br/>*(`sync_game_slot`)* | 自动化验收或后台工具调用 `sync_game_slot(slot)` 传入有效正尺寸（`slot.width >= 1.0 && slot.height >= 1.0` 且有限）。 | 取该显式注入的 `([slot.width, slot.height], [W_t, H_t], dpi_scale)`。 | 立即写入 `last_valid_game_slot` 并同步刷新 `world.resource::<CanvasRuntime>()`；在后续未发生新的真实 `game_view` 渲染同步前（如 `Default` 隐藏 Game 页签或直接采样 `editor.tree()`），Scene `RectTool` 与 Inspector 均严格沿用该尺寸（如 `400×210`）。 |
| **S3 · Game 页签隐藏但有历史缓存**<br/>*(如 `Default` 布局仅开 `Scene`)* | 当前帧无可见 `game_view`（被停靠标签切至后台，或按 `Shift+Space` 最大化 `Scene` 面板），且 `last_valid_game_slot == Some(S_last)`。 | **冻结复用 `S_last`**，严禁回退读取 `scene_view` 面板尺寸或 `16:9` 缩放框。 | 在 Scene 或 Inspector 修改布局组件参数、增删重排子项或执行 `Ctrl+Z / Ctrl+Y` 时，`sync_after_scene_edit` 仍以 `S_last` 重建 `CanvasRuntime`，保证无可见 Game 面板时 Scene 与 Inspector 读数实时同步且无跳变。 |
| **S4 · Game 槽位坍缩／零尺寸／最小化**<br/>*(极端分栏挤压或窗口最小化)* | `game_view` 槽位 `width < 1.0 \|\| height < 1.0`、非有限值，或窗口最小化传入 `0`（`game_viewport_dimensions == [0, 0]`）。 | **丢弃本次退化尺寸**：若有 `S_last` 则沿用 `S_last`；若无则转入 **S5** 基准回退。 | **严禁覆盖清零 `last_valid_game_slot`**，确保所有容器与子项保持正有效参考画布，零 NaN／零坍缩；若此前处于 Play 指针捕获态，按既有规则派发 1 次 `PointerAction::Cancel`。 |
| **S5 · 冷启动无可见 Game 且无缓存**<br/>*(首次单 Scene 启动)* | 当前无可见有效 `game_view`，且会话内 `last_valid_game_slot == None`。 | 若首个激活 `ScreenSpaceOverlay` 根配置为 `ScaleWithScreenSize` 且 `reference_resolution` 两轴有限 `>= 1.0`，取 `(reference_resolution, round(reference_resolution), 1.0)`；否则取固定标准基准 **`([1280.0, 720.0], [1280, 720], 1.0)`**。 | 提供确定性初始编辑画布；一旦用户首次切出可见有效 `Game` 页签或调用有效 `sync_game_slot`，当帧无感转入 **S1 / S2** 并建立缓存。 |

#### 3. Scene 相机投影几何与对焦规则
设权威参考槽为 $S_{\text{ref}} = ([G_w, G_h], [W_t, H_t], D_{\text{game}})$，求解所得 Overlay 逻辑画布尺寸为 $[L_w, L_h]$（在 `Main.mscene.ron` 的 `ConstantPixelSize = 1.0, dpi = 1.0` 下 $[L_w, L_h] = [G_w, G_h]$）：
1. **世界参考平面尺寸（严格保持 Game 宽高比）**：Overlay 画布在 Scene 世界 `Z = 0` 平面以原点 `Vec3::ZERO` 为中心铺展，固定按 **`1` 逻辑槽像素 = `0.01` 世界单位（`100 px = 1.0 u`）** 映射为世界参考矩形：
   $$W_{\text{world}} = 0.01 \cdot G_w, \qquad H_{\text{world}} = 0.01 \cdot G_h, \qquad (X, Y, Z) \in \left[-\frac{W_{\text{world}}}{2}, +\frac{W_{\text{world}}}{2}\right] \times \left[-\frac{H_{\text{world}}}{2}, +\frac{H_{\text{world}}}{2}\right] \times \{0\}$$
   参考框宽高比恒等于 $G_w : G_h$（例如 `400×210` 对应 `4.00u × 2.10u`，不再硬编码扭曲为 `16:9`）。
2. **`Scene 2D` 正交平移与缩放投影**：设 `scene_view` 槽位为 $V_s = (v_x, v_y, v_w, v_h)$，正交视高 $H_{\text{ortho}} = 2 \cdot \max(0.45 \cdot d_{\text{cam}}, 0.5)$，每世界单位屏幕像素比 $k = v_h / \max(H_{\text{ortho}}, 10^{-6})$，世界原点屏幕投影为 $O_s = \text{screen\_at}(\text{cam\_target}, \mathbf{0}, V_s)$，则参考框在 Scene 屏幕空间投影为：
   $$A_{\text{proj}} = \left(O_{s,x} - 0.5 \cdot W_{\text{world}} k,\;\; O_{s,y} - 0.5 \cdot H_{\text{world}} k,\;\; W_{\text{world}} k,\;\; H_{\text{world}} k\right)$$
   Overlay 画布逻辑顶向下坐标 $(x, y) \in [0, L_w] \times [0, L_h]$（无论是轴对齐节点还是如 `Overlap.mscene.ron` 中旋转 `45°` 的有向子节点）先在固定 $S_{\text{ref}}$ 下完成布局与裁剪求解，再经仿射比例 $(A_{\text{proj}}.w / L_w,\; A_{\text{proj}}.h / L_h)$ 投射至 $A_{\text{proj}}$（在 `Scene 3D` 模式下同理将该 `Z = 0` 世界平面经编辑器 3D 相机 `view_proj` 投影，不改变底层 `[L_w, L_h]`）。
3. **快捷键聚焦（`F` / `InspFocusBtn`）对齐**：`rect_tool::focus` 对 Overlay 子节点不再硬编码 `[1920, 1080]`，而是直接基于当前权威 $S_{\text{ref}}$ 求解节点框并将 `cam_target` 对准其在 $W_{\text{world}} \times H_{\text{world}}$ 平面上的真实世界中心。

#### 4. 双层裁剪与 Scene 拾取命中规则表

| 阶段／层级 | 几何空间与判定顺序 | 精确裁剪与命中行为 |
| --- | --- | --- |
| **1. 双层渲染裁剪**<br/>*(内层 Canvas 裁剪 ∩ 外层视口裁剪)* | 内层在 `[0..L_w, 0..L_h]` 画布平面计算有向 `CanvasClip`（`UiImage.clip_children`）；外层按 `scene_view` 矩形（`[0, 0, v_w, v_h]`）执行 GPU Scissor 与线段 Liang-Barsky 裁剪。 | 缩放或平移 Scene 相机时，被 `CardGrid (y = 180)` 裁掉的 `Card_4` 下半部 `y ∈ (180, 220]` 在任何缩放倍率下始终不可见；当放大使画布局部移出 `scene_view` 时，越界图元与辅助线在 `scene_view` 四边干净截断，绝不污染相邻 `Hierarchy` / `Inspector` / `Game` 面板。 |
| **2. 视口边界与浮层门禁**<br/>*(`scene_view` 入口过滤)* | 窗口光标 $C = (c_x, c_y)$ 首先检测 `contains_pixel(scene_view, C)` 及 `hover_name(tree, c_x, c_y)`。 | 若 $C \notin \text{scene\_view}$：即使节点投影延伸至视口外也**一律不响应拾取或手柄拖拽**；若 $C$ 落在非 `"::"` 交互浮层按钮（如 `SceneToolsOverlay`、`SceneViewOverlay`、`OrientationGizmo`、`Btn_Tl2dExitPreview`）上，优先触发对应工具栏动作；落在带 `"::"` 的引导标签或受控位置提示条上则 100% 穿透至 `scene_view`。 |
| **3. 激活态 `RectTool` 手柄优先**<br/>*(`rect_tool::begin`)* | 当 `rect_tool && show_gizmos && !is_playing` 且已选中可见非根实体 $E$ 时，在投影屏幕像素空间检测开放手柄距离。 | 命中半径：`Pivot <= 5px`（坍缩恢复柄 `Recover <= 8px`）、`Rotate <= 8px`、**未受控轴** `Resize <= 8px`；受控轴 `Resize` 与受控子项 `Move` 严格屏蔽。只要手柄投影点位于 `scene_view` 内，即使节点本体部分处于父 `clip_children` 之外，仍允许拖拽其开放手柄或旋转柄。 |
| **4. 跨节点逆序有向裁剪拾取**<br/>*(`rect_tool::pick`)* | 光标 $C$ 经当前 Scene 相机逆投影回画布平面坐标 $P$，按 `frame.nodes.iter().rev()`（`Overlay → Camera → World`，同画布内按 `Hierarchy` 后序，不受 `reverse_arrangement` 改变）遍历。 | 命中充要条件：`visible(E)` 且非屏幕画布根、`within_scene_depth == true`、`in_view && in_frustum`（落在 $S_{\text{ref}}$ 画布框内）、`in_rect`（落在节点有向局部框内）且 **`in_clip == true`（通过全部祖先 `clip_children` 裁剪链）**。因此固定 Game `400×210` 下多档缩放 Scene 时，点击逻辑 `(200, 170)` 投影点必选中 `Card_4`，点击裁剪外逻辑 `(200, 195)` 投影点必不命中 `Card_4`。 |

### 5.5 矮视口与窄视口受控位置提示规范（`P3-1`）

当 `state.rect_tool && state.show_gizmos && !state.is_playing` 且当前选中可见实体受父 `UiLayoutGroup` 驱动（`frame.layout_driver(entity).is_some()`）时，`rect_tool_layout::draw_position_hint` 须按以下安全区避让与穿透规则绘制提示，消除矮视口遮挡悬浮工具条或右／下越界截断问题：

1. **半透底条容器与全链路 `"::"` 穿透命名**：
   - 外层底条节点命名为 `"scene_view::layout::position_hint_bar"`（`WidgetKind::Panel`，`overlay: true`，`fill_color: [0.09, 0.10, 0.13, 0.88]`，`border_color: [0.96, 0.65, 0.14, 0.45]`，`border_width: 1.0`，`corner_radius: 4.0`，内边距 `[8.0, 3.0, 8.0, 3.0]`）。
   - 内部首行文本节点固定保留主键名 **`"scene_view::layout::position_hint"`**（`11.0px`，`pk::WARN (#F5A524)`，`FontKind::Sans`）；当窄宽折为第 2 行时续行命名为 **`"scene_view::layout::position_hint::line_1"`**。所有节点均含 `"::"`，确保 `hover_name` 恒返回 `"scene_view"`，点击点选与拖拽手柄零阻断。
2. **顶部安全上界计算与 `occupied` 占位登记**：
   - 设 `scene_view` 宽高为 $(v_w, v_h)$。计算 `scene_view` 内部顶边已被悬浮控件占用的安全上界 `top_safe_y`：
     - 当 `v_w >= 580.0`（`SceneToolsOverlay` 与 `SceneViewOverlay` 悬浮在 `scene_view` 内 `y = 10..40`）时，基础 `top_safe_y = 44.0`；当 `v_w < 580.0`（工具栏已外置为上方独立 `SceneToolRail`）时，基础 `top_safe_y = 6.0`；
     - 若激活 2D 动画预览横幅（`state.anim2d.preview.is_some()`，`Anim2dPreviewBanner_scene_view` 占据 `y = 5..33`），取 `top_safe_y = top_safe_y.max(38.0)`。
   - 底条定位在视口左下内缩区：`x = 8.0`，`y = v_h - hint_h - 6.0`（底边留 `6px` 边距，且若 `state.sprite_drop_hint == true` 则上移避让 `24px`）。
   - **标签防叠字联动**：在 `rect_tool::draw` 中必须**先确定受控提示条矩形并推入 `occupied: Vec<UiRect>`**，再排布 `"scene_view::canvas::*"` 与 `"scene_view::layout::*"` 标签，使靠近视口底部的画布／容器胶囊自动向上错位避让。
3. **视口宽高分级布局与超矮降级状态表**：

| 视口尺寸区间（`scene_view` 的 `v_w × v_h`） | 提示条显示形态与高度 `hint_h` | 文案模板与折行规则 | 边界与防遮挡保证 |
| --- | --- | --- | --- |
| **标准宽裕态**<br/>`v_w >= 460px` 且 `v_h - top_safe_y >= 56px` | 单行自适应胶囊底条，`hint_h = 20px`，`bar_w = min(measure + 16, v_w - 16)` | 完整文案：`"Position driven by '<Parent>' — Reorder in Hierarchy or enable Ignore Layout"` | `y = v_h - 26 >= top_safe_y + 30`，与顶部工具条至少留出 `30px` 中央画布净空。 |
| **窄宽标准高态**<br/>`180px <= v_w < 460px` 且 `v_h >= top_safe_y + 70px`（且 `v_h >= 132px`） | 双行按词折行底条，`hint_h = 34px`，`bar_w = v_w - 16` | 完整文案按 `wrap_w = v_w - 32` 逐词断为 2 行（主行 + `::line_1`；超长父名超过 `18` 字符时中间截断父名保留首尾，严禁截断尾部操作词） | 左右严格落在 `[8, v_w - 8]`，底边 `y + 34 = v_h - 6 <= v_h`，零横向／纵向裁切。 |
| **矮视口紧凑态**<br/>`v_w >= 160px`，不满足双行高度条件但 `v_h - top_safe_y >= 56px`（典型 `v_h ∈ [62, 131]px`） | 强制单行紧凑底条，`hint_h = 20px`，`bar_w = min(measure + 16, v_w - 16)` | 优先显示 `"Position driven by '<Parent>' (Hierarchy / Ignore Layout)"`；若仍超 `v_w - 32` 则缩为 `"Driven by '<Parent>'"` | 禁止在矮视口展开双行，确保中央选中框与旋转／轴心手柄不被底条吞没。 |
| **超矮／超窄视口降级态**<br/>`v_h - top_safe_y < 56px`（如内嵌浮条时 `v_h < 100px`、外置栏时 `v_h < 62px`）或 `v_w < 160px` | **隐藏 `scene_view` 内浮动提示条**（不在 `scene_view` 生成遮挡节点） | 完整文案回退由底部全局 `StatusBar` 与右侧 Inspector 常驻 `RectDrivenBanner` 承载 | **100% 杜绝提示压盖 `SceneToolsOverlay`、`Anim2dPreviewBanner` 或挤占仅剩的极矮编辑视口**。 |

### 5.6 纯 `ScreenSpaceOverlay` 场景紧凑无相机提示与恢复交互（`P3-2`）

针对 `viewport_tabs.rs::build_game_pane` 在无活动场景相机（`ExtractedScene.active_camera.is_none()`）时的提示布局，区分“完全无画面空态”与“含启用态 `ScreenSpaceOverlay` 画布的可正常出图态”（如 `assets/canvas-auto-layout/scenes/Main.mscene.ron`），同时 100% 兼容既有自动化契约：

1. **无活动相机双态分流表**：

| 场景状态判定 | 容器挂载位置与几何尺寸 | 控件节点 ID 与视觉构成 | 对 `game_view` 视口与交互的影响 |
| --- | --- | --- | --- |
| **A. 无相机且无激活 Overlay 画布**<br/>`!has_camera && !has_overlay` | 居中浮动于 `GameViewportStage` 内：`width = (w - 16).clamp(1, 400)`，标准高 `76px`（当 `area_h < 84px` 时自适应收敛至 `area_h.max(28)`），`overlay: true` | 根节点 `"GameNoCameraWarning"`，含 `"GameNoCameraIcon"`、`"GameNoCameraTitle"`（`"Display 1 — No cameras rendering"`）、`"GameNoCameraHelp"`（`"Add or activate a Camera to render this view"`）及按钮 **`"GameCreateCam2DBtn"`** | 场景无任何可绘制源，完整居中引导用户补建相机。 |
| **B. 纯／含激活 Overlay 但无活动相机**<br/>`!has_camera && has_overlay` | 作为 `GamePane` 顶栏子行，位于 `GameBar::line` 正下方、`GameViewportStage` 正上方：`FlexDir::Row`，宽 `w`，**固定单行紧凑高 `GAME_OVERLAY_NO_CAM_H = 26.0px`**（较原 `76px` 释放 `50px` 高度！） | 根节点固定保留 **`"GameNoCameraWarning"`**（底色 `[0.16, 0.13, 0.09, 1.0]`，内边距 `[8, 2, 8, 2]`，`gap = 6`），左侧 `"GameNoCameraIcon"`（`13px pk::WARN`）+ `"GameNoCameraTitle"`（单行说明），右侧弹簧间隔后置恢复按钮 **`"GameCreateCam2DBtn"`**（高 `20px`，`pk::WARN`） | 1) 严格位于 `game_view` 上方外部，恒满足 **`warning.y + warning.height <= game.y + 0.5`**，绝不遮挡 Overlay 画面或拦截 Play 点击；<br/>2) 修正 `content_h = (h - GAME_BAR_H - 1.0).max(1.0)`、`area_h = (content_h - 26.0).max(1.0)`，在 `880×640` 矮分栏下亦不溢出 `GamePane` 底边。 |

2. **纯 Overlay 紧凑无相机横条（`26px`）的窄窗宽度断点阶梯**：
   - **宽裕档（`GamePane` 宽 `w >= 460px`，覆盖 `1600×900`）**：`GameNoCameraTitle` 显示 `"Overlay UI active · No scene camera for world layers"`，右侧 `GameCreateCam2DBtn` 显示 `"+ Create 2D Camera"`。
   - **紧凑档（`280px <= w < 460px`，覆盖 `1024×720` 与 `880×640` 常规分栏）**：`GameNoCameraTitle` 缩为 `"Overlay active · No camera"`，右侧 `GameCreateCam2DBtn` 保持 `"+ Create 2D Camera"`。
   - **极窄档（`180px <= w < 280px`）**：`GameNoCameraTitle` 缩为 `"No camera"`（`w < 210px` 时收起标题文字仅保留琥珀相机图标 `GameNoCameraIcon`），右侧 `GameCreateCam2DBtn` 缩为 `"+ 2D Camera"`。
   - **超窄保底（`w < 180px`）**：仅保留左侧图标（`w >= 120px` 时）与右侧自适应宽按钮 `GameCreateCam2DBtn ("+ Cam")`，确保在任何可停靠面板宽度下恢复按钮均满足 `btn.x >= warning.x` 且 `btn.right <= warning.right`，单行零裁切、鼠标点击 100% 命中。
3. **一键新建 2D 相机恢复与撤销重做闭环**：
   - 点击 `"GameCreateCam2DBtn"` 调用既有 `state.create_canvas_object(app, "Camera2D", None, None, None)`：作为单笔可撤销场景事务创建并自动选中激活态正交相机 `Main Camera 2D`（`orthographic_size = 5.0, z = 10.0, active = true`）。
   - 创建当帧：`has_camera` 变为 `true`，`"GameNoCameraWarning"` 立即消失，`GameViewportStage` 高度自动回收 `26px` 并同步更新权威 `S_ref`（若处于离屏显式 `capture_game(slot)` 则按传入固定 `slot` 采样不受横条影响），世界精灵与上层 Overlay 同屏正常合成。
   - 按 `Ctrl+Z` 一步销毁新建相机并当帧恢复 `26px` 紧凑 `"GameNoCameraWarning"` 与 `"GameCreateCam2DBtn"`；按 `Ctrl+Y` 再次恢复相机；将场景既有失活相机重新设为 `active = true && SceneActive(true)` 时紧凑横条同样当帧自动消失。

---

## 6. 窄栏与多分辨率自适应规范

对齐编辑器既有三档窗口基准（`1600×900` 标准、`1024×720` 紧凑、`880×640` 含 `200px..225px` 极窄 `Inspector` 与矮上下分栏），界面必须满足以下跨面板无截断与状态一致规则：

1. **Inspector 双级宽度断点（基于 `inspector_available_width(tree, body)`）**：
   - **宽栏（`>= 260px`）**：采用标准左标签右控件 `prop_row`；`Padding` 显示为右侧 `2×2` 双列输入框 `[L][R]` / `[T][B]`；`Child Alignment` 左侧 `3×3`（`22×22px` 瓦片）配右侧方位名；`Control Child Size` 与 `Force Expand` 同行排列 `[x] Width  [x] Height`。
   - **紧凑／极窄栏（`< 260px`，含 `200px` 极窄态）**：
     - 启用 `compact_inspector_section`，所有多控件属性行（`Layout Kind`、`Padding`、`Cell Size`、`Grid Spacing`、`Start Corner / Axis`、`Constraint`、`Min / Preferred / Flexible`）切换为**标签置顶 + 控件行居下**纵向叠放。
     - `Padding`、`Cell Size`、`Grid Spacing` 每行最多并排 2 个等宽可伸缩输入框（带单字母前缀 `L / R / T / B` 或 `X / Y`），单框最小宽 `>= 78px`。
     - `Child Alignment` 标题行合并显示 `"Child Alignment · <Name>"`，下方独立一行放置 `3×3`（`20×20px` 瓦片，总宽 `66px`）点阵，零横向挤压。
     - `Control Child Size` 与 `Force Expand` 勾选标签自动缩写为 `[x] W` 与 `[x] H`。
     - `RectDrivenBanner` 内快捷按钮 `Select Parent` 与 `Edit Pref Size` 在 `< 240px` 时自动并排等分一行（各宽 `(avail - 16) / 2`）或上下叠放。
2. **Inspector 提示与警告文本逐词折行（严禁右越界或省略号丢失关键轴名）**：
   - `RectDrivenBanner`、`RectAuthoredSummary`、`LayoutReverseHint`、`LayoutRuntimeSummary`、`LayoutOverflowHint`、`LayoutGridIgnoreHint` 统一按 `wrap_width = (inspector_available_width(tree, body) - 16.0).max(120.0)` 逐词断行；首行固定为主键节点 ID，折行续行命名为 `<主键ID>::line_<k>`，确保在 `200px` 宽度下全部完整可读且 `right <= panel.right`。
3. **正常窗、窄窗与矮分栏下 Scene / Game 跨面板联动汇总矩阵**：

| 窗口与停靠案例 | Scene Overlay 逻辑尺寸来源（`P2-1`） | Scene 受控位置提示（`P3-1`） | Game 无相机提示与恢复（`P3-2`） |
| --- | --- | --- | --- |
| **`1600×900` · `2 by 3`**<br/>*(标准双视口同屏)* | 实时跟随右侧可见 `game_view` 逻辑槽（**S1**，或测试注入 **S2**）；多档缩放 Scene 绝不改变折行。 | `v_w >= 460px`，左下显示 `20px` 单行完整半透胶囊，远离顶部 `SceneToolsOverlay`。 | 纯 Overlay 显示 `26px` 顶条（完整说明 + `"+ Create 2D Camera"`），释放 `50px` 视口高度。 |
| **`1024×720` / `880×640` · `Default`**<br/>*(Game 页签隐藏，仅开 Scene)* | 冻结复用 `last_valid_game_slot`（**S3**，冷启动无缓存走 **S5**）；缩放 Scene 或改参数后 Scene 与 Inspector 保持一致。 | `v_w < 460px` 时外置 `SceneToolRail`，`v_h >= 132px` 显示 `34px` 双行完整提示，`< 132px` 切 `20px` 紧凑单行。 | 切至 `Game` 页签即刻展示紧凑 `26px` 顶条，恢复相机后 `Scene` 与 `Game` 同步保留原布局。 |
| **`880×640` · `2 by 3` / 手动矮分栏**<br/>*(窄 Scene + 窄矮 Game + `200px` Inspector)* | 固定 Game 目标尺寸（如 `400×210`）时，窄 Scene 在 `0.5× / 1.0× / 2.0×` 缩放下恒为 `3×2`，视口外图元严格裁剪。 | 矮视口 `v_h ∈ [62, 131]px` 收敛为单行紧凑提示并推入 `occupied`；超矮 `v_h - top_safe_y < 56px` 自动隐藏视口浮条转由 `StatusBar` 回显。 | `w < 460px` 自动缩略标题保留完整 `GameCreateCam2DBtn`；`content_h` 动态钳制使矮 `GamePane` 零底边裁切。 |

---

## 7. 逐项走查与可执行复现步骤（`L1`–`L16`）

### 7.1 走查与自动化断言矩阵（`L1`–`L16`）

实现与复验任务在 `--verify-canvas-auto-layout` 离屏自检及批次验收中，须按以下 `L1`–`L16` 逐项核验（像素坐标基于 [canvas-auto-layout.md §5](canvas-auto-layout.md) 原创夹具 `assets/canvas-auto-layout/scenes/Main.mscene.ron` 与 `Overlap.mscene.ron`，`ConstantPixelSize = 1.0`、`pixel_perfect = true`、容差 `0 px`）：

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
| **L13** | 固定 Game `400×210` 时正常与窄窗多档 Scene 缩放、裁剪与拾取（`P2-1`） | 加载 `Main.mscene.ron`，固定权威 Game 目标尺寸为 `400×210`，在 `1600×900`（正常窗）与 `1024×720`、`880×640`（窄窗）下选中 `CardGrid`：<br/>1) 在 `Scene 2D` 依次设置缩放 `cam_distance = 24.0`（缩小）、`12.0`（默认）、`5.0`（放大）并平移 `cam_target`，再切 `Scene 3D` 核对；<br/>2) 在各缩放档位将逻辑点 `(200, 170)`（裁剪线 `y=180` 内）与 `(200, 195)`（裁剪线外）投影到 `scene_view` 执行点击拾取，并测试平移出 `scene_view` 边界后的视口外点击。 | 1) 正常窗与两档窄窗的全部 Scene 缩放／平移档位下，Scene Overlay（`scene_view::layout::<bits>` 胶囊显示 `"Grid · 3×2"`）、Game 与 Inspector `LayoutRuntimeSummary` **始终一致保持 `3 cols × 2 rows`**，`CardGrid` 逻辑框恒为 `(30, 80, 340, 100)`、`Card_4` 恒为 `(150, 160, 100, 60)`，投影宽高比恒为 `400:210`；<br/>2) 视口内点击 `(200, 170)` 投影点**均命中 `Card_4`**，点击被 `y=180` 裁掉的 `(200, 195)` 投影点**均不命中 `Card_4`**；移出 `scene_view` 外的投影点不触发拾取，图元与辅助线严格裁在 `scene_view` 内。 |
| **L14** | 修改 Game 目标尺寸重折行及 Game 隐藏／零尺寸回退（`P2-1`） | 1) 保持 Scene 固定缩放，将有效 Game 目标尺寸从 `400×210` 改为 `400×300` → `640×360` → `400×210`（及切换 `GameAspectBtn`）；<br/>2) 在 `1024×720` 与 `880×640` 切至 `Default` 布局隐藏 `Game` 页签仅留 `Scene`，缩放 Scene 并将 `HeaderRow` `Spacing` 改为 `16` 后 `Ctrl+Z`；<br/>3) 模拟 `0×0` 坍缩 Game 槽位，以及清空缓存冷启动单 `Scene` 面板。 | 1) 改变实际 Game 尺寸后，Scene Overlay、Game 与 Inspector 同帧从 `3×2`（溢出裁剪）→ `3×2`（无溢出）→ `5×1` → `3×2` 重排，`scene_dirty == false`；<br/>2) `Game` 隐藏时稳定冻结最近有效尺寸 `400×210`（`3×2`），编辑 `Spacing` 时 Scene 与 Inspector 同步更新且 `Ctrl+Z` 还原；<br/>3) `0×0` 槽位不覆盖有效缓存、不产生零尺寸坍缩；冷启动无缓存时稳定回退至 `1280×720`（或 `ScaleWithScreenSize` 参考分辨率）。 |
| **L15** | 正常窗、窄窗与矮视口受控位置提示避让与穿透（`P3-1`） | 启用 `RectTool (T)` 选中 `SpacerFlex`：<br/>1) 在 `1600×900`（宽视口）、`880×640`（窄视口 `v_w < 420px`）核查提示；<br/>2) 拖动分割条将 `scene_view` 压至矮视口 `v_h = 110px`（及开启 `Timeline 2D` 预览横幅）与超矮视口 `v_h = 72px`（内嵌浮条时 `< 100px`）；<br/>3) 在提示条中心测试鼠标悬停与点击穿透。 | 1) 宽视口显示单行 `20px` 完整提示，窄视口（`v_h >= 132px`）折为双行 `34px` 完整可读无截断；<br/>2) `v_h = 110px` 自动收敛为单行紧凑提示，且与 `SceneToolsOverlay`、`SceneViewOverlay`、`Anim2dPreviewBanner_scene_view` 及 `scene_view::canvas::*` / `scene_view::layout::*` 标签两两零重叠；超矮视口自动隐藏 `scene_view` 内浮条（零遮挡顶部工具栏与中央手柄）；<br/>3) 悬停提示条中心 `hover_name == "scene_view"`，穿透点选／拖拽无阻断。 |
| **L16** | 纯 Overlay 紧凑无相机提示与新建 2D 相机恢复（`P3-2`） | 1) 打开无相机的 `Main.mscene.ron`，在 `1600×900`、`1024×720`、`880×640`（`2 by 3` 窄矮 `GamePane`）检查 `GameNoCameraWarning` 与 `GameCreateCam2DBtn`，对比无 Overlay 空场景；<br/>2) 点击 `GameCreateCam2DBtn` 创建相机，再按 `Ctrl+Z` 撤销、`Ctrl+Y` 重做；<br/>3) 运行 `--verify-canvas-editor` 复核既有相机恢复用例。 | 1) 空场景保持居中 `76px` 引导卡；纯 Overlay 场景渲染 **`26px` 单行紧凑顶条** `GameNoCameraWarning`，恒满足 `warning.y + warning.height <= game.y + 0.5` 且不越出 `GamePane`，`GameCreateCam2DBtn` 在正常窗与 `880×640` 窄窗下均完整可见且点击 `hover_name == "GameCreateCam2DBtn"`；<br/>2) 点击后单事务创建激活态正交 `Main Camera 2D`，横条当帧消失、视口释放 `26px`；`Ctrl+Z` 移除相机并恢复 `26px` 横条与按钮；<br/>3) `--verify-canvas-editor` 退出码 `0`。 |

### 7.2 可执行后台复现与验证命令（`--nographics` 零前台干扰）

所有临时验证截图与回执统一输出至 `tmp/docs-artifacts/testing-batches/canvas-auto-layout/`（严禁写入 `docs/` 或遗留临时编译目录）：

```powershell
# 1. 按包语法与架构门禁快速校验（确保单文件 <= 600 行）
python scripts/check-arch.py
cargo check --locked --offline -p me-ui -p me-ui-bridge -p me-editor -p me-player

# 2. 构建双端 Release 并执行自动布局全量离屏走查（覆盖 L1–L16，含正常窗与 1024×720 / 880×640 窄窗）
cargo build --locked --offline --release -p me-editor -p me-player
$out = "tmp/docs-artifacts/testing-batches/canvas-auto-layout/verify-p2-p3"
& target/release/me-editor.exe --nographics --verify-canvas-auto-layout "$out/editor"
pwsh -File scripts/verify-canvas-auto-layout.ps1 -Editor target/release/me-editor.exe -Player target/release/me-player.exe

# 3. 定向回归既有无相机恢复与窄窗工具栏契约
& target/release/me-editor.exe --nographics --verify-canvas-editor "$out/legacy-canvas"
& target/release/me-editor.exe --nographics --verify-canvas-narrow "$out/narrow-canvas"
```
