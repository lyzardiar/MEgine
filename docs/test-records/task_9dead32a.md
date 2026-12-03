# task_9dead32a PN-05 200 px Noise Inspector 原帧

## 实现与验证范围

- `crates/me-editor/src/headless_particles_2d/noise.rs` 在既有键盘回放中增加频率草稿、提交、错误和关闭四个取证点。抓帧用频率 `2.5`，保存重开前改回 `2`，沿用既有 F3 固定步期望值。
- `crates/me-editor/src/headless_particles_2d/noise/inspector_frames.rs` 用正式工作区布局、Inspector 和合成器输出完整离屏原帧。`editor-noise.json` 的 `authoring.inspector_frames` 将 PNG 文件名关联作者值、各输入框显示值、焦点、可编辑性、光标像素矩形、错误行和有效裁剪区。取证检查栏宽、可见性、数字字形和光标字形。
- `crates/me-editor/src/inspector_particle_2d_ui.rs` 为聚焦的数字草稿指定左对齐，使正式文本绘制器绘制尾部光标。

## 定向复跑

从任务工作树根运行，使用 PATH 中的受管 Cargo 和既有的共享 `target/`。

```powershell
$out = 'tmp/docs-artifacts/particles-2d-noise/task_9dead32a'
$witness = 'G:/work/github/MEgine/tmp/docs-artifacts/particles-2d-noise/task_3c55031b/final-v48'
New-Item -ItemType Directory -Force -Path $out | Out-Null
$env:ME_PARTICLE_NOISE_LEGACY_WITNESS = Join-Path $witness 'Legacy44.mscene.bin'
$env:ME_PARTICLE_NOISE_INTERPOLATION_WITNESS = Join-Path $witness 'Legacy45.mscene.bin'
cargo run --locked --offline -q -p me-editor --bin me-editor --message-format=short -- --nographics --verify-particles-2d-noise "$out/editor" *> "$out/editor-1.log"
Set-Content -Path "$out/editor-1.exit" -Value $LASTEXITCODE
```

## 实测结果

定向 Debug Editor 命令退出 `0`。报告记录固定步 10 帧、混合节奏 6 帧、Legacy44 与 Legacy45 各 6 帧，错误数为 0。原有作者事务、保存重开、暂停 F3、Step、Restart、Scrub、Stop 恢复与第二次 Play 复现通过。

全帧为 `880 × 640`，Inspector 裁剪区为 `[680, 69, 200, 547]` 逻辑像素，以下矩形按 `[x, y, width, height]` 记录。四帧均显示十位种子 `4294967295`，报告含每个输入框和文字裁剪区。

| 原帧 | 实测状态 | SHA-256 |
| --- | --- | --- |
| `inspector-frequency-focused.png` | Noise 开启，频率草稿 `2.5` 聚焦，作者值仍为 `1`。光标 `[712, 238, 2, 12]` 位于文字裁剪区 `[696, 230, 170, 24]`。 | `2b1b6c58165a445dcdefa02a8b03871c37863c2d0549b3a386fb2a1d42a130b3` |
| `inspector-authored-values.png` | Noise 开启，Enter 提交 `2.5` 并释放焦点。十位种子及小数全部绘制。 | `258e708001875896761112ab7eccbb97276f72f77fc1ab72b0fd6f1b94180d8e` |
| `inspector-frequency-error.png` | 频率框保留聚焦草稿 `65` 并显示错误 `noise.frequency · must be in [0.001, 64]`，作者值仍为 `2.5`。 | `d18cf485f40cdd63f1a80b90a56803e8790017eb4a94dcfb0d303eb4be702e1a` |
| `inspector-disabled.png` | Noise 关闭，Strength、Frequency、Seed 均锁定并保留 `16`、`2.5`、`4294967295`。 | `02c48c01361a577083a56c7e0785cd04ec91cd55b26843e4b789f844d92cb8e2` |

原帧、`preview-f3.png` 和 `editor-noise.json` 保存在主工作区 `$out/editor/`，`editor-1.log`、`editor-1.exit` 在 `$out/`。归档后复核四份 PNG 文件头尺寸与报告一致。`editor-noise.json` SHA-256 为 `321d5fe5f2f03d753c63ee4d4718cb941b4b34f264a4f7885fb7755555901dc9`。

待批次验证为独立视觉走查及 Release 双端回归。原帧来自 Windows Vulkan Debug，像素指纹以本机取证环境为准。
