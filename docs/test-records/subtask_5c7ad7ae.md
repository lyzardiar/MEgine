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
| `cargo check -p me-editor --locked --message-format=short` | 合流后及探针修正提交 `3994fd3` 均通过，有 `polygon_vertices.rs` 未读取字段和 `inspector_skin2d/actions.rs` 未使用函数两条警告 | 0 |

## Editor Debug 无头回放

```powershell
cargo run -q -p me-editor --locked -- --project assets/audio-mixer-snapshots --nographics --verify-audio-mixer tmp/docs-artifacts/subtask_5c7ad7ae/editor-initial
cargo run -q -p me-editor --locked -- --project assets/audio-mixer-snapshots --nographics --verify-audio-mixer tmp/docs-artifacts/subtask_5c7ad7ae/editor
```

首轮退出 1，AMX-01、02、03、06、07、09、10、11 通过。AMX-04 的第二段包含上一段 voice 的退场淡化，修正为在两段独立真值采样间停止 voice。AMX-05 的临时音频夹具经正式 AudioHost 导入后，由生产命令启动试听。AMX-08 的流式缓存断言排除 Play 为未发声源预载的短音效，同一 OGG 的参考回放也独立清除退场流。

首轮 `tmp/docs-artifacts/subtask_5c7ad7ae/editor-initial/audio-mixer-editor.json` 的 SHA-256 为 `7E88B71E7998C241AEB0AEA0AAB042B929F77026F9B74316C6FBD76AAC90961D`。

修正后的首次构建退出 101，编译器读取的共享 Debug `me-audio` 依赖缺少当前工作树已有的 `play_group_preview`，未进入回放。刷新本任务 `voice.rs` 和 `main.rs` 的文件时间戳后，沿用共享增量缓存重新提交检查和回放。

该次 `cargo check` 退出 0。随后的 Debug 构建在共享 `target` 缺少 `tree-sitter`、`glow` 等依赖 `.rmeta` 时退出 101，也未进入回放。

重试第二条命令，代码候选 `3994fd3` 的完整回放退出 **0**，11 项通过。

| 用例 | 判定 | 实测 |
| --- | --- | --- |
| AMX-01 | 通过 | 保存并重开分组图，8 层深度，环路被拒绝 |
| AMX-02 | 通过 | 推子取消新增 0 条撤销，释放新增 1 条，PCM 最大误差 `2.98e-8` |
| AMX-03 | 通过 | Mute／Solo 信号门 PCM 最大误差 `2.98e-8` |
| AMX-04 | 通过 | 旧总线与孤儿重绑双栈 PCM 误差均为 0，孤儿告警 1 次，重绑可撤销且保存重开有效 |
| AMX-05 | 通过 | Inspector 与 Mixer 双向抢占同一试听槽，Mixer 和场景均零新增历史、零脏标记。Play 清空试听，Pause 游标冻结在 800，Step 精确 +800 帧，Music 增益从 `0.8` 到 `0.70833337` |
| AMX-06 | 通过 | 快照过渡在第 0、1200、2400、3600、4800 帧符合双声道真值，最大误差 `2.98e-8` |
| AMX-07 | 通过 | 过渡打断的相邻样本最大跳变 `9.1225e-5` |
| AMX-08 | 通过 | 流式 RMS `0.20148188` → `0.06296428`，比值 `0.31250593`。240 帧（5 ms）换轨最大误差 `2.98e-8`，缓存 0 B、欠载 0、播放计数增量 0、游标 +800 |
| AMX-09 | 通过 | Editor Play／Stop 回放 9600 帧，采样与再次播放最大误差均为 `2.98e-8`，Stop 后 WAV 可独占打开 |
| AMX-10 | 通过 | 损坏文件、超前版本和环路均触发 Editor 写锁 |
| AMX-11 | 通过 | 200 px 窗口实测 Tab、↓、Space、→ 命中，覆盖 47 个 Mixer 和 10 个 Inspector 控件 |

| 本地验证产物 | SHA-256 |
| --- | --- |
| `tmp/docs-artifacts/subtask_5c7ad7ae/editor/audio-mixer-editor.json` | `42DE171D1E00701ED522750F3C9EB0BC1F1FFB5D7EB74FDD92B6CF86858F8697` |
| `tmp/docs-artifacts/subtask_5c7ad7ae/editor/editor-audio.wav` | `9F59948D4F300C8B2B64509BDEB682641A30866805DE5849E8BAECB0A1A7B734` |

## 批次范围

- AMX-09 的 Editor 与打包 Player 双端 9600 帧采样对拍、AMX-10 的 CLI Cook 退出码以及冻结 Release 的面板视觉走查由后续批次汇总。
