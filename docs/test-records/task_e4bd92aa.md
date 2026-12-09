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
| `cargo run -q --locked -p me-ui-bridge --example canvas_sibling_order_replay` | 退出 `0`。QuickJS 通过 CSO-01～12，含 49 个绘制流像素采样 |
| `cargo build -q --locked -p me-ui-bridge --example canvas_sibling_order_replay --target wasm32-unknown-unknown` | 退出 `0` |
| `crew-build -- $bindgen …` 和 `node scripts/replay-canvas-sibling-order-web.mjs …` | 分别退出 `0`。Web 通过同一夹具的 CSO-01～12，含 49 个绘制流像素采样 |
| `cargo test -q --locked -p me-script canvas_sibling_order_drops_removed_or_reparented_targets_and_reclamps_remaining_writes` | 退出 `0`。CSO-13 通过 1 项，失败 0 项 |
| `cargo check --locked -p me-editor -p me-player --message-format=short` | 退出 `0` |
| QuickJS 夹具导出 `--write-project` | 退出 `0`。场景、脚本和 Player 输入文件写入 `tmp/docs-artifacts/task_e4bd92aa/project/` |
| Player 离屏 `--headless-capture` | 退出 `0`。CSO-01、06、02 通过。`(80,80)` 的 GPU 像素依次为蓝、红、红。A/B 的累计 Click 次数依次为 `0/1`、`0/1`、`1/1` |
| Editor `--nographics --verify-canvas-sibling-order` | 复跑退出 `0`。CSO-08 通过。Stop 恢复稀疏键 `10/30/70`、父引用、Undo／Redo 和 dirty。场景文件 BLAKE3 保持 `f007416f36007a5b160997ecb18990251bd41b6252a352072414d72d7f42d3d1`。重新 Play 时孤立抬起无 Click，完整点击命中 B |

## 回放证据与待验证范围

- 证据目录为 `tmp/docs-artifacts/task_e4bd92aa/`。双端输出见 `quickjs.log`、`web.log`。Web 回放 Wasm 的 SHA-256 为 `6a9d1c19d9190f098f3a496458b2e12033775ae8038900375d43036c026c9f45`。
- Player 产物 `player.png` 为 320×200，SHA-256 为 `e283202e8c89d8df54818202c6d0e50e7a6e1299f1191cfae4aecdb17114509a`。生成的临时场景触发 `SceneMetaMissing` 告警，三个检查点及抓帧均完成。
- 首轮 QuickJS 编译的非 Send 资源访问方法修正为 `non_send_mut`。CSO-09 改用 `try_despawn_no_free` 和 `spawn_at` 显式复用同一实体槽位，覆盖旧代次拒绝。
- 一次 QuickJS 复跑引用共享目录的旧 `me-script` 产物，因 `E0407` 退出 `1`。本机脚本 `replay-managed.ps1` 在持有受管队列票据后刷新本任务源码修改时间，再顺序执行定向命令。
- 首轮 Editor Debug 验证在主线程栈溢出，退出 `-1073741571`（`0xC00000FD`）。复跑沿用其他 Canvas 验证入口的 8 MiB 工作线程。结果见 `editor.final.txt`。
- CSO-01～13 的定向验证已完成。整库回归按测试批次执行。
