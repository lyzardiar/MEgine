# Sprite 与 Canvas 2D Animator 过渡参数与混合预览 UE 规格

- **任务编号**：`task_51f4063b`（前置界面 UE 设计与实现后界面验收走查基准）
- **权威系统规格**：[animator-blend-2d.md](animator-blend-2d.md)（`task_b2e2f282`，双状态混合过渡、缺轨基线回退、`FrozenPose` 打断折叠与双端逐帧真值）
- **关联界面基线**：[sprite-canvas-animation-ue.md](sprite-canvas-animation-ue.md) · [sprite-canvas-animation.md](sprite-canvas-animation.md) · [canvas-group-ue.md](canvas-group-ue.md)
- **对齐源码锚点**：[animator_panel.rs](../../crates/me-editor/src/animator_panel.rs) · [inspector_anim2d.rs](../../crates/me-editor/src/inspector_anim2d.rs) · [timeline_2d_panel.rs](../../crates/me-editor/src/timeline_2d_panel.rs) · [timeline_2d_actions.rs](../../crates/me-editor/src/timeline_2d_actions.rs) · [preview.rs](../../crates/me-editor/src/timeline_2d_actions/preview.rs) · [tool_actions.rs](../../crates/me-editor/src/tool_actions.rs) · [tool_state.rs](../../crates/me-editor/src/tool_state.rs) · [controller.rs](../../crates/me-anim/src/controller.rs) · [runtime.rs](../../crates/me-scene/src/animation_2d/runtime.rs) · [theme_ext.rs](../../crates/me-editor/src/theme_ext.rs) · [check-arch.py](../../scripts/check-arch.py)

---

## 1. 模块拆分、跨面板四态视觉词典与自绘铁律

### 1.1 现有入口复用与 `600` 行架构门禁拆分

本设计零新增独立浮动工具窗，直接升级现有 **`Animator (Ctrl+9)`**、**`Timeline (Ctrl+6)`** 与 **`Inspector`** 三大面板承载 2D 双状态混合过渡（`TransitionBlend2D`）创作与预览。鉴于当前 `crates/me-editor/src/animator_panel.rs` 已达 **`590` 行**、`tool_actions.rs` 已达 **`530` 行**（逼近 [check-arch.py](../../scripts/check-arch.py) 的 `600` 行软上限），编辑器侧必须按表 1-1 切分模块：

| 模块路径 | 修改形式与行数预算 | 核心职责边界 |
| :--- | :---: | :--- |
| `crates/me-editor/src/animator_panel.rs` | 抽离瘦身，`<= 460` 行 | 构建 `AnimatorBar` 顶栏、可滚动侧栏容器 `AnimatorSidebarScroll`、参数列表、三档窄窗分栏布局及双时间读数摘要卡挂载入口。 |
| `crates/me-editor/src/animator_panel_canvas.rs` | 新增，`<= 360` 行 | 绘制蓝图网格、状态卡、双向平行偏移连线、显式自回环弧线（`A -> A`）、`Any State` 出边、四态转移胶囊、实时混合进度条与打断徽标。 |
| `crates/me-editor/src/inspector_anim2d_blend.rs` | 新增，`<= 380` 行 | 构建 2D 转移检视面板（`TransitionBlend2D` 四参数＋`Exit Time`＋`Condition`）、硬切／混合模式徽标、编辑态 `TransitionPreviewSession2D` 步进条、双时间读数卡 `AnimBlendReadoutCard` 及六类诊断提示。 |
| `crates/me-editor/src/inspector_anim2d.rs` | 薄扩展，`<= 360` 行 | 扩展 `live_controller` 读取运行期混合帧快照（`active_transition`、源／目标刻度、`source_is_frozen`），接入 `Esc` 拖拽回滚与转移删除快捷键。 |
| `crates/me-editor/src/timeline_2d_panel.rs` | 薄扩展，`<= 440` 行 | 在选中 Animator 2D 转移时叠加源／目标双游标线、离散交接阈值竖线 `Tl2dSwitchMarker`（`w = τ`）与单侧缺轨基线回退标签。 |
| `crates/me-editor/src/headless_anim2d_blend.rs` | 新增，`<= 450` 行 | 实现 `--nographics --verify-animator-blend-2d <dir>` 全套编辑器编辑、撤销、暂停定位、打断预览与窄窗几何断言。 |

### 1.2 跨面板统一语义色板（复用 `theme_ext::pk` 与 `inspector_anim2d` 常量）

| 视觉语义 | 颜色令牌 / Hex | RGBA `[f32; 4]` | 适用面板与元素 |
| :--- | :--- | :--- | :--- |
| **零时长硬切态（`duration_sec == 0.0`）** | 冷灰蓝 `#9EB8E0` + `CYAN` (`#5CE1E6`) | 连线 `[0.62, 0.72, 0.88, 0.85]` | 常态硬切连线、硬切模式徽标 `Instant Cut → tick 0` |
| **已配置 2D 混合连线（`duration_sec > 0.0`）** & **源状态时钟** | `CYAN` (`#5CE1E6`) | `[0.361, 0.882, 0.902, 1.0]` | 常态混合连线、选中边时的**源节点外描边**、源时间读数与 Timeline 源游标 |
| **当前选中转移边（Selected Transition）** | `pk::WARN` (`#F5A524`) + `pk::WHITE` 边 | `[0.961, 0.647, 0.141, 1.0]` | 选中转移连线圆点、胶囊高亮字色（目标节点同步描 `pk::INFO` `#5AA9FF` 蓝边标示流向） |
| **活跃混合进行中（Active Blending）** & **目标状态时钟** | `pk::OK` (`#2FBF71`) | `[0.184, 0.749, 0.443, 1.0]` | Play／预览活跃混合连线、胶囊内实时权重填充条、目标时间读数与离散切入目标帧徽标 |
| **中途打断快照（`FrozenPose` Interruption）** | `pk::IC_LIGHT` (`#E8C547`) · 底 `#2E2714` | `[0.910, 0.773, 0.278, 1.0]` | `source_is_frozen == true` 时的连线脉冲徽标、`⚡ Src: FrozenPose` 读数行 |
| **不可打断触发器排队（Queued Trigger）** & **亚步提示** | `pk::WARN` (`#F5A524`) · 底 `#332614` | `[0.961, 0.647, 0.141, 1.0]` | `interruptible == false` 期间 `Armed! (Queued)` 按钮与亚步收敛提示 |
| **缺失资产／缺失切片／非法输入** | `pk::ERR` (`#F04D58`) / `MAGENTA` (`#FF7A9C`) | `[0.941, 0.302, 0.345, 1.0]` | `MotionMissing` 资产槽、`MissingSpriteSlice` 阶梯块、非法草稿红框闪烁 |

### 1.3 自绘 UI 与双域隔离三条铁律

1. **装饰子节点 `"::"` 点击冒泡铁律**：所有转移胶囊 `AnimTrans_{ti}`、状态卡片 `AnimState_{si}`、连线端口、步进按钮、滑轨与双时间读数卡内部的图标、进度填充条和文本节点名称必须包含 `"::"`（如 `"AnimTrans_0::fill"`、`"AnimTrans_0::lbl"`、`"Btn_AnimTransPreview::lbl"`），确保点击零死区冒泡至父交互节点。
2. **细几何体显式 `corner_radius: 0.0` 铁律**：所有宽度或高度 `<= 4.0 px` 的节点（含状态底部 `3.5 px` 进度条、转移胶囊内 `3.0 px` 混合权重底条、Timeline `1.5 px` 双游标线、`1.0 px` 离散交接阈值线 `Tl2dSwitchMarker` 及 `1.0 px` 分隔线）必须显式声明 `corner_radius: 0.0`，防止 `SDF_UI_WGSL` 默认圆角裁剪片元。
3. **预览沙盒与双域脏标硬隔离铁律**：编辑态过渡预览仅写入独立预览 `App` 覆盖表，严禁改写作者 ECS 组件基准值、严禁置 `scene_dirty = true`、严禁污染撤销栈；控制器图与转移参数修改仅写入 `ControllerDocuments`（标亮 `Clip *`），组件槽位与 `Speed` 修改仅写入场景 `TransactionLog`（标亮 `Scene *`）。

---

## 2. 过渡创建、选中状态、2D 过渡边参数与撤销规范

### 2.1 三类过渡创建入口（普通边、`Any State` 出边、显式自回环 `A -> A`）与删除规则

1. **发起连线的两路等价操作**：
   - **侧栏／右键发起**：选中任一普通状态 `AnimState_{si}` 或全局节点 **`AnimNode_Any`（`"Any State"`）**，点击侧栏 `[→ Make Transition]`（`AnimBeginTransBtn`）或右键菜单 `Make Transition`，将源名称写入 `state.tools.anim_pending_src`。
   - **连线挂起态视觉反馈**：`AnimatorBar::pend` 显示琥珀提示 `"Select target state for '<src> → …' (Esc to cancel)"`；画布从源节点中心向当前鼠标位置实时绘制琥珀虚线预览线；按 `Escape` 或点击画布空白处取消挂起（`0` 笔 Undo）。
2. **目标落点合法性与默认值契约**：
   - **普通跨状态边（`A -> B`, `A != B`）**：合法，双方向并存时自动启用右手车道法向偏移 `lane_offset = 10.5 px`，避免正反连线重叠。
   - **显式自回环边（`A -> A`，解除旧代码 `dst == src` 拦截）**：当 `src` 为普通状态（非 `Any State`）且再次点击 `A` 自身时合法创建，在卡片右上角外侧绘制紧凑自回环折线框与独立可点胶囊 `AnimTrans_{ti}`（对齐上游规格 §4.3 尾首平滑自叠化）。
   - **`Any State -> B` 全局打断边**：`AnimNode_Any` 升级为可交互按钮；允许指向任意普通状态 `B`（运行时遵循 `to_state != current_state` 不自触发）；**禁止**指向 `Entry`、`Any State` 自身或将 `Entry` 作为手动源，点击非法目标时状态栏提示 `"Invalid transition target"` 且保持 `0` 笔 Undo。
   - **2D 新建转移默认字段（零回归硬切起步）**：当 `state.animator2d.active.is_some()` 时，新建 `AnimatorTransition` 默认写入 `blend_2d: TransitionBlend2D::default()`（`duration_sec: 0.0, curve: Linear, discrete_switch_weight: 0.50, interruptible: true`）、`has_exit_time: true`、`exit_time: 1.0`、`condition: None`（旧 3D `duration` 保持 `0.25` 占位不参与 2D 求值），提交 **`1` 笔** `ControllerDocuments` Undo 检查点并立即置 `anim_selected = Transition(new_idx)`。
3. **转移删除与防误删路由**：
   - 当 `anim_selected == Transition(ti)` 且聚焦 `FocusPanel::Animator` 时，点击侧栏 `[🗑 Delete Transition]`（`AnimDelTransBtn`）、右键胶囊 `Delete Transition` 或按 **`Delete / Backspace`**，仅移除 `ctrl.transitions[ti]`（`1` 笔 Controller Undo），将选中态重置为 `AnimatorSelection::None`，**严禁误删源／目标状态节点或 Hierarchy 场景实体**。

### 2.2 蓝图画布四态转移连线与选中流向辨识

```text
[Animator 蓝图画布 · 双向连线 + 自回环 + 活跃混合胶囊示意]
                                     ╭── [Loop ↺ · 0.20s] ──╮ (显式自回环 A -> A)
                                     ▼                      │
  ┌──────────────────┐   ════ [GoCharge · 0.50s · w 50%] ═══▶  ┌──────────────────┐
  │ ★ Idle      1.0x │   (活跃混合: 翠绿 pk::OK + 胶囊内半满进度条) │ ▶ Charge    1.0x │
  │ Calm.anim2d      │ ◀──── [Exit 100% · 0s Cut] ──────────── │ Focus.anim2d     │
  │ [░░░░░░░50%░░░░] │   (反向硬切边: 右手偏移 10.5px 冷灰蓝)     │ [███23%░░░]      │
  └──────────────────┘                                         └──────────────────┘
     (源边描青框 CYAN)                                            (目标边描蓝框 pk::INFO)
```

| 连线状态 | 触发条件 | 连线圆点与线宽 | 胶囊 `AnimTrans_{ti}` 样式与文案格式 | 源／目标状态节点联动反馈 |
| :--- | :--- | :--- | :--- | :--- |
| **1. 常态零时长硬切** | `duration_sec == 0.0`，未选中且非活跃 | `3.0 px` 冷灰蓝 `[0.62, 0.72, 0.88, 0.85]` | 深底冷灰边：`<Cond\|Exit%> · 0s`（如 `Exit 50% · 0s`、`DoCancel · 0s`） | 保持默认边框 `pk::INPUT_BORDER` |
| **2. 常态 2D 混合边** | `duration_sec > 0.0`，未选中且非活跃 | `3.5 px` 青色 `CYAN` (`#5CE1E6`) | 深底青边：`<Cond\|Exit%> · <dur>s`（`SmoothStep` 追加 `S`，如 `Exit 50% · 0.50s`） | 保持默认边框 |
| **3. 编辑选中态** | `anim_selected == Transition(ti)` 且非活跃混合 | `4.5 px` 琥珀亮线 `pk::WARN` (`#F5A524`) | 白框 `pk::WHITE` + 琥珀高亮字 | **源节点描 `1.5 px` `CYAN` 外框，目标节点描 `1.5 px` `pk::INFO` 外框**，一眼辨明双向边起止流向 |
| **4. 活跃混合／预览态** | `active_transition == Some((ti, w))`（Play Live Link 或编辑预览） | `4.5 px` 翠绿 `pk::OK`（若 `source_is_frozen` 则前段闪暖金 `pk::IC_LIGHT`） | 翠绿框 + 底部 `3.0 px`（`corner_radius: 0.0`）按权重 `w` 实时增长的进度条：`<Cond> · w <NN>%`（打断态前缀 `⚡`） | **源节点与目标节点底部同时显示各自归一化时间进度条**（源 `CYAN`，目标 `pk::OK`） |

### 2.3 2D 过渡边检视面板（`inspector_anim2d_blend.rs`）与零时长硬切联动

选中 `AnimatorSelection::Transition(ti)` 时，在 `AnimatorSidebar` 下半区渲染以下完整参数栈：

```text
[宽／标准侧栏 w >= 212 px · 选中 Calm -> Focus (0.50s 混合态)]
TRANSITION: Calm → Focus                                       [🗑] <-- AnimDelTransBtn
┌─ [2D Crossfade · 30 steps @ 60Hz] ──────────── [Set 0s Cut] ─┐ <-- AnimTrans2dModeBadge + Btn_AnimTransQuickCut
└──────────────────────────────────────────────────────────────┘
[✓] Has Exit Time                                              <-- AnimTransExitToggle
Exit Time (norm)        [=========●=========] [ 0.50 ]         <-- Slider_AnimTransExitTime + Input_AnimTransExitTime
Condition               [ None (Exit Time Only)            ▾ ] <-- Btn_AnimTransCondParam
────────────────────────────────────────────────────────────────  <-- 1.0px 直角分隔线 (corner_radius: 0.0)
Blend Duration (s)      [===●===============] [ 0.50 ]         <-- Slider_AnimTransBlendDur + Input_AnimTransBlendDur
Blend Curve             [ ● Linear  | ○ SmoothStep           ] <-- Seg_AnimTransBlendCurve
Sprite Switch Weight    [=========●=========] [ 0.50 ]         <-- Slider_AnimTransSwitchWeight + Input_AnimTransSwitchWeight
                        Quick: [0.0 Now] [0.5 Mid] [1.0 End]   <-- Btn_AnimTransSwPreset_{0,50,100}
                        w < 0.50: Calm frame | w ≥ 0.50: Focus frame
[✓] Interruptible                                              <-- Chk_AnimTransInterruptible
    Target or Any State transitions fold blend into C⁰ FrozenPose.
[ ▶ Preview Transition ]                                       <-- Btn_AnimTransPreview
```

| 字段名称 | 固定 Widget ID | 值域、默认值与硬切／混合交互规则 |
| :--- | :--- | :--- |
| **模式徽标与快捷切换** | `AnimTrans2dModeBadge`<br/>`Btn_AnimTransQuickCut` | • `duration_sec == 0.0`：显示青色徽标 **`Instant Cut → tick 0 (0.00s)`**，右侧快捷钮为 `[Set 0.25s Blend]`；下方 `Curve / Switch Weight / Interruptible` 置为半透明预编辑态（字色 `pk::MUTED`）并提示 `"0.00s executes 0-frame hard cut; set Blend Duration > 0s to activate crossfade"`。<br/>• `duration_sec > 0.0`：显示翠绿徽标 **`2D Crossfade · <ceil(dur/fixed_dt)> steps`**，右侧快捷钮 `[Set 0s Cut]` 一键归零硬切（`1` 笔 Undo）。 |
| **`Has Exit Time` & `Exit Time`** | `AnimTransExitToggle`<br/>`Slider_AnimTransExitTime`<br/>`Input_AnimTransExitTime` | • `has_exit_time` 默认 `true`；关闭时隐藏 `Exit Time` 滑条（若此时 `condition == None`，显示琥珀提示 `"No Exit Time & no Condition: transition never fires"`）。<br/>• `exit_time` 滑条范围 `0.00..=1.00`，数值框允许输入有限 `[0.00, 10.00]` 归一化循环倍数。 |
| **`Condition` 条件行** | `Btn_AnimTransCondParam`<br/>`Btn_AnimTransCondOp`<br/>`Input_AnimTransCondVal`<br/>`Btn_AnimTransCondClear` | • 下拉选择 `None (Exit Time Only)` 或 `ctrl.parameters` 中的参数：<br/>  - `Bool`：切换 `IfTrue / IfFalse`；`Trigger`：固定消费触发器；`Float / Int`：选择 `> / < / == / !=` 并输入阈值。 |
| **`Blend Duration (s)`** | `Slider_AnimTransBlendDur`<br/>`Input_AnimTransBlendDur` | • 默认 **`0.00`**（硬切）；滑条映射高频区间 `0.00..=5.00 s`（步进吸附 `0.05 s`，按住 `Alt` 连续无级微调），数值框支持键入完整合法域 **`[0.00, 10.00]`**（对齐 `MAX_BLEND_DURATION_2D = 10.0 s`）。<br/>• 键入 `< 0.0` 自动钳制为 `0.00`，`> 10.0` 钳制为 `10.00` 并闪琥珀框 `200 ms`；键入非数字文本（如 `"abc"`）拒绝写入、闪红框 `pk::ERR` `200 ms` 并回退原值（`0` 笔 Undo）。 |
| **`Blend Curve`** | `Seg_AnimTransBlendCurve` | • 二选一分段按钮：`Linear`（$w = u$，默认）与 `SmoothStep`（$w = u^2(3 - 2u)$）；点击切换记 `1` 笔 Undo。 |
| **`Sprite Switch Weight`** | `Slider_AnimTransSwitchWeight`<br/>`Input_AnimTransSwitchWeight`<br/>`Btn_AnimTransSwPreset_{0,50,100}` | • 值域 **`[0.00, 1.00]`**，默认 **`0.50`**；严格执行左开右闭规则（$0 \le w < \tau$ 输出源帧，$\tau \le w \le 1$ 输出目标帧）。<br/>• 附三个一键预设微钮：`[0.0 Now]`（首步立即切目标帧）、`[0.5 Mid]`（中点交接）、`[1.0 End]`（末步交接）。 |
| **`Interruptible`** | `Chk_AnimTransInterruptible` | • 默认 `true`。勾选时下方说明打断将合成为 $C^0$ `FrozenPose`；取消勾选时说明锁定至 $u = 1.0$ 且期间触发的 `Trigger` 保持锁存不丢失。 |

### 2.4 控制器资产域单笔撤销、滑条合并与 `Escape` 回滚契约

| 编辑动作 | `ControllerDocuments` 历史栈行为 | 脏标与保存兼容性保证 |
| :--- | :--- | :--- |
| **离散点击修改**（新建／删除边、切换 `Curve / Interruptible / ExitToggle`、选条件、点预设钮） | 每次有效值变化调用 `doc.checkpoint(before)`，Undo 栈精确 **`+1`**（值未变则 `+0`） | 页签标亮 `Clip *`；若全部转移的 `blend_2d.is_default_hard_cut()` 为真，保存 `.controller.ron` 时**完全省略 `blend_2d` 字段**，保持旧格式纯净。 |
| **连续拖动滑条**（`Blend Duration`、`Sprite Switch Weight`、`Exit Time`） | `PointerDown` 调用 `begin_controller_drag` 记录 `drag_before`；拖动期间实时更新内存并刷新过渡预览；`PointerUp` 调用 `finish_controller_drag` 仅在终值 $\ne$ 初值时压入 **`1` 笔**检查点 | 连续滑过任意多个采样值松手仅计 **`1` 笔 Undo**；按 `1` 次 `Ctrl+Z` 直接退回按下前初值。 |
| **拖动或输入中途按 `Escape` / 窗口失焦 / 进入 `Play`** | 新增 `cancel_controller_drag(state)`：立即将 `drag_before` 写回 `doc.value`，退出数值草稿聚焦 | Undo 栈 **`+0`**，不清空 Redo 栈，`controller_dirty` 精确保持按下前原状态。 |

---

## 3. 源与目标双时间读数、混合预览、暂停定位与打断反馈

### 3.1 源与目标双时间读数卡（`AnimBlendReadoutCard`）精确规范

当处于 **编辑态过渡预览** 或 **Play 模式 `Auto Live Link`** 时，在 Animator 侧栏底部（及 Timeline 顶栏扩展区）常驻渲染双时间读数卡，严格对齐 [animator-blend-2d.md](animator-blend-2d.md) §5.2–§5.3 的固定子步时钟数学真值（以 `BlendDual` 在 `F30 / F44 / F59` 为基准示例）：

```text
┌─ ACTIVE BLEND: Calm → Focus  ·  Step 15 / 30 (0.25s / 0.50s) ──────────┐ <-- AnimBlendReadoutCard
│ Progress u = 0.500  ·  Weight w = 0.500  [██████████░░░░░░░░░░] 50.0%  │ <-- AnimBlendReadout::bar (corner_radius: 0.0)
│Src (1−w 50%) │ Calm.anim2d   │ Tick 44 / 60 (0.73s · N 0.73) │ Loop    │ <-- CYAN (#5CE1E6)
│Dst (  w 50%) │ Focus.anim2d  │ Tick 14 / 60 (0.23s · N 0.23) │ Once    │ <-- pk::OK (#2FBF71)
│Discrete Frame: [✓ Target 'Focus' slice #3] (switched at w = 0.50 ≥ τ)  │ <-- AnimBlendReadout::discrete
│Baseline Fade : Slot 1 SpriteRgb → Author [0.50, 1.00, 0.50] (cur 0.75) │ <-- AnimBlendReadout::baseline
└────────────────────────────────────────────────────────────────────────┘
```

- **全分支读数精确呈现规则**：
  1. **触发首步与中点读数对齐**：在 `BlendDual` 中，`F30` 触发首步显示 `Step 1 / 30 · w = 0.033 (3.3%)`，`Src 'Calm' Tick 30 / 60 (slice #2)`、`Dst 'Focus' Tick 0 / 60`，离散行标青色 `Source 'Calm' slice #2 (w 0.03 < τ 0.50)`；推进至 `F44`（`Step 15 / 30`）当步，`w = 0.500 >= 0.50`，离散行立即翻转为翠绿 **`Target 'Focus' slice #3 (w ≥ τ)`**，源为 `Tick 44 / 60`、目标为 `Tick 14 / 60`。
  2. **缺轨基线回退行（`AnimBlendReadout::baseline`）**：当两侧轨道集合存在差集（如 `Calm` 含 `Slot 1 SpriteRgb` 而 `Focus` 缺省该轨，或某侧为 `Empty Pose`）时，显式列出正在向 `baselines` 收拢／从 `baselines` 淡入的通道数与目标作者值，并在 $u = 1.0$ 完成步（`F59`）标注 `"Released to Author Baseline (0 pop)"`。
  3. **显式自回环（`A -> A`）读数**：源行显示 `Src '<State> (Prev Cycle)' · Tick <t_old>`，目标行显示 `Dst '<State> (Restart)' · Tick <t_new>`，清晰区分同一 Clip 的新旧双时钟。
  4. **零时长硬切（`duration_sec == 0.0`）读数**：显示单行青色瞬切回执 `Hard Cut @ Trigger Step → Dst '<ToState>' Tick 0 (0 blend steps)`。

### 3.2 编辑态零污染混合预览与单步暂停定位（Animator × Timeline 联动）

1. **一键启动过渡预览（`TransitionPreviewSession2D`）**：
   - 在 Edit 模式下选中 `AnimTrans_{ti}` 后，点击 `[▶ Preview Transition]`（`Btn_AnimTransPreview`）或拖动下方预览步进条 `Slider_AnimBlendPreviewStep`，在独立预览 `App`（复用 `preview::render_app` 快照机制）中构造局部控制器沙盒，**不进入全局 Play、不触发脚本、不修改作者 ECS 与 `scene_dirty`**。
   - **预览窗口采样区间**：设转移前导观察窗口为 `pre_steps = 10` 步（从触发前 `10` 个 `fixed_dt` 子步起播），中间为精确 `N_blend = ceil(duration_sec / (fixed_dt * speed))` 个混合子步，尾部追加 `post_steps = 10` 个纯目标态子步，让作者完整观察 **“切入前源态 $\to$ 触发首步 $\to$ `w = τ` 离散换帧 $\to$ `u = 1.0` 收束归还基线 $\to$ 纯目标态推进”** 全过程。
2. **暂停定位（Pause & Exact Sub-step Scrubbing）传输栏**：
   - 预览激活期间，`AnimBlendReadoutCard` 底部展开紧凑传输条：
     `[⏮ -10 Pre]` (`Btn_AnimPrevPre`) · `[◂ -1 Step]` (`,`) · `[▶ / ⏸]` (`Space`) · `[▸ +1 Step]` (`.`) · `[🎯 w=τ]` (`Btn_AnimPrevJumpSwitch`) · `[⏭ End u=1]` (`Btn_AnimPrevEnd`) · `[⏹ Exit]` (`Btn_AnimPrevStop`)。
   - 点击 **`[🎯 w=τ]`** 一键将预览游标精确暂停定位在首个满足 $w(k) \ge \tau$ 的子步（例如 `BlendDual` 直接跳至对应 `F44` 的第 `15` 混合步），便于美术逐像素核查换图瞬间的位移、透明度与染色衔接！
   - `Scene` 与 `Game` 视口左上角同步叠加青色胶囊：`🎞 ANIMATOR 2D BLEND PREVIEW · Calm → Focus · Step 15/30 (w=50.0% · Paused)` + `[⏹ Exit Preview]`。
3. **`Timeline (Ctrl+6)` 双游标与交接阈值联动视图**：
   - 当同一实体同时打开 `Animator` 与 `Timeline` 且选中某条 2D 转移时，`Timeline` 顶栏右侧显示快速源／目标 Clip 切换胶囊 **`[Inspect: Src 'Calm' | Dst 'Focus']`**（`Seg_Tl2dBlendSide`）：
     - 检视源 Clip 时，标尺绘制青色主游标 `t_src` 及过渡区间半透明青色底带；检视目标 Clip 时，绘制翠绿主游标 `t_dst` 及从 `tick 0` 起的翠绿渐入底带；
     - 在对应 $w = \tau$ 的刻度处绘制 `1.0 px` 垂直品红／翠绿点划线 **`Tl2dSwitchMarker`**（`corner_radius: 0.0`），顶部微标 `Switch @ τ=0.50`；
     - 对本侧缺失但对侧存在的轨道，在对应 `Slot` 组下渲染一条只读虚化提示行 `⇢ <Property> (Fades to/from Author Baseline)`。

### 3.3 中途打断（`FrozenPose` 折叠 vs 零时长硬切 vs 不可打断锁存）视觉反馈

```mermaid
sequenceDiagram
    participant User as 参数激励 / Step 操作
    participant Runtime as AnimationRuntime2D (FixedUpdate)
    participant Graph as Animator 画布与双时间读数卡
    participant View as Scene / Game 视口

    User->>Runtime: F1..F14 触发 GoCharge=true (T0: Idle -> Charge, 0.50s)
    Runtime->>Graph: active_transition = (T0, w1=14/30), Src=LiveClip('Idle'), Dst='Charge'
    User->>Runtime: F15 触发 GoDash=true 命中 T1: Charge -> Dash (0.25s, switch=0.0)
    Runtime->>Runtime: 先采样 w1=0.50 合成姿态固化为 FrozenPose(pos=[60,0], alpha=0.50)
    Runtime->>Graph: active_transition = (T1, w2=1/15), source_is_frozen = true
    Graph->>View: T1 连线亮暖金+翠绿 · 读数卡显示 "⚡ Src: FrozenPose (Idle→Charge @ 50%)" · 切片切 #3 且 X=60.0 零弹跳!
    User->>Runtime: 若混合期触发 DoCancel 命中 T3: Any State -> Cancel (0.00s 硬切)
    Runtime->>Graph: 清空 active_blend, current_state='Cancel'(tick=0), 读数卡闪 "⚡ Hard Cut → Cancel"
```

1. **非零时长打断折叠（`FrozenPose`）**：当 `T0` 未完成即被非零时长 `T1` 打断时（如 `BlendInterrupt` 的 `F15`），`T0` 连线立即熄灭回常态，`T1` 连线高亮翠绿并在胶囊前缀显示暖金闪电标 **`⚡ w 7%`**；`AnimBlendReadoutCard` 源行切换为暖金底色 **`⚡ Src: FrozenPose (folded 'Idle → Charge' @ 50.0%) · Static Pose`**，直观解释为何源侧不再推进刻度且位置保持 `(60.0, 0.0)` $C^0$ 平滑转折。
2. **零时长硬切打断（`0.00 s`）**：当活跃混合被 `duration_sec == 0.0` 的转移（如 `Any State -> Cancel` 于 `F70`）打断时，立即清除混合进度条，目标状态 `Cancel` 边框亮翠绿 `pk::OK`，读数卡在暂停／单步下显示 `⚡ Interrupted by Hard Cut → 'Cancel' (Tick 0)`。
3. **不可打断锁存（`interruptible == false`）**：当活跃混合关闭 `Interruptible` 时，若用户在侧栏点击 `Trigger` 的 `Fire` 或脚本调用 `fire_trigger`，参数行按钮保持琥珀高亮 **`Armed! (Queued)`**，读数卡底部显示琥珀锁标 `🔒 Non-interruptible until u = 1.0 · Trigger '<Name>' queued for next step`，待 $u = 1.0$ 完成后的下一子步自动触发并复位按钮。
4. **全局 `Play -> Pause -> Step -> Stop` 对称恢复**：进入 `Play` 自动挂起 `TransitionPreviewSession2D` 并从 `default_state (tick = 0)` 起播；`Pause` 零漂移锁定双时钟与 `FrozenPose`；`Step` 每次精确推进 `1` 个 `fixed_dt` 子步；`Stop` 销毁全部运行期状态，100% 还原作者 `baselines`、选中项、场景 Undo 栈、`scene_dirty` 及进入 `Play` 前暂停的编辑态过渡预览步！

---

## 4. 三档窄窗自适应布局、六类异常诊断与全链路走查清单

### 4.1 Animator、Inspector 与 Timeline 三档窄窗零裁切规范（覆盖 `880 × 640` 最小窗）

针对 `AnimatorBody` 宽度 `aw`、`Inspector` 宽度 `iw` 与 `Timeline2dRoot` 宽度 `tw`，执行以下硬性几何契约（全档位 `overflow_x == 0 px`，所有可点控件高度 `>= 20.0 px`）：

| 面板与断点档位 | 宽敞档（`aw >= 680 px`） | 标准／紧凑档（`480 <= aw < 680 px`，对应 `880×640` 默认停靠） | 极限窄栏档（`320 <= aw < 480 px` 或 `iw = 200 px`） |
| :--- | :--- | :--- | :--- |
| **`AnimatorBar` 顶栏** | 单行完整文案：`Parameters \| Layers` · `<Ent> · <Ctrl>` · `Auto Live Link` · `+ Add State` · `[⌖]` · `Save` | 单行精简文案：控制器名 `short(16)` · `Live` · `+State` · `[⌖]` · `[💾]`（图标按钮 `22×21 px`） | 拆为双行或顶栏切换胶囊 **`[Graph \| Params & Blend]`**，隐藏冗余前缀字，保 `[+State]` 与 `[💾]` 零裁切 |
| **`AnimatorSplit` 分栏与滚动** | 左右分栏：`side_w = 248 px`（带垂直滚动 `AnimatorSidebarScroll`）+ 右画布 `>= 431 px` | 左右分栏：`side_w = 212 px`（启用 `AnimatorSidebarScroll` 垂直滚轮检视，防 `h < 300 px` 纵向截断）+ 右画布 `>= 267 px` | 自动切换**上下分栏（或页签切换）**：上方画布享 `100%` 满宽 `aw`（高 `52%`），下方检视抽屉享 `100%` 满宽 `aw`（高 `48%`，可滚动） |
| **转移参数滑条行**（`side_w < 240 px` 或 `iw = 200 px`） | 单行并排：左标签 `92 px` + 滑轨 + 右 `52 px` 数值框 | **自动双行堆叠**（对齐 `CanvasGroup` 窄栏）：首行左标签 + 右 `56 px` 精确数值框，次行满宽滑轨（`>= 188 px`），`"Sprite Switch Weight"` 零省略号 | 满宽双行堆叠；`Quick: [0.0] [0.5] [1.0]` 三预设等分单行；曲线切换用紧凑 `[Linear \| Smooth]` |
| **双时间读数卡 `AnimBlendReadoutCard`** | 完整四行展示 `Step`、`u / w`、`Src / Dst`（含秒数与归一化值）、离散帧与基线行 | 精简时间格式为 `Src Calm · T44/60 (50%)`、`Dst Focus · T14/60 (50%)`，长 Clip 名 `short(14)` | 紧凑双行卡片：`w=50% [████░░░░]` + `S:T44 → D:T14 · Slice #3`，悬停弹出完整六项明细 Tooltip |

### 4.2 六类边界与异常诊断反馈矩阵（去重日志、零崩溃）

| 诊断类别 | 触发条件 | 界面非阻塞视觉反馈与一键修复入口 |
| :--- | :--- | :--- |
| **1. 历史 3D `duration` 兼容提示** | 打开旧 `.controller.ron`（如 `Animation.controller.ron` 含 `duration: 0.25` 且缺省 `blend_2d`） | 只读打开绝不置脏 `Clip *`；选中该转移时在 `Instant Cut → tick 0` 下方显示淡灰说明 `"Legacy 3D duration (0.25s) is ignored by 2D runtime"`。 |
| **2. 亚单步极短过渡提示** | `0.0 < duration_sec <= fixed_dt * player_speed`（如 `60Hz` 下设 `0.01s`） | `Blend Duration` 下方显示琥珀提示 `"Duration ≤ 1 fixed step: converges to 100% target on trigger step"`。 |
| **3. 无触发出口死边告警** | `has_exit_time == false && condition.is_none()` | 胶囊描琥珀虚边，侧栏提示 `"Unreachable: enable Has Exit Time or assign a Parameter Condition"`。 |
| **4. 单侧缺轨／空姿态提示** | 源或目标为 `Empty Pose`，或两侧驱动的 `(slot, property)` 集合不等 | 读数卡显示青色信息行 `"<K> one-sided channel(s) interpolate smoothly with Author Baselines"`。 |
| **5. `MotionMissing` / `MissingSpriteSlice`** | 状态 `ClipRef` 丢失，或当前由 $F_{\text{out}}(w)$ 选中的那一侧帧缺失 `slice_id` | 侧栏 `Slot_AnimStateMotion2D` 标红 `[Relink Clip…]`；Editor 视口对缺失切片渲染洋红棋盘格并提供 `[Reselect Valid Slice…]`；独立 `me-player` 预检全可达状态返回非零退出码。 |
| **6. 槽位断链与多播放器仲裁** | 目标实体删除（`TargetMissing`）或双播放器同写同一通道（`Overridden`） | 仅跳过故障通道并归还基准值（兄弟通道正常混合）；删实体后按 `Ctrl+Z` 当帧复活重连；冲突行显示 `⚡ Overridden by '<Winner>'` + `[Select Winner]`。 |

### 4.3 全链路可复现验收走查清单（`AB-01 ~ AB-10`）

> [!IMPORTANT]
> 所有编辑器无头校验产物、离屏截图与 Player 逐帧日志统一输出至 `tmp/docs-artifacts/testing-batches/animator-blend-2d/`，严禁写入 `docs/`，验证后严禁留存编译 `target/` 或 `.pdb` 缓存。

| 走查编号 | 走查主题与夹具 | 执行操作或自动化注入步骤 | 预期界面反馈与双端数值／像素必过判据 |
| :--- | :--- | :--- | :--- |
| **`AB-01`**<br/>过渡创建、自回环与删除防呆 | 新建／复制 `.controller.ron` | 1. 从 `Idle` 点击 `Make Transition` 连向 `Charge`，再连反向边 `Charge -> Idle`。<br/>2. 从 `Idle` 连向 `Idle` 创建自回环；从 `Any State` 连向 `Cancel`；尝试连向 `Entry`。<br/>3. 选中新建边按 `Delete`，再按 `Ctrl+Z / Ctrl+Y`。 | • 正反向边自动平行错开 `10.5 px`，自回环绘制右上角独立弧框，`Any State -> Entry` 被拦截（`0` Undo）。<br/>• 新建边默认显示 `Instant Cut → tick 0 (0.00s)`；按 `Delete` 仅删该转移边（不删状态或场景实体），`Ctrl+Z` 单步恢复。 |
| **`AB-02`**<br/>参数编辑、滑条合并与 `Esc` 取消 | `BlendDual.controller.ron` | 1. 拖动 `Blend Duration` 滑条连续经过 `0.10 -> 0.35 -> 0.50` 松手，按 `1` 次 `Ctrl+Z` 后按 `Ctrl+Y`。<br/>2. 再次按住拖至 `2.00` 未松手按 `Esc`。<br/>3. 在数值框依次提交 `-1.0`、`15.0`、`"abc"`。 | • 拖动松手仅产生 **`1` 笔** Controller Undo（`Ctrl+Z` 直回 `0.00`）；`Esc` 中断恢复原值且 Undo `+0`、脏标不变。<br/>• `-1.0 -> 0.00`、`15.0 -> 10.00`（闪琥珀框），`"abc"` 闪红框回退原值（`0` Undo）。 |
| **`AB-03`**<br/>暂停定位与双时间中点交接 | `BlendDual.mscene.ron`（Edit 预览态） | 1. 选中 `Calm -> Focus`（`0.50s, Linear, τ=0.50`），点击 `[▶ Preview Transition]`。<br/>2. 用 `,` / `.` 步进检视触发前夕、触发首步，点击 `[🎯 w=τ]` 暂停定位中点，再跳至完成步并点 `[⏹ Exit]`。 | • 预览不置 `scene_dirty`；首步显示 `Src Calm T30 / Dst Focus T0 (w=3.3%, slice #2)`。<br/>• 点击 `[🎯 w=τ]` 精准停在 `Step 15/30 (w=50.0%)`：`Src T44 / Dst T14`，离散行变绿 **`slice #3`**，`Slot 1 SpriteRgb = (0.75, 1.0, 0.75)`（缺轨回退中值），`Slot 2 Pos = (22.0, 30.0)`；退出预览立即还原作者初值。 |
| **`AB-04`**<br/>双端逐帧真值对齐（连续＋离散＋缺轨） | `BlendDual.mscene.ron`（Editor Play & `me-player`） | 在 Editor `Play/Step` 与 `me-player --frames <F>` 下分别采样 `F0, F29, F30, F43, F44, F59, F60`。 | • `F29 -> F30` 首步即时响应；`F43` 仍保源 `slice #2`，**`F44`（$w=0.50$）精准切 `slice #3`** 且连续轨命中中值；**`F59`（$u=1.0$）`active_transition=None` 且 `Slot 1 SpriteRgb` 零跳变落回作者基准 `(0.50, 1.0, 0.50)`**；`F60` 切 `slice #4`。<br/>• 双端属性误差 `< 1e-5`，sRGB 非边缘像素差 `<= ±1`。 |
| **`AB-05`**<br/>`FrozenPose` 打断折叠与状态回环 | `BlendInterrupt.mscene.ron` | 1. `F1` 置 `GoCharge=true` 启动 `T0`，在 `F15` 置 `GoDash=true` 触发 `T1 (0.25s, τ=0.0)` 打断并 `Pause` 检查。<br/>2. 继续推进至 `F19, F29, F45, F52, F59`。 | • `F15` 暂停时：`T1` 连线与读数卡亮暖金 **`⚡ Src: FrozenPose (Idle→Charge @ 50%)`**，$\tau=0.0$ 当步切 `slice #3`，**`Pos = (60.0, 6.0)`（X 保持 `60.0` 零弹跳）**。<br/>• `F29` 收束为纯 `Dash`；`F45` 达 `exit_time=1.0` 自动启动 `Dash -> Idle` 回环，`F52` 切回 `slice #1`，`F59` 精确回到 `(0.0, 0.0)`。 |
| **`AB-06`**<br/>零时长硬切打断与不可打断锁存 | `BlendInterrupt.mscene.ron` | 1. `F65` 重进 `T0`，`F70` 触发 `DoCancel`（`Any State -> Cancel, 0.00s`）。<br/>2. 将 `T0.interruptible` 设为 `false`，混合中途点 `Fire` 触发器观察排队与完成后消费。 | • `F70` 当步清空活跃混合，瞬切 `Cancel (tick 0, slice #4, Pos=(-40,0))`。<br/>• `interruptible=false` 期间触发器按钮保持琥珀 **`Armed! (Queued)`**、读数卡显锁标，待 $u=1.0$ 后下一子步立即触发转移并归零。 |
| **`AB-07`**<br/>`Play / Pause / Step / Stop` 六要素恢复 | `BlendDual.mscene.ron` | 1. 先改一笔场景属性置 `scene_dirty=true`，开启编辑过渡预览暂停于 `Step 15/30`。<br/>2. 按 `Ctrl+P` 进 `Play`，`Step` 至 `F44` 后 `Pause` 刷新多次 UI，再按 `Stop`。 | • `Play` 严守 `F0` 起播（不泄露编辑预览第 `15` 步）；`Pause` 零漂移。<br/>• `Stop` 后 100% 恢复作者基准值、选中项、场景 Undo 栈、`scene_dirty == true` 及 **`Step 15/30` 暂停预览态**。 |
| **`AB-08`**<br/>旧资产硬切 100% 零回归 | `assets/sprite-canvas-animation/scenes/Animator.mscene.ron` | 只读打开含旧 `duration: 0.25` 的 `Animation.controller.ron`，检视 `Idle -> Alert` 并运行 `F29 / F30`。 | • 打开 `controller_dirty == false`，侧栏显示 `Instant Cut → tick 0 (0.00s)` 及旧 3D `duration` 忽略说明。<br/>• `F29` 为 `slice #7`，**`F30` 零延迟硬切至 `Alert` `slice #19`** 且 `Slot 2` 当步归还 `(1,1,1), 1.0, (0,0)`。 |
| **`AB-09`**<br/>`880 × 640` 窄窗与 `200 px` 窄栏几何 | `BlendDual.mscene.ron` | 将主窗口设为 `880 × 640`，分别测试 `aw = 520 px`、`aw = 360 px` 与 `iw = 200 px` 下的 Animator / Timeline / Inspector。 | • 滑条自动切双行堆叠，`AnimatorSidebarScroll` 可正常滚检全部参数与读数卡，`aw < 480 px` 自动切换上下分栏／页签；全控件 `overflow_x == 0 px`，零文字重叠裁切。 |
| **`AB-10`**<br/>门禁与自清理合规 | 全仓门禁与夹具 | 执行 `python scripts/check-arch.py` 与 `npm run check:asset-meta`。 | • 新增／修改源码单文件均 `<= 600` 行，`.meta` 侧车 `100%` 配对，无任何验证产物污染 `docs/`。 |
