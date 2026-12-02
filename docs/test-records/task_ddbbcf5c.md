# task_ddbbcf5c · Canvas Scrollbar 共享运行时与单次路由

## 合流范围

- 父分支已包含几何 `3ea9c3b`、输入 `748cfc0`、绘制 `1153c79`、焦点／语义 `e422c75` 和共用夹具 `acb5e50`。组件与归档使用已签收的 `85ff6c3`。
- `crates/me-ui-bridge/src/{canvas,canvas_nodes,canvas_scrollbar,canvas_scroll,canvas_fit_scroll}.rs` 派生同帧轨道与手柄几何，常规和 fitted ScrollRect 共用单轴进度与静默尺寸同步规则。
- `crates/me-ui-bridge/src/{canvas_scrollbar_input,canvas_input,canvas_pointer,canvas_nav_input,lib}.rs` 接入共享指针、滚轮和导航。视口滚轮与内容拖拽沿用 ScrollRect 路由，账本按样本、稳定 ID 和轴发布实际变化。
- `crates/me-ui-bridge/src/{canvas_focus,canvas_group,canvas_a11y,canvas_draw}.rs` 及其子模块消费同一帧几何与焦点状态。Game 和 Player 共用绘制流，语义动作走统一设值入口。

## 定向检查

- 验证输入为 `d17747cf48fb780f290339efd2ece59cfada42d5`，Git 树为 `604a0e215fde7a02ed47409348355246b8c41ee7`。五个子单均通过祖先关系检查，`git diff 46079a5 HEAD --check -- crates/me-ui-bridge` 退出 0。
- 相对基线 `7a5dca43dead4b03937fdee2e7ce10ca128f619c` 的 `git merge-tree --write-tree origin/rewrite/v2 HEAD` 退出 0，试合入树与验证输入一致。
- `docs/designs/canvas-scrollbar-ue.md` 的 Git blob 为 `a3f2074aa0fdec14876c2a5d67025257b4f789dd`，与签收提交 `250b690` 一致。
- 使用共享 `target/` 执行 `cargo test --locked --offline -q -p me-ui-bridge --test canvas_scrollbar_runtime`，**9 通过、0 失败，退出 0**。夹具报一条未使用局部变量警告。日志为 `tmp/docs-artifacts/task_ddbbcf5c/scrollbar-runtime.log`，SHA-256 为 `bd9ce7ab31818f5cf6523d05c0e314c40443170501e9e4a4b05c991443a59f05`。
- `crates/me-ui-bridge/tests/canvas_scrollbar_runtime.rs` 覆盖 SB-01～06 和 SB-07 的运行时轨道拾取。两轴视口 100 px、内容 400 px、轨道 200 px 时手柄为 25%（50 px），进度 0.5 对应选中轴位移 150 px。视口滚轮、手柄拖动与轨道滚轮逐样本分别只记一条变更，镜像同步，未选轴保持原值。常规与 fitted 路径缩放和零溢出均静默，尺寸变化或目标停用／删除仅取消一次。旧 Release 无写入，断链 Undo 后恢复已保存位置，焦点与语义从同帧读取。
- 子单已有定向回执为几何 1 项、共享绘制与离屏像素 3 项、无障碍 9 项通过。分别见 `subtask_ac82f7f9.md`、`subtask_5ddc974b.md` 和 `subtask_12f8738d.md`。
- 场景夹具位于 `assets/canvas-scrollbar/assets/scenes/`。SHA-256 依次为 `Main.mscene.ron` 的 `7cd4cfb489106880bade06e5fc542d824dcb2d21cd41e7703153d2d7b797952f`、`Legacy39.mscene.ron` 的 `7fa0aabe9d074be86a096e726967c520dff378df22c5b912de1f2b301befaf67`、`Legacy39.mscene.bin` 的 `03d7c7e60578b8e3d39f02e0d9605491f394c72e1417cd553aeaf725917ab7eb`。

## 候选交接

- Inspector 和双端探针通过 `CanvasFrame::scrollbar_status` 读取根轨道 Y-up 局部矩形、轴、有效进度、尺寸、溢出及类型化故障。主动调整使用 `set_scrollbar_progress`。逐样本用 `take_scrollbar_changes` 取走账本，并用 `active_scrollbar_drag` 读取当前捕获。记录含稳定 ID、轴、旧值、新值与来源。
- `task_e7783d35` 在作者入口合入后，按 [主规格 §6](../designs/canvas-scrollbar.md#6-候选与证据) 由同一集成提交构建 Release Editor／Player，验证运行输入、绘制和宿主 Play／Stop。SB-05～07 的同帧状态、焦点、语义、取消、200 px 实际热区及离屏抓帧交 `task_8128b0f1` 复用同一候选。
