# 2D 自由形状多边形光源规格（`Freeform Light2D`）

- **任务编号**：`task_79632958`
- **所属分期**：[unity-capability-roadmap.md](unity-capability-roadmap.md) Phase 2D 进阶（2D 自由形状面光源与多光源混合闭环）
- **前置规格**：[lighting-2d.md](lighting-2d.md)（`task_ad7d7b14`）· [lighting-2d-ue.md](lighting-2d-ue.md) · [sprite-atlas-pixel-perfect.md](sprite-atlas-pixel-perfect.md) · [frame-debugger.md](frame-debugger.md)
- **核对源码基线**：`crates/me-base/src/shadow_2d.rs`、`crates/me-gpu/src/lightmap_2d.{rs,wgsl}`、`crates/me-render/src/{lighting_2d.rs, extract_lighting_2d.rs, lighting_frame_2d.rs}`、`crates/me-scene/src/{format.rs, format/lighting_2d.rs, lighting_transaction.rs}`（当前 `SCENE_SCHEMA_VERSION = 12` / `MSCENE12`）、`assets/lighting-2d-mvp/`、`scripts/verify-lighting-2d.py`

---

## 1. 范围与模块职责切分

本规格在已合入的 `Light2D`（`Global` 全局光与 `Point` 径向点光）、`ShadowCaster2D` 硬阴影及 `LightMap2D`（`Rgba16Float` 排序层切片数组）基线上，新增 **`Light2DKind::Freeform`** 可编辑简单多边形面光源，完整规定凹／凸多边形局部坐标、顺逆绕向归一、`3..=64` 顶点上限、自交与退化拦截、负缩放镜像、两级形状缓存、无凹角过亮伪影的精确欧氏距离边缘衰减、5 层 `SortingLayerMask2D` 切片交互、非法轮廓安全回退、场景归档兼容以及同场景多光源共存固定像素夹具。面光源半影软阴影（Area Penumbra）与法线贴图受光不在本规格范围。

| Crate 与模块路径 | 行数预算（`<= 600` 行门禁） | 核心职责边界 |
| --- | --- | --- |
| `crates/me-base/src/shadow_2d.rs`（或子模块 `freeform_2d.rs`） | `< 480` 行 | 零 ECS／零 `serde_json` 纯数学层：复用 `ShadowPolygon2D` 的相邻去重、`3..=64` 顶点校验、自交／折返检测、逆时针（CCW）绕向归一、耳切三角剖分及世界 XY 变换校验，导出 CPU 点到简单多边形有向距离参考函数供单测对拍。 |
| `crates/me-gpu/src/lightmap_2d.{rs,wgsl}` | 各 `< 500` 行 | 新增 `LightMap2DFreeform` 输入结构、硬边耳切三角形管线与软边包围盒 `sdPolygon` 片元距离衰减管线（采用 `16 KiB` 打包 Uniform 顶点表，100% 兼容全部硬件与软件／Downlevel WGPU 适配器），与既有 `PointLight2D` 共享同一 `Rgba16Float` 切片 Pass 及 `Frame Debugger` 事件追踪。 |
| `crates/me-render/src/{lighting_2d.rs, extract_lighting_2d.rs, lighting_frame_2d.rs}` | 各 `< 360` 行 | 扩展 `Light2DKind::Freeform`、`Light2D` 字段与 `Light2DIssue`；维护两级 `FreeformShapeCache2D`；按排序层等价类签名合并 `Global + Point + Freeform` 绘制计划并执行非法轮廓安全跳过。 |
| `crates/me-scene/src/{format.rs, format/legacy/, lighting_transaction.rs}` | 各 `< 400` 行 | 顺序递增 `SCENE_SCHEMA_VERSION` 与 `MSCENE` 二进制魔数，冻结旧版解码器保证既有 `Global`/`Point` 场景零差异加载；支持自由多边形顶点增删改与模式切换的 `TransactionLog` 原子撤销重做。 |
| `crates/me-editor` / `crates/me-player` | 子模块 `< 500` 行 | 提供 `GameObject > Light 2D > Freeform Light 2D` 创建入口、Inspector 字段与 Scene 2D 多边形控点／外扩衰减线框编辑、非法自交红色告警线框、Play/Stop 恢复，以及 `--nographics --verify-light-2d-freeform` 与独立验证脚本。 |

---

## 2. 组件模型、多边形几何约束与形状缓存

### 2.1 `Light2D` 组件扩展字段与默认值

保持单实体挂载唯一 `Light2D` 组件的契约不变，`Light2DKind` 扩展为 `Global | #[default] Point | Freeform`：

| 字段 | 类型 | 默认值 | 生效范围与合法值域契约 |
| --- | --- | --- | --- |
| `enabled` | `bool` | `true` | 与 `SceneHierarchy::is_active(entity)` 共同控制当帧是否提取。 |
| `kind` | `Light2DKind` | `Point` | `Global` \| `Point` \| `Freeform`（新建自由光源菜单预设为 `Freeform`）。 |
| `color` | `[f32; 3]` | `[1.0, 1.0, 1.0]` | 作者 sRGB 颜色，每通道有限且位于 `[0.0, 1.0]`；提取时经 `srgb_to_linear` 转为线性 RGB。 |
| `intensity` | `f32` | `1.0` | 有限且位于 `[0.0, 64.0]`；`0.0` 且轮廓合法时仍计入 `active_lights`（维持暗环境基线，辐射贡献 `[0, 0, 0]`）。 |
| `target_sorting_layers` | `SortingLayerMask2D` | `All` | 命中内置 5 排序层掩码；未知层名在过滤端记为 `0` 位并去重告警，严禁回退至 `"Default"`。 |
| `freeform_vertices` | `Vec<[f32; 2]>` | `[[-0.5, -0.5], [0.5, -0.5], [0.5, 0.5], [-0.5, 0.5]]` | **仅 `Freeform` 使用**：局部 XY 平面闭合简单多边形控制点序列（默认中心在局部原点的 `1.0 × 1.0` 逆时针正方形）。在 `Point` / `Global` 间切换 `kind` 时保留已编辑顶点数组不清空，便于往返对比。 |
| `freeform_falloff_distance` | `f32` | `0.5` | **仅 `Freeform` 使用**：局部基准外扩边缘衰减宽度，有限且位于闭区间 **`[0.0, 1024.0]`**（`0.0` 为无衰减硬边多边形光）。 |
| `falloff_exponent` | `f32` | `1.0` | **`Point` 与 `Freeform` 共用**：边缘平滑窗幂指数，有限且位于 **`[0.1, 16.0]`**。 |
| `inner_radius` / `outer_radius` | `f32` | `0.5` / `5.0` | 仅 `kind == Point` 校验并使用；`Freeform` 与 `Global` 忽略这两个字段。 |
| `shadows_enabled` / `shadow_strength` | `bool` / `f32` | `true` / `1.0` | 仅 `kind == Point` 生效；**`Freeform` 面光源与 `Global` 一样不投射单点射线硬阴影**，忽略这两个字段。 |

### 2.2 简单凹／凸多边形、绕向、顶点上限、自交退化与镜像规则

`Freeform` 局部轮廓与世界变换严格复用 `crates/me-base/src/shadow_2d.rs` 的双精度（`f64`）鲁棒几何谓词，消除近共线浮点抖动：

1. **局部坐标系与顶点数量硬上限**：
   - 控制点定义在实体局部 XY 平面（X 向右、Y 向上，$z \equiv 0$），首尾隐式闭合（边 $e_i = \overline{v_i v_{(i+1)\bmod N}}$）。
   - 原始输入数组长度必须满足 **`3 <= freeform_vertices.len() <= 64`**（`MAX_FREEFORM_VERTICES = 64`）。不足 `3` 点或超过 `64` 点立即返回 `ShadowPolygonError::VertexCount(len)`。
   - 任一顶点含 `NaN` 或 `±Inf` 立即返回 `ShadowPolygonError::NonFiniteVertex(index)`。
2. **微短边合并、退化与自交硬拦截**：
   - **相邻重复点合并**：遍历闭合环，相邻距离 `<= MIN_EDGE (1.0e-5)` 的顶点（含末点与首点闭合对）自动合并，同时保留原始出边下标用于精确诊断定位；若合并后剩余顶点数 `< 3`，返回 `ShadowPolygonError::Degenerate`。
   - **零角折返与非相邻边自交**：
     - 对相邻三点 $(a, b, c)$，若叉积 `orient(a, b, c) == 0.0` 且 `(a - b).dot(c - b) > 0.0`（`180°` 原路折返尖刺），返回 `IntersectingEdges { first, second }`；
     - 对任意非相邻边对 $(e_i, e_j)$，若闭线段相交（含规范交叉及顶点落在非邻边内部），返回 `IntersectingEdges { first, second }`。
   - **有向面积门禁**：计算鞋带公式二倍有向面积 $2A = \sum_{i=0}^{m-1} (x_i y_{i+1} - x_{i+1} y_i)$。若 $|2A| \le 2 \times \text{MIN\_AREA}\;(2.0 \times 10^{-6})$（如三点或多点共线、极窄坍缩条），返回 `ShadowPolygonError::Degenerate`。
3. **凹多边形支持与顺／逆时针绕向无关性（Winding Normalization）**：
   - 完整支持任意合法的**简单凹多边形**（如 `L` 形、`U` 形、新月形、星形走廊灯带）与凸多边形。
   - **绕向自动归一**：无论作者按逆时针（`CCW`，有向面积 $A > 0$）还是顺时针（`CW`，有向面积 $A < 0$）录入顶点，当 $2A < 0$ 时几何层自动反转顶点数组为标准 **CCW** 绕序，随后执行确定性耳切法（Ear-Clipping）生成 $m - 2$ 个互不重叠的内部三角形索引缓存。同一几何轮廓的 CW 与 CCW 输入在发光强度、边缘衰减与包围盒上**逐像素完全等价**。
4. **世界变换、非均匀缩放与负缩放镜像处理**：
   - 将局部规范化顶点 $v_i$ 经宿主实体 `WorldTransform`（矩阵 $M$）映射至世界点 $W_i = (M \cdot [v_{ix}, v_{iy}, 0, 1]^T)_{xy}$。
   - **平面平行与非奇异门禁**：要求 $M$ 全分量有限、齐次行等于 `[0, 0, 0, 1]`、2D 子行列式 $x_x y_y - x_y y_x \ne 0$、三维基向量不共面，且局部 XY 轴未倾斜出世界 XY 平面（$|x_z| \le \|x\| \cdot 10^{-5}$ 且 $|y_z| \le \|y\| \cdot 10^{-5}$）；违背任一条件返回 `ShadowPolygonError::InvalidTransform`。
   - **负缩放镜像二次绕向修正**：当实体或父级存在水平／垂直镜像（如 `LocalTransform.scale = (-1.0, 1.0, 1.0)` 或 `(1.0, -1.0, 1.0)`，使 2D 行列式 $< 0$）时，世界顶点序列绕向翻转为顺时针；`transformed(world)` 自动检测世界二倍面积 $< 0$ 并再次反转顶点序还原为标准 **世界 CCW 环**，并复验世界面积 $|A_{\text{world}}| > 10^{-6}$，确保镜像光源无背面剔除丢失、无内外翻转。

### 2.3 两级形状缓存契约（`FreeformShapeCache2D`）

为彻底消除静态或仅平移／旋转光源每帧重复执行 $O(N^2)$ 线段自交检测与耳切剖分的 CPU 开销，渲染提取器在 `Local<LightingShapeCache2D>` 中按实体维护两级缓存：

1. **第 1 级（局部轮廓缓存）**：键为 `local_hash: u64`（对 `freeform_vertices` 原始 `f32::to_bits()` 序列计算确定性 64 位哈希并校验长度与字节相等）。
   - 命中 `Ok(Arc<ShadowPolygon2D>)`：直接复用已校验局部 CCW 环与耳切三角形索引（`0` 次自交检测）。
   - 命中 `Err(ShadowPolygonError)`：直接复用缓存错误并走去重诊断（静态非法轮廓不会在后续帧重复跑 $O(N^2)$ 检测）。
2. **第 2 级（世界轮廓缓存）**：键为 `(local_hash, world_matrix_bits: [u32; 16])`。
   - 当局部顶点与 `WorldTransform` 均未变化时，`O(1)` 直接借用缓存的世界 CCW 顶点环 `world_vertices: Vec<[f32; 2]>`、世界内部三角形与世界包围盒 `bounds: [Vec2; 2]`。
   - 当实体仅发生刚体运动或缩放（`local_hash` 不变、`world_matrix_bits` 改变）时，仅重算第 2 级世界顶点映射与面积符号翻转，跳过第 1 级自交与耳切剖分。
   - 实体销毁、停用或切换为 `Global`/`Point` 时自动驱逐过期缓存项。

---

## 3. 边缘衰减公式、`LightMap2D` 渲染管线与光层交互

### 3.1 无重叠精确欧氏多边形距离衰减公式

若采用传统“沿每条边外扩羽化四边形 + 加法混合”方案，在凹多边形内湾（如 `L` 形、`U` 形内折角）两侧羽化带会发生几何交叠，导致局部光强翻倍过亮（`> 1.0` 亮缝），且锐角外尖端会产生斜接爆炸。本规格采用 **闭合环内点判定 + 精确点到边最小欧氏距离场（Exact Polygon SDF）** 彻底消除上述两类伪影：

1. **世界有效衰减带宽**：
   定义世界最大轴向缩放因子（与 `PointLight2D` 保持严格同构）：
   $$\text{scale\_xy} = \max\bigl(\|\text{world.x\_axis.xy}\|_2,\; \|\text{world.y\_axis.xy}\|_2\bigr), \qquad F_{\text{world}} = \text{freeform\_falloff\_distance} \times \text{scale\_xy}$$
2. **世界点 $P = (p_x, p_y)$ 光照辐射闭式定义**：
   设世界 CCW 简单多边形环为 $\mathcal{P}_W = (W_0, W_1, \dots, W_{N-1})$（$3 \le N \le 64$），世界包围盒为 $[B_{\min}, B_{\max}]$：
   - 定义点到有限闭线段 $\overline{AB}$ 的精确欧氏距离：
     $$h = \operatorname{clamp}\!\left(\frac{(P - A) \cdot (B - A)}{\|B - A\|_2^2},\; 0.0,\; 1.0\right), \qquad \operatorname{dist}(P, \overline{AB}) = \|(P - A) - h (B - A)\|_2$$
   - 最小边界距离 $d(P) = \min_{0 \le i < N} \operatorname{dist}(P, \overline{W_i W_{(i+1)\bmod N}})$；内点谓词 $\operatorname{inside}(P, \mathcal{P}_W)$ 由水平射线奇偶交叉规则给出。
   - 归一化衰减系数 $\operatorname{atten}(P) \in [0.0, 1.0]$：
     $$\operatorname{atten}(P) = \begin{cases} 1.0, & \text{if } \operatorname{inside}(P, \mathcal{P}_W) = \text{true} \\[4pt] 0.0, & \text{if } \operatorname{inside}(P, \mathcal{P}_W) = \text{false} \;\land\; d(P) \ge F_{\text{world}} \\[4pt] \bigl(1 - u^2 (3 - 2u)\bigr)^{\text{falloff\_exponent}}, & \text{if } \operatorname{inside}(P, \mathcal{P}_W) = \text{false} \;\land\; 0 < d(P) < F_{\text{world}},\; u = \dfrac{d(P)}{F_{\text{world}}} \end{cases}$$
   - 线性空间单光源输出：$L_{\text{freeform}}(P) = \operatorname{srgb\_to\_linear}(\text{color}) \cdot \text{intensity} \cdot \operatorname{atten}(P)$。
   - **几何性质保证**：凸外角外侧等距线恒为半径 $F_{\text{world}}$ 的光滑圆弧；凹内角外侧等距线严格取单次最近边距离，**绝无双边叠加过亮**；$F_{\text{world}} \to 0^+$ 时连续退化为硬边多边形指示函数。

### 3.2 `LightMap2DRenderer` 双路径实现与 WGPU 全后端兼容

在 `crates/me-gpu/src/lightmap_2d.{rs,wgsl}` 中扩展切片数据结构 `LightMap2DSlice<'a>`，新增 `pub freeforms: &'a [LightMap2DFreeform<'a>]`，按世界衰减宽度分流为两条零伪影 GPU 路径：

1. **硬边快速路径（$F_{\text{world}} \le 10^{-5}$）**：
   - 计算世界包围盒 $[B_{\min}, B_{\max}]$ 的像素空间 `Scissor`（视口外整光剔除）。
   - 直接将缓存的 $N - 2$ 个互不重叠耳切内部三角形写入顶点缓冲，以常量线性辐射 `linear_rgb`、混合模式 `BlendFactor::One + One`、`CompareFunction::Always`（不读写模板）一次提交，片元零循环开销。
2. **软边精确距离场路径（$F_{\text{world}} > 10^{-5}$）**：
   - 计算扩张世界包围盒 $[B_{\min} - (F_{\text{world}}, F_{\text{world}}),\; B_{\max} + (F_{\text{world}}, F_{\text{world}})]$ 的像素空间 `Scissor`（视口外整光剔除）。
   - **全后端兼容 `16 KiB` Uniform 顶点打包表**：`@group(0) @binding(1)` 绑定固定大小 `array<vec4<f32>, 1024>`（每项打包 2 个 `vec2<f32>` 世界顶点，单批次容量 **2,048 个顶点 = 至少 32 盏满 64 顶点自由光源**；若单切片极罕见超出 2,048 个软边顶点，沿用现有 `stencil_count > 255` 的同套机制以 `Color LoadOp::Load` 自动续接下一子 Pass），无需片元 Storage Buffer 即可在 DX12、Vulkan、Metal、WebGPU Downlevel 与软件光栅器上一致运行。
   - 顶点着色器展开单张扩张包围盒 Quad 并将插值世界坐标 `world_xy` 传入 `fs_freeform`；片元着色器遍历 `[vertex_start .. vertex_start + vertex_count)` 同步累积 `inside` 翻转位与 `min_dist_sq`，按 3.1 节闭式公式输出线性辐射并以 `One + One` 累加至 `Rgba16Float` 切片。

### 3.3 同场景既有光源混合、排序层交互与 Frame Debugger 契约

1. **排序层等价类切片压缩（`1..=5` 张切片）**：
   - `crates/me-render/src/lighting_frame_2d.rs` 的每层 `Signature` 扩展为 `(ambient_bits: [u32; 3], points: Vec<Entity>, freeforms: Vec<Entity>, casters: Vec<Entity>)`（其中 `casters` 仅在该层存在至少 1 盏开启阴影的有效 `PointLight2D` 时纳入签名，避免仅有 `Global` + `Freeform` 的层因无关 `ShadowCaster2D` 拆出多余切片）。
2. **单切片内确定性绘制与多光源叠加顺序**：
   - **Step 1（`LightMap2DEventKind::Clear`）**：`LoadOp::Clear` 直接写入该层全部激活 `GlobalLight2D` 的线性辐射和 $\sum L_{\text{global}}$，`Stencil LoadOp::Clear(0)`。
   - **Step 2（`PointLight2D` 阴影与累加）**：按 `(HierarchyOrder, entity_bits)` 升序遍历命中该层的激活 `PointLight2D`，依次执行 `ShadowStencil`（若有有效 `ShadowCaster2D`）与 `Accumulate`（`NotEqual` / `Equal` 模板测试 + `One + One` 线性累加）。
   - **Step 3（`Freeform` 线性累加）**：按 `(HierarchyOrder, entity_bits)` 升序遍历命中该层的激活 `Freeform` 光源，使用 `CompareFunction::Always`（不读取也不破坏点光模板缓冲）与 `BlendFactor::One + One` 累加 $L_{\text{freeform}}(P)$，并向 `LightMap2DObserver`（Frame Debugger）上报 `LightMap2DEventKind::Accumulate` 事件（支持逐光源截断回放预览）。
   - 因此，同一像素上的总光照精确满足线性叠加不变量：
     $$L_{\text{slice}}(P) = \sum_{g \in \text{Global}} L_g + \sum_{p \in \text{Point}} S_p(P) \cdot L_p(P) + \sum_{f \in \text{Freeform}} L_f(P)$$
3. **跨管线不变量继承**：
   - **零激活光源直通**：当且仅当 `ExtractedLighting2D.lights` 非空（存在至少 1 盏通过校验的激活 `Global`、`Point` 或 `Freeform` 光源）时激活 `LightMap2D`；否则绑定 `1×1×1` 纯白回退纹理直通原色。
   - **像素完美相机对齐**：启用 `PixelPerfectCamera2D` 时，`Freeform` 与 `Point` 共用 `reference_target (Rw × Rh)` 与 `reference_projection`，再统一做 `Nearest` 整数倍放大，黑边区绝不漏光。
   - **受光隔离**：`SpriteAtlas` 透明纹素保持 `alpha` 不泛光；`UiCanvas` 三种模式及缺图洋红占位块恒为 `Unlit`，不受 `Freeform` 影响。

---

## 4. 非法轮廓回退、场景归档迁移与编辑事务

### 4.1 非法轮廓与异常参数双端安全回退矩阵

扩展 `Light2DIssue` 新增 `FreeformFalloff`（`freeform_falloff_distance` 非有限或超出 `[0.0, 1024.0]`）与 `FreeformPolygon(ShadowPolygonError)`，双端行为严格一致：

| 异常类别 | 触发条件示例 | Editor 行为 | Player 行为 | 对同场景其余合法光源影响 |
| --- | --- | --- | --- | --- |
| **顶点数越界**（`VertexCount`） | `< 3` 点、`> 64` 点，或微短边合并后 `< 3` 点 | Inspector 限制删除保底 3 点、满 64 点禁用插点；加载非法 RON 时跳过该光源发光、输出单次去重告警、Scene 2D 以红色虚线绘制原始顶点连线定位问题。 | 输出 1 次去重 `tracing::warn!`（含实体与顶点数），跳过该光源（`0` GPU 提交，零崩溃）。 | **零影响**（同场景 `Global`、`Point` 与其余合法 `Freeform` 照常渲染）。 |
| **自交或 `180°` 折返**（`IntersectingEdges`） | 蝴蝶结交叉 `[(-1,-1),(1,1),(1,-1),(-1,1)]`、折返尖刺或顶点触碰非邻边 | 拖拽或手写触发自交时，当帧安全停用该 `Freeform` 辐射（`0` 光强）、单次报告冲突边 `(first, second)` 并高亮红边；拖回合法位置当帧立即恢复发光。 | 输出 1 次去重告警（含冲突边索引），跳过该光源（`0` 辐射）。 | **零影响**。 |
| **零面积共线／坍缩**（`Degenerate`） | 全部顶点共线，或局部／世界面积 `<= 1e-6` | 单次去重告警，当帧跳过发光。 | 同左，零崩溃、零 `NaN` 写入 `Rgba16Float`。 | **零影响**。 |
| **非有限坐标／非法衰减** | 顶点含 `NaN/Inf`、`freeform_falloff_distance` 超 `[0, 1024]` 或 `falloff_exponent` 超 `[0.1, 16]` | Inspector 控件夹取合法域；非法 RON 保留原数据并停用该光源告警。 | 单次去重告警并跳过该光源。 | **零影响**。 |
| **3D 倾斜或奇异变换**（`InvalidTransform`） | 实体绕 X/Y 轴旋转倾离世界 XY 平面，或缩放含 `0` | 单次去重告警，本帧跳过该光源；变换恢复平行 XY 平面后当帧自愈。 | 同左。 | **零影响**。 |

> [!IMPORTANT]
> **单光源非法时的零激活直通衔接**：若非法 `Freeform` 光源是场景内唯一的 `Light2D`（此时 `ExtractedLighting2D.lights` 为空，`active_lights == 0`），自动回退至零激活光源直通原画，不会把整个编辑视口锁死为全黑；若同场景还存在激活的 `GlobalLight2D` 或 `PointLight2D`，则保持正常光照管线且该非法 `Freeform` 贡献恒为 `[0, 0, 0]`。

### 4.2 场景归档兼容演进与编辑撤销事务

1. **RON 与 `MSCENE` 二进制顺序升版**：
   - 当前仓库基线为 `SCENE_SCHEMA_VERSION = 12`（`b"MSCENE12"`，含 `legacy/v3.rs`..`v11.rs`）。本特性合入时读取当时主线最新 `N = SCENE_SCHEMA_VERSION`（当前 `N = 12`），将合入前 `v{N}` 结构完整冻结至 `crates/me-scene/src/format/legacy/v{N}.rs`（旧版 `Light2DKind` 升级映射至新版，补齐默认单位正方形 `freeform_vertices` 与 `freeform_falloff_distance = 0.5`），并将当前版本递增至 `N + 1`（基准 `13` / `b"MSCENE13"`）。
   - **最小化 RON 差异**：在 `.mscene.ron` 序列化时，当 `kind != Light2DKind::Freeform` 且 `freeform_vertices`、`freeform_falloff_distance` 处于默认值时通过 `skip_serializing_if` 省略写出，使既有 `assets/lighting-2d-mvp/scenes/*.mscene.ron` 及全部 `v2..v{N}` 历史场景加载与重存零冗余噪音、渲染像素零变化。
2. **编辑事务与 `Play / Stop` 恢复**：
   - 复用 `crates/me-scene/src/lighting_transaction.rs` 的 `SceneOp::UpdateLight2D`：在 Scene 2D 拖动多边形控点（拖动中实时预览，释放鼠标合并提交 1 条 `UpdateLight2D`）、点击边中点插入控点、删除选中控点、修改 `freeform_falloff_distance` 或切换 `Light2DKind` 均支持单步 `Ctrl+Z / Ctrl+Y` 原子撤销重做。
   - `Play -> 运行时修改多边形顶点／衰减／颜色 -> Stop` 完整恢复进入 Play 前的作者态顶点列表、选中项、撤销栈与脏标。

---

## 5. 原创固定像素夹具与双端验收真值

新增独立夹具包 `assets/light-2d-freeform/`（配齐全部 `.meta` 侧车并通过 `npm run check:asset-meta`；严禁修改既有 `assets/lighting-2d-mvp/` 以保持 `scripts/verify-lighting-2d.py` 原样回归门禁）。统一采用 **`640 × 360`** sRGB 离屏目标，正交相机位于 `(0, 0, 10)`、朝 `-Z`、`orthographic_size = 4.5`（视口覆盖世界 `[-8.0, +8.0] × [-4.5, +4.5]`，每世界单位精确对应 **`40 px`**，世界 `(x, y)` 对应像素 **`(320 + 40x, 180 - 40y)`**），清屏纯黑 `(0, 0, 0, 255)`。夹具使用原创纯白底板切片 `Textures/freeform_white.png`（`16 × 16` 纯白 `(255, 255, 255, 255)`，`Nearest`，`PPU = 16`），使 `Lit` 纯白底板输出像素精确等于光照累积经标准 sRGB 编码后的 8-bit 值（允许跨 GPU 半精度舍入容差 `±2`）。

### 5.1 夹具场景 1：`ConcaveAndMirror.mscene.ron`（凹多边形、防凹角双倍过亮、绕向等价与镜像）

底板 `GameplayBoard` 铺满 `[-7.5, +7.5] × [-4.0, +4.0]`（`sorting_layer = "Gameplay"`, `light_mode = Lit`, 纯白），无 `GlobalLight2D`，放置两盏对称凹 `L` 形 `Freeform` 光源：

1. **左光源 `ConcaveLeft_CCW`**：位于 `(-4.0, 0.0, 0.0)`，`scale = (1.0, 1.0, 1.0)`，**逆时针（CCW）** 录入 6 顶点凹 `L` 形：`[(-1.5, -1.5), (1.5, -1.5), (1.5, -0.5), (-0.5, -0.5), (-0.5, 1.5), (-1.5, 1.5)]`（世界竖臂 `[-5.5, -4.5] × [-1.5, +1.5]`，世界横臂 `[-5.5, -2.5] × [-1.5, -0.5]`，右上凹内湾缺口为 `(-4.5, -2.5] × (-0.5, +1.5]`），`color = (0.0, 1.0, 0.0)`，`intensity = 1.0`，`freeform_falloff_distance = 1.0`，`falloff_exponent = 1.0`。
2. **右光源 `ConcaveRight_CW_Mirrored`**：位于 `(+4.0, 0.0, 0.0)`，挂载水平镜像 **`scale = (-1.0, 1.0, 1.0)`**，且故意以 **顺时针（CW）** 顺序录入同一组 6 局部顶点，`color = (0.0, 0.0, 1.0)`（纯蓝），`intensity = 1.0`，`freeform_falloff_distance = 1.0`，`falloff_exponent = 1.0`。

| 采样点名称 | 世界坐标 `(x, y)` | 屏幕像素 `(px, py)` | 检验几何语义 | 预期线性光强 `(R, G, B)` | 预期 sRGB 像素 `(R, G, B)`（`±2`） |
| --- | --- | --- | --- | --- | --- |
| `P1_LeftCoreV` | `(-5.0, +0.5)` | `(120, 160)` | 左 `L` 竖臂内部核心（`inside = true`） | `(0.0, 1.0000, 0.0)` | **`(0, 255, 0)`** |
| `P2_LeftCoreH` | `(-3.5, -1.0)` | `(180, 220)` | 左 `L` 横臂内部核心（`inside = true`） | `(0.0, 1.0000, 0.0)` | **`(0, 255, 0)`** |
| `P3_ConcaveBay` | `(-4.0, +0.0)` | `(160, 180)` | **凹内湾缺口关键点**：距竖臂右边 `x = -4.5` 与横臂顶边 `y = -0.5` 均精确等于 `0.5`（`d = 0.5, u = 0.5 -> w = 0.5`，若错误双边累加会变成 `255`！） | `(0.0, 0.5000, 0.0)` | **`(0, 188, 0)`** |
| `P4_ConvexArc` | `(-2.2, -0.1)` | `(232, 184)` | 横臂右上凸角 `(-2.5, -0.5)` 外斜向圆弧点（`Δ = (0.3, 0.4) -> d = 0.5000`） | `(0.0, 0.5000, 0.0)` | **`(0, 188, 0)`** |
| `P5_LeftOutside` | `(-3.0, +1.0)` | `(200, 140)` | 凹缺口外远点（距竖臂 `1.5`、距横臂 `1.5`，均 `>= F_world = 1.0`） | `(0.0, 0.0000, 0.0)` | **`(0, 0, 0)`** |
| `P6_MirrorCoreV` | `(+5.0, +0.5)` | `(520, 160)` | 右侧 CW + `scale.x = -1` 镜像竖臂核心（精确镜像于 `P1`） | `(0.0, 0.0, 1.0000)` | **`(0, 0, 255)`** |
| `P7_MirrorBay` | `(+4.0, +0.0)` | `(480, 180)` | 右侧 CW + 镜像凹内湾 `d = 0.5` 点（证明 CW 与负缩放镜像无翻转、无过亮） | `(0.0, 0.0, 0.5000)` | **`(0, 0, 188)`** |

### 5.2 夹具场景 2：`CoexistMixedLights.mscene.ron`（同场景既有光源兼容、硬阴影叠加、光层隔离与自交回退）

同一场景同时部署 **4 盏光源 + 1 个硬阴影遮挡体 + 3 个排序层受光体 + 1 个 Overlay Canvas**，全面验证与既有 `Light2D` 体系的无损融合：
1. `GlobalAmbient`：`kind = Global`，`color = (1, 1, 1)`，`intensity = 0.10`，`target_sorting_layers = Layers(["Background", "Gameplay"])`（线性灰底 `0.10` -> sRGB `89`）。
2. `RedPointShadowed`：位于 `(-4.0, 0.0, 0.0)`，`kind = Point`，`color = (1, 0, 0)`，`intensity = 0.80`，`inner_radius = 4.5`，`outer_radius = 6.0`，`shadows_enabled = true`，`shadow_strength = 1.0`，`target_sorting_layers = Layers(["Gameplay"])`。
3. `WallOccluder`：位于 `(-2.0, 0.0, 0.0)`，`ShadowCaster2D`（`Rect(size: (0.6, 2.4))`，`self_shadows = false`，`Layers(["Gameplay"])`），将 `y ∈ [-0.8, +0.8], x > -1.7` 投射入 `RedPointShadowed` 的硬阴影本影区。
4. `GreenFreeform`：位于 `(-0.5, 0.0, 0.0)`，`kind = Freeform`，矩形轮廓覆盖世界 `[-3.5, +1.5] × [-1.5, +1.5]`，`color = (0, 1, 0)`，`intensity = 0.60`，`freeform_falloff_distance = 0.0`（硬边），`target_sorting_layers = Layers(["Gameplay"])`。
5. `InvalidBowtieFreeform`：位于 `(+5.5, -2.0, 0.0)`，`kind = Freeform`，故意写入自交蝴蝶结 4 顶点 `[(-1.0, -1.0), (1.0, 1.0), (1.0, -1.0), (-1.0, 1.0)]`，`color = (1, 1, 0)`，`intensity = 5.0`，`Layers(["Gameplay"])`（必须触发 `IntersectingEdges` 安全回退为 `0` 辐射！）。
6. 受光载体：顶带 `BgStrip`（`y ∈ [2.6, 3.8]`，`Background` `Lit` 纯白）、主地板 `GameplayFloor`（`y ∈ [-3.5, +2.2]`，`Gameplay` `Lit` 纯白）、右上 `FgExcluded`（`(6.0, 3.2)`，`Foreground` `Lit` 纯白）、左上 `ScreenSpaceOverlay` Canvas `HudCyan`（像素 `(24, 24)`，纯青 `(0, 255, 255)`）。

| 采样点名称 | 世界／屏幕像素 | 覆盖交互规则 | 预期线性光强 `(R, G, B)` | 预期 sRGB 像素 `(R, G, B)`（`±2`） |
| --- | --- | --- | --- | --- |
| `M1_OverlapLit` | `(-3.0, +0.0)` / `(200, 180)` | `Gameplay` 层：`Global(0.10)` + 未遮挡 `Point(0.80 R)` + `Freeform(0.60 G)` 三光线性叠加 | `(0.90, 0.70, 0.10)` | **`(243, 218, 89)`** |
| `M2_ShadowPlusFreeform` | `(+0.0, +0.0)` / `(320, 180)` | `Gameplay` 层：处于 `WallOccluder` 遮挡 `RedPoint` 的硬阴影本影内（`Point = 0`），同时受 `Global(0.10)` + `Freeform(0.60 G)` 照亮 | `(0.10, 0.70, 0.10)` | **`(89, 218, 89)`** |
| `M3_AmbientOnly` | `(+3.0, +0.0)` / `(440, 180)` | `Gameplay` 层：位于 `Point` 与 `Freeform` 范围外，仅保留 `Global(0.10)` | `(0.10, 0.10, 0.10)` | **`(89, 89, 89)`** |
| `M4_BowtieSafe` | `(+5.5, -2.0)` / `(540, 260)` | 自交非法 `InvalidBowtieFreeform` 中心：安全跳过 `0` 泄漏，仅剩 `Global(0.10)` | `(0.10, 0.10, 0.10)` | **`(89, 89, 89)`** |
| `M5_BgLayerIsolated` | `(-0.5, +3.2)` / `(300, 52)` | `Background` 层：仅命中 `Global(0.10)`，不受仅勾选 `Gameplay` 的 `Freeform` 染绿 | `(0.10, 0.10, 0.10)` | **`(89, 89, 89)`** |
| `M6_FgUnmatched` | `(+6.0, +3.2)` / `(560, 52)` | `Foreground` `Lit` 层：未被任何激活光源包含，累积光强为纯黑 | `(0.00, 0.00, 0.00)` | **`(0, 0, 0)`** |
| `M7_CanvasUnlit` | 屏幕 `(24, 24)` | `ScreenSpaceOverlay` Canvas 恒定 `Unlit` 不受 2D 光照影响 | 直通 UI 色 | **`(0, 255, 255)`** |

### 5.3 双端后台无窗口复现与回归要求

实现单须提供 `cargo test --offline -p me-base -p me-render -p me-scene` 单元测试（覆盖 64 点上限、顺逆绕向等价、凹多边形距离场对拍、形状缓存命中率、自交／共线／倾斜诊断及事务撤销）、`me-editor --nographics --verify-light-2d-freeform <out>` 与 `me-player --nographics --headless-capture` 双端比对（同一构建候选下两套场景的双端 PNG 逐像素一致），并重跑既有 `python scripts/verify-lighting-2d.py` 确认 `assets/lighting-2d-mvp/` 全部 9 个变体零回归；临时抓图产物统一写入 `tmp/docs-artifacts/testing-batches/light-2d-freeform/` 并在批次记账后按清理纪律回收大文件。
