# task_df4c06b5 · Canvas 虚拟列表确定性场景与行模板

## 变更范围

- `assets/canvas-virtual-list/meproject.ron`、`scenes/Main.mscene.ron`、`prefabs/VirtualRowItem.prefab.ron`，以及场景与 Prefab 各自的 `.meta`。启动路径与两个 GUID 按规格 §4.1 固定。隔离工程按同仓 Canvas Platformer 夹具的方式布置，将清单放在临时工程根，场景等资产保留 `assets/canvas-virtual-list/` 前缀。
- `Scroll_Root` 以 `(60,120)` 为视口左上角，净尺寸为 `500×300`，初始 `0` 行，行高 `50`、间距 `10`，无内边距，`overscan_rows=1`、`max_pool_extra=4`。`RowTemplate` 是 `Viewport` 的同级节点，以 Prefab GUID 绑定三节点原型，根仅覆盖作者名称和默认显隐。视口遮罩无边距和柔边，状态文字及行标签不参与射线检测。
- 控制按钮采用 `140×40` 热区，中心与逐帧脚本对齐。行按钮使用规格热区 `[350,10,140,30]`，回放点 `(480,150+60k)` 落在热区内。青色哨兵绘制于列表下层，正常、悬停、按压和焦点状态使用相同颜色乘数。行模板以钴蓝为预览色，绑定时按行键应用钴蓝、琥珀或 `row_9999` 纯绿。

## 程序单对接

`Root_Canvas` 和 `Scroll_Root` 预留相同的 `VirtualListHarness.js` 路径及 GUID。两个槽都提供实体字段 `listEntity=30`、`statusEntity=11`。`Root_Canvas` 的 `controlsOnly=true`，通过 `onCanvasAction(ctx, action, source, count)` 接收 `set0`、`set3`、`set10k`、`jumpMid`、`jumpTop`、`jumpBottom`、`reverse`、`reorder3`、`guardClick`。`Scroll_Root` 的 `controlsOnly=false`，承接列表初始化、步号注入及行级钩子。脚本、脚本侧车和回放由 `task_62f34ec1` 对接。

## 本次验证

- `npm.cmd run check:asset-meta` 退出码 0，检查暂存索引中的 100 项受支持资产，缺失、未暂存配对项及错误均为 0。独立数据检查也覆盖了场景侧车及其固定 GUID。
- `python tmp/docs-artifacts/task_df4c06b5/verify-fixture.py` 退出码 0。读取暂存区资产，核对序列化字段、标识、源实例绑定、遮罩、按钮热区及双分辨率 F19 几何。`row_9999` 的理论像素框分别为 `[60,370,500,50]` 与 `[48,296,400,40]`，末行底边分别为 `420` 与 `336`。每档绿、黑、青三个探针分别位于末行内、视口外边界、哨兵内。结果在 `tmp/docs-artifacts/task_df4c06b5/fixture-check.log`。
- 本机 Release Player 执行 `me-player --project tmp/docs-artifacts/task_df4c06b5/project --nographics --out <输出目录> --width <宽> --height <高> --frames 0`。仅复制提交资产时退出码 1，脚本预检报告缺少 `VirtualListHarness.js`。在临时工程补同 GUID 的 `export default {};` 空替身后，`1280×720` 和 `1024×768` 两次均退出 0。两档 F00 的视口内与边界探针均为 `[0,0,0,255]`，哨兵为 `[0,255,255,255]`。记录位于 `tmp/docs-artifacts/task_df4c06b5/player-load*.log` 与 `f00-pixels.log`，替身和抓帧仅用于本地冒烟。
- `git diff --cached --check` 退出码 0。

## 待共享候选验证

`task_eb874c17` 集成运行态与正式脚本后，使用带指纹的 Editor 和 Player Release 候选完成双分辨率 F00～F27 回放。F19 末行实际着色、视口外裁切、哨兵命中和万行复用上限均以该批次运行结果为准。本单的本机 Player 只覆盖场景读入及空态像素。
