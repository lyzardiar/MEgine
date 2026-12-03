# subtask_2f3f62f9 · 粒子子发射器 Editor 步间动作与会话

## 变更与范围

- `crates/me-editor/src/headless_particles_2d/subemitters.rs` 接入共享动作回放。每次固定步先采样，再执行该步的动作，并通过共享报告保留动作回执。普通探针保留原有逐帧输出。会话开关为 `--particle-2d-subemitter-preview-session`，使用原始 Lethal 场景、默认预算和 F0～F4。
- `crates/me-editor/src/headless_particles_2d/subemitters/session.rs` 用既有预览控件和离屏 Scene／Game 采集路径取证。覆盖 Edit 暂停 F2、独立 Play F0～F4、Stop 恢复 F2、立即 Step 与独立 Edit F3、Scrub 0→3→2→1→2。报告保留实际种子、下一序号、存活序号、池与 Quad、RGBA BLAKE3、Undo／Redo 事务 ID 与标签、脏标及逐项判定。结束时实际执行 Redo 和 Undo，验证 Play 恢复的历史仍可操作。
- `crates/me-editor/src/particle_preview.rs` 按实体读取已完成预览的真实模拟和发射器键。依据为 `docs/designs/particles-2d-subemitters.md` §4～5 和 `assets/particles-2d-subemitters/truth.json` 的 SE-06-session。夹具和现有 Inspector 自引用拒绝测试沿用原版。

## 静态检查与批次边界

| 命令 | 实际结果 | 退出码 |
| --- | --- | --- |
| `python -B assets/particles-2d-subemitters/fixture.py --check` | 6 对场景资产、18 条轨迹和 1 项旧档对照，合成 SHA-256 `8e7d54924c68eb711296bdd4ec72c35ea361aca0da03f88ad944263d39fb9d1c` | 0 |
| `rustfmt --edition 2024 --config skip_children=true --emit stdout crates/me-editor/src/headless_particles_2d/subemitters.rs crates/me-editor/src/headless_particles_2d/subemitters/session.rs crates/me-editor/src/particle_preview.rs \| Out-Null` | 三个变更的 Rust 文件均完成语法解析 | 0 |
| `git diff --cached --check` | 暂存差异检查通过 | 0 |
| `cargo check -p me-editor --message-format=short` | Editor 类型检查报 E0432 和 E0599。当前隔离分支缺共享动作常量、类型和采样方法，需在包含共享提交 `868d085` 的集成候选重跑 | 1 |

原始验证产物目录为 `tmp/docs-artifacts/subtask_2f3f62f9/`，夹具自检回执为 `fixture-check.txt`，快检错误摘要为 `cargo-check.txt`。共享提交 `868d085` 提供 `ReplayActions::load` 和 `Report::sample_with_actions`，后者调用 `ReplayActions::after_sample`。本轮未生成会话报告，既有 Inspector 与离屏回归待集成候选执行。批次仍需验证两端动态用例、旧档兼容性和 Release 双轮回归。

## 复跑命令

在仓库根目录运行，随后读取 `session.json` 中的 `preview_session.checks` 和原有 `frames`。

```powershell
cargo check -p me-editor --message-format=short
cargo test -q -p me-editor sub_emitter_inspector_preserves_invalid_records_and_revalidates_choices
cargo test -q -p me-editor scene_subemitters_offscreen_scrub_and_play_stop_restore
cargo run -q -p me-editor -- --nographics --verify-particles-2d-subemitters tmp/docs-artifacts/subtask_2f3f62f9/session.json --project assets/particles-2d-subemitters --scene scenes/Lethal.mscene.ron --frames 4 --particle-2d-subemitter-preview-session
```

用 SE-04 恢复夹具验证共享动作在 F1 和 F2 采样之后生效。JSON 的 `frames[].actions` 记录实际动作，`subemitters` 与真值逐步对账。

```powershell
$evidenceDir = 'tmp/docs-artifacts/subtask_2f3f62f9'
New-Item -ItemType Directory -Path $evidenceDir -Force | Out-Null
'[{"after_frame":1,"action":"delete_entity","id":42},{"after_frame":2,"action":"restore_entity","id":42}]' | Set-Content -Path "$evidenceDir/recovery-actions.json" -Encoding ascii
cargo run -q -p me-editor -- --nographics --verify-particles-2d-subemitters "$evidenceDir/recovery.json" --project assets/particles-2d-subemitters --scene scenes/Recovery.mscene.ron --frames 4 --particle-2d-subemitter-actions "$evidenceDir/recovery-actions.json"
```
