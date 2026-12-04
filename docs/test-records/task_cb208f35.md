# task_cb208f35 音频混音 Editor 作者操作与离屏入口

## 变更路径

- `crates/me-editor/src/audio_mixer_{actions,input,panel}.rs` 管理分组、快照、推子事务、独立撤销、原子保存和写锁，并接入停靠面板与项目设置。
- `crates/me-editor/src/{inspector_audio,inspector_audio_routing,audio_importer_ui,scene_document}.rs` 接入音源分组拾取、原 ID 保留与重绑、串联增益、场景事务和保存时的名称提示刷新。
- `crates/me-editor/src/{main,state,theme_ext,tool_state,menus,context_menus,modal_windows,dock_host,control_actions,controls,controls_ctx,keyboard,workspace,scene_ops,editor_audio_host}.rs` 及 `crates/me-editor/src/controls/{wheel,window}.rs` 接入窗口、菜单、输入与共享音频会话。
- `crates/me-editor/src/headless_audio_mixer.rs` 在夹具的临时副本中执行 AMX-01～11，使用生产 Editor App 和混音服务，逐例记录通过或失败。

## 本次快速检查

| 命令 | 实际结果 | 退出码 |
| --- | --- | --- |
| 逐文件 `rustfmt --edition 2024 --emit stdout --config skip_children=true <file>`（丢弃格式化输出） | 25 个修改的 Rust 文件可解析 | 0 |
| `git diff --cached --check` | 暂存差异检查通过 | 0 |
| 提交钩子 `python scripts/check-arch.py` | 初次发现 `controls.rs` 超 1000 行。将推子输入移到混音输入模块后重检通过 | 0 |
| `git grep -n 'pub fn transition_to_snapshot' 2791561 -- crates/me-audio/src` 和 `git grep -n 'pub output_group:' 2791561 -- crates/me-audio/src crates/me-scene/src` | 当前任务基线缺少需要的运行时方法和场景字段。接口来自上游候选 `4562b3939598d9511cf8752dc16fc68b35a4c6cc` | 两项均 1 |
| `cargo check -p me-editor --message-format=short` | 受管检查在 `windows-link v0.2.1` 写入共享 `target/debug/build/windows-link/.../out/*.d` 时失败，Windows 返回路径不存在（os error 3）。尚未检查到 `me-editor` | 1 |

实现提交为 `b8e2bcd`，已推送至 `origin/agentcrew/task_cb208f35`。静态证据不包含采样或功能通过结论。

## 待批次验证与已知限制

- 使用同一冻结候选运行 `target/release/me-editor.exe --project assets/audio-mixer-snapshots --nographics --verify-audio-mixer tmp/docs-artifacts/task_cb208f35/release-editor`。QA 对账 Editor 与 Player 的 9600 帧立体声采样，并执行 Cook 写锁和视觉走查。冻结 Release 批次尚未执行。
- 冻结候选需复核实时过渡指示、完整键盘滚动和实际停靠视觉。下方 Debug 结果包含 200 px 的按钮几何、中心命中及 Tab / ArrowDown / Space 探针。

## 返工交接 `task_5513687f`

- 保留 `b8e2bcd`。在已合流的共享运行时 `crates/me-audio/src/voice.rs` 提供 `play_group_preview`，用同一个 Edit 试听槽替换当前发声。分组试听经过生产混音图，Project 资产仍使用既有 Master 直通入口。
- `crates/me-editor/src/{audio_mixer_input,editor_audio_host,scene_ops}.rs` 接通 Mixer 当前所选组和 Inspector 音源绑定。旧音源沿用原总线，孤儿绑定由共享解析器回退 Master。将 Play 音频初始化集中至现有 Audio Host，保持原执行顺序。
- `crates/me-editor/src/headless_audio_mixer_audition.rs` 由既有 `headless_audio_mixer.rs` 的 AMX-05 调用，校验快照过渡实际 PCM、所选组增益、Solo 静音、双向抢占、Play 清槽、Pause/Step 和零历史／零脏标。
- 代码候选 `2562f3dbeb361fba377fff9797d35255180e6013` 已推送至 `origin/agentcrew/task_cb208f35`。首轮受管 `cargo check -p me-editor --message-format=short` 退出码为 1，报出键盘事件所有权、离屏 ECS 查询可变借用三项错误，均已在该候选修正。
- 首轮受管 `cargo run -q -p me-editor -- --project assets/audio-mixer-snapshots --nographics --verify-audio-mixer tmp/docs-artifacts/task_cb208f35/editor` 退出码为 1，8 项通过，AMX-04/05/08 失败。报告 SHA-256 为 `13dbfa045e84920f30c83c0d74da6b6f3af645acc725045f65f20bed499508e8`。复跑将孤儿路由稳态与换声尾音分开，先导入 Inspector 使用的夹具，并测量流式播放对已有 PCM 缓存的增量。
- 探针修正后的代码候选为 `8d0acfeea3b847b56fcf8d5dfd38133e980c8a0c`。受管单包快检复跑及普通 Debug 离屏复跑都复用了缺少 `play_group_preview` 的共享依赖产物，退出码均为 101。日志分别在 `tmp/docs-artifacts/task_cb208f35/editor/check.log` 和 `tmp/docs-artifacts/task_cb208f35/editor-recheck/run.log`。后续在同一受管作业内刷新本工作树 `voice.rs` 的时间戳后执行快检和离屏命令。

### 候选 `8d0acfeea3b847b56fcf8d5dfd38133e980c8a0c` 的实测结果

| 命令 | 退出码 | 实际结果与本地证据 |
| --- | --- | --- |
| `crew-build -- pwsh -NoProfile -File tmp/docs-artifacts/task_cb208f35/verify-managed.ps1` 内运行 `cargo check -p me-editor --message-format=short` | 0 | 重建共享 `me-audio` 依赖后检查通过，日志及退出码在 `tmp/docs-artifacts/task_cb208f35/editor-managed/check.{log,exit}` |
| 同一受管作业内运行 `cargo run -q -p me-editor -- --project assets/audio-mixer-snapshots --nographics --verify-audio-mixer tmp/docs-artifacts/task_cb208f35/editor-managed` | 0 | AMX-01～11 共 11 项通过，日志及退出码在同目录 `run.{log,exit}` |
| `git diff --cached --check`、提交钩子的 `python scripts/check-arch.py` 和 `python scripts/check-frost-asset-meta.py` | 0 | 暂存差异、架构门禁和资产配对均通过 |

- AMX-05 的 Inspector Weapons 左声道从 0.25 过渡到 0.4999479，稳态为 0.50。Mixer 的 Master 与 Music RMS 分别为 0.17638086 和 0.04409521，逐样本的 0.25 倍增益误差为 0。两入口的 Solo 静音采样均为 0，且可双向抢占唯一试听槽。Play 清槽，首步 PCM 最大误差约为 `2.98e-8`。Pause 冻结语音和分组增益，Step 推进 800 帧，Music 增益从 0.80 变为约 0.7083334。两套撤销栈均增加 0 笔，两项脏标均为 false。
- AMX-08 流式 RMS 比为 0.31250593，PCM 缓存增量与欠载均为 0，在播换轨无新增播放计数。AMX-09 输出 9600 帧，Stop 后立即独占打开流文件。AMX-11 在 200 px 宽度验证 Mixer 47 个按钮及 Inspector 10 个按钮的中心命中和键盘操作。
- 同目录 `audio-mixer-editor.json` 的 SHA-256 为 `a21852c6420308deeef17ff2518bad25813da198ebe65ccfb38227f42b14e9e0`，`editor-audio.wav` 为 `9f59948d4f300c8b2b64509bdeb682641a30866805de5849e8baecb0a1a7b734`。交 `task_5513687f` 沿用。复现时如命中旧共享依赖，在受管脚本执行 Cargo 前更新本工作树 `crates/me-audio/src/voice.rs` 的 `LastWriteTimeUtc`，可保留共享缓存并重新检查该依赖。
