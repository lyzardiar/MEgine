# Canvas 像素对齐双端回放

任务 `subtask_624e3d17`。按 [Canvas 像素对齐 §3–§4](../designs/canvas-pixel-snap.md) 和 [Inspector UE §3、CPS-UE-05](../designs/canvas-pixel-snap-ue.md) 执行。

## 变更与覆盖

- `assets/canvas-pixel-snap/` 提供四个 RON 场景、纯绿 RawImage 纹理及独立真值。Editor 读取 RON，Player 读取 Native Cook 场景。关闭 FXAA、HDR 和 Scene 网格，Game 槽 DPI 为 1。
- `crates/me-ui-bridge/src/canvas_pixel_snap_replay.rs` 逐项对账两档目标的实际槽、栅格前目标边、固定 sRGB RGBA、命中和生产 Click 回调。CPS-02 检查反转绘制顺序和两节点各自的命中，CPS-07 检查斜角局部帧及直角四角对应，CPS-08 检查零宽裁剪的黑像素和空 Click。
- `crates/me-editor/src/headless_canvas_pixel_snap.rs` 通过 Inspector 开关命令复用作者事务，在 Play 内验证 CPS-04 的撤销和重做。Game 使用实际 Game 槽和指针分派。CPS-09 的 Scene 帧和投影由 Scene 视口产生，配套 Click 送入同配置的 Game 槽。
- `crates/me-player/src/headless_canvas_pixel_snap.rs` 复用 PlayerCanvas 和 Presentation。CPS-06 读取省略开关、显式关闭和无 Canvas 三份旧 RON 的 Cook 结果。历史二进制升级及保存重开由批次覆盖。

## 复现

在仓库根目录运行。为每轮使用独立输出目录。原始帧为逐行 RGBA8，左上原点，行宽为目标宽度乘 4 字节。对应 JSON 记录用例名、尺寸、BLAKE3、像素、边界、投影和 Click。

```powershell
$out = 'tmp/docs-artifacts/subtask_624e3d17'
$source = "$out/source"
New-Item -ItemType Directory -Force $out | Out-Null
Copy-Item -LiteralPath assets/canvas-pixel-snap -Destination $source -Recurse
# 有候选 CLI 时，将 $cli 指向其路径并跳过下面两行。
cargo build --locked -p me-cli --bin me-cli --message-format=short
$cli = Join-Path $env:CARGO_TARGET_DIR 'debug/me-cli.exe'
$cook = "$out/cook"
crew-build -- $cli build $source --target windows --out $cook
cargo run --locked -q -p me-editor -- --nographics --project $source --verify-canvas-pixel-snap "$out/editor"
cargo run --locked -q -p me-player -- --nographics --project $cook --verify-canvas-pixel-snap "$out/player"
```

CPS-09 在仅含回放驱动的提交上冻结，两端各记录一次。冻结版本对应共享像素对齐实现合入前的引擎。QA 用同一集成候选重建两端，并以 `--baseline` 指向对应冻结目录。冻结与候选使用同一夹具、相机、GPU 后端和 Cook 流程。

```powershell
# 在决定冻结的基线上构建和执行，记录该基线完整提交号。
$revision = git rev-parse HEAD
cargo run --locked -q -p me-editor -- --nographics --project $source --verify-canvas-pixel-snap "$out/frozen-editor" --freeze-baseline $revision
cargo run --locked -q -p me-player -- --nographics --project "$out/cook" --verify-canvas-pixel-snap "$out/frozen-player" --freeze-baseline $revision

# 在集成候选中使用同一夹具。$cook 指向该候选重新 Cook 的目录。
cargo run --locked -q -p me-editor -- --nographics --project $source --verify-canvas-pixel-snap "$out/candidate-editor" --baseline "$out/frozen-editor"
cargo run --locked -q -p me-player -- --nographics --project $cook --verify-canvas-pixel-snap "$out/candidate-player" --baseline "$out/frozen-player"
```

## 本次快速检查

| 检查 | 实测结果 | 退出码 |
| --- | --- | --- |
| 真值、夹具配对和纯绿纹理静态核对 | 7 对资产、2 档尺寸、28 个阶段、136 个边坐标、78 个像素点和 72 个点击点。正式真值 SHA-256 `1c26f535079b123b79b97bfc35b5f1d22e077484d0d9b2856d3a18831704b9aa`。 | 0 |
| 三个新 Rust 模块用 `rustfmt --emit stdout --edition 2024 --config skip_children=true` 解析 | 通过。 | 0 |
| `npm run check:asset-meta` | 152 项，缺失、未跟踪和错误均为 0。任务夹具配对另由静态核对覆盖。 | 0 |
| `cargo check --locked -p me-editor --bin me-editor --message-format=short` | 回放初版通过，日志 `editor-check.log`。分派移入 Canvas 无头模块后的复查已排队，日志 `editor-final-check.log`。 | 0（初版） |
| `cargo check --locked -p me-player --bin me-player --message-format=short` | 通过。日志 `player-check.log`。 | 0 |
| `crew-build -- $cli build $source --target windows --out "$out/cook"`，使用共享缓存中的旧 Debug CLI | CLI 拒绝 schema 69，报 `SceneCorruptOrUnsupported`。日志 `cook.log`。上方复现命令要求候选 CLI。 | 3 |
| 同一 Cook 命令，改用已生成的较新 CLI，输出改为 `cook-current-cli` | 重试在受管队列中。日志 `cook-current-cli.log` 和 CLI 指纹 `cook-cli-sha256.txt`。 | 未取得 |
| `python scripts/check-arch.py` | 通过。首次提交门禁发现 Editor 的 `main.rs` 超过 1000 行。将回放分派移入现有 Canvas 无头模块后改为 1000 行。日志 `arch-check.log`。 | 0 |
| `git diff --cached --check` | 通过。 | 0 |

集成批次需使用同一候选执行 Cook、双端画面与 Click、CPS-09 冻结对账、旧二进制与保存重开。原始日志和回放输出均位于 `tmp/docs-artifacts/subtask_624e3d17/`。
