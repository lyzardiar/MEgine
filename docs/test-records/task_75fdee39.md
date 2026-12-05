# task_75fdee39 · 活动音频监听器与空间衰减作者工具

## 变更与检查范围

- 新增 [第 3 轮交接](../designs/spatial-audio-authoring-round3.md)，固定旧档转换、运行态仲裁、共享 Inspector 接入顺序与冻结候选验收范围。
- 核对 `crates/me-scene/src/format.rs`、`crates/me-scene/src/format/binary.rs`、`crates/me-scene/src/format/legacy/`、`crates/me-scene/src/audio.rs`、`crates/me-audio/src/scene.rs`、`crates/me-editor/src/inspector_audio.rs`、`crates/me-editor/src/inspector_audio_routing.rs`、`crates/me-player/src/args.rs` 与 `assets/audio-mixer-snapshots/scenes/MixerVerify.mscene.ron`。

## 本次快速检查

| 操作 | 实际结果 |
| --- | --- |
| PowerShell 解析交接文档相对链接，并逐项查找功能规格、UE 的验收编号 | 3 个链接可读，28 个验收编号均存在，退出码 `0`。 |
| PowerShell 断言源码中的场景版本、二进制魔数、旧夹具单元监听器、Inspector 路由调用与 Player WAV 参数 | 5 项与交接口径一致，退出码 `0`。 |

## 待批次验证

`L-SEL-01～10`、`SP-01～06`、`SAAU-01～12` 和 `AMX-04/05/11` 待实现后用同批冻结 Release 无头验证。重点核查旧二进制解码布局和 Mixer 路由回归。本轮为文档交付，未运行功能测试，无本地运行产物。后续原始证据目录为 `tmp/docs-artifacts/spatial-audio/`，共享候选目录为 `tmp/shared-release-candidates/<shortSha>/`。
