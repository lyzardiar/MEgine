# task_f3ec73c8｜RectMask2D Softness UE 交付记录

- 基线 `c9ed044`。新增 `docs/designs/canvas-rect-mask-softness-ue.md` 与本记录。核对 `docs/designs/canvas-rect-mask-softness.md` §3～5、`docs/designs/canvas-mask-scroll-input-ue.md` §2.1、§3.1、§5.1，以及 `crates/me-editor/src/inspector_canvas_controls.rs`、`crates/me-editor/src/inspector_canvas_control_actions.rs` 和 `crates/me-editor/src/canvas_clip_gizmos.rs` 的既有入口。
- 将 Python 断言通过 PowerShell 管道传给 `python -`，退出码 `0`。通过 3 个文档链接、4 个用例编号、5 个窄栏几何命中点、4 组渐变终点和 6 个 sRGB 期望值的静态对账。布局按 `200−2×8=184`、框高 `24`、行距 `4` 建模。渐变终点按上游 §1 的半边宽钳制定式求两侧内偏位置。取 §4 的半衰减、角部、钳制、四层、2× 与透视权重，线性转 sRGB 后分别为 `188`、`137`、`185`、`71`、`183`、`184`。
- 提交前执行 `git diff --cached --check` 与 `git diff --cached --name-status -- docs`，退出码均为 `0`，仅暂存两份 Markdown。
- 本轮交付设计。待 `task_eb98f1f1` 冻结候选后，由 `task_550ddb1f` 按设计 §3 走查实际 200 px 布局、键鼠与历史回放、Scene 线型及 Game 像素。本轮无运行抓帧。主要待核风险为滚动裁剪后的实际命中范围、旋转嵌套线型辨识与透视内偏线的位置。候选执行入口见上游 §5，原始产物目录为 `tmp/docs-artifacts/canvas-rect-mask-softness/ui-walkthrough/`。
