# task_9cfe611e · Android Player SwiftShader Vulkan 首次取帧

## 定位与变更

- 沿用 `task_05ec0ba6` 的同包失败回执。生产双 ABI 基线 `1f0ac644e33b661a53faf5de3fcc9ed78d625ac9`，APK SHA-256 `c20b9a7bc61a9e73b6caf64bed008401c9d8bc75724827806957f1ea46629fec`，原失败回执 SHA-256 `eb84c10b6d61c621e5ff4fdf3faa6739e0c27f25a8a89b0b3cbaffc130ffb1dd`。
- 在同一 API 36 x86_64 无窗口 AVD 以 `-gpu swiftshader` 重跑基线，退出 **1**。实际适配器为 Vulkan / Goldfish GFXStream (SwiftShader Device (LLVM 10.0.0))。应用焦点下首帧亮度 0.000，仅 F0，未产生 Ready。Home 前后均为 PID 2613，恢复未达门禁。
- 原失败线程采样因权限只返回 `debuggerd: root is required`。本轮在该临时 AVD 上以 `adb root` 重采，`android_main` 在 `NativeSwapchain::acquire → DeviceShared::wait_for_fence → gfxstream_vk_WaitSemaphores → qemu_pipe_read`。首次取帧时交换链信号量的历史提交索引为 0，尚未调用 `vkAcquireNextImageKHR`。
- `third_party/wgpu-hal/src/vulkan/swapchain/native.rs` 只在已有提交记录时等待交换链取帧信号量，首次使用直接向驱动取图。相同逻辑覆盖窗口重建后首次取帧。已有提交仍按实际索引等待，保留超时处理、信号量生命周期，以及上游混合时间线提交补值。`third_party/wgpu-hal/README-MENGINE.md` 记录依赖补丁。

## 原始证据与复现

产物根目录为主工作区 `G:/work/github/MEgine/tmp/docs-artifacts/task_9cfe611e/`。基线命令执行记录及退出码为 `baseline-rooted.log`、`baseline-rooted.exit`。回执位于 `baseline-rooted/swiftshader-vulkan/receipt.json`，SHA-256 `29db55c51e0141022138740411c02011481b519b45bdec559f73a1c0323e25e2`。同目录的 `native-threads-early.log` SHA-256 `cd587e44e8d9b423697c8d38c66b2d72113f739c808fcddc7fd93400b8bd7a6d`，保留启动、后台、焦点、原始抓帧和其他设备日志。

```powershell
$shared = 'G:/work/github/MEgine'
$artifacts = "$shared/tmp/docs-artifacts"
$out = "$artifacts/task_9cfe611e"
python -B -u "$out/rooted-repro.py" "$artifacts/task_47bfc1f7/android-production.json" --avd-home "$shared/tmp/avd-cea5f856" --avd MEgine_SwANGLE_cea5f856 --port 5682 --display-size 1280x720 --rotation 0 --out "$out/baseline-repro" --mode swiftshader-vulkan
$LASTEXITCODE
```

## 待批次验证

- QA 用此变更的同一生产双 ABI 包执行 AND-01 包体校验与安装、AND-02 冷启动、AND-04 Home 后恢复。记录实际适配器、提交、APK SHA-256、退出码和回执。以 `scripts/probe-android-first-frame.py` 依次执行 `swiftshader-vulkan`、`host-vulkan`、`swangle`、`host-gles`，确认 SwiftShader 路径实际选择 Vulkan。每种模式核对可见首帧、可见恢复、同 PID、音频挂起以及 F0／F1 各一次且有序。宿主 Vulkan 与此修复共用交换链路径，仍需检验混合信号量提交。两种 GLES 环境覆盖 Android 后端回退和窗口重建。
