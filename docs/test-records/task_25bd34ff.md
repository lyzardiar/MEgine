# task_25bd34ff · 3D 导航链接 UE 验证记录

本任务交付 [Inspector 与 Scene UE 规范](../designs/navmesh-link-3d-ue.md) 和本文。验证范围为签收基线一致性、文档覆盖、离线夹具数值和提交差异。

| 检查 | 命令或操作 | 实际结果 |
| --- | --- | --- |
| 签收基线 | `git diff --exit-code 4899bc8 HEAD -- docs/designs/navmesh-link-3d.md` | 退出码 `0`，当前系统规格与签收版本一致。 |
| 文档覆盖 | 用 PowerShell `Get-Content -Encoding UTF8` 读取两份规格，以表格行匹配 `NL3-U` 编号和主状态；用 `Test-Path` 检查相对链接目标。 | 最终检查退出码 `0`。`NL3-U01` 至 `NL3-U07` 连续且唯一，八种状态顺序与系统规格一致，四处相对链接的文件目标存在。 |
| 拖拽与重开夹具 | 用 PowerShell 从上游 `polys` 读取矩形边界。按世界 X = 父级 X + 局部 Z × 2 复算 `NL3-U02` 的 Y 轴旋转变体，用链接包络检查 `NL3-U03` 与 `NL3-U07`。 | 退出码 `0`。局部 `Z=0.125` 对应世界 `X=4.25`，恰在起端投影包络闭边界；`X=4.3` 越界。终端世界 `X=8`。重开变体 `L20` 的起端 Y 偏移 `0.25 m` 可投影至 `Y=0`。 |
| 提交差异 | `git diff --cached --check` 与 `git diff --cached --name-status -- docs` | 退出码均为 `0`。暂存仅含两份任务 Markdown。 |

待批次验证为编辑器实现后的 `NL3-U01` 至 `NL3-U07`。将用例接入 `crates/me-editor/src/headless_nav3d/narrow.rs` 同一套无头布局与输入回放框架，并由实现候选提供运行命令和指纹。优先核对拖拽捕获与路径拾取竞争、取消后的历史不变，以及短段视角的方向可读性。原始证据写入 `tmp/docs-artifacts/task_25bd34ff/`。本轮无运行候选或抓帧，无本地产物。
