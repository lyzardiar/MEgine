# task_cf051cc7｜2D 查询回归

- 判定：CC-R 验收未通过。指定候选及旧版粒子参考帧在当前环境缺失；没有执行指定候选的运行验收，不能判定功能通过。
- 指定候选 `2658920de3b5647c293e7beef41cc3e1601a8ad4`，Windows x64 Release；交接清单 `G:/work/github/MEgine/tmp/shared-release-candidates/2658920/candidate.json` 的登记 SHA-256 为 `8f0b8dc53d289bfe345cef3feb7feb9951009c090490e2dd87789d356d69973f`。本次 `Test-Path` 为 False，整个 `2658920` 目录缺失，无法核对清单和程序指纹。已检查共享候选目录；仅有 71bcbdde、8cd6831、b92cd5b，不是指定候选。
- 本工作树及本地 `origin/rewrite/v2` 为 `c2d6a7e7d33ef89cd4bbb4396ed16108d55d9509`；`git diff --stat 2658920 origin/rewrite/v2 -- Cargo.lock Cargo.toml crates assets/physics-2d-box-cast scripts/verify-particles-2d-collision.ps1` 显示 18 个源码文件差异，不能将当前源码测试冒充指定候选结果。按统筹要求没有重编或替换共享候选。
- F0 射线最近／全命中、触发器、Layer 2、箱内 solid 和点查询：未执行，候选 Editor 缺失。复现：`G:/work/github/MEgine/tmp/shared-release-candidates/2658920/me-editor.exe --nographics --verify-physics-2d tmp/docs-artifacts/task_cf051cc7/raycast`。
- BC-01～05，F0 和 stable_id 双端对账：未执行，候选 Editor 和 Player 缺失。复现：分别执行 `G:/work/github/MEgine/tmp/shared-release-candidates/2658920/me-editor.exe --nographics --verify-physics-2d-box-cast tmp/docs-artifacts/task_cf051cc7/box-editor --box-cast-project assets/physics-2d-box-cast` 与 `G:/work/github/MEgine/tmp/shared-release-candidates/2658920/me-player.exe --nographics --verify-physics-2d-box-cast tmp/docs-artifacts/task_cf051cc7/box-player --box-cast-project assets/physics-2d-box-cast`，再核验回执各项真值与 stable_id。
- 粒子圆扫掠过滤、切触／同距、初始重叠、旧行为：未执行。除候选缺失外，参考帧 `G:/work/github/MEgine/tmp/docs-artifacts/particles-2d-noise/task_eeebe6b2/qa-49c145a/collision`、`G:/work/github/MEgine/tmp/docs-artifacts/task_2d76ce45/legacy-player-1d6d721` 的 `Test-Path` 均为 False。恢复后执行 `crew-build -- pwsh -NoProfile -File scripts/verify-particles-2d-collision.ps1 -Editor G:/work/github/MEgine/tmp/shared-release-candidates/2658920/me-editor.exe -Player G:/work/github/MEgine/tmp/shared-release-candidates/2658920/me-player.exe -Output tmp/docs-artifacts/task_cf051cc7/particles -LegacyEditorFrames G:/work/github/MEgine/tmp/docs-artifacts/particles-2d-noise/task_eeebe6b2/qa-49c145a/collision -LegacyPlayerFrames G:/work/github/MEgine/tmp/docs-artifacts/task_2d76ce45/legacy-player-1d6d721`。
- 当前源码补充检查 `cargo test -q -p me-physics particle_sweep -- --nocapture` 在受管队列等待超过四分钟，未开始执行；人工终止后退出码 1，零测试结果。CC-05 圆形数学对照也未执行。
- 检查文件：`docs/designs/physics-2d-capsule-cast-round3.md` §4、`scripts/verify-particles-2d-collision.ps1`、`docs/test-records/task_60943c2a.md`；未改业务源码。没有产生运行回执。需恢复经签收的候选和参考帧后重跑；若无法恢复，由统筹决定统一重冻并重新建立对应基准。

## 补充复验

# task_cf051cc7｜2D 查询回归

## 候选与范围

指定候选源码 `2658920de3b5647c293e7beef41cc3e1601a8ad4`，本任务 HEAD `eefa6cbffe9b6c975f408a713a904df61b21eb22`，本地 origin/main `35136de2abb3e12b8db41807f030dd4621dd4684`。`git diff --quiet 2658920 HEAD -- crates/me-physics Cargo.lock` 退出 0。按统筹要求复用候选，不重建 Release。未修改业务源码。

2026-12-09 实测 `Test-Path G:/work/github/MEgine/tmp/shared-release-candidates/2658920/candidate.json` 和 `Test-Path G:/work/github/MEgine/tmp/shared-release-candidates/2658920/capsule-cooked-task_60943c2a` 均为 False，证据 `tmp/docs-artifacts/task_cf051cc7/environment.txt`。因此无法核验清单及二进制指纹；交接提供的清单 SHA-256 `8f0b8dc53d289bfe345cef3feb7feb9951009c090490e2dd87789d356d69973f` 和 Player SHA-256 `9d3ed3da3c21096de9ff1d7a7f262d52e8f9908f00a72ed80f37f198e012c206` 未能实测复核。

## 实测

- `cargo test -q -p me-physics particle_sweep`：退出 0，7 通过、0 失败。覆盖过滤、重叠、同距和几何等源码单测。
- `cargo test -q -p me-physics cc05_circle_matches_particle_sweep_and_invalid_inputs_miss`：退出 0，1 通过、0 失败。覆盖胶囊圆形退化与粒子圆扫掠对照。

## 未完成的候选验收

- F0 射线最近／全命中、传感器、Layer 2、箱内 solid 和点查询：未执行；缺少冻结 Editor。命令：`G:/work/github/MEgine/tmp/shared-release-candidates/2658920/me-editor.exe --nographics --verify-physics-2d tmp/docs-artifacts/task_cf051cc7/raycast`。
- Editor／Player 盒扫掠 BC-01～05、F0 和 stable_id 对账：未执行；缺少两端程序。分别执行 `G:/work/github/MEgine/tmp/shared-release-candidates/2658920/me-editor.exe --nographics --verify-physics-2d-box-cast tmp/docs-artifacts/task_cf051cc7/box-editor --box-cast-project assets/physics-2d-box-cast` 和对应 `me-player.exe`、`box-player`，再核对回执。
- 粒子双端过滤、切触／同距、初始重叠和旧行为脚本：未执行；缺少冻结程序。按 `docs/designs/physics-2d-capsule-cast-round3.md` §4 的 `scripts/verify-particles-2d-collision.ps1` 使用受管队列和指定双端程序、历史帧执行。

以上均未取得进程退出码，源码单测不代替候选双端验收。请恢复上游签收的共享候选与夹具后重跑并核验指纹。

