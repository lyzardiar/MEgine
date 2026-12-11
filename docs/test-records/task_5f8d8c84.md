# task_5f8d8c84 音频混音分组压缩器规格

- 变更路径为 `docs/designs/audio-mixer-compressor.md` 和本记录。核对 AgentCrew 看板及基线 `bb9fc0f2fd70983203be3db5730a95e08661fd7b` 的 `crates/me-project/src/audio_mixer.rs`、`crates/me-audio/src/mixer_snapshot.rs` 和 `crates/me-cli/src/audio_mixer_pack.rs`。压缩器尚无运行时覆盖，下游任务保留。
- 快速检查执行 `python tmp/docs-artifacts/task_5f8d8c84/check_reference.py`，最终退出 `0`。独立逐帧递推核对 CMP-01、CMP-02、CMP-03、CMP-04、CMP-06 的表内 PCM 数值，复核 48 kHz 与 44.1 kHz 包络、初始旁路位模式、用例编号及文档内相对链接。脚本为本地验证产物。
- 待实现后执行 CMP-01～06 的离线 DSP、Editor、Cook 与隔离 Player 验证。本轮只交付规格，未执行引擎功能测试。CMP-05 的旧档迁移和 Cook 结果待验证。若与回声并行合入，重点对账 v4/v5 的共同解码器和旧字段保留。
