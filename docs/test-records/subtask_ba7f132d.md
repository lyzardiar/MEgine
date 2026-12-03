# subtask_ba7f132d · RuleTile RV-03／04／06 MergedRects 固定步证据

## 实现

- `crates/me-editor/src/headless_canvas/rule_tile_variant/observations.rs` 注册 `observations/physics.rs`。每个 Game 检查点走一次生产固定步，从 `ComputedTileColliderChunks2D` 读坐标、矩形形状和修订，从 `PhysicsWorld2D` 核对实际槽、存活状态和归属。逐格对比计算矩形和 Rapier 点查询。供 RV-05 使用的入口为 `observe_physics`，`PhysicsFrame::cell` 返回计算覆盖与物理查询覆盖。
- 报告按坐标标记 `present`、`removed`、`absent`、`missing_evidence`。预期为实心的点缺计算形状或已发布碰撞、槽与几何对不上、或固定步未推进都会使回放失败。无碰撞的业务结果仍会留下坐标、状态和逐格探针。
- `author.rs` 在 RV-03 隔离回放的远块加一个同族邻格，建立真实物理对照。擦除和单次 Undo 都要求接缝两块的形状与修订推进，Undo 恢复原形状，远块的形状、修订和槽全程一致。
- RV-04 在同一 Editor 会话烘焙原页、把橙色切片移到新页、移去新页并保留源图。验证实际采样路线、全帧 RGBA、规则、变换、物理形状、修订、槽和规则资产、场景及源图指纹。RV-06 在 Apply、Undo、Redo 分别对照初始物理形状、修订和槽。

## 本轮证据

- 核对 `task_00181310` 的 `release-4e0b94b/collision-coverage-audit.json`，SHA-256 `28def87f2c0a6ed014cb751b17ecefbf4b6a4304a862a9e6b4f871022ae8f852`。其中原探针是 `solid_cell_outlines`，三份报告的碰撞块均为 0。
- 四个改动 Rust 文件以 `rustfmt --edition 2024 --config skip_children=true --emit stdout --quiet <文件>` 做语法解析，退出 0。`git diff --cached --check` 退出 0。
- `cargo check --locked --offline -p me-editor --bin me-editor --message-format=short` 已提交到受管队列。本轮尚未取得编译退出码，日志路径为 `tmp/docs-artifacts/tilemap-rule-tile-variant/subtask_ba7f132d/cargo-check.log`。

## 批次复跑

使用完整共享夹具和同提交 Editor，无头执行。

```powershell
& $editor --nographics --verify-rule-tile-variant tmp/docs-artifacts/tilemap-rule-tile-variant/subtask_ba7f132d --rule-tile-variant-project assets/tilemap-rule-tile-variant
```

检查 `editor-authoring.json` 的退出码及 RV-03／04／06 的 `physics.fixed_step`、逐块记录和逐格查询。正式离屏回放、RV-04 像素等值及物理修订断言本轮尚无候选运行结果。
