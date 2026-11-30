# Canvas 2D 编辑工作流与界面 UE 设计规格书

- **任务编号**：`task_1ff387a0`
- **上游系统规格**：[canvas-2d-mvp.md](canvas-2d-mvp.md)（`task_39487497`）· [unity-capability-roadmap.md](unity-capability-roadmap.md)
- **编辑器视觉基线**：[unity-editor-alignment.md](unity-editor-alignment.md)（PinK × Unity 递归 `DockWorkspace` 体系）
- **本地交互原型与示意图（不入库）**：
  - 全局停靠与双视口布局图：`tmp/docs-artifacts/canvas-2d-editor-ue/01-workspace-2d-layout.svg`
  - 检视器与导入器组件规格图：`tmp/docs-artifacts/canvas-2d-editor-ue/02-inspector-2d-components.svg`
  - 状态流转、空错兜底与窄窗断点图：`tmp/docs-artifacts/canvas-2d-editor-ue/03-states-focus-responsive.svg`
  - 可点击高保真交互原型：`tmp/docs-artifacts/canvas-2d-editor-ue/interactive-prototype.html`

---

## 1. 设计目标与源码模块落位

### 1.1 核心设计准则

1. **零割裂沿用既有壳层与控件底座**：100% 复用 `me-ui::DockWorkspace` 递归停靠树、`crates/me-editor/src/theme_ext.rs` 的 `pk::*` 色板令牌、`kit.rs` 行列构建器与 `insp_widgets.rs` 检视器表单原语，不引入第二套弹窗、字号或配色体系。
2. **坐标与层级所见即所得**：`Hierarchy` 同级次序（`sibling_index`）、`Scene` `2D` 正交编辑框与 `Game` 视口最终合成画面保持 1:1 映射；选中含 `RectTransform` 的 UI 节点时自动切换为 2D 矩形控制态，选中 3D 实体时无损保留原有 `Transform` 与 3D Gizmo。
3. **遵循架构行数红线（`scripts/check-arch.py`）**：鉴于现有 `controls.rs`（`651` 行）、`scene_ops.rs`（`686` 行）、`asset_db.rs`（`596` 行）已接近或触及 `600` 行软上限，新增 2D/Canvas 界面逻辑必须拆入独立模块文件，严禁继续向大文件堆叠代码。

### 1.2 面板与源码模块精确落位表

| 界面职责域 | 既有锚点文件与函数 | 新增 / 扩展模块建议（单文件 `<= 450` 行） |
| --- | --- | --- |
| 顶栏菜单、场景胶囊与播控条 | `crates/me-editor/src/workspace.rs` (`build_title_bar`, `build_status_bar`) | 原地小幅扩展窄窗自适应宽度与 Play 焦点提示；新增菜单项接入 `menus.rs` / `context_menus.rs` |
| 递归停靠页签与分屏 | `crates/me-editor/src/dock_host.rs` (`build_tabs_group`, `panel_icon`) | 无需新增面板 ID，完整复用 `scene_view`、`game_view`、`hierarchy`、`project`、`inspector`、`console` |
| 色板令牌与枚举定义 | `crates/me-editor/src/theme_ext.rs` (`pk`, `CompKind`, `OpenMenu`, `ColorTarget`) | 在 `pk` 增补 4 个 2D/UI 语义色常量；扩展 `CompKind`、`OpenMenu`、`FocusedInput` |
| Scene `2D` 视口与 `RectTool` | `crates/me-editor/src/viewport_tabs.rs` (`build_scene_overlays`)、`scene_camera.rs` | **新建 `crates/me-editor/src/rect_tool.rs`**：承载 `GizmoMode::Rect`（`T`）手柄绘制数据、2D 拾取与拖拽事务 |
| Game 视口与统计浮层 | `crates/me-editor/src/viewport_tabs.rs` (`build_game_pane`, `build_game_stats_overlay`) | 扩展无相机空态引导层、`Stats` 2D/UI 批次计数及 Play 态输入捕获高亮框 |
| Hierarchy 场景树与排序 | `crates/me-editor/src/panels.rs` (`build_hierarchy_section`, `build_entity_row`) | 增加 2D/UI 实体图标与排序角标、`t:sprite / t:canvas / t:ui` 过滤及上下边缘兄弟调序插入线 |
| Project 资产浏览与拖拽 | `crates/me-editor/src/project_panel.rs` (`build_project_main`)、`asset_db.rs` | 新增 `AssetTypeFilter::Sprites` 过滤项及 `.png/.jpg/.webp` 拖入 `Scene` / `Hierarchy` 放置精灵手势 |
| Inspector 2D/UI 组件与导入器 | `crates/me-editor/src/inspector_panel.rs` (`build_inspector`)、`insp_widgets.rs` | **新建 `crates/me-editor/src/inspector_2d.rs`** + **`crates/me-editor/src/inspector_2d_actions.rs`**：承载 `RectTransform`、`SpriteRenderer`、`UiCanvas`、`UiImage`、`UiText`、`UiButton` 与 `Sprite Importer` |
| 快捷键与 Play 输入捕获 | `crates/me-editor/src/keyboard.rs` (`handle_key_event`) | 增加 `T`（`RectTool`）、`Alt+Up/Down`（兄弟调序）及 Play 态 `FocusPanel::Game` 键鼠转发与 `Esc` 释放 |

---

## 2. 全局布局分区、色板令牌与间距规范

### 2.1 停靠布局分区结构（`Default` 与 `2 by 3` 推荐 2D 布局）

编辑器默认支持 `Default`、`2 by 3`、`Tall`、`Wide` 四套预设（顶栏右侧 `LayoutMenuBtn` 或 `Window > Layouts` 切换）。进行 Canvas 2D 创作时，推荐一键切入 **`2 by 3` 双视口同屏布局**，使左上编辑态 `Scene (2D)` 与左下真实相机/缩放态 `Game` 实时上下对照：

```text
+--------------------------------------------------------------------------------------------------+
| TitleBar (40px, #181818 / Play:#281720)                                                          |
| [M] File Edit Assets GameObject Component Window Help    [Main.mscene* — MEngine] [▶ ⏸ ⏭] [2by3▾]|
+-----------------------------------------+------------------+-----------------+-------------------+
| DockTabBar (28px): [🌐 Scene]       ⤢ ⋮ | [☰ Hierarchy] ⤢⋮ | [📁 Project] ⤢⋮ | [⚙ Inspector]🔓⤢⋮ |
| SceneBreadcrumb (24px): assets ▸ Main*  | Toolbar (30px):  | Bar (32px):     | EntityHdr (66px): |
| +-------------------------------------+ | [+] [Search t:UI]| [+] …▸Textures  | [✓] ▣ SwapBtn     |
| | SceneToolsOverlay    SceneViewOvl   | | ---------------- | --------------- | Tag / Layer: UI   |
| | [↖ ✥ ↻ ⤡ ⬚T|Pivot|🧲] [2D|☀|⊞|👁|⊕] | | ▾ 🔥 Main*    11 | 🖼 bg_check.png | ----------------- |
| |                                     | |   🎥 MainCam 2D  | 🖼 crate.png    | ▾ ⊞ RectTransform |
| |   +--- HUD_Canvas (1920x1080) ---+  | |   🖼 BgBoard BG:0| 🖼 hero.png     |  [3x3] PosX/Y W/H |
| |   | [HeaderCard]          [Badge]|  | |   🖼 Crate   GP:1| 🖼 shield.png   | ----------------- |
| |   |      +-- OrthoCam --+        |  | |   🖼 Hero    GP:5|                 | ▾ [✓] 🖼 UI Image |
| |   |      | [Crate][Hero]|        |  | | ▾ ⊞ HUD_Canvas   |                 |  Sprite / Radius  |
| |   |      +--------------+        |  | |   ▾ ▧ HeaderCard |                 | ----------------- |
| |   |        [⬚ SwapBtn ◆]         |  | |     T TitleText  |                 | ▾ [✓] ▣ UI Button |
| |   +------------------------------+  | |   ▣ SwapBtn (SEL)|                 |  4-Color / OnClick|
| +-------------------------------------+ |     T BtnLabel   | --------------- | ----------------- |
| === DockSplit Horizontal (4px) ======== |                  | Foot (26px)     | [+ Add Component] |
| DockTabBar (28px): [🎮 Game]        ⤢ ⋮ |                  |                 |                   |
| GameToolbar (28px): [16:9▾] [Max][Stats]|                  |                 |                   |
| +-------------------------------------+ |                  |                 |                   |
| | Letterbox (#0D0D0F)                 | |                  |                 |                   |
| |  +--- ViewportSlot (view_id: 2) --+ | |                  |                 |                   |
| |  | 实时合成: 正交精灵 + 单流 Canvas| | |                  |                 |                   |
| |  +--------------------------------+ | |                  |                 |                   |
| +-------------------------------------+ |                  |                 |                   |
+-----------------------------------------+------------------+-----------------+-------------------+
| StatusBar (24px): [⊗ 0 ⚠ 0]  Selected 'BottomCenter_SwapBtn'       [PLAYING] 712 FPS · Vulkan    |
+--------------------------------------------------------------------------------------------------+
```

- **`Default` 默认比例**（`dock_presets.rs:7`）：左 `Hierarchy (23%)` | 中（上 `Scene/Game (68%)` + 下 `Project/Console/Profiler/Timeline (32%)`）`(54%)` | 右 `Inspector/Lighting/AI Chat (23%)`。
- **`2 by 3` 双视口比例**（`dock_presets.rs:62`）：左 `Scene (上 52%) + Game (下 48%)` 占宽 `43.7%` | 中左 `Hierarchy (15.4%)` | 中右 `Project/Console (18.9%)` | 右 `Inspector/Lighting (22.0%)`。

### 2.2 配色规范（复用 `theme_ext::pk` 并扩展 4 个 2D 语义令牌）

| 令牌名称 | Hex / RGBA | 归属 | 界面适用范围 |
| --- | --- | --- | --- |
| `pk::TITLE` | `#181818` | 既有 | `TitleBar`（编辑态）、`DockTabBar`、`DockSplit` 槽底、`StatusBar`（编辑态） |
| `pk::TITLE_PLAY` | `#281720` | 既有 | **Play / Pause 运行态** `TitleBar`、`StatusBar` 与悬浮窗标题栏警示底色 |
| `pk::SIDE` / `pk::EDITOR` | `#1F1F1F` | 既有 | 所有停靠面板内容区底色 |
| `pk::CANVAS` | `#262626` | 既有 | `Scene` 视口默认背景色；`GameViewportStage` 信箱黑边固定 `#0D0D0F`（`[0.05, 0.05, 0.06, 1.0]`） |
| `pk::LINE` | `#2B2B2B` | 既有 | `1px` 分割细线、组件折叠头顶边线、页签分隔线 |
| `pk::INPUT` / `INPUT_BORDER` | `#2A2A2A` / `#3A3A3A` | 既有 | 所有数值框、搜索框、下拉拾取器常态填充与 `1px` 描边 |
| `pk::HOVER` / `pk::PRESSED` | `#2A2D2E` / `#37373D` | 既有 | 按钮、树行、工具栏图标悬停态与激活按下态底色 |
| `pk::POPOVER` | `#252526` | 既有 | 顶栏/右键级联菜单、锚点九宫格浮层、颜色拾取器底色（配 `shadow_blur: 18.0`） |
| `pk::PINK` | `#F0507A` | 既有 | 主强调色：活动页签 `2px` 顶条、聚焦输入框描边、勾选框填充、Play 底边线、`UiButton` 节点图标 |
| `pk::SEL` / `pk::SEL_BORDER` | `rgba(240,80,122,0.22)` / `0.62` | 既有 | 聚焦面板选中行填充与 `1px` 描边；失焦面板选中行退回 `pk::SEL_UNFOCUSED`（`#2C2C2C`） |
| `pk::IC_SPRITE` *(复用 `IC_IMAGE`)* | `#4FC1A6` | 既有复用 | `SpriteRenderer` 组件图标、Hierarchy 精灵实体图标、Project 精灵贴图图标（Lucide `ic::IMAGE`） |
| `pk::IC_CANVAS` *(新增)* | `#38BDF8` | **新增常量** | `UiCanvas` / `CanvasScaler` / `RectTransform` 图标（`ic::LAYOUT_GRID`）及 Scene `2D` 画布线框色 |
| `pk::IC_UI_WIDGET` *(新增)* | `#60A5FA` | **新增常量** | `UiImage`（`ic::IMAGE`）、`UiText`（`ic::FILE_TEXT`）、`Panel`（`ic::SQUARE`）层级与组件头图标 |
| `pk::RECT_ANCHOR` *(新增)* | `#38BDF8` | **新增常量** | Scene `2D` 中 `RectTransform` 四瓣锚点标、轴心圆环与锚框虚线引导线 |
| `pk::RECT_OUTLINE` *(新增)* | `#FF8E26` | **新增常量** | 选中 `SpriteRenderer` 或 `RectTransform` 的外包围框（与 3D 选中包围盒 `#FF8E26` 完全统一） |
| `pk::INFO / WARN / ERR / OK` | `#5AA9FF / #F5A524 / #F04D58 / #2FBF71` | 既有 | 状态栏/Console 等级、孤立 UI 节点黄框告警、丢失 Sprite 红框告警 |

### 2.3 尺寸、间距与命中冒泡约定

- **固定行高基准**：顶栏 `TITLE_H = 40px`；状态栏 `STATUS_H = 24px`；停靠页签栏 `DOCK_TAB_H = 28px`；场景面包屑 `CRUMB_H = 24px`；视口悬浮工具条 `30px`（圆角 `6px`，外边距 `left/right = 12px, top = 10px`）；Game 工具栏 `GAME_BAR_H = 28px`；树列表行高 `ROW_H = 22px`（每层缩进 `14px`）；检视器组件头 `28px`；属性行高 `FIELD_H = 24px`；属性行间距 `gap = 5px`；组件体内边距 `pad = [18, 2, 12, 10]`；标准标签宽 `LABEL_W = 96px`（窄窗自适应为 `72px`）。
- **字体层级**：主界面 `FontKind::Sans`（`12px` 正文、`12.5px` 树节点/输入、`11px` 辅助说明），组件标题与激活页签 `FontKind::SansSemibold`（`11.5px–12px`），帧率/分辨率/排序键值 `FontKind::Mono`（`11px`）。
- **装饰子节点防吞点击硬规则**（`controls_ctx::resolve_hit`）：任何按钮、树行、锚点预设格内部的纯装饰图标、文字或色块节点，其 `UiNode.name` **必须包含 `"::"` 分隔符**（如 `"GizmoRectBtn::ic"`、`"RectPreset_StretchAll::lbl"`），确保命中测试自动向上冒泡至可交互父节点。

---

## 3. 核心编辑工作流与面板交互详规

```mermaid
flowchart LR
    S1["1. 新建/打开 2D 场景<br/>Main Camera 2D + Scene 2D 模式"] --> S2["2. 导入与配置 Sprite<br/>Project 检视 .meta (PPU/Filter/Pivot)"]
    S2 --> S3["3. 放置世界精灵<br/>拖入 Scene 2D 或 2D Object > Sprite"]
    S3 --> S4["4. 创建 Canvas 与控件<br/>GameObject > UI (自动建根画布)"]
    S4 --> S5["5. Hierarchy 选排与 Inspector 精修<br/>sibling_index 调序 · RectTransform 锚点"]
    S5 --> S6["6. Scene 2D / Game 多宽高比预览<br/>T 键 RectTool · 16:9 / 9:16 切换"]
    S6 --> S7["7. Play 交互验收与 Stop 还原<br/>Ctrl+P 捕获点击 · 退出无损回滚"]
```

### 3.1 工作流一：新建与打开 2D 场景

1. **可达进入路径（4 条）**：
   - **路径 A（顶栏新建空白 2D 场景）**：`Menu_File ("File")` ▸ `New2DSceneBtn ("New 2D Scene", 快捷键 Ctrl+Alt+N)`（保留原 `Ctrl+N` 新建默认 3D 工作室场景不破坏习惯）。
   - **路径 B（顶栏打开官方 2D 样例）**：`Menu_File ("File")` ▸ `Submenu("file-samples", "Open Sample Scene")` ▸ 置顶新增 `LoadCanvas2DMvpBtn ("Canvas 2D MVP")`（加载 `assets/canvas-2d-mvp/scenes/Main.mscene.ron`）。
   - **路径 C（Project 面板新建 2D 场景资产）**：`ProjCreateBtn ("+")` 或 `ProjectContext` 右键 ▸ `Create` ▸ `AssetCreate_Scene2D ("2D Scene (.mscene.ron)")`，在当前目录生成 `schema_version: 3` 初始模板文件与配对 `.meta`，双击该资产打开。
   - **路径 D（命令行直达）**：`me-editor --mscene assets/canvas-2d-mvp/scenes/Main.mscene.ron`。
2. **执行后界面联动行为**：
   - 若场景未保存且 `scene_dirty == true`，状态栏与 Console 输出覆盖提示（后续可平滑升级保存确认弹窗）；清空旧世界实体与物理句柄。
   - 新建 2D 场景默认生成唯一实体 `Main Camera 2D`（`LocalTransform.translation = [0.0, 0.0, 10.0]`、`CameraProjection::Orthographic`、`orthographic_size = 5.0`、`clear_flags = SolidColor`、`clear_color = [0.08, 0.10, 0.15, 1.0]`）。
   - 自动将编辑器状态切为 2D 就绪态：`state.scene_is_2d = true`、`state.cam_target = Vec3::ZERO`、`state.cam_distance = 12.0`、`state.gizmo_mode = GizmoMode::Rect`（选中相机或精灵时亦可一键切 `W` 平移），并在 `Hierarchy` 默认选中 `Main Camera 2D`。
3. **保存闭环（`Ctrl+S` / `File > Save Scene`）**：
   - 当激活场景来自 `assets/**/*.mscene.ron` 时，原子覆盖原路径并保留 `.meta` 内既有 `AssetGuid`，清除 `TitleBar`、`SceneBreadcrumb`、`HierSceneRoot` 三处的 `*` 脏标记。
   - 当激活场景为内存新建场景或只读 `.mscene` JSON 示例时，写入 `assets/scenes/<scene_stem>.mscene.ron`（自动补齐 `.meta`），在 `StatusBar` 显示 `"Saved scene -> assets/scenes/<scene_stem>.mscene.ron"`。

---

### 3.2 工作流二：导入、配置与放置精灵（Sprite）

1. **资产发现与 `.meta` 导入配置**：
   - **进入路径**：将 `.png / .jpg / .jpeg / .webp` 放入工程 `assets/` 任意子目录（如 `assets/canvas-2d-mvp/Textures/`），按 `Ctrl+R` 或点击 `ProjectBar` 的 `AssetRefreshBtn` 刷新；在 `Project` 单击选中该贴图（此时 `focus_panel = FocusPanel::Project` 且 `!inspector_locked`）。
   - **控件位置（右侧 `Inspector` 切换为 `Sprite Importer` 检视面板，落位于 `inspector_2d.rs`）**：
     - 顶部资产头 `AssetInspHdr`（`44px`）：显示 `ic::IMAGE`（`#4FC1A6`）、文件名、源像素尺寸与格式标签（如 `160 × 160 px · Rgba8Srgb`）。
     - `SpriteImporterBody` 属性行：
       - `SpriteTexTypePickBtn`（`Texture Type`）：`Sprite (2D and UI)`（默认，直通 `Rgba8Srgb` 不走 BC7 块压缩） \| `Default (3D BC7)` \| `Normal Map (BC5)`。
       - `Scrub_SpritePpu`（`Pixels Per Unit`）：数值输入/拖拽框（默认 `100.0`，下界 `1.0`），右侧只读实时换算标签显示世界尺寸（如 `→ 1.60 × 1.60 u`）。
       - `SpriteFilterPickBtn`（`Filter Mode`）：`Linear (Bilinear)` \| `Nearest (Point - Pixel Art)`。
       - `SpritePivotPickBtn`（`Pivot`）：9 向预设下拉（`Center` 默认、`Bottom` 角色脚底、`TopLeft` 等）+ `Scrub_SpritePivot_X / Y`（`[0.0, 1.0]`）。
       - `SpriteSrgbToggle`（`sRGB Color`）：勾选框（默认 `true`）。
     - 操作栏（右对齐）：`SpriteImportRevertBtn ("Revert")`（恢复未保存草稿）与主色高亮 `SpriteImportApplyBtn ("Apply")`（写回 `<image>.meta`、触发 `me-asset` 重烘焙并即时刷新场景内所有引用该 GUID 的 `SpriteRenderer` / `UiImage`）。
     - 底部预览卡 `SpritePreviewBox`（高 `180px`）：深色棋盘格透明背景上居中展示贴图缩略图，叠加蓝青色 `Pivot` 十字准星。

2. **将精灵放置到场景的 4 条操作路径**：

| 方式 | 入口与交互动作 | 生成位置与层级 | 默认组件与命名 |
| --- | --- | --- | --- |
| **方式 A：拖拽至 Scene `2D` 视口** | 从 `ProjectGrid` / `ProjectFolders` 按住左键拖动贴图资产，悬停于 `scene_view`（显示半透明粉框提示 `"Drop to spawn Sprite"`）后松开 | 逆投影光标所在 `XY` 世界坐标 `(world_x, world_y, 0.0)`（开启 `Snap` 时按网格步长对齐），作为根级实体 | 实体名 `<stem>`，挂载 `LocalTransform` + `SpriteRenderer { sprite_guid: Some(guid), sorting_layer: "Default", order_in_layer: 0 }` |
| **方式 B：拖拽至 Hierarchy** | 拖动贴图资产松开于 `HierarchySection` 空白区或目标父实体行上 | 位置 `[0.0, 0.0, 0.0]`；若落在某实体行上则挂为其子节点（若落在 `UiCanvas` 子树内则改为生成 `UiImage` 节点！） | 世界区生成 `SpriteRenderer`，Canvas 子树内智能生成 `RectTransform + UiImage`（`size_delta = 源像素宽高`） |
| **方式 C：菜单新建空精灵** | 顶栏 `GameObject > 2D Object > Sprite`、Hierarchy `+`（`Hier_Create`）`> 2D Object > Sprite`、或 Scene 右键 `Create Object Here > 2D Object > Sprite` | Scene 右键取点击处世界坐标，其余取当前 `cam_target` 中心 `(cam_x, cam_y, 0.0)` | 实体名 `Sprite_<n>`，`sprite_guid = None`（渲染 `1.0 × 1.0` 纯白方块占位），自动选中供右侧拾取贴图 |
| **方式 D：右键快捷入场** | 在 `Project` 右键贴图资产 ▸ `AssetPlaceSpriteBtn ("Place Sprite in Scene")` | 当前 Scene 相机中心 `(cam_x, cam_y, 0.0)` | 同方式 A，记入 `TransactionLog` 支持 `Ctrl+Z` 撤销 |

---

### 3.3 工作流三：创建 Canvas 与 UI 控件

1. **可达进入路径（全编辑器统一菜单结构）**：
   - **顶栏菜单**：`Menu_GameObject ("GameObject")` ▸ `Submenu("go-2d", ic::IMAGE, "2D Object")` / `Submenu("go-ui", ic::LAYOUT_GRID, "UI")`。
   - **Hierarchy 左上 `+` 按钮**：`Hier_Create` ▸ `2D Object ▸` / `UI ▸`。
   - **Hierarchy 右键菜单**：`OpenMenu::HierContext` ▸ `2D Object ▸` / `UI ▸`。
   - **Scene 视口短按右键菜单**：`OpenMenu::SceneContext` ▸ `Create Object Here` ▸ `2D Object ▸` / `UI ▸`。
   - **`UI ▸` 子菜单精确条目与动作 ID**：
     1. `CreateUiCanvasBtn` — `Canvas`（`ic::LAYOUT_GRID`）
     2. `CreateUiPanelBtn` — `Panel`（`ic::SQUARE`，全拉伸半透明底板：`StretchAll`、`UiImage { color: [0.12, 0.15, 0.22, 0.85], corner_radius: 8.0, raycast_target: true }`）
     3. `CreateUiImageBtn` — `Image`（`ic::IMAGE`，居中 `100×100` 纯白 `UiImage`）
     4. `CreateUiTextBtn` — `Text`（`ic::FILE_TEXT`，居中 `200×40` `UiText { text: "New Text", font_size: 24.0, raycast_target: false }`）
     5. `CreateUiButtonBtn` — `Button`（`ic::MOUSE_POINTER_2`，居中 `200×52` 圆角蓝色 `UiImage + UiButton` + 自动内嵌子节点 `Label`：`StretchAll`、`UiText { text: "Button", h_align: Center, v_align: Middle, raycast_target: false }`）

2. **自动建画布与父子挂载确定性矩阵**：

| 创建动作 | 当前 `state.selected` 状态 | 父节点决策与自动补全行为 | 新节点 `Layer` 与 `sibling_index` |
| --- | --- | --- | --- |
| 点击 `UI > Canvas` | 任意 | 始终在场景根级创建独立 `Canvas`（挂载 `RectTransform + UiCanvas(ScreenSpaceOverlay) + CanvasScaler(ScaleWithScreenSize 1920×1080, match=0.5)`） | `Layer = UI (5)`，根级末尾 `max_root_sibling + 1` |
| 点击 `UI > Panel / Image / Text / Button` | 选中实体本身是 `UiCanvas` 或位于某 `UiCanvas` 子树内 | 直接将新控件挂载为**当前选中实体**的最后一个子节点，自动展开父节点折叠箭头 | `Layer = UI (5)`，父节点下 `max_child_sibling + 1` |
| 点击 `UI > Panel / Image / Text / Button` | 未选中实体，或选中了非 UI 的 3D/Sprite/Camera 实体 | 1) 查找场景内首个激活 `UiCanvas`；2) **若不存在，先自动在同一撤销事务内创建根 `Canvas`**；3) 将新控件挂为该 `Canvas` 的末尾子节点并自动选中新控件 | `Layer = UI (5)`，`Canvas` 下 `max_child_sibling + 1` |

---

### 3.4 工作流四：Hierarchy 层级选择、类型过滤与同级调序

1. **行视觉结构（`panels.rs::build_entity_row`，高 `22px`）**：
   ```text
   [👁 15px][🔒 15px][缩进 14px*d][▾ 14px][图标 14px] 实体名称 (或 F2 输入框)        [右侧微章]
   ```
   - **语义图标与右侧微章**：
     - 正交相机：`ic::VIDEO`（`#E8A33D`），微章 `"2D"`（`pk::MUTED`）。
     - 世界精灵（`SpriteRenderer`）：`ic::IMAGE`（`#4FC1A6`），微章显示缩写层序（如 `"BG:0"`、`"GP:5"`、`"FG:-10"`，`FontKind::Mono` `10.5px` `pk::DIM`），无需点开 Inspector 即可一眼核对遮挡关系。
     - 画布根（`UiCanvas`）：`ic::LAYOUT_GRID`（`#38BDF8`），微章 `"Overlay"`（若 `sorting_order != 0` 显示 `"Ord:1"`）。
     - UI 控件：含 `UiButton` 显示 `ic::MOUSE_POINTER_2`（`#F0507A`）；仅含 `UiText` 显示 `ic::FILE_TEXT`（`#60A5FA`）；仅含 `UiImage` 显示 `ic::IMAGE`（`#60A5FA`，若 `clip_children == true` 微章 `"Clip"`）。
   - **失活与隐藏态**：当实体自身或任一祖先 `SceneActive(false)`，或左槽眼睛被点击隐藏时，图标降为 `pk::DIM`（`#5E5E5E`），文字降为 `pk::MUTED`（`#8B8B8B`）。

2. **同级 `sibling_index` 拖拽调序 vs 挂载为子级（2D/UI 核心交互升级）**：
   由于 Canvas 子节点按 `sibling_index` **升序先画、靠后者盖在上方**，Hierarchy 拖拽（`ActiveDrag::HierReparent`）升级为三区判定：
   - 光标位于目标行 **顶部 `0..5px`（上 23%）**：在目标行顶边绘制 `2px` `#F0507A` 水平插入横线，松开后将拖拽实体插入到目标实体**同父级之前**（重排 `sibling_index`）。
   - 光标位于目标行 **中部 `5..17px`（中 54%）**：整行显示既有 `pk::SEL` + `1px #F0507A` 方框，松开后挂接为目标实体的**末尾子节点**。
   - 光标位于目标行 **底部 `17..22px`（下 23%）**：在目标行底边绘制 `2px` `#F0507A` 水平插入横线，松开后插入到目标实体**同父级之后**。
   - **键盘与右键辅助调序**：在 `HierContext` 右键菜单及快捷键新增 `HierMoveUpBtn ("Move Up", Alt+ArrowUp)` 与 `HierMoveDownBtn ("Move Down", Alt+ArrowDown)`，每次与相邻同级兄弟交换 `sibling_index` 并实时刷新画面遮挡。

3. **搜索框类型过滤扩展（`HierarchySearchInput`）**：
   - 占位文案更新为 `"Search or t:Sprite / t:UI"`。
   - `parse_unity_search` 新增匹配词：`t:sprite`、`t:canvas`、`t:ui`（匹配含 `RectTransform` 的全部节点）、`t:image`、`t:text`、`t:button`、`t:camera2d`。

---

### 3.5 工作流五：Inspector 组件检视与属性编辑

右侧 `Inspector` 面板根据选中实体挂载的组件动态组合折叠区块（所有折叠头均配备右侧 `⋮` 组件菜单 `CompContext`：`Reset / Copy / Paste Values / Remove Component`）：

#### 1. `Rect Transform`（自动替代 UI 实体的 3D `Transform`；不可通过 `Remove Component` 移除）
- **根 `UiCanvas` 只读态**：当实体同时挂载 `UiCanvas` 时，顶部显示浅灰信息条 `"Driven by UiCanvas & CanvasScaler"`，只读展示当前求得的 `Width = W_c, Height = H_c, Scale = s_eff, Pivot = (0.5, 0.5)`，所有输入框置灰（`pk::DIM`）禁止手改。
- **普通 UI 子节点可编辑态**：
  - **第一区（锚点九宫格触发器 + 位置尺寸四框）**：
    - 左侧 `RectAnchorPresetBtn`（`54×54px` 按钮，带实时微缩锚点示意图与当前预设名如 `"BottomCenter"`）：点击弹出 `OpenMenu::AnchorPreset` 九宫格面板（含 [canvas-2d-mvp.md](canvas-2d-mvp.md) 2.5 节全部 9 项标准预设：`TopLeft / TopCenter / TopRight / MiddleCenter / BottomLeft / BottomCenter / BottomRight / StretchHorizontalTop / StretchAll`）。面板顶部提示：**按住 `Shift` 点击同步修改 `Pivot`；按住 `Alt` 点击同步贴边归零偏移**。
    - 右侧两行双列数值框（智能随锚框形态切换标签与语义，完全对齐 Unity uGUI）：
      - 当水平非拉伸（`anchor_min.x == anchor_max.x`）时显示 **`Pos X`**（`Scrub_RectPos_X` → `anchored_position.x`）与 **`Width`**（`Scrub_RectSize_W` → `size_delta.x`）；当水平拉伸（`anchor_min.x < anchor_max.x`）时自动切换为 **`Left`**（`Scrub_RectPad_L`）与 **`Right`**（`Scrub_RectPad_R`），内部按 `L = pos.x - pivot.x * size_delta.x, R = -pos.x - (1 - pivot.x) * size_delta.x` 双向无损换算。
      - 当垂直非拉伸（`anchor_min.y == anchor_max.y`）时显示 **`Pos Y`**（`Scrub_RectPos_Y`）与 **`Height`**（`Scrub_RectSize_H`）；当垂直拉伸（`anchor_min.y < anchor_max.y`）时切换为 **`Top`**（`Scrub_RectPad_T`）与 **`Bottom`**（`Scrub_RectPad_B`）。
  - **第二区（精细锚点与轴心折叠行）**：
    - `Anchors Min`：`Scrub_AnchorMin_X / Y`（钳制 `[0.0, 1.0]` 且 `<= anchor_max`）。
    - `Anchors Max`：`Scrub_AnchorMax_X / Y`（钳制 `[0.0, 1.0]` 且 `>= anchor_min`）。
    - `Pivot`：`Scrub_RectPivot_X / Y`（默认 `[0.5, 0.5]`）。

#### 2. `Camera` 正交扩展（`Fold_Camera`）
- 新增首行 `CamProjPickBtn ("Projection")`：`Perspective` \| `Orthographic`。
- 当选择 `Perspective` 时：显示既有 `Slider_CamFov ("Field of View", 15..140°)`。
- 当选择 `Orthographic` 时：**隐藏 `Field of View`**，原位显示 `Slider_CamOrthoSize ("Size", 0.1..50.0)` + 可直接键入任意 `[0.01, 10000.0]` 精确值的 `Scrub_CamOrthoSize`。
- 新增 `CamClearFlagsPickBtn ("Clear Flags")`：`Skybox` \| `Solid Color`（联动 `OpenColor_Camera` 背景色块）。

#### 3. `Sprite Renderer`（`Fold_Sprite`，带启用勾选框 `SpriteEnableToggle`）
- `SpriteAssetPickBtn ("Sprite")`：下拉列出 `None (1x1 White Quad)` 及工程全部精灵贴图（配缩略图标与尺寸），右侧附 `SpritePingAssetBtn ("Ping")` 点击后在 `Project` 面板高亮定位该贴图文件。
- `OpenColor_Sprite ("Color")`：打开通用 RGBA 拾取器（`ColorTarget::SpriteTint`）。
- `Flip` 行：`SpriteFlipXToggle ("[ ] X")` + `SpriteFlipYToggle ("[ ] Y")`。
- `SortingLayerPickBtn ("Sorting Layer")`：下拉选择 `Background (-100)`、`Default (0)`、`Gameplay (100)`、`Foreground (200)`、`Overlay2D (300)`。
- `Order in Layer` 行：`Scrub_OrderInLayer` 整数框 + 右侧快捷微调按钮 `OrderDecBtn ("−")` / `OrderIncBtn ("+")`（单步 `±1`）。

#### 4. `Canvas` 与 `Canvas Scaler`（`Fold_Canvas` / `Fold_CanvasScaler`）
- `CanvasRenderModePickBtn ("Render Mode")`：显示 `Screen Space - Overlay`（MVP 锁定项；下拉置灰预览 `Screen Space - Camera (Phase 2)` 与 `World Space (Phase 2)` 明确路线预期）。
- `CanvasPixelPerfectToggle ("Pixel Perfect")`：勾选框（默认 `true`）+ 同行 `Scrub_CanvasSortOrder ("Sort Order")`。
- `CanvasScaleModePickBtn ("UI Scale Mode")`：
  - 选 `Scale With Screen Size` 时：显示 `Ref Resolution`（`Scrub_RefRes_X = 1920`, `Scrub_RefRes_Y = 1080`）与 `Slider_CanvasMatch ("Match W ↔ H", 0.0..1.0)`。
  - 选 `Constant Pixel Size` 时：隐藏参考分辨率与 Match，显示 `Slider_CanvasScaleFactor ("Scale Factor", 0.25..4.0)`。

#### 5. `UI Image`、`UI Text` 与 `UI Button`
- **`UI Image`（`Fold_UiImage`）**：`UiImgSpritePickBtn ("Source Image")`、`OpenColor_UiImage ("Color")`、`UiImgPreserveAspectToggle ("Preserve Aspect")`（仅当绑定了贴图时启用，空贴图时置灰）、`Slider_UiImgRadius ("Corner Radius", 0..64)`、`UiImgRaycastToggle ("Raycast Target")`、`UiImgClipToggle ("Clip Children")`。
- **`UI Text`（`Fold_UiText`）**：`UiTextInput`（高 `54px` 文本输入区，激活 `FocusedInput::InspectorUiText`，支持 `cosmic-text` 中文 IME 预编辑串显示）、`Scrub_UiFontSize ("Font Size")`、`Slider_UiLineHeight ("Line Height", 0.8..2.5)`、`OpenColor_UiText ("Color")`、两组三段式对齐按钮 `UiAlignH_{Left,Center,Right}` + `UiAlignV_{Top,Middle,Bottom}`、`UiTextWrapToggle ("Word Wrap")`、`UiTextRaycastToggle ("Raycast Target"，默认关闭)`。
- **`UI Button`（`Fold_UiButton`）**：`UiBtnInteractableToggle ("Interactable")`、`Normal / Hovered / Pressed / Disabled` 四枚紧凑色块（`ColorTarget::Btn{Normal,Hover,Press,Disabled}`），以及底部带边框的 **`On Click ()` 事件绑定卡**：
  - `UiBtnActionPickBtn ("Action")` 下拉切换五种绑定模式：
    1. `None`（无参数行）
    2. `Set Text` → 显示 `Target Entity` 拾取/输入框 + `Text Template` 输入框（支持 `{clicks}` 占位）
    3. `Toggle Entity Active` → 显示 `Target Entity` 拾取/输入框
    4. `Swap Sprite Order & Counter` → 显示 `Counter Text`、`Target Sprite`、`Alt Order` 三个精确字段（对应 MVP 锁定样例）
    5. `Script Callback` → 显示 `JS Function` 函数名输入框（当 `ScriptHost.enabled == false` 时显示柔和提示 `"Will auto-enable ScriptHost on Play"`）。

---

### 3.6 工作流六：Scene `2D` 编辑视口与 Game 实时预览

1. **Scene 视口（`view_id: 0`）的 2D 工具栏与视觉辅助线**：
   - **左侧 `SceneToolsOverlay`**：在 `Q (View)`、`W (Move)`、`E (Rotate)`、`R (Scale)` 右侧紧接新增第 5 个模式按钮 **`GizmoRectBtn`（图标 `ic::SQUARE_DASHED`，快捷键 `T`，对应 `GizmoMode::Rect`）**。
   - **右侧 `SceneViewOverlay`**：点击 `Scene2DBtn ("2D")`（或双击 UI 节点自动切入 `2D`）后：
     - 按钮高亮为 `pk::PRESSED` 底色 + `pk::PINK` 文字；
     - 右上角隐藏 3D 三轴旋转球（`OrientationGizmo`），避免遮挡右上角 HUD 控件（如 `TopRight_BadgeIcon`）；
     - 视口背景切换为 `XY` 平面双尺度抗锯齿正交网格（红色 `X` 轴水平向右、绿色 `Y` 轴垂直向上）；
     - **导航手势**：禁用右键自由俯仰旋转；`MMB` 拖拽、`Space + LMB` 拖拽、`Q` 模式 `LMB` 拖拽或 `RMB` 拖拽统一映射为 `XY` 平面平滑平移；滚轮按指数倍率缩放正交视口高度。
   - **三层 2D 线框叠加（受 `ToggleGizmosBtn` 控制）**：
     1. **正交相机视锥框**：以 `#E8A33D` 虚线绘制激活 `Orthographic` 相机的世界可视边界 `[-w, +w] × [-h, +h]`。
     2. **根画布参考框**：按 `1 世界单位 = 100 画布参考像素`（即 `1920×1080` 对应 `19.2 × 10.8` 单位矩形，左下角位于 `(0, 0)` 或居中对齐平面）绘制 `1.2px #38BDF8` 实线画布外框与左上角标题 `"⊞ HUD_Canvas (1920×1080)"`。
     3. **`RectTool (T)` 交互控制框**：选中任一 `RectTransform` 或 `SpriteRenderer` 时，绘制 `2px #FF8E26` 选中外框、四角 + 四边共 8 个 `6×6px` 白底蓝边缩放手柄、轴心圆环（可拖拽改变 `pivot`）及父内锚框四角处的蓝青色（`#38BDF8`）四瓣锚标。拖拽内部平移 `anchored_position`，拖拽角柄缩放 `size_delta`（按住 `Shift` 等比缩放，按住 `Ctrl` 吸附父边缘/中心线），松开鼠标一次性提交 `TransactionLog` 撤销批次。
   - **按 `F` 聚焦（`focus_selected` 2D 分支）**：在 `scene_is_2d == true` 下选中 `SpriteRenderer` 或 `RectTransform` 按 `F`，相机 `cam_target.(x,y)` 平移至该元素中心，并将缩放高度自适应调整为元素包络高的 `2.2` 倍。

2. **Game 视口（`view_id: 2`）多分辨率自适应预览**：
   - `GameAspectBtn` 提供 `Free Aspect / 16:9 / 16:10 / 4:3 / 9:16 Portrait` 五档切换；非 `Free` 模式下 `GameViewportStage` 以 `#0D0D0F` 信箱黑边居中裁切出精确宽高比的 `game_view` 槽位。
   - 切换任意宽高比（如 `16:9` → `9:16`）时，`CanvasScaler` 在同一帧内重算 $(W_c, H_c)$，所有锚定在四角或底边的 UI 控件紧贴黑边以内的有效视口边缘，**绝不落入黑边或越出面板**。
   - 开启 `GameStatsBtn ("Stats")` 后，右上角 `GameStatsOverlay` 展示五项实时指标：`Graphics (FPS / ms)`、`Screen (gw × gh · Aspect)`、`Canvas (W_c × H_c · s_eff)`、`2D Sprites (batches / quads)`、`UI Overlay (batches / primitives)`。

---

### 3.7 工作流七：Play / Pause / Step / Stop 运行验证闭环

```mermaid
stateDiagram-v2
    [*] --> EditMode: 启动编辑器 / 加载场景
    EditMode --> PlayActive: 点击 PlayButton 或按 Ctrl+P<br/>(保存 SceneAsset v3 快照 · 清零 UI 瞬态)
    PlayActive --> PlayGameFocused: 左键点击 game_view 有效槽位<br/>(捕获游戏键鼠 · 屏蔽 Q/W/E/R/T/F/Del)
    PlayGameFocused --> PlayActive: 按 Esc 或点击 Hierarchy/Inspector/Scene<br/>(释放游戏输入焦点 · 保持运行)
    PlayActive --> PlayPaused: 点击 PauseButton 或 Ctrl+Shift+P<br/>(冻结物理/脚本与 UiButton 点击状态机)
    PlayGameFocused --> PlayPaused: Ctrl+Shift+P
    PlayPaused --> PlayActive: 再次点击 PauseButton 或 Ctrl+Shift+P
    PlayPaused --> PlayPaused: 点击 StepButton 或 Ctrl+Alt+P (单步推进 fixed_dt)
    PlayActive --> EditMode: 点击 Stop(PlayButton) 或按 Ctrl+P<br/>(销毁运行态 · 原子恢复快照与 stable_id 选中对象)
    PlayGameFocused --> EditMode: 按 Ctrl+P
    PlayPaused --> EditMode: 点击 Stop 或按 Ctrl+P
```

1. **进入 Play 的视觉反馈**：
   - `TitleBar` 与 `StatusBar` 底色由 `#181818` 切换为酒红暗紫 `pk::TITLE_PLAY`（`#281720`），`TitleBar::line` 与 `PlayTransportPill` 描边变为高亮 `pk::PINK`（`#F0507A`），`PlayButton` 图标由 `▶`（`ic::PLAY`）变为停止方块 `■`（`ic::SQUARE`）。
   - 若勾选了 `Maximize On Play`，`game_view` 自动全工作区最大化；若在 `Default` 单视口下且 `Game` 未前台激活，自动切到 `Game` 页签；若在 `2 by 3` 同屏布局下，**保持 `Scene` 与 `Game` 上下同时可见**（方便在下方点击 UI 按钮的同时观察上方 `Scene` 内精灵层级实时跳变！）。
2. **Play 态输入焦点捕获与释放**：
   - 左键点击 `game_view` 有效画面区域时，`focus_panel = FocusPanel::Game` 且激活游戏输入捕获：`game_view` 四周绘制 `1.5px #F0507A` 聚焦细框，`StatusBar` 右侧显示 `"PLAYING · Game Input (Esc to release)"`。
   - 捕获期间，光标在 `game_view` 内的归一化坐标 $(u, v)$ 与鼠标左键按下/释放实时驱动 `UiButton` 四态状态机（`Normal / Hovered / Pressed / Disabled`），同时屏蔽编辑器单键快捷键（`Q/W/E/R/T/F/Del/1..7`），防止游戏操作误改编辑器工具。
   - 按 **`Esc`** 键或鼠标点击 `Hierarchy / Inspector / Scene / Console` 任一面板，立即释放游戏输入捕获并清空按钮悬停/按下瞬态，而游戏继续运行；按 **`Ctrl+P`** 在任何焦点下均直接退出 Play 模式。
3. **Stop 无损回滚**：
   - 退出 Play 时从 `edit_snapshot`（`SceneAsset` v3）完整恢复全部实体的 `LocalTransform`、`sibling_index`、正交相机参数、`SpriteRenderer.order_in_layer`、`RectTransform`、`UiText.text` 原文及 `UiButton` 状态，并通过 `stable_id` 还原进入 Play 前选中的实体与检视滚动条状态。

---

## 4. 快捷键与面板焦点路由全表

| 快捷键 | 作用域 / 焦点前置条件 | 触发行为 | 冲突屏蔽规则 |
| --- | --- | --- | --- |
| `Ctrl+N` / `Ctrl+Alt+N` | 全局（`FocusedInput::None`） | 新建默认 3D 场景 / **新建空白 2D 正交场景** | 文本输入聚焦时忽略单键，组合键先提交草稿 |
| `Ctrl+S` | 全局 | 原地原子保存当前 `.mscene.ron`（并维护配对 `.meta`） | Play 模式下禁止覆盖编辑源场景（状态栏提示先 Stop 再保存） |
| `Ctrl+Z` / `Ctrl+Y` | 全局 | 撤销 / 重做（覆盖实体增删、层级调序、Gizmo/`RectTool` 拖拽、属性修改） | 输入框聚焦时优先处理编辑态取消或提交 |
| `Ctrl+P` | 全局（最高优先级） | 切换 `Play` ↔ `Stop`（即使处于 `Game` 输入捕获态亦立即生效） | 不被游戏内按键拦截 |
| `Ctrl+Shift+P` / `Ctrl+Alt+P` | 全局 | 切换 `Pause` / 单帧 `Step` | — |
| `Shift+Space` | 全局（非文本输入） | 切换当前 `FocusPanel` 停靠页签全工作区最大化 / 还原 | 窄屏检视与全屏预览核心快捷键 |
| `Ctrl+1` .. `Ctrl+5` | 全局 | 聚焦或打开 `Scene(1) / Game(2) / Inspector(3) / Hierarchy(4) / Project(5)` | — |
| `Q / W / E / R / T` | 编辑态且非 RMB 漫游 | 切换 `View(Q) / Move(W) / Rotate(E) / Scale(R) / RectTool(T)` | **Play 态 `Game` 捕获期间及任何 `FocusedInput != None` 时严格屏蔽** |
| `2` *(新增可选)* 或点 `Scene2DBtn` | `FocusPanel::Scene` | 一键切换 `Scene` 视口 `2D` 正交模式 ↔ `3D` 透视模式 | 仅在 `FocusPanel::Scene` 生效（原 `1..7` 调试着色移至菜单或保留非 2D 态） |
| `F` | `FocusPanel::Scene \| Hierarchy` | 将 `Scene` 相机居中缩放聚焦至选中 3D 网格、2D 精灵或 UI `RectTransform` | Play 态 `Game` 捕获时屏蔽 |
| `F2` | `Hierarchy` vs `Project` | `Hierarchy` 内联重命名实体；`Project` 内联重命名资产（同步重命名 `.meta`） | 按 `Enter` 提交、按 `Esc` 放弃草稿 |
| `Delete` | 面板感知（`FocusPanel`） | `Hierarchy/Scene` 删除选中实体；`Project` 删除资产及 `.meta`；`Timeline` 删关键帧 | 主激活相机受保护时给出 `WARN` 提示 |
| `Ctrl+D` | `Hierarchy` vs `Project` | 复制选中实体（含完整子树与 2D/UI 组件）或复制选中资产文件 | — |
| `Ctrl+X / C / V / Ctrl+Shift+V` | 非 `Project` 面板 | 剪切 / 复制 / 同级粘贴 / **粘贴为选中节点子级（`Paste As Child`）** | 粘贴 UI 节点至非 Canvas 时自动挂入最近 `Canvas` |
| `Alt+ArrowUp` / `Alt+ArrowDown` | `FocusPanel::Hierarchy` | 在同一父节点内将选中实体 `sibling_index` 上移 / 下移一位（实时改变 UI/Sprite 叠放次序） | 越过首尾边界时静默钳制 |
| `ArrowUp / Down / Left / Right` | `FocusPanel::Hierarchy` | 上下切换选中行；左右折叠/展开含子节点的 `Canvas` 或容器节点 | — |
| `Esc` | 全局分层级响应 | 1) 取消当前文本输入草稿 → 2) 关闭展开菜单/弹窗 → 3) 取消拖拽 → 4) **释放 Play 态 `Game` 输入捕获** | 按优先级逐层消费一次 |

---

## 5. 交互状态、空白状态与错误状态规范

### 5.1 控件五态与游戏按钮四态视觉表

| 组件类型 | Default（默认） | Hover（悬停） | Focused（键盘聚焦） | Active / Pressed（按下） | Disabled / Read-Only（禁用） |
| --- | --- | --- | --- | --- | --- |
| 编辑器按钮 (`kit::text_btn / icon_btn`) | 透明或 `#2A2A2A`，描边 `#3A3A3A`，字 `#CCCCCC` | 底 `#2A2D2E`（`pk::HOVER`），字 `#E7E7E7` | 描边 `1px #F0507A` | 底 `#37373D`（`pk::PRESSED`），激活态字/标 `#F0507A` | 底 `#202020`，字/标 `#5E5E5E`（`pk::DIM`），不响应点击 |
| 数值/文本输入框 (`field_box / search_box`) | 底 `#2A2A2A`，描边 `#3A3A3A`，字 `#E7E7E7` | 描边 `#8B8B8B`（数值框显示左右拖拽提示） | 描边 `1px #F0507A`，白字 `#FFFFFF` + 光标/IME 下划线 | 横向拖拽 Scrub 期间保持 `#F0507A` 描边 | 底 `#202020`，描边 `#2D2D2D`，字 `#5E5E5E` |
| Hierarchy / Project 树行 (`tree_row`) | 透明底，字 `#CCCCCC` | 底 `#2A2D2E`（显示左槽 `👁 / 🔓` 浅灰图标） | 选中且面板聚焦：底 `pk::SEL` + `1px pk::SEL_BORDER`，白字 | 拖拽悬停插入：上/下 `2px #F0507A` 线或整行粉框 | 失活实体：图标 `#5E5E5E`，字 `#8B8B8B`；面板失焦选中：底 `#2C2C2C` |
| 游戏内 `UiButton`（仅 Play 未暂停态） | `UiImage.color × normal_color`（默认 `×[1,1,1,1]`） | `× hovered_color`（默认 `[0.92, 0.95, 1.0, 1.0]`） | — | `× pressed_color`（默认 `[0.76, 0.80, 0.88, 1.0]`；按住移出框外临时退回 `Normal`） | `interactable=false`：`× disabled_color`（`[0.55,0.55,0.58,0.65]`），仍拦截射线不穿透底层 |

### 5.2 八类空白态与异常错误态兜底矩阵

| 编号 | 场景与触发条件 | 目标面板位置 | 视觉呈现与文案 | 恢复入口 / 防护机制 |
| --- | --- | --- | --- | --- |
| **E-01** | **场景无激活相机**（所有 `Camera3D` 被删除、`active=false` 或 `SceneActive(false)`） | `Game` 视口中央（`GameViewportStage`） | 居中展示琥珀色相机图标 `🎥`、主标题 `"Display 1 — No cameras rendering"`、副标题 `"Add or activate a Camera to render this view"` | 下方附带圆角快捷按钮 `GameCreateCam2DBtn ("+ Create Orthographic 2D Camera")`，点击立即创建默认 2D 相机并恢复画面（注意：`ScreenSpaceOverlay` Canvas 虽可独立绘制，仍保留顶部无世界相机黄条提示） |
| **E-02** | **完全空场景**（`Hierarchy` 中 `0` 个实体） | `HierarchyBody` 空白区 | 在根节点下方显示柔和引导文案 `"Scene is empty"` 与两枚并排快捷按钮：`"+ 2D Sprite"`、`"+ UI Canvas"` | 点击任一按钮或右键空白区即可零门槛起步 |
| **E-03** | **未选中任何对象**（`selected == None` 且无聚焦资产） | `InspectorBody` | 沿用既有居中双行空态（`inspector_panel.rs:64`）：`"No selection"` + `"Select a GameObject or Asset"` | 在 Hierarchy、Scene 或 Project 单击任意项即切换 |
| **E-04** | **Project 空文件夹或过滤无结果** | `ProjectGrid` | 复用并细化 `project_panel.rs:275`：空目录显示 `"This folder is empty (Drop .png Sprites or Right-click -> Create)"`；过滤无果显示 `"No matching assets"` + `[Clear Filter]` 按钮 | 点击 `[Clear Filter]` 清空搜索词并重置 `AssetTypeFilter::All` |
| **E-05** | **Sprite 贴图引用为空 vs 资产 GUID 丢失** | `Scene` / `Game` / `Inspector` | • **`sprite_guid == None`（正常空态）**：渲染纯白矩形乘 `color`，拾取框显示 `"None (Solid Quad)"`。<br/>• **`sprite_guid == Some(guid)` 但文件被外部删除/丢失（错误态）**：视口渲染醒目洋红棋盘占位框（`#FF00FF` 半透明 + 虚线框），Inspector 拾取框描边变红 `#F04D58` 显示 `"⊗ Missing (<last_path>)"` | Console **仅在加载时记录单条 `WARN`**（严禁每帧刷屏日志）；点击红色拾取框可直接重绑新贴图或选 `None` |
| **E-06** | **孤立 UI 控件**（带 `RectTransform` 的实体被拖出 `Canvas` 挂到根级或普通 3D 实体下） | `Inspector` `RectTransform` 顶部 | 显示琥珀色告警卡片（底 `#261F14`，描边 `#F5A524`）：`"⚠ UI element has no parent Canvas and will not render."` | 卡片内附 `FixOrphanUiBtn ("[Move Under Nearest Canvas]")` 一键挂回首个 `UiCanvas`（无画布则自动新建） |
| **E-07** | **零尺寸或负 `size_delta` 钳制**（拉伸内边距过大导致 `S_raw <= 0`） | `Scene (2D)` 与 `Inspector` | 布局器安全钳制像素宽高 `>= 0.0` 不产生反转四边形或 NaN；Scene `2D` 仍在轴心处保留 `8×8px` 橙色十字锚标保证可鼠标拾取拖大；Inspector 对应框显示黄色细描边与 `"Clamped to 0"` 提示 | 拖动手柄或改小边距立即恢复正常尺寸 |
| **E-08** | **Play 模式中尝试按 `Ctrl+S` 保存场景或编辑属性** | `Inspector` 顶部 & `StatusBar` | Play 期间 `Inspector` 顶部常驻细提示条 `"▶ Playing — Scene edits will revert on Stop"`；若按 `Ctrl+S`，拦截写盘并在 `StatusBar` 提示 `"WARN: Exit Play Mode (Ctrl+P) before saving scene"` | 防止把运行期临时计数值或测试位移意外覆写进磁盘 `.mscene.ron` |

---

## 6. 窄窗口与分屏挤压自适应布局规范

针对小尺寸显示器、半屏并排（如左代码编辑器 + 右 `me-editor` `960px` 宽）及 `2 by 3` 多列分屏场景，制定三级精确像素断点规则（直接修复现有 `workspace.rs:173` 顶栏固定左界与 `viewport_tabs.rs:236,276` 视口左右浮条窄屏重叠问题）：

### 6.1 全局窗口与面板响应式断点矩阵

| 面板 / 区域 | 标准宽屏态（Tier L）<br/>窗口 `W >= 1360px` | 紧凑桌面态（Tier M）<br/>`1024px <= W < 1360px` | 超窄分屏态（Tier S）<br/>`800px <= W < 1024px` |
| --- | --- | --- | --- |
| **`TitleBar`（`workspace.rs`）** | 7 顶栏菜单 + `240px` 场景胶囊 + `90px` `PlayTransportPill` 居中 + 右侧 `LayoutMenuBtn` + 3 窗口键 | 当 `W < 1120px` 时，`TitleDragArea` 场景名胶囊宽度由 `240px` 线性收缩至 `136px`（启用 `ellipsis: true`），动态重算 `group_x` 确保与右侧 `LayoutMenuBtn` 保持 `>= 12px` 间距 | 当 `W < 920px` 时，**隐藏顶栏冗余场景名胶囊**（场景名与 `*` 仍完整显示于 `HierSceneRoot` 与 `SceneBreadcrumb`），**100% 保留 `90px` `PlayTransportPill` 可点击** |
| **`ScenePane` 悬浮条（按视口宽 `vp_w` 响应）** | `vp_w >= 580px`：左 `SceneToolsOverlay`（`Q/W/E/R/T` + 图文 `Pivot/Local` + `Snap` ≈ `322px`）与右 `SceneViewOverlay`（`2D` + 图文 `Shading` + 3 图标 ≈ `226px`）同行位于 `y = 10px` | `420px <= vp_w < 580px`：`HandlePivotBtn`、`HandleSpaceBtn`、`ShadingBtn` **自动收起文字标签仅保留图标**（左条缩至 `~220px`，右条缩至 `~156px`，总宽 `376px`），单行零重叠 | `vp_w < 420px`：右侧 `SceneViewOverlay` **自动换至第二行**（`x = 12px, y = 46px`），两排工具条均在视口内完整可点，绝不互相遮盖或裁出右边界 |
| **`GameToolbar`（按 `GamePane` 宽 `gw` 响应）** | `gw >= 520px`：完整显示 `Display 1` + `Aspect ▾` + `Maximize On Play` + `Mute Audio` + `Stats` + `Gizmos` | `360px <= gw < 520px`：隐藏静态 `Display 1` 文本；`Maximize On Play` 缩写为 `Max`，`Mute Audio` 变为纯图标按钮 `ic::BELL` | `gw < 360px`：仅保留核心 `GameAspectBtn`、`Max`（图标）、`Stats`、`Gizmos` 四钮，`GameStatsOverlay` 宽度由 `224px` 自适应收缩为 `(gw - 16).min(224)` |
| **`ProjectBody`（`project_panel.rs`）** | `w >= 420px` 且开启双栏：左 `196px` 目录树 + 右缩略图网格，`ProjectSearchWrap` 宽 `140..220px` | `w < 420px`：自动折叠左侧目录树，切换为高密度 `22px` 单栏列表（既有 `project_panel.rs:29` 机制）；面包屑中间层级折叠为 `… ▸ 当前文件夹` | `w < 280px`：隐藏底部 `Slider_ProjZoom` 滑条（因已强制列表态），搜索框最小保底 `96px` |
| **`InspectorBody`（按面板宽 `iw` 响应）** | `iw >= 300px`：`LABEL_W = 96px`；`RectTransform` 左侧 `54×54px` 锚点框与右侧 `2×2`（`PosX/Y + W/H`）并排 | `260px <= iw < 300px`：`LABEL_W` 缩至 `76px`，组件体内边距由 `[18, 2, 12, 10]` 缩至 `[12, 2, 8, 8]` | `iw < 260px`：`LABEL_W = 68px`；`RectTransform` 锚点触发器改为占满单行的紧凑条形按钮 `⊞ Preset: BottomCenter ▾`，其下分行排布 `[Pos X][Pos Y]` 与 `[Width][Height]`，保证每个数字框宽 `>= 64px` |
| **递归分屏保底与最大化突围** | 任意分屏滑条范围 `ratio ∈ [0.10, 0.90]` | 叶子面板硬下界 `min_width = 80px, min_height = 64px`（`dock_host.rs:107,133`），超出内容交由虚拟列表与 `InspectorBody` 滚轮滚动 | 用户在窄窗聚焦任意面板按 **`Shift+Space`**（或双击页签）立即 `100%` 铺满主工作区精修，再按 `Shift+Space` 恢复原分屏比例 |

---

## 7. 实现与第二阶段 UI 审核走查检查表（Checklist）

主程序完成实现后，UE 设计师将依据本表逐项对照源码与实机画面执行第二阶段【实现后界面审核】（全部达成判【通过】，任一偏离输出定位到文件与节点 ID 的整改项）：

### A. 菜单入口、场景生命周期与架构合规
- [ ] **CHK-01（新建与样例入口）**：`menus.rs` 中 `File` 菜单已提供 `New 2D Scene (Ctrl+Alt+N)` 与 `Open Sample Scene > Canvas 2D MVP`，点击后自动置 `scene_is_2d = true` 并居中显示正交视口。
- [ ] **CHK-02（2D/UI 创建菜单全覆盖）**：`GameObject` 顶栏菜单、`Hier_Create (+)`、`HierContext` 右键、`SceneContext > Create Object Here` 四处同步提供 `2D Object ▸ Sprite`、`Camera ▸ Orthographic 2D Camera` 与 `UI ▸ Canvas / Panel / Image / Text / Button`。
- [ ] **CHK-03（自动建画布与内嵌文本）**：无 `UiCanvas` 时创建 `Image / Text / Button / Panel` 会自动先生成根 `Canvas (ScreenSpaceOverlay, 1920×1080)` 并在同一撤销批次内挂载子控件；新建 `Button` 自动附带 `StretchAll` 且 `raycast_target = false` 的子 `Label`。
- [ ] **CHK-04（原地保存修复）**：`Ctrl+S` 在已打开 `assets/**/*.mscene.ron` 上执行原子原地保存并保留 `.meta` GUID，清除三处 `*` 脏标记，不再硬编码写入 `tmp/docs-artifacts/editor_saved.mscene.ron`。
- [ ] **CHK-05（架构与单文件行数门禁）**：新增 UI 代码拆分至 `inspector_2d.rs`、`rect_tool.rs` 等独立模块，`python scripts/check-arch.py` 输出 `0 error(s), 0 warning(s)`，`me-ui` 保持物理零 ECS 依赖。

### B. Hierarchy 与 Project 面板交互
- [ ] **CHK-06（2D/UI 图标与层序微章）**：Hierarchy 对正交相机、Sprite、Canvas、Image、Text、Button 分别渲染对应语义色图标，并在行尾显示紧凑排序微章（如 `GP:5`、`Overlay`）。
- [ ] **CHK-07（同级 `sibling_index` 调序）**：Hierarchy 支持通过拖拽至行上下边缘（显示 `2px #F0507A` 插入横线）或 `Alt+Up / Alt+Down` 调整同父节点下的 `sibling_index`，且 Canvas 与同层 Sprite 遮挡次序即时联动更新。
- [ ] **CHK-08（类型搜索过滤）**：Hierarchy 搜索框支持 `t:sprite`、`t:canvas`、`t:ui`、`t:button`、`t:text` 过滤。
- [ ] **CHK-09（精灵拖拽入场与 `.meta` 联动）**：从 Project 拖拽 `.png/.jpg/.webp` 到 `scene_view` 可在光标世界坐标生成 `SpriteRenderer` 实体；在 Project 重命名或删除精灵贴图时同步迁移/清理配对 `.meta`。

### C. Inspector 检视器与 `Sprite Importer`
- [ ] **CHK-10（`Sprite Importer` 面板）**：在 Project 单击贴图资产时，Inspector 展示 `Sprite Importer`（含 `Pixels Per Unit`、实时世界尺寸换算、`Filter Mode: Linear/Nearest`、`Pivot` 预设、`Revert / Apply` 及棋盘格缩略图预览），点击 `Apply` 写回 `.meta` 并即时刷新视口采样效果。
- [ ] **CHK-11（`Transform` ↔ `Rect Transform` 自动切换）**：选中含 `RectTransform` 的实体时隐藏 3D `Transform`，展示 `Rect Transform`；选中根 `UiCanvas` 时字段置灰只读显示逻辑分辨率；选中 3D 实体时原样展示 `Transform`。
- [ ] **CHK-12（九宫格锚点预设与动态边距标签）**：点击 `RectAnchorPresetBtn` 弹出 9 项标准预设浮层（支持 `Shift` 同步 Pivot、`Alt` 同步贴边）；切换点锚与拉伸锚时，输入框标签在 `Pos X / Pos Y / Width / Height` 与 `Left / Top / Right / Bottom` 之间准确自动切换且数值双向无损换算。
- [ ] **CHK-13（正交相机检视器）**：`Camera` 组件切换 `Projection = Orthographic` 时隐藏 `Field of View`、展示 `Size` 与 `Clear Flags (SolidColor / Skybox)`。
- [ ] **CHK-14（`Sprite Renderer` 检视器）**：完整提供启用开关、`Sprite` 拾取 + `Ping`、`Color`、`Flip X/Y`、`Sorting Layer` 五档下拉与 `Order in Layer` 拖拽/步进修改。
- [ ] **CHK-15（`Canvas / Image / Text / Button` 检视器）**：完整提供 `CanvasScaler` 双模式切换、`UiImage` 圆角/等比/裁剪/射线开关、`UiText` 中文 IME 输入与 3×3 对齐切换、`UiButton` 四态颜色拾取与 `On Click ()` 动作配置卡。
- [ ] **CHK-16（防吞点击命名合规）**：新增所有按钮、色块、锚点格内部纯装饰子节点名称 100% 包含 `"::"`，无任何按钮出现“点中文字或图标无反应”的命中盲区。

### D. Scene `2D`、Game 视口与 Play/Stop 闭环
- [ ] **CHK-17（`RectTool` 与 `Scene 2D` 视图）**：`SceneToolsOverlay` 新增 `T`（`GizmoRectBtn`）；开启 `2D` 后显示 `XY` 平面网格、隐藏右上角 3D 旋转球、绘制正交相机虚线框与根画布蓝青色参考框，拖拽 `RectTool` 手柄可缩放平移 UI 矩形并支持 `Ctrl+Z` 撤销。
- [ ] **CHK-18（Game 多宽高比与 `Stats`）**：切换 `16:9 / 9:16 / 4:3 / Free` 时信箱黑边裁切准确，UI 控件严格锚定在有效槽位内无越界或文字穿透；`Stats` 浮层正确统计 2D/UI 批次。
- [ ] **CHK-19（Play 输入捕获与按钮四态）**：编辑态与 `Pause` 态点击 `Game` 视口不误触 `UiButton.on_click`；Play 未暂停态点击 `Game` 视口显示聚焦提示、屏蔽 `Q/W/E/R/T/F/Del`、准确执行“内按内放触发、内按外放取消、子 `UiText` 不抢点击”状态机，按 `Esc` 可释放焦点。
- [ ] **CHK-20（Stop 原子还原）**：Play 期间触发的按钮计数、文本变更、精灵 `order_in_layer` 翻转及临时属性改动，在点击 `Stop`（或再按 `Ctrl+P`）后 100% 恢复至进入 Play 前的快照值，且原选中实体保持选中。

### E. 空错兜底与窄窗自适应
- [ ] **CHK-21（空态与异常态兜底）**：无激活相机显示 `No cameras rendering` + 一键建 2D 相机按钮；丢失 Sprite GUID 显示洋红占位与红色拾取框且 Console 不刷屏；孤立 `RectTransform` 显示琥珀色告警与一键挂回 Canvas 按钮。
- [ ] **CHK-22（窄窗口零重叠）**：将窗口缩窄至 `1024×720` 与 `880×640`（以及 `2 by 3` 分屏下），`TitleBar` 播控胶囊不与右侧布局按钮重叠，`Scene` 左右悬浮工具条自动收缩为纯图标或双排换行无互压，`Inspector` 数值框不挤扁截断。
