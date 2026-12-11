# task_ef02c556 Mixer 分组回声 UE 校验

变更为 [回声插入 UE](../designs/audio-mixer-group-echo-ue.md) 与本记录。检查范围为上游规格一致性、现有面板接入位置、输入及作者状态、宽度和验收条目。

| 检查 | 实际结果 |
| --- | --- |
| `git diff --exit-code aa42c4f HEAD -- docs/designs/audio-mixer-group-echo.md` | 退出 `0`，任务基线中的系统规格与获批版本一致。 |
| 查阅 `crates/me-editor/src/audio_mixer_panel.rs`、`audio_mixer_input.rs`、`audio_mixer_number.rs` 和 `headless_audio_mixer_low_pass.rs` | 退出 `0`。确认现有插入卡顺序、焦点和工具栏动作，引用现有离屏验收入口。 |
| `python -`，从标准输入执行文档检查 | 退出 `0`。验证三条规格相对链接、连续编号 `ECHO-U01～06`、四个百分比向工程比例的换算和 `184 px` 内容宽度。 |
| `git diff --cached --check` 与 `git diff --cached --name-status -- docs` | 退出 `0`。暂存范围为本 UE 规范和单任务记录。 |

本次为纯文档交付，未构建或运行 Editor。实现后以共享 QA 冻结 Editor 执行 `--nographics --verify-audio-mixer <dir> --capture-audio-mixer-frames`，覆盖 `ECHO-U01～06`。需用实际裁剪宽度和生产焦点事件验证 200 px 时的可达性，并用 v4 保存重开验证作者状态。系统规格 `ECHO-01～07` 随实现验证。本文档检查未生成原始产物，后续验收产物写入 `tmp/docs-artifacts/<验收任务ID>/`。
