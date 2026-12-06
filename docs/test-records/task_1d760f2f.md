# task_1d760f2f · Mixer 混响控件与状态规格

- 变更路径为 `docs/designs/audio-mixer-group-reverb-ue.md` 和本记录。规格覆盖插入归属、六类界面状态、所有快照共用说明、参数显示与输入、作者保存、键盘交互和三档布局。
- 快速检查运行 `python -`（通过标准输入传入文档检查），退出 `0`。将当前主规格与 `git show e3e688d:docs/designs/audio-mixer-group-reverb.md` 对比，核对相对链接、状态与参数文案、`RV-07` 引用，以及 `crates/me-editor/src/audio_mixer_panel.rs` 的现有路由区、保存入口和断点。现有净宽断点 `544 / 284 px` 对应面板宽 `560 / 300 px`，面板宽 `200 px` 的净宽为 `184 px`。
- 暂存检查执行 `git diff --cached --check` 和 `git diff --cached --name-status -- docs`，均退出 `0`，仅新增本任务两份 Markdown。
- 待批次验证为 `RV-07` 的 Editor 交互与离屏走查。使用共享 QA 冻结候选执行 `--nographics --verify-audio-mixer <dir>`，按 UE 规格 §4 核查，重点观察窄栏文字及焦点露出、旁路参数保留和 Stop 后作者脏标恢复。本轮仅交付规格，未运行 Editor，无运行产物。后续走查产物路径为 `tmp/docs-artifacts/task_0d5ceadf/`。
