# ET-06 作者同名替换与双端回放

- 作者入口与 Inspector 回放在 `crates/me-editor/src/headless_canvas/event_trigger.rs`、`crates/me-editor/src/headless_canvas_event_trigger_authoring.rs`。固定项目支持默认 ET-06-authoring、项目相对场景和绝对 RON 副本路径。无项目模式生成独立夹具。三个场景及绑定结论写入 `inspector-authoring.json`。
- 共享动作在 `crates/me-ui-bridge/src/canvas_event_trigger_replay.rs`，由 Editor Game 和 `crates/me-player/src/headless_capture/event_trigger.rs` 接续当前会话。`scripts/canvas-event-trigger/host_input.py` 将 ET-06-missing 的第 4 步翻译为下方动作。

## 交接给 task_53496679

在 `steps[4]` 使用下方 JSON。选择场景记录 201 的槽 1 作为同路径资产来源，确认槽 3 已删除，再按正式槽分配规则追加。步号保持为 0–6，第一次和第二次点击释放分别在第 3、6 步。两端复用同一个会话，预期两次各成功调用 S1 一次，S3 与新槽调用数均为零。

```json
{"action":"attach_replacement_slot","target_id":201,"missing_slot_id":3,"same_asset_as_slot_id":1}
```

## 定向验证

- `python scripts/canvas-event-trigger/host_input.py ../task_53496679/scripts/canvas-event-trigger/scenarios.json ET-06-missing --out tmp/docs-artifacts/subtask_7cad9147/ET-06-missing.json` 退出码 `0`，第 4 步与上方 JSON 一致。回放 JSON 的 SHA-256 为 `3508cdddd0e1e2d79850dd08369e904026a49e7146a0eff273c82c0caba3860c`。
- `cargo check -p me-editor --message-format=short` 和 `cargo check -p me-player --message-format=short` 均退出 `0`，包含共享回放 crate 的类型检查。
- 首次 `cargo run -q -p me-editor -- --nographics --verify-canvas-event-trigger-authoring "$out/fixed" --project ../subtask_89821fa1/assets/canvas-event-trigger` 退出码 `101`。共享 `target/debug/build/memchr` 中的依赖输出目录在编译阶段缺失。日志为 `author-fixed.log`。夹具工作树已由平台回收，重试从上游提交 `86fe3f8` 提取固定输入。
- 固定夹具重试、绝对路径临时 RON 副本、无项目模式均退出 `0`。分别生成 `fixed/inspector-authoring.json`、`copy/inspector-authoring.json`、`standalone/inspector-authoring.json`。固定夹具报告 SHA-256 为 `44375e0fce365db5231116adf85b822a10c412dff38d1cad254ceaf2c6ce5cfa`。源夹具前后 SHA-256 均为 `5c7a8206cb6156e5713a85a1d677971aa1fb6e792801f0f3d1fb6c1b73e58ea8`。
- 固定夹具重开顺序为 `3,1`，旧行仍指向 `201 / 3 / onPointerClick`。同路径新槽 ID 为 `46`，替换场景重开后旧行仍显示 `Missing slot`。三份场景位于 `fixed/project/assets/`，依次为 `ET-06.mscene.ron`、`ET-06-missing.mscene.ron`、`ET-06-replaced.mscene.ron`。
- Editor 同会话回放退出 `0`。成功序列为 `A.E, A.G, S1, S1`。第 3、6 步各成功调用槽 1 一次，槽 3 两次均因 `SlotMissing` 跳过。宿主仅在第 3 步记录一条缺失诊断，第 4 步保持 A 的焦点及 Game 输入捕获。`editor.jsonl` SHA-256 为 `3aed2a0897cc152bc250679041f1a7e195b1022c3368bea2a0562d6aa445760d`。
- Editor 重放保存版退出 `0`，单次点击的成功槽序列为 `3,1`，见 `editor-saved.jsonl`。
- Player 使用同一份缺失场景和七步回放 JSON，无头运行退出 `0`。两端成功回调、槽 3 跳过步号、第 4 步焦点和会话诊断计数的断言退出 `0`。第 4 步无成功回调且焦点仍为 A，第 6 步仅 S1 命中，两端各只有一条缺失诊断。`player.jsonl` 与 `editor.jsonl` SHA-256 相同。逐步状态及离屏产物见 `player.host.jsonl`、`player.route.jsonl`、`player.png`。
- 原始证据目录为 `tmp/docs-artifacts/subtask_7cad9147/`。生产 Cook、历史归档及跨用例回归留待 QA 批次。

```powershell
$out = 'tmp/docs-artifacts/subtask_7cad9147'
$fixture = "$out/fixture-86fe3f8/assets/canvas-event-trigger"
git archive --format=zip --output="$out/fixture-86fe3f8.zip" 86fe3f8 assets/canvas-event-trigger
Expand-Archive -LiteralPath "$out/fixture-86fe3f8.zip" -DestinationPath "$out/fixture-86fe3f8" -Force
cargo run -q -p me-editor -- --nographics --verify-canvas-event-trigger-authoring "$out/fixed" --project $fixture
cargo run -q -p me-editor -- --nographics --verify-canvas-event-trigger-authoring "$out/standalone"
Copy-Item "$fixture/assets/scenes/ET-06-authoring.mscene.ron" "$out/authoring-copy.mscene.ron"
$sceneCopy = (Resolve-Path "$out/authoring-copy.mscene.ron").Path
cargo run -q -p me-editor -- --nographics --verify-canvas-event-trigger-authoring "$out/copy" --project $fixture --scene $sceneCopy
cargo run -q -p me-editor -- --nographics --verify-canvas-event-trigger --project "$out/fixed/project" --scene assets/ET-06-missing.mscene.ron --canvas-event-script "$out/ET-06-missing.json" --canvas-event-trigger-report "$out/editor.jsonl"
python scripts/canvas-event-trigger/host_input.py ../task_53496679/scripts/canvas-event-trigger/scenarios.json ET-06-saved --out "$out/ET-06-saved.json"
cargo run -q -p me-editor -- --nographics --verify-canvas-event-trigger --project "$out/fixed/project" --scene assets/ET-06.mscene.ron --canvas-event-script "$out/ET-06-saved.json" --canvas-event-trigger-report "$out/editor-saved.jsonl"
cargo run -q -p me-player -- --project "$out/fixed/project" --scene assets/ET-06-missing.mscene.ron --width 320 --height 180 --canvas-event-script "$out/ET-06-missing.json" --headless-capture "$out/player.png" --canvas-event-trigger-report "$out/player.jsonl"
```
