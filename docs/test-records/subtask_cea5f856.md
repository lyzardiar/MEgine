# subtask_cea5f856 · Android Player SwANGLE 黑帧

## 验证输入

- 沿用 `docs/designs/android-player-build.md` §2.1–2.4、§4.1–4.3 与 `docs/test-records/task_647173e2.md` 的 EGL 对照。证据位于主工作区 `tmp/docs-artifacts/subtask_cea5f856/`，AVD `MEgine_SwANGLE_cea5f856` 使用独立配置目录 `tmp/avd-cea5f856/`。以下设备为 API 36 x86_64 无头 AVD。
- 冻结动画 APK SHA-256 `a7833251af4cd1b2a64554bf5c1f5c71510fd74784be26d1f48049f4f9cd343e`，构建 ID `79a0539d8b9ca117b97c76d5f9ae606968fc774e`。
- 普通场景采用 `task_1437de99` 的 GLES 构建 `android-apk-release-1ca18e10f6de2f1d`，APK SHA-256 `4c4cdc278f20d588a66c0db2bf2b7c4d14c5a517ddf84ad451ff650a1a4e1730`。旧普通场景对照包 SHA-256 `b21bb0257547419035fd7d8da81f6c276d4a544df191f29368e2cd2b4a839905`，两端都因旧版 ordered-quad 多采样器冲突在首帧提交失败，详情在 `ordinary-layer/`。
- 独立 EGL APK SHA-256 `a5017645f59f7074b51dba3421fdabd94ce8a2c4663c4f4152bb8d1001a48bdc`。

## 实测断点

`scripts/android-first-frame/gles-frame-probe.c` 使用 Android GLES 调试层采样真实帧缓冲。场景和交换链像素均在 Player 的 GLES 线程上采样。EGL 默认窗口在 wgpu blit 完成后、swap 前采样。独立 EGL Activity 验证原生窗口输出能力。设备截图由带显式 serial 的 ADB 获取。

| 冻结动画 APK | SwANGLE，实际 Gl / Google SwiftShader | 宿主 GLES，实际 Gl |
| --- | --- | --- |
| sRGB 场景中间纹理，首帧三点 RGBA | `0,0,0,255` × 3 | `14,18,26,255` × 3 |
| wgpu GLES 呈现目标，首帧三点 RGBA | `0,0,0,255` × 3 | `14,18,26,255` × 3 |
| EGL 默认窗口，首帧三点 RGBA | `0,0,0,255` × 3 | `14,18,26,255` × 3 |
| 1280×720 设备截图，首帧／恢复帧 | 首帧全黑，恢复时焦点为 ANR 对话框 | 平均亮度 21.808／27.232 |

三阶段 framebuffer status 均为 `0x8cd5`，GL blit 和读回错误均为 0。进一步采样确认冻结动画的第一个黑点是内部 pixel-perfect 合成。参考纹理清屏和合成源原点为 RGBA `14,18,26,255`，合成目标三点已为 `0,0,0,255`，随后 sRGB 场景纹理、wgpu GLES 呈现目标、EGL 默认缓冲三个阶段均为该黑值。对照 `layer/{swangle,host-gles}/cold.log` 和 `layer-detail/swangle/cold.log` 的 `MEngineGlesProbe`。脚本匹配实际 Activity 窗口焦点，并汇总冷启动和恢复日志，避免 ANR 对话框或 logcat 环形缓冲覆盖影响判定。

## 设备基线

亮度为全图平均值。PID 顺序为启动／挂起／恢复。带恢复报告的行均记录了 `surface_dropped:true` 和 `frame_restored:true`。动画行各记录一次 F0 `onClipStart` 与一次 F1 `onComboWindow`，普通场景无这两个回调。

| 原始回执目录 | 实际后端与设备 | 首帧／恢复亮度 | PID | 主机观察 Ready | 判定 |
| --- | --- | --- | --- | --- | --- |
| `landscape/swangle` | Gl / Google SwiftShader | 0／0 | 2778／2778／2778 | 3.900 s | 黑帧 |
| `landscape/host-gles` | Gl / AMD Radeon RX 6800 XT | 27.232／27.232 | 2780／2780／2780 | 2.141 s | 通过 |
| `layer-detail/swangle` | Gl / Google SwiftShader | 0／0 | 2625／2625／2625 | 4.389 s | 黑帧 |
| `ordinary-gles/swangle` | Gl / Google SwiftShader | 0／0 | 3212／3212／3212 | 2.789 s | 黑帧 |
| `ordinary-coverage/swangle` | Gl / Google SwiftShader | 0／0 | 3089／3089／3089 | 3.390 s | 黑帧 |
| `ordinary-coverage-confirmed/host-gles` | Gl / AMD Radeon RX 6800 XT | 1.233／1.233 | 3002／3002／3002 | 见回执 | 通过 |

普通场景宿主首帧亮度达到 16 的区域包围框为左上原点坐标 `(40,60)-(440,92)`，共 7680 像素。诊断脚本对该检查采用中心区域亮像素占比，宿主首帧和恢复帧均为 0.006239。动画夹具使用原有亮度门限。宿主单后端复跑退出 0，回执 SHA-256 `61f56a92dca4686701b799baff4142e6ae4c046f18fa06a9e9da4689859f34ad`。普通场景复跑描述文件使用实际 native Ready 的 Build ID `dev-2.0.0-alpha.0-x86_64-linux-android`。

`ordinary-coverage/swangle/cold.log` 使用相同 APK 补读上方场景区域。SwANGLE 的 sRGB 场景源在 `(213,80)` 为 `255,255,0,255`，随后全屏呈现绘制覆盖为 0、wgpu GLES 呈现目标及 EGL 缓冲均全黑。普通场景与冻结动画最先变黑的都为全屏绘制，分别是 Android 呈现与 pixel-perfect 合成。

独立 EGL 对照使用 `landscape/` 同轮设备。SwANGLE 的 RGB565 直接清屏、普通 blit、翻转 blit 三组中心均为 `66,166,230`，RGBX8888 翻转 blit 为 `64,166,230`，全图平均亮度均为 143。宿主 GLES 的 RGBX8888 可见，三组 RGB565 无匹配 EGLConfig。冻结动画 EGL 矩阵和普通场景矩阵进程均退出 1。

关键回执 SHA-256 为 `landscape/swangle` 的 `12d9fdaf4c38a6b8d23cbf1c4189178b21c46a3a0b682bfb5f1f19b81d32f605`、`landscape/host-gles` 的 `177e8ae003b5214475df083ebb8cad2c9bc75105405c161244258e78224dc868`、`layer-detail/swangle` 的 `f1e6a506352f10b52fa558ac9670da4c8a0f0df29448736e605306696512688b`。独立 ADB serial 与逐命令退出码见各目录 `receipt.json`。

## 绘制指令对照

`coverage/` 使用提交的诊断层。pixel-perfect 和呈现两次全屏绘制在 SwANGLE 上都得到 `GL_ANY_SAMPLES_PASSED=0`，宿主 GLES 两次均为 1。两端 viewport 和 scissor 都为 `0,0,1280,720`，启用四通道写入，GL 错误为 0。宿主 GLES 的参考纹理、合成输出、sRGB 场景纹理、呈现目标、EGL 缓冲均采到 `14,18,26,255`，首帧和恢复帧亮度分别为 21.808 和 27.232，PID 2651 全程一致。SwANGLE 的参考纹理为相同非黑色，合成输出及下游均为 `0,0,0,255`，首帧和恢复帧全黑且 PID 2646 一致。两轮 F0／F1 各一次，矩阵退出 1。回执 SHA-256 分别为 SwANGLE `c899ba569626e235fcef531ca1cfc96101308c13ec7291e0548c7536e48df821`、宿主 `09736fbf023642de7480ae7c833b9c14a730674d941b006be2bc7d9ee4806593`。

- `sampler-ab/` 临时绑定最近邻 sampler，`lod-ab/` 在此基础上替换 GLSL 的 texelFetch 为显式 LOD 采样。两个实验在首个合成输出仍读回全黑，脚本均退出 1。
- `noninstanced-ab/` 仅将两次全屏 `glDrawArraysInstanced` 改为 `glDrawArrays`。两次覆盖仍为 0，合成输出、首帧与恢复帧仍黑。PID 2511 一致，F0／F1 各一次，脚本退出 1。回执 SHA-256 `841d488345dba8b51079c9cab4a78f19f5ebe55fed7ece3a4ba0bef28e544059`。
- `raster-ab/` 在同一个 pixel-perfect 合成 framebuffer 中重新执行原 shader，关闭裁剪测试等光栅状态后仍为黑。随后用直接计算顶点坐标的最小纯色程序，实例化、非实例化、近裁剪面以及显式顶点缓冲对照均读到 `231,124,187,255`。后续原呈现绘制仍零覆盖。该轮注入纯色用于诊断，矩阵退出 1。回执 SHA-256 `b59b23d52afcf2c4a1b10b31b3b7ce79b891ed50b4913a55d5d449e8eb6824a1`。

## 修复与 A/B

`crates/me-render/src/shaders/pixel_perfect.wgsl` 与 `crates/me-android-player/src/surface_blit.wgsl` 通过两个顶点索引判断生成同一组三角形坐标。原 GLSL 在两个程序中都动态索引三元素局部数组。本次改动仅覆盖这两个顶点入口，sRGB 纹理和编码、整数放大、交换链 Opaque/FIFO 配置及原 Surface 生命周期继续沿用现有实现。

同一冻结 APK 在 `vertex-ab-frozen/swangle` 用调试层只替换上述全屏顶点程序，保留原片元程序、资源和提交。两次覆盖均从 0 恢复为 1，pixel-perfect 合成输出、sRGB 场景纹理和 wgpu GLES 呈现目标恢复为 `14,18,26,255`，EGL RGB565 展开为 `16,16,25,255`。实际 Gl / Google SwiftShader，首次 Ready 主机观察 3.626 s，首帧与恢复帧亮度 24.562／26.329，PID 2842／2842／2842，F0／F1 各一次，冻结动画门禁通过。回执 SHA-256 `6981a7e32f2385b1c20a79c5f12f8c05057fb1aba4e511fcf84d66a3e42523cb`。调试替换源保存在产物目录 `vertex-ab.c`。

同一普通场景 APK 的 SwANGLE A/B 也将绘制覆盖从 0 恢复为 1。sRGB 源及 wgpu GLES 呈现目标在 GL 坐标 `(213,80)` 采到 `255,255,0,255`，EGL 默认窗口在翻转后对应点采到相同值。`vertex-ab-ordinary-confirmed/` 的双后端矩阵退出 0。两端首帧与恢复帧亮度均为 1.233，亮像素占比 0.006239。SwANGLE PID 2673／2673／2673，Ready 观察耗时 3.505 s，回执 SHA-256 `9983f4a0bd406a9fc0eb6c6d5df2133f4f16e6ef509c82c6e7c9773c5af7ccd7`。宿主 GLES PID 2710／2710／2710，Ready 观察耗时 3.034 s，回执 SHA-256 `af8d8f14c24f753ada965956a84e1c61357d05abe08e4b7e819e903f1ba1d978`。

## 编译候选验证

冻结动画候选双后端矩阵退出 0。两端均记录 F0 `onClipStart` 与 F1 `onComboWindow` 各一次，Surface 挂起已释放、恢复帧已呈现，截图由前台 Activity 持有。实际 Surface／场景格式分别为 `Rgba8Unorm`／`Rgba8UnormSrgb`。

| `candidate-frozen-matrix/` | 实际后端 | ADB serial | 首帧／恢复亮度 | 启动／挂起／恢复 PID | 主机观察 Ready | 回执 SHA-256 |
| --- | --- | --- | --- | --- | --- | --- |
| `swangle` | Gl / Google SwiftShader | `emulator-5592` | 24.562／26.329 | 2710／2710／2710 | 4.151 s | `a887583d3d39918ad048c6862756f6e4428d01e98d5e539536b49856946e3092` |
| `host-gles` | Gl / AMD Radeon RX 6800 XT | `emulator-5594` | 21.808／27.232 | 2731／2731／2731 | 1.932 s | `da560d3a68639e3463d5da728a5be88bcf9b8656a22721e7ca1a7295cdd96c4d` |

编译候选的 SwANGLE 首帧两次绘制覆盖均为 1，pixel-perfect 合成输出、sRGB 场景源与 wgpu GLES 呈现目标均恢复到 `14,18,26,255`，EGL 默认窗口为 `16,16,25,255`。正常 EGL RGB565 量化与同包顶点 A/B 一致。

普通场景候选在 `candidate-ordinary-retry/` 串行复跑，矩阵退出 0。两端首帧与恢复帧均可见，中心区域亮像素占比 0.006239，动画事件计数为零。SwANGLE 的黄色采样点从 sRGB 源传到呈现绘制输出及 wgpu GLES 呈现目标，EGL 默认窗口在翻转后的对应位置也采到 `255,255,0,255`。

| `candidate-ordinary-retry/` | 实际后端 | ADB serial | 首帧／恢复亮度 | 启动／挂起／恢复 PID | 主机观察 Ready | 回执 SHA-256 |
| --- | --- | --- | --- | --- | --- | --- |
| `swangle` | Gl / Google SwiftShader | `emulator-5596` | 1.299／1.233 | 2851／2851／2851 | 2.284 s | `ecca05382221bd0b8195b73979cbcf4b40b34922a9ca505efa19269cf60655a0` |
| `host-gles` | Gl / AMD Radeon RX 6800 XT | `emulator-5598` | 1.233／1.233 | 2859／2859／2859 | 1.443 s | `99a0cdfec592eb11d0044a821d111df40d60edad2db6e7fce30aeb4f17de5003` |

首轮并行普通场景矩阵 `candidate-ordinary-matrix/` 退出 1。SwANGLE 在安装前的 `adb -s emulator-5596 root` 返回连接关闭，宿主轮 `am start -W` 返回 `Status: timeout`，系统日志记录首启 Activity 正在重建，进程仅发出 `Booting`。保留原始失败回执，以上通过结果来自相同 APK 和测试参数的独立串行复跑。

## 复跑命令

以下从任务工作树执行。使用独立 AVD 与空的输出子目录。设备脚本记录安装、启动、挂起、恢复、截图等命令和退出码。GLES 调试层在专用只读 userdebug AVD 上启用。

```powershell
$shared = 'G:/work/github/MEgine/tmp'
$production = "$shared/docs-artifacts/testing-batches/animation-clip-events/task_51e958a6/release-79a0539/android-closeout/android-production.json"
$artifacts = "$shared/docs-artifacts/subtask_cea5f856"
$clang = "$shared/docs-artifacts/testing-batches/android-player-build/task_50e56739/toolchain/ndk/android-ndk-r27c/toolchains/llvm/prebuilt/windows-x86_64/bin/clang.exe"
crew-build -- $clang --target=x86_64-linux-android26 -shared -fPIC -Wall -Wextra -Werror '-Wl,-z,max-page-size=16384' scripts/android-first-frame/gles-frame-probe.c -lEGL -lGLESv3 -llog -o "$artifacts/libmengine_frame_probe_coverage.so"
$avdArgs = @('--avd-home', "$shared/avd-cea5f856", '--avd', 'MEgine_SwANGLE_cea5f856', '--display-size', '1280x720', '--rotation', '0')
python scripts/probe-android-first-frame.py $production @avdArgs --port 5592 --out "$artifacts/replay-frozen" --mode swangle --mode host-gles --egl-control "$shared/docs-artifacts/task_647173e2/egl-probe/egl-probe.apk"
python scripts/probe-android-first-frame.py $production @avdArgs --port 5596 --out "$artifacts/replay-layer" --mode swangle --mode host-gles --gles-layer "$artifacts/libmengine_frame_probe_coverage.so"
python scripts/probe-android-first-frame.py "$artifacts/ordinary-gles-production.json" @avdArgs --port 5592 --out "$artifacts/replay-ordinary" --mode swangle --mode host-gles --ordinary-scene --gles-layer "$artifacts/libmengine_frame_probe_coverage.so"
```

单包 Android Debug 构建退出 0，记录在 `candidate-build.log` 和 `candidate-build.exit`。共享 `target/` 中的依赖文件引用本任务工作树的两份 WGSL，原生库包含构建标识 `swangle-vertex-cea5f856`，四个 ELF LOAD 段的对齐均为 `0x4000`。两份定向候选使用相同的 x86_64 原生库，SHA-256 `aed9f8ad40fa7d9e88bff9a47d51ad5675318f513d26711e2a7642d4dba59d50`。`candidate-frozen.apk` SHA-256 `0e98ea6e2d228a4c6ad70cc50d9b8b4a7e6ed3de8dce6348f11703be7a9a6768`，`candidate-ordinary.apk` SHA-256 `5bedb4d00f5443e8207b414d4621c64d1c39fe25a522d507ff95d8cfb6477541`。两份 APK 的重签、签名验证与 16 KiB 对齐验证均退出 0。差异检查与 Python AST 解析均退出 0。

```powershell
$env:MENGINE_BUILD_ID = 'swangle-vertex-cea5f856'
$env:CARGO_TARGET_X86_64_LINUX_ANDROID_LINKER = $clang
$env:CARGO_TARGET_X86_64_LINUX_ANDROID_RUSTFLAGS = '-C link-arg=--target=x86_64-linux-android26 -C link-arg=-Wl,-z,max-page-size=16384 -C link-arg=-Wl,-z,common-page-size=16384'
cargo build --locked --offline -q --message-format=short -p me-android-player --lib --target x86_64-linux-android
$strip = Join-Path (Split-Path $clang) llvm-strip.exe
crew-build -- $strip --strip-unneeded -o "$artifacts/libme_android_player_candidate.so" "$env:CARGO_TARGET_DIR/x86_64-linux-android/debug/libme_android_player.so"
crew-build -- python "$artifacts/repack-candidate.py" $production frozen
crew-build -- python "$artifacts/repack-candidate.py" "$artifacts/ordinary-gles-production.json" ordinary
python scripts/probe-android-first-frame.py "$artifacts/candidate-frozen-production.json" @avdArgs --port 5592 --out "$artifacts/replay-candidate-frozen" --mode swangle --mode host-gles --gles-layer "$artifacts/libmengine_frame_probe_coverage.so"
python scripts/probe-android-first-frame.py "$artifacts/candidate-ordinary-production.json" @avdArgs --port 5596 --out "$artifacts/replay-candidate-ordinary" --mode swangle --mode host-gles --ordinary-scene --gles-layer "$artifacts/libmengine_frame_probe_coverage.so"
```

正式 Release APK 复验留给 `task_51e958a6`，包括正式包的启动与恢复门禁、设备像素基准比对及完整批次场景。本次覆盖 x86_64 API 36 的两种 GLES 路径。共享 pixel-perfect 顶点入口也被其他平台使用，跨端回归纳入批次验证。

## 父分支合入复查

执行 `git merge -X ignore-cr-at-eol agentcrew/task_0ad6de8e`，解决 `scripts/probe-android-first-frame.py` 冲突。保留 Vulkan 对照和 Lavapipe 模式、Vulkan 亮度判据及 logcat 缓冲设置，同时保留 GLES 帧缓冲采样和普通 GLES 稀疏亮像素判据。`--ordinary-scene` 可按原单独开关使用，提供场景路径时同时校验 Ready 回执中的启动场景。显示尺寸设置、安装和锁定旋转沿用父分支顺序，显式旋转只写入一次。

Python CLI 冒烟验证覆盖普通场景裸开关、指定场景及 Vulkan 对照参数、默认动画三组解析，退出 0。`git diff --check` 退出 0。复用已有普通场景候选 APK 执行下列定向验证，退出 0。本轮范围为脚本合并验证，Vulkan 实机执行与正式 Release 仍沿用批次安排。

```powershell
python scripts/probe-android-first-frame.py "$artifacts/candidate-ordinary-production.json" @avdArgs --port 5596 --out "$artifacts/merge-validation" --mode swangle --ordinary-scene assets/prefab-variants/scenes/SixInstances.mscene.bin --gles-layer "$artifacts/libmengine_frame_probe_coverage.so"
```

`emulator-5596` 实际为 Gl / Google SwiftShader，Ready 观察耗时 2.797 s，首帧及恢复帧亮度均为 1.233，PID 2775／2775／2775。EGL 默认窗口采样到 `255,255,0,255`，与启动场景预期一致。APK SHA-256 `5bedb4d00f5443e8207b414d4621c64d1c39fe25a522d507ff95d8cfb6477541`，`merge-validation/swangle/receipt.json` SHA-256 `65171243bd01efe6994c5efad22f6a5ecec4b6c612e896e9c1bd51fb3aa9df3f`，进程退出码见 `merge-validation.exit`。
