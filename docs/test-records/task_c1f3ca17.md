# task_c1f3ca17 · Android Player 生产双 ABI 候选验收

**包体通过，整体验收失败。** AND-01 四模式均通过，AND-02 四模式均失败，AND-04 宿主 Vulkan 与宿主 GLES 通过，SwiftShader Vulkan 与 SwANGLE 失败。四模式均确认 F0 `onClipStart`、F1 `onComboWindow` 各一次且有序，进程号全程一致。

## 固定候选和复现

- 开始时主干 `origin/rewrite/v2` 为 `c01140215d19cd64ad4060956d85bb48b15e6cf6`，包含 `8008c3a` 和 `8b090aa`。Git tree 为 `76515769581fa4b5a554871d987820a2d3dab1d4`，Cargo.lock SHA-256 为 `c71a8f58819b61df03a353ab898a53b3e68bd6253bb62f9e27e40866d8d34fb1`。已有冻结包的源码和锁文件指纹不匹配，复用共享 Cargo 缓存增量构建。完成时主干已到 `cfdc9ec`，期间合入共享渲染变更。以下结果对应固定候选 `c011402`。
- 共享候选根目录是主工作区的 `tmp/shared-release-candidates/c011402/`。冻结清单 `candidate.json` SHA-256 为 `07bfe5f80ec117193e84a54ce72a6ce28ab07969b973acb6a2d0d3f41d8a3103`。唯一 APK 为 `apk/android-player-qa-debug.apk`，84,701,362 字节，SHA-256 为 `8e5c424c63f9069d496a2287c2f6689764b1bd91c46299bbda9c6a6e9d235578`。包名 `com.mengine.verify.canvas2d`，Release 配置、`debuggable=false`。包清单构建 ID 为 `android-apk-release-439d79c9feb03684`，设备 Ready 构建 ID 为上述完整源码 SHA。
- 原始证据位于主工作区 `tmp/docs-artifacts/task_c1f3ca17/`。业务源码和验收规格均从候选读取，提交文件只有本回执。临时 `fixture/` 使用原 Canvas 样例，加入 `task_b32b04ef` 的 ForwardOnce 事件实体和原脚本、动画、素材。历史场景源文件 SHA-256 为 `8b24eb33202fbbe006b21c7feb11bed75c62b94750ea7b309092549ce3ce7b11`。Android 固定启动该组合场景。它采用 Canvas 正交相机，沿用 ForwardOnce 的事件轨道，动画条在画面右上方。桌面组合夹具的第 90 帧在棋盘、重叠区、按钮和计数文本四处与原 Canvas 基准逐通道一致。ForwardOnce 原场景的 Pixel Perfect 相机路径以 `task_9cfe611e` 的单 ABI 回执为准。
- 构建使用 NDK r27c、Gradle 8.10.2 和共享 `target/`。实际工具链、参数、夹具文件 SHA-256 分别见 `build-inputs.json`、`fixture-inputs.json`。首次打包因临时场景缺少 sidecar 退出 3，保留 `build-attempt-1.log` 和 `build-attempt-1.exit`。添加独立 GUID 的 `AndroidQa.mscene.ron.meta` 后，打包重试退出 0。

以下命令在候选工作树运行。构建命令记录在 `freeze.ps1`，现有候选直接用设备复现命令。

```powershell
$shared = 'G:/work/github/MEgine'
$out = "$shared/tmp/docs-artifacts/task_c1f3ca17"
$freeze = "$shared/tmp/shared-release-candidates/c011402"
cargo build --locked --release -p me-cli -p me-player --message-format=short
# Release 打包前由 freeze.ps1 继承共享 Cargo 缓存，并设置 build-inputs.json 中的 SDK 等环境。
crew-build -- "$freeze/me-cli.exe" build "$out/fixture" --target android-apk --release --abi arm64-v8a,x86_64 --package-id com.mengine.verify.canvas2d --out "$freeze/apk"
& "$freeze/me-player.exe" --project . --scene assets/canvas-2d-mvp/scenes/Main.mscene.ron --width 1280 --height 720 --frames 0 --headless-capture "$out/ref_initial.png"
python -B -u "$out/audit.py"
& "$out/run-device.ps1" -Run device-rerun
python -B -u "$out/summarize.py" device-rerun
```

Windows 工具构建、桌面参照、包体审计和二次载荷审计均退出 0。桌面参照 SHA-256 为 `c65eb2a0ad28f2913474cb4decb6e428fd9c84a94c7d63ad0a89c5734724e59b`。设备脚本对每个模式执行下述命令，原始 argv 和逐命令退出码均在该模式的 `receipt.json`。

```powershell
python -B -u "$out/probe-production.py" "$out/android-production.json" --avd-home "$shared/tmp/avd-cea5f856" --avd MEgine_SwANGLE_cea5f856 --port 5676 --display-size 1280x720 --rotation 0 --reference "$out/ref_initial.png" --out "$out/device-rerun" --mode swiftshader-vulkan
```

## AND-01 · 签名、双 ABI、对齐和安装

`apksigner verify --verbose --min-sdk-version 23` 和 `zipalign -c -P 16 -v 4` 各退出 0。V1／V2 均为 true。30 条资产索引通过长度与 BLAKE3 校验，原生库与包清单的长度、BLAKE3 一致。实际包内 AndroidManifest.xml 经 `aapt dump xmltree` 验证，`extractNativeLibs=false`，`debuggable` 采用 false 默认值。两份 ELF 各 4 个 `PT_LOAD`，全部为 `0x4000`。包内原生库以 ZIP Store 存储。

| ABI | ELF machine | ZIP 数据偏移 | ELF SHA-256 |
| --- | ---: | ---: | --- |
| arm64-v8a | 183 | 16384 | `be6814b181b260fd729ef5435574967722703c3702c63c256a1f64ab19b526c3` |
| x86_64 | 62 | 41451520 | `175f2d442c6db40bce8cb98947f3c42918005467cc04af5f2d3fc30e113dec53` |

API 36 x86_64、1280×720 无窗口 AVD 四次 `adb install -r -t` 均退出 0 并输出 `Success`。arm64-v8a 本轮覆盖生产构建、包内载荷、ELF 和 ZIP 静态核验。设备运行覆盖 x86_64。

## AND-02／04 · 画面和恢复

根据 `docs/designs/android-player-build.md` §4.2、§4.3.2、§4.3.4，统一用 `adb exec-out screencap -p` 抓取设备 PNG。棋盘 ROI 为 `[395,190,510,286)`，重叠 ROI 为 `[617,359,634,376)`，按钮 ROI 为 `[533,643,748,689)`，坐标以 PNG 左上角为原点。首次与恢复后点击均为 `(640,666)`。点击前后用 `(625,367)` 的青蓝、琥珀颜色及 ROI 变化量确认，恢复帧与首次点击帧做全屏比较。

| 模式 | 实际后端／适配器 | Ready（秒）／PID | ROI 最大单通道 MAE 棋盘／重叠／按钮 | AND-02 | AND-04 | 探针退出 |
| --- | --- | --- | --- | --- | --- | ---: |
| SwiftShader Vulkan | Vulkan / Goldfish GFXStream (SwiftShader Device (LLVM 10.0.0)) | 1.585／2535 | 43.506／174.000／191.853 | 失败，纯清屏色 | 失败，恢复后仍无场景像素 | 1 |
| 宿主 Vulkan | Vulkan / Goldfish GFXStream (AMD Radeon RX 6800 XT) | 2.511／2503 | 0／0／11.555 | 失败，按钮 ROI 超过 4.0 | 通过 | 1 |
| SwANGLE | Gl / Android Emulator OpenGL ES Translator (Google SwiftShader) | 3.432／2451 | 2.261／2.000／14.230 | 失败，按钮 ROI 超过 4.0 | 失败，恢复保存了点击状态，琥珀像素超差 | 1 |
| 宿主 GLES | Gl / Android Emulator OpenGL ES Translator (AMD Radeon RX 6800 XT) | 1.466／2621 | 0／0／11.555 | 失败，按钮 ROI 超过 4.0 | 通过 | 1 |

- 四种模式各有一个 Ready，焦点与目标尺寸正确，缺图洋红像素为 0，收到 `Suspended` 与 `Resumed/frame_restored=true`。同 PID 贯穿启动、后台、恢复及二次点击。日志计数依次为 `1 → 1 → 2`。SwiftShader Vulkan 的四张应用前台帧都是 `RGB(20,26,38)`，PNG SHA-256 完全相同，点击区域和文本变化均为 0。
- 宿主 Vulkan／GLES 的颜色序列均为 `(6,182,212) → (245,158,11) → (245,158,11) → (6,182,212)`。两次点击的重叠 ROI 平均绝对差均为 154.473，恢复全屏平均绝对差为 0.0331，均达标。按钮初始差异范围集中于文字矩形，见 `button-delta.log`。
- SwANGLE 可见，恢复全屏平均绝对差为 0.0395，两次点击的重叠 ROI 平均绝对差均为 158.585。初始和二次点击后均为 `(8,182,214)`，首次点击及恢复后为 `(255,158,8)`。琥珀色红通道比规格 `245 ± 4` 高 10，判 AND-04 失败。

原始设备证据为 `device/<mode>/` 下的 `receipt.json`、`cold.log`、`resumed.log`、`initial.png`、`tapped.png`、`restored.png`、`second-tap.png`。汇总退出 1，`device-summary.json` SHA-256 为 `47d3ea8d8359f5556315720c92b27486c4ed7af407985720affb81ab6294edce`。

| 模式 | receipt.json SHA-256 |
| --- | --- |
| SwiftShader Vulkan | `7aac2ce382e23e25d9151ace67134a51c80cea8114a613f4af42f94776133981` |
| 宿主 Vulkan | `df68bc30079f2cdf3bff3c5d17201150397408056603d325d03f9e2071ad3063` |
| SwANGLE | `7fcb9cbd34391a4120c8bc1ed9eee312d45b05ea3f90cbbf1402c8bce670ae47` |
| 宿主 GLES | `7346b2c908a309197ce107636e5e0647baa27255875e371873a71859256a0328` |

回交程序处理两类画面门禁。最高优先级为 SwiftShader Vulkan 组合 Canvas 场景全帧清屏色。历史 `0374bb7` 的全黑首帧与恢复超时保存在 `tmp/docs-artifacts/task_b32b04ef/device-swiftshader-vulkan/`，上游初轮 ANR 和首次可见结果见 `docs/test-records/task_9cfe611e.md`。本次 SwiftShader 已能按时恢复，组合 Canvas 仍没有场景像素。其次复查三种可见模式的按钮文字对照及 SwANGLE 的恢复色值。修复后针对失败项复跑同一门禁。
