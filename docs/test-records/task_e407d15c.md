# task_e407d15c 空间音频归档与双端运行时

## 集成范围

- 集成子单 `70c0190`、`e4e1238`、`0bff914`，以主线 `d7ee032` 的渲染纹理归档为基线。`crates/me-scene/src/format/{binary.rs,legacy/}` 冻结真实 `MSCENE57` 和发布的渲染纹理 `MSCENE58` 布局，当时的候选写入 `MSCENE59`。旧单元监听器升为启用，缺省保持缺省。渲染纹理的相机输出和 Canvas 绑定、Mixer 路由、未绑定及孤儿分组和场景启动快照均保留。
- `crates/me-scene/src/{audio_listener.rs,audio_transaction.rs}` 与 `crates/me-audio/src/{listener.rs,scene.rs,voice.rs}` 提供共享监听器仲裁和事务。层级与世界变换刷新后解析胜出层和冲突 ID，随后同步原语音的增益与声像。远界静音期间保留原语音和游标。
- `crates/me-editor/src/{inspector_audio_actions.rs,audio_editor_production_tests.rs}` 接入共享仲裁，覆盖作者态启停、Play 切镜、Pause、800 帧 Step 和 Stop 后作者态恢复。`crates/me-player/src/{args.rs,audio_capture.rs,audio_capture/trace.rs}` 提供固定步动作计划、WAV 和 JSON 回执。

## 复现命令

```powershell
cargo test --config profile.test.package.me-audio.codegen-units=113 -q -p me-scene --lib --message-format=short -- format::audio_tests audio_listener::tests render_texture format::legacy::v56
cargo test --config profile.test.package.me-audio.codegen-units=113 -q -p me-editor --bin me-editor --message-format=short -- audio_editor_production_play_pause_step_stop_restores_archive_and_history
python scripts/check-arch.py
npm run check:asset-meta
python scripts/check-spatial-audio-tone.py
git diff --cached --check
git diff --cached --name-status -- docs
```

```powershell
$out = 'tmp/docs-artifacts/spatial-audio/task_e407d15c'
$project = 'assets/spatial-audio-mvp'
New-Item -ItemType Directory -Force $out | Out-Null
foreach ($id in 1..5) {
    $case = 'SP-{0:d2}' -f $id
    $frames = @(6,4,7,3,3)[$id - 1]
    cargo run -q -p me-player --message-format=short -- --nographics --project $project --scene scenes/SpatialArena.mscene.ron --frames $frames --headless-audio-capture "$out/$case.wav" --audio-capture-actions "$project/replays/$case.json" --audio-capture-report "$out/$case.json"
    if ($LASTEXITCODE -ne 0) { throw "$case capture returned $LASTEXITCODE" }
}
cargo run -q -p me-player --message-format=short -- --nographics --project $project --scene scenes/SpatialArena.mscene.ron --frames 1 --headless-audio-capture "$out/standby.wav" --audio-capture-actions "$out/standby-actions.json" --audio-capture-report "$out/standby.json"
python "$out/validate-player.py" $out
```

`standby-actions.json` 使用相同界面，关闭记录 10 的活动相机标记并将记录 100 移到原点，断言记录 10 在 Tier 1 胜出，冲突列表为 `[10, 20]`。`SP-05b` 在其他监听器关闭后删除东相机的监听器，验证原点回退。稳定窗口按 `frames[512..768)` 复算，规格容差为 `1.5e-3`。场景与 Editor 的定向测试复用子单已验证的 `me-audio` 编译单元配置，避免共享 Debug 缓存中旧版监听器接口的工件混用。

## 检查记录

- `python scripts/check-arch.py` 退出 `0`。检查 26 个 crate，显示 45 项既有文件行数软上限告警。
- `npm run check:asset-meta` 退出 `0`。118 项资产，缺失 0，错误 0。
- `python scripts/check-spatial-audio-tone.py` 退出 `0`。夹具为 48 kHz、9600 帧、750 Hz。SHA-256 为 `30fc455f663582fff391ace0abea93cf4c2f665b2424a9fccc418c33d7c359bd`。
- Player 6 次离屏采样和回执校验均退出 `0`。SP-01～05 的 23 步和额外待命切换 1 步共 24 步通过，0 失败。WAV 与规格的峰值和 RMS 最大绝对误差为 `4.510307e-7`。远界静音期间原语音每步继续推进 800 帧，删除最后监听器后回退原点，创建监听器后同帧接管。
- `tmp/docs-artifacts/spatial-audio/task_e407d15c/validated.json` SHA-256 为 `32e2bc43e2da8af27276e450116a5e8b02366144987ed1f8c185e96d59149060`。该目录的 WAV、JSON、校验脚本与补充动作计划已同步到主工作区的同名路径。
- `me-scene` 的定向测试二进制以所列筛选项运行，退出 `0`，13 通过、0 失败。覆盖 L-SEL-01～10、同帧层级与世界变换、正式旧档读取、现版归档／Prefab、Play 快照及监听器事务。生成夹具的临时测试和 `Serialize` 派生已移出生产解码器。
- `crates/me-scene/src/format/fixtures/audio_listener_v57.bin` SHA-256 为 `996d80d7a48b4bff8e0c57813e03cc1feb642ee71bd8ee3e1775bcabc8386b9d`。已发布 `assets/audio-mixer-snapshots/scenes/MixerVerify.mscene.ron` SHA-256 为 `3072e0e860e2bda3426c24737d5d3e92b6540ff038652c314f652c6e8c9fdc23`。
- `crates/me-scene/src/format/fixtures/audio_render_texture_v58.bin` SHA-256 为 `db948b7943a5385b765d8d3b7e3b27cf5588ea9286e87ca952b8ff491adb5d30`。生成输入为已发布 Mixer 场景和渲染纹理旧档中的 UI Image，叠加相机输出、Canvas 纹理绑定和 Mixer 启动快照，用发布版 MSCENE58 的 79 个实体字段及 6 个场景字段归档。生成器及测试日志位于主工作区 `tmp/docs-artifacts/spatial-audio/task_e407d15c/`。
- Editor `audio_editor_production_play_pause_step_stop_restores_archive_and_history` 退出 `0`，1 通过、0 失败。Play 退出独占预览，Pause 冻结游标，两次 Step 分别推进 800 帧。删除旧监听器并切镜后原语音 ID 保持，Stop 恢复作者态相机、监听器、位置、距离、选择、撤销栈和脏标，当帧活动语音和打开的流文件均为 0。
- 主工作区 `tmp/docs-artifacts/spatial-audio/task_e407d15c/` 中，`scene-tests.log` SHA-256 为 `86e8686aa42b926de1bab6e3da86071144b648e360c270a5a6ec2001de65199a`，`editor-test.log` SHA-256 为 `7de951eb32d103d8ac44d875bf5db355220b9f9385ba399b0c7957e5613aacce`。
- 实现候选 `2e8af8f` 对 `origin/rewrite/v2@090f747` 执行 `git merge-tree --write-tree HEAD origin/rewrite/v2`，退出 `0`。

## 同步虚拟列表后的迁移复验

- 同步已含虚拟列表的主干 `90102ca`，新写入顺延为 `MSCENE61`。`crates/me-scene/src/format/legacy/v60.rs` 冻结该主干的 `MSCENE60`，核对了 82 个实体字段、6 个场景字段的顺序和类型，以及 `snapshot_record_id` 的跳过标记。`format/legacy/{v57.rs,v58.rs}` 保留 `MSCENE57`、渲染纹理和虚拟列表两种 `MSCENE58` 及拖放 `MSCENE59` 的读入分派。旧监听器仍按单元布局读取并迁为启用，缺省实体保持缺省。
- `f16f5b8` 的 13 项定向检查、Player 24 步与 Editor SP-06 生命周期回执已核对主工作区日志 SHA-256。此次复验覆盖迁移、场景事务、RT、拖放、虚拟列表及 Mixer 数据，运行时回执沿用原候选。
- 合入时 `transaction.rs` 达到 1002 行，压缩相邻模块声明后为 1000 行，提交钩子通过。`d6736d0` 首次受管编译因 `transaction/transient.rs` 漏接 `SetAudioListenerState` 返回 `101`（E0004）。`798c316` 补齐临时实体校验，事务用例同时断言拒绝临时行编辑和原监听器状态保留。主工作区 `tmp/docs-artifacts/spatial-audio/task_e407d15c/archive-mscene61-first-compile.log` SHA-256 为 `7da23c23710b85b9c1bc4d2b70b09167b76c24ad4585326cf42f4110dc26f7d7`。
- `798c316` 执行下列受管 Debug 定向检查，退出 `0`，11 通过、0 失败。真实 `MSCENE57`、渲染纹理 `MSCENE58` 固定夹具和发布版 `Some(())` RON 经正式加载入口验证。两种 `MSCENE58`、拖放 `MSCENE59`、虚拟列表 `MSCENE60` 和 `MSCENE61` 往返通过。监听器启用和缺省、RT 绑定、拖放、虚拟列表、Mixer 路由和启动快照均保值，当前 RON、BIN、Prefab 和 Play 快照通过，监听器事务撤销、重做与临时行门禁通过。主工作区 `tmp/docs-artifacts/spatial-audio/task_e407d15c/archive-mscene61.log` SHA-256 为 `a26d099fd6c3a376067337ca3c8b8e8bffb202bac42ccf9398b6c36ecec7512a`。
- `798c316` 的提交钩子架构检查退出 `0`，检查 26 个 crate，45 项软上限告警。资产元数据检查退出 `0`，119 项，缺失 0、错误 0。对归档基线 `90102ca` 和主干 `bc3adce` 执行 `git merge-tree --write-tree <base> HEAD` 和 `git diff --check <base>...HEAD` 均退出 `0`。

```powershell
cargo test --locked --config profile.test.package.me-audio.codegen-units=113 --config profile.test.package.me-script.opt-level=1 -q -p me-scene --lib --message-format=short -- audio_scene_migrates_frozen_archives_and_round_trips_listener_state audio_scene_migrates_mscene60_and_keeps_canvas_and_mixer_data audio_scene_listener_state_transaction_undo_and_redo mscene56_preserves_both_parent_layouts mscene58_preserves_both_parent_layouts virtual_list_upgrade_reads_mscene57_scroll_rect_without_changes render_texture_v57_ron_and_bin_use_public_loaders render_texture_v58_bin_preserves_bindings previous_archives_and_new_bindings_roundtrip virtual_list_ron_and_bin_roundtrip_preserves_missing_ids_and_scroll_settings virtual_list_prefab_peers_remap_per_instance_without_override
```

## 批次待测

`task_084039e8` 使用同一批冻结的 Release Editor／Player 验收 SP-01～06，复核共同采样窗口、Editor 作者工具与 Mixer 回归。`task_61c5d63f` 接续视觉走查。本任务执行范围为共享 Debug 与静态定向检查。
