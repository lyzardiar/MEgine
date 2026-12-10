# task_f21dd377 2D 刚体质量属性集成与 Web 启动发布

基线为 `90c8e17`。移植 `task_b67f215f` 在 `2449037` 中已集成的 MP2 实现与 QuickJS 回放。验收依据为 `docs/designs/rigidbody-2d-mass-properties.md` 的 MP2-01～08，以及 `task_e40018fd` 缺陷记录中的接口缺失与 Web 启动时序问题。

## 变更路径

- `crates/me-physics/src/lib.rs`、`world2d.rs`、`world2d/report.rs`、`world2d/step.rs` 在无步进同步和固定步写回后发布同一份 Rapier 质量属性记录。
- `crates/me-scene/src/script_host.rs` 按完整实体引用检查生存状态，再读取发布记录。`crates/me-scene/src/lib.rs` 接入 `body_mass_properties_2d_tests.rs` 的定向回放。
- `crates/me-script/src/host_api.js`、`host_api.rs`、`host_api/dispatch.rs`、`host_api/staging.rs`、`host_api/web_dispatch.rs`、`lib.rs`、`runtime_api.rs`、`sdk_behavior.d.ts` 恢复 QuickJS、Web WASM 和 SDK 类型的 `getBodyMassProperties2D`。`ME` 和 `ctx` 从同一回调快照读取，返回独立的结果对象及坐标数组。
- `crates/me-web-player/src/runner/frame.rs` 在初始 Awake/Enable 前发布，启动脚本返回后再次同步以供延迟执行的 Start 读取。`crates/me-editor/src/scene_ops.rs` 补齐启动脚本后的同步。核对 `crates/me-player/src/main.rs` 已有启动前后两处同步。

## 定向验证

本地证据目录为 `tmp/docs-artifacts/task_f21dd377/`。

| 命令 | 结果 | 本地证据 |
| --- | --- | --- |
| `python scripts/check-arch.py` | 退出 0。26 个 crate，57 条警告。首次运行因 `scene_ops.rs` 超出 1000 行上限退出 1，压回 1000 行后通过。 | `check-arch.log`、`check-arch-first.log` |
| `python tmp/docs-artifacts/task_f21dd377/verify-web-startup.py` | 退出 0。确认场景恢复后、初始 Awake/Enable 前走无步进发布路径。脚本初始化返回后再次同步，期间未执行固定步。 | `verify-web-startup.log` |
| `node tmp/docs-artifacts/task_f21dd377/sdk-bridge.cjs` | 退出 0。QuickJS 与 Web 两种 SDK 配置各验证 15 次宿主调用，覆盖 `ME`、`ctx`、参数传递及结果独立性。 | `sdk-bridge.log` |
| `git diff --cached --check` | 退出 0。 | Git 暂存区 |
| `cargo check -p me-script -p me-scene --message-format=short` | 已提交受管队列，待退出码。 | `native-check.log` |
| `cargo test -q -p me-scene --lib mp2_ -- --nocapture` | 待受管定向编译完成后运行。 | `mp2-replay.log` |
| `cargo check -p me-script -p me-web-player --target wasm32-unknown-unknown --message-format=short` | 待定向回放完成后运行。 | `wasm-check.log` |

## 待批次验证

Editor Play、原生 Player 和浏览器 Web Player 的同候选运行由 `task_e40018fd` 执行。重点验证 MP2-04 固定步前后读值，以及 MP2-08 在 Awake 和 Start 的数值、发布时序与零步号。本次 Web 启动顺序检查读取生产源码，SDK 桩检查覆盖 JavaScript 包装层。浏览器运行需在同候选中复测。
