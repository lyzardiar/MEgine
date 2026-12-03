# 复合碰撞体 2D｜Editor 后台入口与现有抓帧

- `crates/me-editor/src/headless_composite_collider_2d.rs` 将既有 CO-07 回放与共享 `runtime::run` 接到同一条无头 CLI。固定步 Host 通过生产场景文档入口打开夹具，通过 Editor Play 从第 0 步开始，通过场景切换和析构走生产 Stop。
- 作者回放继续生成 `editor-author-receipt.json`、`project/assets/author.mscene.ron` 和 `project/assets/author-saved.mscene.bin`。`--composite-collider-capture` 继续启用既有离屏抓帧。共享回放另写 `editor-runtime-receipt.json`。两段都执行并各自保留回执，任一段失败使 CLI 返回非零。
- `rustfmt --edition 2024 --config skip_children=true --emit stdout --quiet crates/me-editor/src/headless_composite_collider_2d.rs` 语法解析退出 0。`git diff --check` 退出 0。既有 CO-07 的 3 通过、0 失败可对账上游作者回执，SHA-256 为 `6107b6ff6cdfab8a1f86fb6b724fe5c90b83194e943e04e32494782b81a8734e`。 [上游作者验证](task_acd90f7f.md)
- 首轮联调的 `cargo run` 退出 101，临时快照缺少 CO-06 调用的 `PhysicsWorld2D::collider_handle_is_live`，三个 E0599 均出自 `runtime/remaining.rs`。原始记录为 `tmp/docs-artifacts/composite-collider-2d/subtask_a7fd1272/editor-run-01.log`，复跑快照补齐了并行子单提供的诊断接口。
- 第二轮源码已和 `26aa051`、`a22200c` 逐文件对账，`cargo run` 仍在同一接口退出 101。原始记录为同目录的 `editor-run-02.log`，联调源码指纹为 `replay-source-sha256.txt`。前两轮均未进入 CLI。

## 合流后复跑

```powershell
cargo run -q -p me-editor --bin me-editor -- --nographics --verify-composite-collider-2d tmp/docs-artifacts/composite-collider-2d/subtask_a7fd1272/editor-rerun --composite-collider-capture
```

共享 `runtime.rs` 与 CO-04～06 场景分别来自并行提交 `26aa051` 和 `a22200c`。合流后用新输出子目录校验 CO-01～06 均记录 F0／固定步，CO-07 保留作者、旧档和 Tilemap 三个回执项，并对账 Player 所需的两份编辑器归档。正式同提交 Release 双端走查由 QA 执行。
