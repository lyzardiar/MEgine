# task_cf904c51 · 修正 Editor 表面效应器抓帧分派

## 实现

`crates/me-editor/src/headless_surface_effector_2d.rs` 先识别 `--capture-surface-effector-2d`，再调用固定步报告解析器。两个入口共用 `--surface-effector-project`。`crates/me-editor/src/headless_surface_effector_2d_capture.rs` 在无头抓帧会话内将渲染缩放设为 `1.0`，使 Game 原帧满足脚本要求的 `640×360`，并分别报告尺寸和相机错误。SFE-10 夹具和 Editor／Player 固定步报告接口沿用现有实现。

## 命令与证据

从任务工作树根目录运行。抓帧参数顺序与 `scripts/verify-surface-effector-2d-overlay.py` 一致。

```powershell
$out = 'tmp/docs-artifacts/task_cf904c51'
New-Item -ItemType Directory -Force $out | Out-Null
$authored = (Resolve-Path assets/physics-2d-surface-effector).Path
$capture = Join-Path (Resolve-Path $out).Path 'capture'
cargo check -p me-editor --bin me-editor --message-format=short
cargo run --locked -q -p me-editor --bin me-editor --message-format=short -- --nographics --capture-surface-effector-2d $capture --surface-effector-project $authored
cargo run --locked -q -p me-editor --bin me-editor --message-format=short -- --nographics --verify-surface-effector-2d "$out/fixed-step.json" --surface-effector-project $authored
& (Join-Path $env:CARGO_TARGET_DIR 'debug/me-editor.exe') --nographics --verify-surface-effector-2d "$out/fixed-step.json" --surface-effector-project $authored
```

- 修复前使用共享 `target/release/me-editor.exe` 和相同抓帧参数，输出目录为 `$out/baseline-capture`。退出 `1`，错误为 `unexpected surface effector argument "--capture-surface-effector-2d"`。日志为 `$out/baseline-capture.log`。
- Editor 单包 `cargo check` 退出 `0`。日志为 `$out/editor-check.log`，警告均位于本任务未修改的文件。
- 仅调整分派时，抓帧到达渲染流程并写入 `$out/capture-dispatch-only/scene-overlay-on.png`，随后在 Game 采样检查处退出 `1`。日志为 `$out/editor-capture-dispatch-only.log`。Game 目标尺寸由 Editor 渲染缩放计算，已在抓帧会话中设为 `1.0`。
- 最终 Editor 定向抓帧退出 `0`。日志为 `$out/editor-capture.log`。`$out/capture/` 包含 `editor.json` 和 15 张原帧，包括 `scene-overlay-{on,off}.png`、`game-overlay-{on,off}.png` 及 11 张方向状态帧。`editor.json` 的 SHA-256 为 `e5c25f4f1255cb2cd1fd64db3238e0af8ef08904ff922d2c08c507b592f30789`。
- 复用正式脚本的 RGBA 与 Game 比较函数检查现有原帧，退出 `0`。Scene 记号区域有 28 个变化像素。两张 Game 帧各有 2184 个非背景像素，RGBA 差异为 0，固定步与新增碰撞、触发事件均为 0。
- 固定步报告两次均退出 `0`，最终复测使用抓帧生成的 Debug Editor。日志为 `$out/fixed-step.log` 和 `$out/fixed-step-final.log`。`$out/fixed-step.json` 含 26 个变体和 3076 个固定步采样，SHA-256 为 `9cc2376c39fd81b4a144df93259d86d77930bbe9e4318b9e0b0e409711e21147`。
- `python -B scripts/check-arch.py` 退出 `0`，检查 26 个 crate，记录 49 条软门槛警告。日志为 `$out/architecture.log`。

## QA 交接

共享 QA 单 `task_a7e31425` 冻结 Release 候选。使用同一候选的 Editor、生产 CLI 和包内 Player 运行正式 overlay 脚本，复验 Cook、双端绘制、RGBA 和事件。完整脚本命令见 `docs/test-records/task_35bf0ac4.md`。
