# Prefab 实例覆盖标记、差异列表与局部还原交互 UE 规格书

- **文档路径**：`docs/designs/prefab-instance-overrides-ue.md`
- **关联任务**：`task_f4d3c475`
- **上游权威规格**：[prefab-instance-overrides.md](prefab-instance-overrides.md)（`task_25fbabac`，提交 `46310b1`）
- **关联视觉基线**：[unity-editor-alignment.md](unity-editor-alignment.md) · [canvas-2d-editor-ue.md](canvas-2d-editor-ue.md) · [canvas-focus-navigation-ue.md](canvas-focus-navigation-ue.md)
- **写作准则**：ASD-STE100（主动语态、单一职责短句、术语一致、零歧义）

---

## 1. 架构落位、现有组件沿用与视觉公共规范

### 1.1 模块拆分与单文件行数门禁

为严守 [check-arch.py](../../scripts/check-arch.py) 单文件 `<= 600` 行软上限，**严禁继续向已超限或临近上限的 `scene_ops.rs`、`asset_db.rs`、`controls.rs`、`control_actions.rs`、`state.rs` 堆叠 Prefab 界面与交互代码**。编辑器侧全部新增逻辑拆分为四个高内聚子模块，并对现有 Inspector 组件做零侵入挂载：

| 模块路径 | 行数预算 | 核心界面与交互职责 |
| :--- | :---: | :--- |
| `crates/me-editor/src/inspector_prefab.rs`（新增） | `<= 420` 行 | 渲染顶栏 `InspPrefabBanner`（根／子成员双形态、来源定位、四态失效源容错条）、实体头／组件头／属性行 `3 px` 蓝色覆盖竖条装饰器、实例根放置锚点标记及底部幽灵已删源组件恢复行。 |
| `crates/me-editor/src/inspector_prefab_popup.rs`（新增） | `<= 360` 行 | 渲染 `Overrides (N) ▾` 结构化差异浮层 `PrefabOverridesPopup`、`Revert All ▾` 二级下拉菜单、属性行右键菜单 `OpenMenu::PrefabFieldContext` 及 `Apply All` 确认浮层。 |
| `crates/me-editor/src/prefab_ops.rs`（新增） | `<= 420` 行 | 封装多节点子树 `Save As Prefab...` 原地转实例、字段／组件／整实例 `Revert`、`Apply`、`Unpack`、双实例切换草稿结算、连续拖拽单事务合并、`Play/Stop` 句柄重绑与同帧三级刷新。 |
| `crates/me-editor/src/headless_prefab_overrides.rs`（新增） | `<= 480` 行 | 实现 `me-editor --nographics --verify-prefab-overrides <output_dir>`，驱动 `T0–T9` 双实例走查、`1600×900` 与 `880×640`（`200 px` 窄栏）几何无重叠命中断言及截图导出。 |
| `crates/me-editor/src/{theme_ext.rs, insp_widgets.rs, inspector_panel.rs, context_menus.rs}`（轻量接线） | 各保持安全预算内 | 在 `theme_ext::pk` 新增 `PREFAB_BLUE` / `PREFAB_BG` 与 `OpenMenu` 变体；在 `insp_widgets` 提供可选覆盖装饰钩子；普通实体（`prefab_link == None`）保持 `100%` 零视觉与行为变化。 |

### 1.2 色板令牌与两条 UI 渲染硬约束

1. **视觉色板（扩展 `crates/me-editor/src/theme_ext.rs::pk`）**：
   - 新增 Prefab 主语义色：`pub const PREFAB_BLUE: [f32; 4] = hex(0x4CA6FF);`（用于 Hierarchy 实例图标与名称、顶栏包裹图标、组件头与属性行左侧 `3.0 px` 覆盖竖条、`+ Added` 组件微章）与 `pub const PREFAB_BG: [f32; 4] = with_alpha(PREFAB_BLUE, 0.14);`（用于 `Overrides (N)` 激活态底色）。
   - 直接复用既有编辑器令牌：面板底 `pk::SIDE` (`#1F1F1F`)、顶栏卡片底 `pk::TITLE_BOX` (`#222222`)、浮层底 `pk::POPOVER` (`#252526`)、浮层描边 `pk::FLOAT_BORDER` (`#38383E`)、输入框 `pk::INPUT` (`#2A2A2A` / `pk::INPUT_BORDER` `#3A3A3A`)、悬停 `pk::HOVER` (`#2A2D2E`)、常规文本 `pk::TEXT` (`#CCCCCC`)、高亮已覆盖标签 `pk::HI` (`#E7E7E7`)、次要提示 `pk::MUTED` (`#8B8B8B`)、焦点框 `pk::PINK` (`#F0507A`)、缺失／高版源警告 `pk::WARN` (`#F5A524`)、损坏源错误 `pk::ERR` (`#F04D58`)。
2. **装饰子节点命名穿透铁律**：所有按钮、折叠头、浮层行内部的纯展示图标、文本与折行续行节点，其 `UiNode.name` **必须包含 `"::"`**（如 `"PrefabOverridesBtn::lbl"`、`"Fold_Sprite::ovr_bar"`、`"Pos_Row::placement_pin"`），确保点击命中冒泡至父交互控件。
3. **`<= 4.0 px` 细条零圆角铁律**：所有宽度或高度 `<= 4.0 px` 的视觉元素——包含组件头与字段行左侧 `3.0 px` 覆盖蓝条（`::ovr_bar`）、`1.0 px` 水平分割线及浮层 `3.0 px` 滚动条——**必须显式设置 `corner_radius: 0.0`**，杜绝 SDF 圆角裁切导致细条消失。

---

## 2. 层级树标识、顶栏来源定位与双同源实例切换

### 2.1 Hierarchy 树标记、子树导出与内部拓扑锁定反馈

1. **Hierarchy 节点视觉区分**：
   - 凡携带 `PrefabInstanceNode` 的实体：实例根节点渲染蓝色立方体图标 `ic::PACKAGE`（`pk::PREFAB_BLUE`）与 `pk::PREFAB_BLUE` 节点名；实例内部源子成员渲染小号蓝色子节点图标与淡蓝文本（`with_alpha(pk::PREFAB_BLUE, 0.88)`）；挂在实例节点下方的**外部附加普通场景子实体**（`prefab_link == None`）保持常规 `pk::IC_NODE` 与白色 `pk::TEXT`，直观标示孤儿保护（Orphan Rescue）边界。
   - 当 `source_state` 为 `MissingAsset` 或 `UnsupportedVersion` 时，实例根图标切换为琥珀色 `pk::WARN`；为 `InvalidAsset` 时切换为红色 `pk::ERR`。
2. **`Save As Prefab...` 子树原地转实例反馈**：
   - 在 Hierarchy 右键点击 `SavePrefabBtn ("Save As Prefab...")` 时，收集所选实体整棵前序子树写入 `assets/Prefabs/<Name>.prefab.ron` 与配套 `.prefab.ron.meta`（`ImporterKind::Prefab`），**同一撤销事务**将原场景子树就地挂载 `PrefabInstanceNode (Resolved)`：视口像素位姿零跳变，Hierarchy 行同帧变蓝，指向子树外实体的跨节点引用自动保留并标入初始 `overridden_fields`。
3. **内部源子实体拓扑锁定保护提示（首版硬边界）**：
   - 当用户选中**非根源子实体**（`node.instance_root != entity`，如 `DualInstances` 中的 `101 Banner` 或 `102 Crest`）时：
     - Hierarchy 右键菜单中的 `HierDelBtn`、`HierCutBtn`、`UnparentBtn`、`HierMoveUpBtn`、`HierMoveDownBtn` 置灰禁用，并在菜单顶部 `Prefab ▸` 子菜单旁显示灰字原因 `"Child structure locked by Prefab"`；
     - 按键盘 `Delete` 或在树中拖拽尝试改挂非根源子实体时（底层 `dry_run` 返回 `CannotDeletePrefabChildMember` / `PrefabTopologyLocked`），禁止改动树结构，在状态栏与 Inspector 顶栏下方闪烁柔和琥珀色引导条：`"Cannot delete or reparent Prefab child directly — Uncheck Active to hide, or Unpack Prefab first."`
   - 选中**实例根节点**（如 `100 Instance_Left`）按 `Delete` 则正常允许叶先根后单笔整树删除，且 `Ctrl+Z` 一次性完整恢复整棵实例与链接。

### 2.2 Inspector 顶栏 `InspPrefabBanner` 与非跳转式来源定位

`InspPrefabBanner` 挂载于 `InspectorContent` 顶部（位于运行态提示 `InspectorPlayNotice` 下方、实体头 `InspNameRow` 上方，底色 `pk::TITLE_BOX`，底边 `1.0 px` 直角线）：

```text
选中实例根节点 (100 Instance_Left, 宽栏 w = 320px):
+------------------------------------------------------------------+
| [📦] Prefab: BannerUnit.prefab.ron                      [Select] | <- 行 1: 源标识 + 来源定位
| [Overrides (4) ▾]          [Revert All |▾]            [Unpack]   | <- 行 2: 差异浮层 + 还原 + 解构
+------------------------------------------------------------------+

选中实例内部子节点 (101 Banner, 宽栏 w = 320px):
+------------------------------------------------------------------+
|  ↳ Member of 'Instance_Left' (#100)                     [Root ↗] | <- 专属归属面包屑行 PrefabMemberRow
| [📦] Source: BannerUnit.prefab.ron :: Banner            [Select] |
| [Overrides (4) ▾]          [Revert All |▾]            [Unpack]   |
+------------------------------------------------------------------+
```

1. **实例根 vs 内部子节点双形态顶栏**：
   - 选中**实例根节点**（`instance_root == entity`）：首行展示 `ic::PACKAGE`（`pk::PREFAB_BLUE`）+ 源文件名（如 `BannerUnit.prefab.ron`，悬停回显完整相对路径与 `AssetGuid`）。若源资产经 `upgrade_prefab` 内存只读升级（如 `T9` 的 `LegacyV4Unit.prefab.ron` `source_schema_version == 4 < 17`），源名右侧追加柔和胶囊标签 `InspPrefabBanner::upgraded ("v4 → v17 mem", pk::MUTED)`，提示内存无损兼容且磁盘 `.prefab.ron` 零改动（`INV-P4`）。
   - 选中**实例内部子节点**（`instance_root != entity`）：顶栏首部额外插入 `22.0 px` 高的归属行 `PrefabMemberRow`，左侧显示 `"↳ Member of '<RootSceneName>'"`，右侧提供快捷跳转钮 **`PrefabSelectRootBtn ("Root ↗")`**（点击选中所属 `instance_root`）；下方 `Overrides (N)`、`Revert All` 与 `Unpack` 始终汇总并作用于所属整棵实例组 $\mathcal{M}(I)$，使编辑子节点时无需频繁往返根节点即可查看整实例差异。
2. **来源定位按钮 `PrefabSelectAssetBtn ("Select")` 的防丢焦契约**：
   - 点击 `PrefabSelectAssetBtn`（或 Hierarchy 右键 `Prefab ▸ Select Prefab Asset`）时：自动展开 `Project / Assets` 面板父目录、将对应 `.prefab.ron` 条目滚入视口中央、更新 `state.selected_asset = Some(resolved_path)` 并触发 `600 ms` 蓝色边框闪烁（Ping）。
   - **关键防打断规则**：点击 `Select` **保持 `state.focus_panel` 为 `Inspector / Hierarchy` 不变**（由于 `inspector_panel.rs` 仅在 `FocusPanel::Project | Assets` 时切往资产检视器，当前 Inspector **继续保留当前实例实体的属性面板**，不会把用户正在对比的实例界面冲掉；用户若需查看 `.prefab.ron` 资产检视器，可在 Project 面板单击或双击该资产）。

### 2.3 同场景两个同源实例间切换状态机（`Instance_Left` ↔ `Instance_Right`）

针对验收主场景 `DualInstances.mscene.ron` 中同源并存的 `Instance_Left`（根 `100`、成员 `100..104`）与 `Instance_Right`（根 `200`、成员 `200..204`），强制执行以下四项同帧零串线切换规则：

| 切换场景 | 触发动作示例 | 同帧状态清理与重绑行为 | Inspector 可见真值隔离保证 |
| :--- | :--- | :--- | :--- |
| **1. 根切根** | 从 `100 ("Instance_Left")` 点击切换至 `200 ("Instance_Right")` | 重新按 `instance_root_id = 200` 聚合 $\mathcal{M}(I_{\text{right}})$，重算 `Overrides (N)`，钳制 `insp_scroll` | 根 `Pos` 从 `(-2, 0, 0)` 切为 `(2, 0, 0)`（均显示柔和放置锚点、零蓝条）；左根 `Scale (1.5,1.5,1)` 的蓝条立即消失，右根 `Scale (1,1,1)` 无蓝条。 |
| **2. 同名子节点互切** | 从左子节点 `101 ("Banner")` 直接切至右同名子节点 `201 ("Banner")` | 严格按 `(instance_root_id, source_entity_id)` 双键（`(100, 11)` vs `(200, 11)`）查询覆盖集，绝不按字符串 `"Banner"` 匹配 | 面包屑从 `"Member of 'Instance_Left'"` 立即变为 `"Member of 'Instance_Right'"`；`T1` 态下左 `101`（`Overrides (4)`，`Color=RED` 蓝条 + `Order=5` 蓝条，`Active=true` 无蓝条）同帧切换为右 `201`（`Overrides (3)`，`Active=false` 蓝条 + `Color=GREEN` 蓝条，`Order=0` 无蓝条）。 |
| **3. 未提交输入草稿态切换** | 在 `101` 的 `OrderInLayer` 框输入 `"9"` 未按回车时，直接点击 Hierarchy 中的 `201` | 切换选中实体**前**先对旧焦点实体 `101` 执行草稿提交（或非法输入回退），清空 `focused_input` 与 `numeric_draft`，再绑定 `201` | 修改若合法仅记入 `101` 的单笔事务，**严禁将 `101` 的未提交 `numeric_draft` 带入 `201` 的输入框或覆盖集**。 |
| **4. 浮层／菜单展开态切换** | 展开 `100` 的 `PrefabOverridesPopup` 或字段右键菜单期间，点击 Scene/Hierarchy 选中 `200` | 立即关闭 `OpenMenu::{PrefabOverrides, PrefabRevertAll, PrefabFieldContext}` 并清空挂起的浮层目标句柄 | 杜绝浮层残留旧 `Entity(101)` 按钮导致在检视 `Instance_Right` 时误还原 `Instance_Left`。 |

---

## 3. Inspector 覆盖标记、实例根放置反馈与同值自动消解

### 3.1 沿用 `insp_widgets` 的三层覆盖标记体系

所有覆盖视觉反馈直接建立在现有 `component_header`、`section_body`、`prop_row`、`checkbox_box`、`field_box`、`vec3_row` 之上，按三个层级统一表达：

```text
选中 101 Banner (T1 态: Color=RED, Order=5)       选中 100 Instance_Left (T1 态: Pos=(-2,0,0), Scale=1.5)
+--------------------------------------------+   +--------------------------------------------+
| [✓] [Banner                    ] [ ] Static|   |▍[✓] [Instance_Left           ↺] [ ] Static | <- "name" 覆盖蓝条 + 还原钮
| Tag [Untagged     ▾] Layer [Default     ▾] |   | Tag [Untagged     ▾] Layer [Default     ▾] |
| ------------------------------------------ |   | ------------------------------------------ |
| ▾ ✥ Transform                          [⋮] |   |▍▾ ✥ Transform                          [⋮] | <- 组件头 3px 蓝条 (含子覆盖)
|   Position    [X 0 ] [Y 0 ] [Z 0 ]         |   |   Position 📌 [X -2] [Y 0 ] [Z 0 ]         | <- 根放置锚点 📌 (无蓝条!)
|   Rotation    [X 0 ] [Y 0 ] [Z 0 ]         |   |   Rotation    [X 0 ] [Y 0 ] [Z 0 ]         |
|   Scale       [X 1.25][Y 1.25][Z 1] [🔓]   |   |▍  Scale      [X 1.5][Y 1.5][Z 1 ] [🔓] [↺] | <- Scale 粗体 + 蓝条 + [↺]
| ------------------------------------------ |   +--------------------------------------------+
|▍▾ 🖼 Sprite Renderer                    [⋮] | <- 组件头 3px 蓝条 Fold_Sprite::ovr_bar (corner_radius: 0.0)
|   [✓] Enabled                              |
|   Sprite      [None (1x1 White) ▾] [Locate]|
|▍  Color       [████ #FF0000          ] [↺] | <- OpenColor_Sprite 行: 左 3px 蓝条 + 粗体 + RevertField_sprite.color
|   [ ] Flip X   [ ] Flip Y                  |
|   Sorting     [Default                 ▾]  |
|▍  Order       [5             ] [−] [+] [↺] | <- OrderInLayer 行: 左 3px 蓝条 + 粗体 + RevertField_sprite.order_in_layer
| ------------------------------------------ |
|▍  📦 Box Collider 2D (Removed)    [Revert] | <- 已移除源组件幽灵恢复行 PrefabRemovedComp_collider_2d (示例)
+--------------------------------------------+
```

1. **实体头五属性覆盖标记（`active`、`name`、`is_static`、`tag`、`layer`）**：
   - `InspActiveToggle` (`"active"`) 被覆盖时，勾选框外侧左沿绘制 `3×18 px` `pk::PREFAB_BLUE` 直角竖条并支持右键还原（如 `T1` 右实例 `201.active = false`）；
   - `InspEntityName` (`"name"`) 被覆盖时（如 `DualInstances` 中 `100` 为 `"Instance_Left"`、`200` 为 `"Instance_Right"`），名称框左侧绘制 `3×24 px` 蓝条，未聚焦态行内右端显示紧凑还原钮 `RevertField_name ("↺")`；
   - `InspStaticToggle` (`"is_static"`)、`InspTagPick` (`"tag"`)、`InspLayerPick` (`"layer"`) 被覆盖时同步绘制 `3 px` 蓝条、标签切为 `FontKind::SansSemibold` (`pk::HI`) 并激活右键还原菜单。
2. **组件级三态视觉标记**：
   - **状态 A — 共有组件含子字段覆盖**（存在以 `"<comp_prefix>."` 开头的覆盖键）：在 `component_header` 左内沿绘制 `3.0 × 28.0 px` 直角竖条 `<fold_id>::ovr_bar`（`fill_color: pk::PREFAB_BLUE`, `corner_radius: 0.0`）；即使折叠收起组件体，竖条依然清晰可见。
   - **状态 B — 实例专属新增可选组件或脚本槽**（`"<comp_prefix>" ∈ overridden_fields` 或 `"scripts.<slot_id>" ∈ overridden_fields`）：除左沿 `3.0 px` 蓝条外，在组件标题文本右侧渲染胶囊微章 `<fold_id>::added_badge ("+ Added", 10.0 px, pk::PREFAB_BLUE)`。
   - **状态 C — 实例已删除源可选组件或源脚本槽**（`"<comp_prefix>" ∈ overridden_fields` 且当前实体不存在该组件）：在 `OpenAddCompBtn` 上方按源组件顺序渲染 `26.0 px` 高的幽灵恢复行 `PrefabRemovedComp_<comp_key>`（底色 `pk::ZEBRA`、左沿 `3.0 px` `pk::PREFAB_BLUE` 直角条、源组件图标、灰字 `<CompName> (Removed from Prefab)` 及右侧一键重挂按钮 `RevertRemovedComp_<comp_key> ("Revert", 52×20 px)`）。
3. **字段级覆盖标记与复合／特殊键映射规则**：
   - 凡 `field_key ∈ node.overridden_fields`（且 `source_state == Resolved`；失效源态保持显示已存覆盖条但置灰还原钮）：
     1) 在该属性行左侧内边距槽内绘制 `3.0 px` 宽、与行等高的直角蓝条 `<row_id>::ovr_bar`（`pk::PREFAB_BLUE`, `corner_radius: 0.0`）；
     2) 属性标签 `<row_id>::lbl` 字重升级为 `FontKind::SansSemibold`，色值提亮为 `pk::HI` (`#E7E7E7`)；
     3) 行最右端追加 `18.0 × 20.0 px` 内联还原图标按钮 **`RevertField_<field_key>`**（图标 `ic::ROTATE_CCW`，悬停高亮并在状态栏提示源值对比 `"Revert to Prefab (<src_value_preview>)"`）；
     4) 在该属性行标签或空白区域单击右键弹出 `OpenMenu::PrefabFieldContext`，提供 `FieldCtx_RevertField ("Revert '<Label>' to Prefab")` 与 `FieldCtx_ApplyField ("Apply '<Label>' to Prefab")`。
   - **关键聚合键 UI 映射**：
     - 向量／四元数／颜色：整行对应单一键（`Pos_Row` ↔ `"transform.translation"`，`Rot_Row` ↔ `"transform.rotation"`，`Scale_Row` ↔ `"transform.scale"`，`OpenColor_Sprite` ↔ `"sprite.color"`）；修改任一分量即点亮整行蓝条。
     - 脚本组件 `scripts.<slot_id>`：组件头勾选框对应 `"scripts.<slot_id>.@enabled"`，脚本文件栏对应 `"scripts.<slot_id>.@script"`，下方动态导出属性逐行对应 `"scripts.<slot_id>.<js_field>"`，三者物理正交互不干扰。
     - 瓦片地图原子载荷键 **`"tilemap.cells"`**：在 `inspector_tilemap.rs` 底部渲染单行汇总栏 `TilemapCellsOverrideRow`（未覆盖时显示柔和灰字 `"Painted Cells: Matches Prefab"`；覆盖时亮起左 `3 px` 蓝条、显示 `"Painted Cells: Overridden"` 与右侧 `RevertField_tilemap.cells ("Revert Cells", 82×20 px)`），避免枚举成千上万稀疏瓦片坐标阻塞 UI。

### 3.2 实例根放置字段（`ROOT_PLACEMENT_KEYS`）专属反馈与子节点对比

为防止用户在场景中正常摆放多个 Prefab 实例（如 `Instance_Left` 放在 `X = -2.0`、`Instance_Right` 放在 `X = +2.0`）时被满屏伪差异干扰，或点 `Revert All` 时把所有实例叠回世界原点 `(0, 0, 0)`，对位置字段执行严格的根／子分流反馈：

| 对比维度 | 实例根节点（`instance_root_id == stable_id`，如 `100` / `200`） | 实例内部非根子节点（`instance_root_id != stable_id`，如 `101 Banner`） |
| :--- | :--- | :--- |
| **受保护放置键** | 3D/2D 根 `"transform.translation"`、UI 根 `"rect_transform.anchored_position"`（及层级 `"parent_id"`、`"sibling_index"`） | 无放置豁免，全部属于标准受控覆盖字段 |
| **常态视觉外观** | **零蓝色覆盖竖条、常规字重 `pk::TEXT`、无常态行尾 `[↺]` 按钮**；在 `Position` / `Anchored Pos` 标签旁渲染 `11 px` 柔和图钉图标 `<row>::placement_pin` (`ic::MAP_PIN`, `pk::MUTED`) | 一旦偏离源子节点局部坐标，立即亮起 **`3 px` `pk::PREFAB_BLUE` 蓝条 + 半粗体 `pk::HI` + 行尾 `RevertField_*` 按钮** |
| **顶栏 `Overrides (N)` 计数** | **不计入 `N`**（在 `diff_prefab_instance` 中标为 `[P]` 放置项；如 `T0` 根 `100` 位于 `(-2,0,0)` 且改名为 `"Instance_Left"` 时，`Overrides` 精确显示 **`1`** 而非 `2`） | 正常计入 `N`（标为 `[O]` 常规覆盖项） |
| **源变更同步与 `Revert All`** | **100% 保护保留当前场景摆放坐标**，不随源根移动或 `Revert Component (Transform)` / 默认 `Revert All` 归零 | 未覆盖时自动吸收源子节点新偏移（如 `T6` 右子节点 `201` 自动上移至 `Y = +0.75`）；执行 `Revert` 时还原回源局部坐标 |
| **显式归零入口** | 当且仅当根坐标 `!canon_eq(cur, src_origin)` 时，在该行**右键菜单**提供显式操作 **`FieldCtx_RevertRootOrigin ("Revert Position to Prefab Origin (0, 0, 0)")`** | 直接点击行尾 `RevertField_transform.translation` 或右键还原 |

### 3.3 同值比较（`canon_eq`）与同值覆盖自动消解即时反馈

编辑器提交属性修改或对账源资产时，严格按 IEEE-754 `-0.0 -> +0.0` 位级规范化判等（`canon_eq`，零模糊 `EPSILON`）与 `NormalizedEntityRef` 内部引用投影驱动 UI 即时反馈：

1. **未覆盖字段输入等价值短路（映射 `T2a`）**：
   - 在右实例子节点 `201` 上，向未覆盖的 `OrderInLayer`（当前源值 `0`）重新输入 `0` 回车，或向未覆盖的 `Position Y`（当前源值 `0.0`）输入 `"-0.0"` 回车：
   - 输入框规范化回显 `"0"`，底层返回 `NOOP_TRANSACTION_ID`；界面**不闪烁蓝色覆盖条、不生成行尾 `[↺]` 按钮、`Overrides (3)` 保持不变、`Undo` 栈长与 `scene_dirty` 零变化**。
2. **已覆盖字段手动输回源同值自动消解（映射 `T2b`）**：
   - 在右实例子节点 `201` 上，原本 `InspActiveToggle` 已被改为 `false`（带蓝条，`Overrides (3)`）；当用户手动点击勾选框将其改回与源一致的 `true`（或手动将已改红的 `Color` 改回源纯蓝 `#0000FF`）时：
   - **同一帧内**：组件值更新为 `true`，底层自动执行 `overridden_fields.remove("active")`，`InspActiveToggle` 旁的 **`3 px` 蓝色覆盖条与行尾还原钮立即熄灭消失**，顶栏徽标从 **`Overrides (3)` 即时跳变为 `Overrides (2)`**；
   - **单笔可逆保证**：该次“手动改回源值并消解覆盖键”作为 **1 笔完整事务**（保存旧值 `false` 与旧覆盖集 `{"active", "sprite.color"}`）压入撤销栈；随后按 `1` 次 `Ctrl+Z` 同时将勾选框退回 `false`、重新点亮蓝条并将徽标恢复为 `Overrides (3)`。
3. **跨实体引用字段的同值与异实例边界**：
   - 将 `103 UnitHud` 的 `first_selected` 重新指回本实例内部的 `104 ActionBtn` 时，经 `NormalizedEntityRef::InternalPeer(14)` 判定与源模板等值，自动消解覆盖蓝条；
   - 若误将左实例 `103` 的 `first_selected` 拖拽绑定到**右实例**的 `204 ActionBtn`，则投影为 `ExternalSceneEntity(204) != InternalPeer(14)`，立即点亮 `3 px` 蓝色覆盖条并在引用框旁标注外部跨实例提示。

---

## 4. 覆盖差异列表、四级还原入口、单次撤销与失效源恢复

### 4.1 `Overrides (N) ▾` 结构化差异列表浮层（`PrefabOverridesPopup`）

点击顶栏 `PrefabOverridesBtn` 切换 `OpenMenu::PrefabOverrides`，紧贴 `InspPrefabBanner` 下沿展开浮层（底色 `pk::POPOVER`，`1.0 px pk::FLOAT_BORDER` 描边，最大高度 `280.0 px`，超长时右侧显示 `3.0 px` 直角滚动条 `corner_radius: 0.0`）：

```text
+------------------------------------------------------------------+
| Overrides in 'Instance_Left' (4)                             [✕] |
| ---------------------------------------------------------------- |
| ▼ 📦 Instance_Left (Root · src #10)                              | <- PrefabOvrNode_100
|   • Name              "BannerUnit" → "Instance_Left"    [Revert] | <- PrefabOvrItem_100_name + PrefabOvrRevert_...
|   • Transform.Scale   (1, 1, 1) → (1.5, 1.5, 1)         [Revert] |
| ▼ 🖼 Banner (Child · src #11)                                    | <- PrefabOvrNode_101
|   • Sprite.Color      #0000FF → #FF0000                 [Revert] |
|   • Sprite.Order      0 → 5                             [Revert] |
| ---------------------------------------------------------------- |
| 📌 Root Placement (-2, 0, 0) preserved (not counted as override) | <- PrefabOvrPlacementNote (MUTED)
| [Revert All]                                       [Apply All…]  | <- PrefabPopupRevertAllBtn / ApplyAllBtn
+------------------------------------------------------------------+
```

1. **树形前序分组与双向定位**：
   - 按所属实例子树前序枚举所有存在 `[O]` 覆盖项的成员节点 `PrefabOvrNode_<stable_id>`；每个差异条目 `PrefabOvrItem_<stable_id>_<field_key>` 展示可读属性路径与 `源值摘要 → 当前实例值摘要`（新增组件标 `+ Added Component`，已删源组件标 `- Removed Component`）。
   - **点击行定位**：左键点击任意 `PrefabOvrItem_*` 主体区域，立即在 Hierarchy 选中对应成员实体（如从根 `100` 跳到子节点 `101`），展开目标组件折叠头并将对应属性行滚入 Inspector 视口中央。
   - **行内单条还原**：点击右侧 `PrefabOvrRevert_<stable_id>_<field_key> ("Revert")` 立即执行该项 `RevertPrefabField`（或组件级还原），该条目同帧从列表中移除且顶栏 `N` 同步递减；浮层保持展开以便连续审阅其余覆盖项（当最后 1 项还原归零时自动收起浮层）。
2. **放置保护注记与零覆盖空态**：
   - 当实例根放置偏移非零时，浮层底栏上方显示单行灰字 `PrefabOvrPlacementNote`（如 `"📌 Root Placement (-2, 0, 0) preserved"`），直观解释根坐标受保护不计入 `N`。
   - 当 `N == 0`（如 `T9` 打开 `LegacyV4Check`）时，顶栏按钮显示柔和态 `"Overrides (0)"`（`pk::MUTED`）；点击展开浮层显示 `"No property overrides — Instance matches Prefab"`（若源发生内存升级，副行显示 `"Upgraded in memory: schema v4 → v17 (disk file unchanged)"`）。

### 4.2 四级局部／整体还原与解构操作语义矩阵

| 级别与底层 `SceneOp` | 全部 UI 触发入口 | 精确作用范围与双实例／放置隔离保证 |
| :--- | :--- | :--- |
| **1. 字段级还原**<br/>`RevertPrefabField`<br/>`{ entity_bits, field_key }` | ① 属性行尾 `RevertField_<key>` (`[↺]`)；<br/>② 属性行右键 `FieldCtx_RevertField`；<br/>③ `Overrides` 浮层单行 `[Revert]`；<br/>④ 根坐标专属右键 `FieldCtx_RevertRootOrigin` | 仅从内存升级源提取该单字段（经 $\Phi_I^{\text{live}}$ 将内部引用重连至**本实例自身**对应子节点）写回并移除该键。**同组件其他已覆盖字段（如 `T3` 还原 `sprite.color` 时保留 `order_in_layer = 5`）、父子节点覆盖及同场景第 2 实例 `100%` 零触碰**。 |
| **2. 组件级三态还原**<br/>`RevertPrefabComponent`<br/>`{ entity_bits, component_key }` | ① 组件头 `⋮` 菜单顶部 `CompCtx_RevertComp ("Revert Component to Prefab")`；<br/>② 新增组件 `⋮` 菜单 `CompCtx_RemoveAddedComp ("Revert Added Component")`；<br/>③ 幽灵行 `RevertRemovedComp_<key> ("Revert")` | • 共有组件：一次性还原该组件全部字段并清空 `"K.*"`（如 `T4` 还原 `101` 的 `sprite` 同时恢复蓝与 `ord=0`，而根 `100.scale=1.5` 保留；**对实例根 `Transform / RectTransform` 执行时严格保留 `ROOT_PLACEMENT_KEYS` 不归零**）；<br/>• 新增组件／新增脚本槽：移除该组件并清除 `"K"`；<br/>• 已删源组件／脚本槽：从源重挂组件并经 $\Phi_I^{\text{live}}$ 重连内部引用。 |
| **3. 整实例还原**<br/>`RevertPrefabInstance`<br/>`{ instance_root_bits }` | ① 顶栏主钮 `PrefabRevertAllBtn ("Revert All")`；<br/>② `Overrides` 浮层底部 `PrefabPopupRevertAllBtn`；<br/>③ Hierarchy 右键 `Prefab ▸ Revert All`；<br/>④ 顶栏右侧 `PrefabRevertMenuBtn ("▾")` -> `PrefabRevertWithOriginItem` | • 默认 `Revert All`：补齐缺失源成员、保留外部附加普通子实体、清空本实例全树业务覆盖，**严格保留实例根放置坐标 `ROOT_PLACEMENT_KEYS` 与场景根 `"name"`（如 `"Instance_Left"` 留在 `X=-2.0`）**，同场 `Instance_Right` 零触碰；<br/>• 下拉次选项 `"Revert All + Reset Root Name & Origin"`：显式一并归零根坐标与恢复源根名。 |
| **4. 实例解构**<br/>`UnpackPrefabInstance`<br/>`{ instance_root_bits }` | ① 顶栏 `PrefabUnpackBtn ("Unpack")`；<br/>② Hierarchy 右键 `Prefab ▸ Unpack Prefab` | **在全部 4 种 `PrefabSourceState`（含失效源）下均启用**；剥离 $\mathcal{M}(I)$ 全成员的 `PrefabInstanceNode`，Hierarchy 恢复白色普通节点，全部当前物化组件与视口像素 `100%` 原地不变。 |

- **`Apply` 写回保护**：点击浮层 `PrefabPopupApplyAllBtn ("Apply All…")` 或组件／字段菜单 `Apply to Prefab` 时，展开内联确认行提示 `"Write overrides back to '<PrefabPath>'? Unoverridden fields on sibling instances in this scene will update immediately."`；确认后以当前 `SCENE_SCHEMA_VERSION` 原子写盘 `.prefab.ron` 并同帧执行 `reconcile_scene_prefabs` 同步同场其余实例。

### 4.3 连续交互合并、单次撤销重做（`Ctrl+Z / Ctrl+Y`）与 `Play / Stop` 隔离

1. **连续拖拽单事务合并与 `Escape` 零残留取消**：
   - 3D Transform Gizmo、2D `RectTool`、Inspector 轴向拖拽 `Scrub_*`、滑条拖拽 `Slider_*` 及拾色器 `OpenColor_*` 实时拖动期间，在按下首帧捕获 `(initial_record, initial_overridden_fields)`，拖动过程实时预览画面与 `3 px` 蓝色覆盖条（**`0` 次事务入栈**）；
   - 松手时对比首尾快照仅提交 **1 条合并事务**；拖动中途按 `Escape` 立即还原组件值与覆盖蓝条至按下前状态，撤销栈与 `scene_dirty` 保持不变。
2. **全部操作严格单步可逆与同帧零滞后刷新（映射 `T5.1..T5.4`）**：
   - 普通属性修改、同值消解（`T2b`）、单字段还原（`T3`）、单组件三态还原（`T4`）、整实例还原、`Unpack` 及实例根整树删除，每项操作均精确对应 **1 次 `Ctrl+Z` 撤销与 1 次 `Ctrl+Y` 重做**。
   - 每次 `apply / undo / redo` 在同一帧内串行完成 `update_hierarchy_order -> app.tick_edit_only() -> refresh_canvas_reference`，保证视口像素、Hierarchy 颜色、Inspector 数值、蓝色覆盖条与顶栏 `Overrides (N)` **同帧同步跳变，零 1 帧滞后**；整树删除后 `Undo` 经 `rebind_scene_entities` 无缝重绑历史句柄，连续多次 `Undo / Redo` 零 `UnknownEntity` 报错。
3. **`Play / Stop` 运行期隔离**：
   - `state.is_playing == true` 期间，顶栏 `PrefabRevertAllBtn`、`PrefabRevertMenuBtn`、`PrefabUnpackBtn`、浮层 `Revert / Apply`、组件菜单 `CompCtx_RevertComp` 与全部行尾 `RevertField_*` 统一置灰禁用，顶栏副提示显示 `"Prefab revert/apply disabled in Play Mode"`（`PrefabSelectAssetBtn` 与只读查看 `Overrides` 列表保持可用）。
   - 点击 `Stop` 退出运行态时，还原封存的编辑世界快照并对 `edit_transactions` 执行 `rebind_scene_entities`，若运行期间检测到外部 `.prefab.ron` 修改则立即消费 `pending_prefab_reload` 完成对账。

### 4.4 失效源四态容错与原地无损恢复（映射 `T8a / T8b / T8c`）

```text
失效源态 (T8a MissingAsset / T8b InvalidAsset, 宽栏 w = 320px):
+------------------------------------------------------------------+
| [⚠] Missing Prefab: BannerUnit.prefab.ron               [Select] | <- 琥珀色/红色警示头 (物化画面 100% 保留!)
| Using stored scene values · Revert & Apply disabled for safety.  |
| [Stored (2)]               [Re-scan]                    [Unpack] | <- Revert/Apply 禁用/替换为安全动作, Unpack 可用
+------------------------------------------------------------------+
```

当源 `.prefab.ron` 不可正常解析时，场景加载与视口渲染**绝不中断、绝不丢块变粉或消失**（100% 采用 `EntityRecord` 已存物化组件渲染），`InspPrefabBanner` 按 `PrefabSourceState` 切换为安全保护态：

| `PrefabSourceState` | 横幅色板与标题文案 | 覆盖徽标与属性编辑行为 | 按钮门控红线 | 原地无损恢复闭环 |
| :--- | :--- | :--- | :--- | :--- |
| **`MissingAsset`**<br/>（`T8a` 文件移走／删除） | 琥珀色 `pk::WARN`<br/>`"⚠ Missing Prefab: <filename>"` | 徽标改显 `"Stored (N)"`；允许继续编辑实例属性（离线新改键保守记入 `overridden_fields` 防恢复冲掉）；Console 按 `(guid, path)` 去重仅打 **1 条 `WARN`** | **禁用 `Revert` 与 `Apply`**；启用 **`PrefabRescanSourceBtn ("Re-scan")`** 与 **`PrefabUnpackBtn ("Unpack")`** | 将合法 `.prefab.ron` 放回原路径或恢复 `.meta` 后（`T8c`），文件监听或点击 `Re-scan` 自动重跑对账，**无需删重建实例即原地切回蓝色 `Resolved` 态并立即解锁全部 `Revert` 按钮**。 |
| **`InvalidAsset`**<br/>（`T8b` RON 截断语法损坏、环路或重复 GUID） | 红色 `pk::ERR`<br/>`"⊗ Corrupt Prefab: <filename>"` + 最多 2 行可读原因（含行列号） | 徽标显示 `"Stored (N)"`；拒绝读取损坏源，保持当前物化画面；Console 去重仅打 **1 条 `WARN`** | **严禁 `Apply`（防将残缺数据写坏源文件）与 `Revert`**；启用 `Select`、`Re-scan` 与 `Unpack` | 外部修复 `.prefab.ron` 语法保存后，热重载或点击 `Re-scan` 原地恢复 `Resolved` 且既有覆盖集 `100%` 完好保留。 |
| **`UnsupportedVersion`**<br/>（`found > max` 高版本源） | 琥珀色 `pk::WARN`<br/>`"⚠ Newer Schema (v{found} > v{max})"` | 徽标显示 `"Stored (N)"`；拒绝降级截断读取高版源 | **严禁 `Apply`（防低版编辑器抹除高版新字段）与 `Revert`**；启用 `Unpack` | 升级编辑器版本或切回兼容分支源资产后原地恢复 `Resolved`。 |

---

## 5. 键盘无障碍焦点环与 `200 px` 窄栏精确几何预算

### 5.1 键盘可达性、浮层纯键盘操作与无悬空返焦

1. **Inspector 确定性 `Tab / Shift+Tab` 顺序**：
   - 从面板顶至底依次遍历当前可见且启用的交互节点：`[InspLockBtn]` -> `[PrefabSelectRootBtn]` -> `PrefabSelectAssetBtn` -> `PrefabOverridesBtn` -> `PrefabRevertAllBtn` -> `PrefabRevertMenuBtn` -> `PrefabUnpackBtn` -> `[PrefabRescanSourceBtn]` -> 实体头（`InspActiveToggle` -> `[RevertField_active]` -> `InspEntityName` -> `[RevertField_name]` -> `InspStaticToggle` -> `InspTagPick` -> `InspLayerPick`）-> 各组件（`Fold_<Comp>` -> `CompMenu_<Comp>` -> 展开属性控件与已覆盖行的 `RevertField_<key>`）-> `[RevertRemovedComp_<key>]` -> `OpenAddCompBtn`。
   - **零幽灵焦点约束**：未覆盖属性行不挂载隐藏的 `RevertField_*` 节点；折叠收起的组件体内部节点不进入焦点序列；聚焦节点超出 `InspectorBody` 可视区时自动调整 `insp_scroll` 使其完整露出。
2. **`PrefabOverridesPopup` 纯键盘闭环**：
   - 聚焦 `PrefabOverridesBtn` 按 `Enter / Space` 打开浮层并将焦点置于首条差异行；
   - `↑ / ↓` 在差异行间移动；按 `Enter` 跳转选中对应子实体并聚焦目标组件字段；按 `Delete / Backspace`（或 `Tab` 至行尾 `[Revert]` 按 `Enter`）执行单条还原，焦点自动顺移至下一相邻差异行（最后一条还原完自动关闭浮层并返焦 `PrefabOverridesBtn`）；
   - 按 `Escape` 立即关闭浮层并将焦点精确归还 `PrefabOverridesBtn`。
3. **还原按钮自毁后的确定性焦点回退（防悬空焦点）**：
   - 当用户聚焦某属性行尾 `RevertField_<field_key>` 按 `Enter / Space` 执行还原时，因覆盖解除该按钮在同帧从 `UiTree` 销毁，焦点管理必须在同一帧将焦点自动回退至**同一属性行的主输入／选择控件**（如 `RevertField_sprite.color` -> `OpenColor_Sprite`，`RevertField_transform.scale` -> `Scrub_Scale_X`）；
   - 点击幽灵行 `RevertRemovedComp_<key>` 重挂源组件后，焦点自动移至刚恢复组件的折叠头 `Fold_<Comp>`。

### 5.2 三档宽度响应式与 `200 px` 极限窄栏像素级验算

```text
200px 极限窄栏 (如 880x640 布局下 Inspector 宽 w = 200.0px):
+----------------------------+  <- 外宽 200px; 顶栏左右 pad=[6,6], 可用净宽 188px
| ↳ Instance_Left     [Root↗]|  <- 子节点紧凑归属行 (可选, 20px 高)
| 📦 BannerUnit.pref…    [↗] |  <- 13(ic)+4+145(省略名)+4+22(Select图标钮) = 188px
| [Ovr(4)][Revert|▾] [Unpack]|  <- 48 + 4 + 54 + 2 + 18 + 4 + 56 = 186px <= 188px!
+----------------------------+
|▍[✓] [Banner     ] [ ] Stat |  <- 窄态实体头
| Tag [Untag▾] Lay [Default▾]|
|----------------------------|
|▍▾ ✥ Transform          [⋮] |
|  Pos 📌                    |  <- w < 230px 多轴行自动折为上下双子行 (section pad=[8,8], 净宽 184px)
|  [X -2.0] [Y 0.0 ] [Z 0.0] |  <- 3 轴均分 (184 - 2*4)/3 = 58.6px/框, 数值完整可读!
|▍ Scale             [🔒][↺] |  <- 子行 1: 左 8px 槽嵌 3px 蓝条 + 标签 + 锁比钮 + 18x20 [↺]
|  [X 1.5 ] [Y 1.5 ] [Z 1.0] |  <- 子行 2: 全宽 184px 三轴框零重叠
|----------------------------|
|▍▾ 🖼 Sprite Renderer    [⋮] |
|▍ Color  [████ #FF0000 ][↺] |  <- 单值行: 56(标签)+4+102(控件>=102px保底!)+4+18([↺]) = 184px!
|▍ Order  [5     ][-][+] [↺] |  <- Order 行: 56 + 4 + (54+4+22+4+22=106, 或紧凑 102) + 4 + 18 <= 184px
+----------------------------+
```

严格对齐上游规格 §2.3 与 `insp_widgets::compact_inspector_section` 的尺寸公式，三档宽度几何不变量锁定如下：

| 槽位与控件组 | 标准宽栏（`w >= 280 px`） | 紧凑中栏（`230 <= w < 280 px`） | **极限窄栏（`200 <= w < 230 px`）像素预算** |
| :--- | :--- | :--- | :--- |
| **顶栏 `InspPrefabBanner` 操作行** | 左右 `pad = [10, 10]`；完整文案 `"Overrides (4) ▾"` + `"Revert All"` + `"▾"` + `"Unpack"` | 左右 `pad = [8, 8]`；中等文案 `"Overrides (4)"` + `"Revert"` + `"▾"` + `"Unpack"` | 左右 `pad = [6, 6]`，**净宽 `188.0 px`**：`PrefabOverridesBtn ("Ovr (4)", 48 px)` + `4` + `PrefabRevertAllBtn ("Revert", 54 px)` + `2` + `PrefabRevertMenuBtn ("▾", 18 px)` + `4` + `PrefabUnpackBtn ("Unpack", 56 px)` = **`186.0 px <= 188.0 px`**；失效源态 `Stored(2) 60 + 6 + Re-scan 62 + 6 + Unpack 54 = 188.0 px`。 |
| **已覆盖单值属性行**（含 `3 px` 蓝条与 `[↺]`） | `section_body` `pad = [18, 12]`，标签 `96 / 76 px`，中部控件自适应 + 右侧 `18×20 px` `[↺]` | `section_body` `pad = [8, 8]`，标签 `68 px`，中部控件自适应 + `18×20 px` `[↺]` | `section_body` `pad = [8, 8]`，**净宽 `184.0 px`**：`3 px` 直角蓝条绘制于左侧 `8 px` 内边距区（`x = 2..5 px`，**占 `0 px` 内容流宽度**）+ 标签 `56.0 px` + `4.0 px` + **中部输入／色块／下拉区 `102.0 px`（满足 `>= 102 px` 硬下限）** + `4.0 px` + 行尾 `RevertField_*` (`18.0 × 20.0 px`) = **`184.0 px`**。 |
| **多轴向量行**（`Pos / Rot / Scale`、`RectTransform` 双轴） | 单行水平排列标签 + `X / Y / Z` | 单行水平排列（`68 px` 标签 + 紧凑三轴） | **`w < 230 px` 自动拆分为上下双子行**：上子行（`20 px`）放左 `3 px` 蓝条（或根 `📌`）+ 标签 + `[🔒]` + 右端 `18×20 px` `RevertField_*`；下子行（`24 px`）全宽 `184 px` 三等分 `X / Y / Z`（每框 `58.6 px`），零挤压零重叠。 |
| **差异浮层 `PrefabOverridesPopup`** | 宽 `(w - 16).min(300)`，单行展示 `字段 · 旧 → 新 · [Revert]` | 宽 `w - 12`，双行条目 | 宽 **`192.0 px`**（左右各留 `4 px` 边距，严守 `rect.right <= outer.right`）：每条差异采用紧凑上下双行（上行字段名 + 右侧 `18×18 px` `[↺]`，下行 `旧值 → 新值` 省略回显）；底栏 `Revert All (86 px) + 6 + Apply All (86 px) = 178 px <= 180 px`。 |

---

## 6. 映射到 `T0–T9` 的全链路界面操作走查矩阵（`PF-00 ~ PF-10`）

下游实现与批次验收在 `crates/me-editor/src/headless_prefab_overrides.rs`（`me-editor --nographics --verify-prefab-overrides <tmp_dir>`）中逐项执行以下走查步骤，1:1 映射上游规格 §4.2 的 `T0–T9` 定量真值与双分辨率采样点（所有截图与 `summary.json` 统一写入 `tmp/docs-artifacts/testing-batches/prefab-instance-overrides/`，严禁写入 `docs/`）：

| 走查编号 | 映射上游步骤 | 面板与操作序列（含双实例切换与 `200 px` 窄栏） | Inspector / Hierarchy 界面预期真值与 `undo / redo / dirty` | 视口关键采样点 RGB 联动核验（`720p` & `768p`） |
| :--- | :--- | :--- | :--- | :--- |
| **`PF-00`** | **`T0`**<br/>初始加载与双实例切换基线 | 1. 打开 `DualInstances.mscene.ron`；<br/>2. 选中左根 `100 ("Instance_Left")` 核查顶栏与 `Transform`；<br/>3. 切换至左子节点 `101 ("Banner")`，再直接切换至右同名子节点 `201 ("Banner")` 与右根 `200 ("Instance_Right")`。 | • Hierarchy 中 `100..104` 与 `200..204` 全呈蓝色 Prefab 图标；<br/>• `100` 与 `200` 顶栏均显示 `BannerUnit.prefab.ron` 与 **`Overrides (1)`**（仅 `InspEntityName` 带 `3 px` 蓝条）；`Pos_Row` `(-2,0,0)` / `(+2,0,0)` 显示柔和锚点 `📌` 且**无蓝条、无常态 `[↺]`**；<br/>• `101`、`201`、`103..104`、`203..204` 自身字段 **0 蓝条**（内部 `UiCanvas/UiNavigation` 引用零伪差异）；`0 / 0 / false`。 | 左／右中心 `P_L_Center, P_R_Center = (0,255,255)` 青；主体 `(0,0,255)` 蓝；双侧 HUD `(255,0,255)` 品红。 |
| **`PF-01`** | **`T1`**<br/>双实例异化编辑与拖拽合并 | 1. 选中 `101`：通过 `OpenColor_Sprite` 设纯红 `(1,0,0,1)`，输入 `OrderInLayer = 5`；<br/>2. 点 `PrefabSelectRootBtn ("Root ↗")` 跳回 `100`，拖拽 `Scrub_Scale` 至 `(1.5, 1.5, 1.0)` 松手；<br/>3. 切换至右子节点 `201`：设颜色纯绿 `(0,1,0,1)`，取消勾选 `InspActiveToggle` (`false`)；<br/>4. 在 `101` 与 `201` 间来回切换核查。 | • 左实例顶栏显示 **`Overrides (4)`**：`100` 的 `Name`、`Scale_Row` 与 `Fold_Transform` 亮 `3 px` 蓝条，`101` 的 `Fold_Sprite`、`Color`、`OrderInLayer` 亮蓝条与 `[↺]`；连续拖拽 `Scale` 仅入栈 1 笔；<br/>• 切到 `201` 同帧切换为 **`Overrides (3)`**：`InspActiveToggle` 与 `Color` 亮蓝条，`OrderInLayer = 0` 无蓝条；`5 / 0 / true`。 | 左中心被 `ord=5` 压盖变红 `(255,0,0)`，左翼 `P_L_Wing` 扩宽变红；右中心与主体因 `201` 隐藏变黑 `(0,0,0)`，右 `P_R_Hud` 仍保持品红 `(255,0,255)`。 |
| **`PF-02`** | **`T2a` & `T2b`**<br/>同值短路与输回源值自动消解 | 1. （`T2a`）保持选中 `201`，在 `OrderInLayer` 输入 `"0"` 回车，在 `Scrub_Pos_Y` 输入 `"-0.0"` 回车；<br/>2. （`T2b`）在 `201` 上点击勾选 `InspActiveToggle` 改回 `true`。 | • `T2a`：回显 `"0"`，**无蓝条闪烁、`Overrides (3)` 与栈长 `5 / 0 / true` 完全不变**；<br/>• `T2b`：勾选同帧 **`InspActiveToggle` 的 `3 px` 蓝条与 `[↺]` 立即熄灭消失**，顶栏由 **`Overrides (3)` 即时减为 `Overrides (2)`**，仅留 `Color` 蓝条；栈长变为 `6 / 0 / true`。 | `T2a` 像素不变；`T2b` 右精灵恢复显示：`P_R_Center = (0,255,255)` 青，`P_R_Body = (0,255,0)` 绿。 |
| **`PF-03`** | **`T3`**<br/>单字段精准还原与跨实例隔离 | 切回左子节点 `101`，点击 `Color` 行尾内联按钮 **`RevertField_sprite.color`**（或展开 `PrefabOverridesPopup` 点击 `Sprite.Color` 行的 `[Revert]`）。 | • `101` 的 `Color` 恢复纯蓝且该行蓝条与 `[↺]` 同帧消失；<br/>• **同组件的 `OrderInLayer = 5` 蓝条、左根 `100` 的 `Scale = 1.5` 蓝条完好保留**，左顶栏变为 **`Overrides (3)`**；<br/>• 右实例 `201` 的纯绿覆盖与 `Overrides (2)` 零变化；`7 / 0 / true`。 | `P_L_Center` 与 `P_L_Body`、`P_L_Wing` 变纯蓝 `(0,0,255)`（`ord=5` 仍压盖青色 `Crest`）；右 `P_R_Body` 仍为纯绿 `(0,255,0)`。 |
| **`PF-04`** | **`T4`**<br/>整组件还原与根缩放保留 | 保持选中 `101`，点击 `Sprite Renderer` 组件头右侧 `CompMenu_Sprite ("⋮")` -> 点击置顶项 **`CompCtx_RevertComp ("Revert Component to Prefab")`**。 | • `101` 的 `OrderInLayer` 恢复 `0`，`Fold_Sprite` 组件头及内部全部 `3 px` 蓝条彻底清空（`101` 覆盖集归 `∅`）；<br/>• 父根 `100` 的 `Scale = (1.5,1.5,1)` 与 `Name` 保留，左顶栏变为 **`Overrides (2)`**；右实例仍为 `Overrides (2)`；`8 / 0 / true`。 | `P_L_Center` 重新露出顶层 `Crest` 纯青 `(0,255,255)`，`P_L_Wing` 仍为纯蓝 `(0,0,255)`。 |
| **`PF-05`** | **`T5.1 .. T5.4`**<br/>连续单步 `Undo / Redo` 同帧同步 | 依次按 `Ctrl+Z`（`T5.1`）-> `Ctrl+Z`（`T5.2`）-> `Ctrl+Y`（`T5.3`）-> `Ctrl+Y`（`T5.4`）。 | • 左顶栏计数与属性行蓝条每步同帧零延迟跳变：`Overrides (3)` [`ord=5` 蓝条亮] -> `Overrides (4)` [`Color=RED` 蓝条亮] -> `Overrides (3)` -> `Overrides (2)`；<br/>• 栈长依次为 `7/1 -> 6/2 -> 7/1 -> 8/0`，右实例全程稳定不变。 | `P_L_Center` 依次跳变：蓝 `(0,0,255)` -> 红 `(255,0,0)` -> 蓝 `(0,0,255)` -> 青 `(0,255,255)`。 |
| **`PF-06`** | **`T6` & `T7`**<br/>源 Prefab 演进传播、保存重开与定位 | 1. 更新源 `BannerUnit.prefab.ron` 的 `11.color = YELLOW` 且 `11.pos = (0, +0.75, 0)` 触发重载对账（`T6`）；<br/>2. 点击 `PrefabSelectAssetBtn ("Select")` 验证 Project 面板定位不丢实例 Inspector；<br/>3. 执行 `Ctrl+S` 保存并重新打开场景（`T7`）。 | • `T6`：左 `101` 未覆盖的 `Color` 与 `Pos` 同步变为黄与 `+0.75`（仍 `0` 蓝条），左根 `Scale=1.5` 与放置 `(-2,0,0)` 保留；右 `201` 的 `Pos` 同步变为 `+0.75`（无蓝条），而已覆盖的 **`Color = GREEN` 蓝条严格保留**；<br/>• 点 `Select` 高亮资产且 Inspector 仍停留在当前实体；<br/>• `T7` 重开后双实例状态 100% 一致，栈与脏标为 `0 / 0 / false`。 | `P_L_Body, P_L_Upper = (255,255,0)` 黄；`P_R_Body, P_R_Upper = (0,255,0)` 绿；`P_L_Center, P_R_Center = (0,0,0)` 黑；Editor 与无 `.prefab.ron` 的 Player 像素 `max_abs_diff == 0`。 |
| **`PF-07`** | **`T8a .. T8c`**<br/>失效源容错门控与原地恢复 | 1. （`T8a`）移走 `BannerUnit.prefab.ron` 触发重扫；<br/>2. （`T8b`）写入截断损坏 RON 触发重扫；<br/>3. （`T8c`）放回合法 `.prefab.ron` 点击 `PrefabRescanSourceBtn ("Re-scan")`。 | • `T8a / T8b`：视口画面像素零丢失；Hierarchy 图标变琥珀／红，Console 去重仅记 1 条 `WARN`；顶栏显示 `Missing / Corrupt Prefab` 与 **`Stored (2)`**，**`Revert`、`Apply` 及行尾 `[↺]` 全部置灰禁用，而 `Unpack` 与 `Re-scan` 保持启用**；<br/>• `T8c`：无需重建实体，双实例同帧原地切回蓝色 `Resolved`、`Overrides (2)` 并重新激活全部 `[↺]` 与 `Revert`。 | `T8a`、`T8b`、`T8c` 全程 10 个采样点 RGB 与 `T7` 逐像素 `0` 误差恒等。 |
| **`PF-08`** | **`T9a & T9b`**<br/>旧版 `v4` 源零伪差异与零写盘 | 打开 `LegacyV4Check.mscene.ron` 检视 `400..403`（尤其 `403 LegacyBtn` 的 `Focused Color`），展开 `PrefabOverridesPopup`；再拖入新实例 `500..503` 至 `(+2,0,0)`。 | • `400..403` 顶栏显示 `v4 → v17 mem` 与 **`Overrides (0)`**，`UiButton` 的 `Focused` 色块无任何伪覆盖蓝条，浮层显示 `"No property overrides"`，`0 / 0 / false`；<br/>• 新实例 `500` 根 `Pos (+2,0,0)` 显示 `📌` 放置标且 **`Overrides (0)`**；磁盘 `LegacyV4Unit.prefab.ron` SHA-256 零变化。 | 旧源按钮组件与新实例画面正常渲染，零异常告警。 |
| **`PF-09`** | **拓扑锁定、组件增删三态与 `Unpack`** | 1. 选中子节点 `101` 按 `Delete` 验证拓扑保护提示；<br/>2. 在 `101` 上 `Add Component` 新增可选组件验证 `+ Added` 微章与 `CompCtx_RemoveAddedComp` 还原，移除源组件验证底部幽灵行 `[Revert]` 重挂；<br/>3. 对右根 `200` 点击 `PrefabUnpackBtn ("Unpack")` 后按 `Ctrl+Z`。 | • 子节点 `Delete` 被安全拦截并给出隐藏／解构提示；<br/>• 新增组件亮 `+ Added`、删除源组件出 `PrefabRemovedComp_*` 幽灵行，点击还原与 `Ctrl+Z` 均单步闭环；<br/>• `Unpack` 后 `200..204` 顶栏消失、Hierarchy 变白、画面不变，按 1 次 `Ctrl+Z` 完整恢复蓝色链接与 `Overrides (2)`。 | 解构与撤销前后视口像素 `100%` 恒等。 |
| **`PF-10`** | **`200 px` 窄栏、纯键盘与 `Play/Stop`** | 1. 将窗口切至 `880×640`（Inspector 宽 **`w = 200.0 px`**），选中 `T1` 态下的 `100` 与 `101`，并展开 `PrefabOverridesPopup`；<br/>2. 用 `Tab`、`Enter`、`↑/↓`、`Esc` 操作浮层与行尾 `[↺]`；<br/>3. 点击 `Play` 验证禁用态，点击 `Stop` 后执行 `Ctrl+Z`。 | • **`w = 200 px` 几何硬断言**：顶栏四按钮总宽 `186 px <= 188 px`，单值覆盖行输入框宽 `>= 102 px`，`Pos / Scale` 自动折为双子行，浮层宽 `192 px` 不越右界，全树可交互控件两两零重叠且 `hit_test(center)` 100% 命中自身；全部 `<= 4 px` 色条 `corner_radius == 0.0`；<br/>• `[↺]` 回车还原后焦点回退主输入控件无悬空；`Play` 期还原按钮置灰，`Stop` 后 `Ctrl+Z` 正常生效。 | 窄栏缩放与 `Play/Stop` 往返后编辑态视口采样与撤销栈零漂移。（原生窗口手工拖拽分割条至 `200 px` 及真实 `Project` 双击交互归入批次桌面复验项 `PF-DESK-01`）。 |
