# subtask_cfda457d · Canvas EventTrigger 宿主与无头回放

## 变更范围

- `crates/me-editor/src/game_input.rs` 和 `headless_canvas{.rs,/event_trigger.rs,/content_fit.rs,/content_fit/authoring.rs}` 接入 Game 生产指针队列、Play 生命周期和 Inspector 离屏走查。Stop 核对场景文档、稳定选中 ID、Play 前脏状态和撤销／重做栈的事务 ID 与标签。
- `crates/me-player/src/{args,canvas,headless_capture}.rs` 和 `headless_capture/event_trigger.rs` 复用 PlayerCanvas 与生产离屏会话，跨帧拒收窗口失焦后的迟到输入。
- `crates/me-ui-bridge/src/{lib,canvas_event_trigger_replay}.rs` 读取 et-route 共享记录。事件报告 `.jsonl` 包含脚本尝试、成功、跳过、内建动作与取消，`.route.jsonl` 保存路由，`.host.jsonl` 保存宿主状态和辅助诊断。
- `scripts/canvas-event-trigger/host_input.py` 从 QA 输入清单转换回放序列，保留原有逐条输入步号。输入用例预设由 QA 的源项目、场景以及 Cook 夹具提供。

## 本次检查

- `git diff --check` 通过，退出码 `0`。
- 对本单 Rust 文件执行 `rustfmt --emit stdout --config skip_children=true --edition 2024 <文件>`，语法解析退出码 `0`。命令只检查解析。
- 用 `task_53496679` 的 `scenarios.json` 逐例调用 `host_input.py` 的 `convert`，26 个可回放用例保持全部原步号，ET-08 的停用和遮罩修改共用一个步号。预期拒绝 `ET-06-authoring` 的 `AddTrigger(A)` 和 `ET-06-missing` 的 `ReplaceS3WithSameName`。范围断言退出码 `0`。
- 定向转换 `ET-07-focus-loss` 退出码 `0`，输入产物 `tmp/docs-artifacts/subtask_cfda457d/focus-loss.json` 的 SHA-256 为 `3dad0e7654f2c51223dbdf4bce4998c4a28d38f79590ce01f3f65ae368f136bf`。
- `cargo check -p me-editor -p me-player --message-format=short` 退出码 `1`。宿主分支未含 `et-route` 的共享 trace。`me-ui-bridge` 报 `E0432`，缺少 `CanvasEventTriggerRoute` 和 `CanvasEventTriggerTraceRow`，另报四条 `E0599`，缺少 `canvas_event_trigger_trace_step` 和三个 `take_canvas_event_trigger_*` 方法。共享路由合入后先复跑此命令。此次未生成运行 JSONL 或离屏图。

## 定向复跑

以下 PowerShell 命令在仓库根运行。`$inventory` 指向 QA `scenarios.json`，`$project` 和 `$scene` 指向该用例对应的项目与场景。每个用例用新进程和未修改夹具。活动失焦、首帧默认落焦、暂停、冻结和 Stop 分别替换为 `ET-07-focus-loss`、`ET-07-player-first-frame`、`ET-07-pause`、`ET-07-freeze` 和 `ET-07-editor-session`。后面三个用例走 Editor；ET-08 转换追加 `--b-mask`，值为夹具遮罩实体名。

```powershell
$out = 'tmp/docs-artifacts/subtask_cfda457d'
python scripts/canvas-event-trigger/host_input.py $inventory ET-07-focus-loss --out "$out/focus-loss.json"
cargo run -p me-editor -- --nographics --verify-canvas-event-trigger --project $project --scene $scene --canvas-event-script "$out/focus-loss.json" --canvas-event-trigger-report "$out/editor.jsonl"
cargo run -p me-player -- --project $project --scene $scene --width 320 --height 180 --canvas-event-script "$out/focus-loss.json" --headless-capture "$out/player.png" --canvas-event-trigger-report "$out/player.jsonl"
cargo run -p me-editor -- --nographics --verify-canvas-event-trigger-authoring "$out/author" --project $project --scene $scene --valid-entity $validEntity --missing-entity $missingEntity
cargo test -q -p me-player focus_lost_discards_queued_and_late_text_and_keys_but_applies_geometry
```

作者走查入口的两个实体应在 Click 第一行各自拥有 `Available` 和 `Missing` 状态。入口执行实际 Inspector 布局检查，输出 540 px 与 200 px 栏各两张离屏图。两端有序事件、路由与宿主文件存放在上述 `$out`，按 QA 独立真值逐端检查后对账。ET-06 的作者事务和同名实体／槽替换由 QA 夹具步骤执行。

冻结 Release、生产 Cook、两端运行、截图和报告指纹由 `task_02ea7c1c` 在共享实现合入后验证。
