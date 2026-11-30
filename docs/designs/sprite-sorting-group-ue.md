# Sprite 分组挂载、层级归属反馈与叠放预览 UE 规格

- **任务编号**：`task_f00b4d8c`（前置界面 UE 设计与实现后界面验收走查基准）
- **权威系统规格**：[sprite-sorting-group.md](sprite-sorting-group.md)（`task_ba3ba874`，Phase 2C）
- **同系视觉基线**：[canvas-group-ue.md](canvas-group-ue.md) · [sprite-atlas-pixel-perfect-ue.md](sprite-atlas-pixel-perfect-ue.md) · [lighting-2d-ue.md](lighting-2d-ue.md) · [frame-debugger-ue.md](frame-debugger-ue.md)
- **对齐源码锚点**：[theme_ext.rs](../../crates/me-editor/src/theme_ext.rs) · [canvas_menus.rs](../../crates/me-editor/src/canvas_menus.rs) · [inspector_panel.rs](../../crates/me-editor/src/inspector_panel.rs) · [inspector_2d.rs](../../crates/me-editor/src/inspector_2d.rs) · [inspector_tilemap.rs](../../crates/me-editor/src/inspector_tilemap.rs) · [inspector_particle_2d_ui.rs](../../crates/me-editor/src/inspector_particle_2d_ui.rs) · [inspector_lighting_2d.rs](../../crates/me-editor/src/inspector_lighting_2d.rs) · [lighting_2d_input.rs](../../crates/me-editor/src/lighting_2d_input.rs) · [panels.rs](../../crates/me-editor/src/panels.rs) · [controls.rs](../../crates/me-editor/src/controls.rs) · [keyboard.rs](../../crates/me-editor/src/keyboard.rs) · [viewport_tabs.rs](../../crates/me-editor/src/viewport_tabs.rs) · [rect_tool.rs](../../crates/me-editor/src/rect_tool.rs) · [frame_debugger_panel.rs](../../crates/me-editor/src/frame_debugger_panel.rs) · [check-arch.py](../../scripts/check-arch.py)

---

## 1. 模块切分、跨面板四态视觉词典与自绘铁律

### 1.1 编辑器模块预算与 `controls.rs` 防超限护栏

当前主线 `crates/me-editor/src/controls.rs`（`974` 行）紧贴 [check-arch.py](../../scripts/check-arch.py) 的 `1000` 行硬上限，`panels.rs`（`620` 行）与 `scene_ops.rs`（`795` 行）已超 `600` 行软上限，`inspector_2d_actions.rs`（`537` 行）、`viewport_tabs.rs`（`528` 行）与 `rect_tool.rs`（`579` 行）接近软上限。编辑器侧必须按表 1-1 切分模块，确保新文件均 `<= 450` 行且 `controls.rs` 净行数不增加：

| 模块路径 | 修改形式与行数预算 | 核心职责边界 |
| :--- | :---: | :--- |
| `crates/me-editor/src/inspector_sorting_group.rs` | 新增，`<= 450` 行 | 承载 `Fold_SortingGroup` 四字段面板、未知层告警修复卡、组底部摘要卡 `SortingGroupEffectiveCard`、子渲染器归属横条 `SgRendererScopeBanner`、`OrderScrubSession` 拖拽合并状态机与三档窄栏布局。 |
| `crates/me-editor/src/hierarchy_reparent.rs` | 新增，`<= 450` 行 | 计算 Hierarchy 四态行级微章、子树归属导引线（Scope Rail）、同序决胜队列（Tie-break Cohort）、三区拖拽热区、预计归属气泡、防环预检、`ReparentEntity` / `ReorderSibling` 及整树后序 `Delete` 单批事务。 |
| `crates/me-editor/src/sorting_group_gizmos.rs` | 新增，`<= 320` 行 | 在 `Scene` 视口绘制选中组聚合世界包围盒（Group Bounds Outline）、空容器原点靶标、右下只读叠放胶囊 `SortingStackOverlay / SortingStackPill` 及窄视口悬浮明细。 |
| `crates/me-editor/src/headless_sorting_group.rs` | 新增，`<= 450` 行 | 实现 `--nographics --verify-sprite-sorting-group <dir>` 后台走查驱动、三面板几何断言与双分辨率像素对账。 |
| `crates/me-editor/src/controls.rs` | 瘦身委托，**净行数 `<= 0`** | 将 L231–251 与 L451–472 的内联 `HierReparent` 逻辑提取替换为 `hierarchy_reparent::{move_drag, finish_drag}` 单行委托；`OrderScrubSession` 指针与取消钩子统一经 `lighting_2d_input.rs`（增量 `<= 15` 行）转发。 |
| `crates/me-editor/src/{canvas_menus.rs, inspector_panel.rs, inspector_2d.rs, inspector_tilemap.rs, inspector_particle_2d_ui.rs, inspector_lighting_2d.rs, panels.rs, viewport_tabs.rs, workspace.rs}` | 薄接入，各文件增量 `<= 25` 行 | 注册创建与挂载菜单、接入组件卡片与子渲染器横条、扩展 `Tilemap` 节点采集、挂载 `HierDragOverlay` 与 `sorting_group_gizmos::draw`。 |

### 1.2 跨面板统一四态视觉词典（Inspector × Hierarchy × Scene）

设实体 $E$ 挂载 `SortingGroup`，其严格祖先链上处于 `enabled == true` 的 `SortingGroup` 数量为 $d_{\text{eff}}$。三面板统一复用 [theme_ext.rs](../../crates/me-editor/src/theme_ext.rs) 的 `pk::*` 设计令牌，严格避开 `UiCanvas` 专属色 `pk::IC_CANVAS`（`#38BDF8`）与精灵选框橙 `pk::RECT_OUTLINE`（`#FF8F26`）：

| 状态编号与语义 | 精确触发谓词 | 主色令牌与色值 `[fill, border, text]` | Inspector 角色胶囊 | Hierarchy 行尾微章与导引线 | Scene 视口包围盒与左上微标 |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **① 根级原子组**<br/>（Root Atomic） | `enabled && !sort_at_root && d_eff == 0`（含外层组全部禁用穿透后的顶层有效组） | **薄荷青 `pk::IC_IMAGE`**<br/>`[#162E29, #4FC1A6, #7CE8CC]` | `Root Atomic Group` | `Gameplay:0` / `Default`<br/>（紧凑 `Gp:0` / `Df`）<br/>+ `2.0 px` 薄荷青实线轨 | `6px/6px` 薄荷青标准虚线框（直接选组 `1.5 px`，选子项 `1.0 px` Alpha `0.65`）<br/>`⧉ <Group> · <Layer>:<Order>` |
| **② 嵌套局部子组**<br/>（Nested Scoped） | `enabled && !sort_at_root && d_eff >= 1` | **岩板蓝 `pk::INFO`**<br/>`[#18283E, #5AA9FF, #9AC8FF]`<br/>（3 层轨辅色 `pk::IC_MESH` `#C792EA`） | `Scoped in '<G_m>'`<br/>（及子渲染器 `SgRendererScopeBanner`） | `·Gameplay:1`<br/>（紧凑 `·Gp:1`）<br/>+ 外轨不断开并列岩板蓝子轨 | `6px/6px` 岩板蓝标准虚线框<br/>`⧉ ·<Group> · <Layer>:<Order> (in <G_m>)` |
| **③ 根级逃逸组**<br/>（Root Escaped） | `enabled && sort_at_root` | **暖金色 `pk::IC_LIGHT`**<br/>`[#2E2714, #E8C547, #FFE082]` | `Sort At Root · Escaped` | `^Gameplay:1`（紧凑 `^Gp:1`，极窄右上 `3×3` `::esc` 金点）+ `6×6` 暖金断轨锚点与暖金新根轨 | `8px/4px` 暖金长虚线框（`1.5 px`）+ 四角 `6×6 px` 直角护角<br/>`⇪ ^<Group> [Root Escape] · <Layer>:<Order>` |
| **④ 禁用穿透组**<br/>（Pass-through） | `!enabled`（按上游表 `T3-B` 统一忽略 `sort_at_root`） | **镂空暗灰 `pk::MUTED`**<br/>`[#23272E00, #4B5263, #8B949E]` | `Disabled (Pass-through)`<br/>（折叠头图标降为 `pk::DIM`） | 镂空灰框 + **`1.0 px` 水平贯穿删除线 `::strike`**（行标题保持亮白 `pk::TEXT`）+ 3 段虚线轨 | `2px/6px` 暗灰稀疏点框 + 四角 `4 px` 开口<br/>`⊘ <Group> [Disabled · Pass-through]` |

- **专项诊断与交互色令牌**：琥珀橙 `pk::WARN`（`#F5A524` + `ic::TRIANGLE_ALERT`）专用于**未知排序层告警**、**最近父组禁用穿透横条**与 **L4 层级前序决胜标签**；绯红 `pk::ERR`（`#F04D58`）专用于**非法输入、非有限 Z 剔除警告与环路拖拽拒绝**；品红 `pk::PINK`（`#F0507A`）专用于**数值框聚焦、Scrub 激活、`Ping` 闪框与同分顶层 `#M/M ↑` 高亮**。

### 1.3 `me_ui` 自绘、视口纯净与作者数据只读四条铁律

1. **装饰子节点 `"::"` 命中冒泡铁律**：按钮、拾取框、可拖拽标签、胶囊、Hierarchy 微章与导引线内部的所有子节点名称必须包含 `"::"`（如 `"SortingGroupLayerPickBtn::lbl"`、`"EntityRow_{bits}::sg_badge"`、`"Btn_SgPillSelectGroup::ic"`），确保 `controls::resolve_hit` 将指针命中零死区冒泡至父交互节点。
2. **细几何体显式 `corner_radius: 0.0` 铁律**：所有宽度或高度 `<= 4.0 px` 的节点（含 `1.0 px` 分隔线、Hierarchy `2.0 px` 导引线与插入线、`1.0 px` 禁用删除线、`3×3 px` 逃逸角标、Scene 包围盒虚线段与四角护角）必须显式声明 `corner_radius: 0.0`，防止 `SDF_UI_WGSL` 默认 `6.0 px` 圆角丢弃片元。
3. **`Game` 视口渲染目标纯净隔离铁律**：组聚合包围盒、原点十字靶标与右下 `SortingStackOverlay / Pill` 仅叠加在 `Scene` 视口（`view_id = 0`）UI 层，严禁写入 `Game` 视口（`view_id = 2`）离屏纹理，确保 Editor `Game` 视口与独立 `me-player`（`view_id = 1`）输出 `RGBA` 零误差一致。
4. **作者数据只读展示铁律**：遇到未知非空 `sorting_layer` 或非有限变换 `Z` 时，UI 仅展示告警态与运行期回退说明，**严禁在面板构建或渲染提取时静默改写 `SortingGroup` 字段或将 `EditorState.scene_dirty` 置为 `true`**。

---

## 2. 创建挂载入口、Inspector 面板、双视角摘要与可撤销窄栏规范

### 2.1 四处对象创建入口、组件搜索拾取与防呆契约

1. **新建空容器实体（`CreateSortingGroupBtn`）**：
   - 在 `canvas_menus::sprite_menu(playing)` 的 `"2D Object"` 子菜单单点注册（图标 `ic::LAYERS`，色 `pk::IC_IMAGE`，文案 `"Sorting Group"`，`!state.is_playing` 时启用），同步覆盖全部 **4 处**创建入口：顶栏 `GameObject > 2D Object > Sorting Group`、Hierarchy 右键 `2D Object > Sorting Group`、Hierarchy 左上 `+ > 2D Object > Sorting Group`、Scene 右键 `Create Object Here > 2D Object > Sorting Group`。
   - **父节点决议**：若当前选中存活实体 `parent` 不属于 `UiCanvas` 子树，则挂为 `parent` 末尾子节点（`LocalTransform::IDENTITY`）并自动展开 `parent`；若未选中或当前选中节点位于 `UiCanvas` 子树内，则回退在场景根级创建（Scene 右键取 `scene_ctx_point_2d`，其余取原点；因 Canvas 回退时状态栏提示 `"Created Sorting Group at Scene Root (SortingGroup governs World 2D renderers)"`）。
   - **组件构成与单事务**：默认名称 `"Sorting Group"`，仅挂载 `LocalTransform + WorldTransform + SortingGroup::default()` 及 `SiblingIndex / HierarchyOrder`，提交 **`1` 条** `"Create Sorting Group"` 事务并自动选中新实体。
2. **组件挂载与搜索拾取（`Add2D_SortingGroup` + `AddCompSearchInput`）**：
   - 注册于 `Component > Rendering 2D > Sorting Group` 与 Inspector 底部 `+ Add Component > Rendering 2D > Sorting Group`。
   - 在 `OpenMenu::AddComponent` 弹窗顶部固定渲染 `24.0 px` 高搜索框 `AddCompSearchInput`（占位符 `"Search components..."`，打开自动获焦；输入 `"sort"` / `"group"` / `"2d"` 拍平匹配 `Add2D_SortingGroup`，支持 `ArrowUp / ArrowDown / Enter / Esc` 键盘闭环）。
3. **四级防呆与零 `RectTransform` 红线**：
   - 未选实体显示 `"Select a GameObject"`（置灰）；Play 模式显示 `"Read-only while playing"`（置灰）；**目标实体已挂载 `SortingGroup` 时菜单项置灰显示 `"Already added"`**，若经命令触发后端 `SceneOp::AddSortingGroup` 则确定性返回 `TxError::DuplicateSortingGroup { entity_bits }`（`undo_len + 0`，状态栏提示并使既有 `Fold_SortingGroup` 闪琥珀框 `200 ms`）。
   - **严禁自动附加 `RectTransform` 或切换 `RectTool`**：创建或挂载 `SortingGroup` 时保持 `LocalTransform` 与当前 `GizmoMode` 不变；若用户在已有 `UiCanvas` 子树节点上手动挂载，保留既有 `RectTransform` 并在卡片顶部展示琥珀提示 `"Inside Canvas subtree: SortingGroup only affects World 2D renderers; UI widgets follow Canvas tree order."`。

### 2.2 Inspector 卡片栈序、四字段交互与未知层修复

`Fold_SortingGroup` 固定排在 **`Transform` 之后、`SpriteRenderer / Light2D / ParticleSystem2D / Tilemap` 之前**，直观对应同体挂载时的路径顺序 `[Step(G), LeafStep(D_G)]`：

```text
[宽栏 iw >= 320 px · 根级组态与未知层告警态]
▾ [✓] [⧉] Sorting Group                                                  [⋮]  <-- Fold_SortingGroup + Chk_SortingGroupEnabled + CompMenu_SortingGroup
  Sorting Layer           [ ⚠ CustomBossLayer (Fallback: Default)       ▾ ]  <-- SortingGroupLayerPickBtn (未知层描琥珀框 pk::WARN)
  ┌─ ⚠ Unknown Sorting Layer ──────────────────────────────────────────────┐ <-- SortingGroupUnknownLayerCard
  │ 'CustomBossLayer' is not in SORTING_LAYERS_2D. Runtime uses 'Default'  │
  │ (rank 0). Authored name is preserved until you select a valid layer.   │
  │ [                        Use 'Default' Layer                         ] │ <-- Btn_SortingGroupResetLayerDefault
  └────────────────────────────────────────────────────────────────────────┘
  Order in Layer   <->    [ 10                                 ] [ − ] [ + ] <-- SortingGroupOrderScrub + CanvasEdit_SortingGroupOrder + Dec/Inc
  Sort At Root            [✓]                                                <-- Chk_SortingGroupSortAtRoot
  Escapes 'OuterGroup' sorting prefix: sorts directly at root world level.   <-- SortingGroupSortAtRootHint
  ──────────────────────────────────────────────────────────────────────────  <-- SortingGroupEffectiveSep (1.0 px, corner_radius: 0.0)
  ┌─ [Sort At Root · Escaped] ─────────────────────────────────────────────┐ <-- SortingGroupEffectiveCard (暖金边 pk::IC_LIGHT)
  │ World Slot: Default : 10 (Rank 0 · Fallback) · Bypasses 'OuterGroup'   │
  │ Encapsulates 3 active 2D renderers (2 Sprite, 1 Tilemap)               │
  │ [                     Locate Bypassed 'OuterGroup'                   ] │ <-- Btn_SgSelectOuterGroup
  └────────────────────────────────────────────────────────────────────────┘
```

1. **标题栏 `Enabled` 与右上 `⋮` 菜单**：
   - `"Chk_SortingGroupEnabled"`（`16×16 px`）直接绑定 `SortingGroup.enabled`；取消勾选提交 `1` 条 `"Toggle Sorting Group"` 事务，图标降为 `pk::DIM`，宽栏标题变为 `"Sorting Group (Pass-through)"`，下方三字段保持可预编辑，**绝不隐藏后代渲染器**。
   - 右上 `"CompMenu_SortingGroup"` 提供 **`CompCtx_Reset`**（非默认值且 `!is_playing` 时启用，恢复 `(true, "Default", 0, false)`）与 **`CompCtx_Remove`**（提交 `1` 条 `SceneOp::RemoveSortingGroup`，100% 保留实体自身、变换与全部子节点，`1× Ctrl+Z` 恢复原四字段）。
2. **`Sorting Layer` 单一层表复用与未知层一键修复**：
   - `"SortingGroupLayerPickBtn"` 100% 复用 `me_render::SORTING_LAYERS_2D` 五项：`Background (-100)`、`Default (0)`、`Gameplay (+100)`、`Foreground (+200)`、`Overlay2D (+300)`。
   - 场景保留未知非空层名 `<Raw>` 时：拾取框描琥珀边 `pk::WARN` 显示 `"⚠ <Raw> (Fallback: Default)"`，正下方展开 `"SortingGroupUnknownLayerCard"` 并提供 `"Btn_SortingGroupResetLayerDefault"`（点击提交 `1` 条事务置为 `"Default"`，`Ctrl+Z` 还原 `<Raw>`）。
   - 写入校验要求 `!layer.trim().is_empty() && layer.len() <= 64`；越界返回 `TxError::InvalidSortingGroupLayer`（`0` 事务，闪红框 `200 ms`）。
3. **`Order in Layer` 全 `i32` 饱和三合一控件**：
   - 横向 Scrub 标签 `"SortingGroupOrderScrub"`：超出 `4.0 px` 死区后每 `4.0 px` 步进 `1`（`Shift` 为 `10`，`Alt` 每 `12.0 px` 为 `1`），全程以 `i64` 钳制至 `[i32::MIN, i32::MAX]` 饱和运算。
   - 等宽数值框 `"CanvasEdit_SortingGroupOrder"`：支持上下方向键步进；`Enter / Tab / 失焦` 时合法整数提交 `1` 条事务，超 `i32` 大整数饱和钳制并闪琥珀框 `200 ms`，非整数草稿（如 `"3.5"`、`"abc"`）拒绝写入、闪红框 `200 ms` 并回退原值；`Esc` 零事务放弃草稿。
   - 步进钮 `"SortingGroupOrderDecBtn"` `[−]` 与 `"SortingGroupOrderIncBtn"` `[+]`：单击 `±1`（`Shift+Click` `±10`），达 `i32::MIN / MAX` 极值时自动置灰。
4. **`Sort At Root` 四分支动态说明（`"SortingGroupSortAtRootHint"`）**：
   - `!enabled`：提示禁用期间忽略逃逸开关；无激活外层组：提示已处根级世界流；有激活外层组 `<Outer>` 且 `false`：提示作为原子单元在 `<Outer>` 内局部排序；有激活外层组 `<Outer>` 且 `true`：以暖金色提示截断 `<Outer>` 排序前缀直达根级（保留父级 `WorldTransform` 与 `SceneActive` 继承）。
   - **Play / Pause 预览隔离**：运行期禁用 `Add / Remove / Reset`，允许直接调整四字段实时观察仿真变化（不写 `edit_transactions`），`Stop` 时由快照完整丢弃。

### 2.3 组底部摘要卡与子渲染器归属横条双视角联动

1. **组宿主底部 `"SortingGroupEffectiveCard"`**：按 §1.2 四态胶囊实时展示对外生效槽位 `"World Slot: <EffLayer> : <order> (Rank <rank:+>)"`（或嵌套路径 `"Scoped in '<G_m>' -> Local <EffLayer> : <order>"`）、受管辖激活 2D 渲染器分类计数 `<S> Sprite, <T> Tilemap, <P> Particle`（组根自挂渲染器时附注 `"Includes self <Kind> (drawn before children on tie)"`；实体失活或 `Z` 非有限时置顶显式告警），并在嵌套／逃逸态提供 `Btn_SgSelectOuterGroup` 一键选中外层组。
2. **子渲染器顶部 `"SgRendererScopeBanner"`（统一接入 `SpriteRenderer`、`Tilemap`、`ParticleSystem2D`）**：
   - **零干扰门控**：自身及祖先链无任何 `SortingGroup` 时输出 `0` 个节点。
   - **对外原子序 vs 组内局部序并列**：存在有效祖先组链 $[G_1, \dots, G_k]$ 时，描岩板蓝边 `pk::INFO` 并列展示 `"Group Scope: '<G_1>' (<G1Layer> : <G1Order>)"` 与 `"Local Order in Group: <LocalLayer> : <LocalOrder>"`，同时将下方两个字段标题动态改为 `"Sorting Layer (Local)"` 与 `"Order in Group"`。
   - **最近父组禁用穿透消歧**：若最近组祖先 $G_{\text{dis}}$ 处于 `enabled == false`，描琥珀边 `pk::WARN` 明确显示穿透至外层有效组 `<G_k>` 或回退 `"Global World 2D Stream"`。
   - **零事务定位按钮**：提供 `Btn_SgPingGroup`（展开祖先链、滚入视口并触发 `1.2 s` 品红闪框，保持当前选中不变）与 `Btn_SgSelectGroup`（直接切换 Inspector 至所属组；含禁用中间组时增供 `Btn_SgSelectDisabledGroup`）。

### 2.4 Inspector 三档窄栏断点与 `OrderScrubSession` 单事务状态机

1. **Inspector 三档响应式断点（触控高恒为 `24.0 px`，折叠头 `28.0 px`，`overflow_x == 0 px`）**：

| 维度 | 宽栏（`iw >= 320 px`） | 标准栏（`260~319 px`） | 极限窄栏（`220~259 px`，向下兼容 `200 px` 坞站底限） |
| :--- | :--- | :--- | :--- |
| **内边距与标签宽** | `pad=[18,2,12,10]`, `gap=8`, `label_w=96` | `pad=[12,2,8,8]`, `gap=5`, `label_w=78` | `pad=[8,2,8,8]`, `gap=4`, `label_w=54` |
| **`Sorting Layer` 行** | `"Sorting Layer"` + `"<Layer> · <rank:+>"` | `"Sorting Layer"` + `"<Layer> (<rank:+>)"` | 标签 `"Layer"` (`54 px`) + 拾取框 `>= 146 px`（未知层显示 `"<MidName> (-> Default)"`） |
| **`Order in Layer` 行** | `"Order in Layer"` + 输入框 `>= 130` + `[−][+]` | `"Order in Layer"` + 输入框 `>= 104` + `[−][+]` | 标签 `"Order"` (`54 px`) + 输入框 `>= 90 px`（完整容纳 `-2147483648`）+ `[−][+]`；`< 220 px` 自动拆为上下双 `24 px` 行 |
| **`Sort At Root` 行** | 左标签 `96 px` + 右 `16×16` 勾选框 | 左标签 `78 px` + 右 `16×16` 勾选框 | 左置 `[16×16]` + `6 px` + `"Sort At Root"` 满剩余宽（零省略号） |
| **受控子渲染器标签** | `"Sorting Layer (Local)"` / `"Order in Group"` | `"Local Layer"` / `"Order in Group"` | `"Loc Layer"` / `"Loc Order"` |
| **名称省略与横条按钮** | `ellipsis_mid` `28` 字符；路径单行，按钮双列 | `ellipsis_mid` `20` 字符；路径拆上下双行，按钮双列 | UTF-8 安全 `ellipsis_mid` `14` 字符；正文自动折行，按钮缩写为 `[⌖ Ping]` + `[↗ Select]` |

2. **`OrderScrubSession` 连续拖拽合并与中断回滚状态机**：

```mermaid
stateDiagram-v2
    [*] --> Idle
    Idle --> Armed : PointerDown LMB on SortingGroupOrderScrub
    Armed --> Idle : PointerUp within 4px deadzone (0 tx)
    Armed --> Scrubbing : CursorMoved >= 4px (capture drag_before)
    Scrubbing --> Scrubbing : CursorMoved (saturating i32 write + sync hierarchy + tick_edit_only, 0 tx)
    Scrubbing --> Idle : PointerUp with after == drag_before (0 tx)
    Scrubbing --> Idle : PointerUp with after != drag_before (restore drag_before then commit 1 UpdateSortingGroup, undo_len + 1)
    Armed --> Idle : Esc or FocusLost or SelectChange or EnterPlay (0 tx)
    Scrubbing --> Idle : Esc or FocusLost or SelectChange or EnterPlay (restore drag_before + tick_edit_only, undo_len + 0, dirty and redo unchanged)
```

---

## 3. Hierarchy 归属微章、导引线、同序决胜、重挂调序与窄栏规范

### 3.1 行首图标、微章精简规则与三向状态区分

1. **行首图标、类型搜索与节点采集**：
   - 纯容器 `SortingGroup` 行首使用 `ic::LAYERS`（启用态 `pk::IC_IMAGE` `#4FC1A6`，禁用态 `pk::MUTED`）；复合宿主（同时挂 `SortingGroup` 与渲染器）保留主渲染器图标（`ic::IMAGE / LAYOUT_GRID / SPARKLES`），由行尾胶囊微章表达分组身份。
   - 搜索框追加类型标签 `t:SortingGroup` 与 `t:Group2D`；`panels::build_hierarchy_section` 查询条件扩展为 `Or<(With<LocalTransform>, With<me_render::Tilemap>)>`，确保 `Grid2D` 下无显式 `LocalTransform` 的 `Tilemap` 在组子树中完整显示。
2. **微章层名缩写与零序降噪规则**（`15.0 px` 高胶囊，`FontKind::Mono` `10.0 px`）：
   - 双字母固定缩写：`Background -> Bg`、`Default -> Df`、`Gameplay -> Gp`、`Foreground -> Fg`、`Overlay2D -> Ov`；未知层 `<Custom>` 标准档显示 `"!<Custom<=6>->Df"`、紧凑档显示 `"!Df"`（描琥珀边 `pk::WARN`）。
   - `Default:0` 精简：组处于 `"Default"` 且 `order == 0`（非同序决胜态）时省略 `:0` 显示 `Default` / `Df`；显式业务层 `order == 0`（如 `Gameplay:0`）保留 `:0`（`68%` 次级字色对比）；组内普通叶子精灵为 `Default:0` 且非同分时默认隐藏冗余 `Df:0`（悬停或选中时显影）。
   - 同行多微章并存：修正 `panels.rs` 光照微章吞没排序微章问题，`w >= 260 px` 时左置光照微章、右置紧贴行尾的 `sg_badge`；`w < 260 px` 时保留 `sg_badge`，其余收归 Tooltip。
3. **禁用穿透态 vs 整树失活 vs 视口隐藏严格三向区分**：

| 对比维度 | `SortingGroup { enabled: false }`（状态 ④） | `SceneActive(false)`（`Alt+Shift+A` 失活） | `hidden_entities`（左槽 `Eye` 仅编辑隐藏） |
| :--- | :--- | :--- | :--- |
| **组根与后代行文字及图标** | **100% 保持正常亮白 `pk::TEXT` 与彩色图标** | 整棵子树文字与图标全部降暗为 `pk::MUTED / DIM` | 隐藏行降暗，左槽常亮粉红 `ic::EYE` |
| **行尾微章与左侧导引线** | 镂空灰框 + **`1.0 px` 水平删除线 `::strike`**；左侧 **3 段虚线穿透轨**（外层有效实线轨直接贯穿） | 保持原色但 Alpha `× 0.40`（无删除线）；暗灰单实线 | 保持原色但 Alpha `× 0.50` |
| **双端渲染结果** | **子精灵全部正常可见**，剥离本层组前缀向上穿透（`S4`） | **整棵子树跳过提取（`0` Quad）**，含 `sort_at_root` 子组一并剔除 | 仅影响 Scene 编辑辅助，不写入场景文件 |

### 3.2 展开子树左侧归属导引线（Scope Rail）几何与拓扑规则

在展开态 `SortingGroup` $G$（树深度 $d_G \ge 1$）的全部可见后代行 $D$（$d_D > d_G$）缩进区 `"EntityRow_{D}::ind"` 内绘制宽 `2.0 px`（`corner_radius: 0.0`）竖向导引线，横坐标严格对准父组折叠箭头中心正下方：

$$x_{\text{rail}}(d_G) = d_G \cdot \text{indent\_step} + \min\!\big(\text{gap} + 0.5 \cdot \text{chev\_w} - 1.0,\ \text{indent\_step} - 3.0\big)$$

- **多层局部嵌套延续**：根组 $G_1$ 绘制薄荷青实线轨（`#4FC1A6`），第 2 层子组 $G_2$ 在保留左侧 $G_1$ 实线不断开的同时并列岩板蓝实线轨（`#5AA9FF`），第 3 层并列紫晶实线轨（`#C792EA`）；每条启用轨在子树末行以 `4×2 px` 短脚 `└` 收尾。
- **`sort_at_root` 暖金锚点断轨重起**：在逃逸子组行首绘制 `6×6 px` 暖金锚点 `"EntityRow_{G}::rail_escape_anchor"`（`#E8C547`）；其子树区间内所有严格外层父组实线轨立即断开（仅留极淡变换参考点），改引出 `2.0 px` 暖金新根轨；外层父组在后续非逃逸兄弟行（如表 `T2B` `OuterCloak`）自动恢复闭合。
- **禁用穿透虚线与搜索平铺兜底**：禁用组绘制 3 段离散虚线且外层有效实线轨直接贯穿；搜索过滤平铺态隐藏导引线，在受控叶子微章前追加灰字归属前缀 `"<GroupShort>/"`。

```text
▾ 🔥 S2_NestedRootEscape                                                 9
  ▾ ⧉ OuterGroup                                              [Gameplay:0]   <-- ① 根级原子组 (薄荷青胶囊)
    │ 🖼 OuterBody                                                         <-- 薄荷青实线轨 │ (Default:0 降噪隐藏)
    ◆▾ ⧉ WeaponGroup                                         [^Foreground:10] <-- ③ 逃逸组 (暖金锚点 ◆ + 暖金 ^ 胶囊)
    ·  ║ 🖼 WeaponBlade                                           Bg:0      <-- 外轨断开为淡点 · , 暖金新根轨 ║ 接管
    ·  ║ ▾ ⧉ GemSubGroup                                      [·Default:-5]  <-- ② 随逃逸组提升的局部子组 (暖金轨 ║ + 岩板蓝轨 │)
    ·  ║   └ 🖼 GemSpark                                          Ov:0
    │ ▾ ⧉ DisabledFxGroup                                    [-Background:-50-] <-- ④ 禁用穿透组 (镂空灰框 + 1px 删除线, 行字亮白)
    │   ┆ 🖼 LeafSpark                                            Fg:0      <-- 外层薄荷青实线轨 │ 连续贯穿! 内轨呈虚线 ┆
    └ 🖼 OuterCloak                                               Ov:0      <-- 外层薄荷青实线轨恢复并以 └ 收尾
```

### 3.3 同序决胜队列（Tie-break Cohort）辨识规范

对激活的世界 2D 叶子可绘制项与启用态 `SortingGroup`（含 `S5` 纯容器组 `MidA / MidB`）按四元组 $\big(\text{EffectiveScopeId},\ \text{layer\_rank},\ \text{order\_in\_layer},\ \text{quantized\_z}\big)$ 单趟分桶（$\text{quantized\_z} = (\text{world\_z} \times 10000.0).\text{round}() \text{ as } \text{i32}$）。桶内元素数 $M \ge 2$ 时按 `HierarchyOrder(h)` 升序（即 Hierarchy 从上到下行序）决胜：
- **常态轻提示**：同分成员微章末尾附加 `=`（如 `Gp:5=`、`Gameplay:0=`；原本隐藏的 `Df:0` 露头为 `Df:0=`）。
- **悬停／选中全队列显影**：选中或悬停桶内任一成员（或其直属父组）时，同桶全部 $M$ 个成员在微章左侧同步亮起等宽序章 `"EntityRow_{bits}::tie_rank"`：**`#1/M ↓`**（冷蓝 `#5AA9FF`，最先绘制垫底）、**`#k/M ↕`**（中性灰）、**`#M/M ↑`**（品红 `#F0507A`，最后绘制覆盖上方同分项），并在 Tooltip 与状态栏写明决胜关系（含表 `T4` 父自身图元 `h_parent < h_child` 恒垫底说明）。

### 3.4 三区拖拽重挂（`ReparentEntity`）、兄弟调序（`ReorderSibling`）与后序删树

左键拖拽移动满 `5.0 px` 激活 `HierReparent`，所有指示器统一绘制于 `EditorRoot` 顶层免裁切 `"HierDragOverlay"`（`popup: true`）。按目标行高 `ROW_H = 22.0 px` 归一化纵向位置 $u \in [0, 1]$ 划分三区：

```mermaid
flowchart TD
    A["Hierarchy 左键拖拽激活 (位移 >= 5.0 px)"] --> B{"命中目标类型"}
    B -- "HierSceneRoot 或列表底部空白区" --> C["根级末尾落点 ReparentEntity(None)"]
    B -- "EntityRow_target" --> D{"防环预检: target 为自身行体或严格后代?"}
    D -- "是" --> E["非法环路拒绝态: 禁止光标 + 红框 pk::ERR + 气泡报错 + 松手 0 事务"]
    D -- "否" --> F{"按行高比例 u 划分三区热区"}
    F -- "上 25% 缝隙 (0 <= u < 0.25)" --> G["蓝色 2px 插入线+左端圆点: 插入 target 上方 (同父 ReorderSibling / 跨父 ReparentEntity)"]
    F -- "中 50% 行体 (0.25 <= u <= 0.75)" --> H["蓝色 1.5px 包裹框: 挂为 target 末尾子节点 ReparentEntity(Some(target))"]
    F -- "下 25% 缝隙 (0.75 < u <= 1.0)" --> I["蓝色 2px 插入线+左端圆点: 插入 target 下方 (同父 ReorderSibling / 跨父 ReparentEntity)"]
```

- **实时预计排序归属气泡（`HierDragOverlay::PreviewBubble`）**：指针右下常驻预告松手后的有效归属与覆盖翻转——进组显示 `"Move into HeroGroup (Background:0)"`，进逃逸组显示 `"Move into WeaponGroup (^Gameplay:1 · Root Escape)"`，回根显示 `"Detach to Root (Leaves HeroGroup -> Gameplay:1)"`，同分调序显示 `"Reorder below TwinA (Covers TwinA)"`，非同分调序提示 `"Draw order unchanged"`，环路拒绝显示红框 `"⊗ Invalid Parent: '...' is a descendant of '...'"`。
- **四类树操作与单步 `Ctrl+Z` 保证**：
  1. **保位姿重挂（`ReparentEntity`）**：闭式换算 `new_local`（父缩放分量 $|S_p[k]| < 10^{-6}$ 时保留旧局部缩放且局部平移置 `0`），当帧世界坐标误差 `<= 1e-6` 零像素跳动，仅翻转遮挡；`1× Ctrl+Z` 同时还原 `ParentEntity`、新旧父兄弟 `SiblingIndex` 与 `LocalTransform`。`Create Empty Parent` 同样合并为单批事务。
  2. **同父兄弟调序（`ReorderSibling`）**：通过同父上下 `25%` 拖拽、右键 `Move Up / Down` 或 **`FocusPanel::Hierarchy` 下的 `Alt + ArrowUp / ArrowDown`** 触发，严禁改写 `ParentEntity` 与 `LocalTransform`（位级不变），当帧翻转同分覆盖；首末行越界返回 `NOOP`（`0` 事务）。
  3. **整组子树后序删除（`Delete`）**：按 `scene_preorder` 收集选中根及全部子孙并反转为**叶在前、根在后的严格后序**，装入单条 `TransactionBatch("delete_entity")` 执行 `Despawn`（当帧零孤儿残留）；`1× Ctrl+Z` 先序回放 `RespawnRemoved` 并经 `RemovedEntity::rebind` 逐像素复原全树。

### 3.5 Hierarchy 三档窄栏退化与 `3` 层嵌套像素账本

在标准档（`w >= 260 px`）、紧凑档（`200~259 px`）与极限窄栏（`160~199 px`；`< 128 px` 极端分割额外收起右微章保名称）下，**实体名称始终享有最高保底宽度优先级**，微章在侵占名称保底宽前按 `完整层名 -> 双字母简码 -> 16×15 纯图标 [⧉] + Tooltip` 三级折叠：

| 档位与临界总宽 `w` | 树缩进 `step` | 左槽 `Gutter` | 核算行（3 层嵌套最深处） | 右侧微章宽（含间距） | **实体名实得净宽** | **可见字符数（超额满足保底）** |
| :--- | :---: | :---: | :--- | :---: | :---: | :--- |
| **标准档下界 `260 px`** | `14 px/层` | `38 px` | `depth=3` 组 / `depth=4` 叶 | `50 px` (`·Df:-5`) / `32 px` (`Ov:0`) | **`74.5 px` / `78.5 px`** | **`10~11` ASCII**（保底 `>= 8` ASCII） |
| **紧凑档下界 `200 px`** | `10 px/层` | `29 px` | `depth=3` 组 / `depth=4` 叶 | `41 px` (`^Gp:1`) / `31 px` (`Ov:0`) | **`57.0 px` / `59.0 px`** | **`8` ASCII**（保底 `>= 6` ASCII） |
| **极限窄栏下界 `160 px`** | `7 px/层` | `16 px` 单槽 | `depth=3` 组 / `depth=4` 叶 | `18 px` (`[⧉]`) / `0 px`（入 Tooltip） | **`70.0 px` / `83.0 px`** | **`10~12` ASCII**（保底 `>= 6` ASCII） |

---

## 4. Scene 视口叠放预览、拾取上溯与光照／合批／调试联动

### 4.1 同帧叠放预览、选中组聚合包围盒与右下叠放摘要胶囊

```text
Scene 2D Viewport (width >= 480 px)
+--------------------------------------------------------------------------------+
| [Q][W][E][R][T] | Pivot | Global                     [2D] [☀ 2D Light: ON] ... |
|    [⧉ HeroGroup · Gameplay:0] (薄荷青 #4FC1A6)                                 |
|    ┏╍╍╍╍╍╍╍╍╍╍╍╍╍╍╍╍╍╍╍╍╍╍╍╍╍╍╍╍╍╍╍╍╍╍╍╍╍╍╍╍╍╍╍╍╍╍┓                            |
|    ┇  Cloak (Bg:-50) -> Armor (Fg:50)             ┇  [⇪ ^WeaponGroup [Root Escape] · Gameplay:1]
|    ┗╍╍╍╍╍╍╍╍╍╍╍╍╍╍╍╍╍╍╍╍╍╍╍╍╍╍╍╍╍╍╍╍╍╍╍╍╍╍╍╍╍╍╍╍╍╍┛  ┏━━━╍╍╍╍╍╍╍╍╍╍╍╍╍━━━┓ (暖金 #E8C547)
|                                                       ┃ Hilt -> Gem       ┃
|                                                       ┗━━━╍╍╍╍╍╍╍╍╍╍╍╍╍━━━┛
|                                      +---------------------------------------+ |
|                                      | ⧉ HeroGroup -> Gameplay:0  [↑Grp] [▾] | |
|                                      | #1 Cloak       Bg:-50   —             | |
|                                      | #2 Armor       Fg:50    Layer         | |
|                                      +---------------------------------------+ |
+--------------------------------------------------------------------------------+
```

1. **编辑态与运行期零延迟闭环**：编辑态每次事务或 Scrub 预览均同步执行 `update_hierarchy_order` + `propagate_transforms` + `tick_edit_only()`；运行期在 `Stage::PostUpdate` 同步刷新并在 `Stage::RenderExtract` 前冲刷延迟 `Commands`，`Scene` 与 `Game` 视口跨帧延迟恒为 `0` 帧。修改 `SortingGroup` 或重挂节点不触发静态瓦片几何重建，稳态恒满足 `stats.tilemap.uploaded_chunks == 0`。
2. **组聚合世界包围盒（Group Bounds Outline）**：
   - 在 `scene_is_2d && show_gizmos && !frame_dbg.frozen(0)` 且选中存活激活的组或其后代时，聚合该组原子屏障内的激活未隐藏 `SpriteRenderer / Tilemap / ParticleSystem2D` 世界 XY AABB，投影至屏幕后四边外扩 `3.0 px` 并按 §1.2 四态样式绘制。
   - **逃逸隔离与空容器兜底**：内层 `sort_at_root == true` 逃逸子组不并入外层父组框（仅在其原点标暖金微标 `⇪ Escaped: <Sub>`）；无可见几何的空容器组在世界原点绘制 `12×12 px` 十字靶标（按 `F` 键对准原点并保持正交可视高 `6.0 u`；非空组按 `F` 包络整组 AABB）。
3. **右下只读「Sorting Stack Overlay / Pill」**：
   - 锚定于 `scene_view` 右下内缩 `12.0 px`（遇底部提示条自动上移 `28.0 px`，底色 `with_alpha(pk::FLOAT_BG, 0.90)`，纯会话状态不标脏）。
   - **宽视口展开态（`scene_view.width >= 480 px`）**：顶栏展示对外槽位、上溯钮 `[↑ Group]`（`Btn_SgPillSelectGroup`）与折叠钮 `[▾]`（`Btn_SgPillToggle`）；列表按 `World2dSortPath` 从底到前列出 `#1..#N` 直接成员（超 5 项限高 `100 px` 滚动），支持单击 `Btn_SgPillRow_{idx}` 选中成员，并在 `#2..#N` 右侧标注相对前一项的六级决胜原因胶囊：
     - **L1 排序层秩**：`Layer`（`pk::INFO` `#5AA9FF`）
     - **L2 层内次序**：`Order`（`pk::OK` `#2FBF71`）
     - **L3 量化世界 Z**：`Z`（`pk::IC_MESH` `#C792EA`，悬停显示 `z_q`）
     - **L4 场景树前序**：`Hierarchy #h`（`pk::WARN` `#F5A524`，同层同序同量化 Z 桶决胜）
     - **L6 同实体多渲染器**：`Kind: Map / Spr / Ptc`（`pk::PINK` `#F0507A`，按 `Tilemap < Sprite < Particle` 决胜）
   - **窄视口自动折叠态（`scene_view.width < 480 px`）**：自动折叠为高 `24.0 px` 单行 `SortingStackPill`（如 `⧉ Hero… · Gp:0 (2)` 或 `⧉ Hero… #2/2 · Hierarchy #4`），悬停弹出 `SortingStackTooltip` 展示完整栈；`< 180×96 px` 时转写底部状态栏。

### 4.2 Scene 点击拾取、无冲突快捷键上溯与防误切 `RectTool`

1. **空容器零拦截与二次点击上溯**：无渲染器的空容器 `SortingGroup` 不参与 `rect_tool::pick`，绝不遮挡下层精灵点击。首次左键单击选中光标处 `World2dSortPath` 最大的顶层叶子精灵 `E_leaf`；在同一 `E_leaf` 上**再次原地单击**（位移 `< 2.0 px`）上溯选中最近所属 `SortingGroup` `G`；已选中 `G` 时单击子精灵立即切回子精灵。
2. **跨面板零冲突上溯快捷键**：
   - 在 **`FocusPanel::Scene`** 下按 **`Alt + ArrowUp`**（或按住 **`Alt + Shift` 左键单击**子精灵，或点击胶囊 **`[↑ Group]`**、Inspector **`[↗ Select Group]`**）立即上溯选中最近祖先 `SortingGroup`（连按继续向更外层父组上溯）。
   - 在 **`FocusPanel::Hierarchy`** 下保留 **`Alt + ArrowUp / ArrowDown` 专用于同父兄弟调序（`ReorderSibling`）**，提供 **`Ctrl + Alt + ArrowUp`** 执行所属组上溯，彻底消除快捷键语义冲突。
3. **纯容器 `RectTool` 隔离**：手动开启 `RectTool`（`T` 键）并选中无 `RectTransform` 且无 `SpriteRenderer` 的纯容器 `SortingGroup` 时，不绘制 8 个 UI 拉伸手柄，仅保留组聚合虚线框。

### 4.3 `Light2D` 根组受光继承、散图×图集交错合批与 `Frame Debugger` 保真

1. **`Light2D` 有效受光层实时继承**：启用态 `LightMode2D::Lit` 的世界 2D 渲染器统一按 **`order.root_layer_rank()`**（即 `Path(D)[0].key.0`）采样 `LightMap2D` 与硬阴影。修改根组 `sorting_layer`、勾选内层 `sort_at_root` 或取消勾选 `enabled` 的当帧，整棵受控子树的受光与阴影立即切换；`inspector_lighting_2d::renderer_mode` 同步读取根组有效层提示 `"Lit via root SortingGroup '<G_1>' (layer '<EffLayer>')."`（0 光源时显示琥珀告警），且 `with_light_slice` 不打断同页单批合批。`UiCanvas` 子树与 `MISSING_SPRITE` 保持完全隔离。
2. **交错合批与 `Frame Debugger` 叶子源保真**：
   - 默认 Bindless `page 0`（`128 slots/page`）下，组内或跨组发生 `SpriteAtlas(page 0) -> 原始散图 -> SpriteAtlas(page 0)` 交错（含 `.mcook` 缺失触发 `SourceFallback`）均严格保持 **`1` 条 `Draw` 事件（`world.batches == 1`）**；跨页 `page 0 -> page 1 -> page 0` 保序切分为 `3` 批；遇 `Tilemap(K 块)` 保序切分为 `Sprite -> TileBlock -> Sprite`（`2 + K` 批）。
   - `FrameDebugEvent.quad_sources` 的 `entity_bits` **恒定记录发出图元的叶子渲染器实体**（绝不覆写为空容器 `SortingGroup`；组根自挂 `Sliced 9块` 仅自身连续段指向组根），右栏附注 `(via <OwningGroup>)` 且点击 `[Select Entity in Scene]` 精准选中叶子实体。

---

## 5. 核心控件 ID 速查与全链路验收走查清单（`WT-01 ~ WT-07`）

### 5.1 跨面板关键固定 `UiNodeId` / Action ID 对账表

| 面板域 | 固定节点 / Action ID（子装饰节点统一加 `"::"` 后缀） | 用途与几何门禁 |
| :--- | :--- | :--- |
| **菜单与挂载** | `CreateSortingGroupBtn` · `Add2D_SortingGroup` · `AddCompSearchInput` | 4 处对象创建、2 处组件挂载与搜索拾取（已挂置灰 `"Already added"`） |
| **Inspector 组卡** | `Fold_SortingGroup` · `Chk_SortingGroupEnabled` · `CompMenu_SortingGroup` · `SortingGroupLayerPickBtn` · `SortingGroupUnknownLayerCard` · `Btn_SortingGroupResetLayerDefault` · `SortingGroupOrderScrub` · `CanvasEdit_SortingGroupOrder` · `SortingGroupOrderDecBtn` · `SortingGroupOrderIncBtn` · `Chk_SortingGroupSortAtRoot` · `SortingGroupSortAtRootHint` · `SortingGroupEffectiveSep` · `SortingGroupEffectiveCard` · `Btn_SgSelectOuterGroup` | 头高 `28 px`、行高 `24 px`；`::top` 与 `SortingGroupEffectiveSep` 高 `1.0 px` 且 `corner_radius: 0.0` |
| **子渲染器横条** | `SgRendererScopeBanner` · `Btn_SgPingGroup` · `Btn_SgSelectGroup` · `Btn_SgSelectDisabledGroup` | 接入 `Sprite / Tilemap / Particle2D` 排序区上方；无组祖先时 `0` 节点 |
| **Hierarchy 面板** | `EntityRow_{bits}::sg_badge`（含 `::esc`、`::strike`）· `EntityRow_{bits}::rail_{depth}` · `EntityRow_{bits}::rail_escape_anchor` · `EntityRow_{bits}::tie_rank` · `HierDragOverlay::{line, dot, wrap, PreviewBubble}` · `Hierarchy::GroupTooltip` | 导引线与插入线宽 `2.0 px`、`::strike` 高 `1.0 px`、`::esc` `3×3 px` 均强制 `corner_radius: 0.0` |
| **Scene 视口叠层** | `SortingGroupBounds_{bits}` · `SortingStackOverlay` · `SortingStackPill` · `Btn_SgPillSelectGroup` · `Btn_SgPillToggle` · `Btn_SgPillRow_{idx}` · `SortingStackTooltip` | 细虚线段与护角强制 `corner_radius: 0.0`；严禁污染 `Game` 视口纹理 |

### 5.2 双分辨率整数采样坐标基准（对齐 [sprite-sorting-group.md](sprite-sorting-group.md) §5.1）

正交主相机固定 `translation = (0, 0, 10)`、`orthographic_size = 3.0`、清屏 `[0, 0, 0, 255]`。在 `me-editor --nographics` 与 `me-player --headless-capture` 下对 `1280×720` 与 `1024×768` 执行 **`RGBA` 零误差断言（`max_abs_diff == 0`，Alpha 恒为 `255`）**：

| 采样点 | 世界坐标 `(x, y)` | `1280×720` `(px, py)` | `1024×768` `(px, py)` | 适用走查场景 |
| :--- | :---: | :---: | :---: | :--- |
| `P_bg` / `P_left` / `P_right` | `(-2.5, 0)` / `(-1.5, 0)` / `(+1.5, 0)` | `(340, 360)` / `(460, 360)` / `(820, 360)` | `(192, 384)` / `(320, 384)` / `(704, 384)` | `S1`, `S4` |
| `P_step1` / `P_step2` / `P_step3` | `(-1.0, 0)` / `(-0.5, 0)` / `(+0.5, 0)` | `(520, 360)` / `(580, 360)` / `(700, 360)` | `(384, 384)` / `(448, 384)` / `(576, 384)` | `S1`, `S2`, `S4`, `S6` |
| **`P_center`** | **`(0.0, 0.0)`** | **`(640, 360)`** | **`(512, 384)`** | `S1`–`S6` 全场景 |
| `P_root_escape` / `P_group_tie` | `(+0.5, +0.75)` / `(0.0, +1.5)` | `(700, 270)` / `(640, 180)` | `(576, 288)` / `(512, 192)` | `S2` / `S5` |
| `P_i1` / `P_i2` / `P_i3` / `P_i4` | `(-1.375 / -1.125 / -0.875 / -0.625, 0)` | `(475 / 505 / 535 / 565, 360)` | `(336 / 368 / 400 / 432, 384)` | `S3A` |
| `P_tm_L` / `P_tm_M` / `P_tm_C` | `(-1.25 / -0.75 / 0.0, +0.25)` | `(490 / 550 / 640, 330)` | `(352 / 416 / 512, 352)` | `S3B` |

### 5.3 六大必验维度与回归闭环分步走查表（挂载／嵌套／重挂／禁用／同序辨识／图层变更）

#### 维度一：组件挂载、防重复、零 `RectTransform` 污染与移除／删树恢复（`WT-01`）

| 步骤 | 夹具与前置态 | 走查执行操作 | 三面板预期视觉反馈 | 像素、事务与状态必过判据 |
| :--- | :--- | :--- | :--- | :--- |
| **`WT-01A`**<br/>创建与挂载 | 新建 2D 场景及 `S1_CrossLayer` 副本 | 1. 执行 `GameObject > 2D Object > Sorting Group` 创建空容器。<br/>2. 选中普通空实体，打开 `+ Add Component` 搜索 `"sort"` 回车挂载。 | • Hierarchy：新增 `ic::LAYERS` 节点并显示薄荷青 `[Default]` 微章。<br/>• Inspector：展开 `Fold_SortingGroup`（默认 `(true, "Default", 0, false)`），底部显示 `Root Atomic Group (0 active 2D renderers)`，**无 `RectTransform`**。<br/>• Scene：未切入 `RectTool`，原点绘制 `12×12 px` 薄荷青十字靶标，不拦截下层精灵点击。 | `world.get::<RectTransform>(e).is_none()`；`state.rect_tool == false`；每次操作 `undo_len + 1`，`1× Ctrl+Z` 精确回退。 |
| **`WT-01B`**<br/>同体挂载与防重 | 含 `SpriteRenderer` 的 `PanelGroup` | 1. 执行 `Component > Rendering 2D > Sorting Group`。<br/>2. 再次打开 `Add Component > Rendering 2D` 检查菜单态并触发后端重复添加校验。 | • Inspector：`Sorting Group` 位于 `Sprite Renderer` 正上方，下卡出现自挂载说明；菜单中 `Sorting Group` 置灰显示 `"Already added"`。<br/>• Hierarchy：保留精灵主图标，行尾显示薄荷青组微章。 | 后端重复 `AddSortingGroup` 返回 `Err(TxError::DuplicateSortingGroup)`，`undo_len + 0`。 |
| **`WT-01C`**<br/>移除组件保子树 | `S1_CrossLayer`（选中 `HeroGroup`） | 1. 点击 `Fold_SortingGroup` 右上 `⋮ > Remove Component`。<br/>2. 依次执行 `Ctrl+Z -> Ctrl+Y -> Ctrl+Z`。 | • 移除当帧：保留 `HeroGroup -> {Cloak, Armor}` 层级缩进，剥离薄荷青微章、导引线、Scene 虚线框与子精灵 `SgRendererScopeBanner`，子精灵当帧解散回全局排序。<br/>• `Ctrl+Z` 当帧：完整恢复 `(true, "Gameplay", 0, false)` 与成组画面。 | 移除当帧 `P_step1=[0,0,255]`、`P_center=[0,255,0]`；`Ctrl+Z` 当帧恢复 `P_step1=[255,0,0]`、`P_center=[255,255,0]`，`world: { quads: 4, batches: 1 }`。 |
| **`WT-01D`**<br/>后序删树与恢复 | `S1_CrossLayer`（选中 `HeroGroup`） | 1. 在 Hierarchy 选中 `HeroGroup` 按 `Delete`。<br/>2. 按 `1` 次 `Ctrl+Z`。 | • 删除当帧：`HeroGroup`、`Cloak`、`Armor` 整树同时消失，零悬空孤儿精灵残留。<br/>• `1× Ctrl+Z` 当帧：先序重建并重连整棵子树与组件字段。 | 删除当帧 `world.quads == 2` 且 `undo_len` 仅 `+1`；`1× Ctrl+Z` 后 `quads == 4`，6 个采样点与 `S1` 初态 `max_abs_diff == 0`。 |

#### 维度二：多层嵌套封装与 `sort_at_root` 根级逃逸（`WT-02`）

| 步骤 | 夹具与前置态 | 走查执行操作 | 三面板预期视觉反馈 | 像素、事务与状态必过判据 |
| :--- | :--- | :--- | :--- | :--- |
| **`WT-02A`**<br/>多层局部嵌套 | `S2_NestedLocal`（`HeroGroup(Gp:0, Y=+0.5)` 含 `WeaponGroup(Gp:1, root=false)`） | 1. 打开 `S2_NestedLocal`。<br/>2. 在 Scene 单击 `Gem` 选中叶子，原地二次单击（或按 `Alt+ArrowUp`）上溯选中 `WeaponGroup`。 | • Inspector：`WeaponGroup` 摘要卡显示岩板蓝 `Scoped in 'HeroGroup'`；`Gem` 顶部显示岩板蓝 `SgRendererScopeBanner`。<br/>• Hierarchy：外层薄荷青轨旁并列岩板蓝子轨，微章显示 `·Gameplay:1`。<br/>• Scene：绘制岩板蓝虚线框 `⧉ ·WeaponGroup · Gameplay:1 (in HeroGroup)`，组内 `#1 Hilt -> #2 Gem (Order)`，但被同父 `FrontHand(order=2)` 与根级 `ExtSiblingGuard` 覆盖。 | `P_step1=[255,0,0]`、`P_step2=[255,255,0]`、**`P_center=[0,255,0]`**（绿手盖黄宝石）、**`P_root_escape=[255,255,255]`**（白块盖组）；`world: { quads: 5, batches: 1 }`。 |
| **`WT-02B`**<br/>根级逃逸切换 | `S2_NestedLocal` $\leftrightarrow$ `S2_NestedRootEscape` | 1. 选中 `WeaponGroup`，勾选 `Sort At Root = true`。<br/>2. 观察三面板同步切换，拖动 `HeroGroup` Y 轴验证变换继承后按 `Ctrl+Z`。 | • Inspector：角色胶囊切为暖金 `Sort At Root · Escaped`。<br/>• Hierarchy：微章切为暖金 `^Gameplay:1`，行首出现 `6×6` 暖金锚点截断外层薄荷青轨并引出暖金新根轨（在后续 `FrontHand` 行外轨恢复）。<br/>• Scene：**当帧**切为暖金长虚线＋四角护角框，黄宝石跃升盖过绿手与外部白块，且保留父 `+0.5` 世界 Y 位移。 | **`P_center=[255,255,0]`**（绿翻黄）、**`P_root_escape=[255,255,0]`**（白翻黄且保持 `Y=+0.75`）；与 Player `S2_NestedRootEscape` 双分辨率整图 `max_abs_diff == 0`。 |

#### 维度三：重挂（进组／出组／跨组）保持世界位姿与环路阻断（`WT-03`）

| 步骤 | 夹具与前置态 | 走查执行操作 | 三面板预期视觉反馈 | 像素、事务与状态必过判据 |
| :--- | :--- | :--- | :--- | :--- |
| **`WT-03A`**<br/>进组与出组保位姿 | `S5_ReparentTieBreak`（`5-0 -> 5-1`） | 1. 初态 `5-0`：根散图 `LooseRaw(青, Gp:1)` 在世界 `(0,0)`，`HeroGroup(Bg:0, X=+1.0)` 含同分 `TwinA(红)` / `TwinB(绿)`。<br/>2. 在 Hierarchy 将 `LooseRaw` 拖入 `HeroGroup` 中部 `50%` 包裹区松手。<br/>3. 执行 `Ctrl+Z -> Ctrl+Y`，再拖至 `HierSceneRoot` 验证出组。 | • 拖拽悬停时：`HierDragOverlay` 绘制蓝色包裹框与气泡 `"Move into HeroGroup (Background:0)"`。<br/>• 松手当帧（`5-1`）：`LooseRaw.LocalTransform` 自动换算为 `(-1, 0, 0)`，Scene 中青色精灵**零像素位移跳动**，当帧沉入绿／红之下；组虚线框自动扩展包络 `LooseRaw`。<br/>• `1× Ctrl+Z`：当帧回根级 `(0,0,0)` 并浮回顶层。 | `5-0` `P_center=[0,255,255]` $\to$ `5-1` **当帧 `P_center=[0,255,0]`（青翻绿）**，世界坐标误差 `<= 1e-6`，`undo_len + 1`；`Ctrl+Z` 单步复原父节点、兄弟序与局部变换。 |
| **`WT-03B`**<br/>跨组与防环拦截 | `S5_ReparentTieBreak` | 1. 将 `TwinA` 跨组拖入 `MidA` 后按 `Ctrl+Z`。<br/>2. 将 `HeroGroup` 拖向自身或子节点 `TwinA`（含上／中／下三区）。 | • 跨组拖入当帧位姿不变，新旧两组包围盒与微章同步刷新。<br/>• 环路悬停时：切换禁止光标、目标行描红框 `pk::ERR`、气泡报错 `"⊗ Invalid Parent..."`；松手不产生任何事务。 | 后端 `dry_run / apply` 一致拒绝 `TxError::InvalidParent`，`undo_len + 0`，`redo_stack` 与 `scene_dirty` 零改动。 |

#### 维度四：禁用穿透与实体失活严格区分（`WT-04`）

| 步骤 | 夹具与前置态 | 走查执行操作 | 三面板预期视觉反馈 | 像素、事务与状态必过判据 |
| :--- | :--- | :--- | :--- | :--- |
| **`WT-04A`**<br/>`enabled=false` 穿透 | `S1_CrossLayer` $\to$ `S4_DisabledGroup`（及表 `T3-B`） | 1. 选中 `HeroGroup`，取消勾选 `Chk_SortingGroupEnabled`。<br/>2. 选中子精灵 `Cloak` 检查横条；对内层 `sort_at_root=true` 子组同样取消勾选 `Enabled`。 | • Inspector：组卡显示 `Disabled (Pass-through)`；`Cloak` 顶部显示琥珀横条 `Group Pass-through: 'HeroGroup' is Disabled`。<br/>• Hierarchy：`HeroGroup / Cloak / Armor` **行标题保持 100% 亮白不变暗**，微章呈镂空灰框＋`1.0 px` 贯穿删除线 `::strike`，导引线呈 3 段虚线（若有外层有效组则外层实线直接贯穿并忽略 `sort_at_root`）。<br/>• Scene：**子精灵保持可见**，组框变为暗灰四角开口点框，遮挡当帧穿透翻转。 | 当帧 **`P_step1=[0,0,255]`**（红翻蓝）、**`P_center=P_step3=[0,255,0]`**（黄翻绿）、`world: { quads: 4, batches: 1 }`；与 Player `S4_DisabledGroup` 双分辨率整图 `max_abs_diff == 0`。 |
| **`WT-04B`**<br/>`SceneActive(false)` 失活对比 | `S1_CrossLayer` 或 `S2_NestedRootEscape` | 1. 恢复 `SortingGroup.enabled = true`。<br/>2. 按 `Alt+Shift+A`（或顶栏复选框）置 `HeroGroup` 为 `SceneActive(false)`。 | • Hierarchy：整棵子树文字与图标全部变暗为 `pk::MUTED / DIM`。<br/>• Scene：整棵子树（即使内层含 `sort_at_root = true`）从画面彻底消失，不绘组包围盒。 | `S1` 下 `world.quads` 当帧由 `4` 降至 `2`，与 `WT-04A` 禁用穿透严格区分。 |

#### 维度五：六级同序决胜辨识、兄弟调序翻转与父自身分块（`WT-05`）

| 步骤 | 夹具与前置态 | 走查执行操作 | 三面板预期视觉反馈 | 像素、事务与状态必过判据 |
| :--- | :--- | :--- | :--- | :--- |
| **`WT-05A`**<br/>同分精灵与同分容器组调序 | `S5_ReparentTieBreak`（`5-1 -> 5-2`） | 1. 在 `5-1` 下选中 `TwinB`：观察 Hierarchy 同分桶显影与 Scene 右下叠放胶囊。<br/>2. 在 Hierarchy 按 `Alt+ArrowUp`（或拖至上 `25%` 缝隙）将 `TwinB` 调至 `TwinA` 上方，再将纯容器组 `MidB` 调至 `MidA` 上方。 | • 调序前：Hierarchy 同桶亮起 `TwinA [#1/2 ↓]`、`TwinB [#2/2 ↑]`（及 `MidA [#1/2 ↓]`、`MidB [#2/2 ↑]`）；Scene 叠放胶囊标琥珀 `Hierarchy #h` 决胜标签；拖拽悬停显示 `"Reorder above TwinA (Under TwinA)"`。<br/>• 调序当帧（`5-2`）：上下名次与视口覆盖像素同步当帧翻转。 | **当帧 `P_center=[255,0,0]`（绿翻红）** 且 **`P_group_tie=[0,0,255]`（黄翻蓝）**；`ParentEntity` 与 `LocalTransform` 逐位零变化，`1× Ctrl+Z` 精确翻转还原。 |
| **`WT-05B`**<br/>父自挂分块与同实体三组件 | 表 `T4` `PanelGroup` 与表 `T5-L3..L6` | 1. 检视 `PanelGroup`（父自身 `Sliced` 9 块 `Default:0` + 子 `Icon` `Default:0` + 子 `Ribbon` `Tiled` 4 块），将父 `Order` 改为 `5`。<br/>2. 检视同实体 `Tilemap + Sprite + Particle2D` 及 `z=-0.0001` vs `z=-0.00004`。 | • `Order=0` 时父 `h` 更小确定性垫底（胶囊 `#1 PanelGroup (Self)`）；改 `5` 后当帧翻至顶层（标签 `Order`）。<br/>• 同实体三组件依次标 `Kind: Map -> Spr -> Ptc`；`±0.00004` 同入 `z_q=0` 桶标 `Hierarchy #h`，`-0.0001` 标 `Z`。 | `Frame Debugger` 中 `Sliced` 9 块（`0..9`）与 `Tiled` 4 块连续提交零穿插。 |

#### 维度六：图层变更联动光照、未知层修复、拖拽合并、交错合批与窄栏／归档回归（`WT-06` & `WT-07`）

| 步骤 | 夹具与前置态 | 走查执行操作 | 三面板预期视觉反馈 | 像素、事务与状态必过判据 |
| :--- | :--- | :--- | :--- | :--- |
| **`WT-06A`**<br/>图层变更、光照联动与未知层修复 | `S1_CrossLayer`（配仅照亮 `Gameplay` 的 `PointLight2D`）及 `"UnknownFoo"` 副本 | 1. 开启 `[☀ 2D Light: ON]`，将 `HeroGroup` 的 `Sorting Layer` 由 `"Gameplay"` 切为 `"Foreground"` 后按 `Ctrl+Z`。<br/>2. 打开含 `"UnknownFoo"` 的场景，检查告警卡并点击 `Use 'Default' Layer`，再按 `Ctrl+Z`。 | • 切 `"Foreground"` 当帧：整棵 `HeroGroup` 子树同步失去光照变暗，子精灵 `Light Mode` 行提示根组层 `0 light`；`Ctrl+Z` 当帧整树恢复受光。<br/>• 打开 `"UnknownFoo"`：文件未标脏（`scene_dirty == false`），拾取框与叠放胶囊显琥珀告警，点修复钮提交 `1` 笔事务收起告警卡，`Ctrl+Z` 恢复原字符串 `"UnknownFoo"`。 | 受光层秩恒等于 `order.root_layer_rank()` 且 `batches == 1`；空串或 `>64` 字节层名被 `InvalidSortingGroupLayer` 拦截。 |
| **`WT-06B`**<br/>Scrub 合并与 `Esc` 中断 | `S1_CrossLayer`（选中 `HeroGroup`） | 1. 按住 `SortingGroupOrderScrub` 连续滑过 `0 -> 15` 松手，按 `1` 次 `Ctrl+Z`。<br/>2. 再次按住拖至 `20`，未松手按 `Esc`（并复测途中按 `Ctrl+P` 进 Play）。 | • 滑动途中每帧实时刷新遮挡；松手后 `1× Ctrl+Z` 从 `15` 一步跳回 `0`。<br/>• 途中按 `Esc` 或进 Play：当帧弹回 `0`，标题栏无脏标 `*`。 | 连续滑动松手 `undo_len` 仅 `+1`；`Esc` 中断 `undo_len + 0`、`scene_dirty` 与 `redo_stack` 保持原样。 |
| **`WT-06C`**<br/>散图×图集交错与 `WorldStream` | `S3_InterleaveSprites` (3A) & `S3_WorldStreamTilemap` (3B) | 1. 烘焙后按 `Ctrl+8` 冻结 `S3_InterleaveSprites`；在临时副本删 `.mcook` 页触发 `SourceFallback` 复测。<br/>2. 检查 `S3_WorldStreamTilemap` 并改组 `Order`。 | • `3A` 两轮左树均仅 **`1` 条 `Draw (i:0..5)`**，右栏 `Quad Sources` 精确指向 5 个叶子实体（附 `(via Squad...)`）。<br/>• `3B` 精确呈现 `Sprite -> TileBlock -> Sprite` 共 `3` 条 `Draw`。 | `3A` 两轮整图 `max_abs_diff == 0`、`batches == 1`（跨页子项 `batches == 3`）；`3B` `P_tm_L=[0,255,255]`、`P_tm_M=[255,255,255]`、`P_tm_C=[255,0,0]`，稳态及改组序后 **`tilemap.uploaded_chunks == 0`**。 |
| **`WT-06D`**<br/>`Play/Stop` 容错与句柄重绑 | `S6_PlayStop` | 1. 干净态 `Play` 运行 1 帧（健康槽设 `order=5`，故障槽设 `enabled=false` 后抛异常）$\to$ `Stop`。<br/>2. 编辑态改 `order=3` 后 `Play -> Stop -> Ctrl+Z`。 | • Play 第 1 帧：故障槽标 `Faulted` 且其 `enabled=false` 整批丢弃，健康槽生效盖过黄块。<br/>• `Stop` 当帧还原编辑画面，第二轮 `Ctrl+Z` 精准撤销重绑后的 `HeroGroup`。 | Play 帧 `P_step1=[255,0,0]`、`P_center=[0,255,0]`；首轮 `Stop` `scene_dirty == false`；次轮 `Stop -> Undo` 还原 `order == 0`。 |
| **`WT-07`**<br/>历史归档与三端窄栏走查 | `S7` 历史样本 + `S2` 三层嵌套场景 | 1. 只读打开 `v2..=v{N}` RON、`MSCENE03..{N}` 二进制样本及既有 2D/Canvas 生产夹具。<br/>2. 将 Inspector 压至 `220 px`、Hierarchy 压至 `160 px`、Scene 压至 `< 480 px` 检视三层嵌套组。 | • 旧场景无告警、无脏标、Canvas 布局点击零变化。<br/>• 三面板窄栏下：`overflow_x == 0`，Hierarchy 微章降为 `[⧉]` 且名称净宽 `>= 70 px`，Scene 胶囊自动折叠为单行 `SortingStackPill` 并支持悬停展开 Tooltip。 | 旧场景 `max_abs_diff == 0`、`scene_dirty == false`；窄栏全部交互控件触控高 `>= 22~24 px`，零文字重叠与零越界裁切。 |

---

## 6. 批次验证与产物自清理口径

下游程序实现合入后，统一按 [sprite-sorting-group.md](sprite-sorting-group.md) §5.3 的后台验证命令在 `tmp/docs-artifacts/testing-batches/sprite-sorting-group/` 下执行 `python scripts/check-arch.py`、`npm run check:asset-meta`、按包单测、`me-editor --nographics --verify-sprite-sorting-group` 与 `me-player` 双分辨率抓图比对；验证结束后严禁将任何截图或 JSON 写入 `docs/`，且不得在 `tmp/` 留存临时编译 `target/` 或 `.pdb` 符号缓存。
