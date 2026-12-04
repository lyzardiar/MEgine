# subtask_61e59298：P3D-05 定向回归

候选源码 HEAD `3765545b318c50ec3b26f19fb05bb80e583c3703`，包含 `9f338fe`；新增测试为本任务工作树变更。Windows，无头，PATH 中受管 Cargo，共享 `G:\work\github\MEgine\target`，debug test 配置。原始日志位于 `tmp/docs-artifacts/subtask_61e59298/`；运行时无需冻结 Release 候选。

- 双发射器按层级争抢、全局先死亡再回收、丢弃尾段推进序号及独立 2D 预算：`crates/me-vfx/src/simulation_3d/tests.rs:193`，通过；尾部后续出生序号为 3，2D alive=1、dropped=0。
- 正式 Game／Scene 预览压力：`crates/me-vfx/src/simulation_3d/tests.rs:218` 和新增 `crates/me-render/src/particle_3d_frame/tests.rs`，通过；分别 alive=16384／4096、相机 submitted_quads=16384／4096。该测试核验 CPU 相机可见提交计数，不声称 GPU 实际绘制或性能。
- 旧 RON／MSCENE51：`crates/me-scene/src/format/particle_3d_tests.rs:10`，通过；固定旧档等价，3D 缺省 None，2D 作者字段、实体引用和层级恢复断言通过。

| 命令 | 退出码 | 实际结果 | 日志 SHA-256 |
| --- | --- | --- | --- |
| `cargo test -q -p me-vfx particle_3d_ -- --nocapture` | 0 | 10 通过，0 失败 | `4A598E2134FCEBEA2F0D97867A52660B48129275D725B183BBDA4C67AFE08361` |
| `cargo test -q -p me-scene particle_3d -- --nocapture` | 0 | 6 通过，0 失败 | `6E0B5414B46E7A3A907126684B72750BB832B0E65BA4A897464340DFE823BCB9` |
| `cargo test -q -p me-render particle_3d_production_and_preview_submission_limits -- --nocapture` | 0 | 1 通过，0 失败 | `CB8FC84CED9F8B725278D5320827B5A96A8467F8952DAFB9E8FC0E386F164868` |
| `cargo test -q -p me-scene legacy_ron_and_mscene51_preserve_2d_author_data_references_and_hierarchy -- --nocapture` | 101 | 编译阶段共享 target 中 smallvec 依赖路径和 serde_core rmeta 缺失，未执行测试 | `99A216481732F3C1990DA31E0B635AC6709DD5A3A4A6EBD659BC891C0A71EC31` |
| `cargo test -q -p me-scene --lib legacy_ron_and_mscene51_preserve_2d_author_data_references_and_hierarchy -- --nocapture` | 0 | 重试 1 通过，0 失败 | `5E65FC06B37900A69D90EDA3C375BF777DB1E72F8D0D98A2E3CF3C8A827F85D8` |

待测：无本子单范围内遗留验收项。共享缓存首次缺失的根因未定位；重试通过，未清理共享缓存。
