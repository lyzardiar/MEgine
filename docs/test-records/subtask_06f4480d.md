# subtask_06f4480d · 复合碰撞体 2D 组和来源 Inspector

## 实现范围

- `crates/me-editor/src/physics_2d/composite.rs` 连接 Physics 2D 添加菜单、归组命令与发布状态。编辑态和 Play／Pause 读取 `composite_scene::frame`，稳定引用按代际实体和场景 ID 解析。
- `crates/me-editor/src/physics_2d/composite_form.rs` 和 `composite_picker.rs` 实现组配置、成员定位、批量草稿及来源面板。正文按实际面板宽度和内边距折行，成员和来源操作逐行布局。禁用控件透传并从键盘顺序移除，定位仍可使用。
- `physics_2d.rs`、`physics_2d/{form,focus,joints,popup}.rs`、`controls.rs`、`keyboard.rs`、`menus.rs`、`scene_document.rs`、`state.rs` 和 `theme_ext.rs` 接入现有菜单、数值表单、层掩码、鼠标、滚轮和键盘路由。一个确认将新增与清除合成一份场景事务，同值和取消无事务。拒绝保留相应来源及原因。

## 探针入口

- 菜单 `P2AddCompositeCollider2D`，组操作 `P2CompositeSelectMembers`、`P2CompositeLocateMember_<stable_id>`，来源操作 `P2CompositeLocateGroup`、`P2CompositeChangeGroup`、`P2CompositeClearGroup`、`P2CompositeAuthoredSource`。
- 选择器 `P2CompositeOption_<stable_id>`、`P2CompositeApply`、`P2CompositeCancel`。状态节点为 `P2CompositeGroupStatus`、`P2CompositeGroupReason`、`P2CompositeGroupReference`、`P2CompositeSourceStatus`、`P2CompositeSourceReason`。续行使用 `::line_<n>`。

## 验证

- `cargo check --locked --offline -p me-editor --message-format=short` 复用共享 `target/` 并临时接入同轮 archive 和 preview 工作快照，退出码为 0，Cargo 用时 1 分 22 秒。随后移除本单新增的未使用导入，并将指针焦点逻辑移入 Physics 2D 模块。收尾改动通过语法和差异检查。另一条 Cargo 警告来自 `polygon_vertices.rs` 的未读字段。日志保存于主工作区 `tmp/docs-artifacts/composite-collider-2d/subtask_06f4480d/cargo-check.txt`，SHA-256 为 `af08f8f6a873eff002967b8663499ee09b2d0f34d2bb62cc2bf8aa6f16e89665`。
- `rustfmt --edition 2024 --config skip_children=true --emit stdout --quiet <本单 Rust 路径>` 用于语法解析，`git diff --check` 用于差异完整性检查，两项退出码均为 0。与 CO-07 探针静态对齐了 9 个操作入口和 4 个状态节点。
- 首次提交门禁因 `controls.rs` 为 1004 行退出 1。移出焦点逻辑后该文件为 1000 行，`python scripts/check-arch.py` 退出 0。
- 批次验收使用同候选的 `--nographics --verify-composite-collider-2d`。CO-07 覆盖 `880×640` 视口、200 px 停靠 Inspector、实际裁剪中心／图标／边外点、滚动揭示、Undo 深度以及 Play／Pause／Stop。CO-UE-03 复用候选证据。
- 集成风险集中于新场景记录 ID 分配和 Undo 恢复后的稳定绑定，以及实际停靠尺寸下的折行和键盘焦点揭示。
