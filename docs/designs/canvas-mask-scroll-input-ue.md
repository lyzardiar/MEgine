# Canvas 遮罩、滚动与文本输入界面 UE 设计规格

- **关联任务**：`task_07023a89`（前置界面 UE 设计）
- **上游技术规格**：[canvas-mask-scroll-input.md](file:///G:/work/github/MEgine/docs/designs/canvas-mask-scroll-input.md)（`task_87ebb39f`，Phase 2B）
- **同系 UE 基线**：[canvas-2d-editor-ue.md](file:///G:/work/github/MEgine/docs/designs/canvas-2d-editor-ue.md)、[canvas-render-modes-and-input-ue.md](file:///G:/work/github/MEgine/docs/designs/canvas-render-modes-and-input-ue.md)
- **本地视觉原型（仅存于本地 `tmp/docs-artifacts/`，不纳入 Git）**：
  - `tmp/docs-artifacts/canvas-mask-scroll-input-ue/01-mask-scroll-input-inspector.svg`（创建菜单、Hierarchy 徽章、三组件 Inspector 与失效引用恢复卡）
  - `tmp/docs-artifacts/canvas-mask-scroll-input-ue/02-scene-clip-and-scroll-disambiguation.svg`（Scene 2D 裁剪／溢出 Gizmo、嵌套滚动轴向分流与 `6 px` 拖拽消歧状态机）
  - `tmp/docs-artifacts/canvas-mask-scroll-input-ue/03-input-ime-dpi-and-narrow.svg`（`UiInputField` 七态视觉、CJK IME 合成截断、两段式 `Esc`、高分屏光标定位与 `200 px` 窄栏布局）

---

## 1. 设计目标、模块边界与创建入口规范

### 1.1 核心 UE 目标

在既有 Canvas 2D 编辑工作流之上，补齐 **`RectMask2D`（层级矩形裁剪）**、**`ScrollRect`（视口滚动与嵌套拖拽消歧）** 与 **`UiInputField`（可聚焦文本编辑与 CJK 输入法合成）** 的完整编辑器创建体验、组件属性检视、异常拓扑自愈、Scene 2D 裁剪／溢出可视化以及 Game View 桌面级交互反馈，使主程序可直接按固定 Widget ID、状态机转移表与验收脚本落地实现。

### 1.2 600 行架构门禁拆分方案 (`scripts/check-arch.py`)

当前工作区中 [inspector_2d.rs](file:///G:/work/github/MEgine/crates/me-editor/src/inspector_2d.rs)、[inspector_2d_actions.rs](file:///G:/work/github/MEgine/crates/me-editor/src/inspector_2d_actions.rs) 与 [rect_tool.rs](file:///G:/work/github/MEgine/crates/me-editor/src/rect_tool.rs) 行数已接近单文件 `600` 行上限，[main.rs](file:///G:/work/github/MEgine/crates/me-editor/src/main.rs) 严禁继续堆叠业务逻辑。新增界面与交互代码必须按以下独立模块落盘：

| 模块路径 | 行数上限 | 职责边界 |
| --- | --- | --- |
| `crates/me-editor/src/inspector_canvas_controls.rs` | `<= 380` 行 | 构建 `Fold_RectMask2D`、`Fold_ScrollRect`、`Fold_UiInputField` 三个 Inspector 折叠面板、拓扑异常横幅、快捷修复按钮及 `iw < 260 px` 窄栏堆叠布局 |
| `crates/me-editor/src/inspector_canvas_control_actions.rs` | `<= 380` 行 | 处理字段数值解析、Undo/Redo 命令封装、`CanvasEntityBinding` 拾取列表与拖拽校验、一键创建／重挂／清理恢复动作 |
| `crates/me-editor/src/canvas_clip_gizmos.rs` | `<= 220` 行 | 绘制 Scene 2D 中 `RectMask2D` 内缩／外扩裁剪虚线框、`Alt` 拖拽四边内边距手柄、`ScrollRect` `Viewport` 与 `Content` 溢出轮廓及顶栏预览开关 |
| `crates/me-editor/src/headless_canvas_controls.rs` | `<= 420` 行 | 承载 `--nographics --verify-canvas-controls <dir>` 及多尺寸编辑器 UI 走查截图流水线 |
| `crates/me-editor/src/game_input.rs` | `<= 320` 行 | 扩充 Game View 滚轮转换、Editor ↔ Game 焦点交接、`Window::set_ime_allowed` 与 `Window::set_ime_cursor_area` 高分屏／黑边坐标换算；`main.rs` 仅做事件转发 |

### 1.3 编辑器与运行时自绘 UI 两项强制防坑铁律

1. **装饰子节点 `"::"` 命中冒泡规则**：所有自定义按钮、胶囊开关、枚举步进器、实体引用槽与恢复卡片内部的文字或图标子节点，命名必须包含 `"::"`（例如 `Btn_ScrollCreateContent::Label`、`Slot_ScrollContent::PathText`），确保 `me_ui` 指针点击穿过子标签自动冒泡至父级可点击控件。
2. **细线、光标与小手柄 `corner_radius: 0.0` 防丢弃规则**：`me_ui::UiStyle::default().corner_radius` 默认值为 `6.0`。任何宽度或高度 `<= 4.0 px` 的视觉节点——包括 **`UiInputField` 的 `2 px` 文本光标竖线（Caret）**、**`1 px ~ 1.5 px` IME `preedit` 实线下划线**、**Scene 2D `RectMask2D` 裁剪框边线**、**`ScrollRect` 溢出参考线**以及 **`6 px × 6 px` 内边距拖拽小手柄**——只要通过 `UiTree` 节点生成，**必须显式指定 `corner_radius: 0.0`**（或直接走 `OrderedQuad::solid` 绘制），严禁沿用默认圆角导致 `SDF_UI_WGSL` 计算 `d > 0.75` 将片元全部丢弃。

### 1.4 四处创建入口与默认模板层级

在 [canvas_menus.rs](file:///G:/work/github/MEgine/crates/me-editor/src/canvas_menus.rs) 的四个统一入口（顶部菜单 `GameObject > UI`、Hierarchy 顶栏 `+ > UI`、Hierarchy 空白／节点右键菜单 `UI > ...`、Inspector 底部 `Add Component > UI`）同步扩展以下菜单项：

| 入口分组 | 新增菜单项 | 固定控件 Action ID | 默认生成结构与单步 Undo 行为 |
| --- | --- | --- | --- |
| 创建复合控件（3 处 `UI` 创建菜单） | `UI > Scroll View` | `Menu_CreateUiScrollView` | 若选中节点不在任何 `UiCanvas` 子树下，先自动创建或复用默认 `Canvas (ScreenSpaceOverlay)` + `EventSystem`，再生成三层子树并合为 **1 条复合 Undo**：<br>1. `Scroll View`：`RectTransform`（`240 × 180`）+ 底板 `UiImage`（`#1B1F27D9`, `raycast_target: true`）+ `ScrollRect { enabled: true, viewport: Entity(Viewport), content: Entity(Content), horizontal: false, vertical: true, movement_type: Clamped, scroll_sensitivity: 24.0, drag_threshold_px: 6.0, normalized_position: [0.0, 1.0] }`<br>2. `Viewport`（子节点）：全拉伸 `anchor [0,0]..[1,1]`, `offset_min [0,0]`, `offset_max [0,0]` + `RectMask2D { enabled: true, padding: [0.0; 4], softness: [0, 0] }`<br>3. `Content`（`Viewport` 子节点）：顶对齐水平拉伸 `anchor [0,1]..[1,1]`, `pivot [0.5, 1.0]`, `anchored_position [0, 0]`, `size_delta [0, 300]`。<br>创建后自动选中 `Scroll View` 并在 Hierarchy 中展开至 `Content`。 |
| 创建复合控件（3 处 `UI` 创建菜单） | `UI > Input Field` | `Menu_CreateUiInputField` | 自动确保有效 `UiCanvas` 祖先，生成四节点子树并合为 **1 条复合 Undo**：<br>1. `InputField`：`RectTransform`（`220 × 36`）+ 底板 `UiImage`（`#14171CF2`, `raycast_target: true`）+ `UiInputField`（自动绑定 `text_entity = Entity(Text)`、`placeholder_entity = Entity(Placeholder)`，`character_limit = 0`，`line_type = SingleLine`，`content_type = Standard`）<br>2. `Text Area`（子节点）：全拉伸内缩 `anchor [0,0]..[1,1]`, `offset_min [10, 6]`, `offset_max [-10, -6]` + `RectMask2D::default()`<br>3. `Placeholder`（`Text Area` 子节点）：全拉伸 `UiText`（`"Enter text..."`, 颜色 `#8B949ECC`, `raycast_target: false`）<br>4. `Text`（`Text Area` 子节点）：全拉伸 `UiText`（`""`, 颜色 `#E6EDF3FF`, `raycast_target: false`）。 |
| 单组件挂载（`Add Component > UI`） | `Rect Mask 2D`<br>`Scroll Rect`<br>`Input Field` | `AddComp_RectMask2D`<br>`AddComp_ScrollRect`<br>`AddComp_UiInputField` | • 同实体同类型组件已存在时菜单项置灰并提示 `Already added`。<br>• 若目标实体仅有 3D `Transform` 而无 `RectTransform`，挂载时在同一条 Undo 命令中自动将 `Transform` 升级为默认 `RectTransform`（`100 × 100`），`Ctrl+Z` 同步回退。<br>• 单独挂载 `Input Field` 时，若同实体或其直接子节点已含 `UiText` 且未被占用，支持点击 Inspector 一键自动绑定。 |

### 1.5 Hierarchy 行内组件徽章规范

在 Hierarchy 树节点右侧沿用紧凑胶囊徽章体系，帮助美术与策划一眼看清裁剪与滚动拓扑：

| 组件与状态 | 徽章文本 | 配色（底色 / 边框 / 文字） | 触发条件 |
| --- | --- | --- | --- |
| `RectMask2D` 正常启用 | `Mask` | `#193226` / `#3FB950` / `#7EE787` | `RectMask2D.enabled == true` |
| `RectMask2D` 已禁用 | `Mask` | `#23272E` / `#4B5263` / `#7F8796` | `RectMask2D.enabled == false` |
| `ScrollRect` 拓扑就绪 | `Scroll` | `#1A2E44` / `#61AFEF` / `#79C0FF` | `content` 已绑定且满足有效 `Viewport` 严格后代约束 |
| `ScrollRect` 引用缺失／非法 | `!Scroll` | `#3B2E1A` / `#D29922` / `#F2CC60` | `ScrollContentUnassigned`、`Missing(id)`、`InvalidScrollViewport` 或 `InvalidScrollContent` |
| `UiInputField` 绑定就绪 | `Input` | `#2B2144` / `#A371F7` / `#D2A8FF` | `text_entity` 指向同 `UiCanvas` 下的有效 `UiText` |
| `UiInputField` 文本目标异常 | `!Input` | `#3B2E1A` / `#D29922` / `#F2CC60` | `InputTextTargetMissing` |

---

## 2. 组件 Inspector 布局、可编辑字段与失效引用恢复规范

所有组件面板统一包裹在可折叠容器内，标题栏左侧提供 `Enabled` 复选框（`UiInputField` 为 `Interactable` 快捷映射或组件启用态），右侧提供 `[⋮]` 组件操作菜单（`Reset`、`Move Up/Down`、`Remove Component`）。数值框采用 **拖拽实时预览、松手或 `Enter`／失焦提交为 1 条 Undo** 的编辑准则。

### 2.1 `RectMask2D` Inspector (`Fold_RectMask2D`)

| 分区 | 字段标签 | 固定 Widget ID | 控件形态与范围 | 默认值与校验／反馈规则 |
| --- | --- | --- | --- | --- |
| 标题栏 | `Enabled` | `Chk_RectMaskEnabled` | Checkbox | 默认 `true`。取消勾选后立即解除该节点对自身后代的矩形裁剪与射线裁剪拦截，但保留 `padding` 配置。 |
| 裁剪内边距 | `Padding (L / B / R / T)` | `Input_MaskPadLeft`<br>`Input_MaskPadBottom`<br>`Input_MaskPadRight`<br>`Input_MaskPadTop`<br>`Btn_MaskPadReset` | 4 个 `f32` 拖拽步进框（步长 `1.0`，范围 `-10000.0..=10000.0`，保留 `1` 位小数）+ `[0]` 重置按钮 | 默认 `[0.0, 0.0, 0.0, 0.0]`，对应实体未旋转局部 Y-up 坐标系的 `[left, bottom, right, top]`。<br>• **正值向内收缩裁剪框**，**负值向外扩张裁剪框**。<br>• 输入非有限值（`NaN`/`Inf`）或非法文本失焦时自动回退上一有效值并闪烁红框 `200 ms`。 |
| 边缘柔化（预留） | `Softness (X / Y)` | `Input_MaskSoftnessX`<br>`Input_MaskSoftnessY` | 2 个 `u32` 步进框（`0..=1024`）+ `v1 Hard Clip` 说明徽章 | 默认 `[0, 0]`。v1 允许读写并持久化至 `.mscene.ron`，右侧常驻次级胶囊 `Reserved in v1`，提示当前执行硬边界裁剪。 |
| 诊断与只读摘要 | `Effective Clip` | `Lbl_MaskEffectiveClip` | 只读信息行 / 告警条 | 实时显示扣减 `padding` 并与祖先裁剪求交后的有效区域 `Clip: [x0, y0] .. [x1, y1] (W × H)`。<br>• 若 `W <= 0.0 || H <= 0.0`：显示琥珀提示条 `Zero Clip Area: All descendants are clipped and unclickable.`<br>• 若同实体挂载 `UiImage { clip_children: true }`：显示蓝灰提示 `Intersects with UiImage.clip_children rect.`<br>• 若自身或祖先含非零 Z 旋转：显示提示 `Rotated ancestor detected: clipping uses canvas-space AABB.` |

### 2.2 `ScrollRect` Inspector (`Fold_ScrollRect`) 与拓扑异常一键恢复

#### 2.2.1 可编辑字段表

| 分区 | 字段标签 | 固定 Widget ID | 控件形态与范围 | 默认值与交互规则 |
| --- | --- | --- | --- | --- |
| 标题栏 | `Enabled` | `Chk_ScrollEnabled` | Checkbox | 默认 `true`。关闭后停止响应拖拽与滚轮，保持当前 `Content` 偏移不变。 |
| 节点引用 | `Viewport` | `Slot_ScrollViewport`<br>`Btn_ScrollPickViewport`<br>`Btn_ScrollClearViewport` | `CanvasEntityBinding` 拾取槽（支持 Hierarchy 拖拽放入、`[◎]` 列表选择、`[×]` 清空） | 默认 `Unassigned`。<br>• 空态槽内显示淡色占位 `None (Fallback: Self)`，表示运行时自动以 `ScrollRect` 宿主自身 `RectTransform` 作为有效视口。<br>• 拖入实体悬停时实时校验：合法目标高亮青绿框 `#3FB950`，非法目标高亮红框 `#E06C75` 并显示拒绝原因 Tooltip。 |
| 节点引用 | `Content` | `Slot_ScrollContent`<br>`Btn_ScrollPickContent`<br>`Btn_ScrollClearContent` | `CanvasEntityBinding` 拾取槽 | 默认 `Unassigned`（必填）。合法条件：与 `ScrollRect` 处于同一 `UiCanvas` 子树、拥有 `RectTransform`、且为 **有效 `Viewport` 的严格后代**。 |
| 轴向与边界 | `Horizontal`<br>`Vertical` | `Chk_ScrollHorizontal`<br>`Chk_ScrollVertical` | 双并排 Checkbox | 默认 `horizontal = false, vertical = true`。若两者同时取消勾选，底部显示次级提示 `Both axes disabled: pointer drag & wheel ignored.` |
| 轴向与边界 | `Movement Type` | `Drop_ScrollMovementType` | 下拉／分段选择：`Clamped` \| `Unrestricted` | 默认 `Clamped`。从 `Unrestricted` 切回 `Clamped` 的同一条 Undo 命令中，立即对当前越界的 `Content` 位置执行一次夹紧。 |
| 手感参数 | `Scroll Sensitivity` | `Input_ScrollSensitivity` | `f32` 步进框（`0.0..=500.0`，步长 `1.0`） | 默认 `24.0`（`MouseScrollDelta::LineDelta` 每格换算的 Canvas 参考像素单位）。负数输入自动钳制为 `0.0`。 |
| 手感参数 | `Drag Threshold (px)` | `Input_ScrollDragThreshold` | `f32` 步进框（`1.0..=64.0`，步长 `0.5`） | 默认 `6.0`（宿主窗口物理像素）。用于区分点击子按钮与启动滚动拖拽。 |
| 归一化位置与快捷定位 | `Normalized Position` | `Input_ScrollNormX`<br>`Input_ScrollNormY`<br>`Btn_ScrollJumpTop`<br>`Btn_ScrollJumpCenter`<br>`Btn_ScrollJumpBottom` | `X / Y` 双数值框（`Clamped` 下 `[0.0..=1.0]` 滑块联动；`Unrestricted` 下无界数值框）+ 3 个快捷定位按钮 | 默认 `[0.0, 1.0]`（`x: 0=最左, 1=最右`；`y: 1=最顶, 0=最底`）。<br>• 编辑 `Normalized Position` 或点击 `[Top]` / `[Center]` / `[Bottom]` 在 Edit 与 Play 模式下均实时换算更新 `Content.anchored_position`，方便制作人在编辑态直接预览列表首尾屏排版。<br>• 当某轴 `content_size <= viewport_size` 时，输入框置灰显示 `0.00 (No Overflow)` / `1.00 (Top Pinned)`，禁止写入 `NaN`。 |
| 只读度量摘要 | `Metrics` | `Lbl_ScrollMetrics` | 单行紧凑等宽读数 | 显示 `Viewport: 460×320 | Content: 460×640 | Overflow: X 0, Y +320`。 |

#### 2.2.2 四类失效引用与拓扑故障的一键自愈流程

所有恢复按钮点击后均生成 **单步原子 Undo 命令**，并在状态栏输出确认反馈：

| 诊断枚举（对齐上游规格） | 槽位与诊断卡视觉表现 | 触发条件 | 一键恢复按钮与精确执行语义 |
| --- | --- | --- | --- |
| `ScrollContentUnassigned` | `Content` 槽琥珀描边 `#D29922`；下方展开琥珀诊断卡：`Content is unassigned. Assign or create a child RectTransform to enable scrolling.` | `content == Unassigned` | 1. **`[Create Content Child]` (`Btn_ScrollCreateContent`)**：在当前有效 `Viewport` 下新建顶对齐水平拉伸的 `Content` 子实体（含 `RectTransform` 默认高 `300`）并自动绑定 `ScrollRect.content`。<br>2. **`[Bind First Child]` (`Btn_ScrollBindFirstChild`)**：仅当有效 `Viewport` 下已存在至少一个子 `RectTransform` 时显示，点击直接绑定首个合法子节点。 |
| `Missing(EntityId)`（含 `viewport` 或 `content` 被删） | 对应槽位红色描边 `#E06C75`，显示图标与粗体红字 `! Missing (Entity #409)` | 绑定的 `EntityId` 在当前 `Scene` 中不存在 | **【核心撤销重连铁律】**：用户在 Hierarchy 中按 `Delete` 删除 `Viewport` 或 `Content` 实体时，**严禁顺带抹除 `ScrollRect` 上的 `Entity(id)` 引用值**，令其原地呈现 `Missing (#id)` 诊断态；此时用户按 **`Ctrl+Z` 撤销删除**，原实体以相同 `EntityId` 恢复，`ScrollRect` 当帧零人工干预自动恢复有效连接与滚动！<br>若用户确认不再恢复原实体，可点击诊断卡上的 **`[Create Content Child]`** 或 **`[Clear]` (`Btn_ScrollClearMissing`)** 推入新 Undo 步骤替换绑定。 |
| `InvalidScrollViewport` | `Viewport` 槽红框 + 错误卡显示具体冲突原因（跨 Canvas／缺 `RectTransform`／指向 `Content` 后代形成环） | `viewport` 指向当前 `UiCanvas` 之外、无 `RectTransform` 或造成父子环 | **`[Use Self as Viewport]` (`Btn_ScrollUseSelfViewport`)**：一键将 `viewport` 重置为 `Unassigned`（回退为宿主自身），若原 `Content` 已是宿主后代则立即恢复合法状态。 |
| `InvalidScrollContent` | `Content` 槽红框 + 错误卡：`Content must be a strict descendant of effective Viewport.` | `content == effective_viewport`、祖先环、跨 `UiCanvas`、与 `Viewport` 仅为平级兄弟节点、或无 `RectTransform` | 1. **`[Reparent Under Viewport]` (`Btn_ScrollReparentContent`)**：当目标实体位于同场景且非 `ScrollRect`/`Viewport` 祖先时显示；点击后在同一条 Undo 中将该实体重挂为有效 `Viewport` 的子节点并保留其 `size_delta`。<br>2. **`[Clear]`**：清空错误绑定回退至 `Unassigned`。 |

### 2.3 `UiInputField` Inspector (`Fold_UiInputField`) 与子节点自愈

#### 2.3.1 可编辑字段表

| 分区 | 字段标签 | 固定 Widget ID | 控件形态与范围 | 默认值与校验规则 |
| --- | --- | --- | --- | --- |
| 状态栏 | `Interactable`<br>`Read Only` | `Chk_InputInteractable`<br>`Chk_InputReadOnly` | 双并排 Checkbox | 默认 `interactable = true, read_only = false`。<br>• `Interactable = false` 时整框切换 `disabled_color`，若该框正处于 Game View 聚焦态，立即取消 `preedit` 并释放焦点。<br>• `Read Only = true` 时标题旁显示 `RO` 徽章，Game View 内允许聚焦、全选与 `Ctrl+C` 复制，拦截字符插入、删除、剪切与粘贴。 |
| 文本与配额 | `Text` + 字符计数徽章 | `Input_FieldInitialText`<br>`Lbl_InputCharCounter` | 单行／多行自适应编辑框 + 右上角等宽胶囊 `chars: 6 / 8`（`limit=0` 显示 `chars: 6 / ∞`） | 实时同步 `UiInputField.text` 与绑定的 `text_entity` (`UiText.text`)。<br>• 当 `content_type == Password` 时，Inspector 右上角额外提供小眼睛预览切换开关 `[Show]`（仅影响 Inspector 明文检视，不影响 Game View `'•'/'*'` 掩码渲染）。 |
| 文本与配额 | `Character Limit` | `Input_FieldCharLimit` | `u32` 步进框（`0..=4096`） | 默认 `0`（不限长度，运行时受引擎安全上限 `4096` Unicode `char` / `16384` UTF-8 字节保护）。<br>• **非破坏式收紧保护**：若当前 `text` 已有 `12` 个字符而用户将 `Character Limit` 改为 `8`，不静默截断资产已有文本，而在下方弹出柔和琥珀条 `Current text (12 chars) exceeds limit (8).` + **`[Truncate to 8 Chars]` (`Btn_InputApplyLimit`)** 按钮（点击后按 `char` 边界截断并入单步 Undo）。 |
| 换行与校验 | `Line Type` | `Drop_FieldLineType` | 下拉框：`Single Line` \| `MultiLine Submit` \| `MultiLine Newline` | 默认 `Single Line`。切换为 `Single Line` 时若已有文本含 `\n`，提示一键替换换行符为空格或截断。 |
| 换行与校验 | `Content Type` | `Drop_FieldContentType` | 下拉框：`Standard` \| `Integer Number` \| `Decimal Number` \| `Password` | 默认 `Standard`。<br>• `IntegerNumber`：仅允许索引 `0` 处的 `'-'` 与 `'0'..='9'`。<br>• `DecimalNumber`：额外允许全局唯一一个 `'.'`。 |
| 子节点绑定 | `Text Component`<br>`Placeholder` | `Slot_InputTextEntity`<br>`Slot_InputPlaceholderEntity` | `CanvasEntityBinding` 拾取槽 | 仅接受同一 `UiCanvas` 下挂载了 `UiText` 的实体；支持 Hierarchy 拖拽与 `[◎]` 列表拾取。 |
| 状态颜色 | `Normal Color`<br>`Focused Color`<br>`Disabled Color` | `Color_InputNormal`<br>`Color_InputFocused`<br>`Color_InputDisabled` | RGBA 色块拾取器 | 默认值：`Normal [0.08, 0.09, 0.11, 0.95]`、`Focused [0.12, 0.16, 0.24, 1.00]`、`Disabled [0.09, 0.10, 0.12, 0.45]`，直接驱动宿主 `UiImage` 底板乘色。 |
| 事件回调 | `On Value Changed`<br>`On Submit` | `List_InputOnValueChanged`<br>`List_InputOnSubmit` | 复用 `UiButton` 事件列表风格 + Play 态最近触发计数胶囊 | 显示绑定的回调目标动作及 Play 模式下累计触发次数（如 `Triggered: 3 · Last: "测试A123中文"`），便于实时联调。 |

#### 2.3.2 `UiInputField` 异常绑定恢复动作

| 异常场景 | 视觉提示 | 一键恢复按钮与行为（单步 Undo） |
| --- | --- | --- |
| `InputTextTargetMissing`（`text_entity` 为空、指向已删实体 `Missing(#id)` 或目标无 `UiText`） | `Text Component` 槽红／琥珀描边 + 诊断卡：`Text target is missing; input text cannot be displayed.` | 1. **`[Auto-Bind Child UiText]` (`Btn_InputAutoBindText`)**：扫描子树首个未作为 `Placeholder` 的 `UiText` 自动绑定。<br>2. **`[Create Text Area & Text]` (`Btn_InputCreateTextSubtree`)**：若子树无可用 `UiText`，一键补齐 `Text Area (RectMask2D) -> Text (UiText, raycast_target=false)` 并完成绑定。<br>3. 若为误删子实体导致的 `Missing(#id)`，同样遵循 **保留 ID 支持 `Ctrl+Z` 原地恢复重连** 规则。 |
| `Placeholder` 缺失或未绑定 | `Placeholder` 槽次级灰框 `None (Optional)`（若为被删实体则红框 `Missing(#id)`） | 提供 **`[Create Placeholder]` (`Btn_InputCreatePlaceholder`)** 一键在 `Text Area`（或宿主）下生成斜体灰 `Placeholder` 子节点。 |
| 绑定的 `Text` 或 `Placeholder` 子节点 `UiText.raycast_target == true` | 槽位下方淡蓝提示条：`Child UiText has raycast_target enabled.` | 提供 **`[Disable Child Raycast]` (`Btn_InputFixChildRaycast`)** 一键将内部文本节点 `raycast_target` 设为 `false`，确保命中干净落在外层 `InputField` 底板上。 |

---

## 3. Scene 2D 裁剪／溢出预览与 Game View 滚动消歧规范

### 3.1 Scene 2D 遮罩裁剪框与滚动溢出 Gizmo (`canvas_clip_gizmos.rs`)

1. **Scene 2D 顶栏遮罩预览开关**：
   - 在 Scene 2D 工具条新增胶囊按钮 **`[Mask Clip]` (`Btn_SceneToggleMaskClip`)**，默认激活（高亮青绿点）：
     - **激活态（默认）**：Scene 2D 画布与 Game View 完全一致，按 `effective_clip_rect` 真实裁剪所有受 `RectMask2D` 与 `UiImage.clip_children` 约束的后代图元。
     - **透视调参态（点击关闭裁剪）**：被裁剪区外的后代图元以 `25%` 不透明度半透明透出，方便美术在 Scene 2D 中直接框选并对齐滚出视口外的列表项。
2. **`RectMask2D` 双框对照与 `Alt` 内边距手柄**：
   - 当选中挂载 `RectMask2D` 的实体或其任意后代时，在 Scene 2D 绘制两层线框（均设 `corner_radius: 0.0`）：
     - 宿主 `RectTransform` 原始边界：细蓝灰虚线 `#528BFF80`（`1 px`）。
     - 扣减 `padding [L, B, R, T]` 后的内缩／外扩裁剪框：**青绿虚线 `#3FB950`（`1.5 px`）**。
   - 当直接选中 `RectMask2D` 宿主且处于 Rect Tool (`T`) 时，在青绿裁剪框四边中点显示 **`6 × 6 px` 实心青绿小方块手柄**；按住 **`Alt`** 拖拽单边手柄可直接调节对应 `padding[i]`（向内拖增大正值，向外拖产生负值外扩），手柄旁实时跟随显示 `Pad Left: 30.0` 浮动读数，松手合并为 1 条 Undo。
3. **`ScrollRect` 视口与 `Content` 幽灵溢出框**：
   - 当选中 `ScrollRect`、`Viewport` 或 `Content` 时：
     - 有效 `Viewport` 边界以亮蓝实线 `#61AFEF`（`1.5 px`）标出。
     - `Content` 完整矩形即使超出 `Viewport` 被裁剪，仍以 **琥珀点划线 `#E5C07B99`（`1 px`）** 勾勒完整外框，并在溢出侧边缘中点绘制微型方向箭头与溢出量标签（如 `▼ +320 px`），直观暴露“为何滚不动”（例如 `Content` 高度误配成小于等于 `Viewport` 高度时显示 `No Overflow`）。

### 3.2 Game View 嵌套裁剪与射线穿透规则

1. **渲染裁剪与射线命中严格同源**：
   - 任意 UI 节点的 `effective_clip_rect` = 自身 `UiImage.clip_children`（若开启） ∩ 所有启用态 `RectMask2D` 祖先各自扣减 `padding` 后的 Canvas 空间裁剪矩形。
   - 当 `effective_clip_rect` 宽或高 `<= 0` 时，该子树既不产生任何绘制片元，也不参与任何射线命中。
   - **`RectMask2D` 零阻挡保证**：纯 `RectMask2D` 节点自身不生成 `OrderedQuad`，不消费指针事件；在固定测试场景中，`Outer_Mask`（`[50, 510] × [120, 440]`，`padding = [30, 0, 30, 0]`）将有效裁剪区收缩至 `[70, 490] × [120, 440]` 后，位于 `[50, 70]` 被裁掉左侧翼正下方的底层兄弟按钮 `Underlay_StripBtn`（`[40, 80] × [120, 440]`）必须 **100% 正常响应指针悬停与点击**，绝不被上方已裁掉的 `ItemBtn_0` 透明幽灵区拦截。

### 3.3 嵌套 `ScrollRect` 轴向分流与 `6.0 px` 拖拽消歧状态机

```mermaid
stateDiagram-v2
    [*] --> Idle
    Idle --> PotentialDrag: PointerDown 命中 ScrollRect 子树\n(记录 press_origin_px，子按钮/输入框进入候选按下态)
    PotentialDrag --> ChildClick: PointerUp 且物理位移 < drag_threshold_px (6.0 px)\n(触发子按钮 on_click 或聚焦子 UiInputField)
    PotentialDrag --> RouteAxis: PointerMove 且物理位移 >= 6.0 px
    RouteAxis --> ActiveScrollDrag: 沿祖先链匹配支持主导轴(|Δx| vs |Δy|)的首个启用 ScrollRect\n(立即向原按下子控件派发 PointerCancel!)
    RouteAxis --> Idle: 祖先链无匹配启用轴的 ScrollRect
    ActiveScrollDrag --> ActiveScrollDrag: PointerMove (按 Canvas 缩放更新 Content 与 normalized_position)
    ActiveScrollDrag --> Idle: PointerUp (含视口外/面板外松手) | WindowFocused(false) | 节点禁用/隐藏 | 退出 Play
    ChildClick --> Idle
```

1. **嵌套 `ScrollRect` 轴向精准冒泡**：
   - **拖拽分流**：超越 `drag_threshold_px` 当帧，比较物理位移分量 `|Δx|` 与 `|Δy|` 确定主导轴（`|Δx| > |Δy|` 为水平主导，否则为垂直主导）。从当前命中节点向上遍历祖先链，寻找**第一个在该主导轴上启用了对应布尔开关（`horizontal` 或 `vertical`）且拥有合法 `Content` 的启用态 `ScrollRect`** 锁定为本次拖拽宿主。例如：垂直列表内嵌横向卡池时，在横向卡池上竖向拖动会自动穿过内层横向 `ScrollRect` 交由外层垂直 `ScrollRect` 滚动；横向拖动则由内层独占。
   - **滚轮分流与防穿透**：Game View 收到 `WindowEvent::MouseWheel` 时，从当前指针悬停命中的最深节点向上查找：若 `delta.y != 0` 优先匹配首个 `vertical == true` 的祖先 `ScrollRect`（若无且仅有 `horizontal == true` 的单轴横向 `ScrollRect`，则仅在 `Shift + 滚轮` 或 `delta.x != 0` 时驱动横向滚动）。一旦 Game View 内的 `ScrollRect` 命中并处理了滚轮事件，**当帧标记滚轮已消费，严禁穿透缩放 Scene 相机或滚动编辑器侧栏**。
2. **六类异常中断与零粘连收尾保证**：
   - 在 `ActiveScrollDrag` 期间若发生以下任一情形：① 指针移出 `Viewport` 甚至移出 Game View 面板后松开左键；② 宿主窗口收到 `WindowEvent::Focused(false)`（如 `Alt+Tab` 切窗）；③ 目标 `ScrollRect`、`Viewport` 或 `Content` 被隐藏／禁用／删除；④ 退出 Play 模式；⑤ `MovementType::Clamped` 滚至上下极限边界；⑥ 有效溢出量为 `0`（`content_size <= viewport_size`）——运行时必须当即干净清理拖拽捕获态、维持有限合法坐标（严禁产生 `NaN` 或回弹抖动），且绝不在松手瞬间误触发任何子控件点击。

---

## 4. `UiInputField` 焦点生命周期、CJK 输入法与高分屏规范

### 4.1 七种视觉状态与单行／多行排版反馈

| 状态 | 底板与边框视觉 | 光标、选区与占位符表现 | 指针光标样式 |
| --- | --- | --- | --- |
| `Normal`（失焦空态） | 底板 `normal_color`，`1 px` 描边 `#3E4451` | 无光标、无选区；当 `text.is_empty() && preedit.is_empty()` 时显示 `Placeholder` | 默认箭头 |
| `Hovered`（悬停可交互） | 底板微亮，`1.5 px` 描边 `#528BFF` | 保持文本／占位符现状 | `CursorIcon::Text` (I-Beam) |
| `Focused`（聚焦编辑态） | 底板 `focused_color`，`2 px` 高亮外描边 `#61AFEF` | 显示 **`2 px` 宽实心光标竖线**（显式 `corner_radius: 0.0`，`530 ms` 亮灭周期，按键或移动光标后立即重置常亮 `530 ms`）；非空或输入中隐藏 `Placeholder` | `CursorIcon::Text` |
| `Focused + Selection` | 同 `Focused` | 选区字符背景铺设 `#264F78D9` 矩形（`corner_radius: 0.0`），文字保持高对比亮白 | `CursorIcon::Text` |
| `Focused + IME Preedit` | 同 `Focused` | 在插入点内联渲染 `preedit` 字符串，底部绘制 **`1.5 px` 亮青实线下划线**（`corner_radius: 0.0`），光标停在 `preedit` 内部游标处；**即使 `text` 为空也强制隐藏 `Placeholder`** | `CursorIcon::Text` |
| `ReadOnly`（只读聚焦／常态） | 虚线描边 `#4B5263` | 可聚焦显示光标与选区，允许方向键移动与 `Ctrl+A / Ctrl+C`，拒绝任何修改型输入（键入修改键时边框微闪提示只读） | `CursorIcon::Text` |
| `Disabled` (`interactable=false`) | 底板 `disabled_color`，整体透明度降权 | 无光标、无选区，拒绝指针聚焦与 Tab 聚焦 | 默认箭头 |

- **`SingleLine` 水平自动滚移 (`text_scroll_x`)**：当输入字符、IME `preedit` 扩展或按 `Right / End` 键导致光标局部 X 坐标超出 `Text Area` 右侧可视边界（预留 `4 px` 内边距）时，自动增大 `text_scroll_x` 向左平移内部 `Text` 绘制原点，并由 `Text Area` 上的 `RectMask2D` 干净裁掉左侧滚出文字；按 `Left / Home / Backspace` 回退时同步减小 `text_scroll_x` 直至 `0.0`。
- **`Password` 掩码安全规则**：`UiInputField.text` 保存真实字符串，但绑定 `UiText` 渲染层将每个已提交 Unicode `char` 替换为单字符 `'•'`（若字体缺字形则回退 `'*'`）；IME `preedit` 未提交期间内联显示拼音串以便用户正常选词，一旦 `Ime::Commit` 上屏立即变为掩码字符；`Password` 模式下禁用 `Ctrl+C` / `Ctrl+X` 复制出明文。

### 4.2 焦点流转、两段式 `Esc`、外部点击不吞事件与 Editor ↔ Game 交接

1. **焦点获取与编辑会话快照**：
   - 仅当 `PointerDown` 与 `PointerUp` 落在同一启用且 `interactable == true` 的 `UiInputField` 内，且中途未升级为 `ScrollRect` 拖拽时，激活 `focused_entity = Some(entity)`，保存 `edit_session_snapshot = field.text.clone()`，将插入光标定位到点击位置对应的最近字符边界，开启 `Window::set_ime_allowed(true)` 并同步光标区。
2. **阻断编辑器全局单键快捷键**：
   - 只要 Game View `focused_entity.is_some()`，键盘事件路由优先级高于编辑器快捷键：输入 `w / e / r / t / f / space`、按 `Backspace / Delete`、或按 `Ctrl+A / C / V / X` 一律交由当前 `UiInputField` 消费，**严禁在输入框打字或删字时误切换 Scene 工具或误删 Hierarchy 当前选中的实体**。
3. **提交键与两段式 `Esc` 协议**：
   - `Enter` 行为：`SingleLine` 触发 `on_submit` 并失焦；`MultiLineSubmit` 下 `Enter` 触发 `on_submit` 并失焦、`Shift+Enter` 插入 `\n`；`MultiLineNewline` 下 `Enter` 插入 `\n`、`Ctrl+Enter` 触发 `on_submit`。
   - **两段式 `Esc`**：
     - **前置 IME 合成态**：若当前 `preedit` 非空，OS 输入法消费 `Esc` 下发 `Ime::Preedit("", None)` 取消拼音串，**输入框保持聚焦，已提交的 `field.text` 原封不动**。
     - **第一段 `Esc`（聚焦态且无 `preedit`）**：将 `field.text` 回滚为聚焦初快照 `edit_session_snapshot`（若回滚前后文本不同则触发 **1 次** `on_value_changed`，**绝不触发 `on_submit`**），清空选区并将 `focused_entity` 置为 `None`（调用 `set_ime_allowed(false)`），此时 Game View 面板仍保持活动态。
     - **第二段 `Esc`（`focused_entity == None`）**：执行编辑器既有的释放 Game View 捕获逻辑。
4. **外部点击失焦绝不吞掉同一次点击（Non-Swallowing Outside Click）**：
   - 当 `Name_InputField` 处于聚焦态（含 `preedit` 合成中）时，用户直接用鼠标左键点击旁边的 `Confirm_Btn`（或列表中的 `ItemBtn_1`、或另一个 `UiInputField`）：
     - **同一帧 Step 1**：检测到 `PointerDown` 命中目标 `!= Name_InputField`，立即清理 `Name_InputField` 的未完成 `preedit`（保留已提交文本，不回滚快照）并令其失焦。
     - **同一帧 Step 2**：**绝不吞掉本次鼠标事件**——同一次 `PointerDown` 与随后的 `PointerUp` 照常送达 `Confirm_Btn`，用户只需点一次即可直接触发 `Confirm_Btn.on_click`（或直接聚焦到第二个输入框）。
5. **Editor 控件 ↔ Game View `UiInputField` 双向无残留焦点交接**：
   - 当 Hierarchy 搜索框或 Inspector 数值／文本框处于聚焦态，用户点击 Game View 内的 `UiInputField` 时：先提交并清空 Editor 侧 `TextFocus`，再激活 Game View `focused_entity` 并刷新 `set_ime_cursor_area`。
   - 当 Game View `UiInputField` 处于聚焦或 IME 合成态，用户点击 Editor 任意输入框、菜单或 Hierarchy 节点时：先取消 Game View `preedit` 并清空 `focused_entity`，再把键盘与 IME 控制权干净交给 Editor 控件。
   - 切换场景、停止 Play 模式、隐藏 Game View 面板或收到宿主 `WindowEvent::Focused(false)` 时，一律立即清理 `preedit` 与光标闪烁态。

### 4.3 CJK 输入法合成与 `character_limit` Unicode `char` 截断规则

1. **Unicode `char` 粒度计数**：`character_limit` 严格统计 `str::chars().count()`（Unicode 标量值个数），严禁按 `str::len()`（UTF-8 字节数）截断导致中文 `3` 字节字符裂变 panic 或配额缩水。例如 `character_limit = 8` 时，`"测试A123"` 计为 `6 char`，剩余配额 `2 char`。
2. **`Ime::Preedit(text, cursor)`**：
   - 将合成串存入瞬态 `preedit` 缓冲，在内联光标处带下划线渲染，并随 `preedit` 宽度实时更新 `text_scroll_x` 与 `set_ime_cursor_area`。
   - **合成期间不修改 `UiInputField.text`、不截断拼音字母串（如 `"zhongwenshuru"` 13 个拼音字母仍完整显示供选词）、不触发 `on_value_changed`**。
   - 收到 `Ime::Preedit("", None)`（按 `Esc` 或退格删空拼音取消合成）：清空 `preedit`，若 `text` 为空则重新显示 `Placeholder`，**保持输入框聚焦**。
3. **`Ime::Commit(committed)` 与粘贴文本统一过滤截断管线**：
   - Step 1：若当前存在非空选区 `selection_range`，先计算移除选区文本后的基底字符数 `base_chars`。
   - Step 2：按 `ContentType` 逐 `char` 过滤输入串（例如 `IntegerNumber` 剔除非数字字符，`SingleLine` 剔除 `\r` / `\n`）。
   - Step 3：计算有效上限 `effective_limit = if character_limit == 0 { 4096 } else { character_limit.min(4096) as usize }`，剩余可插入字符数 `quota = effective_limit.saturating_sub(base_chars)`。
   - Step 4：取过滤后字符串的 `.chars().take(quota)` 拼接写入 `field.text`，光标置于新插入片段末尾，清空 `preedit` 与选区。例如已有 `"测试A123"`（`6 char`）、`limit = 8` 时提交 `"中文输入"`（`4 char`），精确写入 `"测试A123中文"`（`8 char`）。
   - Step 5：仅当写入后的 `field.text` 与写入前不相等时，触发 **恰好 1 次** `on_value_changed`。

### 4.4 高分屏 (`100% / 150% / 200%` DPI) 与黑边视口 `Window::set_ime_cursor_area` 换算公式

为保证在 Windows `100%` (`scale_factor = 1.0`)、`150%` (`1.5`)、`200%` (`2.0`) 缩放及 Game View 面板任意停靠位置、Camera `viewport_rect` 黑边（Letterbox / Pillarbox）下，系统输入法候选窗始终紧贴文本光标正下方，必须在 `game_input.rs` 按以下四步换算并传入 `winit::dpi::LogicalPosition` / `LogicalSize`（避免二次乘除 `scale_factor`）：

1. **Canvas 局部光标线段**：取当前光标（若处于 `preedit` 则取 `preedit` 游标处）在 `Text Area` 扣除 `text_scroll_x` 后的 Canvas Y-up 坐标 `(caret_canvas_x, caret_bottom_y, caret_top_y)`。
2. **Canvas Scaler → Camera 视口像素**：乘以 `canvas_scale_factor`（如 `1280×720 -> 960×540` 时为 `0.75`），翻转 Y 轴为屏幕向下坐标系，加上 Camera `viewport_rect` 在 Game View 渲染目标内的左上角黑边物理像素偏移 `(cam_vp_x_px, cam_vp_y_px)`。
3. **叠加 Game View 面板宿主偏移**：加上 Game View 内容区左上角在宿主 `Window` 客户区内的物理像素原点 `(game_panel_x_px, game_panel_y_px)`，得到宿主物理像素矩形 `(phys_x, phys_y, phys_w, phys_h)`。
4. **归一为 Winit Logical 坐标提交**：令 `sf = window.scale_factor()`，调用：
   ```rust
   window.set_ime_cursor_area(
       LogicalPosition::new(phys_x as f64 / sf, phys_y as f64 / sf),
       LogicalSize::new((phys_w as f64 / sf).max(2.0), (phys_h as f64 / sf).max(16.0)),
   );
   ```
   **同步触发时机**：首次聚焦、按键或点击移动光标、`Ime::Preedit` 更新、`text_scroll_x` 变化、`ScrollRect` 带动外层输入框滚动、Game View 面板尺寸／停靠变化、以及收到 `WindowEvent::ScaleFactorChanged` / `WindowEvent::Resized` 当帧立即重算下发。

---

## 5. 窄栏适配 (`200 px` Inspector / `880 × 640` 窗口) 与键盘流规范

### 5.1 多档窗口与 `200 px` 极限窄栏响应式规则

复用 [inspector_2d.rs](file:///G:/work/github/MEgine/crates/me-editor/src/inspector_2d.rs) 中的 `inspector_available_width` 度量辅助函数，以 **`iw < 260.0 px`** 作为窄栏切换断点（覆盖 `880 × 640` 最小窗口与手动收窄至 `200 px` 的 Inspector 侧栏）：

| 布局区域 | 常规宽栏 (`iw >= 260 px`, 如 `1600 × 900` / `1024 × 720`) | 极限窄栏 (`200 px <= iw < 260 px` / `880 × 640` 窗口) |
| --- | --- | --- |
| 字段行通用结构 | 左标签（`38%` 宽）+ 右控件区（`62%` 宽）同行横排 | 标签置顶独占一行（`11 px` 次级亮灰），下方输入控件占满 `100%` 可用宽度，零横向溢出 |
| `RectMask2D.Padding` | `L / B / R / T` 单行 `1 × 4` 紧凑网格 + `[0]` | 自动折行切换为 **`2 × 2` 双行双列网格**（第一行 `L` / `B`，第二行 `R` / `T`），每个数值框最小可点宽度 `>= 84 px` |
| `ScrollRect` 实体槽与恢复卡 | 槽位与 `[◎]` `[×]` 同行；恢复按钮单行横排 | 实体名启用 **路径中间省略（Middle-Ellipsis）** 保留末尾实体名与 `#id`；恢复动作按钮切换为双列或整行全宽按钮 |
| `ScrollRect.Normalized Position` | 滑块 + 数值框组合 + 同行 `[Top] [Center] [Bottom]` | 切换为 `X` / `Y` 双列紧凑步进框，下方独立一行放置三等分 `[Top] [Ctr] [Btm]` 按钮 |
| `UiInputField` 约束区 | `Character Limit` 与计数胶囊同行 | `Char Limit`（左 `40%`）与 `Line Type`（右 `60%`）并排紧凑组合，`Text` 编辑框整宽自适应高度 |
| Scene 2D 顶栏遮罩开关 | 显示完整文字胶囊 `[Mask Clip]` | 面板宽 `< 420 px` 时自动折叠为紧凑图标／短标胶囊 `[Clip]` 并附完整 Tooltip |

### 5.2 编辑器面板键盘无障碍流

- 在 Inspector 内按 `Tab` / `Shift+Tab` 按视觉从上到下、从左到右顺序在数值框、复选框与文本编辑框之间循环跳转（`Padding L -> B -> R -> T`、`NormPos X -> Y`）。
- 任意 Inspector 输入框未提交状态下按 `Esc` 立即丢弃缓冲恢复原字段值，不产生脏 Undo 记录。

---

## 6. 可复现走查流程、无头验证协议与桌面真机 IME 验收单

### 6.1 固定验证场景几何对照（对齐 `assets/canvas-mask-scroll-input`）

主程序创建的固定测试工程 `assets/canvas-mask-scroll-input/scenes/Main.mscene.ron`（参考分辨率 `1280 × 720`，`ScaleWithScreenSize`，`match = 0.5`，缩放测试窗口 `960 × 540` 即 `0.75×`）在编辑器与运行时走查中必须精确呈现以下控件布局：

| 节点路径 | Canvas 参考坐标 (`1280 × 720` Y-up) | 关键组件配置 | 核心验收意图 |
| --- | --- | --- | --- |
| `Underlay_StripBtn` | `x: [40, 80], y: [120, 440]` | `UiImage + UiButton` | 验证 `Outer_Mask` 左内缩 `30` 后 `[50, 70]` 被裁翼区不挡底层点击 |
| `Outer_Mask` | `x: [50, 510], y: [120, 440]` | `RectMask2D { padding: [30, 0, 30, 0] }` | 验证纯遮罩无绘制批次、内缩产生 `[80, 480]` 裁剪带 |
| `Outer_Mask/Scroll_Root` | 同外框 / `Viewport: [50, 510] × [120, 440]` | `ScrollRect (vertical=true, threshold=6.0)` + `Viewport (RectMask2D [0;4])` | 验证嵌套双遮罩求交得有效视口 `[80, 480] × [120, 440]`（或上游约定的嵌套交集）及滚轮／拖拽消歧 |
| `.../Viewport/Content` | 宽对齐视口，高 `640`（含 `ItemBtn_0..3`） | 4 个子 `UiButton` 纵向排布 | 验证 `< 6 px` 点击触发 `ItemBtn_1`、`>= 6 px` 拖拽取消子按钮并滚动列表 |
| `Outside_LegacyBtn` | `x: [100, 460], y: [480, 536]` | `UiImage + UiButton` | 验证遮罩子树外既有 Phase 2A 按钮回归零退化 |
| `Name_InputField` | `x: [600, 1080], y: [140, 196]` | `UiInputField { character_limit: 8 }` + `Text Area (RectMask2D)` | 验证聚焦、光标、选区、IME 合成、`8 char` 截断、两段式 `Esc` |
| `Confirm_Btn` | `x: [600, 820], y: [230, 286]` | `UiImage + UiButton` | 验证输入框聚焦时直接外部点击 `Confirm_Btn` **单次点击立即触发且不吞事件** |

### 6.2 标准无头验证与 UI 截图走查命令

> [!IMPORTANT]
> 严禁向 `docs/` 写入任何截图、JSON 报告或临时快照。所有走查与验证产物统一输出到 `tmp/docs-artifacts/canvas-mask-scroll-input/`。

1. **编辑器无头组件契约、异常恢复与 `Ctrl+Z` 重连自检**：
   ```powershell
   cargo run -p me-editor -- --project assets/canvas-mask-scroll-input --nographics --verify-canvas-controls tmp/docs-artifacts/canvas-mask-scroll-input/headless
   ```
   必须输出 `controls_report.json` 并断言通过：菜单模板生成 + 单步 Undo、`RectMask2D` 嵌套求交、删除 `Content` 产生 `Missing(id)` 后单次 `Ctrl+Z` 自动重连恢复滚动、`ScrollRect` 滚轮与 `6 px` 拖拽取消子按钮、`UiInputField` `8 char` CJK `Ime::Commit` 截断、两段式 `Esc` 及点击 `Confirm_Btn` 不吞事件。
2. **独立播放器事件脚本与跨分辨率截图比对（`1280 × 720` 与 `960 × 540`）**：
   ```powershell
   cargo run -p me-player -- --project assets/canvas-mask-scroll-input --nographics --canvas-event-script assets/canvas-mask-scroll-input/repros/controls_flow.ron --out tmp/docs-artifacts/canvas-mask-scroll-input/player
   ```
3. **编辑器界面多窗口与窄栏视觉截图走查**：
   在实现后界面审核阶段，捕获 `1600 × 900` 标准布局（展示 `RectMask2D` / `ScrollRect` / `UiInputField` Inspector 与 Scene 2D 裁剪／溢出框）、`880 × 640`（含 `200 px` 窄栏堆叠态）及 `Missing(id)` 故障恢复卡截图至 `tmp/docs-artifacts/canvas-mask-scroll-input/ui-walkthrough/` 进行逐像素核验。

### 6.3 实现后界面审核逐项检查表 (`C1 ~ C12`)

| 编号 | 审核维度 | 通过标准 |
| --- | --- | --- |
| `C1` | 创建菜单与 `Add Component` | 四处入口齐全，`Scroll View`（3 节点）与 `Input Field`（4 节点）默认结构、引用自动绑定及单步 Undo/Redo 完整无残留 |
| `C2` | 装饰节点冒泡与 SDF 细线 | 所有按钮／槽位子标签带 `"::"` 点击零死区；`2 px` 文本光标、`1.5 px` IME 下划线与 Scene 2D 裁剪框显式设置 `corner_radius: 0.0`，渲染清晰可见无丢片元 |
| `C3` | `RectMask2D` Inspector 与 Gizmo | `Padding [L,B,R,T]` 正负值内缩／外扩实时生效，Scene 2D 青绿裁剪虚线与 `Alt` 手柄准确，零面积裁剪告警正常 |
| `C4` | `ScrollRect` 异常诊断与 `Ctrl+Z` 重连 | `ScrollContentUnassigned`、`InvalidScrollViewport`、`InvalidScrollContent`、`Missing(id)` 四态提示清晰；删除 `Content` 后按一次 `Ctrl+Z` 原地恢复绑定与滚动 |
| `C5` | 嵌套裁剪与被裁区穿透 | 嵌套 `RectMask2D` 与 `UiImage.clip_children` 求交一致；被裁掉区域不绘制且不挡下层 `Underlay_StripBtn` 点击 |
| `C6` | 嵌套 `ScrollRect` 与滚轮防穿透 | 主导轴正确分流至对应层 `ScrollRect`；Game View 消费滚轮后不触发 Scene 相机缩放 |
| `C7` | `6.0 px` 物理拖拽消歧与收尾 | `< 6 px` 触发子按钮点击／子输入框聚焦；`>= 6 px` 立即取消子控件按下态并平滑滚动；视口外松手与失焦零粘连、零 `NaN` |
| `C8` | `UiInputField` 七态与水平滚移 | `Normal / Hovered / Focused / Selection / Preedit / Password / ReadOnly / Disabled` 视觉区分明确；长单行输入 `text_scroll_x` 自动跟随光标 |
| `C9` | 两段式 `Esc` 与快捷键隔离 | 聚焦打字或按 `Backspace/Delete/W/E/R` 不误操作编辑器；首按 `Esc` 回滚聚焦初快照并失焦（不触发 `on_submit`），次按 `Esc` 释放视口捕获 |
| `C10` | 外部点击不吞事件与双端交接 | 输入框聚焦时单次点击 `Confirm_Btn` 同帧完成失焦并触发按钮点击；Editor 搜索框／Inspector 与 Game View 输入框切换无双光标或串字 |
| `C11` | CJK `char` 截断与 `Preedit` 保护 | `Preedit` 显示内联下划线、隐藏 `Placeholder` 且不写 `text`；`Preedit("")` 取消保留焦点；`Commit` 严格按 Unicode `char` 配额截断且仅触发一次 `on_value_changed` |
| `C12` | `200 px` 窄栏与模块行数门禁 | `880 × 640` 窗口及 `200 px` 窄栏下字段自动切换堆叠／`2×2` 网格，零裁切重叠；`python scripts/check-arch.py` 全量通过 |

### 6.4 Windows 桌面会话真机输入法必检清单 (`IME-01 ~ IME-05`)

> [!WARNING]
> `--nographics` 无头验证只能注入合成的 `Ime::Preedit` / `Ime::Commit` 事件，**无法验证宿主操作系统输入法候选窗的真实屏幕坐标与系统级焦点交接**。在批次验证结算时，必须在具备真实桌面会话的 Windows 机器上开启系统自带中文输入法（如微软拼音）逐项完成以下 5 项真机实测并记录证据：

1. **`IME-01` 候选窗高分屏精准跟随**：分别在 Windows `100%` 与 `150%`（或 `200%`）显示缩放下运行编辑器进入 Play，聚焦 `Name_InputField` 键入 `"zhongwen"`，确认系统输入法候选框紧贴输入框内当前光标正下方，绝不漂移至屏幕左上角 `(0, 0)` 或右下偏移处。
2. **`IME-02` 内联合成态与中途 `Esc` 取消**：确认拼音未选词前框内显示带实线下划线的内联 `preedit` 文本且 `Placeholder` 隐藏；按一次 `Esc` 关闭系统候选框后，`Name_InputField` 依然保持聚焦闪烁光标，已有文本未被清空或污染。
3. **`IME-03` 真机中文词组超限截断**：先输入 `6` 个字符 `"测试A123"`（`character_limit = 8`），再用微软拼音输入并按空格选词提交四字词 `"中文输入"`，确认框内最终文本精确为 `"测试A123中文"`（`8` 个字符），无乱码、无崩溃。
4. **`IME-04` 候选窗打开时直接外部点击**：在微软拼音候选窗处于弹出状态时，直接用鼠标点击右侧 `Confirm_Btn` 以及点击左侧 Hierarchy 搜索框，确认候选窗干净收起、无幽灵残字飞入新焦点框，且 `Confirm_Btn` 当次点击直接生效。
5. **`IME-05` 面板缩放／黑边视口与多行换行跟随**：拖拽改变 Game View 停靠面板宽度产生上下或左右黑边，以及在 `MultiLineNewline` 输入框中按 `Enter` 换到第 2、3 行继续键入中文时，确认系统候选窗随新行 Y 坐标与黑边偏移实时同步移动。
