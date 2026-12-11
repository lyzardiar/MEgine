# task_5ff4523e｜Canvas 多点触控验证记录

## 变更路径

- `crates/me-ui-bridge/src/canvas_touch_input.rs` 管理物理触点、接触代际、入队顺序和游戏输入归属。`canvas_input.rs`、`canvas_pointer.rs`、`canvas_touch_route.rs` 与现有控件模块处理逐指捕获、按压、写权限、取消及焦点。
- `crates/me-platform/src/input.rs` 在 Win32 消息分发前识别触摸提升产生的合成鼠标。`crates/me-editor/src/game_input/touch.rs`、`crates/me-player/src/native_canvas.rs`、`crates/me-web-player/src/pointer_input.rs` 和 `crates/me-android-player/src/presentation.rs` 接入各宿主。
- `crates/me-ui-bridge/src/canvas_multi_touch_replay.rs` 和 `crates/me-ui-bridge/tests/canvas_multi_touch_replay.rs` 读取获批夹具，并核对每个输入边界的事件和控件状态。

## 验证命令与记录

| 检查 | 命令 | 实际结果 |
| --- | --- | --- |
| 架构门禁 | `python scripts/check-arch.py` | 退出码 0。检查 26 个包，报告 56 条软限制警告。 |
| Rust 语法 | 对本单变更的 Rust 文件执行 `rustfmt --edition 2024 --config skip_children=true --emit stdout` | 退出码 0。 |
| 差异空白 | `git diff --check` | 退出码 0。 |
| 资产提交门禁 | `npm run check:asset-meta`（提交钩子执行同一脚本） | 退出码 0。检查 156 项资产，缺失及错误均为 0。 |
| 获批夹具 | 按路由规格 §5.2 提取 JSON，解析并检查 CMT-01～10 的编号 | 退出码 0。SHA-256 `9bfc9b725ea180a7566d18442c533a81865181d512f3f0a03d61cc5b3358872c`。 |
| 共享回放首次编译 | `cargo test -q -p me-ui-bridge --test canvas_multi_touch_replay` | 退出码 101。共享库通过编译，回放夹具的坐标闭包报 E0282。已补 `f32` 标注。 |
| 共享回放首次执行 | `cargo test -q -p me-ui-bridge --test canvas_multi_touch_replay -- --nocapture` | 退出码 101。6 个 UE 补充测试通过。基础夹具 8 项通过、2 项失败。CMT-03 和 CMT-10 的诊断命中被误记为 Move／Up 派发。 |
| 共享回放复测 | `cargo test -q -p me-ui-bridge --test canvas_multi_touch_replay -- --nocapture` | 退出码 0。7 个测试全部通过，含 CMT-01～10（10 项通过，0 项失败）和 6 个 UE 补充测试。 |

回放按实际接收者记录 Move／Up，逐步诊断仍记录即时命中。获批夹具的 BLAKE3 为 `6b90b415a7dd336e4489042b00bf9f85c9fe21557b895b5746fa14a4249615cf`。首次编译、首次执行和复测日志均位于 `tmp/docs-artifacts/task_5ff4523e/`，文件分别为 `shared-replay.log`、`shared-replay-retry.log` 和 `shared-replay-verified.log`。复测日志 SHA-256 为 `967ed31c50437498051a12b96df921df7e32a46d17a5454cccb16064d6155bdd`。

## 待批次验证

- 使用 `tmp/docs-artifacts/canvas-multi-touch/fixture.json`，分别执行 `me-editor --nographics --verify-canvas-multi-touch <fixture.json> <report-dir>` 和 `me-player --verify-canvas-multi-touch <fixture.json> <report-dir>`，比对两端报告。[独立指针路由 §5.2](../designs/canvas-multi-touch.md#52-提取与运行入口)
- 执行宿主定向检查 `cargo test -q -p me-player offscreen_window_touch_recycles_contacts_without_mouse_edges` 和 `cargo test -q -p me-web-player --lib pointer_input::tests`。Web 使用浏览器无头输入复核 CSS 坐标、真实鼠标、指针捕获、失焦和页面隐藏。Android 用同一组触点互斥、取消和焦点判定复核独立模式与兼容模式。
- 完成视觉抽样和其余补充用例。批次产物保存到 `tmp/docs-artifacts/task_5ff4523e/`。[并发交互状态 UE §4](../designs/canvas-multi-touch-ue.md#4-无头验收)

## 风险与边界

- Android 的 winit 触摸接口未暴露 MotionEvent 的鼠标来源。外接鼠标与触屏并发的来源判定仍需 Android 输入后端支持。
- Android 默认独立路由。向 `com.mengine.player.MEngineActivity` 传入布尔 Intent extra `mengine_legacy_primary_touch=true` 可复查原单主指模式。
