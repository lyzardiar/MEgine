# subtask_c139505b · 复合碰撞体 2D 固定步发布与查询

## 变更路径和验证范围

- `crates/me-physics/src/composite2d.rs` 和 `lib.rs` 导出作者组件、成员状态及快照。快照包含代次、世界空间环、面积及可反查的 Rapier 句柄。
- `crates/me-physics/src/world2d.rs` 和 `world2d/composite.rs` 依据 `SceneRecordId` 排序并检查资格。在固定步和既有零步同步入口发布同一份几何。只有成功发布才接管普通槽，Tilemap 槽保持原归属。材质和过滤原地更新。
- `crates/me-physics/src/colliders2d.rs`、`queries2d.rs`、`events2d.rs`、`world2d/polygon.rs` 和 `world2d/step.rs` 接入组层与双向过滤、边界射线／点查、接缝法线和窄相后的实体对转换。旧查询句柄即时撤下，事件在同一固定步读取新旧实体对净变化。
- `crates/me-physics/src/world2d/composite_tests.rs` 注册上游 CO-01～06 定向测试并补充材质、层与掩码的原地更新及连续接触中的零步换代断言。

## 本次快速检查

| 命令或操作 | 实际结果 |
| --- | --- |
| 对 10 个任务 Rust 文件执行 `rustfmt --edition 2024 --config skip_children=true --emit stdout <文件>` | 语法解析通过，退出码 0。 |
| `git diff --check` | 通过，退出码 0。 |

## 待批次验证

父单用 `cargo test -q -p me-physics --lib world2d::composite_tests::co_` 无头执行 CO-01～06，重点看 CO-02、CO-06 的穿越、过滤、持续接触、换代、回退及 Tilemap 并存。QA 复用同一集成提交验收 Editor／Player Release 和 CO-07 作者归档端到端行为。本单限制为单包类型检查，运行动力学判定由父单和 QA 回执。

本机原始验证日志目录为 `tmp/docs-artifacts/subtask_c139505b/`。
