# subtask_daa35070 · Scrollbar 输入与逐样本账本

## 变更路径

- `crates/me-ui-bridge/src/canvas_scrollbar_input.rs` 处理抓取偏移、轨道直跳、正交拖拽判定、绑定轨道滚轮及同帧读回。公开设值与账本接口以稳定 ID 和轴标识实际改变的值。
- `crates/me-ui-bridge/src/{canvas_input,canvas_pointer,canvas_nav_input}.rs` 将顺序接入指针、滚轮、导航和取消流程。视口滚轮与内容拖拽使用既有 ScrollRect 写入，刷新后按目标轴记录一次变化。
- `crates/me-ui-bridge/src/{canvas_scroll,lib}.rs` 共用滚轮单位转换和拖拽阈值，导出 `CanvasScrollbarChange` 与 `CanvasScrollbarChangeSource`。

## 验证范围

- `git diff --cached --check` 通过，退出码 0。
- `cargo test -q -p me-ui-bridge --test canvas_scrollbar_runtime` 实测 9 通过、1 失败，退出码 101。通过项包含补测的宿主取消及暂停后的旧 Release。本地整合使用几何单 `subtask_ac82f7f9`、焦点与语义单 `subtask_12f8738d`、夹具单 `subtask_16af528d` 的工作稿和共享 `target/`。
- 首次 SB-05 失败于动作拒绝码断言。断链节点的动作授权随语义刷新撤回，`CanvasA11yGate::prepare` 返回 `Stale`，原夹具只接受 `Blocked` 和 `Unsupported`。本地将断言改为精确检查 `Stale` 后，用 `cargo test -q -p me-ui-bridge --test canvas_scrollbar_runtime sb05_` 定向重跑，1 通过、0 失败，退出码 0。覆盖停用和删除、单次取消、禁用语义、旧 Release 零写入、同名替代与 Undo 恢复。
- 本地证据目录为 `tmp/docs-artifacts/subtask_daa35070/`。首次源码指纹文件为 `sources.sha256`，命令日志 `scrollbar-runtime.log` 的 SHA-256 为 `a4473d00724c25ac3a845f77420e9f80ad0295310446cc23b5bcb13e36387521`。SB-05 校正夹具为 `canvas_scrollbar_runtime.accept-stale.rs`，重跑日志 `sb05-stale-retest.log` 的 SHA-256 为 `452aae00b4ab70b4ee83891996213f2d7acb05e170f059cc99afcde5fed35a7c`。

## 待批次验证

本提交依赖几何单的 `CanvasFrame::scrollbar_status` 和单轴设值入口。父分支已合入夹具提交 `acb5e50`，其中 SB-05 检查动作确实被拒绝。全部子单合入后复跑共用夹具，正式 Editor／Player 候选按主规格 §6 取证。
