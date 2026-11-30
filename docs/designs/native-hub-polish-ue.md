# 原生 Hub 窄窗滚动、长路径诊断与键盘交互精修 UE 规格书

- **任务编号**：`task_7eff4da4`
- **基线与问题来源**：[native-hub-project-launch.md](native-hub-project-launch.md) · [native-hub-project-launch-ue.md](native-hub-project-launch-ue.md) · 实机走查回执 `tmp/docs-artifacts/task_9c460b10/receipt.md`（`HUB-01`～`HUB-04`）
- **本地对比线框图（存放于 `tmp/`，不入库）**：
  - 窄窗详情全量滚动与中文长路径折行：`tmp/docs-artifacts/native-hub-polish-ue/01-narrow-scroll-and-long-paths.svg`
  - 焦点顺序、改绑重试状态机与行级菜单：`tmp/docs-artifacts/native-hub-polish-ue/02-focus-rebind-retry-and-menus.svg`

---

## 1. 整改范围、架构红线与模块落位

本规格针对固定候选 `9e0cef10` 走查识别的四项交互精修项（`HUB-01`～`HUB-04`），在不改变工程清单只读不变式与 **`Ready` 唯一触发 `last_opened_at` 更新** 核心契约的前提下，定义精确的界面与状态机目标行为。

- **架构与文件预算（严守 [check-arch.py](../../scripts/check-arch.py)）**：`crates/me-hub` 继续保持物理零 `me-ecs` / `me-app` / `serde_json` 依赖，所有源文件保持 `<= 500` 行（远低于 `600` 行软上限）：
  - 新增 `crates/me-hub/src/path_fmt.rs`（`<= 120` 行）：承载 Windows `\\?\` 前缀剥离、路径首尾保留中间省略（`middle_elide_path`）及支持中文字符与路径分隔符的像素宽度断行函数。
  - 更新 [projects_view.rs](../../crates/me-hub/src/projects_view.rs)、[shell.rs](../../crates/me-hub/src/shell.rs)、[new_project_modal.rs](../../crates/me-hub/src/new_project_modal.rs)、[installs_view.rs](../../crates/me-hub/src/installs_view.rs)、[input.rs](../../crates/me-hub/src/input.rs)、[state.rs](../../crates/me-hub/src/state.rs) 与 [headless_ui.rs](../../crates/me-hub/src/headless_ui.rs)（可拆分 `headless_polish.rs` 承载新增断言）。
- **细线与装饰约定**：所有 `<= 4.0 px` 滚动条轨道与滑块显式设置 `corner_radius: 0.0`；纯展示与折行续行子节点统一包含 `"::"`（如 `LaunchDiagnosticsCard::message::line_1`、`HubProjectDetailsScroll::thumb`），不拦截父控件点击命中。

---

## 2. 四项问题目标行为规范（`HUB-01`～`HUB-04`）

### 2.1 `HUB-01`：窄窗（`< 760 px`）详情抽屉全量滚动与底部按钮可达性

1. **现状问题**：`680×560` 与 `640×480` 下 `HubProjectDetails` 固定高 `210 px`，`LaunchDiagnosticsCard` 固定在滚动区外占去约 `96 px`，且 `detail_offset` 滚轮上限硬编码为 `.min(4)`（仅跳过 4 条元数据文本），导致 `Engine Installation`、`Startup Scene`、`Reveal` 与 `Remove Record` 被下沿裁切不可达。
2. **目标布局与滚动契约**：
   - **抽屉高度自适应**：窄窗（`width < 760.0`）展开态下，`detail_height = (height * 0.42).clamp(210.0, 240.0)`（`640×480` 取 `210.0 px` 确保上方列表至少保留 2 行可视工程；`680×560` 取 `235.2 px`；折叠态保持 `30.0 px`）。
   - **统一可滚块序列（`HubProjectDetailsScroll`）**：抽屉顶部仅固定保留 `HubDetailsToggle`、`HubSelectedName` 与主启动行 `HubLaunchActions`；以下内容**全部拆分为独立顶层可滚块放入 `HubProjectDetailsScroll`**：
     1) `LaunchDiagnosticsCard`（存在启动故障时排第 `0` 块，确保 `detail_offset = 0` 首屏即醒目展示错误与 `[Retry Launch]`）；
     2) 工程根路径与状态元数据行（`HubDetails::0..n`）；
     3) `Engine Installation` 标签与选择器 `HubProjEnginePickBtn`；
     4) 展开的多构建候选按钮 `HubProjectEngine_0..k`（当 `engine_menu == true` 时逐项作为独立可滚块）；
     5) `Startup Scene` 标签、选择器 `HubSceneOverridePickBtn` 与覆盖／平铺回退提示；
     6) 可选脚本缺失提示 `HubScriptMissing`；
     7) 底部工具行 `HubDetailActions`（`HubRevealBtn` + `HubRemoveRecordBtn`）。
   - **废除 `.min(4)`，动态计算 `max_detail_offset`**：
     - 统计当前 `HubProjectDetailsScroll` 的可滚块高度序列，动态求最小偏移上限 `max_detail_offset`，使得当 `detail_offset == max_detail_offset` 时，最末块 `HubDetailActions` 的底边严格落在 `HubProjectDetailsScroll` 可视底边内（`bottom <= scroll_rect.bottom - 4.0 * dpi`）。
     - 当切换选中工程、收起 `engine_menu` 或重试成功清除 `LaunchDiagnosticsCard` 导致总块数减少时，渲染前自动钳制 `detail_offset = detail_offset.min(max_detail_offset)`。
     - **不可见块防误触**：因 `step < detail_offset` 跳过的上方块以及超出 `scroll_rect.bottom` 被完全裁切的下方按钮不注册进可点击焦点表（或点击命中强制校验点落在 `HubProjectDetailsScroll` 可视矩形内）。
   - **`Tab` 聚焦自动滚入与 `3 px` 滚动指示条**：
     - 用键盘 `Tab / Shift+Tab` 将焦点移至 `HubProjectDetailsScroll` 内任意按钮时，若目标按钮超出当前可视窗口，自动更新 `detail_offset` 使其完整露出。
     - 当 `max_detail_offset > 0` 时，在 `HubProjectDetailsScroll` 右侧内沿绘制 `3.0 px` 宽轨道 `"HubProjectDetailsScroll::bar"` 与按比例定位的滑块 `"HubProjectDetailsScroll::thumb"`（`corner_radius: 0.0`），直观提示可继续向下滚动。
   - **`150% DPI` 滚轮区域一致性**：`window.rs` 鼠标滚轮命中判定统一在物理像素空间对比 `HubProjectDetails.computed_rect`，确保 `100%` 与 `150% DPI` 下在详情区滚轮均精确驱动 `detail_offset` 而非上方列表。

### 2.2 `HUB-02`：长中文空格路径清洁展示、中间省略与多行诊断折行

1. **现状问题**：① Windows `canonicalize()` 产生的 `\\?\G:\...` 前缀直接裸露在列表、详情与弹窗中；② `HubStateCorruptBanner`、`LaunchDiagnosticsCard` 与弹窗错误均采用单行固定高尾部 `...` 截断，遇到深层中文空格路径时将最关键的末尾 RON 行列号、冲突目录名或错误原因全部截断隐藏。
2. **目标格式化与多行断行契约**：
   - **UI 层统一剥离扩展路径前缀（`path_fmt::display_path`）**：
     - 将 `window.rs::reveal` 已有的 `Prefix::VerbatimDisk`（`\\?\G:\...` → `G:\...`）与 `Prefix::VerbatimUNC`（`\\?\UNC\srv\share\...` → `\\srv\share\...`）提取为公共纯函数，并同步提供 `clean_error_text(&str)` 清理错误字符串内嵌的 `\\?\`。
     - **底层隔离铁律**：`Catalog` 持久化、`same_directory` 去重判等及传给 `me-cli / me-editor / me-player` 的路径参数保持原 canonical `PathBuf` 零改动，仅在 UI 文本与状态栏展示层使用清洁路径。
   - **单行路径首尾保留中间省略（`path_fmt::middle_elide_path`）**：
     - 对单行路径槽位（`ProjRow_<i>::path`、`HubDetails` 根路径行、常态 `NewProjTargetPreview`、`Installs` 路径行），当像素宽度超出可用容器宽 `max_w` 时，保留开头盘符与首级目录（如 `G:\work\`）及**末尾工程目录名 + 文件名**（如 `...\已迁移 星海 2D 工程\meproject.ron`），将中间深层临时目录折叠为 `...`，禁止把末尾关键工程名／场景名截断为 `...`。
   - **支持中文与路径边界的多行自动折行（`Ui::wrapped_label`）**：
     - 按可用逻辑像素宽度 `max_w` 在空格、路径分隔符 `\` / `/` 及 CJK 汉字字符边界处切分行（最多 `max_lines` 行，默认 `3` 行），首行节点名为 `<id>`，折行续行为 `<id>::line_1`、`<id>::line_2`，父卡片高度随实际折行行数自动撑开：
       1) **`LaunchDiagnosticsCard`**：拆分为三层——第 1 行错误码 `LaunchDiagnosticsCard::code`；第 2 行关联路径 `LaunchDiagnosticsCard::path`（使用 `middle_elide_path` 保留末尾文件名，无关联路径则省略该行）；第 3 块错误详情 `LaunchDiagnosticsCard::message`（剥离重复路径前缀后按 `wrapped_label` 最多 `3` 行完整展示具体原因与行列号，如 `1:1: expected scene magic or RON header`）。
       2) **`HubStateCorruptBanner`**：取消固定 `64 px` 高度限制，改为自适应内边距面板；第 1～3 行通过 `wrapped_label` 完整显示 `StateCorrupt` 原因、行列号及中间省略后的 `hub_projects.ron` 路径，下方放置 `Backup Original & Reset Clean State` 按钮。
       3) **`NewProjTargetPreview`（报错态）与 `HubPathModal::error`**：报错态切换为 `2..3` 行 `wrapped_label`（`RED` / `AMBER`），确保深层中文空格目录下的 `DestinationExists` 冲突文件夹名与 `SelectProjectRoot` 识别出的工程根目录完整可见。

### 2.3 `HUB-03`：键盘 `Tab` 顺序、行 `Enter` 主操作对齐与改绑引擎重试状态同步

1. **主界面确定性 `Tab` 焦点环顺序（窗口控制钮后置队尾）**：
   - 在 `shell::build` 完成主界面树构建后，调用 `ui.deprioritize_focus(&["HubMinimize", "HubMaximize", "HubClose"])` 将无边框窗口最小化／最大化／关闭按钮移至 `Layout.focus` 最末尾。
   - 无模态框时 `Tab` 严格按以下六个区域顺序循环（`Shift+Tab` 严格逆序）：
     **① 导航栏**（`Nav_Projects` → `Nav_Installs` → `Nav_ScanDirs` → 侧栏 `HubRefreshBtn`）→ **② 损坏状态恢复横幅**（仅在存在 `HubBackupResetStateBtn` 时）→ **③ 当前页工具栏**（如 `HubSearchInput` → 窄窗 `HubRefreshBtn` → `HubAddBtn` → 展开的 `HubAddFolder / HubAddManifest` → `HubNewProjectBtn`）→ **④ 主列表区**（按可见行序依次经过 `ProjRow_<i>`、行内操作钮及展开的 `HubRowMenu` 菜单项；空态则为 `HubEmptyNewBtn` → `HubEmptyAddBtn` → `HubEmptyScanBtn`）→ **⑤ 工程详情区**（窄窗 `HubDetailsToggle` → 启动／重定位主按钮 → 诊断卡恢复按钮 → 引擎／场景选择器及展开项 → `HubRevealBtn` → `HubRemoveRecordBtn`）→ **⑥ 窗口控制钮**（`HubMinimize` → `HubMaximize` → `HubClose`）。
2. **列表行 `Enter` / `Shift+Enter` 与 `ProjQuick_<index>` 语义对齐**：
   - 提取共用分发函数 `input::trigger_project_primary(state: &mut State, index: usize, prefer_player: bool)`，供点击 `ProjQuick_<index>` 与聚焦 `ProjRow_<index>` 按 `Enter`（`prefer_player = mods.shift_key()`）统一调用：

   | 当前行 `projects_view::status` | 点击 `ProjQuick_<i>` | 聚焦 `ProjRow_<i>` 按 `Enter` | 聚焦 `ProjRow_<i>` 按 `Shift+Enter` |
   | --- | --- | --- | --- |
   | `Opening…`（`active` 锁定中） | 按钮禁用无动作 | 忽略重复触发 | 忽略重复触发 |
   | `ProjectMissing` \| `ProjectUnreadable` | 打开 `Prompt::Relocate` | **打开 `Prompt::Relocate`（`Relocate…`）** | 打开 `Prompt::Relocate` |
   | `VersionMismatch` \| `EngineUnavailable` \| `EngineIdentityMismatch` | 若同版本有待选多构建候选则展开聚焦 `HubProjEnginePickBtn`；否则跳转 `Page::Installs` 并聚焦 `HubAddEngineBtn` | **与左列完全一致** | 与左列完全一致 |
   | `StartupSceneMissing`（默认启动场景丢失且未设合法覆盖） | 打开 `Prompt::Scene` 引导重选场景（或展开详情诊断） | **与左列完全一致** | 与左列完全一致 |
   | `Available`（含存在上次运行期失败诊断但当前前置校验已通过） | `state.launch(Role::Editor)` | **`state.launch(Role::Editor)`** | **`state.launch(Role::Player)`** |

3. **改绑引擎／新增引擎／覆盖场景后点击 `Retry Launch` 的交互状态机**：
   - 在 `State` 中维护每个工程最近一次失败或阻断请求 `self.requests: HashMap<PathBuf, Request>` 时，必须遵循以下**配置变更即时同步规则**：

   | 用户修复操作 | `Catalog` / `State` 变更 | 对缓存 `self.requests.get_mut(&root)` 的同步更新 | 界面即时视觉反馈与随后点击 `HubRetryLaunch ("Retry Launch")` 的行为 |
   | --- | --- | --- | --- |
   | **A. 在详情栏 `HubProjEnginePickBtn` 改绑另一可用引擎**（`choose_project_engine`） | 写入 `catalog.entries[i].engine = Some(selection)` 并刷新快照 | **立即置 `req.engine = None`**（清除 `Create & Open` 写入的旧固定 `Some(cli_only)`） | 若原诊断为引擎类错误（`EngineUnavailable / VersionMismatch / EngineIdentityMismatch`）且新绑定引擎通过 `req.role` 校验：`LaunchDiagnosticsCard::code` 变为琥珀／青色提示 `"EngineUpdated · Ready to Retry"`，`Retry Launch` 高亮为粉红主色 `PINK`；点击 `Retry Launch` 立即使用**新绑定引擎**拉起目标角色，收到匹配 `Ready` 后清除诊断卡并首次写入／更新 `last_opened_at`！ |
   | **B. 在 `Installs` 页新登记或重新校验通过匹配引擎**（`Update::Engine(Ok(_))` / `Re-verify`） | 新引擎写入 `catalog.engines` 并刷新快照 | 遍历所有引擎类失败诊断项，若其缓存 `req.engine` 指向失效目录而快照现已有匹配工程的有效引擎，**置 `req.engine = None`** | 切回 `Projects` 页时工程行状态已恢复绿字 `Available`，诊断卡显示 `"Matching engine verified · Click Retry Launch"`；点击 `Retry Launch` 一次成功握手 `Ready`。 |
   | **C. 在详情栏或诊断卡改选一次性覆盖场景**（`set_override`） | 校验通过并设置 `self.scene_override = Some(rel)` | **立即置 `req.scene = Some(rel.clone())`** | 诊断卡提示 `"Scene override set to <rel> · Click Retry Launch"`；点击 `Retry Launch` 使用新覆盖场景启动（消费单次覆盖后复位 `scene_override = None`，工程 `meproject.ron` 0 字节改写）。 |
   | **D. 点击常规 `Open in Editor` / `Run in Player`** | 构建全新 `Request { engine: None, scene: scene_override.take(), .. }` | 覆盖 `self.requests` 为最新请求 | 正常拉起；无论走 `Retry Launch` 还是 `Open in Editor`，**在未收到匹配 `Ready` 回执前，`last_opened_at` 严禁提前修改**。 |

### 2.4 `HUB-04`：紧凑导航状态栏提示、行级 `[⋯]` 菜单与循环节点唯一命名

1. **紧凑态 `56 px` 图标侧栏与省略路径的状态栏回显**：
   - 在 `shell::build` 构建 `HubStatusBar` 时，检查当前悬停节点 `ui.hover`（优先）或键盘焦点 `state.focus`：
     - `Nav_Projects` → `"Navigation · Projects (<recent> recent, <discovered> discovered)"`
     - `Nav_Installs` → `"Navigation · Engine Installs (<count> registered)"`
     - `Nav_ScanDirs` → `"Navigation · Scan Folders (<count> configured)"`
     - `HubRefreshBtn` → `"Action · Refresh Projects, Installs & Scan Folders (F5)"`
     - `ProjRow_<i>` / `ProjQuick_<i>` / `ProjMenu_<i>` → `"<ProjectName> · <Status> · <display_path(root)>"`
   - 当无上述悬停或导航聚焦时，回退显示 `state.notice` 或默认扫描根目录计数；在 `840×600`（`100% DPI`）与 `1260×900 @ 150% DPI`（逻辑 `840×600`，物理侧栏宽 `84 px`）下完全一致生效。
2. **列表行 `[⋯]`（`ProjMenu_<index>`）三项行级操作菜单（`HubRowMenu`）**：
   - 在 `State` 新增 `pub row_menu: Option<PathBuf>`。点击 `ProjMenu_<index>` 时选中该工程并切换 `row_menu`（再次点击、点击其他动作、切页、开弹窗或按 `Esc` 置 `row_menu = None`，按 `Esc` 关闭时焦点归还对应 `ProjMenu_<index>`）。
   - 当某可见行匹配 `row_menu == Some(row.entry.root)` 时，紧随该 `ProjRow_<index>` 下方渲染内联菜单行 `HubRowMenu`（高 `28 px`，右对齐，背景 `DETAIL`，描边 `EDGE`；展开期间动态扣减列表可视行容量 `capacity` 防止挤压底部），内含 3 枚按钮：
     1) `ProjMenuPlayer_<index>` (`"Run in Player"`, 宽 `98 px`，当 `row.project.is_ok() && !pending` 时启用)；
     2) `ProjMenuReveal_<index>` (`"Reveal in Explorer"`, 宽 `118 px`，当 `row.entry.root.exists()` 时启用，触发 `Effect::Reveal`)；
     3) `ProjMenuRemove_<index>` (`"Remove Record…"`, 宽 `112 px`，文字 `RED`，点击收起菜单并打开 `Prompt::Remove` 确认弹窗）。
3. **`Installs` 与 `Scan Folders` 循环节点全局唯一命名**：
   - 将 [installs_view.rs](../../crates/me-hub/src/installs_view.rs) 循环内所有子节点加上卡片索引 `index`：
     - 安装卡片 `HubInstall_{index}`：`HubInstall_{index}::build`、`HubInstall_{index}::roles`、`HubInstall_{index}::role_editor`、`HubInstall_{index}::role_cli`、`HubInstall_{index}::role_player`、`HubInstall_{index}::error`、`HubInstall_{index}::location`、`HubInstall_{index}::path`、`HubRemoveEngine_{index}`。
     - 扫描目录行 `HubScanRoot_{index}`：`HubScanRoot_{index}::path`、`HubRemoveScan_{index}`。

---

## 3. 逐项复验步骤与验收矩阵（`HP-01`～`HP-07`）

实现任务扩展 `me-hub --verify-hub-ui --output-dir <dir>` 离屏自检套件，对以下 7 组确定性用例逐一验证几何边界、状态转换、截图输出与 `Ready` 时间戳不变式（产物输出至 `tmp/docs-artifacts/testing-batches/native-hub-polish/`）：

| 编号 | 对应问题与测试场景 | 复验操作步骤 | 通过判据（布局几何 + 交互状态 + 截图证据） |
| --- | --- | --- | --- |
| **HP-01** | `HUB-01`<br/>`680×560` 与 `640×480` 窄窗故障态详情全量滚动 | 在含中文空格深路径的工程上触发 `SceneLoadFailed`（展开 `LaunchDiagnosticsCard`），并注册 2 个同版本构建展开 `engine_menu = true`；分别在 **`680×560`** 与 **`640×480`** 下从 `detail_offset = 0` 连续执行详情区向下滚轮直至底端，再测 `Tab` 聚焦跳转。 | 1) `offset = 0` 时 `LaunchDiagnosticsCard` 与 `HubRetryLaunch` 完整位于 `HubProjectDetailsScroll` 可视区内且可命中；右侧存在 `3 px` 滑块 `HubProjectDetailsScroll::thumb`；<br/>2) 滚至 `max_detail_offset` 时，`HubProjEnginePickBtn`、`HubSceneOverridePickBtn`、`HubRevealBtn`、`HubRemoveRecordBtn` 依次完整进入可视区（`rect.bottom <= scroll.bottom`）且 `layout.hit(center)` 精确返回对应按钮 ID；<br/>3) 重置 `detail_offset = 0` 后用 `Tab` 移至 `HubRemoveRecordBtn`，验证自动滚入可视区；输出 `hp01-680x560-top.png`、`hp01-680x560-bottom.png`、`hp01-640x480-bottom.png`。 |
| **HP-02** | `HUB-02`<br/>中文空格深路径脱前缀、中间省略与多行错误完整显示 | 构造深层中文空格目录 `...\工程 工作区\超长层级一\超长层级二\已迁移 星海 2D 工程`，依次触发：① 损坏 `hub_projects.ron`（`StateCorrupt`）；② `NewProjectModal` 已存在空目录 `DestinationExists`；③ `HubPathModal` 传入 `.mscene.ron`（`SelectProjectRoot`）；④ `SceneLoadFailed`。 | 1) 全树所有 `WidgetKind::Label` 与 `TextInput` 文本均**不含 `"\\?\"`** 子串；<br/>2) 列表行与详情根路径保留末尾工程名 `"已迁移 星海 2D 工程"` 未被截掉；<br/>3) 四类报错场景下，折行组（`<id>` + `<id>::line_*`）拼接文本完整包含末尾 RON 行列号或冲突文件夹名，且每行 `right <= parent.right`；输出 `hp02-corrupt-wrapped.png`、`hp02-modal-conflict-wrapped.png`。 |
| **HP-03** | `HUB-03`（上）<br/>主界面 `Tab` 焦点环顺序与列表行 `Enter` 主操作对齐 | 1) 在主界面从 `Nav_Projects` 起连续按 `Tab` 记录完整一圈焦点序列；<br/>2) 依次聚焦 `ProjectMissing` 行、`VersionMismatch` 行与正常 `Available` 行按 `Enter`，并对正常行按 `Shift+Enter`。 | 1) `HubNewProjectBtn` 按一次 `Tab` 直接到达 `ProjRow_0`（窗口控制钮 `HubMinimize / Maximize / Close` 严格排在整个 `Layout.focus` 的最后三项）；<br/>2) `Missing` 行按 `Enter` 打开 `Prompt::Relocate`；`VersionMismatch` 行按 `Enter` 切换至 `Page::Installs`；正常行按 `Enter` 启动 `Editor`、按 `Shift+Enter` 启动 `Player`。 |
| **HP-04** | `HUB-03`（下）<br/>改绑引擎／补装引擎／覆盖场景后 `Retry Launch` 闭环 | 1) 绑定 `CLI Only` 引擎执行 `Create & Open` 触发 `EngineUnavailable`（核对新工程 `last_opened_at == None`）；<br/>2) 在详情栏点击 `HubProjEnginePickBtn` 改绑完整可用引擎（核对诊断卡变为就绪提示且 `last_opened_at` 仍为 `None`）；<br/>3) 点击 `HubRetryLaunch` 等待完成；<br/>4) 再构造损坏默认场景触发 `SceneLoadFailed`，通过 `HubSceneOverridePickBtn` 指定合法 `备用 中文场景.mscene.ron` 后直接点击 `HubRetryLaunch`。 | 1) 改绑引擎后 `requests[root].engine` 已置 `None`，点击 `HubRetryLaunch` 不再重放旧 `CLI Only`，而是一次握手 `Ready` 成功、自动清除 `LaunchDiagnosticsCard` 并首次写入 `last_opened_at` 置顶；<br/>2) 覆盖场景后点击 `HubRetryLaunch` 使用新覆盖场景一次握手 `Ready` 成功，且磁盘 `meproject.ron` 字节 0 改写；输出 `hp04-rebind-ready-to-retry.png`、`hp04-retry-succeeded.png`。 |
| **HP-05** | `HUB-04`<br/>`150% DPI` 与紧凑导航悬停提示、行 `[⋯]` 菜单及唯一节点 ID | 1) 在 `1260×900 @ 1.5 DPI`（逻辑 `840×600`，`56 px` 图标侧栏）下依次模拟悬停 `Nav_Projects`、`Nav_Installs`、`HubRefreshBtn` 与 `ProjRow_0`，读取 `HubStatusBar` 文本，并在详情区测试物理坐标滚轮；<br/>2) 点击 `ProjMenu_0 ("⋯")` 展开 `HubRowMenu`，核对三枚按钮并用 `Tab` 遍历后按 `Esc`，再重新展开点击 `ProjMenuRemove_0`；<br/>3) 切到含 2 个引擎与 2 个扫描目录的 `Installs / Scans` 页遍历 `UiTree` 节点名。 | 1) `150% DPI` 悬停各图标时 `HubStatusBar` 准确回显对应页签名称与计数，悬停工程行回显完整清洁路径；物理坐标滚轮正常驱动详情滚动；<br/>2) 点击 `⋯` 展开 `HubRowMenu`（不直接弹删除框），`Esc` 关闭菜单并将焦点归还 `ProjMenu_0`，点击 `ProjMenuRemove_0` 才打开 `Prompt::Remove`；<br/>3) `Installs` 与 `Scans` 页所有节点名（含 `HubInstall_0::role_editor`、`HubInstall_1::role_editor`、`HubScanRoot_0`、`HubScanRoot_1`）100% 唯一无重复；输出 `hp05-dpi150-hover-and-menu.png`。 |
| **HP-06** | 原有 `H1`–`H10` 全量回归 | 跑完既有 `H1`–`H10` 全部创建、去重、迁移、预检阻断与超时用例。 | 既有全部断言与 CLI 退出码（`0 / 3 / 4 / 5`）零回归通过。 |
| **HP-07** | 原生桌面会话边界记录 | 保留交互式桌面复验清单（`IFileOpenDialog`、无边框拖拽／边缘缩放到 `640×480`、跨屏动态 DPI 切换、系统中文 IME 候选窗、有窗口态 `Editor / Player` 首帧 `Ready`）。 | 在实现与批次台账中如实区分无头离屏已验证项与待桌面会话复验项。 |
