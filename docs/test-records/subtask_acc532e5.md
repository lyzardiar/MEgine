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
| `cargo check -p me-editor --message-format=short` | 基线缺少 `MixerEchoDef`、`MixerGroupDef::echo`、`mixer_group_echo` 和 `set_mixer_group_echo`，共 12 条编译错误 | 101 |
| `git merge-tree --write-tree 3dc06cd 9268037` | Editor 候选与包含 Echo 依赖的父分支提交无合并冲突，合并树为 `345163eac6214fea6eef624d1c6c95aec82368cd` | 0 |
| `cargo check -p me-editor --message-format=short` | 临时引入 `3dc06cd` 的 `me-project`、`me-audio` 源文件后复测。日志中两项依赖均未重新检查，Editor 仍报同样的 12 条符号缺失。复测后已恢复工作树 | 101 |
| `git merge-tree --write-tree 81d9475 9268037` | Mixer v4 子单合入后，低通档案版本断言存在冲突。本次补交已统一该断言 | 1 |
| `git merge-tree --write-tree 81d9475 86ce597` | 低通断言统一后合并预检通过，合并树为 `69b19c6fd10a9e60e29a7df4c958102a77a92c12` | 0 |
| `cargo check -p me-editor --message-format=short --config profile.dev.package.me-project.debug=1 --config profile.dev.package.me-audio.debug=1` | `86ce597` 临时引入父分支 `81d9475` 的两个依赖 crate 文件，使用共享 `target/` 检查。两个诊断级别覆盖用于重新检查依赖，Editor 单包通过，Cargo 报告耗时 2 分 08 秒。复测后已恢复工作树 | 0 |

基线日志为 `tmp/docs-artifacts/subtask_acc532e5/cargo-check.log`。SHA-256 为 `a7c3bbbd321935b02cfe75d2b7d604c2377bd80ad2e423c276ac7867d93eeb51`。
临时依赖复测日志为 `tmp/docs-artifacts/subtask_acc532e5/cargo-check-integrated.log`。SHA-256 为 `84dfebc56dd1018a6bb1b601cac3ff8b09e0fd0d9984c89d9211117b56b733a8`。
v4 单包通过日志为 `tmp/docs-artifacts/subtask_acc532e5/cargo-check-v4.log`。SHA-256 为 `0fef7bdb494a63e961cf63fb86b531c515ce953df055959976159a9653ee715e`。

## 待批次验证

将本候选合入已包含 Mixer v4 和 AudioEngine Echo 热改方法的父分支后，对冻结 Editor 候选执行以下检查与无头验收。

```powershell
cargo check -p me-editor --message-format=short
cargo run -q -p me-editor -- --nographics --verify-audio-mixer tmp/docs-artifacts/subtask_acc532e5 --capture-audio-mixer-frames
```

- ECHO-U01～06 覆盖插入归属、无效输入保值、撤销重做、保存重开、Play 和写保护，以及 560／300／200 px 布局与正反向 Tab 滚动。
- 复用同批验收执行 Mixer 既有回归和 `set_echo` 声学样本。记录候选提交、二进制 SHA-256、退出码、`audio-mixer-editor.json` 和 `echo-u06-frames/` 产物路径。
- ECHO-U01～06、既有 Mixer 回归与 `set_echo` 声学样本均未执行。集成验证须保留父分支的 v4 数据结构和运行时插入 API。
