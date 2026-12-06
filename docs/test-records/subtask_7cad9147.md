# ET-06 作者同名替换与双端回放

- 作者入口与 Inspector 回放在 `crates/me-editor/src/headless_canvas/event_trigger.rs`、`crates/me-editor/src/headless_canvas_event_trigger_authoring.rs`。固定项目支持默认 ET-06-authoring、项目相对场景和绝对 RON 副本路径。无项目模式生成独立夹具。三个场景及绑定结论写入 `inspector-authoring.json`。
- 共享动作在 `crates/me-ui-bridge/src/canvas_event_trigger_replay.rs`，由 Editor Game 和 `crates/me-player/src/headless_capture/event_trigger.rs` 接续当前会话。`scripts/canvas-event-trigger/host_input.py` 将 ET-06-missing 的第 4 步翻译为下方动作。

## 交接给 task_53496679

在 `steps[4]` 使用下方 JSON。选择场景记录 201 的槽 1 作为同路径资产来源，确认槽 3 已删除，再按正式槽分配规则追加。步号保持为 0–6，第一次和第二次点击释放分别在第 3、6 步。两端复用同一个会话，预期两次各成功调用 S1 一次，S3 与新槽调用数均为零。

```json
{"action":"attach_replacement_slot","target_id":201,"missing_slot_id":3,"same_asset_as_slot_id":1}
```

## 定向验证

- `python scripts/canvas-event-trigger/host_input.py ../task_53496679/scripts/canvas-event-trigger/scenarios.json ET-06-missing --out tmp/docs-artifacts/subtask_7cad9147/ET-06-missing.json` 退出码 `0`，第 4 步与上方 JSON 一致。
- 原始证据目录为 `tmp/docs-artifacts/subtask_7cad9147/`。生产 Cook、历史归档及跨用例回归留待 QA 批次。
