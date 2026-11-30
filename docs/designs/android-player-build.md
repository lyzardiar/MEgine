# Android 原生 APK 构建与启动规格（`aarch64-linux-android` / `x86_64-linux-android`）

- **文档路径**：`docs/designs/android-player-build.md`
- **关联任务**：`task_81f3ba52`
- **状态**：Approved Specification（供程序实现、界面接入与 QA 批次验收执行）
- **上游对齐基线**：`Cargo.toml` · `Cargo.lock` · `scripts/check-arch.py` · `crates/me-project` · `crates/me-cli` · `crates/me-platform` · `crates/me-asset` · `crates/me-gpu` · `crates/me-audio` · `crates/me-render` · `crates/me-ui-bridge` · `crates/me-player` · `docs/designs/unity-capability-roadmap.md` · `docs/designs/webgpu-player-build.md` · `docs/designs/project-scene-list.md` · `docs/designs/audio-streaming.md` · `assets/canvas-2d-mvp/`
- **写作准则**：ASD-STE100（主动语态、单一职责短句、术语一致、零歧义）

---

## 0. 设计目标与跨模块统一口径

本规格定义 MEngine v2 首版面向 Android 平台（`--target android-apk`）的工具链锁定矩阵、APK 打包与调试签名流水线、`AAssetManager` 虚拟文件系统（VFS）资产加载、`NativeActivity` 生命周期与 WGPU 表面挂起恢复、多指触摸与屏幕旋转安全区适配，以及测试设备 ADB 验收与旧桌面／WebGPU 构建零回归规程。

全篇强制执行以下七项跨子系统统一契约：

1. **工程清单与平台设置路径**：工程主清单固定采用 `meproject.ron`（`me_project::PROJECT_FILE`），引擎版本字段对齐 `2.0.0-alpha.0`。Android 可选配置文件固定为 `ProjectSettings/AndroidSettings.ron`。源工程缺失 `AndroidSettings.ron` 时，构建器与编辑器仅在内存中合成默认配置，严禁向源工程目录写入任何字节。
2. **CLI 构建命令与目标枚举**：规范入口为 `me-cli build <project> --target android-apk --out <dir> [--debug | --release] [--abi <list>] [--package-id <id>] [--scene <rel_path>]`。`ExportTarget::parse` 大小写不敏感兼容 `--target android`、`--target apk` 与 `--target android-arm64` 别名。
3. **薄入口包与宿主 Activity 命名**：新增 Layer-5 薄入口包 `crates/me-android-player`（`crate-type = ["cdylib", "rlib"]`），交叉编译产出 `libme_android_player.so`。APK 启动入口固定为继承 `android.app.NativeActivity` 的纯 Android SDK 薄壳类 `com.mengine.player.MEngineActivity`（零外部 `androidx.*` Maven 依赖，支持完全离线编译）。桌面 `crates/me-player` 二进制包保持零改动。
4. **三级缓存物理隔离**：Android 贴图与音频烘焙缓存固定写入 `<project>/Library/AndroidCache`；受控 Gradle 包装工程固定生成于 `<project>/Library/AndroidGradle`；Cargo 交叉编译产物固定置于 `<engine_root>/target/android-player`。最终 `<out>` 目录仅原子发布 `<app_slug>-debug.apk` 与 `mengine-android-manifest.json`。
5. **16 KB 页对齐与 V1+V2 双调试签名**：原生链接器强制注入 `-Wl,-z,max-page-size=16384` 与 `-Wl,-z,common-page-size=16384`，确保 `lib/<abi>/*.so` 全部 `PT_LOAD` 段满足 `p_align == 0x4000`（`16384` 字节）。APK 强制通过 `16 KB zipalign` 与 **V1（JAR）+ V2（Full APK Signature）** 调试双签名校验，支持在 Android 8.0（API 26）至 Android 15+（API 35）设备上直接执行 `adb install -r -t`。
6. **APK 资产命名空间与启动／生命周期回执**：工程运行载荷统一打包至 APK 内 `assets/mengine/<rel_path>`，禁用 `.mcook`、`.bin`、`.ogg`、`.wav`、`.ttf`、`.otf`、`.ttc`、`.otc` 二次压缩。运行期通过 Logcat 标签 `MEnginePlayer` 输出单行 JSON 回执 `MENGINE_LAUNCH_REPORT <json>`（状态枚举 `"Booting" | "Ready" | "Failed"`）与生命周期回执 `MENGINE_LIFECYCLE <json>`。
7. **旧桌面与 WebGPU 零回归红线**：省略 `--target` 或传入 `--target windows` 时，`me-cli build` 100% 走既有 `build_cmd::build_project` 与 `Library/Cache`（BC7/BC5 + Zstd `MECOOK02`）桌面流水线；传入 `--target web-wasm` 时保持 `docs/designs/webgpu-player-build.md` 行为不变。

---

## 1. 工具链锁定矩阵、CLI 构建契约、包名与调试签名、APK 目录布局及资产加载契约

### 1.1 Android 工具链、目标 ABI 与 `Cargo.lock` 精确锁定矩阵

#### 1.1.1 主机工具链与目标 ABI 精确锁定表

`me-cli build --target android-apk` 锁定以下主机工具链版本与探测优先级。任何低于最低要求或偏离锁定版本的环境均在预检阶段阻断构建。

| 工具链组件 | 精确锁定版本 / 范围 | 环境变量与路径探测优先级 | 硬性约束与技术依据 |
| :--- | :--- | :--- | :--- |
| **`rustc` / `cargo`** | **`1.100.1`**（`edition = "2024"`, `resolver = "3"`） | `PATH` 中的 `rustc` 与 `cargo` | 与桌面及 WebGPU 构建共享同一主机编译器；交叉编译全程追加 `--locked` 防止锁表漂移。 |
| **Rust 真机必选 Target** | **`aarch64-linux-android`**（映射 ABI **`arm64-v8a`**） | `rustc --print target-libdir --target aarch64-linux-android` | 首版默认且必选真机 64 位 ARMv8-A 基线；校验目录内存在 `libcore*.rlib` 与 `libstd*.rlib`。 |
| **Rust 模拟器可选 Target** | **`x86_64-linux-android`**（映射 ABI **`x86_64`**） | `rustc --print target-libdir --target x86_64-linux-android` | 仅当 `--abi` 包含 `x86_64` 时预检并编译，供桌面主机 x86_64 无头 AVD 模拟器运行。 |
| **JDK** | **JDK 17 LTS**（允许 `17..=21`，**强制拒绝 `< 17` 与 `> 21`**） | `JAVA_HOME` > 系统 `PATH` 中的 `java[.exe]` | AGP `8.7.2` 字节码要求 Java 17（classfile v61）；高于 21 的版本会触发 Gradle `8.10.2` 脚本异常。必须同时具备 `bin/java` 与 `bin/keytool`。 |
| **Android SDK 平台** | `compileSdk = 35` · `targetSdk = 35` · **`minSdk = 26`** | **`ANDROID_HOME` > `ANDROID_SDK_ROOT`** | API 26（Android 8.0）具备原生 Vulkan 加载器（`libvulkan.so`）与原生 C `AAudio` 低延迟音频库（`libaaudio.so`）。必须存在 `<sdk>/platforms/android-35/android.jar`。 |
| **Android Build-Tools** | **`35.0.0`** | `<sdk>/build-tools/35.0.0/` | 必须存在可执行文件 `aapt2`、`zipalign`（支持 `-P 16`）与 `apksigner`。 |
| **Android Platform-Tools** | SDK Platform-Tools（含 `adb`） | `<sdk>/platform-tools/adb[.exe]` | 预检核实可执行文件存在；离线构建 APK 期间不要求主机连接物理手机或运行 `adb` 守护进程。 |
| **Android NDK** | **NDK r27c**（精确修订号 **`27.2.12479018`** LTS） | **`ANDROID_NDK_ROOT` > `<sdk>/ndk/27.2.12479018`** | 读取 `<ndk>/source.properties` 校验 `Pkg.Revision == 27.2.12479018`。提供 API 26 Clang/LLD 工具链与原生 16 KB 页对齐 sysroot。 |
| **16 KB 页对齐链接参数** | `-Wl,-z,max-page-size=16384` · `-Wl,-z,common-page-size=16384` | 由 `me-cli` 注入 `CARGO_TARGET_<TRIPLE>_RUSTFLAGS` | 满足 Android 15（`targetSdk = 35`）64 位设备 16 KB 内存页加载门禁，确保全部 ELF `PT_LOAD` 段 `p_align == 0x4000`。 |
| **Gradle 与 AGP** | **Gradle `8.10.2`** + **Android Gradle Plugin `8.7.2`** | `ME_GRADLE_BIN` > `<project>/Library/AndroidGradle/gradlew[.bat]` > `PATH` `gradle` | 调用时强制附加 `--no-daemon --console=plain -Dorg.gradle.java.home=<jdk_home>`，构建结束后不在后台驻留 JVM 守护进程。 |

**ABI 与工具链三元组精确映射表**：

| Android ABI 名称 | Rust Target 三元组 | NDK Clang 目标前缀（`minSdk = 26`） | NDK Sysroot 库子目录 | ELF 机器码常量 | 首版支持级别 |
| :--- | :--- | :--- | :--- | :--- | :---: |
| **`arm64-v8a`** | `aarch64-linux-android` | `aarch64-linux-android26` | `aarch64-linux-android` | `EM_AARCH64 (183)` | **默认必选（真机基线）** |
| **`x86_64`** | `x86_64-linux-android` | `x86_64-linux-android26` | `x86_64-linux-android` | `EM_X86_64 (62)` | **可选（模拟器支持）** |
| `armeabi-v7a` / `x86` / 其他 | — | — | — | — | **明确拒绝（退出码 `2`）** |

- **Windows 主机 NDK 链接器防命令行截断规则**：Windows NDK r27c 目录 `<ndk>/toolchains/llvm/prebuilt/windows-x86_64/bin/` 下的 `*-clang.cmd` 批处理包装器受 `cmd.exe` `8191` 字符上限限制。`me-cli` 在 Windows 主机直接将 `CARGO_TARGET_<TRIPLE>_LINKER` 与 `CC_<triple>` 指向原生可执行文件 `<llvm_bin>/clang.exe`（Unix 主机指向 `<llvm_bin>/clang`），通过 `CARGO_TARGET_<TRIPLE>_RUSTFLAGS` 注入 `-C link-arg=--target=<ndk_target_prefix> -C link-arg=-Wl,-z,max-page-size=16384 -C link-arg=-Wl,-z,common-page-size=16384`，并通过 `CFLAGS_<triple>` 注入 `--target=<ndk_target_prefix>`，完整支持 `@response_file` 参数文件且全程附加 `CREATE_NO_WINDOW`。

#### 1.1.2 `Cargo.lock` 依赖对齐、跨平台裁剪边界与薄入口包契约

工作区 `Cargo.lock` 已完整锁定 Android 运行时所需的底层绑定版本。实现阶段严禁运行 `cargo update` 或引入锁表之外的新第三方包，确保 `cargo build --locked --offline` 稳定通过。

| Crate 名称 | `Cargo.toml` 声明写法 | `Cargo.lock` 精确锁定版本 | Android 端职责与条件编译边界 |
| :--- | :--- | :--- | :--- |
| `winit` | `winit.workspace = true` | **`0.30.13`** | 驱动 Android `EventLoop`、多点触摸事件、`ScaleFactor` 与 `Resumed` / `Suspended` 窗口生命周期。 |
| `android-activity` | `{ version = "0.6", features = ["native-activity"] }` | **`0.6.1`** | 导出 `ANativeActivity_onCreate` 符号，提供 `AndroidApp`、`internal_data_path()` 与软键盘显隐控制。 |
| `ndk` / `ndk-sys` | `ndk = "0.9.0"`, `ndk-sys = "0.6.0"` | **`0.9.0`** / **`0.6.0+11769913`** | 在 `me-platform` 封装 `ndk::asset::AssetManager`（`open`、`open_file_descriptor`）；在 `me-android-player` 通过 `ndk_sys::__android_log_write` 直写 Logcat。 |
| `jni` | `jni = "0.22.4"` | **`0.22.4`** | 在 `me-android-player` 读取 `MEngineActivity` 采集的 `SafeAreaInsets`、IME 高度、软键盘输入法标志及 `moveTaskToBack(true)`。 |
| `wgpu` | `wgpu.workspace = true` | **`30.0.2`** | Android 端优先请求 `Backends::VULKAN`，适配器或设备不可用时自动回退 `Backends::GL`（OpenGL ES 3.0+）。 |
| `rquickjs` | `rquickjs.workspace = true` | **`0.15.0`** | 通过 `cc` 与 NDK `clang` 交叉编译纯 C QuickJS 引擎，原生执行全部 JS/TS 组件生命周期与批量 TypedArray 更新（零 C++ 依赖）。 |
| `kira` / `cpal` | `kira.workspace = true` | **`0.12.6`** / **`0.18.2`** | `cpal 0.18.2` 在 Android API 26+ 原生绑定 C `AAudio`（`libaaudio.so`）；设备打开失败时自动回退 `48_000 Hz` `MockBackend`。 |
| `rapier2d` / `rapier3d` | `workspace = true` | **`0.36.1`** | 纯 Rust 单线程固定步物理求解，零 C 依赖。 |
| 主机专属裁剪包 | `intel_tex_2 0.5.0`、`zstd 0.14.5`、`memmap2 0.9.12`、`tiny_http 0.12` | `Cargo.lock` 既有版本 | **严禁进入 `target_os = "android"` 依赖图**，统一收敛至 `[target.'cfg(not(any(target_arch = "wasm32", target_os = "android")))'.dependencies]`。 |

**架构门禁（`scripts/check-arch.py`）与模块切分边界**：

所有新增与修改源码必须通过 `python scripts/check-arch.py` 六项硬门禁：
1. **单文件行数上限（`<= 600` 行零新增告警，`<= 1000` 行硬阻断）**：
   - 新增文件一律控制在 **`<= 280` 行**。
   - 既有超软限文件 `crates/me-asset/src/cooker.rs`（730 行）、`crates/me-scene/src/format.rs`（728 行）与 `crates/me-render/src/textures.rs`（870 行）严禁直接追加代码：`cooker.rs` 先拆分为 `cooker/{mod,mcook,rgba,bc_native,mesh,sprite}.rs`；新增 `UiSafeArea` 组件独立放入 `crates/me-scene/src/safe_area.rs`；VFS 读取入口独立放入 `crates/me-scene/src/vfs_io.rs` 与 `crates/me-render/src/sprite_assets/vfs.rs`。
2. **无环依赖 DAG 与双端代码复用**：`crates/me-android-player` 为 Layer-5 叶子包，不依赖二进制包 `me-player`；多端共用的场景渲染装配、单主指触摸状态机与无头回放辅助下沉至共享库 `me-platform`、`me-ui`、`me-ui-bridge` 与 `me-render`。
3. **物理零 ECS 与零热路径 `serde_json`**：`me-platform`、`me-project`、`me-asset`、`me-gpu`、`me-ui` 严禁依赖 `me-ecs` 或 `me-app`；`me-script` 严禁使用 `serde_json`；`MENGINE_LAUNCH_REPORT` 与 `mengine-android-manifest.json` 仅在顶层壳包 `me-android-player` 与 `me-cli` 中序列化。
4. **唯一 `GpuDevice` 纪律**：`wgpu::Instance::new` 全仓仅允许存在于 `crates/me-gpu/src/device.rs`。

```toml
# crates/me-android-player/Cargo.toml
[package]
name = "me-android-player"
version.workspace = true
edition.workspace = true
license.workspace = true
authors.workspace = true
description = "MEngine v2 Layer-5 Android NativeActivity player entry crate"

[lib]
crate-type = ["cdylib", "rlib"]

[dependencies]
me-project.workspace = true
me-base.workspace = true
me-jobs.workspace = true
me-ecs.workspace = true
me-app.workspace = true
me-asset.workspace = true
me-gpu.workspace = true
me-physics.workspace = true
me-audio.workspace = true
me-anim.workspace = true
me-vfx.workspace = true
me-platform.workspace = true
me-render.workspace = true
me-scene.workspace = true
me-script.workspace = true
me-ui.workspace = true
me-ui-bridge.workspace = true
blake3.workspace = true
ron.workspace = true
serde.workspace = true
serde_json.workspace = true
winit.workspace = true
tracing.workspace = true
tracing-subscriber.workspace = true

[target.'cfg(target_os = "android")'.dependencies]
android-activity = { version = "0.6", features = ["native-activity"] }
ndk = "0.9.0"
ndk-sys = "0.6.0"
jni = "0.22.4"
```

`crates/me-android-player` 内部切分为 6 个紧凑子模块（单文件均 `<= 280` 行）：
- `src/lib.rs`（`<= 140` 行）：`#[cfg(target_os = "android")] #[unsafe(no_mangle)] fn android_main(app: AndroidApp)` 入口、`catch_unwind` + Panic Hook 防越界保护与主机单测导出；
- `src/logcat.rs`（`<= 95` 行）：基于 `ndk_sys::__android_log_write` 的 `MEnginePlayer` 标签 `tracing` 写入器，及 `MENGINE_LAUNCH_REPORT` / `MENGINE_LIFECYCLE` 单行 JSON 发射器；
- `src/boot.rs`（`<= 220` 行）：挂载 `AndroidAssetMount` + `AndroidSaveMount`、核验 `asset-index.ron` 完整性、加载 `meproject.ron` / `build-manifest.ron` / `AndroidSettings.ron` 与 `RuntimeSceneCatalog`；
- `src/runner.rs`（`<= 280` 行）：实现 `winit::application::ApplicationHandler`，管理冷启动、`Suspended` 表面销毁、`Resumed` 表面免重启重建、四步旋转重排与固定步帧循环；
- `src/jni_bridge.rs`（`<= 190` 行）：JNI 读写 `MEngineActivity` 的 `SafeAreaInsets`、`ImeBottomInset`、输入法配置标志与 `moveTaskToBack(true)`；
- `src/diag_screen.rs`（`<= 160` 行）：资产／场景／脚本启动失败时的设备端可视化错误诊断页渲染与原生 `AlertDialog` 兜底。

#### 1.1.3 构建前工具链预检函数与确定性退出码矩阵

`crates/me-cli/src/android_toolchain.rs` 在触发资产烘焙或 Cargo 编译**之前**同步执行无副作用预检函数 `preflight_android_toolchain(abis: &[AndroidAbi]) -> Result<ResolvedAndroidToolchain, CliBuildError>`。

**确定性退出码分层（全局对齐 `webgpu-player-build.md`）**：
- `0`：APK 构建、16 KB 对齐校验、V1+V2 签名核验及原子发布全部成功；
- `2`：命令行参数缺失、开关互斥、`--out` 位于源工程目录内、不支持的 ABI 或非法 CLI `--package-id`；
- `3`：工程清单、`AndroidSettings.ron`、场景、脚本或源资产烘焙校验失败；
- `4`：主机 Rust Target、JDK、Android SDK、Build-Tools、Platform-Tools、NDK 或 Gradle 缺失／版本不匹配；
- `5`：工程锁冲突、Cargo 交叉编译失败、ELF 页对齐违规、未知原生动态库依赖、Gradle 组装失败、签名校验失败或磁盘发布 I/O 失败。

所有错误统一按双行格式输出至 `stderr`：
```text
me-cli error [<code>]: <concise_reason>
  hint: <deterministic_fix_command_or_action>
```

| 诊断码（`<code>`） | 退出码 | 精确触发判定条件 | 标准修复提示（`hint:`） |
| :--- | :---: | :--- | :--- |
| `InvalidCliArguments` | `2` | 缺少 `<project>`、开关缺参数、存在未知参数，或向非 Android 目标传入 `--abi` / `--package-id` | `Usage: me-cli build <project> --target android-apk --out <dir> [--debug \| --release] [--abi <list>] [--package-id <id>] [--scene <rel_path>]` |
| `UnsupportedExportTarget` | `2` | `--target` 不属于 `windows\|win64\|native\|web\|web-wasm\|wasm\|android-apk\|android\|apk\|android-arm64` | `Pass --target android-apk (or windows, web-wasm).` |
| `MissingOutDir` | `2` | `--target android-apk` 未显式传入 `--out <dir>` | `Pass an explicit output directory outside the project root, e.g. --out <build_dir>.` |
| `MutuallyExclusiveProfileFlags` | `2` | 同时传入 `--debug` 与 `--release` | `Pass either --release (default) or --debug, not both.` |
| `UnsafeOutDirInsideProject` | `2` | `--out` 规范化后等于 `<project>` 或位于 `<project>` 子目录内 | `Choose an --out directory outside the <project> source tree to prevent recursive packaging.` |
| `UnsupportedAndroidAbi` | `2` | `--abi` 为空或包含非 `arm64-v8a`、`x86_64` 的条目（如 `armeabi-v7a`、`x86`） | `Supported 64-bit Android ABIs are arm64-v8a (default) and x86_64.` |
| `InvalidAndroidPackageId` | `2` / `3` | 包名不匹配正则 `^[a-z][a-z0-9_]*(\.[a-z][a-z0-9_]*)+$`、超 `150` 字符或含 Java 保留字（CLI 参数报 `2`，`AndroidSettings.ron` 报 `3`） | `Use a valid Android applicationId like com.company.gamename (lowercase letters, digits, underscores, >= 2 dot segments).` |
| `InvalidAndroidSettings` | `3` | `ProjectSettings/AndroidSettings.ron` 存在但 RON 语法错误、`schema_version != 1` 或 `version_code == 0` | `Fix or remove ProjectSettings/AndroidSettings.ron and re-run me-cli build.` |
| `NoEnabledStartupScene` / `Scene*` / `ScriptPreflightFailed` / `AssetCookFailed` | `3` | 启用场景缺失／损坏／缺 `.meta`、脚本预检失败或 RGBA8 贴图／音频烘焙失败 | `Inspect the failing scene, script, or asset path above before rebuilding.` |
| `AndroidRustcMissing` / `AndroidRustcVersionMismatch` | `4` | `rustc` 或 `cargo` 缺失，或版本低于 `1.100.1` | `Install the locked Rust toolchain: rustup toolchain install 1.100.1-x86_64-pc-windows-msvc` |
| `AndroidRustTargetMissing` | `4` | 所选 ABI 对应的 `aarch64-linux-android` 或 `x86_64-linux-android` 缺失 `libstd*.rlib` | `Install the missing Rust Android target: rustup target add aarch64-linux-android x86_64-linux-android` |
| `AndroidJdkMissing` / `AndroidJdkTooOld` / `AndroidJdkUnsupported` | `4` | 缺失 `java`/`keytool`，或 `java -version` 主版本 `< 17` / `> 21` | `Point JAVA_HOME to JDK 17 LTS (required by AGP 8.7.2 and Gradle 8.10.2).` |
| `AndroidSdkMissing` / `AndroidSdkPlatformMissing` | `4` | `ANDROID_HOME` 与 `ANDROID_SDK_ROOT` 均无效，或缺失 `<sdk>/platforms/android-35/android.jar` | `Set ANDROID_HOME and install API 35: sdkmanager "platforms;android-35"` |
| `AndroidBuildToolsMissing` / `AndroidPlatformToolsMissing` | `4` | `<sdk>/build-tools/35.0.0/` 缺失 `aapt2`/`zipalign`/`apksigner`，或缺失 `platform-tools/adb` | `Install SDK tools: sdkmanager "build-tools;35.0.0" "platform-tools"` |
| `AndroidNdkMissing` / `AndroidNdkVersionMismatch` | `4` | 未找到 NDK，或 `<ndk>/source.properties` 中 `Pkg.Revision != "27.2.12479018"` | `Pin NDK r27c (27.2.12479018) via ANDROID_NDK_ROOT or sdkmanager "ndk;27.2.12479018".` |
| `AndroidGradleMissing` / `AndroidGradleVersionMismatch` | `4` | `ME_GRADLE_BIN` 无效或版本不等于 `8.10.2`，且离线缓存缺失 `gradle-8.10.2-bin.zip` | `Provide Gradle 8.10.2 via ME_GRADLE_BIN or cache gradle-8.10.2-bin.zip.` |
| `EngineWorkspaceNotFound` | `4` | `ME_ENGINE_ROOT` 与编译期回退路径下均找不到 `crates/me-android-player/Cargo.toml` | `Set ME_ENGINE_ROOT=<path/to/MEgine> pointing to the engine workspace.` |
| `AndroidCargoBuildFailed` | `5` | `cargo build -p me-android-player --lib --target <triple>` 非零退出 | `Review compiler/linker diagnostics above (target cache: target/android-player).` |
| `ElfPageAlignmentViolation` | `5` | 任一已打包 `.so` 存在 `PT_LOAD` 段满足 `p_align < 16384`（`0x4000`） | `Ensure -Wl,-z,max-page-size=16384 is active and NDK 27.2.12479018 sysroot is used.` |
| `UnresolvedNativeSharedDep` | `5` | `libme_android_player.so` 的 `DT_NEEDED` 出现非 NDK 公开系统库且非 `libc++_shared.so` 的未知动态库 | `Link third-party native dependencies statically or place verified 16KB-aligned .so in jniLibs.` |
| `DebugKeystoreGenFailed` / `GradleAssembleFailed` / `ApkZipalignFailed` / `ApkSignVerifyFailed` / `OutputPublishIoFailed` | `5` | 调试证书生成、Gradle 打包、`16 KB zipalign`、`apksigner verify` 或原子替换失败 | `Check build log above and ensure <out> is writable and unlocked.` |

---

### 1.2 `me-cli build --target android-apk` 命令行、三级缓存隔离与旧桌面／WebGPU 零回归契约

#### 1.2.1 命令行语法与参数解析规则

```text
me-cli build <project> --target android-apk --out <dir> [--debug | --release] [--abi <list>] [--package-id <id>] [--scene <rel_path>]
```

| 参数开关 | 必选性 | 默认值 | 解析与边界校验规则 |
| :--- | :---: | :--- | :--- |
| `<project>` | 必选 | — | 工程根目录（支持中文、空格及 Windows 长路径）；含 `meproject.ron` 时按清单解析，无清单夹具目录按约定内存派生。 |
| `--target <name>` | Android 构建必选 | `"windows"` | 大小写不敏感匹配：`"android-apk"`（规范名）及 `"android"`、`"apk"`、`"android-arm64"` 统一解析为 `ExportTarget::AndroidApk`。 |
| `--out <dir>` | **`android-apk` 必选** | 省略报错（退出码 `2`） | 干净产物输出目录。严禁等于 `<project>` 或位于 `<project>` 内部（违者报 `UnsafeOutDirInsideProject`）。 |
| `--release` / `--debug` | 互斥可选 | `--release` | 控制 `cargo build -p me-android-player` 编译配置与 `AndroidManifest.xml` `android:debuggable` 属性（`--release` 为 `false`，`--debug` 为 `true`）。首版两模式均执行 Debug Keystore 双签名，确保直接支持 `adb install -r -t`。 |
| `--abi <list>` | 可选 | `"arm64-v8a"` | 逗号分隔的 ABI 列表（`arm64-v8a`、`x86_64` 或 `arm64-v8a,x86_64`），去重后固定按 `[arm64-v8a, x86_64]` 规范序排列。 |
| `--package-id <id>` | 可选 | 见 §1.3.2 | 仅覆盖当次构建的 Android `applicationId`，绝不回写 `<project>/ProjectSettings/AndroidSettings.ron` 或 `meproject.ron`。 |
| `--scene <rel_path>` | 可选 | `Build Index 0` 启用场景 | 仅覆盖导出 APK 内 `meproject.ron` 的 `startup_scene`，绝不修改源工程清单；拒绝 `..`、盘符或越根路径（退出码 `3`）。 |

#### 1.2.2 三级缓存物理隔离与旧桌面／WebGPU 100% 零回归契约

```mermaid
flowchart LR
    P["源工程目录 <project>\n(只读加 SharedProjectLock)"] -->|"1. 工具链 + 清单 + 场景 + 脚本预检"| Gate["Preflight Gate"]
    Gate -->|"2. 主机 RGBA8 MECOOK2R 贴图 + 无压缩音频烘焙"| ACache["一级缓存\n<project>/Library/AndroidCache"]
    Gate -->|"3. 按 ABI 隔离交叉编译 (-p me-android-player)"| ATarget["三级缓存\n<engine_root>/target/android-player"]
    ACache -->|"筛选启用场景闭包 + 生成 asset-index.ron"| AGradle["二级缓存\n<project>/Library/AndroidGradle"]
    ATarget -->|"PT_LOAD 0x4000 核验 + DT_NEEDED 扫描"| AGradle
    AGradle -->|"4. Gradle 8.10.2 assembleDebug\n+ 16KB zipalign + V1/V2 apksigner verify"| Stage["同卷临时目录\n.me-android-staging-<pid>-<nonce>"]
    Stage -->|"5. 生成 SHA-256 与 BLAKE3 清单后原子替换"| Out["最终输出目录 <out>\n(<app_slug>-debug.apk + mengine-android-manifest.json)"]
```

1. **一级缓存 `<project>/Library/AndroidCache`（移动端 RGBA8 纹理与无外层压缩音频）**：
   - 移动 GPU（Adreno / Mali / Immortalis / PowerVR / Xclipse）不支持桌面 BC7/BC5 压缩。`me-cli` 复用主机 RGBA8 烘焙器将颜色贴图、Sprite 与 `SpriteAtlas` 页面烘焙为 `CookedTextureFormat::Rgba8Srgb`，将法线／线性贴图烘焙为 `Rgba8Unorm`，将网格烘焙为未压缩 `CookedMesh`，统一封装为 `MECOOK2R` 容器（`[0..8] = b"MECOOK2R"`、`[8..40] = BLAKE3(body)`、`[40..44] = hdr_len: u32_le`、`[44..44+hdr_len] = rkyv Header`、后续紧跟未压缩像素或顶点字节）。
   - 音频按 `AudioPayloadCompression::None` 烘焙（免除移动端 `zstd-sys` 依赖）：静态短音效写入 `assets/mengine/Library/Cache/`，流式音频（`AudioLoadType::Streaming`）写入 `assets/mengine/Library/AudioStreams/<guid>.mcook`。
2. **二级缓存 `<project>/Library/AndroidGradle`（受控离线 Gradle 包装工程）**：
   - 每次构建在拷贝新产物前，精确清空 `app/src/main/jniLibs/` 与 `app/src/main/assets/mengine/`（保留 `.gradle/` 与 `app/build/` 增量缓存），杜绝旧 ABI `.so` 或已禁用场景混入新 APK。
3. **三级缓存 `<engine_root>/target/android-player`（物理隔离 Cargo Target）**：
   - 通过 `CARGO_TARGET_DIR = env("ME_ANDROID_TARGET_DIR").unwrap_or("<engine_root>/target/android-player")` 与主工作区 `target/` 及 Web 端 `target/wasm-player` 完全物理隔离，零 `.cargo-lock` 与 `.pdb` 锁冲突。
4. **桌面与 WebGPU 零回归保证**：
   - 省略 `--target` 或传入 `--target windows` / `win64` / `native` 时，CLI 100% 调用原 `build_cmd::build_project(&project, &out_dir)`，不执行任何 Android 预检，继续读写 `Library/Cache`（BC7/BC5 `MECOOK02`）并产出 `me-player.exe`、`meproject.ron`、`build-manifest.ron`（`target: "windows"`）与 `.mscene.bin`。
   - 传入 `--target web-wasm` / `web` / `wasm` 时，CLI 严格执行 `docs/designs/webgpu-player-build.md` 流水线。
   - 原生 Hub 清理桌面 `Library/Cache` 时将 `Library/AndroidCache` 与 `Library/AndroidGradle` 列入 `unmanaged_library` 保护项；Android 构建亦绝不触碰 `Library/Cache`、`Library/WebCache` 或 `Library/EditorLayouts`。

---

### 1.3 包名（Application ID）、`ProjectSettings/AndroidSettings.ron` 与可安装调试签名契约

#### 1.3.1 `ProjectSettings/AndroidSettings.ron` 数据模型

在 `crates/me-project/src/android_settings.rs`（零 ECS、零 `serde_json`）定义以下配置结构：

```rust
pub const ANDROID_SETTINGS_REL_PATH: &str = "ProjectSettings/AndroidSettings.ron";
pub const ANDROID_SETTINGS_SCHEMA_VERSION: u32 = 1;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub enum AndroidScreenOrientation {
    #[default]
    Landscape,  // AndroidManifest.xml android:screenOrientation="sensorLandscape"
    Portrait,   // AndroidManifest.xml android:screenOrientation="sensorPortrait"
    AutoRotate, // AndroidManifest.xml android:screenOrientation="fullUser"
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub enum AndroidBackBehavior {
    #[default]
    MoveTaskToBack,
    ExitApplication,
    Disabled,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AndroidSettings {
    #[serde(default = "default_schema_v1")]
    pub schema_version: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub package_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub app_label: Option<String>,
    #[serde(default = "default_version_code")]
    pub version_code: u32,                 // 必须 >= 1，默认 1
    #[serde(default = "default_version_name")]
    pub version_name: String,              // 默认 "0.1.0"
    #[serde(default)]
    pub screen_orientation: AndroidScreenOrientation,
    #[serde(default)]
    pub back_behavior: AndroidBackBehavior,
}
```

- **旧工程零写盘兼容**：源工程不存在 `ProjectSettings/AndroidSettings.ron` 时，`AndroidSettings::load_or_default` 仅在内存中返回默认值，不在源工程创建文件；打包时在 APK 暂存目录合成一份 `assets/mengine/ProjectSettings/AndroidSettings.ron` 供运行时读取。源文件存在但语法错误、`schema_version != 1` 或 `version_code == 0` 时，构建立即阻断并报 `InvalidAndroidSettings`（退出码 `3`）。

#### 1.3.2 包名（Application ID）三级解析优先级与归一化算法

包名按以下严格优先级解析：**① CLI `--package-id <id>`（最高） > ② `AndroidSettings.ron` 非空 `package_id` > ③ 从 `meproject.ron` `name` 自动派生 `com.mengine.<slug>`**。

**确定性 `<slug>` 与 `<app_slug>` 派生规则**：
1. 对 `name.trim()` 将 `A..Z` 转小写 `a..z`，保留 `[a-z0-9]`，将连续非 ASCII 字母数字字符折叠为单个 `_`，剥离首尾 `_`；
2. 若结果为空（例如纯中文工程名 `"双场景冒险"`），取 `blake3::hash(raw_name.as_bytes()).to_hex()[..8]` 生成 `app_<8hex>`；
3. 若以数字开头则前置 `"app_"`；若命中 Java 53 个保留字／字面量则追加 `"_app"`；截断至 `<= 64` 字节并剥离尾随 `_`，合成默认包名 `com.mengine.<slug>`；
4. 输出 APK 文件名主干 `<app_slug>` 将 `<slug>` 中的 `_` 替换为 `-`（例如 `"Canvas 2D MVP"` $\to$ 包名 `com.mengine.canvas_2d_mvp`，输出 APK 名 `canvas-2d-mvp-debug.apk`；若显式传入 `--package-id com.mengine.verify.canvas2d`，APK 文件名主干仍由工程 `<app_slug>` 决定，清单 `package_id` 精确记录覆盖后的包名）。
5. **合法性硬门禁**：最终 `package_id` 必须匹配正则 `^[a-z][a-z0-9_]*(\.[a-z][a-z0-9_]*)+$`、长度 `3..=150` 字节，且按 `.` 切分的每一段均不属于 Java 保留字集合。

#### 1.3.3 可安装调试签名、V1+V2 双签名、`16 KB zipalign` 与 `mengine-android-manifest.json`

1. **Debug Keystore 查找与自动生成**：
   - 查找优先级：`ME_ANDROID_DEBUG_KEYSTORE` > `<USERPROFILE_OR_HOME>/.android/debug.keystore` > `<project>/Library/AndroidGradle/debug.keystore`。
   - 目标 keystore 不存在时，调用预检锁定的 `<java_home>/bin/keytool` 自动生成标准 PKCS12 调试证书（`storepass = "android"`, `alias = "androiddebugkey"`, `keypass = "android"`, `RSA 2048`, `SHA256withRSA`, `validity = 10950`, `dname = "CN=Android Debug,O=Android,C=US"`）。
2. **强制 `16 KB zipalign` 与 V1+V2 双签名核验**：
   - `app/build.gradle.kts` 固定开启 `enableV1Signing = true`、`enableV2Signing = true` 与 `packaging.jniLibs.useLegacyPackaging = false`。
   - Gradle 产出 APK 后，`me-cli` 强制调用 `zipalign -c -P 16 -v 4 <apk>`（未对齐则执行 `zipalign -P 16 -f 4` 并重签）与 `apksigner verify --verbose <apk>`，断言标准输出同时包含 `Verified using v1 scheme (JAR signing): true` 与 `Verified using v2 scheme (APK Signature Scheme v2): true`。
3. **输出清单 `<out>/mengine-android-manifest.json` Schema**：
   - `crates/me-cli/src/sha256.rs`（`<= 85` 行）内置标准 FIPS 180-4 SHA-256 计算整包 `apk_sha256`，资产级完整性统一采用 `blake3` 64 位小写十六进制摘要：

```rust
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AndroidBuildManifest {
    pub schema_version: u32,                    // 首版固定为 1
    pub project_name: String,
    pub engine_version: String,                 // "2.0.0-alpha.0"
    pub build_id: String,                       // "android-apk-<release|debug>-<blake3_16hex>"
    pub target: String,                         // "android-apk"
    pub cargo_profile: String,                  // "release" | "debug"
    pub debuggable: bool,
    pub package_id: String,
    pub activity_class: String,                 // 固定为 "com.mengine.player.MEngineActivity"
    pub launch_component: String,               // "<package_id>/com.mengine.player.MEngineActivity"
    pub version_code: u32,
    pub version_name: String,
    pub min_sdk: u32,                           // 26
    pub target_sdk: u32,                        // 35
    pub compile_sdk: u32,                       // 35
    pub ndk_version: String,                    // "27.2.12479018"
    pub gradle_version: String,                 // "8.10.2"
    pub agp_version: String,                    // "8.7.2"
    pub abis: Vec<String>,                      // ["arm64-v8a"] 或 ["arm64-v8a", "x86_64"]
    pub apk_file: String,                       // "<app_slug>-debug.apk"
    pub apk_bytes: u64,
    pub apk_sha256: String,                     // 64 位小写十六进制 SHA-256
    pub signing_schemes: Vec<String>,           // ["v1", "v2"]
    pub page_align_bytes: u32,                  // 16384
    pub startup_scene: String,                  // VFS 路径，如 "assets/canvas-2d-mvp/scenes/Main.mscene.bin"
    pub startup_build_index: Option<u32>,
    pub script_entry: Option<String>,
    pub native_libs: Vec<AndroidNativeLibInfo>, // 含 abi, apk_entry, bytes, blake3, min_pt_load_align >= 16384
    pub scenes: Vec<AndroidSceneEntry>,         // 按 build_index (0..K-1) 升序排列
    pub assets: Vec<AndroidAssetEntry>,         // assets/mengine/ 下全量条目，按 vfs_path UTF-8 升序排列
}
```

---

### 1.4 APK 内部目录布局、`noCompress` 免二次压缩与 `AAssetManager` VFS 资产加载契约

#### 1.4.1 标准 APK 解包目录树与 `DT_NEEDED` 动态库审计

```text
<app_slug>-debug.apk (ZIP, 16 KB page-aligned + V1/V2 Debug Signed)
├── AndroidManifest.xml                                              # minSdk=26, targetSdk=35, extractNativeLibs=false
├── classes.dex                                                      # 纯 SDK 薄壳 com.mengine.player.MEngineActivity (< 12 KB)
├── resources.arsc                                                   # 最小应用名称与无标题栏全屏主题资源表
├── META-INF/{MANIFEST.MF, CERT.SF, CERT.RSA}                        # V1 JAR 签名（APK Signing Block 同时含 V2 签名）
├── lib/
│   ├── arm64-v8a/
│   │   ├── libme_android_player.so                                  # STORED 未压缩，ZIP 偏移 % 16384 == 0，PT_LOAD p_align == 0x4000
│   │   └── [libc++_shared.so]                                       # 默认不打入；仅 DT_NEEDED 命中时从 NDK r27c sysroot 自动拷入
│   └── [x86_64/libme_android_player.so]                             # 仅传入 --abi 含 x86_64 时打入
└── assets/
    └── mengine/                                                     # AndroidAssetMount 只读挂载根 (prefix = "mengine")
        ├── meproject.ron                                            # 打包态清单（startup_scene 重写为 .mscene.bin）
        ├── build-manifest.ron                                       # 有序 RuntimeSceneCatalog (0..K-1)
        ├── asset-index.ron                                          # 全量 (vfs_path, bytes, blake3) 索引表（绕过 AAssetDir 子目录枚举限制）
        ├── ProjectSettings/
        │   ├── AndroidSettings.ron                                  # 屏幕方向与返回键配置
        │   ├── [FontSettings.ron]
        │   └── [InputActions.ron]
        ├── assets/
        │   ├── fonts/me-ui-fallback.ttf                             # STORED 未压缩：随包兜底字体（及工程引用的 .ttf/.otf/.ttc/.otc + .meta）
        │   ├── scenes/{Main.mscene.bin, Main.mscene.ron.meta}       # STORED 未压缩：仅含 enabled == true 场景（严禁打入禁用场景）
        │   ├── Textures/*.png.meta                                  # 被引用 Sprite 侧车元数据
        │   ├── [Atlases/*.spriteatlas.ron(.meta)]
        │   ├── [Tiles/*.{tile,ruletile}.ron(.meta)]
        │   └── [Animations/*.anim2d.ron(.meta)]
        ├── [scripts/**/*.{js,mjs,ts}(.meta)]                        # 仅配置脚本时打入（排除 *.d.ts）
        └── Library/
            ├── Cache/<shard>/<cook_key>.mcook                       # STORED 未压缩：活跃 MECOOK2R 贴图、图集页、网格与短音效
            └── [AudioStreams/<audio_guid>.mcook]                    # STORED 未压缩：供 open_fd 零拷贝分块读取的流式音频载荷
```

- **`DT_NEEDED` 三分支审计**：`me-cli` 使用 `llvm-readelf --dynamic` 扫描 `libme_android_player.so`。未引用 `libc++_shared.so` 时不打包多余库；引用 `libc++_shared.so` 时从 NDK r27c sysroot 自动拷入并核验 `0x4000` 对齐；出现白名单 `[libc.so, libm.so, libdl.so, liblog.so, libandroid.so, libaaudio.so, libvulkan.so, libEGL.so, libGLESv2.so, libGLESv3.so, libOpenSLES.so, libjnigraphics.so]` 与 `libc++_shared.so` 之外的未知动态库时，立即阻断并报 `UnresolvedNativeSharedDep`（退出码 `5`）。
- **`noCompress` 免二次压缩硬规则**：`app/build.gradle.kts` 固定声明 `androidResources.noCompress += listOf("mcook", "bin", "ogg", "wav", "ttf", "otf", "ttc", "otc")`。`me-cli` 扫描最终 APK 中央目录，断言上述后缀条目 100% 满足 ZIP `compression_method == 0`（`STORED`），消除启动双重解压并满足 NDK `AAsset_openFileDescriptor64` 的未压缩硬前提。

#### 1.4.2 `vfs_android.rs` 只读 `AndroidAssetMount`、`open_fd` 流式音频与可写 `Save/` 隔离

在 `crates/me-platform/src/vfs_android.rs`（`<= 240` 行）实现双层 VFS 挂载：
1. **优先级 `0` 只读 `AndroidAssetMount`**：封装 `ndk::asset::AssetManager`，将规范化虚拟路径 `<rel>` 映射至 APK 内 `"mengine/<rel>"`。提供 `open_fd(rel_path) -> Result<AndroidAssetFd, VfsError>` 返回 `{ fd: OwnedFd, start_offset: u64, byte_len: u64 }`；`me-audio` 的 `StreamWorker` 使用 `std::os::unix::fs::FileExt::read_at`（`pread64`）在受界区间 `[start_offset + 44 + hdr_len, ...)` 无锁按块读取流式音频，单条流常驻堆内存严格 `<= 512 KiB`。
2. **优先级 `10` 受限可写 `AndroidSaveMount`**：绑定 `AndroidApp::internal_data_path()/Save`（极端 ROM 返回 `None` 时单次告警并回退受 `"Save/"` 前缀约束的内存挂载层）。**仅匹配以 `"Save/"` 开头的规范化路径**（采用临时文件 + `fsync` + `rename` 原子写入）；对 `"meproject.ron"`、`"assets/**"`、`"scripts/**"`、`"Library/**"` 等一切非 `"Save/"` 路径立即返回 `VfsError::NotFound`，严禁私有目录残留文件遮蔽或篡改随包资产。
3. **`asset-index.ron` 完整性核验**：启动阶段从 `AndroidAssetMount` 读取 `asset-index.ron`，对 `meproject.ron`、启动场景 `.mscene.bin` 及活跃引用 `.mcook` 校验字节长度与 `BLAKE3` 摘要。缺失文件立即收敛为 `AssetMissing`，字节篡改立即收敛为 `AssetIntegrityMismatch`。

---

## 2. Android 应用生命周期、WGPU 表面挂起重建、图形音频后端与启动错误状态契约

### 2.1 `NativeActivity` + `winit 0.30.13` 生命周期状态机与免重启热恢复

#### 2.1.1 进程内生命周期五态转移模型

Android 系统在用户按下 Home 键、切换最近任务或锁屏时，会销毁底层 `ANativeWindow`（触发 `MainEvent::TerminateWindow` / `ApplicationHandler::suspended`），但保留应用进程、`android_main` 线程与全部内存状态；当用户重返前台时，系统分配新的 `ANativeWindow`（触发 `MainEvent::InitWindow` / `ApplicationHandler::resumed`）。`crates/me-android-player/src/runner.rs` 按以下五态状态机驱动引擎运行：

```mermaid
stateDiagram-v2
    [*] --> ColdBoot: ANativeActivity_onCreate -> android_main
    ColdBoot --> ActiveForeground: 首次 resumed() -> 创建 GpuDevice + VFS 核验 + 恢复场景 + 首帧呈现 -> 发布 Ready
    ColdBoot --> Failed: VFS/清单/场景/脚本/GPU 致命失败 -> 发布 Failed (+ 诊断页)
    ActiveForeground --> SuspendedBackground: suspended() / TerminateWindow -> 取消触控 + 暂停音频 + poll(Wait) 释放 Surface
    SuspendedBackground --> ActiveForeground: 再次 resumed() (同一 PID) -> 复用 GpuDevice 重建 Surface + 钳制 dt=0 + 重绘恢复帧
    ActiveForeground --> Failed: 运行期 GpuOutOfMemory / 未恢复设备丢失 / Panic 捕获
    ActiveForeground --> Exiting: exiting() / Activity.finish() -> 刷盘日志并释放资源
    SuspendedBackground --> Exiting: 系统后台回收 Destroy -> 释放音频与 GPU 上下文
```

#### 2.1.2 冷启动、后台挂起（`Suspended`）与前台恢复（`Resumed`）逐步执行契约

| 生命周期阶段 | 触发事件源（`winit 0.30.13` / `AndroidApp`） | 引擎必做动作序列（严格保序） | 严禁违规行为 |
| :--- | :--- | :--- | :--- |
| **1. 冷启动首帧（`ColdBoot -> ActiveForeground`）** | 进程内**第 1 次**收到 `ApplicationHandler::resumed(event_loop)` | ① 安装 Logcat 写入器与 FFI `catch_unwind` Panic Hook，输出 `Booting` 态；② 创建 `winit::window::Window`，调用 `me_gpu::GpuDevice::new_for_android_surface` 初始化进程唯一 `Arc<GpuDevice>` 与首个 `wgpu::Surface<'static>`；③ 挂载 `AndroidAssetMount(prio=0)` + `AndroidSaveMount(prio=10)`，核验 `asset-index.ron`、加载 `meproject.ron` 与 `AndroidSettings.ron`；④ 初始化 `AudioEngine::new_auto()`；⑤ 反序列化启动 `.mscene.bin`、启动脚本会话、执行 `Presentation::new` 贴图上传与管线编译；⑥ 同步 `SafeAreaInsets`，完成 `frame 0` 提交呈现（`rendered_frames = 1`），输出唯一一条终态 `MENGINE_LAUNCH_REPORT`（`status: "Ready"`）。 | 严禁在 `frame 0` 提交前提前输出 `Ready`；严禁在无 `ANativeWindow` 的 `android_main` 入口过早创建表面。 |
| **2. 切入后台挂起（`ActiveForeground -> SuspendedBackground`）** | 收到 `ApplicationHandler::suspended(event_loop)`（如按 `KEYCODE_HOME`、锁屏、切多任务） | ① 立即向 `CanvasRuntime` 注入 `PointerCancel`，调用 `InputState::clear_all_holds()` 清空全部触点与按键，调用 `AndroidApp::hide_soft_input(false)` 收起软键盘；② 调用 `AudioEngine::pause_on_suspend()` 暂停硬件音频流输出；③ 调用 `gpu.device.poll(wgpu::Maintain::Wait)` 排空在途队列，随即 **`drop(surface)` 并释放与表面尺寸绑定的深度／中间帧缓冲**（设 `surface = None, surface_ready = false`），**完整保留 `Arc<GpuDevice>`、ECS `App` 世界、已上传的精灵／网格 GPU 纹理与脚本 VM 状态**；④ 停止请求 `window.request_redraw()`（切为 `ControlFlow::Wait` 零 CPU 空转休眠）；⑤ 输出 `MENGINE_LIFECYCLE {"event":"Suspended","pid":<pid>,"surface_dropped":true,"audio_paused":true,"rendered_frames":<n>}`。 | **严禁在 `Suspended` 后继续调用 `surface.get_current_texture()`**（会导致 `VK_ERROR_SURFACE_LOST_KHR` 或驱动崩溃）；严禁销毁 `GpuDevice` 或重置 ECS 场景状态。 |
| **3. 重返前台热恢复（`SuspendedBackground -> ActiveForeground`）** | 同一进程（`PID` 不变）**第 `>= 2` 次**收到 `ApplicationHandler::resumed(event_loop)` | ① 获取当前有效 `Arc<Window>`，在既有 `Arc<GpuDevice>` 上调用 `gpu.create_surface(window)` 绑定新 `ANativeWindow`；② 读取当前非零物理尺寸 `(W_phys, H_phys)`、窗口屏幕偏移 `window_origin: [ox, oy]` 与最新 `SafeAreaInsets`，配置 `SurfaceConfiguration` 并重建深度／中间附件；③ **将恢复首帧墙钟时间差 `dt` 强制钳制为 `0.0`**（后续运行帧稳态上限 `dt <= 0.1 s`），杜绝后台休眠数分钟后恢复瞬间物理穿模或动画跳变；④ 调用 `AudioEngine::resume_on_foreground()` 恢复音频输出；⑤ 立即执行 1 次完整布局重算与 `Presentation::render` 呈现恢复帧，输出 `MENGINE_LIFECYCLE {"event":"Resumed","pid":<pid>,"target_size":[W,H],"window_origin":[ox,oy],"frame_restored":true,"rendered_frames":<n>}`。 | 严禁重新加载启动场景覆盖玩家已交互状态（如点击计数、角色位置）；严禁重复输出第二次 `MENGINE_LAUNCH_REPORT`。 |
| **4. 系统内存紧缺（`LowMemory`）** | 收到 `ApplicationHandler::memory_warning()`（`MainEvent::LowMemory` / `onTrimMemory`） | 调用 `AudioEngine::trim_unused_clips()` 驱逐未在播放的 LRU 解码缓存，收缩 CPU 端临时顶点暂存 `Vec` 容量，输出 `MENGINE_LIFECYCLE {"event":"LowMemory",...}`。 | 严禁释放当前活动场景正在引用的 `BindlessTextureTable` / `SpriteAssets` GPU 纹理。 |
| **5. 正常退出（`Exiting`）** | 收到 `ApplicationHandler::exiting(event_loop)` | 停止脚本会话、暂停并销毁音频流、执行 `gpu.device.poll(wgpu::Maintain::Wait)` 后按逆序释放 `Surface` -> `Presentation` -> `GpuDevice`，输出 `MENGINE_LIFECYCLE {"event":"Exiting",...}`。 | 严禁调用 `std::process::abort()` 制造伪崩溃墓碑。 |

---

### 2.2 WGPU 图形后端分级选择（`Vulkan` 优先 $\to$ `GLES` 回退）、移动端限额与表面 sRGB 对齐

#### 2.2.1 `me-gpu` Android 双后端分级握手流水线

遵循 `scripts/check-arch.py` 唯一 `GpuDevice` 纪律，在 `crates/me-gpu/src/device.rs` 新增 `GpuDevice::new_for_android_surface(config, window)`，按两级优先级自动协商硬件适配器：

1. **第一优先级：`wgpu::Backends::VULKAN`（Android API 26+ 主力后端）**：
   - 创建 `Backends::VULKAN` 实例与 `Surface`，请求 `PowerPreference::HighPerformance`（`force_fallback_adapter: false`；若返回空则以 `PowerPreference::None` 重试一次，兼容无头 AVD SwiftShader Vulkan）。
   - 验证 `surface.get_capabilities(&adapter).formats` 非空，并按 §2.2.2 钳制 `Features` 与 `Limits` 请求逻辑设备。
2. **第二优先级：`wgpu::Backends::GL`（OpenGL ES 3.0+ 自动兜底后端）**：
   - 仅当第 1 步因旧机型驱动缺失 `libvulkan.so`、表面不兼容或 `request_device` 报错时触发。
   - 记录 1 条 `tracing::warn!("Android Vulkan backend unavailable ({reason}); falling back to OpenGL ES 3.0+")`，创建 `Backends::GL` 实例、表面与设备。
   - 若 `Vulkan` 与 `GL` 均无法创建兼容表面的设备，返回 `GpuError::NoAdapter` 或 `GpuError::RequestDevice`，由入口层输出结构化 `NoCompatibleGpuAdapter` / `GpuDeviceRequestFailed` 错误回执并优雅终止，严禁 `unwrap()` 崩溃。

#### 2.2.2 移动端 GPU 特性降级与内存限额钳制矩阵

| 特性 / 资源项 | 桌面 Windows 基线 | Android 移动端（Vulkan / GLES）契约 | 引擎运行时自适应机制 |
| :--- | :--- | :--- | :--- |
| `TEXTURE_COMPRESSION_BC` | 开启 BC7 / BC5 | **固定为 `false`**（移动 GPU 不支持桌面 BC 压缩） | 读取 `<project>/Library/AndroidCache` 烘焙的 `MECOOK2R` `Rgba8Srgb` / `Rgba8Unorm` 贴图 |
| `TEXTURE_BINDING_ARRAY` | 可用时开启多槽 Bindless | 按适配器实测开启；不支持非一致索引或处于 `GL` 后端时置 `false` | `BindlessTextureTable` 自动回退 `slots_per_page = 1` 按纹理页切分批次，与桌面渲染结果逐像素一致 |
| `TIMESTAMP_QUERY` & `MULTI_DRAW_INDIRECT_COUNT` | 按适配器开启 | `Vulkan` 可选探测，`GL` 后端强制关闭 | 不可用时跳过硬件时间戳 `QuerySet` 创建，使用标准实例化 `draw` / `draw_indexed` |
| `required_limits` 对齐钳制 | `8192` 2D、`512 MiB` Buffer | 以 `Limits::downlevel_webgl2_defaults().using_resolution(adapter.limits()).using_alignment(adapter.limits())` 为基底，钳制 `max_texture_dimension_2d <= 8192`、`max_storage_buffer_binding_size <= 128 MiB`、`max_buffer_size <= 256 MiB` | 严格继承移动 GPU 的 `min_uniform_buffer_offset_alignment`（如 Adreno `64`/`256` 字节对齐），杜绝 `request_device` 拒绝 |
| `SceneRenderer` `MegaBuffer` | `256 MiB` 顶点 + `128 MiB` 索引 | `cfg(target_os = "android")` 收敛为 **`64 MiB` 顶点 + `32 MiB` 索引** | 防止移动端统一内存（UMA）启动预分配峰值触发 Android `lmkd` 低内存强杀 |

#### 2.2.3 表面 sRGB 色彩空间对齐、不透明合成与交换链容错

1. **硬件 sRGB 渲染视图对齐（消除半透明 Gamma 色差）**：
   - 查询 `caps = surface.get_capabilities(&gpu.adapter)`：
     - **分支 A（原生支持 sRGB 表面，Android Vulkan 常态）**：若 `caps.formats` 包含 `Rgba8UnormSrgb` 或 `Bgra8UnormSrgb`，直接选作 `SurfaceConfiguration.format` 与 `render_format`（`view_formats = vec![]`）；
     - **分支 B（仅暴露非 sRGB 表面 `Rgba8Unorm` / `Bgra8Unorm` 且支持 `DownlevelFlags::SURFACE_VIEW_FORMATS`）**：令 `surface_format = Rgba8Unorm`，`render_format = Rgba8UnormSrgb`，配置 `view_formats = vec![render_format]`，每帧以 `render_format` 创建交换链 `TextureView`；
     - **分支 C（部分旧 GLES 驱动仅暴露 `Rgba8Unorm` 且不支持 `SURFACE_VIEW_FORMATS`）**：先渲染至缓存的同尺寸离屏 `Rgba8UnormSrgb` 颜色纹理（保证全部 2D/UI Alpha 混合在线性空间完成），帧末通过全屏 Blit 写入线性转 sRGB 编码至交换链。
   - 三分支均保证管线 `render_format == Rgba8UnormSrgb`（或 `Bgra8UnormSrgb`），使真机 `screencap -p` 与桌面 `HEADLESS_FORMAT` 在关键 ROI 上满足 **`max_channel_mae <= 4.0`**。
2. **不透明合成与帧率节流**：
   - `alpha_mode`：若 `caps.alpha_modes` 包含 `CompositeAlphaMode::Opaque` 则选 `Opaque`，否则选 `Inherit` 并强制清屏及最终帧缓冲 Alpha 通道写 `1.0`，防止 SurfaceFlinger 透出桌面壁纸。
   - `present_mode`：固定采用 **`PresentMode::Fifo`**，严格跟随系统 Choreographer VSync，严禁使用无上限 `Immediate` 导致手机发热降频。
3. **`SurfaceError` 帧级自愈规则**：
   - `SurfaceError::Timeout`：静默跳过本帧呈现，等待下一 VSync；
   - `SurfaceError::Outdated`：读取 `window.inner_size()`，非零时立即用新尺寸重调 `surface.configure`；为零时标记 `surface_ready = false` 等待 `Resized` / `Resumed`；
   - `SurfaceError::Lost`：若处于前台（`!is_suspended`），调用 `gpu.create_surface(window)` 重建并配置表面；
   - `SurfaceError::OutOfMemory`：立即停止帧循环，输出 `MENGINE_LAUNCH_REPORT` / 错误日志（`error_code: "GpuOutOfMemory"`）后有序退出。

---

### 2.3 音频后端容错（`AAudio` $\to$ `48 kHz MockBackend`）与焦点恢复契约

1. **双级自动初始化（无音频设备零崩溃）**：
   - Android API 26+ 下，`AudioEngine::new_auto()` 优先通过 `kira 0.12.6` + `cpal 0.18.2` 打开原生 `AAudio` 低延迟输出流（记录 `audio_backend = "AAudio"`）。
   - 当运行于无声卡 CI 模拟器（`emulator -no-audio`）、系统音频服务忙或权限受限时，`CpalBackend` 初始化错误被捕获并记录单条 `tracing::warn!`，自动无缝回退至 `48_000 Hz` `MockBackend`（记录 `audio_backend = "Mock"`），全部音效／混音组／快照状态机与游戏逻辑照常推进，绝不阻断首帧 `Ready`。
2. **前后台挂起与蓝牙耳机断连自愈**：
   - 收到 `Suspended` 时暂停底层音频流输出（零后台偷跑声音）；收到 `Resumed` 时恢复流输出。
   - 运行期若因蓝牙／有线耳机插拔触发 `AAudio` 流断开（Stream Error），音频后台监视器尝试以默认输出路由重建 1 次 `CpalBackend`；若重建仍失败则平滑切换至 `MockBackend` 并保留混音状态，杜绝因音频外设切换引发游戏闪退。

---

### 2.4 结构化启动／生命周期回执协议与设备端故障诊断状态契约

#### 2.4.1 Logcat 结构化回执 Schema（标签固定为 `MEnginePlayer`）

Android Player 通过 Logcat 标签 `MEnginePlayer` 输出两类机器可解析的单行前缀 JSON：

1. **启动与致命错误回执：`MENGINE_LAUNCH_REPORT <single-line JSON>`**
   - 冷启动入口立即以 `INFO` 级别输出 1 条 `"status": "Booting"` 快照；
   - 首帧 `frame 0` 成功提交呈现后（或启动／运行期发生致命错误时），以 `INFO`（`Ready`）或 `ERROR`（`Failed`）级别输出 **1 条终态 JSON**：

```rust
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum AndroidLaunchStatus {
    Booting,
    Ready,
    Failed,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AndroidBootStage {
    NativeInit,
    GpuInit,
    VfsMount,
    ManifestCheck,
    SceneRestore,
    FirstFrame,
    Running,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum AndroidErrorCode {
    VfsMountFailed,
    ManifestLoadFailed,
    AssetMissing,
    AssetIntegrityMismatch,
    SceneLoadFailed,
    ScriptInitFailed,
    NoCompatibleGpuAdapter,
    GpuDeviceRequestFailed,
    GpuOutOfMemory,
    UnhandledRustPanic,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AndroidLaunchReport {
    pub schema_version: u32,                  // 固定为 1
    pub pid: u32,                             // std::process::id()，与 adb shell pidof -s <pkg> 一致
    pub role: String,                         // 固定为 "Player"
    pub platform: String,                     // 固定为 "android"
    pub abi: String,                          // "arm64-v8a" | "x86_64"
    pub sdk_int: u32,                         // 设备运行时 API 级别 (>= 26)
    pub package_id: String,                   // 如 "com.mengine.verify.canvas2d"
    pub engine_version: String,               // "2.0.0-alpha.0"
    pub build_id: String,
    pub project_name: String,
    pub startup_scene: String,                // 如 "assets/canvas-2d-mvp/scenes/Main.mscene.bin"
    pub status: AndroidLaunchStatus,          // "Booting" | "Ready" | "Failed"
    pub boot_stage: AndroidBootStage,
    pub graphics_backend: String,             // "Vulkan" | "Gl" | "None"
    pub audio_backend: String,                // "AAudio" | "Mock" | "None"
    pub adapter_name: Option<String>,
    pub is_fallback_adapter: bool,            // 真机硬件 GPU 为 false；SwiftShader 软件渲染为 true
    pub surface_format: Option<String>,
    pub render_format: Option<String>,        // 如 "Rgba8UnormSrgb"
    pub window_origin: [i32; 2],              // ANativeWindow 在整屏物理坐标系的左上偏移 [ox, oy]
    pub target_size: [u32; 2],                // 实际渲染目标物理宽高 [W_phys, H_phys]
    pub scale_factor: f64,                    // density_dpi / 160.0
    pub safe_area_px: [f32; 4],               // [left, top, right, bottom] 物理像素
    pub rendered_frames: u64,                 // Ready 时必须 >= 1
    pub ui_click_count: u64,                  // CanvasRuntime 已触发按钮点击计数（初始 0）
    pub boot_ms: u64,
    pub error_code: Option<AndroidErrorCode>, // Ready 时严格为 null
    pub failed_asset: Option<String>,         // AssetMissing / AssetIntegrityMismatch 时指向故障 VFS 路径
    pub message: Option<String>,
}
```

2. **运行期生命周期回执：`MENGINE_LIFECYCLE <single-line JSON>`**
   - 每次发生前后台挂起恢复、屏幕旋转重配、低内存告警或正常退出时，以 `INFO` 级别输出：
   ```json
   {"event":"Suspended","pid":18432,"surface_dropped":true,"audio_paused":true,"rendered_frames":142}
   {"event":"Resumed","pid":18432,"window_origin":[0,0],"target_size":[2400,1080],"scale_factor":3.0,"safe_area_px":[96.0,0.0,0.0,48.0],"frame_restored":true,"rendered_frames":143}
   {"event":"Resized","pid":18432,"window_origin":[0,0],"target_size":[1080,2400],"scale_factor":3.0,"safe_area_px":[0.0,96.0,0.0,48.0],"rendered_frames":144}
   ```

#### 2.4.2 10 类标准 `AndroidErrorCode` 故障边界与零 Native Tombstone 保护

| `error_code` | 触发阶段 | 精确触发条件 | 设备端可视化反馈与进程收口行为 |
| :--- | :--- | :--- | :--- |
| `VfsMountFailed` | `vfs_mount` | `AAssetManager` 指针为空或 `asset-index.ron` 缺失／RON 解析失败 | 输出 `ERROR` 级 `MENGINE_LAUNCH_REPORT`，弹出原生 `AlertDialog`（或渲染诊断页），零崩溃保持窗口可读 |
| `ManifestLoadFailed` | `manifest_check` | `meproject.ron` 或 `build-manifest.ron` 缺失、损坏或 `schema_version` 不兼容 | 同上，`failed_asset` 记录对应清单路径 |
| `AssetMissing` | `manifest_check` / `scene_restore` | 启动场景 `.mscene.bin`、必需字体或活跃引用 `.mcook` 在 APK 内缺失（对应 `AND-06a`） | `failed_asset` 精确指向缺失 VFS 路径（如 `"assets/canvas-2d-mvp/scenes/Main.mscene.bin"`），渲染深灰红条诊断页 |
| `AssetIntegrityMismatch` | `manifest_check` / `scene_restore` | 打包资产实际字节长度或 `BLAKE3` 摘要与 `asset-index.ron` 不一致，或 `MECOOK2R` 魔数损坏（对应 `AND-06b`） | `failed_asset` 指向被篡改路径，`message` 含期望／实际摘要前缀，渲染诊断页 |
| `SceneLoadFailed` | `scene_restore` | `.mscene.bin` 二进制反序列化失败、未知场景魔数或启动预检（如无效骨架／缺失图集）拒绝 | `message` 含具体预检拒绝原因，渲染诊断页 |
| `ScriptInitFailed` | `scene_restore` | 全局入口脚本或组件首轮初始化抛出阻断级未捕获异常 | `message` 含脚本路径与堆栈摘要，渲染诊断页 |
| `NoCompatibleGpuAdapter` | `gpu_init` | `Vulkan` 与 `GL` 双后端均未找到兼容当前 `ANativeWindow` 的图形适配器 | 输出 `MENGINE_LAUNCH_REPORT`，通过 JNI 调用 `MEngineActivity.showFatalErrorDialog` 展示中文排障提示 |
| `GpuDeviceRequestFailed` | `gpu_init` | `adapter.request_device` 失败或基础着色器管线编译报错 | 同上，`message` 含底层驱动错误描述 |
| `GpuOutOfMemory` | `first_frame` / `running` | GPU 显存／统一内存分配耗尽触发 `SurfaceError::OutOfMemory` 或 `wgpu::Error::OutOfMemory` | 输出 `Failed` 回执，释放 GPU 资源并调用 `event_loop.exit()` 有序退出 |
| `UnhandledRustPanic` | 全阶段兜底 | `android_main` 外层 `std::panic::catch_unwind` 捕获到未预期的内部 `panic!` | Panic Hook 提取位置与载荷写入 `MENGINE_LAUNCH_REPORT`（`status: "Failed"`, `error_code: "UnhandledRustPanic"`），**严禁让栈展开跨越 C FFI 边界触发 `SIGABRT` Native Tombstone** |

---

## 3. 移动端触摸输入保序映射、屏幕方向与动态旋转、刘海安全区及软键盘／返回键契约

### 3.1 模块边界与平台事件扩展契约

移动端输入与安全区遵循 `scripts/check-arch.py` 分层隔离，零 ECS 与零 `serde_json` 污染底层：

| Crate | 新增或扩展模块（单文件 `<= 280` 行） | 核心职责边界 |
| :--- | :--- | :--- |
| `me-platform` | `src/touch.rs`、`src/safe_area.rs`、`src/input.rs`、`src/window.rs` | 定义纯数据结构 `TouchPhase`、`TouchPoint`、`PrimaryTouchTracker`、`SafeAreaInsets`；扩展 `InputState` 多点触控顺序表与 `PlatformEvent` 移动端变体。 |
| `me-scene` | `src/safe_area.rs`、`src/canvas.rs` | 提供可选组件 `UiSafeArea { enabled, left, top, right, bottom }`（`#[serde(default)]`，旧场景零迁移差异）。 |
| `me-ui` | `src/safe_area_math.rs` | 提供无 ECS 的安全区物理像素转 Y-up 逻辑矩形、归一化锚点与 HiDPI 触摸防抖拖拽阈值纯数学函数。 |
| `me-ui-bridge` | `src/canvas.rs`、`src/touch_router.rs`、`src/canvas_replay.rs` | 在布局阶段 I 套用 `SafeAreaInsets`；提供 `cancel_pointer` 取消通路与单主指路由状态机；扩展无头回放脚本支持触摸、安全区与返回键指令。 |
| `me-script` | `src/host_api/mobile_input.rs` | 零 `serde_json` 暴露 `ME.input.getTouches*`、`ME.window.getSafeArea*` 及 `ME.input.consumeSystemBack()`。 |
| `me-android-player` | `src/runner.rs`、`src/jni_bridge.rs` | 接入 `AndroidApp` 软键盘控制、纯 SDK `MEngineActivity` Insets 采集、旋转四步重排与五级返回键分发。 |

`me-platform::PlatformEvent` 增量扩展四类移动端事件：
- `PlatformEvent::Touch { window: WindowId, id: u64, phase: TouchPhase, position: Vec2, force: f32 }`（`position` 为 `ANativeWindow` 左上角原点的物理像素坐标，`force` 钳制至 `[0.0, 1.0]`）；
- `PlatformEvent::SafeAreaChanged { window: WindowId, insets: SafeAreaInsets }`（四边物理像素内缩量 `left, top, right, bottom`）；
- `PlatformEvent::ImeInsetsChanged { window: WindowId, bottom_px: f32 }`（软键盘底部遮挡物理像素高度）；
- `PlatformEvent::SystemBack { window: WindowId }`（单次确认触发的系统返回脉冲）。

---

### 3.2 多指触摸保序映射、单主指锁定与取消手势防护

#### 3.2.1 触点数据结构与多指顺序表（`InputState::touches`）

`me-platform::InputState` 维护容量上限 `MAX_ACTIVE_TOUCHES = 10` 的保序切片（按手指按下先后稳定排列，桌面无触摸时返回 `&[]`）：

```rust
pub const MAX_ACTIVE_TOUCHES: usize = 10;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TouchPoint {
    pub id: u64,
    pub phase: TouchPhase, // Started | Moved | Stationary | Ended | Cancelled
    pub position: Vec2,
    pub delta: Vec2,
    pub start_position: Vec2,
    pub force: f32,
    pub is_primary: bool,
    pub consumed_by_ui: bool,
}
```

1. **非有限坐标与超限过滤**：非有限浮点坐标丢弃并记去重诊断 `NonFiniteTouchCoordinate`；活动触点已满 `10` 时忽略新 `Started` 并记 `TouchCapacityExceeded`。
2. **帧首推进（`begin_frame`）**：清理上一帧处于 `Ended` 或 `Cancelled` 的触点；存活触点置 `phase = Stationary`、`delta = Vec2::ZERO`。
3. **脚本只读接口（`@mengine/sdk`）**：暴露 `getTouchCount(): number`、`getTouches(): ReadonlyArray<TouchSnapshot>` 与 `getTouchById(id: number): TouchSnapshot | null`，支撑左屏虚拟摇杆 + 右屏技能多指并发及双指捏合缩放。

#### 3.2.2 单主指 UI 路由状态机（Primary Finger Lock）与防误触铁律

移动端无鼠标悬停（Hover）。`me-ui-bridge::PrimaryTouchTracker` 维护 `active_primary_touch_id: Option<u64>`，执行以下确定性路由规则：

```mermaid
flowchart TD
    Idle["Idle (active_primary_touch_id = None)"]
    Locked["PrimaryLocked (active_primary_touch_id = Some(id))"]
    Idle -- "首个 Started(id, pos): 锁定主指 -> 同帧先 PointerMoved(pos) 后 MouseLeft Pressed" --> Locked
    Locked -- "id == primary 且 Moved(pos): 注入 PointerMoved(pos), 驱动 ScrollRect / UiSlider" --> Locked
    Locked -- "id != primary (副指 2..10): 仅更新 InputState::touches(), 严禁改动 Canvas 光标" --> Locked
    Locked -- "id == primary 且 Ended(pos): 同帧先 PointerMoved(pos) 后 MouseLeft Released -> 解锁" --> Idle
    Locked -- "id == primary 且 Cancelled / 窗口失焦 / Suspended: 注入 PointerCancel -> 回滚按压 -> 解锁" --> Idle
```

1. **按下同帧保序注入**：空闲态收到 `Started(id, pos)` 时锁定主指，**同帧第 1 步先注入 `PointerMoved(pos)` 刷新命中节点，第 2 步再注入 `MouseButton::Left` 按下**（且**严禁同时订阅 Android 合成鼠标事件导致单次点击被派发两次**）。命中 `effective_blocks_raycasts == true` 节点时设 `consumed_by_ui = true`，屏蔽 L4 游戏动作 `Mouse(Left)` 触发。
2. **HiDPI 防抖拖拽阈值**：`ScrollRect` 触摸接管阈值按窗口 `scale_factor` 线性缩放：$d_{\text{eff}} = \text{drag\_threshold\_px} \times \max(1.0,\; \text{scale\_factor})$（如 `scale_factor = 1.0` 为 `6.0 px`，`480 dpi / scale_factor = 3.0` 真机为 `18.0 px`），消除手指点按微抖误取消。位移 $\ge d_{\text{eff}}$ 时 `ScrollRect` 接管拖拽并取消子按钮按压候选。
3. **滑出与系统手势取消防误触（`Cancelled` / 滑出热区）**：
   - 主指按下按钮后滑出按钮包围盒再抬起（对应 `AND-03` 滑出测试）：`Ended` 注入新位置 `PointerMoved(out_pos)` 后释放左键，因释放点不在原捕获按钮热区内，按钮退回 `Normal` 态且 **`onClick` 触发 `0` 次**。
   - 收到 `TouchPhase::Cancelled`（对应 `AMOTION_EVENT_ACTION_CANCEL`，如边缘返回手势抢占、三指截屏、下拉通知栏）或窗口 `Focused(false)` / `Suspended`：桥接层注入 `CanvasEvent::PointerCancel`，**严禁伪造 `MouseButton::Left` 释放事件**；捕获中的 `UiButton` 退回 `Normal`（`onClick` 增加 `0`），拖拽中的 `UiSlider` 回退至按下前快照值 `drag_start_value`，拖拽中的 `ScrollRect` 惯性速度归零，L4 按住动作同帧产出 `ActionPhase::Canceled`。
4. **多指防篡位铁律**：副指（`id != primary`）仅更新 `InputState::touches()`；即便主指先抬起使锁归 `None`，仍在屏幕上的旧副指在后续移动／抬起时**严禁中途晋升为主指**，仅新按下的 `Started` 可锁定新主指。

---

### 3.3 屏幕方向配置与动态旋转四步原子重排流水线

#### 3.3.1 免销毁 `AndroidManifest.xml` 契约

`me-cli` 生成 `<activity android:name="com.mengine.player.MEngineActivity">` 时，按 `AndroidSettings.ron` 映射 `Landscape -> "sensorLandscape"`、`Portrait -> "sensorPortrait"`、`AutoRotate -> "fullUser"`，并**固定写入 8 项防销毁 `configChanges`**：

```xml
<activity
    android:name="com.mengine.player.MEngineActivity"
    android:screenOrientation="sensorLandscape"
    android:configChanges="orientation|screenSize|smallestScreenSize|screenLayout|density|keyboard|keyboardHidden|uiMode"
    android:windowSoftInputMode="adjustNothing"
    android:exported="true">
    <meta-data android:name="android.app.lib_name" android:value="me_android_player" />
    <intent-filter>
        <action android:name="android.intent.action.MAIN" />
        <category android:name="android.intent.category.LAUNCHER" />
    </intent-filter>
</activity>
```

配置上述属性后，横竖屏动态旋转、正反横屏 180° 翻转、折叠屏开合及系统深浅色切换均**不会销毁重建 Activity，`PID` 全程不变，ECS 世界与 GPU 纹理零丢失**。针对 `winit 0.30.13` 在每次 `ConfigChanged` 无条件发送 `ScaleFactorChanged` 的特性，当 `|new_scale - last_scale_factor| <= 1e-6` 且物理宽高未变时跳过冗余重算。

#### 3.3.2 旋转当帧四步原子重排流水线

收到 `ScaleFactorChanged` 或 `Resized(W_phys, H_phys)` 当帧，在解析后续触摸命中与执行渲染**之前**，严格按序执行以下四步：

1. **步骤 1（零面积过滤与在途取消）**：若 `W_phys == 0 || H_phys == 0`，设 `surface_ready = false`，调用 `cancel_pointer` 取消在途触摸并跳过本帧 `surface.configure` 与渲染（严禁以 `0` 宽高调用 `wgpu`）。
2. **步骤 2（表面与中间附件同步重建）**：以非零 `(W_phys, H_phys)` 执行 `surface.configure(&gpu.device, &config)`，并同帧重建全部依赖目标尺寸的 3D 深度缓冲、后处理／2D 光照中间纹理与离屏捕获纹理。
3. **步骤 3（相机投影与像素相机重算）**：更新活动正交／透视相机视口 `[0, 0, W_phys, H_phys]`、宽高比 `aspect = W_phys / H_phys` 及投影／逆投影矩阵；若启用 `PixelPerfectCamera`，重算新整数倍率 $k$ 与裁剪视口。
4. **步骤 4（安全区写入与 `CanvasScaler` 四阶段重排）**：写入新方向 `SafeAreaInsets`，求解新画布逻辑尺寸 $(L_w, L_h)$，立即运行 `CanvasRuntime::layout_frame` 四阶段求解与裁剪链重建，并输出 `MENGINE_LIFECYCLE {"event":"Resized","target_size":[W_phys,H_phys],...}`。后续排队触摸立即按旋转后的新几何精确命中。

---

### 3.4 纯 SDK 沉浸式全屏与异形屏刘海／手势条安全区（`SafeAreaInsets`）

#### 3.4.1 纯 Android SDK 沉浸式全屏与防抖安全区采集（零 AndroidX 依赖）

生成的 `MEngineActivity.java`（`<= 95` 行，仅调用 `android.view.*` 标准 SDK API，零外部 Maven 依赖）在 `onCreate`、`onResume` 与 `onWindowFocusChanged(true)` 执行：
1. **延伸铺满短边挖孔区**：在 `Build.VERSION.SDK_INT >= 28` 设置 `window.getAttributes().layoutInDisplayCutoutMode = WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_SHORT_EDGES`；在 `SDK_INT >= 30` 调用 `window.setDecorFitsSystemWindows(false)` 与 `WindowInsetsController` 隐藏状态栏和导航栏（`BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE`），在 `SDK_INT 26..=29` 回退 `SYSTEM_UI_FLAG_IMMERSIVE_STICKY | SYSTEM_UI_FLAG_LAYOUT_FULLSCREEN | SYSTEM_UI_FLAG_LAYOUT_HIDE_NAVIGATION | SYSTEM_UI_FLAG_FULLSCREEN | SYSTEM_UI_FLAG_HIDE_NAVIGATION`。
2. **防跳动安全区采集公式**：通过 `decorView.setOnApplyWindowInsetsListener` 读取物理挖孔（`DisplayCutout.getSafeInset*`，API 28+）与强制系统手势区（`WindowInsets.getMandatorySystemGestureInsets()`，API 29+），按四边取最大值：
   $$\text{insets\_px}_e = \max\big(\text{cutout}_e,\; \text{mandatoryGesture}_e,\; 0\big), \quad e \in \{\text{left}, \text{top}, \text{right}, \text{bottom}\}$$
   **严禁**将边缘轻扫临时浮出的半透明状态栏计入 `SafeAreaInsets`，防止玩家查看时间电量时引发 HUD 跳动。

#### 3.4.2 普通背景铺满与 `UiSafeArea` 容器 Y-up 闭式公式

设渲染表面物理宽高为 $(W_{\text{phys}}, H_{\text{phys}})$，目标画布经 `CanvasScaler` 求得有效缩放因子 $s > 0$，根画布逻辑宽高为 $(L_w, L_h) = (W_{\text{phys}} / s,\; H_{\text{phys}} / s)$：
1. **无 `UiSafeArea` 的普通全屏背景**：直接使用根画布完整逻辑框 $[0, L_w] \times [0, L_h]$，映射至物理像素 $[0, W_{\text{phys}}] \times [0, H_{\text{phys}}]$，延伸铺满挖孔区与手势条下方，零黑边裁切。
2. **挂载 `UiSafeArea` 的 HUD 容器**：按组件四边布尔开关取生效物理内缩 $(l, t, r, b)$。因引擎 Canvas 局部坐标系为 **Y 轴向上（左下 `(0, 0)`，右上 `(L_w, L_h)`）**，阶段 I 求解矩形闭式解为：
   $$x_{\min} = \frac{l}{s}, \quad x_{\max} = L_w - \frac{r}{s}, \quad y_{\min} = \frac{b}{s}, \quad y_{\max} = L_h - \frac{t}{s}$$
   映射回左上原点目标物理像素空间后精确落在 $[l,\; W_{\text{phys}} - r] \times [t,\; H_{\text{phys}} - b]$ 内，使四角按钮、血条与虚拟摇杆自动避开挖孔和手势条。`ME.window` 同步暴露 `getSafeAreaInsetsPx()`、`getSafeAreaInsetsLogical(canvasId?)`、`getSafeAreaRectPx()` 与 `getImeBottomInsetPx()`。

---

### 3.5 移动端软键盘（IME）与系统返回键五级路由契约

#### 3.5.1 `UiInputField` 软键盘唤起、组合／提交转发与强制收起

1. **聚焦唤起**：主指有效点击 `interactable && !read_only` 的 `UiInputField` 时，通过 JNI 配置输入类型与 **`IME_FLAG_NO_EXTRACT_UI | IME_FLAG_NO_FULLSCREEN`**（禁止横屏弹出遮挡画面的原生白底全屏编辑框），随即调用 **`AndroidApp::show_soft_input(true)`**。
2. **组合、提交与退格去重**：`InputConnection.setComposingText` 映射为 `ImePreedit`（开启 L2 键盘动作屏蔽）；`commitText` 按 Unicode `char` 标量计数的 `character_limit` 截断写入 `UiInputField.text`；`deleteSurroundingText(n, 0)` 转为 `n` 次 UTF-8 字符退格并丢弃同批次合成 `Keycode::Del`，杜绝单次退格双删。
3. **失焦强制收起**：点击软键盘完成键（单行提交）、点击输入框外部、触发系统返回、切场景或进入 `Suspended` 时，丢弃未提交 `preedit`、保留已提交 `text`，并立即调用 **`AndroidApp::hide_soft_input(false)`**（`flags = 0` 强制收起，规避 `winit` 默认 `hide_soft_input(true)` 无法收起显式键盘的缺陷）。

#### 3.5.2 Android 系统返回键与边缘返回手势五级消费瀑布

平台层统一识别 `Keycode::Back`（`NativeKeyCode::Android(4)` / `NamedKey::BrowserBack` 抬起确认）与 Android 13+ `OnBackPressedCallback` 回调生成单次 `PlatformEvent::SystemBack`（边缘内滑中途滑回放弃仅触发 `TouchPhase::Cancelled` 清除边缘按钮按压，不生成 `SystemBack`）。当帧自顶向下按五级优先级路由，首层命中即终止：

| 优先级 | 活跃状态判定 | 执行动作与消费结果 |
| :-: | :--- | :--- |
| **P1** | 软键盘展开或存在聚焦 `UiInputField` | 丢弃未提交 `preedit`，保留已提交 `text`，退出文本焦点并调 `hide_soft_input(false)`，**已消费**。 |
| **P2** | 按键重绑处于监听态（`RebindSession::Listening`） | 取消重绑监听（保留原绑定不变），**已消费**。 |
| **P3** | 存在展开的顶层瞬态浮层（如 `UiDropdown` 列表） | 收起浮层并将焦点归还触发器本体，**已消费**。 |
| **P4** | Canvas `NavigateCancel`、启用动作组 `Key(Escape)`（如 `"UI/Pause"`）或脚本 `ME.input.consumeSystemBack()` 响应 | 触发对应 UI 取消／暂停弹窗开关，**已消费**。 |
| **P5** | 主界面根态未消费兜底 | 按 `AndroidSettings.ron` `back_behavior` 执行：`MoveTaskToBack`（**默认**，调 `Activity.moveTaskToBack(true)` 退后台热待命）；`ExitApplication`（有序退出）；`Disabled`（忽略，交由游戏内确认弹窗处理）。 |

#### 3.5.3 桌面后台无头事件回放覆盖（`M01–M12`）

`me-player --canvas-event-script` 增量支持 `TouchStart(id,x,y)`、`TouchMove(id,x,y)`、`TouchEnd(id,x,y)`、`TouchCancel(id,x,y)`、`ScaleFactor(s)`、`SafeArea(l,t,r,b)` 与 `SystemBack` 七类确定性回放指令，在无真机的主机 CI 中 100% 覆盖：安全区内缩几何（`M01`）、单主指点击与多指隔离防篡位（`M02–M05`）、HiDPI `18 px` 防抖点击与超阈值滚动接管（`M06–M07`）、`TouchCancel` 按钮零误触与滑块回滚（`M08`）、`2560×1440 -> 1440×2560` 四步旋转重排（`M09`）、中文 IME `character_limit` 截断（`M10`）以及 P1–P5 返回键五级瀑布（`M11–M12`）。

---

## 4. 测试设备（真机／模拟器）ADB 验收命令序列、定量预期真值表与旧桌面／Web 构建回归规程

本章全部临时构建产物、APK 与抓帧图像统一写入 `tmp/docs-artifacts/testing-batches/android-player-build/`，并在脚本 `finally` 块自动清理大体积目录，严禁向 `docs/` 或 `assets/` 写入任何截图、APK 或诊断 JSON。

### 4.1 最小验收夹具、双环境准入探测与无设备诚实登记规则

#### 4.1.1 最小验收夹具与标准测试标识符

验证流程严禁对整仓执行打包，统一在临时目录组装 `< 500 KB` 的最小夹具工程 `<tmp_root>/fixture-project/`：
1. 复制权威样例 `assets/canvas-2d-mvp/**`（含 `Main.mscene.ron`、4 张贴图及全部配对 `.meta`，保持既有 `AssetGuid` 不变）；
2. 写入 `meproject.ron`（`schema_version: 1, name: "Canvas2DMvpAndroidVerify", engine_version: "2.0.0-alpha.0", startup_scene: "assets/canvas-2d-mvp/scenes/Main.mscene.ron", script_entry: ""`）；
3. 构建时显式传入 `--package-id com.mengine.verify.canvas2d`，对应标准包名 `<pkg> = com.mengine.verify.canvas2d`，标准启动组件 `<comp> = com.mengine.verify.canvas2d/com.mengine.player.MEngineActivity`，APK 内启动场景条目固定为 `assets/mengine/assets/canvas-2d-mvp/scenes/Main.mscene.bin`。

#### 4.1.2 真机／无头模拟器准入探测命令与无设备诚实边界

```powershell
# 1. 启动 ADB 守护进程并枚举在线设备
adb start-server
adb devices -l

# 2. 对状态列精确为 "device" 的 <serial> 核验 ABI、SDK API 级别 (>= 26)、启动完成标志与物理分辨率
adb -s <serial> shell getprop ro.product.cpu.abi
adb -s <serial> shell getprop ro.build.version.sdk
adb -s <serial> shell getprop sys.boot_completed
adb -s <serial> shell wm size
```

- **准入硬条件**：`adb devices -l` 状态精确为 `device`；真机 `ro.product.cpu.abi == "arm64-v8a"`（无头 AVD 允许 `x86_64` 且启动必须带 `-no-window -no-audio -no-boot-anim -no-snapshot-save`）；`ro.build.version.sdk >= 26`；`sys.boot_completed == "1"` 且屏幕已解锁。
- **主机无连接设备时的诚信交付红线**：当主机无已授权 Android 设备且无可用无头 AVD 时，验证器仅执行主机侧离线静态校验（`AND-01` 构建／签名／`0x4000` ELF 段对齐）与主机跨端回归（`AND-06B` 桌面默认／`windows`／`web-wasm` 构建运行与架构门禁），并将设备运行态步骤（`AND-01_Install`、`AND-02 ~ AND-05`、`AND-06A`）在 `verification-receipt.json` 中如实标记为 `"status": "PendingDevice", "skip_reason": "NoAuthorizedAdbDevice"`。**严禁伪造真机通过记录，严禁用桌面离屏截图冒充 `adb exec-out screencap -p`**。

---

### 4.2 任意物理分辨率下 `ScaleWithScreenSize` 闭式触控坐标与像素真值

依据 `assets/canvas-2d-mvp/scenes/Main.mscene.ron`（正交相机 `orthographic_size = 5.0`；`HUD_Canvas` 参考分辨率 `1920×1080`、`match = 0.5`；底部换层按钮 `BottomCenter_SwapBtn` 锚点 `(0.5, 0.0)`、偏移 `(0, 48)`、尺寸 `(320, 68)`），令当前渲染视口物理宽高为 $(W_{\text{phys}}, H_{\text{phys}})$，定义 `720p` 归一化比例因子 $k_{720} = \sqrt{(W_{\text{phys}} / 1280) \cdot (H_{\text{phys}} / 720)} \equiv \frac{3}{2} s_{\text{eff}}$：

1. **底部主按钮点击中心闭式解**（若 `MENGINE_LAUNCH_REPORT.window_origin` 为 `[ox, oy]`，注入 `adb shell input tap` 时加上偏移 `(ox, oy)`）：
   $$\text{tap}_x = \text{round}(0.5 \cdot W_{\text{phys}}), \quad y_0 = \text{round}\!\left(H_{\text{phys}} - \frac{232}{3} k_{720}\right), \quad y_1 = \text{round}\!\left(H_{\text{phys}} - 32 k_{720}\right), \quad \text{tap}_y = \text{round}\!\left(\frac{y_0 + y_1}{2}\right)$$
2. **精灵重叠采样点闭式解**（点击前 `ui_click_count == 0` 为英雄青蓝色 `RGB(6, 182, 212)`；点击 1 次后 `ui_click_count == 1` 翻转为木箱琥珀色 `RGB(245, 158, 11)`；点击 2 次后翻回青蓝色）：
   $$\text{ov}_x = \text{round}\!\left(0.5 \cdot W_{\text{phys}} - \frac{15}{720} H_{\text{phys}}\right), \quad \text{ov}_y = \text{round}\!\left(0.5 \cdot H_{\text{phys}} + \frac{7}{720} H_{\text{phys}}\right)$$

| 物理分辨率 `(W_phys × H_phys)` | 典型设备形态 | $s_{\text{eff}}$ / $k_{720}$ | 主按钮中心 `(tap_x, tap_y)` 与按钮框 | 重叠采样点 `(ov_x, ov_y)` | 左上计数文本 ROI |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **`1280 × 720`** | 720p 横屏基线 | `0.666667` / `1.000000` | `(640, 666)` `[533, 643]..[747, 688]` | `(625, 367)` | `[32, 53]..[317, 77]` |
| **`1920 × 1080`** | 1080p 16:9 横屏 | `1.000000` / `1.500000` | `(960, 998)` `[800, 964]..[1120, 1032]` | `(938, 550)` | `[48, 80]..[476, 116]` |
| **`2400 × 1080`** | 20:9 全面屏真机横屏 | `1.118034` / `1.677051` | `(1200, 988)` `[1021, 950]..[1379, 1026]` | `(1178, 550)` | `[54, 89]..[532, 130]` |
| **`720 × 1280`** | 720p 竖屏旋转态 | `0.666667` / `1.000000` | `(360, 1226)` `[253, 1203]..[467, 1248]` | `(333, 652)` | `[32, 53]..[317, 77]` |
| **`1080 × 2400`** | 20:9 真机竖屏旋转态 | `1.118034` / `1.677051` | `(540, 2308)` `[361, 2270]..[719, 2346]` | `(490, 1223)` | `[54, 89]..[532, 130]` |

---

### 4.3 六大核心验收场景（`AND-01 ~ AND-06`）ADB 命令序列与定量预期真值

#### 4.3.1 `AND-01`：APK 构建、V1+V2 签名核验、16 KB 页对齐与设备覆盖安装

```powershell
# 1. 构建可安装调试 APK（含模拟器时传 --abi arm64-v8a,x86_64）
me-cli build <proj> --target android-apk --out <apk_out> --debug --package-id com.mengine.verify.canvas2d

# 2. 核验 16 KB zipalign 与 V1 + V2 双签名方案
zipalign -c -P 16 -v 4 <apk>
apksigner verify --verbose <apk>

# 3. 核验 lib/arm64-v8a/libme_android_player.so 的 ELF PT_LOAD 段对齐值
llvm-readelf -lW <extracted_libme_android_player.so>

# 4. 覆盖安装至测试设备
adb -s <serial> install -r -t <apk>
```

- **定量预期**：① CLI 退出码 `== 0`，`<apk_out>` 仅产出 `<app_slug>-debug.apk`（`> 1 MiB`）与 `mengine-android-manifest.json`；② `zipalign -c -P 16` 退出码 `== 0`；`apksigner verify --verbose` 退出码 `== 0` 且同时输出 `Verified using v1 scheme (JAR signing): true` 与 `Verified using v2 scheme (APK Signature Scheme v2): true`；③ `lib/arm64-v8a/libme_android_player.so` 存在，`e_machine == EM_AARCH64 (183)`，**全部 `PT_LOAD` 段满足 `p_align == 0x4000`（`16384`）** 且 ZIP 数据偏移 `% 16384 == 0`；④ `adb install -r -t` 退出码 `== 0` 并输出独立行 `Success`。

#### 4.3.2 `AND-02`：冷启动、Logcat `Ready` 握手与首帧 `screencap` 像素真值

```powershell
# 1. 清空日志并终止旧进程，执行纯粹冷启动
adb -s <serial> logcat -c
adb -s <serial> shell am force-stop com.mengine.verify.canvas2d
adb -s <serial> shell am start -W -n com.mengine.verify.canvas2d/com.mengine.player.MEngineActivity

# 2. 5.0 s 超时内捕获 MENGINE_LAUNCH_REPORT 并记录初始进程号 PID_0
adb -s <serial> logcat -d -s MEnginePlayer:I DEBUG:F AndroidRuntime:E *:S
adb -s <serial> shell pidof -s com.mengine.verify.canvas2d

# 3. 收到 Ready 后等待 150 ms，二进制无损抓取首帧 PNG 并生成同尺寸桌面基准帧
adb -s <serial> exec-out screencap -p > <tmp>/frame_initial.png
me-player --project <proj> --scene assets/canvas-2d-mvp/scenes/Main.mscene.ron `
  --width <W_phys> --height <H_phys> --frames 0 --headless-capture <tmp>/ref_initial.png
```

- **定量预期**：① `am start -W` 输出 `Status: ok`；② `<= 5.0 s` 内输出唯一终态 `MENGINE_LAUNCH_REPORT`：`status == "Ready"`、`error_code == null`、`platform == "android"`、`pid == PID_0 > 0`、`rendered_frames >= 1`（真机 `is_fallback_adapter == false`）；③ `frame_initial.png` 平均亮度 `15.0 < mean_luma < 240.0`，全图洋红缺图色块（`R >= 250 && G <= 5 && B >= 250`）像素数 `== 0`；④ 重叠点 `(ov_x, ov_y)` 匹配青蓝色 `RGB(6, 182, 212) ± 4`，且棋盘背景、精灵重叠区与底部按钮三处 ROI 相对 `ref_initial.png` 的单通道平均绝对误差最大值满足 **`max_channel_mae <= 4.0`**。

#### 4.3.3 `AND-03`：屏幕触摸命中响应与滑出取消防误触

```powershell
# 1. 点击闭式计算所得的主按钮中心 (tap_x, tap_y)
adb -s <serial> shell input tap <tap_x> <tap_y>
Start-Sleep -Milliseconds 300
adb -s <serial> exec-out screencap -p > <tmp>/frame_after_tap.png

# 2. 取消防误触：在按钮中心按下并向上滑出按钮框至屏幕中部释放
adb -s <serial> shell input swipe <tap_x> <tap_y> <tap_x> <half_h_phys> 250
Start-Sleep -Milliseconds 300
adb -s <serial> exec-out screencap -p > <tmp>/frame_after_cancel_swipe.png
adb -s <serial> shell pidof -s com.mengine.verify.canvas2d
```

- **定量预期**：① 点击后 `frame_after_tap.png` 与 `frame_initial.png` 在 `(ov_x, ov_y)` 周围 `17×17` 重叠 ROI 满足 **`mean_abs_diff >= 20.0`**，重叠中心翻转为琥珀色 `RGB(245, 158, 11) ± 4`，左上计数文本变化像素数 `>= 40`（证实单次精确触发、零 Touch+Mouse 双击翻转缺陷）；② 滑出释放后 `frame_after_cancel_swipe.png` 与 `frame_after_tap.png` 在重叠区与文本区满足 **`mean_abs_diff <= 1.0`**（状态未误变）；③ `pidof` 严格等于 `PID_0`。

#### 4.3.4 `AND-04`：Home 切后台挂起与重返前台 Surface 免重启恢复

```powershell
# 1. 发送 Home 键压入后台挂起，等待 1.5 s 核对日志与进程驻留
adb -s <serial> logcat -c
adb -s <serial> shell input keyevent KEYCODE_HOME
Start-Sleep -Milliseconds 1500
adb -s <serial> logcat -d -s MEnginePlayer:I DEBUG:F AndroidRuntime:E *:S
adb -s <serial> shell pidof -s com.mengine.verify.canvas2d

# 2. 不带 -S 唤回前台，等待 1.0 s 核对 Surface 重建恢复帧与二次点击
adb -s <serial> logcat -c
adb -s <serial> shell am start -W -n com.mengine.verify.canvas2d/com.mengine.player.MEngineActivity
Start-Sleep -Milliseconds 1000
adb -s <serial> logcat -d -s MEnginePlayer:I DEBUG:F AndroidRuntime:E *:S
adb -s <serial> shell pidof -s com.mengine.verify.canvas2d
adb -s <serial> exec-out screencap -p > <tmp>/frame_after_resume.png

adb -s <serial> shell input tap <tap_x> <tap_y>
Start-Sleep -Milliseconds 300
adb -s <serial> exec-out screencap -p > <tmp>/frame_after_resume_tap.png
```

- **定量预期**：① Home 后输出 `MENGINE_LIFECYCLE {"event":"Suspended","surface_dropped":true,...}`，零 `VK_ERROR_SURFACE_LOST_KHR`；② 唤回前台输出 `MENGINE_LIFECYCLE {"event":"Resumed","frame_restored":true,...}`，**全程 `pidof` 严格等于初始 `PID_0`**（零重启、零崩溃、零 ANR）；③ `frame_after_resume.png` 完整保留挂起前状态（琥珀色木箱在前，`ui_click_count == 1`），与 `frame_after_tap.png` 对比满足 **`mean_abs_diff <= 1.0`**；④ 恢复后再次点击按钮，重叠区再次翻转回青蓝色 `RGB(6, 182, 212) ± 4`（`mean_abs_diff >= 20.0`）。

#### 4.3.5 `AND-05`：横竖屏动态旋转免重启重排与系统设置还原

> [!NOTE]
> 执行 `AND-05` 时，夹具工程配置 `screen_orientation: AutoRotate`（或通过命令行覆盖方向策略），并在 `try ... finally` 中无条件备份还原设备 `accelerometer_rotation` 与 `user_rotation`。

```powershell
$origAccel = (adb -s <serial> shell settings get system accelerometer_rotation).Trim()
$origRot   = (adb -s <serial> shell settings get system user_rotation).Trim()
try {
    adb -s <serial> shell settings put system accelerometer_rotation 0
    adb -s <serial> shell settings put system user_rotation 1
    Start-Sleep -Milliseconds 1000
    adb -s <serial> exec-out screencap -p > <tmp>/frame_rot_landscape.png

    adb -s <serial> logcat -c
    adb -s <serial> shell settings put system user_rotation 0
    Start-Sleep -Milliseconds 1000
    adb -s <serial> logcat -d -s MEnginePlayer:I *:S
    adb -s <serial> shell pidof -s com.mengine.verify.canvas2d
    adb -s <serial> exec-out screencap -p > <tmp>/frame_rot_portrait.png

    adb -s <serial> shell input tap <tap_x_p> <tap_y_p>
    Start-Sleep -Milliseconds 300
    adb -s <serial> exec-out screencap -p > <tmp>/frame_rot_portrait_tap.png
}
finally {
    adb -s <serial> shell settings put system user_rotation $origRot
    adb -s <serial> shell settings put system accelerometer_rotation $origAccel
}
```

- **定量预期**：① 全程 `pidof == PID_0`；Logcat 输出 `MENGINE_LIFECYCLE {"event":"Resized","target_size":[W_port,H_port],...}`；② 抓帧宽高精确翻转 `(W_port, H_port) == (H_land, W_land)`，与同宽高桌面离屏基准帧在三处 ROI 对比满足 `max_channel_mae <= 4.0`；③ 竖屏新坐标 `(tap_x_p, tap_y_p)` 点击后重叠点产生翻转（`mean_abs_diff >= 20.0`）；④ 退出后设备旋转设置与备份值完全一致。

#### 4.3.6 `AND-06`：损坏资产故障注入诊断 + 旧桌面 Windows／WebGPU 零回归

```powershell
# === Part A: Android 资产故障包诊断（重执行 16 KB zipalign 与调试重签后安装启动） ===
# 06a: 删除 APK 内 assets/mengine/assets/canvas-2d-mvp/scenes/Main.mscene.bin
adb -s <serial> install -r -t <tmp>/fault-missing.apk
adb -s <serial> logcat -c
adb -s <serial> shell am force-stop com.mengine.verify.canvas2d
adb -s <serial> shell am start -W -n com.mengine.verify.canvas2d/com.mengine.player.MEngineActivity
adb -s <serial> logcat -d -s MEnginePlayer:E MEnginePlayer:I DEBUG:F AndroidRuntime:E *:S

# 06b: 将 APK 内 assets/mengine/assets/canvas-2d-mvp/scenes/Main.mscene.bin 首字节异或 0xFF
adb -s <serial> install -r -t <tmp>/fault-corrupt.apk
adb -s <serial> logcat -c
adb -s <serial> shell am force-stop com.mengine.verify.canvas2d
adb -s <serial> shell am start -W -n com.mengine.verify.canvas2d/com.mengine.player.MEngineActivity
adb -s <serial> logcat -d -s MEnginePlayer:E MEnginePlayer:I DEBUG:F AndroidRuntime:E *:S

# === Part B: 旧桌面 Windows 默认/显式构建、WebGPU 构建与架构门禁回归 ===
me-cli build <proj> --out <win_default_dist>
me-cli build <proj> --target windows --out <win_explicit_dist>
<win_default_dist>/me-player.exe --project <win_default_dist> --width 1280 --height 720 --frames 2 --headless-capture <tmp>/win_def.png
<win_explicit_dist>/me-player.exe --project <win_explicit_dist> --width 1280 --height 720 --frames 2 --headless-capture <tmp>/win_exp.png
<win_explicit_dist>/me-player.exe --project <win_explicit_dist> --width 1280 --height 720 --simulate-click 640,666 --headless-capture <tmp>/win_click.png
me-cli build <proj> --target web-wasm --out <web_dist>
python scripts/check-arch.py
```

- **定量预期**：① `06a` 在 `<= 5.0 s` 内输出 `MENGINE_LAUNCH_REPORT`：`status == "Failed"`、`error_code == "AssetMissing"`（或 `"SceneLoadFailed"`）、`failed_asset == "assets/canvas-2d-mvp/scenes/Main.mscene.bin"`；`06b` 输出 `status == "Failed"`、`error_code == "AssetIntegrityMismatch"`；全程 Logcat 零 `DEBUG:F` Native Tombstone、零 `SIGABRT`/`SIGSEGV`；② 默认无 `--target` 与 `--target windows` 均退出 `0`，产出的两份 `me-player.exe` 首帧离屏截图与源工程直接抓帧 **100% 比特级一致**（`MAE_RGB == 0.0` 且 `MaxChannelDiff == 0`），点击 `(640, 666)` 后 `(625, 367)` 匹配 `RGB(245, 158, 11) ± 2`；③ `me-cli build --target web-wasm` 与 `python scripts/check-arch.py` 均退出 `0`。

---

### 4.4 参考后台验收脚本（`scripts/verify-android-player-build.py`）与批次登记规范

实现阶段随代码提交仅依赖 Python 3 标准库的 `scripts/verify-android-player-build.py`，强制执行以下自清理与后台纪律：
1. 所有子进程（`cargo`、`me-cli`、`me-player`、`adb`、`zipalign`、`apksigner`、`emulator`）统一传入 `CREATE_NO_WINDOW`（`0x08000000`），桌面对比全程使用 `--headless-capture`，严禁弹窗抢占前台焦点。
2. 交叉编译缓存固定位于 `<engine_root>/target/android-player`，严禁将 `target/`、`.pdb` 或构建输出复制留存在 `tmp/docs-artifacts/`。
3. 脚本 `finally` 块无条件还原设备旋转配置、执行 `adb uninstall com.mengine.verify.canvas2d` 卸载测试包，并删除 `fixture-project/`、`apk-out/`、`win-*-dist/`、`web-dist/` 与临时抓图目录，仅保留 `< 16 KB` 的文本回执 `tmp/docs-artifacts/testing-batches/android-player-build/reports/verification-receipt.json`。
4. 在 `docs/testing-batches.md` 登记时，明确区分“主机静态 APK 构建与桌面／Web 回归结果”与“Android 设备运行态实测／`PendingDevice` 待测边界”，提交前执行 `git diff --cached --name-status -- docs` 确认零快照、零二进制混入版本库。
