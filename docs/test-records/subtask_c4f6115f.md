# subtask_c4f6115f · 共享监听器仲裁与同语音空间同步

## 变更范围

- `crates/me-audio/src/` 提供启用字段、共享仲裁、监听器遥测、会话告警去重和空间参数更新。
- `crates/me-scene/src/` 在 PostUpdate 层级顺序和世界变换更新后采集候选，使用实时场景 ID 和相机状态。
- `crates/me-editor/src/` 接入 Inspector 和场景语音读数，为默认 3D、2D 场景模板的主相机挂载监听器。
- `crates/me-cli/src/bench.rs` 更新基准场景监听器构造。

## 定向回执

| 命令 | 范围 | 实际结果、退出码 |
| --- | --- | --- |
| `cargo test -q -p me-scene --lib listener_ -- --nocapture` | 初次编译 | 退出码 1，共享依赖工件引用了旧版 API |
| `cargo test --config profile.test.package.me-audio.codegen-units=113 -q -p me-scene --lib listener_ -- --nocapture` | L-SEL-01～10、同帧层级与变换、同声切镜采样 | 补齐夹具的世界变换后通过，2 通过、0 失败，退出码 0 |
| `cargo test -q -p me-audio --lib spatial_sync_keeps_voice_through_deadzone_ramp_silence_and_recovery -- --nocapture` | 初次编译 | 退出码 1，资源派生的 Bevy 导入缺失，已补齐 |
| `cargo test --config profile.test.package.me-audio.codegen-units=113 -q -p me-audio --lib spatial_sync_keeps_voice_through_deadzone_ramp_silence_and_recovery -- --nocapture` | 独立 AudioPlugin、PCM 平滑、死区、Mixer 路由、持续游标 | 补齐夹具的世界变换后通过，1 通过、0 失败，退出码 0 |
| `cargo check -p me-editor --tests --message-format=short` | Editor 及其测试的类型检查 | 通过，退出码 0。完成后仅调整 Editor 测试夹具的世界变换 |
| `git diff --check` | 差异空白与冲突标记 | 通过，退出码 0 |

实测为 48 kHz 内存 PCM。切镜当帧从右侧声道切至左侧声道，语音 ID 保持且游标推进至 1600 帧。独立音频测试在第 480 个采样帧收敛至静音，持续静音期间语音保持 Playing，移回范围恢复响度，切为非空间后双声道居中。测试结束时同一语音的游标为 5600 帧。提交钩子的架构检查通过。

## 待批次验证

- 共享 Release 下的 Editor／Player 夹具总表、流式采样、暂停与单步、作者工具离屏走查，沿用第 3 轮验收计划。
- 现有 presence-only 归档与事务构造由兼容常量提供默认启用实例。监听器启用字段的持久化与事务接线由上游对应分片负责。
- 桌面 Player 已装配 ScenePlugin。Android Player 的场景接线与双端验收由 Player 分片覆盖。
- 定向测试在内存断言 PCM，未生成本地产物。
