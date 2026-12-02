# task_a708c34d｜Canvas 内联精灵作者操作与反馈走查

按 [功能规格 §3、IS-04～05](../designs/canvas-text-inline-sprites.md#3-朗读语义与作者入口) 走查。唯一版本变更为本记录。

## 候选与执行

- 复用 `task_57e18577` 正式通过的 Windows x64 Release 候选 `3e7508a9bcbc7b14d8e3747add2a7e09e01ba6b4`。冻结 Editor SHA-256 为 `23d23b27e3352dbacd0d23b438691882f9240977b95016c24f6c05ea812d2de2`。复核交接列出的二进制、候选清单、验收和 Editor Game 回执指纹，共用 `assets/canvas-text-inline-sprites/` 对候选提交的 Git 差异为空，`truth.json` 指纹与 Game 回执一致。
- 在任务仓库根以后台进程执行 `& $editor --nographics --verify-inline-sprite-inspector tmp/docs-artifacts/canvas-text-inline-sprites/task_a708c34d/authoring-3e7508a`，使用新的输出目录。`$editor` 取交接 JSON 的 `editor`。探针把夹具复制到输出子目录，所有断链变异限于该副本。退出 `0`，得到 8 个检查点、42 条中心探针记录，包含编辑态点击和 Play／Pause 只读探针。
- 原始 `inline-sprite-inspector.json`、`authoring.log`、`run.json` 留于共享主工作区 `G:/work/github/MEgine/tmp/docs-artifacts/canvas-text-inline-sprites/task_a708c34d/authoring-3e7508a/`。作者报告 SHA-256 为 `6845aa16b6d34184f7a5d991fd1328334279828d5686b27eeecdb895c742b002`。
- QA 交接为主工作区 `tmp/docs-artifacts/testing-batches/canvas-text-inline-sprites/task_57e18577/aggregate-3e7508a-final/handoff-a708c34d.json`，SHA-256 `e1f1380bc91826a1f52731a096deae22b5d2d655adadc1c18cc2efeedcb410dc`。Game 回执及原帧位于 `tmp/docs-artifacts/canvas-text-inline-sprites/task_c7c42c8f/editor-3e7508a/`，回执 `editor.json` SHA-256 为 `26ede73dca6dde0b25e9c2e9b3002e58cd617f0170d1de30489f0b839ba4722e`，原进程退出 `0`。

## 逐项判定

| 验收项 | 实测结论 |
| --- | --- |
| 切片选择与定位 | **通过。** Inspector 从 Hierarchy 选中 `ProbeText`，Locate 选中 `Geometry.png` 的 `Coin` 切片 `1`。插入和重绑均通过生产切片菜单选择带名称的稳定切片，验证写入的 GUID、路径和切片 ID。 |
| 标记插入与单笔撤销 | **通过。** 打开菜单零事务，选择后新增一个 `<sprite=sprite_1>` 和匹配绑定，原绑定及其余作者数据保留。Undo 深度 `2→3`，一次撤销同时移除标记和绑定，一次重做同时恢复。宽、高、替代文本分别单笔 Undo／Redo，六次非法或同值编辑均为零事务并保留待重做项。 |
| 替代文本 IS-04 | **通过。** Inspector 将 `alt` 改为 `金币奖励`，已复核写入及撤销／重做。两档 Game 的语义名称从 `中金币A` 变为 `中A`，首选尺寸均为 `46×48`，空 `alt` 前后各档帧 SHA-256 一致。切片失效仍读 `中金币A`，精灵语义节点为 `0`，密码字段未暴露原值。 |
| 断链、提示与重绑 | **通过。** 在隔离副本删除切片 `1`，实际采样转为 Missing，Inspector 显示 `Missing` 与含 GUID 的多行提示，逐行测量在栏内。原绑定、Undo 深度保持，Locate 回到源资产。通过 Rebind 选择同资产 `UnusedNeighbor` 切片 `2` 后恢复有效采样，重绑及清空各一笔并可撤销／重做，同切片重选为零事务。 |
| 缺页、缺片与恢复 IS-05 | **通过。** 两档中，混排和链接各自同一会话记录代际 `1→6`。缺 Atlas 页显示 `SourceFallback` 且采样与原 Atlas 一致；缺片和错误 GUID 保持 `61×24`，`(75,52)` 为白色轮廓、`(82,52)` 为背景，恢复同 GUID 同切片后 `(76,47)` 回青。链接分片不变，失效资产上的点击仍派发一次 `reward`。目视抽检 `editor-game/640x360/IS-05/{slice_missing,restored}/game.png`。 |
| 200 px 栏与 Play | **通过。** `880×640` 逻辑窗口，Inspector 实测 `200 px`。宽、高、替代文本及定位、重绑、清空纵向排列。八种栏内控件共 17 次编辑态中心命中，最大宽 `184 px`，边界均落在 `[680,880]`。浮动切片菜单的 3 次命中在客户区内。Play／Pause 共 16 次中心探针均证实只读，Stop 恢复作者值和历史。 |

## 检查范围

Python 复核 34 张 IS-04／05 回放帧的 SHA-256、两档语义及资源状态、像素真值、链接事件、Inspector 边界与 Play／Pause 权限，退出 `0`。Inspector 使用离屏控件树、真实控制器命中和事务记录判定，截图抽检范围为 Game 断链与恢复两帧。两档 Game 回放沿用 QA 原始证据。本任务验收项全部有结果。
