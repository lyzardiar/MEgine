# task_62e00be3 · Mixer 分组低通合入与候选交接

规格见 [低通主规格 §§1–5](../designs/audio-mixer-group-low-pass-round3.md) 与 [低通 UE §§1–4](../designs/audio-mixer-group-low-pass-ue.md)。四个子提交已由平台合入，联合检查基线为 `cc29dbc2aaafdeefcb08f462232f595e2f71433e`。本分片随 Player 换场夹具修正提交，该提交供 QA 冻结。

| 模块 | 主要路径 | 合入提交与分项回执 |
| --- | --- | --- |
| 归档与 Cook | `crates/me-project/{src,tests}/audio_mixer.rs`、`crates/me-cli/{src/audio_mixer_pack.rs,tests/audio_cook.rs}`、`crates/me-cli/Cargo.toml`、`Cargo.lock` | `5bef02ca` · [归档与 Cook](subtask_3ffa7f11.md) |
| DSP 与会话 | `crates/me-audio/src/{mixer_graph,mixer_insert,mixer_low_pass,mixer_low_pass_tests,mixer_session,mixer_snapshot,scene}.rs` | `24becbea` · [生产 DSP](subtask_4cf4873c.md) |
| 作者事务与离屏帧 | `crates/me-editor/src/{audio_mixer_low_pass,audio_mixer_number,audio_mixer_actions,audio_mixer_input,audio_mixer_panel,headless_audio_mixer_low_pass}.rs` | `d1256351` · [作者探针](subtask_84f8a376.md) |
| 双端样本回放 | `crates/me-editor/src/headless_audio_mixer_sample.rs`、`crates/me-player/src/audio_capture.rs`、`crates/me-player/src/audio_capture/{sample,tests}.rs` | `7fbe3b3f` · [双端命令和夹具准备](subtask_cc33a2fd.md) |

## 合入后定向验证

| 命令 | 退出码 | 实测 |
| --- | --- | --- |
| `cargo test --locked -q -p me-editor step_replays_mixer_actions_inside_the_paused_block` | 0 | 1 通过。单步实际推进 800 帧。低通与快照同在绝对帧 921 生效，2,400 帧输出与连续运行逐位一致。 |
| `cargo test --locked -q -p me-player sample_audio_capture` | 首跑 101，复跑 0 | 首跑 1 通过、1 失败。换场夹具传入带 `..` 的路径，触发 `PathOutsideRoot`。夹具改用 `Project::open` 返回的规范根后 2 通过。覆盖绝对动作帧、包根 Mixer、切换帧 800、两种快照策略及切换后的 4,800 帧正零。 |
| `crew-build -- python -B scripts/check-arch.py` | 0 | 26 个 crate，58 条软门限警告。 |
| `git diff --check 075a70c..HEAD` | 0 | 合入差异空白检查通过。夹具及本回执在提交前另做暂存区检查。 |
| `python -B scripts/verify-audio-mixer-low-pass.py plan --case LP-06-step --out <证据目录>/LP-06-step.json` | 0 | 550 帧校准偏移，10 条动作。SHA-256 `0376886264612e1808ba5e24659c7187e51988db3d9af4cb1d8d89d57ac4526e`，与回放子单一致。 |

## 复用的子单实测

归档、Cook 和 DSP 的源文件与子提交一致。Editor 作者入口与 LP-07 探针也保持一致，其回执使用相同的归档和 DSP 接口。

- `cargo test --locked -q -p me-project --test audio_mixer` 退出 0，4 通过。覆盖缺文件、v1/v2 兼容、v3 保存、写保护和非法配置。
- `cargo test --locked -q -p me-cli --test audio_cook audio_mixer_` 退出 0，2 通过。合法包与源文件字节及 SHA-256 相同，缺文件保持缺失。19 种坏配置共 76 次预检退出 3，Windows 现有包文件集合和指纹不变，Windows、Web、Android 新目标路径未创建。
- `cargo test --locked --offline -q -p me-audio --lib mixer_ -- --nocapture` 退出 0，28 通过。覆盖 240 帧平滑、打断、逐位旁路、快照与混响共存、Solo、暂停单步及会话清理。低通在分组汇流后、混响和推子前运行。
- `cargo run -q -p me-editor -- --nographics --verify-audio-mixer tmp/docs-artifacts/subtask_84f8a376/debug --capture-audio-mixer-frames` 退出 0，13 通过。含 LP-07 作者事务、Play/Stop 恢复、RV-07 回归和 560/300/200 px 离屏探针。200 px 正反 Tab 均可滚入对应焦点。

## 证据与待批次验证

原件位于主工作区 `G:/work/github/MEgine/tmp/docs-artifacts/`。本次 Player 日志在 `task_62e00be3/player-sample-tests.log` 与 `task_62e00be3/player-sample-tests-retry.log`，复跑 SHA-256 为 `dfe1c1e9ef49d0c85080d064ea7eab155a025dd073e1b7b91a1847200d41c012`。已核对 `subtask_4cf4873c/mixer-tests-final.log` 及 `subtask_84f8a376/debug/audio-mixer-editor.json` 的实物指纹。作者报告 SHA-256 为 `6cdb5791abebced4d7f6c4067e1ffaa484fa2f14b8b530d0d2cc2044c29b89fa`，同目录保留保存样本和离屏帧。

`task_34eaa4ae` 负责按主规格 §5 通过 candidate-validation 冻结同一提交的 Editor、Player 和 CLI。使用 [真值工具](../../scripts/verify-audio-mixer-low-pass.py) 和双端回执中的命令执行 LP-01～08，记录包根 Mixer 的字节指纹、隔离包 PCM、旧版作者文件保真及 Editor/Player 换场和重启。以同一冻结 Editor 的 LP-07 离屏产物交 `task_9a16a340` 检查 LP-UE-01～04。共享 Release 双端 PCM、隔离 Windows 包启动和冻结候选视觉签收均待批次验证。
