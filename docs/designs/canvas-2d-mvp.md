# 首个 Canvas 2D MVP 系统与样例规格书

- **任务编号**：`task_39487497`
- **所属分期**：[unity-capability-roadmap.md](unity-capability-roadmap.md) Phase 1（前置依赖 Phase 0 场景路径与输入底座收敛）
- **锁定样例目录**：`assets/canvas-2d-mvp/`
- **锁定主场景路径**：`assets/canvas-2d-mvp/scenes/Main.mscene.ron`（伴生 `Main.mscene.ron.meta`）
- **架构合规基线**：`scripts/check-arch.py`（`me-gpu / me-ui / me-asset / me-platform` 物理零 ECS，热路径零 `serde_json`，单文件 `<= 600` 行）

---

## 1. 范围定义与模块职责切分

### 1.1 锁定范围（In-Scope）

首版 Canvas 2D MVP 锁定以下六项端到端闭环能力：

1. **正交相机（Orthographic Camera）**：支持 `Orthographic` 投影、`orthographic_size` 半高控制、`SolidColor` 清屏及 Scene 视口 `2D` 正交网格/视锥线框联动。
2. **精灵排序（Sprite Rendering & Sorting）**：支持 `.meta` `Sprite` 导入参数（`PPU`、`pivot`、`filter_mode`）、贴图批次渲染及按 `(SortingLayer, order_in_layer, world_z, hierarchy_order)` 四元组稳定排序。
3. **屏幕空间画布（Screen Space - Overlay Canvas）**：支持 `UiCanvas`（`ScreenSpaceOverlay`）与 `CanvasScaler`（`ConstantPixelSize` / `ScaleWithScreenSize`）。
4. **图片控件（`UiImage`）**：支持纯色/圆角矩形、贴图 `Sprite`、`preserve_aspect` 等比保持、`clip_children` 裁剪与 `raycast_target` 开关。
5. **文本控件（`UiText`）**：复用 `me-ui::TextEngine`（`cosmic-text`）支持中英混排、字号、行高、颜色、九向对齐与父级裁剪。
6. **可点击按钮（`UiButton`）**：支持 `Normal / Hovered / Pressed / Disabled` 四态着色、标准“同框按下并释放”指针状态机、内置声明式动作与脚本回调事件桥。

### 1.2 明确排除项（Out-of-Scope，归入 Phase 2）

- `ScreenSpaceCamera` 与 `WorldSpace` 渲染模式画布。
- UI 节点的非零 Z 轴旋转布局与旋转矩形射线命中（MVP 锁定轴对齐矩形 `RectTransform`）。
- 复合控件（`ScrollRect`、`InputField`、`Slider`、`Toggle`、`Dropdown`）与自动布局容器（`Horizontal / Vertical / GridLayoutGroup`）。
- `SpriteAtlas` 自动合图、`DrawMode::{Sliced, Tiled}`、`Tilemap` 与 2D 动态光照。

### 1.3 工作区模块落位（100% 满足 `check-arch.py`）

| Crate | ECS 依赖权限 | MVP 新增职责与文件拆分约束 |
| --- | --- | --- |
| `me-asset` | **禁止** | 在 `meta.rs` 增加 `ImporterKind::Sprite` 与 `SpriteImportSettings`；在 `cooker.rs` 实现未压缩 `Rgba8Srgb` 直通烘焙（避免小尺寸 UI/像素图受 BC7 4×4 块损失）。 |
| `me-gpu` | **禁止** | 为 `BindlessTextureTable` 增加 `NearestClamp` 与 `LinearClamp` 采样器；新增/升级多通道保序批次渲染器（支持世界 `view_proj` 精灵批次与屏幕空间 Solid/Sprite/Glyph 同流保序批次，使用独立缓冲或动态偏移消除同帧多次 `render()` 覆盖）。 |
| `me-ui` | **禁止** | 新增 `rect_layout.rs` 实现纯数学 `RectTransformSpec` 与 `CanvasScaleSpec` 求解器；扩展命中路由器支持 `raycast_target`、`clip_rect` 交集及按下-释放完整状态机。 |
| `me-render` | 允许 | 扩展 `Camera3D` 支持 `CameraProjection::Orthographic`、`orthographic_size`、`CameraClearFlags`；过滤 `SceneActive(false)`；新增 `sprite_pass.rs` 执行 2D 精灵提取与稳定排序绘制。 |
| `me-scene` | 允许 | 升级 `SceneAsset` 至 `schema_version = 3`；在 `EntityRecord` 增加 `sibling_index` 及可选 2D/UI 序列化结构（全部标注 `#[serde(default)]`，资产引用统一存 `AssetGuid` + 相对路径）。 |
| `me-ui-bridge` | 允许 | 实现 `GameUiBridgePlugin`：注册 `UiCanvas / CanvasScaler / RectTransform / UiImage / UiText / UiButton` 组件，每帧执行层级提取、布局求解、命中测试、事件派发与 GPU 绘制数据包生成。 |
| `me-editor` | 允许 | 新增 `2D Object` / `UI` 创建菜单、组件检视器、Scene 视口 `XY` 平面网格、`RectTool`（快捷键 `T`）、原地场景保存及 Play 态 `Game` 视口输入转发。 |
| `me-player` | 允许 | 接入 `me-scene / me-asset / me-platform / me-ui-bridge / me-script`，支持 `--project`、`--scene`、`--width`、`--height`、`--headless-capture` 与 `--simulate-click` 参数。 |

---

## 2. 坐标系、锚点与参考分辨率数学规范

### 2.1 三级空间坐标约定

系统严格区分三个坐标空间，严禁混用轴向：

1. **世界空间（World Space，用于相机与 `SpriteRenderer`）**：
   - 采用右手笛卡尔坐标系：`+X` 向右，`+Y` 向上，`+Z` 指向屏幕外。
   - 默认 2D 相机旋转为 `Quat::IDENTITY`（`[0, 0, 0, 1]`），从 `Z > 0`（默认 `Z = +10.0`）沿 **`-Z`** 方向正交观察 `XY` 平面（与 `crates/me-render/src/extract.rs:408` 及 `crates/me-editor/src/scene_camera.rs:19` 完全一致）。
   - 长度换算：`1.0` 世界单位对应 `pixels_per_unit`（默认 `100.0`）源纹理像素。

2. **画布参考空间（Canvas Reference Space，用于 `RectTransform`）**：
   - 2D 笛卡尔坐标系：原点 `(0.0, 0.0)` 位于画布**左下角**，`+X` 向右，`+Y` **向上**。
   - 根画布逻辑尺寸记为 $(W_c, H_c)$，由 `CanvasScaler` 根据目标视口尺寸实时求得。

3. **物理视口与渲染目标空间（Viewport & RenderTarget Pixel Space，用于光标与光栅化）**：
   - 原点 `(0.0, 0.0)` 位于**左上角**，`+X` 向右，`+Y` **向下**（与 `winit` 光标事件、`SdfUiRenderer`、`UiTextRenderer` 一致）。
   - 设游戏画面在窗口内的显示槽位矩形为 $V = (V_x, V_y, V_w, V_h)$（在独立 `me-player` 窗口中 $V = (0, 0, W_{\text{win}}, H_{\text{win}})$；在 `me-editor` 中为 `Game` 面板经宽高比信箱裁切后的 `ViewportSlot { view_id: 2 }` 矩形）。
   - 设游戏视图离屏渲染目标（RT）像素分辨率为 $(T_w, T_h)$（在 `me-editor` 开启 `render_scale = 1.25` 时，$T_w = \text{round}(V_w \cdot 1.25),\; T_h = \text{round}(V_h \cdot 1.25)$；在 `me-player` 中 $T_w = V_w,\; T_h = V_h$）。

### 2.2 正交相机投影与精灵几何变换公式

1. **正交视锥边界**：
   给定激活相机 `orthographic_size`（记为 $s_o$）、`near`、`far` 与目标宽高比 $A = \max(0.05,\; T_w / \max(1.0, T_h))$：
   $$h = \max(0.01,\; s_o), \quad w = h \cdot A$$
   使用 `glam::camera::rh::proj::directx::orthographic(-w, +w, -h, +h, near, far)` 构建投影矩阵（NDC 深度范围 $[0, 1]$）。

2. **Sprite 局部顶点生成**：
   设源图裁剪矩形宽高为 $(px_w, px_h)$，导入参数 `ppu` $= \max(1.0, \text{pixels\_per\_unit})$，归一化轴心 `pivot` $= (p_x, p_y) \in [0, 1]^2$（`(0,0)` 为贴图左下角，`(0.5, 0.5)` 为贴图中心）：
   $$W_s = \frac{px_w}{\text{ppu}}, \quad H_s = \frac{px_h}{\text{ppu}}$$
   局部空间四角坐标（`Z = 0.0`）为：
   $$x_{\min} = -p_x \cdot W_s, \quad x_{\max} = (1.0 - p_x) \cdot W_s, \quad y_{\min} = -p_y \cdot H_s, \quad y_{\max} = (1.0 - p_y) \cdot H_s$$
   顶点乘实体 `WorldTransform` 变换至世界空间；当 `flip_x == true` 时水平翻转 UV $(u_0 \leftrightarrow u_1)$，当 `flip_y == true` 时垂直翻转 UV $(v_0 \leftrightarrow v_1)$（采样坐标遵守 WGPU 纹理左上角 `(0,0)` 约定）。

### 2.3 参考分辨率与 `CanvasScaler` 求解公式

对输入尺寸执行下界保护：$V'_w = \max(1.0, V_w),\; V'_h = \max(1.0, V_h)$。

1. **`ConstantPixelSize` 模式**：
   给定缩放系数 $k = \text{clamp}(\text{scale\_factor},\; 0.01,\; 100.0)$，窗口 DPI 缩放系数 $d = \max(0.5,\; \text{window\_dpi\_scale})$：
   $$s_{\text{eff}} = k \cdot d, \quad W_c = \frac{V'_w}{s_{\text{eff}}}, \quad H_c = \frac{V'_h}{s_{\text{eff}}}$$

2. **`ScaleWithScreenSize` 模式（MVP 样例默认模式）**：
   给定参考分辨率 $R_w = \max(1.0, \text{ref\_res}_x)$、$R_h = \max(1.0, \text{ref\_res}_y)$ 与对数匹配权重 $m = \text{clamp}(\text{match\_width\_or\_height},\; 0.0,\; 1.0)$：
   $$s_{\text{eff}} = 2^{(1 - m) \cdot \log_2(V'_w / R_w) + m \cdot \log_2(V'_h / R_h)} = \left(\frac{V'_w}{R_w}\right)^{1 - m} \cdot \left(\frac{V'_h}{R_h}\right)^{m}$$
   $$W_c = \frac{V'_w}{s_{\text{eff}}}, \quad H_c = \frac{V'_h}{s_{\text{eff}}}$$
   - **关键性质**：由于 $W_c$ 与 $H_c$ 仅取决于宽高比与参考分辨率（例如在任意 `16:9` 分辨率 `1280×720`、`1920×1080`、`2560×1440` 或 `1.25x` 超采样 RT 下，当参考分辨率为 `1920×1080` 时恒有 $(W_c, H_c) = (1920.0, 1080.0)$），Editor 超采样视口、`--viewport-only` 与 `me-player` 共享完全一致的画布逻辑坐标。

### 2.4 `RectTransform` 递归求解与像素映射方程

根 `UiCanvas` 节点的画布矩形定义为 $P_{\min} = (0.0, 0.0),\; P_{\max} = (W_c, H_c),\; P_{\text{size}} = (W_c, H_c)$。

对于任意子节点，设父节点已求得的画布矩形左下角为 $P_{\min} = (P_{\min x}, P_{\min y})$、尺寸为 $P_{\text{size}} = (P_w, P_h)$，子节点自身的 `RectTransform` 参数满足 `anchor_min` $\le$ `anchor_max`（若输入 `anchor_min` $>$ `anchor_max`，求解前逐分量执行 `anchor_max = anchor_max.max(anchor_min)` 钳制）：

1. **计算父内锚框（Anchor Box）**：
   $$A_{\min} = P_{\min} + \text{anchor\_min} \odot P_{\text{size}}, \quad A_{\max} = P_{\min} + \text{anchor\_max} \odot P_{\text{size}}$$
   $$A_{\text{size}} = A_{\max} - A_{\min}$$

2. **计算节点最终逻辑尺寸与左下/右上边界**：
   $$S_{\text{raw}} = A_{\text{size}} + \text{size\_delta}, \quad S = (\max(0.0, S_{\text{raw}, x}),\; \max(0.0, S_{\text{raw}, y}))$$
   $$O_{\text{ref}} = A_{\min} + \text{pivot} \odot A_{\text{size}}$$
   $$C_{\text{pivot}} = O_{\text{ref}} + \text{anchored\_position}$$
   $$R_{\min} = C_{\text{pivot}} - \text{pivot} \odot S, \quad R_{\max} = R_{\min} + S$$
   - **点锚退化验证**：当 `anchor_min == anchor_max` 时，$A_{\text{size}} = (0, 0)$，尺寸直接等于 `size_delta`，$C_{\text{pivot}}$ 即为距锚点偏移 `anchored_position` 的轴心位置。
   - **全拉伸退化验证**：当 `anchor_min = (0, 0)`、`anchor_max = (1, 1)`、`pivot = (0.5, 0.5)` 时，若设左/下/右/上内边距为 $(L, B, R, T)$，则对应 `size_delta = (-(L+R), -(B+T))`、`anchored_position = (0.5(L-R), 0.5(B-T))`，代入上式精确得到 $R_{\min} = P_{\min} + (L, B),\; R_{\max} = P_{\max} - (R, T)$，与 Unity uGUI 完全等价。

3. **画布矩形（Y-up）至离屏 RT 像素矩形（左上角原点，Y-down）的正向转换**：
   $$X_{\text{px}} = R_{\min x} \cdot \frac{T_w}{W_c}, \quad Y_{\text{px}} = (H_c - R_{\max y}) \cdot \frac{T_h}{H_c}$$
   $$W_{\text{px}} = (R_{\max x} - R_{\min x}) \cdot \frac{T_w}{W_c}, \quad H_{\text{px}} = (R_{\max y} - R_{\min y}) \cdot \frac{T_h}{H_c}$$

4. **窗口物理光标 $(C_x, C_y)$ 至画布参考坐标 $(U_x, U_y)$ 的逆向转换**：
   $$u = \frac{C_x - V_x}{V'_w}, \quad v = 1.0 - \frac{C_y - V_y}{V'_h}$$
   - **视口外裁剪规则**：仅当 $0.0 \le u < 1.0$ 且 $0.0 \le v < 1.0$ 时光标有效，此时画布坐标为 $(U_x, U_y) = (u \cdot W_c,\; v \cdot H_c)$；若光标落在 `Game` 面板信箱黑边或其它编辑器面板上（$u \notin [0,1)$ 或 $v \notin [0,1)$），所有游戏 Canvas 节点视为未悬停。

### 2.5 标准锚点预设矩阵（Inspector 快捷预设）

| 预设名称 | `anchor_min` | `anchor_max` | 默认建议 `pivot` | 典型用途 |
| --- | --- | --- | --- | --- |
| `TopLeft` | `(0.0, 1.0)` | `(0.0, 1.0)` | `(0.0, 1.0)` | 左上角头像、状态横幅 |
| `TopCenter` | `(0.5, 1.0)` | `(0.5, 1.0)` | `(0.5, 1.0)` | 顶部波次/倒计时栏 |
| `TopRight` | `(1.0, 1.0)` | `(1.0, 1.0)` | `(1.0, 1.0)` | 右上角小地图、设置图标 |
| `MiddleCenter` | `(0.5, 0.5)` | `(0.5, 0.5)` | `(0.5, 0.5)` | 居中弹窗、准星 |
| `BottomLeft` | `(0.0, 0.0)` | `(0.0, 0.0)` | `(0.0, 0.0)` | 左下角技能栏/虚拟摇杆 |
| `BottomCenter` | `(0.5, 0.0)` | `(0.5, 0.0)` | `(0.5, 0.0)` | 底部主操作按钮、经验条 |
| `BottomRight` | `(1.0, 0.0)` | `(1.0, 0.0)` | `(1.0, 0.0)` | 右下角确认/攻击按钮 |
| `StretchHorizontalTop` | `(0.0, 1.0)` | `(1.0, 1.0)` | `(0.5, 1.0)` | 顶栏全宽自适应通栏 |
| `StretchAll` | `(0.0, 0.0)` | `(1.0, 1.0)` | `(0.5, 0.5)` | 按钮内嵌全充满文本、全屏遮罩 |

---

## 3. 组件数据契约与默认值规范

### 3.1 正交相机扩展（`me-render::Camera3D`）

| 字段 | 类型 | 默认值 | 约束与兼容说明 |
| --- | --- | --- | --- |
| `projection` | `CameraProjection` (`Perspective` \| `Orthographic`) | `Perspective` | 旧场景缺省时反序列化为 `Perspective`。 |
| `fov_y_degrees` | `f32` | `60.0` | 仅 `Perspective` 生效，钳制 `[15.0, 140.0]`。 |
| `orthographic_size` | `f32` | `5.0` | 仅 `Orthographic` 生效，表示视口半高世界单位，钳制 `[0.01, 10000.0]`。 |
| `clear_flags` | `CameraClearFlags` (`Skybox` \| `SolidColor`) | `Skybox`（2D 相机模板默认 `SolidColor`） | `SolidColor` 使用 `clear_color` 清屏，不采样 HDRI 天空盒。 |
| `near` / `far` | `f32` / `f32` | `0.1` / `500.0`（2D 模板 `0.1` / `100.0`） | 保证 `far >= near + 0.01`。 |
| `clear_color` | `[f32; 4]` | `[0.06, 0.08, 0.12, 1.0]` | 标准 sRGB 颜色空间，片元/清屏写入线性化转换。 |
| `active` | `bool` | `true` | 仅当 `active && entity_hierarchy_active` 时参与主相机竞选。 |

### 3.2 `Sprite` 导入配置与 `SpriteRenderer`

1. **`.meta` 侧车扩展（`SpriteImportSettings`）**：
   - `pixels_per_unit: f32`（默认 `100.0`）
   - `pivot: [f32; 2]`（默认 `[0.5, 0.5]`）
   - `border: [f32; 4]`（左、下、右、上像素边距，默认 `[0.0; 4]`，为 Phase 2 九宫切片预留）
   - `filter_mode: SpriteFilterMode`（`Linear` 默认 \| `Nearest` 点采样）
   - `srgb: bool`（默认 `true`）

2. **内置 `SortingLayer` 优先级表（按 `rank: i32` 升序排列）**：
   - `Background` (`rank = -100`) → `Default` (`rank = 0`) → `Gameplay` (`rank = 100`) → `Foreground` (`rank = 200`) → `Overlay2D` (`rank = 300`)。

3. **`SpriteRenderer` 组件字段**：
   - `enabled: bool`（默认 `true`）
   - `sprite_guid: Option<AssetGuid>` + `sprite_path: String`（当为 `None` 时回退使用 `BindlessTextureTable` 槽位 `0` 的 `1×1` 纯白贴图，按 `1.0 × 1.0` 世界单位渲染纯色方块）
   - `color: [f32; 4]`（sRGB 乘算着色，默认 `[1.0, 1.0, 1.0, 1.0]`）
   - `flip_x: bool` / `flip_y: bool`（默认 `false`）
   - `sorting_layer: String`（默认 `"Default"`，未知名称回退按 `rank = 0` 处理并记录一次警告）
   - `order_in_layer: i32`（默认 `0`，允许任意负值或正值）

### 3.3 Canvas 与三大核心 UI 组件

1. **`UiCanvas` + `CanvasScaler`（挂载在画布根实体）**：
   - `render_mode: CanvasRenderMode`（MVP 仅启用 `ScreenSpaceOverlay`）
   - `sorting_order: i32`（多画布叠放顺序，默认 `0`，越大越靠上）
   - `pixel_perfect: bool`（默认 `true`，光栅化前将最终像素矩形四舍五入至整数像素防止文字发虚）
   - `scale_mode: CanvasScaleMode`（`ScaleWithScreenSize` 默认 \| `ConstantPixelSize`）
   - `reference_resolution: [f32; 2]`（默认 `[1920.0, 1080.0]`）
   - `match_width_or_height: f32`（默认 `0.5`）
   - `scale_factor: f32`（默认 `1.0`）

2. **`RectTransform`（所有 Canvas 及其后代实体必选组件）**：
   - `anchor_min: [f32; 2]`（默认 `[0.5, 0.5]`）
   - `anchor_max: [f32; 2]`（默认 `[0.5, 0.5]`）
   - `pivot: [f32; 2]`（默认 `[0.5, 0.5]`）
   - `anchored_position: [f32; 2]`（默认 `[0.0, 0.0]`）
   - `size_delta: [f32; 2]`（默认 `[100.0, 100.0]`；根 `UiCanvas` 实体自身的 `RectTransform` 由视口只读驱动，Inspector 显示置灰计算结果）

3. **`UiImage`**：
   - `sprite_guid: Option<AssetGuid>` + `sprite_path: String`（`None` 时渲染纯色/圆角矩形）
   - `color: [f32; 4]`（sRGB，默认 `[1.0, 1.0, 1.0, 1.0]`）
   - `preserve_aspect: bool`（默认 `false`；为 `true` 时在计算所得 `RectTransform` 矩形内按源 Sprite 宽高比居中内接缩放，不拉伸变形）
   - `corner_radius: f32`（画布逻辑单位圆角半径，默认 `0.0`，乘 `T_h / H_c` 转像素）
   - `clip_children: bool`（默认 `false`；为 `true` 时将自身像素边界求交推入后代绘制与命中裁剪栈）
   - `raycast_target: bool`（默认 **`true`**）

4. **`UiText`**：
   - `text: String`（默认 `"New Text"`）
   - `font_size: f32`（画布参考字号，默认 `24.0`，按 `s_eff * (T_h / V_h)` 缩放光栅化）
   - `line_height_scale: f32`（默认 `1.3`）
   - `color: [f32; 4]`（sRGB，默认 `[0.95, 0.96, 0.98, 1.0]`）
   - `h_align: UiTextAlignH`（`Left` \| `Center` \| `Right`，默认 `Left`）
   - `v_align: UiTextAlignV`（`Top` \| `Middle` \| `Bottom`，默认 `Middle`）
   - `wrap: bool`（默认 `true`）
   - `raycast_target: bool`（默认 **`false`**，防止遮挡父级按钮点击）

5. **`UiButton`**：
   - `interactable: bool`（默认 `true`）
   - `normal_color: [f32; 4]`（默认 `[1.0, 1.0, 1.0, 1.0]`，与同实体 `UiImage.color` 相乘）
   - `hovered_color: [f32; 4]`（默认 `[0.92, 0.95, 1.0, 1.0]`）
   - `pressed_color: [f32; 4]`（默认 `[0.76, 0.80, 0.88, 1.0]`）
   - `disabled_color: [f32; 4]`（默认 `[0.55, 0.55, 0.58, 0.65]`）
   - `on_click: ButtonClickBinding`：
     - `None`
     - `SetText { target_name: String, template: String }`
     - `ToggleEntityActive { target_name: String }`
     - `DemoCounterAndSwapSpriteOrder { counter_text_name: String, sprite_entity_name: String, alt_order: i32 }`（专供无外部脚本依赖的确定性验收及 MVP 样例开箱闭环）
     - `ScriptCallback { fn_name: String }`（当 `ScriptHost.enabled == true` 时调用 `globalThis[fn_name](entityLo, entityHi, clickCount)`）

---

## 4. 绘制顺序、单流合批与命中测试规范

### 4.1 帧级渲染管线顺序（Back-to-Front）

```mermaid
flowchart LR
    CAM["1. 相机激活判定与清屏"] --> BRANCH{"场景是否含激活 MeshRenderer<br/>或 Perspective 相机?"}
    BRANCH -->|"是 (3D 或 3D+2D 混合)"| URP["3D URP 7-Pass 管线<br/>Shadow -> PBR -> SSAO -> Bloom -> AgX -> CAS/FXAA"]
    BRANCH -->|"否 (纯 2D 正交路径)"| CLEAR2D["直接按 sRGB ClearColor 清屏目标 RT<br/>(旁路 SSAO 与 AgX 防偏色)"]
    URP --> SPR["2. 世界空间 SpritePass<br/>四元组稳定排序批次提交"]
    CLEAR2D --> SPR
    SPR --> CANVAS["3. ScreenSpaceOverlay CanvasPass<br/>单流保序合批 (Rect/Sprite/Glyph)"]
    CANVAS --> OUT["输出至 Game 离屏 RT 或 Player Swapchain"]
```

- **统一输出目标**：`CanvasOverlayPass` 直接绘制到当前游戏视图的目标纹理 `out_id` 中。因此 `me-editor` 的 `Game` 视口、`me-editor --capture-editor --viewport-only`、`me-agent` 的 `render.capture` 与 `me-player` 共享同一套合成结果，且在编辑器中天然受 `ViewportSlot` 矩形限制，绝不会越界污染 `Hierarchy` 或 `Inspector` 面板。

### 4.2 世界空间精灵稳定排序规则

对所有满足“自身及全部祖先 `SceneActive(true)` 且 `SpriteRenderer.enabled == true`”的实体，按以下四元组**严格升序**排列（靠后者后画，覆盖在前者之上）：

$$\text{SortKey}(e) = \big(\text{layer\_rank}(e),\; \text{order\_in\_layer}(e),\; \text{z\_key}(e),\; \text{preorder\_index}(e)\big)$$

1. `layer_rank: i32`：`SortingLayer` 优先级（优先级最高：`Foreground(200)` 永远盖在 `Gameplay(100)` 之上，即使 `Foreground` 的 `order_in_layer` 为负数）。
2. `order_in_layer: i32`：同层内显式次序（较大值盖在较小值之上）。
3. `z_key: i32`：世界空间 `Z` 坐标量化值 $\text{round}(\text{world\_z} \cdot 10^4)$（因相机位于 `+Z` 朝 `-Z` 观察，`world_z` 越大离相机越近，越晚绘制）。
4. `preorder_index: u32`：按场景根节点列表及子节点 `sibling_index` 升序遍历得到的确定性先序序号（彻底禁止使用运行期易变的 ECS Archetype 行号作为决胜键，保证保存重载前后遮挡关系 100% 恒定）。

### 4.3 Canvas 内部绘制顺序与单流合批（根除文字穿透）

1. **多画布排序**：按 `(UiCanvas.sorting_order: i32, canvas_preorder_index: u32)` 升序依次处理每个激活画布。
2. **单画布先序遍历（Pre-order DFS）**：同一父节点下的子节点严格按 `sibling_index: u32` 升序访问；父节点自身视觉图元先提交，子节点后提交，同级靠后兄弟覆盖靠前兄弟。
3. **统一图元流（Unified Canvas Batch）**：
   - 渲染器同时绑定 `@group(0)` 视口 Uniform、`@group(1)` `BindlessTextureTable`（含 LinearClamp / NearestClamp 采样器）与 `@group(2)` `GlyphAtlas`。
   - 每个实例携带 `primitive_kind`（`0 = SdfRoundedRect`、`1 = SpriteTexQuad`、`2 = GlyphTexQuad`）与继承求交后的像素 `clip_rect`。
   - 整张 Canvas 的圆角底板、贴图图标、按钮背景与 `UiText` 字形全部按 Pre-order DFS 写入**同一个实例数组**按序绘制，从根源消除“下层面板文字浮到上层弹窗之上”的分通道穿透缺陷。

### 4.4 命中测试与按钮指针状态机边界规则

1. **逆序射线投射（Reverse Pre-order DFS）**：
   - 按 `UiCanvas` 绘制逆序，在同一画布内按**后序逆向**（先测最深最靠后的子节点，再测靠前兄弟，最后测父节点）遍历。
   - **跳过条件**：
     - 节点或任一祖先 `SceneActive(false)` → 跳过整棵子树；
     - 节点存在有效继承裁剪框 `clip_rect` 且光标像素 $(C_{\text{rt},x}, C_{\text{rt},y})$ 不在 `clip_rect` 内 → 跳过当前节点；
     - 节点上不存在 `raycast_target == true` 的视觉组件（`UiImage` 或 `UiText`） → 跳过当前节点（但其子节点仍继续检测！）。
   - **命中终止与冒泡**：首个包含画布坐标 $(U_x, U_y)$ 且 `raycast_target == true` 的节点即为**射线阻塞节点** $H$（射线立即停止，不再穿透下层任何 UI）。随后从 $H$ 沿 `ParentEntity` 向上查找首个挂载 `UiButton` 的实体 $B$ 作为当前指针目标按钮（若无则为 `None`）。

2. **按钮四态与点击状态机（仅响应鼠标左键 `MouseButton::Left`）**：

| 场景 / 输入事件 | 预期状态转移与行为 |
| --- | --- |
| `interactable == false` | 恒定显示 `disabled_color`；若自身 `UiImage.raycast_target == true`，仍作为阻塞面拦截点击（**不穿透**到底层按钮），但不触发 `OnClick`。 |
| 光标移入按钮 $B$（无按下记录） | $B$ 进入 `Hovered`（显示 `hovered_color`）。 |
| 光标在按钮 $B$ 内按下左键 | 记录 `active_press_target = Some(B)`，$B$ 进入 `Pressed`（显示 `pressed_color`）。 |
| 按住左键期间将光标移出按钮 $B$ | `active_press_target` 保持为 `Some(B)`，但 $B$ 视觉退回 `Normal`（提示松开将取消），且移入的其它按钮 $B_2$ **不进入** `Hovered` 或 `Pressed`。 |
| 按住左键移出后又移回按钮 $B$ 内 | $B$ 重新恢复 `Pressed` 视觉状态。 |
| 左键释放时，当前命中按钮仍为 $B$（即 `hit_button == active_press_target`） | **触发一次 `B.on_click`**，清空 `active_press_target = None`，$B$ 转入 `Hovered`。 |
| 左键释放时，光标已在 $B$ 之外或视口之外 | **不触发 `on_click`**，清空 `active_press_target = None`，更新当前光标下按钮为 `Hovered`。 |
| 右键 / 中键点击、窗口失焦、进入 `Pause` 或退出 `Stop` | **不触发 `on_click`**，立即清空 `active_press_target = None` 与悬停状态。 |
| `me-editor` 处于非 Play 模式（编辑态）或 `is_paused == true` | `Game` 视口不运行 `UiButton` 交互状态机，避免编辑态误触游戏逻辑。 |

---

## 5. 场景保存、Play/Stop 与旧 3D 场景兼容规则

### 5.1 场景持久化（`SceneAsset` v3）与保存规则

1. **Schema 兼容升级**：
   - `SceneAsset.schema_version` 升级为 `3`；加载器同时兼容读取 `schema_version == 2` 的 `.mscene.ron` 与既有 `version == 2` 的只读 JSON `.mscene`。
   - `EntityRecord` 新增字段全部加 `#[serde(default)]`：
     - `pub sibling_index: u32`（显式持久化同级兄弟顺序，驱动 Hierarchy 面板展示、Sprite 同层决胜与 Canvas 绘制/命中次序）
     - `pub sprite: Option<SerializedSpriteRenderer>`
     - `pub rect_transform: Option<SerializedRectTransform>`
     - `pub ui_canvas: Option<SerializedUiCanvas>`
     - `pub ui_image: Option<SerializedUiImage>`
     - `pub ui_text: Option<SerializedUiText>`
     - `pub ui_button: Option<SerializedUiButton>`
   - `SerializedCamera3D` 新增 `#[serde(default)] pub projection`、`#[serde(default = "default_ortho_size")] pub orthographic_size`、`#[serde(default)] pub clear_flags`。
2. **原地保存修复**：
   - 当编辑器当前激活场景来源于 `assets/**/*.mscene.ron` 时，`File > Save Scene (Ctrl+S)` 通过临时文件写入后原子替换原路径，若缺失 `.meta` 则自动创建配对 `.meta`（保留既有 GUID），并清除标题栏脏标记 `*`。
   - 当当前场景为内存新建场景或只读内置 3D `.mscene` 示例时，保存到工程 `assets/scenes/<scene_name>.mscene.ron`（禁止继续硬编码写入 `.gitignore` 忽略的 `tmp/docs-artifacts/editor_saved.mscene.ron`）。

### 5.2 Play / Pause / Step / Stop 生命周期契约

1. **Enter Play（`Ctrl+P`）**：
   - 调用升级后的 `capture_scene_snapshot` 完整捕获含 2D/UI 组件与 `sibling_index` 的 `SceneAsset` v3 快照。
   - 清空 UI 路由器的悬停/按下瞬态与按钮运行期计数器。
   - 当用户在 Play 态左键点击 `Game` 面板内容区时，`FocusPanel::Game` 激活游戏输入捕获：鼠标位置、按键按下/释放同步写入 `app.world.resource_mut::<InputState>()`，同时屏蔽编辑器视口单键快捷键（`Q/W/E/R/T/F/Delete`）；按 `Esc`、点击其它面板或按 `Ctrl+P` 立即释放游戏输入焦点。
2. **Pause / Step（`Ctrl+Shift+P` / `Ctrl+Alt+P`）**：
   - `Pause` 冻结游戏逻辑与按钮点击响应，保持当前运行态画面可检视；`Step` 推进固定单帧 `dt` 并允许检视单步状态变化。
3. **Stop（再次按 `Ctrl+P` 或点击 Stop）**：
   - 销毁运行态世界实体，从 `edit_snapshot` 完整恢复全部实体、父子关系、`sibling_index`、正交相机参数、`SpriteRenderer` 排序值、`RectTransform`、`UiText` 原文与 `UiButton` 初始状态，并通过 `stable_id` 映射还原 Inspector 选中对象。

### 5.3 旧 3D 场景无损兼容五条硬规则

1. **相机默认透视**：缺少 `projection` 字段的既有 `.mscene` / `.mscene.ron` 相机一律按 `Perspective` + `Skybox` 加载，投影矩阵与清屏行为零变化。
2. **空 2D/UI 零开销旁路**：当场景中无激活 `SpriteRenderer` 时不提交 `SpritePass`；当场景中无激活 `UiCanvas` 时不执行 `GameUiBridge` 布局与 `CanvasOverlayPass`，`orca-bistro`、`orca-suntemple`、`pbr-showcase`、`pine-forest`、`abyssal-garden` 的 7-Pass URP PBR 输出逐像素一致。
3. **3D + HUD 混合叠加兼容**：在任意既有 3D 透视相机场景中新建 `GameObject > UI > Canvas`，3D URP 管线完整运行后在同一目标 RT 上叠加 `ScreenSpaceOverlay` Canvas，互不破坏深度缓冲与色调映射。
4. **编辑器工具自动切换**：选中仅含 `LocalTransform` 的 3D 实体时，Inspector 显示常规 `Transform` 面板并使用 3D `W/E/R` Gizmo；选中含 `RectTransform` 的 UI 实体时，Inspector 切换显示 `Rect Transform` 面板（锚点预设、PosX/PosY/Width/Height 或 Left/Top/Right/Bottom）并在 Scene 2D 视图展示 2D 矩形控制框。
5. **Play/Stop 向后兼容**：旧 3D 场景的 `RigidBody3D / Collider3D / AudioSource / TimelinePlayer / AnimatorController` Play/Stop 恢复逻辑保持不变。

---

## 6. 编辑器入口与首个锁定样例配置规范

### 6.1 新增编辑器可达入口

1. **顶栏 `GameObject` 与 Hierarchy 右键创建菜单**：
   - `2D Object ▸ Sprite`（新建带 `LocalTransform + SpriteRenderer` 的实体）。
   - `Camera ▸ Orthographic 2D Camera`（新建 `Z = 10.0`、`projection = Orthographic`、`orthographic_size = 5.0`、`clear_flags = SolidColor` 的相机实体）。
   - `UI ▸ Canvas`、`UI ▸ Panel`、`UI ▸ Image`、`UI ▸ Text`、`UI ▸ Button`：
     - **自动建画布规则**：若当前选中实体位于某个 `UiCanvas` 子树内，新 UI 控件直接作为选中实体的最后子节点（`sibling_index = max + 1`）挂入；若当前场景尚无 `UiCanvas` 或选中为非 UI 实体，自动先创建或复用根 `Canvas`（`ScreenSpaceOverlay` + `ScaleWithScreenSize 1920×1080`），再将新控件挂为该 `Canvas` 的子节点；新建 `Button` 时自动生成内嵌子节点 `Text (Label)`（`StretchAll` 锚点、`raycast_target = false`）。
2. **`Component` 菜单与 Inspector `+ Add Component`**：
   - `Rendering 2D ▸ Sprite Renderer`
   - `UI ▸ Canvas`、`UI ▸ Image`、`UI ▸ Text`、`UI ▸ Button`
3. **Scene 视口工具栏**：
   - 在 `Q/W/E/R` 旁新增 `T`（`GizmoMode::Rect`）：在 Scene `2D` 模式下显示根画布参考框（`1920×1080` 浅灰线框，按 `1 unit = 100 px` 映射为 `19.2 × 10.8` 预览框或独立 UI 编辑平面）及选中 `RectTransform` 的四角拖拽手柄与蓝青色锚点花瓣标记，拖拽修改通过 `TransactionLog` 支持 `Ctrl+Z / Ctrl+Y`。
4. **示例快速打开菜单**：
   - `File > Open Sample Scene > Canvas 2D MVP`（加载 `assets/canvas-2d-mvp/scenes/Main.mscene.ron` 并自动将 Scene 视口切入 `2D` 正交视角）。

### 6.2 锁定样例 `assets/canvas-2d-mvp/` 精确数值规范

#### 6.2.1 资产清单（全部配备 `.meta` 侧车并通过 `npm run check:asset-meta`）

```text
assets/canvas-2d-mvp/
├── README.md
├── scenes/
│   ├── Main.mscene.ron
│   └── Main.mscene.ron.meta
└── Textures/
    ├── bg_checker.png          (256×256, PPU=32, Filter=Nearest, 蓝灰棋盘底板 -> 8.0×8.0 世界单位)
    ├── bg_checker.png.meta
    ├── prop_crate.png          (160×160, PPU=100, Filter=Nearest, 琥珀橙木箱 #F59E0B -> 1.6×1.6 世界单位)
    ├── prop_crate.png.meta
    ├── hero_sentinel.png       (180×220, PPU=100, Filter=Linear, 青蓝守卫 #06B6D4 -> 1.8×2.2 世界单位)
    ├── hero_sentinel.png.meta
    ├── fg_shield_badge.png     (128×128, PPU=100, Filter=Linear, 金色徽章 #FACC15 -> 1.28×1.28 世界单位)
    └── fg_shield_badge.png.meta
```

#### 6.2.2 场景实体层级与精确初始参数表

| `stable_id` | 实体名称 | 父节点 / `sibling_index` | 挂载组件与精确初始数值 | 设计验证目的 |
| --- | --- | --- | --- | --- |
| `1` | `Main Camera 2D` | `None` / `0` | `LocalTransform`: `pos=(0.0, 0.0, 10.0)`, `rot=IDENTITY`, `scale=(1,1,1)`<br/>`Camera3D`: `projection=Orthographic`, `orthographic_size=5.0`, `near=0.1`, `far=100.0`, `clear_flags=SolidColor`, `clear_color=[0.08, 0.10, 0.15, 1.0]`, `active=true` | 验证正交视锥（16:9 下可视世界范围 `X ∈ [-8.89, +8.89]`, `Y ∈ [-5.0, +5.0]`）与纯色清屏 |
| `2` | `Sprite_BgBoard` | `None` / `1` | `LocalTransform`: `pos=(0.0, 0.0, 0.0)`<br/>`SpriteRenderer`: `sprite="bg_checker.png"`, `sorting_layer="Background"`, `order_in_layer=0`, `color=[1,1,1,1]` | 验证最底层 `Background` 精灵与点采样清晰度 |
| `3` | `Sprite_Crate` | `None` / `2` | `LocalTransform`: `pos=(-0.45, -0.25, 0.0)`<br/>`SpriteRenderer`: `sprite="prop_crate.png"`, `sorting_layer="Gameplay"`, `order_in_layer=1`, `color=[1,1,1,1]` | 初始与 `Sprite_Hero` 重叠且 `order_in_layer=1 < 5`，初始被角色遮挡在后方；点击 UI 按钮后切换至 `10` 跃升到角色前方 |
| `4` | `Sprite_Hero` | `None` / `3` | `LocalTransform`: `pos=(0.0, 0.0, 0.0)`<br/>`SpriteRenderer`: `sprite="hero_sentinel.png"`, `sorting_layer="Gameplay"`, `order_in_layer=5`, `color=[1,1,1,1]` | 验证同 `Gameplay` 层内 `order_in_layer=5 > 1` 覆盖木箱，同时被 `Foreground` 层遮挡 |
| `5` | `Sprite_FgBadge` | `None` / `4` | `LocalTransform`: `pos=(0.55, -0.65, 0.0)`<br/>`SpriteRenderer`: `sprite="fg_shield_badge.png"`, `sorting_layer="Foreground"`, `order_in_layer=-10`, `color=[1,1,1,1]` | 故意设 `order_in_layer=-10`，验证 `SortingLayer`（`Foreground > Gameplay`）优先级严格高于层内序号 |
| `10` | `HUD_Canvas` | `None` / `5` | `UiCanvas`: `ScreenSpaceOverlay`, `sorting_order=0`, `pixel_perfect=true`<br/>`CanvasScaler`: `ScaleWithScreenSize`, `ref_res=(1920.0, 1080.0)`, `match=0.5` | 验证屏幕空间覆盖层始终位于全部世界精灵之上，并随分辨率自适应缩放 |
| `11` | `TopLeft_HeaderCard` | `10` / `0` | `RectTransform`: `anchor=(0.0, 1.0)..(0.0, 1.0)`, `pivot=(0.0, 1.0)`, `pos=(32.0, -32.0)`, `size=(460.0, 88.0)`<br/>`UiImage`: `sprite=None`, `color=[0.11, 0.15, 0.24, 0.90]`, `corner_radius=12.0`, `raycast_target=true`, `clip_children=true` | 验证左上角锚定圆角半透明面板与子文本裁剪 |
| `12` | `Header_TitleText` | `11` / `0` | `RectTransform`: `anchor=(0.0, 0.5)..(1.0, 1.0)`, `pivot=(0.5, 0.5)`, `pos=(0.0, 0.0)`, `size=(-32.0, -8.0)`<br/>`UiText`: `"Canvas 2D MVP · 正交与排序样例"`, `font_size=24.0`, `h_align=Left`, `v_align=Middle`, `raycast_target=false` | 验证拉伸锚点 + 中英文混排文本渲染 |
| `13` | `Status_CounterText` | `11` / `1` | `RectTransform`: `anchor=(0.0, 0.0)..(1.0, 0.5)`, `pivot=(0.5, 0.5)`, `pos=(0.0, 0.0)`, `size=(-32.0, -8.0)`<br/>`UiText`: `"Clicks: 0 | Crate Order: 1 (Behind)"`, `font_size=20.0`, `color=[0.56, 0.85, 0.98, 1.0]`, `h_align=Left`, `v_align=Middle`, `raycast_target=false` | 验证点击按钮后动态刷新 UI 文本内容 |
| `14` | `TopRight_BadgeIcon` | `10` / `1` | `RectTransform`: `anchor=(1.0, 1.0)..(1.0, 1.0)`, `pivot=(1.0, 1.0)`, `pos=(-32.0, -32.0)`, `size=(96.0, 96.0)`<br/>`UiImage`: `sprite="fg_shield_badge.png"`, `preserve_aspect=true`, `raycast_target=false` | 验证右上角锚点、纹理 `UiImage` 与切换宽高比时图标紧贴右上角且保持正圆/正方形比例 |
| `15` | `BottomCenter_SwapBtn` | `10` / `2` | `RectTransform`: `anchor=(0.5, 0.0)..(0.5, 0.0)`, `pivot=(0.5, 0.0)`, `pos=(0.0, 48.0)`, `size=(320.0, 68.0)`<br/>`UiImage`: `sprite=None`, `color=[0.15, 0.39, 0.92, 1.0]`, `corner_radius=10.0`, `raycast_target=true`<br/>`UiButton`: `interactable=true`, `on_click=DemoCounterAndSwapSpriteOrder { counter_text_name: "Status_CounterText", sprite_entity_name: "Sprite_Crate", alt_order: 10 }` | 验证底部居中锚点、四态颜色反馈、子文本不抢点击、每次点击计数 `+1` 并翻转 `Sprite_Crate.order_in_layer`（`1 ↔ 10`） |
| `16` | `SwapBtn_Label` | `15` / `0` | `RectTransform`: `anchor=(0.0, 0.0)..(1.0, 1.0)`, `pivot=(0.5, 0.5)`, `pos=(0.0, 0.0)`, `size=(0.0, 0.0)`<br/>`UiText`: `"Swap Crate Order"`, `font_size=22.0`, `h_align=Center`, `v_align=Middle`, `raycast_target=false` | 验证全拉伸居中按钮文字及单流保序渲染（文字清晰叠在蓝色按钮上，且点击文字正中正常触发父按钮 `on_click`） |

---

## 7. 可复现验收步骤与判定标准（Editor & Player）

所有临时截图与日志统一输出至 `tmp/docs-artifacts/canvas-2d-mvp/`，严禁写入 `docs/`。

### 7.1 静态门禁与单元测试验证

1. **输入命令**：
   ```powershell
   python scripts/check-arch.py
   npm run check:asset-meta
   cargo test -p me-ui -p me-render -p me-scene -p me-ui-bridge -p me-editor -p me-player --lib
   ```
2. **预期结果**：
   - `check-arch.py` 输出 `0 error(s)`（`me-ui`、`me-gpu`、`me-asset` 零 ECS 依赖，新增文件全部 `<= 600` 行）。
   - `check:asset-meta` 对 `assets/canvas-2d-mvp/` 全部资产及 `.meta` 校验 `0` 错误。
   - 单元测试覆盖并通过以下断言：
     - `RectTransform` 点锚、四向拉伸锚、负 `size_delta` 钳制与 Y-up→Y-down 像素映射精度误差 `< 1e-4`；
     - `CanvasScaler` 在 `1920×1080`、`1280×720`、`1080×1920 (9:16)` 下的逻辑尺寸与逆光标坐标转换；
     - `Sprite` 四元组排序在跨 `SortingLayer`（含负 `order_in_layer`）、同层不同 `order_in_layer`、同层同坐标按 `preorder_index` 决胜的确定性结果；
     - `UiButton`“内按内放触发、内按外放取消、外按内放不触发、禁用拦截不穿透、子 `UiText(raycast_target=false)` 冒泡触发”五组状态机用例；
     - `SceneAsset` v3 往返序列化及读取旧 `schema_version = 2` 场景无损回退。

### 7.2 编辑器离屏与交互验收步骤

1. **离屏多分辨率与多宽高比抓图命令**：
   ```powershell
   cargo build --locked --release -p me-editor -p me-player
   .\target\release\me-editor.exe --capture-editor tmp/docs-artifacts/canvas-2d-mvp/01_editor_2by3_16x9.png --mscene assets/canvas-2d-mvp/scenes/Main.mscene.ron --layout 2by3 --aspect 16:9
   .\target\release\me-editor.exe --capture-editor tmp/docs-artifacts/canvas-2d-mvp/02_game_9x16_portrait.png --mscene assets/canvas-2d-mvp/scenes/Main.mscene.ron --game-tab --aspect 9:16
   ```
2. **编辑器桌面交互与持久化闭环步骤**：
   - **步骤 A（初始层序核验）**：启动 `me-editor.exe`，执行 `File > Open Sample Scene > Canvas 2D MVP`。在 `Game` 视口观察中心区域：底层为棋盘格 `Sprite_BgBoard`，其上为琥珀橙 `Sprite_Crate`（`Gameplay:1`），青蓝 `Sprite_Hero`（`Gameplay:5`）完整遮挡 `Sprite_Crate` 重叠区，最上层金色 `Sprite_FgBadge`（`Foreground:-10`）遮挡 `Sprite_Hero` 右下角；屏幕左上角显示圆角信息卡、右上角显示等比徽章图标、底部居中显示蓝色 `Swap Crate Order` 按钮。
   - **步骤 B（宽高比自适应核验）**：将 `Game` 视口宽高比从 `16:9` 切换至 `9:16` 再切至 `4:3`。预期左上信息卡、右上图标、底部按钮始终紧贴黑边以内的有效游戏视口四角/底边居中，无越界裁断，右上图标保持 `1:1` 正方形不拉伸。
   - **步骤 C（场景原地保存与重载核验）**：在 Hierarchy 选中 `BottomCenter_SwapBtn`，在 Inspector 将 `anchored_position.y` 从 `48.0` 改为 `80.0`，按 `Ctrl+S` 保存场景，确认文件写入 `assets/canvas-2d-mvp/scenes/Main.mscene.ron` 且 `git status` 中 `tmp/` 无错误保存残留；重新打开该场景，按钮位置保持 `80.0`（测试后改回 `48.0` 保存）。
   - **步骤 D（Play / 点击交互 / Stop 还原核验）**：
     1. 按 `Ctrl+P` 进入 Play 模式，鼠标移入 `Swap Crate Order` 按钮观察高亮变色（`Hovered`）；
     2. 在按钮上按下左键观察变暗（`Pressed`），按住拖出按钮外松开左键，确认 `Clicks` 仍为 `0` 且木箱仍在角色后方；
     3. 在按钮文字 `"Swap Crate Order"` 正中心点击左键并释放：预期左上状态文本立即更新为 `"Clicks: 1 | Crate Order: 10 (Front)"`，且画面中心琥珀橙 `Sprite_Crate` 立即盖在青蓝 `Sprite_Hero` 之上（同时仍位于金色 `Sprite_FgBadge` 之下）；再次点击则变为 `"Clicks: 2 | Crate Order: 1 (Behind)"` 且木箱退回角色后方；
     4. 点击一次使状态停留在 `Clicks: 3 | Crate Order: 10 (Front)`，按 `Ctrl+P` 退出 Play 模式（Stop）：预期文本立即恢复为编辑态初始值 `"Clicks: 0 | Crate Order: 1 (Behind)"`，`Sprite_Crate.order_in_layer` 恢复为 `1`（回到角色后方），Inspector 选中态保持不变。

### 7.3 独立 `me-player` 可复现验收步骤

1. **离屏确定性渲染与模拟点击对比命令**：
   ```powershell
   .\target\release\me-player.exe --scene assets/canvas-2d-mvp/scenes/Main.mscene.ron --width 1280 --height 720 --headless-capture tmp/docs-artifacts/canvas-2d-mvp/03_player_initial_720p.png
   .\target\release\me-player.exe --scene assets/canvas-2d-mvp/scenes/Main.mscene.ron --width 1280 --height 720 --simulate-click 640,666 --headless-capture tmp/docs-artifacts/canvas-2d-mvp/04_player_after_click_720p.png
   ```
   - **坐标核算**：在 `1280×720`（`16:9`，$s_{\text{eff}} = 2/3$）下，底部按钮画布矩形为 $X \in [800, 1120],\; Y \in [48, 116]$，换算为物理窗口像素矩形为 $X_{\text{px}} \in [533.3, 746.7],\; Y_{\text{px}} \in [642.7, 688.0]$，因此物理像素 `(640, 666)` 精确命中按钮正中心。
   - **定量像素判据**：对比 `03_player_initial_720p.png` 与 `04_player_after_click_720p.png`：
     - 木箱与角色重叠采样中心点（世界坐标 `(-0.20, -0.10)`，对应 `1280×720` 像素 `(625, 367)`）在点击前为角色青蓝色（`B > R`），点击后翻转为木箱琥珀橙色（`R > B`）；
     - 左上角 `Status_CounterText` 区域像素发生变化，且背景与右上角图标区域逐像素一致。
2. **桌面独立窗口运行验证**：
   - 执行 `.\target\release\me-player.exe --scene assets/canvas-2d-mvp/scenes/Main.mscene.ron` 打开独立窗口，验证鼠标悬停、按下、移出取消、框内释放触发计数与换层、自由拖拽改变窗口尺寸时 UI 自适应缩放无闪烁、控制台 `0` 错误。

### 7.4 旧 3D 场景零回归检查

- 执行以下命令确认既有 3D PBR 场景完全不受 2D/Canvas 管线影响：
  ```powershell
  .\target\release\me-editor.exe --capture-editor tmp/docs-artifacts/canvas-2d-mvp/05_reg_pbr_showcase.png --pbr-showcase --viewport-only --width 1280 --height 720
  .\target\release\me-editor.exe --capture-editor tmp/docs-artifacts/canvas-2d-mvp/06_reg_abyssal_garden.png --mscene assets/abyssal-garden/scenes/Main.mscene --viewport-only --width 1280 --height 720
  ```
- **预期结果**：退出码为 `0`，无材质/相机反序列化告警，平均亮度与绘制包数量（`abyssal-garden` `452` 绘制包）与基线完全一致。
