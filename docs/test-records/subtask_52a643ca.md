# subtask_52a643ca · 2D 粒子脚本宿主与 Play 接线

- 契约 `docs/designs/particles-2d-script-emit.md` §2、§4，验收 PSE-06、PSE-07、PSE-10。
- `crates/me-script/` 加入 `ME.emitParticles2D`、`ParticleEmitResult2D`、Native 与 Web 参数分发，以及回调和热重载的暂存、顺序提交与回滚。
- `crates/me-scene/src/script_host.rs`、`particle_2d_transaction.rs`、`transaction.rs`、`transaction/reverse.rs`、`tilemap_transaction.rs` 与 `scene_switch/` 接入目标代际失效和场景切换。
- `crates/me-editor/src/scene_ops.rs`、`inspector_actions.rs`、`crates/me-player/src/main.rs`、`crates/me-web-player/src/runner/{frame,hooks}.rs` 接入 Play 会话。启动脚本之前开放队列，F0 保留请求，启动失败及 Stop 释放队列。

## 定向检查

Rust 命令走受管队列，共享 `G:\work\github\MEgine\target`。验证输入包含 `subtask_27e40528` 的 `me-vfx` 接口。合入时需先纳入该子单。

| 命令 | 范围与结果 | 退出码 |
| --- | --- | --- |
| `git diff --check` | 差异空白检查通过 | 0 |
| `node --check crates/me-script/src/host_api.js` | JavaScript 语法通过 | 0 |
| `python scripts/check-arch.py` | 架构检查通过，有文件长度软门槛告警 | 0 |
| `cargo test --locked -q -p me-script --lib particle_emit` | PSE-06、PSE-07、PSE-10。QuickJS 跨实体启动发射、参数和返回码优先级、队列上限、提交顺序、回调及热重载回滚。受管队列中。 | 未返回 |
| `cargo test --locked -q -p me-scene --lib particle_emit` | PSE-06。零步禁用再启用、父级失活、移除重挂、销毁与事务失败回滚。受管队列中。 | 未返回 |
| `cargo check --locked -p me-player --message-format=short` | Native Player 启动与 Stop 路径。受管队列中。 | 未返回 |
| `cargo check --locked -p me-web-player --target wasm32-unknown-unknown --message-format=short` | Web Player 和脚本桥的 wasm 类型检查。受管队列中。 | 未返回 |

## 待集成验证

- 运行 Web Player 无头浏览器真实回调，复验 PSE-06、PSE-07、PSE-10 的 Web 分发与固定步快照。GPU 路由用替身覆盖，生产路径当前解析为 CPU。
- 用 `subtask_969bd7ea` 的无头夹具复验 Editor 与 Native Player 的 PSE-02、PSE-05。由集成批次生成证据到 `tmp/docs-artifacts/`。本单没有落盘原始产物。
