# subtask_89ca741f RuleTile RV-05 基础删除与恢复

依据 `docs/designs/tilemap-rule-tile-variant.md` §5，以及 `task_00181310/release-4e0b94b/missing-base-reused-audit/audit.json`（SHA-256 `efcb6b6bb674c29ac567b256abe9b6cdfc122a557c63c4e20a700f1318675799`）。旧 viewport-only 路由的合法对照和缺基础帧同为洋红。

- `crates/me-editor/src/headless_canvas/rule_tile_variant.rs` 在现有作者报告加入 RV-05 和单案开关。文件或 sidecar 缺失时，输入指纹记录 `present: false` 或 `sidecar_present: false` 及 `null` 哈希。
- `crates/me-editor/src/headless_canvas/rule_tile_variant/rv05.rs` 在同一隔离工程和 Editor 会话走 `Replay::frame` 的 Game 路由。取得合法帧后移除 A 及 sidecar，再写回原字节。逐格记录中心 RGBA、规则碰撞、实际 GUID、计算碰撞和 Rapier 点查询，校验恢复后的整帧 RGBA 哈希和 A GUID。实际物理来自 `rv-physics` 的共享检查点，证据缺失会使 RV-05 退出非零。

## 定向复跑

```powershell
cargo run -q --offline -p me-editor -- --nographics --verify-rule-tile-variant tmp/docs-artifacts/subtask_89ca741f/editor --rule-tile-variant-project assets/tilemap-rule-tile-variant --rule-tile-variant-rv05-only
```

- `git diff --check` 与两处 Rust 文件的 `rustfmt --edition 2024 --emit stdout --config skip_children=true` 语法解析均退出 `0`。已核对旧审计、夹具和共享物理检查点的字段。
- 与 `rv-physics` 提交 `0fbb745` 的首轮 Debug 构建退出 `101`。RV-04 调用的 `hash` 被指纹重构移除，导致三处 `E0425`，已恢复共有函数。首轮日志在主工作区 `tmp/docs-artifacts/subtask_89ca741f/integrated/build.log`。
- 修复后的定向运行待验证。输出为 `editor-authoring.json`，阶段 PNG 和隔离夹具位于报告的 `cases[].artifacts`。常规 Release 冻结候选和 Cook／Player 批次由验收单汇总。
