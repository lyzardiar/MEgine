# 3D 锥形聚光灯规格

- **任务编号**：`task_f315ac5f`
- **所属分期**：[unity-capability-roadmap.md](unity-capability-roadmap.md) Phase 3B（3D 真锥形聚光灯、透视阴影与编辑器闭环）
- **实现基线**：`rewrite/v2`（含 `me-render` URP 前向管线、`MAX_LOCAL_SHADOWS = 8` 局部阴影深度数组及 `MSCENE08` 场景归档）
- **关联规格**：[frame-debugger.md](frame-debugger.md) · [script-component-lifecycle.md](script-component-lifecycle.md) · [testing-batches.md](../testing-batches.md)

---

## 1. 现状核对与模块切分

### 1.1 现有光源链路缺口核对

核查 `crates/me-editor/src/scene_ops.rs`、`crates/me-render/src/{extract,pbr_resources}.rs`、`crates/me-render/src/pbr_pipeline/urp.rs` 与 `crates/me-render/src/shaders/pbr_forward.wgsl`，当前实现存在以下 4 处缺口：

1. **创建菜单名实不符**：`GameObject > Light > Spot Light`（`scene_ops.rs:232`）实际向实体插入的是全向 `PointLight`（冷蓝白 `[0.75, 0.88, 1.0], intensity = 18.0, range = 18.0`），全仓不存在 `SpotLight` 组件或序列化记录。
2. **GPU 光源结构无方向与锥角参数**：`GpuPointLight`（`pbr_resources.rs:45`）仅有 `pos_range` 与 `color_intensity` 共 32 字节，`pbr_forward.wgsl` 仅计算距离衰减，无光轴方向与内外锥角平滑衰减分支。
3. **局部阴影矩阵硬编码朝下**：`urp.rs:144-151` 将 8 路局部阴影固定构造为朝向 `-Y`、`142°` 视场的近似投影，不支持跟随聚光灯实体旋转方向与真实外锥角动态生成透视阴影视锥。
4. **提取器漏判层级激活态**：`extract_scene_system`（`extract.rs:497-520`）提取 `DirectionalLight` 与 `PointLight` 时未校验 `SceneHierarchy::is_active(entity)`，隐藏光源实体仍会照亮场景。

### 1.2 模块职责切分与 `scripts/check-arch.py` 合规边界

| Crate | 模块职责与单文件 `<= 600` 行切分 |
| --- | --- |
| `me-render` | 1. 在 `extract.rs`（或拆分子模块 `lights.rs`）定义 `SpotLight` ECS 组件与 `ExtractedSpotLight`（或统一 `ExtractedLocalLight`），补齐全部光源的 `enabled && hierarchy.is_active(entity)` 过滤，统一沿实体局部 **`-Z` 轴** 提取聚光灯世界方向。<br/>2. 在 `pbr_resources.rs`、`urp.rs` 与 `shaders/pbr_forward.wgsl` 将局部光源 GPU 结构升级为 64 字节 `GpuLocalLight`，实现零分支开销的点光／聚光统一评估与单视锥透视阴影映射。<br/>3. 在 `overlay.rs` 新增 Scene 3D 聚光灯内外锥圆环与四棱母线 Gizmo 绘制。 |
| `me-scene` | 在 `format.rs` 新增 `SerializedSpotLight` 与 `EntityRecord.spot_light`（`#[serde(default, skip_serializing_if = "Option::is_none")]`），在 `transaction.rs` 接入属性编辑、光源类型切换与实体删除恢复撤销。 |
| `me-script` | 在 `ctx` 与全局 `ME` 受控宿主接口提供聚光灯颜色、强度、射程、内外锥角与阴影开关的只读查询及 `StagedScriptOps` 缓冲修改接口。 |
| `me-editor` / `me-player` | 修复 `GameObject > Light > Spot Light` 与 `Component > Rendering > Spot Light` 创建真 `SpotLight`；接入 Inspector 检视面板、`Lighting` 窗口实时光源列表与拾色器；提供 `--nographics --verify-spot-light-3d <输出目录>` 与 `me-player` 双端离屏验收。 |

---

## 2. 持久化字段、默认约束与旧 `PointLight` 兼容契约

### 2.1 `SpotLight` 组件与归档字段规范

`SpotLight`（`me_render::SpotLight`）与磁盘结构 `SerializedSpotLight`（`me_scene::SerializedSpotLight`）声明 `#[require(LocalTransform, WorldTransform)]` 与 `#[serde(default)]`：

| 字段 | 类型 | 缺省值 | 有效值域、非法值收敛与单位说明 |
| --- | --- | --- | --- |
| `enabled` | `bool` | `true` | 为 `false`（或实体／祖先 `SceneActive(false)`）时不进入 `ExtractedScene`、不占用 GPU 光源槽或阴影槽。 |
| `color` | `[f32; 3]` | `[1.0, 0.96, 0.90]` | 线性／标准光源 RGB 色值，每通道要求有限且钳制至 `[0.0, 1.0]`（非有限分量回退 `1.0`）。 |
| `intensity` | `f32` | `16.0` | 发光强度倍率（对齐现有 `PointLight` 量纲）。要求有限且 `[0.0, 10000.0]`；负数或 `0.0` 不贡献光照且不分配阴影槽，非有限回退 `16.0`。 |
| `range` | `f32` | `15.0` | 最大有效照射距离（世界单位／米）。要求有限且 `[0.05, 1000.0]`；小于 `0.05` 钳制为 `0.05`，非有限回退 `15.0`。 |
| `inner_angle_deg` | `f32` | **`30.0`** | **全锥顶角（Full Cone Apex Angle，度）**，对应半锥角 $\alpha_{\text{in}} = 15.0^\circ$。要求有限且钳制至 `[0.0, eff_outer_angle_deg]`（`0.0` 表示仅中心轴线全亮，从轴线立即开始平滑过渡）。 |
| `outer_angle_deg` | `f32` | **`45.0`** | **外边缘截止全锥顶角（Full Cone Apex Angle，度）**，对应半锥角 $\alpha_{\text{out}} = 22.5^\circ$。要求有限且钳制至 **`[1.0, 179.0]`**，非有限回退 `45.0`。 |
| `cast_shadows` | `bool` | `true` | 是否参与 `MAX_LOCAL_SHADOWS (8)` 局部透视阴影竞争（受全局 `RenderPipelineAsset.additional_light_shadows` 与第 4.2 节角度上限门控）。 |
| `shadow_bias` | `f32` | `0.002` | 深度比较偏移量，要求有限且钳制至 `[0.0, 0.05]`，非有限回退 `0.002`。 |
| `shadow_near` | `f32` | `0.20` | 聚光灯阴影透视视锥近裁面距离（米），运行时有效值取 `shadow_near.clamp(0.05, (eff_range * 0.25).max(0.06))`，防止近裁面越过远裁面。 |

- **内外锥角联动不变量**：
  - **运行时规范化**：提取阶段先计算 `eff_outer = outer_angle_deg.clamp(1.0, 179.0)`，再计算 `eff_inner = inner_angle_deg.clamp(0.0, eff_outer)`，保证恒有 $0^\circ \le \text{eff\_inner} \le \text{eff\_outer} \le 179^\circ$。
  - **Inspector 交互联动与原子撤销**：在编辑器拖动 `Outer Angle` 低于当前 `Inner Angle` 时，同步下推 `Inner Angle = Outer Angle`；拖动 `Inner Angle` 高于当前 `Outer Angle` 时，同步上推 `Outer Angle = Inner Angle`（上限 `179.0°`），两次字段联动写入封装为**单条 `TransactionLog` 原子撤销记录**。
- **单实体光源组件互斥**：同一实体最多挂载 `DirectionalLight`、`PointLight`、`SpotLight` 三者之一；Inspector 提供 `Type: Directional | Point | Spot` 切换下拉框，切换时在同一条撤销事务内保留共有的 `color / intensity / range / cast_shadows` 并替换为目标光源组件。
- **新建菜单默认位姿**：点击 `GameObject > Light > Spot Light`（或场景右键菜单 `CreateSpotLightBtn`）时，创建名为 `SpotLight_{count}` 的实体，默认位置 `[offset_x, 3.0, 0.0]`，默认旋转设为 **`Quat::from_rotation_x(-FRAC_PI_2)`**（绕 X 轴旋转 `-90°`），使其局部 `-Z` 光轴在新建瞬间垂直向下照射地面（世界方向 `(0, -1, 0)`）。

### 2.2 旧 `PointLight` 与历史场景兼容契约

1. **既有场景零改动兼容**：
   - `EntityRecord` 新增 `#[serde(default, skip_serializing_if = "Option::is_none")] pub spot_light: Option<SerializedSpotLight>`，按主干合入顺序递增 `SCENE_SCHEMA_VERSION` 与 `MSCENE*` 二进制魔数并保留全部历史冻结解码器。
   - 全部历史 `.mscene.ron`、`.mscene.bin` 及 5 套内置 3D JSON `.mscene`（`orca-bistro`、`orca-suntemple`、`pbr-showcase`、`pine-forest`、`abyssal-garden`）中已持久化的 `point_light` 记录**原样保持为 `PointLight`**（含历史上通过旧菜单创建并已保存为 `PointLight` 的实体，绝不按实体名称 `"SpotLight_*"` 猜测篡改其光源类型，确保既有场景光照像素 100% 零回归）。
2. **`PointLight` 激活态补齐**：同步为 `PointLight` 与 `DirectionalLight` 补齐 `SceneHierarchy::is_active(entity)` 提取过滤，隐藏旧点光源父节点时正常熄灭。

---

## 3. 朝向提取、内外光锥衰减与距离衰减数学契约

### 3.1 朝向定义与非均匀缩放鲁棒提取

与 `Camera3D` 及 `DirectionalLight`（`extract.rs:499`）严格统一，聚光灯以实体**局部 `-Z` 轴 `(0.0, 0.0, -1.0)`** 为发射正前方：

设实体 `WorldTransform::to_mat4()` 为列主序矩阵 $M$，提取局部 `-Z` 在世界空间的方向向量：
$$\mathbf{v}_{\text{raw}} = -(M \cdot [0, 0, 1, 0]^T)_{xyz} = -(M_{2,0},\; M_{2,1},\; M_{2,2})$$
- 若 $\mathbf{v}_{\text{raw}}$ 全部有限且 $\|\mathbf{v}_{\text{raw}}\|_2 \ge 10^{-5}$，单位发射方向为 $\hat{d}_{\text{spot}} = \frac{\mathbf{v}_{\text{raw}}}{\|\mathbf{v}_{\text{raw}}\|_2}$（仅由旋转与轴向符号决定，**实体正缩放不影响 `SpotLight.range` 与锥角大小**）；
- 若实体世界变换退化导致 $\|\mathbf{v}_{\text{raw}}\|_2 < 10^{-5}$ 或非有限，跳过提取该聚光灯并按实体去重记录一次 `DegenerateSpotLightTransform` 告警。

### 3.2 距离衰减与内外锥角平滑衰减闭式公式

设着色片元世界坐标为 $P$，聚光灯世界位置为 $P_L$，位移向量 $\mathbf{u} = P_L - P$，距离平方 $d^2 = \mathbf{u} \cdot \mathbf{u}$，距离 $d = \sqrt{\max(d^2, 10^{-6})}$，片元指向光源的单位向量 $\hat{l} = \mathbf{u} / d$（故光源指向片元的单位方向为 $-\hat{l}$）：

1. **距离衰减（`atten_dist`，100% 复用 `pbr_forward.wgsl` 既有窗函数反平方模型）**：
   - 当 $d \ge \text{eff\_range}$ 时：$\text{atten}_{\text{dist}} = 0.0$（硬截止，射程外零贡献）；
   - 当 $d < \text{eff\_range}$ 时：
     $$q = \frac{d}{\max(\text{eff\_range}, 10^{-4})}, \qquad w = \operatorname{clamp}(1.0 - q^4,\; 0.0,\; 1.0), \qquad \text{atten}_{\text{dist}} = \frac{w^2}{d^2 + 0.35}$$
2. **角度光锥衰减（`atten_cone`，对标 glTF `KHR_lights_punctual` 与 Unity URP）**：
   - CPU 提取阶段预计算半角余弦与线性缩放偏移参数（片元着色器内零三角函数开销）：
     $$c_{\text{in}} = \cos\!\left(\frac{\text{eff\_inner}}{2} \cdot \frac{\pi}{180}\right), \qquad c_{\text{out}} = \cos\!\left(\frac{\text{eff\_outer}}{2} \cdot \frac{\pi}{180}\right)$$
     $$\text{angle\_scale} = \frac{1.0}{\max(c_{\text{in}} - c_{\text{out}},\; 10^{-5})}, \qquad \text{angle\_offset} = -c_{\text{out}} \cdot \text{angle\_scale}$$
   - 片元偏轴角余弦为 $c = \operatorname{dot}(\hat{d}_{\text{spot}}, -\hat{l}) = -\operatorname{dot}(\hat{d}_{\text{spot}}, \hat{l})$：
     $$t = \operatorname{clamp}(c \cdot \text{angle\_scale} + \text{angle\_offset},\; 0.0,\; 1.0), \qquad \text{atten}_{\text{cone}} = t^2$$
   - **三区精确物理表现**：
     - **内锥全亮区（$\theta \le \frac{\text{eff\_inner}}{2}$，即 $c \ge c_{\text{in}}$）**：$t = 1.0 \implies \text{atten}_{\text{cone}} = \mathbf{1.0}$，直接光照亮度与同位置、同强度、同射程的 `PointLight` 完全相等；
     - **半影过渡带（$\frac{\text{eff\_inner}}{2} < \theta < \frac{\text{eff\_outer}}{2}$，即 $c_{\text{out}} < c < c_{\text{in}}$）**：$0.0 < t < 1.0$，$\text{atten}_{\text{cone}} = t^2$ 从 $1.0$ 平滑二次单调递减至 $0.0$（当 `inner == outer` 硬边聚光灯时，分母下界 $10^{-5}$ 保证无 `NaN` 除零并形成锐利截止边）；
     - **外锥暗区（$\theta \ge \frac{\text{eff\_outer}}{2}$，即 $c \le c_{\text{out}}$）**：$t = 0.0 \implies \text{atten}_{\text{cone}} = \mathbf{0.0}$，着色器在采样局部阴影与计算 BRDF 之前执行 `if (t <= 0.0) { continue; }` 提前剔除，锥外直接光照严格为 **`0`**。
3. **最终直接辐射度贡献**：
   $$L_{\text{out}} \mathrel{+}= f_{\text{BRDF}}(\hat{n}, \hat{v}, \hat{l}) \cdot \text{color} \cdot \text{intensity} \cdot (\text{atten}_{\text{dist}} \cdot \text{atten}_{\text{cone}}) \cdot S_{\text{shadow}}$$

---

## 4. GPU 统一光源缓冲、透视阴影边界与编辑器 Gizmo 接线

### 4.1 零分支兼容 `PointLight` 的 64 字节 `GpuLocalLight`

将 `lights_buf` 元素升级为 `64` 字节 `16` 字节对齐的 `GpuLocalLight`（上限保持 `MAX_LIGHTS = 256`，总缓冲仅 `16 KiB`，无需新增 BindGroup 绑定槽）：

```rust
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub(crate) struct GpuLocalLight {
    pub(crate) pos_range: [f32; 4],        // xyz = world_pos, w = eff_range
    pub(crate) color_intensity: [f32; 4],  // rgb = color, w = eff_intensity
    pub(crate) dir_scale: [f32; 4],        // xyz = spot_dir, w = angle_scale
    pub(crate) offset_shadow: [f32; 4],    // x = angle_offset, y = shadow_slot (-1.0 = 无阴影), z = shadow_bias, w = 0.0
}
```

- **旧 `PointLight` 位级恒等嵌入**：对 `PointLight` 填入 `dir_scale = [0.0, -1.0, 0.0, 0.0]`、`offset_shadow.x = 1.0`。着色器计算 `t = clamp(cd * 0.0 + 1.0, 0.0, 1.0) == 1.0`、`atten_cone = 1.0`，乘算恒等为 `1.0`，保证全部历史点光源场景零分支分流且像素位级不变。
- **超上限确定性截断**：当同场景活跃 `PointLight + SpotLight` 总数超过 `MAX_LIGHTS (256)` 时，按距主相机焦点加权评分 `(score_desc, HierarchyOrder(entity), entity.to_bits())` 取前 `256` 盏上传。

### 4.2 局部透视阴影支持范围与边界规则

1. **共享 8 槽局部阴影池（`MAX_LOCAL_SHADOWS = 8`）**：
   - 当 `RenderPipelineAsset.additional_light_shadows == true` 时，开启 `cast_shadows == true` 的 `SpotLight` 与高强度 `PointLight` 共同竞争 8 张 `1024×1024`（软件光栅 `512×512`）深度贴图槽（不再限制 `position.y >= 1.2`，低处水平手电筒或车灯聚光灯同样可投射真实阴影；已分配槽号直接写入 `GpuLocalLight.offset_shadow.y`，免除片元循环查表）。
2. **单透视视锥矩阵与防万向节死锁正交 `up` 选取**：
   - 对获配阴影槽的 `SpotLight`，构造精确匹配其光轴与外锥角的 DirectX 右手系透视矩阵：
     - **正交参考上向量**：当 $|\hat{d}_{\text{spot}} \cdot \mathbf{e}_y| < 0.99$ 时取 $\mathbf{u}_{\text{up}} = (0, 1, 0)$；当聚光灯近乎垂直朝下或朝上（$|\hat{d}_{\text{spot},y}| \ge 0.99$）时自动切为 $\mathbf{u}_{\text{up}} = (0, 0, 1)$，彻底消除 `look_at_mat4` 共线 `NaN` 奇点！
     - `light_view = look_at_mat4(pos, pos + spot_dir, u_up)`；
     - `light_proj = perspective(eff_outer.max(4.0).to_radians(), 1.0, eff_shadow_near, eff_range)`。
3. **广角阴影支持上限（`eff_outer <= 160.0°`）**：
   - 单平面透视投影在视场角趋近 $180^\circ$ 时边缘纹素密度急剧退化。规定 `SpotLight` 单视锥实时阴影的有效支持范围为 **`1.0° <= eff_outer <= 160.0°`**：
     - 当 `eff_outer <= 160.0°` 且 `cast_shadows == true` 时：正常分配阴影槽并投射软化阴影；
     - 当 `160.0° < eff_outer <= 179.0°` 且 `cast_shadows == true` 时：**直接锥形光照仍按实际角度精确渲染**，但自动跳过分配单视锥阴影槽（`shadow_slot = -1.0`），并在 Inspector 阴影栏提示 `"Realtime shadow requires Outer Angle <= 160°"`（按实体去重记 `1` 次 `WARN`：`SpotShadowAngleLimitExceeded`，不阻断渲染或退出码）。

### 4.3 Inspector、`Lighting` 面板与 Scene 3D Gizmo 接线

1. **Inspector 与 `Lighting` 窗口**：
   - 选中挂载 `SpotLight` 的实体时，Inspector 渲染 `Spot Light` 折叠面板（含 `Enabled`、`Type` 切换、拾色器 `Color`、`Intensity`、`Range`、`Inner Angle`、`Outer Angle`、`Cast Shadows`、`Shadow Bias`、`Shadow Near`）。
   - `Window > Rendering > Lighting` 的 `Realtime Lights` 列表同时展示场景内全部 `PointLight` 与 `SpotLight`（标注 `[Point]` / `[Spot]` 标签及当前是否获配实时阴影槽 `[Shadow #k]`）。
2. **Scene 3D 线框 Gizmo（`overlay.rs`）**：
   - 仅当选中 `SpotLight` 实体（或开启全局光源 Gizmo）且处于 Scene 3D 视口时绘制（**严禁出现在 `Game` 视口或 `me-player` 输出画面中**）：
     - 沿 $\hat{d}_{\text{spot}}$ 在距离 $h_{\text{vis}} = \text{eff\_range}.\text{clamp}(0.2, 60.0)$ 处计算外锥底圆半径 $R_{\text{out}} = h_{\text{vis}} \cdot \tan(\min(\alpha_{\text{out}}, 85^\circ))$ 与内锥底圆半径 $R_{\text{in}} = h_{\text{vis}} \cdot \tan(\min(\alpha_{\text{in}}, 85^\circ))$（注：当广角 $\alpha_{\text{out}} > 60^\circ$ 时，改按球面截交圆心 $P_L + \hat{d}_{\text{spot}} (r \cos\alpha)$ 与半径 $r \sin\alpha$ 绘制球冠截面圆，避免 $\tan \to \infty$ 线框爆炸！实际上对任意角度统一使用**球冠截交公式** $\text{center} = P_L + \hat{d}_{\text{spot}} (r \cos\alpha),\; \text{radius} = r \sin\alpha$ 在小角度与广角下均 100% 精确重合于真实球面射程边界 `$dist == range$`！）；
     - 用亮暖黄实线绘制外锥截交圆（`48` 段）及顶点连接圆周上、下、左、右 4 条锥母线；当 `eff_inner > 0.5°` 且 `eff_inner < eff_outer` 时用半透明内圈圆表示全亮内锥边界。

---

## 5. 双端原创光照夹具与离屏定量测量验收

### 5.1 原创校准夹具（`assets/spot-light-3d/`）

实现提交提供 `assets/spot-light-3d/scenes/Main.mscene.ron` 及配对 `.meta` 侧车。为实现无环境光干扰的纯物理定量光度测量，场景采用受控暗室配置：
- **环境与后处理隔离**：`clear_flags = SolidColor([0.0, 0.0, 0.0, 1.0])`，无 `DirectionalLight`，`amb_ibl = [0.0, 0.0]`（关闭天空漫反射与镜面 IBL），`bloom_enabled = false`，`ssao_enabled = false`，`fog_enabled = false`，`exposure_ev = 0.0`。
- **正交俯视测量相机 `MeasureCam`**：位于 `(0.0, 10.0, 0.0)` 垂直朝下看向 `(0.0, 0.0, 0.0)`（正交投影 `orthographic_size = 4.5`，分辨率 `640 × 360`，宽高比 `16:9` $\implies$ 水平世界半宽 `8.0 m`，世界地面点 `(x, 0.0, z)` 精确映射至屏幕像素 `(320 + 40 * x, 180 + 40 * z)`，`1.0 m == 40 px`！）。
- **漫反射接收地面 `GroundPlane`**：位于 `(0.0, 0.0, 0.0)`，水平法线 `(0, +1, 0)`，尺寸 `20 m × 20 m`，纯漫反射中性白材质 `base_color = [0.85, 0.85, 0.85, 1.0], metallic = 0.0, roughness = 1.0, receive_shadows = true`。
- **主测试聚光灯 `HeroSpot`**：位于 `(0.0, 4.0, 0.0)`（距地面高 $h = 4.0\text{ m}$），初始旋转 `Quat::from_rotation_x(-FRAC_PI_2)`（光轴垂直向下 $\hat{d}_{\text{spot}} = (0, -1, 0)$），`color = [1.0, 1.0, 1.0]`，`intensity = 24.0`，`range = 10.0`，**`inner_angle_deg = 30.0`（半角 $15^\circ$，地面内锥半径 $4 \tan 15^\circ = 1.072\text{ m}$）**，**`outer_angle_deg = 60.0`（半角 $30^\circ$，地面外锥半径 $4 \tan 30^\circ = 2.309\text{ m}$）**，`cast_shadows = true`。
- **可选遮挡块 `ShadowBox`**（初始 `active = false`，在阴影子步骤开启）：位于 `(0.40, 2.0, 0.0)`，尺寸 `0.3 m × 0.2 m × 0.3 m`，`cast_shadows = On`（恰好挡住射向地面 `(0.80, 0.0, 0.0)` 的光束，不遮挡原点 `(0.0, 0.0, 0.0)`）。

### 5.2 锥内、过渡带、锥外、旋转、距离与阴影的离屏定量测量预期表

在 `640 × 360` sRGB 离屏渲染图上读取采样点 `Luma = 0.2126*R + 0.7152*G + 0.0722*B`（取值 `0.0..=255.0`），Editor `Game` 视口与独立 `me-player` 双端结果须同时满足以下定量判据（同一状态下双端像素每通道差值 `<= ±1`）：

| 测试工况 | 地面探针世界坐标 `(x, 0, 0)` 与对应像素 `(px, py)` | 偏轴角 $\theta$ 与理论分区 | 定量亮度／像素真值判据 |
| --- | --- | --- | --- |
| **工况 1：基准垂直照射**<br/>（`pos=(0,4,0)`，朝 `-Y`，`inner=30°, outer=60°, range=10`） | • `P0 (0.00, 0, 0)` $\to$ `(320, 180)`<br/>• `P1 (0.80, 0, 0)` $\to$ `(352, 180)`<br/>• `P2 (1.65, 0, 0)` $\to$ `(386, 180)`<br/>• `P3 (2.80, 0, 0)` $\to$ `(432, 180)` | • `P0`: $0.0^\circ \le 15^\circ$（**锥内轴心**）<br/>• `P1`: $11.31^\circ \le 15^\circ$（**锥内边缘内侧**）<br/>• `P2`: $22.42^\circ \in (15^\circ, 30^\circ)$（**半影过渡带**，$\text{atten}_{\text{cone}} \approx 0.342$）<br/>• `P3`: $34.99^\circ > 30^\circ$（**锥外暗区**，距光源 `4.88m < range`） | 1. 严格单调递减：**`L(P0) > L(P1) > L(P2) > L(P3)`** 且 `L(P0) >= 120.0`。<br/>2. **锥内全亮验证**：在同位置换成同 `color/intensity/range` 的 `PointLight` 对照时，`P0` 与 `P1` 处 RGB 与 `PointLight` 差值 **`<= ±1`**。<br/>3. **过渡带平滑衰减验证**：`0.20 * L(P1) <= L(P2) <= 0.70 * L(P1)`（明显亮于背景且显著暗于无锥角衰减点光）。<br/>4. **锥外严格截断验证**：**`RGB(P3) == (0, 0, 0)`（容差 `<= 1`）**（对照 `PointLight` 在 `P3` 处 `L > 40`）。 |
| **工况 2：旋转朝向偏转**<br/>（绕 Z 轴偏转使光轴指向 `+X` 下方 $35^\circ$，即光轴瞄准 `(2.80, 0, 0)`） | • 原锥外点 `P3 (+2.80, 0, 0)` $\to$ `(432, 180)`<br/>• 负侧点 `P_neg (-1.20, 0, 0)` $\to$ `(272, 180)` | • `P3`: 变为旋转后**新锥内轴心（$\theta \approx 0^\circ$）**<br/>• `P_neg`: 偏离新光轴 $> 50^\circ > 30^\circ$（变为**锥外**） | **`L_rot(P3) >= 80.0`**（原全黑点被旋转光束点亮），而左侧 **`RGB_rot(P_neg) == (0, 0, 0)`（容差 `<= 1`）**。 |
| **工况 3：距离衰减与射程硬截断**<br/>（保持垂直朝 `-Y`） | 轴心点 `P0 (0.00, 0, 0)` $\to$ `(320, 180)`，依次测高度 `y = 2.5 m`、`y = 4.0 m`、`y = 7.0 m`；最后在 `y = 4.0 m` 改 `range = 3.5 m` | 轴心 $\theta = 0^\circ$，考察距离 $d \in \{2.5, 4.0, 7.0\}$ 及 $d = 4.0 > \text{range}(3.5)$ | 1. 距离单调衰减：**`L(y=2.5) > L(y=4.0) > L(y=7.0) > 10.0`**。<br/>2. 射程截断：当 `range = 3.5 < 4.0` 时，**`RGB(P0) == (0, 0, 0)`（容差 `<= 1`）**。 |
| **工况 4：实时透视阴影与开关**<br/>（恢复工况 1，激活 `ShadowBox (0.4, 2.0, 0)`） | • 未遮挡轴心 `P0 (0, 0, 0)` $\to$ `(320, 180)`<br/>• 投影落点 `P1 (0.80, 0, 0)` $\to$ `(352, 180)` | 光源 `(0,4,0)` 经遮挡块 `(0.4,2,0)` 中心线性投射至地面 `(0.8,0,0)` | 1. `cast_shadows = true` 时：`P0` 保持原亮度不变，被遮挡点 **`L_shadowed(P1) <= 0.10 * L_unshadowed(P1)`**（实测本影接近全黑）。<br/>2. 切换 `cast_shadows = false` 时：`L(P1)` 立即恢复至工况 1 的 `L_unshadowed(P1)`（差值 `<= ±1`）。 |

### 5.3 Editor 无窗口验收（`--nographics --verify-spot-light-3d`）与 Player 复现命令

Editor 验证器依次执行并断言以下 6 项检查（全部通过返回退出码 `0`）：

1. **创建入口、Inspector 联动与原子撤销**：调用 `spawn_gameobject("spot_light", ...)` 断言生成实体挂载真 `SpotLight`（且不含 `PointLight`），初始方向朝 `-Y`；测试 `Inner / Outer Angle` 越界推挤联动与单次 `Undo / Redo` 还原；保存 `.mscene.ron` 与 `.mscene.bin` 后重开，核对 `.meta` 字节未变且全部 9 个字段无损往返。
2. **四大光度与阴影工况全量断言**：按 5.2 节依次执行基准四点采样、旋转偏转、距离与射程截断、透视阴影遮挡及 `eff_outer = 170°` 广角阴影安全旁路诊断测试。
3. **Scene Gizmo 视口隔离检查**：确认选中 `SpotLight` 时 Scene 3D 视口生成锥体线框顶点，而 `Game` 视口离屏渲染与 `me-player` 输出不包含任何线框像素。
4. **`Play -> Stop` 恢复**：在 Play 模式下通过脚本修改聚光灯角度、颜色与旋转，执行 `Stop` 后断言完整还原作者初始值且 `scene_dirty == false`。
5. **双端像素一致性**：对保存的基准工况与旋转工况场景，比对 Editor `Game` 视口与独立 `me-player --headless-capture` 在 `640 × 360` 与 `1280 × 720` 下的采样像素一致（每通道误差 `<= ±1`）。
6. **旧 `PointLight` 与 PBR 大场景零回归**：加载含 `PointLight` 的历史冻结归档及 `assets/pbr-showcase/`，断言旧点光源类型未被篡改、渲染正常且退出码为 `0`。

```powershell
$proof = Join-Path 'tmp/docs-artifacts/testing-batches/spot-light-3d' ([guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Force -Path $proof | Out-Null

python scripts/check-arch.py
if ($LASTEXITCODE -ne 0) { throw "check-arch.py failed ($LASTEXITCODE)" }

cargo test --locked -p me-render -p me-scene -p me-script -p me-editor -p me-player
if ($LASTEXITCODE -ne 0) { throw "unit tests failed ($LASTEXITCODE)" }

cargo build --locked --release -p me-editor -p me-player
if ($LASTEXITCODE -ne 0) { throw "release build failed ($LASTEXITCODE)" }

$editor = '.\target\release\me-editor.exe'
$player = '.\target\release\me-player.exe'
Get-FileHash -Algorithm SHA256 $editor, $player | Tee-Object -FilePath "$proof/hashes.txt"

& $editor --nographics --verify-spot-light-3d "$proof/editor" 2>&1 | Tee-Object -FilePath "$proof/editor-verify.log"
if ($LASTEXITCODE -ne 0) { throw "me-editor --verify-spot-light-3d failed ($LASTEXITCODE)" }

$project = "$proof/editor/project"
$scene = 'assets/spot-light-3d/scenes/Main.mscene.ron'
foreach ($res in @(@{ W = 640; H = 360; Tag = '360p' }, @{ W = 1280; H = 720; Tag = '720p' })) {
    & $player --project $project --scene $scene --width $res.W --height $res.H `
        --headless-capture "$proof/spot-main-$($res.Tag).png" 2>&1 | Tee-Object -FilePath "$proof/spot-main-$($res.Tag).log"
    if ($LASTEXITCODE -ne 0) { throw "me-player $($res.Tag) failed ($LASTEXITCODE)" }
}
```
