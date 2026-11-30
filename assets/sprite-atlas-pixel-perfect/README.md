# Sprite Atlas 与像素相机样例

从 Editor 的 Project 打开 `scenes/Main.mscene.ron`。相机以 320×180 渲染红青色条，再按 Game 的物理尺寸做整数放大。在 Play 中点击左上角的金色按钮会显示绿色标记。

- `Slicing.mscene.ron` 并排显示同一切片的世界 Sprite 和 Canvas Image，两者都使用 Tiled。
- `AtlasPages.mscene.ron` 用不同图集页交叠绘制三个 Sprite，便于核对 `0 → 1 → 0` 的页切换和排序。
- 选中 `Textures/Panel.png` 可在 Sprite Editor 编辑切片 `Panel`。选中 `Fixture.spriteatlas.ron` 可查看图集并执行 Pack。命令行等价入口是 `me-cli cook <project>`。

建议在临时项目中编辑和烘焙样例。从仓库根目录执行下列后台验收命令后，副本位于输出目录的 `project/`。

```powershell
target/release/me-editor.exe --nographics --verify-sprite-atlas-editor tmp/docs-artifacts/sprite-atlas-editor
target/release/me-player.exe --project tmp/docs-artifacts/sprite-atlas-editor/project --scene assets/sprite-atlas-pixel-perfect/scenes/Main.mscene.ron --width 1025 --height 769 --simulate-click '8,8' --headless-capture tmp/docs-artifacts/sprite-atlas-editor/player.png
```
