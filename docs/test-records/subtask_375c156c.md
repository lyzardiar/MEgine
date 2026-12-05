# Animator 旧双状态 Editor 无头验收

实现位于 `crates/me-editor/src/headless_anim2d_blend.rs`。入口经 `main.rs` 和 `headless_canvas.rs` 注册，复用 `headless_anim2d.rs` 的场景打开、Play 命令及 320×180 Game 离屏抓帧。独立的 Edit 会话经 `timeline_2d_actions.rs` 和 `timeline_2d_actions/preview.rs` 复用 Animator 的运行时装载和固定步采样。

采样涵盖 BlendDual 的缺轨回退与离散中点交接、BlendInterrupt 的折叠打断、回环和触发器消费，以及 Animator F29/F30 的旧硬切。Play 前用真实编辑操作建立非空 Undo 和 Redo 栈。Stop 结果比较进入 Play 前与停止后的 Sprite、Canvas 姿态、场景脏标记和 Undo／Redo 深度。

## 复现与产物

在仓库根目录运行以下命令。当前基线缺少 `assets/animator-blend-2d` 时，可将历史夹具先解包到输出目录的 `project/`。若基线已包含该夹具，则可直接运行最后一条命令。

```powershell
$output = 'tmp/docs-artifacts/testing-batches/animator-blend-2d/subtask_375c156c'
New-Item -ItemType Directory -Force "$output/project" | Out-Null
git archive --format=tar --output="$output/fixtures.tar" b3e8626 assets/animator-blend-2d
tar -xf "$output/fixtures.tar" -C "$output/project"
Remove-Item -LiteralPath "$output/fixtures.tar"
cargo run -p me-editor -- --nographics --verify-animator-blend-2d $output
```

- `<场景>.json` 和 `<场景>-f<帧>.png` 保存 Play 的读数及抓帧。
- `preview.json` 保存三场景预览读数。BlendDual 使用输出根下的 `preview-f<帧>.png`，其余场景使用 `preview/<场景>/preview-f<帧>.png`。
- `stop.json` 记录每场景的 Play 前、Stop 前与 Stop 后快照及通过状态。`checks.json` 记录 Play、Preview、Stop 的判定；真值比较失败时保留实测文件并退出非零。
- `project/` 保存复现场景的资源与烘焙图集，可供后续 Player 对照。

## 局部校验

- `python scripts/check-arch.py` 退出 0，检查 26 个 crate，报告 45 条文件长度软限制警告。
- `npm run check:asset-meta` 退出 0，检查 100 个资产，缺失、未跟踪和错误均为 0。
- `rustfmt --edition 2024 --emit stdout crates/me-editor/src/headless_anim2d_blend.rs` 退出 0，完成新模块语法解析。
- `git diff --check` 退出 0。
- `cargo check -p me-editor --message-format=short` 与定向 Debug 无头采样已进入受管构建队列，结果待补录。

待批次验证为同一集成版本的 Editor／Player 非边缘 sRGB 像素对照及既有动画入口回归。
