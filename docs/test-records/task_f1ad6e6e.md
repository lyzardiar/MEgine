# task_f1ad6e6e｜共享 Release 验收进度

- 基线：`4dbf631a9a5afe836a0b227f6a5bfc8f9853eb14`，`git ls-remote origin refs/heads/rewrite/v2` 退出 0，远端 SHA 相同。三项前置 `67bfd72`、`5ce8edf`、`109458c` 的 `git merge-base --is-ancestor <sha> HEAD` 均退出 0。
- 查验 `G:/work/github/MEgine/tmp/shared-release-candidates/`：无 `4dbf631` 清单；对仓库可识别的候选逐一比较 `Cargo.toml Cargo.lock crates .cargo`，均有超过五处路径差异，不能认定源码等价。目标配置：Windows x64 Release，Editor、Player、CLI。
- `cargo build --release -q -p me-editor -p me-player -p me-cli` 进入受管队列，等待期间未开始本次构建；最终人为中止，退出 1。没有产出本候选的二进制、SHA-256 或 candidate.json。重新执行相同命令并冻结产物后继续验收。
- `python scripts/verify-animator-override-layer.py --prepare tmp/docs-artifacts/task_f1ad6e6e/replay-project` 退出 0。仅生成隔离夹具，不代表 Animator 功能通过。
- 未执行：ECHO、CMP、AOL 候选双端 PCM 与差异回执、低通／混响顺序、v4 到 v5、隔离 Cooked Player 首抽头、Web／Android 发布、Animator 权重与事件及旧档双端回放；三项离屏走查。无本候选功能通过或失败判定。
- 后续入口：冻结 Editor 执行 `--nographics --verify-audio-mixer tmp/docs-artifacts/task_f1ad6e6e/mixer --capture-audio-mixer-frames`，其中含 Echo 与 Compressor；Animator 双端命令和核对见 `docs/test-records/task_909a981f.md` 的待批次验证。原始夹具路径 `tmp/docs-artifacts/task_f1ad6e6e/replay-project/`。
- 风险：共享队列耗时及未完成候选验证；现有上游结果不能替代本基线结果。
