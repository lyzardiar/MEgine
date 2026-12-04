# subtask_5c7ad7ae Editor 混音作者入口与无头回放

## 合流范围

- 在 MSCENE56 已签收基线 `c17e48b` 上合入 `b8e2bcd` 的作者入口与 `2562f3d` 的分组试听返工。开工查询 `origin/agentcrew/task_cb208f35` 指向 `2562f3dbeb361fba377fff9797d35255180e6013`。
- `crates/me-editor/src/audio_mixer_{actions,input,panel}.rs` 接入分组与快照编辑、Mixer 资产历史、停靠布局和坏档写锁。菜单、项目设置、Inspector 与停靠标签共用作者界面。
- `crates/me-editor/src/inspector_audio_routing.rs` 保留稳定组 ID 和旧总线分支，处理孤儿提示、重绑、串联增益和可独立撤销的场景事务。`crates/me-editor/src/editor_audio_host.rs`、`crates/me-audio/src/voice.rs` 接通共享 Edit 试听槽与分组生产混音路径。
- `crates/me-editor/src/headless_audio_mixer.rs` 通过临时夹具副本执行 AMX-01～11。试听与流式 PCM 断言分别位于 `headless_audio_mixer_audition.rs`、`headless_audio_mixer_stream.rs`，保留 Editor App、音频宿主和回放入口供生产采样接续。

## 定向校验

| 命令 | 结果 | 退出码 |
| --- | --- | --- |
| 逐文件 `rustfmt --edition 2024 --emit stdout --config skip_children=true <file>` | 28 个 Rust 文件解析通过 | 0 |
| `python scripts/check-arch.py` | 25 个 crate，44 条软上限提示 | 0 |
| `cargo check -p me-editor --locked --message-format=short` | 通过，有 `polygon_vertices.rs` 未读取字段和 `inspector_skin2d/actions.rs` 未使用函数两条警告 | 0 |

## Editor Debug 无头回放

```powershell
cargo run -q -p me-editor --locked -- --project assets/audio-mixer-snapshots --nographics --verify-audio-mixer tmp/docs-artifacts/subtask_5c7ad7ae/editor-initial
cargo run -q -p me-editor --locked -- --project assets/audio-mixer-snapshots --nographics --verify-audio-mixer tmp/docs-artifacts/subtask_5c7ad7ae/editor
```

首轮退出 1，AMX-01、02、03、06、07、09、10、11 通过。AMX-04 的第二段包含上一段 voice 的退场淡化，修正为在两段独立真值采样间停止 voice。AMX-05 的临时音频夹具经正式 AudioHost 导入后，由生产命令启动试听。AMX-08 的流式缓存断言排除 Play 为未发声源预载的短音效，同一 OGG 的参考回放也独立清除退场流。

首轮 `tmp/docs-artifacts/subtask_5c7ad7ae/editor-initial/audio-mixer-editor.json` 的 SHA-256 为 `7E88B71E7998C241AEB0AEA0AAB042B929F77026F9B74316C6FBD76AAC90961D`。

修正后的首次构建退出 101，编译器读取的共享 Debug `me-audio` 依赖缺少当前工作树已有的 `play_group_preview`，未进入回放。刷新本任务 `voice.rs` 和 `main.rs` 的文件时间戳后，沿用共享增量缓存重新提交检查和回放。

## 批次范围

- AMX-09 的 Editor 与打包 Player 双端 9600 帧采样对拍、AMX-10 的 CLI Cook 退出码以及冻结 Release 的面板视觉走查由后续批次汇总。
