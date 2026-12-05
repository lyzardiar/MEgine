# subtask_2fd01531 · Canvas 拖放编辑器作者入口

## 变更范围

- `crates/me-editor/src/inspector_drag_drop.rs`、`inspector_drag_drop_actions.rs` 及其子模块加入折叠面板、频道与事件配置、实体槽、命中与冲突诊断、Play 遥测及 Hierarchy 双徽标。
- `canvas_menus.rs`、`canvas_ops.rs`、`panels.rs`、`inspector_2d.rs`、`inspector_2d_actions.rs`、`inspector_actions.rs`、`inspector_canvas_control_actions.rs` 及其子模块、`inspector_canvas_controls/appearance.rs`、`controls.rs`、`canvas_color.rs`、`color_picker.rs`、`main.rs` 复用现有菜单、事务、命中和颜色拾取器。
- Action ID 为 `Add2D_DragSource`、`Add2D_DropZone`、`Menu_CreateUiDragItem`、`Menu_CreateUiDropZone`。挂载走归档组件事务，样板和所需默认 Canvas 同批创建。`controls.rs` 2 增 2 删，`scene_ops.rs` 无差异。

## 定向检查

| 命令 | 实际结果 | 退出码 |
| --- | --- | --- |
| `git diff --cached --check` | 通过 | 0 |
| `python scripts/check-arch.py` | 临时依赖快照下通过，覆盖 26 个 crate，46 条文件行数软门槛告警 | 0 |
| `npm run check:asset-meta` | 98 个受支持资产，缺失、未跟踪和错误各 0 | 0 |
| `rustfmt --edition 2024 --emit stdout --config skip_children=true <暂存的 Rust 路径>` | 20 个变更文件均可解析 | 0 |
| `cargo check -p me-editor --tests --message-format=short` | 第一轮临时依赖快照在 `me-scene/src/canvas_drag_drop.rs:136–137` 报两处 `E0061`。归档提交 `19ff9e5` 已修正旧快照的参数数量。日志 `cargo-check.log`，依赖快照 SHA-256 `b51d19a8b00f6523ec5424ec22897d65b26064c321b856c7c0dec653355e34ce` | 101 |
| `cargo check -p me-editor --tests --message-format=short` | 固定依赖 `19ff9e5`、`9eaa3ed`、`ada6461` 下推进至 `me-editor`，发现一处 `E0609`。本分支已将滑条冲突检查改为使用 `UiSlider::interactable`。日志 `cargo-check-commits.log`，依赖快照 SHA-256 `0c96a14f767785ad4c00aa5bbff7ce36fafcd3bd1e5a83bc8f497a5a2caf7222` | 101 |
| `git merge-tree --write-tree --name-only a8b8706 ad61427` | 作者入口提交与包含归档及运行时依赖的父分支集成候选无文本冲突 | 0 |
| `cargo test -p me-editor drag_drop_editor -q` | 同一固定依赖下编译成功，2 通过，1 失败。样板用例的分配器实体总数断言失败，已改为直接核验 Undo 后样板和自动创建的 Canvas 都被移除。日志 `cargo-test.log` | 101 |
| `cargo test -p me-editor drag_drop_editor -q` | 修正断言后用同一固定依赖重跑，3 通过，0 失败，360 项按过滤器排除。日志 `cargo-test-recheck.log` 的 SHA-256 为 `49299272c6963ac129b4f9b8f176ebc7a5362d45d5bc24e953501a21fadf8041` | 0 |

## 待批次验证与风险

- 在冻结的集成候选上按 UE 规格复验真实菜单点击、双分辨率夹具、Play → Stop 和视觉呈现。
- 终态遥测读取运行时保留的有界只读轨迹。同类实体重名时隐藏终态行，以避免显示另一实体的结果。累计计数仍按实体读取。
- 本地原始回执位于 `tmp/docs-artifacts/subtask_2fd01531/`。
