# task_cf27ee45 · Canvas 文本链接 LK-05 与固定字体

## 实现范围

- `assets/canvas-text-inline-sprites/assets/scenes/LinkMatrix.mscene.ron` 的 `Txt_Clipped` 上移 7 逻辑像素，裁剪窗仍为 `[720,40,220,60]`。LK-05 两个链接行框分别为 `[720,78,80,30]` 和 `[720,108,80,30]`。
- `assets/canvas-text-inline-sprites/truth.json` 增加 LK-05 常态取证，记录行框、可见字形色、裁剪线底色与校正后的点击点。夹具 README 和 `docs/designs/canvas-text-links.md` §4 同步。
- `crates/me-editor/src/headless_frame_debugger/camera_stack_probe.rs` 共用 Game 指针路由，`camera_stack_probe/text_links.rs` 通过 Editor 正常字体发布路径装载隔离工程的固定字体。双档验证 LK-01 跨行状态色和 LK-05 点击及裁剪，并保存字体指纹、真实 Game RGBA、链接事件和几何。缺少固定字体或断言失败时入口返回非零。

## 复跑

从仓库根目录运行，Python 使用 Pillow 和 fontTools。每次采集使用新的项目与输出目录。

```powershell
$project = 'tmp/docs-artifacts/canvas-text-inline-sprites/task_cf27ee45/LK-game'
$proof = 'tmp/docs-artifacts/canvas-text-links/task_cf27ee45/editor-debug-recheck'
python -B scripts/verify-canvas-inline-sprites.py prepare $project --profile LK
$env:ME_CANVAS_LINK_PROBE_PROJECT = (Resolve-Path $project).Path
$env:ME_CANVAS_LINK_PROBE_OUTPUT = Join-Path $PWD $proof
cargo test --locked --offline -q -p me-editor --bin me-editor --message-format=short --config profile.test.package.me-script.debug=0 --config profile.test.package.me-editor.debug=0 -- headless_frame_debugger::camera_stack_probe::text_links::text_link_fixed_font_offscreen --ignored --exact --nocapture
```

固定候选可运行 `& $editor --nographics --verify-canvas-link-game $project 'tmp/docs-artifacts/canvas-text-links/task_cf27ee45/editor-candidate'`。

## 检查与待测

- `python -B scripts/verify-canvas-inline-sprites.py check-inputs` 退出 0，16 个用例、55 个检查点、11 个侧车。真值 SHA-256 为 `b891d1847aa97d8294ad7a20b5a5393e579e222134d7b8557212eeff7456a04c`。
- 对上游隔离对照 `tmp/docs-artifacts/testing-batches/canvas-text-inline-sprites/task_e2e29152/lk-clip-n7mvoy6i/shift-pixels-{1280,960}.png` 重新取样，两档可见点 `(750,96)` 均为 `[61,185,255,255]`，逻辑 `y=100、101、128` 各点均为 `[24,28,36,255]`。
- 首轮定向用例因 Game 目标尺寸不符退出 101。两条回放入口共用 `render_scale=1.0` 的 Game 启动后，同一用例复跑退出 0，1 个用例通过，20 个检查点、0 失败。Vulkan／AMD Radeon RX 6800 XT 上，1280×720 和 960×540 分别得到 504 和 260 个可见链接色像素。两档所有 LK-05 帧的裁剪线下均为背景色，点击门禁为 true／false／false，链接事件为 `clip_half` 一次、零、零。
- 两档 LK-01 的上下两行分别同为常态 `[61,185,255,255]`、悬停 `[141,220,255,255]`、按压 `[41,128,209,255]`，最大误差 0 LSB。定向用例同时验证只含拉丁字体的隔离副本明确拒绝缺失的 CJK 项目字体。
- 主工作区证据目录为 `tmp/docs-artifacts/canvas-text-links/task_cf27ee45/`。夹具准备命令退出 0，日志为 `fixture.log`。首轮日志为 `editor-debug.log`，复跑日志为 `editor-debug-recheck.log`。复跑报告 `editor-debug-recheck/editor-link-game.json` 的 SHA-256 为 `edade5e60cd7812893e5007b810248283a1c65941669c7983ee03bcbefe9050d`。在证据目录执行 `python -B audit-report.py editor-debug-recheck` 退出 0，独立复核 20 个 PNG 取样、各档四次线下像素扫描及点击门禁，见 `audit-report.log`。
- 暂存差异检查及 `npm run check:asset-meta` 均退出 0。活跃场景及真值的既有侧车保留。
- 正式同源 Release 双端与完整 LK、IS 批次留给 QA，重点复验证明链接状态色与裁剪像素的一致性。
