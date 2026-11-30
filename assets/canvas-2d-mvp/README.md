# Canvas 2D MVP

蓝灰棋盘、琥珀木箱、青蓝守卫和金色盾徽均为此样例绘制。场景使用正交相机和屏幕空间 Canvas。点击底部的 **Swap Crate Order**，左上角计数增加一次，木箱在 `Gameplay` 层的排序在 `1` 与 `10` 之间切换。金色盾徽位于 `Foreground` 层。

在编辑器中用 **File > Open Sample Scene > Canvas 2D MVP** 打开样例，也可以从 Project 面板打开 `assets/canvas-2d-mvp/scenes/Main.mscene.ron`。

后台验证编辑器创建、保存重开和 Play／Stop 时，在仓库根目录执行 `cargo run --locked --release -p me-editor -- --nographics --verify-canvas-editor tmp/docs-artifacts/testing-batches/v2-batch-6/canvas-2d-mvp/editor`。验收会复制样例到输出目录中的测试工程，保存操作写入该副本。

在仓库根目录运行下列 PowerShell 命令。省略 `--headless-capture` 可启动独立窗口。

```powershell
cargo build --locked --release -p me-player
$player = '.\target\release\me-player.exe'
$scene = 'assets/canvas-2d-mvp/scenes/Main.mscene.ron'
$out = 'tmp/docs-artifacts/testing-batches/v2-batch-6/canvas-2d-mvp'
& $player --project . --scene $scene --width 1280 --height 720 --headless-capture "$out/1280x720-initial.png"
& $player --project . --scene $scene --width 1280 --height 720 --simulate-click '640,666' --headless-capture "$out/1280x720-once.png"
& $player --project . --scene $scene --width 1024 --height 768 --headless-capture "$out/1024x768-initial.png"
& $player --project . --scene $scene --width 1024 --height 768 --simulate-click '512,718' --headless-capture "$out/1024x768-once.png"
```

`--simulate-click` 使用从窗口左上角起算的物理像素。对比 `1280×720` 的 `(625, 367)` 或 `1024×768` 的 `(496, 391)`，点击前应为青蓝色，点击后应为琥珀色。左上角状态应从 `Clicks: 0 | Crate Order: 1 (Behind)` 更新为 `Clicks: 1 | Crate Order: 10 (Front)`。
