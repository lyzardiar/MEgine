# task_e3f849e9 · 粒子环形缓冲草稿撤销与无头回放

## 变更

- `crates/me-editor/src/inspector_particle_2d.rs`、`crates/me-editor/src/keyboard.rs`。同一 Inspector 中，Esc 取消正在编辑或失焦后保留的非法区间草稿。取消不提交事务。
- `crates/me-editor/src/inspector_particle_2d_tests.rs`。回归覆盖提交 0.25／0.75、输入 0.5／0.5、Tab 到 Simulation Space、直接按 Esc 的完整顺序。
- `crates/me-editor/src/headless_particles_2d.rs`、`crates/me-editor/src/headless_particles_2d/narrow.rs`、`crates/me-editor/src/headless_particles_2d/narrow/ring_buffer.rs`、`crates/me-editor/src/headless_particles_2d/narrow/ring_buffer/preview.rs`。增加生产 UiTree 双栏宽回放。逻辑窗口为 1569×900，Inspector 为 360／200 px，固定步为 0.125 s。

## 复现

```powershell
$out = 'tmp/docs-artifacts/task_e3f849e9'
cargo check --locked --offline -p me-editor --bin me-editor --message-format=short
cargo run --locked --offline -q -p me-editor --bin me-editor -- --nographics --verify-particles-2d-ring-buffer "$out/replay-verified"
```

重复回放时为输出参数指定新的子目录。回放生成 `summary.json`、离屏 PNG 和临时场景。报告记录 PRB-UE-04～08 的输入、字段与菜单命中、作者值、事务、脏标、独立预览状态和固定步粒子顺序。验收依据为 `docs/designs/particle-ring-buffer-2d-ue.md` 和 Git 历史中的 `e95d80a:docs/test-records/task_2923968a.md`。

## 实测

- 定向类型检查退出 `0`。日志 `cargo-check.log`。
- Debug 离屏回放编译并退出 `0`，AMD Radeon RX 6800 XT／Vulkan。10 组通过、0 组失败，生成 14 张离屏帧。日志 `replay-verified.log`，明细 `replay-verified/summary.json`。
- 两档各拒绝 8 组非法区间。0.5／0.5 在 Tab 到 Simulation Space 后保留错误。Esc 恢复 0.25／0.75 并清除错误。Undo／Redo 深度保持 1／0，脏标保持 false。200 px 的等值错误分两行完整显示。回放在试输前先滚动到字段组。输入 0／1 后错误消失，增加一笔区间事务。
- 两档通过菜单及键盘命中、三次 Undo／Redo、Ready 重置、Prefab 区间覆盖保存重开，以及 F7／F6／F5 独立预览读数。
- 两档全局 Stop 恢复 F5、seed 7、`1:1/V, 2:2/V`、Replaced 1、选择及四边形数据。Undo／Redo 深度保持 1／0，脏标保持 true。本地下一步为 F6、`2:1/V, 3:0/V`、Replaced 2，二次全局 Play 从 F0 开始。

证据归档在主工作区 `tmp/docs-artifacts/task_e3f849e9/`。报告 SHA-256 为 `4b850bbf38189ba1379ef0e0e77fc6af7d0b164778f830a349dd5a32b97c0d44`。Debug Editor SHA-256 为 `80864a67a6193e2bbfb3d12a181c6637983503dbcf40d42698669fbe0603eae8`。

## 待批次验证

QA 使用冻结 Release Editor 复跑同一入口，并走查双栏离屏帧。此次缺陷实测使用 Debug CLI。
