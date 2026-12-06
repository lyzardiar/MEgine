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
