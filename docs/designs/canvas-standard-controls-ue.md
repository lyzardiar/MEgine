# Canvas 标准控件（Slider / Toggle / Dropdown）创建、编辑与运行反馈 UE 规格

- **任务编号**：`task_2ac27a5c`（前置界面 UE 设计与实现后走查基准）
- **正式系统规格**：[canvas-standard-controls.md](canvas-standard-controls.md)（`task_fe9cee2d`，Phase 2B）· [canvas-focus-navigation.md](canvas-focus-navigation.md)（`task_177ad0ca`）
- **关联界面基线**：[canvas-focus-navigation-ue.md](canvas-focus-navigation-ue.md) · [canvas-mask-scroll-input-ue.md](canvas-mask-scroll-input-ue.md) · [canvas-render-modes-and-input-ue.md](canvas-render-modes-and-input-ue.md)
- **源码衔接锚点**：[canvas_menus.rs](../../crates/me-editor/src/canvas_menus.rs) · [inspector_canvas_controls.rs](../../crates/me-editor/src/inspector_canvas_controls.rs) · [inspector_canvas_control_actions.rs](../../crates/me-editor/src/inspector_canvas_control_actions.rs)（严守 `scripts/check-arch.py` 单文件 `<= 600` 行门禁）

---

## 1. 设计目标、模块拆分、创建模板与 Hierarchy 微章

### 1.1 核心交互目标与架构拆分

本规格在已合入的 `RectMask2D / ScrollRect / UiInputField` 检视器框架（`3975d9a`）与已批准的焦点导航界面规范（`f144555`）之上，定义 **`UiSlider`**、**`UiToggle`**、**`UiToggleGroup`** 与 **`UiDropdown`** 的完整编辑器创建体验、联动单事务属性编辑、五态焦点视觉映射、瞬态顶层浮层逃逸／翻转／退出闭环以及 `200 px` 极窄栏适配。

鉴于 `inspector_canvas_controls.rs`（`363` 行）与 `inspector_canvas_control_actions.rs`（`350` 行）已承载前三类控件，新增标准控件界面代码必须拆入以下独立子模块（单文件严格 `<= 600` 行）：

| 模块路径 | 行数上限 | 职责边界 |
| --- | --- | --- |
| `crates/me-editor/src/inspector_standard_controls.rs` | `<= 420` 行 | 构建 `Fold_UiSlider`、`Fold_UiToggle`、`Fold_UiToggleGroup`、`Fold_UiDropdown` 四个折叠面板、选项分页列表、失效绑定自愈卡及 `iw < 260 px` 窄栏堆叠布局。 |
| `crates/me-editor/src/inspector_standard_control_actions.rs` | `<= 420` 行 | 处理三类跨字段／跨实体联动单事务提交、`FieldDrag` 连续拖拽预览合并、Hierarchy 拖拽校验、一键重建子节点及 `UiToggleGroup` 成员跳转。 |
| `crates/me-editor/src/headless_canvas_standard_controls.rs` | `<= 440` 行 | 承载 `--nographics --verify-canvas-standard-controls <dir>` 下的创建撤销、联动编辑、窄栏几何断言、异常收起与 33 步双端像素核验。 |

### 1.2 自绘与运行态非破坏性渲染三条铁律

1. **装饰子节点 `"::"` 冒泡约定**：所有按钮、拾取槽、复选组、选项行及恢复卡片内部的文本、图标与轴标子节点命名必须包含 `"::"`（如 `"Slot_SliderFill::PathText"`、`"DropdownOptRow_0::Label"`），确保点击准确冒泡至父级交互节点。
2. **细条与分隔线显式 `corner_radius: 0.0`**：运行态 `DropdownPopup` 右侧 `8.0` 逻辑宽内嵌滚动条轨道／滑块、`1 px` 选项分隔线以及编辑器 Inspector 紧凑滑轨（凡宽或高 `<= 4.0 px`）必须显式设置 `corner_radius: 0.0`，防止 `SDF_UI_WGSL` 默认圆角丢弃片元。
3. **非破坏性运行态覆盖原则**：`UiSlider` 对 `fill_rect / handle_rect` 的派生锚点、`UiToggle` 对未勾选 `graphic` 的绘制抑制、`UiDropdown` 对空图标 `caption_image` 的绘制抑制及瞬态 `DropdownPopup + Blocker`，**一律仅在 `CanvasFrame` / 绘制提取层生效，严禁改写持久化 `RectTransform`、`UiImage.color`、`SceneActive` 或在 `World` 增删瞬态实体**，确保 `Play -> Stop` 零脏标残留。

### 1.3 四处菜单创建入口与默认层级模板

在 [canvas_menus.rs](../../crates/me-editor/src/canvas_menus.rs) 的三处创建菜单（`GameObject > UI`、Hierarchy `+ > UI`、Hierarchy 右键 `UI`）与 `Add Component > UI` 同步注册以下入口：

| 入口分组 | 菜单项文案 | 固定 Action ID | 默认生成结构与单事务 Undo 行为 |
| --- | --- | --- | --- |
| 创建复合控件（3 处 `UI` 创建菜单） | `UI > Slider`<br/>`UI > Toggle`<br/>`UI > Dropdown` | `Menu_CreateUiSlider`<br/>`Menu_CreateUiToggle`<br/>`Menu_CreateUiDropdown` | • 若选中实体不在任何激活 `UiCanvas` 下，同批首项自动补建或复用 `Canvas (ScreenSpaceOverlay)`，再按上游规格 §2.5 两遍分配生成完整子树并回填跨节点 `CanvasEntityBinding`（整棵子树合为 **1 条 `SceneOp::SpawnCanvas` 事务**）：<br/>  1) `Slider (200×28)` $\to$ `Background` + `Fill Area / Fill` + `Handle Slide Area / Handle`（自动绑定 `fill_rect = Fill`, `handle_rect = Handle`, `target_graphic = Handle`）；<br/>  2) `Toggle (200×32)` $\to$ `Background / Checkmark` + `Label ("Toggle")`（自动绑定 `graphic = Checkmark`, `target_graphic = Background`）；<br/>  3) `Dropdown (220×40)` $\to$ `CaptionImage` + `CaptionText ("Option A")` + `Arrow`（预填 `["Option A", "Option B", "Option C"]`, `value = 0`, 自动绑定标题与主框底板）。<br/>• 创建后自动选中根控件并在 Hierarchy 展开一层。 |
| 单组件挂载（`Add Component > UI`） | `Slider`<br/>`Toggle`<br/>`Toggle Group`<br/>`Dropdown` | `AddComp_UiSlider`<br/>`AddComp_UiToggle`<br/>`AddComp_UiToggleGroup`<br/>`AddComp_UiDropdown` | • 同实体同类型组件已存在时菜单项置灰并提示 `"Already added"`。<br/>• 挂载 `Slider / Toggle / Dropdown` 时若实体无 `RectTransform`，在同一条 Undo 批次中自动升级补齐默认 `RectTransform`；`Toggle Group` 允许挂载于同画布任意容器实体。 |

### 1.4 Hierarchy 行内微章规范

沿用 [inspector_canvas_controls/appearance.rs](../../crates/me-editor/src/inspector_canvas_controls/appearance.rs) 的紧凑胶囊微章：

| 组件与状态 | 微章文案 | 语义色（底 / 边 / 字） | 触发条件 |
| --- | --- | --- | --- |
| `UiSlider` 正常 / 异常 | `Slider` / `!Slider` | 正常蓝 `#1A2E44/#61AFEF/#79C0FF`<br/>异常琥珀 `#3B2E1A/#D29922/#F2CC60` | `fill_rect` 或 `handle_rect` 存在 `Missing(#id)`、非法跨画布目标，或两者同时 `Unassigned` 时标 `!Slider`。 |
| `UiToggle` 正常 / 异常 | `Toggle` / `!Toggle` | 正常青绿 `#193226/#3FB950/#7EE787`<br/>异常琥珀 `#3B2E1A/#D29922/#F2CC60` | `graphic` 为 `Missing(#id)` 或存在 `InvalidToggleGroup` 时标 `!Toggle`。 |
| `UiToggleGroup` | `TGroup` | 紫灰 `#2B2144/#A371F7/#D2A8FF` | 实体挂载 `UiToggleGroup`（禁用时置灰 `#23272E/#4B5263/#7F8796`）。 |
| `UiDropdown` 正常 / 异常 | `Drop` / `!Drop` | 正常蓝 `#1A2E44/#61AFEF/#79C0FF`<br/>异常琥珀 `#3B2E1A/#D29922/#F2CC60` | `caption_text` 未绑定、`Missing(#id)` 或目标不含 `UiText` 时标 `!Drop`。 |

---

## 2. 组件 Inspector 字段布局、联动单事务撤销与异常自愈

所有面板统一采用 `component_header_checkable` 可折叠头部（`Slider / Toggle / Dropdown` 左侧复选框映射 `interactable`，`Toggle Group` 映射 `enabled`），所有实体引用槽统一复用 `Form::slot`（支持 Hierarchy 拖拽实时绿／红框校验、`[⌖]` 定位、`[×]` 清空，以及删除目标实体时保留 `Missing(#id)` 支持单次 `Ctrl+Z` 零人工重连）。

### 2.1 `UiSlider` Inspector（`Fold_UiSlider`）

| 分区 | 字段标签 | 固定 Widget ID | 控件形态与联动／校验规则 |
| --- | --- | --- | --- |
| 标题栏 | `Interactable` | `Chk_SliderHeaderInteractable` | 默认 `true`。Play 态实时关闭时若滑块正被拖拽或聚焦，当帧释放拖拽捕获并触发焦点恢复。 |
| 结构绑定 | `Fill Rect`<br/>`Handle Rect`<br/>`Target Graphic` | `Slot_SliderFill`<br/>`Slot_SliderHandle`<br/>`Slot_SliderTargetGraphic` | 同画布后代 `RectTransform`（`Target Graphic` 要求含 `UiImage`）。缺失子节点时展示自愈按钮 **`[Rebuild Missing Parts]` (`Btn_SliderRebuildParts`)**，单笔事务补齐标准 `Fill Area/Fill` 或 `Handle Slide Area/Handle`。 |
| 轴向与值域 | `Direction` | `Drop_SliderDirection` | `Left To Right` \| `Right To Left` \| `Bottom To Top` \| `Top To Bottom`。当对标准模板子树跨水平／垂直组切换方向时，在同一 `TransactionBatch` 内同步转置 `Fill / Handle` 轴向锚点。 |
| 轴向与值域 | `Min Value`<br/>`Max Value`<br/>`Whole Numbers` | `Input_SliderMin`<br/>`Input_SliderMax`<br/>`Chk_SliderWholeNumbers` | **【联动单事务 A】**：修改 `Min / Max` 或勾选 `Whole Numbers` 导致当前 `value` 被钳制或 `round()` 舍入时（如 `Max: 10 -> 5` 连带 `Value: 7.4 -> 5.0`），在同一笔 `TransactionBatch` 内原子提交新边界与新 `value`，一次 `Ctrl+Z` 同时还原 `(10.0, 7.4)`。<br/>• 当 `effective_max <= effective_min` 时，下方展开琥珀提示条 `Lbl_SliderDegenerateWarn`：`"Zero-span range (Max <= Min): value locked at Min, step = 0."` |
| 当前值与步长 | `Value`<br/>`Step Size` | `Slider_SliderValue`<br/>`Input_SliderValue`<br/>`Input_SliderStep` | • `Value` 提供可视化滑轨 + 数值框（接入 `FieldDrag`：按住拖动实时预览 Scene/Game 中的 `Fill` 与 `Handle` 位移，松手合并为 **1 条**事务；退化零跨度时滑轨置灰锁定）。<br/>• `Step Size` 默认 `0`；为 `0` 时右侧次级标签 `Lbl_SliderAutoStep` 只读显示推导值（`whole_numbers` 下 `"Auto: 1"`，浮点下 `"Auto: <10% span>"`）。 |
| 五态颜色与事件 | `Normal / Hovered / Pressed / Focused / Disabled`<br/>`On Value Changed (Single)` | `Color_SliderNormal` .. `Color_SliderDisabled`<br/>`Drop_SliderOnChanged`<br/>`Input_SliderTarget` / `Input_SliderPrefix` / `Input_SliderDecimals` / `Input_SliderScript` | 五态默认色对齐上游规格 §2.1.2（`Focused` 默认 `[0.88, 0.94, 1.0, 1.0]`）；事件下拉支持 `None` \| `Sync Text` \| `Set Sprite Alpha` \| `Script Callback`。 |

### 2.2 `UiToggle`（`Fold_UiToggle`）与 `UiToggleGroup`（`Fold_UiToggleGroup`）

| 面板 | 字段标签 | 固定 Widget ID | 控件形态与联动／自愈规则 |
| --- | --- | --- | --- |
| `Fold_UiToggle` | `Interactable`<br/>`Is On` | `Chk_ToggleHeaderInteractable`<br/>`Chk_ToggleIsOn` | **【联动单事务 B】**：当隶属有效启用态 `UiToggleGroup` 时，在 Inspector 勾选某成员 `Is On = true` 会将同组其余已勾选项置 `false` 的修改打包进**同一笔 `TransactionBatch`**，单次 `Ctrl+Z` 同步恢复全组勾选前状态；若 `!allow_switch_off` 且当前项为组内唯一勾选项，取消勾选时保持 `true` 并在状态栏提示 `"Active member cannot be switched off while Allow Switch Off is false"`。 |
| `Fold_UiToggle` | `Group`<br/>`Graphic`<br/>`Target Graphic` | `Slot_ToggleGroup`<br/>`Slot_ToggleGraphic`<br/>`Slot_ToggleTargetGraphic` | • `Graphic` 指向勾选图标（如 `Checkmark`），`is_on == false` 时仅在渲染提取层隐藏，Hierarchy 中 `Checkmark` 保持 `SceneActive(true)` 不变灰。<br/>• **`InvalidToggleGroup` 自愈卡**：当 `group` 为 `Missing(#id)`、跨画布或目标未挂 `UiToggleGroup` 时，槽位描红／琥珀框并展开诊断卡，提供 **`[Add ToggleGroup to Target]` (`Btn_ToggleAddGroupToTarget`)**（目标为同画布存活实体时）与 **`[Unbind Group]` (`Btn_ToggleClearGroup`)**。 |
| `Fold_UiToggle` | 五态颜色 + `On Value Changed (Boolean)` | `Color_ToggleNormal` .. `Color_ToggleDisabled`<br/>`Drop_ToggleOnChanged` | 事件支持 `None` \| `Sync Text (On/Off)` \| `Set Entity Active (Invert)` \| `Script Callback`。 |
| `Fold_UiToggleGroup` | `Enabled`<br/>`Allow Switch Off`<br/>`Group Members` | `Chk_ToggleGroupEnabled`<br/>`Chk_ToggleGroupAllowOff`<br/>`List_ToggleGroupMembers` | • 取消勾选 `Allow Switch Off` 时若当前组内全为 `false` 且存在激活成员，在同一事务内自动将先序第 `1` 项置 `true`。<br/>• 底部只读展示同画布已绑定成员列表（如 `● Toggle_Low  ○ Toggle_Med  ○ Toggle_High`），点击任意成员按钮 `Btn_GroupPing_<idx>` 直接在 Hierarchy 定位该开关。 |

### 2.3 `UiDropdown` Inspector（`Fold_UiDropdown`）

| 分区 | 字段标签 | 固定 Widget ID | 控件形态与联动／自愈规则 |
| --- | --- | --- | --- |
| 结构绑定 | `Caption Text`<br/>`Caption Image`<br/>`Target Graphic` | `Slot_DropdownCaptionText`<br/>`Slot_DropdownCaptionImage`<br/>`Slot_DropdownTargetGraphic` | `Caption Text` 必填（缺失时提供 **`[Create Caption Text]` (`Btn_DropdownCreateCaption`)** 一键补建）；`Caption Image` 可选（显示 `"None (Optional)"`，选中项无图标时自动跳过绘制）。 |
| 值与浮层参数 | `Value`<br/>`Placeholder`<br/>`Max Visible Items`<br/>`Item Height` | `Drop_DropdownValue`<br/>`Input_DropdownPlaceholder`<br/>`Input_DropdownMaxVisible`<br/>`Input_DropdownItemHeight` | • `options.is_empty()` 时 `Drop_DropdownValue` 只读置灰显示 `"-1 (Empty — Showing Placeholder)"`，主框实时预览 `Placeholder` 文案。<br/>• `Max Visible Items` 步进范围 `1..=32`（默认 `6`）；`Item Height` 范围 `>= 16.0`（默认 `32.0`）。 |
| 选项列表编辑器 | `Options (N / 1024)` + 分页增删调序 | `Btn_DropdownAddOpt`<br/>`Btn_DropdownOptPrev` / `Next`<br/>`Chk_DropdownOptInteractable_<i>`<br/>`Input_DropdownOptText_<i>`<br/>`Pick_DropdownOptSprite_<i>`<br/>`Btn_DropdownOptUp_<i>` / `Down_<i>` / `Del_<i>` | • 每页展示 `8` 条选项：左侧复选框直接配置条目级 `interactable`（取消勾选即生成禁用项如 `"Staff (Locked)"`），中部编辑文本与可选 Sprite 切片图标，右侧支持上下调序与删除。<br/>• **【联动单事务 C】**：增删、重排选项或修改当前选中项文本／图标时，在同一笔 `TransactionBatch` 内同步规范化 `value`（如删空置 `-1`、删末项钳制至 `N-1`）并刷新 `CaptionText` / `CaptionImage`，单次 `Ctrl+Z` 完整还原原列表、原索引与主框标题。 |
| 五态颜色与事件 | 五态颜色 + `On Value Changed (Int32)` | `Color_DropdownNormal` .. `Color_DropdownDisabled`<br/>`Drop_DropdownOnChanged` | 事件支持 `None` \| `Sync Text`（含 `Chk_DropdownSyncUseText` 切换输出索引值或选项文本）\| `Script Callback`。 |

---

## 3. 运行态五态焦点视觉映射、滑块消歧与开关交互反馈

### 3.1 标准控件焦点状态与五态乘算色映射矩阵

全部三类控件接入统一 `is_focusable` 准入与 `SelectableVisualState` 单调合成链 **`Disabled > Pressed > Focused > Hovered > Normal`**（未按下左键的指针 `Move` 仅改 `Hovered`，绝不抢夺 `focused_entity`，支持控件 $A$ `Focused` 与控件 $B$ `Hovered` 双态并存）：

| 视觉状态 | 触发条件 | `UiSlider` 视觉表现（默认 `target_graphic = Handle`） | `UiToggle` 视觉表现（默认 `target_graphic = Background`） | `UiDropdown` 主框视觉表现（默认 `target_graphic = Dropdown`） |
| --- | --- | --- | --- | --- |
| **`Normal`** | `interactable = true`，无悬停／聚焦／按压 | `Handle` 原色 `[0.94,0.96,1.0,1.0]`，`Fill` 按比例 $t$ 伸展 | `Background` 原色；`Checkmark` 当且仅当 `is_on` 时绘制 | 主框原色；显示选中项文本／图标（空列表显示 `Placeholder`） |
| **`Hovered`** | 指针悬停于有效命中区，非聚焦非按压 | `Handle` 乘 `[0.92,0.95,1.0,1.0]` 微亮反馈 | 勾选框与文字行悬停联动使 `Background` 微亮 | 主框底板微亮，`Arrow` 保持闭合向下朝向 |
| **`Focused`** | `focused_entity == Some(self)` 且非按压 | `Handle` 乘冷蓝焦点色 **`[0.88,0.94,1.0,1.0]`**，方向键／摇杆步进就绪 | `Background` 乘冷蓝焦点色 **`[0.88,0.94,1.0,1.0]`** | 闭合态主框乘冷蓝焦点色；展开态焦点锁定于宿主并激活列表游标 |
| **`Pressed`** | 左键按住捕获中，或确认键锁存／触发瞬间 | 拖拽 `Handle` 或轨道按住期间 `Handle` 乘暗色 **`[0.76,0.80,0.88,1.0]`** | 鼠标左键按住框内期间 `Background` 呈按压暗色 | 主框点击按下瞬间或浮层展开态主框保持按压／激活反馈 |
| **`Disabled`** | `interactable == false` | 乘 **`[0.55,0.55,0.58,0.65]`** 降权；**从 `Tab` 与四向焦点环中自动剔除**，忽略点击与键柄输入 | 乘禁用色降权（保留当前 `is_on` 勾选图标半透明可见但不可改），焦点环跳过 | 乘禁用色降权（若原处于展开态同帧立即收起），焦点环跳过 |

### 3.2 `UiSlider` 指针 `grab_offset`、`ScrollRect` 分流与键柄极值驻留

1. **手柄无跳变拖拽 vs 轨道直跳**：`Press(Left)` 落在 `Handle` 内时记录 `grab_offset`（按下帧 `0` 位移跳变，`0` 次伪回调）；落在 `Handle` 外轨道区时直跳至点击比例（夹具第 `1` 步中点直跳 `50.0`）。
2. **嵌套于正交 `ScrollRect` 内的拖拽仲裁**：直接按在 `Handle` 上立即由 `UiSlider` 独占捕获；按在轨道区且存在正交启用 `ScrollRect` 祖先时，在位移达到 `6.0 px` 帧按 $|\Delta_\parallel| \ge |\Delta_\perp|$ 锁定滑块或移交 `ScrollRect`（移交时取消滑块 `Pressed` 态且 `0` 次回调）。
3. **键柄步进与极值防逃逸**：聚焦滑块时，启用主轴方向输入（含 `Arrow*`、`DPad*`、左摇杆 `0.50 / 0.35` 迟滞及 `400 ms / 120 ms` 连发、`Home / End`）按方向加减 `effective_step`；当数值已达 `effective_min` 或 `effective_max`（如第 `6` 步 `Volume_Slider == 100` 再按 `ArrowRight`）时，**按键仍由滑块消费且触发 `0` 次回调，绝不越界跳往右侧邻居控件**；仅正交轴方向键（如水平滑块按 `ArrowUp / ArrowDown`，第 `7` 步）与 `Tab / Shift+Tab` 正常移出焦点。

### 3.3 `UiToggle` 单次上升沿切换与 `UiToggleGroup` 原子反馈

- **单次防连发**：键盘 `Space / Enter` 与手柄 `GamepadButton::South` 仅在首次物理按下 `just_pressed` 当帧翻转一次 `is_on`，忽略持续按住、`StepMs`、OS `KeyRepeat` 与 `KeyUp`（第 `15–16` 步）。
- **单选组视觉与回调原子序**：点击组内未勾选成员时，同帧在 `World` 原子写入旧项 `false` 与新项 `true`（画面绝不出现两枚勾号同亮或全灭闪烁），并严格按“第 2 步旧项 `false` $\to$ 第 3 步新项 `true`”顺序派发回调（第 `12` 步）。

---

## 4. `UiDropdown` 瞬态顶层浮层视觉、遮罩逃逸与全退出路径

### 4.1 瞬态浮层（`DropdownPopup` + `Blocker`）视觉解剖与翻转滚动

展开 `UiDropdown` 时，`CanvasRuntime` 在所属 `UiCanvas` 根平面顶层生成唯一 `OpenDropdownState`（彻底脱离外层 `RectMask2D`、`ScrollRect` 与 `UiImage.clip_children` 裁剪链）：

```text
+-----------------------------------+   <-- [Above 上翻模式: 当下方剩余 < H_ideal 且上方更大时 (步 27)]
|   Res_4                           | ▍
|   Res_5                           | ▍ <-- 右侧 8px 内嵌滚动条 (corner_radius: 0.0, 仅 S_max > 0 显示)
| > Res_6  (Highlighted 游标高亮底) | ▍
| ✓ Res_7  (当前选中勾号 + 游标)     | ▍
+-----------------------------------+
| Res_0                           ▲ |   <-- 宿主 Dropdown 主框 [600, 640, 860, 680]
+-----------------------------------+

======== Header_Mask (RectMask2D 底边 Y = 152) ========
| Sword                           ▲ |   <-- Masked_Dropdown 主框 [600, 104, 860, 144]
+-----------------------------------+   <-- 浮层跨越 Y = 152 遮罩底边完整置顶露出! (步 17..19)
| ✓ Sword                           |
| > Bow    (ArrowUp 跳过禁用项直达!) |   <-- 步 21: 从索引 3 按 ArrowUp 自动跳过索引 2 落于索引 1
|   Staff (Locked)  [禁用灰, 不可选] |   <-- 步 18: 点击禁用项不收起浮层、0 次回调
|   Dagger                          |   <-- 步 19: 点击遮罩外 (730, 260) 正常选中并遮挡底下 Under_Popup_Btn
+-----------------------------------+
  [ 全画布透明 Blocker: 点击 (910, 220) 独占吞没并收起浮层, 绝不穿透触发 Under_Popup_Btn (步 22) ]
```

- **浮层与条目视觉令牌**：
  - 浮层外框：填充 `[0.11, 0.13, 0.18, 0.98]`，`1 px` 描边 `#3E4656`，圆角 `6.0`，内边距 `popup_padding = 4.0`；内部列表视口独立推入单层 `popup_clip` 裁切半行滚动。
  - 可用条目（`option.interactable == true`）：高 `item_height`（默认 `32.0`），文字亮白 `[0.92, 0.95, 0.98, 1.0]`；当前 `value` 项左侧显示亮青勾号 `✓`；`highlighted_index` 游标项（鼠标悬停或键柄上下移动驱动）铺设高亮底色 `[0.22, 0.52, 0.96, 0.32]`。
  - **禁用条目（`option.interactable == false`）**：文字与图标降权为暗灰 `[0.55, 0.58, 0.64, 0.50]`，鼠标悬停不显示游标底色，键柄纵向导航自动跨越跳过（若全表禁用则 `highlighted_index = None`，允许展开查看与滚轮浏览，确认无动作）。

### 4.2 `UiDropdown` 全部 10 条退出与异常收起路径矩阵

| 路径编号与场景 | 触发输入或运行态异常条件 | 浮层状态与焦点归属 | `value`、回调与宿主捕获保证 |
| --- | --- | --- | --- |
| **E01 确认新选项** | 左键点击或按 `Enter / Space / South` 命中可用项 `i != old_value` | 立即收起（`open_dropdown = None`），焦点归还宿主 `Dropdown` | 更新 `value = i` 并同步主框标题／图标；**先打 `Canvas dropdown:` 再打 `state=Closed`**，派发 **`1` 次**回调（步 `19, 33`）。 |
| **E02 确认原选项** | 左键点击或确认当前已选可用项 `i == old_value` | 立即收起，焦点归还宿主 `Dropdown` | `value` 不变，仅打 `state=Closed`，派发 **`0` 次**回调。 |
| **E03 点击禁用选项** | 左键点击 `!option.interactable` 条目（如 `"Staff (Locked)"`） | **保持展开不退出**，原 `highlighted_index` 不变 | `value` 不变，无日志，**`0` 次**回调（步 `18`）。 |
| **E04 点击框外 `Blocker`** | 左键点击 `DropdownPopup` 之外任意位置 | `Blocker` 独占消费点击并收起浮层，焦点留驻宿主（或按外部规则处理） | **严禁穿透触发浮层或遮罩下方的 `Under_Popup_Btn`**（步 `22`）；保持原 `value`，`0` 次回调。 |
| **E05 取消键退出** | 展开态按 `Escape` 或手柄 `GamepadButton::East` 上升沿 | L3.5 独占消费并收起浮层，焦点归还宿主 `Dropdown` | 保持原 `value`（`0` 次回调）；Editor Play 下置 `cancel_consumed = true` **保持 `game_input.captured == true` 品红捕获框不灭**（步 `30`）。 |
| **E06 `Tab` 切焦退出** | 展开态按 `Tab` 或 `Shift+Tab` | 同帧先无副作用收起浮层，再沿 $L_{\text{tab}}$ 移焦至下一／上一可聚焦控件 | 保持原 `value`，仅打 `state=Closed`，`0` 次回调。 |
| **E07 空选项防展开** | `options.is_empty()`（`effective_value == -1`）时点击或按确认键 | **零展开**（不创建 `OpenDropdownState`） | 主框稳定显示 `placeholder_text`（如 `"No Saves"`），无日志，`0` 次回调（步 `25`）。 |
| **E08 宿主／祖先失活或禁用** | 展开中途宿主被删、`!interactable`、自身或祖先 `!SceneActive`、或脚本 `setDropdownOptions([])` 清空 | `layout_frame` 同帧立即回收浮层打 `state=Closed`，清除 `Blocker` | 保持原有效值（清空时规范化为 `-1`），`0` 次伪回调；宿主不可聚焦时同帧触发 `LastFocusSnapshot` 5 级焦点恢复。 |
| **E09 宿主被遮罩全裁或 `Resize`** | 父 `ScrollRect` 将宿主完全滚出裁剪区，或视口 `Resize(0, 0)` | 完全裁空或 `0×0` 视口同帧收起浮层；**非零 `Resize(960, 540)` 保持展开并实时重投影跟随主框** | 裁空／零视口收起触发 `0` 次回调；恢复非零视口后底层控件正常可点。 |
| **E10 窗口失焦、暂停与 `Stop`** | `WindowEvent::Focused(false)`、进入 `Pause` / `frozen(2)`、或点击 `Stop` | `Focused(false)` 与 `Stop` 立即回收浮层；`Pause` 保留静态浮层画面并冻结输入 | `Stop` 完整还原 `edit_snapshot`，**`scene_dirty == false`**。 |

---

## 5. `200 px` 极窄栏响应式布局与面板键盘流规范

沿用 [inspector_canvas_controls.rs](../../crates/me-editor/src/inspector_canvas_controls.rs) 的 `self.width < 260.0 px` 窄栏切换断点（覆盖 `1024 × 720`、`880 × 640` 窗口与 `200 px` 宽 Inspector）：

| 检视器区域 | 常规宽栏（`iw >= 260 px`） | 极窄栏（`200 px <= iw < 260 px` / `880 × 640`） | 几何下限保证 |
| --- | --- | --- | --- |
| 通用字段与实体拾取槽 | 左标签（`38%`）+ 右控件（`62%`）同行并排 | 标签置顶独占一行（`11 px` 次级灰），下方槽位框（路径中间省略保留末尾名与 `#id`）+ `[⌖][✕]` 占满整宽 | 数值框宽 `>= 64 px`，槽位框宽 `>= 120 px` |
| `UiSlider.Value` 预览行 | 滑轨与数值框同行组合 | 滑轨独占首行全宽，下方次行放置全宽精确数值框 `Input_SliderValue` | 拖拽与键入互不挤压 |
| `UiDropdown.Options` 条目行 | `[✓] [Text] [Sprite] [▲][▼][✕]` 单行横排 | 每项拆为紧凑双行卡片：首行 `[✓] #i` + `Text` + `[▲][▼][✕]`；次行全宽 `Sprite` 拾取器 | 调序与删除按钮 `20 × 22 px` 零重叠 |
| 自愈动作按钮与告警横幅 | 双列并排按钮（`chunks(2)`） | 自动切换为单列全宽按钮（`chunks(1)`），诊断文案按 `wrap_caption` 逐词折行 | 右缘留白 `>= 6 px`，零截断 |

---

## 6. 双端夹具核对、证据边界与 `SC-01 ~ SC-14` 走查清单

### 6.1 33 步双端闭环真值视觉对账摘要（`1280 × 720` 与 `960 × 540`）

基于上游规格 §6.2–§6.4 固定夹具 `assets/canvas-standard-controls/scenes/Main.mscene.ron`，实现后须在 `720p (1.0×)` 与 `540p (0.75×)` 下同时满足 **`29` 行确定性标准输出日志逐字一致**及终态累计回调计数 **`(Slider=8, Toggle=4, Dropdown=2, Button=1)`**：
- **滑块区（步 `1..11`）**：`Volume_Slider` 覆盖中点直跳 `50`、拖拽舍入 `88`、键盘／左摇杆（`0.85 -> 0.0`）／`DPadRight` 步进至 `100`、上界饱和消费不逃逸及正交 `ArrowDown` 离焦；`Degenerate_Slider [5, 5]` 全程 `0` 回调无 `NaN`；`VerticalMix_Slider` 覆盖 `BottomToTop` 逆投影与 `+0.0` 归零。
- **开关区（步 `12..16`）**：`Quality_Group` 切换到 `Toggle_High` 先关 `Low` 后开 `High`、重复点 `High` 拒绝关断；`Mute_Toggle` 长按 `Space` `500 ms` 仅上升沿翻转 `1` 次。
- **下拉遮罩逃逸与防穿透区（步 `17..23`）**：`Masked_Dropdown` 浮层跨越 `Header_Mask (Y=152)` 向下完整渲染，点禁用项 `"Staff (Locked)"` 不收起，点遮罩外 `"Dagger"` 正常选中，重开后 `ArrowUp` 跳过禁用项，点框外 `(910, 220)` 被 `Blocker` 吞没不误触 `Under_Popup_Btn`，收起后再点同坐标触发 `Under_Popup_Btn` `count=1`。
- **禁用、空选项与上翻滚动区（步 `24..33`）**：点击两枚禁用控件清空焦点；`Empty_Dropdown` 维持 `-1 ("No Saves")` 零展开；`Tab` 连续跳过两枚禁用控件落于 `BottomOverflow_Dropdown`；手柄 `South` 触发 `Open(Above)` 上翻，滚轮上下钳制 `[0.0, 192.0]`，手柄 `East` 取消收起，键盘连按 `ArrowDown` 触发 `ensure_item_visible` 滚动 `32 -> 64 -> 96 -> 128` 并由手柄 `South` 选中 `"Res_7"`。

### 6.2 无窗口离屏与原生桌面证据边界

> [!IMPORTANT]
> 严禁向 `docs/` 提交任何验证截图、日志或 JSON，所有验证产物统一输出至 `tmp/docs-artifacts/testing-batches/canvas-standard-controls/`。调用 `view_image` 抽检截图前须确认图片 `<= 250 KB` 且长边 `<= 1024 px`。

- **无窗口离屏自动化可证明范围（`--nographics --verify-canvas-standard-controls` + `me-player --canvas-event-script`）**：100% 覆盖四组件菜单创建与单步撤销、三类联动编辑单事务 `Undo/Redo`、删除子节点保留 `Missing(#id)` 重连、`200 px` 窄栏控件边界、`720p / 540p` 33 步全部键鼠滚轮手柄分支、遮罩逃逸与上翻像素、`Resize(0,0)` 与展开中途失活即时收起、以及拖拽＋展开中途执行 `Stop` 的 `scene_dirty == false` 还原。
- **独立 Windows 桌面会话待测边界（记入 `docs/testing-batches.md`）**：物理 Xbox / DualSense 手柄热插拔与摇杆微漂移、真实 `Alt+Tab` 切窗与跨 DPI 屏幕拖窗收起浮层、OS 原生键盘 Typematic 速率体感及有窗口多面板点击切换。

### 6.3 实现后界面审核逐项走查清单（`SC-01 ~ SC-14`）

| 编号 | 走查维度 | 通过判据 |
| --- | --- | --- |
| `SC-01` | 架构门禁与非破坏覆盖 | `python scripts/check-arch.py` 退出码 `0`（新增模块单文件 `<= 600` 行）；子标签含 `"::"` 点击零死区；细滚动条与分隔线显式 `corner_radius: 0.0`；运行态不改写持久化 `RectTransform`、`UiImage.color` 或 `SceneActive`。 |
| `SC-02` | 创建入口、模板与单步撤销 | `UI > Slider / Toggle / Dropdown` 与 `Add Component > UI` 正常可用；新建模板自动完成跨节点引用绑定，单次 `Ctrl+Z / Ctrl+Y` 完整撤销／重做整棵子树。 |
| `SC-03` | 三类联动编辑单事务 `Undo` | ① 收缩 `Slider` 值域或勾 `Whole Numbers` 连带钳制 `value`、② 勾选 `ToggleGroup` 成员连带关断旧成员、③ 增删重排 `Dropdown.options` 连带钳制 `value` 与刷新主框标题，每项均只需 **1 次 `Ctrl+Z`** 同步还原全部关联状态。 |
| `SC-04` | 失效绑定保留 `Missing` 与自愈 | 删除 `Fill`、`Handle`、`Checkmark`、`CaptionText` 或 `UiToggleGroup` 实体后槽位显示 `Missing(#id)`，单次 `Ctrl+Z` 自动无损重连；`InvalidToggleGroup` 按键去重仅报 `1` 次告警且自愈按钮可用。 |
| `SC-05` | 五态焦点视觉与禁用态跳过 | 三类控件准确呈现 `Disabled > Pressed > Focused > Hovered > Normal` 乘算色，支持悬停与焦点双态并存；`!interactable` 控件呈禁用灰、忽略点击，并在 `Tab` 与四向焦点环中被连续跳过（步 `24, 26`）。 |
| `SC-06` | `UiSlider` 拖拽、分流与零跨度 | 点击 `Handle` 保持 `grab_offset` 零跳变，点击轨道直跳；正交 `ScrollRect` 内按 `6 px` 主导轴准确分流；退化零跨度 `[5, 5]` 展示琥珀提示、零 `NaN`、零回调（步 `8`）；`-0.0` 规范化为 `+0.0`（步 `11`）。 |
| `SC-07` | 手柄摇杆迟滞、连发与极值驻留 | 左摇杆遵循 `0.50` 进入／`0.35` 退出迟滞与 `400 ms / 120 ms` 连发驱动滑块步进与下拉游标（步 `4, 5, 27, 30, 33`）；滑块抵达极值继续按同轴键保持消费不越界逃逸，按正交轴方向键正常离焦（步 `6, 7`）。 |
| `SC-08` | `UiToggle` 防连发与互斥三步序 | 按住 `Space / Enter / South` 仅首次上升沿切换 `1` 次（步 `15, 16`）；`UiToggleGroup` 跨项切换先提交双端新态，再按“旧项 `false` -> 新项 `true`”派发回调，`!allow_switch_off` 下禁关唯一勾选项（步 `12, 13`）。 |
| `SC-09` | 空选项 `Dropdown` 占位与零展开 | `options.is_empty()` 时有效 `value` 强制为 `-1`，主框显示 `placeholder_text`（`"No Saves"`）并隐藏 `CaptionImage`；点击或按确认键严格零展开、`0` 次回调（步 `25`）。 |
| `SC-10` | `Dropdown` 遮罩逃逸与禁用项跳过 | 位于 `RectMask2D / ScrollRect` 内的 `Masked_Dropdown` 展开浮层完整跨越父裁剪框置顶显示；条目级 `!interactable` 呈禁用灰、点击不收起不改值，键柄上下移动自动跳过禁用项（步 `17..21`）。 |
| `SC-11` | `Dropdown` 超界上翻与内嵌滚动 | 底部空间不足时自动触发 `Open(Above)` 上翻（步 `27`）；超 `max_visible_items` 时显示右侧 `8 px` 滚动条，滚轮独占消费并钳制 `[0, S_max]`，键柄导航自动执行 `ensure_item_visible`（步 `28..33`）。 |
| `SC-12` | `Blocker` 防穿透与全退出路径 | 点击浮层外由 `Blocker` 独占吞没收起，严禁同次点击穿透触发底下 `Under_Popup_Btn`（步 `22`）；`Esc / East` 收起浮层且在 Editor Play 下保持 `game_input.captured == true`；展开中途失活／裁空／`Resize(0,0)` 同帧干净收起。 |
| `SC-13` | `200 px` 极窄栏响应式布局 | 在 `1024×720`、`880×640` 及 `200 px` 宽 Inspector 下，四组件字段、拾取槽、滑轨与 `Options` 卡片自动堆叠折行，最小数值框 `>= 64 px`、槽位框 `>= 120 px`，零横向裁切重叠。 |
| `SC-14` | 双端日志同构与 `Play -> Stop` 还原 | `720p` 与 `540p` 下 Editor 与 `me-player` 输出完全相同的 `29` 行事件日志与终态计数 `(8, 4, 2, 1)`；浮层展开且滑块按住中途执行 `Stop` 后，场景组件值、撤销栈与 `scene_dirty == false` `100%` 还原。 |

---

## 7. Sprite Swap Inspector 图例（SS-04）

适用 `UI Button` 与 `Toggle`。目标、引用、状态和回退规则见 [功能规格 §7.1–7.4](canvas-standard-controls.md#7-button-与-toggle-的-spriteswap)。

### 7.1 模式与面板排布

在既有五态颜色字段的位置插入 `Transition` 下拉，选项为 `Color Tint` 和 `Sprite Swap`，默认 `Color Tint`。颜色模式在下拉后显示既有五态色块。换图模式在同一区域依次显示目标、状态槽、预览。Toggle 沿用原位的 `Target Graphic` 绑定槽，在其下就地显示目标诊断，换图区只读回显目标。沿用组件头、属性行、选择器、色块、次级文字、诊断色和焦点样式。两种模式都从过渡区域下方进入原有事件设置。

```text
UI Button
  Interactable  [✓]
  Transition    [Color Tint ▾]
  Normal        [色块]
  Hovered       [色块]
  Focused       [色块]
  Pressed       [色块]
  Disabled      [色块]
  On Click ()   [None ▾]
```

```text
UI Button
  Interactable  [✓]
  Transition    [Sprite Swap ▾]
  Target        Self / UI Image
  Sprite Slots
    Normal      [button.png ▾] [×]
    Hovered     [None (Empty) ▾] [×]
    Focused     [None (Empty) ▾] [×]
    Pressed     [None (Empty) ▾] [×]
    Disabled    [None (Empty) ▾] [×]
  Preview       [Hovered ▾]
  Actual Sprite [缩略图] button_base.png
  Fallback      Hovered · Empty → Author Sprite
  On Click ()   [None ▾]
```

```text
Toggle
  Is On           [✓]
  Group           [...]
  Graphic         [...]
  Target Graphic  [Background ⌖ ×]
  Transition      [Sprite Swap ▾]
  Target          Background / UI Image
  Off Slots (Shared)
    Normal        [switch.png / Idle #11 ▾] [×]
    Hovered       [None (Empty) ▾] [×]
    Focused       [None (Empty) ▾] [×]
    Pressed       [switch.png / Down #23 ▾] [×]
    Disabled      [None (Empty) ▾] [×]
  On Slots
    Normal        [switch.png / On #31 ▾] [×]
    Hovered       [None (Empty) ▾] [×]
    Focused       [None (Empty) ▾] [×]
    Pressed       [Missing Slice #27 ▾] [×]
    Disabled      [None (Empty) ▾] [×]
  Preview         [Off] [On ✓] [Pressed ▾]
  Actual Sprite   [缩略图] switch.png / Down #23
  Fallback        On Pressed · Missing Slice #27 → Off Pressed
  On Value Changed (Boolean) [None ▾]
```

普通宽度用现有双列属性行，Button 为一组五槽，Toggle 的 Off（共用）和 On 两组各五槽纵排。沿用标准控件 UE §5 的 `260 px` 窄栏断点。在 `200 px` 宽度下，标签在上，字段与清除按钮在下一行。Toggle 的 Off／On 开关与交互态下拉可分行，缩略图与实际结果名同组显示，原因独立折行。长资源名可省略，完整引用可通过现有悬停提示查看，切片 `#id` 和清除按钮保持可辨。Tab 按画面顺序进入下拉、槽选择器和可用的清除按钮，再进入预览控件。只读目标、缩略图和原因跳过 Tab，选项确认或 Esc 取消后焦点回到发起选择的字段。

### 7.2 槽位和图集切片选择

| 槽位内容 | 字段呈现 | 交互 |
| --- | --- | --- |
| 未配置 | `None (Empty)`，普通次级文字 | 可打开选择器，`×` 灰显 |
| 已配置、可用 | 单图 `button.png`，或切片 `switch.png / Down #23` | 可替换或清除 |
| 已配置、暂未就绪 | 保留引用名，显示 `Not Ready` | 可替换或清除，导入就绪后自动重求值 |
| 已配置、失效 | 复用现有诊断图标和描边，显示 `Missing Sprite`、`Missing Slice #27` 或 `Atlas Unavailable`，完整已存引用可悬停查看 | 可替换或清除，保留原引用供资源恢复 |

选择器复用 `UiImage` 的 Sprite 列表、分页、整图项和命名方式。例如多切片源文件列出 `switch.png / Whole Sprite #0`、`switch.png / Down #23` 与 `switch.png / On #31`，首项使用 `None (Empty)`，其语义与槽右侧 `×` 一致。确认选择才提交源 Sprite 的资产 GUID、兼容路径和稳定 `slice_id`。列表排序、页号和 UV 只用于当次选择或解析。资源重新打包后，预览用当前图集页和 UV 显示原来选中的切片。打开、分页和取消均为只读操作。

Button 只读回显 `Self / UI Image`。自身缺少 `UiImage` 时显示 `No Target · Add UI Image to this object`。Toggle 的目标必须是同一 Canvas 下有效的后代 `UiImage`，空绑定显示 `No Target · Assign Target Graphic`，删除目标、跨 Canvas、非后代或缺 `UiImage` 时在原绑定槽保留既有引用显示，并用 `Invalid Target Graphic` 说明校验失败。目标缺失或无效时槽位仍可编辑。

### 7.3 实际预览与回退

预览选择器覆盖 Button 的五态及 Toggle 的 Off／On × 五态，状态下拉按 `Normal / Hovered / Focused / Pressed / Disabled` 排列。首次进入默认 Normal，Toggle 的预览开关以当前 `Is On` 为初值，随后可独立选择十种组合。预览选择是当前检视器的临时状态，保持场景、Toggle 组、事件和撤销记录原样。实际 Sprite 使用与运行绘制相同的解析结果，按源切片比例显示缩略图，文字给出实际资产及切片 ID。原因行按尝试顺序列出失败节点和最后命中的来源，提示文字与缩略图同步刷新。

```text
200 px 窄栏 · Toggle（局部）

On Slots
Pressed
[Missing Slice #27 ▾] [×]
Preview
[Off] [On ✓]
[Pressed ▾]
Actual Sprite
[缩略图] switch.png
        Down #23
Fallback
On Pressed · Missing Slice #27
→ Off Pressed
```

| 预览条件 | Actual Sprite 与原因行 |
| --- | --- |
| 有效目标，首选槽有效 | 显示该槽切片与名称，来源为对应状态槽，省略 Fallback 行。 |
| Button Hovered 为空，作者图有效 | 显示作者图缩略图。 `Fallback · Hovered · Empty → Author Sprite`。 |
| Toggle On Pressed 无效，同态 Off Pressed 有效 | 显示 Off Pressed 切片。 `Fallback · On Pressed · Missing Slice #27 → Off Pressed`。On 槽仍显示原失效引用。 |
| Toggle On Pressed 未就绪，Off Pressed 为空 | 显示作者图结果。 `Fallback · On Pressed · Not Ready → Off Pressed · Empty → Author Sprite`。即使 Normal 槽已填，回退也限于 Pressed。资源就绪后显示原 On Pressed 切片。 |
| 已回退到作者图，作者 Sprite 为空或失效 | 原因行保留已尝试槽和 `Author Sprite`，结果区显示 `Author Sprite · None (Solid Quad)` 或 `Author Sprite · Missing`，预览沿用 `UiImage` 对应的纯色或缺图表现。 |
| 无有效替换目标 | 结果区显示 `No Target` 与目标诊断，无缩略图，场景按原规则绘制。 |
| Toggle 的 Graphic 与 Target Graphic 为同一图，预览 Off | 结果区显示 `Hidden · Graphic is Off`，无缩略图。预览 On 时按同态 On → Off → 作者图，使用作者 RGBA。独立 Graphic 的显隐和禁用乘色沿用功能规格 §7.2。 |

### 7.4 SS-04 无头回放检查表

| 步骤 | 通过条件 |
| --- | --- |
| 模式与布局 | Button 和 Toggle 分别从 Color Tint 切到 Sprite Swap，核对五槽／十槽、原有事件入口，以及常规宽度和 `200 px` 宽度下的字段、原因折行与可操作焦点。旧场景缺模式字段时首显 Color Tint。 |
| 目标提示 | 分别制造 Button 自身缺图、Toggle 无绑定或绑定无效、Toggle 同图 Off。观察 `No Target` 或 `Hidden` 与正常作者图回退的结果区差异。 |
| 选图与回退 | 为同一源图选择非首切片并核对 `#id`，依次替换、清除、注入失效切片及恢复资源。至少记录一个空槽回作者图、一个失效 On 槽回同态 Off、一个同态两槽都不可用回作者图的结果。每步同时对照槽值、实际图和原因，确认已填的异态 Normal 没有参与回退。 |
| 本地预览 | Button 五态和 Toggle 全十种组合逐项切换，含当前不可达状态。核对结果与共享解析规则一致，组件值和同组成员状态一致，回调与新增事务计数均为 0。 |
| 撤销与持久化 | 每次提交模式变更、选择／替换、清除分别新增 1 个场景事务，一次 Undo/Redo 恢复／重做对应操作并刷新实际预览。取消选择与重复确认原值新增事务数为 0。执行 Color Tint ⇄ Sprite Swap、RON 及当前 BIN 保存重载，检查两套配置及槽引用可恢复，序列化数据无预览状态。 |
