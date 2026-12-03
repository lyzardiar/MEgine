# task_0ad6de8e · Android Player 首帧合入验收

## 合入内容

- 平台已合入 Vulkan 修复 `5a40404` 和 SwANGLE 修复 `eabb644`，并保留探针合并提交 `e20a7a5`。本任务在当前分支完成合入核对和候选交接。
- `crates/me-render/src/shaders/pixel_perfect.wgsl` 与 `crates/me-android-player/src/surface_blit.wgsl` 直接生成相同的全屏三角形坐标。冻结动画在 pixel-perfect 合成首次读到全黑，普通场景在 Android 表面 blit 首次读到全黑，两处原着色器在 SwANGLE 上均没有像素通过光栅覆盖查询。两处修改后覆盖查询均为 1，场景采样恢复到 EGL 默认窗口。同设备独立 EGL 清屏和 blit 的平均亮度为 143。
- `crates/me-gpu/src/device.rs` 按规格 §2.2.1 补齐 Vulkan 高性能适配器请求失败后用 `PowerPreference::None` 重试及驱动诊断，仍按 Vulkan 优先、GLES 回退初始化。
- `scripts/probe-android-first-frame.py` 保留普通与动画夹具、GLES 分阶段读回和 Vulkan 对照。普通夹具使用中心区域亮像素占比门槛，覆盖 Vulkan 与 GLES。已有可见普通场景的全图亮度约 1.2，低于动画门槛 15。探针继续核验实际后端、应用焦点、Ready、同 PID 的 Surface 恢复及夹具事件。
- 诊断源码在 `scripts/android-first-frame/`，包括 GLES 读回层 `gles-frame-probe.c`，以及独立 Vulkan 对照 `VulkanManifest.xml`、`VulkanProbeActivity.java`、`build-vulkan-probe.ps1` 和 `vulkan-probe.c`。独立 EGL 对照沿用 [task_647173e2](task_647173e2.md)。

## 定向设备回执

以下为子任务提供、合入时复算指纹的 x86_64 API 36 无头 AVD 定向 APK。原始命令、每条 ADB 退出码和截图哈希见主工作区 `tmp/docs-artifacts/subtask_cea5f856/` 下各 `receipt.json`。

| 夹具与实际后端 | 可见首帧／恢复帧平均亮度 | 启动／挂起／恢复 PID | F0／F1 | 矩阵退出码 |
| --- | --- | --- | --- | --- |
| 动画 · Gl / Google SwiftShader（SwANGLE） | 24.562／26.329 | 2710／2710／2710 | 顺序各一次 | 0 |
| 动画 · Gl / AMD Radeon RX 6800 XT | 21.808／27.232 | 2731／2731／2731 | 顺序各一次 | 0 |
| 普通 · Gl / Google SwiftShader（SwANGLE） | 1.299／1.233 | 2851／2851／2851 | 无夹具回调 | 0 |
| 普通 · Gl / AMD Radeon RX 6800 XT | 1.233／1.233 | 2859／2859／2859 | 无夹具回调 | 0 |

- 动画 APK SHA-256 `0e98ea6e2d228a4c6ad70cc50d9b8b4a7e6ed3de8dce6348f11703be7a9a6768`，回执 `candidate-frozen-matrix/{swangle,host-gles}/receipt.json`。
- 普通 APK SHA-256 `5bedb4d00f5443e8207b414d4621c64d1c39fe25a522d507ff95d8cfb6477541`，回执 `candidate-ordinary-retry/{swangle,host-gles}/receipt.json`。首次设备矩阵遇到 ADB 重连和 Activity 启动超时，退出 1。同包串行复跑退出 0，普通场景中心区域亮像素占比为 0.006239。
- [SwANGLE 分阶段读回与候选复跑命令](subtask_cea5f856.md)

## Vulkan 实测失败与边界

| 冻结 Player 夹具与实际驱动 | 阶段与结果 | 生命周期／事件 |
| --- | --- | --- |
| 普通 · AMD 宿主与 Lavapipe，来宾 ranchu | 两路均在首次 `frame_submit` SIGSEGV。Google Play 16 KB 镜像的 AMD 路径复现同栈。 | 无 Ready、可见首帧或恢复帧。普通夹具无动画回调。 |
| 动画 · AMD 宿主，来宾 ranchu | 首次 `frame_submit` SIGSEGV，横屏复跑 PID 2534 退出。 | F0 一次，未取得 F1 或恢复。 |
| 动画 · SwiftShader Vulkan，来宾 ranchu | 首次 `surface_acquire` 停滞，前台黑帧，采样时 PID 2256 存活。 | F0 一次，未取得 Ready、F1 或恢复。 |

普通冻结 APK SHA-256 `b21bb0257547419035fd7d8da81f6c276d4a544df191f29368e2cd2b4a839905`，动画冻结 APK SHA-256 `a7833251af4cd1b2a64554bf5c1f5c71510fd74784be26d1f48049f4f9cd343e`。含上述 Vulkan 失败项的设备矩阵退出 1。

独立 Vulkan APK SHA-256 `6f898ab0631cf32f3131d78a48c2b635a0943941169b59da1da0ea96ed49c21b`。AMD 与 SwiftShader 上，二值提交和补齐等待值的混合提交均完成 acquire、submit 和 present，应用帧平均亮度 111.000。未补值的混合提交在同一 `vulkan.ranchu.so` Build ID `0422ce88257255a4c74341ca8e2bf5f7`、同一 `on_vkQueueSubmit+4509` 崩溃。二值等待值按规范被忽略。该差分确认独立于 Player 的来宾驱动提交故障。SwiftShader Player 的 acquire 停滞单独保留。

原始产物在主工作区 `tmp/docs-artifacts/subtask_f7829ce4/`。普通与动画的复现命令、驱动对照和逐命令退出码见 [Vulkan 定向记录](subtask_f7829ce4.md)。

普通场景与独立探针同 AVD 复跑命令如下。冻结 Player 的门禁预期退出 1，四个独立探针变体见回执中的 `vulkan_control`。

```powershell
$proof = 'G:/work/github/MEgine/tmp/docs-artifacts/subtask_f7829ce4'
python -B scripts/probe-android-first-frame.py "$proof/ordinary-production.json" --avd-home "$proof/avd" --avd MEgine_Vulkan_f7829ce4 --port 5654 --out "$proof/replay-host-submit" --mode host-vulkan --ordinary-scene assets/prefab-variants/scenes/SixInstances.mscene.bin --vulkan-control "$proof/vulkan-probe/vulkan-probe.apk"
```

## 当前分支快速检查

- 两份子任务远端提交祖先检查均退出 0。使用 `python -B G:/work/github/MEgine/tmp/docs-artifacts/task_0ad6de8e/check-first-frame-evidence.py` 重放首帧与恢复画面阈值的 32 项输入，覆盖普通低亮度、动画及全黑样本，退出 0。该脚本还核对 6 份 GLES 与 Vulkan 回执、关联 APK 指纹、GLES 生命周期和 Vulkan 对照变体的结果。
- 复用本批 Vulkan 子任务的单包检查，`cargo check -p me-gpu --target x86_64-linux-android --features winit/android-native-activity --message-format=short` 退出 0。核对 `5a40404` 到当前分支的 Rust 清单、锁文件和 `crates/me-gpu/` 内容，差异为空。原日志与退出码位于 `tmp/docs-artifacts/subtask_f7829ce4/me-gpu-android-native-check.{log,exit}`。
- 追加的 `cargo check --locked --offline -q -p me-android-player --target x86_64-linux-android --message-format=short` 持续等待共享构建队列，取消本任务排队进程，退出 -1，未进入编译。见 `android-player-check.{log,exit}`。
- 使用同一动画定向 APK 在 `emulator-5662` 关闭 GLES 调试层复跑，退出 0。实际后端为 Gl / Google SwiftShader，3.741 秒观察到 Ready，首帧／恢复帧亮度 24.099／26.329，F0 与 F1 顺序各一次，PID 在启动、挂起、恢复均为 2551。回执 `animation-no-layer/swangle/receipt.json` SHA-256 `9f60cde08c07bb163f2c45ccdede0cd21bc17cc29493dbadb822c1ff320f0802`。
- 本任务的日志和退出码保存在主工作区 `tmp/docs-artifacts/task_0ad6de8e/`。

```powershell
$shared = 'G:/work/github/MEgine/tmp'
$proof = "$shared/docs-artifacts/task_0ad6de8e"
python -B -u scripts/probe-android-first-frame.py "$shared/docs-artifacts/subtask_cea5f856/candidate-frozen-production.json" --avd-home "$shared/avd-cea5f856" --avd MEgine_SwANGLE_cea5f856 --port 5662 --display-size 1280x720 --rotation 0 --out "$proof/replay-animation-no-layer" --mode swangle
```

## 待 task_51e958a6 批次复验

- 从合入候选重新生产双 ABI Release APK，按规格 §4.1–4.3 复验。现有 GLES 定向 APK 使用为诊断编译的 x86_64 原生库并重签，设备结果覆盖两处着色器修复。合入后 Vulkan 适配器重试的运行覆盖及共享 pixel-perfect 着色器的桌面与 WebGPU 回归随正式批次执行。
- Vulkan 发布门禁仍失败。以当前失败回执和独立探针交程序跟进，验证更新 ranchu 或 HAL 提交路径后再关闭。另需 ARM64 Vulkan 真机或可完成 WSI 提交且实际使用不同来宾驱动的环境，验证普通与动画首帧、同 PID 恢复及 F0／F1。当前 Windows x86_64 宿主启动 ARM64 AVD 时 QEMU2 退出 1。
