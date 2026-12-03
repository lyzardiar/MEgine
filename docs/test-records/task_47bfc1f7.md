# task_47bfc1f7 · Android Vulkan 生产双 ABI 复验

## 候选与输入

- 当前本地主干 `d83427a404f3c5793690cfb65ce265bafaf575e9` 不包含修复 `1f0ac644e33b661a53faf5de3fcc9ed78d625ac9`（`git merge-base --is-ancestor 1f0ac64 HEAD` 退出 1）。为避免改变业务源码，以 `git archive --format=tar` 导出指定修复提交到独立源码目录；该候选不是当前主干集成包。
- 根目录 `G:/work/github/MEgine/tmp/docs-artifacts/task_47bfc1f7/`；候选清单 `candidate.json` SHA-256 `77de4f09129e0b700a2bc550784b947dd2bf7cd297f97d21cad396dc6bfeda44`；源码归档 `source.tar` SHA-256 `bd170929bd4753b816c9cb9459511a31038e2225e62f6daa641e4e1b3287e57f`。
- 复用冻结 CLI `G:/work/github/MEgine/tmp/shared-release-candidates/c2aff3a/me-cli.exe`，SHA-256 `e72540f288b533338217d1410181760a9026f2385ac104d218630497ad3c8462`；复制原 ForwardOnce 夹具至 `fixture/`，T1 文件 SHA-256 `bb503850da4f26a3fbbc4059c308f2de45e2da3a9f7213c23bd84721424d3500`。工具链与环境继承 `G:/work/github/MEgine/tmp/docs-artifacts/task_51e958a6-c2aff3a/android/android-production.json`，将 `ME_ENGINE_ROOT` 设为本单 `source/`，`MENGINE_BUILD_ID` 设为修复提交，Gradle 指向原生产 Gradle 8.10.2 可执行文件。

## 构建和验收

- 生产命令：`crew-build -- G:/work/github/MEgine/tmp/shared-release-candidates/c2aff3a/me-cli.exe build G:/work/github/MEgine/tmp/docs-artifacts/task_47bfc1f7/fixture --target android-apk --release --abi arm64-v8a,x86_64 --out G:/work/github/MEgine/tmp/docs-artifacts/task_47bfc1f7/apk`。原始日志 `build.log`。
- 修复候选 APK 未生成；签名、zipalign、双 ABI ELF 和运行态验收均未执行。不得以旧包结果替代。需在构建完成后生成含新 APK 指纹的 `android-production.json`，执行 `python -B -u scripts/probe-android-first-frame.py <production> --avd-home G:/work/github/MEgine/tmp/avd-cea5f856 --avd MEgine_SwANGLE_cea5f856 --port 5662 --display-size 1280x720 --rotation 0 --out <output> --mode <mode>`，模式依次为 `host-vulkan`、`swiftshader-vulkan`、`swangle`、`host-gles`，并检查 §2.1–2.4、§4.3 的签名、对齐和载荷。
- 旧 `c2aff3a` 包的宿主 Vulkan ranchu 首次 `frame_submit` 后 SIGSEGV、SwANGLE 通过、宿主 GLES 首轮恢复被 ANR 遮挡而复跑通过；旧 `79a0539` 的 SwiftShader Vulkan 停于 `surface_acquire`。这些均不是本候选实测。历史证据索引 `G:/work/github/MEgine/tmp/docs-artifacts/task_05ec0ba6/retained-evidence.json` 的 SHA-256 已重核为 `eafc704f5c33e699f0c97b1bce13e4fc70ec0cb2cf50657d0d8a624f370914e2`。
- ARM64 设备运行、触摸、旋转与故障注入不在本次已有实测覆盖中。

- 本轮受管构建排队超过十分钟仍未获得锁，主动中断后会话退出码 1；日志只有队列等待信息，未进入构建，未产生 APK 或设备回执。此为本次执行结果，非编译报错。复现前必须重新排队，不可绕过受管队列。
- 重设生产环境后重跑示例（PowerShell）：

```powershell
$out = 'G:/work/github/MEgine/tmp/docs-artifacts/task_47bfc1f7'
$old = Get-Content 'G:/work/github/MEgine/tmp/docs-artifacts/task_51e958a6-c2aff3a/android/android-production.json' -Raw | ConvertFrom-Json
foreach ($p in $old.environment.PSObject.Properties) { [Environment]::SetEnvironmentVariable($p.Name, [string]$p.Value, 'Process') }
$env:ME_ENGINE_ROOT = "$out/source"
$env:MENGINE_BUILD_ID = '1f0ac644e33b661a53faf5de3fcc9ed78d625ac9'
$env:ME_GRADLE_BIN = 'G:/work/github/MEgine/tmp/docs-artifacts/testing-batches/animation-clip-events/task_51e958a6/release-79a0539/android-closeout/toolchain/gradle-8.10.2/bin/gradle.bat'
crew-build -- G:/work/github/MEgine/tmp/shared-release-candidates/c2aff3a/me-cli.exe build "$out/fixture" --target android-apk --release --abi arm64-v8a,x86_64 --out "$out/apk" *> "$out/build.log"
$LASTEXITCODE
```

## 返工复验：生产包与四后端结果（2026-12-03）

本节更新并取代上文“未生成 APK”的状态。最新本地 `rewrite/v2` 为 `7b7f0ef1281ba109d49bcc7d8429517a28b5d6ab`，不含 `1f0ac64`；本次隔离源码候选仍固定为 `1f0ac644e33b661a53faf5de3fcc9ed78d625ac9`，不是最新主干集成包。`git diff --quiet c2aff3a 1f0ac64 -- crates/me-cli` 退出 0；复用已冻结 c2aff3a CLI，未重编 Windows Release。候选及工具链、夹具指纹见上文。受管命令按上文重跑，最终退出 **0**，原始日志 `G:/work/github/MEgine/tmp/docs-artifacts/task_47bfc1f7/build-retry.log`，退出码 `build-retry.exit`。

- APK：`G:/work/github/MEgine/tmp/docs-artifacts/task_47bfc1f7/apk/animation-clip-events-debug.apk`，SHA-256 `c20b9a7bc61a9e73b6caf64bed008401c9d8bc75724827806957f1ea46629fec`；生产回执 `android-production.json` SHA-256 `3ceb88508f4f47e08df7f790fed8c90ff9ed23d9c0eb077814866d0620e99b50`。
- `python -B <证据根>/audit.py` 退出 0：Release、非 debuggable、双 ABI、V1/V2 签名、`zipalign -c -P 16 -v 4`、26 个资产索引长度和 BLAKE3、指定资产未压缩均通过；验签与对齐输出分别为 `apksigner.log` 和 `zipalign.log`。arm64 ELF machine 183，SHA-256 `bc387cb3b16c1c2d1b4d40bfe8b919e2ea3fe02ef4c690bbd86b0aa1e2b06d75`；x86_64 ELF machine 62，SHA-256 `eec8515930cc93eced37c1187486de3df3afdfc4fa6e008b6308c6feb3d4ca6e`；两者各 4 个 PT_LOAD 均为 16384 对齐。
- 同一 APK、API 36 x86_64、1280×720 无窗口模拟器，使用上文 probe 命令依次执行以下模式；每个 `device-<mode>.exit` 记录实际退出码，原始日志、帧与 `receipt.json` 位于 `device-<mode>/<mode>/`。

| 模式 | 退出码 | 实测 |
| --- | --- | --- |
| host-vulkan | 0 | Vulkan / Goldfish GFXStream (AMD Radeon RX 6800 XT)，可见首帧／恢复帧亮度 21.808／27.232；F0 `onClipStart`、F1 `onComboWindow` 各一次且有序；PID 2525 不变，`surface_dropped` 与 `frame_restored` 均为 true。初始化日志同时确认 Vulkan 和适配器。回执 SHA-256 `8d152ef0cb7afab04429e188ea73ef16b797aa0555531f14faeb52f9120e5686`。 |
| swiftshader-vulkan | 1 | ranchu 停在 `surface_acquire`，首帧全黑、亮度 0，仅 F0，未 Ready、无恢复；PID 2448 冷启动和后台采样存活，恢复采样无 PID。回执 SHA-256 `eb84c10b6d61c621e5ff4fdf3faa6739e0c27f25a8a89b0b3cbaffc130ffb1dd`。 |
| swangle | 0 | Gl / Google SwiftShader，可见首帧／恢复帧亮度 24.630／26.329，F0/F1 各一次，PID 2397 不变。回执 SHA-256 `2065b0ae740057873ea23be03616c02934bc6b3e19212d27bbc0fdc968581cd6`。 |
| host-gles | 0 | Gl / AMD Radeon RX 6800 XT，可见首帧／恢复帧亮度 25.521／27.232，F0/F1 各一次，PID 2493 不变。回执 SHA-256 `80ab59d9e385832689ab22538d9c50598aabdaaa0230952afd1aaca68164aabc`。 |

三项通过模式的 cold/resumed 日志按 `fatal signal`、`fatal exception`、`ANR in com.mengine`、`tombstone` 文本检索均无命中。旧 c2aff3a ranchu 崩溃、旧 SwiftShader 停滞与旧宿主 GLES 首轮 ANR 保留在上文索引；本轮通过不抹除历史失败。SwiftShader Vulkan 在修复包上仍失败，请程序根据上述回执继续定位；仅有 x86_64 模拟器运行，arm64 为包内静态检查，触摸、旋转及故障注入未覆盖。
