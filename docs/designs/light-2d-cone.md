# Light2D 锥形投光与角度衰减规格

- **任务编号**：`task_8dbeecc1`
- **所属分期**：Phase 2D（世界 2D 锥形聚光、角度平滑衰减、旋转镜像与硬阴影耦合闭环）
- **写作标准**：ASD-STE100（主动语态、短句、单句单规则、术语唯一、定量边界）
- **坐标系与量纲约定**：右手世界坐标系（`+X` 向右、`+Y` 向上、`+Z` 朝向正交相机），局部基准光轴固定为局部 `+Y`（`Vec2::Y = (0.0, 1.0)`）；绕 `+Z` 轴旋转角以逆时针（CCW）为正、顺时针（CW）为负；角度持久化与 UI 展示单位为全锥角（度 `deg`），着色器内部计算单位为半锥角弧度（`rad`）
- **源码与门禁基线**：`crates/me-base/src/shadow_2d.rs` · `crates/me-ecs/src/transform.rs` · `crates/me-render/src/{lighting_2d.rs, lighting_2d/reflection.rs, extract_lighting_2d.rs, lighting_frame_2d.rs, frame_2d.rs}` · `crates/me-gpu/src/{lightmap_2d.rs, lightmap_2d.wgsl, ordered_quad.wgsl}` · `crates/me-scene/src/{format.rs, format/binary.rs, format/legacy.rs, format/legacy/v12.rs, lighting_transaction.rs}` · `crates/me-editor/src/{menus.rs, context_menus.rs, canvas_menus.rs, inspector_lighting_2d.rs, lighting_2d_actions.rs, lighting_2d_actions/fields.rs, lighting_2d_gizmos.rs, lighting_2d_input.rs, lighting_2d_panel.rs}` · `crates/me-player/src/{main.rs, args.rs}` · [check-arch.py](../../scripts/check-arch.py) · [check-frost-asset-meta.py](../../scripts/check-frost-asset-meta.py)
- **关联前置规格**：[lighting-2d.md](lighting-2d.md) · [lighting-2d-ue.md](lighting-2d-ue.md) · [light-2d-freeform.md](light-2d-freeform.md) · [sprite-normal-lighting-2d.md](sprite-normal-lighting-2d.md) · [testing-batches.md](../testing-batches.md)

---

## 1. 现行基线盘点、架构门禁隔离与模块行数预算

### 1.1 现行 2D 光照管线基线盘点

表 1-1 列出当前仓库已落地的 `Light2D`、`ShadowCaster2D` 与 `LightMap2D` 基线能力及锥形投光接入边界。

| 子系统 | 现行源码路径与行数 | 已落地基线行为 | 锥形投光接入约束 |
| --- | --- | --- | --- |
| 组件与反射 | `crates/me-render/src/lighting_2d.rs`（`236` 行）<br/>`crates/me-render/src/lighting_2d/reflection.rs`（`63` 行） | `Light2DKind` 包含 `Global` 与默认 `Point`。`Light2D` 提供径向点光半径、衰减指数与硬阴影参数。`ShadowCaster2D` 支持 `Rect`、`SpriteBounds`、`Polygon`（`3..=64` 顶点）与 `TilemapSolidCells` 四类轮廓。 | 复用 `Light2DKind::Point` 统一承载全圆点光与锥形投光。新增内外锥全角字段与 `Light2DIssue::SpotAngles` 校验分支。 |
| 渲染提取与帧计划 | `crates/me-render/src/extract_lighting_2d.rs`（`255` 行）<br/>`crates/me-render/src/lighting_frame_2d.rs`（`240` 行） | 提取器过滤 `enabled && hierarchy.is_active(entity)` 的合法光源，将作者 sRGB 转换至线性 RGB。帧计划按 5 个内置排序层压缩生成 `1..=5` 张等价光照切片；当 `active_lights == 0` 时启用零光源原画直通。 | 提取器在 `Point2D` 中补充世界光轴单位方向与内外半角弧度。当内外锥全角均为 `360.0` 时走全圆无方向衰减快路径。 |
| GPU 光照图与阴影 | `crates/me-gpu/src/lightmap_2d.rs`（`406` 行）<br/>`crates/me-gpu/src/lightmap_2d.wgsl`（`49` 行） | `LightMap2DRenderer` 管理 `Rgba16Float` `D2Array` 累积纹理与 `Depth24PlusStencil8` 模板附件，按点光世界包围盒裁剪 `Scissor` 并执行硬阴影模板剔除与线性加法混合。`OrderedQuad` 片元仅对 `color.rgb` 乘算光照，严格保持 `color.a` 不变。 | `me-gpu` 严禁依赖 `me-ecs` 或 `serde_json`。实例数据扩展光轴方向与半角弧度参数，保持 `OrderedQuad` 布局不变。 |
| 场景归档与事务 | `crates/me-scene/src/format.rs`（`559` 行）<br/>`crates/me-scene/src/format/binary.rs`（`97` 行）<br/>`crates/me-scene/src/lighting_transaction.rs`（`153` 行） | `EntityRecord.light_2d` 直接复用 `me_render::Light2D` 序列化。二进制归档采用 `MSCENE` 8 字节魔数加 `rkyv` 载荷，保留 `v2..v18` 历史解码器（当前仓库主线 `SCENE_SCHEMA_VERSION = 19`）。`LightingOp` 处理 `SceneOp::UpdateLight2D` 原子替换与撤销。 | RON 默认 `360.0` 省略写出。二进制归档按合入时主线版本 `N -> N + 1` 冻结 `legacy/v{N}.rs` 并补齐 `(360.0, 360.0)`。 |
| 编辑器与播放器 | `crates/me-editor/src/inspector_lighting_2d.rs`（`347` 行）<br/>`crates/me-editor/src/lighting_2d_actions.rs`（`325` 行）<br/>`crates/me-editor/src/lighting_2d_gizmos.rs`（`343` 行）<br/>`crates/me-player/src/main.rs`（`538` 行） | Editor 提供 `Global Light 2D` 与 `Point Light 2D` 创建入口、Inspector 双向半径联动、Scene 2D 8 手柄双圆环 Gizmo、`2D Light` 视口预览开关及 `Play/Stop` 快照还原。Player 共用 `SceneRenderer::render_frame` 执行无头捕获。 | 新增 `Spot Light 2D` 菜单预设、内外锥角耦合滑条与扇区 Gizmo；全圆 `Point Light 2D` 保持 8 手柄双圆环零变化。 |

```mermaid
flowchart LR
    Scene["me-scene\nLight2D RON 默认省略 360°\nMSCENE N->N+1 无损升版"]
    Extract["me-render::extract_lighting_2d\nvalidate() + f64 提取局部 +Y 光轴\nSpotAngles / ConeDirection 诊断"]
    Plan["me-render::lighting_frame_2d\n5 排序层等价切片压缩\nCasterGeometry 锥顶硬阴影缓存"]
    Gpu["me-gpu::lightmap_2d\n52B PointInstance + fs_point\n径向×角度平滑窗×模板阴影"]
    Editor["me-editor / me-player\nSpot Light 2D 创建 + 耦合滑条\n扇区 Gizmo + Play/Stop 还原"]

    Scene --> Extract --> Plan --> Gpu
    Editor --> Scene
    Editor --> Extract
```

### 1.2 架构门禁红线与超限大文件物理隔离

实现代码必须通过 `python scripts/check-arch.py` 的全部 6 项静态检查：

1. 单个 `.rs` 源文件行数必须满足 `<= 600` 行软上限（硬失败门限为 `1000` 行）。
2. `crates/me-*` 依赖有向图必须保持无环（Acyclic DAG）。
3. `me-base` 与 `me-gpu` 严禁直接或间接依赖 `me-ecs` 或 `me-app`。
4. 热路径包（`me-base`、`me-ecs`、`me-app`、`me-gpu`、`me-render`、`me-ui`、`me-script`）严禁引用 `serde_json`。
5. 核心包严禁出现遗留领域标识符。
6. 全仓仅允许 `me-gpu` 调用 `wgpu::Instance::new`。

> [!WARNING]
> **超限大文件禁止堆叠铁律**：当前仓库中 `crates/me-scene/src/transaction.rs`（`803` 行）、`crates/me-editor/src/controls.rs`（`988` 行）与 `crates/me-editor/src/scene_ops.rs`（`803` 行）已超出 `600` 行软上限。实现阶段**严禁**向上述 3 个文件追加任何锥形投光逻辑；所有新增事务、输入路由、菜单生成与 Gizmo 绘制必须落入独立的 2D 光照子模块。

### 1.3 各模块职责切分与行数预算表

表 1-2 规定锥形投光在 5 个目标包中的文件落位与行数上限。

| 目标包 | 目标文件路径 | 现行行数 | 合入后预算上限 | 职责边界与拆分策略 |
| --- | --- | :---: | :---: | --- |
| `me-render` | `crates/me-render/src/lighting_2d.rs`<br/>`crates/me-render/src/lighting_2d/reflection.rs` | `236`<br/>`63` | `<= 300` 行<br/>`<= 90` 行 | 新增 `inner_spot_angle_deg`、`outer_spot_angle_deg`、`DEFAULT_SPOT_ANGLE_DEG`、`CONE_AXIS_MIN_LEN`、Serde 默认与省略辅助函数、`Light2DIssue::SpotAngles` 及反射元数据注册。 |
| `me-render` | `crates/me-render/src/extract_lighting_2d.rs`<br/>`crates/me-render/src/lighting_frame_2d.rs` | `255`<br/>`240` | `<= 330` 行<br/>`<= 300` 行 | 提取实体局部 `+Y` 在世界 XY 平面的单位光轴方向与内外半角弧度；向 `LightMap2DPoint` 传递 `spot_dir_angles`。 |
| `me-gpu` | `crates/me-gpu/src/lightmap_2d.rs`<br/>`crates/me-gpu/src/lightmap_2d.wgsl` | `406`<br/>`49` | `<= 490` 行<br/>`<= 110` 行 | 扩展 `LightMap2DPoint` 与 `PointInstance`（`52B`）顶点属性，在 `fs_point` 中计算角度平滑窗并与径向衰减及模板硬阴影相乘；新增单测独立放入 `crates/me-gpu/src/lightmap_2d/tests.rs`。 |
| `me-scene` | `crates/me-scene/src/format.rs`<br/>`crates/me-scene/src/format/binary.rs`<br/>`crates/me-scene/src/format/legacy.rs`<br/>`crates/me-scene/src/format/legacy/v12.rs`<br/>`crates/me-scene/src/format/legacy/v{N}.rs`（新增）<br/>`crates/me-scene/src/lighting_transaction.rs` | `559`<br/>`97`<br/>`154`<br/>`251`<br/>`0`<br/>`153` | `<= 565` 行<br/>`<= 115` 行<br/>`<= 165` 行<br/>`<= 265` 行<br/>`<= 140` 行<br/>`<= 170` 行 | `format.rs` 仅递增 `SCENE_SCHEMA_VERSION` 常量（零结构堆叠）；新增独立 `legacy/v{N}.rs` 冻结上一版二进制归档；`lighting_transaction.rs` 直接复用 `SceneOp::UpdateLight2D`，不修改 `transaction.rs`。 |
| `me-editor` | `crates/me-editor/src/menus.rs`<br/>`crates/me-editor/src/context_menus.rs`<br/>`crates/me-editor/src/canvas_menus.rs`<br/>`crates/me-editor/src/inspector_lighting_2d.rs`<br/>`crates/me-editor/src/lighting_2d_actions.rs`<br/>`crates/me-editor/src/lighting_2d_actions/fields.rs`<br/>`crates/me-editor/src/lighting_2d_gizmos.rs`<br/>`crates/me-editor/src/lighting_2d_gizmos/spot.rs`（新增）<br/>`crates/me-editor/src/lighting_2d_panel.rs`<br/>`crates/me-editor/src/headless_light_2d_cone.rs`（新增） | `537`<br/>`251`<br/>`100`<br/>`347`<br/>`325`<br/>`176`<br/>`343`<br/>`0`<br/>`131`<br/>`0` | `<= 555` 行<br/>`<= 275` 行<br/>`<= 120` 行<br/>`<= 450` 行<br/>`<= 390` 行<br/>`<= 240` 行<br/>`<= 380` 行<br/>`<= 240` 行<br/>`<= 165` 行<br/>`<= 480` 行 | 将扇区弧线、边界射线与角度手柄几何计算拆入 `lighting_2d_gizmos/spot.rs`；将无头验收套件独立放入 `headless_light_2d_cone.rs`；严禁触碰 `controls.rs` 与 `scene_ops.rs`。 |
| `me-player` | `crates/me-player/src/main.rs` | `538` | `<= 545` 行 | 复用既有 `--project`、`--scene`、`--width`、`--height`、`--frames`、`--nographics --out` 与 `SceneRenderer::render_frame` 渲染链路，无需新增专用渲染分支。 |

---

## 2. `Light2D` 持久化字段、参数范围与旧 `Point` 全圆兼容升版

### 2.1 光源枚举复用与全圆／锥形统一模型

1. `Light2DKind` 保持 `Global` 与 `#[default] Point` 变体不变（若与自由多边形光源合入同一分支，则与 `Freeform` 正交共存），**不新增** `Light2DKind::Spot` 变体。
2. `Light2DKind::Point` 统一承载两类点光源形态：
   - **全圆点光（Omnidirectional Point Light 2D）**：`inner_spot_angle_deg == 360.0 && outer_spot_angle_deg == 360.0`。
   - **锥形投光（Conical Spot Light 2D）**：`kind == Light2DKind::Point` 且满足 `0.0 <= inner_spot_angle_deg <= outer_spot_angle_deg <= 360.0`（其中至少一个角度 `< 360.0`）。
3. 两个新增角度字段均定义为**完整锥体全角（Full Cone Apex Angle，单位：度 `deg`）**，严禁按半锥角持久化或展示。例如 `outer_spot_angle_deg = 60.0` 表示绕世界光轴左右各对称展开 `30.0°` 半角。

### 2.2 `Light2D` 完整持久化字段、默认值与合法域表

`Light2D` 挂载于具备 `LocalTransform` 与 `WorldTransform` 的场景实体（单实体最多挂载 1 个 `Light2D`）。表 2-1 定义全部持久化字段的默认值、生效条件与校验规则。

| 字段名 | Rust 类型 | 默认值 | RON 缺省省略策略 | 生效 `kind` | 合法有限值域与语义规则 | 违背时 `validate()` 返回错误 |
| --- | --- | :---: | --- | --- | --- | --- |
| `enabled` | `bool` | `true` | 始终写出 | 全部 | 与 `SceneHierarchy::is_active(entity)` 共同决定当帧是否参与提取。 | 无（布尔值恒合法） |
| `kind` | `Light2DKind` | `Point` | 始终写出 | 全部 | 取 `Global` 或 `Point`（合入自由光后含 `Freeform`）。 | 无（枚举值恒合法） |
| `color` | `[f32; 3]` | `[1.0, 1.0, 1.0]` | 始终写出 | 全部 | 作者 sRGB 颜色，三通道均有限且位于闭区间 `[0.0, 1.0]`；提取时经 `srgb_to_linear` 转为线性空间。 | `Light2DIssue::Color` |
| `intensity` | `f32` | `1.0` | 始终写出 | 全部 | 有限且位于闭区间 `[0.0, 64.0]`。取 `0.0` 时仍计入 `active_lights`（维持暗环境基线，辐射度为 `[0, 0, 0]`）。 | `Light2DIssue::Intensity` |
| `target_sorting_layers` | `SortingLayerMask2D` | `All` | 始终写出（保存时规范化排序去重） | 全部 | 映射至 5 位内置排序层掩码。未知层名记 `0` 位并去重告警，严禁回退至 `"Default"`。 | 无（未知层按位忽略） |
| `inner_radius` | `f32` | `0.5` | 始终写出 | 仅 `Point` | 局部空间径向满强核心半径，有限且满足 `0.0 <= inner_radius <= outer_radius`。非 `Point` 模式忽略该字段并保留原值。 | `Light2DIssue::Radii` |
| `outer_radius` | `f32` | `5.0` | 始终写出 | 仅 `Point` | 局部空间径向截止外半径，有限且位于闭区间 `[0.0, 1024.0]`。世界半径按 `scale_xy = max(\|world.x_axis.xy\|, \|world.y_axis.xy\|)` 缩放。 | `Light2DIssue::Radii` |
| `inner_spot_angle_deg` | `f32` | **`360.0`** | **等于 `360.0` 时省略写出** | 仅 `Point` | **内锥全角（度）**，有限且满足 `0.0 <= inner_spot_angle_deg <= outer_spot_angle_deg`。扇区内偏角 `<= inner_spot_angle_deg * 0.5` 时角度衰减系数为 `1.0`。非 `Point` 模式不校验且保留原值。 | `Light2DIssue::SpotAngles` |
| `outer_spot_angle_deg` | `f32` | **`360.0`** | **等于 `360.0` 时省略写出** | 仅 `Point` | **外锥截止全角（度）**，有限且满足 `inner_spot_angle_deg <= outer_spot_angle_deg <= 360.0`。扇区内偏角 `> outer_spot_angle_deg * 0.5` 时角度衰减系数为 `0.0`。非 `Point` 模式不校验且保留原值。 | `Light2DIssue::SpotAngles` |
| `falloff_exponent` | `f32` | `1.0` | 始终写出 | 仅 `Point`（含 `Freeform`） | 径向平滑衰减幂指数，有限且位于闭区间 `[0.1, 16.0]`。 | `Light2DIssue::FalloffExponent` |
| `shadows_enabled` | `bool` | `true` | 始终写出 | 仅 `Point` | 控制该光源是否采集同层 `ShadowCaster2D` 生成硬阴影模板。非 `Point` 模式忽略该字段。 | 无（布尔值恒合法） |
| `shadow_strength` | `f32` | `1.0` | 始终写出 | 仅 `Point` | 阴影本影遮蔽强度，有限且位于闭区间 `[0.0, 1.0]`。`shadows_enabled == false` 时运行期等效遮蔽强度取 `0.0`，但仍校验持久化字段合法性。 | `Light2DIssue::ShadowStrength` |

> [!NOTE]
> **与相邻扩展字段的正交约定**：若集成分支同时包含法线光照字段 `height: f32`（默认 `1.0`，`[0.05, 256.0]`）或自由多边形字段 `freeform_vertices` / `freeform_falloff_distance`，`inner_spot_angle_deg` 与 `outer_spot_angle_deg` 作为独立具名字段并列追加在 `Light2D` 中，各自 `skip_serializing_if` 与 `Light2DIssue` 变体互不耦合。

### 2.3 Rust 组件定义、校验实现与反射注册契约

`crates/me-render/src/lighting_2d.rs` 必须按以下精确签名定义常量、结构体、`Light2DIssue` 文案及 `Light2D::validate()` 顺序：

```rust
pub const DEFAULT_SPOT_ANGLE_DEG: f32 = 360.0;
pub const CONE_AXIS_MIN_LEN: f64 = 1.0e-6;

pub(crate) fn default_spot_angle_deg() -> f32 {
    DEFAULT_SPOT_ANGLE_DEG
}

pub(crate) fn is_default_spot_angle_deg(angle_deg: &f32) -> bool {
    *angle_deg == DEFAULT_SPOT_ANGLE_DEG
}

#[derive(
    Component, Clone, Debug, PartialEq,
    serde::Serialize, serde::Deserialize,
    rkyv::Archive, rkyv::Serialize, rkyv::Deserialize,
)]
#[require(LocalTransform, WorldTransform)]
#[serde(default)]
pub struct Light2D {
    pub enabled: bool,
    pub kind: Light2DKind,
    /// Authored in sRGB. Extraction converts to linear.
    pub color: [f32; 3],
    pub intensity: f32,
    pub target_sorting_layers: SortingLayerMask2D,
    pub inner_radius: f32,
    pub outer_radius: f32,
    #[serde(
        default = "default_spot_angle_deg",
        skip_serializing_if = "is_default_spot_angle_deg"
    )]
    pub inner_spot_angle_deg: f32,
    #[serde(
        default = "default_spot_angle_deg",
        skip_serializing_if = "is_default_spot_angle_deg"
    )]
    pub outer_spot_angle_deg: f32,
    pub falloff_exponent: f32,
    pub shadows_enabled: bool,
    pub shadow_strength: f32,
}

impl Default for Light2D {
    fn default() -> Self {
        Self {
            enabled: true,
            kind: Light2DKind::Point,
            color: [1.0; 3],
            intensity: 1.0,
            target_sorting_layers: SortingLayerMask2D::All,
            inner_radius: 0.5,
            outer_radius: 5.0,
            inner_spot_angle_deg: DEFAULT_SPOT_ANGLE_DEG,
            outer_spot_angle_deg: DEFAULT_SPOT_ANGLE_DEG,
            falloff_exponent: 1.0,
            shadows_enabled: true,
            shadow_strength: 1.0,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Light2DIssue {
    Color,
    Intensity,
    Radii,
    SpotAngles,
    FalloffExponent,
    ShadowStrength,
}

impl std::fmt::Display for Light2DIssue {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Color => "color channels must be finite and within 0..=1",
            Self::Intensity => "intensity must be finite and within 0..=64",
            Self::Radii => "point radii must satisfy 0 <= inner <= outer <= 1024",
            Self::SpotAngles => "point spot angles must satisfy 0 <= inner <= outer <= 360",
            Self::FalloffExponent => "falloff exponent must be finite and within 0.1..=16",
            Self::ShadowStrength => "shadow strength must be finite and within 0..=1",
        })
    }
}

impl Light2D {
    pub fn is_omnidirectional_point(&self) -> bool {
        self.inner_spot_angle_deg == DEFAULT_SPOT_ANGLE_DEG
            && self.outer_spot_angle_deg == DEFAULT_SPOT_ANGLE_DEG
    }

    pub fn validate(&self) -> Result<(), Light2DIssue> {
        if !self.color.iter().all(|channel| (0.0..=1.0).contains(channel)) {
            return Err(Light2DIssue::Color);
        }
        if !(0.0..=64.0).contains(&self.intensity) {
            return Err(Light2DIssue::Intensity);
        }
        if self.kind == Light2DKind::Point {
            if !(0.0..=1024.0).contains(&self.outer_radius)
                || !(0.0..=self.outer_radius).contains(&self.inner_radius)
            {
                return Err(Light2DIssue::Radii);
            }
            if !(0.0..=360.0).contains(&self.outer_spot_angle_deg)
                || !(0.0..=self.outer_spot_angle_deg).contains(&self.inner_spot_angle_deg)
            {
                return Err(Light2DIssue::SpotAngles);
            }
            if !(0.1..=16.0).contains(&self.falloff_exponent) {
                return Err(Light2DIssue::FalloffExponent);
            }
            if !(0.0..=1.0).contains(&self.shadow_strength) {
                return Err(Light2DIssue::ShadowStrength);
            }
        }
        Ok(())
    }
}
```

`crates/me-render/src/lighting_2d/reflection.rs` 必须同步在 `Light2D` 的 `TypeMeta` 字段表中注册以下两项反射元数据：

```rust
field!(Light2D, inner_spot_angle_deg, f32, FieldKind::F32, Some((0.0, 360.0))),
field!(Light2D, outer_spot_angle_deg, f32, FieldKind::F32, Some((0.0, 360.0))),
```

### 2.4 边界组合与跨模式切换保留真值表

表 2-2 规定各类角度输入与 `Light2DKind` 切换下的精确校验与运行期行为。

| 场景编号 | `kind` | `(inner_spot_angle_deg, outer_spot_angle_deg)` | `validate()` 结果 | 提取与运行期行为 |
| :---: | --- | --- | --- | --- |
| `V-01` | `Point` | `(360.0, 360.0)` | `Ok(())` | 全圆点光快路径，与旧版 `PointLight2D` `0 ULP` 逐像素一致。 |
| `V-02` | `Point` | `(30.0, 60.0)` | `Ok(())` | 标准锥形投光：半角 `[0°, 15°]` 满强，`(15°, 30°]` 平滑过渡，`> 30°` 为 `0.0`。 |
| `V-03` | `Point` | `(60.0, 60.0)` | `Ok(())` | 硬边锥形投光：半角 `<= 30°` 为 `1.0`，`> 30°` 锐利截止为 `0.0`，无除零 `NaN`。 |
| `V-04` | `Point` | `(0.0, 60.0)` | `Ok(())` | 零内核软锥：仅正前方轴线 `0°` 角度系数为 `1.0`，向两侧 `30°` 单调衰减至 `0.0`。 |
| `V-05` | `Point` | `(0.0, 0.0)` | `Ok(())` | 闭合零张角退化锥：合法激活光源（维持暗环境基线），但当帧不提交点光发光 Quad（辐射贡献 `[0, 0, 0]`）。 |
| `V-06` | `Point` | `(90.0, 45.0)`（`inner > outer`） | `Err(Light2DIssue::SpotAngles)` | `LightingDiagnostics2D` 按实体输出 1 次去重 `tracing::warn!`，当帧跳过该光源。 |
| `V-07` | `Point` | `(-5.0, 60.0)` 或 `(30.0, 360.1)` | `Err(Light2DIssue::SpotAngles)` | 同 `V-06`；若该光源是全场景唯一 `Light2D`，`active_lights == 0` 自动回退零光源直通。 |
| `V-08` | `Point` | `(f32::NAN, 60.0)` 或 `(30.0, f32::INFINITY)` | `Err(Light2DIssue::SpotAngles)` | `RangeInclusive::contains` 拦截非有限浮点数，安全跳过，严禁向 GPU 传入 `NaN`。 |
| `V-09` | `Global`（或 `Freeform`） | `(30.0, 60.0)` 或手写 `(90.0, 45.0)` | `Ok(())`（不校验锥角） | 按 `Global`（或 `Freeform`）正常发光；**内存中完整保留原角度值不重置**，切回 `Point` 时立即恢复原值。 |

### 2.5 旧 `Point` 全圆兼容与参数化 `N -> N + 1` 场景归档升版

#### 2.5.1 `.mscene.ron` 与 `.prefab.ron` 零差异兼容契约

1. **反序列化缺省补齐**：当加载 `assets/lighting-2d-mvp/` 或任意历史 `.mscene.ron`／`.prefab.ron` 时，凡 `light_2d` 记录未包含 `inner_spot_angle_deg` 或 `outer_spot_angle_deg` 字段，`serde` 调用 `default_spot_angle_deg()` 自动填充 `360.0`。
2. **序列化默认省略**：当执行 `save_scene_ron` 或保存 Prefab 时，凡 `inner_spot_angle_deg == 360.0` 或 `outer_spot_angle_deg == 360.0`，`skip_serializing_if = "is_default_spot_angle_deg"` 自动省略对应字段，不在磁盘 RON 中产生冗余行。
3. **重存零噪音与像素 `0 LSB` 恒等**：
   - 全圆 `Point Light 2D` 的 RON 文本保持既有紧凑形态：
     ```ron
     light_2d: Some((
         enabled: true,
         kind: Point,
         color: (1.0, 1.0, 1.0),
         intensity: 0.75,
         target_sorting_layers: Layers(["Gameplay"]),
         inner_radius: 5.0,
         outer_radius: 7.0,
         falloff_exponent: 1.0,
         shadows_enabled: true,
         shadow_strength: 1.0,
     )),
     ```
   - 锥形 `Spot Light 2D` 仅在角度非 `360.0` 时写出对应字段：
     ```ron
     light_2d: Some((
         enabled: true,
         kind: Point,
         color: (1.0, 1.0, 1.0),
         intensity: 1.0,
         target_sorting_layers: All,
         inner_radius: 0.5,
         outer_radius: 5.0,
         inner_spot_angle_deg: 30.0,
         outer_spot_angle_deg: 60.0,
         falloff_exponent: 1.0,
         shadows_enabled: true,
         shadow_strength: 1.0,
     )),
     ```
   - `assets/lighting-2d-mvp/scenes/{Main,DarkCanvas,TilemapSeam}.mscene.ron` 在加载及重存验证中，光源运行期参数恒为 `(360.0, 360.0)`，渲染输出与升版前保持 **`0 LSB`** 逐字节一致。

#### 2.5.2 `MSCENE` 二进制归档参数化 `N -> N + 1` 升版规程

`rkyv` 二进制归档按结构体精确内存布局编码。向 `Light2D` 新增两个 `f32` 字段会改变 `ArchivedLight2D` 字节布局。`me-scene` 必须按以下步骤执行参数化顺序升版：

1. **递增场景模式版本（`crates/me-scene/src/format.rs`）**：读取特性合入主线时刻的最新常量 `N = SCENE_SCHEMA_VERSION`（当前主线基线为 `N = 19` / `MSCENE19`），将 `SCENE_SCHEMA_VERSION` 更新为 `N + 1`。
2. **扩展二进制魔数与解码分发器（`crates/me-scene/src/format/binary.rs`）**：将写出魔数 `SCENE_BIN_MAGIC` 更新为 8 字节 ASCII 常量 `b"MSCENE{N+1:02}"`；新增历史魔数常量 `SCENE_BIN_MAGIC_V{N}: &[u8; 8] = b"MSCENE{N:02}"`；在 `load_scene_bin` 顶部添加 `SCENE_BIN_MAGIC_V{N}` 前缀匹配分支，命中时调用 `upgrade_scene(legacy::decode_bin_v{N}(payload)?)`。
3. **冻结上一版布局并补齐默认全角（`crates/me-scene/src/format/legacy/`）**：新增 `crates/me-scene/src/format/legacy/v{N}.rs` 完整冻结合入前的 `SceneV{N}` 与 `EntityV{N}` 归档结构，并在 `legacy.rs` 导出 `decode_bin_v{N}`；同时在 `crates/me-scene/src/format/legacy/v12.rs` 的 `impl From<LightV12> for Light2D`（及任何中间冻结的 `From<LightV{K}>`）中显式补齐 `DEFAULT_SPOT_ANGLE_DEG`（`360.0`）。
4. **只读加载零写盘**：Editor 打开历史场景、Editor 进入 `Play` 模式或 `me-player` 加载历史场景时，系统仅在内存中执行版本升级，严禁自动改写磁盘场景文件或 `.mscene.ron.meta` 侧车中的 `AssetGuid`。仅当用户显式执行保存（`Ctrl+S`、`save_scene_ron` 或 `save_scene_bin`）时，系统才写出 `schema_version = N + 1` 的新归档。

| 归档类别 | 覆盖版本与现有夹具 | 加载后 `Light2D` 角度状态 | 渲染与重存预期 |
| --- | --- | --- | --- |
| 无 `Light2D` 早期场景 | `v2..v11` `.mscene.ron` / `.mscene.bin`、`lighting-legacy-v8.{ron,bin}`、5 套只读 3D `.mscene` | `light_2d == None` | 命中零激活光源直通，像素 `0 LSB` 变化。 |
| 含 `Light2D` 历史 RON | `v12..v{N}` `.mscene.ron`（含 `assets/lighting-2d-mvp/` 全套场景） | `Point` 与 `Global` 均自动补齐 `(360.0, 360.0)` | 命中全圆点光路径，像素 `0 LSB` 变化；重存 RON 省略两个默认角度字段。 |
| 含 `Light2D` 历史二进制 | `v12..v{N}` `.mscene.bin`（含 `particle-lighting-v14.bin`、`particle-lighting-v16.bin` 及新增 `v{N}` 冻结夹具） | `From<LightV12>`（及中间 `LightV*`）映射补齐 `(360.0, 360.0)` | 无损解码升级至 `schema_version = N + 1`，与同源 RON 逐字段相等。 |

---

## 3. 锥形方向变换、衰减数学、异常回退与遮挡耦合契约

### 3.1 基准投射方向轴、任意 Z 旋转、非均匀缩放与父子镜像数学推导

#### 3.1.1 局部基准轴与世界矩阵提取方程

1. **局部基准投射方向轴锁定**：`Light2D` 锥形聚光的局部基准投射方向轴固定为**局部 `+Y` 轴**，即局部三维单位向量 $\hat{\mathbf{e}}_y = (0, +1, 0)^{\mathsf{T}}$（齐次方向向量 $[0, 1, 0, 0]^{\mathsf{T}}$）。当实体处于默认单位变换时，光锥中心轴垂直向上指向世界 `+Y`。
2. **层级仿射矩阵约定**：`crates/me-ecs/src/transform.rs` 中的 `LocalTransform::to_affine()` 按列主序构造局部仿射矩阵 $M_{\text{local}} = T \cdot R \cdot S$（先局部缩放 $S$，再四元数旋转 $R$，最后平移 $T$），父子传播满足 $M_{\text{world}} = M_{\text{parent}} \cdot M_{\text{child}}$：
   $$R_z(\phi) = \begin{bmatrix} \cos\phi & -\sin\phi & 0 & 0 \\ \sin\phi & \cos\phi & 0 & 0 \\ 0 & 0 & 1 & 0 \\ 0 & 0 & 0 & 1 \end{bmatrix}, \qquad S(s_x, s_y, s_z) = \begin{bmatrix} s_x & 0 & 0 & 0 \\ 0 & s_y & 0 & 0 \\ 0 & 0 & s_z & 0 \\ 0 & 0 & 0 & 1 \end{bmatrix}$$
3. **双精度（`f64`）方向与半径缩放提取规程**：
   - 渲染提取函数 `extract_lighting_2d::extract_point` 与编辑器扇区 Gizmo `lighting_2d_gizmos/spot.rs` 必须统一读取宿主实体 `WorldTransform` 列主序矩阵 $M = \text{transform.to\_mat4()}$ 的各列，**严禁**从四元数反解欧拉角或手写父子符号分支。
   - 取光源世界锥顶坐标 $\mathbf{L} = (M_{3,0}, M_{3,1}) = \text{world.w\_axis.xy}$（忽略世界 $Z$ 轴平移分量）。
   - 将 $M$ 第 0 列与第 1 列的二维投影提升至 `glam::DVec2`（`f64`）计算模长：
     $$\mathbf{x}_{\text{raw}} = \text{world.x\_axis.xy}, \qquad \ell_x = \|\mathbf{x}_{\text{raw}}\|_2 = \sqrt{x_{\text{raw},x}^2 + x_{\text{raw},y}^2}$$
     $$\mathbf{d}_{\text{raw}} = \text{world.y\_axis.xy}, \qquad \ell_y = \|\mathbf{d}_{\text{raw}}\|_2 = \sqrt{d_{\text{raw},x}^2 + d_{\text{raw},y}^2}$$
   - 世界半径缩放因子与世界内外半径沿用既有 `Point` 定义：
     $$\text{scale\_xy} = \max(\ell_x,\; \ell_y), \qquad R_{\text{in}} = \operatorname{f32}\bigl(\operatorname{f64}(\text{inner\_radius}) \cdot \text{scale\_xy}\bigr), \qquad R_{\text{out}} = \operatorname{f32}\bigl(\operatorname{f64}(\text{outer\_radius}) \cdot \text{scale\_xy}\bigr)$$
   - 世界单位投射方向向量 $\hat{\mathbf{D}} = (d_x, d_y)$ 统一使用阈值 `CONE_AXIS_MIN_LEN = 1.0e-6` 归一化并转换回 `f32`：
     $$\hat{\mathbf{D}} = \begin{cases} \left(\operatorname{f32}\!\left(\dfrac{d_{\text{raw},x}}{\ell_y}\right),\; \operatorname{f32}\!\left(\dfrac{d_{\text{raw},y}}{\ell_y}\right)\right), & \text{if } \ell_y > 10^{-6} \\[8pt] (0.0,\; +1.0), & \text{if } \ell_y \le 10^{-6} \;\land\; \alpha_{\text{in}} \ge \pi - 10^{-6}\;\text{（全圆点光回退轴）} \end{cases}$$
   - 当 $\alpha_{\text{in}} < \pi - 10^{-6}$（非全圆锥形光）且 $\ell_y \le 10^{-6}$ 时，`extract_point` 必须立即返回 `Err(LightingIssue::ConeDirection)`。

#### 3.1.2 旋转、非均匀缩放与父子负缩放镜像验算表

表 3-1 列出全部典型变换工况经 IEEE-754 `f32` 矩阵构造与 `f64` 提取归一化后的精确结果（设局部 `inner_radius = 1.0`、`outer_radius = 5.0`）。

| 工况编号与场景 | 层级与局部变换参数 | $\mathbf{x}_{\text{raw}} = \text{world.x\_axis.xy}$ | $\mathbf{d}_{\text{raw}} = \text{world.y\_axis.xy}$ | $(\ell_x, \ell_y) \to \text{scale\_xy}$ | 2D 行列式 $\det_{2\text{D}}$ | 归一化世界方向 $\hat{\mathbf{D}} = (d_x, d_y)$ | 世界外半径 $R_{\text{out}}$ |
| --- | --- | --- | --- | --- | :---: | --- | :---: |
| **① 默认原向** | 单实体 `rot_z = 0°, scale = (+1, +1)` | `(+1.0, 0.0)` | `(0.0, +1.0)` | `(1.0, 1.0) -> 1.0` | `+1.0` | **`(0.0, +1.0)`**（正上） | `5.0` |
| **②a 顺时针 90°** | 单实体 `rot_z = -90°, scale = (+1, +1)` | `(0.0, -1.0)` | `(+1.0, 0.0)` | `(1.0, 1.0) -> 1.0` | `+1.0` | **`(+1.0, 0.0)`**（正右） | `5.0` |
| **②b 逆时针 90°** | 单实体 `rot_z = +90°, scale = (+1, +1)` | `(0.0, +1.0)` | `(-1.0, 0.0)` | `(1.0, 1.0) -> 1.0` | `+1.0` | **`(-1.0, 0.0)`**（正左） | `5.0` |
| **③ 垂直镜像** | 单实体 `rot_z = 0°, scale = (+1, -1)` | `(+1.0, 0.0)` | `(0.0, -1.0)` | `(1.0, 1.0) -> 1.0` | `-1.0` | **`(0.0, -1.0)`**（正下） | `5.0` |
| **④ 父级水平镜像 + 子级旋转** | `parent.scale = (-1, +1), rot_z = 0°`；`child.rot_z = -60°, scale = (+1, +1)`（未镜像前指向右上 `(+0.8660254, +0.5)`） | `(-0.5, -0.8660254)` | `(-0.8660254, +0.5)` | `(1.0, 1.0) -> 1.0` | `-1.0` | **`(-0.8660254, +0.5)`**（精确水平镜像至左上） | `5.0` |
| **⑤a 祖先双重水平镜像抵消** | `root.scale = (-1, +1)` -> `mount.scale = (-1, +1)` -> `light.rot_z = -60°` | `(+0.5, -0.8660254)` | `(+0.8660254, +0.5)` | `(1.0, 1.0) -> 1.0` | `+1.0` | **`(+0.8660254, +0.5)`**（双重镜像抵消回右上） | `5.0` |
| **⑤b 父子夹心水平镜像** | `parent(rot_z = 0°, scale = (-1, +1))` -> `child(rot_z = +60°, scale = (-1, +1))`（满足 $S(-1,1) R_z(\phi) S(-1,1) = R_z(-\phi)$） | `(+0.5, -0.8660254)` | `(+0.8660254, +0.5)` | `(1.0, 1.0) -> 1.0` | `+1.0` | **`(+0.8660254, +0.5)`**（手性恢复为 `+1.0`） | `5.0` |
| **⑥a 单实体非均匀缩放 + 旋转** | 单实体 `scale = (2, 1), rot_z = -45°`（$M = R_z(-45^\circ)\operatorname{diag}(2, 1)$） | `(+1.4142135, -1.4142135)` | `(+0.7071068, +0.7071068)` | `(2.0, 1.0) -> 2.0` | `+2.0` | **`(+0.7071068, +0.7071068)`**（右上 $45^\circ$） | **`10.0`** |
| **⑥b 父级非均匀缩放 + 子级旋转** | `parent.scale = (2, 1), rot_z = 0°` -> `child.rot_z = -45°, scale = (1, 1)`（$M = \operatorname{diag}(2, 1) R_z(-45^\circ)$ 切变） | `(+1.4142135, -0.7071068)` | `(+1.4142135, +0.7071068)` | $(\sqrt{2.5}, \sqrt{2.5}) \to \mathbf{1.5811388}$ | `+2.0` | **`(+0.8944272, +0.4472136)`**（$(\frac{2}{\sqrt{5}}, \frac{1}{\sqrt{5}})$） | **`7.905694`** |

> [!NOTE]
> **镜像非交换性说明**：因 `LocalTransform` 满足 $M_{\text{local}} = T \cdot R_z(\phi) \cdot S$，光源实体自身的水平负缩放 `scale.x = -1` 在局部旋转 $R_z(\phi)$ 之前作用于局部基准轴 $[0, +1]^{\mathsf{T}}$，满足 $S(-1, +1) \cdot [0, +1]^{\mathsf{T}} = [0, +1]^{\mathsf{T}}$；而祖先节点的 `scale.x = -1` 左乘在 $R_z(\phi)$ 之后，将已旋转向量关于世界 Y 轴水平翻转。直接读取组合矩阵第 1 列 `world.y_axis.xy` 自动兼容任意深度的正交旋转、非均匀切变与奇偶次镜像叠加。

---

### 3.2 角度衰减、径向衰减闭式组合方程与 WGSL 着色器实现

#### 3.2.1 闭式衰减数学定义

设作者全角参数满足 $0^\circ \le \text{inner\_spot\_angle\_deg} \le \text{outer\_spot\_angle\_deg} \le 360^\circ$。提取阶段在 CPU 以 `f64` 转换为弧度制半角并存为 `f32`：
$$\alpha_{\text{in}} = \frac{\pi}{360} \cdot \text{inner\_spot\_angle\_deg} \in [0, \pi], \qquad \alpha_{\text{out}} = \frac{\pi}{360} \cdot \text{outer\_spot\_angle\_deg} \in [0, \pi]$$

对世界 XY 平面任意采样片元点 $\mathbf{P} = (p_x, p_y)$，定义相对于光源世界锥顶 $\mathbf{L} = (l_x, l_y)$ 的偏移向量 $\mathbf{v} = \mathbf{P} - \mathbf{L} = (v_x, v_y)$ 及欧氏距离 $d = \|\mathbf{v}\|_2 = \sqrt{v_x^2 + v_y^2}$：

1. **径向衰减因子 $\operatorname{atten}_{\text{rad}}(d) \in [0, 1]$**（与 `lightmap_2d.wgsl` 既有闭式方程逐位一致）：
   $$\operatorname{atten}_{\text{rad}}(d) = \begin{cases} 0.0, & \text{if } d \ge R_{\text{out}} \\[4pt] 1.0, & \text{if } d \le R_{\text{in}} \\[4pt] \Bigl(\max\bigl(0.0,\; 1 - u_r^2(3 - 2u_r)\bigr)\Bigr)^{\text{falloff\_exponent}}, & \text{if } R_{\text{in}} < d < R_{\text{out}},\; u_r = \dfrac{d - R_{\text{in}}}{R_{\text{out}} - R_{\text{in}}} \end{cases}$$

2. **角度衰减因子 $\operatorname{atten}_{\text{ang}}(\theta) \in [0, 1]$**：
   - **分支 A（全圆快速路径）**：当 $\alpha_{\text{in}} \ge \pi - 10^{-6}$（对应 `360° / 360°` 全向点光）时，直接令 $\operatorname{atten}_{\text{ang}} \equiv 1.0$，完全跳过 `atan2` 与后续角度分支，保证与既有全向 `Point` 着色器 `0 ULP` 逐位等价。
   - **分支 B（零张角防御保护）**：当 $\alpha_{\text{out}} \le 10^{-6}$ 时，直接返回 $\operatorname{atten}_{\text{ang}} \equiv 0.0$。
   - **分支 C（锥顶奇点保护）**：当 $d \le 10^{-6}$（且 $\alpha_{\text{out}} > 10^{-6}$）时，片元与锥顶 $\mathbf{L}$ 重合，显式令偏角 $\theta = 0.0$、$\operatorname{atten}_{\text{ang}} = 1.0$，杜绝 GPU 执行 `atan2(0.0, 0.0)` 产生未定义值或 `NaN`。
   - **分支 D（一般点无截断偏角计算，$d > 10^{-6}$ 且 $\alpha_{\text{in}} < \pi - 10^{-6}$）**：使用二维叉积绝对值与点积构造双参数反正切（无需对 $\mathbf{v}$ 预做除法归一化，消除 $\theta \to 0$ 与 $\theta \to \pi$ 处的 `acos` 单精度尾数截断台阶）：
     $$\theta = \operatorname{atan2}\bigl(|d_x v_y - d_y v_x|,\; d_x v_x + d_y v_y\bigr) \in [0, \pi]$$
     随后按三次 Hermite 平滑阶跃计算角度权重：
     $$\operatorname{atten}_{\text{ang}}(\theta) = \begin{cases} 0.0, & \text{if } \theta > \alpha_{\text{out}} \\[4pt] 1.0, & \text{if } \theta \le \alpha_{\text{in}} \;\lor\; (\alpha_{\text{out}} - \alpha_{\text{in}}) \le 10^{-6}\;\text{（硬边锥体防除零）} \\[6pt] 1 - u_\theta^2(3 - 2u_\theta), & \text{otherwise},\quad u_\theta = \dfrac{\theta - \alpha_{\text{in}}}{\alpha_{\text{out}} - \alpha_{\text{in}}} \in (0, 1) \end{cases}$$

3. **单光源线性空间辐射组合方程**：
   $$L_{\text{cone}}(\mathbf{P}) = \operatorname{srgb\_to\_linear}(\text{color}) \cdot \text{intensity} \cdot \operatorname{atten}_{\text{rad}}(d) \cdot \operatorname{atten}_{\text{ang}}(\theta) \cdot S(\mathbf{P})$$
   其中硬阴影透射系数 $S(\mathbf{P}) \in [0, 1]$ 在非遮挡区（或 `!shadows_enabled`）取 $1.0$，在遮挡体硬阴影本影区内取 $1.0 - \operatorname{clamp}(\text{shadow\_strength}, 0.0, 1.0)$。

#### 3.2.2 典型采样点闭式真值对拍表

固定基准参数：$\hat{\mathbf{D}} = (0, +1)$，$R_{\text{in}} = 1.0$，$R_{\text{out}} = 5.0$，$\text{falloff\_exponent} = 1.0$，$\text{color} = [1, 1, 1]$，$\text{intensity} = 1.0$（表 3-2 末列给出纯白 `Lit` 底板 8-bit `sRGB` 编码值）。

| 编号 | 光源角度配置 `(inner, outer)` | 采样偏移 $\mathbf{v} = (v_x, v_y)$ | 距离 $d$ 与偏角 $\theta$ | 命中角度分支 | $\operatorname{atten}_{\text{rad}}(d)$ | $\operatorname{atten}_{\text{ang}}(\theta)$ | 阴影 $S(\mathbf{P})$ | 线性输出 $L_{\text{cone}}$ | 纯白底板 8-bit `sRGB` |
| :---: | --- | --- | --- | --- | :---: | :---: | :---: | :---: | :---: |
| `T1` | `(30°, 90°)`（$\alpha_{\text{in}}=15^\circ, \alpha_{\text{out}}=45^\circ$） | `(0.0, 0.0)` | $d=0.0,\; \theta=0^\circ$ | 锥顶奇点保护 | `1.000000` | `1.000000` | `1.0` | `1.000000` | `255` |
| `T2` | `(30°, 90°)` | `(0.0, +0.5)` | $d=0.5,\; \theta=0^\circ$ | 满强内锥核 | `1.000000` | `1.000000` | `1.0` | `1.000000` | `255` |
| `T3` | `(30°, 90°)` | `(+0.776457, +2.897777)` | $d=3.0,\; \theta=15^\circ$ | 内半角边界（$u_r=0.5$） | `0.500000` | `1.000000` | `1.0` | `0.500000` | `188` |
| `T4` | `(30°, 90°)` | `(+0.5, +0.866025)` | $d=1.0,\; \theta=30^\circ$ | 角度半羽化（$u_\theta=0.5$） | `1.000000` | `0.500000` | `1.0` | `0.500000` | `188` |
| `T5` | `(30°, 90°)` | `(+1.5, +2.598076)` | $d=3.0,\; \theta=30^\circ$ | 双维半羽化乘积 | `0.500000` | `0.500000` | `1.0` | `0.250000` | `137` |
| `T6` | `(30°, 90°)` + 半透阴影 `strength=0.6` | `(+1.5, +2.598076)` | $d=3.0,\; \theta=30^\circ$ | 锥内本影半透（$S=0.4$） | `0.500000` | `0.500000` | `0.4` | `0.100000` | `89` |
| `T7` | `(30°, 90°)` + 半透阴影 `strength=0.6` | `(+1.732051, +1.0)` | $d=2.0,\; \theta=60^\circ$ | **锥外本影零漏光** | `0.843750` | **`0.000000`** | `0.4` | **`0.000000`** | **`0`** |
| `T8` | `(30°, 90°)` | `(0.0, -2.0)` | $d=2.0,\; \theta=180^\circ$ | 反向轴锥外截断 | `0.843750` | `0.000000` | `1.0` | `0.000000` | `0` |
| `T9` | 硬边 `(60°, 60°)`（$\alpha_{\text{in}}=\alpha_{\text{out}}=30^\circ$） | $d=2.0,\; \theta=29.5^\circ$ | $d=2.0,\; \theta=29.5^\circ$ | 硬边锥内防除零 | `0.843750` | `1.000000` | `1.0` | `0.843750` | `237` |
| `T10` | 硬边 `(60°, 60°)` | $d=2.0,\; \theta=30.5^\circ$ | $d=2.0,\; \theta=30.5^\circ$ | 硬边锥外阶跃 | `0.843750` | `0.000000` | `1.0` | `0.000000` | `0` |
| `T11` | 全圆 `(360°, 360°)` | `(0.0, -3.0)` | $d=3.0$（跳过 $\theta$） | 全圆快速路径 | `0.500000` | `1.000000` | `1.0` | `0.500000` | `188` |

#### 3.2.3 `me-gpu` 数据结构与 `lightmap_2d.wgsl` 精确扩展契约

1. **Rust 端 GPU 输入结构扩展**（`crates/me-gpu/src/lightmap_2d.rs` 与 `crates/me-render/src/{extract_lighting_2d, lighting_frame_2d}.rs`）：
   - `Point2D` 与 `LightMap2DPoint<'a>` 同步新增字段 `pub spot_dir_angles: [f32; 4]`，固定编码为 `[dir_x, dir_y, alpha_in_rad, alpha_out_rad]`（全圆默认值为 `[0.0, 1.0, std::f32::consts::PI, std::f32::consts::PI]`）：
     ```rust
     #[derive(Clone, Copy, Debug)]
     pub struct LightMap2DPoint<'a> {
         pub center: [f32; 2],
         pub inner_radius: f32,
         pub outer_radius: f32,
         pub linear_rgb: [f32; 3],
         pub falloff_exponent: f32,
         pub spot_dir_angles: [f32; 4], // [dir_x, dir_y, alpha_in_rad, alpha_out_rad]
         pub shadow_strength: f32,
         pub shadow: LightMap2DShadow<'a>,
     }
     ```
   - 实例缓冲结构 `PointInstance` 追加 `@location(3) spot_dir_angles: [f32; 4]`（总步长由 `36B` 增至 `52B`，4 字节对齐无填充字节，满足 `bytemuck::Pod + Zeroable`）：
     ```rust
     #[repr(C)]
     #[derive(Clone, Copy, Pod, Zeroable)]
     struct PointInstance {
         center_radii: [f32; 4],    // @location(0): (center_x, center_y, inner_radius, outer_radius)
         rgb_exponent: [f32; 4],    // @location(1): (linear_r, linear_g, linear_b, falloff_exponent)
         transmission: f32,         // @location(2): 1.0 - clamp(shadow_strength, 0.0, 1.0)
         spot_dir_angles: [f32; 4], // @location(3): (dir_x, dir_y, alpha_in_rad, alpha_out_rad)
     }

     const POINT_ATTRS: [wgpu::VertexAttribute; 4] = wgpu::vertex_attr_array![
         0 => Float32x4,
         1 => Float32x4,
         2 => Float32,
         3 => Float32x4,
     ];
     ```
   - `prepare_slice` 在编码实例前同步校验 `if point.outer_radius <= 1e-5 || point.spot_dir_angles[3] <= 1e-6 || point.linear_rgb == [0.0; 3] { continue; }`；包围盒裁剪函数 `point_scissor` 保持基于 `[center - outer_radius, center + outer_radius]` 计算视口像素 `Scissor`，确保任意朝向与宽张角（`> 180°`）光锥绝不被提前误裁。

2. **着色器精确代码契约**（`crates/me-gpu/src/lightmap_2d.wgsl`）：
   ```wgsl
   const FULL_CIRCLE_HALF_ANGLE_THRESHOLD: f32 = 3.14159165; // pi - 1e-6
   const CONE_EPSILON: f32 = 1e-6;

   struct PointOut {
       @builtin(position) position: vec4<f32>,
       @location(0) offset: vec2<f32>,
       @location(1) @interpolate(flat) radii: vec2<f32>,
       @location(2) @interpolate(flat) rgb_exponent: vec4<f32>,
       @location(3) @interpolate(flat) transmission: f32,
       @location(4) @interpolate(flat) spot_dir_angles: vec4<f32>,
   };

   @vertex
   fn vs_point(
       @builtin(vertex_index) vid: u32,
       @location(0) center_radii: vec4<f32>,
       @location(1) rgb_exponent: vec4<f32>,
       @location(2) transmission: f32,
       @location(3) spot_dir_angles: vec4<f32>,
   ) -> PointOut {
       let corner = vec2<f32>(f32(vid & 1u), f32(vid >> 1u)) * 2.0 - 1.0;
       let offset = corner * center_radii.w;
       return PointOut(
           project(center_radii.xy + offset),
           offset,
           center_radii.zw,
           rgb_exponent,
           transmission,
           spot_dir_angles,
       );
   }

   override shadowed: bool = false;

   @fragment
   fn fs_point(in: PointOut) -> @location(0) vec4<f32> {
       let d = length(in.offset);
       if (d >= in.radii.y) {
           return vec4<f32>(0.0);
       }
       var atten_rad = 1.0;
       if (d > in.radii.x) {
           let u_r = (d - in.radii.x) / (in.radii.y - in.radii.x);
           atten_rad = pow(max(0.0, 1.0 - u_r * u_r * (3.0 - 2.0 * u_r)), in.rgb_exponent.w);
       }

       var atten_ang = 1.0;
       let alpha_in = in.spot_dir_angles.z;
       let alpha_out = in.spot_dir_angles.w;
       if (alpha_in < FULL_CIRCLE_HALF_ANGLE_THRESHOLD) {
           if (alpha_out <= CONE_EPSILON) {
               return vec4<f32>(0.0);
           }
           if (d > CONE_EPSILON) {
               let dir = in.spot_dir_angles.xy;
               let cross_abs = abs(dir.x * in.offset.y - dir.y * in.offset.x);
               let dot_val = dir.x * in.offset.x + dir.y * in.offset.y;
               let theta = atan2(cross_abs, dot_val);
               if (theta > alpha_out) {
                   return vec4<f32>(0.0);
               }
               let span = alpha_out - alpha_in;
               if (theta > alpha_in && span > CONE_EPSILON) {
                   let u_t = (theta - alpha_in) / span;
                   atten_ang = max(0.0, 1.0 - u_t * u_t * (3.0 - 2.0 * u_t));
               }
           }
       }

       let scale = select(1.0, in.transmission, shadowed);
       return vec4<f32>(in.rgb_exponent.rgb * (atten_rad * atten_ang * scale), 0.0);
   }
   ```

---

### 3.3 退化与异常参数双端安全回退全矩阵

#### 3.3.1 两阶段校验与激活计数分流规则

1. **阶段 1（`Light2D::validate()` 静态值域校验）**：当 `self.kind == Light2DKind::Point` 时，违反 `0.0 <= inner_spot_angle_deg <= outer_spot_angle_deg <= 360.0`（含 `NaN` / `±Inf`）立即返回 `Err(Light2DIssue::SpotAngles)`。未通过 `validate()` 的光源由 `LightingDiagnostics2D::warn(entity, LightingIssue::Light(error))` 输出单次去重 `tracing::warn!`，并执行 `continue` **不加入 `ExtractedLighting2D.lights`**（不计入 `active_lights`）。
2. **阶段 2（`extract_point()` 世界变换与零能量裁剪校验）**：
   - `LightingIssue` 新增变体 `ConeDirection`（文案：`"cone point light requires a nonzero world +Y projection in the XY plane"`）。
   - 返回 `Err(LightingIssue::PointTransform)` 或 `Err(LightingIssue::ConeDirection)` 时，输出单次去重告警并执行 `continue` **不加入 `ExtractedLighting2D.lights`**。
   - 返回 `Ok(None)`（世界变换合法，但 `outer_radius <= 1e-5` 或 `alpha_out <= 1e-6`，含 `outer_spot_angle_deg == 0.0`）时，该光源属于**配置合法的零辐射激活光源**，**必须推入 `ExtractedLighting2D.lights`**（`point: None`，计入 `active_lights` 与 `matched_layers`），但在 `LightingPlan2D::build` 中不生成 GPU 绘制项（`0` 模板、`0` 实例提交）。

```rust
fn extract_point(light: &Light2D, world: Mat4) -> Result<Option<Point2D>, LightingIssue> {
    if !world.is_finite() {
        return Err(LightingIssue::PointTransform);
    }
    let x = world.x_axis.truncate().truncate().as_dvec2();
    let y = world.y_axis.truncate().truncate().as_dvec2();
    let len_y = y.length();
    let scale = x.length().max(len_y);
    let [inner_radius, outer_radius] =
        [light.inner_radius, light.outer_radius].map(|radius| (f64::from(radius) * scale) as f32);
    if !outer_radius.is_finite() {
        return Err(LightingIssue::PointTransform);
    }
    let alpha_in_f64 = f64::from(light.inner_spot_angle_deg) * (std::f64::consts::PI / 360.0);
    let alpha_out_f64 = f64::from(light.outer_spot_angle_deg) * (std::f64::consts::PI / 360.0);
    let is_full_circle = alpha_in_f64 >= std::f64::consts::PI - 1.0e-6;
    if !is_full_circle && len_y <= crate::lighting_2d::CONE_AXIS_MIN_LEN {
        return Err(LightingIssue::ConeDirection);
    }
    let dir = if len_y > crate::lighting_2d::CONE_AXIS_MIN_LEN {
        (y / len_y).as_vec2().to_array()
    } else {
        [0.0, 1.0]
    };
    let [alpha_in, alpha_out] = [alpha_in_f64 as f32, alpha_out_f64 as f32];
    Ok((outer_radius > 1.0e-5 && alpha_out > 1.0e-6).then_some(Point2D {
        position: world.w_axis.truncate().truncate(),
        inner_radius,
        outer_radius,
        falloff_exponent: light.falloff_exponent,
        spot_dir_angles: [dir[0], dir[1], alpha_in, alpha_out],
        shadow_strength: if light.shadows_enabled { light.shadow_strength } else { 0.0 },
    }))
}
```

#### 3.3.2 双端异常与边界安全回退矩阵

| 异常／退化工况 | 触发条件 | 校验阶段与返回结果 | `active_lights` 计入 | Editor 表现 | Player 表现 | 场景唯一光源时的画面表现 |
| --- | --- | --- | :---: | --- | --- | --- |
| **非法聚光角参数** | 角度含 `NaN`/`±Inf`、`< 0°`、`> 360°` 或 `inner > outer` | `validate()` -> `Err(Light2DIssue::SpotAngles)` | **否** | Inspector UI 夹取合法域；手写非法 RON 保留原值、显示红色诊断卡并输出单次去重告警 | 输出 1 次去重 `tracing::warn!` 并跳过该光源（零崩溃） | `active_lights == 0`，自动衔接**零激活光源直通原画**；若同场景有其他合法光源，仅本光源贡献 `[0, 0, 0]` |
| **零张角闭合光锥** | `inner == 0.0 && outer_spot_angle_deg == 0.0`（且变换合法） | `validate()` 通过；`extract_point()` -> **`Ok(None)`** | **是** | 无告警；正常作为激活暗场光源运行，`0` GPU 实例提交 | 无告警；`0` GPU 实例提交 | `active_lights == 1`，激活 2D 光照管线，命中排序层累积光强为线性 `[0, 0, 0]`（纯黑） |
| **硬边锥形光** | `0° < inner == outer < 360°`（或 $\alpha_{\text{out}} - \alpha_{\text{in}} \le 10^{-6}$） | `validate()` 通过；`extract_point()` -> `Ok(Some(Point2D))` | **是** | 正常绘制硬边扇区；`fs_point` 走 `span <= 1e-6` 防除零保护，零 `NaN` | 与 Editor 逐像素一致 | 扇区内按径向衰减受光，扇区外硬切为 `[0, 0, 0]` |
| **锥形光零 Y 缩放** | $\alpha_{\text{in}} < \pi - 10^{-6}$ 且实体或祖先 `scale.y == 0`（如 `scale = (1, 0, 1)`，使 $\ell_y \le 10^{-6}$） | `extract_point()` -> `Err(LightingIssue::ConeDirection)` | **否** | 输出 1 次去重 `ConeDirection` 告警并本帧停用该光源及扇区 Gizmo；恢复非零 `scale.y` 当帧自愈 | 输出 1 次去重 `ConeDirection` 告警并跳过，零除零／零 `NaN` | `active_lights == 0` 时自动回退零激活直通原画；有其他合法光源时本光源贡献 `[0, 0, 0]` |
| **锥形光 90° X 轴翻转** | $\alpha_{\text{in}} < \pi - 10^{-6}$ 且绕世界 X 轴旋转 `±90°`（局部 `+Y` 平行世界 `±Z`，使 $\ell_y \le 10^{-6}$） | `extract_point()` -> `Err(LightingIssue::ConeDirection)` | **否** | 输出 1 次去重 `ConeDirection` 告警并跳过；旋转回非正交角后当帧恢复 | 同左 | 同上 |
| **`360°` 全圆光零 Y 缩放或 90° X 翻转** | `inner == 360° && outer == 360°`（$\alpha_{\text{in}} \ge \pi - 10^{-6}$），`scale = (1, 0, 1)` 或 `rot_x = ±90°` | `extract_point()` -> **`Ok(Some(Point2D))`**（`dir = [0, 1]`, `scale_xy = 1.0`） | **是** | **零告警、正常全向发光**（保持与既有全圆 `Point` 100% 向后兼容） | **零告警、正常全向发光** | 正常按 $R_{\text{out}} = \text{outer\_radius} \times 1.0$ 渲染全向圆形点光 |
| **零外半径或双轴全零缩放** | `outer_radius == 0.0`，或 `360°` 全圆光在 `scale = (0, 0, 1)` 下使 $R_{\text{out}} \le 10^{-5}$ | `extract_point()` -> **`Ok(None)`** | **是** | 无告警，`0` GPU 实例提交 | 无告警，`0` GPU 实例提交 | `active_lights == 1`，维持激活暗场基线 `[0, 0, 0]` |
| **非有限世界矩阵或半径溢出** | `!world.is_finite()` 或 `!outer_radius_world.is_finite()` | `extract_point()` -> `Err(LightingIssue::PointTransform)` | **否** | 输出 1 次去重 `PointTransform` 告警并跳过 | 同左 | `active_lights == 0` 时回退直通原画 |

---

### 3.4 光层过滤、`ShadowCaster2D` 硬阴影遮挡与跨特性正交性契约

#### 3.4.1 排序层掩码（`SortingLayerMask2D`）与等价类切片合并

1. **5 排序层位掩码隔离**：锥形点光完全复用内置 5 层规范位掩码 `Background(-100, bit 0)`、`Default(0, bit 1)`、`Gameplay(100, bit 2)`、`Foreground(200, bit 3)`、`Overlay2D(300, bit 4)`。未知排序层名在 `Light2D.target_sorting_layers` 与 `ShadowCaster2D.target_sorting_layers` 过滤端输出单次去重告警并映射为 `0` 位（严禁回退至 `"Default"`）；渲染图元 `sorting_layer` 未知层名沿用回退至 `"Default"`（`1 << 1`）。
2. **等价类切片压缩（`1..=5` 张切片）**：`LightingPlan2D::build` 仅遍历当前帧存在可见 `Lit` 图元的排序层，按每层签名 `Signature { ambient, points, casters }` 合并等价切片。相同目标层掩码的锥形光、全向点光与全局光共享同一张 `Rgba16Float` 切片；当锥形光因 `outer_spot_angle_deg == 0.0` 或 $R_{\text{out}} \le 10^{-5}$ 返回 `point: None` 时，不推入 `Slice2D.points`，避免空绘制污染切片签名。

#### 3.4.2 锥顶射线硬阴影挤出、`self_shadows` 与半透明阴影锥外防漏光

1. **锥顶 $\mathbf{L}$ 射线硬阴影几何复用**：锥形点光的所有光线均从唯一世界锥顶 $\mathbf{L} = \text{world.w\_axis.xy}$ 放射状发出，截止距离为 $R_{\text{out}}$。`prepare_point` 直接复用 `crates/me-base/src/shadow_2d.rs` 的 `CasterGeometry::project(L, R_out, caster.self_shadows)`（涵盖 `Rect`、`SpriteBounds`、`Polygon` 与 `TilemapSolidCells` 四种轮廓）及按 `(light.entity, caster.entity)` 索引的帧内投影缓存。背光边沿 $(\mathbf{A}-\mathbf{L})$、$(\mathbf{B}-\mathbf{L})$ 射线方向外推 $E = 2.5 R_{\text{out}} + \operatorname{diag}(P)$，确保远端封盖完全越过光锥外弧边界。
2. **`self_shadows: false / true` 与 `FullyOccluded` 语义**：
   - **`self_shadows == false`**：不向模板缓冲写入遮挡体内部三角形。处于光锥张角内的墙体／箱体正面正常按 $\operatorname{atten}_{\text{rad}}(d)\cdot\operatorname{atten}_{\text{ang}}(\theta)$ 受光，背光区进入硬阴影本影。
   - **`self_shadows == true`**：遮挡体自身内部耳切三角形与背面挤出体一并写入模板缓冲。当锥顶 $\mathbf{L}$ 严格埋入 `self_shadows == true` 遮挡体内部时，`project` 返回 `ShadowProjection2D::FullyOccluded`：`shadow_strength == 1.0` 时整光剔除（`0` GPU 提交）；`0.0 < shadow_strength < 1.0` 时将 `linear_rgb` 预乘 `(1.0 - shadow_strength)` 并携带原 `spot_dir_angles` 提交单次 `unshadowed` 实例，仍由 `fs_point` 乘算 $\operatorname{atten}_{\text{ang}}(\theta)$。
3. **`0.0 < shadow_strength < 1.0` 半遮蔽 Pass 锥外零漏光保证**：
   - 当锥形光存在有效阴影三角面时，`LightMap2DRenderer` 分配递增的 8 位 `stencil_ref`（`1..=255`；超过 `255` 盏带阴影点光／锥形光自动以 `Color LoadOp::Load` + `Stencil LoadOp::Clear(0)` 续接新 Pass），依次执行 `ShadowStencil`（写入 `stencil_ref`）、`Accumulate` 未遮挡区（`NotEqual(stencil_ref)`，`shadowed = false`）与可选 `Accumulate` 半遮蔽本影区（`Equal(stencil_ref)`，`shadowed = true`，`scale = 1.0 - shadow_strength`）。
   - **关键不变量**：`self.lit`、`self.shadowed` 与 `self.unshadowed` 三条管线共用同一个 `fs_point` 入口，且 `fs_point` 在乘算 `scale` 之前先执行 $\theta > \alpha_{\text{out}} \implies \text{return } \mathbf{0}$；因此即便阴影挤出三角面延伸至光锥外扇区（$\theta > \alpha_{\text{out}}$），半遮蔽本影 Pass 在锥外像素的输出仍恒为精确 `0.0`，**零锥外漏光伪影**。

#### 3.4.3 跨特性正交性与多光源／法线贴图光场叠加契约

| 耦合子系统 | 正交交互与合成规则 |
| --- | --- |
| **`PixelPerfectCamera2D`** | 启用像素完美相机时，`LightMap2D` 纹理尺寸强制等于参考分辨率 `Rw × Rh`，并绑定与世界 Sprite 一致的 `reference_projection(&scene.camera, layout)`。锥形光角度羽化、硬边切线与硬阴影统一在 `Rw × Rh` 参考像素网格上完成受光混合，再执行整数倍 `Nearest` 放大与黑边合成；留黑边区域永不被光锥染亮。 |
| **`SpriteAtlas` 透明纹素隔离** | `ordered_quad.wgsl` 中 `light_rgb` 仅乘算线性 `color.rgb`，严格保持 `color.a` 不变。图集子图四周 `alpha = 0` 的透明纹素在强聚光照射下保持全透明，零白边、零邻图串色。 |
| **`UiCanvas` 与缺图洋红占位** | `WorldSpace`、`ScreenSpaceCamera`、`ScreenSpaceOverlay` 三种模式的全部 Canvas 图元，以及 `OrderedQuad::MISSING_SPRITE`（洋红棋盘格）和缺失 Tile 占位块恒定为 `Unlit`，永不采样 `LightMap2D`。 |
| **同场景 `Global` + `Point/Cone` + `Freeform` 叠加** | 同一 `Rgba16Float` 切片内按 `Clear(GlobalSum) -> Point/Cone(ShadowStencil + Accumulate) -> Freeform(Accumulate)` 顺序执行硬件 `BlendFactor::One + One` 线性累加。`Frame Debugger` 对每盏锥形光如实上报 `ShadowStencil` 与 `Accumulate` 事件，支持单步截断回放。 |
| **`Sprite` 法线贴图 4-MRT 方向光场** | 与 [sprite-normal-lighting-2d.md](sprite-normal-lighting-2d.md) 正交融合：当存在有效法线受光图元（`light_stride = 4`）时，锥形光使用同一三维单位入射向量 $\hat{\mathbf{L}}_k(\mathbf{P}) = \operatorname{normalize}((-v_x, -v_y, \text{height}))$ 及含角度衰减的有效辐射 $\mathbf{I}_k(\mathbf{P}) = \text{linear\_rgb} \cdot \operatorname{atten}_{\text{rad}}(d) \cdot \operatorname{atten}_{\text{ang}}(\theta) \cdot S_k(\mathbf{P})$ 向 `E_flat` 与 `E_B0..E_B2` 累加；无激活法线受光图元时退化为单切片模式（`light_stride = 1`）。 |

---

## 4. 编辑器创建入口、Inspector 双滑条联动、扇区 Gizmo 与事务／Play-Stop 隔离

### 4.1 创建菜单、挂载入口与预设参数契约

1. **新增菜单路径与既有入口兼容**：
   - `menus.rs`、`context_menus.rs` 与 `canvas_menus.rs` 在顶部菜单 `GameObject`、Hierarchy `+` 菜单（`OpenMenu::Create`）、Hierarchy 右键菜单（`OpenMenu::HierContext`）及 Scene 2D 右键 `Create Object Here` 中新增 **`Light 2D > Spot Light 2D`**（固定动作 ID 为 **`"Create_SpotLight2D"`**）。
   - `lighting_2d_panel.rs` 在 `"2D Lights"` 混音台底部同步追加 **`[+ Spot Light 2D]`** 快捷创建按钮。
2. **各入口默认预设参数（表 4-1）**：

| 创建或挂载入口 | 固定 Action ID | 生成实体名称 | `kind` | `(inner_spot_angle_deg, outer_spot_angle_deg)` | `(inner_radius, outer_radius)` | 初始位置与旋转 |
| --- | --- | --- | :---: | :---: | :---: | --- |
| `Light 2D > Global Light 2D` | `Create_GlobalLight2D` | `"Global Light 2D"` | `Global` | `(360.0, 360.0)` | `(0.5, 5.0)` | `(0.0, 0.0, 0.0)`，`Quat::IDENTITY` |
| `Light 2D > Point Light 2D` | `Create_PointLight2D` | `"Point Light 2D"` | `Point` | **`(360.0, 360.0)`**（保持不变） | `(0.5, 5.0)` | Scene 2D 右键点 `(x, y, 0.0)` 或原点，`Quat::IDENTITY` |
| **`Light 2D > Spot Light 2D`** | **`Create_SpotLight2D`** | **`"Spot Light 2D"`** | **`Point`** | **`(30.0, 60.0)`** | `(0.5, 5.0)` | Scene 2D 右键点 `(x, y, 0.0)` 或原点，`Quat::IDENTITY`（局部 `+Y` 朝上） |
| `Component > Rendering 2D > Light 2D` | `AddComp_Light2D` | 保持原实体名 | `Point` | **`(360.0, 360.0)`**（`Light2D::default()`） | `(0.5, 5.0)` | 保持原实体 `LocalTransform` 不变 |

3. **Hierarchy 徽章与 `Lighting` 混音台摘要区分**：
   - 若 `kind == Light2DKind::Point` 且 `light.is_omnidirectional_point()` 为真，Hierarchy 徽章保持 `"2D Point"`，`Lighting` 面板摘要行显示 `Point · R {r_in:.2}–{r_out:.2} · Layers: {layers}`。
   - 若 `kind == Light2DKind::Point`、配置合法且任一锥角 `< 360.0`，Hierarchy 徽章显示 `"2D Spot"`，`Lighting` 面板摘要行显示 `Spot · {inner:.0}°–{outer:.0}° · R {r_in:.2}–{r_out:.2} · Layers: {layers}`。
   - 若 `light.validate().is_err()`，Hierarchy 徽章显示红色 `"! Light2D"`。

### 4.2 Inspector 双滑条耦合夹取与异常恢复契约

当 `light.kind == Light2DKind::Point` 时，`crates/me-editor/src/inspector_lighting_2d.rs` 在 `Radial Attenuation` 分区下方、`2D Hard Shadows` 分区上方构建 `Spot Angle (Full Cone °)` 控件组：

1. **控件 ID 与 `200 px` 窄栏响应式布局**：
   - `Inner Spot Angle` 绑定滑条 `"Slider_Light2dInnerSpotAngle"`（归一化比例 `inner_spot_angle_deg / 360.0`）与数值框 `"Input_Light2dInnerSpotAngle"`（字段键 `"Light2dInnerSpotAngle"`，范围 `[0.0, 360.0]`）。
   - `Outer Spot Angle` 绑定滑条 `"Slider_Light2dOuterSpotAngle"`（归一化比例 `outer_spot_angle_deg / 360.0`）与数值框 `"Input_Light2dOuterSpotAngle"`（字段键 `"Light2dOuterSpotAngle"`，范围 `[0.0, 360.0]`）。
   - 当 `inspector_available_width >= 260.0` 时采用单行左右布局；当 `< 260.0`（含 `200 px` 窄栏门禁）时自动切换为上下双行布局，防止滑条与输入框越界裁切。
2. **双滑条双向耦合夹取规则（`lighting_2d_actions::set_spot_angle`）**：
   ```rust
   pub(crate) fn set_spot_angle(light: &mut Light2D, inner: bool, value_deg: f32) {
       if !value_deg.is_finite() {
           return;
       }
       let value = value_deg.clamp(0.0, 360.0);
       if inner {
           light.inner_spot_angle_deg = value;
           light.outer_spot_angle_deg =
               bounded(light.outer_spot_angle_deg, 0.0, 360.0, 360.0).max(value);
       } else {
           light.outer_spot_angle_deg = value;
           light.inner_spot_angle_deg =
               bounded(light.inner_spot_angle_deg, 0.0, 360.0, 360.0).min(value);
       }
   }
   ```
   - 调高 `Inner` 大于当前 `outer_spot_angle_deg` 时同步推高 `outer_spot_angle_deg`（上限 `360.0`）；调低 `Outer` 小于当前 `inner_spot_angle_deg` 时同步压低 `inner_spot_angle_deg`（下限 `0.0`）。
3. **手写非法 RON 诊断卡与一键恢复**：当 `light.validate()` 返回 `Err(Light2DIssue::SpotAngles)` 时，`inspector_lighting_2d` 渲染红色诊断卡 `Light2dDiagnostic`，提供 `"Btn_Light2dSwapSpotAngles"`（夹取至 `[0.0, 360.0]` 后小值赋 `inner`、大值赋 `outer`）、`"Btn_Light2dClampSpotAngles"`（将 `inner` 钳制为 `inner.min(outer)`）及通用修复按钮 `"Btn_Light2dRepair"`。

### 4.3 Scene 2D 扇区 Gizmo 与全圆 8 手柄零退化契约

`crates/me-editor/src/lighting_2d_gizmos/spot.rs` 负责锥形扇区几何与手柄命中计算：

1. **统一世界光轴阈值**：读取实体 `WorldTransform::to_mat4()` 第 1 列二维向量 $\mathbf{d}_{\text{raw}} = \text{world.y\_axis.xy}$（提升至 `f64` 计算 $\ell_y = \|\mathbf{d}_{\text{raw}}\|_2$）。对于锥形模式（`!light.is_omnidirectional_point()`），仅当矩阵有限且 $\ell_y > \text{CONE\_AXIS\_MIN\_LEN} = 10^{-6}$ 时绘制扇区 Gizmo（中心方位角 $\theta_0 = \operatorname{atan2}(d_y, d_x)$）；当 $\ell_y \le 10^{-6}$ 时与渲染提取器一致暂停扇区绘制。
2. **全圆模式 8 手柄零退化（`inner_spot_angle_deg == 360.0 && outer_spot_angle_deg == 360.0`）**：保持既有全圆绘制分支（`360°` 实线外圆、`360°` 虚线内圆及 `±X, ±Y` 轴向共 **`8` 个** `"scene_view::light2d_handle"` 手柄），严禁绘制扇区割线或角度手柄，确保既有单测零回归。
3. **锥形模式扇区弧线、边界射线与对称手柄**：
   - 设世界光源中心为 $\mathbf{L}$，世界内外半径为 $R_{\text{in}}, R_{\text{out}}$，内外半角弧度为 $\alpha_{\text{in}}, \alpha_{\text{out}}$。
   - **外锥弧线与边界射线**（暖金色 `pk::IC_LIGHT`，线宽 `1.5 px`）：`0.0 < outer < 360.0` 时在 $R_{\text{out}}$ 绘制 $[\theta_0 - \alpha_{\text{out}}, \theta_0 + \alpha_{\text{out}}]$ 实线圆弧及从 $\mathbf{L}$ 到两侧弧端点的 2 条实线边界射线；`outer == 360.0` 时绘制整圆无外割线；`outer == 0.0` 时沿 $\hat{\mathbf{D}}$ 绘制 1 条长 $R_{\text{out}}$ 的中心轴实线。
   - **内锥弧线与过渡虚线**（亮蓝色 `INNER`，线宽 `1.0 px`，虚线）：`R_in > 0.0` 时在 $R_{\text{in}}$ 绘制 $[\theta_0 - \alpha_{\text{in}}, \theta_0 + \alpha_{\text{in}}]$ 虚线圆弧；`0.0 < inner < outer` 时沿 $\theta_0 \pm \alpha_{\text{in}}$ 绘制 2 条至 $R_{\text{out}}$ 的半影过渡虚线。
   - **交互手柄**（`corner_radius: 0.0`，内部子节点名含 `"::"`）：沿 $\hat{\mathbf{D}}$ 在 $\mathbf{L} + R_{\text{out}}\hat{\mathbf{D}}$（`8×8 px`）与 $\mathbf{L} + R_{\text{in}}\hat{\mathbf{D}}$（`7×7 px`）放置内外半径手柄；在外弧两端 $\mathbf{L} + R_{\text{out}}\mathbf{d}(\theta_0 \pm \alpha_{\text{out}})$ 放置 2 个 `8×8 px` 外锥角手柄，在 $\mathbf{L} + R_{\text{handle\_in}}\mathbf{d}(\theta_0 \pm \alpha_{\text{in}})$ 放置 2 个 `7×7 px` 内锥角手柄（`inner == outer` 时取 $R_{\text{handle\_in}} = 0.70 R_{\text{out}}$，其余取 $\max(R_{\text{in}}, 0.70 R_{\text{out}})$ 防重叠）。拖拽角度手柄按 `2.0 * acos(clamp(v_hat · D_hat, -1.0, 1.0)).to_degrees()` 调用 `set_spot_angle` 实时预览，并在光标旁显示 `"θ_in"` / `"θ_out"` 读数。

### 4.4 单笔原子 `Undo / Redo` 事务与 `Play / Stop` 状态隔离

1. **单笔 `SceneOp::UpdateLight2D` 原子撤销事务**：全部锥形投光编辑统一经 `crates/me-scene/src/lighting_transaction.rs` 执行（零 `transaction.rs` 修改）。滑条按下缓存 `before` 快照、拖动实时联动预览、释放仅在 `after != before` 时提交**唯一 1 笔** `TransactionBatch`（单次 `Ctrl+Z` 同步还原耦合修改后的内外锥角）；拖拽途中按 `Esc` 立即恢复 `before` 且不污染 `(undo_len, redo_len)` 与 `scene_dirty`；删除含锥形 `Light2D` 实体后 `Ctrl+Z` 完整还原层级、旋转四元数与内外锥角。
2. **`Play -> 运行期修改 -> Stop` 100% 作者态隔离**：`EditorState::enter_play_mode` 捕获完整快照；`Play / Pause` 期间脚本或 Inspector 热改内外锥角、旋转或开关均当帧生效；`EditorState::exit_play_mode` 还原快照并清空全部 Gizmo／滑条拖拽瞬态，100% 恢复进入 `Play` 前的内外锥角、位姿、选中项、撤销栈深度与 `scene_dirty` 标志。

---

## 5. 原创确定性夹具、WGPU 像素中心真值表与双端零残留验证规程

### 5.1 原创无版权依赖夹具包规划与统一像素中心基线

1. 实现阶段必须在 `assets/light-2d-cone/` 下创建独立的原创程序化夹具包，**严禁**修改既有 `assets/lighting-2d-mvp/` 下的任何文件，保持既有 `verify-lighting-2d.py` 回归基线零改动。
2. 每个资产文件必须配对 `schema_version: 2` 的 `.meta` 侧车文件并通过 `npm run check:asset-meta` 校验；`guid` 统一按 `uuid5(NAMESPACE_URL, "mengine/" + relative_posix_path)` 确定性派生（严禁全零或随机变动）。

表 5-1 规定 `assets/light-2d-cone/` 全部 5 对资产与 `.meta` 侧车（共 10 个版本化文件）的相对路径、导入器与确定性 `AssetGuid`。

| 资产相对路径（`relative_posix_path`） | 配对侧车路径 | `importer` | 规范 UUIDv5 字符串 | RON `guid` 16 字节元组 |
| --- | --- | :---: | --- | --- |
| `assets/light-2d-cone/Textures/cone_white.png` | `.../cone_white.png.meta` | `Sprite` | `ca798076-84e3-51f5-acd9-bea65011e83e` | `((202, 121, 128, 118, 132, 227, 81, 245, 172, 217, 190, 166, 80, 17, 232, 62))` |
| `assets/light-2d-cone/Atlases/Light2dCone.spriteatlas.ron` | `.../Light2dCone.spriteatlas.ron.meta` | `SpriteAtlas` | `8a5fe4d3-de38-5079-82eb-152a81a487fe` | `((138, 95, 228, 211, 222, 56, 80, 121, 130, 235, 21, 42, 129, 164, 135, 254))` |
| `assets/light-2d-cone/scenes/ConeFalloffAndLegacyPoint.mscene.ron` | `.../ConeFalloffAndLegacyPoint.mscene.ron.meta` | `Scene` | `50912458-abe1-553f-b72d-088ec311ac51` | `((80, 145, 36, 88, 171, 225, 85, 63, 183, 45, 8, 142, 195, 17, 172, 81))` |
| `assets/light-2d-cone/scenes/TransformMirrorAndLayers.mscene.ron` | `.../TransformMirrorAndLayers.mscene.ron.meta` | `Scene` | `a1bcdde1-0ba8-5ad0-8dab-5f47e1767222` | `((161, 188, 221, 225, 11, 168, 90, 208, 141, 171, 95, 71, 225, 118, 114, 34))` |
| `assets/light-2d-cone/scenes/ConeShadowOcclusion.mscene.ron` | `.../ConeShadowOcclusion.mscene.ron.meta` | `Scene` | `7bfe6f4a-6ace-552b-8aa5-e53545ec30ea` | `((123, 254, 111, 74, 106, 206, 85, 43, 138, 165, 229, 53, 69, 236, 48, 234))` |

3. **程序化纯白纹理与侧车规格**：
   - `Textures/cone_white.png` 尺寸固定为 `16 × 16` 像素，8-bit `RGBA` 恒为 `(255, 255, 255, 255)`；配对侧车采用 `pixels_per_unit: 16.0`、`pivot: (0.5, 0.5)`、`border: (4.0, 4.0, 4.0, 4.0)`、`filter_mode: Nearest`、`srgb: true`、`mode: Single`（`sprite_slice_id: 0`，兼容 `Simple` 与任意 `size` 的 `Sliced` 铺底而不改变实体 `scale`）。
   - `Atlases/Light2dCone.spriteatlas.ron` 配置 `schema_version: 1, max_page_size: 2048, padding_px: 2, entries: [Folder(path: "assets/light-2d-cone/Textures")]`，用于验证源码散图绑定与烘焙图集绑定逐像素等价。
4. **统一相机、离屏分辨率与 WGPU 片元中心映射**：
   - 离屏目标固定为 **`640 × 360`** `Rgba8UnormSrgb`，清屏 `SolidColor (0, 0, 0, 1)`。
   - 正交相机 `MainCamera` 位于 `(0.0, 0.0, 10.0)`，`orthographic_size: 4.5`，世界可见矩形严格覆盖 `x ∈ [-8.0, +8.0]`、`y ∈ [-4.5, +4.5]`（每 `1.0` 世界单位精确对应 **`40.0 px`**）。
   - 屏幕像素 `(px, py)`（左上 `(0, 0)`）的 WGPU 片元中心 `(px + 0.5, py + 0.5)` 精确映射至世界坐标：
     $$x_{\text{frag}} = \frac{(px + 0.5) - 320.0}{40.0}, \qquad y_{\text{frag}} = \frac{180.0 - (py + 0.5)}{40.0}$$
   - 表 5-3、表 5-5、表 5-7 的全部 **31 个探针**均经双精度 `f64` 与 `Rgba16Float` 半精度 `f16` 双重验算，整数真值偏差为 **`0 LSB`**（底光 `Global(1, 1, 1, intensity = 0.05)` 精确对应 `sRGB 63`）；跨后端验收允许每 RGB 通道 **`±2` LSB** 容差，`Alpha` 恒等于 **`255`**。

---

### 5.2 三套确定性验收场景与像素中心真值表

#### 5.2.1 场景 1：`ConeFalloffAndLegacyPoint.mscene.ron`（锥内、过渡带、锥外、硬边锥与旧 `Point` 全圆对称）

表 5-2 定义场景 1 的实体布局（3 盏点光／锥光外圆互不相交）。

| `stable_id` | 实体名称 | 变换 `(translation / rotation / scale)` | 挂载组件与关键参数 |
| :---: | --- | --- | --- |
| `1` | `MainCamera` | `(0.0, 0.0, 10.0)` / `(0, 0, 0, 1)` / `(1, 1, 1)` | `Orthographic`, `orthographic_size: 4.5`, `clear_color: (0, 0, 0, 1)` |
| `2` | `GameplayBoard` | `(0.0, 0.0, 0.0)` / `(0, 0, 0, 1)` / `(1, 1, 1)` | `SpriteRenderer`: `cone_white.png` (`slice_id: 0`), `Sliced`, `size: Some((16.0, 9.0))`, `color: (1, 1, 1, 1)`, `sorting_layer: "Gameplay"`, `order_in_layer: 0`, `light_mode: Lit` |
| `3` | `GlobalAmbient` | `(0.0, 0.0, 0.0)` / `(0, 0, 0, 1)` / `(1, 1, 1)` | `Light2D`: `kind: Global`, `color: (1.0, 1.0, 1.0)`, `intensity: 0.05`, `target_sorting_layers: Layers(["Gameplay"])` |
| `4` | `SoftConeLeft` | `(-4.0, -2.0, 0.0)` / `(0, 0, 0, 1)` / `(1, 1, 1)` | `Light2D`: `kind: Point`, `color: (0.0, 1.0, 0.0)`, `intensity: 0.95`, `Layers(["Gameplay"])`, `inner_radius: 1.0`, `outer_radius: 4.0`, **`inner_spot_angle_deg: 60.0`**, **`outer_spot_angle_deg: 120.0`**, `falloff_exponent: 1.0`, `shadows_enabled: false`, `shadow_strength: 1.0` |
| `5` | `HardConeTop` | `(-0.2, 2.5, 0.0)` / `(0, 0, 0, 1)` / `(1, 1, 1)` | `Light2D`: `kind: Point`, `color: (1.0, 0.0, 0.0)`, `intensity: 0.95`, `Layers(["Gameplay"])`, `inner_radius: 0.5`, `outer_radius: 1.6`, **`inner_spot_angle_deg: 90.0`**, **`outer_spot_angle_deg: 90.0`**, `falloff_exponent: 1.0`, `shadows_enabled: false`, `shadow_strength: 1.0` |
| `6` | `LegacyOmniPoint` | `(4.0, 0.0, 0.0)` / `(0, 0, 0, 1)` / `(1, 1, 1)` | `Light2D`: `kind: Point`, `color: (0.0, 0.0, 1.0)`, `intensity: 0.95`, `Layers(["Gameplay"])`, `inner_radius: 0.8`, `outer_radius: 2.8`, **RON 显式省略两个聚光角字段**（反序列化补齐 `360.0 / 360.0`），`falloff_exponent: 1.0`, `shadows_enabled: false`, `shadow_strength: 1.0` |

表 5-3 列出场景 1 的 11 个确定性探针像素真值。

| 探针编号 | 像素 `(px, py)` | 片元中心 `(x_frag, y_frag)` | 距对应光源 `(d, θ)` | `(atten_rad, atten_ang)` | 线性总光强 `(R, G, B)` | 精确 `sRGB` `RGBA` 真值 | 验收容差与覆盖语义 |
| --- | :---: | :---: | :---: | :---: | :---: | :---: | --- |
| `S1_P01_ConeCore` | `(160, 236)` | `(-3.9875, -1.4125)` | `(0.5876, 1.22°)` | `(1.00000, 1.00000)` | `(0.05000, 1.00000, 0.05000)` | **`(63, 255, 63, 255)`** | RGB `±2`：软锥内核心满强（$d < 1.0, \theta < 30^\circ$） |
| `S1_P02_ConeRadialMid` | `(160, 160)` | `(-3.9875, +0.4875)` | `(2.4875, 0.29°)` | `(0.50623, 1.00000)` | `(0.05000, 0.53092, 0.05000)` | **`(63, 193, 63, 255)`** | RGB `±2`：锥内轴线纯径向衰减中点（$u_r = 0.4958$） |
| `S1_P03_ConeAngularMid` | `(184, 235)` | `(-3.3875, -1.3875)` | `(0.8662, 45.00°)` | `(1.00000, 0.50000)` | `(0.05000, 0.52500, 0.05000)` | **`(63, 192, 63, 255)`** | RGB `±2`：内半径内纯角度过渡带精确 $45.00^\circ$（$u_\theta = 0.5$） |
| `S1_P04_ConeCompound` | `(224, 195)` | `(-2.3875, -0.3875)` | `(2.2804, 45.00°)` | `(0.60901, 0.50000)` | `(0.05000, 0.33928, 0.05000)` | **`(63, 157, 63, 255)`** | RGB `±2`：过渡带角度×径向复合双衰减 |
| `S1_P05_ConeOutside` | `(240, 260)` | `(-1.9875, -2.0125)` | `(2.0125, 90.36°)` | `(0.73515, 0.00000)` | `(0.05000, 0.05000, 0.05000)` | **`(63, 63, 63, 255)`** | RGB `±2`：外半径内但偏角 $\theta > 60^\circ$ 锥外截断仅剩底光 |
| `S1_P06_HardConeInside` | `(312, 48)` | `(-0.1875, +3.2875)` | `(0.7876, 0.91°)` | `(0.83067, 1.00000)` | `(0.83914, 0.05000, 0.05000)` | **`(236, 63, 63, 255)`** | RGB `±2`：`90° == 90°` 硬边锥内正常发光，无除零 `NaN` |
| `S1_P07_HardConeOutside` | `(360, 68)` | `(+1.0125, +2.7875)` | `(1.2461, 76.66°)` | `(0.24390, 0.00000)` | `(0.05000, 0.05000, 0.05000)` | **`(63, 63, 63, 255)`** | RGB `±2`：`90° == 90°` 硬边锥外锐利截止为底光 |
| `S1_P08_LegacyUp` | `(480, 119)` | `(+4.0125, +1.5125)` | `(1.5126, 0.47°)` | `(0.70965, 1.00000)` | `(0.05000, 0.05000, 0.72417)` | **`(63, 63, 221, 255)`** | RGB `±2`：省略角度字段旧 `Point` 正上方（`+Y`）受光 |
| `S1_P09_LegacyDown` | `(480, 240)` | `(+4.0125, -1.5125)` | `(1.5126, 179.53°)` | `(0.70965, 1.00000)` | `(0.05000, 0.05000, 0.72417)` | **`(63, 63, 221, 255)`** | RGB `±2`：旧 `Point` 正下方（`-Y`）等距全圆受光（与 `P08` 恒等） |
| `S1_P10_LegacyRight` | `(540, 179)` | `(+5.5125, +0.0125)` | `(1.5126, 89.53°)` | `(0.70965, 1.00000)` | `(0.05000, 0.05000, 0.72417)` | **`(63, 63, 221, 255)`** | RGB `±2`：旧 `Point` 正右方（`+X`）等距全圆受光（与 `P08` 恒等） |
| `S1_P11_LegacyLeft` | `(419, 179)` | `(+2.4875, +0.0125)` | `(1.5126, 89.53°)` | `(0.70965, 1.00000)` | `(0.05000, 0.05000, 0.72417)` | **`(63, 63, 221, 255)`** | RGB `±2`：旧 `Point` 正左方（`-X`）等距全圆受光（四向 `0 LSB` 对称） |

---

#### 5.2.2 场景 2：`TransformMirrorAndLayers.mscene.ron`（旋转、父子镜像、光层隔离与退化零缩放跳过）

`BackgroundBoard`（`Background` 层）铺满全视口 `[-8.0, +8.0] × [-4.5, +4.5]`；`GameplayBoard`（`Gameplay` 层）中心 `(0.0, -0.85, 0.0)`、`size: Some((16.0, 7.3))`，精确覆盖 `y ∈ [-4.5, +2.8]`（`py ∈ [68, 359]`），顶带 `y ∈ (+2.8, +4.5]`（`py ∈ [0, 67]`）暴露 `BackgroundBoard`。绕 `+Z` 旋转 `-90°` 四元数取 `(0.0, 0.0, -0.70710677, 0.70710677)`，旋转 `-45°` 四元数取 `(0.0, 0.0, -0.38268343, 0.9238795)`。

表 5-4 定义场景 2 的全部实体与层级结构。

| `stable_id` | 实体名称（`parent_id`） | 局部变换 `(translation / rotation / scale)` | 挂载组件与关键参数 |
| :---: | --- | --- | --- |
| `1` | `MainCamera` (`None`) | `(0.0, 0.0, 10.0)` / `(0, 0, 0, 1)` / `(1, 1, 1)` | `Orthographic`, `orthographic_size: 4.5`, `clear_color: (0, 0, 0, 1)` |
| `2` | `BackgroundBoard` (`None`) | `(0.0, 0.0, 0.0)` / `(0, 0, 0, 1)` / `(1, 1, 1)` | `SpriteRenderer`: `cone_white.png`, `Sliced`, `size: Some((16.0, 9.0))`, `sorting_layer: "Background"`, `light_mode: Lit` |
| `3` | `GameplayBoard` (`None`) | `(0.0, -0.85, 0.0)` / `(0, 0, 0, 1)` / `(1, 1, 1)` | `SpriteRenderer`: `cone_white.png`, `Sliced`, `size: Some((16.0, 7.3))`, `sorting_layer: "Gameplay"`, `light_mode: Lit` |
| `4` | `GlobalAmbient` (`None`) | `(0.0, 0.0, 0.0)` / `(0, 0, 0, 1)` / `(1, 1, 1)` | `Light2D`: `kind: Global`, `color: (1, 1, 1)`, `intensity: 0.05`, `Layers(["Background", "Gameplay"])` |
| `5` | `RotatedZSpot` (`None`) | `(-5.8, -2.0, 0.0)` / `(0, 0, -0.70710677, 0.70710677)` / `(1, 1, 1)` | `Light2D`: `Point`, `color: (1, 0, 0)`, `intensity: 0.95`, `Layers(["Gameplay"])`, `R_in: 0.8, R_out: 2.0`, `spot: (60.0, 120.0)`, `exp: 1.0`, `shadows_enabled: false` |
| `6` | `DirectObliqueSpot` (`None`) | `(-1.6, -2.2, 0.0)` / `(0, 0, -0.38268343, 0.9238795)` / `(1, 1, 1)` | `Light2D`: `Point`, `color: (0, 1, 0)`, `intensity: 0.95`, `Layers(["Gameplay"])`, `R_in: 0.5, R_out: 1.4`, `spot: (50.0, 100.0)`, `exp: 1.0`, `shadows_enabled: false` |
| `7` | `MirrorParentX` (`None`) | `(0.0, 0.0, 0.0)` / `(0, 0, 0, 1)` / **`(-1.0, 1.0, 1.0)`** | 空变换父节点（提供水平镜像负缩放） |
| `8` | `MirroredObliqueSpot` (`Some(7)`) | `(-1.6, -2.2, 0.0)` / `(0, 0, -0.38268343, 0.9238795)` / `(1, 1, 1)` | `Light2D`: 参数同 `DirectObliqueSpot`（世界坐标镜像至 `(+1.6, -2.2)`，世界光轴镜像至左上 `135°`） |
| `9` | `VerticalMirrorSpot` (`None`) | `(-3.5, 2.0, 0.0)` / `(0, 0, 0, 1)` / **`(1.0, -1.0, 1.0)`** | `Light2D`: `Point`, `color: (0, 0, 1)`, `intensity: 0.95`, `Layers(["Gameplay"])`, `R_in: 0.6, R_out: 1.6`, `spot: (60.0, 110.0)`, `exp: 1.0`, `shadows_enabled: false` |
| `10` | `LayerFilterSpot` (`None`) | `(1.5, 2.8, 0.0)` / `(0, 0, -0.70710677, 0.70710677)` / `(1, 1, 1)` | `Light2D`: `Point`, `color: (0, 1, 1)`, `intensity: 0.95`, **`Layers(["Gameplay"])`**, `R_in: 1.2, R_out: 2.4`, `spot: (60.0, 120.0)`, `exp: 1.0`, `shadows_enabled: false` |
| `11` | `DegenerateZeroScaleY` (`None`) | `(5.8, -2.0, 0.0)` / `(0, 0, 0, 1)` / **`(1.0, 0.0, 1.0)`** | `Light2D`: `Point`, `color: (1, 1, 0)`, **`intensity: 10.0`**, `Layers(["Gameplay"])`, `R_in: 1.0, R_out: 2.0`, `spot: (90.0, 150.0)`, `exp: 1.0`, `shadows_enabled: false` |

表 5-5 列出场景 2 的 11 个确定性探针像素真值。

| 探针编号 | 像素 `(px, py)` | 片元中心 `(x_frag, y_frag)` | 可见排序层 | 距目标光源 `(d, θ)` | 线性总光强 `(R, G, B)` | 精确 `sRGB` `RGBA` 真值 | 验收容差与覆盖语义 |
| --- | :---: | :---: | :---: | :---: | :---: | :---: | --- |
| `S2_P01_RotZ_PreAxis` | `(88, 220)` | `(-5.7875, -1.0125)` | `Gameplay` | `(0.9876, 89.27°)` | `(0.05000, 0.05000, 0.05000)` | **`(63, 63, 63, 255)`** | RGB `±2`：Z 旋转前原 `+Y` 方向已处于锥外，仅剩底光 |
| `S2_P02_RotZ_PostCore` | `(112, 260)` | `(-5.1875, -2.0125)` | `Gameplay` | `(0.6126, 1.17°)` | `(1.00000, 0.05000, 0.05000)` | **`(255, 63, 63, 255)`** | RGB `±2`：绕 Z 旋转 `-90°` 后新 `+X` 光轴核心满强 |
| `S2_P03_RotZ_PostTrans` | `(136, 224)` | `(-4.5875, -1.1125)` | `Gameplay` | `(1.5026, 36.20°)` | `(0.36517, 0.05000, 0.05000)` | **`(163, 63, 63, 255)`** | RGB `±2`：旋转后斜向过渡区（`ar=0.37300, aa=0.88944`） |
| `S2_P04_RefOblique` | `(280, 244)` | `(-0.9875, -1.6125)` | `Gameplay` | `(0.8487, 1.19°)` | `(0.05000, 0.68266, 0.05000)` | **`(63, 215, 63, 255)`** | RGB `±2`：未镜像 `-45°` 右上斜向基准锥受光点 |
| `S2_P05_MirrorXOblique` | `(359, 244)` | `(+0.9875, -1.6125)` | `Gameplay` | `(0.8487, 1.19°)` | `(0.05000, 0.68266, 0.05000)` | **`(63, 215, 63, 255)`** | RGB `±2`：父 `scale=(-1,1,1)` 水平镜像子斜向锥对称点（与 `P04` 恒等） |
| `S2_P06_MirrorXWrongDir` | `(408, 244)` | `(+2.2125, -1.6125)` | `Gameplay` | `(0.8487, 91.19°)` | `(0.05000, 0.05000, 0.05000)` | **`(63, 63, 63, 255)`** | RGB `±2`：镜像子锥原右上方向（已翻转至左上，`θ > 50°` 锥外） |
| `S2_P07_MirrorYDownLit` | `(180, 132)` | `(-3.4875, +1.1875)` | `Gameplay` | `(0.8126, 0.88°)` | `(0.05000, 0.05000, 0.88944)` | **`(63, 63, 242, 255)`** | RGB `±2`：垂直镜像 `scale=(1,-1,1)` 光轴翻转朝 `-Y` 下方受光 |
| `S2_P08_MirrorYUpDark` | `(180, 76)` | `(-3.4875, +2.5875)` | `Gameplay` | `(0.5876, 178.78°)` | `(0.05000, 0.05000, 0.05000)` | **`(63, 63, 63, 255)`** | RGB `±2`：垂直镜像上方原 `+Y` 方向处于背面锥外，仅剩底光 |
| `S2_P09_LayerGameplayHit` | `(420, 80)` | `(+2.5125, +2.4875)` | `Gameplay` | `(1.0596, 17.15°)` | `(0.05000, 1.00000, 1.00000)` | **`(63, 255, 255, 255)`** | RGB `±2`：交界线下方 `0.3125` 单位命中 `Gameplay` 层满强受光 |
| `S2_P10_LayerBgIsolated` | `(420, 55)` | `(+2.5125, +3.1125)` | `Background` | `(1.0596, 17.15°)` | `(0.05000, 0.05000, 0.05000)` | **`(63, 63, 63, 255)`** | RGB `±2`：交界线上方对称点位于锥内但 `Background` 层被过滤保持底光 |
| `S2_P11_DegenZeroScaleY` | `(552, 240)` | `(+5.8125, -1.5125)` | `Gameplay` | 跳过（`len_y = 0`） | `(0.05000, 0.05000, 0.05000)` | **`(63, 63, 63, 255)`** | RGB `±2`：`scale=(1,0,1)` 强黄光触发 `ConeDirection` 跳过，零 `NaN`／零污染 |

---

#### 5.2.3 场景 3：`ConeShadowOcclusion.mscene.ron`（硬阴影遮挡、跨层阴影隔离与半透本影锥外防漏光）

左半场 `HardShadowCone` 对比同层 `GameplayOccluder`（完全遮挡 `S = 0.0`）与异层 `WrongLayerOccluder`（`Background` 阴影掩码不遮挡 `Gameplay` 层）；右半场 `SoftShadowCone`（外全角 `90.0°` 即半角 `45.0°`，`shadow_strength: 0.5`）经宽遮挡条 `HalfShadowOccluder` 产生直至 `57.53°` 的外推模板楔形，直接对拍锥内 `50%` 线性透射与 `45.0°..57.53°` 锥外模板覆盖区 `0` 漏光。

表 5-6 定义场景 3 的全部实体与组件参数。

| `stable_id` | 实体名称 | 变换 `(translation / rotation / scale)` | 挂载组件与关键参数 |
| :---: | --- | --- | --- |
| `1` | `MainCamera` | `(0.0, 0.0, 10.0)` / `(0, 0, 0, 1)` / `(1, 1, 1)` | `Orthographic`, `orthographic_size: 4.5`, `clear_color: (0, 0, 0, 1)` |
| `2` | `GameplayBoard` | `(0.0, 0.0, 0.0)` / `(0, 0, 0, 1)` / `(1, 1, 1)` | `SpriteRenderer`: `cone_white.png`, `Sliced`, `size: Some((16.0, 9.0))`, `sorting_layer: "Gameplay"`, `order_in_layer: 0`, `light_mode: Lit` |
| `3` | `GlobalAmbient` | `(0.0, 0.0, 0.0)` / `(0, 0, 0, 1)` / `(1, 1, 1)` | `Light2D`: `kind: Global`, `color: (1, 1, 1)`, `intensity: 0.05`, `Layers(["Gameplay"])` |
| `4` | `HardShadowCone` | `(-4.0, -3.2, 0.0)` / `(0, 0, 0, 1)` / `(1, 1, 1)` | `Light2D`: `Point`, `color: (1, 0, 0)`, `intensity: 0.95`, `Layers(["Gameplay"])`, `R_in: 1.5, R_out: 3.9`, `spot: (60.0, 100.0)`, `exp: 1.0`, **`shadows_enabled: true, shadow_strength: 1.0`** |
| `5` | `GameplayOccluder` | `(-4.8, -1.6, 0.0)` / `(0, 0, 0, 1)` / `(1, 1, 1)` | `SpriteRenderer` (`Sliced`, `size: Some((1.0, 0.4))`, `Gameplay`, `order_in_layer: 2`, `Lit`) + `ShadowCaster2D` (`Rect(size: (1.0, 0.4), offset: (0.0, 0.0))`, **`self_shadows: false`**, **`Layers(["Gameplay"])`**) |
| `6` | `WrongLayerOccluder` | `(-3.2, -1.6, 0.0)` / `(0, 0, 0, 1)` / `(1, 1, 1)` | `SpriteRenderer` (`Sliced`, `size: Some((1.0, 0.4))`, `Gameplay`, `order_in_layer: 2`, `Lit`) + `ShadowCaster2D` (`Rect(size: (1.0, 0.4), offset: (0.0, 0.0))`, `self_shadows: false`, **`Layers(["Background"])`**) |
| `7` | `SoftShadowCone` | `(4.0, -3.2, 0.0)` / `(0, 0, 0, 1)` / `(1, 1, 1)` | `Light2D`: `Point`, `color: (0, 1, 0)`, `intensity: 0.95`, `Layers(["Gameplay"])`, `R_in: 1.5, R_out: 3.9`, `spot: (60.0, 90.0)`, `exp: 1.0`, **`shadows_enabled: true, shadow_strength: 0.5`** |
| `8` | `HalfShadowOccluder` | `(5.2, -1.6, 0.0)` / `(0, 0, 0, 1)` / `(1, 1, 1)` | `SpriteRenderer` (`Sliced`, `size: Some((2.0, 0.4))`, `Gameplay`, `order_in_layer: 2`, `Lit`) + `ShadowCaster2D` (`Rect(size: (2.0, 0.4), offset: (0.0, 0.0))`, **`self_shadows: false`**, `Layers(["Gameplay"])`) |

表 5-7 列出场景 3 的 9 个确定性探针像素真值。

| 探针编号 | 像素 `(px, py)` | 片元中心 `(x_frag, y_frag)` | 距对应锥顶 `(d, θ)` | `(atten_rad, atten_ang, S)` | 线性总光强 `(R, G, B)` | 精确 `sRGB` `RGBA` 真值 | 验收容差与覆盖语义 |
| --- | :---: | :---: | :---: | :---: | :---: | :---: | --- |
| `S3_P01_HardCenterWing` | `(160, 228)` | `(-3.9875, -1.2125)` | `(1.9875, 0.36°)` | `(0.89297, 1.00000, 1.00)` | `(0.89832, 0.05000, 0.05000)` | **`(243, 63, 63, 255)`** | RGB `±2`：左锥中央走廊无遮挡受光翼 |
| `S3_P02_HardCasterSelf` | `(128, 244)` | `(-4.7875, -1.6125)` | `(1.7721, 26.38°)` | `(0.96435, 1.00000, 1.00)` | `(0.96614, 0.05000, 0.05000)` | **`(251, 63, 63, 255)`** | RGB `±2`：`GameplayOccluder` 自身表面（`self_shadows: false` 正常受光） |
| `S3_P03_HardFullUmbra` | `(108, 196)` | `(-5.2875, -0.4125)` | `(3.0705, 24.79°)` | `(0.27581, 1.00000, 0.00)` | `(0.05000, 0.05000, 0.05000)` | **`(63, 63, 63, 255)`** | RGB `±2`：`GameplayOccluder` 背面硬阴影完全本影区（`S = 0.0`） |
| `S3_P04_WrongLayerNoShad` | `(211, 196)` | `(-2.7125, -0.4125)` | `(3.0705, 24.79°)` | `(0.27581, 1.00000, 1.00)` | `(0.31202, 0.05000, 0.05000)` | **`(152, 63, 63, 255)`** | RGB `±2`：`WrongLayerOccluder`（`Background`）背面对称点不被遮挡 |
| `S3_P05_HardConeOutside` | `(80, 280)` | `(-5.9875, -2.5125)` | `(2.1030, 70.92°)` | `(0.84232, 0.00000, 1.00)` | `(0.05000, 0.05000, 0.05000)` | **`(63, 63, 63, 255)`** | RGB `±2`：左锥外侧区（`θ > 50°` 仅剩底光） |
| `S3_P06_SoftLitWing` | `(440, 204)` | `(+3.0125, -0.6125)` | `(2.7695, 20.89°)` | `(0.45659, 1.00000, 1.00)` | `(0.05000, 0.48376, 0.05000)` | **`(63, 185, 63, 255)`** | RGB `±2`：右锥左翼未遮挡基准点（点光贡献 `0.43376`） |
| `S3_P07_SoftCasterSelf` | `(512, 244)` | `(+4.8125, -1.6125)` | `(1.7833, 27.10°)` | `(0.96148, 1.00000, 1.00)` | `(0.05000, 0.96340, 0.05000)` | **`(63, 251, 63, 255)`** | RGB `±2`：`HalfShadowOccluder` 遮挡块自身表面正面受光 |
| `S3_P08_SoftHalfUmbra` | `(519, 204)` | `(+4.9875, -0.6125)` | `(2.7695, 20.89°)` | `(0.45659, 1.00000, 0.50)` | `(0.05000, 0.26688, 0.05000)` | **`(63, 141, 63, 255)`** | RGB `±2`：右锥右翼镜像点半遮蔽本影区（点光贡献 `0.21688 = 50% × P06`） |
| `S3_P09_SoftStencilOut` | `(576, 224)` | `(+6.4125, -1.1125)` | `(3.1903, 49.13°)` | `(0.21063, 0.00000, 0.50)` | `(0.05000, 0.05000, 0.05000)` | **`(63, 63, 63, 255)`** | RGB `±2`：**处于阴影外推模板内（`49.13° < 57.53°`）且处于外锥外（`> 45°`），严格 `0` 漏光** |

---

### 5.3 分包单元测试矩阵与双端无头零残留验证规程

#### 5.3.1 分包单元测试与回归矩阵

| 目标包／脚本 | 测试模块路径 | 必测用例与定量断言 | 执行命令 |
| --- | --- | --- | --- |
| `me-render` | `crates/me-render/src/lighting_2d/tests.rs`<br/>`crates/me-render/src/extract_lighting_2d.rs`<br/>`crates/me-render/src/lighting_frame_2d/tests.rs` | 1. `Light2D::default()` 内外聚光全角为 `(360.0, 360.0)`；`validate()` 拦截 `inner > outer`、越界与 `NaN/±Inf` 返回 `Err(Light2DIssue::SpotAngles)`；<br/>2. 旋转、非均匀缩放与父子镜像的 `spot_dir_angles` 与表 3-1 误差 `< 1e-6`；<br/>3. 锥形光在 `scale = (1, 0, 1)` 或 `rot_x = 90°` 下返回 `Err(LightingIssue::ConeDirection)`，而全圆 `(360.0, 360.0)` 保持兼容提取；闭合零锥 `(0.0, 0.0)` 计入 `active_lights` 但 `Slice2D.points` 为空。 | `cargo test --offline -p me-render lighting_2d extract_lighting_2d lighting_frame_2d` |
| `me-scene` | `crates/me-scene/src/lighting_2d_tests.rs` | 1. 旧版省略角度字段 RON 加载补齐 `(360.0, 360.0)`，重存省略默认字段零 diff；<br/>2. 锥光 RON 与新版 `MSCENE{N+1}` 往返逐字段一致，`v12..v{N}` 历史二进制无损升级；<br/>3. `SceneOp::UpdateLight2D` 耦合修改支持单步 `undo / redo`。 | `cargo test --offline -p me-scene lighting_2d` |
| `me-gpu` | `crates/me-gpu/src/lightmap_2d/tests.rs` | 1. `size_of::<PointInstance>() == 52`；<br/>2. 离屏渲染验证锥顶 `d == 0` 无 `NaN`、硬边 `inner == outer` 无除零、半透明阴影在锥外模板覆盖区输出精确 `0.0`、全圆 `(360°, 360°)` 与旧版点光 `0 ULP` 等价。 | `cargo test --offline -p me-gpu lightmap_2d` |
| `me-editor` | `crates/me-editor/src/lighting_2d_tests.rs`<br/>`crates/me-editor/src/headless_light_2d_cone.rs` | 1. 四处入口创建 `Spot Light 2D` 默认 `(30.0, 60.0)`，全圆 `Point Light 2D` 保持 `8` 手柄零退化；<br/>2. 双滑条双向夹取、释放合并单笔事务、`Esc` 取消、`200 px` 窄栏无越界、`Play -> 热改 -> Stop` 100% 恢复。 | `cargo test --offline -p me-editor lighting_2d` |
| 静态门禁与旧夹具回归 | `scripts/check-arch.py`<br/>`scripts/check-frost-asset-meta.py`<br/>`scripts/verify-lighting-2d.py` | 1. 全部 6 项架构红线退出码 `0`；<br/>2. `npm run check:asset-meta` 零缺失零报错；<br/>3. `assets/lighting-2d-mvp/` 全套既有场景 `0 LSB` 零回归。 | `python scripts/check-arch.py`<br/>`npm run check:asset-meta`<br/>`python scripts/verify-lighting-2d.py` |

#### 5.3.2 双端无头像素等价门禁与 PowerShell 零残留自清理脚本

1. **Editor 无头命令**：`me-editor --nographics --verify-light-2d-cone <SANDBOX_EDITOR_DIR>`（复制只读夹具至沙盒，依次以 `640 × 360` 捕获 3 张场景 PNG 并验证图集烘焙绑定、Inspector 联动、扇区 Gizmo、`Undo/Redo` 与 `Play/Stop`）。
2. **Player 无头命令**：`me-player --project <SANDBOX_EDITOR_DIR>/project --scene assets/light-2d-cone/scenes/<SceneName>.mscene.ron --width 640 --height 360 --frames 0 --nographics --out <SANDBOX_PLAYER_SCENE_DIR>`。
3. **三重定量门禁**：① 全部 31 个探针满足 `Alpha == 255` 且 RGB 每通道 `|got - truth| <= 2`；② Editor 与 Player 全幅 `640 × 360` 逐像素对比满足 **`MAE_RGB <= 0.50`**、**`MaxChannelDiff <= 2`**、**`MaxAlphaDiff == 0`**；③ 验证前后源资产与 `docs/` 零污染，临时沙盒在 `finally` 中 100% 清理。

```powershell
Set-StrictMode -Version Latest
$ErrorActionPreference = "Stop"

$RepoRoot = (Resolve-Path "G:\work\github\MEgine").Path
$RunId = [Guid]::NewGuid().ToString("N").Substring(0, 12)
$SandboxRoot = Join-Path $RepoRoot "tmp\docs-artifacts\testing-batches\light-2d-cone\run-$RunId"
$EditorOut   = Join-Path $SandboxRoot "editor"
$PlayerOut   = Join-Path $SandboxRoot "player"
$SpawnedPids = [System.Collections.Generic.List[int]]::new()

function Invoke-BoundedHeadless {
    param(
        [Parameter(Mandatory = $true)][string]$ExePath,
        [Parameter(Mandatory = $true)][string[]]$Arguments,
        [Parameter(Mandatory = $true)][string]$LogPath,
        [int]$TimeoutSeconds = 120
    )
    $psi = [System.Diagnostics.ProcessStartInfo]::new()
    $psi.FileName = $ExePath
    foreach ($arg in $Arguments) { [void]$psi.ArgumentList.Add($arg) }
    $psi.WorkingDirectory = $RepoRoot
    $psi.UseShellExecute = $false
    $psi.RedirectStandardOutput = $true
    $psi.RedirectStandardError = $true
    $psi.Environment["RUST_LOG"] = "warn,me_gpu::device=info"

    $proc = [System.Diagnostics.Process]::Start($psi)
    [void]$SpawnedPids.Add($proc.Id)
    $stdoutTask = $proc.StandardOutput.ReadToEndAsync()
    $stderrTask = $proc.StandardError.ReadToEndAsync()

    if (-not $proc.WaitForExit($TimeoutSeconds * 1000)) {
        try { Stop-Process -Id $proc.Id -Force -ErrorAction SilentlyContinue } catch {}
        throw "Headless process timed out after ${TimeoutSeconds}s: $ExePath $($Arguments -join ' ')"
    }
    $combined = $stdoutTask.GetAwaiter().GetResult() + "`n" + $stderrTask.GetAwaiter().GetResult()
    [System.IO.File]::WriteAllText($LogPath, $combined, [System.Text.Encoding]::UTF8)
    if ($proc.ExitCode -ne 0) {
        throw "Headless process exited with code $($proc.ExitCode). Log: $LogPath`n$combined"
    }
}

try {
    New-Item -ItemType Directory -Force -Path $EditorOut, $PlayerOut | Out-Null

    $EditorExe = Join-Path $RepoRoot "target\release\me-editor.exe"
    $PlayerExe = Join-Path $RepoRoot "target\release\me-player.exe"
    if (-not (Test-Path $EditorExe) -or -not (Test-Path $PlayerExe)) {
        cargo build --offline --release -p me-editor -p me-player
    }

    Invoke-BoundedHeadless -ExePath $EditorExe -LogPath (Join-Path $SandboxRoot "editor.log") -Arguments @(
        "--nographics",
        "--verify-light-2d-cone",
        $EditorOut
    )

    $Scenes = @(
        "ConeFalloffAndLegacyPoint",
        "TransformMirrorAndLayers",
        "ConeShadowOcclusion"
    )
    $SandboxProject = Join-Path $EditorOut "project"
    foreach ($scene in $Scenes) {
        $sceneDir = Join-Path $PlayerOut $scene
        New-Item -ItemType Directory -Force -Path $sceneDir | Out-Null
        Invoke-BoundedHeadless -ExePath $PlayerExe -LogPath (Join-Path $SandboxRoot "player-$scene.log") -Arguments @(
            "--project", $SandboxProject,
            "--scene", "assets/light-2d-cone/scenes/$scene.mscene.ron",
            "--width", "640",
            "--height", "360",
            "--frames", "0",
            "--nographics",
            "--out", $sceneDir
        )
    }

    $env:CONE_EDITOR_OUT = $EditorOut
    $env:CONE_PLAYER_OUT = $PlayerOut
    python -c @"
import os, pathlib
import numpy as np
from PIL import Image

editor_out = pathlib.Path(os.environ['CONE_EDITOR_OUT'])
player_out = pathlib.Path(os.environ['CONE_PLAYER_OUT'])

TRUTH = {
    'ConeFalloffAndLegacyPoint': [
        ((160, 236), (63, 255, 63, 255)),
        ((160, 160), (63, 193, 63, 255)),
        ((184, 235), (63, 192, 63, 255)),
        ((224, 195), (63, 157, 63, 255)),
        ((240, 260), (63, 63, 63, 255)),
        ((312,  48), (236, 63, 63, 255)),
        ((360,  68), (63, 63, 63, 255)),
        ((480, 119), (63, 63, 221, 255)),
        ((480, 240), (63, 63, 221, 255)),
        ((540, 179), (63, 63, 221, 255)),
        ((419, 179), (63, 63, 221, 255)),
    ],
    'TransformMirrorAndLayers': [
        (( 88, 220), (63, 63, 63, 255)),
        ((112, 260), (255, 63, 63, 255)),
        ((136, 224), (163, 63, 63, 255)),
        ((280, 244), (63, 215, 63, 255)),
        ((359, 244), (63, 215, 63, 255)),
        ((408, 244), (63, 63, 63, 255)),
        ((180, 132), (63, 63, 242, 255)),
        ((180,  76), (63, 63, 63, 255)),
        ((420,  80), (63, 255, 255, 255)),
        ((420,  55), (63, 63, 63, 255)),
        ((552, 240), (63, 63, 63, 255)),
    ],
    'ConeShadowOcclusion': [
        ((160, 228), (243, 63, 63, 255)),
        ((128, 244), (251, 63, 63, 255)),
        ((108, 196), (63, 63, 63, 255)),
        ((211, 196), (152, 63, 63, 255)),
        (( 80, 280), (63, 63, 63, 255)),
        ((440, 204), (63, 185, 63, 255)),
        ((512, 244), (63, 251, 63, 255)),
        ((519, 204), (63, 141, 63, 255)),
        ((576, 224), (63, 63, 63, 255)),
    ],
}

for scene, probes in TRUTH.items():
    ed_img = np.asarray(Image.open(editor_out / f'{scene}.png').convert('RGBA'), dtype=np.int16)
    pl_img = np.asarray(Image.open(player_out / scene / 'player.png').convert('RGBA'), dtype=np.int16)
    assert ed_img.shape == (360, 640, 4) and pl_img.shape == (360, 640, 4), f'{scene}: unexpected shape'

    for label, arr in (('Editor', ed_img), ('Player', pl_img)):
        for (px, py), want in probes:
            got = tuple(int(v) for v in arr[py, px])
            assert got[3] == 255, f'{scene} [{label}] ({px},{py}) alpha={got[3]} != 255'
            assert all(abs(got[i] - want[i]) <= 2 for i in range(3)), (
                f'{scene} [{label}] ({px},{py}) got={got} want={want}'
            )

    diff_rgb = np.abs(ed_img[:, :, :3] - pl_img[:, :, :3])
    diff_a = int(np.max(np.abs(ed_img[:, :, 3] - pl_img[:, :, 3])))
    mae_rgb = float(np.mean(diff_rgb))
    max_diff = int(np.max(diff_rgb))
    print(f'{scene}: MAE_RGB={mae_rgb:.4f}, MaxChannelDiff={max_diff}, MaxAlphaDiff={diff_a}')
    assert mae_rgb <= 0.50, f'{scene}: MAE_RGB {mae_rgb:.4f} > 0.50'
    assert max_diff <= 2, f'{scene}: MaxChannelDiff {max_diff} > 2'
    assert diff_a == 0, f'{scene}: MaxAlphaDiff {diff_a} != 0'
"@
    if ($LASTEXITCODE -ne 0) {
        throw "Python pixel truth / dual-endpoint equivalence check failed."
    }
}
finally {
    foreach ($procId in $SpawnedPids) {
        try {
            $live = Get-Process -Id $procId -ErrorAction SilentlyContinue
            if ($null -ne $live) {
                Stop-Process -Id $procId -Force -ErrorAction SilentlyContinue
            }
        } catch {}
    }
    Remove-Item Env:\CONE_EDITOR_OUT -ErrorAction SilentlyContinue
    Remove-Item Env:\CONE_PLAYER_OUT -ErrorAction SilentlyContinue

    if (Test-Path $SandboxRoot) {
        Remove-Item -LiteralPath $SandboxRoot -Recurse -Force -ErrorAction SilentlyContinue
    }
    $ParentBatchDir = Split-Path -Parent $SandboxRoot
    if ((Test-Path $ParentBatchDir) -and @(Get-ChildItem -LiteralPath $ParentBatchDir -Force).Count -eq 0) {
        Remove-Item -LiteralPath $ParentBatchDir -Force -ErrorAction SilentlyContinue
    }
}
```
