# subtask_f7829ce4 · Android Player Vulkan 首次提交

## 输入与变更

- 动画 APK 使用 `task_51e958a6` 冻结包，原生构建 ID `79a0539d8b9ca117b97c76d5f9ae606968fc774e`，APK SHA-256 `a7833251af4cd1b2a64554bf5c1f5c71510fd74784be26d1f48049f4f9cd343e`。
- 普通场景使用 `task_0eb24604/control-apk/ordinary-control.apk`，启动场景 `assets/prefab-variants/scenes/SixInstances.mscene.bin`，APK SHA-256 `b21bb0257547419035fd7d8da81f6c276d4a544df191f29368e2cd2b4a839905`。复跑脚本在安装前校验冻结输入的 SHA-256。
- `crates/me-gpu/src/device.rs` 按规格 §2.2.1 补上 Android Vulkan 适配器请求失败后的默认功耗偏好重试，保留 Vulkan 优先及 GLES 回退。GPU 初始化日志补充驱动、厂商与设备 ID，GLES 回退也失败时分别保留两路错误。Player 呈现文件不在本单改动中。
- `scripts/probe-android-first-frame.py` 复用首帧和 Home 恢复检查，增加普通场景判据、Lavapipe 与独立 Vulkan 对照。`scripts/android-first-frame/{VulkanManifest.xml,VulkanProbeActivity.java,build-vulkan-probe.ps1,vulkan-probe.c}` 构建独立探针 APK，覆盖无交换链提交、二值信号量提交，以及两种混合时间线信号量提交。

## 定向设备观察

`adb devices -l` 首次退出 0，设备列表为空。本机 Windows Emulator 36.6.11.0（15507667），任务使用独立 AVD 目录、`-no-window -no-audio -no-snapshot -read-only` 和专属 serial。宿主 GPU 为 AMD Radeon RX 6800 XT，Vulkan API 1.4.315。Lavapipe 使用 llvmpipe（LLVM 21.1.2，Vulkan API 1.4.318）。Google APIs 与 Google Play 16 KB 镜像均为 Android 16/API 36、x86_64，构建 `BE4B.251210.005/14574095`，分别为 `userdebug/dev-keys` 和 `user/dev-keys`。

下表亮度为设备截图全图均值。首帧以应用焦点和 `Ready` 为准。PID 列为启动 PID 与后续进程查询结果，空位表示该阶段未执行或进程已退出。

| 冻结场景 / 实际后端 | ADB serial / PID | 首帧和恢复 | F0 / F1 |
| --- | --- | --- | --- |
| 普通 / AMD Vulkan | `emulator-5630`，`2357 → 退出` | `frame_submit` 后 14 ms SIGSEGV。截图 88.717，焦点为系统桌面。无恢复帧。 | 无动画夹具。 |
| 普通 / Lavapipe Vulkan | `emulator-5632`，`2548 → 退出` | 首次提交 SIGSEGV。截图 29.594，焦点不在应用。无恢复帧。 | 无动画夹具。 |
| 普通 / Google Play 16 KB AMD Vulkan | `emulator-5644`，`2488 → 退出` | 首次提交 SIGSEGV。截图 88.220，焦点为系统桌面。无恢复帧。 | 无动画夹具。 |
| 普通 / AMD Vulkan 探针对照 | `emulator-5654`，`2532 → 退出` | 首次提交 SIGSEGV。截图亮度 26.537，焦点不在应用。无恢复帧。 | 无动画夹具。 |
| 普通 / SwiftShader Vulkan 探针对照 | `emulator-5656`，`2576` | 首次 acquire 停住，采样时进程存活，应用焦点下亮度 0。无 Ready 或恢复帧。 | 无动画夹具。 |
| 普通 / AMD GLES | `emulator-5634`，`2362 → 2362` | 旧包 `me-gpu-ordered-quad-pipeline` 返回 `GpuDeviceRequestFailed`，诊断帧 9.228，无恢复帧。错误为 `A image was used with multiple samplers`，对应 `0683f8d` 的已知修复。 | 无动画夹具。 |
| 动画 / AMD Vulkan | `emulator-5636`，`2493 → 退出` | 首次提交 SIGSEGV。截图 53.130，焦点不在应用。无恢复帧。 | 本轮原始日志只保留提交附近记录，需以补采回执核对。 |
| 动画 / AMD Vulkan 横屏复跑 | `emulator-5650`，`2534 → 退出` | `frame_submit` 后 SIGSEGV。1280×720 截图亮度 28.189，焦点不在应用。无恢复帧。 | F0 一次，F1 无。 |
| 动画 / SwiftShader Vulkan | `emulator-5638`，`2256 → 2256` | 停在 `surface_acquire`，应用焦点下亮度 0，未到提交或 Ready，无恢复帧。 | F0 一次，F1 无。 |
| 动画 / AMD GLES | `emulator-5640`，`2477 → 2477 → 2477` | 0.950 秒 Ready，恢复报告 `frame_restored:true`。应用窗口 720×540，处于 720×1280 竖屏。首帧／恢复帧亮度 6.149／7.503，低于全屏门槛。 | F0、F1 各一次。 |
| 动画 / AMD GLES 横屏复跑 | `emulator-5648`，`2675 → 2675 → 2675` | 1.215 秒 Ready，宿主观测 2.709 秒。1280×720 首帧／恢复帧亮度均为 27.232，通过本次定向门禁。 | F0、F1 各一次。 |

宿主 AMD 和 Lavapipe、两种 16 KB 镜像的提交栈均进入 `wgpu_hal::vulkan::Queue::submit` → `libvulkan.so` → `gfxstream::vk::ResourceTracker::on_vkQueueSubmit+4509`。顶层为 `vector::push_back`，来宾 `/vendor/lib64/hw/vulkan.ranchu.so` Build ID `0422ce88257255a4c74341ca8e2bf5f7`。SwiftShader 路径同样报告 `ro.hardware.vulkan=ranchu`，停点为首次 acquire。

原始数据位于主工作区 `tmp/docs-artifacts/subtask_f7829ce4/`。各模式 `receipt.json` 含 APK 和截图 SHA-256、尺寸、焦点、命令和退出码，`cold.log`／`resumed.log` 含事件与堆栈。失败模式的 `am start -W` 返回 0 只代表 Activity 启动命令完成，设备门禁由首帧、应用 PID 和日志共同判定。

复用 `task_647173e2` 的独立 EGL APK，SHA-256 `a5017645f59f7074b51dba3421fdabd94ce8a2c4663c4f4152bb8d1001a48bdc`。AMD 路径的 RGBX8888 翻转 blit 在设备截图中可见，中心 `(64,166,229)`、全图亮度 143.000。SwiftShader 路径的四组 EGL 截图均可见，亮度为 143.000，其中 RGB565 三组中心 `(66,166,230)`。独立 GLES 呈现有输出，动画 Player 的软件 Vulkan 仍停在首次 acquire。

| 关键回执 | SHA-256 |
| --- | --- |
| `ordinary/host-vulkan/receipt.json` | `5205a0da94a09e8a6e1fe706958edc733fb01577a37336ab37c046a06a8a1dd0` |
| `ordinary/lavapipe-vulkan/receipt.json` | `b9d356fafb6c0ea6ccca3897a7a8018cdcb54eb95c6567c756668bc319ac0e77` |
| `playstore-16k/host-vulkan/receipt.json` | `a72b6b9b4529815cf9c73accfbdc5c47d52718842e48e1835037b74522e5804f` |
| `animation/swiftshader-vulkan/receipt.json` | `e10899b4b33520b35d782f5f7eff4a039c73798e8e9696e44d3b5df38015d640` |
| `animation-landscape/host-gles/receipt.json` | `8c4cffc553f19609c0301f07bb4a32c2ca2f8dcac21c65dca7c95a525a865f4a` |
| `animation-landscape/host-vulkan/receipt.json` | `e46c89d7286f92d86c480f8031056e5335f14b2c36187ee8690690810440be4c` |
| `vulkan-control-host/host-vulkan/receipt.json` | `9527ed01501eda8bf020a3f6c7db7304bb30342acad827eab3bf05824197c9a5` |
| `vulkan-control-swift/swiftshader-vulkan/receipt.json` | `eae5502c9e82f9d3fe49df8785256b648ddb955a525fbbc44eaaed22080502ef` |

## 独立 Vulkan 提交差分

在同一 AVD 中先启动冻结普通场景 APK，再安装独立探针。AMD 和 SwiftShader 均使用 `gfxstream` 来宾驱动，探针记录 `driverVersion=100671488`、`driverInfo=Mesa 24.2 (git-(git-l33t9)`。两路的崩溃栈均落在相同 Build ID 的 `vulkan.ranchu.so`。

| 探针变体 | AMD PID `emulator-5654` | SwiftShader PID `emulator-5656` | 结果 |
| --- | --- | --- | --- |
| `bare` | 3705 | 3632 | 提交完成，无交换链。 |
| `binary` | 3842 | 3727 | acquire、submit、present 完成，应用窗口亮度 111.000。 |
| `timeline` | 3942 | 3832 | acquire 成功，submit 在 `ResourceTracker::on_vkQueueSubmit+4509` 触发 SIGSEGV。 |
| `timeline-padded` | 4103 | 3968 | acquire、submit、present 完成，中心 RGB `(26,166,51)`，应用窗口亮度 111.000。 |

`timeline` 对照复刻 wgpu-hal 30.0.2 `src/vulkan/semaphore_list.rs` 的 `add_to_submit` 生成的同步形状。等待侧只有一个二值信号量，`waitSemaphoreValueCount=0`，信号侧同时含二值和时间线信号量。Vulkan `VkSubmitInfo-pNext-03240` 在等待侧含时间线信号量时才要求值数等于等待信号量数。`timeline-padded` 唯一的提交结构变化是补一个由该二值信号量忽略的等待值。独立应用的差分结果确认该首提形状触发来宾驱动缺陷，为 HAL 或来宾驱动修复提供最小复现。SwiftShader 上独立探针可以 acquire，Player 首次 acquire 停顿另行待查。

本单修复 `me-gpu` 初始化握手及失败诊断。当前 wgpu 公开接口不提供该提交结构的设置，驱动崩溃仍发生在成功初始化之后。保持 Vulkan 优先，候选包仍需在可提交的 Vulkan 驱动上测首帧和恢复。现有 ranchu 环境中的 Vulkan 正常呈现继续列为失败，需验证来宾驱动修复或 HAL 补齐等待值后再关闭。

ARM64 Google APIs 16 KB 镜像以 `emulator-5646` 启动，QEMU2 退出 1，明确报告 x86_64 宿主不支持该 AVD 的 arm64 架构。回执位于 `arm64/host-vulkan/receipt.json`。当前仍需 ARM64 Vulkan 真机，或实际加载不同来宾 Vulkan 驱动的设备，以验证 Vulkan 正常首帧、同 PID 恢复和动画 F0／F1 顺序。

## 复现命令

从任务工作树根目录运行，固定输入和原始产物均位于主工作区。下列 AVD 由冻结任务的配置派生，命名、目录和 ADB serial 均为本单独占。复跑时换用新输出目录。

```powershell
$shared = 'G:/work/github/MEgine'
$out = "$shared/tmp/docs-artifacts/subtask_f7829ce4"
$production = "$shared/tmp/docs-artifacts/testing-batches/animation-clip-events/task_51e958a6/release-79a0539/android-closeout/android-production.json"
$ordinary = "$out/ordinary-production.json"
$scene = 'assets/prefab-variants/scenes/SixInstances.mscene.bin'
$egl = "$shared/tmp/docs-artifacts/task_647173e2/egl-probe/egl-probe.apk"
$ndk = (Get-Content -LiteralPath $production -Raw | ConvertFrom-Json).environment.ANDROID_NDK_ROOT
crew-build -- pwsh -NoProfile -File scripts/android-first-frame/build-vulkan-probe.ps1 -Production $production -Ndk $ndk -Out "$out/vulkan-probe"
$vk = "$out/vulkan-probe/vulkan-probe.apk"
python -u scripts/probe-android-first-frame.py $ordinary --avd-home "$out/avd" --avd MEgine_Vulkan_f7829ce4 --port 5630 --out "$out/ordinary" --ordinary-scene $scene --mode host-vulkan --mode lavapipe-vulkan --mode host-gles
python -u scripts/probe-android-first-frame.py $production --avd-home "$out/avd-animation" --avd MEgine_AnimVulkan_f7829ce4 --port 5636 --out "$out/animation" --mode host-vulkan --mode swiftshader-vulkan --mode host-gles --egl-control $egl
python -u scripts/probe-android-first-frame.py $ordinary --avd-home "$out/avd-playstore-16k" --avd MEgine_PlayStore16k_f7829ce4 --port 5644 --out "$out/playstore-16k" --ordinary-scene $scene --mode host-vulkan
python -u scripts/probe-android-first-frame.py $ordinary --avd-home "$out/avd-arm64" --avd MEgine_Arm64Vulkan_f7829ce4 --port 5646 --out "$out/arm64" --ordinary-scene $scene --mode host-vulkan
python -u scripts/probe-android-first-frame.py $production --avd-home "$out/avd-animation" --avd MEgine_AnimVulkan_f7829ce4 --port 5648 --out "$out/animation-landscape" --mode host-gles --mode host-vulkan
python -u scripts/probe-android-first-frame.py $ordinary --avd-home "$out/avd" --avd MEgine_Vulkan_f7829ce4 --port 5654 --out "$out/vulkan-control-host" --ordinary-scene $scene --mode host-vulkan --vulkan-control $vk
python -u scripts/probe-android-first-frame.py $ordinary --avd-home "$out/avd-control-swift" --avd MEgine_SwiftVulkan_f7829ce4 --port 5656 --out "$out/vulkan-control-swift" --ordinary-scene $scene --mode swiftshader-vulkan --vulkan-control $vk
```

`ordinary`、`animation`、`animation-landscape`、`playstore-16k`、`arm64`、`vulkan-control-host`、`vulkan-control-swift` 退出 1。横屏批次的 GLES 行通过，Vulkan 行失败。对照批次的进程退出码来自冻结 Player 门禁，独立探针变体结果另见上表。正式 Release 重建、修复后普通场景 GLES 复验与真机 Vulkan 设备门禁交 `task_51e958a6`。

## 局部检查

- 受管 Vulkan 探针编译和验签退出 0，含 x86_64、arm64-v8a 两个 ABI，APK SHA-256 `6f898ab0631cf32f3131d78a48c2b635a0943941169b59da1da0ea96ed49c21b`。日志为 `build-vulkan-probe.log`。
- Python AST、PowerShell 脚本和 APK Manifest XML 解析，以及差异空白检查均退出 0。
- 初次 `cargo check -p me-gpu --target x86_64-linux-android --message-format=short` 退出 101，单独解析 `me-gpu` 时缺少 Player 启用的 `winit/android-native-activity`。该次编译未到 `me-gpu`，日志为 `me-gpu-android-check.log`。
- 复用主工作区 `target/` 执行 `cargo check -p me-gpu --target x86_64-linux-android --features winit/android-native-activity --message-format=short`，退出 0。`me-gpu` 检查通过，依赖 `me-asset` 有 12 条未使用代码类警告。日志和退出码为 `me-gpu-android-native-check.log`、`me-gpu-android-native-check.exit`。
