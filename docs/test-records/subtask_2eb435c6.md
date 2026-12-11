# subtask_2eb435c6 · Canvas 拖放脚本派发

## 变更与接口

- `crates/me-base/src/script_hooks.rs` 和 `crates/me-script/src/callback.rs` 注册八个组件钩子及 `onCanvasDragAction`。
- `crates/me-script/src/drag_drop.rs` 导出 `dispatch_canvas_drag_event(world, entity, route, event)`。`entity` 为当前来源或接收区实体，`route` 为可选的 `(目标实体, fn_name)`，由运行时按声明式绑定解析，未指定目标时传入根画布。事件使用 `u64` 指针 ID，运行时前置阶段以 `Pending` 表示尚未结算。
- `crates/me-script/src/lifecycle/drag_drop.rs` 在 `Drop` 时先执行声明式路由，再执行接收区健康槽。回调共享投递前的 ECS 快照。任一显式 `false`、脚本异常或 QuickJS 超时使失败槽熔断，同次投递的全部宿主暂存写入被丢弃，并返回 `RejectedByScript`。当返回 `Accepted` 时，脚本写入已提交，运行时随后递增计数、执行内置动作并发出终态。其他拖放阶段沿用逐槽提交。
- `crates/me-script/src/host_api.rs` 的 `get_drag_source`、`get_drop_zone` 和 `apply_canvas_drag` 供场景宿主映射归档组件。运行时联调分支已接入相同接口，写入侧复用归档组件所用的频道和载荷清洗函数，`ScriptDropZoneState.drop_count` 读取运行时计数。
- `crates/me-script/src/host_api.js`、`host_api/dispatch/drag_drop.rs`、`host_api/web_dispatch.rs`、`host_api/staging.rs`、`vm_runtime.rs`、`web_runtime.rs` 和 `sdk_behavior.d.ts` 提供冻结事件、宿主读写和 SDK 类型。QuickJS 使用类型化对象构造。

## 验证

- `git diff --check`，退出码 0。
- `node --check crates/me-script/src/host_api.js`，退出码 0。
- `node -` 使用模拟宿主校验 JS 包装层，退出码 0，7/7 个调用参数匹配，来源状态、接收区状态和频道列表均被冻结。
- `rustfmt --edition 2024 --config skip_children=true --emit stdout <路径>`，15 个变更 Rust 文件解析通过，退出码 0。
- `cargo check -p me-script --message-format=short`，通过，退出码 0。工作区既有 `me-nav` 清单警告。
- `cargo test -q -p me-script --lib canvas_drag_drop_rolls_back_all_writes_and_fuses_only_the_failing_slot` 已提交受管队列，交付前未返回测试结果或退出码。用例覆盖冻结、路由、显式否决、异常、超时、跨槽回滚、健康槽继续处理和隐式接受。

## 待批次验证

合入场景宿主与运行时派发后，验证 `BeginDrag` 提交后重新读取载荷、`Drop` 否决后保留计数与内置动作前的世界状态，以及 `EndDrag` 观察终态与最终计数。浏览器端回归和既有 Canvas 回调集成回归随批次运行。局部验证通过控制台记录，无额外本地产物。
