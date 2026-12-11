# task_35a572ac 音频混音分组压缩器

合并提交 `750fc445e9d66206ce2754bdc3841b337aade0d9` 纳入了 `rewrite/v2` 的回声集成提交 `84ec4b3e9f2d7da4f03404a83905656436b6e9ed`。返工在该合并提交上修正处理顺序并补充共存检查。

## 变更与验证范围

- `crates/me-audio/src/mixer_compressor.rs` 和 `mixer_{graph,session,snapshot}.rs` 接入组内汇流后的立体声联动压缩。处理顺序为低通 → 混响 → 回声 → 压缩 → 推子与门控。回调复用插入命令与会话边界，按实际采样率推进包络和 5 ms 旁路。
- `crates/me-project/src/audio_mixer.rs` 读取隐式 v1 和显式 v1～v5，以 v5 保存并保留 v4 回声字段。旧版档案中的显式压缩器字段触发预检错误。`crates/me-cli/src/audio_mixer_pack.rs` 复用同一档案预检并逐字节复制合法原档。
- `crates/me-editor/src/audio_mixer_compressor.rs` 为 Mixer 和 Project Settings 提供同一组槽位、数值草稿、滑杆、焦点和事务。`crates/me-editor/src/headless_audio_mixer_compressor.rs` 复用生产输入与布局，提供 CMP-U01～06 回放和离屏探针。
- `crates/me-editor/src/headless_audio_mixer_sample.rs` 与 `crates/me-player/src/audio_capture/sample.rs` 提供按样本帧执行的 `set_compressor` 命令。参数名为 `group_id`、`threshold_db`、`ratio`、`attack_ms`、`release_ms`、`bypass`。

## 合并前检查

本节结果来自源码提交 `a33283bd3a9fae25b9f9e073beadab2e59afc813`。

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

三项构建失败均报告 `E0432` 或 `E0609`，涉及共享产物中的 `MixerCompressorDef` 或 `MixerGroupDef.compressor`。表中 `1` 为前次脚本退出码，队列历史记录的 Cargo 退出码为 `101`。首次构建没有生成作者回放报告或离屏帧。日志位于 `tmp/docs-artifacts/task_35a572ac/commands/`。

离屏报告路径为 `tmp/docs-artifacts/task_35a572ac/editor/audio-mixer-compressor-editor.json`，帧输出目录为同目录下的 `cmp-u-frames/`。共享候选可执行 `<候选编辑器> --nographics --verify-audio-mixer tmp/docs-artifacts/task_35a572ac/editor --audio-mixer-compressor-only --capture-audio-mixer-frames`。移除 `--capture-audio-mixer-frames` 可仅执行作者回放和布局断言。共享 Mixer 批次使用相同入口并省略 `--audio-mixer-compressor-only`。

## 合并后返工检查

- `git merge -X ignore-cr-at-eol rewrite/v2` 对 `84ec4b3` 退出 `0`，返回 `Already up to date.`。对推进后的基线 `201f62f796ee5b57b0a6cd4934fe76e506167b8e` 执行 `git merge-tree --write-tree HEAD origin/rewrite/v2`，退出 `0`。
- `git diff --cached --name-status -- docs` 与 `git diff --cached --check` 退出 `0`。暂存的文档变更仅含本记录。
- `rustfmt --edition 2024 --config skip_children=true --emit stdout <候选 Rust 文件>` 解析相对 `84ec4b3` 变更的 30 个文件，均退出 `0`。`git diff --check 84ec4b3` 退出 `0`。
- `crates/me-audio/src/mixer_compressor_tests.rs` 加入 v4 回声档升级前后的 PCM 逐位对比，以及辨别回声在压缩之前的脉冲用例。`crates/me-project/tests/audio_mixer.rs` 检查 v4 原字节及回声和压缩器同组保存为 v5 后重开。
- `crates/me-editor/src/headless_audio_mixer_compressor.rs` 保留无文件及 v3 回放，增加 v4 回声夹具、保存重开和两入口 200 px 的正反 Tab。`crates/me-editor/src/headless_audio_mixer_echo.rs` 在共享回放中检查回声之后的压缩器空槽。

原 `750fc44` 类型检查的队列条目仍为 `queued`，对应进程已退出，未找到退出码或日志。按原命令重排，并使用共享 `target/`。

| 命令 | 实际结果 | 日志 |
| --- | --- | --- |
| `cargo check -p me-project -p me-audio -p me-cli -p me-editor -p me-player --tests --message-format=short` | 首次退出 `101`。`me-project/tests/audio_mixer.rs` 报 `E0425`，两个 v1 回声预检夹具在合并时失去变量定义。已修复并按原命令复测。 | `tmp/docs-artifacts/task_35a572ac/commands/merge-check.log` |
| 同一五包类型检查命令 | 复测退出 `0`。未读到缺少插入字段的旧产物，沿用共享缓存指纹。 | `tmp/docs-artifacts/task_35a572ac/commands/merge-check-fixed.log` |
| `cargo test -q -p me-project --test audio_mixer` | 退出 `0`。6 项通过，0 项失败，覆盖旧档字段限制、v4 原字节与 v5 同组插入往返。 | `tmp/docs-artifacts/task_35a572ac/commands/merge-project-test.log` |
| `cargo test -q -p me-audio --lib mixer_compressor` | 退出 `0`。6 项通过，0 项失败，52 项过滤。覆盖样本真值、块边界、5 ms 旁路、回声与压缩顺序及 v4 升级前后 PCM 逐位相等。 | `tmp/docs-artifacts/task_35a572ac/commands/merge-audio-test.log` |

DSP 日志 SHA-256 为 `b5f1b23e29d333189882c8ce5f5650767670a6f93726c8fc55bccbead8046d60`，类型检查复测日志 SHA-256 为 `a98ea5a3564bd435434c42100fb2418f11a1369f9bca73b763d79b448151c113`。

## 待批次验证

`task_f1ad6e6e` 承接共享候选上的 CMP-U01～06 作者回放与离屏抓帧、完整 Editor 和隔离 Cooked Player PCM、Cook 预检与发布验证。记录候选哈希、二进制 SHA-256、首个推进帧、最大误差、逐位判定、退出码和离屏帧路径。
