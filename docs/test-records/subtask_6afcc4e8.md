# subtask_6afcc4e8 · Canvas EventTrigger 定槽回调

## 变更与验证范围

- `crates/me-script/src/canvas_trigger.rs` 提供单行派发、事件数据和调用结果。脚本签名为 `method(ctx, event)`，`this` 指向指定槽实例。
- `crates/me-script/src/callback.rs`、`lifecycle.rs`、`vm_runtime.rs`、`web_runtime.rs` 和 `lib.rs` 接入实时接收者校验、VM 调用进入标记、独立冻结参数、事务提交和槽故障隔离。
- `crates/me-script/src/canvas_trigger_tests.rs` 和 `lifecycle_tests.rs` 覆盖 ET-05 的五种失效、全有效、首次抛错后的继续派发，以及不同类型的事件参数。额外区分非函数属性、方法查找抛错、前一行回调造成的目标失活和会话未启动。

## 单包检查

- `cargo test -p me-script --lib canvas_trigger_ -q` 通过受管构建队列使用主工作区 `target/`。通过 `2`、失败 `0`、过滤 `85`，测试执行 `0.62 s`，退出码 `0`。
- `git diff --cached --check` 通过，退出码 `0`。`git diff --cached --name-status -- docs` 仅列出本测试记录，退出码 `0`。

## 待批次验证

- `me-scene` 已依赖 `me-script`。集成时由场景模块重导出 `me_script::CanvasTriggerKind`，路由直接传递 `kind`。同一枚举同时用于场景绑定和脚本事件。
- 共享路由需核对来源资格重验、同会话跳过诊断去重、真实输入样本的动作和回调顺序，以及 Editor Game 与 Player 的 JSON 行对账。浏览器 VM 分支随集成批次验证。
- 本次定向用例的临时项目由测试自行删除。本地证据为受管队列的测试输出，无独立产物文件。
