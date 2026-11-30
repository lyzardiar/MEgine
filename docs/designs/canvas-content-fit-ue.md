# Canvas 内容自适应与文本固有尺寸的 Inspector 与预览交互 UE 规格书

- **任务编号**：`task_08f1c274`
- **上游系统规格**：[canvas-content-fit.md](canvas-content-fit.md)（`task_42988c70`，提交 `8125391`）
- **关联界面基线**：[canvas-auto-layout-ue.md](canvas-auto-layout-ue.md) · [canvas-mask-scroll-input-ue.md](canvas-mask-scroll-input-ue.md) · [canvas-render-modes-and-input-ue.md](canvas-render-modes-and-input-ue.md)
- **本地交互线框图（存放于 `tmp/`，不入库）**：
  - 挂载入口、自适应检视器与逐轴控制源识别：`tmp/docs-artifacts/canvas-content-fit-ue/01-inspector-and-axis-sources.svg`
  - 轴冲突与环路定位修复、Scene 生长预览及作者值恢复：`tmp/docs-artifacts/canvas-content-fit-ue/02-conflicts-cycles-and-restore.svg`
  - 文本同源折行、滚动偏移 `110 -> 40 / 0` 同帧钳制与 `200 px` 窄栏：`tmp/docs-artifacts/canvas-content-fit-ue/03-text-wrap-scroll-clamp-and-narrow.svg`

---

## 1. 设计目标、模块预算与公共视觉契约

### 1.1 核心交互目标

本规格在 [canvas-auto-layout-ue.md](canvas-auto-layout-ue.md) 与 [canvas-mask-scroll-input-ue.md](canvas-mask-scroll-input-ue.md) 已有编辑入口之上，定义 `ContentSizeFitter`、`UiText` 固有尺寸测量与 `ScrollRect` 内容自适应的完整编辑器交互：
1. **组件添加与快捷联动**：复用 `+ Add Component > Layout`、`Fold_ScrollRect` 与 `Fold_UiText` 提供一键挂载与垂直滚动自适应配置。
2. **明确每个轴的控制来源（Per-Axis Control Source）**：在 `Fold_Rect`、`Fold_ContentSizeFitter` 与 Scene `RectTool` 中按 `X` / `Y` 两轴独立标识 **`🔗 Group`（父容器控制）**、**`📐 Fit`（自身自适应控制）**、**`🖥 Viewport`（屏幕根固定）** 与 **`✎ Authored`（手动作者值）** 四类唯一控制源。
3. **冲突与环路就地诊断及一键修复**：对 `LayoutAxisConflict`、`LayoutCycleDetected`、`UnsupportedCanvasRootFitter` 提供去重告警、父子双向定位与单步可撤销修复按钮。
4. **同源文本折行预览、同帧滚动钳制与无损恢复**：实时展示 `TextEngine::measure_canvas_text` 同源行数与高度，验证内容缩短时 `ScrollRect` 在同一帧内将偏移从 `110` 硬钳制到 `40` 或 `0` 并同步更新裁剪与命中；停用或移除组件立即恢复原作者 `RectTransform`。

### 1.2 架构门禁拆分方案（严守 [check-arch.py](../../scripts/check-arch.py) 单文件 `<= 600` 行）

| 模块路径 | 行数预算 | 职责边界 |
| --- | --- | --- |
| `crates/me-editor/src/canvas_content_fit_ui.rs` | `<= 320` 行 | 渲染 `Fold_ContentSizeFitter`、四遍测量摘要、`Fold_UiText` 固有度量摘要、冲突诊断卡片及 `< 260 px`（含 `200 px`）窄栏纵向叠放与按词折行。 |
| `crates/me-editor/src/canvas_layout_ui.rs` · `canvas_layout_actions.rs` | 各 `<= 380` 行 | 扩展 `Fold_Rect` 逐轴控制源识别矩阵（整合 `🔗 Group` 与 `📐 Fit`）、处理 `Add2D_ContentSizeFitter`、冲突一键修复、`ScrollRect` 快捷自适应配置与显式 `Bake Fitted Size` 批量事务。 |
| `crates/me-editor/src/rect_tool_layout.rs` · `canvas_clip_gizmos.rs` | 各 `<= 260` 行 | 在 Scene `RectTool (T)` 中对 `📐 Fit` 锁定轴绘制青蓝锁定菱形与绕 `Pivot` 生长箭头，并与 `ScrollRect` 琥珀幽灵溢出外框同帧联动。 |
| `crates/me-editor/src/headless_canvas/content_fit.rs` | `<= 420` 行 | 实现 `--nographics --verify-canvas-content-fit <out>`，覆盖 `F1`–`F11` 全部检视器、文本换行、同帧滚动钳制、冲突修复、撤销恢复与窄栏断言。 |

### 1.3 两项强制视觉与命中不变量

1. **装饰子节点 `"::"` 命中冒泡规则**：所有下拉按钮、快捷修复按钮、诊断卡片及 Scene 辅助标记内部的纯展示子节点名称**必须包含 `"::"`**（如 `"FitterVertPickBtn::lbl"`、`"Btn_FitterSelectParent::lbl"`、`"scene_view::fit_arrow"`），防止吞掉指针事件。
2. **细线与小菱形 `corner_radius: 0.0` 规则**：Scene 2D 中所有 `<= 6.0 px` 的锁定菱形、生长方向指示线与 `ScrollRect` 溢出引导线必须显式设置 `corner_radius: 0.0`，防止默认 `6.0 px` SDF 圆角裁空图元。

---

## 2. 组件添加、快捷配置与 `Inspector` 面板规范

### 2.1 创建与挂载入口矩阵

| 入口位置 | 菜单项 / 按钮节点 ID | 可用条件与防呆提示 | 执行结果（单笔可撤销 `TransactionBatch`） |
| --- | --- | --- | --- |
| `+ Add Component > Layout`（及顶栏 `Component > Layout`） | `Add2D_ContentSizeFitter` (`"Content Size Fitter"`) | • 未选中实体：置灰 `"Select an object"`<br>• 已挂 `ContentSizeFitter`：置灰 `"Already added"`<br>• 检视 `ScreenSpaceOverlay / Camera` 根：置灰 `"ScreenSpace Canvas root size is fixed by viewport"`（`WorldSpace` 根正常开放）<br>• 仅有 3D `Transform`：同笔事务自动升级为默认 `RectTransform` | 挂载 `ContentSizeFitter { enabled: true, horizontal_fit: Unconstrained, vertical_fit: Unconstrained }` 并展开 `Fold_ContentSizeFitter`（若同实体已挂 `UiText` 且无父 `UiLayoutGroup` 控制，保留默认 `Unconstrained` 供按轴选择，或点下方快捷按钮一键设为 `PreferredSize`）。 |
| `GameObject > UI` / `Hierarchy + > UI` / `Scene 右键 > UI` | `Menu_CreateUiAutoScrollView` (`"Auto-Fit Scroll View"`) | 任意编辑态（Play 态置灰 `"Read-only while playing"`） | 在 `Menu_CreateUiScrollView` 三层结构基础上，直接为 `Content` 预挂 `UiLayoutGroup::Vertical { padding: (10,10,10,10), spacing: 10, control_w/h: true, force_expand_w: true }` 与 `ContentSizeFitter { horizontal_fit: Unconstrained, vertical_fit: PreferredSize }`，整组为 1 条复合 Undo。 |
| `Fold_ScrollRect` 内部 `Content` 引用槽下方 | `Btn_ScrollSetupAutoContent` (`"+ Setup Vertical Auto-Fit on Content"`) | `ScrollRect.content` 已绑定合法子实体，且该 `Content` 尚未挂载启用态 `ContentSizeFitter` | 单笔复合事务校准 `Content` 为顶对齐水平拉伸（`anchor [0,1]..[1,1], pivot [0.5, 1.0], Left/Right = 0`），按需补齐 `UiLayoutGroup::Vertical` 并挂载 `ContentSizeFitter(Unconstrained, PreferredSize)`，`Ctrl+Z` 一步回退。 |
| `Fold_UiText` 底部固有度量栏旁 | `Btn_TextAddFitter` (`"Fit Rect to Text"`) | 实体含 `UiText`、未挂 `ContentSizeFitter` 且至少一轴未被父 `UiLayoutGroup` 接管 | 自动挂载 `ContentSizeFitter`，将未被父容器控制的轴设为 `PreferredSize`（受父控制的轴保持 `Unconstrained`，天然避免冲突）。 |

- **`Hierarchy` 微章扩展（`canvas_binding_ui::badge`）**：
  - 仅挂载启用态 `ContentSizeFitter`（且任一轴非 `Unconstrained`）：显示青蓝微章 `"Fit:H"` / `"Fit:V"` / `"Fit:HV"`。
  - 同时挂载 `UiLayoutGroup` 与启用态 `ContentSizeFitter`（如 `ScrollRect` 下的 `Content`）：合并显示 `"VBox·Fit"` / `"HBox·Fit"` / `"Grid·Fit"`；存在冲突或环路时显示琥珀色 `"⚠ Fit"`。

### 2.2 `Fold_ContentSizeFitter` 字段布局与状态表

组件折叠头 ID 为 `Fold_ContentSizeFitter`（标题 `"Content Size Fitter"`，左侧启用框 `FitterEnableToggle`，图标 `ic::MAXIMIZE_2`，色彩 `pk::IC_CANVAS #38BDF8`，右侧菜单 `CompMenu_ContentSizeFitter ("⋮")`）：

```text
▾ [✓] Content Size Fitter                                      [⋮]
  Horizontal Fit              [ Unconstrained                ▾ ]
  Vertical Fit                [ Preferred Size               ▾ ]
  ┌──────────────────────────────────────────────────────────────┐
  │ Axis X (Pass 1→2): Min 20 · Pref 280 → Final 280 px (✎ Stretch)│
  │ Axis Y (Pass 3→4): Min 20 · Pref 270 → Final 270 px (📐 Fit)   │
  └──────────────────────────────────────────────────────────────┘
```

| 控件节点 ID | 对应字段 | 取值与交互规则 |
| --- | --- | --- |
| `FitterEnableToggle` | `enabled: bool` | 默认 `true`。取消勾选时标题显示 `"(Disabled)"`，下方选择器置灰保留原配置；**当帧立即释放受 `SelfFitter` 控制的轴，零损耗恢复原作者 `RectTransform`（或父容器分配值）**。Play 态置为 `::readonly`。 |
| `FitterHorizPickBtn` | `horizontal_fit: ContentFitMode` | `OpenMenu::CanvasPicker` 三选一：`Unconstrained` \| `Min Size` \| `Preferred Size`。单笔 `Edit::ContentSizeFitter` 提交；当该轴发生 `LayoutAxisConflict` 时描边切换为 `pk::WARN (#F5A524)`。 |
| `FitterVertPickBtn` | `vertical_fit: ContentFitMode` | 同上（对应垂直轴 Pass 3 测量结果，消费 Pass 2 已确定的最终宽度 `final_w`）。 |
| `FitterResolvedSummary` | 四遍求解只读读数 | 实时读取 `CanvasFrame` 对当前节点的测量快照，分两行展示 `Axis X (Pass 1→2)` 与 `Axis Y (Pass 3→4)` 的 `Min`、`Pref`、`Final` 逻辑尺寸及生效控制源简称（`🔗 Group` / `📐 Fit` / `✎ Authored` / `🖥 Viewport`）。 |
| `FitterDiagBanner` | 冲突与环路诊断卡 | 仅在触发第 3.2 节四类诊断之一时按需展开，提供明确原因文案与单步可撤销修复／定位按钮。 |

**`CompMenu_ContentSizeFitter ("⋮")` 菜单动作**：
1. `FitterMenu_Reset ("Reset to Unconstrained")`：将双轴重置为 `Unconstrained`、`enabled = true`。
2. `FitterMenu_Bake ("Bake Fitted Size to RectTransform & Disable")`：显式固化当前自适应尺寸（详见第 5.2 节）。
3. `FitterMenu_Remove ("Remove Component")`：写入 `Edit::ContentSizeFitter(None)`，节点尺寸当帧无损恢复原作者 `RectTransform`。

### 2.3 `Fold_UiText` 同源固有尺寸预览与 `Fold_ScrollRect` 实时偏移联动

1. **`Fold_UiText` 底部新增 `UiTextIntrinsicSummary`（只读测量预览卡）**：
   - 直接展示同帧 `TextEngine::measure_canvas_text`（与 `canvas_draw.rs` 100% 共用 `Metrics`、`Wrap` 与 `layout_cache`）在当前节点最终宽度 `final_w` 下的测量真值：
     - 开启 `Word Wrap` 时：`"Intrinsic @ W <final_w> px: <line_count> lines × <line_h> px = Pref H <pref_h> px (Natural W: <nat_w> px)"`（例如夹具 `StoryText` 在 `320×240` 下显示 `"Intrinsic @ W 260 px: 2 lines × 20 px = Pref H 40 px"`；视口缩至 `200×240` 后当帧更新为 `"Intrinsic @ W 140 px: 4 lines × 20 px = Pref H 80 px"`）。
     - 关闭 `Word Wrap` 时：`"Intrinsic (Unwrapped): <nat_w> × <pref_h> px (<line_count> lines)"`。
     - 空文本 `""` 时：`"Intrinsic: 0 × 0 px (Empty text)"`。
   - 若同实体同时挂载 `UiLayoutElement` 且显式启用了 `preferred_width / preferred_height`，追加灰字提示 `"Overridden by Layout Element Preferred Size"`。
2. **`Fold_ScrollRect` 实时滚动与钳制读数升级（衔接 `Lbl_ScrollMetrics`）**：
   - 将 [canvas-mask-scroll-input-ue.md](canvas-mask-scroll-input-ue.md) 的 `Lbl_ScrollMetrics` 精确关联至 Pass 5 钳制输出：
     `VP: <Vw>×<Vh> | Content: <Cw>×<Ch> [Fit] | Δ: (<Δx>, <Δy>) | Offset: (<left>, <top>) · Norm: (<nx>, <ny>)`
   - 当 $\Delta_y == 0$（如内容缩短至 `110 <= 160`）时，`Input_ScrollNormY` 置灰显示 `1.00 (Top Pinned · Δy = 0)`，直观反映顶部归零钳制状态。

---

## 3. 逐轴控制来源识别（Per-Axis Control Source）与冲突定位修复

### 3.1 单轴唯一控制源真值表与 `Fold_Rect` 视觉编码

对于任意含 `RectTransform` 的节点 $E$，其水平轴（`X`）与垂直轴（`Y`）在 Pass 2 与 Pass 4 中**各自独立**归属于以下四种控制源之一（严格遵循上游优先级 **`ParentGroup > SelfFitter > AuthoredRect`**）：

| 控制源枚举 | 单轴判定条件（对轴 $A \in \{X, Y\}$ 独立求值） | `Fold_Rect` 对应字段状态与视觉徽章 | `Pos X / Pos Y`、`Pivot` 与 `Rotation Z` 状态 |
| --- | --- | --- | --- |
| **1. `ScreenCanvasRoot`** | $E$ 自身挂载 `UiCanvas` 且 `render_mode != WorldSpace` | 整框显示只读视口摘要 `"🖥 Driven by Canvas & Scaler"` | 隐藏（由屏幕／相机投影决定） |
| **2. `ParentGroup`** | $E$ 激活、非独立 `UiCanvas`、`ignore_layout == false`，且直接父节点启用 `UiLayoutGroup` 控制轴 $A$（`Grid` 控双轴；线性组 `child_control_A == true`） | **只读锁定**：描边 `pk::WARN (#F5A524)` 配深底 `#181A22`，前缀 **`🔗`**，显示父容器分配的实时像素宽／高 | `Pos X / Pos Y` 与 `Anchors` **同步受父容器锁定（`🔗`）**；`Pivot` 与 `Rotation Z` 可编辑 |
| **3. `SelfFitter`** | 不满足 `1`、`2`，且 $E$ 挂载 `ContentSizeFitter { enabled: true }` 且 `fit_mode(A) != Unconstrained` | **只读锁定**：描边 **`pk::IC_CANVAS (#38BDF8)` 配深底 `#16202A`**，前缀 **`📐`**，显示自身自适应求得的 `final_w / final_h`（若该轴原为拉伸锚点，合并显示只读 `📐 Fitted Width/Height` 取代 `Left/Right` 或 `Top/Bottom`） | **若无父 `UiLayoutGroup`：`Pos X / Pos Y`、`Anchors`（点锚定位）、`Pivot`（决定生长方向！）与 `Rotation Z` 全部保持可编辑 `✎`**；若有父组但父组未控该尺寸轴，则仅 `Pos X/Y` 受父组锁定 `🔗` |
| **4. `AuthoredRect`** | 其余全部情形（无父组控制该轴，且自身无启用态 Fitter 或该轴为 `Unconstrained`） | **正常可编辑（`✎`）**：标准边框 `pk::INPUT_BORDER`，直接读写作者 `size_delta[A]`（或拉伸态边距 `Left/Right`、`Bottom/Top`） | 无父组时全部可编辑；有父组时 `Pos X/Y` 锁定 `🔗` |

- **混合双轴横幅与作者原值保真行（`RectDrivenBanner` + `RectAuthoredSummary`）**：
  - 当两轴分属不同非手动源（例如：父 `Vertical` 设 `Control W = true, Control H = false`，而子项设 `Vertical Fit = PreferredSize`）时，`Fold_Rect` 顶部横幅逐轴清晰列出：
    `"X: 🔗 Driven by 'RootColumn'  |  Y: 📐 Driven by ContentSizeFitter (Preferred)"`
  - 下方常驻灰字保真行 `RectAuthoredSummary`：`"Authored Size preserved: W <sw>, H <sh> (untouched in scene)"`，明确告知用户底层作者尺寸未遭篡改。

### 3.2 四类冲突与环路诊断、双向定位与一键修复矩阵

所有诊断在 `CanvasRuntime` 中按 `(canvas, entity, issue_kind, axis)` 去重输出单条 Console `WARN`（同一连续故障不刷屏），并在 `Inspector` 提供单步可撤销的一键修复：

| 诊断码（对齐系统规格 §3.2） | 精确触发条件 | 运行时确定性回退行为 | `FitterDiagBanner` 文案与一键定位／修复动作 |
| --- | --- | --- | --- |
| **`LayoutAxisConflict`** | 某轴 $A$ 控制源为 `ParentGroup`，同时自身 `ContentSizeFitter.enabled == true` 且 `fit_mode(A) != Unconstrained` | **父 `UiLayoutGroup` 独占胜出**，忽略子项轴 $A$ 的 `ContentSizeFitter`（另一非受控轴若有 Fitter 仍正常生效） | 琥珀卡（`pk::WARN`）：`"⚠ LayoutAxisConflict (<Axis>) — Parent '<ParentName>' controls <Axis> size; Fitter on <Axis> is ignored."`<br>• **`Btn_FitterSetUnconstrained ("Set <Axis> Unconstrained")`**（单笔事务将冲突轴改为 `Unconstrained`）<br>• **`Btn_FitterSelectParent ("Select Parent Group")`**（跳转选中父容器，方便关闭父容器 `Control Child <Axis>`） |
| **`LayoutCycleDetected`** | 容器 $P$ 在轴 $A$ 启用 `SelfFitter`，且其参与排布的直接激活子项 $C$ 在同轴 $A$ 使用拉伸锚点（`anchor_min[A] != anchor_max[A]`）且无显式 `UiLayoutElement.preferred_A` | **阻断递归回读**，测量 $C$ 时在轴 $A$ 采用安全回退值 `max(0.0, C.size_delta[A])`，零振荡收敛 | 红／琥珀警示卡（`pk::ERR` 描边）：<br>• **检视父 $P$ 时**：`"⚠ LayoutCycleDetected — Child '<ChildName>' stretches on <Axis> inside auto-fit parent (fallback size used)."` + **`Btn_FitterSelectCycleChild ("Select '<ChildName>'")`** + **`Btn_FitterFixChildAnchor ("Convert Child to Fixed Anchor")`**（单笔事务将问题子项轴 $A$ 锚点设为 `0.5` 并写入正尺寸）<br>• **检视子 $C$ 时**：在 `Fold_Rect` 显示关联提示 + `[Select Auto-Fit Parent]` + `[Use Fixed Anchor]`（或为 $C$ 添加 `UiLayoutElement.preferred_A` 合法消解环路） |
| **`UnsupportedCanvasRootFitter`** | 实体自身为 `ScreenSpaceOverlay` 或 `ScreenSpaceCamera` 画布根，且启用 `ContentSizeFitter` 任一轴非 `Unconstrained` | 忽略根上 `ContentSizeFitter`，画布根保持视口尺寸（注：`WorldSpace` 画布根合法支持 `ContentSizeFitter`） | 琥珀卡（`pk::WARN`）：`"⚠ UnsupportedCanvasRootFitter — ScreenSpace Canvas size is fixed by viewport (WorldSpace supported)."`<br>• **`Btn_FitterDisable ("Disable Fitter")`** |
| **`VerticalGridHorizontalFitNote`** | 同实体挂载 `UiLayoutGroup::Grid { constraint: Flexible, start_axis: Vertical }` 且 `horizontal_fit != Unconstrained` | Pass 1 水平测量按作者基准高度估算列数求宽，不反向回流迭代，保持单遍 $O(N)$ | 次级说明条 `FitterGridOrderNote`（`pk::MUTED`）：`"ℹ Horizontal fit estimates column count from authored height in Pass 1."` |

---

## 4. Scene / Game 预览、生长方向手柄与同帧滚动钳制反馈

### 4.1 Scene `RectTool (T)` 对 `📐 Fit` 自适应节点的交互规则

1. **按轴过滤缩放手柄与生长方向可视化（`rect_tool_layout.rs`）**：
   - 当选中含 `SelfFitter` 控制轴的节点时：
     - **受 `SelfFitter` 控制的轴**：隐藏白底可拖拽缩放手柄，在对应边中点改绘 `6 × 6 px` 黑底青蓝边（`#38BDF8`，`corner_radius: 0.0`）锁定小菱形；并根据当前 `Pivot` 绘制细青蓝生长箭头（如 `Pivot Y = 1.0` 时在底边中点绘制向下微箭头 `↓`，`Pivot Y = 0.5` 时上下双向微箭头 `↕`，`Pivot X = 0.0` 时在右边绘制向右微箭头 `→`），直观解释自适应增减时哪条边固定、哪条边伸缩。
     - **未受控轴与自由变换**：若另一轴为 `AuthoredRect`（如 `ScrollRect.Content` 的水平边距，或单轴自适应气泡框的固定宽），对应边中点保留标准白底青边缩放手柄可自由拖拽；若无父 `UiLayoutGroup`，内部拖拽移动（`Move`）、拖拽 `Pivot` 圆柄（调整生长基准点）与外延 `Rotate` 柄全部正常可用。
2. **与 `ScrollRect` 幽灵溢出框的同帧联动（`canvas_clip_gizmos.rs`）**：
   - 选中 `Scroll_Root`、`Viewport` 或自适应 `Content` 时，Scene 2D 同时绘制亮蓝实线 `Viewport` 框（`#61AFEF`）与琥珀点划线 `Content` 完整自适应包络框（`#E5C07B99`，`corner_radius: 0.0`），底部实时标注 `▼ Fit H: <Ch> px (Δy: +<Δy> px)`（当内容缩短至 $\Delta_y == 0$ 时即时变为 `✓ Fits in Viewport (Δy: 0)`）。

### 4.2 内容缩短时 `ScrollRect` 同帧偏移钳制、裁剪与命中同步契约

在 Editor（编辑态预览及 Play 模式）与独立 Player 中，凡发生 `UiText.text` 变更、字号调整、视口 Resize 或子项 `SceneActive` 增删，当帧 `CanvasRuntime::layout_frame_with_text` 必须在**同一帧内连续走完 Pass 1–5**，绝不允许出现“第 $k$ 帧高度缩短留白、第 $k+1$ 帧才钳制滚回”的单帧滞后：
- **滚到底后部分缩短（如夹具 `top_scroll = 110`，禁用 `Item_2` 使 `Content` 高 `270 -> 200`、`Δy: 110 -> 40`）**：同帧 Pass 5 将 `top_scroll` 从 `110` 硬钳制至 `40`（`n_y` 保持 `0.000`），`Item_1` 在当帧即刻落位至视口底沿 `(30, 140, 260, 60)`，同帧像素绘制无底边悬空，且同帧点击 `(160, 170)` 立即准确命中 `Item_1`。
- **滚到底后缩至小于等于视口（如切短文并仅留 `Item_0` 使 `Content` 高 `270 -> 110 <= 160`、`Δy: 110 -> 0`）**：同帧 Pass 5 将 `top_scroll` 从 `110` 硬钳制归 `0`（`n_y` 跳变为 `1.000`），内容顶边当帧贴回视口顶边，`Item_0` 回归 `(30, 90, 260, 60)`，同帧点击 `(160, 120)` 命中 `Item_0`、点击下方已腾空的 `(160, 170)` 精确返回无按钮命中。
- **停在顶部或中段时尾部追加子项（如 `top_scroll = 0`，激活 `Item_3` 使 `Content` 高 `270 -> 340`、`Δy: 110 -> 180`）**：`clamp(0, 0, 180) = 0`，当前可视区子项屏幕坐标纹丝不动，无跳屏干扰。

---

## 5. 恢复手动编辑、撤销重做与窄栏自适应规范

### 5.1 停用／移除后作者值恢复与撤销重做矩阵

| 用户操作或生命周期事件 | 作者 `RectTransform` 与运行时 `CanvasNode` 变化 | 场景脏标与 `Ctrl+Z / Ctrl+Y` 行为 |
| --- | --- | --- |
| **1. 取消勾选 `FitterEnableToggle` (`true -> false`)** | 写入单笔 `Edit::ContentSizeFitter`；节点当帧立即还原持久化在 ECS 中的原作者 `size_delta`（如夹具 `Content` 从 `270 px` 恢复为作者原值 `300 px`），`Fold_Rect` 与 `RectTool` 手柄同步解锁。 | 记 1 条事务；`Ctrl+Z` 恢复 `enabled = true` 与自适应高度 `270 px`；`Ctrl+Y` 再次恢复手动 `300 px`。 |
| **2. 单轴切回 `Unconstrained`** | 仅该轴当帧恢复原作者 `size_delta[axis]`（若无父组控制）并解锁该轴手柄，另一轴保持原状态。 | 记 1 条事务，`Ctrl+Z / Ctrl+Y` 单轴精确往返。 |
| **3. 点击 `CompMenu_ContentSizeFitter > Remove Component`** | 写入 `Edit::ContentSizeFitter(None)`；移除组件并立即无损恢复原作者 `RectTransform`。 | `Ctrl+Z` 完整还原刚才的 `ContentSizeFitter`（含双轴枚举与启用态）及自适应尺寸。 |
| **4. 修改 `UiText.text`、切换子项 `Active` 或缩放视口** | 视口缩放（`320×240` ↔ `200×240`）纯改运行期 `CanvasNode`；修改文本或子项激活态仅写对应 `Edit::Text` / `SceneOp::SetActive`，**全程对自适应节点的作者 `RectTransform` 0 字节写入**。 | 视口缩放**不置 `scene_dirty`、不写 Undo 栈**；`Ctrl+Z` 撤回文本修改后，折行行数、`Content` 高度与 `Δy` 当帧自动回退。 |
| **5. Play 模式滚动与缩短钳制 → 点击 `Stop`** | Play 期间动态修改文本、禁用按钮并将 `top_scroll` 经 `110 -> 40 -> 0` 钳制；点击 `Stop` 从编辑快照原子恢复。 | `Stop` 后 `StoryText.text`、`Item_*` 激活态、初始 `normalized_position`、作者 `RectTransform`、选中项、脏标与 Undo 栈 100% 恢复进 Play 前状态。 |
| **6. 显式点选 `CompMenu_ContentSizeFitter > Bake Fitted Size to RectTransform & Disable`** | **唯一允许写回作者尺寸的显式命令**：读取当前帧受 `SelfFitter` 控制轴的 `final_size` 写入自身 `RectTransform`（保持视觉矩形 0 像素跳变），同时将 `ContentSizeFitter.enabled` 置为 `false`，合并进**同一 `TransactionBatch ("Bake Content Size Fitter")`**。 | `Ctrl+Z` **单步原子回退**：同时恢复烘焙前的原始作者 `size_delta`（如 `300 px`）并重新启用 `ContentSizeFitter`！ |

### 5.2 窄栏与 `200 px` 极窄 `Inspector` 自适应规则

覆盖 `1600×900`（标准宽栏 `>= 300 px`）、`1024×720`（紧凑栏 `230..260 px`）与 `880×640`（拖拽分割条至 `200.0..225.0 px` 极窄栏）：
1. **`< 260 px` 标签上移叠放**：`Horizontal Fit` 与 `Vertical Fit` 自动切换为上行标题（高 `16 px`）+ 下行全宽下拉框（高 `22..24 px`），完整显示 `"Unconstrained"` / `"Preferred Size"` 零截断。
2. **摘要与诊断逐词折行**：`FitterResolvedSummary`、`UiTextIntrinsicSummary`、`RectDrivenBanner`、`RectAuthoredSummary` 与 `FitterDiagBanner` 统一按 `wrap_width = (inspector_available_width(tree, body) - 16.0).max(120.0)` 逐词断行（首行主键 ID，续行 `<ID>::line_<k>`），严禁越过面板右边界或以省略号吞掉轴名与错误码。
3. **冲突卡片修复按钮纵向堆叠**：当 `inspector_available_width < 260 px` 时，`FitterDiagBanner` 内的双修复按钮（如 `Set Horizontal Unconstrained` 与 `Select Parent Group`）自动改为上下两行全宽堆叠（每行高 `22 px`），确保文字完整且中心点 100% 可点击，`InspectorBody` 滚轮可顺畅滚达底部。

---

## 6. 逐项走查验收步骤（`F1`–`F11`）

实现任务通过 `me-editor --nographics --verify-canvas-content-fit <out>` 与 `me-player --canvas-event-script` 在固定夹具 `assets/canvas-content-fit/scenes/Main.mscene.ron`（`ConstantPixelSize = 1.0`、`pixel_perfect = true`、`StoryText` 单行高 `20 px`、容差 `0 px`）上逐项核验以下 `F1`–`F11` 用例：

| 编号 | 走查场景 | 模拟界面操作 / 事件输入 | 预期界面状态、精确像素矩形、滚动偏移与撤销断言 |
| --- | --- | --- | --- |
| **F1** | 组件挂载、防重与 `ScrollRect` 一键配置 | 1) 新建 `Scroll View`，选中其 `Scroll_Root` 点击 `Btn_ScrollSetupAutoContent`；<br/>2) 选中 `Content` 打开 `+ Add Component > Layout` 检查防重提示；<br/>3) 执行 `Ctrl+Z / Ctrl+Y`。 | 1) 单笔事务为 `Content` 配齐顶对齐水平拉伸锚点、`UiLayoutGroup::Vertical` 与 `ContentSizeFitter(Unconstrained, PreferredSize)`；<br/>2) 菜单中 `Content Size Fitter` 置灰显示 `"Already added"`；<br/>3) `Ctrl+Z` 一步撤回全部新增配置，`Ctrl+Y` 完整重做。 |
| **F2** | 逐轴控制来源区分（`🔗` vs `📐` vs `✎`） | 打开固定夹具，依次检视 `Content`（X 拉伸、Y 自适应，作者原 `size_delta.y = 300`）与其子项 `StoryText`（受父 `Vertical` 控制双轴）。 | 1) `Content` 的 `Fold_Rect`：X 轴 `Left/Right` 为可编辑 `✎`，Y 轴 `Height` 呈青蓝只读 **`📐 250`**（短文初态），`RectAuthoredSummary` 显示原高 `300` 保真；Scene `RectTool` 开放左右手柄、底边绘青蓝锁定菱形与向下箭头；<br/>2) `StoryText` 的 `Fold_Rect`：`Pos X/Y` 与 `Width/Height` 全部呈琥珀只读 **`🔗`**（父 `Content` 控制）。 |
| **F3** | 文本测量与绘制同源折行（`1 → 2 → 4` 行） | 1) 在 `320×240` 下核对初始短文（`"Short note"`）状态；<br/>2) 点击 `Btn_ToggleText` 切为长文（宽 `260 px` 下 2 行）；<br/>3) 将视口缩窄至 `200×240`（`StoryText` 宽变为 `140 px`）。 | 测量行数与实际渲染字形行数 100% 一致：<br/>1) 短文（`320×240`）：`UiTextIntrinsicSummary` 显示 `1 line · 20 px`，`StoryText = (30,60,260,20)`，`Content` 高 `250`、`Δy = 90`，`Item_0 = (30,90,260,60)`，点 `(160,120)` 命中 `Item_0`；<br/>2) 长文（`320×240`）：`2 lines · 40 px`，`StoryText = (30,60,260,40)`，`Content` 高 `270`、`Δy = 110`，`Item_0 = (30,110,260,60)`，点 `(160,140)` 命中 `Item_0`；<br/>3) 窄视口（`200×240`）：`4 lines · 80 px`，`StoryText = (30,60,140,80)`，`Content` 高 `310`、`Δy = 150`，`Item_0 = (30,150,140,60)`（点 `(100,180)` 命中），`Item_1 (30,220,140,60)` 落在视口底边 `y = 210` 外被严格裁剪且不响应点击；视口缩放后 `scene_dirty == false`。 |
| **F4** | 停在顶部时尾部追加子项不跳屏 | 在 `320×240` 长文态（`top_scroll = 0, n_y = 1.0`）点击顶栏 `Btn_ToggleItem3` 激活 `Item_3`，再点一次恢复禁用。 | 激活后 `Content` 高 `270 -> 340`、`Δy: 110 -> 180`，**`top_scroll` 保持 `0` 不跳动**，`Item_0` 维持 `(30,110,260,60)` 原位静止。 |
| **F5** | 滚到底后部分缩短：同帧钳制 `110 -> 40` 及裁剪命中 | 在 `320×240` 长文态（`Content = 270, Δy = 110`）：<br/>1) 滚到底部（`top_scroll = 110, n_y = 0.0`），点击 `(160, 170)`；<br/>2) 点击顶栏 `Btn_ShortenPartial`（禁用 `Item_2`），在**同一帧**读取 `Content` 高度、`top_scroll`、裁剪像素并点击 `(160, 170)`。 | 1) 滚到底时 `Item_2` 位于 `(30,140,260,60)`，点击 `(160,170)` 命中蓝色 `Item_2`；<br/>2) 禁用 `Item_2` 当帧：`Content` 高缩至 `200`、`Δy = 40`，**同帧 Pass 5 将 `top_scroll` 从 `110` 硬钳制为 `40`（`n_y = 0.000`）**，`Item_1` 当帧贴合视口底边 `(30,140,260,60)`（底部零空白悬空），同帧点击 `(160,170)` 立即命中绿色 `Item_1`。 |
| **F6** | 滚到底后缩至小于视口：同帧钳制 `110 -> 0` 及命中隔离 | 恢复 `320×240` 长文滚到底态（`top_scroll = 110`），点击顶栏 `Btn_ShortenUnder`（切短文 + 禁用 `Item_1, Item_2`），在**同一帧**检查偏移、画面并分别点击 `(160, 120)` 与 `(160, 170)`。 | 当帧 `StoryText` 高 `20`、`Content` 高缩至 `110 <= 160`、`Δy = 0`；**同帧 Pass 5 将 `top_scroll` 从 `110` 归零为 `0`（`n_y = 1.000`）**，`Input_ScrollNormY` 显示 `1.00 (Top Pinned)`；`Item_0` 回归 `(30,90,260,60)`，同帧点击 `(160,120)` 命中红色 `Item_0`，点击下方空白区 `(160,170)` 无按钮命中。 |
| **F7** | `LayoutAxisConflict` 冲突诊断与一键修复 | 选中受父 `Content (Vertical, Control H = true)` 控制的 `StoryText`，为其挂载 `ContentSizeFitter` 并设 `Vertical Fit = PreferredSize`；观察诊断后依次测试 `Btn_FitterSelectParent` 与 `Btn_FitterSetUnconstrained` 及 `Ctrl+Z`。 | 父容器胜出；`StoryText` 展开 `FitterDiagBanner ("LayoutAxisConflict")`，Console 仅记 1 条去重告警；点击 `Select Parent Group` 准确选中 `Content`；切回 `StoryText` 点击 `Set Vertical Unconstrained` 立即消除冲突告警，`Ctrl+Z` 可还原。 |
| **F8** | `LayoutCycleDetected` 拉伸子项环路阻断与双向修复 | 在自适应容器下新建子面板（不挂 `UiLayoutGroup` 控制），将其锚点设为纵向拉伸 `anchor [0,0]..[0,1], size_delta = [80, 30]`；分别检视父容器与该子面板，最后点击 `Btn_FitterFixChildAnchor` 并验证 `Ctrl+Z`。 | 无死循环或帧间闪烁，子项高度退化取 `30 px` 并记 1 条 `LayoutCycleDetected`；父子面板双向显示定位按钮；点击 `Convert Child to Fixed Anchor` 单笔事务将子项纵向锚点转为 `0.5`、环路告警立即消失，`Ctrl+Z` 可回退。 |
| **F9** | `ScreenSpace` 根阻断 vs `WorldSpace` 根自适应 | 1) 在副本中对 `ScreenSpaceOverlay` 根注入启用态 `ContentSizeFitter(PreferredSize, PreferredSize)`；<br/>2) 将该画布切换为 `World Space`（内含 `200×80` 子文本）。 | 1) `Overlay` 下忽略 Fitter 并显示 `UnsupportedCanvasRootFitter` + `Disable Fitter` 按钮；<br/>2) 切为 `World Space` 后告警立即消失，根世界平面尺寸合法按内容自适应。 |
| **F10** | 停用／移除组件、显式 Bake 与 Play / Stop 作者值恢复 | 1) 编辑态在长文下（`Content` 运行时高 `270`）取消勾选 `FitterEnableToggle` → 核对高度 → `Ctrl+Z` → 点 `CompMenu_ContentSizeFitter > Remove Component` → `Ctrl+Z`；<br/>2) 点击 `CompMenu_ContentSizeFitter > Bake Fitted Size to RectTransform & Disable` → 核对 `size_delta.y` 与视觉位置 → `Ctrl+Z`；<br/>3) 进入 Play 执行 `F5/F6` 滚动与缩短后点击 `Stop`。 | 1) 取消勾选 `Enabled` 与 `Remove Component` 均使 `Content` 当帧恢复原作者高度 `300 px`（`Δy = 140`），`Ctrl+Z` 恢复自适应 `270 px`；<br/>2) 执行 `Bake` 后 `size_delta.y` 写为 `270`、`enabled = false` 且画面 0 跳变，单次 `Ctrl+Z` 原子恢复 `size_delta.y = 300` + `enabled = true`；<br/>3) `Stop` 后文本、子项激活态、初始滚动位置 `[0,1]`、作者框与 Undo 栈 100% 还原。 |
| **F11** | `200 px` 极窄栏、保存重开与旧 Canvas 零回归 | 1) 在 `880×640` 窗口将 `Inspector` 拖窄至 `200.0..225.0 px`，检视 `Content` 与含冲突态的 `StoryText` 并滚轮遍历；<br/>2) 保存副本重开并运行 Player 双脚本与既有 `--verify-canvas-editor`。 | 1) `200 px` 下标签置顶、下拉全宽、文案 `::line_<k>` 折行、双修复按钮纵向堆叠，全部满足 `right <= body.right` 且中心可点；<br/>2) 保存重开 `ContentSizeFitter` 与 `.meta` GUID 一致，Editor 与 Player 像素及点击结果一致，旧 Canvas 场景零回归。 |
