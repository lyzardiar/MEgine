# Canvas 固定行高虚拟列表（`UiVirtualList`）创建、模板编辑与空态／边界反馈 UE 规格书

- **文档路径**：`docs/designs/canvas-virtual-list-ue.md`
- **关联任务**：`task_37ce6a10`
- **状态**：Approved UE Specification（供程序实现、无头自检与实现后界面走查执行）
- **权威上游规格**：[canvas-virtual-list.md](canvas-virtual-list.md)（`task_fecea514`，提交 `788e56b`）
- **关联系统与界面基线**：[canvas-mask-scroll-input-ue.md](canvas-mask-scroll-input-ue.md) · [canvas-content-fit-ue.md](canvas-content-fit-ue.md) · [canvas-standard-controls-ue.md](canvas-standard-controls-ue.md) · [prefab-instance-overrides-ue.md](prefab-instance-overrides-ue.md)
- **源码衔接锚点**：`crates/me-editor/src/{canvas_menus.rs, inspector_canvas_controls.rs, inspector_canvas_control_actions.rs, canvas_clip_gizmos.rs, panels.rs, rect_tool.rs, theme_ext.rs}` · `crates/me-ui/src/{icons.rs, scroll_math.rs}` · `scripts/check-arch.py`
- **写作准则**：ASD-STE100（主动语态、单一职责短句、术语一致、定量零歧义）

---

## 0. 视觉令牌、模块切分与三条强制自绘铁律

### 0.1 跨面板统一视觉令牌表

| 语义角色 | 图标 / 色值令牌 | Hex / RGBA | 统一使用范围 |
| :--- | :--- | :--- | :--- |
| **虚拟列表组件与就绪微章** | `ic::LIST` (`'\u{e10b}'`) + `pk::IC_CANVAS` | `#38BDF8`（青蓝） | 4 处 `UI > Virtual List` 创建菜单、`Fold_UiVirtualList` 标题、Hierarchy `VList` 微章 |
| **空态（`N = 0`）提示语义** | `pk::MUTED` / 石板灰蓝 | 底 `#1B2430` · 边 `#4B6584` · 字 `#95AFC0` | Hierarchy `VList·0` 微章、Inspector 空列表摘要卡、`Scene 2D` 空态透明角标 |
| **行模板（`RowTemplate`）标识** | `ic::LAYERS` (`'\u{e52d}'`) / 紫罗兰 | 底 `#2B2144` · 边 `#A371F7` · 字 `#D2A8FF` | Hierarchy `RowTpl` 徽标、模板原位编辑横幅、`Scene 2D` 模板调参外框 |
| **池上限达标与合法拖放** | `pk::OK` | `#2FBF71`（底 `#162C22`） | `Total Bound <= 12` 池健康徽章、合法 `ScrollRect / RowTemplate / Prefab` 拖放绿框 |
| **配置钳制与非阻断预警** | `pk::WARN` | `#F5A524`（底 `#2A2115`） | `row_height < 1.0` 下界钳制提示、源模板临时 `SceneActive(true)` 提醒、字段名未命中提示 |
| **拓扑闭环／冲突／断链错误** | `pk::ERR` | `#F04D58`（底 `#2A1619`） | Hierarchy `!VList` 微章、`Missing(#id)` 断链红槽、`ContentLayoutConflict` 与自包含环诊断卡 |

### 0.2 架构模块切分与 `<= 600` 行门禁表

当前 `controls.rs`（`999` 行）已贴近 `1000` 行硬红线，`panels.rs`、`scene_ops.rs`、`state.rs` 已超 `600` 行软上限。实现阶段**严禁向 `controls.rs` 净增代码行**，将编辑器虚拟列表界面拆分为四个独立子模块（对齐上游规格表 0-1）：

| 模块路径 | 行数预算 | 核心职责与隔离边界 |
| :--- | :---: | :--- |
| `crates/me-editor/src/inspector_virtual_list.rs`（新增） | `<= 340` 行 | 构建 `Fold_UiVirtualList` 可勾选折叠面板、固定行高与四边内边距表单、模板编辑入口栏、`On Bind Row` 声明式重绑器、池上界与实时遥测卡 `VListTelemetryCard`、异常诊断卡及 `200 px` 窄栏堆叠布局。 |
| `crates/me-editor/src/inspector_virtual_list_actions.rs`（新增） | `<= 340` 行 | 处理 4 处 `Menu_CreateUiVirtualList`、`AddComp_UiVirtualList`、`FieldDrag` 连续拖拽单笔合并与 `Esc` 零事务回滚、一键建模板／拖入 Prefab 绑模板／切换模板显隐、冲突一键自愈及 `Delete -> Ctrl+Z` 自动重连。 |
| `crates/me-editor/src/canvas_virtual_list_gizmos.rs`（新增） | `<= 240` 行 | 仅在 `Scene 2D`（`view_id = 0`）绘制固定步距刻度尺、`overscan` 上下缓冲带虚线、空态 `0` 行角标及源模板原位编辑外框。 |
| `crates/me-editor/src/headless_virtual_list.rs`（新增） | `<= 420` 行 | 实现 `me-editor --nographics --verify-canvas-virtual-list <out_dir>`，执行 `VL-01 ~ VL-07`、`UE-VL-01 ~ UE-VL-06` 与双分辨率 `F00 ~ F27` 28 帧真值核验。 |
| 既有宿主文件薄委托 | 各净增 `<= 8` 行 | `canvas_menus.rs`、`inspector_2d.rs`、`panels.rs`、`rect_tool.rs`、`viewport_tabs.rs` 单行委托转发。 |

### 0.3 三条跨面板强制自绘与瞬态隔离铁律

1. **装饰子节点 `"::"` 命中冒泡铁律**：所有按钮、拾取槽、预设微钮、行键胶囊与自愈卡片内部的文本、图标与左侧色条，其 `UiNode.name` **必须包含 `"::"`**（如 `"Slot_VListRowTemplate::lbl"`、`"Btn_VListEditTemplate::ic"`、`"Btn_VListCount10k::lbl"`），确保点击 `100%` 冒泡至父交互节点。
2. **`<= 4.0 px` 细条显式 `corner_radius: 0.0` 铁律**：所有宽或高 `<= 4.0 px` 的节点（`1.0 px` 分隔线、诊断卡左缘 `2.0 px` `::AccentBar`、`Scene 2D` `1.0 px` 步距刻度线与缓冲虚线段、`4.0 px` 紧凑滚动条）**必须显式设置 `corner_radius: 0.0`**，防止 `SDF_UI_WGSL` 圆角裁丢片元。
3. **五道 `TransientSceneEntity` 物理隔离与双端零污染铁律**：运行态克隆或编辑态静态预览生成的池化行实例一律携带 `TransientSceneEntity`——**不在 Hierarchy 树列出、不被 `RectTool` 单独拖改、不写入 `.mscene.ron / .mscene.bin`、不压入 `TransactionLog`、不置脏 `EditorState.scene_dirty`**；全部编辑器辅助标尺与空态角标 `100%` 限定在 `Scene 2D`（`view_id = 0`），**严禁混入 `Game`（`view_id = 2`）或独立 `me-player`（`view_id = 1`）渲染目标**。

---

## 1. 创建挂载入口、默认预设子树与 Hierarchy 微章规范

### 1.1 四处 `UI > Virtual List` 创建入口与单事务预设拓扑

在 [canvas_menus.rs](../../crates/me-editor/src/canvas_menus.rs) 的 `Scroll View` 与 `Auto-Fit Scroll View` 紧下方注册 **`Virtual List`**（Action ID：`Menu_CreateUiVirtualList`，图标 `ic::LIST`；`is_playing` 时置灰禁用并提示 `"Read-only while playing"`），一次覆盖四处入口：**`GameObject > UI > Virtual List`**、**`Hierarchy [+] > UI > Virtual List`**、**`Hierarchy 右键 > UI > Virtual List`** 与 **`Scene 右键 > UI > Virtual List`**：

1. **单笔 `"Create Virtual List"` 复合事务生成五节点预设**：
   - 若当前无激活 `UiCanvas` 祖先，同批首项自动补建或复用默认 `Canvas (ScreenSpaceOverlay)` + `EventSystem`；
   - **`VirtualList`（根容器）**：`RectTransform(280.0 × 240.0)` + 底板 `UiImage(#1B1F27D9, raycast_target: true)` + `ScrollRect { enabled: true, viewport: Entity(Viewport), content: Entity(Content), horizontal: false, vertical: true, movement_type: Clamped, scroll_sensitivity: 30.0, drag_threshold_px: 6.0, normalized_position: [0.0, 1.0] }` + `UiVirtualList { enabled: true, scroll_rect: Entity(VirtualList), row_template: Entity(RowTemplate), item_count: 20, row_height: 48.0, row_spacing: 4.0, padding: [0.0; 4], overscan_rows: 1, max_pool_extra: 4, on_bind_row: FormatChildText { child_name: "Label", template: "Item #{number} ({key})" } }`；
   - **`Viewport`（`VirtualList` 子节点 `#0`）**：全拉伸 `anchor [0,0]..[1,1], size_delta [0,0]` + `RectMask2D::default()`；
   - **`Content`（`Viewport` 子节点 `#0`）**：顶对齐水平拉伸 `anchor [0,1]..[1,1], pivot [0,1], anchored_position [0,0], size_delta [0,0]`（**不挂 `UiLayoutGroup` 或 `ContentSizeFitter`**，由 `UiVirtualList` 闭式托管）；
   - **`RowTemplate`（`VirtualList` 子节点 `#1`，位于 `Content` 外部）**：默认持久化 **`SceneActive(false)`**，`RectTransform(anchor [0,1]..[1,1], pivot [0,1], size_delta [0, 48.0])` + 行底板 `UiImage(#252B37FF)`，内含子节点 **`Label`**（全拉伸内缩 `padding [12, 0, 12, 0]`，`UiText("Item #1 (row_0000)", font_size: 16.0, v_align: Middle, raycast_target: false)`）。
2. **开箱即见与单次 `Ctrl+Z` 撤回**：创建完成后自动选中 `VirtualList` 并在 Hierarchy 展开一层，视口当帧基于静态 `item_count = 20` 渲染首屏池化预览行；按 **`1` 次 `Ctrl+Z`** 原子撤回整棵新建子树（含自动补建的 `Canvas`）。
3. **单组件挂载与移除（`AddComp_UiVirtualList` / `CompMenu_UiVirtualList`）**：
   - `Component > UI > Virtual List` 与 `Add Component > UI > Virtual List`：已挂载时置灰提示 `"Already added"`；若目标无 `RectTransform` 则同批自动升级补齐；若同实体已挂载 `ScrollRect` 则自动将 `scroll_rect` 绑定为 `Entity(self)`。
   - `[⋮] CompMenu_UiVirtualList` 提供 `Reset`（单笔恢复默认参数并保留有效 `scroll_rect` 引用）与 `Remove Component`（单笔移除 `UiVirtualList`、当帧销毁其全部瞬态池化行，**`100%` 保留同实体 `ScrollRect`、`Viewport`、`Content` 与 `RowTemplate` 作者节点**，单次 `Ctrl+Z` 无损恢复）。

### 1.2 Hierarchy 行内微章规范

在 [panels.rs](../../crates/me-editor/src/panels.rs) 的 `EntityRow_{bits}` 行尾按固定顺序追加紧凑胶囊微章（高 `15.0 px`, `corner_radius: 5.0`）：

| 目标节点与状态 | 宽栏（`>= 220 px`） | 窄栏（`< 220 px`） | 语义色（底 / 边 / 字） | 触发条件与识别语义 |
| :--- | :---: | :---: | :--- | :--- |
| **`UiVirtualList` 就绪非空** | `VList` (`38 px`) | `VL` (`20 px`) | `#162C3D / #38BDF8 / #79C0FF` | 拓扑合法、`enabled == true` 且生效行数 $N > 0$。 |
| **`UiVirtualList` 就绪空态** | `VList·0` (`48 px`) | `VL·0` (`30 px`) | `#1B2430 / #4B6584 / #95AFC0` | 拓扑合法、`enabled == true` 且生效行数 $N == 0$（空列表）。 |
| **`UiVirtualList` 禁用旁路** | `VList` (`38 px`) | `VL` (`20 px`) | `#23272E / #4B5263 / #7F8796` | `!enabled` 或实体失活（释放全部瞬态池化行）。 |
| **`UiVirtualList` 拓扑／引用异常** | `!VList` (`44 px`) | `!VL` (`26 px`) | `#3B2E1A / #D29922 / #F2CC60` | 缺 `scroll_rect` / `row_template`、`Missing(#id)`、自包含环或 `ContentLayoutConflict`（Tooltip 直报根因）。 |
| **被引用的 `RowTemplate` 根** | `RowTpl` (`44 px`) | `Tpl` (`24 px`) | `#2B2144 / #A371F7 / #D2A8FF` | 被同画布某 `UiVirtualList.row_template` 指向（解释其为何常驻 `SceneActive(false)` 灰态）。 |

---

## 2. 固定行高、模板编辑、数据重绑与单次撤销规范（`Fold_UiVirtualList`）

### 2.1 `Fold_UiVirtualList` 检视器布局与固定行高闭式联动

`Fold_UiVirtualList` 紧随同实体 `Fold_ScrollRect` 下方渲染，采用 `component_header_checkable`（左侧复选框 `Chk_VListEnabled` 映射 `enabled`）：

```text
宽栏 Fold_UiVirtualList (iw >= 260px · 以万行验收夹具 Scroll_Root 为例)
--------------------------------------------------------------------------------
v [x] [≡] Virtual List                                                       [⋮]
  Scroll Rect         [ Scroll_Root (Self #30)                ▾ ] [⌖] [✕]
  Row Template        [ 📦 VirtualRowItem (RowTemplate #33)   ▾ ] [⌖] [✕]
                      [✎ Edit Template]    [Sync H = 50 px]    (Hidden in Scene)
  ------------------------------------------------------------------------------
  Row Height          [ 50.0      ]   Row Spacing       [ 10.0      ]
      Stride S = 60.0 px (No trailing gap: C_h = P_t + P_b + (N-1)*60 + 50)
  Padding (L/R/T/B)   [L   0] [R   0] [T   0] [B   0]                      [0]
  Author Item Count   [ 0         ]   Quick: [0] [3] [20] [10k]
  Overscan Rows (K)   [ 1         ]   Max Pool Extra    [ 4         ]
  +----------------------------------------------------------------------------+
  | ✓ Pool Upper Bound (V_h = 300 px, S = 60 px):                              |
  |   Active Peak <= 8 (⌈300/60⌉ + 1 + 2×1) · Free <= 4 · Total Instances <= 12|
  +----------------------------------------------------------------------------+
  On Bind Row         [ Format Child Text                     ▾ ]
    Child Text Name   [ RowLabel                              ▾ ]
    Text Template     [ {key} · #{number}                       ] [+key][+idx]
  +----------------------------------------------------------------------------+
  | ▶ Live Pool & Window (Script Driven · rev #8 · N = 10,000)                 |
  | Content H: 599,990 px · Scroll Y: 330.0 / 599,690 (n_y = 0.999450)         |
  | Visible: 5..11 (6) · Overscan: 4..12 (8) · Pool: 8 active + 0 free = 8/12  |
  | Keys: row_0005, row_0006, row_0007, row_0008, row_0009, row_0010           |
  | Events: Row Clicks = 1 · Cancels = 2 (Last: ScrollCapture)                 |
  +----------------------------------------------------------------------------+
--------------------------------------------------------------------------------
```

1. **固定行高、步距与四边内边距确定性校验**：
   - **`Row Height` (`Input_VListRowHeight`)**：默认 `48.0`，闭区间 **`[1.0, 16384.0]`**。若用户输入 `< 1.0`（如 `0` 或 `-10`），提交时确定性钳制为 `1.0` 并在下方闪烁 `2` 秒琥珀说明 `"Clamped to MIN_ROW_HEIGHT (1.0 px) to prevent infinite visible rows"`；输入非数值文本（`"abc"` / `"NaN"`）实时描红框，失焦／回车闪红 `200 ms` 回退原值且 **`0` 事务**。
   - **`Row Spacing` (`Input_VListRowSpacing`)**：默认 `0.0`，闭区间 `[0.0, 16384.0]`（负数钳制为 `0.0`）。下方 `Lbl_VListStrideFormula` 实时回显步距 $S = H_r + g$ 与栅栏无尾距公式提示，消除“为何末行下方没有多余间距”的疑问。
   - **`Padding` (`Input_VListPadLeft / Right / Top / Bottom` + `Btn_VListPadReset`)**：四分量闭区间 `[0.0, 16384.0]`，点击 `[0]` 单笔归零四边内边距；运行时自动驱动激活行 `size_delta = [-(P_l + P_r), H_r]` 与 `anchored_position = [P_l, -(P_t + i * S)]`。
2. **复用实例硬上限计算卡（`VListPoolBoundCard`，标明万行夹具上限 `12`）**：
   - `Input_VListOverscan`（整数 `0..=16`，默认 `1`）与 `Input_VListMaxPoolExtra`（整数 `0..=64`，默认 `4`）下方常驻只读计算卡，直接调用 `VirtualListMetrics::max_active_rows_bound(V_h)` 与 `max_total_instances_bound(V_h)` 实时展示闭式上界。
   - 在标准万行验收夹具（`Viewport` 净高 $V_h = 300.0$，$H_r = 50.0, g = 10.0 \implies S = 60.0$，$K = 1, M_{\text{extra}} = 4$）下，卡片恒定标明：**激活行峰值 `<= 8`（顶底同时半行跨切时核心可见 `6` 行 + 上下各 `1` 行缓冲），休眠池上限 `<= 4`，总驻留行子树实例硬上限恒为 `8 + 4 = 12`**（与 $N = 10,000$ 或 $100,000$ 完全无关）。

### 2.2 行模板创建、Prefab 直绑与原位可视化编辑流程

针对 `row_template` 默认处于 `SceneActive(false)` 隐藏态的痛点，提供三路零摩擦创建与原位编辑闭环：

1. **三路模板绑定方式**：
   - **一键生成子模板**：当 `row_template` 为 `Unassigned` 时，槽位下方直接提供 **`Btn_VListCreateTemplate ("[+ Create Default Row Template]")`**，单笔事务在 `VirtualList` 下（`Content` 之外）创建 `SceneActive(false)`、高等于当前 `row_height` 的 `RowTemplate/Label` 并自动完成绑定。
   - **Hierarchy 节点拖放／拾取**：支持将同 `UiCanvas` 下、`Content` 之外且节点数 `<= 128` 的任意非瞬态 `RectTransform` 实体拖入 `Slot_VListRowTemplate`（合法显绿框 `#2FBF71`，若拖入 `Content` 内部节点或自身祖先则显红框 `#F04D58` 并浮出拒绝原因）。
   - **Project 面板 `.prefab.ron` 资产拖放直绑**：支持直接将行预制体资产（如 `VirtualRowItem.prefab.ron`）从 `Project` 面板拖入 `Slot_VListRowTemplate`——编辑器在同一笔 `"Bind Prefab Row Template"` 事务内将该 Prefab 实例化为 `VirtualList` 的子节点（置于 `Content` 之外）、将其根置为 `SceneActive(false)` 并写入 `row_template` 槽！后续可通过 [prefab-instance-overrides-ue.md](prefab-instance-overrides-ue.md) 的 `Overrides / Apply` 直接向 `.prefab.ron` 回写行样式。
2. **原位展开编辑与防叠画自动隐藏护栏（`Btn_VListEditTemplate` ↔ `Btn_VListHideTemplate`）**：
   - 当 `row_template` 处于标准隐藏态（`SceneActive(false)`）时：操作栏显示 **`Btn_VListEditTemplate ("[✎ Edit Template]")`** 与 **`Btn_VListSyncHeight ("[Sync H = <tpl_h> px]")`**（当模板自身 `RectTransform` 高度与 `row_height` 不一致时激活，点击单笔对齐）。
   - 点击 **`[✎ Edit Template]`**：自动在 Hierarchy 展开并选中 `row_template` 实体，同时将其置为 `SceneActive(true)` 呈现在 `Scene 2D` 中（`Scene 2D` 以紫罗兰虚线框 `scene_view::vl_tpl_edit_box` 标出 `"ROW TEMPLATE AUTHORING"`），供美术直接用 `RectTool` 调整内部 `RowLabel`、`RowActionBtn` 锚点与字号。
   - 当源 `row_template` 处于 `SceneActive(true)` 时：无论当前选中 `VirtualList` 还是 `RowTemplate` 子树，Inspector 顶部均置顶琥珀提醒条 `VListTemplateActiveBanner`，提供一键收起按钮 **`Btn_VListHideTemplate ("[✓ Done & Hide Template]")`**（点击将源模板置回 `SceneActive(false)` 并切回选中 `VirtualList`）。**运行态双保险**：即使作者忘记手动隐藏就直接点击 `Play`（或构建运行 `me-player`），运行时在 `begin_play` 自动将运行世界内的源 `row_template` 强制置为 `SceneActive(false)`（`Stop` 时按编辑态快照原样恢复），彻底杜绝源模板叠画遮挡首行。

### 2.3 数据重绑（声明式 + 脚本动态重绑）检视交互

1. **无代码声明式重绑（`On Bind Row`）**：
   - `Drop_VListBindMode` 切换 `None` 与 `Format Child Text`。
   - 选择 `Format Child Text` 时展开：
     - `Pick_VListBindChild`：文本输入兼下拉拾取框，自动扫描并列出当前 `row_template` 子树内全部 `UiText` 节点的名称（如 `"Label"`、`"RowLabel"`）；若填写的名称在当前模板子树中未找到，框体描琥珀边并提示 `"No UiText named '<name>' found in RowTemplate"`。
     - `Input_VListBindTemplate`：编辑格式化模板（如 `"Item #{number} ({key})"`），右侧附三枚快捷插入微钮 `Btn_VListTokKey ("[+key]")`、`Btn_VListTokIdx ("[+index]")`、`Btn_VListTokNum ("[+number]")`（点击在光标处插入 `{key}` / `{index}` / `{number}`），下方实时回显第 `0` 行展开示例 `'Preview Row #0 -> "Item #1 (row_0000)"'`。
2. **编辑态静态计数快速预览 vs 运行态脚本重绑遥测**：
   - **编辑态（`!state.is_playing`）**：`Input_VListItemCount` 与右侧四枚规模快切微钮 **`Btn_VListCount0 ("[0]")`、`Btn_VListCount3 ("[3]")`、`Btn_VListCount20 ("[20]")`、`Btn_VListCount10k ("[10k]")`** 直接修改作者 `item_count`（合成稳定键 `"row_0000" ..`），配合 `Fold_ScrollRect` 的 `[Top] / [Center] / [Bottom]` 让美术无需写一行 JS 代码即可在编辑器内完成 `0 / 3 / 10,000` 三档规模与首末屏排版预演。
   - **运行态（`state.is_playing`）**：一旦脚本挂载 `VirtualListRuntimeData`（调用 `setVirtualListItems`、`insertVirtualListItem`、`moveVirtualListItem`、`clearVirtualListItems` 等），`Input_VListItemCount` 自动转为只读并标注 `"Script Driven"`；下方 `VListTelemetryCard` 每帧同步展示 `data_revision`、生效总行数 $N$、闭式 `content_height`、钳制后 `scroll_offset_y`、`normalized_position.y`、`visible_range`、`overscan_range`、当前屏前 `6` 个可见 `VirtualRowKey`、池分布 `active + free = total / bound` 及累计有效点击／取消原因，使 Key-Sticky 原位保留与热栈重绑全透明可核查。

### 2.4 单次撤销（Single-Transaction Undo/Redo）与删除重连契约

| 编辑动作类别 | 固定事务名称与合并边界 | 单次 `Ctrl+Z` / `Ctrl+Y` 精确还原保证 |
| :--- | :--- | :--- |
| **新建 `Virtual List` 预设子树** | `"Create Virtual List"`（合并可选 `Canvas` + 5 个列表节点及跨槽引用为 **1 笔**） | 按 `1` 次 `Ctrl+Z` 原子移除整棵新建子树并恢复原选中态。 |
| **连续拖拽数值框（`Row Height` / `Spacing` / `Padding` / `Item Count` / `Overscan` / `Max Pool Extra`）** | 按住拖动期间通过 `FieldDrag` 每帧直写预览重排（`0` 入栈）；松手若值改变合并提交 **1 笔** `"Edit Virtual List Metrics"`，中途按 `Escape` 或失焦回滚且 **`0` 笔事务** | 单次 `Ctrl+Z` 恢复拖拽前参数并当帧重算池与滚动钳制；全程**不污染作者 `Content.RectTransform`**（`size_delta` 作者值保持 `[0, 0]`）。 |
| **修改 `scroll_rect`、`row_template` 或 `on_bind_row`** | `"Bind Virtual List Slot"` / `"Edit Virtual List Row Binding"`（重复选同值返回 `NOOP_TRANSACTION_ID`） | 单次 `Ctrl+Z` 退回旧绑定并同帧刷新池化克隆行。 |
| **在 Hierarchy 按 `Delete` 误删 `RowTemplate`、`Viewport` 或 `Content`** | **【保留断链 ID 铁律】**：删除实体时**严禁静默清空 `UiVirtualList` 或 `ScrollRect` 上的 `Entity(id)` 引用**，槽位原地呈现红框 `Missing (#id)` | 用户按 **`1` 次 `Ctrl+Z`** 撤销删除后，原实体以原 `Entity` 身份复活，`UiVirtualList` **零人工重连**当帧自动恢复全部池化行渲染！ |
| **点击拓扑冲突自愈按钮** | `"Fix Virtual List Content Conflict"` / `"Reparent Row Template Outside Content"`（跨实体修改合为 **1 笔**） | 单次 `Ctrl+Z` 同步还原 `Content` 原布局组件开关或 `RowTemplate` 原层级父节点。 |

---

## 3. 空态反馈、拓扑自愈、骤缩钳制与过期点击取消交互规范

### 3.1 空态（`N = 0`）确定性反馈规范（对应 `F00`、`F01`、`F24`）

1. **双端运行画面零残留与零虚滚（`Game` & `me-player`）**：
   - 当生效行数 $N = 0$（如 `F00` 初始启动或 `F24` 点击 `Btn_Set0` 清空万行列表）时，几何求解器强制输出 **`content_height = 0.0`**（即使配置了非零 `padding` 亦严格为 `0.0`）、$\Delta_y = 0.0$、**`scroll_offset_y = 0.0`**、**`normalized_position.y = 1.000000`**、`visible_range = 0..0`、`overscan_range = 0..0`、**`active_count = 0`**。
   - 全部先前活动行当帧回收入池并置 `SceneActive(false)`（超出 `max_pool_extra = 4` 的冷槽当帧递归销毁，如 `F24` 从 `7` 个实例裁至 `4` 个休眠槽），画面仅保留干净的列表底板背景；此时在视口内拨动滚轮（`F01`）或拖拽，偏移恒定锁死在 `0.0`，绝不产生空白弹性位移或幽灵旧行残影。
2. **编辑器侧三路空态可感知提示（`0` 运行画面污染）**：
   - **Hierarchy**：行尾微章显示石板灰蓝 `VList·0`（窄栏 `VL·0`），一眼区分“配置正常但当前 `0` 条数据”与“配置损坏 `!VList`”。
   - **Inspector**：`VListTelemetryCard` 顶部显示柔和状态条 `Lbl_VListEmptyBanner ("Empty State (N = 0) · Content H = 0.0 px · 0 Active / K Free Pooled")`；若处于编辑态静态模式（`!is_playing`），右侧直接提供一键预览微钮 `[Set 20 Demo Rows]`。
   - **`Scene 2D`（仅 `view_id = 0`）**：当选中该空虚拟列表时，在 `Viewport` 几何中心绘制半透胶囊标签 `scene_view::vl_empty_tag ("Virtual List · Empty (0 items)")`，明确告知美术列表区域已就绪但当前行数为 `0`。

### 3.2 拓扑冲突与断链异常一键自愈矩阵（`VListDiagSlot`）

当 `UiVirtualList.enabled == true` 命中拓扑错误时，暂停池化实例化，在 `Fold_UiVirtualList` 顶部 `VListDiagSlot` 展开左嵌 `2.0 px` 直角 `::AccentBar`（`corner_radius: 0.0`）的诊断卡（Console 按 `(owner, slot, target, issue)` 去重仅打 `1` 条 `InvalidVirtualList` 告警）：

| 诊断类型 | 触发条件与槽位高亮 | 一键自愈按钮（固定 ID）与单笔 `Ctrl+Z` 行为 |
| :--- | :--- | :--- |
| **`RowTemplateUnassigned`** | `row_template == Unassigned`（琥珀描边） | • `Btn_VListCreateTemplate ("+ Create Default Row Template")`：单笔新建并绑定隐藏模板；<br/>• `Btn_VListPickTemplate ("Pick Existing / Prefab…")`。 |
| **`Missing(#id)`** | `scroll_rect` 或 `row_template` 指向已删实体（红框） | 提示 `"Press Ctrl+Z to restore deleted entity"`，并提供 `Btn_VListCreateTemplate` / `Btn_VListUseSelfScroll` 替换重绑。 |
| **`TemplateCycleOrInsideContent`** | `row_template` 等于／包含 `owner / scroll / viewport / content`，或误放在 `Content` 子树内部（红框） | • `Btn_VListMoveTplOut ("Move Template Under List Root")`：单笔将 `row_template` 移出 `Content` 挂至 `VirtualList` 直接子级并置 `SceneActive(false)`；<br/>• `Btn_VListClearTemplate ("Unbind")`。 |
| **`ContentLayoutConflict`** | 托管 `Content` 同时启用了 `UiLayoutGroup` 或非自由态 `ContentSizeFitter`（红框） | • `Btn_VListDisableContentLayout ("Disable Conflicting Layout on Content")`：单笔将 `Content` 上的 `UiLayoutGroup.enabled` 置 `false` 且 `ContentSizeFitter` 置 `Unconstrained`，当帧恢复虚拟列表接管。 |
| **`TemplateTooComplex` / `NestedVirtualList`** | `row_template` 子树超过 `128` 个节点，或内部嵌套了 `UiVirtualList / UiCanvas`（红框） | 精确列出超限节点数或内部冲突实体名，提供 `Btn_VListSelectOffendingNode ("Select Offending Node")` 跳转精简。 |
| **`ScrollRectInvalid` / `NestingConflict`** | 未绑 `ScrollRect`、底层 `(viewport, content)` 非法，或两枚 `UiVirtualList` 争抢同一 `ScrollRect` | • `Btn_VListAddScrollRect ("+ Add ScrollRect & Viewport/Content")`（缺滚动框时一键补齐标准三层结构）；<br/>• 争抢冲突时提供 `Btn_VListSelectPrimaryOwner` 与 `Btn_VListDisableDuplicate`。 |

### 3.3 行重排、骤缩钳制与过期点击取消（Stale Click Cancel）视觉与输入保证

```mermaid
stateDiagram-v2
    [*] --> Idle
    Idle --> RowPressed: Press(Left) 命中行内控件\n锁定快照 PressedRowIdentity(key, gen)
    RowPressed --> ValidClick: Release(Left) 仍在原控件热区内\n且 ¬(C1∨C2∨C3∨C4∨C5∨C6)\n-> 触发 1 次 onVirtualListRowClick
    RowPressed --> DragScroll: 位移 >= 6.0 px (C6)\n-> Cancel(ScrollCapture) + 转入列表滚动拖拽
    RowPressed --> StaleSuppressed: 命中 C1(删行/骤缩) ∨ C2(滚出入池)\n∨ C3(原槽换绑新键) ∨ C4(代次+1) ∨ C5(被视口全裁/禁用)\n-> 立即派发 Cancel(RowIdentityStale / ReceiverInvalid)
    StaleSuppressed --> Idle: 保持 Suppressed 吞没后续 Move/Release\n顶替该坐标的新行 0 悬停、0 按压、松手 0 点击!
```

1. **Key-Sticky 重排零闪烁（`F18`、`F26`、`F27`）**：同窗口重排（如 `F26` `["row_0000","row_0001","row_0002"] -> ["row_0002","row_0001","row_0000"]`）`100%` 原位保留既有克隆实例与 `generation`，`0` 次池弹出、`0` 次实体重建，同帧交换纵向坐标与 `bound_index`；随后点击首槽重排后的 `row_0002`（`F27`）准确传入新 `(key: "row_0002", index: 0)` 并累计有效点击 `+1`。
2. **万行末屏骤缩同帧归零防悬空（`F21`、`F24`）**：在 `scroll_offset_y = 599,690.0`（末屏 `row_9995..row_9999`）将列表骤缩至 `3` 行（`C_h = 170 < V_h = 300`）或 `0` 行（`C_h = 0`）时，阶段 2b 在**同一帧内**将 `scroll_offset_y` 硬钳制归零至 `0.0`、`normalized_position.y` 归一至 `1.000000`，绝不出现单帧纯黑悬空视口。
3. **过期点击取消防串击硬红线（`F05–F07`、`F15–F17`、`F20–F22`）**：一旦按住期间发生目标键删除（$C_1$）、原槽热复用换绑其他键（$C_3$）或列表骤缩（$C_1$），当帧立即解除按钮 `Pressed` 视觉态、记 `1` 次 `Cancel(RowIdentityStale)` 并进入 `ScrollGesture::Suppressed`；新顶替到鼠标正下方的其他行按钮保持 `Normal` 色，随后物理松手严格产生 **`0` 次点击**。

---

## 4. `200 px` 极窄栏响应式布局规范

沿用 `iw < 260.0 px` 窄栏断点，当右侧 Inspector 缩至最小宽度 **`iw = 200.0 px`**（左右内边距各 `8.0 px`，净宽 **`inner_w = 184.0 px`**）时，切换紧凑堆叠布局，确保 `overflow_x == 0.0 px`：

```text
极窄栏 Fold_UiVirtualList (iw = 200px, inner_w = 184.0px)
--------------------------------------------------------
v [x] [≡] Virtual List                               [⋮]
  Scroll Rect
  [ Scroll_Root (Self)                  ▾ (132)][⌖][✕]
  Row Template
  [ 📦 VirtualRowItem (#33)             ▾ (132)][⌖][✕]
  [             ✎ Edit Template             (184×24) ]
  [             Sync H = 50.0 px            (184×24) ]
  ------------------------------------------------------
  Row Height          [    50.0 (76) ]
  Row Spacing         [    10.0 (76) ]
  Stride S = 60.0 px (No trailing gap)
  Padding (L / R / T / B)                        [0(22)]
  [L        0.0 (90) ] [R        0.0 (90) ]
  [T        0.0 (90) ] [B        0.0 (90) ]
  Author Item Count   [       0 (76) ]
  [  0 (43) ] [  3 (43) ] [ 20 (43) ] [10k (43) ]
  Overscan (K)        [       1 (76) ]
  Max Pool Extra      [       4 (76) ]
  +----------------------------------------------------+
  | ✓ Bound: Active <= 8 · Free <= 4 · Total <= 12     |
  +----------------------------------------------------+
  On Bind Row
  [ Format Child Text                       ▾ (184) ]
  Child Text Name
  [ RowLabel                                ▾ (184) ]
  Text Template                [+key] [+idx] [+num]
  [ {key} · #{number}                         (184) ]
--------------------------------------------------------
```

| 检视器区域 | 常规宽栏（`iw >= 260 px`） | 极窄栏（`iw = 200 px`, `inner_w = 184.0 px`）像素分配 | 几何与命中门禁 |
| :--- | :--- | :--- | :--- |
| **`Scroll Rect` / `Row Template` 槽** | 左标签 `38%` + 右槽位同行 | 标签独占 `16 px` 顶行；下行精确分配 `Slot (132) + 4 + [⌖] (22) + 4 + [✕] (22) = 184 px` | 槽位框 `132 px >= 120 px`，保留末尾名与 `#id` |
| **模板编辑与同步高度按钮** | 双按钮同行并排 | 切换为单列全宽按钮 `184 × 24 px` 纵向堆叠 | 按钮高 `24 px`，文字完整零截断 |
| **`Row Height` / `Spacing` / `Overscan` / `Extra`** | 双字段并排或宽标签行 | 每字段独立成行：左标签 `104 px` + `4 px` + 右数值框 `76 px`（`>= 64 px`） | 拖拽与键入互不挤压 |
| **`Padding (L / R / T / B)`** | 单行 4 格 + `[0]` | 标题行右置 `[0] (22 px)`；下方拆为 **`2 × 2` 等宽网格**：每行 `90 + 4 + 90 = 184 px` | 每格含轴标 `L/R/T/B` 与数值，净宽 `90 px` |
| **`Item Count` 四档快切微钮** | 紧跟数值框右侧 | 拆入独立次行四等分：`43 + 4 + 43 + 4 + 43 + 4 + 43 = 184 px` | 四钮均 `>= 43 × 22 px` 零重叠 |
| **诊断自愈卡与遥测卡** | 双列动作钮 | 内边距 `6 px`（净宽 `172 px`），自愈按钮单列 `172 × 24 px` 堆叠，遥测长行自动折行 | `overflow_x == 0.0 px` |

---

## 5. 映射 28 步真值表（`F00`～`F27`）与编辑器门禁的可复现走查清单

### 5.1 夹具锁定参数与万行复用实例硬上限 `<= 12` 基准

走查基于上游规格 §4.1 隔离夹具 `assets/canvas-virtual-list/`（`Root_Canvas`: `ScreenSpaceOverlay`, `pixel_perfect = true`, `reference_resolution = (1280, 720)`, `match = 0.0`；`Viewport`: `500 × 300`，`Scroll_Root`: `row_height = 50.0, row_spacing = 10.0 (S = 60.0), padding = 0, overscan_rows = 1, max_pool_extra = 4`；`RowTemplate`: `VirtualRowItem.prefab.ron`）。**在任意帧、任意滚动偏移及 `0 / 3 / 10,000` 任意规模切换下，必须恒满足 `active_count <= 8`、`pooled_inactive_count <= 4`、`total_row_instances <= 12`**。

### 5.2 对应规格 28 步真值表（`F00`～`F27`）的全链路可复现走查矩阵

在 Editor `Game` 视口与独立 `me-player` 中分别以 **`1280 × 720`（`1.0×`）** 与 **`1024 × 768`（`0.8×`）** 执行以下 28 个帧状态核验（计数、区间与键序列容差 `0`，`normalized_position.y` 容差 `<= 1e-6`）：

| 步号 | 走查维度与可复现输入（`720p` / `768p`） | 行数 $N$ · `C_h` · `s'_y` (`n'_y`) | `visible` / `overscan` · 精确可见键序列 | 池实例 `(active + free = total <= 12)` | 累计 `Clicks` / `Cancels (Reason)` 与视觉判据 |
| :--- | :--- | :--- | :--- | :---: | :--- |
| **`F00`** | **空态初帧**：`begin_play` 启动（`onStart` 设 `[]`） | `N = 0` · `0.0` · `0.0` (`1.000000`) | `0..0` / `0..0` · `[]` | `0 + 0 =` **`0`** | `0` / `0 (None)`；视口纯底色零残留行，Hierarchy 显 `VList·0`。 |
| **`F01`** | **空态滚轮防虚滚**：`Wheel(310,270,0,-2)` / `(248,216,0,-2)` | `N = 0` · `0.0` · **`0.0`** (`1.000000`) | `0..0` / `0..0` · `[]` | `0 + 0 =` **`0`** | `0` / `0 (None)`；偏移严格锁在 `0.0`。 |
| **`F02`** | **切 `3` 行短表**：点 `Btn_Set3` `(880,140)` / `(704,112)` | `N = 3` · **`170.0`** · `0.0` (`1.000000`) | `0..3` / `0..3` · `["row_0000","row_0001","row_0002"]` | `3 + 0 =` **`3`** | `0` / `0 (None)`；无尾距 `3×50 + 2×10 = 170 < 300`。 |
| **`F03`** | **短表不足一屏禁滚**：`Wheel(310,270,0,-4)` / `(248,216,0,-4)` | `N = 3` · `170.0` · **`0.0`** (`1.000000`) | `0..3` / `0..3` · `["row_0000".."row_0002"]` | `3 + 0 =` **`3`** | `0` / `0 (None)`；$\Delta_y = 0$，三行顶对齐不动。 |
| **`F04`** | **行内有效点击**：点 `row_0001` 按钮 `(480,210)` / `(384,168)` | `N = 3` · `170.0` · `0.0` (`1.000000`) | `0..3` / `0..3` · `["row_0000".."row_0002"]` | `3 + 0 =` **`3`** | **`1`** / `0 (None)`；准确上报 `(key:"row_0001", index:1)`。 |
| **`F05`** | **按压捕获锁定**：按住 `row_0001` 不放 `Press(480,210)` / `(384,168)` | `N = 3` · `170.0` · `0.0` (`1.000000`) | `0..3` / `0..3` · `["row_0000".."row_0002"]` | `3 + 0 =` **`3`** | `1` / `0 (None)`；记录 `PressedRowIdentity("row_0001")`。 |
| **`F06`** | **过期取消①（按住删行 $C_1$）**：`StepMs(16)` 脚本删 `row_0001` | `N = 2` · **`110.0`** · `0.0` (`1.000000`) | `0..2` / `0..2` · `["row_0000","row_0002"]` | `2 + 1 =` **`3`** | `1` / **`1 (RowIdentityStale)`**；`row_0002` 上移顶替坐标但呈 `Normal` 态。 |
| **`F07`** | **删行后原坐标松手防误触**：`Release(480,210)` / `(384,168)` | `N = 2` · `110.0` · `0.0` (`1.000000`) | `0..2` / `0..2` · `["row_0000","row_0002"]` | `2 + 1 =` **`3`** | **`1 (+0)`** / `1 (RowIdentityStale)`；`row_0002` 零误触！ |
| **`F08`** | **切 `10,000` 行首屏**：点 `Btn_Set10k` `(700,200)` / `(560,160)` | `N = 10,000` · **`599,990.0`** · `0.0` (`1.000000`) | `0..5` / `0..6` · `["row_0000".."row_0004"]` | `6 + 0 =` **`6`** | `1` / `1`；首行 `row_0000` 顶边精确贴齐视口顶边，`row_0005` 处于下缓冲。 |
| **`F09`** | **半行滚轮跨切**：`Wheel(310,270,0,-1)` / `(248,216,0,-1)` | `N = 10,000` · `599,990.0` · **`30.0`** (`0.999950`) | `0..6` / `0..7` · `["row_0000".."row_0005"]` | `7 + 0 =` **`7`** | `1` / `1`；`row_0000` 与 `row_0005` 各露出半行（共 `6` 可见）。 |
| **`F10`** | **首行滑入间距带相切排除**：再滚 `-1` 至 `60.0` | `N = 10,000` · `599,990.0` · **`60.0`** (`0.999900`) | **`1..6`** / `0..7` · `["row_0001".."row_0005"]` | `7 + 0 =` **`7`** | `1` / `1`；`row_0000` 完全滚出可见区退为上缓冲 `overscan`。 |
| **`F11`** | **按按钮上拖转滚动（$C_6$）**：`(480,390)->(480,150)` / `(384,312)->(384,120)` | `N = 10,000` · `599,990.0` · **`300.0`** (`0.999500`) | `5..10` / `4..11` · `["row_0005".."row_0009"]` | `7 + 0 =` **`7`** | **`1 (+0)`** / **`2 (ScrollCapture)`**；超 `6 px` 阈值平滑接管滚动零误点。 |
| **`F12`** | **激活峰值 `8` 行验证**：半行滚轮 `-1` 至 `330.0` | `N = 10,000` · `599,990.0` · **`330.0`** (`0.999450`) | `5..11` / **`4..12`** · `["row_0005".."row_0010"]` | **`8 + 0 = 8`** | `1` / `2`；触达激活行理论峰值 **`8`**，总实例 `8 <= 12`。 |
| **`F13`** | **跳万行正中点**：点 `Btn_JumpMid` `(880,200)` / `(704,160)` | `N = 10,000` · `599,990.0` · **`299,845.0`** (**`0.500000`**) | `4997..5003` / `4996..5004` · `["row_4997".."row_5002"]` | **`8 + 0 = 8`** | `1` / `2`；`8` 个既有池槽 `100%` 原地热复用，**`0` 新建实体**。 |
| **`F14`** | **跳回首行顶部**：点 `Btn_JumpTop` `(700,260)` / `(560,208)` | `N = 10,000` · `599,990.0` · **`0.0`** (`1.000000`) | `0..5` / `0..6` · `["row_0000".."row_0004"]` | `6 + 2 =` **`8`** | `1` / `2`；多余 `2` 槽留驻空闲池（`2 <= 4`），总实例 `8 <= 12`。 |
| **`F15`** | **按住首行 `row_0000`**：`Press(480,150)` / `(384,120)` | `N = 10,000` · `599,990.0` · `0.0` (`1.000000`) | `0..5` / `0..6` · `["row_0000".."row_0004"]` | `6 + 2 =` **`8`** | `1` / `2`；锁定 `PressedRowIdentity("row_0000")`。 |
| **`F16`** | **过期取消②（原槽热复用换绑 $C_3$）**：`StepMs(16)` 脚本跳 `360.0` | `N = 10,000` · `599,990.0` · **`360.0`** (`0.999400`) | `6..11` / `5..12` · `["row_0006".."row_0010"]` | `7 + 1 =` **`8`** | `1` / **`3 (RowIdentityStale)`**；`row_0000` 原 `Entity` 热分给同坐标 `row_0006`（`gen+1`），当帧取消捕获。 |
| **`F17`** | **换绑槽松手防串击**：`Release(480,150)` / `(384,120)` | `N = 10,000` · `599,990.0` · `360.0` (`0.999400`) | `6..11` / `5..12` · `["row_0006".."row_0010"]` | `7 + 1 =` **`8`** | **`1 (+0)`** / `3 (RowIdentityStale)`；同一 `Entity` 新主人 `row_0006` 零误触！ |
| **`F18`** | **万行全量逆序重排**：点 `Btn_Reverse` `(700,320)` / `(560,256)` | `N = 10,000` · `599,990.0` · `360.0` (`0.999400`) | `6..11` / `5..12` · **`["row_9993","row_9992","row_9991","row_9990","row_9989"]`** | `7 + 1 =` **`8`** | `1` / `3`；偏移保持 `360.0` 静止，可见键实时切换为倒数对应键。 |
| **`F19`** | **恢复升序 + 超界滚到底贴齐末行 `row_9999`**：点 `Btn_Reverse` + `Wheel(...,0,-19990)` | `N = 10,000` · `599,990.0` · **`599,690.0`** (**`0.000000`**) | `9995..10000` / `9994..10000` · `["row_9995".."row_9999"]` | `6 + 2 =` **`8`** | `1` / `3`；**末行贴底像素**：`720p (200,419)` 纯绿 `[0,255,0,255]`、`(200,420)` 纯黑、外部 `(200,450)` 纯青命中 `Underlay_GuardBtn`（`768p: (160,335)/(160,336)/(160,360)`）。 |
| **`F20`** | **按住末屏 `row_9998`**：`Press(480,330)` / `(384,264)` | `N = 10,000` · `599,990.0` · `599,690.0` (`0.000000`) | `9995..10000` / `9994..10000` · `["row_9995".."row_9999"]` | `6 + 2 =` **`8`** | `1` / `3`；锁定 `PressedRowIdentity("row_9998")`。 |
| **`F21`** | **过期取消③ + 万行骤缩钳制**：`StepMs(16)` 脚本将万行骤缩至 `3` 行 | `N = 3` · **`170.0`** · **`0.0`** (**`1.000000`**) | `0..3` / `0..3` · `["row_0000".."row_0002"]` | **`3 + 4 = 7`** | `1` / **`4 (RowIdentityStale)`**；同帧偏移由 `599,690` 归零，超额 `1` 个冷槽当帧销毁使 `free == 4`。 |
| **`F22`** | **骤缩后松手验证**：`Release(480,330)` / `(384,264)` | `N = 3` · `170.0` · `0.0` (`1.000000`) | `0..3` / `0..3` · `["row_0000".."row_0002"]` | `3 + 4 =` **`7`** | **`1 (+0)`** / `4 (RowIdentityStale)`；松手零误点。 |
| **`F23`** | **重回万行贴底**：点 `Btn_Set10k` + `Btn_JumpBottom` | `N = 10,000` · `599,990.0` · **`599,690.0`** (`0.000000`) | `9995..10000` / `9994..10000` · `["row_9995".."row_9999"]` | `6 + 1 =` **`7`** | `1` / `4`；复用池内 `4` 槽 + 新克隆 `2` 槽 = `7 <= 12`。 |
| **`F24`** | **万行滚底骤缩至 `0` 行空态 + 冷槽裁剪**：点 `Btn_Set0` | `N = 0` · **`0.0`** · **`0.0`** (**`1.000000`**) | `0..0` / `0..0` · `[]` | **`0 + 4 = 4`** | `1` / `4`；同帧归零偏移，自动 `despawn` 超额 `3` 槽保留 `free == 4 <= 12`。 |
| **`F25`** | **从空态恢复 `3` 行**：点 `Btn_Set3` | `N = 3` · `170.0` · `0.0` (`1.000000`) | `0..3` / `0..3` · `["row_0000".."row_0002"]` | `3 + 1 =` **`4`** | `1` / `4`；直接从 `4` 个空闲热槽弹出 `3` 槽，`0` 新建实体。 |
| **`F26`** | **同窗 Key-Sticky 局部重排**：点 `Btn_Reorder3` `(880,320)` / `(704,256)` | `N = 3` · `170.0` · `0.0` (`1.000000`) | `0..3` / `0..3` · **`["row_0002","row_0001","row_0000"]`** | `3 + 1 =` **`4`** | `1` / `4`；`3` 个活动实例 `generation` 严格不变，`0` 次池进出。 |
| **`F27`** | **重排后首槽有效点击**：点新首行 `row_0002` `(480,150)` / `(384,120)` | `N = 3` · `170.0` · `0.0` (`1.000000`) | `0..3` / `0..3` · `["row_0002","row_0001","row_0000"]` | `3 + 1 =` **`4`** | **`2 (+1)`** / `4 (RowIdentityStale)`；回调精确收到 `key == "row_0002", index == 0`。 |

### 5.3 编辑器专项门禁与后台验证清单（`VL-01`～`VL-07` & `UE-VL-01`～`UE-VL-06`）

`me-editor --nographics --verify-canvas-virtual-list <out_dir>` 合并验证上游七项系统门禁与六项界面交互门禁：

| 门禁编号 | 核验维度 | 可复现断言与通过判据 |
| :--- | :--- | :--- |
| **`VL-01 ~ VL-07`** | 上游七项核心门禁 | 覆盖 `.meta` 完整性（`VL-01`）、参数单笔 `Undo/Redo` 且不改作者 `Content`（`VL-02`）、保存 `.mscene.ron/.bin` 瞬态行写入数为 `0`（`VL-03`）、万行 `7.0 px` 非整除步长全行程扫掠断言 **`active <= 8 && total <= 12`**（`VL-04`）、双分辨率 `F00..F27` 28 帧与贴底像素对账（`VL-05`）、万行中途 `Play -> Stop` 零残留且 `scene_dirty == false`（`VL-06`）、旧 `ScrollRect` 夹具零回归（`VL-07`）。 |
| **`UE-VL-01`** | 4 处创建入口与单步 `Ctrl+Z` | 触发 `Menu_CreateUiVirtualList` 生成五节点预设（`RowTemplate` 位于 `Content` 外且 `SceneActive == false`），视口即刻预览静态 `20` 行；按 `1` 次 `Ctrl+Z` 整树干净撤回。 |
| **`UE-VL-02`** | 模板编辑显隐护栏与 Prefab 拖放 | 点击 `Btn_VListEditTemplate` 展开模板编辑 $\to$ 点击 `Btn_VListHideTemplate` 收起；测试保持 `RowTemplate` 为 `SceneActive(true)` 直接进入 `Play`：运行世界源模板强制隐藏无叠画，`Stop` 恢复原编辑态；拖入 `VirtualRowItem.prefab.ron` 单笔完成模板实例化与绑定。 |
| **`UE-VL-03`** | `FieldDrag` 单笔合并、`Esc` 回滚与删除重连 | 连续拖动 `Input_VListRowHeight` 多步后松手仅产生 **`1` 笔**事务，拖中按 `Esc` 产生 **`0` 笔**并回滚；在 Hierarchy 删除 `RowTemplate` 后槽位显 `Missing(#id)`，按 `1` 次 `Ctrl+Z` 自动无损恢复池化渲染。 |
| **`UE-VL-04`** | 拓扑冲突诊断与一键自愈 | 向 `Content` 挂载启用态 `VerticalLayoutGroup` 或将 `RowTemplate` 拖入 `Content` 内：Hierarchy 显 `!VList` 且展开对应红卡；点击 `Btn_VListDisableContentLayout` / `Btn_VListMoveTplOut` 单笔当帧自愈，按 `1` 次 `Ctrl+Z` 还原。 |
| **`UE-VL-05`** | 行内 `UiInputField` / `UiDropdown` 滚出回收与键柄跟焦 | 在行内输入框唤起 `preedit` 或展开 `UiDropdown` 后滚出视口：当帧取消 `preedit`（保留已提交文本）、关闭 IME、收起浮层且不反向拉回滚动条；非组合态按 `ArrowDown` 跨出视口底边时调用 `ensure_row_visible` 最小滚动并聚焦新行同槽控件。 |
| **`UE-VL-06`** | `200 px` 极窄栏、`"::"` 冒泡与细线 `0` 圆角 | 设窗口 `880 × 640`、Inspector `iw = 200.0 px`（`inner_w = 184.0 px`）：拾取槽、`2×2` `Padding`、四档快切钮与自愈卡满足 `overflow_x == 0.0 px` 且零重叠；全树 `<= 4.0 px` 节点 `corner_radius == 0.0`，按钮与槽位内部展示子节点均含 `"::"`；`Game` 与 `Player` 抓图零 `Scene 2D` 辅助线框污染。 |

- **零残留自清理纪律**：所有离屏抓帧、临时打包工程与验证输出统一写入 `tmp/docs-artifacts/testing-batches/canvas-virtual-list/<guid>/` 并在 `finally` 块强制递归删除，严禁向 `docs/` 提交任何截图、日志或 JSON，严禁遗留编译与抓帧缓存。
