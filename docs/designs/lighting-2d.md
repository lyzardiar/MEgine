# Light2D 与 ShadowCaster2D 首版设计规格

任务 `task_ad7d7b14`，对应路线图 Phase 2D（2D 光照与硬阴影首版）。本文档在核对现有 Sprite 图集、保序 Quad 管线、像素完美相机、Tilemap／粒子规格及 3D 光照入口的基础上，定义全局光（`GlobalLight2D`）、点光（`PointLight2D`）与 2D 硬阴影（`ShadowCaster2D`）的组件数据、排序层过滤、默认受光语义、图集与 Tilemap 接入、渲染合成顺序、场景版本兼容及双端无窗口验收标准。

关联文档：[能力路线图](unity-capability-roadmap.md) · [首个 Canvas 2D MVP](canvas-2d-mvp.md) · [Sprite 图集与像素相机](sprite-atlas-pixel-perfect.md) · [Tilemap 网格与分块渲染](tilemap-grid-and-rendering.md) · [2D 粒子规格](particles-2d.md) · [Canvas 多模式合成](canvas-render-modes-and-input.md) · [Frame Debugger 规格](frame-debugger.md)

---

## 1. 现状盘点、设计边界与模块落位

### 1.1 现有实现基线核查

| 子系统 | 现有源码入口 | 核实结论与接入约束 |
| --- | --- | --- |
| 保序 2D 绘制流 | `crates/me-gpu/src/ordered_quad.{rs,wgsl}` | `OrderedQuad`（128B，9 组顶点属性）按提交顺序绘制 `Solid(0)`、`SPRITE(1)`、`GLYPH(2)`、`MISSING_SPRITE(3)`；片元在线性色空间计算 `in.color * texel`，仅在相邻 `BindlessTextureTable` 页切换时拆批。`me-gpu` 严禁依赖 `me-ecs` 或 `serde_json`。 |
| 世界 Sprite 排序与图集采样 | `crates/me-render/src/{sprite_pass,sprite_assets}.rs` | 世界 Sprite 按 `(sorting_layer_rank, order_in_layer, round(z*10000), hierarchy_order)` 升序排列；内置 5 层为 `Background(-100)`、`Default(0)`、`Gameplay(100)`、`Foreground(200)`、`Overlay2D(300)`。`SpriteAssets::resolve` 统一处理独立纹理与 `SpriteAtlas` 页的 `uv_clamp`／`NEAREST_TEXEL` 采样与缺页源图回退。 |
| 帧合成与像素完美相机 | `crates/me-render/src/{frame_2d,pixel_perfect}.rs` | `SceneRenderer::render_frame` 由 Editor、Player 与离屏抓图共用：非纯正交场景先跑 3D URP，随后将世界 2D 绘制到 `PixelPerfectRenderer::reference_target`（启用像素相机时，尺寸 `Rw×Rh`）或 `target.color`，整数 `Nearest` 放大并留黑边后，再叠加屏幕空间 `CanvasOverlay`。 |
| 3D 光照与编辑器面板 | `crates/me-render/src/extract.rs`、`crates/me-editor/src/{lighting_panel,context_menus}.rs` | `DirectionalLight` 与 `PointLight` 仅供 3D URP PBR 通道消费；`GameObject > Light ▸` 与 `Lighting` 面板当前仅暴露 3D 光源，2D 光源须独立命名与分栏，严禁与 3D PBR 光源混用。 |
| 场景存档与撤销事务 | `crates/me-scene/src/{format,transaction}.rs` | 当前主干为 `SCENE_SCHEMA_VERSION = 4`（`MSCENE04`），支持 `.mscene.ron` 缺省字段前向读取与冻结版 `rkyv` 二进制升级解码；`TransactionLog` 负责 `dry_run` 校验与原子撤销重做。 |

### 1.2 首版范围与非目标

- **首版交付（In Scope）**：
  1. `Light2D` 组件（覆盖 `Global` 全局环境光与 `Point` 全向径向衰减点光）及按 `SortingLayer` 的目标层掩码过滤。
  2. `ShadowCaster2D` 组件（支持 `Rect`、`SpriteBounds`、`Polygon` 与 `TilemapSolidCells` 轮廓、`self_shadows` 开关及目标排序层掩码）与确定性 2D 硬阴影遮挡。
  3. 世界 2D 渲染器（`SpriteRenderer`、`Tilemap`、`ParticleSystem2D`）的 `LightMode2D`（`Lit`／`Unlit`）受光规则，以及**零激活 2D 光源场景直通原画**兼容保证。
  4. 与 `SpriteAtlas`（含 `Simple`／`Sliced`／`Tiled` 及透明像素隔离）、`PixelPerfectCamera2D` 参考分辨率对齐、多模式 `Canvas` 及 3D URP 的确定性合成顺序。
  5. 场景序列化演进、`TransactionLog` 撤销重做、Editor 菜单／Inspector／Scene 2D Gizmo／Play-Stop 恢复，以及双端无窗口验收夹具。
- **非目标（Out of Scope，留待后续阶段）**：
  - 半影软阴影（Penumbra Soft Shadows）、2D 聚光扇区角／自由多边形面光源（`Spot`／`Freeform`）、法线贴图受光（Normal-Mapped 2D Lit）、体积雾光束（Volumetric 2D Shafts）及烘焙静态 2D Lightmap。

### 1.3 模块职责划分（遵守 `scripts/check-arch.py`）

| Crate | 新增／扩展职责（单文件严格 `< 600` 行） |
| --- | --- |
| `me-base` | 零 ECS 依赖的 2D 多边形朝向归一化、简单多边形校验、耳切三角剖分与点光硬阴影轮廓挤出纯数学函数（`shadow_2d.rs`）。 |
| `me-gpu` | `LightMap2DRenderer`（管理 `Rgba16Float` `D2Array` 光照累积纹理、`Depth24PlusStencil8` 阴影模板附件、阴影写入与点光累加管线），并在 `OrderedQuadRenderer` 绑定光照数组纹理（零激活时绑定内置 `1×1×1` 纯白回退视图，保持 `OrderedQuad` 128B 布局不变）。 |
| `me-render` | 定义 `Light2D`、`ShadowCaster2D`、`LightMode2D`、`SortingLayerMask2D`；提取激活光源与阴影体，按排序层签名生成光照切片，接入 `SceneRenderer::render_frame` 与 `Frame Debugger` 阶段标记。 |
| `me-scene` | `EntityRecord` 新增 `light_2d`、`shadow_caster_2d` 及渲染器 `light_mode` 持久化、旧版本迁移与 `TransactionLog` 编辑操作。 |
| `me-editor` / `me-player` | Editor 接入创建菜单、Inspector、`Lighting` 面板 2D 分组、Scene 2D 半径与阴影框 Gizmo、Scene 视口光照预览开关、Play/Stop 备份恢复及 `--verify-lighting-2d`；Player 共用 `render_frame` 离屏抓图验证。 |

---

## 2. 组件数据模型、默认值与异常边界

### 2.1 排序层掩码与渲染器受光模式

引擎内置 5 个规范排序层，按升序映射为固定 5 位掩码：

| 排序层名称 | `sorting_layer_rank` | 掩码位（`u8`） |
| --- | --- | --- |
| `"Background"` | `-100` | `1 << 0`（`0b00001`） |
| `"Default"` | `0` | `1 << 1`（`0b00010`） |
| `"Gameplay"` | `100` | `1 << 2`（`0b00100`） |
| `"Foreground"` | `200` | `1 << 3`（`0b01000`） |
| `"Overlay2D"` | `300` | `1 << 4`（`0b10000`） |

- **`SortingLayerMask2D`** 序列化枚举：
  - `All`（默认值）：求值为 `0b1_1111`（覆盖全部 5 个排序层）。
  - `Layers(Vec<String>)`：对列表内合法排序层按位或；写出 RON 时按上表固定顺序去重规范化。`Layers([])` 求值为 `0`（不命中任何层）。
  - **未知排序层名称隔离规则**：
    - **渲染器端**（`SpriteRenderer.sorting_layer`、`Tilemap.sorting_layer`、`ParticleSystem2D.sorting_layer`）沿用现有规则：未知层名记录一次去重告警并回退至 `"Default"`（位 `1 << 1`）。
    - **光源与阴影过滤端**（`Layers([...])`）：未知层名记录一次去重告警并记为 `0` 位，**严禁回退为 `"Default"`**，防止拼写错误意外照亮或遮挡默认层。

- **渲染器受光模式（`LightMode2D`）与旧场景零退化契约**：

| 渲染对象 | 字段与默认值 | 受光行为规则 |
| --- | --- | --- |
| `SpriteRenderer` | `light_mode: LightMode2D::Lit` | 当场景存在至少 1 个激活且配置合法的 `Light2D` 时，按所属 `sorting_layer` 采样对应 2D 光照层；显式设为 `Unlit` 时始终保持 `1.0` 原色输出。 |
| `Tilemap` | `light_mode: LightMode2D::Lit` | 整张 Tilemap 共用所属 `sorting_layer` 的光照切片；设为 `Unlit` 时整层不受 2D 光照影响。 |
| `ParticleSystem2D` | `light_mode: LightMode2D::Unlit` | 默认自发光不受暗环境压暗（保证火焰、火花及旧粒子夹具表现一致）；显式设为 `Lit` 时（如烟尘）在片元阶段乘算对应排序层的 `light_rgb`。 |
| `UiCanvas`（全部三种模式） | 固定 `Unlit`（无开关） | `WorldSpace`、`ScreenSpaceCamera` 与 `ScreenSpaceOverlay` 的 `UiImage`、`UiText`、`UiButton` **永不采样 `LightMap2D`**，HUD 在全黑 2D 场景下始终保持标准 UI 颜色。 |
| 缺失资产洋红占位图元 | 固定 `Unlit` | `OrderedQuad::MISSING_SPRITE` 及缺失 Tile 洋红块在 Editor 中强制绕过 2D 光照乘算，防止全黑环境下掩盖断链资产诊断。 |

> [!IMPORTANT]
> **零激活光源直通规则（Zero-Light Passthrough）**：令 `active_lights_2d` 为当前帧满足 `hierarchy.is_active(entity) && light.enabled && light.is_valid()` 的 `Light2D` 集合。当 **`active_lights_2d.is_empty()`** 时（涵盖全部既有未挂 `Light2D` 的旧场景，以及将场景中全部 `Light2D.enabled` 关闭的情形），渲染器**完全跳过 `LightMap2D` 分配与渲染 Pass**，所有 `Lit` 与 `Unlit` 图元等效乘 `[1.0, 1.0, 1.0]` 原样输出。一旦 **`!active_lights_2d.is_empty()`**，2D 光照管线激活：未被任何激活光源命中的排序层累积光强为线性 `[0.0, 0.0, 0.0]`（纯黑）。

### 2.2 `Light2D` 组件字段、默认值与校验规则

`Light2D` 挂载于含 `LocalTransform`、`WorldTransform` 的场景实体（单个实体最多挂载 1 个 `Light2D`）。

| 字段 | 类型 | 默认值 | 有效域与异常行为 |
| --- | --- | --- | --- |
| `enabled` | `bool` | `true` | 与 `SceneHierarchy::is_active(entity)` 共同控制该光源是否参与当帧提取。 |
| `kind` | `Light2DKind` | `Point`（菜单按入口预设） | `Global` 或 `Point`。 |
| `color` | `[f32; 3]` | `[1.0, 1.0, 1.0]` | 作者 sRGB 颜色，每通道有限且位于 `[0.0, 1.0]`；提交 GPU 前经 `srgb_to_linear` 转为线性 RGB。非有限值标记该光源配置非法并停用告警。 |
| `intensity` | `f32` | `1.0` | 有限且位于 `[0.0, 64.0]`。`0.0` 时该光源仍计入激活集合（用于全黑底光场景），但辐射贡献为 `[0, 0, 0]`。`< 0.0` 或 `> 64.0` 在 Inspector 夹取，手写非法 RON 停用该光源并输出实体诊断。 |
| `target_sorting_layers` | `SortingLayerMask2D` | `All` | 解析后掩码若为 `0`（如 `Layers([])`），光源保留在激活集合内但不向任何排序层写入光强。 |
| `inner_radius` | `f32` | `0.5`（仅 `Point` 使用） | 局部空间满强核心半径，有限且 `0.0 <= inner_radius <= outer_radius`。手写 `inner_radius > outer_radius` 视为非法配置停用并告警。 |
| `outer_radius` | `f32` | `5.0`（仅 `Point` 使用） | 局部空间截止外半径，有限且位于 `[0.0, 1024.0]`。世界空间按 `scale_xy = max(\|world_axis_x.xy\|, \|world_axis_y.xy\|)` 缩放；若缩放后 `outer_radius_world <= 1e-5` 或 `WorldTransform` 非有限，本帧不提交点光 Quad。 |
| `falloff_exponent` | `f32` | `1.0`（仅 `Point` 使用） | 径向衰减指数，有限且位于 `[0.1, 16.0]`。 |
| `shadows_enabled` | `bool` | `true`（仅 `Point` 使用） | 控制该点光是否采集 `ShadowCaster2D` 生成硬阴影。`Global` 忽略该字段。 |
| `shadow_strength` | `f32` | `1.0`（仅 `Point` 使用） | 阴影遮蔽强度，有限且位于 `[0.0, 1.0]`：`1.0` 表示阴影本影区完全阻断该点光，`0.0` 等效于无阴影，中间值保留 `(1.0 - shadow_strength)` 比例的点光透过量。 |

**点光径向衰减公式**（世界 XY 平面点 $P = (p_x, p_y)$，点光中心 $L = \text{world\_transform.w\_axis.xy}$，忽略世界 $Z$ 偏移）：
- 设世界内外半径 $R_{\text{in}} = \text{inner\_radius} \cdot \text{scale\_xy}$，$R_{\text{out}} = \text{outer\_radius} \cdot \text{scale\_xy}$，距离 $d = \|P - L\|_2$。
- 当 $d \ge R_{\text{out}}$ 时，$\text{atten}(d) = 0$；当 $d \le R_{\text{in}}$ 时，$\text{atten}(d) = 1$。
- 当 $R_{\text{in}} < d < R_{\text{out}}$ 时，令 $u = \frac{d - R_{\text{in}}}{R_{\text{out}} - R_{\text{in}}} \in (0, 1)$，平滑窗口 $w = 1 - u^2(3 - 2u)$，则：
  $$\text{atten}(d) = w^{\text{falloff\_exponent}}, \quad L_{\text{point}}(P) = \text{srgb\_to\_linear}(\text{color}) \cdot \text{intensity} \cdot \text{atten}(d)$$

### 2.3 `ShadowCaster2D` 组件字段、几何规则与异常边界

`ShadowCaster2D` 挂载于场景实体，用于阻断命中同一排序层的 `PointLight2D` 光线。

| 字段 | 类型 | 默认值 | 规则与异常行为 |
| --- | --- | --- | --- |
| `enabled` | `bool` | `true` | 与实体及祖先激活状态共同生效。 |
| `shape` | `ShadowShape2D` | `Rect { size: [1.0, 1.0], offset: [0.0, 0.0] }` | 支持 4 种局部轮廓来源（见下表）。 |
| `self_shadows` | `bool` | `false` | `false` 时遮挡体自身内部不受自身阴影遮蔽（墙面／箱体正面保持受光，仅背面外侧处于硬阴影）；`true` 时遮挡体内部连同背面投射区一并进入阴影本影。 |
| `target_sorting_layers` | `SortingLayerMask2D` | `All` | 仅在同时被光源 `target_sorting_layers` 与本字段包含的排序层上投射该遮挡体的阴影。 |

**`ShadowShape2D` 四种局部轮廓定义与退化防护**：

1. `Rect { size: [f32; 2], offset: [f32; 2] }`：`size` 每轴有限且位于 `(1e-4, 4096.0]`，生成局部轴对齐矩形 `[offset - size*0.5, offset + size*0.5]`。零／负尺寸或非有限值停用该阴影体并去重告警。
2. `SpriteBounds`：读取同一实体上已启用 `SpriteRenderer` 的当前有效局部几何矩形（含 `Pivot` 与 `Simple`／`Sliced`／`Tiled` 尺寸）。若同实体无启用的 `SpriteRenderer`、Sprite 引用失效（`missing_texture`）或面积为 `0`，跳过阴影生成并输出去重提示，不阻塞渲染。
3. `Polygon { vertices: Vec<[f32; 2]> }`：局部 XY 闭合简单多边形，顶点数 `3..=64`，所有坐标有限。CPU 校验并规范化：
   - 相邻距离 `<= 1e-5` 的重复点先合并；合并后不足 3 点、有向面积绝对值 `<= 1e-6` 或边存在自相交时，判定为退化／自交多边形，停用该 `ShadowCaster2D` 并报告实体与首条非法边索引。
   - 合法多边形经实体 `WorldTransform` 变换到世界 XY 平面（若变换矩阵倾离 XY 平面、不可逆或世界面积 `<= 1e-6` 则本帧跳过），若镜像缩放导致顺时针绕序（有向面积 `< 0`），自动反转顶点序列以统一为世界 **逆时针（CCW）** 绕序，并用确定性耳切法缓存内部三角形索引。
4. `TilemapSolidCells`：仅在挂有 `Tilemap` 的实体上有效（否则告警并跳过）。复用 [Tilemap 规格](tilemap-grid-and-rendering.md#5-后续接入与实现依赖) 第 5 节的 `SolidCell` 占用格合并边界规则：剔除相邻实心格（含跨 `16×16` 块接缝）的共享内边，提取无内部缝隙的闭合世界 CCW 多边形环并按块 `revision` 缓存，杜绝实心墙体内部格线漏光。

---

## 3. 图集采样、Tilemap 接入与完整帧渲染合成顺序

### 3.1 硬阴影几何挤出与光照层累积算法

1. **排序层光照等价类压缩（`1..=5` 切片）**：
   - 在 `RenderExtract` 之后，仅针对当前帧实际存在 `Lit` 可见图元（Sprite、Tilemap 或 `Lit` 粒子）的排序层，计算每层的光照签名 `(global_linear_rgb_bits, active_point_light_ids, active_shadow_caster_ids)`。
   - 具有完全相同签名的排序层复用同一个 `LightMap2D` 数组切片（例如全场景光源与阴影体均取默认 `target_sorting_layers = All` 时，全部 5 个排序层合并为 **唯一 1 张切片**；至多不超过 5 张切片）。
2. **单切片 `Rgba16Float` 累积与 `Depth24PlusStencil8` 硬阴影**：
   - 每个切片 `s` 执行 1 次 `RenderPass`（调试标签 `"lightmap_2d"`），颜色附件绑定 `lightmap_array` 第 `s` 层（`LoadOp::Clear` 直接设为该层所有激活 `GlobalLight2D` 的线性辐射之和 $\sum L_{\text{global}}$，省去全屏 Quad 绘制；颜色混合为硬件线性加法 `One + One`），深度模板附件绑定复用的单张 `Depth24PlusStencil8`（`Stencil LoadOp::Clear(0)`）。
   - 对命中该层的每个激活 `PointLight2D`（按层级先序确定性遍历）：
     - 计算点光世界包围盒 $[L_x - R_{\text{out}}, L_y - R_{\text{out}}] \times [L_x + R_{\text{out}}, L_y + R_{\text{out}}]$ 投影到当前光照目标像素空间的裁剪框（Scissor），完全落在视口外则整光剔除。
     - 收集命中该层且世界 AABB 与圆 $\|P - L\| < R_{\text{out}}$ 相交的激活 `ShadowCaster2D`：
       - **无有效遮挡体或 `!shadows_enabled || shadow_strength == 0.0`**：直接绘制 1 个世界点光包围盒 Quad，片元计算径向衰减并累加至 `Rgba16Float`。
       - **存在有效遮挡体**：递增 8 位模板参考值 `stencil_ref`（`1..=255`；若单层超过 255 盏带阴影点光，结束当前 Pass 并以 `Color LoadOp::Load` + `Stencil LoadOp::Clear(0)` 续接新 Pass）。
         - 对每个遮挡体的世界 CCW 闭合环 $P = (v_0, \dots, v_{m-1})$，遍历每条有向边 $e_i = (A, B)$ 及其外法线 $n_i = (B_y - A_y, -(B_x - A_x))$：
           - 当边背向点光（$n_i \cdot (A - L) > 10^{-6}$ 且 $\|A - L\| > 10^{-5}, \|B - L\| > 10^{-5}$）时，沿射线方向外推距离 $E = 2.5 R_{\text{out}} + \text{diag}(P)$ 生成挤出四边形 $(A, B, B', A')$（2 个三角形）。
           - 若 `self_shadows == true`，同时提交多边形 $P$ 自身的内部耳切三角形；若 `self_shadows == false`，不提交 $P$ 内部三角形（因此遮挡体自身表面保持受光，同时绝不擦除上游其他遮挡体已投射在其表面的阴影；点光位于闭合房间框内部且 `self_shadows == false` 时，房内受光、四壁外侧处于阴影；点光埋入 `self_shadows == true` 实心体内时全向被遮蔽）。
         - 使用 `ColorWrites::empty()` + `StencilOperation::Replace(stencil_ref)` 一次批量写入该点光的全部阴影三角面（启用点光 Scissor）。
         - 随后开启 `StencilCompare::NotEqual(stencil_ref)` 绘制点光衰减 Quad；当 `0.0 < shadow_strength < 1.0` 时，紧接以 `StencilCompare::Equal(stencil_ref)` 追加 1 次乘以 `(1.0 - shadow_strength)` 的半遮蔽点光 Quad。

### 3.2 Sprite 图集、九宫／平铺与 Tilemap 受光采样契约

- **`OrderedQuad` 零扩容受光扩展**：
  - 保持 `OrderedQuad` 结构体 128 字节与 9 路顶点属性完全不变：利用 `kind_texture_filter[2]` 高位编码 `(light_enabled << 8) | (light_slice << 16)`，低 8 位保留原 `filter_mode`（`0 = Linear`、`1 = Nearest`、`2 = NEAREST_TEXEL`）。
- **片元着色器线性乘光与 Alpha 严格隔离**：
  - 在 `ordered_quad.wgsl` 中，先按既有规则完成独立纹理或 `SpriteAtlas` 页采样（完整保留 `uv_clamp` 纹素中心钳制、`NEAREST_TEXEL` 源局部整数坐标寻址、`Simple`／`Sliced`／`Tiled` 尾块裁剪及顶点乘色 `in.color`），得到线性空间直通 Alpha 颜色 `albedo_tinted: vec4<f32>`。
  - 当 `light_enabled == 1u` 且 `in.kind != 3u`（非洋红缺图占位）时，按当前片元整数目标坐标直接读取光照纹理对应切片：
    ```wgsl
    let light_px = vec2<i32>(in.position.xy);
    let light_rgb = max(textureLoad(lightmap_tex, light_px, i32(in.light_slice), 0).rgb, vec3<f32>(0.0));
    color = vec4<f32>(color.rgb * light_rgb, color.a);
    ```
  - **关键不变量**：
    1. `light_rgb` **仅乘算 `color.rgb`，绝不修改 `color.a`**。图集内非矩形 Sprite 周围的透明纹素（`alpha = 0`）在强点光照射下仍保持 `alpha = 0`，不会出现发光矩形白边或邻近子图漏色。
    2. HDR 光强（如 `intensity = 2.0`）在线性空间放大暗色纹素后，再经硬件 sRGB 目标或 `linear_to_srgb` 输出转换。
    3. `Tilemap` 分块实例与 `SpriteRenderer` 共用同一套 `SpriteAssets::resolve` 采样参数、同一排序键与同一 `light_slice` 寻址，跨块接缝与跨绑定页拆批不产生亮度跳变。

### 3.3 完整单帧渲染与合成顺序（含像素相机、Canvas 与 3D 混合）

```mermaid
flowchart TD
    A["RenderExtract：提取 3D 网格/光源 + 2D Sprite/Tilemap/粒子 + Light2D/ShadowCaster2D"] --> B{"pure_ortho ?"}
    B -- "否（含 3D 绘制或 Skybox）" --> C["1. 3D URP RenderGraph<br/>shadow_csm -> forward_pbr -> ssao -> bloom -> tonemap_agx -> cas_fxaa -> target.color"]
    B -- "是（纯 2D 正交 SolidColor）" --> D{"启用 PixelPerfectCamera2D ?"}
    C --> D
    D -- "是（确定 WorldTarget = reference_target Rw×Rh，投影 = reference_projection）" --> E{"active_lights_2d 非空<br/>且目标视口开启 2D 光照 ?"}
    D -- "否（确定 WorldTarget = target.color W×H，投影 = camera_view_proj）" --> E
    E -- "是" --> F["2. LightMap2D Pass（尺寸同 WorldTarget，投影同 WorldTarget）<br/>按排序层切片 Clear(GlobalSum) -> Stencil 硬阴影 -> PointLight2D 线性累加"]
    E -- "否（0 光源直通）" --> G["绑定 1×1×1 纯白回退 LightMap 视图"]
    F --> H["3. Clear WorldTarget（若 pure_ortho 或启用参考 RT）+ 世界 2D 保序流单 Pass<br/>按 (SortingLayer, OrderInLayer, Z, HierarchyOrder) 绘制 Tilemap / Sprite / 粒子并采样 LightMap2D"]
    G --> H
    H --> I{"启用 PixelPerfectCamera2D ?"}
    I -- "是" --> J["4. PixelPerfect 整数 Nearest 合成<br/>reference_target (Rw×Rh) -> target.color (居中 Rw*S × Rh*S + 黑边)"]
    I -- "否" --> K["5. WorldSpace Canvas（透明画家序，Unlit，不受 Light2D 影响）"]
    J --> K
    K --> L["6. ScreenSpaceCamera Canvas（Unlit，不受 Light2D 影响）"]
    L --> M["7. ScreenSpaceOverlay Canvas（全视口像素空间，含黑边区，Unlit）"]
```

**像素完美相机对齐铁律**：当 `PixelPerfectCamera2D` 生效时，`LightMap2D` 的纹理尺寸**必须等于 `reference_resolution`（`Rw × Rh`）**，且使用与世界 Sprite 完全一致的 `reference_projection(&scene.camera, layout)` 投影矩阵。世界 Sprite 与硬阴影在 `Rw × Rh` 参考像素网格上完成受光混合后，再由 `PixelPerfectRenderer::composite` 统一执行整数倍 `Nearest` 放大与黑边合成。禁止在放大后的物理窗口分辨率上单独计算 `LightMap2D`，从而保证斜向硬阴影边缘与点光衰减严格对齐 `scale × scale` 像素块，且留黑边区域永不被点光染亮。

---

## 4. 场景持久化、撤销事务与编辑器／Play-Stop 行为

### 4.1 场景存档演进与向后兼容

1. **RON 结构新增字段**（全部带 `#[serde(default)]`，缺省时不冗余写出以最小化普通场景 diff）：
   - `EntityRecord.light_2d: Option<SerializedLight2D>`（`skip_serializing_if = "Option::is_none"`）
   - `EntityRecord.shadow_caster_2d: Option<SerializedShadowCaster2D>`（`skip_serializing_if = "Option::is_none"`）
   - `SpriteRenderer.light_mode: LightMode2D`（默认 `Lit`，`skip_serializing_if = "LightMode2D::is_lit"`；合入 `Tilemap` 与 `ParticleSystem2D` 时同步支持各自默认 `Lit`／`Unlit` 的 `light_mode`）。

   ```ron
   // 全局环境光实体节选
   light_2d: Some((
       enabled: true,
       kind: Global,
       color: (1.0, 1.0, 1.0),
       intensity: 0.25,
       target_sorting_layers: Layers(["Background", "Gameplay"]),
   )),
   // 点光实体节选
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
   // 硬阴影遮挡体实体节选
   shadow_caster_2d: Some((
       enabled: true,
       shape: Rect(size: (1.0, 2.0), offset: (0.0, 0.0)),
       self_shadows: false,
       target_sorting_layers: Layers(["Gameplay"]),
   )),
   ```

2. **Schema 与二进制魔数演进**：
   - 随集成主干当时的 `SCENE_SCHEMA_VERSION = N` 单调递增至 `N + 1`（魔数 `MSCENE0{N+1}`），在 `crates/me-scene/src/format/legacy/` 下冻结前一版 `rkyv` 归档结构并实现无损内存升级：历史版本（`v2..=vN` RON 与二进制，以及 5 套只读 3D JSON `.mscene`）加载时 `light_2d = None`、`shadow_caster_2d = None`、`SpriteRenderer.light_mode = Lit`，触发第 2.1 节零光源直通路径，像素结果 100% 不变。
   - 打开场景与进入 Play 仅在内存迁移，只有显式保存才写出新版本，且严格保留原 `.mscene.ron.meta` 侧车与 `AssetGuid`。

### 4.2 编辑器工作流、撤销事务与 Play／Stop 状态恢复

| 入口／阶段 | 行为约定 |
| --- | --- |
| 创建与挂载菜单 | `GameObject > Light ▸` 在现有 3D 三类光源下方增加分隔线及 `Global Light 2D`、`Point Light 2D`；`GameObject > 2D Object ▸` 增加 `Shadow Caster 2D`；`Component > Rendering 2D ▸` 增加 `Light 2D`、`Shadow Caster 2D`。 |
| Inspector 与 `Lighting` 面板 | `SpriteRenderer` 增加 `Light Mode`（`Lit`／`Unlit`）；`Light 2D` 与 `Shadow Caster 2D` 提供完整字段编辑、目标排序层多选勾选框及非法参数行内告警。可停靠 `Lighting` 窗口 `Realtime Lights` 页签新增独立折叠区 `"2D Lights"`（列出场景中全部 `Light2D` 实体、类型、开关与定位按钮），与 3D `Sun Source`／`PointLights` 分区隔离。 |
| Scene 2D 视口辅助与预览 | 选中 `PointLight2D` 绘制内半径虚线圆、外半径实线圆及 4 个轴向拖拽手柄；选中 `ShadowCaster2D` 绘制世界 XY 闭合轮廓线框（`Polygon` 模式支持拖拽顶点）。Scene 视口顶栏提供仅作用于编辑视口的 `2D Lighting` 预览开关（默认开启，不落盘、不影响 `Game` 视口出图）。 |
| `TransactionLog` 撤销／重做 | 创建／删除 2D 光源或遮挡体、修改任意组件属性、拖拽半径或多边形顶点手柄均封装为单条原子 `TransactionBatch`（拖动在鼠标释放时提交 1 条事务，Esc 取消恢复初值且不增历史）；删除含 `Light2D`／`ShadowCaster2D` 的实体再 `Undo` 必须完整还原组件数据、层级关系与选中态。 |
| Play／Pause／Stop 与 Frame Debugger | 进入 `Play` 前完整快照 `Light2D`、`ShadowCaster2D` 与 `light_mode`；`Play` 期间脚本或 Inspector 改动的开关、强度、遮挡体位姿实时更新光照与阴影，点击 `Stop` 后精确还原编辑态快照、脏标记与撤销栈。`Frame Debugger` 捕获含激活 `Light2D` 的帧时，层级树呈现 `"lightmap_2d"` Pass（含 `"light_2d_shadow_stencil"` 与 `"light_2d_accumulate"` 事件及可检视的 `Rgba16Float` `Color0` 附件）。 |

---

## 5. 双端后台夹具、复现命令与像素级验收标准

实现任务须提供原创工程夹具 `assets/lighting-2d-mvp/`（所有图片、图集、场景均配齐 `.meta` 并通过 `npm run check:asset-meta`）以及 Editor 后台自检入口 `--nographics --verify-lighting-2d <输出目录>`。所有运行截图与日志统一输出至 `tmp/docs-artifacts/testing-batches/lighting-2d/`，禁止写入 `docs/`。

### 5.1 固定验收夹具（`assets/lighting-2d-mvp/`）

1. **纹理与图集资产**：
   - `Textures/lighting_sheet.png`（`32×16` RGBA，`sRGB = true`，`Filter = Nearest`，`PPU = 16`），`.meta` 持久化两个 `16×16` 切片：
     - `slice_id = 1`（`WhiteTile`，`rect = [0, 0, 16, 16]`，`pivot = [0.5, 0.5]`，`border = [4, 4, 4, 4]`）：全不透明纯白 `#FFFFFF`（`[255, 255, 255, 255]`）。
     - `slice_id = 2`（`CutoutCross`，`rect = [16, 0, 16, 16]`，`pivot = [0.5, 0.5]`）：中心 `8×8`（局部 `4..12 × 4..12`）为纯青 `#00FFFF`（`[0, 255, 255, 255]`），外圈 4px 边框为**全透明 `[0, 0, 0, 0]`**。
   - `Atlases/LightingMvp.spriteatlas.ron`：收录 `lighting_sheet.png`，用于校验独立源图与烘焙图集页在点光下的采样与透明边界一致性。
2. **基准场景 `scenes/Main.mscene.ron`（基准抓图尺寸 `320×180` sRGB，1 世界单位 = `16 px`，世界 `(x, y)` 对应像素 `(160 + 16x, 90 - 16y)`）**：
   - `MainCamera`：位置 `(0, 0, 10)` 朝 `-Z`，`Orthographic`，`orthographic_size = 5.625`，`SolidColor` 纯黑 `[0, 0, 0, 1]`，`pixel_perfect_2d = None`。
   - `GlobalAmbient`：`Light2D`（`kind = Global`，`enabled = true`，`color = [1, 1, 1]`，`intensity = 0.25`，`target_sorting_layers = Layers(["Background", "Gameplay"])`）。注：线性 `0.25` 转换至 8-bit sRGB 为 `round((1.055 * 0.25^(1/2.4) - 0.055) * 255) = 137`。
   - `TorchPoint`：位置 `(-4.0, 0.0, 0.0)`（像素 `(96, 90)`），`Light2D`（`kind = Point`，`enabled = true`，`color = [1, 1, 1]`，`intensity = 0.75`，`inner_radius = 5.0`，`outer_radius = 7.0`，`falloff_exponent = 1.0`，`shadows_enabled = true`，`shadow_strength = 1.0`，`target_sorting_layers = Layers(["Gameplay"])`）。注：`d <= 5.0` 核心内 `"Gameplay"` 未遮挡处总线性光强为 `0.25 + 0.75 = 1.0`（`255`）。
   - `BgStrip`：位置 `(0.0, 3.0, 0.0)`，`SpriteRenderer`（`slice_id = 1`，`Sliced`，`size = Some([16.0, 2.0])`，`sorting_layer = "Background"`，`order_in_layer = 0`，`light_mode = Lit`）。
   - `GameplayFloor`：位置 `(0.0, 0.0, 0.0)`，`SpriteRenderer`（`slice_id = 1`，`Sliced`，`size = Some([16.0, 3.0])`，`sorting_layer = "Gameplay"`，`order_in_layer = 0`，`light_mode = Lit`）。
   - `WallCaster`：位置 `(-1.5, 0.0, 0.0)`（世界矩形 `x ∈ [-2.0, -1.0], y ∈ [-1.0, +1.0]`，中心像素 `(136, 90)`），挂载 `SpriteRenderer`（`slice_id = 1`，`Sliced`，`size = Some([1.0, 2.0])`，纯红 `color = [1.0, 0.0, 0.0, 1.0]`，`sorting_layer = "Gameplay"`，`order_in_layer = 2`，`light_mode = Lit`）与 `ShadowCaster2D`（`Rect { size: [1.0, 2.0], offset: [0.0, 0.0] }`，`self_shadows = false`，`target_sorting_layers = Layers(["Gameplay"])`）。从 `(-4.0, 0.0)` 经前角 `(-2.0, ±1.0)` 投射斜率恰为 `±0.5` 的硬阴影锥，覆盖右侧 `(0.0, 0.0)`（像素 `(160, 90)`）。
   - `CutoutBadge`：位置 `(-4.0, -2.5, 0.0)`（中心像素 `(96, 130)`，位于黑色清屏背景上方且 `d = 2.5 <= 5.0`），`SpriteRenderer`（`slice_id = 2`，`Simple`，`sorting_layer = "Gameplay"`，`order_in_layer = 1`，`light_mode = Lit`）。
   - `FgExcludedBadge`：位置 `(-5.5, 0.5, 0.0)`（中心像素 `(72, 82)`，`d = 1.58 <= 5.0`，叠在 `GameplayFloor` 上方），`SpriteRenderer`（`slice_id = 1`，`Simple`，`sorting_layer = "Foreground"`，`order_in_layer = 0`，`light_mode = Lit`）。因 `"Foreground"` 未被任何光源包含，必呈纯黑遮挡下方白地板。
   - `FgUnlitEmissive`：位置 `(6.0, 3.0, 0.0)`（中心像素 `(256, 42)`），`SpriteRenderer`（`slice_id = 1`，`Simple`，`color = [1.0, 0.0, 1.0, 1.0]` 洋红，`sorting_layer = "Foreground"`，`order_in_layer = 1`，`light_mode = Unlit`）。
   - `HudOverlay`：`UiCanvas`（`ScreenSpaceOverlay`，`ConstantPixelSize = 1.0`），其下左上角 `UiImage` 像素矩形 `[16, 16, 48, 24]`（中心 `(40, 28)`），纯绿 `color = [0.0, 1.0, 0.0, 1.0]`。
3. **派生验证场景**（由 `--verify-lighting-2d` 在 `<输出目录>/project/` 内通过正式事务与保存链路生成，供 Player 二次独立复核）：
   - `TorchOff.mscene.ron`：仅将 `TorchPoint.enabled` 置为 `false`。
   - `GlobalOff.mscene.ron`：仅将 `GlobalAmbient.enabled` 置为 `false`（保留 `TorchPoint` 开启）。
   - `AllLightsOff.mscene.ron`：将 `GlobalAmbient.enabled` 与 `TorchPoint.enabled` 均置为 `false`（验证零激活光源直通）。
   - `OccluderMoved.mscene.ron`：将 `WallCaster` 平移至 `(-1.5, 3.0, 0.0)`（释放 `(0.0, 0.0)` 阴影遮挡）。
   - `SelfShadowOn.mscene.ron`：保持 `WallCaster` 在 `(-1.5, 0.0, 0.0)`，将其 `self_shadows` 置为 `true`。
   - `PixelPerfect.mscene.ron`：在 `MainCamera` 上启用 `PixelPerfectCamera2D { reference_resolution: [320, 180], assets_pixels_per_unit: 16 }`，并移除 `HudOverlay` 或保留左上角 HUD 对照留黑边。

### 5.2 可核对像素预期表（`320×180` 基准及变体，非纯 `0/255` 通道允许 `±1` 量化误差）

| 采样像素 `(x, y)` | 对应对象与验证意图 | `Main`（双光开 + 遮挡原位） | `TorchOff`（关点光） | `GlobalOff`（关全局光） | `AllLightsOff`（全关直通） | `OccluderMoved`（移走遮挡） | `SelfShadowOn`（开自阴影） |
| --- | --- | --- | --- | --- | --- | --- | --- |
| `(96, 42)` | `BgStrip`（`Background` 层过滤） | `(137, 137, 137)` | `(137, 137, 137)` | `(0, 0, 0)` | `(255, 255, 255)` | `(137, 137, 137)` | `(137, 137, 137)` |
| `(96, 90)` | `GameplayFloor` 点光中心（`d=0`） | `(255, 255, 255)` | `(137, 137, 137)` | `(225, 225, 225)` | `(255, 255, 255)` | `(255, 255, 255)` | `(255, 255, 255)` |
| `(136, 90)` | `WallCaster` 红色本体（自阴影对照） | `(255, 0, 0)` | `(137, 0, 0)` | `(225, 0, 0)` | `(255, 0, 0)` | `(255, 255, 255)` | `(137, 0, 0)` |
| `(160, 90)` | `GameplayFloor` 遮挡后方（`(0,0)` 本影区） | `(137, 137, 137)` | `(137, 137, 137)` | `(0, 0, 0)` | `(255, 255, 255)` | `(255, 255, 255)` | `(137, 137, 137)` |
| `(224, 90)` | `GameplayFloor` 外半径外（`d=8 > 7`） | `(137, 137, 137)` | `(137, 137, 137)` | `(0, 0, 0)` | `(255, 255, 255)` | `(137, 137, 137)` | `(137, 137, 137)` |
| `(96, 130)` | `CutoutBadge` 中心实心青色纹素 | `(0, 255, 255)` | `(0, 137, 137)` | `(0, 225, 225)` | `(0, 255, 255)` | `(0, 255, 255)` | `(0, 255, 255)` |
| `(90, 124)` | `CutoutBadge` 外圈透明纹素（防图集溢色） | `(0, 0, 0)` | `(0, 0, 0)` | `(0, 0, 0)` | `(0, 0, 0)` | `(0, 0, 0)` | `(0, 0, 0)` |
| `(72, 82)` | `FgExcludedBadge`（`Foreground` 未受光层） | `(0, 0, 0)` | `(0, 0, 0)` | `(0, 0, 0)` | `(255, 255, 255)` | `(0, 0, 0)` | `(0, 0, 0)` |
| `(256, 42)` | `FgUnlitEmissive`（显式 `Unlit`） | `(255, 0, 255)` | `(255, 0, 255)` | `(255, 0, 255)` | `(255, 0, 255)` | `(255, 0, 255)` | `(255, 0, 255)` |
| `(40, 28)` | `HudOverlay`（`ScreenSpaceOverlay` 不压暗） | `(0, 255, 0)` | `(0, 255, 0)` | `(0, 255, 0)` | `(0, 255, 0)` | `(0, 255, 0)` | `(0, 255, 0)` |

- **像素完美相机专项断言（`PixelPerfect.mscene.ron`）**：
  1. 在 `1280×720` 输出（整数倍率 `scale = 4`，`offset = [0, 0]`）：上表任一世界采样点 `(rx, ry)` 映射到 `(4*rx + 2, 4*ry + 2)` 的颜色与 `Main` 完全一致；遍历斜向硬阴影边界矩形 `rx ∈ 144..160, ry ∈ 62..78`，**每个 `4×4` 输出像素块 `[4*rx..4*rx+4, 4*ry..4*ry+4]` 内全部 16 个像素的 RGBA 必须逐字节恒等**（证明光照与阴影在 `320×180` 参考 RT 上完成对齐，而非在 `1280×720` 上做亚像素光栅化）。
  2. 在 `1024×768` 输出（`scale = 3`，`offset = [32, 114]`，世界视口 `960×540`）：`(32 + 3*160 + 1, 114 + 3*90 + 1) = (513, 385)` 为 `(137, 137, 137) ± 1`；左上留黑边内的 `HudOverlay` `(40, 28)` 仍为 `(0, 255, 0)`，右侧无 UI 的留黑边 `(900, 20)` 严格为 `(0, 0, 0)`。
- **图集切换与 Tilemap 接入断言**：
  - `me-cli cook` 前（独立源图采样）与 `cook` 后（`LightingMvp` 图集页采样）抓取 `Main.mscene.ron`，全部 10 个采样点逐通道差值 `<= 1`，`(90, 124)` 严格为 `(0, 0, 0)`。
  - 当与 `Tilemap` 集成后，在同一夹具或联合批次中验证挂 `"Gameplay"` 层的 `Tilemap` 与 `TilemapSolidCells` 阴影体：相邻两个实心瓦片背后的本影区连续无亮缝，跨 `16×16` 块边界 `x = -1, 0` 处光强一致。

### 5.3 Editor 与 Player 无窗口复现命令（含旧 Sprite、Overlay 与 3D 回归）

在仓库根目录执行以下 PowerShell 脚本完成完整验证（测试产物全部落入 `tmp/docs-artifacts/testing-batches/lighting-2d/`）：

```powershell
$base = 'tmp/docs-artifacts/testing-batches/lighting-2d'
$run = Join-Path $base ([guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Force -Path $run | Out-Null

function Invoke-CheckedNative {
    param([string]$Exe, [string[]]$Arguments)
    & $Exe @Arguments 2>&1
    if ($LASTEXITCODE -ne 0) { throw "$Exe exited with $LASTEXITCODE" }
}

Invoke-CheckedNative -Exe 'cargo' -Arguments @('build','--locked','--release','-p','me-cli','-p','me-editor','-p','me-player')
$cli = '.\target\release\me-cli.exe'
$editor = '.\target\release\me-editor.exe'
$player = '.\target\release\me-player.exe'
Get-FileHash -Algorithm SHA256 $cli, $editor, $player

# 1. Editor 无窗口全链路验证：菜单创建、撤销重做、保存重开保留 GUID、Play/Stop 还原、生成 6 个派生场景与 Game 视口抓图
Invoke-CheckedNative -Exe $editor -Arguments @('--nographics','--verify-lighting-2d',"$run/editor") |
    Tee-Object -FilePath "$run/editor.log"

$project = "$run/editor/project"
$sceneRoot = 'assets/lighting-2d-mvp/scenes'

function Capture-Light2D {
    param([string]$SceneName, [string]$Tag, [int]$W = 320, [int]$H = 180, [string]$Proj = $project)
    $png = "$run/$Tag.png"
    Invoke-CheckedNative -Exe $player -Arguments @(
        '--project', $Proj, '--scene', "$sceneRoot/$SceneName.mscene.ron",
        '--width', "$W", '--height', "$H", '--headless-capture', $png
    ) | Tee-Object -FilePath "$run/$Tag.log"
    if (-not (Test-Path -LiteralPath $png -PathType Leaf)) { throw "Missing capture $png" }
}

# 2. Player 源图采样抓图（覆盖基准、开关光源、全关直通、移走遮挡、自阴影）
foreach ($name in 'Main','TorchOff','GlobalOff','AllLightsOff','OccluderMoved','SelfShadowOn') {
    Capture-Light2D -SceneName $name -Tag "source-$name"
}

# 3. 烘焙图集后复验 Main 与像素完美相机两种窗口尺寸
Invoke-CheckedNative -Exe $cli -Arguments @('cook', $project) | Tee-Object -FilePath "$run/cook.log"
Capture-Light2D -SceneName 'Main' -Tag 'atlas-Main'
Capture-Light2D -SceneName 'PixelPerfect' -Tag 'pixel-1280x720' -W 1280 -H 720
Capture-Light2D -SceneName 'PixelPerfect' -Tag 'pixel-1024x768' -W 1024 -H 768

# 4. 旧未受光 Sprite、ScreenSpaceOverlay Canvas、图集及 3D URP 零退化回归
Invoke-CheckedNative -Exe $editor -Arguments @('--nographics','--verify-canvas-editor',"$run/reg-canvas-mvp")
Invoke-CheckedNative -Exe $player -Arguments @(
    '--project', '.', '--scene', 'assets/canvas-2d-mvp/scenes/Main.mscene.ron',
    '--width', '1280', '--height', '720', '--headless-capture', "$run/reg-canvas-player.png"
)
Invoke-CheckedNative -Exe $player -Arguments @(
    '--project', '.', '--scene', 'assets/sprite-atlas-pixel-perfect/scenes/Main.mscene.ron',
    '--width', '1280', '--height', '720', '--headless-capture', "$run/reg-atlas-player.png"
)
Invoke-CheckedNative -Exe $player -Arguments @(
    '--width', '1280', '--height', '720', '--headless-capture', "$run/reg-3d-urp.png"
)
```

实现任务合入后，按仓库《测试批次与任务交付》规则在 [testing-batches.md](../testing-batches.md) 登记涉及路径、待测命令与风险，达到 3 任务批次门槛时统一执行并记录可执行文件 SHA-256、退出码、光照 Pass 统计及像素核对回执。
