# Canvas 2D 项目 WebGPU 构建目标与网页启动反馈 UE 规格书

- **文档路径**：`docs/designs/webgpu-player-build-ue.md`
- **关联任务**：`task_b6d0bdef`
- **状态**：Approved UE Specification（供 Editor / CLI / Web Player 实现与实机走查执行）
- **上游权威规格**：[webgpu-player-build.md](webgpu-player-build.md) · [project-scene-list.md](project-scene-list.md)
- **对齐源码基线**：`crates/me-editor/src/{modal_windows.rs, theme_ext.rs, tool_actions.rs, menus.rs, keyboard.rs, state.rs, kit.rs}` · `crates/me-cli/src/{main.rs, export.rs, build_cmd.rs}` · `crates/me-hub/src/path_fmt.rs` · `assets/canvas-2d-mvp/scenes/Main.mscene.ron` · `scripts/check-arch.py`
- **写作准则**：ASD-STE100（主动语态、单一职责短句、术语一致、零歧义）

---

## 0. 跨端视觉规范口径与权威契约对齐

### 0.1 跨子系统六项硬契约对齐

本规格严格对齐 [webgpu-player-build.md](webgpu-player-build.md) 第 0 章，统一 Editor 构建面板、CLI 输出与浏览器宿主 DOM 的全部标识与状态契约：

1. **工程清单文件名**：固定使用 `meproject.ron`（引擎版本对齐 `2.0.0-alpha.0`）。
2. **CLI 构建命令**：规范入口为 `me-cli build <project> --target web-wasm --out <dir> [--release | --debug] [--scene <rel_path>]`，大小写不敏感兼容 `web` 与 `wasm` 别名。
3. **Web 资源索引文件名**：固定使用 `mengine-web-manifest.json`，记录有序场景清单、全文件字节长度、`BLAKE3` 64 位小写十六进制摘要及 `required` 分级标记。
4. **浏览器宿主固定 DOM 节点 ID**：画布 `#me-canvas`、中文输入法代理框 `#me-ime-proxy`、启动进度遮罩 `#me-boot-overlay`、运行态诊断胶囊 `#me-hud`、致命故障覆盖层 `#me-error-overlay`。
5. **结构化启动与错误回执**：全局只读挂载 `window.__MENGINE_LAUNCH_REPORT__`，`status` 限定为 `"Booting" | "Ready" | "Failed"`，物理渲染目标尺寸字段固定为 `target_size: [width, height]`，错误码限定为 11 类标准 `WebErrorCode`。
6. **单线程免特殊响应头基线**：固定采用 `wasm32-unknown-unknown` 单线程模型，不依赖 `SharedArrayBuffer` 与 `COOP / COEP` 响应头；严禁静默回退至 WebGL2 或软件 Canvas2D。

### 0.2 Editor `me-ui` 与 Browser DOM 统一视觉令牌表

编辑器原生自绘面板（`crates/me-editor/src/theme_ext.rs` `pk::*`）与网页宿主内联样式（`index.html` `:root` CSS 变量）共享同一套 PinK × MEngine 深色视觉令牌：

| 语义角色 | Editor `pk::*` 令牌 | Browser CSS 变量 | sRGB Hex / RGBA | 跨端使用场景 |
| :--- | :--- | :--- | :--- | :--- |
| **顶栏与遮罩底色** | `pk::TITLE` | `--me-bg-shell` | `#181818` | Editor 模态窗顶栏、`#me-boot-overlay` 与 `#me-error-overlay` 全屏底色 |
| **面板主体底色** | `pk::SIDE` | `--me-bg-panel` | `#1F1F1F` | Editor `ModalDialog` 主体、网页故障卡片主体底色 |
| **卡片与输入底色** | `pk::INPUT` | `--me-bg-card` | `#2A2A2A` | 平台单选卡片、输入框、代码诊断块与 `hint` 容器底色 |
| **画布不透明底色** | — | `--me-bg-canvas` | `#000000` | `#me-canvas` 固定纯黑背景（配合 `CompositeAlphaMode::Opaque` 阻断透底） |
| **常规分割细线** | `pk::LINE` | `--me-line` | `#2B2B2B` | `1 px` 顶底栏分割线、未到达进度条底轨 |
| **控件与浮层描边** | `pk::INPUT_BORDER` / `pk::FLOAT_BORDER` | `--me-border` | `#3A3A3A` / `#38383E` | 输入框常态描边、模态窗与网页故障卡外框 |
| **主强调与焦点色** | `pk::PINK` | `--me-accent` | `#F0507A` | 主操作按钮填充、激活平台卡描边、全端统一 `1.5 px` 键盘焦点环 |
| **WebGPU 专题青色** | `pk::IC_CANVAS` | `--me-cyan` | `#38BDF8` | WebGPU 平台标识、`No COOP/COEP` 部署徽章、网页加载进度辅助高亮 |
| **成功语义色** | `pk::OK` | `--me-ok` | `#2FBF71` | 工具链就绪徽标、已完成构建阶段、构建成功操作卡边框 |
| **警告语义色** | `pk::WARN` | `--me-warn` | `#F5A524` | `Play` 模式门控、非空外部目录提示、3D 组件边界提示、取消停驻态 |
| **错误阻断语义色** | `pk::ERR` | `--me-err` | `#F04D58` | 前置诊断红框、`Cancel Build` 描边、`#me-error-overlay` 错误码徽章 |
| **三级文本色阶** | `pk::HI` / `pk::TEXT` / `pk::MUTED` | `--me-fg-hi` / `--me-fg` / `--me-fg-muted` | `#E7E7E7` / `#CCCCCC` / `#8B8B8B` | 标题高亮、正文说明、次级路径与耗时数字 |

- **自绘与 DOM 细线硬纪律**：Editor `me-ui` 凡宽或高 `<= 4.0 px` 的节点（`3.0 px` 分段进度条、`1.0 px` 分割线、`3.0 px` 滚动条）必须显式设置 `corner_radius: 0.0`（覆盖 `UiStyle::default()` 的 `6.0` 圆角防止 SDF 胶囊化裁切）；按钮／卡片内纯展示子节点统一采用 `"{parent}::{part}"` 命名以透传父节点点击命中。网页端 `#me-boot-bar` 同样采用 `3 px` 直角细轨（`border-radius: 0`）。

---

## 1. Editor 构建入口复用、历史桩修正与模块切分边界

### 1.1 构建面板入口与模态层宿主复用

编辑器复用现有 `File > Build Settings...` 模态窗口承载 WebGPU 构建全流程，不新增独立浮动工具窗：

1. **菜单入口**：保留 `crates/me-editor/src/menus.rs` 中 `Menu_File -> OpenBuildSettingsBtn` 与 `Menu_Window -> OpenBuildSettingsBtn`，点击后设置 `state.active_modal = ActiveModal::BuildSettings`。
2. **全局快捷键提升**：将 `crates/me-editor/src/keyboard.rs` 中的 `Ctrl+Shift+B` 上移至 `handle_global_shortcut`。当 `!state.game_captured()` 时，即便焦点位于层级搜索框或检视器输入框内，按 `Ctrl+Shift+B` 仍直接切换 `ActiveModal::BuildSettings`。
3. **模态宿主升级**：复用 `crates/me-editor/src/modal_windows.rs` 的 `ModalBackdrop`（`popup: true`, `fill_color: [0.0, 0.0, 0.0, 0.56]`）与 `ModalDialog`（`fill_color: pk::SIDE`, `border_color: pk::FLOAT_BORDER`, `corner_radius: 8.0`）。将 `ActiveModal::BuildSettings` 基准尺寸由 `(620.0, 430.0)` 升级为 **`(680.0, 560.0)`**，并按窗口工作区自适应钳制（见 §4.4）。
4. **打开面板即触发轻量预检**：每次打开 `BuildSettings` 或切换至 `BuildTarget::WebWasm` 时，同步刷新 `meproject.ron` 有序场景校验状态，并在后台单次异步探测 `rustc`、`wasm32-unknown-unknown` 与 `wasm-bindgen-cli` 版本缓存（耗时 `< 150 ms`，零阻塞首帧渲染）。

### 1.2 历史偏差与桩代码修正清单（`F-01 ~ F-06`）

对照当前源码，程序实现阶段必须逐项完成以下六处修正：

| 编号 | 所在文件与行号 | 当前偏差或桩实现 | 强制修正契约 |
| :---: | :--- | :--- | :--- |
| **F-01** | `crates/me-editor/src/theme_ext.rs`<br/>L308–L314 | `WebWasm.cli_name()` 返回 `"wasm32-webgpu"`；`WindowsX64.cli_name()` 返回 `"windows-x64"`（均不在 `ExportTarget::parse` 集合内）。 | `BuildTarget::WebWasm.cli_name()` 改为 **`"web-wasm"`**；`BuildTarget::WindowsX64.cli_name()` 改为 **`"windows"`**；`BuildTarget::AndroidApk.cli_name()` 保持 `"android-arm64"`。 |
| **F-02** | `crates/me-editor/src/theme_ext.rs` L300–L323<br/>`modal_windows.rs` L343–L361 | 标签为 `"WebAssembly (WebGPU)"`；硬编码假单文件路径 `"Output: target/dist/wasm32-webgpu/<scene>.wasm"`；卡片标签宽写死 `170.0`。 | `WebWasm.label()` 改为 **`"WebGPU (wasm32)"`**；删除假路径标签，替换为可编辑输出目录行 `BuildOutDirRow`；平台卡片标签宽按 `(card_w - 16.0).max(80.0)` 动态计算。 |
| **F-03** | `crates/me-editor/src/tool_actions.rs`<br/>L380, L517–L530 | `export_build_manifest` 向工程内 `<project>/tmp/docs-artifacts/builds` 写假文本 `build-manifest.txt` 并立即关闭模态窗。 | **彻底删除 `export_build_manifest`**。点击 `RunBuildBtn` 校验外部 `<out>` 后，后台异步调用 `me-cli build <project> --target web-wasm --out <dir> [--release \| --debug]`，构建期间保持模态窗打开。 |
| **F-04** | `crates/me-editor/src/modal_windows.rs`<br/>L77, L368 | 顶栏右上角 `[X]` 与底栏 `"Close"` 共用同一节点 ID `"CloseModalBtn"`，触发悬停双高亮与焦点冲突。 | 顶栏 `[X]` 保持 `"CloseModalBtn"`；底栏按钮重命名为 **`"BuildCloseBtn"`**，非构建态下两者均执行关闭弹窗。 |
| **F-05** | `crates/me-editor` 新增构建控件 | `Cargo.lock` 禁止漂移；`UiStyle` 默认圆角 `6.0`。 | 严格遵守 `<= 4.0 px` 细轨 `corner_radius: 0.0` 与 `"::"` 子节点命名；文件夹拾取、资源管理器定位、剪贴板与本地预览服务全部复用既有 `windows-sys 0.61`、`Command` 与 `tiny_http 0.12`，零新增第三方包。 |
| **F-06** | `crates/me-cli/src/export.rs`<br/>L44–L114 | 旧版 `export_web_wasm` 输出 `#0e1016` 背景、常驻显示左上角 `#me-hud`（遮挡 `[32, 53]` 状态文本），且硬编码 `"WebGL2-Fallback"` 桩逻辑。 | 替换为真实 `web_build.rs` + `web_manifest.rs` 流水线：`#me-canvas` 纯黑 `#000000` 背景，`#me-hud` 默认 `display: none`，补齐内联经典 `<script>` 前置守卫、`#me-boot-overlay`、`#me-error-overlay`、`#me-ime-proxy` 与 `WebLaunchReport` 四路发布，彻底移除 WebGL2 回退字样。 |

### 1.3 单文件 `<= 600` 行架构门禁与模块切分

为严守 `scripts/check-arch.py` 单文件 `<= 600` 行零新增告警红线，编辑器构建面板拆分为三个独立子模块（兼顾 `project-scene-list.md` §1.2 场景清单面板职责）：

| 模块路径 | 行数上限 | 核心职责边界 |
| :--- | :---: | :--- |
| `crates/me-editor/src/build_settings_state.rs` | **`<= 260` 行** | 定义 `BuildUiState`、`BuildJobPhase`（8 态）、`ToolchainProbeSnapshot`、`BuildDiagModel`、默认外部路径推导、`is_inside_project` 判定及 `middle_elide_path` 适配。 |
| `crates/me-editor/src/build_settings_modal.rs` | **`<= 320` 行** | 构建 `BuildSettingsPane` 完整 `UiTree`（有序场景表、平台卡片、WebGPU 环境与支持边界条、输出路径行、配置项、诊断卡／进度条／成功卡与吸底操作栏）。 |
| `crates/me-editor/src/build_settings_actions.rs` | **`<= 320` 行** | 处理按钮点击、模态焦点环、场景增删重排与 `Undo / Redo`、`me-cli` 异步拉起与 `stderr` 解析、Windows `JobObject` 进程树取消、`.me-web-staging-*` 清理、文件夹选择与 `127.0.0.1` 预览服务。 |
| 既有文件精简挂接 | 净减行数 | `modal_windows.rs` 移除旧构建函数（降至 `~330` 行）；`tool_actions.rs` 委托新模块（降至 `~518` 行）；`keyboard.rs` 在模态分支委托按键路由（保持 `<= 600` 行）；`state.rs` 仅挂载 `pub(crate) build_ui: BuildUiState`。 |

---

## 2. 构建目标、有序场景清单、输出路径与配置项规范

### 2.1 `BuildSettingsPane` 结构与固定控件节点 ID 全表

`ModalDialog` 内部采用**“吸顶标题栏 + 中部自适应内容区（极端矮屏内部滚动）+ 吸底常驻操作栏”**三段垂直结构：

```text
ModalBackdrop (popup: true, fill: rgba(0,0,0,0.56))
└── ModalDialog (680×560 target, fill: pk::SIDE, border: pk::FLOAT_BORDER, radius: 8.0)
    ├── ModalHeader (38 px, fill: pk::TITLE) -> ModalHeader::ic, ModalHeader::title, CloseModalBtn
    ├── ModalHeader::line (1 px, corner_radius: 0.0, fill: pk::LINE)
    └── BuildSettingsPane (Column, width: mw, height: mh - 39)
        ├── BuildBodyViewport (flex_grow: 1.0, clip_children: true)
        │   ├── BuildBodyContent (Column, pad: [14, 10, 14, 10], offset by -build_ui.body_scroll)
        │   │   ├── 1. BuildScenesHdr + BuildScenesBox (+ BuildNoStartupSceneBanner when K == 0)
        │   │   ├── 2. BuildPlatHdr + BuildPlatRow (BuildTarget_Win / BuildTarget_Wasm / BuildTarget_Android)
        │   │   ├── 3. BuildWebEnvBar + BuildWebScopeStrip (仅当 BuildTarget == WebWasm 时挂载)
        │   │   ├── 4. BuildOutDirRow + BuildOutDirHintRow
        │   │   ├── 5. BuildConfigRow (BuildDevToggle + BuildProfileFlagBadge + BuildCopyCliCmdBtn)
        │   │   └── 6. BuildStatusSlot (互斥挂载 BuildDiagCard | BuildProgressPanel | BuildSucceededCard)
        │   └── BuildBodyScrollbar (width: 3 px, corner_radius: 0.0, 仅当内容高 > 视口高时显示)
        ├── BuildFoot::line (1 px, corner_radius: 0.0, fill: pk::LINE)
        └── BuildFoot (height: 36 px normal / 30 px compact, pad_lr: [14, 14], 常驻底部不随滚动隐藏)
```

| 所属区域 | 固定节点 ID | 控件类型 | 视觉与交互职责 |
| :--- | :--- | :--- | :--- |
| **顶栏／底栏关闭** | `CloseModalBtn` / `BuildCloseBtn` | `IconBtn` / `TextBtn` | 非构建态关闭模态窗；构建运行中置灰禁用（`pk::DIM`），防止遗留孤儿构建进程。 |
| **场景清单表头** | `BuildAddOpenSceneBtn`<br/>`BuildMoveSceneUpBtn`<br/>`BuildMoveSceneDownBtn`<br/>`BuildRemoveSceneBtn` | `TextBtn` + 3 × `IconBtn` (`22×22`) | `"+ Add Open Scene"` 追加当前已保存场景；上下箭头与垃圾桶对选中行执行重排或从清单移除（不删磁盘场景文件）。 |
| **场景列表主体** | `BuildScenesBox`<br/>`BuildSceneRow_<i>`<br/>`BuildSceneToggle_<i>`<br/>`BuildSceneFixMetaBtn_<i>` | 列表容器 + 行 + 复选框 + 修复按钮 | 展示 `meproject.ron` 全部场景记录，右侧标明连续 `Build Index 0..K-1` 或 `—`；缺／错 `.meta` 时提供行内 `"Sync .meta"`。 |
| **零场景阻断条** | `BuildNoStartupSceneBanner`<br/>`BuildEnableFirstSceneBtn` | 错误横幅 + `TextBtn` | 当启用场景数 `K == 0` 时常驻提示 `[NoEnabledStartupScene]` 并提供一键启用首行。 |
| **平台目标行** | `BuildTarget_Win`<br/>`BuildTarget_Wasm`<br/>`BuildTarget_Android` | 3 等宽单选卡片 (`Button`) | 对应 `Windows x64`（`windows`）、`WebGPU (wasm32)`（`web-wasm`）、`Android (ARM64)`（`android-arm64`）；激活态描 `pk::PINK` 边框与 `pk::SEL` 底色。 |
| **Web 环境与边界** | `BuildWebEnvBar`<br/>`BuildRecheckToolchainBtn`<br/>`BuildWebScopeStrip` | 胶囊条 + `TextBtn` + 提示条 | 仅在 `WebWasm` 下展示工具链三探针状态、`Single-Thread · No COOP/COEP` 标识、`[Re-check]` 按钮及 Canvas 2D 支持边界静态扫描提示。 |
| **输出目录行** | `BuildOutDirInput`<br/>`BuildOutBrowseBtn`<br/>`BuildRevealOutBtn`<br/>`BuildResetDefaultOutBtn` | `TextInput` + `TextBtn` + `IconBtn` | 编辑／浏览／打开外部 `<out>` 目录；落入 `<project>` 树内时描 `pk::ERR` 红框并展示 `"Use Default"` 一键修正。 |
| **构建配置行** | `BuildDevToggle`<br/>`BuildProfileFlagBadge`<br/>`BuildCopyCliCmdBtn` | `Checkbox` + 徽章 + `TextBtn` | 未勾选映射 `--release`（默认），勾选映射 `--debug`；`[Copy CLI]` 复制带双引号转义的完整 CLI 命令。 |
| **动态状态槽** | `BuildDiagCard`<br/>`BuildProgressPanel`<br/>`BuildSucceededCard` | 互斥状态面板 | 承载前置／CLI 错误诊断卡（§3）、4 阶段构建进度条（§4.1）或构建成功与 HTTP 预览引导卡（§2.5）。 |
| **底栏主控区** | `BuildPlayModeGuard`<br/>`BuildExitPlayBtn`<br/>`RunBuildBtn`<br/>`CancelBuildBtn` | 守卫提示 + 主按钮 | `Play` 模式下显示 `[Stop Play Mode]` 并禁用构建；就绪态显示品红 `RunBuildBtn ("Build Player")`；运行中原位切换为红框 `CancelBuildBtn ("Cancel Build")`。 |

### 2.2 有序场景清单（`Scenes in Build`）交互契约

严格对齐 [project-scene-list.md](project-scene-list.md) §2 与 [webgpu-player-build.md](webgpu-player-build.md) §2.2.1：

1. **连续 `Build Index` 编号与 Web 预加载语义联动**：
   - `build_index == Some(0)`：右侧显示品红 **`0 ★`**（启动场景，Web 端对应 `startup_scene` 且依赖闭包标记 `required: true`）；
   - `build_index == Some(k)`（`k >= 1`）：显示亮白整数 `k`（次级启用场景，Web 端独占载荷标记 `required: false`，首帧 `Ready` 后后台 2 路静默预取）；
   - `enabled == false`：路径置灰 `pk::MUTED`，右侧显示 **`—`**（打包完全排除，绝不写入 `<out>`）。
2. **旧工程零写盘读取与单事务撤销**：
   - 当 `meproject.ron` 中 `scenes == None` 时，打开面板仅在内存派生单行 `[Index 0 = manifest.startup_scene]`，未编辑时不改写磁盘 `meproject.ron` 字节。
   - 点击 `BuildAddOpenSceneBtn` 对相同 `AssetGuid` 或相同物理路径自动去重并聚焦既有行；未保存场景提示先执行 `File > Save Scene`。
   - 勾选切换、上下移动、拖拽重排或移除条目时，自动将 `manifest.startup_scene` 同步至最新 `Index 0` 路径，经 `atomic_ron` 落盘并记入单笔可 `Ctrl+Z / Ctrl+Y` 撤销的清单编辑记录。
3. **行内微章与零启用阻断**：
   - 启用行异常：`SceneFileMissing` 显示红章 `"! Missing File"`；`SceneMetaMissing` / `SceneGuidMismatch` 显示红章与 `BuildSceneFixMetaBtn_<i> ("Sync .meta")`，立即阻断构建。
   - 禁用行异常：仅显示琥珀微章 `"! Missing (Skipped)"`，不阻断其余启用场景导出。
   - 当 `K == 0` 时，`BuildScenesBox` 描红框并挂载 `BuildNoStartupSceneBanner`，禁用 `RunBuildBtn`。

### 2.3 平台目标卡片、WebGPU 环境条与 Canvas 2D 边界提示

1. **三平台卡片动态副标题**：
   - `BuildTarget_Win`：`"Windows x64"` / `"Standalone · Ready"`（`pk::OK`）；
   - `BuildTarget_Wasm`：**`"WebGPU (wasm32)"`** / 全部就绪显示 `"● Ready · rustc 1.100.1"`（`pk::OK`），探测中显示 `"◌ Checking toolchain…"`（`pk::INFO`），缺组件或版本失配显示 `"▲ Toolchain Setup Needed"`（`pk::WARN` 并展开对应 Exit `4` 诊断卡）；
   - `BuildTarget_Android`：`"Android (ARM64)"` / `"Gradle Scaffold · Vulkan"`（`pk::MUTED`）。
2. **`BuildWebEnvBar`（高 `26 px`）**：并列展示 `rustc 1.100.1`、`wasm32-unknown-unknown`、`wasm-bindgen 0.2.130` 三枚校验徽标、青色部署胶囊 **`"Single-Thread · No COOP/COEP"`** 及右侧 `[Re-check]` 按钮。
3. **`BuildWebScopeStrip`（静态支持边界扫描，非阻断）**：
   - 启用场景含 3D 渲染组件（`MeshRenderer` / `Camera3D` / 3D 光源）：琥珀色 `pk::WARN` 提示 `"⚠ 3D components in enabled scenes: WebGPU v1 targets Canvas 2D & light static meshes (<=64 MiB); heavy GLB streaming & realtime HDRI baking are unsupported."`；
   - 启用场景含 `ParticleSystem2D` / `AudioSource` / `UiInputField`：提示 GPU 粒子超限回退 CPU、WebAudio 首次用户手势解锁、中文 IME 经 `#me-ime-proxy` 代理及剪贴板需 `Ctrl/Cmd+C/V/X` 手势；
   - 标准纯 2D / UI 场景：`pk::MUTED` 提示 `"ℹ Canvas 2D WebGPU v1: RGBA8 MECOOK2R cook · Requires https:// or http://127.0.0.1|localhost (no WebGL2 fallback)."`

### 2.4 输出路径推导、长路径中间省略与四态安全校验

1. **默认路径推导**：首次切换至 `BuildTarget::WebWasm` 时，默认填充工程外部兄弟目录 **`<project_parent>/Builds/<project_name>-web`**（支持中文与空格路径；盘符根工程回退 `<home>/MEngineBuilds/<project_name>-web`）。
2. **失焦中间省略与聚焦全路径编辑**：`BuildOutDirInput` 失焦时调用 `middle_elide_path` 剥离 `\\?\` 并保留盘符头与末尾 `<project_name>-web` 目录名，悬停在状态栏回显完整路径；聚焦时展示完整路径并支持中文 IME 组字；`BuildOutBrowseBtn` 调用原生 `IFileOpenDialog`（`FOS_PICKFOLDERS`）。
3. **四态实时校验契约**：

| 路径判定状态 | 输入框描边 | `BuildOutDirHintRow` 内联反馈 | `RunBuildBtn` |
| :--- | :---: | :--- | :---: |
| **1. 等于 `<project>` 或位于 `<project>` 子目录内** | `pk::ERR` 红框 (`1.5 px`) | `"⊗ [UnsafeOutDirInsideProject] Output folder must be outside <project> to prevent recursive packaging."` + `[Use Default]` | **禁用** |
| **2. 空路径、非法盘符或含控制字符** | `pk::ERR` 红框 (`1.5 px`) | `"⊗ [MissingOutDir] Choose a valid writable output folder outside <project>."` + `[Use Default]` | **禁用** |
| **3. 位于 `<project>` 外部且目录非空** | `pk::WARN` (`1.0 px`) | `"⚠ Non-empty folder: stages in sibling '.me-web-staging-<pid>-<nonce>' and atomically replaces <out> after BLAKE3 check."` | **启用** |
| **4. 位于 `<project>` 外部且不存在或为空** | `pk::INPUT_BORDER` | `"✓ External output path ready (staged via sibling .me-web-staging-* before publish)."` | **启用** |

### 2.5 构建配置与成功态快捷操作（严禁 `file://` 直开）

1. **`Development Build` 互斥映射**：未勾选默认传 `--release`（显示 `--release · Optimized Wasm`）；勾选传 `--debug`（显示 `--debug · Symbols + Fallback PNGs`），单布尔值杜绝 `MutuallyExclusiveProfileFlags`。
2. **`BuildSucceededCard`（构建成功保持模态窗打开）**：
   - 第 1 行：`"✓ WebGPU Package Ready"` + 从 `<out>/mengine-web-manifest.json` 读取场景数、文件数、`required_bytes` / `total_bytes`（MiB）与耗时；当 `required_bytes > 64 MiB` 时追加琥珀色分包预算提示。
   - 第 2 行：`"ℹ Serve over HTTP/HTTPS (127.0.0.1 / localhost). Never open index.html via file:// (blocked by ES Module CORS & WebGPU)."`
   - 第 3 行（严禁任何按钮直接打开 `file:///.../index.html`）：
     1) `BuildRevealOutBtn ("Reveal in Explorer")`：执行 `explorer /select,"<out>\index.html"` 定位产物目录；
     2) `BuildCopyServeCmdBtn ("Copy Local HTTP Serve Command")`：复制 `python -m http.server 8080 --bind 127.0.0.1 --directory "<out>"`；
     3) `BuildServeAndOpenBtn ("Serve & Open (127.0.0.1)")`：复用 `tiny_http 0.12` 在后台绑定 `127.0.0.1:0`（配置 `.wasm -> application/wasm`、`.js -> text/javascript; charset=utf-8`、`.json -> application/json` + `Cache-Control: no-cache`），打开系统浏览器访问 **`http://127.0.0.1:<port>/index.html`**，并在旁提供 `BuildStopPreviewSrvBtn ("Stop Server")`。

---

## 3. 工具链、场景、脚本与资产错误前置诊断规范

### 3.1 `BuildDiagCard` 双源采集与卡片结构

编辑器结合**面板实时前置校验**与 **`me-cli` `stderr` 双行协议解析**（`me-cli error [<code>]: <reason>` + `hint: <fix>`）渲染统一红框卡片 `BuildDiagCard`：
- 顶行：`BuildDiagCodeBadge`（`[<code> · Exit <n>]` 或 `[<code> · Preflight]`）+ 右侧阶段标签 `BuildDiagStageTag`；
- 原因行：`BuildDiagReason`（最多 2 行折行，保留首部定性与尾部文件名／`line:col`）；
- 修复框：`BuildDiagHintBox` -> `BuildDiagHintText`（等宽字体完整显示标准 `hint:`）；
- 动作栏：`BuildDiagActions`（按错误类别动态挂载 `BuildDiagCopyCmdBtn`、`BuildRecheckToolchainBtn`、`BuildDiagLocateAssetBtn`、`BuildDiagSyncMetaBtn`、`BuildResetDefaultOutBtn`、`BuildDiagOpenConsoleBtn`）。

### 3.2 全部 19 项 CLI 诊断码（23 细分码）UI 映射总表

| # | 诊断码（`<code>`） | 退出码 | 前置／阶段时机 | 原因摘要展示 | 标准 `hint:` 文本（对齐技术规格 §1.4.3） | `[Copy Command]` 纯剪贴板命令 | 卡片动作按钮 |
| :-: | :--- | :-: | :--- | :--- | :--- | :--- | :--- |
| **D01** | `InvalidCliArguments` | `2` | CLI 参数兜底 | 参数缺失 `<project>`、开关缺值或含未知标志 | `Usage: me-cli build <project> --target web-wasm --out <dir> [--release \| --debug] [--scene <rel_path>]` | `me-cli build "<project>" --target web-wasm --out "<out>" --release` | `Copy Command` |
| **D02** | `UnsupportedExportTarget` | `2` | CLI 目标兜底 | `--target` 不在受支持导出目标集合内 | `Pass --target web-wasm (or windows, android).` | `me-cli build "<project>" --target web-wasm --out "<out>"` | `Copy Command` |
| **D03** | `MissingOutDir` | `2` | **UI 实时拦截** + CLI | 未指定有效外部输出目录 `--out <dir>` | `Pass an explicit output directory outside the project root, e.g. --out <build_dir>.` | — | `Use Safe Default Folder` · `Browse...` |
| **D04** | `MutuallyExclusiveProfileFlags` | `2` | CLI 互斥标志兜底 | 同时传入了 `--release` 与 `--debug` | `Pass either --release (default) or --debug, not both.` | — | `Copy Command` |
| **D05** | `UnsafeOutDirInsideProject` | `2` | **UI 实时红框拦截** + CLI | `<out>` 等于或位于 `<project>` 源目录树内部 | `Choose an --out directory outside the <project> source tree to prevent recursive packaging.` | — | `Use Safe Default Folder` · `Browse...` |
| **D06** | `WebToolchainRustcMissing` | `4` | **开窗探针拦截** + CLI | 未检测到 `rustc` 或 `cargo` 可执行文件 | `Install Rust 1.100.1 via rustup: rustup toolchain install 1.100.1-x86_64-pc-windows-msvc` | `rustup toolchain install 1.100.1-x86_64-pc-windows-msvc` | `Copy Command` · `Re-check Toolchain` |
| **D07** | `WebToolchainVersionMismatch` | `4` | **开窗探针拦截** + CLI | 主机 `rustc` 版本低于锁定的 `1.100.1` | `Switch to the locked engine toolchain: rustup default 1.100.1-x86_64-pc-windows-msvc` | `rustup default 1.100.1-x86_64-pc-windows-msvc` | `Copy Command` · `Re-check Toolchain` |
| **D08** | `WebTargetNotInstalled` | `4` | **开窗探针拦截** + CLI | 未安装 `wasm32-unknown-unknown` 标准库目标 | `Install the Wasm standard library target: rustup target add wasm32-unknown-unknown` | `rustup target add wasm32-unknown-unknown` | `Copy Command` · `Re-check Toolchain` |
| **D09** | `WasmBindgenCliMissing` | `4` | **开窗探针拦截** + CLI | 未找到 `wasm-bindgen` CLI 可执行程序 | `Install the exact locked wasm-bindgen CLI: cargo install wasm-bindgen-cli --version 0.2.130 --locked` | `cargo install wasm-bindgen-cli --version 0.2.130 --locked` | `Copy Command` · `Re-check Toolchain` |
| **D10** | `WasmBindgenVersionMismatch` | `4` | **开窗探针拦截** + CLI | `wasm-bindgen` 版本不等于锁定的 `0.2.130` | `Align wasm-bindgen-cli with Cargo.lock: cargo install wasm-bindgen-cli --version 0.2.130 --locked --force` | `cargo install wasm-bindgen-cli --version 0.2.130 --locked --force` | `Copy Command` · `Re-check Toolchain` |
| **D11** | `EngineWorkspaceNotFound` | `4` | **开窗探针拦截** + CLI | 找不到引擎工作区 `crates/me-web-player/Cargo.toml` | `Set ME_ENGINE_ROOT=<path/to/MEgine> pointing to the engine workspace.` | `$env:ME_ENGINE_ROOT="<engine_root>"` | `Copy Command` · `Re-check Toolchain` |
| **D12** | `NoEnabledStartupScene` | `3` | **场景表实时拦截** + CLI | `meproject.ron` 中无 `enabled == true` 启用场景 | `Enable at least one scene in Build Settings (meproject.ron) or pass --scene <rel_path>.` | — | `Enable First Scene` · `+ Add Open Scene` |
| **D13** | `InvalidRelativePath`<br/>`PathOutsideRoot` | `3` | **场景表预检** + CLI | 场景路径含 `..`、盘符或越出 `<project>` 根目录 | `Use a safe project-relative scene path with forward slashes, e.g. assets/scenes/Main.mscene.ron.` | — | `Remove Invalid Entry` |
| **D14** | `SceneFileMissing`<br/>`SceneMetaMissing`<br/>`SceneGuidMismatch`<br/>`SceneCorruptOrUnsupported` | `3` | **场景表微章** + CLI 预检 | 启用场景缺文件、缺 `.meta`、GUID 冲突或场景恢复校验失败（含 `DuplicateSceneGuid` 去重） | `Fix or re-save the scene and its .meta sidecar in MEngine Editor before building.` | — | `Locate in Project` · `Sync .meta GUID` · `View Full Log` |
| **D15** | `ScriptPreflightFailed` | `3` | Stage 1 脚本预检 | 引用脚本缺失、越根、为未编译 `.ts` 或存在 JS 语法错误 | `Check script paths, .meta GUIDs, and JS syntax reported above.` | — | `Locate in Project` · `View Full Log` |
| **D16** | `AssetCookFailed` | `3` | Stage 2 `MECOOK2R` 烘焙 | 贴图解码失败、Sprite 切片越界、瓦片依赖缺失或网格烘焙失败 | `Inspect the failing asset path and .meta settings, then re-run me-cli build.` | — | `Locate in Project` · `View Full Log` |
| **D17** | `WasmCargoBuildFailed` | `5` | Stage 3 Cargo Wasm 编译 | `cargo build -p me-web-player --target wasm32-unknown-unknown` 编译失败 | `Review compiler diagnostics above (target cache: target/wasm-player).` | `cargo check -p me-web-player --target wasm32-unknown-unknown --locked` | `View Full Log` · `Copy Command` |
| **D18** | `WasmBindgenExecFailed` | `5` | Stage 4 JS/Wasm 绑定 | `wasm-bindgen 0.2.130` 生成胶水模块非零退出 | `Verify wasm-bindgen 0.2.130 integrity and re-run with --debug if investigating exports.` | `cargo install wasm-bindgen-cli --version 0.2.130 --locked --force` | `View Full Log` · `Copy Command` · `Re-check Toolchain` |
| **D19** | `OutputPublishIoFailed` | `5` | Stage 4 暂存与原子替换 | `.me-web-staging-*` 写入或原子替换 `<out>` 发生 I/O 或句柄锁冲突 | `Ensure <out> is writable and not locked by another process.` | — | `Reveal in Explorer` · `Use Safe Default Folder` · `View Full Log` |

### 3.3 `[Locate in Project]` 资产跳转定位流程

点击 `BuildDiagLocateAssetBtn` 时：100% 保留 `state.build_ui` 草稿，关闭当前模态窗，自动激活并展开 `Project` 停靠面板至 `<project>/<rel>`（若主文件缺失则回退选中配对 `.meta` 或最近存在的父目录），将该条目滚入视口居中高亮，同时向 `Console` 面板写入带 `[Build Preflight]` 前缀的错误记录；修复后按 `Ctrl+Shift+B` 重开面板即自动复检消警。

---

## 4. Editor 异步构建进度、确定性取消、键盘交互与窗口尺寸预算

### 4.1 后台 4 阶段进度与确定性取消状态机

1. **8 态流转与 `Play` 门控**：状态机流转 `Idle -> Preflight (1/4) -> CookingWebCache (2/4) -> CompilingWasm (3/4) -> BindingAndPublishing (4/4) -> Succeeded | Failed | Canceled`。`state.is_playing == true` 时底栏展示 `BuildPlayModeGuard` 与 `BuildExitPlayBtn ("Stop Play Mode")` 并禁用 `RunBuildBtn`。
2. **后台无黑框非阻塞调度**：工作线程以 `CREATE_NO_WINDOW` 拉起 `me-cli` 并绑定 Windows `JobObject`（`JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`）；编辑器主线程每帧通过 `try_recv` 刷新 `BuildProgressPanel`（含 4 段 `height: 3.0 px, corner_radius: 0.0` 分段轨道 `BuildStageSeg_0..3`、阶段标题、已用秒数与单行滚动日志），维持 `60 FPS` 响应。
3. **`[Cancel Build]` 四项硬保障**：运行期间写控件全部只读锁定，底栏切换红框 `CancelBuildBtn`。点击 `CancelBuildBtn` 或按 `Escape` 立即：① 终止整棵 `JobObject` 子进程树并释放 `<engine_root>/target/wasm-player/.cargo-lock`；② 递归删除当次 `<out_parent>/.me-web-staging-<pid>-*` 临时目录；③ 保持既有 `<out>` 上一版可用产物零改动；④ 保留面板草稿并显示琥珀色 `"◼ Build canceled at Stage k/4 — previous output & settings preserved"`。

### 4.2 Editor 模态窗键盘操作与四级 `Escape` / IME 保护

- **焦点隔离环（`Tab / Shift+Tab`）**：严格限制在 `BuildSettingsPane` 可见可用控件间循环（构建运行中仅驻留 `CancelBuildBtn`）；窄窗滚动容器自动滚入当前聚焦控件。
- **方向键与列表操作**：焦点在 `BuildPlatRow` 时 `ArrowLeft / ArrowRight` 切换目标平台；焦点在 `BuildScenesBox` 时 `ArrowUp / ArrowDown` 切行、`Space` 切换勾选、`Alt+ArrowUp / Alt+ArrowDown` 重排顺序、`Delete` 移除清单项；非输入聚焦态 `Ctrl+Z / Ctrl+Y` 仅撤销／重做场景清单编辑，绝不穿透修改底层场景实体。
- **四级 `Escape` 退栈**：
  1) `!state.ime_preedit.is_empty()`：仅清空中文输入法未上屏 `preedit`，保留 `BuildOutDirInput` 已输入字符与编辑焦点，不关窗；
  2) `focused_input == BuildOutDir`：回滚本次未提交路径修改并退出输入框焦点，不关窗；
  3) 构建运行中：触发确定性 `CancelBuildBtn` 取消构建，保持模态窗打开展示取消回执；
  4) 常态空闲：关闭 `ActiveModal::BuildSettings`。

### 4.3 Editor 常见窗口尺寸与 `880 × 640` 窄窗预算

模态窗外框按 `mw = 680.0.min((win_w - 48.0).max(360.0))`、`mh = 560.0.min((win_h - 72.0).max(320.0))` 自适应钳制（避开顶栏 `40 px` 与底栏 `24 px`）：

| 窗口档位 | 物理像素 | DPI (`sf`) | 逻辑尺寸 (`win_w × win_h`) | 模态窗 `[mx, my, mw, mh]` | 展开 `BuildDiagCard` 可达性结论 |
| :--- | :---: | :---: | :---: | :---: | :--- |
| **标准桌面宽屏** | `1600 × 900` | `1.0` | `1600 × 900` | `[460, 178, 680, 560]` | 零滚动，全控件单屏直点 |
| **主流 HD 窗口** | `1280 × 720` | `1.0` | `1280 × 720` | `[300, 88, 680, 560]` | 零滚动，全控件单屏直点 |
| **紧凑横屏窗口** | `1024 × 720` | `1.0` | `1024 × 720` | `[172, 88, 680, 560]` | 零滚动，全控件单屏直点 |
| **最小支持窄窗** | **`880 × 640`** | `1.0` | **`880 × 640`** | **`[100, 48, 680, 560]`** | **零滚动**：`Header (39)` + `Scenes (110)` + `Platform/Env/Scope (136)` + `OutDir/Config (78)` + `DiagCard (126)` + `Padding (40)` + `Foot (31)` = `560 px`，底边 `608 <= 616`，全部 18 类按钮单屏直点 |
| **FHD @ 150% DPI** | `1920 × 1080` | `1.5` | `1280 × 720` | `[300, 88, 680, 560]` | 零滚动，物理字形 `1.5×` 清晰无裁切 |
| **720p @ 150% 矮屏兜底** | `1280 × 720` | `1.5` | `853 × 480` | `[86, 44, 680, 408]` | `ModalHeader` 与吸底 `BuildFoot` 常驻不动；中部 `338 px` 启用 `3 px` 直角滚动条，滚轮与 `Tab` 自动滚入保证 100% 可点 |

---

## 5. 浏览器 WebGPU 启动遮罩（`#me-boot-overlay`）、诊断胶囊（`#me-hud`）与首帧过渡规范

### 5.1 网页宿主 DOM 层级与 Z-Index 契约

`index.html` 根节点固定挂载五枚同级元素，严禁改变 ID 或层级覆盖关系：

```html
<body>
  <textarea id="me-ime-proxy" autocomplete="off" autocapitalize="off" spellcheck="false" aria-hidden="true"></textarea>
  <canvas id="me-canvas" tabindex="0"></canvas>
  <div id="me-hud" aria-live="polite"></div>
  <div id="me-boot-overlay" role="status" aria-live="polite" data-boot-stage="preflight">...</div>
  <div id="me-error-overlay" role="alert" aria-live="assertive" hidden>...</div>
</body>
```

| DOM 节点 ID | `z-index` | 默认显隐与指针穿透 | 核心视觉与职责边界 |
| :--- | :---: | :--- | :--- |
| `#me-ime-proxy` | `1` | `opacity: 0; pointer-events: none; width: 1px; height: 1px;` | 跟随可编辑 `UiInputField` 光标定位，承载浏览器原生中文输入法候选窗与剪贴板手势。 |
| `#me-canvas` | `10` | `display: block; background: #000000;` | 绑定 `wgpu::Surface`（基础 UNORM + `view_formats: [*-srgb]`，`CompositeAlphaMode::Opaque`）。 |
| `#me-hud` | `20` | **默认 `display: none; pointer-events: none;`** | 仅在 URL 含 `?hud=1` 或运行期按 `F3` 时显示于右上安全角 `(right: 12px, top: 12px)`，**严禁默认显示遮挡左上状态文本或污染 `__MENGINE_CAPTURE_PNG__`**。 |
| `#me-boot-overlay` | `30` | 初始 `display: flex;`；`Ready` 或 `Failed` 当帧立即设 `display: none;` | 展示 7 个启动阶段的进度条、阶段说明与 `required_bytes` 下载字节进度。 |
| `#me-error-overlay` | `40` | 初始 `display: none;`；`Failed` 当帧设 `display: flex; visibility: visible;` | 承载 11 类标准 `WebErrorCode` 中文排障说明、结构化详情、复制回执 JSON 与重载恢复操作。 |

### 5.2 `#me-boot-overlay` 八阶段加载反馈与零残影首帧消隐

`#me-boot-overlay` 采用全视口 `#181818` 背景居中卡片（卡片宽 `min(420px, calc(100vw - 32px))`，背景 `#1F1F1F`，描边 `1px solid #38383E`，圆角 `8px`，内边距 `20px`）：

```text
+------------------------------------------------------------------+
|  [M]  Canvas2DMvpVerify                      MEngine WebGPU v2.0 |
|                                                                  |
|  正在预加载关键资产 (Preloading required assets)…           68%  | <- #me-boot-stage-label + #me-boot-pct
|  [███████████████████████████░░░░░░░░░░░]                        | <- #me-boot-bar (height: 3px, radius: 0, fill: #F0507A)
|  1.25 MiB / 1.84 MiB · BLAKE3 verifying · 8x fetch               | <- #me-boot-bytes-label (Mono 11px, #8B8B8B)
+------------------------------------------------------------------+
```

| `WebBootStage` | 进度条区间 | `#me-boot-stage-label` 标准双语文案 | `#me-boot-bytes-label` 副文案与触发时机 |
| :--- | :---: | :--- | :--- |
| `preflight` | `5%` | `正在检测浏览器 WebGPU 环境 · Checking WebGPU context…` | 内联经典脚本校验 `protocol !== 'file:'`、`isSecureContext` 与 `navigator.gpu` |
| `manifest_fetch` | `12%` | `正在读取构建清单 · Loading mengine-web-manifest.json…` | 拉取并校验 `schema_version === 1` 与 `required_bytes` |
| `wasm_init` | `25%` | `正在初始化 Wasm 运行时 · Initializing Wasm runtime…` | 下载实例化 `pkg/me_web_player_bg.wasm` 并执行自身 `BLAKE3` 校验 |
| `gpu_init` | `38%` | `正在连接硬件 WebGPU 设备 · Acquiring WebGPU device…` | `requestAdapter` -> `requestDevice` -> 配置 `-srgb` 视图表面 |
| `asset_preload` | `40% .. 85%` | `正在预加载关键资产 · Preloading required assets…` | 按 `loaded_required_bytes / required_bytes` 实时线性插值，显示 `X.XX / Y.YY MiB · BLAKE3 verified` |
| `scene_restore` | `92%` | `正在恢复启动场景与脚本 · Restoring startup scene…` | 预链接 ES Module 脚本、从 `MemoryMount` 解码 `.mscene.bin` 与 `.mcook` |
| `first_frame` | `98%` | `正在编译管线并提交首帧 · Submitting first frame…` | 压入 `OutOfMemory / Validation` `ErrorScope`，渲染提交 `frame 0` |
| `running` (`Ready`) | `100% -> 隐藏` | — | **通过首帧六重门禁发布 `status = "Ready"` 同帧同步执行 `bootOverlay.style.display = "none"`（禁止使用 CSS 异步渐隐过渡，杜绝首帧残留遮罩）** |

- **后台次级场景预取与 WebAudio 静默解锁**：进入 `Ready` 后，`required == false` 的次级场景资产在后台以 2 路低并发静默拉取并挂载至 `MemoryMount`，不弹出任何遮挡画面的加载条；若开启 `#me-hud`（`?hud=1` 或 `F3`），胶囊末尾显示 `Deferred: k/m` 及 `Audio: Mock 48kHz (Click/Key to unlock)`，首次用户点击或按键手势触发 `try_activate_web_audio()` 后更新为 `Audio: WebAudio 48kHz`。

---

## 6. 浏览器启动失败与设备丢失覆盖层（`#me-error-overlay` · 11 类 `WebErrorCode` 全映射）

### 6.1 `#me-error-overlay` 布局结构与自动化可观测契约

凡启动期任一环节阻断或运行期发生致命设备丢失，`publishLaunchReport` 在冻结更新 `window.__MENGINE_LAUNCH_REPORT__`（`status = "Failed"`）的同一同步调用栈内：
1. 立即隐藏 `#me-boot-overlay`（`display: none`），停止 `requestAnimationFrame` 主循环，取消指针捕获并重置 `#me-ime-proxy`；
2. 将 `#me-error-overlay` 设为 `display: flex; visibility: visible;`，写入属性 `data-error-code="<error_code>"` 与 `data-boot-stage="<boot_stage>"`（确保窄窗与标准窗下 `getBoundingClientRect()` 恒满足 `width >= 240 && height >= 80`，100% 匹配 `WGP-04` 断言）；
3. 自动将浏览器键盘焦点移至主恢复按钮 `#me-error-reload-btn`。

```text
+-[ #me-error-overlay > .me-error-card (max-width: 560px, border: 1px solid #F04D58, bg: #1F1F1F) ]-+
| [⊗ AssetIntegrityMismatch]                                                Stage: asset_preload    |
| 资产完整性校验未通过                                                                              | <- #me-error-title
| 下载字节数或 BLAKE3 摘要与构建清单不一致，可能由 CDN 缓存未同步或传输截断引起。请强制刷新重试。   | <- #me-error-guide
| +-[ #me-error-detail-box (bg: #181818, border: 1px solid #2B2B2B, Mono 11.5px) ]----------------+ |
| | failed_asset : assets/canvas-2d-mvp/scenes/Main.mscene.bin                                    | |
| | expected_hash: 9f4c2e8a1b7d03f6... (64-hex)                                                   | |
| | actual_hash  : 01b8a4c29e1170d4... (64-hex)                                                   | |
| +-----------------------------------------------------------------------------------------------+ |
|                                          [📋 复制诊断 JSON]  [↻ 强制刷新重试 (Reload)]            | <- #me-error-actions
+---------------------------------------------------------------------------------------------------+
```

### 6.2 标准 11 类 `WebErrorCode` 界面展示、回执必填字段与恢复动作全表

| # | `WebErrorCode` | `boot_stage` | `#me-error-title` 中文标题 | `#me-error-guide` 用户排障指引与 `#me-error-detail-box` 展示项 | `WebLaunchReport` 必填字段契约 | 主恢复按钮动作 |
| :-: | :--- | :--- | :--- | :--- | :--- | :--- |
| **1** | `FileProtocolUnsupported` | `preflight` | 不支持通过 `file://` 直接打开网页包 | 浏览器安全策略禁止在 `file://` 下加载 ES Module 与 WebGPU。请在导出目录启动静态 HTTP 服务后通过 `http://127.0.0.1:8080` 访问。<br/>详情框展示：`url` + 命令 `python -m http.server 8080 --bind 127.0.0.1` | `status: "Failed"`, `backend: "None"`, `error_detail.url` 以 `"file:"` 开头 | **`复制本地 HTTP 启动命令`**（主）+ `复制诊断 JSON` |
| **2** | `InsecureContext` | `preflight` | 页面未运行在安全上下文（HTTPS / Localhost） | 浏览器仅在 `https://`、`http://localhost` 或 `http://127.0.0.1` 下开放 `navigator.gpu`（当前局域网明文 HTTP 已被浏览器屏蔽）。<br/>详情框展示：当前 `error_detail.url` 与推荐替换地址 | `status: "Failed"`, `backend: "None"`, `error_detail.url` 非空 | **`跳转 127.0.0.1` / `重新加载`** + `复制诊断 JSON` |
| **3** | `WebGpuUnsupported` | `preflight` | 当前浏览器未启用或不支持 WebGPU | 本项目需要硬件 WebGPU 支持（不回退 WebGL2）。请使用 Chrome 113+、Edge 113+ 或 Safari 18+，并确认系统未禁用硬件加速。<br/>详情框展示：`navigator.userAgent` 摘要与 `chrome://gpu` 检查提示 | `status: "Failed"`, `backend: "None"`, `adapter_info: null` | **`重新加载页面`** + `复制诊断 JSON` |
| **4** | `NoWebGpuAdapter` | `gpu_init` | 未找到可用的 WebGPU 图形适配器 | 高性能与默认两次请求均未获得 GPU 适配器。请更新显卡驱动、开启浏览器硬件加速，或在 Linux 下开启 Vulkan 支持。<br/>详情框展示：`backend: "None"` 与驱动排查说明 | `status: "Failed"`, `backend: "None"`, `adapter_info: null` | **`重新加载页面`** + `复制诊断 JSON` |
| **5** | `DeviceRequestFailed` | `gpu_init` / `first_frame` | WebGPU 逻辑设备或渲染管线初始化失败 | GPU 适配器拒绝了设备创建、Wasm 实例化失败或首帧 `ErrorScope` 捕获到管线错误。<br/>详情框展示：`adapter_info.name`（若已获取）与 `error_detail.gpu_reason` | `status: "Failed"`, `error_detail.gpu_reason` 非空 | **`重新加载页面`** + `复制诊断 JSON` |
| **6** | `ManifestFetchFailed` | `manifest_fetch` | 工程构建清单加载失败 | 无法拉取或解析 `./mengine-web-manifest.json`（或 `schema_version` 不兼容）。请检查静态服务器部署路径与 MIME 配置。<br/>详情框展示：`error_detail.url`、`http_status` 与 `message` | `status: "Failed"`, `error_detail.url` 非空（有响应时含 `http_status`） | **`强制刷新重试`**（附 `?_t=<ts>` 绕过陈旧缓存）+ `复制诊断 JSON` |
| **7** | `AssetMissing` | `asset_preload` | 关键运行资产缺失或无法下载 | 启动必需资产返回 HTTP `404` / 非 `2xx`，或 `?scene=` 参数不在打包场景白名单中。<br/>详情框展示：`failed_asset`、`http_status` 与请求 `url` | `status: "Failed"`, `failed_asset`、`error_detail.asset_path`、`error_detail.url` 非空 | **`重新加载页面`** + `复制诊断 JSON` |
| **8** | `AssetIntegrityMismatch` | `asset_preload` | 资产完整性校验（BLAKE3）未通过 | 下载文件字节长度或 `BLAKE3` 哈希与清单不一致（或 `MECOOK2R` 容器头损坏）。请清除浏览器／CDN 缓存后重试。<br/>详情框展示：`failed_asset`、`expected_hash` 与 `actual_hash` | `status: "Failed"`, `failed_asset`、`expected_hash`、`actual_hash` 非空且不等 | **`强制刷新重试`** + `复制诊断 JSON` |
| **9** | `SceneLoadFailed` | `scene_restore` | 启动场景解析或预检失败 | 打包场景 `.mscene.bin` 反序列化失败、未知魔数或未通过场景恢复校验。请回到 MEngine Editor 重新执行 `me-cli build`。<br/>详情框展示：`startup_scene` 与底层解析错误 `message` | `status: "Failed"`, `startup_scene` 与 `message` 非空 | **`重新加载页面`** + `复制诊断 JSON` |
| **10** | `ScriptInitFailed` | `scene_restore` | 游戏脚本模块初始化异常 | 脚本 ES Module 预链接失败，或首帧生命周期回调抛出未捕获阻断异常。<br/>详情框展示：`error_detail.script_entry`、`message` 与最多 6 行等宽 `script_stack` | `status: "Failed"`, `error_detail.script_entry` 非空 | **`重新加载页面`** + `复制诊断 JSON` |
| **11** | `WebGpuDeviceLost` | `gpu_init` .. `running` | WebGPU 图形设备连接已断开 | 显卡驱动重置（TDR）、系统休眠恢复或显存耗尽导致 GPU 设备丢失，画面已安全停机。<br/>详情框展示：`error_detail.gpu_reason`、`lost_after_frame` 与最近 `gpu_errors` 摘要 | `status: "Failed"`, `error_detail.gpu_reason` 与 `lost_after_frame` 非空 | **`重新加载恢复 (Reload to Recover)`** + `复制诊断 JSON` |

### 6.3 运行期设备丢失与剪贴板回退细节

1. **区分正常卸载与异常丢失**：浏览器关闭或刷新触发 `DeviceLostReason::Destroyed` 时静默退出，不闪现 `#me-error-overlay`；其余一切运行期 `device.lost`、致命 `OutOfMemory` / `Internal`（或 `?strict_gpu=1` 下的 `Validation`）立即冻结最后成功帧计数 `lost_after_frame`，展示 `WebGpuDeviceLost` 覆盖层并聚焦 `#me-error-reload-btn`，用户按 `Enter` 或点击按钮即可重载页面重建完整 WebGPU 上下文。
2. **全上下文可复制保障**：点击 `#me-error-copy-btn` 时优先调用 `navigator.clipboard.writeText(json)`；在 `file://` 或 `InsecureContext`（`navigator.clipboard` 未定义）下自动回退至临时隐藏 `<textarea>` + `document.execCommand("copy")`，按钮文案切换为 `"✓ 已复制诊断 JSON"` `1.5 s`。

---

## 7. 网页常见视口尺寸、窄窗适配与键盘／键鼠／中文 IME 交互规范

### 7.1 网页常见窗口尺寸与窄窗响应式适配矩阵

| 视口场景 | CSS 视口尺寸 (`W_css × H_css`) | DPR / 模式 | `#me-canvas` 与 `CanvasScaler` 表现 | `#me-boot-overlay` / `#me-error-overlay` 适配规则 |
| :--- | :---: | :---: | :--- | :--- |
| **FHD / 2K / 4K 桌面全窗** | `1920×1080` .. `3840×2160` | 系统 `1.0 .. 2.0`（响应式） | 占满 `100vw × 100vh`；当原始物理边长 `> maxTextureDimension2D`（如 `8192`）时按统一比例因子 $s$ 等比钳制并更新有效 `dpr = D_eff` | 居中标准卡片（启动卡 `420 px`、故障卡 `560 px`），充裕留白 |
| **桌面标准锁定基准** | `1280 × 720` / `1024 × 768` | `?width=W&height=H&dpr=1` | `position: fixed; left: 0; top: 0;` 精确像素对齐（零 Flexbox `0.5 px` 亚像素偏移），与桌面 `me-player` 逐像素对齐 | 居中标准卡片；`Ready` 时覆盖层 `display: none` 零像素干扰 |
| **小窗内嵌 `<iframe>` / 平板** | `800 × 600` / `768 × 1024` | 系统 DPR（响应式） | `ScaleWithScreenSize` 按对数权重自动缩放 UI 字号与锚点边距，点击命中通过 $(W_{\text{phys}}/W_{\text{css}})$ 精确换算 | 卡片宽 `min(520px, calc(100vw - 32px))`，单屏完整显示 |
| **移动端横屏窄高窗** | **`640 × 360`** | `2.0 .. 3.0` | `touch-action: none` 阻断浏览器双指缩放与边缘滑动手势；`UiCanvas` 横向自适应铺满 | 触发 `@media (max-height: 420px)` 紧凑态：卡片上下内边距缩至 `10 px`，`#me-error-detail-box` 限高 `max-height: 96px` 内部滚动，底部按钮行常驻可见 |
| **移动端竖屏窄宽窗** | **`360 × 640`** | `2.0 .. 3.0` | 竖屏全幅渲染，锚定四角与底部中心的 HUD 控件保持在安全区内 | 触发 `@media (max-width: 520px)` 窄宽态：卡片宽 `calc(100vw - 24px)`（`= 336 px >= 240 px`），操作按钮自动流式换行占满等宽，零横向滚动条 |
| **后台标签页／折叠零尺寸** | **`0 × 0`**（如折叠容器） | 任意 | **严禁以 `0` 调用 `surface.configure`**；推入 `CanvasEvent::Resize(0, 0)` 安全取消按住态并跳过当帧交换链渲染，尺寸恢复 `> 0` 后自动重配恢复 | 覆盖层随容器隐藏，恢复尺寸后无布局塌陷 |

### 7.2 网页端键盘、指针、滚轮与中文 IME 交互仲裁表

| 输入通道 | 网页宿主与 Wasm 桥接交互规范 |
| :--- | :--- |
| **覆盖层键盘可达性** | 当 `#me-error-overlay` 显示时，自动聚焦 `#me-error-reload-btn`；`Tab / Shift+Tab` 在恢复按钮与 `#me-error-copy-btn` 间焦点环切换（描 `1.5 px solid #F0507A` `outline`），`Enter / Space` 直接触发按钮动作。 |
| **指针捕获与取消防误触** | `#me-canvas` 在 `pointerdown` 调用 `setPointerCapture(e.pointerId)` 保序追踪拖拽；右键 `contextmenu` 执行 `preventDefault()`；系统手势打断触发 `pointercancel` 时推入 `PointerAction::Cancel` 还原按钮常态，严禁伪造 `Release` 误计 `ui_click_count`。 |
| **滚轮符号取反与防滚屏** | `#me-canvas` 以 `{ passive: false }` 监听 `wheel` 并 `preventDefault()`；对浏览器 `(deltaX, deltaY)` **先取反**再按 `deltaMode (0/1/2)` 映射至引擎滚轮事件，保证向下拨动滚轮时 `UiScrollRect` 方向与桌面 100% 一致。 |
| **游戏按键与浏览器热键仲裁** | **强制放行（不调 `preventDefault`）**：`F5`、`F11`、`F12`、`Ctrl/Cmd + R`、`Ctrl/Cmd + Shift + R`、`Ctrl + Shift + I/J/C`、`Cmd + Option + I/J/C`，以及 `#me-ime-proxy` 聚焦时的 `Ctrl/Cmd + C/V/X`。**画布聚焦强制拦截**：`Space`、`Arrow*`、`Tab`、`Backspace`、`Alt + ArrowLeft/Right`（防页面滚动、焦点跳出画布或浏览器历史后退）；`F3`（非组字态）切换 `#me-hud` 显隐。 |
| **`#me-ime-proxy` 中文输入法** | 聚焦可编辑 `UiInputField`（非密码／非纯数字框）时，将 `#me-ime-proxy` 移至光标候选框 CSS 坐标 `(x / D_eff, y / D_eff)` 并 `focus({ preventScroll: true })`；`isComposing` 或 `keyCode === 229` 期间屏蔽物理按键派发；通过递增 `imeSessionGen` 校验 `(compEntity, compGen)`，切焦或失焦后的迟到候选词直接丢弃，杜绝跨框串词。 |
| **失焦清理与帧步长钳制** | 窗口 `blur` 或标签页 `visibilitychange (hidden)` 时立即推入 `CanvasEvent::FocusLost` 清空按住键鼠状态，切回前台首帧时间步长钳制 `dt <= 0.1 s` 防止物理与动画穿模跳变。 |

---

## 8. 全链路实现后走查清单（映射正式规格回执、像素真值与错误码）

### 8.1 浏览器实机 GPU 启动、首帧、输入缩放、缺资源与设备丢失走查矩阵（`WGP-01 ~ WGP-05` + `WGP-UI-06/07`）

下游实现完成后，后台自动化脚本 `python scripts/verify-webgpu-player-build.py` 与界面走查按以下矩阵逐项核验（`WGP-01 ~ WGP-03` 严禁软件光栅化适配器充当通过）：

| 走查编号 | 走查场景 | 执行步骤与 URL / 故障注入操作 | 预期可见界面结果 | `window.__MENGINE_LAUNCH_REPORT__` 与像素真值硬判据 | 对应错误码 / 退出码 |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **`WGP-01`** | **真实硬件 GPU 启动、遮罩消隐与 `Ready` 回执** | 执行 `me-cli build <fixture> --target web-wasm --out <web_dist>`；通过本地 `127.0.0.1` 静态服务打开 `index.html?width=1280&height=720&dpr=1&strict_gpu=1`。 | 启动期显示 `#me-boot-overlay` 进度条；首帧呈现后 `#me-boot-overlay`、`#me-error-overlay` 与 `#me-hud` 全部 `display: none`，画布清晰呈现 `canvas-2d-mvp` 首帧。 | `status === "Ready"`、`backend === "BrowserWebGpu"`、`render_format` 以 `"-srgb"` 结尾、`adapter_info.is_fallback_adapter === false`（且描述不含 `SwiftShader / llvmpipe / WARP / Basic Render Driver`）、`target_size == [1280, 720]`、`dpr === 1`、`rendered_frames >= 1`、`gpu_errors.length === 0`。 | `error_code: null`<br/>CLI Exit `0` |
| **`WGP-02`** | **`1280×720` 与 `1024×768` 双分辨率首帧跨端像素等价** | 分别打开 `?frames=0&width=1280&height=720&dpr=1` 与 `?frames=0&width=1024&height=768&dpr=1`，调用 `__MENGINE_CAPTURE_PNG__()` 与桌面 `me-player --frames 0 --headless-capture` 比对。 | 两档分辨率下棋盘背景、蓝色英雄、木箱、前景盾徽、左上状态文本 `"Clicks: 0 \| Crate Order: 1 (Behind)"` 与底部按钮均无 Gamma 发暗、无洋红缺图块、无亚像素裁切。 | `fixed_steps === 0`、`ui_click_count === 0`；重叠采样点 `1280×720 (625, 367)` / `1024×768 (496, 391)` 为青蓝色 `RGB(6, 182, 212) ± 2`；全图 `Alpha == 255`、洋红缺图像素 `== 0`、跨端 `MAE_RGB <= 0.50`、`|Δc| <= 2` 像素占比 `>= 99.5%`、`MaxChannelDiff <= 8`。 | `error_code: null` |
| **`WGP-03`** | **Canvas 真实指针点击换层与 `1280×720 -> 1024×768` 动态尺寸变化** | ① `1280×720` 真实点击 `(640, 666)` 推进 1 帧；② `1024×768` 点击 `(512, 717)` 推进 1 帧；③ 响应式 `?frames=0&dpr=1` 下 `1280×720` 点击 1 次后将视口缩放为 `1024×768`，推进 1 帧后再点击 `(512, 717)` 推进 1 帧。 | ①② 点击底部按钮后木箱立即翻至英雄前方，左上文本更新为 `"Clicks: 1 \| Crate Order: 10 (Front)"`，右上与世界前景盾徽零抖动；③ 视口缩窄增高后 UI 按比例重排无黑边撕裂，二次点击后木箱退回英雄后方且文本变为 `"Clicks: 2 ..."`。 | ①② `ui_click_count === 1`，重叠点翻转为琥珀色 `RGB(245, 158, 11) ± 2`，左上文本 ROI 变化像素数 `>= 40`（`720p`）/ `>= 35`（`768p`），徽章 ROI `MaxChannelDiff == 0`，与桌面点击帧 `MAE_RGB <= 0.50`；③ 缩放后 `target_size == [1024, 768]`，二次点击后 `ui_click_count === 2` 且 `(496, 391)` 恢复 `RGB(6, 182, 212) ± 2`。 | `error_code: null` |
| **`WGP-04a`** | **关键场景／烘焙纹理解包缺失反馈** | 复制 `<web_dist>` 分别删除 `assets/canvas-2d-mvp/scenes/Main.mscene.bin`（`04a1`）与首个 `Library/Cache/**/*.mcook`（`04a2`），在浏览器打开。 | `<= 10 s` 内隐藏 `#me-boot-overlay` 并弹出红框 `#me-error-overlay`（显示 `"关键运行资产缺失或无法下载"`、缺失相对路径、HTTP `404` 及复制／重载按钮）。 | `status === "Failed"`、`boot_stage === "asset_preload"`、`failed_asset` 非空且精确匹配被删路径、`error_detail.http_status === 404`；`#me-error-overlay` 可见且尺寸 `>= 240×80`，未捕获 JS 异常 `== 0`。 | `AssetMissing` |
| **`WGP-04b`** | **资产字节篡改与 `BLAKE3` 校验阻断** | 对副本中 `Main.mscene.bin` 首字节执行 `^= 0xFF` 破坏摘要后通过静态服务打开。 | 隐藏 `#me-boot-overlay` 并弹出 `#me-error-overlay`，显示 `"资产完整性校验（BLAKE3）未通过"`、期望哈希与实际哈希对比及 `"强制刷新重试"` 按钮。 | `status === "Failed"`、`boot_stage === "asset_preload"`、`failed_asset === "assets/canvas-2d-mvp/scenes/Main.mscene.bin"`、`error_detail.expected_hash !== error_detail.actual_hash`（均为 64 位十六进制）。 | `AssetIntegrityMismatch` |
| **`WGP-04c`** | **无 WebGPU 环境明确诊断（禁回退 WebGL2）** | 以 `--disable-features=WebGPU --disable-gpu` 启动浏览器访问构建产物。 | 绝不尝试创建 WebGL2 上下文；立即隐藏启动遮罩并显示 `#me-error-overlay`（`"当前浏览器未启用或不支持 WebGPU"` 与受支持浏览器版本指引）。 | `status === "Failed"`、`boot_stage === "preflight"`、`backend === "None"`、`adapter_info === null`、`#me-error-overlay` 可见且未捕获异常 `== 0`。 | `WebGpuUnsupported` |
| **`WGP-05`** | **Windows 独立 Player 构建零回归** | 执行 `me-cli build <fixture> --target windows --out <win_dist>`，运行导出目录 `me-player.exe` 抓取双分辨率首帧与点击帧。 | 导出目录含 `me-player.exe`、`meproject.ron`、`build-manifest.ron` 与 `Main.mscene.bin`，四张离屏抓图与源工程完全一致。 | 对比源工程抓帧 `MAE_RGB === 0.0` 且 `MaxChannelDiff === 0`（100% 比特级一致）。 | CLI Exit `0` |
| **`WGP-UI-06`** | **`file://` 拦截、运行期设备丢失（`WebGpuDeviceLost`）与窄窗 `360×640` 恢复** | ① 直接以 `file:///.../index.html` 打开页面；② 正常 `Ready` 运行期销毁模拟／触发 `device.lost`（非卸载原因），并在 `360×640` 与 `640×360` 窄视口下检查覆盖层及按键恢复。 | ① 模块脚本加载前即弹出 `FileProtocolUnsupported` 覆盖层并可一键复制本地 HTTP 命令；② 运行期设备丢失立即停帧升起 `WebGpuDeviceLost` 覆盖层，窄窗下卡片与双按钮无横向溢出，按 `Enter` 或点击 `"重新加载恢复"` 成功重载回到 `Ready`。 | ① `status === "Failed"`、`error_detail.url` 以 `"file:"` 开头；② `status === "Failed"`、`error_code === "WebGpuDeviceLost"`、`error_detail.lost_after_frame >= 1`，点击复制按钮可写出完整格式化 JSON，重载后新会话恢复 `status === "Ready"`。 | `FileProtocolUnsupported`<br/>`WebGpuDeviceLost` |
| **`WGP-UI-07`** | **中文 IME（`#me-ime-proxy`）、`F3` `#me-hud` 显隐与热键放行** | 在含 `UiInputField` 与 `UiScrollRect` 的 Canvas 2D 场景中测试中文拼音组字上屏、组字中途切焦、滚轮滚动、按 `F3` 切换 `#me-hud` 及按 `F12 / F5`。 | 中文候选窗跟随输入框位置且上屏准确，切焦不串词；滚轮方向与桌面一致且网页不滚动；`F3` 正常开关 `#me-hud`（常态隐藏不挡画面），首次点击后音频由 `Mock 48kHz` 切为 `WebAudio`；`F5 / F12` 正常由浏览器响应。 | 组字期间物理快捷键不误触发；失焦切回首帧无物理跳变；`?hud=0` 默认态 `#me-hud` `getComputedStyle.display === "none"`。 | `error_code: null` |

### 8.2 Editor 构建面板与 CLI 前置诊断走查清单（`WBU-01 ~ WBU-10`）

| 走查编号 | 核验焦点 | 通过判据与关联诊断码 |
| :--- | :--- | :--- |
| **`WBU-01`** | 架构与行数门禁 | `python scripts/check-arch.py` 退出码 `0` 且零新增告警，`build_settings_{state,modal,actions}.rs` 单文件均 `<= 320` 行，`Cargo.lock` 零新增第三方依赖。 |
| **`WBU-02`** | 目标名修正与真 CLI 调用 | `BuildTarget::WebWasm.cli_name() == "web-wasm"`、`WindowsX64.cli_name() == "windows"`；旧桩 `export_build_manifest` 与 `export.rs` WebGL2 桩壳已移除。 |
| **`WBU-03`** | 有序场景清单与零场景阻断 | 准确渲染 `0 ★` 启动项、`1..K-1` 次级项与 `—` 禁用项，支持勾选、重排、去重与 `Ctrl+Z / Ctrl+Y`；`K == 0` 时展示 `NoEnabledStartupScene`（Exit `3`）并禁用 `RunBuildBtn`；旧工程 `scenes == None` 打开零写盘。 |
| **`WBU-04`** | 输出路径安全校验与省略 | 默认路径为 `<project_parent>/Builds/<project_name>-web`（失焦中间省略保留末尾目录名）；填入 `<project>` 内部路径立即红框阻断 `UnsafeOutDirInsideProject`（Exit `2`）；外部非空目录显示 `.me-web-staging-*` 提示。 |
| **`WBU-05`** | 19 项 CLI 诊断码与资产定位 | `D01 ~ D19`（Exit `2 / 3 / 4 / 5`）全部准确展示 `[<code>]`、原因与标准 `hint:`；Exit `4` 支持 `[Copy Command]` 与 `[Re-check Toolchain]`；Exit `3` 支持 `[Locate in Project]` 精准选中 `Project` 面板故障资产。 |
| **`WBU-06`** | 4 阶段细轨进度与自绘纪律 | 实时推进 `1/4 Preflight -> 2/4 Cook RGBA8 -> 3/4 Cargo Wasm -> 4/4 Bind & Publish`；全部 `<= 4.0 px` 轨道／分割线／滚动条满足 `corner_radius == 0.0`，按钮子装饰节点全部含 `"::"`。 |
| **`WBU-07`** | 确定性取消与旧包保护 | 构建中途点 `CancelBuildBtn` 或按 `Escape`，立即通过 `JobObject` 终止 `me-cli / cargo` 进程树释放 `target/wasm-player/.cargo-lock`，清除 `.me-web-staging-*`，保留既有 `<out>` 产物与面板草稿完好。 |
| **`WBU-08`** | `Play` 门控与禁 `file://` 预览 | `Play` 模式下禁用构建并提供 `[Stop Play Mode]`；构建成功后保持模态窗打开，提供 `Reveal in Explorer`、`Copy Local HTTP Serve Command` 与 `Serve & Open (127.0.0.1)`，绝不触发 `file://` 直开。 |
| **`WBU-09`** | 模态焦点环与四级 `Escape` | `Ctrl+Shift+B`、`Tab / Shift+Tab` 焦点隔离环、方向键切平台与操作场景列表正常；`BuildOutDirInput` 中文 IME 组字时按 `Escape` 仅清 `preedit` 不关窗。 |
| **`WBU-10`** | `880 × 640` 窄窗与 `150% DPI` | 在 `1600×900`、`1280×720`、`1024×720`、`880×640` 及 `150% DPI`（含 `720p @ 150%` 内部滚动兜底）下展开 `BuildDiagCard`，所有动作钮与底栏按钮 100% 位于可点击矩形内且零重叠裁切。 |
