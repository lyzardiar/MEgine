# task_ac4fd380 开放边缘碰撞体视觉走查

**视觉验收通过。** 复用 QA 冻结的 `3bc2289` Editor，320 px 和 200 px 两档均通过文字裁切、端点辨识、首错定位、工具只读和开放轮廓检查。上一版 `994810d` 的失败结论和原始复现保留于本文件的历史提交 `9697ebbacabfe05790354df0320774a7d86ae1be`。

## 规格与冻结证据

对照 [Round 3 EC-07](../designs/edge-collider-2d-round3.md#5-共用输入与独立真值)、[UE 离屏核对](../designs/edge-collider-2d-ue.md#ec-07-离屏核对)和 [SVG 图例](../images/edge-collider-2d-ue.svg)。使用 [QA 定向复验](task_75a7cf26.md) 提交 `2109e0bb6a4ce9a09c3dda7f9da0058a2a85c856` 的冻结候选 `3bc2289694d9a676a1a6208f43db2b8a357e6ca5`，Windows x64 MSVC Release、默认 features。构建工作树 `929a94d78c7582ce196b7d048ac5737f54a9b1fa` 与候选的文件差异只有 QA 记录。以下 SHA-256 均在 3bc2289 视觉走查时复算，并与双端回执中的可执行文件指纹核对。

| 冻结文件（`G:/work/github/MEgine/tmp/shared-release-candidates/3bc2289/`） | SHA-256 |
| --- | --- |
| `candidate.json` | `fc677e58889577073ef417edc4ce2c0fc0a15209f7a92b906046646ee7994631` |
| `me-editor.exe` | `8e3e325a31c59fe22a00f295c040271de54292c46e181c2c9bdbb14a497edabe` |
| `me-player.exe` | `cef9a43e294df90156f0181d0fd41fb34c95b4f29bc782ab007d8d66f2d180af` |

原帧根目录为 `G:/work/github/MEgine/tmp/docs-artifacts/task_75a7cf26/`。以下目录分别对应 320 px（1280 × 720 画布）和 200 px（880 × 640 画布），栏宽来自回放实际测量的 `InspectorBody`。

| 用例 | 320 px 原帧目录 | 200 px 原帧目录 |
| --- | --- | --- |
| EC-07 | `EC-07/run-e9c3ec9e/editor/EC-07-wide/` | `EC-07/run-e9c3ec9e/editor/EC-07-200px/` |
| EC-08 | `EC-08/run-cd946ceb/editor/EC-08.play-stop-wide/` | `EC-08/run-cd946ceb/editor/EC-08.play-stop-200px/` |

两组运行目录下的 `edge-collider-2d-receipt.json` 与 `editor/editor-edge-author-receipt.json` 均按 QA 记录核对 SHA-256。EC-07 作者回执为 `6f74ee5ba01bd08ab002c82a3d5a05e5251c06822235a20c8f2865c0a0ec1e00`，EC-08 为 `4a8b6f75c29f9ee3d194cac149311994f9a01e4e136111da7ab9544a58e5d73c`。

EC-07 总回执 SHA-256 为 `8467bd93cd77893c2851b1c09b472cc261add0cfeb0796e917e77f5c0703ec91`，EC-08 总回执为 `95bb239af47c482af4c45fd1adb8ea0f81a84ace55033e89b1311c3ebd34708b`。两档作者回放夹具 BLAKE3 为 `edge`：`15185ec9dfcf4d973ce825100444f9793317cc9539b21b3ff96289f68443c3d8`，`u-open`：`842834118e9ccd3a50c0aad52dd27b5cb7ed89d745cc887a11101f3ead7714b2`。其余夹具见作者回执。

## 逐项判定

| 核对项 | 320 px 实测 | 200 px 实测 | 对应原帧（两档同名） |
| --- | --- | --- | --- |
| 文字裁切与布局 | **通过**。空闲 `Edit Vertices`、启用 `Editing Vertices` 和 `Vertices 3 / 64` 完整，按钮与计数同排。错误及修复提示位于通用字段之前。 | **通过**。按钮标签完整可点，计数换到下方。回放核对至少 24 px 逻辑按钮高度、左边距 12 px 和错误文字右边界。短段、修复、回滚各占一行。退化长句换行，`drag unavailable` 和 `Check Transform scale` 均保留。 | EC-07 `idle.png`、`normal.png`、`invalid-release.png`、`degenerate.png` |
| 手柄辨识与命中 | **通过**。首点 #0 空心上三角、中间 #1 空心圆、末点 #2 空心方形。悬停保留底形并加角标，拖动时首点有实心核心和连续外环，插入为带加号的小菱形。指针命中顶点 0、2 和末段中点索引 1。 | **通过**。两端形状及编号同样可辨，悬停、拖动和插入标记保留。命中索引与 320 px 一致。 | EC-07 `endpoint-0-hover.png`、`endpoint-2-hover.png`、`move-last.png`、`insert-hover.png`、`insert-last-segment.png` |
| 非法释放与首错定位 | **通过**。Inspector 显示 `! Segment #0 is too short`、`Move #0 or #1 apart`、`Move reverted`。Scene 的 `! E0` 和红色虚线定位回滚后的 #0 → #1，描边起点 x = 402.00 px。 | **通过**。同一首错和修复动作可读。描边起点 x = 268.67 px。两档均与恢复的首点投影对齐，#1 → #2 保持正常轮廓。草稿清除，点序恢复为 `H'`，历史及脏标记保持 `1/0/false`。 | EC-07 `invalid-draft.png`、`invalid-release.png` |
| 退化映射 | **通过**。X 尺度为 0 时显示原因和缩放指引，Scene 编辑手柄消失。 | **通过**。换行后原因与指引仍完整，回执无投影手柄或命中。 | EC-07 `degenerate.png` |
| Play／暂停只读 | **通过**。禁用的顶点工具旁显示 `Play · Read only` 或 `Paused · Read only`。Scene 保留中性细线和首末空心标记，清除编辑手柄与草稿。 | **通过**。两种状态均有实际帧，回放分别验证中点点击无命中且不改变组件。两档 Stop 均恢复进入 Play 前的点序、Undo／Redo 和脏标记 `1/0/false`。 | EC-08 `play-locked.png`、`paused-locked.png`、`stop-restored.png` |
| 开放轮廓 | **通过**。U 形只有三条相邻边和三个插入手柄。末首之间无连线、无填充、无插入热点。 | **通过**。同为三条边。跨开口移动与点击均无工具命中或指针捕获，四点顺序和状态 `0/0/false` 保持。两档共线的三点 H 另用 Scene 树确认恰有两条边。 | EC-07 `u-open.png`、`u-gap-hover.png`、`u-gap-click.png`、`normal.png` |

两档作者回放的历史一致，以下用 `Undo/Redo/脏标记` 表示。拖动 #0 至 `(-0.5,0)` 和 `(-1,0)` 期间始终为 `0/0/false`。合法释放后为 `1/0/true`，Undo／Redo 为 `0/1/true → 1/0/true`。末段插入 `(3,0)` 后为 `2/0/true → 1/1/true → 2/0/true`。删除末点 `(4,0)` 后为 `3/0/true → 2/1/true → 3/0/true`。两点拒删，64 点无插入手柄。Esc、失焦、换选、切场景、外部修改、Undo、Redo 与进入 Play 均取消草稿，迟到释放无新增事务。恢复点序按 EC-07 的 `1e-4` 坐标容差核对。

## 校验与复现

- 3bc2289 视觉复核退出 **0**。核对 3 份冻结文件与 4 份回执指纹、38 张原帧解码及尺寸、两档命中和状态数据，并逐像素确认非法释放后红色虚线落在恢复的第一段。每档选取一份原像素区域拼图进行视觉抽查，文字与栏宽结合原帧识别、UI 节点边界和回执复核。
- 复用 QA 在同一候选取得的实际运行结果。EC-07 Editor 两档各 **49/49**，EC-08 Editor 两档各 **9/9**。两次验收总退出码为 **0**，EC-08 的 Player 退出 **0**。本次走查只使用冻结产物，未触发编译或重新运行验收宿主。更早候选的全量物理结果见 [共享验收](task_4e74c75e.md)。
- 原视觉走查的核验脚本和拼图归档路径为 `G:/work/github/MEgine/tmp/docs-artifacts/task_ac4fd380/review-3bc2289/`，文件为 `check.py`、`read-inspector.ps1`、`wide.jpg` 和 `200px.jpg`。此次视觉走查范围内无失败或待补验项。

在任务工作树根目录执行以下命令，可使用原冻结二进制重新生成无头证据。宿主要求输出位于 `tmp/docs-artifacts/edge-collider-2d/` 下。

```powershell
$edgeCandidate = 'G:/work/github/MEgine/tmp/shared-release-candidates/3bc2289'
foreach ($edgeCase in 'EC-07', 'EC-08') {
    python scripts/verify-edge-collider-2d.py --editor "$edgeCandidate/me-editor.exe" --player "$edgeCandidate/me-player.exe" --candidate "$edgeCandidate/candidate.json" --case $edgeCase --output "tmp/docs-artifacts/edge-collider-2d/task_ac4fd380/$edgeCase"
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
}
```

## 提交门禁

本轮同步主线 `002052ab7a0ed4f70c94a6ac4e023b341a42c0b4`，确认包含 `task_d3f30351` 的修复合入 `f81a03e`。`crates/me-editor/src/scene_ops.rs` 为 996 行，低于 1000 行硬上限。`python scripts/check-arch.py` 退出 0，覆盖 26 个 crate，0 错误，49 条软告警。

本轮从 Git 对象 `56ffe5f9cc12a51422aaaa990b546382f9e71e40` 恢复上轮暂存走查记录。冻结文件和 QA 原帧共享目录当前未找到，表内判定和指纹沿用上轮已完成的原帧复核及 QA 回执。本轮补验范围为记录完整性和提交门禁。
