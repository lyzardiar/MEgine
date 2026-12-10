# subtask_5bbf36a3 相对关节冻结候选验收

候选提交 `a5bea29fff5486ce564e518b7f486231d0fd7975`，Windows x86_64 Release，清单 `G:/work/github/MEgine/tmp/shared-release-candidates/a5bea29/candidate.json`。Editor SHA-256 `01e2e0860f45b170751340e6f7c003b5aaeef7fbaa0a21c424858bcc2512adb0`；Player `b4ab8577b91c117bfaa30cbec1fc0cfff92207f2c8d5d0d0aaefe58eba2cb564`；CLI `b189533e44d4994007c33a4ae97e48e8b6ecae8cf5064d241f86a451f92f1729`，均与清单一致。当前工作树 HEAD 为 `6ee97a33585610cfa66beb1b03e69d155f8c77aa`；源码定向测试不代表候选构建结果。

命令 `crew-build -- python scripts/verify-relative-joint-2d.py --candidate G:/work/github/MEgine/tmp/shared-release-candidates/a5bea29 --commit a5bea29fff5486ce564e518b7f486231d0fd7975 --out tmp/docs-artifacts/subtask_5bbf36a3/rj`，退出 1。Editor 探针退出 0；界面探针退出 3221225725（0xC00000FD），`editor-ui.log` 显示 main 线程栈溢出。脚本因 Editor 真值失败提前跳过 Cook 和 Player。

补跑 `crew-build -- G:/work/github/MEgine/tmp/shared-release-candidates/a5bea29/me-cli.exe build tmp/docs-artifacts/subtask_5bbf36a3/rj/author --target windows --out tmp/docs-artifacts/subtask_5bbf36a3/rj/cooked`，退出 0；Cooked Player SHA-256 与候选 Player 相同。设置 `ME_RELATIVE_JOINT_CANDIDATE` 为候选提交后，以包内 `me-player.exe --nographics --verify-relative-joint-2d tmp/docs-artifacts/subtask_5bbf36a3/rj/player.json --relative-joint-project tmp/docs-artifacts/subtask_5bbf36a3/rj/cooked` 运行，退出 0。

用 `scripts/verify-relative-joint-2d.py` 的 `validate_steps` 与 `compare` 对各报告逐轨、逐步补验，结果见 `tmp/docs-artifacts/subtask_5bbf36a3/rj/step-checks.txt`：154 项检查中 152 通过、2 失败。RJ-01、02、03（含 Prefab）、04、05、07、08 的双端逐步真值通过；RJ-06 的 world、missing、self、no-body、inactive 通过，disabled 双端均失败：F1 A 位置 `[-0.04509246349334717, 0.0]`，期望 `[0, 0]`。夹具见 `scripts/relative_joint_2d_fixture.py:126`，回放见 `crates/me-scene/src/relative_joint_2d_probe.rs:183`；当前证据不能确定是夹具还是运行时的根因。所有报告逐步双端比较通过。RJ-09 因上述真值失败整体不通过，生产 Cook 和逐步比较已执行；完整脚本的 Player 来源及归档校验因提前退出未执行。

将 Cook 的 `assets/scenes/RJ-01.mscene.bin` 暂移，保留同名 RON，以相同 Player 命令运行：退出 1，日志明确报告缺失 BIN，未生成报告；之后恢复 BIN。证据 `player-missing-binary.log`。

RJ-UE-01～07 在 360 px、200 px 两档均未判定：界面探针栈溢出，未生成报告和视觉走查图。探针入口 `crates/me-editor/src/headless_relative_joint_2d/ui.rs:25`。异常二进制旧档的归一清单、Inspector 与归档一致性、有效旧档无提示均未实测。`cargo test -q -p me-scene --test relative_joint_archive relative_joint_archives_normalize_numeric_fields` 和 `cargo test -q -p me-editor relative_joint_legacy_normalization_replay` 在受管构建队列等待后中止，均退出 1，无测试结果；已有测试分别覆盖归一保存和 RON Inspector，不能替代异常二进制旧档验收。

本地证据目录 `tmp/docs-artifacts/subtask_5bbf36a3/rj/`：`commands.json`、`editor.json`、`player.json`、`step-checks.txt`、`editor-ui.log`、`cook.log`、`player-missing-binary.log` 和 Cook 目录。原始报告 SHA-256：Editor `24639d3f814d49a0469fe458a246342d4c562646be23704af421386e2caa6598`；Player `c261b927ba2746504ae9cea29cbeeA067a1439e096713d6c1a701fbaca25beb3`；逐步结果 `8677e5dada10a6b245cdfe8a867d57aeae5e98c06847ca170bbb1e13957be8e7`。
