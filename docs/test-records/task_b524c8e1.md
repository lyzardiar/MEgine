# task_b524c8e1｜2D 相机堆叠候选离屏视觉走查

## 范围与证据

按[系统规格 §4～5](../designs/camera-stack-2d.md#4-inspector快照与归档)和 [UE §2、§5](../designs/camera-stack-2d-ue.md#2-拾取和层掩码)验收 CS-02～05、CS-07。**离屏视觉走查通过，CS-04 Release 定向补验已签收。** 原双端固定候选 `3420f5df016fcf91f0f4f7bbb99a3198a557f421`，Windows x64 Release Editor SHA-256 `8855da0368ba13b198ea73f8017baa8bc1bc7c6618925a8f747032e8853b6b52`，AMD Radeon RX 6800 XT／Vulkan。原画面、事件、事务及保存重开证据继续有效。

- QA 交接与验收根为 `tmp/docs-artifacts/testing-batches/camera-stack-2d/task_4667393c/release-3420f5d/`。输入事件、图像和实际命令见其 `final-02/acceptance.json`，Inspector 原始图及结构记录在 `final-02/authoring/inspector/`。
- 本轮复核目标文件为 `docs/test-records/task_b524c8e1.md`。本地证据索引、身份日志和两张检查裁图在 `tmp/docs-artifacts/testing-batches/camera-stack-2d/task_b524c8e1/`；原图尺寸、SHA-256、夹具指纹与报告关联均可由索引追溯。

## 逐项判定

| 用例 | 实际结果 | 证据 |
| --- | --- | --- |
| CS-02 重排、撤销与取消 | 1280×720 草稿图清楚显示插入线和拖动的 B 行，作者序列仍为 A／B，脏标及 Undo 保持初值，Game 中心为 `137,188,137`。释放后 B／A，掩码分别为 4／2，Undo 加一，Game 中心为 `188,137,137`。Undo／Redo 与键盘上／下移复现对应顺序和像素。Esc、迟到释放、同位拖放及边界键均未提交。 | `inspector-report.json` 的 `cs02-*`；`cs02-drag-draft-inspector.png`、`cs02-drag-release-inspector.png`、四类 Game 对照抓帧。 |
| CS-03 Resize 后层次 | `320×180 → 400×240` 后中心色仍为 `137,188,137`，新白标记 `(280,80)`、旧位置 `(220,60)` 为黑。首输入在新 Q `(120,120)` 只给 Global Button 一次 Click，Canvas 顺序仍为 Base／A／B／Global。同输入步 Resize 与点击也通过。目标归零取消一次，恢复后的迟到松手零 Click。 | `final-02/editor-resize-first-input/`、`editor-resize-and-click-same-input-frame/`、`editor-zero-cancel-late-release/` 及对应 Player 回放。 |
| CS-04 失效与竞争 | 断链的 RON／BIN 重开均保留 `Missing #102`、原掩码 2 及行序，树记录给出 `Skipped · Target deleted`。同源码独立测试中真实 Delete／Undo 在两档重绑 #102，恢复首帧最大差 0 LSB。Base 竞争共 8 组，#101／#105 各按场景顺序胜出，落选各报一次。禁用的 B Canvas 取消捕获一次，后续 A 仍可点击。窄栏断链、Replace 和定位的补验见下节。 | `cs07-narrow-missing-inspector.png` 及同名树记录；`cs04-undo/undo.json`；`cs01-04-09/acceptance.json`；`final-02/editor-inactive-held/host.log`。 |
| CS-05 层次与输入 | 重叠区域四点为白／青／黄／红，逐次各只命中 Global／B／A／Base。重排后 `(95,90)` 为黄且只点中 A。按住 B 后重排再松手，虽然释放命中 A，Click 仍为零；新按压才点中 A。一次 Backspace 仅将 A 输入框 `xy → x`，其余保持 `xy`。 | `final-02/editor-ab-overlap-pixels/`、`editor-overlap-and-reorder/`、`editor-reorder-held/`、`editor-backspace/` 及对应 Player 回放。 |
| CS-07 只读、Stop 与窄栏 | 880×640／200 px Inspector 上下移实际中心命中，矩形 `24×24`。Play 后续释放没写入草稿，Play／Pause 均报告只读，点击掩码不打开弹层。运行期排列切 A／B 且中心色为 `137,188,137`，Stop 回到 B／A、B 掩码 `0x80000004`、脏标及 Undo／Redo `1／1`，Game 中心 `188,137,137`；RON／BIN 重开匹配。 | `inspector-report.json` 的 `cs07-*`、`cs07-narrow-play-inspector.png`、`cs07-narrow-pause-inspector.png`、`cs07-narrow-stop-inspector.png` 及 Game 抓帧。 |

## 复跑方式与范围

原 QA 驱动和作者驱动均退出 `0`。本轮执行冻结 Editor `--engine-info`（退出 `0`）、证据 SHA-256 复算、状态与事件对账和 PNG 复读。45 个 Inspector 检查点、36 条中心命中记录、15 对双端 Game 终帧及 10 个选定 Game 像素探针复核通过，双端全帧最大差 `0 LSB`。候选、代码与输入复用已签收数据。

**CS-04 原始取帧。** `194a490` 的 880×640 原图在堆叠标题后裁切。保留原截图、树证据及已通过项。下列冻结 Editor 命令再次退出 `0`，所得 `cs07-narrow-missing-inspector.png`、`inspector-report.json` 与 QA 交接文件逐字节一致。

```powershell
$handoff = Get-Content 'tmp/docs-artifacts/testing-batches/camera-stack-2d/task_4667393c/release-3420f5d/handoff-task_b524c8e1.json' -Raw | ConvertFrom-Json
& $handoff.editor.path --nographics --verify-camera-stack-2d-inspector '<新输出目录>/frozen-baseline' --no-gpu-timestamps
```

## CS-04 补验 · 窄栏断链、Replace 与获胜者定位

复用冻结 Editor 保存的 Missing RON，SHA-256 为 `117d1137dc87f98d2a2005a6d7c8a3a43ad2c7dfa79024694beaacc07348af16`。补充夹具仅在隔离副本加入同名合格 Overlay `A #104` 与第二个合格 Base `#105`。冻结二进制的 Inspector 入口在重开 Missing 后结束，Canvas 脚本只回放 Game 点击。为完成真实的 Inspector 输入，给现有无头探针增加了 `--cs04-fixture` 选项。补充交互证据来自单包 Debug 探针构建。Camera Stack 2D 业务代码及 Inspector、Hierarchy 和输入路由与候选提交对应文件一致。

探针变更路径为 `crates/me-editor/src/headless_frame_debugger/camera_stack_inspector.rs`、`crates/me-editor/src/headless_frame_debugger/camera_stack_inspector/input.rs` 和 `crates/me-editor/src/headless_frame_debugger/camera_stack_inspector/diagnostics.rs`。

| 补验项 | 实际画面、命中与事务 |
| --- | --- |
| 断链同屏 | 真实滚轮将第二行滚入 `[680,69,200,547]` 的 Inspector。全窗 880×640 同屏显示 `Missing #102`、`Skipped · Target deleted` 及降亮的 Locate 十字图标。Locate 是禁用的 24×24 节点，实际点中心 `(756,480)` 后无 Hierarchy 高亮，Undo／Redo 仍为 0／0。 |
| 打开 Replace | 实际点击 `(784,480)` 命中 `CameraStack2D_Replace_1`。弹层 `Replace Overlay 2` 完全位于客户区，显示同名可用项 `A #104`。`B #103`、`Base #101`、`Competing Base #105` 置灰，原因分别为 `Duplicate reference`、`Self reference`、`Is a Base`。点击禁用的 `B #103` 中心 `(712,175)` 后弹层仍可操作，作者数据与事务保持原值。 |
| 换绑与 Undo | 点击 `(712,139)` 命中可用项 `A #104`。行 1 保持 `#103 / 0x80000004`，行 2 从 `Missing #102 / 0x2` 变为 `#104 / 0x2`。Undo／Redo 从 0／0 到 1／0。Ctrl+Z 回到 `Missing #102 / 0x2` 和同屏诊断，Undo／Redo 为 0／1。 |
| 获胜者定位 | Inspect 落选 Base `#105`，显示 `Skipped · Base conflict`、`Winner · Base (#101)`。点击 `(780,452)` 命中 `CameraStack2D_LocateWinner`。Hierarchy 展开并在 `[0,121,159,22]` 以 1.5 px 边框高亮 `Base #101`，Inspector 仍为 `#105`。堆叠数据、脏标及 Undo／Redo 0／1 均保持，新增事务 0。 |

证据位于主工作区 `tmp/docs-artifacts/testing-batches/camera-stack-2d/task_b524c8e1/cs04-recheck/`。冻结 Editor 身份与原离屏入口均退出 `0`。实际执行 `cargo build --locked --offline -p me-editor` 后由 `run-cs04.ps1` 启动补充探针。Debug 首跑因主线程栈溢出退出 `-1073741571`，日志保留在 `replay-01/`。将定向探针放到 16 MiB 栈的无头线程后，构建退出 `0`，再跑退出 `0`，通过 8 个检查点。两张对照图的像素复读退出 `0`。

| 证据 | 文件或 SHA-256 |
| --- | --- |
| 完整命令和二进制身份 | `replay-02/run.json`，补充探针 Editor SHA-256 `a4d8a1c2db5f67324156243c542eb70f02e67fcdec172528dfc429051a5cacc5` |
| 实际命中、行状态、Undo 和候选 | `replay-02/inspector-report.json`，SHA-256 `f6becaeb090831b367a2e84a560da1ad3ad5016d4abcec909f82af8e001acabf` |
| 六张原帧及两张对照图 | `replay-02/frames.sha256.json`，SHA-256 `95b58d8321d25116946843e67895a132eca0f1820b1f2a6944a163f736a36357` |

### CS-04 Release 复审

签收 QA 远端回执 `e829494e8aa264271007fe54c5b39d70cb5d69ca`。定向 Windows x64 Release Editor 以 `3420f5d` 为基线，叠加 `59c588a` 的三个取证文件。独立复核三个 Git blob、构建前后源码指纹、冻结二进制、基线回执和夹具，断链输入与原冻结 Editor 的保存件 SHA-256 一致。CS-02、03、05、07 以及 CS-04 已通过的渲染、输入与旧档结论沿用原双端回执。

| Release 复审项 | 实测与原帧 |
| --- | --- |
| 200 px 断链同屏 | `cs04-missing-visible-inspector.png` 在 880×640 内同时显示 `Missing #102`、`Skipped · Target deleted` 和禁用的 Locate。点击 `(756,480)`，Hierarchy 无高亮，Undo／Redo 保持 0／0。 |
| Replace 与 Undo | `cs04-replace-picker-inspector.png` 显示可用 `A #104`，并分别说明 `#101` 自引用、`#103` 重复引用、`#105` 已是 Base。实际点击 Replace `(784,480)`，再点击候选 `(712,139)`。换绑保留第二行和掩码 `0x2`，第一行 `#103 / 0x80000004` 保持。Undo／Redo 从 0／0 到 1／0，撤销后第二行恢复 `Missing #102`、Undo／Redo 为 0／1。见 `cs04-replaced-inspector.png`、`cs04-undo-missing-inspector.png`。 |
| 获胜者定位 | 点击获胜者控件 `(780,452)` 后，Hierarchy 展开并以 1.5 px 边框高亮 `#101`，Inspector 仍显示落选 Base `#105`，事务增量 0，Undo／Redo 保持 0／1。见 `cs04-winner-before-locate-inspector.png`、`cs04-winner-located-inspector.png`。 |

QA 的 Release 构建、身份检查、回放、独立审计均退出 `0`。本轮直接执行冻结 Editor `--engine-info`，退出 `0`。独立复核 8 个检查点、9 条命中和 6 张 880×640 原帧，事务和命中与已签收的 Debug 记录一致，RGBA 全帧最大差均为 `0 LSB`，复核退出 `0`。帧可沿用已目检且逐像素一致的画面。

QA 证据根为 `tmp/docs-artifacts/testing-batches/camera-stack-2d/task_52947de4/release-3420f5d-59c588a/`，详见 [QA 测试记录](task_52947de4.md)。

| 证据 | SHA-256 |
| --- | --- |
| `handoff-task_b524c8e1.json` | `37176cf209cd10a0541814bf9f9a4647b627372f339f69c3e361e1b481f9e559` |
| `candidate.json` | `175e15d8fe9ec906a3015f586acbe762d717150c4e82ab3db1b24efcecc880f9` |
| 定向冻结 `me-editor.exe` | `e2d0200175dc62a841a6e05cdd2329fa01b6d2425f5b2233d304ecc16ac41e43` |
| `replay-01/acceptance.json`，含实际 argv 与退出码 | `eba72d9293f89db054baa42729f04a07ff419d37e50547f7145fe044d888bcbf` |
| `replay-01/inspector-report.json`，含命中和事务 | `4ede48615ec1f8757622a93e35768314ccba54465765a7a5164032c23cb730cc` |
| `replay-01/frames.sha256.json`，含六张原帧路径 | `634472e1545ca1a5a2fcd22d3397c59a32c2cf0c8d350a12ecd56ca54a9feed2` |
| 本任务 `tmp/docs-artifacts/testing-batches/camera-stack-2d/task_b524c8e1/cs04-release-review/release-visual-review.json` | `ab3c8a21713c1f738640a882aa1c932c088d326318253b86ca0c5476a22ed669` |

从仓库根目录定向复跑，沿用交接的冻结 Release Editor、隔离夹具和离屏参数，输出使用全新目录。

```powershell
$qa = 'G:/work/github/MEgine/tmp/docs-artifacts/testing-batches/camera-stack-2d/task_52947de4/release-3420f5d-59c588a'
$handoff = Get-Content -Raw "$qa/handoff-task_b524c8e1.json" | ConvertFrom-Json
$out = "tmp/docs-artifacts/testing-batches/camera-stack-2d/task_b524c8e1/cs04-$(Get-Date -Format yyyyMMddHHmmss)"
& $handoff.editor.path --nographics --verify-camera-stack-2d-inspector "$out" --cs04-fixture $handoff.fixture.path --no-gpu-timestamps
```
