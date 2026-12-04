# task_483ad6d8 · 2D 虚拟相机 Inspector UE 规格

- 变更文件为 `docs/designs/camera-virtual-2d-ue.md` 与本记录。规格依据为 `docs/designs/camera-virtual-2d.md` §1–3 和 §4 VC-05。
- 静态核对覆盖两槽、作者字段、断链、后备、只读、步进、焦点及事务。使用 `python -B -` 从两份 Markdown 提取上游章节链接与夹具端点，按有理数 `A + (B - A) × step / D` 复算，退出码 0。核对通过 4 个章节链接、0／2／4 步三行、时长为 8 的中间取景及 B／Base 两个硬切终点。
- 待共享候选验证 VC-05 的真实无头 Inspector 输入、焦点、离屏取景、事务和归档，复跑入口及夹具见系统规格 §5。200 逻辑像素窄栏和失格后的焦点回退需要候选取帧及事件记录。
- 本次静态核对未生成原始产物。候选结果写入 `tmp/docs-artifacts/`。
