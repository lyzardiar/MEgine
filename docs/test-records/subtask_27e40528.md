# subtask_27e40528 CPU 2D 粒子脚本发射内核

## 变更与宿主接入

- `crates/me-vfx/src/script_emit.rs` 和 `runtime.rs` 提供 Play 启动、请求检查、事务提交、生命周期失效和 Stop 清理。宿主在启动或场景替换脚本前调用 `begin_particle_script_emit_session_2d(&mut World)`，在位姿同步后调用 `initialize_particle_simulation_2d(&mut World)` 建立 F0。启动失败时调用 `reset_particle_simulation_2d(&mut World)`。
- `check_particle_script_emit_2d(&World, Entity, usize) -> Result<ParticleScriptEmitTarget2D, ParticleScriptEmitResult2D>` 检查正数请求。主机提供同一事务已暂存的请求条数，并在事务成功后按操作顺序调用 `commit_particle_script_emit_2d(&mut World, Entity, ParticleScriptEmitTarget2D, u32) -> bool`。实际 GPU 后端由宿主路由，CPU 内核提供 `UnsupportedBackend` 状态供宿主返回。JS 参数检查及 `NoOp` 由脚本桥处理。
- 目标生命周期变更生效时调用 `invalidate_particle_script_emit_target_2d(&mut World, Entity)`。层级失活时对每个受影响发射器调用。该入口立即清除存量和旧队列，覆盖零步内禁用再启用、组件移除再挂回。固定边界复查实体、组件和最终同步的位姿。
- `crates/me-vfx/src/emission.rs` 和 `simulation.rs` 保留共用的作者出生配额及 PCG 序号，随后按提交顺序消费脚本请求。仅手动会话从首个有效请求开始，空闲时保留实际种子和序号，转为自动 Play 或 Restart 时清除旧请求。

## 取证接口

- 通过 `ParticleRuntime2D::simulation_mut(&mut self) -> &mut ParticleSimulation2D` 调用 `capture_step_births(&mut self, bool)`，默认关闭。固定步完成后调用 `step_births(&self) -> &[ParticleStepBirth2D]`，读取普通发射器的实体键、Play 代际、发射器代际、全局步、本地步、出生来源、ordinal、实际 seed 和出生年龄。子发射器使用已有 `sub_emitter_births`。
- 在同一固定边界读取 `step_emitter(&self, key: u64) -> Option<ParticleStepEmitter2D>`，取得代际、步数、实际 seed 和累计统计。用 `motion_samples(&self, key: u64) -> Vec<ParticleMotionSample2D>` 读取存量年龄和中心。请求返回值由宿主在调用时记录。

## 快检

- 用例位于 `crates/me-vfx/src/simulation/script_emit_tests.rs`。仅复跑本单用例可执行 `cargo test -q -p me-vfx --lib script_emit_tests`。同包回归命令为 `cargo test -q -p me-vfx --lib`。
- 同包回归首轮退出码 1，编译报告三处夹具的 `lifetime` 类型错误 `E0308`。修正后复跑退出码 1，60 项通过，唯一失败的 PSE-06 发生在 Bevy 立即复用实体索引的夹具假设。改用仓库已有的批量回收方法。
- 失败用例复跑 `cargo test -q -p me-vfx --lib pse_06_zero_step_disable_parent_remove_and_despawn` 退出码 0，1 项通过，0 项失败，过滤 60 项。修正仅涉及夹具。两次执行合计覆盖 61 项，同包其余通过项复用上轮结果。
- `git diff --cached --check` 退出码 0。文档暂存检查仅包含本验证分片。
- 提交门禁通过。架构检查报告 `simulation.rs` 为 625 行，超过 600 行软上限。
- 本地验证证据为命令输出。

| 用例 | 定向断言 |
| --- | --- |
| PSE-01 | F0 零出生。F1 出生 3 个，ordinal 0–2，年龄 0。F2 零出生，存量年龄 1。 |
| PSE-03 | F1–F4 各出生 1 个，ordinal 依次 0、1、4、6。累计容量丢弃依次为 0、2、3、3。 |
| PSE-04 | F1–F3 出生 5、2、1 个，按 Burst、连续发射、脚本排序。无脚本基线为 3、1、1 个。 |
| PSE-05 | 首轮 F1、重启 F2 和重进 Play 的 F1 各出生 2 个，均从 ordinal 0 开始。固定 seed 为 7、7、7，随机注入为 7、7、8，仅调用种子源 2 次。 |
| PSE-06 | 零步禁用、父级失活和组件移除均清除旧存量及队列，F2 只出生新代 ordinal 0。同索引新实体在 F2 零出生，F3 的新请求出生 ordinal 0。 |
| PSE-08 | F2 和 F7 各出生 1 个脚本粒子，ordinal 0、1。F6 清空。F8 转自动后出生 Burst 及连续粒子。 |
| PSE-09 | F1 的全局容量为 2。A 出生 2 个。B 零出生，丢弃 ordinal 0。交换输入顺序，结果一致。 |
| PSE-10 | F1 的 4096 条请求和单条最大请求都只出生 8 个，容量分别丢弃 4088 和 4294967287。未提交请求的 F1 零出生，F2 的合法请求从 ordinal 0 开始。 |

除 PSE-05 的随机注入另列外，出生样本的 seed 均为 7。夹具用独立真值校验中心 XY，每个记录的出生年龄均为 0。

## 待批次验证

- Native/Web 的真实脚本事务、PSE-02 回调时点、PSE-07 的 GPU 回退和参数返回、PSE-10 的脚本异常回滚，以及 Editor Play/Player 生产调度回放。内核用例覆盖未提交请求对队列无影响，真实事务回滚由宿主用例验证。
- 宿主接入风险集中在生命周期通知时机。零步内发生两次状态变更时，宿主须在首次变更生效时通知内核。
