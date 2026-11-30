# 等距与六边形 Tilemap 创建、参数检视、网格游标与跨块画笔 UE 规格

- **任务编号**：`task_e7e89cde`（前置界面 UE 设计与实现后走查基准）
- **正式系统规格**：[tilemap-grid-topologies.md](tilemap-grid-topologies.md)（`task_596c1647`，Phase 2C）
- **关联界面基线**：[tile-palette-scene-brush-ue.md](tile-palette-scene-brush-ue.md) · [tilemap-grid-and-rendering.md](tilemap-grid-and-rendering.md) · [tilemap-rule-tile-ue.md](tilemap-rule-tile-ue.md) · [physics-2d-ue.md](physics-2d-ue.md)
- **源码衔接锚点**：[inspector_tilemap.rs](../../crates/me-editor/src/inspector_tilemap.rs) · [tile_palette.rs](../../crates/me-editor/src/tile_palette.rs) · [tile_palette_ui.rs](../../crates/me-editor/src/tile_palette_ui.rs) · [tile_brush.rs](../../crates/me-editor/src/tile_brush.rs) · [tile_brush_overlay.rs](../../crates/me-editor/src/tile_brush_overlay.rs)（严守 `scripts/check-arch.py` 单文件 `<= 600` 行门禁）

---

## 1. 设计目标、模块门禁切分、创建入口与 Tile Palette 联动

### 1.1 核心交互目标与 `<= 600` 行模块切分

在已合入的矩形 `Grid2D / Tilemap` 编辑工作流（`3164882`）之上，将创建菜单、`Grid2D / Tilemap / TilemapCollider2D` Inspector、`Tile Palette` 与 `Scene 2D` 画笔无缝扩展至四种网格拓扑：**`Rectangular`**（默认）、**`Isometric`**、**`HexagonalPointyTop`**（Odd-R 奇行右移）与 **`HexagonalFlatTop`**（Odd-Q 奇列上移）。

鉴于 `crates/me-editor/src/tile_palette.rs` 当前已达 `565` 行，禁止向其继续堆叠拓扑几何或 UI 构建代码，统一按以下模块边界拆分（单文件严格 `<= 600` 行）：

| 模块路径 | 行数上限 | 核心职责边界 |
| --- | --- | --- |
| `crates/me-editor/src/inspector_tilemap.rs` | `<= 360` 行 | 扩展四拓扑 `SpawnTilemap` 创建命令、`Fold_Grid2D` 拓扑下拉与动态几何语义标签、`Apply Preset Cell Size`、空图／已有瓦片非破坏重投影提示、`InvalidGridCellSize` 诊断恢复卡及 `TilemapCollider2D` 多边形轮廓说明。 |
| `crates/me-editor/src/tile_palette_ui.rs` | `<= 460` 行 | 在 `Target Layer` 下拉渲染父 `Grid` 拓扑微章（`[Rect]` / `[Iso]` / `[Hex▲]` / `[Hex⬣]`），支持空场景 `Create Tilemap ▾` 四拓扑创建，详情区展示高立面切片像素比提示，覆盖 `200 px` 极窄栏折行。 |
| `crates/me-editor/src/tile_brush.rs` | `<= 430` 行 | 将固定矩形 `walk_line` 升级为拓扑感知 `grid.interpolate_stroke(from, to)`（矩形／等距整数 Bresenham，六边形立方空间 `interpolate_hex_stroke`），扩展 Status Bar 拓扑与立方坐标读数。 |
| `crates/me-editor/src/tile_brush_overlay.rs`<br/>+ `crates/me-editor/src/tile_brush_topologies.rs` | 各 `<= 320` 行 | 绘制四拓扑普通格线与 `16 × 16` 稀疏块外包络虚线、4/6 顶点闭合悬停轮廓、底对齐高立面半透明瓦片预览（$Q_w = w,\; Q_h = \max(h, w \cdot S_h / S_w)$）及跨块画家序实时排序遮挡。 |
| `crates/me-editor/src/headless_tilemap_topologies.rs` | `<= 460` 行 | 承载 `--nographics --verify-tilemap-topologies <out>` 下的四拓扑创建撤销、空图／有图切换、非法尺寸恢复、表 A `82` 项边界拾取、表 B 跨块画笔、表 C 双端像素与 `200 px` 窄栏几何核验。 |

### 1.2 自绘 UI 与视口叠加层三条强制铁律

1. **装饰子节点 `"::"` 命中冒泡约定**：所有拓扑下拉钮、预设按钮、层选择行与诊断恢复卡内部的图标、微章及折行文本节点命名必须包含 `"::"`（如 `"TileGridLayoutPickBtn::badge"`、`"TileGridApplyPresetBtn::lbl"`），确保 `resolve_hit` 准确回溯至交互父控件。
2. **细分隔线与微章显式 `corner_radius: 0.0`**：宽高 `<= 4.0 px` 的所有 `UiTree` 装饰节点与拓扑胶囊内嵌色条必须显式设置 `corner_radius: 0.0`，防止 `SDF_UI_WGSL` 默认 `6.0` 圆角丢弃片元；Scene 2D 网格线与多边形轮廓统一通过屏幕空间 `OrderedQuad` 线段／图元提交。
3. **非破坏性拓扑与尺寸重投影原则**：`CellCoord { x, y }` 与 `16 × 16` 稀疏块槽存储完全独立于 `GridLayout2D`。在 Inspector 切换 `Grid2D.layout` 或修改 `Grid2D.cell_size` 时，**严禁清空、裁剪或重写任何子 `Tilemap` 块槽与瓦片 GUID**，仅更新 `Grid2D` 组件值并重算渲染条带与碰撞轮廓，确保一次 `Ctrl+Z` 零损还原。

### 1.3 四处拓扑创建入口与新建预设

在 `GameObject > 2D Object > Tilemap`、Hierarchy `+ > 2D Object > Tilemap`、Hierarchy 右键 `2D Object > Tilemap` 以及 `Tile Palette` 空场景 `Create Tilemap ▾` 同步提供四拓扑子菜单（保留顶层默认快捷项对应 `Rectangular`）：

| 菜单项文案 | 固定 Action ID | 写入 `Grid2D` 默认值 | 层级生成与单事务 `Undo` 规则 |
| --- | --- | --- | --- |
| `Tilemap > Rectangular` | `Menu_CreateTilemap_Rect` | `layout: Rectangular`<br/>`cell_size: [1.0, 1.0]` | • **当前选中有效 `Grid2D` 实体（或其子层）**：忽略预设覆盖，直接在该父 `Grid` 下追加同拓扑新子层 `Tilemap`（局部单位 TRS，`Default` 排序层，`order_in_layer: 0`），事务标签 `"Add Tilemap Layer"`。<br/>• **其余选中态或空场景**：新建父实体 `Grid`（写入左列 `layout` 与预设 `cell_size`）及其首张子层 `Tilemap`，合为 **唯一 `1` 条 `SceneOp::SpawnTilemap` 事务**（标签 `"Create Grid and Tilemap"`）。<br/>• 创建后自动打开／刷新 `Tile Palette`、切入 `Scene · 2D`、选中新层，键盘焦点留驻 `Scene`（画笔待用户显式点选激活）。 |
| `Tilemap > Isometric` | `Menu_CreateTilemap_Iso` | `layout: Isometric`<br/>`cell_size: [1.0, 0.5]` | 同上（新建父默认命名 `IsoGrid` 或 `Grid`，`2:1` 标准像素等距菱形底面）。 |
| `Tilemap > Hexagonal Pointy-Top` | `Menu_CreateTilemap_HexPointy` | `layout: HexagonalPointyTop`<br/>`cell_size: [1.0, 1.1547005]` | 同上（Odd-R 奇行右移尖顶六边形，默认正六边形高宽比 $2/\sqrt{3}$）。 |
| `Tilemap > Hexagonal Flat-Top` | `Menu_CreateTilemap_HexFlat` | `layout: HexagonalFlatTop`<br/>`cell_size: [1.1547005, 1.0]` | 同上（Odd-Q 奇列上移平顶六边形，默认正六边形宽高比 $2/\sqrt{3}$）。 |

### 1.4 `Tile Palette` 目标层拓扑标识与高立面瓦片提示

1. **`Target Layer` 分组拓扑微章**：
   - `Tile Palette` 顶栏 `Target Layer` 下拉按 `Grid / Layer` 列出场景全部 `Tilemap` 时，在每个 `Grid` 组名与当前选中层胶囊前附加紧凑拓扑短签：
     - `Rectangular`：`[Rect]`（中性蓝灰 `#79C0FF`）
     - `Isometric`：`[Iso]`（琥珀金 `#F2CC60`）
     - `HexagonalPointyTop`：`[Hex▲]`（青绿 `#7EE787`）
     - `HexagonalFlatTop`：`[Hex⬣]`（亮青 `#56D4DD`）
   - 若目标层的父 `Grid2D` 处于 `InvalidGridCellSize` 非法状态，下拉项标琥珀色 `(Invalid Grid Cell Size)`，选中时自动停用画笔并在 Palette 顶部给出 `[Select Grid]` 跳转按钮。
2. **高立面瓦片详情提示**：
   - `TileAsset` 本身保持拓扑无关，可在任意拓扑图层间复用。当当前 `Target Layer` 属于 `Isometric` 或 `Hexagonal*` 且选中的有效瓦片源切片满足 $S_h / S_w > h / w$（即视觉高度 $Q_h = w \cdot (S_h / S_w) > h$，如 `32 × 32` 立柱用于 `2:1` 等距层）时，Palette 底部选中详情区在切片尺寸旁追加次级说明：`Slice 32×32 px · Tall Quad (2.00× cell H, bottom-aligned)`，帮助美术一眼确认底对齐高立面伸展倍率。

---

## 2. Inspector 字段布局、空图与已有瓦片状态、异常恢复与撤销

### 2.1 `Grid2D` Inspector（`Fold_Grid2D`）字段与动态几何语义

选中挂载 `Grid2D` 的父实体时，`Fold_Grid2D` 按当前 `grid.layout` 动态更新字段副标题与预设按钮（严禁硬编码固定 $\sqrt{3}$ 宽高比约束，`X` 与 `Y` 始终独立接受任意 `> 1.0e-4` 的有限正浮点数）：

```text
▾ Grid (Fold_Grid2D)                                                        ⋮
  Layout                [ Isometric (Diamond)                        ▾ ]
  Cell Size X (Diag W)  [ 2.0                                          ]
  Cell Size Y (Diag H)  [ 1.0                                          ]
  Geometry              Diamond full diag W × H · Preset [1.0, 0.5] (2:1)
                        [ Apply Preset (1.0 × 0.5) ]
  Occupied Layers       2 layers · 19 cells (reprojected non-destructively)
```

| 字段标签 | 固定 Widget ID | 控件形态与四种拓扑下的动态语义说明 |
| --- | --- | --- |
| `Layout` | `TileGridLayoutPickBtn`<br/>选项：`CanvasPick_TileGridLayout_0..3` | 四选一下拉：`Rectangular` \| `Isometric` \| `Hexagonal Pointy-Top` \| `Hexagonal Flat-Top`。Play 模式下只读显示当前变体名。 |
| `Cell Size X` | `TileGridCellX` | `f32` 数值输入框（合法域 `is_finite() && > 1.0e-4`）：<br/>• `Rectangular`：`Width`（矩形水平全宽 $w$）<br/>• `Isometric`：`Diag W`（地面菱形左右顶点水平对角线全宽 $w$）<br/>• `HexagonalPointyTop`：`Flat W`（左右两条平行竖边水平外接全宽 $w$，奇行右移 $+0.5w$）<br/>• `HexagonalFlatTop`：`Point W`（左右两尖顶水平外接全宽 $w$，列中心横距 $0.75w$） |
| `Cell Size Y` | `TileGridCellY` | `f32` 数值输入框（合法域 `is_finite() && > 1.0e-4`）：<br/>• `Rectangular`：`Height`（矩形垂直全高 $h$）<br/>• `Isometric`：`Diag H`（地面菱形上下顶点垂直对角线全高 $h$）<br/>• `HexagonalPointyTop`：`Point H`（上下两尖顶垂直外接全高 $h$，行中心纵距 $0.75h$）<br/>• `HexagonalFlatTop`：`Flat H`（上下两条平行横边垂直外接全高 $h$，奇列上移 $+0.5h$） |
| `Apply Preset Cell Size` | `TileGridApplyPresetBtn` | 按当前 `layout` 一键将 `cell_size` 设为标准预设（`Rect [1, 1]`、`Iso [1, 0.5]`、`Pointy [1, 1.1547005]`、`Flat [1.1547005, 1]`）。当当前 `cell_size` 与预设误差 `<= 1e-6` 时按钮置灰显示 `Preset Active`。 |

### 2.2 空图状态 vs 已有瓦片状态的拓扑／尺寸切换规则

设该 `Grid2D` 全部直接子 `Tilemap` 层的占用格总数为 $N_{\text{occ}} = \sum \text{layer.occupied\_count()}$：

| 编辑动作 | 空图状态（$N_{\text{occ}} == 0$） | 已有瓦片状态（$N_{\text{occ}} > 0$） | 单事务 `Undo / Redo` 契约 |
| --- | --- | --- | --- |
| **在 `TileGridLayoutPickBtn` 切换 `layout`** | **保留当前用户 `cell_size` 不变**（符合上游 §1.3.2 契约，不静默篡改用户已配好的整数像素比，如 `[2.0, 2.0]` 六边形）；若当前 `cell_size` 恰好等于旧拓扑标准预设且偏离新拓扑预设，下方亮起 `[Apply Preset (W × H)]` 供一键套用；Scene 2D 网格线与画笔游标当帧切换为新拓扑多边形。 | **保留当前 `cell_size` 且 100% 保留全部子层 `(x, y)` 瓦片数据与块结构**；所有已放置瓦片当帧按新拓扑 `cell_local_center(x, y)`、底对齐公式与新画家序原地重投影并重建多边形碰撞环；Inspector 展开柔和信息条 `GridReprojectNotice`：`"N occupied cells across L layer(s) kept their (x, y) coordinates under the new topology."`（若需切换标准宽高比，用户显式点击 `[Apply Preset]`）。 | 生成 **`1` 条** `SceneOp::SetGridLayout`（或 `SetGrid2D`）事务（标签 `"Set Grid Layout"`）；按一次 `Ctrl+Z` 立即还原原拓扑、原条带排序与原碰撞几何。 |
| **编辑 `Cell Size X / Y` 或点击 `Apply Preset`** | 即刻缩放 Scene 2D 空网格线间距与 `16 × 16` 块包络虚线。 | 即刻按新 `[w, h]` 重算全部已有瓦片世界包络（含高立面 $Q_h = \max(h, w \cdot S_h / S_w)$）、`ChunkLocalAABB` 与碰撞轮廓，格坐标零丢失。 | 生成 **`1` 条** `SetGridCellSize` 事务（标签 `"Set Grid Cell Size"` / `"Apply Grid Preset"`），支持 `Ctrl+Z / Ctrl+Y` 精确往返。 |

### 2.3 `Tilemap` 与 `TilemapCollider2D` 拓扑联动检视

1. **`Fold_Tilemap` 拓扑只读摘要**：在现有 `TilemapCells`（`"<N> cells"`）同一信息区补充继承自父 `Grid` 的拓扑与块统计：`"<N> cells · <C> chunks · Grid: <LayoutName> (<w> × <h>)"`。
2. **`TilemapCollider2D` 非矩形默认 `MergedRects` 兼容说明**（对齐上游 §5.1）：
   - 当子层挂载 `TilemapCollider2D` 且父 `Grid2D.layout != Rectangular` 时，即使作者序列化的 `geometry_mode` 为默认 `MergedRects`，运行时物理与 `SolidCellOutlines2D` 均自动通过整数晶格半边对消产出闭合多边形环 `Polylines`（不篡改作者保存的枚举值）。
   - 此时 `TilemapCollider2D` Inspector 在 `Geometry Mode` 下方展示单行蓝灰提示 `Lbl_TileColliderPolyAuto`：`"Isometric / Hexagonal grids automatically build closed polygon outlines from solid cells."`

### 2.4 无效参数防护与全链路错误恢复矩阵

| 故障或越界场景 | 触发条件 | 编辑器拦截／保护与视觉提示 | 一键恢复动作与日志行为 |
| --- | --- | --- | --- |
| **1. Inspector 输入非法 `cell_size`** | 在 `TileGridCellX / Y` 输入空白、非数字、`NaN`、`Inf`、`0`、负数或 `<= 1.0e-4`（`MIN_GRID_CELL_SIZE`） | **拒绝写入 `World`**：失焦或按 `Enter` 时丢弃无效草稿、还原编辑前合法数值，输入框红框闪烁并在状态栏／Console 提示 `"Grid cell sizes must be finite and greater than 0.0001"`，不产生脏标或撤销记录。 | 用户重新输入 `> 0.0001` 的有限正数，或按 `Esc` 取消编辑。 |
| **2. 场景加载手写非法 `Grid2D.cell_size`**<br/>(`InvalidGridCellSize`) | 手改 `.mscene.ron` 使 `w <= 1e-4`、`h <= 1e-4` 或非有限值 | **零数据丢失保护**：原样保留手写数值与全部子层瓦片数据（保存场景不丢格）；所有子 `Tilemap` 暂停提交世界 Quad、清空派生碰撞与遮光轮廓、隐藏 Scene 网格线并阻止画笔起笔；`Fold_Grid2D` 展开琥珀／红框恢复卡 `GridInvalidSizeCard`。 | 点击卡片上的 **`[Reset to Topology Preset]` (`TileGridRepairPresetBtn`)** 将 `cell_size` 修复为当前 `layout` 标准预设（记 `1` 条撤销事务），当帧恢复渲染、碰撞与绘制；Console 按 `(grid_entity, layout, w.to_bits(), h.to_bits())` **去重仅记 `1` 条 `WARN`**。 |
| **3. 子层非单位局部 TRS / 父 `Grid` 退化或倾斜** | 子层 `LocalTransform != IDENTITY`，或父 `Grid` 含非平面 3D 倾斜、剪切或零缩放不可逆矩阵 | 子层暂停绘制与画笔，`Fold_Tilemap` 与 `Tile Palette` 显示具体原因（如 `"Layer local Transform must be identity"` 或 `"Grid Transform has non-planar tilt / shear or zero scale"`）。 | 子层异常提供 **`[Reset Local Transform]` (`TilemapResetLocalTransform`)**；父 `Grid` 异常提供 **`[Select Grid]` (`TilemapSelectGrid`)** 一键跳转修复父级 `Transform`。 |
| **4. 瓦片资产／子图缺失或图集缺页** | `*.tile.ron` 丢失、源 `SpriteSlice` 删除，或 `.spriteatlas` 页未烘焙 | • 瓦片／切片失效：Editor 在该格按地面包络 `[w, h]` 绘制 `#FF00FF` 洋红占位 Quad，阻止新刷该坏瓦片但允许 `Erase` 清格或 `Pick` 调出诊断；**独立 `me-player` 启动预检输出层名与格坐标并以非零码退出**。<br/>• 仅图集缺页而源图完好：静默回退源图正常渲染与刷图，Palette 详情显示 `"Source Sprite fallback"`。 | 恢复同 GUID 配对资产后自动消除洋红；图集缺页可在 `SpriteAtlas` Inspector 重新 `Cook / Bake`。 |

---

## 3. Scene 2D 四拓扑网格预览、块边界与边界唯一仲裁跳格

### 3.1 四拓扑网格线框与 `16 × 16` 块包络绘制规范

沿用 `tile_brush_overlay.rs` 色彩与可见性常量（仅在 `Scene · 2D`、非 Play、未冻结且存在有效目标层时绘制）：

- **视觉令牌**：普通格线 `GRID = [0.61, 0.63, 0.66, 0.24]`（`1 px` 实线）；`16 × 16` 稀疏块边界 `CHUNK = [0.72, 0.73, 0.76, 0.62]`（虚线／加亮折线）；`Paint` 悬停框 `PAINT = [1.0, 0.55, 0.19, 1.0]`（橙色）；`Pick` 悬停框 `PICK = [0.29, 0.87, 0.95, 1.0]`（青色）；未选瓦片中性框 `NEUTRAL = [0.72, 0.73, 0.76, 1.0]`。
- **动态细节裁剪（LOD）**：计算单个地面格两条主方向的屏幕投影短轴长度 $d_{\min,\text{px}}$；当 **`d_min_px < 8.0`（`MIN_GRID_PX`）** 时自动隐藏普通细格线，仅保留 `16 × 16` 块边界与当前悬停／笔划轮廓，防止远景摩尔纹糊屏；关闭 Scene 顶栏 `[Grid]` 开关时隐藏普通格线与块边界，但保留激活画笔的当前格轮廓与预览贴图。
- **无裂缝共享顶点求值铁律**：
  - `Isometric`：沿 $u \in \mathbb{Z}$ 与 $v \in \mathbb{Z}$ 绘制两组斜交平行直线族（每 `16` 步切换为 `CHUNK` 块边界线），所有菱形格顶点统一调用 `iso_lattice_corner_local(u_int: i64, v_int: i64, [w, h])` 求值，严禁逐格 `center ± offset` 造成相邻格 `1 ULP` 裂缝。
  - `HexagonalPointyTop` / `HexagonalFlatTop`：基于整数半格／四分之一格晶格键（尖顶 `(u_2, v_4)`、平顶 `(u_4, v_2)`）去重生成可见域内的六边形共享边段；`16 × 16` 块边界沿块缘外侧半边绘制锯齿闭合折线（清晰体现奇行右移 $+0.5w$ 与奇列上移 $+0.5h$ 的蜂窝咬合边界）。

### 3.2 共享边界／多格共顶点唯一归属与游标跳格反馈

鼠标在 Scene 2D 内容区移动时，经 `screen_to_world_ray` 与父 `Grid` 平面求交并执行 `f64` 逆变换，按上游 §2.2 与 §3.3 闭式规则给出**全平面处处唯一、零双格同亮、零边界闪烁**的游标跳格反馈（同时完整覆盖父 `Grid` 平移、绕 Z 旋转、非均匀缩放、镜像翻转与负坐标）：

```text
[Isometric 菱形四斜边与四格共顶点唯一归属]          [Pointy-Top / Flat-Top 六边形零和微偏置唯一归属]
              V_top (x+1,y+1)                                   V0 (归上邻)
                 /     \                                         /     \
   左上斜边归    /       \   右上斜边归               NW(归左上) /       \ NE(归右上)
    (x, y+1)   /         \   (x+1, y)                          V1       V5
             V_left    V_right                                 |         |
               \  (x,y)  /                           W(归本格) |  (x,y)  | E(归东邻)
   左下斜边归    \       /   右下斜边归                         V2       V4
     (x, y)      \     /     (x, y)                     SW     \       / SE
              V_bottom(x,y) <-- 四格共顶点唯一归 (x,y)!  (归本格) \   / (归本格)
                                                                V3 (归本格)
```

| 网格拓扑 | 连续逆映射与抗漂移偏置 | 格内共享边与多格交点的确定性游标归属 | Status Bar 实时坐标反馈格式 |
| --- | --- | --- | --- |
| **`Isometric`** | 半开晶格 $[x, x+1) \times [y, y+1)$ + `GRID_BOUNDARY_TIE_EPSILON = 1.0e-12`（`floor_lattice_coord`） | • **左下斜边** $(u=x, v \in [y, y+1))$ 与 **右下斜边** $(u \in [x, x+1), v=y)$ 归 **`(x, y)`**；<br/>• **右上斜边** $(u=x+1)$ 跳入 **`(x+1, y)`**，**左上斜边** $(v=y+1)$ 跳入 **`(x, y+1)`**；<br/>• **四格共顶点 $(u=k, v=m)$**（如原点 `(0,0)`、块缝 `(-16,0)`、`(16,0)`）唯一归属以其作为下顶点 `V_bottom` 的格 **`(k, m)`**。 | `<Layer> · <Tool> · Iso · Cell (x, y) · Chunk (cx, cy)` |
| **`HexagonalPointyTop`**<br/>（Odd-R，$p = y.\text{rem\_euclid}(2)$） | `deterministic_cube_round` 零和微偏置：$(+10^{-8}, +2\times 10^{-8}, -3\times 10^{-8})$ | • 本格严格拥有下半周 **`W`（左竖边）、`SW`（左下斜边）、`SE`（右下斜边）** 三条边及 **`V2`（左下）、`V3`（正下尖顶）** 两枚三格交点；<br/>• 指针压上 **`E` 竖边**跳入 `(x+1, y)`，压上 **`NE` 斜边或顶角 `V0` / `V5`** 跳入右上邻格（如 `(0,0)` 的 `(1, 0.5)` 与 `(0, 1)` 均唯一命中 `(0, 1)`）。 | `<Layer> · <Tool> · Hex▲ · Cell (x, y) · Cube (q, r, s) · Chunk (cx, cy)`（窄窗省略 `Cube` 段） |
| **`HexagonalFlatTop`**<br/>（Odd-Q，$q = x.\text{rem\_euclid}(2)$） | 同上零和微偏置 `(+1e-8, +2e-8, -3e-8)` + `rem_euclid(2)` / `div_euclid(2)` | • 本格严格拥有下半周 **`SW`（左下斜边）、`S`（正下横边）、`SE`（右下斜边）** 三条边及 **`V4`（左下）、`V5`（右下）** 两枚三格交点；<br/>• 指针压上 **`N` 横边**跳入 `(x, y+1)`，压上右尖顶 `V0` 跳入东邻 `(1, 0)`；负奇列 `x = -1` 严格向上交错 $+0.5h$（绝不因 `% 2` 负余数向下翻转）。 | `<Layer> · <Tool> · Hex⬣ · Cell (x, y) · Cube (q, r, s) · Chunk (cx, cy)`（窄窗省略 `Cube` 段） |

---

## 4. 高立面底对齐笔刷投影、跨块连续插值与单事务撤销

### 4.1 四种工具与高立面瓦片（Tall Tile）投影反馈

在非矩形网格中，地面碰撞／逻辑拾取多边形（4 顶点菱形或 6 顶点六边形，包络 `w × h`）与高立面视觉贴图 Quad（$Q_w = w,\; Q_h = \max(h, w \cdot S_h / S_w)$，底边锚定 $c_y - h/2$，沿局部 $+Y$ 立起）可能高度不同。Scene 2D 笔刷叠加层按以下分层视觉精确表达两者关系：

```text
        + - - - - - - - - - +  <-- [仅当 Q_h > h 时] 高立面顶部细橙虚线包络 (alpha = 0.45)
        |    ░░░░░░░░░░░    |
        |    ░ 半透明柱体 ░    |  <-- 瓦片预览 Quad: 宽 w, 高 Q_h, 底边锁死 c_y - h/2 (alpha = 0.55)
        |   /░░░░░░░░░░░\   |
        +--/-------------\--+
          <   地面菱形格   >     <-- 2 px 橙色闭合地面多边形实线框 (4 顶点菱形 / 6 顶点六边形)
           \   (x, y)    /         决定射线拾取、块归属与物理轮廓的唯一逻辑基底!
            \           /
             v_bottom
```

| 画笔模式 | 地面多边形轮廓表现 | 瓦片贴图投影与遮挡行为 | 边界与特殊格语义 |
| --- | --- | --- | --- |
| **`Paint` 悬停／拖绘** | 有效瓦片：`2 px` `PAINT` 橙色闭合 4/6 边形实线框；未选或失效瓦片：`NEUTRAL` 中性灰框 | 在目标格绘制 `alpha = 0.55` 的底对齐预览 Quad；若原格已有旧瓦片，通过 `mask_preview_cells` 临时隐藏旧格贴图以防新旧半透明叠色；当 $Q_h > h$ 时额外勾勒顶部细虚线框提示立面遮挡范围。 | 鼠标移出 Scene 2D 内容区或射线与旋转 Grid 平行时立即隐藏悬停框。 |
| **`Erase` 悬停／拖绘** | `2 px` `PAINT` 橙色闭合 4/6 边形框 + 连接对角顶点的橙色 `✕` 斜叉 | 命中非空格时，`mask_preview_cells` 即时隐藏该格原地面贴图或整根高立面柱体，直观预览擦空后的后排露出效果。 | 悬停空格时 Status Bar 显示 `Empty cell`，拖过纯空格释放产生 `0` 条事务、不置脏场景。 |
| **`Pick` 取样** | `2 px` `PICK` 青色闭合 4/6 边形实线框 | **严格按地面格平面逆映射 `ray_to_cell` 取样当前 `Target Layer`**：即使前排格 `(1, 1)` 的高立面贴图上半部在屏幕上视觉遮住了后排格 `(1, 2)` 的地面菱形，指针指在 `(1, 2)` 地面菱形内点击仍精确取样 `(1, 2)`！ | 单击有效格同步更新 `Tile Palette` 选中项并保持 `Pick` 模式；单击空格清空选中瓦片；单击 `#FF00FF` 失效格自动聚焦 Palette 置顶错误诊断。 |

### 4.2 跨块连续插值、实时画家序遮挡与取消／撤销闭环

1. **拓扑匹配的跨块连续插值**：
   - 按住左键在 Scene 2D 拖绘时，锁定 `(generation, target_layer, grid_geometry, mode, tile_ref)`；
   - `Rectangular` 与 `Isometric`：对上一命中格 `from` 至当前格 `to` 执行整数晶格 Bresenham 补齐（例如 `Isometric` 从 `(-17, -1)` 拖至 `(16, -1)` 连续补齐 **`34` 格**，横跨 `(-2,-1), (-1,-1), (0,-1), (1,-1)` **`4` 个块**）；
   - `HexagonalPointyTop` 与 `HexagonalFlatTop`：调用立方空间 `interpolate_hex_stroke(from, to)` 按 $N = \text{cube\_distance}(C_A, C_B)$ 等分插值并经 `deterministic_cube_round` 转回偏移坐标，保证任意相邻两采样格严格六向面邻接（例如 `PointyTop` 从 `(-17, -1)` 拖至 `(16, 2)` 精确产出 **`35` 格**连续六角路径，横跨 `(-2,-1), (-1,-1), (-1,0), (0,0), (1,0)` **`5` 个块**，无奇偶错位跳断）。
2. **活跃笔划预览的实时画家序排序**：
   - 当使用高立面瓦片（如 `IsoTallCyan` / `IsoTallAmber`）拖绘多格预览时，笔划中收集到的全部待提交格按上游 §4.2 同一画家序全序键（`Isometric` 按 `(-(x+y), x)`、`PointyTop` 按 `(-y, x)`、`FlatTop` 按 `(-(2y + x.rem_euclid(2)), x)`）升序排列后再提交预览 `OrderedQuad`，确保未松手前前景柱体正确遮挡后景柱体。
3. **出界断链、异常取消与单笔原子 `Undo / Redo`**：
   - **出界与重入**：拖绘中途指针移出 Scene 内容区时保留已采集预览格并置 `stroke.last = None`；再次移入合法区时从新命中格重新起算（跨界期间不补连直线）；窗口保持聚焦时在内容区外松手仍正常提交已采集格。
   - **六类零副作用取消**：释放前若按下 `Esc`、按活跃态 `Ctrl+Z`、收到 `WindowEvent::Focused(false)`、进入 `Play`、切换场景、目标层／父 `Grid` 变换被改或提交前原值冲突，立即清空预览并释放捕获，提示 `"Stroke canceled · <reason>"`，产生 **`0` 条事务、零格改写、不污染已有撤销历史**。
   - **释放提交与擦空块回收**：左键释放且 `changed > 0` 时封装为 **唯一 `1` 条 `SceneOp::PatchTileCells` 事务**（Undo History 显示 `"Paint Tiles"` / `"Erase Tiles"`，Status Bar 显示 `"Painted <N> cells · <C> chunks"`）；当擦除或 `Ctrl+Z` 撤销使某 `16 × 16` 块占用数归 `0` 时，当即释放该空块内存与 GPU 条带缓存。

---

## 5. 多档窗口尺寸、`200 px` 极窄栏响应式与键盘无障碍流

### 5.1 三档窗口与 `200 px` 极限窄栏适配规则

复用编辑器 `iw < 260.0 px` 窄栏断点，确保在 `1600 × 900`（`2 by 3`）、`1024 × 720`（`Default`）、`880 × 640` 小窗及手动拖拽至 **`200 px` 逻辑宽**的 `Inspector` 与 `Tile Palette` 下零横向越界、零控件重叠、全部交互控件宽度 `>= 20.0 px`：

| 面板与区域 | 常规宽栏（`>= 260 px`） | 极限窄栏（`200 px <= width < 260 px` / `880 × 640`） |
| --- | --- | --- |
| **`Fold_Grid2D` 拓扑与尺寸行** | 左标签（`38%`）+ 右下拉／数值框（`62%`）同行横排；`[Apply Preset (W × H)]` 单行靠右或居中按钮 | 标签（含 `(Diag W)` / `(Flat W)` 动态注记）置顶独占一行（`11 px` 次级灰），下方下拉框与数值框占满 `100%` 可用宽度；预设按钮缩为全宽单行 `[Apply Preset]`，诊断与重投影说明按词自动多行折行。 |
| **`Fold_Tilemap` 排序与恢复卡** | `Order in Layer` 带行尾 `[−][+]` 步进钮；恢复动作横排 | `< 285 px` 自动收起 `[−][+]`（保留全宽可键入／拖拽数值框）；`[Select Grid]`、`[Reset Local Transform]` 与 `[Reset to Topology Preset]` 切换为全宽纵向堆叠按钮。 |
| **`Tile Palette` 顶栏与列表** | `Target Layer [Grid [Iso] / Base ▾]`、`[+ Layer]` 与 `[Paint][Erase][Pick]` 按 `>= 420 px` 同行或双行排布；下方缩略图栅格 | `Target Layer`（路径中间省略保留 `[Iso] …/Base`）、`[+ Layer]`、三工具按钮与搜索框依次独立分行；瓦片列表切为 `22 px` 高单列紧凑行，支持滚轮完整浏览。 |
| **`Scene · 2D` 笔刷条与状态栏** | 展开显示 `[Paint][Erase][Pick]` + 完整 `Grid [Hex▲] / PointyBase`；底部 Status Bar 显示含 `Cube (q,r,s)` 的完整读数 | `< 420 px` 收敛为 `[Tile Brush ▾]` 下拉胶囊 + 省略层名；Status Bar 优先保留 `<Layer> · <Mode> · Cell (x,y) · Chunk (cx,cy)`，省略次级 `Cube` 字段防截断。 |

### 5.2 键盘焦点环与单键冲突隔离

- **Inspector 键盘流**：`Fold_Grid2D` 展开时，`Tab / Shift+Tab` 依次遍历 `TileGridLayoutPickBtn` $\to$ `TileGridCellX` $\to$ `TileGridCellY` $\to$ `TileGridApplyPresetBtn`（可用时）$\to$ 故障恢复按钮；数值框内按 `Enter` 校验提交，按 `Esc` 丢弃草稿恢复原值。
- **快捷键防误触**：当焦点位于 `TileGridCellX / Y`、`TilemapOrder` 或 `TilePaletteSearch` 文本输入态时，数字与字母键、`- / .`、`Backspace / Delete` 优先由输入框消费，严禁穿透触发 Scene 工具切换或删除选中图层；首次点击 Scene 仅收敛输入草稿，第二次按下才允许起笔绘制。

---

## 6. 正常与窄窗可复现走查步骤、证据边界及验收检查表

### 6.1 无窗口可复现走查命令（覆盖正常窗口、`200 px` 窄窗与双端像素）

实现落盘后，所有验证日志、UI 走查截图与 `320 × 180` 双端采样 PNG 统一输出至 `tmp/docs-artifacts/testing-batches/tilemap-topologies/` 独立运行目录（**严禁向 `docs/` 写入任何截图、日志或 JSON**；抽检截图前须确认文件 `<= 250 KB` 且长边 `<= 1024 px`）：

```powershell
$ErrorActionPreference = 'Stop'
$run = Join-Path 'tmp/docs-artifacts/testing-batches/tilemap-topologies/ue' ([guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Force -Path $run | Out-Null

python scripts/check-arch.py
npm run check:asset-meta
cargo build --locked --release -p me-cli -p me-editor -p me-player

$cli    = '.\target\release\me-cli.exe'
$editor = '.\target\release\me-editor.exe'
$player = '.\target\release\me-player.exe'
Get-FileHash -Algorithm SHA256 $cli, $editor, $player | Tee-Object -FilePath "$run/hashes.txt"

# 1) 执行 Editor 无窗口全量走查：覆盖四拓扑创建/Undo、空图与有图切换、非法尺寸恢复、
#    表 A 82 次边界拾取、表 B 跨 4/5 块画笔、SlopeBall/CorridorBall 滑行，
#    以及 1600x900 (正常宽窗)、1024x720 与 880x640 (200px 极窄 Inspector/Palette) 布局与截图断言
& $editor --nographics --verify-tilemap-topologies "$run/editor" 2>&1 | Tee-Object -FilePath "$run/editor.log"
if ($LASTEXITCODE -ne 0) { throw "verify-tilemap-topologies failed ($LASTEXITCODE)" }

# 2) 执行独立 me-player 源图、Cook 图集、缺页回退及损坏瓦片预检对照（对齐上游规格 §6.3）
$project  = "$run/editor/project"
$isoScene = 'assets/tilemap-topologies/scenes/Isometric.mscene.ron'
$hexScene = 'assets/tilemap-topologies/scenes/Hexagonal.mscene.ron'

& $player --project $project --scene $isoScene --width 320 --height 180 --headless-capture "$run/iso-source.png"
& $player --project $project --scene $hexScene --width 320 --height 180 --headless-capture "$run/hex-source.png"
& $cli cook $project | Tee-Object -FilePath "$run/cook.log"
& $player --project $project --scene $isoScene --width 320 --height 180 --headless-capture "$run/iso-atlas.png"
& $player --project $project --scene $hexScene --width 320 --height 180 --headless-capture "$run/hex-atlas.png"

# 3) 历史矩形 Tilemap 26 项零退化回归
& $editor --nographics --verify-tilemap-editor "$run/rect-editor" 2>&1 | Tee-Object -FilePath "$run/rect-editor.log"
if ($LASTEXITCODE -ne 0) { throw "verify-tilemap-editor regression failed ($LASTEXITCODE)" }
```

### 6.2 正常窗口与 `200 px` 极窄窗分步走查流程

1. **Step 1 · 四拓扑创建与空图／有图参数编辑（`1600 × 900` 正常窗口）**：
   - 在空场景依次触发 `Menu_CreateTilemap_Rect / Iso / HexPointy / HexFlat` 并逐次 `Ctrl+Z / Ctrl+Y`，确认预设 `cell_size`（`[1,1]`、`[1,0.5]`、`[1,1.1547005]`、`[1.1547005,1]`）、Palette `[Rect]/[Iso]/[Hex▲]/[Hex⬣]` 微章与单步事务准确；
   - 打开 `Isometric.mscene.ron`（`Base` 含 `19` 格），在 `Fold_Grid2D` 将 `layout` 切换为 `HexagonalPointyTop`：确认 `cell_size` 保持 `(2.0, 1.0)`、`19` 格坐标零丢失并展示 `GridReprojectNotice`，点击 `TileGridApplyPresetBtn` 套用 `[1.0, 1.1547005]`，再连按两次 `Ctrl+Z` 精确恢复原等距 `(2.0, 1.0)` 画面。
2. **Step 2 · 边界唯一仲裁游标与跨块高立面笔刷走查（`1600 × 900` / `1024 × 720`）**：
   - 在单位变换与非单位 TRS（平移 `(4,-3,0)` + 旋转 `+90°` + 缩放 `(1.5,2.0,1.0)`）下遍历表 A 全部 **`82` 个格心／共享斜边／共顶点采样点**，验证悬停单格轮廓与预期 `CellCoord` `100%` 吻合；
   - 在 `StrokeLayer` 从 `(-17, -1)` 拖绘至 `(16, -1)`（预览显示 `34 changed cells · 4 chunks`），验证释放前 `Esc` 零写入，再次拖绘释放后生成 `1` 条 `PatchTileCells`、擦除 `(16, -1)` 即时回收块 `(1, -1)`；
   - 在 `PointyStrokeLayer` 从 `(-17, -1)` 拖绘至 `(16, 2)`，验证立方插值生成严格六向连通的 **`35` 格、`5` 个块**，且负奇行 `(0, -1)` 与平顶负奇列 `(-1, 0)` 奇偶方向与表 C 哨兵点完全一致。
3. **Step 3 · 非法参数拦截、手写故障自愈与失效瓦片隔离**：
   - 在 `TileGridCellX` 键入 `0`、`-2`、`1e-5`、`NaN` 按 `Enter`，验证拒绝提交并恢复原值；
   - 打开注入 `cell_size: (0.0, -1.0)` 的场景副本，验证子层暂停渲染与碰撞、画笔禁用、去重输出 `1` 条 `InvalidGridCellSize` 且 `19` 格数据完好，点击 `TileGridRepairPresetBtn` 当帧恢复渲染；验证 `missing-tile` / `missing-slice` 在 Editor 显示 `#FF00FF` 而在 `me-player` 非零退出。
4. **Step 4 · `880 × 640` 小窗与 `200 px` 极窄侧栏走查**：
   - 将窗口切至 `880 × 640` 并将右侧 `Inspector` 与底部／侧停 `Tile Palette` 分隔条均收窄至 **`200.0 px` 逻辑宽**：断言 `Fold_Grid2D`、`Fold_Tilemap` 与 `Tile Palette` 全部交互控件满足 `x >= bounds.x`、`x + width <= bounds.x + 200.0`、`width >= 20.0 px` 且两两零重叠；Scene 顶栏自动折叠为 `[Tile Brush ▾]` 且不遮挡网格起笔区。
5. **Step 5 · 离屏与独立 Windows 桌面会话边界划分**：
   - 上述 Step 1–4 几何、像素、事务与物理滑行均由 `--nographics` GPU 离屏管线 `100%` 确定性证明；真实物理鼠标在 `2:1` 斜边与蜂窝三格交点附近的连续微移手感、多显示器 DPI 拖窗缩放与有头面板拖拽停靠记入 `docs/testing-batches.md` 随独立非前台桌面会话合并补验。

### 6.3 实现后界面审核逐项检查表（`GT-01 ~ GT-14`）

| 编号 | 走查维度 | 通过判据 |
| --- | --- | --- |
| `GT-01` | 架构门禁与自绘铁律 | `python scripts/check-arch.py` 退出码 `0`（新增／修改文件均 `<= 600` 行）；装饰子节点含 `"::"` 命中零死区；`<= 4 px` 节点显式 `corner_radius: 0.0`。 |
| `GT-02` | 四拓扑创建入口与单步撤销 | 四处创建菜单齐全，新建预设 `cell_size` 精确匹配 `[1,1] / [1,0.5] / [1,1.1547005] / [1.1547005,1]`，选中有效 `Grid` 追加同拓扑子层，单次 `Ctrl+Z / Ctrl+Y` 完整往返。 |
| `GT-03` | 动态字段语义与任意正宽高比 | `Fold_Grid2D` 随拓扑准确切换 `Diag W/H`、`Flat W / Point H`、`Point W / Flat H` 标签与预设按钮；不硬编码 $\sqrt{3}$ 锁死比例，支持 `[2.0, 2.0]` 等任意 `> 1e-4` 有限正尺寸。 |
| `GT-04` | 空图与已有瓦片无损切换 | 切换 `layout` 默认保留当前 `cell_size` 且绝不抹除或重映射已有 `(x, y)` 格槽，展示非破坏重投影提示，单笔事务撤销无损还原。 |
| `GT-05` | 非法尺寸拦截与手写故障恢复 | 输入 `<= 1e-4 / NaN / Inf` 被即时拦截回退；手写非法 `.mscene.ron` 触发去重 `InvalidGridCellSize`、隐藏子层渲染与碰撞但保留格数据，点击一键预设修复当帧恢复。 |
| `GT-06` | 四拓扑网格线框与 `8 px` LOD | Scene 2D 准确绘制无裂缝菱形与尖顶／平顶蜂窝格线及 `16 × 16` 块外包络虚线；投影短轴 `< 8.0` 逻辑像素自动收起细格线。 |
| `GT-07` | 共享边界与共顶点唯一跳格 | 单位与非单位 TRS（平移／旋转／非均匀缩放／镜像）下表 A `82` 项拾取 `100%` 命中唯一预期 `CellCoord`，边界移动零双亮闪烁，Status Bar 坐标读数准确。 |
| `GT-08` | 负奇行／负奇列欧氏奇偶对齐 | 尖顶负奇行 `(0, -1)` 右移 `+0.5w`、平顶负奇列 `(-1, 0)` 上移 `+0.5h`，表 C 黑屏哨兵点 `(144,114)` 与 `(232,106)` 严格为 `#000000`。 |
| `GT-09` | 高立面底对齐预览与 `Pick` 基底拾取 | 高立面瓦片按 $Q_w = w, Q_h = \max(h, w \cdot S_h / S_w)$ 底对齐预览并附顶部虚线框；`Erase` 遮罩整根立柱；`Pick` 严格按地面多边形拾取不被前排立柱贴图上半部误截。 |
| `GT-10` | 跨块连续插值与擦空块即时回收 | `Isometric (-17,-1)->(16,-1)` 生成 `34` 格 `4` 块、`PointyTop (-17,-1)->(16,2)` 生成 `35` 格 `5` 块且仅占 `1` 条 `PatchTileCells`；擦空单块立即回收，中途 `Esc` 零历史残留。 |
| `GT-11` | 跨块条带画家序与双端像素同构 | 表 C 全部采样点在 Editor Game 与 `me-player`、源图／Cook 图集／缺页回退下 RGBA 零差异，跨块高立面遮挡对 A/B 前后关系 `100%` 正确，纯移动相机 `uploaded_chunks == 0`。 |
| `GT-12` | 非矩形默认碰撞轮廓与跨块零卡边 | 非矩形层保持默认 `MergedRects` 即自动生成半边消去多边形环（Inspector 显示自动多边形说明）；`SlopeBall` 与 `CorridorBall` 跨块滑行零卡边且 `Enter == 1, Exit == 0`。 |
| `GT-13` | `200 px` 极窄栏与键盘焦点隔离 | `880 × 640` 窗口 + `200 px` Inspector / Palette 下全部交互节点 `width >= 20 px`、零横向越界、零重叠；输入框聚焦时不误触单键工具快捷键。 |
| `GT-14` | 历史矩形兼容与保存重开幂等 | 旧矩形场景 `26` 项验收零退化；新场景 `.mscene.ron` 与 `.mscene.bin` 保存重开幂等，`.meta` 侧车字节不变。 |
