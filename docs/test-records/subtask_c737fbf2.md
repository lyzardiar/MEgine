# subtask_c737fbf2 · 2D 拖尾 Game 离屏入口与 Play 生命周期

## 变更与范围

- `crates/me-editor/src/main.rs`、`crates/me-editor/src/headless_trail_renderer_2d.rs` 接入 `--verify-trail-renderer-2d <out>`。TR-01～07 复用 Player 的夹具和报告驱动，走 Editor Game 抽取、离屏 Draw 捕获与 Frame Debugger 回放。
- `crates/me-editor/src/scene_ops.rs` 在 Play 和 Stop 的现有快照边界创建、清理拖尾历史。`crates/me-editor/src/headless_trail_renderer_2d/lifecycle.rs` 回放 TR-08，检查暂停三帧的时钟、样本和像素、单步 s3、Stop 当帧恢复、作者撤销栈、运行期字段生效时序和重新播种。
- `crates/me-render/src/trail_2d.rs` 提供固定步时钟的只读观测。`crates/me-scene/src/trail_evidence.rs` 提供共用 TR-01 夹具、帧写出和 TR-07 自动暂停／解冻钩子。`scripts/verify-trail-renderer-2d.py` 识别新增的 Editor 专属画面。

## 已执行

- `cargo check -q -p me-editor --message-format=short` 退出 `0`。首轮类型检查发现 TR-08 帧表借用冲突，修复后复跑通过。仍有 `polygon_vertices.rs` 的既有未读字段警告。
- `python scripts/test-verify-trail-renderer-2d.py` 退出 `0`，15 项通过。`git diff --check` 退出 `0`。
- 在任务工作树运行冻结候选 `7fa61fc` 的 `me-player.exe --verify-trail-renderer-2d tmp/docs-artifacts/trail-renderer-2d/player-subtask_c737fbf2`，退出 `0`，写出 17 个用例。`report.json` 的 SHA-256 为 `9498107d8f19cd829c869c638a28857afc746fdb2f42260200ad99553e6f12fc`。
- `cargo run -q -p me-editor -- --verify-trail-renderer-2d tmp/docs-artifacts/trail-renderer-2d/editor-subtask_c737fbf2` 最终退出 `0`，写出 17 个用例。TR-08 的 7 项生命周期断言通过。首跑的共享 Debug 产物缺少新时钟接口，刷新本任务的 `crates/me-render/src/trail_2d.rs`、`crates/me-scene/src/trail_evidence.rs` 文件时间戳后以原命令复跑通过。Editor `report.json` 的 SHA-256 为 `26c766a0809cd3241b605a3ab1c40b2ed627a073d273ea6bceae75f870c4dbea`。
- 用 Python JSON 与 Pillow 直接对照两份实测报告的 TR-01～07 及子案。比较 `steps`、`draws`、`probes`，按每份报告的相对路径校验 PNG SHA-256 并逐通道比较解码后的 RGBA。16 个共享用例的 63 个固定步和 67 张色靶全部一致，最大像素通道差为 `0`。
- `python scripts/verify-trail-renderer-2d.py --editor tmp/docs-artifacts/trail-renderer-2d/editor-subtask_c737fbf2/report.json --player tmp/docs-artifacts/trail-renderer-2d/player-subtask_c737fbf2/report.json --output tmp/docs-artifacts/trail-renderer-2d/editor-subtask_c737fbf2/comparator.json` 退出 `1`，19 个用例存在比较器差异。将同一份 Player 报告同时传入两端可复现，其中 `Player/` 有 62 条差异，包括 Draw 来源预期 `id`／`kind` 而实际为 `object`／`type`，以及子案和归档证据命名差异。对照输出在 Player 报告同目录的 `comparator-schema-control.json`。

## 批次范围

- 合流后向统一入口传入 `Some(authoring::run)`，将该子单返回的 `EvidenceCase.checks` 并入 TR-08。作者操作、旧档的像素／真实 Draw 对照、比较器真实报告契约及同一候选的双端 Release 比对进入集成验证。
