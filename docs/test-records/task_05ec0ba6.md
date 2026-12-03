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

## 待生产批次验证

- 本单未生成修复后生产双 ABI APK，尚无修复候选的可见首帧、F0／F1 和同 PID 恢复回执。由 QA 用本提交、已有生产 CLI 及同一 `ForwardOnce` 测试夹具构建。沿用原设备夹具 `onComboWindow` T15 至 T1 的变更，夹具变更后 SHA-256 `bb503850da4f26a3fbbc4059c308f2de45e2da3a9f7213c23bd84721424d3500`。先在新目录准备夹具和安装产物，保存生产命令、退出码、V1/V2 验签、16 KiB 对齐、两份 ELF 和 APK SHA-256，再生成探针要求的 `android-production.json`。不要复用原构建脚本硬编码的 c2aff3a 输出目录。
- 在 QA 受管构建环境中将 `ME_ENGINE_ROOT` 设为修复候选工作树、`MENGINE_BUILD_ID` 设为候选提交。基线工具链及构建参数见 `tmp/docs-artifacts/task_51e958a6-c2aff3a/android/android-production.json`。构建示例中的 `$qaCli` 是冻结 CLI，`$isolatedFixture` 是隔离的设备夹具。设备验证中的 `$production` 指向新包的生产回执，四种模式均从同一回执读取并校验 APK。

```powershell
crew-build -- $qaCli build $isolatedFixture --target android-apk --release --abi arm64-v8a,x86_64 --out "$out/apk" *> "$out/build.log"
$buildExit = $LASTEXITCODE
Set-Content "$out/build.exit" $buildExit
if ($buildExit -ne 0) { throw "Android production build exited $buildExit" }
```

生成新包的 `android-production.json` 后执行设备检查。

```powershell
foreach ($mode in 'host-vulkan','swiftshader-vulkan','swangle','host-gles') {
    python -B -u scripts/probe-android-first-frame.py $production --avd-home $avdHome --avd $avd --port $port --display-size 1280x720 --rotation 0 --out "$out/device-$mode" --mode $mode
    Set-Content "$out/device-$mode.exit" $LASTEXITCODE
}
```

- 宿主 Vulkan 的关闭条件是报告及初始化日志均确认 Vulkan 和具体适配器，应用焦点下取得首帧和恢复帧，F0 `onClipStart` 与 F1 `onComboWindow` 各一次且顺序正确，Home 前后为同一 PID，`surface_dropped` 和 `frame_restored` 为真，并核对日志无新的 tombstone 或 ANR。该定向范围覆盖规格 §4.3 的生产包完整性、首帧及 Home 恢复。其余触摸、旋转、故障注入与跨端项目留在批次队列。
