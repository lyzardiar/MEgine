# task_ff308ceb · 2D 碰撞体对忽略

规格见 [固定步与脚本契约](../designs/physics-2d-ignore-collision.md)。

## 变更

- `crates/me-physics/src/world2d/ignore_collision.rs` 保存碰撞体发布代际、待提交请求和生效配对。`world2d/step.rs` 在同步后提交请求。固体、CCD、传感器及最终位姿补判使用同一份过滤状态。
- `crates/me-physics/src/components2d.rs` 在移除组件时撤销引用。连续发布的几何换柄保留引用。世界重置会替换配对、事件和引用状态。
- `crates/me-scene/src/script_host.rs` 接入共享物理。`crates/me-script/src/host_api.js`、`host_api/bridge.rs`、`host_api/web_dispatch.rs`、`web_vm.rs` 和 `sdk_behavior.d.ts` 接入 QuickJS、Web WASM 与 SDK 类型。
- `crates/me-physics/src/world2d/ignore_collision/tests.rs` 覆盖原生 IC2-01 至 IC2-10。`crates/me-scene/src/script_host/ignore_collision_tests.rs` 为 B、C 指定 `HierarchyOrder`，用同一份 `ignore_collision_tests/IC2.js` 回放校验物理事件和脚本日志的顺序。`crates/me-script/src/physics_2d_tests.rs` 校验 QuickJS 宿主派发。`crates/me-script/tests/ignore_collision_sdk.mjs` 校验浏览器侧共享 JS 桥。

## 定向验证

返工合入 `rewrite/v2` 的 `a71c3af` 和 `f7d3b22`，对应提交为 `600ab09` 和 `5ffef78`。`script_host.rs` 保留碰撞体对接口及上游宿主扩展。`git merge-tree --write-tree HEAD origin/rewrite/v2` 在合入前返回退出码 0。旧回执中的归档错误与此轮首测的重复导入错误已在基线修复。

复测通过后基线前进至 `95288de`。合入时解决 `crates/me-script/src/host_api/web_dispatch.rs` 的冲突，保留碰撞体对及 ScrollRect 调度。浏览器侧 SDK 测试和语法检查在该合入版本再次通过。

| 命令 | 结果 |
| --- | --- |
| `node --test crates/me-script/tests/ignore_collision_sdk.mjs` | 1 通过，0 失败，退出码 0 |
| `node --check crates/me-script/src/host_api.js` | 退出码 0 |
| `Get-Content -Raw crates/me-scene/src/script_host/ignore_collision_tests/IC2.js \| node --input-type=module --check` | 退出码 0 |
| `cargo test -p me-physics --lib -q ic2_` | 合入基线后 10 通过，0 失败，退出码 0。编译报告上游 `collider_distance2d.rs` 的 `fetch_update` 弃用警告。 |
| `cargo test -p me-script --lib -q ic2_quickjs_host_dispatch` | 原实现回执 1 通过，0 失败，退出码 0。 |
| `cargo test -p me-scene --lib -q ic2_quickjs` | 首轮退出码 101，`physics_3d.rs` 重复导入 `ScriptHostAdapter`。合入 `a71c3af` 后重跑退出码 101，报 E0407、E0433、E0599。任务源码包含报错所指的 `ScriptHostAdapter` 方法和 `ColliderRef2D`，需刷新本工作树源码时间戳后重跑。两轮均执行 0 个用例。 |
| `cargo test --locked --offline -p me-scene --lib -q ic2_quickjs` | 刷新 `me-physics`、`me-script` 和 `me-scene` 的 `src/lib.rs` 时间戳后完成编译。首轮 0 通过，1 失败，退出码 101，S1 两个 `Enter` 顺序与夹具预期相反。补充 `HierarchyOrder` 后复测 1 通过，0 失败，退出码 0，覆盖 Editor／Player 内存会话与同帧双子步／零步帧四条路径。 |
| `cargo check --locked --offline -p me-script --target wasm32-unknown-unknown --message-format=short` | 在合入提交 `2b8fda3` 上通过，退出码 0。保留上游未使用项和 `fetch_update` 弃用警告。 |
| `cargo check -p me-web-player --target wasm32-unknown-unknown --message-format=short` | 原实现回执退出码 1。WASM 目标完成 `me-physics` 和 `me-script` 类型检查，随后在 `me-scene` 归档编译失败。本轮待批次重跑。 |

## 逐步断言范围

| 用例 | 回放中的关键断言 |
| --- | --- |
| IC2-01 | S1 仅 AC 固体进入。AB 不活跃，B 仅受重力，C 有支撑。反序结果一致。 |
| IC2-02 | S1 AB、AC 均进入。S2 提交前 AB 仍活跃，提交后仅 AB 退出且失去支撑。S3 无转换。 |
| IC2-03 | S1 仅 AC 进入。S2 恢复并重叠时 AB 进入且同一步支撑。分离分支在 S3 回到重叠后进入。 |
| IC2-04 | S1 重复恢复只进入一次。S2 忽略后反序恢复无转换。S3 只退出一次。S4 无转换。S5 重复恢复只进入一次。 |
| IC2-05 | S2 仅 AB 触发退出。实体销毁、同同步间隔内组件重建、禁用及停用后，旧引用均拒绝。待提交、逻辑配对和求解句柄集合清空。重建或重新启用后按默认检测。活跃对删除只退出一次。 |
| IC2-06 | S2 后 AB 生效且 AC 待提交。另一世界及重置后的世界拒绝旧引用。重置清除事件和配对，新会话首步两对均进入。 |
| IC2-07 | S1 仅 AC 进入。S2 恢复仍受掩码拒绝。S3 在拒绝时写入忽略。S4 开放层仍被忽略。S5 恢复后 AB 进入。点查询按独立查询规则命中。 |
| IC2-08 | S1 AB、AC 分别进入。回调排队后同帧第二子步或零步帧后的 S2 仅 AB 退出。原生回放在忽略期间移出、移回均无事件，恢复后 AB 再进入。 |
| IC2-09 | 几何换柄只退出一次。忽略期间切换传感器保持安静。旧引用恢复后以当前类别进入。休眠体无需移动即可退出和进入。 |
| IC2-10 | 实体对照墙拦住 B。忽略后穿越且无事件。传感器忽略分支穿越且无瞬时进入或退出。 |

## 待批次验证

- 重跑表中 Web WASM 目标检查，执行同一 IC2 场景及脚本的无头 Editor Play、Cooked Player 和 Web 浏览器运行验收。
- 无持久化运行产物。检查和回放结果由命令标准输出提供。
