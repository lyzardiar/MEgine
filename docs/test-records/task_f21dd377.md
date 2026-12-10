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
| `cargo check -p me-script -p me-scene --message-format=short` | 退出 0。两个目标包均通过受管类型检查。 | `native-check.log` |
| `cargo test -q -p me-scene --lib mp2_ -- --nocapture` | 两轮均退出 101。首轮报告共享缓存缺少 `bitflags`、`rquickjs` 等依赖元数据。第二轮选中的 `me-script` 和 `me-physics` 产物缺少当前源码的质量属性接口。两轮均未启动测试。 | `mp2-replay.log`、`mp2-replay-retry.log` |
| `cargo check -p me-scene --tests --message-format=short` | 退出 0。MP2 测试夹具通过类型检查。 | `mp2-replay-check.log` |
| `cargo test -q -p me-scene --lib mp2_ --config profile.test.package.me-script.debug=1 --config profile.test.package.me-physics.debug=1 -- --nocapture` | 退出 0。4 例通过，0 例失败。包级 Debug 配置刷新这两个依赖的构建指纹，复用共享 `target/`。 | `mp2-replay-package-debug.log` |
| `cargo check -p me-script -p me-web-player --target wasm32-unknown-unknown --message-format=short` | 退出 0。WASM 脚本分派与 Web Player 启动入口均通过受管类型检查。 | `wasm-check.log` |

QuickJS 回放验证 `ME` 和 `ctx` 以省略目标、显式 `undefined` 和显式实体读取同一发布值。改写返回对象和坐标数组后，后续查询仍读取原值。固定步前读取旧值，触发进入事件和 `onUpdate` 读取步后新值。启动用例在 `onAwake` 读取初始值，显式同步后 `onStart` 读取新值，固定步号仍为 0。31 条数值记录的最大绝对分量误差为 `1.1444092e-5`，来自转动惯量，低于规格容差 `1e-4`。

`mp2-replay-package-debug.log` 的 SHA-256 为 `312cd35a0e77ab0bc984ec8c160c8e63eec5c925ae2670f94fd11f44430c5f86`。`wasm-check.log` 的 SHA-256 为 `c2a94dced0ba99b3d068756ef3490f8832ee6e9bd5103c0cb46a58e458d35e17`。

候选实现 `b030d634167fc5e3fe691a5cbfb43f69e6922c44` 的 `git merge-tree --write-tree origin/rewrite/v2 HEAD` 退出 0，预检树为 `06e830313d4737596f84db0511a3d540d620df25`。

## 更新基线后的合流复核

合入 `rewrite/v2` 的 `a5bea29`。在 `host_api/dispatch.rs` 和 `host_api/web_dispatch.rs` 同时保留质量查询与 Canvas 射线查询分派。Web Player 新基线通过 `start_scripts` 启动脚本。静态顺序检查确认初始同步位于第 67 行，启动调用位于第 69 行，补充同步位于第 78 行。`python scripts/check-arch.py`、SDK 桩和 Web 启动顺序检查均退出 0，证据分别为 `merged-check-arch.log`、`merged-sdk-bridge.log`、`merged-verify-web-startup.log`。架构检查覆盖 26 个 crate，报告 58 条警告。

合流首轮 `cargo check -p me-script -p me-scene --tests --message-format=short` 和包级 Debug MP2 回放均退出 101。新基线的五个归档测试模块仍依赖 `format::upgrade_scene`。在 `crates/me-scene/src/format.rs` 补齐测试专用转接，由现有 `upgrade_scene_with_diagnostics` 执行迁移。首轮 WASM 检查选到缺少质量属性接口的 `me-physics` 缓存产物，退出 101，复跑时为该包指定 Debug 配置。首轮证据为 `merged-native-check.log`、`merged-mp2.log` 和 `merged-wasm-check.log`。

补齐转接后的候选为 `259f0d6d3c6fd0413753e7a19dbdb471e0cc3fb4`。

| 命令 | 结果 | 本地证据 |
| --- | --- | --- |
| `cargo check -p me-script -p me-scene --tests --message-format=short` | 退出 0。原生包与测试通过类型检查。 | `final-native-check.log` |
| `cargo test -q -p me-scene --lib mp2_ --config profile.test.package.me-script.debug=1 --config profile.test.package.me-physics.debug=1 -- --nocapture` | 退出 0。4 例通过，0 例失败。31 条数值记录的最大绝对分量误差为 `1.1444092e-5`，来自转动惯量。 | `final-mp2.log` |
| `cargo check -p me-script -p me-web-player --target wasm32-unknown-unknown --config profile.dev.package.me-physics.debug=1 --message-format=short` | 退出 0。WASM 脚本分派与 Web Player 启动入口通过类型检查。 | `final-wasm-check.log` |
| `python scripts/check-arch.py` | 退出 0。检查 26 个 crate，报告 58 条警告。 | `final-check-arch.log` |

`final-mp2.log` 的 SHA-256 为 `93c4a71cd4d0e064df737194d52e84f7560a449024810a332cbe58f34a763394`。`final-wasm-check.log` 的 SHA-256 为 `23b6d92029091c5f46b4328c29c01f8d1902b4b763b0d6b3f4946af9c467cfe2`。

对后续基线 `567dfe4` 执行合入预检，退出 0。该基线已通过 `task_77891643` 补齐相同的归档测试转接，预检树只包含一份实现，与受测候选的代码一致。

## 待批次验证

Editor Play、原生 Player 和浏览器 Web Player 的同候选运行由 `task_e40018fd` 执行。重点验证 MP2-04 固定步前后读值，以及 MP2-08 在 Awake 和 Start 的数值、发布时序与零步号。本次 Web 启动顺序检查读取生产源码，SDK 桩检查覆盖 JavaScript 包装层。浏览器运行需在同候选中复测。
