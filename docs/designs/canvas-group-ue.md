# CanvasGroup Inspector、层级继承反馈与双端预览 UE 规格

- **任务编号**：`task_038c2cba`（前置界面 UE 设计与实现后界面走查基准）
- **正式系统规格**：[canvas-group.md](canvas-group.md)（`task_0f720369`，Phase 2B）
- **关联界面基线**：[canvas-focus-navigation-ue.md](canvas-focus-navigation-ue.md) · [canvas-standard-controls-ue.md](canvas-standard-controls-ue.md) · [canvas-mask-scroll-input-ue.md](canvas-mask-scroll-input-ue.md) · [canvas-auto-layout-ue.md](canvas-auto-layout-ue.md)
- **源码衔接锚点**：[canvas_menus.rs](../../crates/me-editor/src/canvas_menus.rs) · [inspector_2d.rs](../../crates/me-editor/src/inspector_2d.rs) · [inspector_2d_actions.rs](../../crates/me-editor/src/inspector_2d_actions.rs) · [insp_widgets.rs](../../crates/me-editor/src/insp_widgets.rs) · [inspector_canvas_controls.rs](../../crates/me-editor/src/inspector_canvas_controls.rs) · [rect_tool.rs](../../crates/me-editor/src/rect_tool.rs) · [theme_ext.rs](../../crates/me-editor/src/theme_ext.rs)（遵守 [check-arch.py](../../scripts/check-arch.py) 单文件 `<= 600` 行门禁）

---

## 1. 设计目标、模块拆分、挂载入口与自绘铁律

### 1.1 核心体验目标与单文件门禁拆分

本规格基于 [canvas-group.md](canvas-group.md) 定义的 `CanvasGroup` 四字段与 `EffectiveCanvasGroup` 八态继承真值，统一编辑器与运行态五个层面的交互表达：
1. **组件挂载、移除与声明式绑定扩展**：复用现有菜单引擎与 `TransactionLog`，提供自动补齐 `RectTransform` 的单事务挂载、组件菜单重置／移除及按钮 `SetCanvasGroupState` 动作配置。
2. **四字段编辑、滑条实时预览合并与键盘撤销**：沿用 `insp_widgets` 与 `field_box` 构建 `Alpha`、`Interactable`、`Blocks Raycasts`、`Ignore Parent Groups`，通过 `AlphaDragSession` 实现双视口零延迟整树半透明预览与松手单事务合并。
3. **作者值 vs 有效值对比、四类状态表、配置归因与一键恢复**：在组宿主与受控后代实体上同时区分**可见（Visible）**、**可点（Clickable）**、**会屏蔽（Blocks Raycasts）**、**可聚焦（Focusable）**四类运行状态，定位最近约束祖先并提供跳转与豁免恢复入口。
4. **`200 px` 极窄栏零裁切响应布局**：沿用 `inspector_available_width < 260.0 px` 断点，保证 `880 × 640` 窗口与 `200 px` 宽 Inspector 下滑条、数值框、长标签复选框与恢复按钮无重叠、无截断。
5. **Scene 2D 编辑可拾取保障与 Game／Player 纯净预览走查**：区分 Scene 2D 作者态穿透选框／状态角标与 Game／`me-player` 纯净运行态渲染、在途捕获取消（`ReceiverInvalid`）及五级同帧焦点迁移。

鉴于当前 `inspector_2d.rs`（`473` 行）、`inspector_2d_actions.rs`（`533` 行）与 `rect_tool.rs`（`574` 行）已接近 `600` 行门禁，编辑器侧按以下子模块切分：

| 模块路径 | 行数上限 | 核心职责边界 |
| --- | --- | --- |
| `crates/me-editor/src/inspector_canvas_group.rs` | `<= 420` 行 | 构建 `Fold_CanvasGroup` 四字段面板、有效态四维胶囊与归因卡 `"CanvasGroupEffectiveHint"`、无组件后代继承提示条 `"CanvasGroupInheritedBanner"`、Hierarchy 微章及 `< 260 px` 窄栏堆叠布局。 |
| `crates/me-editor/src/inspector_canvas_group_actions.rs` | `<= 320` 行 | 处理 `"Add2D_CanvasGroup"`、`"Reset2D_CanvasGroup"`、`"Remove2D_CanvasGroup"`、`AlphaDragSession` 拖拽合并、一键豁免／恢复事务、约束源定位及 `SetCanvasGroupState` 绑定动作编辑。 |
| `crates/me-editor/src/headless_canvas/canvas_group.rs` | `<= 460` 行 | 承载 `--nographics --verify-canvas-group <dir>` 下的挂载撤销、滑条单事务合并、四态归因断言、`200 px` 窄栏几何校验、`Play / Stop` 恢复及 23 步离屏核验。 |

### 1.2 编辑器自绘与双视口隔离三条铁律

1. **装饰子节点 `"::"` 冒泡约定**：所有按钮、数值框、状态胶囊与折叠归因卡内部的图标、文本及折行续行节点命名必须包含 `"::"`（如 `"CanvasEdit_CanvasGroupAlpha::Value"`、`"CanvasGroupPingSourceBtn::lbl"`、`"CanvasGroupEffectiveHint::line_1"`），确保 `me_ui` 点击事件准确冒泡至父级交互节点。
2. **细几何体显式 `corner_radius: 0.0`**：凡宽度或高度 `<= 4.0 px` 的节点——包括面板内 `1.0 px` 分隔线（`kit::hline`）、Scene 2D 选中框线段、`UiInputField` 的 `2.0 px` 光标与 `1.5 px` IME 下划线——必须显式设置 `corner_radius: 0.0`，防止 `SDF_UI_WGSL` 默认圆角（`6.0 px`）丢弃片元。
3. **`Game` 视口渲染目标纯净隔离**：Scene 2D 专用的 `0` 透明度虚框手柄、状态角标 `"scene_view::cg_tag"` 与导航流向线仅在 `Scene` 视口叠层绘制，严禁写入 `Game` 视口（`view_id = 2`）离屏纹理，确保 Editor `Game` 视口与独立 `me-player`（`view_id = 1`）逐像素一致。

### 1.3 组件挂载、重置、移除入口与 Hierarchy 微章

在 [canvas_menus.rs](../../crates/me-editor/src/canvas_menus.rs) 的 `component_entries`（涵盖顶栏 `Component > UI` 与 Inspector 底部 `Add Component > UI`）及组件折叠头注册以下入口：

| 入口位置 | 菜单文案 / 控件 | 固定 Action ID | 启用条件与单笔 `TransactionLog` 契约 |
| --- | --- | --- | --- |
| `Component > UI` 与 `Add Component > UI` | `Canvas Group`（图标 `ic::LAYERS`，色 `pk::IC_CANVAS`） | `Add2D_CanvasGroup` | • 选中实体未挂载 `CanvasGroup` 且非只读锁定时可点；已挂载时菜单项置灰并显示右侧提示 `"Already added"`（单实体限挂 `1` 个）。<br/>• 若目标实体尚无 `RectTransform`，在同一笔 `"Add Canvas Group"` `TransactionBatch` 中同步插入 `RectTransform::default()` 与 `CanvasGroup::default()`；执行一次 `Ctrl+Z` 同步移除两者。<br/>• 允许挂载于 `UiCanvas` 根实体、普通 UI 子树容器或叶子交互控件。 |
| `Fold_CanvasGroup` 标题栏右侧 `[⋮]` 菜单 | `Reset`<br/>`Remove Component` | `CompMenu_CanvasGroup`<br/>`Reset2D_CanvasGroup`<br/>`Remove2D_CanvasGroup` | • `Reset2D_CanvasGroup`：当任意字段偏离默认值 `(1.0, true, true, false)` 时可点，提交单笔 `"Reset Canvas Group"` 事务并同帧刷新双视口。<br/>• `Remove2D_CanvasGroup`：提交单笔 `"Remove Canvas Group"` 事务移除 `CanvasGroup`，完整保留 `RectTransform`、子实体层级及兄弟排序；一次 `Ctrl+Z` 原样恢复原字段值。 |
| `Fold_UiButton` 的 `On Click ()` 下拉菜单 | `Set Canvas Group State` | `UiBtnActionPickBtn`（新增枚举项） | 映射 `ButtonClickBinding::SetCanvasGroupState`，展开目标名 `"ActionTarget"` 与四项可选覆写行（见 §2.3），支持无脚本配置自禁用孤岛或模态面板开关。 |

**Hierarchy 行内微章规范**（沿用 [appearance.rs](../../crates/me-editor/src/inspector_canvas_controls/appearance.rs) 的 `15 px` 高胶囊微章，`FontKind::Mono` `10 px`）：

| 实体挂载与状态条件 | 常规微章文案（列宽 `>= 220 px`） | 窄列缩写（`< 220 px`） | 语义色 `[fill, border, text]` | 走查识别目的 |
| --- | --- | --- | --- | --- |
| `CanvasGroup` 正常可见可交互（`!ignore`, `α == 1.0`, `inter && block`） | `Group` | `CG` | 青蓝 `[0x1A2E44FF, 0x38BDF8FF, 0x79C0FFFF]` | 标识子树透明度／交互门控宿主 |
| `CanvasGroup` 半透明可交互（`!ignore`, `0 < α < 1`, `inter && block`） | `Group·<NN>%`（如 `Group·60%`） | `CG` | 青蓝 `[0x1A2E44FF, 0x38BDF8FF, 0x79C0FFFF]` | 一眼定位淡入淡出降权层 |
| `CanvasGroup` 豁免孤岛根（`ignore_parent_groups == true`） | `Group↑` | `CG↑` | 翠绿 `[0x193226FF, 0x3FB950FF, 0x7EE787FF]` | 标示截断祖先约束的豁免子树根（如 `S3_Exempt_ChildGroup`、`S5_Island_Btn`） |
| `CanvasGroup` 禁用但阻断（`!inter && block`） | `Group·Shield` | `CG!` | 琥珀 `[0x3B2E1AFF, 0xD29922FF, 0xF2CC60FF]` | 标示吞没点击与滚轮的模态屏蔽层（如 `S2_BlockerA_Group`） |
| `CanvasGroup` 穿透或全透明（`!block` 或 `α == 0.0`） | `Group·Pass` 或 `Group·0%` | `CG∅` | 暗灰 `[0x23272EFF, 0x4B5263FF, 0x7F8796FF]` | 标示射线穿透层（`S2_PassB_Group`）或隐形热区（`S1_Ghost_Group`） |

---

## 2. Inspector 字段布局、滑条拖拽合并、键盘交互与窄栏适配

### 2.1 `Fold_CanvasGroup` 宽栏与 `200 px` 极窄栏布局示意

`CanvasGroup` 无独立 `enabled` 布尔位（组件存在即参与求值），因此统一采用 `insp_widgets::component_header`（不带标题栏复选框，避免与 `Interactable` 混淆；当 `ignore_parent_groups == true` 时标题后缀显示 `"Canvas Group · Exempt"`）：

```text
[常规宽栏 iw >= 260 px · 示例: S3_Normal_ChildGroup (#320), 父组 S3_Nested_OuterGroup (#310) 为 (0.5, F, F, F)]
v [⧉] Canvas Group                                                      [⋮]
  Alpha                 [========●=========] [  0.50]   <-- CanvasGroupAlphaSlider + CanvasEdit_CanvasGroupAlpha
  [x] Interactable                                      <-- CanvasGroupInteractableToggle (作者值 true)
  [x] Blocks Raycasts                                   <-- CanvasGroupBlocksRaycastsToggle (作者值 true)
  [ ] Ignore Parent Groups                              <-- CanvasGroupIgnoreParentToggle (作者值 false)
  -------------------------------------------------------------------------
  Effective State (Inherited from Parent Groups)        <-- CanvasGroupEffectiveHint 归因与四态区
  [◐ Visible: 0.25]  [✕ Clickable: No]
  [⇢ Blocks: No   ]  [✕ Focusable: No]
  • Alpha: 0.50 (local) × 0.50 ('S3_Nested_OuterGroup' #310) = 0.25
  • Interactable: Off — gated by 'S3_Nested_OuterGroup' (#310)
  • Blocks Raycasts: Off — pass-through via 'S3_Nested_OuterGroup' (#310)
  [Select 'S3_Nested_OuterGroup']  [Ignore Parent Groups]

[极窄栏 200 px <= iw < 260 px · 零截断垂直堆叠态]
v [⧉] Canvas Group · Exempt             [⋮]
  Alpha                            [  0.80]   <-- 首行: 左标签 + 右侧 64px 精确数值框
  [=============●=====]                       <-- 次行: 全宽滑轨 (>= 184px, 拖拽精度充足)
  [x] Interactable
  [x] Blocks Raycasts
  [x] Ignore Parent Groups
  -----------------------------------------
  Effective State (Exempt Island Root)
  [● Visible 0.80] [✓ Clickable ]
  [■ Blocks  Yes ] [✓ Focusable ]
  Ignores 'S3_Nested_OuterGroup' (#310);
  anchors own subtree with local values.
  [Select 'S3_Nested_OuterGroup']
  [Restore Full Alpha (1.00)]
```

### 2.2 四项作者字段规格与固定 Widget ID 全表

| 字段标签 | 固定 Widget ID | 控件组合与类型 | 默认值与校验／编辑规则 |
| --- | --- | --- | --- |
| `Alpha` | `CanvasGroupAlphaSlider`<br/>`CanvasEdit_CanvasGroupAlpha` | 比例滑轨（`pk::PINK` 填充 + `12×12` `pk::HI` 圆柄）+ `field_box` 数值输入框 | • 默认 `1.00`，有效闭区间 `[0.0, 1.0]`，常规保留 `2` 位小数（如 `0.25`，输入 `0.125` 时按 `fmt_num` 保留至 `3` 位小数 `0.125`）。<br/>• 键入有限超界值（如 `1.8` 或 `-0.5`）提交时经 `normalize_group_alpha` 自动钳制为 `1.0` 或 `0.0`（`-0.0` 归一为 `0.0`）；键入非法非数字草稿（如 `"abc"`）激活态描红框 `pk::ERR`，提交时拒绝写入、触发 `200 ms` 红框闪烁并回退原值。<br/>• 若受 Timeline / Animator 预览驱动，标题旁展示青色状态点 `● Driven by Timeline Preview`。 |
| `Interactable` | `CanvasGroupInteractableToggle` | `checkbox_box`（`16×16`）+ 行标签 | 默认 `true`。控制本节点及未豁免后代控件是否允许点击响应、滚轮消费、焦点驻留与文本编辑。Play 态取消勾选当帧触发在途捕获取消与五级焦点迁移。 |
| `Blocks Raycasts` | `CanvasGroupBlocksRaycastsToggle` | `checkbox_box`（`16×16`）+ 行标签 | 默认 `true`。控制本节点及未豁免后代中 `raycast_target == true` 的图元是否拦截指针射线与滚轮命中；取消勾选使点击与滚轮直穿底层。 |
| `Ignore Parent Groups` | `CanvasGroupIgnoreParentToggle` | `checkbox_box`（`16×16`）+ 行标签 | 默认 `false`。勾选后截断全部严格祖先 `CanvasGroup` 的透明度乘算与布尔与门，以当前节点自身 `CanvasGroup` 作为新子树根向下传递。 |
| 有效态与归因卡 | `CanvasGroupEffectiveHint` | 四态胶囊矩阵 + 归因列表 + 恢复按钮行 | 固定常驻于 `Fold_CanvasGroup` 底部：当有效态等于单位元 `(1.0, true, true)` 且 `!ignore_parent_groups` 时折叠为单行灰字摘要 `"✓ Effective: Alpha 1.00 · Visible · Clickable · Blocks · Focusable"`（`pk::MUTED`）；一旦存在局部降权、父组继承折算或开启豁免，自动展开完整四态胶囊与归因详情（见第 3 章）。 |

### 2.3 `Fold_UiButton` 新增 `Set Canvas Group State` 动作字段布局

当 `UiBtnActionPickBtn` 选中 `"Set Canvas Group State"` 时，在 `Fold_UiButton` 内展开局部覆写配置区（仅勾选覆写开关的字段写入 `Some(_)`，未勾选保持 `None` 不改动目标原值）：

| 子行标签 | 固定 Widget ID | 交互语义 |
| --- | --- | --- |
| `Target Entity` | `CanvasEdit_ActionTarget`（复用 `"ActionTarget"`） | 按 `(HierarchyOrder, Entity::to_bits())` 匹配首个存活且 `SceneName == target_name` 的已挂 `CanvasGroup` 实体；当同场景无匹配或目标未挂 `CanvasGroup` 时，下方显示琥珀色非阻塞提示 `"⚠ Target '<name>' has no CanvasGroup (no-op at runtime)"`。 |
| `Set Alpha` | `UiBtnCgOverrideAlphaToggle` + `CanvasEdit_ActionCgAlpha` | 左复选框控制 `alpha.is_some()`；勾选后右侧激活 `[0.0, 1.0]` 数值框（默认 `1.0`）。 |
| `Set Interactable` | `UiBtnCgOverrideInteractableToggle` + `UiBtnCgInteractableToggle` | 左复选框控制 `interactable.is_some()`；勾选后右侧显示目标值开关（默认 `false`，匹配 `S5_Island_Btn` 自禁用场景）。 |
| `Set Blocks Raycasts` | `UiBtnCgOverrideBlocksToggle` + `UiBtnCgBlocksToggle` | 左复选框控制 `blocks_raycasts.is_some()`；勾选后右侧显示目标值开关。 |
| `Set Ignore Parent` | `UiBtnCgOverrideIgnoreToggle` + `UiBtnCgIgnoreToggle` | 左复选框控制 `ignore_parent_groups.is_some()`；勾选后右侧显示目标值开关。 |

### 2.4 键盘操作、`AlphaDragSession` 单事务合并与 `Undo / Redo` 矩阵

| 操作路径 | 输入动作序列 | 实时视口反馈 | `TransactionLog` 撤销栈契约 |
| --- | --- | --- | --- |
| **滑条连续拖拽** | 在 `CanvasGroupAlphaSlider` 按下左键 $\to$ 多帧拖动（含移出 Inspector 面板边界）$\to$ 松开左键 | 按下记录 `before: CanvasGroup`；拖动每帧直写 `world` 并调用 `app.tick_edit_only()` 重建 Scene／Game `CanvasFrame`，整棵未豁免后代子树实时平滑变暗，豁免孤岛子树像素 `±0` 不变 | 拖动期间压入 **`0` 条**事务；松手时若 `alpha.to_bits() != before.alpha.to_bits()`，先暂态写回 `before` 再经 `edit_components` 提交**恰好 `1` 条** `"Edit Canvas Group Alpha"` 事务；值未变则 `0` 条。 |
| **滑条拖拽中断** | 拖拽中途按 `Escape`、窗口失焦、切换选中实体或点击 `Play` | 立即将 `world` 还原为 `before` 并刷新 Scene／Game `CanvasFrame` | 销毁 `AlphaDragSession`，产生 **`0` 条**撤销记录，零脏标污染。 |
| **数值框键盘编辑** | 点击 `CanvasEdit_CanvasGroupAlpha` $\to$ 输入数字 $\to$ `Enter` / `Tab` / 失焦提交；或按 `Escape` 取消 | 输入期间仅更新 `numeric_draft`；`Enter` / `Tab` 提交当帧刷新整树透明度；`Escape` 退出编辑还原原文本 | 有效变更提交 **`1` 条** `"Edit Canvas Group Alpha"` 事务；`Escape` 或非法输入产生 **`0` 条**事务；`Tab / Shift+Tab` 在 Inspector 可输入槽间顺序流转。 |
| **复选框点击切换** | 点击 `Interactable` / `Blocks Raycasts` / `Ignore Parent Groups` | 当帧重算子树 `EffectiveCanvasGroup`（Play 态同步执行捕获清理与焦点恢复） | 每次切换提交 **`1` 条** `"Edit Canvas Group"` 事务。 |
| **撤销与重做** | `Ctrl+Z`（`Undo`）/ `Ctrl+Y` 或 `Ctrl+Shift+Z`（`Redo`） | 无论是字段修改、挂载／移除组件还是删除含 `CanvasGroup` 的父实体（`RemovedEntity` 还原），当帧立即触发 `tick_edit_only()` 重建 Scene／Game `CanvasFrame` | 单步完整还原 `CanvasGroup` 作者值与整树派生状态；未挂 `RectTransform` 空实体挂载后的单次 `Ctrl+Z` 同步撤回 `CanvasGroup` 与 `RectTransform`。 |
| **`Play -> Stop` 周期** | 进入 `Play` $\to$ 脚本／回调／Inspector 临时修改 `CanvasGroup` $\to$ 点击 `Stop` | `Play` 期实时响应交互门控与透明度动画；`Stop` 瞬间还原编辑态作者快照 | `Play` 期变更不写入编辑态撤销栈；`Stop` 后全部 `CanvasGroup` 精确恢复 `edit_snapshot` 且 **`scene_dirty == pre_play_dirty`**。 |

### 2.5 `200 px` 极窄栏响应式断点规则

沿用 [insp_widgets.rs](../../crates/me-editor/src/insp_widgets.rs) 与 [inspector_canvas_controls.rs](../../crates/me-editor/src/inspector_canvas_controls.rs) 的 `iw = inspector_available_width(tree, body) < 260.0 px` 断点：

| 区域 | 常规宽栏（`iw >= 260 px`） | 极窄栏（`200 px <= iw < 260 px` / `880 × 640` 窗口） | 最小几何与防截断保证 |
| --- | --- | --- | --- |
| 面板内边距 | `[18.0, 2.0, 12.0, 10.0]`（`iw < 300` 时 `[12, 2, 8, 8]`） | `compact_inspector_section` 自动收紧为 `[8.0, 2.0, 8.0, 8.0]` | 内容净宽 `>= 184 px` |
| `Alpha` 滑条与数值框 | 左标签（`68..96 px`）+ 中滑轨（`flex_grow: 1`）+ 右数值框（`52 px`）单行并排 | 拆为双行 `"CanvasGroupAlpha::group"`：首行左 `"Alpha"` + 右 `64 px` 宽 `CanvasEdit_CanvasGroupAlpha`；次行全宽 `CanvasGroupAlphaSlider` | 滑轨净宽 `>= 184 px`（每 `0.01` 步进 `>= 1.84 px`），数值框绝不挤压滑轨 |
| 三枚布尔复选框 | `prop_row` 左标签右勾选框（或紧凑行） | 统一使用单行紧凑左勾选框 `[16×16] + 6px gap + Label` 全宽排布 | `"Ignore Parent Groups"` 完整单行显示，零省略号 |
| 四态胶囊与恢复按钮 | 四态 `2 × 2` 网格 + 恢复按钮双列并排（`iw >= 310 px` 时 `chunks(2)`） | 四态紧凑 `2 × 2` 胶囊（每枚 `>= 88 × 20 px`）+ `wrapped_label` 多行归因 + 恢复按钮单列全宽堆叠（`chunks(1)`，高 `24 px`） | 右缘留白 `>= 6 px`，按钮文案完整可读 |

---

## 3. 层级继承反馈、四类状态表、配置归因与一键恢复入口

### 3.1 可见、可点、会屏蔽与可聚焦四类状态真值对照表

编辑器 Inspector（`"CanvasGroupEffectiveHint"` 与 `"CanvasGroupInheritedBanner"`）及验收走查统一按以下**四类正交运行状态**解析任意画布节点 $E$（设其有效组状态为 $E_{\text{eff}} = (\alpha_{\text{eff}}, I_{\text{eff}}, B_{\text{eff}})$）：

1. **可见（Visible）**：由 $\alpha_{\text{eff}} > 0.0$ 决定（$\alpha_{\text{eff}} == 0.0$ 时 `draw_commands` 抑制全部颜色 Quad 提交，但启用态 `UiMask` 孔径不受缩放）。
2. **可点（Clickable）**：由 **$I_{\text{eff}} \land B_{\text{eff}}$**（对具体控件还需 `own_interactable && raycast_hit_eligible`）共同决定——既要接住指针射线，又要处于可激活态。
3. **会屏蔽（Blocks / Shields Raycasts）**：由 **$B_{\text{eff}} == \text{true}$**（且自身或未豁免子孙含 `raycast_target == true` 图元）决定——即使 $I_{\text{eff}} == \text{false}$ 不可点，只要 $B_{\text{eff}} == \text{true}$，指针点击与滚轮仍在此层终止，绝不穿透到底层控件。
4. **可聚焦（Focusable）**：由 **$I_{\text{eff}} == \text{true}$**（对具体控件还需 `own_interactable && nav.mode != None && send_navigation_events`）决定——即使 $\alpha_{\text{eff}} == 0.0$ 不可见或 $B_{\text{eff}} == \text{false}$ 鼠标穿透，键盘 `Tab`／方向键与手柄仍可正常落焦并按 `Space / Enter / South` 触发。

八种拓扑场景（`T01..T08`）与主夹具分区的四类状态真值全表：

| 编号与典型拓扑 | 父有效态 $P$ | 局部 `CanvasGroup` $(\alpha, \text{inter}, \text{block}, \text{ignore})$ | 有效态 $(\alpha_{\text{eff}}, I_{\text{eff}}, B_{\text{eff}})$ | 1. 可见（Visible） | 2. 可点（Clickable） | 3. 会屏蔽（Blocks） | 4. 可聚焦（Focusable） | Inspector 四态胶囊色与典型夹具实体 |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| **`T00` 默认全通** | `(1.00, T, T)` | `(1.00, T, T, F)` | `(1.00, T, T)` | **是**（`1.00` 原色） | **是** | **是**（正常命中） | **是** | 全绿 `pk::OK` · `S4` 初态、`S5_Form_Group` 初态 |
| **`T01` 无组件继承** | `(0.60, F, T)` | `None`（无组件） | `(0.60, F, T)` | **是**（`0.60` 半透） | **否**（父组禁用） | **是**（随父阻断底层） | **否**（父组禁用） | 琥珀屏蔽态 · `S2_ShieldA_Btn (#203)` |
| **`T02` 隐形热区** | `(1.00, T, T)` | `(0.00, T, T, F)` | **`(0.00, T, T)`** | **否**（`0.00` · `0` Quad） | **是**（拦截点击） | **是**（遮挡右半底层） | **是**（在 `Tab` 环内） | `Visible: No (pk::WARN)` + 后三项 `Yes (pk::OK)` · `S1_Ghost_Group (#102)` / `S1_Ghost_Btn (#103)` |
| **`T03` 禁用模态盾** | `(1.00, T, T)` | `(0.60, F, T, F)` | **`(0.60, F, T)`** | **是**（`0.60` 降权灰） | **否**（点击 `0` 触发） | **是**（吞没点击与滚轮） | **否**（`Tab` 跳过） | `Blocks: Shield (pk::WARN)`，`Clickable/Focusable: No (pk::MUTED)` · `S2_BlockerA_Group (#202)` |
| **`T04` 禁用穿透层** | `(1.00, T, T)` | `(0.50, F, F, F)` | **`(0.50, F, F)`** | **是**（`0.50` 降权灰） | **否**（点击直穿底层） | **否**（点击与滚轮穿透） | **否**（`Tab` 跳过） | `Visible: 0.50 (pk::INFO)`，后三项 `No / Pass (pk::MUTED)` · `S2_PassB_Group (#220)` |
| **`T05` 纯键柄 HUD** | `(1.00, T, T)` | `(1.00, T, F, F)` | **`(1.00, T, F)`** | **是**（`1.00` 原色） | **否**（鼠标穿透） | **否**（滚轮／点击穿透） | **是**（键柄正常聚焦确认） | `Visible/Focusable: Yes (pk::OK)`，`Clickable/Blocks: Pass (pk::INFO)` · 纯手柄浮层 |
| **`T06` 普通嵌套乘算** | `(0.50, F, F)` | `(0.50, T, T, F)` | **`(0.25, F, F)`** | **是**（`0.25 = 0.5×0.5`） | **否**（受父组禁用穿透） | **否**（受父组穿透） | **否**（受父组禁用） | 作者值 `T/T` 与有效值 `F/F` 高对比高亮 · `S3_Normal_ChildGroup (#320)` |
| **`T07` 豁免孤岛根** | `(0.50, F, F)` | `(0.80, T, T, T)` | **`(0.80, T, T)`** | **是**（`0.80` 截断父组） | **是**（独立可点） | **是**（独立命中） | **是**（独立入焦点环） | 翠绿 `Exempt` 徽标 + 四项 `Yes` · `S3_Exempt_ChildGroup (#330)`、`S5_Island_Btn (#510)` |
| **`T08` 豁免内孙组** | `(0.80, T, T)` | `(0.50, T, T, F)` | **`(0.40, T, T)`** | **是**（`0.40 = 0.8×0.5`） | **是**（承接孤岛根） | **是** | **是** | 归因链止于 `#330` 孤岛根 · `S3_Exempt_GrandchildGroup (#340)` |

### 3.2 无组件后代继承提示条（`"CanvasGroupInheritedBanner"`）与冲突消歧

当选中实体**自身未挂载 `CanvasGroup`**，但其激活祖先链上存在生效的 `CanvasGroup`（使 `EffectiveCanvasGroup != IDENTITY`，或隶属某 `ignore_parent_groups == true` 孤岛子树），在 `Fold_Rect` 正下方（具体渲染／交互组件折叠头上方）渲染紧凑只读归因卡 `"CanvasGroupInheritedBanner"`：

```text
[选中 S2_ShieldA_Btn (#203) · 自身无 CanvasGroup, Local UiButton.interactable = true]
+-------------------------------------------------------------------------+
| [⧉] Inherited Canvas Group State · via 'S2_BlockerA_Group' (#202)       |
| [◐ Visible: 0.60] [✕ Clickable: No] [■ Blocks: Shield] [✕ Focusable: No]|
| Local Button 'Interactable' is On, but parent group #202 sets           |
| Alpha = 0.60, Interactable = Off, Blocks Raycasts = On (blocks underlay)|
| [Select 'S2_BlockerA_Group']   [Exempt This Node]                       |
+-------------------------------------------------------------------------+
```

**局部属性与继承属性并存时的精确归因文案规则**：
1. **父组与局部双重门控消歧**：
   - 若 `I_eff == false` 而控件自身 `own_interactable == true`：提示 `"Local Interactable is On, but overridden to Disabled by '<AncestorName>' (#<id>)"`（避免用户反复开关自身 `Interactable` 无果）。
   - 若 `B_eff == true` 但当前 `UiImage / UiText` 自身 `raycast_target == false`（且无 `raycast_target == true` 子节点）：在 `Blocks` 胶囊显示 `"Blocks: Off (Local Raycast=Off)"`，明确告知局部未开射线目标。
   - 若 `I_eff == true` 但控件自身 `UiNavigation.mode == NavigationMode::None` 或画布 `!send_navigation_events`：在 `Focusable` 胶囊显示 `"Focusable: No (Nav Muted)"`，区分组禁用与导航关闭。
2. **多层嵌套归因链裁剪**：
   - 沿 `ParentEntity` 自底向上回溯至画布根，遇到首个 `ignore_parent_groups == true` 祖先即停止向上追溯（明确标注 `"Anchored at exempt group '<Name>' (#<id>)"`）；
   - `Alpha` 列出全部 `alpha < 1.0` 的有效贡献者乘式（如 `0.80 (#330) × 0.50 (#340) = 0.40`）；`Interactable` 与 `Blocks Raycasts` 精准指向最近一个置 `false` 的祖先实体名与 `#stable_id`。

### 3.3 配置归因与一键恢复入口矩阵

| 当前选中实体场景 | 触发条件 | 恢复／定位按钮文案与固定 Widget ID | 点击行为与撤销保证 |
| --- | --- | --- | --- |
| **受父组约束的任意节点**（含无组件后代与未豁免子组） | 存在生效的祖先 `CanvasGroup` 改变当前有效态 | **`[Select '<SourceName>']`**<br/>`CanvasGroupPingSourceBtn` | 在 Hierarchy 自动展开祖先链并将选中焦点切至最近约束源 `CanvasGroup` 实体（纯视图导航，`0` 条场景事务）。 |
| **无组件后代节点被祖先组禁用／穿透／变暗** | 自身无 `CanvasGroup` 且 `Effective != IDENTITY` | **`[Exempt This Node]`**<br/>`CanvasGroupAddExemptBtn` | 单笔 `"Exempt From Parent Canvas Groups"` 事务为当前实体挂载 `CanvasGroup { alpha: 1.0, interactable: true, blocks_raycasts: true, ignore_parent_groups: true }`，立即生成如 `S5_Island_Btn` 的独立可交互孤岛；一次 `Ctrl+Z` 移除该组件并恢复受控态。 |
| **已挂 `CanvasGroup` 的子组被祖先组压制** | `local.is_some()`、`!ignore_parent_groups` 且父有效态 `P != IDENTITY` | **`[Ignore Parent Groups]`**<br/>`CanvasGroupQuickExemptBtn` | 等效勾选 `CanvasGroupIgnoreParentToggle = true`，单笔 `"Edit Canvas Group"` 事务截断祖先约束并保留当前局部四字段。 |
| **已挂 `CanvasGroup` 自身处于非默认门控态** | `alpha < 1.0 \|\| !interactable \|\| !blocks_raycasts` | **`[Restore Full Visibility & Input]`**<br/>`CanvasGroupRestoreDefaultBtn` | 单笔 `"Restore Canvas Group"` 事务将 `(alpha, interactable, blocks_raycasts)` 恢复为 `(1.0, true, true)`（保留 `ignore_parent_groups` 原设置，避免意外破坏孤岛拓扑）。 |
| **组件脱离激活 `UiCanvas`** | `canvas_ancestor(world, entity).is_none()` | **`[Move Under Canvas]`**<br/>复用 `"FixOrphanUiBtn"` | 在 `Fold_CanvasGroup` 顶部显示琥珀提示 `"⚠ Outside active Canvas: Effective state stays identity"` 并提供一键移入画布入口。 |

---

## 4. Scene 2D 与 Game／Player 预览规范及运行态取消迁焦视觉契约

### 4.1 Scene 2D 视口 vs Game／Player 视口行为对照表

| 维度 | Scene 2D 视口（`view_id = 0`，作者编辑态） | Game 视口（`view_id = 2`）与 `me-player`（`view_id = 1`） |
| --- | --- | --- |
| **透明度与 `Disabled` 色渲染** | **所见即所得（WYSIWYG）**：实时按 `EffectiveCanvasGroup` 执行逐图元顶点 Alpha 乘算、`effective_alpha <= 0.0` 零颜色 Quad 抑制及 `!effective_interactable` 的 `Disabled` 乘算色。 | 与左列共享同一套 `canvas_draw.rs` 渲染管线，逐像素完全一致；无离屏 RT 额外分配，重叠半透明兄弟保持树序先后混合。 |
| **`UiMask` / `RectMask2D` 裁剪孔径** | 遮罩几何与源纹理 Alpha 阈值裁剪不受 `effective_alpha` 缩放；父遮罩 `alpha == 0.0` 时内部 `ignore_parent_groups = true` 豁免子节点仍严格按父孔径裁剪。 | 与左列一致（`alpha == 0.0` 的启用态 `UiMask` 强制 `ColorWrites::empty()` 写入 `Stencil8` 并配对 `MaskPop`）。 |
| **指针点选与拖拽拾取** | **编辑可拾取特权（[rect_tool.rs](../../crates/me-editor/src/rect_tool.rs) `pick_in_frame`）**：**忽略 `!effective_blocks_raycasts`、`!effective_interactable` 与 `effective_alpha == 0.0`**，确保作者在 Scene 2D 中可直接点击选中并拖拽隐形热区（`S1_Ghost_Btn`）或穿透浮层（`S2_PassB_Group`）；仅 Hierarchy 显式隐藏／锁定（`hidden_entities / locked_entities`）才跳过拾取。 | **严格运行态门控（`hit_test_detail`）**：仅命中 `raycast_target && effective_blocks_raycasts && !clipped_out` 节点；`B_eff && !I_eff` 拦截并吞没点击／滚轮，`!B_eff` 直接穿透至底层有效控件。 |
| **选中框与四态场景角标** | 选中节点的橙色包围框（`pk::RECT_OUTLINE`，线段 `corner_radius: 0.0`）与四向控制柄**恒保持 `alpha = 1.0` 不透明**（绝不随 `effective_alpha == 0.0` 消失）；当选中节点的有效态偏离全通默认或开启豁免时，在包围框左上外侧 `(x_min, y_min - 18)` 显示紧凑只读角标 `"scene_view::cg_tag"`（如 `"α=0.00 · Clickable · Blocks"`、`"α=0.60 · Shield"`、`"α=0.80 · Exempt"`）。 | **零编辑器叠层**：严禁绘制包围框、控制柄或 `"scene_view::cg_tag"`，保证纯净画面输出。 |
| **导航流向叠层联动（`canvas_nav_gizmos.rs`）** | 开启 `Nav Flow` 预览时：`!effective_interactable` 控件自动退出 `Automatic` 连线候选（若被 `Explicit` 槽指向，箭头末端显示琥珀阻尼标 `"Disabled by Group"`，不误报红色 `Missing`）；`effective_alpha == 0.0` 或 `!effective_blocks_raycasts` 但 `effective_interactable == true` 的控件**正常保留导航箭头**。 | 不绘制流向线；运行期 `Tab`／方向键／手柄严格按同构 `focusable` 谓词跳转。 |

### 4.2 运行态单帧中断清理与五级焦点迁移视觉状态流

当 `Play` 模式或 `me-player` 运行期间，脚本（如 `ScrollTripWatcher.js`、`FormFocusGate.js`）或声明式动作（`SetCanvasGroupState`）修改 `CanvasGroup` 时，必须在**同一渲染帧呈现前**经 `layout_frame` 完成四步调和，消除任何单帧残影或误触：

```mermaid
sequenceDiagram
    participant User as 外设输入 (指针 / 键盘 / IME)
    participant Script as 回调或脚本 (阶段 1/2)
    participant Runtime as CanvasRuntime::layout_frame (阶段 3)
    participant View as Game / Player 画面与宿主 IME (阶段 4)

    User->>Runtime: G12..G13 左键拖 ScrollRect 上移 48px / G20 输入 "Hero!" + Preedit("zhang")
    Script->>Runtime: G13 置 interactable=false (或 G17 置 blocks_raycasts=false / G21 置表单父组禁用)
    Runtime->>Runtime: 3.1 rebuild 全树 EffectiveCanvasGroup
    Runtime->>Runtime: 3.2 validate_pointer 发出 Cancel(ReceiverInvalid) 并锁存 ScrollGesture::Suppressed
    Runtime->>Runtime: 3.3 清理 SubmitLatch、关闭失效 DropdownPopup、丢弃 "zhang" 保留 "Hero!"
    Runtime->>Runtime: 3.4 sync_focus 五级恢复链迁焦 (G21 -> S5_Island_Btn #510; G22 -> S5_OutsideFallback_Btn #530)
    Runtime->>View: 下发 ime_allowed=false 收起候选窗 + 按新有效态提交图元 (零残影、滚动精确锁在 48.0px)
    User->>Runtime: G14 / G18 继续拖动并松开左键
    Runtime-->>View: Suppressed 全程拦截: 0 次滚动跳变、0 次内外按钮伪悬停/误点击!
```

**运行态异常中断的四项关键视觉保证**：
1. **拖拽中途失效防串击**：无论因 `interactable = false`（`S4_InteractScroll_Group`，`G13`）还是 `blocks_raycasts = false`（`S4_RaycastScroll_Group`，`G17`）中断，`ScrollRect` 内容位置立即定格在失效前最后一帧（`48.0 px`，无弹簧回弹或归零），被按住的子按钮当帧剥离 `Pressed` 态（前者变 `Disabled`，后者回 `Normal`），且后续未松手期间指针滑过任何底层哨兵按钮（`S4_UnderInteract_Btn`、`S4_UnderRaycast_Btn`）均不触发 `Hovered` 微亮，松开左键 `0` 次点击。
2. **IME 预编辑中断保已提交正文**：`UiInputField` 处于 `Composing("zhang")` 期间父组置 `interactable = false`（`G21`）时，同帧隐藏 `2.0 px` 光标与 `1.5 px` 预编辑下划线、清除未上屏 `"zhang"`、完整保留已提交 `"Hero!"`（绝不触发二次回滚或伪 `on_value_changed`），并通知窗口宿主立即收起原生中文候选框。
3. **被动迁焦落入输入框子态保护**：五级恢复链若落入另一个有效 `UiInputField`，仅置为冷蓝焦点框 **`Selected` 态（无闪烁光标、不拉起 IME）**，避免禁用某面板瞬间突然弹出系统软键盘或输入法。
4. **重启用零抢焦**：当被禁用的 `CanvasGroup` 重新恢复 `interactable: false -> true` 时，当前已获焦控件保持冷蓝 `Focused` 高亮不变；若全场原为 `focused_entity == None`，画面全部维持 `Normal` 原色，直至下一次离散导航输入才唤醒焦点。

---

## 5. 界面验收走查清单（`CG-01 ~ CG-12`）与七场景对账矩阵

### 5.1 编辑器与双端运行态 12 项走查清单

临时抓帧、日志与几何回执统一输出至 `tmp/docs-artifacts/testing-batches/canvas-group/`（严禁写入 `docs/`）：

| 走查编号 | 走查模块与场景 | 执行操作或自动化注入步骤 | 通过判定标准（含四类状态可区分核验） | 验证层级 |
| --- | --- | --- | --- | --- |
| **`CG-01`** | 组件挂载、防重与单事务补 `RectTransform` | 1) 选中无 `RectTransform` 空实体执行 `Add2D_CanvasGroup`；2) 再次打开 `Add Component > UI`；3) 按 `Ctrl+Z` 再按 `Ctrl+Y` | 首次挂载自动补齐 `RectTransform` 并展开 `Fold_CanvasGroup`（默认 `1.00, T, T, F`）；菜单项置灰显示 `"Already added"`；单次 `Ctrl+Z` 同时移除 `CanvasGroup` 与 `RectTransform`。 | 无头 `--verify-canvas-group` |
| **`CG-02`** | `Alpha` 滑条实时预览、单事务合并与 `Escape` 中断 | 对 `S3_Nested_OuterGroup` 模拟按下 `CanvasGroupAlphaSlider` 连续拖动 `3` 步后松手；再次按下拖动中途发 `Escape` | 拖动期间 Scene 与 Game 子树实时变暗（豁免子组 `#330` 像素 `±0` 不变），松手后撤销栈仅新增 **`1` 条** `"Edit Canvas Group Alpha"`；中途 `Escape` 立即还原按下前透明度且新增 **`0` 条**事务。 | 无头 + 桌面窗口复核 |
| **`CG-03`** | 数值框边界钳制与非法输入防呆 | 在 `CanvasEdit_CanvasGroupAlpha` 依次提交 `1.5`、`-0.2`、`-0.0` 及非法文本 `"abc"` | 前三者分别规范化为 `1.00`、`0.00`、`0.00`；`"abc"` 激活态描红框，提交时闪烁红框 `200 ms` 并回退原值，`0` 条脏事务。 | 无头 `--verify-canvas-group` |
| **`CG-04`** | 四类状态区分走查（隐形热区 vs 模态屏蔽 vs 穿透浮层 vs 纯键柄） | 在 `Main.mscene.ron` 依次选中 `#102 S1_Ghost_Group`、`#202 S2_BlockerA_Group`、`#220 S2_PassB_Group` 及配置 `(1.0, T, F, F)` 的测试组，核对 `CanvasGroupEffectiveHint`、Hierarchy 微章与 Scene 角标 | 四类状态胶囊与行为完全正交可分：<br/>• `#102`：`Visible=No(0.00) · Clickable=Yes · Blocks=Yes · Focusable=Yes`（微章 `Group·0%`）；<br/>• `#202`：`Visible=Yes(0.60) · Clickable=No · Blocks=Shield · Focusable=No`（微章 `Group·Shield`）；<br/>• `#220`：`Visible=Yes(0.50) · Clickable=No · Blocks=Pass · Focusable=No`（微章 `Group·Pass`）；<br/>• `(1.0,T,F,F)`：`Visible=Yes(1.00) · Clickable=No(Pass) · Blocks=Pass · Focusable=Yes`。 | 无头 `--verify-canvas-group` |
| **`CG-05`** | 作者值 vs 有效值、归因链与一键恢复 | 1) 选中无组件后代 `#203 S2_ShieldA_Btn` 与嵌套子组 `#320 S3_Normal_ChildGroup`；2) 点击 `CanvasGroupPingSourceBtn`；3) 在 `#203` 点击 `CanvasGroupAddExemptBtn` 后按 `Ctrl+Z` | `#320` 清晰并列作者值 `(0.50, T, T)` 与有效值 `(0.25, F, F)` 并指向 `#310`；`Select` 准确跳转 `#202 / #310`；点击 `Exempt This Node` 单事务挂载 `(1.0, T, T, T)` 使 `#203` 四态全绿恢复可点，`Ctrl+Z` 单步撤回。 | 无头 `--verify-canvas-group` |
| **`CG-06`** | `200 px` 极窄栏与 `880 × 640` 窗口零裁切 | 将窗口设为 `880 × 640` 且 Inspector 宽度收窄至 `200 px`，展开 `#320`（含长归因链与双恢复按钮）与 `Fold_UiButton`（`Set Canvas Group State`） | `Alpha` 自动切换双行堆叠（滑轨宽 `>= 184 px`、数值框 `64 px`），`"Ignore Parent Groups"` 零截断，四态 `2×2` 胶囊与单列全宽按钮零重叠、右缘留白 `>= 6 px`。 | 无头几何断言 |
| **`CG-07`** | Scene 2D 隐形／穿透节点直接点选与不透明线框 | 在 Scene 2D 点击 `(256, 128)` 处的全透明 `#103 S1_Ghost_Btn` 与 `(732, 176)` 处的穿透态 `#221 S2_OverlayB_Btn` | `rect_tool::pick` 直接选中顶层 `#103` 与 `#221`，橙色包围框与手柄 `100%` 不透明可见，左上显示 `"scene_view::cg_tag"`，Game 视口无任何编辑器线框渗入。 | 无头 `--verify-canvas-group` |
| **`CG-08`** | 必测场景 1–3：隐形拦截、禁用屏蔽／穿透与嵌套豁免乘算 | 在 `1280 × 720` 与 `960 × 540` 执行共享脚本步骤 `G0..G11` | `(256,128)` 像素等于 `[32,160,240,255]`（`±0`）且 `Ghost=2, Under=0`；`ShieldA=0, UnderA=0`；`UnderB=1` 且滚轮穿透上移 `64.0 px`；四处嵌套色块与底部 `Ref_Alpha050/025/080/040` 在 `±1` 内相等，`Exempt=1, Grand=1`。 | 双端离屏像素 + 日志 |
| **`CG-09`** | 必测场景 4：滚动拖拽中途 `interactable` / `blocks_raycasts` 失效防串击 | 执行共享脚本步骤 `G12..G19` | `G13` 与 `G17` 同帧输出 `Canvas cancel: reason=ReceiverInvalid`，两处 `ScrollRect` 偏移严格锁定 `48.0 px`，松手 `0` 次按钮误触；后续新点击 `G15` 被组 A 阻断（`UnderA=0`），`G19` 穿透组 B 命中底层（`UnderB=1`）。 | 双端离屏回放 |
| **`CG-10`** | 必测场景 5：IME 预编辑中断与五级焦点连续恢复 | 执行共享脚本步骤 `G20..G23` | `G21` 丢弃 `"zhang"`、保留 `"Hero!"`、下发 `ime_allowed=false` 并迁焦同父孤岛 `S5_Island_Btn`；`G22` 按 `Enter` 自禁用后同帧按欧氏最近距离迁往 `S5_OutsideFallback_Btn`；`G23` 按 `Space` 确认 `Out=1`。 | 双端离屏 + 桌面 IME 复核 |
| **`CG-11`** | 必测场景 6：移除组件、`Undo` 往返与 `Play / Stop` 无脏恢复 | Editor 执行父组移除／`Undo`，随后进 `Play` 跑完失效脚本再点 `Stop` | 移除与 `Undo` 同帧整树透明度与射线门控翻转；`Stop` 后全部 `CanvasGroup` 还原编辑前值、首帧像素 `±0` 一致且 `scene_dirty == false`。 | 无头 `--verify-canvas-group` |
| **`CG-12`** | 必测场景 7：历史归档零回归与双分辨率日志同构 | 加载 `canvas-2d-mvp`、`canvas-mask-scroll-input`、`canvas-focus-navigation` 旧场景；比对 `player-720p.log` 与 `player-540p.log` | 旧场景 `ui_canvas_group == None` 且首帧像素／交互零差异；`720p` 与 `540p` 提取出的 **`28` 行** `Canvas (focus\|click\|value-changed\|cancel):` 日志 `100%` 逐行一致。 | 双端回归套件 |

### 5.2 批次验证命令与活动桌面补测边界

按仓库“逐任务提交，按批次测试”规则，代码实现任务合入后在 [testing-batches.md](../testing-batches.md) 登记以下命令与桌面走查项合并执行：

```powershell
$ErrorActionPreference = 'Stop'
$proof = 'tmp/docs-artifacts/testing-batches/canvas-group'
New-Item -ItemType Directory -Force -Path $proof | Out-Null

python scripts/check-arch.py
npm run check:asset-meta
cargo test --locked -p me-ui -p me-scene -p me-ui-bridge -p me-script -p me-editor -p me-player
cargo build --locked --release -p me-editor -p me-player

.\target\release\me-editor.exe --nographics --verify-canvas-group "$proof/editor" | Tee-Object "$proof/editor.log"
.\target\release\me-player.exe --project . --scene assets/canvas-group/scenes/Main.mscene.ron --width 1280 --height 720 --canvas-event-script assets/canvas-group/repros/events-720p.ron --headless-capture "$proof/player-final-720p.png" | Tee-Object "$proof/player-720p.log"
.\target\release\me-player.exe --project . --scene assets/canvas-group/scenes/Main.mscene.ron --width 960 --height 540 --canvas-event-script assets/canvas-group/repros/events-540p.ron --headless-capture "$proof/player-final-540p.png" | Tee-Object "$proof/player-540p.log"
```

- **原生桌面会话专项补验（`2` 项）**：
  1. 在 Windows 原生中文输入法激活候选窗（`Composing`）期间触发父组 `CanvasGroup.interactable = false`，目视确认系统输入法候选浮窗同帧收起且输入框保留已上屏文本；
  2. 在有窗口编辑器中按住 `"CanvasGroupAlphaSlider"` 将鼠标拖出 Inspector 面板乃至主窗口边界后松开左键，确认捕获正常释放且撤销栈精确生成 `1` 条事务。
