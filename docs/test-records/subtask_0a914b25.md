# subtask_0a914b25 共享混音运行时与无设备推进

## 变更与接线

- `crates/me-audio/src/mixer_graph.rs` 按工程图创建 Kira 子轨，Master 绑定最终主轨，旧 Bus 保留原有路由与预览行为。
- `crates/me-audio/src/mixer_snapshot.rs` 在同一片音频处理边界发布命令，以 48 kHz 采样时间进行线性幅度、SmoothStep、EqualPower 插值。重新定向快照时取实际已渲染的边界增益，手调只解绑该组，独奏仅门控各组直连音源。
- `crates/me-audio/src/voice_routing.rs` 让改绑期间的新旧 Kira 句柄共用一次 PCM 渲染及流式读取，旧路径以 240 帧渐隐并卸载。孤儿路由回退 Master，恢复原 ID 时用 480 帧交叉淡化。
- `crates/me-audio/src/headless_backend.rs` 用 Kira Renderer 产出 48 kHz 双声道 PCM，保留主总线捕获环。设备回退复用活跃语音消费者和在途快照。
- `crates/me-audio/src/mixer_session.rs` 接入工程配置降级、Play 作者态备份、Stop 还原和场景重置。对宿主的序列化、存盘写锁和 Editor 脏标由对应接线子单维护。
- `crates/me-audio/src/{lib,engine,render_sound,scene,streaming,voice,tests,mixer_tests}.rs` 接入现有入口、无头采样和定向用例。`crates/me-audio/Cargo.toml` 与 `Cargo.lock` 引入共享的 `me-project` 配置模型。

`me_audio` 重导出 `MixerGroupRef`、`MixerGroupId`、`MixerSnapshotId`。在构造完整的 `AudioSource` 字面量时，接线方须传入 `pub output_group: Option<MixerGroupRef>` 对应的场景字段，旧场景传 `None`。存盘应保持孤儿引用。Player 可继续使用 `set_mock_capture_capacity` 和 `drain_mock_capture`。

```rust
AudioEngine::load_project_mixer(&mut self, project: &Path) -> Result<(), AudioError>
AudioEngine::reset_mixer_for_scene(&mut self, startup: Option<MixerSnapshotId>) -> Result<(), AudioError>
AudioEngine::mixer_group(&self, name: &str) -> Option<MixerGroupRef>
AudioEngine::mixer_group_volume(&self, id: MixerGroupId) -> Option<f32>
AudioEngine::mixer_group_muted(&self, id: MixerGroupId) -> Option<bool>
AudioEngine::set_mixer_group_volume(&mut self, id: MixerGroupId, volume: f32, fade_seconds: f64) -> Result<(), AudioError>
AudioEngine::set_mixer_group_muted(&mut self, id: MixerGroupId, muted: bool, fade_seconds: f64) -> Result<(), AudioError>
AudioEngine::active_mixer_snapshot(&self) -> (MixerSnapshotId, &str)
AudioEngine::is_snapshot_transitioning(&self) -> bool
AudioEngine::transition_to_snapshot(&mut self, name: &str, duration_seconds: f64, curve: MixerCurve) -> Result<(), AudioError>
AudioEngine::mixer_group_solo(&self, id: MixerGroupId) -> Option<bool>
AudioEngine::set_mixer_group_solo(&mut self, id: MixerGroupId, solo: bool) -> Result<(), AudioError>
AudioEngine::apply_mixer_asset(&mut self, asset: me_project::audio_mixer::AudioMixerAsset) -> Result<(), AudioError>
AudioEngine::apply_mixer_load_state(&mut self, source: me_project::audio_mixer::AudioMixerLoadState) -> Result<(), AudioError>
AudioEngine::set_mock_capture_capacity(&mut self, frames: usize)
AudioEngine::drain_mock_capture(&mut self, output: &mut [f32]) -> usize
```

`MixerCurve` 提供 `LinearAmplitude`、`SmoothStep`、`EqualPower`。Cooked Player 可用 `AudioMixerAsset::load_state_from_ron` 读取 VFS 字节并交给 `apply_mixer_load_state`。场景接线应在实例化实体前调用 `reset_mixer_for_scene`，再由 PostUpdate 处理自动起播。

## 验证

- `cargo test -p me-audio --lib -q` 最终退出 `0`。22 项通过、0 项失败、0 项忽略。9 项新增用例覆盖旧四总线位级输出、孤儿引用保留及告警去重、恢复交叉淡化、层级静音和独奏透传、三种过渡曲线、首样本瞬切、连续打断和同帧仲裁、单组手动解绑、240 帧流式改绑和计数连续、场景策略、配置降级及 60 Hz 每步 800 帧。首轮测试退出 `1`，旧欠载用例已迁移到无头 Renderer 入口，保留绕过流式预读的测试条件并纳入通过结果。
- `cargo check -q -p me-audio --message-format=short` 重试退出 `1`，`me-asset` 报 `E0463`（无法加载 `me_base`、`me_platform`、`me_project`、`symphonia` 等依赖）及伴随的 `E0432`。上述最终 `cargo test` 成功编译目标包及其依赖并完成运行。
- `git diff --check` 与 `git diff --cached --check` 均退出 `0`，暂存的 `docs/` 路径只有本任务记录。
- 待批次验证场景历史归档、脚本和 Editor 接线，以及冻结候选的 Editor／Player 主总线独立对账。无头用例通过 `simulate_device_loss` 验证软件切换路径。物理声卡热拔出本轮未实测。
- 本地产物路径无，单包证据为终端回执，无截图和导出包留存。
