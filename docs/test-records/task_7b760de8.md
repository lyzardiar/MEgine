# task_7b760de8｜热重载暂停与拒绝反馈复审

沿用 [热重载规格 §3～4](../designs/script-play-hot-reload.md)。使用 QA `2525847` 交接的 Windows x64 MSVC Release Editor `90358bd0259b7f402fb61c5ccd723c4ff59e62d6`。复算 Editor、发布清单、QA 回放、交接抓帧与失败首轮回执指纹，17 个夹具输入与冻结提交逐字节一致。同步提交 `f57f0ba` 已包含本轮抓取的 `origin/rewrite/v2@7b85a71`。历史台账保留 `559eb68` 的失败对照和既有通过项，上游 QA 记录见 [task_f86a7a81.md](task_f86a7a81.md)。本次仅新增此任务记录。

| 检查项 | 实际判定 |
| --- | --- |
| HR-02 拒绝反馈与双入口目标 | 通过。宿主操作拒绝显示 `Rejected · onStart`，Inspector 的 Open Source 与 Console 的 IDE 动作处理器均生成 `--reuse-window --goto …/B.ts:12:63`。初始化直接抛错与 TS 语法失败的双入口目标分别为 `B.ts:12:49`、`step.ts:2:21`。旧候选把 `eval_script:111:82` 选作主位置，本轮完整栈内容与旧记录一致。 |
| HR-02 与 HR-03 拒绝原子性及恢复 | 通过。F4 A 的 X=22、计数 4，活动代 [1,1,0]，无候选生命周期／动画新增提交。修复后 F5 三组均为 Applied、Recovered，X=122、计数 5，同指纹再次通知零提交。 |
| HR-06 暂停与继续 | 通过。Editor 暂停回执为 `Gate(EditorPaused)`，手动 F3 沿用 Rev1，正常 F4 应用 Rev2。DAP F2 暂停为 Pending，保留旧栈与变量，Continue 后发布一次并重绑断点，`sharedDelta=10`。Frame Debugger 冻结提示沿用上一轮源码核对。 |
| HR-04 重新 Play 提示 | 通过。共享全局依赖回执为 `Rejected / SharedGlobal`，提示「停止后重新 Play 生效」，F3 仍执行 Rev1。 |
| HR-06 Stop | 通过。Pending 下 Stop 零提交，失效旧观察票据并清空运行时状态，恢复 X=0、speed=7、选中 A、脏标与 Undo／Redo。再次 Play 从磁盘 Rev2 的干净状态开始。 |
| 两处导航按钮取证 | 两张 1280×1080 离屏图确认 `ScriptReloadSource_12` 与 `ConsoleOpenIdeBtn` 及作者位置完整可见。按钮矩形分别为 [13,842,108,22] 和 [901,967,98,20]，与 QA 回执一致。固定入口直接调用正式动作处理器并拦截 IDE 启动参数。指针命中派发和实际 VS Code 光标跳转未执行，截图状态栏的 Opened 文案来自取证回调的成功返回。 |

查看的实现路径包括 `crates/me-editor/src/headless_script_hot_reload.rs`、`crates/me-editor/src/headless_script_hot_reload/capture.rs`、`crates/me-editor/src/inspector_script_input.rs`、`crates/me-editor/src/script_debug_ui/console.rs`、`crates/me-editor/src/script_debug_ui/navigation.rs` 和 `crates/me-editor/src/controls.rs`。

从任务工作树根运行。取 `$editor` 为 QA 交接的 `editor.path`，取 `$out` 为主工作区 `tmp/docs-artifacts/testing-batches/script-play-hot-reload/task_7b760de8/review-90358bd` 的绝对路径。本轮未重建候选。

```powershell
& $editor --nographics --verify-script-hot-reload "$out/replay" --capture-hr02
python -B "$out/verify-review.py" $out
```

- 无头回放退出 0，共 41 条记录，三个双入口断言和两处抓帧断言均通过。独立复核退出 0。原始截图、缩略图、命令、退出码和哈希见 [本轮回执](../../tmp/docs-artifacts/testing-batches/script-play-hot-reload/task_7b760de8/review-90358bd/receipt.json)。
- 批次补证范围为 Windows x64 MSVC Release Editor 的 HR-02 动作级输入。让无头取证入口使用实际 UiTree 热区中心注入指针事件，并在正式 IDE 启动适配器处校验文件、行、列，覆盖事件路由风险。实际 VS Code 光标落点另需允许启动原生 IDE 的验证环境。本轮 D12、Player 与动画沿用原 QA 通过证据。
