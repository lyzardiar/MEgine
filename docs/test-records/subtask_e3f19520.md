# subtask_e3f19520 · Mixer 生产 DSP 与会话生命周期

## 变更与验证范围

- `crates/me-audio/src/mixer_reverb.rs` 实现四条独立立体声反馈延迟线，按设备采样率设置长度和 5 ms 平滑时长。历史在原轨上推进，稳定旁路和零 Wet 保留干声位模式。
- `crates/me-audio/src/{lib,mixer_graph,mixer_snapshot,mixer_session,scene}.rs` 在组汇流后、推子前处理插入。现有混音命令批次批量提交参数，Solo 与会话清空在生产渲染边界锁存。单源 Stop 保留尾音，场景切换保留现行快照策略，Play Stop 恢复作者参数。
- `crates/me-audio/src/{tests,mixer_tests,mixer_reverb_tests}.rs` 从生产主输出采样，干声按位比较，湿声使用独立 f64 闭式响应及分段反馈参考，单步通过生产离屏采样缓冲比对。

## 快检

- `git diff --cached --check`，退出码 0。
- `cargo test -q -p me-audio mixer_reverb`，使用共享 `target/`，退出码 0。RV-01～RV-06 共 9 项通过、0 项失败、23 项未运行，测试执行 0.06 s。
- RV-01 六种配置逐位匹配干声，含两种 v1 版本写法及旧路由和孤儿回退。RV-02～RV-03 比对 25,615 帧及三点 RT60 衰减，停止单源后的样本继续匹配独立参考。RV-04～RV-05 验证兄弟组隔离、有效 Solo 掩码与祖先尾音清空、组／父静音及快照端点。RV-06 验证 240 帧平滑和中断、旁路清空、Pause、两种步进路径、Stop／重进、两种场景策略和设备失效后空线重建。
- 定向运行临时载入契约提交 `127bf55` 对应的 `crates/me-project/src/audio_mixer.rs`，测试完成后还原。契约 Git blob 为 `f2934c6dca4883c52b3be80cc1acd17167bffc01`，验证文件 SHA-256 为 `5ef3bccded727f287c4478683fd3417f4d8b6449ad213539fea50ccb2752eb76`。父任务已合入该契约分片。

## 下游批次

- Player 样本计划在绝对边界前结束 `render_mock_into` 分块，提交同帧命令，再开始下一段。定向用例覆盖跨 `128` 帧内部块与任意调用分块的相同 PCM，以及 `800` 帧固定步。
- 共享正式候选继续执行 Editor、Cooked Player 主输出 WAV 及绝对命令帧回执。硬件后端实录随批次验证。本轮样本仅在测试进程内比对，无持久化 PCM 或原始产物。
