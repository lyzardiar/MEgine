# task_9cfe611e · Android Player SwiftShader Vulkan 首次取帧

SwiftShader Vulkan 已越过 `surface_acquire`，可见首帧和同 PID 可见恢复仍未通过。保留 `8008c3a` 的 fence pool 定向修复和纯色帧拒绝规则。交换链复制、最近邻合成及精灵采样试验均已撤回，以下保留候选包和实测证据。

## 双 ABI APK 实测

- `task_b32b04ef` 冻结候选 `0374bb737008915a4abb04d789c5fd7e63bcf8e5` 的生产双 ABI APK SHA-256 为 `ec9c339187838e24a767fcd5fb78532b7f35e1b06b83b95f5072a650c5c0e56f`。SwiftShader 已越过首次取帧，F0／F1 各一次且有序。应用焦点下首帧和恢复帧均为全黑，补采恢复线程栈停在 `gfxstream_vk_CreateFramebuffer`。另有同适配器独立 Vulkan 探针通过二值同步和 UNORM 交换链传输操作呈现可见纯色，应用焦点下平均亮度为 111.000。
- 实验候选 `3c5d28c8ad3fdf60212d3aa8d709b9176b4f653b` 用同尺寸 sRGB 离屏渲染并复制到 UNORM FIFO 交换链。冷启动和恢复日志均确认命中，首帧和恢复帧仍全黑。生产 CLI 生成的 Debug 双 ABI APK SHA-256 为 `b15b65641a992acd04b7d3ef901beac50e27357c1f5308d890a12bd51abad15f`。受管构建、V1/V2 签名、ZIP 和 ELF 16 KiB 对齐及 26 项载荷审计均退出 0。审计 SHA-256 为 `b6e627c975ea19b268e8b1616f1e5bda34d679c86d99ff2c74d784dc0c9bfbb5`。
- 四种模式在 API 36 x86_64 无头 AVD 安装同一 APK。原始回执、焦点、运行日志和无损帧位于主工作区 `tmp/docs-artifacts/task_9cfe611e/candidate-3c5d28c/device-*/`，构建命令见同目录下的 `build-inputs.json`。

| 模式与实际适配器 | 退出码 | 平均亮度，首帧／恢复 | PID 与帧事件 | 回执 SHA-256 |
| --- | ---: | ---: | --- | --- |
| SwiftShader Vulkan · Vulkan / Goldfish GFXStream (SwiftShader Device (LLVM 10.0.0)) | 1 | 0.000／0.000 | 2604 全程一致，F0／F1 各一次且有序 | `ef006a37fdaa3c1a1bf5d594e95cc7927b58d64b53fe6c91fa68c00577d54228` |
| 宿主 Vulkan · Vulkan / Goldfish GFXStream (AMD Radeon RX 6800 XT) | 0 | 25.521／27.232 | 2744 全程一致，F0／F1 各一次且有序 | `e3ccfeb182b4476c1f03b8d942f0ef8179ce18460ee44021745227f48a520202` |
| SwANGLE · Gl / Android Emulator OpenGL ES Translator (Google SwiftShader) | 0 | 24.517／26.329 | 2629 全程一致，F0／F1 各一次且有序 | `1801994e50013b7c5ab707130a0de1779f5ab5c9f4dbc890e6779e834adb7285` |
| 宿主 GLES · Gl / Android Emulator OpenGL ES Translator (AMD Radeon RX 6800 XT)，同包重跑 | 0 | 21.830／27.232 | 2579 全程一致，F0／F1 各一次且有序 | `e9eab5adedeea135dbd3bff6a4b897c696b147c369a09945cfa1c44ecab00179` |

宿主 GLES 首轮 Activity 恢复超时，退出 1，回执 SHA-256 为 `b987eef53c6edbf05cc2f7c9c39e481cee7f93ea2fed0bf5d1ecd9f68a0275ee`。初轮与重跑证据分别位于 `device-host-gles/host-gles/` 和 `device-host-gles-retry/host-gles/`。四模式初轮命令、退出码和汇总为 `device-*.log`、`device-*.exit` 和 `device-summary.json`。

用保留 APK 复现失败。其余模式逐个将 `--mode` 改为 `host-vulkan`、`swangle` 或 `host-gles`，各用独立输出目录。

```powershell
$shared = 'G:/work/github/MEgine'
$out = "$shared/tmp/docs-artifacts/task_9cfe611e"
python -B -u scripts/probe-android-first-frame.py "$out/candidate-3c5d28c/android-production.json" --avd-home "$shared/tmp/avd-cea5f856" --avd MEgine_SwANGLE_cea5f856 --port 5676 --display-size 1280x720 --rotation 0 --out "$out/repro-3c5d28c-swiftshader-vulkan" --mode swiftshader-vulkan
$LASTEXITCODE
```

### GPU 读回

`diagnostic-readback/` 保存单 ABI 诊断包、源码、日志和回执。APK SHA-256 为 `9bef5d20a4b52b5b065458aa5e2149095cdad06b723855a16cb43dd896ac2429`，受管构建退出 0，设备门禁退出 1，回执 SHA-256 为 `eb6116640e8db7276a42556da73abd19e7c88883c905ec2bf857fe5802fe0a19`。冷启动和恢复 PID 均为 2547。首帧离屏纹理／交换链 GPU 读回的非黑像素数为 0／2048，恢复为 2048／0。两张系统抓帧的平均亮度均为 0.000。原始采样见 `device-swiftshader-vulkan/swiftshader-vulkan/cold.log` 与 `resumed.log` 中的 `SwiftShader pixel probe`。离屏输出已异常，进一步检查 2D 参考纹理和合成输出。

`diagnostic-reference/` 将读回插在同一渲染命令缓冲的参考纹理清屏、绘制和像素完美合成后。首帧 `320×180` 参考纹理清屏后为 57,344 个非黑像素，绘制后为 56,576 个，`1280×720` 合成结果为 0 个。接下来的两帧参考纹理绘制后均有 56,656 个非黑像素，合成结果分别为 1,024 和 0 个。APK SHA-256 为 `1902b01562a5b1a1baf14d6c7f5d6d9a5d07d074649f0984ea5cce99e3488042`，构建退出 0，设备门禁退出 1，PID 2624 全程一致，首帧与恢复帧均全黑。回执 SHA-256 为 `7d1c4c4d72527169f18d9218ed630a306b460e1673c2d1765c11054e511cbc4a`。三阶段采样见 `device-swiftshader-vulkan/swiftshader-vulkan/cold.log` 中的 `SwiftShader reference diagnostic`。

模拟器参数对照使用原冻结双 ABI APK。`control-no-deferred-submit/` 请求禁用 `VulkanQueueSubmitWithCommands`，启动日志仍报告 `useDeferredCommands: true`，因此该轮仅确认黑帧可复现。回执 SHA-256 为 `6b0b32166a34a841ab9ac7ce8e4fc63b6958ddae239567c03d89cbe10fc0afa7`。`control-host-memory/` 请求打开 `VulkanAllocateHostMemory`，设备门禁退出 1，首帧／恢复亮度均为 0.000，PID 2524 全程一致。回执 SHA-256 为 `aabfa83ee5a7e9b65ab71845e1302420aa2d96fbf79e0c36d08c41aa3f39400f`。参数和实际启动命令均在各自回执的 `argv` 中。

### 合成候选

`crates/me-render/src/pixel_perfect.rs` 与 `crates/me-render/src/shaders/pixel_perfect.wgsl` 用整数布局计算可见视口与裁剪后的纹理坐标，再用最近邻采样完成合成。像素中心仍按参考纹理整数缩放，黑边由原有清屏产生。`crates/me-android-player/src/surface.rs` 已撤回离屏交换链复制试验。

- `79396ea5c2e1148ea3c1856cfc8c648dbf94f1e4` 的 Android 构建由外层 CLI 返回 1，内部 Cargo 返回 101，`me-render` 的顶点布局槽缺少 `Some`。错误见 `candidate-79396ea/build.log`。`6a1c45f873abc3212a2193de28aadcdf7df2b961` 修正布局槽并重新发起双 ABI 验证。
- `python -B "$out/candidate-79396ea/geometry-check.py"` 退出 0。对照 239,622 个像素中心，覆盖放大、黑边和裁剪后的取样坐标。脚本及原始统计均保存在 `candidate-79396ea/`。

#### 最近邻合成候选 `6a1c45f`

生产 CLI 生成的 Debug 双 ABI APK SHA-256 为 `bfdc74246f8c68b647d346ef08a8867dcdb90aa5f1a17988e91b4887f7845aec`。受管构建、`apksigner`、`zipalign` 与 26 项载荷审计均退出 0。审计 SHA-256 为 `11cc48f2f043ce3e01bdf85b6581e14f6eb5c8fad390a6d86b8be03930b2ef32`。四种模式在同一 API 36 x86_64 无窗口 AVD 安装此 APK，均确认 F0／F1 各一次且有序。`arm64-v8a` 覆盖构建和包体静态校验。

| 模式与实际适配器 | 退出码 | 首帧与恢复 | PID | 回执 SHA-256 |
| --- | ---: | --- | ---: | --- |
| SwiftShader Vulkan · Vulkan / Goldfish GFXStream (SwiftShader Device (LLVM 10.0.0)) | 1 | 首帧为纯色 `RGB(14,18,26)`，亮度 18.000。挂起后焦点事件 5 秒超时，恢复画面为 ANR 对话框 | 2671 | `e5b3b8d5495888b8416019f32d106bad81cbdd32035a9b1708d9fb2194b0d4f8` |
| 宿主 Vulkan · Vulkan / Goldfish GFXStream (AMD Radeon RX 6800 XT) | 0 | 可见首帧／恢复亮度 21.808／27.232，收到 `Resumed` | 2644 | `9834b5a4b1b23e219b6758a83cc728814366ed9ae3e90fc01c5c3def383cf9f7` |
| SwANGLE · Gl / Android Emulator OpenGL ES Translator (Google SwiftShader) | 1 | 可见首帧亮度 24.472，首次恢复出现相同焦点事件超时 | 2564 | `68e701c022987d40aaefefa98a351fa45e83bd8f405c03e2f2b80419e3c3c502` |
| 宿主 GLES · Gl / Android Emulator OpenGL ES Translator (AMD Radeon RX 6800 XT) | 0 | 可见首帧／恢复亮度 21.808／27.232，收到 `Resumed` | 2542 | `350d94da035e45bf4a4723261522a7c9db44f20acf23f919ba7e3517afe1e914` |

同包补采线程栈时，SwiftShader Vulkan 在 3.466 秒内发出 Ready，PID 2853 一致，收到 `Resumed`，F0／F1 各一次且有序。首帧和恢复帧是相同的纯背景色，均缺少场景内容。旧探针只判亮度，退出 0，按像素内容判失败。回执 SHA-256 `d85cd968de1983c46ae9a57f5d314f0df96fb3d66a12f1d0d5030c3893046c26`。`native-threads-after-resume.log` 捕获 `android_main` 正在回收帧内 bind group，SHA-256 `4f5ee3822a12f91619472820022cf1a86de82d0dccec322ad3eb1c18307faae1`。SwANGLE 同包补测退出 0，亮度 20.908／26.329，PID 2750 一致且 F0／F1 各一次且有序，回执 SHA-256 `ca0472621d379af7b22146ef120dc488c328723e3e999ebe27946e6110e3a4a5`。

`scripts/probe-android-first-frame.py` 在动画事件场景像素判定中加入通道范围检查，纯色背景无法通过可见性检查。`python -B "$candidate/replay-frame-visibility.py" $candidate` 用 10 张已抓帧的统计值验证判定，退出 0，正确拦截 3 张纯色帧。`cargo test -q -p me-render --test pixel_perfect_frame` 在共享 `target/` 退出 0，4 通过。原始输出位于 `candidate-6a1c45f/pixel-perfect-frame.log` 与 `replay-frame-visibility.log`。

四模式的原始回执、日志及 PNG 位于 `candidate-6a1c45f/device-*/`。补采使用 `probe-rooted-resume.py`，结果在 `device-*-rooted-retry/`。`python -B "$candidate/audit.py"` 与 `python -B "$candidate/color-summary.py" $candidate` 均退出 0。初轮色彩汇总 `color-summary.json` SHA-256 为 `6387a7585025fe681c653efdab33175d4ce70bb123ca2f76e2723219a025c7dc`。原构建使用下方命令并以 `candidate-6a1c45f` 为产物目录，命令和退出码见 `build-inputs.json` 与 `build.exit`。

```powershell
$shared = 'G:/work/github/MEgine'
$out = "$shared/tmp/docs-artifacts/task_9cfe611e"
$candidate = "$out/candidate-6a1c45f"
$modes = @('swiftshader-vulkan','host-vulkan','swangle','host-gles')
& "$out/build-and-probe.ps1" -Name repro-build-6a1c45f -Abi 'arm64-v8a,x86_64' -Modes $modes
python -B -u scripts/probe-android-first-frame.py "$candidate/android-production.json" --avd-home "$shared/tmp/avd-cea5f856" --avd MEgine_SwANGLE_cea5f856 --port 5676 --display-size 1280x720 --rotation 0 --out "$out/repro-6a1c45f" --mode swiftshader-vulkan
$LASTEXITCODE
```

复核早先 GPU 读回，参考纹理清屏后的颜色和为 `57,344×58 = 3,325,952`。首帧精灵绘制后 `56,576×58 = 3,281,408`，后两帧也与 `56,656×58` 仅差 1。`58` 是背景色 RGB 通道之和。这些汇总只能确认背景，无法确认精灵采样正确。最近邻合成恢复了背景显示，精灵仍缺失。

#### 单 ABI 精灵采样诊断

基于 `6a1c45f` 的临时变更，仅在 Android gfxstream SwiftShader Vulkan 将 `ordered_quad` 的精灵精确 texel 读取替换为同一 texel 中心的 mip 0 最近邻采样。`EventStrip.png` 为 32×8、4 色且完全不透明。临时源码及 SHA-256 位于 `diagnostic-sprite-nearest/source/` 和 `source-sha256.txt`。APK SHA-256 为 `9276df12dc61515b654946f296619ade4572f76d89e7335d614c1c2fcb443f80`。受管构建、签名与 ZIP 对齐退出 0。

API 36 x86_64 的 Goldfish GFXStream (SwiftShader Device (LLVM 10.0.0)) 在 2.531 秒报告 Ready，PID 2542 全程一致，收到 `Suspended` 与 `Resumed`，F0／F1 各一次且有序。两张应用焦点抓帧仅有 `RGB(14,18,26)`，门禁退出 1。回执 SHA-256 为 `c0482fbcaa84485547a7519cfe935d4b89619f463f065fc0df0469b1b813e5f2`。原始日志、启动命令和帧在 `diagnostic-sprite-nearest/device-swiftshader-vulkan/`。用保留的同一 APK 和当前门禁复现。

```powershell
$shared = 'G:/work/github/MEgine'
$out = "$shared/tmp/docs-artifacts/task_9cfe611e"
python -B -u scripts/probe-android-first-frame.py "$out/diagnostic-sprite-nearest/android-production.json" --avd-home "$shared/tmp/avd-cea5f856" --avd MEgine_SwANGLE_cea5f856 --port 5676 --display-size 1280x720 --rotation 0 --out "$out/repro-sprite-nearest" --mode swiftshader-vulkan
$LASTEXITCODE
```

### 同 AVD 对照

沿用 `task_b32b04ef` 的 API 36 x86_64 AVD、旧包及 1280×720 固定横屏，用现有 `scripts/probe-android-first-frame.py` 和独立 Vulkan 清屏探针复跑。目录相对主工作区为 `tmp/docs-artifacts/task_9cfe611e/wsi-format/`。

| 实测 | 退出码与结果 | 回执 SHA-256 |
| --- | --- | --- |
| `baseline-control/swiftshader-vulkan/` | Player 门禁退出 1。首帧／恢复亮度均为 0.000，焦点在应用，PID 2641 全程一致，F0／F1 各一次且有序。独立二值与补值混合提交的清屏均可见，亮度 111.000。 | `d8fce2231f71bec23ae67097f32245a974d792f95e6cd14aa2b616bb52db17c7` |
| `format-control/swiftshader-vulkan/` | 旧 Player 门禁退出 1，PID 2411 全程一致，首帧／恢复均为 0.000。独立清屏四项均完成 acquire、submit、present，UNORM 传输／附件亮度 111.000，sRGB 传输／附件亮度 165.000。 | `89834200fc8e0165fb145bbcb965b4e9b7ba527238faad4c4d131e142cd39667` |

四组清屏结果表明简单交换链呈现可用，黑帧发生于完整 Player 路径，尚未隔离到单一驱动调用。差分探针 APK SHA-256 为 `b70e0f3648428e52dfd0b3616d7a33a09e89a9467cbcf978a266b12ba7cd3e01`，受管构建退出 0。探针源码和构建命令在该目录的 `src/`，复跑脚本为 `probe.py`，原始日志及帧与回执同目录。

```powershell
$shared = 'G:/work/github/MEgine'
$artifacts = "$shared/tmp/docs-artifacts"
$wsi = "$artifacts/task_9cfe611e/wsi-format"
$baseline = "$artifacts/task_b32b04ef/android-production.json"
python -B -u scripts/probe-android-first-frame.py $baseline --avd-home "$shared/tmp/avd-cea5f856" --avd MEgine_SwANGLE_cea5f856 --port 5674 --display-size 1280x720 --rotation 0 --out "$wsi/baseline-control-repro" --mode swiftshader-vulkan --vulkan-control "$artifacts/subtask_f7829ce4/vulkan-probe/vulkan-probe.apk"
$LASTEXITCODE
python -B -u "$wsi/probe.py" $baseline --avd-home "$shared/tmp/avd-cea5f856" --avd MEgine_SwANGLE_cea5f856 --port 5674 --display-size 1280x720 --rotation 0 --out "$wsi/format-control-repro" --mode swiftshader-vulkan --vulkan-control "$wsi/apk/vulkan-probe.apk"
$LASTEXITCODE
```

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

## 待批次验证

- 当前失败项为 SwiftShader Vulkan 的场景像素缺失。最近邻合成及单 ABI 精灵采样诊断均复现，根因仍需在纹理上传、精灵绘制与合成之间继续隔离。初轮 SwiftShader Vulkan 与 SwANGLE 各出现一次焦点事件超时，后续同包两模式均收到同 PID `Resumed`，合并验证时保留初轮结果。
- 进一步修复后，用同一新生产双 ABI 包执行 AND-01 包体校验与安装、AND-02 冷启动、AND-04 Home 后恢复。按 `swiftshader-vulkan`、`host-vulkan`、`swangle`、`host-gles` 依次运行，核对实际适配器、首帧／恢复场景像素、同 PID、音频挂起以及 F0／F1 各一次且有序。候选 `6a1c45f` 上的通过结果仅归于该 APK。交付树与 `1d1beab` 的运行时代码一致，交付提交未重新打包。

在 QA 集成候选工作目录执行，沿用上面的 `$shared`、`$artifacts` 和 `$out`。本任务候选相对冻结 CLI 的源码核对 `git diff --quiet 1f0ac64 8008c3a -- crates/me-cli` 退出 **0**。集成候选如含 CLI 改动，使用该版本 CLI。

```powershell
$baseline = Get-Content "$artifacts/task_b32b04ef/android-production.json" -Raw | ConvertFrom-Json
foreach ($setting in $baseline.environment.PSObject.Properties) {
    if ($setting.Name -notin @('CARGO_TARGET_DIR', 'ME_ENGINE_ROOT', 'MENGINE_BUILD_ID')) {
        [Environment]::SetEnvironmentVariable($setting.Name, [string]$setting.Value, 'Process')
    }
}
$env:ME_ENGINE_ROOT = (Get-Location).Path
$env:MENGINE_BUILD_ID = (git rev-parse HEAD).Trim()
$env:ME_GRADLE_BIN = "$artifacts/testing-batches/animation-clip-events/task_51e958a6/release-79a0539/android-closeout/toolchain/gradle-8.10.2/bin/gradle.bat"
$fixture = "$artifacts/task_b32b04ef/fixture"
crew-build -- "$shared/tmp/shared-release-candidates/57029e4/me-cli.exe" build $fixture --target android-apk --debug --abi arm64-v8a,x86_64 --out "$out/apk"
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
