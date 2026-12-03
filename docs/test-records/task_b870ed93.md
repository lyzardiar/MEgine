# 区域定向力｜共享物理、归档与 Player 采样

## 变更范围

- `crates/me-physics/src/area_force2d.rs`、`crates/me-physics/src/world2d/area_force.rs` 在固定步变换推送后，以当前有效碰撞形状、AABB 与精确相交采样。双方碰撞组和组件作用层均通过才记贡献。同一区域对同一身体每步计一次，多区域稳定求和，向质心施加单次净冲量。
- `crates/me-scene/src/format.rs`、`crates/me-scene/src/format/legacy/v49.rs` 及归档、Prefab 和事务接入路径将格式升至 `MSCENE50`。v49 解码和历史 RON 的组件字段为 `None`，新归档中的字段、Prefab 和复制路径使用相同规范化规则。
- `assets/physics-2d-area-force/` 包含 Box 和凹多边形场景及各自的 `.meta`。`crates/me-scene/src/area_force_2d_probe.rs` 负责固定步共享驱动与报告。`crates/me-player/src/area_force_2d_replay.rs` 通过正常 Player 会话启动和物理调度提供无窗口入口。

## Editor 和 QA 接口

- 事务使用 `SceneOp::SetCanvasComponent { entity_bits, component: Box::new(CanvasComponentEdit::AreaDirectionalForce2D(value)) }`。`value` 为 `Option<AreaDirectionalForce2D>`，`None` 删除；一次完整字段或掩码提交放进一笔 `TransactionBatch`。添加会保留同实体碰撞体和刚体字段。
- Scene 箭头使用 `effective_collider_2d` 返回的 `center` 与物理弧度 `angle`。传入 `AreaDirectionalForce2D::world_direction(angle)` 计算方向。`live_physics_transform_2d` 可获取与固定步一致的层级矩阵和活动态，即使当前还未提交运行步。
- Editor Game 实现 `me_scene::area_force_2d_probe::ProbeHost`。`reset` 接收已布置轨道的 `SceneAsset` 与夹具路径，进入全新 Game 会话并同步 F0，`app` 返回实际游戏 `App`。调用 `run(host, project)`、保存 `Report` 为 `trace.json`，再用 `validate(&report)` 对照真值。该驱动调用应用既有固定步，在每个子步前注入动作，采样后清理记录资源。
- 报告 `version = 1`，对账键为 `tracks[].name`、`steps[].fixed_step` 和 `stable_id`。每步有 `fixed_dt`、`action`、前后位置、求解后角度与速度、质量、休眠、区域贡献数和 Trigger 稳定 ID。目标为 `3`，句柄槽复用轨从 F3 起为 `5`。抵消轨按两个合格区域计数。速度真值容差为逐轴 `1e-4 m/s`。

## 定向检查

| 命令或检查 | 结果 |
| --- | --- |
| `git diff --cached --check`、`git diff --cached --name-status -- docs` | 退出码 0，`docs` 暂存项仅本记录 |
| `npm run check:asset-meta`、夹具场景与 sidecar 对照 | 退出码 0，两份场景分别配对 `.meta`，GUID 唯一，稳定 ID 均为 1–4 |
| v49 冻结布局与基线字段、类型、顺序和 `rkyv` 跳过属性对照 | 实体 73 项、场景 5 项一致，退出码 0 |
| `cargo check -p me-player --message-format=short` | 退出码 0，3 条既有未使用项警告 |
| `cargo test -q -p me-scene --lib area_force --message-format=short` | 最终 3 通过、0 失败，退出码 0。覆盖 v49 和旧 RON 回放、v50 与 RON 往返、Play 快照、事务撤销重做、Prefab 复制和共享固定步夹具 |
| `cargo test -q -p me-physics --lib area_force --message-format=short` | 3 通过、0 失败，退出码 0。覆盖当步偏移及重建、31 层钳制、形状去重、镜像方向 |
| `cargo run -q -p me-player --message-format=short -- --nographics --verify-physics-2d-area-force tmp/docs-artifacts/task_b870ed93/player` | 退出码 0。23 条轨道、127 个采样点、目标稳定 ID 3 和 5，逐步真值校验通过 |

Player 原始报告为 `tmp/docs-artifacts/task_b870ed93/player/trace.json`。主工作区同一相对路径保留副本，SHA-256 核对为 `34f972141feba7d07494b6d7ad33ed591bfc0c5a12198de4adc113b91991fa7a`。

场景测试首轮退出码 1，原因为测试将 Play 快照句柄误作存档稳定 ID；已分别断言两种 ID。修正后一次复跑因共享编译产物缺少当前分支的物理接口退出 1。随后在受管队列内刷新本任务修改的 `me-physics` 与 `me-scene` 源文件写入时间戳，再执行表中场景命令，退出码 0。

AF-04 Editor 作者链路、旧文件前后指纹及冻结候选双端对账进入后续集成批次。用当前夹具可以独立复跑 AF-01–03，旧档定向测试使用仓库现有 `assets/physics-2d-mvp/scenes/Main.mscene.ron` 和与基线字段布局一致的 v49 归档。独立基线可执行程序的对账需在冻结候选验证中完成。
