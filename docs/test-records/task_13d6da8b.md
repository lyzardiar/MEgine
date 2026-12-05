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
- 第二轮补跑退出 101，`me-ui-bridge` 在 `input_actions.rs:156` 报 `E0599`，编译产物缺少当前工作树 `me-platform/src/action_eval.rs:209` 已定义的 `rebind_owns_escape`。编辑器尚未运行。原始结果见 `tmp/docs-artifacts/task_13d6da8b/authoring-rerun.log` 和 `authoring-rerun.exit.txt`。后续通过刷新相关包输入文件的修改时间触发增量重建，继续复用共享 `target/`。
- 刷新后以候选 `1ce40825375d6b17c61649d07205d7200bb20795` 执行同一命令，受管作业 `60992-65301-a544671f-cfad-4eb4-8950-0c750073d08c` 退出 **0**，**2 项通过、0 项失败**。主工作区 `tmp/docs-artifacts/task_13d6da8b/` 保留 `authoring-refreshed.log`、`authoring-refreshed.exit.txt` 和 `run-89716-1796477742262969600/` 的报告及五张原帧。
- **IAB-01 通过**。默认 Project Settings 对话框实测 720×470，独立动作组位于动作列表左侧，动作名与主副槽同排，冲突卡三按钮横排且中心命中。三入口、旧工程建档、双槽编辑、撤销重做及场景隔离通过。
- **IAB-12 通过**。停靠栏宽 200 px，捕键钮宽 122 px。监听倒计时高 2 px、圆角 0。冲突卡在栏内且三个按钮纵排。picker 宽 192 px，左右边界均在停靠栏内。监听、冲突卡和 picker 的受检可见按钮两两零重叠、中心 100% 命中。Enter 和 Space 均启动监听而不自录，随后按 J 完成绑定，Play/Stop 隔离通过。
- `rustfmt --edition 2024 --config skip_children=true --emit stdout crates/me-editor/src/headless_input_actions.rs` 与 `git diff --cached --check` 均退出 0。

原始报告与帧位于上述 `run-89716-1796477742262969600/`。PNG 尺寸为整张离屏画布尺寸。

| 相对路径 | 尺寸 | SHA-256 |
| --- | --- | --- |
| `editor-authoring.txt` | — | `8f091f86bc32bb236f190828f3c1d9f5a3c031bf9d00b178a1ef73f797725286` |
| `iab-01/settings-wide.png` | 1600×1050 | `b733aa1d70eb525330349ab8de0f626174f543e1b189235fe4621c097b4380cf` |
| `iab-01/settings-wide-conflict.png` | 1600×1050 | `5d2d18811dc2af250dacbcae28eacf7ebe63482cb344905da83eba618ddb31eb` |
| `iab-12/dock-200-listening.png` | 1003×936 | `cd89b9eccc08b9cd2dce4f3f5d8916e25e0ccb5d6fe9912d9bc9ca8c8444b463` |
| `iab-12/dock-200-conflict.png` | 1003×936 | `793c028123efee4b74a482ed158a6b3a48fc27ed494a42e418d8eace51edbd18` |
| `iab-12/dock-200-picker.png` | 1003×936 | `df64387a6b597e2189faa9674cec05c06863f5a240f46ed6a881a68ad4c79863` |

## 待批次验证

- 复核批次输出的 `input-actions.jsonl`、`arena-*.png`、F16 覆盖快照和恢复回写，确认生产 Canvas 的实际命中与可见状态。
- `task_2d90962b` 使用包含本候选的同一冻结 Editor／Player，复跑双尺寸 F01–F18、F16 新进程重开、旧工程默认 Space，以及按真实 Canvas 路由完成冲突和三级恢复。既有冻结版结果可以用于对比。
