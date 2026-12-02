# Canvas 2D 项目 WebGPU 构建与启动规格（`wasm32-unknown-unknown`）

- **文档路径**：`docs/designs/webgpu-player-build.md`
- **关联任务**：`task_2952f381`
- **状态**：Approved Specification（供程序实现与 QA 批次验收执行）
- **上游对齐基线**：`Cargo.toml` · `Cargo.lock` · `scripts/check-arch.py` · `crates/me-project` · `crates/me-cli` · `crates/me-platform` · `crates/me-asset` · `crates/me-gpu` · `crates/me-render` · `crates/me-ui-bridge` · `crates/me-player` · `docs/designs/project-scene-list.md` · `assets/canvas-2d-mvp/`
- **写作准则**：ASD-STE100（主动语态、单一职责短句、术语一致、零歧义）

---

## 0. 设计目标与跨模块统一口径

本规格定义 MEngine v2 首版面向 `wasm32-unknown-unknown` 的浏览器 WebGPU Player 构建流水线、产物清单、内存虚拟文件系统（VFS）预加载、浏览器能力分级诊断、表面 sRGB 对齐、DOM 输入与视口契约，以及真实硬件 GPU 后台验收规程。

全篇强制执行以下六项跨子系统统一命名与边界约定：
1. **工程清单文件名**：固定采用 `meproject.ron`（对齐 `me_project::PROJECT_FILE`），引擎版本字段对齐工作区 `2.0.0-alpha.0`。
2. **CLI 构建命令**：规范入口为 `me-cli build <project> --target web-wasm --out <dir> [--release | --debug] [--scene <rel_path>]`，大小写不敏感兼容 `--target web` 与 `--target wasm` 别名。
3. **Web 资源索引文件名**：固定采用 `mengine-web-manifest.json`（对齐 `crates/me-cli/src/export.rs`），记录有序场景表、全文件字节长度、`BLAKE3` 64 位小写十六进制摘要及 `required` 分级标记。
4. **DOM 宿主节点 ID**：画布固定为 `#me-canvas`，中文输入法代理框固定为 `#me-ime-proxy`，启动进度遮罩固定为 `#me-boot-overlay`，运行态诊断胶囊固定为 `#me-hud`，致命故障覆盖层固定为 `#me-error-overlay`。
5. **启动与错误回执对象**：全局只读挂载 `window.__MENGINE_LAUNCH_REPORT__`，状态枚举限定为 `"Booting" | "Ready" | "Failed"`，物理渲染尺寸字段固定为 `target_size: [width, height]`，错误码限定为 11 类标准 `WebErrorCode`。
6. **桌面零回归与免特殊响应头基线**：采用单线程 `wasm32-unknown-unknown`，不依赖 `SharedArrayBuffer` 与服务端 `COOP` / `COEP` 响应头；新增薄入口包 `crates/me-web-player`，保持桌面 `crates/me-player` 与 `--target windows` 100% 零回归。

---

## 1. `wasm32` 工具链版本矩阵、跨平台编译裁剪边界与 `me-cli` 构建命令契约

### 1.1 `wasm32-unknown-unknown` 工具链与 `Cargo.lock` 精确锁定矩阵

#### 1.1.1 编译模型与零响应头部署基线

1. **目标三元组**：固定使用稳定版单线程目标 `wasm32-unknown-unknown`。
2. **禁止 Nightly 多线程 Wasm 扩展**：构建器不启用 `-C target-feature=+atomics,+bulk-memory,+mutable-globals`，不使用 `nightly` `-Z build-std`。产物使用标准非共享 `WebAssembly.Memory`，无需浏览器 `SharedArrayBuffer`，无需静态 HTTP 服务器配置 `Cross-Origin-Opener-Policy: same-origin`（COOP）或 `Cross-Origin-Embedder-Policy: require-corp`（COEP），可直接部署于任意静态服务器、对象存储 CDN 或内嵌 `<iframe>`。
3. **零 `Cargo.lock` 漂移原则**：`Cargo.lock` 已完整锁定 `wgpu 30.0.2`、`winit 0.30.13`、`bevy_platform 0.20.1` 与 `cpal 0.18.2` 所需的全部 Web 绑定包版本。新增 `crates/me-web-player` 与既有 Crate 的 `cfg(target_arch = "wasm32")` 分支严格复用锁文件内既有版本，不引入锁文件之外的新第三方包，确保 `cargo build --locked --offline` 稳定通过。

#### 1.1.2 工具链与核心依赖精确版本表

| 组件 / Crate | 锁定精确版本 | 来源与传递锁定链 | Web 端职责与硬性约束 |
| :--- | :--- | :--- | :--- |
| `rustc` / `cargo` | **`1.100.1`** (`20ddd0171` / `3acc79c0c`) | 主机 Rustup 工具链（`edition = "2024"`, `resolver = "3"`） | Windows 主机为 `x86_64-pc-windows-msvc`；交叉编译使用同一 `1.100.1` 编译器 |
| Rust Wasm Target | **`wasm32-unknown-unknown`** | `rustup target add wasm32-unknown-unknown` | `<sysroot>/lib/rustlib/wasm32-unknown-unknown/lib` 下必须存在标准库 `.rlib` |
| `wasm-bindgen` | **`=0.2.130`** | `Cargo.lock`（由 `wgpu 30.0.2`、`winit 0.30.13` 传递锁定） | 导出 `#[wasm_bindgen]` ABI 描述段；禁止升级或混用次要版本 |
| `wasm-bindgen-cli` | **`=0.2.130`** | 主机 CLI：`cargo install wasm-bindgen-cli --version 0.2.130 --locked` | **必须与 `wasm-bindgen 0.2.130` 精确相等**，否则触发 schema 校验失败 |
| `wasm-bindgen-futures` | **`=0.4.80`** | `Cargo.lock`（由 `wgpu`、`winit`、`bevy_platform` 锁定） | 驱动异步 WebGPU Adapter/Device 请求与浏览器 `Promise` 微任务调度（`spawn_local`） |
| `js-sys` | **`=0.3.107`** | `Cargo.lock`（由 `wgpu`、`winit`、`getrandom` 锁定） | 提供 `ArrayBuffer`、`Uint8Array`、`Float32Array`、`Function`、`Reflect`、`Error` 互操作 |
| `web-sys` | **`=0.3.107`** | `Cargo.lock`（由 `wgpu`、`winit`、`cpal` 锁定） | 提供 `Window`、`Document`、`HtmlCanvasElement`、`HtmlTextAreaElement`、`Navigator`、`console` 绑定 |
| `web-time` | **`=1.1.0`** | `Cargo.lock`（由 `winit 0.30.13`、`bevy_platform 0.20.1`、`puffin 0.20.0` 锁定） | 替代在 `wasm32-unknown-unknown` 上直接 panic 的 `std::time::{Instant, SystemTime}` |
| `getrandom` | **`=0.4.3`** | `Cargo.lock`（`me-project`、`ahash 0.8.15`、`uuid 1.29.3` 依赖） | `wasm32` 下必须显式开启 `features = ["wasm_js"]`，否则触发编译期 `compile_error!` |
| `wgpu` | **`30.0.2`** | `Cargo.toml` workspace（含 `wgpu-core` / `wgpu-hal` / `wgpu-types` / `naga` `30.0.2`） | 已含 `webgpu` + `wgsl` 特性；Web 端固定启用 `Backends::BROWSER_WEBGPU` |
| `winit` | **`0.30.13`** | `Cargo.toml` workspace | 在 `target_family = "wasm"` 下支持绑定 DOM 事件循环与 `HtmlCanvasElement` |
| `bevy_ecs` / `bevy_tasks` | **`0.20.1`** | `Cargo.toml` workspace（传递含 `bevy_platform 0.20.1`、`web-task 1.1.3`） | 在 `target_arch = "wasm32"` 下自动退化为单线程执行器，无需 OS 线程 |
| `rapier2d` / `rapier3d` | **`0.36.1`** | `Cargo.toml` workspace（未启用 `parallel`） | 纯 Rust 单线程固定步物理，零 C 依赖，直接编译至 `wasm32` |
| `rkyv` / `blake3` | **`0.8.18`** / **`1.8.8`** | `Cargo.toml` workspace | `rkyv` 启用 `bytecheck`；`blake3` 在未启用 C 内联时自动走 100% 纯 Rust 实现 |
| `kira` / `cpal` | **`0.12.6`** / **`0.18.2`** | `Cargo.lock`（传递含 `send_wrapper 0.6.0`） | `kira` 在 `wasm32` 下启用 `cpal/wasm-bindgen`；启动默认驻留 `MockBackend` 防自动播放拦截 |
| 原生专属隔离包 | `rquickjs 0.15.0`、`intel_tex_2 0.5.0`、`zstd 0.14.5`、`memmap2 0.9.12`、`tiny_http 0.12` | `Cargo.toml` workspace | **严禁进入 `wasm32` 依赖图**，统一收敛至 `[target.'cfg(not(target_arch = "wasm32"))'.dependencies]` |

---

### 1.2 架构门禁红线与薄入口包 `crates/me-web-player`

#### 1.2.1 `scripts/check-arch.py` 六项硬性门禁对齐

所有跨平台适配与新增文件必须 100% 通过 `python scripts/check-arch.py`：
1. **单文件行数上限（`<= 600` 行零新增告警，`<= 1000` 行硬阻断）**：
   - 新增文件一律控制在 **`<= 360` 行**。
   - `crates/me-asset/src/cooker.rs`（当前 730 行）在实施 Web RGBA8 烘焙与内存切片解码时，先行拆分为 `crates/me-asset/src/cooker/{mod,mcook,rgba,bc_native,mesh,sprite}.rs`（各子文件 `<= 280` 行）。
   - `crates/me-scene/src/format.rs`（728 行）与 `crates/me-render/src/textures.rs`（870 行）严禁继续追加代码；Web 端字节切片与 VFS 读取入口放入独立新模块 `crates/me-scene/src/vfs_io.rs` 与 `crates/me-render/src/sprite_assets/vfs.rs`。
2. **无环依赖 DAG**：保持 `me-base -> me-jobs / me-platform / me-project -> me-asset -> me-gpu -> me-ui -> me-ecs -> me-app -> me-vfx / me-anim / me-physics / me-audio / me-script / me-render -> me-scene -> me-agent -> me-ui-bridge -> me-player / me-web-player / me-cli / me-editor`。`me-web-player` 不依赖二进制包 `me-player`；双端共用的无窗口离屏捕获（`OffscreenCaptureTarget`）与 `CanvasEvent` 帧路由辅助下沉至共享库 `me-render` 与 `me-ui-bridge`。
3. **ECS 物理隔离**：`me-base`、`me-jobs`、`me-platform`、`me-asset`、`me-gpu`、`me-ui`、`me-project`、`me-hub` 在任何目标平台下均严禁依赖 `me-ecs` 或 `me-app`。
4. **热路径零 `serde_json`**：`me-script` 处于 `NO_SERDE_JSON_CRATES` 禁令列表内，其 Web 宿主 JS 桥接器严禁使用 `serde_json`，全部通过 `wasm-bindgen` + `js-sys` 原生类型（`ArrayBuffer`、`Float32Array`、`Reflect`、`Object`）交互；`mengine-web-manifest.json` 仅在顶层壳包 `me-web-player` 与 `me-cli` 中序列化／反序列化。
5. **核心纯净度**：严禁引入任何历史遗留领域标识符。
6. **唯一 `GpuDevice` 纪律**：`wgpu::Instance::new` 全仓仅允许出现在 `crates/me-gpu` 内。`crates/me-web-player` 必须调用 `me_gpu::GpuDevice::new_for_surface_async` 创建设备与表面。

#### 1.2.2 薄入口包 `crates/me-web-player` 清单与模块切分

新增 Layer-5 薄入口包 `crates/me-web-player` 并加入根 `Cargo.toml` 的 `[workspace] members`：

```toml
# crates/me-web-player/Cargo.toml
[package]
name = "me-web-player"
version.workspace = true
edition.workspace = true
license.workspace = true
authors.workspace = true
description = "MEngine v2 Layer-5 WebGPU Wasm browser player entry crate"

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

[target.'cfg(target_arch = "wasm32")'.dependencies]
wasm-bindgen = "=0.2.130"
wasm-bindgen-futures = "=0.4.80"
js-sys = "=0.3.107"
web-sys = { version = "=0.3.107", features = [
    "Window", "Document", "Element", "HtmlElement", "HtmlCanvasElement",
    "HtmlTextAreaElement", "CssStyleDeclaration", "Navigator", "Performance",
    "Location", "UrlSearchParams", "console",
] }
```

- **双目标兼容**：`crate-type = ["cdylib", "rlib"]` 在 `wasm32-unknown-unknown` 下产出 `me_web_player.wasm`，在 Windows 主机执行 `cargo check --workspace` 与 `cargo test -p me-web-player` 时作为普通 `rlib` 编译，直接在主机单测清单解析、`BLAKE3` 校验与 `MemoryMount` 注入逻辑。
- **模块预算（单文件均 `<= 280` 行）**：
  - `src/lib.rs`（`<= 160` 行）：`WebBootConfig`、panic hook（捕获 panic 消息与 `js_sys::Error::new().stack()` 输出至 `console.error` 并更新回执）及 `#[wasm_bindgen]` 导出函数；
  - `src/bundle.rs`（`<= 220` 行）：`WebManifest` 解析、逐文件 `BLAKE3` 完整性核验、`MemoryMount` 挂载与 `RuntimeSceneCatalog` 构建；
  - `src/script_loader.rs`（`<= 140` 行）：基于内存 `Vfs` 的 `VfsScriptSourceLoader: ScriptSourceLoader`；
  - `src/runner.rs`（`<= 280` 行，`#[cfg(target_arch = "wasm32")]`）：绑定 `#me-canvas`、调用 `GpuDevice::new_for_surface_async`、驱动 `requestAnimationFrame` / 锁步帧循环、暴露 `__MENGINE_CAPTURE_RGBA8__` / `__MENGINE_CAPTURE_PNG__` / `__MENGINE_ADVANCE_FRAMES__`。

---

### 1.3 全工作区 Crate `wasm32` 编译阻断项与条件裁剪总表

#### 1.3.1 逐 Crate 阻断项与隔离策略矩阵

| Crate | 当前 `wasm32` 编译／运行阻断项 | 条件编译与依赖裁剪策略 | 行数门禁边界 |
| :--- | :--- | :--- | :--- |
| `me-base` | `puffin 0.20.0` 未开 `web` 特性时在 `wasm32` panic；下游使用 `std::time::{Instant, SystemTime}` 在 `wasm32` panic | 新增 `src/time.rs`：非 `wasm32` 重导出 `std::time::*`，`wasm32` 重导出 `web_time::*`（`1.1.0`）；`wasm32` 下启用 `puffin/web` 并将 `init_telemetry` 路由至 `console.*` | 新增 `src/time.rs` `<= 45` 行 |
| `me-jobs` | `available_parallelism()` 返回 `Unsupported`；`spawn_io` 强制 `Send` 约束阻碍 `!Send` `JsFuture` | `wasm32` 下 `TaskPoolConfig::default()` 返回 `(1, 1, 1)` 单线程配置；`par_chunks_mut` 走同步顺序循环；新增 `spawn_platform_io` 适配 `ConditionalSendFuture` | `src/lib.rs` `<= 220` 行 |
| `me-project` | `getrandom 0.4.3` 在 `wasm32` 默认 `compile_error!`；`StartupReporter` 写本地文件与查 OS 卷号 | `wasm32` 下声明 `getrandom = { version = "0.4.3", features = ["wasm_js"] }`；磁盘握手与卷号检查加 `not(target_arch = "wasm32")`，保留纯内存清单解析 | 各文件 `<= 340` 行 |
| `me-platform` | `MemoryMount::insert` 调用 `std::time::SystemTime::now()` panic；`OsDirectoryMount` 用 `std::fs` | `src/vfs.rs` 改用 `me_base::time`；`VfsMount` 与 `Vfs` 新增 `list_paths` 枚举虚拟路径；`OsDirectoryMount` 加 `not(target_arch = "wasm32")` | `src/vfs.rs` `<= 280` 行 |
| `me-asset` | `intel_tex_2` 在 `wasm` 构建脚本直接 panic；`zstd-sys` 需外部 Wasm Clang；`memmap2` 不可用；索引器扫 `std::fs` | `intel_tex_2`、`zstd`、`memmap2` 移入 `not(target_arch = "wasm32")`；新增未压缩容器魔数 `MECOOK2R`、主机 RGBA8 烘焙与内存切片解码 `decode_cooked_texture_bytes`；资产索引器提供 `from_vfs(&Vfs)` | 拆分 `cooker.rs` 为子模块，各 `<= 280` 行 |
| `me-gpu` | `new_for_surface` 调用 `pollster::block_on` 阻塞主线程 panic；时间用 `std::time::Instant` | `pollster` 移入 `not(target_arch = "wasm32")`；新增 `new_for_surface_async`；`wasm32` 选择 `Backends::BROWSER_WEBGPU` 并按 `adapter.limits()` 向下钳制；`BindlessTextureTable` 自动启用 `slots_per_page = 1` 单槽回退 | 各文件 `<= 550` 行 |
| `me-ui` | `cosmic-text 0.19.0` 默认开 `fontconfig` + `memmap`；`wasm32` 无系统字体导致文本空白 | `wasm32` 下 `cosmic-text` 设 `default-features = false, features = ["swash", "std", "wasm-web"]`；空 `Database::new()` 初始化并注入随包兜底字体 | 新增 `font_loader.rs` `<= 120` 行 |
| `me-ecs` / `me-app` / `me-anim` / `me-vfx` / `me-physics` | 无阻断（纯 Rust 单线程调度与 IEEE-754 `f32` 求解） | 保持现有接口零改动；GPU Compute 粒子超限时按既有规则自动回退 CPU 粒子 | 零改动 |
| `me-audio` | 浏览器 Autoplay 策略在用户首次手势前禁止启动 `AudioContext` | `wasm32` 启动默认进入 `48_000 Hz` `MockBackend` 静默混音；提供 `try_activate_web_audio()` 在首次用户点击／按键手势时按需切换硬件 WebAudio | `src/lib.rs` `<= 390` 行 |
| `me-script` | `rquickjs-sys` 编译 C 与 `wasi-libc` 阻断；`watcher` 读 `std::fs`；禁令禁止 `serde_json` | `rquickjs` 移入 `not(target_arch = "wasm32")`；抽离纯 Rust 事务层 `staging.rs` 双端共用；`wasm32` 实现零 JSON 的 `WebJsVm`（`wasm-bindgen` + `js-sys`） | 各拆分文件 `<= 300` 行 |
| `me-render` / `me-scene` / `me-ui-bridge` | `std::time::Instant` 与磁盘文件读取 | `Instant` 换为 `me_base::time::Instant`；新增 `me-render/src/sprite_assets/vfs.rs` 与 `me-scene/src/vfs_io.rs` 从内存 `&Vfs` 解码资产与场景 | 新增子模块均 `<= 240` 行 |
| `me-agent` | `tiny_http 0.12` 绑定原生 `TcpListener` | `tiny_http` 与 HTTP/磁盘会话加 `not(target_arch = "wasm32")`，保留纯内存 `AgentKernel` | 单文件 `<= 260` 行 |
| `me-player` / `me-editor` / `me-hub` / `me-cli` | 桌面原生二进制包 | 不参与 `--target wasm32-unknown-unknown` 编译；`me-cli` 新增 `web_build.rs`、`web_manifest.rs`、`toolchain_check.rs` | 新增文件均 `<= 280` 行 |

#### 1.3.2 Web 未压缩纹理容器（`MECOOK2R`）与脚本桥接器（`WebJsVm`）核心规则

1. **Web RGBA8 烘焙与 `MECOOK2R` 容器格式**：
   - WebGPU Core v1 不保证支持 `texture-compression-bc`，且 `intel_tex_2` 与 `zstd-sys` 不进入 `wasm32`。`me-cli build --target web-wasm` 在主机侧将颜色贴图与 Sprite 烘焙为 `CookedTextureFormat::Rgba8Srgb`，将法线与线性贴图烘焙为 `CookedTextureFormat::Rgba8Unorm`，写入独立缓存 `<project>/Library/WebCache`（不污染桌面 `<project>/Library/Cache` 的 `MECOOK02` BC7+Zstd 产物）。
   - `MECOOK2R` 二进制帧头与 `MECOOK02` 同构：`[0..8] = b"MECOOK2R"`，`[8..40] = BLAKE3(body)`，`[40..44] = u32_le hdr_len`，`[44..44+hdr_len] = rkyv Header`，后续紧跟未压缩 mip 字节流（传输压缩交由 HTTP 服务器 Brotli/Gzip 完成）。
   - `decode_cooked_texture_bytes(&[u8])` 与 `decode_cooked_mesh_bytes(&[u8])` 执行魔数核对、`BLAKE3` 校验、8 字节对齐缓冲上的 `rkyv::access` `bytecheck` 验证及每级 `width * height * 4 == byte_len` 边界检查。
2. **`WebJsVm` 预链接同步模块与事务隔离**：
   - 构建期由主机 `QuickJsVm` 预检全部启用脚本语法与相对 `import` 闭包（拒绝未转译 `.ts`）。
   - 浏览器启动期在进入同步帧循环前，由 `mengine-web-host.js` 生成 Blob Import Map 并完成一次性异步 `await import(...)`，将模块命名空间注入 `WebJsVm`。
   - 运行期 `WebJsVm` 复用内置 `host_api.js` 与 `clone_behavior.js`，共享纯 Rust `staging.rs` 的 `Invocation` 暂存与异常回滚机制，同步驱动全部 11 类组件生命周期／UI 回调及 `ArrayBuffer` 零拷贝 `onBatchUpdate`。

---

### 1.4 `me-cli build --target web-wasm` 命令行、三级缓存隔离与退出码契约

#### 1.4.1 命令行语法与参数校验

```text
me-cli build <project> --target web-wasm --out <dir> [--release | --debug] [--scene <rel_path>]
```

| 参数 | 必选 | 默认值 | 解析规则与边界校验 |
| :--- | :---: | :--- | :--- |
| `<project>` | 是 | — | 工程根目录（支持中文与空格路径）；含 `meproject.ron` 时按清单解析，无清单样例目录按默认规则内存派生 |
| `--target <name>` | 是 | `"windows"` | 大小写不敏感：`"web-wasm"`（规范名）及 `"web"`、`"wasm"` 别名解析为 `ExportTarget::WebWasm`；未知值报退出码 `2` |
| `--out <dir>` | **`web-wasm` 必选** | 省略时报错 | 输出目录。严禁等于 `<project>` 或位于 `<project>` 子目录内（防递归自拷贝），违者报 `UnsafeOutDirInsideProject`（退出码 `2`） |
| `--release` / `--debug` | 互斥可选 | `--release` | 默认 `--release` 优化编译并剥离调试段；`--debug` 保留调试名段与源回退资产；同时传入报 `MutuallyExclusiveProfileFlags`（退出码 `2`） |
| `--scene <rel_path>` | 可选 | `Build Index 0` 启用场景 | 仅覆盖导出包的 `startup_scene`，绝不修改源 `<project>/meproject.ron`；拒绝 `..`、盘符或越出工程根（退出码 `3`） |

#### 1.4.2 三级物理缓存隔离与原子发布流水线

```mermaid
flowchart LR
    P["工程源目录 <project>"] -->|"1. 工具链 + 场景 + 脚本只读预检"| Check["Preflight Gate"]
    Check -->|"2. 主机 RGBA8 + MECOOK2R 烘焙"| WebCache["<project>/Library/WebCache"]
    Check -->|"3. 隔离增量编译 (-p me-web-player)"| WasmTarget["<engine_root>/target/wasm-player"]
    WasmTarget -->|"wasm-bindgen 0.2.130 --target web"| StageDir["同卷临时目录 .me-web-staging-<pid>-<nonce>"]
    WebCache -->|"仅筛选拷入活跃引用缓存 + 启用场景"| StageDir
    StageDir -->|"4. 生成 BLAKE3 清单并原子替换"| OutDir["最终发布目录 <out>"]
```

1. **Cargo 编译缓存隔离**：调用 `cargo build -p me-web-player --lib --target wasm32-unknown-unknown [--release] --locked` 时注入 `CARGO_TARGET_DIR = ME_WASM_TARGET_DIR ?? "<engine_root>/target/wasm-player"`，与主工作区 `<engine_root>/target` 的 `.cargo-lock` 及原生 `.pdb` 物理隔离，支持与后台 `me-editor --nographics` 并发运行。
2. **烘焙缓存隔离**：Web 专用 `MECOOK2R` 产物写入 `<project>/Library/WebCache`，导出时仅筛选启用场景引用闭包映射拷入 `<out>/Library/Cache/`。
3. **同卷 `StagingDir` 原子交换**：全套产物在 `<out_parent>/.me-web-staging-<pid>-<nonce>` 内组装校验完成后原子替换 `<out>`；任一步骤失败立即清理临时目录。

#### 1.4.3 确定性退出码与预检诊断码全集

错误统一按以下双行结构写入 `stderr`：
```text
me-cli error [<code>]: <concise_reason>
  hint: <deterministic_fix_command_or_action>
```

| 诊断码（`<code>`） | 退出码 | 精确触发判定条件 | 标准修复提示（`hint:`） |
| :--- | :---: | :--- | :--- |
| `InvalidCliArguments` | `2` | 缺少 `<project>`、标志缺值或存在未知开关 | `Usage: me-cli build <project> --target web-wasm --out <dir> [--release \| --debug] [--scene <rel_path>]` |
| `UnsupportedExportTarget` | `2` | `--target` 不属于 `windows\|win64\|native\|web\|web-wasm\|wasm\|android\|android-arm64` | `Pass --target web-wasm (or windows, android).` |
| `MissingOutDir` | `2` | `--target web-wasm` 未显式传入 `--out <dir>` | `Pass an explicit output directory outside the project root, e.g. --out <build_dir>.` |
| `MutuallyExclusiveProfileFlags` | `2` | 同时传入 `--release` 与 `--debug` | `Pass either --release (default) or --debug, not both.` |
| `UnsafeOutDirInsideProject` | `2` | `--out` 规范化后等于或位于 `<project>` 内部 | `Choose an --out directory outside the <project> source tree to prevent recursive packaging.` |
| `WebToolchainRustcMissing` | `4` | `rustc --version` 或 `cargo --version` 未找到或非零退出 | `Install Rust 1.100.1 via rustup: rustup toolchain install 1.100.1-x86_64-pc-windows-msvc` |
| `WebToolchainVersionMismatch` | `4` | `rustc` 版本低于 `1.100.1` | `Switch to the locked engine toolchain: rustup default 1.100.1-x86_64-pc-windows-msvc` |
| `WebTargetNotInstalled` | `4` | `rustc --print target-libdir --target wasm32-unknown-unknown` 缺失 `libcore*.rlib` | `Install the Wasm standard library target: rustup target add wasm32-unknown-unknown` |
| `WasmBindgenCliMissing` | `4` | `<ME_WASM_BINDGEN_BIN \| wasm-bindgen> --version` 未找到 | `Install the exact locked wasm-bindgen CLI: cargo install wasm-bindgen-cli --version 0.2.130 --locked` |
| `WasmBindgenVersionMismatch` | `4` | `wasm-bindgen --version` 输出不等于 `"wasm-bindgen 0.2.130"` | `Align wasm-bindgen-cli with Cargo.lock: cargo install wasm-bindgen-cli --version 0.2.130 --locked --force` |
| `EngineWorkspaceNotFound` | `4` | `ME_ENGINE_ROOT` 与编译期回退路径下均找不到 `crates/me-web-player/Cargo.toml` | `Set ME_ENGINE_ROOT=<path/to/MEgine> pointing to the engine workspace.` |
| `NoEnabledStartupScene` | `3` | 未传 `--scene` 且 `meproject.ron` 中无 `enabled == true` 场景 | `Enable at least one scene in Build Settings (meproject.ron) or pass --scene <rel_path>.` |
| `InvalidRelativePath` / `PathOutsideRoot` | `3` | 路径含 `..`、盘符、控制字符或规范化后越出 `<project>` | `Use a safe project-relative scene path with forward slashes, e.g. assets/scenes/Main.mscene.ron.` |
| `SceneFileMissing` / `SceneMetaMissing` / `SceneGuidMismatch` / `SceneCorruptOrUnsupported` | `3` | 启用场景或 `--scene` 缺文件、缺 `.meta`、GUID 冲突或 `validate_scene_for_restore` 失败 | `Fix or re-save the scene and its .meta sidecar in MEngine Editor before building.` |
| `ScriptPreflightFailed` | `3` | 引用脚本缺失、越根、为未编译 `.ts` 或主机语法预检失败 | `Check script paths, .meta GUIDs, and JS syntax reported above.` |
| `AssetCookFailed` | `3` | 贴图解码、Sprite 切片越界、瓦片依赖校验或网格烘焙失败 | `Inspect the failing asset path and .meta settings, then re-run me-cli build.` |
| `WasmCargoBuildFailed` | `5` | `cargo build -p me-web-player --target wasm32-unknown-unknown` 失败 | `Review compiler diagnostics above (target cache: target/wasm-player).` |
| `WasmBindgenExecFailed` | `5` | `wasm-bindgen` 处理 `me_web_player.wasm` 非零退出 | `Verify wasm-bindgen 0.2.130 integrity and re-run with --debug if investigating exports.` |
| `OutputPublishIoFailed` | `5` | `StagingDir` 写入或原子替换 `<out>` 发生磁盘 I/O 错误 | `Ensure <out> is writable and not locked by another process.` |

---

## 2. WebGPU 产物目录清单、BLAKE3 资源索引、VFS 异步预加载与 Canvas 2D 支持范围

### 2.1 `<out>` 标准磁盘目录树与载荷裁剪规则

#### 2.1.1 标准产物目录结构

`me-cli build <project> --target web-wasm --out <out>` 原子产出以下目录树：

```text
<out>/
├── index.html                                         # 入口页（含内联 file:// 经典脚本守卫、#me-canvas、#me-ime-proxy、#me-boot-overlay、#me-hud、#me-error-overlay）
├── mengine-web-host.js                                # 宿主引导 ES Module（WebGPU 预探、并发 fetch、脚本预链接、VFS 注入）
├── pkg/
│   ├── me_web_player.js                               # wasm-bindgen 0.2.130 (--target web) 生成的 JS 胶水模块
│   └── me_web_player_bg.wasm                          # wasm32-unknown-unknown 编译产物（--release 优化或 --debug 带符号）
├── meproject.ron                                      # 打包态工程清单（startup_scene 已重写为打包后 .mscene.bin 相对路径）
├── build-manifest.ron                                 # 引擎构建摘要与 RuntimeSceneCatalog 有序场景清单（0..K-1）
├── mengine-web-manifest.json                          # HTTP 预加载清单与全文件字节长度 + BLAKE3 完整性索引
├── Library/
│   └── Cache/                                         # 从 <project>/Library/WebCache 筛选拷入的活跃 MECOOK2R 载荷
│       ├── <shard>/<cook_key_blake3>.mcook            # 未压缩 Rgba8Srgb / Rgba8Unorm 贴图与 CookedMesh 二进制包
│       └── sprite_atlases/
│           ├── index.ron                              # SpriteAtlasCatalog 运行时切片至图集页 UV 映射表
│           └── <atlas_guid>_page_<n>.mcook            # Rgba8Srgb 图集纹理页载荷（MECOOK2R 容器）
├── assets/
│   ├── fonts/
│   │   └── me-ui-fallback.ttf                         # 随包 UI 兜底字体（支撑无系统字体的 wasm32 中英文混排渲染）
│   ├── scenes/
│   │   ├── Main.mscene.bin                            # 启用场景（Build Index 0..K-1）编译生成的二进制归档
│   │   └── Main.mscene.ron.meta                       # 配对场景侧车（保留稳定 AssetGuid）
│   ├── Textures/
│   │   ├── hero.png.meta                              # 被引用 Sprite 侧车元数据（PPU、轴心、九宫格、切片区域）
│   │   └── [fallback_only].png                        # 源回退 PNG（默认省略；仅在未走 mcook 回退、--debug 或显式保留时拷入）
│   ├── Atlases/*.spriteatlas.ron(.meta)               # 被启用场景或瓦片引用的图集定义与侧车
│   ├── Tiles/*.{tile,ruletile}.ron(.meta)             # 被启用场景引用的瓦片／规则瓦片与侧车
│   └── Animations/*.anim2d.ron(.meta)                 # 被启用场景引用的 2D 动画剪辑与侧车
└── scripts/                                           # 仅在配置 script_entry 或挂载 ScriptComponent 时生成
    ├── main.js
    └── behaviors/*.js(.meta)
```

#### 2.1.2 核心文件职责与内存驻留纪律

| 相对 `<out>` 路径模式 | 生成模块 | 记入 `files` | 注入 `MemoryMount` | 默认 `required` |
| :--- | :--- | :---: | :---: | :---: |
| `index.html` / `mengine-web-host.js` | `web_build.rs` | 否（引导入口） | 否 | — |
| `mengine-web-manifest.json` | `web_manifest.rs` | **否（防自引用环）** | 否 | — |
| `pkg/me_web_player.js` / `pkg/me_web_player_bg.wasm` | `wasm-bindgen` | **是** | **否（防双份堆内存）** | `true` |
| `meproject.ron` / `build-manifest.ron` / `assets/fonts/*` | `web_build.rs` | 是 | 是 | `true` |
| `scripts/**/*.js` / `.mjs` (+ `.meta`) | `web_build.rs` | 是 | 是 | `true` |
| 启动场景 `.mscene.bin` (+ `.meta`) 及其依赖闭包（`Library/Cache/**`、`Tiles/**`、`.meta`） | `SceneArchive` + `cook` | 是 | 是 | `true` |
| 次级启用场景（`Build Index 1..K-1`）及其独占载荷 | `SceneArchive` + `cook` | 是 | 是 | **`false`** |

- **严禁入包黑名单**：严禁向 `<out>` 写入未被 `--scene` 指定的 `enabled == false` 禁用场景、`me-player.exe`、`*.pdb`、`*.dll`、未过 `wasm-bindgen` 的原始 `.wasm`、桌面 `MECOOK02` 缓存、`*.ts`、`mengine.d.ts`、`node_modules/` 或编辑器备份文件。

#### 2.1.3 `assets/canvas-2d-mvp` 最小夹具工程导出实例

组装仅含 `meproject.ron`（`startup_scene: "assets/canvas-2d-mvp/scenes/Main.mscene.ron"`, `script_entry: ""`）与 `assets/canvas-2d-mvp/**` 的夹具工程并执行 `--release` 构建后，`<out>` 精确产出：
- 根级：`index.html`、`mengine-web-host.js`、`pkg/{me_web_player.js, me_web_player_bg.wasm}`、`meproject.ron`、`build-manifest.ron`、`mengine-web-manifest.json`；
- 烘焙缓存：`Library/Cache/<shard>/<cook_key>.mcook` 共 4 个 `Rgba8Srgb` `MECOOK2R` 文件（对应 `bg_checker`、`fg_shield_badge`、`hero_sentinel`、`prop_crate`，其中世界层 `Sprite_FgBadge` 与 UI 层 `TopRight_BadgeIcon` 共享同一 `fg_shield_badge` `CookKey`）；
- 资产与侧车：`assets/fonts/me-ui-fallback.ttf`、`assets/canvas-2d-mvp/scenes/{Main.mscene.bin, Main.mscene.ron.meta}`，以及 `assets/canvas-2d-mvp/Textures/*.png.meta` 共 4 个侧车文件。

---

### 2.2 有序场景清单与 `mengine-web-manifest.json` 协议规范

#### 2.2.1 有序场景清单（`Build Index 0..K-1`）与 `--scene` 覆盖规则

严格对齐 `docs/designs/project-scene-list.md`：
1. **显式 `scenes: Some([...])` 且未传 `--scene`**：筛选全部 `enabled == true` 条目连续编号 `0..K-1`（`K == 0` 报 `NoEnabledStartupScene` 退出码 `3`）；`startup_scene` 取 `Index 0` 的 `bundle_path`，`startup_build_index = Some(0)`；`Index 0` 闭包设 `required = true`，`Index 1..K-1` 独占载荷设 `required = false`。
2. **旧工程 `scenes: None` 且未传 `--scene`**：内存派生单元素 `[Index 0 = manifest.startup_scene]`，全包有效运行载荷 `required = true`。
3. **传入 `--scene <rel>` 命中启用条目 `Index i`**：保留 `0..K-1` 列表不变，`startup_scene` 指向 `Index i`，`startup_build_index = Some(i)`，`Index i` 闭包设 `required = true`。
4. **传入 `--scene <rel>` 指向禁用项或清单外合法场景**：`scenes` 仅保留原有 `enabled == true` 条目，`startup_scene` 指向归档后的 `<rel>`，**`startup_build_index = None`**（JSON `null`），`<rel>` 闭包设 `required = true`，其余禁用项完全排除。

#### 2.2.2 `mengine-web-manifest.json` 数据结构契约

```rust
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct WebManifest {
    pub schema_version: u32,               // 首版固定为 1
    pub project_name: String,              // 取自 meproject.ron 的 name
    pub engine_version: String,            // 如 "2.0.0-alpha.0"
    pub build_id: String,                  // "web-wasm-<release|debug>-<blake3_16hex>"
    pub target: String,                    // 固定为 "web-wasm"
    pub graphics_api: String,              // 固定为 "webgpu"
    pub startup_scene: String,             // 规范化 `/` 相对路径，如 "assets/canvas-2d-mvp/scenes/Main.mscene.bin"
    pub startup_build_index: Option<u32>,  // 清单外或已禁用 --scene 覆盖时为 None (null)
    pub script_entry: Option<String>,      // 无全局脚本或空串时为 None (null)
    pub total_bytes: u64,                  // files 全部条目原始字节总和
    pub required_bytes: u64,               // required == true 条目原始字节总和
    pub scenes: Vec<WebSceneEntry>,        // 按 build_index (0..K-1) 升序排列
    pub files: Vec<WebFileEntry>,          // 按 path UTF-8 字节序严格升序排列
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct WebSceneEntry {
    pub build_index: u32,
    pub guid: String,                      // 标准小写 UUID 字符串
    pub short_name: String,                // 无扩展名短名（供 me.scene.load 短名解析）
    pub source_path: String,               // 源相对路径（如 "assets/scenes/Main.mscene.ron"）
    pub bundle_path: String,               // 打包 VFS 路径（如 "assets/scenes/Main.mscene.bin"）
    pub bytes: u64,
    pub blake3: String,                    // 64 位小写十六进制 BLAKE3
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct WebFileEntry {
    pub path: String,                      // 通过 normalize_virtual_path 幂等校验的 `/` 相对路径
    pub bytes: u64,
    pub blake3: String,                    // 64 位小写十六进制 BLAKE3
    pub required: bool,                    // true = 首帧 Ready 前必须拉取并校验通过
    pub vfs: bool,                         // true = 注入 MemoryMount；false = 宿主执行模块 (pkg/*)
}
```

---

### 2.3 浏览器无阻塞资产加载、BLAKE3 校验与 `MemoryMount` 挂载

#### 2.3.1 禁止 `file://` 前置拦截与静态 HTTP MIME 规范

1. **内联经典脚本守卫**：`index.html` 在 `<script type="module" src="./mengine-web-host.js">` **之前**嵌入非模块 `<script>`：
   - 若 `window.location.protocol === "file:"`：在 ES Module 被浏览器 CORS 拦截前，立即发布 `WebLaunchReport { status: "Failed", error_code: "FileProtocolUnsupported", ... }`，隐藏 `#me-boot-overlay`，展开 `#me-error-overlay` 并给出本地静态 HTTP 服务启动命令（如 `python -m http.server 8080 --directory <out>`）。
   - 若 `window.isSecureContext === false`（如局域网明文 `http://192.168.x.x`）：立即发布 `error_code: "InsecureContext"`，提示切换至 `http://127.0.0.1`、`http://localhost` 或 `https://`。
2. **静态 HTTP MIME 与响应头要求**：
   - `.wasm` 推荐返回 `application/wasm`（当极简服务器误返回 `application/octet-stream` 时，宿主在校验 `ArrayBuffer` 长度与 `BLAKE3` 后自动回退 `WebAssembly.instantiate(wasmBytes, imports)` 并记录单行告警）；
   - `.js` / `.mjs` 必须返回 `text/javascript; charset=utf-8`（或 `application/javascript`）；
   - `.json` 返回 `application/json; charset=utf-8`（请求 `mengine-web-manifest.json` 固定带 `cache: "no-cache"`）；
   - `.mcook` / `.bin` / `.ron` / `.meta` / `.ttf` 宿主统一按 `response.arrayBuffer()` 读取原始字节，强烈建议静态服务器开启 Brotli（`br`）或 `gzip` 传输压缩。
3. **子路径部署安全 URL 解析**：宿主以 `const baseUrl = new URL("./", window.location.href)` 为基准，对 `entry.path` 逐段执行 `encodeURIComponent` 后拼接请求 URL，严禁拼接根路径 `"/" + entry.path`；注入 `MemoryMount` 时使用未做百分号编码的原始规范化键 `entry.path`。

#### 2.3.2 `fetch -> BLAKE3 校验 -> MemoryMount` 确定性加载时序

```mermaid
sequenceDiagram
    participant HTTP as 静态 HTTP 服务
    participant Host as mengine-web-host.js
    participant Wasm as me_web_player (Wasm)
    participant VFS as me_platform::vfs::MemoryMount

    Host->>HTTP: 1. fetch("./mengine-web-manifest.json", { cache: "no-cache" })
    HTTP-->>Host: 返回 JSON（核验 schema_version === 1）
    Host->>HTTP: 2. 拉取 pkg/me_web_player.js 与 pkg/me_web_player_bg.wasm
    Host->>Wasm: 3. 核对字节长度后实例化 Wasm，调用 verify_raw_blake3 核验 pkg/* 自身摘要
    par 4. 并发池 (MAX_CONCURRENT_FETCHES = 8, 共享 AbortController) 拉取 required == true && vfs == true
        Host->>HTTP: fetch(resolveAssetUrl(entry.path), { signal })
        HTTP-->>Host: HTTP 200 ArrayBuffer（!response.ok 立即中止并报 AssetMissing）
        Host->>Host: 快筛 buf.byteLength === entry.bytes（不等立即中止并报 AssetIntegrityMismatch）
        Host->>Wasm: builder.stage_file(entry.path, Uint8Array(buf), entry.bytes, entry.blake3)
        Wasm->>Wasm: blake3::hash(bytes) 精确比对 64-hex（不等返回 AssetIntegrityMismatch）
        Wasm->>VFS: MemoryMount::insert(entry.path, bytes.to_vec())（JS 侧立即释放临时 buf）
    end
    Host->>Host: 5. 构建脚本 Blob Import Map 并完成一次性异步 import() 预链接
    Host->>Wasm: 6. boot_web_player(builder, prelinkedScripts, canvasEl, bootOptions)
    Wasm->>Wasm: 7. 纯内存读取清单/场景/.mcook，通过首帧六重门禁后发布 status = "Ready"
    opt 8. 后台 2 路低并发预取 required == false 次级场景资产并动态挂载至同一 Arc<MemoryMount>
        Host->>Wasm: verify_and_mount_deferred_file(...)
    end
```

---

### 2.4 首版 WebGPU Player（Canvas 2D 工程）支持范围矩阵与预算

#### 2.4.1 逐模块支持等级详表

| 领域分类 | 功能模块 / 组件 | 首版等级 | WebGPU (`wasm32`) 行为契约、降级机制与边界说明 |
| :--- | :--- | :---: | :--- |
| **Canvas 容器与缩放** | `UiCanvas`（`ScreenSpaceOverlay` / `ScreenSpaceCamera` / `WorldSpace`）与 `CanvasScaler` 全模式 | **完全支持** | 三模式投影、多 Canvas `sorting_order`、`pixel_perfect` 及 `ScaleWithScreenSize` 对数插值缩放与桌面逐像素一致 |
| **UI 布局与标准控件** | `RectTransform`、自动布局群组、`ContentSizeFitter`、`UiImage`、`UiText`、`UiButton`、`UiToggle`、`UiSlider`、`UiDropdown`、`UiScrollRect` | **完全支持** | 基于 `-srgb` 渲染视图消除圆角 SDF 与字形边缘 Gamma 色差；`UiText` 经内存 `Vfs` 注入随包兜底字体完整支持中英文混排；保留同帧瞬时点击序列 |
| **UI 文本编辑** | `UiInputField`（光标、选区、快捷键、`#me-ime-proxy` 中文 IME） | **降级运行** | 键盘编辑、选区与透明 `<textarea>` 中文预编辑／选词可用；系统剪贴板复制粘贴仅在用户 `Ctrl/Cmd + C/V/X` 手势事件内免弹窗生效 |
| **UI 遮罩裁剪** | `RectMask2D` / `UiImage.clip_children` 矩形裁剪 & `UiMask` Stencil 裁剪 | **完全支持** | 层次有向／轴对齐裁剪与 8-bit Stencil 嵌套模板遮罩在 WebGPU 原生运行 |
| **World 2D 渲染** | `SpriteRenderer`、`SpriteAtlas`、正交相机、`PixelPerfectCamera2D`、`Tilemap` / `Tile` / `RuleTile` | **完全支持** | 贴图与图集页烘焙为 `Rgba8Srgb` `MECOOK2R`；画家算法层序、瓦片 8 邻域拼接与像素相机低分上采样与桌面等价 |
| **2D 纹理绑定** | `TEXTURE_BINDING_ARRAY` Bindless 合批 | **降级运行** | WebGPU Core v1 无绑定数组，`BindlessTextureTable` 自动回退至 `slots_per_page = 1` 按纹理页切分批次，画面零差异；推荐使用 `SpriteAtlas` 合批 |
| **2D 动画／光照／粒子** | `Animator2D`、`Light2D` / `ShadowCaster2D`、`ParticleSystem2D` | **完全支持 / 粒子按需降级** | 2D 帧／属性动画与 2D 光照阴影完全等价；GPU Compute 粒子超出适配器存储缓冲限额时自动回退 CPU 粒子 |
| **物理与切场** | `PhysicsWorld2D`（`rapier2d 0.36.1`）与运行态切场（`me.scene.load` / `loadByIndex`） | **完全支持** | 单线程固定步 IEEE-754 `f32` 确定性求解；基于内存 `Vfs` 执行两阶段原子切场，次级资产失败时 100% 保留当前场景 |
| **脚本与音频** | `ScriptComponent`（`WebJsVm`）与 `me-audio`（WebAudio） | **脚本完全支持 / 音频降级** | 脚本共享 `staging.rs` 单槽隔离与异常写回滚（禁未转译 `.ts`）；音频在首次用户交互前驻留 `48 kHz` `MockBackend` 静默混音，交互后自动解锁硬件 WebAudio |
| **GPU 压缩与计时** | BC7/BC5 压缩纹理、`MECOOK02` 直读、`TIMESTAMP_QUERY` | **降级运行** | 构建期统一输出未压缩 `MECOOK2R` `Rgba8` + HTTP 压缩；浏览器关闭 `'timestamp-query'` 时自动跳过硬件计时查询 |
| **重型 3D 与原生专属能力** | 百 MB 级大型 3D GLB／实时 HDRI 烘焙、`std::fs`、`rfd`、`ScriptWatcher`、`tiny_http`、`SharedArrayBuffer`、WebGL2 回退 | **首版不支持** | 轻量静态网格（`MegaBuffer` `64 MiB / 32 MiB`）可运行，不支持重型 3D 流式场景；系统级模块编译期裁剪；无 WebGPU 环境明确报 `WebGpuUnsupported`，绝不回退半残 WebGL2 |

#### 2.4.2 首版 Canvas 2D Web 工程推荐预算

1. **启动必需集（`required_bytes`）**：未压缩总和推荐 `<= 64 MiB`（HTTP Brotli 传输体积通常 `<= 18 MiB`）；多关卡工程通过 `meproject.ron` 有序场景清单拆分，将次级场景资产置入 `required: false` 后台预取集。
2. **单张贴图与图集页尺寸**：宽高不超过 `4096 × 4096`，推荐 `SpriteAtlas` 页面尺寸为 **`2048 × 2048`**（单页含 mip 约 `21.3 MiB`，兼容全部 WebGPU Core v1 适配器的 `maxTextureDimension2D >= 8192` 下限）。

---

## 3. 浏览器 WebGPU 能力诊断、sRGB 表面对齐、启动回执与 Canvas 输入尺寸契约

### 3.1 WebGPU 分级能力探测、特性降级回退与设备丢失守卫

首版 Web Player 绑定真实浏览器 WebGPU 后端（`wgpu::Backends::BROWSER_WEBGPU`）。当 WebGPU 缺失、上下文不安全或适配器不可用时，宿主与 Wasm 运行时严禁静默吞掉异常，严禁私自回退至 WebGL2 或软件 Canvas2D。

#### 3.1.1 五级前置探测流水线

```mermaid
flowchart TD
    A["页面加载: 内联经典脚本初始化 WebLaunchReport(Booting, preflight)"] --> B{"location.protocol === 'file:' ?"}
    B -- "是" --> E1["Failed: FileProtocolUnsupported"]
    B -- "否" --> C{"window.isSecureContext === true ?"}
    C -- "否" --> E2["Failed: InsecureContext"]
    C -- "是" --> D{"'gpu' in navigator && navigator.gpu != null ?"}
    D -- "否" --> E3["Failed: WebGpuUnsupported"]
    D -- "是" --> F["wgpu::Instance(BROWSER_WEBGPU)<br/>requestAdapter(HighPerformance -> None 重试)"]
    F -- "返回 null / Err" --> E4["Failed: NoWebGpuAdapter"]
    F -- "获得 GPUAdapter (记录 AdapterInfo)" --> G["按适配器能力钳制 Features & Limits<br/>adapter.requestDevice()"]
    G -- "返回 Err / Reject" --> E5["Failed: DeviceRequestFailed"]
    G -- "获得 Device & Queue" --> H["立即挂载 ErrorScope + device.lost + uncapturederror<br/>进入清单校验、VFS 挂载、场景恢复与首帧闭环"]
```

1. **第 0a 级（`FileProtocolUnsupported`）**：内联经典 `<script>` 在模块脚本执行前拦截 `file:` 协议并展示本地 HTTP 启动指引。
2. **第 0b 级（`InsecureContext`）**：在检查 `'gpu' in navigator` **之前**校验 `window.isSecureContext === true`，防止局域网明文 `http://192.168.x.x` 因浏览器安全屏蔽 `navigator.gpu` 被误判为浏览器不支持 WebGPU。
3. **第 1 级（`WebGpuUnsupported`）**：安全上下文下若 `!("gpu" in navigator) || navigator.gpu === null`，报告 `WebGpuUnsupported`。
4. **第 2 级（`NoWebGpuAdapter`）**：`me_gpu::GpuDevice::new_for_surface_async` 先请求 `PowerPreference::HighPerformance`（`force_fallback_adapter: false`），为空时以 `PowerPreference::None` 重试一次；仍为空报告 `NoWebGpuAdapter`。成功时立即提取 `AdapterInfo` 写入回执。
5. **第 3 级（`DeviceRequestFailed`）**：将 `Limits` 向 `adapter.limits()` 向下钳制后调用 `request_device`，失败报告 `DeviceRequestFailed`。

#### 3.1.2 桌面专属特性优雅回退矩阵

| 特性 / 限制项 | 桌面端现状 | 浏览器 WebGPU 契约 | 引擎运行时回退机制 |
| :--- | :--- | :--- | :--- |
| `TEXTURE_BINDING_ARRAY` & 非一致索引 | 可用时开启多槽 Bindless | **严禁强制请求**（`supports_bindless_textures = false`） | `BindlessTextureTable` 自动回退 `slots_per_page = 1`；`OrderedQuadRenderer` 编译标准单纹理 `sprite_tex` 分支，按纹理页切分连续批次，严格保持画家算法遮挡顺序 |
| `TEXTURE_COMPRESSION_BC` | 普遍支持 BC7 / BC5 | **严禁作为前置条件**；按需探测 | 构建期统一输出未压缩 `MECOOK2R` `Rgba8Srgb` / `Rgba8Unorm`，macOS / iOS / Android WebGPU 100% 兼容 |
| `TIMESTAMP_QUERY` | 按适配器开启 | **可选探测**；支持 `?no_gpu_timestamps=1` 关闭 | 不可用时跳过 `QuerySet` 创建，仅统计确定性 Pass/Draw 序列与 CPU 耗时 |
| `MULTI_DRAW_INDIRECT_COUNT` | 按需探测 | **严禁请求** | 走标准实例化 `pass.draw` 与 `pass.draw_indexed` |
| `required_limits` 钳制 | 最高 `8192` 2D、`512 MiB` Buffer | 以 `Limits::default().using_alignment(adapter.limits())` 为基底向硬件上限取 `min`（`2D <= 8192`，`array_layers <= 256`，`storage <= 128 MiB`，`buffer <= 256 MiB`） | 继承硬件 Uniform/Storage 对齐步长，杜绝移动 GPU / Safari 拒绝创建设备 |
| `SceneRenderer` `MegaBuffer` | 硬件预分配 `256 MiB + 128 MiB` | `wasm32` 收敛为 **`64 MiB` 顶点 + `32 MiB` 索引** | 避免单 Buffer 触顶 WebGPU `256 MiB` 默认上限 |

#### 3.1.3 启动期 `ErrorScope` 与运行期 `device.lost` 守卫

1. **启动期 `ErrorScope` 门禁**：执行管线初始化与首帧 `frame 0` 提交前压入 `OutOfMemory` 与 `Validation` 两层 `ErrorScope`；首帧 `present` 后异步弹出，凡捕获到任何错误严禁发布 `Ready`，直接转入 `Failed`（`DeviceRequestFailed` 或 `WebGpuDeviceLost`）。
2. **设备丢失守卫**：页面卸载触发的 `DeviceLostReason::Destroyed` 静默退出；运行期因驱动重置（TDR）、休眠或显存耗尽触发的异常丢失立即停止主循环、清空输入与 IME 会话，更新回执为 `status = "Failed"`、`error_code = "WebGpuDeviceLost"` 并升起 `#me-error-overlay`。
3. **未捕获错误守卫**：运行期 `on_uncaptured_error` 记入 `report.gpu_errors`（环形上限 16 条）；遇到 `OutOfMemory`、`Internal` 或开启 `?strict_gpu=1` 时的 `Validation` 错误，立即以 `WebGpuDeviceLost` 停机报错。

---

### 3.2 浏览器非 sRGB 表面色差根因与 `view_formats` 零 Gamma 偏差配置

#### 3.2.1 半透明混合色差根因

浏览器 `navigator.gpu.getPreferredCanvasFormat()` 恒返回不带 `-srgb` 后缀的 `'bgra8unorm'` 或 `'rgba8unorm'`。若直接将该非 sRGB 格式作为管线渲染目标格式（`render_format`），会导致 `OrderedQuadRenderer` 虽然在片元末尾执行 `linear_to_srgb`，但 GPU 输出合并阶段（Output Merger）仍在 **Gamma 编码空间**而非线性光空间执行 `ALPHA_BLENDING`。以黑底上 $\alpha = 0.5$ 的白字抗锯齿边缘为例，桌面 `Rgba8UnormSrgb` 标准输出为 `188 / 255`，而非 sRGB 表面错误输出为 `128 / 255`（单通道色差高达 `-60 / 255`）。

#### 3.2.2 基础表面 UNORM + `view_formats` `-srgb` 双格式分离契约

Web Player 强制采用双格式分离配置：
1. **`surface_format`**：从 `surface.get_capabilities(&gpu.adapter).formats` 中选取 `Bgra8Unorm` 或 `Rgba8Unorm`（执行 `remove_srgb_suffix()`），赋值给 `SurfaceConfiguration.format`，满足浏览器合成器标准 sRGB 字节直通要求。
2. **`render_format`**：令 `render_format = surface_format.add_srgb_suffix()`（即 `Bgra8UnormSrgb` 或 `Rgba8UnormSrgb`，恒满足 `render_format.is_srgb() == true`），填入 **`SurfaceConfiguration.view_formats = vec![render_format]`**。
3. **不透明合成与垂直同步**：`SurfaceConfiguration.alpha_mode = CompositeAlphaMode::Opaque`（`#me-canvas` 背景 `#000`，阻断残余 $\alpha < 1$ 像素与网页背景二次混合），`present_mode = PresentMode::Fifo`。
4. **管线与每帧视图绑定**：管线初始化（`SceneRenderer::new`）与 `FrameTarget.format` 一律传入 `render_format`；每帧交换链纹理通过 `frame.texture.create_view(&TextureViewDescriptor { format: Some(render_format), .. })` 创建硬件 sRGB 视图，使相机清屏、World 2D、粒子与 Canvas UI 的线性空间混合同桌面 `HEADLESS_FORMAT = Rgba8UnormSrgb` 达成 **零 Gamma 偏差**。

---

### 3.3 结构化启动与错误回执协议（`WebLaunchReport`）

#### 3.3.1 `WebLaunchReport` 唯一权威 Schema（对齐桌面 `me_project::LaunchReport`）

```ts
export type WebLaunchStatus = "Booting" | "Ready" | "Failed";

export type WebBootStage =
  | "preflight"
  | "wasm_init"
  | "gpu_init"
  | "manifest_fetch"
  | "asset_preload"
  | "scene_restore"
  | "first_frame"
  | "running";

export type WebErrorCode =
  | "FileProtocolUnsupported"
  | "InsecureContext"
  | "WebGpuUnsupported"
  | "NoWebGpuAdapter"
  | "DeviceRequestFailed"
  | "ManifestFetchFailed"
  | "AssetMissing"
  | "AssetIntegrityMismatch"
  | "SceneLoadFailed"
  | "ScriptInitFailed"
  | "WebGpuDeviceLost";

export interface WebAdapterInfo {
  name: string;
  vendor: string;
  architecture: string;
  device: string;
  description: string;
  backend: "BrowserWebGpu";
  is_fallback_adapter: boolean;
  supports_bindless_textures: boolean;
  supports_bc_compression: boolean;
  supports_timestamp_query: boolean;
  slots_per_page: number;
  max_texture_dimension_2d: number;
  max_buffer_size: number;
}

export interface WebErrorDetail {
  url?: string;
  http_status?: number;
  asset_path?: string;
  asset_guid?: string;
  expected_hash?: string;
  actual_hash?: string;
  script_entry?: string;
  script_stack?: string;
  gpu_reason?: string;
  lost_after_frame?: number;
}

export interface WebLaunchReport {
  schema_version: 1;
  role: "Player";
  platform: "webgpu";
  backend: "BrowserWebGpu" | "None";
  session_id: string;
  status: WebLaunchStatus;
  boot_stage: WebBootStage;
  engine_version: string;
  build_id: string;
  project_name: string;
  startup_scene: string;
  adapter_info: WebAdapterInfo | null;
  surface_format: "bgra8unorm" | "rgba8unorm" | null;
  render_format: "bgra8unorm-srgb" | "rgba8unorm-srgb" | null;
  canvas_size_css: [number, number];
  target_size: [number, number];       // 物理渲染目标像素尺寸 [W_phys, H_phys]，对齐 PlayerCanvas::target_size()
  dpr: number;                         // 当前有效像素比 D_eff
  viewport_locked: boolean;
  rendered_frames: number;             // 已提交呈现帧计数
  fixed_steps: number;                 // 已执行固定仿真步计数
  ui_click_count: number;              // 当前会话 CanvasRuntime 已派发的 UiButton 点击总次数（初始为 0）
  boot_ms: number | null;
  error_code: WebErrorCode | null;
  message: string | null;              // 人类可读错误摘要（含 HTTP 状态码或校验原因）
  failed_asset: string | null;         // 恒等于 error_detail?.asset_path ?? null
  error_detail: WebErrorDetail | null;
  gpu_errors: Array<{ kind: "Validation" | "OutOfMemory" | "Internal"; message: string; frame: number }>;
}
```

#### 3.3.2 四路同步回执通道与首帧 `Ready` 六重门禁

1. **四路原子发布（`publishLaunchReport`）**：
   - `window.__MENGINE_LAUNCH_REPORT__`：内联经典脚本在页面首刻初始化 `Booting` 快照，每次更新递归 `Object.freeze` 并挂载为只读属性；
   - `window.dispatchEvent(new CustomEvent("mengine:launch-report", { detail }))`：供嵌入宿主与自动化无轮询监听；
   - 控制台单行日志：终态输出 `[MENGINE_WEB_REPORT] <单行JSON>`（`Ready` 用 `console.info`，`Failed` 用 `console.error`）；
   - DOM 覆盖层联动：`Booting` 显示 `#me-boot-overlay`；进入 `Ready` 立即隐藏 `#me-boot-overlay`（`#me-hud` 默认 `display: none`，仅在 `?hud=1` 或按 `F3` 时显示，严禁遮挡截图）；进入 `Failed` 立即隐藏 `#me-boot-overlay` 并显示 `#me-error-overlay`（`display: flex; visibility: visible; role="alert"`，设置 `data-error-code` 与 `data-boot-stage`，提供中文排障说明、「复制诊断 JSON」与「重新加载页面」按钮）。
2. **首帧 `Ready` 六重门禁**：仅当（1）WebGPU 设备与 `-srgb` 表面配置完成、（2）`mengine-web-manifest.json` 校验通过、（3）全部 `required == true` 资产下载并通过 `BLAKE3` 核验注入 `MemoryMount`、（4）场景快照恢复与脚本 `begin_play_session` 成功、（5）GPU 贴图与渲染管线编译完成、（6）首帧 `frame 0`（及可选 `?frames=N` 固定步进）完成提交呈现且启动 `ErrorScope` 清零（`rendered_frames >= 1`）后，才允许发布 `status = "Ready"`。

**Canvas 项目字体首帧（`task_678f02d0`）**

- 集成基线复用 `0a0a2c7` 的 `FontPack`、字体清单标记与 `assets/canvas-font-assets/` 正式夹具。编辑事务见 [字体规格 §3.4](canvas-font-assets.md#34-editor-检视面板与-transactionlog-单事务撤销契约)，Web 载荷与真值以同规格 §3.5、§4.2、§4.4 为准。`task_4bbc6c87` 的 Windows 与 Web 清单回执可复用，浏览器端需补实际生产 `pkg/me_web_player.js` 与 `pkg/me_web_player_bg.wasm`。
- 按 §2.3.2 将夹具的四个字体文件、配对侧车及 `ProjectSettings/FontSettings.ron` 作为必需 VFS 条目校验并挂载。运行时由同一个 `MemoryMount` 读取工程设置、侧车与字节，建立共享 Canvas 字体快照后才执行首帧布局、光栅和呈现。验收回执需关联挂载完成、字体快照建立和 `frame 0`，并核对选中字面、行文本与行宽、首选尺寸、实际矩形及字形采样。
- 运行实际导出包，在无头 Chromium 通过本地 HTTP 分别采集 `1280×720`、`1024×768`、`dpr=1` 的首帧。以 §4.2 正式 FA 夹具真值验收，包括 `85 px` 折行、回退字形与缺字空心框。派生包分别模拟缺失字体、侧车或已列入清单的设置文件，以及等长改字节的 BLAKE3 失败。负例按 §3.3.3 输出 `AssetMissing` 或 `AssetIntegrityMismatch`、失败路径及阶段，保持 `rendered_frames == 0`。
- 浏览器候选回执记录提交、工具链、浏览器与适配器、实际 WASM 路径与指纹、构建及验收命令和退出码、首帧报告及 PNG。原始证据写入 `tmp/docs-artifacts/`。`task_4bbc6c87` 的 Web 首帧补验以这份回执为前置，旧 Editor 像素复验沿原回执独立登记。

#### 3.3.3 标准 `WebErrorCode` 全集真值表（11 类）

| # | `error_code` | 触发阶段 | 精确触发条件 | `#me-error-overlay` 中文标题与指引摘要 | 必填诊断字段契约 |
| :-: | :--- | :--- | :--- | :--- | :--- |
| 1 | `FileProtocolUnsupported` | `preflight` | `location.protocol === "file:"` | 不支持通过 `file://` 直接打开；请启动本地静态 HTTP 服务访问 | `error_detail.url` 以 `"file:"` 开头 |
| 2 | `InsecureContext` | `preflight` | 非 `file:` 且 `isSecureContext === false` | 页面未运行在 HTTPS 或 `localhost`/`127.0.0.1` 安全上下文 | `error_detail.url` 非空 |
| 3 | `WebGpuUnsupported` | `preflight` | 安全上下文下 `!("gpu" in navigator) \|\| navigator.gpu === null` | 当前浏览器未启用或不支持 WebGPU；请使用 Chrome/Edge 113+ 或 Safari 18+ | `backend === "None"`, `adapter_info === null` |
| 4 | `NoWebGpuAdapter` | `gpu_init` | 高性能与默认两次 `requestAdapter` 均返回空 | 未找到可用 WebGPU 图形适配器；请检查显卡驱动或 `chrome://gpu` | `backend === "None"`, `adapter_info === null` |
| 5 | `DeviceRequestFailed` | `gpu_init` / `first_frame` | `requestDevice` 拒绝、Wasm 实例化失败或启动期 `ErrorScope` 报错 | WebGPU 逻辑设备或渲染管线初始化失败 | `error_detail.gpu_reason` 非空 |
| 6 | `ManifestFetchFailed` | `manifest_fetch` | `mengine-web-manifest.json` 网络失败、非 2xx、非法 JSON 或版本不兼容 | 工程构建清单加载失败；请检查静态服务路径或缓存 | `error_detail.url` 非空（有响应时含 `http_status`） |
| 7 | `AssetMissing` | `asset_preload` | 任一 `required: true` 资产返回 HTTP 404/非 2xx 或 `?scene=` 不在白名单 | 关键运行资产缺失或无法下载（显示缺失路径与状态码） | `failed_asset`、`error_detail.asset_path`、`url` 非空 |
| 8 | `AssetIntegrityMismatch` | `asset_preload` | 资产字节数或 `BLAKE3` 摘要与清单不一致，或 `MECOOK2R` 头校验失败 | 资产完整性校验未通过；请强制刷新缓存重试 | `failed_asset`、`expected_hash`、`actual_hash` 非空且不等 |
| 9 | `SceneLoadFailed` | `scene_restore` | `.mscene.bin` 反序列化失败、未知魔数或启动预检拒绝 | 启动场景解析或预检失败；请重新执行 `me-cli build` | `startup_scene` 与 `message` 非空 |
| 10 | `ScriptInitFailed` | `scene_restore` | 脚本预链接失败或首轮初始化回调抛出阻断异常 | 游戏脚本初始化异常；请查看调用栈详情 | `error_detail.script_entry` 非空 |
| 11 | `WebGpuDeviceLost` | `gpu_init`..`running` | 非主动销毁触发 `device.lost` 或运行期致命 `OutOfMemory`/`Internal` | WebGPU 图形设备连接已断开；请点击重新加载恢复 | `gpu_reason` 与 `lost_after_frame` 非空 |

---

### 3.4 Canvas 响应式 DPR 尺寸钳制与 URL 确定性锁定／自动化钩子契约

#### 3.4.1 响应式全窗口模式（默认 `viewport_locked = false`）

1. **双路观测器**：`#me-canvas`（`width: 100vw; height: 100vh; touch-action: none; user-select: none;`）同时挂载 `ResizeObserver`（优先读取 `devicePixelContentBoxSize`，回退 `Math.round(rect.width * rawDpr)`）与 `matchMedia("(resolution: ...dppx)")` 跨屏 DPI 变化监听。
2. **零尺寸挂起与 `8192` 等比钳制**：
   - 当容器折叠导致 $W_{\text{css}} \le 0$ 或 $H_{\text{css}} \le 0$ 时，严禁以 `0` 调用 `surface.configure`；向引擎推入 `CanvasEvent::Resize(0, 0)` 安全取消当前按住控件，并在主循环跳过当前帧交换链获取与渲染，待尺寸恢复为正后自动重配恢复。
   - 设硬件纹理上限 $M = \text{device.limits().max\_texture\_dimension\_2d}$，按统一比例因子 $s = \min(1.0, M / W_{\text{raw}}, M / H_{\text{raw}})$ 等比钳制物理尺寸 $W_{\text{phys}} = \text{clamp}(\lfloor W_{\text{raw}} \cdot s \rfloor, 1, M)$、$H_{\text{phys}} = \text{clamp}(\lfloor H_{\text{raw}} \cdot s \rfloor, 1, M)$，有效像素比 $D_{\text{eff}} = W_{\text{phys}} / W_{\text{css}}$。同一帧内多次缩放合并于下一帧入口一次性更新 `surface.configure`、`CanvasEvent::Dpi(D_eff)`、`CanvasEvent::Resize(W_phys, H_phys)` 与 `report.target_size`。

#### 3.4.2 URL 确定性锁定参数与无合成失真自动化接口

| URL 参数 / 全局函数 | 规格与行为契约 |
| :--- | :--- |
| `?width=<W>&height=<H>` | 成对正整数时激活 `viewport_locked = true`：停用 `ResizeObserver`，将 `#me-canvas` 固定为 `position: fixed; left: 0px; top: 0px; width: <W>px; height: <H>px;`（禁止 Flexbox 居中产生 `0.5px` 亚像素偏移） |
| `&dpr=<D>` | 合法范围 `[0.5, 4.0]`；当 `viewport_locked == true` 且省略 `dpr` 时强制默认 `dpr = 1.0`；当 `viewport_locked == false` 且显式传入 `?dpr=1` 时在响应式模式下锁定缩放倍率为 `1.0` |
| `&frames=<N>` | 非负整数，进入**确定性锁步模式**（对齐桌面 `me-player --frames N`）：停用自动墙钟帧循环；`frames=0` 执行布局刷新后渲染首帧，`frames=N` 推进 `N` 个固定步后渲染目标帧，发布 `Ready` 后挂起等待显式步进 |
| `&scene=<rel_path>` | 覆盖默认启动场景，必须在 `mengine-web-manifest.json` 打包场景白名单中精确命中，否则报 `AssetMissing` |
| `&hud=0\|1`、`&no_gpu_timestamps=1`、`&strict_gpu=1` | 控制 `#me-hud` 显隐、关闭硬件时间戳查询、启用运行期严格校验阻断 |
| `window.__MENGINE_CAPTURE_RGBA8__()` | 异步渲染当前帧至离屏 `Rgba8UnormSrgb`（`RENDER_ATTACHMENT \| COPY_SRC`）目标，按 `256` 字节行对齐拷贝回读并剥离行尾填充，返回 `Promise<{ width: number; height: number; rgba8: Uint8Array }>` |
| `window.__MENGINE_CAPTURE_PNG__()` | 调用 `__MENGINE_CAPTURE_RGBA8__()` 将紧凑 RGBA8 字节无损编码为 8-bit RGBA PNG，返回标准 Base64 字符串（规避浏览器页面合成器 ICC/HDR 色偏与 BGRA 交换） |
| `window.__MENGINE_ADVANCE_FRAMES__(count)` | 按到达顺序排空 `#me-canvas` 待处理输入队列（完整保留同帧内 `Pressed -> Released` 点击跳变），顺序推进 `count` 次固定步与渲染提交，在 `queue.onSubmittedWorkDone()` 完成后返回最新 `WebLaunchReport` |

---

### 3.5 DOM 输入事件到 `me-platform` / `CanvasRuntime` 保序映射契约

1. **指针坐标换算与拖拽捕获**：
   - 物理坐标统一按 $x_{\text{phys}} = (e.\text{clientX} - \text{rect.left}) \times (\text{canvas.width} / \text{rect.width})$、$y_{\text{phys}} = (e.\text{clientY} - \text{rect.top}) \times (\text{canvas.height} / \text{rect.height})$ 计算（兼容 `?dpr=` 覆盖、超 `8192` 钳制与页面缩放）。
   - `pointerdown` 调用 `setPointerCapture` 保证拖出画布仍保序接收 `pointermove` / `pointerup`；`contextmenu` 执行 `preventDefault()` 保障右键完整成对；`pointercancel` 推入 `PointerAction::Cancel`（严禁伪造 `Release` 误触发按钮点击）；`blur` 与 `visibilitychange(hidden)` 推入 `CanvasEvent::FocusLost` 清空保持键并将恢复首帧 `dt` 钳制在 `<= 0.1 s`。
2. **`WheelEvent` 三模式与方向符号取反**：
   - W3C `WheelEvent` 向下滚动为 `deltaY > 0`，与引擎内部 `winit` 约定（向下拨动 `wy < 0`）符号相反。桥接层必须先对 `(deltaX, deltaY)` 取反，再按 `deltaMode` 映射：`0 (PIXEL)` $\to$ `PhysicalPixels([-dx * D_eff, -dy * D_eff])`，`1 (LINE)` $\to$ `Lines([-dx, -dy])`，`2 (PAGE)` $\to$ `Lines([-dx * clamp(rect.w/24, 1, 100), -dy * clamp(rect.h/24, 1, 100)])`，并在 `#me-canvas` 上以 `{ passive: false }` 调用 `preventDefault()`。
3. **键盘映射与浏览器调试热键放行**：
   - 按物理位置 `KeyboardEvent.code` 映射 `me_platform::KeyCode`；`isComposing === true` 或 `keyCode === 229` 期间跳过物理键与字符派发。
   - **强制放行热键**：`F5`、`F11`、`F12`、`Ctrl/Cmd + R`、`Ctrl/Cmd + Shift + R`、`Ctrl + Shift + I/J/C`、`Cmd + Option + I/J/C` 以及 `#me-ime-proxy` 聚焦时的 `Ctrl/Cmd + C/V/X` 严禁 `preventDefault()`；画布聚焦时的 `Space`、`Arrow*`、`Tab`、`Backspace`、`Alt + ArrowLeft/Right` 必须拦截以防页面滚屏、焦点逃逸或历史后退。
4. **`#me-ime-proxy` 中文 IME 与防串焦契约**：
   - 聚焦可编辑 `UiInputField`（`request.allowed == true`）时，将透明 `<textarea id="me-ime-proxy">` 定位至光标候选框 CSS 坐标 $(x / D_{\text{eff}}, y / D_{\text{eff}})$ 并聚焦；密码框与数字框（`allowed == false`）拒绝 IME 预编辑与提交。
   - 每次焦点切换递增 `imeSessionGen`；`compositionstart` 锁定 `(compEntity, compGen)`，若 `compositionend` 到达时焦点已变更或失焦，直接丢弃迟到候选词，严禁串入新输入框。
5. **标准手柄对齐**：聚焦期间轮询 `navigator.getGamepads()`（`mapping === "standard"`），对左摇杆 `axes[1]` 取反匹配引擎 `+Y` 向上约定，并保留失焦重获焦点后的回中门禁（`left_stick.length() < 0.35`）。

---

## 4. 真实浏览器 GPU 后台验收、双分辨率像素真值与 Windows 构建回归规格

### 4.1 后台无干扰执行与磁盘零残留自清理规程

1. **零前台抢占红线**：
   - Windows 主机派生 `me-cli.exe`、`me-player.exe` 与 Chromium 浏览器子进程时，一律附加 `CREATE_NO_WINDOW`（`0x08000000`）。
   - 桌面参照组与 Windows 独立包回归统一调用 `me-player.exe --headless-capture <PNG>` 无窗口离屏入口。
   - 浏览器组启动本机 Edge（`msedge.exe`）或 Chrome（`chrome.exe`）时，强制传入 `--headless=new`、独立临时 `--user-data-dir=<dir>`（防止复用前台已打开浏览器会话抢占窗口）、`--enable-unsafe-webgpu --enable-features=Vulkan,WebGPU --ignore-gpu-blocklist`、`--force-device-scale-factor=1` 与 `--mute-audio`。
   - **禁止软件光栅化充当正向通过**：`WGP-01 ~ WGP-03` 中 `adapter_info.is_fallback_adapter` 必须为 `false`，且适配器标识不得匹配 `SwiftShader`、`llvmpipe`、`WARP` 或 `Microsoft Basic Render Driver`。
2. **最小夹具隔离与强制自清理**：
   - 全部临时产物限定于 `tmp/docs-artifacts/testing-batches/webgpu-player-build/`，严禁污染 `docs/` 或 `assets/`。
   - 组装仅含 `meproject.ron` 与 `assets/canvas-2d-mvp/**`（`< 500 KB`）的最小夹具工程 `fixture-project/`，禁止对仓库根目录整库执行构建。
   - 验证脚本在 `finally` 块强制删除 `fixture-project/`、`web-dist/`、`web-fault-*/`、`win-dist/`（含 `me-player.exe`）、`browser-profile-*/` 与临时抓图目录，仅保留 `< 16 KB` 的文本回执 `reports/verification-receipt.json`。

---

### 4.2 `canvas-2d-mvp` 双分辨率几何映射与跨端像素等价真值表

#### 4.2.1 正交相机与 `ScaleWithScreenSize` 双分辨率闭式参数

依据 `assets/canvas-2d-mvp/scenes/Main.mscene.ron`：
- **正交相机（`orthographic_size = 5.0`）**：可视世界高度 `10.0` 单位；`1280×720` 下 $PPU = 72.0\text{ px/unit}$、中心 `(640, 360)`；`1024×768` 下 $PPU = 76.8\text{ px/unit}$、中心 `(512, 384)`。
- **HUD 画布（`1920×1080`, `match = 0.5`）**：缩放因子 $s = \sqrt{(W/1920)\times(H/1080)}$；`1280×720` 下 $s = 2/3 \approx 0.666667$，`1024×768` 下 $s = 16/(15\sqrt{3}) \approx 0.615840$。

#### 4.2.2 双分辨率关键坐标、ROI 边界与点击前后 RGB 真值表

屏幕像素坐标以左上角 `(0, 0)` 为原点，右 `+X`、下 `+Y`：

| 校验要素（场景实体） | `1280×720` 物理坐标 / ROI | `1024×768` 物理坐标 / ROI | 点击前真值（`frames = 0`） | 点击 1 次后真值 | 单通道容差 / 判据 |
| :--- | :--- | :--- | :--- | :--- | :--- |
| 底部换层按钮点击点（`BottomCenter_SwapBtn` `#15`） | `(640, 666)`（框 `[533, 643]..[747, 688]`） | `(512, 717)`（框 `[413, 697]..[611, 738]`） | `ui_click_count == 0` | `ui_click_count == 1` | 计数精确相等 |
| Sprite 重叠采样点（`Sprite_Hero` `#4` 叠 `Sprite_Crate` `#3`） | `(625, 367)` | `(496, 391)` | 青蓝色 RGB `(6, 182, 212)`（木箱 `order=1` 在后） | 琥珀色 RGB `(245, 158, 11)`（木箱 `order=10` 在前） | `\|C - C_truth\| <= 2`（`/ 255`），`A == 255` |
| 左上状态文本区（`Status_CounterText` `#13`） | `[32, 53] .. [317, 77]` | `[30, 49] .. [293, 71]` | `"Clicks: 0 \| Crate Order: 1 (Behind)"` | `"Clicks: 1 \| Crate Order: 10 (Front)"` | 同端点击前后 `max(\|ΔC\|) >= 16` 变化像素数：`1280×720 >= 40`，`1024×768 >= 35` |
| 右上 UI 徽章区（`TopRight_BadgeIcon` `#14`） | `[1195, 21] .. [1259, 85]` | `[945, 20] .. [1004, 79]` | 盾徽贴图正常渲染（零洋红色块） | 与点击前逐像素一致 | 同端前后 `MaxChannelDiff == 0` |
| 世界前景盾徽点（`Sprite_FgBadge` `#5`，`Foreground` 层） | `(680, 407)` | `(554, 434)` | `Foreground` 层不被 `Gameplay` 层遮挡 | 与点击前逐像素一致 | 同端前后 `MaxChannelDiff == 0` |

#### 4.2.3 Web `BrowserWebGpu` 与桌面 `me-player.exe` 跨端像素等价 6 项硬指标

同一分辨率与同一仿真步下的 Web 捕获图 $I_{\text{web}}$ 与桌面离屏图 $I_{\text{win}}$ 必须同时满足：
1. 解码尺寸严格等于 `(W, H)`，且全图 100% 像素 `Alpha == 255`；
2. 全图洋红缺图占位像素（`R >= 250 && G <= 5 && B >= 250`）总数精确为 **`0`**；
3. 重叠采样点与按钮中心点跨端通道最大误差 `<= 2 / 255`；
4. 整幅平均绝对误差 $\text{MAE}_{\text{RGB}} \le 0.50$（量纲 `[0, 255]`）；
5. 全图满足 $\max_{c \in \{R,G,B\}} |\Delta c| \le 2$ 的像素占比 **`>= 99.5%`**；
6. 全图全局最大单通道误差（含字形与 SDF 圆角 1px 抗锯齿边缘）`MaxChannelDiff <= 8`（`/ 255`）。

---

### 4.3 五大必测验收场景与预期契约（`WGP-01 ~ WGP-05`）

| 编号 | 验收场景 | 核心执行命令 / 操作 | 预期通过标准 |
| :--- | :--- | :--- | :--- |
| **`WGP-01`** | 真实硬件 GPU 浏览器启动与 `Ready` 回执 | `me-cli build <fixture> --target web-wasm --out <web_dist>`；本地 `127.0.0.1:<port>` 静态服务承载，无头 Chromium 打开 `?width=1280&height=720&dpr=1` | `status === "Ready"`、`backend === "BrowserWebGpu"`、`render_format` 以 `"-srgb"` 结尾、`adapter_info.is_fallback_adapter === false`（非软件适配器）、`target_size == [1280, 720]`、`error_code === null`、未捕获异常与 `gpu_errors` 均为 `0` |
| **`WGP-02`** | `1280×720` 与 `1024×768` 双分辨率首帧等价 | Web 打开 `?frames=0&width=<W>&height=<H>&dpr=1` 调 `__MENGINE_CAPTURE_PNG__()`，对比 `me-player --frames 0 --headless-capture` | 两档分辨率均满足 §4.2.2 首帧真值（重叠点 `(6, 182, 212) ± 2`）与 §4.2.3 全部 6 项跨端等价阈值（`MAE_RGB <= 0.50`、达标率 `>= 99.5%`、缺图色块 `== 0`） |
| **`WGP-03`** | Canvas 真实指针点击、状态同步与动态缩放 | ① `1280×720` 真实点击 `(640, 666)` 推进 1 帧；② `1024×768` 点击 `(512, 717)` 推进 1 帧；③ 响应式 `?frames=0&dpr=1` 下 `1280×720` 点击 1 次后缩放视口至 `1024×768` 再点击 `(512, 717)` | ①② `ui_click_count == 1`，重叠点翻转为 `(245, 158, 11) ± 2`，状态文本变化像素达标，徽章区不变，与桌面 `--simulate-click` 图像满足 `MAE_RGB <= 0.50`；③ 缩放后 `target_size == [1024, 768]` 无崩溃，二次点击后 `ui_click_count == 2` 且 `(496, 391)` 翻回 `(6, 182, 212) ± 2` |
| **`WGP-04`** | 资源缺失、字节篡改与无 WebGPU 错误契约 | ① 删 `Main.mscene.bin`（`04a1`）与删首个 `.mcook`（`04a2`）；② 异或翻转 `Main.mscene.bin` 首字节破坏 `BLAKE3`（`04b`）；③ `--disable-features=WebGPU --disable-gpu` 打开（`04c`） | 四组均在 `<= 10 s` 内收敛为 `status === "Failed"`，依次报 `"AssetMissing"`（含 `failed_asset`）、`"AssetIntegrityMismatch"`、`"WebGpuUnsupported"`；`#me-error-overlay` 可见（宽高 `>= 240×80`）且 `#me-boot-overlay` 已隐藏，未捕获 JS 异常 `== 0` |
| **`WGP-05`** | Windows 独立 Player 构建零回归 | `me-cli build <fixture> --target windows --out <win_dist>`，直接运行 `<win_dist>/me-player.exe --project <win_dist>` 执行双分辨率首帧与 `--simulate-click` 四组离屏抓图 | `me-player.exe`、`meproject.ron`、`build-manifest.ron`、`Main.mscene.bin` 齐全；四张输出图与源工程直接抓帧逐像素 **100% 比特级一致**（`MAE_RGB == 0.0` 且 `MaxChannelDiff == 0`） |

#### 命令行复现速查（Windows PowerShell）

```powershell
# 1. 编译主机 CLI 与桌面 Player
cargo build --locked --release -p me-cli -p me-player

# 2. 构建 WebGPU 包与 Windows 独立包（基于最小夹具工程）
$root = 'tmp/docs-artifacts/testing-batches/webgpu-player-build'
.\target\release\me-cli.exe build "$root/fixture-project" --target web-wasm --out "$root/web-dist"
.\target\release\me-cli.exe build "$root/fixture-project" --target windows  --out "$root/win-dist"

# 3. 执行全自动后台硬件 WebGPU + 双端等价 + 故障注入 + Windows 回归验证（含自动清理）
python scripts/verify-webgpu-player-build.py
```

---

### 4.4 后台自动化验证脚本规格与批次测试登记规范

#### 4.4.1 参考验证脚本（`scripts/verify-webgpu-player-build.py`）

该脚本仅依赖 Python 3 标准库（内置本地静态 HTTP 服务、RFC 6455 CDP WebSocket 客户端与无损 PNG 解码器），全程使用 `CREATE_NO_WINDOW` 并在结束时自动清理全部二进制与浏览器配置目录：

```python
#!/usr/bin/env python3
"""Headless hardware WebGPU & Windows regression verifier (WGP-01 .. WGP-05)."""

from __future__ import annotations

import argparse
import base64
import functools
import http.server
import json
import os
import re
import shutil
import socket
import struct
import subprocess
import sys
import threading
import time
import urllib.request
import zlib
from pathlib import Path

CREATE_NO_WINDOW = 0x08000000 if os.name == "nt" else 0
REPO_ROOT = Path(__file__).resolve().parent.parent
ARTIFACT_ROOT = REPO_ROOT / "tmp" / "docs-artifacts" / "testing-batches" / "webgpu-player-build"

MIME_OVERRIDES = {
    ".wasm": "application/wasm",
    ".js": "text/javascript; charset=utf-8",
    ".mjs": "text/javascript; charset=utf-8",
    ".html": "text/html; charset=utf-8",
    ".json": "application/json; charset=utf-8",
    ".ron": "text/plain; charset=utf-8",
    ".meta": "text/plain; charset=utf-8",
    ".bin": "application/octet-stream",
    ".mcook": "application/octet-stream",
    ".ttf": "font/ttf",
}

SPECS = {
    "1280x720": {
        "width": 1280,
        "height": 720,
        "click": (640, 666),
        "overlap": (625, 367),
        "status_roi": (32, 53, 317, 77),
        "status_min_changed": 40,
        "badge_roi": (1195, 21, 1259, 85),
        "fg_badge": (680, 407),
    },
    "1024x768": {
        "width": 1024,
        "height": 768,
        "click": (512, 717),
        "overlap": (496, 391),
        "status_roi": (30, 49, 293, 71),
        "status_min_changed": 35,
        "badge_roi": (945, 20, 1004, 79),
        "fg_badge": (554, 434),
    },
}
RGB_INITIAL = (6, 182, 212)
RGB_SWAPPED = (245, 158, 11)


def find_browser() -> Path:
    env_bin = os.environ.get("MENGINE_VERIFY_BROWSER")
    candidates = [Path(env_bin)] if env_bin else []
    for prog in (os.environ.get("ProgramFiles(x86)"), os.environ.get("ProgramFiles"), os.environ.get("LOCALAPPDATA")):
        if prog:
            base = Path(prog)
            candidates.extend([
                base / "Microsoft/Edge/Application/msedge.exe",
                base / "Google/Chrome/Application/chrome.exe",
            ])
    for name in ("msedge", "google-chrome", "chromium", "chrome"):
        found = shutil.which(name)
        if found:
            candidates.append(Path(found))
    for path in candidates:
        if path and path.is_file():
            return path
    raise RuntimeError("No local Chromium browser (msedge/chrome) found")


def run_cmd(cmd: list[str], cwd: Path = REPO_ROOT) -> str:
    proc = subprocess.run(
        cmd, cwd=str(cwd), capture_output=True, text=True,
        encoding="utf-8", errors="replace", creationflags=CREATE_NO_WINDOW,
    )
    if proc.returncode != 0:
        raise RuntimeError(f"Command failed ({proc.returncode}): {' '.join(cmd)}\n{proc.stdout}\n{proc.stderr}")
    return proc.stdout


def free_port() -> int:
    with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as s:
        s.bind(("127.0.0.1", 0))
        return int(s.getsockname()[1])


class QuietStaticHandler(http.server.SimpleHTTPRequestHandler):
    def end_headers(self) -> None:
        self.send_header("Cache-Control", "no-store")
        super().end_headers()

    def guess_type(self, path: str) -> str:
        return MIME_OVERRIDES.get(Path(path).suffix.lower()) or super().guess_type(path)

    def log_message(self, fmt: str, *args: object) -> None:
        pass


class StaticServer:
    def __init__(self, directory: Path) -> None:
        handler = functools.partial(QuietStaticHandler, directory=str(directory))
        self.httpd = http.server.ThreadingHTTPServer(("127.0.0.1", 0), handler)
        self.port = int(self.httpd.server_address[1])
        self.thread = threading.Thread(target=self.httpd.serve_forever, daemon=True)

    def __enter__(self) -> "StaticServer":
        self.thread.start()
        return self

    def __exit__(self, *_: object) -> None:
        self.httpd.shutdown()
        self.httpd.server_close()


class CdpClient:
    def __init__(self, ws_url: str) -> None:
        m = re.match(r"^ws://127\.0\.0\.1:(\d+)(/.*)$", ws_url)
        if not m:
            raise ValueError(f"Unexpected CDP ws_url: {ws_url}")
        port, path = int(m.group(1)), m.group(2)
        self.sock = socket.create_connection(("127.0.0.1", port), timeout=20.0)
        key = base64.b64encode(os.urandom(16)).decode("ascii")
        req = (
            f"GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n"
            "Upgrade: websocket\r\nConnection: Upgrade\r\n"
            f"Sec-WebSocket-Key: {key}\r\nSec-WebSocket-Version: 13\r\n\r\n"
        )
        self.sock.sendall(req.encode("ascii"))
        header = b""
        while b"\r\n\r\n" not in header:
            chunk = self.sock.recv(4096)
            if not chunk:
                raise RuntimeError("CDP handshake closed prematurely")
            header += chunk
        self._buf = header.split(b"\r\n\r\n", 1)[1]
        self._next_id = 0
        self.exceptions: list[str] = []

    def close(self) -> None:
        try:
            self.sock.close()
        except OSError:
            pass

    def _recv_exact(self, n: int) -> bytes:
        while len(self._buf) < n:
            chunk = self.sock.recv(65536)
            if not chunk:
                raise RuntimeError("CDP socket closed")
            self._buf += chunk
        out, self._buf = self._buf[:n], self._buf[n:]
        return out

    def _send_frame(self, payload: bytes, opcode: int = 0x1) -> None:
        mask = os.urandom(4)
        length = len(payload)
        head = bytearray([0x80 | opcode])
        if length < 126:
            head.append(0x80 | length)
        elif length < 65536:
            head.append(0x80 | 126)
            head.extend(struct.pack(">H", length))
        else:
            head.append(0x80 | 127)
            head.extend(struct.pack(">Q", length))
        head.extend(mask)
        self.sock.sendall(bytes(head) + bytes(b ^ mask[i & 3] for i, b in enumerate(payload)))

    def _recv_message(self) -> dict:
        while True:
            b0, b1 = self._recv_exact(2)
            opcode, masked, length = b0 & 0x0F, bool(b1 & 0x80), b1 & 0x7F
            if length == 126:
                (length,) = struct.unpack(">H", self._recv_exact(2))
            elif length == 127:
                (length,) = struct.unpack(">Q", self._recv_exact(8))
            mask = self._recv_exact(4) if masked else b""
            data = self._recv_exact(length)
            if masked:
                data = bytes(b ^ mask[i & 3] for i, b in enumerate(data))
            if opcode == 0x9:
                self._send_frame(data, opcode=0xA)
                continue
            if opcode == 0x8:
                raise RuntimeError("CDP WebSocket closed")
            return json.loads(data.decode("utf-8"))

    def call(self, method: str, params: dict | None = None) -> dict:
        self._next_id += 1
        call_id = self._next_id
        self._send_frame(json.dumps({"id": call_id, "method": method, "params": params or {}}).encode("utf-8"))
        while True:
            msg = self._recv_message()
            if msg.get("method") == "Runtime.exceptionThrown":
                self.exceptions.append(json.dumps(msg.get("params", {}).get("exceptionDetails", {})))
                continue
            if "method" in msg:
                continue
            if msg.get("id") == call_id:
                if "error" in msg:
                    raise RuntimeError(f"CDP {method} error: {msg['error']}")
                return msg.get("result", {})

    def eval_js(self, expression: str, await_promise: bool = True) -> object:
        res = self.call("Runtime.evaluate", {"expression": expression, "awaitPromise": await_promise, "returnByValue": True})
        if "exceptionDetails" in res:
            raise RuntimeError(f"JS evaluation threw: {res['exceptionDetails']}")
        return res.get("result", {}).get("value")


class BrowserHarness:
    def __init__(self, browser_bin: Path, profile_dir: Path, width: int, height: int, enable_webgpu: bool = True) -> None:
        self.profile_dir = profile_dir
        self.profile_dir.mkdir(parents=True, exist_ok=True)
        self.cdp_port = free_port()
        args = [
            str(browser_bin), "--headless=new", f"--user-data-dir={self.profile_dir}",
            f"--remote-debugging-port={self.cdp_port}", "--remote-allow-origins=*",
            "--force-device-scale-factor=1", f"--window-size={width},{height}",
            "--no-first-run", "--no-default-browser-check", "--mute-audio",
        ]
        if enable_webgpu:
            args.extend(["--enable-unsafe-webgpu", "--enable-features=Vulkan,WebGPU", "--ignore-gpu-blocklist"])
        else:
            args.extend(["--disable-features=WebGPU", "--disable-gpu"])
        self.proc = subprocess.Popen(
            args + ["about:blank"], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, creationflags=CREATE_NO_WINDOW
        )
        self.cdp = self._connect_page_target()
        self.cdp.call("Page.enable")
        self.cdp.call("Runtime.enable")
        self.set_viewport(width, height)

    def _connect_page_target(self) -> CdpClient:
        deadline = time.monotonic() + 15.0
        while time.monotonic() < deadline:
            try:
                with urllib.request.urlopen(f"http://127.0.0.1:{self.cdp_port}/json/list", timeout=1.0) as resp:
                    for t in json.loads(resp.read().decode("utf-8")):
                        if t.get("type") == "page" and "webSocketDebuggerUrl" in t:
                            return CdpClient(t["webSocketDebuggerUrl"])
            except Exception:
                time.sleep(0.1)
        raise RuntimeError("Timed out connecting to headless Chromium CDP endpoint")

    def set_viewport(self, width: int, height: int) -> None:
        self.cdp.call("Emulation.setDeviceMetricsOverride", {"width": width, "height": height, "deviceScaleFactor": 1, "mobile": False})

    def open_and_wait(self, url: str, timeout_s: float = 15.0) -> dict:
        self.cdp.exceptions.clear()
        self.cdp.call("Page.navigate", {"url": url})
        deadline = time.monotonic() + timeout_s
        last_report = None
        while time.monotonic() < deadline:
            last_report = self.cdp.eval_js("window.__MENGINE_LAUNCH_REPORT__ || null", await_promise=False)
            if isinstance(last_report, dict) and last_report.get("status") in ("Ready", "Failed"):
                return last_report
            time.sleep(0.1)
        raise RuntimeError(f"Timed out waiting for launch report at {url}; last={last_report}")

    def click_canvas(self, x: int, y: int) -> None:
        self.cdp.call("Input.dispatchMouseEvent", {"type": "mouseMoved", "x": x, "y": y})
        self.cdp.call("Input.dispatchMouseEvent", {"type": "mousePressed", "x": x, "y": y, "button": "left", "buttons": 1, "clickCount": 1})
        self.cdp.call("Input.dispatchMouseEvent", {"type": "mouseReleased", "x": x, "y": y, "button": "left", "buttons": 0, "clickCount": 1})

    def capture_png(self, out_path: Path) -> None:
        b64 = self.cdp.eval_js(
            "(async () => {"
            "  const raw = await window.__MENGINE_CAPTURE_PNG__();"
            "  return String(raw).replace(/^data:image\\/png;base64,/, '');"
            "})()",
            await_promise=True,
        )
        out_path.parent.mkdir(parents=True, exist_ok=True)
        out_path.write_bytes(base64.b64decode(str(b64)))

    def close(self) -> None:
        self.cdp.close()
        self.proc.terminate()
        try:
            self.proc.wait(timeout=5.0)
        except subprocess.TimeoutExpired:
            self.proc.kill()


def decode_png_rgba(path: Path) -> tuple[int, int, bytes]:
    try:
        from PIL import Image  # type: ignore
        with Image.open(path) as im:
            rgba = im.convert("RGBA")
            return rgba.width, rgba.height, rgba.tobytes()
    except ImportError:
        pass
    data = path.read_bytes()
    if data[:8] != b"\x89PNG\r\n\x1a\n":
        raise ValueError(f"Invalid PNG signature: {path}")
    pos, width, height, color_type, idat = 8, 0, 0, 6, bytearray()
    while pos < len(data):
        (length,) = struct.unpack(">I", data[pos : pos + 4])
        ctype = data[pos + 4 : pos + 8]
        chunk = data[pos + 8 : pos + 8 + length]
        pos += 12 + length
        if ctype == b"IHDR":
            width, height, bit_depth, color_type, comp, filt, interlace = struct.unpack(">IIBBBBB", chunk)
            if bit_depth != 8 or comp != 0 or filt != 0 or interlace != 0 or color_type not in (2, 6):
                raise ValueError(f"Unsupported PNG format in {path}")
        elif ctype == b"IDAT":
            idat.extend(chunk)
        elif ctype == b"IEND":
            break
    bpp = 4 if color_type == 6 else 3
    stride = width * bpp
    raw = zlib.decompress(bytes(idat))
    out, prev, src = bytearray(width * height * 4), bytearray(stride), 0
    for y in range(height):
        ftype = raw[src]
        cur = bytearray(raw[src + 1 : src + 1 + stride])
        src += 1 + stride
        if ftype == 1:
            for i in range(bpp, stride):
                cur[i] = (cur[i] + cur[i - bpp]) & 0xFF
        elif ftype == 2:
            for i in range(stride):
                cur[i] = (cur[i] + prev[i]) & 0xFF
        elif ftype == 3:
            for i in range(stride):
                a = cur[i - bpp] if i >= bpp else 0
                cur[i] = (cur[i] + ((a + prev[i]) >> 1)) & 0xFF
        elif ftype == 4:
            for i in range(stride):
                a = cur[i - bpp] if i >= bpp else 0
                b, c = prev[i], (prev[i - bpp] if i >= bpp else 0)
                p = a + b - c
                pa, pb, pc = abs(p - a), abs(p - b), abs(p - c)
                pr = a if (pa <= pb and pa <= pc) else (b if pb <= pc else c)
                cur[i] = (cur[i] + pr) & 0xFF
        prev = cur
        dst = y * width * 4
        if bpp == 4:
            out[dst : dst + stride] = cur
        else:
            for x in range(width):
                out[dst + x * 4 : dst + x * 4 + 4] = bytes([cur[x * 3], cur[x * 3 + 1], cur[x * 3 + 2], 255])
    return width, height, bytes(out)


def pixel_rgba(buf: bytes, width: int, x: int, y: int) -> tuple[int, int, int, int]:
    idx = (y * width + x) * 4
    return buf[idx], buf[idx + 1], buf[idx + 2], buf[idx + 3]


def assert_rgb_close(actual: tuple[int, int, int, int], expected: tuple[int, int, int], tol: int, label: str) -> None:
    if actual[3] != 255 or any(abs(actual[i] - expected[i]) > tol for i in range(3)):
        raise AssertionError(f"{label}: expected RGB {expected}±{tol} (A=255), got RGBA {actual}")


def compare_frames(web_png: Path, win_png: Path, expected_w: int, expected_h: int) -> dict:
    w1, h1, b1 = decode_png_rgba(web_png)
    w2, h2, b2 = decode_png_rgba(win_png)
    if (w1, h1) != (expected_w, expected_h) or (w2, h2) != (expected_w, expected_h):
        raise AssertionError(f"Size mismatch: web={(w1, h1)} win={(w2, h2)} expected={(expected_w, expected_h)}")
    total_px = expected_w * expected_h
    abs_sum = within_2 = max_diff = magenta_px = non_opaque_px = 0
    for idx in range(0, total_px * 4, 4):
        r1, g1, bl1, a1 = b1[idx], b1[idx + 1], b1[idx + 2], b1[idx + 3]
        r2, g2, bl2 = b2[idx], b2[idx + 1], b2[idx + 2]
        if a1 != 255:
            non_opaque_px += 1
        if r1 >= 250 and g1 <= 5 and bl1 >= 250:
            magenta_px += 1
        dr, dg, db = abs(r1 - r2), abs(g1 - g2), abs(bl1 - bl2)
        abs_sum += dr + dg + db
        md = max(dr, dg, db)
        if md <= 2:
            within_2 += 1
        if md > max_diff:
            max_diff = md
    return {
        "mae_rgb": round(abs_sum / (3.0 * total_px), 5),
        "pass_ratio_le_2": round(within_2 / total_px, 6),
        "max_channel_diff": max_diff,
        "magenta_pixels": magenta_px,
        "non_opaque_pixels": non_opaque_px,
    }


def roi_diff_stats(buf_a: bytes, buf_b: bytes, width: int, roi: tuple[int, int, int, int], threshold: int = 16) -> tuple[int, int]:
    x0, y0, x1, y1 = roi
    changed = max_d = 0
    for y in range(y0, y1 + 1):
        for x in range(x0, x1 + 1):
            idx = (y * width + x) * 4
            md = max(abs(buf_a[idx + c] - buf_b[idx + c]) for c in range(3))
            if md >= threshold:
                changed += 1
            if md > max_d:
                max_d = md
    return changed, max_d


def stage_minimal_project(fixture_dir: Path) -> None:
    if fixture_dir.exists():
        shutil.rmtree(fixture_dir)
    shutil.copytree(REPO_ROOT / "assets" / "canvas-2d-mvp", fixture_dir / "assets" / "canvas-2d-mvp")
    manifest = (
        '(\n'
        '    schema_version: 1,\n'
        '    name: "Canvas2DMvpVerify",\n'
        '    engine_version: "2.0.0-alpha.0",\n'
        '    template: Some(Canvas2D),\n'
        '    startup_scene: "assets/canvas-2d-mvp/scenes/Main.mscene.ron",\n'
        '    script_entry: "",\n'
        ')\n'
    )
    (fixture_dir / "meproject.ron").write_text(manifest, encoding="utf-8")


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--web-target", default="web-wasm", help="Target passed to me-cli build")
    parser.add_argument("--keep-captures", action="store_true", help="Retain PNG captures for inspection")
    args = parser.parse_args()

    fixture_dir = ARTIFACT_ROOT / "fixture-project"
    web_dist = ARTIFACT_ROOT / "web-dist"
    web_missing = ARTIFACT_ROOT / "web-fault-missing"
    web_missing_tex = ARTIFACT_ROOT / "web-fault-missing-tex"
    web_corrupt = ARTIFACT_ROOT / "web-fault-corrupt"
    win_dist = ARTIFACT_ROOT / "win-dist"
    cap_dir = ARTIFACT_ROOT / "captures"
    prof_gpu = ARTIFACT_ROOT / "browser-profile-gpu"
    prof_nogpu = ARTIFACT_ROOT / "browser-profile-nogpu"
    receipt_path = ARTIFACT_ROOT / "reports" / "verification-receipt.json"

    receipt: dict = {"status": "Running", "cases": {}}
    browser_bin = find_browser()

    try:
        ARTIFACT_ROOT.mkdir(parents=True, exist_ok=True)
        stage_minimal_project(fixture_dir)

        run_cmd(["cargo", "build", "--locked", "--release", "-p", "me-cli", "-p", "me-player"])
        me_cli = REPO_ROOT / "target" / "release" / ("me-cli.exe" if os.name == "nt" else "me-cli")
        me_player = REPO_ROOT / "target" / "release" / ("me-player.exe" if os.name == "nt" else "me-player")

        for d in (web_dist, win_dist, cap_dir):
            if d.exists():
                shutil.rmtree(d)
        cap_dir.mkdir(parents=True, exist_ok=True)

        run_cmd([str(me_cli), "build", str(fixture_dir), "--target", args.web_target, "--out", str(web_dist)])
        run_cmd([str(me_cli), "build", str(fixture_dir), "--target", "windows", "--out", str(win_dist)])
        assert (web_dist / "mengine-web-manifest.json").is_file(), "Missing mengine-web-manifest.json"

        scene_rel = "assets/canvas-2d-mvp/scenes/Main.mscene.ron"
        for tag, sp in SPECS.items():
            w, h = str(sp["width"]), str(sp["height"])
            cx, cy = sp["click"]
            run_cmd([str(me_player), "--project", ".", "--scene", scene_rel, "--width", w, "--height", h,
                     "--frames", "0", "--headless-capture", str(cap_dir / f"win-{tag}-f0.png")])
            run_cmd([str(me_player), "--project", ".", "--scene", scene_rel, "--width", w, "--height", h,
                     "--simulate-click", f"{cx},{cy}", "--headless-capture", str(cap_dir / f"win-{tag}-click1.png")])

        with StaticServer(web_dist) as srv:
            base_url = f"http://127.0.0.1:{srv.port}/index.html"
            bh = BrowserHarness(browser_bin, prof_gpu, 1280, 720, enable_webgpu=True)
            try:
                # WGP-01: Real hardware WebGPU launch & Ready report
                rep01 = bh.open_and_wait(f"{base_url}?width=1280&height=720&dpr=1&strict_gpu=1")
                info = rep01.get("adapter_info") or {}
                desc = f"{info.get('name', '')} {info.get('vendor', '')} {info.get('description', '')}".strip()
                assert rep01.get("status") == "Ready", f"WGP-01 status: {rep01}"
                assert rep01.get("backend") == "BrowserWebGpu", f"WGP-01 backend: {rep01}"
                assert str(rep01.get("render_format", "")).endswith("-srgb"), f"WGP-01 render_format: {rep01}"
                assert desc and not info.get("is_fallback_adapter", False), f"WGP-01 invalid adapter: {info}"
                assert not re.search(r"SwiftShader|llvmpipe|WARP|Basic Render Driver", desc, re.I), f"Software GPU rejected: {desc}"
                assert rep01.get("target_size") == [1280, 720] and rep01.get("dpr") == 1, f"WGP-01 size: {rep01}"
                assert not bh.cdp.exceptions and not rep01.get("gpu_errors"), "WGP-01 uncaught/GPU errors present"
                receipt["cases"]["WGP-01"] = {"passed": True, "adapter": info, "render_format": rep01.get("render_format")}

                # WGP-02 & WGP-03a/b: Dual-resolution first-frame parity & Canvas pointer click
                wgp02_metrics, wgp03_metrics = {}, {}
                for tag, sp in SPECS.items():
                    w, h = sp["width"], sp["height"]
                    bh.set_viewport(w, h)
                    rep_f0 = bh.open_and_wait(f"{base_url}?frames=0&width={w}&height={h}&dpr=1&strict_gpu=1")
                    assert rep_f0.get("status") == "Ready" and rep_f0.get("fixed_steps") == 0
                    web_f0 = cap_dir / f"web-{tag}-f0.png"
                    bh.capture_png(web_f0)
                    m_f0 = compare_frames(web_f0, cap_dir / f"win-{tag}-f0.png", w, h)
                    _, _, buf_f0 = decode_png_rgba(web_f0)
                    assert_rgb_close(pixel_rgba(buf_f0, w, *sp["overlap"]), RGB_INITIAL, 2, f"WGP-02 {tag} f0 overlap")
                    assert m_f0["magenta_pixels"] == 0 and m_f0["non_opaque_pixels"] == 0
                    assert m_f0["mae_rgb"] <= 0.50 and m_f0["pass_ratio_le_2"] >= 0.995 and m_f0["max_channel_diff"] <= 8
                    wgp02_metrics[tag] = m_f0

                    bh.click_canvas(*sp["click"])
                    rep_c1 = bh.cdp.eval_js("window.__MENGINE_ADVANCE_FRAMES__(1)", await_promise=True)
                    assert isinstance(rep_c1, dict) and rep_c1.get("ui_click_count") == 1
                    web_c1 = cap_dir / f"web-{tag}-click1.png"
                    bh.capture_png(web_c1)
                    _, _, buf_c1 = decode_png_rgba(web_c1)
                    assert_rgb_close(pixel_rgba(buf_c1, w, *sp["overlap"]), RGB_SWAPPED, 2, f"WGP-03 {tag} click1 overlap")
                    status_changed, _ = roi_diff_stats(buf_f0, buf_c1, w, sp["status_roi"])
                    _, badge_max_diff = roi_diff_stats(buf_f0, buf_c1, w, sp["badge_roi"])
                    assert status_changed >= sp["status_min_changed"], f"{tag} HUD text changed={status_changed}"
                    assert badge_max_diff == 0 and pixel_rgba(buf_f0, w, *sp["fg_badge"]) == pixel_rgba(buf_c1, w, *sp["fg_badge"])
                    m_c1 = compare_frames(web_c1, cap_dir / f"win-{tag}-click1.png", w, h)
                    assert m_c1["mae_rgb"] <= 0.50 and m_c1["pass_ratio_le_2"] >= 0.995 and m_c1["max_channel_diff"] <= 8
                    wgp03_metrics[tag] = {"status_changed_px": status_changed, "badge_max_diff": badge_max_diff, **m_c1}

                # WGP-03c: Responsive viewport resize 1280x720 -> 1024x768 + second click
                bh.set_viewport(1280, 720)
                bh.open_and_wait(f"{base_url}?frames=0&dpr=1&strict_gpu=1")
                bh.click_canvas(640, 666)
                bh.cdp.eval_js("window.__MENGINE_ADVANCE_FRAMES__(1)", await_promise=True)
                bh.set_viewport(1024, 768)
                rep_rsz = bh.cdp.eval_js("window.__MENGINE_ADVANCE_FRAMES__(1)", await_promise=True)
                assert isinstance(rep_rsz, dict) and rep_rsz.get("target_size") == [1024, 768]
                bh.click_canvas(512, 717)
                rep_rsz2 = bh.cdp.eval_js("window.__MENGINE_ADVANCE_FRAMES__(1)", await_promise=True)
                assert isinstance(rep_rsz2, dict) and rep_rsz2.get("ui_click_count") == 2
                web_rsz = cap_dir / "web-resize-1024x768-click2.png"
                bh.capture_png(web_rsz)
                _, _, buf_rsz = decode_png_rgba(web_rsz)
                assert_rgb_close(pixel_rgba(buf_rsz, 1024, 496, 391), RGB_INITIAL, 2, "WGP-03c resize click2 overlap")
                assert not bh.cdp.exceptions
                receipt["cases"]["WGP-02"] = {"passed": True, "metrics": wgp02_metrics}
                receipt["cases"]["WGP-03"] = {"passed": True, "metrics": wgp03_metrics, "resize_target": [1024, 768]}

                # WGP-04a & WGP-04b: Missing asset & BLAKE3 corruption fault injection
                for fault_dir in (web_missing, web_missing_tex, web_corrupt):
                    if fault_dir.exists():
                        shutil.rmtree(fault_dir)
                    shutil.copytree(web_dist, fault_dir)
                scene_bin_rel = Path("assets/canvas-2d-mvp/scenes/Main.mscene.bin")
                (web_missing / scene_bin_rel).unlink()
                mcook_files = sorted(web_missing_tex.rglob("*.mcook"))
                assert mcook_files, "Expected cooked .mcook texture payload in web_dist"
                mcook_files[0].unlink()
                corrupt_target = web_corrupt / scene_bin_rel
                raw_bytes = bytearray(corrupt_target.read_bytes())
                raw_bytes[0] ^= 0xFF
                corrupt_target.write_bytes(bytes(raw_bytes))

                for label, fdir, exp_code in [
                    ("missing-scene", web_missing, "AssetMissing"),
                    ("missing-texture", web_missing_tex, "AssetMissing"),
                    ("corrupt-blake3", web_corrupt, "AssetIntegrityMismatch"),
                ]:
                    with StaticServer(fdir) as fsrv:
                        frep = bh.open_and_wait(f"http://127.0.0.1:{fsrv.port}/index.html?width=1280&height=720&dpr=1", 10.0)
                        overlay_ok = bh.cdp.eval_js(
                            "(() => {"
                            "  const el = document.querySelector('#me-error-overlay');"
                            "  const boot = document.querySelector('#me-boot-overlay');"
                            "  if (!el) return false;"
                            "  const st = getComputedStyle(el); const r = el.getBoundingClientRect();"
                            "  const bootHidden = !boot || getComputedStyle(boot).display === 'none';"
                            "  return st.display !== 'none' && st.visibility === 'visible' && r.width >= 240 && r.height >= 80 && bootHidden;"
                            "})()",
                            await_promise=False,
                        )
                        assert frep.get("status") == "Failed" and frep.get("error_code") == exp_code, f"WGP-04 {label}: {frep}"
                        assert frep.get("failed_asset"), f"WGP-04 {label} missing failed_asset: {frep}"
                        assert overlay_ok and not bh.cdp.exceptions, f"WGP-04 {label} overlay/exception failure"
            finally:
                bh.close()

            # WGP-04c: Disabled WebGPU browser context
            bh_nogpu = BrowserHarness(browser_bin, prof_nogpu, 1280, 720, enable_webgpu=False)
            try:
                rep_ng = bh_nogpu.open_and_wait(f"{base_url}?width=1280&height=720&dpr=1", 10.0)
                assert rep_ng.get("status") == "Failed" and rep_ng.get("error_code") == "WebGpuUnsupported", f"WGP-04c: {rep_ng}"
                assert rep_ng.get("backend") == "None" and not bh_nogpu.cdp.exceptions
            finally:
                bh_nogpu.close()
            receipt["cases"]["WGP-04"] = {
                "passed": True,
                "codes_verified": ["AssetMissing", "AssetIntegrityMismatch", "WebGpuUnsupported"],
            }

        # WGP-05: Standalone Windows Player zero-regression
        pkg_exe = win_dist / ("me-player.exe" if os.name == "nt" else "me-player")
        manifest_ron = (win_dist / "build-manifest.ron").read_text(encoding="utf-8")
        assert pkg_exe.is_file() and (win_dist / "meproject.ron").is_file(), "Missing me-player.exe or meproject.ron"
        assert 'target: "windows"' in manifest_ron and 'startup_scene: "assets/canvas-2d-mvp/scenes/Main.mscene.bin"' in manifest_ron
        for tag, sp in SPECS.items():
            w, h = str(sp["width"]), str(sp["height"])
            cx, cy = sp["click"]
            pkg_f0 = cap_dir / f"pkg-win-{tag}-f0.png"
            pkg_c1 = cap_dir / f"pkg-win-{tag}-click1.png"
            run_cmd([str(pkg_exe), "--project", str(win_dist), "--width", w, "--height", h,
                     "--frames", "0", "--headless-capture", str(pkg_f0)])
            run_cmd([str(pkg_exe), "--project", str(win_dist), "--width", w, "--height", h,
                     "--simulate-click", f"{cx},{cy}", "--headless-capture", str(pkg_c1)])
            mf0 = compare_frames(pkg_f0, cap_dir / f"win-{tag}-f0.png", sp["width"], sp["height"])
            mc1 = compare_frames(pkg_c1, cap_dir / f"win-{tag}-click1.png", sp["width"], sp["height"])
            assert mf0["max_channel_diff"] == 0 and mc1["max_channel_diff"] == 0, f"WGP-05 {tag} drift: {mf0} / {mc1}"
        receipt["cases"]["WGP-05"] = {"passed": True, "exact_match_max_diff": 0}
        receipt["status"] = "Passed"
        return 0
    finally:
        receipt_path.parent.mkdir(parents=True, exist_ok=True)
        receipt_path.write_text(json.dumps(receipt, indent=2, ensure_ascii=False), encoding="utf-8")
        cleanup_dirs = [fixture_dir, web_dist, web_missing, web_missing_tex, web_corrupt, win_dist, prof_gpu, prof_nogpu]
        if not args.keep_captures:
            cleanup_dirs.append(cap_dir)
        for d in cleanup_dirs:
            shutil.rmtree(d, ignore_errors=True)


if __name__ == "__main__":
    sys.exit(main())
```

#### 4.4.2 批次测试登记要求

后续实现任务落盘提交时，须按仓库《测试批次与任务交付》规则在 `docs/testing-batches.md` 登记：
- **变更路径**：`Cargo.toml`、`crates/me-web-player/**`、`crates/me-cli/src/{export.rs, web_build.rs, web_manifest.rs, toolchain_check.rs}`、各适配 Crate 及 `scripts/verify-webgpu-player-build.py`；
- **待测场景**：`WGP-01`（实际硬件 GPU 启动与 `Ready` 回执）、`WGP-02`（`1280×720` 与 `1024×768` 首帧等价）、`WGP-03`（Canvas 真实点击与动态缩放）、`WGP-04`（缺资源／`BLAKE3` 篡改／禁用 WebGPU 错误诊断）、`WGP-05`（Windows 独立 Player 构建零回归）；
- **执行命令**：`python scripts/verify-webgpu-player-build.py` 与 `python scripts/check-arch.py`；
- **本地产物路径**：`tmp/docs-artifacts/testing-batches/webgpu-player-build/reports/verification-receipt.json`（确认无任何 `.wasm`、`.exe`、`.pdb` 或截图提交进 `docs/`）。
