# task_ef29b710 · 换装 Inspector 状态图例

- 变更路径为 `docs/designs/sprite-skinning-2d-part-swap-ue.md` 与本记录。
- 对照 `adb00b9` 的换装规格 §2、§3、SW-05 与首版 UE §2.2、§5.1、§5.3，核对组根和成员在常规及 200 px 宽度下的布局、作者与运行态字段、无效绑定和键盘顺序。
- 本次执行 `git show adb00b9:docs/designs/sprite-skinning-2d-part-swap.md`，退出码 0。使用 `python -` 检查规格链接、组根和成员各两档线框的标记、代码围栏及 SW-05 状态／焦点标记，退出码 0。
- 提交检查使用 `git diff --cached --check` 和 `git diff --cached --name-status -- docs`，检查空白问题和暂存文档范围。
- 待验证为 SW-05 实际界面与交互。使用 `task_3ea5fbda` 冻结的包含换装 Inspector 的 Release 候选，由 `task_b8c3769e` 按 UE §5 覆盖两档布局、键盘输入、F14～F16 和 Stop。重点观察 200 px 的诊断折行与焦点滚动，以及拒绝后当前部件是否仍为 Amber #202。
- 本单仅验证文档，未生成运行产物。离屏走查的截图及交互日志归入 `tmp/docs-artifacts/`，由走查单记录实际路径与候选指纹。
