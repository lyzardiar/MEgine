# RectMask2D Softness 共用夹具

任务 `subtask_5e1e8a6d`，规格 [§4 MS-01～05](../designs/canvas-rect-mask-softness.md#4-共用双端真值)。

## 文件和驱动约定

- `assets/canvas-rect-mask-softness/manifest.json` 定义工程、场景、回放、viewport、裁剪框和逐帧真值。路径从夹具工程根目录解析。按 `id`、`frame`、`xy` 唯一定位像素。
- `assets/canvas-rect-mask-softness/assets/` 包含 RON 场景、`MSCENE44` 重开场景和模板纹理。`replays/` 使用原生 Canvas 回放语法，包含独立的零值、旋转、模板和 schema 10 ScrollRect 回放。场景、模板、回放和 manifest 都有原生 `.meta`。
- F0 取初始帧。F1 处理 `replay_index: 0` 并推进一个固定步后取样，后续顺延。只支持最终抓帧的宿主可以从同一场景重开，每次传入对应长度的回放前缀。`click_targets` 是该帧新增点击序列，空数组表示零次。`pixel_set` 对应本用例的探针组，`center` 和 `pointer` 分别为像素中心和连续输入坐标。背景与纯色像素逐通道精确对账，渐变 RGB 容差为 1 LSB，Alpha 精确为 255。
- 零值用例由 `same_host_baseline` 指定启用前源码 `de07f23d197372e7f6da6fe08161781a3109eff2`。同一宿主的候选逐帧与该宿主基线对账，整帧最大通道差为 0。两份归档都用该提交的场景编解码器生成，源 RON 和二进制 SHA-256 记录在 `archive` 对象中。
- MS-02 的 `half-width` 保留规范 `15.5/32` 和 RGB 185，完整裁剪宽度为 64，半宽为 32。`narrow-width` 另验完整宽度 32 时的半宽 16。`axis-cap` 另验旧作者值 4096 保留、运行值钳制到 1024。Overlay、Camera 和 WorldSpace 都有这三组用例。
- ScrollRect 真值含视口、内容位移、归一化位置和当帧变更次数。模板用例记录纹素、Alpha、stencil 与 CPU 命中，也校验孔内的后序兄弟仍能绘制和点击。`same_binary_coverage_as` 指向相同模板的零值对照。
- `scripts/check-canvas-rect-mask-softness-fixtures.py` 可重建文本夹具及素材，默认校验完整目录、唯一编号、取样范围、sidecar 和归档指纹。`--staged` 加验 Git index。`crates/me-scene/tests/canvas_rect_mask_softness_archive.rs` 通过正式读档接口检查历史 RON 与二进制场景一致。

## 归档复现

通过平台在上述提交的检出环境准备本任务的两个 RON 输入和编码测试，保持该提交的 `crates/me-scene/src`、Cargo manifest 和锁文件原样。在仓库根目录用 PowerShell 执行。输出目录属于 `tmp/docs-artifacts/`。

```powershell
$env:ME_RECT_MASK_SOFTNESS_ARCHIVE_OUT = Join-Path (Get-Location) 'tmp/docs-artifacts/canvas-rect-mask-softness-fixtures/archive'
cargo test -q -p me-scene --test canvas_rect_mask_softness_archive -- encode_mscene44 --exact --ignored
```

## 检查与待批次验证

- `cargo test -q -p me-scene --test canvas_rect_mask_softness_archive -- encode_mscene44 --exact --ignored` 退出码 0。1 项通过，两份文件均经编解码器回读并与各自原始 RON 一致。
- 复用上一步生成的 `canvas_rect_mask_softness_archive-1d8085cc36d9d96a.exe` 执行 `--exact common_scenes_load_and_historical_fields_reopen`，退出码 0，1 项通过。正式 RON 加载器读取了全部 RON 夹具，并确认旧 ScrollRect 缺省字段、零值与非零归档及作者值 4096。Cargo 仅重排锁文件中的依赖名，依赖版本和归档源码均相同，锁文件已恢复。
- `npm run check:asset-meta` 退出码 0。仓库规则检查 71 个受支持资产，缺失、未暂存和错误均为 0。
- `python scripts/check-canvas-rect-mask-softness-fixtures.py --staged` 退出码 0。33 个用例、152 帧、454 个预期 RGBA 对账项、45 个 sidecar、2 份历史二进制通过夹具完整性检查。manifest SHA-256 为 `a7b06dae70e6295633bdccb003b21552b5050bad23a479aa5ffb153cef2c922a`。
- 现有 Debug Player 后台原生回放退出码 0。31 个 RON 场景核对 142 个事件检查点及 65 个硬色 RGBA 探针，2 个二进制场景核对 10 个事件检查点及 5 个硬色探针，差异均为 0。两对 RON／二进制最终帧的最大通道差均为 0。该 Player 的 SHA-256 为 `7a1ba1bd67bc15e3358b869fbefd99d1d0b9f81e6edb9f1480fbb80a78a822ae`。
- 用 `python tmp/docs-artifacts/canvas-rect-mask-softness-fixtures/player-smoke/smoke.py G:/work/github/MEgine/target/debug/me-player.exe` 运行 RON 回放，追加 `--archives` 运行二进制回放。脚本将场景送入 Player 的 `--headless-capture`，依据 manifest 对账事件日志及 PNG 探针。同目录保留两份摘要 `summary-ron.txt`、`summary-archives.txt` 和原始日志。

同提交 Release Editor／Player 的渐变 RGBA、模板二值帧和 MS-01 整帧基准差，随双端候选验收任务验证。

### WorldSpace 右边界探索复现

现有 Debug Player 在正交 WorldSpace 的 `(104.0, 56.0)` 触发 `Child` 一次，半开边界预期触发 `Underlay`。标准用例保留规定的精确左边界 `(40,56)`、`(39.99,56)`，右侧覆核用 `(104.5,56)`。请制作人将右边界判定派给输入模块复核。

```powershell
$out = 'tmp/docs-artifacts/canvas-rect-mask-softness-fixtures/player-smoke'
$player = 'G:/work/github/MEgine/target/debug/me-player.exe'
New-Item -ItemType Directory -Force $out | Out-Null
'[Frame([Press(104.0, 56.0), Release(104.0, 56.0)])]' | Set-Content "$out/world-right-edge.ron" -Encoding ascii
& $player --project assets/canvas-rect-mask-softness --scene assets/scenes/world-x.mscene.ron --width 320 --height 180 --frames 0 --canvas-event-script "$out/world-right-edge.ron" --headless-capture "$out/world-right-edge.png"
```

进程退出码 0，点击判定失败。证据为 `tmp/docs-artifacts/canvas-rect-mask-softness-fixtures/player-smoke/world-right-edge.log`。
