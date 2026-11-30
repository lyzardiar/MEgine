# RuleTile 规则编辑、跨块派生预览与双端交互 UE 规格

- **任务编号**：`task_2be046e8`（前置界面 UE 设计与实现后走查基准）
- **正式系统规格**：[tilemap-rule-tile.md](tilemap-rule-tile.md)（`task_43b37593`，Phase 2C）
- **关联界面基线**：[tile-palette-scene-brush-ue.md](tile-palette-scene-brush-ue.md) · [tilemap-grid-and-rendering.md](tilemap-grid-and-rendering.md) · [sprite-atlas-pixel-perfect-ue.md](sprite-atlas-pixel-perfect-ue.md)
- **代码核对基线**：`rewrite/v2`（严守 `scripts/check-arch.py` 单文件 `<= 600` 行门禁、复用 `TilePalette` / `SpriteAtlasInspector` 架构与 `theme_ext::pk` 令牌）

---

## 1. 设计范围、模块切分与底层防坑铁律

### 1.1 核心交互定位

围绕上游规格“**场景只存逻辑 `AssetGuid`，子图、旋转与碰撞纯函数实时派生**”的核心契约，在既有 `Tile Palette`、资产 `Inspector` 与 `Scene 2D` 画笔工作流之上扩展以下交互闭环：
1. **多入口无死角创建与 Tile Palette 混排**：打通菜单、Project 右键与 Sprite Editor 三路 `RuleTile`（`*.ruletile.ron`）创建流程，与静态 `*.tile.ron` 同盘混排、统一检索定位。
2. **直觉化 `3×3` 九宫格规则编辑与冲突预警**：提供左键高频四态循环、右键全量七谓词菜单、中心对称姿态切换、First-Match 优先级上下调序，以及同分遮蔽（Shadowed Rule）静态预警。
3. **Scene 2D 跨 `16×16` 块 $3\times 3$ 实时派生预览**：画笔悬停与拖拽未松手期间，通过虚拟叠加查询同步预览落笔格及其跨块外扩邻格的实时拼接变形与正交旋转朝向。
4. **面板感知双轨撤销、`200 px` 极窄栏与分级故障隔离**：严格隔离 `RuleTile` 资产草稿撤销栈与场景 `TransactionLog`；保障 `200 px` 窄栏下九宫格可点不缩水；落实单条损坏规则子图的精确洋红隔离与 `me-player` 非零预检。

### 1.2 `me-editor` 单文件 `<= 600` 行模块落位

当前 `tile_palette.rs`（`565` 行）、`tile_palette_ui.rs`（`380` 行）、`tile_brush.rs`（`364` 行）与 `inspector_panel.rs`（`361` 行）均已承载完整静态瓦片逻辑。新增 `RuleTile` 界面与预览代码必须拆入独立模块：

| 新增或扩展模块 | 行数上限 | 职责边界 |
| --- | --- | --- |
| `crates/me-editor/src/rule_tile_ui.rs` | `<= 420` 行 | 构建 `RuleTileInspector`：顶栏默认精灵／乘色／碰撞／连通组、规则卡片列表、`3×3` 邻域矩阵、输出与对称控件、同分遮蔽／断链横幅及 `< 260 px` 窄栏纵向堆叠布局。 |
| `crates/me-editor/src/rule_tile_actions.rs` | `<= 380` 行 | 维护 `RuleTileDraft`（含独立资产撤销／重做栈）、处理 `RuleTileCreateDialog`、邻域谓词切换、规则增删复制调序、原子写盘（保持 `.meta` 不变）及触发场景关联块 `revision` 递增。 |
| `crates/me-editor/src/tile_brush_rule_preview.rs` | `<= 260` 行 | 基于虚拟叠加层 $Q_{\text{virtual}}$ 求解活跃笔划／悬停格 $\Delta \mathcal{G}$ 及其 $3\times 3$ 占用邻格 $\mathcal{N}(\Delta \mathcal{G})$ 的实时派生 `(SpriteKey, QuadTransform2D)`，驱动遮罩隐藏与正交角点预览。 |
| `crates/me-editor/src/headless_canvas/rule_tile.rs` | `<= 420` 行 | 承载 `--nographics --verify-rule-tile <dir>` 下的资产创建、规则编辑、同分调序、双轨撤销、`200 px` 窄栏几何与跨四块接缝像素核验。 |

### 1.3 三项强制实现防坑铁律

1. **装饰子节点 `"::"` 命中冒泡**：`3×3` 九宫格按钮（`RuleCell_<i>_<slot>`）、中心对称按钮（`RuleCenter_<i>`）、规则调序按钮与 Tile Palette 混排条目内的图标、角标、缩略图及折行文本节点，命名必须包含 `"::"`（如 `"RuleCell_0_2::glyph"`、`"TilePaletteTile_<guid>::rule_badge"`），确保点击准确冒泡至父按钮。
2. **微型角标与网格分隔线显式 `corner_radius: 0.0`**：九宫格 `1 px` 分隔线、对称方向指示细线、Tile Palette `"R"` 角标底框及小于等于 `4.0 px` 的状态色条必须显式设置 `corner_radius: 0.0`，防止默认 `6.0` 圆角在 `SDF_UI_WGSL` 下丢弃片元。
3. **视觉九宫格行主序与 `me_ecs` 邻域偏移的显式置换铁律**：
   - `RuleTileAsset` 与 Inspector `3×3` 视觉九宫格固定采用**顶左向下行主序**（`+X` 向右、`+Y` 向上）：
     `[0:NW(-1,+1), 1:N(0,+1), 2:NE(+1,+1), 3:W(-1,0), 4:E(+1,0), 5:SW(-1,-1), 6:S(0,-1), 7:SE(+1,-1)]`；
   - 而现有 [tilemap.rs](../../crates/me-ecs/src/tilemap.rs#L16-L17) 中的 `NEIGHBOR_OFFSETS` 为**底左向上升序** `[0:SW, 1:S, 2:SE, 3:W, 4:E, 5:NW, 6:N, 7:NE]`！
   - 编辑器预览与运行时匹配器提取八邻域时，必须使用独立常量 `RULE_NEIGHBOR_OFFSETS` 或显式双向置换表 `ECS_FROM_VISUAL = [5, 6, 7, 3, 4, 0, 1, 2]`，**严禁按相同数组下标直连导致上下邻域（如上直边与下直边、右上缺口与右下缺口）Y 轴反转**。

---

## 2. 创建入口、Tile Palette 混排与 `RuleTileInspector` 规范

### 2.1 三处统一创建入口与 `RuleTileCreateDialog`

在 [context_menus.rs](../../crates/me-editor/src/context_menus.rs)（`create_asset_entries` 的 `"assets-create-2d"` 子菜单及 `build_project_context_menu`）与 Sprite Editor 工具栏同步扩展以下入口（Play 模式下统一置灰禁用）：

| 触发位置 | 菜单文案 | 固定 Action ID | 默认源图预填与弹窗行为 |
| --- | --- | --- | --- |
| `Assets > Create > 2D` 及 Project 空白右键 `Create > 2D` | `Rule Tile` | `AssetCreate_RuleTile` | 若当前 `selected_asset` 为有效 `Sprite` 则自动预填该源图与 `slice_id = 0`；否则预选当前目录（或全工程）首个 `Sprite`，无 `Sprite` 时弹窗内提示先选择默认源图。 |
| Project 选中 `Sprite` 资产右键菜单 | `Create Rule Tile…` | `AssetCreateRuleTileBtn` | 紧随既有 `Create Tile…`（`AssetCreateTileBtn`）下方；预填选中源图 `guid`、`slice_id = 0`（`Whole Sprite`）及源图文件名词干。 |
| Sprite Editor 选中子图（`selected_slice != 0`） | `Create Rule Tile…` | `SpriteSliceCreateRuleTileBtn` | 紧随 `SpriteSliceCreateTileBtn` 右侧；预填当前源图 `guid`、稳定子图 `selected_slice` 及切片名称。 |

- **弹窗控件契约（`RuleTileCreateDialog`）**：
  - 包含目录拾取器 `RuleTileCreateFolderPick`、必填默认源图与子图拾取器 `RuleTileCreateSpritePick`、文件名输入框 `RuleTileCreateName`（自动补齐 `.ruletile.ron` 后缀，聚焦态 `FocusedInput::RuleTileCreateName`）、确认 `RuleTileCreateConfirm` 与取消 `RuleTileCreateCancel`（支持 `Enter` 提交、`Esc` 关闭）。
  - **防脏资产校验**：未选定非零 `default_sprite_guid`、文件名非法或目标路径已存在同名 `.ruletile.ron` / `.meta` 时，保持弹窗打开并在底部展示琥珀错误文本（绝不覆盖既有资产与 GUID）。
  - **创建后连贯流转**：原子写出 `<Name>.ruletile.ron`（初始 `version: 1, rules: []`）与同名 `.meta`（`importer: RuleTile`），刷新资产库，将 `selected_asset` 指向新文件以在右侧 Inspector 立即展开 `RuleTileInspector`，同步将 `TilePalette.chosen` 设为该新 `RuleTile`（Scene 画笔保持待用户显式点击激活）。

### 2.2 Tile Palette 静态 `Tile` 与 `RuleTile` 同盘混排规范

扩展 [tile_palette_assets.rs](../../crates/me-editor/src/tile_palette_assets.rs) 中的 `Catalog`，同时索引 `ImporterKind::Tile`（`*.tile.ron`）与 `ImporterKind::RuleTile`（`*.ruletile.ron`）：

1. **统一列表与角标区分**：
   - 两类资产按显示名不区分大小写混合排序，共用 `TilePaletteTile_<guid>` 命中节点、`TilePaletteSearch` 过滤与键盘方向键导航。
   - `RuleTile` 条目的 `16 × 16 px` 缩略图采样其 `default_sprite`（`default_sprite_guid` + `default_sprite_slice_id`），并在缩略图右下角叠加 `7 × 7 px` 青蓝角标 `"TilePaletteTile_<guid>::rule_badge"`（底 `pk::IC_CANVAS` `#38BDF8`，`corner_radius: 0.0`），窄栏单列模式下在名称右侧附短标 `"Rule"`。
2. **选中详情与快捷编辑联动**：
   - 在 Palette 选中 `RuleTile` 时，底部详情区显示：
     - 标题：`<Name> (Rule Tile · <active>/<total> rules)`（若非空 `match_group` 则附加 `· Group: <group>`）；
     - 默认源：`<default_sprite_path> / <SliceName> · #<default_sprite_slice_id>`；
     - 操作按钮：除既有 **`[Ping]` (`TilePalettePing`)** 外，新增 **`[Edit Rules]` (`TilePaletteEditRulesBtn`)**——点击后在保留当前 `TilePalette.target` 目标层不丢失的前提下，设置 `selected_asset` 并将 `Inspector` 切换至该 `RuleTileInspector`！

### 2.3 `RuleTileInspector` 面板布局与控件矩阵

当 `inspector_panel.rs::build_inspector` 检测到 `selected_asset` 为 `*.ruletile.ron` 时，渲染专用 `RuleTileInspector`：

```text
RuleTileInspector: Wall.ruletile.ron *            [Revert] [Apply]
+----------------------------------------------------------------+
| v Default & Shared Settings (Fold_RuleTileDefaults)            |
|   Default Sprite   [🖼 RuleSwatches / #1 ▾] [Locate]           |
|   Tint             [■ #FFFFFFFF]                               |
|   Default Collider [Solid Cell          ▾]                     |
|   Match Group      [StoneWall            ]                     |
+----------------------------------------------------------------+
| v Tiling Rules (6 / 128) · First-Match Wins     [+ Add Rule]   |
| +------------------------------------------------------------+ |
| | [x] #0 (ID:1)                      [▲] [▼] [⧉] [✕]         | |
| |   +---+---+---+   Output   [Inherit Default ▾] [#6 Red  ▾] | |
| |   | · | ✕ | · |   Symmetry [Fixed            ▾]            | |
| |   +---+---+---+   [x] Transform Output (Disabled in Fixed) | |
| |   | ✕ | • | ✕ |   Collider [Inherit (Solid)  ▾]            | |
| |   +---+---+---+                                            | |
| |   | · | ✕ | · |   [Cond ▾] Left-click cycles ·/✓/✕/∅       | |
| |   +---+---+---+                                            | |
| +------------------------------------------------------------+ |
| | [x] #1 (ID:2)                      [▲] [▼] [⧉] [✕]         | |
| |   (Same 8-neighbor pattern as #0 -> Output #5 Green)       | |
| |   ⚠ Shadowed by Rule #0 (ID:1) due to First-Match priority | |
| |   [Move Above #0]                                          | |
| +------------------------------------------------------------+ |
| | [x] #4 (ID:5 · Inner Concave)      [▲] [▼] [⧉] [✕]         | |
| |   +---+---+---+   Output   [Inherit Default ▾] [#4 Org  ▾] | |
| |   | · | ✓ | ✕ |   Symmetry [Rotate 90°       ▾]            | |
| |   +---+---+---+   [x] Transform Output                     | |
| |   | ✓ | ↻ | ✓ |   Collider [Inherit (Solid)  ▾]            | |
| |   +---+---+---+                                            | |
| |   | · | ✓ | · |                                            | |
| |   +---+---+---+                                            | |
| +------------------------------------------------------------+ |
+----------------------------------------------------------------+
```

#### 2.3.1 固定 Widget ID 与字段校验全表

| 分区 | 字段或控件 | 固定 Widget ID | 交互形态与校验规则 |
| --- | --- | --- | --- |
| 顶栏动作区 | 资产名 + 脏标 + 保存／还原 | `RuleTileTitle`<br/>`RuleTileRevertBtn`<br/>`RuleTileApplyBtn` | 内存草稿 `author != applied` 时标题附加 `"*"` 且激活 `Revert` / `Apply`；点击 `Apply` 原子写盘（保留 `.meta` 原 GUID）并即时刷新场景关联块；Play 态禁用编辑并提示 `"Asset editing is disabled in Play Mode"`。 |
| 默认配置区 | `Default Sprite`<br/>`Locate` | `RuleTileDefaultSpritePickBtn`<br/>`RuleTilePingDefaultBtn` | 复用分页 `sprite_choices` 选择源图整图 `#0` 或切片 `#id`，左侧附 `20 × 20 px` 缩略图；`Locate` 在 Project 高亮源 PNG。 |
| 默认配置区 | `Tint`<br/>`Default Collider`<br/>`Match Group` | `OpenColor_RuleTileTint`<br/>`RuleTileDefaultCollisionPickBtn`<br/>`CanvasEdit_RuleTileMatchGroup` | `Tint` 限有限 `[0.0..=1.0]`；`Default Collider` 为 `None` \| `Solid Cell`；`Match Group` 提交时自动 `trim()` 并校验长度 `<= 64`（超长截断并提示）。 |
| 规则列表头 | 计数与新增按钮 | `RuleTileRulesHeader`<br/>`RuleTileAddRuleBtn` | 显示 `"Tiling Rules (N / 128) · First-Match Wins"`；点击 `+ Add Rule` 在末尾追加新规则（从 `next_rule_id` 取单调递增 `id`，默认继承外层源图与 `default_sprite_slice_id`）；`N == 128` 时按钮置灰。 |
| 规则卡片头 | 启用、调序、复制与删除 | `RuleEnable_<i>`<br/>`RuleUp_<i>` / `RuleDown_<i>`<br/>`RuleDup_<i>` / `RuleDel_<i>` | • `RuleUp_<i>` / `RuleDown_<i>` 交换相邻下标并**保留各自原 `rule.id` 不变**（`i == 0` 置灰 `▲`，末项置灰 `▼`）。<br/>• `RuleDup_<i>` 在 `i + 1` 处拷贝当前规则并分配新 `id`。 |
| 九宫格编辑 | 8 邻域格 + 中心对称格 + 高级谓词菜单 | `RuleCell_<i>_<0..7>`<br/>`RuleCenter_<i>`<br/>`RuleAdvancedCondBtn_<i>` | • `slot` 严格对应 `[0:NW, 1:N, 2:NE, 3:W, 4:E, 5:SW, 6:S, 7:SE]`。<br/>• **左键点击 `RuleCell_<i>_<slot>`**：按 `DontCare (·)` $\to$ `This (✓)` $\to$ `NotThis (✕)` $\to$ `Empty (∅)` 四态快速循环。<br/>• **右键点击该格（或先选格再点 `RuleAdvancedCondBtn_<i>`）**：弹出全量 7 谓词菜单，支持设置 `AnyNonEmpty (+)`、`Specific { guid, path }`（二级分页拾取项目任意 `Tile` / `RuleTile`）与 `MatchGroup(name)`。<br/>• **点击中心格 `RuleCenter_<i>`**：循环切换 `Fixed (•) -> Rotate90 (↻) -> MirrorX (↔) -> MirrorY (↕) -> MirrorXY (✥)`。 |
| 规则输出区 | 源图继承／覆盖、切片、对称输出与碰撞覆盖 | `RuleSpriteSourcePick_<i>`<br/>`RuleSlicePick_<i>`<br/>`RuleSymmetryPick_<i>`<br/>`RuleApplySymmetryToggle_<i>`<br/>`RuleCollisionPick_<i>` | • `RuleSpriteSourcePick_<i>` 首项为 `"Inherit Default Sprite"`（置 `sprite_guid = None`，`RuleSlicePick_<i>` 直接列出 `default_sprite_guid` 下的全部切片，省去重复选图）；亦可指定独立源图 `Some(guid)`。<br/>• `RuleApplySymmetryToggle_<i>` 在 `symmetry == Fixed` 时置灰；取消勾选时仅旋转匹配邻域、输出保持正向。<br/>• `RuleCollisionPick_<i>` 三选一：`Inherit Default`（`None`）\| `None` \| `Solid Cell`。 |

#### 2.3.2 八邻域七类谓词视觉编码表

| `NeighborCondition` 变体 | `26 × 26 px` 格内符号 | 色彩令牌（符号 / 边框） | 悬浮 Tooltip 格式 |
| --- | --- | --- | --- |
| `DontCare` | 细圆点 `·` | `pk::DIM` / `pk::INPUT_BORDER` | `"<Dir> (<dx>,<dy>): Don't Care (*)"` |
| `This` | 粗勾号 `✓` | `pk::OK` (`#2FBF71`) / `#2FBF7199` | `"<Dir> (<dx>,<dy>): This RuleTile (T)"` |
| `NotThis` | 叉号 `✕` | `pk::ERR` (`#F04D58`) / `#F04D5899` | `"<Dir> (<dx>,<dy>): Not This / Empty (!T)"` |
| `Empty` | 空集符 `∅` | `pk::HI` / 虚线框 `pk::MUTED` | `"<Dir> (<dx>,<dy>): Strictly Empty (0)"` |
| `AnyNonEmpty` | 加号 `+` | `pk::WARN` (`#F5A524`) / `#F5A52499` | `"<Dir> (<dx>,<dy>): Any Non-Empty Tile (+)"` |
| `Specific { guid, path }` | `S` + 微缩略角标 | `#C792EA` (`pk::IC_MESH`) / `#C792EA99` | `"<Dir> (<dx>,<dy>): Specific -> <path> (<guid>)"` |
| `MatchGroup(group)` | `G` | `pk::IC_CANVAS` (`#38BDF8`) / `#38BDF899` | `"<Dir> (<dx>,<dy>): Match Group '<group>'"` |

#### 2.3.3 优先级冲突与不可达规则（Shadowed Rule）静态反馈

每次修改 `RuleTileDraft` 时即时扫描启用规则序 `0..len`：
1. **同条件或子集遮蔽预警（`RuleShadowWarn_<j>`）**：若启用规则 `#j` 的对称展开邻域模式集合被某条排在前面的启用规则 `#i`（`i < j`）完全覆盖（例如夹具 `Wall.ruletile.ron` 中 `rules[0]` 与 `rules[1]` 同为四正交 `!T`），在 `#j` 卡片底部渲染琥珀提示条：
   - 文案：`"⚠ Shadowed by Rule #<i> (ID:<id_i>) — First-Match stops at #<i>."`
   - 附快捷调序按钮：**`[Move Above #<i>]` (`RulePromoteAbove_<j>`)**，点击后将 `#j` 直接上移至 `#i` 之前，一键验证同分决胜翻转。
2. **全通配吞没与空连通组预警**：若非末条启用规则 8 格全为 `DontCare`，提示 `"⚠ All-DontCare wildcard blocks every rule below"`；若某格设为 `MatchGroup("")`，标琥珀框提示 `"⚠ Empty MatchGroup never matches"`。

---

## 3. Scene 2D 跨块 $3\times 3$ 邻域派生笔刷预览规范

### 3.1 虚拟叠加层 $Q_{\text{virtual}}$ 与外扩邻格同步预览

在 `tile_brush_rule_preview.rs` 中扩展 [tile_brush_overlay.rs](../../crates/me-editor/src/tile_brush_overlay.rs) 的 `append` 管线，使作者在松开左键前即可看到跨 `16×16` 块接缝的真实自动拼接结果：

```mermaid
flowchart LR
    Input["Scene 2D 悬停格 hover 或拖拽笔划 ΔG"] --> VMap["构造虚拟格查询 Q_virtual(x, y) · ΔG 取拟写值, 其余取现值 M(c)"]
    VMap --> Ring["展开 3×3 影响域 P = ΔG ∪ (N(ΔG) ∩ Occupied)"]
    Ring --> Eval["对每个 c ∈ P 提取 8 邻域并匹配得 (SpriteKey, QuadTransform2D)"]
    Eval --> Mask["将 P 中原有占用格写入 mask_preview_cells (零块缓存重上传)"]
    Mask --> Emit["绘制预览 Quad · ΔG 用 0.55 半透明橙框, 外圈邻格用 1.0 原位变形"]
```

1. **落笔格与受波及邻格的双级透明度区分**：
   - **拟修改格 $c \in \Delta \mathcal{G}$**：`Paint` 模式下按 `Q_virtual` 邻域匹配出的派生切片与正交朝向以 **`PREVIEW_ALPHA = 0.55` 半透明** + `1.6 px` 橙色外框绘制（例如悬停在夹具缺口 `(1, 1)` 时，`(1, 1)` 半透明显示右上外凸角蓝 `#0000FF`）；`Erase` 模式下隐藏原格并绘橙色斜杠框。
   - **外扩 $1$ 圈受波及已占用邻格 $n \in \mathcal{N}(\Delta \mathcal{G}) \setminus \Delta \mathcal{G}$**：若其新派生 `(SpriteKey, QuadTransform2D)` 与提交前状态不同（例如悬停／补刷 `(1, 1)` 导致左下邻居 `(0, 0)` 从内凹角橙 `#FF8000` 变为实心中心绿 `#00FF00`，或擦除负块 `(-1, 0)` 导致相邻正块 `(0, 0)` 变为左直边），临时将 $n$ 加入 `mask_preview_cells` 并以 **`1.0` 完整不透明度**绘制新派生 Quad。
   - **取消零开销回退**：鼠标移开或按 `Esc` 取消笔划时，清空 `mask_preview_cells`，底层未改动的 `TilemapCache` 块缓冲零重传立即恢复原画面。
2. **无渗色正交角点置换统一入口**：
   - 预览层与正式 `me-render/src/tilemap/pass.rs` 块构建器必须调用同一个正交角点映射函数：对格四角 `[BL, BR, TR, TL]` 按 `QuadTransform2D`（`Identity`、`Rotate90CW`、`Rotate180`、`Rotate270CW`、`FlipX`、`FlipY`、`FlipXY`）置换提交给 `OrderedQuad::world_sprite(origin, [axis_u, axis_v], ...)`，保留 `isolate_sampling` 半纹素内缩不变，杜绝旋转 `90°` 后边缘像素方向错误或图集邻片渗色。
3. **`Pick` 取样与状态栏派生读数**：
   - `Pick` 点击任意 `RuleTile` 占用格时，始终读取 `Tilemap::tile_at(cell)` 中的**作者逻辑 `RuleTile` `AssetGuid`** 同步至 `TilePalette`，绝不误取为派生子图；
   - 状态栏在 `Cell (x,y) · Chunk (cx,cy)` 后附加只读派生摘要：`· Rule #4 (ID:5, 0°)` 或 `· Default`，辅助作者即时核对哪条规则胜出。

---

## 4. 双轨撤销隔离、`200 px` 极窄栏与分级失效恢复

### 4.1 场景 `TransactionLog` 与 `RuleTile` 资产撤销栈双轨隔离

为确保场景画笔撤销与资产规则调序撤销互不串扰、且严格遵守“场景存档零派生数据落盘”，实行**焦点感知的双轨撤销协议**：

| 维度 | 轨道 A：Scene 瓦片画笔与图层编辑 | 轨道 B：`RuleTileInspector` 资产规则编辑 |
| --- | --- | --- |
| **状态宿主** | `app.world.resource::<TransactionLog>()`（`SceneOp::PatchTileCells` 等） | `EditorState::rule_tile_draft` 内部独立环形栈 `(undo_stack, redo_stack)`（上限 `64` 步） |
| **持久化目标** | `.mscene.ron` / `.mscene.bin`（**仅含逻辑 `tile_guid` 与 `tile_path`**） | `assets/.../<Name>.ruletile.ron`（**严格保持 `.ruletile.ron.meta` 原 GUID 字节不变**） |
| **触发与路由条件** | `FocusPanel` 为 `Scene`、`Hierarchy`、`TilePalette` 或检视场景实体时按 `Ctrl+Z / Ctrl+Y` | `FocusPanel::Inspector` 检视 `*.ruletile.ron` 且无活跃画笔笔划时按 `Ctrl+Z / Ctrl+Y` |
| **跨块缓存联动** | 提交／`Undo`／`Redo` 改动 $\Delta \mathcal{G}$ 后，按 $\mathcal{N}(\Delta \mathcal{G})$ 计算去重脏块集 $\mathcal{B}_{\text{dirty}}$（中心 `1` 块、跨边 `2` 块、跨角如 `(-1,-1)` 同步递增 `4` 个相邻块 `revision`） | 点击 `[Apply]`（或已应用状态下执行资产 `Undo` / `Redo` 原子回写 `.ruletile.ron`）时，扫描全场景含该 `RuleTile` `AssetGuid`（或变更 `match_group` 同组）的块及其接触邻块递增 `revision`，全图当帧重算拼接与碰撞，**`scene_dirty` 保持不变** |
| **未保存切离与 `Revert`** | 活跃笔划中按 `Ctrl+Z` 或 `Esc` 仅取消预览，不消耗历史记录 | 点击 `[Revert]` 丢弃未 `Apply` 草稿还原磁盘状态；切换选中其他资产前若存在未 `Apply` 草稿，自动保留在内存 `rule_tile_drafts` 映射中并在顶部显示未应用标记（或点 `Apply` 落盘） |

### 4.2 `200 px` 极窄栏响应式布局规则

以 `insp_widgets::inspector_available_width(tree, body) < 260.0 px` 为断点（覆盖 `1024 × 720`、`880 × 640` 窗口及手动拖至 `200 px` 宽的 `Inspector` 和 `Tile Palette`）：

| 区域 | 宽栏态（`iw >= 260 px`） | 极窄栏态（`200 px <= iw < 260 px`） | 可点尺寸硬约束 |
| --- | --- | --- | --- |
| `RuleTileInspector` 顶栏与默认配置 | 左标签 + 右控件单行并排；`Revert / Apply` 右对齐 | 标签置顶独占一行，`Default Sprite`、`Default Collider`、`Match Group` 控件占满 `100%` 宽；`Revert / Apply` 双列等分整行 | 拾取框与文本框宽 `>= 140 px`，按钮高 `24 px` |
| 单条规则卡片 `RuleCard_<i>` | **左右分栏**：左侧 `84 × 84 px` 九宫格，右侧纵向排布 `Output`、`Symmetry`、`Transform Output`、`Collider` | **上下堆叠**：<br/>1) 顶栏：`[x] #i` + 右侧紧凑 `[▲][▼][⧉][✕]`（各 `22×22 px`）；<br/>2) 中栏：左置完整 **`84 × 84 px` 九宫格（每格固定 `26×26 px` 绝不压缩变形）** + 右侧 `36×36 px` 输出切片预览与 `[Cond ▾]`；<br/>3) 底栏：全宽逐行堆叠 `Output`、`Symmetry`、`Transform Output` 与 `Collider` | 九宫格每格恒 `>= 26 × 26 px`，零重叠、零横向截断 |
| 遮蔽告警与断链卡片 | 单行或宽幅展示 + 同行修复按钮 | 按 `wrap = (iw - 20.0).max(120.0)` 逐词折行，修复按钮（如 `[Move Above #0]`、`[Rebind Slice]`）独占全宽次行 | 右缘留白 `>= 6 px` |
| `Tile Palette` 混排列表 | `>= 420 px` 多列 `50 px` 网格带角标 | `< 420 px`（含 `200 px`）切换为 `22 px` 单列列表，右侧保留 `"Rule"` 短标，悬浮显示完整相对路径 | 复用 `TP-11` 全部窄栏几何保证 |

### 4.3 三级失效诊断、精确洋红隔离与一键恢复矩阵

| 故障等级与注入场景 | Scene / Game 画面与物理表现 | `Tile Palette` 与 `RuleTileInspector` 诊断及恢复动作 | 独立 `me-player` 启动行为 |
| --- | --- | --- | --- |
| **1. `*.ruletile.ron` 或 `.meta` 缺失／GUID 冲突／RON 损坏** | 保留格内逻辑 `tile_guid`；所有引用该 `RuleTile` 的占用格整格渲染**纯洋红 `#FF00FF`**，物理碰撞视为空。 | `Pick` 后在 Palette 顶部置顶错误卡（列出 `RuleTile GUID`、路径与原因），禁用 `Paint`、允许 `Erase`；Console 按 GUID 去重报告 `1` 次；恢复原 GUID 配对文件按 `Ctrl+R` 全图即时恢复。 | 启动预检失败，向 `stderr` 输出缺失 `RuleTile` GUID、路径、层与首个格坐标，**非零退出且不写 PNG**。 |
| **2. `RuleTile` 完好，但 `default_sprite` 或某条 `enabled == true` 规则引用的源图／`slice_id` 缺失**（如移除内凹角 `slice_id = 4`） | **精确按格隔离（严禁静默回退 `default_sprite`！）**：仅实际匹配命中该损坏规则（或回退到损坏默认切片）的格（如 `(0, 0)`）渲染**纯洋红 `#FF00FF`**；其余命中完好规则的格（中心绿、直边青、外凸蓝）`100%` 正常渲染。 | `RuleTileInspector` 将对应 `RuleCard_<i>` 描红框 `pk::ERR`，标明 `"⊗ Missing Slice #<id> (Rule ID:<rule_id>)"`，提供 **`[Rebind Slice]`**（重选有效切片）与 **`[Locate Sprite]`**；Console 按 `(rule_tile_guid, rule_id, sprite_guid, slice_id)` 去重告警。*（已 `enabled = false` 的禁用规则仅在卡片内次级提示，不阻断运行。）* | 启动预检遍历被引用 `RuleTile` 的 `default_sprite` 与全部 `enabled == true` 规则，发现任一失效立即输出四元组定位并**非零退出且不写 PNG**。 |
| **3. 已烘焙图集页 `.mcook` 缺失／过期，但源 `Sprite` 与切片完好** | 自动回退源图切片并执行相同的正交角点置换，颜色与旋转边缘（如右直边亮黄条）`100%` 正常，`Paint` 正常可用。 | Palette 详情区与 `RuleTileInspector` 顶部显示琥珀提示 `"Source Sprite fallback"` 与 **`[Open Sprite Atlas]` (`RuleTileOpenAtlasBtn`)** 一键跳转重烘焙。 | 无缝回退源图采样，像素逐点一致，正常退出码 `0`。 |

---

## 5. 夹具真值核对、证据边界与 `RT-01 ~ RT-12` 走查清单

### 5.1 固定夹具 `assets/tilemap-rule-tile/` 像素与拼接核对表

对齐上游规格 §4.1 固定夹具（分辨率 `320 × 180`，每格 `8 × 8 px`，格 `(x, y)` 像素中心 `(164 + 8x, 86 - 8y)`，像素框 `[160 + 8x, 168 + 8x) × [82 - 8y, 90 - 8y)`）：

| 测点区域与格坐标 `(x, y)` | 所在 `16×16` 块 | 八邻域特征与命中分支 | 采样像素坐标与精确期望色值 | 核心验证意图 |
| --- | --- | --- | --- | --- |
| 跨四块中心 `(-1, -1)` | `(-1, -1)` | 跨 `(-1,-1),(-1,0),(0,-1),(0,0)` 四块 8 邻全 `T` $\to$ `rules[5] (Identity)` | 中心 `(156, 94)` = **`#00FF00`（纯绿）** | 验证负坐标跨四块接缝八邻域查询无断缝 |
| L 型内凹角 `(0, 0)` | `(0, 0)` | 四正交全 `T`，唯右上 `(1, 1)` 为空 $\to$ `rules[4] (Identity)` | 中心 `(164, 86)` = **`#FF8000`（纯橙）** | 验证内凹角排在实心中心前精准拦截单对角缺口 |
| 上直边 `(-1, 1)` | `(-1, 0)` | `N` 空、`W,E,S` 全 `T` $\to$ `rules[3] (Identity)` | 中心 `(156, 78)` = `#00FFFF`；顶缘 `(156, 74)` = **`#FFFF00`（亮黄）** | 验证正向直边命中及视觉行主序未发生上下翻转 |
| 右直边 `(1, -1)` | `(0, -1)` | `E` 空、`N,S,W` 全 `T` $\to$ `rules[3] (Rotate90CW)` | 中心 `(172, 94)` = `#00FFFF`；右缘 `(175, 94)` = **`#FFFF00`（亮黄）** | 验证顺时针 `90°` 正交角点置换将顶黄边精确转至右缘且零渗色 |
| 左上外凸角 `(-2, 1)` | `(-1, 0)` | `N,W` 空、`E,S` 为 `T` $\to$ `rules[2] (Identity)` | 中心 `(148, 78)` = **`#0000FF`（纯蓝）** | 验证外凸角基准匹配 |
| 同分探针单格 `(5, 0)` | `(0, 0)` | 四正交全空，同时满足 `rules[0]` 与 `rules[1]` $\to$ `rules[0]` 短路胜出 | 中心 `(204, 86)` = **`#FF0000`（纯红）**（调序后变为 `#00FF00`） | 验证 First-Match 优先级决胜与 `RuleShadowWarn_1` 调序翻转 |
| 单格走廊 `(8, 0)` | `(0, 0)` | 仅 `N(8,1), S(8,-1)` 为 `T` $\to$ 全部规则未中，回退 `Default` | 中心 `(228, 86)` = **`#FFFFFF`（纯白）** | 验证无匹配确定性回退 `default_sprite_slice_id = 1` |
| 静态混排 `(11, 0)` | `(0, 0)` | `StaticGold.tile.ron`（`slice_id = 1` × 金黄乘色） | 中心 `(252, 86)` = **`#FFD900`（金黄）** | 验证静态 `Tile` 与 `RuleTile` 同层混排及对 `RuleTile` 视为 `NotThis` |

### 5.2 无窗口离屏与原生桌面实测证据边界

> [!IMPORTANT]
> 所有验证输出、截图与日志统一写入 `tmp/docs-artifacts/testing-batches/tilemap-rule-tile/`（复现脚本以 [tilemap-rule-tile.md §4.2](tilemap-rule-tile.md#42-editor-无窗口自动验收--nographics---verify-rule-tile与-player-复现命令) 为准），严禁向 `docs/` 提交截图或临时 JSON。抽检本地截图前必须确认文件 `<= 250 KB` 且长边 `<= 1024 px`。

- **无窗口离屏可证明范围（`--nographics --verify-rule-tile` + `me-cli cook` + `me-player`）**：完整覆盖三路创建与防重名校验、Tile Palette 混排检索、`RuleTileInspector` 九宫格七谓词读写、优先级调序与遮蔽提示、双轨撤销与 `.mscene.ron` 零派生落盘、跨四块接缝虚拟预览／补格／擦除与块 `revision` 刷新、正交旋转边缘像素、图集烘焙前后像素逐点一致、缺页回退、单规则缺切片洋红隔离、Player 非零启动拦截及 `1600×900 / 1024×720 / 880×640`（`200 px` 窄栏）几何无裁切。
- **独立 Windows 桌面会话待测边界（记入 `docs/testing-batches.md`）**：物理鼠标跨窗拖拽捕获／释放、`Match Group` 与 `RuleTileCreateName` 在真实系统中文 IME（TSF / IMM32）下的候选窗跟随、多显示器混合 DPI（`100% ↔ 150% / 200%`）下 `26 × 26 px` 九宫格物理点击手感及其他图形后端窗口化呈现。

### 5.3 实现后界面审核逐项走查清单（`RT-01 ~ RT-12`）

| 编号 | 走查维度 | 通过判据 |
| --- | --- | --- |
| `RT-01` | 架构门禁、冒泡与邻域映射 | `python scripts/check-arch.py` 退出码 `0`（新增模块单文件 `<= 600` 行）；所有新增九宫格／卡片／混排子标签含 `"::"` 点击零死区；细线与微标显式 `corner_radius: 0.0`；视觉九宫格 `[NW..SE]` 与 `me_ecs` 底左偏移映射零上下反转。 |
| `RT-02` | 三处创建入口与侧车配对 | `Assets > Create > 2D > Rule Tile`、Project Sprite 右键与 Sprite Editor 子图入口均可创建成对 `<Name>.ruletile.ron` + `.meta`（`importer: RuleTile`）；缺默认源图或重名时留驻弹窗报错且不破坏原文件。 |
| `RT-03` | Tile Palette 同盘混排与联动 | `TilePalette` 同时展示静态 `Tile` 与带 `"R"` 角标的 `RuleTile`，支持搜索、`Ping` 与 `[Edit Rules]`；点击 `[Edit Rules]` 打开 `RuleTileInspector` 时原 `Target Layer` 保持不丢。 |
| `RT-04` | 九宫格七谓词与对称输出配置 | `RuleCell_<i>_<0..7>` 左键顺畅循环 `DontCare / This / NotThis / Empty`，右键／`[Cond ▾]` 可设 `AnyNonEmpty / Specific / MatchGroup`；中心格与下拉同步切换 5 种 `RuleSymmetry`；`apply_symmetry_to_output` 与 `collision_override` 读写准确。 |
| `RT-05` | 优先级调序与遮蔽冲突提示 | `Wall.ruletile.ron` 中同条件的 `rules[1]` 自动显示 `RuleShadowWarn_1` 与 `[Move Above #0]`；调换 `rules[0]` 与 `rules[1]` 并 `Apply` 后，夹具 `(5, 0)` 像素当帧从 `#FF0000` 翻转为 `#00FF00`（原 `rule.id` 保持不变）。 |
| `RT-06` | 双轨撤销隔离与持久化纯洁性 | 检视 `RuleTileInspector` 时 `Ctrl+Z / Ctrl+Y` 精确回退／重做规则变更并刷新 `(5, 0)` 回 `#FF0000`，不消耗场景 `TransactionLog` 且不改 `scene_dirty`；保存场景后校验 `.mscene.ron` 仅存逻辑 `AssetGuid`，**零派生 `slice_id` 或旋转角落盘**。 |
| `RT-07` | 跨块 $3\times 3$ 虚拟笔刷预览 | 在 `Main.mscene.ron` 悬停或拖拽经过缺口 `(1, 1)` 未松手时，`(1, 1)` 以 `0.55` 半透明预览右上蓝外凸角，且左下邻居 `(0, 0)` 实时预览变为绿色中心；按 `Esc` 取消笔划后恢复橙色内凹角且 `0` 块重上传。 |
| `RT-08` | 跨块补格、擦除与单笔 `Undo/Redo` | 在 `(1, 1)` 落笔补格后 `(0, 0)` 变 `#00FF00`、`(1, 1)` 变 `#0000FF`；擦除负块 `(-1, 0)` 后相邻正块 `(0, 0)` 同帧跨块刷新为左直边（左缘 `#FFFF00`）；单步 `Undo / Redo` 完整恢复跨接缝双块画面与块 `revision`。 |
| `RT-09` | 正交旋转无渗色与图集透明重烘焙 | 上直边 `(-1, 1)` 顶缘 `(156, 74)` 与右直边 `(1, -1)` 右缘 `(175, 94)` 均为精确 `#FFFF00`；执行 `me-cli cook` 烘焙 `RuleAtlas` 前后，Editor 与 Player 全部 8 组特征测点 RGBA 逐点 `100%` 一致，`.ruletile.ron` 零改动。 |
| `RT-10` | 图集缺页回退与单规则缺切片洋红隔离 | 删除图集 `.mcook` 页时双端无损回退源图采样并提示 `Source Sprite fallback`；删除 `slice_id = 4` 时 Editor 仅将命中该规则的 `(0, 0)` 渲染为 `#FF00FF`（不静默回退 `default_sprite`，其余规则格正常），`RuleCard_4` 标红定位，`me-player` 启动非零退出且不生成 PNG。 |
| `RT-11` | `200 px` 极窄栏响应式布局 | 在 `1600×900`、`1024×720`、`880×640` 及 `200 px` 宽 `Inspector` / `Tile Palette` 下，`RuleCard_<i>` 自动转为上下堆叠，九宫格保持 `26 × 26 px` 可点尺寸，告警折行无横向溢出或遮挡。 |
| `RT-12` | `Play / Stop` 隔离与静态 Tilemap 回归 | Play 期间禁用 `RuleTile` 资产写盘与 Scene 画笔，Stop 后场景与撤销栈 `100%` 还原；重跑既有 `assets/tilemap-grid/` 静态瓦片验收 `TP-01 ~ TP-12` 与 `PL-01 ~ PL-07` 零退化。 |
