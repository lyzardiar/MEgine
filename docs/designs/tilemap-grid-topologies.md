# 等距与六边形 Tilemap 网格规格

- **任务编号**：`task_596c1647`
- **所属分期**：[unity-capability-roadmap.md](unity-capability-roadmap.md) Phase 2C（四拓扑统一网格、边界确定性仲裁、跨块条带保序与多边形碰撞轮廓）
- **实现基线**：`rewrite/v2`（已合入矩形 `Grid2D / Tilemap` 提交 `3164882`、`SpriteAtlas` 分页缓存与脚本生命周期 `SCENE_SCHEMA_VERSION = 10`）
- **前置规格**：[tilemap-grid-and-rendering.md](tilemap-grid-and-rendering.md) · [tile-palette-scene-brush-ue.md](tile-palette-scene-brush-ue.md) · [tilemap-rule-tile.md](tilemap-rule-tile.md) · [physics-2d.md](physics-2d.md) · [lighting-2d.md](lighting-2d.md) · [testing-batches.md](../testing-batches.md)

---

## 1. 范围、模块职责切分、拓扑参数与历史矩形场景兼容

### 1.1 交付范围与跨拓扑不变量

1. **本规格扩展能力**：
   - 将 `GridLayout2D` 从单一轴对齐矩形扩展为四变体统一拓扑枚举：`Rectangular`（默认）、`Isometric`、`HexagonalPointyTop`（奇行右移 Odd-R）与 `HexagonalFlatTop`（奇列上移 Odd-Q）；
   - 定义每种拓扑下 `Grid2D.cell_size = [w, h]` 的闭式几何语义、新建预设、非法尺寸去重诊断 `InvalidGridCellSize`，以及兼容平铺地面与高立面（立柱／墙体／高塔）的视觉 Quad 底对齐公式；
   - 定义等距与尖顶／平顶六边形的正逆坐标闭式双射、欧氏负坐标连续性、共享斜边与多格共顶点唯一归属仲裁、六向邻接与连续画笔插值；
   - 定义拓扑感知的 `16 × 16` 分块包围盒视锥剔除、跨块条带画家序归并合批，以及基于整数晶格半边消去的 `TilemapCollider2D` 与 `SolidCellOutlines2D` 闭合外轮廓生成。
2. **跨拓扑严格保持不变的底座契约**：
   - **层级与变换规则**：`Grid2D` 挂在父实体，`Tilemap` 挂在其直接子实体且局部 TRS 必须为单位变换；网格平面由父 `Grid` 已传播的 `WorldTransform` 定义（支持世界 XY 平移、绕 Z 旋转、非均匀缩放与镜像；拒绝平面外倾斜、剪切与退化不可逆矩阵，错误码沿用 `GridError2D`）。
   - **格坐标与稀疏分块结构**：所有拓扑共用 `CellCoord { x: i32, y: i32 }`，单轴合法闭区间固定为 `[CELL_MIN, CELL_MAX] = [-1_048_576, 1_048_575]`；固定 `16 × 16` 稀疏块（`chunk = [x.div_euclid(16), y.div_euclid(16)]`，局部 `(lx, ly) = (x.rem_euclid(16), y.rem_euclid(16))`，槽索引 `index = (ly * 16 + lx) as u8` $\in 0..=255$）。切换 `Grid2D.layout` 或 `Grid2D.cell_size` 不改写任何块槽或瓦片引用。
   - **瓦片资产与采样链路**：`*.tile.ron` 与配对 `.meta`（`importer: Tile`）保持拓扑无关；`SpriteAssets::resolve` 的图集优先、缺页源图回退、Editor 洋红 `#FF00FF` 占位与 Player 严格启动预检语义完全复用。

---

### 1.2 模块职责切分与架构门禁约束（对齐主干真实路径）

实现必须严格通过 `python scripts/check-arch.py` 全部硬门禁：单文件行数控制在 **`<= 600` 行**以内，保持无环 DAG、底座零 ECS 隔离、热路径零 `serde_json` 与单一 GPU 设备纪律：

| Crate | 真实源码路径与新增子模块（单文件 `<= 600` 行） | 核心职责与对外接口边界 |
| --- | --- | --- |
| `me-ecs` | `crates/me-ecs/src/tilemap.rs`<br/>`tilemap/grid.rs`、`tilemap/storage.rs`<br/>新增 `tilemap/isometric.rs`、`tilemap/hexagonal.rs`、`tilemap/stroke.rs` | 扩展 `GridLayout2D`、`Grid2D` 与 `GridGeometry2D`；提供零渲染／零资产耦合的纯数学拓扑函数：正逆坐标变换（`cell_local_center`、`cell_local_polygon`、`world_to_cell`、`ray_to_cell`）、拓扑邻接查询（矩形／等距 4/8 邻域，六边形 6 邻域）、连续画笔插值（矩形／等距整数 Bresenham，六边形 `interpolate_hex_stroke`）及占用格地面局部包围盒 `chunk_local_aabb`。 |
| `me-physics` | `crates/me-physics/src/tilemap_contract.rs` | 保持对 `me-asset`、`me-render`、`me-scene` 零依赖；放宽 `TileChunkCollisionShape2D::build` 使 `(Self::Polylines(rings), _)` 在任意 `TileColliderGeometryMode` 下均构建 `SharedShape::polyline`，保障非矩形网格挂载默认 `MergedRects` 时即刻生成有效多边形碰撞体。 |
| `me-scene` | `crates/me-scene/src/format/tilemap.rs`<br/>`format/legacy/*.rs`、`tilemap_transaction.rs`<br/>`tilemap_physics.rs`（含 `geometry.rs`、`outline.rs`） | 在 `SerializedGridLayout2D` 增加三枚新变体，按实际合入顺序单调递增 `SCENE_SCHEMA_VERSION` 与 `MSCENE*` 二进制魔数并冻结全部历史解码器；在 `tilemap_physics.rs` 按整数晶格半边对消生成四拓扑 `ComputedTileColliderChunks2D` 与供 2D 硬阴影消费的 `SolidCellOutlines2D`；复用 `PatchTileCells` 与网格属性编辑单事务撤销。 |
| `me-render` | `crates/me-render/src/tilemap.rs`<br/>`tilemap/pass.rs`、新增 `tilemap/bands.rs` | 解析父 `Grid2D`，对非法 `cell_size` 隐藏子层并记录去重诊断 `InvalidGridCellSize`；按 §1.4 底对齐公式生成世界 `OrderedQuad`；用叠加块内最大高立面外伸量的 `ChunkLocalAABB` 执行视锥剔除；`Rectangular` 保持整块持久缓冲直提，`Isometric` 与 `Hexagonal*` 通过块内预排条带缓存执行跨块画家序归并提交，维持同 `BindlessTextureTable` 页单次 Draw 合批。 |
| `me-editor` / `me-player` | `crates/me-editor/src/tile_palette*.rs`、`inspector_2d.rs`、新增 `headless_tilemap_topologies.rs`<br/>`crates/me-player/src/tilemap_capture.rs` | Editor 提供四拓扑创建菜单、`Grid2D` Inspector 预设与校验、Scene 2D 菱形／蜂窝格线与悬停多边形轮廓、跨块画笔事务及 `--nographics --verify-tilemap-topologies <out>`；Player 共用渲染与物理管线，支持 `--headless-capture` 离屏校验。 |

---

### 1.3 拓扑枚举定义、单元几何参数与非法值诊断

#### 1.3.1 核心组件与常量定义（`crates/me-ecs/src/tilemap/grid.rs`）

```rust
pub const MIN_GRID_CELL_SIZE: f32 = 1.0e-4;
// 复用 crates/me-ecs/src/tilemap.rs 既有常量：
// pub const CELL_MIN: i32 = -1_048_576;
// pub const CELL_MAX: i32 =  1_048_575;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum GridLayout2D {
    #[default]
    Rectangular,
    Isometric,
    HexagonalPointyTop,
    HexagonalFlatTop,
}

impl Grid2D {
    #[inline]
    pub fn validate(&self) -> Result<(), GridError2D> {
        let [w, h] = self.cell_size;
        if w.is_finite() && h.is_finite() && w > MIN_GRID_CELL_SIZE && h > MIN_GRID_CELL_SIZE {
            Ok(())
        } else {
            Err(GridError2D::InvalidCellSize)
        }
    }
}
```

#### 1.3.2 四种拓扑下 `Grid2D.cell_size = [w, h]` 的几何语义与新建预设

所有拓扑均在 Grid 局部平面（$Z = 0$，$+X$ 向右，$+Y$ 向上）内紧密密铺平面，单元间隙固定为 `0`。`cell_size = [w, h]` 始终表示**单个地面格多边形在局部 $X, Y$ 轴上的外接包络全宽与全高**：

| `GridLayout2D` 变体 | `w = cell_size[0]` 几何含义 | `h = cell_size[1]` 几何含义 | 新建预设值 | 宽高比规则与典型取值说明 |
| --- | --- | --- | --- | --- |
| `Rectangular`（`#[default]`） | 轴对齐矩形单格沿局部 $+X$ 的水平全宽 | 轴对齐矩形单格沿局部 $+Y$ 的垂直全高 | `[1.0, 1.0]` | 任意满足 `w > 1e-4, h > 1e-4` 的有限正值。 |
| `Isometric` | 地面菱形左顶点到右顶点的**水平对角线全宽** | 地面菱形下顶点到上顶点的**垂直对角线全高** | `[1.0, 0.5]` | 预设 `[1.0, 0.5]` 对应标准 `2:1` 像素等距投影（如 `32×16` 菱形底面）；同样支持任意有限正值（如 `[2.0, 1.0]` 或等轴 `[1.4142135, 1.4142135]`）。 |
| `HexagonalPointyTop` | 尖顶六边形**左右两条平行竖边之间的水平间距**（外接全宽） | 尖顶六边形**上下两个尖顶顶点之间的垂直全高**（两侧竖边长各 $h/2$，上下尖角高各 $h/4$，相邻行中心纵距 $3h/4$） | `[1.0, 1.1547005]` | 几何正六边形满足 $h = \frac{2}{\sqrt{3}} w \approx 1.1547005 w$；**严禁硬编码 $\sqrt{3}$ 比例假设**，完整支持整数像素蜂窝如 `[2.0, 2.0]` 或斜视角压扁蜂窝 `[1.0, 0.8]`。 |
| `HexagonalFlatTop` | 平顶六边形**左右两个尖顶顶点之间的水平全宽**（上下横边长各 $w/2$，左右尖角宽各 $w/4$，相邻列中心横距 $3w/4$） | 平顶六边形**上下两条平行横边之间的垂直间距**（外接全高） | `[1.1547005, 1.0]` | 几何正六边形满足 $w = \frac{2}{\sqrt{3}} h \approx 1.1547005 h$；同样以闭式 `[w, h]` 支持任意有限正宽高比（如 `[2.0, 2.0]`）。 |

> **编辑器切换规则**：`GameObject > 2D Object > Tilemap` 子菜单（`Rectangular` / `Isometric` / `Hexagonal Pointy-Top` / `Hexagonal Flat-Top`）按上表写入对应 `layout` 与预设 `cell_size`。在已有 `Grid2D` 的 Inspector 中仅修改 `layout` 下拉时，默认保留用户当前 `cell_size`（并提供 `Apply Preset Cell Size` 按钮），整次修改提交为单条可撤销事务。

#### 1.3.3 非法 `cell_size` 校验与 `InvalidGridCellSize` 去重诊断

1. 当 `w = cell_size[0]` 或 `h = cell_size[1]` 满足 `!w.is_finite() || !h.is_finite() || w <= 1.0e-4 || h <= 1.0e-4` 时，`Grid2D::validate()` 返回 `Err(GridError2D::InvalidCellSize)`。
2. **联动保护行为**：
   - 该 `Grid` 下的所有直接子 `Tilemap` 层立即停止世界 Quad 提交、隐藏 Scene 网格线与画笔预览、拒绝起笔，并清空其派生的 `ComputedTileColliderChunks2D` 与 `SolidCellOutlines2D`；
   - 按键 `(grid_entity, layout, w.to_bits(), h.to_bits())` 去重记录一次 `InvalidGridCellSize` 诊断；恢复合法正值后自动清除诊断并恢复渲染、碰撞与编辑；
   - 手写非法 `.mscene.ron` 加载时保留作者原字段与全部子层格数据，绝不静默清空瓦片。

---

### 1.4 瓦片视觉 Quad 尺寸、底对齐高立面公式与锚点契约

为同时保证**矩形瓦片**、**简单地面菱形／六边形切片**与**高于地面格框的立柱／墙体／高塔瓦片**在零逐格附加参数下精确对齐，所有拓扑的视觉 Quad 在 Grid 局部空间按以下唯一闭式公式生成（不消费 `SpriteImportSettings` 的 `pixels_per_unit`、`pivot` 或 `border`）：

设有效 `Grid2D.cell_size = [w, h]`，格 `(x, y)` 的局部几何中心为 $(c_x, c_y) = \text{cell\_local\_center}(x, y)$：

1. **`GridLayout2D::Rectangular`（严格占满格框）**：
   $$Q_w = w, \quad Q_h = h, \quad [x_{\min}, x_{\max}] = [x \cdot w, (x + 1) \cdot w], \quad [y_{\min}, y_{\max}] = [y \cdot h, (y + 1) \cdot h]$$
2. **`Isometric`、`HexagonalPointyTop`、`HexagonalFlatTop`（水平居中占满 `w`，底边锚定 `c_y - h/2`，高立面沿 `+Y` 延伸）**：
   - **缺失／失效占位态**（渲染 Editor 洋红 `#FF00FF` 占位 Quad）：$Q_w = w,\; Q_h = h$；
   - **有效采样态**（源切片像素宽高为 $S_w = \text{rect\_px}[2] \ge 1,\; S_h = \text{rect\_px}[3] \ge 1$）：
     $$Q_w = w, \qquad Q_h = \max\!\left(h,\; w \cdot \frac{S_h}{S_w}\right)$$
   - **局部轴对齐包络与 `OrderedQuad` 提交参数**（父 `Grid` 世界矩阵为 $M$）：
     $$x_{\min} = c_x - \frac{w}{2}, \quad x_{\max} = c_x + \frac{w}{2}, \quad y_{\min} = c_y - \frac{h}{2}, \quad y_{\max} = c_y - \frac{h}{2} + Q_h$$
     $$\text{origin} = M \cdot (x_{\min},\; y_{\max},\; 0,\; 1)^\top, \quad \text{axis\_x} = M \cdot (Q_w,\; 0,\; 0,\; 0)^\top, \quad \text{axis\_y} = M \cdot (0,\; -Q_h,\; 0,\; 0)^\top$$
   - 例如 `Isometric` `[2.0, 1.0]` 下，`32 × 16` 地面菱形切片得 $Q_w = 2.0, Q_h = 1.0$ 居中铺满格框；`32 × 32` 立柱切片得 $Q_w = 2.0, Q_h = 2.0$，下半 `[c_y - 0.5, c_y + 0.5]` 严丝合缝贴合地面菱形，上半 `1.0` 单位垂直立起遮挡后排格。

---

### 1.5 历史矩形场景零差异兼容与归档演进契约

1. **RON 缺省兼容**：`SerializedGrid2D` 对 `layout` 与 `cell_size` 均保持 `#[serde(default)]`（缺省 `Rectangular`、`[1.0, 1.0]`）；旧 `.mscene.ron` 无论省略 `layout` 字段还是显式写 `layout: Rectangular` 均无损读取。
2. **二进制归档版本单调演进**：因 `SerializedGridLayout2D` 增加枚举变体改变了 `rkyv` 归档判别式布局，实现合入主线时按实际合入基线单调递增 `SCENE_SCHEMA_VERSION` 与 `SCENE_BIN_MAGIC`（在当前 `v10 / MSCENE10` 之后递增，并在 `crates/me-scene/src/format/legacy/` 中保留无魔数 `v2` 及 `MSCENE03..MSCENE10` 的独立冻结解码器，将历史单变体 `LegacyGridLayout2D::Rectangular` 映射为 `GridLayout2D::Rectangular`）。
3. **矩形路径逐像素零退化**：当 `layout == GridLayout2D::Rectangular` 时，坐标拾取、块缓冲直提、`MergedRects / OutlinePolylines` 物理几何及既有 `assets/tilemap-grid/` 全部 26 项验收结果保持逐像素、逐事务 100% 不变。打开旧场景与 `Play / Stop` 不写盘，仅显式保存时写出新版本并保留原 `.meta` 侧车与 `AssetGuid`。

---

## 2. `Isometric` 等距网格正逆坐标变换、负坐标连续性与共享边界仲裁

### 2.1 连续晶格双射、格中心与无裂缝四顶点几何

设 `Grid2D` 有效且 `layout == GridLayout2D::Isometric`，`cell_size = [w, h]`。在 Grid 局部平面 $(p_x, p_y) \in \mathbb{R}^2$ 中引入沿右上递增的基向量 $\mathbf{e}_u = (\frac{w}{2}, \frac{h}{2})$ 与沿左上递增的基向量 $\mathbf{e}_v = (-\frac{w}{2}, \frac{h}{2})$：

1. **正向双射与格中心**：
   $$p_x = \frac{w}{2}(u - v), \qquad p_y = \frac{h}{2}(u + v), \qquad \det(J) = \frac{w h}{2} > 0$$
   整数格 `CellCoord { x, y }` 对应半开晶格正方形 $\Omega(x, y) = [x, x + 1) \times [y, y + 1)$，其晶格中心 $(x + 0.5, y + 0.5)$ 对应的局部平面中心为：
   $$\text{center}(x, y) = \left(\frac{w}{2}(x - y),\; \frac{h}{2}(x + y + 1)\right)$$
2. **逆时针（CCW）菱形四顶点与无裂缝共享求值函数**：
   依次取晶格整数角点 `V_bottom(x, y)` $\to$ `V_right(x + 1, y)` $\to$ `V_top(x + 1, y + 1)` $\to$ `V_left(x, y + 1)`。实现多边形线框与物理外轮廓时，**禁止**通过不同邻格各自的 `center ± offset` 浮点加减求取共享角点，必须将晶格整数角点 $(u_{\text{int}}, v_{\text{int}}) \in \mathbb{Z}^2$ 提升为 `i64` 代入同一纯函数：
   ```rust
   #[inline]
   pub fn iso_lattice_corner_local(u_int: i64, v_int: i64, [w, h]: [f32; 2]) -> [f32; 2] {
       let px = 0.5 * f64::from(w) * ((u_int - v_int) as f64);
       let py = 0.5 * f64::from(h) * ((u_int + v_int) as f64);
       [px as f32, py as f32]
   }
   ```
   保证在极端坐标 `(-1_048_576, 1_048_575)` 下零整数溢出，且汇交于同一晶格角点的相邻四格产出**逐比特一致（`f32::to_bits` 相等）**的顶点坐标。

### 2.2 逆向拾取、负坐标连续性与共享斜边／四格共顶点仲裁

1. **全程 `f64` 逆映射**：由 `GridGeometry2D` 的 `f64` 平面交点与无剪切仿射逆变换求得局部坐标 $(p_x, p_y) \in \mathbb{R}^2$，令 $w_{64} = \text{f64::from}(w),\; h_{64} = \text{f64::from}(h)$：
   $$u = \frac{p_x}{w_{64}} + \frac{p_y}{h_{64}}, \qquad v = \frac{p_y}{h_{64}} - \frac{p_x}{w_{64}}$$
2. **半开边界唯一归属与 `1e-12` 抗 ULP 负漂移吸附**：
   - 在半开约定 $[x, x + 1) \times [y, y + 1)$ 下：右下共享斜边 $(u \in (k, k+1), v = m)$ 归 `(k, m)`；左下共享斜边 $(u = k, v \in (m, m+1))$ 归 `(k, m)`；右上斜边归 `(k + 1, m)`；左上斜边归 `(k, m + 1)`；**四格共顶点 $(u = k, v = m)$ 唯一归属于以其作为下顶点 `V_bottom` 的格 `(k, m)`**（如原点 `(0, 0)` 唯一归属格 `(0, 0)`）。
   - 为消除旋转／非均匀缩放逆矩阵与线性加减在精确整数斜边 $u = k$ 上可能引入的 $10^{-16}$ 量级 1-ULP 负向舍入漂移，定义 `GRID_BOUNDARY_TIE_EPSILON = 1.0e-12`：
   ```rust
   pub const GRID_BOUNDARY_TIE_EPSILON: f64 = 1.0e-12;

   #[inline]
   pub fn floor_lattice_coord(t: f64) -> Option<i32> {
       if !t.is_finite() { return None; }
       let nearest = t.round();
       let floored = if (t - nearest).abs() < GRID_BOUNDARY_TIE_EPSILON { nearest } else { t.floor() };
       if floored < f64::from(CELL_MIN) || floored > f64::from(CELL_MAX) {
           return None;
       }
       Some(floored as i32)
   }
   ```
   正负象限穿过 $u = 0$、$v = 0$ 与负块接缝 $u = -16$ 时条带宽度恒为 $1$，无截断零点坍缩；越界点（如最大格右上外边界 $u = 1\_048\_576.0$）在转 `i32` 前安全返回 `None`。

---

## 3. 六边形网格数学、边界仲裁与邻接插值

### 3.1 正向几何、逆时针六顶点与欧氏负坐标奇偶性

> [!IMPORTANT]
> **欧氏商余铁律**：Rust 截断求余 `-1_i32 % 2 == -1`、截断整除 `-1_i32 / 2 == 0` 会破坏负奇行／负奇列的半格交错并导致负轴坐标坍缩。六边形全部正逆坐标与邻接计算**必须统一使用 `rem_euclid(2)` 与 `div_euclid(2)`**！

1. **尖顶六边形 `HexagonalPointyTop`（Odd-R 奇行右移）**：
   设 $p = y.\text{rem\_euclid}(2) \in \{0, 1\}$，局部格中心与 6 个逆时针（CCW）相对顶点为：
   $$\text{center}_x(x, y) = (x + 0.5 \cdot p) \cdot w, \qquad \text{center}_y(x, y) = 0.75 \cdot y \cdot h$$
   - `V0 = (0, +h/2)`（正上尖顶）、`V1 = (-w/2, +h/4)`（左上）、`V2 = (-w/2, -h/4)`（左下）、`V3 = (0, -h/2)`（正下尖顶）、`V4 = (+w/2, -h/4)`（右下）、`V5 = (+w/2, +h/4)`（右上）。
2. **平顶六边形 `HexagonalFlatTop`（Odd-Q 奇列上移）**：
   设 $q_{\text{par}} = x.\text{rem\_euclid}(2) \in \{0, 1\}$，局部格中心与 6 个逆时针（CCW）相对顶点为：
   $$\text{center}_x(x, y) = 0.75 \cdot x \cdot w, \qquad \text{center}_y(x, y) = (y + 0.5 \cdot q_{\text{par}}) \cdot h$$
   - `V0 = (+w/2, 0)`（正右尖顶）、`V1 = (+w/4, +h/2)`（右上）、`V2 = (-w/4, +h/2)`（左上）、`V3 = (-w/2, 0)`（正左尖顶）、`V4 = (-w/4, -h/2)`（左下）、`V5 = (+w/4, -h/2)`（右下）。

---

### 3.2 偏移坐标 `CellCoord` 与立方坐标 `CubeCoord` 全整数双射

定义全整数立方坐标 `CubeCoord { q: i32, r: i32, s: i32 }`（恒满足 $q + r + s = 0$）：

- **尖顶 `HexagonalPointyTop`（Odd-R ↔ Cube）**：
  $$q = x - y.\text{div\_euclid}(2), \quad r = y, \quad s = -q - r \qquad\Longleftrightarrow\qquad x = q + r.\text{div\_euclid}(2), \quad y = r$$
- **平顶 `HexagonalFlatTop`（Odd-Q ↔ Cube）**：
  $$q = x, \quad r = y - x.\text{div\_euclid}(2), \quad s = -q - r \qquad\Longleftrightarrow\qquad x = q, \quad y = r + q.\text{div\_euclid}(2)$$

当 `x, y ∈ [-1_048_576, 1_048_575]` 时，$|q|, |r| \le 1\_572\_864,\; |s| \le 3\_145\_728 \ll \text{i32::MAX}$；对外部未校验整数先在 `i64` 中运算再核对结果 `CellCoord::is_valid()`。

---

### 3.3 连续逆向拾取与零和微偏置确定性边界／三格交点仲裁

1. **连续轴向／立方坐标换算（`f64`）**：
   - 尖顶 `HexagonalPointyTop`：$r_f = \dfrac{4.0 \cdot p_y}{3.0 \cdot h},\quad q_f = \dfrac{p_x}{w} - 0.5 \cdot r_f,\quad s_f = -q_f - r_f$；
   - 平顶 `HexagonalFlatTop`：$q_f = \dfrac{4.0 \cdot p_x}{3.0 \cdot w},\quad r_f = \dfrac{p_y}{h} - 0.5 \cdot q_f,\quad s_f = -q_f - r_f$。
2. **零和确定性方向偏置舍入 `deterministic_cube_round`**：
   为消除共享边中点 $|dq| = |ds| = 0.5$ 在原点两侧因 `round()` 半值远离零产生的翻转，并唯一仲裁三格共顶点 $|dq| = |dr| = |ds| = \frac{1}{3}$ 三分平局，在舍入前施加零和常量偏置 $\boldsymbol{\epsilon} = (+10^{-8},\; +2 \times 10^{-8},\; -3 \times 10^{-8})$（在三条边法向上投影全非零，在最大合法坐标 $2^{22}$ 处仍 $> 20\text{ ULP}_{f64}$ 且 $< \frac{1}{4}\epsilon_{f32}$）：

   ```rust
   pub const HEX_CUBE_BIAS_Q: f64 =  1.0e-8;
   pub const HEX_CUBE_BIAS_R: f64 =  2.0e-8;
   pub const HEX_CUBE_BIAS_S: f64 = -3.0e-8;

   pub fn deterministic_cube_round(q_f: f64, r_f: f64, _s_f: f64) -> CubeCoord {
       let qb = q_f + HEX_CUBE_BIAS_Q;
       let rb = r_f + HEX_CUBE_BIAS_R;
       let sb = -qb - rb;

       let mut rq = qb.round() as i64;
       let mut rr = rb.round() as i64;
       let mut rs = sb.round() as i64;

       let dq = (rq as f64 - qb).abs();
       let dr = (rr as f64 - rb).abs();
       let ds = (rs as f64 - sb).abs();

       if dq > dr && dq > ds {
           rq = -rr - rs;
       } else if dr > ds {
           rr = -rq - rs;
       } else {
           rs = -rq - rr;
       }
       CubeCoord { q: rq as i32, r: rr as i32, s: rs as i32 }
   }
   ```
   在该规则下，每个六边形格严格拥有自身下半周 3 条开边与 2 个顶点（尖顶拥有 `W, SW, SE` 三边与 `V2, V3` 两顶点；平顶拥有 `SW, S, SE` 三边与 `V4, V5` 两顶点），全平面平移不变、无重叠、无漏格。

---

### 3.4 六向邻接、立方距离与跨块画笔插值契约

1. **六向邻接增量表**：
   - **尖顶 `HexagonalPointyTop`（$p = y.\text{rem\_euclid}(2)$）**：
     - 偶行 $p = 0$：`E(+1, 0)`、`NE(0, +1)`、`NW(-1, +1)`、`W(-1, 0)`、`SW(-1, -1)`、`SE(0, -1)`；
     - 奇行 $p = 1$：`E(+1, 0)`、`NE(+1, +1)`、`NW(0, +1)`、`W(-1, 0)`、`SW(0, -1)`、`SE(+1, -1)`。
   - **平顶 `HexagonalFlatTop`（$q_{\text{par}} = x.\text{rem\_euclid}(2)$）**：
     - 偶列 $q_{\text{par}} = 0$：`N(0, +1)`、`NE(+1, 0)`、`SE(+1, -1)`、`S(0, -1)`、`SW(-1, -1)`、`NW(-1, 0)`；
     - 奇列 $q_{\text{par}} = 1$：`N(0, +1)`、`NE(+1, +1)`、`SE(+1, 0)`、`S(0, -1)`、`SW(-1, 0)`、`NW(-1, +1)`。
   - **立方步数距离**：`cube_distance(a, b) = a.q.abs_diff(b.q).max(a.r.abs_diff(b.r)).max(a.s.abs_diff(b.s))`。六边形下脏邻域刷新收集「本格 + 6 个六向邻格」映射至 `16 × 16` 块去重失效。
2. **连续画笔插值与单事务撤销**：
   - `Rectangular` 与 `Isometric`：在整数 `CellCoord (x, y)` 上直接执行整数 Bresenham 插值；
   - `HexagonalPointyTop` 与 `HexagonalFlatTop`：**严禁在偏移坐标上跑二维 Bresenham**（会因奇偶错位产生断连跳格），统一在立方空间按 $N = \text{cube\_distance}(C_A, C_B)$ 执行 $i = 0 \dots N$ 等分线性插值 $t = i / N$，每步经同一 `deterministic_cube_round` 转回有效 `CellCoord`，保证相邻两格立方距离恒为 `1`。
   - 一次按下至释放仅提交 **1 条** `PatchTileCells` 原子事务；擦除使某块归零时即时释放空块，`Esc` 取消不污染 `scene_dirty` 或历史长度。

---

## 4. `16×16` 稀疏分块包围盒、画家序绘制排序与跨块条带归并合批

### 4.1 拓扑感知的非空块局部 AABB 与视锥剔除

非矩形块在局部空间不再对应轴对齐 `[16·cx·w, 16·(cx+1)·w]` 矩形（等距块局部 `X` 同时取决于 `cx - cy`，尖顶满块宽 `16.5w`，平顶满块高 `16.5h`，高立面瓦片向上延伸 $\Delta h_{\text{ext}} = Q_h - h \ge 0$）。对非空块占用格集合 $O(cx, cy) \ne \emptyset$：

1. **`me-ecs` 地面几何包络 `chunk_local_aabb`**：
   $$[x_{\min}, x_{\max}] = \left[\min_{c \in O}(c_x(c) - 0.5w),\; \max_{c \in O}(c_x(c) + 0.5w)\right], \quad [y_{\min}, y_{\max}] = \left[\min_{c \in O}(c_y(c) - 0.5h),\; \max_{c \in O}(c_y(c) + 0.5h)\right]$$
2. **`me-render` 视觉裁剪包络 `ChunkLocalAABB`**：将 $y_{\max}$ 扩展至 $\max_{c \in O}(c_y(c) - 0.5h + Q_h(c))$，四角经 `Grid.world_transform` 与相机 `view_proj` 投影至齐次裁剪空间，仅当四角同时位于同一裁剪半空间外侧时才整块剔除。平移或缩放相机不触发任何块几何重建（`uploaded_chunks == 0`）。

### 4.2 四拓扑层内画家序全序键与跨块条带归并合批

单张 `Tilemap` 在 `SceneRenderer` 世界保序流中继续按宏观键 `(sorting_layer_rank, order_in_layer, quantized_grid_world_z, hierarchy_order)` 与世界 `SpriteRenderer` 及粒子穿插排序。层内格序与跨块归并规则如下：

| `GridLayout2D` | 层内严格后前向全序键（越小越先绘制） | 块内预排条带缓存 `band_offsets` | 帧内可见块归并粒度与合批结果 |
| --- | --- | --- | --- |
| `Rectangular` | `(cy, cx, index)` | 整块 `1` 段持久 GPU 实例缓冲 | 按 `(cy, cx)` 顺序直提；同绑定页 `1` 次 Draw |
| `Isometric` | `(-(x as i64 + y as i64), x)` | `31` 条斜行 $d = lx + ly \in [0, 30]$（`[u16; 32]`） | 按 `(depth_key, first_x)` 归并非空斜行切片；同绑定页合并为 `1` 次实例 Draw |
| `HexagonalPointyTop` | `(-(y as i64), x)` | `16` 条整行 $ly \in [0, 15]$（`[u16; 17]`） | 按 `(-y, cx)` 归并非空行切片；同绑定页合并为 `1` 次实例 Draw |
| `HexagonalFlatTop` | `(-(2 * (y as i64) + (x.rem_euclid(2) as i64)), x)` | `32` 条半行 $s = 2\cdot ly + (lx \& 1)$（`[u16; 33]`） | 按 `(-(2y + parity), cx)` 归并非空半行切片；同绑定页合并为 `1` 次实例 Draw |

> **跨块同深度不交错定理**：在任意固定 `depth_key` 上，不同 `16 × 16` 块贡献的条带切片在 `x` 轴区间上严格不相交，按 `first_x` 整段拼接即 100% 等价于全层逐格排序，彻底消除等距跨块斜缝（如块 `(0, 0)` 的 `(15, 15)` 与块 `(0, 1)` 的 `(0, 16)`）及六边形奇偶错位缝的高立面遮挡反转，同时保持静态帧与纯相机移动帧零重排缓存。

---

## 5. `TilemapCollider2D` 与 `SolidCellOutlines2D` 菱形／六边形轮廓契约

### 5.1 默认 `MergedRects` 模式兼容矩阵（`me-physics` + `me-scene`）

`TilemapCollider2D::default()` 默认 `geometry_mode = MergedRects`。因等距 4 边形与六边形 6 边形无法由无旋转轴对齐矩形精确表达，规定以下无损兼容规则：

1. **`crates/me-physics/src/tilemap_contract.rs` 放行**：将 `TileChunkCollisionShape2D::build` 中折线分支从 `(Self::Polylines(rings), TileColliderGeometryMode::OutlinePolylines)` 放宽为 `(Self::Polylines(rings), _)`，同时保留矩形 `(Self::Rectangles(rectangles), TileColliderGeometryMode::MergedRects)` 分支不变。
2. **`crates/me-scene/src/tilemap_physics.rs` 派生策略**：
   - `Rectangular + MergedRects`：继续产出贪心合并轴对齐矩形 `Rectangles`；
   - `Rectangular + OutlinePolylines` 以及**所有 `Isometric` / `HexagonalPointyTop` / `HexagonalFlatTop`（无论作者 `geometry_mode` 为 `MergedRects` 或 `OutlinePolylines`）**：统一通过 §5.2 整数晶格半边对消算法产出闭合多边形环 `TileChunkCollisionShape2D::Polylines`（并同步写入 `SolidCellOutlines2D` 供 `ShadowCaster2D::TilemapSolidCells` 复用），**不篡改作者序列化的 `geometry_mode` 值**（Inspector 在非矩形 `MergedRects` 下展示非阻塞说明提示）。

### 5.2 整数晶格半边消去、鞍点拆环、共线合并与最小块唯一归属

1. **精确整数晶格键 `LatticeVertex(i64, i64)` 与有向边对偶表**：
   - `Isometric`：晶格键 `(u, v)`，4 条逆时针边 `(x,y)->(x+1,y)`［邻 `(x,y-1)`］、`(x+1,y)->(x+1,y+1)`［邻 `(x+1,y)`］、`(x+1,y+1)->(x,y+1)`［邻 `(x,y+1)`］、`(x,y+1)->(x,y)`［邻 `(x-1,y)`］，经 `iso_lattice_corner_local` 映射坐标。
   - `HexagonalPointyTop`（$p = y.\text{rem\_euclid}(2)$）：步长 $(0.5w, 0.25h)$ 的整数键 `(u_2, v_4)`，6 个顶点依次为 `(2x+p, 3y-2)`、`(2x+p+1, 3y-1)`、`(2x+p+1, 3y+1)`、`(2x+p, 3y+2)`、`(2x+p-1, 3y+1)`、`(2x+p-1, 3y-1)`，对偶六邻格同 §3.4.1。
   - `HexagonalFlatTop`（$q = x.\text{rem\_euclid}(2)$）：步长 $(0.25w, 0.5h)$ 的整数键 `(u_4, v_2)`，6 个顶点依次为 `(3x-1, 2y+q-1)`、`(3x+1, 2y+q-1)`、`(3x+2, 2y+q)`、`(3x+1, 2y+q+1)`、`(3x-1, 2y+q+1)`、`(3x-2, 2y+q)`，对偶六邻格同 §3.4.1。
2. **跨块共享内边对消、鞍点防自交与 `i64` 叉积共线合并**：
   - 若跨块查询对偶邻格同为有效 `SolidCell`，直接丢弃该共享半边；
   - 等距对角实心格交汇于度数为 `4` 的鞍点时，入边优先连接同属本格的下一条逆时针出边，拆分为两个互不自交的简单闭合环（外轮廓 CCW，内孔洞 CW）；
   - 相邻三晶格点满足精确 `i64` 叉积 `== 0` 时消去中间冗余点（跨越多块的等距连续斜坡合并为单条无内部节点的平滑直线段！）。
3. **最小 `(chunk_y, chunk_x)` 唯一归属与跨块零卡边事件连续性**：
   - 每个闭合环 $R$ 唯一归属于其贡献实心格中 `(y.div_euclid(16), x.div_euclid(16))` 字典序最小的所有者块 `[cx^*, cy^*]`，其余被跨越分块不重复注册该环；未变化环严格保持原单调 `revision` 不变。
   - 全层分块碰撞体统一映射至同一 `tilemap_entity` 并维护 `(Entity, Entity)` 接触引用计数：刚体沿跨块菱形斜坡或六边形走廊滑行时，全程零内部卡边弹跳，首次接触仅触发 **`1` 次 `CollisionEnter2D`**，跨块滑行期间 **`CollisionExit2D == 0`**。

---

## 6. 原创验收夹具、量化真值表与双端无窗口复现

### 6.1 原创验收夹具包（`assets/tilemap-topologies/`）

所有场景、源纹理、`*.tile.ron` 与 `*.spriteatlas.ron` 均配对固定 GUID 的 `.meta` 侧车并通过 `npm run check:asset-meta`（所有有效瓦片颜色严格避开 Editor 故障诊断洋红色 `#FF00FF`）：

- **统一相机与像素标定**：`MainCamera2D` 位于 `(0.0, 0.0, 10.0)` 朝 `-Z`，正交 `orthographic_size: 5.625`，纯黑清屏 `#000000`；离屏尺寸 **`320 × 180`**，可视域 `[-10.0, +10.0] × [-5.625, +5.625]`，精确满足 **`1.0` 世界单位 = `16 px`**，连续屏幕映射为 $s_x = 160 + 16(w_x - c_{\text{cam},x}),\; s_y = 90 - 16(w_y - c_{\text{cam},y})$。
- **程序化无渗色切片纹理（`Nearest`, `PPU = 16`, `srgb = true`，多边形外 `alpha = 0`）**：
  1. `Textures/IsoSwatches.png`（`256 × 32`）：切片 `1..=6` 为 `32 × 16` 地面菱形（`IsoRed #FF0000`、`IsoBlue #0000FF`、`IsoGreen #00FF00`、`IsoYellow #FFFF00`、`IsoCyan #00FFFF`、`IsoSolidGreen #00FF00`），满足 $|2 t_x - 31| + 2|2 t_y - 15| \le 32$；切片 `7..=8` 为 `32 × 32` 高立面柱体（`IsoTallCyan #00FFFF`、`IsoTallAmber #FF8800`）。
  2. `Textures/HexSwatches.png`（`160 × 64`）：第 1 行切片 `11..=15` 为 `32 × 32` 尖顶六边形（`HexPointyRed #FF0000`、`HexPointyGreen #00FF00`、`HexPointyBlue #0000FF`、`HexPointyYellowSolid #FFFF00`、`HexPointyOrange #FF8800`，满足 $|2 t_x - 31| + 2|2 t_y - 31| \le 64$）；第 2 行切片 `21..=24` 为 `32 × 32` 平顶六边形（`HexFlatRedSolid #FF0000`、`HexFlatGreen #00FF00`、`HexFlatCyan #00FFFF`、`HexFlatYellow #FFFF00`，满足 $2|2 t_x - 31| + |2 t_y - 31| \le 64$）。
  3. `Textures/WhiteMarker.png`（`8 × 8` 纯白 `#FFFFFF`）供世界 `SpriteRenderer` 层间穿插校验；`Topologies.spriteatlas.ron`（`max_page_size: 2048, padding_px: 2`）收录上述全部瓦片切片。
- **两套主场景布局**：
  1. **`scenes/Isometric.mscene.ron`**（`IsoGrid` `layout: Isometric, cell_size: (2.0, 1.0)`）：
     - `StrokeLayer`（`order: -2`）：初态空层，供跨 4 块画笔拖绘、擦除与保存重开测试；
     - `Base`（`order: -1`，共 **19 格、8 个非空块**：默认视口下 `(-1,-1), (-1,0), (0,-1), (0,0)` **4 块可见**，`(-2,-1), (-1,1), (0,1), (20,0)` **4 块剔除**）：含四象限原点十字簇 `(0,0)` 红 / `(-1,0)` 蓝 / `(0,-1)` 绿 / `(-1,-1)` 黄、块内高立面遮挡对 `(1,2)` 红 vs `(1,1)` 琥珀、跨块斜缝遮挡对 A `(0,2)` 红 vs `(-1,2)` 青、跨块斜缝遮挡对 B `(2,0)` 红 vs `(2,-1)` 青、北侧跨块簇 `(0,16)/(-1,16)/(15,16)/(15,15)/(14,15)/(15,14)`、远负格 `(-17,-1)` 青、远东剔除格 `(320,0)` 红及 `(-3,0)` 蓝；
     - `SpriteOverBase` / `SpriteUnderWall`（`order: 0`）：分别位于 `(-3.0, -1.0)` 与 `(+4.0, -0.5)`；
     - `SlopeWalls`（`order: +1`，默认 `TilemapCollider2D { geometry_mode: MergedRects, friction: 0.0, restitution: 0.0 }`）：在跨块格 `(-2,-3), (-1,-3), (0,-3), (1,-3)` 铺设 `IsoSolidGreen`，共线合并为归属最小块 `(-1, -1)` 的单条 4 顶点斜坡闭合环，上方放置无渲染动态球 `SlopeBall` `(3.3211, 0.1078)` 沿斜坡跨块滑行。
  2. **`scenes/Hexagonal.mscene.ron`**：
     - 左侧 `PointyGrid` `(0.0, 0.0)`（`layout: HexagonalPointyTop, cell_size: (2.0, 2.0)`）：含空层 `PointyStrokeLayer`（`order: -2`）与主层 `PointyBase`（`order: -1`，带 `TilemapCollider2D`，共 **8 格、5 个非空块**：3 块可见、2 块剔除），放置偶行 `(0,0)` 红、正奇行 `(0,1)` 绿、负奇行 `(0,-1)` 蓝、远负奇行 `(-17,-1)` 橙 `#FF8800`、远东剔除格 `(320,0)` 红，以及跨块 3 格实心黄走廊 `(-2,-2), (-1,-2), (0,-2)`（合并为归属 `(-1, -1)` 的单条 14 顶点闭合环，配动态球 `CorridorBall` 与上层 `SpriteOverHex`）；
     - 右侧 `FlatGrid` `(6.0, 0.0)`（`layout: HexagonalFlatTop, cell_size: (2.0, 2.0)`）：子层 `FlatBase`（`order: +1`，带 `TilemapCollider2D`）放置偶列 `(0,0)` 实心红、正奇列 `(1,0)` 绿、负奇列跨块格 `(-1,0)` 青与北邻 `(0,1)` 黄。

---

### 6.2 量化验收真值总表（拾取／跨块画笔／双端像素）

#### 表 A：正负坐标与共享边界／共顶点点击拾取真值表（单位 Grid + 非单位 TRS Grid 双重校验）

非单位变换固定为平移 `(4.0, -3.0, 0.0)` + 绕 Z 逆时针旋转 `+90°` + 非均匀缩放 `(1.5, 2.0, 1.0)`（$w_x = 4.0 - 2.0 p_y,\; w_y = -3.0 + 1.5 p_x$；零宽共享边界点由实际 `DMat4::from(grid_world)` 精确前向变换生成后逆向拾取）：

| 编号 | 拓扑与几何位置说明 | 单位局部坐标 `(px, py)` | 非单位世界坐标 `(wx, wy)` | 连续晶格／立方坐标 | 唯一预期命中 `CellCoord` | `(ChunkCoord, index)` |
| --- | --- | --- | --- | --- | --- | --- |
| `A1-01..04` | `Isometric` 四象限格心 `(0,0) / (-1,0) / (0,-1) / (-1,-1)` | `(0,0.5) / (-1,0) / (1,0) / (0,-0.5)` | `(3,-3) / (4,-4.5) / (4,-1.5) / (5,-3)` | `(±0.5, ±0.5)` | `(0,0) / (-1,0) / (0,-1) / (-1,-1)` | `(0,0):0 / (-1,0):15 / (0,-1):240 / (-1,-1):255` |
| `A1-05..06` | `Isometric` 跨块格心 `(-17,-1)` / `(16,-1)` | `(-16,-8.5)` / `(17,8.0)` | `(21,-27)` / `(-12,22.5)` | `(-16.5,-0.5)` / `(16.5,-0.5)` | `(-17,-1)` / `(16,-1)` | `((-2,-1),255)` / `((1,-1),240)` |
| `A1-07..10` | `Isometric` `(0,0)` 四条共享斜边中点（右下／左下／右上／左上） | `(0.5,0.25) / (-0.5,0.25) / (0.5,0.75) / (-0.5,0.75)` | `(3.5,-2.25) / (3.5,-3.75) / (2.5,-2.25) / (2.5,-3.75)` | `(0.5,0) / (0,0.5) / (1,0.5) / (0.5,1)` | **`(0,0)` / `(0,0)` / `(1,0)` / `(0,1)`** | `(0,0):0 / 0 / 1 / 16` |
| `A1-11..13` | `Isometric` 四格共顶点（原点／负块缝 `(-16,0)`／正块缝 `(16,0)`） | `(0,0)` / `(-16,-8)` / `(16,8)` | `(4,-3)` / `(20,-27)` / `(-12,21)` | `(0,0)` / `(-16,0)` / `(16,0)` | **`(0,0)` / `(-16,0)` / `(16,0)`** | `(0,0):0 / (-1,0):0 / (1,0):0` |
| `A2-01..06` | `PointyTop` 正负奇偶与跨块格心 `(0,0)/(0,1)/(0,-1)/(-1,-2)/(-17,-1)/(16,2)` | `(0,0)/(1,1.5)/(1,-1.5)/(-2,-3)/(-33,-1.5)/(32,3)` | `(4,-3)/(1,-1.5)/(7,-1.5)/(10,-6)/(7,-52.5)/(-2,45)` | 精确整数 `CubeCoord` | 同左 6 格 | `(0,0):0 / 16 / (0,-1):240 / (-1,-1):239 / (-2,-1):255 / (1,0):32` |
| `A2-07..10` | `PointyTop` 共享边中点（东竖边／西竖边／东北斜边／西南斜边） | `(1,0) / (-1,0) / (0.5,0.75) / (-0.5,-0.75)` | `(4,-1.5) / (4,-4.5) / (2.5,-2.25) / (5.5,-3.75)` | `(±0.5,0,∓0.5)` / `(0,±0.5,∓0.5)` | **`(1,0)` / `(0,0)` / `(0,1)` / `(0,0)`** | `(0,0):1 / 0 / 16 / 0` |
| `A2-11..14` | `PointyTop` 三格共顶点 `V5(1,0.5)` / `V0(0,1)` / `V3(0,-1)` / 负块缝 `(-33,-0.5)` | `(1,0.5) / (0,1) / (0,-1) / (-33,-0.5)` | `(3,-1.5) / (2,-3) / (6,-3) / (5,-52.5)` | `(1/3,1/3,-2/3)` 等 | **`(0,1)` / `(0,1)` / `(0,0)` / `(-16,0)`** | `(0,0):16 / 16 / 0 / (-1,0):0` |
| `A3-01..06` | `FlatTop` 正负奇偶与跨块格心 `(0,0)/(1,0)/(-1,0)/(-2,-1)/(-17,-1)/(16,0)` | `(0,0)/(1.5,1)/(-1.5,1)/(-3,-2)/(-25.5,-1)/(24,0)` | `(4,-3)/(2,-0.75)/(2,-5.25)/(8,-7.5)/(6,-41.25)/(4,33)` | 精确整数 `CubeCoord` | 同左 6 格 | `(0,0):0 / 1 / (-1,0):15 / (-1,-1):254 / (-2,-1):255 / (1,0):0` |
| `A3-07..14` | `FlatTop` 北南平边／东北西南斜边／三格共顶点 `V0,V1,V4`／负块缝 `(-25,0)` | `(0,1)/(0,-1)/(0.75,0.5)/(-0.75,-0.5)/(1,0)/(0.5,1)/(-0.5,-1)/(-25,0)` | 对应 TRS 变换点 | 半值与 `±1/3` 平局点 | **`(0,1)/(0,0)/(1,0)/(0,0)/(1,0)/(0,1)/(0,0)/(-17,0)`** | `(0,0):16/0/1/0/1/16/0/(-2,0):15` |

#### 表 B：跨块画笔拖绘、擦除回收与保存重开真值表

| 验证项 | `Isometric` 空层 `StrokeLayer`：`(-17, -1) → (16, -1)` | `HexagonalPointyTop` 空层 `PointyStrokeLayer`：`(-17, -1) → (16, 2)` |
| --- | --- | --- |
| **插值轨迹与总格数** | 晶格整数 Bresenham，共 **`34` 格**（`y = -1, x ∈ -17..=16`） | 立方等分线性插值 `N = 34`，共 **`35` 格**严格六向连通：`(-17,-1)..=(-12,-1)`、`(-11,0)..=(-1,0)`、`(-1,1)`、`(0,1)..=(10,1)`、`(11,2)..=(16,2)` |
| **单笔提交与块分布** | 新增 **`1` 条** `PatchTileCells`，分配 **`4` 个块**：`(-2,-1)[1格]`、`(-1,-1)[16格]`、`(0,-1)[16格]`、`(1,-1)[1格]` | 新增 **`1` 条** `PatchTileCells`，分配 **`5` 个块**：`(-2,-1)[1格]`、`(-1,-1)[5格]`、`(-1,0)[12格]`、`(0,0)[16格]`、``(1,0)[1格]`` |
| **`Undo / Redo` 与擦除回收** | `1` 次 `Undo` 释放全部 `4` 块；`Redo` 恢复 `4` 块 `34` 格；擦除 `(16,-1)` 立即回收块 `(1,-1)`（剩 `3` 块 `33` 格）；重复擦空格与中途 `Esc` 零历史零脏标 | `1` 次 `Undo` 释放全部 `5` 块；`Redo` 恢复 `5` 块 `35` 格；擦除 `(16,2)` 立即回收块 `(1,0)`（剩 `4` 块 `34` 格）；重复擦空格与中途 `Esc` 零历史零脏标 |
| **保存重开幂等性** | 保存 `.mscene.ron` 与 `.mscene.bin` 重开保持 `3` 块 `33` 格，二次保存 SHA-256 逐字节恒等 | 保存 `.mscene.ron` 与 `.mscene.bin` 重开保持 `4` 块 `34` 格，二次保存 SHA-256 逐字节恒等 |

#### 表 C：Editor Game 与独立 `me-player` 离屏 `320 × 180` 像素采样真值表

源图采样（`source`）、`me-cli cook` 图集采样（`atlas`）与缺页回退采样（`missing-page`）在全部采样点逐通道 100% 相等（全图 RGBA 差异像素数 `== 0`）：

| 编号 | 场景与相机位置 | 像素坐标 `(px, py)` | 预期 `#RRGGBB` | 断言的拓扑、跨块保序与奇偶语义 |
| --- | --- | --- | --- | --- |
| `C1-01..04` | `Isometric` 默认 `(0, 0, 10)` | `(160,82) / (144,90) / (176,90) / (160,98)` | `#FF0000 / #0000FF / #00FF00 / #FFFF00` | 四象限跨块十字簇 `(0,0) / (-1,0) / (0,-1) / (-1,-1)` 中心 |
| `C1-05..06` | `Isometric` 默认 `(0, 0, 10)` | `(138, 58)` / `(152, 58)` | `#FF0000` / `#FF8800` | 块 `(0,0)` 内后方 `(1,2)` 露红与前方高立面 `(1,1)` 琥珀覆盖 |
| `C1-07..08` | `Isometric` 默认 `(0, 0, 10)` | `(134, 66)` / `(120, 66)` | `#FF0000` / `#00FFFF` | **跨块遮挡 A**：块 `(-1,0)` 前景高立面 `(-1,2)` 覆盖块 `(0,0)` 后方 `(0,2)` |
| `C1-09..10` | `Isometric` 默认 `(0, 0, 10)` | `(186, 66)` / `(200, 66)` | `#FF0000` / `#00FFFF` | **跨块遮挡 B**：块 `(0,-1)` 前景高立面 `(2,-1)` 覆盖块 `(0,0)` 后方 `(2,0)` |
| `C1-11..13` | `Isometric` 默认 `(0, 0, 10)` | `(112,106) / (224,98) / (128,114)` | `#FFFFFF / #00FF00 / #FF0000`（保存后） | 世界 `Sprite` 上下层穿插及 `StrokeLayer (-3,-1)` 画笔落盘结果 |
| `C1-14..16` | `Isometric` 相机移至 `(-16,-8.5)` / `(-16.5,8.25)` / `(0,15.5)` | `(160,90)` / `(174,86)&(162,86)` / `(152,90)&(168,90)` | `#00FFFF` / `#FF0000&#00FFFF` / `#00FFFF&#FF8800` | 远负块 `(-17,-1)`、北侧跨块缝与四块角接缝保序（全程 `uploaded_chunks == 0`） |
| `C2-01..04` | `Hexagonal` 默认 `(0, 0, 10)` | `(160,90) / (176,66) / (176,114) / (144,114)` | `#FF0000 / #00FF00 / #0000FF / #000000` | 尖顶偶行 `(0,0)`、正奇行 `(0,1)`、**负奇行 `(0,-1)` 右移 `+16px` 蓝**及误用 `%2` 左移黑屏哨兵 |
| `C2-05..07` | `Hexagonal` 默认 `(0, 0, 10)` | `(128,138) / (160,138) / (96,138)` | `#FFFF00 / #FFFF00 / #FFFFFF` | 尖顶跨块实心走廊 `(-1,-2)`、`(0,-2)` 与 `SpriteOverHex` 穿插覆盖 |
| `C2-08..12` | `Hexagonal` 默认 `(0, 0, 10)` | `(256,90) / (280,74) / (232,74) / (232,106) / (256,58)` | `#FF0000 / #00FF00 / #00FFFF / #000000 / #FFFF00` | 平顶偶列 `(0,0)`、正奇列 `(1,0)`、**负奇列 `(-1,0)` 上移 `+16px` 青**、误用 `%2` 下移黑屏哨兵与北邻 `(0,1)` |
| `C2-13..14` | `Hexagonal` 默认保存后 / 移至 `(-33,-1.5)` | `(64, 90)` / `(160, 90)` | `#FF0000` / `#FF8800` | `PointyStrokeLayer (-3,0)` 画笔保存红与远负奇行 `(-17,-1)` 橙（避开 `#FF00FF` 诊断色） |

---

### 6.3 Editor／Player 双端无窗口复现脚本

所有验证产物仅输出至 `tmp/docs-artifacts/testing-batches/tilemap-topologies/` 独立运行子目录（覆盖表 A 82 次拾取、表 B 跨块画笔与撤销重开、表 C 双端像素与源图／图集／缺页零差异、`SlopeBall` 与 `CorridorBall` 跨块滑行 `CollisionEnter2D == 1 && CollisionExit2D == 0`、`missing-tile / missing-slice` 洋红占位与 Player 预检退出码，以及 `assets/tilemap-grid/` 历史矩形 26 项零退化回归）：

```powershell
$ErrorActionPreference = 'Stop'
$base = 'tmp/docs-artifacts/testing-batches/tilemap-topologies'
$run = Join-Path $base ([guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Force -Path $run | Out-Null

function Invoke-CheckedNative {
    param([string]$Exe, [string[]]$Arguments)
    & $Exe @Arguments 2>&1
    if ($LASTEXITCODE -ne 0) { throw "$Exe exited with code $LASTEXITCODE" }
}

Invoke-CheckedNative -Exe 'python' -Arguments @('scripts/check-arch.py')
Invoke-CheckedNative -Exe 'npm'    -Arguments @('run', 'check:asset-meta')
Invoke-CheckedNative -Exe 'cargo'  -Arguments @('build', '--locked', '--release', '-p', 'me-cli', '-p', 'me-editor', '-p', 'me-player')

$cli    = '.\target\release\me-cli.exe'
$editor = '.\target\release\me-editor.exe'
$player = '.\target\release\me-player.exe'
Get-FileHash -Algorithm SHA256 $cli, $editor, $player | Tee-Object -FilePath "$run/hashes.txt"

Invoke-CheckedNative -Exe $editor -Arguments @('--nographics', '--verify-tilemap-topologies', "$run/editor") |
    Tee-Object -FilePath "$run/editor-topologies.log"

$project  = "$run/editor/project"
$isoScene = 'assets/tilemap-topologies/scenes/Isometric.mscene.ron'
$hexScene = 'assets/tilemap-topologies/scenes/Hexagonal.mscene.ron'

function Invoke-PlayerCapture {
    param([string]$ProjectDir, [string]$ScenePath, [string]$Label, [int]$W = 320, [int]$H = 180, [switch]$ExpectFailure)
    $png = "$run/$Label.png"
    & $player --project $ProjectDir --scene $ScenePath --width $W --height $H --headless-capture $png 2>&1 |
        Tee-Object -FilePath "$run/$Label.log"
    $code = $LASTEXITCODE
    if ($ExpectFailure) {
        if ($code -eq 0 -or (Test-Path -LiteralPath $png)) {
            throw "$Label expected non-zero startup exit and no PNG, got exit=$code"
        }
    } elseif ($code -ne 0 -or -not (Test-Path -LiteralPath $png)) {
        throw "$Label failed with exit=$code or missing $png"
    }
}

Invoke-PlayerCapture -ProjectDir $project -ScenePath $isoScene -Label 'iso-source'
Invoke-PlayerCapture -ProjectDir $project -ScenePath $hexScene -Label 'hex-source'

Invoke-CheckedNative -Exe $cli -Arguments @('cook', $project) | Tee-Object -FilePath "$run/cook.log"

Invoke-PlayerCapture -ProjectDir $project -ScenePath $isoScene -Label 'iso-atlas'
Invoke-PlayerCapture -ProjectDir $project -ScenePath $hexScene -Label 'hex-atlas'

Invoke-PlayerCapture -ProjectDir "$run/editor/missing-tile/project"  -ScenePath $isoScene -Label 'missing-tile'  -ExpectFailure
Invoke-PlayerCapture -ProjectDir "$run/editor/missing-slice/project" -ScenePath $hexScene -Label 'missing-slice' -ExpectFailure
Invoke-PlayerCapture -ProjectDir "$run/editor/missing-page/project"  -ScenePath $isoScene -Label 'iso-missing-page'
Invoke-PlayerCapture -ProjectDir "$run/editor/missing-page/project"  -ScenePath $hexScene -Label 'hex-missing-page'

Invoke-CheckedNative -Exe $editor -Arguments @('--nographics', '--verify-tilemap-editor', "$run/rect-editor") |
    Tee-Object -FilePath "$run/rect-editor.log"
Invoke-PlayerCapture -ProjectDir "$run/rect-editor/project" -ScenePath 'assets/tilemap-grid/scenes/Main.mscene.ron' -Label 'rect-player'
```
