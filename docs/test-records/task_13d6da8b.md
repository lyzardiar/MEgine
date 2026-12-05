# task_13d6da8b · Input Actions 宽窗与运行态重绑反馈

## 变更范围

- `crates/me-editor/src/{modal_windows,input_actions_editor_checks,headless_input_actions,game_actions,game_nav_bridge}.rs` 与 `headless_input_actions/feedback.rs`。将 Input Actions 分类导航置于默认 Project Settings 顶部，保留独立动作组栏，把主副槽放在同一行。从正常菜单及指针、键盘入口验证 720×470 对话框和 200 px 停靠面板。
- `assets/input-action-bindings/Scripts/ActionArenaController.js`、`assets/input-action-bindings/scenes/ActionArena.mscene.ron`。沿用现有真值夹具入口坐标，补槽内监听与取消、2 px 倒计时、取消和超时提示、冲突操作、成功态与本地覆盖/恢复显示。
- `crates/me-platform/src/{action_eval,action_model,action_rebind}.rs`、`action_model/storage.rs`、`crates/me-platform/tests/input_actions.rs`、`crates/me-ui-bridge/src/input_actions.rs` 与 `crates/me-script/src/{action_input,host_api/actions}.rs`、`host_api.js`、`sdk_behavior.d.ts`。复用现有重绑事务处理已捕获候选，并通过共享路由消费取消事件。脚本读取倒计时、默认绑定与显式覆盖、共享绑定和坏档回退。
- `scripts/test-input-action-controller.cjs`。定向覆盖夹具的可见状态、颜色和按钮调用。

## 本次验证

| 命令 | 实际结果 |
| --- | --- |
| `node scripts/test-input-action-controller.cjs` | 退出 0。监听、取消、超时、冲突操作、完成、重开、恢复和坏档反馈通过。 |
| `python -B scripts/check-input-action-truth.py` | 退出 0。18 个离线真值帧顺序通过，真实回执检查数 0。 |
| 对本单 14 个 Rust 源文件运行 `rustfmt --edition 2024 --config skip_children=true --emit stdout <file>` | 退出 0。语法解析通过。 |
| `npm run check:asset-meta` | 退出 0。118 项受支持资产，缺失或未跟踪 sidecar 与其他错误均为 0。 |
| `git diff --cached --check` 与 `git diff --cached --name-status -- docs` | 退出 0。文档暂存区仅含本记录。 |
| ActionArena 场景静态核对 | 退出 0。66 个场景节点的名称与 ID 唯一，发现两个 2 px 直角倒计时、两个标记取消目标和三个冲突按钮。 |
| `cargo check -p me-editor --message-format=short` | 初次退出 1，`feedback.rs:19` 的 `wgpu` 路径触发 E0433，已修正引用。扩大栈后的 `cargo check -q -p me-editor --message-format=short` 退出 0。 |
| `cargo run -q -p me-editor --message-format=short -- --nographics --verify-input-actions tmp/docs-artifacts/task_13d6da8b --capture-input-actions-ui --width 1280 --height 720` | 编译和链接完成。首次运行退出 1，Windows Debug 主线程栈溢出，未生成抓帧。验证入口已改用 8 MiB 栈的无头工作线程。登记时重试仍在共享队列，无退出码。首次运行目录为 `tmp/docs-artifacts/task_13d6da8b/run-71364-1796459545009380000/`。 |

## 复审定向验证

- 保留 `0f196f5` 的既有快检。受管历史确认类型检查作业 `22596-53400-aeb6a441-98e9-4d76-b864-1f6dc1837cc0` 退出 0，首次运行作业 `13364-57882-a483a092-5302-4b06-9b82-240e7b5dd2d7` 的进程原生退出码为 `3221225725`（`0xC00000FD`）。原重试已不在活动队列，历史和原目录均未找到修正栈后的完成回执。
- 复现命令为 `cargo run -q -p me-editor --message-format=short -- --nographics --verify-input-actions tmp/docs-artifacts/task_13d6da8b --input-actions-authoring-only --capture-input-actions-ui --width 1280 --height 720`。该开关仅运行正常入口的 IAB-01 和 IAB-12，分别写出两项结果后统一返回退出状态。
- 首轮补跑退出 101，`pin-project-lite` 和 `proc-macro2` 在共享 `target/debug/build/` 写入产物时报告 Windows 路径不存在（错误 3）。编辑器尚未运行。原始结果见 `tmp/docs-artifacts/task_13d6da8b/authoring-retry.log` 和 `authoring-retry.exit.txt`。
- `rustfmt --edition 2024 --config skip_children=true --emit stdout crates/me-editor/src/headless_input_actions.rs` 与 `git diff --cached --check` 均退出 0。

## 待批次验证

- 复核 IAB-01 及 IAB-12 的宽窗和 200 px 几何、中心命中与动态帧。正常入口的离屏运行会在 `tmp/docs-artifacts/task_13d6da8b/run-*/` 写入 `editor-authoring.txt`、`iab-01/settings-wide*.png` 和 `iab-12/dock-200-*.png`。
- 复核该目录下 `input-actions.jsonl`、`arena-*.png`、F16 覆盖快照和恢复回写。当前快检尚未确认生产 Canvas 的实际命中与可见状态。
- `task_2d90962b` 使用包含本候选的同一冻结 Editor／Player，复跑双尺寸 F01–F18、F16 新进程重开、旧工程默认 Space，以及按真实 Canvas 路由完成冲突和三级恢复。既有冻结版结果可以用于对比。
