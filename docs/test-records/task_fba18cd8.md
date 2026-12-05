# task_fba18cd8 · 2D 虚拟相机 Inspector 候选走查

依据 [Inspector UE §1–4](../designs/camera-virtual-2d-ue.md) 和[系统规格 VC-05](../designs/camera-virtual-2d.md#4-公共夹具与验收矩阵)，复用 [QA 定向补验](task_033e4efa.md) 和 [QA 后备摘要复验](task_e26725a5.md)。**修复后的冻结 Release `778d8a9` 在本单走查范围内通过。** 200 逻辑像素窄栏的 Base 后备摘要完整，双槽输入、断链与资格恢复、预览 0／2／4 步、撤销刷新、Play／Pause 只读及 VC-05 双端存档链通过。本单更新视觉验收记录。

## 候选与证据

共享目录以 `G:/work/github/MEgine/` 为根。Release 源码为 `778d8a9ce37294e724e88f45253e2f4a3b8650e4`，目标为 `x86_64-pc-windows-msvc`，清单记录的构建前后快照一致，构建退出 0。重新计算以下 SHA-256，并与 QA 记录核对。

| 相对路径 | SHA-256 |
| --- | --- |
| `tmp/shared-release-candidates/778d8a9/candidate.json` | `832631076de495d4316b2e49e334b15aa45ad143741554a4931d8d5d6789845a` |
| `tmp/shared-release-candidates/778d8a9/me-editor.exe` | `0de16d6b46bac1ef9fa5cbe28cb077ab5e36ee82c5a8fdc1e09b28de3670c261` |
| `tmp/shared-release-candidates/778d8a9/me-player.exe` | `b99b47a51829ff70c99ba40acaa980180a006b25a16bd6164a17caab2a10287c` |

下表路径以共享目录 `tmp/docs-artifacts/task_e26725a5/` 为根。F00–F80 对应 Inspector 输入和结果的零基索引。恢复回放独立编号。

| 证据 | 路径与校验 |
| --- | --- |
| Inspector 回执 | `inspector/run-aa5461878583/receipt.json`，SHA-256 `cb6a67f5927f995e2ef5f2803cc60e44a87a5e62e22d2b0da580cc58c6ee8c6e`。QA 驱动和 Editor 宿主均退出 0。 |
| 输入、布局与原帧 | 同目录 `VC-05-inspector.json`、`inspector.mscene.ron`、`editor/frames.json`。逐一核对 81 步输入顺序和 81 张 `editor/inspector-{000..080}.png` 的回执指纹。`frames.json` SHA-256 `075358e241d225a109af5ce1f466844709058cc10493b632d052ffd1651cca13`。 |
| 资格恢复 | `inspector/run-aa5461878583/VC-05-recovery.json`、`recovery/frames.json`、`recovery/inspector-079.png`。输入指纹与结果相符，前 79 步结果与主回放一致，F78 原帧指纹亦相同。F79 PNG SHA-256 `1a9ac427c67e801f04984994cec75742036d71c7d342d047b8a988e80922c484`。 |
| 双端存档 | `matrix/run-243ae8db9581/receipt.json`，SHA-256 `7d52548ef0561956b59c631c34d6fa277f9d486454c2175b5131aa9e7911287a`。QA 驱动、Editor、Player 各退出 0，核对两端逐帧结果与 17 张游戏原帧的指纹。Editor 输出、共享存档、Player 加载的场景指纹一致。 |

## 逐项判定

| 走查项 | 实测判定与检查点 |
| --- | --- |
| 双槽状态、输入和焦点 | **通过。** F00–F24 的双槽操作中，空槽显示 `None`，Tab 跳过禁用的 Clear，Shift+Tab 返回前槽。拾取先聚焦搜索，按名称与稳定 ID 筛选，确认返回来源按钮。F13 重复引用提示 `Duplicate · Counted once`；F14／F15 清除各自槽位并回归焦点。F17／F18 拾取 Esc 前后的场景、脏标记及 Undo／Redo 深度一致。 |
| 断链、失格与后备 | **通过。** F55–F59 删除 B 后保留 `Missing (#20)`，显示 `Missing reference` 和 `Select a valid endpoint`，停止取景并把焦点由 Tick 移至 To。Undo 原位恢复 2/4 及画面，Redo 再次断链。F76–F78 同名实体未重连，A 失活后保留两槽稳定 ID 与各自原因，摘要切至 Base 后备。F80 两槽均空，分别显示 `None` 与 `Unassigned`，两个 Clear 禁用。恢复回放 F79 的目的切到 `Virtual10 (#10)`，第二槽保留 `#20` 与 `Missing reference`。F73／F75 的 `0/0 · Hard cut` 禁用三个步进控件，To 取 B 和 Base 时分别读出 `(12,6,8)`、`(-8,0,2)`。 |
| A→B 预览与首帧 | **通过。** F25 首次展开同帧聚焦 From，完整显示 0/4 读数及取景。F25／F29／F30 依次为 `(0,0,4)`、`(6,3,6)`、`(12,6,8)`，623×350 取景无裁剪，中心标记实测均在局部 `(311,174.5)`。边界按钮状态随步数切换。Home 回 0，Esc 收起并回 Preview。F24–F32 的场景哈希、脏标记、Undo／Redo 深度和 Game 输入状态一致。 |
| 窄栏取景与热区 | **通过。** F69／F70 栏宽 200，左右内边距各 8，两个稳定 ID 独立成行，拾取及 Clear 热区均为 184×24。三个读数分行，184×104 取景无裁剪，中心标记实测为局部 `(91.5,51.5)`。用未缩放原帧测量像素。 |
| 优先级、时长与撤销刷新 | **通过。** F41–F49 将 B 的优先级 0 改为 11，只增一笔事务。Undo／Redo 使目的 B→A→B，保持 A→B 的 2/4 及 `(6,3,6)`。F49–F52 拖动时长 4→8 只增一笔，Undo／Redo 刷新为 2/4 与 2/8，读数在 `(6,3,6)` 和 `(3,1.5,5)` 间切换。F53／F54 拖动中 Esc 保持值、预览、脏标记及撤销栈。 |
| Play／Pause 只读 | **通过。** F60–F68 输入时长草稿 100 后进 Play，时长恢复 4，预览释放，焦点回组件标题。控件记录对应 `Read only · Play`／`Read only · Paused`；直接点击禁用的 Clear 和 Blend Ticks，作者状态均不变。Pause 保持 0/4，Step 推进至 1/4。Stop 恢复入场场景、脏标记及 Undo 7／Redo 1，预览保持收起。 |
| VC-05 存档链 | **通过。** 复用同一候选的 QA 双端结果，覆盖保存重开、RON／二进制往返、旧档默认、Prefab／复制重映射和 Player 加载 Editor 存档。 |

## 窄栏偏差复测

原候选 `26904f0` 在 200 逻辑像素窄栏绑定 A、B，删除 B 后再使 A 失活，F78 摘要从 x=1408 起宽 197 px，超出 184 px 内容区。原帧有 28 个文字亮像素进入右侧留白，另有 10 个在画布边缘丢失。历史证据位于共享目录 `tmp/docs-artifacts/task_033e4efa/inspector/run-7355e5a85488/editor/inspector-078.png`，最小复现为本工作树 `tmp/docs-artifacts/task_fba18cd8/narrow-fallback/inspector-011.png`。原候选输入与命令见本文件 Git 历史。

新候选 F00 的 639 px 宽栏摘要为完整单行，布局宽 197 px。F78 两槽失格、F80 两槽均空时，200 px 窄栏摘要均完整换为两行，布局宽 159／38 px，文字宽 157／36 px，位于 x=1408 至 x=1592 的内容区内。两张原帧的摘要像素逐行一致，第一行与宽栏对应文字一致，右侧留白无文字亮像素。F78 离屏图可读出 A 失活与 B 断链，恢复回放 F79 摘要宽 158 px，第一槽恢复资格后显示 `Edit destination · Virtual10 (#10)`，第二槽仍显示 `#20` 与 `Missing reference`。抽看 F78 和恢复 F79 的裁图，复测范围内未见可复现偏差。

## 检查与范围

在本工作树执行 `python -B tmp/docs-artifacts/task_fba18cd8/verify-retest.py`，退出 0。脚本复核冻结清单、二进制、逐步输入、控件状态、存档与原帧像素。日志为同目录 `verify-retest.log`，抽看的裁图为 `retest-f78.jpg` 和 `retest-recovery-f79.jpg`。需要重新生成源证据时，使用 [QA 回执中的 Inspector、恢复和双端回放命令](task_e26725a5.md)。

正式桌面窗口及系统级键鼠事件未纳入。拾取确认前候选被删除、Inspector 的 Pixel Perfect 暂停提示与运行中混合到 Base 的摘要分支未纳入本次定向回放。
