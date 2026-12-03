# task_c882ac4c · 3D CPU 粒子固定步内核、归档与 Cook

规格见 `docs/designs/particles-3d-cpu-billboard.md` §1–2。父分支已包含固定步 `87c3c15b`、归档 `ba87b229` 和 Cook `dc6ddebb`。验证基于合流提交 `5f0767ab2578e3e3c0783386e1a593b268194edb` 及本单后续公共还原修补，代码树为 `b8bf1b857073b03944ba3aefeb88ce3006cc354f`。

## 变更与接口

- `crates/me-vfx/src/{config_3d,emission,sampling,simulation_3d,runtime_3d}.rs` 提供可归档的 `ParticleSystem3D`、共享 Q32 发射时序、PCG 槽 3／4／5、世界空间固定步及独立的 Game／Scene 容量。`ParticleSimulation3D::{new_preview,sync_inputs,play,step}` 供 Scene 预览接入。`ParticleRuntime3D::simulation()` 及 `ParticleSimulation3D::{emitter,emitters,quads}` 提供只读数据，`quads()` 输出裁切、排序前已经排除零 Alpha 和零边长的实例。
- `crates/me-scene/src/{lib,hierarchy}.rs` 与 `crates/me-editor/src/{main,scene_ops,scene_document}.rs`、`crates/me-player/src/main.rs` 接入 Game／Player 会话。固定步在脚本、物理写回及脚本物理事件之后刷新先序、传播变换并采样。公共快照还原成功时立即清除旧会话。
- `crates/me-scene/src/format.rs`、`format/{binary,spawn,upgrade}.rs` 和 `format/legacy/` 接入作者组件。MSCENE52 保存作者值和纹理引用。固定旧 RON 和 MSCENE51 夹具位于 `format/fixtures/particles_3d_legacy_v51.{ron,bin}`，由基线 `556c58d` 生成，详细指纹见 `docs/test-records/subtask_a80cd550.md`。
- `crates/me-cli/src/sprite_normals/authored.rs` 和 `crates/me-cli/tests/particle_3d_cook.rs` 接入正式 Sprite 依赖闭包和错误回归。空引用无需纹理依赖。失效纹理在 Cook 发布前报告场景和实体，旧成功输出保持原样。

## 合流定向检查

受管 Debug 构建使用共享 `G:/work/github/MEgine/target/`，原始回执位于 `tmp/docs-artifacts/task_c882ac4c/`。

| 命令 | 实际结果 |
| --- | --- |
| `cargo test -q -p me-vfx --lib -- particle_3d simulation::` | 退出 0，35 通过、0 失败、16 未选中。覆盖 F0–F7、序号 0／1／4、跨轮余数、世界位姿、曲线、失效状态、容量与 2D 时序回归。 |
| `cargo test -q -p me-scene --lib -- particle_3d isometric_schema particle_subemitter_tests` | 复测退出 0，15 通过、0 失败、312 未选中。覆盖旧 RON／MSCENE51、MSCENE52 往返、同一 World 还原清池、脚本与物理阶段顺序，以及既有等距网格和 2D 子发射器。 |
| `cargo test -q -p me-cli --test particle_3d_cook` | 退出 0，1 通过。真实 `cook --clean` 与 `build --target windows` 覆盖空引用、切片及图集页入包、失效路径／切片退出 1，以及此前发布文件逐字节保留。 |
| `rustfmt --edition 2024 --config skip_children=true --emit stdout <file>` | 六个 Editor／Player 接线及归档 Rust 文件解析成功，各退出 0。回执 `syntax.log`。 |
| `git diff --cached --check` | 退出 0。 |

`validation.log` 的 SHA-256 为 `f6eb52bfa91f85048b4f28fb83d703ee10772acbd782bbb3a11e8338d77bb97a`，同时保留归档初跑的 E0432 和退出 101。初跑使用的 VFX 依赖产物缺少当前源码中的 3D 导出。复测通过 `crew-build -- python tmp/docs-artifacts/task_c882ac4c/retry_scene.py` 在受管队列持锁期间刷新 `me-vfx` 与 `me-scene` 的 crate 入口时间戳后执行。`retry_scene.log` 的 SHA-256 为 `ef9dc1fa657b112111ef76f571991561a4298fe2c5cc44325a9a80b61734ba00`。

## 待批次验证

- QA 使用 `candidate-validation` 在渲染和 Editor 作者链路合入后冻结共享 Release，跑 P3D-01／02／05 的原生 Editor／Player 对账，复核相机 `submitted_quads`、零 Alpha／尺寸的提交行为和正式压力预算，并执行像素、作者链路及空场景基线验收。
