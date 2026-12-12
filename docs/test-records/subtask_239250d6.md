# Animator 覆盖层窄窗保存与独立作者回放

## 变更路径与范围

- `crates/me-editor/src/animator_panel.rs` 在窄窗将页签和 Save 放入首行，将图标题和图操作放入次行。保留 409、381、200 px 对应的 228、200、200 px 侧栏，以及滚动侧栏与 Graph 返回入口。
- `crates/me-editor/src/headless_animator_blend_tree_1d.rs` 接受 `--width 409|381|200`。省略该参数时按原顺序执行三档。
- `crates/me-editor/src/headless_animator_blend_tree_1d/sidebar/override_layer.rs` 逐档记录 `authoring`、`save_reopen`、`preview`、`play` 的结果与失败原因。鼠标从实际布局坐标点击 Save，覆盖有草稿和有效提交的情况。保存用例使用含两条覆盖边的 Interrupt 夹具，重开核对权重、两层图、共享参数、Clip 和场景绑定以及 `.meta`。继续验证移除扩展和旧档保存。

## 本次快速检查

| 命令 | 实际结果 | 本地证据 |
| --- | --- | --- |
| `git show f62dcbb:docs/test-records/task_f1ad6e6e.md` | 退出 `0`。历史候选 `f27f1b6` 的 409 px Save 中心未命中，回放退出 `1` | 历史 `author/409/verdict.json`，SHA-256 `84170d83429a4b669f295ffabcac96575421bdce82a0289cd031bfac7a462e67` |
| `python scripts/verify-animator-override-layer.py --prepare tmp/docs-artifacts/subtask_239250d6/project` | 退出 `0`，隔离项目已生成 | `tmp/docs-artifacts/subtask_239250d6/prepare.log`，SHA-256 `094aecf019b639bdbb7b6be40ba625b3e0d2fbb8bf3f300cc02bf12fda4491c` |
| `rustfmt --edition 2024 --config skip_children=true --emit stdout <上述三个 Rust 文件>` | 三个文件均退出 `0` | 独立语法解析 |
| `cargo check --locked -p me-editor --message-format=short` | 受管队列退出 `0`，编译检查耗时 `2m 27s`，警告位于本任务范围之外 | `tmp/docs-artifacts/subtask_239250d6/cargo-check.log`，SHA-256 `2d21a6b90842ed6ea004ac252a20acb2b41b943214a32ea8e6e1b2e09697bb2c` |
| `git diff --check` | 退出 `0` | 工作树差异检查 |

## 待候选验证

由 QA 使用同源候选 `me-editor.exe`。下列命令记录每个独立调用及兼容调用的退出码。预期各调用退出 `0`，每个宽度目录内的 `verdict.json` 均包含四项通过的阶段判定及实际捕获帧。

```powershell
$out = 'tmp/docs-artifacts/subtask_239250d6'
$project = "$out/project"
$editor = Join-Path $candidate 'me-editor.exe'
foreach ($width in 409, 381, 200) {
    & $editor --nographics --verify-animator-override-layer-authoring "$out/author-single" --project $project --width $width
    "${width}px exit=$LASTEXITCODE"
}
& $editor --nographics --verify-animator-override-layer-authoring "$out/author-all" --project $project
"all exit=$LASTEXITCODE"
```

- `author-single/{409,381,200}/verdict.json` 和 `author-all/{409,381,200}/verdict.json`。核对 Save 中心命中 `AnimSaveAssetBtn`，非法草稿保留指向权重字段的焦点，保存后重开恢复图与引用，Preview 隔离作者值，Play 按固定步发布权重和事件。
- 用准备项目的独立副本移走 `assets/animator-override-layer/scenes/Interrupt.mscene.ron`，运行省略 `--width` 的入口进行负例检查。预期退出 `1`，三档均写出 `save_reopen` 失败原因并保留各自的 Preview、Play 结果。产物写入 `author-save-error/{409,381,200}/`。
- 风险集中在 200 px 侧栏的滚动命中和离屏 GPU 帧，以及候选中的运行时采样。旧档 F30 事件和姿态沿用 AOL-07 候选批次验证。
