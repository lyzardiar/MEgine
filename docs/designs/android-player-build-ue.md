# Android 原生 APK 构建选项、前置诊断与设备端启动错误界面规范（`AndroidApk` UE）

- **文档路径**：`docs/designs/android-player-build-ue.md`
- **关联任务**：`task_58c4ba8f`（前置界面 UE 设计与实现后走查基准）
- **权威系统规格**：[android-player-build.md](android-player-build.md)（提交 `f303d5a`，`task_81f3ba52`）
- **跨端对齐规格**：[webgpu-player-build-ue.md](webgpu-player-build-ue.md) · [webgpu-player-build.md](webgpu-player-build.md) · [project-scene-list.md](project-scene-list.md) · `scripts/check-arch.py`
- **对齐源码基线**：[modal_windows.rs](../../crates/me-editor/src/modal_windows.rs) · [theme_ext.rs](../../crates/me-editor/src/theme_ext.rs) · [menus.rs](../../crates/me-editor/src/menus.rs) · [keyboard.rs](../../crates/me-editor/src/keyboard.rs) · [tool_actions.rs](../../crates/me-editor/src/tool_actions.rs) · `crates/me-cli/src/` · `crates/me-project/src/`
- **写作准则**：ASD-STE100（主动语态、单一职责短句、术语一致、零歧义）

---

## 0. 跨子系统规范对齐与核心交互红线

### 0.1 权威规格七项硬契约映射

本规范严格以 `f303d5a` 的 [android-player-build.md](android-player-build.md) 为输入，统一编辑器 `Build Settings` 模态窗、`me-cli` 构建流水线与 Android 设备端 `me-android-player` 的全部界面状态、字段与恢复路径：

1. **工程清单与可选平台配置零写盘铁律**：复用 `meproject.ron` 有序场景清单；可选配置文件固定为 `ProjectSettings/AndroidSettings.ron`（`schema_version: 1`）。当源工程不存在 `AndroidSettings.ron` 时，打开 `Build Settings`、预览参数或执行构建**严禁向源工程目录写入任何字节**；仅在用户展开高级设置并显式点击保存按钮时通过 `atomic_ron` 落盘。
2. **标准 CLI 命令映射**：编辑器后台调用固定生成 `me-cli build <project> --target android-apk --out <dir> [--release | --debug] [--abi <list>] [--package-id <id>]`；同步将 `crates/me-editor/src/theme_ext.rs` 中 `BuildTarget::AndroidApk.cli_name()` 修正为规范名 **`"android-apk"`**（CLI 解析器同时大小写不敏感兼容 `"android"`、`"apk"`、`"android-arm64"`）。
3. **三级包名（Application ID）优先级透明可视**：界面实时按 **① 构建面板单次覆盖框（`--package-id`） > ② `AndroidSettings.ron` 非空 `package_id` > ③ `meproject.ron` `name` 派生的 `com.mengine.<slug>`** 展示最终生效包名、生效来源及输出文件名 `<app_slug>-debug.apk`。
4. **三级缓存隔离与干净 `<out>` 发布**：构建过程缓存严格隔离于 `<project>/Library/AndroidCache`、`<project>/Library/AndroidGradle` 与 `<engine_root>/target/android-player`；最终外部目录 `<out>` 经同卷 `.me-android-staging-<pid>-<nonce>` 核验 `16 KB` 页对齐与 **V1+V2 双调试签名**后，仅原子发布 `<app_slug>-debug.apk` 与 `mengine-android-manifest.json`。
5. **前置校验与设备端启动错误全闭环映射**：主机侧 **21 类预检／构建诊断码**（退出码 `2 / 3 / 4 / 5`）全部映射至编辑器 `BuildDiagCard` 与一键恢复动作；设备端 **10 类 `AndroidErrorCode`**（Logcat `MENGINE_LAUNCH_REPORT`）全部映射至 `me-android-player/src/diag_screen.rs` 自绘诊断页或纯 SDK `MEngineActivity.showFatalErrorDialog` 原生弹窗，全程**零 `SIGABRT` Native Tombstone**。
6. **无连接设备诚信交互边界**：离线构建 APK 不依赖物理手机或运行中的 `adb` 守护进程；构建成功卡片仅在后台探测到状态精确为 `device` 且 ABI 匹配的已授权设备时开放一键安装启动按钮，无设备时如实置灰提示离线产物就绪。
7. **自绘 UI 细线与单文件行数预算**：所有宽或高 `<= 4.0 px` 的进度轨、分割线与滚动条显式设置 `corner_radius: 0.0`；按钮与卡片内部装饰子节点命名必须包含 `"::"`；全部新增模块单文件严格控制在 **`<= 280` 行**（总门禁 `<= 600` 行）。

### 0.2 Editor `me-ui` 与 Android 设备端诊断页共享视觉令牌

编辑器模态窗与 Android 设备端 `diag_screen.rs` 共用同一套深色高对比视觉令牌（与 [webgpu-player-build-ue.md](webgpu-player-build-ue.md) §0.2 完全同构）：

| 语义角色 | Editor `pk::*` 令牌 | sRGB Hex | Android 构建面板与设备端使用场景 |
| :--- | :--- | :---: | :--- |
| **顶栏与全屏遮罩底色** | `pk::TITLE` | `#181818` | `ModalHeader` 底色、Android 设备端 `diag_screen` 全屏安全区外底色 |
| **面板与诊断卡主体** | `pk::SIDE` | `#1F1F1F` | `ModalDialog` 主体、Android 设备端中央故障卡片底色 |
| **输入与代码框底色** | `pk::INPUT` | `#2A2A2A` | 平台卡片、ABI／包名输入框、`hint:` 命令框、设备端故障详情框 |
| **分割细线与底轨** | `pk::LINE` | `#2B2B2B` | `1 px` 顶底分割线、5 阶段未到达进度条底轨 |
| **主强调与焦点环** | `pk::PINK` | `#F0507A` | `RunBuildBtn`、激活平台卡片描边、`1.5 px` 键盘焦点环 |
| **Android 平台语义绿** | `pk::IC_PHYSICS` / `pk::OK` | `#4FC1A6` / `#2FBF71` | Android 工具链就绪徽章、`16 KB + V1/V2 Signed` 校验胶囊、构建成功卡描边 |
| **信息／探测语义蓝** | `pk::INFO` | `#5AA9FF` | 后台工具链异步探测中徽标、包名覆盖来源提示 |
| **警告／门控语义琥珀** | `pk::WARN` | `#F5A524` | `Play` 模式禁用门控、非空外部输出目录提示、取消停驻态、无 ADB 设备提示 |
| **错误阻断语义红** | `pk::ERR` | `#F04D58` | 非法包名／内部输出目录红框、`BuildDiagCard`、`CancelBuildBtn`、设备端 `AndroidErrorCode` 徽章 |
| **三级文本色阶** | `pk::HI` / `pk::TEXT` / `pk::MUTED` | `#E7E7E7` / `#CCCCCC` / `#8B8B8B` | 标题高亮、正文排障说明、路径与 SHA-256／BLAKE3 摘要 |

---

## 1. 构建入口复用与 `<= 280` 行模块切分边界

### 1.1 复用现有项目构建入口（零新增独立工具窗）

Android 构建完整复用编辑器现有 `File > Build Settings...` 模态窗口（与 `Windows x64`、`WebGPU (wasm32)` 同窗切换）：

1. **菜单与全局热键入口**：保持 `Menu_File -> OpenBuildSettingsBtn`、`Menu_Window -> OpenBuildSettingsBtn` 及全局快捷键 `Ctrl+Shift+B`（非 `game_captured()` 时全局直达 `ActiveModal::BuildSettings`）。
2. **模态尺寸与三段式骨架复用**：沿用 `ModalDialog` 基准尺寸 **`680 × 560 px`**（随窗口自适应钳制 `mw = 680.min((win_w - 48).max(360))`，`mh = 560.min((win_h - 72).max(320))`），共享顶栏 `ModalHeader`（右上关闭钮 `CloseModalBtn`）、中部可滚动视口 `BuildBodyViewport`（共享 `BuildScenesBox` 与 `BuildPlatRow`）及常驻吸底操作栏 `BuildFoot`（关闭钮独立命名为 `BuildCloseBtn`，主构建钮 `RunBuildBtn` / `CancelBuildBtn`）。
3. **切换平台零阻塞异步探针**：当用户点击 `BuildTarget_Android`（或打开已停留在 `AndroidApk` 的 `Build Settings`）时，UI 首帧立即渲染缓存态并在后台工作线程（`CREATE_NO_WINDOW`）单次并发探测 `rustc`、Rust Android Target、JDK、Android SDK／Build-Tools／Platform-Tools、NDK `source.properties`、Gradle 版本及可选在线 `adb devices -l`（主线程零卡顿）。

### 1.2 模块切分与行数预算（严守 `scripts/check-arch.py`）

在复用 `build_settings_{state,modal,actions}.rs` 公共构建骨架的基础上，Android 专属编辑器界面与设备端诊断页拆分为以下紧凑模块（单文件均 **`<= 280` 行**）：

| 模块路径 | 行数上限 | 核心职责边界 |
| :--- | :---: | :--- |
| `crates/me-editor/src/build_android_ui.rs` | **`<= 260` 行** | 构建 `BuildTarget == AndroidApk` 时的专属区块：`BuildAndroidEnvBar`（7 项工具链状态胶囊）、`BuildAndroidOptionsBox`（ABI 多选、三级包名输入与实时校验、`AndroidSettings.ron` 折叠抽屉）、`BuildAndroidScopeStrip` 及 Android 版 `BuildSucceededCard`。 |
| `crates/me-editor/src/build_android_actions.rs` | **`<= 260` 行** | 执行后台无窗口工具链探测与 `adb` 在线设备枚举、包名正则与 Java 保留字实时校验、`me-cli build --target android-apk` 5 阶段进度解析、`JobObject` 进程树取消与 `.me-android-staging-*` 清理、显式保存 `AndroidSettings.ron` 及复制／执行 ADB 命令。 |
| `crates/me-android-player/src/diag_screen.rs` | **`<= 160` 行** | 在 Android 设备端 WGPU 表面可用时渲染避让 `SafeAreaInsets` 的结构化故障诊断卡片（覆盖启动资产／清单／场景／脚本错误与 Panic 兜底），在 GPU 表面不可用时委托 `MEngineActivity.showFatalErrorDialog` 原生弹窗。 |

---

## 2. Android 构建目标、ABI、包名与输出设置设计

### 2.1 `BuildSettingsPane`（`AndroidApk` 激活态）整体布局与节点 ID

```text
┌─ ModalHeader: [📦] Build Settings                                         [✕] ─┐
├─ BuildBodyViewport ────────────────────────────────────────────────────────────┤
│ SCENES IN BUILD (meproject.ron · Index 0 = Startup Scene)      [+ Add Open]    │
│ ┌─ BuildScenesBox ───────────────────────────────────────────────────────────┐ │
│ │ [✓] 🔥 assets/canvas-2d-mvp/scenes/Main.mscene.ron                    0 ★ │ │
│ └────────────────────────────────────────────────────────────────────────────┘ │
│ PLATFORM TARGET                                                                │
│ [ 🖥 Windows x64      ]  [ 🌐 WebGPU (wasm32) ]  [ 🎯 Android (APK / Vulkan) ] │
│ [ Standalone · Ready  ]  [ ● Ready · 1.100.1  ]  [ ● Ready · NDK r27c·API 35 ] │
│                                                                                │
│ ┌─ BuildAndroidEnvBar (height: 24 px) ───────────────────────────────────────┐ │
│ │ ● rustc 1.100.1  ● arm64  ● JDK 17  ● SDK 35  ● NDK r27c  ● Gradle 8.10.2 [↻]│ │
│ └────────────────────────────────────────────────────────────────────────────┘ │
│ ┌─ BuildAndroidOptionsBox ───────────────────────────────────────────────────┐ │
│ │ Target ABIs   [✓] arm64-v8a (Device)   [ ] x86_64 (AVD)    [16 KB Aligned] │ │
│ │ Package ID    [ (Auto) com.mengine.canvas_2d_mvp                ] [Reset]  │ │
│ │   Effective: com.mengine.canvas_2d_mvp (Auto slug) → canvas-2d-mvp-debug.apk│ │
│ │ ▸ Android Player Settings · Landscape · v0.1.0 (1) · Back: MoveToBack      │ │
│ └────────────────────────────────────────────────────────────────────────────┘ │
│ Output Folder   [ D:\Builds\…\Canvas2DMvp-android       ] [Browse…] [📂]       │
│   ✓ External output path ready (atomic publish via .me-android-staging-*)      │
│ [ ] Development Build (--release · debuggable=false · V1+V2 Debug Signed) [CLI]│
│ ┌─ BuildStatusSlot (BuildDiagCard | BuildProgressPanel | BuildSucceededCard) ┐ │
│ │ ✓ Android APK Ready · canvas-2d-mvp-debug.apk (8.42 MiB)  [16KB] [V1+V2]   │ │
│ │ [Reveal APK]  [Copy ADB Install & Run]  [Manifest]  [Install & Run (ADB)]  │ │
│ └────────────────────────────────────────────────────────────────────────────┘ │
├─ BuildFoot ────────────────────────────────────────────────────────────────────┤
│                                                  [Close]   [  Build APK  ]     │
└────────────────────────────────────────────────────────────────────────────────┘
```

### 2.2 Android 专属控件节点 ID 与行为明细表

| 所属区域 | 固定控件 ID | 控件类型 | 默认值与交互契约 |
| :--- | :--- | :--- | :--- |
| **平台目标卡** | `BuildTarget_Android` | 单选卡片 (`Button`) | 标题 `"Android (APK / Vulkan)"`。副标题随探测态切换：就绪 `"● Ready · NDK r27c · API 35"`（`pk::OK`）、探测中 `"◌ Checking SDK / NDK…"`（`pk::INFO`）、缺失或版本不符 `"▲ Toolchain Setup Needed"`（`pk::WARN`，底部自动挂载对应 Exit `4` 诊断卡）。 |
| **工具链状态条** | `BuildAndroidEnvBar`<br/>`BuildAndroidProbe_0..5`<br/>`BuildRecheckToolchainBtn` | 胶囊状态行 + `[↻ Re-check]` | 单行展示 6 枚锁定探针胶囊：`rustc 1.100.1`、所选 Rust Target（`arm64` / `arm64+x86_64`）、`JDK 17..21`、`SDK 35 + BT 35.0.0 + adb`、`NDK 27.2.12479018`、`Gradle 8.10.2`。绿点为通过，红叉为阻断；悬停任意胶囊在底部状态提示回显探测到的精确磁盘路径或缺失环境变量名。 |
| **目标 ABI 选择** | `BuildAbi_Arm64`<br/>`BuildAbi_X86_64`<br/>`BuildPageAlignBadge` | 2 × 复选框 + 只读胶囊 | • 默认勾选 `arm64-v8a`（真机必选基线），不勾选 `x86_64`（桌面模拟器可选）。<br/>• **防空保护**：当仅剩 1 项勾选时再次点击该项，保持勾选并在提示行闪烁 `"At least one 64-bit Android ABI must remain enabled"`，从源头杜绝空 ABI。<br/>• 勾选 `x86_64` 时自动增量检查 `x86_64-linux-android` Rust Target 是否已安装；生成的 `--abi` 参数固定按 `[arm64-v8a, x86_64]` 规范序拼接。右侧常驻只读徽章 `16 KB Page (0x4000)`。 |
| **包名覆盖与预览** | `BuildAndroidPkgInput`<br/>`BuildAndroidResetPkgBtn`<br/>`BuildAndroidIdentityHint` | `TextInput` + `TextBtn` + 等宽预览行 | • 输入框对应单次构建参数 `--package-id <id>`，**默认留空**（占位符动态显示二级／三级回退包名，如 `"Auto: com.mengine.canvas_2d_mvp"`）。<br/>• 留空时不传 `--package-id`；非空时仅覆盖本次构建 APK 包名，**绝不改写磁盘 `AndroidSettings.ron` 或 `meproject.ron`**；点击 `[Reset]` 清空覆盖框恢复回退包名。<br/>• 下方 `BuildAndroidIdentityHint` 实时显示：`Effective: <resolved_pkg> (<source>) → <app_slug>-debug.apk`（明确展示即便 `--package-id` 覆盖了包名，APK 文件名主干仍由工程 `<app_slug>` 决定）。 |
| **可选平台设置抽屉** | `BuildAndroidSettingsFold`<br/>`BuildAndroidOrientPick`<br/>`BuildAndroidBackPick`<br/>`BuildAndroidVerNameInput`<br/>`BuildAndroidVerCodeInput`<br/>`BuildSaveAndroidSettingsBtn` | 默认折叠面板 | • **默认折叠**，标题行摘要展示当前生效的 `screen_orientation`（默认 `Landscape`）、`version_name`（默认 `"0.1.0"`）、`version_code`（默认 `1`）、`back_behavior`（默认 `MoveTaskToBack`）及配置来源徽标（`[In-Memory Default]` 或 `[AndroidSettings.ron]`）。<br/>• **零隐式写盘**：仅当用户展开抽屉修改字段并显式点击 `[Save to AndroidSettings.ron]` 时，才通过 `atomic_ron` 创建或更新 `ProjectSettings/AndroidSettings.ron`；未点击保存时关闭窗口或执行构建绝不触碰源工程目录。 |
| **输出目录与配置** | `BuildOutDirInput`<br/>`BuildOutBrowseBtn`<br/>`BuildRevealOutBtn`<br/>`BuildResetDefaultOutBtn`<br/>`BuildDevToggle`<br/>`BuildCopyCliCmdBtn` | 复用公共输出与配置行 | • 首次切至 `AndroidApk` 时默认填充外部兄弟目录 **`<project_parent>/Builds/<project_name>-android`**（盘符根回退 `<home>/MEngineBuilds/<project_name>-android`），失焦调用 `middle_elide_path` 中间省略保留末尾目录名。<br/>• `BuildDevToggle` 未勾选映射 `--release`（`debuggable=false`），勾选映射 `--debug`（`debuggable=true`），右侧徽标固定注明 `V1+V2 Debug Signed`。`[Copy CLI]` 复制带完整引号转义的 `me-cli build` 命令。 |
| **吸底主按钮** | `RunBuildBtn`<br/>`CancelBuildBtn`<br/>`BuildCloseBtn` | 主操作按钮栏 | `AndroidApk` 激活且就绪时，`RunBuildBtn` 文案显示 **`"Build APK"`**；前置校验未通过或处于 `Play` 模式时置灰禁用；构建进行中原位切换为红框 `CancelBuildBtn ("Cancel Build")`。 |

### 2.3 包名（Application ID）与版本号实时前端校验规则

1. **包名合法性实时判定（对齐权威规格 §1.3.2）**：
   - 当 `BuildAndroidPkgInput` 非空（或磁盘 `AndroidSettings.ron` 中 `package_id` 非空）时，实时校验：
     1) 总字节长度属于 `3..=150`；
     2) 完整匹配正则 `^[a-z][a-z0-9_]*(\.[a-z][a-z0-9_]*)+$`（全小写 ASCII 字母、数字、下划线，至少包含 2 个以 `.` 分隔的非空段，且每段必须以小写字母 `a..z` 开头）；
     3) 按 `.` 切分的每一段均不属于 Java 53 个保留关键字与字面量集合（如 `default`、`package`、`class`、`import`、`native`、`return`、`true`、`false`、`null` 等）。
   - **违规即时阻断反馈**：一旦不满足上述任一条件，`BuildAndroidPkgInput` 立即描 `1.5 px` `pk::ERR` 红框，`BuildAndroidIdentityHint` 切换为红色具体原因（例如 `"⊗ [InvalidAndroidPackageId] Segment 'default' is a Java reserved keyword — append '_app' or rename"` 或 `"⊗ [InvalidAndroidPackageId] Must contain >= 2 lowercase dot segments (e.g. com.company.game)"`），禁用 `RunBuildBtn`，并在右侧高亮 `[Use Derived ID]`（`BuildAndroidResetPkgBtn`）供一键恢复合法派生包名。
2. **`Version Code` 校验**：展开 `BuildAndroidSettingsFold` 编辑 `BuildAndroidVerCodeInput` 时，仅接受正整数 `1..=2_100_000_000`；输入 `0`、负数或非数字立即描 `pk::ERR` 红框提示 `"version_code must be an integer >= 1"` 并禁用保存与构建。
3. **输出目录四态校验**：与 WebGPU 构建保持 100% 统一：
   - 等于 `<project>` 或位于 `<project>` 子树内 $\to$ `pk::ERR` 红框阻断 `[UnsafeOutDirInsideProject]` + `[Use Default]`；
   - 空路径或含非法控制字符 $\to$ `pk::ERR` 红框阻断 `[MissingOutDir]` + `[Use Default]`；
   - 外部非空目录 $\to$ `pk::WARN` 琥珀提示 `"⚠ Non-empty folder: stages in '.me-android-staging-<pid>-<nonce>' and atomically replaces <out> after 16KB & V1/V2 verification."`（允许构建）；
   - 外部空目录或待创建目录 $\to$ 常态边框，提示 `"✓ External output path ready."`（允许构建）。

---

## 3. 主机前置校验与构建失败诊断恢复规范（21 类诊断码全映射）

### 3.1 `BuildDiagCard` 统一诊断卡片布局

当面板前置探针拦截或后台 `me-cli` 非零退出（按标准双行 `stderr` 协议 `me-cli error [<code>]: <reason>` + `hint: <fix>` 解析）时，`BuildStatusSlot` 挂载红框卡片 `BuildDiagCard`：

```text
┌─ BuildDiagCard (border: 1px pk::ERR #F04D58, bg: #221A1D) ────────────────────┐
│ [⊗ AndroidNdkVersionMismatch · Exit 4]               Stage: 1/5 Toolchain Gate│
│ Found NDK 26.1.10909125 at C:\Android\ndk; locked revision is 27.2.12479018.  │
│ ┌─ BuildDiagHintBox (Mono 11px, bg: #181818) ───────────────────────────────┐ │
│ │ hint: Pin NDK r27c (27.2.12479018) via ANDROID_NDK_ROOT or sdkmanager     │ │
│ │       "ndk;27.2.12479018".                                                │ │
│ └───────────────────────────────────────────────────────────────────────────┘ │
│                        [📋 Copy Fix Command]  [↻ Re-check Toolchain] [Console]│
└───────────────────────────────────────────────────────────────────────────────┘
```

### 3.2 全部 21 类主机侧诊断码（Exit `2 / 3 / 4 / 5`）界面反馈与恢复动作总表

| # | 诊断码（`<code>`） | 退出码 | 拦截阶段 | `BuildDiagReason` 界面摘要 | 标准 `hint:` 展示与 `[Copy Fix Command]` 剪贴板命令 | 卡片一键恢复按钮 |
| :-: | :--- | :-: | :--- | :--- | :--- | :--- |
| **AD-01** | `InvalidCliArguments`<br/>`UnsupportedExportTarget`<br/>`MutuallyExclusiveProfileFlags` | `2` | CLI 参数兜底 | 构建命令行开关缺失、目标名非法或 `--debug/--release` 冲突 | 显示标准 `Usage: me-cli build <project> --target android-apk --out <dir> ...` | `[Copy CLI Command]` |
| **AD-02** | `MissingOutDir` | `2` | **UI 实时拦截** + CLI | 未填写有效的外部输出目录 `--out <dir>` | `Pass an explicit output directory outside the project root, e.g. --out <build_dir>.` | **`[Use Default Folder]`** · `[Browse…]` |
| **AD-03** | `UnsafeOutDirInsideProject` | `2` | **UI 实时红框拦截** + CLI | 输出目录等于 `<project>` 或位于源工程目录树内部 | `Choose an --out directory outside the <project> source tree to prevent recursive packaging.` | **`[Use Default Folder]`** · `[Browse…]` |
| **AD-04** | `UnsupportedAndroidAbi` | `2` | UI 防空守卫 + CLI | `--abi` 为空或包含不支持的 32 位 ABI（`armeabi-v7a` / `x86`） | `Supported 64-bit Android ABIs are arm64-v8a (default) and x86_64.` | **`[Reset ABI to arm64-v8a]`** |
| **AD-05** | `InvalidAndroidPackageId` | `2` / `3` | **UI 实时红框拦截** + CLI | 包名违反小写分段正则、超 `150` 字节或含 Java 保留字（覆盖框报 `2`，`AndroidSettings.ron` 报 `3`） | `Use a valid Android applicationId like com.company.gamename (lowercase letters, digits, underscores, >= 2 dot segments).` | **`[Use Derived ID]`** · 若源自配置文件显示 `[Locate AndroidSettings.ron]` |
| **AD-06** | `InvalidAndroidSettings` | `3` | **开窗读取拦截** + CLI | `ProjectSettings/AndroidSettings.ron` 语法损坏、`schema_version != 1` 或 `version_code == 0` | `Fix or remove ProjectSettings/AndroidSettings.ron and re-run me-cli build.` | **`[Locate in Project]`** · **`[Reset AndroidSettings.ron]`**（仅 `schema_version == 1` 损坏时可用；超版本仅只读定位） |
| **AD-07** | `NoEnabledStartupScene` | `3` | **场景表实时拦截** + CLI | `meproject.ron` 中启用场景数 `K == 0` | `Enable at least one scene in Build Settings (meproject.ron) or pass --scene <rel_path>.` | **`[Enable First Scene]`** · `[+ Add Open Scene]` |
| **AD-08** | `SceneFileMissing`<br/>`SceneMetaMissing`<br/>`SceneGuidMismatch`<br/>`SceneCorruptOrUnsupported` | `3` | **场景表行微章** + Stage 1 | 启用场景文件缺失、`.meta` 侧车缺失／GUID 冲突或场景恢复预检失败 | `Inspect the failing scene, script, or asset path above before rebuilding.` | **`[Locate in Project]`** · **`[Sync .meta]`** · `[View Full Log]` |
| **AD-09** | `ScriptPreflightFailed` | `3` | Stage 1 脚本预检 | 被引用 JS/TS 脚本缺失、越根或语法预检报错 | `Inspect the failing scene, script, or asset path above before rebuilding.` | **`[Locate in Project]`** · `[View Full Log]` |
| **AD-10** | `AssetCookFailed` | `3` | Stage 2 `AndroidCache` 烘焙 | 移动端 RGBA8 `MECOOK2R` 贴图、图集、物理材质或无压缩音频烘焙失败 | `Inspect the failing scene, script, or asset path above before rebuilding.` | **`[Locate in Project]`** · `[View Full Log]` |
| **AD-11** | `AndroidRustcMissing`<br/>`AndroidRustcVersionMismatch` | `4` | **开窗探针拦截** + Stage 1 | 未检测到 `rustc / cargo`，或版本低于锁定的 `1.100.1` | 复制命令：`rustup toolchain install 1.100.1-x86_64-pc-windows-msvc` | **`[Copy Fix Command]`** · **`[Re-check Toolchain]`** |
| **AD-12** | `AndroidRustTargetMissing` | `4` | **开窗／勾选 ABI 探针** + Stage 1 | 所选 ABI 对应的 `aarch64-linux-android` 或 `x86_64-linux-android` 未安装 `libstd` | 复制命令（按缺失项精确生成）：`rustup target add aarch64-linux-android x86_64-linux-android` | **`[Copy Fix Command]`** · **`[Re-check Toolchain]`** |
| **AD-13** | `AndroidJdkMissing`<br/>`AndroidJdkTooOld`<br/>`AndroidJdkUnsupported` | `4` | **开窗探针拦截** + Stage 1 | 缺失 `java` / `keytool`，或 JDK 主版本 `< 17` 或 `> 21`（如 JDK 8 或 JDK 23） | `Point JAVA_HOME to JDK 17 LTS (required by AGP 8.7.2 and Gradle 8.10.2).`<br/>复制模板：`$env:JAVA_HOME="C:\Program Files\Eclipse Adoptium\jdk-17"` | **`[Copy Fix Command]`** · **`[Re-check Toolchain]`** |
| **AD-14** | `AndroidSdkMissing`<br/>`AndroidSdkPlatformMissing` | `4` | **开窗探针拦截** + Stage 1 | `ANDROID_HOME` / `ANDROID_SDK_ROOT` 未配置，或缺失 `platforms/android-35/android.jar` | 复制命令：`sdkmanager "platforms;android-35"` | **`[Copy Fix Command]`** · **`[Re-check Toolchain]`** |
| **AD-15** | `AndroidBuildToolsMissing`<br/>`AndroidPlatformToolsMissing` | `4` | **开窗探针拦截** + Stage 1 | 缺失 `build-tools/35.0.0/{aapt2,zipalign,apksigner}` 或 `platform-tools/adb` | 复制命令：`sdkmanager "build-tools;35.0.0" "platform-tools"` | **`[Copy Fix Command]`** · **`[Re-check Toolchain]`** |
| **AD-16** | `AndroidNdkMissing`<br/>`AndroidNdkVersionMismatch` | `4` | **开窗探针拦截** + Stage 1 | 未找到 NDK，或 `<ndk>/source.properties` 中 `Pkg.Revision != 27.2.12479018` | 复制命令：`sdkmanager "ndk;27.2.12479018"` | **`[Copy Fix Command]`** · **`[Re-check Toolchain]`** |
| **AD-17** | `AndroidGradleMissing`<br/>`AndroidGradleVersionMismatch` | `4` | **开窗探针拦截** + Stage 1 | `ME_GRADLE_BIN` 无效／版本非 `8.10.2`，且离线缓存无 `gradle-8.10.2-bin.zip` | `Provide Gradle 8.10.2 via ME_GRADLE_BIN or cache gradle-8.10.2-bin.zip.` | **`[Copy Fix Command]`** · **`[Re-check Toolchain]`** |
| **AD-18** | `EngineWorkspaceNotFound` | `4` | **开窗探针拦截** + Stage 1 | 找不到 `crates/me-android-player/Cargo.toml` | 复制命令：`$env:ME_ENGINE_ROOT="<path/to/MEgine>"` | **`[Copy Fix Command]`** · **`[Re-check Toolchain]`** |
| **AD-19** | `AndroidCargoBuildFailed` | `5` | Stage 3 交叉编译 | `cargo build -p me-android-player --lib --target <triple>` 编译或 NDK `clang` 链接失败 | `Review compiler/linker diagnostics above (target cache: target/android-player).` | **`[View Full Log in Console]`** · `[Copy CLI Command]` |
| **AD-20** | `ElfPageAlignmentViolation`<br/>`UnresolvedNativeSharedDep` | `5` | Stage 3 ELF 审计 | `.so` 存在 `PT_LOAD p_align < 16384`，或 `DT_NEEDED` 含白名单外未知动态库 | 显示违规 `.so` 条目名与对齐值／未知依赖库名及标准 `hint:` | **`[View Full Log in Console]`** · `[Re-check Toolchain]` |
| **AD-21** | `DebugKeystoreGenFailed`<br/>`GradleAssembleFailed`<br/>`ApkZipalignFailed`<br/>`ApkSignVerifyFailed`<br/>`OutputPublishIoFailed` | `5` | Stage 4–5 打包签名发布 | 调试证书生成失败、Gradle `assembleDebug` 失败、`16 KB zipalign`／`V1+V2` 验签失败，或 `<out>` 被外部进程占用 | `Check build log above and ensure <out> is writable and unlocked.` | **`[View Full Log in Console]`** · **`[Reveal Output Folder]`** · `[Use Default Folder]` |

---

## 4. 5 阶段构建进度、确定性取消与构建产物定位规范

### 4.1 5 阶段分段进度条（`BuildProgressPanel`）

点击 `RunBuildBtn ("Build APK")` 后，工作线程通过 `CREATE_NO_WINDOW` 启动 `me-cli` 并绑定 Windows `JobObject`（`JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`）。`BuildProgressPanel` 渲染 5 段直角细轨 `BuildStageSeg_0..4`（每段 `height: 3.0 px, corner_radius: 0.0`，已完成 `pk::OK`、当前活跃 `pk::PINK`、待执行 `pk::LINE`）：

| 阶段序号与枚举 | 进度条标题文案 | 实时副文本（`FontKind::Mono`, `pk::MUTED`） | 对应底层流水线边界 |
| :--- | :--- | :--- | :--- |
| **`1/5` · `Preflight`** | `Stage 1/5 · Toolchain & Scene Preflight…` | `Verifying NDK 27.2.12479018, scenes & scripts…` | `preflight_android_toolchain` + 场景／脚本闭包检查 |
| **`2/5` · `CookingAndroidCache`** | `Stage 2/5 · Cooking Mobile Assets (RGBA8 MECOOK2R)…` | `Library/AndroidCache · <k>/<N> assets cooked` | RGBA8 纹理、未压缩音频与 `asset-index.ron` 生成 |
| **`3/5` · `CompilingNativeSo`** | `Stage 3/5 · Compiling Native Player (<abi>)…` | `target/android-player · verifying 16 KB PT_LOAD…` | 按所选 ABI 编译 `libme_android_player.so` 并执行 `0x4000` / `DT_NEEDED` 审计 |
| **`4/5` · `PackagingGradleApk`** | `Stage 4/5 · Assembling APK (Gradle 8.10.2 --no-daemon)…` | `Library/AndroidGradle · packaging assets/mengine…` | 清空旧 `jniLibs / assets` 后组装免压缩 `STORED` APK |
| **`5/5` · `AlignSignPublish`** | `Stage 5/5 · 16 KB Zipalign, V1+V2 Verify & Publish…` | `zipalign -P 16 · apksigner verify · SHA-256 manifest` | 验签通过后从 `.me-android-staging-*` 原子替换至 `<out>` |

### 4.2 确定性取消（`CancelBuildBtn`）四重清理保证

构建运行期间，模态窗内场景表、平台卡片、ABI、包名与路径输入全部置为只读锁定，右上 `CloseModalBtn` 与底栏 `BuildCloseBtn` 置灰禁用，仅开放 `CancelBuildBtn`。点击 `CancelBuildBtn` 或按 `Escape` 时立即执行：
1. 关闭 `JobObject` 句柄，同步终止 `me-cli`、`cargo`、`clang` 与 `gradle --no-daemon` 整棵子进程树，立即释放 `<engine_root>/target/android-player/.cargo-lock` 与源工程 `SharedProjectLock`；
2. 递归清理 `<out_parent>/.me-android-staging-<pid>-*` 临时目录；
3. 保持 `<out>` 目录内上一版已发布 `<app_slug>-debug.apk` 与 `mengine-android-manifest.json` 字节零改动；
4. 状态槽切换为琥珀色提示条 `"◼ Android build canceled at Stage k/5 — previous APK & settings preserved"`，当帧恢复全部表单可编辑态。

### 4.3 构建成功产物定位卡（`BuildSucceededCard`）与 ADB 联动

构建以退出码 `0` 完成后，**保持模态窗打开**，读取 `<out>/mengine-android-manifest.json` 渲染绿框成功卡（`border: 1px pk::OK`）：

1. **摘要第 1 行**：`"✓ Android APK Ready · <apk_file> (<apk_mib> MiB · <elapsed>s)"` + 右侧校验胶囊 `[16 KB Aligned]`、`[V1+V2 Signed]`、`[<abis>]`。
2. **摘要第 2 行（等宽元数据）**：`pkg: <package_id>  ·  SHA-256: <sha256[..12]>…<sha256[56..]>  ·  Startup: <startup_scene>`。
3. **四枚产物定位与设备调试按钮**：
   - **`BuildRevealOutBtn ("Reveal APK")`**：执行 `explorer /select,"<out>\<apk_file>"` 直接高亮产出的 APK 文件；
   - **`BuildCopyAdbCmdBtn ("Copy ADB Install & Launch")`**：将以下完整安装启动命令写入剪贴板并回显 `"✓ Copied ADB command"`：
     ```powershell
     adb install -r -t "<out>\<apk_file>" ; adb shell am start -W -n <launch_component>
     ```
   - **`BuildOpenManifestBtn ("Manifest JSON")`**：在资源管理器定位或打开 `<out>/mengine-android-manifest.json`；
   - **`BuildInstallRunAdbBtn ("Install & Launch (ADB)")`**：
     - 当后台 `adb devices -l` 探测到至少 1 台状态精确为 `device`、`sdk >= 26` 且 CPU ABI 包含在当次 `manifest.abis` 内的设备时启用（点击后后台执行 `adb -s <serial> install -r -t` + `am start -W -n`，并将 `MEnginePlayer` `MENGINE_LAUNCH_REPORT` 回显至 `Console` 面板）；
     - 当主机未连接已授权设备或 ABI 不匹配时，按钮保持置灰禁用（`pk::DIM`），下方次级提示 `"ℹ Offline APK verified & ready · Connect an authorized ADB device (API 26+) to enable one-click install"`。

---

## 5. Android 设备端启动与运行期故障界面规范（10 类 `AndroidErrorCode`）

### 5.1 双通道设备端可视化兜底架构（零 Native Tombstone）

当 APK 在真机或模拟器启动／运行期间触发 `AndroidLaunchStatus::Failed` 时，`crates/me-android-player` 在向 Logcat 输出单行 `ERROR` 级 `MENGINE_LAUNCH_REPORT <json>` 的同一收口流程内，按当前图形表面存活状态自动选择可视化呈现通道（**严禁调用 `unwrap()` 或跨越 FFI 栈展开制造 `SIGABRT`**）：

1. **通道 A：引擎内自绘安全区诊断页（`crates/me-android-player/src/diag_screen.rs`）**
   - **适用条件**：`GpuDevice` 与 `wgpu::Surface` 已就绪或仍可呈现（覆盖 `VfsMountFailed`、`ManifestLoadFailed`、`AssetMissing`、`AssetIntegrityMismatch`、`SceneLoadFailed`、`ScriptInitFailed` 及运行期捕获的 `UnhandledRustPanic`）。
   - **停止游戏循环与输入重置**：立即停止 ECS 物理／脚本帧推进，调用 `AudioEngine::pause_on_suspend()` 与 `AndroidApp::hide_soft_input(false)`，仅在收到 `Resized / Resumed` 或诊断页按钮点击时按需重绘静态诊断帧（`PresentMode::Fifo`，零发热空转）。
   - **安全区避让布局**：卡片外框严格内缩 `SafeAreaInsets (left, top, right, bottom)` + `16 dp` 边距，确保挖孔屏刘海与底部手势条绝不遮挡错误码文本或操作按钮：
     ```text
     ┌─ SafeArea Container (bg: #181818, inset by SafeAreaInsets + 16dp) ─────────┐
     │ ┌─ Diagnostic Card (max-w: 560dp, bg: #1F1F1F, border: 1.5dp #F04D58) ───┐ │
     │ │ [⊗ AssetIntegrityMismatch]                       Stage: scene_restore  │ │
     │ │ 启动资产完整性校验未通过                                               │ │
     │ │ APK 内打包资产字节长度或 BLAKE3 摘要与 asset-index.ron 不一致。请在    │ │
     │ │ MEngine Editor 重新执行 Build APK 并通过 adb install -r -t 覆盖安装。  │ │
     │ │ ┌─ Detail Box (bg: #181818, Mono 12sp) ──────────────────────────────┐ │ │
     │ │ │ package_id  : com.mengine.verify.canvas2d                          │ │ │
     │ │ │ build_id    : android-apk-debug-8a41f09c3b12e704                   │ │ │
     │ │ │ failed_asset: assets/canvas-2d-mvp/scenes/Main.mscene.bin          │ │ │
     │ │ │ detail      : expected blake3 9f4c2e8a… != actual 01b8a4c2…        │ │ │
     │ │ └────────────────────────────────────────────────────────────────────┘ │ │
     │ │                     [📋 复制启动回执 JSON]    [✕ 退出应用 (Exit)]      │ │
     │ └────────────────────────────────────────────────────────────────────────┘ │
     └────────────────────────────────────────────────────────────────────────────┘
     ```
   - **触控与返回键交互**：底部两枚按钮最小触控高度固定为 **`48 dp`**（物理像素 `48.0 * scale_factor`）：
     - `[📋 复制启动回执 JSON]`：通过 JNI 调用 Android `ClipboardManager` 写入完整 `MENGINE_LAUNCH_REPORT` JSON，按钮文案变为 `"✓ 已复制至剪贴板"`；
     - `[✕ 退出应用 (Exit)]`（或用户按系统返回键／边缘返回手势）：有序释放表面与 GPU 资源后调用 `Activity.finishAndRemoveTask()` + `event_loop.exit()` 干净退出。
2. **通道 B：纯 Android SDK 原生弹窗兜底（`MEngineActivity.showFatalErrorDialog`）**
   - **适用条件**：`gpu_init` 阶段 `Vulkan` 与 `GLES` 双后端均无法创建表面设备（`NoCompatibleGpuAdapter`、`GpuDeviceRequestFailed`），或发生 `GpuOutOfMemory` 已主动释放 GPU 上下文导致无法自绘。
   - **实现约束**：仅使用 `android.app.AlertDialog.Builder`（系统深色告警主题，**零 `androidx.*` 依赖**），在 UI 线程展示相同中文标题、`[<error_code> · <boot_stage>]`、`message` 摘要，并提供正向按钮 `"复制诊断 JSON"` 与关闭按钮 `"退出"`。

### 5.2 10 类设备端 `AndroidErrorCode` 界面文案、详情字段与恢复步骤全映射表

| # | `AndroidErrorCode` | `boot_stage` | 呈现通道 | 设备端中文标题与排障恢复指引 | 详情框必显字段（与 Logcat 回执一致） | 主机／用户恢复步骤 |
| :-: | :--- | :--- | :---: | :--- | :--- | :--- |
| **1** | `VfsMountFailed` | `vfs_mount` | 通道 A（无表面回退 B） | **APK 资产文件系统挂载失败**<br/>无法访问 `AAssetManager` 或缺失／无法解析 `assets/mengine/asset-index.ron`。 | `package_id`、`build_id`、`message` | 在 Editor 重新执行 `Build APK` 生成完整包后执行 `adb install -r -t` 重装。 |
| **2** | `ManifestLoadFailed` | `manifest_check` | 通道 A | **打包工程清单加载失败**<br/>`meproject.ron` 或 `build-manifest.ron` 缺失、损坏或 `schema_version` 不匹配。 | `failed_asset`（清单路径）、`build_id`、`message` | 检查源工程 `meproject.ron`，在相同版本 Editor 重新导出 APK 并覆盖安装。 |
| **3** | `AssetMissing` | `manifest_check` / `scene_restore` | 通道 A | **关键打包运行资产缺失**<br/>启动场景 `.mscene.bin`、兜底字体或被引用 `.mcook` 未包含在 APK `assets/mengine/` 中（对应 `AND-06a`）。 | **`failed_asset`**（精确缺失 VFS 路径）、`startup_scene`、`build_id` | 在 `Build Settings` 检查启用场景与缺失资产 `.meta`，重新构建并重装 APK。 |
| **4** | `AssetIntegrityMismatch` | `manifest_check` / `scene_restore` | 通道 A | **启动资产完整性校验未通过**<br/>APK 内文件字节数、`BLAKE3` 哈希或 `MECOOK2R` 容器魔数与 `asset-index.ron` 不一致（对应 `AND-06b`）。 | **`failed_asset`**、期望与实际 `BLAKE3` 前缀（`message`） | 重新执行完整 `me-cli build --target android-apk`，切勿手工改包破坏未压缩资产区。 |
| **5** | `SceneLoadFailed` | `scene_restore` | 通道 A | **启动场景反序列化或预检失败**<br/>启动 `.mscene.bin` 魔数不兼容或未通过场景依赖预检。 | `startup_scene`、`failed_asset`、`message` | 在 Editor 打开该场景修复组件告警并重新保存，清理或重烘 `AndroidCache` 后重打 APK。 |
| **6** | `ScriptInitFailed` | `scene_restore` | 通道 A | **游戏脚本初始化异常**<br/>QuickJS 入口脚本加载失败或首轮组件初始化抛出未捕获异常。 | `startup_scene`、脚本路径与堆栈首帧摘要（`message`） | 点击复制回执定位报错脚本行号，在 Editor 修复脚本预检后重打 APK。 |
| **7** | `NoCompatibleGpuAdapter` | `gpu_init` | **通道 B**（原生弹窗） | **当前设备不支持所需的图形接口**<br/>`Vulkan` 与 `OpenGL ES 3.0+` 双后端均未找到兼容当前屏幕表面的硬件适配器。 | `sdk_int`、`abi`、`graphics_backend: "None"`、`message` | 升级真机系统驱动，或在 Android Studio AVD 中将模拟显卡切换为 `Hardware - GLES 2.0/3.0` / `SwiftShader Vulkan`（API 26+）。 |
| **8** | `GpuDeviceRequestFailed` | `gpu_init` | **通道 B**（原生弹窗） | **移动图形设备或渲染管线创建失败**<br/>GPU 驱动拒绝逻辑设备请求或基础着色器编译失败。 | `adapter_name`、`graphics_backend`、`message` | 复制回执检查驱动限额报错，关闭模拟器不兼容渲染开关或更新系统固件后重试。 |
| **9** | `GpuOutOfMemory` | `first_frame` / `running` | **通道 B**（释放 GPU 后弹窗／退出） | **设备图形内存不足（Out of Memory）**<br/>场景贴图或缓冲区超出当前移动设备可用统一内存上限。 | `adapter_name`、`target_size`、`rendered_frames`、`message` | 清理手机后台高占存应用后重开，或在工程中缩减超大未压缩贴图尺寸与同屏粒子数。 |
| **10** | `UnhandledRustPanic` | 全阶段 `catch_unwind` | 通道 A（无表面回退 B） | **引擎运行时捕获未预期内部异常**<br/>已通过安全边界拦截异常并阻止原生闪退。 | Panic 源码文件行号与载荷摘要（`message`）、`boot_stage` | 点击 `[复制启动回执 JSON]` 或通过 `adb logcat -d -s MEnginePlayer:E` 提取单行回执提交修复。 |

### 5.3 设备端横竖屏与窄小视口适配规则

- **横屏紧凑态（如 `1280×720` / `2400×1080`，逻辑高 `360 dp`）**：`diag_screen` 卡片上下内边距收紧为 `12 dp`，等宽详情框限高 `96 dp`（超长文本支持单指上下滑动查看），确保底部两枚 `48 dp` 操作按钮 100% 常驻屏内不被裁切。
- **竖屏窄宽态（如 `720×1280` / `1080×2400`，逻辑宽 `360 dp`）**：卡片宽占 `W_logical - safe_left - safe_right - 24 dp`（`>= 280 dp`）；当可用卡片净宽 `< 380 dp` 时，底部两枚按钮自动切换为上下两行全宽堆叠（每行高 `48 dp`，间距 `8 dp`），零文字截断。

---

## 6. 编辑器键盘操作、四级 `Escape` 退栈与 `880 × 640` 窄窗预算

### 6.1 模态窗全键盘操作规范

1. **焦点隔离环（`Tab / Shift+Tab`）**：当 `ActiveModal::BuildSettings` 打开且选中 `AndroidApk` 时，焦点严格在模态窗可见可用控件内按视觉阅读顺序循环：`BuildAddOpenSceneBtn -> BuildScenesBox -> BuildPlatRow -> BuildRecheckToolchainBtn -> BuildAbi_Arm64 -> BuildAbi_X86_64 -> BuildAndroidPkgInput -> [BuildAndroidResetPkgBtn] -> BuildAndroidSettingsFold -> BuildOutDirInput -> BuildOutBrowseBtn -> BuildDevToggle -> BuildCopyCliCmdBtn -> [状态卡动作钮] -> BuildCloseBtn -> RunBuildBtn`（构建进行中焦点环仅驻留 `CancelBuildBtn`）。
2. **快捷按键行为**：
   - 聚焦 `BuildPlatRow` 时：`ArrowLeft / ArrowRight` 在 `Windows x64`、`WebGPU (wasm32)`、`Android (APK / Vulkan)` 三张卡片间直接切换目标；
   - 聚焦复选框（`BuildAbi_Arm64`、`BuildAbi_X86_64`、`BuildDevToggle`）或折叠头 `BuildAndroidSettingsFold` 时：`Space / Enter` 切换勾选或展开收起；
   - 聚焦文本输入框（`BuildAndroidPkgInput`、`BuildOutDirInput`、`BuildAndroidVerNameInput`、`BuildAndroidVerCodeInput`）时：**完全屏蔽编辑器全局快捷键 `W / E / R / T / F / Delete / Space`**，正常支持 `Ctrl+A / C / V / X` 与中文 IME 组字（`BuildOutDirInput` 支持含中文路径工程）。
3. **四级 `Escape` 退栈优先级**：
   - **第 1 级（IME 组字保护）**：`!state.ime_preedit.is_empty()` 时，仅清空未上屏拼音 `preedit`，保留已输入字符与输入框焦点，**不关闭模态窗**；
   - **第 2 级（输入框草稿回滚）**：焦点位于 `BuildAndroidPkgInput`、`BuildOutDirInput` 或 `AndroidSettings` 输入框时，回滚当次未提交编辑并退出文本焦点，**不关闭模态窗**；
   - **第 3 级（运行中取消构建）**：`BuildJobPhase` 处于 `1/5 .. 5/5` 构建运行态时，触发确定性 `CancelBuildBtn` 终止进程树并保留模态窗显示取消回执；
   - **第 4 级（空闲态关窗）**：常态空闲下关闭 `Build Settings` 模态窗。

### 6.2 多分辨率与 `880 × 640` 窄窗像素预算表

模态窗外框遵循 `mw = 680.0.min((win_w - 48.0).max(360.0))`、`mh = 560.0.min((win_h - 72.0).max(320.0))`：

| 窗口档位 | 物理尺寸 | DPI (`sf`) | 逻辑尺寸 (`win_w × win_h`) | `ModalDialog [mx, my, mw, mh]` | `AndroidApk` 布局与可达性核验结论 |
| :--- | :---: | :---: | :---: | :---: | :--- |
| **标准宽屏** | `1600 × 900` | `1.0` | `1600 × 900` | `[460, 178, 680, 560]` | 零滚动；全部区块与 `BuildDiagCard` / `BuildSucceededCard` 单屏直点。 |
| **主流 HD** | `1280 × 720` | `1.0` | `1280 × 720` | `[300, 88, 680, 560]` | 零滚动；全部按钮完整位于视口内。 |
| **紧凑横屏** | `1024 × 720` | `1.0` | `1024 × 720` | `[172, 88, 680, 560]` | 零滚动；路径中间省略无横向溢出。 |
| **最小支持窄窗** | **`880 × 640`** | `1.0` | **`880 × 640`** | **`[100, 48, 680, 560]`** | **默认态零滚动**：`Header (39)` + `Scenes (86)` + `Platform+EnvBar (82)` + `AndroidOptions (折叠抽屉, 84)` + `OutDir+Config (72)` + `StatusSlot (122)` + `Gaps/Pad (44)` + `Foot (31)` = **`560 px`**；展开 `BuildAndroidSettingsFold`（`+92 px`）时自动启用 `3 px` 直角滚动条，吸底 `BuildFoot` 常驻可见。 |
| **FHD @ 150% DPI** | `1920 × 1080` | `1.5` | `1280 × 720` | `[300, 88, 680, 560]` | 零滚动，1.5× 物理字形清晰无裁切。 |
| **720p @ 150% 矮屏兜底** | `1280 × 720` | `1.5` | `853 × 480` | `[86, 44, 680, 408]` | `ModalHeader (39)` 与吸底 `BuildFoot (31)` 常驻不动；中部 `338 px` 视口启用滚轮与 `Tab` 自动滚入，保证 100% 控件可点可达。 |
| **极端窄宽兜底** | `< 728 px` 逻辑宽 | 任意 | `mw ∈ [360, 632)` | 自适应缩窄 | 当 `mw < 520 px` 时：平台三卡片隐藏副标题改为紧凑双行，`BuildAbi_Arm64` 与 `BuildAbi_X86_64` 自动折为双行，`BuildSucceededCard` 四枚按钮流式折为 `2 × 2` 网格，零重叠零截断。 |

---

## 7. 可复现验收与实现后界面走查清单（`ABU-01 ~ ABU-12`）

下游实现与实现后视觉走查按下表逐项核验，并在 `docs/testing-batches.md` 回执中明确区分 **主机无窗口自动化检查**、**独立 Windows 桌面会话复验项** 与 **Android 真机／AVD 设备运行态检查（无设备时如实登记 `PendingDevice`）**：

| 编号 | 走查维度 | 可复现操作步骤 | 验收通过判据 | 验证环境分类 |
| :---: | :--- | :--- | :--- | :--- |
| **`ABU-01`** | 架构门禁、目标名修正与自绘细线纪律 | 执行 `python scripts/check-arch.py`；核查 `BuildTarget::AndroidApk.cli_name()`、`build_android_{ui,actions}.rs` 与 `diag_screen.rs` 行数，以及进度轨／分割线 `corner_radius` 与按钮子节点命名。 | `check-arch.py` 退出码 `0` 且零新增告警；新增模块均 `<= 280` 行；`AndroidApk.cli_name() == "android-apk"`；`<= 4 px` 轨道 `corner_radius == 0.0`；装饰子节点全部含 `"::"`。 | 后台无窗口门禁 |
| **`ABU-02`** | 构建入口复用与旧工程零写盘保证 | 对不含 `ProjectSettings/AndroidSettings.ron` 的夹具工程按 `Ctrl+Shift+B` 打开 `Build Settings`，切至 `Android (APK / Vulkan)`，修改单次包名覆盖框后关闭窗口（及执行一次完整构建），检查源工程目录变更。 | 模态窗正常切换至 `AndroidApk`，抽屉摘要显示 `[In-Memory Default]`；源工程目录内**未生成 `AndroidSettings.ron`**，`meproject.ron` 字节零改动。 | 后台无窗口回放 |
| **`ABU-03`** | ABI 防空守卫与三级包名实时校验 | ① 尝试取消唯一勾选的 `arm64-v8a`，再同时勾选 `arm64-v8a` 与 `x86_64` 检查 `[Copy CLI]` 输出；② 在 `BuildAndroidPkgInput` 依次输入 `"InvalidCap"`、`"com.default.game"`、`"single"`、纯中文工程名空覆盖与合法 `"com.mengine.verify.canvas2d"`。 | ① 唯一 ABI 保持勾选不落空，双选生成 `--abi arm64-v8a,x86_64`；② 三组非法包名均描红框提示具体原因并禁用 `Build APK`，点击 `[Use Derived ID]` 立即恢复；覆盖合法包名时 `Effective` 行准确显示覆盖包名与不变的 `<app_slug>-debug.apk` 文件名。 | 后台无窗口回放 |
| **`ABU-04`** | 输出路径安全拦截与长路径省略 | 检视默认输出路径 `<project_parent>/Builds/<project_name>-android`；填入 `<project>/sub` 内部路径；点击 `[Use Default Folder]`；填入含中文与空格的深层外部路径后失焦与重聚焦。 | 工程内路径立即触发 `UnsafeOutDirInsideProject` 红框并禁用 `Build APK`；`[Use Default Folder]` 一键恢复外部路径；失焦中间省略保留盘符与末尾目录名，重聚焦完整无损。 | 后台无窗口回放 |
| **`ABU-05`** | 工具链缺失与版本失配前置诊断（Exit `4`） | 注入模拟探针快照（缺失 `aarch64-linux-android`、`JAVA_HOME` 指向 JDK 23、缺失 `ANDROID_HOME`、NDK 版本为 `26.1.*`、缺失 Gradle `8.10.2`），逐一核查 `BuildAndroidEnvBar` 与 `BuildDiagCard`。 | `AD-11 ~ AD-18` 每类故障均点亮对应红叉胶囊、禁用或拦截构建，展示精确 `<code>` 与标准 `hint:`；`[Copy Fix Command]` 复制准确修复命令，`[Re-check Toolchain]` 刷新后恢复绿点就绪态。 | 后台无窗口单测／回放 |
| **`ABU-06`** | 配置、场景、脚本与资产错误定位（Exit `3`） | 分别构造 `K == 0` 零启用场景、损坏的 `AndroidSettings.ron`（`version_code: 0` 与 `schema_version: 9`）、缺失启用场景 `.meta` 及损坏贴图触发 `AssetCookFailed`，点击卡片恢复按钮。 | `K == 0` 支持一键启用首场景；`version_code: 0` 支持重置修复而 `schema_version: 9` 严格只读保护；点击 `[Locate in Project]` 保留构建草稿关闭弹窗并在 `Project` 面板高亮故障文件。 | 后台无窗口回放 |
| **`ABU-07`** | 5 阶段异步进度与 `JobObject` 确定性取消 | 在保留上一版有效 `<out>/<slug>-debug.apk` 的前提下启动构建，核对 `1/5 .. 5/5` 阶段推进；在 Stage `3/5`（或 `4/5`）点击 `CancelBuildBtn`（及按 `Escape`）。 | 进度条实时平滑推进；取消后子进程树与 `.cargo-lock` 立即释放，`.me-android-staging-*` 彻底清除，既有 `<out>` 旧 APK 与 `mengine-android-manifest.json` 完好无损。 | 后台无窗口回放 |
| **`ABU-08`** | 构建成功产物定位、签名对齐徽章与无设备诚信置灰 | 对最小夹具执行完整构建至成功态，核对 `BuildSucceededCard` 摘要字段与四枚动作按钮（分别在有／无授权 ADB 设备快照下核查 `BuildInstallRunAdbBtn`）。 | 准确展示 APK 体积、`16 KB Aligned`、`V1+V2 Signed`、ABI、`package_id` 与 `SHA-256`；`[Copy ADB Install & Launch]` 输出完整命令；无连接设备时 `Install & Launch (ADB)` 诚实置灰并提示离线包就绪。 | 后台无窗口回放（`AND-01`） |
| **`ABU-09`** | 键盘导航、快捷键屏蔽与四级 `Escape` 退栈 | 按 `Ctrl+Shift+B` 开窗，用 `Tab / Shift+Tab` 遍历全部控件，用 `ArrowLeft/Right` 切平台；在 `BuildAndroidPkgInput` 与 `BuildOutDirInput` 输入 `w / e / r / Space / Delete` 及中文 IME 预编辑串并逐级按 `Escape`。 | 焦点隔离不穿透底图；编辑态完全屏蔽 `W/E/R/Delete/Space` 全局快捷键；按 `Escape` 依次清 `preedit` $\to$ 退输入框焦点 $\to$ 空闲关窗。 | 后台无窗口回放 + **独立桌面复验系统中文 IME** |
| **`ABU-10`** | `880 × 640` 窄窗、`150% DPI` 与抽屉展开滚动 | 在 `1600×900`、`1280×720`、`1024×720`、`880×640` 及 `1280×720 @ 150% DPI`（`853×480` 逻辑）下分别核查默认折叠态与展开 `BuildAndroidSettingsFold` 态的所有控件盒模型与中心 `hover_name`。 | `880 × 640` 默认态零滚动全控件直点；展开抽屉及 `853×480` 矮屏下顶栏与吸底 `BuildFoot` 常驻不动，`3 px` 滚动条与 `Tab` 自动滚入保证 100% 按钮无重叠无裁切可点击。 | 后台无窗口几何断言 |
| **`ABU-11`** | 设备端 10 类 `AndroidErrorCode` 诊断页与零 Tombstone（对应 `AND-06A`） | 安装运行 `fault-missing.apk`（删 `Main.mscene.bin`）与 `fault-corrupt.apk`（篡改首字节）并抓取 `screencap` 与 `logcat`；通过单测校验全部 10 类 `AndroidErrorCode` 的 `diag_screen` / `AlertDialog` 分发与横竖屏 `360×640` 安全区排版。 | `<= 5.0 s` 输出 `MENGINE_LAUNCH_REPORT`（`status: "Failed"`, `error_code: "AssetMissing" / "AssetIntegrityMismatch"`, 精确 `failed_asset`），设备呈现清晰深色红框诊断页且 `48 dp` 复制／退出按钮不被刘海手势条遮挡；Logcat **零 `DEBUG:F` Native Tombstone**。 | 主机布局单测 + **Android 真机／AVD 实测（无设备标 `PendingDevice`）** |
| **`ABU-12`** | 真机／AVD 正常启动交互与桌面／WebGPU 零回归（对应 `AND-02~05` & `AND-06B`） | 在已授权设备执行冷启动首帧对比、触摸点击与滑出防误触、`Home` 挂起恢复与动态旋转；在主机执行默认无 `--target`、`--target windows` 与 `--target web-wasm` 构建回归。 | 真机 `Ready` 首帧 `max_channel_mae <= 4.0`，挂起恢复与旋转 `PID` 不变且状态无损；Windows 默认／显式构建 `MAE_RGB == 0.0` 且 `WebGPU` 构建退出码 `0`。 | 主机跨端回归 + **Android 真机／AVD 实测（无设备标 `PendingDevice`）** |
