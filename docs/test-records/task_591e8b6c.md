# task_591e8b6c｜LODGroup 阈值与 Scene 预览反馈设计

- 变更为 `docs/designs/static-mesh-lod-group-ue.md` 及本记录。核对 `docs/designs/static-mesh-lod-group.md` §1～3、LD-04～05、LD-07，以及现有 `crates/me-editor/src/mesh_inspector.rs` 的组件呈现。
- 用 PowerShell 将 Python 静态断言送入 `python -`，退出 `0`。覆盖状态与取证编号、`200−2×8=184`、三道阈值等值归较细级、深度 `16.01` 剔除及 LD-05 粗级优先回退序列 `48→12→120→0→48`。提交前执行 `git diff --cached --check` 和 `git diff --cached --name-status -- docs`。
- 本轮为纯规格交付。实际阈值、成员、球界、预览的命中与事务，参考球、请求／生效、视锥及 Pass 提交须以 `task_8737babd` 的冻结 Release Editor／Player 和夹具取证，由 `task_01d80a6e` 走查。切换相机、Resize 和强制预览时重点确认 HUD 与同帧实际 Draw 对应。复现入口见功能规格 §5 的 `--nographics --verify-static-mesh-lod`。本轮未运行候选，原始证据目录为 `tmp/docs-artifacts/static-mesh-lod/`。

## LD-UE-01 补订

- 规格 §1 补齐 `880×640` 窗口、`200 px` Inspector 下独立增删级行、Tab 与 Shift+Tab 顺序、1／8 级禁用反馈和末级阈值折半。严格递减的正阈值无法表示时保留原值并显示原因。
- LD-UE-01 记录新增和移除的实际命中、边界禁用与焦点跳过、有效增删各一笔 Undo，以及撤销后阈值条的实测边界。运行记录及复跑入口见 [subtask_8129b456](subtask_8129b456.md)。
