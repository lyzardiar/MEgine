# task_14cb0d21 · SS-04 共享 Release 预览三帧验收

## 结论

通过。按 [Canvas 标准控件 UE §7.4](../designs/canvas-standard-controls-ue.md#74-ss-04-无头回放检查表) 取证，同一冻结 Release Editor 的离屏回放退出 `0`。编辑、Undo 和 Redo 均保持 Toggle On／Pressed 并立即刷新实际切片。三帧的缩略图和回退原因均完整显示在 200 px Inspector 内。回执交 `task_82d5fee5` 复核。

## 候选与检查边界

- 工程集成主干为 `origin/rewrite/v2`，执行前及回放后均查询远端，结果为 `50f0525099873a342b5306f9da00a55a63283af2`。源码树为 `9f490c332640aef9f9db140304d0bf7f2b843277`，Cargo.lock SHA-256 为 `99bfb8ba5c861735d036624d34deee80ba6cba4cd899a5c0d5214b3a25f69cb3`。
- 旧件 `4203219` 不含 `f410a8a` 三帧探针，最近的 `4b194a2` 与锁定主干在 `crates/me-editor/src/headless_canvas.rs` 和 `crates/me-editor/src/headless_canvas/sprite_swap.rs` 两处探针源码上不同。匹配件缺失，使用受管 Cargo 与共享 `target/` 增量构建所需的 Editor 单包。配置为优化 Release、原生 `x86_64-pc-windows-msvc`、rustc `1.100.1 (20ddd0171)`。本轮范围为 SS-04 Editor §7.4 预览刷新，双端 SpriteSwap 矩阵沿用其各自候选回执。
- 下列产物路径以共享仓库 `G:/work/github/MEgine/` 为根。候选目录为 `tmp/shared-release-candidates/50f0525/`，原始证据目录为 `tmp/docs-artifacts/task_14cb0d21/50f0525/`。

| 候选或证据文件 | SHA-256 |
| --- | --- |
| 候选 `candidate.json` | `e7656e029391de9c4b61d91b7d0474c79e2b711d3d88acbad852d0b03d46cf34` |
| 候选 `me-editor.exe` | `0b67421003513bdb29656af651dfcd4dc543dd1865f50ee555d23cfbe4a48e11` |
| `ss04/project/assets/states.png` | `8c731421973ca85dc27f349817751dfc6fcab7014a1a5c380611b1b2086de393` |
| `ss04/project/assets/states.png.meta` | `abe3b6d9a5ae61174db971c87f3a64b5d3c52653d108754e638e3ebac1a54510` |
| `ss04/ss-04.json` | `4842d6f10e9987c30a30024d0b281e3b70371c5dc2a6973319840eb84d97499f` |
| `audit.json` | `11c42ea7e759422ddfbe0b924785b35ef3ccbee101deebe5dbdee624a3ba6d28` |

## 命令与结果

| 操作 | 退出码 | 原始证据 |
| --- | --- | --- |
| `cargo build --locked --offline --release --message-format=short -p me-editor --bin me-editor` | 0 | `build.log`、`build.exit` |
| `G:/work/github/MEgine/tmp/shared-release-candidates/50f0525/me-editor.exe --nographics --verify-canvas-sprite-swap-inspector G:/work/github/MEgine/tmp/docs-artifacts/task_14cb0d21/50f0525/ss04` | 0 | `ss04-exit.json`、`ss04.stdout.log`、`ss04.stderr.log`、`ss04/ss-04.json` |
| `python G:/work/github/MEgine/tmp/docs-artifacts/task_14cb0d21/50f0525/audit.py` | 0 | `audit.json`、`audit.exit` |

`replay.py` 先重算 Editor SHA-256 和文件大小，随后启动同一二进制。Editor stdout 确认 Button 五态、Toggle 十组合、200 px Inspector、三帧及 RON/BIN 检查通过。离屏设备为 Radeon RX 6800 XT、Vulkan。系统字体 `mstmc.ttf` 的加载告警未触发回放失败。首次辅助像素审计把提示框亮边识别成文字，退出 `1`。修正取样范围后对同一组三张原始 PNG 重算，退出 `0`。

## 逐帧结果

输入保留失效 On Pressed `#27`，通过原生 Inspector 选图把 Off Pressed 从 `#23` 改为 `#11`，再发送 Ctrl+Z 与 Ctrl+Y。原因固定为 `Fallback · On Pressed · Missing Slice #27 → Off Pressed`。逐步回执位于 `ss04/ss-04.json` 的 `undo_redo_preview`。

| 步骤及 `ss04/` 下原始帧 | 实际切片 | 900 像素 RGBA | Undo／Redo |
| --- | --- | --- | --- |
| 编辑 · `inspector-preview-edited.png` | #11 Resting | (255, 50, 0, 255) | 11／0 |
| Undo · `inspector-preview-undo.png` | #23 Pressed | (0, 170, 255, 255) | 10／1 |
| Redo · `inspector-preview-redo.png` | #11 Resting | (255, 50, 0, 255) | 11／0 |

三帧均为 880×640。Inspector 矩形为 `[680, 69, 200, 547]`，缩略图像素半开区间为 `[688, 470, 718, 500)`，原因框为 `[688, 506, 182, 32]`。缩略图的 2,700 像素全部匹配夹具。原因框内部两行文字的像素行分别位于相对坐标 5–14、20–27，三个原因框逐像素一致。编辑与 Undo 的局部图 `focus-edited.png`、`focus-undo.png` 已视觉抽检，两行原因和实际切片均清晰可读。各原始帧的 SHA-256 见 `audit.json`。

本轮产品失败 0 项，SS-04 三帧专项无待执行项。结论适用于冻结候选 `50f0525`。
