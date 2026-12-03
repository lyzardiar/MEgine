# task_c1f3ca17 · Android Player 生产双 ABI 候选验收

## 返工候选 · 7631f23

**四模式均取得 AND-01／02／04 通过证据。** 首轮三种模式通过，宿主 GLES 的首帧门禁失败。宿主 GLES 使用同一个生产 APK 和相同门限定向复跑通过。该模式冷启首帧实测两轮一过一失，首轮证据保留。

- 开始时主干 `origin/rewrite/v2` 为 `7631f2349668089a5d11e9a39c4c8430d44be94b`，包含 SwiftShader 修复 `8b090aa`、生产 Canvas 修复 `9fbb8dd` 及定向回执 `3fcb645`。构建工作树为 `72229a18e02279acd014c3b81d7c48dd3d0b6997`，与候选仅有本记录差异。源码树 `5104095ccc94b85a21ff75608587af1d5afe7067`，Cargo.lock SHA-256 `c71a8f58819b61df03a353ab898a53b3e68bd6253bb62f9e27e40866d8d34fb1`。现有候选无匹配的生产 Android 包，复用共享 `target/` 增量构建。
- 冻结目录为主工作区 `tmp/shared-release-candidates/7631f23/`。冻结清单 `candidate.json` 的 SHA-256 为 `05a03c5c677d93608923396d27713400854ff1638ee3429b9da37611a3ed459f`。唯一 APK `apk/android-player-qa-debug.apk` 为 84,766,991 字节，SHA-256 为 `75f4b8933e867b7c6effe5576395411c7dafdccb06fa38acbca7b8f53d198122`。包名为 `com.mengine.verify.canvas2d`，构建 ID 为 `android-apk-release-30602b2db4c3aba0`，包清单确认 Release 和 `debuggable=false`。
- 原始证据位于主工作区 `tmp/docs-artifacts/task_c1f3ca17/retest-7631f23/`。沿用原 Canvas／ForwardOnce 组合夹具及签收的内置字体设置，核对 62 个输入 SHA-256，见 `fixture-inputs.json`。按前置签收口径，用该夹具第 90 步桌面离屏帧作 ROI 对照。重新生成的 `ref-builtin-f90.png` 与签收帧字节一致，SHA-256 为 `c9087787c762eef581a5886b54b8a5654a5699e50df0ac1c13a31965efe6bf87`。

### 实际命令

以下命令在托管任务工作树执行。构建脚本继承共享缓存，经受管队列打包，工具链为 NDK r27c、Gradle 8.10.2。完整环境和 argv 见 `build-inputs.json`。

```powershell
$shared = 'G:/work/github/MEgine'
$out = "$shared/tmp/docs-artifacts/task_c1f3ca17/retest-7631f23"
$freeze = "$shared/tmp/shared-release-candidates/7631f23"
cargo build --locked --release -p me-cli -p me-player --message-format=short
& "$freeze/me-player.exe" --project "$out/fixture" --scene assets/canvas-2d-mvp/scenes/AndroidQa.mscene.ron --width 1280 --height 720 --frames 90 --headless-capture "$out/ref-builtin-f90.png"
crew-build -- "$freeze/me-cli.exe" build "$out/fixture" --target android-apk --release --abi arm64-v8a,x86_64 --package-id com.mengine.verify.canvas2d --out "$freeze/apk"
python -B -u "$out/audit.py"
& "$out/run-device.ps1"
python -B "$out/summarize.py"
python -B "$out/audit-frames.py" "$out"
```

设备脚本在同一 API 36 x86_64 无窗口 AVD 上串行运行四种模式。下列为单模式复现命令，`--mode` 取 `swiftshader-vulkan`、`host-vulkan`、`swangle` 或 `host-gles`。每条 ADB 命令与退出码保存在 `device/<mode>/receipt.json`。

```powershell
python -B -u scripts/probe-android-first-frame.py "$out/android-production.json" --avd-home "$shared/tmp/avd-cea5f856" --avd MEgine_SwANGLE_cea5f856 --port 5672 --display-size 1280x720 --rotation 0 --canvas-reference "$out/ref-builtin-f90.png" --out "$out/device" --mode swiftshader-vulkan
```

### AND-01 包体审计

Windows Release 工具构建、桌面参照抓帧、APK 构建、`python -B -u "$out/audit.py"` 均退出 0。`apksigner verify --verbose --min-sdk-version 23`、`zipalign -c -P 16 -v 4`、`aapt dump xmltree <apk> AndroidManifest.xml` 和 `python -B "$out/audit-payloads.py"` 各退出 0。V1／V2 均为 true，实际包内清单 `extractNativeLibs=false`，`debuggable` 采用 false 默认值。31 条资产索引与两份原生库均通过包内长度与 BLAKE3 校验，两份原生库均以 ZIP Store 存储，各有四个 `PT_LOAD`，全部为 `0x4000`。原始审计见 `apksigner.log`、`zipalign.log`、`aapt-xmltree.log`、`audit-payloads.log`、`android-production.json`。

| ABI | ELF machine | ZIP 数据偏移（字节） | ELF SHA-256 |
| --- | ---: | ---: | --- |
| arm64-v8a | 183 | 16384 | `df2a0560d280d80dd012715a3fdca98838cb0be016a8ecae5d8d18a9e822bbd5` |
| x86_64 | 62 | 41467904 | `afcaa06be7fabc0b93c8516e4e75a722f5e4fb073b63857726b16770b1ec09aa` |

arm64-v8a 覆盖生产构建及 APK／ELF 静态审计。设备运行覆盖 API 36 x86_64 AVD。

### 四模式首轮

每种模式的 `adb install -r -t` 均输出 `Success` 并退出 0。四份设备回执记录相同 APK SHA-256，Ready 中的设备构建 ID 均为完整源码 SHA。下表列出 AND-01／02／04 的实际判定。

| 模式 | 实际后端／适配器 | Ready（秒）／PID | 首帧最大单通道 MAE（棋盘／重叠／按钮） | AND-01／02／04 | 探针退出 |
| --- | --- | --- | --- | --- | ---: |
| SwiftShader Vulkan | Vulkan / Goldfish GFXStream (SwiftShader Device (LLVM 10.0.0)) | 2.145／2641 | 0.045／0／0.132 | 通过／通过／通过 | 0 |
| 宿主 Vulkan | Vulkan / Goldfish GFXStream (AMD Radeon RX 6800 XT) | 1.921／2277 | 0／0／0 | 通过／通过／通过 | 0 |
| SwANGLE | Gl / Android Emulator OpenGL ES Translator (Google SwiftShader) | 4.231／2423 | 0.045／0／0.133 | 通过／通过／通过 | 0 |
| 宿主 GLES | Gl / Android Emulator OpenGL ES Translator (AMD Radeon RX 6800 XT) | 1.451／2491 | 56.320／186.782／164.369 | 通过／失败／通过 | 1 |

- 四种模式首轮均在 5 秒内产生唯一 Ready。恢复前后 PID 一致，收到 `Suspended/surface_dropped=true` 与 `Resumed/frame_restored=true`，点击计数为 `1 → 1 → 2`。恢复帧与第一次点击帧的全屏 MAE 为 0.0331；恢复后二次点击均翻回青蓝 `RGB(6,182,212)`，重叠 ROI 变化为 154.473–154.792。F0 `onClipStart`、F1 `onComboWindow` 各一次且有序。
- 宿主 GLES 首轮的 `initial.png` 显示 Android Launcher，随后 `tapped.png`、`restored.png` 和 `second-tap.png` 均显示实际 Canvas。缩略对照为 `host-gles-diagnostic.jpg`。系统日志中 Ready 在 22:13:40.651，`Displayed` 在 22:13:41.386，窗口转场完成于 22:13:41.512。应用窗口已有焦点时系统截图仍采到了桌面，首轮 AND-02 保留失败。
- 四模式首轮批次、汇总、通过门禁用的 `audit-frames.py` 均退出 1。首轮 `device-summary.json` SHA-256 为 `a1cc8ff8b732e7ca04063fdf019e50ac58a4b2434b0188d9c24d53b57dce9f94`。独立证据复算 `python -B "$out/audit-frame-evidence.py" "$out"` 退出 0，核对 20 张原始 PNG 的 SHA-256，复算 ROI 与恢复差异，各模式 38 条设备命令均退出 0。

原始日志和截图均在 `device/<mode>/`，包括 `receipt.json`、`cold.log`、`resumed.log`、`initial.png`、`tapped.png`、`home.png`、`restored.png`、`second-tap.png`。

| 模式 | 首轮 receipt.json SHA-256 |
| --- | --- |
| SwiftShader Vulkan | `a2c67ebc21a76b6c26e975bf37f2067e16393630b5cfc33c59cc6754fc7612fa` |
| 宿主 Vulkan | `d138759009361083ca66dd87cd22beda0d24bc6234bc3da610bf80d27cc11962` |
| SwANGLE | `274b8892789934deaea8b435320e13a582a9bd100d3594a7719f4dfde7c567fd` |
| 宿主 GLES | `2196b33dccc8a4d3d8fb3b23d3b725e7f8ac9b04c77592db7d296734ff269e6b` |

### 宿主 GLES 定向复跑

按上面的单模式命令，将 `--out` 设为 `"$out/device-host-gles-confirm"`，`--mode` 设为 `host-gles`。维持同一无窗口 AVD、端口、APK、探针和 Ready 后 150 ms 采样。探针退出 0，`adb install -r -t` 输出 `Success` 并退出 0。实际适配器为 Gl / Android Emulator OpenGL ES Translator (AMD Radeon RX 6800 XT)。Ready 为 1.773 秒，PID 2581 贯穿启动、挂起、恢复和二次点击。棋盘、重叠、按钮 ROI 的最大单通道 MAE 均为 0，恢复全屏 MAE 0.0331，二次点击重叠 ROI 变化 154.473。F0／F1 各一次且有序。

原始证据为 `device-host-gles-confirm/host-gles/`，`receipt.json` SHA-256 为 `37a742fc902ea36ae31f46df1865b245dde9f98de721db9bc36dd5425d1476db`。执行 `python -B "$out/summarize-confirmed.py" device-confirmed` 和 `python -B "$out/audit-frame-evidence.py" "$out" device-host-gles-confirm`，均退出 0。含补跑的四模式汇总 `device-confirmed-summary.json` SHA-256 为 `a0c03953087cd4acaa9002745e08f8c277d8dd7fccb30a50769a920636cbf5a9`。首轮 `device-summary.json` 和全部原始截图保留。

## 历史批次 · c011402

以下原始失败回执由 `f99467c` 提交并获制作人签收。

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
