# task_9793d7fe｜Canvas 文本溢出显示状态设计

- 变更为 `docs/designs/canvas-text-overflow-ue.md` 与本记录。对照 `canvas-text-overflow.md` §1、§3～4 和 `crates/me-editor/src/inspector_2d.rs` 的 `UI Text` 属性顺序。
- 用 PowerShell 将 Python 静态断言送入 `python -`，退出 `0`。核对相对引用、三种模式、窄栏及 Play 条款、TO-02／04～07 复用的探针；核算 `200−2×8=184`、右／下半开边界 `x=65`／`y=70`、RTL 混排探针命中 `1／0／1`。提交前以 `git diff --cached --check` 校验空白，并用 `git diff --cached --name-status -- docs` 核对暂存文件。
- 本轮为纯规格交付。实际排版、焦点、模式事务、Play／Stop 和两档 Game 像素／链接由 `task_43814a3e` 使用 `task_cc9e9ccb` 的同提交 Release Editor 与夹具离屏走查。复跑入口见功能规格 §5 的 `--nographics --verify-canvas-text-overflow` 和双端驱动约定。当前未运行候选，未生成画面产物。候选证据路径为 `tmp/docs-artifacts/canvas-text-overflow/`，重点核对 DPI 逻辑坐标换算、RTL 标记方向和链接反馈色与尾标记色。
