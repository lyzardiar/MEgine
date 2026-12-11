# subtask_3ffa7f11 · Mixer 低通 v3 归档与 Cook 预检

依据 [第 3 轮规格 §1、LP-01、LP-08](../designs/audio-mixer-group-low-pass-round3.md)。覆盖工程归档和发布预检。

## 变更

- `crates/me-project/src/audio_mixer.rs` 提供 `MixerLowPassDef` 和可选分组低通。添加默认 5000 Hz，旁路关闭。缺文件使用内置分组。v1／v2 读取时只在内存升级，v2 混响随档保存。v1／v2 拒绝显式 `low_pass`，包括 `None`。显式保存才写 v3，沿用原子保存和写保护。
- `crates/me-cli/src/audio_mixer_pack.rs` 复用严格读取和原文暂存，为低通更新诊断提示。合法文件原样复制到包根，源缺失时包根省略该文件。
- `crates/me-project/tests/audio_mixer.rs`、`crates/me-cli/tests/audio_cook.rs` 覆盖归档、字节保真、无效输入和发布保护。`crates/me-cli/Cargo.toml` 与 `Cargo.lock` 登记测试所用 SHA-256 依赖。

## 快速检查

| 命令 | 实际退出码 | 结果 |
| --- | --- | --- |
| `cargo test --locked -q -p me-project --test audio_mixer` | `0` | 4 通过。覆盖缺文件、隐式和显式 v1、v2 混响、v3 同组双插入、截止频率端点、拒绝超版本和写保护。 |
| `cargo test --locked -q -p me-cli --test audio_cook audio_mixer_` | `0` | 2 通过。合法 Windows 包的源与包根字节及 SHA-256 一致。移除源并重新发布后，包根 Mixer 配置缺失。19 种无效配置共 76 次预检均退出 `3`。Windows 现有包文件集合和 SHA-256 保持一致，Windows、Web 与 Android 的新输出路径均未创建。 |
| `git diff --check` | `0` | 差异空白检查通过。 |

夹具使用 `StagingDir` 下的临时目录，测试结束时回收。未保留原始抓帧或包副本。

## 待批次验证

其他 crate 的分组构造点由并行任务接入。QA 用同一共享候选执行 `LP-01` 双端直通和回放验证，以及 `LP-08` 隔离包 Player 验证。以包根为 `--project`，通过 `--nographics --headless-audio-capture <wav> --frames <N>` 抓取实际输出，按独立 PCM 真值确认低通来自包根配置。证据写入 QA 自己的 `tmp/docs-artifacts/<验收任务ID>/`。
