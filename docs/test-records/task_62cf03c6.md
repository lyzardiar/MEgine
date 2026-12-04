# task_62cf03c6 — SpriteSwap 验收输入核查

- 基线提交：`e289dba195f960258453a41a5c92a13ebc9c58b0`；场景最后修改提交 `4ce3b86ad77bb59556bfc122ca29accad7ff3b99`。
- 旧 RON：`assets/canvas-standard-controls/scenes/Main.mscene.ron`，schema_version 15，SHA-256 `5a1d6c1a1c83b64138d4d3f2ee887f69ad357d20fc502b8189ff9814b165f0cf`。原文件为已有基线输入，并未冻结其渲染输出。
- 可复用输入：`assets/canvas-standard-controls/repros/events-720p.ron`，SHA-256 `2816d19477b87e6bc78f5ec6e9d59384de8c665b7ae57a7aa65f41a67763382f`；配套 `events-540p.ron`、`steps-truth.json`、`events-truth.txt`。逻辑步 12 切换互斥组、13 再次点击、14 切换独立开关、15–16 键盘长按、23 点击 Button；详细事件及计数以原回放与真值文件为准。这些输入不是五态 SpriteSwap 专用验收回放。
- 执行 `crew-build -- python scripts/check-canvas-standard-controls.py --static`，退出码 0，输出 `Fixture: 33 steps, 68 input frames at both sizes, 29 log lines, 6 tracked sidecar pairs`。此检查仅核对固定输入、日志、sidecar 与缩放，未运行渲染或双端。
- 候选：本工作树 `tmp/shared-release-candidates/` 下未发现候选，未取得 Editor/Player 二进制指纹；不得将提交哈希当作二进制指纹。
- 未完成：原创建图及相邻切片、SpriteSwap 场景和覆盖 SS-01～SS-05 的逐步 RGBA/交互真值、旧场景变更前冻结 BIN、ColorTint 各态基线帧。现有旧 RON 与通用回放不足以直接完成冻结候选验收；不得将静态检查通过解释为像素或交互验收通过。须补建夹具并使用变更前二进制生成 BIN 与离屏帧，再登记指纹和逐步真值。
