# subtask_aa909e6a：2D 相机双端复核

候选提交 `c54358336d01b99c4c1873ac31bc955f34a0bba6`；`G:/work/github/MEgine/tmp/shared-release-candidates/c543583/candidate.json`，目标 `x86_64-pc-windows-msvc`、release、default。Editor SHA-256 `2781d81f174c2adc500ab9835ffb21ef84b6c61fb1f30a9f3deebbbcf5b0a467`；Player `a669baac8b67fc0b5c602f57148c77a9aa5232d64b15ba7b786d68b7a7ddf516`；CLI `024d2f7626c298d9060e7b493cd3ea4ccb37df114852cd14e607ec9595d5fc9b`，实测均匹配。

依据 `docs/designs/camera-2d-polygon-confiner.md` CPC-01～09、`docs/designs/camera-2d-polygon-confiner-ue.md` CPC-U01～08 和 `docs/test-records/task_2b9c6013.md`。原始证据根目录 `G:/work/github/MEgine/tmp/docs-artifacts/task_a1575f9c/replay-c543583-compare/`。

## 复核结果

`python tmp/docs-artifacts/subtask_aa909e6a/recheck.py` 退出 0：独立核对 13 场景、48 阶段双端字段，19 对 RGBA8 PNG 像素差均为 0；43 个 Scene 指引首帧断言和 5 个作者回执通过。CPC04、CPC05、CPC08 三类诊断 Editor 和 Player 各 1 次。证据来自 `editor/summary.json`、`player/<场景>.json`、`editor.log`、`player/<场景>.log`，以及 `editor/*.png`、`player/*.png`。现有帧为 Game/Player 抓帧，非 Scene 或 Inspector 的截图。

CPC-U03 的 Preview 中心 `(7,0)`、应用前 Game 中心 `(5,0)`、Game 像素未变和作者叠层数 0：见 `editor/summary.json` 的 `checks[name=CPC-U03 draft preview].evidence`。各阶段 Scene 首帧轮廓、四角和诊断：同文件 `runs[].samples[].scene_guides`，例如 `CPC01-oblique` 的 `initial`。200/260/300 px 的溢出均 0，定位、键盘删除及取消回执分别见同文件 `checks[name=CPC-U08 200px/260px/300px].evidence`；这是布局数据，不是实抓 PNG。当前证据目录没有 Scene 或三档窄栏截图，不能据此声称已作截图视觉核对。

## 驱动缺陷

1. P1：`scripts/verify-camera-polygon-2d.py:238` 的 Player 参数含 `--nographics`，却未传 `--out`；`crates/me-player/src/args.rs:462` 要求该参数。标准命令 `crew-build -- python scripts/verify-camera-polygon-2d.py --editor G:/work/github/MEgine/tmp/shared-release-candidates/c543583/me-editor.exe --player G:/work/github/MEgine/tmp/shared-release-candidates/c543583/me-player.exe --run-id <新ID>`。上游首轮 `G:/work/github/MEgine/tmp/docs-artifacts/task_a1575f9c/task_a1575f9c_release_c543583/summary.json` 记录 13 个 Player 退出 1；`player/CPC01-oblique.log` 显示 `InvalidArgument: --nographics requires --out DIR`。
2. P1：`scripts/verify-camera-polygon-2d.py:242` 对成功项也提前求值 `editor_run['error']`，但 `crates/me-editor/src/headless_camera_follow_2d.rs:163` 成功回执不包含该键。上游兼容回放 `G:/work/github/MEgine/tmp/docs-artifacts/task_a1575f9c/replay-c543583-compat/commands.jsonl` 记录 Player 退出 0，`summary.json` 记录 13 个 `'error'` 失败。对该目录 `editor/summary.json` 首项执行 `require(a['passed'], f"Editor: {a['error']}")`，实测 `passed=True`、缺少 `error`，退出 1，`KeyError('error')`。修复首项后仍需修复此项并重跑标准驱动。

未改业务代码，未重新编译。复核只验证原始回执与帧的一致性、断言结果及诊断计数；Scene 与窄栏无实抓截图证据。`recheck.py` 为本地临时验证脚本，不纳入版本。

本次标准命令使用 run-id `subtask_aa909e6a_repro` 实测退出 1，输出 `0 dual-end runs, 13 failures`；回执为当前工作树 `tmp/docs-artifacts/task_c3a0222b/subtask_aa909e6a_repro/summary.json`，首个 Player 日志为其 `player/CPC01-oblique.log`。
