# Prefab 实例字段差异、局部还原与源变更传播规格

- **文档路径**：`docs/designs/prefab-instance-overrides.md`
- **关联任务**：`task_25fbabac`
- **状态**：Approved Specification（供程序实现、界面走查与批次验收执行）
- **上游对齐基线**：`scripts/check-arch.py` · `scripts/check-frost-asset-meta.py` · `crates/me-asset/src/meta.rs` · `crates/me-scene/src/{format.rs, record_keys.rs, transaction.rs, canvas_transaction.rs, removed_entity.rs}` · `crates/me-editor/src/{scene_ops.rs, asset_db.rs, inspector_panel.rs}`
- **写作准则**：ASD-STE100（主动语态、单一职责短句、术语一致、零歧义）

---

## 0. 设计目标与跨模块单一真值口径

本规格基于仓库现有 `PrefabAsset` 与 `EntityRecord` 序列化管线，废除按节点名称匹配的 `PrefabOverride.target_name` 脆弱模型，定义三层稳定身份、受控覆盖字段白名单、相同值自动消解、按字段／按组件／整实例单事务还原与撤销重做、源 Prefab 演进传播、失效源四态容错、旧版源只读内存迁移，以及同场景双实例 `T0–T9` 定量真值与历史归档回归规程。

全篇强制锁定以下六项跨章统一契约：
1. **双写物化落盘模型**：场景 `EntityRecord` 始终保存合并后的完整物化组件数据，同时在末尾挂载可选 `prefab_link: Option<SerializedPrefabLink>`（内含 `source: PrefabSourceRef`、`instance_root_id`、`source_entity_id` 与升序 `overridden_fields: BTreeSet<String>`）。独立 `me-player` 直接消费 `.mscene.bin` 物化数据，运行期零 `.prefab.ron` 依赖。
2. **三层正交身份**：源资产以 `.prefab.ron.meta` 的 `AssetGuid` 为主身份（路径为重定位回退）；子对象以 `(instance_root_id, source_entity_id)` 双键 1:1 映射（彻底免疫节点改名与同名兄弟冲突）；受控属性以 EBNF 点分路径 `PrefabFieldId` 唯一寻址。
3. **实例根放置保护集（`ROOT_PLACEMENT_KEYS`）**：实例根节点（`instance_root_id == record.stable_id`）的 `"parent_id"`、`"sibling_index"`、`"transform.translation"`（及 UI 根 `"rect_transform.anchored_position"`）作为场景放置固有属性，**不记入常规 `overridden_fields`**，在源变更同步、`RevertPrefabComponent` 与默认 `RevertPrefabInstance` 中严格保留不变，仅在显式单字段还原（`Revert Position to Prefab Origin`）时归零。
4. **拓扑与组件边界统一**：支持全部 33 类持久化组件的字段级覆盖与**可选单实例组件 `K`（及脚本槽 `scripts.<slot_id>`）的组件级增删三态还原**；首版**锁定实例侧内部实体层级拓扑**（禁止在实例内部直接删除、新增或改挂非根源子实体，需先编辑源 Prefab 或执行 `Unpack Prefab`），但源 `.prefab.ron` 自身增删子节点时由对账器自动同步。
5. **同值零冗余不变量**：采用 IEEE-754 `-0.0 -> +0.0` 位级精确判等（`canon_f32_bits` / `canon_f64_bits`，禁用模糊 `EPSILON`）与 `NormalizedEntityRef` 局部投影；当源资产在线可解析时，字段 $f \in \text{overridden\_fields}$ 当且仅当 $\neg\text{canon\_eq}(V_{\text{inst}}(f), V_{\text{src}}(f))$（手动输回源值或源离线改至同值时自动消解）。
6. **架构行数门禁**：严守 `scripts/check-arch.py` 的单文件 `<= 600` 行软上限；`crates/me-scene/src/{format.rs, transaction.rs}` 与 `crates/me-editor/src/{scene_ops.rs, asset_db.rs}` 禁止继续堆叠业务逻辑，全部新增代码拆入独立子模块。

---

## 1. Prefab 三层稳定身份体系、受控覆盖字段范围与相同值比较契约

### 1.1 模块切分与代码行数预算

| 所属 Crate | 模块路径 | 行数预算 | 核心职责与隔离边界 |
| :--- | :--- | :---: | :--- |
| `me-asset` | `crates/me-asset/src/meta.rs`（修改） + `src/prefab_index.rs`（新增） | 各 `<= 360` 行 | 新增 `ImporterKind::Prefab`（兼容历史 `Raw` 侧车）；实现零 ECS、零 `serde_json` 的 `PrefabAssetIndex`（GUID 优先 + 路径回退） |
| `me-scene` | `crates/me-scene/src/prefab_instance.rs`（新增） | `<= 480` 行 | 定义 `PrefabSourceRef`、`SerializedPrefabLink`、`PrefabInstanceNode`、`PrefabSourceState`、`PrefabSourceRegistry`；实现整棵子树导出、同场多实例独立 `SceneRecordId` 分配与 20 处内部引用封闭重映射 |
| `me-scene` | `crates/me-scene/src/prefab_diff.rs`（新增） | `<= 520` 行 | 定义 `PrefabFieldId` EBNF、`ROOT_PLACEMENT_KEYS`、`canon_eq`、`NormalizedEntityRef`、`diff_prefab_instance`、`upgrade_prefab` 与 `reconcile_scene_prefabs` |
| `me-scene` | `crates/me-scene/src/prefab_transaction.rs`（新增） + `src/removed_entity.rs`（修改） | `<= 560` / `<= 260` 行 | 实现普通编辑覆盖自动联动、4 类 Prefab `SceneOp` / `InverseOp`、$\Phi_I^{\text{live}}$ 实时句柄重映射与整树删除 `Undo` 重绑 |
| `me-scene` | `crates/me-scene/src/format/legacy/v{N}.rs`（新增） | `<= 180` 行 | 参数化 `N -> N + 1`（当前基线 `16 -> 17` / `MSCENE16 -> MSCENE17`）历史二进制归档无损升级 |
| `me-editor` | `crates/me-editor/src/{prefab_ops.rs, inspector_prefab.rs, headless_prefab_overrides.rs}`（新增） | 各 `<= 480` 行 | 子树 `Save As Prefab` 就地转实例、Inspector 顶栏与 `200px` 窄栏覆盖 UI、连续拖拽合并、`Play/Stop` 重绑及 `--verify-prefab-overrides` |
| `scripts` | `scripts/check-frost-asset-meta.py`（修改） | `<= 150` 行 | 在 `assets/` 原生资产检查中纳入 `.prefab.ron` 与非空 `.prefab.ron.meta` 成对校验 |

---

### 1.2 三层稳定身份与多实例内部引用封闭重映射

#### 1.2.1 核心持久化与运行态数据结构

```rust
// crates/me-scene/src/prefab_instance.rs
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
pub struct PrefabSourceRef {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub guid: Option<AssetGuid>,   // 主身份：来自 .prefab.ron.meta 的非零 128-bit UUID
    #[serde(default)]
    pub path: String,              // 辅助路径提示：规范化 `/` 分隔工程相对路径
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
pub struct SerializedPrefabLink {
    pub source: PrefabSourceRef,
    pub instance_root_id: u64,     // 所属实例根实体的场景 stable_id（根自身满足 instance_root_id == record.stable_id）
    pub source_entity_id: u64,     // 对应 PrefabAsset.entities 中源节点的 stable_id
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub overridden_fields: BTreeSet<String>, // 升序去重的规范化字段/组件路径键
}

#[derive(Component, Clone, Debug, PartialEq, Eq)]
pub struct PrefabInstanceNode {
    pub source: PrefabSourceRef,
    pub instance_root_id: u64,
    pub instance_root: Entity,     // 运行态实时实例根 Entity 句柄（随 Undo / Stop 自动重绑）
    pub source_entity_id: u64,
    pub overridden_fields: BTreeSet<String>,
    pub source_state: PrefabSourceState,
}
```

#### 1.2.2 源资产四级解析优先级与多节点子树导出规则

1. **`PrefabAssetIndex::resolve` 优先级**：
   - **P1（GUID 唯一命中）**：`source.guid == Some(g)` 命中唯一合法 `.prefab.ron`，即使文件已重命名或跨目录移动仍精确绑定（打开不置脏，显式保存场景时刷新 `path`）；若多个 `.meta` 冲突同一 `g`，报 `InvalidAsset("Duplicate Prefab AssetGuid")`。
   - **P2（无 GUID 路径命中）**：`source.guid == None` 时按安全工程内相对 `path` 绑定，下次显式保存补齐 `guid`。
   - **P3（丢失原 `.meta` 后的路径回退）**：`g` 在全库不存在，但 `source.path` 指向唯一合法 `.prefab.ron` 时回退绑定并输出单次诊断。
   - **P4（缺失／损坏）**：双通道均未命中或文件损坏时转入 `MissingAsset / InvalidAsset / UnsupportedVersion` 容错态，100% 保留场景物化组件与原 `SerializedPrefabLink`。
2. **多节点子树导出（升级 `save_selected_as_prefab`）**：
   - 先固化整场 `SceneRecordId`，沿 `ParentEntity` 按前序及 `sibling_sort_key` 收集整棵子树（`entities[0]` 固定为根，写入 `.prefab.ron` 时根 `parent_id = None, sibling_index = 0, translation = [0,0,0]`，UI 根 `anchored_position = [0,0]`）；
   - 子树内部跨节点引用原样保留；指向子树外部场景实体的引用在 `.prefab.ron` 中裁剪为 `Unassigned`（动画绑定移除外部槽），同时在原场景就地转换的实例上保留该外部绑定并记入 `overridden_fields`；
   - 先写 `.prefab.ron.meta`（`ImporterKind::Prefab`）再原子写 `.prefab.ron`，同一事务将原场景子树转为关联实例且视觉位姿零跳变。

#### 1.2.3 同场多实例独立 ID 分配与 20 处内部引用封闭重映射

实例化或复制粘贴 Prefab 实例时，基于全场景已占用 `SceneRecordId` 与 `Missing(id)` 集合分配全新双射 `local_id_map: src_id -> dst_id`，重写非根 `parent_id` 及全部 **20 类跨实体引用槽位**：
- `UiCanvas`：`camera_binding`、`first_selected`（2 处）；
- `UiNavigation`：`select_on_up / down / left / right`（4 处）；
- `ScrollRect`：`viewport`、`content`（2 处）；
- `UiInputField`：`text_entity`、`placeholder_entity`（2 处）；
- `UiSlider`：`fill_rect`、`handle_rect`、`target_graphic`（3 处）；
- `UiToggle`：`group`、`graphic`、`target_graphic`（3 处）；
- `UiDropdown`：`caption_text`、`caption_image`、`target_graphic`（3 处）；
- 动态集合：`AnimationPlayer2D.bindings[*].target` 与 `ScriptSlot.fields[*]` 中的 `ScriptFieldValue::EntityRef`。

比较差异时，上述引用统一投影为 `NormalizedEntityRef`（指向同一 `instance_root_id` 内成员时归一为 `InternalPeer(target.source_entity_id)`，指向实例外实体时归一为 `ExternalSceneEntity(record_id)`），保证双实例内部自引用互不串线且相对源模板 **0 误报差异**。

---

### 1.3 受控覆盖字段语法（`PrefabFieldId`）与纳入／排除边界

#### 1.3.1 规范化路径键语法（EBNF）

```ebnf
prefab_field_key = "name" | "tag" | "active" | "layer" | "is_static" | "parent_id" | "sibling_index"
                 | "transform.translation" | "transform.rotation" | "transform.scale"
                 | component_prefix "." field_ident
                 | component_prefix                                  (* 可选组件级增删存在性键 *)
                 | "animation_player_2d.bindings." slot_u32
                 | "scripts." slot_u32 [ "." ( "@enabled" | "@script" | js_field_ident ) ]
                 | "tilemap.cells" ;
```

- **正交无冲突保证**：`me-script` 字段标识符禁止 `@` 字符，故 `scripts.<slot_id>.@enabled` 与 `scripts.<slot_id>.@script` 同任意导出字段 `scripts.<slot_id>.<field_name>` 100% 物理正交。
- **聚合键粒度**：向量／四元数／颜色数组（如 `transform.scale`、`sprite.color`）作为单一字段键；Sprite 与脚本资产三元组聚合为单一键（`sprite.sprite`、`ui_image.sprite`、`particle_system_2d.sprite`、`scripts.<slot_id>.@script`）；粒子曲线／渐变与碰撞体形状作为内聚复合单键。

#### 1.3.2 受控字段白名单与明确排除边界总表

| 分类 | 覆盖对象范围 | 规则与粒度契约 |
| :--- | :--- | :--- |
| **完全纳入（字段级 + 组件级）** | 实体头（`name, tag, active, layer, is_static`）、`transform.*`、`rect_transform.*`、`mesh.*` (20 项)、`camera.*`、`dir_light.*`、`point_light.*`、`sprite.*`、`ui_canvas.*`、`canvas_scaler.*`、`ui_image.*`、`ui_text.*`（含字体扩展槽）、`ui_button.*`、`ui_rect_mask_2d.*`、`ui_scroll_rect.*`、`ui_input_field.*`、`ui_navigation.*`、`layout_group.*`、`layout_element.*`、`content_size_fitter.*`、`ui_slider.*`、`ui_toggle.*`、`ui_toggle_group.*`、`ui_dropdown.*`、`rigid_body_2d.*`、`collider_2d.*`、`light_2d.*`、`shadow_caster_2d.*`、`particle_system_2d.*`、`animation_player_2d.*`、`scripts.<slot_id>.*`、`grid_2d.*`、`tilemap_collider_2d.*`、`tilemap.{enabled, sorting_layer, order_in_layer, color, light_mode}` | 全部支持单字段覆盖、单字段 `RevertPrefabField`、按组件 `RevertPrefabComponent`（含可选组件增删三态）及整实例 `RevertPrefabInstance` |
| **原子载荷级纳入** | `Tilemap` 稀疏瓦片块数据（`SerializedTilemap.{tiles, chunks}`） | 统一归入单一原子键 **`"tilemap.cells"`**（判等前执行 `canonicalize()` 比对有效格 `tile_guid`），排除逐格 UI Diff，支持整层瓦片一键还原 |
| **实例根放置保护** | 实例根 `ROOT_PLACEMENT_KEYS` = `{"parent_id", "sibling_index", "transform.translation"}`（UI 根含 `"rect_transform.anchored_position"`） | 标记 `is_root_placement = true`，不记入 `overridden_fields`，免疫源传播与常规组件／整实例还原，支持右键单字段显式归零 |
| **首版明确锁定／排除** | ① 实例内部直接增删源子实体或改挂非根子节点 `parent_id / sibling_index`；<br/>② 嵌套 Prefab / Prefab Variant；<br/>③ 未进入 `EntityRecord` 的实验性运行时组件（`RigidBody3D`, `AudioSource` 等） | ① `TransactionLog::dry_run` 返回 `CannotDeletePrefabChildMember` / `PrefabTopologyLocked`（隐藏子节点用 `active = false`，解构先 `Unpack`）；② 导出时内层展平；③ 不参与序列化与对比 |

---

### 1.4 相同值（Same-Value）比较与同值覆盖自动消解真值表

1. **确定性规范化判等（`canon_eq`）**：
   - 写前拦截非有限浮点数（`!v.is_finite()`）；有限浮点数先将 `-0.0` 归一为 `+0.0`（`0x0000_0000`），再按 `to_bits()` 精确位比较（严禁 `EPSILON` 近似）。
   - 比较前先运行 `RectTransform::normalized()`、`UiSlider::normalize_values()`、`UiDropdown::normalize_values()`、`SortingLayerMask2D::canonicalized()`、双端非空 `AssetGuid` 比对（忽略 `path` 字符串差异）及 `NormalizedEntityRef` 投影。
2. **四种时机下的同值状态转移表**：

| 触发时机 | 前置条件 | 字段值与 `overridden_fields` 行为 | `TransactionLog` / `scene_dirty` |
| :--- | :--- | :--- | :--- |
| **T1：首次同值输入** | `canon_eq(new_val, cur_inst_val) == true` | 值与 `overridden_fields` 均保持不变（如输入 `-0.0` 对应当前 `0.0`） | 返回 `NOOP_TRANSACTION_ID`，**0 入栈、不置脏** |
| **T2：在线改回源同值** | `new_val != cur_inst_val`，源在线且 `canon_eq(new_val, V_src) == true` | 写入 `new_val`，并在同一事务内自动执行 **`overridden_fields.remove(key)`** 消解幽灵覆盖 | 单笔事务同存旧值与旧覆盖集，支持 `Ctrl+Z` 恢复，`scene_dirty = true` |
| **T3：源失效期离线编辑** | `new_val != cur_inst_val`，源处于 `Missing / Invalid / Unsupported` | 写入 `new_val`，保守执行 `overridden_fields.insert(key)` 防恢复时被旧源冲掉 | 正常入栈并置 `scene_dirty = true` |
| **T4：场景打开／源变更对账** | 源在线，传播未覆盖字段后复核现存 `key ∈ overridden_fields` | 若源离线也改到了同值使 `canon_eq(V_inst, V_src_new) == true`，自动从内存 `overridden_fields` 消解 `key` | 仅在物化有效值发生实质变化时置 `scene_dirty = true` |

---

## 2. 局部还原单事务模型、撤销重做、运行态恢复与编辑器交互契约

### 2.1 四类 Prefab `SceneOp` 与内部引用实时重映射（$\Phi_I^{\text{live}}$）

在 `crates/me-scene/src/transaction.rs` 与 `prefab_transaction.rs` 定义只读模板资源 `PrefabSourceRegistry`（存放已执行 `upgrade_prefab` 的源模板）及四类原子操作：

| `SceneOp` 原语 | 正向执行语义与隔离范围 | 配对 `InverseOp` 与 `Undo / Redo` 保证 |
| :--- | :--- | :--- |
| `RevertPrefabField { entity_bits, field_key }` | 要求 `source_state == Resolved`；仅从源对应节点提取单一 `field_key`（经 $\Phi_I^{\text{live}}$ 重映射内部实体引用）写回并移除该覆盖键；**同组件其余已覆盖字段与同场其他实例 100% 不变** | `RestorePrefabNode(Box<PrefabNodeSnapshot>)`：单次 `Ctrl+Z` 同步恢复原字段值与原 `overridden_fields` |
| `RevertPrefabComponent { entity_bits, component_key }` | 要求 `source_state == Resolved`；完成“共有组件重置 / 实例新增组件移除 / 实例已删源组件重挂”三态还原并清空 `"K"` 与 `"K.*"`（对实例根执行 `"transform"` / `"rect_transform"` 时严格保护 `ROOT_PLACEMENT_KEYS` 不变；支持单槽 `"scripts.<slot_id>"` 还原） | `RestorePrefabNode(Box<PrefabNodeSnapshot>)`：单次 `Ctrl+Z` 完整还原组件存在性、字段值与覆盖集 |
| `RevertPrefabInstance { instance_root_bits }` | 要求 `source_state == Resolved`；仅作用于 `n.instance_root == instance_root` 的成员集 $\mathcal{M}(I)$：补齐缺失源成员、保护外部附加普通子实体、重置全部子节点及根节点非放置属性（保留根 `ROOT_PLACEMENT_KEYS` 与场景根 `"name"`），**同场景第 2 实例零触碰** | `RestorePrefabInstance(Box<PrefabInstanceBefore>)`：单次 `Ctrl+Z` 销毁补生节点、恢复原成员快照与外部兄弟序 |
| `UnpackPrefabInstance { instance_root_bits }` | **在全部 4 种 `PrefabSourceState`（含失效源）下均可用**；移除 $\mathcal{M}(I)$ 全部成员的 `PrefabInstanceNode`，物化组件与画面 100% 原地保留 | `RestorePrefabLinks(Vec<(Entity, PrefabInstanceNode)>)`：单次 `Ctrl+Z` 无损恢复全部链接与覆盖集 |

- **$\Phi_I^{\text{live}}$ 内部引用自映射铁律**：当 `RevertPrefabField / Component / Instance` 还原任何跨实体引用字段时，严禁将源 `source_entity_id` 直接当作场景 ID 使用；必须构建当前实例专属映射 $\Phi_I^{\text{live}}(s) = (e'_{\text{own}}, \text{record\_id}(e'_{\text{own}}))$（满足 `node(e').instance_root_id == current_root_id && node(e').source_entity_id == s`），精确重连至**本实例自身**对应的实时子实体。

---

### 2.2 连续交互单事务合并、整树删除重绑与 `Play / Stop` 隔离

1. **普通编辑自动联动与连续拖拽合并**：
   - `TransactionLog::apply` 在同一 `CommittedTransaction` 内对比前后 `EntityRecord` 自动维护 `overridden_fields` 并压入 `InverseOp::RestorePrefabOverrides`，保证 **1 次 `Ctrl+Z` 同时回退数值与蓝色覆盖条**。
   - 3D Gizmo、2D `RectTool`、Inspector 数值 `Scrub`、滑条 `SliderDrag` 与拾色器 `ColorPicker` 统一执行“按下捕获 `(initial_comp, initial_overrides)`、移动纯预览 `0` 入栈、松手复位基线后提交 **1 条**合并事务、`Escape` 或失焦零残留回退”。
2. **后序整树删除与 `rebind_scene_entities` 全覆盖**：
   - 删除实例根时按叶先根后（Post-order）生成单笔多 `Despawn` 事务，`RemovedEntity` 备份 `Option<PrefabInstanceNode>`；`Ctrl+Z` 逆序先重建新根 $R'$ 再重建子节点 $C'$，并调用 `rebind_scene_entities` 将历史栈内全部 `SceneOp`、`InverseOp` 与 `PrefabInstanceNode.instance_root` 一次性重绑至新句柄，后续连续 `Undo / Redo` 零 `UnknownEntity` 报错。
3. **同帧零滞后刷新与 `Play / Stop` 状态隔离**：
   - 每次 `apply / undo / redo` 同帧依次执行 `update_hierarchy_order` -> `app.tick_edit_only()`（级联 `WorldTransform` 与渲染提取） -> `refresh_canvas_reference`（四阶段 UI 布局与裁剪），首帧画面零滞后。
   - `Enter Play` 封存 `edit_snapshot`、`pre_play_source_states`、`pre_play_dirty` 与 `edit_transactions`；`Play` 期间置灰禁用 `Revert / Apply / Unpack`，外部源修改仅置 `pending_prefab_reload = true`；`Stop` 还原编辑世界并对 `edit_transactions` 执行 `rebind_scene_entities`，精确恢复 `scene_dirty` 与撤销重做栈。

---

### 2.3 Editor Inspector 视觉交互与 `200px` 窄栏适配契约

1. **三层视觉结构**：
   - **顶栏 `InspPrefabBanner`**（选中内部子节点时同样展示并提供选中根入口）：健康态 `Resolved` 显示 `Overrides (N)`、`[Select]`、`[Revert All ▾]`（含保留根坐标默认项与重置根原点显式项）、`[Unpack]`；`MissingAsset` / `InvalidAsset` / `UnsupportedVersion` 显示红／琥珀色警示徽标，**置灰禁用 `Revert` 与 `Apply`，保持 `Unpack` 可用**。
   - **组件层**：含覆盖的组件折叠头左侧绘制 `3px` `pk::PREFAB_BLUE`（`#4CA6FF`）竖条，`⋮` 菜单顶部提供 `Revert Component to Prefab`（新增组件显示 `Revert Added Component`）；已移除源组件在底部渲染 `26px` 幽灵恢复行 `[Revert]`。
   - **字段层**：已覆盖属性行左内边距绘制 `3px` 蓝色竖条 + 半粗体高亮标签，同时提供右键菜单 `Revert '<Label>' to Prefab` 与行尾 `18×20px` 内联按钮 `RevertField_<field_key>`。
2. **`200px` 窄栏硬预算**：当 `200px <= w < 280px` 时，顶栏操作按钮切换紧凑文案（`48 + 4 + 54 + 2 + 18 + 4 + 56 = 186px <= 188px` 可用内宽），单值行中部输入框保底 `>= 102px`，多轴行（如 `Pos X/Y/Z`）在 `w < 230px` 时自动切为上下双子行，确保全部按钮无截断、无重叠、100% 可命中。


---

## 3. 场景持久化格式、源 Prefab 变更传播、失效源容错与版本迁移契约

### 3.1 “物化 `EntityRecord` + `SerializedPrefabLink`”落盘与升版规则

#### 3.1.1 双写落盘边界与普通实体零污染契约

1. **`EntityRecord` 增量字段定义**：在 `crates/me-scene/src/format.rs` 的 `EntityRecord` 末尾追加唯一可选字段：
   ```rust
   #[serde(default, skip_serializing_if = "Option::is_none")]
   pub prefab_link: Option<SerializedPrefabLink>,
   ```
   - 普通场景实体及已执行 `Unpack Prefab` 的实体满足 `prefab_link == None`，序列化至 `.mscene.ron` 时不输出任何额外字段行。
   - 属于 Prefab 实例的每个节点同时写出**合并后的完整物化组件数据**与 **`prefab_link: Some(SerializedPrefabLink)`**（内部字段严格采用 §1.2.1 定义的嵌套 `source: PrefabSourceRef`、`instance_root_id`、`source_entity_id` 与升序 `overridden_fields: BTreeSet<String>`，严禁使用无序 `HashSet` 或扁平化 `prefab_guid` / `prefab_path` 键名）。
2. **主线场景格式参数化升版协议（`N -> N + 1`）**：
   - 读取合入时刻主线 `crates/me-scene/src/format.rs` 的 `SCENE_SCHEMA_VERSION` 记为 `N`（当前工作区基线 `N = 16` / `MSCENE16`；若合入基线为 `14` 则 `N = 14`）。
   - 新增 `crates/me-scene/src/format/legacy/v{N}.rs`（当前基线为 `v16.rs`，`<= 180` 行），冻结不含 `prefab_link` 的 `EntityV{N}` 与 `SceneV{N}` 的 `rkyv` 二进制归档布局；在 `EntityV2` 及 `EntityV3 .. EntityV{N}` 转换至 `EntityRecord` 的全部出口统一填充 `prefab_link: None`。
   - 将 `SCENE_SCHEMA_VERSION` 更新为 `N + 1`（当前基线 `17`），在 `format/binary.rs` 新增 `SCENE_BIN_MAGIC_V{N} = b"MSCENE16"` 解码分支并将当前写出魔数 `SCENE_BIN_MAGIC` 更新为 `b"MSCENE17"`。
   - 修复 `crates/me-editor/src/asset_db.rs` 中新建／导出 `.prefab.ron` 硬编码旧 `schema_version: 2` 的历史遗留行为：新导出 `.prefab.ron` 统一写入当前 `SCENE_SCHEMA_VERSION`，并由 `AssetMeta::load_or_create(..., ImporterKind::Prefab)` 成对写入 `.prefab.ron.meta`。

#### 3.1.2 `.mscene.ron` 物化与源链接落盘对照示例

以下片段展示同一场景中普通相机实体（零 `prefab_link` 污染）与双节点 UI Prefab 实例的落盘结构。注意实例根 `100` 的放置偏移 `anchored_position: (0.0, 180.0)` 属于 `ROOT_PLACEMENT_KEYS` 保护项，**不写入 `overridden_fields`**：

```ron
(
    schema_version: 17,
    name: "Main",
    physics_2d: (gravity: (0.0, -9.81)),
    entities: [
        // 普通实体：prefab_link == None，零额外落盘字段
        (
            stable_id: 1,
            name: "MainCamera",
            tag: "MainCamera",
            active: true,
            layer: 0,
            is_static: false,
            parent_id: None,
            sibling_index: 0,
            translation: (0.0, 0.0, 10.0),
            rotation: (0.0, 0.0, 0.0, 1.0),
            scale: (1.0, 1.0, 1.0),
            camera: Some((
                projection: Orthographic,
                orthographic_size: 5.0,
                clear_flags: SolidColor,
                fov_y_degrees: 60.0,
                near: 0.1,
                far: 1000.0,
                clear_color: (0.08, 0.09, 0.12, 1.0),
                active: true,
            )),
        ),
        // Prefab 实例根节点（instance_root_id == stable_id == 100）
        (
            stable_id: 100,
            name: "StageClearBanner",
            tag: "",
            active: true,
            layer: 5,
            is_static: false,
            parent_id: Some(2),
            sibling_index: 0,
            translation: (0.0, 0.0, 0.0),
            rotation: (0.0, 0.0, 0.0, 1.0),
            scale: (1.0, 1.0, 1.0),
            rect_transform: Some((
                anchor_min: (0.5, 0.5),
                anchor_max: (0.5, 0.5),
                pivot: (0.5, 0.5),
                anchored_position: (0.0, 180.0),
                size_delta: (320.0, 80.0),
                rotation_degrees: 0.0,
            )),
            prefab_link: Some((
                source: (
                    guid: Some(((143, 58, 28, 32, 75, 158, 77, 17, 154, 119, 2, 196, 30, 136, 0, 21))),
                    path: "assets/Prefabs/Banner.prefab.ron",
                ),
                instance_root_id: 100,
                source_entity_id: 10,
                overridden_fields: ["name"],
            )),
        ),
        // Prefab 实例子节点（共享 instance_root_id == 100，映射 source_entity_id == 11）
        (
            stable_id: 101,
            name: "TitleLabel",
            tag: "",
            active: true,
            layer: 5,
            is_static: false,
            parent_id: Some(100),
            sibling_index: 0,
            translation: (0.0, 0.0, 0.0),
            rotation: (0.0, 0.0, 0.0, 1.0),
            scale: (1.0, 1.0, 1.0),
            ui_text: Some((
                text: "STAGE 1 CLEAR!",
                font_size: 24.0,
                line_height_scale: 1.3,
                color: (1.0, 1.0, 1.0, 1.0),
                h_align: Center,
                v_align: Middle,
                wrap: false,
                raycast_target: false,
            )),
            prefab_link: Some((
                source: (
                    guid: Some(((143, 58, 28, 32, 75, 158, 77, 17, 154, 119, 2, 196, 30, 136, 0, 21))),
                    path: "assets/Prefabs/Banner.prefab.ron",
                ),
                instance_root_id: 100,
                source_entity_id: 11,
                overridden_fields: ["ui_text.text"],
            )),
        ),
    ],
)
```

---

### 3.2 `upgrade_prefab` 只读内存迁移管线与字段合并公式

#### 3.2.1 源字段版本迁移（8 阶段内存归一化，零磁盘篡改）

严禁将磁盘上 `schema_version < SCENE_SCHEMA_VERSION` 的旧版 `PrefabAsset` 直接与已升级的场景 `EntityRecord` 做差异比较或字段合并。`crates/me-scene/src/prefab_diff.rs` 提供与 `upgrade_scene` 共享底层规则的纯函数 `upgrade_prefab(prefab: PrefabAsset) -> Result<PrefabAsset, SceneFormatError>`：

| 阶段 | 源 `schema_version` 条件 | `upgrade_prefab` 内存校验与归一化动作 | 防护目标 |
| :--- | :--- | :--- | :--- |
| **1. 下界门禁** | `< 2` | 返回错误并映射为 `PrefabSourceState::InvalidAsset` | 拒绝损坏或未知头部数据 |
| **2. 上界拦截** | `> SCENE_SCHEMA_VERSION` | 返回错误并映射为 `PrefabSourceState::UnsupportedVersion` | 防止低版本编辑器截断高版本源字段后误覆写实例 |
| **3. 拓扑校验** | `2..=SCENE_SCHEMA_VERSION` | 校验 `entities` 非空、存在唯一根节点（`parent_id == None`）、`stable_id` 互异且 `parent_id` 无环；违例映射为 `InvalidAsset` | 阻断空模板或环路父子结构进入场景树 |
| **4. `v2` 兄弟序** | `== 2` | 按父节点分组调用 `next_legacy_index` 生成确定性 `sibling_index: 0..K` | 消除 `v2` 默认全 `0` 兄弟序导致的子级乱序 |
| **5. 旧按钮焦点色** | `< 13` | 调用 `canvas_bindings::upgrade_legacy_button`，当 `hovered_color == normal_color` 时同步 `focused_color = normal_color` | 消除 `< v13` Prefab 产生 `"ui_button.focused_color"` 伪差异（Phantom Override） |
| **6. 动画槽清洗** | 含 `animation_player_2d` | 去重非零槽位，调用 `animation_2d::valid_speed` 修正倍速，将模板外 `Entity(id)` 转为 `Missing(id)` | 保证动画组件与升级后场景逐字段等值 |
| **7. 瓦片／粒子校验** | 含 `tilemap` / `particle_system_2d` | 执行 `tilemap::validate_records` + `canonicalize` 及 `particle_record_error` 参数校验；非法参数映射为 `InvalidAsset` | 拦截损坏发射器或非法瓦片块扩散至实例 |
| **8. 脚本／控件／光照归一** | `2..=SCENE_SCHEMA_VERSION` | 依次执行 `normalize_script_records`、`normalize_standard_controls`、`lighting_2d::normalize_layer_masks` 与 `RectTransform::normalized`（消除 `-0.0`），将内存 `schema_version` 置为 `SCENE_SCHEMA_VERSION` | 确保未修改实例满足 `canon_eq(V_inst, V_upgraded_src) == true` |

> [!IMPORTANT]
> **只读加载零落盘铁律（`INV-P4`）**：`upgrade_prefab` 仅在内存中返回升级副本。打开场景、资产索引扫描、自动化测试与 `me-cli build` 全过程**严禁改写磁盘上的 `.prefab.ron` 或 `.prefab.ron.meta`**。磁盘 `.prefab.ron` 仅在用户主动执行 `Apply Overrides to Prefab` 或显式保存源模板时以当前 `SCENE_SCHEMA_VERSION` 原子落盘。

#### 3.2.2 字段级有效值合并公式与内部引用投影

设实例组 $I$ 与内存升级后的源模板建立节点双射 $\Phi_I : \text{source\_entity\_id} \mapsto \text{instance\_stable\_id}$：
1. **实例根放置隔离**：对实例根节点（`record.stable_id == link.instance_root_id`），属于 `ROOT_PLACEMENT_KEYS` 的字段若未显式请求归零，恒保持场景当前值 $V_{\text{instance}}(f)$，绝不吸收源根原点。
2. **受控字段合并公式**：对任一受控字段 $f \in \mathcal{F} \setminus \text{ROOT\_PLACEMENT\_KEYS}(e)$：
   $$V_{\text{effective}}(f) = \begin{cases} V_{\text{instance}}(f), & f \in \text{overridden\_fields} \\ \operatorname{Remap}_{\Phi_I}\!\left(V_{\text{upgraded\_source}}(f)\right), & f \notin \text{overridden\_fields} \end{cases}$$
   其中 $\operatorname{Remap}_{\Phi_I}$ 将 §1.2.3 所列 20 类跨实体引用槽位中的源节点 ID `Entity(s)` 映射为当前实例自身的 `Entity(Φ_I(s))`（若 $s \notin \operatorname{dom}(\Phi_I)$ 则降级为 `Missing(s)`）；随后复核现存 `overridden_fields`，若源离线更新后满足 `canon_eq(V_instance(f), Remap_ΦI(V_upgraded_source(f))) == true`，自动消解该同值覆盖键。

---

### 3.3 源拓扑与组件演进确定性对账算法

```mermaid
flowchart TD
    A["加载 SceneAsset (upgrade_scene 已完成)"] --> B["按 instance_root_id 聚合 Prefab 实例组"]
    B --> C{"解析源 .prefab.ron (P1..P4)"}
    C -- "文件缺失 / 路径越界" --> M["标记 MissingAsset · 100% 保留物化记录与原 Link"]
    C -- "RON 损坏 / 参数非法 / 环路 / 冲突 GUID" --> E["标记 InvalidAsset · 100% 保留物化记录与原 Link"]
    C -- "schema_version > SCENE_SCHEMA_VERSION" --> U["标记 UnsupportedVersion · 100% 保留物化记录与原 Link"]
    C -- "读取成功 (2 <= schema_version <= 当前版本)" --> D["内存执行 upgrade_prefab (零磁盘写入)"]
    D --> F["拓扑对账: 补齐 S_new · 移除 S_del 并向上重挂外部附加子节点"]
    F --> G["组件与字段合并: 应用 V_effective(f) + Φ_I 重映射 + 同值消解"]
    G --> H{"物化业务数据是否发生实质变更?"}
    H -- "否 (has_effective_change == false)" --> I["标记 Resolved · 保持 scene_dirty = false"]
    H -- "是 (吸收了离线源更新)" --> J["标记 Resolved · 更新 World · 置 scene_dirty = true"]
```

1. **源新增子实体 $S_{\text{new}}$（确定性补齐与二遍引用接通）**：
   - 按 `upgraded_source.entities` 先父后子、同父按 `sibling_index` 升序遍历满足 $S_{\text{new}}.\text{stable\_id} \notin \operatorname{dom}(\Phi_I)$ 的源节点。
   - 基于全场景存活 `stable_id` 与全部 `Missing(id)` 占用集单调递增分配唯一 `new_stable_id`，立即注册 $\Phi_I[S_{\text{new}}.\text{stable\_id}] = \text{new\_stable\_id}$ 并构造 `EntityRecord`（`overridden_fields` 为空集；同一父节点下的外部附加普通子实体顺延递增 `sibling_index`）。
   - 同实例全部 $S_{\text{new}}$ 注册完成后统一执行第二遍 $\operatorname{Remap}_{\Phi_I}$，确保源内新增父子引用一次接通。
2. **源移除子实体 $S_{\text{del}}$（清理与外部附加子节点孤儿救援）**：
   - 当实例非根成员 $E_{\text{del}}$ 的 `source_entity_id` 已不在 `upgraded_source.entities` 中时，从实例组与场景移除 $E_{\text{del}}$。
   - **外部附加子节点保护（Orphan Rescue）**：若存在挂在 $E_{\text{del}}$ 下但不属于被删源成员的外部实体 $C_{\text{ext}}$（`prefab_link == None` 或另一独立 `instance_root_id`），**严禁连带误删 $C_{\text{ext}}$**；必须沿父链向上回溯至最近存活实例祖先 $P_{\text{survive}}$（最坏收敛于 `instance_root_id`），将 $C_{\text{ext}}.\text{parent\_id}$ 重写为 `Some(P_survive.stable_id)`，合并被删中间链局部 TRS 以保持世界／画布位姿，并输出单条 `WARN`。任何指向 `E_del.stable_id` 的外部引用安全转为 `Missing(E_del.stable_id)`。
3. **源内部重排与可选组件／脚本槽演进规则**：
   - **源内部父子或兄弟序调整**：非根成员若未覆盖 `"parent_id"` / `"sibling_index"`，同步更新为 $\Phi_I[S.\text{parent\_id}]$ 与 $S.\text{sibling\_index}$，末尾调用 `update_hierarchy_order`。
   - **可选组件 `K` 演进**：源新增 `K` 且 `"K" ∉ overridden_fields` 时为实例补齐 `Some(Remap(S_K, Φ_I))`；源移除 `K` 且 `"K" ∉ overridden_fields` 时从实例移除 `K` 并清理全部 `"K.*"` 子覆盖键；若 `"K" ∈ overridden_fields`（实例曾显式移除源组件或专属新增组件），完整保留实例当前组件状态与覆盖键。
   - **脚本槽 `scripts.<slot_id>` 演进**：按 `slot_id` 区分源槽与实例专属新增槽（`"scripts.<slot_id>" ∈ overridden_fields`）。源新增槽自动插入（若与实例专属槽 `slot_id` 冲突，先将实例专属槽顺延重编号并同步其 `"scripts.<new_id>.*"` 覆盖键）；源移除槽仅删除源映射槽，保留实例专属槽；配对槽内按 `"scripts.<slot_id>.@enabled"`、`"scripts.<slot_id>.@script"` 与 `"scripts.<slot_id>.<field_name>"` 逐项合并。

---

### 3.4 脏标纪律（`EditorState.scene_dirty`）与失效源四态容错矩阵

#### 3.4.1 `EditorState.scene_dirty` 精确状态机

设 `S_before` 为场景经 `upgrade_scene` 加载后的规范化 `SceneAsset`，`S_after` 为 `reconcile_scene_prefabs` 后的 `SceneAsset`：
1. **`has_effective_change == false`**（源未改动、旧源经 `upgrade_prefab` 后与实例物化值相等、源改动字段均已被实例覆盖、源仅跨目录移动导致辅助 `source.path` 刷新，或源处于失效容错态）：`open_scene_document` 完成后 **`EditorState.scene_dirty` 恒为 `false`**，严禁静默改写磁盘 `.mscene.ron`。
2. **`has_effective_change == true`**（吸收了离线源更新）：内存 `World` 立即采用 `S_after` 渲染最新外观，**不静默覆写磁盘 `.mscene.ron`**，在 `reset_scene_editor_state` 之后将 `scene_dirty` 置为 `true` 并输出 1 条汇总 `INFO`，待用户显式 `Save Scene (Ctrl+S)` 时原子落盘。

#### 3.4.2 失效源四态容错与原地恢复完整矩阵

```rust
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum PrefabSourceState {
    Resolved {
        resolved_guid: Option<AssetGuid>,
        resolved_path: String,
        source_schema_version: u32,
    },
    MissingAsset,
    InvalidAsset { reason: String },
    UnsupportedVersion { found_version: u32, max_supported: u32 },
}
```

| `PrefabSourceState` | 精确触发条件 | 场景加载与物化画面行为 | `PrefabInstanceNode` 保留与告警纪律 | 允许／禁用操作与原地恢复闭环 |
| :--- | :--- | :--- | :--- | :--- |
| **`Resolved`** | GUID 或安全路径命中 `.prefab.ron`，`2 <= schema_version <= SCENE_SCHEMA_VERSION`，且 `upgrade_prefab` 全部校验通过 | 执行源升级、拓扑同步与字段合并生成完整实体树 | 保留 `source_entity_id` 与有效 `overridden_fields`；内存同步最新 `resolved_guid / resolved_path` | 全部能力可用（差异高亮、单字段／单组件／整实例 `Revert`、`Apply`、`Unpack`） |
| **`MissingAsset`** | `.prefab.ron` 被删除、双通道均未命中，或 `source.path` 含越界路径段（`..` / 绝对路径） | **绝不中断场景加载**；100% 使用场景 `EntityRecord` 已存物化组件生成实体树（像素零丢失），`scene_dirty = false` | **100% 原样保留** `source`、`source_entity_id` 与 `overridden_fields`；按 `(guid, path)` 去重仅输出 **1 条 `WARN`** | 允许渲染、`Play/Stop`、继续编辑（新改键记入 `overridden_fields`）、保存、`Unpack`；**禁用 `Revert` 与 `Apply`**。放回合法源文件后自动重跑对账并原地恢复 `Resolved` |
| **`InvalidAsset`** | RON 语法损坏、`schema_version < 2`、空／多根／环路拓扑、粒子或瓦片参数非法，或工程存在重复 `AssetGuid` | **绝不中断场景加载**；拒绝合入损坏源数据，100% 使用场景已存物化值渲染，`scene_dirty = false` | **100% 原样保留**全部链接与覆盖集；按 `(guid, path, reason)` 去重仅输出 **1 条 `WARN`** | 允许渲染、`Play/Stop`、编辑、保存、`Unpack`；**严禁 `Apply`（防二次损坏源文件）与 `Revert`**。修好源文件保存后热重载原地恢复 `Resolved` |
| **`UnsupportedVersion`** | 源 `.prefab.ron` 语法可读，但 `schema_version > SCENE_SCHEMA_VERSION` | **绝不中断场景加载**；拒绝截断降级读取高版本源，100% 使用已存物化值渲染，`scene_dirty = false` | **100% 原样保留**全部链接与覆盖集；按 `(guid, path, found_version)` 去重仅输出 **1 条 `WARN`** | 允许渲染、`Play/Stop`、编辑、保存、`Unpack`；**严禁 `Apply`（防低版本编辑器覆盖丢失高版本源字段）与 `Revert`**。升级引擎或切回兼容源后原地恢复 `Resolved` |

---

### 3.5 保存重开与独立 Player 硬不变量（`INV-P1 .. INV-P6`）

| 编号 | 不变量名称 | 可验证判定条件 |
| :--- | :--- | :--- |
| **`INV-P1`** | **普通实体与旧归档零污染** | `prefab_link == None` 的实体在 `.mscene.ron` 零新增字段；历史 `v2..v{N}` `.mscene.ron` 与无前缀 `v2`、`MSCENE03..MSCENE{N}` 二进制归档全部无损加载且 `prefab_link == None` |
| **`INV-P2`** | **保存重开字节幂等与净脏标** | 已完成对账的场景执行 `Save -> Reopen -> Reconcile` 后 `scene_dirty == false`、`undo_len == 0`；再次 `Save` 产出的 `.mscene.ron` 文本**字节级 100% 一致** |
| **`INV-P3`** | **RON 与 BIN 双归档严格等价** | 同一 `SceneAsset` 经 `save_scene_ron -> load_scene_ron` 与 `save_scene_bin -> load_scene_bin` 得到的内存结构满足 `PartialEq` 相等，Editor 与 `me-player` 首帧 RGBA `max_abs_diff == 0` |
| **`INV-P4`** | **只读加载零源资产写入** | 打开含 `v2..v{N}` 旧版 `.prefab.ron` 实例的场景并完成 `upgrade_prefab` 前后，磁盘 `.prefab.ron` 与 `.meta` 的 SHA-256 保持 100% 不变 |
| **`INV-P5`** | **失效源零丢失与原地可逆恢复** | 在 `MissingAsset / InvalidAsset / UnsupportedVersion` 任一状态下执行打开、编辑、保存、重开，画面与 `source / source_entity_id / overridden_fields` 零丢失；源修复后无需重建实例即原地恢复 `Resolved` |
| **`INV-P6`** | **独立 Player 零 `.prefab.ron` I/O** | 打包产物目录不含任何 `*.prefab.ron` 时，`me-player` 加载烘焙后的 `.mscene.bin` 退出码为 `0`，画面、UI 绑定、物理与脚本行为与 Editor 完全一致 |

---

## 4. 同场景双实例验收夹具、全链路定量真值表与回归验证规程

### 4.1 原创确定性验收夹具（`assets/prefab-instance-overrides/`）

#### 4.1.1 夹具清单、确定性 `AssetGuid` 与 `.meta` 配对表

全部夹具置于 `assets/prefab-instance-overrides/`，成对配备 `schema_version: 2` 的 `.meta` 侧车（`uuid5(NAMESPACE_URL, "mengine/<posix_rel_path>")` 生成，通过 `npm run check:asset-meta` 门禁）：

| 序号 | 工程内规范化相对路径 | `ImporterKind` | 固定 `AssetGuid`（RFC-4122） | `.meta` / RON 字节元组 `((u8; 16))` | 验收职责 |
| :---: | :--- | :---: | :--- | :--- | :--- |
| 1 | `assets/prefab-instance-overrides/Prefabs/BannerUnit.prefab.ron` | `Prefab` | `637faf51-0515-5897-8d7a-b7b96c6614a3` | `((99, 127, 175, 81, 5, 21, 88, 151, 141, 122, 183, 185, 108, 102, 20, 163))` | 3 层级 5 节点复合源模板：覆盖级联 TRS、双层纯色 `SpriteRenderer` 层序遮挡、`WorldSpace` `UiCanvas` 及内部跨节点绑定 |
| 2 | `assets/prefab-instance-overrides/Prefabs/LegacyV4Unit.prefab.ron` | `Prefab` | `01f1ab21-931a-50fe-b74e-c9f2db70efe4` | `((1, 241, 171, 33, 147, 26, 80, 254, 183, 78, 201, 242, 219, 112, 239, 228))` | 冻结 `schema_version: 4` 旧版源模板（省略 `focused_color` 等新字段）：验证 `T9` `upgrade_prefab` 零伪差异与 `INV-P4` 零磁盘写入 |
| 3 | `assets/prefab-instance-overrides/scenes/DualInstances.mscene.ron` | `Scene` | `8f2040f9-0a14-5c60-953e-942492af8385` | `((143, 32, 64, 249, 10, 20, 92, 96, 149, 62, 148, 36, 146, 175, 131, 133))` | 主验收场景：纯黑正交清屏相机（`size = 3.0`）+ 左右对称双同源实例 `Instance_Left`（`X = -2.0`）与 `Instance_Right`（`X = +2.0`），驱动 `T0–T8` |
| 4 | `assets/prefab-instance-overrides/scenes/LegacyV4Check.mscene.ron` | `Scene` | `e18eb4da-8451-588a-b21c-582108b8f9a2` | `((225, 142, 180, 218, 132, 81, 88, 138, 178, 28, 88, 33, 8, 184, 249, 162))` | 旧版源引用场景：挂载未修改的 `LegacyV4Unit` 实例（`400..403`），验证打开时 `overridden_fields == ∅` 且 `scene_dirty == false` |

#### 4.1.2 复合模板拓扑与双实例映射结构

1. **`BannerUnit.prefab.ron`（`schema_version: 17`，5 节点全二进位精确有理数几何 + `{0.0, 1.0}` 纯色零滤波）**：
   - `stable_id: 10 ("BannerUnit")`：根节点，局部 `pos = (0,0,0), scale = (1,1,1)`。
   - `stable_id: 11 ("Banner", parent: Some(10), sibling: 0)`：局部 `pos = (0,0,0), scale = (1.25, 1.25, 1.0)`；内置 `1x1` 纯色 `SpriteRenderer`（`sprite_guid: None, sprite_path: "", draw_mode: Simple`，纯蓝 `(0,0,1,1)` = `RGB[0,0,255]`，`order_in_layer: 0`）。
   - `stable_id: 12 ("Crest", parent: Some(11), sibling: 0)`：三级孙节点，局部 `pos = (0,0,0), scale = (0.25, 0.25, 1.0)`（继承父缩放后世界半宽 `0.15625`）；纯青 `SpriteRenderer`（`(0,1,1,1)` = `RGB[0,255,255]`，`order_in_layer: 2`）。当 `Banner.order_in_layer` 设为 `5 (> 2)` 时压盖 `Crest`，使层序覆盖与还原可通过中心单点 RGB 直接判定。
   - `stable_id: 13 ("UnitHud", parent: Some(10), sibling: 1)`：局部 `pos = (0, -1.25, 0)`，`rect = (100.0, 75.0)`，`WorldSpace` `UiCanvas`（`world_pixels_per_unit: 100.0`，`first_selected: Entity(14)`）。
   - `stable_id: 14 ("ActionBtn", parent: Some(13), sibling: 0)`：全铺满子矩形，纯品红 `UiImage` `(1,0,1,1)`（`RGB[255,0,255]`）+ 全白五态 `UiButton` + `Explicit` `UiNavigation`（`select_on_up/down: Entity(14)`）。
2. **`DualInstances.mscene.ron` 双实例映射**：
   - `MainCamera`（`stable_id: 1`）：`translation = (0, 0, 10)`，`Orthographic`，`orthographic_size = 3.0`，`clear_color = (0, 0, 0, 1)`，`prefab_link = None`。
   - `Instance_Left`（`instance_root_id = 100`，成员 `100..104` 对应 `source_entity_id = 10..14`）：根 `100` 世界摆放 `translation = (-2.0, 0.0, 0.0)`（属 `ROOT_PLACEMENT_KEYS` 保护项），根 `name = "Instance_Left"`（`100.overridden_fields = {"name"}`，`101..104.overridden_fields = ∅`；内部绑定重映射为 `103.first_selected = Entity(104)`、`104.select_on_up/down = Entity(104)`）。
   - `Instance_Right`（`instance_root_id = 200`，成员 `200..204` 对应 `source_entity_id = 10..14`）：根 `200` 世界摆放 `translation = (+2.0, 0.0, 0.0)`，根 `name = "Instance_Right"`（`200.overridden_fields = {"name"}`，`201..204.overridden_fields = ∅`；内部绑定独立重映射为 `203.first_selected = Entity(204)`、`204.select_on_up/down = Entity(204)`）。
3. **`LegacyV4Unit.prefab.ron`（`schema_version: 4`，4 节点 `40..43`）**：
   - 包含根 `40`、青色精灵 `41`、`ScreenSpaceOverlay` 画布 `42`（无 `v5+` 新增字段）及黄色底图 + 全绿四态按钮 `43 ("LegacyBtn")`（省略 `v13` 新增的 `focused_color`）。当 `upgrade_prefab` 调用 `upgrade_legacy_button` 将内存源 `focused_color` 同步为绿色 `(0,1,0,1)` 后，与 `LegacyV4Check.mscene.ron` 中已升级的实例节点 `403` 严格相等，`overridden_fields == ∅`。

#### 4.1.3 双分辨率（`1280x720` / `1024x768`）精确整数采样点坐标表

在 `orthographic_size = 3.0`（可视高 `6.0` 世界单位）下，`1280x720` 的 `ppu = 120.0 px/unit`，`1024x768` 的 `ppu = 128.0 px/unit`。由 $p_x = W/2 + w_x \cdot \text{ppu}$、$p_y = H/2 - w_y \cdot \text{ppu}$，以下 10 个采样点在两档分辨率下均严格落在整数像素且距最近图元边缘 `>= 15 px`：

| 采样点代号 | 世界坐标 `(wx, wy)` | `1280x720` `(px, py)` | `1024x768` `(px, py)` | 最小边界裕度 (`720p` / `768p`) | 几何与业务判定职责 |
| :--- | :---: | :---: | :---: | :---: | :--- |
| **`P_L_Center`** | `(-2.000,  0.000)` | `(400, 360)` | `(256, 384)` | `18.75 px` / `20.00 px` | 左实例中心：判别 `Crest`（`order=2` 青）与 `Banner`（`order=5` 压盖为红／蓝）遮挡及 `T6` 上移露黑 |
| **`P_L_Body`** | `(-2.000, +0.375)` | `(400, 315)` | `(256, 336)` | `22.50 px` / `24.00 px` | 左 `Banner` 主体区（`T0–T8` 均在 `Banner` 内、`Crest` 外）：直读左 `Banner` 纯色 |
| **`P_L_Wing`** | `(-2.750,  0.000)` | `(310, 360)` | `(160, 384)` | `15.00 px` / `16.00 px` | 左根缩放探针：`scale=1.0` 时在左界 `-2.625` 外（黑），`scale=1.5` 时在 `-2.9375` 内（呈左 `Banner` 色） |
| **`P_L_Upper`** | `(-2.000, +1.750)` | `(400, 150)` | `(256, 160)` | `37.50 px` / `40.00 px` | 左上移探针：`T0–T5` 为黑；`T6` 吸收源 `Y=+0.75` 叠加根 `scale=1.5` 后顶界升至 `+2.0625`，变纯黄 `[255,255,0]` |
| **`P_L_Hud`** | `(-2.000, -1.500)` | `(400, 540)` | `(256, 576)` | `15.00 px` / `16.00 px` | 左 `WorldSpace` `UnitHud/ActionBtn` 区：全程恒呈品红 `[255, 0, 255]` |
| **`P_R_Center`** | `(+2.000,  0.000)` | `(880, 360)` | `(768, 384)` | `15.00 px` / `16.00 px` | 右实例中心：`T0/T2b–T5` 呈青色，`T1` 因 `201.active=false` 变黑，`T6` 因吸收源上移露黑 |
| **`P_R_Body`** | `(+2.000, +0.375)` | `(880, 315)` | `(768, 336)` | `26.25 px` / `28.00 px` | 右 `Banner` 主体区：`T1` 隐藏变黑，`T2b–T8` 全程保持覆盖纯绿 `[0, 255, 0]` |
| **`P_R_Upper`** | `(+2.000, +1.250)` | `(880, 210)` | `(768, 224)` | `15.00 px` / `16.00 px` | 右源偏移传播探针：`T0–T5` 为黑；`T6` 吸收源未覆盖字段 `translation=(0,+0.75,0)` 后变纯绿 `[0, 255, 0]` |
| **`P_R_Hud`** | `(+2.000, -1.500)` | `(880, 540)` | `(768, 576)` | `15.00 px` / `16.00 px` | 右 `UnitHud/ActionBtn` 区：全程恒呈品红 `[255, 0, 255]`（证 `T1` 隐藏兄弟 `201` 不波及 `203`） |
| **`P_Bg`** | `( 0.000,  0.000)` | `(640, 360)` | `(512, 384)` | `> 120 px` / `> 128 px` | 双实例间中轴背景基准点：全程恒呈纯黑 `[0, 0, 0]` |

---

### 4.2 双实例全链路 10 步（`T0–T9`）定量真值表

记号说明：`BLUE=[0,0,255]`，`RED=[255,0,0]`，`GREEN=[0,255,0]`，`YELLOW=[255,255,0]`，`CYAN=[0,255,255]`，`MAGENTA=[255,0,255]`，`BLACK=[0,0,0]`；`diff_prefab_instance` 输出中 `[P]` 表示 `is_root_placement == true`（不计入 `Overrides (N)` 徽标），`[O]` 表示常规覆盖项（计入 `Overrides (N)`）。

#### 4.2.1 `T0–T9` 双实例五维定量真值总表

| 步骤与输入动作 | `Instance_Left` (`100..104`)<br/>关键组件值 & `overridden_fields` | `Instance_Left`<br/>`diff_prefab_instance` | `Instance_Right` (`200..204`)<br/>关键组件值 & `overridden_fields` | `Instance_Right`<br/>`diff_prefab_instance` | `undo / redo / scene_dirty` & 核心隔离断言 |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **`T0` 初始加载**<br/>打开 `DualInstances` | `100.pos=(-2,0,0), scale=(1,1,1)`<br/>`101.pos=(0,0,0), col=BLUE, ord=0, act=true`<br/>`100:{"name"}`, `101..104:∅` | `[O] (10,100,"name")`<br/>`[P] (10,100,"transform.translation")`<br/>`Overrides = 1` | `200.pos=(+2,0,0), scale=(1,1,1)`<br/>`201.pos=(0,0,0), col=BLUE, ord=0, act=true`<br/>`200:{"name"}`, `201..204:∅` | `[O] (10,200,"name")`<br/>`[P] (10,200,"transform.translation")`<br/>`Overrides = 1` | `0 / 0 / false`；`103->104` 与 `203->204` 各自封闭重连且 `103..104, 203..204` 零覆盖 |
| **`T1` 双实例异化修改**<br/>左:`101.col=RED, ord=5`, `100.scale=(1.5,1.5,1)`；右:`201.col=GREEN, act=false`（5 笔事务） | `100.scale=(1.5,1.5,1)`<br/>`101.col=RED, ord=5`<br/>`100:{"name","transform.scale"}`<br/>`101:{"sprite.color","sprite.order_in_layer"}` | `[O] name, transform.scale, sprite.color, sprite.order_in_layer` + `[P] pos`<br/>`Overrides = 4` | `201.col=GREEN, act=false`（`202` 随父隐藏）<br/>`200:{"name"}`<br/>`201:{"active","sprite.color"}` | `[O] name, active, sprite.color` + `[P] pos`<br/>`Overrides = 3` | `5 / 0 / true`；左中心压盖变红、左翼扩宽变红，右精灵隐藏变黑而右 HUD 保持品红 |
| **`T2a` 未覆盖同值输入**<br/>提交 `201.ord=0` 与 `201.pos=(0,-0.0,0)` | *(与 `T1` 完全相同)* | `Overrides = 4` | *(与 `T1` 完全相同，`overridden_fields` 未增任何键)* | `Overrides = 3` | `5 / 0 / true`（命中 `canon_eq` 同值短路，返回 `NOOP_TRANSACTION_ID`，零入栈） |
| **`T2b` 已覆盖输回源值**<br/>手动将 `201.active` 从 `false` 改回 `true` | *(与 `T1` 完全相同)* | `Overrides = 4` | `201.col=GREEN, act=true`<br/>`200:{"name"}`<br/>`201:{"sprite.color"}`（`"active"` 自动消解！） | `[O] name, sprite.color` + `[P] pos`<br/>`Overrides = 2` | `6 / 0 / true`；同笔事务恢复 `act=true` 并自动移除 `"active"` 覆盖键 |
| **`T3` 按单字段还原**<br/>`RevertPrefabField(101, "sprite.color")` | `100.scale=(1.5,1.5,1)`<br/>`101.col=BLUE, ord=5`（`ord=5` 保留！）<br/>`100:{"name","transform.scale"}`<br/>`101:{"sprite.order_in_layer"}` | `[O] name, transform.scale, sprite.order_in_layer` + `[P] pos`<br/>`Overrides = 3` | `201.col=GREEN, act=true`<br/>`201:{"sprite.color"}`（右实例零触碰！） | `Overrides = 2` | `7 / 0 / true`；`P_L_Center` 为纯蓝 `[0,0,255]`（证 `ord=5` 仍压盖青色 `Crest`），右 `Banner` 仍为纯绿 |
| **`T4` 按整组件还原**<br/>`RevertPrefabComponent(101, "sprite")` | `100.scale=(1.5,1.5,1)`（根缩放保留！）<br/>`101.col=BLUE, ord=0`<br/>`100:{"name","transform.scale"}`<br/>`101..104:∅` | `[O] name, transform.scale` + `[P] pos`<br/>`Overrides = 2` | `201.col=GREEN, act=true`<br/>`201:{"sprite.color"}` | `Overrides = 2` | `8 / 0 / true`；`P_L_Center` 恢复青色 `[0,255,255]`，`P_L_Wing` 仍为蓝色 `[0,0,255]` |
| **`T5.1 .. T5.4`**<br/>`Undo x 2 -> Redo x 2` | `T5.1` 精确回 `T3`（`ord=5` 蓝）；`T5.2` 精确回 `T2b`（`col=RED, ord=5`）；`T5.3` 重现 `T3`；`T5.4` 重现 `T4` | `3 -> 4 -> 3 -> 2` | 全程恒等于 `T2b` | `Overrides = 2` | 栈长依次 `7/1 -> 6/2 -> 7/1 -> 8/0`，`scene_dirty = true`，每步同帧零延迟更新像素与覆盖条 |
| **`T6` 源 Prefab 变更传播**<br/>改源 `11.col=YELLOW` 且 `11.pos=(0,+0.75,0)` | `100.scale=(1.5,1.5,1)`<br/>`101.pos=(0,+0.75,0), col=YELLOW, ord=0`（世界中心 `Y=+1.125`）<br/>`100:{"name","transform.scale"}`, `101..104:∅` | `Overrides = 2` | `201.pos=(0,+0.75,0)`（吸收源新偏移！）<br/>`201.col=GREEN`（保留绿覆盖！）<br/>`200:{"name"}`, `201:{"sprite.color"}` | `Overrides = 2` | 在线 `8/0/true`（离线重开 `0/0/true`）；证同节点未覆盖字段吸收源更新而已覆盖字段严格保留 |
| **`T7` 保存重开 + `.mscene.bin`**<br/>`Save -> Reopen` + 无 `.prefab.ron` 独立 Player 双分辨率对账 | 100% 等于 `T6` 物化值与 `overridden_fields` | `Overrides = 2` | 100% 等于 `T6` 物化值与 `overridden_fields` | `Overrides = 2` | 保存重开后 `0 / 0 / false`；`.mscene.ron` 二次保存字节幂等；`720p` 与 `768p` Editor vs Player `max_abs_diff == 0` |
| **`T8` 失效源容错与恢复**<br/>`T8a` 移走源 -> `T8b` 截断损坏 RON -> `T8c` 放回合法源 | 缺失／损坏期像素与覆盖集 100% 等于 `T7`；放回源后无需重建实体原地恢复 `Resolved` | 缺失期 `Stored (2)` -> 恢复后 `Overrides = 2` | 缺失／损坏期 `Revert/Apply` 禁用、`Unpack` 可用；放回后立即恢复 `RevertPrefabField(201,"sprite.color")` | 缺失期 `Stored (2)` -> 恢复后 `Overrides = 2` | `0 / 0 / false`；去重仅记 1 条 `WARN`（`affected_instances = 2`），像素与 `T7` `max_abs_diff == 0` |
| **`T9` 旧版源 `v4` 迁移**<br/>打开 `LegacyV4Check` (`T9a`) + 新实例化 `500..503` (`T9b`) | `400..403` 全部 `Resolved { source_schema_version: 4 }`，`403.focused_color=(0,1,0,1)`，`400..403:∅` | `[]`（**0 项 `[O]`**，零伪差异！） | 新实例 `500..503`（置于 `(+2,0,0)`）：`500..503:∅` | 仅 `[P] pos`（**0 项 `[O]`**） | `T9a: 0/0/false`，`T9b: 1/0/true`；磁盘 `LegacyV4Unit.prefab.ron` 与 `.meta` SHA-256 100% 零变化 |

#### 4.2.2 `T0–T8` 全 10 采样点双分辨率精确 RGB 速查矩阵（Alpha 恒为 `255`，容差 `0`）

| 步骤 | `P_L_Center`<br/>`720p:(400,360)`<br/>`768p:(256,384)` | `P_L_Body`<br/>`720p:(400,315)`<br/>`768p:(256,336)` | `P_L_Wing`<br/>`720p:(310,360)`<br/>`768p:(160,384)` | `P_L_Upper`<br/>`720p:(400,150)`<br/>`768p:(256,160)` | `P_L_Hud`<br/>`720p:(400,540)`<br/>`768p:(256,576)` | `P_R_Center`<br/>`720p:(880,360)`<br/>`768p:(768,384)` | `P_R_Body`<br/>`720p:(880,315)`<br/>`768p:(768,336)` | `P_R_Upper`<br/>`720p:(880,210)`<br/>`768p:(768,224)` | `P_R_Hud`<br/>`720p:(880,540)`<br/>`768p:(768,576)` | `P_Bg`<br/>`720p:(640,360)`<br/>`768p:(512,384)` |
| :--- | :---: | :---: | :---: | :---: | :---: | :---: | :---: | :---: | :---: | :---: |
| **`T0`** | `(0,255,255)` | `(0,0,255)` | `(0,0,0)` | `(0,0,0)` | `(255,0,255)` | `(0,255,255)` | `(0,0,255)` | `(0,0,0)` | `(255,0,255)` | `(0,0,0)` |
| **`T1` / `T2a`** | `(255,0,0)` | `(255,0,0)` | `(255,0,0)` | `(0,0,0)` | `(255,0,255)` | `(0,0,0)` | `(0,0,0)` | `(0,0,0)` | `(255,0,255)` | `(0,0,0)` |
| **`T2b`** | `(255,0,0)` | `(255,0,0)` | `(255,0,0)` | `(0,0,0)` | `(255,0,255)` | `(0,255,255)` | `(0,255,0)` | `(0,0,0)` | `(255,0,255)` | `(0,0,0)` |
| **`T3` / `T5.1` / `T5.3`** | `(0,0,255)` | `(0,0,255)` | `(0,0,255)` | `(0,0,0)` | `(255,0,255)` | `(0,255,255)` | `(0,255,0)` | `(0,0,0)` | `(255,0,255)` | `(0,0,0)` |
| **`T4` / `T5.4`** | `(0,255,255)` | `(0,0,255)` | `(0,0,255)` | `(0,0,0)` | `(255,0,255)` | `(0,255,255)` | `(0,255,0)` | `(0,0,0)` | `(255,0,255)` | `(0,0,0)` |
| **`T5.2`** | `(255,0,0)` | `(255,0,0)` | `(255,0,0)` | `(0,0,0)` | `(255,0,255)` | `(0,255,255)` | `(0,255,0)` | `(0,0,0)` | `(255,0,255)` | `(0,0,0)` |
| **`T6` / `T7` / `T8`** | `(0,0,0)` | `(255,255,0)` | `(0,0,0)` | `(255,255,0)` | `(255,0,255)` | `(0,0,0)` | `(0,255,0)` | `(0,255,0)` | `(255,0,255)` | `(0,0,0)` |

---

### 4.3 存量 `instantiate_prefab` API 与历史归档（`v2..v16`）只读回归方案

1. **完整保留 `instantiate_prefab(..., &[PrefabOverride])` 公共签名**：
   - 保留 `crates/me-scene/src/format.rs` 与 `lib.rs` 重导出的 `PrefabOverride` 及 `instantiate_prefab(world, prefab, root_offset, overrides)` 签名不变；内部先调用 `upgrade_prefab(prefab.clone())` 再按无外部链接模板语义生成实体并应用 `overrides` 切片，同时新增 `legacy_prefab_override_slice_applies_translation_and_mesh_base_color` 单测。
   - **存量 7 个测试模块（9 处调用点）要求测试源码 0 行修改直接通过**：
     1. `crates/me-scene/src/lighting_transaction_tests.rs:150`
     2. `crates/me-scene/src/format/content_fit_tests.rs:49, 83`
     3. `crates/me-scene/src/format/layout_tests.rs:111`
     4. `crates/me-scene/src/format/navigation_tests.rs:242`
     5. `crates/me-scene/src/format/particle_2d_tests.rs:80, 121`
     6. `crates/me-scene/src/format/standard_control_tests.rs:97`
     7. `crates/me-scene/src/format/script_tests.rs:246`
2. **`v2..v16`（含任务基线 `v2..v14` / `MSCENE03..MSCENE14` 及主线 `v15..v16`）全谱系历史归档只读回归**：
   - 遍历 `crates/me-scene/tests/fixtures/` 下全部历史二进制归档（`legacy-v2.bin`、`legacy-v3.bin .. legacy-v14.bin`、`lighting-legacy-v8.bin`、`canvas-navigation-v11.bin`、`canvas-navigation-v13.bin`、`canvas-particle-navigation-v14.bin`、`fitter-particle-v15.bin` 及新增冻结 `legacy-v16.bin`）与全部工程历史 `.mscene.ron`（`v2..v16`）。
   - 强制断言：`load_scene_bin` 与 `load_scene_ron` 无损解码至最新 `SCENE_SCHEMA_VERSION`；全部实体 `prefab_link == None` 且 `World` 中 `PrefabInstanceNode` 数量为 `0`；`open_scene_document` 后 `EditorState.scene_dirty == false`、`undo_len == 0`；磁盘原归档文件 SHA-256 零修改。

---

### 4.4 无窗口后台验证入口与零残留自清理规程

1. **后台无窗口验证入口**：在 `crates/me-editor/src/headless_prefab_overrides.rs` 实现 `me-editor --nographics --verify-prefab-overrides <output_dir>`（进入桌面 `EventLoop` 前拦截分发，使用 `GpuDevice::new_headless` 与 `OffscreenCaptureTarget`，零弹窗、零焦点抢占；`<output_dir>` 必须位于 `tmp/docs-artifacts/` 内）。内部将 `assets/prefab-instance-overrides/` 拷贝至 `<output_dir>/project/` 隔离沙箱，自动跑完 `T0–T9`、`Play/Stop` 重绑及 `1600x900` / `880x640`（`200px` 窄栏 Inspector）控件无重叠命中检查，导出 `editor_t7_1280x720.png`、`editor_t7_1024x768.png`、`DualInstances.mscene.bin` 与 `summary.json`。
2. **双端对账与 `try ... finally` 强制零残留脚本**（含 Python 标准库 `zlib + struct` PNG RGBA 解码回退，无需外部依赖）：

```powershell
# 1. 单任务轻量按包校验（零窗口）
cargo test -p me-asset -p me-scene --locked
python scripts/check-arch.py
npm.cmd run check:asset-meta

# 2. 批次集成双端无窗口后台验证（含异常强制自清理，确保磁盘零 GB 残留）
$RunDir = Join-Path $PWD "tmp/docs-artifacts/testing-batches/prefab-instance-overrides/run-$PID"
New-Item -ItemType Directory -Force -Path $RunDir | Out-Null
try {
    cargo build --release -p me-editor -p me-player -p me-cli --locked
    if ($LASTEXITCODE -ne 0) { throw "Release build failed" }

    & target/release/me-editor.exe --nographics --verify-prefab-overrides $RunDir
    if ($LASTEXITCODE -ne 0) { throw "Editor --verify-prefab-overrides failed" }

    $PlayerProj = Join-Path $RunDir "player_pkg"
    New-Item -ItemType Directory -Force -Path (Join-Path $PlayerProj "assets/prefab-instance-overrides/scenes") | Out-Null
    Copy-Item (Join-Path $RunDir "DualInstances.mscene.bin") `
              (Join-Path $PlayerProj "assets/prefab-instance-overrides/scenes/DualInstances.mscene.bin")
    if (@(Get-ChildItem -Path $PlayerProj -Recurse -Filter "*.prefab.ron").Count -gt 0) {
        throw "Packaged Player directory must not contain .prefab.ron"
    }

    foreach ($Res in @(@(1280, 720), @(1024, 768))) {
        $W = $Res[0]; $H = $Res[1]
        & target/release/me-player.exe --project $PlayerProj `
            --scene assets/prefab-instance-overrides/scenes/DualInstances.mscene.bin `
            --width $W --height $H --frames 1 `
            --headless-capture (Join-Path $RunDir "player_t7_${W}x${H}.png")
        if ($LASTEXITCODE -ne 0) { throw "me-player ${W}x${H} headless capture failed" }
    }

    $env:ME_VERIFY_RUN_DIR = $RunDir
    @'
import os, pathlib, struct, zlib

def read_png_rgba(path: pathlib.Path):
    raw = path.read_bytes()
    assert raw[:8] == b"\x89PNG\r\n\x1a\n", f"invalid PNG signature: {path}"
    pos, width, height, idat = 8, 0, 0, bytearray()
    while pos < len(raw):
        length = struct.unpack(">I", raw[pos:pos+4])[0]
        ctype = raw[pos+4:pos+8]
        chunk = raw[pos+8:pos+8+length]
        pos += 12 + length
        if ctype == b"IHDR":
            width, height, bit_depth, color_type = struct.unpack(">IIBB", chunk[:10])[:4]
            assert (bit_depth, color_type) == (8, 6), f"expected 8-bit RGBA PNG, got {(bit_depth, color_type)}"
        elif ctype == b"IDAT":
            idat.extend(chunk)
        elif ctype == b"IEND":
            break
    data = zlib.decompress(bytes(idat))
    stride = width * 4
    out = bytearray(height * stride)
    src = 0
    for y in range(height):
        flt = data[src]; src += 1
        row = bytearray(data[src:src+stride]); src += stride
        prev = out[(y-1)*stride:y*stride] if y > 0 else bytes(stride)
        for i in range(stride):
            a = row[i - 4] if i >= 4 else 0
            b = prev[i]
            c = prev[i - 4] if i >= 4 else 0
            if flt == 1: row[i] = (row[i] + a) & 0xFF
            elif flt == 2: row[i] = (row[i] + b) & 0xFF
            elif flt == 3: row[i] = (row[i] + ((a + b) >> 1)) & 0xFF
            elif flt == 4:
                p = a + b - c
                pa, pb, pc = abs(p - a), abs(p - b), abs(p - c)
                pr = a if (pa <= pb and pa <= pc) else (b if pb <= pc else c)
                row[i] = (row[i] + pr) & 0xFF
        out[y*stride:(y+1)*stride] = row
    return width, height, bytes(out)

run = pathlib.Path(os.environ["ME_VERIFY_RUN_DIR"])
expected = {
    "1280x720": [((400,360),(0,0,0)), ((400,315),(255,255,0)), ((310,360),(0,0,0)), ((400,150),(255,255,0)), ((400,540),(255,0,255)),
                 ((880,360),(0,0,0)), ((880,315),(0,255,0)),   ((880,210),(0,255,0)), ((880,540),(255,0,255)), ((640,360),(0,0,0))],
    "1024x768": [((256,384),(0,0,0)), ((256,336),(255,255,0)), ((160,384),(0,0,0)), ((256,160),(255,255,0)), ((256,576),(255,0,255)),
                 ((768,384),(0,0,0)), ((768,336),(0,255,0)),   ((768,224),(0,255,0)), ((768,576),(255,0,255)), ((512,384),(0,0,0))],
}
for tag, (w, h) in [("1280x720", (1280, 720)), ("1024x768", (1024, 768))]:
    ew, eh, ebuf = read_png_rgba(run / f"editor_t7_{tag}.png")
    pw, ph, pbuf = read_png_rgba(run / f"player_t7_{tag}.png")
    assert (ew, eh) == (w, h) and (pw, ph) == (w, h), f"{tag} size mismatch"
    max_diff = max(( abs(a - b) for a, b in zip(ebuf, pbuf) ), default=0)
    assert max_diff == 0, f"{tag} Editor vs Player max_abs_diff={max_diff} (expected 0)"
    for (x, y), rgb in expected[tag]:
        off = (y * w + x) * 4
        got = tuple(pbuf[off:off+4])
        assert got == (*rgb, 255), f"{tag} sample {(x, y)}: got {got}, expected {(*rgb, 255)}"
print("Dual-resolution Editor/Player pixel parity: PASSED (max_abs_diff == 0)")
'@ | python -
    if ($LASTEXITCODE -ne 0) { throw "Pixel parity assertion failed" }
}
finally {
    Remove-Item Env:ME_VERIFY_RUN_DIR -ErrorAction SilentlyContinue
    foreach ($Sub in @("project", "player_pkg", "ui")) {
        $Target = Join-Path $RunDir $Sub
        if (Test-Path $Target) { Remove-Item -Recurse -Force $Target }
    }
    Get-ChildItem -Path $RunDir -Include "*.png","*.bin" -Recurse -ErrorAction SilentlyContinue | Remove-Item -Force
}
```

3. **文档与批次台账纪律（对齐 `AGENTS.md`）**：
   - 任何 `summary.json`、`*.png`、`.mscene.bin` 均严禁写入 `docs/` 或进入 Git 暂存区（提交前强制检查 `git diff --cached --name-status -- docs` 与 `npm.cmd run check:asset-meta`）。
   - 功能实现提交时在 `docs/testing-batches.md` 登记 `assets/prefab-instance-overrides/` 变更路径、`--verify-prefab-overrides` 与 `me-player` 双分辨率待测命令及风险项，按累计 3 个已提交功能／修复任务的批次节奏合并执行 Release 双端 GPU 验证；若使用隔离 `git worktree`，收尾前必须清理临时目录并执行 `git worktree prune`。
