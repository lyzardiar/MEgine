# task_fba18cd8 · 2D 虚拟相机 Inspector 候选走查

依据 [Inspector UE §1–4](../designs/camera-virtual-2d-ue.md) 和[系统规格 VC-05](../designs/camera-virtual-2d.md#4-公共夹具与验收矩阵)，复审 [QA 定向补验](task_033e4efa.md) 的 `26904f0` 冻结产物。**两槽交互、断链重连、0／2／4 步取景、撤销刷新、运行只读和双端存档通过。200 逻辑像素窄栏的 Base 后备摘要有一项可复现裁切，走查未全通过。** 本单仅更新验收记录。

## 候选与证据

共享目录以 `G:/work/github/MEgine/` 为根。Release 源码提交为 `26904f00cea05dfe920d471466dda03d059d6fae`，目标为 `x86_64-pc-windows-msvc`。清单的构建前后源码快照一致，构建退出码 0。重新计算下列 SHA-256，与 QA 回执逐项一致。

| 相对路径 | SHA-256 |
| --- | --- |
| `tmp/shared-release-candidates/26904f0/candidate.json` | `a544ad6e787fa732f0a6e4dd58b39df92ce73cd3b4f21150046b62f1436780b0` |
| `tmp/shared-release-candidates/26904f0/me-editor.exe` | `62d3dc3ac7f5098572508794d50a1bdda5778bc5a7c5c17ad157a760467e30d4` |
| `tmp/shared-release-candidates/26904f0/me-player.exe` | `500327b0bb89bcfdff0bf3fea20544d9dff97f89ad9e64f3600d4cf44e3fe390` |

以下证据路径相对于共享目录 `tmp/docs-artifacts/task_033e4efa/`。F00–F78 对应 Inspector 输入和结果的零基索引。

| 证据 | 路径与校验 |
| --- | --- |
| Inspector 专项回执 | `inspector/run-7355e5a85488/receipt.json`，`2cb88962b326343e28b34a4fc6c18b1261df3efe0925b596ebaa2d0477fa72b9`。QA 驱动与 Editor 均退出 0。 |
| 有序输入与作者夹具 | 同目录 `VC-05-inspector.json`、`inspector.mscene.ron`。SHA-256 分别为 `bafbe0f2b1b6e9084ca9aec9102e39078d74a51ec5b611d89b2907709069c5e2` 和 `d944716dfe198ea3d78fc2841d78a839ba42070f478731042e88f582b52c9cc0`。 |
| 逐步状态和原帧 | 同目录 `editor/frames.json`，`f498b6b568713eed56352dbb1c725e6b67e967ac1fb21927853fd6839532005e`。79 步输入顺序与结果对应，`editor/inspector-{000..078}.png` 的指纹逐张与回执一致。 |
| 双端存档 | `archive/run-c955ba3da1fb/receipt.json`，`60f937b6dd20f997f8c3f175a8057cbb713c4a178973358d3af8bb8b27a0be08`。驱动、Editor、Player 各退出 0。核对两宿主逐帧结果、共 17 张游戏原帧，以及 Editor 输出、共享存档和 Player 加载的场景指纹一致，均为 `e2a03275cf7658055cde93a364dec416f8936d6289ba837a206eabf09b03d489`。 |

## 逐项判定

| 走查项 | 实测判定与检查点 |
| --- | --- |
| 双槽状态、输入和焦点 | **通过。** F00–F24 空槽为 `None`，Tab 跳过禁用的 Clear，Shift+Tab 返回前槽。拾取先聚焦搜索，按名称与稳定 ID 筛选，确认返回来源按钮。F13 重复引用提示 `Duplicate · Counted once`；F14／F15 清除各自槽位并回归焦点。F17／F18 拾取 Esc 前后的场景、脏标记及 Undo／Redo 深度一致。 |
| 断链、失格与后备 | **状态通过，窄栏摘要布局失败。** F55–F59 删除 B 后保留 `Missing (#20)`，显示 `Missing reference` 和 `Select a valid endpoint`，停止取景并把焦点由 Tick 移至 To。Undo 原位恢复 2/4 及画面，Redo 再次断链。F76–F78 同名实体未重连，A 失活后显示两槽各自原因，摘要切至 Base 后备。F73／F75 的 `0/0 · Hard cut` 禁用三个步进控件，To 取 B 和 Base 时分别读出 `(12,6,8)`、`(-8,0,2)`。 |
| A→B 预览与首帧 | **通过。** F25 首次展开同帧聚焦 From，完整显示 0/4 读数及取景。F25／F29／F30 依次为 `(0,0,4)`、`(6,3,6)`、`(12,6,8)`，623×350 取景无裁剪，中心标记实测均在局部 `(311,174.5)`。边界按钮状态随步数切换。Home 回 0，Esc 收起并回 Preview。F24–F32 的场景哈希、脏标记、Undo／Redo 深度和 Game 输入状态一致。 |
| 窄栏取景与热区 | **通过。** F69／F70 栏宽 200，左右内边距各 8，两个稳定 ID 独立成行，拾取及 Clear 热区均为 184×24。三个读数分行，184×104 取景无裁剪，中心标记实测为局部 `(91.5,51.5)`。人工抽看 F25／F70 的裁图，另外用未缩放 PNG 计算像素。 |
| 优先级、时长与撤销刷新 | **通过。** F41–F49 将 B 的优先级 0 改为 11，只增一笔事务。Undo／Redo 使目的 B→A→B，保持 A→B 的 2/4 及 `(6,3,6)`。F49–F52 拖动时长 4→8 只增一笔，Undo／Redo 刷新为 2/4 与 2/8，读数在 `(6,3,6)` 和 `(3,1.5,5)` 间切换。F53／F54 拖动中 Esc 保持值、预览、脏标记及撤销栈。 |
| Play／Pause 只读 | **通过。** F60–F68 输入时长草稿 100 后进 Play，时长恢复 4，预览释放，焦点回组件标题。原帧及控件记录对应 `Read only · Play`／`Read only · Paused`；直接点击禁用的 Clear 和 Blend Ticks，作者状态均不变。Pause 保持 0/4，Step 推进至 1/4。Stop 恢复入场场景、脏标记及 Undo 7／Redo 1，预览保持收起。 |
| VC-05 存档链 | **通过。** 复用同一候选的 QA 双端结果，覆盖保存重开、RON／二进制往返、旧档默认、Prefab／复制重映射和 Player 加载 Editor 存档。 |

## 可复现偏差与复查

在 200 逻辑像素窄栏中，绑定 A、B，删除 B，再使 A 失活。QA F78 和本次最小回放 F11 均生成 `Base fallback · No eligible virtual camera`。摘要从 x=1408 开始，布局宽 197，超出 184 像素内容宽。以宽栏 F00 的同文案为准，原帧中有 28 个文字亮像素进入右侧留白，末尾有 10 个亮像素在画布右缘丢失。对应截图是 QA 的 `editor/inspector-078.png` 和本工作树 `tmp/docs-artifacts/task_fba18cd8/narrow-fallback/inspector-011.png`；后者 SHA-256 为 `6dddcaa77921438b9ab94af369acb66622a956dc849cd623984a088a623a69c4`。QA 的 79 步回放检查了该摘要的字符串值，窄栏检查点核对了热区及取景，未检出该摘要的横向溢出。请制作人派程序修复窄栏摘要换行，并在同一步补查完整文本落在左右内边距内。

从本工作树用已签收夹具复现，无需重建候选。也可使用本工作树临时目录中已生成的 `narrow-fallback.json`、`inspector.mscene.ron` 和 `verify-review.py`。

```powershell
$qa = 'G:/work/github/MEgine/tmp/docs-artifacts/task_033e4efa/inspector/run-7355e5a85488'
$editor = 'G:/work/github/MEgine/tmp/shared-release-candidates/26904f0/me-editor.exe'
$out = 'tmp/docs-artifacts/task_fba18cd8'
New-Item -ItemType Directory -Force $out | Out-Null
$replay = Get-Content -Raw "$qa/VC-05-inspector.json" | ConvertFrom-Json -AsHashtable
$steps = 0,19,20,21,22,23,24,33,43,69,76,78
$replay.frames = @($steps | ForEach-Object { $replay.frames[$_] })
$replay | ConvertTo-Json -Depth 16 | Set-Content -Encoding utf8 "$out/narrow-fallback.json"
Copy-Item "$qa/inspector.mscene.ron" "$out/inspector.mscene.ron"
& $editor --nographics --verify-virtual-camera-2d "$out/narrow-fallback.json" "$out/narrow-fallback"
python -B "$out/verify-review.py"
```

本次最小无头复现和取证脚本均退出 0。脚本的退出码表示候选、输入、原帧及裁切像素已核实，F11 的布局判定为失败。正式桌面窗口与系统级键鼠事件未纳入本轮。补验专项的状态覆盖以这 79 步为限，拾取确认前候选被删除、Pixel Perfect 暂停、运行中混合到 Base 后备等 UE 分支不计入本轮实测通过。修复后待定向复测 F78／F11。
