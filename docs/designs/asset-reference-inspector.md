# 资产引用索引与缺失引用定位规格

- **任务编号**：`task_1299df84`
- **所属分期**：[unity-capability-roadmap.md](unity-capability-roadmap.md) Phase 1D／2E（项目资产身份治理、正反向依赖审计与缺失引用无损定位闭环）
- **源码与门禁基线**：`crates/me-base/src/id.rs` · `crates/me-platform/src/vfs.rs` · `crates/me-project/src/{lib.rs, paths.rs}` · `crates/me-asset/src/{lib.rs, meta.rs, sprite_index.rs, sprite_atlas.rs, tile.rs, rule_tile.rs, animation_index.rs, script_index.rs, material.rs}` · `crates/me-anim/src/{anim2d/asset.rs, controller.rs}` · `crates/me-script/src/{model.rs, schema.rs, loader.rs}` · `crates/me-scene/src/{format.rs, hierarchy.rs, record_keys.rs}` · `crates/me-editor/src/{asset_db.rs, scene_document.rs, state.rs}` · [check-arch.py](../../scripts/check-arch.py) · [check-frost-asset-meta.py](../../scripts/check-frost-asset-meta.py)
- **前置关联规格**：[project-scene-list.md](project-scene-list.md) · [prefab-instance-overrides.md](prefab-instance-overrides.md) · [tilemap-rule-tile.md](tilemap-rule-tile.md) · [physics-material-2d.md](physics-material-2d.md) · [sprite-normal-lighting-2d.md](sprite-normal-lighting-2d.md)

---

## 1. 范围、模块分层与首版可识别资源类型契约

### 1.1 设计边界与 `scripts/check-arch.py` 合规切分

本规格基于项目受管资产挂载目录与 `.meta` 128 位 `AssetGuid` 侧车，定义首版可识别资源分类矩阵、全量正反向引用边提取、可精确定位的五元组坐标、基于 `(FileStamp, Option<FileStamp>)` 的增量局部刷新、移动／改名／重导入与脏场景实时叠加、重复 `AssetGuid` 硬隔离、缺失与半缺失细分保护、零递归 $O(V + E)$ 有向依赖环检测，以及原创 18 文件确定性验收夹具与无窗口验证真值。

所有新增与修改模块严格遵守 `scripts/check-arch.py` 六项硬门禁：单 `.rs` 文件软上限 `<= 600` 行（硬上限 `<= 1000` 行）、无环 Crate DAG、`me-asset` 与 `me-project` 零 ECS（`me-ecs`／`me-app`）且零 `me-anim`／`me-script` 反向耦合、热路径 Crate 零 `serde_json` 依赖。`crates/me-editor/src/asset_db.rs`（当前 `666` 行）严禁继续堆叠引用逻辑，原 `find_references_in_scene` 缩减为 `<= 5` 行委托调用。

```mermaid
flowchart LR
    Base["me-base (AssetGuid)"]
    Proj["me-project (ProjectManifest / paths.rs)"]
    Asset["me-asset (ImporterKind + reference_graph/*)"]
    Sub["me-anim / me-script / me-render / me-vfx / me-physics"]
    Scene["me-scene (asset_references/*)"]
    Hosts["me-editor (asset_references/* + headless_asset_references.rs)"]

    Base --> Proj
    Base --> Asset
    Proj --> Asset
    Base --> Sub
    Asset --> Scene
    Sub --> Scene
    Asset --> Hosts
    Scene --> Hosts
```

| 所属 Crate | 目标模块路径 | 行数预算 | 核心职责与分层红线 |
| :--- | :--- | :---: | :--- |
| `me-asset` | 修改 `crates/me-asset/src/meta.rs`；新增 `crates/me-asset/src/reference_graph/{mod.rs, status.rs, delta.rs, cycle.rs, extract_assets.rs}` | 每文件 `<= 420` 行 | `ImporterKind` 补齐 `Prefab` 与 `PhysicsMaterial2D`；定义零 ECS、零 `serde_json` 的 `AssetCatalog`、`AssetReferenceGraph`、`ReferenceStatus`、增量文件戳状态机、迭代式 Tarjan SCC／三色 DFS，并提取 `me-project`／`me-asset` 原生资产出边。 |
| `me-scene` | 新增 `crates/me-scene/src/asset_references/{mod.rs, extract.rs, preserve.rs}` | 每文件 `<= 420` 行 | 提取 `SceneAsset`、`PrefabAsset`、活动 `&World`、`AnimationClip2D`、`AnimatorController` 与 `ScriptSchema`／相对 `import` 出边，经回调注入 `AssetReferenceGraph::apply_fs_delta`；封装显式保存时的非健康槽位原样保留守卫。 |
| `me-editor` | 新增 `crates/me-editor/src/asset_references/{mod.rs, index.rs, ping_focus.rs, panel_ui.rs, audit_panel.rs}` 与 `headless_asset_references.rs` | 每文件 `<= 480` 行 | 托管引用图与脏场景叠加生命周期，渲染 Reference Viewer、P0 冲突置顶审计面板、`[↻ Cycle]` 循环徽章，执行同场景／跨文件 `Ping & Focus` 及 `--nographics --verify-asset-reference-inspector`。 |

### 1.2 首版可识别资源类型矩阵与扩展名消歧契约

首版锁定 **14 个 `RecognizedAssetKind` 变体**，并在 `crates/me-asset/src/meta.rs`（保持 `ASSET_META_SCHEMA_VERSION = 2` 不变，无需升场景 Schema）中同步补齐 `ImporterKind::{Prefab, PhysicsMaterial2D}`：

| 序号 | `RecognizedAssetKind` | 标准扩展名／复合后缀（ASCII 小写匹配） | 权威 `.meta` `ImporterKind` | 历史侧车只读兼容 | 子资产寻址（`slice_id`） | 可持有出向引用 |
| :---: | :--- | :--- | :--- | :--- | :--- | :---: |
| 1 | `Scene` | `*.mscene.ron`（只读兼容平铺旧档 `*.mscene`） | `Scene` | 接受旧 `Raw` 侧车，显式保存升级为 `Scene` | 仅整资产（`0`） | **是**（实体组件级） |
| 2 | `Prefab` | `*.prefab.ron` | `Prefab` | 接受旧 `Raw` 侧车，显式保存升级为 `Prefab` | 仅整资产（`0`） | **是**（实体组件级） |
| 3 | `Sprite` | `*.png`, `*.jpg`, `*.jpeg`, `*.webp`（兼容存量 `*.tga`） | `Sprite` | 必须显式为 `ImporterKind::Sprite` | **支持**：整图 `0`；`Multiple` 下 `slice.id >= 1` | **是**（配对 `normal_map` 时） |
| 4 | `Texture` | `*.png`, `*.jpg`, `*.jpeg`, `*.webp`, `*.hdr`（兼容 `*.tga`） | `TextureColor` \| `TextureNormal` | `*.hdr` 恒归 `Texture`；光栅图 `importer != Sprite` 归 `Texture` | 仅整资产（`0`） | 否 |
| 5 | `SpriteAtlas` | `*.spriteatlas.ron` | `SpriteAtlas` | 严格要求 `SpriteAtlas` | 仅整资产（`0`） | **是**（`entries[i]`） |
| 6 | `Tile` | `*.tile.ron` | `Tile` | 严格要求 `Tile` | 仅整资产（`0`） | **是**（`sprite*` / 动画帧） |
| 7 | `RuleTile` | `*.ruletile.ron` | `RuleTile` | 严格要求 `RuleTile` | 仅整资产（`0`） | **是**（默认／规则／特定邻格） |
| 8 | `Animation2DClip` | `*.anim2d.ron` | `Animation2DClip` | 严格要求 `Animation2DClip` | 仅整资产（`0`） | **是**（离散图像帧轨） |
| 9 | `AnimatorController` | `*.controller.ron` | `AnimatorController` | 严格要求 `AnimatorController` | 仅整资产（`0`） | **是**（`states[s].motion_2d`） |
| 10 | `Script` | `*.js`, `*.mjs`, `*.ts`（**强制排除 `*.d.ts`**） | `Script` | `.meta` 显式为 `Raw` 时按 `ScriptAssetIndex` 排除挂载 | 仅整资产（`0`） | **是**（导出默认资产槽与相对 `import`） |
| 11 | `Material` | `*.mat`（兼容 `*.mat.ron`, `*.mmat`, `*.mmat.ron`） | `Material` | 接受旧 `Raw` 侧车 | 仅整资产（`0`） | **是**（PBR 贴图槽） |
| 12 | `GltfMesh` | `*.glb`, `*.gltf` | `GltfMesh` | 接受旧 `Raw` 侧车 | 仅整资产（`0`） | 否（内嵌资源首版不拆独立 `.meta`） |
| 13 | `Audio` | `*.wav`, `*.ogg`（**显式拒绝 `*.mp3`, `*.flac`**） | `Audio` | 接受旧 `Raw` 侧车 | 仅整资产（`0`） | 否 |
| 14 | `PhysicsMaterial2D` | `*.pmat2d.ron` | `PhysicsMaterial2D` | 接受旧 `Raw` 侧车，保存升级为 `PhysicsMaterial2D` | 仅整资产（`0`） | 否 |

**后缀判定、目录边界与子切片聚合铁律**：
1. **三阶段后缀优先级**：`classify_asset_file(rel_path, meta)` 先拦截 `.meta`、`.d.ts`、`.mscene.bin`、`.mcook`、`.tmp` 返回 `None`；再优先匹配全部复合双后缀 `*.<kind>.ron`（未列出的普通 `*.ron` 如 `meproject.ron`、测试事件脚本直接返回 `None`）；最后匹配单后缀并对光栅图像按 `meta.importer == Sprite` 消歧 `Sprite` 与 `Texture`。
2. **目录扫描硬排除**：从 `me_project::asset_mount(&project_root)` 递归扫描，每一层跳过 `Library/`（大小写不敏感）、`tmp/`、`.tmp/`、`.git/`、`.mengine/`、`target/`、`node_modules/`、隐藏项 `.*`、`*.d.ts` 以及一切符号链接与 Windows 重解析点（`FILE_ATTRIBUTE_REPARSE_POINT = 0x400`）；所有相对路径经 `me_project::contained_file` 拦截越界与保留设备名。
3. **`SpriteMode::Multiple` 双向寻址与父级孤立保护**：
   - 子切片精确查询 `incoming_exact(TargetKey::Asset { guid, sub_asset: SpriteSlice(s) })`（`s >= 1`）仅返回绑定 `slice_id == s` 的引用及覆盖该目录的 `SpriteAtlasEntry::Folder`；
   - 父文件查询 `incoming_for_asset(guid)` 与未引用资产（Unused Assets）审计自动聚合 `(guid, Primary)` 与全部 `(guid, SpriteSlice(s))` 入边——**只要任一子切片存在至少 1 条入边，父源图即判定为已被引用（In Use）**，严禁误判为孤立资产。

### 1.3 `meproject.ron` 根节点契约

`meproject.ron` 建模为纯依赖图根节点 `GraphRoot::ProjectManifest`（不属于 `RecognizedAssetKind`，无 `.meta`、无 `AssetGuid`，永不列入孤立资产）：

| 清单字段来源 | `field_path` | 目标期望类型 | `is_reachability_root` | 反向引用展示与门控规则 |
| :--- | :--- | :--- | :---: | :--- |
| `scenes == Some(list)` 且 `list[i].enabled == true` | `"scenes[{i}]"` | `Exact(Scene)` | **`true`** | 展示 `[Root · Build Index {b}] meproject.ron :: scenes[{i}]`（`b == 0` 附 `Startup` 徽标；与同步的 `startup_scene` 自动合并为单条权威边）。 |
| `scenes == Some(list)` 且 `list[i].enabled == false` | `"scenes[{i}]"` | `Exact(Scene)` | **`false`** | **仍展示** `[Disabled in Build Settings]` 入边防止误删草稿场景，但不向其下游传导构建可达性。 |
| `scenes == None` 且 `startup_scene` 非空 | `"startup_scene"` | `Exact(Scene)` | **`true`** | 展示 `[Root · Startup Scene] meproject.ron :: startup_scene`。 |
| `script_entry` 非空（或命中约定入口脚本） | `"script_entry"` | `Exact(Script)` | **`true`** | 展示 `[Root · Script Entry] meproject.ron :: script_entry`。 |

---

## 2. 全量引用数据来源、可定位五元组坐标与一键定位契约

### 2.1 正反向引用边数据结构与确定性全序

每条引用边携带唯一的源端五元组定位坐标 `(container_rel_path, stable_id, entity_hierarchy_path, component_kind, field_path)`，并在 `outgoing_edges` 与 `incoming_edges` 中强制按**五元组排序键**严格升序存储（零 `HashMap` 随机序泄漏，且数组／槽位下标按数值升序排列以确保 `options[2] < options[10]`）：

$$\text{EdgeSortKey}(e) = \bigl(e.\text{container\_rel\_path},\; e.\text{stable\_id},\; e.\text{component\_order},\; e.\text{sort\_index},\; e.\text{field\_path}\bigr)$$

其中 `sort_index: i64` 对 `array_or_slot_index == None` 取 `-1`，对 `Some(k)` 取 `i64::from(k)`；`container_rel_path` 与 `field_path` 统一以 `'/'` 分隔并按 UTF-8 字节序比较。

```rust
// crates/me-asset/src/reference_graph/mod.rs
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Ord, PartialOrd, Hash, Serialize, Deserialize)]
pub enum SubAssetKey {
    #[default]
    Primary,          // 整资产或 Sprite slice_id == 0
    SpriteSlice(u32), // SpriteMode::Multiple 下的非零 slice_id >= 1
}

#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd, Hash, Serialize, Deserialize)]
pub enum TargetKey {
    Asset { guid: AssetGuid, sub_asset: SubAssetKey },
    PathOnly { rel_path: String, sub_asset: SubAssetKey },
    Folder { rel_path: String },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash, Serialize, Deserialize)]
pub enum ReferenceHostComponent {
    ProjectManifestRoot,                   // component_order = 0
    AssetRoot(RecognizedAssetKind),        // component_order = 0
    PrefabInstance,                        // component_order = 1
    SpriteRenderer,                        // component_order = 20
    UiImage,                               // component_order = 30
    UiDropdown,                            // component_order = 32
    Collider2D,                            // component_order = 41
    TilemapCollider2D,                     // component_order = 42
    AnimationPlayer2D,                     // component_order = 50
    Tilemap,                               // component_order = 60
    ScriptSlot,                            // component_order = 70
    ParticleSystem2D,                      // component_order = 80
    AudioSource,                           // component_order = 90
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct AssetReferenceEdge {
    pub container_rel_path: String,
    pub container_guid: Option<AssetGuid>,
    pub stable_id: u64,                     // 工程清单与纯资产文件固定为 0；场景/Prefab 实体 >= 1
    pub entity_hierarchy_path: String,      // 纯资产文件为 ""；实体按先序拼接如 "HUD/IconSlot"
    pub component_kind: ReferenceHostComponent,
    pub component_order: u16,
    pub array_or_slot_index: Option<u32>,
    pub field_path: String,
    pub target_key: TargetKey,
    pub authored_guid: Option<AssetGuid>,   // 全零 GUID 在提取期归一化为 None
    pub authored_path: String,
    pub authored_slice_id: u32,
    pub expected_kind: ExpectedAssetKind,
    pub status: ReferenceStatus,
    pub path_hint: PathHintStatus,
    pub from_live_overlay: bool,
}
```

**`entity_hierarchy_path` 四步确定性构造规则**：
1. 在 `SceneAsset.entities` 或 `PrefabAsset.entities` 中按 `(sibling_index, record_order, stable_id)` 升序建立同父兄弟表（悬空或自指 `parent_id` 视为根 `None`）；
2. 空名称实体回退为 `Entity_{stable_id}`，段名内部出现的 `'/'` 转义为 `"\\/"`；
3. 同父下清洗后段名出现 `>= 2` 次时，按兄弟升序追加 `[#0]`、`[#1]` 消歧后缀；
4. 带 `HashSet<u64>` 防环回溯祖先链并以 `'/'` 拼接（如 `"HUD/IconSlot"`、`"Actors/Hero"`）。

### 2.2 实体级与资产级正向引用提取全表

提取器对所有 `EntityRecord`（**无论 `record.active` 或组件 `enabled` 真假一律提取**）及结构化资产按以下精确坐标产出引用边（`Unassigned` 全空槽位跳过不产边）：

| 载体层级 | 宿主组件／资产类型 | 源码数据槽位 | `field_path` 精确格式 | `array_or_slot_index` | `expected_kind` 与子资产 | 关键提取与去重规则 |
| :--- | :--- | :--- | :--- | :---: | :--- | :--- |
| **实体级** | `PrefabInstance` | `record.prefab_link.source` | `"source_prefab"` | `None` | `Exact(Prefab)`, `0` | **实例根单点产出**：仅在 `stable_id == instance_root_id`（或根缺失的孤立残余节点）产出 `1` 条边，多节点实例绝不重复产 $N$ 条。 |
| **实体级** | `SpriteRenderer` | `record.sprite.{sprite_guid, sprite_path, sprite_slice_id}` | `slice_id == 0` 取 `"sprite"`；<br/>`slice_id >= 1` 取 **`"sprite_slice_id"`** | `None` | `Exact(Sprite)`, `sprite_slice_id` | 三字段全空／零时视为未赋图跳过。 |
| **实体级** | `UiImage` | `record.ui_image.{sprite_guid, sprite_path, sprite_slice_id}` | `slice_id == 0` 取 `"sprite"`；<br/>`slice_id >= 1` 取 **`"sprite_slice_id"`** | `None` | `Exact(Sprite)`, `sprite_slice_id` | 纯色无贴图 `UiImage` 跳过。 |
| **实体级** | `UiDropdown` | `record.ui_dropdown.options[i]` | `"options[{i}].sprite"` | `Some(i)` | `Exact(Sprite)`, `sprite_slice_id` | 仅对含非空精灵引用或非零 `slice_id` 的选项产边。 |
| **实体级** | `Collider2D` / `TilemapCollider2D` | `material` + `material_path` | `"material"` | `None` | `Exact(PhysicsMaterial2D)`, `0` | 内联参数态跳过；绑定共享材质产 `1` 条边。 |
| **实体级** | `AnimationPlayer2D` | `record.animation_player_2d.driver` | `"driver"` | `None` | `Timeline` $\to$ `Exact(Animation2DClip)`；<br/>`Animator` $\to$ `Exact(AnimatorController)` | `AnimationDriver2D::Unassigned` 跳过。 |
| **实体级** | `Tilemap` | `SerializedTilemap.tiles[i]` | `"tiles[{i}]"` | `Some(i)` | `LogicalTile`（`Tile` \| `RuleTile`）, `0` | 按 `SerializedTilemap` 的升序去重调色板每项产 **`1` 条**汇总边（禁止按数万瓦片格重复产边）。 |
| **实体级** | `ScriptSlot`（脚本本体） | `record.scripts` 中 `slot.{slot_id, script_guid, script_path}` | `"ScriptSlot[{slot_id}].script"` | `Some(slot.slot_id)` | `Exact(Script)`, `0` | 使用稳定 1 基 `slot_id`（严禁用 `Vec` 下标）。 |
| **实体级** | `ScriptSlot`（实例字段覆盖） | `slot.fields` 中 `ScriptFieldValue::AssetRef { guid, path }` | `"ScriptSlot[{slot_id}].fields[{key}]"` | `Some(slot.slot_id)` | `AnyRecognized`, `0` | 仅当实例显式保存了非空 `AssetRef`（含 `Orphaned` 保留字段）时产边；显式置空 `(None, "")` 跳过，脚本默认资产槽统一归属 `Script` 资产自身提取（使场景提取保持纯 RON 零 VM 开销）。 |
| **实体级** | `ParticleSystem2D` | `record.particle_system_2d.{sprite_guid, sprite_path, sprite_slice_id}` | `slice_id == 0` 取 `"sprite"`；<br/>`slice_id >= 1` 取 `"sprite_slice_id"` | `None` | `Exact(Sprite)`, `sprite_slice_id` | 默认程序化软圆粒子跳过。 |
| **实体级** | `AudioSource` | `record.audio_source.clip` | `"clip"` | `None` | `Exact(Audio)`, `0` | `None` 与内置合成音 `BuiltIn` 跳过。 |
| **资产级** | `TileAsset` | `*.tile.ron` 基底与动画帧 | 基底：`"sprite"`（`0`）或 **`"sprite_slice_id"`**（`>=1`）；帧：`"animation.frames[{k}].sprite"` | 基底 `None` / 帧 `Some(k)` | `Exact(Sprite)`, 对应 `slice_id` | 动画帧 `sprite_guid == None` 时继承基底 `(sprite_guid, sprite_path)`。 |
| **资产级** | `RuleTileAsset` | `*.ruletile.ron` 默认、规则与特定邻格 | `"default_sprite"`、`"rules[{r}].sprites[{k}]"`、`"rules[{r}].neighbors[{n}]"` | `None` / `Some(r)` / `Some(n)` | 精灵：`Exact(Sprite)`；特定邻格：`LogicalTile` | 遍历全部规则（含 `enabled == false` 与遮蔽规则）；规则 `sprite_guid == None` 时继承外层默认源图并组合本规则 `sprite_slice_id`。 |
| **资产级** | `SpriteAtlas` | `*.spriteatlas.ron` `entries[i]` | `"entries[{i}]"` | `Some(i)` | `Exact(Sprite)` / `Folder` | `Sprite` 变体精确指向 `(guid, slice_id)`；`Folder` 变体递归展开目录内全部 `Sprite`（含子切片）。 |
| **资产级** | `AnimationClip2D` | `*.anim2d.ron` `tracks[t].kind` | `"tracks[{t}].keys[{k}]"` | `Some(k)` | `Exact(Sprite)`, `key.value.sprite_slice_id` | 仅提取离散 `SpriteFrame` 与 `ImageFrame` 关键帧；连续浮点／颜色轨道不产边。 |
| **资产级** | `AnimatorController` | `*.controller.ron` `states[s].motion_2d` | `"states[{s}].motion_2d"` | `Some(s)` | `Exact(Animation2DClip)`, `0` | `motion_2d == None`（含内置占位 `motion: String`）跳过。 |
| **资产级** | `Script` | `export default { fields }` 与静态相对 `import` | `"fields[{key}].default"`、`"imports[{i}]"` | `None` / `Some(i)` | 默认槽：`AnyRecognized`；导入：`Exact(Script)` | 通过 `ScriptSchemaCache` 提取非空 `type: "asset"` 默认值，并按 `ProjectResolver` 解析 `./`、`../` 模块导入。 |
| **资产级** | `Material` / `Sprite.meta` | PBR 四贴图槽 / 2D 法线侧车槽 | `"base_color_texture"` 等 / `"sprite.normal_map"` | `None` | `Exact(Texture)` / `Exact(Sprite)` | 非零引用时提取 `1` 条边。 |

### 2.3 一键定位（Ping & Focus）同场景 5 步闭环与跨文件零破坏保护

点击 Reference Viewer 或审计面板中的任意引用项时，**严禁静默覆盖未保存脏场景（`state.scene_dirty == true`）或意外向当前场景实例化 Prefab**：

1. **分支 A — 当前已打开活动场景内的 `EntityField`（5 步同帧直达）**：
   当宿主等于当前活动编辑场景且 `app.world` 命中存活 `stable_id` 时，同帧依次执行：
   - **Step 1**：展开并激活 `Hierarchy` 与 `Inspector` 停靠面板（`fold_hierarchy = false`）；
   - **Step 2**：清空 `hierarchy_search`，从 `collapsed_nodes` 移除 `SCENE_ROOT_KEY` 及从目标实体沿 `ParentEntity` 回溯的全部祖先节点（带 `HashSet` 防环）；
   - **Step 3**：同步 `locked_entity`（若 `inspector_locked` 为真），调用 `select_entity(Some(target_entity), app)`，滚动 `hier_scroll` 并脉冲闪烁目标行；
   - **Step 4**：解除目标组件折叠头（如移除 `canvas_fields_folded` 中的 `"ui_image"`／`"sprite"`／`"tilemap"`、切到对应 `UiDropdown` 分页、展开 `script_ui.folded_slots` 与 `orphans`）；
   - **Step 5**：滚动 `insp_scroll` 至精确字段锚点（如 `slice_id >= 1` 时聚焦 `"Insp_UiImage_sprite_slice_id"`，回退外层 `"Insp_UiImage_sprite"`）并渲染脉冲高亮，全过程 `scene_dirty` 零变化。
2. **分支 B — 未打开场景、`Prefab`、结构化资产与 `meproject.ron`（只读零副作用定位）**：
   - 保持当前活动场景、`app.world`、`scene_dirty` 与 `TransactionLog` **100% 不变**；
   - 打开 `Project` 面板，清空搜索与类型过滤，展开父目录链并选中闪烁宿主文件（若带 `slice_id >= 1` 同步展开精灵切片子项）；
   - 在 Reference Viewer 详情卡结构化展示完整五元组坐标（如 `Host: assets/scenes/Sanctum.mscene.ron [Scene]`、`Entity: Canvas/HUD/WeaponDropdown (#1042)`、`Field: UiDropdown :: options[2].sprite`）。
   - 仅当用户对未打开 `Scene` 显式点击辅助按钮 **`[Open Scene & Locate…]`** 时：若 `is_playing` 则提示先退出运行态；若 `scene_dirty == false` 则打开目标场景并衔接分支 A；若 `scene_dirty == true` 则强制弹出阻塞模态框 **`[Save & Open]` / `[Discard Changes]` / `[Cancel]`**（保存失败立即中止切场）。

---

## 3. 增量文件戳更新、移动重导入刷新与脏场景实时叠加

### 3.1 基于 `(FileStamp, Option<FileStamp>)` 的局部更新协议

`AssetCatalog` 复用 `me_platform::FileStamp { modified_ns: u128, len: u64 }` 记录每个资产主文件与配对 `.meta` 的时间戳和字节长度 `AssetStampPair { content_stamp, meta_stamp }`，维护 `by_path: HashMap<String, AssetCatalogEntry>`、`by_guid: HashMap<AssetGuid, GuidLocation>`（`Unique(String)` \| `Duplicate(BTreeSet<String>)`）及反向路径提示索引 `hint_guids_by_path: BTreeMap<String, BTreeSet<AssetGuid>>`：

| 变更事件 | `AssetCatalog` 更新 | 重解析磁盘文件范围 | 受影响入边状态迁移 `(ReferenceStatus, PathHintStatus)` |
| :--- | :--- | :--- | :--- |
| **文件戳与 `.meta` 戳均未变** | 无操作 | **`0` 个文件**（$O(1)$ 跳过） | 保持不变 |
| **仅 `.meta` 变更**（如删除／恢复 `SpriteSlice` 或切换 `ImporterKind`） | 重读该 `.meta`（复用缓存图像头宽高 `[w, h]`），重算 `valid_slice_ids` 与 `importer` | **仅该 `.meta` `1` 个侧车**（`0` 个场景／Prefab 重解析） | 遍历 `incoming_edges` 中 `(guid, Primary..=SpriteSlice(MAX))` 连续区间：被删切片边 `Resolved -> MissingSubAsset`，恢复后 `-> Resolved`；导入器不兼容边 `-> CorruptTarget(KindMismatch)`。 |
| **跨目录移动或 `F2` 重命名**（`P1 -> P2`，`AssetGuid = g` 不变） | **$O(1)$** 将 `by_guid[g]` 从 `P1` 更新为 `P2`，迁移 `by_path` 条目 | **`0` 个引用方文件**（若被移文件自身含出边，直接内存改 `container_rel_path` 键并重归位，免重解析 RON） | • `guid == Some(g)` 入边：**继续保持 `Resolved(g, P2)`**，且当 `authored_path != P2` 时标记非阻塞 `PathHintStatus::StalePathHint { current_rel_path: P2 }`（移回 `P1` 自动恢复 `Current`）；<br/>• `PathOnly(P1)` 纯路径边：`Resolved -> MissingAsset`（移回或放入 `P2` 时自动重求值）。<br/>• **只读铁律**：绝不静默改写磁盘上任何未保存引用方文件；仅在引用方显式执行保存（`Ctrl+S`）时刷新落盘路径并清零 `StalePathHint`。 |
| **整文件及 `.meta` 删除与跨目录恢复** | 删除时移除 `by_path` 与 `by_guid[g]`；恢复至 `P_new` 时 $O(1)$ 重新注册 `g -> P_new` | **`0` 个引用方文件**（恢复时仅按需解析该文件自身出边） | 删除后指向 `g` 的入边转为 `MissingAsset(NotFound)`（完整保留原 `guid`、`authored_path`、`slice_id`）；恢复原文件与 `.meta`（无论原路径或新子目录 `P_new`）后**当帧自动恢复为 `Resolved`**！ |
| **旧路径 `P1` 放入不同 GUID 新资产**（`g_new != g_old`） | 注册 `by_guid[g_new] = P1` | 仅新资产自身（若含出边） | 通过 `hint_guids_by_path[P1]` $O(\log N)$ 定位旧 `g_old` 边，精确标记为 `MissingAsset(PathReplacedByDifferentGuid { expected_guid: g_old, actual_guid: g_new })`，严禁串绑。 |

### 3.2 当前打开脏场景内存实时叠加层（Live World Overlay）

为保证编辑未保存场景时引用检视与缺失审计零延迟同步，且放弃保存时不留脏残留，`AssetReferenceGraph` 维护 `shadowed_disk_baselines` 与单调版本号 `scene_edit_revision: u64`：

1. **只读无侵入提取**：仅当 `commit_tx`、`undo`、`redo` 或组件修改递增 `scene_edit_revision` 时，对不可变 `&World` 调用 `extract_live_world_edges`（空闲帧 `0` 开销；未落盘新建场景使用哨兵键 `"assets/__unsaved__/ActiveScene.mscene.ron"`）。
2. **遮蔽与差集拼接**：首次变脏时将该场景原磁盘出边移入 `shadowed_disk_baselines`，将实时出边（`from_live_overlay = true`）与旧出边做有序差集同步至 `outgoing_edges` 与 `incoming_edges`；`Ctrl+Z / Ctrl+Y` 实时重算差集。
3. **保存定格、弃改回退与 `Play/Stop` 冻结**：
   - 按 `Ctrl+S` 保存成功：用刷新路径后的正式出边定格新基线、同步最新 `AssetStampPair` 并清空遮蔽备份（下次 `apply_fs_delta` 命中文件戳 $O(1)$ 跳过）；
   - 不保存切换场景或新建默认场景：弹出 `shadowed_disk_baselines` 并按当前 `AssetCatalog` 重求值恢复原磁盘引用集（`0` 次磁盘 RON 重读）；
   - `Play Mode` 期间冻结编辑态叠加层，运行期临时生成的子弹或销毁实体绝不污染项目级引用图，`Stop` 后精确还原进入前状态。

---

## 4. 重复身份硬隔离、缺失分类保护与有向依赖环算法

### 4.1 重复 `AssetGuid` 硬隔离（`DuplicateGuidGroup`）与目录卫生分类

1. **跨类型全量侧车判重与 P0 置顶报警**：
   - 扫描范围覆盖受管资产目录内全部可见 `.meta`（含配对源文件的 `.meta` 与无源文件的孤立 `.meta`；全零 `AssetGuid::ZERO` 单独归入 `CorruptSidecar(ZeroGuid)`）。
   - 凡 `>= 2` 份可见 `.meta` 携带同一非零 `guid`，立即生成 `DuplicateGuidGroup { guid, paths: Vec<String> }`（`paths` 按 UTF-8 字节序严格升序存储冲突侧车相对路径，并固定在审计面板 **P0 最高优先级置顶区**）。
   - **严禁盲猜掩盖冲突**：一旦命中 `DuplicateGuidGroup`，全工程所有 `authored_guid == Some(guid)` 的引用边（无论其 `authored_path` 是否恰好等于某一份冲突路径、无论遍历顺序或时间戳新旧）**一律降级为 `ReferenceStatus::DuplicateIdentity { guid }`**，并在传递闭包边界停止向下游展开；删除多余副本或对副本执行 `Assign New GUID` 使 `guid` 唯一后，当帧自动恢复为 `Resolved`。
2. **目录与越界路径卫生分类**：
   - **裸源资产（`BareSourceAsset`）**：源文件存在但无 `.meta`——只读扫描严禁静默落盘建 `.meta`，命中边标记为 `ReferenceStatus::MissingSidecar`；
   - **孤立侧车（`OrphanSidecar`）**：`.meta` 存在但配对源文件缺失——严禁注册为存活资产或静默删除 `.meta`，唯一 GUID 命中边标记为 `ReferenceStatus::MissingAsset(OrphanSidecarOnly)`；
   - **越界非法路径提示（`InvalidPathHint`）**：含 `..`、盘符、保留设备名、软链重解析点或越出 `contained_file(&project.root, ...)` 的路径提示在词法／元数据阶段立即阻断，**零越界磁盘读取**。

### 4.2 确定性 5 步状态求值与零静默抹除铁律

每条非空引用边严格按以下短路优先级求值出唯一 `ReferenceStatus`：
1. **路径安全边界预检**（`relative_path` + `contained_file`，零越界 I/O）；
2. **`DuplicateGuidGroup` 查表**：命中重复 GUID $\to$ `DuplicateIdentity`；
3. **存在性与侧车现场分流**：未命中存活资产时，依次判定 `MissingAsset(OrphanSidecarOnly)` $\to$ `InvalidPathHint` $\to$ `MissingSidecar` $\to$ `CorruptTarget(CorruptSidecar)` $\to$ `MissingAsset(PathReplacedByDifferentGuid)` $\to$ 纯路径命中转第 4 步 $\to$ `MissingAsset(NotFound)`；
4. **侧车、类型与头部校验**：导入器与 `expected_kind` 冲突（如将 `Tile` 填入 `AnimationPlayer2D` Clip 槽）或 RON／图像头损坏 $\to$ `CorruptTarget(KindMismatch | ParseOrHeaderError)`；
5. **子切片校验（`authored_slice_id >= 1`）**：源图非 `Multiple`、切片 ID 不存在或 `rect_px` 越出图像宽高 $\to$ **`MissingSubAsset`**（**严禁回退整图 `slice_id = 0` 掩盖错误**）；全部通过 $\to$ **`Resolved`**。

> [!IMPORTANT]
> **零静默抹除铁律（Non-Destructive Preservation）**：仅当 `matches!(status, ReferenceStatus::Resolved { .. })` 为真时，显式保存允许刷新 `path_hint` 与补齐 `guid`。在 `DuplicateIdentity`、`MissingAsset`、`MissingSidecar`、`MissingSubAsset`、`CorruptTarget`、`InvalidPathHint` 任一异常态下，场景／资产加载、Inspector 检视（严禁下拉框把失效 `slice_id` 钳回 `0`）、修改同实体无关属性及按 `Ctrl+S` 保存，均必须 **100% 字节级原样保留原作者的 `(guid, path_hint, slice_id)`**；仅允许用户显式点击槽位 `Clear` 或主动赋予新资产（且必须入 `TransactionLog` 可 `Ctrl+Z` 撤销）。

### 4.3 零递归 $O(V + E)$ 有向依赖环检测与规范化 `CycleChain`

针对跨 Prefab 脚本 `AssetRef` 互引、脚本默认资产槽与 Prefab／Scene 互引、`RuleTile` 特定邻格互指、ES 模块互导及手改 Prefab 结构环，投影图将已索引节点按 `rel_path` UTF-8 升序编号为 $0 \dots |V|-1$，对节点对 $(u, v)$ 去重为单条资产级有向边（保留最小 `EdgeSortKey` 见证 `CycleHop`），严禁编写任何函数调用栈递归 `fn dfs`：

1. **全局迭代式 Tarjan SCC（时间 $O(V + E)$，空间 $O(V)$）**：使用显式堆栈 `call_stack: Vec<(u32, usize)>` 与 `tarjan_stack: Vec<u32>` 识别所有含环强连通分量（$|C| \ge 2$ 或含自环 $u \to u$），从分量内最小编号顶点 $v_{\min}$ 执行最短回环 BFS 生成代表 `CycleChain`。
2. **有界传递闭包 `transitive_dependencies(root)` 与 `transitive_dependents(target)`（迭代式三色标记 DFS）**：
   - 每个顶点仅在 `White -> Gray` 时压栈展开 **至多 `1` 次**（`expanded_vertices <= |V|`）；
   - 遇到 `Gray` 活跃祖先回边立即记录有向环（单次查询上限 `MAX_EXTRACTED_CYCLES_PER_QUERY = 64`）且绝不二次压栈；遇到 `Black` 已完成汇合节点（如菱形共享贴图）$O(1)$ 直接跳过；
   - **最小起点规范化（`canonicalize_cycle_chain`）**：反向遍历捕获的环先翻转为正向 `"引用方 -> 被依赖方"` 序列 $R[0..k]$，再取唯一最小 UTF-8 路径下标 $m = \arg\min_{0 \le i < k} \text{rel\_path}(R[i])$ 循环左移 $m$ 位并闭合末尾 `nodes[k] == nodes[0]`，确保从环上任意节点发起正向或反向查询均输出 **100% 字节级相同的 `CycleChain`**。
   - **UI 树展开防死锁**：Inspector 与 Reference Viewer 顶栏渲染琥珀色 `[↻ Cycle]` 徽章；层级树每条分支维护 `branch_ancestors: BTreeSet<AssetNodeKey>`，一旦子节点重现于当前分支祖先集，强制隐藏展开箭头 `▸` 并显示内联 `[↻ Cycle -> <node>]`。

---

## 5. 原创验收夹具、引用集合／定位真值与后台零残留验证

### 5.1 原创 18 文件确定性夹具集（`assets/asset-reference-inspector/`）

实现任务在 `assets/asset-reference-inspector/` 提交 **9 个无外部版权依赖的原创项目资产 + 9 个配对 `schema_version: 2` `.meta` 侧车**（共 18 个仓库文件；沙箱验证时在 `<out>/project/meproject.ron` 生成无侧车工程根清单，且扩展 `scripts/check-frost-asset-meta.py` 使 `npm run check:asset-meta` 全量校验通过）：

| 编号 | 相对路径（设 `P = "assets/asset-reference-inspector"`） | 类型 / `ImporterKind` | 确定性 UUID / RON 16 字节 `AssetGuid` | 关键内容契约 |
| :---: | :--- | :--- | :--- | :--- |
| **R0** | `meproject.ron` *(沙箱根，无 `.meta`)* | `GraphRoot` | — | `startup_scene` 与 `scenes[0]`（`enabled: true`）指向 `RefAudit.mscene.ron`。 |
| **A1** | `{P}/AtlasSheet.png` (+ `.meta`) | `Sprite` / `Sprite` | `10000001-0001-4001-8001-000000000001`<br/>`((16,0,0,1,0,1,64,1,128,1,0,0,0,0,0,1))` | 纯 Python `zlib` 生成的 `32×16` RGBA8 PNG；`Multiple` 模式含 `slice_id = 1`（`"GroundTile"`, `[0,0,16,16]`）与 `slice_id = 2`（`"HudIcon"`, `[16,0,16,16]`, 九宫 `border = 2`）。 |
| **A2** | `{P}/AuditAtlas.spriteatlas.ron` (+ `.meta`) | `SpriteAtlas` | `10000002-0002-4002-8002-000000000002` | `entries[0..1]` 显式引用 `AtlasSheet.png` 的 `slice_id = 1, 2`；自身入度为 `0`（全库唯一未引用孤立候选）。 |
| **A3** | `{P}/Ground.tile.ron` (+ `.meta`) | `Tile` | `10000003-0003-4003-8003-000000000003` | 引用 `(G_SHEET, slice_id = 1)`。 |
| **A4** | `{P}/Wall.ruletile.ron` (+ `.meta`) | `RuleTile` | `10000004-0004-4004-8004-000000000004` | `default_sprite` 指 `(G_SHEET, 1)`；`rules[0]` 继承外层源图 `slice_id = 1`，且 `neighbors[1] = Specific(G_GROUND)`。 |
| **A5** | `{P}/HeroAnim.anim2d.ron` (+ `.meta`) | `Animation2DClip` | `10000005-0005-4005-8005-000000000005` | `tracks[0]`（`SpriteFrame`）两关键帧分别指 `(G_SHEET, 1)` 与 `(G_SHEET, 2)`；`tracks[1]`（`SpriteOpacity`）产 `0` 边。 |
| **A6** | `{P}/HeroCtrl.controller.ron` (+ `.meta`) | `AnimatorController` | `10000006-0006-4006-8006-000000000006` | `states[0].motion_2d = Some(HeroAnim)`；`states[1]`（`"Rest"`, `motion_2d: None`）产 `0` 边。 |
| **A7** | `{P}/CycleA.js` (+ `.meta`) | `Script` | `10000007-0007-4007-8007-000000000007` | `export default { fields: { spawnPrefab: { type: "asset", default: { guid: G_PREFAB, path: "{P}/CyclePrefab.prefab.ron" } } }, onStart() {} }`。 |
| **A8** | `{P}/CyclePrefab.prefab.ron` (+ `.meta`) | `Prefab` | `10000008-0008-4008-8008-000000000008` | 单实体 `#500 "CycleRoot"` 挂载 `ScriptSlot[1] -> CycleA.js`，实例字段 `spawnPrefab` 显式置空 `(None, "")`，与 `CycleA.js` 构成二元有向环。 |
| **A9** | `{P}/RefAudit.mscene.ron` (+ `.meta`) | `Scene` | `10000009-0009-4009-8009-000000000009` | 含 7 个实体：`#10 MainCamera`、`#20 WorldGrid`、`#21 WorldGrid/TerrainMap`（`Tilemap` 含 `Ground` 2 格 + `Wall` 1 格，调色板去重为 2 边）、`#30 Actors`、`#31 Actors/Hero`（`SpriteRenderer` `slice_id = 1` + `AnimationPlayer2D` `Animator(HeroCtrl)`）、`#32 Actors/CycleSpawner`（`PrefabInstance(CyclePrefab)` + `ScriptSlot[1](CycleA.js)`）、`#40 HUD`、`#41 HUD/IconSlot`（`UiImage` `slice_id = 2`）。 |

### 5.2 初始基线（`T0`）19 条原子引用边与正反向集合真值表

初始干净基线 `T0` 下，全工程共提取 **19 条**原子有向边（`E01..E19`，全部为 `Resolved + Current`）：

| 边 ID | `container_rel_path` | `stable_id` | `entity_hierarchy_path` | `component_kind` | `field_path` | 目标 `(target_rel_path, slice_id)` |
| :---: | :--- | :---: | :--- | :--- | :--- | :--- |
| **E01** | `"meproject.ron"` | `0` | `""` | `ProjectManifestRoot` | `"scenes[0]"` | `("{P}/RefAudit.mscene.ron", 0)` |
| **E02** | `"{P}/AuditAtlas.spriteatlas.ron"` | `0` | `""` | `AssetRoot(SpriteAtlas)` | `"entries[0]"` | `("{P}/AtlasSheet.png", 1)` |
| **E03** | `"{P}/AuditAtlas.spriteatlas.ron"` | `0` | `""` | `AssetRoot(SpriteAtlas)` | `"entries[1]"` | `("{P}/AtlasSheet.png", 2)` |
| **E04** | `"{P}/Ground.tile.ron"` | `0` | `""` | `AssetRoot(Tile)` | `"sprite_slice_id"` | `("{P}/AtlasSheet.png", 1)` |
| **E05** | `"{P}/Wall.ruletile.ron"` | `0` | `""` | `AssetRoot(RuleTile)` | `"default_sprite"` | `("{P}/AtlasSheet.png", 1)` |
| **E06** | `"{P}/Wall.ruletile.ron"` | `0` | `""` | `AssetRoot(RuleTile)` | `"rules[0].neighbors[1]"` | `("{P}/Ground.tile.ron", 0)` |
| **E07** | `"{P}/Wall.ruletile.ron"` | `0` | `""` | `AssetRoot(RuleTile)` | `"rules[0].sprites[0]"` | `("{P}/AtlasSheet.png", 1)` |
| **E08** | `"{P}/HeroAnim.anim2d.ron"` | `0` | `""` | `AssetRoot(Animation2DClip)` | `"tracks[0].keys[0]"` | `("{P}/AtlasSheet.png", 1)` |
| **E09** | `"{P}/HeroAnim.anim2d.ron"` | `0` | `""` | `AssetRoot(Animation2DClip)` | `"tracks[0].keys[1]"` | `("{P}/AtlasSheet.png", 2)` |
| **E10** | `"{P}/HeroCtrl.controller.ron"` | `0` | `""` | `AssetRoot(AnimatorController)` | `"states[0].motion_2d"` | `("{P}/HeroAnim.anim2d.ron", 0)` |
| **E11** | `"{P}/CycleA.js"` | `0` | `""` | `AssetRoot(Script)` | `"fields[spawnPrefab].default"` | `("{P}/CyclePrefab.prefab.ron", 0)` |
| **E12** | `"{P}/CyclePrefab.prefab.ron"` | `500` | `"CycleRoot"` | `ScriptSlot` | `"ScriptSlot[1].script"` | `("{P}/CycleA.js", 0)` |
| **E13** | `"{P}/RefAudit.mscene.ron"` | `21` | `"WorldGrid/TerrainMap"` | `Tilemap` | `"tiles[0]"` | `("{P}/Ground.tile.ron", 0)` |
| **E14** | `"{P}/RefAudit.mscene.ron"` | `21` | `"WorldGrid/TerrainMap"` | `Tilemap` | `"tiles[1]"` | `("{P}/Wall.ruletile.ron", 0)` |
| **E15** | `"{P}/RefAudit.mscene.ron"` | `31` | `"Actors/Hero"` | `SpriteRenderer` | `"sprite_slice_id"` | `("{P}/AtlasSheet.png", 1)` |
| **E16** | `"{P}/RefAudit.mscene.ron"` | `31` | `"Actors/Hero"` | `AnimationPlayer2D` | `"driver"` | `("{P}/HeroCtrl.controller.ron", 0)` |
| **E17** | `"{P}/RefAudit.mscene.ron"` | `32` | `"Actors/CycleSpawner"` | `PrefabInstance` | `"source_prefab"` | `("{P}/CyclePrefab.prefab.ron", 0)` |
| **E18** | `"{P}/RefAudit.mscene.ron"` | `32` | `"Actors/CycleSpawner"` | `ScriptSlot` | `"ScriptSlot[1].script"` | `("{P}/CycleA.js", 0)` |
| **E19** | `"{P}/RefAudit.mscene.ron"` | `41` | `"HUD/IconSlot"` | `UiImage` | `"sprite_slice_id"` | `("{P}/AtlasSheet.png", 2)` |

**逐目标正反向汇总与有序真值断言**：
- **`A1: AtlasSheet.png`**：正向依赖 `[]`；聚合反向引用 `incoming_for_asset` 按 `EdgeSortKey` 严格为 **`[E02, E03, E04, E08, E09, E15, E19, E05, E07]`**（共 **9** 条；其中 `(G_SHEET, Primary)` 为 `0` 条、`SpriteSlice(1)` 为 `[E02, E04, E08, E15, E05, E07]` **6** 条、`SpriteSlice(2)` 为 `[E03, E09, E19]` **3** 条，父图判定为 **In Use**）。
- **`A2: AuditAtlas.spriteatlas.ron`**：直接出边 `[E02, E03]`，反向入边 **`[]`（0 条）**，全工程未引用孤立资产集合精确等于 **`["{P}/AuditAtlas.spriteatlas.ron"]`**。
- **`A3: Ground.tile.ron`**：出边 `[E04]`；有序入边 **`[E13, E06]`**（2 条）。
- **`A4: Wall.ruletile.ron`**：出边 `[E05, E06, E07]`，传递依赖 `[AtlasSheet.png, Ground.tile.ron]`（`expanded_vertices = 3`，菱形边命中 `Black` 跳过）；入边 **`[E14]`**（1 条）。
- **`A5: HeroAnim.anim2d.ron`** / **`A6: HeroCtrl.controller.ron`**：`A5` 出边 `[E08, E09]`、入边 `[E10]`；`A6` 出边 `[E10]`、传递依赖 `[AtlasSheet.png, HeroAnim.anim2d.ron]`、入边 `[E16]`。
- **`A7: CycleA.js` <-> `A8: CyclePrefab.prefab.ron`**：`A7` 入边 `[E12, E18]`，`A8` 入边 `[E11, E17]`；两者 `query_node_in_cycle == true`、`expanded_vertices == 2`，正反向查询均输出唯一规范化环链 **`[CycleA.js -> CyclePrefab.prefab.ron -> CycleA.js]`**。
- **`A9: RefAudit.mscene.ron`**：出边 `[E13..E19]`，传递依赖共 **7** 项资产（`expanded_vertices = 8, query_node_in_cycle = false`），入边 **`[E01]`**。

### 5.3 动态演练定量真值与无窗口零残留验证规程

`me-editor --nographics --verify-asset-reference-inspector <out>` 在 `<out>/project/` 沙箱副本内自动执行以下演练并写出轻量文本回执 `<out>/verification_receipt.ron`（严禁改动仓库源夹具）：

1. **演练 1（跨目录改名刷新）**：将 `AtlasSheet.png`（及 `.meta`）移动重命名为 `{P}/Textures/MovedSheet.png` $\to$ 重解析引用方文件数为 **`0`**，`G_SHEET` 的 9 条入边全部保持 `Resolved("{P}/Textures/MovedSheet.png")` 并附带 `StalePathHint`，5 份引用方磁盘文件 SHA-256 100% 未变；依次对 `RefAudit.mscene.ron` 与其余 4 份宿主执行显式保存后，9 条边全部恢复 `Current`，二次 `apply_fs_delta` 重解析文件数为 **`0`**。
2. **演练 2（子切片删除定位与整文件删除恢复）**：
   - 从 `MovedSheet.png.meta` 移除 `slice_id = 2` $\to$ 仅重解析 `1` 个侧车；`Ground.tile.ron` 等 `6` 条 `slice_id = 1` 边保持 `Resolved`，而 `E03, E09, E19` 共 `3` 条边精确变为 `MissingSubAsset(SliceIdNotFound { slice_id: 2 })`；折叠 `"HUD"` 后点击 `E19`，编辑器当帧展开 `"HUD"` 与 `"ui_image"` 并精确聚焦 **`(41, "HUD/IconSlot", UiImage, "sprite_slice_id")`**（控件 `"Insp_UiImage_sprite_slice_id"`，`scene_dirty == false`）；放回侧车后恢复 `Resolved`。
   - 删除 `MovedSheet.png` 及 `.meta` $\to$ 9 条边转为 `MissingAsset(NotFound)`；修改 `#41` 的 `UiImage.color` 并 `Ctrl+S` 后，磁盘中 `#41` 的 `(Some(G_SHEET), "{P}/Textures/MovedSheet.png", 2)` **100% 无损保留**；放回原文件与 `.meta` 后全部 9 条边自动恢复 `Resolved`。
3. **演练 3（重复 `AssetGuid` 硬隔离与解除）**：复制 `Ground.tile.ron` + `.meta` 为 `Duplicates/GroundDup.tile.ron` + `.meta`（及随后仅保留重复孤立 `.meta`）$\to$ 审计面板 P0 置顶输出有序 `DuplicateGuidGroup { guid: G_GROUND, paths: ["{P}/Duplicates/GroundDup.tile.ron.meta", "{P}/Ground.tile.ron.meta"] }`，`E06` 与 `E13` 全部转为 `DuplicateIdentity`（其余 17 条边零误伤）；删除重复 `.meta` 后当帧自动恢复 `Resolved`。
4. **演练 4（有向环终止、脏场景叠加与跨文件只读 Ping）**：验证 `CycleA.js <-> CyclePrefab.prefab.ron` 四路正反向闭包每节点最多展开 `1` 次、树视图第 2 层重复祖先隐藏展开箭头；验证未保存删除 `#31` `SpriteRenderer` 当帧移除 `E15`、`Ctrl+Z` 恢复、弃改重开零重读回退，以及脏场景下点击 `E12` 仅在 Project 面板高亮 `CyclePrefab.prefab.ron` 而不切场、不实例化。

```powershell
Set-StrictMode -Version Latest
$ErrorActionPreference = "Stop"

# 1. 单任务轻量架构与侧车完整性检查
python scripts/check-arch.py
if ($LASTEXITCODE -ne 0) { throw "check-arch.py failed" }
npm.cmd run check:asset-meta
if ($LASTEXITCODE -ne 0) { throw "check:asset-meta failed" }

# 2. 批次合并无窗口端到端验收（try ... finally 强制零残留清理）
$RunDir = Join-Path $PWD "tmp/docs-artifacts/testing-batches/asset-reference-inspector/run-$PID"
New-Item -ItemType Directory -Force -Path $RunDir | Out-Null
try {
    cargo test -p me-asset -p me-scene --locked -- asset_reference
    if ($LASTEXITCODE -ne 0) { throw "Asset reference unit tests failed" }
    cargo build --release -p me-editor --locked
    if ($LASTEXITCODE -ne 0) { throw "me-editor release build failed" }
    & target/release/me-editor.exe --nographics --verify-asset-reference-inspector $RunDir
    if ($LASTEXITCODE -ne 0) { throw "Headless asset-reference-inspector verification failed" }
}
finally {
    if (Test-Path -LiteralPath $RunDir) {
        Remove-Item -LiteralPath $RunDir -Recurse -Force -ErrorAction SilentlyContinue
    }
}
```
