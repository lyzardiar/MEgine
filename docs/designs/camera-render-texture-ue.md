# 相机目标绑定、Canvas 渲染纹理取样与预览 UE 规范

- **任务编号**：`task_3a5b659c`（前置界面 UE 设计与实现后走查基准）
- **正式系统规格**：[camera-render-texture.md](camera-render-texture.md)（`task_2a30922d`，提交基线 `1666093`）
- **关联界面与管线基线**：[canvas-render-modes-and-input.md](canvas-render-modes-and-input.md) · [sprite-atlas-pixel-perfect-ue.md](sprite-atlas-pixel-perfect-ue.md) · [frame-debugger.md](frame-debugger.md) · [prefab-instance-overrides.md](prefab-instance-overrides.md)
- **源码衔接锚点**：[inspector_panel.rs](../../crates/me-editor/src/inspector_panel.rs) · [inspector_2d.rs](../../crates/me-editor/src/inspector_2d.rs) · [canvas_binding_ui.rs](../../crates/me-editor/src/canvas_binding_ui.rs) · [sprite_atlas_ui.rs](../../crates/me-editor/src/sprite_atlas_ui.rs) · [compositor.rs](../../crates/me-editor/src/compositor.rs) · [check-arch.py](../../scripts/check-arch.py) · [check-frost-asset-meta.py](../../scripts/check-frost-asset-meta.py)

---

## 0. 视觉令牌、模块门禁切分与视口隔离铁律

### 0.1 模块行数门禁切分（严守单文件 `<= 600` 行与禁改文件红线）

当前 `crates/me-render/src/textures.rs`（`870` 行）与 `crates/me-editor/src/controls.rs`（`999` 行）已超软上限，实现期**严禁向该二文件追加净行数**。编辑器侧界面、动作与无窗口验收按表 0-1 拆分模块：

| 模块路径 | 行数预算 | 核心职责边界 |
| :--- | :---: | :--- |
| `crates/me-editor/src/render_texture_ui.rs`（新增） | `<= 340` 行 | 使用共享预览视口常量 `RT_PREVIEW_VIEW_ID = 10`；构建 `.rendertexture.ron` 资产面板 `RenderTextureInspector`、`Fold_Camera` 内的 `Target Texture` 绑定与角色反馈区、`Fold_UiImage` 内的 `Render Texture` 采样与底层 Sprite 保留区及 `200 px` 窄栏折行。 |
| `crates/me-editor/src/render_texture_actions.rs`（新增） | `<= 320` 行 | 处理 `AssetCreate_RenderTexture` 成对创建（`.rendertexture.ron` + `.meta`）、资产草稿校验与 `[Apply]`／`[Revert]`、`RtAssetPickerPopup` 搜索弹层、Project 拖拽绑定／拒绝拦截、一键解绑与单事务 `CanvasComponentEdit` 提交。 |
| `crates/me-editor/src/inspector_panel.rs`（微调） | `<= 405` 行 | 在资产分支将 `*.rendertexture.ron` 路由至 `render_texture_ui::build_asset`；在 `Fold_Camera` 接入 `Target Texture` 块与离屏角色标题切换。 |
| `crates/me-editor/src/inspector_2d.rs`（微调） | `<= 550` 行 | 在 `Fold_UiImage` 顶部接入 `Render Texture` 采样块与底层 `Source Image` 受保护只读态；在 `camera_fields` 允许活动获胜辅助相机按 `[w_eff, h_eff]` 展示 `Pixel Perfect 2D` 倍率读数。 |
| `crates/me-editor/src/compositor.rs`（微调） | `<= 330` 行 | 每编辑器帧仅执行 **1 次**阶段 1 离屏生产发布 `sampled_tex`，供 `Scene (0)`、`Game (2)`、`FrameDebugger (6)` 与 `RT_PREVIEW_VIEW_ID (10)` 共享采样。Tile Inspector 使用独立视口 `7`。 |
| `crates/me-editor/src/headless_render_texture/`（新增） | 单文件 `<= 420` 行 | 承载 `--nographics --verify-camera-render-texture <out_dir>` 的创建、绑定、解绑恢复、Resize、`200 px` 窄栏几何及双夹具全探针自动化走查。 |

### 0.2 状态与诊断视觉色彩令牌

| 运行／编辑状态 | 色彩令牌／sRGB 真值 | 适用控件与视口反馈图元 |
| :--- | :--- | :--- |
| **`S3: LiveProduced`（正常离屏生产／采样）** | `pk::OK` / `#57E389` | 获胜辅助相机状态条、`UiImage` 实时采样状态条、Project 合法 `.rendertexture.ron` 拖放悬停描边。 |
| **辅助相机专属角色标识** | `pk::IC_CAMERA` / `#38BDF8` | `Offscreen Producer` 角色徽章、Frame Debugger `AuxCameraPass:<name>` 分组标记、内接比例提示。 |
| **警戒／竞争落选／设备钳制／反馈环截断（`S4`）** | `pk::WARN` `#F5A524` | `DuplicateRenderTextureProducer`、`AuxiliaryCameraLimitExceeded`、`RenderTextureClampedToDeviceLimit`、`has_depth == false` 3D 跳过提示及 `RenderTextureFeedbackLoop` 告警横幅。 |
| **错误／失效目标（`S1`）／越界输入／显存超限** | `pk::ERR` `#F04D58` | `MissingRenderTexture` 红框槽位、宽高越出 `1..=4096` 或重名输入红框、`RenderTextureVramBudgetExceeded` 错误条、非法资产拖放拒绝框。 |
| **Editor 缺图棋盘格（`S1: MissingSprite`）** | 边框 `(255, 0, 255)`；深蓝底 `(15, 25, 45)` 上偶格 `(237, 5, 238)`、奇格 `(56, 5, 58)` | Editor `Scene / Game` 中 `UiImage` 绑定缺失或损坏 `RenderTexture` 时的显式故障图案（严禁静默回退底层 Sprite）。 |
| **`S4: CycleTruncated` 阶段 1 回边截断块** | 不透明纯黑 `(0, 0, 0, 255) * effective_alpha` | 阶段 1 离屏 Pass 中命中 `ActiveWriteStack` 的成环 `UiImage` 替换色块（零 WGPU 冲突、零镜廊残影）。 |
| **`S2: IdleCleared` 空闲清屏态** | 透明黑 `(0, 0, 0, 0)` | 无活动获胜生产者时 `sampled_tex` 单次清屏值（`UiImage` 完全透出底层背景，预览窗透出暗色背景棋盘格）。 |

### 0.3 自绘 UI 与主副画面隔离三条强制铁律

1. **装饰子节点 `"::"` 命中冒泡铁律**：拾取按钮、预设按钮、复选框与状态条内部所有文本／图标子节点 ID 必须包含 `"::"`（如 `"CamTargetTexPickBtn::label"`、`"UiImgRtPickBtn::icon"`），确保指针点击准确冒泡至父级交互控件。
2. **预览视口描边与留白框显式 `corner_radius: 0.0`**：`RtLivePreview`（`view_id: 10`）、`CamOffscreenPreview`、信箱留边指示框与像素级内接外框必须显式声明 `corner_radius: 0.0`，避免默认圆角裁切边缘纹素（如 `P1-10`、`P1-11` 边界探针）。
3. **主副镜头原型与覆盖层绝对隔离铁律**：
   - 凡挂载 `CameraTargetTexture` 的实体（即便引用为空 `Unbound`、资产缺失或竞争落选）永不进入主屏 `ExtractedScene.active_camera`；
   - 阶段 1 辅助相机离屏渲染**严禁执行 `EditorOverlayRenderer`**（零网格、零碰撞／关节线框、零选框 Gizmo、零 `hidden_entities` 隐藏），且**严禁混入任何 `ScreenSpaceOverlay` 画布或主相机专属画布**。

---

## 1. 命名渲染纹理资产创建、尺寸调整（Resize）与预览面板

### 1.1 创建入口与零空闲显存反馈

在顶栏 `Assets > Create > Rendering > Render Texture` 与 Project 面板右键菜单 `Create > Rendering > Render Texture` 注册固定动作 `AssetCreate_RenderTexture`（Play 模式下置灰提示 `"Read-only while playing"`）：

1. **成对原子生成**：在当前焦点目录生成全工程唯一命名的 `<UniqueName>.rendertexture.ron`（默认 `schema_version: 1, name: "<UniqueName>", width: 256, height: 256, filter_mode: Linear, has_depth: true`）与配对 `schema_version: 2, importer: RenderTexture` 的 `.rendertexture.ron.meta` 侧车，自动刷新 `RenderTextureAssetIndex` 并在 Inspector 聚焦打开该资产。
2. **零空闲预占提示**：新建或未被当前场景活动生产者／可见消费者引用的 `.rendertexture.ron` 保持 **`0 B` GPU 显存与 `0` 个 Bindless 槽位占用**，面板状态栏明确展示 `"Unreferenced · 0 B VRAM allocated (on-demand allocation)"`。

### 1.2 `RenderTextureInspector` 布局、尺寸校验与实时预览

选中任意 `*.rendertexture.ron` 时，Inspector 切换为草稿受控面板 `RenderTextureInspector`（复用 `sprite_atlas_ui.rs` 的 `applied / author` 草稿模式，未点 `[Apply]` 前不改写磁盘文件）：

```text
🖼 MiniMap256.rendertexture.ron (RtAssetTitle)
   assets/camera-render-texture/MiniMap256.rendertexture.ron · GUID: 8f2c…
──────────────────────────────────────────────────────────────────────────
  Logical Name            [ MiniMap256                                  ]
  Width (px)              [ 256                                         ]
  Height (px)             [ 256                                         ]
  Quick Presets           [128]  [256]  [512]  [1024]  [2048]
  Filter Mode             [ Nearest (Point)                           ▾ ]
  Depth Buffer            [ ] Depth32Float (3D + 2D)
  VRAM Estimate           512.0 KiB (2 × Rgba8UnormSrgb, 2D Only)
                          Pool: 1.25 / 256.0 MiB · 2 / 64 active slots
  [ Revert ]              [ Apply ]
──────────────────────────────────────────────────────────────────────────
  Live Status             ● Live · Producer: AuxCam (#12) · 256 × 256 px · Slot #19
  Preview Tools           [ Fit ]  [ 1:1 ]
  ┌─────────────────────────────────────────────────────────────────────┐
  │                    RtLivePreview (view_id = 10)                     │
  │            正立直通采样 sampled_tex (flip_y = false, 暗棋盘格底)      │
  └─────────────────────────────────────────────────────────────────────┘
```

| 字段／控件 | 固定控件 ID | 合法值域与默认值 | 校验反馈、设备钳制与同帧 Resize 同步行为 |
| :--- | :--- | :--- | :--- |
| `Logical Name` | `CanvasEdit_RtName` | `trim()` 后非空、`<= 128` 字节、无控制字符、工程内大小写敏感唯一 | 为空、超长或与其它 `.rendertexture.ron` 的 `name` 冲突时描红框 `pk::ERR`，下方显示 `RtNameError`（如 `"Duplicate RenderTexture name '<name>' in project"`）并禁用 `[Apply]`。 |
| `Width (px)`<br/>`Height (px)` | `CanvasEdit_RtWidth`<br/>`CanvasEdit_RtHeight`<br/>`RtPreset_128..2048` | 正整数闭区间 **`1..=4096`**（默认 `256`，支持 `512 × 256` 等任意非 2 次幂矩形） | • 输入 `0`、负数、小数、非数字或 `>= 4097` 时描红框 `pk::ERR`，行下定位显示 `RtSizeError`：`"Width and Height require integers from 1 to 4096 px."`，禁用 `[Apply]`。<br/>• 任一轴 `> 2048` 时显示琥珀提示 `"Exceeds recommended 2048 px · check WebGPU/Android 128 MiB pool limit"`。<br/>• **设备上限向下钳制**：当请求值超出当前 GPU `max_texture_dimension_2d`（$L_{\text{dev}}$）时，保留作者磁盘值不覆写，展示琥珀横幅 `RtDeviceClampWarn`：`"Clamped to GPU limit: effective <w_eff> × <h_eff> px (authored <w_req> × <h_req> preserved)"`（单次去重 `RenderTextureClampedToDeviceLimit`）。 |
| `Filter Mode` | `RtFilterPickBtn` | `Linear`（默认）\| `Nearest` | `Linear` 启用半纹素内缩防边缘溢色；`Nearest` 走整数纹素精确读取（像素风小地图／UI 专用）。 |
| `Depth Buffer` | `RtDepthToggle` | `true`（默认）\| `false` | 实时更新 `RtVramSummary`：精确按 $4 \cdot w_{\text{eff}} \cdot h_{\text{eff}} \cdot (2 + [\text{has\_depth}])$ 计算双颜色纹理＋可选 `Depth32Float` 字节数及全局池配额（桌面 `256 MiB`／移动与 Web `128 MiB`，最多 `64` 实例；超限显示红字 `RenderTextureVramBudgetExceeded`）。 |
| `[Revert]` / `[Apply]` | `RtRevertBtn`<br/>`RtApplyBtn` | `Edit` 态可用；`Play` 态禁用写盘 | • `[Revert]` 丢弃未保存草稿还原为磁盘已应用值。<br/>• `[Apply]` 原子写回 `.rendertexture.ron`，**同帧触发 S1 $\to$ S5 管线**：就地 `replace_external(slot)` 替换驻留纹理（`slot` 不变）、同帧刷新 `C_aux` 宽高比 $w_{\text{eff}} / h_{\text{eff}}$ 与消费端 `UiImage` `preserve_aspect` 内接矩形，零黑帧闪烁。<br/>• **Play 态保护**：Play 期间置灰 `[Apply]` 并显示 `"Asset file is read-only while playing"`；若脚本调用 `resizeRenderTexture` 产生运行期尺寸覆写，状态栏实时对比显示 `"Runtime Override: <w_eff> × <h_eff> px (Asset: <w_asset> × <h_asset> px · reverts on Stop)"`。 |
| 实时预览视口 | `RtLivePreview`（`view_id = 10`）<br/>`RtPreviewFitBtn` / `RtPreviewOneToOneBtn` | `Fit`（居中内接默认）\| `1:1`（原大居中裁剪／滚轮缩放） | 直接复用当帧阶段 1 已发布的 `sampled_tex`（正立 UV `[0,0,1,1]`，绝不重复跑第 2 次离屏渲染）；背景铺设 `8 × 8 px` 暗灰棋盘格以直观区分 `clear_color.a == 0` 透明立绘与 `S2: IdleCleared` 透明黑态。 |

---

## 2. 辅助相机 `Target Texture` 绑定、主副隔离与失效／竞争诊断

### 2.1 `Fold_Camera` 目标绑定与角色切换契约

为严格落实上游规格 [camera-render-texture.md](camera-render-texture.md) §1.4“实体是否挂载 `CameraTargetTexture` 构成主屏相机与辅助相机的唯一原型分界线”，`Fold_Camera`（`InspCamBody`）区分**清空纹理引用（保持辅助相机待命）**与**切回主屏显示（移除 `CameraTargetTexture` 组件）**两类显式操作：

```text
▾ 📹 Camera (Fold_Camera)                                                   ⋮
  [● Offscreen Producer -> MiniMap256 (256 × 256 px)]        (CamRoleBadge::lbl)
  Offscreen Active        [✓]                                (CamActiveToggle)
  Background              [ ■ rgba(10, 60, 30, 255)        ] (OpenColor_Camera)
  Projection              [ Orthographic                 ▾ ] (CamProjPickBtn)
  Clear Flags             [ Solid Color                  ▾ ] (CamClearFlagsPickBtn)
  Target Texture          [ 🎯 MiniMap256 (256×256)      ▾ ] [Locate] [✕] [Main]
  Size                    [ 4.0                            ] (CamOrthoSize)
  ▸ Pixel Perfect 2D                                         (Fold_PixelPerfect2D)
  Near Clip               [====●===========================] 0.10
  Far Clip                [==============●=================] 100.0
  Status                  ● Active Offscreen Producer · AuxCameraPass:MiniMap256
  ▸ Offscreen Preview (140 px)                               (Fold_CamRtPreview)
```

| 交互动作 | 固定控件 ID / 菜单项 | 组件编辑（`CanvasComponentEdit`）与原型隔离效果 | 单步 `Undo` 保证 |
| :--- | :--- | :--- | :--- |
| **首次绑定或改绑 RT** | `CamTargetTexPickBtn` 选择 `.rendertexture.ron` 或从 Project 拖入 | 写入 `Some(CameraTargetTexture { target_guid: Some(guid), target_path: rel_path })`；该相机立即退出主屏候选池（`Without<CameraTargetTexture>`），转入阶段 1 离屏候选池。 | `1` 条 `"Bind Camera Target Texture"` 事务；`Ctrl+Z` 一步退回原主屏或原 RT 状态。 |
| **清空 RT 引用但保留辅助身份** | 右侧 `[✕]`（`CamUnbindRtRefBtn`）或弹层选 `None (Offscreen Standby)`（`RtPick_Unbound`） | 写入 `Some(CameraTargetTexture { target_guid: None, target_path: String::new() })`（状态 `S0: Unbound`）。**相机仍保有 `CameraTargetTexture` 组件，绝不回退抢占主屏 `Main Display`！** 原目标 RT 若无其它生产者当帧清屏为透明黑 `[0,0,0,0]`。 | `1` 条 `"Unbind Camera Target Texture"` 事务；`Ctrl+Z` 立即恢复原 RT 绑定与实时出图。 |
| **切回主屏相机（移除目标组件）** | 右侧 `[Main]`（`CamRemoveTargetCompBtn`）、`CompMenu_Camera` 的 `Switch to Main Display` 或弹层选 `Main Display (No Target Texture)`（`RtPick_MainDisplay`） | 写入 `CameraTargetTexture(None)` 移除该组件，顶栏复选框标签由 `"Offscreen Active"` 恢复为 `"Main Active"`，重新参与主屏相机裁决。 | `1` 条 `"Switch Camera to Main Display"` 事务；`Ctrl+Z` 一步恢复离屏辅助相机。 |
| **Project 拖拽校验** | 拖资产悬停至 `CamTargetTexPickBtn` | 合法 `.rendertexture.ron` 描翠绿框 `#57E389`；拖入 `.png`、`.mat.ron` 等非渲染纹理资产描红框 `pk::ERR`，显示 `"Target Texture requires a .rendertexture.ron asset"`，松手 **`0` 事务**。 | 拒绝态零历史污染。 |

### 2.2 辅助相机诊断横幅与跨系统联动矩阵（`CamRtStatusBanner`）

| 场景状态／异常条件 | 槽位外观与 `CamRtStatusBanner` 文案 | 快捷恢复操作与主副隔离表现 |
| :--- | :--- | :--- |
| **1. 获胜离屏生产（`S3: LiveProduced`）** | 正常描边，`● Active Offscreen Producer · AuxCameraPass:<name> (<w_eff>×<h_eff>)`（`pk::OK`） | 展开 `Fold_CamRtPreview` 可直接预览纯净离屏帧（零 Gizmo 污染）；若挂载 `PixelPerfectCamera2D`，`CamPixelStatus` 正常按 `[w_eff, h_eff]` 显示整数倍率（不报非主相机警告）。 |
| **2. 同目标多生产者落选（`DuplicateRenderTextureProducer`）** | 琥珀图标，`⚠ Standby · <WinnerCam> (#<id>) wins production for <RT Name> (Hierarchy order)`（`pk::WARN`） | 跳过离屏 Pass，单次去重告警；提供 **`[Select Winner]`（`CamSelectWinnerBtn`）** 一键选中获胜相机。 |
| **3. 异目标超出单生产者上限（`AuxiliaryCameraLimitExceeded`）** | 琥珀图标，`⚠ Standby (Limit: 1 active offscreen camera) · <WinnerCam> is active; <RT Name> is IdleCleared [0,0,0,0]`（`pk::WARN`） | 落选目标纹理保持透明黑 `[0,0,0,0]`；停用或排后前序相机后，本相机同帧自动接管生产并重武装告警锁。 |
| **4. 目标资产缺失／损坏／身份冲突（`S1: InvalidTarget`，P0/P2/P4/P5）** | 红框 `pk::ERR` `✖ Missing (<Label>)` + 红字 `"MissingRenderTexture · Stage 1 skipped; AuxCam stays isolated from Main Display. Player startup/build will fail."` | **严禁回退抢占主屏相机**；提供 **`[Rebind…]`**（打开拾取弹层）与 **`[Clear Ref]`（`CamUnbindRtRefBtn`）**。 |
| **5. `has_depth == false` 遇 3D 内容** | 琥珀提示 `"Target RT disables Depth32Float · Skybox & 3D Meshes skipped (2D + Solid Clear only)"` | 单次去重 `WARN`，提供 **`[Inspect RT]`（`CamPingRtBtn`）** 跳转开启 `Depth Buffer`。 |
| **6. 主屏 `UiCanvas` 误绑辅助相机** | 在 `Fold_Canvas` 的 `CanvasStatusBanner` 显示 `CameraNotPresented`：`"Assigned camera targets a RenderTexture (or is inactive offscreen)."` | 若 `ScreenSpaceCamera` 画布绑定到**活动获胜** `C_aux`，则静默路由至阶段 1 离屏渲染（零警告）；若绑到落选／失活辅助相机，提供 `[Bind Active Camera]` 切回主相机。 |

---

## 3. Canvas `UiImage` 取样、既有 Sprite 无损保留反馈与反馈环诊断

### 3.1 切换采样源时底层既有 Sprite 的无损保留与恢复视觉规范

严格对齐上游规格 [camera-render-texture.md](camera-render-texture.md) §3.3 双通道仲裁契约，`Fold_UiImage` 在 `Source Image` 上方新增 **`Render Texture`** 优先采样槽，并对被覆盖的既有 `Sprite` 配置提供显式“已保护锁定、随时可恢复”反馈：

```text
【态 A：未绑定 Render Texture（默认普通 Sprite / 九宫格模式）】
▾ 🖼 UI Image (Fold_UiImage)
  Render Texture          [ None (Use Source Image)              ▾ ]
  Source Image            [ PanelFrame.png / Border #1           ▾ ] [Locate]
  Draw Mode               [ Sliced                               ▾ ]
  Color                   [ ■ rgba(255, 255, 255, 255)             ]
  Corner Radius           [ 0                                      ]
  Raycast Target          [✓]
  Clip Children           [ ]

【态 B：绑定 Render Texture 后（底层既有 Sprite 与 Sliced 模式无损锁定保留）】
▾ 🖼 UI Image (Fold_UiImage)
  Render Texture          [ 🖥 MiniMap256 (512×256 · Live RT)    ▾ ] [Locate] [✕]
  Source Image (Preserved)[ 🔒 PanelFrame.png / Border #1          ] (Read-only)
  Draw Mode (Preserved)   [ 🔒 Simple (RT active · Sliced saved)   ] (Read-only)
                          ↳ Underlying Sprite & Sliced mode preserved · click [✕] to restore.
  Color                   [ ■ rgba(255, 255, 255, 255)             ]
  Corner Radius           [ 0                                      ]
  Preserve Aspect         [✓]
                          ↳ Inscribed 200 × 100 px (2:1 · 50 px letterbox)
  Raycast Target          [✓]
  Clip Children           [ ]
```

| 交互环节 | 界面表现与底层数据不变量 | 撤销／重做与 Prefab 正交契约 |
| :--- | :--- | :--- |
| **1. 从 Sprite 切换绑定至 `Render Texture`** | • 点击 `UiImgRtPickBtn` 选择 `.rendertexture.ron` 或从 Project 拖入合法 `.rendertexture.ron`（拖入非 RT 资产描红框拒绝且 `0` 入栈）。<br/>• **数据零损毁铁律**：仅写入 `render_texture_guid` 与 `render_texture_path`，**严禁清空或改写 `sprite_guid`、`sprite_path`、`sprite_slice_id` 与 `draw_mode`**。<br/>• **界面保留反馈**：若存在非空底层 Sprite，`Source Image` 渲染为只读受保护框 `UiImgSpritePickBtn::preserved`（前缀 `🔒`、文本色 `pk::MUTED`），`Draw Mode` 渲染为 `UiImgDrawModePickBtn::preserved`（提示当前按 `Simple` 整幅采样 RT，原 `Sliced / Tiled` 已保存），并显示辅助说明 `UiImgPreservedHint::lbl`。 | 提交 `1` 条 `"Set UI Image Render Texture"` 事务；Prefab 仅打标 `"ui_image.render_texture"`，不产生 `"ui_image.sprite"` 伪覆盖。单次 `Ctrl+Z` 立即退回态 A。 |
| **2. 开启／关闭 `Preserve Aspect`** | • 当 `has_render_texture() == true` 时，`UiImgPreserveAspectToggle` 始终开放可勾。<br/>• 勾选后按有效尺寸 `[w_eff, h_eff]` 与当前 `RectTransform` 实时计算缩放因子 $s = \min(W_{\text{rect}}/w_{\text{eff}}, H_{\text{rect}}/h_{\text{eff}})$（`pixel_perfect` 画布衔接 `snap_rect` 取整），并在下方 `UiImgAspectHint::lbl` 回显居中内接像素框尺寸。 | 提交 `1` 条事务，同帧刷新 `Scene` 与 `Game` 视口几何。 |
| **3. 解绑 `Render Texture` 恢复既有 Sprite** | • 点击右侧 **`[✕]`（`UiImgClearRtBtn`）** 或在 `UiImgRtPickBtn` 选择 `None (Use Source Image)`（`RtPick_None`）。<br/>• 清空 `render_texture_guid = None` 与 `render_texture_path = ""`；**同一渲染帧内 100% 恢复原 `sprite_guid / sprite_path / sprite_slice_id` 纹理切片与 `Sliced / Tiled` 绘制外观**，且 `Source Image`、`Draw Mode` 同步解除只读锁。 | 提交 `1` 条 `"Clear UI Image Render Texture"` 事务；按 `Ctrl+Z` 一步重新切回 `Render Texture` 采样，按 `Ctrl+Y` 再次恢复 Sprite。 |

### 3.2 `UiImage` 五态运行反馈、目标失效与反馈环（`S4`）诊断定位

| 状态码与触发场景 | 视口渲染像素表现 | `UiImgRtStatusBanner` 诊断定位与一键恢复操作 |
| :--- | :--- | :--- |
| **`S0: Unbound`** | 按普通 `Source Image`（`Sprite`）或纯色 `Solid` 绘制。 | 不渲染 RT 诊断条。 |
| **`S1: InvalidTarget`**<br/>（如 `S2-5` 改绑缺失 `MissingRT`，或侧车缺失／损坏／身份冲突） | • **Editor**：强制渲染 `MissingSprite` 洋红缺图棋盘格（**绝不回退显示底层保留的 Sprite 掩盖断链**；在深蓝底 `(15, 25, 45)` 上外框 `(255, 0, 255)`、偶格 `(237, 5, 238)`、奇格 `(56, 5, 58)`）。<br/>• **Player**：启动预检硬阻断，不产出 PNG，`exit_code != 0`。 | 拾取框描红 `pk::ERR`，显示红字横幅：`"MissingRenderTexture · Referenced asset is missing or invalid (blocks Player startup & build)."`<br/>动作钮：**`[Rebind…]`**（打开 `UiImgRtPickBtn`）、**`[Clear to Restore Sprite]`（`UiImgClearRtBtn`）**。单次去重记 `WARN MissingRenderTexture`。 |
| **`S2: IdleCleared`**<br/>（RT 合法，但无活动获胜相机生产，如 `S2-3` 停用 `AuxCam`） | 阶段 1 在首次分配及相机失活边沿执行单次透明黑 `[0, 0, 0, 0]` 清屏同步；`UiImage` 采样得精确 `[0, 0, 0, 0]` 透出底层主画面背景（如 `S2-3` 透出深蓝底 `(15, 25, 45)`），后续空闲帧零 GPU 开销。 | 显示柔和信息条：`"IdleCleared · No active camera producing <RT Name> (outputs transparent black [0,0,0,0])."`<br/>若场景内存在绑定该 RT 但未激活的相机，提供 **`[Select Camera]`（`UiImgLocateProducerBtn`）** 一键跳转启用（`S2-4` 启用后**同帧立即恢复实时画面**）。 |
| **`S3: LiveProduced`**<br/>（如 `S1-A / S1-B`、`S2-2`、`S2-4`） | 正立采样当帧刚由 `AuxCameraPass` 拷贝发布的 `sampled_tex`（首帧零延迟，与 `Color` 线性光相乘）。 | 绿字状态条：`● Live · Sampling <RT Name> (<w_eff>×<h_eff> · Slot #<slot>) from <CamName>` + **`[Select Producer]`（`UiImgLocateProducerBtn`）**。 |
| **`S4: CycleTruncated`**<br/>（如 `S2-1` 从属 `RemoteWorldCanvas` 内 `UiImage_Self` 采样 `AuxCam` 正在写入的 `Mirror128`） | • **阶段 1（离屏）**：命中 `ActiveWriteStack` 的成环 `UiImage` 被切断纹理绑定，替换为**不透明纯黑实色块 `[0, 0, 0, 1] * effective_alpha`**，其余图元（如 `RemoteTarget` 亮黄精灵）照常渲染并发布至 `sampled_tex`。<br/>• **阶段 2（主屏）**：`ActiveWriteStack` 已空，主屏 `UiImage_Monitor` 与主镜头下的世界画布正常采样 `sampled_tex`（子画布投影区 `P2-05` 呈精确纯黑 `(0, 0, 0)`），**`0` 条 WGPU 验证错误**。 | 仅当成环图元实际落入 `C_aux` 可见裁剪域时，在成环 `UiImage` 面板弹出琥珀告警横幅 `UiImgCycleBanner`（`pk::WARN`）：<br/>`"⚠ RenderTextureFeedbackLoop · Sampling <RT Name> inside its own producer camera view; Stage 1 truncated to solid black [0,0,0,1]."`<br/>动作钮：**`[Unbind Render Texture]`（`UiImgClearRtBtn`）**、**`[Select Producer Camera]`（`UiImgLocateProducerBtn`）**。单次去重记 `1` 条 `WARN RenderTextureFeedbackLoop`；解环（`S2-2`）后下帧自动恢复原色块并清除告警锁存。 |

---

## 4. `Play / Stop` 隔离、`Frame Debugger` 衔接与 `200 px` 窄栏规范

### 4.1 撤销、取消与 `Play / Pause / Step / Stop` 隔离矩阵

| 会话／操作阶段 | 资产面板、相机与 `UiImage` 面板表现 | GPU 纹理池、磁盘文件与撤销栈保证 |
| :--- | :--- | :--- |
| **`Edit` 绑定／调整／取消** | 开放资产 `[Apply]`／`[Revert]`、拾取弹层、拖拽绑定与 `Ctrl+Z / Ctrl+Y`；输入框聚焦期屏蔽 `Q/W/E/R/T/F/Delete`。 | Project 拖放按 `Esc` 或失焦取消记 `0` 事务；组件绑定／解绑各记 `1` 条 `TransactionBatch`；未点 `[Apply]` 离开或点 `[Revert]` 零磁盘改动。 |
| **`Play` 运行期与脚本 Resize** | 资产面板锁死 `[Apply]`；若脚本执行 `ctx.resizeRenderTexture("MiniMap256", 512, 256)`，资产面板、`Fold_Camera` 与 `Fold_UiImage` 实时回显有效尺寸 `512 × 256 px` 及信箱内接框。 | 脚本缩放仅写 `play_overrides`：同帧保原 `slot` 就地替换 `sampled_tex`；磁盘 `.rendertexture.ron` 字节、`TransactionLog` 与 `scene_dirty` **零修改**。 |
| **`Pause / Step`** | 离屏纹理内容、相机状态与 `UiImage` 画面定格于当前帧；每点 `Step` 推进一帧仿真并同步跑完阶段 1 $\to$ 阶段 2。 | 保持驻留槽位与当前 `play_overrides` 有效尺寸不变。 |
| **`Stop` 退出还原** | 解除资产只读锁，恢复编辑态组件绑定、相机启用状态与作者原始分辨率显示。 | **同帧清空 `play_overrides`**，释放运行期临时槽位，将缩放过的驻留纹理原位重建回磁盘作者尺寸（如 `512×256 -> 256×256`，`slot` 不变、零槽位泄漏），`scene_dirty` 精确恢复为 `pre_play_dirty`。 |

### 4.2 `Frame Debugger` 可观测衔接

打开 `Window > Analysis > Frame Debugger` 捕获含活动离屏相机的帧时：
1. 左侧事件树在主视口渲染组之前清晰列出独立阶段 1 分组 **`AuxCameraPass:<rt_name>`**（提交标签 `"me-render-offscreen-rt:<rt_name>"`）。
2. 选中该分组内任一绘制事件，右侧详情区显示颜色附件 `"RT:<rt_name>"`（`Rgba8UnormSrgb, <w_eff>×<h_eff>`）、深度附件 `"RT:<rt_name>:Depth"`（当 `has_depth == true`）及槽位追踪 `"RT:<rt_name> [slot #<slot>]"`，`PREVIEW_VIEW_ID (6)` 正立展示截止当前 DrawCall 的离屏缓冲快照。

### 4.3 多分辨率与 `200 px` 极窄栏响应式布局（`1600×900` / `1024×720` / `880×640`）

| 面板与控件行 | 宽栏（`iw >= 260 px`） | 极限窄栏（`200 <= iw < 260 px`，含 `880×640` 下 `200 px` 宽 Inspector） |
| :--- | :--- | :--- |
| `RenderTextureInspector` 尺寸与预设 | 左标题 + 右数值框；`[128..2048]` 单行排列；`[Revert] [Apply]` 同行双列 | 标题置顶 + 下行全宽输入框；`< 220 px` 时五个预设按 `3＋2` 排列（每钮宽 `>= 36 px`）；`[Revert]` 与 `[Apply]` 各占半宽或全宽叠放，预览框宽 `iw - 16 px`、高自适应 `>= 100 px`。 |
| `Camera` `Target Texture` 行 | 左标题 + `CamTargetTexPickBtn` + 同行 `[Locate] [✕] [Main]` | 复用 `canvas_binding_ui::property_row`：上行标题 + 中行全宽拾取框（中间省略保留名称与尺寸）+ 下行 `CamTargetActions` 放置紧凑图标／短钮（每钮 `>= 22 × 24 px`）。 |
| `UI Image` `Render Texture` 与保留行 | 左标题 + `UiImgRtPickBtn` + 同行 `[Locate] [✕]`；保留行单行展示 | 上行标题 + 中行全宽拾取框 + 下行 `UiImgRtActions`；`Source Image (Preserved)`、内接比例说明与五态诊断横幅统一经 `wrapped_label` 按 `iw - 20 px` 词边界折行，零横向溢出、零重叠。 |

---

## 5. 对齐双端像素夹具的可复现走查步骤与 `CRTU-01 ~ CRTU-12` 验收清单

### 5.1 双夹具走查步骤与像素／诊断真值映射表

以下走查步骤与上游规格 [camera-render-texture.md](camera-render-texture.md) §4.1–§4.4 的原创夹具 `IsolationAndResize.mscene.ron` 及 `FeedbackLoopAndRecovery.mscene.ron` 逐状态、逐探针精确对应：

| 步骤与夹具状态 | 编辑器操作／运行动作 | 界面状态、诊断计数与双分辨率（`1280×720` / `1024×768`）像素断言 |
| :--- | :--- | :--- |
| **Step 1 · `IsolationAndResize` 初始态 `S1-A`**<br/>（`MiniMap256`：`256×256, Nearest, has_depth: false`） | 只读打开 `IsolationAndResize.mscene.ron`（暂不挂缩放脚本或于 `onStart` 前采样）。核查 `AuxCam`、`MainCam` 与 `UiImage_MiniMap` 面板。 | • `scene_dirty == false`；`AuxCam` 显示 `Offscreen Producer -> MiniMap256 (256×256)`，绝不抢占主屏；<br/>• 主屏中心 `P1-01` 为深蓝 `(15, 25, 45) ± 1`，左侧 `P1-02` 为红 `(220, 40, 40) ± 1`，左上 `P1-03/04` 为品红 `(255,0,255)`／青 `(0,255,255)`；<br/>• 小地图中心 `P1-05` 为亮黄 `(250, 210, 20) ± 2`，四角与右侧 `P1-06/07/10/11` 均为深绿 `(10, 60, 30) ± 2`；扫描小地图全部 `40,000` 像素，主屏品红／青／红色污染像素数 **`== 0`**。 |
| **Step 2 · Play 期动态 Resize 态 `S1-B` 与 `Stop` 还原**<br/>（`ResizeMiniMap512x256.js`） | 点击 **`Play`** 触发 `ctx.resizeRenderTexture("MiniMap256", 512, 256)`，核查同帧画面与 Inspector，随后点击 **`Stop`**。 | • **Play 同帧 `S1-B`**：保原 `slot` 就地替换为 `512×256`（零黑帧）；`AuxCam` 视锥扩宽至 `2:1` 使右侧 `P1-11` 命中珊瑚橙 `RemoteEastMarker` **`(240, 110, 30) ± 2`**；`UiImage_MiniMap` 开启 `preserve_aspect` 同帧收缩为 `200×100` 居中内接框，上下信箱带 `P1-06` / `P1-07` 精确透出主屏深蓝 **`(15, 25, 45) ± 1`**，内接框左上 `P1-10` 保持深绿 `(10, 60, 30) ± 2`；<br/>• **点击 `Stop`**：首帧 100% 恢复 `S1-A` 全部探针真值，`MiniMap256.rendertexture.ron` 磁盘字节未变，`scene_dirty == false`，零槽位泄漏。 |
| **Step 3 · 切换采样源保留与恢复底层 Sprite + 单步 `Undo`** | 在隔离副本选中带九宫格 `Sprite`（`Sliced`）的 `UiImage`，绑定 `MiniMap256` $\to$ 点击 `[✕]` 解绑 $\to$ 按 `Ctrl+Z` / `Ctrl+Y`。 | • 绑定后 `Source Image` 与 `Draw Mode` 呈 `🔒 (Preserved)` 只读态，`.mscene.ron` 原 `sprite_guid / sprite_slice_id / draw_mode` 完整保留；<br/>• 点击 `[✕]` 同帧恢复原九宫格 Sprite 外观与可编辑态；`Ctrl+Z` 一步切回 `MiniMap256` 采样，`Ctrl+Y` 再次恢复 Sprite（各仅 `1` 条事务）。 |
| **Step 4 · `FeedbackLoopAndRecovery` 自环截断 `S2-1` 与解环 `S2-2`** | 打开 `FeedbackLoopAndRecovery.mscene.ron`（`UiImage_Self` 绑 `Mirror128` 构成自环 `S2-1`）运行 5 帧；随后点击 `UiImage_Self` 的 `[✕]` 解绑为 `None`（`S2-2`）。 | • **`S2-1`**：`0` 条 WGPU 验证错误，跑 5 帧共仅记 **`1` 条**去重 `WARN RenderTextureFeedbackLoop`，`UiImage_Self` 面板弹出琥珀回边横幅；主屏监控框中心 `P2-03` 为亮黄 `(250, 210, 20) ± 2`，子画布投影中心 `P2-05` 被精确截断为纯黑 **`(0, 0, 0) ± 1`**；<br/>• **`S2-2`**：解绑同帧告警横幅消失并解锁去重键，`P2-05` 立即恢复为纯白 **`(255, 255, 255) ± 2`**，`0` 条新增告警。 |
| **Step 5 · 相机停用清屏 `S2-3` 与重启恢复 `S2-4`** | 在 `S2-2` 基础上取消勾选 `AuxCam` 的 `Offscreen Active`（`S2-3`），观察监控框；随后重新勾选启用 `AuxCam`（`S2-4`）。 | • **`S2-3`**：失活当帧 `Mirror128` 清屏为透明黑 `[0, 0, 0, 0]`，`UiImage_Monitor` 面板显示 `IdleCleared` 并提供 `[Select Camera]`，`P2-03` 与 `P2-05` 均透出主屏深蓝底 **`(15, 25, 45) ± 1`**（非洋红、非上帧残影），`0` 告警；<br/>• **`S2-4`**：重新启用同帧立即恢复实时生产，`P2-03` 恢复亮黄 `(250, 210, 20) ± 2`、`P2-05` 恢复纯白 `(255, 255, 255) ± 2`。 |
| **Step 6 · 目标失效诊断 `S2-5` 与双端分流** | 将引用改绑至不存在的 `MissingRT.rendertexture.ron`（`S2-5`），分别在 Editor 与 `me-player` 验证，最后按 `Ctrl+Z` 撤销恢复。 | • **Editor**：保持不崩溃（退出码 `0`），单次去重记 **`1` 条** `MissingRenderTexture`，槽位描红框；监控框渲染 `MissingSprite` 洋红棋盘格——边框 `P2-06` `(255, 0, 255) ± 1`、`P2-03/05` 偶格 **`(237, 5, 238) ± 2`**、`P2-07` 奇格 **`(56, 5, 58) ± 2`**（绝不静默回退底层白块）；按 `Ctrl+Z` 一步恢复 `S2-4` 实时画面；<br/>• **`me-player`**：启动预检硬阻断，**`exit_code != 0`** 且不产出损坏 PNG。 |

### 5.2 标准无窗口复现脚本与零残留清理规程

所有验证产物统一写入 `tmp/docs-artifacts/testing-batches/camera-render-texture/` 下的唯一运行沙盒，并在 `finally` 块中递归删除临时工程副本与数 MB 离屏 PNG（**严禁写入 `docs/`；调用读图工具查看任何截图前必须确认文件 `<= 250 KB` 且长边 `<= 1024 px`，单轮最多读取 2 张**）：

```powershell
$ErrorActionPreference = 'Stop'
$base = 'tmp/docs-artifacts/testing-batches/camera-render-texture'
$sandbox = Join-Path $base ("run-" + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Force -Path $sandbox | Out-Null

try {
    python scripts/check-arch.py
    npm.cmd run check:asset-meta
    cargo test --locked -p me-asset -p me-gpu -p me-render -p me-scene -p me-ui-bridge -p me-script -p me-editor -p me-player -p me-cli
    cargo build --locked --release -p me-editor -p me-player

    $editor = '.\target\release\me-editor.exe'
    $player = '.\target\release\me-player.exe'
    Get-FileHash -Algorithm SHA256 $editor, $player | Out-File -Encoding utf8 "$base/latest-hashes.txt"

    # 1) 执行 Editor 无窗口全量验证：覆盖 CRTU-01..CRTU-12（含 WGPU ErrorFilter::Validation == 0、
    #    Frame Debugger AuxCameraPass 顺序、绑定/解绑保留 Sprite 与单步 Undo、200px 窄栏盒模型及 S1-A..S2-5 抓图）
    & $editor --nographics --verify-camera-render-texture "$sandbox/editor" 2>&1 | Tee-Object -FilePath "$base/verify-editor.log"
    if ($LASTEXITCODE -ne 0) { throw "verify-camera-render-texture failed ($LASTEXITCODE)" }

    # 2) 执行独立 me-player 6 个合法状态 x 2 档分辨率（1280x720, 1024x768）对账 + S2-5 硬阻断负向断言
    $proj = "$sandbox/editor/project"
    foreach ($res in @(@(1280, 720), @(1024, 768))) {
        foreach ($st in @('S1-A', 'S1-B', 'S2-1', 'S2-2', 'S2-3', 'S2-4')) {
            $tag = "$st-$($res[0])x$($res[1])"
            & $player --project $proj --scene "scenes/$st.mscene.ron" --frames 2 --width $res[0] --height $res[1] `
                --headless-capture "$sandbox/player-$tag.png" 2>&1 | Out-File -Encoding utf8 "$sandbox/player-$tag.log"
            if ($LASTEXITCODE -ne 0) { throw "me-player $tag failed ($LASTEXITCODE)" }
        }
    }
    # S2-5 缺失渲染纹理负向断言：必须非零退出且不产出 PNG
    $missingPng = "$sandbox/player-S2-5.png"
    & $player --project $proj --scene "scenes/S2-5.mscene.ron" --frames 1 --width 1280 --height 720 --headless-capture $missingPng 2>$null
    if ($LASTEXITCODE -eq 0 -or (Test-Path $missingPng)) { throw "me-player S2-5 must fail without writing PNG" }
}
finally {
    if (Test-Path $sandbox) { Remove-Item -Recurse -Force $sandbox }
}
```

- **离屏与独立桌面会话边界（`DESK-*`）**：`--nographics` 完整覆盖资产创建、组件绑定／解绑、Sprite 无损保留与恢复、动态 Resize、WGPU 零验证错误反馈环截断、`200 px` 窄栏几何及 12 对双端全画幅像素等价（`MAE_RGB <= 0.50`、`MaxChannelDiff <= 2`）；真实鼠标从 Project 跨面板拖拽 `.rendertexture.ron` 的悬停光标反馈与 `RtLivePreview` 滚轮连续缩放手感归入 `docs/testing-batches.md` 独立非前台 Windows 桌面会话统一补验。

### 5.3 实现后界面走查逐项验收清单（`CRTU-01 ~ CRTU-12`）

| 编号 | 走查维度 | 具体通过判据 |
| :--- | :--- | :--- |
| **`CRTU-01`** | **架构门禁与零空闲显存** | `python scripts/check-arch.py` 与 `npm run check:asset-meta` 均退出 `0`（`textures.rs` 与 `controls.rs` 零净增行，新增模块 `<= 600` 行）；新建未引用 `.rendertexture.ron` 占用 `0 B` 显存与 `0` 槽位。 |
| **`CRTU-02`** | **资产面板校验、显存读数与 `[Apply]/[Revert]`** | `AssetCreate_RenderTexture` 成对生成 `.rendertexture.ron(.meta)`；名称判重与宽高 `1..=4096` 越界红框拦截；实时回显双纹理显存公式与设备上限向下钳制提示；`[Revert]` 还原草稿，`[Apply]` 同帧保槽更新。 |
| **`CRTU-03`** | **相机目标绑定、解绑分流与主副绝对隔离** | `CamTargetTexPickBtn` 支持弹层搜索与 Project 拖拽（非 RT 资产描红拒绝且 `0` 事务）；`[✕]` 清空为 `Unbound` 时保持辅助相机身份绝不抢占主屏，`[Main]` 移除组件恢复主屏候选；阶段 1 画面零 Gizmo、零主 HUD 污染（小地图 `40,000` 像素污染数 `== 0`）。 |
| **`CRTU-04`** | **多辅助相机竞争与 `Pixel Perfect 2D` 适配** | 同目标多生产者报 `DuplicateRenderTextureProducer`，超额异目标报 `AuxiliaryCameraLimitExceeded` 并提供 `[Select Winner]`；获胜辅助相机启用 `PixelPerfectCamera2D` 时按 `[w_eff, h_eff]` 正常计算整数倍率。 |
| **`CRTU-05`** | **`UiImage` 采样与既有 Sprite 无损保留／恢复** | 绑定 RT 后底层 `sprite_guid / sprite_path / sprite_slice_id / draw_mode` 完整保留并呈 `🔒 (Preserved)` 只读反馈；点击 `[✕]` 同帧 100% 恢复原 Sprite 切片与九宫格外观；Prefab `"ui_image.render_texture"` 与 `"ui_image.sprite"` 覆盖键互不污染。 |
| **`CRTU-06`** | **动态 Resize 同帧零滞后与 `Preserve Aspect`** | `IsolationAndResize` 从 `S1-A`（`256×256`）切入 `S1-B`（`512×256`）同帧扩宽 `AuxCam` 视锥命中 `P1-11` `(240, 110, 30)`，且 `UiImage` 按 `preserve_aspect` 同帧收缩为 `200×100` 信箱内接框（`P1-06/07` 透蓝底 `(15, 25, 45)`），零黑帧。 |
| **`CRTU-07`** | **反馈环（`S4`）纯黑截断与零 WGPU 错误** | `FeedbackLoopAndRecovery` `S2-1` 全程 `0` 条 WGPU 验证错误，5 帧仅记 `1` 条去重 `RenderTextureFeedbackLoop`，成环 `UiImage_Self` 弹出琥珀告警条且 `P2-05` 呈精确纯黑 `(0, 0, 0)`；`S2-2` 解绑下帧立即恢复白块 `(255, 255, 255)` 并解锁告警键。 |
| **`CRTU-08`** | **空闲清屏（`S2`）与相机重启用即时恢复** | `S2-3` 停用 `AuxCam` 当帧将 RT 清为透明黑 `[0, 0, 0, 0]`（`P2-03/05` 透主屏蓝底 `(15, 25, 45)`，空闲帧零额外 Pass）；`S2-4` 重启 `AuxCam` 同帧恢复实时亮黄与白块。 |
| **`CRTU-09`** | **目标失效（`S1`）棋盘格暴露与双端分流** | `S2-5` 改绑缺失 RT 时 Editor 槽位描红、渲染缺图棋盘格（边框 `(255,0,255)`、偶格 `(237,5,238)`、奇格 `(56,5,58)`，不静默回退底层 Sprite）并记 `1` 条 `MissingRenderTexture`；`me-player` 启动硬阻断 `exit_code != 0` 且不写 PNG。 |
| **`CRTU-10`** | **单步 `Undo / Redo` 与 `Play / Stop` 双层隔离** | 相机／`UiImage` 绑定、解绑、移除目标组件均精确生成 `1` 条 `TransactionBatch`（`Ctrl+Z / Ctrl+Y` 一步往返）；Play 期脚本 Resize 不改磁盘与撤销栈，`Stop` 首帧原槽位恢复 `256×256`（`S1-A`）且 `scene_dirty == pre_play_dirty`。 |
| **`CRTU-11`** | **`Frame Debugger` 可观测性与 `200 px` 窄栏几何** | Frame Debugger 在主视口前展示 `AuxCameraPass:<rt_name>` 及附件／槽位信息；`880×640`（`200 px` Inspector）下全部控件自动折行、`width >= 20 px`、零横向裁切、零重叠。 |
| **`CRTU-12`** | **双端 12 对全画幅像素等价与零缓存残留** | Editor 与 `me-player` 在 `S1-A, S1-B, S2-1..S2-4` × `1280×720 / 1024×768` 的 12 对图像全部满足 `MAE_RGB <= 0.50` 且 `MaxChannelDiff <= 2`；验证后 `tmp/` 无临时工程或 PNG 残留。 |
