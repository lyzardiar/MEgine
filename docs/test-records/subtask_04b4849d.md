# subtask_04b4849d 共享场景叠加事务与实例资源归属

## 实现范围

- `crates/me-scene/src/scene_switch.rs` 与 `scene_switch/{instances,resources}.rs` 管理主场景和单附加槽，沿用脚本单队列。`apply_pending_with` 的预检回调读离线的提交后实体视图，叠加加载视图包含主场景，卸载视图包含幸存实体。
- `crates/me-scene/src/format.rs` 与 `format/spawn.rs` 复用离线记录和 Tilemap 装配。`SceneInstance` 保存代次和本地 ID，世界唯一的 `SceneRecordId` 供粒子、共享 Sprite Skin 和其他现有系统使用。父子与脚本字段等实体引用从各自的实例映射解析。
- `crates/me-scene/src/animation_2d/{assets,events,runtime}.rs`、`sprite_parts_2d.rs`、`crates/me-vfx/src/{lib,runtime,runtime_3d}.rs` 与 `crates/me-physics/src/{events3d,world3d}.rs` 按附加实体归属同步和清理状态。主场景保留物理设置和运行状态。成功的 Single 先拆附加场景再拆主场景，Stop 复用定向卸载入口。
- `crates/me-scene/src/scene_switch/tests.rs` 覆盖实体 ID 与引用、诊断、预检失败、定向卸载、Single 拆卸顺序及 Stop。`scene_switch.rs` 注册同级任务提供的 `verify_additive`。

## 定向检查

联编使用脚本接口 `c1051eb` 和探针 `de73198`，在平台隔离工作树运行并复用受管 Cargo 缓存。定向单测在队列锁内刷新本工作树依赖入口的时间戳，防止复用其他工作树先发布的同名依赖产物。测试写入 `tmp/docs-artifacts/subtask_04b4849d/unit/`。

| 命令 | 实际结果 | 退出码 |
| --- | --- | --- |
| `cargo check -p me-scene --message-format=short`（首轮） | 读到旧版脚本、物理和粒子 API 的缓存产物，同时发现 Bevy 非 Send 资源访问方法写错。已更正方法并刷新相关 crate 入口文件时间戳 | 101 |
| `cargo check -p me-scene --message-format=short` | 联编通过 | 0 |
| `cargo test -q -p me-scene --lib scene_switch::tests::additive_transaction_isolates_instances_and_preserves_single_atomicity`（首轮） | 缓存读到旧接口，Sprite Parts 测试漏传参数，旧探针访问私有字段。已更新辅助调用、使用修正探针并在队列锁内刷新依赖 | 101 |
| 同上（第二轮） | 编译通过，夹具根路径未规范化导致 `PathOutsideRoot`，实测 0 通过、1 失败。已规范化夹具根路径 | 101 |
| 同上（第三轮） | 叠加、回滚、卸载与重载断言已执行。首次提交 Single 时裸 `World` 缺少宿主的 `Time`，实测 0 通过、1 失败。已补齐夹具时钟 | 101 |
| 同上（第四轮） | 已进入共享构建队列，待运行 | — |

## 待批次验证

- 使用合入后的 Editor 和 Player 无头 `--verify-additive-scene` 入口复跑 A1–A5，核对主场景与公共纹理驻留、附加独占纹理释放、失败帧保留及 Editor Stop 快照恢复。
- 复用上游 `docs/test-records/task_89756809.md` 的 Single 与 Stop 入口做双端回归。真实设备纹理驻留与双端画面由批次验收取证。
