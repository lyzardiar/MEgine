# 音频混音分组｜压缩器长数值录入

## 变更与验证范围

- `crates/me-editor/src/audio_mixer_number.rs` 和 `crates/me-editor/src/audio_mixer_compressor.rs` 保留完整压缩器数值草稿，在裁剪宽度内按字体测量结果显示光标附近文本。单位继续占用独立布局空间。
- `crates/me-editor/src/audio_mixer_input.rs` 为压缩器数值框接入 Ctrl+V，复用编辑器系统剪贴板读取。
- `crates/me-editor/src/headless_audio_mixer_compressor.rs` 扩展 CMP-U02、U03、U04 和 U06。覆盖 39 字符非零 Threshold、保存重开、撤销恢复、200 px 双入口的逐键输入和粘贴，以及左右键、Home、End。非法文本保留草稿和焦点，验证配置、运行时值、脏标和撤销历史。

## 定向检查与回放

| 命令 | 实际结果 |
| --- | --- |
| `git diff --check` | 退出 0。 |
| `rustfmt --edition 2024 --emit stdout crates/me-editor/src/<变更文件>.rs` | 对上述四个 Rust 文件逐一解析，均退出 0。输出送入 `Out-Null`。 |
| `cargo run -q -p me-editor -- --nographics --verify-audio-mixer tmp/docs-artifacts/task_2da6f9be/replay --audio-mixer-compressor-only` | 排队约 20 分钟后撤回本任务的队列请求，会话退出 `-1`。未开始编译或回放，无运行判定。 |

排队日志位于 `tmp/docs-artifacts/task_2da6f9be/replay.log`。走查复跑使用候选 Editor 的同一组参数并追加 `--capture-audio-mixer-frames`。预期报告入口为 `tmp/docs-artifacts/task_2da6f9be/replay/audio-mixer-compressor-editor.json`，新增离屏帧为双入口的 `*-200-long-threshold.png`。

## 待批次验证与风险

离屏视觉复查沿用 `task_0f9cc4cc`。回放注入剪贴板文本以覆盖快捷键路由和插入逻辑，系统剪贴板读取沿用现有平台适配。跨包回归和发布验证由共享候选批次执行。
