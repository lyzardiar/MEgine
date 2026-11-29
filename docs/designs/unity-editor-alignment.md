# MEngine v2 (`me-editor`) 全面对齐 Unity 图文架构与交互规范

本文档定义 `me-editor`（纯 Rust 原生编辑器）对齐 Unity 2022 LTS / Unity 6 的完整架构规范与分期路线，作为长期维护的唯一设计基准。

---

## 1. 设计原则与核心对齐目标

1. **真递归 Dock 树驱动整窗**：废除固定区域写死布局與左侧类 VS Code 侧边图标条（默认关闭，仅在 `Window > Panels > Activity Strip` 提供可选开关），由 `me_ui::DockWorkspace` 递归二分树（`DockNode::Split` / `DockNode::Tabs`）与悬浮窗（`FloatingDockWindow`）统一承载全部 10 类面板。
2. **多视口零冲突同屏渲染**：`Scene`（`view_id: 0`）、`Preview`（`view_id: 1`）、`Game`（`view_id: 2`）各自拥有独立的离屏目标与动态 `ViewportBlitRenderer` 槽位，支持 `2 by 3` 或自定义分屏下编辑视口与主相机画面实时同屏对照。
3. **多级级联菜单与零盲区上下文菜单**：支持递归 `MenuEntry::Submenu`（悬停展开 `▸`、边缘自动左右翻转、顶栏展开态悬停即切），彻底消除 Project 空白区/目录树命中盲区，所有快捷键（`F2` / `Delete` / `Ctrl+D` / `Ctrl+X/C/V`）严格按当前焦点面板（`FocusPanel`）路由。
4. **Mesh 三段式解耦与真 GPU 属性联动**：严格按 Unity 拆分为 **`Mesh Filter`**（网格拾取 + 实时顶点/三角面/通道/显存/局部 AABB 统计卡）、**`Mesh Renderer`**（材质槽、真实联动 ShadowPass/PBR Shader 的 `Cast/Receive Shadows`、世界空间 AABB）与 **`Material`**（Shader 切换、贴图拾取、PBR 参数、`UV Tiling/Offset`），配套底部双模式（`Mesh | Material`）可 360° 拖拽旋转的 3D 预览抽屉与 `.glb`/`.gltf` 模型资产检视器。
5. **Scene 视口深度遮挡与真实包围盒**：地面网格与线框走共享 `Depth32Float`（`LessEqual` 深度测试），消除地面网格线穿透前景三维模型的缺陷；选中高亮读取 `MeshMetadata` 真实局部 AABB 绘制 Unity 橙色（`#FF8E26`）包围盒与选中线框。

---

## 2. 动态 Dock 窗口系统规范（`me-ui::dock` + `me-editor::dock_host`）

![Unity 动态 Dock 窗口系统规范](../images/unity-dock-workspace-spec.svg)

### 2.1 十类一等公民可停靠面板（`PanelId`）

| 面板 ID | 标题 | 类别 | 核心职责 |
| --- | --- | --- | --- |
| `scene_view` | `Scene` | 3D 视口 (`view_id: 0`) | 独立编辑器相机、Q/W/E/R Gizmo、深度网格、短按右键快捷菜单、按住右键 `WASD+QE` 漫游 |
| `game_view` | `Game` | 3D 视口 (`view_id: 2`) | 绑定主 `Camera3D`、宽高比信箱裁切、Maximize on Play、Mute Audio、Stats 浮层 |
| `hierarchy` | `Hierarchy` | 场景树 | 真实父子层级、可见性/拾取锁、级联右键菜单、剪贴板、`F2` 改名、拖拽挂接、`t:` 搜索 |
| `project` | `Project` | 资产浏览器 | 单/双栏切换、收藏夹、全区域零盲区级联右键、`F2` 资产改名（同步 `.meta`）、8 类新建模板 |
| `inspector` | `Inspector` | 属性检视器 | 实体头、组件 `⋮` 菜单、三段式 Mesh 面板、模型/贴图/文本资产检视、双模可旋转 3D Preview |
| `console` | `Console` | 日志台 | Info/Warn/Error 独立过滤、`Collapse` 折叠计数、`Clear on Play`、`Error Pause`、右键复制 |
| `lighting` | `Lighting` | 渲染环境 | 天空/清屏色、着色调试切换、平行光仰角/方位角/阴影、实时点光源列表 |
| `profiler` | `Profiler` | 性能分析 | 实时帧耗时柱图、60/120 FPS 预算线、ECS/Render/Physics/Audio 模块指标 |
| `timeline` | `Timeline` | 序列帧轨道 | 绑定 `TimelinePlayer`、时间轴拖拽、位移/旋转关键帧增删与回放 |
| `copilot` | `AI Chat` | 智能助手 | `me-agent` 多会话交互、只读/读写沙箱与事务级回滚 |

### 2.2 交互手势与布局持久化
- **五向分屏拖拽（5-Zone Drop）**：拖拽任意页签超过 `6px` 激活停靠预览；同栏内交换顺序，跨面板悬停显示 `Top / Bottom / Left / Right`（50% 二分拆分）与 `Center`（合并进目标 Tab 组）半透明高亮框。
- **独立浮窗（Float Window）**：通过页签右键 `Float Window` 或拖出停靠区生成顶层悬浮 Dock 窗口（支持标题栏拖移、右下角缩放、关闭或重新拖回主树停靠）。
- **面板最大化**：双击页签或按 **`Shift+Space`** 切换当前聚焦面板全工作区最大化 / 还原。
- **任意分割条拖拽与 RON 持久化**：递归树中每一条 `DockNode::Split` 均生成独立可拖拽分割条；支持 `Default`、`2 by 3`（Scene 与 Game 上下同屏）、`Tall`、`Wide` 四套标准 Unity 布局及 `.mengine/layouts/custom.ron` 保存与恢复。

---

## 3. 多级级联菜单与全窗口右键交互规范

![全编辑器级联右键菜单规范](../images/unity-cascading-menus-spec.svg)

### 3.1 菜单引擎特性
- `MenuEntry` 支持 `Item`、`Submenu`（右侧 `▸` 指示器，悬停自动展开子浮层，靠右边缘自动向左翻转）与 `Separator`。
- 顶栏菜单（`File / Edit / Assets / GameObject / Component / Window / Help`）任一展开时，鼠标移过其它顶栏项即时无缝切换。

### 3.2 六大上下文右键菜单矩阵
1. **Hierarchy 右键菜单**：`Cut (Ctrl+X)`、`Copy (Ctrl+C)`、`Paste (Ctrl+V)`、`Paste As Child (Ctrl+Shift+V)`、`Rename (F2)`、`Duplicate (Ctrl+D)`、`Delete (Del)`、`Toggle Active (Alt+Shift+A)`、`Focus (F)`、`Copy Hierarchy Path`、`Select Children`、`Unparent`、`Create Empty`、`Create Empty Parent`、`Create Empty Child`、级联 `3D Object ▸`（`Cube / Sphere / Capsule / Cylinder / Plane / Quad / Physics Cube`）、`Light ▸`（`Directional / Point / Spot`）、`Audio ▸`（`Audio Source / Listener`）、`Animation ▸`（`Timeline`）、`Camera`、`Save As Prefab...`、`Properties...`。
2. **Project 右键菜单（空白区/行间隙/目录树/收藏夹/资产项 100% 响应）**：级联 `Create ▸`（`Folder / JS Script / Material / PBR Shader / Scene / Prefab / Physics Material / Timeline`）、`Show in Explorer`、`Open / Import to Scene`、`Delete (Del)`、`Rename (F2)`、`Copy Asset Path`、`Duplicate (Ctrl+D)`、`Reimport`、`Refresh (Ctrl+R)`、`Find References In Scene`、`Properties...`。
3. **Inspector 组件头（右键或右侧 `⋮` 按钮）**：`Reset`、`Move Up`、`Move Down`、`Copy Component`、`Paste Component Values`、`Paste Component As New`、`Remove Component`（`Transform` 置灰保护）、`Expand / Collapse All`。
4. **Scene 视口右键菜单（位移 `< 3px` 松开触发，`>= 3px` 为漫游）**：射线拾取光标下对象、`Select`、`Frame Selected (F)`、`Move Selected Here`、`Align With View`、`Create Object Here ▸`、`Shading Mode ▸`、`Duplicate`、`Delete`、`Reset Scene Camera`。
5. **Dock 页签右键菜单（或页签栏右侧 `⋮`）**：`Maximize (Shift+Space)`、`Float Window`、`Close Tab`、`Add Tab ▸`（10 类面板）、`Lock Inspector`、`Save Layout...`、`Reset Factory Layout`。
6. **Console 日志右键菜单**：`Copy Message`、`Copy With Timestamp`、`Clear Console`。

---

## 4. Mesh 全链路三段式检视与视口深度修复规范

![Mesh Filter + Mesh Renderer + Material 与视口深度修复规范](../images/unity-mesh-inspector-spec.svg)

### 4.1 渲染管线与元数据底座（`me-render`）
- **6 大标准内置图元**：`Cube (0)`、`Sphere (1)`、`Plane (2)`、`Capsule (3)`、`Cylinder (4)`、`Quad (5)`。
- **`MeshMetadata` 实时查询**：`SceneRenderer` 为每个已注册网格保存名称、源路径、顶点数、三角面数、Submesh 数、顶点步长（48B：`Position + Normal + UV0 + Tangent`）、GPU 显存字节数（VB+IB）与局部 `aabb_min` / `aabb_max` / `sphere_radius`。
- **真 GPU 阴影与 UV 变换**：`MeshRenderer` 扩充 `cast_shadows`（`Off / On / TwoSided / ShadowsOnly`）、`receive_shadows: bool`、`uv_scale_offset: [f32; 4]` 与关联材质路径，直接驱动 `ShadowPassNode` 与 `pbr_forward.wgsl`。
- **深度测试视口叠加层**：`EditorOverlayRenderer` 绑定视口深度缓冲执行 `LessEqual` 深度测试绘制地面网格与选中模型线框，根除网格线穿透前景物体的缺陷。

### 4.2 Inspector 三段解耦与双模 3D 预览（`me-editor`）
- **`Mesh Filter`**：Mesh 对象拾取器（6 种内置图元 + 工程全部 `.glb` 网格）+ 嵌入式拓扑/显存/局部包围盒数据卡。
- **`Mesh Renderer`**：组件启用开关、`Materials` 折叠组（材质拾取与 `Save .mat` 导出）、`Lighting` 折叠组（`Cast Shadows` 下拉、`Receive Shadows` 勾选）、`Additional Settings`（实时世界空间 `World Bounds`）。
- **`Material` 折叠区**：Shader 选择（`Standard PBR / Toon / Unlit`）、`Base Map` 与 `Normal Map` 工程贴图拾取器、`Base Color`、`Metallic`、`Smoothness`、`Emission`、`UV Tiling` 与 `UV Offset`。
- **双模式可交互 3D `PREVIEW`（`Mesh | Material`）**：支持左键拖拽 360° 旋转、滚轮缩放、`Shaded / Wireframe / Normals / Albedo` 切换，底部常驻 Unity 格式网格统计栏；在 Project 中选中 `.glb`/`.gltf` 文件时自动展示 `Model Importer` 检视面板与实时 3D 模型预览。

---

## 5. 分期演进路线（Phase 1 核心底座 vs Phase 2 专业工具窗深水区）

- **Phase 1（当前阶段）**：落地真动态 `DockWorkspace`（接管全部 10 类窗口 + `Scene/Game` 同屏 + 悬浮窗 + `Shift+Space` 最大化 + RON 持久化）、多级级联菜单引擎、六大右键上下文菜单与焦点感知快捷键、三段式 Mesh 检视器 + 6 大图元 + 双模可旋转 3D 预览、Scene 深度网格遮挡修复。
- **Phase 2（下一阶段专项）**：复用 Phase 1 的 Dock 与级联菜单底座，深度重做 **Profiler**（多模块轨道、单帧冻结检视、`me_base::telemetry` 函数调用栈树表）、**Timeline & Animation**（`🔴` 自动录制 K 帧、关键帧框选拖拽、`Dopesheet | Curves` 曲线编辑器、多实体 Clip 轨道）以及 **Animator 状态机节点图与完整 Lighting 环境雾效/IBL 面板**。

---

## 6. Phase 1 实机验证结论与复现命令

- **静态门禁与单测**：`python scripts/check-arch.py`（19 crate **0 错误 0 警告**，全文件 `< 600` 行，`me-ui` 零 ECS 依赖）；`cargo clippy --workspace --all-targets -- -D warnings`（**0 警告**）；`cargo test -p me-ui -p me-render -p me-scene -p me-editor --lib --bins`（**14/14 全部通过**）。
- **Release 实机指标（AMD Radeon RX 6800 XT · Vulkan）**：1440p 完整编辑器帧（含动态 Dock + 文本缓存 + 深度遮挡网格/Gizmo）**`1.388 ms`（720.4 FPS，`text_quads=1259`）**；10k 实体 Play Mode 快照 **`1.484 ms`** / 恢复 `4.681 ms`；`2 by 3` 布局下 `Scene` + `Game` + `Preview` 三路视口同帧零冲突渲染通过。
- **复现命令与本地产物路径**（截图保留本地，不入库）：
  - `cargo run --release -p me-editor -- --verify-m3`
  - `.\target\release\me-editor.exe --capture-editor tmp/docs-artifacts/unity-realign/01_default_mesh_inspector.png`
  - `.\target\release\me-editor.exe --capture-editor tmp/docs-artifacts/unity-realign/02_dock_2by3_dual_viewport.png --layout 2by3 --stats --aspect 16:9`
  - `.\target\release\me-editor.exe --capture-editor tmp/docs-artifacts/unity-realign/03_hier_cascading_3d_menu.png --open-menu hier-ctx --submenu 3d-object`
  - `.\target\release\me-editor.exe --capture-editor tmp/docs-artifacts/unity-realign/04_project_empty_ctx_create.png --open-menu proj-ctx --submenu create`
  - `.\target\release\me-editor.exe --capture-editor tmp/docs-artifacts/unity-realign/05_dock_drag_and_float.png --float-profiler --dock-drag-demo`
  - `.\target\release\me-editor.exe --capture-editor tmp/docs-artifacts/unity-realign/06_comp_ctx_and_shaded_wire.png --open-menu comp-ctx --shaded-wire --wire-preview`
  - `.\target\release\me-editor.exe --capture-editor tmp/docs-artifacts/unity-realign/07_glb_model_importer.png --project-dir Models --inspect-asset Models/suntemple_m00.glb --wire-preview`

---

## 7. Phase 2 专业工具窗深度对齐验证结论与复现命令

- **新增与升级范围**：
  1. **Profiler 深度对齐**（`profiler_panel.rs`、`tool_state.rs`）：64 帧五分类堆叠柱状图（`Render / Scripts / Physics / Anim / UI`）、点击任意帧冻结暂停（Frame Freeze + `◄`/`►`/`Current`）、`Hierarchy | Timeline Breakdown` 双视图与按 `Total % / Self ms / Calls` 排序的可折叠调用耗时树表。
  2. **Timeline & Animation 深度对齐**（`me-anim/src/clip.rs`、`timeline_panel.rs`、`timeline_curves.rs`）：`🔴 Auto-Key ON` 自动录制模式（联动 Gizmo 与 Inspector 变换编辑自动写关键帧）、`Position.x/y/z` 通道展开与 `Scale` 轨道、关键帧钻石横向拖拽平移与 `Delete` 删除、`Smooth / Linear / Constant` 三种切线插值、136 段连续采样 `Curves` 三通道曲线编辑器及 `.timeline.ron` 导出。
  3. **Animator 状态机节点图窗口与三页签 Lighting**（`me-anim/src/controller.rs`、`animator_panel.rs`、`lighting_panel.rs`）：新增第 11 个可停靠窗口 `Animator`（`Ctrl+9`，含 `Entry / Any State / Exit / Default / States` 蓝图画布、参数驱动转移与实时进度条、状态拖拽与右键建连线），并将 `Lighting` 扩展为 `Environment`（含指数雾效）、`Realtime Lights`、`Post-Processing`（IBL / AgX Exposure / HDR Bloom / Compute SSAO）三页签。
- **静态门禁与实机指标**：`python scripts/check-arch.py` **19 crate 0 错 0 警**；`cargo clippy --workspace --all-targets -- -D warnings` **0 警**；定向单测 **17/17 全部通过**（新增 `animator_controller_evaluates_parameter_and_trigger_transitions` 与 `profiler_frame_freeze_and_timeline_auto_key_record_work`）；Release @1440p 整帧 **`1.505 ms`（664.2 FPS）**，10k Play 快照 **`1.486 ms`**。
- **Phase 2 复现命令**（产物保留于 `tmp/docs-artifacts/unity-realign/`）：
  - `.\target\release\me-editor.exe --capture-editor tmp/docs-artifacts/unity-realign/08_profiler_freeze_and_calltree.png --prof-freeze`
  - `.\target\release\me-editor.exe --capture-editor tmp/docs-artifacts/unity-realign/09_timeline_auto_key_dopesheet.png --timeline-demo`
  - `.\target\release\me-editor.exe --capture-editor tmp/docs-artifacts/unity-realign/10_timeline_curves_editor.png --curves-demo`
  - `.\target\release\me-editor.exe --capture-editor tmp/docs-artifacts/unity-realign/11_animator_graph_and_postfx.png --animator-demo --lighting-post`
