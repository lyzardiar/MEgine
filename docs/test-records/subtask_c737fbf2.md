# subtask_c737fbf2 · 2D 拖尾 Game 离屏入口与 Play 生命周期

## 变更与范围

- `crates/me-editor/src/main.rs`、`crates/me-editor/src/headless_trail_renderer_2d.rs` 接入 `--verify-trail-renderer-2d <out>`。TR-01～07 复用 Player 的夹具和报告驱动，走 Editor Game 抽取、离屏 Draw 捕获与 Frame Debugger 回放。
- `crates/me-editor/src/scene_ops.rs` 在 Play 和 Stop 的现有快照边界创建、清理拖尾历史。`crates/me-editor/src/headless_trail_renderer_2d/lifecycle.rs` 回放 TR-08，检查暂停三帧的时钟、样本和像素、单步 s3、Stop 当帧恢复、作者撤销栈、运行期字段生效时序和重新播种。
- `crates/me-render/src/trail_2d.rs` 提供固定步时钟的只读观测。`crates/me-scene/src/trail_evidence.rs` 提供共用 TR-01 夹具、帧写出和 TR-07 自动暂停／解冻钩子。`scripts/verify-trail-renderer-2d.py` 识别新增的 Editor 专属画面。

## 已执行

- `cargo check -q -p me-editor --message-format=short` 退出 `0`。首轮类型检查发现 TR-08 帧表借用冲突，修复后复跑通过。仍有 `polygon_vertices.rs` 的既有未读字段警告。
- `python scripts/test-verify-trail-renderer-2d.py` 退出 `0`，15 项通过。`git diff --check` 退出 `0`。
- 在任务工作树运行冻结候选 `7fa61fc` 的 `me-player.exe --verify-trail-renderer-2d tmp/docs-artifacts/trail-renderer-2d/player-subtask_c737fbf2`，退出 `0`，写出 17 个用例。`report.json` 的 SHA-256 为 `9498107d8f19cd829c869c638a28857afc746fdb2f42260200ad99553e6f12fc`。

## 离屏复跑与批次范围

- `cargo run -q -p me-editor -- --verify-trail-renderer-2d tmp/docs-artifacts/trail-renderer-2d/editor-subtask_c737fbf2`。待受管队列完成后补记结果。
- 合流后向统一入口传入 `Some(authoring::run)`，将该子单返回的 `EvidenceCase.checks` 并入 TR-08。作者操作、旧档的像素／真实 Draw 对照及同一候选的双端 Release 比对进入集成验证。
