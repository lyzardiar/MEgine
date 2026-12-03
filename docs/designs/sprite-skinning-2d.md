# 2D Sprite 骨骼蒙皮与动画播放规格

任务 `task_6203e37a`。本规格定义 MEngine v2 首版 2D Sprite 骨骼蒙皮资产、线性混合蒙皮求值、2D 骨骼关键帧轨道、图集 UV 重映射、渲染排序与像素完美相机兼容、编辑入口及双端无窗口验收契约。基线为 `rewrite/v2`（提交 `7347712`）及已验收的上游规格：[Sprite 图集与像素相机](sprite-atlas-pixel-perfect.md) · [2D 序列帧与 Canvas 动画](sprite-canvas-animation.md) · [2D 光照与硬阴影](lighting-2d.md) · [Unity 能力路线图](unity-capability-roadmap.md)。

---

## 1. 可复用代码与模块职责

本特性严格遵守 [check-arch.py](../../scripts/check-arch.py) 架构门禁：`me-base`、`me-asset`、`me-gpu` 物理零 ECS；crate 依赖图无环；热路径零 `serde_json`；新增 Rust 源文件软上限 `600` 行、硬上限 `1000` 行。

```mermaid
flowchart LR
    Base["me-base\nAssetGuid / Mat4 / Vec2"]
    Asset["me-asset\nSpriteRig2D 资产与校验\n(零 ECS)"]
    Gpu["me-gpu\nOrderedPrimitive /\nProjectedTriangle (零 ECS)"]
    Anim["me-anim\nSkeleton / SkinMatrices /\nBonePose2D 采样"]
    Render["me-render\nSpriteSkin2D / LBS 求值 /\n图集 UV 重映射"]
    Scene["me-scene\nSceneAsset 持久化 /\n事务撤销 / 快照"]
    Hosts["me-editor & me-player\n共用加载 / 预检 / 固定步播放"]

    Base --> Asset
    Base --> Gpu
    Base --> Anim
    Asset --> Render
    Gpu --> Render
    Anim --> Render
    Asset --> Scene
    Anim --> Scene
    Render --> Scene
    Scene --> Hosts
    Anim --> Hosts
    Render --> Hosts
```

### 1.1 可复用既有代码清单

| 现有源码入口 | 已有能力 | 本规格复用方式 |
| --- | --- | --- |
| [skeleton.rs](../../crates/me-anim/src/skeleton.rs) | `Joint`、`JointPose`、`Skeleton`（拓扑序）、`SkinMatrixGpu`、`SkinMatrices::evaluate` | 2D 骨架加载后编译为 `Skeleton`（`Vec3::new(x, y, 0)`、`Quat::from_rotation_z`、`Vec3::new(sx, sy, 1)`），直接调用 `SkinMatrices::evaluate` 计算模型空间矩阵与蒙皮矩阵调色板。 |
| [clip.rs](../../crates/me-anim/src/clip.rs) | `CurveInterpMode`（`Stepped` / `Linear` / `Smooth`）、`remap_alpha` | 2D 骨骼轨道复用 `CurveInterpMode::remap_alpha`；保留旧 `JointTrack`、`AnimationClip`、`TimelinePlayer` 3D 路径零改动。 |
| [controller.rs](../../crates/me-anim/src/controller.rs) | `AnimatorController` 参数条件、触发器消费、Exit Time 判定 | 复用上游 `sprite-canvas-animation.md` 的 2D 状态机硬切机制，在状态切换至含 `BonePose2D` 轨道的 `*.anim2d.ron` 时无缝驱动蒙皮骨架。 |
| [sprite_pass.rs](../../crates/me-render/src/sprite_pass.rs) | `SpriteRenderer`、`SpriteSortKey`、`SpriteTexture`、`uv_for_source`、`uv_clamp`、`isolate_sampling` | 蒙皮实体复用同实体 `SpriteRenderer` 的源图三元组、颜色、翻转、排序层与 `order_in_layer`；共用同一 `SpriteSortKey` 与图集采样隔离函数。 |
| [sprite_assets.rs](../../crates/me-render/src/sprite_assets.rs) | `SpriteAssets::resolve`、图集页加载、代际刷新、源图回退 | Editor 与 Player 共用 `SpriteAssets::resolve` 解析当前 `SpriteTexture`；图集重烘焙或缺页回退时自动更新蒙皮三角形的 UV 与纹理槽。 |
| [ordered_quad.rs](../../crates/me-gpu/src/ordered_quad.rs) · [projected_quad.rs](../../crates/me-gpu/src/projected_quad.rs) · [ordered_quad.wgsl](../../crates/me-gpu/src/ordered_quad.wgsl) | `OrderedQuadRenderer::render_primitives`、`vs_projected`、`ProjectedTriangle`、`QuadMaterial`（含 `NEAREST_TEXEL` 与 `uv_clamp`） | 扩展 `OrderedPrimitive` 支持任意 2D 三角形批次（复用 `ProjectedTriangle` 顶点布局与 `fs_main`），在单次画家顺序 Pass 内与普通世界 Sprite、Tilemap 严格交错绘制。 |
| [pixel_perfect.rs](../../crates/me-render/src/pixel_perfect.rs) · [frame_2d.rs](../../crates/me-render/src/frame_2d.rs) | `PixelPerfectCamera2D`、参考 RT `Rw×Rh`、`reference_projection`、整数倍 `Nearest` 合成 | 蒙皮三角形在 `reference` RT 中用同一 `frame.view_proj()` 光栅化，再随世界画面统一整数倍放大。 |

### 1.2 各模块新增职责

- **`me-asset`**（新增 `sprite_rig.rs`）：定义 `ImporterKind::SpriteRig2D` 与 `*.spriterig.ron` 作者数据结构（`SpriteRig2DAsset`、`Skeleton2DAsset`、`Joint2DDef`、`SpriteSkinMesh2D`、`SkinVertex2D`、`BoneWeight2D`）；实现纯 CPU 结构校验、拓扑序检查、逆绑定矩阵奇异性检查及顶点权重校验／归一化。
- **`me-anim`**（新增 `skin2d.rs`）：定义 `JointPose2D`、`BonePoseKey2D`、`BonePoseTrack2D`、关节 ID 到运行下标的稳定映射 `Skeleton2DRuntime`、最短弧角度插值以及 2D 骨骼采样器；不依赖渲染或资产 IO。
- **`me-gpu`**（扩展 `projected_quad.rs` / `ordered_quad.rs`）：公开轻量 `SkinnedTriangle2D`（或 `OrderedPrimitive::Triangles`）构造入口，复用 `vs_projected` 与 `QuadMaterial`，保持 `OrderedQuad` 结构体字节大小不变。
- **`me-render`**（新增 `sprite_skin.rs`，`Cargo.toml` 新增单向依赖 `me-anim`）：定义 ECS 组件 `SpriteSkin2D` 与运行时姿态缓存；提取蒙皮精灵并与普通 `ExtractedSprite` 按统一 `SpriteSortKey` 排序；执行 CPU 线性混合蒙皮（LBS）、翻转镜像、图集 UV 重映射与 `OrderedPrimitive` 提交。
- **`me-scene`**（扩展 `format.rs` 与事务模块）：在 `EntityRecord` 增加 `sprite_skin_2d: Option<SerializedSpriteSkin2D>`；集成时递增场景版本号并保留旧冻结二进制归档解码；纳入 `TransactionLog` 撤销／重做与 Play／Stop 快照。
- **`me-editor` / `me-player`**：复用同一 `SpriteRig2D` 加载与预检入口；Editor 提供首版资产创建、Inspector 表单、Timeline 2D 骨骼轨道、Scene 2D 骨骼线框预览与自动化校验入口 `--verify-sprite-skinning-2d`；Player 接入相同固定子步播放与启动预检。

---

## 2. 首版骨架与带权网格资产契约

### 2.1 资产文件与侧车

- **文件扩展名**：`*.spriterig.ron`（UTF-8 RON 文本），必须配对同名 `.meta` 侧车文件。
- **侧车导入器**：`ImporterKind::SpriteRig2D`，以 `AssetMeta.guid` 作为全局唯一资产身份。移动文件时随 `.meta` 保留 GUID。
- **单文件双段结构**：首版将骨架（`skeleton`）与带权网格（`mesh`）合并于同一 `*.spriterig.ron` 资产中，确保关节 ID 表、绑定姿态与网格顶点权重原子校验和提交；内部类型保持分离，为后续多 Sprite 共享骨架预留演进接口。

### 2.2 关节稳定标识与绑定姿态

| 字段 | 类型 | 规则与约束 |
| --- | --- | --- |
| `schema_version` | `u32` | 首版固定为 `1`。未知版本拒绝加载并报错。 |
| `next_joint_id` | `u32` | 初始为 `1`（若预设 2 根骨骼则为 `3`），严格大于现有全部 `joint.id`，单调递增且绝不回收。 |
| `joints` | `Vec<Joint2DDef>` | 长度 `1..=64`。保存与加载均要求严格拓扑序（父关节索引 `<` 子关节索引）。 |
| `Joint2DDef.id` | `u32` | 非零稳定标识（`0` 保留为无效哨兵）。重命名、调整排序或增删无关关节均不改变既有 `id`。 |
| `Joint2DDef.name` | `String` | 去首尾空白后非空，且在同一骨架内区分大小写唯一。仅作显示与检索用途，禁止作运行时绑定键。 |
| `Joint2DDef.parent_id` | `Option<u32>` | `None` 表示根关节；`Some(pid)` 必须引用本骨架内位于当前关节之前的既有 `id`，禁止自引用或环。 |
| `Joint2DDef.bind_pose` | `JointPose2D` | 相对父关节的局部绑定姿态：`translation: [f32; 2]`（世界单位 `px / ppu`，Y 向上）、`rotation_deg: f32`（逆时针为正，单位度）、`scale: [f32; 2]`（默认 `[1.0, 1.0]`）。根关节相对 Sprite 局部原点（Pivot）。 |

**逆绑定矩阵求解与奇异性门禁**：
1. 加载时按拓扑序计算每个关节的绑定模型矩阵：
   $$M_{\text{bind}}[i] = M_{\text{bind}}[\text{parent}(i)] \cdot T(t_x, t_y, 0) \cdot R_z(\theta_{\text{rad}}) \cdot S(s_x, s_y, 1)$$
2. 检查所有数值有限性，并检查 2D 左上 $2\times 2$ 子矩阵行列式 $|\det(M_{2\times 2})| \ge 10^{-8}$（等价于任意关节绑定缩放分量 $|s_x|, |s_y| \ge 10^{-5}$）。不满足即判定 `SingularBindPose`，拒绝加载。
3. 求逆得到 `inverse_bind_matrix[i] = M_bind[i].inverse()`，并生成 `me_anim::Skeleton` 供 `SkinMatrices::evaluate` 直接消费。

### 2.3 带权网格与坐标系约定

| 字段 | 类型 | 规则与约束 |
| --- | --- | --- |
| `source_sprite_guid` | `AssetGuid` | 制作网格时的参考源 Sprite GUID（用于 Editor 预览与默认尺寸提示）。 |
| `source_sprite_path` | `String` | 相对项目路径提示（缺省空串），解析时以 GUID 为准。 |
| `source_sprite_slice_id` | `u32` | 参考子图 ID（`0` 表示整图）。 |
| `reference_size_px` | `[u32; 2]` | 参考源切片宽高 `[w, h]`，每轴 `>= 1`。 |
| `vertices` | `Vec<SkinVertex2D>` | 顶点数 `3..=4096`。 |
| `indices` | `Vec<u16>` | 索引数 `3..=24576`（即最多 `8192` 个三角形），必须为 `3` 的倍数；每个索引 `< vertices.len()`；单三角形三顶点索引互不相同。 |

每个 `SkinVertex2D` 包含：
- `pos_px: [f32; 2]`：源切片局部像素坐标，原点在切片左上角，X 向右，Y 向下；所有分量有限且位于 `[0.0, w] × [0.0, h]`。
- `uv_norm: Option<[f32; 2]>`：可选归一化局部 UV，缺省推导为 `[pos_px[0] / w, pos_px[1] / h]`；显式提供时须有限且位于 `[0.0, 1.0]²`。
- `influences: [BoneWeight2D; 4]`：定长 4 槽影响数组，`BoneWeight2D { joint_id: u32, weight: f32 }`；空槽填 `(joint_id: 0, weight: 0.0)`。

**绑定态局部世界坐标换算**（与 `sprite_pass.rs:193` 中 `SpriteRenderer` 严格一致）：
设运行时解析出的 `SpriteTexture` 具有 `pixels_per_unit = ppu`、`pivot = [px, py]`、逻辑尺寸 `w_world = ref_w / ppu`、`h_world = ref_h / ppu`（若同实体挂有不同尺寸的新切片，则使用新切片的自然世界尺寸），令归一化位置 `u = pos_px.x / ref_w`、`v = pos_px.y / ref_h`，则顶点在绑定姿态下的实体局部坐标为：
$$p_{\text{bind}} = \begin{bmatrix} (u - p_x) \cdot w_{\text{world}} \\ ((1.0 - v) - p_y) \cdot h_{\text{world}} \\ 0.0 \end{bmatrix}$$

### 2.4 权重校验与归一化规则

每个顶点在保存（Editor）与加载（Editor / Player）时必须通过以下 5 项校验：

1. **有限性**：所有 `weight` 必须 `is_finite()`（禁止 `NaN`、`±Inf`）。
2. **非负性**：所有 `weight >= 0.0`。
3. **关节有效性**：凡 `weight > 0.0` 的槽位，`joint_id` 必须非零且存在于本骨架 `joints` 中；同一顶点内不允许两个非零槽位引用同一 `joint_id`；`weight == 0.0` 的槽位必须满足 `joint_id == 0`（或加载规范化时清零）。
4. **非零总和**：总权重 $S = \sum_{k=0}^{3} w_k$ 必须满足 $S > 10^{-4}$。
5. **归一误差门禁**：
   - 若 $|S - 1.0| \le 10^{-2}$：视为合法文本舍入误差，加载期确定性重归一化 $w'_k = w_k / S$，保证运行时严格 $\sum w'_k = 1.0$。
   - 若 $|S - 1.0| > 10^{-2}$（含总和过大、不足或全零）：判定为致命错误 **`InvalidWeights`**。Editor 阻断保存；加载手写非法文件时记录诊断并触发第 4 节静态回退；Player 启动预检返回非零退出码。

### 2.5 作者文件示例（双关节机械臂 `TwoJointArm.spriterig.ron`）

```ron
(
    schema_version: 1,
    skeleton: (
        next_joint_id: 3,
        joints: [
            (id: 1, name: "Root", parent_id: None, bind_pose: (translation: (0.0, 0.0), rotation_deg: 0.0, scale: (1.0, 1.0))),
            (id: 2, name: "Forearm", parent_id: Some(1), bind_pose: (translation: (1.0, 0.0), rotation_deg: 0.0, scale: (1.0, 1.0))),
        ],
    ),
    mesh: (
        source_sprite_guid: ((16, 32, 48, 64, 80, 96, 112, 128, 144, 160, 176, 192, 208, 224, 240, 1)),
        source_sprite_path: "assets/sprite-skinning-2d/Sprites/TwoJointArm.png",
        source_sprite_slice_id: 5,
        reference_size_px: (16, 8),
        vertices: [
            (pos_px: (0.0, 0.0), influences: [(joint_id: 1, weight: 1.0), (joint_id: 0, weight: 0.0), (joint_id: 0, weight: 0.0), (joint_id: 0, weight: 0.0)]),
            (pos_px: (8.0, 0.0), influences: [(joint_id: 1, weight: 0.5), (joint_id: 2, weight: 0.5), (joint_id: 0, weight: 0.0), (joint_id: 0, weight: 0.0)]),
            (pos_px: (16.0, 0.0), influences: [(joint_id: 2, weight: 1.0), (joint_id: 0, weight: 0.0), (joint_id: 0, weight: 0.0), (joint_id: 0, weight: 0.0)]),
            (pos_px: (0.0, 8.0), influences: [(joint_id: 1, weight: 1.0), (joint_id: 0, weight: 0.0), (joint_id: 0, weight: 0.0), (joint_id: 0, weight: 0.0)]),
            (pos_px: (8.0, 8.0), influences: [(joint_id: 1, weight: 0.5), (joint_id: 2, weight: 0.5), (joint_id: 0, weight: 0.0), (joint_id: 0, weight: 0.0)]),
            (pos_px: (16.0, 8.0), influences: [(joint_id: 2, weight: 1.0), (joint_id: 0, weight: 0.0), (joint_id: 0, weight: 0.0), (joint_id: 0, weight: 0.0)]),
        ],
        indices: [0, 3, 4, 0, 4, 1, 1, 4, 5, 1, 5, 2],
    ),
)
```

---

## 3. 场景组件、2D 骨骼动画轨道与蒙皮求值

### 3.1 `SpriteSkin2D` 组件与场景持久化

- 在 `me-render` 新增组件 `SpriteSkin2D`（与 `SpriteRenderer` 挂载于同一实体）：
  - `enabled: bool`（默认 `true`）
  - `rig_guid: Option<AssetGuid>`（默认 `None`）
  - `rig_path: String`（默认空串，项目相对定位提示）
- `EntityRecord` 新增字段 `#[serde(default, skip_serializing_if = "Option::is_none")] pub sprite_skin_2d: Option<SerializedSpriteSkin2D>`。
- **场景版本与向后兼容**：集成提交时将 `SCENE_SCHEMA_VERSION` 由集成基线递增 `1`，同步新增对应二进制归档魔数，并完整保留 `MSCENE03`、`MSCENE04`、`MSCENE05` 及无魔数 v2 的独立冻结归档解码器。加载旧场景自动补 `sprite_skin_2d = None`，不自动写盘；显式保存保留原场景 `.meta` 与 GUID。

### 3.2 `AnimationClip2D` 骨骼轨道扩展

复用 [sprite-canvas-animation.md](sprite-canvas-animation.md) 的 `*.anim2d.ron` 格式（`version` 保持 `1`，以向后兼容枚举新增变体）、`ticks_per_second` 整型刻度、`f64` 固定子步时钟（默认 `1/60 s`）与 `AnimationPlayer2D` 显式槽位绑定。

- 新增轨道变体：
  `BonePose2D { joint_id: u32, interpolation: CurveInterpMode, keys: Vec<BonePoseKey2D> }`
- `BonePoseKey2D` 字段：`tick: u32`、`translation: [f32; 2]`、`rotation_deg: f32`、`scale: [f32; 2]`（所有分量必须有限）。
- 轨道唯一键为 `(slot, BonePose2D(joint_id))`。同一实体槽可并行包含多根关节的 `BonePose2D` 轨道以及 `SpriteRgb`、`SpriteOpacity`、`SpriteFrame` 轨道。
- **插值规则**：
  - 使用 `CurveInterpMode::remap_alpha(u)` 计算权重 $\alpha$（`Stepped` 恒取 `0.0`，`Linear` 取 `u`，`Smooth` 取 $u^2(3 - 2u)$）。
  - `translation` 与 `scale` 按分量线性插值。
  - `rotation_deg` 采用**最短弧插值**：令 $\Delta = ((r_1 - r_0 + 180.0) \bmod_{\text{euclid}} 360.0) - 180.0$，采样角为 $r_0 + \alpha \cdot \Delta$，杜绝跨越 $\pm 180^\circ$ 的整圈反转。
- **未驱动关节语义**：某关节若在当前 Clip 中无有效轨道，则保持骨架 `bind_pose`。多个 `AnimationPlayer2D` 写同一实体的同一 `joint_id` 时，沿用层级先序优先规则并记录去重冲突诊断。

### 3.3 线性混合蒙皮（LBS）求值链

在 `Stage::FixedUpdate` 完成 `AnimationPlayer2D` 采样后、`RenderExtract` 之前执行：

1. 将每个关节的采样姿态 `JointPose2D` 转为 `me_anim::JointPose`。
2. 调用 `me_anim::SkinMatrices::evaluate(&skeleton, &poses)` 生成每关节矩阵 $P_j = M_{\text{model}}[j] \cdot M_{\text{bind}}^{-1}[j]$。
3. 对网格每个顶点 $v$，计算局部蒙皮后坐标：
   $$p_{\text{skinned}} = \sum_{k=0}^{3} w_k \cdot (P_{\text{idx}(v, k)} \cdot p_{\text{bind}, v})$$
4. 若 `SpriteRenderer.flip_x` 或 `flip_y` 为 `true`，对局部坐标对应轴乘 `-1.0`（保留 Pivot 原点与实体 `WorldTransform`），且绕序翻转时保持双面可光栅化（`ordered_quad.rs` 管线 `cull_mode: None`）。
5. 乘以实体的 `WorldTransform` 矩阵与当前相机 `view_proj`，按 `indices` 每 3 个顶点封装为 `ProjectedTriangle` 写入世界 `OrderedPrimitive` 流。

---

## 4. 失效绑定回退、图集重烘焙与渲染兼容边界

### 4.1 故障分类与回退矩阵

所有诊断按 `(entity_stable_id, asset_guid, fault_code, joint_id)` 去重，故障消除后自动清除。

| 故障码 | 触发条件 | Editor 行为 | Player 行为 |
| --- | --- | --- | --- |
| `RigMissing` | `rig_guid` 无法解析或文件丢失 | 记录去重诊断；回退为同实体普通静态 `SpriteRenderer` 绘制。 | 若 `SpriteSkin2D.enabled == true`，启动预检报错并返回非零退出码；禁用则跳过。 |
| `RigInvalid` / `InvalidWeights` / `SingularBindPose` | RON 损坏、版本未知、无三角形、父关节成环、绑定缩放近零、权重含 NaN/负值/未知 `joint_id`/重复 `joint_id`/总和偏离 `1.0` 超 `1e-2` | 保存时阻断；加载时记录去重诊断（含顶点索引/关节 ID）并回退为普通静态 `SpriteRenderer`。 | 启动预检报错并返回非零退出码，不产出截图。 |
| `SpriteRendererMissing` | 实体挂有 `SpriteSkin2D` 但缺少 `SpriteRenderer` | 记录去重诊断；跳过绘制，Inspector 提示一键补挂 `SpriteRenderer`。 | 记录去重诊断并跳过该实体（不崩溃）。 |
| `UnknownJointTrack` | `AnimationClip2D` 中的 `BonePose2D(joint_id)` 在当前骨架不存在 | 严格逐轨跳过该轨道，严禁按名字或下标猜测；其余有效关节轨照常播放。 | 逐轨跳过并输出去重日志；其余有效关节轨照常播放，不中止进程。 |
| `PlayerTargetMissing` / `TargetInactive` | 播放器绑定槽目标被删或停用 | 沿用 `sprite-canvas-animation.md` 规则；被释放的蒙皮实体恢复至 `bind_pose`。 | 同左。 |
| `DrawModeConflict` | 同实体 `SpriteRenderer.draw_mode != Simple` 且启用 `SpriteSkin2D` | 记录去重告警；优先按蒙皮网格绘制并忽略九宫分块，Inspector 提示冲突。 | 同左。 |

### 4.2 图集重烘焙后的 UV 重映射

- `*.spriterig.ron` 仅存储与图集页无关的局部归一化坐标 `uv_norm ∈ [0, 1]²`，严禁写入图集页号或页内 UV。
- 渲染每帧提取时，通过 `SpriteAssets::resolve` 取得当前有效的 `SpriteTexture`（含 `texture` 槽、`texture_size`、`rect_px`、`filter`）：
  - **Linear 过滤**：顶点 UV 重映射为 `[(rect_px.x + u * rect_px.w) / tex_w, (rect_px.y + v * rect_px.h) / tex_h]`，`QuadMaterial.uv_clamp` 设置为 `texture.uv_clamp(texture.source_rect())`（向内收缩 `0.5` texel），阻断相邻图集条目溢色。
  - **Nearest 过滤**：复用 `ordered_quad.wgsl` 的 `NEAREST_TEXEL`（`filter_mode == 2`）模式，顶点传入源切片局部纹素坐标 `[u * rect_px.w, v * rect_px.h]`，`uv_clamp` 为 `texel_center_bounds([0, 0, rect_px.w, rect_px.h])`，`rect_size_radius.xy = [rect_px.x, rect_px.y]`，片元通过 `textureLoad` 精确取样。
- **不变量**：将图集 `padding_px` 从 `2` 改为 `8` 并执行 `me-cli cook`，或删除生成页触发源图回退后，`*.spriterig.ron`、`*.anim2d.ron` 与 `*.mscene.ron` **字节零变更**；Nearest 模式下渲染像素与散图逐像素完全一致。

### 4.3 排序、`Light2D` 与 `PixelPerfectCamera2D` 兼容

1. **统一画家排序**：在 `frame_2d.rs` 将世界渲染提交从 `OrderedQuadPass` 统一升级为 `OrderedPrimitivePass`（普通 Sprite 发 `OrderedPrimitive::Quad`，蒙皮 Sprite 发 `OrderedPrimitive::Triangles`）。两者按同一 `SpriteSortKey = (sorting_layer_rank, order_in_layer, quantized_world_z, hierarchy_order)` 排序，禁止按是否蒙皮拆 Pass 或重排遮挡顺序。
2. **`Light2D` 兼容**：蒙皮三角形复用 `QuadMaterial`，自动继承 `SpriteRenderer.light_mode`（`Lit / Unlit`）与 `LightMap2D` 切片采样逻辑，透明纹素同样保持 `color.a` 不泛光。
3. **`PixelPerfectCamera2D` 兼容**：
   - 启用像素完美相机时，蒙皮三角形与普通 Sprite 同样使用 `reference_projection` 渲染至 `Rw × Rh` 离屏参考 RT，再统一经 `PixelPerfectRenderer::composite` 做 `k × k` 整数倍 `Nearest` 放大，外侧黑边与 Canvas Overlay 行为保持原契约不变。
   - **顶点对齐规则**：蒙皮顶点随关节旋转做任意斜向形变，不做单顶点像素吸附（避免旋转抖动与缝隙撕裂），而是在 `Rw × Rh` 参考像素网格上光栅化并整数放大，确保最终输出画面中斜向变形边缘严格对齐 `k × k` 全同像素块。
4. **旧功能零回归**：未挂载或禁用 `SpriteSkin2D` 的 `SpriteRenderer`（Simple / Sliced / Tiled）保持原有 Quad 提交路径；`me-anim` 既有的 3D `Skeleton`、`AnimatorStateMachine`、`TimelinePlayer` 与 `AnimatorController` 保持零变更。

---

## 5. 首版制作入口、运行会话与后续范围

### 5.1 首版制作入口

- **创建资产**：`Assets > Create > 2D > Sprite Rig 2D` 生成默认双关节模板 `*.spriterig.ron` 与 `.meta`。
- **Rig 检视与编辑**：在 Project 选中 `*.spriterig.ron` 后，Inspector 提供首版表单编辑与一键校验：绑定参考源 Sprite／切片、增删改关节（自动递增 `next_joint_id`）、编辑 `bind_pose`、编辑顶点坐标与 4 槽权重、提供 **`[Normalize Weights]`** 一键归一化与 **`[Validate Rig]`** 诊断列表；非法权重或奇异绑定矩阵阻断保存。
- **实体挂载**：`Component > Rendering 2D > Sprite Skin 2D` 挂接组件，Inspector 选定 `rig_guid`、显示当前关节数／顶点数／回退告警。
- **Scene 2D 预览与 Timeline 2D**：选中蒙皮实体时，Scene 2D 绘制骨骼连线与关节圆点（仅编辑辅助，不进入 Game 视口）；Timeline 2D 模式支持为已绑定槽位添加 `BonePose2D(joint_id)` 轨道，支持标尺 Scrub、增删移键与 `Stepped / Linear / Smooth` 曲线切换。

### 5.2 编辑预览、撤销与 Play／Stop 恢复

- **撤销重做**：挂接／移除 `SpriteSkin2D`、修改 `enabled`／`rig_guid`、编辑 `BonePose2D` 关键帧均写入 `TransactionLog` 单步事务；删除被播放器绑定的蒙皮实体后按 `Ctrl+Z` 恢复实体、`SpriteSkin2D` 及播放器槽位重连。
- **Play／Stop 六要素恢复**：严格沿用 [sprite-canvas-animation.md](sprite-canvas-animation.md) 第 4 节——Edit 预览使用独立沙盒时钟，不标脏场景、不写 Undo 栈；进入 Play 前挂起预览并保存作者快照；Pause 冻结骨骼姿态，Step 推进 `1` 个固定子步；Stop 销毁运行态骨骼姿态缓存并完整恢复作者 `bind_pose`、选中项、撤销栈、脏标记、Clip 状态与挂起前的预览刻度。
- **双端播放**：Editor 与 Player 复用同一 `me-anim` 骨骼采样、`me-render` LBS 求值、`SpriteAssets::resolve` 与 `--frames N` 固定子步契约（`F0` 为初始采样，`FN` 恰含 `N` 个 `1/60 s` 固定子步）。

### 5.3 明确留给后续迭代的范围

以下能力**不在**本首版范围内，由后续专项任务推进：
1. 独立图形化 Skinning Editor（画布权重笔刷、自动轮廓提取与 Delaunay 三角剖分）。现有拓扑上的画布笔刷见 [Scene 权重笔刷规格](sprite-skinning-2d-weight-brush.md)。
2. 2D 反向动力学（IK：2-Bone Limb / FABRIK / CCD）求解器。
3. 多 Sprite 部件共享同一骨架资产与运行时换装（Sprite Library / Category Swap），见 [共享骨架与部件换装规格](sprite-skinning-2d-part-swap.md)。
4. GPU Compute / Vertex StorageBuffer 硬件蒙皮合批（首版 `<= 4096` 顶点 CPU LBS 已满足帧预算，数据结构与 `SkinMatrixGpu` 64 字节布局已为后续 GPU 路径对齐）。
5. 2D 骨骼状态机跨状态 Cross-Fade 姿态混合与动画帧事件回调。

---

## 6. 原创双关节夹具与无窗口验收

实现任务提供 `assets/sprite-skinning-2d/` 及全套配对 `.meta` 侧车。Editor `--nographics --verify-sprite-skinning-2d <out>` 复制工程至 `<out>/project/` 并通过正式编辑、保存、渲染与故障注入入口校验；同一候选的 `me-cli`、`me-editor`、`me-player` 在同一适配器上运行，产物写入 `tmp/docs-artifacts/testing-batches/sprite-skinning-2d/`。

### 6.1 原创双关节夹具定义

- **源图**：`Sprites/TwoJointArm.png`（`16 × 8` RGBA8 sRGB、`Nearest`、`PPU = 8`、`mode = Multiple`），子图 `slice_id = 5`（`name = "Arm"`, `rect_px = [0, 0, 16, 8]`, `pivot = Some([0.0, 0.5])`）：
  - 左半 `8 × 8`（`x ∈ [0, 8)`）：纯红 sRGB `(255, 0, 0, 255)`。
  - 右半 `8 × 8`（`x ∈ [8, 16)`）：纯青 sRGB `(0, 255, 255, 255)`。
- **骨架与带权网格**：`Rigs/TwoJointArm.spriterig.ron`（完整数据见第 2.5 节），2 根关节（`id: 1 Root @ (0, 0)`、`id: 2 Forearm @ (1, 0)`）、6 个顶点（`v1/v4` 为 `50%/50%` 双骨混合肘部顶点，其余为 `100%` 单骨顶点）、4 个三角形。
- **动画 Clip**：`Animations/ArmBend.anim2d.ron`（`ticks_per_second = 60`, `duration_ticks = 60`, `wrap_mode = Loop`）：
  - `BonePose2D(joint_id: 1)`：`tick 0 / 30 / 60` 均为 `translation: (0,0), rotation_deg: 0.0, scale: (1,1)`。
  - `BonePose2D(joint_id: 2)`（`Linear`）：`tick 0 -> 0.0°`、`tick 30 -> 90.0°`、`tick 60 -> 0.0°`（平移固定 `(1.0, 0.0)`，缩放固定 `(1.0, 1.0)`）。
- **相机与场景**：
  - `Bend.mscene.ron`：`320 × 180` sRGB 目标；正交相机在 `(0, 0, 10)`、朝 `-Z`、半高 `4.5`（每世界单位 `20 px`，世界 `(x, y)` 对应屏幕 `(160 + 20x, 90 - 20y)`）、清屏纯黑 `(0, 0, 0, 1)`。蒙皮实体位于 `(0, 0, 0)`，`sorting_layer = "Gameplay"`, `order_in_layer = 0`。
  - 排序对照块（位于 `Bend.mscene.ron` 的左下方独立区域，不遮挡机械臂采样点，另放一对交叠块）：在屏幕 `(168, 90)` 后方放置 `order_in_layer = -1` 纯绿普通 `SpriteRenderer`，在屏幕 `(164, 84)` 前方放置 `4 × 4 px` 的 `order_in_layer = +1` 纯蓝普通 `SpriteRenderer`，验证 `普通绿(-1) -> 蒙皮红(0) -> 普通蓝(+1)` 三层严格保序。
  - `BrokenTrack.mscene.ron`：在 `ArmBend` 基础上增加无效轨道 `BonePose2D(joint_id: 999)`。
  - `InvalidWeights.mscene.ron`：引用手写损坏 Rig（顶点 1 权重为 `[(1, 0.8), (2, 0.8)]`，总和 `1.6` 触发 `InvalidWeights`）。
  - `PixelPerfect.mscene.ron`：启用 `PixelPerfectCamera2D { reference_resolution: [320, 180], assets_pixels_per_unit: 32 }`，以 `1280 × 720`（`k = 4`）与 `1025 × 769`（`k = 3, ox = 32, oy = 114`）抓取 `F30`。

### 6.2 已知姿态顶点坐标真值表

以下为 `Bend.mscene.ron` 中 `F0`（`0°`）、`F15`（`45°`）、`F30`（`90°`）三个姿态的精确局部/世界坐标与 `320 × 180` 屏幕坐标（属性与顶点日志断言容差 `1e-3`）：

| 顶点 | 权重 `(joint_id: weight)` | `F0 (0°)` 世界 / 屏幕 | `F15 (45°)` 世界 / 屏幕 | `F30 (90°)` 世界 / 屏幕 |
| --- | --- | --- | --- | --- |
| `v0` | `(1: 1.0)` | `(0.0000, +0.5000)` / `(160.00, 80.00)` | `(0.0000, +0.5000)` / `(160.00, 80.00)` | `(0.0000, +0.5000)` / `(160.00, 80.00)` |
| `v1` | `(1: 0.5, 2: 0.5)` | `(1.0000, +0.5000)` / `(180.00, 80.00)` | `(0.8232, +0.4268)` / `(176.46, 81.46)` | `(0.7500, +0.2500)` / `(175.00, 85.00)` |
| `v2` | `(2: 1.0)` | `(2.0000, +0.5000)` / `(200.00, 80.00)` | `(1.3536, +1.0607)` / `(187.07, 68.79)` | `(0.5000, +1.0000)` / `(170.00, 70.00)` |
| `v3` | `(1: 1.0)` | `(0.0000, -0.5000)` / `(160.00, 100.00)` | `(0.0000, -0.5000)` / `(160.00, 100.00)` | `(0.0000, -0.5000)` / `(160.00, 100.00)` |
| `v4` | `(1: 0.5, 2: 0.5)` | `(1.0000, -0.5000)` / `(180.00, 100.00)` | `(1.1768, -0.4268)` / `(183.54, 98.54)` | `(1.2500, -0.2500)` / `(185.00, 95.00)` |
| `v5` | `(2: 1.0)` | `(2.0000, -0.5000)` / `(200.00, 100.00)` | `(2.0607, +0.3536)` / `(201.21, 82.93)` | `(1.5000, +1.0000)` / `(190.00, 70.00)` |

### 6.3 固定采样点像素预期表（`320 × 180` sRGB，容差 `±1`）

| 采样点 `(x, y)` | 检验目标 | `F0 (0°)` | `F15 (45°)` | `F30 (90°)` |
| --- | --- | --- | --- | --- |
| `P_upper (168, 90)` | 上臂内部（Root 固定且压住后层绿 Sprite） | 红 `(255, 0, 0)` | 红 `(255, 0, 0)` | 红 `(255, 0, 0)` |
| `P_front_order (164, 84)` | 前层普通蓝 Sprite 压住蒙皮上臂 | 蓝 `(0, 0, 255)` | 蓝 `(0, 0, 255)` | 蓝 `(0, 0, 255)` |
| `P_rest_tip (192, 95)` | 前臂水平位内部（抬起后露黑底） | 青 `(0, 255, 255)` | 黑 `(0, 0, 0)` | 黑 `(0, 0, 0)` |
| `P_mid_45 (190, 78)` | 45° 弯折前臂内部 | 黑 `(0, 0, 0)` | 青 `(0, 255, 255)` | 黑 `(0, 0, 0)` |
| `P_bent_tip (180, 76)` | 90° 竖起前臂内部 | 黑 `(0, 0, 0)` | 黑 `(0, 0, 0)` | 青 `(0, 255, 255)` |
| `P_elbow (178, 86)` | 肘部 50/50 双骨混合形变位移 | 红 `(255, 0, 0)` | —（邻近接缝不作硬断言） | 青 `(0, 255, 255)` |

### 6.4 验收项目与复现命令

1. **无效权重与失效绑定**：
   - Editor 尝试保存含负权重、未知 `joint_id` 与总和 `1.6` 的草稿，均被拦截；加载 `InvalidWeights.mscene.ron` 记录 `InvalidWeights` 并回退静态水平矩形（`P_rest_tip` 仍为青、`P_bent_tip` 为黑）。Player 加载 `InvalidWeights.mscene.ron` 返回非零退出码且不产出 PNG。
   - 加载 `BrokenTrack.mscene.ron`，记录一条去重 `UnknownJointTrack(joint_id: 999)` 诊断，`F30` 像素仍完全匹配第 6.3 节真值表。
2. **图集重烘焙与缺页回退**：
   - 基线 `Skinning.spriteatlas.ron`（`padding_px: 2`）执行 `cook` 后抓 `Bend-f30.png`；将 `padding_px` 改为 `8` 重烘焙，断言 `.spriterig.ron`、`.anim2d.ron`、`.mscene.ron` SHA-256 零变化、图集代际与页内 `rect_px` 改变、重抓 `Bend-f30-repacked.png` 与基线逐像素一致；删除生成页后源图回退同样输出一致像素。
3. **保存重开、撤销重做与 Play／Stop**：
   - Editor 挂接 `SpriteSkin2D`、在 Timeline 2D 添加／编辑并撤销一次 `BonePose2D` 键、保存重开核对 GUID 与字段；Scrub 至 `tick 15` 暂停，进 Play 取 `F0 / F15 / F30`，Pause 验证姿态冻结，Stop 验证恢复 `bind_pose`（或挂起前 `tick 15` 预览）、选中项、Undo 栈与脏标。
4. **像素完美相机与旧功能回归**：
   - `PixelPerfect.mscene.ron` 在 `1280 × 720` 下验证 `F30` 整帧由严格 `4 × 4` 全同像素块构成；在 `1025 × 769` 下验证 `(32, 114)` 偏移及留边纯黑。
   - 运行既有 `me-anim` 3D 骨骼与 `TimelinePlayer` / `AnimatorController` 单元测试，以及既有 Canvas / 旧 Sprite 无窗口验证，确保零回归。

```powershell
$ErrorActionPreference = 'Stop'
$run = Join-Path 'tmp/docs-artifacts/testing-batches/sprite-skinning-2d' ([guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Force -Path $run | Out-Null
function Invoke-Checked {
    param([string]$Exe, [string[]]$Arguments)
    & $Exe @Arguments 2>&1
    if ($LASTEXITCODE -ne 0) { throw "$Exe exited with $LASTEXITCODE" }
}

Invoke-Checked 'cargo' @('build','--locked','--release','-p','me-cli','-p','me-editor','-p','me-player')
$cli = '.\target\release\me-cli.exe'
$editor = '.\target\release\me-editor.exe'
$player = '.\target\release\me-player.exe'
Get-FileHash -Algorithm SHA256 $cli, $editor, $player

# 1. Editor 全链路验证（保存重开、撤销、Play/Stop、无效权重回退、失效轨道隔离）
Invoke-Checked $editor @('--nographics','--verify-sprite-skinning-2d',"$run/editor") | Tee-Object -FilePath "$run/editor.log"
$project = "$run/editor/project"
$scenes = 'assets/sprite-skinning-2d/scenes'

# 2. Player 双关节姿态与排序真值抓取
foreach ($f in 0, 15, 30) {
    Invoke-Checked $player @('--project',$project,'--scene',"$scenes/Bend.mscene.ron",'--width','320','--height','180','--frames',"$f",'--headless-capture',"$run/Bend-f$f.png") | Tee-Object -FilePath "$run/Bend-f$f.log"
}
Invoke-Checked $player @('--project',$project,'--scene',"$scenes/BrokenTrack.mscene.ron",'--width','320','--height','180','--frames','30','--headless-capture',"$run/BrokenTrack-f30.png") | Tee-Object -FilePath "$run/BrokenTrack-f30.log"

# 3. 图集 padding 2 -> 8 重烘焙，校验作者文件零改写与像素恒等
$packRoot = "$project/assets/sprite-skinning-2d"
$atlas = "$packRoot/Skinning.spriteatlas.ron"
$authored = @("$packRoot/Rigs/TwoJointArm.spriterig.ron","$packRoot/Animations/ArmBend.anim2d.ron","$packRoot/scenes/Bend.mscene.ron")
$before = (Get-FileHash -LiteralPath $authored).Hash -join ','
Set-Content -LiteralPath $atlas -Encoding utf8NoBOM -Value ((Get-Content -LiteralPath $atlas -Raw -Encoding utf8) -replace '\bpadding_px:\s*2\b', 'padding_px: 8')
Invoke-Checked $cli @('cook',$project) | Tee-Object -FilePath "$run/repack.log"
if (((Get-FileHash -LiteralPath $authored).Hash -join ',') -ne $before) { throw 'Atlas repack modified authored files' }
Invoke-Checked $player @('--project',$project,'--scene',"$scenes/Bend.mscene.ron",'--width','320','--height','180','--frames','30','--headless-capture',"$run/Bend-f30-repacked.png")

# 4. PixelPerfectCamera2D 对齐抓取
Invoke-Checked $player @('--project',$project,'--scene',"$scenes/PixelPerfect.mscene.ron",'--width','1280','--height','720','--frames','30','--headless-capture',"$run/PixelPerfect-1280x720-f30.png")
Invoke-Checked $player @('--project',$project,'--scene',"$scenes/PixelPerfect.mscene.ron",'--width','1025','--height','769','--frames','30','--headless-capture',"$run/PixelPerfect-1025x769-f30.png")

# 5. Player 无效权重启动失败验证
& $player --project $project --scene "$scenes/InvalidWeights.mscene.ron" --width 320 --height 180 --frames 0 --headless-capture "$run/InvalidWeights.png" 2>&1 | Tee-Object -FilePath "$run/InvalidWeights.log"
if ($LASTEXITCODE -eq 0 -or (Test-Path -LiteralPath "$run/InvalidWeights.png")) { throw 'Expected Player non-zero exit on InvalidWeights' }

# 6. 旧 3D 动画与旧 Sprite/Canvas 回归
Invoke-Checked 'cargo' @('test','--locked','-p','me-anim')
Invoke-Checked $editor @('--nographics','--verify-canvas-editor',"$run/legacy-canvas")
```
