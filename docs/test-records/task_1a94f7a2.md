# task_1a94f7a2 · Canvas 拖放双分辨率夹具

## 交付

- `assets/canvas-drag-drop/scenes/Main.mscene.ron` 提供 16 个实体。规格 §4.1 列出了 17 个独立 ID，本场景把黑色正交相机并到 `#10 Root_Canvas`，省去独立 `#1`，保留其余稳定 ID、父子关系、绘制顺序与输入位置。场景 RON 使用当前基线的 schema 57，归档升版由程序单元覆盖。
- `assets/canvas-drag-drop/scripts/DragDropFixtureController.js` 在启用时注册 Canvas 键盘输入。`B` 切换模态，`D` 失活 Equip，`I` 禁用 Potion 的拖动，`W` 发出销毁 TempScroll 的夹具请求，`X` 建立禁用接收区补测场景。拖动终态经根脚本回显到 `#11 Echo_DragStatus`。
- `assets/canvas-drag-drop/repros/dd01..dd05-{720p,540p}.ron` 每个顶层条目对应一帧。DD-01 第 7 步在 Move 后追加一次滚轮重算，使 Equip 获得第二次 Over，保持 Potion 的 Drag 总数为 3。DD-05 竖拖后拉回起点，使横拖从 `n_y=0.50` 开始。
- `assets/canvas-drag-drop/repros/visual-truth.json` 记录逐步反馈、24 个双尺寸取样位置、RGBA 容差、终态计数，以及禁用、偏中心拾取、滚轮移走源槽、右键和失焦的独立补充回放。资产 SHA-256 为 `04BC7E0ED179DDE51E1099159737BC752E090295AC29EBCB653805B7834D5E4B`。

抓帧请在该步全部输入及布局刷新完成后取样。每条补充回放从新加载的场景开始，像素通道允许 ±3。状态色探针取在幽灵覆盖范围之外。DD-01 在 `(252,240)/(189,180)` 和 `(260,240)/(195,180)` 分别测新露出的幽灵边和相邻黑底。DD-02 的拒绝及禁用补测共享 `(812,216)/(609,162)`。DD-05 用四个边内探针检查遮罩逃逸，并在松手帧检查 Equip 复色及幽灵清场。计数顺序随 JSON 提供。DD-04 须在第 8 步采集 TempScroll 的起拖计数，第 9 步检查该实体已销毁。

## 本次快速检查

| 命令 | 结果 | 退出码 |
| --- | --- | --- |
| `python tmp/docs-artifacts/task_1a94f7a2/check-fixture.py` | 读取 Git 暂存区，核对 16 个稳定实体、5 对回放、5 对补充输入、24 对像素坐标、计数守恒、13 对文件及 GUID。坐标按 3/4 逐项整除，滚轮轴值保持一致。 | 0 |
| `node tmp/docs-artifacts/task_1a94f7a2/check-controller.mjs` | 模拟宿主检查输入注册、B/D/I/W/X 的调用和消费、终态回显。 | 0 |
| `npm run check:asset-meta` | 原生资产门禁检查 99 项，缺失、未跟踪、错误均为 0。场景、Raw 回放与真值的 sidecar 额外由暂存区脚本核对。 | 0 |
| `git diff --cached --check` | 暂存差异空白检查通过。 | 0 |
| 共享基线 `me-player.exe` 三次无头回放，随后 `python tmp/docs-artifacts/task_1a94f7a2/check-baseline.py` | DD-05 双尺寸共 20 个滚动几何检查点及 DD-02 / DD-05 共 7 个终帧静态像素通过。DD-05 竖向下移 20/15 px，归一化 Y 从 0.50 到 0.55 后回到 0.50。DD-02 模态切换通过。 | 0 |

共享基线 Player SHA-256 为 `812CBC31B17A05E668FA50E740D4BD66F1A90ED8ACD2ED53E443E90173EDF61D`。命令如下，分别使用 `dd05 / 720p / 1280 × 720`、`dd05 / 540p / 960 × 540`、`dd02 / 540p / 960 × 540`。日志、PNG 和临时校验脚本位于 `tmp/docs-artifacts/task_1a94f7a2/`。

```powershell
$player = 'G:/work/github/MEgine/target/release/me-player.exe'
$out = 'tmp/docs-artifacts/task_1a94f7a2'
$case, $size, $width, $height = 'dd05', '720p', 1280, 720
& $player --project . --scene assets/canvas-drag-drop/scenes/Main.mscene.ron --width $width --height $height --frames 0 --canvas-event-script "assets/canvas-drag-drop/repros/$case-$size.ron" --headless-capture "$out/baseline-$case-$size.png" *> "$out/baseline-$case-$size.log"
```

## 待批次验证与已知缺项

- **DD-04.9 物理销毁**。现有宿主无脚本实体销毁入口。共享基线使用下方最小回放复现，进程退出 0，输出 `Fixture:DespawnRequested(#103)`，`#103` 仍在场景中。交由程序单 `task_1bff877e` 和冻结验证单 `task_d4f324bc` 在 Editor 和 Player 共用无头驱动中消费该夹具请求。当帧按稳定 ID 销毁 `#103`，刷新输入，再采集 `Bag.Exit → DragAbort(<despawned>)` 与抑制状态。第 10、11 步验证残余移动与松键被吞。完整复现使用两份 `dd04-*.ron`，保留实际销毁断言。
- 冻结候选需提供含拖放归档、输入、脚本路由及上述夹具销毁能力的 Windows Release Editor / Player。按 UE §4.2 执行，Player 使用 `--frames 0`。拖放态颜色和幽灵、运行时计数、归档兼容、Stop 恢复以及双端双尺寸 Trace 对账均待首次冻结批次验证。共享基线冒烟只覆盖上表所列几何和静态像素。

```powershell
Set-Content -Encoding ascii "$out/w-only.ron" '[Key(W)]'
& $player --project . --scene assets/canvas-drag-drop/scenes/Main.mscene.ron --width 960 --height 540 --frames 0 --canvas-event-script "$out/w-only.ron" --headless-capture "$out/baseline-w-540p.png" *> "$out/baseline-w-540p.log"
Select-String -Path "$out/baseline-w-540p.log" -Pattern 'Fixture:DespawnRequested|drag-abort'
```
