# task_f647bf3c · 空间音频 Editor 作者工具与离屏探针

## 合流范围

- `crates/me-editor/src/inspector_audio*.rs`、`audio_editor_input.rs`：保留 Clip、Output Group 和独占试听入口。接入距离联动、无效范围净化、空间读数、监听器仲裁和恢复。监听器和距离编辑进入场景撤销栈。
- `crates/me-editor/src/audio_scene_gizmo*.rs`、`audio_scene_overlay.rs` 及控制器接线：Scene 2D／3D 范围、听者轴和半径手柄。复用 Inspector 距离校验，Esc、失焦及进入 Play 取消，松手提交一笔。监听器位置始终取自场景。
- `crates/me-editor/src/headless_spatial_audio.rs`、`headless_spatial_audio/` 和 `main.rs`：SAAU-01～12 探针、SP-06 回执与整窗离屏抓帧。抓帧按合成器的 Scene／Preview／Game 槽位顺序选择目标。
- `crates/me-scene/src/spatial_audio_replay.rs`、`crates/me-player/src/audio_capture/trace.rs` 共享固定步输入和回执结构。场景事务支持激活相机并撤销。

## 合流定向检查

| 命令或操作 | 结果 |
| --- | --- |
| `python scripts/check-arch.py` | 退出 0。26 个 crate，45 条基线软上限告警，新增 0。 |
| `npm.cmd run check:asset-meta` | 退出 0。119 项资产，缺失、未跟踪和错误均为 0。 |
| `python scripts/check-spatial-audio-tone.py` | 退出 0。48 kHz、9600 帧、750 Hz。 |
| `cargo test --locked -q -p me-editor spatial -- --test-threads=1` | 共享缓存重试退出 0，1 通过、0 失败。此前 `cargo test --locked -q -p me-editor audio_ -- --test-threads=1` 退出 1，me-scene 选中旧 me-audio 接口，出现 E0432／E0433／E0560／E0609。未变更运行时接口，受管重试后复现消失。 |
| 使用该次编译产生的 me-editor 测试程序，执行 `audio_editor_production_play_pause_step_stop_restores_archive_and_history audio_editor_production_spatial_inspector_transactions_and_narrow_layout audio_editor_production_listener_creation_undo_and_winner_are_consistent audio_scene_gizmo_ --test-threads=1` | 退出 0，6 通过、0 失败。覆盖 200 px、距离及监听器事务、Esc／失焦／Play 零事务、松手单步撤销／重做、Scene 漫游与 Game 隔离，以及 SP-06 的 Play／Pause／Step／Stop 还原。日志 `tmp/docs-artifacts/spatial-audio/task_f647bf3c/editor-targeted.log`，SHA-256 `9a1349b9699e25f7f84a36cc87c875ceff065b8317bfe6fde0adb6d8b39f20c0`。 |
| 对 `origin/rewrite/v2@75906d7` 执行差异检查、合入预检和 Mixer 文件基线比较 | 均退出 0。路由选择、失效回退、打开 Mixer 和焦点分发仍走已合入模块。 |
| 同一测试程序执行 `headless_audio_mixer::ui::amx_production_controls --exact --test-threads=1` | 退出 0，1 通过。AMX-11 回执 `tmp/docs-artifacts/spatial-audio/task_f647bf3c/amx-11-debug.json`，SHA-256 `c505ea6b40624ff4aa1d0ac8e49ba227580c896bf5f843b32ba6351c8b2c95f2`。 |
| 同一测试程序执行 `audio_editor_production_import_reject_apply_and_exclusive_preview audio_editor_number_focus_and_non_destructive_mixer --test-threads=1` | 退出 101，1 通过、1 失败。独占试听通过。旧用例在 `audio_editor_tests.rs:252` 查找 `Slider_AudioBus_Music` 时 panic。基线与候选的 Inspector Mixer 折叠区均显示 `AudioMixerSummary` 与 `OpenMixerPanelBtn`。日志 `tmp/docs-artifacts/spatial-audio/task_f647bf3c/editor-mixer-targeted.log`，SHA-256 `d7710b6d87df5fdf65104c46f6c4df19e48d7d9e85915cba594a6bfc7ed69f2b`。 |

## Debug 离屏探针

- `cargo run --locked -q -p me-editor --bin me-editor -- --nographics --verify-spatial-audio "$out/editor-debug.json" --spatial-player-reports $playerReports` 首轮退出 1，9 通过、3 失败。SAAU-07 的拖拽目标按实际世界坐标投影构造，避免放大 UI 定位取整；SAAU-09 的监听者标识及仲裁仍精确比较，位置和右耳轴逐分量容差 `1e-5`；SAAU-11 在临时工程通过正式导入入口准备 Cook 音频，再执行试听。首轮 JSON 的 SHA-256 为 `b5809bd85638173a8d4cd1781f121f0827a087330911be9baec4a1227b3f6a59`。
- Game 槽位定向抓帧，`me-editor --nographics --capture-spatial-audio "$out/game-slot-debug.png" --spatial-view game` 退出 0，1440×900 PNG，SHA-256 `f9cd4389eed5d9e7296a3f2e8b3f73c6e21196d29ad3f7f6b5ecab3fa41dbdc1`。此图来自首轮 Debug 构建。
- 同命令改写回执文件名为 `editor-debug-recheck.json` 后，复验退出 0，SAAU-01～12 共 12 通过、0 失败。与上游 Player 的 SP-01～05 共 23 步对账，双声道峰值和 RMS 最大绝对差为 `5.56e-17`。SP-06 试听双声道峰值均为 `0.5`，撤销深度保持 2、场景保持干净。Pause 推进 0 帧，Step 推进 800 帧并切到监听器 20，Stop 后活动语音和流文件均为 0，场景、选择及撤销／重做恢复。旧 RON v2～19、MSCENE57 和当前 RON／BIN 往返通过。
- 复验 JSON SHA-256 为 `70ece644c98c352a05af7fb8c370f940b0b84a108b3d5e78733882d8913f1f7c`，Debug Editor SHA-256 为 `d62a886444335e3535f6b410b64a458ce65405cf102dd2cac5ee49677a9697bd`。
- 同一 Debug Editor 运行下节抓帧命令，将输出名改为 `$view-debug.png`。五种视图均退出 0。宽栏、Scene 和 Game 为 1440×900，窄栏和冲突为 880×640；Game PNG SHA-256 为 `31635af80fad02c6a71adc68af4c4551ab7eaa61af59bd3e5c50e03152be7519`。

## 候选验收

由 `task_084039e8` 冻结共同 Release Editor／Player 后运行同候选 SAAU-01～12、L-SEL-01～10、SP-01～06 和 AMX-04／05／11；`task_61c5d63f` 使用同一 Editor 候选走查。固定步对账使用 60 Hz 与 `frames[512..768)`，阈值 `1.5e-3`。

```powershell
$out = 'tmp/docs-artifacts/spatial-audio/task_f647bf3c'
& $editor --nographics --verify-spatial-audio "$out/editor.json" --spatial-player-reports $playerReports
foreach ($view in @('wide', 'narrow', 'conflict', 'scene', 'game')) {
    & $editor --nographics --capture-spatial-audio "$out/$view.png" --spatial-view $view
}
```

`$editor` 使用同批冻结的 Editor 路径，`$playerReports` 指向该批 Player 的 SP-01～05 JSON 目录。回执与原始抓帧只写入本地临时产物目录。

Debug 定向复验引用 `task_e407d15c` 的 Player JSON。在主工作区的同名 `tmp/docs-artifacts/spatial-audio/` 子目录保存回执供下游读取。
