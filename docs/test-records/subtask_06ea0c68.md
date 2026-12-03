# subtask_06ea0c68 RigidBody2D 显示树与相机会话采样

- `crates/me-ecs/src/transform.rs` 和 `crates/me-ecs/src/transform/display.rs` 发布父先子后的 `RuntimeDisplayTransforms`。有效刚体保有自己的世界位姿边界，显示计算保留世界 Z、缩放、镜像与剪切。无效父链回退权威矩阵。
- `crates/me-scene/src/camera_follow_2d.rs` 和 `crates/me-scene/src/camera_follow_2d/display.rs` 从 Rapier 已提交位置推进跟随，记录相邻相机中心，按同帧 α 计算显示中心与连续边界。Editor 和 Player 在启动、停止和场景替换时管理显示资源，显式 Step 取最新样本，Resume 在推进前合并历史。
- `crates/me-app/src/lib.rs` 共享累加器有效步长，标记显式固定单步。Editor 与 Player 入口涉及 `crates/me-editor/src/scene_ops.rs` 和 `crates/me-player/src/main.rs`。
- `crates/me-physics/src/world2d/display.rs` 及导出位置提供待提交转角的显示基准和 Resume 历史合并。相机帧末更新排在物理显示绑定刷新之后。

## 本次快速检查

| 命令 | 范围 | 实际结果 |
| --- | --- | --- |
| `cargo test --locked --offline -q -p me-ecs --lib --message-format=short transform::display::tests` | 显示仿射、镜像、刚体边界、无效父链 | 2 通过，0 失败，退出码 0 |
| `cargo test --locked --offline -q -p me-scene --lib --message-format=short camera_follow_2d::` | RI-06 数值、阻尼、未提交指令、零步切换模式、暂停／单步／恢复／停止和现有相机跟随用例 | 调度修正后 11 通过，0 失败，退出码 0 |
| `git diff --cached --check` 与提交门禁 | 暂存区差异、架构与资产完整性 | 退出码 0 |

原始日志 `ecs-display.log`、`scene-display.log` 和联调输入 `physics-inputs.txt` 位于 `tmp/docs-artifacts/subtask_06ea0c68/`。首次完整场景测试的调度环复现保存在 `scene-display-order-failure.log`。七个物理输入文件的 Git blob 与 `aea676e1a95c746fece21d494310836d9f5c412c` 一致。场景夹具对测试 Actor 复用同批物理测试的 60 次逐绑定额外求解迭代，按规格的角速度与容差取证。

## 待批次验证

使用同一集成候选检查 Editor Game 与 Player 的实际渲染提取、世界空间 Canvas、像素完美边界及 RI-07 的 Editor Stop 后场景、选择和撤销栈恢复。双端共享夹具沿用主轨迹 Actor 的逐绑定角度精度设置。指定的双端候选与跨包回归交 QA 执行。
