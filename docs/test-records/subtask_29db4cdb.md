# subtask_29db4cdb Mixer v4 档案与发布预检

依据 [回声系统规格 §1 与 ECHO-06](../designs/audio-mixer-group-echo.md)及[回声交互规格](../designs/audio-mixer-group-echo-ue.md)，本单覆盖配置、保存和发布预检。

## 变更路径

- `crates/me-project/src/audio_mixer.rs` 提供 `MixerEchoDef` 和可选的组回声。读取合法旧档时在内存升级到 v4，显式保存才写入 v4。读取、保存和发布预检共用校验。
- `crates/me-cli/src/audio_mixer_pack.rs` 将 Echo 加入发布预检提示。包根沿用校验后复制源文件的路径。
- `crates/me-project/tests/audio_mixer.rs` 与 `crates/me-cli/tests/audio_cook.rs` 覆盖档案、写保护、包根原文和发布失败保护。
- `crates/me-audio/src/mixer{,_low_pass,_reverb}_tests.rs`、`crates/me-editor/src/audio_mixer_actions.rs` 和 `crates/me-editor/src/headless_audio_mixer_{low_pass,ui}.rs` 适配新增字段及显式保存版本。

## 本次检查

| 命令 | 实际结果 |
| --- | --- |
| `cargo test -q -p me-project --test audio_mixer` | 退出 `0`，5 项通过。覆盖隐式及显式旧档、v4 往返、旁路态、各参数边界与无效值、未来版本及保存保护。 |
| `cargo test -q -p me-cli --test audio_cook audio_mixer_` | 退出 `0`，2 项通过，3 项按过滤条件跳过。Windows 包根中的 v1～v4 与源档逐字节及 SHA-256 一致，源档缺失时重建包同样缺失。37 组非法配置的 Windows、Web、Android 发布均退出 `3`，Windows 既有发布物的文件路径和 SHA-256 保持一致。 |
| `git diff --cached --check` | 退出 `0`。暂存的文档只有本记录。 |

编译报告 `crates/me-physics/src/world2d/collider_distance2d.rs` 的 `fetch_update` 弃用警告。该警告未影响定向测试。

## 待批次验证

- Editor 离屏验证 `ECHO-U01～06`，覆盖交互、历史、Play／Stop、保存重开和窄栏。
- 在集成候选验证 Player 从隔离包根加载非默认 Echo 并捕获首抽头，执行 `ECHO-06` 的剩余运行验收和现有低通、混响回归。Web 与 Android 的合法配置打包列入下游批次。
- 本次测试的包根与指纹比较均使用测试临时目录。用例退出时清理夹具，无保留的运行产物。
