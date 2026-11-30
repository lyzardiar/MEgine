# Canvas 拖放来源与接收区（UiDragSource / UiDropZone）配置与反馈 UE 规范

- **任务编号**：`task_7a068e6e`（前置界面 UE 设计与实现后走查基准）
- **正式系统规格**：[canvas-drag-drop.md](canvas-drag-drop.md)（`task_27267a26`，提交基线 `f8ece58`）
- **关联界面与交互基线**：[canvas-render-modes-and-input.md](canvas-render-modes-and-input.md) · [canvas-mask-scroll-input.md](canvas-mask-scroll-input.md) · [canvas-group.md](canvas-group.md) · [prefab-instance-overrides.md](prefab-instance-overrides.md)
- **源码衔接锚点**：[inspector_canvas_controls.rs](../../crates/me-editor/src/inspector_canvas_controls.rs) · [inspector_standard_controls.rs](../../crates/me-editor/src/inspector_standard_controls.rs) · [canvas_menus.rs](../../crates/me-editor/src/canvas_menus.rs) · [panels.rs](../../crates/me-editor/src/panels.rs) · [check-arch.py](../../scripts/check-arch.py) · [check-frost-asset-meta.py](../../scripts/check-frost-asset-meta.py)

---

## 0. 视觉令牌、架构门禁切分与自绘／会话隔离铁律

### 0.1 模块拆分与高水位文件零净增门禁

鉴于仓库高水位文件 `controls.rs`（`999` 行）、`scene_ops.rs`（`803` 行）、`transaction.rs`（`803` 行）与 `panels.rs`（`623` 行）已超 `600` 行软上限，实现期**严禁向 `controls.rs`、`scene_ops.rs` 与 `transaction.rs` 增加净行数**，编辑器侧拖放面板、动作与无窗口验收按表 0-1 独立拆分：

| 模块路径 | 行数上限 | 核心职责边界 |
| :--- | :---: | :--- |
| `crates/me-editor/src/inspector_drag_drop.rs`（新增） | `<= 340` 行 | 复用 `inspector_canvas_controls::Form` 构建 `Fold_UiDragSource` 与 `Fold_UiDropZone`、频道芯片列表、实体绑定槽、可命中性／冲突诊断卡、Play 态实时会话遥测、Hierarchy 徽标及 `200 px` 窄栏折行。 |
| `crates/me-editor/src/inspector_drag_drop_actions.rs`（新增） | `<= 340` 行 | 处理 `Add2D_DragSource`／`Add2D_DropZone`、快捷样板创建、频道增删去重、`Preview Alpha` 滑条单事务合并、颜色拾取器写回与对称 `AddedDependency::RectTransform` 撤销。 |
| `crates/me-editor/src/headless_canvas/drag_drop.rs`（新增） | `<= 420` 行 | 承载 `--nographics --verify-canvas-drag-drop <out>` 下的组件挂载撤销、`200 px` 窄栏盒模型、`DD-01..DD-07` 双端 `CanvasTrace` 逐行比对与 `Play -> Stop` 半途打断恢复校验。 |

### 0.2 运行态接收反馈、幽灵预览与编辑器徽标色彩令牌

| 视觉元素／反馈状态 | 默认色值／令牌 | 渲染机制与非破坏保证 |
| :--- | :--- | :--- |
| **Hierarchy 控件徽标** | `DRAG`：`#38BDF8`（禁用 `pk::MUTED`）<br/>`DROP`：`#57E389`（禁用 `pk::MUTED`） | 沿用 `panels.rs` 行尾胶囊徽标；同实体双挂（如 `#102 Slot_SelfCombo`）并排展示 `[DRAG] [DROP]`。 |
| **接收区正常态 `normal_color`** | `[1.00, 1.00, 1.00, 1.00]` | 无活动悬停或未处于禁用态时的默认乘算系数。 |
| **接收区准入高亮 `hover_accept_color`** | 薄荷翠绿 `[0.72, 1.00, 0.78, 1.00]` | 仅当唯一胜出顶层接收区满足 `can_accept_static(S, Z) == true` 时对 `Target Graphic` 瞬态乘算（**绝不改写 `World` 内 `UiImage.color` 作者字段**）。 |
| **接收区拒绝警示 `hover_reject_color`** | 珊瑚绯红 `[1.00, 0.68, 0.68, 1.00]` | 当指针悬停于频道失配（如 `DropZone_QuestOnly`）或禁止自投（`Slot_SelfCombo`）的顶层接收区时瞬态乘算警示，同时**接收区四个脚本钩子调用次数恒为 `0`**。 |
| **接收区禁用态 `disabled_color`** | 暗石板灰 `[0.55, 0.55, 0.58, 0.65]` | 当 `!zone.interactable` 或祖先 `CanvasGroup` 令 `I_eff == false` 时常驻瞬态乘算。 |
| **瞬态幽灵预览 `ActiveDragPreview`** | $\alpha_{\text{out}} = \operatorname{clamp}(\alpha_{\text{graphic}} \cdot \alpha_{\text{group}} \cdot \alpha_{\text{preview}}, 0, 1)$（默认 `preview_alpha = 0.75`） | 纯内存驻留于 `me-ui-bridge` 会话并在 `CanvasRoot` 最顶层合成（`raycast_target = false`），**严禁向 `World` 生成临时实体**。 |

### 0.3 自绘 UI 与编辑／运行隔离三条强制铁律

1. **装饰子节点 `"::"` 命中冒泡与细轨道 `corner_radius: 0.0` 铁律**：Inspector 内滑条（`Track / Fill / Handle`）、拾取槽、复选框与频道删除钮内部文本／图标节点必须带 `"::"`；滑条 `4 px` 轨道与填充条显式设置 `corner_radius: 0.0`。
2. **编辑态零误触铁律**：`EditorMode::Edit` 下完全冻结运行时拖放状态机，鼠标在 `Scene · 2D` 左键点击与拖动仅操作 `RectTransform` 选框与锚点手柄，绝不触发 `PendingDrag` 或生成幽灵预览。
3. **瞬态视觉零污染 `World` 铁律**：幽灵预览与接收区状态变色仅存在于渲染提取期覆盖表，按 `Ctrl+S` 保存、抓快照或点击 `Stop` 时绝不向 `.mscene.ron` 写入任何临时节点或篡改 `UiImage.color`。

---

## 1. 组件创建挂载、同实体组合与对称撤销规范

在 `Component > UI`、`+ Add Component > UI` 以及 `GameObject > UI`（含 Hierarchy `+ > UI`）注册以下入口（`Play` 模式下统一置灰提示 `"Read-only while playing"`）：

| 入口路径 | 菜单项文案 | 固定 Action ID | 启用前置条件与单事务 `Undo` 契约 |
| :--- | :--- | :--- | :--- |
| `Component > UI`<br/>`+ Add Component > UI` | `Drag Source` | `Add2D_DragSource` | • 未选中实体置灰；选中 `UiCanvas` 根提示 `"Attach to a child UI element"`；已挂载 `UiDragSource` 置灰 `"Already added"`。<br/>• **对称补齐 `RectTransform`**：若宿主尚无 `RectTransform`，在同一笔 `TransactionBatch` 内自动补齐 `RectTransform` 并登记 `AddedDependency::RectTransform`，单次 `Ctrl+Z` 同时撤除 `UiDragSource` 与自动补挂的 `RectTransform`。 |
| `Component > UI`<br/>`+ Add Component > UI` | `Drop Zone` | `Add2D_DropZone` | • 同上支持对称补齐 `RectTransform`；**允许与 `UiDragSource`、`UiButton`、`ScrollRect` 在同一实体上并存**（如背包格子同时作为拖出源与放入区）。 |
| `GameObject > UI`<br/>`Hierarchy + > UI` | `Draggable Item`<br/>`Drop Zone` | `Menu_CreateUiDragItem`<br/>`Menu_CreateUiDropZone` | 在当前选中 `UiCanvas`（无画布时同事务自动补建默认 `Canvas`）下创建带 `UiImage`（`raycast_target = true`）的标准可拖动物品槽（`80 × 80`）或接收槽（`120 × 120`），记 `1` 条事务。 |

---

## 2. Inspector 字段布局、窄栏适配、撤销与失效恢复规范

### 2.1 `Fold_UiDragSource` 与 `Fold_UiDropZone` 标准布局

两面板紧随 `UI Button` / 标准交互控件渲染，采用 `component_header_checkable`（左侧复选框绑定 `enabled`，右侧 `[⋮]` 菜单 `Menu_DragSource` / `Menu_DropZone` 提供 `Reset` 与 `Remove Component`）：

```text
▾ [✓] Drag Source (Fold_UiDragSource)                                       ⋮
  Interactable            [✓]                               (Chk_DragSourceInteractable)
  Channel                 [ item                          ] (CanvasEdit_DragChannel)
  Payload Tag             [ hp_potion                     ] (CanvasEdit_DragPayloadTag)
  Quantity                [ 3                             ] (CanvasEdit_DragPayloadQty)
  Custom Threshold        [✓]                               (Chk_DragCustomThreshold)
  Threshold (px)          [ 6.0                           ] (CanvasEdit_DragThresholdPx)
  Scroll Conflict         [ Axis Split (Orthogonal)     ▾ ] (Pick_DragScrollPolicy)
  Preview Mode            [ Clone Source Graphic        ▾ ] (Pick_DragPreviewMode)
  Preview Alpha           [━━━━━━━━━━━━━━●━━━━━] [ 0.75 ]   (DragPreviewAlphaSlider)
  Preview Offset          [ X  0.0       ] [ Y  0.0       ] (CanvasEdit_DragOffsetX/Y)
  On Drag Event ()        [ None                        ▾ ] (Pick_DragEventKind)

▾ [✓] Drop Zone (Fold_UiDropZone)                                           ⋮
  Interactable            [✓]                               (Chk_DropZoneInteractable)
  Allow Self Drop         [ ]                               (Chk_DropAllowSelf)
  Accepted Channels       (1 / 32 · Empty accepts all)
                          [ item                        ] [✕] (CanvasEdit_DropChannel_0)
                          [ + Add Channel ]  [ Accept All ]
  Target Graphic          [ Self (UiImage)              ▾ ] [Locate] [✕]
  Normal Color            [ ■ rgba(255, 255, 255, 255)    ] (OpenColor_DropNormal)
  Hover Accept            [ ■ rgba(184, 255, 199, 255)    ] (OpenColor_DropAccept)
  Hover Reject            [ ■ rgba(255, 173, 173, 255)    ] (OpenColor_DropReject)
  Disabled Color          [ ■ rgba(140, 140, 148, 166)    ] (OpenColor_DropDisabled)
  On Drop ()              [ Sync Payload Text           ▾ ] (Pick_DropEventKind)
    Target Text           [ 🎯 Echo_DragStatus (#11)      ] [Locate] [✕]
    Template              [ {tag} x{qty} (#{dropCount})   ]
```

### 2.2 核心字段校验、联动诊断与实体重绑恢复表

| 归属 | 字段／控件组 | 固定控件 ID | 校验清洗、冲突诊断与 `Undo` 恢复规则 |
| :--- | :--- | :--- | :--- |
| `DragSource` | `Channel` / `Payload Tag` / `Quantity` | `CanvasEdit_DragChannel`<br/>`CanvasEdit_DragPayloadTag`<br/>`CanvasEdit_DragPayloadQty` | • `Channel`：提交时 `trim()` 并按 UTF-8 字符边界 `<= 64 B` 截断；置空自动归一为 `"default"` 并显示灰字提示。<br/>• `Payload Tag`：允许空串，`<= 256 B` 安全截断。<br/>• `Quantity`：要求 `u32` 非负整数（输入负数或小数描红框拦截）。 |
| `DragSource` | `Custom Threshold` + `Threshold (px)` | `Chk_DragCustomThreshold`<br/>`CanvasEdit_DragThresholdPx` | 未勾选时存 `None`，只读回显 `"6.0 px (Default window physical px)"`；勾选后开放 `[0.0, 256.0]` 输入（`0.0` 仍保持 `Press -> 首次外部 Move` 两阶段结构）。 |
| `DragSource` | `Scroll Conflict` 诊断 | `Pick_DragScrollPolicy` | 位于启用态祖先 `ScrollRect` 下且选 `AxisSplit` 时：若祖先为单轴滚动（如 `#400 Scroll_Inventory` 仅垂直），显示柔和说明 `"Orthogonal to ScrollRect axis starts drag"`；若祖先同时开启水平与垂直双轴，显示琥珀提示 `"Dual-axis ScrollRect active · AxisSplit falls back to Source Wins"`。同实体若挂载可交互 `UiSlider`，显示琥珀告警 `"Interactable UiSlider preempts Drag Source on press"`。 |
| `DragSource` | `Preview Mode` / `Template` / `Alpha` / `Offset` | `Pick_DragPreviewMode`<br/>`Slot_DragPreviewEntity`<br/>`DragPreviewAlphaSlider` | • `CustomEntity` 槽支持 Hierarchy 拖放：同 `UiCanvas` 含 `UiImage/UiText` 的实体（含预隐藏 `SceneActive(false)` 模板）描绿框绑定；跨画布或无图形实体描红框拒绝（`0` 事务）。若模板被删显示红框 `Missing(#id)`（运行态自动无损回退 `CloneSourceGraphic`），按一次 `Ctrl+Z` 复活模板即自动重连。<br/>• `Preview Alpha` 滑条拖动期 `0` 入栈实时预览，`Esc`／失焦还原，松手合并为 `1` 条事务。 |
| `DropZone` | `Accepted Channels` 列表 | `CanvasEdit_DropChannel_{i}`<br/>`Btn_DropAddChannel`<br/>`Btn_DropRemoveChannel_{i}`<br/>`Btn_DropClearChannels` | • 列表为空时显示翠绿通配提示 `"Wildcard: accepts any channel"`（如 `#201 DropZone_Bag`）。<br/>• 增删或编辑时自动 `trim`、去重、限长 `32` 项；若用户输入全空白项导致非空列表被洗空，自动归一化为 `["default"]` 防越权通配。每次增删改记 `1` 条事务。 |
| `DropZone` | `Target Graphic` 与四态颜色 | `Slot_DropTargetGraphic`<br/>`OpenColor_Drop*` | 未指定时自动作用于同实体 `UiImage`（若无 `UiImage` 提示 `"Add a UI Image or assign Target Graphic to show hover tints"`）；颜色拾取器拖动实时预览，确认合并为 `1` 条事务。 |
| 共用可命中诊断 | 缺失射线图元／`CanvasGroup` 阻断 | `DragDropRaycastWarn` | 当宿主子树无 `raycast_target == true` 可命中图元时，顶部弹出琥珀诊断卡并提供一键修复钮 **`[Enable Raycast Target]`** 或 **`[Add UI Image]`**（`1` 条事务）；受祖先 `CanvasGroup` 锁死 `blocks_raycasts == false` 或 `interactable == false` 时显示继承链路并提供 `[Select CanvasGroup]`。 |
| Play 遥测 | `Runtime Session Telemetry` | `DragSourceTelemetry`<br/>`DropZoneTelemetry` | Play / Pause 期间只读展示实时会话态（`Idle / PendingDrag / ActiveDrag / SuppressedUntilRelease`）、累计计数 `(Beg, Drg, End, Cnl)` / `(Ent, Ovr, Ext, Drp)`、`drop_count` 与最近一次 `outcome / cancelReason`。 |

### 2.3 `200 px` 极窄栏响应式与键盘焦点隔离

适配 `1600 × 900`、`1024 × 720` 与 `880 × 640`（`200 px` 宽 Inspector）：
- 当 `width < 260.0 px`（`Form::narrow() == true`）时：所有标签＋下拉框／输入框／实体槽自动切换为“上行标题 + 下行全宽控件”（实体路径中间省略保留末尾名与 `#id`，`[Locate]` 与 `[✕]` 保持 `20 × 22 px`）；`Preview Alpha` 折为“标题＋右数值框 / 全宽滑条”双行；`Preview Offset` 在 `< 220 px` 下拆为 `X`、`Y` 上下两行；修复动作钮自动切换为单列全宽按钮，全部可交互控件满足 `width >= 20 px, height >= 20 px`、零横向裁切、零重叠。
- 任意文本／数值框聚焦（`FocusedInput::InspectorCanvas`）期间，严格屏蔽 `Q / W / E / R / T / F / Delete / Backspace` 触发视口工具切换或实体删除；按 `Enter` 提交单条事务，按 `Esc` 还原原值。

---

## 3. 运行态八大场景可见反馈规范

| 交互场景 | 来源控件与幽灵预览表现 | 接收区与周边控件表现 | 终态结算与回调守恒 |
| :--- | :--- | :--- | :--- |
| **1. 阈值前轻点释放**<br/>（`d < threshold_px`，如 `DD-01` 移动 `4px < 6px`） | 按下时同实体 `UiButton` 显示 `pressed_color`；**不生成幽灵预览**；阈值内松开正常触发按钮点击反馈。 | 所有接收区保持 `normal_color`。 | 源 `(0,0,0,0)`、接收区 `(0,0,0,0)`，按钮点击计数 `+1`。 |
| **2. 越过阈值与 `ScrollRect` 竞争**<br/>（`DD-01` `>= 6px` / `DD-05` `AxisSplit`） | • **源胜出**（`SourceWins` 或垂直列表内横／斜拖 `\|dx\| >= \|dy\|`）：立即剥离按钮按压色恢复 `normal_color`，滚动条锁定不动，按 `grab_offset` 零跳变浮现半透幽灵。<br/>• **列表胜出**（垂直列表内竖拖 `\|dy\| > \|dx\|`）：不生成幽灵，列表平滑跟随滚动。 | 源胜出后进入实时接收区求交；列表胜出时松手 `0` 点击、`0` 拖放。 | 发出 `Cancel(DragCapture)` 或 `Cancel(ScrollCapture)`，互斥唯一归属。 |
| **3. 幽灵跨 `RectMask2D` 裁剪逃逸**<br/>（`DD-05` 从背包滚动框拖至外部装备栏） | 幽灵预览在 `CanvasRoot` 顶层渲染，移出 `Scroll_Inventory` 裁剪视口（甚至滚轮将原格子滚出视口隐藏）时，**幽灵依然 100% 完整可见零裁切**，且不遮挡鼠标射线。 | 外部接收区 `DropZone_Equip` 正常命中并变为薄荷绿 `hover_accept_color`。 | 滚轮期间保持 `ActiveDrag` 不断连，松手正常 `Committed`。 |
| **4. 重叠兄弟、父子嵌套与模态遮挡**<br/>（`DD-01` 重叠区 / `DD-02` 嵌套与 `Modal_Blocker`） | 幽灵持续跟手移动。 | • **兄弟重叠**：滑入 `(600, 280)` 时底层 `Bag` 恢复原色，**仅后绘制顶层 `Equip` 变绿**。<br/>• **父子嵌套**：经 `Nested_Badge` 点亮父 `Outer`；滑入子 `Inner` 时父 `Outer` 立即熄灭，**仅 `Inner` 唯一亮起并独占结算**（即使 `Inner` 拒绝也绝不冒泡点亮 `Outer`）。<br/>• **`Modal_Blocker` 遮挡**：顶层无接收区面板硬阻断射线，底层接收区全部熄灭。 | 跨匹配区严格按 `Old.Exit -> New.Enter -> New.Over` 触发；模态阻断松手结算 `RejectedNoTarget`。 |
| **5. 异频道与禁止自投拒绝**<br/>（`DD-02` `"item"` 入 `QuestOnly` / `Slot_SelfCombo` 自拖） | 幽灵保持跟手；松手瞬间幽灵立即消失（若配 `SetCanvasGroupAlpha` 自动恢复 `idle_alpha`）。 | 悬停期间接收区实时呈现珊瑚绯红 **`hover_reject_color`** 明确提示拒绝；松手即刻恢复 `normal_color`。 | 接收区四钩子恒为 **`(0,0,0,0)`**；源 `onEndDrag` 精确返回 `RejectedChannelMismatch` 或 `RejectedSelfDrop`。 |
| **6. 禁用态与在途失活穿透**<br/>（`DD-04` `Key(D)` 失活顶层 `Equip`） | 若源在途被禁用（`Key(I)`）或销毁（`Key(W)`），当帧立即销毁幽灵。 | `!interactable` 接收区常驻暗灰 `disabled_color`；当悬停中的顶层 `Equip` 在途失活时，**同一帧自动熄灭 `Equip` 并穿透点亮正下方的 `Bag`（变绿）**！ | `Equip.Exit(1) -> Bag.Enter(1) -> Bag.Over(1)` 无缝交接，守恒 B 恒成立。 |
| **7. 空白／窗口越界释放**<br/>（`DD-03` 拖出 `(-40, 240)` 与 `(1320, 760)`） | 移出窗口边界期间保持会话捕获不丢失；在窗外或空白处松手立即销毁幽灵。 | 移出原接收区边界当帧恢复 `normal_color`。 | 结算 `RejectedNoTarget`；返回窗内下次短按立即正常响应点击，零锁死。 |
| **8. `Esc` / 右键 / 失焦取消与 `Stop`**<br/>（`DD-04` 抑制态 / `DD-07` 半途 `Stop`） | 按 `Esc`、按右键或窗口失焦 `FocusLost` 当帧立即销毁幽灵；在物理左键松开前进入 `SuppressedUntilRelease` 静默吞没移动与松键。点击 Editor `Stop` 静默清空一切瞬态并还原初始场景。 | 悬停接收区当帧触发 `onDropExit` 并恢复 `normal_color`。 | 取消态满足 `Beg(1) == Cnl(1)` 且吞没残余松键 `0` 误点击；`Stop` 态不补发写世界回调，`scene_dirty` 100% 还原。 |

---

## 4. 映射 `DD-01 ~ DD-08` 的可复现走查步骤与 `CDDU-01 ~ CDDU-12` 清单

### 4.1 夹具操作与 `DD-01 ~ DD-08` 断言逐项映射表

走查直接基于原创双分辨率整数对齐夹具 `assets/canvas-drag-drop/scenes/Main.mscene.ron`（`1280×720` 与 `960×540` `×0.75` 无舍入对齐，顶部 `#11 Echo_DragStatus` 实时回显状态）：

| 走查步骤与对应夹具 | 具体界面／视口操作 | 可见反馈与 `DD-01 ~ DD-08` 定量断言 |
| :--- | :--- | :--- |
| **Step 1 · 挂载、窄栏与对称撤销**<br/>（编辑器前置走查 + `DD-06`） | 在空实体挂载 `Add2D_DragSource` 与 `Add2D_DropZone` $\to$ 编辑频道与颜色 $\to$ `Ctrl+Z` $\to$ 收窄 Inspector 至 `200 px`（`880×640`）；连续两次保存 `.mscene.ron`。 | • 自动补齐 `RectTransform` 并随单次 `Ctrl+Z` 对称移除；Hierarchy 准确显示 `[DRAG]`、`[DROP]`；`200 px` 窄栏全部控件折行零裁切；<br/>• **`DD-06`**：二次保存 RON `SHA-256` 一致，半途抓档实体数恒为 `16`（幽灵零入档），旧场景零回归。 |
| **Step 2 · 阈值前保点击与兄弟重叠投递**<br/>（映射 **`DD-01`**） | 进入 `Play`：① 在 `#101 Source_Potion (200,240)` 按下微移 `4px` 至 `(204,240)` 松开；② 再次按下拖过 `6px` 经 `DropZone_Bag (520,280)` 滑入重叠区 `(600,280)` 松开。 | • ① 按钮正常触发点击（`click=1, begin=0`），无幽灵；<br/>• ② 越阈值剥离按压色并生成 `0.75` 半透幽灵，`Bag` 先变绿，入 `(600,280)` 后 `Bag` 熄灭、顶层 `Equip` 变绿，松手幽灵消失且 `Echo_DragStatus` 回显 `Committed("DropZone_Equip")`（`Bag: 1,1,1,0`；`Equip: 1,2,0,1`）。 |
| **Step 3 · 异频道、父子嵌套、自投与模态阻断**<br/>（映射 **`DD-02`**） | ① 拖 `Source_Potion` 悬停释放于 `#203 DropZone_QuestOnly (860,260)`；② 经 `#205 Nested_Badge` 滑入 `#206 DropZone_NestedInner` 释放；③ 拖动 `#102 Slot_SelfCombo` 自释放；④ 按 `B` 键开 `#301 Modal_Blocker` 后拖入 `(600->680, 280)` 释放。 | • ① `QuestOnly` 呈珊瑚红 `hover_reject_color`，四钩子全 `0`，终态 `RejectedChannelMismatch`；<br/>• ② 经徽章点亮 `Outer`，入 `Inner` 后 `Outer` 熄灭、`Inner` 独占 `Committed`（`Outer.drop == 0`）；<br/>• ③ `SelfCombo` 呈绯红拒绝，终态 `RejectedSelfDrop`；<br/>• ④ `Modal_Blocker` 硬阻断使底层接收区全灭，终态 `RejectedNoTarget`。 |
| **Step 4 · 空白、窗口负坐标／超右下越界释放**<br/>（映射 **`DD-03`**） | ① 拖至空白 `(420,240)` 释放；② 拖入 `Bag` 后移出左负界 `(-40,240)` 再移至超右下 `(1320,760)` 释放；③ 回点 `Source_Potion`。 | • 越界移出时 `Bag` 即刻熄灭但拖放会话不断；界外松手销毁幽灵报 `RejectedNoTarget`；<br/>• 紧接回点首次轻按立即触发 `CanvasClick`（零残留抑制锁存）。 |
| **Step 5 · 在途失活穿透、源禁用／销毁与抑制态**<br/>（映射 **`DD-04`**） | ① 悬停重叠区 `(600,280)` 时按 `D` 键失活 `Equip`；② 按 `I` 键禁用 `Source_Potion` 后继续移动松开；③ 拖 `#103 Source_TempScroll` 入 `Bag` 按 `W` 键销毁源实体后移动松开。 | • ① 按 `D` 同帧 `Equip` 消失穿透点亮下方 `Bag`（`Equip.Exit -> Bag.Enter -> Bag.Over`）；<br/>• ② 按 `I` 当帧幽灵消失、`Bag` 熄灭并进入 `SuppressedUntilRelease`，残余松键 `0` 点击；<br/>• ③ 按 `W` 触发 `Bag.Exit` 与 `DragAbort(<despawned>)`，零崩溃且吞没残余松键。 |
| **Step 6 · `ScrollRect` 正交分流与跨遮罩逃逸**<br/>（映射 **`DD-05`**） | 在 `#400 Scroll_Inventory` 内对 `#403 Slot_ScrollSword (240,460)`：① 竖拖 `(240,480)` 释放；② 横拖 `(260,460)` 越出 `RectMask2D` 经 `(400,460)` 投入 `Equip (680,280)`。 | • ① 竖拖由 `ScrollRect` 接管滚动 `20 px`（无幽灵、`0` 点击、`0` 起拖）；<br/>• ② 横拖锁定滚动条（`n_y = 0.50`），在裁剪框外 `(400,460)` 幽灵完整可见（非黑），投入 `Equip` 达成 `Committed`。 |
| **Step 7 · 半途按住点击 `Stop` 还原与双分辨率对账**<br/>（映射 **`DD-07` & `DD-08`**） | `Play` 投递改值后再次按住源拖至半途不松手，直接点顶栏 **`Stop`** $\to$ 测试编辑态 `Undo/Redo` $\to$ 二次 `Play` 首点；比对 `720p` 与 `540p` 双端 `CanvasTrace`。 | • **`DD-07`**：`Stop` 瞬间静默清除幽灵与按键锁，100% 恢复初始属性与 `scene_dirty == false`，二次 `Play` 首点立即触发 `click = 1`；<br/>• **`DD-08`**：`dd01..dd05` 在 `1280×720`、`960×540`、Editor 与 `me-player` 间的离散 `CanvasTrace` 逐行 100% 全等。 |

### 4.2 标准无窗口复现命令与临时产物零残留契约

所有验证日志与离屏抓图统一写入系统临时目录或 `tmp/docs-artifacts/testing-batches/canvas-drag-drop/` 沙盒并在 `finally` 中强制清理（**严禁向 `docs/` 写入任何截图、JSON 或日志；人工读图前须降采样至长边 `<= 1024 px` 且 `<= 250 KB`，单轮最多 2 张**）：

```powershell
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

$base = Join-Path $PWD 'tmp/docs-artifacts/testing-batches/canvas-drag-drop'
$stage = Join-Path $base ("run-" + [guid]::NewGuid().ToString('N').Substring(0, 12))
New-Item -ItemType Directory -Force -Path "$stage/editor", "$stage/player" | Out-Null

try {
    python scripts/check-arch.py
    if ($LASTEXITCODE -ne 0) { throw "check-arch.py failed" }
    npm.cmd run check:asset-meta
    if ($LASTEXITCODE -ne 0) { throw "check:asset-meta failed" }

    cargo test --locked -p me-ui -p me-scene -p me-ui-bridge -p me-script -p me-editor -- drag_drop
    if ($LASTEXITCODE -ne 0) { throw "drag_drop unit tests failed" }

    cargo build --locked --release -p me-editor -p me-player
    if ($LASTEXITCODE -ne 0) { throw "release build failed" }

    # 1) 执行 Editor 无窗口全量走查（覆盖 CDDU-01..CDDU-12，含 DD-01..DD-07 与 200px 窄栏几何断言）
    & .\target\release\me-editor.exe --nographics --verify-canvas-drag-drop "$stage/editor" `
        2>&1 | Tee-Object -FilePath "$base/latest-editor-verify.log"
    if ($LASTEXITCODE -ne 0) { throw "verify-canvas-drag-drop failed ($LASTEXITCODE)" }

    # 2) 执行 me-player 720p / 540p 双分辨率回放并与 Editor CanvasTrace 逐行全等对账（DD-08）
    $pat = '^Canvas (focus|click|cancel|drag-begin|drop-enter|drop-exit|drop|drag-end|drag-cancel|drag-abort|drag-step|drag-source|drop-zone|text):'
    foreach ($c in @('dd01', 'dd02', 'dd03', 'dd04', 'dd05')) {
        & .\target\release\me-player.exe --project . --scene assets/canvas-drag-drop/scenes/Main.mscene.ron `
            --width 1280 --height 720 --canvas-event-script "assets/canvas-drag-drop/repros/$c-720p.ron" `
            --headless-capture "$stage/player/$c-720p.png" | Set-Content "$stage/player/$c-720p.log"
        & .\target\release\me-player.exe --project . --scene assets/canvas-drag-drop/scenes/Main.mscene.ron `
            --width 960 --height 540 --canvas-event-script "assets/canvas-drag-drop/repros/$c-540p.ron" `
            --headless-capture "$stage/player/$c-540p.png" | Set-Content "$stage/player/$c-540p.log"

        $p720 = Select-String -Path "$stage/player/$c-720p.log" -Pattern $pat | ForEach-Object { $_.Line }
        $p540 = Select-String -Path "$stage/player/$c-540p.log" -Pattern $pat | ForEach-Object { $_.Line }
        $e720 = Select-String -Path "$stage/editor/$c-720p.log" -Pattern $pat | ForEach-Object { $_.Line }
        if (Compare-Object $p720 $p540) { throw "720p vs 540p trace mismatch on $c" }
        if (Compare-Object $e720 $p720) { throw "Editor vs Player trace mismatch on $c" }
    }
}
finally {
    if (Test-Path -LiteralPath $stage) {
        Remove-Item -LiteralPath $stage -Recurse -Force -ErrorAction SilentlyContinue
    }
}
```

- **离屏与独立桌面会话边界（`DESK-*`）**：`--nographics` 与 `--canvas-event-script` 完整覆盖组件配置、对称撤销、`200 px` 窄栏几何及 `DD-01..DD-08` 全部竞争／逃逸／重叠／取消／失焦事件与像素断言；真实 OS 级 `Alt+Tab` 跨进程窗口失焦体感与高刷鼠标连续拖拽幽灵跟手顺滑度归入 `docs/testing-batches.md` 独立非前台 Windows 桌面会话合并补验。

### 4.3 实现后界面走查逐项验收清单（`CDDU-01 ~ CDDU-12`）

| 编号 | 走查维度 | 具体通过判据 |
| :--- | :--- | :--- |
| **`CDDU-01`** | **架构门禁与瞬态零污染** | `check-arch.py` 与 `check-frost-asset-meta.py` 退出码均为 `0`（`controls.rs`、`scene_ops.rs`、`transaction.rs` 零净增行）；幽灵预览不向 `World` 产临时实体，接收区状态色不改写作者 `UiImage.color`。 |
| **`CDDU-02`** | **组件挂载、双挂并存与对称 `Undo`** | `Add2D_DragSource` 与 `Add2D_DropZone` 支持同实体并存、Hierarchy 显示 `[DRAG]`／`[DROP]` 徽标；自动补齐 `RectTransform` 时单次 `Ctrl+Z` 对称移除两组件。 |
| **`CDDU-03`** | **频道清洗、实体槽重绑与可命中诊断** | `Channel` 空串归一 `"default"`，`Accepted Channels` 空表通配、全空白防越权归一 `["default"]`；被删引用实体保留 `Missing(#id)` 支持 `Ctrl+Z` 重连；无射线图元时提供一键启用／补挂修复钮。 |
| **`CDDU-04`** | **阈值前保点击与升级剥离（`DD-01`）** | `< threshold_px` 微移释放 `0` 拖放回调并正常触发 `UiButton` 点击；`>= threshold_px` 升级立即剥离按钮按压态，拖回原钮释放 `0` 误点击。 |
| **`CDDU-05`** | **`ScrollRect` `SourceWins` 与 `AxisSplit`（`DD-05`）** | `AxisSplit` 在单轴 `ScrollRect` 下精准按正交主轴分流（竖拖滚列表、横拖锁列表起拖），双轴全开安全回退 `SourceWins`；`ActiveDrag` 期间滚轮驱动下层滚动并重算悬停不断连。 |
| **`CDDU-06`** | **幽灵预览跨裁剪框逃逸（`DD-05`）** | `CloneSourceGraphic` 按 `grab_offset` 零初跳跟手，在 `CanvasRoot` 顶层渲染，移出祖先 `RectMask2D`／`clip_children` 视口或源槽位滚出视口时全程完整可见。 |
| **`CDDU-07`** | **重叠兄弟、父子嵌套与模态阻断（`DD-01/02`）** | 兄弟重叠后绘制顶层唯一变绿；父子嵌套内层唯一胜出不冒泡回退；顶层无接收区 `Modal_Blocker` 硬阻断底层接收区。 |
| **`CDDU-08`** | **异频道／自投拒绝色与钩子守恒（`DD-02`）** | 异频道与禁自投目标呈现绯红 `hover_reject_color`，且接收区四钩子调用严格为 `(0,0,0,0)`；匹配区严格满足 `Ent == Drp + Ext`。 |
| **`CDDU-09`** | **禁用、在途失活穿透与源销毁安全（`DD-04`）** | `!interactable` 显示 `disabled_color`；顶层接收区在途失活同帧穿透点亮下层接收区；源在途禁用或 `despawn` 立即销幽灵、触发 `onDropExit` 并吞没残余松键零崩溃。 |
| **`CDDU-10`** | **越界释放、`Esc`／右键／失焦取消（`DD-03/04`）** | 负坐标与超右下边界释放结算 `RejectedNoTarget` 且后续首点零卡死；`Esc`、右键与 `FocusLost` 触发取消并进入 `SuppressedUntilRelease` 防误触。 |
| **`CDDU-11`** | **`Play -> Stop` 半途打断还原与归档兼容（`DD-06/07`）** | 半途按住左键点 `Stop` 静默清空幽灵与锁存、不补发写世界回调，`scene_dirty` 与属性值 100% 恢复；新旧 `.mscene.ron / .bin` 无损兼容。 |
| **`CDDU-12`** | **`200 px` 极窄栏几何与双分辨率全等（`DD-08`）** | `880×640`（`200 px` Inspector）下全部控件折行、`width >= 20 px`、零裁切、输入框聚焦屏蔽 `Q/W/E/R/T/F/Delete`；`720p`、`540p`、Editor 与 `me-player` 的 `CanvasTrace` 逐行全等。 |
