# task_e07fc2c2｜动画片段事件 Android 与 WebGPU 生产发布验收

验收依据为 [animation-clip-events.md §1.4](../designs/animation-clip-events.md#14-旧资产兼容与三端构建打包规则)。本分片供 `task_51e958a6` 汇总。本文路径以主工作区 `G:/work/github/MEgine/` 为根。下文 `$o` 为 `tmp/docs-artifacts/task_e07fc2c2/af5fca8`，`$freeze` 为 `tmp/shared-release-candidates/af5fca8`。命令从本单托管工作树执行。

## 验收基线

- 固定主线 `af5fca8423fb0a61023013ddc4941bc0e0907afa`，包含生产 Canvas 修复 `9fbb8dd`，祖先检查退出 0。验收工作树 `50046a815d0cfecf3aaf58ae3b2302964b3c32f7` 与候选的差异为子 QA 文档。冻结后的远端主线 `35a0493` 纳入 Canvas SpriteSwap 和 MSCENE54，见 `git diff af5fca8 35a0493 -- . ':!docs'`。本轮实测结果限定于冻结候选。
- 原动画事件夹具 `2b0d06ec2019987efa74691c69a4c0ee3c5efb68`，本轮与 `e289dba` 所用输入逐字节相同。两候选间变动涉及动画播放、CLI 打包、Player 和场景归档，因此补验发布和旧档。原桌面 `85f2bec` 和上一候选 WebGPU／Windows 回执路径及实测指纹见 `$o/retained-evidence.json`，SHA-256 `ee7be18510c175133444591f25846db674e0398f4b9a6381ce898826b1738e9d`。子单分片为 `docs/test-records/subtask_5a45ff01.md`、`docs/test-records/subtask_31e4fc9a.md`。
- 沿用 `task_51e958a6` 提交 `f1c3ffe` 对桌面交互和回放的验收，含九场景 13 个检查点、UE-AE-01～06、同一 Editor 进程两轮故障槽回滚与健康槽提交。原始证据位于该任务工作树 `tmp/docs-artifacts/task_51e958a6-85f2bec/{replay,ue,fault}/`。
- Windows CLI／Player 首次未命中冻结产物，执行 `cargo build --release --locked --offline --message-format=short -p me-cli -p me-player --bins`，使用受管共享 `target/` 增量缓存，退出 0，见 `$o/windows-build.log`。本单排队期间，另一作业以同源码、锁文件、配置更新了共享根候选。首份清单留在 `$o/initial-candidate.json`。完成逐项核验后保存隔离副本 `$freeze/animation-events-tools/candidate.json`，SHA-256 `cf2352899b5022a54a2a8f05821fef76515876711b3e9ba9815f842b80e3428f`。后续针对指纹变动的复跑复用该副本。

| 指纹对象 | SHA-256 |
| --- | --- |
| `Cargo.lock` | `409ae2d985ef132794c1cb53524617f948264a4442a92bbdd0194a8f9cff64fe` |
| `animation-events-tools/me-cli.exe` | `7cf6e43d4ecbaf2a52c186eff4c924230e3a983fb06865578708b97656c8cd86` |
| `animation-events-tools/me-player.exe` | `7d3b68d4e39b96acaf6907e9132c54a9438743b1a0d969249a10bac99f196fd3` |
| `animation-events-android/animation-clip-events-debug.apk` | `f44967dff00d24f0ecf2ee966c7428d5ad63f34fcc4188f7736237a72dd1b304` |
| `animation-events-android/android-production.json` | `4cdbc9c2e62974b3c90ddc78039d069c811621c5ef934bc600800b2e1d63620d` |

Android 工具链为 JBR 21.0.11、Gradle 8.10.2、NDK r27c、build-tools 35.0.0。WebGPU 的 `wasm-bindgen 0.2.130` 与锁文件匹配，CLI SHA-256 `7260ba9be5cc80e09d72a61160bc52849327c3fb54b64b5ecddf4cf9fb522b38`。工具记录见 `$o/wasm-bindgen.json`、`gradle-version.txt`、`emulator-version.txt`、`adb-devices.txt`。

## Android 生产 Release

- `crew-build -- python -B -u "$o/android/verify-android.py" "$o/android" "$freeze/me-cli.exe" forward` 驱动 `me-cli build <project> --target android-apk --release --abi arm64-v8a,x86_64 --out <output>`。构建退出 0，归档索引 26 项逐项验证字节数和 BLAKE3，闭包涵盖直接片段、控制器可达片段、Sprite 与侧车，以及两份场景归档。设备用副本沿用前序设备方案，单独将 `ForwardOnce.anim2d.ron` 的 `onComboWindow` 从 T15 调到 T1，变更前后指纹见 `$o/android/android-production.json`。
- `apksigner verify --verbose --print-certs <apk>`、`apksigner verify --verbose --min-sdk-version 23 --print-certs <apk>` 和 `zipalign -c -P 16 -v 4 <apk>` 均退出 0。第二条验签命令实际验证 v1／v2 均为 true。两个 ABI 的 ELF 架构及全部 `PT_LOAD` 的 16 KiB 对齐、ZIP 16 KiB 对齐、`debuggable=false` 和 `lintVitalRelease` 均已核验。Android Debug QA 证书 SHA-256 为 `fcc1268369f7c25c030d37943d7256775f8c4cbe22eb1a70a97ce6ae7e6f4c85`。原始构建、签名、对齐和索引在 `$o/android/`。
- 四模式使用上表同一冻结 APK，通过无窗口 API 36 AVD `MEgine_AnimQA_79a0539` 执行。命令为 `python -B -u scripts/probe-android-first-frame.py "$o/android/android-production.json" --avd-home G:/work/github/MEgine/tmp/an79-avd --avd MEgine_AnimQA_79a0539 --port 5650 --display-size 720x1280 --rotation 1 --out "$o/device" --mode swiftshader-vulkan --mode host-vulkan --mode swangle --mode host-gles`，退出 0。设备实际 ABI 为 `x86_64`。 `arm64-v8a` 覆盖 Release 构建、打包、签名及静态校验，设备执行未覆盖。

| 模式 | 实际后端 | 恢复前后 PID | 离屏首帧及恢复帧 | 恢复后全量原始日志 |
| --- | --- | ---: | --- | --- |
| SwiftShader Vulkan | Vulkan | 2314 | 通过 | F0 → F1，各 1 次 |
| 宿主 Vulkan | Vulkan | 2459 | 通过 | F0 → F1，各 1 次 |
| SwANGLE | GLES | 2309 | 通过 | F0 → F1，各 1 次 |
| 宿主 GLES | GLES | 2347 | 通过 | F0 → F1，各 1 次 |

各模式的 `receipt.json`、`initial.png`、`restored.png`、`resumed.log` 位于 `$o/device/<模式>/`。F0 为 `onClipStart`，F1 为 `onComboWindow`。 `$o/audit-device.py` 按 PID 二次复核原始帧与日志，退出 0。 `$o/device-audit.json` SHA-256 `acd807ac09f6cde89cd8160c5f246c437ba7ae2ca8ac8b16338a0cf338dc91c7`。前置 `7631f23` 的 Android Canvas 判色结果及首轮 Launcher 误采保留在前置任务证据中。

## 发布门禁与旧档

Windows 生产打包预检 13/13，退出 0。原始命令 `crew-build -- python -B scripts/verify-windows-animation-preflight.py --cli "$freeze/me-cli.exe" --out "$o/windows-preflight"`。实测 CLI SHA-256 与隔离副本一致。 `$o/windows-preflight/windows-repro.json` SHA-256 `70be29fe4c317c4c223d61d1fc3f3a58068c3311cceb8751785ea0d8920dd00e`。独立启动首轮在构建前因共享产物指纹变化退出 1，原始失败在 `$o/windows/independent-windows-first-failed.json`。复跑入口为 `pwsh -NoProfile -File "$o/run-suite-recheck.ps1" -Suite windows`。

Windows 独立启动复跑退出 0。隔离候选执行 `me-cli build <project> --target windows --out <package>`，从包目录执行 `me-player --project <package> --frames 1 --width 320 --height 180 --headless-capture <frame>`，两个命令均退出 0。包内 Player SHA-256 与冻结副本一致，两份场景归档完整，产出首帧并记录一次 F0 派发。 `$o/windows/independent-windows.json` SHA-256 `f9a5b0ec27e729f69ede7da915ed53c7a5763a44392acdb6a34b4c6dcf556653`，原始命令及指纹记录在该回执。

WebGPU 首轮在构建排队前采集了原共享 CLI 指纹，实际导出期间共享路径已指向同源的新二进制。保留 `$o/webgpu/forward/` 证据。Edge 无头运行进入 `Ready/running`，后端 `BrowserWebGpu`，启动场景为 `ForwardOnce.mscene.bin`。在 F0、F15、F30、F60 读到累计派发 1、3、4、5，F61 保持 5，跳过 0，且实际槽位写入符合夹具断言。首轮 manifest SHA-256 `66a555809b85a9db8fc65aab070d726a6992d757ea75cbaa7b1043d4488c7f08`。绑定隔离候选的复跑入口为 `pwsh -NoProfile -File "$o/run-suite-recheck.ps1" -Suite webgpu`。

隔离候选 WebGPU 正例通过。实际导出命令为 `crew-build -- <隔离 CLI> build <project> --target web-wasm --release --out <site>`，退出 0，导出清单逐项核对 28 个文件的字节数和 BLAKE3。 `$o/webgpu-r2/forward/mengine-web-manifest.json` 与首轮指纹相同，`pkg/me_web_player_bg.wasm` 为 18,291,491 字节，BLAKE3 `71034d1015c55accc13c66dc24fdf047da5e7d1c6f8f7ea3b88b111b9348f25f`。浏览器启动回执 `$o/webgpu-r2/forward/launch.json` SHA-256 `3c22bd0ab818d4413ef4942eab21a510c40a76b9cb87cf9d10baa81ebbf659ef`，逐步派发、事务计数及状态在同目录的 `F*.json`，浏览器原始日志为 `browser.log`。

正例通过后，余下用例改为一个受管父票据执行完整矩阵，复用同一隔离 CLI 及共享 WASM 增量缓存。取消仍排队的本单逐项票据，保留正例和切换说明 `$o/webgpu-r2-batch-transition.txt`。首个父票据捕获了文档提交前的工作树 HEAD，开跑时因 HEAD 断言退出 1，见 `$o/webgpu-batch/receipt.json`。最终入口 `pwsh -NoProfile -File "$o/run-suite-webgpu-final.ps1"` 在拿到父票据后重新校验工作树与冻结源码的非文档差异及产物指纹，再以内层当前 HEAD 执行原验证脚本。

WebGPU 最终批次 10/10，验证脚本和受管父票据均退出 0。回执 `$o/webgpu-final/receipt.json` SHA-256 `29095bae3394c2226c4b2f5bfba87f0174953bd747407e746411eeb942fdb253`，工作树 HEAD 为纯文档提交 `f1b36b813cd09f2127fa4daecdb60431dc98ec9a`，隔离 CLI 指纹与冻结表一致。正例输出和首轮的 manifest 指纹一致。Edge `158.0.4370.45` 从发布包启动，退出 0。至 F60 累计派发 5 次、槽位提交 5 次、跳过和回滚均为 0，F61 未增加派发。逐命令参数、实际退出码、发布目录断言和浏览器数据在回执内。

Android 缺件与容错矩阵入口为 `pwsh -NoProfile -File "$o/run-suite-recheck.ps1" -Suite android -AndroidCases variants`。旧档入口为 `pwsh -NoProfile -File "$o/run-suite-recheck.ps1" -Suite legacy`，分别执行 `cargo test --manifest-path Cargo.toml --locked --offline -q -p <包名> --lib --message-format=short <过滤器>`。

Android 矩阵原始探针退出 1，`$o/android/android-variants.json` SHA-256 `e68322e966cf0797f896068034568f92b499a8e70a6a57d4bb28abcef0ab30bc`。唯一失败断言为 `missing-source-sprite: missing animation diagnostic`。其 `missing-source-sprite.log` 明确记录 `AssetCookFailed`、缺失的 `EventStrip.png` 及其 GUID，CLI 退出 3，发布目录未创建，符合 §1.4。探针要求该日志包含 `Animation`，触发了误判。保留原退出码与日志，通过 `python -B "$o/audit-android-variants.py"` 按各用例实际缺失或损坏对象及原因复核，退出 0，9/9。 `$o/android-variants-audit.json` SHA-256 `06c5728963b69b28dc9bb902a3c5ec4e379d659f67a2cd8b57c206bbf969a086`。三项容错包均通过启动场景及双 ABI 原生库指纹校验。

| Android 与 WebGPU 用例 | Android CLI | WebGPU CLI | 发布目录 |
| --- | ---: | ---: | --- |
| 正例 | 0 | 0 | 均有 |
| 缺直接 Clip、Controller、Controller 状态 Clip、源 Sprite | 各 3 | 各 3 | 均无 |
| Clip 坏头、Clip 坏 RON | 各 3 | 各 3 | 均无 |
| 非法单事件、未绑定槽、无脚本目标 | 各 0 | 各 0 | 均有 |

V1 动画旧档测试通过，退出 0，1 passed、0 failed。冻结 V1 片段保留轨道，解码后的事件及诊断为空，规范序列化与旧版写入格式逐字节一致。

MSCENE24 回归通过，退出 0，1 passed、0 failed。冻结旧场景通过当前读取器加载，相机跟随及粒子翻页字段与夹具一致。MSCENE49 回归通过，退出 0，1 passed、0 failed，矩形 Grid、Tilemap、Trail Renderer 与 Sorting Group 均保留。旧档总入口退出 0。 `$o/legacy-controls.json` 含三条完整命令、日志路径和指纹，SHA-256 `8f72ff4dbb044e2debf6b4a57da09faa3c8311b1684f2f04a3a44cd397d68498`。

## 交接结论

`af5fca8` 动画事件发布验证通过。Android 同一 APK 四模式、WebGPU 生产包及浏览器、Windows 打包与独立启动、三项旧档回归均有本轮回执。已复用桌面验收和原夹具，Android 设备副本的 T1 调整详见上文。Android 运行覆盖为 API 36 `x86_64` AVD，`arm64-v8a` 为包体静态覆盖。将本分片和上述原始证据交 `task_51e958a6` 汇总。

核对的正式入口为 `docs/designs/animation-clip-events.md`、`scripts/verify-webgpu-animation-events.py`、`scripts/verify-windows-animation-preflight.py`、`scripts/probe-android-first-frame.py` 与 `assets/animation-clip-events/`。本单 Git 提交仅包含 `docs/test-records/task_e07fc2c2.md`。原始日志、截图、探针和临时打包产物保留在上述证据目录。
