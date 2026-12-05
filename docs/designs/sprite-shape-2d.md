# 2D 样条精灵形状规格（`SpriteShape2D`：闭合样条、凹轮廓填充与精灵铺边）

- **任务编号**：`task_8cf6737a`
- **目标状态**：可实现、可回归、双端（`Editor` + `Player`）逐像素一致的正式工程规格
- **写作标准**：ASD-STE100（主动语态、短句、单句单规则、术语唯一、闭式方程与有界值域）
- **核对源码基线**：`scripts/check-arch.py`、`scripts/check-frost-asset-meta.py`、`crates/me-base/src/{id.rs, shadow_2d.rs, sprite_geometry.rs}`、`crates/me-asset/src/{meta.rs, sprite_atlas.rs, sprite_atlas/packing.rs}`、`crates/me-gpu/src/{ordered_quad.rs, projected_quad.rs, ordered_quad/stream.rs, ordered_quad.wgsl}`、`crates/me-render/src/{sprite_pass.rs, sprite_assets.rs, frame_2d.rs, pixel_perfect.rs}`、`crates/me-scene/src/{format.rs, transaction.rs}`（当前基线 `SCENE_SCHEMA_VERSION = 19`）、`crates/me-editor/src/{controls.rs, lighting_2d_input.rs, lighting_2d_gizmos.rs, scene_ops.rs}`、`crates/me-player/src/{main.rs, presentation.rs}`
- **关联前置规格**：`docs/designs/asset-reference-inspector.md`、`docs/designs/prefab-instance-overrides.md`

---

## 1. 模块分层、架构红线与作者数据模型

### 1.1 跨 Crate 无环依赖拓扑与静态门禁

本规格在现有 2D 世界渲染管线之上新增对标 Unity `SpriteShapeController` 的闭合样条地形与场景装饰能力。实现代码必须通过 `python scripts/check-arch.py` 全部静态门禁：

1. **物理零 ECS 隔离**：`me-base` 与 `me-gpu` 禁止直接或间接依赖 `me-ecs` 或 `me-app`。
2. **热路径零 `serde_json`**：`me-base`、`me-gpu`、`me-render` 的源码与 `Cargo.toml` 禁止引入 `serde_json`。
3. **单文件行数上限**：架构检查范围内新增的 `.rs` 文件均须 `<= 600` 行，并遵守 §1.2 的模块预算。全部适用文件均须 `<= 1000` 行，脚本定义的更严路径上限继续生效。候选必须有 `0` 架构错误，按仓库相对路径与同基线比较，新增行数告警路径必须为 `0`。既有行数告警逐路径记录基线与候选行数，包含本功能触及的路径。
4. **核心纯净与单设备纪律**：`crates/me-*` 禁止出现遗留域符号；仅 `me-gpu` 允许持有 GPU 设备初始化。

#### 同基线架构复审

1. 固定候选提交，以及它最后一次同步时实际纳入的主线父提交。`task_13f171e4` 的回执候选为 `d6e4236f`，同基线为 `c85ba26`（`git rev-parse 'e78990c^2'`）。后续候选同步后，重新固定这对提交。
2. 用 `git archive --format=zip -o <归档文件> <提交> crates scripts/check-arch.py` 分别导出到 `tmp/docs-artifacts/` 下的独立临时目录。核对 `git diff --exit-code <基线> <候选> -- scripts/check-arch.py`，确保两侧使用相同检查规则。分别从两份快照根目录执行 `python scripts/check-arch.py`，保留各自日志和退出码。两次均须退出 `0` 且无 `ERROR:`。
3. 从各自的 `WARN: [file-size]` 项提取反引号中的仓库相对路径，按路径去重，计算候选告警路径集合减去基线告警路径集合，结果必须为空。交集逐路径列出两侧行数，记录已消除的路径。用 `git diff --no-renames --diff-filter=A --name-only <基线> <候选> -- 'crates/*/src/*.rs'` 枚举新增路径，核对每个文件 `<= 600` 行。按检查脚本的扫描范围核对全量文件硬上限。完成后清理导出的临时快照。

```mermaid
flowchart LR
    Base["me-base\nspline_shape_2d.rs\n(零 ECS / 零 serde_json)"]
    Asset["me-asset\nSprite / SpriteAtlas / 引用图\n(零 ECS)"]
    Gpu["me-gpu\nWorldProjectedTriangle 批次提交\n(零 ECS / 零 serde_json)"]
    Render["me-render\nSpriteShape2D 组件 / 双级缓存 /\n画家序合批与 2D 受光"]
    Scene["me-scene\nRON + rkyv 升版 /\nTransactionLog 原子撤销"]
    Editor["me-editor\nInspector / 样条切线 Gizmo /\n红虚线自交告警与无头校验"]
    Player["me-player\n启动预检 / 无头抓帧与安全回退"]

    Base --> Gpu
    Base --> Render
    Base --> Scene
    Asset --> Render
    Gpu --> Render
    Render --> Scene
    Scene --> Editor
    Scene --> Player
    Render --> Editor
    Render --> Player
```

### 1.2 分模块职责与代码行数预算

现有多个宿主文件已接近行数上限（如 `crates/me-editor/src/controls.rs` 当前 `999` 行、`crates/me-scene/src/transaction.rs` 当前 `803` 行、`crates/me-editor/src/scene_ops.rs` 当前 `803` 行、`crates/me-scene/src/format.rs` 当前 `559` 行、`crates/me-gpu/src/ordered_quad.rs` 当前 `540` 行）。实现时禁止向上述大文件直接堆叠业务函数，必须按下表切分独立子模块：

| Crate | 新增／修改模块路径 | 行数硬预算 | 核心职责边界 |
| :--- | :--- | :---: | :--- |
| `me-base` | 新增 `crates/me-base/src/spline_shape_2d.rs`（超 `480` 行时拆出私有子模块 `spline_shape_2d/{sampling.rs, stroke.rs}`） | 每文件 `<= 480` 行 | **独立于 `shadow_2d.rs` 的 `64` 顶点上限**。定义 `SplineControlPoint2D`、`SplineTangentMode`、`SplineShapeParams2D`、`SplineShapeError` 与 `PreparedSplineShape2D`；在 `f64` 下执行直线与三次贝塞尔误差二分采样（整环上限 `512` 点）、微短边去重、自交与 `180°` 折返检测、锚定 $q_0$ 的 CCW 绕向归一、无 T 型裂缝耳切填充（精确 $M - 2$ 个基底三角形）及 `ExactMiter`／`InnerClampedMiter`／`Bevel` 铺边条带构建。 |
| `me-gpu` | 扩展 `crates/me-gpu/src/projected_quad.rs` 与 `ordered_quad/{primitive,stream}.rs`；`ordered_quad.rs` 挂载绘制变体 | 每文件 `<= 580` 行 | 公开 `WorldProjectedTriangle`，复用含法线字段的 `208` 字节 `ProjectedTriangleInstance`、现有 `vs_projected` 与 `fs_main`（`.wgsl` 零差异）、`BindlessTextureTable`、`NEAREST_TEXEL`、`uv_clamp` 与 `LightMap2D` 切片采样。在同一个画家序 Pass 内与普通 `OrderedQuad` 原序交错提交。 |
| `me-render` | 新增 `crates/me-render/src/sprite_shape_2d.rs` 与 `sprite_shape_pass.rs`；轻量接线 `frame_2d.rs` 与 `sprite_pass.rs` | 每文件 `<= 450` 行 | 定义持久化 ECS 组件 `SpriteShape2D`；执行局部网格 Sutherland-Hodgman 裁剪平铺 UV 与铺边双模式连续弧长 UV；维护与图集页坐标解耦的两级缓存；接入 `World2dOrder`、`LightMode2D`、`PixelPerfectCamera2D` 及按 `(Entity, SplineShapeError)` 去重的单次告警集。 |
| `me-scene` | 新增 `crates/me-scene/src/sprite_shape_transaction.rs`、`format/legacy/v{N}.rs`、`format/sprite_shape_2d_tests.rs`；`format.rs` 与 `transaction.rs` 仅挂单行委托 | `sprite_shape_transaction.rs <= 260` 行；`v{N}.rs <= 140` 行 | 挂载 `EntityRecord.sprite_shape_2d`（`None` 时省略输出，保证旧场景 `0` 字节 diff）；执行参数化 `N -> N + 1`（`MSCENE{N:02} -> MSCENE{N+1:02}`）二进制归档升版；接入资产引用图与 Prefab 实例覆写；实现 `Spawn/Add/Update/RemoveSpriteShape2D` 原子撤销重做与跨删除实体重绑。 |
| `me-editor` | 新增 `crates/me-editor/src/sprite_shape_gizmo.rs`、`inspector_sprite_shape_2d.rs`、`headless_sprite_shape_2d.rs` | 分别 `<= 420`、`<= 380`、`<= 360` 行；`controls.rs` **净增 `0` 行** | 提供双创建入口、`200px` 窄栏自适应 Inspector、Scene 2D 控制点与双切线拖拽、De Casteljau 中点无变形插点、`Delete` 保底 `3` 点禁删、`#F04D58` 红色虚线自交告警、`Play/Stop` 100% 状态还原及 `--nographics --verify-sprite-shape-2d` 无头验收器。 |
| `me-player` | 扩展 `crates/me-player/src/presentation.rs`（及 `presentation/tests.rs`） | 新增代码 `<= 120` 行 | 与 Editor 100% 共享 `me-base` 几何核与 `me-render` 提取管线；启动预检阻断非空断链精灵引用，运行期对自交／退化样条输出单次去重告警并安全跳过当帧绘制；支持 `--nographics` 640×360 离屏抓帧对拍。 |

### 1.3 `SpriteShape2D` 与 `SplineControlPoint2D` 持久化结构及合法值域

样条几何定义在宿主实体局部 XY 平面（$+X$ 向右、$+Y$ 向上，$z \equiv 0$），控制点序列按索引 $0 \dots N-1$ 首尾隐式闭合。核心常量与 Rust 类型锁定如下：

```rust
// crates/me-base/src/spline_shape_2d.rs
pub const MIN_SPLINE_CONTROL_POINTS: usize = 3;
pub const MAX_SPLINE_CONTROL_POINTS: usize = 64;
pub const MAX_BEZIER_SUBDIVISION_DEPTH: u8 = 5;       // 单条控制段最多 2^5 = 32 条子弦
pub const MAX_SAMPLED_POLYLINE_VERTICES: usize = 512; // 整环采样折线顶点硬上限
pub const TANGENT_LINEAR_EPSILON: f64 = 1.0e-5;       // 直线退化切线模长阈值
pub const MIN_SPLINE_EDGE: f64 = 1.0e-5;              // 微短边去重距离阈值（对齐 shadow_2d.rs）
pub const MIN_SPLINE_AREA: f64 = 1.0e-6;              // 最小合法多边形面积阈值（对齐 shadow_2d.rs）

#[derive(
    Clone, Copy, Debug, Default, Eq, PartialEq, Hash,
    serde::Serialize, serde::Deserialize,
    rkyv::Archive, rkyv::Serialize, rkyv::Deserialize,
)]
pub enum SplineTangentMode {
    #[default]
    Linear,
    Continuous,
    Broken,
}

#[derive(
    Clone, Copy, Debug, PartialEq,
    serde::Serialize, serde::Deserialize,
    rkyv::Archive, rkyv::Serialize, rkyv::Deserialize,
)]
#[serde(default)]
pub struct SplineControlPoint2D {
    pub position: [f32; 2],
    pub mode: SplineTangentMode,
    pub left_tangent: [f32; 2],
    pub right_tangent: [f32; 2],
    #[serde(default = "default_one_f32")]
    pub edge_scale: f32,
}

pub fn default_one_f32() -> f32 { 1.0 }

impl Default for SplineControlPoint2D {
    fn default() -> Self {
        Self {
            position: [0.0, 0.0],
            mode: SplineTangentMode::Linear,
            left_tangent: [0.0, 0.0],
            right_tangent: [0.0, 0.0],
            edge_scale: 1.0,
        }
    }
}
```

```rust
// crates/me-render/src/sprite_shape_2d.rs
use crate::LightMode2D;
use me_base::AssetGuid;
use me_base::spline_shape_2d::{SplineControlPoint2D, SplineTangentMode};
use me_ecs::{Component, LocalTransform, WorldTransform};

pub const MAX_FILL_GRID_CELLS: usize = 16_384;     // 单形状填充网格单元预检上限
pub const MAX_FILL_SUB_TRIANGLES: usize = 8_192;   // 单形状填充裁剪子三角形硬上限
pub const MAX_EDGE_PERIODS: usize = 4_096;         // 单形状铺边最大重复周期硬上限
pub const MAX_EDGE_SUB_TRIANGLES: usize = 8_192;   // 单形状铺边子三角形硬上限

#[derive(
    Clone, Copy, Debug, Default, Eq, PartialEq, Hash,
    serde::Serialize, serde::Deserialize,
    rkyv::Archive, rkyv::Serialize, rkyv::Deserialize,
)]
pub enum EdgeUvMode {
    #[default]
    SeamlessStretch,
    ContinuousArcLength,
}

pub fn default_sprite_shape_true() -> bool { true }
pub fn default_spline_detail_tolerance() -> f32 { 0.01 }
pub fn default_white_rgba() -> [f32; 4] { [1.0, 1.0, 1.0, 1.0] }
pub fn default_ppu_scale() -> f32 { 1.0 }
pub fn default_edge_width() -> f32 { 0.25 }
pub fn default_miter_limit() -> f32 { 2.0 }
pub fn default_sorting_layer() -> String { "Default".to_string() }

/// 默认逆时针（CCW）2×2 四点闭合正方形：局部范围 [-1, 1] × [-1, 1]，面积 4.0，周长 8.0。
pub fn default_square_control_points() -> Vec<SplineControlPoint2D> {
    [[-1.0, -1.0], [1.0, -1.0], [1.0, 1.0], [-1.0, 1.0]]
        .into_iter()
        .map(|position| SplineControlPoint2D {
            position,
            mode: SplineTangentMode::Linear,
            left_tangent: [0.0, 0.0],
            right_tangent: [0.0, 0.0],
            edge_scale: 1.0,
        })
        .collect()
}

#[derive(
    Component, Clone, Debug, PartialEq,
    serde::Serialize, serde::Deserialize,
    rkyv::Archive, rkyv::Serialize, rkyv::Deserialize,
)]
#[require(LocalTransform, WorldTransform)]
#[serde(default)]
pub struct SpriteShape2D {
    #[serde(default = "default_sprite_shape_true")]
    pub enabled: bool,
    #[serde(default = "default_square_control_points")]
    pub control_points: Vec<SplineControlPoint2D>,
    #[serde(default = "default_spline_detail_tolerance")]
    pub spline_detail_tolerance: f32,

    #[serde(default = "default_sprite_shape_true")]
    pub fill_enabled: bool,
    #[serde(default)]
    pub fill_sprite_guid: Option<AssetGuid>,
    #[serde(default)]
    pub fill_sprite_path: String,
    #[serde(default)]
    pub fill_sprite_slice_id: u32,
    #[serde(default = "default_white_rgba")]
    pub fill_color: [f32; 4],
    #[serde(default = "default_ppu_scale")]
    pub fill_pixels_per_unit_scale: f32,
    #[serde(default)]
    pub fill_uv_offset: [f32; 2],

    #[serde(default = "default_sprite_shape_true")]
    pub edge_enabled: bool,
    #[serde(default)]
    pub edge_sprite_guid: Option<AssetGuid>,
    #[serde(default)]
    pub edge_sprite_path: String,
    #[serde(default)]
    pub edge_sprite_slice_id: u32,
    #[serde(default = "default_white_rgba")]
    pub edge_color: [f32; 4],
    #[serde(default = "default_edge_width")]
    pub edge_width: f32,
    #[serde(default)]
    pub edge_offset: f32,
    #[serde(default)]
    pub edge_uv_mode: EdgeUvMode,
    #[serde(default = "default_miter_limit")]
    pub miter_limit: f32,

    #[serde(default = "default_sorting_layer")]
    pub sorting_layer: String,
    #[serde(default)]
    pub order_in_layer: i32,
    #[serde(default, skip_serializing_if = "LightMode2D::is_lit")]
    pub light_mode: LightMode2D,
}

impl Default for SpriteShape2D {
    fn default() -> Self {
        Self {
            enabled: true,
            control_points: default_square_control_points(),
            spline_detail_tolerance: 0.01,
            fill_enabled: true,
            fill_sprite_guid: None,
            fill_sprite_path: String::new(),
            fill_sprite_slice_id: 0,
            fill_color: [1.0, 1.0, 1.0, 1.0],
            fill_pixels_per_unit_scale: 1.0,
            fill_uv_offset: [0.0, 0.0],
            edge_enabled: true,
            edge_sprite_guid: None,
            edge_sprite_path: String::new(),
            edge_sprite_slice_id: 0,
            edge_color: [1.0, 1.0, 1.0, 1.0],
            edge_width: 0.25,
            edge_offset: 0.0,
            edge_uv_mode: EdgeUvMode::SeamlessStretch,
            miter_limit: 2.0,
            sorting_layer: "Default".to_string(),
            order_in_layer: 0,
            light_mode: LightMode2D::Lit,
        }
    }
}
```

全部 22 个组件字段及 `SplineControlPoint2D` 内部 5 个子字段的默认值、`serde` 属性与合法值域规定如下表：

| 序号 | 字段路径 | Rust 类型 | 默认值 | `serde` 属性 | 合法值域与物理几何语义 |
| :---: | :--- | :--- | :--- | :--- | :--- |
| 1 | `enabled` | `bool` | `true` | `#[serde(default = "default_sprite_shape_true")]` | `{false, true}`；`false` 或实体非激活时不提交任何三角形。 |
| 2 | `control_points` | `Vec<SplineControlPoint2D>` | 逆时针 `2×2` 正方形 `[[-1,-1], [1,-1], [1,1], [-1,1]]` | `#[serde(default = "default_square_control_points")]` | 长度 $N \in [3, 64]$；首尾按 $0 \dots N-1$ 隐式闭合。 |
| 2a | `control_points[i].position` | `[f32; 2]` | `[0.0, 0.0]`（单点默认） | `#[serde(default)]` | 两分量均满足 `f32::is_finite()`；局部 XY 锚点坐标。 |
| 2b | `control_points[i].mode` | `SplineTangentMode` | `Linear` | `#[serde(default)]` | `{Linear, Continuous, Broken}`；切至 `Linear` 时保留存储切线值以便往返编辑，求值时强制按零向量计算。 |
| 2c | `control_points[i].left_tangent` | `[f32; 2]` | `[0.0, 0.0]` | `#[serde(default)]` | 两分量均满足 `f32::is_finite()`；相对 `position` 的入切偏移向量（作用于前驱边控制点 $P_2 = P_3 + T_{\text{in}}$）。 |
| 2d | `control_points[i].right_tangent` | `[f32; 2]` | `[0.0, 0.0]` | `#[serde(default)]` | 两分量均满足 `f32::is_finite()`；相对 `position` 的出切偏移向量（作用于后继边控制点 $P_1 = P_0 + T_{\text{out}}$）。 |
| 2e | `control_points[i].edge_scale` | `f32` | `1.0` | `#[serde(default = "default_one_f32")]` | 闭区间 **`[0.1, 8.0]`**；控制点处局部铺边宽度乘子，沿边向后继顶点连续插值。 |
| 3 | `spline_detail_tolerance` | `f32` | `0.01` | `#[serde(default = "default_spline_detail_tolerance")]` | 闭区间 **`[0.001, 0.5]`**；三次贝塞尔弦逼近最大局部几何误差上界（局部单位）。 |
| 4 | `fill_enabled` | `bool` | `true` | `#[serde(default = "default_sprite_shape_true")]` | `{false, true}`；内部填充通道开关。 |
| 5 | `fill_sprite_guid` | `Option<AssetGuid>` | `None` | `#[serde(default)]` | `None` 或非零 128 位 `AssetGuid`（加载时全零 GUID 归一为 `None`）。 |
| 6 | `fill_sprite_path` | `String` | `""` | `#[serde(default)]` | `""` 或 `'/'` 分隔工程内相对路径提示。 |
| 7 | `fill_sprite_slice_id` | `u32` | `0` | `#[serde(default)]` | `0`（整图）或 `>= 1`（`SpriteMode::Multiple` 稳定切片 ID）。 |
| 8 | `fill_color` | `[f32; 4]` | `[1.0, 1.0, 1.0, 1.0]` | `#[serde(default = "default_white_rgba")]` | 四分量均满足 `f32::is_finite()`，着色器钳制至 `[0.0, 1.0]`；`fill_color[3] <= 0.0` 时跳过填充提交。 |
| 9 | `fill_pixels_per_unit_scale` | `f32` | `1.0` | `#[serde(default = "default_ppu_scale")]` | 闭区间 **`[0.05, 64.0]`**；内部填充平铺密度乘子，值越大局部单位内重复瓦片越密。 |
| 10 | `fill_uv_offset` | `[f32; 2]` | `[0.0, 0.0]` | `#[serde(default)]` | 两分量均满足 `f32::is_finite()`；运行时按欧氏模 `1.0` 归约至 `[0.0, 1.0)`。 |
| 11 | `edge_enabled` | `bool` | `true` | `#[serde(default = "default_sprite_shape_true")]` | `{false, true}`；轮廓铺边通道开关。 |
| 12 | `edge_sprite_guid` | `Option<AssetGuid>` | `None` | `#[serde(default)]` | `None` 或非零 128 位 `AssetGuid`（加载时全零 GUID 归一为 `None`）。 |
| 13 | `edge_sprite_path` | `String` | `""` | `#[serde(default)]` | `""` 或 `'/'` 分隔工程内相对路径提示。 |
| 14 | `edge_sprite_slice_id` | `u32` | `0` | `#[serde(default)]` | `0`（整图）或 `>= 1`（`SpriteMode::Multiple` 稳定切片 ID）。 |
| 15 | `edge_color` | `[f32; 4]` | `[1.0, 1.0, 1.0, 1.0]` | `#[serde(default = "default_white_rgba")]` | 四分量均满足 `f32::is_finite()`，着色器钳制至 `[0.0, 1.0]`；`edge_color[3] <= 0.0` 时跳过铺边提交。 |
| 16 | `edge_width` | `f32` | `0.25` | `#[serde(default = "default_edge_width")]` | 左开右闭区间 **`(0.0, 64.0]`**（Inspector 数值框下限取 `0.001`）；铺边基准宽度（局部单位）。 |
| 17 | `edge_offset` | `f32` | `0.0` | `#[serde(default)]` | 闭区间 **`[-1.0, 1.0]`**；归一化半宽法向偏置：`0.0` 居中覆盖 `[-0.5w, +0.5w]`，`+1.0` 纯外扩 `[0, +w]`，`-1.0` 纯内缩 `[-w, 0]`。 |
| 18 | `edge_uv_mode` | `EdgeUvMode` | `SeamlessStretch` | `#[serde(default)]` | `{SeamlessStretch, ContinuousArcLength}`；闭合环切向弧长 UV 映射模式。 |
| 19 | `miter_limit` | `f32` | `2.0` | `#[serde(default = "default_miter_limit")]` | 闭区间 **`[1.0, 8.0]`**；拐角斜接放大比上限（默认 `2.0` 对应转折角 $|\Delta\theta| = 120^\circ$，即内角 $60^\circ$）。 |
| 20 | `sorting_layer` | `String` | `"Default"` | `#[serde(default = "default_sorting_layer")]` | 对齐 `SpriteRenderer.sorting_layer`；未知层名渲染回退 `"Default"`（秩 `0`），不篡改作者字符串。 |
| 21 | `order_in_layer` | `i32` | `0` | `#[serde(default)]` | `[i32::MIN, i32::MAX]`；同排序层内画家序次序，升序从后往前绘制。 |
| 22 | `light_mode` | `LightMode2D` | `LightMode2D::Lit` | `#[serde(default, skip_serializing_if = "LightMode2D::is_lit")]` | `{Lit, Unlit}`；默认 `Lit` 在 RON 中省略字段行，对齐 `SpriteRenderer`。 |

---

## 2. 闭合样条误差采样、凹轮廓耳切、铺边接缝与自交退化契约

### 2.1 有效切线消解与直线／三次贝塞尔段精确分类

为消除单精度浮点相消误差，几何求值器在入口处先校验 `f32::is_finite()` 与参数合法区间，随后统一提升至 **`f64`（`glam::DVec2`）** 执行计算：

1. **单控制点有效入／出切向量消解 `(T_in(C_i), T_out(C_i))`**：
   记 $l = \text{DVec2::from}(C_i.\text{left\_tangent})$，$r = \text{DVec2::from}(C_i.\text{right\_tangent})$：
   - **`SplineTangentMode::Linear`**：恒返回 $T_{\text{in}}(C_i) = (0, 0)$，$T_{\text{out}}(C_i) = (0, 0)$。
   - **`SplineTangentMode::Broken`**：独立返回 $T_{\text{in}}(C_i) = l$，$T_{\text{out}}(C_i) = r$，允许两侧方向夹角与长度任意独立以构造尖角曲线。
   - **`SplineTangentMode::Continuous`**：要求入切与出切保持 $G^1$ 共线反向（曲线在 $C_i$ 处左导数 $-3 T_{\text{in}}$ 与右导数 $+3 T_{\text{out}}$ 同向）。加载手写 `.mscene.ron` 时执行确定性共线投影以防非共线脏数据破坏 $G^1$ 连续性：
     - 若 $\|r\|_2 > 10^{-5}$ 且 $\|l\|_2 > 10^{-5}$：令差向量 $d = r - l$，取单位出切方向 $\hat{\mathbf{u}} = d / \|d\|_2$（若手写文件误填 $l = r$ 致 $\|d\|_2 \le 10^{-5}$，取 $\hat{\mathbf{u}} = r / \|r\|_2$），输出 $T_{\text{out}}(C_i) = \|r\|_2 \hat{\mathbf{u}}$，$T_{\text{in}}(C_i) = -\|l\|_2 \hat{\mathbf{u}}$（当作者数据已共线反向时 $\hat{\mathbf{u}} \equiv r / \|r\|_2$，零精度损失）；
     - 若仅一侧模长 $> 10^{-5}$，保留该侧原向量，另一侧置 $(0, 0)$；若两侧模长均 $\le 10^{-5}$，两侧均置 $(0, 0)$。

2. **闭合控制段 $i \to j = (i + 1) \bmod N$ 的精确分类**：
   取起点有效出切 $T_{\text{out}} = T_{\text{out}}(C_i)$ 与终点有效入切 $T_{\text{in}} = T_{\text{in}}(C_j)$：
   - **直线段快速路径（零递归细分）**：当且仅当 $\|T_{\text{out}}\|_2 \le 10^{-5} \;\land\; \|T_{\text{in}}\|_2 \le 10^{-5}$（含两端均为 `Linear` 的情形）时，该段定义为精确直线弦 $\overline{C_i.\text{pos}\; C_j.\text{pos}}$，直接产出 `1` 条折线段，几何误差恒为 $0$。
   - **三次贝塞尔段构造**：其余情形（$\|T_{\text{out}}\|_2 > 10^{-5} \;\lor\; \|T_{\text{in}}\|_2 > 10^{-5}$，含一端 `Linear` 另一端带切线的单侧弯曲段）构造三次贝塞尔曲线 $B_i(t)$：
     $$P_0 = C_i.\text{pos}, \qquad P_1 = P_0 + T_{\text{out}}, \qquad P_2 = P_3 + T_{\text{in}}, \qquad P_3 = C_j.\text{pos}$$
     $$B_i(t) = (1 - t)^3 P_0 + 3(1 - t)^2 t\, P_1 + 3(1 - t) t^2\, P_2 + t^3 P_3, \qquad t \in [0, 1]$$

### 2.2 最大误差优先有界 De Casteljau 采样与几何误差硬上界证明

1. **点到有限闭线段距离与平坦度上界定义**：
   对任意三次贝塞尔子段 $(P_0, P_1, P_2, P_3)$，定义控制点 $Q \in \{P_1, P_2\}$ 到**有限闭线段** $\overline{P_0 P_3}$ 的欧氏距离：
   $$\operatorname{dist}(Q, \overline{P_0 P_3}) = \begin{cases} \|Q - P_0\|_2, & \text{if } \|P_3 - P_0\|_2^2 = 0 \\[4pt] \bigl\|(Q - P_0) - \operatorname{clamp}\!\left(\dfrac{(Q - P_0)\cdot(P_3 - P_0)}{\|P_3 - P_0\|_2^2},\; 0.0,\; 1.0\right)(P_3 - P_0)\bigr\|_2, & \text{otherwise} \end{cases}$$
   定义三次贝塞尔平坦度上界（Flatness Bound）：
   $$e_{\max}(P_0, P_1, P_2, P_3) = \frac{3}{4} \max\bigl(\operatorname{dist}(P_1, \overline{P_0 P_3}),\; \operatorname{dist}(P_2, \overline{P_0 P_3})\bigr)$$

   > [!NOTE]
   > **采用“有限闭线段距离”替代“无限直线法向距离”的两项几何保障**：
   > 1. 当首尾控制点重合（$P_0 = P_3$ 水滴环）或切线沿弦线反向外伸（如 $P_0=(0,0), P_1=(-2,0), P_2=(3,0), P_3=(1,0)$）时，无限直线法向距离恒为 $0$ 会漏检折返尖刺；有限闭线段距离给出 $e_{\max} = 1.50 > \text{tolerance}$，强制细分并暴露 `180°` 折返供自交检测器拦截。
   > 2. 对中心对称 S 形反曲拐点段（如 $P_0=(0,0), P_1=(2,3), P_2=(2,-3), P_3=(4,0)$），中点 $B(0.5) = (2, 0)$ 恰落在弦上；双控制点公式给出 $e_{\max} = 2.25$，不会漏分对称拐点。

2. **De Casteljau 中点二分与 `edge_scale` 同步插值**：
   当子段在 $t = \frac{1}{2}$ 二分时，记首尾宽度乘子为 $(s_a, s_b)$，执行无损 `f64` 中点递推：
   $$P_{01} = \tfrac{1}{2}(P_0 + P_1),\quad P_{12} = \tfrac{1}{2}(P_1 + P_2),\quad P_{23} = \tfrac{1}{2}(P_2 + P_3)$$
   $$P_{012} = \tfrac{1}{2}(P_{01} + P_{12}),\quad P_{123} = \tfrac{1}{2}(P_{12} + P_{23}),\quad P_{\text{mid}} = \tfrac{1}{2}(P_{012} + P_{123}),\quad s_{\text{mid}} = \tfrac{1}{2}(s_a + s_b)$$
   分裂为左子段 $(P_0, P_{01}, P_{012}, P_{\text{mid}}, s_a, s_{\text{mid}})$ 与右子段 $(P_{\text{mid}}, P_{123}, P_{23}, P_3, s_{\text{mid}}, s_b)$，深度 $\text{depth} \leftarrow \text{depth} + 1$。

3. **单段最大深度 `d_max = 5` 与整环 `MAX_SAMPLED_POLYLINE_VERTICES = 512` 预算分配**：
   采样器采用**最大误差优先有界二分（Largest-$e_{\max}$-First Budgeted De Casteljau）**，避免 $17 \le N \le 64$ 时前序曲线边耗尽预算导致尾部边退化为粗弦：
   1. 将全部 $N$ 条控制边初始化为根子段集合（初始总段数 $V = N \le 64 \le 512$；直线段 $e_{\max} = 0$ 不入堆）。
   2. 将满足 $e_{\max} > \text{spline\_detail\_tolerance}$ 且 $\text{depth} < 5$ 的曲线子段按全序键 `(f64::total_cmp(&e_max) 降序, edge_index 升序, t_start 升序)` 推入二叉最大堆。
   3. 当堆非空且 $V < 512$ 时，弹出误差上界最大的子段执行一次 De Casteljau 二分（$V \leftarrow V + 1$）；若新生成的左／右子段仍满足 $e_{\max} > \text{spline\_detail\_tolerance}$ 且 $\text{depth} < 5$，将其推入堆中。
   4. 终止后按轮廓参数序 `(edge_index, t_start)` 升序收集全部叶子子段的起点 `(P_0, s_a, edge_index)`，构成长度 $K = V \in [N, 512]$ 的原始闭合采样环。
   - **等价性不变量**：只要无约束递归 De Casteljau 森林的总叶子数 $\le 512$（含 $N \le 16$ 的全部情形），最大误差优先分裂与逐段深度优先递归分裂产出的顶点序列 **100% 逐位一致**；当无约束叶子数 $> 512$ 时，`512` 点预算确定性优先分配给全环曲率最大的子段。

4. **几何误差硬上界数学证明**：
   **定理**：设三次贝塞尔叶子子段 $(P_0, P_1, P_2, P_3)$ 满足终止条件 $e_{\max}(P_0, P_1, P_2, P_3) \le \tau$（其中 $\tau = \text{spline\_detail\_tolerance}$）。则曲线上任意点 $B(t)$（$t \in [0, 1]$）到折线弦 $\overline{P_0 P_3}$ 的欧氏距离与法向正交距离均严格不超过 $\tau$。
   **证明**：
   1. 令 $Q_1, Q_2 \in \overline{P_0 P_3}$ 分别为 $P_1, P_2$ 在有限闭线段 $\overline{P_0 P_3}$ 上的最近投影点，满足 $\|P_1 - Q_1\|_2 = \operatorname{dist}(P_1, \overline{P_0 P_3})$ 与 $\|P_2 - Q_2\|_2 = \operatorname{dist}(P_2, \overline{P_0 P_3})$。
   2. 对任意 $t \in [0, 1]$，构造辅助点 $Q(t) = (1 - t)^3 P_0 + 3(1 - t)^2 t\, Q_1 + 3(1 - t) t^2\, Q_2 + t^3 P_3$。因 Bernstein 基函数在 $[0, 1]$ 上非负且和恒为 $1$，且闭线段 $\overline{P_0 P_3}$ 为凸集，故恒有 $Q(t) \in \overline{P_0 P_3}$。
   3. 作差消去首尾项 $(1-t)^3 P_0$ 与 $t^3 P_3$，由三角不等式与 $\sup_{t \in [0, 1]} 3t(1 - t) = \frac{3}{4}$（在 $t = \frac{1}{2}$ 取得）得：
      $$\sup_{t \in [0, 1]} d_\perp\bigl(B(t), \overleftrightarrow{P_0 P_3}\bigr) \le \sup_{t \in [0, 1]} \operatorname{dist}\bigl(B(t), \overline{P_0 P_3}\bigr) \le \sup_{t \in [0, 1]} \|B(t) - Q(t)\|_2 \le \frac{3}{4} \max\bigl(\|P_1 - Q_1\|_2,\; \|P_2 - Q_2\|_2\bigr) = e_{\max} \le \tau \qquad \blacksquare$$

5. **采样精度基准真值表（`me-base` 单元测试固定断言）**：
   - **算例 A — 标准 $90^\circ$ 四分之一圆弧段**（$R = 2.0$，$P_0 = (2.0, 0.0)$，$P_1 = (2.0, 1.10456950)$，$P_2 = (1.10456950, 2.0)$，$P_3 = (0.0, 2.0)$，根平坦度 $e_{\max}^{(0)} = 0.58578644$）：

     | `spline_detail_tolerance` | 产出子弦数 | 最大递归深度 | 触及 `d_max=5` | 叶子最大 $e_{\max}$ | 实测最大曲线到弦法向误差 | 实测圆弧弦中点径向矢高误差 |
     | :---: | :---: | :---: | :---: | :---: | :---: | :---: |
     | `0.100` | `4` | `2` | `false` | `0.040986` | `0.039944`（`<= 0.100`） | `0.039554` |
     | `0.010`（默认） | `10` | `4` | `false` | `0.009865` | `0.009755`（`<= 0.010`） | `0.009222` |
     | `0.002` | `32` | `5` | `false` | `0.000654` | `0.000652`（`<= 0.002`） | `0.000639` |
     | `0.001` | `32` | `5` | `false` | `0.000654` | `0.000652`（`<= 0.001`） | `0.000639` |

   - **算例 B — 对称 S 形反曲拐点段**（$P_0 = (0.0, 0.0)$，$P_1 = (2.0, +3.0)$，$P_2 = (2.0, -3.0)$，$P_3 = (4.0, 0.0)$，根平坦度 $e_{\max}^{(0)} = 2.25000000$）：

     | `spline_detail_tolerance` | 产出子弦数 | 最大递归深度 | 触及 `d_max=5` | 叶子最大 $e_{\max}$ | 实测最大曲线到弦法向误差 |
     | :---: | :---: | :---: | :---: | :---: | :---: |
     | `0.100` | `8` | `3` | `false` | `0.065841` | `0.061794`（`<= 0.100`） |
     | `0.010`（默认） | `26` | `5` | `false` | `0.007694` | `0.007221`（`<= 0.010`） |
     | `0.005` | `28` | `5` | `false` | `0.004332` | `0.003910`（`<= 0.005`） |
     | `0.001` | `32` | `5` | `true` | `0.003917` | `0.003853`（受 `d_max=5` 有界封顶） |

### 2.3 微短边去重、首点 $q_0$ 锚定 CCW 绕向归一与无裂缝耳切填充

设采样器输出的原始折线顶点环为 $(p_k, s_k, \text{seg}_k)_{k=0}^{K-1}$（$3 \le K \le 512$，其中 $p_0 = C_0.\text{pos}$，$s_0 = C_0.\text{edge\_scale}$）：

1. **锚定首点 $q_0$ 的微短边去重（`MIN_SPLINE_EDGE = 1.0e-5`）**：
   - 将首顶点 $(p_0, s_0, \text{seg}_0)$ 直接压入去重环 `ring[0]`，**首点坐标 $q_0 \equiv C_0.\text{pos}$ 与首点宽度乘子 $s_0 \equiv C_0.\text{edge\_scale}$ 全程锚定不覆盖**。
   - 顺序遍历 $k = 1 \dots K-1$：若 $\|p_k - q_{\text{last}}\|_2 \le 10^{-5}$，将 $p_k$ 合并入 $q_{\text{last}}$，保留 $q_{\text{last}}$ 的坐标与 `edge_scale`，仅将其出边来源控制段号更新为 $\text{seg}_k$；否则追加新顶点。
   - 尾部闭合去重：当 `ring.len() > 1` 且末顶点满足 $\|q_{\text{tail}} - q_0\|_2 \le 10^{-5}$ 时循环弹出末顶点，确保 $q_0$ 严格保留在索引 `0`。
   - 若去重后剩余顶点数 $M < 3$，立即返回 `SplineShapeError::DegenerateContour`。

2. **自交检测前置与锚定 $q_0$ 的局部 CCW 归一**：
   - 对去重后的 $M$ 顶点环执行第 2.5 节的 `180°` 折返与非相邻边相交检测；若命中自交，立即返回 `SplineShapeError::SelfIntersecting`。
   - 计算相对 $q_0$ 平移不变的双精度二倍有向面积：
     $$2A = \sum_{k=1}^{M-2} \operatorname{orient}(q_0, q_k, q_{k+1}), \qquad \operatorname{orient}(a, b, c) = (b_x - a_x)(c_y - a_y) - (b_y - a_y)(c_x - a_x)$$
   - 若 $|2A| \le 2 \times 10^{-6}$（即 $|A| \le \text{MIN\_SPLINE\_AREA} = 10^{-6}$），返回 `SplineShapeError::DegenerateContour`。
   - **保起点逆序归一**：若 $2A > 0$（已为逆时针 **CCW**），保持序列不变；若 $2A < 0$（作者顺时针 **CW** 录入），**固定索引 `0` 处的 $(q_0, s_0)$ 不动**，将切片 `[1 .. M]` 原地反转为 $(q_{M-1}, q_{M-2}, \dots, q_1)$（同步反转对应 `edge_scale`），并将每条新有向边 $k' \in [0, M-1]$ 的来源控制段号映射为旧环边 $M - 1 - k'$ 的控制段号。归一后整环恒为局部 **CCW**（$A > 0$，外法线恒指向外部），且闭合接缝与铺边 UV 起点 $u = 0$ 恒锁定在 $q_0 = C_0.\text{pos}$。

3. **保留共线边界顶点的无 T 型裂缝耳切剖分（精确 $M - 2$ 个基底三角形）**：
   不同于预删 $180^\circ$ 共线点的 `shadow_2d.rs`，`SpriteShape2D` 在 `edge_offset = +1.0`（纯外扩铺边）时填充边界与铺边内轨逐边贴合。算法保留全部 $M$ 个顶点索引初始化 `ring = [0, 1, ..., M - 1]`：
   - 当 `ring.len() > 3` 时，按 `i = 0 .. ring.len()` 确定性升序扫描相邻三元组 $(a, b, c) = (\text{ring}[(i - 1) \bmod R], \text{ring}[i], \text{ring}[(i + 1) \bmod R])$，判定合法耳朵充要条件：
     $$\operatorname{orient}(q_a, q_b, q_c) > 0 \;\land\; \forall v \in \text{ring} \setminus \{a, b, c\},\; \neg\operatorname{inside\_closed\_tri}(q_v, q_a, q_b, q_c)$$
     $$\operatorname{inside\_closed\_tri}(p, a, b, c) \iff \operatorname{orient}(a, b, p) \ge 0 \;\land\; \operatorname{orient}(b, c, p) \ge 0 \;\land\; \operatorname{orient}(c, a, p) \ge 0$$
   - 闭包含谓词 $\ge 0$ 阻止提前切走底边或对角线上落有共线环顶点的候选耳，确保全过程精确产出 **$M - 2$ 个严格正面积无重叠 CCW 三角形**。若因极端数值异常未找到合法耳朵，返回 `SplineShapeError::DegenerateContour`。

### 2.4 铺边条带法向扩张、三态斜接／平切拐角与闭合点 $q_0$ 零裂缝方程

在局部 CCW 环 $Q = (q_0, \dots, q_{M-1})$ 上生成铺边条带几何：

1. **有向边切向、单位外法线与归一化半宽偏置公式**：
   对每条有向边 $k \in \{0, \dots, M-1\}$（从 $q_k$ 指向 $q_{(k+1)\bmod M}$）：
   $$\mathbf{e}_k = q_{(k+1)\bmod M} - q_k = (e_{k,x}, e_{k,y}), \qquad L_k = \|\mathbf{e}_k\|_2 > 10^{-5}, \qquad \hat{\mathbf{t}}_k = \frac{\mathbf{e}_k}{L_k}, \qquad \hat{\mathbf{n}}_k = (+t_{k,y},\; -t_{k,x})$$
   在顶点 $q_k$ 处，结合 `edge_width` $\in (0.0, 64.0]$、插值宽度乘子 $s_k \in [0.1, 8.0]$ 与归一化半宽偏置 `edge_offset` $\in [-1.0, 1.0]$，计算有效铺边总宽 $w_k$ 及内／外轨有向法向偏置：
   $$w_k = \text{edge\_width} \times s_k > 0$$
   $$d_{\text{in}, k} = \frac{1}{2}(\text{edge\_offset} - 1.0)\, w_k \in [-w_k,\; 0], \qquad d_{\text{out}, k} = \frac{1}{2}(\text{edge\_offset} + 1.0)\, w_k \in [0,\; +w_k]$$
   全区间恒满足 $d_{\text{in}, k} \le 0 \le d_{\text{out}, k}$ 且 $d_{\text{out}, k} - d_{\text{in}, k} \equiv w_k$（`edge_offset = 0.0` 为居中 `[-0.5w, +0.5w]`，`+1.0` 为纯外扩 `[0, +w]`，`-1.0` 为纯内缩 `[-w, 0]`）。

2. **顶点转折角、角平分线与斜接因子 $m_k$**：
   在顶点 $q_k$（入边下标 $p = (k + M - 1) \bmod M$，出边下标 $k$）：
   $$\cos\Delta\theta_k = \operatorname{clamp}(\hat{\mathbf{t}}_p \cdot \hat{\mathbf{t}}_k,\; -1.0,\; +1.0), \qquad \sin\Delta\theta_k = \hat{\mathbf{t}}_p \times \hat{\mathbf{t}}_k = t_{p,x} t_{k,y} - t_{p,y} t_{k,x}$$
   - 当 $|\sin\Delta\theta_k| \le 10^{-9}$ 且 $\cos\Delta\theta_k > 0$（共线直通顶点）时：$\hat{\mathbf{b}}_k = \hat{\mathbf{n}}_k$，$m_k = 1.0$。
   - 其余转折顶点（$\Delta\theta_k = \pm\pi$ 已在自交检测拦截，故 $\|\hat{\mathbf{n}}_p + \hat{\mathbf{n}}_k\|_2 > 0$）：
     $$\hat{\mathbf{b}}_k = \frac{\hat{\mathbf{n}}_p + \hat{\mathbf{n}}_k}{\|\hat{\mathbf{n}}_p + \hat{\mathbf{n}}_k\|_2}, \qquad m_k = \frac{1}{\cos(\Delta\theta_k / 2)} = \frac{2}{\|\hat{\mathbf{n}}_p + \hat{\mathbf{n}}_k\|_2} \ge 1.0, \qquad \left|\tan\frac{\Delta\theta_k}{2}\right| = \frac{|\sin\Delta\theta_k|}{1 + \cos\Delta\theta_k}$$

3. **扩张轨／压缩轨分离、相邻边中点防翻转夹取与三态拐角连接**：
   - 在局部 CCW 环上：凸拐角（左转，$\sin\Delta\theta_k > 0$）取 $d_{\text{exp}} = d_{\text{out}, k} \ge 0$、$d_{\text{comp}} = d_{\text{in}, k} \le 0$；凹拐角（右转，$\sin\Delta\theta_k < 0$）取 $d_{\text{exp}} = d_{\text{in}, k} \le 0$、$d_{\text{comp}} = d_{\text{out}, k} \ge 0$。
   - **过厚内缩防翻转夹取系数 $\alpha_k \in (0, 1]$**：记未夹取压缩轨退距 $r_{\text{comp}, k} = |d_{\text{comp}}| \cdot |\tan(\Delta\theta_k / 2)|$，定义：
     $$\alpha_k = \min\!\left(1.0,\; \frac{\tfrac{1}{2}\min(L_p, L_k)}{\max(r_{\text{comp}, k},\; 10^{-15})},\; \frac{\text{miter\_limit}}{m_k}\right), \qquad C_{\text{comp}, k} = q_k + (\alpha_k \cdot d_{\text{comp}} \cdot m_k)\,\hat{\mathbf{b}}_k$$
     确保每条边两端退距均不超过 $\frac{1}{2} L_k$，压缩轨起点绝不越过终点翻转。
   - **三类互斥完备的拐角模式**：
     1. **`ExactMiter`（精确斜接）**：当 $m_k \le \text{miter\_limit}$ 且 $r_{\text{comp}, k} \le \frac{1}{2}\min(L_p, L_k)$（$\alpha_k = 1.0$）时，扩张轨取 $M_{\text{exp}, k} = q_k + (d_{\text{exp}} \cdot m_k)\hat{\mathbf{b}}_k$，压缩轨取 $C_{\text{comp}, k}$，入／出边直接共享该顶点对，补丁三角形数为 **`0`**。
     2. **`InnerClampedMiter`（内缩夹取斜接）**：当 $m_k \le \text{miter\_limit}$ 但 $r_{\text{comp}, k} > \frac{1}{2}\min(L_p, L_k)$（粗边配短边）时，扩张轨保持精确斜接点 $M_{\text{exp}, k}$，压缩轨取夹取枢轴 $C_{\text{comp}, k}$（$\alpha_k < 1$），入／出边共享顶点对，补丁三角形数为 **`0`**。
     3. **`Bevel`（超限平切双段过渡）**：当 $m_k > \text{miter\_limit}$ 时，压缩轨取 $C_{\text{comp}, k}$，扩张轨取入／出边法向垂足与平切弦中点：
        $$A_{\text{exp}, k} = q_k + d_{\text{exp}}\,\hat{\mathbf{n}}_p, \qquad B_{\text{exp}, k} = q_k + d_{\text{exp}}\,\hat{\mathbf{n}}_k, \qquad P_{\text{mid}, k} = \frac{1}{2}\bigl(A_{\text{exp}, k} + B_{\text{exp}, k}\bigr)$$
        当 $|d_{\text{exp}}| > 10^{-12}$ 时插入 **`2` 个严格正面积 CCW 平切过渡三角形**（$\sin\Delta\theta_k > 0$ 时为 $\triangle(C_{\text{comp}, k}, A_{\text{exp}, k}, P_{\text{mid}, k})$ 与 $\triangle(C_{\text{comp}, k}, P_{\text{mid}, k}, B_{\text{exp}, k})$；$\sin\Delta\theta_k < 0$ 时反转后两顶点保持 CCW）。

4. **主边条带四边形自适应对角线与闭合点 $q_0$ 零裂缝硬契约**：
   - 对条带四边形 $(O_0, O_1, I_1, I_0)$，比较候选对角线 $\overline{O_0 I_1}$ 与 $\overline{O_1 I_0}$ 的最小子三角形有向面积 $d_1, d_2$，选取 $\max(d_1, d_2)$ 拆分（过滤面积 $\le 10^{-12}$ 的零面积退化边），杜绝两端 `edge_scale` 悬殊时的凹飞镖翻转。
   - **闭合接缝点 $q_0$ 唯一求值**：严禁将闭合环当作开放折线分别计算首尾端帽。索引 $k = 0$ 的 `CornerJoin2D[0]` 全环仅求值唯一一次（输入 $\hat{\mathbf{n}}_{M-1}, \hat{\mathbf{n}}_0, L_{M-1}, L_0, w_0$），末边 $M - 1$ 终点与首边 $0$ 起点直接引用 `CornerJoin2D[0]` 的同一 `f32::to_bits()` 逐位相等空间顶点坐标，保证 WGPU 光栅化零亚像素裂缝。

5. **拐角连接基准真值表**（锐角三角形 $q_0=(0,0), q_1=(4,0), q_2=(0.5, 0.8)$，`edge_width = 0.4, edge_offset = 0.0, miter_limit = 2.0`）：

   | 顶点 | 斜接因子 $m_k$ | 夹取系数 $\alpha_k$ | 判定模式 | 入边终点 `(内轨 \| 外轨)` | 出边起点 `(内轨 \| 外轨)` | 补丁三角形数 |
   | :---: | :---: | :---: | :---: | :---: | :---: | :---: |
   | `q0`（闭合点） | `2.062840` | `0.969537` | `Bevel` | `(0.3499, 0.1939) \| (-0.1696, 0.1060)` | `(0.3499, 0.1939) \| (0.0000, -0.2000)` | `2` |
   | `q1`（极锐角） | `8.919068` | `0.224239` | `Bevel` | `(3.6025, 0.0448) \| (4.0000, -0.2000)` | `(3.6025, 0.0448) \| (4.0446, 0.1950)` | `2` |
   | `q2`（钝角） | `1.227332` | `1.000000` | `ExactMiter` | `(0.5942, 0.5733) \| (0.4058, 1.0267)` | `(0.5942, 0.5733) \| (0.4058, 1.0267)` | `0` |

### 2.5 非法轮廓、自交检测与双端安全恢复全矩阵

`crates/me-base/src/spline_shape_2d.rs` 导出零 ECS 错误类型 `SplineShapeError`，供 `me-render`、`me-scene`、`me-editor` 与 `me-player` 统一消费：

```rust
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SplineParamField {
    Position(usize),
    LeftTangent(usize),
    RightTangent(usize),
    EdgeScale(usize),
    SplineDetailTolerance,
    FillColor,
    FillPixelsPerUnitScale,
    FillUvOffset,
    EdgeColor,
    EdgeWidth,
    EdgeOffset,
    MiterLimit,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, thiserror::Error)]
pub enum SplineShapeError {
    #[error("expected 3 to 64 spline control points, got {0}")]
    ControlPointCount(usize),
    #[error("spline field {0:?} is not finite")]
    NonFiniteValue(SplineParamField),
    #[error("spline field {0:?} is outside its valid parameter range")]
    OutOfRangeParameter(SplineParamField),
    #[error("spline contour is degenerate after micro-edge deduplication or has |area| <= 1e-6")]
    DegenerateContour,
    #[error("spline control segment {first_segment} intersects segment {second_segment}")]
    SelfIntersecting {
        first_segment: usize,
        second_segment: usize,
    },
    #[error("spline world transform must be finite, invertible, and keep local XY parallel to world XY")]
    InvalidTransform,
}
```

1. **最高 `512` 点闭合环自交与折返检测规则**：
   - **相邻边 `180°` 折返尖刺检测**：遍历 $a = 0 \dots M-1$ 检查相邻三点 $(p, q, r) = (q_a, q_{(a+1)\bmod M}, q_{(a+2)\bmod M})$（对应边 $a$ 与 $b = (a + 1)\bmod M$）；若 $\operatorname{orient}(p, q, r) == 0.0 \;\land\; (p - q) \cdot (r - q) > 0.0$，立即返回 `SelfIntersecting { first_segment: seg_a.min(seg_b), second_segment: seg_a.max(seg_b) }`。
   - **非相邻闭线段相交检测（含跨段交叉与单贝塞尔段内部 8 字自环）**：遍历 $a = 0 \dots M-1$、$b = (a + 2) \dots M-1$（跳过首尾共享顶点对 $a = 0, b = M - 1$），先做 `f64` AABB 快速排斥，再调用与 `shadow_2d.rs` 同构的闭线段相交谓词 `edges_intersect`；一旦相交即返回 `SelfIntersecting { first_segment: seg_a.min(seg_b), second_segment: seg_a.max(seg_b) }`（单段内部自环满足 `first_segment == second_segment`）。

2. **Editor 与 Player 双端安全拦截与同帧自愈矩阵**：

| 判定类别 | 精确触发条件 | Editor 行为（Inspector + Scene 2D） | Player 行为 | 同场其余实体影响与恢复机制 |
| :--- | :--- | :--- | :--- | :--- |
| **`ControlPointCount`** | `N < 3` 或 `N > 64` | Inspector 在 `N == 3` 禁删、`N == 64` 禁插；加载手写越界 RON 时跳过该形状绘制，输出 1 次去重 `tracing::warn!`，Scene 2D 以 `#F04D58` 红虚线连接前 `64` 点。 | 输出 1 次去重 `tracing::warn!`，当帧提交 `0` 三角形、零崩溃。 | 其余实体 **零影响**；修正点数至 `[3, 64]` 后同帧恢复绘制。 |
| **`NonFiniteValue` / `OutOfRangeParameter`** | 任意浮点含 `NaN`/`±Inf` 或手写 RON 超出第 1.3 节合法区间 | Inspector 控件实时夹取至合法区间；加载手写越界 RON 时原样保留内存值不静默篡改文档，输出 1 次去重告警并跳过绘制。 | 输出 1 次去重告警，安全跳过绘制（零 `NaN` 写入 GPU 缓冲）。 | 其余实体 **零影响**；参数改回合法域后同帧恢复。 |
| **`DegenerateContour`** | 去重后 $M < 3$，或局部／世界面积 $|A| \le 10^{-6}$（共线、全重合点或极小缩放坍缩） | 输出 1 次去重告警，当帧跳过填充与铺边提交；Scene 2D 以 `#F04D58` 红虚线绘制控制折线并保留全部控制点可拖拽。 | 输出 1 次去重告警，当帧跳过绘制。 | 其余实体 **零影响**；拉开控制点使 $|A| > 10^{-6}$ 后**同帧自愈**。 |
| **`SelfIntersecting`** | `180°` 折返、跨段蝴蝶结交叉、顶点触碰非邻边或单段贝塞尔自环 | 当帧跳过该实体填充与铺边提交；输出 1 次按 `(Entity, SplineShapeError)` 去重的告警；Scene 2D 将冲突段 `first_segment` 与 `second_segment` 整段染为 **`#F04D58` 红色虚线**，并在首个交点绘制 `14×14` `CIRCLE_X` 图标。 | 输出 1 次按 `(Entity, SplineShapeError)` 去重的 `tracing::warn!`，当帧提交 `0` 三角形。 | 其余实体 **零影响**；拖回非自交区后同帧清除红虚线与告警记录并恢复完整绘制。 |
| **`InvalidTransform`** | `WorldTransform` 含非有限值、2D 行列式 $J_{xy} == 0$，或绕 X/Y 轴三维倾离世界 XY 平面（$|x_z| > \|\mathbf{x}\|_2 \cdot 10^{-5}$ 或 $|y_z| > \|\mathbf{y}\|_2 \cdot 10^{-5}$） | 输出 1 次去重告警，当帧跳过绘制；变换恢复合法后同帧自愈。 | 同左。 | 其余实体 **零影响**。 |
| **过厚铺边自动防护（非错误）** | 轮廓合法，但 $r_{\text{comp}, k} > \frac{1}{2}\min(L_p, L_k)$ 或 $m_k > \text{miter\_limit}$ | **正常绘制不报错**：自动启用 $\alpha_k$ 中点夹取（`InnerClampedMiter`）与 `Bevel` 平切过渡，零翻转、零尖刺爆炸。 | 与 Editor **100% 逐顶点一致**正常绘制。 | 全场景正常渲染。 |

---

## 3. 填充／铺边 UV 映射、`SpriteAtlas` 重烘焙、变换镜像与画家序契约

### 3.1 `ProjectedTriangleInstance`（`208` 字节）与 Quad 同 Pass 提交

现有着色器 `crates/me-gpu/src/ordered_quad.wgsl` 已内置 `vs_projected` 顶点入口与 `fs_main` 片元入口。`SpriteShape2D` 直接复用该管线，**对 `.wgsl` 着色器源码保持零行修改**：

1. **实例内存布局与流式提交**。`WorldProjectedTriangle` 包装 `ProjectedTriangle`。后者持有 `#[repr(C)]` POD `ProjectedTriangleInstance` 和 CPU 侧可选调试源 `Option<OrderedQuadDebugSource>`。GPU 实例步长为 `208` 字节，布局如下。

   | 字节偏移 | 字节数 | 字段 |
   | ---: | ---: | --- |
   | 0 | 48 | `position_0..2`，三个 `[f32; 4]` 齐次裁剪坐标 |
   | 48 | 24 | `corner_0..2`，三个 `[f32; 2]` 材质相对 UV |
   | 72 | 88 | `QuadMaterial` 公共字段，依次为 `color`、`uv_rect`、`clip_edges`、`rect_size_radius`、`kind_texture_filter`、`uv_clamp` |
   | 160 | 16 | `normal_uv_rect: [f32; 4]` |
   | 176 | 16 | `normal_uv_clamp: [f32; 4]` |
   | 192 | 16 | `normal_params: [u32; 4]` |

   `ordered_quad/stream.rs` 将 `size_of::<ProjectedTriangleInstance>()` 用作实例步长，法线属性保持 WGSL `@location(12..14)` 的映射。`OrderedQuadDraw::Projected` 与普通 Quad 共用同一 `wgpu::RenderPass`、`view_proj` Uniform 和 `LightMap2D` 绑定。按输入画家序切换 Quad 与投影三角形管线，仅合并相邻兼容段；跨 Bindless 纹理页原序切批，保留 `Quad → 三角形 → Quad` 的遮挡结果。规格基准为 `d6e4236f`，§5.3 的 GPU 定向检查覆盖 `208` 字节步长、交错和跨页顺序。

2. **全局禁用硬件 `Repeat`、连续偏导数与 `NEAREST_TEXEL` 逐纹素一致性**：
   `@group(1)` 采样器固定使用 `AddressMode::ClampToEdge`。`fs_main` 先对未钳制的 `in.uv = mix(quad.uv_rect.xy, quad.uv_rect.zw, in.corner)` 计算屏空间偏导数 `dpdx/dpdy`，再执行 `clamp(in.uv, in.uv_clamp.xy, in.uv_clamp.zw)` 锁死源切片半纹素中心包络，彻底阻断图集邻图漏色。当精灵采用 `SpriteFilterMode::Nearest` 时启用 `QuadMaterial::NEAREST_TEXEL`（`filter_mode = 2u`）：先在源局部纹素空间 `[0, w_px] × [0, h_px]` 执行 `floor(sprite_uv)`，再加整数起点 `vec2<i32>(in.rect_size_radius.xy)` 调用 `textureLoad`，使散图与任意图集页排版偏移下的像素取整边界 **100% 逐纹素恒等**。

| 通道材质状态 | `kind_texture_filter[0]` | `kind_texture_filter[1]` | `kind_texture_filter[2]` 低 8 位 | `uv_rect` | `uv_clamp` | `rect_size_radius` |
| :--- | :---: | :---: | :---: | :--- | :--- | :--- |
| **纯色填充（`Solid`）** | `0`（`Solid`） | `0` | `0` | `[0.0, 0.0, 0.0, 0.0]` | `[0.0, 0.0, 1.0, 1.0]` | `[0.0, 0.0, 0.0]` |
| **线性滤波精灵（`Linear`）** | `1`（`SPRITE`） | `Bindless` 纹理槽 `slot` | `0`（`QuadFilter::Linear`） | `texture.uv_rect()` | `texture.uv_clamp(source_rect)` | `[0.0, 0.0, 0.0]` |
| **最近邻精灵（`Nearest`）** | `1`（`SPRITE`） | `Bindless` 纹理槽 `slot` | `2`（`NEAREST_TEXEL`） | `[0.0, 0.0, w_px, h_px]` | `[dx, dy, w_px - dx, h_px - dy]` | `[rect_px[0] as f32, rect_px[1] as f32, 0.0]` |
| **断链占位（`Missing`）** | `3`（`MISSING_SPRITE`） | `0` | `0`（强制清零 `0x100` 受光位） | `[0.0, 0.0, 0.0, 0.0]` | `[0.0, 0.0, 1.0, 1.0]` | `[0.0, 0.0, 0.0]` |

### 3.2 内部填充网格凸裁剪平铺 UV（Grid-Clipped Fill Sub-Triangles）

当 `fill_enabled == true` 且 `fill_color[3] > 0.0` 时，基于第 2.3 节产出的 $M - 2$ 个耳切基底三角形构建填充网格：

1. **未赋 `fill_sprite` 纯色快速路径**：若填充精灵三元组为空（`guid.is_none() && path.is_empty() && slice_id == 0`），跳过网格裁剪，直接将 $M - 2$ 个基底三角形发射为 `Solid`（`corner = [0.0, 0.0]`，`color = fill_color`）。
2. **局部平铺网格周期与局部原点锁定**：
   设已解析 `fill_sprite` 源切片像素宽高为 $(\text{rect\_px.w}, \text{rect\_px.h}) \in \mathbb{Z}_{\ge 1}^2$，$\text{PPU} = \max(\text{pixels\_per\_unit}, 1.0)$，缩放乘子 $S_{\text{fill}} = \text{fill\_pixels\_per\_unit\_scale} \in [0.05, 64.0]$，相位偏移欧氏归约为 $\tilde{\phi}_u = \phi_u - \lfloor \phi_u \rfloor \in [0, 1)$、$\tilde{\phi}_v = \phi_v - \lfloor \phi_v \rfloor \in [0, 1)$：
   $$W_{\text{fill}} = \frac{\text{rect\_px.w}}{\text{PPU} \cdot S_{\text{fill}}} > 0, \qquad H_{\text{fill}} = \frac{\text{rect\_px.h}}{\text{PPU} \cdot S_{\text{fill}}} > 0, \qquad x_0 = -\tilde{\phi}_u \cdot W_{\text{fill}}, \qquad y_0 = +\tilde{\phi}_v \cdot H_{\text{fill}}$$
   正交网格线簇定义为 $x_k = x_0 + k W_{\text{fill}}$、$y_m = y_0 + m H_{\text{fill}}$（锚定局部原点 $(0, 0)$，拖拽单个控制点时其余区域填充纹理保持静止不漂移）。
3. **两阶段 Sutherland-Hodgman 局部网格凸裁剪与 $+Y$ 翻转 `corner` 公式**：
   对每个耳切基底三角形 $\triangle(A, B, C)$，先按 X 竖条 $[x_k, x_{k+1}]$ 裁剪（自动剔除斜边外空白列），再按 Y 单元 $[y_m, y_{m+1}]$ 裁出凸多边形 $(v_0, \dots, v_{P-1})$（$3 \le P \le 7$）并扇形发射面积 $> 10^{-12}$ 的子三角形。单元 $(k, m)$ 内任意顶点 $(x, y)$ 的归一化 `corner` 定义为：
   $$\text{corner}(x, y) = \left[\operatorname{clamp}\!\left(\frac{x - x_k}{W_{\text{fill}}},\; 0.0,\; 1.0\right),\; \operatorname{clamp}\!\left(\frac{y_{m+1} - y}{H_{\text{fill}}},\; 0.0,\; 1.0\right)\right] \in [0.0, 1.0]^2$$
   其中单元顶沿 $y = y_{m+1} \implies \text{corner.y} = 0.0$（精灵顶部），底沿 $y = y_m \implies \text{corner.y} = 1.0$（精灵底部）。
4. **单形状子三角形硬上限回退（`MAX_FILL_GRID_CELLS = 16_384` / `MAX_FILL_SUB_TRIANGLES = 8_192`）**：
   若整环 AABB 预估网格数溢出或超过 `16_384`，或累计裁剪子三角形超过 `8_192`，立即中止网格裁剪，输出 1 次去重 `tracing::warn!`，并将 $M - 2$ 个耳切基底三角形按整环局部 AABB $[X_{\min}, X_{\max}] \times [Y_{\min}, Y_{\max}]$ 单张拉伸映射至 $[0, 1]^2$，确保内部填充无破洞且图集零漏色。
5. **填充网格裁剪基准真值表**（基底三角形 $A=(0,0), B=(1.5,0), C=(0,1.2)$，面积 $0.900000$，$W_{\text{fill}}=1.0, H_{\text{fill}}=0.5$，`fill_uv_offset = [0.25, 0.5]` $\implies x_0=-0.25, y_0=+0.25$）：

   | 命中单元 $(k, m)$ | 单元局部范围 $[x_k, x_{k+1}] \times [y_m, y_{m+1}]$ | 凸多边形顶点数 | 子三角形数 | 裁剪顶点归一化 `corner` 序列 `(u, v)` |
   | :---: | :---: | :---: | :---: | :--- |
   | `(0, -1)` | `[-0.25, 0.75] × [-0.25, 0.25]` | `4` | `2` | `(0.25, 0.0), (0.25, 0.5), (1.0, 0.5), (1.0, 0.0)` |
   | `(0, 0)` | `[-0.25, 0.75] × [0.25, 0.75]` | `5` | `3` | `(0.25, 0.0), (0.25, 1.0), (1.0, 1.0), (1.0, 0.3), (0.8125, 0.0)` |
   | `(0, 1)` | `[-0.25, 0.75] × [0.75, 1.25]` | `3` | `1` | `(0.25, 1.0), (0.8125, 1.0), (0.25, 0.1)` |
   | `(1, -1)` | `[0.75, 1.75] × [-0.25, 0.25]` | `4` | `2` | `(0.0, 0.0), (0.0, 0.5), (0.75, 0.5), (0.4375, 0.0)` |
   | `(1, 0)` | `[0.75, 1.75] × [0.25, 0.75]` | `3` | `1` | `(0.0, 1.0), (0.4375, 1.0), (0.0, 0.3)` |
   | **合计** | 单元 `(1, 1)` 自动剔除 | — | **`9`** | 子三角形面积总和 **`0.900000`**（精确守恒） |

### 3.3 精灵铺边双模式连续弧长 UV（`SeamlessStretch` 与 `ContinuousArcLength`）

当 `edge_enabled == true`、`edge_color[3] > 0.0` 且 `edge_sprite` 非空时，沿局部闭合 CCW 采样环 $Q = (q_0, \dots, q_{M-1})$ 计算累积弧长 $s_0 = 0.0, s_{k+1} = s_k + L_k, L_{\text{loop}} = s_M > 0$ 及单瓦片物理弧长 $L_{\text{tile}} = \text{edge\_rect\_px.w} / \max(\text{edge\_PPU}, 1.0)$：

1. **双模式有效周期弧长 $L_{\text{eff}}$ 闭式定义**：
   - **`EdgeUvMode::SeamlessStretch`（默认模式）**：
     $$N_{\text{rep}} = \operatorname{clamp}\!\left(\operatorname{round}\!\left(\frac{L_{\text{loop}}}{L_{\text{tile}}}\right),\; 1,\; 4096\right), \qquad L_{\text{eff}} = \frac{L_{\text{loop}}}{N_{\text{rep}}}$$
     整环展开总长恒为精确整数 $U(s_M) \equiv N_{\text{rep}}$；闭合接缝点 $q_0$ 处末边终点精确落在 `corner.x = 1.0`，首边起点精确始于 `corner.x = 0.0`，**首尾 100% 零残块断缝**。
   - **`EdgeUvMode::ContinuousArcLength`（精确物理弧长模式）**：
     取 $L_{\text{eff}} = L_{\text{tile}}$（若 $\lceil L_{\text{loop}} / L_{\text{tile}} \rceil > \text{MAX\_EDGE\_PERIODS} = 4096$，夹取 $L_{\text{eff}} = L_{\text{loop}} / 4096.0$ 并输出 1 次去重告警）。整环展开总长 $U_{\text{total}} = L_{\text{loop}} / L_{\text{eff}}$（当 $|U_{\text{total}} - \operatorname{round}(U_{\text{total}})| \le U_{\text{total}} \cdot \epsilon_{\text{f32}}$ 时抹平浮点碎屑尾块），尾端不完整周期按残余比例 $u_{\text{rem}} = U_{\text{total}} - \lfloor U_{\text{total}} \rfloor$ 精确截断。
2. **周期整数边界切分与内外沿 `corner.y` 绑定**：
   将每条边 $k$ 的展开区间 $[U_k, U_{k+1}] = [s_k / L_{\text{eff}}, s_{k+1} / L_{\text{eff}}]$ 在内部整数周期边界 $r \in (U_k + 10^{-6}, U_{k+1} - 10^{-6}) \cap \mathbb{Z}$ 处切分为子区间 $[\xi_j, \xi_{j+1}]$（归属周期 $p_j = \lfloor \frac{1}{2}(\xi_j + \xi_{j+1}) \rfloor$，$u_a = \xi_j - p_j, u_b = \xi_{j+1} - p_j$），线性插值内／外轨子段顶点并绑定：
   - **外沿（草皮顶面）** $O_a, O_b$：`corner = [u_a, 0.0]`、`[u_b, 0.0]`；
   - **内沿（泥土根部）** $I_b, I_a$：`corner = [u_b, 1.0]`、`[u_a, 1.0]`。
   在 `Bevel` 拐角处，所有外轨顶点恒取 `corner.y = 0.0`，所有内轨顶点恒取 `corner.y = 1.0`，入／出侧过渡三角形切向 `corner.x` 分别取入边末值与出边首值。

### 3.4 `SpriteAtlas` 引用解析、缺页回退与两级重烘焙缓存契约

1. **双通道精灵状态解析矩阵（统一经由 `SpriteAssets::resolve_with_binding`）**：

| 通道与引用状态 | 精确判定条件 | Editor 行为 | Player 行为（启动预检与运行期） | 光照参与 |
| :--- | :--- | :--- | :--- | :--- |
| **通道关闭** | `fill_enabled == false` 或 `edge_enabled == false` | 静默跳过解析，提交 `0` 个通道三角形。 | 静默跳过解析与预检，提交 `0` 个通道三角形。 | 不参与。 |
| **Fill 未赋图** | `fill_enabled` 且 `guid.is_none() && path.is_empty() && slice_id == 0` | 零告警，按 `fill_color` 提交 $M - 2$ 个 `Solid` 纯色三角形。 | 与 Editor 完全一致。 | 遵循 `light_mode`。 |
| **Edge 未赋图** | `edge_enabled` 且 `guid.is_none() && path.is_empty() && slice_id == 0` | 零告警，静默跳过铺边通道，仅绘制内部填充。 | 与 Editor 完全一致。 | 不参与。 |
| **正常解析（散图 / `Atlas` / `SourceFallback`）** | `resolve_with_binding` 返回 `Ok(_)` | 绑定 `SPRITE` 材质绘制；`.mcook` 图集页缺失或代际过期时自动 `SourceFallback` 回退源图并单次告警。 | 与 Editor 完全一致（缺页时自动回退源图兜底运行）。 | 遵循 `light_mode`。 |
| **非空断链缺失** | 引用非空但 `resolve_with_binding` 返回 `Err`（源图丢失、身份冲突或失效 `slice_id`） | 输出单次去重告警；该通道采用单位瓦片生成 `[0, 1]^2` `corner`，提交 **`MISSING_SPRITE` 洋红黑棋盘格**，另一正常通道不受牵连。 | **启动预检阻断**：`Presentation::new` 在首帧前返回 `Err`（含实体名、通道名与三元组），进程非零退出。 | **强制 `Unlit`**。 |

2. **图集重烘焙两级缓存物理隔离（`0` 次局部网格重剖分）**：

```mermaid
flowchart TD
    A["ECS SpriteShape2D + 源切片逻辑度量\n(control_points, tolerance, width, offset, miter,\nfill_rect_wh + fill_ppu + scale + uv_offset,\nedge_rect_w + edge_ppu + edge_uv_mode)"]
    B["第 1 级缓存：CachedShapeLocalMesh2D\n(采样环 Q + 耳切基底三角形 +\n填充局部 (xy, corner∈[0,1]²) 子三角形 +\n铺边局部 (xy, corner∈[0,1]²) 子三角形)"]
    C["SpriteAtlas 重烘焙 + SpriteAssets::refresh()\n(更新 texture 槽号 / page_size / rect_px.xy 起点 /\nsprite_binding_generation 递增)"]
    D["第 2 级材质重绑与裁剪空间投影\n(构建 Fill/Edge QuadMaterial: uv_rect, uv_clamp,\nNEAREST_TEXEL 起点 rect_px.xy, light_slice +\nview_proj * model 齐次裁剪坐标)"]

    A -->|"仅当局部几何或源逻辑宽高/PPU变化时重算"| B
    C -->|"第 1 级缓存 100% 命中 (0 次几何重剖分)"| D
    B --> D
```

   - **第 1 级缓存键 `LocalShapeUvKey2D`**：仅包含局部几何哈希与源切片逻辑度量（Fill 为 `([rect_px[2], rect_px[3]], ppu, scale, uv_offset)`，Edge 为 `(rect_px[2], ppu, edge_uv_mode)`），**严禁包含** `texture` 槽号、图集页 `texture_size`、页内左上像素坐标 `[rect_px[0], rect_px[1]]` 或 `generation`。
   - **重烘焙行为**：修改 `.spriteatlas.ron` 的 `padding_px`（`2..=8`）或增删图集成员重烘焙并执行 `SpriteAssets::refresh()` 后，`LocalShapeUvKey2D` **100% 命中第 1 级缓存（`local_mesh_rebuild_count == 0`）**，仅以 $O(1)$ 重建 `QuadMaterial` 描述符；在 `Nearest` 下重烘焙前后像素差异 `MaxChannelDiff == 0`，在 `Linear` 下 `MaxChannelDiff <= 1`。

### 3.5 世界变换／负缩放镜像证明、画家序排序、2D 光照与像素相机契约

1. **宿主 `WorldTransform` 四项门禁与负缩放镜像双不变量证明**：
   对齐 `ShadowPolygon2D::transformed`，设 `model = world_transform.to_mat4()` 前三列基向量为 $\mathbf{x}, \mathbf{y}, \mathbf{z}$。提交前校验：① `model.is_finite()` 且第 4 行为 `[0, 0, 0, 1]`；② 平行世界 XY 平面 $|x_z| \le \|\mathbf{x}\|_2 \cdot 10^{-5} \;\land\; |y_z| \le \|\mathbf{y}\|_2 \cdot 10^{-5}$；③ 2D 非奇异雅可比 $J_{xy} = x_x y_y - x_y y_x \ne 0$、$(\mathbf{x}\times\mathbf{y})\cdot\mathbf{z} \ne 0$ 且 $|J_{xy}| A_{\text{local}} > 10^{-6}$；④ 6 平面视锥裁剪后三顶点满足 `p_clip.is_finite() && p_clip.w > 0.0`。
   - **零背面剔除与草顶朝外拓扑保向证明**：`OrderedQuadRenderer.projected_pipeline` 固定 `cull_mode: None`，故当单轴负缩放镜像使 $J_{xy} < 0$、NDC 三角形绕向反转为 CW 时，光栅化器完整保留全部三角形且重心插值无偏移。同时，外轨（`corner.y = 0.0` 草皮顶）与内轨（`corner.y = 1.0` 泥土根）在**局部归一化 CCW 环**上构造，随后经可逆仿射同胚 $T_{xy}: \mathbb{R}^2 \to \mathbb{R}^2$（$\det A_{xy} = J_{xy} \ne 0$）双射映射至世界平面：水平镜像 `scale = (-1, 1, 1)` 使左右切向翻转而草顶保持朝上；垂直镜像 `scale = (1, -1, 1)` 将顶面忠实镜像为洞顶天花板且草顶垂向下方开阔外部，泥土根部深植岩体内部，从拓扑上根除了法线内外翻转。

2. **画家序排序（`World2dDrawKind`）、通道先后与跨页保序切批**：
   - 扩展 `crates/me-render/src/sprite_pass.rs` 的同键决胜枚举为固定全序 **`Tilemap < Sprite < SpriteShape < Particle`**：
     ```rust
     pub enum World2dDrawKind {
         Tilemap,
         Sprite,
         SpriteShape,
         Particle,
     }
     ```
   - 主排序键复用 `world_sort_key(&shape.sorting_layer, shape.order_in_layer, model.w_axis.z, entity, hierarchy_order)`。
   - 同一 `SpriteShape2D` 内部恒定**先追加全部 Fill 子三角形，后追加全部 Edge 子三角形**，保证 `edge_offset < +1.0` 时铺边草皮正确覆盖在内部泥土填充之上。
   - 跨越 `128` 槽 `BindlessTextureTable` 页边界时自动切换 `@group(1)` 并发起新实例化批次，严禁跨页重排任何三角形的画家序。

3. **`LightMode2D` 与 `PixelPerfectCamera2D` 协同**：
   - `LightMode2D::Lit` 且含有效非 `Missing` 通道时，将其排序层位注册进 `frame_2d.rs` 的 `visible: u8` 掩码并为每个三角形绑定 `with_light_slice(slice)`；`LightMode2D::Unlit` 清零受光位原色直通。
   - 启用 `PixelPerfectCamera2D` 时，全部 `ProjectedTriangle` 以网格对齐的 `reference_projection` 直接连续光栅化至离屏 `reference_target`（$R_w \times R_h$，不对单个样条顶点做破坏共享边的独立像素吸附），再由 `PixelPerfectRenderer::composite` 按整数倍 `Nearest` 放大至最终目标。

---

## 4. 场景持久化、旧档零差异兼容、引用索引与编辑器交互契约

### 4.1 `EntityRecord` 挂载、旧场景零字节 diff 与参数化 `N -> N + 1` 归档升版

1. **`EntityRecord` 增量字段与旧档零差异保证**：
   在 `crates/me-scene/src/format.rs` 公开重导出 `pub use me_render::SpriteShape2D as SerializedSpriteShape2D;`，并在 `EntityRecord` 持久化字段末尾（`snapshot_record_id` 之前）新增：
   ```rust
   #[serde(default, skip_serializing_if = "Option::is_none")]
   pub sprite_shape_2d: Option<SerializedSpriteShape2D>,
   ```
   同步接线 `spawn_record`、`snapshot_record` 与 `RemovedEntity`。任何未挂载 `SpriteShape2D` 的历史 `.mscene.ron` 与 `.prefab.ron` 加载时自动获得 `sprite_shape_2d: None`；对当前版本未挂 `SpriteShape2D` 的既有场景执行“打开 $\to$ `Play` $\to$ `Stop` $\to$ `Save Scene`”，落盘 `.mscene.ron` 产生 **`0` 字节 diff**，双端渲染 **`0` 像素变化**。

2. **参数化 `N -> N + 1` 二进制归档升版协议（`MSCENE{N:02} -> MSCENE{N+1:02}`）**：
   令 `N` 等于合入主线时刻 `crates/me-scene/src/format.rs` 中的当前 `SCENE_SCHEMA_VERSION`（立项核实基线 `N = 19` $\implies$ `N + 1 = 20`，严禁硬编码覆盖并发任务版本）：
   - **Step 1**：新建 `crates/me-scene/src/format/legacy/v{N}.rs`（`<= 140` 行），冻结升版前 `EntityV{N}` 与 `SceneV{N}`，在 `From<EntityV{N}> for EntityRecord` 中补齐 `sprite_shape_2d: None`，导出 `decode_bin_v{N}`。
   - **Step 2**：在 `legacy.rs` 注册 `v{N}`，并在 `decode_bin_v2` 及 `legacy/v3.rs .. v{N-1}.rs` 所有构造 `EntityRecord` 的出口补齐 `sprite_shape_2d: None`。
   - **Step 3**：将 `SCENE_SCHEMA_VERSION` 更新为 `N + 1`；在 `binary.rs` 新增 `SCENE_BIN_MAGIC_V{N} = b"MSCENE{N:02}"`，将 `SCENE_BIN_MAGIC` 更新为 `b"MSCENE{N+1:02}"`，并在 `load_scene_bin` 挂载 `v{N}` 解码转交 `upgrade_scene`。
   - **Step 4**：在独立测试模块 `crates/me-scene/src/format/sprite_shape_2d_tests.rs`（`<= 220` 行）中断言 `MSCENE{N+1:02}` 读写逐字段恒等及冻结 `MSCENE{N:02}` 字节流无损升级。

### 4.2 资产引用索引、断链原样保护、Prefab 覆写与原子撤销事务

1. **资产引用图与显式保存规范化（对齐 `asset-reference-inspector.md`）**：
   - 在 `ReferenceHostComponent` 新增 `SpriteShape2D`（`component_order = 21`）。无论 `active`、`enabled`、`fill_enabled`、`edge_enabled` 为何值，均提取非空 `fill_sprite`（`slice_id == 0` 取 `"fill_sprite"`，`>= 1` 取 `"fill_sprite_slice_id"`）与 `edge_sprite`（`"edge_sprite"` / `"edge_sprite_slice_id"`）。
   - `Ctrl+S` 保存时仅对严格判定为 `ReferenceStatus::Resolved` 的槽位刷新 `guid` 与 `'/'` 相对路径；凡处于 `MissingAsset`、`MissingSidecar`、`MissingSubAsset`（失效 `slice_id`）、`DuplicateIdentity`、`CorruptTarget` 或 `InvalidPathHint` 的槽位，必须 **100% 字节级原样保留 `(guid, path, slice_id)`**（严禁将失效 `slice_id` 静默归零）。

2. **Prefab 实例覆写白名单（对齐 `prefab-instance-overrides.md`，共 18 个受控键）**：
   - 组件存在性前缀固定为 `"sprite_shape_2d"`。
   - 整条控制点环归入单一复合键 **`"sprite_shape_2d.control_points"`**（支持增删控点后一键 `Revert 'Control Points' to Prefab`）；双精灵三元组分别聚合为 **`"sprite_shape_2d.fill_sprite"`** 与 **`"sprite_shape_2d.edge_sprite"`**；其余 15 个标量／向量／枚举字段一一对应独立键，所有 `f32` 比对先执行 `-0.0 -> +0.0` 位级归一。

3. **双阶段参数校验与独立事务模块（`crates/me-scene/src/sprite_shape_transaction.rs` `<= 260` 行）**：
   - `SpriteShape2D::validate_params(&self)` 校验控制点数 $N \in [3, 64]$ 及第 1.3 节全部有限性与参数区间；`TransactionLog::dry_run` 与 `apply` 校验失败时返回 `TxError::InvalidSpriteShape2D`，拒绝污染内存。**拓扑自交（`SelfIntersecting`）与共线退化（`DegenerateContour`）不阻断事务**，确保用户可在视口拖拽经过自交态并自由 `Ctrl+Z / Ctrl+Y`。
   - 新增 `SceneOp::{SpawnSpriteShape2D, AddSpriteShape2D, UpdateSpriteShape2D, RemoveSpriteShape2D}` 与 `InverseOp::RestoreSpriteShape2D`；`UpdateSpriteShape2D` 同值时返回 `InverseOp::Noop`（不入栈、不置脏）；`rebind_op` 与 `rebind_inverse` 完整支持“编辑控点 $\to$ 删除实体 $\to$ `Ctrl+Z` 恢复实体 $\to$ `Ctrl+Z` 回退控点”及 `Play/Stop` 句柄重绑。

### 4.3 创建菜单、Scene 2D 样条切线 Gizmo、窄栏 Inspector 与 `Play/Stop` 隔离

1. **双创建入口**：
   - `GameObject > 2D Object > Sprite Shape`（ID `"CreateSpriteShapeBtn"`，同步 Hierarchy 与 Scene 2D 右键菜单）：提交 `SpawnSpriteShape2D` 创建默认 `2×2` CCW 四点正方形实体 `"Sprite Shape"`，自动选中并将 `selected_point = Some(0)`。
   - `Add Component > 2D > Sprite Shape 2D`（ID `"Add2D_SpriteShape2D"`）：已挂载时提示 `"Already added"` 置灰，含 Canvas `RectTransform` 时提示 `"UI RectTransform uses Canvas"` 置灰；点击提交 `AddSpriteShape2D`。

2. **Scene 2D 手柄优先级、切线耦合、无变形插点与单笔撤销合并（`sprite_shape_gizmo.rs`）**：

```mermaid
stateDiagram-v2
    [*] --> Idle: 选中含 SpriteShape2D 实体 (2D 视图 & !is_playing)
    Idle --> DragPoint: 左键按下 P2 ControlPoint(i)\n克隆保存 before (0 入栈)
    Idle --> DragTangent: 左键按下 P1 Left/RightTangent(i_sel)\n克隆保存 before (0 入栈)
    Idle --> Idle: 左键点击 P3 SegmentMidpoint(seg) (N < 64)\nDe Casteljau t=0.5 无变形分割并提交 1 笔事务
    Idle --> Idle: 按 Delete (N >= 4) 删点提交 1 笔事务 /\n按 Delete (N <= 3) 消费按键禁删保底

    DragPoint --> DragPoint: 鼠标移动实时更新局部坐标\n同帧刷新网格与红虚线自交预览 (0 入栈)
    DragTangent --> DragTangent: Continuous 反向共线保对侧固有模长 /\nBroken 单侧独立更新 (0 入栈)

    DragPoint --> Idle: 左键释放：复位 before 后合并提交唯一 1 条 UpdateSpriteShape2D
    DragTangent --> Idle: 左键释放：复位 before 后合并提交唯一 1 条 UpdateSpriteShape2D
    DragPoint --> Idle: Escape / 右键 / Ctrl+Z / Play：写回 before 取消预览 (0 入栈、0 脏残留)
    DragTangent --> Idle: Escape / 右键 / Ctrl+Z / Play：写回 before 取消预览 (0 入栈、0 脏残留)
```

   - **防穿透命中优先级**：**P1** 当前选中点非 `Linear` 切线手柄 `LeftTangent / RightTangent`（命中半径 `6.0 px`；`Continuous` 亮蓝 `#5AA9FF`、`Broken` 琥珀金 `#F5A623`）$>$ **P2** 控制点锚点 `ControlPoint(i)`（命中半径 `6.5 px`；未选中青色 `#22BCE8`、$i=0$ 带双环、选中洋红 `#F0507A`）$>$ **P3** 闭合段参数中点 `SegmentMidpoint(seg)`（$N < 64$ 时激活，位于 $B_{\text{seg}}(0.5)$，命中半径 `6.0 px`）。
   - **三态切线切换与拖拽耦合方程**：
     - 从 `Linear` 首次切至 `Continuous/Broken` 且原存储切线模长均 $\le 10^{-5}$ 时，沿前后邻点弦向 $\hat{\mathbf{u}} = (C_{\text{next}} - C_{\text{prev}})/\|C_{\text{next}} - C_{\text{prev}}\|_2$ 自动初始化平滑手柄 $l = -\frac{1}{3}\|C_i - C_{\text{prev}}\|_2 \hat{\mathbf{u}}$、$r = +\frac{1}{3}\|C_{\text{next}} - C_i\|_2 \hat{\mathbf{u}}$。
     - `Continuous` 模式下拖拽主动侧偏移 $\Delta$（$\|\Delta\|_2 > 10^{-5}$）时，对侧手柄读取拖拽按下瞬间快照 $C_{i,\text{before}}$ 的固有模长 $L_{\text{opp}}$ 更新为 $-L_{\text{opp}} \cdot \Delta / \|\Delta\|_2$，**严格反向共线且零模长漂移**（验算基准：$C_{2,\text{before}}.\text{left} = (-0.5, 0.0)$，拖右切至 $\Delta = (0.6, 0.8)$ 时输出 `left_tangent = [-0.3, -0.4]`，模长恒为 `0.5`）。
   - **De Casteljau $t = 0.5$ 中点无变形插点**：点击直线段中点插入 `Linear` 中点；点击三次贝塞尔段中点按第 2.2 节 $t = 0.5$ 递推更新左端出切 $\frac{1}{2} T_{\text{out}}(C_i)$、插入 `Continuous` 新控点 $C_{\text{new}}$（`position = P_mid`, `left_tangent = P_{012} - P_mid`, `right_tangent = P_{123} - P_mid`, `edge_scale = 0.5 * (s_i + s_j)`）并更新右端入切 $\frac{1}{2} T_{\text{in}}(C_j)$，分割前后曲线几何轨迹偏差为 **`0.0`（机器精度 $< 10^{-15}$）**，提交单条事务。
   - **`Delete` 保底 `3` 点禁删铁律**：当 `selected_point == Some(idx)` 时消费 `Delete` 按键（严禁穿透误删实体）；`N >= 4` 时删点并提交单笔事务；**`N <= 3` 时严禁删除**，保持组件与历史栈零变化并提示 `"SpriteShape2D requires at least 3 control points"`。

3. **`200px` 窄栏自适应 Inspector 与 `Play/Stop` 100% 恢复**：
   - `inspector_sprite_shape_2d.rs` 按 `Spline & Control Point`、`Fill`、`Edge`、`Sorting & Lighting` 四组排布；当面板内宽 `< 230px`（最低至 `200px`）时，双分量输入框自动折为上下双子行，`[Linear | Cont. | Broken]` 紧凑总宽 `174px <= 188px`，零截断可点击；滑块与拾色拖拽松手合并为单条事务。
   - `Enter Play` 前取消未松手拖拽，将全场景 `SpriteShape2D`、选中控点、`Undo/Redo` 栈与 `scene_dirty` 封存至 `edit_snapshot`；运行期允许任意动态修改；`Stop` 后 100% 逐字节还原编辑态数据并通过 `rebind_scene_entities` 恢复历史栈可用性。

---

## 5. 原创确定性夹具包、双端像素真值表与零残留验证规程

### 5.1 夹具目录拓扑、稳定 `AssetGuid` 分配与纯标准库纹理生成器

实现阶段在 `assets/sprite-shape-2d/` 下创建原创无版权依赖夹具包，所有入库资产必须配对 `schema_version: 2` 的 `.meta` 侧车并通过 `npm run check:asset-meta`。固定 `AssetGuid` 采用 `"SS2D"`（十进制字节 `83, 83, 50, 68`）前缀：

| 资产编号 | 工程内相对路径 | `ImporterKind` | 固定 `AssetGuid` 十进制字节元组 | 用途说明 |
| :---: | :--- | :---: | :--- | :--- |
| `#1` | `assets/sprite-shape-2d/Textures/TerrainFill.png` | `Sprite` | `(83, 83, 50, 68, 0, 1, 64, 1, 128, 0, 0, 0, 0, 0, 0, 1)` | `16 × 16` 双色象限棋盘岩石填充纹理（`Nearest`, `PPU = 16.0`, $W_{\text{fill}} = H_{\text{fill}} = 1.0$）：左上／右下深褐 `(92, 64, 51, 255)`，右上／左下暖棕 `(140, 98, 57, 255)`。 |
| `#2` | `assets/sprite-shape-2d/Textures/GrassEdge.png` | `Sprite` | `(83, 83, 50, 68, 0, 1, 64, 1, 128, 0, 0, 0, 0, 0, 0, 2)` | `32 × 16` 上草下土＋左右双绿段铺边纹理（`Nearest`, `PPU = 16.0`, $L_{\text{tile}} = 2.0$）：上左翠绿 `(34, 197, 94, 255)`、上右亮青绿 `(16, 185, 129, 255)`、下半金土色 `(217, 119, 6, 255)`。 |
| `#3` | `assets/sprite-shape-2d/Atlases/TerrainShape.spriteatlas.ron` | `SpriteAtlas` | `(83, 83, 50, 68, 0, 1, 64, 1, 128, 0, 0, 0, 0, 0, 0, 3)` | 收录 `Folder(path: "assets/sprite-shape-2d/Textures")`，基线 `max_page_size: 2048, padding_px: 2`。 |
| `#4` | `assets/sprite-shape-2d/scenes/ConcaveCurveAndSeam.mscene.ron` | `Scene` | `(83, 83, 50, 68, 0, 1, 64, 1, 128, 0, 0, 0, 0, 0, 0, 4)` | 验收场景 1：凹湾岛屿、三次贝塞尔圆拱、`SeamlessStretch` 闭合接缝与锐角 `Bevel` 平切。 |
| `#5` | `assets/sprite-shape-2d/scenes/TransformMirrorAndSelfIntersect.mscene.ron` | `Scene` | `(83, 83, 50, 68, 0, 1, 64, 1, 128, 0, 0, 0, 0, 0, 0, 5)` | 验收场景 2：`+90°` 旋转、水平／垂直负缩放镜像、画家序叠放与蝴蝶结自交硬拦截。 |
| `#9` | `<sandbox>/proj_pad8/assets/sprite-shape-2d/Textures/DecoyBanner.png` | `Sprite` | `(83, 83, 50, 68, 0, 1, 64, 1, 128, 0, 0, 0, 0, 0, 0, 9)` | **仅限验证沙箱写入（严禁入库）**：`64 × 32` 珊瑚橙 `(249, 115, 22, 255)`，重烘焙时抢占图集页 `[0, 0]` 迫使 `#1`、`#2` 发生像素位移。 |

> [!IMPORTANT]
> **`AssetGuid` 的 RON 语法铁律**：`crates/me-base/src/id.rs` 定义 `pub struct AssetGuid(pub [u8; 16]);`。在 `.meta` 中必须写为双括号 `guid: ((83, 83, ..., 1))`，在 `.mscene.ron` 中 `Option<AssetGuid>` 必须写为三括号 `Some(((83, 83, ..., 1)))`，严禁写成十六进制字符串。

纯 Python 标准库（`struct`、`zlib`、`hashlib`）确定性 PNG 生成函数与固定 SHA-256 校验值如下：

```python
#!/usr/bin/env python3
"""Deterministic stdlib-only PNG generator for assets/sprite-shape-2d/."""
import hashlib, pathlib, struct, zlib


def encode_png_rgba8(width: int, height: int, rgba: bytes) -> bytes:
    assert len(rgba) == width * height * 4
    def chunk(tag: bytes, payload: bytes) -> bytes:
        crc = zlib.crc32(tag + payload) & 0xFFFFFFFF
        return struct.pack(">I", len(payload)) + tag + payload + struct.pack(">I", crc)
    stride = width * 4
    raw = bytearray()
    for y in range(height):
        raw.append(0)
        raw.extend(rgba[y * stride : (y + 1) * stride])
    ihdr = struct.pack(">IIBBBBB", width, height, 8, 6, 0, 0, 0)
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", ihdr) + chunk(b"IDAT", zlib.compress(bytes(raw), 9)) + chunk(b"IEND", b"")


def generate_sprite_shape_textures(out_dir: pathlib.Path, include_sandbox_decoy: bool = False) -> None:
    out_dir.mkdir(parents=True, exist_ok=True)
    dark, warm = bytes((92, 64, 51, 255)), bytes((140, 98, 57, 255))
    fill_png = encode_png_rgba8(16, 16, b"".join(
        dark if (((x // 8) + (y // 8)) & 1) == 0 else warm for y in range(16) for x in range(16)
    ))
    assert hashlib.sha256(fill_png).hexdigest() == "62ba4b0c79041c0b4c4f69dc4b886d6b9a0e48bb06d38bf971206bd5f4305407"
    (out_dir / "TerrainFill.png").write_bytes(fill_png)

    emerald, teal, soil = bytes((34, 197, 94, 255)), bytes((16, 185, 129, 255)), bytes((217, 119, 6, 255))
    edge_png = encode_png_rgba8(32, 16, b"".join(
        (emerald if x < 16 else teal) if y < 8 else soil for y in range(16) for x in range(32)
    ))
    assert hashlib.sha256(edge_png).hexdigest() == "58d00268e9d66219f4bbdee81ced629ea7e770c8a37c4383d4ab251e54600896"
    (out_dir / "GrassEdge.png").write_bytes(edge_png)

    if include_sandbox_decoy:
        decoy_png = encode_png_rgba8(64, 32, bytes((249, 115, 22, 255)) * (64 * 32))
        assert hashlib.sha256(decoy_png).hexdigest() == "25876c252c1b2e933d20df0296a3c921366f4e1be0e0eb07093f2a803c9c317d"
        (out_dir / "DecoyBanner.png").write_bytes(decoy_png)
```

### 5.2 统一相机像素映射与七维验收场景像素真值表

1. **离屏正交相机与像素中心双射基线**：
   - 分辨率固定为 **`640 × 360`**（`Rgba8UnormSrgb`），清屏色 `(0.07058824, 0.09411765, 0.14901961, 1.0)` 对应精确 sRGB8 清屏深空蓝 **`(18, 24, 38, 255)`**。
   - 正交相机 `translation = (0.0, 0.0, 10.0)`，`orthographic_size = 4.5`（可视世界 `[-8.0, +8.0] × [-4.5, +4.5]`，每世界单位精确对应 **`40.0 px`**），零 `Light2D` 原色直通。左上角整数像素 $(p_x, p_y) \in [0, 639] \times [0, 359]$ 的片元中心世界坐标为：
     $$x_{\text{frag}}(p_x) = \frac{(p_x + 0.5) - 320.0}{40.0}, \qquad y_{\text{frag}}(p_y) = \frac{180.0 - (p_y + 0.5)}{40.0}$$

2. **场景 1：`ConcaveCurveAndSeam.mscene.ron`（覆盖维度 ① 凹轮廓填充、② 曲线采样、③ 闭合接缝与锐角平切）**：
   > 注：下方 `schema_version: 20` 对应当前基线 `N = 19` 升版后的 `N + 1`；合入时按实际 `SCENE_SCHEMA_VERSION` 填写。

```ron
(
    schema_version: 20,
    name: "SpriteShape2D_ConcaveCurveAndSeam",
    physics_2d: (gravity: (0.0, -9.81)),
    entities: [
        (
            stable_id: 1,
            name: "MainCamera2D",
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
                orthographic_size: 4.5,
                fov_y_degrees: 60.0,
                near: 0.1,
                far: 100.0,
                clear_flags: SolidColor,
                clear_color: (0.07058824, 0.09411765, 0.14901961, 1.0),
                active: true,
                pixel_perfect_2d: None,
            )),
        ),
        (
            stable_id: 2,
            name: "ConcaveArchIsland",
            tag: "",
            active: true,
            layer: 0,
            is_static: true,
            parent_id: None,
            sibling_index: 1,
            translation: (0.0, 0.0, 0.0),
            rotation: (0.0, 0.0, 0.0, 1.0),
            scale: (1.0, 1.0, 1.0),
            sprite_shape_2d: Some((
                enabled: true,
                control_points: [
                    (position: (-4.0, -3.0), mode: Linear, left_tangent: (0.0, 0.0), right_tangent: (0.0, 0.0), edge_scale: 1.0),
                    (position: (-1.5, -3.0), mode: Linear, left_tangent: (0.0, 0.0), right_tangent: (0.0, 0.0), edge_scale: 1.0),
                    (position: (-1.5, -1.6), mode: Linear, left_tangent: (0.0, 0.0), right_tangent: (0.0, 0.0), edge_scale: 1.0),
                    (position: (-4.2, -1.6), mode: Linear, left_tangent: (0.0, 0.0), right_tangent: (0.0, 0.0), edge_scale: 1.0),
                    (position: (-4.2, 0.6), mode: Linear, left_tangent: (0.0, 0.0), right_tangent: (0.0, 0.0), edge_scale: 1.0),
                    (position: (-1.5, 0.6), mode: Linear, left_tangent: (0.0, 0.0), right_tangent: (0.0, 0.0), edge_scale: 1.0),
                    (position: (-1.5, 1.5), mode: Broken, left_tangent: (0.0, 0.0), right_tangent: (0.0, 2.0), edge_scale: 1.0),
                    (position: (-6.9, 1.5), mode: Broken, left_tangent: (0.0, 2.0), right_tangent: (0.0, 0.0), edge_scale: 1.0),
                    (position: (-6.9, -3.0), mode: Linear, left_tangent: (0.0, 0.0), right_tangent: (0.0, 0.0), edge_scale: 1.0),
                ],
                spline_detail_tolerance: 0.01,
                fill_enabled: true,
                fill_sprite_guid: Some(((83, 83, 50, 68, 0, 1, 64, 1, 128, 0, 0, 0, 0, 0, 0, 1))),
                fill_sprite_path: "assets/sprite-shape-2d/Textures/TerrainFill.png",
                fill_sprite_slice_id: 0,
                fill_color: (1.0, 1.0, 1.0, 1.0),
                fill_pixels_per_unit_scale: 1.0,
                fill_uv_offset: (0.0, 0.0),
                edge_enabled: true,
                edge_sprite_guid: Some(((83, 83, 50, 68, 0, 1, 64, 1, 128, 0, 0, 0, 0, 0, 0, 2))),
                edge_sprite_path: "assets/sprite-shape-2d/Textures/GrassEdge.png",
                edge_sprite_slice_id: 0,
                edge_color: (1.0, 1.0, 1.0, 1.0),
                edge_width: 0.6,
                edge_offset: 0.0,
                edge_uv_mode: SeamlessStretch,
                miter_limit: 2.0,
                sorting_layer: "Default",
                order_in_layer: 0,
            )),
        ),
        (
            stable_id: 3,
            name: "AcuteMiterBevelSpire",
            tag: "",
            active: true,
            layer: 0,
            is_static: true,
            parent_id: None,
            sibling_index: 2,
            translation: (0.0, 0.0, 0.0),
            rotation: (0.0, 0.0, 0.0, 1.0),
            scale: (1.0, 1.0, 1.0),
            sprite_shape_2d: Some((
                enabled: true,
                control_points: [
                    (position: (2.5, -2.8), mode: Linear, left_tangent: (0.0, 0.0), right_tangent: (0.0, 0.0), edge_scale: 1.0),
                    (position: (5.5, -2.8), mode: Linear, left_tangent: (0.0, 0.0), right_tangent: (0.0, 0.0), edge_scale: 1.0),
                    (position: (4.0, 2.6), mode: Linear, left_tangent: (0.0, 0.0), right_tangent: (0.0, 0.0), edge_scale: 1.0),
                ],
                spline_detail_tolerance: 0.01,
                fill_enabled: true,
                fill_sprite_guid: Some(((83, 83, 50, 68, 0, 1, 64, 1, 128, 0, 0, 0, 0, 0, 0, 1))),
                fill_sprite_path: "assets/sprite-shape-2d/Textures/TerrainFill.png",
                fill_sprite_slice_id: 0,
                fill_color: (1.0, 1.0, 1.0, 1.0),
                fill_pixels_per_unit_scale: 1.0,
                fill_uv_offset: (0.0, 0.0),
                edge_enabled: true,
                edge_sprite_guid: Some(((83, 83, 50, 68, 0, 1, 64, 1, 128, 0, 0, 0, 0, 0, 0, 2))),
                edge_sprite_path: "assets/sprite-shape-2d/Textures/GrassEdge.png",
                edge_sprite_slice_id: 0,
                edge_color: (1.0, 1.0, 1.0, 1.0),
                edge_width: 0.6,
                edge_offset: 0.0,
                edge_uv_mode: SeamlessStretch,
                miter_limit: 2.0,
                sorting_layer: "Default",
                order_in_layer: 1,
            )),
        ),
    ],
)
```

   - **场景 1 几何与 13 探针真值表**（`ConcaveArchIsland` 圆拱段 `6->7` 细分为 `22` 弦，实测最大法向误差 `0.009639 <= 0.010`，$M = 30$，周长 $L_{\text{loop}} = 26.586629 \implies N_{\text{rep}} = 13$；`AcuteMiterBevelSpire` 顶角 $m_2 = 3.736308 > 2.0 \implies \text{Bevel}$ 平切于 $y = 2.680293$；每探针通道容差 `<= 1`）：

| 探针 | 像素 `(px, py)` | 世界坐标 `(x_frag, y_frag)` | 期望 RGBA 真值 | 验收维度与几何判定依据 |
| :---: | :---: | :---: | :---: | :--- |
| `S1-P01` | `(208, 200)` | `(-2.7875, -0.5125)` | **`(18, 24, 38, 255)`** | **① 凹湾外部零误填**：处于岛屿凸包内部但属多边形外部凹湾，验证耳切零越界。 |
| `S1-P02` | `(110, 170)` | `(-5.2375, +0.2375)` | **`(92, 64, 51, 255)`** | **① 填充瓦片右下象限**：单元 `[-6,-5]×[0,1]` 内 `corner = (0.7625, 0.7625)` 命中深褐。 |
| `S1-P03` | `(90, 170)` | `(-5.7375, +0.2375)` | **`(140, 98, 57, 255)`** | **① 填充瓦片左下象限**：同单元左半 `corner = (0.2625, 0.7625)` 命中暖棕。 |
| `S1-P04` | `(110, 210)` | `(-5.2375, -0.7625)` | **`(92, 64, 51, 255)`** | **① 填充 `1.0` 单位周期重复**：相对 `S1-P02` 下移 `40 px`，命中下一瓦片同相位深褐。 |
| `S1-P05` | `(176, 54)` | `(-3.5875, +3.1375)` | **`(34, 197, 94, 255)`** | **② 圆拱曲线外沿前半周期**：拱顶 $B(0.5)=(-4.2, +3.0)$ 右侧外扩草皮翠绿带。 |
| `S1-P06` | `(144, 54)` | `(-4.3875, +3.1375)` | **`(16, 185, 129, 255)`** | **② 圆拱曲线外沿后半周期**：沿圆拱弧长跨过半周期切换为亮青绿。 |
| `S1-P07` | `(152, 66)` | `(-4.1875, +2.8375)` | **`(217, 119, 6, 255)`** | **② 圆拱曲线内沿泥土根部**：拱顶正下方内轨 `y ∈ [+2.70, +3.00)` 金土色。 |
| `S1-P08` | `(152, 92)` | `(-4.1875, +2.1875)` | **`(92, 64, 51, 255)`** | **② 曲线拱腹内部填充**：高于控制弦 $y = 1.50$，证明填充紧贴细分曲线而非粗弦。 |
| `S1-P09` | `(152, 40)` | `(-4.1875, +3.4875)` | **`(18, 24, 38, 255)`** | **② 圆拱外包络上界**：高于拱顶外沿 $y = 3.30$，证明曲线采样无过冲。 |
| `S1-P10` | `(159, 305)` | `(-4.0125, -3.1375)` | **`(16, 185, 129, 255)`** | **③ 闭合点 $q_0$ 左邻像素**：第 `13` 周期末端 `u = 0.9939` 亮青绿（漏做 `SeamlessStretch` 则误变翠绿）。 |
| `S1-P11` | `(160, 305)` | `(-3.9875, -3.1375)` | **`(34, 197, 94, 255)`** | **③ 闭合点 $q_0$ 右邻像素**：紧邻 `159->160` 切换至第 `1` 周期起点 `u = 0.0061` 翠绿，零断缝漏底。 |
| `S1-P12` | `(480, 76)` | `(+4.0125, +2.5875)` | **`(34, 197, 94, 255)`** | **③ 锐角 `Bevel` 平切帽内部**：位于尖峰 $y=2.60$ 与平切顶边 $y=2.6803$ 之间。 |
| `S1-P13` | `(480, 60)` | `(+4.0125, +2.9875)` | **`(18, 24, 38, 255)`** | **③ 锐角 `miter_limit = 2.0` 截断外侧**：未截断尖刺高达 $y=3.7209$，此处保持纯净清屏蓝。 |

3. **场景 2：`TransformMirrorAndSelfIntersect.mscene.ron`（覆盖维度 ④ 旋转／镜像／画家序、⑤ 自交硬拦截）**：

```ron
(
    schema_version: 20,
    name: "SpriteShape2D_TransformMirrorAndSelfIntersect",
    physics_2d: (gravity: (0.0, -9.81)),
    entities: [
        (
            stable_id: 1,
            name: "MainCamera2D",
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
                orthographic_size: 4.5,
                fov_y_degrees: 60.0,
                near: 0.1,
                far: 100.0,
                clear_flags: SolidColor,
                clear_color: (0.07058824, 0.09411765, 0.14901961, 1.0),
                active: true,
                pixel_perfect_2d: None,
            )),
        ),
        (
            stable_id: 2,
            name: "Rotated90CCWPlatform",
            tag: "",
            active: true,
            layer: 0,
            is_static: true,
            parent_id: None,
            sibling_index: 1,
            translation: (-5.0, 1.5, 0.0),
            rotation: (0.0, 0.0, 0.70710678, 0.70710678),
            scale: (1.0, 1.0, 1.0),
            sprite_shape_2d: Some((
                enabled: true,
                control_points: [
                    (position: (-0.6, -0.5), mode: Linear, left_tangent: (0.0, 0.0), right_tangent: (0.0, 0.0), edge_scale: 1.0),
                    (position: (0.6, -0.5), mode: Linear, left_tangent: (0.0, 0.0), right_tangent: (0.0, 0.0), edge_scale: 1.0),
                    (position: (1.2, 1.2), mode: Linear, left_tangent: (0.0, 0.0), right_tangent: (0.0, 0.0), edge_scale: 1.0),
                    (position: (-1.2, 1.2), mode: Linear, left_tangent: (0.0, 0.0), right_tangent: (0.0, 0.0), edge_scale: 1.0),
                ],
                spline_detail_tolerance: 0.01,
                fill_enabled: true,
                fill_sprite_guid: Some(((83, 83, 50, 68, 0, 1, 64, 1, 128, 0, 0, 0, 0, 0, 0, 1))),
                fill_sprite_path: "assets/sprite-shape-2d/Textures/TerrainFill.png",
                fill_sprite_slice_id: 0,
                fill_color: (1.0, 1.0, 1.0, 1.0),
                fill_pixels_per_unit_scale: 1.0,
                fill_uv_offset: (0.0, 0.0),
                edge_enabled: true,
                edge_sprite_guid: Some(((83, 83, 50, 68, 0, 1, 64, 1, 128, 0, 0, 0, 0, 0, 0, 2))),
                edge_sprite_path: "assets/sprite-shape-2d/Textures/GrassEdge.png",
                edge_sprite_slice_id: 0,
                edge_color: (1.0, 1.0, 1.0, 1.0),
                edge_width: 0.6,
                edge_offset: 0.0,
                edge_uv_mode: SeamlessStretch,
                miter_limit: 2.0,
                sorting_layer: "Default",
                order_in_layer: 0,
            )),
        ),
        (
            stable_id: 3,
            name: "MirroredVertCeilingPlatform",
            tag: "",
            active: true,
            layer: 0,
            is_static: true,
            parent_id: None,
            sibling_index: 2,
            translation: (0.2, -1.2, 0.0),
            rotation: (0.0, 0.0, 0.0, 1.0),
            scale: (1.0, -1.0, 1.0),
            sprite_shape_2d: Some((
                enabled: true,
                control_points: [
                    (position: (-0.6, -0.5), mode: Linear, left_tangent: (0.0, 0.0), right_tangent: (0.0, 0.0), edge_scale: 1.0),
                    (position: (0.6, -0.5), mode: Linear, left_tangent: (0.0, 0.0), right_tangent: (0.0, 0.0), edge_scale: 1.0),
                    (position: (1.2, 1.2), mode: Linear, left_tangent: (0.0, 0.0), right_tangent: (0.0, 0.0), edge_scale: 1.0),
                    (position: (-1.2, 1.2), mode: Linear, left_tangent: (0.0, 0.0), right_tangent: (0.0, 0.0), edge_scale: 1.0),
                ],
                spline_detail_tolerance: 0.01,
                fill_enabled: true,
                fill_sprite_guid: Some(((83, 83, 50, 68, 0, 1, 64, 1, 128, 0, 0, 0, 0, 0, 0, 1))),
                fill_sprite_path: "assets/sprite-shape-2d/Textures/TerrainFill.png",
                fill_sprite_slice_id: 0,
                fill_color: (1.0, 1.0, 1.0, 1.0),
                fill_pixels_per_unit_scale: 1.0,
                fill_uv_offset: (0.0, 0.0),
                edge_enabled: true,
                edge_sprite_guid: Some(((83, 83, 50, 68, 0, 1, 64, 1, 128, 0, 0, 0, 0, 0, 0, 2))),
                edge_sprite_path: "assets/sprite-shape-2d/Textures/GrassEdge.png",
                edge_sprite_slice_id: 0,
                edge_color: (1.0, 1.0, 1.0, 1.0),
                edge_width: 0.6,
                edge_offset: 0.0,
                edge_uv_mode: SeamlessStretch,
                miter_limit: 2.0,
                sorting_layer: "Default",
                order_in_layer: 5,
            )),
        ),
        (
            stable_id: 4,
            name: "MirroredHorizFrontPlatform",
            tag: "",
            active: true,
            layer: 0,
            is_static: true,
            parent_id: None,
            sibling_index: 3,
            translation: (-3.8, 0.6, 0.0),
            rotation: (0.0, 0.0, 0.0, 1.0),
            scale: (-1.0, 1.0, 1.0),
            sprite_shape_2d: Some((
                enabled: true,
                control_points: [
                    (position: (-0.6, -0.5), mode: Linear, left_tangent: (0.0, 0.0), right_tangent: (0.0, 0.0), edge_scale: 1.0),
                    (position: (0.6, -0.5), mode: Linear, left_tangent: (0.0, 0.0), right_tangent: (0.0, 0.0), edge_scale: 1.0),
                    (position: (1.2, 1.2), mode: Linear, left_tangent: (0.0, 0.0), right_tangent: (0.0, 0.0), edge_scale: 1.0),
                    (position: (-1.2, 1.2), mode: Linear, left_tangent: (0.0, 0.0), right_tangent: (0.0, 0.0), edge_scale: 1.0),
                ],
                spline_detail_tolerance: 0.01,
                fill_enabled: true,
                fill_sprite_guid: Some(((83, 83, 50, 68, 0, 1, 64, 1, 128, 0, 0, 0, 0, 0, 0, 1))),
                fill_sprite_path: "assets/sprite-shape-2d/Textures/TerrainFill.png",
                fill_sprite_slice_id: 0,
                fill_color: (1.0, 1.0, 1.0, 1.0),
                fill_pixels_per_unit_scale: 1.0,
                fill_uv_offset: (0.0, 0.0),
                edge_enabled: true,
                edge_sprite_guid: Some(((83, 83, 50, 68, 0, 1, 64, 1, 128, 0, 0, 0, 0, 0, 0, 2))),
                edge_sprite_path: "assets/sprite-shape-2d/Textures/GrassEdge.png",
                edge_sprite_slice_id: 0,
                edge_color: (1.0, 1.0, 1.0, 1.0),
                edge_width: 0.6,
                edge_offset: 0.0,
                edge_uv_mode: SeamlessStretch,
                miter_limit: 2.0,
                sorting_layer: "Default",
                order_in_layer: 10,
            )),
        ),
        (
            stable_id: 5,
            name: "SelfIntersectingShape",
            tag: "",
            active: true,
            layer: 0,
            is_static: true,
            parent_id: None,
            sibling_index: 4,
            translation: (5.0, 0.0, 0.0),
            rotation: (0.0, 0.0, 0.0, 1.0),
            scale: (1.0, 1.0, 1.0),
            sprite_shape_2d: Some((
                enabled: true,
                control_points: [
                    (position: (-1.5, -1.5), mode: Linear, left_tangent: (0.0, 0.0), right_tangent: (0.0, 0.0), edge_scale: 1.0),
                    (position: (1.5, 1.5), mode: Linear, left_tangent: (0.0, 0.0), right_tangent: (0.0, 0.0), edge_scale: 1.0),
                    (position: (1.5, -1.5), mode: Linear, left_tangent: (0.0, 0.0), right_tangent: (0.0, 0.0), edge_scale: 1.0),
                    (position: (-1.5, 1.5), mode: Linear, left_tangent: (0.0, 0.0), right_tangent: (0.0, 0.0), edge_scale: 1.0),
                ],
                spline_detail_tolerance: 0.01,
                fill_enabled: true,
                fill_sprite_guid: Some(((83, 83, 50, 68, 0, 1, 64, 1, 128, 0, 0, 0, 0, 0, 0, 1))),
                fill_sprite_path: "assets/sprite-shape-2d/Textures/TerrainFill.png",
                fill_sprite_slice_id: 0,
                fill_color: (1.0, 1.0, 1.0, 1.0),
                fill_pixels_per_unit_scale: 1.0,
                fill_uv_offset: (0.0, 0.0),
                edge_enabled: true,
                edge_sprite_guid: Some(((83, 83, 50, 68, 0, 1, 64, 1, 128, 0, 0, 0, 0, 0, 0, 2))),
                edge_sprite_path: "assets/sprite-shape-2d/Textures/GrassEdge.png",
                edge_sprite_slice_id: 0,
                edge_color: (1.0, 1.0, 1.0, 1.0),
                edge_width: 0.6,
                edge_offset: 0.0,
                edge_uv_mode: SeamlessStretch,
                miter_limit: 2.0,
                sorting_layer: "Default",
                order_in_layer: 20,
            )),
        ),
    ],
)
```

   - **场景 2 的 13 探针真值表**（每探针具 `7×7` 同色裕度，通道容差 `<= 1`）：

| 探针 | 像素 `(px, py)` | 世界坐标 `(x_frag, y_frag)` | 期望 RGBA 真值 | 退化缺陷下的错误颜色 | 验收维度与几何判定依据 |
| :---: | :---: | :---: | :---: | :---: | :--- |
| `S2-P01` | `(66, 112)` | `(-6.3375, +1.6875)` | **`(34, 197, 94, 255)`** | 未旋转为 `(18, 24, 38, 255)` | **④ `+90°` 旋转顶边转左（外草上段）**：原局部顶边 $y_{\text{local}}=+1.2$ 旋至 $x=-6.20$，草顶朝左外部。 |
| `S2-P02` | `(66, 136)` | `(-6.3375, +1.0875)` | **`(16, 185, 129, 255)`** | 未旋转为 `(18, 24, 38, 255)` | **④ `+90°` 旋转顶边转左（外草下段）**：沿左竖边推进半周期切换为亮青绿。 |
| `S2-P03` | `(78, 112)` | `(-6.0375, +1.6875)` | **`(217, 119, 6, 255)`** | 法线翻转时为草绿 | **④ `+90°` 旋转内沿泥土**：位于左轮廓线右侧内部带 `x ∈ (-6.20, -5.90]`。 |
| `S2-P04` | `(88, 112)` | `(-5.7875, +1.6875)` | **`(92, 64, 51, 255)`** | 变换缺失时为清屏色 | **④ `+90°` 旋转内部填充**：局部网格随刚体旋转，命中深褐象限。 |
| `S2-P05` | `(124, 132)` | `(-4.8875, +1.1875)` | **`(34, 197, 94, 255)`** | 画家序颠倒为 `(140, 98, 57, 255)` | **④ 画家序叠放决胜**：前景 `order_in_layer = 10` 草皮覆盖背景 `order_in_layer = 0` 暖棕填充。 |
| `S2-P06` | `(160, 102)` | `(-3.9875, +1.9375)` | **`(34, 197, 94, 255)`** | 背面剔除时为清屏色 | **④ 水平镜像 `scale = (-1,1,1)` 顶边左半**：$J_{xy}<0$ 零剔除，顶边左半镜像为翠绿且草顶朝上。 |
| `S2-P07` | `(196, 102)` | `(-3.0875, +1.9375)` | **`(16, 185, 129, 255)`** | 未镜像时为翠绿 | **④ 水平镜像 `scale = (-1,1,1)` 顶边右半**：左右切向对调，右半呈现亮青绿。 |
| `S2-P08` | `(184, 114)` | `(-3.3875, +1.6375)` | **`(217, 119, 6, 255)`** | 法线内翻时为草绿 | **④ 水平镜像内沿泥土**：顶边下方 `y ∈ [+1.50, +1.80)` 泥土根部朝内。 |
| `S2-P09` | `(336, 282)` | `(+0.4125, -2.5625)` | **`(34, 197, 94, 255)`** | 被剔除为清屏色；翻转时为金土 | **④ 垂直镜像 `scale = (1,-1,1)` 下外沿草皮**：冠顶镜像至底部 $y=-2.40$，草顶垂向下方外部。 |
| `S2-P10` | `(336, 270)` | `(+0.4125, -2.2625)` | **`(217, 119, 6, 255)`** | 法线内翻时为草绿 | **④ 垂直镜像内沿泥土**：底部轮廓线上方内部侧 `y ∈ (-2.40, -2.10]` 保持金土色。 |
| `S2-P11` | `(316, 236)` | `(-0.0875, -1.4125)` | **`(92, 64, 51, 255)`** | 背面剔除时为清屏色 | **④ 垂直镜像内部填充**：负行列式下耳切子三角形零剔除完整光栅化。 |
| `S2-P12` | `(520, 180)` | `(+5.0125, -0.0125)` | **`(18, 24, 38, 255)`** | 未拦截自交时漏绘 | **⑤ 蝴蝶结自交交点硬拦截**：段 `0` 与段 `2` 十字交叉，提交 `0` 三角形保持清屏色。 |
| `S2-P13` | `(520, 148)` | `(+5.0125, +0.7875)` | **`(18, 24, 38, 255)`** | 强行剖分时误填岩石 | **⑤ 蝴蝶结自交上叶硬拦截**：同场前 3 个合法平台正常渲染，自交实体区域保持清屏色。 |

4. **场景 3（沙箱重烘焙演练，覆盖维度 ⑥ `SpriteAtlas` 重烘焙零差异与 ⑦ 双端像素一致）**：
   - **阶段 A（`proj_pad2`）**：烘焙基线 `padding_px: 2` 图集，断言 `#1`、`#2` 均命中 `SpriteSampling::Atlas(_)`，抓取 `E_s1_pad2.png`、`P_s1_pad2.png`、`E_s2_pad2.png`、`P_s2_pad2.png`。
   - **阶段 B（`proj_pad8`）**：在沙箱副本插入 `#9 DecoyBanner.png`（`64 × 32` 抢占 `[0, 0]` 槽位），将 `padding_px` 改为 `8` 重烘焙，在存活 `Editor` 实例内调用 `SpriteAssets::refresh()`（断言 `local_mesh_rebuild_count == 0`），抓取 `E_s1_pad8.png`、`P_s1_pad8.png`、`E_s2_pad8.png`、`P_s2_pad8.png`。
   - **阶段 C（`SourceFallback`）**：删除沙箱 `page_0.mcook` 后启动 `Player` 抓取场景 1，断言退出码 `0`、命中 `SpriteSampling::SourceFallback` 且与 `P_s1_pad8.png` 保持 `MAE_RGB == 0.0`、`MaxChannelDiff == 0`。
   - **全画幅像素门禁**：同端重烘焙前后 `(E_pad2, E_pad8)` 与 `(P_pad2, P_pad8)` 要求 **`MAE_RGB == 0.000000`、`MaxChannelDiff <= 1`**；双端一致性 `(E_*, P_*)` 要求 **`MAE_RGB <= 0.50`、`MaxChannelDiff <= 2`**。

### 5.3 分 Crate 单元测试、无头编辑器检查项与零残留验证脚本

1. **按包轻量单元测试矩阵（`cargo test --locked -p <crate> --lib`，无窗口 `< 5s`）**：
   - `me-base`（`spline_shape_2d.rs`）：`bezier_flatness_respects_tolerance_and_s_inflection`、`winding_normalizes_cw_anchoring_q0_and_ear_clips_concave`、`stroke_joins_cover_exact_miter_inner_clamp_bevel_and_closed_seam`、`self_intersection_catches_bowtie_foldback_and_single_segment_loop`。
   - `me-gpu`（`projected_quad.rs`）：`world_projected_triangles_interleave_and_split_across_bindless_pages`。
   - `me-render`（`sprite_shape_pass.rs`）：`fill_clipping_and_edge_seamless_stretch_preserve_first_level_cache_on_rebake`。
   - `me-scene`（`format/sprite_shape_2d_tests.rs`）：`ron_and_rkyv_roundtrip_legacy_upgrade_and_atomic_transactions`。
   - `me-editor`（`headless_sprite_shape_2d.rs`）：`editor_gizmo_midpoint_insert_min3_guard_and_play_stop_restore`（覆盖 `SS3-01` 双菜单与重复拦截、`SS3-02` 连续拖拽单事务合并、`SS3-03` `Continuous/Broken` 切线往返、`SS3-04` De Casteljau 中点无变形插点、`SS3-05` `3` 点禁删保底、`SS3-06` 自交红虚线与自愈、`SS3-07` 引用图与失效 `slice_id` 保存保护、`SS3-08` Prefab 单字段还原、`SS3-09` 旧档 `0` 字节 diff 与 `MSCENE` 升版、`SS3-10` `Play -> Stop` 100% 恢复）。
   - `me-player`（`presentation/tests.rs`）：`player_preflight_blocks_broken_sprite_and_skips_self_intersecting_shape`。

2. **`--nographics --verify-sprite-shape-2d <sandbox_dir>` 无头验证入口契约**：
   全程使用 `GpuDevice::new_headless`（零原生窗口、零前台抢焦点），在 `<sandbox_dir>` 内执行 `SS3-01 .. SS3-10` 自检，生成阶段 A 工程副本 `<sandbox_dir>/proj_pad2` 与阶段 B 重烘焙副本 `<sandbox_dir>/proj_pad8`，输出 `E_s1_pad2.png`、`E_s2_pad2.png`、`E_s1_pad8.png`、`E_s2_pad8.png` 与 `editor_verify_report.json`（含 `atlas_sampling_verified: true`、`rebake_mesh_rebuilds: 0`、`self_intersect_warnings: 1`）。

3. **带进程强制回收与沙箱零残留自清理的批次验证脚本（PowerShell `try ... finally`）**：

```powershell
$ErrorActionPreference = 'Stop'
$repoRoot = (Resolve-Path 'G:\work\github\MEgine').Path
$sandbox  = Join-Path $repoRoot 'tmp\docs-artifacts\testing-batches\sprite-shape-2d-sandbox'
$spawnedPids = [System.Collections.Generic.List[int]]::new()

function Invoke-TrackedProcess {
    param(
        [Parameter(Mandatory)][string]$FilePath,
        [Parameter(Mandatory)][string[]]$ArgumentList
    )
    $proc = Start-Process -FilePath $FilePath -ArgumentList $ArgumentList `
        -WorkingDirectory $repoRoot -NoNewWindow -PassThru -Wait
    $spawnedPids.Add($proc.Id) | Out-Null
    if ($proc.ExitCode -ne 0) {
        throw "Process failed (exit $($proc.ExitCode)): $FilePath $($ArgumentList -join ' ')"
    }
}

try {
    Set-Location $repoRoot
    python scripts/check-arch.py
    if ($LASTEXITCODE -ne 0) { throw 'check-arch.py failed' }
    npm run check:asset-meta
    if ($LASTEXITCODE -ne 0) { throw 'check:asset-meta failed' }

    cargo test --locked -p me-base -p me-gpu -p me-render -p me-scene -p me-editor -p me-player --lib
    if ($LASTEXITCODE -ne 0) { throw 'unit tests failed' }

    cargo build --locked --release -p me-cli -p me-editor -p me-player
    if ($LASTEXITCODE -ne 0) { throw 'release build failed' }

    if (Test-Path -LiteralPath $sandbox) { Remove-Item -LiteralPath $sandbox -Recurse -Force }
    New-Item -ItemType Directory -Path $sandbox -Force | Out-Null

    $editorExe = Join-Path $repoRoot 'target\release\me-editor.exe'
    $playerExe = Join-Path $repoRoot 'target\release\me-player.exe'

    # 1. Editor 后台无头自检 + 生成 proj_pad2 / proj_pad8 沙箱工程与 E_*.png
    Invoke-TrackedProcess -FilePath $editorExe -ArgumentList @(
        '--nographics', '--verify-sprite-shape-2d', $sandbox
    )

    # 2. Player 双阶段 (pad2 & pad8) 640x360 无头抓帧 + 缺页 SourceFallback 验证
    foreach ($tag in @('pad2', 'pad8')) {
        $stageProj = Join-Path $sandbox "proj_$tag"
        foreach ($pair in @(
            @('s1', 'assets/sprite-shape-2d/scenes/ConcaveCurveAndSeam.mscene.ron'),
            @('s2', 'assets/sprite-shape-2d/scenes/TransformMirrorAndSelfIntersect.mscene.ron')
        )) {
            $outDir = Join-Path $sandbox "player_${tag}_$($pair[0])"
            New-Item -ItemType Directory -Path $outDir -Force | Out-Null
            Invoke-TrackedProcess -FilePath $playerExe -ArgumentList @(
                '--project', $stageProj, '--scene', $pair[1],
                '--width', '640', '--height', '360', '--frames', '0',
                '--nographics', '--out', $outDir
            )
            Copy-Item (Join-Path $outDir 'player.png') (Join-Path $sandbox "P_$($pair[0])_$tag.png") -Force
        }
    }

    $fbProj = Join-Path $sandbox 'proj_fallback'
    Copy-Item -Path (Join-Path $sandbox 'proj_pad8') -Destination $fbProj -Recurse -Force
    Get-ChildItem -Path (Join-Path $fbProj 'Library\Cache\sprite-atlas') -Filter '*.mcook' -Recurse |
        Remove-Item -Force
    $fbOut = Join-Path $sandbox 'player_fallback_s1'
    New-Item -ItemType Directory -Path $fbOut -Force | Out-Null
    Invoke-TrackedProcess -FilePath $playerExe -ArgumentList @(
        '--project', $fbProj, '--scene', 'assets/sprite-shape-2d/scenes/ConcaveCurveAndSeam.mscene.ron',
        '--width', '640', '--height', '360', '--frames', '0', '--nographics', '--out', $fbOut
    )
    Copy-Item (Join-Path $fbOut 'player.png') (Join-Path $sandbox 'P_s1_fallback.png') -Force

    # 3. 纯标准库 Python 逐像素真值断言
    $pyCheck = @'
import json, pathlib, struct, sys, zlib

sb = pathlib.Path(sys.argv[1])

def read_png_rgba8(path: pathlib.Path):
    data = path.read_bytes()
    assert data[:8] == b"\x89PNG\r\n\x1a\n"
    pos, w, h, idat = 8, 0, 0, bytearray()
    while pos < len(data):
        ln, tag = struct.unpack(">I4s", data[pos:pos+8])
        chunk = data[pos+8:pos+8+ln]
        pos += 12 + ln
        if tag == b"IHDR":
            w, h, bd, ct, *_ = struct.unpack(">IIBBBBB", chunk)
            assert (w, h, bd, ct) == (640, 360, 8, 6), (w, h, bd, ct)
        elif tag == b"IDAT":
            idat.extend(chunk)
    raw = zlib.decompress(bytes(idat))
    stride = w * 4
    out = bytearray(w * h * 4)
    pos = 0
    def paeth(a, b, c):
        p = a + b - c
        pa, pb, pc = abs(p - a), abs(p - b), abs(p - c)
        return a if (pa <= pb and pa <= pc) else (b if pb <= pc else c)
    for y in range(h):
        ft = raw[pos]; pos += 1
        row = bytearray(raw[pos:pos+stride]); pos += stride
        prev = out[(y-1)*stride : y*stride] if y > 0 else bytes(stride)
        for i in range(stride):
            a = row[i-4] if i >= 4 else 0
            b = prev[i]
            c = prev[i-4] if i >= 4 else 0
            if ft == 1: row[i] = (row[i] + a) & 0xFF
            elif ft == 2: row[i] = (row[i] + b) & 0xFF
            elif ft == 3: row[i] = (row[i] + ((a + b) >> 1)) & 0xFF
            elif ft == 4: row[i] = (row[i] + paeth(a, b, c)) & 0xFF
        out[y*stride:(y+1)*stride] = row
    return out

def px_at(buf, x, y):
    i = (y * 640 + x) * 4
    return tuple(buf[i:i+4])

def diff_metrics(a, b):
    n_px = 640 * 360
    rgb_sum, max_diff = 0, 0
    for i in range(0, len(a), 4):
        dr, dg, db, da = abs(a[i]-b[i]), abs(a[i+1]-b[i+1]), abs(a[i+2]-b[i+2]), abs(a[i+3]-b[i+3])
        rgb_sum += dr + dg + db
        max_diff = max(max_diff, dr, dg, db, da)
    return rgb_sum / (3.0 * n_px), max_diff

imgs = {k: read_png_rgba8(sb / f"{k}.png") for k in (
    "E_s1_pad2", "P_s1_pad2", "E_s1_pad8", "P_s1_pad8",
    "E_s2_pad2", "P_s2_pad2", "E_s2_pad8", "P_s2_pad8", "P_s1_fallback",
)}

s1_probes = [
    (208, 200, (18, 24, 38, 255)),   (110, 170, (92, 64, 51, 255)),   (90, 170, (140, 98, 57, 255)),
    (110, 210, (92, 64, 51, 255)),   (176, 54,  (34, 197, 94, 255)),  (144, 54, (16, 185, 129, 255)),
    (152, 66,  (217, 119, 6, 255)),  (152, 92,  (92, 64, 51, 255)),   (152, 40, (18, 24, 38, 255)),
    (159, 305, (16, 185, 129, 255)), (160, 305, (34, 197, 94, 255)),  (480, 76, (34, 197, 94, 255)),
    (480, 60,  (18, 24, 38, 255)),
]
s2_probes = [
    (66, 112,  (34, 197, 94, 255)),  (66, 136,  (16, 185, 129, 255)), (78, 112,  (217, 119, 6, 255)),
    (88, 112,  (92, 64, 51, 255)),   (124, 132, (34, 197, 94, 255)),  (160, 102, (34, 197, 94, 255)),
    (196, 102, (16, 185, 129, 255)), (184, 114, (217, 119, 6, 255)),  (336, 282, (34, 197, 94, 255)),
    (336, 270, (217, 119, 6, 255)),  (316, 236, (92, 64, 51, 255)),   (520, 180, (18, 24, 38, 255)),
    (520, 148, (18, 24, 38, 255)),
]

for key in ("E_s1_pad2", "P_s1_pad2", "E_s1_pad8", "P_s1_pad8", "P_s1_fallback"):
    for x, y, exp in s1_probes:
        got = px_at(imgs[key], x, y)
        assert max(abs(a - b) for a, b in zip(got, exp)) <= 1, f"{key} ({x},{y}) got {got} != {exp}"

for key in ("E_s2_pad2", "P_s2_pad2", "E_s2_pad8", "P_s2_pad8"):
    for x, y, exp in s2_probes:
        got = px_at(imgs[key], x, y)
        assert max(abs(a - b) for a, b in zip(got, exp)) <= 1, f"{key} ({x},{y}) got {got} != {exp}"

for a, b in (
    ("E_s1_pad2", "E_s1_pad8"), ("P_s1_pad2", "P_s1_pad8"),
    ("E_s2_pad2", "E_s2_pad8"), ("P_s2_pad2", "P_s2_pad8"), ("P_s1_pad8", "P_s1_fallback")
):
    mae, mdiff = diff_metrics(imgs[a], imgs[b])
    assert mae == 0.0 and mdiff <= 1, f"Atlas rebake/fallback drift {a} vs {b}: MAE={mae}, MaxDiff={mdiff}"

for a, b in (("E_s1_pad2", "P_s1_pad2"), ("E_s1_pad8", "P_s1_pad8"), ("E_s2_pad2", "P_s2_pad2"), ("E_s2_pad8", "P_s2_pad8")):
    mae, mdiff = diff_metrics(imgs[a], imgs[b])
    assert mae <= 0.50 and mdiff <= 2, f"Editor/Player parity drift {a} vs {b}: MAE={mae}, MaxDiff={mdiff}"

report = json.loads((sb / "editor_verify_report.json").read_text(encoding="utf-8"))
assert report["atlas_sampling_verified"] is True and report["rebake_mesh_rebuilds"] == 0
print("SPRITE_SHAPE_2D_ALL_7_DIMENSIONS_VERIFIED_OK")
'@
    $pyCheck | python - $sandbox
    if ($LASTEXITCODE -ne 0) { throw 'pixel truth verification failed' }
}
finally {
    foreach ($procId in $spawnedPids) {
        $alive = Get-Process -Id $procId -ErrorAction SilentlyContinue
        if ($null -ne $alive) {
            Stop-Process -Id $procId -Force -ErrorAction SilentlyContinue
        }
    }
    if (Test-Path -LiteralPath $sandbox) {
        Remove-Item -LiteralPath $sandbox -Recurse -Force -ErrorAction SilentlyContinue
    }
}
```

4. **实现提交与批次验证交付规程（对齐 `AGENTS.md`）**：
   - 功能实现与 `assets/sprite-shape-2d/` 夹具提交前执行 `git diff --cached --name-status -- docs` 与 `npm run check:asset-meta`，确认 `docs/` 下无任何运行截图、JSON 报告或性能采样，且沙箱专属 `DecoyBanner.png` 未入库。
   - 若采用隔离 `git worktree` 开发，合入后立即移除临时工作树与 `target/` 构建目录，确保零磁盘残留。
   - 在 `docs/testing-batches.md` 登记变更模块路径、3 组待测场景与上述验证命令，按仓库“逐任务提交，累计 3 个功能／修复任务合并执行批次验证”规程交付。
