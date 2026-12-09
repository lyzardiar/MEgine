# task_ec39786e · v17 粒子环形缓冲迁移

## 集成结果

- `crates/me-scene/src/format/legacy/v14/particle_v17.rs` 的 v17–22 转换统一初始化 `ring_buffer: Default::default()`。该值为 `Disabled`，符合[旧档兼容规则](../designs/particle-ring-buffer-2d.md#1-作者配置与兼容)。本任务和 task_8de775d5 的相同初始化已在集成提交中合为一处。
- `crates/me-scene/src/format/particle_2d_tests.rs` 读取冻结的 `particle-v17.bin` 和 `particle-v18.bin`，对两版断言 `Disabled`，并核对原有场景头、实体位置、CanvasGroup alpha、发射器持续时间、光照模式、精灵路径、切片 ID 和翻页动画默认值。
- 原始 E0063 定位见 `git show 9a2ad3a:docs/test-records/task_753a7bcb.md`。上游集成记录见 [task_8de775d5](task_8de775d5.md)。

## 集成复验

两条命令在同一候选 `cc6f79847c4d6949af87a4fd2e4d3c1eec14dcdc` 上通过受管队列执行，复用主工作区共享 `target/`。日志目录为主工作区的 `tmp/docs-artifacts/task_ec39786e/post-integration/`。

| 命令 | 实测结果 | 日志 |
| --- | --- | --- |
| `cargo check -p me-scene --message-format=short` | 退出 0，`me-scene` 检查通过。 | `cargo-check-me-scene.log` |
| `cargo test -q -p me-scene --lib particle_frozen_v17_and_v18_keep_their_original_layouts` | 退出 0。1 通过，0 失败，446 项过滤。 | `cargo-test-particle-v17-v18.log` |

- 编译日志 SHA-256 为 `e8b47ba38f6d8b03c9ec075e4da7aff0d02e7c4bc364e03cf85086372e7181a4`。
- 测试日志 SHA-256 为 `8a399544abd7139eb91f398257d2217b8a18a21b4e36290cd4281628a5a60ea9`。
- 前次的 `ScriptHostAdapter` 重复导入和 `me_vfx` 粒子脚本类型解析错误均未复现。两条命令均报告既有的 `me-physics` 中 `fetch_update` 弃用警告。

## 待批次验证

在集成版本执行 PRB-09 跨格式重放和 Canvas Image 上游作者验收。
