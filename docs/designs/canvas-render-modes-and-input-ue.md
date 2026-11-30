# 进阶 Canvas 投影、旋转裁剪与输入交互 UE 规格书

- **任务编号**：`task_80f7e018`（路线图 Phase 2B）
- **上游系统规格**：[canvas-render-modes-and-input.md](canvas-render-modes-and-input.md)（`task_5fc516d7`）
- **关联界面基线**：[canvas-2d-editor-ue.md](canvas-2d-editor-ue.md) · [sprite-atlas-pixel-perfect-ue.md](sprite-atlas-pixel-perfect-ue.md) · [unity-editor-alignment.md](unity-editor-alignment.md)
- **本地交互示意图（存放于 `tmp/`，不入库）**：
  - 三模式检视器与相机绑定诊断图：`tmp/docs-artifacts/canvas-render-modes-and-input-ue/01-canvas-modes-inspector.svg`
  - Scene/Game 投影裁剪与非侵入提示图：`tmp/docs-artifacts/canvas-render-modes-and-input-ue/02-scene-game-projection-clip.svg`
  - 跨分辨率指针时序与 `200px` 窄窗图：`tmp/docs-artifacts/canvas-render-modes-and-input-ue/03-pointer-lifecycle-and-narrow.svg`

---

## 1. 设计范围、源码锚点与公共视觉约定

### 1.1 核心职责与兼容边界

本规格在不改变既有 `ScreenSpaceOverlay` 零旋转布局、像素吸附与首帧 HUD 行为的前提下，定义以下能力的编辑器与视口交互：
1. **三种画布模式无缝切换**：`ScreenSpaceOverlay`、`ScreenSpaceCamera`、`WorldSpace` 的字段显隐、无损参数保留与根 `Transform` / `RectTransform` / `CanvasScaler` 联动。
2. **相机绑定全生命周期**：本场景相机选取、改绑、解绑、拖拽绑定、缺失/失活/非出图相机诊断，以及“删除相机 + 撤销自动重连”原子交互。
3. **子节点平面旋转与多级有向裁剪**：非根 `RectTransform.rotation_degrees` 编辑、有向 `RectTool` 局部轴手柄、`UiImage.clip_children` 旋转/透视裁剪引导线。
4. **双视口预览与跨分辨率指针反馈**：Scene 编辑相机预览与 Game 出图相机合成隔离、非遮挡失效提示、Pixel-Perfect 留边命中规则，以及 `1600×900` / `1024×720` / `880×640`（含 `200px` 极窄 Inspector）离屏可核验布局。

### 1.2 源码模块落位（严守 `check-arch.py` 单文件 `<= 600` 行）

| 界面模块 | 现有文件锚点 | Phase 2B 扩展与文件拆分约束 |
| --- | --- | --- |
| 根 `Transform` 条件显隐 | `crates/me-editor/src/inspector_panel.rs` (`build_inspector:150`) | 当实体挂载 `UiCanvas { render_mode: WorldSpace, .. }` 时恢复显示可编辑 3D `Fold_Transform`；其余含 `RectTransform` 实体继续隐藏 `Fold_Transform`。 |
| 2D/Canvas 检视器表单 | `crates/me-editor/src/inspector_2d.rs` (`223` 行) | 扩展 `Fold_Canvas`（模式下拉、相机拾取、平面距离、World PPU、状态卡）、`Fold_Rect`（World 根宽高/Pivot 态、子节点 `Rotation Z`）与窄窗纵向叠放布局。 |
| 检视器动作与草稿提交 | `crates/me-editor/src/inspector_2d_actions.rs` (`366` 行) | 新增模式切换、相机绑定/解绑/定位、`PlaneDistance` / `WorldPpu` / `RectRotZ` 校验归一化及一键修复动作；若超 `550` 行则拆出 `canvas_binding_ui.rs`。 |
| 有向 `RectTool` 与视口辅助线 | `crates/me-editor/src/rect_tool.rs` (`345` 行) | 升级为 4 顶点有向多边形框（OBB）、沿局部旋转轴的 8 个缩放柄、外圈旋转柄、有向裁剪虚线框及 3D 视锥平面线框。 |
| Scene / Game 预览与状态条 | `crates/me-editor/src/canvas_preview.rs`、`viewport_tabs.rs`、`panels.rs` | `Scene` 用编辑相机投影 `WorldSpace`；`GameToolbar` 增加非遮挡 `GameCanvasDiagBtn`；`Hierarchy` 增加模式与异常微章。 |
| Play 指针与离屏自动化验收 | `crates/me-editor/src/game_input.rs`、**新建 `headless_canvas_modes.rs`** | 接入多模式 `CanvasRuntime` 物理像素采样与 Resize/Cancel 队列；新增 `--verify-canvas-render-modes` 独立文件，不膨胀原 `headless_canvas.rs`（`476` 行）。 |

### 1.3 视觉令牌与装饰节点约定

- 完整沿用 `theme_ext::pk`：主强调色 `pk::PINK (#F0507A)`、画布与锚点引导色 `pk::IC_CANVAS (#38BDF8)`、选中外框 `pk::RECT_OUTLINE (#FF8E26)`、警告 `pk::WARN (#F5A524)`、错误 `pk::ERR (#F04D58)`、成功 `pk::OK (#2FBF71)`。
- 所有新增按钮、拾取器、状态卡内的纯展示子节点名称**必须带 `"::"`**（如 `"CanvasCameraPickBtn::lbl"`、`"GameCanvasDiagBtn::ic"`），确保 `resolve_hit` 准确冒泡至交互父节点。

---

## 2. Inspector 模式切换、相机绑定与平面参数交互

### 2.1 三模式面板布局示意

```text
[A. Screen Space - Overlay]          [B. Screen Space - Camera]             [C. World Space]
(Fold_Transform 隐藏)                (Fold_Transform 隐藏)                  v Transform (3D Root Pose)
v Rect Transform                     v Rect Transform                         Position  [X -3] [Y 0] [Z 2]
  Driven by Screen Canvas & Scaler     Driven by Camera Projection Rect R     Rotation  [X 0 ] [Y 60] [Z 0]
  1920 × 1080 (Scale 0.67×)            1280 × 720 @ d = 1.0                   Scale     [X 1 ] [Y 1 ] [Z 1] [🔓]
v Canvas                             v Canvas                               v Rect Transform (World Plane)
  Render Mode   [Overlay        v]     Render Mode    [Camera          v]     World Size [W 200] [H 120] -> 2×1.2u
  [x] Pixel Perfect                    Render Camera  [🎥 MainCam (#1) v]     Pivot      [X 0.5] [Y 0.5]
  Sort Order    [0               ]                    [Select] [Unbind ✕]   v Canvas
v Canvas Scaler                        Plane Distance [1.0  ] (0.1..100)      Render Mode  [World Space      v]
  UI Scale Mode [Scale w/ Screen v]    [x] Pixel Perfect                      Event Camera [Auto (MainCam #1)v]
  Ref Res       [1920] [1080]          Sort Order     [0                ]     World PPU    [100.0             ]
  Match W ↔ H   [0.50            ]   v Canvas Scaler (Active on Rect R)       Sort Order   [0                 ]
                                                                            > Canvas Scaler (Ignored in World)
```

### 2.2 三种渲染模式字段状态全表

切换 `CanvasRenderModePickBtn`（`Screen Space - Overlay` / `Screen Space - Camera` / `World Space`）作为单笔 `Edit::Canvas` 事务提交，**底层序列化结构始终保留原 `camera_binding`、`plane_distance`、`world_pixels_per_unit`、`pixel_perfect`、`CanvasScaler` 与 `RectTransform` 数值**，来回切换模式不丢失已填草稿：

| 区域与控件节点 ID | `ScreenSpaceOverlay` | `ScreenSpaceCamera` | `WorldSpace` | 校验与事务行为 |
| --- | --- | --- | --- | --- |
| `Fold_Transform` (`Pos/Rot/Scale`) | **隐藏**（屏幕根忽略 TRS） | **隐藏**（屏幕根忽略 TRS） | **显示且可编辑**（决定世界平面 3D 位姿，平移落在根 `pivot`） | 沿用 `Scrub_Pos/Rot/Scale` 与 3D Gizmo 事务 |
| `Fold_Rect`（根画布实体上） | **只读摘要**：显示逻辑分辨率 `Lw × Lh` 与 `scale_factor` | **只读摘要**：显示相机投影框 `R` 求得的 `Lw × Lh` 与 `plane_distance` | **可编辑根平面**：仅开放 `CanvasEdit_RectWidth`、`CanvasEdit_RectHeight`（右侧实时显示 `W/PPU × H/PPU u`）与 `PivotX/Y`；隐藏锚点、`Pos X/Y` 与 `Rotation Z` | World 根要求 `W > 0, H > 0` 有限值；若从默认 Overlay（`stretch_rect` 的 `size_delta=[0,0]`）切到 World，保留 `[0,0]` 并高亮提示填写世界尺寸 |
| `CanvasRenderModePickBtn` | 显示 `Screen Space - Overlay` | 显示 `Screen Space - Camera` | 显示 `World Space` | `OpenMenu::CanvasPicker` 三选一，支持 `Ctrl+Z / Ctrl+Y` |
| `CanvasCameraPickBtn` | **隐藏**（运行时忽略绑定） | **必填显示**（标签 `Render Camera`） | **可选显示**（标签 `Event Camera`，`Unassigned` 显示 `Auto (Presented Camera)`） | 支持下拉点选同场景 `Camera3D` 或从 Hierarchy 拖入相机行 |
| `CanvasPingCameraBtn` / `CanvasClearCameraBtn` | 隐藏 | 绑定非 `Unassigned` 时显示 `[Select]` 与 `[✕]`（解绑回 `Unassigned`） | 绑定非 `Unassigned` 时显示 `[Select]` 与 `[✕]`（恢复自动跟随出图相机） | `Select` 在 Hierarchy 高亮相机；`✕` 写入解绑事务 |
| `CanvasEdit_PlaneDistance` | 隐藏 | **显示**（默认 `1.0`，右侧灰字提示绑定相机的 `(near .. far)` 开区间） | 隐藏 | 要求有限且严格 `near < d < far`；越界时保留草稿值并触发 `InvalidPlaneDistance` |
| `CanvasEdit_WorldPpu` | 隐藏 | 隐藏 | **显示**（标签 `World PPU`，默认 `100.0`） | 要求有限且 `> 0.0`；`<= 0` 输入拒绝覆盖或标红提示 |
| `CanvasPixelPerfectToggle` | **显示**（默认 `true`，仅轴对齐累积变换吸附整数边缘） | **显示**（默认 `true`，仅轴对齐节点吸附目标边缘） | **隐藏**（World 始终连续坐标投影） | 布尔翻转记入 `Edit::Canvas` |
| `CanvasEdit_CanvasSortOrder` | **显示**（`i32`，默认 `0`） | **显示**（`i32`，默认 `0`） | **显示**（`i32`，默认 `0`，先于根 pivot 深度比较） | 整数编辑记入 `Edit::Canvas` |
| `Fold_CanvasScaler` | **显示且生效** | **显示且生效**（按 `R` 映回物理尺寸求解） | **置灰说明行**：显示 `"Ignored in World Space (settings preserved)"`，收起子输入项 | 切回屏幕模式时原 `ScaleWithScreenSize / ConstantPixelSize` 参数原样恢复 |

### 2.3 相机选择、改绑、解绑与失效恢复矩阵

1. **相机下拉列表（`OpenMenu::CanvasPicker` -> `CanvasCameraPickBtn`）**：
   - 首项固定为 `CanvasPick_CanvasCameraPickBtn_none`：Camera 模式下文案为 `"None (Unassigned — Camera Required)"`，World 模式下文案为 `"None (Auto: Active Scene Camera)"`。
   - 分隔线下方按场景层级先序列出本场景所有带 `Camera3D` 的实体，每项展示**投影类型 + 启用态 + 是否当前 Game 出图相机 + 稳定记录 ID**（如 `🎥 MainCamera [Ortho · Active · Presenting] (#1)`、`🎥 AuxCam [Persp · Active · Not Presenting] (#7)`、`🎥 CutsceneCam [Inactive] (#12)`），超过 16 项复用 `CanvasPickerPrevious / Next` 翻页。
   - **允许保存未绑定或失效草稿**：任何未绑定/缺失/越界状态均**不阻断 `Ctrl+S` 场景保存**，便于美术与程序分步协作。

2. **六类绑定与几何失效的 Inspector 就地反馈（`CanvasStatusBanner`）**：

| 诊断码（对齐系统规格 2.1） | 触发条件 | 拾取器 / 字段视觉状态 | `CanvasStatusBanner` 文案与一键恢复按钮 | 解绑 / 删除 / 撤销恢复闭环 |
| --- | --- | --- | --- | --- |
| *(正常生效)* | Camera 绑定了当前出图相机且 `near < d < far`；或 World 绑定/自动匹配到当前出图相机且根几何有效 | 常态描边 `pk::INPUT_BORDER`，文字 `pk::HI` | 显示绿字摘要 `"✓ Rendering via '<CamName>' (#id)"` | 点击 `[✕]`（`CanvasClearCameraBtn`）：Camera 模式进入 `CameraRequired` 隐藏；World 模式切回 `Auto` 继续跟随出图相机 |
| `CameraRequired` | `ScreenSpaceCamera` 且 `camera_binding == Unassigned` | 描边 `pk::WARN`，前导 `⚠`，显示 `"None (Camera Required)"` | `"⚠ CameraRequired — Assign an active scene Camera; canvas is hidden."` + 按钮 `CanvasBindActiveCamBtn ("Bind Active Camera")`（当场景存在活动相机时可点） | 点击 `Bind Active Camera` 一键绑定当前出图相机并立即恢复预览与点击 |
| `NoPresentedSceneCamera` | `WorldSpace` 为 `Unassigned`，且场景无活动 `Camera3D`（当前仅剩兜底相机） | 描边 `pk::WARN`，显示 `"Auto (No Active Camera)"` | `"⚠ NoPresentedSceneCamera — No active scene Camera presenting Game view."` + 按钮 `GameCreateCam2DBtn ("+ Create 2D Camera")` | 新建或重新启用任一场景相机后当帧自动恢复绘制与命中 |
| `CameraMissing` | 绑定为 `Missing(id)` 或运行时目标句柄已被销毁 | **描边 `pk::ERR`（`#F04D58`）**，前导 `⊗`，显示 `"Missing Camera (ID #<id>)"` | `"⊗ CameraMissing — Camera #<id> was deleted or unresolved; canvas is hidden."` + `[Bind Active Camera]` + `[Clear to None]` | **原子删除与撤销恢复**：在编辑器删除某 `Camera3D` 实体时，将其销毁与受影响画布 `Entity(id) -> Missing(id)` 合并进**同一 `TransactionBatch`**；按 `Ctrl+Z` 恢复相机实体时自动重连回 `Entity(restored)`，无需手工重绑；按 `Ctrl+Y` 再次变为 `Missing(id)` |
| `CameraInactive` / `CameraComponentMissing` | 绑定的实体仍存在，但实体/祖先 `SceneActive(false)`、`Camera3D.active == false` 或移除了 `Camera3D` | 描边 `pk::WARN`，保留实体名显示 `"🎥 <Name> (#id · Inactive / No Camera)"` | `"⚠ CameraInactive (或 CameraComponentMissing) — Bound entity #<id> is not an active Camera."` + `CanvasPingCameraBtn ("Select Entity")` | **引用保留不丢失**：序列化与内存均保留 `Entity(id)`；用户点 `Select Entity` 重新勾选相机 `Active` 或补回 `Camera` 组件后即刻恢复 |
| `CameraNotPresented` | 绑定了另一个有效活动相机 `#B`，但当前 Game 视口实际由 `#A` 出图 | 描边 `pk::WARN`，显示 `"🎥 <CamB> (#id · Not Presenting)"` | `"⚠ CameraNotPresented — Game view is presented by '<CamA>'; canvas waits until '<CamB>' presents."` + `CanvasBindActiveCamBtn ("Rebind to <CamA>")` | 将 `#A` 停用使 `#B` 成为主出图相机，或点击 `Rebind to <CamA>` 即刻显示 |
| `InvalidPlaneDistance` / `InvalidCanvasTransform` / `InvalidProjection` | `d <= near` 或 `d >= far`；World 根 `size_delta <= 0`、`world_ppu <= 0` 或根 TRS 零缩放不可逆 | 对应输入框描边 `pk::ERR`（`#F04D58`） | 明确指出越界参数（如 `"⊗ InvalidPlaneDistance: 0.10 must be in (0.10, 100.0)"` 或 `"⊗ InvalidCanvasTransform: World Width & Height must be > 0"`） | 附带快捷修复按钮：`CanvasClampPlaneBtn ("Set d = 1.0")` 或 `CanvasFixWorldSizeBtn ("Set 200 × 120")`（均为可撤销场景事务） |

---

## 3. 子节点平面旋转、有向裁剪与层级交互

### 3.1 非根 `RectTransform` 的 `Rotation Z` 交互

1. **控件位置与节点 ID**：在所有非 `UiCanvas` 根节点的 `Fold_Rect` 面板底部（紧随 `Pivot` 行之后）新增一行 `RectRotZRow`：
   - 标签：`Rotation Z`（逆时针角度，绕当前节点局部 `pivot` 旋转）。
   - 输入框：`CanvasEdit_RectRotZ`（显示带度数的格式化值或纯数值 + `"°"` 单位，如 `45`），右侧配两枚 `24px` 快捷按钮 `RectRotResetBtn ("0°")` 与 `RectRotStep90Btn ("+90°")`。
2. **归一化与异常输入规则**：
   - 合法有限浮点数在确认提交（`Enter` 或焦点移出）时按 `[-180.0, 180.0)` 归一化写入 `RectTransform.rotation_degrees`（例如输入 `405` 落盘为 `45`，输入 `180` 落盘为 `-180`），记入 `TransactionBatch` 支持 `Ctrl+Z / Ctrl+Y`。
   - 输入无法解析的字符串或 `NaN / Inf` 时，保留用户草稿文本并将输入框描红，不覆盖原有效角度；若从损坏副本读入非有限子节点角度，仅隐藏该子树并在 Inspector 标示 `"⊗ Non-finite Rotation Z"`，不影响同画布其余兄弟节点。
3. **文本排版与像素吸附提示**：
   - 子节点挂载 `UiText` 时，自动换行宽度与九向对齐仍在节点**未旋转局部矩形** `s = (W, H)` 内计算并先按节点框裁切，再随节点仿射矩阵整体旋转投影。
   - 当所属屏幕画布开启 `Pixel Perfect` 且该节点累积旋转角非零（斜边）时，在 `Rotation Z` 下方显示浅灰说明 `"Rotated edges render with continuous coordinates"`。

### 3.2 `UiImage.clip_children` 多级有向裁剪交互

1. **普通容器与旋转裁剪**：勾选 `UiImgClipToggle ("Clip Children")` 后，节点自身的 `UiImage` / `UiText` 仍使用父级继承裁剪链，其**后代节点**叠加当前节点的局部有向四边裁剪（如 `OuterClip` 旋转 `45°` 再嵌套右移 `10px` 的 `InnerClip`，交集为真实有向凸多边形而非屏幕轴对齐 AABB）。
2. **`WorldSpace` 根画布裁剪约定**：World 根的 `RectTransform` 默认仅定义子级锚点参考空间，不裁剪超出根边界的子项；若作者需要在世界画布外框处硬裁剪子项，在根实体挂载 `UiImage`（可将颜色 Alpha 设为 `0` 并关闭 `Raycast Target`）并勾选 `Clip Children`，Inspector 在该行下显示 `"World root boundary clipping enabled"`。
3. **零尺寸裁剪警示**：当勾选了 `Clip Children` 但节点计算尺寸 `W == 0` 或 `H == 0` 时，在 `Fold_UiImage` 内显示黄色提示 `"⚠ Zero-size clip hides all descendants"`，提醒作者排查负 `size_delta` 或零宽高设置。

### 3.3 Hierarchy 多模式微章与嵌套规则

- `panels.rs::build_entity_row` 右侧微章按模式与诊断状态动态呈现：
  - 正常画布：`ScreenSpaceOverlay` → `"Overlay"`（非零排序附加 `:Ord`）；`ScreenSpaceCamera` → `"Cam"`；`WorldSpace` → `"World"`。
  - 失效画布：微章切换为醒目琥珀色/红色简码（`CameraRequired` → `"⚠ NoCam"`、`CameraMissing` → `"⊗ MissCam"`、`CameraInactive` → `"⚠ CamOff"`、`CameraNotPresented` → `"⚠ NotPres"`、`InvalidPlaneDistance` → `"⊗ Plane"`、`InvalidCanvasTransform` → `"⊗ BadTRS"`），让作者在场景树中一眼定位被隐藏的画布。
  - 旋转与裁剪子节点：开启 `clip_children` 且 `rotation_degrees != 0` 时微章显示 `"Clip·Rot"`（仅裁剪显示 `"Clip"`）。
- **嵌套 `UiCanvas` 与无 `RectTransform` 中间节点**：子级挂载 `UiCanvas` 时作为独立绘制根（拥有自身模式、`sorting_order` 与裁剪起点，仅继承场景祖先 `SceneActive`）；普通空 `GameObject`（仅含 `LocalTransform`）夹在 Canvas 与 UI 子节点之间时，Inspector 显示 `"Pass-through UI container (inherits parent Rect, Clip & Button)"`。

---

## 4. Scene / Game 视口预览、有向 `RectTool` 与指针反馈

```text
+--------------------------------------+  +------------------------------------------------+
| 🌐 Scene (2D / 3D Editor Camera)     |  | 🎮 Game  [1280×720 ▾] [⚠ 1 Canvas Hidden] [Stats]|
+--------------------------------------+  +------------------------------------------------+
|  🎥 MainCam (#1)                     |  |  合成序 (底 -> 顶) / 命中序 (顶 -> 底):          |
|    \ - - -> +------------------+     |  |  1. SolidColor / 3D URP                        |
|             | CameraCanvas d=1 |     |  |  2. 世界 Sprite (#FF0000)                      |
|             +------------------+     |  |  3. WorldSpace (sort_order, 远->近z, 先序)      |
|                                      |  |     WorldBack(z=0) -> WorldNear(z=2, 45°Clip)  |
|   🌐 WorldNear (Y=60°, z=+2)         |  |  4. ScreenSpaceCamera (#00FFFF)                |
|     ⬚ OuterClip (45° 橙色有向手柄框)  |  |  5. ScreenSpaceOverlay (#FF00FF)               |
|       :-- InnerClip (青色虚线裁剪交集)|  |                                                |
|       ● Pivot + 外延粉红旋转柄        |  |  * 失效画布在 RT 内 0 图元隐藏，绝不叠盖警告遮罩  |
+--------------------------------------+  +------------------------------------------------+
```

### 4.1 Scene 视口（`view_id: 0`）预览与有向 `RectTool`

1. **三模式在 Scene 中的投影分工**：
   - **`WorldSpace` 画布**：在 Scene `3D`（透视/等轴测）与 `2D`（正交）模式下均使用**独立的 Scene 编辑器相机**实时投影绘制其 3D 世界平面与子控件；即使 Game 侧因 `NoPresentedSceneCamera` 隐藏，Scene 仍正常展示内容以供搭建。选中 World 根时，切 `W / E / R` 显示标准 3D 变换轴操作 `LocalTransform`，切 `T`（`RectTool`）操作根平面 `World Size (W × H)`。
   - **`ScreenSpaceCamera` 画布**：当绑定相机有效时，Scene `3D` 在 `C = cam_pos + cam_fwd * plane_distance` 处绘制四边视锥截面框（`#38BDF8`）及连向相机原点的四条琥珀色虚线（`#E8A33D`），并将画布图元投影在该三维平面上；Scene `2D` 将其对齐至绑定相机的正交/投影布局框供 `RectTool` 直接选取编辑。
   - **失效画布的 Scene 辅助框**：当选中的 `Camera` 或 `World` 画布处于未绑定、缺失相机或零尺寸失效态时，Scene 在参考平面或根原点绘制琥珀/红色虚线外框与原因角标（如 `"⚠ CameraCanvas (Unassigned)"`），确保作者不会“选了节点却在视口完全找不到位置”。
2. **有向 `RectTool (T)` 交互契约（`rect_tool.rs`）**：
   - **有向四边形与局部轴手柄**：选中旋转子节点或倾斜 `WorldSpace` 子节点时，用 `project_local` 将局部四角投影到 Scene 屏幕，绘制 `1.5px #FF8E26` **有向四边轮廓**（严禁退化为水平外接矩形）；8 个 `6×6px` 白底青边手柄分布在有向四边中点与四角，拖拽任一手柄沿节点自身局部 `(u, v)` 轴修改 `size_delta` 与 `anchored_position`（`Shift` 锁定宽高比）。
   - **同一父空间逆投影平移**：拖拽内部平移时，将鼠标按下起点与当前屏幕点通过 `window_to_local` 逆投影到**父节点未旋转局部平面**，取两点差值叠加至初始 `anchored_position`（当射线近乎平行于倾斜 World 平面即 `|ray · normal| <= 1e-6` 时保持上一帧有效值不跳变）。
   - **局部 Z 轴旋转柄**：在选中框上边中点法向外延 `18px` 绘制粉红旋转圆柄（或将光标移至四角外侧 `9..15px` 环区），拖拽绕局部 `pivot` 连续更新 `rotation_degrees`（按住 `Shift` 按 `15°` 步进吸附），松开鼠标提交单笔撤销事务。
   - **有向裁剪链可视化**：若选中节点或其祖先存在激活的 `UiImage.clip_children`，沿每级裁剪框的真实变换顶点绘制 `1px #38BDF8` 虚线多边形，清晰呈现“橙色完整节点框”与“青色虚线实际可见裁剪区”的关系（例如直观看出 `(370, 320)` 虽在 AABB 内但落在 `45°` 斜边外）。

### 4.2 Game 视口（`view_id: 2`）合成、非遮挡诊断与输入反馈

1. **非侵入式失效提示（吸取 `task_fe2879b3` 审查经验的硬约束）**：
   - **严禁在 `game_view` 渲染目标 `T` 内叠绘编辑器警告框**：当任一 `ScreenSpaceCamera` 或 `WorldSpace` 画布发生 `CameraRequired / CameraMissing / CameraInactive / CameraNotPresented / InvalidPlaneDistance / InvalidCanvasTransform` 时，该画布在 `T` 内严格输出 `0` 个图元、`0` 个命中候选，使下层有效 `WorldCenter`、世界 `Sprite` 与上层 `OverlayCanvas` 100% 原样露出且像素纯净（保证 Editor `game_view` 与独立 `me-player` 离屏截图逐像素一致）。
   - **工具栏与统计浮层可定位反馈**：
     - 当存在 `>= 1` 个启用但因故障被隐藏的 `UiCanvas` 时，`GameToolbar` 在宽高比按钮右侧显示紧凑琥珀色胶囊按钮 `GameCanvasDiagBtn ("⚠ N Canvas Hidden")`；点击该按钮立即在 `Hierarchy` 选中首个故障画布并展开 `Inspector` 的 `CanvasStatusBanner`。
     - `GameStatsOverlay`（开启 `Stats` 时）展示：`Canvases: <active> (<Ov>/<Cam>/<Wld>) · <hidden> hidden`、`UI Primitives` 总数及 Play 态下的最近一次命中摘要。
     - `Console` 按 `(view_id, canvas_entity, binding, reason)` 去重：同一连续故障仅记录 **1 条**结构化 `WARN` 日志；修复恢复后再故障才记录新条目。
2. **与 Phase 2A `Pixel Perfect` 相机的留边交互反馈**：
   - 当主出图相机启用 `Pixel Perfect` 时，`WorldSpace` 与 `ScreenSpaceCamera` 严格限制在可见世界矩形 `V = R ∩ T` 内绘制与响应指针，点击 `V` 之外的世界黑边对这两类画布视为未命中；`ScreenSpaceOverlay` 继续铺满整个 `game_view` 内容槽 `T`（含世界黑边），点击世界黑边上的 Overlay 按钮正常触发；而 `game_view` 槽 `S` 之外的编辑器面板留边对全部三类画布均无响应。
3. **跨分辨率/DPI 指针状态机反馈**：
   - Play 未暂停且聚焦 `game_view` 时，按 `Overlay → Camera → World` 逆绘制序执行射线求交、逆仿射与有向 Clip 链检查（局部矩形左/上闭，右/下开）。
   - `interactable == false` 且 `raycast_target == true` 的按钮显示 `disabled_color` 并阻挡穿透；关闭视觉组件 `raycast_target` 后点击直达下层模式画布。
   - **动态捕获保持与中断取消**：左键按下捕获可交互按钮后，若窗口/内容槽平滑 Resize（非零面积），先重建新帧投影再解析 Release，落回同一按钮仍精确触发 1 次 `Click`；若中途发生槽尺寸归零（`0×0`）、相机解绑/失活、节点换根、上层新遮挡覆盖、按 `Esc`、切 `Pause` 或 `Stop`，立即触发 1 次 `Cancel` 复位按钮视觉为 `Normal`，后续松开左键绝不补发点击。

---

## 5. 窄窗与 `200px` 极窄面板自适应规则

布局与可访问性验收覆盖 **`1600×900`**、**`1024×720`**、**`880×640`** 三档窗口尺寸（含 `Default` 与 `2 by 3` 布局），以及将右侧 `Inspector` 拖窄至 **`200px` 逻辑宽度**：

| 逻辑宽度断点 | `Inspector`（`inspector_2d.rs`）布局行为 | `Scene` / `Game` 工具栏布局行为 |
| --- | --- | --- |
| **宽屏态**（窗口 `1600×900`，`Inspector >= 300px`） | 标准双栏属性行（`LABEL_W = 96px`）；`Render Camera` 行同排容纳 `[拾取框] [Select] [✕]`；`Plane Distance` 右侧同行显示 `(near..far)` 范围。 | `Scene` 左右悬浮条单排完整显示文字；`GameToolbar` 完整显示 `Display 1`、宽高比、`⚠ N Canvas Hidden`、`Maximize On Play`、`Mute Audio`、`Stats`、`Gizmos`。 |
| **紧凑态**（窗口 `1024×720`，`260px <= Inspector < 300px`） | `LABEL_W` 缩至 `72px`；`Select` 与 `✕` 缩为 `22×22px` 纯图标按钮（`ic::CROSSHAIR` / `ic::X`）；`(near..far)` 移至输入框下方辅助行。 | `Scene` 视口宽 `< 640px` 时复用既有 `compact` 图标化模式；`GameToolbar` 宽 `< 520px` 时隐藏静态 `Display 1`，`Maximize On Play` 缩为 `Max`。 |
| **极窄态**（窗口 `880×640`，或 **`200px <= Inspector < 260px`**） | 1) **标签上移叠放**：`Render Mode`、`Render Camera`、`Plane Distance`、`World PPU`、`Rotation Z`、`Anchor Preset` 的标签置于输入框正上方（高 `16px`），下方控件占满全宽（`iw - 20px`），右侧保留 `[⊕][✕]` 图标钮；<br/>2) **组合轴向拆行**：`World Size (W / H)`、`Pivot (X / Y)`、`Ref Resolution (X / Y)` 在 `< 220px` 时拆为每轴独立一行，确保负角度 `-179.5°` 与四位分辨率绝不截断；<br/>3) **多行错误卡**：`CanvasStatusBanner` 自动折行显示完整原因码与全宽修复按钮，`InspectorBody` 纵向滚轮可达全部字段。 | `Scene` 视口宽 `< left_w + right_w + 30` 时右侧 `SceneViewOverlay` 自动换至第二行（`y = 46px`）；`GameToolbar` 宽 `< 380px` 时 `GameCanvasDiagBtn` 缩为 `"⚠ N"` 短徽章，完整故障列表在 `Stats` 与 `Inspector` 可读；按 `Shift+Space` 可瞬时全屏最大化任一聚焦面板。 |

- **长名称省略与键盘焦点可达性**：窄窗下被 `ellipsis` 省略的长相机名或画布名，在鼠标悬停或键盘 `Tab` 聚焦该控件时，于底部 `StatusBar` 完整输出 `"Render Camera: MainCamera (#1 · Active · Orthographic)"`；按 `Tab / Shift+Tab` 可在模式下拉、相机拾取、解绑按钮、平面距离、旋转角度与修复按钮间顺序移动焦点（聚焦控件显示 `1px pk::PINK` 描边），按 `Esc` 依次取消编辑草稿、关闭下拉弹层或释放 Play 捕获。

---

## 6. 离屏可核验布局与后台走查步骤

实现阶段在同一 Git 提交的 Release 构建上，同时通过 **`me-editor --nographics --verify-canvas-render-modes <输出目录>`** 与 **`me-player --headless-capture / --simulate-click / --canvas-event-script`** 执行自动化离屏核验（复用 [上游规格第 5 章固定夹具与命令](canvas-render-modes-and-input.md#5-后台验收)），全部产物输出至 `tmp/docs-artifacts/testing-batches/canvas-render-modes/`（二阶段独立 UI 走查产物输出至 `tmp/docs-artifacts/task_80f7e018/`）。

### 6.1 后台走查执行步骤

1. **构建与哈希锁定**：执行 `cargo build --locked --release -p me-editor -p me-player`，记录两个可执行文件的 SHA-256、图形后端及固定夹具 `assets/canvas-render-modes/scenes/Main.mscene.ron` 的 `.meta` 字节内容。
2. **Editor 交互事务与离屏 UI 抓图（`--verify-canvas-render-modes`）**：
   - 在临时工程副本中通过正式 `UiTree` 控件命中（`Verification::click` / `pointer` / `handle_ime_commit`）模拟作者完整操作流，禁止直接绕过 UI 篡改组件字段（故障注入副本测试除外），并在每个关键状态保存完整编辑器 PNG 截图与控件 `computed_rect` 边界报告。
   - 依次在 `1600×900`（`2 by 3`）、`1024×720`（`Default`）、`880×640`（并将右侧分割条拖至 `Inspector` 宽 `200px`）三档分辨率下抓图，断言核心控件与错误按钮均处于 `InspectorBody` 可视/可滚区域内且无重叠越界。
3. **Player 双分辨率采样、缺失相机与事件脚本对照**：运行上游规格 5.3 节 PowerShell 脚本，逐点核对 `1280×720` 与 `1024×768` 共 14 处像素颜色与 `Canvas click:` 日志、`MissingCamera.mscene.ron` 回退结果、`resize-events.ron` 跨尺寸保留/零尺寸取消结果，以及既有 `--verify-canvas-editor` 零回归。

### 6.2 逐项走查验收检查表（`M1`–`M12`）

| 编号 | 模拟界面操作 / 输入场景 | 离屏通过判据（UI 布局 + 状态/日志 + 渲染像素） |
| --- | --- | --- |
| **M1** | **三模式无损切换与字段显隐**：在 Inspector 选中画布，依次切换 `Overlay → Camera → World → Camera → Overlay`。 | `Overlay` 与 `Camera` 隐藏 `Fold_Transform` 且根 `Fold_Rect` 只读；`World` 显示可编辑 `Fold_Transform` 与根 `World Size / Pivot` 且置灰 `Canvas Scaler`；切回 `Camera` 时原 `camera_binding` 与 `plane_distance` 完好保留，每次切换均可通过 `Ctrl+Z / Ctrl+Y` 往返。 |
| **M2** | **Overlay 转 World 零尺寸草稿提示**：新建默认 `Overlay` 画布（根 `size_delta=[0,0]`），切为 `World Space`，观察提示后点击 `CanvasFixWorldSizeBtn`（或输入 `200 × 120`）。 | 刚切入 `World` 时保留 `[0,0]` 草稿，`CanvasStatusBanner` 显示 `InvalidCanvasTransform` 明确提示填写正数宽高，Game 隐藏该根；点修复或输入 `200×120` 后告警消失、画面立即显示。 |
| **M3** | **相机选择、改绑与解绑恢复**：对 `CameraCanvas` 点击 `CanvasCameraPickBtn` 选 `None`，再点 `CanvasBindActiveCamBtn` 绑回 `MainCamera (#1)`；对 `WorldBack` 点击 `[✕]` 解绑为 `Auto`。 | `CameraCanvas` 解绑时隐藏并报 `CameraRequired`（`1` 条日志），重绑后恢复 `#00FFFF` 青色与点击；`WorldBack` 解绑后显示 `Auto (MainCamera #1)`，仍正常出图蓝色 `#0000FF` 并可命中。 |
| **M4** | **删除绑定相机与 `Ctrl+Z` 自动重连**：在 Hierarchy 选中被 `CameraCanvas` 绑定的 `MainCamera` 按 `Delete` 删除，截图核验后再按 `Ctrl+Z` 撤销，再按 `Ctrl+Y` 重做。 | 删除后 `CameraCanvas` 拾取框变红显示 `Missing Camera (ID #1)`（`CameraMissing`），按 `Ctrl+Z` 一次事务同时恢复 `MainCamera` 实体并将 `CameraCanvas` 自动重连回 `MainCamera (#1)` 恢复画面；`Ctrl+Y` 再次回到 `Missing`；保存重开 `.meta` 字节逐字不变。 |
| **M5** | **相机失活、非出图相机与平面距离越界**：1) 停用绑定相机 `active=false` 再启用；2) 改绑到第二个活动但未出图的 `AuxCam`；3) 将 `Plane Distance` 输入 `0.1`（等于 `near`）再恢复 `1.0`。 | 三种情况分别精确显示 `CameraInactive`、`CameraNotPresented`、`InvalidPlaneDistance` 原因码与对应快捷修复入口，停用期间保留原相机引用不丢失，同视图 `OverlayCanvas` 全程正常显示可点，每种连续故障 Console 仅记 `1` 次。 |
| **M6** | **子节点旋转编辑、归一化与有向 `RectTool`**：选中 `OuterClip`，在 `CanvasEdit_RectRotZ` 输入 `0` → 撤销 → 重做 → 输入 `405`；在 Scene 视口用 `RectTool` 拖拽旋转节点手柄后撤销。 | 输入 `405` 归一化保存为 `45.0°`；Scene 截图可见 `OuterClip` 橙色有向 45° 四边形轮廓、局部轴向 8 手柄与 `InnerClip` 青色虚线裁剪框；`RectTool` 拖拽无轴向漂移且单次 `Ctrl+Z` 精确还原。 |
| **M7** | **四层合成、远近深度与有向多层裁剪命中**：在 Play 模式及 Player 下分别测试 `1280×720` 与 `1024×768` 的 7 组固定坐标，并临时改 `WorldBack.sorting_order = 1` 验证跨深度排序。 | 7 组采样点 RGB 与 `OverlayButton / CameraButton / CenterButton / 无命中 / NearButton / BackButton` 点击结果 100% 匹配规格表；`(370,320)` 与 `(340,330)` 准确排除在旋转/内层 Clip 之外而命中底层蓝色 `BackButton`；改 `sorting_order=1` 后 `WorldBack` 盖过 `WorldNear`。 |
| **M8** | **禁用阻挡 vs 关闭 Raycast 穿透**：在 Play 态先将 `OverlayButton.interactable` 设为 `false` 点击中心 `(640,360)`；再关闭其 `UiImage.raycast_target = false` 点击 `(640,360)`。 | 禁用态点击中心 `0` 次触发（阻挡底层 `CameraButton`）；关闭 `raycast_target` 后同一中心点点击精确穿透触发 1 次 `CameraButton`；`Stop` 后全部属性与计数还原至编辑快照。 |
| **M9** | **高 DPI 偏移槽、跨尺寸按压保持与零尺寸/暂停取消**：模拟 `S=(120,70,1024,768), T=1280×960, DPI=2` 点击逻辑点 `(336,227)`；执行 `Press → Resize(1024×768) → Release` 与 `Press → Resize(0×0) → Resize → Release` 及按压中切 `Pause` / 断相机。 | 高 DPI 逻辑点准确换算命中 `CameraButton`（局部 `x=20`），槽外点击无命中；平滑 Resize 释放触发 `1` 次 Click；零尺寸、`Pause`、`Esc`、失焦或断相机立即触发 `Cancel`，后续释放 `0` 次误触发。 |
| **M10** | **透视相机、近平面斜切与 Pixel-Perfect 留边对照**：1) 切透视相机验证 `(265,360)` 命中 `NearButton` 且近平面斜交 World 根保留可见右半；2) 开启 `Pixel Perfect (320×180, PPU 32)` 在 `1024×768` 点击黑边 `(8,8)` 与在 `240×135` 小窗核验中心。 | 近平面斜交根不整块消失，`(700,360)` 可见可点、`(580,360)` 被近裁面剔除；`1024×768` 世界黑边 `(8,8)` 仅命中 `Overlay` 按钮而不命中 `Camera/World`；`240×135` 下 `R=(-40,-23,320,180)` 居中裁切正确。 |
| **M11** | **非遮挡失效提示核验**：加载 `MissingCamera.mscene.ron`（`CameraCanvas` 为 `Missing(999)`）抓取 Editor `GamePane` 与 Player `missing.png`。 | `GameToolbar` 显示 `⚠ 1 Canvas Hidden` 胶囊且 `warning_rect` 位于 `game_view` 之外，`game_view` 中心 `(680,360)` 完整露出底层黄色 `#FFFF00` 并命中 `CenterButton`，与 Player 输出像素一致。 |
| **M12** | **窄窗与 `200px` 极窄 Inspector 走查**：抓取 `1600×900`、`1024×720`、`880×640` 及 `200px` 宽 `Inspector` 截图，模拟 `Tab` 焦点遍历与滚轮滚动。 | 任何断点下 `TitleBar`、`Scene` 左右浮条、`GameToolbar` 均无控件互相压盖；`200px` 宽下标签自动上移、错误原因与修复按钮折行完整可读、焦点描边在可视区内、纵向滚动可达底部全部控件。 |
