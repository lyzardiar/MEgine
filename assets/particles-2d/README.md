# 2D 粒子离屏验收夹具

从仓库根目录使用同一集成候选的两个可执行文件。脚本使用 Python 和 Pillow。

```powershell
python assets/particles-2d/verify.py --editor target/release/me-editor.exe --player target/release/me-player.exe
```

输出默认放在 `tmp/docs-artifacts/testing-batches/particles-2d/<run>/`。Editor 通过生产场景入口逐个保存并重开 `editor/project/` 中的夹具。Player 读取同一批已保存场景。`binaries.json` 记录版本和 SHA-256，`comparison.json` 记录适配器、场景 SHA-256、固定步数、seed、计数、取样与像素差异统计。每端的 PNG 和日志留在本次输出目录。单独执行 Editor 可用 `--nographics --verify-particles-2d tmp/docs-artifacts/particles-2d-editor`。输出目录内需要有一个可新建的 `project/`。

| 场景 | 验收内容 |
| --- | --- |
| Main | F0/1/2/3/4/5/6/10 生命周期、容量、存活序号、像素覆盖和 ZeroProbe。Scene 预览、Scrub、Edit Game 隔离、Play 暂停单步、Stop 和同种子重放。 |
| Seed8 | 只替换 SeedProbe 的 seed，检查 F1 像素位置和 F5 到期。 |
| Blend、BlendSwapped | 比较 Alpha、Additive 和左组交换前后顺序的纯色样本。 |
| Mixed | Real Red TileAsset, Alpha particle, Green Sprite and Additive particle overlap one cell. Uses the existing tilemap-grid assets, copied by the Editor verifier. |
| Transparent | 透明黑底 Alpha 为 0.25，Additive 绘制后 Alpha 仍为 0.25。 |
| Sort | 同一发射器内两颗重叠粒子按年龄改变颜色，比较 OldestFirst 与 YoungestFirst。 |
| Space | 双端取 F1。Editor F1 后移动共同父级 +3，再取 F2，并按出生序号断言 Local 成员跟随、World 存量保留及两组新生位置。 |

脚本默认调用 Editor `--verify-canvas-editor`，走既有 Canvas 和旧 3D JSON Calibration 场景的生产路径。仅回跑粒子时传 `--skip-legacy`。

## 供瓦片混排夹具复用

从 `contract.json` 读取 `camera`、`mixing` 和 `tolerance`。`Blend.mscene.ron` 的 `MainCamera`、`LeftGreen`、`RightGreen` 提供作者数据模板，混排场景使用自己的实体 ID 和场景侧车。以 `Default` 层、层内序 0/1、Z=0 作为起点，用线性半透明绿色粒子覆盖相同位置的绘制项。记录源顺序后用 `verify.py` 的 `assert_order(actual, expected)` 对照期望画家顺序。`world_to_pixel(x, y)` 与 `assert_pixel(image, point, expected)` 共用 320×180 的投影与 ±1 通道容差。现成的红底对照值在 `mixing.alpha_rgba`、`mixing.swapped_rgba` 和 `mixing.additive_rgba`。
