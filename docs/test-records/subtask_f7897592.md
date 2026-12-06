# Hub 置顶控件、命中与焦点

任务 `subtask_f7897592`，对应置顶规格 §2–3 与 UE §1–2。候选与状态子单 `subtask_36725027` 一并集成。

- `crates/me-hub/src/projects_view.rs` 提供筛选控件、图钉、行菜单和两种空态。工具栏与行菜单换行后的高度都计入列表预算。
- `crates/me-hub/src/shell.rs`、`input.rs`、`window.rs` 将布局中的工程根与显式目标值用于正式鼠标和键盘分发。成功重排后按工程根返还焦点，隐藏后回到筛选按钮。
- `crates/me-hub/src/detail_scroll.rs` 新增 HPIN-05 与 HPIN-06 定向用例，更新已有行菜单 Tab 顺序断言。

## 本次验证

- `git diff --cached --check` 和 `git diff --cached --name-status -- docs` 均退出 0，暂存文档仅本任务记录。
- 在集成候选 `459497d` 上运行 `cargo test -q -p me-hub shell::detail_scroll::input_tests -- --nocapture`，复用共享 Debug 缓存，退出 0，5 通过、0 失败、59 个过滤。覆盖过期布局的工程根与显式值、锁失败重试、工程已移除、两种空态、重排与隐藏后的焦点、窄窗 Add 菜单和行菜单命中。几何检查覆盖 `1120×720 @100%`、`680×560 @100%`、`640×480 @100%`、`640×480 @150%` 及触发行菜单换行的 `760×480 @100%`。夹具的占位场景打印 `SceneMetaMissing`，测试用例完成并通过。
- `git merge-tree --write-tree agentcrew/task_8d048643 HEAD` 退出 0。合入差异仅含本单的五个 Rust 文件和本记录。
- 离屏入口子单 `da8b1b6` 使用本单早一版源码和状态提交 `96c1679` 验证了 HPIN-06 四档窗口，退出 0。Debug Hub SHA-256 前 12 位为 `928a32bc2f7b`，证据在主工作区 `tmp/docs-artifacts/subtask_010e7553/`。

## 待批次验证

QA 在集成候选执行 `--verify-hub-pinning-ui` 留存离屏画面、几何与交互轨迹，并在同一冻结候选完成 HPIN-07 双端启动。本单的单元测试使用 `tmp/docs-artifacts/hub-input-*` 存放独立夹具，退出后清理。
