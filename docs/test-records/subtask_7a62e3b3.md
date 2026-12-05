# subtask_7a62e3b3 · Player 离屏空间音频采样

## 变更范围

- `crates/me-player/src/args.rs`、`main.rs` 接入生产 Player 固定步回执参数，内置演示主相机挂载默认启用的监听器。
- `crates/me-player/src/audio_capture.rs`、`audio_capture/trace.rs` 在原 IEEE Float32 WAV 路径中按步施加操作，记录共享监听器仲裁、在播语音和 WAV 稳态窗口。
- `crates/me-player/src/audio_capture/tests.rs` 增加生产无窗口会话的定向回归，并沿用旧命令的 WAV 回归。

## 固定步输入与复现命令

供 `task_2d0da770` 生成输入，`task_084039e8` 使用冻结的生产 Player 核对。示例使用正式夹具规划的 Record ID。将计划保存为 `tmp/docs-artifacts/spatial-audio/player-actions.json`。将命令中的 `<sha>`、`<夹具工程目录>` 替换为候选清单实际值。省略 `--scene` 时使用打包工程的启动场景。

```powershell
& ".\tmp\shared-release-candidates\<sha>\me-player.exe" --project "<夹具工程目录>" --scene "scenes/SpatialArena.mscene.ron" --headless-audio-capture "tmp/docs-artifacts/spatial-audio/player.wav" --frames 8 --audio-capture-actions "tmp/docs-artifacts/spatial-audio/player-actions.json" --audio-capture-report "tmp/docs-artifacts/spatial-audio/player-report.json"
```

```json
{
  "version": 1,
  "sources": [100, 101],
  "steps": [
    {"step": 1, "label": "SP-04a", "ops": [{"op":"set_position","record_id":100,"position":[0,0,0]}]},
    {"step": 2, "label": "SP-04b", "ops": [{"op":"set_camera_active","record_id":10,"active":false},{"op":"set_camera_active","record_id":20,"active":true}]},
    {"step": 3, "label": "L-SEL-08", "ops": [{"op":"set_camera_active","record_id":20,"active":false}]},
    {"step": 4, "label": "SP-04c", "ops": [{"op":"set_listener_enabled","record_id":20,"enabled":false},{"op":"set_listener_enabled","record_id":30,"enabled":true}]},
    {"step": 5, "label": "SP-05a", "ops": [{"op":"set_listener_enabled","record_id":10,"enabled":false},{"op":"set_listener_enabled","record_id":30,"enabled":false},{"op":"set_listener_enabled","record_id":20,"enabled":true},{"op":"set_camera_active","record_id":20,"active":true},{"op":"set_position","record_id":100,"position":[6,0,0]}]},
    {"step": 6, "label": "SP-05b", "ops": [{"op":"remove_listener","record_id":20}]},
    {"step": 7, "label": "SP-05c", "ops": [{"op":"create_listener","record_id":40,"position":[6,0,5]}]},
    {"step": 8, "label": "SP-03g", "ops": [{"op":"set_entity_active","record_id":100,"active":false},{"op":"play_source","record_id":101}]}
  ]
}
```

- 两个 JSON 参数成对使用。原命令 `--headless-audio-capture WAV --frames N` 可继续单独输出 WAV。`sources` 按所需回执顺序列出音源组件所在的稳定实体 ID。
- `steps` 可省略或稀疏填写。每个步号在 `1..=N` 内只出现一次。`label` 可省略。`ops` 按数组顺序在该步开始前执行，随后由常规 Player 调度传播变换、解析监听器和混音。无操作的步也有回执行。
- `set_position` 写本地坐标。`set_yaw` 接收 `degrees`，用绕本地 Y 轴的旋转替换本地旋转。SP-01 用 `set_position` 排布音源。SP-02 固定音源位置并使用 `set_yaw`。SP-03 用 `set_position` 依次采样近界、远界和重入，远界各步保留同一语音。
- `set_camera_active` 和 `set_entity_active` 使用 `active`，分别设置相机和场景实体的活动状态。`set_listener_enabled` 使用 `enabled`。`play_source` 走共享播放指令，供关闭 `play_on_awake` 的非空间对照使用。
- `remove_listener` 移除监听器组件。`despawn_entity` 销毁叶实体。`create_listener` 使用当前未占用的 `record_id` 与 `position`，创建默认启用、单位旋转的独立根监听器。实体缺失、ID 重复或操作所需组件缺失时命令报错，错误注明步号和操作序号。

## 回执字段

- 根字段为 `version`、`step_hz`、`sample_rate`、`frames_per_step`、`window` 和 `steps`。对账使用 60 Hz、48 kHz、800 帧，以及半开区间 `window: [512, 768]`。
- 每行包含 `step`、`label`、`ops`、`listener`、`voices`、`peak` 和 `rms`。`listener` 包含 `active_record_id`、`tier`、`conflict_record_ids`、`fallback_origin`、世界 `position` 与 `right`。待命相机为 Tier 1，原点回退的 ID 和 Tier 为 `null`。告警去重由音频运行时负责，QA 可从 Player 日志核对。
- 每个 `voices` 条目记录 `record_id`、`voice_id`、`cursor`、`loop_count`、`state`。未绑定语音时 ID、游标和循环计数为 `null`，状态为 `Stopped`。游标取混音后读数，循环可用 `loop_count` 区分回卷。`peak` 和 `rms` 按左右声道记录最终混音的线性值。第 `s` 步的窗口起点在 WAV 帧 `(s-1)*800+512`。

## 验证记录

- `git diff --check`、变更 Rust 文件的 `rustfmt --edition 2024 --config skip_children=true --emit stdout` 语法解析和文档 JSON 示例解析均退出 0。
- `rg -n 'pub active_record_id:|pub conflict_record_ids:|pub tier:' crates/me-audio/src/scene.rs` 在本分支基线退出 1。监听器子单 `subtask_c4f6115f` 的工作树中同一接口查询退出 0，并已对齐 `conflict_record_ids` 包含胜出实体的约定。合入依赖前，Player 编译契约缺失。
- `cargo check -p me-player --tests --message-format=short` 进入共享构建队列后取消，进程退出 1，未产出编译或类型检查结果。合入监听器子单后重跑该命令及 `cargo test -q -p me-player audio_capture`。
- 待运行的定向用例在生产 Player App 中检查切镜、待命冲突、组件移除后的原点回退、创建接管、远界静音、重入、偏航、实体销毁和非空间旁路。用例交叉核对回执与 WAV 的同一窗口，并断言连续在播期间语音 ID 保持一致、游标每步递增 800。
- 正式夹具 SP-01～05 真值、平台 Release 指纹和跨宿主对账由 `task_084039e8` 执行。原始产物位于 `tmp/docs-artifacts/spatial-audio/`，定向用例使用 `tmp/docs-artifacts/` 下的自动清理临时目录。
