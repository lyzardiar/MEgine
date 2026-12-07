# Canvas EventTrigger 合入验证

任务 `task_9ef8e5c7`，按 `docs/designs/canvas-event-trigger-round3.md` §1～5 实施。平台合入五个子提交，祖先校验均退出 `0`。

## 变更范围

- 场景与事务 `470cec243af2cd3f5069a79d50790ba93ca451ae`。`crates/me-scene/src/canvas_event_trigger.rs`、`format/`、`canvas_transaction.rs` 和 `transaction/` 保存有序监听及稳定身份。新归档使用 MSCENE66，旧文档缺字段时无 EventTrigger。
- 脚本 `c50fd7adbecafe8c4877a07e23578d6a105bf660`。`crates/me-script/src/canvas_trigger.rs` 逐行重验接收槽及实例方法，用现有会话调用与故障隔离报告尝试、成功、跳过和失败原因。
- 路由 `32cf7aae4b223151c11f94049d5f8b6f7df9714b`。`crates/me-ui-bridge/src/canvas_event_trigger.rs`、`canvas_pointer.rs` 和 `canvas_focus.rs` 复用即时命中、控件消费与焦点状态机。内建动作提交后按 Exit、Enter、Lost、Gained、Click 派发，普通节点的指针焦点不加入导航候选。
- Inspector `e4ef3ed0`。`crates/me-editor/src/inspector_event_trigger.rs`、`inspector_event_trigger/actions.rs` 和 `headless_canvas_event_trigger_authoring.rs` 覆盖可撤销绑定编辑及离屏作者验证。父任务把完整 ET-06 作者事务验证接到候选 CLI，保留基于指定场景的宽栏和 200 px 状态走查。
- 宿主 `ee50cf38403c4e76bf94a1728540e040f6d56132`。`crates/me-editor/src/game_input.rs`、`headless_canvas/event_trigger.rs`、`crates/me-player/src/canvas.rs`、`headless_capture/event_trigger.rs` 和 `crates/me-ui-bridge/src/canvas_event_trigger_replay.rs` 接通生产输入、会话边界与 JSONL 报告。独立 `.route.jsonl` 记录命中和取消，`.host.jsonl` 记录宿主状态及诊断。

## 定向验证

- `cargo check -p me-editor -p me-player --message-format=short` 在首个合入版本 `ba0c73a` 及接通 ET-06 作者 CLI 后均退出 `0`，两端和共享路由通过类型检查。复用主工作区的 `target/`。
- 父任务改动的三个 Rust 文件分别经 `rustfmt --emit stdout --config skip_children=true --edition 2024 <file>` 语法解析，退出均为 `0`。暂存区 `git diff --cached --check` 退出 `0`。
- `cargo test -q -p me-ui-bridge --test canvas_event_trigger event_trigger_committed_route` 首次退出 `1`，报 `E0432`。当前 `me-script/src/lib.rs` 已导出对应接口，测试编译命中了旧分支的共享依赖产物。刷新相关源码时间戳以触发 Cargo 重检，源码内容及共享缓存均保留。
- 同命令重试退出 `1`。编译 `once_cell` 时，共享 `target/debug/build/once_cell/ce18c498a89d5606/out` 缺失，写入依赖文件报 Windows `os error 3`。两次均未运行测试。复用 `docs/test-records/subtask_4026f47f.md` 的通过回执（同命令退出 `0`，1 通过），其断言核对普通节点五类事件、ET-01～05 及 ET-08 的顺序和计数，以及 ET-07 的共享状态清理。合入树中的该测试文件与分片提交一致。生产双端门控和对账留待固定候选验证。
- 对 `task_53496679` 的 `28cde3bacee1e6cf27fb8d600af11624c60c5f9a` 输入清单逐例执行 `scripts/canvas-event-trigger/host_input.py` 的转换。26 项保留原步数，2 项作者操作按预期拒绝。ET-04 保留连续 Release／Enter 边沿，ET-07 保留两次 Play，ET-08 两项布局编辑同一步。脚本断言退出 `0`。样例命令 `python -B scripts/canvas-event-trigger/host_input.py <scenarios.json> ET-08 --b-mask BMask --out tmp/docs-artifacts/task_9ef8e5c7/ET-08.json`，退出 `0`，输出 SHA-256 `cc0a132ac191907d2f5610ec376264cf28fb2cc94a2198f69e2e5a4ace6a7d01`。
- 归档及作者验证复用分片实测。`cargo test -q -p me-scene --lib --test canvas_event_trigger_archive canvas_event_trigger` 退出 `0`（4 通过）。`cargo test -q -p me-editor --bin me-editor canvas_event_trigger_inspector_offscreen -- --ignored --nocapture` 退出 `0`（1 通过）。核对旧 RON、MSCENE61、MSCENE65、绑定缺失／槽撤销和保存重开，以及真实 Inspector 操作、宽栏／200 px 的可用与缺失状态。作者证据位置为分片 `tmp/docs-artifacts/subtask_2e8badf5/inspector-authoring.json`，SHA-256 `374c7e260f39021df773d4912fc682cf7aac9c1f5f8896e78ef906c2baf3600c`。对应回执见 `docs/test-records/subtask_d53af1e3.md` 和 `subtask_2e8badf5.md`。
- `cargo test -p me-script --lib canvas_trigger_ -q` 分片实测退出 `0`（2 通过）。覆盖逐行槽失效、方法抛错和继续调用，以及事件数据。对应回执见 `docs/test-records/subtask_6afcc4e8.md`。

## 候选接续

以下命令用同一候选的二进制。`$project`、`$scene`、`$input` 来自 `task_53496679` 对应用例，`$out` 指向 `tmp/docs-artifacts/<QA 任务 ID>`。

```powershell
me-editor.exe --nographics --verify-canvas-event-trigger --project $project --scene $scene --canvas-event-script $input --canvas-event-trigger-report "$out/editor.jsonl"
me-player.exe --project $project --scene $scene --width 320 --height 180 --canvas-event-script $input --headless-capture "$out/player.png" --canvas-event-trigger-report "$out/player.jsonl"
me-editor.exe --nographics --verify-canvas-event-trigger-authoring "$out/author"
me-editor.exe --nographics --verify-canvas-event-trigger-authoring "$out/inspector" --project $project --scene $scene --valid-entity $validEntity --missing-entity $missingEntity
```

`task_02ea7c1c` 负责从含实现和夹具的同一 SHA 冻结 Release、执行生产 Cook 并逐端对比独立真值，再比较两端顺序与计数。待实测包括 ET-06 Cook 后绑定语义、ET-07 宿主门控与 Stop 快照恢复，以及现有按钮、ScrollRect、Canvas 遮罩和脚本槽回归。视觉走查由 `task_5b2ac90d` 使用同版候选执行。源代码输入转换与共享运行时验证各自只覆盖所在层。
