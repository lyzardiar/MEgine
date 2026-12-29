# 3D GPU 骨骼蒙皮导入、Inspector 与 Animator 交互 UE 规格

- **任务编号**：`task_61f8819c`
- **所属分期**：[unity-capability-roadmap.md](unity-capability-roadmap.md) Phase 3B（3D GPU 骨骼蒙皮与 glTF 导入补全）
- **上游系统规格**：[gpu-skinning-3d.md](gpu-skinning-3d.md)（`task_da88fcf4`，提交 `4c6c9a5`）
- **关联界面基线**：[unity-editor-alignment.md](unity-editor-alignment.md) · [sprite-skinning-2d-ue.md](sprite-skinning-2d-ue.md) · [sprite-canvas-animation-ue.md](sprite-canvas-animation-ue.md)
- **架构合规基线**：`scripts/check-arch.py`（`me-base / me-asset / me-gpu` 零 ECS，`me-scene` 零 `serde_json`，单文件 `<= 600` 行）
- **本地交互示意图（存放于 `tmp/`，不入库）**：
  - `Model Importer` 四页签预览与实体 `Fold_SkinnedMesh3D`：`tmp/docs-artifacts/gpu-skinning-3d-ue/01-glb-importer-and-skinned-inspector.svg`
  - `MultiInstance` 同网格双实例姿态、阴影同步与 `Animator` 绑定：`tmp/docs-artifacts/gpu-skinning-3d-ue/02-multi-instance-poses-shadows-and-animator.svg`
  - 失效数据双端分界、保存重开/`Stop` 恢复与 `200px` 窄栏规范：`tmp/docs-artifacts/gpu-skinning-3d-ue/03-fault-fallback-play-stop-and-narrow.svg`

---

## 1. 现有壳层复用与模块拆分边界

### 1.1 复用既有三处编辑器入口（零新增独立停靠窗）

1. **`Project` 模型导入器（复用 `mesh_inspector.rs::build_glb_model_inspector`）**：
   - 直接激活现有已搭好壳层的四页签栏 `GlbImporterTabs`（`GlbTab_0: "Model"`, `GlbTab_1: "Rig"`, `GlbTab_2: "Animation"`, `GlbTab_3: "Materials"`）与底部 `MaterialPreviewViewport (view_id: 1)` 抽屉，补齐 `Rig` 关节拓扑诊断、`Animation` 内嵌 Clip 列表与蒙皮预览 Scrub。
2. **实体 `Inspector`（紧接 `MeshRenderer` 下方挂载 `Fold_SkinnedMesh3D`）**：
   - 保持静态网格实体的 `Mesh Filter / Mesh Renderer / Material` 零改动；仅对挂载 `SkinnedMesh3D` 的实体渲染 `Skinned Mesh 3D` 折叠段与多实例调色板遥测卡。
3. **`Animator` 状态机窗口（复用 `animator_panel.rs` `Ctrl+9`）**：
   - 在左侧栏选中状态节点的迷你检视区将静态 `Motion` 文本升级为可拾取下拉 `Pick_AnimStateMotion3D`，直接绑定模型内嵌 `AnimationClip` 并启用关节四元数混合过渡，同时自动旁路旧版演示 `bob_amp / spin_deg` 位移。

### 1.2 单文件行数门禁与新增模块划分

鉴于现有 `mesh_inspector.rs`（`539` 行）与 `animator_panel.rs`（`585` 行）均已逼近 `600` 行软上限，新增 UI 逻辑严禁直接堆入原文件，拆分为以下子模块：

| 文件路径 | 行数预算 | 核心职责与挂接方式 |
| --- | --- | --- |
| `crates/me-editor/src/inspector_skinned_3d.rs` | `<= 420` 行 | 承载 `Model Importer` 的 `Rig / Animation` 页签内容与预览控制条，以及场景实体的 `Fold_SkinnedMesh3D`、多实例 `Skin3dInstanceTelemetry` 卡与窄栏折行布局。 |
| `crates/me-editor/src/animator_skin3d_ext.rs` | `<= 260` 行 | 为 `animator_panel.rs` 提供 3D 蒙皮实体的状态 `Pick_AnimStateMotion3D` 拾取、Cross-Fade 摘要与 `LocalTransform` 防污染状态提示。 |
| `crates/me-editor/src/headless_skinning_3d.rs` | `<= 450` 行 | 实现 `--nographics --verify-gpu-skinning-3d <out>`，完成 `TwoJointBar` 导入、双实例共享网格与独立调色板核验、保存重开、Play/Stop、静态回退及离屏 UI 抓图。 |

- **自绘 UI 防坑约束**：所有按钮、页签、拾取框内部纯装饰图标与标签名称**必须包含 `"::"`**（如 `"GlbTab_1::lbl"`、`"Pick_Skin3dClip::ic"`），确保 `resolve_hit` 精确冒泡；所有进度条与分隔细线显式设置 `corner_radius: 0.0`。

---

## 2. glTF/GLB 导入检视与 `TwoJointBar` 双实例标准操作顺序

### 2.1 `Project` 模型导入器（`Model Importer`）四页签布局与字段

在 `Project` 单击选中 `.glb` 或 `.gltf` 文件（如 `assets/gpu-skinning-3d/Models/TwoJointBar.glb`）时，右侧 `Inspector` 渲染四页签导入检视器 + 底部 3D 实时预览抽屉：

| 页签 / 区域 ID | 核心控件 ID | 展示信息与交互规则（以 `TwoJointBar.glb` 为例） |
| --- | --- | --- |
| **页签栏与顶栏**<br/>`GlbImporterTabs` | `GlbTab_0..3`<br/>`Btn_GlbReimport` | 切换 `Model` \| `Rig (<J>)` \| `Animation (<C>)` \| `Materials`，右侧附 `[↻ Reimport]`（清除该文件 `gltf_mesh_v5` 缓存并重新烘焙校验）。 |
| **0. `Model` 页签** | `GlbMetaCard`<br/>`AssetOpenSelectedBtn` | 展示顶点与双流显存遥测：蒙皮模型显示 `Streams: Slot0 Static (48B) + Slot1 Skin (24B)`，静态模型显示 `Streams: Slot0 Static (48B only · 0B skin overhead)`；若源文件含 `JOINTS_1/WEIGHTS_1`，显示浅黄信息条 `4-bone limit: extra influences truncated & renormalized`。底部常驻 `[📥 Instantiate in Scene]` 与 `[📂 Show in Explorer]`。 |
| **1. `Rig` 页签** | `GlbRigSummaryCard`<br/>`GlbJointList` | 正常态显示绿标 `✓ Skin #0 · 2 / 256 Joints · Topological Order Verified · Valid IBM`，下方按重排后的拓扑下标列出 `#0 Root (parent: None)`、`#1 Tip (parent: #0 Root, rest: (1,0,0))`。<br/>若选中损坏资产（如 `InvalidWeightsBar.glb`），顶部置顶红底诊断卡（详列错误码、首个违规顶点/关节号及双端回退策略）。 |
| **2. `Animation` 页签** | `GlbClipRow_<idx>`<br/>`Btn_GlbPrevPlay`<br/>`Slider_GlbPrevTime` | 列出 `doc.animations()` 导入的全部关节 Clip：`[0] Rest (1.00s · 2 tracks · Linear)`、`[1] Bend90 (1.00s · 2 tracks · Linear)`（若源通道为 `CUBICSPLINE`，标注 `⚠ Cubic->Linear`）。单击任一行即切换底部 `MaterialPreviewViewport (view_id: 1)` 当前预览 Clip，支持点击 `▶/⏸` 或拖动 `Slider_GlbPrevTime`（`0.00s..1.00s`）并配合 `[Lit \| Wire \| Norm]` 实时检视 `0° -> +90°` 实心与线框蒙皮形变。 |
| **3. `Materials` 页签** | `GlbMatSummary` | 只读列出 glTF 基础色因子、金属度/粗糙度及纹理槽摘要，提示实例化后可在实体 `Fold_Material` 按实例独立覆写（如 `Arm_Rest` 改红、`Arm_Bent` 改青）。 |

### 2.2 搭建 `MultiInstance` 同网格双实例的标准操作顺序

1. **步骤 1（资产校验）**：在 `Project` 选中 `Models/TwoJointBar.glb`，确认配对 `.glb.meta` 存在，切到 `Rig` 与 `Animation` 页签确认 `2 Joints` 与 `"Rest" / "Bend90"` 两条 Clip 均绿标就绪。
2. **步骤 2（实例化实例 A `Arm_Rest`）**：点击 `[📥 Instantiate in Scene]`（或双击 / 拖入 `Scene` 或 `Hierarchy`）——生成单笔 `TransactionLog` 事务：上传 **1 份**共享 GPU 几何（分配 `mesh_id` 及 Slot 1 缓冲），创建实体并自动挂载 `MeshRenderer` + `SkinnedMesh3D { model_guid, model_path, skin_index: 0, clip_name: "Rest", playing: true, looping: true, speed: 1.0, initial_time: 0.0 }` + `Skeleton` + `SkinMatrices` + `AnimatorStateMachine`；将其重命名为 `Arm_Rest`，位置设为 `(-2.5, 0.2, 0.0)`，材质 `Base Color` 设为红色 `[0.90, 0.15, 0.15, 1.0]`。
3. **步骤 3（创建共享网格实例 B `Arm_Bent`）**：选中 `Arm_Rest` 按 `Ctrl+D` 复制（或再次从 `Project` 拖入 `TwoJointBar.glb`，导入器按路径/GUID 命中已驻留网格，**复用同一 `mesh_id` 不重复上传顶点缓冲**）；重命名为 `Arm_Bent`，位置设为 `(+0.5, 0.2, 0.0)`，材质 `Base Color` 设为青色 `[0.15, 0.75, 0.90, 1.0]`。
4. **步骤 4（绑定独立 Clip 与辨识姿态）**：在 `Arm_Bent` 的 `Fold_SkinnedMesh3D` 中点击 `Pick_Skin3dClip` 选择 `"Bend90"`；观察两实例遥测卡确认 `Shared Mesh ID` 相同、而 `Palette Slice` 分别为 `[1..3)` 与 `[3..5)`。
5. **步骤 5（可选状态机控制）**：若需状态条件切换，点击 `+ Add Component > Animation > Animator Controller` 并在 `Animator (Ctrl+9)` 为各状态拾取 `"Rest"` / `"Bend90"`。

---

## 3. 实体 `Fold_SkinnedMesh3D`、双实例姿态辨识与 `Animator` 交互

### 3.1 `Fold_SkinnedMesh3D` 组件字段与遥测规格

`Fold_SkinnedMesh3D` 紧随 `Fold_Mesh`（`Mesh Renderer`）下方渲染，带标题栏启用开关 `Chk_Skin3dEnabled` 与 `⋮` 组件菜单（`CompMenu_SkinnedMesh3D`）：

| 字段标签 | 固定控件 ID | 交互规则与持久化映射 |
| --- | --- | --- |
| `Enabled`（标题栏复选框） | `Chk_Skin3dEnabled` | 勾选时每帧上传该实例 `SkinMatrices` 切片；取消勾选时提取器将 `GpuDrawObject.skin_info` 置为 `[0, 0, 0, 0]`，GPU 着色器立即回退为单位矩阵静态绑定姿态（不销毁组件配置）。 |
| `Model Asset` | `Slot_Skin3dModel`<br/>`Btn_Skin3dLocate`<br/>`Btn_Skin3dInspect` | 展示 `<FileName> (Skin #<skin_index>)`；支持点击列表拾取或从 `Project` 拖放 `.glb/.gltf` 替换，同时持久化 `model_guid: Option<AssetGuid>` 与 `model_path: String`。点 `Locate` 高亮资产，点 `Import` 跳至 `Model Importer`。 |
| `Animation Clip` | `Pick_Skin3dClip` | 下拉列出当前模型内嵌全部 Clip 名称及 `"None (Bind Pose)"`，写入 `SkinnedMesh3D.clip_name`（单步撤销事务）。<br/>**与 `AnimatorController` 互斥提示**：若同实体挂载了 `AnimatorController`，此行自动切为只读胶囊 `Driven by Animator: '<state>' -> '<motion>'` + `[↗ Open Graph]`（`Win_Animator`）。 |
| `Playing` / `Loop Time` | `Chk_Skin3dPlaying`<br/>`Chk_Skin3dLoop` | 分别控制进入 Play 时是否自动推进（`playing`）以及到末尾后循环或停在末帧（`looping`），实时同步至 `AnimatorStateMachine`。 |
| `Speed` | `Slider_Skin3dSpeed` | 范围 `-4.0..=4.0`（默认 `1.0`），右侧配 `[1×]` 快速复位；`0.0` 冻结在当前时刻。 |
| `Initial / Scrub (s)` | `Slider_Skin3dTime` | 范围 `0.0..=clip_duration`。**Edit 态拖动行为**：实时更新 `initial_time` 并立即重算一次该实例的 `SkinMatrices` 刷新 `Scene / Game` 视口（含方向光阴影与线框），释放鼠标合并提交为 1 笔 `TransactionLog` 事务；**Play 态显示行为**：实时只读指示当前运行秒数与归一化进度（如 `0.50s / 1.00s · F30`）。 |
| **实例遥测卡** | `Skin3dInstanceTelemetry` | 底部常驻单色诊断框，明确显示：<br/>1) `Shared Mesh #<mesh_id> (Slot0 48B + Slot1 24B)`；<br/>2) `Joints: <J> · Palette Slice: skin_matrices[<off> .. <off+J>)`。<br/>直接供作者与自动化走查核对“共享网格 + 独立调色板区间”。 |

### 3.2 多实例姿态辨识与四通道同步视觉核验

1. **`Hierarchy` 微章区分**：`panels.rs::build_entity_row` 对挂载有效 `SkinnedMesh3D` 的实体在行尾显示青色微章 `[Skin · <ClipName>]`（如 `Arm_Rest` 显示 `[Skin · Rest]`，`Arm_Bent` 显示 `[Skin · Bend90]`；回退异常态显示琥珀/红色 `[⚠ Skin Static]`）。
2. **`Scene / Game` 四通道同步核验入口**：
   - 在 `Scene` 顶栏切换 `Shaded` → `Wireframe` → `Shaded Wireframe` → `Normal`：因 `pbr_forward.wgsl` 的实心、法线伴随矩阵与 `vs_wire_skinned` 共用同一 `compute_skin_mat` 与 `skin_info`，`Arm_Bent` 在 `t = 0.50s (F30)` 弯折 `+90°` 时，**PBR 受光面、深度缓冲（SSAO 肘部折痕）、线框网格以及 `y = -1.0` 地面上的主方向光投影阴影（`shadow.wgsl`）100% 同步弯折**，原水平前臂下方的 `B_shadow_void (443, 205)` 干净恢复受光地面，零静态残影。

### 3.3 `Animator (Ctrl+9)` 3D 蒙皮状态绑定交互

- 当选中含 `SkinnedMesh3D + AnimatorController` 的实体打开 `Animator` 面板并单击某状态卡片时：
  1. 左侧栏底部 `STATE: <name>` 区显示下拉选择器 **`Pick_AnimStateMotion3D ("Motion (glTF Clip)")`**，列出该实体 `model_guid` 内嵌全部 Clip（如 `"Rest"`、`"Bend90"`）及 `"None (Bind Pose)"`；
  2. 选中状态转移连线时，`Slider_AnimTransDur ("Blend (s)")` 控制源 Clip 与目标 Clip 间的关节局部 `Translation / Rotation (Quat Slerp/Norm) / Scale` 混合时长；
  3. 侧栏底部常驻绿色守护提示 `✓ Skinned Mode: Demo transform bob/spin suppressed`，明确告知 `AnimatorController::advance` 不会篡改蒙皮实体的根 `LocalTransform`。

---

## 4. 失效绑定与导入诊断、双端行为分界及恢复步骤

所有诊断按 `(entity_stable_id, model_guid, fault_code)` 严格去重（同一连续故障仅输出 1 条 `Console` 记录），**严格区分 Editor 静态安全回退与独立 `me-player` 启动预检拒绝**：

| 异常类别与故障码 | 触发条件 | MEngine Editor 表现（安全静态回退） | 独立 `me-player` 表现（启动预检） | 标准恢复步骤 |
| --- | --- | --- | --- | --- |
| **1. 骨骼与权重致命无效**<br/>`InvalidWeights` / `JointIndexOutOfRange` / `ZeroWeightSum` / `UnnormalizedWeights` / `InvalidSkeleton` | 权重含 `NaN/Inf`/负值、非零权重关节下标 `>= joint_count`、4 槽总和 $\le 10^{-4}$、$|S - 1.0| > 10^{-2}$（如 `InvalidWeightsBar.glb` 肘部和 `1.6`）、骨架有环、关节数 `> 256` 或 IBM 非有限 | 1) `Console` 记 `1` 条去重 `ERR`（含资产路径、错误码与首个违规顶点/关节号）；<br/>2) `Model Importer (Rig)` 与实体 `Fold_SkinnedMesh3D` 顶部展示红底横幅：`✖ <FaultCode> — Fallback: rendering static bind-pose mesh (skin_info = [0, 0])`；<br/>3) **视口仅绑定 Slot 0（48B）渲染未变形静态水平网格**，绝不崩溃或越界读 StorageBuffer。 | 若场景中任一激活实体的启用态 `SkinnedMesh3D` 命中此类无效数据（如运行 `InvalidWeights.mscene.ron`），**启动预检立即输出结构化错误日志并以非零退出码退出，不进入渲染帧、不生成 PNG**。 | 在 DCC 工具或生成脚本修正骨骼权重至 $\sum w = 1.0$（且关节数 `<= 256`），覆盖原 `.glb` 后在 `Model Importer` 点击 `[↻ Reimport]`（或拖入合法 `.glb` 替换 `Slot_Skin3dModel`），当帧自动恢复 GPU 蒙皮。 |
| **2. 模型文件缺失**<br/>`ModelMissing` | `model_guid` 与 `model_path` 均无法定位到工程内有效 `.glb/.gltf` | **原样保留**已存 `model_guid`、`model_path` 与全部播放参数；`Fold_SkinnedMesh3D` 标红 `✖ Missing Model (<path>)`，跳过网格绘制。 | 激活实体启用时启动预检报错并返回**非零退出码**。 | 恢复磁盘上的模型与配对 `.meta`，或点击横幅内 **`[Rebind Model…]`**（`Btn_Skin3dRebind`）重新指定合法 `.glb`（支持 `Ctrl+Z`）。 |
| **3. 动画 Clip 名称缺失**<br/>`ClipMissing` | 模型重新导出后删改了原 `clip_name`（且非空） | `Pick_Skin3dClip` 描琥珀色边显示 `⚠ Missing Clip '<name>' (Bind Pose)`，`Console` 记 1 条 `WARN`；实例采样 `rest_pose`（单位蒙皮矩阵）。 | 输出 1 条去重 `WARN` 并保持绑定姿态继续运行（不崩溃）。 | 点击 `Pick_Skin3dClip` 从下拉列表改选当前模型内存在的合法 Clip。 |
| **4. 调色板超限或组件缺失**<br/>`PaletteOverflow` / `MissingSkinPalette` | 单帧总关节矩阵超 `65536` 上限，或运行期移除了 `SkinMatrices` | 提取器将超出实例 `skin_info` 置为 `[0, 0, 0, 0]` 回退绑定姿态，记 1 条去重 `WARN`。 | 同左（安全钳制 `skin_info = [0, 0, 0, 0]` 阻断 GPU 越界）。 | 停用无需蒙皮的远景实例或重新启用 `SkinnedMesh3D`。 |
| **5. 导入降级软提示**<br/>`ExtraInfluencesTruncated` / `CubicSplineDowngraded` | 含 `JOINTS_1`（第 5–8 根骨骼）或 `CUBICSPLINE` 动画通道 | 导入器自动取前 4 根重归一化 / 取关键帧中心值转 `Linear`，在 `Model Importer` 显示浅黄提示条，GPU 蒙皮正常启用。 | 正常加载并运行 GPU 蒙皮。 | 如需精确曲线可在导出端烘焙为固定帧率 `LINEAR` 关键帧后 `[↻ Reimport]`。 |

---

## 5. 保存重开、Play/Stop 恢复与窄栏（`200px`）自适应规则

### 5.1 场景持久化、切换清理与 Play / Pause / Step / Stop 生命周期

1. **按 `AssetGuid` 保存重开与共享网格去重重建**：
   - `Ctrl+S` 保存场景时，将每个蒙皮实体的 `SerializedSkinnedMesh3D { model_guid, model_path, skin_index, clip_name, playing, looping, speed, initial_time }` 写入新版本 `EntityRecord`（保留原场景 `.meta` 字节不变，且向后兼容读取无该字段的历史场景）。
   - 切换或重开场景时：`SceneRenderer::clear_custom_assets()` 先重置 `skin_vertex_buffer` 游标与 `skin_mesh_allocs` 映射防止显存泄漏；加载器按 `model_guid` 优先查找 `.glb`，**同一模型在多实例间仅烘焙上传 1 次 GPU 网格**，为 `Arm_Rest` 与 `Arm_Bent` 绑定同一个新 `mesh_id`、独立克隆各自 `SkinMatrices` 与 `AnimatorStateMachine`，并按各自 `initial_time` 完成首帧姿态采样。
2. **`Play -> Pause -> Step -> Stop` 原子恢复**：
   - **进入 `Play`（`Ctrl+P`）**：将全部实体的 `SkinnedMesh3D`、`AnimatorStateMachine`、`AnimatorController` 作者配置与场景变换存入 `edit_snapshot`；Play 期按 60 Hz 固定步推进动画并在每帧上传多实例 `skin_matrices_buf`（`Play` 期禁止 `Ctrl+S` 覆写磁盘场景）。
   - **`Pause` 与 `Step`**：`Pause` 冻结动画时钟与骨骼矩阵调色板（主画面与阴影静止零漂移）；`Step` 每次推进 `1` 个固定步（如从 `F29` 跨入 `F30` 精确到达 `+90.0°`）。
   - **点击 `Stop`**：销毁运行态播放进度与混合权重，从 `edit_snapshot` 完整恢复双实例的作者 `clip_name / initial_time / speed / playing`（重新采样回编辑态初始姿态，如 `t = 0.00s` 水平态）、恢复选中实体、完整场景 `TransactionLog` 撤销栈与 Play 前的 `scene_dirty` 状态。

### 5.2 窄窗（`1024×720` / `880×640`）与 `200px` 极窄栏布局规则

| 逻辑宽度断点 | `Model Importer`（`.glb` 检视） | 实体 `Fold_SkinnedMesh3D` 与错误提示 | `Animator` 面板（`Ctrl+9`） |
| --- | --- | --- | --- |
| **宽屏态**（`1600×900`，`Inspector >= 300px`） | 四页签完整显示 `Model \| Rig (2) \| Animation (2) \| Materials`；`[Instantiate in Scene]` 与 `[Show in Explorer]` 同行并排。 | 标准双栏（`LABEL_W = 96px`）；`Model Asset` 同行容纳 `[拾取框] [Locate] [Import]`；遥测卡两行完整展示。 | 固定显示左侧 `228px` 参数/状态栏 + 右侧状态图画布。 |
| **紧凑态**（`1024×720`，`240px <= Inspector < 300px`） | 页签省略括号计数为 `Model \| Rig \| Anim \| Materials`；`Locate / Import` 缩为紧凑图标/短钮。 | `< 260px` 时字段标签自动移至控件正上方全宽排布，`[Locate]` 与 `[Import]` 移入独立动作行。 | 面板宽 `>= 520px` 保持双栏，`< 520px` 自动收起固定侧栏。 |
| **极窄态**（`880×640`，或 **`200px <= Inspector < 240px`**） | 1) 四页签缩为等宽短签 **`Mdl \| Rig \| Anim \| Mat`**（每钮宽 `>= 42px` 零截断）；<br/>2) `[📥 Instantiate in Scene]` 与 `[📂 Show in Explorer]` 改为上下两行全宽按钮；<br/>3) 底部 `PreviewHeaderBar` 隐藏 `"PREVIEW"` 静态文字，仅保留折叠箭头 + `[Mesh\|Mat]` + `[Lit\|Wire]`。 | 1) 全部字段上下叠放，输入框与滑条占满 `iw - 20px`；<br/>2) `Skin3dInstanceTelemetry` 拆为 3 行单列短句（`Mesh #6` / `Joints: 2` / `Slice: [3..5)`）；<br/>3) **`UnnormalizedWeights`、`ModelMissing`、`ClipMissing` 诊断横幅按可用宽逐词自动折行**，完整展示原因码、违规顶点号与全宽 `[↻ Reimport]` / `[Rebind]` 按钮，绝不用省略号吞掉关键报错，`InspectorBody` 滚轮可达底部；悬停被省略路径时在底部 `StatusBar` 输出完整相对路径与 GUID。 | Animator 面板宽度低于 513 px 时，`Params / State` 打开属性并可编辑 `Pick_AnimStateMotion3D`，`Graph` 返回画布。513–519 px 可切换为并排，520 px 起常显并排，画布至少 312 px。按 `Shift+Space` 可一键全屏展开 `Animator` 或 `Inspector`。 |

---

## 6. 双端无窗口复现流程与逐项走查检查表

### 6.1 复现命令与离屏 UI 证据清单

在同一固定 Release 候选上执行 [gpu-skinning-3d.md §5.3](gpu-skinning-3d.md#53-双端验收项目与复现命令) 的复现脚本（产物统一写入 `tmp/docs-artifacts/testing-batches/gpu-skinning-3d/`，二阶段独立视觉走查写入 `tmp/docs-artifacts/task_61f8819c/`，严禁写入 `docs/`）。`--verify-gpu-skinning-3d <out>` 除完成双实例顶点/阴影坐标与 7 探测点断言外，同步驱动正式 `UiTree` 导出以下 5 张离屏界面快照：

1. `ui-01-glb-importer-anim-preview-1600x900.png`：`Project` 选中 `TwoJointBar.glb` 激活 `Animation` 页签并在底部 `Preview3D` 抽屉预览 `"Bend90"` `0.50s` 弯折态。
2. `ui-02-multi-instance-f30-and-telemetry-1600x900.png`：`MultiInstance.mscene.ron` 在 Play `F30` 下同屏展示 `Arm_Rest (0° 红)` 与 `Arm_Bent (+90° 青)` 主画面、同步弯折的地面阴影，以及右侧 `Fold_SkinnedMesh3D` 的 `Shared Mesh` + `Palette Slice [3..5)` 遥测卡。
3. `ui-03-animator-clip-binding-1280x720.png`：`Animator` 面板选中 `ActiveBend` 状态展示 `Pick_AnimStateMotion3D ("Bend90")` 与防位移污染提示。
4. `ui-04-invalid-weights-static-fallback-1024x720.png`：Editor 打开 `InvalidWeights.mscene.ron` 展示 `Fold_SkinnedMesh3D` 红色 `UnnormalizedWeights` 回退横幅与视口静态水平绑定网格。
5. `ui-05-narrow-880x640-200px-inspector.png`：`880×640` 窗口且 `Inspector` 宽 `200px`，展示紧凑 `Mdl|Rig|Anim|Mat` 页签或折行 `Fold_SkinnedMesh3D` 错误卡零重叠、零横向截断。

### 6.2 实现后界面审核逐项检查表（`GS-01`–`GS-12`）

| 编号 | 走查维度 | 具体核验判据（UI 布局 + 共享网格/调色板 + 渲染真值） |
| --- | --- | --- |
| **GS-01** | **`Model Importer` 四页签与预览** | 选中 `TwoJointBar.glb` 时 `Model / Rig / Animation / Materials` 四页签均可切换；`Rig` 正确显示 `2 Joints` 拓扑序，`Animation` 点击 `"Bend90"` 并拖动 `Slider_GlbPrevTime` 可在底部 `Preview3D`（含 `Lit` 与 `Wire`）实时预览 `90°` 弯折。 |
| **GS-02** | **实例化、复制与单步 Undo** | 点击 `Instantiate in Scene` 或拖入 `.glb` 自动创建含 `MeshRenderer + SkinnedMesh3D + Skeleton + SkinMatrices + AnimatorStateMachine` 的实体；挂载、改 Clip、拖 `Initial Time`、复制第二实例均支持 `Ctrl+Z / Ctrl+Y` 精确往返。 |
| **GS-03** | **双实例共享网格与独立调色板** | `Arm_Rest` 与 `Arm_Bent` 的 `MeshRenderer.mesh_id` 完全相等（仅 1 份 GPU 几何上传），而 `Skin3dInstanceTelemetry` 与提取日志确认两者 `skin_offset` 互不重叠（如 `1` 与 `3`）；`F30` 下 6 个代表顶点坐标与真值误差 `<= 1e-3`。 |
| **GS-04** | **主画面、深度、线框与阴影同步** | `640×360` `F0` 与 `F30` 画面 7 个探测点全部通过：`A_body_red` 保持红、`B_bent_cyan` 变青、`B_rest_void` 抬空、**`B_shadow_bent (402,185)` 变暗影且 `B_shadow_void (443,205)` 恢复受光无幽灵残影**；切 `Shaded Wireframe` 线框与实心完全贴合。 |
| **GS-05** | **`Animator` 状态绑定与防漂移** | `Animator` 侧栏 `Pick_AnimStateMotion3D` 可选取模型内嵌 Clip 并支持状态切换 Cross-Fade；蒙皮实体的根 `LocalTransform` 不被旧演示 `bob_amp/spin_deg` 篡改。 |
| **GS-06** | **启用开关即时回退** | 取消勾选 `Chk_Skin3dEnabled` 时，`skin_info` 变为 `[0,0,0,0]`，实例当帧平滑回退为单位绑定姿态且阴影同步变回水平，重新勾选即刻恢复动画姿态。 |
| **GS-07** | **无效骨骼/权重双端分界** | 加载 `InvalidWeights.mscene.ron`（肘部权重和 `1.6`）：**Editor** 输出 1 条去重 `ERR`、显示红色回退横幅并安全渲染 Slot 0 静态水平网格；**独立 `me-player`** 启动预检报错并以**非零退出码**退出，零 PNG 产出。 |
| **GS-08** | **缺失模型与缺失 Clip 恢复** | 移走 `.glb` 时保留已存 `model_guid` 与播放字段不丢失，重绑后恢复；Clip 名不存在时下拉标黄保持绑定姿态，改选有效 Clip 后立即恢复播放。 |
| **GS-09** | **保存重开与切场显存清理** | 保存双实例场景后切换到静态场景（触发 `clear_custom_assets` 清理蒙皮流游标）再重新打开：`.meta` 字节不变，按 `model_guid` 自动去重重建 1 份共享网格并恢复两实例各自 Clip 与 `initial_time` 姿态。 |
| **GS-10** | **`Play / Pause / Step / Stop` 恢复** | `Play` 按固定步推进双实例、`Pause` 冻结姿态与阴影、`Step` 精确单步推进、`Play` 期拦截 `Ctrl+S`；点击 `Stop` 后 100% 恢复作者初始姿态、选中实体、场景 Undo 栈与 `scene_dirty`。 |
| **GS-11** | **`880×640` 与 `200px` 极窄栏** | 在 `1024×720`、`880×640` 及 `200px` 宽 `Inspector` 下，Importer 页签缩为 `Mdl\|Rig\|Anim\|Mat`、字段标签上移、遥测卡拆行、错误原因按词多行折行（零省略号吞错），所有交互钮 `width >= 20px` 且滚轮完整可达。 |
| **GS-12** | **旧静态 3D 场景零回归** | 地面 `Plane`、内置几何体及 Sun Temple / Bistro 等静态 glTF 场景仅绑定 Slot 0（48B），显存占用、材质检视与渲染输出零退化。 |
