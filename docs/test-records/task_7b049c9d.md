# Sprite Mask｜Mixed 的 Editor 输入取证

## 根因与范围

`--canvas-stack-probe` 原先在进入 Editor Play 后直接同步 Game 布局和路由输入。`CanvasMaskAssets` 的纹理绑定与 CPU Alpha 到最终 Game 合成的 `CanvasPreview::prepare` 才发布。输入阶段因此按 `MissingMaskSprite` 裁掉子树，随后抓出的画面却有遮罩。Player 在输入布局前发布该资源。

- `crates/me-editor/src/headless_frame_debugger/camera_stack_probe.rs` 在首次 Game 布局前发布 Canvas 资产，在后续帧路由前同步资源和布局。指针沿用 Editor Game 路由。
- `crates/me-editor/src/headless_frame_debugger/camera_stack_probe/mixed_mask.rs` 在 Mixed Game 会话中检查 IM-06、IM-12 与效果归因。用同一冻结帧逐步读回 Color0 和 `canvas_mask_stencil`，在同一会话关闭 Shadow／Outline，随后用两层 RectMask2D 与两层 UiMask 检查 Dropdown。
- `scripts/verify-sprite-mask-mixed.py` 在 `320×180` 和 `640×360` 跑 Editor／Player 原输入及缺图负控。负控从内层 UiMask 移除 GUID，并引用不存在的纹理，避免图集或源图回退。提供上游回执时，正常输入的场景和脚本必须逐字节匹配冻结回执。

## 实测结果

Editor 单包 Debug 构建退出 `0`。定向驱动及 12 次离屏进程均退出 `0`，验收断言无失败。正常用例的场景与输入脚本 SHA-256 匹配 `task_301fc746` 原回执。

| 取证项 | 320×180 和 640×360 |
| --- | --- |
| 上游冻结 Editor 复现 | `0→0→0`，三个快照均记录 `MissingMaskSprite`，最终帧仍有两层 Canvas 遮罩。 |
| 修复后双端与缺图负控 | 正常轨迹均为 `0→1→1`，无缺图诊断。真实缺图均为 `0→0→0`，保留两端缺图诊断和外层 Push／Pop。 |
| Mixed IM-06 | 四个单层裁切点各命中一次底层。交集点打开 Dropdown，裁剪范围外的选项在模板深度 `0` 有颜色贡献并可选中。再次打开后，宿主裁空当帧关闭，新增值回调 `0`。裁空帧仍有 World Sprite Mask，Canvas 模板 Draw 和附件已释放。 |
| Mixed IM-12 | 同一冻结帧交集深度 `1→2→2→2→1→0`，孔中始终为 `0`。隐藏 Push 和 Pop 的 Color0 变化像素均为 `0`。两个 Draw 的整张模板变化像素均为 `0`，末步模板非零像素为 `0`，末步 Color0 与常规 Game 图全帧一致。 |
| 效果归因 | 两端关闭 Shadow／Outline 后消失的是深度 `2`、模板写入掩码 `0` 的效果批。Editor 截断至该批时，两档 Color0 分别改变 `1040`、`4442` 个像素。 |

回执保存在 `tmp/docs-artifacts/task_7b049c9d/verify-2/receipt.json`，SHA-256 `46b0cf65b7728c7d07594bddd5585ca9deee490c99d0888a0e978805b68c8320`。同目录包含两档 `mixed-editor-*/mixed-mask.json`、逐帧报告和子进程日志。工作树回收后可在主工作区同一相对路径查阅副本。

## 复跑命令

在任务分支根运行以下命令。`--out` 指向 `tmp/docs-artifacts/` 内一个尚未创建的目录。正式候选复跑时，`--editor` 与 `--player` 均传入同一提交的冻结产物。

```powershell
cargo build -p me-editor --bin me-editor --message-format=short
$receipt = 'G:/work/github/MEgine/tmp/docs-artifacts/testing-batches/sprite-mask-2d/task_310a3af8/release-5a08bf4/sm06-07/canvas-mixed/receipt.json'
$player = (Get-Content -Raw -LiteralPath $receipt | ConvertFrom-Json).rows.'mixed-player-320'.argv[0]
crew-build -- python -B scripts/verify-sprite-mask-mixed.py --editor "$env:CARGO_TARGET_DIR/debug/me-editor.exe" --player $player --baseline-receipt $receipt --out tmp/docs-artifacts/task_7b049c9d/recheck
```

## 同步后接线

`c774a84` 合入的 AspectRatioFitter 回放将共享的 `replay_inputs` 改为返回 `GameInputReport`。Mixed 的 `click` 探针现在传播路由错误，成功后返回 `()`。它继续从布局和捕获状态读取 IM-06 断言所需的证据。

同步后的同源 Debug Editor／Player 使用仓库内 Mixed 夹具。与冻结输入对比时，统一换行并补上用于点击取证的按钮后，场景文本一致。两端两档的正例为 `0→1→1`，真缺图负控为 `0→0→0`。两档 Editor 的深度 `1→2→2→2→1→0`、裁空零回调、效果零模板写入和全帧回放零差均再次通过。

```powershell
cargo build -p me-editor -p me-player --bins --message-format=short
crew-build -- python -B scripts/verify-sprite-mask-mixed.py --editor "$env:CARGO_TARGET_DIR/debug/me-editor.exe" --player "$env:CARGO_TARGET_DIR/debug/me-player.exe" --out tmp/docs-artifacts/task_7b049c9d/verify-sync-c774a84
```

构建、验证驱动和 10 次离屏进程均退出 `0`。首轮 `verify-2` 的 12 次离屏运行记录及日志、报告指纹已复核。主工作区保存本轮 `tmp/docs-artifacts/task_7b049c9d/verify-sync-c774a84/receipt.json`，SHA-256 `56b0f27646346c5473ec9c19fca1bca8bbc5ca58787e1fa8d45fd4975c3c10d4`。

## 待批次验证与风险

首轮定向验收使用 Debug Editor 和上游冻结 Release Player `5a08bf4`，同步后用同源 Debug 双端复验。同源 Release 双端和 Sprite Mask §5 全量用例交给 QA 批次。改动涉及公用的离屏 Editor Game 回放入口，同批覆盖相机堆叠、AspectRatioFitter 和固定字体文本链接。
