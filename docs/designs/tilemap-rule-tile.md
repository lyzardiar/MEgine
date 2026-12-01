# 矩形 Tilemap 的 RuleTile 自动拼接规格

- **任务编号**：`task_43b37593`
- **所属分期**：[unity-capability-roadmap.md](unity-capability-roadmap.md) Phase 2C（可编辑规则瓦片资产、八邻域确定性拼接与跨块缓存联动）
- **实现基线**：`rewrite/v2`（含 `SpriteAssetIndex`、`SpriteAtlas` 烘焙管线及矩形 `Grid2D / Tilemap` 规格基线）
- **前置规格**：[tilemap-grid-and-rendering.md](tilemap-grid-and-rendering.md) · [tile-palette-scene-brush-ue.md](tile-palette-scene-brush-ue.md) · [sprite-atlas-pixel-perfect.md](sprite-atlas-pixel-perfect.md) · [testing-batches.md](../testing-batches.md)

---

## 1. 范围、模块切分与持久化隔离契约

### 1.1 范围与模块职责

本规格沿用 [tilemap-grid-and-rendering.md](tilemap-grid-and-rendering.md) 第 5 节预留的只读八邻域查询入口 `tile_at(layer, cell)` 与运行时派生采样模型，定义矩形 `Grid2D` 下的 **`RuleTile`（`*.ruletile.ron`）作者资产格式**、8 方位邻域条件、对称旋转／镜像展开、有序同分决胜、默认回退、跨 `16×16` 块失效传播、图集重烘焙透明切换及双端验收夹具。六边形／等距规则扩展与序列帧动画规则瓦片不在本规格范围。

| Crate | 模块职责与 `scripts/check-arch.py` 合规边界 |
| --- | --- |
| `me-asset` / `me-cli` | 在 `meta.rs` 增补 `ImporterKind::RuleTile`；新增单文件 `<= 600` 行的无 ECS 模块 `rule_tile.rs`（定义 `RuleTileAsset`、`TilingRule`、`NeighborCondition`、`RuleSymmetry`、资产校验器与无状态确定性匹配纯函数）；在 `me-cli cook` 校验 `RuleTile -> Sprite / Slice` 引用完整性。 |
| `me-ecs` | 复用既有 `Tilemap` 稀疏 `16×16` 块存储与逻辑 `AssetGuid` 格数据；提供跨块只读八邻域提取辅助函数与 $3\times 3$ 邻域受影响块坐标去重计算器。 |
| `me-scene` | **零场景 Schema 破坏性变更**：`SerializedTilemap.tiles` 继续仅存储逻辑瓦片的 `(tile_guid, tile_path)`（无论目标 GUID 指向静态 `*.tile.ron` 还是 `*.ruletile.ron`），`PatchTileCells` 画笔撤销事务原样复用。 |
| `me-render` / `me-physics` | 块网格构建时调用 `RuleTile` 匹配器获取派生 `(SpriteKey, QuadTransform2D, TileCollision)`：渲染层按正交变换旋转／翻转 `OrderedQuad` 基向量并复用 `SpriteAssets::resolve` 图集／源图采样；物理层将派生 `TileCollision` 送入 `TilemapCollider2D` 合并几何生成器。 |
| `me-editor` / `me-player` | 新增 `Assets > Create > 2D > Rule Tile` 与 RuleTile Inspector 规则矩阵编辑器；Tile Palette 同时展示静态 `Tile` 与 `RuleTile`（缩略图取 `default_sprite`）；提供 `--nographics --verify-rule-tile <输出目录>` 与 `me-player` 启动严格预检及离屏抓图。 |

### 1.2 作者逻辑瓦片与运行时派生结果的持久化隔离铁律

1. **场景存档只存逻辑身份**：`.mscene.ron` 与 `.mscene.bin` 的 `SerializedTilemap` **严禁落盘任何运行时匹配出的规则索引、派生 `slice_id`、对称旋转角或派生碰撞标记**。格数据仅记录作者刷入的逻辑 `RuleTile` `AssetGuid`。
2. **纯函数无状态派生**：任意占用格 `(x, y)` 的实际渲染子图、正交朝向与碰撞属性完全由当前本层 `tile_at(layer, x + dx, y + dy)`（$dx, dy \in \{-1, 0, 1\}$）与内存中已加载的 `RuleTileAsset` 实时唯一决定，保证修改规则资产、移动文件或重烘焙图集后无需改写任何场景存档即可全图即时生效。

---

## 2. `RuleTile` 资产字段、邻域条件与确定性匹配算法

### 2.1 `*.ruletile.ron` 资产结构与校验约束

作者文件位于项目 `assets/` 目录下，后缀固定为 `*.ruletile.ron`，必须配对同名 `.meta` 侧车文件（`importer: RuleTile`，侧车 `AssetGuid` 即为该规则瓦片的唯一全局身份）：

| 字段 | 类型 | 缺省值 | 约束与非法值处理 |
| --- | --- | --- | --- |
| `version` | `u32` | `1` | 固定为 `1`；未知版本号拒绝解析并报告 `UnsupportedRuleTileVersion`。 |
| `default_sprite_guid` | `AssetGuid` | 必填 | 无任何启用规则匹配时的默认回退源图 GUID（同时作为 Tile Palette 图标来源）。 |
| `default_sprite_path` | `String` | `""` | 项目内规范化相对路径提示（`assets/...`），仅作 GUID 搬迁提示与诊断定位。 |
| `default_sprite_slice_id` | `u32` | `0` | 默认回退子图 ID（`0` 为整图，非 `0` 为 `SpriteSlice.id`）。 |
| `tint` | `[f32; 4]` | `[1.0, 1.0, 1.0, 1.0]` | 线性 RGBA 乘色（每分量有限且位于 `[0.0, 1.0]`），与 `Tilemap.color` 相乘。 |
| `default_collision` | `TileCollision` | `None` | `None` \| `SolidCell`；未声明规则级覆盖时继承该默认碰撞语义。 |
| `match_group` | `String` | `""` | 可选友元连通组名（去除首尾空白后长度 `<= 64`），供跨不同瓦片资产的 `MatchGroup` 条件共享接缝（静态 `*.tile.ron` 默认视为空组 `""`）。 |
| `rules` | `Vec<TilingRule>` | `[]` | 有序规则列表，长度上限 `128` 条；为空时所有格恒输出默认精灵与默认碰撞。 |

**单条规则 `TilingRule` 字段定义**：

| 字段 | 类型 | 缺省值 | 语义与校验规则 |
| --- | --- | --- | --- |
| `id` | `u32` | 单调递增非零整数 | 资产内唯一稳定规则 ID（新建从 `next_rule_id` 分配，调序保留原 `id` 供诊断定位）。 |
| `enabled` | `bool` | `true` | 为 `false` 时求值器直接跳过该条规则（保留配置供编辑器开关调试）。 |
| `neighbors` | `[NeighborCondition; 8]` | `[DontCare; 8]` | 固定按九宫格行主序排列：**`[0:NW(-1,+1), 1:N(0,+1), 2:NE(+1,+1), 3:W(-1,0), 4:E(+1,0), 5:SW(-1,-1), 6:S(0,-1), 7:SE(+1,-1)]`**（网格局部 `+X` 向右、`+Y` 向上）。 |
| `symmetry` | `RuleSymmetry` | `Fixed` | `Fixed` \| `Rotate90` \| `MirrorX` \| `MirrorY` \| `MirrorXY`。决定是否自动生成旋转／镜像候选姿态。 |
| `sprite_guid` | `Option<AssetGuid>` | `None` | 为 `None` 时**自动继承外层 `default_sprite_guid` 与 `default_sprite_path`**（同一张 Tile Sheet 内仅需填写不同 `sprite_slice_id`）；`Some(guid)` 时引用另一张源图。 |
| `sprite_path` | `String` | `""` | `sprite_guid` 为 `Some` 时的项目内相对路径提示。 |
| `sprite_slice_id` | `u32` | `0` | 命中该规则时输出的稳定子图 ID。 |
| `apply_symmetry_to_output` | `bool` | `true` | 为 `true`（默认）时，对称展开命中的旋转角／镜像轴同步作用于输出瓦片 Quad；为 `false` 时仅对称匹配邻域但保持原正向绘制子图（适用于带固定顶光阴影方向的立面贴图）。 |
| `collision_override` | `Option<TileCollision>` | `None` | `Some(c)` 时覆盖 `default_collision`（如悬崖装饰边缘设为 `Some(None)` 不挡路），`None` 时继承 `default_collision`。 |

```ron
(
    version: 1,
    default_sprite_guid: ((154, 174, 13, 111, 13, 19, 72, 125, 159, 116, 13, 153, 196, 55, 1, 1)),
    default_sprite_path: "assets/tilemap-rule-tile/Textures/RuleSwatches.png",
    default_sprite_slice_id: 1,
    tint: (1.0, 1.0, 1.0, 1.0),
    default_collision: SolidCell,
    match_group: "StoneWall",
    next_rule_id: 4,
    rules: [
        (
            id: 1,
            enabled: true,
            // 内凹角：四正交全 This，右上对角 NE 为 NotThis，开启 Rotate90 一条规则覆盖全部 4 个内凹角
            neighbors: (DontCare, This, NotThis, This, This, DontCare, This, DontCare),
            symmetry: Rotate90,
            sprite_guid: None,
            sprite_path: "",
            sprite_slice_id: 4,
            apply_symmetry_to_output: true,
            collision_override: None,
        ),
    ],
)
```

### 2.2 八邻域条件谓词（`NeighborCondition`）

对目标格 $C = (x, y)$（自身逻辑瓦片 GUID 为 $G_{\text{self}}$，自身连通组为 $M_{\text{self}}$）的任一邻居方位 $k \in \{0..7\}$，设邻格坐标 $C_k = (x + dx_k, y + dy_k)$：若 $C_k$ 超出合法格坐标范围 `[-1048576, 1048575]` 或本层该格无占用，记邻格状态为 `Empty`；否则记邻格占用的逻辑瓦片 GUID 为 $G_k$（若 $G_k$ 对应已加载的 `RuleTileAsset` 则读取其 `match_group` 为 $M_k$，静态 `TileAsset` 或缺失未加载资产的 $M_k = \text{""}$）：

| 条件枚举 | 简记符 | 精确布尔真值判定规则 |
| --- | --- | --- |
| `DontCare` | `*` | **恒为 `true`**（不检查该方位）。 |
| `This` | `T` | 邻格非空 **且** $G_k == G_{\text{self}}$。 |
| `NotThis` | `!T` | 邻格为 `Empty` **或** $G_k \ne G_{\text{self}}$（地图边界外、空格与异种瓦片均视为非自身，保证边界处正常封边）。 |
| `Empty` | `0` | 邻格严格为 `Empty`（任何异种非空瓦片均返回 `false`）。 |
| `AnyNonEmpty` | `+` | 邻格存在任意瓦片引用（含静态 `Tile`、任意 `RuleTile` 及资产文件缺失但格槽仍保留占用的故障格）。 |
| `Specific { guid, path }` | `S(G)` | 邻格非空 **且** $G_k == \text{guid}$。 |
| `MatchGroup(group_name)` | `M(g)` | 邻格非空、$\text{group\_name}$ 非空，**且** ($G_k == G_{\text{self}} \lor M_k == \text{group\_name}$)。 |

### 2.3 对称展开、优先级短路与同分决胜契约

1. **正交对称群精确索引置换（`QuadTransform2D`）**：
   设作者填写的规则条件对局部偏移 $(dx, dy) \in \{-1, 0, 1\}^2 \setminus \{(0,0)\}$ 规定了条件 $R(dx, dy)$。对候选正交变换 $\tau \in \text{transforms}(\text{symmetry})$，将每个局部方位 $(dx, dy)$ 经 $\tau$ 映射至世界网格偏移 $(dx', dy') = \tau(dx, dy)$（其中顺时针旋转 `Rotate90CW` 将上 `(0,+1)` 映为右 `(+1,0)`、右 `(+1,0)` 映为下 `(0,-1)`，即 $(dx', dy') = (+dy, -dx)$；`Rotate180` 为 $(-dx, -dy)$；`Rotate270CW` 为 $(-dy, +dx)$；`FlipX` 为 $(-dx, +dy)$；`FlipY` 为 $(+dx, -dy)$；`FlipXY` 同 `Rotate180` 对角镜像 `(-dx, -dy)`）。当全部 8 个方位在变换后坐标 $(x + dx', y + dy')$ 处均满足 $R(dx, dy)$ 时，判定 $(r, \tau)$ 匹配成功！
2. **两级严格全序同分决胜规则（100% 确定性）**：
   - **第 1 级（规则数组顺序优先 · First-Match Wins）**：严格按 `rules` 数组下标 `i = 0, 1, ..., len - 1` 顺序求值；一旦某条 `enabled == true` 的规则命中，**立即短路返回该规则结果**，后续规则即使同时满足（甚至约束条件更多）也不再评估。Inspector 提供规则上下移动（`Move Up / Move Down`）单事务调整优先级。
   - **第 2 级（同规则内部对称变换固定枚举序）**：同一条规则的候选变换严格按固定次序测试并取**首个命中姿态**：
     - `Fixed`：`[Identity]`；
     - `Rotate90`：**`[Identity (0°), Rotate90CW (90°), Rotate180 (180°), Rotate270CW (270°)]`**；
     - `MirrorX`：`[Identity, FlipX]`；
     - `MirrorY`：`[Identity, FlipY]`；
     - `MirrorXY`：`[Identity, FlipX, FlipY, FlipXY]`。
3. **默认回退规则（Default Fallback）**：
   当 `rules` 为空或全部启用规则均未匹配当前八邻域时，确定性输出 `(SpriteKey { guid: default_sprite_guid, slice_id: default_sprite_slice_id }, QuadTransform2D::Identity, default_collision)`。

### 2.4 典型地形拼接匹配真值表（覆盖凹角、直边、凸角、中心与同分决胜）

以下真值表展示了标准单张规则集（按 `R0 -> R1 -> R2 -> R3 -> R4 -> Default` 排列）对不同邻域拓扑的唯一决策结果（表中 `T = This, !T = NotThis, * = DontCare`）：

| 规则顺序与名称 | 原始 8 邻域模板 `[NW, N, NE, W, E, SW, S, SE]` | `symmetry` | 测试输入邻域实例（非空 `T` 方位集合） | 命中规则与选中变换 $\tau$ | 输出子图与朝向说明 |
| --- | --- | --- | --- | --- | --- |
| **`R0` 同分高优探针**<br/>（孤立格规则 A） | `[*, !T, *, !T, !T, *, !T, *]` | `Fixed` | 周围 8 格全空 `∅`（同时满足 `R0` 与紧随其后的同条件备份规则 `R0_Tie`） | **命中 `R0`（`Identity`）** | 因下标 `0 < 1` 短路决胜，稳定输出 `R0` 切片（调换顺序则稳定输出 `R0_Tie`）。 |
| **`R1` 外凸角**<br/>（左上凸角基准） | `[*, !T, *, !T, T, *, T, *]` | `Rotate90` | 仅左邻 `W=T`、上邻 `N=T`（即实心块**右下角**格，右与下为空：`E=!T, S=!T`） | **命中 `R1`（`Rotate180`）** | `0°` 要求 `N=!T,W=!T` 不符；转 `180°` 后要求 `S=!T,E=!T,W=T,N=T` 精确命中，左上角贴图旋转 `180°` 成为右下外凸角！ |
| **`R2` 直边**<br/>（上直边基准） | `[*, !T, *, T, T, *, T, *]` | `Rotate90` | 上邻 `N=T`、下邻 `S=T`、右邻 `E=T`，左邻为空 `W=!T`（实心块**左直边**） | **命中 `R2`（`Rotate270CW`）** | 上直边顺时针转 `270°`（逆时针 `90°`）朝向 `-X` 左侧，边缘高亮条精确贴在格左缘！ |
| **`R3` 内凹角**<br/>（右上缺口基准） | `[*, T, !T, T, T, *, T, *]` | `Rotate90` | L 型拐点：四正交 **`N,E,S,W` 全为 `T`**，且 `NW=T, SW=T, SE=T`，唯独右上对角 **`NE` 为空** | **命中 `R3`（`Identity`）** | 四正交全满但 `NE=!T` 被 `R3` 精准拦截（排在 `R4` 之前不会被无视对角线的中心块吞没）！若左下 `SW` 缺口则命中 `R3 (Rotate180)`。 |
| **`R4` 内部实心中心** | `[T, T, T, T, T, T, T, T]` | `Rotate90` | 8 个邻居全部为 `T`（`0°, 90°, 180°, 270°` 四姿态同分满足） | **命中 `R4`（`Identity`）** | 第 2 级同分决胜固定取首个枚举姿态 `Identity (0°)`，输出无旋转内部中心切片。 |
| **`Default` 回退** | —（无规则命中，如单格宽走廊 `N=T, S=T, W=!T, E=!T`） | — | 仅上下连通 `{N, S}`，不满足 `R0..R4` | **回退 `Default`** | 输出 `default_sprite_slice_id`、`Identity` 与 `default_collision`。 |

---

## 3. 跨块缓存失效、正交 UV 变换与图集重烘焙回退契约

### 3.1 $3\times 3$ 跨 `16×16` 块精准失效传播

1. **格编辑失效范围公式**：
   当画笔（`Paint / Erase`）、`PatchTileCells` 事务提交、`Undo` 或 `Redo` 修改了某层格集合 $\Delta \mathcal{G}$ 时，定义逻辑展开邻域格集：
   $$\mathcal{N}(\Delta \mathcal{G}) = \bigl\{ (x + dx,\; y + dy) \;\big|\; (x, y) \in \Delta \mathcal{G},\; dx, dy \in \{-1, 0, 1\},\; -1048576 \le x + dx, y + dy \le 1048575 \bigr\}$$
   对 $\mathcal{N}(\Delta \mathcal{G})$ 中所有**当前存在非空瓦片占用的格**（以及 $\Delta \mathcal{G}$ 本身刚被擦除变空的原格）求欧氏块坐标 `(gx.div_euclid(16), gy.div_euclid(16))` 并去重得到脏块集合 $\mathcal{B}_{\text{dirty}}$：
   - 改动块内中心格（`lx, ly ∈ 1..=14`）仅重算当前 **1 个块**；
   - 改动块边界格（如 `x = -1` 与 `x = 0` 接缝处）自动同时重算左右相邻 **2 个块**；
   - 改动块角点格（如 `(-1, -1)`）自动同时重算四个象限相邻 **4 个块**，彻底根除跨块接缝一边变色、另一边残留旧拼接子图的断缝缺陷。
2. **规则资产热修改失效范围**：
   在编辑器修改并保存某 `*.ruletile.ron`（GUID 为 $G$）时，遍历当前场景各 `Tilemap` 层：凡块内包含 $G$（或当 `match_group` 变更时包含同组瓦片）的非空块及其接触邻块递增块 `revision`，触发渲染块缓存与 `ComputedTileColliderChunks2D` 同步重建。

### 3.2 正交顶点基向量旋转／镜像与图集重烘焙零改动切换

1. **顶点基向量正交变换（保持图集半纹素钳制 100% 精确）**：
   设格 `(x, y)` 在网格局部空间未旋转原始中心为 $c$、右半轴向量为 $\mathbf{u} = (\frac{s_x}{2}, 0, 0)$、上半轴向量为 $\mathbf{v} = (0, \frac{s_y}{2}, 0)$。当 `apply_symmetry_to_output == true` 时，**不篡改片元着色器的 `uv_rect` 或 `uv_clamp`**，而是直接对提交给 `OrderedQuad::world_sprite` 的半轴对 $(\mathbf{u}', \mathbf{v}')$ 施加正交刚体／镜像置换：
   - `Identity`：$(\mathbf{u}', \mathbf{v}') = (+\mathbf{u}, +\mathbf{v})$；
   - `Rotate90CW`（图像顶边转至格右边）：$(\mathbf{u}', \mathbf{v}') = (-\mathbf{v}, +\mathbf{u})$（注：局部上向量 $+\mathbf{v}$ 对应图像顶边，欲使原图像顶边朝向世界 $+\mathbf{u}$ 右侧且原图像右边 $+\mathbf{u}$ 朝向世界 $-\mathbf{v}$ 下侧，新右轴取 $+\mathbf{v}_{\text{mapped}} \to$ 验证角点：原左上角 $c - \mathbf{u} + \mathbf{v}$ 顺时针转 $90^\circ$ 应落在右上角 $c + \mathbf{u} + \mathbf{v}$，代入 $c - \mathbf{u}' + \mathbf{v}' = c + \mathbf{u} + \mathbf{v}$ 解得 **$\mathbf{u}' = -\mathbf{v}_{\text{len}}, \dots$** —— 更严谨地，在等宽高或不等宽高格 `[sx, sy]` 内先在归一化半轴 $(\hat{i}, \hat{j}) \in [-1, 1]^2$ 完成正交置换再乘 $(\frac{s_x}{2}, \frac{s_y}{2})$：即 `Rotate90CW` 将归一化纹理四角 `TL, TR, BR, BL` 依次赋给格物理角点 `TR, BR, BL, TL`，对应 `origin = TR`, `axis_x_edge = BR - TR = (0, -sy, 0)`, `axis_y_edge = TL - TR = (-sx, 0, 0)`）！
   - 这一几何角点置换使 `OrderedQuad` 原有的 `with_uv_clamp` 半纹素内缩与 `with_nearest_texels` 像素中心插值在任何旋转／翻转下均零渗色、零偏移。
2. **图集打包、重烘焙与异常回退矩阵**：
   - **图集透明重映射**：`RuleTile` 引用的所有 `(sprite_guid, slice_id)` 经既有 `SpriteAssets::resolve` 解析。执行 `me-cli cook` 重烘焙图集、调整 `padding_px` 或跨页迁移子图后，仅递增关联块缓存的图集绑定代际，`*.ruletile.ron` 与场景存档零改动，源图模式与图集模式像素输出逐点一致。
   - **分级故障处理契约**：

| 异常情形 | Editor 表现与诊断 | 独立 `me-player` 表现 |
| --- | --- | --- |
| **`*.ruletile.ron` 或其 `.meta` 丢失／GUID 冲突／RON 损坏** | 保留格内的作者 `tile_guid`（擦除与撤销可用），该格渲染为占满整格的**洋红 `#FF00FF` 占位块**，物理碰撞视为空；Console 按资产 GUID 去重报告 `1` 次错误。 | 启动预检覆盖场景全部占用引用（含隐藏层与屏外块），向 `stderr` 输出缺失 `RuleTile` GUID、路径与首个格坐标并返回**非零退出码**。 |
| **`RuleTile` 完好，但 `default_sprite` 或某条 `enabled` 规则引用的源图／`slice_id` 缺失** | 若当前格实际匹配到了该损坏规则（或回退到了损坏的默认切片），**必须将该格渲染为洋红 `#FF00FF` 占位块**（严禁在子图丢失时静默回退 `default_sprite` 掩盖断链！），精确报错 `(rule_tile_guid, rule_id, sprite_guid, slice_id)`。 | 启动预检校验被引用 `RuleTile` 内 `default_sprite` 及全部 `enabled == true` 规则的 `SpriteKey`，任一失效立即返回**非零退出码**。 |
| **图集页 `.mcook` 缺失／过期，但原始 `Sprite` PNG 与切片完好** | 自动无缝回退至原始源图对应切片采样，报告 `1` 次图集页回退提示，画面颜色与朝向完全正常。 | 无缝回退源图采样，正常渲染出图并返回退出码 `0`。 |

---

## 4. 原创验收夹具与双端后台可复现验收

### 4.1 原创固定验收夹具（`assets/tilemap-rule-tile/`）

沿用 [tilemap-grid-and-rendering.md](tilemap-grid-and-rendering.md) 第 6.1 节的精确整数像素相机标定：`Grid2D { layout: Rectangular, cell_size: (1.0, 1.0) }` 单位变换，正交相机位于 `(0, 0, 10)` 朝 `-Z`（`orthographic_size = 11.25`，纯黑清屏 `#000000`），离屏分辨率 **`320 × 180`**，每格精确为 **`8 × 8` 像素**，格 `(x, y)` 的屏幕像素中心恒为 **`(164 + 8*x, 86 - 8*y)`**（覆盖像素半开框 `[160 + 8*x, 168 + 8*x) × [82 - 8*y, 90 - 8*y)`）！

1. **纹理切片资产 `Textures/RuleSwatches.png`（`48 × 8`，`Nearest`，`Multiple` 模式共 6 个 `8 × 8` 不透明子图，避开引擎故障洋红色 `#FF00FF`）**：
   - `slice_id = 1`（`Default_Isolated`）：全纯白 `#FFFFFF`；
   - `slice_id = 2`（`Top_Edge` 直边带方向标）：底色纯青 `#00FFFF`，但**顶部 2 行像素（局部 `py ∈ [0, 1]`）涂亮黄 `#FFFF00`**（旋转 `90° CW` 后右侧 2 列变为 `#FFFF00`，同时验证规则命中与旋转方向！）；
   - `slice_id = 3`（`Outer_Corner` 左上外凸角）：纯蓝 `#0000FF`；
   - `slice_id = 4`（`Inner_Concave` 右上缺口内凹角）：**纯橙 `#FF8000`**；
   - `slice_id = 5`（`Center_Full` 八邻全满中心块）：纯绿 `#00FF00`；
   - `slice_id = 6`（`Tie_Winner` 孤立格高优决胜探针）：纯红 `#FF0000`；
   - 另配静态瓦片 `Tiles/StaticGold.tile.ron`（引用 `slice_id = 1` 乘 `tint = (1.0, 0.85, 0.0, 1.0)` 呈金黄 `#FFD900`）与可烘焙图集 `RuleAtlas.spriteatlas.ron`。
2. **规则资产 `Tiles/Wall.ruletile.ron`（共 6 条启用规则，按 `0..5` 排列）**：
   - `rules[0]`（同分高优孤立格）：四正交 `!T`（对角 `*`），`Fixed` $\to$ 输出 `slice_id = 6`（红 `#FF0000`）；
   - `rules[1]`（同分低优备份孤立格）：条件与 `rules[0]` **完全相同**，`Fixed` $\to$ 输出 `slice_id = 5`（绿 `#00FF00`，验证同分必选 `rules[0]`！）；
   - `rules[2]`（外凸角）：`N=!T, W=!T, E=T, S=T`（对角 `*`），`Rotate90` $\to$ 输出 `slice_id = 3`（蓝 `#0000FF`）；
   - `rules[3]`（直边）：`N=!T, W=T, E=T, S=T`（对角 `*`），`Rotate90` $\to$ 输出 `slice_id = 2`（青底带亮黄外缘边）；
   - `rules[4]`（内凹角）：`N=T, W=T, E=T, S=T, NE=!T`（其余三对角 `*`），`Rotate90` $\to$ 输出 `slice_id = 4`（橙 `#FF8000`）；
   - `rules[5]`（内部实心中心）：8 邻域全 `T`，`Rotate90` $\to$ 输出 `slice_id = 5`（绿 `#00FF00`）；
   - `default_sprite_slice_id = 1`（白 `#FFFFFF`，如单格宽长条或对角双缺口命中默认回退）。
3. **主场景 `Scenes/Main.mscene.ron` 跨四块接缝 L 型布局**：
   - **区域 A（跨块接缝 L 型阶梯块，横跨块 `(-1,-1)`、`(-1,0)`、`(0,-1)`、`(0,0)`）**：在 `[-2..=1] × [-2..=1]` 16 格中填入除右上角 `(1, 1)` 外的 **15 格 `Wall.ruletile.ron`**（即挖空右上单格 `(1, 1)` 形成 L 型缺口）：
     - `(-1, -1)` 的 8 邻域在 `[-2..=0] × [-2..=0]` 全满 $\implies$ **跨 4 个块查询命中 `rules[5]` 中心纯绿 `#00FF00`**（像素中心 `(156, 94)`）；
     - **`(0, 0)` 的四正交 `(-1,0), (1,0), (0,-1), (0,1)` 全部非空，唯独右上 `(1, 1)` 为空** $\implies$ **精准命中 `rules[4]` 内凹角纯橙 `#FF8000`**（像素中心 `(164, 86)`）！
     - `(-1, 1)` 为上直边（`N=( -1, 2 )` 为空，`W,E,S` 全满）$\implies$ **命中 `rules[3] (Identity)`**：中心 `(156, 78)` 为纯青 `#00FFFF`，顶边像素 `(156, 74)` 为亮黄 `#FFFF00`！
     - `(1, -1)` 为右直边（`E=( 2, -1 )` 为空，`N,S,W` 全满）$\implies$ **命中 `rules[3] (Rotate90CW)`**：中心 `(172, 94)` 为纯青 `#00FFFF`，**右缘像素 `(175, 94)` 因顺时针旋转 `90°` 变为亮黄 `#FFFF00`**！
     - `(-2, 1)` 为左上外凸角 $\implies$ **命中 `rules[2] (Identity)` 纯蓝 `#0000FF`**（像素中心 `(148, 78)`）！
   - **区域 B（同分决胜单格 `(5, 0)`）**：单独放置 1 格 `Wall.ruletile.ron`，命中 `rules[0]` 呈纯红 `#FF0000`（像素中心 `(204, 86)`）。
   - **区域 C（单格宽走廊默认回退 `(8, -1), (8, 0), (8, 1)`）**：中间格 `(8, 0)` 仅 `N, S` 为 `T`，回退 `Default` 呈纯白 `#FFFFFF`（像素中心 `(228, 86)`）。
   - **区域 D（旧静态瓦片混排 `(11, 0)`）**：放置 `StaticGold.tile.ron`，呈 `#FFD900`（像素中心 `(252, 86)`），同时验证对相邻 `RuleTile` 视为 `NotThis` 正常封边。

### 4.2 Editor 无窗口自动验收（`--nographics --verify-rule-tile`）与 Player 复现命令

验证器按序执行以下 6 项断言（全部通过退出 `0`）：

1. **初态匹配与方向旋转像素核验**：打开 `Main.mscene.ron`，逐点核对 4.1 节全部特征像素：中心绿 `(156, 94) == #00FF00`、内凹角橙 `(164, 86) == #FF8000`、上直边青 `(156, 78) == #00FFFF` 且顶缘 `(156, 74) == #FFFF00`、右直边青 `(172, 94) == #00FFFF` 且右缘 `(175, 94) == #FFFF00`、外凸角蓝 `(148, 78) == #0000FF`、同分胜出红 `(204, 86) == #FF0000`、默认回退白 `(228, 86) == #FFFFFF`、静态瓦片 `(252, 86) == #FFD900`。
2. **跨块接缝画笔补格、擦除与单事务 `Undo / Redo`**：
   - 用画笔在缺口 `(1, 1)` 补刷 1 格 `Wall.ruletile.ron`：断言 `(0, 0)` 从内凹角橙 `#FF8000` 实时变为中心绿 `#00FF00`，且 `(1, 1)` 自身变为右上外凸角蓝 `#0000FF`；
   - 再擦除跨块接缝处的 `(-1, 0)`（位于负块 `(-1, 0)`）：断言**相邻正块 `(0, 0)` 同帧跨块失效刷新**从中心绿变为左直边（左缘亮黄 `#FFFF00`）！
   - 连续执行两次 `Undo` 与 `Redo`，断言本块与跨接缝邻块的派生画面及块 `revision` 完整往返恢复。
3. **同分规则调序决胜与持久化纯洁性检查**：在 Inspector 将 `Wall.ruletile.ron` 的 `rules[0]` 与 `rules[1]` 调换顺序并保存，断言 `(5, 0)` 像素立即从 `#FF0000` 翻转为 `#00FF00`；`Undo` 恢复 `#FF0000`。保存场景并读取 `.mscene.ron` 文本，断言 `SerializedTilemap` 中**仅含 `Wall.ruletile.ron` 与 `StaticGold.tile.ron` 两条逻辑 GUID 记录，零派生 `slice_id` 落盘**。
4. **图集烘焙、缺页回退与损坏子图故障隔离**：
   - 执行 `me-cli cook` 烘焙图集前后，双端全部特征采样点 RGBA 逐点 `100%` 相等；
   - 生成 `missing-page/project`（删除图集 `.mcook` 页保留源图）：双端回退源图采样且像素不变、退出 `0`；
   - 生成 `missing-rule-slice/project`（从 `RuleSwatches.png.meta` 移除内凹角 `slice_id = 4`）：Editor 在 `(0, 0)` 精确显示故障洋红 `#FF00FF`（其余正常规则格保持原色），`me-player` 启动预检报错退出非零且不生成残损 PNG。
5. **`Play -> Stop` 与旧静态矩形 Tilemap 回归**：验证 Play／Stop 状态无污染，并调用既有 `assets/tilemap-grid/` 验证静态瓦片场景零回归。

```powershell
$proof = Join-Path 'tmp/docs-artifacts/testing-batches/tilemap-rule-tile' ([guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Force -Path $proof | Out-Null

python scripts/check-arch.py
if ($LASTEXITCODE -ne 0) { throw "check-arch.py failed ($LASTEXITCODE)" }

cargo test --locked -p me-asset -p me-ecs -p me-scene -p me-render -p me-editor -p me-player
if ($LASTEXITCODE -ne 0) { throw "unit tests failed ($LASTEXITCODE)" }

cargo build --locked --release -p me-cli -p me-editor -p me-player
if ($LASTEXITCODE -ne 0) { throw "release build failed ($LASTEXITCODE)" }

$cli = '.\target\release\me-cli.exe'
$editor = '.\target\release\me-editor.exe'
$player = '.\target\release\me-player.exe'
Get-FileHash -Algorithm SHA256 $cli, $editor, $player | Tee-Object -FilePath "$proof/hashes.txt"

& $editor --nographics --verify-rule-tile "$proof/editor" 2>&1 | Tee-Object -FilePath "$proof/editor-verify.log"
if ($LASTEXITCODE -ne 0) { throw "me-editor --verify-rule-tile failed ($LASTEXITCODE)" }

$project = "$proof/editor/project"
$scene = 'assets/tilemap-rule-tile/scenes/Main.mscene.ron'

& $player --project $project --scene $scene --width 320 --height 180 `
    --headless-capture "$proof/source-sample.png" 2>&1 | Tee-Object -FilePath "$proof/source-sample.log"
if ($LASTEXITCODE -ne 0) { throw "player source capture failed ($LASTEXITCODE)" }

& $cli cook $project 2>&1 | Tee-Object -FilePath "$proof/cook.log"
if ($LASTEXITCODE -ne 0) { throw "me-cli cook failed ($LASTEXITCODE)" }

& $player --project $project --scene $scene --width 320 --height 180 `
    --headless-capture "$proof/atlas-sample.png" 2>&1 | Tee-Object -FilePath "$proof/atlas-sample.log"
if ($LASTEXITCODE -ne 0) { throw "player atlas capture failed ($LASTEXITCODE)" }

& $player --project "$proof/editor/missing-rule-slice/project" --scene $scene --width 320 --height 180 `
    --headless-capture "$proof/expect-fail.png" 2>&1 | Tee-Object -FilePath "$proof/missing-slice.log"
if ($LASTEXITCODE -eq 0 -or (Test-Path -LiteralPath "$proof/expect-fail.png")) {
    throw "Expected player startup failure on missing RuleTile slice"
}
```
