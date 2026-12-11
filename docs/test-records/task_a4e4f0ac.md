# task_a4e4f0ac · 2D CPU 粒子限速键盘焦点和警告条

## 变更范围

- `crates/me-editor/src/inspector_particle_2d.rs`、`inspector_particle_2d_fields.rs` 在键盘遍历前刷新失效的焦点顺序，并在失焦校验改变布局时更新滚动目标。
- `crates/me-editor/src/particle_preview_ui.rs`、`particle_preview_ui/layout.rs` 限制预览条在 Scene 可用高度内。2D 警告在紧凑模式增密，溢出时置于可滚动详情之前。
- `crates/me-editor/src/headless_particles_2d.rs`、`headless_particles_2d/narrow.rs`、`headless_particles_2d/narrow/limit_velocity.rs` 在 1600×900、1024×720、880×640 窗口分别验证 360／200 px Inspector。焦点、无效输入、字段编辑、预览重置、Undo／Redo、场景归档、Prefab Apply 和 Prefab Revert 独立输出。`particle_preview.rs` 提供回放使用的会话代际。

## 复现

```powershell
cargo check --locked -p me-editor --message-format=short
cargo test --locked -q -p me-editor --bin me-editor limit_velocity_author_replay -- --nocapture
me-editor --nographics --verify-particles-2d-narrow tmp/docs-artifacts/task_a4e4f0ac/narrow --plv
```

测试入口执行离屏回放，产物写入 `tmp/docs-artifacts/task_a4e4f0ac/limit-velocity-<时间戳>/`。CLI 需在仓库根目录使用对应候选的 Editor 运行。`summary.json` 记录尺寸、控件矩形、实际焦点、作者值、事务深度、预览代际以及 200 px Scene 的 F2 警告和 F3 恢复。

## 验证范围与待测项

- 本轮检查 Editor 作者入口和 Scene 预览 UI。跨端运动、旧 RON／BIN、Variant／Cook 沿用上轮批次覆盖范围，由集成候选复验。
- 警告条高度约束复用于停靠预览。批次回归再覆盖其他粒子诊断、极矮 Scene 和详情滚动。
- 失败参考来自 `agentcrew/task_f08146db` 的 `docs/test-records/task_f08146db.md`。三种窗口均在 Enable 后首次 Tab 失败。880×640 的 200 px Scene 中，F2 警告条底部越界 5 px，F3 恢复通过。

## 最终结果

`cargo check` 退出 `0`，日志为 `check.log`，退出码原件为 `check.exit`。`git diff --cached --check` 退出 `0`。定向 `cargo test` 退出 `0`，单测 `1` 通过，包含 `63` 项回放断言组通过、`0` 组失败。运行环境为 AMD Radeon RX 6800 XT、Vulkan、DPI 1.0。

| 回放 | 通过 | 实测结果 |
| --- | ---: | --- |
| PLV-U01 焦点 | 6/6 | 在 1600×900、1024×720、880×640 的 360／200 px Inspector，Space 启用后的首次 Tab 到达 Speed Limit，再到 Dampen 与 Appearance，反向返回折叠标题。 |
| PLV-U02 禁用与恢复 | 6/6 | 禁用跳过字段，重新启用恢复 `4/.25`。组件关闭时预览停在 F0。 |
| PLV-U03 非法输入 | 6/6 | Enter 留住输入，失焦恢复原值并显示完整错误。取消草稿未产生额外事务。 |
| PLV-U04 字段编辑 | 6/6 | 验证边界值、同值零事务、Tab 提交及 Local／World 单位。 |
| PLV-U05 定位失效 | 6/6 | 提交字段值使旧 F120 定位失效，回到 Ready F0。 |
| PLV-U06 Undo／Redo | 6/6 | 四次撤销和四次重做逐步校验三值、事务深度、脏标和 Ready F0。 |
| PLV-U07 菜单保存／重开 | 6/6 | File → Save Scene 后，重新打开的场景保留 `false/4/.25`。 |
| PLV-U07 Prefab Apply／重开 | 6/6 | 只写入限速三值，保留实例的 Noise 覆盖，重开后读到已保存的值。 |
| PLV-U07 Prefab Revert／Undo | 6/6 | 一次事务还原源值，Undo 恢复覆盖。Noise 和源文件内容一致。 |
| PLV-U08 Play／Pause／Stop | 6/6 | 工具栏 Play／Pause 锁定字段并挂起独立预览，Stop 恢复原暂停 F1。 |
| T5 F2 警告／F3 恢复 | 3/3 | 三种窗口的 200 px Scene 均读到完整琥珀色警告，F3 清除且保留累计跳过数 `2`。880×640 警告条从 `y=220` 到 `y=451`，底边与父面板齐平。 |

产物位于主工作区 `tmp/docs-artifacts/task_a4e4f0ac/`。最终报告 `limit-velocity-1797021648943/summary.json` 的 SHA-256 为 `b62e16e26d7c1be1b848a0d9b4e36a47a5c1bfd8d6ffe6bf08ab27c09b000ba9`，同目录有 6 张离屏帧。日志和退出码为 `targeted-replay.log`、`targeted-replay.exit`。

## 首轮回放

定向测试退出 `101`，报告 57 通过、6 失败。三种窗口的 360／200 px Inspector 均通过正反向 Tab、字段编辑、Undo／Redo、File 菜单保存重开、Prefab Apply／重开和 Revert／Undo。三种窗口的 200 px Scene 均通过 F2 完整警告和 F3 清除。6 项失败均来自回放点击 `StopButton`。已改用工具栏进入 Play 后显示为 Stop 的 `PlayButton`。

证据保存在主工作区 `tmp/docs-artifacts/task_a4e4f0ac/limit-velocity-1797019477488/summary.json`。SHA-256 为 `324be362c52c246c3cf02e9a91d0d11860eb9ce78db8b8f30cd59f6af6891b7d`。同目录包含 6 张离屏帧，命令日志和退出码位于任务产物目录的 `targeted-replay-first-run.log`、`targeted-replay-first-run.exit`。
