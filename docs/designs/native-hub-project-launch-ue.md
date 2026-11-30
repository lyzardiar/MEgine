# 原生 Hub（`me-hub`）工程管理与启动界面 UE 规格书

- **任务编号**：`task_f42eb991`（路线图 Phase 4B）
- **上游系统规格**：[native-hub-project-launch.md](native-hub-project-launch.md)（`task_5de7df7a`）
- **关联视觉基线**：[unity-editor-alignment.md](unity-editor-alignment.md) · [canvas-2d-editor-ue.md](canvas-2d-editor-ue.md)
- **本地交互示意图（存放于 `tmp/`，不入库）**：
  - 主窗口三栏布局与工程列表状态图：`tmp/docs-artifacts/native-hub-project-launch-ue/01-hub-main-workspace.svg`
  - 模板创建弹窗、引擎安装页与去重/重定位图：`tmp/docs-artifacts/native-hub-project-launch-ue/02-new-project-and-installs.svg`
  - 空列表、启动超时/报错恢复、焦点环与窄窗断点图：`tmp/docs-artifacts/native-hub-project-launch-ue/03-launch-states-focus-narrow.svg`

---

## 1. 架构落位、模块切分与视觉公共规范

### 1.1 独立原生窗口定位与架构红线

`me-hub` 是独立于 `me-editor` 的轻量级原生桌面启动器二进制，直接基于**物理零 ECS 依赖**的 `me-base`、`me-platform`、`me-gpu`、`me-ui` 与新建清单库 `me-project` 构建（禁止引入 `me-ecs`、`me-app`、`serde_json` 或任何 WebView）。GUI 窗口与无窗口后台子命令（`engine add`、`project scan/list/add/relocate/new/open`）共享同一套工程发现、安装核验与进程启动服务。

为严格遵守 `scripts/check-arch.py` 单文件 `<= 600` 行约束，建议 `crates/me-hub/src/` 按以下职责拆分：

| 模块文件 | 建议上限 | 核心界面与状态职责 |
| --- | --- | --- |
| `main.rs` | `<= 260` 行 | 解析命令行子命令、`--state-dir`、`--verify-hub-ui <dir>` 离屏 UI 验收入口及原生桌面窗口事件循环。 |
| `state.rs` | `<= 380` 行 | `HubState`（`hub_projects.ron` schema `1` 互斥读写与损坏备份、搜索词、选中项、弹窗状态、活动启动表）。 |
| `shell.rs` | `<= 320` 行 | `40px` 自定义顶栏 `HubTitleBar`、响应式导航栏（左侧栏 / 窄窗顶部分段条）、顶层横幅与 `26px` `HubStatusBar`。 |
| `projects_view.rs` | `<= 450` 行 | 最近工程与扫描候选双分组虚拟列表、行级状态徽章、右侧/底部只读工程详情与双目标启动检视栏。 |
| `new_project_modal.rs` | `<= 360` 行 | `2D / 3D` 模板卡片弹窗、中文/含空格名称与目录解耦输入、`DestinationExists` 实时校验与原子创建进度锁。 |
| `installs_view.rs` | `<= 340` 行 | 本机引擎安装列表（`me-engine.ron` + `--engine-info` 核验结果）、手动注册入口与扫描根目录（`Scan Folders`）管理。 |
| `launch_runner.rs` | `<= 380` 行 |Editor / Player 子进程拉起、`--hub-result` 轮询、30 秒超时控制、日志目录归档与失败重试调度。 |
| `headless_ui.rs` | `<= 420` 行 | 基于 `me_gpu::OffscreenCaptureTarget` 的无窗口 UI 走查驱动器，模拟点击/输入并输出多断点 PNG 与边界断言。 |

### 1.2 视觉色板、字号与命中规则

- **窗口默认尺寸**：默认逻辑尺寸 `1120 × 720`（最小窗口限制 `640 × 480`），完整适配 `ScaleFactorChanged` 高分屏物理像素换算。
- **色板令牌（与 `me-editor` 同源 PinK 暗色家族）**：
  - 壳层与导航底色 `#181818`；主列表底色 `#1F1F1F`；详情侧栏 `#1B1B1D`；行卡片常态 `#242427`、悬停 `#2A2D2E`；分割线 `#2B2B2B`；输入框 `#2A2A2A`（描边 `#3A3A3A`）。
  - 主操作强调色 `#F0507A`（`+ New Project`、`Open` 主按钮、活动导航 `3px` 竖条、`1.5px` 键盘焦点框、选中行 `16%` 透明底）。
  - 模板与状态语义色：`Canvas 2D` 微章 `#38BDF8`（青蓝）；`Basic 3D` 微章 `#C792EA`（紫）；就绪/已核验 `#2FBF71`；警告（缺失路径、超时、缺脚本）`#F5A524`；阻断错误（版本不匹配、坏清单、坏场景、身份不符）`#F04D58`。
- **装饰节点命名硬约束**：按钮、项目行、模板卡内部所有纯展示图标与文本节点 `UiNode.name` 必须带 `"::"`（如 `"ProjRow_0::path"`、`"HubNewBtn::lbl"`），由命中冒泡统一路由至父交互节点。
- **工程只读铁律**：Hub 在扫描、导入、选中检视、重定位、单次场景覆盖启动全流程对工程目录严格只读，绝不改写既有 `meproject.ron`、`.mscene.ron` 或 `.meta` 的任何字节。

---

## 2. 主窗口布局与工程列表交互

### 2.1 标准宽窗三栏分区（`W >= 1040px`）

```text
+--------------------------------------------------------------------------------------------------+
| HubTitleBar (40px): [M] MEngine Hub   [● Default Engine: 2.0.0-alpha.0]            [─] [□] [✕]  |
+------------------+----------------------------------------------------+--------------------------+
| Left Rail (192px)| Projects Action Bar (52px)                         | Project Details (320px)  |
|                  | [🔍 Search 名称或路径 (Ctrl+F)...] [Add ▾] [+ New] | 互动 UI 工程             |
| [▍📁 Projects 4] | -------------------------------------------------- | Root: G:\...\互动 UI 工程|
| [ 📦 Installs 2] | RECENT PROJECTS            ENGINE     OPENED  ACT  | Schema v1 · Canvas 2D    |
| [ 🔍 Scan Dirs ] | +------------------------------------------------+ | Engine:                  |
|                  | | [2D] 互动 UI 工程        2.0.0-a0   Just now   | | [✓ 2.0.0-alpha.0     ▾]  |
|                  | | G:\...\互动 UI 工程      ✓ win64    [Open] [⋯] | | Startup Scene (单次覆盖):|
|                  | +------------------------------------------------+ | [🔥 Main.mscene.ron  ▾]  |
|                  | | [⚠] 旧路径横版关卡 [ProjectMissing]            | | Script: ✓ main.js        |
|                  | | G:\...\PlatformerDemo    2.0.0-a0  [Relocate…] | | ------------------------ |
|                  | +------------------------------------------------+ | [▶ Open in Editor      ] |
|                  | | [3D] 外部 已有工程 [VersionMismatch]           | | [🎮 Run in Player      ] |
|                  | | G:\...\外部 已有工程     Needs 99  [Installs…] | | [Reveal] [Remove Record] |
| [↻ Refresh (F5)] | +------------------------------------------------+ | +----------------------+ |
| hub_projects.ron | ▾ DISCOVERED IN SCAN FOLDERS (1 候选 · 未入最近)   | | 启动进度 / 错误恢复卡| |
|                  |   ORCA Bistro Sample       G:\...\orca  [+Import]  | +----------------------+ |
+------------------+----------------------------------------------------+--------------------------+
| HubStatusBar (26px): Scan roots: 2 configured · Ready                              0.4 ms · WGPU |
+--------------------------------------------------------------------------------------------------+
```

### 2.2 工程列表排序、搜索与空/坏状态反馈

1. **双分组与确定性排序**：
   - **第一组 `Recent Projects`**：仅展示用户显式创建、显式导入或已打开过的已登记工程。严格按 **`last_opened_at` 倒序**排列；从未成功打开过的条目（`last_opened_at == None`）排在已打开条目之后，按 **`registered_at` 倒序**排列；时间戳相同时按规范化根路径升序决胜。**仅在子进程回报合法 `Ready` 后才更新 `last_opened_at`**，预检拦截或启动失败绝不改变列表名次。
   - **第二组 `Discovered in Scan Folders`**：异步扫描发现目录自身及一级子目录（跳过隐藏目录、临时目录与子重解析点；遇到无权限目录在 `HubStatusBar` 显示非阻断提示 `"Skipped 1 unreadable scan folder"` 并继续其余目录）。候选行显示 `[+ Import]` 与 `[Open]`，只有执行导入或成功打开后才升入 `Recent Projects`。
2. **即时搜索（`HubSearchInput`）**：支持中文、空格与大小写不敏感子串同时匹配工程 `name` 与路径字符串；无匹配项时列表区显示 `"No projects match '<query>'"` 与 `[Clear Search]` 按钮。
3. **空列表引导态（Empty State）**：
   - 当 `Recent Projects` 与 `Discovered` 均为空时，列表中央渲染引导卡片：标题 `"No Recent Projects Yet"`，副标题 `"Create a 2D / 3D starter project or add an existing meproject.ron folder"`，并排提供主按钮 `HubEmptyNewBtn ("+ New Project")`、次按钮 `HubEmptyAddBtn ("Add Existing Folder…")` 及底部链接 `HubEmptyScanBtn ("Configure Scan Folders…")`。
4. **Hub 状态文件损坏恢复态（`hub_projects.ron` 保护）**：
   - 启动读取 `~/.mengine/hub_projects.ron` 遇到 RON 语法错误或未知 `schema_version` 时，**严禁静默覆盖原文件**。
   - 主区顶部置顶显示红色保护横幅 `HubStateCorruptBanner`：说明状态文件损坏路径，在用户点击 `HubBackupResetStateBtn ("Backup Original & Reset Clean State")`（将原件重命名为 `hub_projects.ron.corrupt.<timestamp>` 后初始化空状态）之前，禁止向原状态路径写盘。

---

## 3. 模板创建工作流（2D / 3D 脚手架与防覆盖交互）

点击顶栏 `HubNewProjectBtn ("+ New Project")`（或按 `Ctrl+N`）弹出居中模态窗 `NewProjectModal`（标准宽 `680px`）：

1. **模板卡片选择（单选，默认选中 `Canvas 2D Starter`）**：
   - **`TemplateCard_2D`（`--template 2d` · `Canvas 2D Starter`）**：标注包含正交 2D 相机、4 张重分配独立 GUID 的原创 Sprite（`assets/textures/`）、`ScreenSpaceOverlay` 计数与换层按钮、`Main.mscene.ron` + `.meta` 及 TS/JS SDK。
   - **`TemplateCard_3D`（`--template 3d` · `Basic 3D`）**：标注包含透视相机、方向光、地面、`HeroCube` 及脚本骨架。
2. **名称与路径解耦输入（原生支持中文与空格）**：
   - `NewProjNameInput`（`Project Name`）：写入 `meproject.ron` 的 `name`（去除首尾空白后非空即可，如 `"互动 UI 工程"`）。
   - `NewProjParentInput` + `NewProjBrowseBtn ("Browse…")`：父目录绝对路径（校验存在且可写）。
   - `NewProjFolderInput`（`Folder Name`）：在用户未手动改过目录名前默认跟随 `Project Name` 同步生成合法文件夹名，手动修改后独立保持；下方 `NewProjTargetPreview` 实时拼出完整目标路径 `<parent>/<folder>/meproject.ron`。
   - `NewProjEnginePickBtn`（`Engine Installation`）：选择用于执行 `me-cli new` 的本机可用安装（要求同时具备有效 `CLI` 角色；新工程清单自动写入该安装的 `engine_version` 与 `build_id`）。
3. **前置阻断校验与原子发布反馈**：
   - **目标已存在阻断（`DestinationExists`）**：只要 `<parent>/<folder>` 在磁盘上已存在（**哪怕是空目录**），`NewProjFolderInput` 立即描红 `#F04D58`，下方显示 `"⊗ DestinationExists — Folder already exists. Enter a new folder name."`，同时禁用底部 `Create Only` 与 `Create & Open` 按钮，从交互源头杜绝覆盖已有文件。
   - **原子创建执行态**：点击 `NewProjCreateOnlyBtn ("Create Only")` 或主按钮 `NewProjCreateOpenBtn ("Create & Open")` 后，弹窗进入只读忙碌态 `"⟳ Creating project via me-cli (staging in temp folder)…"`，锁定重复提交与关闭。后台在同卷唯一临时目录生成并核验清单/场景/`.meta` 后原子重命名至目标路径；若中途失败，清理临时目录，弹窗保留用户输入并展示 CLI 错误原因。
   - **「创建并打开」半成功保护**：若 `me-cli new` 成功且工程已读回登记，但随后的自动打开阶段失败（如测试注入启动故障），**必须立即关闭新建弹窗**，在主列表自动选中刚生成的工程条目，并在右侧详情区展开本次启动失败卡片与 `[Retry Launch]` 按钮（避免用户停留在新建弹窗再次点击创建而撞上 `DestinationExists`）。

---

## 4. 导入、去重与缺失工程重定位流程

### 4.1 导入已有工程与去重/异常反馈

点击 `HubAddBtn ("Add Existing ▾")` 提供 `Add Project Folder…` 与 `Add meproject.ron…`（离屏与无障碍模式同时支持直接输入路径框）：

| 导入输入情形 | Hub 界面可见反馈与数据行为 |
| --- | --- |
| **正常新工程目录或 `meproject.ron`** | 只读解析清单并规范化真实根路径，立即加入 `Recent Projects` 顶部未打开区并自动选中，右侧展示完整清单信息。 |
| **重复导入**（相同路径、Windows 不同大小写，或通过 Junction 指向同一卷 + 文件 ID） | **不产生重复行、不弹红色报错**：列表自动滚动聚焦并闪烁高亮既有工程行，顶部显示 `3.5s` 柔和信息条 `"ℹ Project already registered as '<Name>' — Focused existing entry."` |
| **仅选择了 `.mscene` / `.mscene.ron` 场景文件** | 拦截登记，弹出琥珀色引导条：`"⚠ Selected a scene file. Please select the project root folder containing meproject.ron."`；若向上探测 1–2 级父目录发现有效 `meproject.ron`，附一键按钮 `[Import Detected Root: <parent_dir>]`。 |
| **缺失清单、RON 语法错误或未知 `schema_version`** | 顶部弹出红色非破坏诊断卡，标明 `ManifestMissing` / `InvalidManifest`（含行列号）/ `UnsupportedProjectSchema` 与具体路径；**源目录零修改**，不写入列表。 |
| **清单合法，但缺启动场景 / 版本不匹配 / 缺脚本文件** | **允许成功导入登记**并选中该行：缺场景标 `StartupSceneMissing`、缺匹配引擎标 `VersionMismatch`、缺 `script_entry` 文件仅在右侧详情栏标非阻断黄字 `⚠ ScriptEntryMissing (Hub does not execute scripts)`。 |

### 4.2 工程移动、缺失保留与重定位（`Relocate…`）

1. **缺失状态呈现（`ProjectMissing` / `ProjectUnreadable`）**：当已登记路径被外部移动、改名或卸载磁盘时，Hub **保留该最近记录**及上次缓存的名称、模板与所需引擎版本；行首图标变为琥珀色 `⚠`，状态徽章显示 `ProjectMissing`（或权限不足显示 `ProjectUnreadable`），行主按钮自动由 `[Open]` 切换为琥珀色 **`ProjRelocateBtn ("Relocate…")`**。
2. **重定位校验与冲突合并**：
   - 用户点击 `Relocate…` 选择迁移后的新目录（或其中 `meproject.ron`）：
     1. 若新目录无有效清单：就地报错并保持原缺失行不变；
     2. 若新目录的真实文件系统身份已存在于列表中另一条记录：提示 `"Target folder is already in your project list"`，提供 **`[Focus Existing & Remove Old Missing Row]`** 一键合并清理；
     3. 若新目录合法且不重复：**原位替换**该记录的根路径，保留历史登记/打开时间，立即重读清单重核版本与场景，恢复 `[Open]` 按钮（全程不修改新目录内任何文件）。
3. **无磁盘依赖移除记录**：点击行菜单 `[⋯] > Remove from List`（或按 `Delete` 确认），仅从 `hub_projects.ron` 删除该记录，不访问或删除任何磁盘工程文件。

---

## 5. 本机引擎安装管理与版本匹配交互

1. **`Installs` 页面布局（点击左栏 `Nav_Installs` 或工程行的 `[Installs…]` 进入）**：
   - 顶栏提供主按钮 `HubAddEngineBtn ("+ Locate Engine Installation…")` 与 `HubReverifyEnginesBtn ("↻ Re-verify All")`。
   - 每张安装卡片展示：`MEngine <engine_version>`、`build_id`、目标平台（`host_os-host_arch`）、安装根路径，以及通过无窗口调用各二进制 `--engine-info` 核对后的三角色徽章：`[Editor ✓/✕]`、`[CLI ✓/✕]`、`[Player ✓/✕]`。
2. **自动匹配与异常阻断反馈**：
   - **唯一精确匹配**：安装满足当前宿主平台、所需目标角色（`editor` 或 `player`）且 `engine_version`（及清单已填的 `engine_build`）一致时自动绑定，右侧详情栏显示绿标 `✓ <version> [<build_id>]`。
   - **同版本多构建候选（如旧四字段清单未锁 `engine_build`，而本机装有同 SemVer 的两个 `build_id`）**：首次打开或检视时，右侧 `HubProjEnginePickBtn` 高亮提示 `"Select Build Candidate ▾"`，用户选定后记忆在 `hub_projects.ron` 中，绝不反写修改工程 `meproject.ron`。
   - **三类安装故障状态（预检阶段直接阻断，不拉起子进程）**：
     - **`VersionMismatch`**：右侧详情卡对比展示 `"Required: 99.0.0"` 与 `"Installed: 2.0.0-alpha.0 [alpha-win64]"`，提供 `[+ Locate Matching Engine…]` 按钮直跳安装注册。
     - **`EngineUnavailable`**：本机无任何有效安装，或所选安装缺失本次操作所需二进制（如点 `Run in Player` 但该安装无 `me-player.exe`），明确指出缺失角色文件名。
     - **`EngineIdentityMismatch`**：`me-engine.ron` 记录的版本/构建 ID 与可执行文件 `--engine-info` 实测输出不一致，安装卡与工程详情卡均标红阻断并提供 `[Re-verify]` / `[Remove Installation]`。

---

## 6. 启动进度、超时与失败恢复状态机

```mermaid
stateDiagram-v2
    [*] --> Idle: 选中已登记工程
    Idle --> Prechecking: 点击 Open Editor / Run Player
    Prechecking --> BlockedPrecheck: 路径/清单/场景预检失败 (Exit 3)<br/>或版本/安装核验失败 (Exit 4)<br/>(0 子进程创建 · last_opened_at 不变)
    BlockedPrecheck --> Idle: 修复路径 / 切换单次兼容场景 / 注册引擎后点 Retry
    Prechecking --> WaitingReady: 预检通过 · 拉起子进程 (锁定本工程按钮)<br/>cwd=工程根, 写入 launches/<attempt_id>/
    WaitingReady --> ReadySuccess: 30s 内收到匹配 PID+构建的 status=Ready<br/>(更新 last_opened_at 并置顶最近列表 · 解锁按钮)
    WaitingReady --> StartupFailed: 收到 status=Failed (如 SceneLoadFailed)<br/>或进程提前退出 ExitedBeforeReady / SpawnFailed
    WaitingReady --> TimeoutPending: 满 30s 未收到结果且子进程仍存活 (StartupTimeout)
    TimeoutPending --> WaitingReady: 用户点击 Keep Waiting (+30s)
    TimeoutPending --> Idle: 用户点击 Cancel & Unlock (放弃本次等待 · 允许重试)
    StartupFailed --> Prechecking: 用户查看日志修复后点击 Retry Launch
    ReadySuccess --> Idle
```

### 6.1 单次场景覆盖与目标格式兼容（`UnsupportedSceneForTarget`）

- 右侧详情面板的 `HubSceneOverridePickBtn ("Startup Scene")` 默认显示清单配置的 `startup_scene`（若触发了平铺样例 `assets/scenes/<f> -> scenes/<f>` 唯一回退，副标题清晰注明 `"Resolved flat fallback: scenes/Main.mscene.ron"`）。
- 用户可在下拉框中临时改选工程内其它场景文件，界面标注 `"One-shot override for next launch (meproject.ron unchanged)"`。
- 当清单默认场景为旧只读 JSON `.mscene` 且用户点击 **`Run Standalone Player`** 时，预检立即拦截并展示 `UnsupportedSceneForTarget`（说明 Player 仅支持 `.mscene.ron / .mscene.bin`，Editor 可直接打开 `.mscene`），同时在错误卡内直接内嵌 `[Open in Editor Instead]` 与 `[Pick Compatible .mscene.ron Scene…]` 两枚快捷恢复按钮。

### 6.2 进程追踪、超时与结构化错误呈现

- **防并发锁**：某工程处于 `Prechecking` 或 `WaitingReady` 期间，该工程行的 `[Open]` 与右侧 `[Open in Editor]` / `[Run Standalone Player]` 置为忙碌禁用态 `"⟳ Opening…"`，但用户仍可自由浏览、搜索或打开**其它工程**。
- **结构化错误优先**：启动失败时，右侧 `LaunchDiagnosticsCard` 优先展示子进程写入 `--hub-result` 的错误码与消息（如 `SceneLoadFailed` 及具体损坏场景路径）；若子进程崩溃未写出结果文件，则展示 `ExitedBeforeReady (exit code N)` 或 `SpawnFailed (OS error)`，并附带一键打开 `launches/<attempt_id>/` 下 `stdout.log / stderr.log` 的按钮与 **`[↻ Retry Launch]`** 主按钮。

---

## 7. 键盘焦点顺序、窄窗自适应与后台走查步骤

### 7.1 全局键盘焦点环与快捷键

所有可交互节点聚焦时统一绘制 `1.5px #F0507A` 描边，焦点按以下顺序循环（`Tab` 正向 / `Shift+Tab` 反向）：
1. **导航区**（`Nav_Projects` → `Nav_Installs` → `Nav_ScanDirs`，支持 `ArrowUp/Down` 切换页签）
2. **搜索框** `HubSearchInput`（`Ctrl+F` 任意位置直达聚焦；聚焦时按 `Esc` 清空搜索词，支持 `me-platform` 中文 IME 预编辑）
3. **顶栏工具组**（`HubRefreshBtn [F5]` → `HubAddBtn [Ctrl+O]` → `HubNewProjectBtn [Ctrl+N]`）
4. **工程列表区** `ProjectList`（`ArrowUp/Down` 切换选中工程行并自动滚动保持可见；`Enter` 用 Editor 打开当前选中工程；`Shift+Enter` 用 Player 运行；`Delete` 弹出移除记录确认）
5. **当前选中行快捷按钮**（`Open / Relocate… / Installs…` → 行菜单 `[⋯]`）
6. **详情与启动区**（`HubProjEnginePickBtn` → `HubSceneOverridePickBtn` → `HubOpenEditorBtn` → `HubRunPlayerBtn` → `HubRevealBtn` → `HubRemoveRecordBtn`）
7. **诊断恢复区**（当存在超时或错误卡时：`Retry / Keep Waiting / Cancel / Open Logs`）。
- **模态弹窗焦点陷阱**：打开 `NewProjectModal` 时，`Tab` 严格封闭在弹窗内部控件循环，按 `Esc` 关闭弹窗（原子创建进行中禁用 `Esc` 防止半途误关）。

### 7.2 窄窗响应式三级断点

| 窗口逻辑宽度 | 导航栏形态 | 主列表与右侧详情区排布 | `NewProjectModal` 适配 |
| --- | --- | --- | --- |
| **宽窗态** `W >= 1040px`（默认 `1120×720`） | 左侧 `192px` 图文导航栏 | 中部列表完整显示路径、引擎版本与打开时间三列；右侧常驻 `320px` 详情与启动栏。 | `680px` 宽，`2D` 与 `3D` 模板卡片左右双列并排。 |
| **紧凑态** `760px <= W < 1040px`（如 `840×600`） | 自动收窄为 **`56px` 纯图标导航栏**（悬停在状态栏提示名称） | 列表隐藏独立 `Last Opened` 列（合并至路径行尾）；右侧详情栏收窄至 `256px`，字段标签移至输入框上方叠放。 | 宽度随窗口收缩至 `W - 48px`，表单标签缩至 `110px`。 |
| **窄窗态** `640px <= W < 760px`（如 `680×560`） | 切换为顶栏下方的 **`36px` 水平分段页签条** | 搜索框与 `[Add ▾][+ New]` 分两行排布；工程列表占满全宽，右侧详情栏转为**底部可折叠抽屉（高 `210px`）**，不挤压中文工程名与主操作钮。 | 模板卡片由左右并排自动折为**上下单列纵向滚动**，底部 `Cancel / Create Only / Create & Open` 固定常驻。 |

### 7.3 后台离屏走查步骤与验收检查表（`H1`–`H10`）

实现阶段在同一 Release 候选上同时执行 [系统规格第 6 章 PowerShell 子命令验收脚本](native-hub-project-launch.md#6-无窗口验收) 与离屏 UI 走查命令 `me-hub --state-dir <隔离状态目录> --verify-hub-ui tmp/docs-artifacts/testing-batches/native-hub/ui-captures`，通过正式 `UiTree` 布局与模拟点击/IME 输入逐项核验以下 10 项清单：

| 编号 | 模拟场景与输入操作 | 离屏 UI 截图 + 状态/退出码通过判据 |
| --- | --- | --- |
| **H1 · 空列表与状态损坏恢复** | 1) 在全新空 `--state-dir` 启动渲染首帧；2) 注入语法损坏的 `hub_projects.ron` 启动，点击 `HubBackupResetStateBtn`。 | 空态截图清晰包含 `+ New Project`、`Add Existing`、`Scan Folders` 三入口；坏状态启动时原损坏文件未被覆盖、红条可见，点击恢复后生成备份并进入干净空态。 |
| **H2 · 2D/3D 中文模板新建与防覆盖** | 打开 `NewProjectModal`，输入中文含空格名称 `"互动 UI 工程"` 创建 `2d` 模板，再创建 `"Basic 3D 工程"`；随后再次输入已存在的 `"Basic 3D 工程"` 目录名（及预建空目录）。 | 前两次创建成功登记（含配对 `.meta` 与新 GUID）；对已有目录（含空目录）输入时弹窗内即时标红 `DestinationExists` 且创建按钮禁用（CLI 返回码 `3`），目标目录原文件哈希零变化。 |
| **H3 · 扫描发现与重复导入去重** | 配置扫描目录发现 `"外部 已有工程"`（确认未入 `Recent`）；依次以目录路径、`meproject.ron` 路径、大小写变体路径及 Junction 路径执行导入；另单独导入一个 `.mscene.ron` 文件。 | 扫描候选位于 `Discovered` 区；首次导入升入 `Recent` 且只存在 **1 条**记录，后续重复导入均聚焦既有行并显示去重提示；导入单个 `.mscene.ron` 准确弹出选择工程根引导且不产生脏条目。 |
| **H4 · 工程移动缺失与 `Relocate…`** | 将磁盘上的 `"互动 UI 工程"` 移动改名为 `"迁移 后的 UI 工程"`，刷新列表后点击缺失行的 `Relocate…` 指向新目录；另测重定位到已登记目录的合并提示与 `Remove from List`。 | 移动后原条目保留并标 `ProjectMissing` + `[Relocate…]`；重定位后原位更新路径、恢复 `[Open]`，且工程清单/场景/`.meta` 字节哈希 100% 不变；移除记录无需磁盘目录存在。 |
| **H5 · 引擎注册、多构建与版本不匹配** | 1) 注册有效安装并核对 `Installs` 页角色徽章；2) 将副本清单改为 `engine_version: "99.0.0"` 点击打开；3) 构造同版本双 `build_id` 安装与 `EngineIdentityMismatch` 假安装。 | `99.0.0` 工程行与详情卡标红 `VersionMismatch`（CLI 退出码 `4`），`0` 个子进程被拉起；双构建候选弹出构建选择器并记忆选择；身份不一致安装准确报 `EngineIdentityMismatch` 阻断。 |
| **H6 · Editor / Player 启动 `Ready` 与排序** | 在无关工作目录下通过 Hub 依次以 `Editor` 与 `Player`（`--headless`）打开 `2D` 与 `3D` 工程，核对 `Ready` 回执前后的 `last_opened_at` 与列表顺序。 | 子进程收到正确 `--project` 与 `--scene`，写出 `1280×720` 首帧抓图（2D 首帧 `Clicks: 0`、模拟点击后 `1`；3D 含地面与方块），仅在 `Ready` 验证通过后更新 `last_opened_at` 置顶该工程。 |
| **H7 · 单次场景覆盖、平铺回退与格式拦截** | 1) 在不改 `meproject.ron` 的前提下用 `Startup Scene` 临时选中文场景 `"启动 场景.mscene.ron"` 打开；2) 测试平铺样例 `scenes/Main.mscene.ron` 回退；3) 用 Player 打开旧 `.mscene` JSON 场景。 | 中文覆盖场景成功打开且原 `meproject.ron` 哈希不变；平铺旧清单自动解析回退成功；Player 打开旧 `.mscene` 报 `UnsupportedSceneForTarget` 并展示切换兼容 `.mscene.ron` 入口。 |
| **H8 · 缺场景、坏场景、超时与重试恢复** | 1) 指向缺失场景（预检拦截）；2) 注入损坏 RON 场景触发 `SceneLoadFailed`；3) 注入进程退出与超时触发 `ExitedBeforeReady` / `StartupTimeout`，修复后点击 `Retry Launch`。 | 缺场景不拉起进程（退出码 `3`）；坏场景与早退展示结构化原因与日志路径（退出码 `5`），`last_opened_at` 不变；超时展示 `Keep Waiting` 与 `Cancel & Unlock`；修复后点 `Retry` 一次成功进入 `Ready`。 |
| **H9 · 「创建并打开」启动失败半成功保护** | 使用无匹配 Player/或注入启动失败的钩子执行 `NewProjectModal` 的 `Create & Open`。 | 工程脚手架创建成功后弹窗自动关闭，新建工程完整保留在 `Recent Projects` 中并处于选中态，右侧直接展示启动失败原因与 `[Retry Launch]`。 |
| **H10 · 窄窗三断点与键盘焦点走查** | 在 `1120×720`、`840×600`、`680×560` 三档窗口尺寸下抓图，并用 `Tab / ArrowDown / Enter / Esc` 遍历主界面与 `NewProjectModal`。 | `840px` 切 `56px` 图标导航，`680px` 切顶部分段栏 + 底部详情抽屉 + 单列新建弹窗；所有按钮、中文标题、错误文本与 `1.5px` 粉红焦点描边均完整处于可视/可滚范围内，零重叠裁切。 |
