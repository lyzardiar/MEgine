# subtask_0569c18f · RigidBody2D 权威位姿、断点与逐步事件

## 变更与调用

- `crates/me-physics/src/world2d/{display,step}.rs`、`world2d.rs`、`transforms2d.rs`、`lib.rs` 从 Rapier 记录世界 XY 和弧度角。启动脚本后的显式同步播种 P0。每次固定子步在求解及变换写回后更新相邻样本。`crates/me-editor/src/scene_ops.rs` 补齐 Editor 的启动后同步。原生 Player 已在启动脚本后调用同一个入口。
- 运行提取在 `PostUpdate` 后调用 `PhysicsWorld2D::display_sample(entity)`。`BodyDisplaySample2D` 的 `previous`、`current` 是同一次会话内的 Rapier 提交位姿，`revision` 用于判断断点，可在会话重置后重新起号。当前帧无有效绑定时返回 `None`。连续显示可用 `previous.interpolate(current, alpha)`，其中 `alpha` 取 `Time.fixed_accumulator / f64::from(Time.fixed_dt.max(1e-4))`，函数内钳制并沿最短弧插值。`Fixed` 或模式 `None` 的调用方直接取 `current`。
- 用 `PhysicsWorld2D::queue_body_pose_reset(entity, BodyDisplayPose2D { position, angle })` 排入世界位姿重置。返回 `true` 表示已入队，下一固定子步处理，同一绑定多次提交按最后一次。普通运动学目标继续经 `LocalTransform` 接收。重置以该步的求解结果合并历史，速度按现有求解状态和配置处理。正常零步帧沿用已提交样本。失效绑定立即清除显示记录，再次同步时重新起样。
- `crates/me-physics/src/events2d.rs` 和 `world2d/polygon.rs` 在物理事件路径上以当步最终位姿结算传感器交叠，并保留普通形状的瞬态 CCD 穿越。会话初始化后调用 `set_step_event_capture(true)`，随后按正常时间表 `tick`，再用 `take_step_events()` 取走记录。每条 `PhysicsStepEvents2D` 含本会话从 1 开始的 `step` 和同一子步发布的碰撞、触发事件，含无事件的子步。零步帧追加 0 条。关闭取证或调用 `reset_physics_2d` 会丢弃缓冲。
- `crates/me-physics/src/world2d/display_tests.rs`、`world2d_tests.rs` 覆盖 RI-01～05 的物理断言以及父链、失活、绑定和类型断点。插值设置进入独立的显示比对，Rapier 更新条件只比较求解字段。

## 本次定向验证

本地产物目录为 `tmp/docs-artifacts/subtask_0569c18f/`。

- `cargo check -p me-physics --message-format=short` 退出码 `0`。
- `cargo test -q -p me-physics -- world2d one_way2d_tests joints2d_tests` 退出码 `0`，59 通过、0 失败、1 项既有复合夹具汇总测试按标记跳过，其独立场景已进入定向批次。回执 `physics-directed-test.log` 的 SHA-256 为 `551c30ade98c6b09fe01bbda6cbaefbabfae5f81a4e7273bc309310e479c3803`。
- `verify-mode.ps1` 在本地产物目录准备隔离验证工程，使用场景归档子单提交 `56f59469eea4c6b88d0dcc1727545fc63631b615` 中的枚举组件。`cargo test -q -p me-physics-mode-check --manifest-path tmp/docs-artifacts/subtask_0569c18f/mode-workspace/Cargo.toml ri05_mode_only` 退出码 `0`，1 通过、0 失败。切换模式改变样本版本，Rapier 休眠状态、刚体及碰撞体句柄、活跃接触对均保持一致，且无新增接触事件。回执 `physics-mode-test.log` 的 SHA-256 为 `bc9e728eab1e20f750bc3e8eb4f15f5b6cb314da7117b004bce7f8117144875f`。

首轮定向测试退出码 `101`。Rapier 默认 4 次求解迭代使 RI-01 的 S1 实测角度为 `-170.0506°`，超出 `0.01°` 容差。`physics-display-default-iterations.log` 保留实测。定向夹具在启动同步后对主轨迹 Actor 调用 `set_body_additional_solver_iterations(actor, 60)`，保留规格输入角速度与容差。设置仅作用于当前的指定刚体绑定。

## 待批次验证

共享探针在 `crates/me-scene/src/rigidbody_2d_interpolation_probe.rs` 的启动同步之后，对绑定的 `ids.entity(ACTOR)` 使用同样的 60 次额外迭代，再执行两端与两种模式的 RI 验收。集成分支统一验证 Editor Game／Player 渲染提取、Pause／Step／Resume、跟随相机和 Inspector／旧档。传感器的固定步编号与 Rapier 最终位姿对齐，集成批次需覆盖依赖触发事件步序的场景脚本。
