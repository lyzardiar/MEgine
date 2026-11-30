# 2D 物理材质创建、绑定与三态有效值反馈界面规范（`PhysicsMaterial2D` UE）

- **文档路径**：`docs/designs/physics-material-2d-ue.md`
- **关联任务**：`task_afbaea12`（前置界面 UE 设计与实现后走查基准）
- **权威系统规格**：[physics-material-2d.md](physics-material-2d.md)（提交 `d7321f6`，`task_98883780`）
- **关联界面与架构基线**：[physics-2d.md](physics-2d.md) · [physics-2d-joints-ue.md](physics-2d-joints-ue.md) · [unity-editor-alignment.md](unity-editor-alignment.md) · `scripts/check-arch.py` · `scripts/check-frost-asset-meta.py`
- **源码衔接锚点**：[physics_2d.rs](../../crates/me-editor/src/physics_2d.rs) · [form.rs](../../crates/me-editor/src/physics_2d/form.rs) · [inspector_panel.rs](../../crates/me-editor/src/inspector_panel.rs) · [inspector_components.rs](../../crates/me-editor/src/inspector_components.rs) · [context_menus.rs](../../crates/me-editor/src/context_menus.rs) · [menus.rs](../../crates/me-editor/src/menus.rs) · [theme_ext.rs](../../crates/me-editor/src/theme_ext.rs)
- **写作准则**：ASD-STE100（主动语态、单一职责短句、术语一致、零歧义）

---

## 0. 设计目标与核心交互红线

本规范基于 `d7321f6` 的 [physics-material-2d.md](physics-material-2d.md)，定义共享 2D 物理材质资产（`*.pmat2d.ron`）的创建与检视器编辑，以及 `Collider2D` 与 `TilemapCollider2D` 两类碰撞体的材质绑定、重绑、解绑、三级有效表面来源展示与异常回退恢复体验。

全篇强制执行以下六条界面与数据不变量：

1. **三态反馈零歧义（L1／L2／L3）**：碰撞体 `Surface` 区域必须明确区分 **L1 未绑定（内联生效）**、**L2 共享材质生效**、**L3 绑定失效并安全回退内联** 三种状态，同时展示当前送入 `rapier2d 0.36.1` 的**有效摩擦系数 $\mu$、有效恢复系数 $e$、两项合成规则及生效来源**。
2. **原内联参数零破坏保留**：绑定或切换共享材质仅切换运行期有效表面来源，**严禁修改、覆盖或清零组件自身存储的内联 `friction` 与 `restitution` 字段**；点击 `[×]` 解绑或撤销绑定后，原内联浮点值按位（`f32::to_bits()`）无损恢复并重新开放编辑。
3. **默认值双轨隔离**：新建 `*.pmat2d.ron` 固定采用 `friction = 0.4, restitution = 0.0, friction_combine = Average, restitution_combine = Average`；未绑定的 `Collider2D` 保持内联默认 `(0.5, 0.1)`，未绑定的 `TilemapCollider2D` 保持内联默认 `(0.5, 0.0)`。
4. **双撤销域严格隔离**：在实体 Inspector 绑定、重绑或解绑碰撞体材质写入场景 `TransactionLog`（单笔 `TransactionBatch`，置 `scene_dirty = true`）；在 Project 资产检视器编辑 `*.pmat2d.ron` 写入按 `AssetGuid` 隔离的本地 64 步草稿撤销栈并通过 `atomic_ron` 落盘，**严禁污染场景 `TransactionLog` 或修改 `scene_dirty`**。
5. **非破坏失效保护（三不破坏）**：当绑定的 `.pmat2d.ron` 缺失、损坏、超版本或存在重复 GUID 时，Inspector 保留组件原 `Some(guid)` 与场景侧车路径提示、不阻塞场景打开、不禁用碰撞体几何，有效表面回退至组件净化后的内联值（严禁回退硬编码 `0.0`）；磁盘文件补回或修复后自动原地恢复 **L2**。
6. **自绘 UI 命中与单文件行数预算**：所有按钮、拾取槽、胶囊徽章内部的装饰子节点命名必须包含 `"::"` 以确保点击冒泡至父控件；所有 `1 px ~ 2 px` 分隔线与状态条显式设置 `corner_radius: 0.0`；全部新增编辑器源码单文件严格控制在 `<= 380` 行（总门禁 `<= 600` 行）。

---

## 1. 模块切分、创建入口与文件配对交互

### 1.1 `me-editor` 模块切分与 `scripts/check-arch.py` 预算

鉴于 `crates/me-editor/src/physics_2d.rs`（`522` 行）与 `asset_import.rs`（`924` 行）已接近或超过软上限，严禁向上述大文件直接堆叠表单或资产编辑器逻辑，统一按以下边界拆分：

| 模块路径 | 行数上限 | 核心职责边界 |
| :--- | :---: | :--- |
| `crates/me-editor/src/physics_material_2d_ui.rs` | `<= 380` 行 | 渲染 `.pmat2d.ron` 资产检视器（含接触合成预览计算器、场景引用计数与损坏诊断卡）、`Collider 2D` 与 `Tilemap Collider 2D` 共用的 `SurfaceMaterialBlock` 三态反馈区，以及可搜索 `PhysicsMaterialPickerPopup` 弹层。 |
| `crates/me-editor/src/physics_material_2d_actions.rs` | `<= 380` 行 | 处理 `AssetCreate_PhysicsMaterial2D` 成对创建、按 `AssetGuid` 隔离的 64 步资产撤销栈、滑轨拖拽预览与 `atomic_ron` 提交、碰撞体材质槽拾取／Project 拖放／清除／定位命令，以及 `Play / Stop` 只读门控。 |
| `crates/me-editor/src/physics_2d/form.rs`（轻量挂接） | 总行 `<= 340` 行 | 将 `Collider 2D` 的 `P2FoldSurface` 委托至 `SurfaceMaterialBlock`，并补齐 `Tilemap Collider 2D`（`P2FoldTilemapCollider`）的折叠头、几何模式、掩码及共用 `SurfaceMaterialBlock` 挂载点。 |
| `crates/me-editor/src/headless_canvas/physics_material.rs` | `<= 380` 行 | 承载 `--nographics --verify-physics-material-2d <tmp_out>` 下的创建编辑、两类碰撞体三态往返、缺失／损坏恢复、`200 px` 窄栏几何与 `SlopeSlidingLab` / `BounceCombineLab` 固定步对账。 |

### 1.2 共享材质与瓦片碰撞体创建挂载入口

| 入口位置 | 菜单路径与文案 | 固定 Action ID | 启用条件与执行行为 |
| :--- | :--- | :--- | :--- |
| 顶栏菜单／Project 右键菜单／Project `+` 按钮 | `Assets > Create > 2D > Physics Material 2D`<br/>`Create > 2D > Physics Material 2D` | `AssetCreate_PhysicsMaterial2D` | • **Play 态禁用**：`state.is_playing == true` 时置灰，右侧提示 `"Read-only while playing"`。<br/>• **目标目录**：若 `state.current_dir` 位于 `state.assets_root` 内且为有效目录则写入该目录，否则写入 `state.assets_root`。<br/>• **自动消歧命名**：默认主干名 `"New Physics Material 2D"`；若同名 `.pmat2d.ron` 或 `.meta` 已存在，递增生成 `"New Physics Material 2D 1"`、`"New Physics Material 2D 2"`……<br/>• **原子成对落盘**：调用 `publish_pair` 先写 `.pmat2d.ron.meta`（`schema_version: 2, importer: PhysicsMaterial2D`），后写 `.pmat2d.ron`（`schema_version: 1, friction: 0.4, restitution: 0.0, friction_combine: Average, restitution_combine: Average`），刷新 `asset_index` 与 `PhysicsMaterial2DRegistry`，自动选中新资产并在 Inspector 展示；**`scene_dirty` 保持不变，场景 `TransactionLog` 记 `0` 笔**。 |
| 材质拾取弹层快捷创建 | `PhysicsMaterialPickerPopup` 顶部 `[+ New Material…]` | `P2MatPickerCreateBtn` | Edit 态可用；在当前资源目录原子创建默认 `.pmat2d.ron` + `.meta` 后关闭弹层，并以 **`1` 笔场景事务** `"Assign Physics Material 2D"` 立即绑定至当前检视碰撞体。 |
| 组件挂载菜单 | `Component > Physics 2D > Tilemap Collider 2D`<br/>`Add Component > Physics 2D > Tilemap Collider 2D` | `P2AddTilemapCollider` | 仅当选中实体已挂载 `Tilemap` 且未挂载 `TilemapCollider2D` 时启用（缺 `Tilemap` 提示 `"Requires a Tilemap component"`，已存在提示 `"Already added"`）；点击以 **`1` 笔场景事务** `"Add Physics 2D Component"` 插入 `TilemapCollider2D::default()`（内联 `0.5 / 0.0`，`material: None`）。 |

### 1.3 Project 面板图标与类型标识

- `*.pmat2d.ron` 在 Project 列表／网格与资产检视器头部统一使用图标 `ic::SHAPES`，语义主色 `pk::IC_PHYSICS`（`#4FC1A6`）；资产类型标签显示 `"Physics Material 2D"`。
- 当索引扫描检测到某 `.pmat2d.ron` 解析失败（`InvalidAsset` / `UnsupportedVersion`）或发生 `DuplicateGuid` 时，Project 条目角标叠加 `pk::ERR`（`#F04D58`）告警点，悬停状态栏提示具体错误摘要。

---

## 2. Project 资产检视器设计（`*.pmat2d.ron` 共享编辑）

当用户在 Project 面板选中任意 `*.pmat2d.ron`（且未锁定实体 Inspector）时，`inspector_panel::build_inspector` 分派至 `physics_material_2d_ui::build_asset_inspector`（根节点 `PMat2DAssetInspector`）。

### 2.1 正常态面板布局与字段契约

```text
┌─ PMat2DAssetInspector ──────────────────────────────────────────────────────┐
│ [❖] IceZero.pmat2d.ron                                    [Copy GUID] [📂]  │
│ Path: assets/physics-material-2d/Materials/IceZero.pmat2d.ron               │
│ GUID: 45fb4d9e-e03b-54b8-8337-de99776a8e40 · Physics Material 2D (v1)       │
├─────────────────────────────────────────────────────────────────────────────┤
│ [Undo (Ctrl+Z)] [Redo (Ctrl+Y)]              [Reset Defaults (0.4 / 0.0)]   │
│ ▾ Surface Properties (PMat2DFoldSurface)                                    │
│   Display Name          [ IceZero                                        ]  │
│   Friction              [━━━━━━━○──────────────]  [ 0.00                 ]  │
│   Bounciness            [○─────────────────────]  [ 0.00                 ]  │
│   Friction Combine      [ Minimum  · Prio 1 · min(A, B)                ▾ ]  │
│   Bounciness Combine    [ Average  · Prio 0 · 0.5 × (A + B)            ▾ ]  │
├─────────────────────────────────────────────────────────────────────────────┤
│ ▾ Contact Combine Preview (Read-only Calculator)                            │
│   Counterparty          [ Unbound Collider (μ=0.50, e=0.10, Avg/Avg)   ▾ ]  │
│   Effective Friction    Minimum (1 > 0) wins  →  μ_eff = 0.000              │
│   Effective Bounciness  Average (0 = 0) wins  →  e_eff = 0.050              │
├─────────────────────────────────────────────────────────────────────────────┤
│ ▾ Scene Usage (Active Scene)                                                │
│   Used by 2 Collider 2D · 0 Tilemap Collider 2D in 'SlopeSlidingLab'        │
│   [🎯 Ramp_S1 (#11)]  [🎯 Ramp_S3 (#31)]                                    │
└─────────────────────────────────────────────────────────────────────────────┘
```

### 2.2 资产检视器控件 ID、合法域与提交规则表

| 控件功能 | 固定控件 ID | 合法值域与默认值 | 交互反馈、钳制与落盘契约 |
| :--- | :--- | :--- | :--- |
| 头部操作 | `PMat2DCopyGuidBtn`<br/>`AssetRevealBtn` | 只读元数据 | 复制标准 UUID 十六进制字符串至剪贴板／在资源管理器定位文件；`0` 撤销记录。 |
| 资产撤销栏 | `PMat2DUndoBtn`<br/>`PMat2DRedoBtn`<br/>`PMat2DResetDefaultsBtn` | 64 步本地环形栈（按 `AssetGuid` 隔离） | • `Undo / Redo` 仅消费当前 `AssetGuid` 的本地草稿历史并通过 `atomic_ron` 重写 `.pmat2d.ron`，递增 `Registry.revision`。<br/>• `Reset Defaults` 将四元组重置为 `(0.4, 0.0, Average, Average)` 并入栈 `1` 步。<br/>• 全程 `scene_dirty` 与场景 `TransactionLog` 零变化。 |
| 显示名称 | `PMat2DNameInput` | 可选字符串（默认文件主干名） | 过滤控制字符；提交为空串时序列化省略 `name` 字段，运行态自动回退取文件主干名。 |
| 摩擦系数 | `PMat2DFrictionSlider`<br/>`CanvasEdit_PMat2D_Friction` | **`[0.0, 100.0]`**<br/>新建默认 **`0.4`** | • **软滑轨 + 全量数值框**：滑轨覆盖常用区间 `[0.00, 2.00]`（若当前值 `> 2.0`，未拖动滑轨绝不截断原高摩擦值）；右侧数值框接受完整 `[0.0, 100.0]`。<br/>• **正零与钳制**：`-0.0` 归一为 `+0.0`；数值框输入 `< 0.0` 或 `> 100.0` 按 `Enter` 钳制至 `[0.0, 100.0]` 并在状态栏提示 `"Clamped Friction to [0.0, 100.0]"`；输入非有限文本（如 `"abc"`、`"NaN"`）描 `pk::ERR` 红框拒绝写入，`Escape` 回滚原值。 |
| 恢复系数（弹性） | `PMat2DBouncinessSlider`<br/>`CanvasEdit_PMat2D_Restitution` | **`[0.0, 1.0]`**<br/>新建默认 **`0.0`** | 滑轨与数值框同域 `[0.0, 1.0]`；`-0.0` 归一为 `+0.0`；越界输入钳制至 `[0.0, 1.0]`；非有限文本描 `pk::ERR` 红框拦截。 |
| 摩擦／弹性合成规则 | `PMat2DFrictionCombinePick`<br/>`PMat2DRestitutionCombinePick` | `Average (0)` [默认]<br/>`Minimum (1)`<br/>`Multiply (2)`<br/>`Maximum (3)` | 下拉菜单固定按优先级升序列出四档，每项附带优先级序号与算式提示（如 `"Maximum · Prio 3 · max(A, B)"`），选择后立即提交 `1` 步资产修改。 |
| 接触合成只读预览器 | `PMat2DCounterpartyPick`<br/>`PMat2DPreviewResult` | 纯 UI 预览（不落盘） | 内置 5 组标准对端参考面：`Unbound Collider (0.5, 0.1, Avg)`、`Unbound Tilemap (0.5, 0.0, Avg)`、`IceZero (0.0, 0.0, Min/Avg)`、`DeadClay (0.6, 0.0, Avg/Mul)`、`SuperBounce (0.4, 1.0, Avg/Max)`。实时按 $R_{\text{eff}} = \max(R_A, R_B)$ 显示胜出规则与精确 $(\mu_{\text{eff}}, e_{\text{eff}})$。 |
| 场景引用定位 | `PMat2DSelectRef_<bits>` | 扫描当前 ECS `World` | 列出当前打开场景中绑定该 `AssetGuid` 的全部 `Collider2D` 与 `TilemapCollider2D` 实体胶囊；点击选中对应实体并聚焦实体 Inspector（`0` 事务）。 |

### 2.3 滑轨连续拖拽、取消回滚与实时热同步规则

1. **拖拽预览与单步落盘**：按住 `PMat2DFrictionSlider` 或 `PMat2DBouncinessSlider` 拖动期间，实时更新内存预览与 `PhysicsMaterial2DRegistry`（使 `Scene 2D` / 编辑态预览实时同步），但**不重复写盘、不逐帧入栈撤销记录**；`PointerUp` 松手时将完整拖拽合并为 **`1` 步本地资产撤销记录**，调用 `atomic_ron` 原子落盘（保持配对 `.meta` 的 `AssetGuid` 恒定不变），递增 `Registry.revision`，触发引用碰撞体原位 `Surface::apply` 与活动接触睡眠刚体唤醒。
2. **中途取消回滚**：拖动未松手期间按下 `Escape`、发生窗口失焦（`handle_window_focus_lost`）、切换选中资产或点击 `Play` 进入运行态时，立即丢弃草稿回滚至按下前初值，**产生 `0` 次磁盘写入与 `0` 条撤销记录**。
3. **`Play` 模式只读锁**：`state.is_playing == true` 时顶部展示 `PMat2DPlayReadonly`（`pk::PINK` `#F0507A`）：`"Asset editing is disabled in Play Mode · runtime overrides revert on Stop"`，全部滑轨、数值框、下拉与重置按钮切换为 `::readonly` 禁用态。

### 2.4 损坏、越界与超版本资产诊断恢复卡（`PMat2DBrokenAssetCard`）

当外部编辑器将磁盘 `.pmat2d.ron` 改坏或写入越界值时，资产检视器不显示空白或崩溃，而是渲染诊断恢复卡：

| 故障分类 | 顶部横幅色与标题 | 展示内容与安全边界 | 恢复动作按钮 |
| :--- | :--- | :--- | :--- |
| **`InvalidAsset`**（RON 语法错误、未知字段、`NaN/Inf`、`friction ∉ [0,100]` 或 `restitution ∉ [0,1]`） | `pk::ERR` `#F04D58`<br/>`"✖ Invalid Physics Material 2D"` | 显示具体解析或越界行号错误 + 最多 14 行 `FontKind::Mono` 原始文本预览；说明 `"Scene colliders safely fell back to L3 inline values"`。 | **`[Reset & Repair File]` (`PMat2DRepairAssetBtn`)**：将文件原子重写为合法默认（若能解析出有限数值则钳制保留合法分量，否则写默认 `0.4 / 0.0 / Avg / Avg`），保留原 `.meta` `AssetGuid` 不变，触发全局 **L3 $\to$ L2** 自动恢复。 |
| **`UnsupportedVersion`**（`schema_version != 1`） | `pk::WARN` `#F5A524`<br/>`"⚠ Unsupported Schema Version (v<N>)"` | 显示版本号提示与只读原文预览；**严禁提供覆盖写回按钮**，防止旧版编辑器静默抹除新版引擎资产字段。 | 仅提供 `[Show in Explorer]`（`AssetRevealBtn`）。 |
| **`DuplicateGuid`**（多个 `.meta` 共享同一 `AssetGuid`） | `pk::ERR` `#F04D58`<br/>`"✖ Duplicate Asset GUID Conflict"` | 列出全部冲突的相对路径清单，说明运行态已按 **P2** 拒绝盲猜并转入 **L3** 回退。 | 提供各冲突文件 `[Locate Conflict #k]` 跳转与外部清理刷新 `[Refresh Database]`（`AssetRefreshBtn`）。 |

---

## 3. `Collider 2D` 与 `Tilemap Collider 2D` 三态绑定与有效值反馈设计

### 3.1 两类碰撞体面板挂载结构

`Collider 2D`（`P2FoldCollider`）与 `Tilemap Collider 2D`（`P2FoldTilemapCollider`）在各自的 `Surface` 子分组内共用同一套 `SurfaceMaterialBlock` 组件（仅前缀命名空间分别为 `P2Collider*` 与 `P2Tilemap*`，以及 `Density` 行策略不同）：

- **`Collider 2D` 的 `P2FoldSurface`（默认展开）**：
  1. `Material` 拾取槽行（`P2ColliderMatPick` + 条件显示的 `P2ColliderMatLocate` / `P2ColliderMatClear`）
  2. **有效表面与来源反馈卡**（`P2ColliderEffCard`：展示当前状态 `L1 / L2 / L3`、有效来源、有效 $\mu$ 与合成规则、有效 $e$ 与合成规则）
  3. `Friction` 行（**L1** 为可编辑 `CanvasEdit_P2_Friction_0`；**L2 / L3** 为灰显只读 `P2Readonly::P2_Friction_0`）
  4. `Bounciness` 行（**L1** 为可编辑 `CanvasEdit_P2_Restitution_0`；**L2 / L3** 为灰显只读 `P2Readonly::P2_Restitution_0`）
  5. **原内联参数保留提示行**（`P2ColliderPreservedInline`，仅在 **L2** 显示组件已保存的内联原值）
  6. `Density` 行（`CanvasEdit_P2_Density_0`，当挂载启用的 `Dynamic` `RigidBody2D` 时在 **L1 / L2 / L3 全态始终独立可编辑**，不受共享材质锁定）
- **`Tilemap Collider 2D`（`P2FoldTilemapCollider`）完整面板与 `P2FoldTilemapSurface`**：
  - 面板头部：`component_header_checkable`（折叠 ID `P2FoldTilemapCollider`，启用复选框 `P2TilemapColliderEnabled`，右上角菜单 `P2TilemapColliderMenu` $\to$ `P2RemoveTilemapCollider`）。
  - 几何与掩码区：`Geometry Mode` 下拉（`P2TilemapGeoMode`：`Merged Rects` / `Outline Polylines`）、`Offset`（`CanvasEdit_P2_TilemapOffset_0/1`）、`Is Trigger`（`P2TilemapTrigger`）、`Collision Mask`（`P2TilemapMask`），以及只读分块摘要 `P2TilemapChunkSummary`（`"Active geometry: <K> chunk(s) from <C> solid cells"`）。
  - `Surface` 子分组（`P2FoldTilemapSurface`，默认展开）：挂载完整 `SurfaceMaterialBlock`（`P2TilemapMatPick`、`P2TilemapMatLocate`、`P2TilemapMatClear`、`P2TilemapEffCard`、`CanvasEdit_P2_TilemapFriction_0` [默认 `0.5`]、`CanvasEdit_P2_TilemapRestitution_0` [默认 `0.0`]、`P2TilemapPreservedInline`），底部固定只读说明行 `P2TilemapDensityNote`：`"Density · 1.0 (Fixed tilemap chunks)"`。

### 3.2 三态（L1／L2／L3）视觉布局与精确文案对照

````carousel
```text
[状态 L1 · 未绑定态（material == None，内联参数直接生效）]
▾ Surface (P2FoldSurface)
  Material            [ ❖ None (Inline Surface)                           ▾ ]
  ┌─ P2ColliderEffCard (border: pk::LINE #2B2B2B, bg: #222222) ─────────────┐
  │ ● Source: Inline Component                                              │
  │ Effective: μ = 0.50 (Average)  ·  e = 0.10 (Average)                    │
  └─────────────────────────────────────────────────────────────────────────┘
  Friction            [ 0.5                                               ]   <-- 可编辑 (pk::HI)
  Bounciness          [ 0.1                                               ]   <-- 可编辑 (pk::HI)
  Density             [ 1.0                                               ]   <-- Dynamic 时可编辑
```
<!-- slide -->
```text
[状态 L2 · 共享材质生效态（material == Some(guid) 且 Resolved）]
▾ Surface (P2FoldSurface)
  Material            [ ❖ SuperBounce                    ▾ ] [Locate] [ × ]
  ┌─ P2ColliderEffCard (border: pk::IC_PHYSICS #4FC1A6, bg: #222222) ───────┐
  │ ● Source: Shared Material · SuperBounce.pmat2d.ron        [Edit Asset]  │
  │ Effective: μ = 0.40 (Average · Prio 0)  ·  e = 1.00 (Maximum · Prio 3)  │
  └─────────────────────────────────────────────────────────────────────────┘
  Friction            [ 0.4  (Shared · Average)                           ]   <-- 灰显只读 (pk::MUTED)
  Bounciness          [ 1.0  (Shared · Maximum)                           ]   <-- 灰显只读 (pk::MUTED)
  Stored inline: μ = 0.73, e = 0.35 (preserved · restored on [×] Clear)       <-- 原内联值可见可核验
  Density             [ 1.0                                               ]   <-- 仍独立可编辑 (pk::HI)
```
<!-- slide -->
```text
[状态 L3 · 绑定失效回退态（Missing / Invalid / Unsupported / DuplicateGuid）]
▾ Surface (P2FoldSurface)
  Material            [ ⚠ Missing (MissingGhost.pmat2d.ron)          ▾ ] [ × ]
  ┌─ P2ColliderEffCard (border: pk::WARN #F5A524 / pk::ERR #F04D58) ────────┐
  │ ⚠ Shared material asset is missing · GUID & path hint preserved         │
  │ ● Source: Fallback to Inline Component (L3 Safe Fallback)               │
  │ Effective: μ = 0.50 (Average)  ·  e = 0.80 (Average)                    │
  │ [Rebind Material…]   [Clear (Use Inline)]                               │
  └─────────────────────────────────────────────────────────────────────────┘
  Friction            [ 0.5  (Inline Fallback)                            ]   <-- 灰显只读展示回退值
  Bounciness          [ 0.8  (Inline Fallback)                            ]   <-- 灰显只读展示回退值
  Density             [ 1.0                                               ]   <-- 仍独立可编辑 (pk::HI)
```
````

### 3.3 三态全字段行为、颜色令牌与数据保护总表

| 维度 | **L1：未绑定态（Inline Surface）** | **L2：共享材质生效态（Shared Material）** | **L3：失效回退态（Fallback to Inline）** |
| :--- | :--- | :--- | :--- |
| **判定条件** | `normalize_material_guid(material) == None` 且 `material_path.is_empty()` | `material == Some(g)` 经 **P1 / P3 / P4** 解析为 `Resolved(mat)` | `material == Some(g)` 命中 **P2**（重复 GUID）或 **P5**（缺失／损坏／超版本） |
| **槽位边框与主色** | `pk::INPUT_BORDER`（`#3A3A3A`），图标 `pk::MUTED`（`#8B8B8B`） | `pk::IC_PHYSICS`（`#4FC1A6`），悬停 `pk::PINK`（`#F0507A`） | `MissingAsset` 用 `pk::WARN`（`#F5A524`）；`Invalid / Unsupported / Duplicate` 用 `pk::ERR`（`#F04D58`） |
| **槽位显示文案** | `"None (Inline Surface)"` | `"<MaterialName>"`（如 `"IceZero"`、`"SuperBounce"`） | `"⚠ Missing (<FileOrGuid>)"` / `"✖ Corrupt (<File>)"` / `"✖ Unsupported v<N> (<File>)"` / `"✖ Duplicate GUID"` |
| **槽位附属按钮** | 隐藏 `[Locate]` 与 `[×]`，保持简洁 | 显示 `[Locate]`（`P2*MatLocate`）与 `[×]`（`P2*MatClear`） | 显示 `[×]`（`P2*MatClear`）；磁盘文件存在时显示 `[Inspect Broken File]`（`P2*MatLocate`） |
| **有效来源标签（`::source`）** | `● Source: Inline Component`（`pk::MUTED`） | `● Source: Shared Material · <Stem>.pmat2d.ron`（`pk::IC_PHYSICS`；`Tilemap` 追加 `· <K> chunk(s)`；**P4** 路径重绑追加 `pk::INFO` 提示 `"Rebound by path · Save Scene to update GUID"`） | `● Source: Fallback to Inline Component (L3 Safe Fallback)`（`pk::WARN` / `pk::ERR`） |
| **有效值读数（`::values`）** | `(sanitize(inline_f), sanitize(inline_e), Average, Average)` | `(mat.friction, mat.restitution, mat.friction_combine, mat.restitution_combine)` | `(sanitize(inline_f), sanitize(inline_e), Average, Average)`（**严禁回退为 `0.0`**） |
| **内联输入框状态** | **可编辑**：`CanvasEdit_P2_[Tilemap]Friction_0`（`[0, 100]`）与 `Restitution_0`（`[0, 1]`） | **灰显只读**：`P2Readonly::*` 显示生效共享值与合成规则；下方 `P2*PreservedInline` 显式列出组件保留的原内联值 | **灰显只读**：`P2Readonly::*` 显示回退生效的内联净化值，防止用户误以为正在修改损坏的共享资产 |
| **原内联值与 GUID 保护** | 直接读写组件 `friction` / `restitution`；`.mscene.ron` 省略 `material` 与路径提示（`0` 新增行） | **组件内存与存档中的内联 `friction` / `restitution` 保持绑定前原比特不变**；点击 `[×]` 立即原样恢复 | **保留 `Some(guid)` 与原始非空 `material_path`**；按 `(Entity, AssetGuid, FaultKind)` 去重仅输出 **`1` 条 `WARN`**；磁盘文件修复后下一同步帧自动切回 **L2** |

> [!NOTE]
> **触发器（`is_sensor == true`）叠加提示规则**：当碰撞体勾选 `Is Trigger` 时，`Material` 槽仍允许绑定、重绑或清除以便预设切换，但 `P2*EffCard` 下方追加次级说明 `"Sensor mode active · contact friction and bounciness do not generate impulses while Is Trigger is checked"`（`pk::MUTED`），有效值文本降为 `pk::MUTED`。

### 3.4 拾取弹层（`PhysicsMaterialPickerPopup`）与 Project 拖放交互

1. **点击拾取弹层（`P2ColliderMatPick` / `P2TilemapMatPick`）**：
   - 弹层根节点 `P2MatPickerPopup`（宽 `280 px`，最大高 `300 px`，`fill_color: pk::POPOVER` `#252526`）：
     - 顶部第 1 行：搜索框 `P2MatPickerSearch`（占位符 `"Search Physics Material 2D…"`, 打开即聚焦，支持大小写不敏感匹配材质显示名、文件名与相对路径）+ 快捷新建按钮 `P2MatPickerCreateBtn`（`"+ New"`）。
     - 固定首项：`P2MatPick_None`（文案 `"None (Inline Surface)"`，右侧提示 `"Restore inline μ / e"`），当前为 **L1** 时高亮选中。
     - 资产列表项：`P2MatPick_<guid_hex>`，每行左侧显示材质名与相对目录，右侧以等宽胶囊显示参数摘要 `"μ=0.00 Min · e=0.00 Avg"`（若该资产损坏则描 `pk::ERR` 徽章 `"Invalid"` 并置灰禁止新绑）。
   - 键盘支持：`ArrowUp / ArrowDown` 移动高亮，`Enter` 确认绑定并关闭弹层，`Escape` 关闭弹层且 `0` 事务。
2. **Project 面板拖拽直绑**：
   - 用户从 Project 面板按住任意资产条目 `ProjItem_<index>` 拖向实体 Inspector 的 `P2ColliderMatPick` 或 `P2TilemapMatPick`（可配合 `🔒 Lock Inspector` 使用）：
     - **合法 `.pmat2d.ron`（状态为 `Resolved`）**：悬停槽位描 `2 px` 翠绿框 `SOLID`（`#57E389`），状态栏提示 `"Drop to assign Physics Material 2D '<Name>'"`；松手生成 **`1` 笔 `TransactionBatch`**（`"Assign Physics Material 2D"`）。
     - **非法资产类型（如 `.png`、3D `.mat.ron`、`.physmat.ron`、`.tile.ron`）或损坏 `.pmat2d.ron`**：悬停槽位描 `2 px` 红框 `pk::ERR`（`#F04D58`），状态栏提示拒绝原因（如 `"Requires a 2D Physics Material (.pmat2d.ron)"` 或 `"Cannot assign corrupt Physics Material 2D"`）；松手拒绝写入且记 **`0` 笔事务**。

---

## 4. 撤销重做、Prefab 实例覆盖与 `Play / Pause / Step / Stop` 规范

### 4.1 单步撤销重做与内联参数无损往返矩阵

| 用户操作 | 归属撤销栈 | 事务标签 / 记录粒度 | `Ctrl+Z` 撤销后预期状态 | `Ctrl+Y` 重做后预期状态 |
| :--- | :--- | :--- | :--- | :--- |
| L1 下修改内联 `Friction` 为 `0.73`、`Bounciness` 为 `0.35` | 场景 `TransactionLog` | 各 `1` 笔 `"Edit Physics 2D"` | 恢复修改前内联值 | 恢复 `0.73` / `0.35` |
| 从 L1 绑定 `IceZero`（`45fb4d9e…`） | 场景 `TransactionLog` | **`1` 笔** `"Assign Physics Material 2D"` | 回到 **L1**，`material == None`，内联框立即恢复可编辑 `0.73` / `0.35` | 回到 **L2**（`IceZero`），有效值 `0.00 / 0.00`，保留内联仍为 `0.73 / 0.35` |
| 从 L2（`IceZero`）重绑至 `SuperBounce`（`6103655e…`） | 场景 `TransactionLog` | **`1` 笔** `"Assign Physics Material 2D"` | 回到 **L2**（`IceZero`），保留内联仍为 `0.73 / 0.35` | 回到 **L2**（`SuperBounce`），有效值 `0.40 / 1.00`，保留内联仍为 `0.73 / 0.35` |
| 点击 `[×]`（`P2*MatClear`）解绑共享材质或清理 L3 断链 | 场景 `TransactionLog` | **`1` 笔** `"Clear Physics Material 2D"` | 恢复解绑前 `Some(guid)`（恢复 **L2** 或 **L3**） | 回到 **L1**，内联 `0.73 / 0.35` 按位无损回归可编辑态 |
| 在 Project 资产检视器连续拖动 `PMat2DFrictionSlider` 后松手 | 资产本地草稿栈（按 `AssetGuid`） | **`1` 步**本地记录 + `1` 次 `atomic_ron` | `.pmat2d.ron` 回写旧值，`revision + 1`，引用实体实时刷新；场景撤销栈不变 | `.pmat2d.ron` 重写新值，`revision + 1`，引用实体实时刷新 |

### 4.2 Prefab 实例覆盖与复制粘贴契约

1. **独立覆盖键**：对齐上游规格 §3.3.3，`Collider2D.material` 与 `TilemapCollider2D.material` 分别注册独立覆盖键 `"collider_2d.material"` 与 `"tilemap_collider_2d.material"`（按 `normalize_material_guid` 的 128-bit `Option<AssetGuid>` 判等，忽略路径提示字符串差异）。
2. **实例视觉标记与单字段还原**：当 Prefab 实例覆盖了材质槽时，`Material` 行左侧绘制 `2 px` 覆盖竖条（`pk::INFO` `#5AA9FF`）且标题加粗；右键或点击字段覆盖菜单执行 `RevertPrefabField` 时，仅将 `material` 还原为 Prefab 源资产值（不改动实例上的内联 `friction / restitution` 覆盖），记 `1` 笔场景事务并支持 `Ctrl+Z` 恢复。
3. **复制粘贴与删除恢复**：复制粘贴实体子树或删除实体后 `Ctrl+Z` 恢复时，完整保留 `material: Option<AssetGuid>` 与内联参数，对 `TilemapCollider2D` 自动剥离运行态派生组件 `ComputedTileColliderChunks2D` 由下一同步步重建。

### 4.3 `Play / Pause / Step / Stop` 固定步预览与双层隔离

1. **进入 `Play` 模式**：
   - 实体 Inspector 顶部显示 `InspectorPlayNotice` 与 `P2ReadOnly`（`"Read-only while playing"`）；碰撞体 `Material` 槽、清除钮、内联数值框及 Project `.pmat2d.ron` 检视器全部锁定只读。
   - **运行期有效表面实时观测**：在 `Play` 与 `Pause` 态下，若脚本通过 `set_collider_material_2d` 改绑材质或修改 `play_overrides` 中的运行期克隆材质副本，实体 Inspector 的 `P2*EffCard` 实时读取运行态 ECS 世界与 `PhysicsMaterial2DRegistry`（含 `play_overrides` 层）：
     - 若处于运行期脚本克隆覆写态，`::source` 显示 `● Source: Runtime Material Override (Play Clone · reverts on Stop)`（`pk::PINK` `#F0507A`），实时展示当前固定步生效的 $(\mu, e, R_f, R_e)$。
2. **`Pause` 与 `Step`（`1/60 s` 固定单步）**：
   - `Pause` 冻结物理步进，Inspector 提示 `"Paused · Step advances one fixed tick"`；每次点击 `Step`（`StepButton` / `Ctrl+Alt+P`）精确推进 **`1` 个 `1/60 s` 固定步**，便于逐帧核验 `SlopeSlidingLab` 的 `F90 -> F91` 热更唤醒首步（`vy` 脱离 `0`、`is_sleeping == false`、`0` 伪 `CollisionExit2D`）与 `BounceCombineLab` 的 `F39` 冲击弹起速度。
3. **`Stop` 退出回放**：
   - 清空 `PhysicsMaterial2DRegistry.play_overrides`，消费 `Play` 期间挂起的外部磁盘 `pending_reload`，100% 恢复 `Play` 前的 `edit_snapshot`、原 `scene_dirty` 布尔值与完整编辑撤销栈 `TransactionLog`（干净场景 `Stop` 后 `scene_dirty == false`，预脏场景保持 `scene_dirty == true`）。

---

## 5. `200 px` 极窄栏响应式布局与键盘焦点隔离

### 5.1 三档窗口／Inspector 宽度断点规范

| 宽度档位 | 典型窗口与栏宽 | `Collider / Tilemap Surface` 布局规则 | `.pmat2d.ron` 资产检视器布局规则 |
| :--- | :--- | :--- | :--- |
| **标准宽栏**<br/>`width >= 300 px` | `1600 × 900`<br/>（栏宽 `~352 px`） | 标题列宽 `126 px`；`Material` 拾取框、`[Locate]`（`48 px`）与 `[×]`（`22 px`）同行排列；`P2*EffCard` 单行或双行完整展示。 | 滑轨与 `68 px` 数值框同行；`Undo / Redo / Reset` 同行排列。 |
| **紧凑中栏**<br/>`220 px <= width < 300 px` | `1024 × 720`<br/>（栏宽 `~225 px`） | `width < 260 px` 时字段标题自动上移独立成行（复用 `Form::row` 折行规则），拾取框 + `[Locate]` + `[×]` 独占下一行。 | 头部文件名独立一行，`Copy GUID` 与 `Show in Explorer` 次行并排；合成规则下拉显示完整枚举名与优先级缩写 `Min (P1)`。 |
| **极窄底线栏**<br/>`width == 200 px`（净宽 `184 px`，右留白 `>= 6 px`） | `880 × 640`<br/>（收窄至 `200 px`） | • `Material` 拾取槽独占第 1 行全宽 `184 × 24 px`；<br/>• **L2** 下的 `[Locate]` 与 `[×]` 拆至第 2 行双列（`132 px + 4 px + 48 px = 184 px`）；<br/>• **L3** 下的恢复按钮 `[Rebind Material…]`、`[Clear (Use Inline)]`、`[Inspect Broken File]` 全部切换为单列纵向堆叠（每枚 `184 × 24 px`，行距 `4 px`）；<br/>• `P2*EffCard` 按词自动折行（`width - 22 px`），零横向溢出、零重叠。 | • `Undo` 与 `Redo` 双列等分（各 `90 × 24 px`），`Reset Defaults` 独占次行 `184 × 24 px`；<br/>• `Friction` 与 `Bounciness` 拆为第 1 行标题＋`64 px` 数值框、第 2 行 `184 px` 全宽滑轨；<br/>• 全部交互控件中心点 `hover_name` 100% 命中自身。 |

### 5.2 键盘导航与全局快捷键屏蔽铁律

1. **编辑态快捷键完全屏蔽**：当焦点处于碰撞体内联数值框（`CanvasEdit_P2_Friction_0`、`CanvasEdit_P2_Restitution_0`、`CanvasEdit_P2_TilemapFriction_0`、`CanvasEdit_P2_TilemapRestitution_0`）、资产检视器输入框（`CanvasEdit_PMat2D_Friction`、`CanvasEdit_PMat2D_Restitution`、`PMat2DNameInput`）或拾取搜索框（`P2MatPickerSearch`）时，按键 `W / E / R / T / F / Delete / Backspace / Space` **仅作用于文本编辑**，严禁触发视口工具切换、聚焦相机、删除选中实体或切换 `Play` 模式。
2. **`Tab / Shift+Tab` 顺序**：在实体 Inspector 内按 `P2ColliderMatPick -> Friction -> Bounciness -> Density`（L2/L3 自动跳过灰显只读项直达 `Density`）确定性流转；在 `.pmat2d.ron` 检视器内按 `PMat2DNameInput -> CanvasEdit_PMat2D_Friction -> CanvasEdit_PMat2D_Restitution -> PMat2DFrictionCombinePick -> PMat2DRestitutionCombinePick` 循环流转。

---

## 6. 有效值反馈与滑动、反弹及 Tilemap 对照夹具逐工位映射表

本表将实体 Inspector 的三态有效值反馈与权威规格 §4.1–§4.3 的原创确定性夹具集（`assets/physics-material-2d/`）逐工位绑定，作为编辑器实现自测与后续走查的唯一对照真值基准：

| 夹具场景与工位 | 动体（滑块／落球）Inspector 表面反馈 | 承接体（斜道／平台／Tilemap）Inspector 表面反馈 | 两侧接触合成裁决 | 固定步（`60 Hz`）物理观测真值对应 |
| :--- | :--- | :--- | :--- | :--- |
| **`SlopeSlidingLab` · `S1`**<br/>（冰面压制） | **L1 内联态**（`Collider2D`）<br/>• 槽位：`None (Inline Surface)`<br/>• 来源：`Inline Component`<br/>• 有效值：`μ = 0.50 (Avg), e = 0.10 (Avg)` | **L2 共享态**（`Collider2D` 绑 `IceZero`）<br/>• 槽位：`IceZero`<br/>• 来源：`Shared Material · IceZero.pmat2d.ron`<br/>• 有效值：`μ = 0.00 (Minimum · P1), e = 0.00 (Avg · P0)` | `Minimum (1 > 0)` 胜出<br/>**$\mu_{\text{eff}} = 0.000$** | $a_\parallel = 6.000\text{ m/s}^2$；`F60` 位移 `3.0125 m`（紧界 `[2.980, 3.055] m`），速度 `6.0000 m/s`。 |
| **`SlopeSlidingLab` · `S2`**<br/>（未绑均值基线） | **L1 内联态**（`Collider2D`）<br/>• 有效值：`μ = 0.50 (Avg), e = 0.10 (Avg)` | **L1 内联态**（`Collider2D`）<br/>• 有效值：`μ = 0.50 (Avg), e = 0.10 (Avg)` | `Average (0 == 0)`<br/>**$\mu_{\text{eff}} = 0.500$** | $a_\parallel = 2.000\text{ m/s}^2$；`F60` 位移 `1.0042 m`（为 `S1` 的 $1/3$），速度 `2.0000 m/s`。 |
| **`SlopeSlidingLab` · `S3`**<br/>（极值防滑克制冰面） | **L2 共享态**（`Collider2D` 绑 `StickyGrip`）<br/>• 来源：`Shared Material · StickyGrip.pmat2d.ron`<br/>• 有效值：`μ = 1.00 (Maximum · P3), e = 0.00 (Avg · P0)` | **L2 共享态**（`Collider2D` 绑 `IceZero`）<br/>• 有效值：`μ = 0.00 (Minimum · P1), e = 0.00 (Avg · P0)` | `Maximum (3 > 1)` 胜出<br/>**$\mu_{\text{eff}} = 1.000 > \tan\theta$** | 静摩擦锁止，`F30/F31` 入睡（`is_sleeping == true`），`F60 / F90` 位移 `<= 0.010 m`，累积 `Enter=1, Exit=0`。 |
| **`SlopeSlidingLab` · `S4`**<br/>（`F90` 热更唤醒） | **L2 共享态**（`StickyGrip` 在 `F90` 热更为 `friction = 0.0`）<br/>• `P2ColliderEffCard` 实时刷新为 `μ = 0.00 (Maximum · P3)` | **L2 共享态**（`IceZero`）<br/>• 有效值：`μ = 0.00 (Minimum · P1)` | 热更后 **$\mu_{\text{eff}} = 0.000$** | **`F91` 首步零延迟唤醒**（`is_sleeping == false`，`|v| = 0.1000 m/s`），`F91..F150` 新增 `Exit == 0`，`F150` 位移 `3.0125 m`。 |
| **`BounceCombineLab` · `B1`**<br/>（死泥乘法消弹） | **L1 内联态**（`Collider2D` 内联 `e = 0.80`）<br/>• 有效值：`μ = 0.50 (Avg), e = 0.80 (Avg)` | **L2 共享态**（`Collider2D` 绑 `DeadClay`）<br/>• 来源：`Shared Material · DeadClay.pmat2d.ron`<br/>• 有效值：`μ = 0.60 (Avg · P0), e = 0.00 (Multiply · P2)` | `Multiply (2 > 0)` 胜出<br/>**$e_{\text{eff}} = 0.8 \times 0.0 = 0.000$** | `F39` 触地零回弹（`h_max < 0.020 m`），`F39..F120` 贴地静止，`Enter=1, Exit=0`。 |
| **`BounceCombineLab` · `B2`**<br/>（未绑内联均值反弹） | **L1 内联态**（`Collider2D` 内联 `e = 0.10`）<br/>• 有效值：`μ = 0.50 (Avg), e = 0.10 (Avg)` | **L1 内联态**（`Collider2D` 内联 `e = 0.90`）<br/>• 有效值：`μ = 0.50 (Avg), e = 0.90 (Avg)` | `Average (0 == 0)`<br/>**$e_{\text{eff}} = 0.500$** | `F39` 弹起 `vy = +3.1667 m/s`，`F58` 达首次峰值净高 **`0.4802 m`**（紧界 `[0.450, 0.550] m`）。 |
| **`BounceCombineLab` · `B3`**<br/>（极值克制乘法全弹） | **L2 共享态**（`Collider2D` 绑 `DeadClay`）<br/>• 有效值：`μ = 0.60 (Avg), e = 0.00 (Multiply · P2)` | **L2 共享态**（`Collider2D` 绑 `SuperBounce`）<br/>• 来源：`Shared Material · SuperBounce.pmat2d.ron`<br/>• 有效值：`μ = 0.40 (Avg · P0), e = 1.00 (Maximum · P3)` | `Maximum (3 > 2)` 胜出<br/>**$e_{\text{eff}} = 1.000$** | `F39` 弹起 `vy = +6.3333 m/s`，`F77` 达峰值净高 **`1.9778 m`**（紧界 `[1.920, 2.080] m`）。 |
| **`BounceCombineLab` · `B4`**<br/>（缺失材质 **L3** 回退） | **L3 失效回退态**（绑 `MissingGhost` `b71aff62…`，内联 `e = 0.80`）<br/>• 槽位：`⚠ Missing (MissingGhost.pmat2d.ron)`<br/>• 来源：`Fallback to Inline Component (L3)`<br/>• **有效值：`μ = 0.50 (Avg), e = 0.80 (Avg)`** | **L1 内联态**（`Collider2D` 内联 `e = 0.80`）<br/>• 有效值：`μ = 0.50 (Avg), e = 0.80 (Avg)` | **L3 回退后** `Average`<br/>**$e_{\text{eff}} = 0.800$** | 仅输出 **`1` 条**去重 `WARN MissingPhysicsMaterial2D`；组件保留 `Some(MissingGuid)`；`F69` 峰值净高 **`1.2583 m`**（紧界 `[1.230, 1.330] m`）。 |
| **`BounceCombineLab` · `B5`**<br/>（`TilemapCollider2D` 对照） | **L2 共享态**（`Collider2D` 绑 `DeadClay`）<br/>• 有效值：`μ = 0.60 (Avg), e = 0.00 (Multiply · P2)` | **L2 共享态**（`TilemapCollider2D` `MergedRects` 绑 `SuperBounce`）<br/>• 来源：`Shared Material · SuperBounce.pmat2d.ron · 1 chunk(s)`<br/>• 有效值：`μ = 0.40 (Avg · P0), e = 1.00 (Maximum · P3)`<br/>• 保留内联：`μ = 0.50, e = 0.00` | `Maximum (3 > 2)` 胜出<br/>**$e_{\text{eff}} = 1.000$** | 与 `B3` 完全同构：任意 $F \in [0, 120]$ 恒满足 **`\|y_B5(F) - y_B3(F)\| <= 1e-4 m`**（`F77` 峰值净高 **`1.9778 m`**）。 |

---

## 7. 可复现验收与实现后界面走查清单（`PM-01 ~ PM-12`）

实现任务与后续界面走查统一按下表逐项核验，并在报告中严格区分 **无窗口后台自动化证据（`--nographics --verify-physics-material-2d <tmp_out>`）** 与 **独立 Windows 会话原生桌面复验项**：

| 编号 | 走查维度 | 可复现操作步骤 | 验收通过判据 | 验证方式分类 |
| :---: | :--- | :--- | :--- | :--- |
| `PM-01` | 架构门禁与自绘 UI 规范 | 执行 `python scripts/check-arch.py` 与 `npm.cmd run check:asset-meta`；检查 `physics_material_2d_ui.rs` / `physics_material_2d_actions.rs` 行数与子节点 `"::"` 透传、`corner_radius: 0.0`。 | 单文件 `<= 600` 行（新增文件 `<= 380` 行），`8` 对夹具 `.meta` 配对 `0` 错误，装饰子节点零吞击，分隔线与卡片显式 `corner_radius = 0.0`。 | 后台无窗口门禁 |
| `PM-02` | 共享材质创建与双文件配对 | 在干净场景点击 `Assets > Create > 2D > Physics Material 2D`（`AssetCreate_PhysicsMaterial2D`）连续创建两次；进入 `Play` 后再次检查菜单。 | 原子生成 `New Physics Material 2D.pmat2d.ron`（及 `... 1.pmat2d.ron`）与配对 `.meta`（`importer: PhysicsMaterial2D`），默认 `(0.4, 0.0, Avg, Avg)`，`scene_dirty == false` 且场景撤销栈 `0` 增长；`Play` 态菜单置灰禁用。 | 后台无窗口回放 |
| `PM-03` | `.pmat2d.ron` 共享编辑、预览器与独立撤销栈 | 在 Project 选中新建材质：拖动 `PMat2DFrictionSlider` 经多点后松手，再拖至半途按 `Escape`；在数值框输入 `150`、`"-0.0"` 与 `"abc"`；切换 `PMat2DCounterpartyPick` 查看合成算式；执行 `PMat2DUndoBtn / RedoBtn`。 | 松手合并为 **`1` 步**本地资产撤销并通过 `atomic_ron` 落盘（`.meta` `AssetGuid` 不变）；`Escape` 当帧回滚且 `0` 写盘；`150` 钳制为 `100.0`、`"-0.0"` 归一为 `+0.0`、`"abc"` 红框拦截；合成预览值与 `4×4` 矩阵完全一致；资产 `Undo/Redo` 不污染场景 `TransactionLog`。 | 后台无窗口回放 + **独立桌面复验物理滑轨窗外松手／失焦** |
| `PM-04` | `Collider 2D` 绑定、重绑、解绑与原内联恢复 | 选中 `Collider 2D` 实体：在 **L1** 将内联设为 `Friction = 0.73, Bounciness = 0.35`；绑定 `IceZero`（核对 **L2** 有效值 `0.00 / 0.00` 与 `Stored inline: 0.73 / 0.35`）；重绑 `SuperBounce`（有效值 `0.40 / 1.00`）；点击 `[×]` 解绑；连续执行 `Ctrl+Z / Ctrl+Y`。 | **L1 $\to$ L2 $\to$ L2 $\to$ L1** 每次切换均计 **`1` 笔**场景事务；**L2** 下内联输入框灰显只读而 `Density` 保持可编辑；点击 `[×]` 后内联 `0.73` 与 `0.35` 逐比特恢复可编辑；`Undo / Redo` 全链路精确往返。 | 后台无窗口回放 |
| `PM-05` | `Tilemap Collider 2D` 挂载、绑定与分块同步 | 选中含实心瓦片的 `Tilemap` 图层挂载 `P2AddTilemapCollider`（核对 **L1** 默认 `0.50 / 0.00`、`Density = 1.0` 只读）；修改内联为 `0.65 / 0.25` 后绑定 `SuperBounce`，检查 `P2TilemapEffCard` 分块计数；再点击 `[×]` 解绑并 `Undo / Redo`。 | **L2** 显示 `Shared Material · SuperBounce.pmat2d.ron · <K> chunk(s)` 且全部分块 Rapier 句柄原位更新为 `(0.40, 1.00, Avg, Max)`；解绑后恢复内联 `0.65 / 0.25`；单笔事务撤销重做无残留。 | 后台无窗口回放 |
| `PM-06` | 搜索弹层与 Project 拖放校验 | 打开 `P2ColliderMatPick` 输入 `"bounce"` 过滤并回车选中；从 Project 拖入 `IceZero.pmat2d.ron` 至 `Tilemap` 材质槽；再拖入 `WhiteCell.png` 与损坏材质至槽位。 | 搜索大小写不敏感命中 `SuperBounce`；合法 `.pmat2d.ron` 拖入描 `#57E389` 并单笔绑定；`.png` 或损坏材质拖入描 `pk::ERR` 红框拒绝且 `0` 事务；`[Locate]` 准确定位 Project 条目且 `0` 事务。 | 后台无窗口回放 + **独立桌面复验跨面板物理拖拽** |
| `PM-07` | **L3** 缺失／损坏／超版本回退与无损自愈 | 打开 `BounceCombineLab` 选中 `B4` 落球核对缺失 `MissingGhost` 的 **L3** 展示；将磁盘某已绑材质改写为 `restitution: 2.5` 触发重导入核对 **L2 $\to$ L3**，再点击 `PMat2DRepairAssetBtn`（或还原合法文件内容）核对 **L3 $\to$ L2**；测试 `schema_version: 9` 只读保护。 | `B4` 显示 `⚠ Missing (MissingGhost.pmat2d.ron)`、有效回退值 `μ = 0.50, e = 0.80`、仅报 `1` 条 `WARN` 且保留 `Some(MissingGuid)`；写坏文件后回退内联值，修复后 `revision + 1` 原地恢复 **L2**；`schema_version: 9` 严格隐藏／禁用覆盖修复按钮。 | 后台无窗口回放 |
| `PM-08` | `SlopeSlidingLab`（`S1..S4`）有效值与热更唤醒对账 | 打开 `SlopeSlidingLab.mscene.ron`，核对 `S1..S3` 面板三态有效值与 §6 表一致；运行至 `F90` 确认 `S3` 已入睡，在 `F90` 将 `StickyGrip.friction` 更新为 `0.0`，步进 `F91..F150`。 | `S1 / S2 / S3` 在 `F15 / F30 / F60` 位移速度落入紧界；`F91` 首步 `S3` 零延迟唤醒（`is_sleeping == false`，`|v| ∈ [0.095, 0.105] m/s`），`F91..F150` 全程 `CollisionExit2D == 0`，`F150` 位移落入 `[2.980, 3.055] m`。 | 后台无窗口回放 |
| `PM-09` | `BounceCombineLab`（`B1..B5`）反弹与 Tilemap 对照对账 | 打开 `BounceCombineLab.mscene.ron`，逐一选中 `B1..B5` 落球与承接台（含 `B5` `TilemapCollider2D`）核对 `P2*EffCard` 读数；运行 `F0..F120` 并与双分辨率 `me-player` 对账。 | `B1..B5` 峰值帧与净高全部命中 §6 紧界；`B5`（`Tilemap`）与 `B3`（`Cuboid`）全程满足 `\|y_B5(F) - y_B3(F)\| <= 1e-4 m`；`1280×720` 与 `1024×768` 双端像素对账通过，`me-cli build` 导出目录 `0` 个 `.pmat2d.ron*` 泄漏。 | 后台无窗口回放 |
| `PM-10` | Prefab 实例材质覆盖与单字段还原 | 将含 `Collider2D` / `TilemapCollider2D` 的 Prefab 实例化后改绑 `StickyGrip`，检查蓝条覆盖标记，执行 `RevertPrefabField` 后再按 `Ctrl+Z`；执行复制粘贴与删除撤销。 | `"collider_2d.material"` / `"tilemap_collider_2d.material"` 精确标亮，`RevertPrefabField` 仅还原 `material` 槽而不破坏内联覆盖，`Ctrl+Z` 单步恢复；粘贴与删除恢复保留 `AssetGuid` 且无残留运行态分块。 | 后台无窗口回放 |
| `PM-11` | 三档窗口、`200 px` 极窄栏与快捷键屏蔽 | 在 `1600×900`、`1024×720` 与 `880×640`（`InspectorBody = 200 px`）分别展开 `Collider 2D`（L1/L2/L3）、`Tilemap Collider 2D`（L2/L3）与 `.pmat2d.ron` 检视器；聚焦数值框与搜索框依次注入 `W / E / R / Delete / Space`。 | 三档窗口全部控件零重叠、零越界（右留白 `>= 6 px`）、中心 `hover_name` 100% 命中；`200 px` 下 L3 恢复钮单列堆叠、资产滑轨上下分行；输入编辑期全局快捷键 100% 被屏蔽。 | 后台无窗口回放 |
| `PM-12` | `Play / Pause / Step / Stop` 预览与状态还原 | 分别在干净场景与预脏场景（`dirty=true, undo_len=1`）进入 `Play`：验证编辑器双端面板只读锁，触发脚本运行期改绑／克隆覆写，执行 `Pause -> Step -> Stop`。 | `Play / Pause` 期实时显示 `Runtime Material Override` 有效值，`Step` 精确推进 `1` 步 `1/60 s`；运行期 `0` 磁盘写；`Stop` 后 `play_overrides` 清空，作者值、`scene_dirty` 与 `TransactionLog` 100% 原样还原。 | 后台无窗口回放 + **独立桌面复验 `Alt+Tab` 失焦取消** |
