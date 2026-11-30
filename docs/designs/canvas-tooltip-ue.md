# Canvas 悬停提示配置（UiTooltipTrigger）与 Game 预览 UE 规范

- **文档路径**：`docs/designs/canvas-tooltip-ue.md`
- **关联任务**：`task_7a74d88e`（前置界面 UE 设计与实现后界面走查基准）
- **上游系统规格**：[canvas-tooltip.md](canvas-tooltip.md)（`task_42ee196e`，提交基线 `4c3b417`）
- **关联界面基线**：[canvas-render-modes-and-input-ue.md](canvas-render-modes-and-input-ue.md) · [canvas-mask-scroll-input-ue.md](canvas-mask-scroll-input-ue.md) · [canvas-image-mask-ue.md](canvas-image-mask-ue.md) · [canvas-group-ue.md](canvas-group-ue.md) · [canvas-safe-area-ue.md](canvas-safe-area-ue.md) · [canvas-drag-drop-ue.md](canvas-drag-drop-ue.md) · [prefab-instance-overrides-ue.md](prefab-instance-overrides-ue.md)
- **源码衔接锚点**：[canvas_menus.rs](../../crates/me-editor/src/canvas_menus.rs) · [inspector_2d.rs](../../crates/me-editor/src/inspector_2d.rs) · [inspector_canvas_controls.rs](../../crates/me-editor/src/inspector_canvas_controls.rs) · [appearance.rs](../../crates/me-editor/src/inspector_canvas_controls/appearance.rs) · [canvas_transaction.rs](../../crates/me-scene/src/canvas_transaction.rs) · [canvas_draw.rs](../../crates/me-ui-bridge/src/canvas_draw.rs) · [check-arch.py](../../scripts/check-arch.py) · [check-frost-asset-meta.py](../../scripts/check-frost-asset-meta.py)
- **写作准则**：ASD-STE100（主动语态、单句单一规则、受控术语唯一、零歧义）

---

## 0. 模块切分、视觉令牌与射线／图层隔离铁律

### 0.1 架构预算与高水位文件零净增门禁

所有新增与修改代码必须通过 `python scripts/check-arch.py` 检查（退出码 `0`，新增软上限告警 `0`）。高水位文件 `controls.rs`、`scene_ops.rs`、`transaction.rs`、`panels.rs`、`state.rs`、`control_actions.rs`、`main.rs`、`controls_ctx.rs` 与 `dock_host.rs` **严禁净增代码行**。编辑器侧按表 0-1 拆分子模块：

| 模块路径 | 行数预算 | 核心职责边界 |
| :--- | :---: | :--- |
| `crates/me-editor/src/inspector_tooltip_ui.rs`（新增） | `<= 280` 行 | 复用 `inspector_canvas_controls::Form` 构建 `Fold_UiTooltipTrigger`、延迟继承／局部覆盖行、`CursorOffset` 与 `TargetEdge` 动态显隐行、可命中性诊断卡、Play 态实时状态／取消遥测卡及 `200 px` 极窄栏折行布局。 |
| `crates/me-editor/src/inspector_tooltip_actions.rs`（新增） | `<= 260` 行 | 处理 `Add2D_TooltipTrigger`、对称补齐 `RectTransform`、字段校验与清洗、组件 `Reset`／`Remove Component`、编辑态瞬态气泡预览开关及单事务 `CanvasComponentEdit::Tooltip` 提交。 |
| `crates/me-editor/src/headless_canvas/tooltip.rs`（新增） | `<= 300` 行 | 承载 `--nographics --verify-canvas-tooltip <out>` 后台验证器，覆盖挂载与撤销、`200 px` 窄栏盒模型、长文案折行、`TT-01..TT-08` 时序／像素对账与 `Play -> Stop` 清理。 |
| `crates/me-editor/src/inspector_canvas_controls/appearance.rs` | `<= 150` 行 | 在既有 `badges(world, e)` 追加 `Tip`／`!Tip` 胶囊徽标，在 `ControlUi` 挂载瞬态预览实体槽（使 `panels.rs` 与 `state.rs` 保持 `0` 净增行）。 |
| `canvas_menus.rs` / `inspector_2d.rs` / `headless_canvas.rs` | 各文件 `<= 575` 行 | 各仅执行 `1` 至 `3` 行薄委托接入。 |

### 0.2 控件与运行态提示气泡视觉令牌

| 视觉元素 | 色彩令牌／精确色值 | 几何与排版规格 |
| :--- | :--- | :--- |
| **Inspector 面板头与图标** | 图标 `ic::MESSAGE_SQUARE`（或 `ic::INFO`），着色 `pk::IC_CANVAS`（`#38BDF8`） | 采用 `component_header_checkable`，左侧勾选框绑定 `enabled`，右侧菜单按钮 `Menu_TooltipTrigger`。 |
| **Hierarchy 行尾徽标** | • 正常启用 `"Tip"`：`[0x162C3BFF, 0x38BDF8FF, 0x7DD3FCFF]`<br/>• 空白文本 `"!Tip"`：琥珀警示 `[0x3B2E1AFF, 0xD29922FF, 0xF2CC60FF]`<br/>• 禁用态 `"Tip"`：暗灰 `[0x23272EFF, 0x4B5263FF, 0x7F8796FF]` | 复用 `appearance::badge`，字号 `10.0 px` `FontKind::Mono`，高 `15.0 px`，圆角 `5.0 px`。 |
| **Game 提示气泡实色底板** | RON `(0.0627451, 0.21960784, 0.28235295, 1.0)` $\to$ `Rgba8UnormSrgb` **`[16, 56, 72]`（`#103848`）** | `corner_radius = 0.0`（直角实心框，零圆角抗锯齿漂移），气泡整体不透明度固定为 **`1.0`**。 |
| **Game 提示气泡外描边** | RON `(0.0, 1.0, 1.0, 1.0)` $\to$ `Rgba8UnormSrgb` **`[0, 255, 255]`（`#00FFFF`）** | `1.0` 逻辑单位实线直角外框；内边距 `TOOLTIP_PADDING = [10.0, 8.0]`（外 `1.0` 描边 + 内 `[9.0, 7.0]` 纯 `#103848` 留白带）。 |
| **Game 提示气泡正文** | RON `(0.96, 0.98, 1.0, 1.0)`（亮冰白） | 字号 `16.0`，行高倍率 `1.25`（单行逻辑高 `20.0`），水平 `TextAlign::Left`，垂直 `TextAlignV::Middle`；最小外框 `48.0 × 32.0`。 |
| **`Scene · 2D` 首选边预览框** | 青色细辅线 `[0.22, 0.74, 0.97, 0.75]`（`#38BDF8BF`） | `1.0 px` 宽，`corner_radius: 0.0`，仅在编辑态开启 `[Preview Bubble]` 时于 `view_id == 0` 标示求解外框。 |
| **Prefab 子字段覆盖条** | 左侧 `2 px` 竖条 `pk::IC_CANVAS`（`#38BDF8`）+ 标签 `pk::HI` | `corner_radius: 0.0`；按 `"ui_tooltip.{enabled, text, delay_ms, anchor_mode, preferred_side, offset, follow_cursor, max_width, show_when_disabled}"` 独立标记。 |

### 0.3 自绘控件、射线穿透与遮挡隔离四条强制铁律

1. **装饰子节点 `"::"` 命中冒泡铁律**：Inspector 内所有复选框、下拉框、按钮内部的文本与图标节点 ID 必须包含 `"::"`（如 `"Chk_TooltipCustomDelay::Label"`），确保点击准确冒泡至父交互控件。
2. **气泡对底层点击 100% 透明穿透铁律**：运行态提示气泡仅在 `append_primitives` 尾段经 `project_popup_quad` 生成绘制图元，**严禁写入 `CanvasFrame.nodes` 或注册 `raycast_target`**。指针移入气泡区域绝不打断原宿主悬停（零进出震荡）；用户在气泡覆盖处按下鼠标左键时，第一下 `Press` 在同帧隐藏气泡的同时**直接穿透气泡命中并触发底层可交互控件**。
3. **上层无触发器拦截层硬阻断铁律**：当上层存在满足 `raycast_target == true && effective_blocks_raycasts == true && !clipped_out` 且同画布激活父链未挂载启用态 `UiTooltipTrigger` 的普通遮挡节点（如模态黑幕 `Modal_Shield`、悬浮窗口底板、展开态 `UiDropdown` 遮罩）时，`resolve_hover_source` 在该顶层节点终止并返回 `None`，**严禁向下穿透触发底层被盖住控件的悬停提示**。
4. **编辑态默认零气泡干扰铁律**：`EditorMode::Edit` 默认不运行毫秒悬停计时器且不向 `FrameTarget` 输出任何提示气泡图元；仅当作者在 Inspector 显式按下瞬态 `[Preview Bubble]` 校对按钮时在当前选中节点上渲染排版预览，切换选中、保存或进入 `Play` 时自动清除。

---

## 1. 检查器挂载入口、组合规则与对称撤销规范

### 1.1 组件挂载入口与前置条件

在 `Component > UI` 与 Inspector 底部 `+ Add Component > UI` 注册挂载入口（`state.is_playing == true` 时统一置灰并提示 `"Read-only while playing"`）：

| 入口路径 | 菜单项文案 | 固定 Action ID | 启用前置条件与挂载契约 |
| :--- | :--- | :--- | :--- |
| `Component > UI > Tooltip Trigger`<br/>`+ Add Component > UI > Tooltip Trigger` | `Tooltip Trigger` | `Add2D_TooltipTrigger` | • 未选中实体或实体已锁定时置灰。<br/>• **根画布拦截**：选中挂载 `UiCanvas` 的根实体（含嵌套子 `UiCanvas` 根）时置灰禁用，显示原因 `"Attach to a child UI element under Canvas"`。<br/>• **防重拦截**：选中实体已挂载 `UiTooltipTrigger` 时置灰并显示 `"Already added"`。<br/>• **多控件自由组合**：允许与 `UiButton`、`UiToggle`、`UiSlider`、`UiDropdown`、`UiInputField`、`UiImage`、`UiText`、`UiDragSource`、`UiDropZone` 在同一子实体上并存。<br/>• **对称补齐 `RectTransform`**：若目标普通实体尚无 `RectTransform`，在同一笔 `TransactionBatch` 内先插入 `CanvasComponentEdit::Rect(Some(RectTransform::default()))` 再插入 `CanvasComponentEdit::Tooltip(Some(UiTooltipTrigger::default()))`。 |

### 1.2 挂载、重置与移除的单步撤销闭环

1. **挂载撤销**：点击 `Add2D_TooltipTrigger` 提交唯一 `1` 条 `TransactionBatch`（标签 `"Add Tooltip Trigger"`），自动展开 `Fold_UiTooltipTrigger` 并将输入焦点定位至提示正文框 `CanvasEdit_TooltipText`。若挂载时自动补建了 `RectTransform`，单次 `Ctrl+Z` 同时撤除 `UiTooltipTrigger` 与自动补挂的 `RectTransform`；若原实体已有 `RectTransform`，单次 `Ctrl+Z` 仅移除 `UiTooltipTrigger` 并保留原 `RectTransform`。
2. **重置与移除**：点击组件头右侧 `[⋮]`（`Menu_TooltipTrigger`）展开两项：
   - **`Reset`（`Reset2D_TooltipTrigger`）**：将组件恢复为 `UiTooltipTrigger::default()`（`enabled = true, text = "", delay_ms = None, CursorOffset, Bottom, [16.0, 20.0], follow_cursor = false, max_width = 320.0, show_when_disabled = true`），提交 `1` 条事务（当前已等于默认值或 Play 态时置灰）。
   - **`Remove Component`（`Remove2D_TooltipTrigger`）**：提交 `1` 条 `CanvasComponentEdit::Tooltip(None)` 事务（标签 `"Remove Tooltip Trigger"`）；单次 `Ctrl+Z` 完整还原移除前的全部字段配置。

---

## 2. Inspector 字段配置、延迟继承／局部覆盖、双模式定位与窄栏规范

### 2.1 `Fold_UiTooltipTrigger` 两种定位模式下的动态布局

`Fold_UiTooltipTrigger` 紧随标准交互控件与拖放控件渲染，根据 `Anchor Mode` 动态切换关联子字段（隐藏字段在内存中无损保留原值，切回对应模式立即恢复）：

```text
【模式 A：Anchor Mode = Cursor Offset（默认，iw >= 260 px）】
▾ [✓] Tooltip Trigger (Fold_UiTooltipTrigger)                               ⋮
  Tooltip Text            ┌───────────────────────────────────────────────┐
  (CanvasEdit_TooltipText)│ Pulse Bolt [Q]                                │
                          │ Deals 120 arcane damage to the nearest foe.   │
                          └───────────────────────────────────────────────┘
  Max Width               [ 320.0                         ] (CanvasEdit_TooltipMaxWidth)
  Custom Delay            [ ]  500 ms (Global Default · 300 ms Warm Grace)
                          (Chk_TooltipCustomDelay / Lbl_TooltipDelayInherited)
  Anchor Mode             [ Cursor Offset               ▾ ] (Pick_TooltipAnchorMode)
  Cursor Offset           [ X  16.0       ] [ Y  20.0     ] (CanvasEdit_TooltipOffsetX/Y)
  Follow Cursor           [ ]                               (Chk_TooltipFollowCursor)
  Show When Disabled      [✓]                               (Chk_TooltipShowDisabled)
  [ 👁 Preview Bubble ]                                      (Btn_TooltipTogglePreview)

【模式 B：Anchor Mode = Target Edge + 开启局部延迟覆盖（iw >= 260 px）】
▾ [✓] Tooltip Trigger (Fold_UiTooltipTrigger)                               ⋮
  Tooltip Text            ┌───────────────────────────────────────────────┐
                          │ Escapes Tight Clip                            │
                          └───────────────────────────────────────────────┘
  Max Width               [ 320.0                         ]
  Custom Delay            [✓]                               (Chk_TooltipCustomDelay)
  Delay (ms)              [ 200                           ] (CanvasEdit_TooltipDelayMs)
  Anchor Mode             [ Target Edge                 ▾ ] (Pick_TooltipAnchorMode)
  Preferred Side          [ Bottom                      ▾ ] (Pick_TooltipPreferredSide)
  Edge Gap                [ 8.0                           ] (CanvasEdit_TooltipEdgeGap)
  Show When Disabled      [✓]                               (Chk_TooltipShowDisabled)
  [ 👁 Preview Bubble ]
```

### 2.2 字段契约、延迟继承／覆盖与双定位语义详表

| 字段组 | 固定控件 ID | 默认值与取值域 | 交互行为、清洗规则与单步撤销契约 |
| :--- | :--- | :--- | :--- |
| **组件启用开关** | `Chk_TooltipEnabled` | `true` | 绑定 `trigger.enabled`。Play 态取消勾选时，若该源正处于 `Pending` 或 `Open`，**当帧立即取消回 `Hidden`**。 |
| **提示正文与长文案折行** | `CanvasEdit_TooltipText`<br/>`CanvasEdit_TooltipMaxWidth` | `text = ""`（`<= 4096 B`）<br/>`max_width = 320.0`（`[64.0, 2048.0]`） | • `Tooltip Text` 为高 `54.0 px` 多行可编辑框（支持 `\n` 显式换行与长句自动折行）；当 `text.trim().is_empty()` 时，下方显示柔和提示 `Lbl_TooltipEmptyHint`：`"Empty text will not open a tooltip bubble"`（Hierarchy 显示琥珀 `!Tip` 徽标）。<br/>• `Max Width` 控制折行前气泡最大外框逻辑宽 $M_w$；输入 `< 64` 或 `> 2048` 的有限数在提交时静默钳制至 `[64.0, 2048.0]`，非数字描红框 `pk::ERR` 拦截。气泡实际文本折行宽恒为 $\text{wrap\_w} = \max(\min(M_w, \text{safe\_w}) - 20.0, 1.0)$。 |
| **延迟继承 vs 局部覆盖** | `Chk_TooltipCustomDelay`<br/>`CanvasEdit_TooltipDelayMs`<br/>`Lbl_TooltipDelayInherited` | `delay_ms = None`（继承全局 `500 ms`） | • **继承态（`Custom Delay` 未勾选，`delay_ms == None`）**：隐藏数值输入框，只读显示 `"500 ms (Global Default · 300 ms Warm Grace)"`；序列化 `.mscene.ron` 时省略 `delay_ms` 字段。<br/>• **局部覆盖态（勾选 `Custom Delay`）**：将 `delay_ms` 置为 `Some(500)` 并展开 `Delay (ms)` 整数输入框，合法域 `0..=60_000`（超上界钳制为 `60000`，负数／小数描红框拦截）。当设为 `Some(0)` 时右侧附注 `"Instant (0 ms)"`，悬停首帧即进入 `Open`。<br/>• **共享热切换规则**：无论 `delay_ms` 取 `None` 或任意 `Some(v)`，从已打开源 `Open(S_1)` 滑入本源或处于 `< 300 ms` `WarmGrace` 宽限窗内进入本源时，一律按 **`0 ms` 即时热切换**打开。 |
| **模式 A：光标偏移定位（`CursorOffset`）** | `Pick_TooltipAnchorMode`<br/>`CanvasEdit_TooltipOffsetX`<br/>`CanvasEdit_TooltipOffsetY`<br/>`Chk_TooltipFollowCursor` | `offset = [16.0, 20.0]`<br/>`follow_cursor = false` | • 隐藏 `Preferred Side`（保留内存值）；展开 `Cursor Offset (X / Y)`（各钳制 `[0.0, 512.0]`）与 `Follow Cursor`。<br/>• 默认首选光标右下方 `(p_x + d_x, p_y - d_y - H_tip)`；贴近右边缘自动左翻至 `p_x - d_x - W_tip`，贴近底边缘自动上翻至 `p_y + min(d_y, 12.0)`，右下死角双轴同时左＋上翻转并硬钳制于 `8.0` 视口安全边距内。<br/>• `Follow Cursor == false` 时在进入 `Open` 当帧锁定光标基准点使长文本静止易读；勾选为 `true` 时在同源内每次外部 `Move` 实时重算跟随位置。 |
| **模式 B：目标边缘定位（`TargetEdge`）** | `Pick_TooltipAnchorMode`<br/>`Pick_TooltipPreferredSide`<br/>`CanvasEdit_TooltipEdgeGap` | `preferred_side = Bottom`<br/>`gap = offset[0]` | • 隐藏 `Follow Cursor` 与 `offset[1]`（内存无损保留原 `follow_cursor` 与 `offset[1]`，切回 `CursorOffset` 即原样恢复）；展开 `Preferred Side`（`Bottom / Top / Right / Left`）与单值 `Edge Gap`（读写 `offset[0]`，钳制 `[0.0, 512.0]`）。<br/>• 气泡沿宿主根平面外包框首选外缘法向留出 `Edge Gap` 并在次轴居中对齐；当首选侧净空不足且对侧净空更大时自动对侧翻转（`Top <-> Bottom`、`Left <-> Right`），次轴越界时硬钳制贴齐 `8.0` 安全边距（如左上角按钮次轴钳至 `x = 8`）。 |
| **禁用控件可读开关** | `Chk_TooltipShowDisabled` | `show_when_disabled = true` | 默认勾选：当宿主按钮 `interactable == false` 或祖先 `CanvasGroup.effective_interactable == false` 时照常响应悬停并以独立 `alpha = 1.0` 弹出清晰气泡（向玩家解释置灰锁死原因）；取消勾选后仅在宿主完全可交互时才触发。 |

### 2.3 上下文可命中性与遮罩诊断卡

`Fold_UiTooltipTrigger` 自动检测宿主子树与祖先链状态，按需展示非阻塞诊断与一键修复：

| 异常／特殊上下文 | 控件 ID 与视觉等级 | 诊断文案与快捷修复 |
| :--- | :--- | :--- |
| **宿主及子树无任何 `raycast_target == true` 图元** | `TooltipNoRaycastWarn`<br/>琥珀告警 `AMBER` | `"⚠ Host subtree has no Raycast Target graphic; pointer hover cannot hit this trigger."`<br/>提供一键修复 **`[Enable Raycast Target]`**（若同实体有 `UiImage`/`UiText`）或 **`[Add Transparent Hit Image]`**（`1` 条事务）。 |
| **受祖先 `CanvasGroup` 阻断射线（`effective_blocks_raycasts == false`）** | `TooltipGroupBlockWarn`<br/>琥珀告警 `AMBER` | `"⚠ Ancestor CanvasGroup disables Blocks Raycasts; hover passes through."`<br/>提供 **`[Select Blocking Group]`** 一键定位祖先实体。 |
| **受祖先 `CanvasGroup` 全透明隐藏（`effective_alpha <= 0.0`）** | `TooltipZeroAlphaHint`<br/>次级提示 `pk::MUTED` | `"ℹ Effective alpha is 0.00; tooltip is suppressed while invisible."` |
| **宿主位于 `RectMask2D` / `ScrollRect` / `UiMask` 子树内** | `TooltipClipEscapeHint`<br/>信息提示 `pk::MUTED` | `"ℹ Hover obeys parent mask aperture; open bubble renders on top and escapes clipping."` |

### 2.4 `200 px` 极窄栏响应式布局与键盘焦点屏蔽

适配 `1600×900`、`1024×720` 与 `880×640`（`200 px` 宽 Inspector）：
1. 当 `Form::narrow()`（`iw < 260.0 px`）为真时：
   - `Max Width`、`Delay (ms)`、`Anchor Mode`、`Preferred Side`、`Edge Gap` 全部自动切换为“上行左标题 + 下行全宽控件”；
   - `Cursor Offset` 在 `iw < 220.0 px` 时拆分为上下两行全宽 `[ X  16.0 ]` 与 `[ Y  20.0 ]`；
   - `Custom Delay` 的继承说明自动折为两行紧凑副标题，修复按钮与 `[Preview Bubble]` 占满单列全宽；
   - 所有可交互控件热区严格满足 `width >= 20.0 px, height >= 20.0 px`，零横向溢出、零交叠。
2. 当焦点位于 `CanvasEdit_TooltipText`、`CanvasEdit_TooltipMaxWidth`、`CanvasEdit_TooltipDelayMs` 或偏移输入框（`FocusedInput::InspectorCanvas`）时，严格屏蔽 `Q / W / E / R / T / F / Delete / Backspace` 触发视口工具切换或实体删除；按 `Esc` 放弃当前未提交草稿还原原值（`0` 事务），提交有效改动生成 `1` 条 `TransactionBatch`。

---

## 3. Game 视口预览、可见状态反馈与多源即时取消规范

### 3.1 编辑态排版校对预览与 Play 态真实交互预览

1. **编辑态瞬态排版校对（`Btn_TooltipTogglePreview`，默认关闭）**：
   - 作者在编辑长文案、`Max Width` 或 `TargetEdge` 方位时，点击 `[👁 Preview Bubble]` 将 `state.canvas_controls.tooltip_preview_entity` 置为 `Some(entity)`（按钮高亮 `pk::PINK`）。
   - 开启期间，`Scene · 2D` 与 `Game` 视口直接调用同一 `TooltipLayout::solve`（`TargetEdge` 按宿主外包框求解，`CursorOffset` 以宿主中心为模拟光标点求解）渲染气泡预览，实时反馈长句折行高度与边缘自动翻转方向。
   - **零污染保证**：该预览开关纯驻留内存（`0` 事务、`scene_dirty` 不变）；切换选中实体、保存场景、关闭面板或点击 `Enter Play` 时立即自动清零为 `None`；无头验证与常规编辑帧默认恒为 `None`。
2. **Play 态真实四态预览与 Inspector 实时遥测卡（`TooltipRuntimeTelemetry`）**：
   - 进入 `Play` 模式后，`Game` 视口运行完整四态毫秒状态机（`Hidden -> Pending -> Open -> WarmGrace`）。
   - 当选中挂载 `UiTooltipTrigger` 的实体且处于 `Play / Pause` 态时，`Fold_UiTooltipTrigger` 底部展开只读遥测卡：
     ```text
     ┌─ Runtime Tooltip Telemetry ─────────────────────────────┐
     │ State        [● Open]  Side: Bottom · Rect (261,222,158,36) │
     │ Timer        500 / 500 ms (Warm Grace: Ready 300 ms)    │
     │ Active Text  "Pulse Bolt [Q]" (Authored)                │
     │ Last Cancel  WheelOrScroll                              │
     └─────────────────────────────────────────────────────────┘
     ```
   - **QuickJS 动态文本覆写回显**：当脚本调用 `ctx.setTooltipText(entity, "...")` 动态覆写提示内容时，`Active Text` 行标记青色标签 `(Script Override)` 并展示实时运行期文本，明确区分于上方保持不变的作者 `Tooltip Text`；点击 `Stop` 后脚本覆写与运行态计时器一并清空，100% 恢复编辑态快照。

### 3.2 八大运行态可见状态与即时取消反馈矩阵

| 交互场景 | Game 视口可见表现与几何行为 | 计时状态与取消反馈 |
| :--- | :--- | :--- |
| **1. 冷启动悬停、提前离开与父子间移动**（`TT-01`） | • 移入按钮等待未满 `delay_ms`（如 `300 ms < 500 ms`）即移出至空白区：**全程 `0` 帧闪现气泡**。<br/>• 在父按钮底板与内部 `raycast_target = true` 的子 `UiText`／图标间移动：视为同一宿主 $S$，刷新待弹光标基准点且**连续累加毫秒数不重置**，满 `500 ms` 准时在最新光标偏移处弹出 `#103848` 实色底＋`#00FFFF` `1 px` 描边气泡。 | `Hidden -> Pending`（提前离开直接回 `Hidden`；同源移动保持 `Pending` 累加 `-> Open`）。 |
| **2. 相邻目标热切换与 `300 ms` 跨缝宽限**（`TT-02`） | • 气泡已显示于 `Skill_Q` 时，直接滑入相邻 `Skill_W`：**`0 ms` 当帧无缝切换**为 `Skill_W` 气泡并更新文本与位置。<br/>• 滑入两按钮间 `8 px` 空白缝：当帧隐藏气泡；若 `< 300 ms`（如 `120 ms`）进入任一触发器，**`0 ms` 当帧立即弹出**；若在空白区停留 `>= 300 ms` 后再进入触发器，恢复完整 `500 ms` 冷等待。 | `Open(S1) -> Open(S2)`（`0 ms`）；或 `Open -> WarmGrace(300 ms) -> Open`（`< 300 ms`） / `-> Hidden`（`>= 300 ms`）。 |
| **3. 长文案折行、视口四边与死角避让**（`TT-03`） | • 短文案自动收缩为紧凑单行框；超 `max_width` 长文案在 `wrap_w` 处自动折为多行。<br/>• 靠近顶／底／左／右边缘与右下死角时，自动对侧翻转（`Top<->Bottom`、`Left<->Right` 或双轴同翻）并硬钳制在距视口安全边界 `>= 8.0` 逻辑单位内，**100% 完整可见零裁切**。 | `Open` 态实时输出最终 `side` 与完整屏幕内整数像素框 `rect`。 |
| **4. 遮罩孔径抑制与气泡跨遮罩顶层逃逸**（`TT-04`） | • 指针位于 `RectMask2D` / `ScrollRect` 裁掉的不可见半边或 `UiMask` 中心透明孔内：**严禁弹出提示**。<br/>• 指针位于可见半边或实心外环内：正常弹出，且气泡在全部 `MaskPop` 之后顶层绘制，**完整跨越窄 `ScrollRect` 裁剪框边界向外延伸显示**，绝不被宿主裁剪框腰斩。 | 裁掉区命中为 `None`（保持 `Hidden`）；可见区正常进入 `Pending -> Open`。 |
| **5. 气泡底层点击透明穿透**（契约 2 + `TT-05`） | 当已打开的气泡覆盖在宿主自身或相邻按钮上方时：移动进气泡覆盖区不闪烁；直接在气泡位置按下左键时，**当帧立即隐藏气泡，且同一 `Press` 直接命中底层按钮进入按下态**（松开即触发点击）。 | `Press` 当帧硬取消回 `Hidden`（清空 `WarmGrace`）并置 `suppressed_by_capture = true`。 |
| **6. 滚轮、列表滚动、拖拽捕获与键盘硬取消**（`TT-05`） | 拨动鼠标滚轮、`ScrollRect` 内容发生滚动位移、按住鼠标按键拖拽（`Button / Slider / ScrollRect / DragSource`）、展开 `UiDropdown` 或按下任意键盘／手柄键：**同一帧气泡立即消失**，原区域当帧恢复干净底层画面，按住拖拽掠过其他按钮期间全程不弹气泡。 | 当帧回冷态 `Hidden`（`warm = 0`）；待按键释放后收到新 `Move` 方可重新冷计时。 |
| **7. 窗口失焦与零尺寸视口挂起取消**（`TT-06`） | 窗口 `Alt+Tab` 失焦（`FocusLost`）或视口最小化／折叠至 `0×0` 挂起：**当帧立即清除气泡与最后指针缓存**；即使后续时间流逝或视口恢复 `1280×720`，在收到新的窗口内 `Move` 前绝不自动复弹。 | 当帧回冷态 `Hidden`（记录 `Last Cancel: FocusLost / ViewportSuspended`）。 |
| **8. 来源失活／销毁清理、禁用可读与模态阻断**（`TT-07`、`TT-08`） | • **来源失活／销毁**：正显示提示的 Buff 图标被脚本停用或 `despawn` 销毁时，**同一帧气泡立即消失**（零帧悬垂残影）。<br/>• **禁用控件可读**：置灰按钮（`interactable = false, alpha = 0.5, show_when_disabled = true`）正常弹出提示，且气泡保持**满不透明 `1.0` 底色 `#103848`** 清晰易读。<br/>• **上层遮挡阻断**：无触发器的上层 `Modal_Shield` 盖住按钮时，全程阻断底层悬停提示。 | 源失效当帧回 `Hidden`；模态遮挡解析为 `None` 全程保持 `Hidden`。 |

---

## 4. 对应 `TT-01`～`TT-08` 的可复现界面走查步骤与验收清单

以下走查步骤直接绑定上游规格 [canvas-tooltip.md](canvas-tooltip.md) §3.1–§3.2 的原创夹具 `assets/canvas-tooltip/Scenes/TooltipLab.mscene.ron`（`1280 × 720`，`ScreenSpaceOverlay`，`ConstantPixelSize = 1.0`，`pixel_perfect = true`，清屏底色 `#181C24` `[24, 28, 36]`，气泡描边 `#00FFFF` `[0, 255, 255]`，气泡底色 `#103848` `[16, 56, 72]`）。

### 4.1 映射配置、窄栏与 `TT-01`～`TT-08` 的九步走查规程

#### 步骤 0 — 检查器挂载、延迟继承／覆盖、长文案折行、`200 px` 窄栏与单步撤销走查
1. **挂载拦截与对称撤销**：打开 `TooltipLab.mscene.ron`（编辑态）。选中根画布，核验 `Component > UI > Tooltip Trigger`（`Add2D_TooltipTrigger`）置灰并提示 `"Attach to a child UI element under Canvas"`。新建空子节点点击 `Add2D_TooltipTrigger`，验证自动补齐 `RectTransform` 并展开 `Fold_UiTooltipTrigger`；按 `Ctrl+Z` 验证一步同时撤除 `UiTooltipTrigger` 与补建的 `RectTransform`；按 `Ctrl+Y` 恢复。
2. **延迟继承、局部覆盖与双定位动态显隐**：
   - 选中 `#10 Skill_Q`：确认 `Custom Delay` 未勾选，只读显示 `"500 ms (Global Default · 300 ms Warm Grace)"`；勾选 `Custom Delay` 后展开 `Delay (ms)` 输入 `200` 提交，再按 `Ctrl+Z` 一步退回 `None` 继承态。
   - 将 `Anchor Mode` 从 `Cursor Offset` 切为 `Target Edge`：确认 `Follow Cursor` 与双轴偏移隐藏，展开 `Preferred Side` 与单值 `Edge Gap`；切回 `Cursor Offset` 确认原 `offset[1] = 20.0` 无损恢复。
3. **长文案折行与 `200 px` 极窄栏**：
   - 点击 `[👁 Preview Bubble]`，输入超长说明文本并将 `Max Width` 从 `320.0` 调为 `160.0`：确认预览气泡按 `wrap_w = 140.0` 自动多行折行增高，不横向越界；取消预览或切换选中实体后预览立即清除且 `scene_dirty` 未被预览开关污染。
   - 将窗口调至 `880×640` 并收窄右侧 Inspector 至 `200 px`：核验全部行自动折为上下双行，可交互控件 `width >= 20 px, height >= 20 px`，零裁切、零交叠；聚焦 `CanvasEdit_TooltipText` 输入 `Q / W / E / R / Delete / Backspace` 时不触发工具切换或删除实体。

#### 步骤 1 — 对应 `TT-01`：冷启动 `500 ms` 延迟、提前离开零闪现与父子同源移动走查
1. 进入 Play（或执行回放）：移至 `#10 Skill_Q` 底板 `(220, 200)` 停留 `300 ms` 后移至空白 `(100, 100)` 再等 `300 ms`：核验全程 `state == Hidden`（`0` 条 `Open` 日志，`(236, 220)` 保持背景 `[24, 28, 36]`）。
2. 再次移入 `(220, 200)` 推进 `250 ms` -> 移至内部开启 `raycast_target` 的子文本 `Label_Q (245, 202)` 推进 `249 ms`（累计 `499 ms`，仍为 `Pending`）-> 再推进 `1 ms`（累计 `500 ms`）：核验当帧输出 `Canvas tooltip: state=Open source="Skill_Q"`，气泡锚定在最新光标右下方 `rect.x = 261, rect.y = 222`，采样描边 `(261, 222) == [0, 255, 255]`、留白带 `(265, 226) == [16, 56, 72]`。

#### 步骤 2 — 对应 `TT-02`：相邻来源 `0 ms` 热切换与 `300 ms` 跨缝宽限窗走查
1. 承接 `Open(Skill_Q)`，直接移至 `#11 Skill_W (310, 200)`：核验 **`0 ms` 当帧**切换输出 `state=Open source="Skill_W"`（`rect.x = 326, rect.y = 220`）。
2. 移入两钮中间 `8 px` 空白缝 `(284, 200)`：当帧输出 `state=Hidden`（进入 `WarmGrace`）；推进 `120 ms`（`< 300 ms`）后移回 `Skill_Q (230, 200)`：核验 **`0 ms` 当帧**立即恢复 `state=Open source="Skill_Q"`。
3. 移至空白 `(100, 100)` 推进满 `300 ms` 使宽限窗过期，再移入 `Skill_W (310, 200)`：核验当帧与第 `499 ms` 均保持 `Hidden`，满第 `500 ms` 方才输出 `state=Open source="Skill_W"`。

#### 步骤 3 — 对应 `TT-03`：视口四边翻转与右下死角双轴避让走查
1. 依次悬停五处边缘／角落即时触发器（`delay = Some(0)`）：
   - `#21 Edge_Top (640, 32)`（首选 `Top`）$\to$ 自动下翻 `side=Bottom`，`rect.y = 60`；
   - `#22 Edge_Bottom (640, 688)`（首选 `Bottom`）$\to$ 自动上翻 `side=Top`，`rect.y + rect.h = 660`；
   - `#23 Edge_Left (50, 360)`（首选 `Left`）$\to$ 自动右翻 `side=Right`，`rect.x = 100`；
   - `#24 Edge_Right (1220, 360)`（首选 `Right`）$\to$ 自动左翻 `side=Left`，`rect.x + rect.w = 1180`；
   - `#25 Corner_BR (1240, 700)`（`CursorOffset (16, 20)`）$\to$ 双轴左＋上同翻，`rect.x + rect.w <= 1272` 且 `rect.y + rect.h <= 712`。
2. 核验全部五处气泡外框严格满足 `x >= 8, y >= 8, x + w <= 1272, y + h <= 712`，首像素 `[0, 255, 255]` 与留白像素 `[16, 56, 72]` 精确匹配（并在 `1024×768` 脚本下复验通过）。

#### 步骤 4 — 对应 `TT-04`：宿主裁剪孔径抑制与气泡跨遮罩顶层逃逸走查
1. 移至 `#33 Item_HalfClipped` 被 `RectMask2D` 裁掉的下半区 `(190, 535)` 等待 `300 ms`：核验保持 `Hidden`。
2. 移至 `#35 MaskedRingSlot` 中心 `hole_mask_64.png` 透明孔 `(424, 504)` 等待 `300 ms`：核验保持 `Hidden`（而外环实心区 `(380, 504)` 满 `200 ms` 正常触发）。
3. 移至 `Item_HalfClipped` 可见上半区 `(190, 505)` 等待 `200 ms`：核验输出 `state=Open source="Item_HalfClipped" side=Bottom`，气泡顶边 `rect.y = 558` 位于 `ScrollRect` 裁剪底界 `y = 520` 下方外部，采样裁剪框外 `(rect.x + 4, 562) == [16, 56, 72]`，证实气泡跨出宿主裁剪框完整绘制。

#### 步骤 5 — 对应 `TT-05`：滚轮滚动、按压捕获硬取消与气泡底层点击穿透走查
1. 承接 `Open(Item_HalfClipped)`，注入 `Wheel(190, 505, 0, -2)`：核验当帧输出 `state=Hidden`，裁剪框外原气泡点 `(rect.x + 4, 562)` 立即恢复背景 `[24, 28, 36]`。
2. 悬停打开 `Skill_Q` 后执行 `Press(230, 200)`（或直接在气泡覆盖在相邻可点击按钮的坐标上按下左键）：核验 `Press` **当帧立即隐藏气泡且底层按钮直接响应按压**；按住左键不放移入 `Skill_W (310, 200)` 等待 `600 ms` 全程保持 `Hidden`（捕获抑制生效）。

#### 步骤 6 — 对应 `TT-06`：窗口失焦 `FocusLost` 与零尺寸视口挂起取消走查
1. 打开 `Skill_Q` 后注入 `FocusLost`，随后不移动鼠标直接推进 `StepMs(600)`：核验 `FocusLost` 当帧输出 `state=Hidden` 且清空指针缓存，`600 ms` 后绝不复弹。
2. 重新移动悬停打开 `Skill_Q` 后注入 `Resize(0, 0) -> Resize(1280, 720)`：核验 `0×0` 当帧取消并清零 `WarmGrace`，恢复 `1280×720` 后在收到新 `Move` 前保持 `Hidden`。

#### 步骤 7 — 对应 `TT-07`：来源运行期失活或销毁当帧清理走查
1. 移至 `#40 Temp_BuffIcon (592, 472)` 推进 `100 ms` 打开气泡（采样留白带 `[16, 56, 72]`）。
2. 下一帧通过 `#41 Btn_KillBuff` 或脚本停用／`despawn` `Temp_BuffIcon` 并同帧抓图：核验**同一帧**输出 `state=Hidden`，原气泡像素立即恢复为背景 `[24, 28, 36]`，零帧滞留、零崩溃。

#### 步骤 8 — 对应 `TT-08`：禁用控件满不透明可读、上层拦截层阻断与保存／`Stop` 恢复走查
1. **禁用控件可读**：移至 `#50 Disabled_LockedBtn (820, 460)`（`interactable = false`，宿主 `CanvasGroup` `alpha = 0.5`，`show_when_disabled = true`）推进 `500 ms`：核验正常弹出提示，且气泡留白带像素精确为**满不透明 `[16, 56, 72]`**（未被宿主 `0.5` 透明度冲淡）；若取消勾选 `Show When Disabled` 则立即隐藏且不再触发。
2. **上层普通拦截层硬阻断**：激活无触发器的上层遮挡板 `#51 Modal_Shield`（覆盖 `Skill_Q`），移至 `(230, 200)` 推进 `600 ms`：核验射线被 `Modal_Shield` 硬拦截，全程保持 `Hidden`。
3. **旧档兼容与 `Stop` 清理**：在气泡处于 `Open` 态且脚本调用过 `ctx.setTooltipText` 时点击 `Stop`，确认气泡与脚本覆写立即清除、作者 `UiTooltipTrigger` 与 `scene_dirty` 完整恢复；对不含 `UiTooltipTrigger` 的历史 `.mscene.ron` 执行往返保存，确认 `0` 字节差异。

### 4.2 标准无窗口复现命令与零残留契约

验证统一在临时随机目录 `$stage` 中执行并在 `finally` 块销毁（**严禁向 `docs/` 写入截图或日志；若需人工抽检抓图，必须先缩放压缩至长边 `<= 1024 px` 且体积 `<= 250 KB`，单轮最多读取 `2` 张**）：

```powershell
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

$stage = Join-Path ([System.IO.Path]::GetTempPath()) ("me-tooltip-ue-" + [guid]::NewGuid().ToString('N').Substring(0, 12))
New-Item -ItemType Directory -Force -Path $stage | Out-Null

try {
    python scripts/check-arch.py
    if ($LASTEXITCODE -ne 0) { throw "check-arch.py failed" }
    npm.cmd run check:asset-meta
    if ($LASTEXITCODE -ne 0) { throw "check:asset-meta failed" }

    cargo test --locked -p me-ui -p me-scene -p me-ui-bridge -p me-script -p me-editor -p me-player -- tooltip
    if ($LASTEXITCODE -ne 0) { throw "tooltip unit tests failed" }

    cargo build --locked --release -p me-editor -p me-player
    if ($LASTEXITCODE -ne 0) { throw "release build failed" }

    # 1) Editor 无窗口全链路验证（挂载撤销、延迟继承/覆盖、双定位切换、200px 窄栏、长文案折行、Play->Stop 与双端对账）
    & .\target\release\me-editor.exe --nographics --verify-canvas-tooltip "$stage\editor"
    if ($LASTEXITCODE -ne 0) { throw "verify-canvas-tooltip failed ($LASTEXITCODE)" }

    # 2) Player 双分辨率（1280x720 与 1024x768）回放验收 TT-01..TT-08
    $proj = "$stage\editor\project"
    $scene = 'assets/canvas-tooltip/Scenes/TooltipLab.mscene.ron'

    & .\target\release\me-player.exe --project $proj --scene $scene --width 1280 --height 720 `
        --canvas-event-script (Join-Path $proj 'assets/canvas-tooltip/Repros/tooltip-flow-720p.ron') `
        --headless-capture "$stage\tooltip-720p.png"
    if ($LASTEXITCODE -ne 0) { throw "me-player 720p tooltip replay failed ($LASTEXITCODE)" }

    & .\target\release\me-player.exe --project $proj --scene $scene --width 1024 --height 768 `
        --canvas-event-script (Join-Path $proj 'assets/canvas-tooltip/Repros/tooltip-flow-768p.ron') `
        --headless-capture "$stage\tooltip-768p.png"
    if ($LASTEXITCODE -ne 0) { throw "me-player 768p tooltip replay failed ($LASTEXITCODE)" }
}
finally {
    if (Test-Path -LiteralPath $stage) {
        Remove-Item -LiteralPath $stage -Recurse -Force -ErrorAction SilentlyContinue
    }
}
```

### 4.3 实现后界面走查逐项验收清单（`CTTU-01`～`CTTU-12`）

| 编号 | 走查维度 | 具体通过判据 |
| :--- | :--- | :--- |
| **`CTTU-01`** | **架构门禁与高水位零净增** | `check-arch.py` 与 `check-frost-asset-meta.py` 退出码均为 `0`；`controls.rs`、`scene_ops.rs`、`transaction.rs`、`panels.rs`、`state.rs` 零净增行，新增模块均 `<= 300` 行。 |
| **`CTTU-02`** | **挂载拦截与对称单步撤销** | `UiCanvas` 根实体禁用 `Add2D_TooltipTrigger`；普通节点自动对称补齐 `RectTransform`，挂载、字段编辑、`Reset`、`Remove Component` 均支持单次 `Ctrl+Z / Ctrl+Y` 精确往返。 |
| **`CTTU-03`** | **延迟继承与局部覆盖** | 未勾选 `Custom Delay` 存 `None`（继承 `500 ms`，RON 省略 `delay_ms`）；勾选后支持 `0..=60_000 ms` 局部覆盖（`0` 首帧即弹），非法输入描红框拦截。 |
| **`CTTU-04`** | **双模式定位动态显隐与保留** | `CursorOffset` 显示 `X/Y` 偏移与 `Follow Cursor`（隐藏 `Preferred Side`）；`TargetEdge` 显示 `Preferred Side` 与单值 `Edge Gap`（隐藏 `Follow Cursor` 与 `Y`），跨模式切换内存原值零丢失。 |
| **`CTTU-05`** | **长文案折行与四边／角落避让** | 长文案按 `wrap_w = max(min(max_width, safe_w) - 20, 1)` 自动折行增高，空文本不弹空框；`TT-03` 四边与右下死角翻转后 `100%` 落于 `8 px` 视口安全边距内（`720p` 与 `768p` 全通过）。 |
| **`CTTU-06`** | **冷启动、同源保计时与热切换** | `TT-01` 未满延迟离开 `0` 闪现，父按钮与子标签间移动不重置已累计毫秒；`TT-02` 相邻源直接滑入或 `< 300 ms` 跨缝重入均 `0 ms` 即时打开，满 `300 ms` 退回冷态。 |
| **`CTTU-07`** | **气泡穿透点击与上层遮挡阻断** | 气泡不入 `CanvasFrame.nodes`，悬停不震荡，点击气泡覆盖处同帧关气泡并直接触发底层按钮；`TT-08` 无触发器上层 `Modal_Shield` 硬阻断底层悬停提示。 |
| **`CTTU-08`** | **遮罩孔径抑制与顶层逃逸** | `TT-04` `RectMask2D` 裁掉区与 `UiMask` 透明孔内 `0` 触发；可见区触发后气泡在全部 `MaskPop` 之后顶层绘制，完整跨出窄 `ScrollRect` 裁剪框。 |
| **`CTTU-09`** | **禁用控件满不透明可读** | `TT-08` `Disabled_LockedBtn`（`interactable=false, alpha=0.5, show_when_disabled=true`）正常弹出，气泡保持独立 `alpha=1.0`（`#103848` / `#00FFFF`）；宿主 `effective_alpha <= 0.0` 全隐时抑制。 |
| **`CTTU-10`** | **多源即时硬取消与销毁清理** | `TT-05..TT-07` 中 `Press`、拖拽捕获、`Wheel`、`ScrollRect` 偏移变化、键盘输入、`FocusLost`、`0×0` 视口挂起及宿主停用／`despawn` 销毁均在**同一帧**清零回 `Hidden`，零残影、零自动复弹。 |
| **`CTTU-11`** | **编辑预览、Play 遥测与 `Stop` 隔离** | 编辑态默认 `0` 气泡图元，`[Preview Bubble]` 不置脏场景且切选／进 Play 自动清除；Play 态显示状态／计时／脚本覆写遥测，`Stop` 清空瞬态提示与脚本覆写并还原编辑快照，旧档 RON 保存 `0` 字节差异。 |
| **`CTTU-12`** | **`200 px` 极窄栏与键盘屏蔽** | `880×640`（`200 px` Inspector）下全部字段折行后可交互热区 `>= 20×20 px`、零裁切零交叠；文本／数值框聚焦期间严格屏蔽 `Q/W/E/R/T/F/Delete`，验证临时目录零残留。 |
