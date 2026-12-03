# task_b5fecede · CO-06 Play 复合碰撞体独立回退

## 变更与覆盖

- `crates/me-editor/src/headless_composite_collider_2d.rs` 追加 CO-06 Play 定向入口。
- `crates/me-editor/src/headless_composite_collider_2d/play_scene.rs` 复用 `co06-fallback` 夹具，打开场景文档并通过 `EditorState::enter_play_mode` 进入 Play。使用运行时组件变更触发禁用、重新启用、曲线超限、恢复及删除，每个转换执行一次 `App::tick_fixed_once`。取证记录 Play 状态、显示帧、Rapier 固定步、发布序号、独立形状／世界姿态和旧句柄注销。
- `crates/me-editor/src/headless_polygon_collider_2d/replay.rs` 沿用 [RI-06](task_d5efc6b4.md) 的同帧离屏差分做法。使用正式 Scene UI 树和一次合成器视图准备，保存原始像素、隐藏预期描边和隐藏全部碰撞描边的三个 PNG。以夹具坐标独立投影矩形四边和圆周四段，要求每段至少 8 个描边像素、偏差不超过 2 px，且移除预期描边后没有残留碰撞描边。接管帧用可见的组轮廓作正向对照，能检查与回退线位置重合的组旧实线。

## 复跑命令

在候选源码根目录执行。每次使用新的输出子目录。

```powershell
cargo run -q -p me-editor --message-format=short -- --nographics --verify-composite-collider-2d tmp/docs-artifacts/composite-collider-2d/task_b5fecede/play-rerun --composite-collider-play-scene-only
rustfmt --edition 2024 --config skip_children=true --emit stdout crates/me-editor/src/headless_composite_collider_2d.rs crates/me-editor/src/headless_composite_collider_2d/play_scene.rs crates/me-editor/src/headless_polygon_collider_2d/replay.rs | Out-Null
git diff --cached --check
git diff --cached --name-status -- docs
```

报告为输出目录下的 `editor-play-fallback-receipt.json`，包含夹具和可执行文件的 SHA-256、逐帧断言、PNG 文件名与指纹。曲线超限帧在同一步另外对 #103 取远场 Scene 读回。

## 本次验证

- 首轮 `play-01` 退出 1。F1 的 Rapier 归属和矩形四边通过，差分额外识别出 48 个来自左下角图例的像素。修正遮罩，保留图例色块，继续对实际碰撞轮廓做像素差分。首轮报告 SHA-256 `672fdf93ea230122f8998299896d7733729c546704a5e43d1ecec2e7a139f540`，报告和日志存于 `tmp/docs-artifacts/composite-collider-2d/task_b5fecede/play-01/` 与同级 `play-01.log`。
- 第二轮 `play-02` 退出 101，共享增量缓存缺少多个依赖的编译产物，Editor 未启动。日志 `tmp/docs-artifacts/composite-collider-2d/task_b5fecede/play-02.log`，SHA-256 `ab81457edb3121a90a0d2eb3d4aac000026b548ca8adadc5441596cfd1ae9742`。
- 上述三份 Rust 源文件的 `rustfmt --emit stdout` 语法解析退出 0。
- 第三轮 `play-03` 加 `--locked` 重新入队。当前编译未结束，禁用、超限、删除和恢复帧待生成。集成批次沿用上述入口复验 Release Editor。
