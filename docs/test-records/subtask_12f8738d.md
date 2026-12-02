# Scrollbar 共享焦点与无障碍语义

- `crates/me-ui-bridge/src/{canvas_focus,canvas_group}.rs` 根据同帧 Scrollbar 状态准入焦点，Handle 及其呈现子树退出候选。布局失效时沿用 Canvas 同帧清理及焦点恢复顺序。
- `crates/me-ui-bridge/src/canvas_a11y.rs` 和 `canvas_a11y/semantics.rs` 发布根的角色、名称、方向、百分比和禁用态。仅将有效目标关联至本次发布的节点。辅助功能请求在消费时重验，再由统一的 `set_scrollbar_progress` 提交。
- `crates/me-ui-bridge/src/canvas_a11y/tests.rs` 和 `canvas_a11y/tests/scrollbar.rs` 覆盖 SB-05／06 的根焦点、Handle 排除、目标关联、单轴单次变更、重复请求、无行程、禁用和断链。

## 单包验证

命令为 `cargo test --locked --offline -q -p me-ui-bridge --lib --message-format=short canvas_a11y::tests`。产物根目录为 `tmp/docs-artifacts/canvas-scrollbar/subtask_12f8738d/`。

当前检查已进入共享构建队列。与布局、路由联编的输入文件指纹见 `companion-inputs.sha256`，执行日志为 `semantic-tests.log`。

## 待批次验证

- 同提交 Editor／Player Release 按 [Scrollbar 规格 §6](../designs/canvas-scrollbar.md#6-候选与证据) 和 [UE SB-05～07](../designs/canvas-scrollbar-ue.md#sb-0507-离屏验收交接) 验证重绑、键盘与手柄输入、焦点轮廓和同帧语义发布。
- 组合风险集中在布局状态、动作入队与宿主语义树同步的顺序。双端核对失效帧的焦点、可执行动作和有效目标关联，恢复目标后重新验证相应焦点及调整。
