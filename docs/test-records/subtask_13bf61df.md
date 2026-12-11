# AE2 固定步轨迹与接触回归

任务 `subtask_13bf61df`。验收范围为 AE2-01、AE2-02、AE2-03 和 AE2-05。 [固定步真值和容差](../designs/area-effector-2d.md)

## 变更与覆盖

- `crates/me-scene/src/area_force_2d_probe.rs` 和 `area_force_2d_probe/cases.rs` 复用现有 AF 夹具。逐固定步核对质心位置、速度、角度、质量、贡献数和睡眠。覆盖再进入、高速穿越、父级旋转和镜像、U 形区域、叠加、过滤、禁用与恢复、移除及目标替换。
- `crates/me-scene/src/area_force_2d_probe/contacts.rs` 用同步位姿对照无组件、作用层拒绝、显式关闭及两侧碰撞掩码变体。Trigger 和远处实心对分别按固定步、事件类型和稳定 ID 对账。实心对检查持续期和入出接触事件法线。
- `crates/me-physics/src/world2d/area_force/tests.rs` 覆盖同刚体两分片的插入顺序、过滤组合和去重。核对同刚体与无刚体目标过滤，并检查目标复用刚体和 Collider 索引后的 generation、稳定 ID 和施力结果。

## 定向验证

```powershell
$out = 'tmp/docs-artifacts/subtask_13bf61df'
New-Item -ItemType Directory -Force -Path $out | Out-Null
cargo test --locked --offline -q -p me-physics --lib area_force
$LASTEXITCODE
cargo test --locked --offline -q -p me-scene --lib area_force_shared_fixed_step_fixture 2>&1 | Tee-Object -FilePath "$out/area-force-scene-replay.log"
$LASTEXITCODE
```

首轮合并定向命令 `cargo test --locked --offline -q -p me-physics -p me-scene --lib area_force` 退出 101。`me-physics` 5 项通过。场景回放在 Fixed 目标的睡眠采样处失败。回放已恢复由 Dynamic 睡眠状态决定报告布尔值的逻辑，并使用仓库已有的共享夹具测试复跑。首轮日志在 `tmp/docs-artifacts/subtask_13bf61df/area-force-tests.log`。

修正后，共享场景夹具复跑退出 0，1 项通过，0 项失败。30 条轨迹的逐步断言通过。同步对照的 Trigger 在 F1 进入、F4 退出，稳定 ID 为 `(2, 3)`。实心对 `(6, 7)` 在 F2 进入、F2 至 F4 保持接触、F5 退出。进入法线为 `(-1, 0)`，退出法线为 `(0, 0)`。两侧碰撞掩码分别拒绝时均为零条 Trigger。

复跑日志 `tmp/docs-artifacts/subtask_13bf61df/area-force-scene-replay.log` 的 SHA-256 为 `7b595777d47e29e940c8253bff3f8d3a460d72a4de695fce1e84affe97098f34`。提交前 `git diff --cached --check` 退出 0。

## 待集成批次验证

用同一个冻结候选的 Editor Game 和 Player 运行 `--nographics --verify-physics-2d-area-force`。按步对账两端 `trace.json` 并记录候选二进制和报告 SHA-256。回放报告版本为 2，新增字段包括 Sensor 角度、实心接触状态和 Collision 序列。使用报告的下游脚本需读取版本 2。

```powershell
$out = 'tmp/docs-artifacts/subtask_13bf61df'
$fixture = 'assets/physics-2d-area-force'
& "$candidate/me-editor.exe" --nographics --verify-physics-2d-area-force "$out/editor" --area-force-project $fixture
& "$candidate/me-player.exe" --nographics --verify-physics-2d-area-force "$out/player" --area-force-project $fixture
```
