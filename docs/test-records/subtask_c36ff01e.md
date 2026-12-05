# subtask_c36ff01e · Canvas 虚拟列表 QuickJS 接口

## 改动范围

- `crates/me-script/src/virtual_list_api.rs` 与 `virtual_list_api/quickjs.rs` 定义行数据、命令、滚动请求和冻结快照。`host_api.rs`、`host_api/bridge.rs`、`host_api/staging.rs`、`host_api.js`、`sdk_behavior.d.ts` 接入事务与 API。`callback.rs`、`session.rs`、`vm_runtime.rs` 接入四类列表宿主行为钩子。
- `crates/me-scene/src/script_host.rs` 与 `script_host/virtual_list.rs` 适配 `vl-scene` 的运行数据组件，维护索引与载荷修订号，按行子树前序查找，生成密码回调掩码。
- `crates/me-script/src/virtual_list_api/tests.rs` 和场景适配模块内测试覆盖强类型解码、`RangeError`、捕获异常后回滚、滚动顺序、只读调试、冻结回调、密码掩码、级联深度、有效行数与行内查找。

## 本次检查

| 命令或操作 | 结果 |
| --- | --- |
| `git diff --check` | 退出 0。 |
| `node --check crates/me-script/src/host_api.js` | 退出 0。 |
| Node 注入测试宿主，检查列表参数转发、上下文默认目标、空结果与身份深冻结 | 退出 0。 |
| `python scripts/check-arch.py` | 退出 0。26 个包通过，45 条文件行数软上限告警。`me-script` 依赖表无 `serde_json`。 |
| `cargo check -p me-script --message-format=short` | 已提交受管队列，等待结果。 |
| `cargo test -p me-script -q virtual_list_` | 已提交受管队列，等待结果。 |
| `cargo test -p me-scene -q virtual_list_script_` | 已提交受管队列，等待结果。隔离候选包含同轮 `vl-scene` 源码。 |

## 合入与批次验证

- 同批纳入 `vl-scene` 组件和 `vl-runtime` 消费端。运行态按序调用 `VirtualListScriptQueue::drain_scrolls`，对账前调用 `take_data_cause` 并将原因传回 `dispatch_virtual_list_row`。实际滚动钳制、实例回收与过期输入取消由运行态完成。
- 由集成批次执行同帧滚动、重绑与按压取消，以及 Editor / Player 双端验收。QuickJS 接口覆盖原生脚本运行时。
- 场景隔离检查目录 `tmp/docs-artifacts/subtask_c36ff01e/scene-check/`。目录包含同轮源码副本，后续整合应以合入后的源码为准再执行相关用例。
