# task_8ba7d595 · 3D CPU 粒子 Inspector 与 Scene 播控图例

- 变更路径为 `docs/designs/particles-3d-cpu-billboard-ue.md` 和本记录。基线 `56ac36a`。对照母规格 §1、§2、§4、§5、2D 粒子 UE 及 `crates/me-editor/src/particle_preview_ui.rs`、`crates/me-editor/src/particle_preview_input.rs`、`crates/me-editor/src/particle_preview.rs`。
- 使用 PowerShell here-string 传入 `python -` 做文档结构、图例引用、相对链接与章节锚点检查，用 `fractions.Fraction` 推演母规格 P3D-01 的连续发射相位、回收和预算分配。退出码 `0`，通过 7 个图例、7 个播放状态、5 组 P3D-04 检查、3 个本地链接及 F0／F1／F2／F3／F4／F7 六个计数采样点。出生序号为 `0,1,4`，其中 F2 Alive 2／Dropped 1，F4 Alive 1／Dropped 2。
- 暂存后检查 `git diff --cached --check` 和 `git diff --cached --name-status -- docs`。退出码均为 `0`，暂存范围为上述两份 Markdown。
- 待共享候选验证 P3D-04。使用候选 Editor `--nographics --verify-particles-3d <out>` 验证作者事务、预览复位与隔离，使用同候选的离屏布局和点击报告核对折行、焦点顺序、中心命中及拖拽捕获。重点复核 200 逻辑像素下同时显示两类告警，以及 260／300 阈值两侧的命中框。候选按母规格冻结到 `tmp/shared-release-candidates/<shortSha>/`，原始证据写入 `tmp/docs-artifacts/`。
- 本任务为纯文档交付，无构建、离屏运行及本地产物，未计入功能测试批次。
