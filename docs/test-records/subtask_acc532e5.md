# subtask_acc532e5 Mixer Echo 作者入口

## 变更范围

- `crates/me-editor/src/audio_mixer_echo.rs` 实现 Mixer 和 Project Settings 共用的 Echo 卡片、键盘与指针操作，以及作者事务和 Play 会话操作。
- `crates/me-editor/src/audio_mixer_{actions,input,panel}.rs`、`editor_audio_host.rs`、`main.rs` 接入稳定组 ID、焦点滚动、保存冲突写保护、撤销重做和 Play／Stop。
- `crates/me-editor/src/headless_audio_mixer{,_echo,_low_pass,_sample,_ui}.rs` 注册 ECHO-U01～06，增加 `set_echo` 采样动作，更新 v4 和 Tab 顺序相关的既有断言，并补齐旧分组字面量。

## 快速检查

| 命令 | 实际结果 | 退出码 |
| --- | --- | --- |
| `rustfmt --edition 2024 --config skip_children=true --emit stdout <变更的 .rs 文件>` | 11 个 Rust 文件语法解析通过，输出丢弃 | 0 |
| `git diff --cached --check` | 暂存差异空白检查通过 | 0 |
| `rg -n 'struct MixerEchoDef\|fn (mixer_group_echo\|set_mixer_group_echo)\(' crates/me-project/src crates/me-audio/src` | 未找到数据结构和音频热改接口，当前分支基线 `75bcd94` 的 Mixer 档案版本为 v3 | 1 |
| `cargo check -p me-editor --message-format=short` | 已提交到受管队列，记录时尚未开始编译 | 未返回 |

本地诊断路径为 `tmp/docs-artifacts/subtask_acc532e5/cargo-check.log`。

## 待批次验证

合入提供 Mixer v4、`MixerEchoDef`、`MixerGroupDef::echo` 和 AudioEngine Echo 热改方法的依赖提交后，复用主工作区的 Cargo 缓存执行单包检查。对冻结 Editor 候选执行无头验收。

```powershell
cargo check -p me-editor --message-format=short
cargo run -q -p me-editor -- --nographics --verify-audio-mixer tmp/docs-artifacts/subtask_acc532e5 --capture-audio-mixer-frames
```

- ECHO-U01～06 覆盖插入归属、无效输入保值、撤销重做、保存重开、Play 和写保护，以及 560／300／200 px 布局与正反向 Tab 滚动。
- 复用同批验收执行 Mixer 既有回归和 `set_echo` 声学样本。记录候选提交、二进制 SHA-256、退出码、`audio-mixer-editor.json` 和 `echo-u06-frames/` 产物路径。
- 当前候选依赖 v4 数据结构和运行时插入 API。ECHO-U01～06、既有 Mixer 回归与 `set_echo` 声学样本均未执行。
