# 3D GPU 骨骼蒙皮与 glTF 导入规格

任务 `task_da88fcf4`。本规格定义 MEngine v2 首版 3D GPU 骨骼蒙皮管线、glTF/GLB 骨架与动画导入、多实例骨骼矩阵调色板、PBR／深度／阴影／线框全通道同步蒙皮、资源生命周期及双端无窗口验收方案。基线为 `rewrite/v2`（提交 `03a518b`），遵守 [check-arch.py](../../scripts/check-arch.py) 架构门禁。

---

## 1. 当前链路缺口与模块职责

### 1.1 现状与缺口盘点

| 链路环节 | 现有代码入口 | 当前状态与缺口 |
| --- | --- | --- |
| glTF 资产烘焙 | [cooker.rs](../../crates/me-asset/src/cooker.rs) | `cook_gltf_mesh_uncached` 仅读取 `POSITION`/`NORMAL`/`TEXCOORD_0`/`TANGENT` 并输出 48 字节 `CookedVertex`。完全忽略 `JOINTS_0`、`WEIGHTS_0`、`doc.skins()`、`doc.animations()` 与节点父子层级。 |
| glTF 导入插件与编辑器导入 | [me-plugin-gltf-scene/src/lib.rs](../../plugins/me-plugin-gltf-scene/src/lib.rs) · [asset_import.rs](../../crates/me-editor/src/asset_import.rs) | 导入后仅挂载静态 `MeshRenderer`，未生成 `Skeleton`、`SkinMatrices`、`AnimatorStateMachine` 或持久化模型资产引用。 |
| 骨骼姿态求值 | [skeleton.rs](../../crates/me-anim/src/skeleton.rs) · [clip.rs](../../crates/me-anim/src/clip.rs) · [lib.rs](../../crates/me-anim/src/lib.rs) | 已有 `Joint`、`JointPose`、`Skeleton`、`SkinMatrixGpu`（64 字节 POD）、`SkinMatrices::evaluate`、`AnimationClip` 与 `AnimatorStateMachine`。缺口：`JointTrack` 未区分 `STEP`/`LINEAR`；`me-player` 未注册 `AnimPlugin`；`AnimatorController` 的演示 `bob_amp/spin_deg` 会误改蒙皮实体 `LocalTransform`。 |
| 渲染提取 | [extract.rs](../../crates/me-render/src/extract.rs) | `ExtractedMeshDraw` 未查询 `Option<&SkinMatrices>`，也无帧级共享 `skin_matrices: Vec<SkinMatrixGpu>` 与每实例调色板偏移。 |
| GPU 缓冲与渲染通道 | [resources.rs](../../crates/me-gpu/src/resources.rs) · [pbr_resources.rs](../../crates/me-render/src/pbr_resources.rs) · [pbr_pipeline.rs](../../crates/me-render/src/pbr_pipeline.rs) · [passes.rs](../../crates/me-render/src/passes.rs) | `MegaBuffer` 仅存静态 48 字节顶点流；`SharedPipelines` 无 `skin_matrices_buf`；`pbr_forward.wgsl`（主画面、深度写入与线框）与 `shadow.wgsl`（主方向光 CSM + 8 盏局部光阴影）均无骨骼蒙皮路径。 |
| 场景持久化与恢复 | [format.rs](../../crates/me-scene/src/format.rs) · [scene_ops.rs](../../crates/me-editor/src/scene_ops.rs) | `SerializedMeshRenderer` 仅存运行期易变 `mesh_id: u32`，不保存模型 GUID/路径、骨架绑定与动画播放状态；保存重开与 Play/Stop 无法重建蒙皮实例。 |

### 1.2 模块职责与依赖边界

遵守无环 DAG 与零 ECS 隔离规则（`me-base`、`me-asset`、`me-gpu` 物理零 ECS；热路径零 `serde_json`；单文件软上限 `600` 行）：

```mermaid
flowchart LR
    Base["me-base\nAssetGuid / Mat4 / Quat"]
    Asset["me-asset\nglTF 蒙皮/骨架/Clip 烘焙\nSkinVertexData (零 ECS)"]
    Gpu["me-gpu\nMegaBuffer + SkinVertexBuffer\n(零 ECS)"]
    Anim["me-anim\nSkeleton / SkinMatrices /\nAnimatorStateMachine"]
    Render["me-render\nSkinnedMesh3D / 帧级调色板 /\nPBR+Depth+Shadow+Wire 蒙皮管线"]
    Scene["me-scene\nSerializedSkinnedMesh3D /\n事务撤销 / Play 快照"]
    Plugin["me-plugin-gltf-scene &\nme-editor & me-player"]

    Base --> Asset
    Base --> Gpu
    Base --> Anim
    Asset --> Render
    Gpu --> Render
    Anim --> Render
    Asset --> Scene
    Anim --> Scene
    Render --> Scene
    Scene --> Plugin
    Anim --> Plugin
    Render --> Plugin
```

- **`me-asset`**（新增 `gltf_skin.rs`，扩展 `cooker.rs`）：解析 glTF 2.0 `skins`、`JOINTS_0`/`WEIGHTS_0`、`animations` 与节点层级；输出 24 字节 `SkinVertexData`、纯数据 `CookedSkeleton` 与 `CookedAnimClip`；升级缓存键标签为 `b"gltf_mesh_v5"`（保留静态网格零膨胀兼容）。
- **`me-anim`**（扩展 `clip.rs`、`controller.rs`）：为 `JointTrack` 增加 `interpolation: CurveInterpMode`（`Stepped` / `Linear`）；在 `AnimatorController::advance` 仅当无蒙皮或显式启用演示位移时修改 `LocalTransform`。
- **`me-gpu`**（扩展 `resources.rs`）：支持辅助蒙皮顶点流分配（或独立 `SkinStreamBuffer`）与游标重置。
- **`me-render`**（新增 `skinning_3d.rs`，扩展 `extract.rs`、`pbr_resources.rs`、`pbr_pipeline.rs`、`passes.rs`、`pbr_forward.wgsl`、`shadow.wgsl`）：管理 `SkinnedMesh3D` 组件、多实例 `skin_matrices` 打包上传、自动扩容 StorageBuffer 及 PBR／深度／阴影／线框蒙皮管线变体。
- **`me-scene`**：在 `EntityRecord` 新增 `skinned_mesh_3d: Option<SerializedSkinnedMesh3D>`，随集成基线递增场景版本号并保留旧冻结归档解码器，覆盖撤销／重做与 Play／Stop 快照。
- **`me-plugin-gltf-scene`、`me-editor`、`me-player`**：复用同一 glTF 蒙皮导入器与资源重建入口；Player 注册 `AnimPlugin` 并使用统一固定步时钟。

---

## 2. 首版关节、权重、逆绑定与坐标空间契约

### 2.1 零回归双流顶点布局

为保证既有静态大场景（如 Sun Temple、Bistro）显存与带宽零增长、且不破坏内置几何体，**保持 Stream 0 `CookedVertex`（48 字节）完全不变**，仅对含蒙皮数据的网格额外分配 Stream 1 `SkinVertexData`（24 字节）：

| 流槽位 | 结构体与步长 | 着色器属性 | 说明 |
| --- | --- | --- | --- |
| Slot 0（所有 3D 网格） | `CookedVertex`（`48 B`） | `@location(0) pos: Float32x3`<br>`@location(1) normal: Float32x3`<br>`@location(2) uv: Float32x2`<br>`@location(3) tangent: Float32x4` | 静态与蒙皮网格共用。静态网格仅绑定 Slot 0，走原有非蒙皮管线。 |
| Slot 1（仅蒙皮网格） | `SkinVertexData`（`24 B`，`#[repr(C)] Pod`） | `@location(4) joints: Uint16x4`（`[u16; 4]`）<br>`@location(5) weights: Float32x4`（`[f32; 4]`） | 仅含 `skins` 的网格分配，与 Slot 0 顶点数严格一一对应。 |

- **关节上限**：首版单骨架支持 `1..=256` 根关节（`u16` 索引无损覆盖，满足 `JOINTS_0` 的 `u8` / `u16` 两种 glTF 存储类型）。超过 `256` 根关节拒绝导入并返回结构化错误 `JointLimitExceeded`。
- **多影响集说明**：首版读取 `JOINTS_0` 与 `WEIGHTS_0`（每顶点最多 4 根骨骼）；若 glTF 存在 `JOINTS_1`/`WEIGHTS_1`，导入器记录一次性告警并忽略第 5–8 根影响后对前 4 根重归一化。

### 2.2 glTF 坐标空间、节点层级与逆绑定矩阵

1. **坐标空间一致**：glTF 2.0 与 MEngine `me-render` 均采用**右手坐标系、+Y 向上、列主序矩阵**，导入时无需手性翻转。
2. **多 Primitive 合并与网格空间**：
   - 首版单 glTF 文件按 `doc.skins().next()`（或按 `skin_index` 指定）解析骨架；同一皮肤关联的所有带蒙皮 Primitive 的顶点均处于网格局部绑定空间（Mesh Bind Space）。
   - 若 glTF 节点树中网格节点存在非单位父节点变换，而 glTF 2.0 规范明确要求蒙皮网格的 `inverseBindMatrices` 已经将网格局部空间变换至各关节局部空间、且蒙皮计算忽略网格节点自身的祖先变换（仅受骨架关节层级变换驱动），本引擎严格遵循 glTF 2.0 §3.7.3.2：运行期最终世界位置为 `WorldTransform(entity) * skin_mat * pos_bind`。
3. **拓扑序重排与关节映射**：
   - glTF `skin.joints()` 列表不保证拓扑序（子关节可能排在父关节之前），而 `me_anim::SkinMatrices::evaluate` 要求 `parent < joint_index`。
   - 导入期构建关节父子图并执行确定性拓扑排序（同层按原 `skin.joints()` 下标升序），生成重排表 `gltf_joint_to_topo: Vec<u16>`，同时将每个顶点的 `joints[k]` 与每条动画轨道的 `joint_index` 全部重映射为拓扑下标，并同步重排 `inverse_bind_matrix` 与 `rest_pose`。
   - 若某关节的父节点不在 `skin.joints()` 内但位于 glTF 场景节点树祖先中，将其祖先静态变换链合入该根关节的 `rest_pose`（仅在无父关节时），保证导出自 Blender/Unity 的带根偏移骨架不漂移。
4. **逆绑定矩阵（IBM）规则**：
   - 优先读取 `skin.reader().read_inverse_bind_matrices()`；若 glTF 省略 IBM（规范允许），则按 `Mat4::IDENTITY` 填充。
   - 对每个 IBM 检查全部 16 个分量 `is_finite()`；若存在 `NaN`/`±Inf`，判定为 `InvalidInverseBindMatrix`。
5. **glTF 动画轨道导入**：
   - 读取 `doc.animations()` 中目标节点属于 `skin.joints()` 的 `Translation`、`Rotation`、`Scale` 通道，合并采样时间点为 `me_anim::AnimationClip` 的 `JointTrack`。
   - 插值：`STEP` 映射为 `CurveInterpMode::Stepped`；`LINEAR` 映射为 `CurveInterpMode::Linear`；`CUBICSPLINE` 首版取每个关键帧的中心值分量降级为 `Linear` 并记录一次性告警。旋转四元数采样前强制归一化，避免非单位四元数引发缩放畸变。

### 2.3 无效骨骼与权重数据处理规则

导入期与运行期采用统一门禁：

| 异常情形 | 判定与处理规则 |
| --- | --- |
| 顶点权重含 `NaN`/`±Inf` 或负数 | 判定为 `InvalidWeights`：Editor 记录去重诊断并回退为静态网格渲染（绑定姿态，不崩溃）；Player 启动预检返回非零退出码。 |
| 顶点权重 `joints[k] >= joint_count`（当 `weights[k] > 0`） | 判定为 `JointIndexOutOfRange`：Editor 记录去重诊断并回退静态渲染；Player 返回非零退出码。 |
| 顶点 4 槽权重总和 $S \le 10^{-4}$（全零权重） | 判定为 `ZeroWeightSum`：Editor 告警并回退静态渲染；Player 返回非零退出码。 |
| 权重总和 $S > 10^{-4}$ 且 $|S - 1.0| > 10^{-2}$ | 判定为 `UnnormalizedWeights`：导入/保存拦截，加载损坏缓存时 Editor 回退静态渲染，Player 返回非零退出码；当 $|S - 1.0| \le 10^{-2}$ 时自动执行 $w'_k = w_k / S$ 确定性重归一化。 |
| 骨架含环、关节数 `0` 或 `> 256`、IBM 含非有限数 | 判定为 `InvalidSkeleton`：拒绝构建蒙皮流，Editor 回退静态网格，Player 返回非零退出码。 |
| 缺失 `SkinMatrices` 或运行期 `palette.len() < mesh_joint_count` | 提取阶段将该实例的 `skin_info` 置为 `(offset = 0, count = 0)`，着色器自动回退为单位矩阵绑定姿态，并记录去重告警，严禁 GPU 越界读取 StorageBuffer。 |

---

## 3. 多实例骨骼矩阵索引、GPU 上传与全通道同步

### 3.1 多实例骨骼调色板布局

同一 glTF 蒙皮网格只上传 **1 份** GPU 顶点（Slot 0 + Slot 1）与索引缓冲，多实例共享同一个 `mesh_id`：

1. **提取阶段（`extract.rs`）**：
   - `ExtractedScene` 新增 `pub skin_matrices: Vec<SkinMatrixGpu>`。每帧开始清空并固定写入槽位 `0 = SkinMatrixGpu::IDENTITY`。
   - 对每个激活的 `(Entity, &MeshRenderer, &WorldTransform, Option<&SkinMatrices>)`：
     - 若实体挂载 `SkinMatrices` 且 `mesh_has_skin_stream` 且 `palette.len() >= required_joints > 0`：记录 `skin_offset = scene.skin_matrices.len() as u32`、`joint_count = palette.len() as u32`，将 `palette` 切片一次性追加至 `scene.skin_matrices`。
     - 否则：`skin_offset = 0`、`joint_count = 0`（静态或回退态）。
   - **实例 A 与实例 B 共享同一 `mesh_id`** 时，A 获得区间 `[1, 1 + J)`，B 获得区间 `[1 + J, 1 + 2J)`，各自写入独立姿态矩阵，互不干扰。
2. **对象描述符扩展（`pbr_resources.rs` & WGSL）**：
   - `GpuDrawObject` 末尾新增 16 字节对齐字段 `skin_info: [u32; 4]`（`x = skin_offset`, `y = joint_count`, `z = 0`, `w = 0`），总大小由 `160 B` 增至 `176 B`。静态绘制路径只需忽略该字段或填 `[0, 0, 0, 0]`，零精度损失。
   - `DrawPacket` 新增 `skin_mesh: Option<SkinMeshAllocation>`（记录 Slot 1 的字节偏移与顶点数）。

### 3.2 GPU 缓冲上传与资源生命周期

- **帧级 StorageBuffer（`skin_matrices_buf`）**：
  - 初始容量：`4096` 个 `SkinMatrixGpu`（`256 KiB`），`BufferUsages::STORAGE | BufferUsages::COPY_DST`。
  - **动态扩容**：当 `scene.skin_matrices.len() > capacity` 时，按 2 倍扩容至不超过 `min(65536, device.limits().max_storage_buffer_binding_size / 64)` 矩阵；若单帧仍超上限，截断超出实例的蒙皮并回退绑定姿态 + 输出一次性告警，避免 wgpu 验证崩溃。
  - **安全生命周期**：扩容替换 `skin_matrices_buf` 发生在 `RenderGraph` 执行之前，旧 `wgpu::Buffer` 交由 wgpu 内部引用计数在已提交 GPU 命令完成后自动回收；每帧仅通过一次 `queue.write_buffer(&skin_matrices_buf, 0, cast_slice(&scene.skin_matrices))` 上传有效范围。
  - **场景切换清理**：`SceneRenderer::clear_custom_assets()` 同步重置自定义 `skin_vertex_buffer` 游标与 `skin_mesh_allocs` 表，防止场景反复切换引发显存泄漏。

### 3.3 PBR、深度、线框与阴影全通道同步蒙皮

1. **统一绑定槽**：
   - `pbr_bgl` 新增 `@binding(13)`：`var<storage, read> skin_matrices: array<mat4x4<f32>>`（`VERTEX` 可见）。
   - `shadow_bgl` 新增 `@binding(4)`：`var<storage, read> skin_matrices: array<mat4x4<f32>>`（`VERTEX` 可见）。
2. **共用蒙皮函数（`pbr_forward.wgsl` 与 `shadow.wgsl` 逻辑逐字节一致）**：
   ```wgsl
   fn compute_skin_mat(skin_info: vec4<u32>, joints: vec4<u32>, weights: vec4<f32>) -> mat4x4<f32> {
       if (skin_info.y == 0u) {
           return mat4x4<f32>(
               vec4<f32>(1.0, 0.0, 0.0, 0.0),
               vec4<f32>(0.0, 1.0, 0.0, 0.0),
               vec4<f32>(0.0, 0.0, 1.0, 0.0),
               vec4<f32>(0.0, 0.0, 0.0, 1.0),
           );
       }
       let base = skin_info.x;
       let max_j = skin_info.y - 1u;
       let j0 = min(joints.x, max_j);
       let j1 = min(joints.y, max_j);
       let j2 = min(joints.z, max_j);
       let j3 = min(joints.w, max_j);
       return skin_matrices[base + j0] * weights.x
            + skin_matrices[base + j1] * weights.y
            + skin_matrices[base + j2] * weights.z
            + skin_matrices[base + j3] * weights.w;
   }
   ```
   - **法线与切线**：在 `vs_main_skinned` 中，先计算 `let world_skin = obj.model * skin_mat;`；位置为 `world_skin * vec4(pos, 1.0)`；法线采用 `mat3x3(world_skin)` 的伴随矩阵（`adjugate_mat3`）乘 `normal` 后归一化（正确处理非均匀骨骼缩放）；切线采用 `normalize((world_skin * vec4(tangent.xyz, 0.0)).xyz)` 并保留 `tangent.w` 旋向。
3. **四通道全覆盖**：
   - **主画面 PBR + 深度写入**：`ForwardPbrPassNode`（不透明、双面、透明变体）写入 HDR 颜色与 `depth_view`（后续 `SsaoPassNode` 直接读取已蒙皮的深度缓冲，SSAO 接触阴影自然贴合蒙皮轮廓）。
   - **线框调试视图**：`vs_wire_skinned` 使用同一 `compute_skin_mat`，保证 `DebugViewMode::Wireframe` / `ShadedWireframe` 与实心模型零错位。
   - **主方向光 CSM 与 8 盏局部光阴影**：`ShadowPassNode` 对带 `skin_mesh` 的 `DrawPacket` 切换至 `shadow_skinned_pipeline` / `shadow_skinned_double_sided_pipeline` 并绑定 Slot 1，使用与主画面完全一致的 `world = obj.model * (skin_mat * vec4(pos, 1.0))` 写入深度图，确保主画面轮廓与阴影轮廓严格一致。
   - **静态回归保护**：未挂载 `skin_mesh` 的所有静态 `DrawPacket` 继续走原有 `pbr_pipeline` / `shadow_pipeline`（仅绑定 Slot 0），着色器与顶点读取零额外开销。

---

## 4. 导入入口、场景持久化与 Play／Stop 会话

### 4.1 复用现有导入与 Animator 入口

- **编辑器与插件导入**：复用 [asset_import.rs](../../crates/me-editor/src/asset_import.rs) 的 `import_single_glb`（Project 双击／拖入 `.glb`/`.gltf`）与 [me-plugin-gltf-scene](../../plugins/me-plugin-gltf-scene/src/lib.rs) 的 `import_gltf_directory`／`gltf.import_dir`。当 glTF 包含有效 `skins` 时，自动：
  1. 上传 Slot 0 静态流与 Slot 1 蒙皮流，返回共享 `mesh_id`；
  2. 为生成实体挂载 `MeshRenderer`、`SkinnedMesh3D`、`Skeleton`、`SkinMatrices` 及加载了内嵌 Clip 的 `AnimatorStateMachine`（默认停在首个 Clip 的 `t = 0`，若用户附加了 `AnimatorController` 则通过既有 `update_animator_controllers_system` 驱动状态切换与 cross-fade）。
- **Inspector 与 Animator 窗口**：复用现有 `Inspector`（在 `MeshRenderer` 下方显示 `Skinned Mesh 3D` 折叠段：模型路径/GUID、关节数、当前 Clip、播放/循环/速度与异常回退徽章）与既有 `Animator (Ctrl+9)` 窗口。

### 4.2 场景持久化、保存重开与 Play／Stop

- `EntityRecord` 新增 `#[serde(default, skip_serializing_if = "Option::is_none")] pub skinned_mesh_3d: Option<SerializedSkinnedMesh3D>`，字段包含：
  - `model_guid: Option<AssetGuid>`、`model_path: String`、`skin_index: u32`（默认 `0`）
  - `clip_name: String`、`playing: bool`（默认 `true`）、`looping: bool`（默认 `true`）、`speed: f32`（默认 `1.0`）、`initial_time: f32`（默认 `0.0`）
- **保存重开**：保存 `.mscene.ron` / `.mscene.bin` 时写入资产 GUID 与相对路径（不依赖运行期 `mesh_id`）；重新打开场景时，Editor 与 Player 共用加载器按 GUID 优先解析 glTF，去重上传共享 `mesh_id`，重建每个实体的 `Skeleton`、`SkinMatrices` 与 `AnimatorStateMachine`，并按 `initial_time` 立即采样一次初始姿态。
- **Play／Stop**：Play 前将 `SkinnedMesh3D` 与 `AnimatorStateMachine` 作者配置（`clip_name`, `initial_time`, `speed`, `playing`）纳入现有编辑快照；Play 期间在 `Stage::FixedUpdate` / `Stage::Animation` 按固定步推进并刷新 `SkinMatrices`；Stop 后销毁运行态时间与混合状态，完整还原作者快照姿态、选中项、撤销栈与脏标。

---

## 5. 原创双关节 glTF 夹具与双端验收方案

实现任务在 `assets/gpu-skinning-3d/` 提供原创自包含夹具 `Models/TwoJointBar.glb`（由仓库内确定性脚本生成，零外部版权素材）及其配对 `.meta` 与场景文件。同一候选的 `me-editor` 与 `me-player` 在同一适配器上以 `640 × 360` sRGB 执行验证，产物输出至 `tmp/docs-artifacts/testing-batches/gpu-skinning-3d/`。

### 5.1 原创双关节夹具 `TwoJointBar.glb`

- **几何**：沿 `+X` 延伸的 2 段长方柱（`x ∈ [0, 2.0]`、`y ∈ [-0.2, +0.2]`、`z ∈ [-0.2, +0.2]`，24 硬边顶点、12 三角形），`x = 0` 截面权重 `[(0, 1.0)]`，肘部 `x = 1` 截面权重 `[(0, 0.5), (1, 0.5)]`，末端 `x = 2` 截面权重 `[(1, 1.0)]`。
- **骨架（2 关节）**：关节 0 `"Root"`（`parent = None`, `rest = T(0,0,0)`, `IBM = I`）；关节 1 `"Tip"`（`parent = Some(0)`, `rest = T(1,0,0)`, `IBM = T(-1,0,0)`）。
- **内嵌动画**：
  - `"Rest"`（`1.0 s`, `loop = true`）：关节 0 与 1 均为 `0°`。
  - `"Bend90"`（`1.0 s`, `loop = true`）：关节 0 固定 `0°`；关节 1 绕 `+Z` 从 `t = 0.0 s (0°)` 线性旋转至 `t = 0.5 s (+90°)` 再回到 `t = 1.0 s (0°)`。
- **故障夹具**：`Models/InvalidWeightsBar.glb`（同几何，但肘部顶点权重为 `[0.8, 0.8, 0, 0]`，总和 `1.6` 触发 `UnnormalizedWeights`）。

### 5.2 多实例场景布局与固定姿态真值表

场景 `scenes/MultiInstance.mscene.ron`：
- **地面**：内置 `Plane` 位于 `(0, -1.0, 0)`，`base_color = [0.75, 0.75, 0.75, 1.0]`，`roughness = 0.9`，`receive_shadows = true`。
- **主方向光**：`direction = (0.0, -0.8, -0.6)`，`intensity = 3.2`，`cast_shadows = true`。
- **透视主相机**：位置 `(0.0, 3.2, 5.2)`，朝向 `(0.0, -0.2, -0.4)`，`up = (0, 1, 0)`，`fov_y = 45°`，`640 × 360`。
- **同网格双实例**（共享同一 `TwoJointBar.glb` 的 `mesh_id`）：
  - **实例 A (`Arm_Rest`)**：位于 `(-2.5, 0.2, 0.0)`，播放 `"Rest"`（`0°`），`base_color = [0.90, 0.15, 0.15, 1.0]`（红）。
  - **实例 B (`Arm_Bent`)**：位于 `(+0.5, 0.2, 0.0)`，播放 `"Bend90"`，`base_color = [0.15, 0.75, 0.90, 1.0]`（青）。

**代表顶点（正面 `z = +0.2`）在 `F30`（`t = 0.5 s`，60 Hz 固定步）的精确世界坐标与地面阴影落点（容差 `1e-3`）**：

| 顶点 | 权重 | 实例 A（`0°`）世界 / 地面阴影 `y = -1` | 实例 B（`90°`）世界 / 地面阴影 `y = -1` |
| --- | --- | --- | --- |
| `v_root_top` | `(0: 1.0)` | `(-2.500, +0.400, +0.200)` / `(-2.500, -1.000, -0.850)` | `(+0.500, +0.400, +0.200)` / `(+0.500, -1.000, -0.850)` |
| `v_elbow_top` | `(0: 0.5, 1: 0.5)` | `(-1.500, +0.400, +0.200)` / `(-1.500, -1.000, -0.850)` | `(+1.400, +0.300, +0.200)` / `(+1.400, -1.000, -0.775)` |
| `v_elbow_bot` | `(0: 0.5, 1: 0.5)` | `(-1.500, +0.000, +0.200)` / `(-1.500, -1.000, -0.550)` | `(+1.600, +0.100, +0.200)` / `(+1.600, -1.000, -0.625)` |
| `v_tip_top` | `(1: 1.0)` | `(-0.500, +0.400, +0.200)` / `(-0.500, -1.000, -0.850)` | `(+1.300, +1.200, +0.200)` / `(+1.300, -1.000, -1.450)` |
| `v_tip_bot` | `(1: 1.0)` | `(-0.500, +0.000, +0.200)` / `(-0.500, -1.000, -0.550)` | `(+1.700, +1.200, +0.200)` / `(+1.700, -1.000, -1.450)` |

**`640 × 360` 画面 7 探测点预期（比较 `F0` 与 `F30`）**：

| 探测点 `(x, y)` | 对应世界点 | `F0 (0° / 0°)` 预期 | `F30 (0° / 90°)` 预期 |
| --- | --- | --- | --- |
| `A_body_red (246, 178)` | `(-1.0, +0.2, +0.2)` | 实例 A 红臂（`R > G + 60 && R > B + 60`） | 保持红臂（不受实例 B 影响） |
| `B_bent_cyan (438, 137)` | `(+1.5, +0.8, +0.2)` | 非青（天空/受光背景） | 实例 B 青臂（`B > R + 50 && G > R + 50`） |
| `B_rest_void (477, 178)` | `(+2.1, +0.2, +0.2)` | 实例 B 青臂 | 非青（前臂已抬离水平位） |
| `A_shadow_dark (261, 205)` | `(-1.0, -1.0, -0.90)` | 暗影（`luma <= 0.65 * ref`） | 保持暗影 |
| `B_shadow_bent (402, 185)` | `(+1.5, -1.0, -1.55)` | 受光地面（`|luma - ref| <= 0.12 * ref`） | **暗影（`luma <= 0.65 * ref`，证明阴影同步蒙皮）** |
| `B_shadow_void (443, 205)` | `(+2.1, -1.0, -0.90)` | 暗影（`luma <= 0.65 * ref`） | **受光地面（`|luma - ref| <= 0.12 * ref`，无幽灵阴影）** |
| `Ground_lit_ref (320, 266)` | `(0.0, -1.0, +0.60)` | 无遮挡受光地面基准 `ref` | 同左 |

### 5.3 双端验收项目与复现命令

1. **同一网格多实例不同姿态**：核对日志确认 `Arm_Rest` 与 `Arm_Bent` 共享同一 `mesh_id` 但 `skin_offset` 不同（如 `1` 与 `3`），且 `F30` 像素满足上表全部 7 项断言。
2. **主画面与阴影／深度轮廓一致**：核对 `B_shadow_bent` 变暗与 `B_shadow_void` 变亮，证明 `ShadowPassNode` 与 `ForwardPbrPassNode` 同步执行 GPU 蒙皮。
3. **无效骨骼数据处理**：Editor 导入/打开 `InvalidWeights.mscene.ron` 记录去重 `UnnormalizedWeights` 并回退静态水平绑定态（不崩溃）；Player 启动预检返回非零退出码且不生成 PNG。
4. **保存重开与 Play／Stop**：Editor 导入 `TwoJointBar.glb` 复制生成双实例、保存重开核对 GUID 与 `SkinnedMesh3D` 字段；Play 推进至 `F30` 后 Stop，核对双实例恢复至 `t = 0` 绑定态、选中项、撤销栈与脏标完整还原。
5. **旧静态模型回归**：运行既有 `me-plugin-gltf-scene` 与静态 glTF / 内置 3D 场景验证，确认 48 字节静态路径像素与测试零回归。

```powershell
$ErrorActionPreference = 'Stop'
$run = Join-Path 'tmp/docs-artifacts/testing-batches/gpu-skinning-3d' ([guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Force -Path $run | Out-Null
function Invoke-Checked {
    param([string]$Exe, [string[]]$Arguments)
    & $Exe @Arguments 2>&1
    if ($LASTEXITCODE -ne 0) { throw "$Exe exited with $LASTEXITCODE" }
}

Invoke-Checked 'cargo' @('build','--locked','--release','-p','me-editor','-p','me-player')
$editor = '.\target\release\me-editor.exe'
$player = '.\target\release\me-player.exe'
Get-FileHash -Algorithm SHA256 $editor, $player

# 1. Editor 全链路验证（glTF 导入、多实例、保存重开、Play/Stop、无效权重回退）
Invoke-Checked $editor @('--nographics','--verify-gpu-skinning-3d',"$run/editor") | Tee-Object -FilePath "$run/editor.log"
$project = "$run/editor/project"
$scenes = 'assets/gpu-skinning-3d/scenes'

# 2. Player 多实例姿态与阴影轮廓抓取
Invoke-Checked $player @('--project',$project,'--scene',"$scenes/MultiInstance.mscene.ron",'--width','640','--height','360','--frames','0','--headless-capture',"$run/MultiInstance-f0.png") | Tee-Object -FilePath "$run/MultiInstance-f0.log"
Invoke-Checked $player @('--project',$project,'--scene',"$scenes/MultiInstance.mscene.ron",'--width','640','--height','360','--frames','30','--headless-capture',"$run/MultiInstance-f30.png") | Tee-Object -FilePath "$run/MultiInstance-f30.log"

# 3. Player 无效权重启动拒绝验证
& $player --project $project --scene "$scenes/InvalidWeights.mscene.ron" --width 640 --height 360 --frames 0 --headless-capture "$run/InvalidWeights.png" 2>&1 | Tee-Object -FilePath "$run/InvalidWeights.log"
if ($LASTEXITCODE -eq 0 -or (Test-Path -LiteralPath "$run/InvalidWeights.png")) { throw 'Expected Player non-zero exit on InvalidWeights' }

# 4. 旧静态模型与 3D 动画单元回归
Invoke-Checked 'cargo' @('test','--locked','-p','me-anim','-p','me-plugin-gltf-scene')
```
