# task_ec39786e · v17 粒子环形缓冲迁移

- `crates/me-scene/src/format/legacy/v14/particle_v17.rs` 在旧粒子转换时使用现行环形缓冲默认值 `Disabled`，符合 [作者配置与兼容规则](../designs/particle-ring-buffer-2d.md#1-作者配置与兼容)。冻结归档布局保持原样。
- `crates/me-scene/src/format/particle_2d_tests.rs` 使用已有 `particle-v17.bin` 和 `particle-v18.bin` 核对环形缓冲模式，并检查归档中的持续时间、光照模式、精灵路径和切片 ID。

上游 E0063 的回执可用 `git show 9a2ad3a:docs/test-records/task_753a7bcb.md` 查阅。

## 快速检查

日志保存在主工作区的 `tmp/docs-artifacts/task_ec39786e/`。

| 命令 | 实测结果 | 证据 |
| --- | --- | --- |
| `cargo check -p me-scene --message-format=short` | 退出 101。`me-script` 报 11 个编译错误，检查在进入 `me-scene` 前中止。 | `cargo-check-me-scene.log` |
| `cargo test -q -p me-scene --lib particle_frozen_v17_and_v18_keep_their_original_layouts` | 退出 101。同一依赖报 11 个编译错误，迁移用例未执行。 | `cargo-test-particle-v17-v18.log` |
| `rustfmt --edition 2024 --config skip_children=true --emit stdout <改动的 Rust 文件>` | 两个文件各退出 0，语法解析通过。 | 本次命令输出 |
| `git diff --cached --check` | 退出 0。 | 本次命令输出 |

首个编译错误是 `crates/me-script/src/physics_3d.rs:4` 重复导入 `ScriptHostAdapter`（E0252）。`crates/me-script/src/host_api/particle_emit.rs:4` 和 `crates/me-script/src/host_api.rs:47` 也报告无法解析 `me_vfx` 的粒子脚本 API 类型。请制作人派程序修复依赖编译后，用本表命令复跑。

## 待批次验证

在集成版本复跑 PRB-09 的跨格式重放和 Canvas Image 上游作者验收。此任务只覆盖 `me-scene` 编译与冻结场景迁移，运行端行为由批次验证覆盖。
