# subtask_a0c1ca48 胶囊扫掠 QuickJS 与 SDK

- 变更范围为 `crates/me-script/src/` 和 `crates/me-scene/src/script_host.rs`。`ctx` 与 `ME` 共用原生读桥，场景适配器将轴和过滤项转发给 `PhysicsWorld2D::capsule_cast`。SDK 声明必填轴联合类型，并复用盒扫掠的过滤与只读命中类型。
- `node --check crates/me-script/src/host_api.js`、`git diff --check`、`python scripts/check-arch.py` 均退出 0。架构检查报告 49 条既有文件行数告警。
- `cargo test -q -p me-script capsule_cast_2d` 已进入受管共享队列，当前尚未取得退出码。覆盖双入口的命中、空结果、轴与过滤校验、非有限数、无快照、热重载边界和盒扫掠行为。
- 与物理接口合流后执行 `cargo check -p me-scene --message-format=short`，再由批次验收执行源／Cook 的生产脚本对账。当前分支独立基线上尚无 `me-physics` 的胶囊查询类型和方法。
- 本次未生成独立本地产物。
