# task_22bf8fcd · 等距 Tilemap 小窗笔刷与高立面取证

## 变更和验证范围

- `crates/me-editor/src/tile_brush_toolbar.rs` 将 Scene 笔刷条的折叠阈值设为 480 逻辑 px，行和弹出菜单使用同一判定。
- `crates/me-editor/src/headless_canvas/tilemap/topologies/ui.rs` 根据固定窗口与侧栏配置断言 Scene 笔刷条的实际状态。小窗验菜单切换，正常栏验平铺按钮。选择 Paint 后第一次指针按下必须捕获笔刷，释放只提交目标格与一条事务。
- `crates/me-editor/src/headless_canvas/tilemap/topologies.rs` 和 `crates/me-editor/src/headless_canvas/tilemap/topologies/tall_brush.rs` 增加 GT-09 定向探针。用夹具的 32 × 32 不透明 Amber 瓦片，在空 `StrokeLayer` 上对照空场、预览和提交原帧，检查 Paint 底边和顶部虚线，以及 Erase 预览与擦除提交的整柱像素一致性。

## 基线

上游 `task_dd037697` 在冻结候选 `9b60022` 上记录的失败原帧仍在 `G:/work/github/MEgine/tmp/docs-artifacts/testing-batches/tilemap-topologies/task_a866d6c9/9b60022/ui/events/ui-880x640/stroke.png`，SHA-256 `ab3afe968c09ede557822c839f52d4bd45faeeff0b6108a02103307444377ba5`。沿用其 880 × 640 窗口与双 200 px 侧栏条件。旧探针按 420 px 生产阈值决定预期，未捕获平铺回归。

## 定向复现

在任务工作树运行，`$run` 指向主工作区 `tmp/docs-artifacts/` 下的新目录。

```powershell
$fixture = (Resolve-Path assets/tilemap-topologies).Path
cargo run -q -p me-editor -- --nographics --verify-tilemap-topologies "$run/tall-brush" --tilemap-topologies-fixture $fixture --tilemap-topologies-probe tall-brush
$editor = Join-Path $env:CARGO_TARGET_DIR 'debug/me-editor.exe'
& $editor --nographics --verify-tilemap-topologies "$run/ui" --tilemap-topologies-fixture $fixture --tilemap-topologies-probe ui
python scripts/check-arch.py
git diff --cached --check
```

## 实测结果

主工作区证据目录 `tmp/docs-artifacts/testing-batches/tilemap-topologies/task_22bf8fcd/r3/`。两条探针使用同一 Debug Editor，SHA-256 `c0e6a42959926b59eda163413bc40d1663f3ff516ced5e41a15d6ad1a560b9d6`。

| 命令 | 退出码 | 实际结果与相对证据路径 |
| --- | --- | --- |
| `--tilemap-topologies-probe tall-brush` | `0` | 1024 × 720 原帧中，Paint 底边对齐地面底边，顶部检测到 8 次虚线与间隔切换。Erase 悬停时瓦片数据和历史完整，整柱内部 2,916 px 与提交擦除后的像素完全一致。原帧 `tall-brush/events/tall-brush/{paint-preview,erase-preview}.png`，同目录留存空场和提交后对照。报告 `tall-brush/isometric-report.json` SHA-256 `289abad3dfd4562f711e7f498270945312bcfd241a13a4310b36760987e02e2d`。 |
| `--tilemap-topologies-probe ui` | `0` | 6 个子用例通过。880 × 640、双 200 px 侧栏时 Scene 笔刷行 472 px，显示 `Tile Brush ▾`。打开后四项可命中，实点 Erase 和 Paint 均切换工具并收起菜单，首次按下开始绘制 `(-1,-1)`。1600 × 900、双 320 px 侧栏时 Scene 笔刷行 952 px，平铺按钮可用，首次按下也落笔。原帧 `ui/events/ui-880x640/{layer,brush-menu,brush-first-stroke}.png` 和 `ui/events/ui-normal-1600x900/brush-first-stroke.png`。报告 `ui/isometric-report.json` SHA-256 `eb428b8078b201b39daa8ee62c12c00327ef025c4646218d4fe911b37fc4fa38`。 |
| `python scripts/check-arch.py` | `0` | 检查 25 个包，40 条既有文件行数警告，变更文件均低于 600 行。 |
| `git diff --cached --check` | `0` | 暂存差异通过空白检查，`docs/` 暂存区仅包含本单记录。 |

GT-09 原帧 SHA-256，`paint-preview.png` 为 `fa0761818bc8e8c98281113bc5035b62a08c9d55afba8e7e57cff24a68830b19`，`erase-preview.png` 为 `36332daa2585189518da52789b1c8749ae107d2369adc8cb030e71cc097227b9`。

中间结果保存在同任务目录。`r1/ui.log` 的探针编译退出 `101`，已修正引用类型。`r2/tall-brush.log` 的首版像素断言退出 `1`，逐行统计确认相邻抗锯齿像素行遮住了合并统计中的虚线间隔，改为逐扫描行判断后复测通过。

## 待批次验证

冻结 Release 的跨端像素、矩形 26 项和 SlopeBall 沿用上游记录。下一个集成候选复跑本单 UI 与高立面探针供视觉签收，并按该批次实际变更确定跨端回归范围。小窗回放使用 1.0 DPI 和固定停靠结构，多屏 DPI 拖窗属于既有批次验证范围。
