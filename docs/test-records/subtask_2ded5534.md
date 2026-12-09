# subtask_2ded5534｜2D 相对关节共享组件与固定步求解

## 变更与接线

- `crates/me-physics/src/relative_joint2d.rs` 导出 `RelativeJoint2D`、`RelativeBodyBinding2D::{World, Entity { entity, stable_id }, Missing(stable_id)}` 和 `RelativeJointPose2D { position: Vec2, angle_rad: f32 }`。
- 归档使用 `RelativeJoint2D::normalized(self) -> Self`。作者端使用 `RelativeJoint2D::target_pose(&self, connected: RelativeJointPose2D) -> Option<RelativeJointPose2D>` 与 `capture_relative_joint_offset_2d(owner: RelativeJointPose2D, connected: RelativeJointPose2D) -> Option<([f32; 2], f32)>`。捕获返回的角偏移使用度，位姿使用弧度，世界参考取 `RelativeJointPose2D::WORLD`。
- `crates/me-physics/src/world2d/relative_joint.rs` 和 `world2d/relative_joint/drive.rs` 负责绑定校验、稳定 ID 排序、状态诊断与求解。探针调用 `PhysicsWorld2D::relative_joint_report(&self, owner: Entity) -> Option<&RelativeJointReport2D>`。F0 在同步后可读，步进后可读当步位姿、速度、质量、惯量、作者字段、状态、两路实际冲量及诊断。组件缺席返回 `None`。
- `crates/me-physics/src/world2d.rs`、`world2d/step.rs`、`world2d/joints.rs`、`world2d/surface_effector.rs`、`one_way2d.rs` 接入现有固定步、固体接触过滤及事件路径。公开导出位于 `crates/me-physics/src/lib.rs`。

## 定向验证

- `crates/me-physics/src/world2d/relative_joint/tests.rs` 覆盖 RJ-01～07 的求解。包含旋转运动学目标、自动捕获计算、环绕、独立限幅、半步长、禁用／移除、恢复、双动态反冲、锁转和偏心施力。补充检查稳定 ID 顺序、跨场景筛选、固体过滤与传感器、数值归一、线驱动非法时的角驱动和睡眠。
- 对四个新增 Rust 文件逐个执行 `rustfmt --edition 2024 --config skip_children=true --emit stdout <文件>`。语法解析全部退出 0，输出回显已丢弃，源文件无格式改写。
- `git diff --cached --check` 退出 0。`git diff --cached --name-status -- docs` 只列出本单的记录。
- `cargo check -p me-physics --message-format=short` 退出 0，增量检查用时 16.17 秒。
- 首轮 `cargo test -q -p me-physics relative_joint` 退出 1，10 通过、5 失败。Rapier 默认角积分为 `n * atan(ωh/n)`，RJ-01 首步角误差为 `0.00986594 rad`。修复按受角驱动的刚体估算 Rapier 子步需求，每步上限 256，碰撞求解结束后恢复此前配置。关节冲量仍按固定步只求一次。
- 候选 `df8b906a65de2a1d4ec854316ead2afc6f0f0da2` 执行 `cargo test -q -p me-physics -- relative_joint joints2d` 退出 0，22 通过、0 失败。其中相对关节 15 项，现有 2D 关节 7 项。
- 同一测试二进制执行 `--quiet one_way surface_effector` 退出 0，24 通过、0 失败。二进制位于共享 `target/debug/build/me-physics/fb4439f6e2d7e833/out/me_physics-fb4439f6e2d7e833.exe`，SHA-256 为 `08975a0ce32ec76a176800c0f206448197ff404102b849020ec0665a42186bd3`。

## 待批次验证

- 在同候选中运行 RJ-03 作者事务、RJ-05 Play／Stop、RJ-08 旧档和 RJ-09 生产 Cook。Editor 与 Player 用同夹具逐步复核。
- 场景及 Prefab 层须在加载、实例展开及撤销时解析稳定 ID。承载可叠加场景的场景入口须注册 `RelativeJointSceneFilter2D(pub fn(&World, Entity, Entity) -> bool)`，用 `SceneInstance.generation` 校验跨场景引用。相对关节收到跨场景判定时保留原引用并报告 `CrossScene`，丢失引用也只能绑定回同场景目标。集成批次须覆盖该入口及相邻关节的接触、触发与 CCD。
- 角积分子步上限限制极端角速度下的求解开销。高速转动和大型相连碰撞岛的耗时留待集成批次观测。
