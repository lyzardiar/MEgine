# task_e016ce46｜AspectRatioFitter 窄栏与驱动反馈设计

- 变更为 `docs/designs/canvas-aspect-ratio-fitter-ue.md` 及本记录。核对当前任务分支合入的功能规格 `canvas-aspect-ratio-fitter.md` §2～5，并参照 `canvas-auto-layout-ue.md`、`canvas-content-fit-ue.md` 与 `crates/me-editor/src/rect_tool.rs` 的手柄规则。
- 使用 `@' … '@ | python -` 做纯文档静态断言，退出码 `0`。检查五种模式、四类具名诊断、四个视觉用例编号、相对链接、命中及形状条款，核算 `200−2×8=184`、单轴 `320×180`、父框适配 `400×225` 及覆盖约 `533.333×300`。
- 提交前使用 `git diff --cached --check` 检查空白，并用 `git diff --cached --name-status -- docs` 确认暂存路径。
- 冻结 Editor 的排版、点击、焦点、Scene 手柄与首帧恢复待 `task_54419eec` 验证，复用 `task_52e180ed` 的同提交 Release Editor、夹具与指纹。候选复跑入口为 `me-editor --nographics --verify-canvas-aspect-ratio-fitter tmp/docs-artifacts/canvas-aspect-ratio-fitter/`，该入口本轮未运行。真实宽度需扣除滚动条及裁剪，Scene 标记与命中需在不同缩放下核对，详见 UE §4。候选证据写入 `tmp/docs-artifacts/canvas-aspect-ratio-fitter/`，本轮静态断言仅输出终端结果。
