# task_b32b04ef · Android Player SwiftShader Vulkan 生产双 ABI 复验

## 固定候选与构建

- 回交 `task_9cfe611e`。远端 `agentcrew/task_9cfe611e` 为 `0374bb737008915a4abb04d789c5fd7e63bcf8e5`，`git merge-base --is-ancestor 8008c3a 0374bb7` 退出 0。核对时远端集成分支 `rewrite/v2` 为 `08da936172b60d0cdb8860f7b9830b68a3d8b749`。以指定提交归档到独立源码目录，工作树业务源码保持完整。
- 该提交的 Git tree 为 `9c92e52d507f4eac68486c345022ef78eca1a228`，源码归档 SHA-256 为 `60e655d975094f0843ac63e0f3c6f65a34eece7b8489c1d7151b03a9d743bdd6`，`Cargo.lock` SHA-256 为 `34de31af7b926dd102274163795a568b1c149a336f2e14c3c63cdfe7a51e5a88`。
- `git diff --quiet 57029e4 0374bb7 -- crates .cargo` 退出 0。复用 `57029e4` 的 Windows x64 冻结 CLI，SHA-256 为 `faee1cd9c42ab4602c2c8d8352b9eb4fbc9674a4adaab24e60cefbc921cd6b7c`。工作区清单和锁文件差异来自候选内的 `wgpu-hal` 本地补丁，实际 Android Player 从 `0374bb7` 源码编译。
- 使用 `task_47bfc1f7` 的 ForwardOnce 夹具、NDK r27c、Gradle 8.10.2 和 API 36 x86_64 AVD。夹具 T1 SHA-256 为 `bb503850da4f26a3fbbc4059c308f2de45e2da3a9f7213c23bd84721424d3500`。`build-inputs.json` 与 `fixture-inputs.json` 保留实际环境、命令与夹具文件指纹。原始证据目录为主工作区 `G:/work/github/MEgine/tmp/docs-artifacts/task_b32b04ef/`。

```powershell
$shared = 'G:/work/github/MEgine'
$out = "$shared/tmp/docs-artifacts/task_b32b04ef"
$freeze = "$shared/tmp/shared-release-candidates/0374bb7"
$inputs = Get-Content "$out/build-inputs.json" -Raw | ConvertFrom-Json
foreach ($item in $inputs.environment.PSObject.Properties) {
    if ($item.Name -ne 'CARGO_TARGET_DIR') {
        [Environment]::SetEnvironmentVariable($item.Name, [string]$item.Value, 'Process')
    }
}
crew-build -- "$shared/tmp/shared-release-candidates/57029e4/me-cli.exe" build "$out/fixture" --target android-apk --release --abi arm64-v8a,x86_64 --out "$freeze/apk"
```

受管构建退出 **0**，继承共享 `target/`。原始输出与退出码为 `build.log`、`build.exit`。冻结清单位于 `tmp/shared-release-candidates/0374bb7/candidate.json`，SHA-256 为 `aa776f6f3088313f48587d0fd1e00676d239e67916a7ef06ac61f6cf22fa8717`。APK 位于同目录 `apk/animation-clip-events-debug.apk`，83,287,794 字节，SHA-256 为 `ec9c339187838e24a767fcd5fb78532b7f35e1b06b83b95f5072a650c5c0e56f`。

## AND-01 包体校验

`python -B -u "$out/audit.py"` 退出 **0**。APK 为 Release，`debuggable=false`。以下命令分别退出 **0**，日志为 `apksigner.log` 和 `zipalign.log`：

```powershell
$apk = "$freeze/apk/animation-clip-events-debug.apk"
& "$env:ANDROID_HOME/build-tools/35.0.0/apksigner.bat" verify --verbose --min-sdk-version 23 $apk
& "$env:ANDROID_HOME/build-tools/35.0.0/zipalign.exe" -c -P 16 -v 4 $apk
```

V1 与 V2 均为 true，26 条资产索引的长度和 BLAKE3 一致，指定载荷为 ZIP Store。两个 `libme_android_player.so` 各有 4 个 `PT_LOAD` 段，全部为 `0x4000` 对齐。

| ABI | ELF machine | ZIP 载荷偏移（字节） | ELF SHA-256 |
| --- | ---: | ---: | --- |
| arm64-v8a | 183 | 16384 | `97bec0a227eb3882d63a23902fcf19baad3cd59fd9931487b3bad75ab3e2da03` |
| x86_64 | 62 | 41074688 | `c6c543d17d6562d3e6fa972e0a288b11dd9fb9b796179a5868ba5a694e66abe4` |

原始包体回执 `android-production.json` SHA-256 为 `657a64c5415a9feb049aaca30b84212d3188b73b8bba7a2d2b489a82482599fe`。arm64 覆盖范围为生产编译、APK 载荷与静态检查。设备运行覆盖 x86_64。

## AND-01 安装、AND-02 首帧、AND-04 恢复

每个模式在同一只读 API 36 x86_64 AVD 配置下分别冷启动，使用同一 APK，显示为 1280×720。四次 `adb install -r -t` 均退出 **0** 并输出 `Success`。四次均观测到唯一 Ready，且 F0 `onClipStart`、F1 `onComboWindow` 各一次且有序，Home 后音频挂起和 Surface 释放均有回执。

按 §4.3.2 和 §4.3.4 执行 ForwardOnce 定向回归，检查 Ready、画面亮度、应用焦点、原 PID 和 Surface 恢复事件。Canvas 示例场景专用的桌面对照 ROI 和恢复后点击未执行。

| 模式 | 退出码 | 实际后端与适配器 | Ready（秒） | 首帧／恢复平均亮度 | PID | 判定 |
| --- | ---: | --- | ---: | --- | ---: | --- |
| swiftshader-vulkan | 1 | Vulkan / Goldfish GFXStream (SwiftShader Device (LLVM 10.0.0)) | 2.383 | 0.000／48.082（恢复超时，Splash Screen） | 2557 | 首帧全黑，`am start -W` 为 `Status: timeout`，同 PID 存活，无 `Resumed/frame_restored` |
| host-vulkan | 0 | Vulkan / Goldfish GFXStream (AMD Radeon RX 6800 XT) | 2.226 | 25.476／27.232 | 2492 | 可见首帧与同 PID 可见恢复通过 |
| swangle | 0 | Gl / Android Emulator OpenGL ES Translator (Google SwiftShader) | 3.266 | 24.562／26.329 | 2624 | 可见首帧与同 PID 可见恢复通过 |
| host-gles | 0 | Gl / Android Emulator OpenGL ES Translator (AMD Radeon RX 6800 XT) | 2.056 | 25.499／27.232 | 2559 | 可见首帧与同 PID 可见恢复通过 |

SwiftShader 运行日志记录 `backend=Vulkan driver=gfxstream` 且适配器名包含 `SwiftShader`。这些实测字段和 Android 目标满足冻结源码 `third_party/wgpu-hal/src/vulkan/adapter.rs:2395` 的全部条件，禁用时间线信号量，`device.rs:2529` 对应分支使用 `FencePool`。本次依据运行适配器和冻结源码判定分支。相较于 `task_47bfc1f7` 停在 `surface_acquire`，本次已经经过提交、呈现、GPU 等待和 Ready。

```powershell
foreach ($mode in 'swiftshader-vulkan','host-vulkan','swangle','host-gles') {
    python -B -u "$out/source/scripts/probe-android-first-frame.py" "$out/android-production.json" --avd-home "$shared/tmp/avd-cea5f856" --avd MEgine_SwANGLE_cea5f856 --port 5676 --display-size 1280x720 --rotation 0 --out "$out/device-$mode" --mode $mode
    $LASTEXITCODE
}
python -B -u "$out/summarize.py"
```

四模式原始日志、抓帧及回执位于 `device-<mode>/<mode>/`。每模式保留 `device-<mode>.exit`。汇总退出 **1**，`device-summary.json` SHA-256 为 `ec8f10e9e244a5264554a6f1690af1f3a796a501dee2b3ef217f5bea253f51d8`。

| 模式 | 原始 `receipt.json` SHA-256 |
| --- | --- |
| swiftshader-vulkan | `a72b0627ff209531f7ec62ae6922dcd646aea0ec059eb3b06c45ab00e79c7325` |
| host-vulkan | `30d403b738f340a7915005a461f12d5215cdc7a42477a601c826e80416b5ada1` |
| swangle | `ddc5599aa50b48cd44e4d77757201eb9792ff83037ae6697182e47eed406bdfb` |
| host-gles | `bb8e114cf882e05abbfc47d20b219a7954161b0ef10380bd036edfaacc935f11` |

## SwiftShader 补诊断与回交

在同一临时 AVD 以 `adb root` 补采线程栈。额外在首帧和恢复抓帧后各等待 2 秒再次抓取。诊断退出 **1**。PID 2576 全程一致，2.440 秒观察到 Ready，F0／F1 各一次且有序。此次回前台命令为 `Status: ok` 并收到 `Resumed/frame_restored=true`，首帧、恢复帧和两张延迟帧仍全黑，平均亮度均为 0.000，且应用持有焦点。

恢复阶段的一次 `debuggerd` 采样中，`android_main` 位于 `begin_render_pass → gfxstream_vk_CreateFramebuffer → qemu_pipe_read`。回交 `task_9cfe611e` 复核从 GPU 提交到可见合成的路径，以及恢复后渲染通道创建。原验收的恢复超时与诊断轮的恢复事件均保留。

```powershell
python -B "$out/prepare-diagnostics.py"
python -B -u "$out/probe-swiftshader-diagnostics.py" "$out/android-production.json" --avd-home "$shared/tmp/avd-cea5f856" --avd MEgine_SwANGLE_cea5f856 --port 5676 --display-size 1280x720 --rotation 0 --out "$out/swiftshader-diagnostics" --mode swiftshader-vulkan
$LASTEXITCODE
```

诊断原始文件位于 `swiftshader-diagnostics/swiftshader-vulkan/`。其中 `receipt.json` SHA-256 为 `894a08c941941754fbf8dcda955624c0f0ae6158cf4f281ed5bcfc20d8c19299`，`native-threads-after-resume.log` SHA-256 为 `9a6123062139150f6d934691cc30c79538c71189bec9424692908ba5df384b9f`。

`python -B -u "$out/compare-payloads.py"` 退出 **0**。与 `task_47bfc1f7` 包对比，27 个资产路径一致，24 个载荷字节相同，两个 Cook 场景由 `MSCENE48` 变为 `MSCENE49`，资产索引随之更新。四模式对照均使用本次冻结的同一包。

结论为 AND-01 通过，AND-02／AND-04 在宿主 Vulkan、SwANGLE、宿主 GLES 通过，SwiftShader Vulkan 失败。待修复后复验 SwiftShader 的可见首帧与同 PID 可见恢复。arm64 真机运行未执行。
