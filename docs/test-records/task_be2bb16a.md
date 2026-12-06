# task_be2bb16a｜折线 Inspector 与 Scene 编辑状态图例

- 变更路径为 `docs/designs/line-renderer-2d-ue.md` 和本记录。依据为 `docs/designs/line-renderer-2d-round3.md` §3、LR-05。
- 本次核对点表与 Scene 的零基编号、选中与插入后的编号变化、完整移动与取消、删除补位、无效值反馈、空点表重建，以及闭合末首边追加。
- 使用 `python -` 读取两份 Markdown，检查规格链接目标、05a–05i 顺序，并用 LR-01 的 A、B、C 计算 AB 和 CA 中点，核对图例中的点序与折点索引。通过，退出码 0。
- 暂存区使用 `git diff --cached --check` 和 `git diff --cached --name-status -- docs` 核对格式及文档边界。两项退出码均为 0，仅包含两份 Markdown。
- 待批次验证为 QA 共享 Release 的实际输入、事务与 Scene／Game 离屏表现。候选就绪后运行 `<Editor> --verify-line-renderer-2d tmp/docs-artifacts/<QA任务ID>/editor`，按 05a–05i 对照作者点表、同号选择、事务深度和脏状态。Game 画面对照使用同一集成候选。
- 本次仅核对设计文档，未运行 Editor 或 Player。候选验证需重点检查插入时命中优先级、删点重编号与失焦取消。原始运行产物路径待 QA 回填，本任务未生成抓帧或报告文件。
