# task_29bd3d9e｜Canvas Scrollbar 窄栏与运行状态 UE

- 交付 [docs/designs/canvas-scrollbar-ue.md](../designs/canvas-scrollbar-ue.md)。基线 `8bd5bfa`。核对主规格 §3～5、标准控件 UE §5 和焦点导航 UE §3。对照 `crates/me-editor/src/inspector_canvas_controls.rs` 与 `crates/me-editor/src/insp_widgets.rs` 的窄栏断点、留白和引用操作。
- 验证范围为设计真值。校验 200 px 下的 184 px 可用宽度、两个 90×24 px 热区、4 px 间隙、中心和边外点、纵横半开边界、裁剪示例、手柄换算、SB-05～07 和 Markdown 引用。默认色板的诊断文字与轨道对比度为 9.10:1，焦点轮廓与轨道为 12.40:1。比值按文档默认不透明色值计算。
- 在任务工作树根运行 `python -B G:/work/github/MEgine/tmp/docs-artifacts/canvas-scrollbar/task_29bd3d9e/verify-ue.py`，退出 `0`。校验脚本、日志和退出码位于主工作区 `tmp/docs-artifacts/canvas-scrollbar/task_29bd3d9e/`。规范 SHA-256 为 `319ae514d0740308c46cdae96f0e5067e9f826d9c6470fa307be65f1b1ae984e`。暂存文档差异与空白检查通过。
- 待候选验证由 `task_e7783d35` 与 `task_8128b0f1` 使用主规格 §6 命令，留存 SB-05～07 的 Editor／Player 状态帧、实际控件命中、取消计数和 Undo／Redo 证据。风险集中在纵轨短诊断的裁剪、长引用名换行或省略、失效和恢复同帧同步，以及零溢出时滚轮继续搜索候选控件的行为。
