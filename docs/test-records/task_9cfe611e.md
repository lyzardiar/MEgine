# task_9cfe611e · Android Player SwiftShader Vulkan 首次取帧

## 返工 · 可见呈现

- `task_b32b04ef` 冻结候选 `0374bb737008915a4abb04d789c5fd7e63bcf8e5` 的生产双 ABI APK SHA-256 为 `ec9c339187838e24a767fcd5fb78532b7f35e1b06b83b95f5072a650c5c0e56f`。SwiftShader 已越过首次取帧，F0／F1 各一次且有序。应用焦点下首帧和恢复帧均为全黑，补采恢复线程栈停在 `gfxstream_vk_CreateFramebuffer`。另有同适配器独立 Vulkan 探针通过二值同步和 UNORM 交换链传输操作呈现可见纯色，应用焦点下平均亮度为 111.000。
- `crates/me-android-player/src/surface.rs` 对 Vulkan / gfxstream / SwiftShader 且支持对应 UNORM 格式与 `COPY_DST` 的表面，改为用同尺寸的 sRGB 离屏纹理渲染，再逐字节复制到 UNORM 交换链图像。冷启动和窗口重建复用此路径。继续使用 FIFO 交换链与既有 Vulkan fence pool。
- 快速审查确认 wgpu 30.0.2 按去除 sRGB 后缀后的格式判断纹理复制兼容性，且复制完整表面尺寸。实际包体和设备结果待登记。

## 定位与变更

- 沿用 `task_05ec0ba6` 的同包失败回执。生产双 ABI 基线 `1f0ac644e33b661a53faf5de3fcc9ed78d625ac9`，APK SHA-256 `c20b9a7bc61a9e73b6caf64bed008401c9d8bc75724827806957f1ea46629fec`，原失败回执 SHA-256 `eb84c10b6d61c621e5ff4fdf3faa6739e0c27f25a8a89b0b3cbaffc130ffb1dd`。
- 在同一 API 36 x86_64 无窗口 AVD 以 `-gpu swiftshader` 重跑基线，退出 **1**。实际适配器为 Vulkan / Goldfish GFXStream (SwiftShader Device (LLVM 10.0.0))。应用焦点下首帧亮度 0.000，仅 F0，未产生 Ready。Home 前后均为 PID 2613，探针因缺少 Ready 跳过恢复。
- 原失败线程采样因权限只返回 `debuggerd: root is required`。本轮在该临时 AVD 上以 `adb root` 重采，`android_main` 在 `NativeSwapchain::acquire → DeviceShared::wait_for_fence → gfxstream_vk_WaitSemaphores → qemu_pipe_read`。首次取帧时交换链信号量的历史提交索引为 0，尚未调用 `vkAcquireNextImageKHR`。
- 同一 SDK 的宿主 SwiftShader ICD 用最小 Vulkan 探针验证了等待语义。计数器 1 等待 0 和计数器 2 等待 1 分别在 1008.69 ms 和 1014.59 ms 后返回 `VK_TIMEOUT`。等待等于当前计数的值立即通过，等待已触发的 Vulkan fence 也在 0.02 ms 内通过。启动上传已经可以推进计数器，后续交换链信号量复用也可能等待早于当前计数的提交。
- `third_party/wgpu-hal/src/vulkan/adapter.rs` 针对 Android 的 `gfxstream` SwiftShader 适配器选用 wgpu 既有的 Vulkan fence pool。取帧仍等待对应 GPU 提交，启动和窗口重建均使用同一同步路径。上游混合时间线提交补值继续覆盖使用时间线信号量的适配器。`third_party/wgpu-hal/README-MENGINE.md` 记录依赖补丁。

## 原始证据与复现

产物根目录为主工作区 `G:/work/github/MEgine/tmp/docs-artifacts/task_9cfe611e/`。基线命令执行记录及退出码为 `baseline-rooted.log`、`baseline-rooted.exit`。回执位于 `baseline-rooted/swiftshader-vulkan/receipt.json`，SHA-256 `29db55c51e0141022138740411c02011481b519b45bdec559f73a1c0323e25e2`。同目录的 `native-threads-early.log` SHA-256 `cd587e44e8d9b423697c8d38c66b2d72113f739c808fcddc7fd93400b8bd7a6d`，保留启动、后台、焦点、原始抓帧和其他设备日志。

```powershell
$shared = 'G:/work/github/MEgine'
$artifacts = "$shared/tmp/docs-artifacts"
$out = "$artifacts/task_9cfe611e"
python -B -u "$out/rooted-repro.py" "$artifacts/task_47bfc1f7/android-production.json" --avd-home "$shared/tmp/avd-cea5f856" --avd MEgine_SwANGLE_cea5f856 --port 5682 --display-size 1280x720 --rotation 0 --out "$out/baseline-repro" --mode swiftshader-vulkan
$LASTEXITCODE
```

宿主 SwiftShader 探针为 `python -B -u "$out/host-swiftshader-timeline.py" <ANDROID_HOME>`，退出 **0**。实际适配器、计数值、Vulkan 返回值和耗时见 `host-swiftshader-fence-comparison.log`，SHA-256 `0cca5cfab4e730e700ce670bca79c7f3ebd29545870a9300bc594b9baa272ecc`。

## 本次快速检查

- 修复代码候选 `8008c3a02621d3e63d34bdaf6104e563d2cbc6dc` 已推送 `agentcrew/task_9cfe611e`。`rustfmt --edition 2021 --check third_party/wgpu-hal/src/vulkan/adapter.rs` 与 `git diff --check a4148ec` 均退出 **0**。
- `cargo check -p me-android-player --target x86_64-linux-android --message-format=short` 使用主工作区共享 `target/`。排队超过 11 分钟，取消前仍未获得受管构建锁，未进入编译。会话退出 **1**，证据为 `android-check.log` 和 `android-check-session.exit`。可用同一命令重新排队。
- 本轮未生成修复候选 APK，因此没有新包指纹或四模式设备结果。

## 待批次验证

- QA 用此变更的同一生产双 ABI 包执行 AND-01 包体校验与安装、AND-02 冷启动、AND-04 Home 后恢复。记录实际适配器、提交、APK SHA-256、退出码和回执。以 `scripts/probe-android-first-frame.py` 依次执行 `swiftshader-vulkan`、`host-vulkan`、`swangle`、`host-gles`，确认 SwiftShader 路径实际选择 Vulkan。每种模式核对可见首帧、可见恢复、同 PID、音频挂起以及 F0／F1 各一次且有序。宿主 Vulkan 与此修复共用交换链路径，仍需检验混合信号量提交。两种 GLES 环境覆盖 Android 后端回退和窗口重建。

在 QA 集成候选工作目录执行，沿用上面的 `$shared`、`$artifacts` 和 `$out`。本任务候选相对冻结 CLI 的源码核对 `git diff --quiet 1f0ac64 8008c3a -- crates/me-cli` 退出 **0**。集成候选如含 CLI 改动，使用该版本 CLI。

```powershell
$baseline = Get-Content "$artifacts/task_47bfc1f7/android-production.json" -Raw | ConvertFrom-Json
foreach ($setting in $baseline.environment.PSObject.Properties) {
    if ($setting.Name -notin @('CARGO_TARGET_DIR', 'ME_ENGINE_ROOT', 'MENGINE_BUILD_ID')) {
        [Environment]::SetEnvironmentVariable($setting.Name, [string]$setting.Value, 'Process')
    }
}
$env:ME_ENGINE_ROOT = (Get-Location).Path
$env:MENGINE_BUILD_ID = (git rev-parse HEAD).Trim()
$env:ME_GRADLE_BIN = "$artifacts/testing-batches/animation-clip-events/task_51e958a6/release-79a0539/android-closeout/toolchain/gradle-8.10.2/bin/gradle.bat"
$fixture = "$out/fixture"
crew-build -- "$shared/tmp/shared-release-candidates/c2aff3a/me-cli.exe" build $fixture --target android-apk --release --abi arm64-v8a,x86_64 --out "$out/apk"
$LASTEXITCODE
if ($LASTEXITCODE -ne 0) { throw 'Android production build failed' }
$manifestFile = Get-Item "$out/apk/mengine-android-manifest.json"
$manifest = Get-Content $manifestFile.FullName -Raw | ConvertFrom-Json
$apk = Join-Path $manifestFile.DirectoryName $manifest.apk_file
$sha = (Get-FileHash -LiteralPath $apk).Hash.ToLowerInvariant()
$bin = "$env:ANDROID_HOME/build-tools/36.1.0"
& "$bin/apksigner.bat" verify --verbose --min-sdk-version 23 $apk
$LASTEXITCODE
& "$bin/zipalign.exe" -c -P 16 -v 4 $apk
$LASTEXITCODE
@{
    environment = @{ ANDROID_HOME = $env:ANDROID_HOME; MENGINE_BUILD_ID = $env:MENGINE_BUILD_ID }
    apk = @{ path = $apk; sha256 = $sha; manifest = $manifest }
} | ConvertTo-Json -Depth 20 | Set-Content "$out/android-production.json"
python -B -u scripts/probe-android-first-frame.py "$out/android-production.json" --avd-home "$shared/tmp/avd-cea5f856" --avd MEgine_SwANGLE_cea5f856 --port 5676 --display-size 1280x720 --rotation 0 --out "$out/production-device" --mode swiftshader-vulkan --mode host-vulkan --mode swangle --mode host-gles
$LASTEXITCODE
```
