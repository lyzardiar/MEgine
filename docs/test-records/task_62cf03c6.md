# task_62cf03c6 — SpriteSwap 验收输入核查

- 基线提交：`e289dba195f960258453a41a5c92a13ebc9c58b0`；场景最后修改提交 `4ce3b86ad77bb59556bfc122ca29accad7ff3b99`。
- 旧 RON：`assets/canvas-standard-controls/scenes/Main.mscene.ron`，schema_version 15，SHA-256 `5a1d6c1a1c83b64138d4d3f2ee887f69ad357d20fc502b8189ff9814b165f0cf`。原文件为已有基线输入，并未冻结其渲染输出。
- 可复用输入：`assets/canvas-standard-controls/repros/events-720p.ron`，SHA-256 `2816d19477b87e6bc78f5ec6e9d59384de8c665b7ae57a7aa65f41a67763382f`；配套 `events-540p.ron`、`steps-truth.json`、`events-truth.txt`。逻辑步 12 切换互斥组、13 再次点击、14 切换独立开关、15–16 键盘长按、23 点击 Button；详细事件及计数以原回放与真值文件为准。这些输入不是五态 SpriteSwap 专用验收回放。
- 执行 `crew-build -- python scripts/check-canvas-standard-controls.py --static`，退出码 0，输出 `Fixture: 33 steps, 68 input frames at both sizes, 29 log lines, 6 tracked sidecar pairs`。此检查仅核对固定输入、日志、sidecar 与缩放，未运行渲染或双端。
- 候选：本工作树 `tmp/shared-release-candidates/` 下未发现候选，未取得 Editor/Player 二进制指纹；不得将提交哈希当作二进制指纹。
- 未完成：原创建图及相邻切片、SpriteSwap 场景和覆盖 SS-01～SS-05 的逐步 RGBA/交互真值、旧场景变更前冻结 BIN、ColorTint 各态基线帧。现有旧 RON 与通用回放不足以直接完成冻结候选验收；不得将静态检查通过解释为像素或交互验收通过。须补建夹具并使用变更前二进制生成 BIN 与离屏帧，再登记指纹和逐步真值。

## 返工补充（变更前基线）

- 在基线源码提交 `31a3f503d539d1f7f35a52d0d1ff40ef91ebbed0` 执行 `cargo build --release -p me-editor -p me-player --message-format=short`，退出码 0；共享 target 的 Editor SHA-256 `0dd766d04bf054572b8f12bf3bf279f6d73f6463e8b904149699b3ac0d95d70c`，Player SHA-256 `1c0891af7f6b3ab77be89957c03933e0711d465fdec7ce6032bd229e7a30f313`。这两个指纹记录已测二进制，不能假设共享 target 之后不会被覆盖。设备 AMD Radeon RX 6800 XT / Vulkan，驱动 26.11.2。
- `python scripts/check-canvas-standard-controls.py --editor "$env:CARGO_TARGET_DIR/release/me-editor.exe" --player "$env:CARGO_TARGET_DIR/release/me-player.exe"` 退出码 0：Editor 6 组、双端两分辨率 33 步及 29 条事件、E09 和 14 个命令通过。该命令先生成 `tmp/docs-artifacts/testing-batches/canvas-standard-controls/editor/project`，供下述脚本使用。
- `assets/canvas-sprite-swap/Legacy.mscene.bin` 是上述变更前 Editor 将标准控件场景保存并验证往返的 MSCENE52 BIN，SHA-256 `58c9a3e59e54eb3f52b21959f21597f85ba2f822a1b60b093bf1d887aaf5d893`。原 RON 版本与指纹见上文。
- `assets/canvas-sprite-swap/legacy-events.ron` 及 `scripts/capture-canvas-sprite-swap-legacy.py`：在 1280×720 对旧 RON／BIN 分别重放 0–13 步；命令 `python scripts/capture-canvas-sprite-swap-legacy.py` 退出码 0，14 步的 Button `[600,180,960,260]`、Toggle 目标 `[84,500,108,524]`、勾选图 `[89,505,103,519]`，每步对比差异像素 0，Button/Toggle 事件日志一致。每步 PNG、日志、ROI 原始 RGBA 哈希与差异统计在 `tmp/docs-artifacts/sprite-swap-legacy/`，报告 SHA-256 `630e7f4c05fd56499b810dc10037f3595563d1b5abd5d4efb372a7bc50f5b282`。ROI 坐标为左上含、右下不含。
- `assets/canvas-sprite-swap/states.png` 和图集／sidecar 提供 15 个相邻 16×16 独色切片；`source-rgba.txt` 逐项标出源纹理 RGBA。Pillow 像素检查通过：15 切片全部独色、互不相同，图集含 15 项。源纹理 RGBA 不等同 GPU 输出真值。
- 仍未完成：SpriteSwap 实际场景及可执行槽位配置、五态完整回放和逐步输出 RGBA 真值、禁用态旧版采集、坏引用／切片恢复／图集重打包、遮罩与 Alpha Hit、Inspector 撤销及 Camera/World 样本。该批证据不能判定 SS-01～SS-05 全部通过；现有状态不能直接作为完整冻结候选验收夹具。
