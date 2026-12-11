# task_8dc8e4b5 · Frame Debugger 像素拾取与历史列表 UE

## 变更与检查范围

- 新增 `docs/designs/frame-debugger-pixel-history-ue.md`，定义拾取输入、坐标反馈、历史结果、Pass 定位、窄栏和 `FPH-U01` 至 `FPH-U06`。
- 本记录为 `docs/test-records/task_8dc8e4b5.md`。本单为 UE 规格文档。
- 核对获批上游 `docs/designs/frame-debugger-pixel-history.md` 与现有 `docs/designs/frame-debugger-ue.md`。查看现有面板、预览变换、输入与树定位路径，确认使用同一捕获面板和已有无头验证入口。

## 本次快速检查

| 操作 | 结果 | 退出码 |
| --- | --- | --- |
| `git diff --exit-code 16a44a2 -- docs/designs/frame-debugger-pixel-history.md` | 当前上游规格与获批版本一致 | 0 |
| `python -` 执行文档断言 | 最终重跑通过。两条相对链接可解析，6 个 UE 编号连续，完整引用上游 6 个用例，8 个不可读状态顺序一致 | 0 |
| 同一 Python 检查复算夹具与预算 | `(155,65)` 映射到 `(5,1)`，右边界和下边界拒绝拾取，`3×2` 与 `5×3` 分别映射到 `(2,0)`、`(3,0)`。 `128 × 256 B = 32 KiB` | 0 |
| `git diff --cached --check` 与 `git diff --cached --name-status -- docs` | 暂存差异无空白错误，仅本任务两份 Markdown | 0 |

## 待实现后无头验证

- 使用包含实现的 Editor 候选，扩展现有 `--nographics --verify-frame-debugger tmp/docs-artifacts/task_8dc8e4b5` 覆盖 `FPH-U01` 至 `FPH-U06`。本次未执行 UI 走查或 GPU 回读。待验证重点为物理坐标与裁切命中、无事件 Pass 定位、旧回调隔离及窄栏键盘焦点。
- 本次静态检查未生成证据文件。后续无头报告与离屏产物写入 `tmp/docs-artifacts/task_8dc8e4b5/`。
