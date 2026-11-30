# Lighting 2D MVP

固定场景使用正交相机、全局环境光和一盏带硬阴影的点光。绿色 HUD 用屏幕像素定位，在像素相机黑边上仍保持原色。取样坐标与容差见[技术规格 §5](../../docs/designs/lighting-2d.md#5-双端后台夹具复现命令与像素级验收标准)。

- `Textures/lighting_sheet.png` 是原创 32×16 RGBA 图。左半幅为白色 `WhiteTile`（ID 1，四边 Border 均为 4 px），右半幅为 `CutoutCross`（ID 2，中心 8×8 为青色，外围透明）。两张切片共用 sRGB、Nearest 和 16 PPU。
- `Atlases/LightingMvp.spriteatlas.ron` 依据源图 GUID 与切片 ID 收录上述两张切片，烘焙页由 CLI 生成。
- `scenes/Main.mscene.ron` 使用场景版本 6。可在 Editor 中打开 `Main` 查看 MainCamera、GlobalAmbient、TorchPoint、WallCaster、排序层徽章和 HUD。

在包含光照实现的候选仓库根目录执行。Python 需要 Pillow。

```powershell
cargo build --locked --release -p me-editor -p me-player -p me-cli
$batch6 = 'G:/work/github/MEgine/tmp/docs-artifacts/testing-batches/canvas-render-modes'
python scripts/verify-lighting-2d.py --bin target/release `
    --reference-player "$batch6/bin-c85a764/me-player.exe" `
    --reference-manifest "$batch6/run-20261130-064431-316240/integration.json"
```

脚本在 `tmp/docs-artifacts/testing-batches/lighting-2d/<run>/` 调用 Release Editor 的 `--nographics --verify-lighting-2d`，从正式保存出口取得六个派生场景。随后调用 Player 的常规 `--project`、`--scene` 和 `--headless-capture` 流程，校验 320×180 固定取样、源图与图集页的绑定、整数放大、黑边和绿色 HUD。旧 Canvas、图集、像素相机和 3D 由同机的批次 6 Player 与候选 Player 对照。命令、退出码、SHA-256 和差异指标保存在 `verification.json`。

可在无缓存的项目副本上单独抓取 320×180 主场景。将 `$project` 指向本轮 `editor/project` 后再次执行 `me-cli cook` 并抓图可检查图集页。

```powershell
$project = (Get-Location).Path
$out = 'tmp/docs-artifacts/testing-batches/lighting-2d/manual'
New-Item -ItemType Directory -Force $out | Out-Null
.\target\release\me-player.exe --project $project --scene assets/lighting-2d-mvp/scenes/Main.mscene.ron --width 320 --height 180 --headless-capture "$out/Main.png"
```
