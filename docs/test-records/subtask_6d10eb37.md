# subtask_6d10eb37 · SpriteShape2D 作者事务与实体重绑

## 变更与 Editor 接口

- `crates/me-scene/src/sprite_shape_transaction.rs` 实现默认创建、挂载、更新、移除、数值预检、历史快照和 Dry Run 预览。`transaction.rs`、`transaction/`、`canvas_transaction.rs` 和 `prefab_transaction.rs` 接入提交、撤销、重做、实体重绑与 Prefab 覆写追踪。
- `crates/me-base/src/spline_shape_2d.rs`、`crates/me-base/src/spline_shape_2d/sampling.rs` 和 `crates/me-render/src/sprite_shape_2d.rs` 复用控制点、几何参数及材质参数的数值校验。自交与共线由共享几何核诊断。
- `crates/me-scene/src/sprite_shape_transaction_tests.rs` 覆盖批次原子拒绝、空操作、创建与拓扑编辑往返、删除恢复及场景快照换代。

```rust
SpawnSpriteShape2D { local: LocalTransform, sibling_index: u32 }
AddSpriteShape2D { entity_bits: u64 }
UpdateSpriteShape2D { entity_bits: u64, shape: Box<me_render::SpriteShape2D> }
RemoveSpriteShape2D { entity_bits: u64 }
```

创建返回的新实体在 `TransactionLog::apply` 的 `spawned_entities` 中，名称为 `Sprite Shape`。目标句柄传入 `Entity::to_bits()`。更新提交完整组件。同值更新返回 `NOOP_TRANSACTION_ID`，Editor 的 `commit_tx` 沿用现有分支跳过置脏。

## 校验

- `cargo test --locked -q -p me-scene --lib sprite_shape` 退出 `0`。11 项通过，0 项失败，含四个独立事务用例及同候选的归档、Prefab 用例。测试用例执行耗时 `0.05s`。
- `python scripts/check-arch.py` 退出 `0`。检查 26 个 crate，56 项软告警。
- `git diff --cached --check` 退出 `0`。

当前分支快进到 `ecb220d` 后执行测试，复用归档子单的 `RemovedEntity` 和场景快照。快照用例已验证 Play/Stop 使用的重绑入口及两侧历史栈。待批次执行 Editor `--nographics --verify-sprite-shape-2d <sandbox_dir>`，验证实际 Play/Stop 切换、场景编辑和 Prefab 字段的 Editor 集成。定向用例使用控制台回执，无临时产物。测试编译阶段出现 `collider_distance2d.rs` 的既有 `AtomicU64::fetch_update` 弃用告警。
