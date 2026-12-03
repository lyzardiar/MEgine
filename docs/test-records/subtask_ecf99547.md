# subtask_ecf99547 · RigidBody2D 插值字段与冻结归档

## 变更与验证范围

- `crates/me-physics/src/components2d.rs` 与 `lib.rs` 导出 `RigidBodyInterpolation2D`，组件默认 `None`。求解器比较的配置副本忽略显示枚举，避免插值设置变动触发已有的刚体唤醒分支。
- `crates/me-scene/src/format.rs` 与 `format/binary.rs` 将写入版本从 `MSCENE44` 升为 `MSCENE45`。`format/legacy/v44.rs` 冻结 v44 场景与实体布局，旧读取器复用 `RigidBodyV6` 解码已保存的刚体字段并补 `None`。检查了 v25 Audio／Canvas Font 分支、v27–v33 及 v34–v38 的共用布局和 v39–v44。
- `crates/me-scene/src/format/physics_tests.rs` 覆盖缺字段旧 RON 与冻结 v44 全场景等值读取，恢复到 ECS 后确认 Actor 默认 `None`，Gate 只有碰撞体。现有往返用例覆盖显式 `Interpolate`、原有物理数据及场景 sidecar。Cook 的归档入口 `crates/me-cli/src/package_scenes.rs` 使用同一个 `save_scene_bin`。

## RI-08 冻结夹具

目录 `crates/me-scene/src/format/fixtures/`。以基线 `37385ac6bb6122096835b169f949cb6ac3a4d18c` 的 `load_scene_ron` 和 `save_scene_bin` 从同名 RON 生成二进制。一次性生成用例退出 `0`，1 通过、0 失败。

| 文件 | SHA-256 |
| --- | --- |
| `rigidbody_interpolation_v44.bin` | `16afbfa18c90d52caa33359fa4f10771d803515c8e54ede3fb5d64001a91e553` |
| `rigidbody_interpolation_v44.ron` | `5297a50d3001847296a238b3f358761673dbb521019532055f9076826ed526d2` |

## 单包快检与待测

- `git diff --cached --check`、架构检查和资产完整性检查均退出 `0`。
- 首轮定向测试编译退出 `101`，v42 夹具测试缺少冻结刚体的 Serde 反序列化派生。已补上仅测试启用的派生。首轮日志 `tmp/docs-artifacts/rigidbody-2d-interpolation/subtask_ecf99547/scene-format-initial.log`。
- `cargo test --locked --offline -q -p me-scene --lib --message-format=short format::` 退出 `0`，198 通过、0 失败、96 按筛选条件跳过。包括 v44 冻结夹具、旧版本归档及新版 RON／Cook 共用二进制写入器的往返。原始日志 `tmp/docs-artifacts/rigidbody-2d-interpolation/subtask_ecf99547/scene-format.log`，SHA-256 为 `e5a42bbf2126b210cb3f5a8881d02c43ae45356e1c2ea01cdd6fcbce0fee7247`。
- Inspector 键盘事务、实际 Cook 工程交给 Player 后的重开，以及 Editor／Player 显示序列在集成批次验证。本次冻结夹具聚焦归档迁移。
