# subtask_a45edff4 · SpriteShape2D Prefab 18 键覆写

## 变更范围

- `crates/me-scene/src/prefab_diff/fields.rs` 注册组件存在性键 `sprite_shape_2d` 和 18 个字段键。控制环、Fill 三元组、Edge 三元组各用一个键，另有 15 个独立字段。
- `crates/me-scene/src/prefab_diff.rs` 注册独立测试模块。`crates/me-scene/src/prefab_diff/sprite_shape_tests.rs` 覆盖源值读取、合并、逐键恢复、覆盖保留与撤销。
- 精灵引用比较复用 Prefab 的 GUID、路径提示和切片身份规则。读写值保留完整的 `(guid, path, slice_id)`。嵌套 `f32` 比较复用现有位级编码，正负零同值。

## 本次定向检查

- 对齐 `docs/designs/sprite-shape-2d.md` §4.2 第 2 项和 `docs/designs/prefab-instance-overrides.md` §1.3–1.4。
- `cargo test -q -p me-scene --lib sprite_shape_prefab -- --test-threads=1`，退出码 `0`。3 通过，0 失败，460 过滤。逐键恢复经 ECS Prefab 事务执行，每次核对其余 17 键及撤销。
- `git diff --cached --check`，退出码 `0`。
- 测试在任务工作树临时加载归档子单 `subtask_07c8cd11` 的工作版本，基础提交 `2f13f62022ebb7810daf276f092dad88e35dfe7a`。该子单提供 `EntityRecord.sprite_shape_2d`、场景生成和 ECS 回写。复现时在平台合并两子单后运行同一命令。
- 本地日志 `tmp/docs-artifacts/subtask_a45edff4/prefab-tests.log`，SHA-256 `3799ff705ab092c597d123436d310969f80eaa83c83a9453301253f1dec4d83d`。归档输入清单 `tmp/docs-artifacts/subtask_a45edff4/archive-overlay-inputs.txt`，SHA-256 `86511cf354146367fadcbbb82f9531760a7a43b2d864c5f5e1caec258e2d06cd`。

## 待批次验证

- 在父单合并候选复跑 Prefab 定向用例，并用 SpriteShape2D 作者事务验证实例覆写登记。全场景回归留待批次执行。
