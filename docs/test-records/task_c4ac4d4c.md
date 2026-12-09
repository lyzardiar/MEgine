# task_c4ac4d4c CPU 2D 粒子预热 Inspector UE

- 变更路径为 `docs/designs/particles-2d-prewarm-ue.md` 和本记录。核对 `docs/designs/particles-2d-prewarm.md`、`docs/designs/particles-2d-ue.md`、`docs/designs/particle-ring-buffer-2d-ue.md`、`crates/me-editor/src/inspector_particle_2d_ui.rs` 和 `crates/me-editor/src/headless_particles_2d/narrow.rs`。
- 快速检查执行 `python tmp/docs-artifacts/task_c4ac4d4c/check-ue.py`，退出码 0。核对 PPW-UE-01～07、上游 PPW-01～09 的编号、3 个相对链接、Main 既有字段顺序和 200 px 无头验收入口。执行 `git diff --cached --check` 和 `git diff --cached --name-status -- docs`，退出码均为 0，暂存区仅有两份 Markdown。
- 待实现后执行 PPW-UE-01～07 及 PPW-08。实现阶段在现有 Editor `--nographics --verify-particles-2d-narrow <输出目录>` 入口增补预热的控件和输入断言。批次用同一集成候选采集 360／200 px 布局、作者事务和固定步探针。本轮交付 UE 规格，未运行引擎或抓帧。
- 验证重点为只读勾选态能否跨 Undo／Redo 和存档恢复，以及 Ready 空态与已启动 F0 的快照、步号和诊断能否同步。原始静态检查产物为 `tmp/docs-artifacts/task_c4ac4d4c/check-ue.py` 和同目录的 `check-ue.log`。
