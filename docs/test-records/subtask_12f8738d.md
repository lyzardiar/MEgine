# Scrollbar 共享焦点与无障碍语义

- `crates/me-ui-bridge/src/{canvas_focus,canvas_group}.rs` 根据同帧 Scrollbar 状态准入焦点，Handle 及其呈现子树退出候选。布局失效时沿用 Canvas 同帧清理及焦点恢复顺序。
- `crates/me-ui-bridge/src/canvas_a11y.rs` 和 `canvas_a11y/semantics.rs` 发布根的角色、名称、方向、百分比和禁用态。仅将有效目标关联至本次发布的节点。辅助功能请求在消费时重验，再由统一的 `set_scrollbar_progress` 提交。
- `crates/me-ui-bridge/src/canvas_a11y/tests.rs` 和 `canvas_a11y/tests/scrollbar.rs` 覆盖 SB-05／06 的根焦点、Handle 排除、目标关联、单轴单次变更、重复请求、无行程、禁用和断链。

## 单包验证

命令为 `cargo test --locked --offline -q -p me-ui-bridge --lib --message-format=short canvas_a11y::tests`。产物根目录为 `tmp/docs-artifacts/canvas-scrollbar/subtask_12f8738d/`。

首轮联编退出 101。布局快照在 `canvas_scrollbar.rs` 写入 `CanvasNode` 的私有字段，报三处 E0616。原联编输入指纹与日志为 `companion-inputs.sha256` 和 `semantic-tests.log`。布局子单将写入移至字段所在模块后，更新联编输入并提交同命令复跑，回执分别为 `companion-retry-inputs.sha256` 和 `semantic-tests-retry.log`。

复跑的九个依赖源码文件与布局 `406594d` 和路由 `2913f1f` 的合流树一致。父候选 `3fc4c30` 的 `lib.rs` 已注册路由模块，本单补齐 `canvas_scrollbar` 模块注册和 `CanvasScrollbarStatus`／`CanvasScrollbarIssue` 导出，与联编输入一致。

第二轮在 `crates/me-ui-bridge/src/canvas_scrollbar.rs:232` 和 `:257` 报 E0422／E0433，退出 101。两个位置位于布局单的 `#[cfg(test)]` 模块。联编末轮补充的 `UiImage` 导入已核对与布局单修复提交 `aaa72c5` 一致。该轮输入指纹和日志为 `companion-final-inputs.sha256`、`semantic-tests-final.log`。

路由子单复用本单首版运行时代码执行 `cargo test -q -p me-ui-bridge --test canvas_scrollbar_runtime`。其 9 项通过、1 项失败，退出 101。SB-05 断链节点仍可读却收到 `Stale`。本单为可见 Scrollbar 保留准入记录，禁用、零行程和断链的动作预备返回 `Unsupported`，排队后失效的请求仍会重验并拒绝。初次集成回执保存在 `companion-sb05-before.log`，本单语义用例补齐拒绝类型断言。

与父分支 `3fc4c30` 试合入通过。合流树 `c7671d64669ffe7f1cf6f061eba48e3830929b7b` 的十个联编依赖文件与末轮快照逐个匹配。语义用例首次运行 8 项通过、1 项失败，退出 101。轴隔离用例使用作者偏移推断水平初始进度，实际布局值与断言不符。已改为用统一入口建立水平 25% 前置值，再读取并验证纵向调整前后的水平值。修正后执行同一条定向命令，日志为 `semantic-tests-fixture.log`。

最终定向复跑 **9 项通过、0 项失败，退出 0**。纵条 `SetValue(50)` 产生一条 Accessibility 来源的纵轴变更，达到 50% 和 150 px，横轴维持原值。重复请求、同值与失效动作不产生变更。禁用、断链、零行程同帧清焦，目标仅在发布树中可见时建立关联。日志 SHA-256 为 `973f03c2fc15bcf7d65def09a47c4cbc8c6c4a728ccb5e2fe030901bd7992b24`。与含绘制实现的父分支 `51deec5` 试合入通过，十个联编依赖文件仍逐个匹配。

## 待批次验证

- 同提交 Editor／Player Release 按 [Scrollbar 规格 §6](../designs/canvas-scrollbar.md#6-候选与证据) 和 [UE SB-05～07](../designs/canvas-scrollbar-ue.md#sb-0507-离屏验收交接) 验证重绑、键盘与手柄输入、焦点轮廓和同帧语义发布。
- 组合风险集中在布局状态、动作入队与宿主语义树同步的顺序。双端核对失效帧的焦点、可执行动作和有效目标关联，恢复目标后重新验证相应焦点及调整。
