# subtask_6841b376 · 3D 导航链接归档、Prefab 与 Cook

## 变更与验证范围

- `crates/me-scene/src/format.rs`、`crates/me-scene/src/format/` 写入 `MSCENE73` 并读取冻结的 `MSCENE72`。旧二进制与旧 RON 的链接缺省为空。旧场景的层级、Surface 引用、Prewarm 和 2D 相对关节继续读回。
- `crates/me-scene/src/transaction.rs`、`transaction/`、`prefab_diff/`、`prefab_transaction.rs` 和 `scene_copy.rs` 接入组件挂载、移除、五个作者字段和 Prefab 覆盖。事务成功后分配持久 ID，撤销、重做、场景快照与归档保留 ID。复制与实例化使用现有场景 ID 分配。
- `crates/me-scene/tests/navmesh_link_archive.rs` 覆盖 NL3-10、NL3-11 和 NL3-U07 的归档与事务部分。固定输入位于 `crates/me-scene/tests/fixtures/navmesh-link-baseline-v72.mscene.{bin,ron}`。
- `crates/me-cli/src/navmesh_pack/tests.rs` 覆盖 RON 和二进制入口的 Windows Cook、Prefab 覆盖、实例 ID、GUID 迁移和 `MENAVM01` 原字节。

## 实际回执

| 检查 | 命令 | 结果与退出码 |
| --- | --- | --- |
| 基线夹具导出 | 在 `dcffc05c67bfae742e302da4ae8dc1a45153274f` 上运行 `cargo run -q -p me-scene --example freeze_nav_link_v72` | 退出码 0。临时 example 用基线 `save_scene_ron` 和 `save_scene_bin` 导出同源两实体场景，已移除。RON 仅将换行转换为 LF。 |
| 基线字段顺序 | 用 `git show dcffc05:crates/me-scene/src/format.rs` 与 `git show dcffc05:crates/me-vfx/src/config.rs` 提取字段，按顺序比对 `format/legacy/v69.rs` 与 `particle_v72.rs` 的冻结布局 | 退出码 0。实体 91 个字段与嵌套粒子 33 个字段匹配。 |
| 单包快检 | `cargo check -p me-cli --message-format=short` | 退出码 0。临时接入导航子单的组件定义。出现 `me-physics` 现有的 `AtomicU64::fetch_update` 弃用警告。 |
| 场景归档与事务 | `cargo test -q -p me-scene --test navmesh_link_archive` | 退出码 0，4 通过、0 失败。临时接入导航子单的组件定义。检查结束后删除测试文件的一项未使用导入。 |
| Cook 测试目标定位 | `cargo test -q -p me-cli --lib navmesh_link_cook_round_trip` | 退出码 0，执行 0 项。Cook 回归位于 `--bin me-cli`。 |
| Windows Cook 往返 | `cargo test -q -p me-cli --bin me-cli navmesh_link_cook_round_trip` | 退出码 0，1 通过、0 失败。RON 和二进制两种源场景均保留实例 ID、Prefab 覆盖、原 GUID、导航载荷和 sidecar。临时接入导航子单的组件定义。 |
| 提交完整性 | `git diff --cached --check` 与 `git diff --cached --name-status -- docs` | 退出码 0。文档暂存区仅新增本任务回执。 |

夹具 SHA-256

- `navmesh-link-baseline-v72.mscene.bin`，`46398f4e3324416fc82a81b8f405960697ccd4d29d16630c67a8cfbfe0521354`
- `navmesh-link-baseline-v72.mscene.ron`，`dce07366dbe343ec6d78372fd5e5350cdb96bfbf5fac73f6fdf789878d786913`

## 待批次验证

- 合入导航子单 `subtask_93c48f8d` 后，使用正式共享接口重跑本单定向命令。本地快检使用导航提交 `d5ceba6` 的 `NavMeshLink3D` 定义及 `Default`。临时源文件为 `tmp/docs-artifacts/subtask_6841b376/navmesh_link_interface.rs`，SHA-256 为 `d003c1406d23cb4df02b75b9d18ebb95169c85e5cbca62ef29d6ca49f1377e1e`。候选提交通过正式导出引用该类型。
- 结合导航和编辑器子单验证 NL3-10 的同岛及 N4-A/B 路径、NL3-11 的有向查询与 256 点上限、NL3-U07 的投影、脏标记和 Play／Pause／Step／Stop 回放。批次需覆盖正式 Desktop、Web、Android 接入。

本地验证目录为 `tmp/docs-artifacts/subtask_6841b376/`。固定夹具及本文回执纳入 Git。
