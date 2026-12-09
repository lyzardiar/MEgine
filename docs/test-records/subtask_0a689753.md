# subtask_0a689753 · RawImage Inspector 资产字段与窄栏布局

按 [RawImage Inspector UE §1～3](../designs/canvas-raw-image-round3-ue.md) 修复 Texture Picker 与 Raycast Target。旧候选的走查记录可用 `git show a313907:docs/test-records/task_2ac3f212.md` 查阅。

## 变更

- `crates/me-editor/src/inspector_raw_image.rs` 将 Picker 放在独立横向容器内，令其填满可用宽度。Locate 和 Clear 在下一行保留独立按钮。Raycast Target 标签使用复选框以外的剩余空间。完整引用按内容宽度折行。
- `crates/me-editor/src/inspector_canvas_controls/appearance.rs` 支持 Picker 悬停和键盘聚焦时显示完整路径或 GUID。提示支持折行并允许指针穿过。
- `crates/me-editor/src/workspace.rs` 为 RawImage 操作控件显示焦点边框。现有焦点接线按布局坐标注册控件，折叠时子控件不生成。保留操作 ID 和 `RawImageTexturePick::lbl`。

## 本次快检

| 命令或操作 | 实际结果 | 退出码 |
| --- | --- | --- |
| `cargo check -p me-editor --message-format=short` | 复用主工作区共享 `target/`，通过。5 条警告均来自本单以外文件。 | 0 |
| `git diff --check` 和 `git diff --cached --check` | 差异空白检查通过。 | 0 |
| 对照 `HEAD` 检查生产控件源码 | RawImage 操作 ID 和 Picker 标签保留，布局顺序与规格一致。检查了 Picker 横向扩展、Raycast 标签扩展、引用折行、悬停与焦点提示接线。 | 0 |

本单未生成运行产物。源码检查只覆盖控件结构与接线。实际绘字宽度、命中边界及滚动后的焦点可见性需用合入后的候选检查。

## 待批次验证

使用合入后候选，按 RI-UE-01 和 RI-UE-02 复查 360 px 与 200 px 的资产状态、长引用提示、独立命中区、正反向 Tab、折叠跳过及滚动可达性。用 RI-UE-03 复查 Prefab 覆盖布局和两档重开后的控件布局。现有无头入口如下，`$project` 为走查记录中的 fixture。后续把运行产物写入 `tmp/docs-artifacts/subtask_0a689753/`。

```powershell
& $editor --nographics --verify-canvas-raw-image-authoring $project assets/scenes/full.mscene.ron tmp/docs-artifacts/subtask_0a689753/authoring
foreach ($case in 'none','local','missing-long','wrong-type','bad-uv') {
    & $editor --nographics --verify-canvas-raw-image-authoring $project "assets/scenes/$case.mscene.ron" "tmp/docs-artifacts/subtask_0a689753/$case" --layout-only
}
```
