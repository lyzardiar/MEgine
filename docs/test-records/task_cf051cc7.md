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


## b92cd5b 制作人返工复验

- 判定：指定候选 F0 射线／点查询、BC-01～05 双端和粒子圆扫掠回归通过。原 49c145a Editor 历史帧未找回；使用历史 1d6d721 Editor 重采作为替代基线，不能声称原帧已核验。保留上文 2658920 历史回执、七项源码单测与 CC-05 记录。
- 候选 `G:/work/github/MEgine/tmp/shared-release-candidates/b92cd5b/candidate.json`，源码 `b92cd5bde59582c1f841d37da39958a226a47222`，Windows x86_64 MSVC Release／default，清单 SHA-256 `eeb93b9c42cac864e6369cb7e4d270105fead3375dd64a0f04858348b8d2152d`。Editor `dbc26b11b004fa14e3aacd0a7d53e28d215f9ddbc525f93aeb9dd8b3a77fa380`、Player `ee6e587b8f61b60a1cb8dcee1a622e3c8640b5ea4bdfe3bc125427e652caf9b2`、CLI `49c95c9b8bc1738512c4ccfdefb26e7bcf2933ac01d3d1765ef06d1e0ee774d7` 均与清单匹配。当前 HEAD `3ec928608f55e93e775e885f65511c5ff15e3636`，本地远端跟踪主干 `40578c25bbf455b0946f55c9ab13aa96cd06bae0`；HEAD 相对候选存在其他模块代码差异，本结果只覆盖指定候选。Cargo 清单、锁文件、me-physics、盒及粒子夹具和脚本相对候选无差异；未重复构建。
- F0 引用制作人回执 `G:/work/github/MEgine/tmp/docs-artifacts/task_cf051cc7/producer-b92cd5b-f0-20261209-212527/`，`replay.exit` 为 0。`replay.log` 记录默认最近射线、Layer 2 排除和恢复、crate／sensor／空点查询通过，末尾 `Physics 2D Editor verification passed`；其他射线全命中、传感器和箱内 solid 由同一验证入口断言。
- BC 双端分别执行 `G:/work/github/MEgine/tmp/shared-release-candidates/b92cd5b/me-<editor或player>.exe --nographics --verify-physics-2d-box-cast G:/work/github/MEgine/tmp/docs-artifacts/task_cf051cc7/b92-box/<editor或player> --box-cast-project assets/physics-2d-box-cast`，均退出 0。`python G:/work/github/MEgine/tmp/docs-artifacts/task_cf051cc7/b92-box/check.py` 退出 0：F0／step 0、BC-01～05 passed、errors 空，两端 JSON 完全一致，15 个命中 stable_id 与场景匹配，几何／过滤及 11 个无效输入与空命中通过。双端 JSON SHA-256 均 `00acdb88bf8774cc9eace0a3b40fa1a46a4d4b1b5b863b4705d5f05a472e1b97`；日志及脚本同目录。
- 历史基线：原 `task_eeebe6b2/qa-49c145a/collision` 和 `task_2d76ce45/legacy-player-1d6d721` 目录不存在。历史 `G:/work/github/MEgine/target/particles-collision-release-1d6d721/bin/me-player.exe` SHA-256 `9f1a4a3332cbb6d7cf01a9c6ee1f2d1e23051132980c9730d8351c1d3a4b4c3c` 与历史记录一致；同目录 Editor SHA-256 `eec3bf3906fde394f4540054bcf9a0912a53bd74d5a40cadc0ecb0104adc05c5`。该 Editor 执行 `--nographics --verify-particles-2d-collision tmp/docs-artifacts/task_cf051cc7/legacy-editor-recapture` 退出 0；生成项目 Main 场景 SHA-256 `787f5d64846a450365950dbedf8faf46e23e3432ca062a49353cd33515ea9117` 与历史记录一致。历史 Player 对该项目按原命令 `--project <project> --scene assets/particles-2d/scenes/Main.mscene.ron --width 320 --height 180 --frames <F> --headless-capture <输出>/LegacyMain-r<R>-f<F>.png`，R=1,2，F=0,1,2,3,4,5,6,10，16 次均退出 0；证据 `tmp/docs-artifacts/task_cf051cc7/legacy-player-recapture/`。首次误指定原始夹具工程缺 Main 场景，退出 1，日志保留 `r1-f0.log`，修正为历史 Editor 生成工程后通过。
- `crew-build -- pwsh -NoProfile -File scripts/verify-particles-2d-collision.ps1 -Editor G:/work/github/MEgine/tmp/shared-release-candidates/b92cd5b/me-editor.exe -Player G:/work/github/MEgine/tmp/shared-release-candidates/b92cd5b/me-player.exe -Output tmp/docs-artifacts/task_cf051cc7/b92-particles -LegacyEditorFrames tmp/docs-artifacts/task_cf051cc7/legacy-editor-recapture -LegacyPlayerFrames tmp/docs-artifacts/task_cf051cc7/legacy-player-recapture` 退出 0；66 个子命令均退出 0。SweepAndFilter、TieAndCorner、BudgetAndRegression、BudgetAndRegressionT5b 各 6 检查点，LegacyMain 8 检查点，共 32 项 CPU／像素及双端重复比较通过。`comparison.log` SHA-256 `6d7f0411d002c5b89c65dcdfabea8678cd37b31a12ef86f4cc240b1d22767e4f`；全部命令、退出码和帧在输出目录。
- 剩余限制：指定 49c145a Editor 原始帧缺失，不能直接验证其原始帧指纹；上述旧行为比较为 1d6d721 双端重采对照。无新增业务源码。
