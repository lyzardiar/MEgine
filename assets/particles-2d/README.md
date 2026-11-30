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

## 真实跨块瓦片与粒子受光矩阵

从已集成粒子 Lit 渲染和场景持久化的干净候选运行。两个程序使用相同的 `MENGINE_BUILD_ID`，示例以候选 SHA 为构建标识。

```powershell
$env:MENGINE_BUILD_ID = (git rev-parse HEAD).Trim()
cargo build --locked -p me-editor -p me-player --message-format=short
python assets/particles-2d/verify-lighting-matrix.py --editor target/debug/me-editor.exe --player target/debug/me-player.exe
```

| 场景或操作 | 固定真值 |
| --- | --- |
| `Mixed`、`MixedLegacyDefault` | F1 重叠区域 RGBA `[188,188,137,255]`。后者开启强度 0.5 的全局光，两个省略 `light_mode` 的发射器保持默认 Unlit，整帧与旧 Mixed 一致。 |
| `MixedLit`、`MixedLitSwapped` | F1 的红 TileAsset、蓝 Alpha、绿 Sprite、红 Additive 在线性空间按两组顺序混合。分别为 `[152,188,99,255]` 和 `[177,71,137,255]`。两种采样色在 ±1 容差下分别识别 24 种画家顺序中对应的一种。 |
| `SeamParticles` | F1 保留 `TilemapSeam` 的两个 SolidCell 与点光，用 0.25 Alpha 黑底直接采样。明区 RGB 光照乘数为 1，阴影和只过滤点光的层为 0.25，所有目标光都被过滤的层为 0，显式 Unlit 为 1。Alpha 粒子的目标 Alpha 为 159±1，Additive 保持 64±1。 |
| `TilemapSeam` 与编辑派生场景 | F0 在同一 Editor 文档内，通过 `PatchTileCells` 删除 (0,0)，撤销恢复，再关闭点光阴影。检查两个跨块格、同一实体上的轮廓版本与四个顶点。右侧阴影从灰 137 变为白 255，左侧保持灰 137，撤销恢复整帧，关闭阴影后两侧均为白 255。 |

像素真值由 `verify-lighting-matrix.py` 内的线性混合公式和几何取样点定义。每个样点及其约定邻域按 RGBA 每通道 ±1 比较。Player 对 Editor 保存的删格、恢复和无阴影场景逐一回放，脚本记录五组 Editor 保存重开前后整帧的差异。

`--fixture-only` 检查 RON 固定字段、真实纹理的源像素、资产与侧车 GUID 配对及公式区分力。完整运行默认仅保留 `tmp/docs-artifacts/testing-batches/task_6e002b77/<run>/summary.json`，记录候选、程序哈希、命令与退出码、真值、双端采样与差异、轮廓与后台验收边界。`--keep-captures` 可临时保留诊断抓帧。原生桌面窗口操作、人工视觉走查和其他 GPU 后端属于另行验收范围。
