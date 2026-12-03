# task_48ce7ef8 · 2D 粒子 Inspector 测试编译修复

本记录交接给 `task_eeebe6b2`，对应其 `docs/test-records/task_eeebe6b2.md` 的 E0308 失败门禁。交接回执位于本任务分片。

- `crates/me-editor/src/inspector_particle_2d_collision_tests.rs` 按 `FOLDS` 组名初始化折叠状态，展开 `Component`、`Collision`。
- `crates/me-editor/src/inspector_particle_2d_sub_emitter_tests.rs` 同样按组名初始化，展开 `Component`、`SubEmitters`。两个用例的 `Noise` 分组均保持折叠。

在任务工作树内使用主工作区共享 Cargo 缓存，逐项运行以下无头单测。日志已归档到 `G:/work/github/MEgine/tmp/docs-artifacts/task_48ce7ef8/`，并核对了复制前后的 SHA-256。

| 实际命令 | 退出码 | 结果 | 日志文件 |
| --- | --- | --- | --- |
| `cargo test --locked --offline -q -p me-editor --message-format=short sub_emitter_inspector_preserves_invalid_records_and_revalidates_choices` | 0 | 1 通过，0 失败 | `sub-emitter-records.log` |
| `cargo test --locked --offline -q -p me-editor --message-format=short sub_emitter_inspector_200_px_hit_targets_and_play_lock` | 0 | 1 通过，0 失败 | `sub-emitter-hit-targets.log` |
| `cargo test --locked --offline -q -p me-editor --message-format=short collision_narrow_controls_keep_their_own_hit_area` | 0 | 1 通过，0 失败 | `collision-hit-area.log` |

`git diff --check` 退出 0。三项定向门禁均已完成。完整粒子回归由 `task_eeebe6b2` 随集成批次签收，本次验证覆盖测试编译、无效引用保留与重验证、200 px 布局命中区及播放锁定。
