# task_f7f502c0 2D 车轮关节验证记录

## 变更范围

- `crates/me-physics/src/wheel_joint2d.rs` 和 `crates/me-physics/src/world2d/wheel_joint/` 实现锚点换算、横向约束、隐式弹簧阻尼、马达累计冲量、稳定引用与失效清理。
- `crates/me-scene/src/format/wheel_joint_2d.rs`、`crates/me-scene/src/format/legacy/v69.rs` 和 `crates/me-scene/src/wheel_joint_transaction.rs` 接入 schema 73、旧档解码、Prefab 引用与覆盖、同笔自动锚点捕获及撤销。
- `crates/me-editor/src/physics_2d/wheel_form.rs` 和 `crates/me-editor/src/physics_2d/joints_gizmo/wheel.rs` 接入 Inspector 同行／堆叠布局、连接选择、状态、数值字段和 Scene 2D 拖动。
- `crates/me-scene/src/wheel_joint_2d_probe.rs` 和 `scripts/verify-wheel-joint-2d.py` 提供 Editor／Cook Player 离屏回放和独立真值检查。

## 本次检查

| 命令 | 范围 | 实际结果 |
| --- | --- | --- |
| `python scripts/verify-wheel-joint-2d.py --stage-only --out tmp/docs-artifacts/task_f7f502c0/wj2-fixtures` | WJ2 回放输入、资产 sidecar 和项目清单 | 退出码 0，生成 21 个场景。Rust 与 Python 的执行清单一致，每端 556 个采样。项目清单 SHA-256 为 `11471863AB9588F3DBB57D2E5183B430BCEE70506580FCCAAD9353EA1348458E`。 |
| `cargo test -q -p me-physics --lib wheel_joint_wj2` | WJ2-01～07 共享定向回放 | 首轮 5 通过、3 失败，Cargo 退出码 101。WJ2-01／06 横向漂移，WJ2-02 静态下沉偏离。修正整步速度交接后复跑在受管队列中。 |
| `cargo check -p me-editor --message-format=short` | Inspector、Scene 2D 与编辑器离屏入口 | 受管队列执行中。 |
| `cargo test -q -p me-scene wheel_joint` | 锚点事务、场景和 Prefab 归档、schema 72 | 受管队列执行中。 |

## 合并补验

- 合并提交 `2d19996ad252cd35b0d2a2ed3cf725457f99a163` 已纳入 `rewrite/v2` 的 `a71c3afabadc6f853907c0882e590cf5e2fcf796`。冲突文件为 `crates/me-scene/src/format/legacy.rs` 和 `crates/me-scene/src/format/legacy/v69.rs`，保留 MSCENE70 回放编码、MSCENE72 解码及迁移测试。
- `git merge -X ignore-cr-at-eol rewrite/v2` 退出码 0，基线已纳入。`git merge-tree --write-tree rewrite/v2 HEAD` 退出码 0，合并树与当时的 `HEAD` 树一致。
- `cargo check -p me-scene --tests --message-format=short` 使用共享 `target/`，退出码 0。库与测试目标通过类型检查。迁移用例执行纳入批次验证。本次未生成本地验证产物。

## 待测与风险

- 同一冻结 Windows 候选运行 `python scripts/verify-wheel-joint-2d.py --candidate <候选目录> --commit <候选提交> --out tmp/docs-artifacts/task_f7f502c0/wj2-candidate`。脚本记录 Editor、生产 Cook、Player 的退出码和逐步判定。WJ2-UE-01～07 在同一个 Editor 候选上执行离屏 UI 回放。
- 当前车轮行先计算固定步速度修正，Rapier 随后求解接触和其他原生关节。`docs/designs/wheel-joint-2d.md` §2 要求同轮迭代。车轮与接触或原生关节互相施力时，结果可能偏离规格。复核可在下垂夹具中加入实心地面，或在车轮与车身之间叠加原生关节，对照同轮求解的位姿和冲量。
