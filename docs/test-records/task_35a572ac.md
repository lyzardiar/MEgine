# task_35a572ac 音频混音分组压缩器

候选源码提交 `a33283bd3a9fae25b9f9e073beadab2e59afc813`。

## 变更与验证范围

- `crates/me-audio/src/mixer_compressor.rs` 和 `mixer_{graph,session,snapshot}.rs` 接入子组汇流后的立体声联动压缩，处理顺序为低通、混响、压缩器、分组推子和门控。回调复用插入命令与会话边界，按实际采样率推进包络和 5 ms 旁路。
- `crates/me-project/src/audio_mixer.rs` 使用 v5 保存，读取隐式 v1、显式 v1～v3 和 v5。v4 预留给回声。`crates/me-cli/src/audio_mixer_pack.rs` 复用同一档案预检和原始字节复制。
- `crates/me-editor/src/audio_mixer_compressor.rs` 为 Mixer 和 Project Settings 提供同一组槽位、数值草稿、滑杆、焦点和事务。`crates/me-editor/src/headless_audio_mixer_compressor.rs` 复用生产输入与布局，提供 CMP-U01～06 回放和离屏探针。
- `crates/me-editor/src/headless_audio_mixer_sample.rs` 与 `crates/me-player/src/audio_capture/sample.rs` 提供按样本帧执行的 `set_compressor` 命令。参数名为 `group_id`、`threshold_db`、`ratio`、`attack_ms`、`release_ms`、`bypass`。

## 本次检查

| 命令 | 覆盖 | 实际结果 |
| --- | --- | --- |
| `git diff --check` | 工作树差异空白检查 | 退出 `0` |
| `rustfmt --edition 2024 --config skip_children=true --emit stdout <变更文件>` | 28 个 Rust 文件语法解析 | 退出 `0` |
| `git diff --cached --name-status -- docs` 和 `git diff --cached --check` | 文档边界和暂存差异 | 退出 `0`。仅新增本记录 |
| `cargo test -q -p me-audio --lib mixer_compressor` | CMP-01～06 样本公式、逐位直通、127 帧分块、44.1 kHz、5 ms 旁路、反向切换、暂停、旧档 PCM、汇流和组隔离 | 退出 `0`。5 项通过，0 项失败，42 项过滤 |
| `cargo test -q -p me-project --test audio_mixer` | CMP-05 旧档无写入、v5 往返、非法新字段、重复字段和参数校验 | 退出 `0`。5 项通过，0 项失败 |
| `cargo test -q -p me-cli --test audio_cook audio_mixer_` | CMP-05 Cook 原始字节复制、前置退出 `3`、既有发布物保留 | 首次退出 `1`。构建读到缺少压缩器的 `me-project` 产物 |
| `cargo test -q -p me-player cmp05_player_reads_v5_and_sample_addresses_compressor_bypass` | CMP-04/05 隔离包根读取、逐帧旁路与档案保留 | 首次退出 `1`。构建读到缺少压缩器的 `me-project` 产物 |
| `cargo check -q -p me-editor --message-format=short` | Editor 单包类型检查 | 退出 `0`。编译器警告位于已有物理、UI 和 Editor 文件 |
| `cargo run -q -p me-editor -- --nographics --verify-audio-mixer tmp/docs-artifacts/task_35a572ac/editor --audio-mixer-compressor-only --capture-audio-mixer-frames` | CMP-U01～06 生产作者回放、布局检查和离屏抓帧 | 首次退出 `1`。构建读到缺少压缩器的 `me-project` 产物 |

三项失败的编译错误为 `E0432` 和 `E0609`，均缺少本分支已提交的 `MixerCompressorDef` 和 `MixerGroupDef.compressor`。本次用相同命令追加 Cargo 参数 `--config profile.dev.package.me-project.debug=1`，在共享 `target/` 中使用单独的 `me-project` Debug 指纹重试。重试已进入队列，首次构建未生成作者回放报告或离屏帧。首次命令日志保存在 `tmp/docs-artifacts/task_35a572ac/commands/`，其中 `audio.log` 的 SHA-256 为 `c5054ab1e6d20985baca321cc5db1d7b297108346e8447def8300e5bc6fa7dc4`。

离屏报告路径为 `tmp/docs-artifacts/task_35a572ac/editor/audio-mixer-compressor-editor.json`，帧输出目录为同目录下的 `cmp-u-frames/`。共享候选可执行 `<候选编辑器> --nographics --verify-audio-mixer tmp/docs-artifacts/task_35a572ac/editor --audio-mixer-compressor-only --capture-audio-mixer-frames`。移除 `--capture-audio-mixer-frames` 可仅执行作者回放和布局断言。共享 Mixer 批次使用相同入口并省略 `--audio-mixer-compressor-only`。

## 待批次验证

- 回声代码合入后验证 v4 迁移至 v5、回声字段保持、低通 → 混响 → 回声 → 压缩器顺序，以及两入口 200 px 下全部插入的焦点顺序。
- 在同一共享候选上验证 Editor 与隔离 Cooked Player 的完整样本矩阵。记录候选哈希、二进制 SHA-256、首个推进帧、最大误差、逐位判定、退出码和离屏帧路径。

## 与 rewrite/v2 合并

- 混音档案读取 v1～v5，保存使用 v5。v4 回声字段可正常读取。分组处理顺序为低通、混响、回声、压缩、推子和门控。Editor 与 Player 保留回声和压缩器的调参入口。
- `rustfmt --edition 2024 --config skip_children=true --emit stdout <变更文件>` 检查相对基线变更的 30 个 Rust 文件，退出 `0`。`git diff --cached --check MERGE_HEAD` 退出 `0`。
- 合并候选的定向类型检查命令为 `cargo check -p me-project -p me-audio -p me-cli -p me-editor -p me-player --tests --message-format=short`。无头作者回放和 Cook／Player 运行验证保留在批次范围内。
