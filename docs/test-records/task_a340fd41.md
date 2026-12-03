# task_a340fd41 Canvas 文本溢出 TO-02 字形采样

## 变更与范围

- `crates/me-ui-bridge/src/canvas_font.rs`、`crates/me-ui-bridge/src/canvas_draw.rs` 将逻辑矩形到绘制矩形的倍率传给 `Clip`、`Ellipsis` 的共享字形绘制。非等比放大取两轴较大值作为栅格密度，再按每轴比例定位四边形。
- `crates/me-ui/src/text.rs`、`crates/me-ui/src/text/raster.rs`、`crates/me-ui/src/text/rich.rs` 按目标字号缓存已整形字形的位图，保留字形 ID、字重和样式，并将位图度量换回逻辑单位。栅格超过图集容量或上传失败时回退已有密度。行盒、链接和语义继续读取原逻辑快照。`Legacy` 和 1× 继续取原密度图集。
- `scripts/verify-canvas-text-overflow-to02.py` 复用原三帧回放及同宿主、同尺寸报告，对账固定点、裁剪内外点、恢复字形、逻辑行盒、命中、事件和读屏名。颜色门槛为每通道 `≤1 LSB`。

## 验证输入与证据

场景、字体及回放从 `task_cc9e9ccb/release-11fda1b/parent-matrix-r2` 归档原样复制。单帧 `to02-fixed-point.ron` 来自 `task_6bf6b1d8/to02-repro`。原始日志、报告、离屏帧和证据指纹位于主工作区 `tmp/docs-artifacts/canvas-text-overflow/task_a340fd41/`。

| 输入 | SHA-256 |
| --- | --- |
| `to02.mscene.ron` | `11776f727be87b0763201544ac2ad60eebc34724bacf73b6796b768e6631adda` |
| `MeTestLatin.ttf` | `bd27229d8b40749b6832e1d34bd9051c27c8f93b46f0a1eddf1487581f249a1d` |
| `MeTestCjk.ttf` | `081a6a05a9da1ffa3723742975088004e4be58667702191d309cec1ab941c455` |
| `to02.ron` | `202b43a4382f3ddfb8e9ef2317bbb33ba980795df34b5237ea5f290cf82280c0` |
| `to02-fixed-point.ron` | `27e7bcb21ca1842819b19a0c4a1cb531c58cb68eff017698353c7462286a1490` |

门禁校准使用 `11fda1b` 的原报告。Editor、Player 在 `320×180` 均为 `0 LSB`、退出 `0`，在 `640×360` 均为 `87 LSB`、退出 `1`。原固定点 `(102,114)` 为 `[168,168,169,255]`。回执存于 `baseline/`。

- 以冻结 `11fda1b` Editor 补跑 TO-01，两档各 6 组 V41 RON／BIN 对显式 `Legacy` 的完整 RGBA 对照差 `0 LSB`，报告中的布局、命中、语义与事件一致，每档各一次 `claim` 点击。六个原生进程与两次对账均退出 `0`。回执 SHA-256 依次为 `78aa4de17f5f287d78a577e3c25a205dbcae124d3194aab0925927e46053d585`、`c2b6ce9316273235df748e203b644d7b65277d4f24b08a9fe9cb323c8332a0c8`，位于 `baseline-history/`。同冻结 Player 的两档 TO-01 复用 `task_6bf6b1d8` 记录，最大通道差同为 `0 LSB`。
- 原字体 FreeType 参考栅格在 `20 px`、`40 px` 的固定点遮罩均为 `255`，相邻透明间隙均为 `0`，退出 `0`。产物为 `fixture-raster-reference.json`，它用于校核字体覆盖真值。

## 修复候选 Debug 定向实测

代码提交 `9160b691824c6e8522dd56ce132521bc390a206c`。复用主工作区共享 `target/`，Editor 和 Player 的单包 Debug 构建均退出 `0`。

| 宿主 | 分辨率 | TO-02 最大通道差 | 固定点 RGBA | 原生／门禁退出码 | TO-01 最大通道差／门禁退出码 |
| --- | --- | --- | --- | --- | --- |
| Editor Game | `320×180` | `0 LSB` | `[255,255,255,255]` | `0 / 0` | `0 LSB / 0` |
| Editor Game | `640×360` | `0 LSB` | `[255,255,255,255]` | `0 / 0` | `0 LSB / 0` |
| Player | `320×180` | `0 LSB` | `[255,255,255,255]` | `0 / 0` | `0 LSB / 0` |
| Player | `640×360` | `0 LSB` | `[255,255,255,255]` | `0 / 0` | `0 LSB / 0` |

- 两端 2× 原单帧入口均在 `(102,114)` 得到纯白，原生和门禁均退出 `0`。两份 `fixed-point/*/gate.json` 的 SHA-256 相同，为 `2066d7f9a29950a5a6751aa0bc05534b44311dba1d01f6d42aba4290ef37d12e`。
- 两端 `full/` 三帧均通过。Clip 的原 `(64,50)` 为 `[255,255,255,255]`，`(65,50)` 为 `[20,24,32,255]`。Ellipsis 只保留 `A` 和指定标记，原 `(64,50)` 回到背景。扩到宽 `40` 的首帧恢复 `B` 字形，标记消失。各帧逻辑行盒、命中、事件和语义与同宿主、同尺寸的归档报告逐项匹配，读屏名为 `A中B`。
- TO-01 每宿主每档 6 组完整 RGBA，共 24 组相等。两端的布局、链接分片、命中、语义和事件一致，每档各一次 `claim` 点击。`history/` 保留 12 个原生进程的退出码 `0` 与逐帧报告指纹。
- `summary.json` 汇总两端二进制、TO-02 门禁及 TO-01 回执的指纹，SHA-256 为 `502bda144ff838f5c4b465dc08945d1fc6e5e52a1c6681b56ca1bddf53871a9b`。原始 `frames.json`、离屏 PNG、日志及进程命令与回执同目录保存。

## 复跑命令

```powershell
$artifactRoot = 'G:/work/github/MEgine/tmp/docs-artifacts/canvas-text-overflow'
$proof = "$artifactRoot/task_a340fd41"
$archive = "$artifactRoot/task_cc9e9ccb/release-11fda1b/parent-matrix-r2"
cargo build --offline -q -p me-player --bin me-player --message-format=short
cargo build --offline -q -p me-editor --bin me-editor --message-format=short
& "$proof/replay-debug.ps1" -NativeHost player
& "$proof/replay-debug.ps1" -NativeHost editor
foreach ($hostName in 'player', 'editor') {
    foreach ($width in 320, 640) {
        $folder = "$hostName-$width"
        python -X utf8 -B scripts/verify-canvas-text-overflow-to02.py --report "$proof/full/$folder/frames.json" --baseline "$archive/to02/$folder/frames.json"
        $exe = Join-Path $env:CARGO_TARGET_DIR "debug/me-$hostName.exe"
        python -X utf8 -B scripts/verify-canvas-text-overflow-history.py "--$hostName" $exe --width $width --output "tmp/docs-artifacts/canvas-text-overflow/task_a340fd41/history/$folder"
    }
}
```

`replay-debug.ps1` 由本次取证保存，逐进程命令、二进制哈希和退出码在相邻 `native.json`。正式冻结的 Release Editor／Player 由 `task_a8b6fd97` 和 `task_cc9e9ccb` 在同一集成提交上复验。
