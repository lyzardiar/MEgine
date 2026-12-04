# subtask_5d9ec803 · 脚本动作查询与重绑事务

## 变更与联调契约

- `crates/me-script/src/action_input.rs`、`lib.rs` 导出 `ScriptActionState`。宿主插入 `ScriptActionState::new(evaluator, override_path)`，使用 `evaluator()`、`evaluator_mut()` 访问当前会话的求值器，并在输入与脚本回调结束后调用 `flush_save()`。路径为 `None` 时覆盖保留在当前会话，磁盘写失败时保留待保存请求。
- `crates/me-script/src/host_api/actions.rs`、`host_api/staging.rs`、`host_api/bridge.rs`、`host_api.rs` 在回调内共享只读快照，第一次写入时复制完整求值状态。成功时提交求值状态与待保存标记，后续同帧回调立即可见。抛错或超时时丢弃副本和待保存标记。
- `crates/me-script/src/host_api.js`、`sdk_behavior.d.ts` 提供 QuickJS 的 `ME.input`、`ctx.input` 及冻结监听状态对象。绑定规格通过物理键枚举解析，运行时数据直接构造原生 JS 对象。
- action-route 提供 `ActionEvaluator: Clone`、`ActionEvaluator::is_action_map_enabled(&self, map_name: &str) -> bool` 和 `InputBinding::label(self) -> String`。克隆需保留在途监听、物理锁存、当前帧边沿和组状态，供回调内真实冲突判定和完整回滚。

## 定向检查

- `crates/me-script/src/action_input_tests.rs`、`lifecycle_tests.rs` 覆盖同帧全局与组件 Canvas 回调、参数异常、监听与取消、冲突判定、三级恢复、帧末保存及会话内存保存。
- `node --check crates/me-script/src/host_api.js` 退出码 0。Node 桥接行为检查退出码 0，验证参数转发、回调令牌和冻结对象，回执位于 `tmp/docs-artifacts/subtask_5d9ec803/host-js.log`。

## 待批次验证

- action-route 合入平台接口及 Editor／Player 帧末钩子后，基于同一集成提交执行 `cargo test --locked -q -p me-script --lib action_input_`，再由 QA 跑共享离屏回放。验证 Editor 无覆盖路径与 Player 原子 RON 保存、按实际回放事件顺序触发的同帧回调提交。
