# task_f3e97eaf｜区域定向力视觉规格验证

## 范围与结果

本单交付 [Inspector 与 Scene 视觉规格](../designs/physics-2d-area-force-ue.md)，依据 [区域定向力](../designs/physics-2d-area-force.md) §3、AF-04 和 [2D 物理界面基线](../designs/physics-2d-ue.md)。

| 检查 | 执行命令或操作 | 实际结果 |
| --- | --- | --- |
| 上游规格与文档覆盖 | `git diff b293b7e15bb826ce5a348fb096645f5a40173ad5 HEAD -- docs/designs/physics-2d-area-force.md`，用 `python -` 比对规格全文并检查引用文件、宽窄栏、焦点、五类必需状态与 Game/Player 隐藏条款 | 两项均退出 0，上游内容一致，引用文件与必需条款齐全。 |
| 偏移及镜像锚点 | 用 `python -` 依据 `crates/me-physics/src/transforms2d.rs`，对 Box 夹具按世界 X 轴提取旋转，用轴长缩放 Offset 后旋转平移，叠加配置角并归一 | 退出 0。偏移 `(3.5, 5)`、120°，父级非均匀镜像 `(3, 2)`、300°，均与文档一致。 |
| 提交差异和文档路径 | `git diff --cached --check` 及 `git diff --cached --name-status -- docs` | 均退出 0，暂存区只含本任务的视觉规格和分片记录。 |

## 待批次验证

按视觉规格 §4 使用 AF-05 冻结候选离屏验证实际控件宽度、焦点顺序、状态切换、箭头投影、Game/Player 隐藏和作者链路。本次为规格交付，运行验收未执行。重点核验 200 px 下标题及掩码列表的命中范围，以及镜像情况下 Scene 和物理位姿的一致性。

本次静态检查未生成本地产物。下游原始证据写入 `tmp/docs-artifacts/`，对应候选及命令以 QA 冻结回执为准。
