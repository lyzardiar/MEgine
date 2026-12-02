# Canvas 投影与描边验收夹具

以 `02f46e205` 固定的[系统规格](../../docs/designs/canvas-graphic-effects.md) §5～6 和 [UE](../../docs/designs/canvas-graphic-effects-ue.md) §4 为准。工程根包含 `assets/canvas-graphic-effects/`，复制工程时保留这段相对路径。资产和侧车成对复制，实例源使用固定 GUID。

## 夹具

- `manifest.json` 枚举场景、尺寸、像素、Scene ROI、负对照及测试压力输入。320×180 参考坐标按像素中心映射到 1280×720。两个落在滤波边缘的探针按 4× 像素中心的实际子像素位置计算各档真值。预算组固定 1280×720，使用原生像素坐标。新版 Inspector 回放使用 880×640 窗口和 200 px 栏宽。
- `LayerOrder`、`OutlineOff`、`RectClipped`、`LaterSibling` 对齐 UE 参考点。 `HalfAlpha` 使用透明清屏、独立红投影和严格的 Alpha 16/255 探针。 `OutsideSource` 与 `FullyClipped` 分别保留外扩效果和完全裁空。
- `Coverage` 与 `Coverage.spriteatlas.ron` 提供方纹理孔、软边、邻接品红切片、Sliced、Tiled、Filled、保比例、圆角、缺图和 O 字形。 `SoftCoverage` 包含覆盖差和分数参数。 `MaskShown`、`MaskHidden`、`MaskControl` 使用 RectMask2D → ScrollRect → UiMask 及有孔遮罩同图。隐藏输出与无效果隐藏对照做全帧零差。 `EmptyCoverage` 含 Filled 0%、空文本、组 Alpha 零和零参数。
- `HitEffects` 和 `HitControl` 共用两档的 `replays/Hit*.ron`，固定普通、效果外扩、CanvasGroup 下穿及零填充矩形的点击总数和布局。另由 Editor 探针对 `TextLink` 取字形命中和效果区命中，并写入两个对照的结果。
- `Inspector` 的稳定 ID 10～16 覆盖单 Image、单 Text、无图形、双图形、Canvas 外、非法已存值及零偏移。 `DualInstances` 的 ID 101 覆盖 `ui_shadow.offset`，201 覆盖 `ui_outline.width`。两实例均映射到 `prefabs/EffectsUnit.prefab.ron` 的源 ID 11。物化对照在隔离副本移去源 Prefab 和侧车，使用同一场景。 `Legacy.mscene.bin` 由预功能基线的 MSCENE30 写入器从相邻 RON 生成并实际往返解码。
- `BudgetOff/Default/Max` 各含 100 个图像和 100 个 64×32 文本节点，每个文本有 10 个 O。 `BudgetPressure` 的 15 个 640×640 完整覆盖宿主已超过样本上限，最后一个黄色宿主用于验证整组旁路及原图保留。 `BudgetPressureOff` 提供该宿主所在 ROI 的负对照。

## 命令

```powershell
python scripts/canvas-graphic-effects-fixture.py
python scripts/verify-canvas-graphic-effects.py --fixture-only
python scripts/verify-canvas-graphic-effects.py --self-test
python scripts/verify-canvas-graphic-effects.py --compare <captures.json> --candidate <完整候选SHA> --out <独立回执目录>
```

生成器使用 `--write` 刷新 RON、PNG 和侧车。当前冻结 BIN 继续由 `02f46e205` 的 `me_scene::save_scene_bin` 写入。对账需要 Python 和 Pillow，输出目录位于 `tmp/docs-artifacts/testing-batches/canvas-graphic-effects/`。成功退出 0，断言失败退出 1。自测用明确标为 synthetic 的图片和观测，正常对账拒收这类输入。

从仓库根目录运行以下命令抓取 Editor Scene／Game、输入与预算计数。输出目录须是证据根内的新目录。可加 `--case layer_order` 单独采集层序和 Scene ROI。

```powershell
& $editor --nographics --capture-canvas-graphic-effects $output
```

`editor-captures.json` 为每行记录隔离工程 `project`。Player 使用相同工程执行 `--project <工程> --scene <相对场景> --width <宽> --height <高> --frames 0 --headless-capture <PNG>`。其中图集组先烘焙到独立工程并记录实际绑定，Prefab 物化组独立移除源文件与侧车。输入组附带四个 Editor 检查点，Player 用同一工程中的 `replays/Hit*.ron` 执行 `--canvas-event-script`。

## 集成回执接口

Editor 和 Player 的捕获由固定 Release 候选执行，独立对账器读取 `captures.json`。

- `version: 1`，`candidate` 为完整 Git SHA。 `hosts.editor_game` 与 `hosts.player` 分别记录 `profile: "release"`、`sha256`、`adapter`、`backend` 和 `commands`，每条命令含原始 `argv` 与 `exit_code`。
- `frames` 以 `场景任务ID/宽x高` 为键，例如 `layer_order/320x180`。每行记录 `scene`、`frame`（固定为 0）以及 `editor_game` 和 `player` 的相对路径。 `layer_order` 额外记录 `editor_scene`、`selected` 与 `gizmos_off`。所有图像为 RGBA8，路径相对 `captures.json` 所在目录。Scene 以与 Game 对齐且辅助线关闭的投影取 `scene_roi`，Game 控制使用真实选中及 Gizmos 输入。
- `observations.hosts`、`inspector`、`invalid`、`transactions`、`input`、`effects`、`budget` 分别提供驱动实际获取的控件命中、撤销／重做、布局、模板和预算记录。运行自测后可在 `synthetic/positive.json` 查字段和单位。 `budget` 的时长用毫秒，内存用字节。计时不可用时 `gpu_p95_ms` 为 `null` 并给出 `gpu_unavailable_reason`。压力诊断计数按单目标采样窗口去重。
- 合成脚本按 CGE-UE-01～06 和 CGE-06 逐项登记，回执保留全帧、ROI、整数像素、Alpha 误差、超差像素数及截图指纹。固定候选尚未提供的观测仍需实跑。
