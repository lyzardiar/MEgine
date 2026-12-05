# Canvas 拖放实现与候选验证

任务 `task_1bff877e`。以 `db1296b` 为六个子单的集成点，基线 `rewrite/v2` 为 `ab5ca59`。正式夹具来自 `task_1a94f7a2` 的 `e4d89d8`，场景入口为 `assets/canvas-drag-drop/scenes/Main.mscene.ron`。

## 变更路径与验证范围

- `crates/me-ui/src/drag_drop.rs`、`crates/me-scene/src/{canvas_drag_drop.rs,canvas_transaction.rs,format/}`。共享清洗与轴向裁决、组件注册、RON/BIN、`MSCENE57` 到 `MSCENE58`、场景及 Prefab 两遍重绑、撤销重做。
- `crates/me-ui-bridge/src/{canvas_drag_drop.rs,canvas_drag_input.rs,canvas_draw/drag.rs}`。共享拖放会话、捕获仲裁、命中与透传、取消和投递配平、提示抑制边界、瞬态幽灵与颜色、回放 Trace。
- `crates/me-base/src/script_hooks.rs`、`crates/me-script/src/{drag_drop.rs,lifecycle/drag_drop.rs,host_api/dispatch/drag_drop.rs,sdk_behavior.d.ts}`。八钩子、根画布路由、冻结事件、脚本宿主读写与否决时的暂存回滚。
- `crates/me-editor/src/{controls.rs,game_input.rs,game_nav_bridge.rs,scene_ops.rs,inspector_drag_drop.rs,inspector_drag_drop_actions.rs,headless_canvas/drag_drop.rs}`、`crates/me-player/src/canvas.rs`。双端输入消费、Stop 静默恢复、作者入口、窄栏布局与无头验收。集成时将工具栏 Stop 判定放在 Game 输入模块，`controls.rs` 对基线零净增。
- `crates/me-ui-bridge/src/canvas_nav_input.rs` 和 `canvas_drag_drop/tests.rs`。保留文本和 IME 对 Esc 的优先级，并覆盖预编辑、文本编辑、拖放依次消费 Esc 的路径。

## 快速检查

| 命令 | 退出码 | 实际结果 |
| --- | ---: | --- |
| `python scripts/check-arch.py` | 0 | 检查 26 个 crate，45 条文件行数软告警。 |
| `git diff --check rewrite/v2` | 0 | 集成差异通过空白检查。 |
| `node --check crates/me-script/src/host_api.js` | 0 | QuickJS 宿主包装层 JS 语法检查通过。 |
| `git merge-tree --write-tree --name-only origin/rewrite/v2 HEAD` | 0 | 六个子单集成点和基线预检无冲突，树指纹 `f9399c101f68b7ed0afce26127c7f8f1c92a5252`。 |

复用子单已经执行的定向结果。归档 `cargo test -q -p me-scene --lib format::drag_drop_tests` 4 项通过，退出 0。共享运行时 `cargo test -q -p me-ui-bridge --lib canvas_drag_drop::tests` 5 项通过，退出 0。Player `cargo test --locked -q -p me-player focus_lost_discards_queued_and_late_text_and_keys_but_applies_geometry` 1 项通过，退出 0。具体构建基线与子单日志路径见同目录的对应 `subtask_*.md`。

## 待批次验证与风险

- `task_d4f324bc` 冻结候选后运行 Editor `--nographics --verify-canvas-drag-drop <out>`，再按 `docs/designs/canvas-drag-drop-ue.md` §4.2 跑 Player 回放并对账 DD-08。覆盖 DD-01～DD-07、Esc／右键动作消费、失焦首点恢复、200 px Inspector 与 Stop 前后的场景和视觉结果。`task_56a2173a` 使用同一候选走查视觉。
- 当前代码树包含 `CanvasRuntime::tooltip_input_boundary()` 和其定向断言。提示解析器尚未接入该接口，提示气泡的实际冷计时需要在提示功能合流后验证。
- 子单 `cargo test --locked -q -p me-editor game_canvas_` 报告 6 过、2 失败，分别为 Esc 结束文本编辑后的选中态和单步 Tab 连发。集成已修正宿主覆写 Esc 文本选中态的问题，结果以本分支重跑为准。
- QA 原始证据写入 `tmp/docs-artifacts/testing-batches/canvas-drag-drop/`，本次架构检查输出为控制台摘要。
