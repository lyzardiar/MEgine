# task_6bf6b1d8 Canvas 文本溢出 V41 夹具与 TO-02 定位

## 夹具与复现入口

- `assets/canvas-font-assets/assets/scenes/TextOverflowV41.mscene.ron`、`TextOverflowV41.mscene.bin` 和 `TextOverflowLegacy.mscene.ron` 使用同一相机、320×180 参考 Canvas、文本节点和稳定 ID。夹具包含可点击富文本链接、按字面绘制的纯文字标记、读屏名称及事件回显。三份场景均有独立 Scene `.meta`，并复用项目中已跟踪的拉丁及 CJK 字体。
- `scripts/canvas-text-overflow-write-v41.rs` 使用 `8d09117325f9cffdbc6dce5ed426b76e4346f574` 的父提交 `52ca4e91135ba6b01322da2ede971b9f3cf14a97` 中的 `me_scene::format::encode_scene_bin`。生成后用同一历史解码器重开并核对结构。`scripts/canvas-text-overflow-v41-replay.ron` 和 `scripts/verify-canvas-text-overflow-history.py` 按宿主和尺寸比较 3 帧历史 RON／BIN 与显式 Legacy 的文本矩形、链接行号与盒、语义、事件及完整 RGBA。
- `scripts/diagnose-canvas-text-overflow-to02.py` 采用冻结候选 `11fda1b15cfa39df4366abddb22c2252583338e0` 的原字体、原场景和 Player，裁成只含 Ellipsis 的一帧回放。逻辑固定点 `(51,57)` 对应 `640×360` 的 `(102,114)`，门槛保持 `≤1 LSB`。

## TO-02 实测与定位

原 Editor／Player 报告和 Player 单帧复现均在固定点读到 `[168,168,169,255]`，距白色 `87 LSB`。Player 本身退出 `0`，诊断脚本按原门槛退出 `1`。相邻内点 `(103,114)` 为白色，裁剪外点仍为 `[20,24,32,255]`。原拉丁字体 `…` 在 20 px 下推进 10，三点矩形为 `[1,0,3,2]`、`[4,0,6,2]`、`[7,0,9,2]`。修订的 CJK 轮廓 `[1,1,19,14]` 和推进 20 也符合原规格。实机 1× 的两行字形覆盖均为 `11011011`，与轮廓逐像素一致。

偏差位于生产绘制。`crates/me-ui-bridge/src/canvas_font.rs` 的 `CanvasTextGeometry::for_text` 为此 Canvas 保留逻辑字号，`crates/me-ui/src/text.rs` 从逻辑字号的 `CacheKey` 取 Swash 栅格。`crates/me-ui-bridge/src/canvas_draw.rs` 的 `map_glyph_to_paint` 把四边形放大到 2×，沿用原图集 UV。`crates/me-gpu/src/ordered_quad.wgsl` 对 RGBA 字形图集双线性采样。固定像素中心在首列内侧 0.25 个逻辑像素，双线性在 X 方向取 0.75 权重的白色实心 texel 与 0.25 权重的透明黑 gutter；采样 RGB 和 Alpha 均为 0.75。RGB 转线性后再按 Alpha 混合，三通道预测 `[168,169,169]`，和实测最大误差 1 LSB。内点、内部透明间隔与左上角另外三点也与模型相差至多 1 LSB。修复时需保持逻辑布局和命中坐标，并核查按目标字号栅格化及字形边缘采样。

## 定向检查与指纹

- 历史单包写入器 1 通过、0 失败、退出 `0`，写入文件前八字节为 `MSCENE41`，历史读取器重开后与输入场景结构相同。
- 冻结 `11fda1b` Player 在 `320×180` 与 `640×360` 各运行三档，每次退出 `0`。每个尺寸的 6 组新旧画面对照最大通道差均为 `0`，文本矩形、链接行号与投影盒、语义、命中和事件一致。每档都实际记录一次 `claim` 链接点击，字面标记探针为实色并且无链接命中。
- 保留的 TO-02 单帧进程退出 `0`，固定点门禁退出 `1`。RGBA 采样模型覆盖边缘、角点、内部透明间隔和实色内点，四个采样点的模型误差均 `≤1 LSB`。

| 文件 | SHA-256 |
| --- | --- |
| `TextOverflowV41.mscene.ron` | `afe684cac97ed9cd062ee66afc6a43b90fbdde1ba3f9a5930dad8b4d6866198e` |
| `TextOverflowV41.mscene.bin` | `219e1d531df90ddfd453656785ca7d5b04768b3e8def28c010a0a54ac99f3ef2` |
| `TextOverflowLegacy.mscene.ron` | `50428b539afbb694a41e41ad37de24f5b161a1f4dacf95ef32f4c335fadb1951` |
| `write-v41.log` | `3a6555f3bd95156d18a7aa995f800af1ba8a7d5c8e3d75bb13a779ea06f55bc4` |
| `to01-player-320/receipt.json` | `3fdef5645d7e69576d9f35e1e0cc5643c3a46e119effa983ce589558c1d077fb` |
| `to01-player-640/receipt.json` | `1f95a321080feade7981348050f148dd452a6dbb65beffd9a2e6dab5bace0564` |
| `to02-repro/diagnosis.json` | `f11013b21ac7269d8fd55a98bb2f28fb00ddb26aedc06ff39583362e1d3f2fae` |

原始日志、报告与必要离屏抓帧位于主工作区 `tmp/docs-artifacts/canvas-text-overflow/task_6bf6b1d8/`，49 份归档文件的 SHA-256 与工作树原件一致。Python 对账使用 Pillow 与 FontTools，原 QA 存档带有 FontTools。

## 复跑命令

```powershell
$proof = 'tmp/docs-artifacts/canvas-text-overflow/task_6bf6b1d8'
$archive = 'G:/work/github/MEgine/tmp/docs-artifacts/canvas-text-overflow/task_cc9e9ccb/release-11fda1b'
$base = git rev-parse '8d09117325f9cffdbc6dce5ed426b76e4346f574^'
New-Item -ItemType Directory -Force "$proof/v41-source" | Out-Null
git archive --format=tar -o "$proof/v41-source.tar" $base Cargo.toml Cargo.lock crates plugins
tar -xf "$proof/v41-source.tar" -C "$proof/v41-source"
Copy-Item -LiteralPath 'scripts/canvas-text-overflow-write-v41.rs' -Destination "$proof/v41-source/crates/me-scene/tests/canvas_text_overflow_write_v41.rs"
$env:ME_OVERFLOW_V41_RON = (Resolve-Path 'assets/canvas-font-assets/assets/scenes/TextOverflowV41.mscene.ron').Path
$env:ME_OVERFLOW_V41_BIN = Join-Path (Resolve-Path $proof).Path 'TextOverflowV41.mscene.bin'
cargo test --offline --manifest-path "$proof/v41-source/Cargo.toml" --config 'profile.dev.package.me-asset.debug=1' --config 'profile.dev.package.me-render.debug=1' --config 'profile.dev.package.me-scene.debug=1' -q -p me-scene --test canvas_text_overflow_write_v41 --message-format=short
$player = (Get-Content "$archive/candidate.json" -Raw | ConvertFrom-Json).artifacts.'me-player'.path
python -X utf8 -B scripts/verify-canvas-text-overflow-history.py --player $player --width 320 --output "$proof/to01-player-320"
python -X utf8 -B scripts/verify-canvas-text-overflow-history.py --player $player --width 640 --output "$proof/to01-player-640"
python -X utf8 -B scripts/diagnose-canvas-text-overflow-to02.py --archive $archive --output "$proof/to02-new-run"
```

正式双端复验交 `task_a8b6fd97`。TO-02 仍有生产像素偏差，本单交固定点最小复现和采样链路定位。
