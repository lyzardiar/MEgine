# task_e9f6337d · Animator 一维混合树同候选离屏走查

按 [侧栏 UE](../designs/animator-blend-tree-1d-ue.md) 第 4 节、[BT1-05](../designs/animator-blend-tree-1d.md) 和 [双端对账](../designs/animator-blend-tree-1d-reconciliation.md) 验收。走查通过。提交范围仅为本记录。

## 候选与证据

复用 Windows x64 Release 候选 `92e9e49b09e8b9963f34e18b61fb693235c19cfc`。以下路径相对共享项目根 `G:/work/github/MEgine`。

- 候选清单为 `tmp/shared-release-candidates/92e9e49/candidate.json`。实测 Editor SHA-256 为 `be8490d725780af5a047bdaa7e4edac59ae904747d6adfb7a0e94ed04759afc2`，与清单一致。补抓使用同清单的 Player，SHA-256 为 `2ad744b1a3be1c35842d8c2ec8ca4c55377e0d8c8b35451a8efcd1639a2e0b58`。
- QA 原始目录为 `tmp/docs-artifacts/task_b381e379/92e9e49/`。Editor／Player 各自的 `weights.json` 原件 SHA-256 均为 `fbf6568a4d40003ccfe35f3b7858a805403dbc672ea4608382f6a798a053f958`，各自的 `exit.json` 原件均为 `9fbc680d4dbbeefaf43ad8d66b0ebdbdde349393f035ccb09d09e1d074527d154`。
- 本单产物目录为 `tmp/docs-artifacts/task_e9f6337d/92e9e49/`。表中位置相对此目录，`sidebar/{228,200}/` 表示两档各有一组同名 PNG 与 JSON。QA 对应原件位于其目录下的同名侧栏子目录。每档复跑 17 帧，其中 16 帧与 QA PNG 哈希一致，Stop 帧差异像素的包围盒为 `x=244–264, y=464–472`，在两档侧栏边界之外。

## 侧栏逐项判定

| 验收项 | 228 px／200 px 实测判定 | 帧路径 |
| --- | --- | --- |
| 作者态与选择器 | 通过。宽栏同行排列阈值、Clip 和删除按钮，窄栏分行。Tab 到 Float 和首行 Clip 后 Enter 均打开相应选择器。Float 列表仅有 MoveX，排除了 Go 和 Return。Esc 关闭弹层并把焦点交还触发控件，回执的 picker 字段仍保存该控件的锚点。 | `sidebar/{228,200}/{author,float-picker,clip-picker}.png` |
| 排序与历史 | 通过。A 从 −2 改为 8 后顺序是 B(0)、C(6)、A(8)，焦点随 A 到第三行阈值，下一次 Tab 到第三行 Clip。Undo 恢复 A(−2)、B(0)、C(6)，Redo 与保存重开复现排序。 | `sidebar/{228,200}/{sorted,sorted-tab,undo,redo,reopened}.png` |
| 重复阈值、负零与取消 | 通过。提交 0 或 −0 时，焦点均保留在 A，行内提示 `Duplicate threshold 0. Used by B.`，B 保持 0。回放核对 Controller 字节和 Undo／Redo 深度不变。两次 Esc 均恢复 A 的 −2 并清除错误。窄栏提示位于阈值下方、Clip 槽上方。 | `sidebar/{228,200}/{duplicate-zero,duplicate-negative-zero,duplicate-zero-escape,duplicate-negative-zero-escape}.png` |
| 长名称 | 通过。300 px 高度下聚焦第三行 Clip 后，228 px 档滚动 15 px，200 px 档滚动 96 px。焦点控件滚入可见区，名称在槽内省略，下拉箭头及删除按钮可见。帧的布局记录包含焦点提示完整名称。 | `sidebar/{228,200}/short-long-name.png` |
| Play F2 | 通过。两档均显示 MoveX=−1、B 主导、local tick 2，A/B/C 为 50%／50%／0%，与 QA 双端 `weights.json` F2 对齐。 | `sidebar/{228,200}/play-f2.png` |
| Play F4 | 通过。两档均显示 MoveX=3、C 主导、local tick 4，A/B/C 为 0%／50%／50%，与 QA 双端 `weights.json` F4 对齐。两档的 F2/F4 逐步帧均断言只读侧栏没有编辑 Tab 停靠点。 | `sidebar/{228,200}/play-f4.png` |
| Pause／Stop | 通过。工具栏切入 Pause 后，Tab 未落入编辑控件，F4 读数与 Pause 前逐项相同。Stop 恢复作者控件、Tab 停靠点及 A(−2)、B(0)、C(6)。逐步抓帧本身会暂停，Pause 回放通过工具栏恢复后立即重新暂停，在同一个已发布固定步取证。 | `sidebar/{228,200}/{pause-f4,stop}.png` |

## F8/F9 外层离散交接

通过。直接核对 QA 双端 `exit.json`，并用同候选 Player 离屏抓取两个对应固定步的 Game 画面。抓帧使用独立夹具副本，仅在已有事件脚本中加入固定步输入，F1 设 Go=true，F9 设 MoveX=3，F10 设 MoveX=−2。正式原件及仓库夹具保持原样。F8/F9 捕获日志的动画事件序列与原始 trace 一致。

| 固定步 | 双端原始 trace | 同候选 Game 画面 |
| --- | --- | --- |
| F8 | Move→StopClip，w=4/15，低于 0.5。SpriteFrame 和 ImageFrame 仍取源树 B，slice 2，事件 B4、D0。Canvas x=124/3，两槽 Opacity=19/30。 | `exit-capture/f8.png`。左下 Sprite 和右上 Canvas 同为绿色双刻度 B，内部像素分别在 (110,96) 与 (201,53)，RGB 均为 (80,182,141)。 |
| F9 | w=8/15，越过 0.5。源树 B/C 仍为 50%／50%，C 为树内主导。SpriteFrame 和 ImageFrame 已交接给目标 D，slice 4，仅派发 D1。Canvas x=77.6，两槽 Opacity=33/40。 | `exit-capture/f9.png`。左下 Sprite 和右上 Canvas 同为黄色四刻度 D，内部像素分别在 (110,96) 与 (238,53)，RGB 均为 (234,195,107)。 |

两帧的 Sprite 和 Canvas 共用纹理 GUID `99b042cf-3839-514e-874d-317d874fb1b8`。F8 PNG SHA-256 为 `4bb29fcda6447e9bf586f945920368a32fcfef58592285df35ab06572ab37c15`，F9 为 `37478754d3a0856a1fadad8e1fd3d61b9ffbc1b0c40626a6ab9631aeb3a9eb02`。

## 复现与结果

在仓库根执行。冻结 Player 的 `--headless-capture` 自己选择离屏路径，与 `--nographics` 属于不同入口。补抓使用 `exit-capture/project` 下保留的输入脚本及夹具副本。

```powershell
$root = 'G:/work/github/MEgine/tmp'
$c = "$root/shared-release-candidates/92e9e49"
$q = "$root/docs-artifacts/task_b381e379/92e9e49"
$o = "$root/docs-artifacts/task_e9f6337d/92e9e49"
& "$c/me-editor.exe" --nographics --project . --verify-animator-blend-tree-1d-sidebar "$o/sidebar"
python -B scripts/verify-animator-blend-tree-1d.py "$q/editor.json" "$q/player.json" --identities scripts/animator-blend-tree-1d-identities.json
foreach ($f in 8,9) {
    & "$c/me-player.exe" --project "$o/exit-capture/project" --scene assets/animator-blend-tree-1d/scenes/BlendTree.mscene.ron --frames $f --width 320 --height 180 --headless-capture "$o/exit-capture/f$f.png"
}
python -B "$o/check.py"
```

- Editor 回放退出 0，两档各 17 对 PNG／JSON。两档回放附带的 `weights.json` 哈希均与 QA 原件相同。日志为 `sidebar.log`、`sidebar.stderr.log`。
- 正式对账退出 0，23 行和 4 个附加样本通过。补抓两次均退出 0，日志为 `exit-capture/f{8,9}.log` 及对应 stderr。结构化证据及像素抽点脚本退出 0。两张离屏抽检汇总图位于 `sidebar-review.jpg` 与 `exit-capture/f8-f9-review.png`。
- 本单无待批次验证项。F8/F9 的外层交接画面来自 Player，Editor 端由同候选原始 trace 对账。本单范围为固定夹具双宽回放与指定固定步的离屏证据，覆盖深度以表中实测操作为准。
