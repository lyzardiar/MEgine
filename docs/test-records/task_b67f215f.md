# task_b67f215f 2D 刚体质量属性｜共享快照与 SDK

## 实现

- `crates/me-physics/src/world2d.rs`、`world2d/step.rs`、`world2d/report.rs` 在无步进同步和固定步写回后，从 Rapier 发布整条质量属性记录。绑定撤下与物理世界重置清除相应记录。
- `crates/me-scene/src/script_host.rs` 校验实体代数与生存状态。`crates/me-script/src/host_api*` 和 `sdk_behavior.d.ts` 提供 QuickJS、Web WASM、`ME` 与 `ctx` 的统一入口。
- `crates/me-web-player/src/runner/frame.rs` 在脚本初始化前同步。`crates/me-editor/src/scene_ops.rs` 在启动脚本后补一次同步，使延迟执行的 `onStart` 可读取启动期间已应用的变更。原生 Player 沿用 `crates/me-player/src/main.rs` 中现有的启动前后两次同步。
- `crates/me-script/src/physics_3d.rs` 删除基线的重复导入，修复定向回放遇到的 `E0252` 编译阻断。
- `crates/me-scene/src/format/legacy/v14/particle_v17.rs` 为旧场景迁移补齐禁用的粒子环形缓冲默认值，修复 WASM 检查遇到的 `E0063` 编译阻断。

## 定向验证

共享物理与 QuickJS 回放位于 `crates/me-scene/src/body_mass_properties_2d_tests.rs`。独立夹具覆盖居中体、偏心复合体、旋转、密度变更、绑定退休与重用、合法零值、显示隔离和启动发布。数值阈值为质量与惯量绝对误差 ≤ `1e-4`，质心每轴绝对误差 ≤ `1e-5`。

| 命令 | 范围 | 结果 |
| --- | --- | --- |
| `cargo test -q -p me-scene --lib mp2_ -- --nocapture` | MP2-01～08 共享物理与 QuickJS | 首轮退出码 101，基线重复导入 `E0252`，修复后重跑 |
| `cargo test -q -p me-physics --lib world2d::report::mp2_invalid_values_reject_the_entire_record -- --exact` | MP2-06 非有限字段、负标量和合法零值 | 首轮过滤运行退出码 0、匹配 0 例，已按完整测试名重跑 |
| `cargo check -p me-web-player --target wasm32-unknown-unknown --message-format=short` | WASM 单包类型检查 | 首轮退出码 101，基线旧场景迁移缺字段 `E0063`，修复后重跑 |
| `git diff --check` | 差异空白检查 | 通过，退出码 0 |

Node SDK 桩检查通过，退出码 0。QuickJS 和 Web 模式共检查 16 次参数转发与 4 次多余参数拒绝。回放脚本的 Node 模块语法检查与 Rust 夹具的 `rustfmt --edition 2024 --emit stdout` 解析检查均通过，退出码 0。

本地回执目录为 `tmp/docs-artifacts/task_b67f215f/`。批次需使用相同夹具在 Editor Play、原生 Player 和浏览器 Web Player 中回放 MP2-01～08。用例 MP2-04 和 MP2-08 需核对宿主修改与发布先后关系。MP2-07 需核对宿主命令队列与事件队列。
