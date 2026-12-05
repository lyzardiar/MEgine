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
| `cargo check -p me-script --message-format=short` | 退出 0。 |
| `cargo test -p me-script -q virtual_list_` | 重测退出 0，3 通过、0 失败。回滚测试为每个故障独立创建行为实例。 |
| `cargo test -p me-scene -q virtual_list_script_` | 首轮退出 1，未进入用例。已修正适配中的 `TextEdit` 类型名。隔离快照同时报告 `vl-scene` 旧档转换缺 `ui_virtual_list`、`Without` 未导入及测试映射类型缺标注，集成以同轮修复后的提交为准。 |
| 在 `adapter-check` 执行 `cargo test -p me-scene -q virtual_list_script_` | 修复 `World` 借用后退出 0，2 通过、0 失败。覆盖场景数据与行实例身份独立、行内前序查找、祖先活动检查和密码掩码。 |

## 合入与批次验证

- 同批纳入 `vl-scene` 组件和 `vl-runtime` 消费端。运行态按序调用 `VirtualListScriptQueue::drain_scrolls`，对账前调用 `take_data_cause` 并将原因传回 `dispatch_virtual_list_row`。实际滚动钳制、实例回收与过期输入取消由运行态完成。
- 由集成批次执行同帧滚动、重绑与按压取消，以及 Editor / Player 双端验收。QuickJS 接口覆盖原生脚本运行时。
- 组合快照目录为 `tmp/docs-artifacts/subtask_c36ff01e/scene-check/`。另在 `tmp/docs-artifacts/subtask_c36ff01e/adapter-check/` 隔离场景适配检查，仅带入运行数据组件及其 UI 类型。隔离工程复用共享 target，曾命中旧 `me-script` 产物而退出 1。给隔离副本单独标记版本后，同一命令首次重测退出 1，`autocfg` 写入共享 target 依赖文件时报告路径不存在（Windows 错误 3）。
- 队列重试恢复共享产物后，场景适配编译因 `World` 借用重叠退出 1（E0502）。已在可变借用前读取静态行数，末轮定向用例通过。
