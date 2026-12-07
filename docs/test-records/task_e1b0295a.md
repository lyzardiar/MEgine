# task_e1b0295a · Canvas RawImage 开工条件核验

本次提交仅含本记录。任务要求先合入已补提交并推送的 RawImage 规格，并由制作人确认当前批次验收结束。核验时当前分支与远端 `rewrite/v2` 同为 `f81a03ef9633304de1511ff8d6aba8c7455034b0`，已包含 Editor 行数门禁修复。

| 验证范围 | 命令或操作 | 实际结果 |
| --- | --- | --- |
| 当前主线的正式规格 | `git ls-tree -r --name-only HEAD -- docs/designs/canvas-raw-image-round3.md docs/designs/canvas-raw-image-round3-ue.md` | 退出 0，无路径 |
| 远端规格分支及主线 | `git -c http.sslBackend=openssl ls-remote --heads origin refs/heads/agentcrew/task_7c535830 refs/heads/rewrite/v2` | 退出 0，仅返回主线 |
| 原始暂存对象可恢复性 | 对下列三个对象分别执行 `git cat-file -t <对象>` | 三次均退出 0，类型均为 `blob` |
| 前置任务状态 | 核对 AgentCrew 看板任务 `task_1bda5d4a` 与本单开工条件 | 补交任务待处理，未找到制作人的批次结束确认 |

| 原暂存路径 | Git blob |
| --- | --- |
| `docs/designs/canvas-raw-image-round3.md` | `10ee9a6945cd613fb549a246a029abead41c9b6b` |
| `docs/designs/canvas-raw-image-round3-ue.md` | `c3c334f855bd252d4cd241dea955d6205a38ac50` |
| `docs/test-records/task_7c535830.md` | `816b69022afd4d6d763229db853e42060967526b` |

待测范围为 RI-01～08、RI-UE-01～03，现有 Image 和 Render Texture 回归，以及 Editor／Player 无头回放与 Cook。前置条件未满足，功能实现与验收入口尚未提交。原规格仅从 Git 对象定位编号，正式设计移交由 `task_1bda5d4a` 完成。无本地运行产物。
