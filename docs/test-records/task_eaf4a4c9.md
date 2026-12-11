# 自适应平铺窄栏焦点与旧档回放

## 变更范围

- `crates/me-editor/src/inspector_2d/adaptive.rs`、`crates/me-editor/src/inspector_2d_actions.rs` 按当前 Sprite 模式遍历平铺字段，并按新布局滚动到焦点。
- `crates/me-render/src/frame_2d.rs`、`crates/me-render/src/sprite_pass.rs` 只在帧报告采集阶段记录区域。冻结预览另一次编码原来写入同一追踪订阅，令报告中的 176 个提交实例对应 352 条区域事件。
- `crates/me-editor/src/headless_sprite_adaptive_tiling.rs`、`crates/me-editor/src/headless_sprite_adaptive_tiling/author.rs` 增加窄栏焦点命中和关键帧，以及冻结 BIN 的逐 Quad 证据。保留 RON、BIN 保存冷开、旧 RON 和缺单字段 RON 的覆盖。
- `crates/me-editor/src/headless_lighting_2d.rs` 让无头点击从焦点自动滚动后的偏移继续滚动。

## 基线复现

前置记录由 `git show 20057bf:docs/test-records/task_f4a66b1c.md` 读取。使用其中的冻结 Debug Editor 离屏运行同一回放入口。退出 `1`，共 5 通过、2 失败。SAT-U03 焦点为 `Fold_Sprite`。SAT-U07 提交 176 个 Quad，追踪 352 条。`baseline/summary.json` 的 SHA-256 为 `140f6b4587c3b84723612ef06c61adfd2790f29f22ebc0c3eb638c7a69a82a96`。

对 7 个修改的 Rust 文件执行 `rustfmt --edition 2024 --config skip_children=true --emit stdout <文件>`，语法解析均退出 `0`。`git diff --check` 退出 `0`。

## 定向复测命令

从任务工作树执行。每次回放使用新的输出目录。Cargo 复用平台注入的共享 `target/`。

```powershell
cargo build --locked -p me-editor --bin me-editor --message-format=short
$LASTEXITCODE
$root = 'tmp/docs-artifacts/task_eaf4a4c9'
$editor = Join-Path $env:CARGO_TARGET_DIR 'debug/me-editor.exe'
$out = "$root/replay-01"
$p = Start-Process -FilePath $editor -ArgumentList @('--verify-sprite-adaptive-tiling', $out, '--nographics') -WindowStyle Hidden -Wait -PassThru
$p.ExitCode
```

首次 Debug 构建退出 `101`。`me-audio/src/lib.rs:27` 报 `E0432`，`mixer_graph.rs:82,218` 和 `mixer_session.rs:140,146` 报 `E0609`。同一工作树的 `crates/me-project/src/audio_mixer.rs` 定义了 `MixerCompressorDef` 和 `MixerGroupDef::compressor`。本次构建日志未显示 `me-project` 重新编译。重试前以 `(Get-Item -LiteralPath 'crates/me-project/src/audio_mixer.rs').LastWriteTime = Get-Date` 刷新本工作树的输入时间，并以 `CARGO_LOG=cargo::core::compiler::fingerprint=info` 记录 Cargo 的复用判定。

构建日志、退出码和基线回放保存在 `G:/work/github/MEgine/tmp/docs-artifacts/task_eaf4a4c9/`。`build.log` 的 SHA-256 为 `cbfe5125489f94b314f6d0c524870e1c1769b7f65137975205e6022d56ac1668`。

重试仍在受管构建队列中。修复版的 SAT-U03 关键帧和 SAT-U07 逐 Quad 判定需在构建完成后补录。
