# Project 资产引用与被引用检视、缺失定位与依赖审计 UE 规范

- **任务编号**：`task_79270103`（前置界面 UE 设计与实现后走查基准）
- **正式系统规格**：[asset-reference-inspector.md](asset-reference-inspector.md)（`task_1299df84`，提交基线 `ea1382f`）
- **关联界面与工程基线**：[project-scene-list.md](project-scene-list.md) · [prefab-instance-overrides.md](prefab-instance-overrides.md) · [sprite-atlas-pixel-perfect-ue.md](sprite-atlas-pixel-perfect-ue.md) · [tilemap-rule-tile.md](tilemap-rule-tile.md)
- **源码衔接锚点**：[project_panel.rs](../../crates/me-editor/src/project_panel.rs) · [asset_db.rs](../../crates/me-editor/src/asset_db.rs) · [context_menus.rs](../../crates/me-editor/src/context_menus.rs) · [inspector_components.rs](../../crates/me-editor/src/inspector_components.rs) · [inspector_script_console.rs](../../crates/me-editor/src/inspector_script_console.rs) · [inspector_2d.rs](../../crates/me-editor/src/inspector_2d.rs) · [check-arch.py](../../scripts/check-arch.py) · [check-frost-asset-meta.py](../../scripts/check-frost-asset-meta.py)

---

## 0. 视觉令牌、模块门禁切分与非破坏定位铁律

### 0.1 沿用现有 Project 面板与单文件 `<= 600` 行门禁切分

当前 [project_panel.rs](../../crates/me-editor/src/project_panel.rs) 已达 `585` 行、[asset_db.rs](../../crates/me-editor/src/asset_db.rs) 已达 `666` 行、[controls.rs](../../crates/me-editor/src/controls.rs) 已达 `999` 行。实现期**严禁向 `asset_db.rs` 与 `controls.rs` 增加净行数**（原 `EditorState::find_references_in_scene` 缩减为 `<= 5` 行委托调用），并在现有 `Project` 停靠面板（`ProjectBody` / `ProjectMain`）内以零新浮动窗口方式承载引用检视与项目审计，模块切分见表 0-1：

| 模块路径 | 行数预算 | 核心职责边界 |
| :--- | :---: | :--- |
| `crates/me-editor/src/asset_references/mod.rs` | `<= 220` 行 | 定义 `ProjectViewMode`（`Browse` \| `References` \| `Audit`）、筛选状态、历史前进后退栈与键盘焦点环接口。 |
| `crates/me-editor/src/asset_references/index.rs` | `<= 360` 行 | 托管 `AssetCatalog` 与 `AssetReferenceGraph` 增量 `(FileStamp, Option<FileStamp>)` 刷新、活动脏场景叠加层（`Live World Overlay`）及 `Play / Stop` 冻结恢复。 |
| `crates/me-editor/src/asset_references/panel_ui.rs` | `<= 460` 行 | 在 `ProjectMain` 内渲染目标顶栏、正反向／传递树页签、子切片与多维筛选栏、虚拟化有序边列表 `RefEdgeList`、五元组详情卡 `RefDetailCard` 及 `200 px` 极窄栏折行。 |
| `crates/me-editor/src/asset_references/audit_panel.rs` | `<= 380` 行 | 渲染项目级审计视图：**P0 重复 `AssetGuid` 置顶隔离区**、七类缺失／损坏边分组、规范化有向环 `[↻ Cycle]` 卡片及孤立资产（Unused Assets）列表。 |
| `crates/me-editor/src/asset_references/ping_focus.rs` | `<= 380` 行 | 执行同场景 5 步直达组件字段高亮（零脏标污染）、跨文件只读 Project 高亮、未保存脏场景切场阻塞确认框 `RefDirtySceneModal` 及失效字段原值展示守卫。 |
| `crates/me-editor/src/headless_asset_references.rs` | `<= 480` 行 | 承载 `--nographics --verify-asset-reference-inspector <out>` 下的 19 条基线边全序校验、四项动态演练、键盘导航与窄栏盒模型断言。 |

### 0.2 引用健康度与索引状态视觉令牌

| 状态／语义 | 色彩令牌／色值 | 徽标／图标 | 适用场景 |
| :--- | :--- | :--- | :--- |
| **`Resolved` + `Current`（健康解析）** | `pk::OK` `#57E389` | `✓` / 绿点 | 目标 GUID 与侧车唯一有效、路径提示最新、子切片合法。 |
| **`Resolved` + `StalePathHint`（移动改名待刷路径）** | `pk::IC_CANVAS` `#38BDF8` | `⇄ Moved` | 目标跨目录移动或 `F2` 改名后 GUID 仍命中新路径 `P2`，旧路径提示待宿主显式 `Ctrl+S` 刷新。 |
| **`from_live_overlay`（未保存脏场景实时边）** | `pk::PINK` / `#38BDF8` | `● Unsaved` | 来自当前活动未保存 `&World` 实时叠加层的增改引用边。 |
| **有向依赖环（`CycleChain`）与裸源缺侧车** | `pk::WARN` `#F5A524` | `↻ Cycle` / `⚠` | 命中强连通有向环（如 `CycleA.js <-> CyclePrefab.prefab.ron`）或 `MissingSidecar`。 |
| **P0 重复 GUID／缺失资产／缺失子切片／损坏越界** | `pk::ERR` `#F04D58` | `✖ P0` / `✖ Missing` | `DuplicateIdentity`、`MissingAsset`、`MissingSubAsset`、`CorruptTarget`、`InvalidPathHint`。 |
| **根节点／禁用构建场景／未引用孤立资产** | `pk::HI` / `pk::MUTED` | `Root` / `Unused` | `meproject.ron` 启动与构建清单入边、`[Disabled in Build Settings]` 提示、`0` 入度孤立资产。 |

### 0.3 自绘 UI 与非破坏检视三条强制铁律

1. **装饰子节点 `"::"` 命中冒泡铁律**：`RefEdgeList`、`AuditPanel`、筛选按钮与详情卡内所有图标、徽标、次级文本节点 ID 必须包含 `"::"`（如 `"RefRow_0::host"`、`"RefRow_0::field"`），确保单击、双击与右键准确命中行容器或独立动作钮。
2. **零静默抹除与失效子切片保真铁律**：Inspector 与引用面板在渲染 `DuplicateIdentity`、`MissingAsset`、`MissingSidecar`、`MissingSubAsset`、`CorruptTarget`、`InvalidPathHint` 任一异常槽位时，**严禁将失效 `sprite_slice_id`（如被删的 `#2`）静默钳回 `0` 或覆盖为空**；必须以红框显式展示原作者 `(guid, path_hint, slice_id)`，且保存同实体其它属性时 100% 字节级原样保留。
3. **跨文件定位零副作用铁律**：单击或按 `Enter` 定位未打开场景、`Prefab`、脚本或结构化资产中的引用边时，**严禁静默切换当前场景、严禁覆盖 `scene_dirty == true` 的未保存修改、严禁将 `Prefab` 实例化进当前场景**。

---

## 1. Project 资源入口、正反向列表与筛选交互设计

### 1.1 沿用现有 Project 面板的四类无缝入口

不新增独立常驻窗口，全部入口原位接入现有 `Project` 面板（`ProjectFolders`、`ProjectBar`、`ProjectFoot`、右键菜单）与资产 `Inspector`：

| 入口位置 | 控件文案与固定 ID | 快捷键 | 触发行为与子切片感知规则 |
| :--- | :--- | :---: | :--- |
| **Project 右键菜单**<br/>（升级既有菜单项） | `Inspect References`（`AssetFindRefsBtn`，原 `Find References In Scene` 升级） | `Alt+Shift+F` | 将 `ProjectMain` 切入 `ProjectViewMode::References`，以当前选中的受识别资产为检视目标（若选中 `ProjSlice_{idx}-{s}` 子切片行，自动将子切片范围定格为 `SpriteSlice(s)`；若选中父文件 `ProjItem_{i}`，默认选 `All Slices — Aggregated`）。 |
| **Project 顶栏（`ProjectBar`）** | • `[References]`（`ProjRefsToggleBtn`）<br/>• `[Audit <N>]`（`ProjAuditBtn`，异常数 `> 0` 时红／琥珀高亮） | `Ctrl+Shift+R`<br/>`Ctrl+Shift+F` | `ProjRefsToggleBtn` 在 `Browse` 网格／列表与当前选中资产的 `References` 视图间一键切换；`ProjAuditBtn` 直接切入项目级 `Project Audit` 视图。 |
| **Project 左栏 `Favorites`** | • `Broken References`（`Fav_BrokenRefs`）<br/>• `Unused Assets`（`Fav_UnusedAssets`） | — | 紧随既有 `Fav_Models..Fav_Scripts` 追加两项智能集合：点击分别打开预筛选为“全部非健康引用＋P0 重复 GUID”或“全库入度为 `0` 孤立资产”的审计列表。 |
| **Project 底栏与资产 Inspector** | • 底栏芯片 `Used by <in> · Uses <out>`（`ProjFootRefChip`）<br/>• 资产面板按钮 `[Inspect References (<in>/<out>)]`（`AssetInspectRefsBtn`） | — | 在普通浏览态实时展示当前选中资产的入／出度计数及 `[↻ Cycle]`／`✖ Broken` 徽标；点击立即在 `ProjectMain` 展开完整正反向列表。 |

### 1.2 `ProjectMain` 引用检视子视图布局与正反向／传递树列表

切入 `ProjectViewMode::References` 时，`ProjectMain` 保持外框与左栏目录树联动不变，内部由顶栏目标导航条、页签筛选栏、虚拟化有序边列表与底部五元组详情卡构成：

```text
[← Browse] [‹] [›]  🖼 AtlasSheet.png  [Sprite · Multiple]  [↻ Live Indexed: 9 assets · 19 edges] [Copy GUID] [Locate]
─────────────────────────────────────────────────────────────────────────────────────────────────────────────────────
[ Used By · Incoming (9) ]  [ Uses · Outgoing (0) ]  [ Transitive Tree ]  [ Project Audit (0) ]
Scope: [ All Slices (9) ▾ ]   Status: [ All Statuses ▾ ]   Kind: [ All Kinds ▾ ]   [ 🔍 Filter paths / entities / fields… ]
─────────────────────────────────────────────────────────────────────────────────────────────────────────────────────
  ✓  AuditAtlas.spriteatlas   — (AssetRoot)                  SpriteAtlas :: entries[0]  -> Slice #1     [Locate] [▸]
  ✓  AuditAtlas.spriteatlas   — (AssetRoot)                  SpriteAtlas :: entries[1]  -> Slice #2     [Locate] [▸]
  ✓  Ground.tile              — (AssetRoot)                  Tile :: sprite_slice_id    -> Slice #1     [Locate] [▸]
  ✓  HeroAnim.anim2d          — (AssetRoot)                  Animation2DClip :: tracks[0].keys[0] (#1)  [Locate] [▸]
  ✓  HeroAnim.anim2d          — (AssetRoot)                  Animation2DClip :: tracks[0].keys[1] (#2)  [Locate] [▸]
▸ ✓  RefAudit.mscene (Open)   Actors/Hero (#31)              SpriteRenderer :: sprite_slice_id -> #1    [Focus]  [▸]
  ✓  RefAudit.mscene (Open)   HUD/IconSlot (#41)             UiImage :: sprite_slice_id        -> #2    [Focus]  [▸]
  ✓  Wall.ruletile            — (AssetRoot)                  RuleTile :: default_sprite -> Slice #1     [Locate] [▸]
  ✓  Wall.ruletile            — (AssetRoot)                  RuleTile :: rules[0].sprites[0] -> #1      [Locate] [▸]
─────────────────────────────────────────────────────────────────────────────────────────────────────────────────────
Host: assets/asset-reference-inspector/RefAudit.mscene.ron [Scene · Open]  |  Target: AtlasSheet.png (Slice #1 GroundTile)
Entity: Actors/Hero (stable_id #31)  ·  Field: SpriteRenderer :: sprite_slice_id  ·  Status: Resolved (Path Current)
                                                                     [ Copy Coordinate ]  [ Focus Field in Inspector ]
```

### 1.3 多维筛选器与排序确定性规范

1. **四页签切换（固定 ID）**：
   - `RefTab_Incoming`（**Used By · 反向被引用列表**，默认激活）：列出依赖当前目标的全部入边；当目标为 `Scene` 或入口 `Script` 时包含来自 `meproject.ron` 的 `[Root · Build Index {b} · Startup]` 或 `[Disabled in Build Settings]` 根入边（如 `E01`）。
   - `RefTab_Outgoing`（**Uses · 正向引用列表**）：列出当前目标直接持有的全部出边（如 `RefAudit.mscene.ron` 的 `E13..E19` 共 `7` 条；`Tilemap` 按去重调色板每瓦片资产仅产 `1` 条汇总边）。
   - `RefTab_Tree`（**Transitive Tree · 有界传递依赖／被依赖树**）：支持切换 `[Dependents  upstream]` / `[Dependencies downstream]`（`RefTreeDirBtn`），调用迭代式三色 DFS 展示多跳链路（菱形共享节点命中 `Black` 不重复刷屏；当前分支重复祖先强制隐藏展开箭头 `▸` 并显示琥珀色内联终止符 `[↻ Cycle -> <rel_path>]`）。
   - `RefTab_Audit`（**Project Audit · 全工程健康度审计**）：聚合展示 P0 重复 GUID、异常断链、全局有向环 SCC 与未引用孤立资产。
2. **四项组合筛选控件**：
   - **子切片范围 `RefSliceScopePickBtn`**（仅 `SpriteMode::Multiple` 源图显示）：提供 `All Slices — Aggregated (<total>)`、`Primary Whole Sprite #0 (<n0>)` 及各命名切片 `Slice #<s> <name> (<ns>)`；在 `Unused Assets` 判定中固定采用父级聚合口径（只要任一子切片入度 `>= 1`，父图即标为 **In Use**）。
   - **状态筛选 `RefStatusFilterBtn`**：`All Statuses` | `Broken & Conflicts Only` | `P0 Duplicate GUID` | `Missing Sub-Asset (Slice)` | `Moved (Stale Path Hint)` | `Live Unsaved Overlay` | `Healthy (Resolved)`。
   - **宿主类型筛选 `RefKindFilterBtn`**：`All Kinds` | `ProjectManifest (meproject.ron)` | 14 类 `RecognizedAssetKind`（`Scene`, `Prefab`, `Sprite`, `Texture`, `SpriteAtlas`, `Tile`, `RuleTile`, `Animation2DClip`, `AnimatorController`, `Script`, `Material`, `GltfMesh`, `Audio`, `PhysicsMaterial2D`）。
   - **关键词即时过滤 `RefSearchInput`**：大小写不敏感匹配 `container_rel_path`、`entity_hierarchy_path`、`stable_id`（支持 `#31` 语法）、`component_kind`、`field_path` 与目标路径；无匹配结果时显示 `"No references match current filters"` 与一键恢复钮 **`[Clear Filters]`（`RefClearFilterBtn`）**。
3. **列表排序唯一真值**：所有正反向边列表严格保持上游规格 `EdgeSortKey = (container_rel_path, stable_id, component_order, sort_index, field_path)` 升序（如 `AtlasSheet.png` 聚合入边恒为 `[E02, E03, E04, E08, E09, E15, E19, E05, E07]`；`options[2] < options[10]`），严禁受文件扫描并发或哈希表顺序影响。

---

## 2. 字段级定位导航（Ping & Focus）与键盘流规范

### 2.1 同场景 5 步直达字段与跨文件零破坏导航

点击行尾主操作钮（`RefRowLocate_{idx}`）、详情卡定位钮或对选中行按 `Enter` 时，严格按宿主归属分流执行：

| 目标宿主类型 | 主按钮文案 | 精确导航动作与安全边界 |
| :--- | :---: | :--- |
| **分支 A：当前已打开活动场景内的实体字段**<br/>（如打开 `RefAudit.mscene.ron` 时点击 `E15` 或 `E19`） | `[Focus]` | **同帧 5 步直达，零脏标改写**：<br/>1. 激活展开 `Hierarchy` 与 `Inspector` 面板（`fold_hierarchy = false`）；<br/>2. 清空 `hierarchy_search`，解除 `SCENE_ROOT_KEY` 与目标实体 `ParentEntity` 全祖先链折叠（如自动展开被折叠的 `"HUD"`）；<br/>3. 若开启 `🔒 Lock Inspector` 同步更新 `locked_entity`，调用 `select_entity(Some(entity), app)`，滚动 `hier_scroll` 并脉冲闪烁 `HierRow_<bits>`；<br/>4. 自动展开目标组件折叠组（如 `Fold_Sprite`、`Fold_UiImage`、`Fold_Tilemap`、`Fold_AnimPlayer2D`、`Fold_Script_{slot_id}` 及 `orphans` 区，若为 `UiDropdown` 自动切至含 `options[i]` 的分页）；<br/>5. 滚动 `insp_scroll` 至精确字段锚点 ID（见表 2-1）并渲染 `900 ms` 描边脉冲高亮，全程 `scene_dirty` 与 `TransactionLog` **零改动**。 |
| **分支 B1：未打开的其它 `*.mscene.ron` 场景** | `[Locate]` + 辅钮 `[Open Scene…]` | • 默认主动作 `[Locate]`（及 `Enter`）：**绝不切场**，仅在 `Project` 目录树／列表展开并闪烁该 `.mscene.ron` 文件，同时在 `RefDetailCard` 完整列出 `Entity (#stable_id)` 与 `Component :: field_path`。<br/>• 显式点击 **`[Open Scene & Locate…]`（`RefOpenSceneLocateBtn`）**：① 若 `state.is_playing` 则状态栏提示 `"Stop Play Mode before switching scenes"` 并中止；② 若 `!state.scene_dirty` 则加载目标场景后立即衔接分支 A 五步定位；③ 若 `state.scene_dirty` 则弹出模态确认框 `RefDirtySceneModal`：**`[Save & Open]`（`RefModalSaveOpenBtn`）** / **`[Discard Changes]`（`RefModalDiscardOpenBtn`）** / **`[Cancel]`（`RefModalCancelBtn`）**（保存失败立即中止切场）。 |
| **分支 B2：`Prefab`、结构化资产与 `meproject.ron`**<br/>（如脏场景下点击 `E12 CyclePrefab.prefab.ron`） | `[Locate]` | • 保持当前活动场景、`app.world`、`scene_dirty` 与撤销栈 **100% 不变**（严禁将 `Prefab` 实例化进场景）。<br/>• 在 `Project` 面板清空过滤、展开父目录并选中闪烁该资产文件（若指向 `SpriteSlice(s)` 同步展开源图子切片并高亮 `ProjSlice_{idx}-{s}`）；若 `!state.inspector_locked` 且目标为支持资产检视的类型（`RuleTile`、`SpriteAtlas`、`Animation2DClip`、`Script`），同步在右侧资产 Inspector 只读滚动定位至对应规则／条目／轨道／字段行。 |
| **跨节点枢轴跳转（Pivot）** | 行尾 `[▸]`（`RefRowPivot_{idx}`）或 `Shift+Enter` | 将该行对应的宿主或目标资产设为 Reference Viewer 的新检视主体，压入有界导航历史栈（上限 `64` 条），支持 `[‹]` / `[›]` 沿依赖链连续追查。 |

**表 2-1：Inspector 组件字段级滚动与脉冲锚点 ID 映射**

| `ReferenceHostComponent` | `field_path` 模式 | Inspector 自动展开折叠组 | 精确聚焦锚点 ID（回退外层行） |
| :--- | :--- | :--- | :--- |
| `PrefabInstance` | `"source_prefab"` | 实体顶栏 Prefab 条 | `"InspPrefabSourceRow"` |
| `SpriteRenderer` | `"sprite"` / `"sprite_slice_id"` | `"Fold_Sprite"` | `slice_id >= 1` 聚焦 `"Insp_Sprite_sprite_slice_id"`，回退 `"SpriteAssetPickBtnRow"` |
| `UiImage` | `"sprite"` / `"sprite_slice_id"` | `"Fold_UiImage"` | `slice_id >= 1` 聚焦 **`"Insp_UiImage_sprite_slice_id"`**，回退 `"Insp_UiImage_sprite"` / `"UiImgSpritePickBtnRow"` |
| `UiDropdown` | `"options[{i}].sprite"` | `"Fold_UiDropdown"` + 选项页 | `"Insp_UiDropdown_option_{i}_sprite"` |
| `Collider2D` / `TilemapCollider2D` | `"material"` | `"P2FoldCollider"` / `"Fold_TilemapCollider2D"` | `"Insp_Physics2D_material"` |
| `AnimationPlayer2D` | `"driver"` | `"Fold_AnimPlayer2D"` | `"Insp_AnimPlayer2D_driver"` |
| `Tilemap` | `"tiles[{i}]"` | `"Fold_Tilemap"` | `"Insp_Tilemap_tiles_{i}"` |
| `ScriptSlot` | `"ScriptSlot[{s}].script"` / `"ScriptSlot[{s}].fields[{k}]"` | `"Fold_Script_{s}"`（含 `orphans`） | `"Fold_Script_{s}"` / `"Insp_Script_{s}_field_{k}"` |
| `ParticleSystem2D` | `"sprite"` / `"sprite_slice_id"` | `"Fold_Particle2D"` + Texture 组 | `"Insp_Particle2D_sprite_slice_id"` / `"Insp_Particle2D_sprite"` |
| `AudioSource` | `"clip"` | `"Fold_Audio"` | `"AudioClipRow"` |

### 2.2 全键盘操作流与全局单键屏蔽

当 `FocusPanel::Project` 处于 `References` 或 `Audit` 模式时，完整支持无鼠标键盘闭环：

| 按键组合 | 焦点在列表／树（`RefEdgeList` / `RefTree`） | 焦点在搜索框（`FocusedInput::ProjectRefSearch`） |
| :--- | :--- | :--- |
| `ArrowUp` / `ArrowDown` | 上下移动当前高亮边／树节点，自动跟随滚动虚拟化视口 | 光标保持在输入框内（按 `ArrowDown` 可移交焦点至首条结果行） |
| `PageUp` / `PageDown` / `Home` / `End` | 翻页跳转或直达首／末条引用记录 | 文本光标移至行首／行尾 |
| `ArrowRight` / `ArrowLeft` | 在 `Transitive Tree` 展开／收起当前节点（遇到 `[↻ Cycle -> …]` 节点自动静默无操作，彻底杜绝无限展开） | 左右移动文本光标 |
| `Enter` | 执行当前行的非破坏 **Ping & Focus**（分支 A 或分支 B） | 确认过滤并将焦点移入结果列表首行 |
| `Shift+Enter` | 以当前行关联资产为新主体执行 **Pivot** 跳转 | — |
| `Alt+Left` / `Alt+Right` | 沿引用检视历史栈后退／前进（栈空时 `Alt+Left` 返回 `Browse` 网格） | — |
| `Ctrl+F` | 聚焦并全选 `RefSearchInput` | 全选当前过滤词 |
| `Ctrl+C` / `Ctrl+Alt+C` | 复制完整五元组定位串 / 复制相对路径 | 复制选中文本 |
| `Escape` | 若过滤词非空先清空过滤词；否则退回 `Project` 普通 `Browse` 视图 | 清空过滤词并退出输入框焦点 |
| `Q / W / E / R / T / F / Delete` | 屏蔽场景工具误触与实体误删（`References` 列表内按 `Delete` **严禁删除资产或实体**） | **完全作为普通字符输入／退格处理**，严禁触发视口工具或删除操作 |

---

## 3. 缺失分类提示、P0 重复 GUID、依赖环与索引更新反馈

### 3.1 七类非健康状态、移动路径提示与 P0 重复身份诊断表

严格对应上游规格 [asset-reference-inspector.md](asset-reference-inspector.md) §3.1 与 §4.1–§4.3，界面对每种状态给出无歧义文案与受控修复引导：

| 状态分类 | 列表／审计徽标与描边色 | 详情卡与 Inspector 字段提示文案 | 允许的用户操作与数据保护保证 |
| :--- | :--- | :--- | :--- |
| **1. `DuplicateIdentity`（P0 最高优置顶）** | `✖ P0 Duplicate GUID`（`pk::ERR` 红底白字，固定置顶于 `AuditP0DuplicateSection`） | `"Conflict: GUID <guid> is claimed by <K> .meta files: [paths…]. All <N> references are quarantined until unique."` | 逐行列出升序 `.meta` 路径并提供 `[Locate]` 与对复制件的 `[Assign New GUID]`（单事务生成新侧车 GUID）；**严禁系统按时间戳或路径盲猜其一**。解除冲突当帧全部受影响边自动恢复 `Resolved`。 |
| **2. `MissingAsset(NotFound)`** | `✖ Missing Asset`（`pk::ERR`） | `"Target asset not found (last known path: '<authored_path>', GUID: <guid>). Authored reference is preserved."` | 提供 `[Locate Host Field]`；在宿主 Inspector 显示红框 `Missing (<filename>)`，用户可放回原文件／`.meta` 自动自愈，或显式新选资产／点 `Clear`（可 `Ctrl+Z`）。 |
| **3. `MissingAsset(OrphanSidecarOnly)`** | `✖ Orphan .meta`（`pk::ERR`） | `"Sidecar '<path>.meta' exists without its source file. Restore the source file or clean up the orphan sidecar."` | 提供 `[Locate .meta Folder]`；扫描器绝不将孤立 `.meta` 当作存活资产，也绝不静默删 `.meta`。 |
| **4. `MissingAsset(PathReplacedByDifferentGuid)`** | `✖ GUID Mismatch at Path`（`pk::ERR`） | `"File at '<path>' has a different GUID (<actual>) than authored (<expected>). Cross-binding blocked."` | 阻断按旧路径误绑新资产；在详情卡同时提供 `[Focus Host Field]` 与 `[Inspect New File at Path]` 供作者人工确认是否重绑。 |
| **5. `MissingSidecar`（`BareSourceAsset`）** | `⚠ Missing .meta`（`pk::WARN`） | `"Source file '<path>' has no .meta sidecar. Read-only scan will not write disk silently."` | 提供 `[Import & Generate .meta]` 显式导入按钮（Play 态禁用）。 |
| **6. `MissingSubAsset`（子切片缺失／越界／非 `Multiple`）** | `✖ Missing Slice #<s>`（`pk::ERR`） | `"Source sprite '<path>' exists, but Slice #<s> is missing or out of bounds. Never falls back to whole sprite #0."` | 点击定位直接聚焦 **`"Insp_UiImage_sprite_slice_id"`**（或对应组件子切片框），红框显示 `Missing Slice #<s> (<name>)`；恢复侧车切片后当帧自愈。 |
| **7. `CorruptTarget` / `InvalidPathHint`** | `✖ Corrupt / Unsafe Path`（`pk::ERR`） | `KindMismatch` 提示期望类型与实际导入器差异；`InvalidPathHint` 提示路径越出工程目录已被词法拦截（零越界 I/O）。 | 提供 `[Focus Host Field]` 修正绑定，保持原字段字节不变。 |
| **8. `Resolved` + `StalePathHint`** | `⇄ Moved -> <new_name>`（`pk::IC_CANVAS` 青色信息标） | `"Resolved via GUID at '<current_rel_path>' (host still stores old hint '<authored_path>'). Save host to refresh."` | 引用完全正常工作（非错误）；跨目录移动／重命名时 **`0` 个宿主文件被静默改写**，待作者打开并 `Ctrl+S` 保存宿主时自动刷新路径提示为 `Current`。 |
| **9. 有向依赖环 `[↻ Cycle]`** | `↻ Cycle`（`pk::WARN` 琥珀胶囊） | 顶栏与详情卡固定展示最小 UTF-8 起点规范化环链：`Cycle: CycleA.js -> CyclePrefab.prefab.ron -> CycleA.js` | 正反向任意起点查询输出字节级一致的环链；点击环上任一跳执行定位或 Pivot，树视图第二层重复节点隐藏 `▸` 防止死循环。 |

### 3.2 增量文件戳刷新与未保存脏场景叠加反馈（`RefIndexStatusChip`）

1. **增量零卡顿指示**：常规帧文件戳未变时 `0` 文件重读，状态芯片常驻静默绿点 `"● Indexed (<V> assets · <E> edges)"`；当仅修改 `.meta`（如增删切片）或移动资产时，状态栏瞬时闪现 `"Updated delta: <k> file(s) reparsed (0 unaffected hosts touched)"`。
2. **脏场景实时叠加徽标**：当活动场景发生未保存编辑（`scene_edit_revision` 递增，如删除 `#31` 的 `SpriteRenderer` 移除 `E15`），顶栏芯片变为青色 `"● Live Scene Overlay (Unsaved edits included)"`，实时边行附 `● Unsaved` 标记；按 `Ctrl+Z` 即刻还原边，放弃修改切场或新建场景时从 `shadowed_disk_baselines` 零磁盘重读瞬间回退。
3. **`Play / Stop` 冻结提示**：进入 `Play` 模式期间，顶栏显示 `"🔒 Frozen during Play (runtime spawns ignored)"`，运行期临时增删实体绝不刷新项目引用列表；`Stop` 后恢复编辑态实时叠加。

---

## 4. 多分辨率与 `200 px` 极窄栏响应式规范

适配 `1600 × 900`（标准底部停靠宽栏）、`1024 × 720`（紧凑双栏）与 `880 × 640`（含将 `Project` 停靠于侧栏收窄至 `220..359 px`，以及右侧 `Inspector` 收窄至 **`200 px` 逻辑宽**）三档窗口尺寸：

| 区域 | 宽栏（`w >= 640 px`） | 中紧凑栏（`360 <= w < 640 px`） | 极限窄栏（`200 <= w < 360 px` 及 `200 px` Inspector） |
| :--- | :--- | :--- | :--- |
| **Project 外层分栏** | 左 `ProjectFolders`（`196 px`）+ 右 `ProjectMain` 双栏并排 | `w < 420 px` 自动收起左树切为单栏（沿用 `project_panel.rs:34`） | 全单栏布局，面包屑仅保留 `… > <当前文件名>`，顶栏次级按钮合并为紧凑图标钮。 |
| **页签与四维筛选栏** | 四页签完整文案同行；子切片／状态／类型下拉与搜索框单行排布 | 页签缩写为 `Used By (<N>)`、`Uses (<M>)`、`Tree`、`Audit (<K>)`；筛选下拉与搜索框折为第 2 行 | 页签等分为 4 枚紧凑胶囊（`In` / `Out` / `Tree` / `Audit`，每枚宽 `>= 44 px`）；子切片与状态／类型合并为双图标筛选钮 + 次行全宽 `RefSearchInput`。 |
| **有序边列表行（`RefEdgeList`）** | 单行 `24 px` 四列对齐：`状态 | 宿主资产 | 实体路径 (#id) · 组件::字段 | [Focus/Locate] [▸]` | 单行紧凑省略路径目录前缀（保留文件名、`#id` 与 `field_path`），按钮缩为图标钮 | 自动切换为 **`42 px` 双行卡片行**：上行显示 `状态图标 + 宿主文件名 + [Locate] [▸]`（图标钮 `22 × 22 px`），下行缩进显示 `实体尾段 (#id) · 组件::字段`，确保零横向裁切。 |
| **`RefDetailCard` 与 `200 px` Inspector** | 底部 `88 px` 双列详情 + 右下完整文字动作钮 | 底部 `104 px` 词边界自动折行 + 紧凑按钮行 | 详情文案经 `wrapped_label` 按 `w - 20 px` 折行，操作钮改为全宽单列叠放；`200 px` Inspector 内的 `[Inspect References]`、失效切片红框与脉冲高亮框全部满足 `width >= 20 px, height >= 20 px`、零越界、零重叠。 |

---

## 5. 对齐规格引用集合与定位断言的可复现走查步骤及 `ARIU-01 ~ ARIU-12` 清单

### 5.1 映射 18 文件夹具与四项动态演练的逐步走查规程

以下走查步骤直接对应上游规格 [asset-reference-inspector.md](asset-reference-inspector.md) §5.1–§5.3 的原创夹具 `assets/asset-reference-inspector/`（`R0 meproject.ron` + `A1..A9` 共 18 文件，`T0` 基线 `E01..E19` 共 19 条边）：

1. **步骤 1 — 基线 `T0` 正反向集合、子切片筛选与孤立资产核验**：
   - 在沙箱工程打开 `RefAudit.mscene.ron`，于 `Project` 选中 `A1: AtlasSheet.png` 点击 `Inspect References`（`AssetFindRefsBtn`）：
     - `Used By · Incoming`（`All Slices`）精确显示 **9 条**有序入边 **`[E02, E03, E04, E08, E09, E15, E19, E05, E07]`**（全部 `✓ Resolved`）；
     - 切换 `RefSliceScopePickBtn`：`Primary #0` 为 **`0` 条**，`Slice #1 GroundTile` 为 **`[E02, E04, E08, E15, E05, E07]`（6 条）**，`Slice #2 HudIcon` 为 **`[E03, E09, E19]`（3 条）**；
     - 切至 `Fav_UnusedAssets`（或 `Audit -> Unused`）：全工程未引用资产唯一命中 **`A2: AuditAtlas.spriteatlas.ron`**（`AtlasSheet.png` 因含子切片入边判定为 **In Use** 绝不误报）；
     - 检视 `A9: RefAudit.mscene.ron`：`Used By` 命中 **`[E01]`**（`meproject.ron :: scenes[0]` 附 `[Root · Build Index 0 · Startup]`），`Uses` 命中 **`[E13..E19]`（7 条，`TerrainMap` 调色板去重为 `tiles[0]` 与 `tiles[1]` 两边）**。
2. **步骤 2 — 有向依赖环规范化与树展开防死锁核验（对应演练 4 前半）**：
   - 分别检视 `A7: CycleA.js` 与 `A8: CyclePrefab.prefab.ron` 的正反向及 `Transitive Tree`：
     - 两者顶栏均显示琥珀色 `[↻ Cycle]` 徽标，详情卡输出的规范化环链完全一致：**`CycleA.js -> CyclePrefab.prefab.ron -> CycleA.js`**；
     - 在 `Transitive Tree` 按 `ArrowRight` 逐级展开至第 2 层重复祖先节点时，该行无展开箭头 `▸`，显示内联 `[↻ Cycle -> CycleA.js]`，继续按 `ArrowRight` 零死锁、零额外节点膨胀（`expanded_vertices == 2`）。
3. **步骤 3 — 跨目录移动／重命名增量刷新与 `StalePathHint`（对应演练 1）**：
   - 将 `AtlasSheet.png`（连同 `.meta`）移动改名为 `Textures/MovedSheet.png`：
     - 引用方重解析文件数为 **`0`**，`MovedSheet.png` 的 9 条入边保持 `Resolved` 并显示青色 `⇄ Moved`（`StalePathHint`），5 份引用方磁盘文件 SHA-256 保持 100% 未变；
     - 对 `RefAudit.mscene.ron` 及另外 4 份宿主显式保存后，9 条边全部变为 `✓ Current`，再次触发增量扫描重解析文件数为 **`0`**。
4. **步骤 4 — 子切片删除精准定位、整文件删除无损保存与自愈（对应演练 2）**：
   - 从 `MovedSheet.png.meta` 移除 `slice_id = 2`：`E02, E04, E08, E15, E05, E07`（6 条 `#1`）保持 `Resolved`，而 **`E03, E09, E19`（3 条 `#2`）精确变为 `✖ Missing Slice #2`**；
   - 在 `Hierarchy` 折叠 `"HUD"` 与 Inspector `"Fold_UiImage"`，回到引用列表点击 **`E19`**（或按 `Enter`）：编辑器同帧展开 `"HUD"`、选中 `#41 HUD/IconSlot`、展开 `"Fold_UiImage"` 并滚动脉冲聚焦 **`"Insp_UiImage_sprite_slice_id"`**（显示红框 `Missing Slice #2`，绝不回退 `#0`，且 `scene_dirty == false`）；恢复 `.meta` 后 3 条边当帧恢复 `Resolved`；
   - 删除 `MovedSheet.png` 及 `.meta` 使 9 条边变为 `MissingAsset(NotFound)` $\to$ 修改 `#41` 的 `UiImage.color` 并按 `Ctrl+S` 保存 $\to$ 核验磁盘 `RefAudit.mscene.ron` 中 `#41` 的 `(Some(G_SHEET), "…/MovedSheet.png", 2)` **字节级无损保留** $\to$ 放回文件与 `.meta` 后 9 条边当帧自动恢复 `Resolved`。
5. **步骤 5 — P0 重复 `AssetGuid` 硬隔离与解除（对应演练 3）**：
   - 复制 `Ground.tile.ron` + `.meta` 至 `Duplicates/GroundDup.tile.ron` + `.meta`：
     - `Project Audit` 顶部 **P0 置顶区**立即弹出 `DuplicateGuidGroup`，按升序列出 `["…/Duplicates/GroundDup.tile.ron.meta", "…/Ground.tile.ron.meta"]`；
     - `Ground` 的两条入边 **`E06` 与 `E13` 全部降级为 `✖ DuplicateIdentity`**，其余 17 条边零误伤；删除重复副本及孤立重复 `.meta` 后，`E06` 与 `E13` 当帧恢复 `Resolved`。
6. **步骤 6 — 脏场景实时叠加与跨文件只读安全定位（对应演练 4 后半）**：
   - 在打开的 `RefAudit.mscene.ron` 中删除 `#31 Actors/Hero` 的 `SpriteRenderer`（不保存）：顶栏显示 `● Live Scene Overlay`，`AtlasSheet.png` 入边即时减掉 **`E15`**（剩 8 条）；按 `Ctrl+Z` 撤销后 **`E15` 即刻恢复**；
   - 在保持 `scene_dirty == true` 状态下点击 **`E12`**（宿主为 `CyclePrefab.prefab.ron :: #500 CycleRoot`）：当前脏场景与撤销栈保持 100% 不变（零切场、零 Prefab 实例化），仅在 `Project` 高亮 `CyclePrefab.prefab.ron` 并在详情卡展示完整五元组；随后放弃修改重载场景，从 `shadowed_disk_baselines` 零磁盘重读还原初始基线。

### 5.2 标准无窗口复现命令与临时产物零残留清理契约

所有验证输出统一写入 `tmp/docs-artifacts/testing-batches/asset-reference-inspector/run-<guid>/`，并在 `finally` 块中强制递归清理沙箱工程副本（**严禁改动 `assets/asset-reference-inspector/` 仓库源夹具，严禁向 `docs/` 写入任何截图、JSON 或日志；调用读图工具前须确认图片 `<= 250 KB` 且长边 `<= 1024 px`，单轮最多 2 张**）：

```powershell
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

python scripts/check-arch.py
if ($LASTEXITCODE -ne 0) { throw "check-arch.py failed" }
npm.cmd run check:asset-meta
if ($LASTEXITCODE -ne 0) { throw "check:asset-meta failed" }

$base = Join-Path $PWD 'tmp/docs-artifacts/testing-batches/asset-reference-inspector'
$runDir = Join-Path $base ("run-" + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Force -Path $runDir | Out-Null

try {
    cargo test --locked -p me-asset -p me-scene -p me-editor -- asset_reference
    if ($LASTEXITCODE -ne 0) { throw "asset_reference unit tests failed" }

    cargo build --locked --release -p me-editor
    if ($LASTEXITCODE -ne 0) { throw "me-editor release build failed" }

    # 执行全量无窗口走查：覆盖 ARIU-01..ARIU-12（含 T0 19 边全序、筛选器、演练 1..4、
    # 同场景 5 步聚焦 Insp_UiImage_sprite_slice_id、键盘导航屏蔽与 1600x900/1024x720/880x640 200px 窄栏断言）
    & .\target\release\me-editor.exe --nographics --verify-asset-reference-inspector $runDir `
        2>&1 | Tee-Object -FilePath "$base/latest-verify.log"
    if ($LASTEXITCODE -ne 0) { throw "verify-asset-reference-inspector failed ($LASTEXITCODE)" }
}
finally {
    if (Test-Path -LiteralPath $runDir) {
        Remove-Item -LiteralPath $runDir -Recurse -Force -ErrorAction SilentlyContinue
    }
}
```

- **离屏与独立桌面会话边界（`DESK-*`）**：`--nographics` 完整覆盖 19 条基线边提取、筛选组合、同场景 5 步字段定位、跨文件只读保护、四项动态演练、键盘事件路由与 `200 px` 窄栏盒模型断言；真实桌面窗口下的脉冲高亮动画视觉观感与鼠标连续滚轮浏览手感归入 `docs/testing-batches.md` 独立非前台 Windows 桌面会话合并补验。

### 5.3 实现后界面走查逐项验收清单（`ARIU-01 ~ ARIU-12`）

| 编号 | 走查维度 | 具体通过判据 |
| :--- | :--- | :--- |
| **`ARIU-01`** | **架构门禁与 Project 原位复用** | `python scripts/check-arch.py` 与 `npm run check:asset-meta` 退出码均为 `0`（`asset_db.rs` 与 `controls.rs` 零净增行，新增模块 `<= 480` 行）；所有检视与审计交互原位集成于现有 `Project` 面板，子装饰节点均带 `"::"`。 |
| **`ARIU-02`** | **基线 19 边全序与子切片聚合** | `T0` 精确提取 `E01..E19`；`AtlasSheet.png` 聚合入边严格等于 `[E02, E03, E04, E08, E09, E15, E19, E05, E07]`（`#0: 0, #1: 6, #2: 3`）；`Unused Assets` 唯一命中 `AuditAtlas.spriteatlas.ron`，不误报含子切片引用的父源图。 |
| **`ARIU-03`** | **多维筛选与空结果恢复** | 正向／反向／传递树／审计四页签与子切片范围、状态、14 类资产类型及关键词搜索可自由组合过滤，结果严格保持 `EdgeSortKey` 升序；空匹配提供 `[Clear Filters]` 一键恢复。 |
| **`ARIU-04`** | **同场景 5 步字段直达（零脏写）** | 折叠父节点与组件面板后定位活动场景边（如 `E19`），同帧展开祖先链 `"HUD"` 与 `"Fold_UiImage"`，选中 `#41` 并滚动脉冲聚焦精确控件 `"Insp_UiImage_sprite_slice_id"`，全程 `scene_dirty == false`。 |
| **`ARIU-05`** | **跨文件只读定位与脏场景保护** | 在 `scene_dirty == true` 下点击未打开场景、`Prefab`（如 `E12`）或脚本边时，零切场、零实例化、零脏标丢失，仅高亮 `Project` 目标并填充五元组详情卡；点击 `[Open Scene & Locate…]` 遇脏场景必弹 `[Save & Open / Discard / Cancel]`。 |
| **`ARIU-06`** | **移动改名 `StalePathHint` 与零重解析** | 跨目录移动改名资产时引用方重解析数为 `0`、未保存宿主磁盘字节不变，入边保持 `Resolved` 并提示 `⇄ Moved`；宿主显式保存后恢复 `Current`。 |
| **`ARIU-07`** | **缺失分类定位与非破坏保存** | 准确区分 `MissingAsset`（3 子类）、`MissingSidecar`、`MissingSubAsset`、`CorruptTarget`、`InvalidPathHint`（零越界 I/O）；删除源图或子切片后修改同实体无关属性并 `Ctrl+S`，原作者 `(guid, path_hint, slice_id)` 100% 字节级保留，严禁钳回 `#0`。 |
| **`ARIU-08`** | **P0 重复 `AssetGuid` 置顶硬隔离** | 出现重复 `.meta` GUID（含孤立侧车）时，`Audit` 面板 P0 置顶按升序列出冲突侧车路径，所有关联引用边（如 `E06, E13`）强制标为 `DuplicateIdentity`，解除冲突当帧自动恢复 `Resolved`。 |
| **`ARIU-09`** | **规范化依赖环与树防死锁** | `CycleA.js <-> CyclePrefab.prefab.ron` 四路查询输出字节一致的 `CycleA.js -> CyclePrefab.prefab.ron -> CycleA.js`；传递树在重复祖先处隐藏 `▸` 并显示 `[↻ Cycle -> …]`，`expanded_vertices` 有界。 |
| **`ARIU-10`** | **脏场景实时叠加与 `Play / Stop` 冻结** | 未保存增删引用（如移除 `#31` `SpriteRenderer`）当帧同步增减 `E15`，`Ctrl+Z` 即时恢复，弃改零磁盘重读回退；`Play` 期间冻结叠加层免疫运行期生成物，`Stop` 恢复编辑态。 |
| **`ARIU-11`** | **全键盘导航、历史跳转与快捷键屏蔽** | 支持方向键浏览／树展开、`Enter` 定位、`Shift+Enter` Pivot、`Alt+Left/Right` 历史往返、`Ctrl+F` 搜索与 `Esc` 逐级退出；输入框聚焦或列表按 `Delete` 时严禁误触场景工具切换或删除实体／资产。 |
| **`ARIU-12`** | **`200 px` 极窄栏响应式与零残留** | 在 `1600×900`、`1024×720` 与 `880×640`（含窄侧栏 `Project` 与 `200 px` Inspector）下，双行卡片与折行详情自动生效，全部可交互控件 `width >= 20 px`、零裁切、零重叠；验证后 `tmp/` 零残留。 |
