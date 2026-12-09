# subtask_20fd8746：RawImage RI-07 Release 作者事务验收

- 候选：`d3eace03257aa37a5fb7676635852658fc1b6959`，Windows x86_64 Release，默认特性。候选清单 `G:/work/github/MEgine/tmp/shared-release-candidates/d3eace0/candidate.json` SHA-256 `bfed30f93968bdb998e1b867a03199c9da5145c9f792ad229c5c6f28b09fc520`。
- Editor SHA-256 `2f8c0bec0476b2ff35314e344f3ddeead8fc0794a3697bf3621aaab3b04c9ada`，与清单一致。输入 `fixture/source/assets/scenes/full.mscene.ron` SHA-256 `77e439ab75a5253a3e296bb71fc05bb7a06e679475d4df7e1d81aaba7097bec1`。
- 验证范围：`docs/designs/canvas-raw-image-round3.md` RI-07 与 `docs/test-records/task_ab97bf37.md` 的作者回放。AMD Radeon RX 6800 XT，Vulkan。

```powershell
$out = 'G:/work/github/MEgine/tmp/docs-artifacts/task_8573031e/authoring'
$p = Start-Process -FilePath 'G:/work/github/MEgine/tmp/shared-release-candidates/d3eace0/me-editor.exe' -ArgumentList @('--nographics','--verify-canvas-raw-image-authoring','G:/work/github/MEgine/tmp/docs-artifacts/task_8573031e/fixture/source','assets/scenes/full.mscene.ron',$out) -WindowStyle Hidden -Wait -PassThru -RedirectStandardOutput "$out/stdout.log" -RedirectStandardError "$out/stderr.log"
$p.ExitCode
```

实际退出码 0。报告 20 项检查全部完成：布局与命中；清除 Undo/Redo；无效、取消及未改变 UV 零历史；UV Tab 和 Undo/Redo；创建、绑定 Undo/Redo；定位、选择器；未改变绑定零历史；Tint 取消零历史和 Undo/Redo；RON 和二进制重开；Play/Stop；Prefab 源传播、单键还原和物化。360 px 与 200 px 两档各 10 个控件均命中。报告中 Raw UV 为 `[0,0,0.5,1]`；Prefab 传播、剩余覆盖键和物化值均由回放断言核对。未发现失败项或待测项。

原始证据根目录：`G:/work/github/MEgine/tmp/docs-artifacts/task_8573031e/authoring/`。相对该目录的 SHA-256：

| 文件 | SHA-256 |
| --- | --- |
| `authoring.json` | `fc9a47351797bc546e675659ddd2cc11eed6984dc5f1ca03264c92ec604eca6b` |
| `authoring.mscene.ron` | `98977a3357b405e5b99f418de4774d537c48a1ced71743ce243e85a50ad70d8a` |
| `authoring.mscene.bin` | `ccc80d646204a797b72e49eaab643033d369101422f8c313b4776a1d5efe0b49` |
| `materialized.mscene.ron` | `5fdcd87c306abb6af08d0b6e413937183f4784d304e9f59d4dd0c9cd26294cf3` |

日志 `stdout.log`、`stderr.log` 和两档 Inspector 抓帧保存在同目录。日志有系统字体 `mstmc.ttf` 加载警告，回放仍正常完成；未观察到相关验收失败。
