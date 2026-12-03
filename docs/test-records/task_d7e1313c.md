# task_d7e1313c · MS-04 遮罩本体透视离屏抓帧

按 `task_b969dc6c` 补验记录及 [视觉规格 §2～3](../designs/canvas-rect-mask-softness-ue.md) 补齐 WorldSpace 遮罩本体的透视原帧。`crates/me-editor/src/headless.rs` 新增 `--scene-perspective`。离屏入口加载场景并选择实体后复用 `Scene2DBtn`，在 2D 模式下关闭 2D 及 Rect Tool，再应用抓帧相机参数。已经处于透视时可直接抓帧。省略该参数时沿用原有模式。

## 定向复现

从任务工作树执行。`$root` 为主工作区 `tmp/docs-artifacts/canvas-rect-mask-softness` 的绝对路径，`$out` 由本任务写入原帧与核验结果。`$editor` 引用队列配置的共享 Debug 产物。

```powershell
$out = Join-Path $root 'task_d7e1313c'
$scene = Join-Path $root 'ui-walkthrough/task_550ddb1f/perspective-selection.mscene.ron'
cargo build --locked --offline -p me-editor --bin me-editor --message-format=short
$editor = Join-Path $env:CARGO_TARGET_DIR 'debug/me-editor.exe'
$camera = @('--width','880','--height','640','--dpi-scale','1','--mscene',$scene,'--cam-pos','20,0,-42','--cam-target','20,0,-90')
& $editor --nographics --capture-editor "$out/perspective-RectMask.png" @camera --select RectMask --scene-perspective
& $editor --nographics --capture-editor "$out/orthographic-RectMask.png" @camera --select RectMask
& $editor --nographics --capture-editor "$out/perspective-descendant.png" @camera --select PerspectiveSelection
python -B "$out/scene-audit.py" $root
```

## 实测结果

| 验证 | 结果 |
| --- | --- |
| 受管 Debug Editor 构建 | 退出 `0`。`polygon_vertices.rs:61` 报告既有未使用字段警告。 |
| 原夹具三次无头抓帧 | 均退出 `0`，分辨率 `880×640`，DPI `1.0`。省略参数时，遮罩正交帧和后代透视帧分别与 QA 保存的同名选择原帧逐字节一致。 |
| 场景像素审计 | 退出 `0`。透视帧的 Hierarchy 选中区域和 Inspector 标题与遮罩本体正交帧逐像素一致，与后代帧分别相差 `6488`、`349` 像素。硬边在 `x=270／511`，内偏点线在 `x=337／477`，点距 `4 px`，线长 `152／120 px`，符合透视投影。两侧渐变带色差向内递减，带外抽样色差为 `0`。`RectMask · Hard edge · X Left/Right 8.0 px` 图例区域与已复验的透视图例逐像素一致。 |
| `git diff --cached --check` | 退出 `0`。暂存的 `docs/` 文件只有本记录。 |

| 产物或输入 | SHA-256 |
| --- | --- |
| Debug Editor `me-editor.exe` | `5a4147f0890d61a603368a714f1a56a5edb16cc62e33df719cd7c08fbdaff4e3` |
| 原夹具 `perspective-selection.mscene.ron` | `d3c1fd6c23afa7601ef6bdf021a3cef027a0d715186a107d478809c987896ee2` |
| `$out/perspective-RectMask.png` | `e113f7a8fd92e968f4a3d85fcb25f3244b61ec8a7def8afb71cff76de9e1097f` |
| `$out/replay-exits.json` | `d0d120d3fd6f96146bbef35b4048c29bf7da4abd8a975dbf332306e43b5bdc7e` |
| `$out/scene-audit.json` | `2a9155a21264f4192f4e214a5be31f16e37cb5e0daf8934fbbedd144e8c52fd0` |

`$out/handoff-task_b969dc6c.json` 汇总实际命令、退出码、原帧、脚本、日志和指纹。原始证据保存在主工作区的 `tmp/docs-artifacts/canvas-rect-mask-softness/task_d7e1313c/`。

## 待批次验证

`task_b969dc6c` 在包含此变更的冻结 Release Editor 候选上复跑同一夹具与像素断言，登记新的 Editor 与原帧指纹。变更限于 Editor 的 `--capture-editor` 入口。
