# subtask_3bf5b2fb · MSCENE52 音源路由归档

## 变更范围

- `crates/me-scene/src/audio.rs` 在 ECS 音源与归档之间复制完整 `output_group`，继续保存旧 `bus`。现有 `SetAudioSource` 的比较、应用、撤销和重做沿用同一转换。
- `crates/me-scene/src/format.rs`、`format/binary.rs` 和 `format/legacy/` 写入 MSCENE52，并从 MSCENE51 及更早的冻结布局读取。历代含音源的二进制归档共用旧音源定义，迁移后输出组默认为 `None`。旧 RON 继续识别 `Bgm`。
- `crates/me-scene/src/format/audio_tests.rs` 新增单包回归，覆盖真实 MSCENE51 字段布局生成的带音源样本、MSCENE49 带音源样本、MSCENE52 和 RON 往返、孤儿保护、事务撤销、快照清除和只读加载。已有测试继续覆盖仓库里的 MSCENE22、23、24 固定样本。
- `Cargo.lock` 和 `crates/me-scene/Cargo.toml` 登记项目混音资产依赖。Player 音频报告与 Editor 两个离屏夹具中的场景字面量补齐可选字段默认值。

## Player 和 Editor 接入

- Player 在 `crates/me-player/src/main.rs` 的 `restore_player_scene` 入口可直接读取 `scene.audio_startup_snapshot: Option<MixerSnapshotId>`。文件加载与 `me_scene::load_scene_from_vfs` 返回同一字段。运行层在旧语音清理之后、`try_restore_scene_snapshot` 生成新实体之前选择并应用快照。场景没有覆盖值时采用工程 `default_snapshot`，场景中原有快照 ID 保持原值。
- 成功恢复后，`me_scene::SceneStartupSnapshot` 提供作者指定的覆盖值，场景未指定时该资源会被移除。场景文档捕获及 Play/Stop 场景备份均从该资源回收作者值。实际的混音器切换由调用层执行。
- Editor 显式保存前以可写的作者混音资产调用 `SceneAsset::refresh_audio_group_name_hints(&mixer)`，随后执行原有保存。入口只按 ID 更新匹配名称，保留孤儿 ID 和提示，并返回刷新条数。加载和运行时回退路径无需调用。

## 已执行

| 命令或操作 | 退出码 | 结果 |
| --- | --- | --- |
| `git diff --check` | 0 | 补丁空白检查通过 |
| `rustfmt --edition 2024 --config skip_children=true --emit stdout <改动文件>` | 0 | 59 个 Rust 文件解析通过，输出丢弃 |
| `python scripts/check-arch.py` | 0 | 25 个 crate，通过，37 条文件软限警告 |
| Python 定向比较基线 `3b8c4f8` 与冻结声明 | 0 | 场景根、实体及音源字段顺序、类型和归档属性一致，46 个旧版转换显式补齐空快照。比对 SHA-256 为 `66f13437b0aeae638a8852cd1715140f08a4529318382ff0e2e405a0d75d5ea5` |
| `rg -n 'MixerGroupRef\|pub output_group:' crates/me-audio/src/lib.rs` | 1 | 本分支尚无共享导出及字段，并行子单 `subtask_0a914b25` 已存在同签名的工作中实现 |
| `cargo check -p me-scene --tests --message-format=short` | -1 | 受管队列等待超过 12 分钟，核实共享类型尚未合流后取消排队，未进入编译 |

## 合流复验与本地产物

- 本分支依赖并行混音运行时的 `me_audio::MixerGroupRef` 与 `AudioSource::output_group`。合流后运行 `cargo check -p me-scene --tests --message-format=short`，再运行 `cargo test -q -p me-scene --lib audio_scene_`。后者覆盖当前路由与既有音频事务、历史归档和会话隔离。
- 批次验证补跑 Player 和 Editor 的启动快照选择、同帧应用及工程默认回退。新增场景测试使用 `tmp/docs-artifacts/scene-audio-test-mixer-archive-<PID>/`，测试结束自动清理。静态检查结果见上表。
