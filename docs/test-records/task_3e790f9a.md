# task_3e790f9a Animator 覆盖层缺轨夹具

`scripts/verify-animator-override-layer.py` 将 `MissingTracks` 的 `Rising` 状态设为非循环，与该 Clip 的 `Once` 模式一致。依据 `docs/test-records/task_f1ad6e6e.md` 的诊断及 `docs/designs/animator-override-layer.md` 的 AOL-05，沿用 F1、F2、F4 的原断言。

## 定向检查

在任务工作树用 PowerShell 执行，复用 `dfa4efd` 的冻结 Editor。

```powershell
$out = 'tmp/docs-artifacts/task_3e790f9a'
$project = "$out/replay-project"
$editor = 'G:/work/github/MEgine/tmp/shared-release-candidates/dfa4efd/me-editor.exe'
python scripts/verify-animator-override-layer.py --prepare $project
& $editor --nographics --project $project --verify-animator-override-layer "$out/editor" *> "$out/editor.log"
python scripts/verify-animator-override-layer.py --check "$out/editor"
```

| 步骤 | 退出码 | 实际结果 |
| --- | --- | --- |
| 生成夹具 | 0 | 生成的 `MissingTracks.controller.ron` 中 `Rising` 为 `looping: false` |
| Editor 无头回放 | 0 | 缺轨场景 F4 的 slot 2 `AnchoredPosition.x` 为 `50` |
| 原断言脚本 | 0 | Editor 的 AOL-05～07 通过 |

本地回执为 `tmp/docs-artifacts/task_3e790f9a/editor/override-missing-tracks.json`，SHA-256 为 `b1cad2e4daa738ee3ee849c186c964550e821d66877113a7c18c3e7822d9d0cf`。日志为 `tmp/docs-artifacts/task_3e790f9a/editor.log`。

## 待批次验证

`task_f1ad6e6e` 负责共享 Release 的 Editor／Player 双端复测与回执对比。本次实测覆盖冻结 Editor，双端一致性以该批次结果为准。
