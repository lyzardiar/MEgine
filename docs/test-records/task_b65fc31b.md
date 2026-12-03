# task_b65fc31b · RectMask2D Softness Inspector 与作者事务

## 合入范围

- 平台已合入字段与事务 `5fc8852`、Scene 引导 `060b406` 和无头作者回放 `f79380f`。核对设计表 `2bf6bd3`，覆盖 200 px 停靠栏与 Scene 图例。[功能规格](../designs/canvas-rect-mask-softness.md) · [UE 规格](../designs/canvas-rect-mask-softness-ue.md)
- `crates/me-editor/src/inspector_canvas_controls*`、`inspector_canvas_control_actions*` 与输入路由复用原 X／Y 字段和 `RectMask2D` 事务，提供窄栏纵排、逻辑像素提示、预览与撤销、Play 只读。
- `crates/me-editor/src/canvas_clip_gizmos*`、`canvas_preview.rs` 和 `rect_tool*` 从生产 Canvas 裁剪几何绘制各级硬边、渐变终点和软带，保留原 Alt Padding 操作。
- `crates/me-editor/src/headless_canvas.rs` 与 `headless_canvas/rect_mask_softness_authoring.rs` 提供真实输入回放。`--authoring-only` 复用完整回放的作者断言并跳过帧及像素采样，报告记录 `frame_checks: false`。默认完整回放保留 Game 像素和帧哈希断言。

## 定向验证

在仓库根目录运行作者回放。

```powershell
cargo run --locked --offline -q -p me-editor --bin me-editor --message-format=short -- --nographics --verify-canvas-rect-mask-softness-authoring tmp/docs-artifacts/canvas-rect-mask-softness/task_b65fc31b/authoring --authoring-only
```

本轮产物位于主工作区 `tmp/docs-artifacts/canvas-rect-mask-softness/task_b65fc31b/`。命令输出为 `authoring.log`，结构化报告为 `authoring/editor-authoring-report.json`，生成的测试项目和归档位于 `authoring/authoring-project/`。

- 首轮退出 1。实测停靠栏宽 200 px、值域 184×24 px、行间距 4 px，字段中心及轴标命中通过，行间、框外与裁剪处均为零次 Softness 命中。裁剪点选择了上方的邻接停靠标签，后续找不到 Inspector 字段。回放现使用真实 Ctrl+3 恢复 Inspector。首轮报告和日志为 `authoring-initial-report.json`、`authoring-initial.log`。
- `rustfmt --edition 2024 --config skip_children=true --emit stdout --quiet <本单 Rust 路径>`、`git diff --cached --check` 和 `python scripts/check-arch.py` 均通过。

## 待批次验证

由 `task_933f7cf1` 汇合裁剪链与渲染接线后，使用去掉 `--authoring-only` 的调用核对拖动实时像素和 Undo／Redo、重开与 Stop 的帧恢复。MS-06 的 Game 几何点击与捕获手势，以及 Scene 图例在 MS-02～04 的离屏画面由双端验收和视觉任务核对。当前候选的集成风险集中在生产裁剪链到 Game 渲染的接线及同帧预览刷新。
