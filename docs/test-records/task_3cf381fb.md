# task_3cf381fb Canvas SpriteSwap 专项回放

## 变更与范围

- `scripts/verify-canvas-sprite-swap.py` 延续 `92d7f02` 的分步回调真值和 `fd13541` 的同态回退探针，生成 320×180 夹具并记录输入、累计回调、实际切片与图集页、UV、RGBA ROI。每个宿主的取样分别与固定颜色对账，双端另做逐像素对账。
- `crates/me-editor/src/headless_canvas_standard_controls.rs` 使用 Editor Game 正常 Play 输入和离屏帧。`crates/me-player/src/{args.rs,headless_capture.rs}` 逐步记录 Player 同一输入序列。可发布夹具使用 Cook 后的场景 BIN，坏 GUID 与失效切片使用源项目验证运行时回退。
- `crates/me-ui-bridge/src/{canvas_sprite_swap.rs,canvas_sprite_swap_probe.rs}` 与 `crates/me-render/src/sprite_assets.rs` 记录发布给绘制端的图集 GUID、代际和页，并用绘制提取命令核对实际切片和 UV。资源恢复同时使用保持组件不变的发布测试与相同场景的真实资源恢复前后帧。

## 定向命令

```powershell
cargo build -q --message-format=short -p me-editor --bin me-editor
cargo build -q --message-format=short -p me-player --bin me-player
cargo build -q --message-format=short -p me-cli --bin me-cli
cargo test -q --message-format=short -p me-ui-bridge canvas_sprite_swap
crew-build -- python scripts/verify-canvas-sprite-swap.py --editor <Editor.exe> --player <Player.exe> --cli <CLI.exe> --output <新建输出目录>
```

输出目录使用主工作区 `tmp/docs-artifacts/task_3cf381fb/` 下的新目录。脚本支持 `--case matrix|fallback|recovery|camera|world|repack` 单项重放。完整回放中的 `matrix` 与 `repack` 一并核对图集代际和 UV。每项的 `*-command.json` 保存命令、退出码和原始日志路径。

## 首轮离屏冒烟

- Player 定向 Debug 构建退出 0。源项目矩阵回放退出 0，13 条回调与固定顺序吻合。日志在 `player-smoke/matrix-player.log`。
- Camera、World 各两次 Player 离屏运行均退出 0。两种模式在同一 ROI 的有效状态为 `(255,0,0,255)`，空槽回退为 `(255,255,255,255)`。原始 PNG、日志与命令在 `camera-smoke/`、`world-smoke/`。
- 源项目 Overlay 的八个前缀均退出 0。离屏帧确认禁用、组仲裁、遮罩左侧保留子图、右侧对换图保持裁剪、透明位置按压无回调。原始证据在 `player-smoke/`。
- Overlay 另外对账 30 个检查点的 36 个固定 ROI，差异像素 0。使用 `player-prefix-truth/verified-summary.json` 和同目录逐步命令、日志与 PNG。
- SS-03 Player 源项目六次离屏运行退出 0。坏 GUID、失效切片、On 同态共用槽、无有效目标、资源缺失及恢复覆盖 8 个固定 ROI，差异像素 0。原始证据在 `player-reference-smoke/`，其 `summary.json` SHA-256 为 `2f79453cd8e760881ace07bed3217b7882fdefa07f299897ba48af8091406444`。

## Debug 双端取证

- Editor、Player、CLI 三个定向 Debug 构建均退出 0。三端可执行文件冻结在 `bins/`，分别为 `me-editor.exe`、`me-player-report.exe`、`me-cli.exe`。
- 源项目矩阵 42 步退出 0，336 组双端 ROI 和 248 次固定真值比较的差异像素与最大通道差均为 0。原始证据在 `source-debug-verified/`，`report.json` SHA-256 为 `a6aca6de6449ba25ab102f95ebadf4638345a3c5286f577ece1591d092cb54c1`。Editor 的作者遮罩可使用独立纹理，Player 使用图集页，两端报告各自实际物理绑定并核对绘制提取。状态槽继续严格对账图集绑定和 UV。
- 同一组取证程序运行 `--case fallback` 退出 0，5 步、15 组双端 ROI、12 次固定真值比较均为零差异。原始证据在 `fallback-candidate/`，`report.json` SHA-256 为 `38536c153306d49818c5f845395679edc23162734472288fead7739a71b0c994`。

## Cook 双端定向验收

- 取证版本 `3c284ef0a8efa2a0ffcf09f1231c9d7c780a1f94`。Vulkan / AMD Radeon RX 6800 XT，320×180。全套回放退出 0，5 次 Cook、7 次 Editor、7 次 Player 均退出 0。
- 共 55 步。状态矩阵 42 步、引用回退 5 步、资源恢复前后各 1 步、重打包 2 步、Camera 和 World 各 2 步。359 组双端 ROI、276 次固定真值比较的差异像素及最大通道差均为 0。重打包保留 Button 原图集 GUID 与切片 ID，双端观察到图集代际从 `3ca45c11` 变为 `1148d573`，并取得一致的新 UV。Overlay 事件前缀、遮罩与 Alpha Hit ROI 均通过逐步断言。
- `cargo test -q --message-format=short -p me-ui-bridge canvas_sprite_swap` 首次因共享缓存 `windows-sys` 输出目录缺失退出 1。受管队列重试退出 0，5 项通过，证据为 `me-ui-bridge-canvas-sprite-swap-retry.log`。
- 原始回放证据在 `debug-candidate/`，包括 `report.json`、每个宿主的逐步 PNG／JSON、命令和日志。`report.json` SHA-256 为 `2a6f7b82855bc2cbcb4855621989f9ff5dcfa74a707b3f1f3a3820c35644d265`。报告登记三份二进制完整 SHA-256，运行前后指纹一致。

```powershell
$evidence = 'G:/work/github/MEgine/tmp/docs-artifacts/task_3cf381fb'
crew-build -- python scripts/verify-canvas-sprite-swap.py --editor "$evidence/bins/me-editor.exe" --player "$evidence/bins/me-player-report.exe" --cli "$evidence/bins/me-cli.exe" --output "$evidence/debug-replay"
```

正式冻结 Release 候选的双端对账由 `task_62cf03c6` 执行，可复用同一脚本与 ROI 真值。
