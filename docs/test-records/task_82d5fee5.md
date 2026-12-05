# task_82d5fee5 · Canvas SpriteSwap 冻结候选视觉走查

**视觉走查通过。** `4203219` 的控件状态、Toggle 勾选与禁用组合、图集边缘、缺图回退及 200 px Inspector 原有通过项继续有效。撤销与重做后的实际预览刷新由 `50f0525` 同一冻结 Editor 的三张离屏帧补验通过，本任务验收项已覆盖。 [功能规格 §7.3–7.4](../designs/canvas-standard-controls.md#73-inspector) · [Inspector 图例 §7](../designs/canvas-standard-controls-ue.md#7-sprite-swap-inspector-图例ss-04) · [双端 QA 回执](task_6f6a3e21.md#4203219-共享-release-返工复验2026-12-05) · [SS-04 三帧 QA 回执](task_14cb0d21.md)

## 4203219 冻结输入

`C` 为 `G:/work/github/MEgine/tmp/shared-release-candidates/4203219`，`E` 为 `G:/work/github/MEgine/tmp/docs-artifacts/task_6f6a3e21/4203219`。复用 QA 提交 `87f8a44` 的 Windows x64 MSVC Release，AMD Radeon RX 6800 XT / Vulkan。运行帧为 320×180，Inspector 帧为 880×640，栏宽 200 px。

| 文件 | 实算 SHA-256 |
| --- | --- |
| `C/candidate.json` | `4054e76d084946fb126a999bd9f106a3ae8d0d54b36202fc9758812ed1ff4902` |
| `C/me-editor.exe` | `a6d96cef221ee5ff6cf60ffd6347c668a961c1195d727e72fff9141dd60447ed` |
| `C/me-player.exe` | `95326c9a535436a61e8ffac503737def60ae21aef476c33e86669fd18a43521e` |
| `C/me-cli.exe` | `40a996e6d68a79e19a530405b34a3731bd2df3228ecde42066d14e379b34c9b1` |
| `E/sprite-swap-matrix/report.json` | `8a33f87e78a6a7020a55ace7000c5d4ded32164cb45ff536f2856fef59a40f0c` |
| `E/overlay-audit.json` | `b02e96ea2a4c069f9fd4de5053f99660e1f48627f55ed3458b6729514f6a3d6b` |
| `E/sprite-swap-baselines/inspector/ss-04.json` | `03b72db655176763f59702b09819a4d5a371d3ae3bb07d3aa71c5162064896e9` |
| `E/sprite-swap-baselines/inspector/inspector-narrow-fallback.png` | `3f56fc4b5531497ee6b606e337596b4f769e0059e09989fd1c8d6517a9e4b31d` |
| `E/sprite-swap-baselines/inspector/inspector.png` | `7263b0dba4f8c680cc0bcb5741061cb4a2a8cf68a7abfdcf270d13711a1d8e95` |

## 回放步与 ROI 判定

下表中的运行帧位于 `E/sprite-swap-matrix/<用例>/<editor或player>/step-NN.png`，同名 JSON 记录实际引用。坐标为像素半开区间 `[x0,y0,x1,y1)`。

| 验收项 | 判定与证据 |
| --- | --- |
| Button 状态区分 | **通过**。`matrix` 步 00／01／04／02／17 在 Button ROI `[26,30,34,38)` 依次为 Normal #1 红、Hovered #2 绿、Focused #3 蓝、Pressed #4 黄、Disabled #5 洋红。步 41 失焦取消后回到 Normal #1。 |
| Toggle Off／On 与键盘 | **通过**。`matrix` 步 00／05／07／06／27 命中 Off #6／7／8／9／10，步 19／13／09／14／17 命中 On #11／12／13／14／15。Toggle ROI `[98,30,104,38)`。步 22 Space 按下双端均显示 On Pressed #14，关闭旧候选中的此项失败。 |
| 勾选与禁用组合 | **通过**。`matrix` 步 13／17／27 的独立勾选 ROI `[110,34,124,42)` 依次为白色 `(255,255,255,255)`、禁用乘色合成 `(136,191,194,255)`、仅余 Off Disabled 底图 `(128,255,0,255)`。同图绑定在步 31 仲裁后，旧成员 ROI `[168,30,176,38)` 变黑且记录 `drawn=false`，新成员 ROI `[228,30,236,38)` 命中 On Focused #13。 |
| 图集相邻切片串色 | **通过**。`matrix` 和 `repack` 步 00／01 核对 #1 红与 #2 绿。两端完整 Button 区 `[20,24,72,52)` 共 8 个矩形、11,648 像素均与各自纯色一致，含首尾像素行列。重打包前后图集 generation 由 `3ca45c115d12` 变为 `1148d573a114`（前缀），UV 已更新、切片 ID 保持。 |
| 运行缺图回退与恢复 | **通过**。`fallback` 步 01 的失效切片回到 Button 作者图 #16，步 02 Toggle On Hovered 空槽回同态 Off #7，步 04 On／Off Focused 均空，Toggle ROI 为作者图的白色纯色四边形。无目标的 `NoTarget` ROI `[168,30,176,38)` 原绘制保留。`recovery-missing`／`recovery-ready` 步 00 的 Button 同 ROI 从作者纯色恢复至 #1。 |
| 200 px Inspector 诊断与实际图 | **通过**。在 `E/sprite-swap-baselines/inspector/inspector-narrow-fallback.png`，On Pressed 槽 `[688,105,872,129)` 显示 `Missing Slice #27` 与清除按钮，空 Disabled 槽 `[688,152,872,178)` 显示 `None (Empty)`。预览 On／Pressed，下方实际图标注 `states.png / Pressed #23`，缩略图 `[688,279,718,309)` 的 900 像素为 `(0,170,255,255)`，原因 `[688,315,871,348)` 完整折行至 `→ Off Pressed`，事件入口可见。无目标、同图 Off 隐藏、同态两槽不可用回作者图及资源恢复另由同候选回放的标签和解析断言覆盖。 |
| 撤销后预览刷新 | `4203219` 的 SS-04 回放已核对场景快照与事务计数。`inspector.png` 由多次 `sample` 覆盖，`inspector-narrow-fallback.png` 是后续回退步。原三帧取证缺项已由下节 `50f0525` 补验关闭。 |

## 4203219 复现记录

- 在本任务工作树运行 `python -B tmp/docs-artifacts/task_82d5fee5/visual-audit.py`，退出 0。根据矩阵报告从原图重算 718 次 RGBA 裁片哈希，359 组双端结果相同，差异像素和最大通道差均为 0。另检查 8 个完整 Button 矩形及 900 个 Inspector 缩略图像素。该脚本和 `runtime-contact.png` 留在任务的 `tmp/docs-artifacts/task_82d5fee5/`，接触表 SHA-256 为 `395f48d70ad474ef70c63eb9f98b83131b9b8480dfe37212b3f3b55f15ca8527`。
- QA 的旧汇总审计退出 1，原因是矩阵缺 207 组内嵌真值。相同候选的 Overlay 独立审计覆盖 207/207 组，688 次比较零失败、退出 0。补充回退审计 16 次比较零失败、退出 0。原退出码保留在 QA 回执。
- 可用 `& 'G:/work/github/MEgine/tmp/shared-release-candidates/4203219/me-editor.exe' --nographics --verify-canvas-sprite-swap-inspector tmp/docs-artifacts/task_82d5fee5/repro-ss04` 复现原 SS-04 回放。QA 此入口退出 0，原走查复用其结果。
## 50f0525 补验 · SS-04 撤销与重做

复核 QA 提交 `9de0f4f` 的冻结 Editor `50f0525099873a342b5306f9da00a55a63283af2`，Windows x64 MSVC Release，Radeon RX 6800 XT / Vulkan。以下 `C2` 与 `E2` 均相对于共享仓库 `G:/work/github/MEgine/`，分别为 `tmp/shared-release-candidates/50f0525/` 与 `tmp/docs-artifacts/task_14cb0d21/50f0525/`。

| 文件 | 实算 SHA-256 |
| --- | --- |
| `C2/candidate.json` | `e7656e029391de9c4b61d91b7d0474c79e2b711d3d88acbad852d0b03d46cf34` |
| `C2/me-editor.exe` | `0b67421003513bdb29656af651dfcd4dc543dd1865f50ee555d23cfbe4a48e11` |
| `E2/ss04/ss-04.json` | `4842d6f10e9987c30a30024d0b281e3b70371c5dc2a6973319840eb84d97499f` |
| `E2/audit.json` | `11c42ea7e759422ddfbe0b924785b35ef3ccbee101deebe5dbdee624a3ba6d28` |

三帧均为 880×640，Inspector 宽 200 px，步号来自 `E2/ss04/ss-04.json` 的 `undo_redo_preview`。编辑改动同态回退所用的 Off Pressed 槽，三步均保持 Toggle On／Pressed 和 On 槽失效引用 `#27`。缩略图 ROI 为 `[688,470,718,500)`，实际图名称与 ID 位于 `[722,477,872,494)`，原因 ROI 为 `[688,506,870,538)`，坐标均为半开区间。

| 回放步与 `E2/ss04/` 原帧 | 显示切片与缩略图 RGBA | Undo／Redo | 原帧 SHA-256 |
| --- | --- | --- | --- |
| `edited` · `inspector-preview-edited.png` | **通过**，`states.png / Resting #11`，`(255,50,0,255)` | 11／0 | `8dfb77529cd6196c44f8eb4e70e3f1148a65f9da74c1f74f0b36fa93f77ee654` |
| `undo` · `inspector-preview-undo.png` | **通过**，`states.png / Pressed #23`，`(0,170,255,255)` | 10／1 | `dcbde4710b32dece764334d9556837c5256382d6e38ce9413b2bb41f556e523c` |
| `redo` · `inspector-preview-redo.png` | **通过**，`states.png / Resting #11`，`(255,50,0,255)` | 11／0 | `512a997ea8baef52c98cc3ad62be3e1a8bebcb457bcacb278528a94537a9170c` |

逐帧目检确认三张缩略图均与各自的名称和切片 ID 同步。每帧 900 个缩略图像素均与图集夹具中对应切片一致，编辑与重做的实际图区域逐像素相同。三帧原因框内容均完整显示为两行，第一行为 `Fallback · On Pressed · Missing Slice`，第二行为 `#27 → Off Pressed`，原因 ROI 逐像素一致。原因区文字在框内相对像素行 5–14 和 20–27，均落在 200 px Inspector 内。栈变化对应一次选图、一次撤销和一次重做。

- 本轮复用 `E2/ss04-exit.json` 中 QA 的 `--nographics --verify-canvas-sprite-swap-inspector` 回放退出码 `0`。在本任务工作树执行 `python -B tmp/docs-artifacts/task_82d5fee5/ss04-preview-audit.py`，退出 `0`。独立核对候选、回执和三帧指纹，重算 2,700 个缩略图像素与三块原因 ROI。本地审计脚本及目检合图 `ss04-preview-review.png` 留在工作树 `tmp/docs-artifacts/task_82d5fee5/`。
- 本轮仅更新 `docs/test-records/task_82d5fee5.md`。`git diff --cached --check` 退出 `0`。视觉走查范围内无待测项，双端结果适用 `4203219`，三帧补验适用 `50f0525`。
