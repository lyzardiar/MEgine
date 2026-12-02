# subtask_daa35070 · Scrollbar 输入与逐样本账本

## 变更路径

- `crates/me-ui-bridge/src/canvas_scrollbar_input.rs` 处理抓取偏移、轨道直跳、正交拖拽判定、绑定轨道滚轮及同帧读回。公开设值与账本接口以稳定 ID 和轴标识实际改变的值。
- `crates/me-ui-bridge/src/{canvas_input,canvas_pointer,canvas_nav_input}.rs` 将顺序接入指针、滚轮、导航和取消流程。视口滚轮与内容拖拽使用既有 ScrollRect 写入，刷新后按目标轴记录一次变化。
- `crates/me-ui-bridge/src/{canvas_scroll,lib}.rs` 共用滚轮单位转换和拖拽阈值，导出 `CanvasScrollbarChange` 与 `CanvasScrollbarChangeSource`。

## 验证范围

- `git diff --cached --check` 通过，退出码 0。
- 单包命令为 `cargo test -q -p me-ui-bridge --test canvas_scrollbar_runtime`。本地整合使用几何单 `subtask_ac82f7f9`、焦点与语义单 `subtask_12f8738d` 和夹具单 `subtask_16af528d` 的工作稿，补跑宿主取消和暂停后的旧 Release。首提时命令已进入共享构建队列，等待实测退出码。
- 本地证据目录为 `tmp/docs-artifacts/subtask_daa35070/`，源码指纹文件为 `sources.sha256`，命令日志为 `scrollbar-runtime.log`。

## 待批次验证

本提交依赖几何单的 `CanvasFrame::scrollbar_status` 和单轴设值入口。合入版本复跑共用夹具，正式 Editor／Player 候选按主规格 §6 取证。
