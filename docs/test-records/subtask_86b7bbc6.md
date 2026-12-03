# subtask_86b7bbc6 · Animator 侧栏与撤销事务

规格基线为 `9cafe494` 的 BT1-01，侧栏交互图例为 `b66d4c6`。定向检查使用共享运行时候选 `37f484e`，写入验证在任务隔离工程完成。

## 变更范围

- `crates/me-editor/src/inspector_anim2d_blend.rs` 和其子目录实现混合树作者态、控件输入和定向用例。
- `crates/me-editor/src/inspector_anim2d.rs` 将合法变更写入 ControllerDoc 历史，并统一保护树的 Float 绑定。
- `crates/me-editor/src/animator_panel.rs` 与编辑器输入、菜单、时间线及工作区接线复用现有 Controller 和 CanvasPicker，读取 Play 的共享固定步快照。
- `crates/me-ui/src/tree.rs`、`crates/me-ui/src/paint.rs` 支持控件覆盖可访问名称，删除按钮据此携带阈值与 Clip。

## 定向验证

- `git diff --cached --check`，退出 0。提交门禁最初发现 `controls.rs` 超出硬上限 1 行，调整相邻空行后架构和资产配对检查均通过。实现提交 `f391e833e6610b5ac3b2833cb4fc653740b58223` 与父分支 `f5b93859f86c5808899fce3b2e8292cfb921e36b` 的 `git merge-tree --write-tree` 退出 0。
- 定向命令为 `cargo test --locked --offline -q -p me-editor --bin me-editor --message-format=short -- inspector_anim2d::blend::tests --test-threads=1`。用 `crew-build -- pwsh -NoProfile -File tmp/docs-artifacts/subtask_86b7bbc6/verify-managed.ps1` 在锁内刷新包入口时间戳，避免跨工作树复用旧测试二进制。
- 首次常规命令返回 0 用例，该回执无效。锁内首轮为 1 通过、2 失败，退出 1，定位到 Taffy 尺寸同步和窄栏 Tab 顺序。`tmp/docs-artifacts/subtask_86b7bbc6/test-managed-first.log` 的 SHA-256 为 `D0B8B7BFD06699F0401A0B01A9CAF3DF8A028E89002245BED626C998B048A08F`。
- 第二轮为 2 通过、1 失败，退出 1。尺寸与 Tab 顺序通过。测试滚轮输入越过 Cancel，已改按控件位置滚动并增加命中断言。`tmp/docs-artifacts/subtask_86b7bbc6/test-managed-second.log` 的 SHA-256 为 `5E3DB156BD49E15C16B3E1A47F6D21E452115BD67A0973DE00B6979FD3A3B6BF`。
- 第三轮为 3 通过、0 失败，退出 0，测试执行 0.15 s。`tmp/docs-artifacts/subtask_86b7bbc6/test-managed.log` 的 SHA-256 为 `F63D021A41DED22904CB0022DF1E9AF12EAEE20CE56CAFB3B49C6A56A9A16DC1`。
- 共享运行时验证输入逐文件与 `37f484e` 一致，临时副本已清理。用例通过合法草稿、原 Clip 回退、Undo／Redo、保存重开、拒绝事务、键盘返焦、228 px 布局、200 px 布局和滚动命中，以及 Play F0、F1、Pause 和 Stop 断言。

## 待批次验证

- 在集成候选上执行 BT1-01／BT1-04 的 228 px 与 200 px 离屏走查，以及 F2／F4 的 Editor Game、Player trace 对账。分辨率裁切和长名称显示以离屏候选为准。
