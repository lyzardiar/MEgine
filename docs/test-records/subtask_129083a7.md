# subtask_129083a7 空间音频监听器归档

- 规格范围为 `spatial-audio-authoring-round3.md` §1、`spatial-audio-authoring.md` §1.2～1.3 和 SP-06 的归档、Prefab、作者快照与场景事务。
- `crates/me-scene/src/format.rs`、`audio.rs`、`format/{binary,spawn}.rs` 写入 MSCENE58 并往返具名 `enabled`。旧 RON 的 `Some(())` 升为启用，缺省行重存时继续省略监听器。场景 DTO 通过转换使用运行时分片的 `me_audio::AudioListener { enabled }`。
- `crates/me-scene/src/format/legacy/{common,v57}.rs` 和历史解码器保留各自的 rkyv 单元监听器布局。`crates/me-scene/src/format/fixtures/audio_listener_v57.bin` 是固定输入。
- `crates/me-scene/src/{audio_transaction,canvas_transaction,transaction}.rs` 和 `transaction/dry_run.rs` 保留增删入口并提供 `SceneOp::SetAudioListenerState`，撤销和重做恢复组件缺省或具体的启用状态。
- `crates/me-scene/src/format/audio_tests.rs` 对账旧档、现档、Prefab、撤销重做、作者快照和 Mixer 数据。

## 复现

用基线 `39ec8e4` 生成夹具。将以下程序保存为 `crates/me-scene/examples/freeze_audio_v57.rs`，执行 `cargo run -q -p me-scene --example freeze_audio_v57`。

```rust
use me_project::audio_mixer::MixerSnapshotId;
use me_scene::format::{load_scene_ron, save_scene_bin};
use std::path::Path;

fn main() {
    let mut scene = load_scene_ron(Path::new("assets/audio-mixer-snapshots/scenes/MixerVerify.mscene.ron")).unwrap();
    scene.audio_startup_snapshot = Some(MixerSnapshotId(me_base::AssetGuid::from_hash(b"audio-listener-v57")));
    save_scene_bin(Path::new("crates/me-scene/src/format/fixtures/audio_listener_v57.bin"), &scene).unwrap();
}
```

集成运行时分片后执行 `cargo test -q -p me-scene --lib --message-format=short -- format::audio_tests format::legacy::v56`。提交前运行 `git diff --cached --check` 和 `git diff --cached --name-status -- docs`。

## 实测

- 基线写入退出码 0。夹具为 34,300 字节，魔数 `MSCENE57`，SHA-256 `996d80d7a48b4bff8e0c57813e03cc1feb642ee71bd8ee3e1775bcabc8386b9d`。
- 静态布局核对退出码 0，确认基线的 22 处历史记录字段均指向冻结的单元类型。
- 首轮定向编译退出码 101。已移除重复 Serde 标注，并给 v42 测试用的旧单元类型补充 Serde 读取支持。定向测试在隔离工作区临时使用运行时分片 `subtask_c4f6115f` 的监听器定义。原始日志在 `tmp/docs-artifacts/subtask_129083a7/me-scene-tests.log`，重跑日志为同目录的 `me-scene-retest.log`。

- 修复后重跑退出码 0，8 项通过、0 项失败。覆盖实际发布的 MixerVerify RON、固定 v57、v56 双布局、现版 RON／BIN、Prefab、作者快照和事务撤销／重做。Mixer 有效路由、孤儿 ID、未绑定状态和场景快照覆盖全部通过对账。
- 首次提交门禁通过，架构检查覆盖 26 个 crate，45 个行数软警告。资产校验 0 项错误。

待批次验证为 SP-06 的 Editor／Player 应用级生命周期、选中状态、脏标与撤销栈还原。候选和回执由下游 QA 汇总。
