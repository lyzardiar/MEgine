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
