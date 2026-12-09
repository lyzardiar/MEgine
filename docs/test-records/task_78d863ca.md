# Canvas 渐变 Scene／Game 投影校准

## 变更

- `assets/canvas-image-gradient/assets/scenes/opaque-scene-preview.mscene.ron` 及 `.meta` 提供 Scene 专用夹具。生成器 `scripts/make-canvas-image-gradient-fixtures.py` 复用 `opaque` 的 8 个 Image、贴图引用和坐标，使用 96 px／世界单位的 World Space Canvas，左上角为 `(-1, 0.5, 0)`。`assets/canvas-image-gradient/manifest.json` 将 Scene 路线指向此夹具。
- `scripts/replay-canvas-image-gradient.py` 和 `scripts/verify-canvas-image-linear-gradient.py` 在同时选择 Editor Game 与 Scene 时写出原帧引用及指纹、投影参数、实测覆盖、逐像素独立真值和三组差分。任一 ROI 偏离预期覆盖或超出 1 LSB 时，回放返回非零退出码。

## 定向结果

复用 `task_a7e31425` 的冻结 Editor `687b5826e6efadbd7a272fbf12f59a2323f3e9a4`，Vulkan，无头抓取 192×96 RGBA8。两路退出 0，Game 固定步 1，Scene 为 0，回放总退出码 0。

| 视口 | 投影 | 目标原点与比例 |
| --- | --- | --- |
| Game | 正交相机半高 0.48。Overlay 在目标上按 1× 排版 | `(0,0)`，`(1,1)` px／Canvas 单位 |
| Scene | 参考半高 0.48，按 `crates/me-editor/src/scene_camera.rs` 限制为 0.5。宽高比 2，半宽 1，实际为 96 px／世界单位 | `(0,0)`，`(1,1)` px／Canvas 单位 |

两个原帧的 SHA-256 均为 `5bf19340506628cdd0186c3026c52df0ff4b28039d30b978ff020c3856281aff`。8 个 ROI 实测覆盖均为 4×4，左上角 `x=8,20,32,44,56,68,80,92`，`y=8`。Scene 对 Game 的最大 RGBA 差为 `[0,0,0,0]`，差异像素 0。两路各自对独立真值的最大 RGBA 差为 `[1,0,1,0]`，每路 64 个像素有量化差，超差 0。

```powershell
$bin = 'G:/work/github/MEgine/tmp/shared-release-candidates/687b5826'
$out = 'G:/work/github/MEgine/tmp/docs-artifacts/task_78d863ca'
python -B scripts/replay-canvas-image-gradient.py --candidate 687b5826e6efadbd7a272fbf12f59a2323f3e9a4 --editor "$bin/me-editor.exe" --backend Vulkan --output-root $out --run-id parity-verified --case opaque --route editor-game --route scene
```

原始证据位于 `$out/687b582/parity-verified/`。`editor-game/opaque/frame.png` 和 `scene/opaque/frame.png` 为两路完整原帧。`scene-parity-report.json` SHA-256 为 `6e9c625fe0bc95dd2364422b8211fbc856290a98faf3d639271b772ce0f4a37f`，含 8 个 ROI 的坐标、真值与差分。`replay-report.json` SHA-256 为 `419a66765c88404c5f38d7489175ce9044423e1aad91df75bc6a643c0feb7072`，含运行命令、退出码、候选和输入指纹。复跑时使用新的 `--run-id`。

## 快速检查与批次范围

- `python -B scripts/replay-canvas-image-gradient.py --check-fixture` 退出 0，39 个共用用例。`python -B scripts/verify-canvas-image-linear-gradient.py --self-test` 退出 0，117 项比较，自测检出突变帧。用本次 ROI 判定复核 `task_a7e31425` 的旧 Game／Scene 原帧，8/8 个偏移 ROI 均被拒绝。
- 同一回放入口使用 `--plan --case opaque --route editor-game --route player-source --route player-cook --route scene` 退出 0。已核对生产 `me-cli build`、源场景 `opaque.mscene.ron`、Cook 场景 `opaque.mscene.bin` 和 Scene 专用场景均已正确分派。`npm run check:asset-meta` 和 `git diff --cached --check` 退出 0。
- 正式 Cook、Player 源工程与包内 Player 对账交共享 QA 批次。Scene 标定依赖现有相机半高限值与 192×96 目标。改变任一条件时需重算 Canvas 放置和像素密度，回放的覆盖与像素检查会报告偏差。
