# 静态 3D 导航烘焙、Scene 覆盖与路径预览 UE 规范

- **任务编号**：`task_04d7d256`（前置界面 UE 设计与实现后走查基准）
- **正式系统规格**：[static-navmesh-3d.md](static-navmesh-3d.md)（`task_be8cf25c`，提交基线 `f29e85e`）
- **关联界面与工程基线**：[physics-3d-events-and-layers.md](physics-3d-events-and-layers.md) · [prefab-instance-overrides.md](prefab-instance-overrides.md) · [project-scene-list.md](project-scene-list.md)
- **源码衔接锚点**：[menus.rs](../../crates/me-editor/src/menus.rs) · [inspector_panel.rs](../../crates/me-editor/src/inspector_panel.rs) · [compositor.rs](../../crates/me-editor/src/compositor.rs) · [frame_debugger_view.rs](../../crates/me-editor/src/frame_debugger_view.rs) · [overlay.rs](../../crates/me-render/src/overlay.rs) · [check-arch.py](../../scripts/check-arch.py) · [check-frost-asset-meta.py](../../scripts/check-frost-asset-meta.py)

---

## 0. 视觉令牌、架构门禁切分与三道视口硬隔离铁律

### 0.1 模块行数门禁切分（严守单文件 `<= 280` 行预算与禁改文件红线）

当前 `crates/me-editor/src/controls.rs`（`999` 行）已逼近硬上限，`crates/me-scene/src/format.rs`（`559` 行）与 `crates/me-render/src/overlay.rs`（`561` 行）接近 `600` 行软上限。实现期**严禁向 `controls.rs` 增加净行数**，新增编辑器与渲染覆盖模块严格按表 0-1 控制体积：

| 模块路径 | 行数上限 | 核心职责边界 |
| :--- | :---: | :--- |
| `crates/me-render/src/nav_gizmo.rs`（新增） | `<= 220` 行 | 按 `(AssetGuid, revision)` 惰性构建并缓存 `+0.015 m` 抬升导航三角网、共享门户线、外边界线、代理包络圆柱及三维路径折线／止挡标 GPU 顶点；`overlay.rs` 净增 `<= 18` 行调用。 |
| `crates/me-editor/src/nav_panel.rs`（新增） | `<= 280` 行 | 渲染 `Window > AI > Navigation`（停靠 ID `"ai_navigation"`）三页签面板（`Bake`、`Object`、`Path Preview`）、六态状态横幅、体素维度预检与 `200 px` 极窄栏折行。 |
| `crates/me-editor/src/nav_actions.rs`（新增） | `<= 280` 行 | 处理 `Win_Navigation`、`NavAddSurfaceBtn`／`NavAddAgentBtn`、有序参数校验、同步／保 GUID 原子 `Bake`、`Clear` 单事务解绑、`StaleGeometry` 哈希比对与路径预览查询。 |
| `crates/me-editor/src/inspector_nav.rs`（新增） | `<= 260` 行 | 在实体 Inspector 渲染 `Fold_NavSurface3D` 与 `Fold_NavAgent3D`（含 Play / Pause 态实时速度、剩余弧长与路径状态遥测）。 |
| `crates/me-editor/src/headless_nav3d/`（新增） | 单文件 `<= 420` 行 | 承载 `--nographics --verify-static-navmesh-3d <stage_dir>` 下的参数校验、N1–N5 五工位真值、`Bake / Clear` 撤销往返、`200 px` 窄栏盒模型与双分辨率像素探针 `P1..P6` 对账。 |

### 0.2 导航网格覆盖层与路径状态视觉令牌

严格对齐上游规格 [static-navmesh-3d.md](static-navmesh-3d.md) §3.4 第 3 节锁定色值，确保 `P6_Ground_Slate_Ref` 蓝网检出真值（`B >= R + 35 && B >= 95`）稳定成立：

| 图元／界面元素 | 色彩令牌／线性或 sRGB RGBA | 几何高度偏移与深度模式 | 语义说明 |
| :--- | :--- | :--- | :--- |
| **可行走多边形填充面** | `#269EF5`（`[0.15, 0.62, 0.96, 0.32]`） | `+Y` 抬升 **`+0.015 m`**，`LessEqual` 只读深度 + Alpha 混合 | 清晰覆盖可行走地面与 `30°` 缓坡；`ObstacleWall` 墙顶、`60°` 陡坡与 `1.20 m` 矮梁下零生成。 |
| **共享门户内边线** | 浅天蓝 `[0.28, 0.78, 1.00, 0.52]` | `+Y` 抬升 `+0.016 m`，深度测试实线 | 标示相邻凸多边形 `NavPoly3D` 间的可通行门户边 $M_{uv}$。 |
| **障碍腐蚀／悬崖外边界线** | 深海蓝 `[0.05, 0.36, 0.72, 0.92]` | `+Y` 抬升 `+0.017 m`，深度测试实线 | 标示 `r_erode` 向内腐蚀后的安全停靠边界（如主地面东缘 `X = +9.40 m`、红墙四周 `0.60 m` 净距框）。 |
| **`Complete` 完整可达路径线** | `pk::OK` 翠绿 `#57E389`（`[0.34, 0.89, 0.54, 0.95]`） | `+Y` 抬升 `+0.035 m`，拐点菱形标 + 终点圆环 | 起终点同属一个 `island_id` 且折点数 `<= 256` 的三维贴地漏斗折线。 |
| **`Partial` 部分可达路径与止挡标** | 实线段琥珀 `#F5A524`（`[0.96, 0.65, 0.14, 0.95]`）+ 缺口段绯红虚线 `#F04D58` | `+Y` 抬升 `+0.035 m`，`P_best` 琥珀立柱圆环 | 实线绘出可达走廊 `P_start -> P_best`，虚线连接 `P_best -> goal` 直观暴露断口位置。 |
| **`Unreachable` / `Invalid*` 失败反馈** | `pk::ERR` 绯红 `#F04D58`（`[0.94, 0.30, 0.35, 0.90]`） | 终点 `✖` 叉标 + 起终绯红虚线 / 包络线框盒 | `Unreachable` 绘制跨岛阻断虚线；`InvalidStart/Target` 绘制搜索包络盒 `[Q - E, Q + E]`。 |
| **`StaleGeometry` 陈旧告警色** | `pk::WARN` `#F5A524` | 面板横幅 + Scene 右上角轻量胶囊 | 提示静态几何或烘焙参数已变更，当前仍沿用上一版有效网格服务。 |

### 0.3 自绘 UI 与三道视口物理硬隔离铁律

1. **装饰子节点 `"::"` 冒泡与细框 `corner_radius: 0.0` 铁律**：面板按钮、页签、复选框子文本／图标节点 ID 必须包含 `"::"`（如 `"NavBakeBtn::lbl"`）；视口浮动状态胶囊与窄栏分隔线强制 `corner_radius: 0.0`。
2. **三道视口物理硬隔离铁律（严禁蓝网或路径线泄漏至 `Game` 与 `Player`）**：
   - **防线 1**：`me-player`、`me-web-player` 与 `me-android-player` 二进制不实例化 `EditorOverlayRenderer`；
   - **防线 2**：`frame_debugger_view.rs::viewport_overlay` 在 `view_id != 0` 分支内（**即便 `game_show_gizmos == true`**）强制置 `overlay.navmesh_gizmo = None`、`overlay.nav_agent_gizmo = None`，且 `EditorCompositor::capture_game`（`view_id == 2`）永不调用叠加通道；
   - **防线 3**：`Preview3D`（`view_id == 1`）与辅助相机 `RenderTexture` 阶段 1 通道一律返回 `None`；`Scene`（`view_id == 0`）仅在 3D 模式（`!state.scene_is_2d`）且 `show_gizmos == true` 时按面板可见性渲染导航覆盖层。

---

## 1. 菜单挂载入口、`Navigation` 停靠面板与烘焙参数编辑

### 1.1 菜单与组件创建入口

| 入口路径 | 菜单项文案 | 固定 Action ID | 启用条件与单事务 `Undo` 契约 |
| :--- | :--- | :--- | :--- |
| `Window > AI > Navigation` | `Navigation` | `Win_Navigation` | 随时可用；调用 `open_dock_panel("ai_navigation", "Navigation", &["inspector", "lighting"])` 激活停靠页，并自动打开 3D `Scene` 导航网格覆盖预览。 |
| `Component > AI`<br/>`+ Add Component > AI` | `NavMesh Surface 3D`<br/>`NavMesh Agent 3D` | `NavAddSurfaceBtn`<br/>`NavAddAgentBtn` | • `is_playing` 时置灰 `Read-only while playing`；无选中实体置灰 `Select an object`；已挂载同组件置灰 `Already added`。<br/>• 点击提交 `1` 条 `TransactionBatch`（`SceneOp::SetNavMeshSurface3D` / `SetNavAgent3D`），`Ctrl+Z` 一步撤除。 |
| `Navigation` 面板空状态引导 | `+ Create NavMesh Surface` | `NavCreateSurfaceBtn` | 当场景内不存在任何 `NavMeshSurface3D` 时在 `Bake` 页签居中展示；若当前已选中静态地面实体则直接挂载于该实体，否则新建 `NavMeshSurface` 实体，记 `1` 条事务。 |

### 1.2 `Navigation · Bake` 页签与 `Fold_NavSurface3D` 参数交互规范

`Navigation` 面板顶栏设三枚等高子页签：**`Bake`（`NavTab_Bake`）**、**`Object`（`NavTab_Object`）**、**`Path Preview`（`NavTab_PathPreview`）**。`Bake` 页签与 `NavMeshSurface3D` 实体的 Inspector `Fold_NavSurface3D` 共享同一套参数绑定与有序校验逻辑：

```text
[ Bake ]  [ Object ]  [ Path Preview ]                       (ai_navigation)
────────────────────────────────────────────────────────────────────────────
Active Surface          [ 🗺 Surface (#3 · Active)         ▾ ] [Select]
Status                  ● Ready · 3 islands · 914.48 / 69.92 / 23.04 m²
Asset                   NavObstacleCourse_Surface.navmesh.bin  [Locate]
                        GUID: 5db822d2… · rev #1
────────────────────────────────────────────────────────────────────────────
▾ Agent Body & Traversal
  Agent Radius (m)      [ 0.50          ]   Agent Height (m)  [ 2.00       ]
  Max Slope (°)         [ 45.0          ]   Step Height (m)   [ 0.40       ]
▾ Voxelization & Regions
  Cell Size (m)         [ 0.20          ]   Cell Height (m)   [ 0.10       ]
  Min Region Area (m²)  [ 1.00          ]
  Derived Grid          345 × 35 × 100 voxels (Limit <= 2048/axis)
                        Corridor: < 1.20 m blocked · >= 1.60 m guaranteed
  Static Colliders      [✓] Include Static Non-Sensor Collider3D
  Override Bounds       [ ] Custom World AABB
────────────────────────────────────────────────────────────────────────────
[ Clear ]                                         [ Bake / Rebake ]
```

| 参数标签 | 固定控件 ID | 默认值与合法域 | 派生提示、有序清洗与单轴 `<= 2048` 门禁反馈 |
| :--- | :--- | :--- | :--- |
| `Agent Radius (m)` | `NavField_AgentRadius` | `0.50` · `[0.05, 5.0]` | 实时计算 $r_{\text{erode}} = \operatorname{ceil\_ratio}(R, c_s)$，并在 `NavCorridorHint::lbl` 回显必断上限 $2 r_{\text{erode}} c_s$（默认 `< 1.20 m`）与任意相位必通下限 $(2 r_{\text{erode}} + 2) c_s$（默认 `>= 1.60 m`）。 |
| `Agent Height (m)` | `NavField_AgentHeight` | `2.00` · `[0.20, 10.0]` | 实时回显最小净高层数 $h_{\text{walk}} = \operatorname{ceil\_ratio}(H, c_h)$（默认 `20` 层 = `2.00 m`）；调小至 `<= Step Height` 时自动联动提示或钳制 `Step Height < Agent Height`。 |
| `Max Slope (°)` | `NavField_MaxSlope` | `45.0` · `[0.0, 85.0]` | 超过 `85.0°` 输入描红框拦截提示 `"Max Slope must be between 0° and 85°"`（防止垂直墙面误入可行走集）。 |
| `Step Height (m)` | `NavField_StepHeight` | `0.40` · `[0.0, agent_height)` | 要求严格小于清洗后的 `Agent Height`（上限 `agent_height - 1e-4`）；越界输入描红提示 `"Must be less than Agent Height (<ah> m)"`。 |
| `Cell Size (m)`<br/>`Cell Height (m)` | `NavField_CellSize`<br/>`NavField_CellHeight` | `0.20` (`[0.05, 2.0]`)<br/>`0.10` (`[0.02, 1.0]`) | 实时刷新预估体素网格 `NavVoxelEstimate::lbl`：`"<Nx> × <Ny> × <Nz> voxels"`。<br/>• **单轴 `> 2048` 硬拦截**：当任一轴 $\tilde{N}_a > 2048$ 时，置灰 `[Bake]` 并弹出红框横幅 `NavVoxelLimitBanner`：`"✖ VoxelGridAxisExceeded: [Nx, Ny, Nz] > 2048 · need Cell Size >= <min_cs> m, Cell Height >= <min_ch> m"`，附一键修正钮 **`[Use Safe Voxel Size]`（`NavApplySafeCellBtn`）**（严禁烘焙时静默篡改作者参数）。 |
| `Min Region Area (m²)` | `NavField_MinRegionArea` | `1.00` · `[0.0, 10000.0]` | 显示孤岛剔除格数阈值 $N_{\text{min\_cells}} = \operatorname{ceil\_ratio}(A, c_s^2)$（默认 `25` 格）。 |
| `Static Colliders` | `NavIncludeCollidersToggle` | `true` | 开启时采集静态非传感器 `Collider3D`（自动排除 `is_sensor == true` 触发器与 `Dynamic / Kinematic` 刚体）。 |
| `Override Bounds` | `NavBoundsOverrideToggle`<br/>`NavField_BoundsMin/Max_{X,Y,Z}` | `false`（`None`） | 勾选后展开 `Min XYZ` / `Max XYZ`；若某轴输入 `Min > Max`，显示琥珀提示 `"Min > Max on axis · swapped automatically"` 并提供 `[Swap Min/Max]`。 |

### 1.3 `Navigation · Object` 页签（静态几何准入诊断器）

选中场景内任意实体时，`Object` 页签按上游规格 §1.3.2 的 `F-01..F-14` 规则即时给出**准入／排除结论卡片**（`NavObjEligibilityCard`），消除“为何某面墙或斜坡未进入烘焙”的排查盲区：
- 提供与 Inspector 顶栏同步的 **`Navigation Static`** 复选框（`NavObjStaticToggle`，单事务写入 `SceneStatic`）。
- 逐项核对并标色展示四道准入关卡：
  1. `Hierarchy Active`（如 `#24 N2_DoorPlug` 默认失活显示琥珀 `"Excluded · Entity is inactive"`）；
  2. `Navigation Static`（如 `#12 PatrolAgent_Visual` 非静态显示 `"Excluded · Not Static (agent mesh will not self-block)"`）；
  3. `RigidBody 3D`（若挂载启用态 `Dynamic` 或 `KinematicPosition`，显示 `"Excluded · Non-fixed RigidBody3D overrides Static"`）；
  4. `Geometry Source`（显示纳入的 `MeshRenderer` 三角形数与非传感器 `Collider3D` 代理面数；对 `ShadowsOnly`、`is_sensor == true` 或 `NaN` 变换明确标注排除原因）。

---

## 2. 六态烘焙状态反馈、陈旧／失效热恢复与 `Fold_NavAgent3D`

### 2.1 六态 `NavMeshAssetStatus3D` 视觉反馈与保 GUID 重烘焙入口

`NavStatusBanner`（同步显示于 `Navigation · Bake` 顶部与 `Fold_NavSurface3D` 顶部）严格映射上游 §3.3 六态状态机：

| 状态枚举 | 状态条色彩与文案格式 | 资产身份保护与一键恢复操作契约 |
| :--- | :--- | :--- |
| **1. `Unassigned`** | 中性灰 `○ No NavMesh baked` | 零告警；点击 **`[Bake]`（`NavBakeBtn`）** 自动分配 `assets/NavMeshes/<Scene>_<Entity>.navmesh.bin` + `.meta`，原子落盘并绑定组件（`1` 条可撤销事务）。 |
| **2. `Ready`** | 翠绿 `pk::OK` `● Ready · <V> verts · <P> polys · <I> islands · rev #<r>` | 显示绑定路径、短 GUID 与各连通岛面积摘要；点击 **`[Rebake]`（`NavBakeBtn`）** 原位覆盖 `.navmesh.bin`，**100% 不改写 `.meta`，保持 `AssetGuid` 逐字节恒等**；点击 **`[Clear]`（`NavClearBtn`）** 仅解绑组件引用不删磁盘文件，`Ctrl+Z` 一步恢复 `Ready`。 |
| **3. `StaleGeometry`** | 琥珀 `pk::WARN` `⚠ Baked NavMesh is out of date · static geometry or bake settings changed` | • 当编辑态增删改 `SceneStatic` 几何／变换（如勾选启用 `#24 N2_DoorPlug`）或调整烘焙参数使 `live_hash != baked_hash` 时即时亮起（移动相机、灯光、动态刚体、代理以及保存重开、`Play -> Stop` **100% 零误报**）。<br/>• 旧网格继续在线服务寻路不中断；主按钮高亮为琥珀色 **`[Rebake Now]`（`NavBakeBtn`）**，或按 `Ctrl+Z` 撤回几何／参数改动立即自动消退回 `Ready`。 |
| **4. `MissingAsset`** | 绯红 `pk::ERR` `✖ MissingAsset · '<asset_path>' not found on disk (GUID preserved)` | • **严禁抹除组件 `asset_guid` 与 `asset_path`**；输出严格 `1` 条去重 `WARN`（提醒此时 `me-cli build` 将以退出码 `3` 阻断）。<br/>• 运行态移动中代理当步立即置 `velocity = (0,0,0)`、`state = Stopped` 急停（如 `N5-2` `F91`）。<br/>• 提供 **`[Bake to Restore (Keep GUID)]`（`NavBakeBtn`）**：以保留的原 `AssetGuid` 原位重建文件并递增 `revision`，在线代理同拍自动恢复寻路！ |
| **5. `CorruptNavMesh`** | 绯红 `pk::ERR` `✖ CorruptNavMesh · <BLAKE3 / header / rkyv / duplicate GUID reason>` | 保留原身份，单次去重 `WARN`；提供 **`[Rebake & Repair (Keep GUID)]`（`NavBakeBtn`）** 原位覆写修复并清除告警锁存（若系重复 GUID 额外提供 `[Locate Duplicate .meta]`）。 |
| **6. `UnsupportedVersion`** | 绯红 `pk::ERR` `✖ UnsupportedVersion · archive header '<magic_or_ver>' != MENAVM01 (v1)` | 保留原身份，单次去重 `WARN`；提供 **`[Rebake as v1 (Keep GUID)]`（`NavBakeBtn`）** 一键重写为当前 `MENAVM01` 归档。 |

*注：当同场景存在 `>= 2` 个激活启用态 `NavMeshSurface3D` 时，额外显示琥珀提示 `NavMultiSurfaceWarn`（单次去重 `MultipleActiveSurfaces`），标明按 `(HierarchyOrder, bits)` 唯一生效的首个表面并提供 `[Select Active Surface]`。*

### 2.2 `Fold_NavAgent3D` 字段与运行态实时遥测

挂载 `NavAgent3D` 的实体（如 `#11 PatrolAgent`）在 Inspector 展示可勾选折叠面板 `Fold_NavAgent3D`（左侧复选框 `NavAgentEnabledToggle`，右侧 `[⋮]` `CompMenu_NavAgent3D`）：
- **6 项运动学作者参数**（支持拖拽滑条／输入，松手合并为 `1` 条 `SetNavAgent3D` 事务，`Esc` 取消还原）：`Speed (m/s)`（`NavAgent_Speed`，默认 `3.5`）、`Acceleration (m/s²)`（`NavAgent_Accel`，默认 `12.0`，下限 `0.01`）、`Angular Speed (°/s)`（`NavAgent_AngularSpeed`，默认 `360.0`）、`Stopping Distance (m)`（`NavAgent_StoppingDist`，默认 `0.10`）、`Auto Braking`（`NavAgentAutoBrakingToggle`，默认 `true`）、`Base Offset (m)`（`NavAgent_BaseOffset`，默认 `0.0`）。
- **Play / Pause / Step 只读实时遥测区（`NavAgentTelemetry`）**：
  - 实时展示：`State: <Stopped | Moving | Arrived>`、`Path: <Complete | Partial | Unreachable | NavMeshUnavailable | —>`、`Speed: <v:.2> m/s`、`Remaining: <rem:.2> m`、`Segment: <k+1>/<N> (Poly #<p>)`。
  - `Stop` 退出 `Play` 时：销毁 `NavAgentRuntime3D`，从 `EditWorldBackup` 100% 还原代理初始位姿（如 `PatrolAgent` 回到 `(-4.0, 0.0, 0.0)`）、作者参数、`scene_dirty` 与进 Play 前的 `Ready / StaleGeometry` 状态。

---

## 3. Scene 3D 导航覆盖层与路径预览（含不可达／部分可达反馈）

### 3.1 `Scene`（`view_id = 0`）覆盖层显示控制条

当 `Scene` 处于 3D 模式且激活 `ai_navigation` 面板（或选中含 `NavMeshSurface3D` / `NavAgent3D` 实体）时，在 `Scene` 视口右下角叠加轻量非遮挡开关胶囊 `NavSceneOverlayBar`（子节点带 `"::"`，按钮显式独立 ID）：
- `[✓ NavMesh]`（`NavOverlayMeshToggle`，默认开启）：控制 `#269EF5` 可行走面、门户内边与深蓝外边界显示；
- `[  Islands]`（`NavOverlayIslandsToggle`，默认关闭以保证标准单色蓝网对齐 `P6` 真值；开启时按 `island_id` 循环赋予高区分度色相，直观分辨 `main_island`、`back_courtyard_island` 与 `floating_island`）；
- `[✓ Agent & Path]`（`NavOverlayPathToggle`，默认开启）：在 `Edit` 态渲染 `Path Preview` 查询路径，在 `Play / Pause / Step` 态实时渲染选中（或全部启用）`NavAgent3D` 的剩余跟随折线、目标圆环与当前速度矢量。
- 当处于 `StaleGeometry` 时，胶囊左侧显示琥珀小徽标 `⚠ Out of Date` 与快捷按钮 **`[Rebake]`（`NavSceneQuickRebakeBtn`）**。

### 3.2 `Navigation · Path Preview` 交互与六种寻路状态视觉语言

在 `Navigation` 面板切至 `Path Preview` 页签（`NavTab_PathPreview`），作者可在不进入 `Play` 模式的情况下直接验证任意起终点的 `NavMesh3D::find_path` 行为：
- **输入控件**：`Enable Preview`（`NavPreviewEnableToggle`）、`Start XYZ`（`NavPreviewStart_{X,Y,Z}` + `[Use Selected]` + `Scene` 内 `Shift + 左键` 拾取地面点）、`Target XYZ`（`NavPreviewGoal_{X,Y,Z}` + `[Use Selected]` + `Scene` 内 `Ctrl + 左键` 拾取地面点）、`Allow Partial`（`NavPreviewAllowPartialToggle`，默认 `false`）、`Query Extents XYZ`（`NavPreviewExtents_{X,Y,Z}`，默认 `[2.0, 4.0, 2.0]`）。
- **六种 `NavPathStatus3D` 的面板与 3D 视口联动反馈**：

```text
【Complete · 完整可达（如 N1 绕墙 / N2-A 南门 / N3-A1 30°斜坡）】
  ● Start ═════════◆═════════◆═════════◆═════════◎ Goal     (全程 #57E389 翠绿贴地实线 + 折点菱形标)

【Partial · 部分可达（allow_partial = true，如 N4-B1 悬空岛止挡于 X = +9.40 m）】
  ● Start ═══════════════════▣ P_best (+9.40, 0, 0) - - - - ✖ Goal (+16.0, 0, 0)
         (#F5A524 琥珀可达实线 + 止挡立柱环)        (#F04D58 绯红虚线标示 6.60 m 悬空断口)

【Unreachable · 跨岛不可达（allow_partial = false，如 N2-B 封门 / N4-A 悬空岛）】
  ● Start (Island #0) - - - - - - - - - - - - - - - - - - - ✖ Goal (Island #2)
                              (#F04D58 绯红阻断虚线，0 折点生成)
```

| `NavPathStatus3D` | `NavPreviewResultCard` 面板诊断文案 | `Scene`（`view_id = 0`）三维图元表现 |
| :--- | :--- | :--- |
| **`Complete`** | 翠绿 `✓ Complete · <N> waypoints · Arc length <L:.3> m · Island #<id> (poly #<s> -> #<e>)` | 沿 `waypoints[0..N]` 绘制 `+0.035 m` 翠绿贴地折线、拐角菱形点（含坡脚／坡顶高度折点）与 `P_goal` 靶心环。 |
| **`Partial`** | 琥珀 `⚠ Partial · Reached closest point (<bx>, <by>, <bz>) on Island #<s_id> · <gap:.2> m from target`（或 `Truncated at 256 waypoints`） | `P_start -> P_best` 绘制琥珀实线并在 `P_best` 竖立琥珀止挡环柱；`P_best -> goal` 绘制绯红虚线直指跨岛断口。 |
| **`Unreachable`** | 绯红 `✖ Unreachable · Start (Island #<s_id>) and Target (Island #<g_id>) have no portal path (Allow Partial is OFF)` + 快捷钮 `[Enable Allow Partial]` | 起点绘绿环、终点绘绯红 `✖` 叉标，起终间绘绯红虚线（直观区分“两端均在合法网格上但孤岛断开”）。 |
| **`InvalidStart`** | 绯红 `✖ InvalidStart · Start has no NavMesh polygon within extents [<ex>, <ey>, <ez>] m` | 在 `Start` 处绘制绯红线框搜索包络盒 `[start - E, start + E]` 与 `✖` 标。 |
| **`InvalidTarget`** | 绯红 `✖ InvalidTarget · Target has no NavMesh polygon within extents [<ex>, <ey>, <ez>] m`（如 `N3-B1` 矮梁下净高不足） | 在 `Start` 绘有效投影绿点，在 `Target` 处绘制绯红线框包络盒 `[goal - E, goal + E]` 与 `✖` 标。 |
| **`NavMeshUnavailable`** | 灰／红 `✖ NavMeshUnavailable · No valid NavMesh loaded` + `[Go to Bake Tab]` | 不绘制路径图元，提示先执行 `Bake` 或修复失效资产。 |

---

## 4. `200 px` 极窄栏响应式与键盘输入隔离规范

适配 `1600 × 900`、`1024 × 720` 与 `880 × 640` 窗口（含将右侧 `Navigation` 或 `Inspector` 面板收窄至 **`200 px` 逻辑宽**）：

| 控件组 | 宽栏（`iw >= 280 px`） | 极限窄栏（`200 <= iw < 280 px` 及 `< 220 px`） |
| :--- | :--- | :--- |
| 顶栏三页签（`Bake / Object / Path Preview`） | 完整文案等分三栏 | 缩写为紧凑三胶囊 `Bake` \| `Object` \| `Preview`（每枚宽 `>= 56 px, 高 24 px`）。 |
| 烘焙与代理标量参数行 | 左标签（`120 px`）+ 右侧全宽输入框／滑条 | 统一转为“上行标题 + 下行全宽数值框”（框宽 `>= 168 px`），派生走廊净宽与体素预估文案经 `wrapped_label` 按 `iw - 20 px` 折行。 |
| 三轴向量框（`Bounds Min/Max`、`Start / Target / Extents XYZ`） | 同行 `X / Y / Z` 三列并排 | **`iw < 240 px`（含 `200 px`）自动拆分为 `X`、`Y`、`Z` 上下独立三行**，单轴输入框宽 `>= 150 px`，完整显示负号与四位小数（如 `-45.8000`）。 |
| 底部操作钮（`[Clear]`、`[Bake / Rebake]`、恢复按钮） | 同行左右并排 | 自动切换为上下全宽单列按钮（高 `26 px`），全部可交互节点严格满足 `width >= 20 px, height >= 20 px`、零横向裁切、零重叠。 |
| 键盘流与快捷键屏蔽 | `Tab / Shift+Tab` 顺序遍历当前页签各输入控件；任意数值框聚焦（`FocusedInput::InspectorCanvas` / `InspectorNumber`）期间，严格屏蔽 `Q / W / E / R / T / F / Delete / Backspace` 触发 3D 视口漫游／变换工具切换或实体删除；按 `Enter` 提交单条事务，按 `Esc` 还原原值。 |

---

## 5. 映射 `N1 ~ N5` 双端断言的可复现走查步骤与 `NVU-01 ~ NVU-12` 清单

### 5.1 `N1 ~ N5` 各工位界面反馈与双端运行断言对照表

以下走查步骤直接基于上游规格 [static-navmesh-3d.md](static-navmesh-3d.md) §4.1–§4.3 的零外部版权主场景 `assets/static-navmesh-3d/NavObstacleCourse.mscene.ron`（`345 × 35 × 100` 体素，初始 `island_count == 3`）：

| 工位编号与操作步骤 | Editor 面板、Scene 3D 覆盖层与路径预览预期反馈 | 双端（Editor Play vs `me-player`）定量路径与像素断言 |
| :--- | :--- | :--- |
| **工位 N1 · 中央红墙绕行与跟随**<br/>1. 打开场景并激活 `Window > AI > Navigation`；<br/>2. 在 `Path Preview` 输入 `(-4,0,0) -> (+4,0,0)`；<br/>3. 点击 `Play` 观察 `#11 PatrolAgent` 运行至 `F190` 后点 `Stop`。 | • `Bake` 页显示 `● Ready · 3 islands`，`Scene` 铺满 `#269EF5` 蓝网，但 `#10 ObstacleWall` 墙顶无蓝网且墙周留出 `0.60 m` 深蓝腐蚀净空框；<br/>• `Path Preview` 显示翠绿 `✓ Complete · 6 waypoints · 11.235 m` 北绕折线；<br/>• `Play` 期 `#11` 面板实时跳变：`F0` `Moving (rem 11.24 m)` $\to$ `F90` 外绕顶点 `(-0.2511, 0, -3.6000)` $\to$ **`F183` 切为 `Arrived (speed 0.00, rem 0.00)`**；`Stop` 后回到 `(-4,0,0)` 且 `scene_dirty == false`。 | • 折线外绕峰值 `\|Z\| = 3.6000 m >= 3.50 m`，总弧长 `11.235488 m`；<br/>• 双端 `F0, F30, F60, F90, F150, F183, F190` 坐标互差 **`<= 1e-5 m`**；<br/>• `1280×720` 与 `1024×768` 探针：`P1` 红墙顶无蓝网、`P2(F0)/P3(F90)/P4(F150)/P5(F190)` 检出翠绿代理、`P6` 在 `Scene` 检出蓝网（`B >= R+35`）而在 `Game` 与 `me-player` **零蓝网泄漏**（`\|B-R\| <= 12`，`MAE <= 0.002`）。 |
| **工位 N2 · 窄道阻断（N2-A）与封门重烘焙（N2-B）**<br/>1. 预览 `(-15,0,-4) -> (-21,0,-4)`；<br/>2. 在 Hierarchy 启用 `#24 N2_DoorPlug`；<br/>3. 观察陈旧提示并点击 `[Rebake Now]`，复测同一查询后 `Ctrl+Z` 还原。 | • **N2-A**：北侧 `0.70 m < 1.20 m` 窄缝蓝网完全断开，南侧 `1.80 m` 宽门保留蓝色喉道；预览显示翠绿 `✓ Complete · 17.662 m` 南绕折线；<br/>• **启用 `#24` 后**：`Bake` 页与 `Scene` 角标立即变为琥珀色 **`⚠ Baked NavMesh is out of date`**（`StaleGeometry`）；<br/>• **N2-B 点击 `[Rebake Now]`**：原 `.meta` `AssetGuid` 不变，状态恢复 `● Ready · 4 islands`，预览立即变为绯红 **`✖ Unreachable`** 阻断虚线。 | • **N2-A**：折线经 `Z = +3.8000 m` 穿过南门，总长 **`17.662385 m`**（零穿北缝）；<br/>• **N2-B**：$O(1)$ 返回 `Unreachable`、`waypoints == []`；代理执行 `setDestination` 保持 `Stopped` 与零速度。 |
| **工位 N3 · `30°/60°` 坡度与 `1.20 m` 矮梁净高**<br/>1. 核查西二区 `#35 SlopeRamp30`、`#36 SlopeRamp60` 与 `#32 LowBeamLintel` 蓝网；<br/>2. 依次预览 N3-A1、N3-A2、N3-B1、N3-B2。 | • `Scene` 中 `30°` 缓坡铺有连续蓝网直通 `Y = +2.0 m` 高台，而 `60°` 陡坡（`> 45°`）与 `LowBeamLintel` 下方地面（净高 `1.20 m < 2.00 m`）**无任何蓝网**（矮梁顶面 `Y = +2.0 m` 有蓝网）；<br/>• **N3-A1** 显示贴坡翠绿折线（保留坡脚／坡顶折点）；**N3-A2** 显示向西大绕行翠绿折线；**N3-B1**（`extents=[0.4,0.5,0.4]`）在矮梁下绘绯红包络盒并报 **`✖ InvalidTarget`**；**N3-B2** 指向北后院报 **`✖ Unreachable`**。 | • **N3-A1**：`\|W.x + 45.8\| <= 1e-4 m`，`Y` 由 `0.0` 单调升至 `+2.0000 m`；<br/>• **N3-A2**：路径与 `60°` 坡零交集，$\min W_k.x \le -44.20\text{ m}$，总长 **`>= 24.50 m`**；<br/>• **N3-B1 / B2**：精确返回 `InvalidTarget` / `Unreachable`。 |
| **工位 N4 · 悬空孤岛不可达（N4-A）与部分可达（N4-B1/B2）**<br/>1. 预览 `(-4,0,0) -> (+16,0,0)`（`Allow Partial` 关）；<br/>2. 勾选 `Allow Partial` 预览 `(+4,0,0) -> (+16,0,0)` 与 `(-4,0,0) -> (+16,0,0)` 并运行跟随。 | • **N4-A（关）**：面板报绯红 `✖ Unreachable (Island #0 vs Island #2)`，视口绘起终绯红虚线与终点 `✖`；<br/>• **N4-B1/B2（开）**：面板切换为琥珀 **`⚠ Partial · Reached (+9.400, 0.000, 0.000)`**，视口绘琥珀可达实线至主地面东侧腐蚀边 `(+9.40, 0, 0)` 竖立琥珀止挡柱，再以绯红虚线跨过 `3.0 m` 虚空连向 `(+16, 0, 0)`。 | • **N4-A**：`Unreachable`，代理零移动；<br/>• **N4-B1**：折线精确为 `[(+4.0,0,0), (+9.4,0,0)]`，代理在 `F95..F96` 刹停锁存在 **`(+9.3000, 0.0, 0.0)`**（距 `X=+10.0` 悬崖 `0.7000 m`）；**N4-B2** 北绕红墙，经 `(+7.2,0,0)` 沿 `+X` 抵 `(+9.4,0,0)`。结果卡弧长显示 `15.961 m`，数值回执为 `15.960768 m ± 0.0001 m`，代理在 `(+9.3,0,0)` 零速锁存。复算见 [系统规格 §4.2.3](static-navmesh-3d.md#423-n4-b2-固定归档门户与弧长复算)。 |
| **工位 N5 · 资源失效急停与保 GUID 原位重烘焙（N5-1..5）**<br/>1. 模拟删 `.navmesh.bin`、`F90` 移动中热删、`48` 偏移翻转 `1 bit`、改头 `MENAVM02`；<br/>2. 点击 `[Bake to Restore / Repair]` 修复。 | • 四类故障分别在面板精准弹出绯红 `✖ MissingAsset`、`✖ CorruptNavMesh (BLAKE3 checksum mismatch)`、`✖ UnsupportedVersion`，各仅记 **`1` 条去重 `WARN`**，组件 `asset_guid / asset_path` 零丢失；<br/>• `F90` 热删后 `F91` 代理遥测立即变为 `Stopped · NavMeshUnavailable · Speed 0.00 m/s`；<br/>• 点击 **`[Bake]`** 修复后立即恢复翠绿 `● Ready` 且 `.meta` 的 `AssetGuid` **100% 字节不变**。 | • `F90` 热删在 `F91` 当步零超调急停于 `(-0.2511, 0.0, -3.6000)`，零崩溃零 `NaN`；<br/>• 缺件状态下执行 `me-cli build` **退出码精确为 `3`**；修复重烘焙后 `check:asset-meta` 与 N1 全链路恢复通过。 |

### 5.2 标准无窗口复现命令与零残留清理契约

所有自动化与手工走查临时产物统一放入临时沙盒目录并在 `finally` 中强制清空（**严禁向 `docs/` 提交截图、运行日志或状态回执；调用读图工具抽检离屏 PNG 前必须先降采样至长边 `<= 1024 px` 且文件 `<= 250 KB`，单轮最多读取 2 张**）：

```powershell
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

$base = Join-Path $PWD 'tmp/docs-artifacts/testing-batches/static-navmesh-3d'
$stage = Join-Path $base ("run-" + [guid]::NewGuid().ToString('N').Substring(0, 12))
New-Item -ItemType Directory -Force -Path $stage | Out-Null

try {
    python scripts/check-arch.py
    if ($LASTEXITCODE -ne 0) { throw "check-arch.py failed" }
    npm.cmd run check:asset-meta
    if ($LASTEXITCODE -ne 0) { throw "check:asset-meta failed" }

    cargo test --locked -p me-nav -p me-scene -p me-editor -- nav
    if ($LASTEXITCODE -ne 0) { throw "nav unit tests failed" }

    cargo build --locked --release -p me-editor -p me-player -p me-cli
    if ($LASTEXITCODE -ne 0) { throw "release build failed" }

    # 1) 执行 Editor 无窗口全工位与界面几何验证（覆盖 NVU-01..NVU-12）
    & .\target\release\me-editor.exe --nographics --verify-static-navmesh-3d "$stage/editor" `
        2>&1 | Tee-Object -FilePath "$base/latest-editor-verify.log"
    if ($LASTEXITCODE -ne 0) { throw "verify-static-navmesh-3d failed ($LASTEXITCODE)" }

    # 2) 执行独立 me-player 双分辨率固定步对账与 me-cli 缺件退出码 3 验证
    $proj = "$stage/editor/project"
    $scene = 'assets/static-navmesh-3d/NavObstacleCourse.mscene.ron'
    foreach ($res in @(@(1280, 720), @(1024, 768))) {
        foreach ($f in @(0, 30, 60, 90, 150, 190)) {
            & .\target\release\me-player.exe --project $proj --scene $scene `
                --width $res[0] --height $res[1] --frames $f `
                --headless-capture "$stage/p_$($res[0])x$($res[1])_f$f.png" `
                --nav-state-report "$stage/p_$($res[0])x$($res[1])_f$f.ron"
            if ($LASTEXITCODE -ne 0) { throw "me-player f$f failed ($LASTEXITCODE)" }
        }
    }
    & .\target\release\me-cli.exe build --project $proj --out "$stage/pkg_ok"
    if ($LASTEXITCODE -ne 0) { throw "me-cli build ok failed" }
    Remove-Item -LiteralPath "$proj/assets/static-navmesh-3d/NavObstacleCourse_Surface.navmesh.bin" -Force
    & .\target\release\me-cli.exe build --project $proj --out "$stage/pkg_fail" 2>$null
    if ($LASTEXITCODE -ne 3) { throw "Expected me-cli missing-navmesh exit code 3, got $LASTEXITCODE" }
}
finally {
    if (Test-Path -LiteralPath $stage) {
        Remove-Item -LiteralPath $stage -Recurse -Force -ErrorAction SilentlyContinue
    }
}
```

- **离屏与独立桌面会话边界（`DESK-*`）**：`--nographics` 完整覆盖参数边界校验、六态烘焙与保 GUID 恢复、Scene 蓝网与 Game/Player 隔离探针 `P1..P6`、N1–N5 双端 `<= 1e-5 m` 轨迹对账与 `200 px` 窄栏盒模型断言；真实 3D 视口下 `Shift/Ctrl + 左键` 地面拾取预览点的跟手交互观感归入 `docs/testing-batches.md` 独立非前台 Windows 桌面会话合并补验。

### 5.3 实现后界面走查逐项验收清单（`NVU-01 ~ NVU-12`）

| 编号 | 走查维度 | 具体通过判据 |
| :--- | :--- | :--- |
| **`NVU-01`** | **架构门禁与 `.meta` 提交门禁** | `check-arch.py` 与 `check-frost-asset-meta.py` 退出码均为 `0`（`me-nav` 零 ECS／零 JSON，新增文件 `<= 280` 行，`controls.rs` 零净增行；4 类坏侧车／坏魔数负向用例退出 `1`）。 |
| **`NVU-02`** | **面板／菜单入口与单事务 `Undo`** | `Window > AI > Navigation`（`"ai_navigation"`）与 `NavAddSurfaceBtn`／`NavAddAgentBtn` 正常挂载；参数编辑与 `[Clear]` 均走单笔 `TransactionBatch`，`Ctrl+Z / Ctrl+Y` 一步往返。 |
| **`NVU-03`** | **参数有序校验与 `2048` 轴上限拦截** | `Step Height >= Agent Height`、`Max Slope > 85°` 红框拦截；实时回显体素维度与必断／必通走廊净宽；单轴 `> 2048` 弹出 `VoxelGridAxisExceeded` 并提供 `[Use Safe Voxel Size]`，绝不静默篡改参数。 |
| **`NVU-04`** | **`Object` 静态准入诊断（`F-01..F-14`）** | 选中不同实体准确展示纳入或排除原因（失活、非 `SceneStatic`、`Dynamic/Kinematic` 刚体、`ShadowsOnly`、`is_sensor == true` 触发器）。 |
| **`NVU-05`** | **Scene `#269EF5` 蓝网与三道视口隔离** | `Scene`（`view_id = 0`）准确检出 `P6` 蓝网（`B >= R+35 && B >= 95`）且 `P1` 红墙顶无蓝网；`Game`（含 `game_show_gizmos = true`）、`Preview3D` 与 `me-player` **零蓝网／路径线泄漏**（`MAE <= 0.002`）。 |
| **`NVU-06`** | **路径预览完整可达（N1 / N2-A / N3-A1/A2）** | 翠绿折线准确展示 N1 北绕（`11.235 m`）、N2-A 避北 `0.70 m` 窄缝绕南 `1.80 m` 门（`17.662 m`）、N3-A1 `30°` 斜坡贴地及 N3-A2 避 `60°` 陡坡西绕（`>= 24.50 m`）。 |
| **`NVU-07`** | **不可达与包络失效反馈（N2-B / N3-B / N4-A）** | 异岛严格模式（N2-B 封门 `4 islands`、N3-B2 后院、N4-A 悬空岛）报绯红 `✖ Unreachable` 并绘阻断虚线；矮梁下 N3-B1 绘绯红搜索包络盒并报 `✖ InvalidTarget`。 |
| **`NVU-08`** | **部分可达止挡反馈（N4-B1 / N4-B2）** | 开启 `Allow Partial` 后报琥珀 `⚠ Partial`，绘琥珀可达实线并在主地面腐蚀边 `(+9.4000, 0, 0)` 竖立止挡标，剩余跨海断口绘绯红虚线。B2 预览保留北绕及 `(+7.2,0,0)` 进场折点，弧长显示 `15.961 m`，数值回执须满足 §5.1 容差。两组代理均在 `(+9.3000, 0, 0)` 零速锁存，双端按系统规格 §4.3 对账。 |
| **`NVU-09`** | **零误报陈旧检测与保 GUID 重烘焙** | 改静态几何／参数即时触发琥珀 `StaleGeometry`（保存重开、`Play -> Stop`、动相机／代理零误报）；点击 `[Rebake]` 原位覆盖 `.navmesh.bin`，`.meta` 的 `AssetGuid` 100% 字节恒等。 |
| **`NVU-10`** | **失效急停热恢复（N5）与构建阻断** | 缺件、`F90` 热删、`BLAKE3` 篡改、异版魔数各仅记 `1` 条去重 `WARN` 且保留原 GUID，`F91` 当步零超调急停；点击 `[Bake]` 原位修复恢复 `Ready`；缺件时 `me-cli build` 退出码精确为 `3`。 |
| **`NVU-11`** | **`Play / Pause / Step / Stop` 与双端等价** | Play 态实时刷新 `NavAgent3D` 状态／速率／剩余距离遥测，双端全工位折点与采样帧位姿差 `<= 1e-5 m`；`Stop` 后 100% 还原初始位姿与 `scene_dirty`。 |
| **`NVU-12`** | **`200 px` 极窄栏几何与焦点屏蔽** | `880×640`（`200 px` 面板宽）下页签压缩、`< 240 px` 三轴框拆为独立三行、操作钮全宽单列，全部可交互控件 `width >= 20 px`、零裁切、零重叠；输入框聚焦时屏蔽 `Q/W/E/R/T/F/Delete`。 |
