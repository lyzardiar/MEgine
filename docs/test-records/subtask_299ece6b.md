# SpriteShape2D｜Player 启动预检

## 变更范围

- `crates/me-player/src/presentation.rs` 在 Player 场景资源准备阶段消费 SpriteShape2D 的开启且非空引用，通过 `SpriteAssets::resolve_with_binding` 校验并登记正常样本。断链返回实体名、通道、GUID、路径和 `slice_id`。
- `crates/me-player/src/presentation/tests.rs` 添加 §5.3 定向用例，覆盖开启的空引用、填充和铺边的切片断链、关闭通道、图集缺页回源，以及自交形状的离屏跳过与恢复。

## 快速校验

- `git diff --check` 退出码 0。
- `rustfmt --edition 2024 --config skip_children=true --emit stdout crates/me-player/src/presentation.rs crates/me-player/src/presentation/tests.rs` 退出码 0，仅验证语法解析。
- `cargo check --locked -p me-player --tests --message-format=short` 在受管队列中排队，确认当前树缺少共享渲染接口后取消，退出码 1，未进入编译。
- `rg -n 'SpriteShape2D|sprite_shape_2d' crates/me-render/src -g '*.rs'` 退出码 1。当前任务基线没有对应模块。共享渲染分支当时为 `45065ab`，已交付有序三角形提交。

## 待验证

- 合入 `task_13f171e4` 的共享渲染接口后复跑单包检查，再执行 `cargo test --locked -q -p me-player --bin me-player player_preflight_blocks_broken_sprite_and_skips_self_intersecting_shape`。当前接线按 `sprite_references()` 逐项返回 `(channel, reference)` 实现，接口签名和离屏断言均待集成确认。
- 临时工程由用例在 `tmp/docs-artifacts/subtask_299ece6b/` 下创建并自动清理。帧在内存中比较。
