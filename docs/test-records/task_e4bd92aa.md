# task_e4bd92aa Canvas 脚本同级排序

## 变更范围

- 契约见 `docs/designs/canvas-script-sibling-order.md` §2～4。
- `crates/me-script/src/canvas_sibling_order.rs`、`host_api/`、`host_api.js`、`sdk_behavior.d.ts` 接入 QuickJS、Web 和行为 SDK。读当前回调入口快照。成功回调按调用顺序提交。按直接父组复用现有层级排序键。
- `crates/me-scene/src/script_host.rs` 识别 Canvas 根。`crates/me-script/src/session.rs` 在结束 Play 时清除运行期排序版本。
- `crates/me-ui-bridge/src/canvas_{input,pointer,drag_input,nav_input}.rs` 重建绘制与命中共用的 Canvas 帧，保留有效捕获并用当前帧判断抬起命中。
- `crates/me-ui-bridge/examples/canvas_sibling_order_*` 提供双后端夹具和 Player 检查点。`scripts/replay-canvas-sibling-order-web.mjs` 驱动 WebJsVm。`crates/me-editor/src/headless_canvas/sibling_order.rs` 验证 Editor Play／Stop。

## 复跑命令

以下命令在仓库根目录运行。Web 需要 `wasm32-unknown-unknown` 和与 `Cargo.lock` 匹配的 `wasm-bindgen` CLI 0.2.130。使用受管共享缓存。

```powershell
git diff --check b1e89d666765ef912f3172e5603a7d4d9abc449d^ HEAD
git diff --name-only b1e89d666765ef912f3172e5603a7d4d9abc449d^ HEAD -- '*.rs' | ForEach-Object {
    rustfmt --emit stdout --config skip_children=true --edition 2024 $_ | Out-Null
    if ($LASTEXITCODE -ne 0) { throw "Rust syntax check failed for $_" }
}
node --check crates/me-ui-bridge/examples/canvas_sibling_order.mjs
node --check scripts/replay-canvas-sibling-order-web.mjs
cargo check -p me-ui-bridge --message-format=short
cargo check --locked -p me-editor -p me-player --message-format=short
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

## 定向检查结果

| 检查 | 实际结果 |
| --- | --- |
| `git diff --check` | 退出 `0` |
| `rustfmt --emit stdout --config skip_children=true --edition 2024 <修改的 Rust 文件>` | 16 个文件通过语法解析，退出 `0` |
| `node --check <两个新增的 .mjs 文件>` | 两个文件均退出 `0` |
| Node 加载 `crates/me-script/src/host_api.js` 并检查 SDK 声明 | 两个方法仅在 `ctx` 上发布。转发保留回调令牌、目标和值。退出 `0` |
| `cargo check -p me-ui-bridge --message-format=short` | 退出 `0`。`canvas_virtual_list_script.rs` 有一条未使用导入告警 |
| `cargo run -q --locked -p me-ui-bridge --example canvas_sibling_order_replay` | 首轮编译退出 `1`，已改用 `non_send_mut`。下一轮到达 CSO-09 后退出 `101`，夹具已改为显式复用实体槽位。随后队列复跑引用了旧的 `me-script` 产物，因 `E0407` 退出 `1` |
| `cargo build -q --locked -p me-ui-bridge --example canvas_sibling_order_replay --target wasm32-unknown-unknown` | 修正版退出 `0`。旧版绑定生成退出 `0`，随后 Node 回放在 CSO-09 实体索引断言处退出 `1`。修正版绑定和回放待回执 |
| `cargo test -q --locked -p me-script canvas_sibling_order_drops_removed_or_reparented_targets_and_reclamps_remaining_writes` | 退出 `0`。CSO-13 通过 1 项，失败 0 项 |
| `cargo check --locked -p me-editor -p me-player --message-format=short` | 退出 `0` |
| QuickJS 夹具导出 `--write-project` | 退出 `0`。场景、脚本和 Player 输入文件写入 `tmp/docs-artifacts/task_e4bd92aa/project/` |
| Player 离屏 `--headless-capture` | 退出 `0`。CSO-01、06、02 通过。`(80,80)` 的 GPU 像素依次为蓝、红、红。A/B 的累计 Click 次数依次为 `0/1`、`0/1`、`1/1` |

## 待批次验证与风险

- QuickJS、Web 各回放 CSO-01～12，每端检查 49 个绘制流像素采样。CSO-13 验证提交时删除、换父和重新钳制。
- Editor 检查 CSO-08 的父引用、稀疏键、Undo／Redo 历史、dirty、场景散列和重新 Play 的 Click。
- 重点风险为同一宿主帧中的连续输入、布局驱动的槽位计算及 Stop 后旧捕获的清理。证据目录为 `tmp/docs-artifacts/task_e4bd92aa/`。
- Player 离屏产物为 `tmp/docs-artifacts/task_e4bd92aa/player.png`（320×200，SHA-256 `e283202e8c89d8df54818202c6d0e50e7a6e1299f1191cfae4aecdb17114509a`）。生成场景缺少可选导入 sidecar，Player 记录 `SceneMetaMissing` 后完成所有检查点。
- 共享目标目录若报告 `ScriptHostAdapter::is_canvas` 缺失，在持有受管队列票据的 PowerShell 脚本中刷新本任务改动源码的修改时间，再顺序运行定向命令。该操作保留共享增量缓存。本机复跑脚本为 `tmp/docs-artifacts/task_e4bd92aa/replay-managed.ps1`。
