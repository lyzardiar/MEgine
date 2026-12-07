# task_1bda5d4a · Canvas RawImage 规格恢复与补交

在包含门禁修复 `74fdd3e4721a2b15e07233f5c8d3e8736293061c` 的基线 `8530e33` 上，用 `git cat-file blob <对象>` 读取原暂存对象，并按原字节写入以下文件。

| 恢复路径 | 原始 Git blob |
| --- | --- |
| `docs/designs/canvas-raw-image-round3.md` | `10ee9a6945cd613fb549a246a029abead41c9b6b` |
| `docs/designs/canvas-raw-image-round3-ue.md` | `c3c334f855bd252d4cd241dea955d6205a38ac50` |
| `docs/test-records/task_7c535830.md` | `816b69022afd4d6d763229db853e42060967526b` |

| 检查 | 退出码与实际结果 |
| --- | --- |
| `git hash-object --no-filters <文件>`、`git ls-files --stage -- <文件>` | `0`。三个工作树文件与暂存对象逐一匹配上表。 |
| `python -B -` 文档结构检查 | `0`。RI-01～08、RI-UE-01～03 编号顺序齐全，9 条相对链接与所含标题锚点均解析成功。 |
| `python scripts/check-arch.py` | `0`。检查 26 个 crate，49 条软警告，无架构错误。 |
| `python scripts/check-frost-asset-meta.py` | `0`。146 项资产，缺失、未跟踪及错误数均为 0。 |
| `git diff --cached --check`、`git diff --cached --name-status -- docs` | `0`。本次暂存仅三份恢复文件与本记录。 |

本次恢复验证无本地原始产物。编译、双端 Release、Cook 与 Inspector 走查沿既有执行单。`task_2b819036`、`task_e1b0295a` 以恢复内容合入 `rewrite/v2` 为开工条件，继承原有实施批次门禁。合入后用 `git fetch --no-tags origin rewrite/v2` 和 `git rev-parse FETCH_HEAD:<路径>` 核对上表三个对象，避免把任务分支已推送误判为主干可读。
