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
- 当前面板显示过渡目标、实时增益和暂停状态。逐样本过渡进度、完整键盘滚动及最窄布局需在集成候选核验。

## 返工交接 `task_5513687f`

- 保留 `b8e2bcd`。在已合流的共享运行时 `crates/me-audio/src/voice.rs` 提供 `play_group_preview`，用同一个 Edit 试听槽替换当前发声。分组试听经过生产混音图，Project 资产仍使用既有 Master 直通入口。
- `crates/me-editor/src/{audio_mixer_input,editor_audio_host,scene_ops}.rs` 接通 Mixer 当前所选组和 Inspector 音源绑定。旧音源沿用原总线，孤儿绑定由共享解析器回退 Master。将 Play 音频初始化集中至现有 Audio Host，保持原执行顺序。
- `crates/me-editor/src/headless_audio_mixer_audition.rs` 由既有 `headless_audio_mixer.rs` 的 AMX-05 调用，校验快照过渡实际 PCM、所选组增益、Solo 静音、双向抢占、Play 清槽、Pause/Step 和零历史／零脏标。
- 代码候选 `2562f3dbeb361fba377fff9797d35255180e6013` 已推送至 `origin/agentcrew/task_cb208f35`。首轮受管 `cargo check -p me-editor --message-format=short` 退出码为 1，报出键盘事件所有权、离屏 ECS 查询可变借用三项错误，均已在该候选修正。
- 首轮受管 `cargo run -q -p me-editor -- --project assets/audio-mixer-snapshots --nographics --verify-audio-mixer tmp/docs-artifacts/task_cb208f35/editor` 退出码为 1，8 项通过，AMX-04/05/08 失败。报告 SHA-256 为 `13dbfa045e84920f30c83c0d74da6b6f3af645acc725045f65f20bed499508e8`。复跑将孤儿路由稳态与换声尾音分开，先导入 Inspector 使用的夹具，并测量流式播放对已有 PCM 缓存的增量。
