# task_cdb5abd1 Canvas 脚本坐标转换

## 变更范围

- `crates/me-ui-bridge/src/canvas.rs`、`canvas_input.rs`、`canvas_projection.rs` 发布主 Game 视口的布局快照。查询使用像素对齐前的节点逆矩阵，复用屏幕映射和相机射线。
- `crates/me-script/src/canvas_coordinates.rs`、`lib.rs`、`session.rs`、`host_api/staging.rs` 接入回调快照与场景失效。 `host_api/dispatch.rs`、`host_api/web_dispatch.rs`、`host_api.js` 和 `sdk_behavior.d.ts` 提供双端只读 API。
- `crates/me-player/src/canvas.rs`、`headless_screen_reader.rs` 和 `crates/me-web-player/src/runner.rs`、`runner/frame.rs` 接入视口失效。Web 在派发指针事件前撤销旧快照，`runner/hooks.rs` 按画布客户矩形和 backing 尺寸换算指针坐标。
- `crates/me-ui-bridge/tests/canvas_script_coordinates.rs` 和 `tests/fixtures/canvas_script_coordinates.js` 提供同一套 QuickJS 和 Web WASM 回放。夹具覆盖 CSC-01 至 CSC-15，使用规格表中的固定输入、局部坐标和包含值。

## 本次快速检查

- `git diff --check` 退出 0。
- `node --check crates/me-script/src/host_api.js` 退出 0。用 Node 的 `new Function` 解析回放 JS 对象表达式，退出 0。
- 以 Node 执行共享 `host_api.js` 工厂，连接记录调用参数的替身宿主。5 个调用验证了 `ME` 和 `ctx` 的令牌、坐标转发、结果冻结及非法数组回退，退出 0。
- `rustfmt --edition 2024 --config skip_children=true --emit stdout crates/me-script/src/canvas_coordinates.rs crates/me-ui-bridge/tests/canvas_script_coordinates.rs` 退出 0。命令只解析，未改写文件。
- `cargo check -p me-ui-bridge --message-format=short` 退出 0，编译用时 1 分 22 秒。报告 `canvas_virtual_list_script.rs:2` 的既有未使用导入警告。
- `cargo test -q -p me-ui-bridge --test canvas_script_coordinates` 首轮编译完成，回放退出 1。第 0 阶段的提交标记保持为 `0.0`，排查确认夹具使用了 `onClick`，而宿主派发 `onCanvasClick`。已修正夹具并按同一命令提交复测。末次检查时复测仍在等待共享构建队列，尚无退出码。

## 复测入口

QuickJS 使用 `cargo test -q -p me-ui-bridge --test canvas_script_coordinates`。成功时输出 45 个回调阶段均通过。每阶段验证脚本写入已提交，失败时打印阶段号或 CSC 用例号。两档分别验证射线失败、矩形外坐标和布局版本变更。额外重建旧视口一次，验证其不能覆盖已撤销的发布。

Web 在批次中使用同一 Rust 测试目标和 JS 夹具，通过实际的 `WebJsVm`、预链接模块和 `web_dispatch.rs` 在 Node WASM 宿主执行。使用共享 Cargo 缓存及对应 `Cargo.lock` 的 wasm-bindgen CLI 0.2.130。

```powershell
$out = 'tmp/docs-artifacts/task_cdb5abd1/web'
New-Item -ItemType Directory -Force $out | Out-Null
$cargoLog = cargo test -p me-ui-bridge --test canvas_script_coordinates --target wasm32-unknown-unknown --no-run --message-format=json
$compileExit = $LASTEXITCODE
if ($compileExit -ne 0) { throw "WASM compile exit=$compileExit" }
$wasm = $cargoLog | Where-Object { $_ -like '{*' } | ConvertFrom-Json | Where-Object {
    $_.reason -eq 'compiler-artifact' -and $_.target.name -eq 'canvas_script_coordinates'
} | Select-Object -Last 1 -ExpandProperty executable
$bindgen = if ($env:ME_WASM_BINDGEN_BIN) { $env:ME_WASM_BINDGEN_BIN } else { 'wasm-bindgen' }
crew-build -- $bindgen --target nodejs --out-dir $out --out-name canvas_script_coordinates $wasm
if ($LASTEXITCODE -ne 0) { throw "wasm-bindgen exit=$LASTEXITCODE" }
node -e 'require("./tmp/docs-artifacts/task_cdb5abd1/web/canvas_script_coordinates.js").run_canvas_script_coordinates(); console.log("Web CSC-01..15: 45 callback phases passed")'
$replayExit = $LASTEXITCODE
Write-Output "Web replay exit=$replayExit"
if ($replayExit -ne 0) { throw "Web replay failed" }
```

## 批次验证

- Web WASM 回放和播放器集成待批次执行。Web 回放使用合成布局，无需窗口或 GPU。本机 PATH 未找到匹配项目锁定版本的 `wasm-bindgen`，执行回放时需通过 PATH 或 `ME_WASM_BINDGEN_BIN` 提供。播放器集成另核对实际 Game 视口、浏览器 CSS 与 backing 尺寸变化时的输入坐标。
- 产物目录为 `tmp/docs-artifacts/task_cdb5abd1/`。本次快速检查只产生控制台输出。
