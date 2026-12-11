# 静态 3D 导航网格烘焙与寻路规格

- **任务编号**：`task_be8cf25c`
- **所属分期**：[unity-capability-roadmap.md](unity-capability-roadmap.md) Phase 3D（3D AI 静态导航网格烘焙、确定性路径查询与单代理跟随闭环）
- **写作标准**：ASD-STE100（主动语态、短句、单一语义、零歧义）
- **坐标系与量纲约定**：右手世界坐标系（`+X` 向右、`+Y` 向上、局部 `-Z` 为正前方），长度单位为米（`m`），面积单位为平方米（`m²`），时间单位为秒（`s`），角度单位为度（`deg`），默认固定时间步长为 `Time.fixed_dt = (1.0 / 60.0) as f32`（`60 Hz`）
- **源码与门禁基线**：`crates/me-base/src/id.rs` · `crates/me-ecs/src/{scene_hierarchy.rs, transform.rs}` · `crates/me-app/src/lib.rs` · `crates/me-asset/src/{meta.rs, file.rs, tile.rs, cooker.rs}` · `crates/me-render/src/{primitives.rs, extract.rs, pbr_pipeline.rs, overlay.rs}` · `crates/me-physics/src/world3d.rs` · `crates/me-script/src/{lib.rs, model.rs, host_api.rs, runtime_api.rs, sdk_behavior.d.ts}` · `crates/me-scene/src/{lib.rs, format.rs, format/binary.rs, transaction.rs, script_host.rs}` · `crates/me-editor/src/{menus.rs, compositor.rs, frame_debugger_view.rs, scene_ops.rs}` · `crates/me-cli/src/build_cmd.rs` · [check-arch.py](../../scripts/check-arch.py) · [check-frost-asset-meta.py](../../scripts/check-frost-asset-meta.py)
- **前置规格**：[physics-3d-events-and-layers.md](physics-3d-events-and-layers.md) · [prefab-instance-overrides.md](prefab-instance-overrides.md) · [project-scene-list.md](project-scene-list.md) · [webgpu-player-build.md](webgpu-player-build.md) · [android-player-build.md](android-player-build.md)

---

## 1. 范围、架构分层与静态几何烘焙契约

### 1.1 首版范围、非目标与架构门禁边界

本规格定义 MEngine v2 首版**静态 3D 导航网格烘焙（体素高度场五步流水线）**、**可行走区域判定（最大坡度、头顶净高、台阶高度、水平净宽腐蚀）**、**烘焙产物身份与二进制格式（`*.navmesh.bin` + `.meta`）**、**确定性三维路径查询（包络投影、门户中点 A*、三维漏斗拉直、不可达与部分可达判据）**、**单代理运动学固定步跟随（`NavAgent3D`）**、**资源失效热恢复**及**零外部版权五工位双端真值夹具**。运行时动态障碍雕刻（NavMesh Obstacle Carving）、跳跃连接（Off-Mesh Link）、多套不同代理体型网格并存及多代理局部避障（RVO / ORCA）不在首版范围。

全链路保持严格无环分层依赖：`me-base -> me-nav -> me-asset -> me-render / me-script -> me-scene -> me-editor / me-player / me-web-player / me-android-player / me-cli`。新增纯算法核心包 `crates/me-nav` 仅依赖 `me-base`、`serde`、`rkyv`、`blake3`、`thiserror` 与 `tracing`，不依赖 `me-ecs`、`me-app`、`me-render`、`me-physics`、`me-scene` 或 `serde_json`。[scripts/check-arch.py](../../scripts/check-arch.py) 同步将 `"me-nav"` 加入 `ECS_FORBIDDEN_CRATES` 与 `NO_SERDE_JSON_CRATES`。因 `crates/me-scene/src/format.rs` 当前已达 `559` 行（接近 `600` 行软上限），所有新增源码模块按 `<= 280` 行独立拆分：

```mermaid
flowchart LR
    Base["me-base\nAssetGuid + Vec3 + Quat"]
    Nav["me-nav (零 ECS / 零 JSON)\n五步体素烘焙 + MENAVM01 编解码\nA* 漏斗查询 + 单代理推进纯数学"]
    Asset["me-asset::navmesh\nImporterKind::NavMesh3D\n原子配对落盘与保 GUID 重烘焙"]
    Script["me-script\nQuickJS 零 JSON 宿主桥\nfindPath3D / setDestination / stopAgent"]
    Render["me-render::nav_gizmo\n蓝色半透明可行走面与边界线框"]
    Scene["me-scene::{nav_surface, nav_agent, format::nav_3d}\nNavMeshSurface3D + NavMeshRegistry3D\nFixedUpdate 推进与 N->N+1 归档"]
    Apps["me-editor / me-player / me-cli\nNavigation 面板 + 视口硬隔离 + 闭包打包"]

    Base --> Nav
    Nav --> Asset
    Nav --> Script
    Nav --> Render
    Asset --> Scene
    Script --> Scene
    Render --> Scene
    Scene --> Apps
```

| 所属包或脚本 | 新增或修改模块路径 | 行数预算 | 核心职责与架构门禁边界 |
| :--- | :--- | :---: | :--- |
| `me-nav` | 新增 `src/{lib.rs, settings.rs, voxel.rs, heightfield.rs, distance_field.rs, contour.rs, polymesh.rs, binary.rs, query.rs, funnel.rs, agent_math.rs}` | 各文件 `<= 280` 行 | 实现 `NavBakeSettings3D`、`bake_navmesh_3d`、`MENAVM01` 二进制编解码、`NavMesh3D::find_path`、三维漏斗拉直及单代理步进纯数学。`Send + Sync`，零 ECS、零文件 I/O、零 `serde_json`。 |
| `me-asset` | 修改 `src/meta.rs`；新增 `src/navmesh.rs` | `+1` 行 / `<= 260` 行 | `ImporterKind` 新增 `NavMesh3D`；封装 `NavMeshAssetIndex`、路径安全归一化、首次原子成对发布与原位保 `AssetGuid` 重烘焙。 |
| `me-script` | 修改 `src/{host_api.rs, runtime_api.rs, host_api.js, sdk_behavior.d.ts}` | 单文件净增 `<= 65` 行 | 通过 `Snapshot` 只读通道与 `StagedOp` 缓冲命令暴露 `findPath3D`、`getAgentStatus`、`setDestination` 与 `stopAgent`，严禁引入 `serde_json`。 |
| `me-render` | 新增 `src/nav_gizmo.rs`；微调 `src/overlay.rs` | `<= 220` 行 / `+18` 行 | 在 `EditorOverlayRenderer` 中按 `(AssetGuid, revision)` 惰性缓存 GPU 缓冲，绘制深度测试蓝色半透明导航网格与门户／外边界线框。 |
| `me-scene` | 新增 `src/{nav_surface.rs, nav_agent.rs, nav_transaction.rs, format/nav_3d.rs, format/legacy/v{N}.rs}`；微调 `src/{lib.rs, format.rs, transaction.rs, script_host.rs}` | 新文件 `<= 280` 行；`format.rs` 净增 `<= 10` 行 | 定义 `NavMeshSurface3D`、`NavAgent3D`、`NavMeshRegistry3D`、六态热恢复、`step_nav_agents_3d_system`、实时源几何哈希、原子撤销事务及 `N -> N+1` 升版。 |
| `me-editor` / `me-cli` / `scripts` | 新增 `me-editor/src/{nav_panel.rs, nav_actions.rs, inspector_nav.rs}`、`me-cli/src/nav_package.rs`；修改 `scripts/{check-arch.py, check-frost-asset-meta.py}` | 各新文件 `<= 280` 行 | 注册 `Window > AI > Navigation` 停靠面板、Scene 视口三层硬隔离、`Play/Stop` 状态恢复、启用场景闭包随包及 `.navmesh.bin[.meta]` 提交门禁。 |

### 1.2 `NavBakeSettings3D` 参数表、有序清洗与单轴 `<= 2048` 硬门禁

#### 1.2.1 结构体签名与常量定义

```rust
pub const MAX_VOXEL_AXIS_DIM: u32 = 2048;
pub const MAX_VERTS_PER_POLY: usize = 6;

#[derive(
    Clone, Copy, Debug, PartialEq,
    serde::Serialize, serde::Deserialize,
    rkyv::Archive, rkyv::Serialize, rkyv::Deserialize,
)]
#[serde(default)]
pub struct NavBakeSettings3D {
    pub agent_radius: f32,
    pub agent_height: f32,
    pub max_slope_deg: f32,
    pub max_step_height: f32,
    pub cell_size: f32,
    pub cell_height: f32,
    pub min_region_area: f32,
    pub world_bounds_override: Option<([f32; 3], [f32; 3])>,
    pub include_static_colliders: bool,
}

impl Default for NavBakeSettings3D {
    fn default() -> Self {
        Self {
            agent_radius: 0.5,
            agent_height: 2.0,
            max_slope_deg: 45.0,
            max_step_height: 0.4,
            cell_size: 0.20,
            cell_height: 0.10,
            min_region_area: 1.0,
            world_bounds_override: None,
            include_static_colliders: true,
        }
    }
}
```

| 字段名 | 类型 | 默认值 | 单位 | 合法值域 | 非有限值回退 | 越界清洗动作与几何含义 |
| :--- | :--- | :---: | :---: | :--- | :---: | :--- |
| `agent_radius` | `f32` | `0.5` | `m` | `[0.05, 5.0]` | `0.5` | 执行 `v.clamp(0.05, 5.0)`。控制代理圆柱水平净宽向内腐蚀半径。 |
| `agent_height` | `f32` | `2.0` | `m` | `[0.2, 10.0]` | `2.0` | 执行 `v.clamp(0.2, 10.0)`。清洗器必须在 `max_step_height` 之前清洗本字段。 |
| `max_slope_deg` | `f32` | `45.0` | `deg` | `[0.0, 85.0]` | `45.0` | 执行 `v.clamp(0.0, 85.0)`。上限 `85.0°` 保证 $\cos(\theta_{\max}) \ge 0.08715574 > 0$，防止垂直墙面误判为可行走面。 |
| `max_step_height` | `f32` | `0.4` | `m` | `[0.0, agent_height)` | `0.4` | 取清洗后的 `ah = agent_height`，执行 `v.clamp(0.0, (ah - 1e-4).max(0.0))`，严格满足右开区间 `< agent_height`。 |
| `cell_size` | `f32` | `0.20` | `m` | `[0.05, 2.0]` | `0.20` | 执行 `v.clamp(0.05, 2.0)`。决定水平 XZ 平面体素柱边长。 |
| `cell_height` | `f32` | `0.10` | `m` | `[0.02, 1.0]` | `0.10` | 执行 `v.clamp(0.02, 1.0)`。决定垂直 Y 轴体素层高。 |
| `min_region_area` | `f32` | `1.0` | `m²` | `[0.0, 10000.0]` | `1.0` | 执行 `v.clamp(0.0, 10000.0)`。剔除水平投影面积小于该阈值的孤立连通碎块。 |
| `world_bounds_override` | `Option<([f32; 3], [f32; 3])>` | `None` | `m` | 6 个分量全有限且离散单轴 `<= 2048` | `None` | 含 `NaN`/`±Inf` 时回退 `None` 并记单次告警；某轴 `min > max` 时逐轴交换为 `(min, max)` 并记单次告警。 |
| `include_static_colliders` | `bool` | `true` | — | `{false, true}` | — | 为 `true` 时将同场景静态非传感器 `Collider3D` 转为闭合三角网并入烘焙输入。 |

#### 1.2.2 有序清洗、十进制比率量化与体素上限预检

1. **有序参数清洗（`NavBakeSettings3D::sanitize`）**：
   - 清洗器先校验并钳制 `agent_radius`、`agent_height`、`max_slope_deg`、`cell_size`、`cell_height` 与 `min_region_area`；任一字段出现非有限值或越界时，记录 1 条结构化 `NavBakeWarning::ClampedOrFallbackSetting { field }`。
   - 清洗器再用清洗后的 `agent_height` 钳制 `max_step_height`（非有限先回退 `0.4`，再执行 `clamp(0.0, agent_height - 1e-4)`）；因 `agent_height >= 0.2`，在 IEEE-754 `f32` 下 `agent_height - 1e-4` 恒严格小于 `agent_height`。
   - 清洗器最后规范化 `world_bounds_override`（非有限回退 `None` 记 `InvalidWorldBoundsOverride`；`min > max` 逐轴交换记 `SwappedWorldBoundsOverride`）。
2. **消除十进制浮点误差的比率取整函数**：
   为消除 `0.9_f32 / 0.15_f32 = 5.9999995` 等二进制浮点误差导致的 `±1` 体素跳变，烘焙器统一在 `f64` 下带 $\varepsilon_q = 10^{-6}$ 容差计算 4 个整数常量：
   $$\operatorname{ceil\_ratio}(a, b) = \max\!\left(0,\; \left\lceil \frac{\operatorname{f64}(a)}{\operatorname{f64}(b)} - 10^{-6} \right\rceil\right), \qquad \operatorname{floor\_ratio}(a, b) = \max\!\left(0,\; \left\lfloor \frac{\operatorname{f64}(a)}{\operatorname{f64}(b)} + 10^{-6} \right\rfloor\right)$$
   - 水平腐蚀格数：$r_{\text{erode}} = \operatorname{ceil\_ratio}(\text{agent\_radius},\; \text{cell\_size}) \ge 1$
   - 最小净高格数：$h_{\text{walk}} = \operatorname{ceil\_ratio}(\text{agent\_height},\; \text{cell\_height}) \ge 1$
   - 最大台阶格数：$s_{\text{step}} = \operatorname{floor\_ratio}(\text{max\_step\_height},\; \text{cell\_height}) \le h_{\text{walk}} - 1$
   - 最小连通域格数：$N_{\text{min\_cells}} = \operatorname{ceil\_ratio}(\text{min\_region\_area},\; \text{cell\_size} \cdot \text{cell\_size})$
3. **有效包围盒与单轴 `<= 2048` 内存安全门禁**：
   - 当 `world_bounds_override == Some((bmin, bmax))` 时，烘焙器剔除与 $[\mathbf{b}_{\min}, \mathbf{b}_{\max}]$ 完全不相交的输入三角形；若无剩余三角形则返回空网格 `Ok(BakedNavMesh3D::empty(settings))`。
   - 当 `world_bounds_override == None` 时，若有效输入三角形为空则直接返回 `Ok(BakedNavMesh3D::empty(settings))`；否则烘焙器对全部有效世界空间三角形顶点计算紧致包围盒 $(\mathbf{b}_{\min}, \mathbf{b}_{\max})$。
   - 在分配任何体素内存前，烘焙器用 `f64` 计算三轴离散维度：
     $$\tilde{N}_x = \max\!\left(1.0,\; \left\lceil \frac{\operatorname{f64}(b_{\max,x}) - \operatorname{f64}(b_{\min,x})}{\operatorname{f64}(\text{cell\_size})} - 10^{-6} \right\rceil\right), \quad \tilde{N}_y = \max\!\left(1.0,\; \left\lceil \frac{\operatorname{f64}(b_{\max,y}) - \operatorname{f64}(b_{\min,y})}{\operatorname{f64}(\text{cell\_height})} - 10^{-6} \right\rceil\right), \quad \tilde{N}_z = \max\!\left(1.0,\; \left\lceil \frac{\operatorname{f64}(b_{\max,z}) - \operatorname{f64}(b_{\min,z})}{\operatorname{f64}(\text{cell\_size})} - 10^{-6} \right\rceil\right)$$
   - 若任一轴满足 $\tilde{N}_a > 2048$，烘焙器立即中止并返回 `Err(NavBakeError::VoxelGridAxisExceeded { requested: [nx, ny, nz], max_axis: 2048, min_cell_size_m, min_cell_height_m })`，不分配超限高度场，也不静默篡改 `cell_size` 或截断场景边界。

### 1.3 静态烘焙几何输入筛选契约

#### 1.3.1 实体与组件级准入规则

调用方在触发烘焙前必须先执行一次 `me_ecs::propagate_transforms_system` 同步 `WorldTransform`。随后静态几何收集器 `collect_static_nav_geometry_3d` 按确定性顺序 `(HierarchyOrder(e), SiblingIndex(e), SiblingOrdinal(e))` 扫描同场景实体 $e$：

1. **层级激活门禁**：要求 `SceneHierarchy::is_active(e) == true`。自身或任一祖先挂载 `SceneActive(false)` 的实体整棵跳过。
2. **静态标志门禁**：要求实体显式挂载 `SceneStatic(true)`（对应 `EntityRecord.is_static == true`）。缺失 `SceneStatic` 或 `SceneStatic(false)` 的非静态实体全部排除。
3. **动态与运动学刚体排除门禁**：若实体挂载启用态 `RigidBody3D` 且 `rb.kind == BodyKind::Dynamic` 或 `rb.kind == BodyKind::KinematicPosition`，收集器强制排除该实体（即便同时勾选了 `SceneStatic(true)`）。仅无 `RigidBody3D`、刚体已禁用或 `rb.kind == BodyKind::Fixed` 的静态实体进入几何提取。
4. **世界变换有限性门禁（按实体单次去重告警）**：收集器检查 `WorldTransform.matrix` 全部 16 个 `f32` 分量的 `is_finite()`。若含任意 `NaN` 或 `±Inf`，收集器跳过该实体的全部网格与碰撞体，并在单次烘焙会话内对该实体输出 **最多 1 条** `NavBakeWarning::NonFiniteWorldTransform { entity_id, name }`。
5. **渲染网格源提取（`MeshRenderer`）**：当实体携带 `MeshRenderer` 时：
   - 要求 `mr.enabled == true` 且 `mr.cast_shadows != ShadowCastingMode::ShadowsOnly`（序列化值 `cast_shadows != 3`；纯阴影代理体不参与导航生成或阻挡）；
   - 支持内置 6 种标准几何体（`0 = Cube(0.5)`、`1 = Sphere(0.5, 24, 32)`、`2 = Plane(10.0)` 即 `20 m × 20 m`、`3 = Capsule(0.5, 1.0, 12, 24)`、`4 = Cylinder(0.5, 2.0, 24)`、`5 = Quad(0.5)`）以及 `mesh_id >= 6` 的已烘焙 `me_asset::CookedMesh`（缺失 CPU 网格数据时跳过该组件并记 1 条 `MissingMeshData` 告警）；
   - 忽略 `mr.transparent` 与 `mr.double_sided`，统一按几何正面绕向计算有向面法线。
6. **可选静态非传感器碰撞体源提取（`Collider3D`）**：当 `settings.include_static_colliders == true` 且实体携带启用态 `Collider3D` 时：
   - 要求 `col.is_sensor == false`（触发器 `is_sensor == true` 可穿过，严禁产生实心阻挡或可行走面）；
   - 校验形状参数与世界三轴缩放各分量有限且 `>= 1e-4`（`Capsule.half_height >= 0.0`），非法尺寸跳过并记 1 条 `InvalidStaticColliderShape` 告警；
   - 生成确定性闭合代理三角网：`Cuboid` 采用 12 三角形盒体，`Ball` 采用 `(rings = 16, sectors = 24)` 球体（世界半径 $r \cdot \max(s_x, s_y, s_z)$），`CapsuleY` 采用 `(hemi_rings = 8, sectors = 24)` 胶囊体。

#### 1.3.2 世界变换、镜像绕向修正、退化剔除与筛选真值表

设实体世界矩阵为 $\mathbf{M} \in \mathbb{R}^{4\times 4}$，左上 $3\times 3$ 线性子矩阵为 $\mathbf{A} = \mathbf{M}_{3\times 3}$，行列式 $d = \det(\mathbf{A})$。对每个局部逆时针（CCW）正面绕向索引三元组 $(i_0, i_1, i_2)$：

1. 若任一索引 `>= vertex_count`，跳过该三角形并按实体记单次 `OutOfBoundsMeshIndex` 告警。
2. 计算世界顶点 $\mathbf{p}_k = (\mathbf{M} [\mathbf{v}_{i_k}, 1]^T)_{xyz}$；含非有限分量时丢弃该三角形并按实体记单次 `NonFiniteWorldVertex` 告警。
3. **负缩放镜像绕向修正**：若 $d < -10^{-12}$（奇数个负缩放轴，如 `scale = [-1.0, 1.0, 1.0]`），收集器交换 $(\mathbf{p}_1, \mathbf{p}_2)$，使有向叉积恢复为 $|\det(\mathbf{A})|\mathbf{A}^{-T}\mathbf{n}_{\text{local}}$，确保镜像地面法线仍朝向 `+Y`。
4. **退化零面积三角形静默剔除**：计算叉积 $\mathbf{c} = (\mathbf{p}_1 - \mathbf{p}_0) \times (\mathbf{p}_2 - \mathbf{p}_0)$。当 $\|\mathbf{c}\|_2^2 \le 10^{-24}\text{ m}^4$（世界面积 $A_{\triangle} \le 0.5 \times 10^{-12}\text{ m}^2$）时，收集器静默丢弃该退化三角形（零告警）；否则归一化为单位世界面法线 $\hat{\mathbf{n}} = \mathbf{c} / \|\mathbf{c}\|_2 = (\hat{n}_x, \hat{n}_y, \hat{n}_z)$。

| 编号 | `is_active` | `SceneStatic` | `RigidBody3D` | `MeshRenderer` | `Collider3D` | 变换与几何特征 | 最终采集结果与诊断动作 |
| :---: | :---: | :---: | :---: | :--- | :--- | :--- | :--- |
| **F-01** | `true` | `true` | `None` | `enabled=true`, `Plane=2`, `On` | `None` | 有限单位变换 | **纳入** `Plane` 200 个世界三角形。 |
| **F-02** | `true` | `true` | `Some(Fixed)` | `enabled=true`, `GltfMesh(#6)`, `On` | `None` | 有限变换 | **纳入** `CookedMesh` 全部非退化世界三角形。 |
| **F-03** | `false`（祖先失活） | `true` | `None` | `enabled=true`, `Cube=0`, `On` | `Some(sensor=false)` | 有限变换 | **全部排除**（祖先失活阻断整棵子树）。 |
| **F-04** | `true` | `false` | `None` | `enabled=true`, `Cube=0`, `On` | `Some(sensor=false)` | 有限变换 | **全部排除**（非静态实体不参与烘焙）。 |
| **F-05** | `true` | `true` | `Some(Dynamic)` | `enabled=true`, `Cube=0`, `On` | `Some(sensor=false)` | 有限变换 | **全部排除**（动力学刚体强制优先排除）。 |
| **F-06** | `true` | `true` | `Some(KinematicPosition)` | `enabled=true`, `Cube=0`, `On` | `Some(sensor=false)` | 有限变换 | **全部排除**（运动学刚体强制排除）。 |
| **F-07** | `true` | `true` | `None` | `enabled=true`, `Cube=0`, `ShadowsOnly` | `None` | 有限变换 | **全部排除**（纯阴影代理网格不入图）。 |
| **F-08** | `true` | `true` | `None` | `enabled=true`, `Cube=0`, `ShadowsOnly` | `Some(Cuboid, sensor=false)` | `include_static_colliders=true` | **仅纳入 `Collider3D`** 12 个代理三角形，排除 `ShadowsOnly` 网格。 |
| **F-09** | `true` | `true` | `None` | `None`（不可见空气墙） | `Some(Cuboid, sensor=false)` | `include_static_colliders=true` | **纳入 `Collider3D`** 12 个代理三角形作为静态阻挡／地面。 |
| **F-10** | `true` | `true` | `None` | `None` | `Some(Cuboid, sensor=true)` | `include_static_colliders=true` | **全部排除**（传感器触发区不阻挡导航）。 |
| **F-11** | `true` | `true` | `None` | `enabled=false`, `Cube=0`, `On` | `None` | 有限变换 | **全部排除**（禁用态 `MeshRenderer` 不采集）。 |
| **F-12** | `true` | `true` | `None` | `enabled=true`, `Plane=2`, `On` | `None` | 镜像缩放 `[-1, 1, 1]` | **纳入**，交换 $(\mathbf{p}_1, \mathbf{p}_2)$ 后法线保持 $(0, +1, 0)$。 |
| **F-13** | `true` | `true` | `None` | `enabled=true`, 含共线退化面 | `None` | $\|\mathbf{c}\|_2 \le 10^{-12}$ | **剔除退化面**，保留同网格其余有效三角形，零告警。 |
| **F-14** | `true` | `true` | `None` | `enabled=true`, `Cube=0`, `On` | `Some(sensor=false)` | `translation.x = NaN` | **整体验证跳过**，输出 **1 条** `NonFiniteWorldTransform` 告警。 |

### 1.4 纯 Rust 体素高度场五步烘焙流水线与精确不等式

#### 步骤 1：坡度判定与实心体素光栅化（`voxel.rs`）

1. **世界面法线坡度分类不等式**：令 $c_{\text{slope}} = \cos\!\big(\text{max\_slope\_deg} \cdot \frac{\pi}{180}\big)$（`f32`）。三角形标记为可行走顶面（`walkable = true`）当且仅当：
   $$\hat{n}_y > 0 \quad \land \quad \hat{n}_y \ge \cos(\text{max\_slope\_deg})$$
   满足 $0 < \hat{n}_y < \cos(\text{max\_slope\_deg})$ 的陡坡以及 $\hat{n}_y \le 0$ 的垂直墙面、底面与天花板，一律标记为不可行走实心阻挡面（`walkable = false`）。
2. **水平柱体裁剪与垂直墙面内偏决胜**：体素柱 $(i_x, i_z) \in [0, N_x - 1] \times [0, N_z - 1]$ 对应 $[b_{\min,x} + i_x c_s,\; b_{\min,x} + (i_x + 1)c_s] \times [b_{\min,z} + i_z c_s,\; b_{\min,z} + (i_z + 1)c_s]$（$c_s = \text{cell\_size}$，$c_h = \text{cell\_height}$）：
   - **非垂直三角形（$|\hat{n}_y| > 10^{-6}$）**：执行 Sutherland-Hodgman 四平面凸裁剪；仅当裁剪多边形在 XZ 平面的投影面积严格大于 $10^{-10} c_s^2$（与柱体开内部有正面积交集）时，取裁剪多边形高度极值 $[y_{\text{frag},\min}, y_{\text{frag},\max}]$ 写入实心区间（仅边界相切不侵占邻柱）。
   - **垂直墙面三角形（$|\hat{n}_y| \le 10^{-6}$）**：先沿实心内侧施加决胜偏移 $\mathbf{p}'_{xz} = \mathbf{p}_{xz} - 10^{-5} c_s \cdot (\hat{n}_x, \hat{n}_z)$（使精确落在整数网格线上的闭合盒体外侧面归入盒体自身体素柱，不侵占相邻走廊，同时使独立薄板落入唯一单列），再按 2D 线段裁剪写入命中柱体的高度区间。
3. **垂直高度量化与同柱区间最高顶面仲裁**：
   $$s_{\min} = \operatorname{clamp}\!\left(\left\lfloor \frac{y_{\text{frag},\min} - b_{\min,y}}{c_h} + 10^{-5} \right\rfloor,\; 0,\; N_y\right), \qquad s_{\max} = \operatorname{clamp}\!\left(\left\lceil \frac{y_{\text{frag},\max} - b_{\min,y}}{c_h} - 10^{-5} \right\rceil,\; s_{\min},\; N_y\right)$$
   同柱 $(i_x, i_z)$ 内重叠或首尾相接（$\max(s_{\min,A}, s_{\min,B}) \le \min(s_{\max,A}, s_{\max,B})$）的两区间合并为 $M = [\min(s_{\min,A}, s_{\min,B}),\; \max(s_{\max,A}, s_{\max,B}),\; w_M]$，其中 $w_M = (s_{\max,A} == s_{\max,M} \land w_A) \lor (s_{\max,B} == s_{\max,M} \land w_B)$（立于地面之上的高墙使合并顶面变为 `false`；盒体侧墙与顶面平齐合并后顶面保持 `true`）。

#### 步骤 2：开区间头顶净高过滤与四邻域台阶连通（`heightfield.rs`）

1. **开区间头顶净高不等式**：对柱内有序实心区间 $S_0, \dots, S_{m-1}$ 中满足 `walkable == true` 的 $S_k$，取上方最近阻挡底面 $s_{\text{ceil}}(S_k) = s_{\min}(S_{k+1})$（露天顶层 $k = m - 1$ 取 `u32::MAX`）。仅当满足：
   $$s_{\text{ceil}}(S_k) - s_{\max}(S_k) \ge h_{\text{walk}} = \operatorname{ceil\_ratio}(\text{agent\_height},\; \text{cell\_height})$$
   时，高度场构建器保留 $S_k$ 为可行走开区间；否则因头顶低矮阻挡将其剔除。
2. **四邻域台阶攀爬与跨格门楣净空不等式**：对可行走开区间 $u$ 与正交四方向 $d \in \{0: (-1,0),\; 1: (0,+1),\; 2: (+1,0),\; 3: (0,-1)\}$ 邻柱中的可行走开区间 $v$，建立双向连通的充要条件为同时满足：
   $$\big|s_{\max}(u) - s_{\max}(v)\big| \le s_{\text{step}} \quad \land \quad \min\!\big(s_{\text{ceil}}(u), s_{\text{ceil}}(v)\big) - \max\!\big(s_{\max}(u), s_{\max}(v)\big) \ge h_{\text{walk}}$$
   同邻柱存在多个候选时取 $|s_{\max}(u) - s_{\max}(v)|$ 最小者（平局取 $s_{\max}(v)$ 较小者），且要求双向互选一致；其余方向记为 `None`（悬崖或墙壁边界）。

#### 步骤 3：`(2, 3)` 倒角距离场水平净宽腐蚀与闭式通道宽度定理（`distance_field.rs`）

1. **双遍倒角距离场与向内腐蚀**：存在任一正交方向 `con[u][d] == None` 的边界区间初值置 `dist[u] = 0`，内部区间置 `u16::MAX - 4`；遍 1（`iz: 0..Nz, ix: 0..Nx`）与遍 2（逆序）分别对正交邻格更新 `+2`、对两跳对角邻格更新 `+3`。凡满足：
   $$\text{dist}[u] < 2 \cdot r_{\text{erode}}$$
   的区间一律腐蚀为不可行走，并同步断开指向已腐蚀区间的四邻域边。
2. **通道物理净宽 $W$ 必断与必通闭式证明**：设平行墙壁物理净宽为 $W = x_R - x_L > 0$，光栅化后通道开区间连续格数为 $K$，一维精确距离场给出腐蚀后存活列数 $K_{\text{survive}} = \max(0,\; K - 2 r_{\text{erode}})$：
   - **必断性（$W < 2 r_{\text{erode}} c_s \implies K_{\text{survive}} = 0$）**：因 $K \le \lfloor u_R \rfloor - \lceil u_L \rceil \le u_R - u_L = W / c_s < 2 r_{\text{erode}}$ 且 $K \in \mathbb{Z}$，必有 $K \le 2 r_{\text{erode}} - 1$，对任意网格相位通道 100% 断开（默认参数下 $W < 1.20\text{ m}$ 必断，故一切 $W < 2 \cdot \text{agent\_radius} = 1.00\text{ m}$ 的窄缝恒彻底阻断）。
   - **必通性（$W \ge (2 r_{\text{erode}} + 2) c_s \implies K_{\text{survive}} \ge 1$）**：因 $K > (u_R - 1) - (u_L + 1) = W / c_s - 2 \ge 2 r_{\text{erode}}$ 且 $K \in \mathbb{Z}$，必有 $K \ge 2 r_{\text{erode}} + 1$，对任意亚体素网格相位至少保留 $1$ 列贯通体素（默认参数下 $W \ge 1.60\text{ m}$ 恒连通）。

#### 步骤 4–5：碎块过滤、轮廓简化、凸多边形合并与 `island_id` 确定性编号（`contour.rs`, `polymesh.rs`）

1. **最小面积碎块过滤与单连通分割**：按 `(iz, ix, span_idx)` 升序执行四邻域 BFS，清除格数 $|C_m| < N_{\text{min\_cells}}$（面积 $< \text{min\_region\_area}$）的孤立碎块；再按距离场分水岭扩张划分为无孔洞、同柱无上下自重叠的单连通子区域 $R_k$。
2. **共享门户顶点锁定与轮廓简化**：逆时针追踪子区域边界，格角点高度取关联同区域区间顶面最大值 $y_v = b_{\min,y} + \max s_{\max}(u) \cdot c_h$；锁定全部多区域交汇门户端点，仅对纯障碍外边界段执行 XZ 平面 Ramer-Douglas-Peucker 简化（横向容差 $\varepsilon_{\text{xz}} = 0.5 c_s$，单边最大长度 $L_{\max} = 12.0\text{ m}$），保证相邻区域门户边逐顶点严丝合缝、零 T 型裂缝。
3. **凸多边形合并与 `island_id: u32` 充要不变量**：执行确定性耳切三角剖分后，在保持水平投影严格凸、法线夹角 $\le 5^\circ$ 且顶点数 $\le \text{MAX\_VERTS\_PER\_POLY}\ (6)$ 约束下贪心合并为凸多边形 `NavPoly3D`，同时生成扇形展开三角网 `triangles` 与 `triangle_poly_ids`；最后在门户无向图上按最小 `poly_id` 升序执行 BFS 分配连续递增的 `island_id: u32`（`0..island_count`），严格满足：
   $$\forall P_a, P_b \in \text{polygons}:\quad P_a.\text{island\_id} == P_b.\text{island\_id} \;\Longleftrightarrow\; P_a \text{ 与 } P_b \text{ 存在门户连通路径}$$

```rust
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
pub struct NavPoly3D {
    pub vertex_indices: Vec<u32>,         // 长度 3..=6，从 +Y 俯视 XZ 逆时针绕向
    pub neighbors: Vec<Option<u32>>,      // 与 vertex_indices 等长；第 i 条有向边 (v[i] -> v[(i+1)%K]) 的邻接多边形下标
    pub island_id: u32,                   // 0..island_count 门户连通分量编号
    pub area_m2: f32,                     // 水平 XZ 投影面积 (>= 0.0)
    pub aabb_min: [f32; 3],
    pub aabb_max: [f32; 3],
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
pub struct BakedNavMesh3D {
    pub settings: NavBakeSettings3D,
    pub bounds_min: [f32; 3],
    pub bounds_max: [f32; 3],
    pub vertices: Vec<[f32; 3]>,
    pub polygons: Vec<NavPoly3D>,
    pub triangles: Vec<[u32; 3]>,         // 由 polygons 扇形展开 (v[0], v[m], v[m+1]) 生成的三角网
    pub triangle_poly_ids: Vec<u32>,      // 每个三角形归属的 polygons 下标
    pub island_count: u32,
}
```

#### 1.4.1 默认烘焙参数边界验算速查表

| 判定维度 | 离散公式与默认导出值 | 刚好通过用例（保留／连通） | 刚好阻断用例（剔除／断开） |
| :--- | :--- | :--- | :--- |
| **坡度判定** | $c_{\text{slope}} = \cos(45^\circ) = 0.70710677$ | `45.00°` 斜坡（$\hat{n}_y = 0.70710677 \ge c_{\text{slope}}$）$\to$ 可行走面 | `45.01°` 斜坡（$\hat{n}_y = 0.70698339 < c_{\text{slope}}$）或天花板 $\to$ 实心阻挡 |
| **头顶净高** | $h_{\text{walk}} = \lceil 2.0 / 0.10 \rceil = 20$ 层（`2.00 m`） | 地面顶 `0.00 m`、梁底 `2.00 m`（$\Delta s = 20$）$\to$ 通过 | 地面顶 `0.00 m`、梁底 `1.95 m`（$\Delta s = 19 < 20$）$\to$ 剔除 |
| **台阶攀爬** | $s_{\text{step}} = \lfloor 0.4 / 0.10 \rfloor = 4$ 层（`0.40 m`） | 地面 `0.00 m` 与台阶顶 `0.40 m`（$|\Delta s| = 4$）$\to$ 同 `island_id` | 地面 `0.00 m` 与高台顶 `0.45 m`（$|\Delta s| = 5 > 4$）$\to$ 分裂为不同 `island_id` |
| **通道净宽** | $r_{\text{erode}} = 3$ 格；必断 `< 1.20 m`，必通 `>= 1.60 m` | 净宽 `1.60 m` $\to$ 任意网格相位 $K_{\text{survive}} \ge 1$，两侧连通 | 净宽 `1.19 m`（含 `< 1.00 m` 窄缝）$\to$ $K_{\text{survive}} = 0$，彻底断开 |
| **碎块过滤** | $N_{\text{min\_cells}} = \lceil 1.0 / 0.04 \rceil = 25$ 格（`1.00 m²`） | 腐蚀后存活 `5 × 5 = 25` 格（`1.00 m²`）$\to$ 保留独立孤岛 | 腐蚀后存活 `4 × 6 = 24` 格（`0.96 m²`）$\to$ 噪点剔除 |
| **单轴上限** | `MAX_VOXEL_AXIS_DIM = 2048`（默认步长覆盖 `409.6 m`） | 包围盒 `409.6 m × 50.0 m × 409.6 m` $\to$ 正常烘焙 | 包围盒 X 跨度 `410.0 m`（$\tilde{N}_x = 2050 > 2048$）$\to$ 返回 `Err(VoxelGridAxisExceeded)` |

---

## 2. 确定性 3D 路径查询、漏斗拉直、单代理跟随与脚本 API 契约

### 2.1 `NavMesh3D` 运行时表示、查询选项与返回结构

`NavMesh3D` 是 `Send + Sync` 纯只读运行时查询对象，提供两个等价构造入口：`NavMesh3D::from_baked(baked: BakedNavMesh3D)` 与 `NavMesh3D::from_archive(archive: NavMeshArchiveV1)`。两者在内部统一维护多边形扁平包围盒 BVH（支持三维立交包络与同岛最近点分支限界搜索）与 `NavSpatialGrid3D`（第 3.2.2 节二维 CSR 桶索引），且对相同输入返回逐位恒等的 `NavPathResult3D`。

```rust
pub const MAX_PATH_WAYPOINTS: usize = 256;
pub const DEFAULT_NAV_QUERY_EXTENTS: [f32; 3] = [2.0, 4.0, 2.0];

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
pub struct NavQueryOptions3D {
    /// 轴对齐搜索包络半轴尺寸 [ex, ey, ez]（米），默认 [2.0, 4.0, 2.0]。
    pub query_extents: [f32; 3],
    /// 跨连通岛或超出路径点上限时是否允许返回部分可达路径，默认 false（严格模式）。
    pub allow_partial: bool,
}

impl Default for NavQueryOptions3D {
    fn default() -> Self {
        Self {
            query_extents: DEFAULT_NAV_QUERY_EXTENTS,
            allow_partial: false,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash, serde::Serialize, serde::Deserialize)]
pub enum NavPathStatus3D {
    Complete,
    Partial,
    Unreachable,
    InvalidStart,
    InvalidTarget,
    NavMeshUnavailable,
}

#[derive(Clone, Debug, PartialEq)]
pub struct NavPathResult3D {
    pub status: NavPathStatus3D,
    pub waypoints: Vec<Vec3>,
    pub start_poly: Option<u32>,
    pub end_poly: Option<u32>,
}

impl NavMesh3D {
    pub fn find_path(&self, start: Vec3, goal: Vec3, options: NavQueryOptions3D) -> NavPathResult3D;
}
```

### 2.2 起终点包络投影、连通岛快筛、门户 A* 与三维漏斗拉直

#### 2.2.1 前置检查与两遍无序无关包络投影

1. **固定前置检查顺序**：
   - 若场景无有效 `NavMesh3D` 或 `self.polygons.is_empty()`，查询器立即返回 `NavMeshUnavailable`（`waypoints: []`）。
   - 查询器逐轴规范化 `options.query_extents`：非有限分量回退默认半轴（`[2.0, 4.0, 2.0]` 对应轴），负分量钳制为 `0.0`，记 $E = (e_x, e_y, e_z) \ge \mathbf{0}$。
   - 若 `!start.is_finite()` 或起点包络投影为空，查询器立即返回 `InvalidStart`（`waypoints: []`, `start_poly: None`, `end_poly: None`）。
   - 若 `!goal.is_finite()` 或终点包络投影为空，查询器立即返回 `InvalidTarget`（`waypoints: []`, `start_poly: Some(start_poly)`, `end_poly: None`）。
2. **精确表面最近点与两遍 `poly_id` 决胜**：
   对查询点 $Q \in \{\text{start}, \text{goal}\}$，查询器在包络 $\mathcal{B}(Q, E) = [Q_x - e_x, Q_x + e_x] \times [Q_y - e_y, Q_y + e_y] \times [Q_z - e_z, Q_z + e_z]$ 内收集候选多边形 $p$，对其扇形三角剖分 $\triangle(V_0, V_m, V_{m+1})$ 按三维三角形 Voronoi 分区闭式求最近点 $C_p$ 与距离平方 $d_p^2 = \|C_p - Q\|_2^2$，过滤保留满足 $|C_{p,a} - Q_a| \le e_a\ (\forall a \in \{x,y,z\})$ 的有效集 $\mathcal{V}$。当 $\mathcal{V} \ne \varnothing$ 时执行两遍决胜（消除共享门户边 1-ULP 浮点误差与索引遍历顺序影响）：
   - **第 1 遍**：求 $d_{\min}^2 = \min_{p \in \mathcal{V}} d_p^2$；
   - **第 2 遍**：在所有满足 $d_p^2 \le d_{\min}^2 + 10^{-10}$ 的多边形中，选取 **`poly_id` 最小** 的多边形 $p^*$ 与表面点 $P^* = C_{p^*}$。

#### 2.2.2 连通岛 $O(1)$ 快筛与跨岛最近可达点搜索

设起点投影为 $(\text{start\_poly}, P_{\text{start}})$，终点投影为 $(\text{goal\_poly}, P_{\text{goal}})$，对应孤岛号为 `start_island` 与 `goal_island`：

1. **同多边形直达（`start_poly == goal_poly`）**：跳过 A* 与漏斗，直接返回 `Complete`（`waypoints = vec![P_start, P_goal]`）。
2. **同岛跨多边形（`start_island == goal_island && start_poly != goal_poly`）**：令走廊目标为 `(goal_poly, P_goal)`，基础状态为 `Complete`，进入门户 A*。
3. **异岛严格模式（`start_island != goal_island && !options.allow_partial`）**：在 **$O(1)$ 时间**内立即返回 `Unreachable`（零堆分配、零节点展开，`waypoints: []`，`start_poly: Some(start_poly)`，`end_poly: None`）。
4. **异岛部分可达模式（`start_island != goal_island && options.allow_partial`）**：查询器在多边形 BVH 上执行带 `poly.island_id == start_island` 过滤的分支限界最近点搜索，求起点连通岛表面距 $P_{\text{goal}}$ 三维欧氏距离平方最小的点（两遍决胜：在 $d_p^2 \le d_{\text{best}}^2 + 10^{-10}$ 的同岛多边形中取 **`poly_id` 最小** 者作为 $(p_{\text{best}}, P_{\text{best}})$）；若 $p_{\text{best}} == \text{start\_poly}$ 则直接返回 `Partial`（`waypoints = vec![P_start, P_best]`），否则以 `(p_best, P_best)` 为走廊目标执行门户 A* 与三维漏斗拉直，基础状态置为 `Partial`。

#### 2.2.3 微米量化全序门户 A* 与三维贴地漏斗拉直（SSFA）

1. **门户中点 A* 搜索**：
   - 对共享门户边顶点索引对 $(i_a, i_b)$，按升序索引计算对称中点 $M_{uv} = 0.5 \cdot (V_{\min(i_a, i_b)} + V_{\max(i_a, i_b)})$。
   - 使用按 `poly_id` 稠密寻址的数组（禁用 `HashMap`/`HashSet`，禁用硬件融合乘加 `mul_add`）。从已弹出多边形 $u$ 松弛邻居 $v$ 时：若 $v \ne \text{target\_poly}$，取 $g_{\text{cand}} = g[u] + \|\text{entry\_pos}[u] - M_{uv}\|_2$、$h(v) = \|M_{uv} - P_{\text{target}}\|_2$；若 $v == \text{target\_poly}$，取 $g_{\text{cand}} = g[u] + \|\text{entry\_pos}[u] - M_{uv}\|_2 + \|M_{uv} - P_{\text{target}}\|_2$、$h(v) = 0.0$；总估价 $f_{\text{cand}} = g_{\text{cand}} + h(v)$。
   - 定义微米量化键 $\operatorname{quant\_um}(x) = \operatorname{round}(\max(x, 0.0) \times 10^6) \in \mathbb{N}_0$（`u64`）。仅当 $v$ 未访问或 $(\operatorname{quant\_um}(g_{\text{cand}}), u) < (\operatorname{quant\_um}(g[v]), \text{parent\_poly}[v])$ 时更新父指针，开放集最小堆按严格字典序全序键 **`(quant_um(f), poly_id)`** 升序弹出，回溯得到多边形走廊 $C = [p_0, \dots, p_{M-1}]$。
2. **两阶段三维漏斗拉直与坡面折点保留**：
   - **阶段一（水平 XZ 漏斗提取最简水平拐角）**：对走廊门户 $k \in [0, M-2]$（多边形 $p_k$ 进入 $p_{k+1}$ 的 CCW 有向边 $V_i \to V_{(i+1)\bmod K}$），在 `+Y` 向上右手系固定取右端点 $R_k = V_i$、左端点 $L_k = V_{(i+1)\bmod K}$，末端追加退化门户 $L_{M-1} = R_{M-1} = P_{\text{target}}$。利用水平叉积 $\operatorname{cross\_xz\_y}(A, B, C) = (B_z - A_z)(C_x - A_x) - (B_x - A_x)(C_z - A_z)$（$> 0$ 在左，$< 0$ 在右）执行标准 Simple Stupid Funnel Algorithm（收紧右界 $\to$ 收紧左界，越界时输出异侧漏斗顶点并重置 `apex`），产出水平最简拐角序列 `corners: Vec<(isize, Vec3)>`。
   - **阶段二（跨坡门户边高度贴合与垂直弦精简）**：对相邻水平拐角 $(i_a, U) \to (i_b, V)$ 跨越的每个中间门户 $k \in (i_a, i_b)$，求水平线段 $U_{\text{xz}} \to V_{\text{xz}}$ 与门户边 $L_{k,\text{xz}} \to R_{k,\text{xz}}$ 的交点比例 $s_k \in [0, 1]$，插值三维门户贴合点 $H_k = L_k + s_k (R_k - L_k)$；再在垂直剖面上执行阈值 $\varepsilon_{\text{height}} = 10^{-3}\text{ m}$ 的显式栈弦高简化（剔除同平面／等斜率内缝，保留坡脚与坡顶折点）。
   - **等高路径内缝精简**：漏斗输出全部等高时，可尝试跳过中间折点。候选直线须沿等高多边形的共享门户连续可达，每个多边形只承接线段在其凸边界内的区间。精简后仍保留起终点、实际障碍拐角及后续折点上限。
   - **异岛部分路径等高进场**：跨多边形的 `Partial` 路径完成漏斗与内缝精简后，若还有折点名额，且末段前一折点、`P_best`、目标投影 `P_goal` 等高（相对 `P_best` 的高度差 `<= 1e-5 m`）、末段尚未沿目标方向对齐，从 `P_best` 沿远离 `P_goal` 的水平射线裁取终点多边形的入点。仅当入点与 `P_best` 的距离 `> 1e-5 m`，且前一折点向入点仍朝目标前进、可经等高共享门户连续到达时，插入该入点。`P_best` 仍为末点，代理按 §2.3.2 沿折线刹停。同多边形直达仍走两点分支。
   - **首末点不变量与 `256` 点上限截断**：合并内部间距 $\le 10^{-5}\text{ m}$ 的连续重复点（若起终点重合则保留 `[P_start, P_target]` 共 2 点）。当折点数 `<= MAX_PATH_WAYPOINTS (256)` 时，恒满足 `waypoints[0] == P_start` 且末点等于 `P_goal`（`Complete`）或 `P_best`（`Partial`）；若超长走廊折点数 `> 256`，查询器在下标 `255` 处安全截断（`waypoints.truncate(256)`，严禁穿墙强连终点），并将状态降级为 `Partial`、`end_poly` 更新为 `waypoints[255]` 所在多边形。

| `NavPathStatus3D` | 触发充要条件 | 复杂度 | `waypoints` 契约 | `start_poly` / `end_poly` |
| :--- | :--- | :---: | :--- | :--- |
| `NavMeshUnavailable` | 场景无激活有效 `NavMesh3D`，或 `polygons.is_empty()`。 | $O(1)$ | 空 `[]` | `None` / `None` |
| `InvalidStart` | `!start.is_finite()` 或 `start` 包络内无可行走多边形表面点。 | $O(\log N)$ | 空 `[]` | `None` / `None` |
| `InvalidTarget` | `start` 投影成功，但 `!goal.is_finite()` 或 `goal` 包络内无可行走多边形表面点。 | $O(\log N)$ | 空 `[]` | `Some(start_poly)` / `None` |
| `Unreachable` | 起终点投影成功，`start_island != goal_island`，且 `allow_partial == false`。 | **$O(1)$** | 空 `[]` | `Some(start_poly)` / `None` |
| `Partial` | ① `start_island != goal_island` 且 `allow_partial == true`（寻至起点岛最近点 $P_{\text{best}}$）；或 ② 同岛折点数 `> 256` 在下标 `255` 截断。 | $O(M \log M)$ | `2 <= len <= 256`；首点 `P_start`，末点为 $P_{\text{best}}$ 或第 `256` 个贴地折点。 | `Some(start_poly)` / `Some(reached_poly)` |
| `Complete` | 起终点投影成功，`start_island == goal_island`，且拉直折点数 `<= 256`。 | $O(M \log M)$ | `2 <= len <= 256`；**`waypoints[0] == P_start`**，**`waypoints.last() == Some(&P_goal)`**。 | `Some(start_poly)` / `Some(goal_poly)` |

### 2.3 单代理组件 `NavAgent3D` 与 `Stage::FixedUpdate` 运动学跟随契约

#### 2.3.1 持久化字段、运行态结构与固定步调度顺序

`NavAgent3D` 声明 `#[require(LocalTransform, WorldTransform)]` 与 `#[serde(default)]`，派生 `Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize` 并注册 `ReflectedType`。运行态组件 `NavAgentRuntime3D` 不入归档（Play 启动初始化，Stop 销毁），显式记录 `observed_revision` 与 `last_query_options` 以衔接第 3.3 节网格热恢复：

| `NavAgent3D` 字段 | 类型 | 默认值 | 量纲 | 非法值收敛与运行时语义 |
| :--- | :--- | :---: | :---: | :--- |
| `enabled` | `bool` | `true` | — | 为 `false`（或 `!SceneHierarchy::is_active(e)`）时，当步清零速度、清空路径、置 `AgentState::Stopped`，零位姿写入。 |
| `speed` | `f32` | `3.5` | `m/s` | 最大沿折线推进速率；非有限回退 `3.5`，负数钳制为 `0.0`。 |
| `acceleration` | `f32` | `12.0` | `m/s²` | 对称线性加减速标量；非有限回退 `12.0`，`< 0.01` 钳制为 `0.01`（防零加速度死锁）。 |
| `angular_speed_deg` | `f32` | `360.0` | `deg/s` | 绕世界 `+Y` 轴最大转向角速率；非有限回退 `360.0`，负数钳制为 `0.0`（`0.0` 保持当前朝向）。 |
| `stopping_distance` | `f32` | `0.10` | `m` | 沿剩余折线弧长判定到达的刹停阈值；非有限回退 `0.10`，负数钳制为 `0.0`。 |
| `auto_braking` | `bool` | `true` | — | 为 `true` 时按运动学减速度包络提前平滑减速；为 `false` 时维持目标速率直至触达 `stopping_distance` 刹停。 |
| `base_offset` | `f32` | `0.0` | `m` | 相对导航网格表面高度 $y_{\text{nav}}$ 的世界 `+Y` 偏移；非有限回退 `0.0`，钳制至 `[-100.0, 100.0]`。 |

```rust
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Hash)]
pub enum AgentState {
    #[default]
    Stopped,
    Moving,
    Arrived,
}

#[derive(Component, Clone, Debug, Default)]
pub struct NavAgentRuntime3D {
    pub state: AgentState,
    pub last_path_status: Option<NavPathStatus3D>,
    pub last_query_options: NavQueryOptions3D,
    pub observed_revision: u64,
    pub destination: Option<Vec3>,
    pub waypoints: Vec<Vec3>,
    pub current_segment: usize,   // 当前折线段下标 k，推进目标点为 waypoints[k + 1]
    pub current_poly: Option<u32>,
    pub current_speed: f32,
    pub velocity: Vec3,
    pub remaining_distance: f32,
}
```

- **固定步调度约束**：`ScenePlugin` 在 `Stage::FixedUpdate` 注册系统集 `NavAgentFixedUpdate`（核心系统 `step_nav_agents_3d_system`），显式声明 `.after(me_script::ScriptFixedUpdate).before(me_app::PhysicsFixedUpdate).run_if(any_with_component::<NavAgent3D>)`。脚本 `onFixedUpdate` 提交的目标同子步生效，下游物理触发器同子步读取最新位姿；无代理场景运行期开销为 `0`。
- **多子步实时层级变换与零脏标守卫**：系统按 `(HierarchyOrder(e), e.to_bits())` 升序遍历代理，沿 `ParentEntity` 链实时累乘 `LocalTransform` 获取 $(P_{\text{world}}, Q_{\text{world}})$，更新后对带父节点实体用 `parent_world_affine.inverse()` 写回局部空间（父矩阵 $|\det| < 10^{-8}$ 奇异时立即置 `Stopped` 跳过写回）；若新旧局部位置差 $\le 10^{-7}\text{ m}$ 且局部旋转差 $\le 10^{-7}\text{ rad}$，系统不调用 `get_mut::<LocalTransform>`，杜绝静止抖动与多余 `ChangeTick` 污染。

#### 2.3.2 单固定步六阶段运动学推进闭式公式

对处于 `agent.enabled && is_active && runtime.state == AgentState::Moving` 的代理，设 $\Delta t = \max(\text{Time.fixed\_dt}, 10^{-4})$，收敛后参数为 $v_{\max}, a, \omega_{\max}, d_{\text{arrive}}, h_{\text{off}}$：

1. **网格在线与版本热重算检查**：
   - 若 `NavMeshRegistry3D.loaded_mesh` 为 `None`（或 `polygons.is_empty()`），当步立即清零 `velocity = Vec3::ZERO`、`current_speed = 0.0`，清空 `waypoints`，置 `state = Stopped`、`last_path_status = Some(NavMeshUnavailable)` 并返回。
   - 提取当前导航表面足底点 $F_0 = P_{\text{world}} - (0, h_{\text{off}}, 0)$。若 `registry.revision != runtime.observed_revision`，更新 `observed_revision = registry.revision`；若 `runtime.destination == Some(goal)`，当步立即以 `new_mesh.find_path(F_0, goal, runtime.last_query_options)` 重算折线（不可达则当步清零速度置 `Stopped` 并返回）。
2. **剩余折线弧长与前置到达判定**：
   $$D_{\text{rem}} = \|W_{k+1} - F_0\|_2 + \sum_{j = k+1}^{N-2} \|W_{j+1} - W_j\|_2$$
   若 $D_{\text{rem}} \le d_{\text{arrive}} + 10^{-5}$，立即清零 `current_speed` 与 `velocity`，清空 `waypoints`，`remaining_distance = 0.0`，置 `state = AgentState::Arrived` 返回。
3. **速率积分与 `auto_braking` 平滑减速包络**：令 $d_{\text{stop}} = \max(D_{\text{rem}} - d_{\text{arrive}}, 0.0)$：
   $$v_{\text{des}} = \begin{cases} \min\!\big(v_{\max},\; \sqrt{2.0 \cdot a \cdot d_{\text{stop}}}\big) & \text{auto\_braking} == \text{true} \\ v_{\max} & \text{auto\_braking} == \text{false} \end{cases}, \quad s_{\text{next}} = \begin{cases} \min(s_{\text{prev}} + a \Delta t,\; v_{\text{des}}) & s_{\text{prev}} < v_{\text{des}} \\ \max(s_{\text{prev}} - a \Delta t,\; v_{\text{des}}) & s_{\text{prev}} \ge v_{\text{des}} \end{cases}$$
   本子步无超调弧长预算为 $\Delta s = \min(s_{\text{next}} \cdot \Delta t,\; d_{\text{stop}})$。
4. **跨短折线段无超调递推**：以 `rem_step = \Delta s` 循环沿 `waypoints[k + 1]` 推进：当 `rem_step >= seg_len` 时精确跨过拐点（`f = waypoints[k + 1]; rem_step -= seg_len; k += 1`），绝不在拐角外抛超调；循环结束得 $D'_{\text{rem}} = D_{\text{rem}} - (\Delta s - \text{rem\_step})$。
5. **表面精确贴地与偏移合成**：在当前走廊多边形（及 `[0.5, DEFAULT_NAV_QUERY_EXTENTS[1], 0.5]` 局部包络）上采样三角平面重心高度 $y_{\text{nav}}$（包络内无任何多边形则按 `InvalidStart` 当步刹停），合成 $P'_{\text{world}} = (f_x,\; y_{\text{nav}} + h_{\text{off}},\; f_z)$。
6. **绕 `+Y` 轴平滑偏航插值与终态锁存**：取水平位移 $\mathbf{d}_{\text{xz}} = (f_x - F_{0,x}, 0, f_z - F_{0,z})$（若长度 $\le 10^{-5}$ 退取末段切向）。当 $d_x^2 + d_z^2 > 10^{-8}$ 且 $\omega_{\max} > 0$ 时，对齐局部 `-Z` 正前方计算目标偏航角 $\psi_{\text{target}} = \operatorname{atan2}(-d_x, -d_z)$ 与最短有符号角差 $\Delta\psi = \operatorname{wrap\_pi}(\psi_{\text{target}} - \psi_{\text{cur}}) \in (-\pi, \pi]$（$180^\circ$ 掉头平局固定取 $+\pi$），按 $\operatorname{clamp}(\Delta\psi, -\omega_{\max}\Delta t, +\omega_{\max}\Delta t)$ 更新 `Quat::from_rotation_y(\psi_next)`。若 $D'_{\text{rem}} \le d_{\text{arrive}} + 10^{-5}$ 或 $k + 1 \ge N$，当步清零速度并锁存 `state = AgentState::Arrived`；否则更新 `velocity = (P'_world - P_world) / \Delta t` 并保持 `Moving`。

### 2.4 零 `serde_json` QuickJS 脚本 API 契约

脚本桥复用 `crates/me-script/src/host_api.rs` 的 **`Snapshot` 即时只读 + `StagedOp` 缓冲提交**架构，全程采用 `rquickjs::Object` / `rquickjs::Array` 原生类型交互，零 `serde_json` 编解码：

- **只读通道（`findPath3D`、`getAgentStatus`）**：`Snapshot::capture` 以 $O(1)$ 克隆 `Option<Arc<NavMesh3D>>` 并采集 `ScriptAgentStatus3D`；JS 调用 `findPath3D` 时直接在内存 `NavMesh3D` 上同步计算并返回冻结对象（断点调试只读求值期间安全可用）。
- **缓冲写入通道（`setDestination`、`stopAgent`）**：`ScriptRuntimeCommand` 新增强类型变体 `SetAgentDestination3D { goal: [f32; 3], options: NavQueryOptions3D }` 与 `StopAgent3D`。参数类型或有限性非法时立即抛出 JS `TypeError` / `RangeError` 并整批丢弃回滚当前回调 `StagedOp` 队列；回调正常返回后 `HostBridge::commit` 执行寻路或停机并同步刷新快照状态。

```ts
// crates/me-script/src/sdk_behavior.d.ts
export type ScriptNavPathStatus3D =
  | "Complete" | "Partial" | "Unreachable"
  | "InvalidStart" | "InvalidTarget" | "NavMeshUnavailable";

export type ScriptAgentState3D = "Stopped" | "Moving" | "Arrived";

export interface ScriptNavQueryOptions3D {
  queryExtents?: ScriptVec3; // 默认 [2.0, 4.0, 2.0]，各分量须有限且 >= 0
  allowPartial?: boolean;    // 默认 false
}

export interface ScriptNavPathResult3D {
  readonly status: ScriptNavPathStatus3D;
  readonly waypoints: readonly ScriptVec3[]; // 冻结三维坐标数组，长度 <= 256
}

export interface ScriptAgentStatus3D {
  readonly enabled: boolean;
  readonly state: ScriptAgentState3D;
  readonly pathStatus: ScriptNavPathStatus3D | null;
  readonly hasPath: boolean;
  readonly velocity: ScriptVec3;
  readonly speed: number;
  readonly remainingDistance: number;
  readonly destination: ScriptVec3 | null;
  readonly waypointCount: number;
  readonly currentWaypointIndex: number;
}

// ME.* 与 ctx.* 同步提供（ctx 额外提供省略 target 的重载）：
// findPath3D(start: ScriptVec3, goal: ScriptVec3, options?: ScriptNavQueryOptions3D): ScriptNavPathResult3D;
// getAgentStatus(target?: EntityId | null): ScriptAgentStatus3D | null;
// setDestination(target: EntityId | null, goal: ScriptVec3, options?: ScriptNavQueryOptions3D): void;
// setDestination(goal: ScriptVec3, options?: ScriptNavQueryOptions3D): void; // ctx 专属重载
// stopAgent(target?: EntityId | null): void;
```

---

## 3. 导航网格资产身份、`MENAVM01` 二进制格式、失效恢复、场景兼容与打包契约

### 3.1 `*.navmesh.bin` 与 `.meta` 持久身份及门禁扩展

#### 3.1.1 路径分配、重名消岐与原位保 `AssetGuid` 重烘焙铁律

1. **未绑定表面首次路径分配与已绑定表面原位写回**：
   - 当 `NavMeshSurface3D` 处于未绑定态（`asset_guid == None && asset_path.is_empty()`）首次执行 `Bake` 时，烘焙器默认分配 `assets/NavMeshes/<SceneName>_<EntityName>.navmesh.bin`（配对同名 `.navmesh.bin.meta`）。清洗器将空白与路径危险字符 `<>:"/\|?*.` 替换为 `_`、截断单段至 `<= 48` 字符并避开 Windows 保留设备名（空场景回退 `"Untitled"`，空实体名回退 `"Surface"`）；若默认路径已被另一实体占用，自动追加宿主实体的持久化 `_<stable_id>.navmesh.bin` 后缀防止互踩。
   - 当 `NavMeshSurface3D` 已持有绑定引用（通过 `NavMeshAssetIndex::resolve` 解析出有效路径或保留了非空合法 `asset_path`）时，重烘焙**直接原位覆盖该已绑定路径**（拒绝任何绝对路径、`..` 越界段、符号链接或 Windows 重解析点）。
2. **四级身份解析优先级（`NavMeshAssetIndex::resolve`）**：
   - **P1（`AssetGuid` 唯一命中）**：`asset_guid == Some(g)`（`!g.is_zero()`）在全库 `.navmesh.bin.meta` 中唯一命中时直接绑定（文件跨目录移动或重命名不标脏场景，下次显式保存场景刷新 `asset_path`）；若全库 `>= 2` 个侧车声明同一 `g`，立即判为 `CorruptNavMesh("duplicate NavMesh3D AssetGuid")`。
   - **P2（无 GUID 路径绑定）**：`asset_guid == None` 且规范化 `asset_path` 命中合法 `.navmesh.bin` + `.meta` 对时绑定并在内存回填 `Some(meta.guid)`。
   - **P3（侧车重建后的路径回退）**：`asset_guid == Some(g)` 未命中但 `asset_path` 指向唯一合法资产对时回退加载，并输出 1 条去重 `WARN`。
   - **P4（缺失／损坏降级）**：转入 `MissingAsset` / `CorruptNavMesh` / `UnsupportedVersion`，**严禁抹除组件上已存的 `asset_guid` 与 `asset_path`**。
3. **`.meta` Schema 与重烘焙 `AssetGuid` 100% 不变铁律**：
   - `crates/me-asset/src/meta.rs` 的 `ImporterKind` 新增 `NavMesh3D`；`.navmesh.bin.meta` 采用 `schema_version: 2`、非零 `AssetGuid`、`importer: NavMesh3D` 标准 RON 格式。
   - **首次烘焙**：生成唯一非零 RFC-4122 v4 `AssetGuid`，先写临时文件 `.tmp` 并 `sync_all()`，再先原子发布 `.meta`、后原子发布 `.navmesh.bin`（第二步失败立即回滚新建 `.meta`）。
   - **常规重烘焙（`.meta` 已存在）**：读取并校验既有 `.meta` 的 `guid`，仅调用 `atomic_write` 原子替换 `.navmesh.bin`，**完全不改写 `.navmesh.bin.meta`，100% 保留既有 `AssetGuid` 逐字节恒等**。
   - **缺件恢复性重烘焙**：若仅 `.navmesh.bin` 丢失而 `.meta` 仍在，读取 `.meta` 原 `guid` 原子写回 `.navmesh.bin`；若两者均丢失但组件保留了未被占用的 `saved_guid`，直接以 `saved_guid` 重建 `.meta` 并原子配对写出 `.navmesh.bin`。
4. **`scripts/check-frost-asset-meta.py` 提交门禁扩展**：
   `NATIVE_TYPES` 新增 `'navmesh-3d': 'NavMesh3D'`，`asset_kind` 对 `assets/**/*.navmesh.bin` 优先匹配双扩展名返回 `'navmesh-3d'`。脚本在 `npm run check:asset-meta` 中拦截四类违规并返回退出码 `1`：① 孤立 `.navmesh.bin`（缺 `.meta` 或 `.meta` 未暂存）；② 孤立 `.navmesh.bin.meta`（缺 `.navmesh.bin`）；③ 非法侧车（空文件、缺 `schema_version: 2`、缺 `importer: NavMesh3D` 或全零 GUID）；④ 损坏二进制头（长度 `< 40` 字节或前 8 字节不等于 `b"MENAVM01"`）。

### 3.2 `MENAVM01` 二进制归档格式与实时源几何哈希

#### 3.2.1 `40` 字节固定头与 `NavMeshArchiveV1` 校验契约

每个 `*.navmesh.bin` 采用固定小端序三段式布局：

| 字节偏移 | 长度 | 字段名 | 类型／常量 | 解码校验契约 |
| :---: | :---: | :--- | :--- | :--- |
| `0..8` | `8` | `magic` | `b"MENAVM01"` | 文件 `< 40` 字节报 `CorruptNavMesh`；前 6 字节为 `b"MENAVM"` 且第 `6..8` 字节为非 `"01"` 两位数字（如 `b"MENAVM02"`）报 `UnsupportedVersion`；其余魔数报 `CorruptNavMesh`。 |
| `8..40` | `32` | `payload_blake3` | `[u8; 32]` | 精确等于 `blake3::hash(&bytes[40..])`；任意 1 比特篡改或截断立即报 `CorruptNavMesh("BLAKE3 checksum mismatch")`。 |
| `40..EOF` | `>= 1` | `rkyv_payload` | `ArchivedNavMeshArchiveV1` | 先拷入 `rkyv::util::AlignedVec<16>` 满足 16 字节对齐，再执行 `rkyv::access` 与结构域不变量全检。 |

```rust
pub const NAVMESH_BIN_MAGIC: &[u8; 8] = b"MENAVM01";
pub const NAVMESH_BIN_SCHEMA_VERSION: u32 = 1;
pub const MAX_SPATIAL_GRID_AXIS: u32 = 256;

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
pub struct NavSpatialGrid3D {
    pub origin_xz: [f32; 2],
    pub grid_cell_size: f32,      // max(4.0 * cell_size, 2.0, span_x / 256.0, span_z / 256.0)
    pub inv_cell_size: f32,
    pub dims_xz: [u32; 2],        // 非空网格每轴 1..=256；空网格为 [0, 0]
    pub cell_offsets: Vec<u32>,   // CSR 偏移表：非空长度 gx * gz + 1，单调不减
    pub poly_indices: Vec<u32>,   // 同桶内按 poly_id 严格升序排列
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
pub struct NavMeshArchiveV1 {
    pub schema_version: u32,              // 固定为 1，不符报 UnsupportedVersion
    pub bake_settings: NavBakeSettings3D,
    pub source_geometry_blake3: [u8; 32],
    pub bounds_min: [f32; 3],
    pub bounds_max: [f32; 3],
    pub vertices: Vec<[f32; 3]>,
    pub polygons: Vec<NavPoly3D>,
    pub island_ids: Vec<u32>,             // 长度等于 polygons.len()，O(1) 孤岛快筛表
    pub island_count: u32,
    pub triangles: Vec<[u32; 3]>,
    pub triangle_poly_ids: Vec<u32>,
    pub spatial_grid: NavSpatialGrid3D,
}
```

解码器在通过 `BLAKE3` 与 `rkyv::access` 后，进一步强制验证 `schema_version == 1`、全部浮点坐标 `is_finite()`、`bounds_min <= bounds_max`、多边形顶点数 `3..=6` 且下标 `< V`、门户邻接双向对称且同属 `island_id`、`island_ids` 与 `triangles` 边界合法以及 `spatial_grid` CSR 单调无越界；任一违反均返回 `Err(NavMeshFormatError::CorruptNavMesh(reason))`，零数组越界 `panic!`。

#### 3.2.2 `source_geometry_blake3` 确定性摘要与零误报陈旧契约

哈希器 `compute_source_geometry_blake3` 用于驱动编辑态 `StaleGeometry` 检测，满足保存重开与 `Play -> Stop` 往返 **100% 零误报**：

1. **IEEE-754 浮点规范编码 `canon_f32_le`**：将 `+0.0` 与 `-0.0` 统一编码为 `0.0_f32.to_bits().to_le_bytes()`，NaN 统一编码为 `0x7fc0_0000_u32.to_le_bytes()`。
2. **禁止混入瞬态 ECS 句柄位**：按稳定层级前序键 `(HierarchyOrder(e), SiblingIndex(e), SiblingOrdinal(e))` 遍历第 1.3.1 节准入的静态几何贡献项，严禁将 `Entity::to_bits()`、`SceneRecordId` 或实体名称写入哈希流。
3. **固定拼接流**：依次写入前缀 `b"ME_NAVMESH3D_SOURCE_V1\0"`、清洗后的 9 项 `NavBakeSettings3D` 参数、贡献项数量 `u64` 及各静态网格／静态非传感器碰撞体的世界变换与拓扑标识（内置网格写 `mesh_id`，自定义 `CookedMesh` 写加载期缓存的 32 字节顶点／索引 `BLAKE3` 摘要）。移动相机、灯光、动态刚体或 `NavAgent3D` 不改变哈希值。

### 3.3 资源失效、陈旧检测与自动热恢复六态状态机

全局唯一 ECS 资源 `NavMeshRegistry3D`（同时导出别名 `pub type NavMeshRuntime3D = NavMeshRegistry3D`）管理场景生效表面、六态诊断、去重告警锁存集 `warned_keys: HashSet<NavMeshWarnKey>` 与单调递增版本号 `revision: u64`（同场景存在 `>= 2` 个启用态激活 `NavMeshSurface3D` 时按 `(HierarchyOrder(e), e.to_bits())` 选首个生效并输出 1 条去重 `MultipleActiveSurfaces` 告警）：

```mermaid
stateDiagram-v2
    [*] --> Unassigned: 新挂载组件或点击 Clear
    Unassigned --> Ready: 点击 Bake 原子落盘并递增 revision

    Ready --> StaleGeometry: 编辑态修改静态几何或烘焙参数
    StaleGeometry --> Ready: Undo 还原几何或点击 Bake 递增 revision
    Ready --> Ready: 重新点击 Bake 保原 GUID 覆盖并递增 revision

    Ready --> MissingAsset: 磁盘删除 .navmesh.bin 保留 GUID 且单次 WARN
    StaleGeometry --> MissingAsset: 磁盘删除 .navmesh.bin 保留 GUID 且单次 WARN
    Ready --> CorruptNavMesh: 文件截断或 BLAKE3 失配或 rkyv 越界
    Ready --> UnsupportedVersion: 未知魔数版本或 schema_version 不为 1

    MissingAsset --> Ready: 磁盘补回合法文件或点击 Bake 恢复并递增 revision
    MissingAsset --> StaleGeometry: 磁盘补回旧文件且源几何哈希不同
    CorruptNavMesh --> Ready: 磁盘补回合法文件或点击 Bake 修复并递增 revision
    UnsupportedVersion --> Ready: 点击 Bake 写回 v1 归档并递增 revision

    Ready --> Unassigned: 点击 Clear 解绑引用并递增 revision
    StaleGeometry --> Unassigned: 点击 Clear 解绑引用并递增 revision
```

| `NavMeshAssetStatus3D` | 触发充要条件 | 组件 `asset_guid` / `asset_path` | 日志与编辑器面板提示 | `loaded_mesh` 与 `find_path` | 运行态 `NavAgent3D` 当步行为 |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **`Unassigned`** | 无激活表面，或 `asset_guid == None && asset_path.is_empty()`。 | 保持 `None` / `""` | **零 `WARN`／零报错**；面板显示 `"No NavMesh baked"`。 | `None`；返回 `NavMeshUnavailable` | 保持 `Stopped`，`velocity = Vec3::ZERO`，零位姿写入。 |
| **`Ready`** | `.navmesh.bin` 校验全部通过，且（Player 模式或 Editor 下 `live_hash == baked_hash`）。 | 保留有效 `Some(guid)` 与路径 | 零告警；展示顶点数、多边形数、`island_count` 与 `AssetGuid`。 | `Some(Arc<NavMesh3D>)`；正常寻路 | 按第 2.3.2 节正常推进跟随。 |
| **`StaleGeometry`** | 已加载有效网格，但 Editor 实时静态几何或参数哈希 `live_hash != baked_hash`。 | 100% 保留原 `Some(guid)` 与路径 | 零控制台刷屏；面板显示琥珀色提示 **`"Baked NavMesh is out of date"`**。 | **保留 `Some(Arc<NavMesh3D>)` 继续服务** | 继续沿已加载旧网格正常寻路与移动，不中断。 |
| **`MissingAsset`** | 组件持有非空引用，但磁盘／VFS 上目标 `.navmesh.bin` 不存在。 | **严禁抹除**；100% 保留供热恢复 | 按 `NavMeshWarnKey` 输出 **严格 1 条去重 `WARN`**；面板提示缺件可 `Bake`。 | `None`；返回 `NavMeshUnavailable` | 移动中代理**当步立即安全刹停**：`velocity = Vec3::ZERO`、`current_speed = 0.0`、`waypoints.clear()`、`state = Stopped`；零崩溃、零 `NaN`、零拉回跳变。 |
| **`CorruptNavMesh`** | `< 40` 字节、非 `MENAVM` 魔数、`BLAKE3` 失配、`rkyv` 损坏、域越界或重复 GUID。 | **严禁抹除**；100% 保留原身份 | 按 `NavMeshWarnKey` 输出 **严格 1 条去重 `WARN`**（含损坏原因）。 | `None`；返回 `NavMeshUnavailable` | 与 `MissingAsset` 一致：当步置 `velocity = Vec3::ZERO` 安全刹停。 |
| **`UnsupportedVersion`** | 未知魔数版本 `b"MENAVMxx"`（`xx != "01"`）或 `schema_version != 1`。 | **严禁抹除**；100% 保留原身份 | 按 `NavMeshWarnKey` 输出 **严格 1 条去重 `WARN`**（含实际版本号）。 | `None`；返回 `NavMeshUnavailable` | 与 `MissingAsset` 一致：当步置 `velocity = Vec3::ZERO` 安全刹停。 |

当缺失／损坏文件补回磁盘或点击 `Bake` 修复后，`NavMeshRegistry3D` 重新挂载 `Some(new_mesh)`、清除旧故障 `warned_keys` 锁存并递增 `revision += 1`。

### 3.4 场景增量归档 `N -> N+1`、Editor 面板、视口三层隔离与跨端打包

1. **`EntityRecord` 尾部可选字段与参数化升版 `N -> N+1`**：
   - `EntityRecord` 末尾新增 `#[serde(default, skip_serializing_if = "Option::is_none")] pub navmesh_surface_3d: Option<SerializedNavMeshSurface3D>` 与 `pub nav_agent_3d: Option<SerializedNavAgent3D>`。未挂载这两个组件的实体写出 `.mscene.ron` / `.prefab.ron` 时保持 **0 新增行**；两者同步纳入 Prefab 单实例组件覆盖白名单。
   - 设合入前当前 `SCENE_SCHEMA_VERSION` 为 `N`（当前工作区基线 `N = 19`，对应 `b"MSCENE19"`），合入时执行参数化升版 `N -> N + 1`（如 `19 -> 20`，魔数 `b"MSCENE20"`，新增 `crates/me-scene/src/format/legacy/v19.rs` 冻结旧二进制布局并将两字段补 `None`）。加载全库既有 2D/3D 场景保持 `scene_dirty == false`，严禁改写历史源场景文件。
2. **Editor `Window > AI > Navigation` 面板、撤销与 `Play/Stop` 契约**：
   - 注册菜单 `Window > AI > Navigation`（停靠页 ID `"ai_navigation"`）及 `Component > AI > NavMesh Surface 3D / NavMesh Agent 3D`。参数编辑提交 `SceneOp::SetNavMeshSurface3D` / `SceneOp::SetNavAgent3D`（滑条拖拽释放合并为 1 条事务，`Esc` 取消还原）；`Clear` 仅解绑组件引用而不删磁盘资产，保证 `Ctrl+Z` 一步恢复。
   - `Enter Play` 先捕获 `EditWorldBackup`（不含 `NavAgentRuntime3D`），以 $O(1)$ 引用计数共享已加载 `Arc<NavMesh3D>`，并在 `me_script::begin_play_session` **之前**初始化 `NavAgentRuntime3D::default()`，确保 `onAwake` 即可调用 `setDestination`；`Stop` 销毁全部运行态组件，从快照逐位还原位姿、作者参数、`scene_dirty` 与进 Play 前的 `Ready` / `StaleGeometry` 状态。
3. **蓝色半透明 Scene Gizmo 与三道视口物理硬隔离**：
   - 可行走三角网沿 `+Y` 抬升 `+0.015 m` 防深度闪烁，在 `EditorOverlayRenderer` 启用只读深度测试与 Alpha 混合绘制 `#269EF5`（`RGBA = [0.15, 0.62, 0.96, 0.32]`）半透明面、浅天蓝共享门户边 `[0.28, 0.78, 1.00, 0.52]` 与深海蓝外边界实线 `[0.05, 0.36, 0.72, 0.92]`；GPU 顶点缓冲按 `(active_guid, revision)` 惰性更新，静止帧零重传。
   - **三道硬隔离防线（严禁泄漏至 `Game` 与 `Player`）**：① `me-player` / `me-web-player` / `me-android-player` 不实例化 `EditorOverlayRenderer`；② `frame_debugger_view.rs::viewport_overlay` 在 `id != 0` 分支内（即便 `game_show_gizmos == true`）强制置空 `overlay.navmesh_gizmo = None` 与 `overlay.nav_agent_gizmo = None`，且 `EditorCompositor::capture_game`（`view_id == 2`）永不调用叠加通道；③ `Preview` 视口（`view_id == 1`）直接返回 `None`。
4. **`me-cli build` 场景依赖闭包扫描与三端直通打包**：
   - 构建器仅扫描启用场景闭包内的 `NavMeshSurface3D`：对已绑定引用按 P1–P3 定位源 `.navmesh.bin` + `.meta`，执行完整 `decode_navmesh_bin` 预检，在打包输出的 `.mscene.bin` 内存副本中固化 `asset_guid` 与最新相对路径，并成对复制 `.navmesh.bin` + `.meta`（未被任何打包场景引用的废弃 `.navmesh.bin` 一律裁剪不随包）。
   - 若激活链路上的 `NavMeshSurface3D` 指向缺失、损坏、异版或重复 GUID 资产，`me-cli build` 立即中止并返回退出码 **`3`**，输出包含场景路径、实体 `stable_id` 与 `AssetGuid` 的单行诊断。
   - 因 `MENAVM01` 为固定小端序平台无关字节流，Desktop（`build-manifest.ron`）、WebGPU（`mengine-web-manifest.json` 注入 `MemoryMount` 切片直读）与 Android APK（`asset-index.ron` 不二次压缩存入 `assets/`）三端免二次转码共享同一二进制产物。

---

## 4. 原创五工位 3D 验收夹具、双端路径真值与零残留后台验证规程

### 4.1 零外部版权 3D 夹具资产清单与场景空间拓扑（`assets/static-navmesh-3d/`）

验收夹具 `assets/static-navmesh-3d/` 仅使用引擎内置网格 `Cube (mesh_id = 0)`（局部 `[-0.5..+0.5]^3`）与 `Plane (mesh_id = 2)`（局部 `[-10.0..+10.0]` XZ，`Y = 0.0`），零外部模型与第三方纹理，包含 3 对受版本控制的资产与 `schema_version: 2` `.meta` 侧车：

| 工程相对路径 | 角色 | `ImporterKind` | 固定 `AssetGuid`（16 字节元组） |
| :--- | :--- | :---: | :--- |
| `assets/static-navmesh-3d/NavObstacleCourse.mscene.ron` | 五工位一体主场景（20 个实体） | — | — |
| `assets/static-navmesh-3d/NavObstacleCourse.mscene.ron.meta` | 主场景身份侧车 | `Scene` | `((42, 117, 209, 84, 163, 58, 71, 212, 148, 91, 16, 230, 105, 44, 183, 12))` |
| `assets/static-navmesh-3d/NavObstacleCourse_Surface.navmesh.bin` | 烘焙导航网格归档（`MENAVM01`） | — | — |
| `assets/static-navmesh-3d/NavObstacleCourse_Surface.navmesh.bin.meta` | 导航网格身份侧车（重烘焙 GUID 不变） | `NavMesh3D` | `((93, 184, 34, 210, 77, 19, 68, 142, 155, 12, 201, 45, 88, 160, 7, 31))` |
| `assets/static-navmesh-3d/scripts/NavGoalDriver.js` | 单代理 `onAwake` 目标提交脚本 | — | — |
| `assets/static-navmesh-3d/scripts/NavGoalDriver.js.meta` | 脚本身份侧车 | `Script` | `((181, 63, 140, 29, 214, 95, 76, 38, 162, 179, 51, 108, 240, 17, 85, 196))` |

三份 `.meta` 侧车均写入完整标准 `AssetMeta` 结构（`schema_version: 2`、上表 `guid`、对应 `importer` 及默认 `texture: (srgb: true, normal_map: false, generate_mips: true, max_size: 4096)`）。驱动脚本 `NavGoalDriver.js` 定义如下：

```javascript
// assets/static-navmesh-3d/scripts/NavGoalDriver.js
export default {
  fields: {
    targetPos: { type: "vec3", default: [4.0, 0.0, 0.0] },
    allowPartial: { type: "bool", default: false },
  },
  onAwake(ctx) {
    ctx.setDestination(this.targetPos, { allowPartial: this.allowPartial });
  },
};
```

#### 4.1.1 场景烘焙参数、三连通岛分布与 20 实体完整定值表

实体 `Surface`（`stable_id = 3`）采用默认烘焙参数（`agent_radius = 0.50 m`、`agent_height = 2.00 m`、`max_slope_deg = 45.0°`、`max_step_height = 0.40 m`、`cell_size = 0.20 m`、`cell_height = 0.10 m`、`min_region_area = 1.00 m²`、`world_bounds_override = None`、`include_static_colliders = true`）。全场景静态包围盒为 $\mathbf{b}_{\min} = (-50.0, -1.0, -10.0)$ 至 $\mathbf{b}_{\max} = (+19.0, +2.5, +10.0)$，体素维度 $(N_x, N_y, N_z) = (345, 35, 100)$，默认烘焙生成 **`island_count == 3`** 个互不连通的导航孤岛：
1. **`main_island`**（存活 `22,862` 格，`914.48 m²`）：贯通中央主地面（工位 N1）、西一区南侧 `1.80 m` 宽门洞与西室（工位 N2）、西二区南坪、`30°` 缓坡及 `Y = +2.00 m` 高台顶面（工位 N3），东侧腐蚀安全边界精确止于 **`X = +9.40 m`**。
2. **`back_courtyard_island`**（存活 `1,748` 格，`69.92 m²`，`X ∈ [-49.40, -31.00], Y = 0.00, Z ∈ [-9.40, -5.60]`）：被 `Y = +2.00 m` 高台悬崖与净高仅 `1.20 m` 的 `LowBeamLintel` 矮门洞完全隔离。
3. **`floating_island`**（存活 `576` 格，`23.04 m²`，`X ∈ [+13.60, +18.40], Y = 0.00, Z ∈ [-2.40, +2.40]`）：中心 `(16.0, 0.0, 0.0)`，与主地面东缘 `X = +10.00 m` 相隔 `3.00 m` 虚空断口。

```mermaid
flowchart LR
    subgraph W2["西二区 X ∈ [-50, -30] · 工位 N3（坡度与净高）"]
        N3Back["北后院孤岛 Y=0\nZ ∈ [-10, -5]"]
        N3Plat["高台 Y=+2.0 m · Z ∈ [-5, -1]\n中央矮梁净高 1.20 m (< 2.0 m)"]
        N3Ramps["左：30° 缓坡（可通行）\n右：60° 陡坡（剔除）"]
        N3Back ---|"1.20 m 矮门洞阻断"| N3Plat
        N3Plat ---|"30° 连通 / 60° 断开"| N3Ramps
    end

    subgraph W1["西一区 X ∈ [-30, -10] · 工位 N2（净宽门洞）"]
        N2West["隔墙西室\nX ∈ [-30, -18.4]"]
        N2Gate["隔墙 X ∈ [-18.4, -17.6]\n北窄缝 0.70 m（阻断）\n南宽门 1.80 m（通行）"]
        N2East["隔墙东室\nX ∈ [-17.6, -10]"]
        N2West --- N2Gate --- N2East
    end

    subgraph C["中央区 X ∈ [-10, +10] · 工位 N1 / N5"]
        N1["主地面 Plane [-10..10]² (Y=0)\nObstacleWall [-0.5..0.5]×[-3..3]×[0..2.5]\nPatrolAgent (-4,0,0) -> (+4,0,0)"]
    end

    subgraph E["东孤岛区 X ∈ [+13, +19] · 工位 N4"]
        N4["FloatingIsland (16, 0, 0)\n6.0 m × 6.0 m 独立平台"]
    end

    W2 ===|"Y=0 平缝连通"| W1 ===|"Y=0 平缝连通"| C -.->|"3.0 m 悬空断口"| E
```

| `stable_id` | `name` | `active` | `is_static` | `mesh_id` | `translation (x, y, z)` | `rotation (qx, qy, qz, qw)` | `scale (sx, sy, sz)` | 世界几何范围与工位职责 |
| :---: | :--- | :---: | :---: | :---: | :--- | :--- | :--- | :--- |
| `1` | `MainCamera` | `true` | `false` | — | `(0.0, 18.0, 5.0)` | `(-0.5948228, 0.0, 0.0, 0.8038569)` | `(1.0, 1.0, 1.0)` | 俯角 `-73°`、`fov_y_degrees = 45.0` 主相机，完整覆盖 N1 轨迹。 |
| `2` | `DirectionalSun` | `true` | `false` | — | `(0.0, 20.0, 0.0)` | `(-0.4829629, -0.2241439, -0.1294095, 0.8365163)` | `(1.0, 1.0, 1.0)` | 主方向光（`intensity = 3.2`，开启阴影）。 |
| `3` | `Surface` | `true` | `true` | `2 (Plane)` | `(0.0, 0.0, 0.0)` | `(0.0, 0.0, 0.0, 1.0)` | `(1.0, 1.0, 1.0)` | 中央主地面 `[-10..10]^2`（`Y = 0`），挂载唯一 `NavMeshSurface3D`。 |
| `4` | `SubgradeAnchor` | `true` | `true` | `0 (Cube)` | `(0.0, -0.50, 0.0)` | `(0.0, 0.0, 0.0, 1.0)` | `(2.0, 1.0, 2.0)` | 地下基准块 `Y ∈ [-1.0, 0.0]`，锁定 $b_{\min,y} = -1.00\text{ m}$ 整层对齐。 |
| `10` | `ObstacleWall` | `true` | `true` | `0 (Cube)` | `(0.0, 1.25, 0.0)` | `(0.0, 0.0, 0.0, 1.0)` | `(1.0, 2.5, 6.0)` | **工位 N1** 中央红墙：`X ∈ [-0.5, +0.5], Y ∈ [0.0, 2.5], Z ∈ [-3.0, +3.0]`。 |
| `11` | `PatrolAgent` | `true` | `false` | — | `(-4.0, 0.0, 0.0)` | `(0.0, 0.0, 0.0, 1.0)` | `(1.0, 1.0, 1.0)` | **工位 N1/N4/N5** 代理根节点，挂载 `NavAgent3D`（`speed = 4.0`）与 `NavGoalDriver.js`。 |
| `12` | `PatrolAgent_Visual` | `true` | `false` | `0 (Cube)` | `(0.0, 1.0, 0.0)` | `(0.0, 0.0, 0.0, 1.0)` | `(0.80, 2.00, 0.80)` | `parent_id = Some(11)`，翠绿代理可视体（`Y ∈ [0.0, 2.0]`，非静态不入烘焙）。 |
| `20` | `WestWingGround` | `true` | `true` | `2 (Plane)` | `(-20.0, 0.0, 0.0)` | `(0.0, 0.0, 0.0, 1.0)` | `(1.0, 1.0, 1.0)` | **工位 N2** 地面：`X ∈ [-30.0, -10.0], Z ∈ [-10.0, +10.0], Y = 0.0`。 |
| `21` | `N2_Wall_OuterNorth` | `true` | `true` | `0 (Cube)` | `(-18.0, 1.25, -7.175)` | `(0.0, 0.0, 0.0, 1.0)` | `(0.80, 2.50, 5.65)` | **工位 N2** 北外墙段：`X ∈ [-18.4, -17.6], Z ∈ [-10.00, -4.35]`。 |
| `22` | `N2_Wall_Middle` | `true` | `true` | `0 (Cube)` | `(-18.0, 1.25, -0.275)` | `(0.0, 0.0, 0.0, 1.0)` | `(0.80, 2.50, 6.75)` | **工位 N2** 中隔墙段：`Z ∈ [-3.65, +3.10]`，夹出北 `0.70 m` 窄缝与南 `1.80 m` 宽门洞。 |
| `23` | `N2_Wall_OuterSouth` | `true` | `true` | `0 (Cube)` | `(-18.0, 1.25, 7.450)` | `(0.0, 0.0, 0.0, 1.0)` | `(0.80, 2.50, 5.10)` | **工位 N2** 南外墙段：`X ∈ [-18.4, -17.6], Z ∈ [+4.90, +10.00]`。 |
| `24` | `N2_DoorPlug` | **`false`** | `true` | `0 (Cube)` | `(-18.0, 1.25, 4.000)` | `(0.0, 0.0, 0.0, 1.0)` | `(0.80, 2.50, 1.80)` | **工位 N2-B** 封门塞块：默认失活排除；激活重烘焙后封死南侧 `1.80 m` 门洞。 |
| `30` | `WestSlopeGround` | `true` | `true` | `2 (Plane)` | `(-40.0, 0.0, 0.0)` | `(0.0, 0.0, 0.0, 1.0)` | `(1.0, 1.0, 1.0)` | **工位 N3** 地面：`X ∈ [-50.0, -30.0], Z ∈ [-10.0, +10.0], Y = 0.0`。 |
| `31` | `HighPlatform_Left` | `true` | `true` | `0 (Cube)` | `(-45.6, 0.50, -3.0)` | `(0.0, 0.0, 0.0, 1.0)` | `(8.80, 3.00, 4.00)` | **工位 N3** 高台左翼：`X ∈ [-50.0, -41.2], Y ∈ [-1.0, +2.0], Z ∈ [-5.0, -1.0]`。 |
| `32` | `LowBeamLintel` | `true` | `true` | `0 (Cube)` | `(-40.0, 1.60, -3.0)` | `(0.0, 0.0, 0.0, 1.0)` | `(2.40, 0.80, 4.00)` | **工位 N3** 矮梁过街楼：顶面 `Y = +2.00 m`，梁底 `Y = +1.20 m`（净高 `1.20 m < 2.00 m`）。 |
| `33` | `HighPlatform_Right` | `true` | `true` | `0 (Cube)` | `(-34.4, 0.50, -3.0)` | `(0.0, 0.0, 0.0, 1.0)` | `(8.80, 3.00, 4.00)` | **工位 N3** 高台右翼：`X ∈ [-38.8, -30.0], Y ∈ [-1.0, +2.0], Z ∈ [-5.0, -1.0]`。 |
| `34` | `N3_BackWall_East` | `true` | `true` | `0 (Cube)` | `(-30.0, 1.25, -7.5)` | `(0.0, 0.0, 0.0, 1.0)` | `(0.80, 2.50, 5.00)` | **工位 N3** 北后院东封墙：`X ∈ [-30.4, -29.6], Z ∈ [-10.0, -5.0]`。 |
| `35` | `SlopeRamp30` | `true` | `true` | `0 (Cube)` | `(-45.8, 0.7267949, 0.8052559)` | `(0.2588190, 0.0, 0.0, 0.9659258)` | `(4.40, 0.40, 4.40)` | **工位 N3** 左侧 `30°` 缓坡（$\hat{n}_y = 0.8660254 \ge \cos 45^\circ$）：坡脚 `Z = +2.4641` 连通高台。 |
| `36` | `SlopeRamp60` | `true` | `true` | `0 (Cube)` | `(-34.2, 0.7741670, -0.5232051)` | `(0.5000000, 0.0, 0.0, 0.8660254)` | `(4.40, 0.40, 2.60)` | **工位 N3** 右侧 `60°` 陡坡（$\hat{n}_y = 0.5000000 < \cos 45^\circ$）：实心阻挡剔除。 |
| `40` | `FloatingIsland` | `true` | `true` | `2 (Plane)` | `(16.0, 0.0, 0.0)` | `(0.0, 0.0, 0.0, 1.0)` | `(0.30, 1.00, 0.30)` | **工位 N4** 悬空孤岛：`X ∈ [+13.0, +19.0], Z ∈ [-3.0, +3.0], Y = 0.0`。 |

核心实体在 `NavObstacleCourse.mscene.ron` 中的归档片段如下（`schema_version` 取升版后的 `N + 1`，如基于当前 `19` 升为 `20`）：

```ron
(
    schema_version: 20,
    name: "NavObstacleCourse",
    entities: [
        // MainCamera (1), DirectionalSun (2) ...
        (
            stable_id: 3,
            name: "Surface",
            tag: "",
            active: true,
            is_static: true,
            parent_id: None,
            sibling_index: 2,
            translation: (0.0, 0.0, 0.0),
            rotation: (0.0, 0.0, 0.0, 1.0),
            scale: (1.0, 1.0, 1.0),
            mesh: Some((
                mesh_id: 2,
                enabled: true,
                base_color: (0.28, 0.30, 0.28, 1.0),
                metallic: 0.05,
                roughness: 0.85,
                emissive: (0.0, 0.0, 0.0),
                shading_model: 0,
            )),
            navmesh_surface_3d: Some((
                enabled: true,
                asset_guid: Some(((93, 184, 34, 210, 77, 19, 68, 142, 155, 12, 201, 45, 88, 160, 7, 31))),
                asset_path: "assets/static-navmesh-3d/NavObstacleCourse_Surface.navmesh.bin",
                bake_settings: (
                    agent_radius: 0.50,
                    agent_height: 2.00,
                    max_slope_deg: 45.0,
                    max_step_height: 0.40,
                    cell_size: 0.20,
                    cell_height: 0.10,
                    min_region_area: 1.0,
                    world_bounds_override: None,
                    include_static_colliders: true,
                ),
            )),
        ),
        (
            stable_id: 11,
            name: "PatrolAgent",
            tag: "",
            active: true,
            is_static: false,
            parent_id: None,
            sibling_index: 5,
            translation: (-4.0, 0.0, 0.0),
            rotation: (0.0, 0.0, 0.0, 1.0),
            scale: (1.0, 1.0, 1.0),
            scripts: [
                (
                    slot_id: 1,
                    enabled: true,
                    script_guid: Some(((181, 63, 140, 29, 214, 95, 76, 38, 162, 179, 51, 108, 240, 17, 85, 196))),
                    script_path: "assets/static-navmesh-3d/scripts/NavGoalDriver.js",
                    fields: [
                        (name: "targetPos", value: Vec3((4.0, 0.0, 0.0))),
                        (name: "allowPartial", value: Bool(false)),
                    ],
                ),
            ],
            nav_agent_3d: Some((
                enabled: true,
                speed: 4.0,
                acceleration: 12.0,
                angular_speed_deg: 360.0,
                stopping_distance: 0.10,
                auto_braking: true,
                base_offset: 0.0,
            )),
        ),
    ],
)
```

### 4.2 五大工位精确路径点与单代理逐帧真值表（N1–N5）

#### 4.2.1 工位 N1：中央阻挡墙绕行与 `60 Hz` 单代理跟随

1. **绕行折线真值（`start = (-4.0, 0.0, 0.0)` $\to$ `goal = (+4.0, 0.0, 0.0)`，`NavQueryOptions3D::default()`）**：
   `ObstacleWall` 光栅化占 `X ∈ [-0.60, +0.60], Z ∈ [-3.00, +3.00]`（墙顶 `6` 列经 $r_{\text{erode}} = 3$ 腐蚀后存活 `0` 列不生成顶面），地面 `(2, 3)` 倒角腐蚀孔洞外扩至 `X ∈ [-1.20, +1.20], Z ∈ [-3.60, +3.60]`。A* 按 `(iz, ix)` 最小 `poly_id` 决胜默认选北绕走廊（`s_z = -1`；若对称镜像选南绕 `s_z = +1`，`X, Y, |Z|` 与总弧长完全恒等）：
   - `status == NavPathStatus3D::Complete`；
   - 精确 6 点折线（合并倒角斜边实现允许 `4..=6` 点，严禁 `< 3` 直连穿墙）：
     `[(-4.0000, 0.0000, 0.0000), (-1.2000, 0.0000, -3.2000), (-0.8000, 0.0000, -3.6000), (+0.8000, 0.0000, -3.6000), (+1.2000, 0.0000, -3.2000), (+4.0000, 0.0000, 0.0000)]`；
   - 外绕峰值满足 **`|Z| = 3.6000 m >= 3.50 m`**，全折线对墙体盒最小净距 **`0.6000 m >= 0.50 m`**，总弧长 $L_{\text{N1}} = \mathbf{11.235488\text{ m}} \in [11.10\text{ m}, 11.60\text{ m}]$。
2. **`PatrolAgent`（`speed = 4.0 m/s, acceleration = 12.0 m/s², angular_speed_deg = 360.0 deg/s, stopping_distance = 0.10 m, auto_braking = true`）逐采样帧位姿真值表**：

> [!IMPORTANT]
> 扣除 `stopping_distance = 0.10 m` 后有效行驶弧长为 `11.1355 m`。在 `60 Hz` 固定步下，`F150`（`2.500 s`）代理已绕过红墙进入东侧末段直道；代理在第 **`F183` 步（`3.050 s`）** 精确触达刹停边界进入 `AgentState::Arrived`，并在 `F190` 及后续帧保持零漂移静止。

| 固定步帧（时间） | 世界坐标 `(X, Y, Z)`（`m`，容差 `±0.02 m`；双端互差 `<= 1e-5 m`） | `current_speed`（`m/s`） | `remaining_distance`（`m`） | 偏航角 $\psi$ / 四元数 `(qx, qy, qz, qw)` | `AgentState` | 对墙体盒净距 |
| :--- | :--- | :---: | :---: | :--- | :---: | :---: |
| **`F0`**（`0.000 s`） | `(-4.0000, +0.0000, +0.0000)` | `0.0000` | `11.2355` | `+0.00°` / `(0, +0.00000, 0, +1.00000)` | `Moving` | `3.5000 m` |
| **`F30`**（`0.500 s`） | `(-3.1000, +0.0000, -1.0285)` | `4.0000` | `9.8688` | `-41.19°` / `(0, -0.35173, 0, +0.93610)` | `Moving` | `2.6000 m` |
| **`F60`**（`1.000 s`） | `(-1.7830, +0.0000, -2.5337)` | `4.0000` | `7.8688` | `-41.19°` / `(0, -0.35173, 0, +0.93610)` | `Moving` | `1.2830 m` |
| **`F90`**（`1.500 s`） | **`(-0.2511, +0.0000, -3.6000)`** | `4.0000` | `5.8688` | `-90.00°` / `(0, -0.70711, 0, +0.70711)` | `Moving` | **`0.6000 m`** |
| **`F120`**（`2.000 s`） | `(+1.4524, +0.0000, -2.9116)` | `4.0000` | `3.8688` | `-138.81°` / `(0, -0.93610, 0, +0.35173)` | `Moving` | `0.9524 m` |
| **`F150`**（`2.500 s`） | **`(+2.7694, +0.0000, -1.4064)`** | `4.0000` | `1.8688` | `-138.81°` / `(0, -0.93610, 0, +0.35173)` | `Moving` | `2.2694 m` |
| **`F183`**（`3.050 s`） | **`(+3.9341, +0.0000, -0.0753)`** | **`0.0000`** | **`0.0000`** | `-138.81°` / `(0, -0.93610, 0, +0.35173)` | **`Arrived`** | `3.4341 m` |
| **`F190`**（`3.167 s`） | **`(+3.9341, +0.0000, -0.0753)`** | **`0.0000`** | **`0.0000`** | `-138.81°` / `(0, -0.93610, 0, +0.35173)` | **`Arrived`** | 零漂移锁存 |

#### 4.2.2 工位 N2–N5：窄道阻断、坡度净高、断开孤岛与资源失效恢复真值表

| 工位与子例 | 查询／操作输入 | 预期状态 | 精确几何／行为定量判据 |
| :--- | :--- | :---: | :--- |
| **N2-A**（窄缝阻断绕宽门） | `N2_DoorPlug.active = false`；`(-15.0, 0.0, -4.0)` $\to$ `(-21.0, 0.0, -4.0)`（正对北 `0.70 m` 窄缝东西口） | **`Complete`** | 北侧 `0.70 m < 1.00 m` 窄缝存活列数 $K_{\text{survive}} = 0$ 彻底断开；南侧 `1.80 m` 宽门洞保留 `2` 列喉道 `Z ∈ [+3.80, +4.20]`。路径向南绕行：`[(-15.0, 0.0, -4.0), (-17.0, 0.0, +3.4), (-17.4, 0.0, +3.8), (-18.6, 0.0, +3.8), (-19.0, 0.0, +3.4), (-21.0, 0.0, -4.0)]`，穿越隔墙段恒在 `Z = +3.8000 m`，总长 **`17.662385 m`**（严禁 `~6.0 m` 穿缝伪路径）。 |
| **N2-B**（封死宽门洞） | 激活 `N2_DoorPlug` 并重烘焙（`island_count` 增至 **`4`**），执行同一查询 | **`Unreachable`** | $O(1)$ 孤岛快筛立即返回 `Unreachable`，`waypoints == []`，`end_poly == None`；代理调用 `setDestination` 保持 `Stopped` 与零速度。 |
| **N3-A1**（`30°` 缓坡贴合） | `(-45.8, 0.0, +4.0)` $\to$ `(-45.8, 2.0, -3.0)` | **`Complete`** | 全折点 `\|W.x + 45.8\| <= 1e-4 m`；坡脚 `Z ∈ [+2.60, +2.80], Y ∈ [0.00, 0.10]`，坡中 `Z = +1.00` 插值 `Y = +1.00 m ± 0.15 m`，坡顶 `Z ∈ [-1.00, -0.80], Y == +2.0000 m`，`Y` 单调不减。 |
| **N3-A2**（`60°` 陡坡拒绝） | `(-34.2, 0.0, +4.0)` $\to$ `(-34.2, 2.0, -3.0)`（正对 `60°` 陡坡上下） | **`Complete`** | `SlopeRamp60`（$\hat{n}_y = 0.50 < \cos 45^\circ$）生成 `0` 个多边形；路径与陡坡区交集为空，向西横移 $\min W_k.x \le -44.20\text{ m}$ 经 `30°` 缓坡及 `LowBeamLintel` 顶面（`Y = +2.00 m`）绕达目标，总长 **`>= 24.50 m`**。 |
| **N3-B1 / B2**（`1.20 m` 矮梁阻断） | B1：`(-40.0, 0.0, +4.0)` $\to$ `(-40.0, 0.0, -3.0)`，`extents = [0.4, 0.5, 0.4]`；<br/>B2：`(-40.0, 0.0, +4.0)` $\to$ `(-40.0, 0.0, -7.5)`，默认选项 | B1: **`InvalidTarget`**<br/>B2: **`Unreachable`** | 矮梁下方净高 `1.20 m < 2.00 m` 地面 100% 剔除：B1 局部包络无多边形返回 `InvalidTarget`；B2 北后院属独立 `back_courtyard_island` 返回 `Unreachable`。 |
| **N4-A**（悬空岛严格模式） | `(-4.0, 0.0, 0.0)` $\to$ `(+16.0, 0.0, 0.0)`，`allow_partial = false` | **`Unreachable`** | $O(1)$ 返回 `waypoints == []`；运行态代理保持 `Stopped`、`velocity == (0,0,0)`，零前冲零抖动。 |
| **N4-B1 / B2**（悬空岛部分可达） | B1：`(+4.0, 0.0, 0.0)` $\to$ `(+16.0, 0.0, 0.0)`，`allow_partial = true`；<br/>B2：`(-4.0, 0.0, 0.0)` $\to$ `(+16.0, 0.0, 0.0)`，`allow_partial = true` | **`Partial`** | B1 折线精确为 **`[(+4.0000, 0.0, 0.0), (+9.4000, 0.0, 0.0)]`**（末点为主地面东侧安全腐蚀边缘 `+9.4000 m`），代理在 `F95..=F96` 刹停，`F120..F150` 锁存在 **`(+9.3000, 0.0, 0.0)`**（距悬崖 `0.7000 m`）；B2 北绕红墙，经 `(+7.2000, 0.0, 0.0)` 沿 `+X` 抵 `(+9.4000, 0.0, 0.0)`，弧长 **`15.960768 m ± 0.0001 m`**，代理在 `(+9.3000, 0.0, 0.0)` 零速锁存。见 §4.2.3。 |
| **N5-1..5**（失效急停与保 GUID 恢复） | ① 启动前删 `.navmesh.bin`；② `F90` 移动中热删 `.navmesh.bin`；③ 翻转偏移 `48` 处 `1 bit`；④ 改魔数为 `MENAVM02`；⑤ 点击 `Bake` 原位修复 | `MissingAsset` / `CorruptNavMesh` / `UnsupportedVersion` $\to$ **`Ready`** | ①–④ 均仅输出 **严格 1 条去重 `WARN`**，`find_path` 返回 `NavMeshUnavailable`，组件 `asset_guid` 不抹除；② 在 `F91` 当步置 `velocity = (0,0,0)` 锁存在 `(-0.2511, 0.0, -3.6000)`；⑤ 修复后 `.meta` 的 `AssetGuid` **100% 恒等于原值**，重跑 N1 恢复 `Complete`。 |

#### 4.2.3 N4-B2 固定归档门户与弧长复算

固定工位主地面东边为 `X=10.0`。`agent_radius=0.50 m`、`cell_size=0.20 m`，东侧腐蚀三列后到 `X=9.40`。红墙及其倒角遵循 §4.2.1，悬空岛目标 `(+16,0,0)` 属于另一连通岛。以 §4.1 随库 `MENAVM01` 归档为输入，起点、目标投影和最近可达点分别落在多边形 `142`、`150`、`148`。按 §2.2.3 的中点量化排序得到走廊 `[142,143,67,68,69,70,71,66,74,75,76,77,78,79,80,81,82,83,84,85,86,87,145,146,147,148]`。下表坐标省略 `f32` 尾数，均在 `Y=0`。

| 有向门户 | 归档边端点 `(X,Z)` | 路径作用 |
| --- | --- | --- |
| `71 → 66` | `(-1.2,-3.2) → (-3.2,-2.2)` | 北绕第一拐角 |
| `74 → 75` | `(-0.8,-3.6) → (-0.6,-4.8)` | 北侧墙边起点 |
| `82 → 83` | `(+0.8,-3.6) → (+1.0,-4.8)` | 北侧墙边终点 |
| `147 → 148` | `(+7.2,+0.4) → (+7.2,-2.2)` | `P_best` 沿 `−X` 回裁与共享边交于 `(+7.2,0,0)` |

`(+0.8,0,-3.6) → (+7.2,0,0)` 可依次经过 `83～87、145～148`。`148` 的东边无邻接且在 `X=9.4`，最后一段沿 `+X`，回退 `0.10 m` 后在 `(+9.3,0,0)` 清零速度。

| 段 | 从 `(X,Y,Z)` 到 `(X,Y,Z)` | 长度（m） |
| --- | --- | ---: |
| 1 | `(-4,0,0) → (-1.2,0,-3.2)` | 4.252058325 |
| 2 | `(-1.2,0,-3.2) → (-0.8,0,-3.6)` | 0.565685425 |
| 3 | `(-0.8,0,-3.6) → (+0.8,0,-3.6)` | 1.600000000 |
| 4 | `(+0.8,0,-3.6) → (+7.2,0,0)` | 7.343023900 |
| 5 | `(+7.2,0,0) → (+9.4,0,0)` | 2.200000000 |

按各段欧氏距离求和得 `15.960767650 m`。弧长容差为 `±0.0001 m`，折点及锁存位姿按 `1e-5 m` 核对，双端比较按 §4.3。UE 结果卡按三位小数显示 `15.961 m`。

### 4.3 双端 `<= 1e-5 m` 数值等价契约与双分辨率像素隔离真值表

在同一代码候选下，`me-editor` 与 `me-player` 导出的全工位 RON 状态回执必须满足：全部查询 `status`、`waypoints.len()`、`start_poly`、`end_poly` 100% 全等，全部折点与采样帧（`F0, F30, F60, F90, F150, F183, F190`）三维坐标误差 **`<= 1e-5 m`**，四元数夹角误差 `<= 1e-4 rad`，且 `.mscene.ron` 与 `me-cli build` 产出的 `.mscene.bin` 双通道互差 `<= 1e-5 m`。

双分辨率 **`1280×720`（16:9）** 与 **`1024×768`（4:3）** 离屏 sRGB PNG 各采样点 `3×3` 邻域均值 `(R, G, B)` 真值如下：

| 探针编号与目标 | 世界采样点 `(X, Y, Z)` | `1280×720` `(px, py)` | `1024×768` `(px, py)` | Editor `Scene` 视口预期（激活 Navigation 面板） | Editor `Game` 视口（含 `game_show_gizmos = true`）与 `me-player` 预期 |
| :--- | :--- | :---: | :---: | :--- | :--- |
| **`P1_Wall_Top_Red`** | `(0.00, 2.50, 0.00)` | `(640, 347)` | `(512, 370)` | `R >= B + 80 && R >= G + 70`（墙顶腐蚀剔除无蓝网） | 全帧 `F0..F190` 保持绯红墙顶 `R >= B + 80 && R >= G + 70`（零穿墙遮挡）。 |
| **`P2_Agent_F0_West`** | `(-4.00, 1.00, 0.00)` | `(444, 369)` | `(303, 394)` | 翠绿代理：`G >= R + 55 && G >= B + 45` | **`F0` 翠绿代理**；`F90..F190` 驶离后恢复石板灰地面（`\|R - G\| <= 15 && \|B - R\| <= 12`）。 |
| **`P3_Agent_F90_Apex`** | `(-0.25, 1.70, -3.60)` | `(628, 194)` | `(499, 207)` | 无代理，带蓝调可行走地面 | `F0, F190` 非绿；**`F90` 翠绿代理**（`G >= R + 55 && G >= B + 45`，视觉实证北绕外端）。 |
| **`P4_Agent_F150_East`** | `(+2.77, 1.00, -1.41)` | `(773, 304)` | `(654, 325)` | 无代理 | **`F150` 翠绿代理**（`G >= R + 55 && G >= B + 45`）；`F0, F90, F190` 为灰地面。 |
| **`P5_Agent_F190_Goal`** | `(+3.93, 1.00, -0.08)` | `(833, 366)` | `(718, 390)` | 无代理 | `F0..F150` 为灰地面；**`F190` 稳定显示翠绿代理**（`G >= R + 55 && G >= B + 45`）。 |
| **`P6_Ground_Slate_Ref`** | `(-3.00, 0.00, +3.20)` | `(493, 533)` | `(355, 569)` | **检出 `#269EF5` 蓝网 Gizmo**：`B >= R + 35 && B >= 95` | **零蓝色 Gizmo 泄漏**：全帧保持 `\|B - R\| <= 12`，且 `Game` 与 `me-player` 整图 `MAE <= 0.002`。 |

### 4.4 无窗口后台验收矩阵与零 GB 残留自清理脚本

全部验证通过 `--nographics` 或离屏 GPU 入口在后台静默执行，不弹窗抢焦点，并在 `finally` 块强制销毁全部临时工程、构建输出与未压缩截图（若需人工 `view_image` 抽检，先调用降采样函数缩放至长边 `<= 1024 px` 且体积 `<= 250 KB`）：

| 编号 | 验证项 | 执行命令／入口 | 通过判据 |
| :---: | :--- | :--- | :--- |
| **`NV-01`** | 架构分层与零 JSON 门禁 | `python scripts/check-arch.py` | 退出码 `0`；`me-nav` 零 ECS 依赖、热路径零 `serde_json`、新增文件 `<= 280` 行。 |
| **`NV-02`** | `.navmesh.bin[.meta]` 配对门禁 | `python scripts/check-frost-asset-meta.py` + 4 类负向陷阱 | 正常库退出码 `0`；孤立二进制、孤立侧车、错版侧车与坏魔数均返回退出码 `1`。 |
| **`NV-03`** | `me-nav` 确定性算法单测 | `cargo test --locked -p me-nav` | 覆盖 `2048` 轴上限拒绝、F-01..F-14 筛选、N1–N4 真值与 `MENAVM01` 1-bit 篡改拦截。 |
| **`NV-04`** | Editor 后台全工位与生命周期 | `me-editor --nographics --verify-static-navmesh-3d <stage_dir>` | 验证 N1–N5、`Bake/Clear` `Undo/Redo`、保存重开与 `Play/Stop` 零误报陈旧、重烘焙 `AssetGuid` 恒等。 |
| **`NV-05/06`** | `me-player` 双分辨率离屏运行 | `me-player --project ... --width {1280,1024} --height {720,768} --frames {0,30,60,90,150,190} --headless-capture ... --nav-state-report ...` | 退出码 `0`；产出双分辨率 PNG 与 `player_nav_truth.ron`，满足 `P1..P6` 真值。 |
| **`NV-07`** | 双端 `<= 1e-5 m` 与像素等价 | 比对 `editor_nav_truth.ron` vs `player_nav_truth.ron` 及 `Game` vs `Player` PNG | 折点与代理位姿误差 `<= 1e-5 m`；`Scene` 检出蓝网而 `Game`/`Player` 零泄漏且 `MAE <= 0.002`。 |
| **`NV-08/09`** | `me-cli build` 随包与缺件阻断 | 正常构建 vs 删除激活 `.navmesh.bin` 后构建 | 正常退出码 `0`（成对随包且裁剪未引用网格）；缺件构建**退出码精确为 `3`** 且无半成品残留。 |
| **`NV-10`** | 历史 2D/3D 场景零回归 | `cargo test --locked -p me-scene -- nav` + 既有 2D/3D 场景只读加载 | 冻结 `MSCENE{N:02}` 与旧 `.mscene.ron` 无损加载，`scene_dirty == false`，未挂载实体 `0` 新增行。 |

```powershell
#Requires -Version 7.0
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

$RepoRoot  = (Resolve-Path 'G:\work\github\MEgine').Path
$RunId     = [guid]::NewGuid().ToString('N').Substring(0, 12)
$StageRoot = Join-Path ([System.IO.Path]::GetTempPath()) "mengine-navmesh3d-qa-$RunId"

function Invoke-Step {
    param([string]$Exe, [string[]]$ArgsList, [int]$ExpectedExit = 0)
    $out = & $Exe @ArgsList 2>&1
    if ($LASTEXITCODE -ne $ExpectedExit) {
        throw "Command failed: $Exe $($ArgsList -join ' ') (expected $ExpectedExit, got $LASTEXITCODE)`n$($out | Out-String)"
    }
}

try {
    Push-Location $RepoRoot
    New-Item -ItemType Directory -Force -Path $StageRoot | Out-Null

    Invoke-Step 'python' @('scripts/check-arch.py')
    Invoke-Step 'python' @('scripts/check-frost-asset-meta.py')
    Invoke-Step 'cargo'  @('test', '--locked', '-p', 'me-nav', '-p', 'me-scene', '--', 'nav')
    Invoke-Step 'cargo'  @('build', '--locked', '--release', '-p', 'me-editor', '-p', 'me-player', '-p', 'me-cli')

    $EditorExe = Join-Path $RepoRoot 'target\release\me-editor.exe'
    $PlayerExe = Join-Path $RepoRoot 'target\release\me-player.exe'
    $CliExe    = Join-Path $RepoRoot 'target\release\me-cli.exe'
    $EditorOut = Join-Path $StageRoot 'editor'

    Invoke-Step $EditorExe @('--nographics', '--verify-static-navmesh-3d', $EditorOut)
    $ProjectCopy = Join-Path $EditorOut 'project'
    $SceneRel    = 'assets/static-navmesh-3d/NavObstacleCourse.mscene.ron'

    foreach ($res in @(@(1280, 720), @(1024, 768))) {
        $w = [string]$res[0]; $h = [string]$res[1]
        foreach ($f in @(0, 30, 60, 90, 150, 190)) {
            Invoke-Step $PlayerExe @(
                '--project', $ProjectCopy, '--scene', $SceneRel,
                '--width', $w, '--height', $h, '--frames', [string]$f,
                '--headless-capture', (Join-Path $StageRoot "player_${w}x${h}_f${f}.png"),
                '--nav-state-report', (Join-Path $StageRoot "player_${w}x${h}_f${f}.ron")
            )
        }
    }

    $PkgOk = Join-Path $StageRoot 'pkg_desktop_ok'
    Invoke-Step $CliExe @('build', '--project', $ProjectCopy, '--out', $PkgOk)
    Remove-Item -LiteralPath (Join-Path $ProjectCopy 'assets/static-navmesh-3d/NavObstacleCourse_Surface.navmesh.bin') -Force
    Invoke-Step $CliExe @('build', '--project', $ProjectCopy, '--out', (Join-Path $StageRoot 'pkg_desktop_fail')) -ExpectedExit 3
}
finally {
    Pop-Location -ErrorAction SilentlyContinue
    if (Test-Path -LiteralPath $StageRoot) {
        Remove-Item -LiteralPath $StageRoot -Recurse -Force -ErrorAction SilentlyContinue
    }
}
```
