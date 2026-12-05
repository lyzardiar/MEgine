# subtask_95c31fe1 输入动作共享路由与回放

## 变更范围

- `crates/me-ui-bridge/src/input_actions.rs`、`canvas_pointer.rs` 和 `lib.rs` 提供双端逐事件路由、帧生命周期及五键命中归属。
- `crates/me-ui-bridge/src/canvas_replay.rs` 和 `canvas_replay/actions.rs` 提供共用 RON 解析及动作检查点。事件列表和标签列表按顺序比较，按住动作按集合语义比较，省略字段表示跳过断言。
- `crates/me-platform/src/action_eval.rs` 和 `action_model.rs` 提供实时监听权、硬件修饰键样本、按住动作查询和规范标签。Editor 屏幕阅读器及 Player 的旧 Canvas 回放两处穷尽匹配已兼容 `FocusGained`。
- `crates/me-ui-bridge/tests/action_routing.rs` 覆盖同帧监听与恢复默认、Canvas 五键归属、导航修饰键、IME、失焦与捕获门控，以及检查点语义。

## Editor 与 Player 接入

1. 给 `GameActionRuntime` 传入 `ActionEvaluatorAccess`，从同一 `me_script::ScriptActionState` 借用求值器。由脚本状态持有覆盖路径及保存事务。
2. 每个输入帧调用一次 `begin_frame`。通过 `set_enabled` 更新 Editor 捕获／暂停／停止门控，Player 启用后由窗口焦点控制。在清理回调中清空宿主 `InputState`、Canvas 捕获和 IME。失焦及回焦按原事件顺序送入 `route_event`，门关闭期间继续送入真实物理释放。Editor 通过 `host_reserved` 标记外壳保留事件。
3. 五个鼠标键都带视口坐标作为 `CanvasEvent::Pointer` 送入。回调同步执行 Canvas 路由和脚本点击，返回 `CanvasActionFeedback::from_canvas`。原生按键附带的可打印字符在同一个回调内提交。帧尾额外导航反馈可通过 `sync_canvas` 回写。固定更新和脚本更新前读取共享状态。
4. 后台入口使用 `load_action_acceptance`。逐帧送入 `ActionAcceptanceFrame::input` 后通过 `ActionObservation::read` 读取完整事件流、按住动作集合及观察槽位，调用 `ActionCheckpoint::assert_matches`。可用 `binding_slots()` 获取检查点要求的槽位；如验证整份观察标签表或显式空表，传入宿主实际观察的槽位。

## 上游夹具

用 `git show origin/agentcrew/task_01f33850:assets/input-action-bindings/repros/action-truth.ron` 核对。夹具 Git blob 为 `0c22c3caa206ee3b5276ee246e6909e89043a3e0`。第 15 行 F13 为 `FocusLost`，第 16 行 F14 的 `Frame` 直接从 `Press(130.0, 190.0)` 开始。夹具任务需在该 `Press` 前插入 `FocusGained`，Editor 后台宿主需恢复 Game 捕获后再送入点击。本分支保留真实窗口门控。

## 定向验证

- `git diff --check` 退出码 0。Rust 语法解析 `rustfmt --edition 2024 --config skip_children=true --emit stdout <本单 Rust 文件>` 退出码 0。证据为 `tmp/docs-artifacts/subtask_95c31fe1/static-checks.txt`。
- `git show origin/agentcrew/task_01f33850:assets/input-action-bindings/repros/action-truth.ron` 退出码 0，核对到 18 个检查点。证据为 `tmp/docs-artifacts/subtask_95c31fe1/fixture-audit.txt`。
- 首次 `cargo test -q -p me-ui-bridge --test action_routing` 退出码 1，复用了缺少本单新增接口的共享 `me-platform` 产物并报告 5 个 `E0599`。证据为 `tmp/docs-artifacts/subtask_95c31fe1/action-routing-first.log`。
- 通过 `crew-build -- pwsh -NoProfile -File tmp/docs-artifacts/subtask_95c31fe1/verify-action-routing.ps1` 在获得队列锁后刷新本单 Rust 源文件时间戳，继续复用共享缓存。脚本通过环境变量传入上游 RON 并运行 `cargo test -q -p me-ui-bridge --test action_routing -- --include-ignored`。退出码 0，5 项通过、0 项失败。日志为 `tmp/docs-artifacts/subtask_95c31fe1/action-routing.log`，SHA-256 为 `3c8f6c685bb58b50122c12f7d3061bed3f6c5be0ed8164ecaca473f904abe8f9`。
- 提交门禁架构检查通过，资产 sidecar 检查有 0 缺失、0 错误。
- 完整夹具解析可通过 `$env:MEGINE_ACTION_TRUTH_RON = (git show origin/agentcrew/task_01f33850:assets/input-action-bindings/repros/action-truth.ron | Out-String)` 后运行 `cargo test -q -p me-ui-bridge --test action_routing -- --ignored` 复现。

## 批次待测

Editor、Player 下游接线后执行无头 F01–F18 双端真值回放、Editor Play/Stop 隔离，以及 Player 双分辨率和覆盖重开。F14 运行验收依赖上述夹具修正。
