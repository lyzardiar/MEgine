# Frame Debugger 面板与逐 Draw 回放交互 UE 设计规格

- **关联任务**：`task_27e34e0e`（前置界面 UE 设计）
- **上游技术规格**：[frame-debugger.md](file:///G:/work/github/MEgine/docs/designs/frame-debugger.md)（`task_24f72941`）
- **前置采集盘点**：`task_12b82e42`（引擎 QA 审查员实际渲染提交入口只读盘点）
- **同系工作区基线**：[unity-editor-alignment.md](file:///G:/work/github/MEgine/docs/designs/unity-editor-alignment.md)、[workspace.rs](file:///G:/work/github/MEgine/crates/me-editor/src/workspace.rs)、[dock_host.rs](file:///G:/work/github/MEgine/crates/me-editor/src/dock_host.rs)、[compositor.rs](file:///G:/work/github/MEgine/crates/me-editor/src/compositor.rs)
- **本地视觉原型（仅存于本地 `tmp/docs-artifacts/`，不纳入 Git）**：
  - `tmp/docs-artifacts/frame-debugger-ue/01-frame-debugger-workspace-3d.svg`（`1600 × 900` Dock 工作台：冻结 `Game` 视口、实时 `Scene` 视口与三栏式 Frame Debugger 联动）
  - `tmp/docs-artifacts/frame-debugger-ue/02-2d-batch-depth-and-states.svg`（纯正交 2D 合批截断、Depth 深度附件线性化预览与键盘单步／焦点互斥矩阵）
  - `tmp/docs-artifacts/frame-debugger-ue/03-degraded-states-and-narrow-dock.svg`（未激活／捕获中／视口不可用／GPU 计时不可用／资源失效自动退出反馈与 `1024 × 720`、`880 × 640` 窄窗适配）

---

## 1. 设计目标、Dock 工作区接入与架构门禁边界

### 1.1 核心交互定位

围绕“**真实 GPU 编码点采集、目标视口单帧冻结、编辑器壳层永不截断、计时与重放解耦**”四条核心准则，在现有递归 Dock 工作区中新增第 12 类分析面板 **`Frame Debugger`**。支持研发人员对 `Game View`（默认）或 `Scene View` 执行一键单帧捕获，通过左侧三级 `Submit -> Pass -> Draw` 树或键盘单步直观回放纯 2D（`OrderedQuadRenderer` / `PixelPerfect` / `Canvas`）与 3D URP（`RenderGraph` 7-Pass + 9 级 Bloom 子 Pass）每一条绘制指令执行完毕瞬间的颜色／HDR／深度附件内容及管线绑定状态，并在退出或资源失效时无缝恢复实时渲染。

### 1.2 菜单、热键与 Dock 面板注册规范

| 接入点 | 固定标识 / 路径 | 规格要求 |
| --- | --- | --- |
| 顶部菜单入口 | `Window > Analysis > Frame Debugger` (`Win_FrameDebugger`) | 在 [menus.rs](file:///G:/work/github/MEgine/crates/me-editor/src/menus.rs) 的 `win-analysis` 子菜单中紧随 `Profiler (Ctrl+7)` 下方注册；面板激活时显示勾选标记。 |
| 全局唤起热键 | **`Ctrl + 8`** | 在 [keyboard.rs](file:///G:/work/github/MEgine/crates/me-editor/src/keyboard.rs) 注册（恰好填补 `Ctrl+7 Profiler` 与 `Ctrl+9 Animator` 之间的空位）：调用 `state.open_dock_panel("frame_debugger", "Frame Debugger", &["profiler", "console", "project"])` 并将 `state.focus_panel` 置为 `FocusPanel::FrameDebugger`。 |
| Dock 页签元数据 | `tab.id = "frame_debugger"`<br>标题 `"Frame Debugger"` | 在 [dock_host.rs](file:///G:/work/github/MEgine/crates/me-editor/src/dock_host.rs) `panel_icon` 映射为 `(ic::LAYERS, pk::IC_CANVAS)`，背景色沿用 `pk::EDITOR`（`#1F1F1F`），完整支持任意分栏停靠、浮动窗口（`FloatingDockWindow`）与 `Shift+Space` 最大化／还原。 |

### 1.3 600 行单文件门禁拆分方案 (`scripts/check-arch.py`)

当前 [state.rs](file:///G:/work/github/MEgine/crates/me-editor/src/state.rs)（`598` 行）、[dock_host.rs](file:///G:/work/github/MEgine/crates/me-editor/src/dock_host.rs)（`583` 行）与 [tool_actions.rs](file:///G:/work/github/MEgine/crates/me-editor/src/tool_actions.rs)（`590` 行）均已逼近 `600` 行软上限。主程序落地时必须严格遵循以下模块拆分：

| 模块路径 | 行数上限 | 职责边界 |
| --- | --- | --- |
| `crates/me-editor/src/frame_debugger_panel.rs` | `<= 480` 行 | 定义 `FrameDebuggerUiState`，构建顶栏控制条、三级 Pass/Draw 树、内嵌附件预览槽（`VIEW_ID = 6`）、右侧管线状态检视卡、五类异常状态卡与三档窄窗响应式布局 |
| `crates/me-editor/src/frame_debugger_actions.rs` | `<= 380` 行 | 处理 `Enable / Recapture / Disable` 状态流转、步骤切换与重放请求标记、附件自动回退、Play 自动暂停联动与 `FocusPanel::FrameDebugger` 专属键盘单步路由 |
| `crates/me-editor/src/headless_frame_debugger.rs` | `<= 420` 行 | 承载 `--nographics --verify-frame-debugger <dir> [--no-gpu-timestamps]` 自动化验收与多窗口 UI 快照自检 |
| [tool_state.rs](file:///G:/work/github/MEgine/crates/me-editor/src/tool_state.rs) / [state.rs](file:///G:/work/github/MEgine/crates/me-editor/src/state.rs) | 保持 `<= 600` 行 | 所有帧调试面板字段统一收口至 `ToolWindowState::frame_dbg`；`state.rs` 仅扩充 `FocusPanel::FrameDebugger` 与 `FocusedInput::FrameDebugSearch`（若触及 `600` 行，将顶部透出类型移回紧凑单行以保持零告警） |

### 1.4 自绘 UI 两项强制渲染铁律

1. **子节点 `"::"` 点击命中冒泡**：所有按钮、树节点行（`FdSubmitRow_*`、`FdPassRow_*`、`FdEventRow_*`）、通道胶囊、附件页签及冻结视口横幅内的文字、图标与耗时条子节点名称必须包含 `"::"`（例如 `FdEventRow_6::Label`、`Btn_FdToggleEnable::Dot`），确保点击子元素时事件准确冒泡至父按钮。
2. **细条与分隔线显式 `corner_radius: 0.0`**：步骤进度滑轨内条（`6 px` 高）、Pass 树硬件耗时比例条（`6 px` 高）、截断分界线（`1 px` 高）及树缩进竖线（`1 px` 宽）在 `UiStyle` 中**必须显式设置 `corner_radius: 0.0`**，避免默认 `6.0` 圆角在 `SDF_UI_WGSL` 中导致细几何体被丢弃。

---

## 2. 面板布局分区、双路预览挂载与控件规格

### 2.1 双路零拷贝预览机制（原视口冻结覆盖 + 面板内嵌预览槽 `VIEW_ID = 6`）

为兼顾“并排对照实时 Scene 与冻结 Game”和“单屏最大化 Frame Debugger 深度排查中间 Mip／阴影图”两种高频工作流，采用同一张 `FrameDebugPreviewRT` 驱动双槽位贴图（零额外渲染 Pass）：

1. **面板内嵌独立预览槽（`FRAME_DEBUG_PREVIEW_VIEW_ID: u32 = 6`）**：
   - 在 `Frame Debugger` 面板预览区生成 `WidgetKind::ViewportSlot { view_id: 6, title: "Attachment Preview".into() }`。
   - 处于 `Frozen` 态时，[compositor.rs](file:///G:/work/github/MEgine/crates/me-editor/src/compositor.rs) 在 `me-editor-ui-composite` 阶段将当前步骤归一化后的 `FrameDebugPreviewRT` 按等比缩放（`Fit`）或整数像素（`1:1`）直接 Blit 到 `view_id = 6` 矩形内（对于 `bloom_down1..4` 低分辨率 Mip 与 `PixelPerfect` 目标，使用 `Nearest` 采样器保留清晰像素块边界）。
2. **目标视口原位冻结替换与非目标视口实时隔离**：
   - 当 `Frozen` 态锁定的目标视口（`GameView` `view_id = 2` 或 `SceneView` `view_id = 0`）同时在工作区可见时，`EditorCompositor` **停止对该目标视口执行实时 `SceneRenderer::render_frame`**，同样将 `FrameDebugPreviewRT` 贴入该视口，并在该视口顶部叠加高度 `28 px` 的半透明品红冻结横幅 `Banner_FrozenViewport`：
     - 文案：`❄ FROZEN BY FRAME DEBUGGER · Step K / (N-1) (<pass_label> · <event_short_name>)`
     - 右侧常驻一键恢复按钮：**`[Resume Live]` (`Btn_FrozenResumeLive`)**，点击立即退出帧调试并恢复实时视口。
   - **非目标视口保持 100% 实时交互**：当捕获目标为 `GameView` 时，`SceneView`（`view_id = 0`）以及材质球预览（`view_id = 1`）、编辑器菜单／Inspector／工具栏均不受任何截断影响，允许用户边看冻结帧边在 `Scene` 中排查场景布局。

### 2.2 顶栏控制条 (`FdToolbar`, 高 `32 px`)

| 顺序 | 控件名称 | 固定 Widget ID | 交互与视觉规格 |
| --- | --- | --- | --- |
| 1 | 捕获总开关 | `Btn_FdToggleEnable` | • `Disabled` 态显示 `[○ Enable]`（常规灰底 `pk::INPUT`）。<br>• `ArmedCapture / Frozen / Unavailable` 态高亮品红描边（`pk::PINK`）显示 `[● Enabled]`，再次点击立即释放 `FrozenFrameSession` 退回 `Disabled` 实时渲染。 |
| 2 | 重新抓帧 | `Btn_FdRecapture` | `[↻ Recapture]`（快捷键 `F5`）。仅在 `Frozen` 或 `Unavailable` 态可点；点击后按当前场景与最新视口尺寸重新进入 `ArmedCapture` 采集新单帧，并按“同名 `pass_label` + Pass 内相对偏移（钳制至新范围）”智能保留检视位置。 |
| 3 | 目标视口选择 | `Drop_FdTargetViewport` | 下拉选择 **`Game View`（默认，`view_id = 2`）** 或 **`Scene View`（`view_id = 0`）**，附带当前视口像素尺寸标签（如 `Game View (1280×720)`）。在 `Frozen` 态切换目标视口时，自动触发一次对新目标视口的捕获。 |
| 4 | 单步传输与滑轨 | `Btn_FdStepFirst`<br>`Btn_FdStepPrev`<br>`Slider_FdStep`<br>`Btn_FdStepNext`<br>`Btn_FdStepLast`<br>`Lbl_FdStepCounter` | • `[|◄]` 跳首步 `#0`；`[◄]` 上一步 `K - 1`；水平连续滑轨 `0 ..= (N - 1)` 支持拖拽实时scrubbing回放；`[►]` 下一步 `K + 1`；`[►|]` 跳末步 `N - 1`。<br>• 右侧等宽胶囊固定宽度显示 `Event K / (N - 1)`，避免数字位数变化引起工具栏抖动；在 `#0` 时置灰 `[|◄][◄]`，在末步时置灰 `[►][►|]`。 |
| 5 | 硬件计时与后端徽标 | `Badge_FdGpuTiming`<br>`Badge_FdCpuEncode` | • **硬件支持时**（`GpuTimingMode::Hardware`）：翠绿胶囊显示 `GPU: 2.84 ms (HW) · P Passes`。悬停 Tooltip 显示 `Adapter: <name> (<backend>) · Timestamp Period: <ns> ns`。<br>• **硬件不支持或禁用时**（`GpuTimingMode::Unsupported`）：琥珀胶囊显示 **`GPU Timing: N/A (Unsupported)`**（或 `--no-gpu-timestamps` 下显示 `GPU Timing: Off (Flag)`）。<br>• 右侧并列显示实测总编码耗时 `CPU: 142.6 µs`。 |

### 2.3 左栏：三级 Pass／Draw 树 (`FdTreePane`)

1. **顶部快筛栏 (`28 px`)**：
   - 搜索框 `Input_FdSearch`（占位符 `"Filter pass / mesh / pipeline..."`，聚焦时置 `FocusedInput::FrameDebugSearch`，匹配 `pass_label`、`pipeline_label`、`stage_tag` 或网格名，匹配命中的父 Pass 自动展开）。
   - 阶段快筛胶囊组：`Chip_FdStageAll` (`All`)、`Chip_FdStage3D` (`Shadow + PBR`)、`Chip_FdStagePost` (`SSAO / Bloom / Tonemap / Resolve`)、`Chip_FdStage2D` (`Sprite / PixelPerfect / Canvas`)。
2. **严格对齐真实提交的三级树结构**：
   - **第 1 级 —— 提交批次行 (`FdSubmitRow_{submit_index}`)**：显示 `▼ Submit #0 · me-render-frame-encoder`（或 `me-render-2d-frame`）及事件总数徽章。
   - **第 2 级 —— Pass 分组行 (`FdPassRow_{pass_index}`)**：
     - 左侧折叠箭头 `▶ / ▼` + `Pass {pass_index} · {pass_label}`（若属于 3D `RenderGraph` 节点且节点名与 Pass 名不同，次级括号标注节点名；`bloom_5mip_kawase` 展开显示真实的 `9` 个子 `RenderPass`：`bloom_prefilter`、`bloom_down1..4`、`bloom_up3..0`）。
     - 右侧指标区：Draw 数量文本 + **Pass 级硬件 GPU 耗时**：
       - `gpu_time_ms == Some(ms)` 时：绘制最大宽度 `48 px` 的归一化耗时比例条（`corner_radius: 0.0`）+ 等宽数值 `1.18 ms`；
       - `gpu_time_ms == None` 时：**隐藏比例条，固定显示 `"N/A"`**（严禁显示 `0.00 ms`）。
     - 点击 Pass 分组行：自动选中该 Pass 的**最后一条事件** `event_range.1 - 1`（一键检视整个 Pass 跑完后的输出画面），双击切换折叠／展开。
   - **第 3 级 —— 真实绘制事件行 (`FdEventRow_{event_id}`)**：
     - 严格展示真实的 `ClearPass`、`Draw` 或 `DrawIndexed`：
       - 例：`#0 ClearPass · Solid [0.08, 0.10, 0.15]`
       - 例：`#1 Draw (v:0..4, i:0..4) · World Sprites (4 quads)`
       - 例：`#6 DrawIndexed · Sphere_01` + 右侧阶段短标 `pbr_opaque` / `pbr_transparent` / `shadow_caster`。
3. **截断位置（Truncate Cursor）高辨识度视觉反馈**：
   - 当前选中事件行 `#K` 采用高对比品红选中底色 `pk::SEL` + 左侧 `2 px` 亮色竖条。
   - 紧接 `#K` 行下方绘制一条 `1 px` 品红分界提示线 `▲ Truncated after #K`；所有 `event_id > K` 的后续事件行与尚未执行的后续 Pass 分组行统一降权为暗灰文字 `pk::DIM`（`#5E5E5E`），让用户一眼看清哪些 Pass 已经画进附件、哪些 Pass 被截断尚未运行。
4. **树底摘要栏 (`24 px`)**：常驻显示 `Culled Graph Passes: {culled_graph_passes} · Bindless Slots/Page: {bindless_slots_per_page}`。

### 2.4 中栏：附件预览与通道／深度控制 (`FdPreviewPane`)

1. **预览控制子栏 (`28 px`)**：
   - **附件页签**：`Tab_FdAttachColor0` (`Color0`) 与 `Tab_FdAttachDepth` (`Depth`)，由当前选中事件的 `inspectable_attachments` 驱动：
     - **智能自动切换与偏好记忆**：记录用户的 `preferred_attachment`（默认 `Color0`）。当用户单步进入仅含 `[Depth]` 的事件（如 `shadow_csm_pass` 或 `shadow_local_pass`）时，面板自动切换预览 `Depth`，并将 `Color0` 页签置灰（悬停提示 `"Current pass writes Depth only"`）；当继续单步进入同时拥有 `[Color0, Depth]` 的 `forward_pbr_pass` 时，自动恢复用户此前偏好的 `Color0`（若用户主动点击过 `Depth` 则保持 `Depth`）。
   - **颜色附件参数组（检视 `Color0` 时显示）**：
     - 通道过滤胶囊：`Btn_FdChanRGBA`（默认）、`Btn_FdChanRGB`、`Btn_FdChanR`、`Btn_FdChanG`、`Btn_FdChanB`、`Btn_FdChanA`。单通道 `R / G / B / A` 在 `FrameDebugPreviewBlit` 中输出为单色灰阶 `(v, v, v, 1.0)`，便于清晰观察 `ssao_half` 单通道遮蔽值与 Alpha 边缘。
     - 曝光调节：`Slider_FdExposure`（`-6.0 .. +6.0 EV`，步长 `0.1`）+ `[0.0]` 一键归零按钮，用于检视未经过 AgX 色调映射的 `Rgba16Float` 高亮区域（如 `forward_pbr` 直出 HDR 与 `bloom_prefilter` 高光提取）。
   - **深度附件参数组（检视 `Depth` 时自动替换颜色通道组显示）**：
     - 映射模式切换：`Btn_FdDepthAuto`（`Auto Contrast`，默认提供 `[min_d, max_d]` 对比度区间滑块 `[0.0 .. 1.0]`，凸显阴影贴图窄深度级联轮廓）与 `Btn_FdDepthLinear`（`Linear Near..Far`，按捕获相机的 `near_plane / far_plane` 反算线性灰度）。
   - **视图缩放与背景**：`Btn_FdZoomFit`（等比适应槽位，默认）、`Btn_FdZoom1To1`（物理 `1:1` 像素检视，支持在预览槽内拖拽平移观察边缘锯齿）、`Btn_FdToggleCheckerBg`（纯黑底色 ↔ 透明棋盘格底色，仅在 `RGBA` 通道且存在 `< 1.0` Alpha 时显现棋盘格）。
2. **底部附件元数据栏 (`24 px`)**：显示 `Target: <attachment_name> · <width>×<height> · <wgpu_format> · <color_space_note>`（例如 `hdr_color · 1280×720 · Rgba16Float · Linear→sRGB (Pre-Tonemap)`）。

### 2.5 右栏：渲染状态与数据源检视面板 (`FdStatePane`)

包含纵向可滚动的四张结构化信息卡（窄栏下零横向滚动）：

1. **事件与耗时卡 (`Card_FdEventSummary`)**：
   - 显示 `#event_id`、`FrameEventKind` 完整参数（如 `DrawIndexed { indices: 0..5760, base_vertex: 0, instances: 2..3 }`）、所属 `submit_index` / `pass_index` / `pass_label` / `graph_node`。
   - **诚信计时展示**：分两行明确列出 `Pass GPU Time: 1.18 ms (Pass-level HW query)`（不支持时显示 `N/A (TimestampQuery unsupported)`）与 `Event CPU Encode: 8.4 µs`。卡片底部次级字注明：`WGPU timestamps measure RenderPass boundaries; per-draw GPU ms is never interpolated.`
2. **几何／合批数据源卡 (`Card_FdSourceSummary`)**：
   - 当为 `EventSourceSummary::MeshDraw` 时：展示 `obj_idx`、`mesh_id` 与网格资产名、`vertex_count`、`triangle_count`、`double_sided`、`transparent`；若捕获自当前已打开场景且目标实体仍存活，提供 **`[🎯 Select Entity in Scene]` (`Btn_FdPingEntity`)** 辅助定位按钮。
   - 当为 `EventSourceSummary::QuadBatch`（2D 精灵与 Canvas）时：展示坐标空间（`World` / `Screen`）、纹理页号 `texture_page`、总实例数 `instance_count` 及四项构成明细（`sprite_quads`、`solid_quads`、`glyph_quads`、`missing_quads`），并根据 `bindless_slots_per_page` 说明当前是无绑定单次合批（`> 1`）还是单槽分页按连续同纹理拆批（`== 1`）。
   - 当为 `EventSourceSummary::FullscreenOrClear` 时：展示清屏模式或后处理全屏三角形阶段标识。
3. **管线状态卡 (`Card_FdPipelineState`)**：
   - 逐行展示 `pipeline_label`、`blend_mode`、`depth_compare`、`depth_write`、`cull_mode` 与渲染目标分辨率／格式。
4. **资源绑定与 RenderGraph 依赖卡 (`Card_FdGraphBindings`)**：
   - 展示当前 Pass 在 `CompiledGraph` 中的读取输入槽（Reads）、写入输出槽（Writes）、已绑定资源摘要及 `inspectable_attachments` 列表。

---

## 3. 捕获生命周期、异常降级反馈与窄窗适配规范

### 3.1 六类运行与异常状态全覆盖反馈

| 状态场景 | 触发条件 | 界面视觉与可操作恢复路径 |
| --- | --- | --- |
| **1. `Disabled`（默认未激活态）** | 首次打开面板或主动点击 `[● Enabled]` / `[Resume Live]` 退出 | 零调试 GPU 资源常驻。面板主体居中显示引导卡：提供 `Target: [Game View ▾]` 选择器与醒目的 **`[● Enable & Capture]` (`Btn_FdEmptyCapture`)** 主按钮，附快捷键提示 `Ctrl+8` / `F5`。 |
| **2. `ArmedCapture`（捕获排队中）** | 点击 `Enable` 或 `Recapture` 后的采集等待帧 | • 若捕获瞬间 `state.is_playing == true`，记录 `pre_debug_paused = state.is_paused` 并自动置 `state.is_paused = true` 冻结世界仿真。<br>• 顶栏显示动态胶囊 `[◌ Capturing <Target>...]`，步进按钮短暂置灰防重入；下一帧采集与末步（`N - 1`）预览生成完毕即切入 `Frozen`。<br>• **防卡死超时保护**：若目标视口连续 `3` 个 UI 帧仍未产生有效渲染提交（如页签被隐藏未参与合成），自动转入 `TargetViewportUnavailable`，绝不无限停留加载态。 |
| **3. `TargetViewportUnavailable`（视口不可用）** | 所选目标视口未在 Dock 中打开、窗口最小化或宽高为 `0` | 跳过任何零尺寸纹理创建，面板主体展示琥珀色诊断自愈卡：<br>`⚠ <Target> is currently closed or has zero size (0×0).`<br>提供三个一键按钮：<br>1) **`[Open <Target> & Capture]` (`Btn_FdOpenTargetViewport`)**：自动在 Dock 中激活／分栏打开目标视口并重新排队抓帧；<br>2) **`[Switch to Scene View]` (`Btn_FdSwitchTarget`)**（当原目标为 `Game View` 且 `Scene View` 可用时显示）；<br>3) **`[Cancel]`**：退回 `Disabled`。 |
| **4. `GPU Timing Unavailable`（无硬件时间戳）** | 适配器不支持 `Features::TIMESTAMP_QUERY` 或启动传入 `--no-gpu-timestamps` | • 不创建任何 Timestamp `QuerySet`（零 WGPU 验证层报错）。<br>• 顶栏显示琥珀色状态胶囊 **`GPU Timing: N/A (Unsupported)`**（命令行禁用时显示 `GPU Timing: Off (--no-gpu-timestamps)`），悬停解释具体原因。<br>• 左树所有 Pass 行右侧耗时列固定渲染 `"N/A"` 并隐藏比例条；右栏耗时卡同样显示 `"N/A"`，同时完整保留 `CPU Encode µs`、三级 Pass/Draw 树与全部步骤颜色／深度截断预览。<br>• **查询池满边界（`> 128` Passes）**：前 `128` 个 Pass 显示实测硬件毫秒数，`>= 128` 的尾部 Pass 显示 `"N/A (Pool Full)"` 并在树顶显示单行非阻断提示条。 |
| **5. 资源失效自动退出（`Scene / Play / Asset` 变更）** | 处于 `Frozen` 期间发生场景加载／新建、`Play ↔ Stop` 切换、或网格／贴图槽重导入重建 | • 立即销毁 `FrozenFrameSession` 退回 `Disabled` 恢复目标视口实时渲染，杜绝旧 `DrawPacket` 偏移访问失效缓冲。<br>• 在 `Frame Debugger` 顶部保留一条非模态蓝灰通知横幅 `Banner_FdInvalidated`：`ℹ Capture closed (<reason>) — live viewport restored.`，右侧附 **`[Capture Again]`** 快捷重捕按钮与 `[×]` 关闭按钮。 |
| **6. 冻结期间窗口缩放（`Frozen Resize`）与空场景边界** | 冻结态拖拽调整宿主窗口或 Dock 分割线；或场景无可见网格 | • **窗口缩放**：保持捕获瞬间的 `frozen_target_size` 不重跑提取，由 Blitter 自适应缩放到新槽位；若当前视口尺寸已偏离 `frozen_target_size`，预览子栏右侧浮现提示胶囊 `Frozen at W0×H0 · [↻ Recapture W1×H1]`。<br>• **空场景／全视锥剔除**：正常进入 `Frozen`（至少含 `#0 ClearPass`，`events.len() >= 1`），预览区准确呈现清屏背景色，不报越界。 |

### 3.2 多档停靠宽度与 `880 × 640` 窄窗自适应规则

根据 `Frame Debugger` 面板实时内容区宽度 `panel_w` 动态切换三档响应式布局，确保在默认底部停靠、`Shift+Space` 最大化、`1024 × 720` 及 `880 × 640` 最小窗口或侧边窄栏停靠下均无文字截断、无控件重叠：

| 宽度断点 | 适用典型场景 | 工具栏与三区排布形态 |
| --- | --- | --- |
| **宽栏三列态**<br>(`panel_w >= 860 px`) | `1600 × 900` 底部通栏、`Shift+Space` 全屏最大化 | • **单行工具栏**（`32 px`）完整展开所有按钮文字与计时徽标。<br>• **主体左中右三栏并排**：左栏 Pass/Draw 树（占 `26%`，钳制 `260..380 px`）+ 中栏附件预览槽（`flex_grow: 1.0`）+ 右栏管线状态卡（占 `28%`，钳制 `280..400 px`），支持拖拽中间分割条微调比例。 |
| **中栏双列页签态**<br>(`560 px <= panel_w < 860 px`) | `1024 × 720` 底部栏、左右双开分屏 | • **紧凑单行工具栏**：`Recapture` 折叠为图标按钮 `[↻]`（保留完整 Tooltip），`Game View (1280×720)` 缩写为 `Game ▾`。<br>• **主体左右双栏**：左栏保留 Pass/Draw 树（`220 px` 宽）；右栏合并中栏与右栏，顶部提供 `24 px` 二级页签切换条 **`[🖼 Attachment Preview]` \| `[⚙ State & Details (#K)]`**。 |
| **极限窄栏纵向堆叠态**<br>(`panel_w < 560 px`，低至 `300 px`) | `880 × 640` 窄分栏、右侧栏与 Inspector 并列停靠 | • **双行工具栏**（总高 `52 px`）：第 1 行排布 `[● On] [↻] [Game▾]` 与右对齐计时短标；第 2 行独占 `[|◄][◄] 滑轨 [►][►|] #K/M`。<br>• **主体上下纵向堆叠**：上半区（占高 `42%`，最小 `110 px`）为虚拟滚动 Pass/Draw 树；下半区（占高 `58%`）为 `[Preview | State]` 二级页签容器；附件通道按钮在 `< 380 px` 时收纳为紧凑下拉 `[Chan: RGBA ▾]`。 |

---

## 4. 键盘单步操作与跨面板焦点优先级规则

### 4.1 帧调试器专属快捷键表

以下单步与检视热键（除全局 `Ctrl+8` 外）**仅当 `state.focus_panel == FocusPanel::FrameDebugger` 且 `state.focused_input == FocusedInput::None` 时激活**：

| 按键 | 绑定动作 | 详细行为约定 |
| --- | --- | --- |
| `Ctrl + 8` | 全局打开／聚焦面板 | 在任意面板下均可唤起 `Frame Debugger` 并切换面板焦点。 |
| `[` (`BracketLeft`) / `◄` / `▲` | 单步后退 (`Step - 1`) | 在 `Frozen` 态将选中 `event_id` 减 `1`（下限 `0`），支持长按键盘连发（Key Repeat）顺滑回退；若新事件所在父 Pass 处于折叠态则自动展开，并自动滚动树视图使选中行保持在可视区内。 |
| `]` (`BracketRight`) / `►` / `▼` | 单步前进 (`Step + 1`) | 将选中 `event_id` 加 `1`（上限 `events.len() - 1`），支持长按连发连续观察整帧逐笔绘制过程，按需触发一次截断重放刷新 `FrameDebugPreviewRT`。 |
| `PageUp` / `Shift + [` | 上一 Pass 末步 | 跳至前一个 `PassGroupRecord` 的最后一条事件（快速在 `tonemap -> bloom -> ssao -> forward_pbr -> shadow_csm` 之间跨阶段对比）。 |
| `PageDown` / `Shift + ]` | 下一 Pass 末步 | 跳至后一个 `PassGroupRecord` 的最后一条事件。 |
| `Home` / `Ctrl + [` | 跳至首步 (`#0`) | 直接跳至 `event_id = 0`（通常为 `ClearPass` 纯清屏基线）。 |
| `End` / `Ctrl + ]` | 跳至末步 (`#N-1`) | 直接跳至最后一条事件（完整合成后的最终输出画面）。 |
| `Alt + ◄` / `Alt + ►` | 折叠／展开当前 Pass | 折叠或展开当前选中事件所属的 `PassGroupRecord` 子树，与 Hierarchy 树手势保持一致。 |
| `C` / `D` | 快捷切换颜色／深度附件 | 当当前事件同时具备 `Color0` 与 `Depth` 时，按 `C` 切 `Color0`，按 `D` 切 `Depth`。 |
| `F5` | 重新抓帧 (`Recapture`) | 对当前目标视口重新执行一次单帧捕获（在 `Disabled` 态下按 `F5` 等同于点击 `Enable & Capture`）。 |
| `Shift + Space` | 最大化／还原当前面板 | 复用编辑器通用面板最大化热键，全屏展开三栏检视工作台。 |

### 4.2 跨面板焦点互斥与防误操作保护矩阵

1. **P1 —— 面板内搜索框聚焦态（`FocusedInput::FrameDebugSearch`）**：
   - 字符输入、`Backspace`、左右光标键全部路由至搜索框；按 `Enter` 完成输入并释放 `FocusedInput::None`（焦点留驻 `FocusPanel::FrameDebugger` 立即恢复方向键单步）；按 `Esc` 清空／退出搜索框焦点。
2. **P2 —— 防误毁冻结帧的 `Esc` 安全规则**：
   - 在 `FocusPanel::FrameDebugger` 下无文本输入也无弹出菜单时，按 `Esc` **绝不销毁已捕获的 `FrozenFrameSession`**，防止研发人员习惯性按 `Esc` 导致珍贵的偶发渲染 Bug 现场丢失；退出冻结态必须显式点击 `[● Enabled]`、`[Resume Live]` 或关闭捕获开关。
3. **P3 —— 编辑器全局快捷键隔离**：
   - 当 `FocusPanel::FrameDebugger` 拥有焦点时：
     - 方向键不移动 `Hierarchy` 选中实体；
     - `Delete` 键被静默消费，**严禁在排查 Draw Call 时误按 `Delete` 删掉场景中的实体或 Project 中的资产**；
     - 数字键与 `C / D` 不会误改 `Scene View` 的 `1..7` 调试着色模式或相机 `WASD` 平移。
   - 当用户点击 `Scene View`、`Hierarchy`、`Inspector` 或聚焦中的 `Game View` `UiInputField` 时，`state.focus_panel` 立即切往对应面板，帧调试器的单键绑定自动让权，互不串扰。
4. **P4 —— Play 模式暂停恢复状态机**：
   - 进入捕获时保存 `pre_debug_paused = state.is_paused`；若 `state.is_playing && !state.is_paused`，自动暂停 Play 并在顶栏工具条旁显示微标 `Auto-Paused Play`。
   - 若用户在帧调试期间主动点击了顶部主工具栏的 `[⏸ Pause]` 按钮改变了暂停意图，标记 `user_overrode_pause = true`。
   - 点击 `Disable` 或 `[Resume Live]` 退出帧调试时：仅当 `state.is_playing && !pre_debug_paused && !user_overrode_pause` 时自动恢复 `state.is_paused = false` 继续实时仿真。

---

## 5. 可复现后台走查步骤与实现后界面验收清单

> [!IMPORTANT]
> 所有自动化报告（`.ron`）、步骤重放图（`.png`）、编辑器多尺寸界面截图与日志必须输出至 `tmp/docs-artifacts/testing-batches/frame-debugger/`，严禁向 `docs/` 提交任何截图或测试快照。

### 5.1 后台无窗口端到端走查步骤

主程序完成实现后，批次验证与界面审核按以下五步脚本执行可复现核验：

```powershell
$proof = 'tmp/docs-artifacts/testing-batches/frame-debugger'
New-Item -ItemType Directory -Force -Path $proof | Out-Null

# 1. 单元与集成测试（覆盖状态机、截断游标、附件回退、窄栏断点与焦点路由）
cargo test --locked -p me-gpu -p me-render -p me-editor -p me-player
cargo build --locked --release -p me-editor -p me-player

$editor = '.\target\release\me-editor.exe'
$player = '.\target\release\me-player.exe'

# 2. Editor 全链路验收（硬件计时探测开启）：
#    - 夹具一：assets/canvas-2d-mvp/scenes/Main.mscene.ron（纯 2D 清屏 -> 世界精灵 -> Canvas Overlay 截断与末步逐像素一致）
#    - 夹具二：assets/pbr-showcase/scenes/Main.mscene（3D URP 7 节点 + 9 Bloom 子 Pass、shadow_csm 深度预览、forward_pbr 首网格截断、末步一致）
#    - 退出恢复核验：Disable 后移动相机或改色，确认实时视口立即刷新，不再残留冻结帧
#    - 导出编辑器面板 1600x900 (三栏)、1024x720 (双栏页签)、880x640 (窄窗堆叠) 界面快照至 $proof/editor-hw/ui/
& $editor --nographics --verify-frame-debugger "$proof/editor-hw" | Tee-Object -FilePath "$proof/editor-hw.log"
if ($LASTEXITCODE -ne 0) { throw "editor hw verify failed ($LASTEXITCODE)" }

# 3. Editor 无硬件计时降级验收（显式传入 --no-gpu-timestamps）：
#    - 核对 gpu_timing_mode == Unsupported(DisabledByFlag)、全部 gpu_time_ms == None、UI 显示 "N/A"、零 WGPU 校验错误且 Draw 序列 100% 一致
& $editor --nographics --verify-frame-debugger "$proof/editor-no-ts" --no-gpu-timestamps | Tee-Object -FilePath "$proof/editor-no-ts.log"
if ($LASTEXITCODE -ne 0) { throw "editor no-ts verify failed ($LASTEXITCODE)" }

# 4. Player 2D 截断回放核验（Step 0 纯清屏 vs 世界精灵末步，验证 Canvas UI 被精确截断未绘）
$canvasScene = 'assets/canvas-2d-mvp/scenes/Main.mscene.ron'
& $player --project . --scene $canvasScene --width 1280 --height 720 --frame-debug-capture "$proof/player-2d-step0" --replay-step 0
& $player --project . --scene $canvasScene --width 1280 --height 720 --frame-debug-capture "$proof/player-2d-sprites" --replay-step 1

# 5. Player 3D URP 截断与无硬件计时核验。先捕获完整帧，再重放 Forward Pass 的首个网格事件。
& $player --width 1280 --height 720 --frame-debug-capture "$proof/player-3d-no-ts-full" --no-gpu-timestamps
if ($LASTEXITCODE -ne 0) { throw "player 3d no-ts capture failed" }
$report = Get-Content -LiteralPath "$proof/player-3d-no-ts-full/report.ron" -Encoding UTF8 -Raw
if ($report -notmatch '(?s)pass_label:\s*"forward_pbr_pass",(?:(?!pass_label:).)*?event_range:\s*\(\s*(\d+)\s*,') {
    throw "forward_pbr_pass event range missing"
}
$forwardStep = [uint32]$Matches[1]
& $player --width 1280 --height 720 --frame-debug-capture "$proof/player-3d-no-ts" --replay-step $forwardStep --no-gpu-timestamps
if ($LASTEXITCODE -ne 0) { throw "player 3d no-ts replay failed" }
```

### 5.2 实现后界面审核逐项检查表 (`FD-01 ~ FD-12`)

| 编号 | 审核维度 | 通过判据 |
| --- | --- | --- |
| `FD-01` | 菜单、热键与 Dock 集成 | `Window > Analysis > Frame Debugger` 与 `Ctrl+8` 正常打开／聚焦第 12 类 Dock 面板；支持分栏、浮动与 `Shift+Space` 最大化；单文件行数通过 `check-arch.py` |
| `FD-02` | 子标签冒泡与细线圆角 | 所有按钮／树行／胶囊子标签含 `"::"` 点击零死区；进度条、耗时比例条与截断线显式 `corner_radius: 0.0` 无片元丢弃 |
| `FD-03` | 视口选择与非目标隔离 | 支持切换 `Game View` 与 `Scene View`；捕获 `Game View` 期间 `Scene View` 与编辑器壳层保持 100% 实时可交互；视口关闭／`0×0` 时展示 `TargetViewportUnavailable` 一键打开自愈卡 |
| `FD-04` | 双路零拷贝预览与冻结横幅 | 内嵌 `ViewportSlot (view_id = 6)` 与被冻结目标视口共享同一 `FrameDebugPreviewRT`；被冻结视口顶部显示 `❄ FROZEN BY FRAME DEBUGGER` 横幅与可用的 `[Resume Live]` 按钮 |
| `FD-05` | 2D 真实合批树与截断回放 | `canvas-2d-mvp` 准确呈现 `clear_2d_target -> world_sprites_2d -> canvas_overlay_2d`；截断在世界精灵末步时画面含精灵且不含底部按钮与左上 UI 卡；`QuadBatch` 卡准确显示实例构成与纹理页信息 |
| `FD-06` | 3D RenderGraph 树与半透明序 | `pbr-showcase` 准确呈现 7 个 Graph 节点（含 `bloom` 9 个子 Pass），`forward_pbr_pass` 内 `pbr_opaque` 事件严格排在 `pbr_transparent` 之前；`> K` 未执行事件呈现暗灰降权与截断分界线 |
| `FD-07` | 颜色、HDR 与深度附件预览 | `Color0` 支持 `RGBA/RGB/R/G/B/A`、曝光 `EV` 与棋盘格切换；选中 `shadow_csm_pass` 自动切换至 `Depth` 灰度预览并将 `Color0` 置灰；切回双附件 Pass 恢复用户偏好 |
| `FD-08` | 管线与几何状态检视卡 | 右栏完整显示 `FrameEventKind`、Pass GPU 耗时 + 事件 CPU 编码微秒、`MeshDraw`/`QuadBatch` 统计、`Blend/Depth/Cull` 管线状态及 Graph 读写依赖 |
| `FD-09` | 键盘单步与焦点防串扰 | `FocusPanel::FrameDebugger` 下 `[/]`、`◄/►`、`▲/▼`、`PageUp/Down`、`Home/End`、`C/D`、`F5` 准确工作；拦截 `Delete` 防误删实体；按 `Esc` 仅退搜索框／菜单绝不误退捕获帧 |
| `FD-10` | GPU 计时不可用诚信降级 | `--no-gpu-timestamps` 或不支持硬件下顶栏显示 `GPU Timing: N/A`，Pass 行耗时列显示 `"N/A"` 且无比例条，绝不伪造 `0.00 ms` 或单 Draw GPU 耗时，零 WGPU 校验错误 |
| `FD-11` | 资源失效退出与实时恢复 | 点击 `Disable`/`[Resume Live]`、切换场景、切换 `Play ↔ Stop` 或资产重导入时干净释放 `FrozenFrameSession`，目标视口立即恢复实时渲染，Play 暂停状态按 `pre_debug_paused` 正确恢复 |
| `FD-12` | 三档宽度与 `880 × 640` 窄窗 | `>= 860 px` 三栏、`560..860 px` 双栏页签、`< 560 px`（含 `880 × 640` 窗口）双行工具栏 + 上树下页签堆叠切换顺畅，零文字裁切重叠 |
