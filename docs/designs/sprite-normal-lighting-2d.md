# Light2D 的 Sprite 法线贴图受光技术规格

本文档承接 [lighting-2d.md](lighting-2d.md) 首版 2D 光照与硬阴影规格、[sprite-atlas-pixel-perfect.md](sprite-atlas-pixel-perfect.md) 图集像素相机规格及 [tilemap-grid-and-rendering.md](tilemap-grid-and-rendering.md) 瓦片渲染规格，定义 2D Sprite 法线资产身份与线性颜色空间、`SpriteAtlas` sRGB／Linear 跨页映射、右手切线空间及翻转旋转重构、四切片 MRT 方向光场、混合材质严格画家序保序、尺寸异常与缺图平面回退、场景归档与编辑器工作流，以及双端闭式像素真值验收夹具。

---

## 1. 模块边界、法线资产身份、线性颜色空间与异常平面回退

### 1.1 模块职责切分与 `< 600` 行架构门禁规划

实现必须通过 `scripts/check-arch.py` 全部六项门禁（`me-asset` 与 `me-gpu` 零 ECS 依赖；热路径 crate 零 `serde_json` 依赖；单文件 `<= 600` 行）：

| Crate | 目标源码路径 | 新增与扩展职责 | 行数控制与分层边界 |
| --- | --- | --- | --- |
| `me-asset` | `crates/me-asset/src/meta.rs`、`tile.rs`、新增 `sprite_atlas/normal_slices.rs`、扩展 `sprite_atlas/packing.rs` | `SpriteImportSettings` 新增可选配对法线字段；`TileAsset` 新增可选 `normal_scale`；图集准备期自动派生配对 `Multiple` 法线切片，线性页未占用背景填充 `[128, 128, 255, 255]`。 | `sprite_atlas.rs`（488 行）不堆叠切片派生逻辑，拆入 `sprite_atlas/normal_slices.rs`（`< 180` 行）。 |
| `me-gpu` | 新增 `crates/me-gpu/src/ordered_quad/normal.rs`、`lightmap_2d/mrt.rs`；扩展 `ordered_quad.{rs,wgsl}`、`ordered_quad/stream.rs`、`lightmap_2d.{rs,wgsl}`、`resources.rs` | `LightMap2DRenderer` 支持单附件平面模式与 4-MRT 正交半球方向光场模式；`OrderedQuadRenderer` 绑定 `@group(3)` 法线纹理页并持有内置 `1×1` 平坦法线回退绑定组；`stream.rs` 按双页通配继承状态机保序切批。 | `ordered_quad.rs`（535 行）与 `lightmap_2d.rs`（406 行）将法线与 MRT 逻辑拆入各自子模块，兼容 DX12 Bindless 与软件 WARP 单槽模式。 |
| `me-render` | 新增 `crates/me-render/src/sprite_normal_assets.rs`；扩展 `sprite_pass.rs`、`lighting_2d.rs`、`tile_assets.rs` | `SpriteRenderer` 新增 `normal_scale`；`Light2D` 新增点光 `height`；`sprite_normal_assets.rs` 独立解析 `(normal_guid, slice_id)` 图集／散图 UV、校验线性色空间与尺寸并输出去重诊断。 | 保持 `sprite_pass.rs` 与 `tilemap/pass.rs` 低于 600 行软上限。 |
| `me-scene` | `crates/me-scene/src/format/{binary,legacy,upgrade}.rs`、新增 `format/legacy/v{N}.rs` | 随集成主干将 `SCENE_SCHEMA_VERSION` 升至 `N + 1`，冻结 `legacy/v{N}.rs` 并为历史 `SpriteV4`、`SpriteV12`、`LightV12` 补齐默认值 `1.0`。 | 禁止继续向 `format.rs` 堆叠转换函数。 |
| `me-editor` / `me-player` | 新增 `sprite_importer/normal_map.rs`、`headless_sprite_normal_2d.{rs,pixels.rs}`；扩展 `inspector_lighting_2d.rs`、`lighting_2d_actions/fields.rs`、`lighting_2d_panel.rs` | `Sprite Importer` 暴露 `Normal Map` 选择器与 `Fix Now` 线性侧车修复；Inspector 暴露 `Normal Scale` 与 `Height (Z)` 单笔事务滑条；新增 `--verify-sprite-normal-2d` 双端验证链路。 | 新增滑条提交路由至 `lighting_2d_actions/fields.rs`，避免 `inspector_2d_actions.rs` 超限。 |

### 1.2 单一事实源资产模型与旧 Sprite 零开销兼容

本规格采用**“源漫反射 Sprite `.meta` 唯一配对事实源 + 渲染器实例 `normal_scale` 调制”**模型，不在 `SpriteRenderer`、`TileAsset`、`RuleTileAsset` 或 `Animation2DClip` 上增设实例级法线贴图 GUID 覆盖字段，使静态精灵、序列帧动画与瓦片地图一次配对全局继承，并支持多张同布局换肤漫反射图共享同一张法线贴图。

1. **`SpriteImportSettings` 增量侧车字段**（`crates/me-asset/src/meta.rs`，保持 `ASSET_META_SCHEMA_VERSION = 2` 不变）：
   ```rust
   #[serde(default, skip_serializing_if = "Option::is_none")]
   pub normal_map_guid: Option<AssetGuid>,
   #[serde(default, skip_serializing_if = "String::is_empty")]
   pub normal_map_path: String,
   ```
   - **未配对短路**：`normal_map_guid.is_none() && normal_map_path.trim().is_empty()` 判定为 `Unpaired`，零法线查询、零 GPU 槽位分配。
   - **GUID 优先与自愈**：`normal_map_guid == Some(guid)`（非零且 `guid != albedo_guid`）优先按 `guid` 定位法线资产，路径重命名后正常生效并在下次 `Sprite Importer` `Apply` 时刷新 `normal_map_path`；仅提供手写 `normal_map_path` 时按规范路径解析；零 GUID 或将漫反射自身绑为法线图一律判定非法并转入 `SpriteNormalMissing` 平面回退。
   - **1:1 源图与 `Multiple` 子图切片共享**：当法线源图物理宽高 `[nw, nh]` 等于主漫反射源图 `[aw, ah]` 时，`Single`（`slice_id == 0`）共享 `[0, 0, aw, ah]`，`Multiple`（`slice_id > 0`）直接复用主漫反射 `slices` 中对应 `slice_id` 的 `rect_px = [x, y, w, h]`（美术无需在法线图 `.meta` 中重复手工切分）；`pixels_per_unit`、`pivot`、九宫 `border` 始终唯一取自主漫反射 Sprite。
2. **`SpriteRenderer.normal_scale` 与 `TileAsset.normal_scale`**：
   - 二者均新增 `#[serde(default = "default_one", skip_serializing_if = "is_one")] pub normal_scale: f32`（默认 `1.0`，合法闭区间 **`[0.0, 2.0]`**）。
   - `normal_scale == 0.0` 时切线水平斜率与方向混成权重同步归零，逐像素恒等于无凹凸平面 `Light2D` 受光；运行期遇到手写 `NaN`／`±Inf` 输出单次去重告警并当帧置 `0.0`，遇到有限越界值告警并夹取至 `[0.0, 2.0]`（严禁负值翻转凹凸方向）。
3. **旧 Sprite 100% 零开销兼容**：未配对 Sprite 重存 `.meta` 与默认 `normal_scale == 1.0` 重存 `.mscene.ron` 均保持零字节冗余差异，不分配任何法线纹理槽位，与 `lighting-2d.md` 既有黄金夹具 **0 LSB 像素差异**。

### 1.3 线性颜色空间硬性契约（Linear `Rgba8Unorm`）

1. **物理定量依据**：切线空间法线以线性编码存储方向余弦。平坦表面标准纹素 `[128, 128, 255, 255]` 若误走硬件 `Rgba8UnormSrgb` 或着色器 `srgb_to_linear()`，通道 `128/255` 会被伽马曲线压低至 $((0.50196 + 0.055)/1.055)^{2.4} \approx 0.21586$，解码得到 $N_{\text{wrong}} \approx (-0.443, -0.443, +0.779)$，使整张平面法线向**左下偏斜 $38.79^\circ$**，右上侧点光直接跌入背光死黑。
2. **三级格式硬约束**：
   - **烘焙与打包（`me-asset` / `me-cli`）**：2D 法线贴图必须满足 **`importer == ImporterKind::Sprite && sprite.srgb == false`**（严禁使用 3D BC5 `TextureNormal`，以免强制 `4×4` 对齐补齐并丢弃 B 通道），由 `cook_sprite` 产出无损单层 `CookedTextureFormat::Rgba8Unorm`。
   - **GPU 视图（`me-gpu`）**：唯一创建为 `wgpu::TextureFormat::Rgba8Unorm`，禁止附加 sRGB `view_formats`。
   - **片元着色器（`ordered_quad.wgsl`）**：直接读取线性 `[0, 1]` 纹素解码法线，严禁调用 `srgb_to_linear()`。
3. **严格侧车校验与 `Fix Now` 闭环（禁止私自跨色空间强读）**：
   - 若配对法线源图 `.meta` 中 `sprite.srgb == true`（若其同时在图集目录内，已被排入硬件 sRGB 图集页），运行期**严禁绕过侧车强读**，必须输出单次去重告警 **`SpriteNormalColorSpaceMismatch`** 并当即降级为平面法线 `(0, 0, +1)`。
   - Editor `Sprite Importer` 检测到所选法线图 `importer != Sprite || sprite.srgb == true` 时显示黄色告警卡与 **`Fix Now`** 按钮；点击后原位保留目标法线图 `AssetGuid` 不变，原子写回 `importer: Sprite, sprite.srgb: false` 并立即刷新渲染缓存解除回退。

### 1.4 `SpriteAtlas` 跨页映射与四种驻留组合独立 UV 解析

1. **同图集 sRGB／Linear 物理分页**：`SpriteAtlas` 按 `page.srgb == source.srgb` 分页装箱。即便主漫反射 `BevelGem.png`（`srgb: true`）与配对法线 `BevelGem_n.png`（`srgb: false`）位于同一图集扫描目录，漫反射必排入 sRGB 页（`Rgba8Srgb`），法线必排入独立的 Linear 页（`Rgba8Unorm`），两页宽高 `[page_w, page_h]` 与切片起点 `[content_x, content_y]` 互不相同。渲染期**严禁复用漫反射归一化 UV 采样法线贴图**。
2. **配对 `Multiple` 切片自动派生与线性页平坦背景**：
   - 图集 `prepare()` 扫描到被收录的线性法线图 `N` 自身 `slices.is_empty()` 时，自动汇总所有 `normal_map_guid == Some(N.guid)`、尺寸相等且为 `Multiple` 模式的主漫反射图切片框 `{(N.guid, slice.id)} -> slice.rect_px` 展开装箱并纳入图集 `content_key` 哈希（若多张主图对同一 `(N.guid, slice.id)` 定义了冲突矩形，烘焙返回 `InvalidSpriteAtlas` 明确报错）。
   - 每个法线切片独立享有 `padding_px`（`2..=8 px`）边缘复制外扩；且在 `packing::encode_page` 中，`page.srgb == false` 的未占用背景统一初始化填充为中性平坦法线 **`[128, 128, 255, 255]`**（`page.srgb == true` 保持 `[0, 0, 0, 0]` 不变，既有纯漫反射图集哈希零变化）。
3. **独立解析全矩阵**：渲染期完成主图解析后，以 `SpriteKey { guid: normal_guid, slice_id }` 独立查询 `SpriteAtlasCatalog::lookup` 与散图缓存，对**① 图集漫反射 + 图集法线**、**② 图集漫反射 + 散图法线（含线性图集页缺失 `SourceFallback`）**、**③ 散图漫反射 + 图集法线**、**④ 散图漫反射 + 散图法线**四种组合分别用各自 `SpriteTexture` 独立计算 `uv_for_source(region.source)`、`uv_clamp(region.sample)` 与 `NEAREST_TEXEL` 整数纹素起点。

```mermaid
flowchart TD
    A["主漫反射 (albedo_guid, slice_id) 解析有效<br/>源尺寸 [aw, ah]"] --> B{"albedo.meta 配置了<br/>配对法线引用 ?"}
    B -- "否" --> C["Unpaired: 0 法线槽位, 平面 (0, 0, +1)"]
    B -- "是" --> D{"法线资产与侧车存在、Importer == Sprite<br/>且非零 GUID / 非自引用 ?"}
    D -- "否" --> E["单次告警 [SpriteNormalMissing]<br/>effective_normal_scale = 0.0 -> (0, 0, +1)"]
    D -- "是" --> F{"normal_meta.sprite.srgb == false ?"}
    F -- "否" --> G["单次告警 [SpriteNormalColorSpaceMismatch]<br/>effective_normal_scale = 0.0 -> (0, 0, +1)"]
    F -- "是" --> H{"法线源尺寸 [nw, nh] == [aw, ah] ?"}
    H -- "否" --> I["单次告警 [SpriteNormalSizeMismatch]<br/>严禁拉伸/裁剪, effective_normal_scale = 0.0 -> (0, 0, +1)"]
    H -- "是" --> J{"SpriteAtlasCatalog::lookup(normal_guid, slice_id)<br/>命中有效线性图集页 ?"}
    J -- "命中" --> K["Atlas 线性页槽位 + 独立 content_rect_px"]
    J -- "缺页/陈旧 或 未入图集" --> L["回退/加载源法线 PNG 散图 (Rgba8Unorm)"]
    L --> M{"源法线解码上传成功 ?"}
    M -- "是" --> N["Source 线性槽位 + 主图源 rect_px"]
    M -- "否" --> E
```

### 1.5 尺寸失配、资源失效与平面回退（Flat Fallback）契约

`OrderedQuadRenderer` 内部一次性持有 `1×1` `Rgba8Unorm` 平坦法线纹理（像素 `[128, 128, 255, 255]`）及匹配的 `flat_normal_bind_group`（不在 `BindlessTextureTable` 中占用槽位，避免偏移普通纹理索引或引发 WARP 额外拆批）。当命中以下异常时，按 `(DiagnosticCode, albedo_guid, normal_guid, normal_path)` 输出**单次去重结构化告警**（`refresh_sprites()` 修复后重置锁存），将当帧 `effective_normal_scale` 置为 `0.0` 并设为无独立法线页需求（`req_normal = None`），使表面精确回退为 IEEE-754 `(0.0, 0.0, +1.0)` 平面受光：

| 异常场景 | 去重诊断码与日志前缀 | Editor 表现 | Player／`me-cli build` 表现 | 有效法线 |
| --- | --- | --- | --- | --- |
| **主漫反射缺失／损坏**（基线对照） | 既有主图缺失告警（不报副法线级联告警） | `MISSING_SPRITE` 洋红棋盘格（强制 `Unlit`） | 构建与启动预检报错阻断 | 不适用 |
| **法线文件／侧车缺失、损坏、非 `Sprite` 导入器或自引用** | `[SpriteNormalMissing]` | **正常显示主精灵漫反射**，按平面 `Light2D` 受光 | **不阻断构建与启动**；单次告警并回退平面受光 | `(0.0, 0.0, +1.0)` |
| **法线 `.meta` 误设 `sprite.srgb == true`** | `[SpriteNormalColorSpaceMismatch]` | 严禁按 sRGB 偏斜采样；回退平面受光并在 Importer 提供 `Fix Now` | 不阻断启动；单次告警并回退平面受光 | `(0.0, 0.0, +1.0)` |
| **法线源尺寸 `[nw, nh] != [aw, ah]`** | `[SpriteNormalSizeMismatch]` | **严禁 UV 拉伸或越界裁剪**；当即回退平面受光 | 不阻断启动；单次告警并回退平面受光 | `(0.0, 0.0, +1.0)` |
| **图集线性页缺失／陈旧但源法线 PNG 完好** | 既有图集缺页回退告警 | 自动转入 `SourceFallback` 散图法线，**保留真实凹凸受光** | 若随包存在源法线 PNG，自动回退散图保留凹凸受光 | 真实采样 $N_{\text{ts}}$ |

---

## 2. 右手切线空间、翻转旋转变换、方向光场与严格保序契约

### 2.1 OpenGL / Unity 标准右手切线空间与中性字节零误差解码

1. **右手切线空间定义**：全局统一采用 **OpenGL / Unity 2D 右手切线空间（$Y+$ Up）**：
   - $+X_{\text{ts}}$（Tangent $\mathbf{T}_0$）：未翻转源图水平向右（列 $u$ 递增，`R > 128` 朝右倾、`R < 128` 朝左倾）；
   - $+Y_{\text{ts}}$（Bitangent $\mathbf{B}_0$）：未翻转源图垂直向上（行 $v$ 递减，`G > 128` 朝上倾、`G < 128` 朝下倾；严禁按 DirectX $Y-$ 反向解释 G 通道）；
   - $+Z_{\text{ts}}$（Normal $\mathbf{N}_0$）：垂直精灵平面指向正交相机（世界 $+Z$，`B = 255` 对应 $n_z = +1$），满足 $\mathbf{T}_0 \times \mathbf{B}_0 = \mathbf{N}_0$。
2. **`128/255` 中性死区吸附解码**：在 8-bit `Rgba8Unorm` 中，标准平坦字节 `128` 映射为 $128/255 \approx 0.50196078 \ne 0.5$。为消除平坦区域在侧光与 `flip_x` 切换下的 `1~2 LSB` 伪斜率跳变，取 `NORMAL_NEUTRAL_U8 = 128.0 / 255.0` 与死区半宽 `NORMAL_DEADZONE_U8 = 0.6 / 255.0`（精确吸附字节 `128` 及其双线性 `±0.5/255` 硬件舍入抖动归零，同时完整保留字节 `127` 与 `129` 的真实微坡度）：

```wgsl
const NORMAL_NEUTRAL_U8: f32 = 128.0 / 255.0;
const NORMAL_DEADZONE_U8: f32 = 0.6 / 255.0;

fn decode_tangent_normal(raw_rgb: vec3<f32>, normal_scale: f32) -> vec3<f32> {
    if (all(raw_rgb < vec3<f32>(0.5 / 255.0))) {
        return vec3<f32>(0.0, 0.0, 1.0); // 全零未初始化纹素保护
    }
    let centered_xy = raw_rgb.xy * 2.0 - 1.0;
    let is_neutral_xy = abs(raw_rgb.xy - vec2<f32>(NORMAL_NEUTRAL_U8)) < vec2<f32>(NORMAL_DEADZONE_U8);
    let n_xy = select(centered_xy, vec2<f32>(0.0), is_neutral_xy) * normal_scale;
    if (all(n_xy == vec2<f32>(0.0))) {
        return vec3<f32>(0.0, 0.0, 1.0); // IEEE-754 逐位精确短路
    }
    let n_z = max(raw_rgb.z * 2.0 - 1.0, 1e-4);
    let candidate = vec3<f32>(n_xy, n_z);
    return candidate * inverseSqrt(dot(candidate, candidate));
}
```

### 2.2 翻转（`flip_x / flip_y`）、负缩放与任意 Z 旋转的世界法线重构

`OrderedQuad` 顶点按 `world = origin + axis_x * corner.x + axis_y * corner.y` 展开（`axis_x` 从局部左指向局部右，`axis_y` 从局部上指向局部下）。由于 `SpriteRenderer` 的 `flip_x / flip_y` 仅交换采样 UV 而不反转几何向量 `axis_x / axis_y`，必须在顶点着色器 `vs_main` 中计入翻转符号因子 $s_{\text{flip\_x}} = \text{select}(1.0, -1.0, \text{flip\_x})$、$s_{\text{flip\_y}} = \text{select}(1.0, -1.0, \text{flip\_y})$ 一次性计算平面切基并通过 `@interpolate(flat) tangent_basis: vec4<f32>` 传入片元阶段：

$$\mathbf{t}_{\text{raw}} = s_{\text{flip\_x}} \cdot \text{axis\_x}_{xy}, \qquad \mathbf{b}_{\text{raw}} = -s_{\text{flip\_y}} \cdot \text{axis\_y}_{xy}$$
$$\mathbf{T}_{\text{world}} = \begin{cases} (\mathbf{t}_{\text{raw}} / \|\mathbf{t}_{\text{raw}}\|_2,\; 0), & \|\mathbf{t}_{\text{raw}}\|_2 > 10^{-6} \\ (1, 0, 0), & \text{otherwise} \end{cases}, \qquad \mathbf{B}_{\text{world}} = \begin{cases} (\mathbf{b}_{\text{raw}} / \|\mathbf{b}_{\text{raw}}\|_2,\; 0), & \|\mathbf{b}_{\text{raw}}\|_2 > 10^{-6} \\ (0, 1, 0), & \text{otherwise} \end{cases}$$
$$\mathbf{N}_{\text{world}} = \operatorname{normalize}\!\big(n_{\text{ts}}.x \cdot \mathbf{T}_{\text{world}} + n_{\text{ts}}.y \cdot \mathbf{B}_{\text{world}} + n_{\text{ts}}.z \cdot (0, 0, 1)\big)$$

以未翻转源图左上斜切面非对称单位法线 $n_{\text{ts}} = (-0.60, +0.48, +0.64)$ 核验六类典型工况：

| 工况 | `(scale.x, scale.y, rot_z)` | `(flip_x, flip_y)` | $\mathbf{T}_{\text{world}}$ | $\mathbf{B}_{\text{world}}$ | 纹素世界落点与重构 $\mathbf{N}_{\text{world}}$ |
| --- | --- | --- | --- | --- | --- |
| 1. 默认原向 | `(+1, +1, 0°)` | `(false, false)` | `(+1, 0, 0)` | `(0, +1, 0)` | 左上角；`(-0.60, +0.48, +0.64)` |
| 2. 仅 `flip_x` | `(+1, +1, 0°)` | `(true, false)` | **`(-1, 0, 0)`** | `(0, +1, 0)` | 右上角；**`(+0.60, +0.48, +0.64)`**（正确受右侧光源照亮） |
| 3. 仅 `flip_y` | `(+1, +1, 0°)` | `(false, true)` | `(+1, 0, 0)` | **`(0, -1, 0)`** | 左下角；**`(-0.60, -0.48, +0.64)`**（正确受下方光源照亮） |
| 4. 双轴翻转 | `(+1, +1, 0°)` | `(true, true)` | `(-1, 0, 0)` | `(0, -1, 0)` | 右下角；`(+0.60, -0.48, +0.64)` |
| 5. 逆时针 `+90°` | `(+1, +1, +90°)` | `(false, false)` | **`(0, +1, 0)`** | **`(-1, 0, 0)`** | 左下角；**`(-0.48, -0.60, +0.64)`** |
| 6. 负缩放双重镜像抵消 | **`(-1, +1, 0°)`** | **`(true, false)`** | **`(+1, 0, 0)`** | `(0, +1, 0)` | 几何镜像与 UV 翻转抵消回左上角；`(-0.60, +0.48, +0.64)` |

同一 `SpriteRenderer` 的 `Simple`、`Sliced` 九宫与 `Tiled` 平铺子块共享一致的 $(\mathbf{T}_{\text{world}}, \mathbf{B}_{\text{world}})$；`Tilemap` 的 `QuadTransform2D` 七种旋转／镜像变体通过置换四角顶点生成 `axis_x / axis_y`（`flip = [false, false]`），代入同一公式自动同步旋转与镜像法线；`PixelPerfectCamera2D` 开启时，方向光场与法线受光统一在 `reference_target`（`Rw × Rh`）上完成，再整数倍 `Nearest` 放大。

### 2.3 点光高度（`height`）、四切片 MRT 方向光场与硬阴影兼容

1. **`Light2D.height` 字段与三维入射向量**：
   - `Light2D` 新增 `#[serde(default = "default_point_height", skip_serializing_if = "is_default_point_height")] pub height: f32`（默认 `1.0`，`Point` 模式合法闭区间 **`[0.05, 256.0]`**，非法报 `Light2DIssue::Height`；`Global` 模式忽略该字段）。
   - **纯 2D 径向衰减保持不变**：$d = \sqrt{(P_x - L_x)^2 + (P_y - L_y)^2}$，$\text{atten}(d)$ 与 `lighting-2d.md` 100% 逐位一致。
   - **三维单位入射向量**：$\mathbf{L}(P) = \operatorname{normalize}((L_x - P_x,\; L_y - P_y,\; \text{height}))$。注意 `lightmap_2d.wgsl` 中 `in.offset = P_xy - L_xy`，着色器构造时必须对 XY 取负：`normalize(vec3<f32>(-in.offset, in.height))`。
2. **四切片正交半球三基（MRT）编码与两阶段重建**：
   - 取围绕 $+Z$ 呈 $120^\circ$ 对称分布的标准正交完备三基（满足 $\sum_{i=0}^{2} \mathbf{B}_i \mathbf{B}_i^{\mathsf{T}} = \mathbf{I}_3$）：
     $$\mathbf{B}_0 = \left(\sqrt{\frac{2}{3}}, 0, \sqrt{\frac{1}{3}}\right), \quad \mathbf{B}_1 = \left(-\sqrt{\frac{1}{6}}, +\sqrt{\frac{1}{2}}, \sqrt{\frac{1}{3}}\right), \quad \mathbf{B}_2 = \left(-\sqrt{\frac{1}{6}}, -\sqrt{\frac{1}{2}}, \sqrt{\frac{1}{3}}\right)$$
   - 对每个激活排序层光照等价类 $s \in [0, S)$（$1 \le S \le 5$），分配 **4 张 `Rgba16Float` 切片**（单像素样本 `4 × 8B = 32B <= WebGPU/WARP 基线限额 32B`），在同一次 `Depth24PlusStencil8` 硬阴影模板测试下同步线性累加（全部切片保持 `Alpha = 1.0` 以兼容 `Frame Debugger` 预览）：
     - `4*s + 0`（`E_flat`）：`Clear(E_global, 1.0)`，累加 $\mathbf{I}_k(P)$，得 $\mathbf{E}_{\text{flat}}(P) = \mathbf{E}_{\text{global}, s} + \sum_k \mathbf{I}_k(P)$；
     - `4*s + 1..3`（`E_B0..E_B2`）：`Clear(0, 0, 0, 1.0)`，有符号累加 $\mathbf{E}_{B_i}(P) = \sum_k \mathbf{I}_k(P) \cdot (\mathbf{L}_k(P) \cdot \mathbf{B}_i)$。
   - **片元端两阶段重建公式**（Uniform 携带各等价类 `slice_global_rgb` 与 `light_stride ∈ {1, 4}`）：
     - 未配对平面图元、`FlatFallback` 或 `normal_scale == 0.0` 图元仅读取 1 次 `E_flat`（切片 `s * light_stride`）；
     - 有效法线 `Lit` 图元先由 `n_ts = decode_tangent_normal(raw_rgb, normal_scale)` 重构 $\mathbf{N}_{\text{world}}$，再重建方向辐射并按 `clamp(normal_scale, 0.0, 1.0)` 与 `E_flat` 平滑插值（消除 `normal_scale -> 0` 处的 $L_z$ 余弦跳变，`GlobalLight2D` 保持恒定 `1.0 * E_global` 各向同性，且单盏点光在 `normal_scale >= 1.0` 时逐位恒等于精确解析解 $\mathbf{E}_{\text{global},s} + \mathbf{I}_1(P)\max(\mathbf{N}_{\text{world}}\cdot\mathbf{L}_1(P), 0)$）：
       $$\mathbf{E}_{\text{dir}}(P) = \mathbf{E}_{\text{global}, s} + \max\!\left(\sum_{i=0}^{2} (\mathbf{N}_{\text{world}} \cdot \mathbf{B}_i) \cdot \mathbf{E}_{B_i}(P),\; \mathbf{0}\right)$$
       $$\mathbf{E}_{\text{final}}(P) = \operatorname{mix}\!\big(\mathbf{E}_{\text{flat}}(P),\; \mathbf{E}_{\text{dir}}(P),\; \operatorname{clamp}(\text{normal\_scale}, 0.0, 1.0)\big)$$
3. **无激活法线精灵单切片零开销退化**：当当前帧可见 `Lit` 图元中不存在任何绑定有效法线且 `effective_normal_scale > 0.0` 的实例（`!has_active_normal_lit`）时，`LightMap2DRenderer` 自动退化为单附件模式（`light_stride = 1`，分配 `S × 1` 层），显存与带宽开销与首版 `Light2D` 100% 相同。

### 2.4 双纹理绑定（兼容 WARP）与严格画家序保序契约

1. **`@group(3)` 法线页绑定与采样限额**：`OrderedQuadRenderer` 管线布局扩展 `@group(3)` 复用 `BindlessTextureTable::layout`（绑定 `normal_tex`，采样器复用 `@group(1)`）。`BindlessTextureTable` 单页容量上限调整为 `max_textures.min((max_binding_array_elements - 2) / 2)`：DX12 硬件后端仍为 `128` 槽／页；软件 WARP 下 `slots_per_page = 1`（片元阶段共绑定 `4 <= 16` 张纹理）。
2. **`QuadInstance` 内存布局与统一控制流导数**：在 `QuadMaterial` 末尾追加 `@location(12) normal_uv_rect: [f32; 4]`、`@location(13) normal_uv_clamp: [f32; 4]`、`@location(14) normal_params: [u32; 4]`（含页内槽位、`normal_filter | normal_enabled | flip_x | flip_y`、`NEAREST_TEXEL` 起点及 `normal_scale.to_bits()`），`QuadInstance` 步长为 `176B`（`ProjectedTriangle` 同步共享 `QuadMaterial` 保持对齐，`vs_projected` 传默认单位切基）。`fs_main` 必须在入口第一行（`discard` 与一切分支之前）统一控制流下计算 `dpdx(in.normal_uv)` 与 `dpdy(in.normal_uv)`，内部使用 `textureSampleGrad`／`textureLoad`，确保 `naga` 校验通过。
3. **严格画家序保序红线与通配继承合批**：
   - **严禁**将是否有法线、法线页号或 `light_mode` 拼入排序键重排，**严禁**将法线受光精灵拆至独立 Pass 延后绘制；所有世界 `Alpha` 图元（法线 `Lit`、平面 `Lit`、`Unlit`、半透明 Sprite、`Tilemap`、2D 粒子）严格按 `World2dOrder` 顺序单流提交。
   - `stream.rs` 维护双活动页跟踪器 `(cur_albedo: Option<usize>, cur_normal: Option<usize>)`：未配对／回退／`Unlit` 图元的 `req_normal == None` 作为通配符直接并入当前批次而不拆批；仅当 `cur_albedo` 与 `req_albedo` 不同或 `cur_normal` 与 `req_normal` 不同时原位切分子批次（`cur_normal == None` 时 `@group(3)` 绑定内置 `flat_normal_bind_group`）。

---

## 3. 场景持久化、编辑器检视器与撤销／Play-Stop 恢复契约

### 3.1 场景归档演进与向后兼容矩阵

`SpriteRenderer.normal_scale` 与 `Light2D.height` 在取默认值 `1.0` 时由 `skip_serializing_if` 省略写出。二进制归档将 `SCENE_SCHEMA_VERSION` 由集成基线 `N`（当前 `16`）递增至 `N + 1`（魔数 `b"MSCENE{N+1}"`），新增 `format/legacy/v{N}.rs` 冻结上一版结构，并在 `From<SpriteV4>`、`From<SpriteV12>`、`From<LightV12>` 中显式补齐 `1.0`：
- 历史 `v2 ..= v{N}` `.mscene.ron`／`.mscene.bin` 与 `assets/lighting-2d-mvp/` 全部场景加载后 `has_active_normal_lit == false`，自动走零光源直通或单切片 `E_flat` 模式，像素与显存 **0 差异**；打开场景与进入 Play 不改写磁盘文件与 `.meta` GUID。

### 3.2 `Sprite Importer`、实体 `Inspector`、`Lighting` 面板与事务恢复

1. **`Sprite Importer`（`sprite_importer/normal_map.rs`）**：在 `sRGB Color` 下方暴露 `"SpriteNormalMapPickBtn"`（`Normal Map` 选择器，自动过滤排除源图自身）、`"SpriteNormalPingBtn"`（`Locate`）、以及针对 `importer != Sprite || sprite.srgb == true` 的告警卡与 `"Btn_SpriteNormalFixLinear"`（`Fix Now`）和尺寸／缺失提示。**侧车编辑与 `Fix Now` 仅更新资产草稿栈与纹理缓存，严禁写入场景 `TransactionLog` 或置位 `scene_dirty`**。
2. **`SpriteRenderer` 与 `Light2D` Inspector（`inspector_lighting_2d.rs` & `fields.rs`）**：
   - `SpriteRenderer` 在 `Light Mode == Lit` 时展示 `"Slider_SpriteNormalScale"`／`"Input_SpriteNormalScale"`（`[0.0, 2.0]`）及配对状态胶囊 `"Lbl_SpriteNormalBinding"`（含 `"Btn_SpriteOpenImporter"` 跳转）。
   - `Light2D` 在 `Point` 模式下于 `Outer Radius` 下方展示 `"Slider_Light2dHeight"`（交互区间 `[0.05, 10.0]`）与 `"Input_Light2dHeight"`（完整合法域 `[0.05, 256.0]`）；`Lighting` 面板 `"2D Lights"` 统计行显示 `(4×MRT Directional)`／`(1×Flat)` 及各点光 `H {height:.2}`。
3. **单笔 `TransactionLog` 合并与 `Play -> Pause -> Stop` 恢复**：
   - 瞬态滑条备份扩展为 `SliderBefore2D { Light(Entity, Light2D), SpriteNormal(Entity, SpriteRenderer) }`：连续拖动滑条在鼠标释放时仅提交**唯一 `1` 笔 `TransactionBatch`**；拖动中按 `Esc` 或无变更回车不产生事务。
   - `Play`／`Pause` 期间对 `normal_scale`、`height`、`flip_x`、光源开关的任意修改在 `Stop` 后完整还原编辑态场景快照、`scene_dirty` 与 `(undo_len, redo_len)` 历史栈。

---

## 4. 原创四场景夹具、双端闭式像素真值与无窗口验收

### 4.1 夹具资产清单、程序化纹素编码与双页图集契约

夹具工程固定位于 `assets/sprite-normal-lighting-2d/`，共 10 个正式资产及配对 `schema_version = 2` `.meta` 侧车（提交前通过 `npm run check:asset-meta`）：

| 工程相对路径 | 类型与导入器 | 固定 `AssetGuid` 16 字节元组 | 关键导入与配对配置 |
| --- | --- | --- | --- |
| `Textures/BevelGem.png` | `64×64` `Sprite` | `((242, 210, 95, 76, 216, 251, 94, 9, 175, 78, 142, 221, 21, 124, 38, 217))` | `srgb: true, PPU: 32.0, Nearest`, 绑定 `BevelGem_n.png` |
| `Textures/BevelGem_n.png` | `64×64` `Sprite` | `((80, 182, 185, 87, 75, 177, 94, 49, 152, 180, 122, 39, 23, 239, 44, 102))` | **`srgb: false`**, `PPU: 32.0, Nearest` |
| `Textures/FlatBadge.png` | `32×32` `Sprite` | `((41, 8, 62, 211, 157, 59, 93, 71, 160, 96, 76, 52, 57, 76, 41, 206))` | `srgb: true, PPU: 32.0, Nearest, border: [4; 4]`, **`normal_map_guid: None`** |
| `Textures_Scatter/ScatterGem.png` | `64×64` `Sprite` | `((23, 84, 13, 222, 74, 86, 91, 17, 146, 72, 254, 248, 223, 253, 28, 103))` | 纹素同 `BevelGem.png`，绑定 `ScatterGem_n.png`（图集外散图对照） |
| `Textures_Scatter/ScatterGem_n.png` | `64×64` `Sprite` | `((87, 134, 57, 113, 156, 62, 80, 28, 147, 19, 4, 106, 103, 78, 190, 200))` | 纹素同 `BevelGem_n.png`，**`srgb: false`**, `PPU: 32.0, Nearest` |
| `Atlases/NormalLighting.spriteatlas.ron` | `SpriteAtlas` | `((82, 62, 2, 129, 162, 238, 90, 225, 162, 207, 176, 141, 68, 212, 40, 186))` | `padding_px: 2`, 扫描 `Textures/` -> 烘焙生成 `page-00`（sRGB）与 `page-01`（Linear）异构双页 |
| `scenes/FlipRotation.mscene.ron` | `Scene` | `((135, 38, 13, 100, 67, 25, 92, 202, 167, 10, 88, 107, 195, 173, 197, 194))` | 场景 1：翻转、旋转与透明隔离边真值 |
| `scenes/MixedOrder.mscene.ron` | `Scene` | `((0, 235, 224, 218, 64, 168, 92, 132, 137, 201, 56, 199, 172, 216, 21, 30))` | 场景 2：混合材质三明治保序与 UI Overlay 隔离 |
| `scenes/ScaleAndShadow.mscene.ron` | `Scene` | `((253, 64, 144, 251, 41, 127, 92, 159, 151, 248, 173, 117, 129, 135, 50, 215))` | 场景 3：`normal_scale` 调制与硬阴影本影归零 |
| `scenes/AtlasFallbackCompat.mscene.ron` | `Scene` | `((9, 31, 188, 59, 84, 224, 84, 107, 182, 205, 65, 80, 39, 76, 204, 141))` | 场景 4：低仰角 `height = 0.50` 与图集／散图同屏混排 |

程序化贴图逐像素规格（左上角 `tx, ty ∈ 0..64`，$dx = \text{tx} - 31.5$，$dy_{\text{up}} = 31.5 - \text{ty}$）：
- `BevelGem.png`：外圈 `4 px`（`tx < 4 || tx >= 60 || ty < 4 || ty >= 60`）为全透明 `[0, 0, 0, 0]`；内部 `56×56` 实心核为纯白 `[255, 255, 255, 255]`。
- `BevelGem_n.png`：外圈 `4 px` 与中心平坦核 `tx ∈ 24..40, ty ∈ 24..40` 写入 `[128, 128, 255, 255]`（解码精确 `(0, 0, +1)`）；实心核其余四棱斜面按象限写入右 `+X` `[218, 128, 218, 255]`（`dx > 0 && dx >= |dy_up|`，`(+0.707107, 0, +0.707107)`）、左 `-X` `[38, 128, 218, 255]`（`dx < 0 && -dx >= |dy_up|`，`(-0.703168, 0, +0.711024)`）、上 `+Y` `[128, 218, 218, 255]`（`dy_up > 0 && dy_up > |dx|`，`(0, +0.707107, +0.707107)`）、下 `-Y` `[128, 38, 218, 255]`（`dy_up < 0 && -dy_up > |dx|`，`(0, -0.703168, +0.711024)`）。
- `FlatBadge.png`：全图 `32×32` 写入纯白 `[255, 255, 255, 255]`。

### 4.2 四套场景几何定义与双端闭式像素真值表

四套场景共用正交相机 `(0, 0, 10)` 朝 `-Z`，`orthographic_size = 5.625`，清屏纯黑 `(0, 0, 0, 1)`，标准抓图分辨率 **`640×360`**（`1 u = 32.0 px`，片元中心 $P_x = ((ix + 0.5) - 320)/32,\; P_y = (180 - (iy + 0.5))/32$），全局底光统一为 `GlobalAmbient(color = [1, 1, 1], intensity = 0.08)`。`me-editor` 与 `me-player`（含 DX12 与 WARP）绝对真值容差为 `±2 LSB`（纯 `0/255` 通道 `±1 LSB`），散图／图集／重烘焙／缺页回退四阶段交叉差值 **`<= ±1 LSB`**。

#### 表 4-1：场景 1 `FlipRotation.mscene.ron`（点光 `(+2.0, 0.0, height = 1.5)`，`intensity = 0.80, inner_radius = 3.5`）

围绕点光在半径 `R = 2.0` 圆周布置：`GemWest_FlipX` `(0, 0)` `flip_x = true`；`GemEast_Identity` `(+4, 0)` 原向；`GemNorth_FlipY` `(+2, +2)` `flip_y = true`；`GemSouth_Rot90` `(+2, -2)` 逆时针旋转 `+90°`。

| 采样像素 `(x, y)` | 所属实体与受光部位 | 世界法线 `N_world` | 解析线性值 | 预期 sRGB `(R, G, B)` | 核心验证断言 |
| --- | --- | --- | --- | --- | --- |
| `(336, 180)` | `GemWest_FlipX` 物理右侧向光斜面 | `(+0.703, 0, +0.711)` | `0.87998` | **`(241, 241, 241)`** | 向光面 `241 > 中心 198`，验证 `flip_x` 翻转 `T_world = (-1,0,0)` |
| `(320, 180)` | `GemWest_FlipX` 中心平坦核 | `(0, 0, +1.000)` | `0.56240` | **`(198, 198, 198)`** | 3-4-5 三角形 $N\cdot L \approx 0.60$ |
| `(303, 180)` | `GemWest_FlipX` 物理左侧背光斜面 | `(-0.707, 0, +0.707)` | `0.08000` | **`(80, 80, 80)`** | 背光面点积 `< 0` 截断仅余全局光 `0.08` |
| `(289, 149)` | `GemWest_FlipX` 外圈 `4 px` 透明边 | `(0, 0, +1.000)` | `alpha = 0` | **`(0, 0, 0)`** | 强光核心区内透明纹素零漏光（严格纯黑） |
| `(431, 180)` / `(448, 180)` / `(464, 180)` | `GemEast_Identity` 左向光／中心／右背光 | `(-0.703..+0.707)` | `0.880 / 0.558 / 0.080` | **`(241)` / `(197)` / `(80)`** | 原向对照梯度 |
| `(384, 132)` / `(384, 116)` / `(384, 99)` | `GemNorth_FlipY` 下向光／中心／上背光 | `(0, -0.707..+0.703)` | `0.880 / 0.562 / 0.080` | **`(241)` / `(198)` / `(80)`** | 验证 `flip_y` 翻转 `B_world = (0,-1,0)` |
| `(384, 227)` / `(384, 244)` / `(384, 260)` | `GemSouth_Rot90` 上向光／中心／下背光 | `(0, +0.707..-0.703)` | `0.880 / 0.558 / 0.080` | **`(241)` / `(197)` / `(80)`** | 原 `+X_ts` 旋至世界 `+Y` 正对上方点光 |

#### 表 4-2：场景 2 `MixedOrder.mscene.ron`（混合材质三明治保序与 UI Overlay 隔离）

同场景 1 光源（`inner_radius = 4.0`），按 `order_in_layer` 依次叠放：`0: BottomNormalGem` `(0, 0)` 白法线精灵 -> `1: MidTranslucentFlat` `(+0.75, 0)` 半透绿 `(0, 1, 0, 0.5)` 未配对 `Sliced` `[2.25, 1.5]` -> `2: TopNormalGem` `(+1.5, -0.5)` 不透明红 `(1, 0, 0, 1)` 法线精灵 -> `Foreground 0: TopUnlitBadge` `(+2.0, -0.5)` 洋红 `Unlit` `[0.75, 0.75]` -> `ScreenSpaceOverlay: HudTitleText` 左上纯青 `"NORMAL 2D"`。

| 采样像素 `(x, y)` | 交叠栈（由底至顶） | 预期 sRGB `(R, G, B)` | 严格画家序与受光隔离断言 |
| --- | --- | --- | --- |
| `(300, 180)` | 仅 `BottomNormalGem` 左暗面 | **`(80, 80, 80)`** | 底层法线精灵未遮挡暗部基准 |
| `(324, 180)` | `BottomNormalGem` 中心核 + `MidTranslucentFlat(α=0.5)` | **`(147, 222, 147)`** | 若法线精灵被错误拆 Pass 延后，此处绿色将被灰白覆盖 |
| `(332, 180)` | `BottomNormalGem` 右亮面 + `MidTranslucentFlat(α=0.5)` | **`(177, 241, 177)`** | 半透平面 `Lit` 层正确混合在底层法线高光之上 |
| `(356, 160)` | 黑底 + 仅 `MidTranslucentFlat(α=0.5)` | **`(0, 177, 0)`** | 未配对平面 `Lit` 精灵独立读取 `E_flat = 0.88` |
| `(364, 196)` | `MidTranslucentFlat(α=0.5)` + **`TopNormalGem(红, α=1)`** | **`(229, 0, 0)`** | **`G == 0`**！若平面精灵被延后，此处 `G` 必漏绿；与 `(324, 180)` 联合锁死唯一正确画家序 |
| `(384, 196)` | `TopNormalGem` + `TopUnlitBadge(洋红, Unlit)` | **`(255, 0, 255)`** | 顶层 `Unlit` 徽章绕过光照乘算 |
| `[16..216, 16..48]` | `HudCanvas` -> `HudTitleText` | 笔画峰值 **`(0, 255, 255)`** | 开关全部 `Light2D` 前后该 UI 区域 RGBA 字节 **0 LSB 恒等** |

#### 表 4-3：场景 3 `ScaleAndShadow.mscene.ron` 与场景 4 `AtlasFallbackCompat.mscene.ron`

- **场景 3**（点光 `(+2.0, 0.0, height = 1.5)`，`inner_radius = 6.5, shadows_enabled = true, shadow_strength = 1.0`；`ShadowWall` 位于 `(0, 0)` 尺寸 `[1.0, 2.0]`，`self_shadows = false`）：
  - `GemScaleZero` `(+2.0, +2.5)` `normal_scale = 0.0`：中心 `(384, 100)` 与背光面 `(384, 83)` 均为 **`(241, 241, 241)`**（严格退化 `E_flat = 0.88`）；
  - `GemScaleHalf` `(+4.5, 0.0)` `normal_scale = 0.5`：向光 `(447, 180) = (236, 236, 236)`、中心 `(464, 180) = (216, 216, 216)`、背光 `(480, 180) = (184, 184, 184)`；
  - `GemScaleDouble` `(+2.0, -2.5)` `normal_scale = 2.0`：向光 `(384, 243) = (239, 239, 239)`、中心 `(384, 260) = (186, 186, 186)`、侧翼 `(367, 260) = (104, 104, 104)`、背光 `(384, 276) = (80, 80, 80)`；
  - `ShadowWall` `(320, 180) = (0, 0, 241)`；本影内 `ShadowedGem` `(-3.0, 0.0)` 右向光面 `(240, 180)`、中心 `(224, 180)`、左背光面 `(207, 180)` **三处全部精确为 `(80, 80, 80)`**（证明模板本影内 `B0..B2` 完全归零，零残余高光）。
- **场景 4**（点光 `(0.0, 0.0, height = 0.50)` 低仰角，`inner_radius = 5.0`）：
  - 图集双页 `AtlasGem` `(-2.0, 0.0)`：内侧向光 `(272, 180) = (231, 231, 231)`、中心 `(256, 180) = (143, 143, 143)`、外侧背光 `(239, 180) = (80, 80, 80)`；
  - 独立散图 `ScatterGem` `(+2.0, 0.0)`：内侧向光 `(367, 180) = (230, 230, 230)`、中心 `(383, 180) = (143, 143, 143)`、外侧背光 `(400, 180) = (80, 80, 80)`；
  - 未配对 `LegacyFlatFloor` `(0.0, -2.5)`：`(320, 260) = (241, 241, 241)`。

#### 表 4-4：图集重烘焙四阶段与法线资源失效／异尺寸隔离副本验收

1. **图集四阶段交叉一致性**：依次在 **A（未 `cook` 散图）** -> **B（`me-cli cook` `padding_px = 2` 双页图集）** -> **C（改 `padding_px = 8` 重烘焙）** -> **D（删除 `page-01.mcook` 线性页触发 `SourceFallback`）** 下双端抓图，全部采样点跨阶段逐通道差 **`<= ±1 LSB`**，透明边 `(289, 149)` 恒为 `(0, 0, 0)`。
2. **异常隔离副本平面回退**（基于 `FlipRotation.mscene.ron` 12 个斜面与中心采样点）：
   - **`missing-normal`**（删除副本内 `BevelGem_n.png`）：双端正常启动退出（Exit `0`），输出唯一 `1` 条 `[SpriteNormalMissing]`，全部 12 个采样点 **100% 输出 `(241, 241, 241)`**（0 LSB 方差），主精灵严禁变洋红块；
   - **`mismatch-size`**（将副本内 `BevelGem_n.png` 替换为填充 `[255, 0, 128, 255]` 的 **`32×16`** 异尺寸 PNG）：双端正常退出，输出唯一 `1` 条 `[SpriteNormalSizeMismatch]`，全部 12 个采样点 **100% 输出 `(241, 241, 241)`**（零拉伸、零越界）；
   - **`srgb-fix-now`**（将副本内 `BevelGem_n.png.meta` 设为 `srgb: true`）：初始输出 `[SpriteNormalColorSpaceMismatch]` 且 12 点全为 `(241, 241, 241)`；在 Editor 点击 `"Btn_SpriteNormalFixLinear"` 后保留原 GUID 改回 `srgb: false`，当帧恢复 `(241 / 198 / 80)` 向光梯度且 `scene_dirty == false`。

### 4.3 双端无窗口复现与旧 `Light2D` 零回归 PowerShell 脚本

临时验证产物统一写入 `tmp/docs-artifacts/testing-batches/sprite-normal-lighting-2d/`（严禁写入 `docs/`）：

```powershell
$ErrorActionPreference = 'Stop'
$base = 'tmp/docs-artifacts/testing-batches/sprite-normal-lighting-2d'
$run = Join-Path $base ([guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Force -Path $run | Out-Null

function Invoke-CheckedNative {
    param([string]$Exe, [string[]]$Arguments)
    & $Exe @Arguments 2>&1
    if ($LASTEXITCODE -ne 0) { throw "$Exe exited with code $LASTEXITCODE" }
}

Invoke-CheckedNative -Exe 'python' -Arguments @('scripts/check-arch.py')
Invoke-CheckedNative -Exe 'npm.cmd' -Arguments @('run', 'check:asset-meta')
Invoke-CheckedNative -Exe 'cargo' -Arguments @('build','--locked','--release','-p','me-cli','-p','me-editor','-p','me-player')

$cli = '.\target\release\me-cli.exe'
$editor = '.\target\release\me-editor.exe'
$player = '.\target\release\me-player.exe'
Get-FileHash -Algorithm SHA256 $cli, $editor, $player | Tee-Object -FilePath "$run/hashes.txt"

# 1. Editor 无窗口全链路校验（存档兼容、单事务撤销、Play/Stop 恢复、四场景真值、图集四阶段及三类异常回退）
Invoke-CheckedNative -Exe $editor -Arguments @('--nographics','--verify-sprite-normal-2d',"$run/editor") |
    Tee-Object -FilePath "$run/editor.log"

$sceneRoot = 'assets/sprite-normal-lighting-2d/scenes'
function Capture-Normal2D {
    param([string]$Proj, [string]$Scene, [string]$Tag)
    $png = "$run/$Tag.png"
    Invoke-CheckedNative -Exe $player -Arguments @(
        '--project', $Proj, '--scene', "$sceneRoot/$Scene.mscene.ron",
        '--width', '640', '--height', '360', '--headless-capture', $png
    ) | Tee-Object -FilePath "$run/$Tag.log"
    if (-not (Test-Path -LiteralPath $png -PathType Leaf)) { throw "Missing capture $png" }
}

# 2. Player 散图 -> pad=2 图集烘焙 -> pad=8 重烘焙 -> 删线性页回退 + 缺失/异尺寸隔离回退
foreach ($s in 'FlipRotation','MixedOrder','ScaleAndShadow','AtlasFallbackCompat') {
    Capture-Normal2D -Proj "$run/editor/project-scatter" -Scene $s -Tag "player-scatter-$s"
}
Invoke-CheckedNative -Exe $cli -Arguments @('cook', "$run/editor/project-pad2") | Tee-Object -FilePath "$run/cook-pad2.log"
foreach ($s in 'FlipRotation','MixedOrder','ScaleAndShadow','AtlasFallbackCompat') {
    Capture-Normal2D -Proj "$run/editor/project-pad2" -Scene $s -Tag "player-pad2-$s"
}
Invoke-CheckedNative -Exe $cli -Arguments @('cook', "$run/editor/project-pad8") | Tee-Object -FilePath "$run/cook-pad8.log"
Capture-Normal2D -Proj "$run/editor/project-pad8" -Scene 'FlipRotation' -Tag 'player-pad8-FlipRotation'
Capture-Normal2D -Proj "$run/editor/project-page-fallback" -Scene 'FlipRotation' -Tag 'player-page-fallback-FlipRotation'
Capture-Normal2D -Proj "$run/editor/missing-normal" -Scene 'FlipRotation' -Tag 'player-missing-normal'
Capture-Normal2D -Proj "$run/editor/mismatch-size" -Scene 'FlipRotation' -Tag 'player-mismatch-size'

# 3. 首版 Light2D 硬阴影与旧未配对图集像素相机零回归校验
Invoke-CheckedNative -Exe $editor -Arguments @('--nographics','--verify-lighting-2d',"$run/reg-lighting-2d")
Invoke-CheckedNative -Exe $player -Arguments @(
    '--project', '.', '--scene', 'assets/lighting-2d-mvp/scenes/Main.mscene.ron',
    '--width', '320', '--height', '180', '--headless-capture', "$run/reg-lighting-player.png"
)
Invoke-CheckedNative -Exe $player -Arguments @(
    '--project', '.', '--scene', 'assets/sprite-atlas-pixel-perfect/scenes/Main.mscene.ron',
    '--width', '1280', '--height', '720', '--headless-capture', "$run/reg-atlas-player.png"
)
```
