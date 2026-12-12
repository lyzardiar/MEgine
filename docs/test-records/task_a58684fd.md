# Animator 覆盖层窄栏层名回放

任务 `task_a58684fd`。覆盖 `docs/designs/animator-override-layer-ue.md` 的 AOL-U01 层名整改。复现参照上游 `task_c6aa7e3c` 的 `frames/200/weight-rejected.png`。冻结版在权重框提交 `abc` 后，两条层名均被截断。

## 变更与验证范围

- `crates/me-editor/src/animator_override_layers.rs` 将行宽同步到布局引擎，并限定权重标签的宽度。输入无效时，错误行排在空层和零权重说明之前，让短栏同时显示层列表、权重框和错误。层行保留原有命令和可访问名称。
- `crates/me-editor/src/inspector_anim2d_blend/ui.rs` 按名称标签的布局宽度判断截断，复用 Animator 全文提示。浮层可换行，指针事件可穿透。
- `crates/me-editor/src/headless_animator_blend_tree_1d/sidebar/override_layer.rs` 在 228／200 px 侧栏验证错误帧中两条名称的文本与显示空间。回放用独立的窄标题布局验证两行的悬停和键盘聚焦提示。保留原有切层、Tab、错误滚入、确认、保存重开和预览断言。

## 复现命令

在任务工作树运行 PowerShell。受管构建使用主工作区的共享 `CARGO_TARGET_DIR`。

```powershell
$out = 'tmp/docs-artifacts/task_a58684fd'
cargo check -p me-editor --message-format=short
python scripts/verify-animator-override-layer.py --prepare "$out/project"
cargo run -q -p me-editor --bin me-editor -- --nographics --verify-animator-override-layer-authoring "$out/frames" --project "$out/project"
git diff --cached --check
```

## 实际结果

| 检查 | 退出码 | 证据 |
| --- | ---: | --- |
| Editor 单包 Debug 类型检查 | 0 | `editor-check.log`。现有告警来自本任务未修改的文件。 |
| AOL 回放夹具准备 | 0 | `prepare.log` |
| Animator Layers Debug 离屏回放 | 0 | `replay.log` 和 `frames/{409,381,200}/verdict.json` |
| 暂存差异检查 `git diff --cached --check` | 0 | `git diff --cached --name-status -- docs` 仅列出本任务记录。 |

| 窗口／侧栏（px） | 离屏帧 | 层控件最大横向溢出（px） | 强制截断后的全文提示通过数 |
| --- | ---: | ---: | ---: |
| 409／228 | 40 | 0 | 4／4 |
| 381／200 | 39 | 0 | 4／4 |
| 200／200 | 39 | 0 | 4／4 |

三档 `weight-rejected.png` 均包含完整的 `Base Layer`、`Override Layer` 和 `Enter a finite number.`，焦点在 `Field_AnimLayerWeight`，撤销／重做深度为 7／0。回放覆盖方向键、Space 切层、相邻 Tab／Shift+Tab、错误滚入和紧凑模式下返回 Graph。

原始证据位于主工作区 `G:/work/github/MEgine/tmp/docs-artifacts/task_a58684fd/`。`receipt.json` 的 SHA-256 为 `2aca429e334238784ee9428697310a6ab8808ec3b6ec0abea310ce934fb95e7c`。逐档 `verdict.json` 和对应 PNG 位于 `frames/`。

待批次验证为冻结 Release 的视觉抽检和完整正反 Tab 链。本次测量使用离屏布局、命中和文本断言。变更涉及 Editor 侧栏布局与提示，QA 可沿用同一回放命令。
