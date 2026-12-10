# task_b67f215f 2D 刚体质量属性｜共享快照与 SDK

## 实现

- `crates/me-physics/src/world2d.rs`、`world2d/step.rs`、`world2d/report.rs` 在无步进同步和固定步写回后，从 Rapier 发布整条质量属性记录。绑定撤下与物理世界重置清除相应记录。
- `crates/me-scene/src/script_host.rs` 校验实体代数与生存状态。`crates/me-script/src/host_api*` 和 `sdk_behavior.d.ts` 提供 QuickJS、Web WASM、`ME` 与 `ctx` 的统一入口。
- `crates/me-web-player/src/runner/frame.rs` 在脚本初始化前同步。`crates/me-editor/src/scene_ops.rs` 在启动脚本后补一次同步，使延迟执行的 `onStart` 可读取启动期间已应用的变更。原生 Player 沿用 `crates/me-player/src/main.rs` 中现有的启动前后两次同步。
- 合入 `rewrite/v2` 后，3D 物理重复导入修复和旧粒子场景迁移默认值已包含在基线中。

## 合入预检

合入提交 `3276745b0dff39145b91c7d1272932df5be9068a` 已包含基线 `a71c3afabadc6f853907c0882e590cf5e2fcf796`。`git merge -X ignore-cr-at-eol rewrite/v2` 返回 `Already up to date`，退出码 0。`git merge-tree --write-tree rewrite/v2 HEAD` 返回当前提交的树，无冲突，退出码 0。`git diff --check rewrite/v2...HEAD` 通过，退出码 0。

验证期间基线更新至 `f7d3b22bba8b39e7b4ffb5db9357d542d478d756`。同一合入命令退出码 0，生成并推送合入提交 `ed8ff8c0791f52f6787c937e331870b8de1f013e`。本次基线增量只涉及旧粒子场景测试与该任务的验证记录。

提交预检再合入 `95288de06754ed05a00d578627768c3cbe2b2db5`。在 `crates/me-script/src/host_api/web_dispatch.rs` 解决 MP2 与 ScrollRect 的相邻分派冲突，保留两条独立分支。最终 MP2 QuickJS 回放在此基线增量合入前完成。

核对了 `crates/me-scene/src/script_host.rs`、`crates/me-script/src/host_api.js`、`crates/me-script/src/host_api.rs` 和 `crates/me-script/src/sdk_behavior.d.ts` 的质量属性和点速度入口。执行 `node tmp/docs-artifacts/task_b67f215f/mp2-sdk-post-merge.cjs`。QuickJS 与 Web 模式的 SDK 桩校验在两次合入后均通过 28 项，退出码均为 0。日志位于 `tmp/docs-artifacts/task_b67f215f/mp2-sdk-post-merge.log` 和 `tmp/docs-artifacts/task_b67f215f/mp2-sdk-scrollrect-merge.log`。

## 定向验证

共享物理与 QuickJS 回放位于 `crates/me-scene/src/body_mass_properties_2d_tests.rs`。独立夹具覆盖居中体、偏心复合体、旋转、密度变更、绑定退休与重用、合法零值、显示隔离和启动发布。数值阈值为质量与惯量绝对误差 ≤ `1e-4`，质心每轴绝对误差 ≤ `1e-5`。

合入后执行 `cargo test -q -p me-scene --lib mp2_ -- --nocapture`，退出码 101。编译引用的共享 `me-script` 和 `me-physics` 产物缺少当前源码已导出的 MP2 API。编译还发现 MP2-07 的两次物理采样把实体列表传给了射线探针参数，已将实体传给 `bodies` 参数。该轮未进入回放，日志位于 `tmp/docs-artifacts/task_b67f215f/mp2-quickjs-post-merge.log`。

使用共享 `target/`，以包级 Debug 配置区分 `me-vfx`、`me-physics` 和 `me-script` 产物。命令为 `cargo --config profile.dev.package.me-vfx.debug=1 --config profile.dev.package.me-physics.debug=1 --config profile.dev.package.me-script.debug=1 test -q -p me-scene --lib mp2_ -- --nocapture`。首轮执行通过 2 例、失败 2 例，退出码 101。已显式复用实体索引并按契约容差比较质量，修正夹具的两个失败条件。日志位于 `tmp/docs-artifacts/task_b67f215f/mp2-quickjs-post-merge-retry.log`。

同一命令重跑通过 4 例，失败 0 例，退出码 0。MP2-01～08 的局部质心、世界质心、质量和惯量均在容差内，所有记录中的最大分量绝对误差为 `1.1444092e-5`，来自无步进同步后的惯量。固定步前仍读旧记录，步后进入事件和 `onUpdate` 读取更新记录，启动同步后的 `onStart` 在步号 0 读取更新记录。重复查询保持步号、睡眠与事件计数，修改脚本结果后可读回原值。日志位于 `tmp/docs-artifacts/task_b67f215f/mp2-quickjs-post-merge-final.log`，SHA-256 为 `febc1d9b857ecab79a14e1e9486876600f96b9c3d3192b8cf1ce2afec9d7e0ec`。

ScrollRect 合入后执行 `cargo check -p me-script --target wasm32-unknown-unknown --message-format=short`，WASM SDK 类型检查通过，退出码 0。日志位于 `tmp/docs-artifacts/task_b67f215f/mp2-wasm-post-merge.log`，SHA-256 为 `eb234e53c97d2dd358165dc81d8062816d6c07f94e9a72c0c1ef27db51d5427a`。

此前的诊断记录如下。

| 命令 | 范围 | 结果 |
| --- | --- | --- |
| `cargo test -q -p me-scene --lib mp2_ -- --nocapture` | MP2-01～08 共享物理与 QuickJS | 首轮退出码 101，基线重复导入 `E0252`。删除重复导入后，第二轮退出码 101，选用的 `me-vfx` 产物缺少当前源码已导出的粒子 API。第三轮刷新相关源码时间戳后仍退出 101。`me-script` 编译报 10 项粒子 API 缺失及派生错误，回放未启动。诊断见 `tmp/docs-artifacts/task_b67f215f/mp2-quickjs-refreshed.log`。 |
| `cargo test -q -p me-physics --lib world2d::report::mp2_invalid_values_reject_the_entire_record -- --exact` | MP2-06 非有限字段、负标量和合法零值 | 通过，1 例，退出码 0。首轮过滤运行退出码 0、匹配 0 例。 |
| `cargo check -p me-web-player --target wasm32-unknown-unknown --message-format=short` | WASM 单包类型检查 | 两轮退出码均为 101。修复首轮的旧场景迁移 `E0063` 后，第二轮通过 `me-physics`、`me-script` 和 `me-scene`，在 `me-ui-bridge` 遇到 7 个基线编译错误。 |
| `git diff --check` | 差异空白检查 | 通过，退出码 0 |

Node SDK 桩检查通过，退出码 0。QuickJS 和 Web 模式共检查 16 次参数转发与 4 次多余参数拒绝。回放脚本的 Node 模块语法检查与 Rust 夹具的 `rustfmt --edition 2024 --emit stdout` 解析检查均通过，退出码 0。

Web Player 当前编译阻断包括 `crates/me-ui-bridge/src/canvas.rs:21,262,511` 的缺失模块、缺失类型和可变性错误，以及同目录 `canvas_font.rs:317`、`canvas_content_fit.rs:205`、`canvas_pixel_snap_replay.rs:2,253` 的缺失模块或依赖。完整诊断在 `tmp/docs-artifacts/task_b67f215f/mp2-wasm-retry.log`。

本地回执目录为 `tmp/docs-artifacts/task_b67f215f/`。批次需使用相同夹具在 Editor Play、原生 Player 和浏览器 Web Player 中回放 MP2-01～08。用例 MP2-04 和 MP2-08 需核对宿主修改与发布先后关系。MP2-07 需核对宿主命令队列与事件队列。
