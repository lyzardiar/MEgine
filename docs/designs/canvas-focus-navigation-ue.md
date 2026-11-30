# Canvas 焦点配置、邻接可视化与多设备运行反馈 UE 规格

- **任务编号**：`task_d933a2a1`（前置界面 UE 设计与验收走查基准）
- **正式系统规格**：[canvas-focus-navigation.md](canvas-focus-navigation.md)（`task_177ad0ca`，Phase 2B）
- **关联界面基线**：[canvas-2d-editor-ue.md](canvas-2d-editor-ue.md) · [canvas-render-modes-and-input-ue.md](canvas-render-modes-and-input-ue.md) · [canvas-mask-scroll-input-ue.md](canvas-mask-scroll-input-ue.md) · [frame-debugger-ue.md](frame-debugger-ue.md)
- **代码核对基线**：`rewrite/v2`（严守 `scripts/check-arch.py` 单文件 `<= 600` 行门禁、`theme_ext::pk` 设计令牌与 `TransactionLog` 统一撤销栈）

---

## 1. 设计范围、模块切分与编辑器自绘防坑约束

### 1.1 核心交互目标

本规格以 [canvas-focus-navigation.md](canvas-focus-navigation.md) 为唯一底层状态机真值，定义以下六个维度的编辑器配置与运行态反馈契约：
1. **焦点与导航属性配置**：`Fold_Canvas` 的默认焦点与导航总开关、`Fold_UiButton` 的焦点色与自禁用测试动作、以及独立 `Fold_UiNavigation` 组件的五种模式与字段保真切换。
2. **显式邻接三通道拾取与 Scene 流向预览**：支持下拉分页拾取、Hierarchy 拖拽放入、Scene 2D 十字准星点选及非侵入式四向邻接／缺失断链辅助线。
3. **五级乘算色与双层文本输入反馈**：明确 `Disabled > Pressed > Focused > Hovered > Normal` 合成优先级、指针悬停与键盘焦点双态并存、单次确认按压锁存，以及 `UiInputField` 在 `Selected`、`Editing`、`Composing` 三子态下的光标与 IME 下划线差异。
4. **失效同帧恢复与 `ScrollRect` 自动露出**：定义删除、失活、禁用、改 `None` 与裁出视口时的同帧焦点接续视觉表现及导航触发的滚动最小平移对齐。
5. **`200 px` 极窄栏自适应与完整撤销重连**：保证 `880 × 640` 窗口及 `200 px` 极窄 Inspector 零裁切，落实删除被引用实体降级 `Missing(stable_id)` 与 `Ctrl+Z` 零人工重连。
6. **双夹具逐步核验与双层证据边界**：对齐 `LegacyWake`（`L0..L3`）与 `Main`（`S0..S46`）全部状态切换，划分无窗口离屏自动化与原生桌面外设实测的证据边界。

### 1.2 `me-editor` 单文件 `<= 600` 行拆分落位

当前工作区中 `inspector_2d.rs`（`471` 行）、`inspector_2d_actions.rs`（`511` 行）、`rect_tool.rs`（`558` 行）、`keyboard.rs`（`551` 行）与 `viewport_tabs.rs`（`519` 行）已接近 `600` 行软上限。新增 UI 与桥接逻辑必须拆入以下独立子模块：

| 新增或扩展模块 | 行数上限 | 职责边界 |
| --- | --- | --- |
| `crates/me-editor/src/canvas_nav_ui.rs` | `<= 360` 行 | 构建 `Fold_Canvas` 焦点配置区与 `CanvasFocusDiagBanner`、`Fold_UiButton` 新增 `Focused` 色块、`UiNavImplicitRow` 快捷入口、`Fold_UiNavigation` 四向槽及 `< 260 px` 窄栏折行堆叠布局。 |
| `crates/me-editor/src/canvas_nav_actions.rs` | `<= 340` 行 | 处理 `First Selected` 与 `select_on_*` 下拉分页生成、Hierarchy 拖拽校验、Scene 十字准星点选状态机及 `TransactionLog` 单步提交。 |
| `crates/me-editor/src/canvas_nav_gizmos.rs` | `<= 240` 行 | 在 Scene 视口（`view_id = 0`）绘制 `◆ 1st` 默认焦点徽标、自动几何预览线、`Explicit` 有向箭头、`Missing` 断链标记与 `Unassigned` 锁边符号。 |
| `crates/me-editor/src/game_nav_bridge.rs` | `<= 320` 行 | 封装 `game_live` / `game_captured` 门控、L1–L6 刷新与输入消费掩码裁剪、三级 `Escape`、`Shift+Space` 编辑态放行及宿主 `ime_cursor_area` 物理像素换算。 |
| `crates/me-editor/src/headless_canvas/focus_nav.rs` | `<= 420` 行 | 承载 `--nographics --verify-canvas-focus <dir>` 下的 Inspector 编辑、删除重连、`200 px` 窄栏几何检查与 `L0..L3` / `S0..S46` 离屏断言。 |

### 1.3 自绘控件与渲染管线三条铁律

1. **装饰子节点 `"::"` 冒泡约定**：所有按钮、拾取器、动作胶囊与状态横幅内部的图标、文本及折行续行节点，名称必须包含 `"::"`（如 `"CanvasFirstSelectedPickBtn::lbl"`、`"UiNavUpScenePickBtn::ic"`、`"CanvasFocusDiagBanner::help::line_1"`），确保 `me_ui` 指针命中准确冒泡至父级可点击控件。
2. **细几何体显式 `corner_radius: 0.0`**：`me_ui::UiStyle::default().corner_radius` 为 `6.0`。凡宽度或高度 `<= 4.0 px` 的节点——包括 **`UiInputField` 的 `2.0 px` 光标竖线**、**`1.5 px` IME `preedit` 下划线**、**选区高亮底框**、**`game_view::capture` 的 `1.5 px` 捕获边框**以及 **Scene 导航流向线段与箭头翼**——必须显式设置 `corner_radius: 0.0`（或提交 `OrderedQuad::solid(..., 0.0, clip)`），严禁因默认圆角导致 `SDF_UI_WGSL` 丢弃片元。
3. **`Game` 渲染目标纯净隔离**：Scene 导航流向线、默认焦点角标与故障横幅严禁绘入 `game_view`（`view_id = 2`）离屏渲染目标 `T`，确保 Editor `Game` 视口与独立 `me-player` 在相同场景和事件序列下逐像素一致。

---

## 2. Inspector 焦点配置、显式邻接拾取与 Hierarchy 诊断

### 2.1 创建菜单与组件挂载入口扩展

在 [canvas_menus.rs](../../crates/me-editor/src/canvas_menus.rs) 与 [inspector_2d.rs](../../crates/me-editor/src/inspector_2d.rs) 扩展以下入口：

| 入口位置 | 菜单文案 / 控件 | 固定 Action ID | 启用条件与单步事务行为 |
| --- | --- | --- | --- |
| `Add Component > UI` | `Navigation` | `Add2D_Navigation` | 目标实体未挂载 `UiNavigation` 时可点；若实体尚无 `RectTransform`，在同一笔 `TransactionBatch` 中补齐 `RectTransform::default()` 与 `UiNavigation::default()`。已挂载时置灰提示 `Already added`。 |
| `Fold_UiButton` / `Fold_UiInputField` 底部（当实体未挂载 `UiNavigation` 时） | `Navigation: Automatic (Implicit)` + `[Customize]` | `UiNavImplicitRow`<br/>`UiNavCustomizeBtn` | 只读展示隐式默认导航模式；点击 `UiNavCustomizeBtn` 提交单笔 `"Add UI Navigation"` 事务挂载 `UiNavigation::default()` 并自动展开 `Fold_UiNavigation`。 |
| `Fold_UiNavigation` 右上角菜单 | `[⋮]` $\to$ `Reset` / `Remove Component` | `CompMenu_UiNavigation`<br/>`UiNavResetBtn`<br/>`UiNavRemoveBtn` | `Reset` 恢复 `UiNavigation::default()`；`Remove Component` 移除显式组件回退至隐式 `Automatic`（均为单笔 `Edit::Navigation` 事务）。 |

### 2.2 三处 Inspector 面板布局示意

```text
v Canvas (Fold_Canvas)                     v UI Button (Fold_UiButton)
  Render Mode      [Screen Space - Overlay v]  [x] Interactable
  ...                                          Normal     [■ #FFFFFFFF]
  [x] Pixel Perfect                            Hovered    [■ #EBEFF8FF]
  Sort Order       [0                     ]    Focused    [■ #E0F0FFFF]  <-- 新增默认 [0.88, 0.94, 1.0, 1.0]
  [x] Send Navigation Events                   Pressed    [■ #C7D1E6FF]
  First Selected   [🎯 Start_Btn (#11)    v]   Disabled   [■ #8C8C94A6]
                   [Select] [Unbind]           On Click() [Set Button Interactable v]
                                                 Target Entity    [Volatile_Btn    ]
v UI Navigation (Fold_UiNavigation · Explicit)   [ ] Set Interactable
  Mode             [Explicit              v]   Navigation: Explicit (Configured below)
  Select On Up     [⊗ Missing (#99999)    v] [⌖] [✕]
  Select On Down   [None (Locked)         v] [⌖]
  Select On Left   [None (Locked)         v] [⌖]
  Select On Right  [🎯 ExplicitB_Btn (#22)v] [⌖] [Select] [✕]
  [x] Visualize Flow in Scene
  +------------------------------------------------------------------+
  | ⊗ FocusExplicitTargetMissing                                     |
  | 'Select On Up' target #99999 was deleted. Up input locks on self.|
  | [Clear Missing Slot]                                             |
  +------------------------------------------------------------------+
```

### 2.3 字段规格与固定 Widget ID 全表

#### 2.3.1 `Fold_Canvas` 新增导航属性（紧随 `CanvasSortOrder` 下方）

| 字段标签 | 固定 Widget ID | 控件类型 | 默认值与校验／提示规则 |
| --- | --- | --- | --- |
| `Send Navigation Events` | `CanvasSendNavToggle` | Checkbox | 默认 `true`。取消勾选时，下方动态追加说明行 `CanvasNavDisabledHint`（`"Keyboard & gamepad navigation muted on this Canvas; mouse click & text typing stay active."` · `pk::MUTED`）；Play 态实时关闭时若当前焦点隶属该画布，当帧触发失效恢复。 |
| `First Selected` | `CanvasFirstSelectedPickBtn`<br/>`CanvasPingFirstSelectedBtn`<br/>`CanvasClearFirstSelectedBtn` | `CanvasEntityBinding` 拾取槽 + `[Select]` + `[Unbind]` | 默认 `Unassigned`，槽内显示 `"None (Lazy Wake)"`。绑定有效存活实体时显示 `"<Name> (#<stable_id>)"` 并开放 `[Select]`（在 Hierarchy 展开并选中目标）与 `[Unbind]`（重置为 `Unassigned`）。 |
| 默认焦点状态卡 | `CanvasFocusDiagBanner` | 条件状态面板 | 仅当 `first_selected != Unassigned` 时渲染：<br/>• 满足 `is_focusable(T)`：绿字摘要 `CanvasFocusDiagBanner::ok`（`"✓ Default focus -> '<Name>' (#<id>)"` · `pk::OK`）。<br/>• `Missing(id)`：红框 `pk::ERR`，显示 `"⊗ FocusFirstSelectedInvalid — Entity #<id> was deleted."` + 按钮 `CanvasBindFirstFocusableBtn ("Bind First Focusable")` + `CanvasClearFirstSelectedBtn ("Clear")`<br/>• 目标存在但跨画布、无 `UiButton/UiInputField`、`!SceneActive`、`!interactable` 或 `NavigationMode::None`：琥珀色 `pk::WARN`，明确列出具体原因（如 `"⚠ '<Name>' (#<id>) has Navigation Mode = None; skipped on Play."`）+ `[Select]` + `[Clear]`。 |

#### 2.3.2 `Fold_UiButton` 新增焦点色与自禁用绑定

| 字段标签 | 固定 Widget ID | 控件类型 | 默认值与交互规则 |
| --- | --- | --- | --- |
| `Focused`（状态色） | `OpenColor_BtnFocus` | RGBA 色块按钮 | 默认 `[0.88, 0.94, 1.0, 1.0]`（`#E0F0FFFF`，与 `UiInputField.focused_color` 一致），排在 `OpenColor_BtnHover` 与 `OpenColor_BtnPress` 之间。打开调色板实时预览，关闭或确认时提交单笔 `Edit::Button`。 |
| `On Click ()` 扩展项 | `UiBtnActionPickBtn`<br/>`CanvasEdit_ActionTarget`<br/>`UiBtnActionInteractableToggle` | 下拉新增 `"Set Button Interactable"` + 目标名输入框 + 复选框 | 对应 `ButtonClickBinding::SetButtonInteractable { target_name, interactable }`（默认 `interactable = false`），供按钮自禁用或互锁菜单无脚本配置。 |

#### 2.3.3 `Fold_UiNavigation` 字段与模式显隐矩阵

切换 `UiNavModePickBtn` 时，**底层 `UiNavigation` 完整保留已填的 `select_on_up / down / left / right` 与 `wrap_around` 字段值**，仅按当前 `mode` 控制子行显隐：

| 控件节点 ID | `Automatic` | `Horizontal` | `Vertical` | `Explicit` | `None` | 交互与校验规则 |
| --- | --- | --- | --- | --- | --- | --- |
| `UiNavModePickBtn` | 显示 `Automatic` | 显示 `Horizontal` | 显示 `Vertical` | 显示 `Explicit` | 显示 `None` | `OpenMenu::CanvasPicker` 五选一，单笔 `Edit::Navigation` 事务。 |
| `UiNavWrapToggle` (`Wrap Around`) | 隐藏 | **显示**（默认 `false`） | **显示**（默认 `false`） | 隐藏 | 隐藏 | 开启后沿当前启用单轴末端无候选时，环绕至同轴最远端可聚焦控件。 |
| `UiNav<Dir>PickBtn`（`Up / Down / Left / Right` 四行） | 隐藏 | 隐藏 | 隐藏 | **全部显示** | 隐藏 | `Unassigned` 显示 `"None (Locked)"`（明确告知该方向按下保持原焦点不回退几何搜索）；`Entity` 显示 `"<Name> (#<id>)"`；`Missing(id)` 红框显示 `"⊗ Missing (#<id>)"`。 |
| `UiNav<Dir>ScenePickBtn` (`[⌖]`) | 隐藏 | 隐藏 | 隐藏 | **每行常驻** | 隐藏 | 激活 Scene 2D 十字准星点选目标控件；激活态高亮 `pk::PINK` 描边。 |
| `UiNav<Dir>PingBtn` / `UiNav<Dir>ClearBtn` | 隐藏 | 隐藏 | 隐藏 | 绑定非 `Unassigned` 时显示 | 隐藏 | `Select`（仅目标存活时显示）定位目标实体；`✕` 将该方向槽重置为 `Unassigned`。 |
| `UiNavNoneHint` | 隐藏 | 隐藏 | 隐藏 | 隐藏 | **显示** | `"Excluded from keyboard & gamepad focus; direct mouse click remains active."`（`pk::MUTED`）。 |
| `UiNavVisualizeToggle` (`Visualize Flow`) | 显示 | 显示 | 显示 | 显示 | 置灰隐藏 | 编辑器视图状态开关（存于 `EditorState`，不写入场景文件），控制 Scene 2D 邻接连线叠层。 |
| `UiNavDiagBanner` | 隐藏 | 隐藏 | 隐藏 | 存在异常槽时显示 | 被外部显式引用时提示 | 汇总列出 `Missing(#id)`（`pk::ERR` + `UiNavClearMissingBtn ("Clear Missing Slots")`）或指向 `!interactable` / `mode == None` 目标的就地告警（`pk::WARN`）。 |

### 2.4 显式邻接与默认焦点三通道拾取协议

1. **下拉列表拾取（`OpenMenu::CanvasPicker`）**：
   - 首项固定为 `CanvasPick_<PickerID>_none`：`First Selected` 文案为 `"None (Lazy Wake)"`；`UiNav<Dir>PickBtn` 文案为 `"None (Unassigned — Lock Direction)"`。
   - 候选过滤与标注：
     - `CanvasFirstSelectedPickBtn`：按场景层级先序列出**当前 `UiCanvas` 子树下**所有挂载 `UiButton` 或 `UiInputField` 的实体。
     - `UiNav<Dir>PickBtn`：列出**本场景全部有效 `UiCanvas` 下**挂载 `UiButton` 或 `UiInputField` 且 `entity != self_entity` 的实体（原生支持跨面板、跨画布显式跳转）。
     - 每项格式为 `"<EntityName> (#<stable_id>) · <Button|Input> · <Ready|Inactive|Disabled|Nav:None>"`，每页 `16` 项，复用 `CanvasPickerNext` / `CanvasPickerPrevious`。
2. **Hierarchy 拖拽放入（Drag-and-Drop）**：
   - 从 Hierarchy 拖拽实体行悬停到 `CanvasFirstSelectedPickBtn` 或 `UiNav<Dir>PickBtn` 矩形上时实时校验：
     - 合法目标（含 `UiButton` 或 `UiInputField`，且对 `First Selected` 隶属同画布、对 `select_on_*` 非自身）：槽位描绿框 `pk::OK`（`#2FBF71`），松开左键提交单笔绑定事务。
     - 非法目标（自身实体、纯空节点／相机、或 `First Selected` 跨画布）：槽位描红框 `pk::ERR`（`#F04D58`）并显示拒绝原因浮层，松开左键不修改原绑定。
3. **Scene 2D 十字准星点选（Eyedropper Pick）**：
   - 点击 `UiNav<Dir>ScenePickBtn`（`[⌖]`）进入 `NavTargetPickState { owner, direction }`，Scene 视口顶部中央展示半透明提示条 `"scene_view::nav_pick_banner"`：`"Picking Select On <Dir> for '<OwnerName>' — Click a UI Button / InputField or press Esc"`。
   - 鼠标在 Scene 2D 移动时，调用 `rect_tool::pick` 过滤出挂载 `UiButton | UiInputField` 且 `!= owner` 的候选控件，实时绘制源中心到候选框入口边的 `1.5 px` 翠绿预览线；左键点击完成绑定并退出拾取态，按 `Escape` 或右键无损取消。

### 2.5 Hierarchy 行内微章协同

在 [panels.rs](../../crates/me-editor/src/panels.rs) 的 `build_entity_row` 中沿用紧凑微章（优先级低于相机丢失等画布级致命故障，不挤压节点名）：
- `UiCanvas` 存在 `FocusFirstSelectedInvalid`：显示琥珀／红色微章 `"!First"`（`Missing` 用 `pk::ERR`，其余不可聚焦用 `pk::WARN`）。
- 挂载 `UiNavigation` 且 `mode == Explicit` 含任一 `Missing(id)` 槽位：显示红色微章 `"!Nav"`（`pk::ERR`）。
- 挂载 `UiNavigation` 且 `mode == NavigationMode::None`：显示暗灰微章 `"NoNav"`（`pk::MUTED`），方便排查“为何键盘跳不过去”。

---

## 3. Scene 2D 导航流向可视化与 Game 预览运行态反馈

### 3.1 Scene 2D 导航流向辅助线（`canvas_nav_gizmos.rs`）

当 Scene 处于 `2D` 模式且启用导航流向预览（勾选 `UiNavVisualizeToggle` 或激活 Scene 顶栏按钮 `SceneNavFlowBtn`）时，基于当前 `Scene` 视口 `CanvasFrame` 绘制只读叠加层（全部装饰节点名含 `"scene_view::nav_"` 且线段 `corner_radius: 0.0`）：

| 视觉元素 | 颜色与线型令牌 | 几何锚点与防遮挡规则 |
| --- | --- | --- |
| 默认焦点徽标 `◆ 1st` | 底 `pk::OK`（`#2FBF71`），字 `pk::WHITE` | 贴附于 `UiCanvas.first_selected` 目标框左上角外侧 `(x_min, y_min - 16)`，若与画布根标题重合则向右顺移避让。 |
| `Automatic / Horizontal / Vertical` 预演连线 | 青蓝实线 `pk::IC_CANVAS`（`#38BDF8`, `alpha = 0.72`, `1.5 px`）；`wrap_around` 环绕线用虚线 | 仅对**当前选中控件**绘制四向（或单轴）按 §3.5 闭式评分决胜出的唯一目标箭头，避免全画布网格线交叉成蜘蛛网；按住 `Alt` 时临时展开当前画布全部可聚焦控件的出边。 |
| `Explicit` 有效邻接箭头 | 翠绿实线 `pk::OK`（`#2FBF71`, `1.5 px`）+ 实心三角箭头 | 从源控件方向出口边中点连向目标控件中心偏入口侧；若 $A \leftrightarrow B$ 互指，两条有向线段沿法向各正交偏置 `+3.5 px`（右手侧通行），清晰区分双向往返与单向死路。 |
| `Explicit` `Missing(#id)` 断链警示 | 赤红实线 `pk::ERR`（`#F04D58`, `1.5 px`）+ 末端 `⊗ #<id>` | 从源控件对应出口边向外延伸 `22 px` 截断，直观标示原目标被删方向（如 `ExplicitA_Btn` 顶边外侧显示 `↑ ⊗ #99999`）。 |
| `Explicit` `Unassigned` 锁定边 | 琥珀短T型阻尼线 `pk::WARN`（`#F5A524`, `8 px` 宽） | 紧贴源控件对应出口边中点外侧 `3 px` 绘制 `┤ / ┴` 止挡符，表达“该方向显式锁定，按下不回退几何搜索”（如 `ExplicitA_Btn` 左边与底边）。 |

### 3.2 Game 预览与独立 Player 的五级视觉状态反馈

#### 3.2.1 `SelectableVisualState` 单调优先级与乘算色规则

`me-ui-bridge/src/canvas_draw.rs` 对所有交互底板（`UiButton` 宿主 `UiImage` 与 `UiInputField` 宿主 `UiImage`）严格执行以下单调优先级（排前状态无条件覆盖排后状态）：

$$\text{Disabled} > \text{Pressed} > \text{Focused} > \text{Hovered} > \text{Normal}$$

| 优先级 | 状态枚举 | 命中充要条件 | 默认乘算色（RGBA `0..1`） | 关键交互视觉保证 |
| --- | --- | --- | --- | --- |
| 1（最高） | `Disabled` | `interactable == false` | `[0.55, 0.55, 0.58, 0.65]` | 自禁用当帧（如 `S22` `Volatile_Btn`）立即变暗降权，绝不残留 `Pressed` 或 `Focused` 高亮。 |
| 2 | `Pressed` | `interactable == true` 且（指针左键捕获保持在控件内 $\lor$ `submit_pressed` 锁存指向该按钮） | `UiButton`: `[0.78, 0.82, 0.90, 1.00]` | 按下 `Enter / Space / South` 首帧（`S16`）即切入按压暗色；长按 `500 ms`（`S18`）与 OS `KeyRepeat`（`S17`）期间稳定保持无闪烁；释放帧（`S19`）退回 `Focused`。 |
| 3 | `Focused` | `interactable == true`、非 `Pressed`，且 `focused_entity == Some(self)` | **`[0.88, 0.94, 1.00, 1.00]`**（冷白冰蓝乘算） | `UiButton` 与 `UiInputField` 共享统一冷蓝焦点色调；旧场景未配 `first_selected` 首帧 `focused_entity == None`，全画布为 `Normal`，像素零差异。 |
| 4 | `Hovered` | `interactable == true`、非 `Pressed`、非 `Focused`，且 `hovered_entity == Some(self)` | `UiButton`: `[0.92, 0.95, 1.00, 1.00]` | **双态并存（`T02` / `S42`）**：鼠标仅移动悬停按钮 $B$ 时，$B$ 呈 `Hovered`，原焦点控件 $A$ 稳定维持 `Focused`，移动绝不抢焦。 |
| 5（最低） | `Normal` | 其余就绪可交互态 | `[1.00, 1.00, 1.00, 1.00]` | 点击空白区失焦后（`S44`）恢复纯原色。 |

#### 3.2.2 `UiInputField` 三层运行子状态视觉对比

为让用户在手柄／方向键导航与键盘打字之间零困惑切换，`UiInputField` 必须在视觉上明确区分 **`Selected`（仅导航驻留）**、**`Editing`（光标激活）** 与 **`Composing`（输入法预编辑）** 三种聚焦子状态：

```mermaid
stateDiagram-v2
    [*] --> Normal
    Normal --> Selected: "方向键 / D-Pad / 左摇杆 / 首帧 first_selected 落入"
    Normal --> Editing: "鼠标左键点击释放 (< 6px) 或 Tab / Shift+Tab 落入"
    Selected --> Normal: "四向方向键 / D-Pad / 左摇杆直接穿过离开"
    Selected --> Editing: "按 Enter / Space / South 或直接键入字符 / 非空 Preedit"
    Editing --> Selected: "SingleLine 按 Enter 提交 (on_submit) 或按 Esc/East 第2级回滚"
    Editing --> Composing: "收到非空 Ime::Preedit(s, cursor)"
    Composing --> Editing: "Ime::Commit(s) 按剩余 char 配额截断上屏 / 或按 Esc/East 第1级清拼音"
    Editing --> Normal: "Tab / Shift+Tab 跳往邻项 或 鼠标点击外部控件 / 空白"
    Composing --> Normal: "鼠标点击外部控件(不吞点击) / 窗口失焦 / 节点失效"
```

| 子状态 | 底板乘算色 | 插入光标竖线（Caret） | 选区、占位符与 IME 下划线 | 方向键与 `Escape` 行为 |
| --- | --- | --- | --- | --- |
| **`Selected`**（`editing = false`） | `focused_color`（`[0.88, 0.94, 1.0, 1.0]`） | **隐藏（不绘制光标）** | 无选区；若 `text` 为空则正常显示 `Placeholder`；`ime_allowed = false`。 | 四向方向键／手柄直接移向邻接控件（`S28 -> S29` 绝不卡死）；`Enter / Space / South` 激活 `Editing`。 |
| **`Editing`**（`editing = true, !composing`） | `focused_color` | **显示 `2.0` 逻辑单位宽实心竖线**（`corner_radius: 0.0`，`530 ms` 周期闪烁，按键或移标重置常亮） | 选区底色 `[0.24, 0.52, 0.96, 0.38]`（`corner_radius: 0.0`）；`text` 非空时隐藏 `Placeholder`；`ime_allowed = true`。 | **L3 独占消费** `Arrow* / Home / End` 移动光标（`S35`）；`Escape` 执行**第 2 级取消**回滚 `original_text` 并退回 `Selected`（`S41`）。 |
| **`Composing`**（`editing = true, composing`） | `focused_color` | 位于 `preedit` 内部游标处常亮 | 在插入点内联渲染 `preedit` 串，其下方绘制 **`1.5 px` 高亮青实线下划线**（`#38BDF8`, `corner_radius: 0.0`）；**强制隐藏 `Placeholder`**。 | **L2 独占吞没** `Enter / Tab / Arrow*`（`S37`）；`Escape` 执行**第 1 级取消**仅清 `preedit` 退回 `Editing`（`S38`）。 |

### 3.3 Editor `Game` 视口捕获框、三级 `Escape` 与高分屏 IME 定位

1. **视口捕获框与三级 `Escape` 视觉反馈（`viewport_tabs.rs` + `game_nav_bridge.rs`）**：
   - 当 `game_captured(state)` 为真时，`game_view` 四周保持 `1.5 px` 品红内描边 `"game_view::capture"`（`pk::PINK`, `corner_radius: 0.0`）。
   - 在输入框 `Composing` 按第 1 次 `Escape`（`S38`，清拼音退 `Editing`）及在 `Editing` 按第 2 次 `Escape`（`S41`，回滚文本退 `Selected`）时，`CanvasNavOutput.cancel_consumed == true`，**`game_input.captured` 保持 `true`，品红捕获框不消失**；仅当已无任何 `Editing` 控件时再按 `Escape`（第 3 级），才调用 `release_game_input()` 熄灭品红捕获框并将 `focused_entity` 清为 `None`。
2. **`GameStatsOverlay` 零侵入焦点读数**：
   - 开启 `GameStatsBtn ("Stats")` 时，在浮层底部追加只读行 `"GameStats::focus"`，实时展示 `Focus: Start_Btn (Selected)`、`Focus: Nickname_Input (Composing)` 或 `Focus: None`，不在关闭 `Stats` 时向画面叠加任何文字。
3. **宿主窗口 `ime_cursor_area` 高分屏与黑边换算**：
   - `CanvasRuntime` 在 `CanvasNavOutput.ime_request.cursor_area_px` 中输出当前光标（或 `preedit` 游标）在当前 `CanvasView` 裁剪与投影变换后的**宿主窗口物理像素矩形 `[phys_x, phys_y, phys_w, phys_h]`**（已含 `CanvasScaler` 缩放、Camera / `PixelPerfect` 黑边偏移及 Editor `game_view.x / y` 面板偏移）。
   - 宿主窗口（Editor 与 `PlayerWindowApp`）除以 `sf = window.scale_factor()` 转为 `LogicalPosition::new(phys_x / sf, phys_y / sf)` 与 `LogicalSize::new((phys_w / sf).max(2.0), (phys_h / sf).max(16.0))` 下发至 `window.set_ime_cursor_area`，在 `100% / 150% / 200%` DPI、面板拖拽停靠与 `ScrollRect` 滚动当帧即时同步。

---

## 4. 焦点失效同帧恢复与 `ScrollRect` 自动露出规范

### 4.1 六类焦点失效的同帧视觉接续

每帧布局收敛后，若当前 `focused_entity` 发生销毁、`!SceneActive`、`!interactable`（如 `S22` 自禁用）、所属画布相机失效、非指针编辑态下切为 `NavigationMode::None` / `!send_navigation_events`，或被遮罩／滚动视口完全裁出（`clipped_screen_rect == None`，如 `S25` 滚轮滚出）：
1. **即时清理无残留**：同帧立即清除挂起的 `SubmitLatch`（按钮不闪回触发点击）与 `Editing / Composing`（丢弃未提交 `preedit`、**保留已提交 `text`**、关闭宿主 IME）。
2. **5 级恢复链同帧落焦**：同帧按 `LastFocusSnapshot` 依次查找：① 同父紧邻后继可聚焦兄弟 $\to$ ② 同父紧邻前驱可聚焦兄弟 $\to$ ③ 同画布距 `last_center` 欧氏距离最近可聚焦控件 $\to$ ④ 最高优有效画布 `first_selected` $\to$ ⑤ `None`。视觉上旧控件失焦与新替代控件呈现 `focused_color` 在**同一帧画面内原子完成**，零空窗闪烁。

### 4.2 `ScrollRect` 聚焦自动露出（Auto-Reveal）交互边界

| 触发通道 | 目标子项可见度 | `ScrollRect` 滚动与同帧重绘行为 |
| --- | --- | --- |
| **键盘／手柄导航落焦**（含唤醒、`Tab`、四向／连发、`Explicit` 跳转、失效恢复） | **部分可见**（`clipped_screen_rect` 面积 `> 0`，但节点局部外接框越出扣除 `RectMask2D.padding` 后的 `viewport` 窗口） | 沿启用态祖先 `ScrollRect` 自内向外求最小边缘对齐平移量 $(\delta_x, \delta_y)$，钳制更新 `content.anchored_position` 与 `normalized_position`，**当帧立即重跑一次 `layout_frame`**，使焦点乘算色、文本裁剪与 `ime_cursor_area` 同帧精准对齐视口内缘。 |
| **键盘／手柄四向几何搜索** | **完全位于裁剪区外**（交集面积 `== 0`，如初态 `ScrollItem_Hidden`） | 不进入自动几何候选集（`S24` 按 `ArrowDown` 焦点稳定停留在 `ScrollItem_0`）；待滚轮或拖拽将其滚入可见区后再参与候选与恢复（`S25`）。 |
| **鼠标左键直接点击** | 部分可见且点击点落在可见裁剪区内 | **严禁触发自动露出平移**，保持列表静止，确保 `Press` 与 `Release` 落在同一屏幕像素位置完成稳定点击或光标定位。 |

---

## 5. `200 px` 极窄栏响应式布局与撤销／重做事务规范

### 5.1 多档窗口与 `200 px` Inspector 极窄栏规则

统一复用 `insp_widgets::inspector_available_width(tree, body)`，以 **`iw < 260.0 px`** 为窄栏切换断点（覆盖 `1024 × 720`、`880 × 640` 最小窗口及手动收窄至 `200 px` 的 Inspector）：

| 界面区域 | 宽栏态（`iw >= 260 px`，如 `1600 × 900`） | 极窄栏态（`200 px <= iw < 260 px` / `880 × 640`） | 硬性几何下限断言 |
| --- | --- | --- | --- |
| 通用属性行 | 左侧标签（`38%`）+ 右侧控件（`62%`）单行并排 | 调用 `canvas_binding_ui::property_row`：标签置顶独占一行（`11 px`），控件行占满 `100%` 可用宽 | 全部数值框宽 `>= 64 px`，拾取框宽 `>= 140 px` |
| `First Selected` 绑定行 | 拾取框与 `[Select]` `[Unbind]` 同行横排 | 拾取框独占首行（超长名称中间省略保留 `#id`），`[Select]` `[Unbind]` 自动折入下一独立动作行 `CanvasFirstSelectedActions` | 按钮高 `24 px`，可点宽 `>= 48 px`，零横向溢出 |
| `Fold_UiNavigation` `Explicit` 四向槽 | 每行左标签 `Select On Up` + 右侧 `[Picker] [⌖] [Select] [✕]` | 标签置顶 `"Select On Up"`；主行放 `[Picker (flex_grow: 1)]` + `[⌖ (24×24)]`；已绑定时的 `[Select]` `[✕]` 沉降为紧凑次行 `UiNav<Dir>Actions` | `[⌖]` 按钮固定 `24 × 24 px` 不被挤压变形 |
| 诊断横幅与次级提示 | 单行或宽幅折行展示 | 统一调用 `wrapped_label(..., wrap = (iw - 20.0).max(120.0))` 按词折行，续行命名为 `<ID>::line_<k>` | 文本右缘 `<= body.right - 6 px`，严禁尾部截断丢义 |
| Scene 顶栏流向开关 `SceneNavFlowBtn` | 显示图标 + `"Nav Flow"` | Scene 工具栏紧凑态下缩略为纯图标按钮 `ic::COMPASS`（`22 × 22 px`）并保留悬浮说明 | 不挤出右侧 `Scene2DBtn` 与 Gizmo 按钮 |

### 5.2 撤销／重做（Undo / Redo）与 Play／Stop 事务隔离全表

所有持久化配置修改统一通过 `canvas_ops::edit_components` 记入 `me_scene::TransactionLog`；运行态交互严格驻留 `CanvasRuntime` 内存：

| 操作场景 | 事务名称与 `SceneOp` 粒度 | `Ctrl+Z`（Undo）精确行为 | `Ctrl+Y`（Redo）精确行为 |
| --- | --- | --- | --- |
| 切换 `Send Navigation Events` 或改绑／清空 `First Selected` | 单笔 `"Edit Canvas Navigation"`（`Edit::Canvas(Some(UiCanvas))`） | 恢复原布尔值或原 `RuntimeCanvasEntityBinding`（含 `Entity` / `Unassigned` / `Missing`） | 重新应用新绑定，立即刷新 `CanvasFocusDiagBanner` |
| 调整 `UiButton.focused_color`（含调色板连续拖拽） | 拖拽过程仅改预览草稿；松手／关闭提交 **1 笔** `"Edit Button Focused Color"`（`Edit::Button`） | 一次 `Ctrl+Z` 直接回到拖色前的原 `focused_color`，不产生数十条碎片事务 | 恢复确认后的新 `focused_color` |
| 挂载 `UiNavigation`（`Add2D_Navigation` 或 `UiNavCustomizeBtn`） | 单笔 `"Add UI Navigation"`（无 `RectTransform` 时同批含 `Edit::Rect(Some(..))` + `Edit::Navigation(Some(..))`） | 移除 `UiNavigation`（及同批自动补齐的 `RectTransform`），回退至 `UiNavImplicitRow` | 重新挂载并展开面板 |
| 切换 `NavigationMode`（如 `Explicit` $\to$ `Automatic`） | 单笔 `"Change Navigation Mode"`（`Edit::Navigation`），**保留四向槽与 `wrap_around` 原值** | 切回 `Explicit` 时，原先配置的全部 `select_on_*` 槽位 `100%` 原样重现 | 再次切至目标模式 |
| 绑定／点选／清空 `select_on_up/down/left/right` 或点 `[Clear Missing Slots]` | 单笔 `"Bind Explicit Navigation"` / `"Clear Missing Navigation"`（`Edit::Navigation`） | 恢复修改前的四向绑定槽（含恢复原 `Missing(stable_id)` 态） | 重新应用新目标或清空结果 |
| **删除被引用控件实体 $T$（核心重连闭环）** | 扩展 `RemovedEntity::remove`：在**同一笔删除事务**内扫描全场景 `UiCanvas.first_selected` 与 `UiNavigation.select_on_*`，将命中 $T$ 的槽原子降级为 `Missing(stable_id)` 并记录反向引用列表 | **单次 `Ctrl+Z` 恢复实体 $T$ 的同时，自动将全部对应 `Missing(stable_id)` 无损重连回 `Entity { entity: restored, stable_id }`**，红框报错与 `!Nav / !First` 微章当帧消失 | 单次 `Ctrl+Y` 再次销毁 $T$ 并将上述引用槽同步降级回 `Missing(stable_id)` |
| **进入 `Play` 执行 `S0..S46` 后点击 `Stop`** | **产生 `0` 条 `TransactionLog` 记录** | `Stop` 从 `edit_snapshot` 完整还原 `Volatile_Btn.interactable == true`、`Clip_Scroll` 顶对齐 `n_y = 1.0`、`Nickname_Input.text == ""`、全部 Echo 初值、`focused_entity = None`、`scene_dirty == pre_play_dirty`；随后按 `Ctrl+Z` 准确撤销进 Play 之前的最后一次作者编辑 | 按 `id_map` 重绑后的作者编辑正常重做 |

---

## 6. 正式夹具逐步走查对照、证据边界与 `FN-01 ~ FN-14` 验收清单

### 6.1 双夹具（`LegacyWake` `L0..L3` + `Main` `S0..S46`）界面状态与视觉反馈核对表

基于正式规格 §7.2–§7.3 的固定夹具（`1280 × 720` 参考分辨率，缩放态 `960 × 540` = `0.75×`），实现后逐阶段核对以下 **状态机真值 × 视觉像素表现 × 宿主捕获态**：

| 夹具与步骤区间 | 注入输入摘要 | 焦点与子状态转移真值 | 画面视觉反馈与宿主捕获核对点 |
| --- | --- | --- | --- |
| **`LegacyWake` `L0`** | 首帧布局收敛（`first_selected = Unassigned`） | `None (None)` | `WakeAlpha_Btn` 与 `WakeBeta_Btn` 均呈 `normal_color`，无光标、无 IME；**首帧像素与历史版本 `diff == 0`**。 |
| **`LegacyWake` `L1..L3`** | `ArrowRight` $\to$ `ArrowRight` $\to$ `Space` | `None` $\to$ `WakeAlpha_Btn` $\to$ `WakeBeta_Btn (Selected)` | `L1` 正向唤醒落 `WakeAlpha_Btn` 呈 `focused_color` 且当帧停止不连跳；`L2` 右跳 `WakeBeta_Btn`；`L3` 触发 `Wake_Echo = "Beta:1"`（点击=`1`）。 |
| **`Main` `S0..S5`**<br/>默认焦点、对称同分与 `Tab` 互逆 | 首帧 $\to$ `Space` $\to$ `Down` $\to$ `Down` $\to$ `Tab` $\to$ `ShiftTab` | `Start_Btn` $\to$ `Hub_Btn` $\to$ **`TieLeft_Btn`** $\to$ `TieRight_Btn` $\to$ `TieLeft_Btn` | `S0` `Start_Btn` 首帧即呈 `focused_color`；`S1` `Action_Echo = "Start:1"`；`S3` 左右候选同为 `score = -114.0, d2 = 24400.0`，凭 `x_min = 120 < 320` 击败 `sibling_index` 更小的 `TieRight_Btn`；`S4/S5` 同行带 `Tab` / `Shift+Tab` 严格互逆。 |
| **`Main` `S6..S12`**<br/>左摇杆迟滞与 `400 ms` 连发 | `Stick(0, 0.62)` $\to$ `Stick(0, 0.42)` $\to$ `Stick(0, 0.20)` $\to$ `DPadDown` $\to$ `DPadRight(down)` + `StepMs(400)` + `up` | `Hub_Btn`（保持 3 步）$\to$ `TieLeft_Btn` $\to$ `TieRight_Btn` $\to$ `ExplicitA_Btn` | `S7` `0.42` 落在 `[0.35, 0.50)` 迟滞带稳态保持 `Hub_Btn`，绝不二次跳回 `Start_Btn`；`S10` 按下首帧立移 `TieRight_Btn`，`S11` 满 `400 ms` 触发第 2 跳跨容器落入 `ExplicitA_Btn`。 |
| **`Main` `S13..S15`**<br/>`Explicit` 锁死与缺失去重 | `ArrowLeft` $\to$ `ArrowUp` $\to$ `ArrowRight` | `ExplicitA_Btn`（锁死 2 步）$\to$ `ExplicitB_Btn` | `S13` `left = Unassigned` 锁死不动（绝不回退几何跳回 `TieRight_Btn`）；`S14` `up = Missing(99999)` 锁死并输出 **恰好 1 条** `Canvas nav-missing: entity="ExplicitA_Btn" dir=Up target_id=99999`；`S15` 单步跳转 `ExplicitB_Btn`。 |
| **`Main` `S16..S20`**<br/>单次确认 5 步防连发／防并发 | `KeyDown(Enter)` $\to$ `KeyRepeat(Enter)` $\to$ `StepMs(500)` $\to$ `[South(down), KeyUp(Enter)]` $\to$ `South(up)` | 全程保持 `ExplicitB_Btn (Selected)` | `S16..S18` 按钮连续呈现 **`pressed_color`** 且点击增量恒为 **`0`**；`S19` 忽略并发 `South`、响应原锁存源 `KeyUp(Enter)` 恢复 **`focused_color`** 并精确输出 `ExplicitB:1`（累计点击=`2`）；`S20` 松开 `South` 零二次触发。 |
| **`Main` `S21..S27`**<br/>自禁用与滚出遮罩同帧恢复 | `Down` $\to$ `Enter` $\to$ `Left` $\to$ `Down` $\to$ `Wheel(-8)` $\to$ `Right` $\to$ `Right` | `Volatile_Btn` $\to$ **`FallbackSibling_Btn`** $\to$ `ScrollItem_0`（保持）$\to$ **`ScrollItem_Hidden`** $\to$ `FallbackSibling_Btn` $\to$ `Apply_Btn` | `S22` 点击使 `Volatile_Btn` 变 `disabled_color`，**同帧**第 1 级恢复高亮 `FallbackSibling_Btn`；`S24` 被遮罩全裁的 `ScrollItem_Hidden` 不入候选；`S25` 滚到底使 `ScrollItem_0` 裁空，**同帧**恢复至滚入 `[120, 592, 280, 648]` 的 `ScrollItem_Hidden`。 |
| **`Main` `S28..S35`**<br/>输入框路过 vs 编辑态光标优先 | `Up` $\to$ `Down` $\to$ `Up` $\to$ `Enter` $\to$ `Text("Hero")` $\to$ `Enter` $\to$ `Enter` $\to$ `ArrowLeft` | `Nickname_Input (Selected)` $\leftrightarrow$ `Apply_Btn` $\to$ `Editing` $\to$ `Selected` $\to$ `Editing` | `S28..S30` `Selected` 态仅底板变 `focused_color`、**无光标竖线**，方向键自由进出；`S31` `Enter` 出现 `2 px` 光标；`S33` 提交 `Sub:Hero` 退回无光标 `Selected`；`S35` `Editing` 下 `ArrowLeft` 仅将光标移至 `"Her\|o"`，不跳走焦点。 |
| **`Main` `S36..S41`**<br/>IME 独占拦截、中文配额截断与两级 `Esc` | `ImePreedit("zhang")` $\to$ `[Enter, Tab]` $\to$ `Escape` $\to$ `ImePreedit("zhang")` $\to$ `ImeCommit("张三丰李四王五")` $\to$ `Escape` | `Composing`（保持）$\to$ `Editing` $\to$ `Composing` $\to$ `Editing` $\to$ **`Selected`** | `S36` 内联显示 `"Herzhang\|o"` + `1.5 px` 青色下划线，`Live:Hero` 不变；`S37` L2 吞掉 `Enter/Tab`；`S38` 第 1 级 `Esc` 清拼音回 `"Her\|o"`；`S40` 按剩余 `4 char` 精确截断为 `"Her张三丰李\|o"`（`Live:Her张三丰李o`）；`S41` 第 2 级 `Esc` 回滚 `"Hero"` 退 `Selected`（光标消失）；**`S38` 与 `S41` 后 Editor `game_input.captured` 均保持 `true`（品红捕获框仍在）**。 |
| **`Main` `S42..S46`**<br/>悬停并存、点击接管、空白失焦与 `540p` 缩放 | `Move(300,100)` $\to$ `Click(1076,620)` $\to$ `Click(640,36)` $\to$ `Resize(960,540)` $\to$ `Click(720,465)` | `Nickname_Input (Selected)` $\to$ `Apply_Btn (Selected)` $\to$ `None` $\to$ `None` $\to$ `Apply_Btn (Selected)` | `S42` `Start_Btn` 呈 `hovered_color` 且 `Nickname_Input` 保持 `focused_color`；`S43` 点击 `Apply_Btn` 接管焦点（`Apply:1`）；`S44` 点击空白清空全场焦点；`S45..S46` `0.75×` 缩放后点击 `(720, 465)` 精准命中 `[705, 444, 909, 486]` 输出 `Apply:2`（最终计数：`5` 点击 / `3` 值变更 / `1` 提交 / `1` 缺失诊断）。 |

### 6.2 无窗口离屏验证与原生窗口输入证据边界矩阵

> [!IMPORTANT]
> 验收记录必须诚实区分“无窗口离屏／事件脚本已证明范围”与“需活动 Windows 桌面及真实外设实测范围”，禁止将合成事件通过直接表述为物理手柄驱动或系统 IME 浮窗已验收。临时验证产物统一写入 `tmp/docs-artifacts/testing-batches/canvas-focus-navigation/`，严禁向 `docs/` 提交截图、日志或 JSON。

| 验证层级与执行载体 | 可提供充分确定性证据的验收范围 | 物理／OS 边界限制（不得越界宣称已覆盖） |
| --- | --- | --- |
| **第 1 层：无窗口离屏自动化**<br/>`me-editor --nographics --verify-canvas-focus`<br/>`me-player --canvas-event-script --headless-capture` | 1. Inspector 字段读写、`NavigationMode` 无损切换、删除实体降级 `Missing(id)`、`Ctrl+Z / Ctrl+Y` 自动重连、`.mscene.ron / .bin` 往返与 `Play -> Stop` 零污染；<br/>2. `1600×900`、`1024×720`、`880×640`（`200 px` 窄栏）控件矩形不重叠、最小可点宽度与折行无溢出；<br/>3. `LegacyWake`（`L0..L3`）首帧零像素差异与唤醒、`Main`（`S0..S46`）全部状态机分支、闭式几何评分与 5 级同分决胜、摇杆迟滞阈值、连发计时器、单次确认锁存、L1–L6 消费掩码裁剪、UTF-8 `char` 截断、两级 `Escape` 保捕获、`ScrollRect` 裁剪恢复／自动露出、`0.75×` 缩放命中及双端渲染像素一致性；<br/>4. `CanvasImeRequest.cursor_area_px` 在不同 DPI 因子与黑边视口下的数学输出值断言。 | 不经过 OS 真实 HID / XInput 驱动栈，不拉起 Windows TSF / IMM32 系统输入法候选浮窗进程，也不触发真实 OS 级 `Alt+Tab` 窗口焦点切换消息。 |
| **第 2 层：Windows 原生桌面真机实测**<br/>窗口态 `me-editor` 与 `me-player` + 物理手柄 + 系统中文输入法（登记于 `docs/testing-batches.md` 桌面待测项） | 1. Xbox（XInput）与 DualSense（HID）真实连接时的轴极性对齐（上推 `+Y`）与单设备双句柄去重（单次拨杆不发生双跳）；<br/>2. 按住摇杆或按住 `South` 确认键中途拔插 USB／蓝牙时的 `disconnect()` 同帧断连清理（零卡键连发、零误触点击）；<br/>3. 真实物理摇杆中心微漂移（`< 0.35`）静止稳定性与双手柄并存互不锁死；<br/>4. 微软拼音／搜狗拼音候选窗在 `100% / 150% / 200%` 系统缩放、停靠 `Game` 面板与黑边视口下紧贴文本光标正下方；<br/>5. 真实拼音选词期间硬件 `Enter / Esc / Tab / Arrow` 被 OS TSF 消费后不产生二次穿透事件；<br/>6. 真实鼠标跨 Editor 搜索框 $\leftrightarrow$ `Game` `UiInputField` 点击交接及 `Alt+Tab` 切窗失焦清理。 | 依赖具备活动交互桌面会话与物理手柄硬件的测试机执行，不在 `--nographics` CI 通道伪造通过。 |

### 6.3 实现后界面走查逐项检查表（`FN-01 ~ FN-14`）

主程序完成实现后，视觉与 QA 按正式规格 §7.4 脚本生成离屏产物至 `tmp/docs-artifacts/testing-batches/canvas-focus-navigation/`（调用 `view_image` 抽检截图前须确认单图 `<= 250 KB` 且长边 `<= 1024 px`），逐项核验以下 14 条判据：

| 编号 | 走查模块 | 通过判据 |
| --- | --- | --- |
| `FN-01` | 架构门禁与自绘规范 | `python scripts/check-arch.py` 退出码 `0`（单文件 `<= 600` 行）；所有新增按钮／拾取器／横幅子标签含 `"::"` 点击零死区；光标、IME 下划线、捕获框与 Scene 流向线显式 `corner_radius: 0.0` 无丢片元。 |
| `FN-02` | `Fold_Canvas` 焦点配置与诊断 | `CanvasSendNavToggle` 与 `CanvasFirstSelectedPickBtn` 正常读写；未绑定显示 `"None (Lazy Wake)"`；绑定 `Missing`、跨画布或 `NavigationMode::None` 目标时准确展示 `CanvasFocusDiagBanner` 与 Hierarchy `"!First"` 微章及一键修复按钮。 |
| `FN-03` | `Fold_UiButton` 焦点色与动作扩展 | `OpenColor_BtnFocus` 默认 `[0.88, 0.94, 1.0, 1.0]` 可调色且拖拽合为单笔 Undo；历史纯色按钮夹具升级兼容无退化；`On Click ()` 支持配置 `Set Button Interactable`。 |
| `FN-04` | `Fold_UiNavigation` 模式与无损草稿 | 未挂组件时显示 `UiNavImplicitRow` 与 `[Customize]`；`UiNavModePickBtn` 五模式切换顺畅，`Horizontal / Vertical` 显隐 `Wrap Around`，`Explicit` 显隐四向槽，切换模式往返不丢失已填邻接槽。 |
| `FN-05` | 显式邻接三通道拾取 | `select_on_up/down/left/right` 同时支持下拉分页列表（排除自身、含跨画布可聚焦控件）、Hierarchy 拖拽放入（绿／红框实时校验）与 `[⌖]` Scene 2D 十字准星点选（`Esc` 可取消）。 |
| `FN-06` | Scene 2D 导航流向辅助线 | 开启 `Visualize Flow` 时 Scene 2D 清晰绘制 `◆ 1st` 起点徽标、自动几何青蓝预览线、`Explicit` 翠绿箭头（双向互指平行偏置防重叠）、`Missing` 赤红断链与 `Unassigned` 琥珀止挡符；**`Game` 渲染目标 `T` 内零辅助线混入**。 |
| `FN-07` | 五级乘算色与悬停／焦点双态并存 | `LegacyWake` `L0` 首帧零高亮零像素差异；运行态严格满足 `Disabled > Pressed > Focused > Hovered > Normal`；`S42` 鼠标悬停 `Start_Btn` 时与 `Nickname_Input` 的 `Focused` 双态同时清晰呈现。 |
| `FN-08` | 单次确认锁存与连发节拍反馈 | `S6..S12` 摇杆 `[0.35, 0.50)` 迟滞不双跳、按住满 `400 ms` 触发连发；`S16..S20` 按住 `Enter` 稳定呈现 `pressed_color` 且 `0` 次点击，松开原锁存源精确触发 `1` 次点击，并发确认源零双发。 |
| `FN-09` | `UiInputField` 三子态视觉与 L2/L3 隔离 | `S28..S30` 方向键进出仅呈无光标 `Selected` 态不卡死；`S31..S35` `Editing` 态显示 `2 px` 光标且 `ArrowLeft` 独占移光标；`S36..S40` `Composing` 态显示 `1.5 px` 青色下划线、拦截 `Enter/Tab` 并按 `8 char` 精确截断写入 `"Her张三丰李o"`；中文提交无双倍字符。 |
| `FN-10` | 三级 `Escape`、消费掩码与快捷键保护 | `S38`（第 1 级清拼音）与 `S41`（第 2 级回滚 `"Hero"` 退 `Selected`）后 `game_input.captured` 均保持 `true` 且品红捕获框不灭；第 3 级 `Escape` 才释放捕获；`Editing` 下按 `Shift+Space`、`WASD`、`Delete`、`Ctrl+Z` 绝不误放大面板、移动角色或污染场景撤销栈。 |
| `FN-11` | 失效同帧恢复与 `ScrollRect` 自动露出 | `S22` 自禁用与 `S25` 滚轮裁出均在同一帧无缝恢复至替代焦点，无在途按压补发或悬挂 `preedit`；部分可见子项通过键盘／手柄获焦时同帧完成最小平移露出与 `ime_cursor_area` 重算，鼠标直接点击不触发跳滚。 |
| `FN-12` | `200 px` 极窄栏响应式布局 | 在 `1024 × 720`、`880 × 640` 及 `200 px` 宽 Inspector 下，`First Selected`、四向拾取槽、`[⌖]` 按钮与诊断横幅自动折行堆叠，最小数值框 `>= 64 px`、拾取框 `>= 140 px`，零文字重叠或越界。 |
| `FN-13` | 删除重连 Undo/Redo 与 Play/Stop 零污染 | 删除被 `First Selected` 或 `Explicit` 引用的实体自动降级 `Missing(id)`，单次 `Ctrl+Z` 恢复实体并自动重连消除红框，`Ctrl+Y` 再次降级；`Play -> S0..S46 -> Stop` 后组件值、滚动位、文本、`scene_dirty` 与撤销栈 `100%` 还原。 |
| `FN-14` | 双端日志与原生桌面待测边界登记 | `me-editor --verify-canvas-focus` 与 `me-player --canvas-event-script` 标准输出日志、回调计数及首末帧像素完全吻合；6 项物理手柄与系统级 TSF IME 桌面验收项清晰登记至 `docs/testing-batches.md`，证据边界诚实透明。 |
