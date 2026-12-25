# 2D Sprite 双骨 IK 绑定、Scene 目标手柄与姿态反馈界面规范（`SpriteIk2D` UE）

- **文档路径**：`docs/designs/sprite-ik-2d-ue.md`
- **关联任务**：`task_c3882a96`（前置界面 UE 设计与实现后走查基准）
- **权威系统规格**：[sprite-ik-2d.md](sprite-ik-2d.md)（`task_cfa4063e`）
- **上游骨架与动画界面基线**：[sprite-skinning-2d.md](sprite-skinning-2d.md) · [sprite-skinning-2d-ue.md](sprite-skinning-2d-ue.md) · [sprite-canvas-animation-ue.md](sprite-canvas-animation-ue.md) · [unity-editor-alignment.md](unity-editor-alignment.md)
- **对齐源码与门禁基线**：[canvas_menus.rs](../../crates/me-editor/src/canvas_menus.rs) · [inspector_panel.rs](../../crates/me-editor/src/inspector_panel.rs) · [insp_widgets.rs](../../crates/me-editor/src/insp_widgets.rs) · [controls.rs](../../crates/me-editor/src/controls.rs) · [controls_ctx.rs](../../crates/me-editor/src/controls_ctx.rs) · [window.rs](../../crates/me-editor/src/controls/window.rs) · [keyboard.rs](../../crates/me-editor/src/keyboard.rs) · [viewport_tabs.rs](../../crates/me-editor/src/viewport_tabs.rs) · [theme_ext.rs](../../crates/me-editor/src/theme_ext.rs) · `crates/me-scene/src/removed_entity.rs` · `crates/me-player/src/args.rs` · `scripts/check-arch.py`
- **写作准则**：ASD-STE100（主动语态、单一职责短句、术语一致、零歧义）

---

## 1. 模块边界、自绘 UI 铁律与骨架入口复用

### 1.1 架构行数预算与薄接线边界（严守 `scripts/check-arch.py`）

当前工作区 `controls.rs`（`988` 行，距 `1000` 行硬红线仅余 `12` 行）、`scene_ops.rs`（`803` 行）、`transaction.rs`（`803` 行）与 `state.rs`（`634` 行）已达或超软上限。`SpriteIk2D` 全部编辑器界面、Scene 2D 辅助叠层与无窗口验证必须封装于独立新模块（单文件均 `<= 450` 行），既有文件仅做 `1..5` 行薄转发：

| 模块路径 | 行数上限 | 核心职责与薄接线约定 |
| :--- | :---: | :--- |
| `crates/me-editor/src/inspector_ik2d.rs`（新） | **`<= 450` 行** | 构建 `AddComp_SpriteIk2D` 菜单项与 `Fold_SpriteIk2D` 全量控件、上游 `U1..U4` 骨架门禁、直系关节双向过滤／推填、`[⌖ Create Target at Effector]` 原子建点、`IkWeightDragSession` 滑轨单事务合并、7 类 `IkFault2D` 诊断恢复卡及 `200 px` 极窄栏拆行布局。 |
| `crates/me-editor/src/scene_ik2d_overlay.rs`（新） | **`<= 420` 行** | 在 `Scene` 视口（`view_id: 0`）双向关联解析可见链，绘制宿主 $A_{2\times 2}$ 仿射可达椭圆环（$R_{\max} / R_{\min}$）、五态姿态提示、淡青虚影对比骨与可点击靶标／外圈旋转环，管理 `IkSceneDragSession` 同帧 `tick_edit_only()` 预览、四路中断回滚与单笔提交。 |
| `crates/me-editor/src/headless_ik_2d.rs`（新） | **`<= 480` 行** | 承载 `--nographics --verify-sprite-ik-2d <out>` 全套编辑器端挂载、手柄拖拽、取消回滚、`K5` 删除目标回退 `F30` 与 `Ctrl+Z` 重连、`Play/Stop` 六要素恢复、`200 px` 窄栏几何及 `K1~K5` 真值核验。 |
| `crates/me-scene/src/sprite_ik_transaction.rs`（新） | **`<= 320` 行** | 封装 `SpriteIk2D` 组件事务、`RemovedEntity` 目标拆解标记 `Missing(S)`、跨代际 `restore_target` 重连与克隆 `id_map` 重映射；`removed_entity.rs` 仅做 `<= 6` 行薄调用，严禁向 `transaction.rs` 或 `scene_ops.rs` 堆叠实现。 |
| 既有编辑器文件薄转发 | 各 `<= 5` 行 | `canvas_menus.rs`（挂载菜单项）、`inspector_panel.rs`（紧随 `Fold_SpriteSkin2D` 挂载面板）、`viewport_tabs.rs`（仅在 `build_scene_pane` `view_id: 0` 调用叠层）、`controls.rs`（总行数严格 `< 1000`）、`controls_ctx.rs`（手柄子节点冒泡）、`keyboard.rs` 与 `controls/window.rs`（`Esc`／失焦／进 `Play` 取消回滚）。 |

### 1.2 自绘 UI 三条强制防坑铁律

1. **装饰子节点 `"::"` 命中冒泡铁律**：所有可交互父节点（菜单项、折叠头、复选框、下拉框、目标槽、调序／翻转／修复按钮、滑轨，以及视口交互手柄 `scene_view::ik_target_<cid>` 与 `scene_view::ik_rot_<cid>`）内部的图标、文本、轨迹与色块名称**必须包含 `"::"`**（如 `"AddComp_SpriteIk2D::lbl"`、`"Slider_IkGlobalWeight::Track"`、`"scene_view::ik_target_1::cross_h"`），确保 `resolve_hit` 100% 汇聚至可交互父节点，消除点击死区；非交互视口辅助线统一使用 `scene_view::ik2d_stroke` / `scene_view::ik2d_badge::*` 穿透回 `"scene_view"`。
2. **细线段与窄色条强制 `corner_radius: 0.0` 铁律**：所有宽或高 `<= 4.0 px` 的分割线、`4.0 px` 滑轨底槽与填充条、诊断横幅 `2.0 px` 状态边条，以及 `Scene 2D` 中全部骨骼棒、仿射椭圆弦段、弯折弧、牵引虚线、靶标准星线与旋转环弧段，在 `UiStyle` 中**必须显式声明 `corner_radius: 0.0`**（覆盖 `UiStyle::default()` 的 `6.0` 圆角），并在 `rect_tool_layout/strokes.rs` 注册 `"scene_view::ik2d_stroke"` 保留亚像素精度。
3. **`Game` 视口（`view_id: 2`）与独立 `me-player` 零辅助线物理隔离铁律**：`scene_ik2d_overlay` 仅作为 `UiTree` Overlay 挂载于 `"scene_view"`（`view_id: 0`），严禁写入 `ExtractedScene` / `OrderedPrimitivePass`，且严禁挂载于 `build_game_pane`（即使 `state.game_show_gizmos == true`），保证 Editor `Game` 视口与 `me-player --headless-capture` 在 `320 × 180` 画幅下像素误差 `<= ±1`、零辅助线混入。

### 1.3 复用 MEngine 骨架入口与上游 `SpriteSkin2D` 防呆门禁

1. **双入口挂载组件（均写入 `1` 笔 `"Add Sprite IK 2D"` 场景事务）**：
   - **标准组件菜单**：顶栏 `Component > Rendering 2D > Sprite IK 2D` 与 Inspector `+ Add Component > Rendering 2D > Sprite IK 2D`（控件 ID `AddComp_SpriteIk2D`，图标 `ic::GIT_BRANCH`，色标 `pk::IC_ANIM` `#56B8F5`，紧邻 `AddComp_SpriteSkin2D` 下方）。未选中实体置灰；`Play` 态禁用提示 `"Read-only while playing"`；同实体已挂载时禁用并显示 **`"Already added"`**。
   - **复用 `Fold_SpriteSkin2D` 快捷入口**：对齐 [sprite-skinning-2d-ue.md](sprite-skinning-2d-ue.md) §2.2，当选中实体的 `SpriteSkin2D` 已绑定有效 `SpriteRig2D` 且尚未挂载 `SpriteIk2D` 时，在 `Fold_SpriteSkin2D` 就地摘要行右侧提供快捷按钮 **`Btn_Skin2dAddIk2D ("+ Add IK")`**，一键在同实体挂载 `SpriteIk2D::default()` 并展开 `Fold_SpriteIk2D`。
2. **Inspector 纵向排布与上游四态门禁（零次生刷屏）**：
   - 组件纵向顺序固定为 **`Fold_Sprite` $\to$ `Fold_SpriteSkin2D` $\to$ `Fold_SpriteIk2D`**，映射 `源精灵 -> 动画蒙皮 (AnimatedPose2D) -> 后置双骨 IK (FinalPose2D)`。
   - 上游状态分流（严格遵循 [sprite-ik-2d.md](sprite-ik-2d.md) §4.2 上下游分层）：
     - **态 `U1`（缺 `SpriteSkin2D`）**：展开琥珀横幅 `Banner_IkMissingSkin2D`（`pk::WARN` `#F5A524`）并提供 **`Btn_IkAddSpriteSkin2D ("[+ Add SpriteSkin2D]")`**（单笔 Undo 补挂蒙皮）；保留既有 `solvers` 数据可读可删，置灰关节下拉，**旁路求解且不报 `InvalidJointId`**。
     - **态 `U2`（`SpriteSkin2D` 禁用或未绑 `Rig`）**：展开蓝色提示条 `Banner_IkUnassignedRig`（`pk::INFO` `#5AA9FF`），提供 **`Btn_IkEnableSkin2D`** 或 **`Btn_IkFocusSkin2dRig`**（定位至 `Slot_Skin2dRig`），既有链零丢失、零告警。
     - **态 `U3`（上游 `SpriteRig2D` 命中 `RigMissing / RigInvalid / InvalidWeights / SingularBindPose`）**：展开琥珀挂起条 `Banner_IkUpstreamRigSuspended`（`"⏸ Suspended — Upstream SpriteRig2D failed validation. Fix the rig above; IK chains stay intact."`）并提供 **`Btn_IkInspectUpstreamRig ("[↗ Inspect Rig Asset]")`** 跳转 `AssetInsp_SpriteRig2D`；**强制旁路同实体 `SpriteIk2D` 校验与求解，严禁刷出次生 `InvalidJointId` 或 `BrokenBoneChain`**。
     - **态 `U4`（上游骨架有效就绪）**：开放全量有序多链编辑、直系关节智能拾取与 Scene 2D 手柄交互。

---

## 2. Inspector 多链关节／目标绑定、冲突诊断与 `200 px` 极窄栏设计

### 2.1 `Fold_SpriteIk2D` 面板结构与有序 `solvers` 管理

单链控件统一以组件内单调不回收的非零标识 `<cid>`（`chain.id: u32`）拼装固定节点 ID，调序或删链绝不串位折叠态或输入焦点；列表切片下标 `k = 0..N` 用 `[#k]` 徽章展示串行求值顺序：

```text
▾ [✓] 🌿 Sprite IK 2D (Fold_SpriteIk2D / Chk_Ik2dEnabled)                   [⋮]
  Weight              [━━━━━━━━━━●━━━━━━━━━] [ 1.00 ]     (Slider/Input_IkGlobalWeight)
  Scene Overlay       [✓] Show IK Gizmos                  (Chk_Ik2dShowGizmos · 纯视图偏好)
  ─────────────────────────────────────────────────────────────────────────────
  Solvers (Serial 0..N): 1 / 16                           [+ Add IK Chain] (Btn_IkAddChain)
  ┌─ Panel_IkChain_1 ─────────────────────────────────────────────────────────┐
  │ ▾ [#0] [✓] [ UpperArm IK          ]   w_eff 1.00      [↑] [↓] [🗑]       │
  │   Root Joint      [ 🦴 #1 Upper                        ▾ ] (Pick_IkRootJoint_1)
  │   Mid Joint       [ 🦴 #2 Lower                        ▾ ] (Pick_IkMidJoint_1)
  │   Effector        [ ● Joint (Tip) ]  [ ○ Local Offset    ] (Btn_IkEffMode*)
  │   Tip Joint       [ 🦴 #3 Tip                          ▾ ] (Pick_IkTipJoint_1)
  │                   L1 = 1.00 u · L2 = 1.00 u                (Lbl_IkBoneLengths_1::lbl)
  │   Target          [ ⌖ HandGoal (#42)      ▾ ] [Select] [✕] [⌖ At Tip]     │
  │   Bend Direction  [ ↺ CCW (+) ]  [ ↻ CW (−) ]   [⇄ Flip]   (Seg_IkBend* / Btn_IkFlipBend_1)
  │   Mirror Mode     [ Preserve Anatomy (s_eff = s)       ▾ ] (Pick_IkMirrorMode_1)
  │   Tip Rotation    [✓] Constrain Effector Rotation          (Chk_IkConstrainRot_1)
  │   Chain Weight    [━━━━━━━━━━●━━━━━━━━━] [ 1.00 ]  (w_eff = 1.00)         │
  └───────────────────────────────────────────────────────────────────────────┘
```

| 控件组 | 固定控件 ID | 数据契约与交互不变量 |
| :--- | :--- | :--- |
| **总开关与菜单** | `Fold_SpriteIk2D`<br/>`Chk_Ik2dEnabled`<br/>`CompMenu_SpriteIk2D` | `SpriteIk2D.enabled == false` 时跳过全部链求解，保证 `FinalPose2D == AnimatedPose2D`（`0 ULP`），标题附注 `"Bypassed"`；右上 `⋮` 菜单提供 `Reset_SpriteIk2D` 与 `Remove_SpriteIk2D`（各记 `1` 笔场景 Undo）。 |
| **全局权重与视图开关** | `Slider_IkGlobalWeight`<br/>`Input_IkGlobalWeight`<br/>`Chk_Ik2dShowGizmos` | `weight` 闭区间 `[0.0, 1.0]`（`0.0` 时标注 `0 ULP Bypass`）；`Chk_Ik2dShowGizmos` 修改 `state.ik2d_show_gizmos`（默认 `true`），**不置 `scene_dirty`、不入 Undo 栈**。 |
| **增删调序与上限** | `Btn_IkAddChain`<br/>`Btn_IkFromTip`<br/>`Btn_IkChainUp_<cid>`<br/>`Btn_IkChainDown_<cid>`<br/>`Btn_IkChainDelete_<cid>` | • `From Tip` 从末端沿父链取两段，只有两关节时使用局部偏移。按当前姿态确定弯折方向，跳过已占用或零长度的解算关节。创建链与同级目标共用一笔撤销。<br/>• 新增链取 `cid = ik.next_solver_id.max(max_id + 1)` 并将 `next_solver_id` 递增为 `cid.saturating_add(1)`，默认 `effector = LocalOffset([1.0, 0.0])`；删除链**严禁回退 `next_solver_id`**。<br/>• 达 `MAX_IK_SOLVERS_PER_SKIN = 16` 时禁用 `Btn_IkAddChain`（提示 `"Max 16 solvers reached"`；手写超限场景展开 `Banner_IkSolverCapExceeded` 提示仅前 `16` 条执行）。<br/>• `Up / Down` 交换切片顺序，直接控制 `0..N` 串行求值与 64 位掩码子树即时 FK 刷新先后（各记 `1` 笔场景 Undo）。 |
| **直系关节双向智能拾取** | `Pick_IkRootJoint_<cid>`<br/>`Pick_IkMidJoint_<cid>` | • **选 `Mid` 自动推填父 `Root`**：列出全部 `parent_id.is_some()` 的关节；选中 `mid_id` 时在**同一笔原子事务**内自动将 `root_joint_id` 设为 `parent_id(mid_id)`；若 `mid_id` 无子关节（如双关节 `TwoJointArm` 的 `#2 Forearm`），自动平滑切为 `LocalOffset([1.0, 0.0])` 并置 `constrain_effector_rotation = false`。<br/>• **选 `Root` 过滤直系子 `Mid`**：列出有子节点的关节；选中 `root_id` 后将 `Mid` 主列表过滤为 `parent_id(j) == Some(root_id)` 的直系子集（唯一子关节时自动填入）。 |
| **效应器双模式兼容** | `Btn_IkEffModeJoint_<cid>`<br/>`Btn_IkEffModeOffset_<cid>`<br/>`Pick_IkTipJoint_<cid>`<br/>`Input_IkOffsetX/Y_<cid>` | • `Joint (Tip)` 仅列出满足 `parent_id(tip) == Some(mid_joint_id)` 的直系子关节；当 `mid` 为叶关节（如 `TwoJointArm`）时，`Btn_IkEffModeJoint_<cid>` 置灰提示 `"#<mid> has no child joint; Local Offset drives 2-joint rigs natively"`，确保旧双关节骨架零修改接入。<br/>• 从有效 `Joint` 切至 `LocalOffset` 时优先使用时间轴当前帧的局部平移，其次取运行姿态，缺失时取 `bind_pose.translation`，近零时回退 `[1.0, 0.0]`。切回 `Joint` 时选用唯一的直系子关节或唯一匹配当前偏移的关节。分叉不明确时打开列表，由用户选择，取消不改动。提供 `Btn_IkResetOffsetUnitX_<cid> ("[1, 0]")`。下方常驻等宽骨长读数 `Lbl_IkBoneLengths_<cid>::lbl`（`L1 = <fmt> u · L2 = <fmt> u`）。 |
| **目标拾取与末端建点** | `Slot_IkTarget_<cid>`<br/>`Btn_IkPingTarget_<cid>`<br/>`Btn_IkClearTarget_<cid>`<br/>`Btn_IkCreateTarget_<cid>`<br/>`Btn_IkMatchPose_<cid>` | • 支持点击可搜索场景实体弹层（首项 `None (Unassigned)`，排除宿主自身）与从 `Hierarchy` 直接拖放实体（拖入宿主自身描 `pk::ERR` 红框拒绝，合法实体描 `pk::OK` 单笔绑定）。<br/>• **三态槽位显示**：未指定显示灰字 `"None (Transform)"`；有效绑定显示 `⌖ <Name> (#<stable_id>)`（失活时附灰标 `"(Inactive · Skipped)"`）；目标被删显示红字红框 **`✖ Missing (#<stable_id>)`**。<br/>• `At Tip` 按当前帧求解后的末端世界位置与 +X 朝向，在宿主同级创建 `<Host>_<Chain>_Target` 并绑定。撤销时移除新实体并恢复原绑定。<br/>• `Match Target to FK Pose` 使用求解前的动画姿势。将末端位置和 +X 朝向转换到已有目标的父空间，保留目标编号、父级、缩放及所有引用。共享目标的各链都能看到变化。重复对齐不增加历史记录。 |
| **弯折、镜像、旋转与权重** | `Seg_IkBendCcw/Cw_<cid>`<br/>`Btn_IkFlipBend_<cid>`<br/>`Pick_IkMirrorMode_<cid>`<br/>`Chk_IkConstrainRot_<cid>`<br/>`Slider/Input_IkChainWeight_<cid>` | • `Bend Dir` 切换 `CounterClockwise (+1)` / `Clockwise (-1)` 或点击 `[⇄ Flip]` 单步翻转。<br/>• `Mirror Mode` 切换 `Preserve Anatomy`（默认，$s_{\text{eff}} = s$）与 `World Chirality`（$s_{\text{eff}} = \sigma \cdot s$）；奇数次反射 $\sigma = -1$ 时常驻 `Lbl_IkMirrorHint_<cid>::lbl`（`"Mirrored (σ = −1) · Effective Bend: <CCW|CW>"`）。<br/>• `Chk_IkConstrainRot_<cid>` 在 `Joint` 模式下启用；`LocalOffset` 模式下置灰说明需 `Tip Joint`。<br/>• `Lbl_IkEffWeight_<cid>::lbl` 实时显示 $w_{\text{eff}} = w_{\text{mgr}} \times w_{\text{chain}}$（`0.00` 时标 `(0 ULP)`）。 |

### 2.2 七类 `IkFault2D` 诊断横幅与一键原子修复矩阵

所有重复诊断按 `(entity_stable_id, rig_guid, fault_code, joint_id)` 去重仅输出 **`1` 条日志**；横幅左侧统一绘制 `2.0 px` 直角状态色条（`corner_radius: 0.0`），任何单链故障仅使该链安全退回 `AnimatedPose2D`（`OverlappingJointChain` 按序覆盖）：

| `IkFault2D` 诊断码 | 触发条件 | 横幅 ID 与语义色 | 检视器内联文案与一键修复动作（均记 `1` 笔场景 Undo） |
| :--- | :--- | :--- | :--- |
| **`OverlappingJointChain`** | 多条启用链 $a < b$ 写入同一关节 $j$ | `Banner_IkOverlap_<cid>`<br/>`pk::WARN` (`#F5A524`) | 挂于后序链 $b$，指明冲突关节 `#<j>` 与前序链 `#<a>`；提供 **`Btn_IkDisableOverlapChain_<cid> ("[Disable This Chain]")`**（若仅因 `tip` 旋转重叠，额外提供 **`Btn_IkUncheckOverlapTipRot_<cid>`**）。 |
| **`InvalidJointId`** | `root / mid`（或 `Joint` 下的 `tip`）为 `0` 或不在当前 Rig 中 | `Banner_IkInvalidJoint_<cid>`<br/>`0` 用 `WARN`，悬空 ID 用 `ERR` | 提供 **`Btn_IkAutoBindValidChain_<cid> ("[⚡ Auto-Bind Valid Limb]")`** 自动匹配首个空闲合法 `(root, mid)` 直系父子对；仅 `tip` 无效时提供 **`Btn_IkFallbackLocalOffset_<cid> ("[Use Local Offset [1, 0]]")`**。 |
| **`BrokenBoneChain`** | 关节存在但违反 `parent_id(mid) == Some(root)` 或 `parent_id(tip) == Some(mid)` | `Banner_IkBrokenChain_<cid>`<br/>`pk::ERR` (`#F04D58`) | 提供 **`Btn_IkRepairLineage_<cid>`** 自动将 `root` 修正为 `mid` 的真实父节点（或重绑有效子关节／回退 `LocalOffset`）。 |
| **`ZeroLengthBone`** | 当前 FK 骨长 $L_1 < 10^{-5}$ 或 $L_2 < 10^{-5}$（命中分支 A 除零保护） | `Banner_IkZeroLength_<cid>`<br/>`pk::WARN` (`#F5A524`) | 跳过求解保留原 FK 角（零 `NaN`）；`LocalOffset` 过零时提供 **`Btn_IkResetZeroOffset_<cid> ("[Reset Offset to (1.0, 0.0)]")`**，绑定姿态重合时提供 **`Btn_IkInspectZeroBoneRig_<cid>`** 跳转 Rig 资产。 |
| **`DegenerateTransform`** | 宿主 $|\det(A_{2\times 2})| < 10^{-8}$ 或变换／偏移含 `NaN / ±Inf` | `Banner_IkDegenerateTransform`<br/>`pk::WARN` (`#F5A524`) | 提供 **`Btn_IkFixDegenerateTransform ("[Restore Valid 2D Scale/Pose]")`** 将近零缩放恢复为 `1.0`（源于祖先节点时附 `Btn_IkPingDegenerateSource` 跳转祖先）。 |
| **`TargetMissing`** | 目标实体被删使槽位处于 `Missing(stable_id)` | `Banner_IkTargetMissing_<cid>`<br/>`pk::ERR` (`#F04D58`) | 提示当帧已回退 `AnimatedPose2D` 且可按 `Ctrl+Z` 自动恢复重连；提供 **`Btn_IkCreateTarget_<cid> ("[⌖ Recreate Target at Effector]")`** 与 **`Btn_IkClearTarget_<cid> ("[Clear Missing Slot]")`**。 |
| **`EffectorRotationIgnoredForLocalOffset`** | `effector == LocalOffset` 且 `constrain_effector_rotation == true` | `Note_IkRotIgnoredOffset_<cid>`<br/>`pk::INFO` (`#5AA9FF`) | 提示局部偏移模式下忽略末端旋转对齐，提供 **`Btn_IkDisableConstrainRot_<cid> ("[Turn Off Constrain Rotation]")`**。 |

### 2.3 三档窗口断点与 `200 px` 极窄栏像素级拆行规则

在 `880 × 640` 窗口将 `Inspector` 收窄至 **`w = 200.0 px`** 时，主体可用内宽为 **`184.0 px`**，单链卡片 `Panel_IkChain_<cid>` 可用内宽为 **`172.0 px`**，强制执行以下无截断拆行布局（全部交互控件满足 `width >= 20.0 px`）：

1. **宽屏态（`Inspector >= 320 px`，如 `1600 × 900`）**：标准左右双栏；权重滑轨与数值框同行；`Target` 同行容纳 `[Slot] [Select] [✕] [⌖ At Tip]`。
2. **紧凑态（`240 px <= Inspector < 320 px`，如 `1024 × 720`）**：链头隐藏顶部重复 `w_eff` 胶囊以保名称框宽；`Target` 辅助按钮拆至槽位下方独立动作行；多按钮诊断卡折为双行。
3. **极窄态（`200 px <= Inspector < 240 px`）**：
   - **全局与单链权重分行**：全局首行 `Weight (114) + Input (64)`、次行全宽 `Slider (184)`；单链首行 `Chain Weight (102) + Input (64)`、次行全宽 `Slider (172)`、末行 `Effective: w_eff = 0.50`；`Solvers` 计数与 `[+ Add IK Chain] (184)` 上下拆为两行。
   - **链头双行与下拉标签上移**：链头首行 `▾ [✓] #0 [Name 110px]`，次行 `w_eff (92) + [↑](22) + [↓](22) + [🗑](22)`；`Root Joint`、`Mid Joint`、`Effector`、`Tip Joint`、`Mirror Mode` 标签上移独占 `16 px` 行，下拉框占满 `172 px` 全宽。
   - **`Offset X / Y` 单轴分行与 `Target` 保尾省略**：`Offset X` 与 `Offset Y` 各占一行（`-12.345` 完整可见）；`Slot_IkTarget_<cid> (172 px)` 居中省略长名称并**强制完整保留末尾 `(#<stable_id>)`（包括红色 `✖ Missing (#<stable_id>)`）**，下行排布 `[⌖ Tip (72)] [Sel (52)] [✕ (40)]`；`Bend Dir` 下行排布 `[↺CCW (60)] [↻CW (60)] [⇄ (44)]`；所有诊断修复按钮按 `160 × 24 px` 单列纵向堆叠，滚轮完整可达。

---

## 3. Scene 2D 目标手柄、五态可达椭圆提示与拖拽取消规范

### 3.1 双向关联常亮与单选宿主免跳走交互

当 `state.scene_is_2d && state.show_gizmos && state.ik2d_show_gizmos && !state.tools.frame_dbg.frozen(0)` 为真时，`scene_ik2d_overlay` 执行双向关联常亮：
1. **选中蒙皮宿主 `H`**：常亮绘制 `H` 全部启用合法链的双骨连线、靶标 `scene_view::ik_target_<cid>`、外圈旋转环 `scene_view::ik_rot_<cid>`（当开启末端旋转约束时）与 $R_{\max} / R_{\min}$ 椭圆环（链数 `> 2` 时仅悬停／拖拽／展开链全对比度显示，其余链 `alpha = 0.18` 防拥挤）。**此时在视口左键单击或拖拽靶标直接修改 `target_entity` 变换，同时保持 `state.selected == Some(H)` 不变**，右侧 `Fold_SpriteIk2D` 零跳走；双击或 `Alt + Click` 靶标则显式切选至 `Some(target_entity)`。
2. **选中任意 `IkTarget` 实体 `T`（或绑定 `H / T` 的 `AnimationPlayer2D`）**：反向查出指向 `T` 的全部启用宿主链，**保持宿主骨骼链、五态椭圆环、弯折弧与靶标全程常亮可见**，无需在宿主与目标间来回切选（多宿主共享同一 `T` 时按 `(SceneRecordId, Entity::to_bits())` 升序生成唯一交互靶标，同帧驱动全部关联宿主）。

### 3.2 靶标手柄、外圈旋转环与五级命中优先级

| 手柄根节点 ID | 出现条件 | 屏幕热区尺寸（逻辑 px） | 几何构成与状态反馈（子项均含 `"::"` 且细线 `corner_radius: 0.0`） |
| :--- | :--- | :--- | :--- |
| **`scene_view::ik_target_<cid>`**<br/>（XY 位移靶标） | 链启用且目标解析为激活未隐藏实体 `T` | **`14.0 × 14.0 px`**（居中于 $T_{\text{screen}}$，`>= 10×10 px`） | `10×10 px` 瞄准框 + `14×1.5 px` 正交准星 + `3×3 px` 中心核；颜色随五态切换（可达 `#2FBF71`、超距 `#F5A524`、内圈死区 `#F04D58`、根重合 `#F0507A`、零权 `#8B8B8B`；悬停描白边浮现 `⌖ <Name> (#<cid>)`）。 |
| **`scene_view::ik_rot_<cid>`**<br/>（末端朝向旋转环） | 同上，且 `effector == Joint` 且 `constrain_effector_rotation == true` | `+X` 握点 **`12.0 × 12.0 px`** + 同心环带 **`17.0 px <= r <= 27.0 px`**（$R_{\text{rot}} = 22.0\text{ px}$） | 32 段圆环弦 + 指向 $\mathbf{d}_{\text{target}}$ 的 `pk::AXIS_X`（`#E5484D`）轴杆与握点（与内层 `7 px` 半宽留 `10 px` 隔离带防抢中心平移）；拖拽时旁驻 `Target θ: <deg>° · Tip +X`。 |

- **五级命中优先级（防误选重叠蒙皮网格）**：**P1** 视口顶栏／弹层 $\to$ **P2a** `scene_view::ik_target_<cid>`（`14×14 px`） $\to$ **P2b** `scene_view::ik_rot_<cid>`（握点或 `17..27 px` 环带） $\to$ **P3** 常规骨骼关节 `scene_view::bone_joint_<jid>` 与其他组件 Gizmo $\to$ **P4** 精灵／蒙皮网格射线拾取。即使靶标完全落在上臂或前臂蒙皮网格内部（如 `K2_InnerFold` 的 `T = (0.2, 0)`），左键点拖 100% 在 **P2a** 命中靶标，绝不误切选背景精灵。
- **目标写入保护**　宿主或目标只读、隐藏，宿主渲染暂停，目标为宿主祖先或时间轴正在播放时禁止对齐与拖动。时间轴直接驱动目标平移时，禁止平移和对齐。拖动期间改绑、切换预览、父级变换变化或其他操作修改目标时，撤回仍由本次拖动控制的分量，保留外部修改。
- **拖拽数学与修饰键**：
  - **XY 位移（`TranslateXY`）**：按住 **`Shift`** 在移动超 `3 px` 后锁定主位移轴（绘 `pk::AXIS_X / AXIS_Y` 贯通细线）；按住 **`Ctrl`**（或开启全局 `Snap`）按 `snap_increment` 吸附世界坐标；经 $M_{\text{parent}}^{-1}$ 逆变换写回局部坐标并保持深度 $T_{wz,0}$ 恒定。
  - **外圈旋转（`RotateEffectorZ`）**：计算包裹角增量 $\Delta\phi$，按住 **`Shift` 或 `Ctrl`** 按 **`15°`** 步长吸附并显示径向刻度，写回 `target_entity` 局部 Z 旋转，同帧驱动 `#3 Tip` 世界 $+X$ 对齐 `Target +X`。

### 3.3 宿主 $A_{2\times 2}$ 仿射椭圆环与五态可视化编码（映射 `K1 ~ K4`）

Rig 空间圆 $R_{\max} = L_1 + L_2$ 与 $R_{\min} = |L_1 - L_2|$ 经宿主复合仿射变换 $X_{\text{world}}(\varphi) = P_{0,\text{world}} + R(\cos\varphi \cdot \vec{a}_x + \sin\varphi \cdot \vec{a}_y)$ 精确采样为 `32..128` 段仿射椭圆弦（非均匀缩放与旋转下严禁误画屏幕正圆；当 $R_{\min} < 10^{-4}$ 等长骨时省略零半径内环）：

| 视觉状态 | Rig 空间数学判据 | 映射夹具真值案例 | 圆环、骨骼、弯折弧与微章视觉表现 |
| :--- | :--- | :--- | :--- |
| **S1 · 严格可达态**<br/>*(Branch E)* | $\|L_1 - L_2\| < D < L_1 + L_2$<br/>且 $w_{\text{eff}} = 1.0$ | `K1_ReachCcw` / `Cw`、`K1_ThreeJoint*`、`K2_OverReach F30`（等长锐折）、`K4_Mirror*` | 外环 $R_{\max}$ 淡青虚线（`#38BDF8 @ 34%`）；双骨绘 `2.0 px` 翠绿实线 `#2FBF71`；肘点 $P_1$ 绘 `15 px` 弯折侧有向弧（$s_{\text{eff}} = +1$ 翠绿 **`↺ CCW`**，$s_{\text{eff}} = -1$ 天蓝 **`↻ CW`**）；奇数次反射 $\sigma = -1$ 时在 $P_0$ 旁标紫粉微章 **`⇄ σ=−1 · Anat / World`**。 |
| **S2 · 超距共线直伸态**<br/>*(Branch C)* | $D \ge L_1 + L_2$ | `K2_OverReach F0` `(0, 3.0)` 与 `F15` `(3.0, 0)` | 外环 $R_{\max}$ 升为 **`1.5 px` 琥珀实线** `#F5A524`；双骨共线停于外环交点 $P_2$（绘 `6×6 px` 止挡方框，**骨长绝不拉伸**）；从 $P_{2,\text{world}}$ 至 $T_{\text{world}}$ 绘琥珀虚线牵引线并常驻超距胶囊 **`+1.00 u`**（$D - R_{\max}$）。 |
| **S3 · 内圈死区折叠态**<br/>*(Branch D，仅 $R_{\min}>0$)* | $\varepsilon \le D \le \|L_1 - L_2\|$ | `K2_InnerFold F0`（`UnequalLimb` $1.2 / 0.6$, $R_{\min}=0.6$, `T=(0.2, 0)`） | 内环 $R_{\min}$ 升为 **`1.5 px` 珊瑚红死区实线环** `#F04D58`（带向内短刻度）；折返前臂微偏 `2 px` 绘亮橙实线 `#FF8E26` 防共线遮挡；从最近点 $P_2=(0.6,0)$ 至 $T=(0.2,0)$ 绘红虚线与微章 **`Dead-Zone (−0.40 u)`**。（注：等长骨 $R_{\min}=0$ 在 `(0.2,0)` 严格归入 **S1** 锐折，零死区红环。） |
| **S4 · 根关节重合态**<br/>*(Branch B)* | $D < 10^{-5}$ | 单测 `IK-T08`（`T=(0,0)`） | 沿稳定 FK 上臂轴 $\hat{r}_{\text{fk}}$ 反向 $180^\circ$ 对折，在 $P_0$ 绘品红同心环与 **`Root Coincident`** 微章，顶层靶标保持可拖离。 |
| **S5 · 半权重混合态**<br/>*(Partial Blend)* | $0.0 < w_{\text{eff}} < 1.0$ | `K3_Weight05 F0` (`+45°`) 与 `F15` (`+67.5°`) | 同屏叠加底层 `AnimatedPose2D` **`1.2 px` 淡青虚影骨**与顶层 `FinalPose2D` **`2.2 px` 亮蓝实线骨** `#56B8F5`，在关节处绘 `wrap_180` 最短弧扇线与 **`w=0.50`** 微章（直观呈现保骨长角度混合）。 |

### 3.4 同帧预览、单笔事务合并与四路强制中断零污染回滚

`IkSceneDragSession`（视口拖拽靶标／旋转环）与 `IkWeightDragSession`（Inspector 拖拽全局／单链权重及偏移微调）共享完全一致的原子提交与中断回滚状态机：
1. **`PointerMove` 同帧零延迟预览**：每次更新 `target` 的 `LocalTransform` 或 `SpriteIk2D` 权重后，同帧立即调用 `app.tick_edit_only()` 刷新 `FinalPose2D` 与 LBS 网格，拖拽全程向 `TransactionLog` 写入 **`0` 笔**中间记录，且严禁触碰 `ClipUndoStack / RigUndoStack` 或磁盘 `.anim2d.ron / .spriterig.ron`。
2. **`PointerUp` 单笔合并提交**：左键松手且数值发生变化时，先还原 `before` 快照再通过 `commit_tx` 压入 **严格 `1` 笔** 场景事务（`"Move IK Target 2D"` / `"Rotate IK Target 2D"` / `"Edit Sprite IK Weight"`），置 `scene_dirty = true`。
3. **四路中断零污染回滚（`finish(state, app, false)`）**：拖拽未松手期间触发 **① 按 `Escape`**（最高优先级拦截，**不清空 `state.selected`**）、**② 窗口失焦**（`controls/window.rs::handle_window_focus_lost` / `Alt+Tab`）、**③ 进入 `Play`**（严格早于 `EditWorldBackup` 快照捕获）、或 **④ 按 `Ctrl+Z / Y / S` 及切出 2D 视图** 时，立即释放拖拽捕获、将组件逐比特还原为 `before` 快照、恢复 `before_scene_dirty` 并调用 `app.tick_edit_only()` 当帧退回原姿态，保证 **`TransactionLog` 增量为 `0`、`scene_dirty` 原值不变**。

---

## 4. 三层姿态隔离、目标失效回退与撤销重连可执行规程

### 4.1 三层非累积姿态隔离与 `Play / Pause / Step / Stop` 六要素恢复

1. **三层单向隔离**：`bind_pose`（`.spriterig.ron` 只读基线） $\to$ `AnimatedPose2D`（编辑预览或运行态动画每帧采样） $\to$ `FinalPose2D`（每帧 `PostUpdate` 先执行 `working_pose.clone_from(&animated_pose)` 再按 `0..N` 链覆写局部 `rotation_deg`，严禁跨帧累积）。任何时刻禁用 IK、权重归零、目标失活或目标删除，当帧 `0 ULP` 零残差退回 `AnimatedPose2D`。
2. **三域撤销与 `Timeline 2D` 按 `Delete` 防误删守卫**：聚焦 `Timeline 2D` 时 `Ctrl+Z/Y/S` 路由至 `ClipUndoStack`，按 **`Delete / Backspace` 仅删除选中的 `BonePoseKey2D` 关键帧，严禁穿透执行 `SceneOp::Despawn` 误删场景中的宿主或 `IkTarget` 实体**；聚焦实体面板时路由至场景 `TransactionLog`；检视 `.spriterig.ron` 时路由至 `RigUndoStack`。
3. **`Stop` 六要素无损恢复**：进入 `Play` 前先清理未松手拖拽并挂起 `PreviewSession2D`；`Play` 从 `F0` 起播，`Pause` 零漂移冻结，`Step` 精确推进 `1` 步 `1/60 s`；点击 `Stop` 100% 还原 **① 作者态 `SpriteIk2D` 与 `bind_pose`、② 宿主与 `IkTarget` 位姿及存活引用、③ 选中实体与检视上下文、④ 三域独立撤销／重做栈、⑤ 三域独立脏标（`scene_dirty / clip_dirty / rig_dirty`）、⑥ 未保存 Clip 草稿与挂起的 `PreviewSession2D` 刻度姿态**。

### 4.2 目标删除回退动画姿态与单次 `Ctrl+Z` 自动重连可执行规程（`K5`）

本分步规程同时作为人工走查操作指南与 `headless_ik_2d.rs` 自动化断言基准：

1. **步骤 1（核验 `F15` IK 压制动画基线）**：打开 `assets/sprite-ik-2d/scenes/K5_TargetLifecycle.mscene.ron`（`TwoJointArm` + `ArmBend` + `IkTarget @ (0, +2.0)`, $w_{\text{eff}} = 1.0$），开启 `Timeline 2D` 预览定位至 **`Tick 15`（`F15`）**。确认 `Slot_IkTarget_1` 显示 `⌖ IkTarget (#<stable_id>)`，IK 压制底层 `+45°` 动画输出竖直上举 **`(+90.0000°, 0.0000°)`**（`P1=(0,+1), P2=(0,+2)`；`320×180` 采样 `(156,76)=红`、`(160,58)=青`、`(168,94)=黑`、`(180,76)=黑`）。
2. **步骤 2（定位 `F30` 删除目标触发当帧回退）**：将预览推至 **`Tick 30`（`F30`）**，在 `Hierarchy` 选中 `IkTarget` 按 **`Delete`** 提交 `SceneOp::Despawn(IkTarget)`（记 `1` 笔场景事务）。核验同帧四端反馈：
   - `Slot_IkTarget_1` 立即描红框显示 **`✖ Missing (#<stable_id>)`** 并展开 `Banner_IkTargetMissing_1`；
   - `Console` 仅输出 **`1` 条**去重 `IkFault2D::TargetMissing` 警告（后续刷帧不重复刷屏）；
   - `Scene 2D` 移除交互靶标并在回退末端 `(180, 70)` 旁显示小型红标 `⊗ Target #<stable_id> Missing`（`Game` 视口零红标污染）；
   - 骨骼**当帧零残差回退至 `ArmBend` `F30` 动画姿态 `(0.0000°, +90.0000°)`**（`P1=(+1,0), P2=(+1,+1)`；采样翻转为 `(168,94)=红`、`(180,76)=青`、`(185,76)=青`、`(156,76)=黑`、`(160,58)=黑`，与 `me-player` 运行 `K5_TargetMissing --frames 30` 逐像素一致）。
3. **步骤 3（按 `1` 次 `Ctrl+Z` 核验跨代际自动恢复绑定）**：聚焦 `Hierarchy` 或 `Scene` 按 **`1` 次 `Ctrl+Z`**。确认 `RemovedEntity::restore` 重生新代际实体 `E_new`（恢复原 `SceneRecordId(<stable_id>)`）并自动将 `chain.target` 重连为 `Entity { entity: E_new, stable_id: <stable_id> }`，`Slot_IkTarget_1` 恢复常态、`TargetMissing` 横幅与视口红标清零，骨骼**当帧重回竖直上举 `(+90.0000°, 0.0000°)`**（`(156,76)=红`、`(160,58)=青`）。再执行 `Ctrl+Y -> Ctrl+Z` 核验二次跨代际重连依然 100% 稳定。
4. **补充生命周期核验**：
   - **`TargetInactive`**：取消勾选 `IkTarget` 的 `Active` 复选框使 `SceneActive(false)`，当帧退回动画姿态 `(0°, +90°)`，槽位显示灰注 `(Inactive · Skipped)` 且 **`Console` `0` 告警**；重勾选当帧恢复上举。
   - **`Ctrl+D` 克隆重映射**：同父子树 `{H, T}` 按 `Ctrl+D` 时副本 `H'` 自动重绑新副本 `T'`（互不串扰）；仅单选 `H` 按 `Ctrl+D` 时共享存活外部目标 `T`；跨场景缺失外部目标时安全降级为 `Missing(id)`。
   - **上下游双端故障分界**：上游 `InvalidWeights.mscene.ron` 在 Editor 回退静态未变形矩形并挂起 `Fold_SpriteIk2D`（零次生 `InvalidJointId`），在 **`me-player` 非零退出码终止**；下游 `K5_TargetMissing.mscene.ron` 在 **`me-player` 以 `exit_code == 0` 正常回退 `AnimatedPose2D` 并输出 PNG**。

---

## 5. `K1 ~ K5` 双端夹具真值映射与实现后走查清单（`IK-UE-01 ~ IK-UE-14`）

### 5.1 标准 `320 × 180` 采样基准（对齐 [sprite-ik-2d.md](sprite-ik-2d.md) §5.1–§5.3）

- **画幅与正交映射**：`320 × 180` RGBA8 sRGB，纯黑清屏 `(0,0,0,255)`，正交相机 `(0,0,10)`，`orthographic_size = 4.5`（$1\text{ u} = 20\text{ px}$，$x_s = 160 + 20x,\; y_s = 90 - 20y$），`fixed_dt = 1/60 s`，角度／坐标容差 `<= 1e-4`，像素容差 `±1`（红 `=(255,0,0)`、青 `=(0,255,255)`、黄 `=(255,255,0)`、黑 `=(0,0,0)`）。
- **12 个双关节采样点**：`P_horiz_red(168,94)`、`P_rest_tip(192,95)`、`P_mid_45(190,78)`、`P_bent_tip(180,76)`、`P_ccw_outer(185,76)`、`P_cw_upper(156,76)`、`P_cw_tip(174,65)`、`P_up_tip(160,58)`、`P_up_over(160,36)`、`P_un_fold(175,90)`、`P_mir_red(152,94)`、`P_mir_tip(138,75)`；**三关节附加点**：`(168,94)`、`(180,80)`、`(180,56)`、`(194,70)`。

### 5.2 `IK-UE-01 ~ IK-UE-14` 全链路走查表（区分无窗口后台证据与独立桌面会话复验）

| 走查编号 | 对应夹具场景与帧号 | 可复现操作步骤 | 预期界面反馈（`Inspector` · `Scene 2D` · `Game / Player`）与定量像素／几何真值 | 验证方式分类 |
| :---: | :--- | :--- | :--- | :--- |
| **`IK-UE-01`** | `K1_ReachCcw.mscene.ron`（`F0`）<br/>`TwoJointArm.spriterig.ron` | 在无蒙皮实体挂载 `AddComp_SpriteIk2D` 并复查防重；点 `Btn_IkAddSpriteSkin2D` 绑 `TwoJointArm`（或点 `Btn_Skin2dAddIk2D`）；新增链选 `Mid = #2 Forearm`；点 `Btn_IkCreateTarget_1` 后 `Ctrl+Z`；加载 `K1_ReachCcw` 对账 `F0`。 | 已挂载显示 `"Already added"`；`U1..U3` 零次生告警；选 `#2 Forearm` 单笔自动推填 `Root=#1`、切 `LocalOffset([1,0])` 并置灰 `Joint` 钮；建点零跳变且 `Ctrl+Z` 同撤实体与绑定。`F0` `(0°,+90°)`，`P1=(1,0), P2=(1,1)`；RGB `(168,94)=红, (180,76)=青, (185,76)=青, (175,90)=红`，余 8 点**黑**。 | 后台无窗口回放 + `K1-ReachCcw-f0.png` |
| **`IK-UE-02`** | `K1_ReachCcw` vs `K1_ReachCw`（`F0`, `T=(1,1)`） | 在 `K1_ReachCcw` 点击 `Btn_IkFlipBend_1 ("⇄ Flip")` 切至 `CW`（记 `1` 笔 Undo），与 `K1_ReachCw` 对账后再按 `Ctrl+Z`。 | **态 S1**：肘点由 `(180,90)` 翻至 `(160,70)`，弯折弧由翠绿 `↺ CCW` 翻为天蓝 `↻ CW`。`CW` `(+90°,-90°)`；RGB `(156,76)=红, (174,65)=青`（`(180,76)` 接缝免判，余 9 点**黑**）。 | 后台无窗口回放 + `K1-ReachCw-f0.png` |
| **`IK-UE-03`** | `K1_ThreeJointFree` vs `K1_ThreeJointConstrained`（`F0`） | 对比 `constrain_effector_rotation` 开关前后 `#3 Tip` 朝向；在 `Scene 2D` 按住 `Shift` 拖动外圈 `scene_view::ik_rot_1` 验证 `15°` 吸附后回滚。 | 开启约束后外围显示 `R_rot = 22 px` 旋转环（不抢中心 `14×14 px` 平移）。共用 `(168,94)=红, (180,80)=青`；`Free` 局部角 `0°` **`(180,56)=黄, (194,70)=黑`**；`Constrained` 局部角 `-90°` **`(180,56)=黑, (194,70)=黄`**。 | 后台无窗口回放 + **独立桌面复验物理鼠标连续旋弧与 `Shift` 吸附** |
| **`IK-UE-04`** | `K2_OverReach.mscene.ron`（`F0` `(0,3)` · `F15` `(3,0)`） | Scrub `Tick 0` 与 `Tick 15`；在 `Scene 2D` 验证靶标 `Shift` 轴锁与 `Ctrl` 网格吸附。 | **态 S2**：$R_{\max}=2.0$ 亮琥珀实线环、末端止挡块、琥珀虚线牵引线与 **`+1.00 u`** 微章，骨长恒为 `1.00 u` 不拉伸。`F0` `(156,76)=红, (160,58)=青, (160,36)=黑`；`F15` `(168,94)=红, (192,95)=青, (175,90)=红`。 | 后台无窗口回放 + `K2-OverReach-*.png` |
| **`IK-UE-05`** | `K2_InnerFold`（`F0`, `UnequalLimb`）vs `K2_OverReach`（`F30`, `TwoJointArm`） | 在 `K2_InnerFold` 左键直接点拖红臂网格内部的 `scene_view::ik_target_1`；对比两场景在相同目标 `(0.2, 0)` 下的状态。 | P2a 100% 命中靶标不误选红臂；`UnequalLimb`（$R_{\min}=0.6$）呈 **态 S3** 珊瑚红死区环与 `Dead-Zone (−0.40 u)`，RGB `(168,94)=红, (175,90)=青`；`TwoJointArm`（$R_{\min}=0$）呈 **态 S1** 可达锐折 `(-84.2608°, +168.5217°)`。 | 后台无窗口回放 + `K2-InnerFold-f0.png` / `K2-SharpFold-f30.png` |
| **`IK-UE-06`** | `K3_Weight00 / 05 / 10.mscene.ron`（`F0` 及 `Weight05 F15`） | 核对三档权重 `F0` 读数与像素；将 `K3_Weight05` 推进至 `F15` 核验动态动画后置混合。 | `w=0` 标 `0.00 (0 ULP)`；`K3_Weight05` 呈 **态 S5**，同屏绘制淡青虚影骨（`F0: 0°`, `F15: +45°`）与亮蓝实线骨（`F0: +45°`, `F15: +67.5°`, `P2=(1.3827, 0.9239)`）及 `wrap_180` 扇线；`F0` `(190,78)=青`。 | 后台无窗口回放 + `K3-*.png` |
| **`IK-UE-07`** | `K4_MirrorFlipX` vs `K4_MirrorNegScaleX`（`F0`, `T=(-1,+1)`） | 对比 `flip_x=true` 与 `scale=(-1,1,1)` 两场景在 `PreserveAnatomy` 下的微章与像素；临时切 `WorldChirality` 后 `Ctrl+Z`。 | Inspector 显示 `Mirrored (σ = −1)`，$P_0$ 旁标 **`⇄ σ=−1 · Anat`**；两场景一致输出 `P1=(-1,0), P2=(-1,+1)`，RGB **`(152,94)=红, (138,75)=青`**，余 10 点全**黑**。 | 后台无窗口回放 + `K4-*.png` |
| **`IK-UE-08`** | `K5_TargetLifecycle`（`F15, F30, F30+Undo`）· `K5_TargetMissing`（`F30`） | 执行 §4.2 分步规程（`F15` 上举 $\to$ `F30` 删 `IkTarget` 回退动画 $\to$ 单次 `Ctrl+Z` 重连 $\to$ `Ctrl+Y/Z`）及 `TargetInactive`、`Ctrl+D` 克隆测试。 | 删目标当帧槽位显红 **`✖ Missing (#<stable_id>)`**、单条 `TargetMissing`、姿态回退 `(0°,+90°)`；`Ctrl+Z` 跨代际自动重连 `E_new`、清零错误并当帧恢复 `(+90°,0°)`；`TargetInactive` 零告警；子树克隆自闭环重绑 `T'`。 | 后台无窗口回放 + `K5-*.png` |
| **`IK-UE-09`** | `K5_TargetLifecycle` · `K3_Weight05`（拖拽取消与 `Play/Stop`） | 拖权重滑轨与视口靶标松手核对单笔 Undo；拖拽中途分别触发 `Esc`、窗口失焦、进 `Play`；聚焦 `Timeline 2D` 按 `Delete`；停于 `Tick 15` 进 `Play -> Pause -> Step -> Stop`。 | 中断均保证逐比特回滚、`undo_len + 0`、`scene_dirty` 不变、选中不丢；`Timeline` 按 `Delete` 不删场景实体；`Stop` 100% 恢复 §4.1 六要素与 `Tick 15` 预览姿态。 | 后台无窗口回放 + **独立桌面复验原生 `Alt+Tab` 失焦取消** |
| **`IK-UE-10`** | 多链冲突／退化注入 · `InvalidWeights.mscene.ron` vs `K5_TargetMissing` | 注入双链重叠关节、`LocalOffset=[0,0]` 与宿主 `scale.x=0` 验证修复钮；在双端运行 `InvalidWeights` 与 `K5_TargetMissing`。 | `OverlappingJointChain`、`ZeroLengthBone`、`DegenerateTransform` 各记 `1` 条去重 `WARN` 且零 `NaN`；`InvalidWeights` 在 Editor 静态回退并挂起 IK、在 **`me-player` 非零退出**；`K5_TargetMissing` 在 **`me-player` 退出码 `0` 正常回退动画**。 | 后台无窗口回放 |
| **`IK-UE-11`** | 全量 13 个 IK 场景 · 旧 `Bend.mscene.ron` · 历史 `MSCENE` 归档 | 在 `2 by 3` 开启 `Game` 顶栏 `Gizmos` 对比 `view_id: 0` 与 `view_id: 2`；核验排序、光照、像素相机、图集重烘焙与参数化 `N -> N+1`（`MSCENE{N+1:02}`）归档兼容。 | `game_view` 零辅助线泄漏且与 `me-player` 16 张 PNG 逐像素一致；加载 `v2..v{N}` / `MSCENE03..MSCENE{N:02}` 自动补 `sprite_ik_2d: None` 且 `scene_dirty == false`；旧 `Bend.mscene.ron` SHA-256 零改动且 `F0/F15/F30` 零回归。 | 后台无窗口回放 |
| **`IK-UE-12`** | `1600×900` · `1024×720` · `880×640`（`Inspector = 200 px`） | 在 `200 px` 极窄栏展开单链、单轴偏移、`✖ Missing (#<stable_id>)` 与诊断卡，检查几何盒模型、子节点 `"::"`、`corner_radius == 0.0` 及门禁脚本。 | 全部可交互控件 `width >= 20 px`、零重叠零截断、中心命中 100%；聚焦输入框期间完全屏蔽 `Q/W/E/R/T/F/Space/Delete`；`check-arch.py`（`controls.rs < 1000`）与 `check:asset-meta` 均退出 `0`。 | 后台无窗口门禁与几何断言 |
| **`IK-UE-13`** | `K1_ThreeJointFree` | 以鼠标或键盘选择 `From Tip`，按编号查找并换绑已有目标。 | 选择末端时建立整条链与同级目标。一次撤销移除两者，重做保持编号。搜索回车不能清空绑定。 | 编辑器离屏输入回放 |
| **`IK-UE-14`** | `K5_TargetLifecycle` 第 30 帧 | 新建目标并撤销，再把已有目标对齐到动画原姿势，检查重复点击、撤销和重做。 | 新目标在求解位置 `(0, 2)`。对齐已有目标后位置为 `(1, 1)`，+X 朝向为 `+90°`，实体与绑定不变。 | 编辑器离屏输入回放 |

### 5.3 无窗口复现产物与零残留自清理纪律

执行 [sprite-ik-2d.md](sprite-ik-2d.md) §5.4 复现规程时（`me-editor --nographics --verify-sprite-ik-2d <out>` + `me-player --project <dir> --scene <rel> --width 320 --height 180 --frames <N> --headless-capture <png>`，不向 `me-player` 混传 `--nographics`），所有临时离屏 UI 快照与 16 张对比帧统一写入 `tmp/docs-artifacts/testing-batches/sprite-ik-2d/<run_id>/`，验收结束后在脚本 `finally` 中自动清理临时工程与大图文件，仅保留精简文本回执；**严禁向 `docs/` 提交任何截图或 JSON，严禁复制 `target/` 或 `.pdb`**。
