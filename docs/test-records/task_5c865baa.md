# task_5c865baa｜Canvas 脚本坐标转换

## 变更与范围

- `docs/designs/canvas-script-coordinates.md` 给出运行时 API、投影与脚本桥接接入点，以及 CSC-01 至 CSC-15 的验收条件。
- 本次交付设计规格和任务验证记录。该任务为纯文档，功能测试批次计数增量为 0。

## 本次验证

| 验证项 | 命令或操作 | 实际结果 |
| --- | --- | --- |
| Unity 参考行为 | 读取 Unity 2022.3 的 `ScreenPointToLocalPointInRectangle` 和 `RectangleContainsScreenPoint` 文档 | 两页请求成功，核对平面成功值、Overlay 相机参数和矩形判定语义。 |
| 独立坐标复算 | `python tmp/docs-artifacts/task_5c865baa/verify-oracle.py` | 退出码 `0`。CSC-01 至 CSC-09 共 18 个窗口点，CSC-10 的 4 个边界点，以及 CSC-12、CSC-13 的视线和深度条件通过。表内坐标最大双精度误差 `3.53e-10` 布局单位。 |
| 提交范围及差异检查 | `git diff --cached --name-status -- docs` 与 `git diff --cached --check` | 退出码均为 `0`。暂存仅规格和本任务记录。 |

独立复算脚本与输出位于 `tmp/docs-artifacts/task_5c865baa/verify-oracle.py` 和 `tmp/docs-artifacts/task_5c865baa/verify-oracle.txt`。规格 §4 保留原始参数和解析公式，可直接重建验证输入。

## 待实现后验证

运行时 CSC-01 至 CSC-15 尚未执行。重点核验 QuickJS/Web 参数解码与快照生命周期、带符号的射线距离、Web 物理输入换算，以及像素对齐开关对连续几何的隔离。实现任务运行无头用例并登记实际入口和结果。
