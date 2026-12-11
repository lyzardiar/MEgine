# task_fbf0ecce · SpriteShape2D Inspector 自交诊断

## 范围

- `crates/me-editor/src/inspector_sprite_shape_2d.rs` 对自交显示错误摘要。诊断卡逐段列出段号和两个控制点索引，闭合段的终点回到 #0。同一段自环显示该段一次。摘要仅在取得有效网格时显示归一后的 CCW。
- `crates/me-editor/src/headless_sprite_shape_2d/replay/inspector.rs` 在 SS2U-07 / SS3-06 检查自交、解结、Undo 三态。360 px 与 200 px 均断言实际标签、文字宽度及布局边界。沿用原有单事务、Scene 标记及 Game 像素断言。
- 规格为 `docs/designs/sprite-shape-2d-ue.md` §4 和 SS2U-07。复现依据为 `06d9efa:docs/test-records/task_da78d43f.md`，夹具为 `assets/sprite-shape-2d/scenes/TransformMirrorAndSelfIntersect.mscene.ron`，实体为 `SelfIntersectingShape`。

## 定向验证

候选使用共享 Cargo target 的 Windows x64 Debug Editor。相关命令从任务工作树根目录执行。

```powershell
cargo build --locked -p me-editor --bin me-editor --message-format=short
$editor = Join-Path $env:CARGO_TARGET_DIR 'debug/me-editor.exe'
Get-FileHash -LiteralPath $editor -Algorithm SHA256
& $editor --nographics --verify-sprite-shape-2d tmp/docs-artifacts/task_fbf0ecce/editor-replay
```

构建退出码 **0**，证据为 `tmp/docs-artifacts/task_fbf0ecce/build.log`。回放退出码 **0**，报告 **19 通过、0 失败**，SS2U-07 和 SS3-06 均通过。

| 检查 | 360 px、200 px 实测 |
| --- | --- |
| 自交 | 摘要 `4/64 pts · Self-Intersecting`，诊断卡完整显示 `Segment #0 (#0→#1)` 和 `Segment #2 (#2→#3)`，横向溢出 0 px。 |
| 解结 | 提交 1 笔事务，诊断卡消失，恢复 `4/64 pts · CCW · 4/512 verts`，同场其他实体的对照区域像素一致。 |
| Undo | 原自交摘要与完整端点索引恢复，Game 帧与解结前一致。 |

Editor 候选 SHA-256 为 `93e876a1941c0b21b6a904d9cc960c52face92b3d463d8a023522eed5392c849`，运行前后核对一致。证据根目录为 `tmp/docs-artifacts/task_fbf0ecce/`，包含 `editor-replay.log`、`editor-replay.sha256`、`editor-replay/editor_verify_report.json` 和 `editor-replay/scene_conflict.png`。报告 SHA-256 为 `f5c806d4fbbb299f81f18173baf008ab1cd9deb6213b8ea959580e0c6e4a92ab`。暂存差异空白检查 `git diff --cached --check` 退出 0。

## 待批次验证

QA 在集成候选上复跑 SpriteShape2D 标准双端矩阵，视觉设计使用同一候选复核 SS2U-07 的普通和 200 px Inspector。此次范围为 Editor 无头回放。
