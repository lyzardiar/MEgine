# task_d60ab7c2｜冻结帧像素历史规格校验

- 本次提交[像素历史规格](../designs/frame-debugger-pixel-history.md)与本记录。核对主规格的冻结会话、Pass 排序与预览边界，以及 UE 的适应窗口、1:1、平移和裁切规则。 [Frame Debugger 主规格](../designs/frame-debugger.md) · [Frame Debugger UE](../designs/frame-debugger-ue.md)
- `python tmp/docs-artifacts/task_d60ab7c2/check-spec.py` 退出码 `0`。确认 `FPH-01` 至 `FPH-06` 连续、规格内两个链接有效，复算清屏和混合码值、变尺寸取点与边界、读回容量、BGRA 顺序、sRGB 码值与浮点位模式。证据为 `tmp/docs-artifacts/task_d60ab7c2/spec-check.txt`。
- `git diff --cached --check` 和 `git diff --cached --name-status -- docs` 退出码均为 `0`。暂存区只含本任务规格与记录。
- 本轮未运行引擎。实现后按规格第 5 节运行 `FPH-01` 至 `FPH-06`。重点核对目标别名与资源重分配、实际 GPU 写回与格式转换，以及旧捕获的回调乱序。原始证据写入 `tmp/docs-artifacts/task_d60ab7c2/`。
