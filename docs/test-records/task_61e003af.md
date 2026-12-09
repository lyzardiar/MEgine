# Canvas Image 渐变 320 px Inspector 补验

## 判定

CIG-UE-01 的 320 px 原帧补验通过。冻结 Editor 在同一次 880×640 离屏回放中取得透明端点草稿、拾色器非法输入和 Play 只读反馈。两个布局检查均记录 `InspectorBody = (560, 69, 320, 547) px`，随后事务沿用该布局。

## 候选与复现

- 按本单指定复用 `687b5826e6efadbd7a272fbf12f59a2323f3e9a4`，Windows x64 MSVC Release。开工时远端主干为 `7a0182831766030e4e4ec7401eeee6afc4899eda`，该主干含后续源码。复验范围固定为原单候选。
- 主工作区 `tmp/shared-release-candidates/687b5826/candidate.json` 的 SHA-256 为 `2edc1d3c70a3651f77a43b232c10da5fa484a204901e62895d957376b1ac789b`。Editor SHA-256 为 `1abb890879359770ec5fb939a2fdd02710686c0e432d34413f15ad40a8966350`，回放前后复核一致。
- 使用候选内建的 `--nographics --verify-canvas-image-gradient-authoring <输出> --capture` 和原 Prefab 夹具。Windows 无头调试器在调用边界将两次布局入参 `[320, 200]` 回放为 `[320, 320]`。冻结程序自身完成布局及事务断言。拾色器匹配实际错误节点后，附加调用同一渲染抓帧函数，随后恢复执行现场。原始记录在 `debug-replay.json`。

```powershell
$root = 'G:/work/github/MEgine'
$out = "$root/tmp/docs-artifacts/task_61e003af"
$editor = "$root/tmp/shared-release-candidates/687b5826/me-editor.exe"
$replay = "$out/687b5826/replay-repeat"
python "$out/replay-320.py" $editor $replay
python "$out/audit-320.py" $replay
```

两条命令实际运行均退出 `0`，本次证据目录为主工作区 `tmp/docs-artifacts/task_61e003af/687b5826/replay/`。复跑使用新的输出目录。像素尺寸、实际栏宽、事件和原帧指纹由独立脚本核对，`frame-audit.json` SHA-256 为 `a448bbad883163ddb48516a8ee0eeda8b55996c8969e3dc54cd00c66eefda108`。视觉复核使用缩略图 `inspector-review.jpg`。

## 原帧和操作结果

| 状态 | 复现与实际结果 | 原帧与 SHA-256 |
| --- | --- | --- |
| 透明端点草稿 | 打开开始色拾色器，将 Alpha 拖至 0.25 并保持草稿。存档 Alpha 为 1，历史维持 11，未写渐变覆盖键。色带、Scene、Game 的改变像素为 768、1952、0。 | `CIG-UE-02-draft.png` · `7bf2be6756c62e8e8cf62d736370085a1ca0da5325c549d9bd61302a8bd45009` |
| 非法输入错误 | 在开始色拾色器输入 `nan`。捕获 `UiImageGradientPickerError`，画面显示 `Enter a finite RGBA value from 0 to 1.`，确认按钮禁用。预览及已存值不变，退出草稿后历史维持 12。 | `CIG-UE-01-320-picker-invalid.png` · `72f4e9ed1483c82dac67d03248e3ca802bc68fa51fa18310586d7a991675a10c` |
| Play 只读反馈 | 有活动草稿时进入 Play。草稿被解除，点击禁用开关无法修改值，画面显示 `Read-only in Play`，历史维持 12。 | `CIG-UE-02-play-read-only.png` · `13a8479c65e6514422755c418df72b9330bc616abd32786fa888483dcd9b9180` |

三张原帧均为 880×640 RGBA PNG。另保留 `CIG-UE-02-invalid.png`，显示旧存非法渐变值提示。该状态的 Game 与禁用渐变控制帧零差，Reset 后 Undo 恢复错误。探针报告 `editor-gradient-authoring-report.json` SHA-256 为 `afc1ba06efc0ab76b3bc7653f121fac92fadbc497a904492a69415d92ebb575a`。

## 复用范围

复用 `f47180e:docs/test-records/task_52e82d48.md` 的候选和正式回放。仍采用原单正式 Cook 退出 `0`、包 SHA-256 `011dc47abed3f2f56753aa42177518974179412e8c47d83a7bb81c517a6773a1`、124 项像素检查通过及 117 对三路整帧零差。原始报告位于主工作区 `tmp/docs-artifacts/task_52e82d48/687b582/formal-scene-ue/`，本次核对了回放、矩阵和像素报告指纹。本回执关闭 320 px 视觉证据缺口。原单独立的集成树归档单测问题继续按原记录跟踪。
