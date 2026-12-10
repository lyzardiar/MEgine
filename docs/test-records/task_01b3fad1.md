# Canvas ScrollRect 脚本位置验证

## 变更与范围

- `crates/me-ui/src/scroll_math.rs` 和 `crates/me-ui-bridge/src/canvas_scroll*.rs` 共享滚动几何、轴约束、提交状态和滚动条变更。
- `crates/me-ui-bridge/src/canvas_script_layout.rs` 共用布局求解。普通读取与矩形快照同步发布。强刷预演已提交状态。
- `crates/me-script/src/host_api*`、`canvas_coordinates.rs` 和 `sdk_behavior.d.ts` 接入 QuickJS 和 Web WASM。写入随成功回调按序提交，并在提交时重新解析绑定。
- `crates/me-ui-bridge/tests/canvas_script_coordinates.rs` 和 `tests/fixtures/canvas_script_scroll_position.{rs,js}` 提供 CSPOS-01～10 的同源回放。
- 候选恢复基线缺失的回调内 Canvas 布局接线（`8dfb126`），并应用已有的旧版粒子迁移默认值修复（`07c6547`）。初次 `cargo check -p me-ui-bridge --message-format=short` 退出 1，失败位置是 `crates/me-scene/src/format/legacy/v14/particle_v17.rs`，编译器报缺少 `ring_buffer`。
- 首次 WASM 检查退出 101。`canvas_pixel_snap_replay` 引用了仅原生目标声明的 `image`，候选在 `crates/me-ui-bridge/src/lib.rs` 补上目标条件。WASM 回放使用已验发布校验值的 `wasm-bindgen 0.2.130`。

## 定向检查

| 命令 | 结果 |
| --- | --- |
| `git diff --check HEAD` | 退出 0 |
| `node --check crates/me-script/src/host_api.js` | 退出 0 |
| `node --check crates/me-ui-bridge/tests/fixtures/canvas_script_scroll_position.js` | 退出 0 |
| `cargo test -q -p me-ui-bridge --test canvas_virtual_list_runtime clamps_and_reconciles_shrinking_list_in_the_same_frame` | 退出 0，1 通过，0 失败，7 筛除 |
| `cargo test -q -p me-ui-bridge --test canvas_script_coordinates -- --cspos` | 退出 0，CSPOS-01～10 全部通过，见 `quickjs-candidate.log` |
| `cargo test -p me-ui-bridge --test canvas_script_coordinates --target wasm32-unknown-unknown --no-run --message-format=json` | 退出 0，见 `web-build-candidate.log` |

原始日志位于 `tmp/docs-artifacts/task_01b3fad1/`。

第一次 QuickJS 重跑退出 101。`quickjs-final.log` 记录共享缓存中的 `me_vfx` 产物缺少当前源码已有的 `prewarm` 字段。更新任务工作树本地源码时间戳后编译成功。随后 `quickjs-cache-retry.log` 与 `web-replay-final.log` 均记录 CSPOS-02 阶段 7 未执行，分别退出 101 和 1。夹具现先验证回滚位置和账本，再重启故障脚本来验证读取。首次 Node 回放用旧夹具，退出 1，栈位于纵向偏移断言。

`quickjs-rollback-retry.log` 记录十个分组均已执行，9 项通过，CSPOS-04 失败，退出 101。该组原来按多个实体共有的 `Content` 名称查找失效目标。现使用唯一名称 `ScrollContent`，并检查该实体确已停用。两端复跑均通过。

WASM 回放用 `crew-build -- wasm-bindgen --target nodejs --out-dir tmp/docs-artifacts/task_01b3fad1/web-candidate --out-name canvas_script_coordinates <WASM 测试产物>` 生成 Node 模块，退出 0。WASM 产物取上表编译命令输出中 `target.name` 为 `canvas_script_coordinates` 的 `compiler-artifact.executable`。执行 `node -e 'console.log(require("./tmp/docs-artifacts/task_01b3fad1/web-candidate/canvas_script_coordinates.js").run_canvas_script_scroll_position())'`，退出 0，CSPOS-01～10 全部通过，见 `web-replay-candidate.log`。

## 待批次验证

Editor Play、Native Player 与 Web Player 完整宿主的输入和布局发布回归。共享夹具执行原生热重载，Web 路径使用预链接模块。快照和日志留在临时产物目录。
