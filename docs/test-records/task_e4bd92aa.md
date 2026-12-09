# task_e4bd92aa Canvas 脚本同级排序

## 变更范围

- `crates/me-script/src/canvas_sibling_order.rs`、`host_api/`、`host_api.js`、`sdk_behavior.d.ts` 接入 QuickJS、Web 和行为 SDK。读当前回调入口快照。成功回调按调用顺序提交。按直接父组复用现有层级排序键。
- `crates/me-scene/src/script_host.rs` 识别 Canvas 根。`crates/me-script/src/session.rs` 在结束 Play 时清除运行期排序版本。
- `crates/me-ui-bridge/src/canvas_{input,pointer,drag_input,nav_input}.rs` 重建绘制与命中共用的 Canvas 帧，保留有效捕获并用当前帧判断抬起命中。
- `crates/me-ui-bridge/examples/canvas_sibling_order_*` 提供双后端夹具和 Player 检查点。`scripts/replay-canvas-sibling-order-web.mjs` 驱动 WebJsVm。`crates/me-editor/src/headless_canvas/sibling_order.rs` 验证 Editor Play／Stop。

## 复跑命令

以下命令在仓库根目录运行。Web 需要 `wasm32-unknown-unknown` 和与 `Cargo.lock` 匹配的 `wasm-bindgen` CLI 0.2.130。使用受管共享缓存。

```powershell
cargo check --locked -p me-ui-bridge -p me-editor -p me-player --message-format=short
cargo run -q --locked -p me-ui-bridge --example canvas_sibling_order_replay
cargo test -q --locked -p me-script canvas_sibling_order_drops_removed_or_reparented_targets_and_reclamps_remaining_writes
cargo build -q --locked -p me-ui-bridge --example canvas_sibling_order_replay --target wasm32-unknown-unknown
$out = 'tmp/docs-artifacts/task_e4bd92aa'
$wasm = Join-Path $env:AGENTCREW_SHARED_CARGO_TARGET_DIR 'wasm32-unknown-unknown/debug/examples/canvas_sibling_order_replay.wasm'
$bindgen = Join-Path $env:AGENTCREW_SHARED_CARGO_TARGET_DIR 'wasm32-unknown-unknown/tools/wasm-bindgen-0.2.130/wasm-bindgen.exe'
crew-build -- $bindgen $wasm --target nodejs --out-dir "$out/web"
node scripts/replay-canvas-sibling-order-web.mjs "$out/web/canvas_sibling_order_replay.js"
$fixture = "$out/project"
cargo run -q --locked -p me-ui-bridge --example canvas_sibling_order_replay -- --write-project $fixture
cargo run -q --locked -p me-player -- --project $fixture --headless-capture "$out/player.png" --width 320 --height 200 --frames 0 --canvas-event-script "$fixture/player-replay.ron"
cargo run -q --locked -p me-editor -- --nographics --verify-canvas-sibling-order $fixture
```

## 本次快速检查

| 检查 | 实际结果 |
| --- | --- |
| `git diff --check` | 退出 `0` |
| `rustfmt --emit stdout --config skip_children=true --edition 2024 <修改的 Rust 文件>` | 16 个文件通过语法解析，退出 `0` |
| `node --check <两个新增的 .mjs 文件>` | 两个文件均退出 `0` |
| Node 加载 `crates/me-script/src/host_api.js` 并检查 SDK 声明 | 两个方法仅在 `ctx` 上发布。转发保留回调令牌、目标和值。退出 `0` |
| 受管 Cargo 与无头回放 | 排队中，尚无运行结果或退出码 |

## 待批次验证与风险

- QuickJS、Web 各回放 CSO-01～12，每端检查 49 个绘制流像素采样。CSO-13 验证提交时删除、换父和重新钳制。
- Player 离屏检查 CSO-01、06、02 的像素与 Click 次数。Editor 检查 CSO-08 的父引用、稀疏键、Undo／Redo 历史、dirty、场景散列和重新 Play 的 Click。
- 重点风险为同一宿主帧中的连续输入、布局驱动的槽位计算及 Stop 后旧捕获的清理。证据目录为 `tmp/docs-artifacts/task_e4bd92aa/`。
