# subtask_f6680d86 · 2D 表面效应器 Inspector 与 Scene 编辑入口

## 变更与范围

- `crates/me-editor/src/controls.rs`、`crates/me-editor/src/physics_2d.rs`、`crates/me-editor/src/physics_2d/{focus,form,popup,surface_effector}.rs` 接入 Add Component 搜索、启用、带符号 Speed、Affect Layers、移除及无效挂载提示。速度草稿与 Layer Mask 确认复用已有事务入口。Play 中可改作者字段，使用现有独立运行事务栈。
- `crates/me-editor/src/physics_2d/{wireframe,surface_effector_tests}.rs` 接入 Scene 预览与三项定向无窗口测试。切向指示从有效碰撞体中心出发，使用物理方向帮助函数，单向法向及弧线使用独立样式和错开的标签。窄栏保留指示线。
- 依据 `docs/designs/physics-2d-surface-effector.md` §3 与 §4.2 SFE-09／10。运行时物理、场景归档、夹具及报告入口在对应任务中验证。

## 本次快速检查

- 对 8 个变更 Rust 文件执行 `rustfmt --edition 2024 --emit stdout --config skip_children=true <file>` 仅解析，全部退出 0。未应用格式改动。
- 6 条静态接线断言通过，覆盖 Add 搜索与面板入口、组件事务、层掩码确认／取消、预览隐藏门及 Scene 唯一绘制入口。发现 3 个定向测试，静态断言脚本退出 0。
- `git diff --check` 与 `git diff --cached --check` 均退出 0。提交钩子的架构检查通过（26 个 crate，46 条软警告），资产元数据检查报 0 个错误。
- `cargo check -p me-editor --tests --message-format=short` 使用受管 Cargo 与主工作区共享 `G:/work/github/MEgine/target`。本次仍在受管队列等待时中止，命令会话退出 1。未进入本包编译，三项定向测试未执行。当前基线 b0da2bf 上执行 `rg -n 'SurfaceEffector2D|effective_surface_effector_direction_2d' crates/me-physics/src crates/me-scene/src/canvas_transaction.rs` 退出 1，确认本分支缺少约定的物理导出和事务变体。先集成 task_d11feff4 的物理与归档改动，再按下列命令复验。

## 集成候选复验

- 合入物理与归档任务后，从同一候选复跑 `cargo check -p me-editor --tests --message-format=short`、`cargo test -q -p me-editor surface_effector_`。三项断言覆盖 SFE-09 搜索、编辑、取消、层 31、增删与子树事务撤销、Play／Stop 字段与变换恢复、撤销栈及固定步重置，以及 SFE-10 的正反／零速、父子镜像、offset、隐藏条件、Game 树隔离和窄栏。同批复用归档与双端回执。
- 视觉节点从共享 Release 候选离屏走查。检查 Inspector 正负值单位、零速和空掩码文字、无效挂载原因，检查 Scene 青色实线和绝对速度、零速短横、单向弧线与错位标签、窄栏箭头优先。QA 使用同态 Editor Game／Player 成对帧核对只切换 Scene overlay 时各自 RGBA 零差异。
- 本子单未生成截图、JSON 或导出包。下游离屏产物写至 `tmp/docs-artifacts/` 对应任务目录。
