# subtask_e4cecc43 · Canvas 文本溢出逐帧报告

## 变更与复跑

- `crates/me-ui-bridge/src/canvas_text_overflow_report.rs` 与 `canvas_text_overflow_report/script.rs` 共用 RON 回放、生产 `CanvasFrame`／CanvasA11y 采样、事件记录及 JSON 证据格式。
- `crates/me-editor/src/headless_frame_debugger/camera_stack_probe/text_overflow.rs` 复用 Game Play 回放、Event 路由和离屏合成。
- `crates/me-player/src/headless_capture/text_overflow.rs` 复用 Player 固定步、Canvas 事件和原生离屏读回。Player 最终 PNG 复用最后一个报告帧。
- [双端命令、输入格式与帧 ID 对账](../canvas-text-overflow-replay.md)。对应脚本样例已导出至 `tmp/docs-artifacts/canvas-text-overflow/input.ron`，SHA-256 为 `36D2C0F5249AA1B57610CEE3C429E1D114D630ACC58EEF309664DB6166BE5E6E`。

## 本次快检

- `rustfmt --edition 2024 --emit stdout <新增 Rust 入口>` 解析共享模块、Editor 入口和 Player 入口成功，退出码 `0`。未改写仓库格式。
- `git diff --check` 差异空白检查成功，退出码 `0`。
- `cargo check -p me-editor --message-format=short` 退出码 `0`，使用共享 `target/`。在上游接口尚缺的工作树中以临时签名核验编译；临时签名不进入提交，实机功能须使用上游生产实现。已有 `polygon_vertices.rs` 死代码告警 1 条。
- `cargo check -p me-player --message-format=short` 退出码 `0`，同样使用共享 `target/` 和临时访问器签名做类型核验。
- `cargo test -p me-ui-bridge -q canvas_text_overflow_report_rejects_ambiguous_frame_ids_and_resize_input` 退出码 `0`，1 通过、0 失败。覆盖五帧 RON、重复 ID、窗口 Resize 与文本文框编辑区分。以临时访问器签名编译，测试只执行解析。已有 `canvas_scrollbar_runtime.rs` 未使用变量告警 1 条。
- 无临时签名的生产接口门禁 `cargo check -p me-ui-bridge --message-format=short` 退出码 `101`，唯一错误为 `canvas_text_overflow_report.rs:138` 的 `E0599`，缺少 `CanvasFrame::text_overflow`。上游分支 `agentcrew/task_30360593` 在本次检查时仍位于起点 `6596a1a`，须先合入生产访问器再复跑。原始日志为 `tmp/docs-artifacts/canvas-text-overflow/bridge-production-check.log`，SHA-256 为 `33AD594036E3B24DC59B7834D2E92F50F7268385C91DE6D1ABD557312211BFD4`。

## 待批次验证

- `cargo test -p me-ui-bridge -q canvas_text_overflow_report`。定向覆盖 RON 校验、两档尺寸映射、逐帧取消与点击及 CanvasA11y 名称。
- 依赖 `task_30360593` 生产 `CanvasFrame::text_overflow` 接口。由 `task_cc9e9ccb` 在同一集成提交的双端冻结候选执行 `320×180`／`640×360`、TO-04～07 像素与报告对账。原始证据放在 `tmp/docs-artifacts/canvas-text-overflow/`。
