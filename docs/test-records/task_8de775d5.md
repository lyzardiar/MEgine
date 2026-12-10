# task_8de775d5 集成编译与 2D 粒子旧档迁移

- 集成基线 `68059a8a86c91ea2c55d9c537ae22b58efceda2b`。在任务工作树跟进当时的 `origin/rewrite/v2`，保留同一基线复验。
- `07c654783f972f663f2479e41c1bedd1beaf44e8` 修改 `crates/me-scene/src/format/legacy/v14/particle_v17.rs`。MSCENE17–22 迁移时将 `ring_buffer` 初始化为默认 `Disabled`，保持粒子自然过期及满容量时拒绝新粒子的旧行为。冻结档案布局保持原样。
- `9ee58c2d2a9a7001884b00a6fb2aff6af034c096` 修改 `crates/me-script/src/physics_3d.rs`，移除重复的 `ScriptHostAdapter` 导入。该错误在定向检查中实测为依赖包首差。
- `0766beb78cfcfe6b5c142c5620eaf66f6414572a` 修改 `crates/me-scene/src/format/legacy/v69.rs` 的 MSCENE70／71 测试构造。夹具显式填写冻结场景头，并用现有转换构造 `ParticleV71`。生产归档读写布局保持原样。

## 历史错误复核

下表列出 `task_edfa4982` 的 QuickJS／WASM 首差和 Release 全部 16 条诊断。Release 文件路径相对于 `crates/me-scene/src/`，行号取自历史日志。

| 历史诊断 | 当前判定 |
| --- | --- |
| QuickJS 和 WASM 均报 `particle_v17.rs:64` E0063，缺少 `ring_buffer` | 本次定向基线复现相同 E0063。`07c6547` 补齐默认值，候选定向编译与旧档测试通过。 |
| E0432 ×4，`format.rs:24`、`canvas_transaction.rs:12`、`constant_force_2d_probe/cases.rs:4`、`constant_force_2d_probe.rs:7` 无法导入 `ConstantForce2D` | 当前单包未复现。`crates/me-physics/src/lib.rs` 已导出该类型。 |
| E0433 ×3，`format/prefab_edit.rs:154`、`format/upgrade.rs:95`、`prefab_diff.rs:237` 无法解析 `me_physics::ConstantForce2D` | 当前单包未复现。现有导出覆盖 Prefab 编辑、归档升级和字段归一化。 |
| E0609 ×2，`prefab_diff/fields.rs:133` 的共享和可变引用均缺 `ring_buffer` | 当前单包未复现。`crates/me-vfx/src/config.rs` 已定义该字段，Prefab 字段表已登记该字段及 `constant_force_2d` 的四个作者字段。 |
| E0560 ×4，`format/legacy/v14/particle_v23.rs:155`、`format/legacy/v14.rs:134`、`format/legacy/particle_v44.rs:75`、`format/legacy/particle_v69.rs:77` 无法设置 `ring_buffer` | 当前单包未复现。四处迁移器均使用已定义的字段。 |
| E0609 ×2，`constant_force_2d_probe.rs:236` 的采样缺 `center_of_mass` 和 `angular_inertia` | 当前单包未复现。`crates/me-physics/src/world2d/report.rs` 已定义并填充两个字段。 |
| E0599 ×1，`constant_force_2d_probe.rs:245` 缺 `PhysicsWorld2D::body_is_frozen` | 当前单包未复现。`crates/me-physics/src/world2d.rs` 已提供该方法。 |

## 定向验证

1. `cargo check --locked --offline -q -p me-scene --message-format=short` 在 `68059a8` 上退出 101。除 E0063 外，`script_host.rs` 报 14 项脚本和物理接口缺失。相关类型、trait 方法和物理方法均在该提交源码中。
2. 在 `07c6547` 上，受管命令开始后更新本工作树中 `me-script`、`me-physics`、`me-vfx` 和 `me-scene` 的 `src/lib.rs` 时间戳，复用共享 `target/` 并重新读取这些包的输入。相同 `cargo check` 退出 101，首差为 `physics_3d.rs:4` E0252。随后提交 `9ee58c2`。
3. 在 `9ee58c2` 上，相同 `cargo check` 退出 0。`cargo test --locked --offline -q -p me-scene --lib -- particle_frozen prb_09_ constant_force_archive` 退出 101，执行 0 个用例。`v69.rs:50` E0308 使用了当前粒子类型，`:51`、`:75`、`:82`、`:94` 的 E0277 则来自夹具对冻结场景调用 `Default`。随后提交 `0766beb`。
4. 最终验证提交 `0766beb78cfcfe6b5c142c5620eaf66f6414572a`。复用主工作区共享 `target/` 并使用 Debug 配置。
   - `cargo check --locked --offline -q -p me-scene --message-format=short` 退出 0。保留一条 `collider_distance2d.rs` 的 `AtomicU64::fetch_update` 弃用警告。
   - `cargo test --locked --offline -q -p me-scene --lib -- particle_frozen prb_09_ constant_force_archive prewarm_mscene relative_joint_migrates_mscene71` 退出 0。14 通过，0 失败，431 项过滤。覆盖 MSCENE17 的 `Disabled` 模拟行为、冻结档读取、Prefab 环形缓冲覆盖和 ConstantForce2D 场景归档。
   - `git merge-tree --write-tree 3b914cdaae620d340c5c9e16b0a73541c26457e9 0766beb78cfcfe6b5c142c5620eaf66f6414572a` 退出 0。主干另行合入了与 `07c6547` 相同的默认值修改。

验证回执在 `tmp/docs-artifacts/task_8de775d5/`。修改前为 `baseline.log`，首次重编为 `check-first-retry.log`。测试夹具编译失败记录在 `migration-compile-failure.log`。历史会话中提取的 16 条 Release 诊断记录在 `historical-release-errors.log`。受管复验入口为 `crew-build -- pwsh -NoProfile -File tmp/docs-artifacts/task_8de775d5/verify.ps1`。

- `check.log` SHA-256 `c2ee5cce83f259743bf515d667ab93061ec3b644ff7aef7c9cfece9017a3f91a`
- `migration.log` SHA-256 `b5e3b83d9bb406b9c27854c805c16503bb4a18954746f24082574ab047b6adf7`
- `historical-release-errors.log` SHA-256 `32da6cc5fe354934e468b2be3e934c71cfd4d9a9141c207855bfe224e71c8ac4`

QuickJS、WASM 重新编译、Editor／Player Release 和四端回放留待 QA 批次。历史 CLF-05 夹具覆盖问题属原 QA 任务范围。
