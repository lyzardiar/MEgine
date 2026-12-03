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
