# 原生 Hub 新建工程模板扩展（Pixel 2D / Empty）交互与视觉规范

- **任务编号**：`task_ce72faa7`
- **权威系统规格**：[native-hub-extra-templates.md](native-hub-extra-templates.md)
- **关联视觉基线**：[native-hub-project-launch-ue.md](native-hub-project-launch-ue.md) · [native-hub-polish-ue.md](native-hub-polish-ue.md)
- **源码锚点**：[shell.rs](../../crates/me-hub/src/shell.rs) · [new_project_modal.rs](../../crates/me-hub/src/new_project_modal.rs) · [projects_view.rs](../../crates/me-hub/src/projects_view.rs) · [input.rs](../../crates/me-hub/src/input.rs) · [state.rs](../../crates/me-hub/src/state.rs) · [install.rs](../../crates/me-hub/src/install.rs) · [headless_ui.rs](../../crates/me-hub/src/headless_ui.rs)

---

## 1. 设计目标、默认策略与模块边界

本规范复用现有 `NewProjectModal` 单步新建向导、工程列表与详情侧栏布局，将工程模板从 2 项扩展至 4 项（新增 `Pixel 2D` 与 `Empty`），并定义列表徽章、键盘网格导航、窄窗高度预算、长路径截断、跨版本旧引擎拒绝与启动失败恢复交互。

1. **双端默认模板拆分铁律（零回归契约）**：
   - **Hub GUI 默认模板**：用户点击 `HubNewProjectBtn`、空态 `HubEmptyNewBtn` 或按 `Ctrl+N` 打开 `NewProjectModal` 时，`Draft.template` 默认选中 **`ProjectTemplate::Canvas2D`（`TemplateCard_2D`）**。
   - **CLI 无参默认模板**：`me-cli new <dir>` 在省略 `--template` 时继续默认生成 **`ProjectTemplate::Basic3D`（`"3d"`）**，确保既有自动化脚本与 CI 100% 零回归；`me-hub project new` 继续要求显式传入 `--template 2d|pixel-2d|3d|empty`。
2. **架构与文件门禁（严守 [check-arch.py](../../scripts/check-arch.py)）**：
   - `crates/me-hub` 维持零 `me-ecs` / `me-app` / `serde_json` 依赖，全部 `.rs` 源文件保持 `< 500` 行（低于 `600` 行软上限）。
   - 自绘 UI 命中与圆角铁律：`TemplateCard_*` 与 `ProjRow_*` 内部所有装饰、徽章、标题与简介子节点 ID 必须以 `"{parent_id}::"` 命名，使 `Layout::hit` 精确冒泡回父交互节点；所有 `<= 4.0 px` 指示条或细线装饰必须显式设置 `corner_radius: 0.0`。

---

## 2. 四模板视觉标识、空态文案与首帧预期

### 2.1 模板色板、向导卡片与列表／详情映射矩阵

在 [shell.rs](../../crates/me-hub/src/shell.rs) 既有语义色基础上新增 `MINT = rgb(0x34d399)`（`Pixel 2D`）与 `SLATE = rgb(0x94a3b8)`（`Empty`）：

| `ProjectTemplate` | CLI / RON 令牌 | 向导卡片 ID | 卡片标题 | 向导卡片简介（单行精确文案） | 列表徽章 (`ProjRow_<i>::template`) | 主题色 Token | 详情栏文案 (`HubDetails::2`) |
| --- | --- | --- | --- | --- | --- | --- | --- |
| `Some(Canvas2D)` *(GUI 默认)* | `"2d"` | `TemplateCard_2D` | `Canvas 2D Starter` | `Orthographic camera, 4 Sprites, Canvas HUD and script SDK` | `2D` | `CYAN` (`#38BDF8`) | `Schema v1 · Canvas 2D` |
| `Some(Pixel2D)` | `"pixel-2d"` | `TemplateCard_Pixel2D` | `Pixel 2D` | `320x180 pixel-perfect camera, 32 PPU Nearest sprites and Tiled stage` | `PX` | `MINT` (`#34D399`) | `Schema v1 · Pixel 2D` |
| `Some(Basic3D)` *(CLI 默认)* | `"3d"` | `TemplateCard_3D` | `Basic 3D` | `Perspective camera, directional light, ground and HeroCube` | `3D` | `PURPLE` (`#C792EA`) | `Schema v1 · Basic 3D` |
| `Some(Empty)` | `"empty"` | `TemplateCard_Empty` | `Empty` | `Clean startup scene with camera only and zero sample assets` | `EMP` | `SLATE` (`#94A3B8`) | `Schema v1 · Empty` |
| `None` *(历史清单或未来未知变体降级)* | 省略 / 未知字符串 | — | — | — | `PRJ` | `MUTED` (`#AAA8AF`) | `Schema v1 · Existing project` |

### 2.2 卡片内部结构、列表徽章防截断与空态引导更新

1. **向导模板卡片（`TemplateCard_*`）内部两层结构**：
   - 外框：`corner_radius: 3.0`，未选中态 `fill_color: CARD`、`border_width: 1.0`、`border_color: EDGE`；选中态 `fill_color: SELECTED`、`border_width: 1.0`、`border_color: <模板主题色>`；键盘聚焦态由 `Ui::action` 叠加 `1.5 px` `PINK`（`#F472B6`）焦点外框，悬停未禁用时切换 `HOVER`。
   - 顶行 `"{id}::header"`（`FlexDir::Row, gap: 6.0, align_items: Center`）：左侧徽章胶囊 `"{id}::badge"`（宽 `34.0 px`，高 `16.0 px`，`fill_color: SURFACE`，`border: 1.0 <模板主题色>`，字号 `10.0`，字色 `<模板主题色>`，居中显示 `2D` / `PX` / `3D` / `EMP`）+ 右侧标题 `"{id}::title"`（`flex_grow: 1.0`，字色 `TEXT`，字号标准 `13.0` / 紧凑 `12.0`）。
   - 底行 `"{id}::summary"`：字色 `MUTED`，字号标准 `11.0` / 紧凑 `10.5`，`ellipsis: true`，使向导徽章与创建后列表徽章形成直接视觉呼应。
2. **工程列表行徽章防截断（`ProjRow_<index>::template`）**：
   - [projects_view.rs](../../crates/me-hub/src/projects_view.rs) 中 `ProjRow_<index>::template` 宽度由 `32.0 px` 增至 **`36.0 px`**（`padding: 2.0`，`flex_shrink: 0.0`），确保三字母宽字符徽章 `"EMP"` 与 `"PRJ"` 在 `100%` 与 `150%` DPI 下均完整显示，禁止被省略为 `"E..."`。
3. **空列表引导文案更新（`HubEmpty::description`）**：
   - 将原 `"Create a 2D / 3D starter project, add an existing project folder, or configure scan directories."` 更新为：`"Create a Canvas 2D, Pixel 2D, Basic 3D, or Empty project, add an existing folder, or configure scan directories."`。

### 2.3 四模板创建产物与运行首帧预期对比

向导简介文案直接传达打开 Editor / Player 后的首帧画面预期，避免用户误判空白场景为渲染故障：

| 模板 | 落盘文件集与脚本配置 | 首帧视觉与场景层级真值 |
| --- | --- | --- |
| **Canvas 2D Starter** (`2d`) | 13 个常规文件（`scenes`、`textures`、`models`、`scripts/sdk`），`script_entry = "scripts/main.js"` | 正交相机 + 4 个 Sprite + 7 个 Canvas HUD 节点（共 12 实体），首帧呈现可点击交互按钮（`1280×720` 下点击 `(640, 666)` 触发计数递增） |
| **Pixel 2D** (`pixel-2d`) | **13 个常规文件**（仅 `assets/scenes`、`assets/textures`、`scripts/sdk`，**无 `assets/models`**），4 张 `32 PPU` `Nearest` 原创像素图，GUID 每次创建独立重盐 | 共 **10 实体**：`MainCamera` 挂载 `PixelPerfectCamera2D(320×180, 32 PPU)`、`orthographic_size = 2.8125`、夜空清屏 `[23, 28, 46, 255]`；含 `Bg_FarHills`（`Tiled`）、`Ground_Main`（`Tiled`）、`Platform_Shrine`（`Sliced`）+ 子节点 `Prop_CoinGem`、`Hero_Knight` 及左上 `ScreenSpaceOverlay` `HUD_Canvas`。`1280×720` 为 `4×` 满幅无黑边整数放大（`4×4` 同色像素块）；`1024×768` 为 `3×` 居中放大（`3×3` 像素块 + 左右 `32 px`／上下 `114 px` 纯黑留边 `[0, 0, 0, 255]`） |
| **Basic 3D** (`3d`) | 5 个常规文件（`meproject.ron`、`Main.mscene.ron[.meta]`、网格与材质引用） | 共 4 实体：透视相机、方向光、地面与中央受光立方体 `HeroCube`（首帧 `draws = 2`） |
| **Empty** (`empty`) | **严格仅 3 个常规文件**（`meproject.ron`、`assets/scenes/Main.mscene.ron`、`.meta`；**禁止生成 `textures`、`models`、`scripts`**），`script_entry = ""` | 仅 **1 个实体** `MainCamera`（正交 `orthographic_size = 5.0`，`pixel_perfect_2d = None`），首帧为均匀深石板灰蓝清屏 **`[33, 41, 51, 255]`**（`draws = 0`，不触发 `GameNoCameraWarning`）；因 `script_entry = ""`，Hub 详情栏**不显示** `HubScriptMissing` 黄色告警 |

---

## 3. `NewProjectModal` 响应式布局、窄窗高度预算与长路径显示

### 3.1 宽窗 `2 × 2` 网格与窄窗 `1 × 4` 单列自适应线框

弹窗宽度维持 `(viewport_w - 32.0).clamp(320.0, 680.0)`，以 `viewport_w >= 760.0` 为断点切换模板区排列：

```text
[宽窗 >= 760 px（如 1120×720、840×600）：2 × 2 等宽网格，卡片高 52 px]
┌─ New Project ──────────────────────────────────────────────────────┐
│ ┌─ [2D] Canvas 2D Starter ───────┐ ┌─ [PX] Pixel 2D ─────────────┐ │
│ │ Orthographic camera, 4 Sprites…│ │ 320x180 pixel-perfect came… │ │
│ └────────────────────────────────┘ └─────────────────────────────┘ │
│ ┌─ [3D] Basic 3D ────────────────┐ ┌─ [EMP] Empty ───────────────┐ │
│ │ Perspective camera, direction… │ │ Clean startup scene with c… │ │
│ └────────────────────────────────┘ └─────────────────────────────┘ │
│ Project Name   [ My Pixel Game                                   ] │
│ Parent Folder  [ G:\work\projects                     ] [Browse…]  │
│ Folder Name    [ My Pixel Game                                   ] │
│ [ Engine: 0.2.0 [dev-local] ▾                                    ] │
│ Target: G:\work\projects\My Pixel Game\meproject.ron               │
│                               [Cancel] [Create Only] [Create & Open]│
└────────────────────────────────────────────────────────────────────┘

[窄窗 < 760 px（680×560 标准窄窗 / 640×480 紧凑最小窗）：1 × 4 纵向单列]
┌─ New Project ──────────────────────────────────────────┐
│ ┌─ [2D]  Canvas 2D Starter · Orthographic camera, 4 …┐ │ (height < 540 时
│ ┌─ [PX]  Pixel 2D · 320x180 pixel-perfect camera, 32…┐ │  单卡紧凑高 37 px；
│ ┌─ [3D]  Basic 3D · Perspective camera, directional …┐ │  height >= 540 时
│ ┌─ [EMP] Empty · Clean startup scene with camera onl…┐ │  单卡标准高 44 px)
│ Project Name / Parent Folder + [Browse…] / Folder Name │
│ [ Engine: 0.2.0 [dev-local] ▾ ] (+ 可选展开候选行)      │
│ Target / Error Preview (常态 1 行；报错或超长路径最多 2 行)│
│                       [Cancel] [Create Only] [Create & Open] │
└────────────────────────────────────────────────────────┘
```

- 宽窗（`width >= 760.0`）下，`NewProjectTemplates` 采用 `FlexDir::Column`（`gap: 5.0`），内含两行容器 `"NewProjectTemplates::row_0"`（`TemplateCard_2D`、`TemplateCard_Pixel2D`）与 `"NewProjectTemplates::row_1"`（`TemplateCard_3D`、`TemplateCard_Empty`），每张卡片设 `flex_grow: 1.0, width: Some(0.0), height: Some(52.0)`，保证左右两列严格等宽对齐。
- 窄窗（`width < 760.0`）下，`NewProjectTemplates` 直接按 `FlexDir::Column` 纵向排布 4 张全宽卡片，顺序固定为 `TemplateCard_2D` → `TemplateCard_Pixel2D` → `TemplateCard_3D` → `TemplateCard_Empty`。

### 3.2 三档视口纵向像素预算表（确保 `640×480` 极端态 100% 可点）

为确保在展开引擎候选行 `NewProjEngineChoices` 且同时显示 2 行错误／长路径预览的极端状态下，底部 `Cancel`、`Create Only`、`Create & Open` 仍完全落在视口内并通过 `Review::clickable` 命中校验，三档视口纵向参数严格按下表执行：

| 弹窗子块 | 宽窗 (`>= 760×600`) | 标准窄窗 (`680×560`, `h >= 540`) | 紧凑最小窗 (`640×480`, `h < 540`) |
| --- | --- | --- | --- |
| 弹窗上下内边距 `2 × padding` | `2 × 12 = 24 px` | `2 × 10 = 20 px` | `2 × 6 = 12 px` |
| 标题 `NewProjectModal::title` | `26 px` | `24 px` | `22 px` |
| 模板区 `NewProjectTemplates` | `2×52 + 5 = 109 px` (`2×2`) | `4×44 + 3×4 = 188 px` (`1×4`) | `4×37 + 3×3 = 157 px` (`1×4`) |
| 三组字段标签 + 输入框（含 `Browse…` 行） | `3 × (18 + 30) = 144 px` | `3 × (15 + 28) = 129 px` | `3 × (14 + 26) = 120 px` |
| 引擎选择钮 `NewProjEnginePickBtn` | `27 px` | `26 px` | `24 px` |
| 展开引擎候选行 `NewProjEngineChoices` *(极端态)* | `25 px` | `26 px` | `24 px` |
| 预览／错误区 `NewProjTargetPreview` *(2 行极端态)* | `34 px` (常态 `20 px`) | `34 px` (常态 `20 px`) | `32 px` (常态 `18 px`) |
| 底部按钮行 `NewProjectModal::actions` | `30 px` | `30 px` | `27 px` |
| 顶层块间距 `11 × gap` *(常态 `10 × gap`)* | `11 × 4 = 44 px` | `11 × 4 = 44 px` | `11 × 3 = 33 px` |
| **极端态总高度 / 视口高度余量** | **`463 px <= 600 px`** *(余 `137 px`)* | **`521 px <= 560 px`** *(余 `39 px`)* | **`451 px <= 480 px`** *(余 `29 px`)* |

### 3.3 深层中文／含空格长工程路径展示规则

沿用 [native-hub-polish-ue.md](native-hub-polish-ue.md) 的清洁路径约定：
1. **剥离扩展前缀但保留底层原路径**：UI 展示文本统一剥离 Windows `\\?\` 前缀，`Catalog` 落盘与 `me-cli / me-editor / me-player` 进程参数保持原 `PathBuf` 不变。
2. **首尾保留中间省略（`middle_elide_path`）**：
   - 常态下 `NewProjTargetPreview` 显示 `"Target: <path>"`：当路径含多层中文与空格且超出弹窗内宽时，保留盘符首段与末尾 **`…\<Folder Name>\meproject.ron`**，禁止把末尾目标文件夹名与 `meproject.ron` 截断为 `...`。
   - 创建进入 `Projects` 列表与详情栏后，`ProjRow_<i>::path` 与 `HubDetails::0`（`"Root: …"`）同样保留末尾工程目录名；用户可通过 `HubRevealBtn` 打开系统文件管理器定位完整路径。
3. **输入框完整编辑能力**：`NewProjParentInput` 与 `NewProjFolderInput` 单行内开启视觉省略保护，但 `Draft` 缓冲区完整保留全部 Unicode 字符，支持 IME 中文预编辑（`ime_preedit`）、`Ctrl+A` 全选替换与退格编辑。

---

## 4. 选择交互、焦点环与全键盘操作规范

### 4.1 模态焦点隔离与确定性 `Tab` 顺序

当 `Modal::New` 激活时，`shell::build` 仅向 `Layout.focus` 注册弹窗内处于 `enabled == true` 的控件，背景导航栏与工程列表完全移出焦点环：

1. **打开弹窗初始焦点**：聚焦 `NewProjNameInput`（默认模板已选中 `TemplateCard_2D`，用户可直接键入工程名，亦可按 `Shift+Tab` 退回模板区切换模板）。
2. **`Tab` 正向循环序列**（`Shift+Tab` 严格逆序）：
   `TemplateCard_2D` → `TemplateCard_Pixel2D` → `TemplateCard_3D` → `TemplateCard_Empty` → `NewProjNameInput` → `NewProjParentInput` → `NewProjBrowseBtn` → `NewProjFolderInput` → `NewProjEnginePickBtn` → *(仅当引擎候选展开时：`NewProjEngineChoice_0..2` → `NewProjEngineNext`)* → `HubModalCancel` → *(仅当通过前置校验且 `!busy` 时：`NewProjCreateOnlyBtn` → `NewProjCreateOpenBtn`)*。

### 4.2 键盘快捷键与模板网格方向键矩阵

| 按键 | 当前焦点范围与前置条件 | 目标交互行为 |
| --- | --- | --- |
| `Ctrl + N` | 主界面无模态框（`state.modal.is_none()`） | 打开 `NewProjectModal`，`Draft.template = Canvas2D`，焦点落于 `NewProjNameInput` |
| `Tab` / `Shift + Tab` | `NewProjectModal` 任意控件（`!ime.composing`） | 在 `§4.1` 可用控件环内前移／后移焦点，聚焦控件绘制 `1.5 px` `PINK` 边框 |
| `ArrowLeft` / `ArrowRight` | 聚焦于 `TemplateCard_*`（记当前索引 `idx ∈ 0..4`：`0=2D, 1=Pixel2D, 2=3D, 3=Empty`） | **宽窗 `2×2`**：同行切换（`0 ↔ 1`、`2 ↔ 3`）或跨格步进；**窄窗 `1×4`**：前一项／后一项切换；**移动焦点同时立即更新 `draft.template` 并清空 `state.modal_error = None`** |
| `ArrowUp` / `ArrowDown` | 聚焦于 `TemplateCard_*` | **宽窗 `2×2`**：跨行上下切换（`0 ↔ 2`、`1 ↔ 3`）；**窄窗 `1×4`**：上下逐项切换（`(idx + 3) % 4` / `(idx + 1) % 4`）；**同步更新 `draft.template` 并清空 `state.modal_error = None`** |
| `Space` / `Enter` | 聚焦于 `TemplateCard_*`（`!ime.composing`） | 选中该卡片对应 `ProjectTemplate`，清空 `state.modal_error = None` |
| `Enter` / `Space` | 聚焦于按钮（`NewProjBrowseBtn`、`NewProjEnginePickBtn`、`HubModalCancel`、`NewProjCreateOnlyBtn`、`NewProjCreateOpenBtn`） | 执行对应按钮激活逻辑（`input::activate`）；文本输入框内按 `Space` 正常输入空格字符，IME 组字态（`ime.composing == true`）下按键优先交由输入法消费 |
| `Escape` | `NewProjectModal` 打开且 `!draft.busy` | 若 `engine_open == true` 先收起引擎下拉行；否则关闭弹窗且不改动磁盘与工程目录记录（`draft.busy == true` 时屏蔽 `Escape` 防止半途关闭） |

---

## 5. 创建进度、路径冲突、旧引擎拒绝与启动失败恢复

```mermaid
stateDiagram-v2
    [*] --> Editing: 打开 NewProjectModal (默认选中 2D)
    Editing --> Editing: 切换模板/引擎或编辑文本 (自动清空 modal_error)
    Editing --> BlockedPrecheck: 空名称 / 相对父路径 / 目标目录已存在(含空目录)
    BlockedPrecheck --> Editing: 修改 Folder Name 或 Parent Folder
    Editing --> CreatingBusy: 点击 Create Only / Create & Open
    CreatingBusy --> UnsupportedError: 旧版 me-cli 拒绝 pixel-2d / empty (Exit 2 -> Hub UnsupportedTemplate)
    UnsupportedError --> Editing: 保留完整草稿, 切换新版引擎或改选 2d/3d
    CreatingBusy --> ProjectsReady: Create Only 成功 (原子发布 + 登记 Catalog)
    CreatingBusy --> LaunchingEditor: Create & Open 创建成功 (关闭弹窗, last_opened_at = None)
    LaunchingEditor --> ProjectsReady: Editor 握手 Ready (写入 last_opened_at)
    LaunchingEditor --> DetailRetry: Editor 启动失败 (保留工程记录, 详情栏展示 Retry Launch)
    DetailRetry --> LaunchingEditor: 点击 HubRetryLaunch 重试启动
```

### 5.1 生成进行态（`draft.busy == true`）

- 点击 `NewProjCreateOnlyBtn` 或 `NewProjCreateOpenBtn` 后，`draft.busy` 置 `true`：全部 4 张模板卡、3 个输入框、`Browse…`、引擎选择器与底部 3 个操作按钮全部进入禁用态（`enabled = false`，字色降为 `MUTED`），`Escape` 暂时屏蔽。
- `NewProjTargetPreview` 切换为进度文案 `"Creating project via me-cli…"`（`MUTED`）。后台在目标父目录同卷 `.mengine-stage-<seed>` 暂存目录内生成并执行全量读回自检，通过后经 `rename_exclusive` 原子发布至目标路径。

### 5.2 四类异常与草稿保留／重试契约

| 异常场景 | 触发条件与错误码 | UI 视觉表现与草稿保留要求 | 用户一步恢复路径 |
| --- | --- | --- | --- |
| **A. 前置目标校验阻断** | 工程名为空、父目录非存在的绝对目录，或**目标目录已存在（含空文件夹）**（`InvalidDestination` / `DestinationExists`） | `NewProjFolderInput`（或空时的 `NewProjNameInput`）边框变 `RED`（`#F87171`）；`NewProjTargetPreview` 以 `RED` 多行显示具体冲突目录；`Create Only` 与 `Create & Open` 禁用且移出焦点环 | 直接修改 `Project Name` 或 `Folder Name`，按钮即时恢复可点 |
| **B. 所选旧版引擎不支持新模板** | 所选引擎通过 `verify(Role::Cli)`，但旧版 `me-cli` 对 `--template pixel-2d\|empty` 返回 Exit `2` `InvalidArgument`，由 [install.rs](../../crates/me-hub/src/install.rs) 归一映射为 **`UnsupportedTemplate`**（Hub CLI 退出码 `4`） | 磁盘与 `hub_projects.ron` **零残留**；`NewProjectModal` **保持打开**，`draft.busy = false`，**100% 保留用户已填写的 `name`、`parent`、`folder`、`manual_folder`、`template` 与 `engine` 草稿**；`NewProjTargetPreview` 以 `RED` 2 行提示所选引擎构建不支持 `Pixel 2D` / `Empty` 模板 | ① 点击 `NewProjEnginePickBtn` 切换新版引擎（自动清空 `modal_error`）后点创建；或 ② 点击 `TemplateCard_2D` / `TemplateCard_3D`（自动清空 `modal_error`）一键创建 |
| **C. 生成期 I/O 或自检失败** | 磁盘权限不足、并发抢占同名目标或暂存区读回校验失败（Exit `3`） | 暂存目录 `.mengine-stage-<seed>` 自动清理，原目标目录零污染；`NewProjectModal` 保持打开并保留全部草稿，`NewProjTargetPreview` 显示 `RED` 错误原因 | 更换可写 `Parent Folder` 或修改 `Folder Name` 后直接重点创建 |
| **D. `Create & Open` 创建成功但启动 Editor 失败** | `Update::Created(Ok(project), Some(engine))` 已完成落盘与 `Catalog` 登记，随后 Editor 进程缺失、超时或场景加载失败 | **立即关闭 `NewProjectModal`**（禁止退回弹窗重复创建同名目录）；新建工程保留在 `Recent Projects` 列表并自动选中（显示 `PX` / `EMP` 徽章，**`last_opened_at` 保持 `None` 显示 `—`**）；右侧／底部 `HubProjectDetails` 自动展开（`state.detail = true`），首屏置顶渲染 `LaunchDiagnosticsCard`（`RED` 错误码 + 清洁路径 + 原因） | 在详情栏直接点击 **`[Retry Launch]`（`HubRetryLaunch`）** 重试启动，或点击 `[Open Logs]`（`HubOpenLogs`）查看日志；若需换绑引擎，在详情栏重选 `Engine Installation` 后点 `Retry Launch` |

---

## 6. 新模板与既有模板回归走查清单（`HUB-T01 ~ HUB-T12`）

后续实现完成与批次走查时，统一将临时截图与诊断产物输出至 `tmp/docs-artifacts/testing-batches/native-hub-extra-templates/`（严禁写入 `docs/`），逐项核验以下 12 项标准：

1. **`HUB-T01` 默认值双端拆分回归**：打开 `NewProjectModal` 验证默认选中 `TemplateCard_2D`（`Canvas 2D Starter`）、初始焦点在 `NewProjNameInput`；命令行执行无 `--template` 的 `me-cli new <dir>` 验证仍生成 `Basic 3D`（`template: Some(Basic3D)`）。
2. **`HUB-T02` 四卡片视觉、徽章与空态文案**：核验 `1120×720` / `840×600` 下 `2×2` 等宽网格的四张卡片徽章（`2D` 青、`PX` 薄荷绿、`3D` 紫、`EMP` 石板灰）、标题、单行简介及空列表 `HubEmpty::description` 文案与 `§2` 完全一致，点击徽章或简介文字均准确命中父卡片。
3. **`HUB-T03` 窄窗与 `150%` DPI 视口可达性**：在 `680×560` 与最小窗 `640×480`（`100%` 与 `150%` DPI）下切换 `1×4` 纵向单列，展开 `NewProjEngineChoices` 并触发 2 行错误提示，验证全部 4 张模板卡与底部 `Cancel / Create Only / Create & Open` 均满足 `Review::clickable`（无视口外裁切、无重叠遮挡）。
4. **`HUB-T04` 全键盘导航与报错自动清除**：仅用键盘 `Ctrl+N`、`Shift+Tab`、方向键（`2×2` 上下左右与 `1×4` 上下切换）、`Tab`、`Space`/`Enter` 完成模板切换与表单创建；验证点击或键盘切换模板卡、切换引擎项时 `state.modal_error` 即时清空。
5. **`HUB-T05` `Pixel 2D` 创建、重盐与多分辨率首帧**：通过 Hub 创建含中文与空格路径的 `Pixel 2D` 工程，验证目录严格为 13 个文件（无 `assets/models`）、源固定 GUID 零残留、列表行显示 `MINT` `"PX"` 徽章、详情栏显示 `"Schema v1 · Pixel 2D"`；在 `1280×720`（`4×` 满幅无黑边 `4×4` 块）与 `1024×768`（`3×` `3×3` 块 + `[0,0,0,255]` 黑边）下核验首帧像素真值。
6. **`HUB-T06` `Empty` 创建、零冗余目录与零脚本误警**：通过 Hub 创建 `Empty` 工程，验证目录严格仅 3 个文件（无 `textures`、`models`、`scripts`），列表行 `"EMP"` 三字母徽章无 `...` 截断，详情栏显示 `"Schema v1 · Empty"` 且**不出现** `HubScriptMissing` 告警；运行首帧清屏色为 `[33, 41, 51, 255]`（`draws = 0`）且无缺相机告警。
7. **`HUB-T07` 既有 `Canvas 2D` 与 `Basic 3D` 全链路零回归**：通过向导分别创建 `Canvas 2D` 与 `Basic 3D` 工程并启动，验证 `Canvas 2D` 12 实体首帧按钮交互与 `Basic 3D` 4 实体 `HeroCube` 渲染完全保持基线行为。
8. **`HUB-T08` 深层长路径显示与空文件夹冲突拦截**：构造深层中文空格父路径，验证 `NewProjTargetPreview` 首尾保留末尾 `<Folder>\meproject.ron`；预先创建同名**空文件夹**，验证立即高亮 `NewProjFolderInput` 红框、报 `DestinationExists` 且禁用创建按钮，原空目录零改动。
9. **`HUB-T09` 跨版本旧引擎 `UnsupportedTemplate` 草稿保留恢复**：绑定仅支持 `2d|3d` 的模拟旧版 `me-cli` 选择 `Pixel 2D` 或 `Empty` 点击创建，验证 Hub CLI 退出码为 `4`（`UnsupportedTemplate`）、磁盘与 `hub_projects.ron` 零残留、弹窗保持打开且完整保留已填名称／路径／引擎草稿，切换新版引擎或改选 `2D` 后可一键创建成功。
10. **`HUB-T10` `Create & Open` 创建成功但启动失败的详情栏重试**：模拟 Editor 角色启动失败后对 `Pixel 2D` / `Empty` 点击 `Create & Open`，验证弹窗关闭、新工程保留在 `Recent Projects`（`last_opened_at == None`）、详情栏自动展开显示 `LaunchDiagnosticsCard` 与 `HubRetryLaunch`，恢复 Editor 后点击 `Retry Launch` 成功握手并更新 `last_opened_at`。
11. **`HUB-T11` 未来未知模板变体前向兼容降级**：手工将测试工程 `meproject.ron`（`schema_version: 1`）的 `template` 改为未知 RON 单元枚举 `Some(FutureVr)`，验证 Hub 正常加载为 `Available`，列表显示 `MUTED` `"PRJ"` 徽章、详情显示 `"Schema v1 · Existing project"`。字符串字面量仍按工程清单的类型错误处理。
12. **`HUB-T12` 无头自检命令收敛**：执行 `cargo run -p me-hub -- ui-selfcheck --out-dir tmp/docs-artifacts/testing-batches/native-hub-extra-templates/hub-ui` 与 `cargo test -p me-project -p me-cli -p me-hub`，验证全量断言零失败通过。
