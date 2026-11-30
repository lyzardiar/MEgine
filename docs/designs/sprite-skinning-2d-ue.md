# 2D Sprite 骨架绑定、姿态预览与骨骼轨道界面 UE 规格

- **任务编号**：`task_5fd81746`
- **所属分期**：[unity-capability-roadmap.md](unity-capability-roadmap.md) Phase 2E（2D Sprite 骨骼蒙皮与动画闭环）
- **上游系统规格**：[sprite-skinning-2d.md](sprite-skinning-2d.md)（`task_6203e37a`，提交 `03a518b`） · [sprite-canvas-animation.md](sprite-canvas-animation.md) · [sprite-atlas-pixel-perfect.md](sprite-atlas-pixel-perfect.md)
- **关联界面基线**：[sprite-canvas-animation-ue.md](sprite-canvas-animation-ue.md) · [sprite-atlas-pixel-perfect-ue.md](sprite-atlas-pixel-perfect-ue.md) · [unity-editor-alignment.md](unity-editor-alignment.md)
- **架构合规基线**：`scripts/check-arch.py`（`me-base / me-asset / me-gpu` 零 ECS，`me-scene` 零 `serde_json`，单文件 `<= 600` 行）
- **本地交互示意图（存放于 `tmp/`，不入库）**：
  - `SpriteRig2D` 检视表单、权重门禁与实体绑定：`tmp/docs-artifacts/sprite-skinning-2d-ue/01-rig-inspector-and-entity-binding.svg`
  - `Scene 2D` 骨骼线框预览（`F0/F15/F30`）与 `Timeline 2D` 骨骼轨：`tmp/docs-artifacts/sprite-skinning-2d-ue/02-scene-bones-and-timeline-tracks.svg`
  - 故障双端分界、三域撤销/`Stop` 恢复与窄窗布局：`tmp/docs-artifacts/sprite-skinning-2d-ue/03-fault-boundaries-stop-and-narrow.svg`

---

## 1. 设计目标、工作流复用与模块拆分边界

### 1.1 核心交互原则与首版范围

1. **零新建重型窗口，无缝复用四大现有工作区**：
   - 首版直接复用 `Project`、`Inspector`、`Scene 2D` 与 `Timeline 2D (Ctrl+6)` / `Animator 2D (Ctrl+9)` 完成骨架资产检视、实体绑定、视口骨骼线框预览与关键帧制作；
   - 按 [sprite-skinning-2d.md §5.3](sprite-skinning-2d.md#53-明确留给后续迭代的范围) 边界，独立画布权重笔刷、自动轮廓 Delaunay 剖分与 2D IK 留归后续专项，首版通过**结构化表单 + 一键权重归一化/校验 + Scene 2D 实时线框反馈**实现高确定性创作闭环。
2. **稳定 `joint_id` 驱动，彻底杜绝按名或下标误绑**：
   - 所有网格影响槽与 `BonePose2D(joint_id)` 动画轨道均以单调递增且永不回收的非零 `joint_id: u32` 为唯一关联键；关节 `name` 仅作 UI 标签展示，改名不丢权重、不丢轨道；遇到未知 `joint_id` 时严格逐轨跳过，严禁猜测回退。
3. **编辑辅助线与游戏渲染目标物理隔离**：
   - 骨骼连线、关节圆环、末端朝向杆与网格三角线框**仅在 `Scene` 视口（`view_id: 0`）的 UI Overlay 层绘制**，绝不写入 `game_view`（`view_id: 2`）渲染纹理，确保 Editor `Game` 视口与独立 `me-player` 输出 RGBA 像素完全一致。

### 1.2 源码模块划分（严守单文件 `<= 600` 行）

| 模块路径 | 行数预算 | 核心职责与挂接点 |
| --- | --- | --- |
| `crates/me-editor/src/inspector_skin2d.rs` | `<= 420` 行 | 构建 `Project` 选中 `*.spriterig.ron` 时的 `AssetInsp_SpriteRig2D` 表单（源切片、关节拓扑表、分页顶点权重表、归一化与保存拦截），以及场景实体的 `Fold_SpriteSkin2D` 组件检视与异常修复卡。 |
| `crates/me-editor/src/scene_skin2d_overlay.rs` | `<= 340` 行 | 在 `Scene 2D` 构建骨骼棒、关节圆环手柄、末端朝向虚线与可选变形网格线框，支持点击关节联动选中 `Timeline 2D` 骨骼轨及 `Auto-Key` 旋转预览。 |
| `crates/me-editor/src/timeline_2d_bones.rs` | `<= 360` 行 | 为 `timeline_2d_panel.rs` / `timeline_2d_actions.rs` 扩展 `BonePose2D(joint_id)` 轨道菜单、复合菱形键、展开子通道、最短弧曲线、底栏键属性框及 `UnknownJointTrack` 重绑入口。 |
| `crates/me-editor/src/headless_skinning_2d.rs` | `<= 450` 行 | 承载 `--nographics --verify-sprite-skinning-2d <out>` 全套编辑器端事务、静态回退、保存重开、Play/Stop 恢复与多分辨率离屏 UI 抓图。 |

### 1.3 自绘 UI 两项强制防坑约束

1. **装饰子节点 `"::"` 命中冒泡**：所有按钮、折叠头、关节圆环手柄（`scene_view::bone_joint_<id>` 除外需命中的父钮内部子项）、轨道头与关键帧菱形内部的文本／色块名称**必须包含 `"::"`**（如 `"Btn_RigNormalizeWeights::lbl"`、`"Tl2dBoneKey_0_2_30::ic"`），确保 `resolve_hit` 准确命中可交互父节点。
2. **细线与辅助框强制 `corner_radius: 0.0`**：`Scene 2D` 骨骼线段、网格三角形边、`Timeline 2D` 整数刻度线与播放头竖线在 `UiStyle` 中**必须显式设置 `corner_radius: 0.0`**，防止圆角 SDF 丢弃 `1px..2px` 细图元。

---

## 2. `SpriteRig2D` 资产检视、权重门禁与实体 `SpriteSkin2D` 绑定

### 2.1 创建入口与资产检视器（`AssetInsp_SpriteRig2D`）

1. **创建与侧车配对**：
   - 入口：顶栏 `Assets > Create > 2D > Sprite Rig 2D` 或 `Project` 右键菜单 `Create > 2D > Sprite Rig 2D`（`ProjCreate_SpriteRig2D`）。
   - 行为：在当前目录生成默认双关节资产 `NewSpriteRig2D.spriterig.ron`（`schema_version: 1, next_joint_id: 3`，含 `#1 Root`、`#2 Forearm` 与 6 顶点 4 三角形归一网格）及配对 `.spriterig.ron.meta`（`ImporterKind::SpriteRig2D`），自动进入 `F2` 重命名。
2. **`Project` 单击选中 `*.spriterig.ron` 的三段式表单**：

| 分区与折叠头 ID | 核心控件 ID | 显示规则、校验门禁与交互行为 |
| --- | --- | --- |
| **顶栏动作排**<br/>`RigAssetToolbar` | `Btn_RigValidate`<br/>`Btn_RigNormalizeWeights`<br/>`Btn_RigSave` | 显示文件名与未保存脏标 `Rig *`。<br/>· 点击 `Validate Rig` 执行全量结构、逆绑定矩阵与权重检查并在下方展开结果；<br/>· 点击 `Normalize Weights` 对所有总和 $S > 10^{-4}$ 的顶点执行 $w'_k = w_k / S$，并将 `weight == 0` 槽的 `joint_id` 规整为 `0`（记 1 笔 `RigUndoStack`）；<br/>· **保存阻断门禁**：当草稿存在任一致命错误（空名/重名关节、拓扑逆序/环、$|\det(M_{2\times 2})| < 10^{-8}$ 奇异绑定缩放、非有限/负权重、重复或未知 `joint_id`、$|S - 1.0| > 10^{-2}$）时，`Btn_RigSave` 与 `Ctrl+S` **强制拦截不写盘**，高亮定位首个非法行。 |
| **1. 参考源与网格基准**<br/>`Fold_RigSource` | `Slot_RigSourceSprite`<br/>`Btn_RigResetQuadMesh` | 拾取参考源 Sprite 纹理与稳定 `slice_id`（如 `TwoJointArm.png / Arm (#5)`），只读展示 `Reference Size: W × H px` 与世界尺寸 `W/PPU × H/PPU u`。`Reset Quad...` 支持按 `cols × rows` 重新生成规则矩形网格草稿（可 `Ctrl+Z` 撤销）。 |
| **2. 骨架关节拓扑表**<br/>`Fold_RigJoints` | `Btn_RigAddJoint`<br/>`Input_RigJointName_<id>`<br/>`Pick_RigJointParent_<id>`<br/>`Input_RigBindPosX/Y_<id>`<br/>`Input_RigBindRot_<id>`<br/>`Input_RigBindScaleX/Y_<id>`<br/>`Btn_RigDelJoint_<id>` | · 顶栏展示 `Joints: N / 64 · next_joint_id: M`；点击 `+ Add Joint` 分配 `id = M` 并将 `next_joint_id` 递增为 `M + 1`（删除关节**绝不回退** `next_joint_id`）。<br/>· **防环父节点下拉**：`Pick_RigJointParent_<id>` 仅列出数组索引严格小于当前行的前置关节及 `None (Root)`，从 UI 源头保证严格拓扑序。<br/>· **防悬空删除保护**：若某关节仍被子关节作 `parent_id` 或被任一顶点的非零权重槽引用，点击删除时弹出内联提示列出引用数，要求先重绑或清零后再删。 |
| **3. 带权网格顶点表**<br/>`Fold_RigMesh` | `Btn_RigMeshPrevPage` / `Next`<br/>`Input_VtxPosX/Y_<v>`<br/>`Pick_VtxJoint_<v>_<0..3>`<br/>`Input_VtxWeight_<v>_<0..3>` | · 按每页 `32` 个顶点分页展示（避免最高 `4096` 顶点一次性撑爆 DOM 树），顶栏可勾选 `[Show Invalid Only]` 快速过滤异常顶点。<br/>· 每顶点行尾常驻权重和胶囊：$|S - 1.0| \le 10^{-4}$ 显示绿标 `✓ Σ 1.000`；$10^{-4} < |S - 1.0| \le 10^{-2}$ 显示蓝标 `Σ 0.996 (auto-norm)`；超出门禁或含重复关节显示红标 `✖ Σ 1.600 Invalid`。 |

### 2.2 场景实体挂载与 `Fold_SpriteSkin2D` 检视器

1. **三种挂载路径（均记入场景 `TransactionLog` 单步事务）**：
   - 顶栏 `Component > Rendering 2D > Sprite Skin 2D` 或 Inspector 底部 `+ Add Component > Rendering 2D > Sprite Skin 2D`（`AddComp_SpriteSkin2D`）；
   - 从 `Project` 面板拖拽 `*.spriterig.ron` 落于 `Hierarchy` 目标实体行或 `Inspector` 空白区（若实体尚未挂 `SpriteSkin2D` 则自动创建并填入 `(Some(guid), rel_path)`；若已挂则替换 `rig_guid`）。
2. **`Fold_SpriteSkin2D` 字段与就地状态摘要**：
   - `Chk_Skin2dEnabled`（`Enabled`，默认 `true`）：取消勾选时停用 LBS 变形，实体回退按同实体普通 `SpriteRenderer` 绘制。
   - `Slot_Skin2dRig`（`Rig Asset`）：展示绑定资产名（如 `🦴 TwoJointArm.spriterig`），右侧配 `Btn_Skin2dLocateRig ("Locate")` 与 `Btn_Skin2dInspectRig ("Edit")`（在 `Project` 选中该资产打开 Rig 表单）。
   - **就地统计与 Scene 叠加开关**：有效绑定时显示绿字摘要 `✓ Ready · <J> Joints · <V> Vertices · <T> Triangles` 及排序继承说明 `Inherits SpriteRenderer (<Layer>, Order <N>)`；下方提供纯视图辅助开关 `Chk_Skin2dShowBones ("[✓] Show Bones")` 与 `Chk_Skin2dShowWire ("[ ] Mesh Wire")`（仅存 `EditorState` 视图偏好，不标脏场景）。

---

## 3. `Scene 2D` 骨骼线框预览与 `Timeline 2D` 骨骼轨道编辑

### 3.1 `Scene 2D` 骨架线框、三角网格与姿态预览交互

```text
[Scene 2D 视口 (view_id: 0 · 含编辑辅助 Overlay)]          [Game 视口 (view_id: 2 · 纯净运行画面)]
+----------------------------------------------------+    +----------------------------------------+
| 🎞 TIMELINE 2D PREVIEW · Tick 15 / 60 (45.0°)       |    |                                        |
|                     / ╱  v2 (1.35, 1.06)           |    |               /████/  青色前臂 (0,255,255)|
|    v0 (0, +0.5)   / ╱  🦴 #2 Forearm (45° 橙色高亮) |    |     █████████/████/                    |
|     +-----------+◉╱ v1 (0.82, 0.43 · 50/50 肘部)   |    |   ███ 红色上臂 ████   ■ 前层蓝块 (+1)  |
|     | ○ #1 Root  \  v5 (2.06, 0.35)                |    |   ██ 后层绿块 (-1)                     |
|     +-----------+--                                |    |                                        |
|    v3 (0, -0.5)   v4 (1.18, -0.43)                 |    | * 零骨骼线框污染 · 与 Player 逐像素一致  |
+----------------------------------------------------+    +----------------------------------------+
```

1. **骨骼与网格辅助线视觉规范（`scene_skin2d_overlay.rs`）**：
   - **显示条件**：当前选中实体（或选中 `AnimationPlayer2D` 所驱动的目标槽实体）挂载已启用的有效 `SpriteSkin2D`，且视口 `Gizmos` 与 `Show Bones` 开启。
   - **骨骼连线与朝向杆**：对每个子关节，从父关节模型原点连向子关节模型原点绘制 `1.8px` 青色实线 `pk::IC_CANVAS (#38BDF8)`；对无子节点的末端关节（如 `TwoJointArm` 的 `#2 Forearm`），沿其当前世界旋转后的局部 `+X` 轴绘制长度 `0.35 u`（或自适应参考宽 `25%`）的虚线朝向杆，使单关节／末端关节旋转角一目了然。
   - **关节圆环手柄（`scene_view::bone_joint_<id>`）**：在每个关节世界坐标处绘制 `8×8px` 圆环：常态白底青边；鼠标悬停放大至 `10×10px` 并浮现 `#<id> <Name>`；当该关节在 `Timeline 2D` 中被选中时，圆环与所属骨棒切换为高亮橙色 `pk::RECT_OUTLINE (#FF8E26)` 并常驻角度微章 `#2 Forearm (45.0°)`。
   - **变形网格线框（勾选 `Mesh Wire` 时）**：按当前姿态 LBS 求解后的 `ProjectedTriangle` 顶点坐标，以半透明青线 `[0.22, 0.74, 0.97, 0.45]` 绘制全部三角形边（直观展示 `v1 / v4` 肘部 50/50 双骨混合平滑过渡）。
2. **姿态预览与 `Auto-Key` 联动**：
   - **未开预览（常态 Edit）**：展示骨架 `bind_pose` 静态网格与线框（如 `TwoJointArm` 水平 `0°`）。
   - **开启 `PreviewSession2D` 或拖拽标尺 Scrub**：实时采样当前 `preview_tick` 的 `BonePose2D` 姿态（未建轨关节保持 `bind_pose`），同步刷新 `Scene 2D` 与 `Game` 视口的蒙皮三角形及 `Scene 2D` 骨骼线框；**全程不修改作者组件值、不置 `scene_dirty = true`、不写场景 Undo 栈**。
   - **视口点选与录制**：在 `Scene 2D` 单击 `scene_view::bone_joint_<id>` 自动在 `Timeline 2D` 高亮对应 `BonePose2D(joint_id)` 轨道（未建轨时状态栏提示可按 `K` 建轨）；当 `[● Auto-Key]` 开启时，拖拽选中关节的旋转手柄（按住 `Shift` 按 `15°` 吸附）即时写入当前整数 `tick` 的 `BonePoseKey2D`（松手合成 1 笔 `ClipUndoStack` 事务）。

### 3.2 `Timeline 2D` 骨骼轨道（`BonePose2D(joint_id)`）编辑规范

直接扩展 [sprite-canvas-animation-ue.md §2](sprite-canvas-animation-ue.md#2-实体槽位绑定轨道创建sprite-子图选取与关键帧编辑) 的 2D 整数刻度时间轴：

1. **轨道创建入口（`Btn_Tl2dAddTrack` 扩展）**：
   - 当槽位 `Slot S` 绑定的实体挂载了有效 `SpriteSkin2D` 时，`[+ Track ▾]` 菜单在该槽下展示子菜单 **`🦴 Bone Pose 2D ▸`**：
     - 首项为批量快捷动作 **`⚡ Add All Rig Joints`**（`Tl2dAddBone_All_<slot>`，一键为该骨架全部未建轨关节添加含 `tick 0 = bind_pose` 的轨道，记 1 笔 Clip Undo）；
     - 分隔线下按拓扑序列出 `🦴 #<id> <JointName>`（`Tl2dAddBone_<slot>_<id>`，已存在 `(slot, BonePose2D(id))` 的项置灰标注 `✓ Added`）。
2. **轨道行、子通道展开与最短弧插值**：
   - **主轨道行（`Tl2dTrack_Bone_<slot>_<id>`）**：左侧轨道头显示展开箭头 `▸/▾` + `🦴 #<id> <JointName>`（动态反查当前 Rig 中的最新关节名）+ 插值切换胶囊 `[Linear | Smooth | Stepped]`；右侧刻度泳道在每个 `BonePoseKey2D.tick` 处渲染菱形键 `Tl2dBoneKey_<slot>_<id>_<tick>`。
   - **三组展开子通道**：展开 `▾` 后依次展示 `Translation (X, Y)`、`Rotation Z (deg · Shortest Arc)`、`Scale (X, Y)` 当前刻度采样值；切换顶栏至 **`Curves`** 模式时，以红/绿/蓝折线或平滑曲线绘制各分量，其中旋转曲线严格按**最短弧公式** $\Delta = ((r_1 - r_0 + 180) \bmod_{\text{euclid}} 360) - 180$ 绘制连续轨迹（跨越 $\pm 180^\circ$ 不发生垂直跳变）。
3. **关键帧编辑与底栏精确输入（`Timeline2dFoot`）**：
   - 选中任一 `BonePoseKey2D` 菱形键（或在当前 `preview_tick` 按 `K` / 点 `[+ Key]` 插键）后，底栏展示：
     `Tick [ 30 ]` · `Pos [ X 1.00 ] [ Y 0.00 ]` · `Rot [ 90.0° ]` · `Scale [ X 1.00 ] [ Y 1.00 ]` + **`[↺ Reset to Bind Pose]`**（`Btn_Tl2dBoneResetBind`）。
   - **整数 Tick 独立保存（零 `0.03 s` 合并）**：水平拖拽菱形键吸附整数 `tick`；`tick 14` 与 `tick 15` 独立共存；拖至已有键刻度时显示 `Replace @ Tick T` 并在释放时合为 1 笔 `ClipUndoStack` 事务。

---

## 4. 无效骨骼/权重、未知轨道双端分界与渲染兼容反馈

严格对齐上游规格第 4 节与统筹验收要求，所有连续故障按 `(entity_stable_id, asset_guid, fault_code, joint_id)` 去重记录单条日志，界面与双端运行行为如下：

| 故障码 / 兼容场景 | 触发条件 | MEngine Editor 界面与回退行为 | 独立 `me-player` 启动与运行行为 | 一键修复操作（支持 Undo） |
| --- | --- | --- | --- | --- |
| **`RigMissing`** / **`RigInvalid`** / **`InvalidWeights`** / **`SingularBindPose`** | `rig_guid` 丢失、RON 损坏、父子成环、绑定缩放近零，或顶点权重含负数/NaN/未知或重复关节/$|S - 1.0| > 10^{-2}$（如 `InvalidWeights.mscene.ron` 总和 `1.6`） | 1) 保存 Rig 草稿时直接阻断；<br/>2) 场景加载到损坏 Rig 时，`Console` 记 `1` 条去重 `ERR`（指明顶点下标或关节 ID），`Fold_SpriteSkin2D` 展开红底横幅 `✖ InvalidWeights — Fallback: static SpriteRenderer`；<br/>3) **视口安全回退为同实体普通静态未变形 `SpriteRenderer` 矩形绘制**（如 `TwoJointArm` 保持水平态，`P_rest_tip` 青、`P_bent_tip` 黑，绝不白块或崩溃）。 | 当 `SpriteSkin2D.enabled == true` 时，**启动预检立即打印结构化错误并以非零退出码终止，禁止静默回退生成伪截图**；若 `enabled == false` 则按禁用组件正常跳过。 | 点击横幅内 **`[↗ Inspect & Normalize Rig]`** 跳转至该 Rig 检视表单执行 `[⚖ Normalize Weights]` 并保存，保存后视口当帧自动恢复 LBS 蒙皮变形。 |
| **`UnknownJointTrack`** | `*.anim2d.ron` 中存在 `BonePose2D(joint_id)` 在目标当前 `SpriteRig2D.joints` 中不存在（如 `BrokenTrack.mscene.ron` 的 `joint_id: 999`） | **逐轨隔离跳过，严禁按名字或下标猜测重绑**：`Console` 记 `1` 条去重 `WARN`；`Timeline 2D` 将该行标为琥珀色 `⚠ Bone #999 (Missing in Rig · Skipped)`；同 Clip 的 `#1 Root` 与 `#2 Forearm` 照常精确求值（`F30` 像素 100% 匹配真值）。 | **与 Editor 严格一致**：逐轨跳过未知 `joint_id: 999` 并输出 `1` 条去重诊断，不中止进程，其余有效骨骼轨正常播放，输出像素与无坏轨场景逐像素一致。 | 在该异常轨道头点击 **`[Rebind Joint ID ▾]`**（`Btn_Tl2dRebindJoint`，显式选择当前 Rig 内合法 `#id` 迁移关键帧）或 **`[Remove Track]`**（均记 1 笔 Clip Undo）。 |
| **`SpriteRendererMissing`** | 实体挂载了 `SpriteSkin2D` 但缺少同实体 `SpriteRenderer` | `Fold_SpriteSkin2D` 显示琥珀横幅 `⚠ SpriteRenderer required for skinning source & sorting`，跳过绘制。 | 记录去重诊断并安全跳过该实体，不崩溃。 | 点击 **`[+ Add SpriteRenderer]`**（`Btn_Skin2dAddSpriteRenderer`）单笔场景事务补齐组件。 |
| **`DrawModeConflict`** | 同实体 `SpriteRenderer.draw_mode` 为 `Sliced` 或 `Tiled` 且启用 `SpriteSkin2D` | `Fold_SpriteSkin2D` 显示提示 `⚠ Skinned mesh overrides Sliced/Tiled draw mode`；按蒙皮网格绘制并忽略九宫分块。 | 同左（按蒙皮网格绘制并记去重告警）。 | 点击 **`[Switch Draw Mode to Simple]`**（`Btn_Skin2dSetSimpleMode`）一键消除冲突告警。 |
| **图集重烘焙、排序与像素相机兼容** | 图集 `padding_px: 2 -> 8` 重烘焙或缺页回退；与前后层普通 Sprite 交错；开启 `PixelPerfectCamera2D` | `SpriteAssets::resolve` 自动刷新图集页与 `uv_clamp`，三个作者文件（`.spriterig` / `.anim2d` / `.mscene`）**零字节改动**；`OrderedPrimitivePass` 按统一 `SpriteSortKey` 严格保持 `绿(-1) -> 蒙皮(0) -> 蓝(+1)` 遮挡；像素相机下斜边对齐 `k × k` 方块。 | 与 Editor 完全共用同一 `SpriteAssets::resolve`、`OrderedPrimitivePass` 与 `PixelPerfectRenderer`，输出 RGBA 逐像素恒等。 | 无需任何人工重绑操作。 |

---

## 5. 焦点隔离、三域撤销、Play/Stop 恢复与窄窗响应式规则

### 5.1 三域独立撤销栈与焦点防误删守卫

| 编辑域 | 脏标记呈现 | 聚焦面板与 `Ctrl+Z / Ctrl+Y / Ctrl+S` 路由 | 核心原子事务保障 |
| --- | --- | --- | --- |
| **Rig 资产域**（`*.spriterig.ron`） | `AssetInsp_SpriteRig2D` 顶栏显示 `Rig *` | 当 `Project` 选中 `.spriterig.ron` 且聚焦 `Inspector` 时，路由至 `RigUndoStack`；`Ctrl+S` 校验通过后写回 `.spriterig.ron`（保留原 `.meta` GUID）。 | 增删关节（`next_joint_id` 单调不退）、修改 `bind_pose`、修改顶点坐标/权重、`Normalize Weights`、`Reset Quad` 均为独立单步可逆记录。 |
| **Clip 资产域**（`*.anim2d.ron`） | `Timeline` 页签标题显示 `Clip *` | 当 `FocusPanel::Timeline` 激活时，路由至 `ClipUndoStack`；`Ctrl+S` 或 `[💾 Save Clip]` 原子写回 `.anim2d.ron`（保留原 `.meta` GUID）。 | 增删 `BonePose2D` 轨道、插删改键、水平拖键吸附替换、`Reset to Bind Pose`、`Rebind Joint ID` 均为单步事务。 |
| **场景绑定域**（`*.mscene.ron`） | 主窗口标题栏显示 `Scene *` | 聚焦 `Scene` / `Hierarchy` / `Inspector`（检视场景实体）时，路由至场景 `TransactionLog`；`Ctrl+S` 写回 `.mscene.ron`（Play 期禁止覆写）。 | 挂载/移除 `SpriteSkin2D`、开关 `Enabled`、更换 `Rig Asset`；**删除被播放器绑定的蒙皮实体后按 `Ctrl+Z`，一次性恢复实体、`SpriteSkin2D` 及播放器槽位重连**。 |

- **键盘防误删与防穿透铁律**：
  1. 当 `state.focus_panel == FocusPanel::Timeline` 时，按 `Delete` / `Backspace` **仅删除当前选中的 `BonePoseKey2D` 关键帧（或选中的空骨骼轨）**，严禁穿透删除 `Hierarchy` 中的蒙皮实体或播放器实体；
  2. 当任一数值/名称输入框（关节名、`Bind Pose`、4 槽权重、底栏 `Tick / Pos / Rot / Scale`）处于聚焦编辑态时，屏蔽 `Q / W / E / R / T / F / Space` 视口快捷键穿透；按 `Tab / Shift+Tab` 在当前面板可见输入框间顺序流转，按 `Esc` 丢弃未提交草稿。

### 5.2 全局 `Play -> Pause -> Step -> Stop` 六要素恢复规则

1. **进入 `Play`（`Ctrl+P`）**：先提交合法输入草稿，挂起并记录当前 `PreviewSession2D` 状态（例如停在 `Tick 15 / 45°` 的暂停预览），剥离预览覆盖后保存纯净作者 `edit_snapshot`，销毁编辑预览姿态缓存并以固定子步时钟（`1/60 s`）从 `F0`（`Tick 0`）起播。
2. **`Pause` 与 `Step`**：点击 `Pause` 锁定当前骨骼矩阵调色板（多次 UI 重绘零姿态漂移）；点击 `Step` 精确推进 `1` 个固定子步（如 `F14 -> F15` 前臂精确转至 `45.0°`）。
3. **点击 `Stop` 完整还原六要素**：销毁运行态骨骼采样与 LBS 缓存，100% 恢复：① 作者 `bind_pose` 与场景组件值、② Play 前选中实体、③ 完整场景 `TransactionLog` 与 `Rig/Clip` 撤销栈、④ Play 前 `scene_dirty` 布尔值、⑤ 未保存 Clip 草稿状态、⑥ 进入 Play 前挂起的 `Tick 15` 编辑预览姿态。再次点击 `Play` 仍确定性从 `F0` 重新起播。

### 5.3 多窗口分辨率与 `200px` 极窄栏自适应规则

| 断点档位 | `Inspector`（`AssetInsp_SpriteRig2D` & `Fold_SpriteSkin2D`） | `Timeline 2D`（`BonePose2D` 轨道与底栏） |
| --- | --- | --- |
| **宽屏态**（`1600×900`，`Inspector >= 320px`，`Timeline >= 760px`） | 标准双栏行；Rig 顶点 4 槽影响按 `2 × 2` 网格紧凑排布；`Rig Asset` 同行容纳 `[拾取框] [Locate] [Edit]`。 | 单行顶栏；左侧轨道头宽 `260px` 完整显示 `🦴 #2 Forearm [Linear · ShortArc]`；底栏单行容纳 `Tick + Pos + Rot + Scale + [Reset]`。 |
| **紧凑态**（`1024×720`，`240px <= Inspector < 320px`，`640px <= Timeline < 760px`） | `Locate / Edit` 缩为紧凑短钮；Rig 关节 `Bind Pose` 拆为 `Pos` 行、`Rot` 行、`Scale` 行；顶点 4 槽影响按每槽一行纵向排列。 | 左侧轨道头收至 `196px`，插值标签缩为 `[Lin]`；底栏 `[Reset to Bind Pose]` 缩为 `[↺ Bind]`。 |
| **极窄态**（`880×640`，或 **`200px <= Inspector < 240px`**，或 `Timeline < 640px`） | 1) **标签上移全宽控件**：`Rig Asset`、`Source Slice`、关节 `Parent` 等标签移至输入框上方，`[🔍 Locate] [✎ Edit]` 移入下方独立双列动作行；<br/>2) **单轴单槽拆行**：`Pos X / Pos Y`、`Scale X / Scale Y` 及 4 个 `(Joint, Weight)` 槽每项独占一行全宽，负角度与三位小数零截断；<br/>3) **多行折行诊断卡**：`InvalidWeights`、`SpriteRendererMissing`、`DrawModeConflict` 横幅按可用宽逐词折行，全宽修复按钮由 `InspectorBody` 滚轮可达。 | `Timeline` 顶栏自动拆为双行；左侧轨道头收窄至 `144px`（显示 `▸ #2 Forearm`，悬停在状态栏输出完整路径与槽号）；底栏选中键编辑框拆为两行（上行 `Tick + Rot + [↺ Bind]`，下行 `Pos X/Y + Scale X/Y`），所有交互控件实测 `width >= 20px`、零重叠越界。 |

---

## 6. 基于 `TwoJointArm` 真值的复现流程与逐项走查清单

### 6.1 后台无窗口与离屏界面复现命令

实现阶段在同一 Release 候选上通过 [sprite-skinning-2d.md §6.4](sprite-skinning-2d.md#64-验收项目与复现命令) 的复现脚本驱动 `me-cli`、`me-editor --nographics --verify-sprite-skinning-2d <out>` 与 `me-player`，所有截图、日志与哈希记录统一输出至 `tmp/docs-artifacts/testing-batches/sprite-skinning-2d/`（二阶段独立视觉走查输出至 `tmp/docs-artifacts/task_5fd81746/`，严禁写入 `docs/`）。

`--verify-sprite-skinning-2d <out>` 在校验 6 顶点 LBS 数学真值与 6 采样点像素（`F0 / F15 / F30`）的同时，必须驱动正式 `UiTree` 控件交互并导出以下 5 张关键离屏界面快照：
1. `ui-01-rig-inspector-and-block-save-1600x900.png`：展示 `TwoJointArm.spriterig.ron` 检视表单、故意注入 `v[4]` 权重和 `1.6` 时的红标保存拦截态，以及点击 `Btn_RigNormalizeWeights` 归一恢复后的绿标态。
2. `ui-02-scene-bones-and-timeline-f15-1600x900.png`：`2 by 3` 布局下 `Timeline 2D` Scrub 停于 `Tick 15 (45°)`，同屏对比左侧 `Scene 2D`（含青/橙双骨线框、三角网格线与预览横幅）与右侧纯净 `Game` 视口（零线框污染 + `绿(-1) -> 蒙皮(0) -> 蓝(+1)` 三层保序）。
3. `ui-03-editor-static-fallback-and-unknown-track-1024x720.png`：展示 `InvalidWeights.mscene.ron` 在 Editor 中的红色诊断横幅与静态水平 `SpriteRenderer` 安全回退，以及 `BrokenTrack.mscene.ron` 在 `Timeline 2D` 中对 `Bone #999` 的琥珀色逐轨隔离标记。
4. `ui-04-after-stop-restored-1024x720.png`：验证从 `Tick 15` 预览进入全局 `Play`（推进至 `F30` `90°`）后点击 `Stop`，六要素与 `Tick 15` 暂停预览完整还原。
5. `ui-05-narrow-880x640-200px-inspector.png`：`880×640` 窗口且 `Inspector` 拖窄至 `200px` 逻辑宽度，核验紧凑 `Fold_SpriteSkin2D`、Rig 单槽拆行与双行 `Timeline 2D` 零重叠、零横向截断。

### 6.2 实现后界面审核逐项检查表（`SK-01`–`SK-12`）

| 编号 | 走查维度 | 具体核验判据（UI 几何 + 状态流转 + 像素真值） |
| --- | --- | --- |
| **SK-01** | **资产创建、拓扑防环与保存门禁** | `ProjCreate_SpriteRig2D` 生成配对 `.spriterig.ron + .meta`（`check:asset-meta` 零错）；父关节下拉仅列前置关节，删除关节不回退 `next_joint_id`；注入负权重、重复关节、奇异缩放或 `\|Σw - 1\| > 0.01` 时 `Btn_RigSave` 准确拦截，点 `Normalize Weights` 后恢复可存。 |
| **SK-02** | **实体绑定、拖拽与前置冲突修复** | 菜单添加与从 `Project` 拖放 `.spriterig.ron` 均可绑定 `SpriteSkin2D`；缺 `SpriteRenderer` 时点 `[+ Add SpriteRenderer]` 自愈；`Sliced/Tiled` 冲突时提示并支持一键切回 `Simple`。 |
| **SK-03** | **Scene 2D 线框与 Game 纯净隔离** | `Scene 2D` 清晰绘制双关节连线、末端朝向杆、可点击圆环与可选网格线（全部细线 `corner_radius: 0.0`）；`game_view` 零辅助线混入，`Bend-f0 / f15 / f30` 6 个采样点与 `me-player` 输出逐像素一致。 |
| **SK-04** | **`BonePose2D` 建轨、最短弧与键编辑** | `[+ Track ▾]` 支持单关节与 `Add All Rig Joints` 批量建轨，改关节名不丢轨；支持整数 `tick` 独立保存（`14` 与 `15` 不合并）、底栏改 `Pos/Rot/Scale`、`[Reset to Bind Pose]` 及跨 `±180°` 最短弧连续插值。 |
| **SK-05** | **独立编辑预览零污染隔离** | 在 Edit 态 Scrub `Tick 0 -> 15 -> 30` 实时驱动 LBS 网格与骨骼线框旋转（精确吻合 `F0 / F15 / F30` 6 顶点屏幕坐标），但作者组件、`scene_dirty` 与场景 Undo 栈保持零改动。 |
| **SK-06** | **三域 Undo/Redo 与删实体复活重连** | `RigUndoStack`、`ClipUndoStack` 与场景 `TransactionLog` 按焦点面板独立撤销重做；删除被播放器绑定的蒙皮实体后按 `Ctrl+Z`，一次性恢复实体、`SpriteSkin2D` 及槽位采样；`Timeline` 按 `Delete` 仅删关键帧不删实体。 |
| **SK-07** | **保存重开持久化与侧车完整** | 修改 `SpriteSkin2D` 绑定与 `BonePose2D` 关键帧（并撤销一次多余编辑）后保存场景与 Clip 并重新打开，GUID、`.meta` 字节、关节 ID 与关键帧数值 100% 保持一致。 |
| **SK-08** | **全局 `Play / Pause / Step / Stop` 恢复** | 留脏并停于 `Tick 15` 预览后进 `Play`，从 `F0` 起播、`Step` 逐子步推进、`Pause` 零漂移；点击 `Stop` 后完整恢复作者 `bind_pose`、选中项、Undo 栈、`scene_dirty`、Clip 草稿及 `Tick 15` 暂停预览，二次 `Play` 仍从 `F0` 开始。 |
| **SK-09** | **无效骨骼双端分界（Editor 回退 vs Player 拒绝）** | 加载 `InvalidWeights.mscene.ron`：**Editor** 输出 1 条去重诊断并在 `Fold_SpriteSkin2D` 提示回退，视口安全渲染静态水平矩形（`P_rest_tip` 青、`P_bent_tip` 黑）；**独立 `me-player`** 启动预检报错并以**非零退出码**退出，不生成 PNG。 |
| **SK-10** | **未知轨道双端逐轨隔离（`UnknownJointTrack`）** | 加载 `BrokenTrack.mscene.ron`（含 `joint_id: 999`）：**Editor 与 `me-player`** 均严格逐轨跳过 `#999`（零猜测重绑）、各记 1 条去重日志，`#1` 与 `#2` 正常驱动使 `F30` 像素 100% 匹配真值；Timeline 支持显式 `Rebind Joint ID` 或删轨。 |
| **SK-11** | **图集重烘焙、交错排序与像素相机** | 图集 `padding_px: 2 -> 8` 执行 `me-cli cook` 后，`.spriterig / .anim2d / .mscene` SHA-256 零变化且重烘焙前后 `F30` 逐像素一致，删图集页源图回退同样一致；`绿(-1) -> 蒙皮(0) -> 蓝(+1)` 严格保序；`PixelPerfectCamera2D` 在 `1280×720`（`4×4` 块）与 `1025×769`（偏移 `(32,114)`）精确对齐。 |
| **SK-12** | **多分辨率与 `200px` 极窄栏布局** | 在 `1600×900`、`1024×720`、`880×640` 及 `200px` 宽 `Inspector` 下，所有按钮子元素带 `"::"` 命中零死区，窄栏标签上移、权重单槽分行、错误卡按词折行、Timeline 双行顶栏与 `144px` 轨道头零重叠、零越界截断，且旧 3D `me-anim` 与旧 Canvas 验证零回归。 |
