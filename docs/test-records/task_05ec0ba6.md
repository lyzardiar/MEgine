# task_05ec0ba6 · Android Player Vulkan 首次提交

## 修复范围

- 代码候选 `1f0ac644e33b661a53faf5de3fcc9ed78d625ac9`，分支 `agentcrew/task_05ec0ba6`。
- `Cargo.toml`、`Cargo.lock`、`third_party/wgpu-hal/` 将锁定的 wgpu-hal 30.0.2 接入本地 Cargo 补丁。回移上游 `f718d4420925da62945c7fdd16459fc0db87e490` 的 `semaphore_list.rs` 变更。当等待或信号列表含有时间线信号量时，为两个列表中的每个二值信号量补齐 Vulkan 忽略的占位值。纯二值提交仍省略 `VkTimelineSemaphoreSubmitInfo`。[wgpu#10677](https://github.com/gfx-rs/wgpu/pull/10677)
- 修复位于 `vkQueueSubmit` 参数构造处，覆盖首帧、后续帧与 Surface 重建后的提交。继续使用规格 §2.1–2.4 的 Vulkan 优先握手、现有生命周期和日志协议。补丁也进入其他平台的 Vulkan HAL，更新 wgpu 时按 `third_party/wgpu-hal/README-MENGINE.md` 移除回移。
- SwiftShader Vulkan 的观测停点早于提交。该问题和宿主 GLES 首轮焦点 ANR 保留为独立待测项。

## 原生产包实测与证据

冻结源码 ID `c2aff3aef9507d641fcdd49c318feb7e4cdbfca5`，生产 APK SHA-256 `e4a381e86016edaed98c52f7c1adf789fb1dac1a4c78a1d5fce649276ca23f57`。生产回执 SHA-256 `bc8dfd7e8336105ad3ae8d887d6bb8af2242754552f85f8055525ffb094b978b`。原包及两份 ELF 指纹现场重核一致，`arm64-v8a` 和 `x86_64` 的 `PT_LOAD` 对齐均为 16 KiB。

| 模式与实际后端 | 首帧／恢复帧 | F0／F1 | PID 与门禁退出码 |
| --- | --- | --- | --- |
| 宿主 Vulkan，Goldfish GFXStream / AMD RX 6800 XT，`ranchu` | `frame_submit` 后 39 ms 收到 SIGSEGV，`on_vkQueueSubmit+4509`，驱动 Build ID `0422ce88257255a4c74341ca8e2bf5f7`。未到 `frame_present`，截图焦点为系统桌面。 | 1／0 | 2627 退出，无恢复，门禁 1。 |
| SwANGLE，Gl / Google SwiftShader | 首帧和恢复帧均取得应用焦点，平均亮度 26.471／26.329。 | 1／1 | 3062 全程一致，门禁 0。 |
| 宿主 GLES 首轮，Gl / AMD RX 6800 XT | 首帧可见，恢复截图被 ANR 对话框遮挡。`resumed.log` 记录 `FocusEvent(hasFocus=false)` 等待 5001 ms。 | 1／1 | 2794 全程一致，恢复门禁 1。 |
| 宿主 GLES 复跑，Gl / AMD RX 6800 XT | 首帧和恢复帧均可见，平均亮度 27.232／27.232。 | 1／1 | 2963 全程一致，门禁 0。 |
| SwiftShader Vulkan，前序 79a0539 动画 APK，`ranchu` | 停在 `surface_acquire`，应用焦点下亮度 0.000，未到 `frame_submit` 或 Ready。 | 1／0 | 2256 冷启动与后台采样时仍存活，无恢复，门禁 1。 |

四条 c2aff3a 回执位于主工作区 `tmp/docs-artifacts/task_51e958a6-c2aff3a/device-*/`，保留 `cold.log`、`resumed.log`、焦点和原始抓帧。SwiftShader Vulkan 原始回执位于 `tmp/docs-artifacts/subtask_f7829ce4/animation/swiftshader-vulkan/`，保留 `native-threads.log` 和 `late-log.log`。五条回执及对应关键原始日志的路径与 SHA-256 位于 `tmp/docs-artifacts/task_05ec0ba6/retained-evidence.json`，索引 SHA-256 `eafc704f5c33e699f0c97b1bce13e4fc70ec0cb2cf50657d0d8a624f370914e2`。独立探针的二值、混合提交与补值差分用于定位驱动触发条件，记录见 [subtask_f7829ce4](subtask_f7829ce4.md)。

### 原包复现

在任务工作树中执行。使用专属 AVD 与空闲偶数端口，脚本启用 `-no-window -no-audio -no-snapshot -read-only`，安装前校验 APK 指纹。

```powershell
$shared = 'G:/work/github/MEgine'
$base = "$shared/tmp/docs-artifacts/task_51e958a6-c2aff3a/android/android-production.json"
$out = "$shared/tmp/docs-artifacts/task_05ec0ba6/repro-c2aff3a"
python -B -u scripts/probe-android-first-frame.py $base --avd-home "$shared/tmp/avd-cea5f856" --avd MEgine_SwANGLE_cea5f856 --port 5662 --display-size 1280x720 --rotation 0 --out $out --mode host-vulkan
```

SwANGLE 和 GLES 对照将 `--mode` 分别设为 `swangle`、`host-gles`，并为每次运行分配不同输出目录。SwiftShader 停滞的原包、AVD 和复现命令见前序记录 §复现命令。

## 本次快速检查

- `cargo tree --locked --offline -p me-android-player --target x86_64-linux-android -i wgpu-hal --depth 2` 退出 0，Android 依赖图实际解析到仓库内的 30.0.2。校对发布归档 SHA-256 后逐文件比较，82 个归档文件一致，1 个 Rust 文件仅加入上游 15 行。归档的独立锁文件和未规范化清单由工作区及发布清单取代。
- `cargo check --locked --offline -p me-android-player --target x86_64-linux-android --message-format=short` 首次退出 101。`rquickjs-sys` 的 bindgen 需要 `LIBCLANG_PATH`，当前默认 shell 未配置。原始输出为 `tmp/docs-artifacts/task_05ec0ba6/me-android-player-x86_64-check.log`。
- 沿用基线生产回执中的 NDK r27c、`LIBCLANG_PATH` 和 `BINDGEN_EXTRA_CLANG_ARGS`，将目标 C/C++ 编译器设为 NDK `clang`／`clang++`、归档器设为 `llvm-ar`、C/C++ 目标参数设为 `--target=x86_64-linux-android26` 后复跑同一命令，退出 0。日志确认编译使用本地 `third_party/wgpu-hal`。原始输出为 `tmp/docs-artifacts/task_05ec0ba6/me-android-player-x86_64-ndk-check.log`，SHA-256 `213f6cbc165c16d9ec2ce084a3efb62041318977116aad3cb8214a14207c25fb`。
- `Get-FileHash -Algorithm SHA256` 复核证据索引中的 12 个文件，全部匹配，包括基线 APK、生产回执和五组设备回执及关键日志。另核对 17 张原始抓帧，SHA-256 均与各自回执匹配。基线双 ABI ELF 指纹与页对齐也已核实。`apksigner verify --verbose --min-sdk-version 23 <原 APK>` 退出 0，V1、V2 均为 `true`，原始输出 `tmp/docs-artifacts/task_05ec0ba6/baseline-apksigner-v1-v2.log`。

## 修复候选生产 APK 定向验收

- `task_47bfc1f7` 首次等待受管构建队列后中断，退出 1。后续受管构建退出 0，以固定源码 `1f0ac64`、冻结 CLI 及相同 `ForwardOnce` 夹具构建生产 Release 双 ABI APK。应用 Ready 回执中的 `build_id` 确认为该源码提交。当前任务分支已包含 `1f0ac64`，`git merge-base --is-ancestor 1f0ac64 HEAD` 及 `git diff --exit-code 1f0ac64 HEAD -- Cargo.toml third_party/wgpu-hal` 均退出 0。设备结果归属固定修复候选；当前合并树未重打包。受管构建复现命令、工具链、夹具指纹及原始 `build-retry.log` 见 [task_47bfc1f7](task_47bfc1f7.md)。
- 下列产物位于主工作区 `G:/work/github/MEgine/tmp/docs-artifacts/`。生产 APK `task_47bfc1f7/apk/animation-clip-events-debug.apk` SHA-256 `c20b9a7bc61a9e73b6caf64bed008401c9d8bc75724827806957f1ea46629fec`；`task_47bfc1f7/android-production.json` SHA-256 `3ceb88508f4f47e08df7f790fed8c90ff9ed23d9c0eb077814866d0620e99b50`。包体审计退出 0，V1/V2 验签、16 KiB ZIP 对齐、arm64-v8a 与 x86_64 各 4 个 ELF `PT_LOAD` 段 16 KiB 对齐、26 项资产索引校验均通过。APK、四组 QA 回执和其中 11 张抓帧的 SHA-256 已复核，四组回执均记录同一 APK 指纹。

### §2.1–2.4、§4.3 定向判定

API 36 x86_64 无窗口模拟器，1280×720，使用 `ForwardOnce` 生产夹具执行 AND-01 包体校验与安装、AND-02 冷启动、AND-04 Home 挂起与恢复。三条通过路径均为应用窗口内可见帧，F0 `onClipStart` 后接 F1 `onComboWindow`，各一次。QA 原始回执位于 `task_47bfc1f7/device-<mode>/<mode>/`。

| 实测模式与后端 | 门禁退出码 | 首帧／恢复帧平均亮度、事件及进程 |
| --- | --- | --- |
| 宿主 Vulkan，Goldfish GFXStream / AMD RX 6800 XT | 0 | 21.808／27.232，F0／F1 各一次，PID 2525 全程一致。 |
| SwANGLE，Gl / Google SwiftShader | 0 | 24.630／26.329，F0／F1 各一次，PID 2397 全程一致。 |
| 宿主 GLES，Gl / AMD RX 6800 XT | 0 | 25.521／27.232，F0／F1 各一次，PID 2493 全程一致。 |
| SwiftShader Vulkan，Goldfish GFXStream / SwiftShader Device (LLVM 10.0.0)，`ranchu` | 1 | 停在 `surface_acquire`，应用焦点下全黑，未到 `frame_submit` 或 Ready。仅 F0，PID 2448 冷启动和后台采样存活，无恢复帧。 |

本单用同一生产 APK 复跑宿主 Vulkan，命令与模拟器均退出 0。初始化日志和 Ready 均确认 Vulkan / Goldfish GFXStream (AMD Radeon RX 6800 XT)。起动后 2.284 秒内观察到唯一 Ready，`rendered_frames=1`，音频回执为 `Mock`。应用焦点下首帧／恢复帧平均亮度 25.499／27.232，F0／F1 各一次且有序。PID 2505 冷启动、后台和恢复一致，`surface_dropped=true`、`audio_paused=true`、`frame_restored=true`，帧计数 57 → 58。冷启动及恢复日志检索 `fatal signal|fatal exception|ANR in com\.mengine|tombstone` 退出 1，无命中。

本单原始回执 `task_05ec0ba6/qa-apk-host-vulkan-recheck/host-vulkan/receipt.json` SHA-256 `d2d8b7007639beaa87d42e4bd54f9f3ab3a387e520fd88487109c0e7ff3de2fd`。同目录保留 `cold.log`、`resumed.log`、焦点和抓帧，上一级 `probe.exit` 记录退出 0。复现时选择空闲偶数端口与新输出目录；脚本安装前核对 APK SHA-256。四模式复验可分别替换 `--mode`，每次使用独立输出目录。

```powershell
$shared = 'G:/work/github/MEgine'
$production = "$shared/tmp/docs-artifacts/task_47bfc1f7/android-production.json"
$out = "$shared/tmp/docs-artifacts/task_05ec0ba6/qa-apk-host-vulkan-recheck"
python -B -u scripts/probe-android-first-frame.py $production --avd-home "$shared/tmp/avd-cea5f856" --avd MEgine_SwANGLE_cea5f856 --port 5672 --display-size 1280x720 --rotation 0 --out $out --mode host-vulkan
$LASTEXITCODE
```

### 返工轮新增证据：旧包与修复包背靠背对照

在同一只读无窗口 AVD 上顺序安装两份生产 Release 双 ABI APK。两轮均为 API 36 x86_64、相同系统镜像指纹、1280×720，初始化日志均报告 Vulkan / Goldfish GFXStream (AMD Radeon RX 6800 XT)，来宾 Vulkan 驱动为 `ranchu`。两包内 27 个 `assets/` 文件逐字节相同，含 `ForwardOnce.mscene.bin`，其 SHA-256 为 `5439124110fa0d74c2049cc6358d22572d1cd73122c8fa4a562afad7b3f5a415`。

| 同设备对照 | 探针退出码 | 实测结果 |
| --- | --- | --- |
| `c2aff3a` 旧包 | 1 | PID 2424 在首次 `frame_submit` 后 24 毫秒收到 SIGSEGV，栈为 `vulkan.ranchu.so` → `ResourceTracker::on_vkQueueSubmit+4509`，驱动 Build ID `0422ce88257255a4c74341ca8e2bf5f7`。仅 F0，进程退出，无应用首帧或恢复帧。 |
| `1f0ac64` 修复包 | 0 | 通过 `frame_submit` 与 `frame_present`，2.297 秒观察到 Ready，首帧／恢复帧在应用焦点下平均亮度 21.808／27.232，F0／F1 按序各一次。Home 前、后台和恢复后均为 PID 2343，`surface_dropped`、`audio_paused`、`frame_restored` 均为 true，帧计数 67 → 68。Ready 报告 `AAudio` 和 `Rgba8UnormSrgb`。冷启动及恢复日志未见崩溃或 ANR。 |

新证据根目录 `G:/work/github/MEgine/tmp/docs-artifacts/task_05ec0ba6/host-vulkan-paired-recheck/`。旧包回执 `baseline/host-vulkan/receipt.json` 的 SHA-256 为 `68a7b8b20754fc703418c84faad97eece2e799fa9efc096e483a298cbaac121c`，修复包回执 `fixed/host-vulkan/receipt.json` 为 `ba5f19c75825c3cd459444241b54f3366ee22a309dc7493385caa58704d98147`。对应目录保留日志、焦点与原始帧，抓帧哈希已逐张核对，`baseline/probe.exit` 和 `fixed/probe.exit` 记录实际退出码。修复包重新执行 `apksigner verify --verbose --min-sdk-version 23` 和 `zipalign -c -P 16 -v 4` 均退出 0，详见 `fixed-apksigner.log`、`fixed-zipalign.log`，另核对了两份 ELF 各 4 个 `PT_LOAD` 段的 16 KiB 对齐及指纹。SwiftShader Vulkan、SwANGLE 和宿主 GLES 沿用上表同 SHA-256 的 QA 结果，旧轮原始证据仍保留。

```powershell
$shared = 'G:/work/github/MEgine'
$artifacts = "$shared/tmp/docs-artifacts"
$out = "$artifacts/task_05ec0ba6/host-vulkan-paired-recheck"
python -B -u scripts/probe-android-first-frame.py "$artifacts/task_51e958a6-c2aff3a/android/android-production.json" --avd-home "$shared/tmp/avd-cea5f856" --avd MEgine_SwANGLE_cea5f856 --port 5674 --display-size 1280x720 --rotation 0 --out "$out/baseline" --mode host-vulkan
$LASTEXITCODE
python -B -u scripts/probe-android-first-frame.py "$artifacts/task_47bfc1f7/android-production.json" --avd-home "$shared/tmp/avd-cea5f856" --avd MEgine_SwANGLE_cea5f856 --port 5676 --display-size 1280x720 --rotation 0 --out "$out/fixed" --mode host-vulkan
$LASTEXITCODE
```

## 待批次验证

- SwiftShader Vulkan 在修复包上仍失败，复现时使用上述命令与 `--mode swiftshader-vulkan`。失败回执 SHA-256 `eb84c10b6d61c621e5ff4fdf3faa6739e0c27f25a8a89b0b3cbaffc130ffb1dd`，同目录保留 `native-threads.log` 和 `late-log.log`，继续定位首次交换链取帧。历史索引中的 12 份证据已再次核对，保留旧包 ranchu 首次提交崩溃、SwiftShader 停滞和宿主 GLES 首轮 ANR。
- arm64 仅有包内静态证据。集成候选 APK 及 arm64 设备运行、Canvas 专用夹具 ROI 对照、触摸、旋转、故障注入和桌面／WebGPU 回归留给 QA 批次。
