# task_dda406f6 音频混音分组压缩器作者 UE

- 变更路径为 `docs/designs/audio-mixer-compressor-ue.md` 和本记录。基于签收提交 `dc32316` 的 `docs/designs/audio-mixer-compressor.md`，核对现有 `crates/me-editor/src/audio_mixer_panel.rs`、`crates/me-editor/src/audio_mixer_reverb.rs`、`crates/me-editor/src/audio_mixer_input.rs` 和 `crates/me-editor/src/audio_mixer_number.rs`。新增 CMP-U01～06，覆盖插入归属、参数边界、旁路及移除历史、保存重开、Play 恢复和窄栏键盘。
- 快速检查执行 `python tmp/docs-artifacts/task_dda406f6/check_ue.py`，退出 `0`。核对 5 个相对链接及锚点、6 个连续 UE 编号、对 CMP-01～06 的映射，以及四项初值、上下限和步进刻度。脚本为本地产物。
- 提交前执行 `git diff --cached --check` 和 `git diff --cached --name-status -- docs`，退出均为 `0`。暂存区仅有本任务两份 Markdown 文档。
- 待实现后使用共享 QA 冻结的 Editor 候选运行 CMP-U01～06。本轮未执行运行时测试或抓帧。重点验证 `200 px` 下焦点滚动和错误换行、外部变更写保护，以及回声合入后的 v4/v5 兼容矩阵。候选命令与证据要求见 UE §5。
