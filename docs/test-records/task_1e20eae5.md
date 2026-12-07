# Canvas EventTrigger 按钮确认期间的右键路由

接续 `task_9ef8e5c7` 的共享路由。`task_02ea7c1c` 回执 `3dd3b91` 记录了 ET-04 双端回放退出 `0`，以及焦点用例在 `canvas_focus_tests.rs:108` 退出 `1`。当时的组合断言未分别输出右键消费和点击。

## 变更范围

- `crates/me-ui-bridge/src/canvas_pointer.rs` 在按钮确认锁存期间将鼠标右键按下和释放透传，沿用既有指针取消路径。普通命中的五键归属及拖拽和下拉的优先路由仍由原分支处理。
- `crates/me-ui-bridge/src/canvas_focus_tests.rs` 记录右键消费和点击，覆盖确认期间的按下和释放、键盘和手柄确认、左键单次点击及重复提交抑制。
- 按 `docs/designs/canvas-event-trigger-round3.md` §2 和 ET-04 保持指针点击、内建动作及导航确认的既有分工。

## 验证

原始日志目录为主工作区 `tmp/docs-artifacts/task_1e20eae5/`。定向检查使用共享 `target/`，以 `$env:RUST_MIN_STACK='16777216'` 执行。

焦点用例复现命令为 `cargo test --locked --offline -q --message-format=short -p me-ui-bridge --lib same_physical_confirm_release_recovers_and_suppresses_pointer_duplicates -- --nocapture`。

- 修复前仅增加观测输出，右键按下 `consumed=true`、`click=None`。组合断言失败，0 通过、1 失败，Cargo 退出 `101`。`before.log` SHA-256 `36efc487b78bb2845e662109de8d048f3c6a3a133edaaf193c33fe6ced20805b`。
- 修复后右键按下和释放分别实测 `consumed=false`、`click=None`，键盘及手柄确认、左键单次点击、重复提交抑制及手柄断连均通过。1 通过、0 失败，Cargo 退出 `0`。`after.log` SHA-256 `9726ebcdb4b9aba400e3ad845218143c5a2ffe64b57ddc73325159dd1ac09bc2`。
- `cargo test --locked --offline -q --message-format=short -p me-ui-bridge --test canvas_event_trigger event_trigger_committed_route` 退出 `0`，1 通过、0 失败。覆盖 ET-04 共享层的顺序断言，C 内建按钮动作 3 次、Trigger Click 2 次，普通节点焦点返回 C。`et-04.log` SHA-256 `8bccc582b5edf80d8a0fed14d596334812e606a27f4588de23974485dd7b5f13`。
- `cargo test --locked --offline -q --message-format=short -p me-ui-bridge --test action_routing five_mouse_buttons_use_real_canvas_hit_and_keep_the_down_owner_until_up` 退出 `0`，1 通过、0 失败。普通命中的五键归属随按下保持至抬起。`mouse-ownership.log` SHA-256 `1bc24339f75d481f8afe91af54c53e82c41de0f3dd644de954ea33ad7e7f0d82`。
- `git diff --cached --check` 退出 `0`。`git diff --cached --name-status -- docs` 仅列出本任务记录。

## 待批次验证

由 QA 在包含本提交的冻结候选上复跑 ET-04 Editor／Player 离屏回放。`3dd3b91` 的结果是修复前的双端基线。此次风险集中在按钮确认与鼠标输入归属同时发生时的消费判定。
