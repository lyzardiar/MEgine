# subtask_041661bc 一维混合树固定夹具

按 `9cafe494` 的 BT1-04／05 提供 `assets/animator-blend-tree-1d/` 下的四组场景和 Controller。基础场景共用于权重与退出。`MissingTracks` 仅将 C 换成省略 `ImageFrame`、`ImageOpacity` 的副本。`Interrupt` 的 Return 为 0.0625 s 线性混合。`InvalidTree` 的 B、C 阈值同为 0，原 `motion_2d` 显式引用 A，可用 A0、slice 1、Opacity 0.25 区分默认参数下的回退与合法树输出。

四场景沿用相同槽位。动画槽 1 为 `BlendSprite`（实体 510），槽 2 为 `BlendImage`（实体 520），Canvas 作者基准为 slice 4、Opacity 1、锚定位置 `(0, 0)`。事件槽 0 路由到 `PlayerHost`（实体 501），其脚本槽 1 安装 `Scripts/BlendTreeEvents.js`，含 11 个具名处理函数。

下表路径相对 `assets/animator-blend-tree-1d/`，每行均有同名 `.meta`。

| 资产 | GUID |
| --- | --- |
| `scenes/BlendTree.mscene.ron` | `875b82a1-63c3-574c-8857-6fbfe7852ee4` |
| `scenes/MissingTracks.mscene.ron` | `921fe95e-5987-5422-981a-602643c058b7` |
| `scenes/Interrupt.mscene.ron` | `6648bf2b-ed24-5a43-a9f2-18a87e04fb83` |
| `scenes/InvalidTree.mscene.ron` | `a4e5f021-3f2b-561f-b3ff-8e37609ffa16` |
| `Animations/BlendTree.controller.ron` | `c0b5598d-e05e-5351-adbe-d2d157c38153` |
| `Animations/MissingTracks.controller.ron` | `da8456d5-141a-578c-9119-9dd84c449286` |
| `Animations/Interrupt.controller.ron` | `18308592-f1d8-5bce-89a0-5ece7df5d874` |
| `Animations/InvalidTree.controller.ron` | `e8c847e0-2f7d-585c-b696-cf56077f70f2` |
| `Animations/A.anim2d.ron` | `6e3b6d76-6632-5ef0-b9ae-1358a9b0706e` |
| `Animations/B.anim2d.ron` | `9bb7e2d9-3add-51c1-a062-9de5ea2526e7` |
| `Animations/C.anim2d.ron` | `72ce3be8-5b93-5989-b115-81779b238a21` |
| `Animations/C-MissingTracks.anim2d.ron` | `2b1fcf20-9ddb-51e6-9590-c5d0f41bc0b8` |
| `Animations/D.anim2d.ron` | `c0b15178-c716-5364-93aa-07be8ad389a1` |
| `BlendTree.spriteatlas.ron` | `be34fae2-3488-503f-afa8-194d68c0082e` |
| `Textures/BlendTreeFrames.png` | `99b042cf-3839-514e-874d-317d874fb1b8` |
| `Scripts/BlendTreeEvents.js` | `ed4ef53b-19cd-5254-93f6-7875bc4ad74f` |

## 本次快速检查

- `npm run check:asset-meta` 退出 0。门禁纳入 78 项，缺失、未跟踪和错误均为 0。原始摘要在 `tmp/docs-artifacts/subtask_041661bc/asset-meta.log`。
- `python tmp/docs-artifacts/subtask_041661bc/verify-fixture.py` 退出 0。补充核对 16 对资产、30 份 RON 文本、4 组场景与 Controller、5 个片段、4 张切片和 11 个事件名。覆盖时长、阈值、位置关键帧、Opacity、帧引用、事件标记、变体和 GUID 闭合。Node 模块导入后逐一调用 11 个处理函数，退出 0。结果在 `tmp/docs-artifacts/subtask_041661bc/fixture-static.log`，SHA-256 为 `04ad42df6b369cd75d115485784653d845968d6c5a356e25978f754186720b39`。
- `git diff --cached --check` 退出 0。以下 PowerShell 命令可在干净克隆中复跑暂存／已跟踪资产配对和脚本模块语法检查。

```powershell
$paths = @(git ls-files -- assets/animator-blend-tree-1d)
$assets = @($paths | Where-Object { -not $_.EndsWith('.meta') })
if ($assets.Count -ne 16 -or $paths.Count -ne 32) { throw 'Fixture asset count mismatch' }
foreach ($asset in $assets) {
    if ($paths -cnotcontains "$asset.meta") { throw "Missing sidecar for $asset" }
}
Get-Content -Raw assets/animator-blend-tree-1d/Scripts/BlendTreeEvents.js | node --check --input-type=module
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
```

## 待批次验证

由同一候选完成 Editor Game／Player 固定步对账，核对运行时缺轨基准、退出与打断、无效树诊断和原片段回退、实际事件送达、Cook 依赖闭包。当前任务覆盖资产及脚本函数的静态和定向检查，共享运行时与双端回归在集成批次执行。
