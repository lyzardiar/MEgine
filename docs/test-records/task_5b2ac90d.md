# Canvas EventTrigger｜宽栏与 200 px Inspector 走查

任务 `task_5b2ac90d`。按 [规格 §1、ET-06、§5](../designs/canvas-event-trigger-round3.md) 离屏走查。**返工复验通过。**

## 返工复验 · `c2d6a7e`

- 复用 QA `task_49dac797` 签收的 Windows x64 MSVC Release Editor。源码候选 `c2d6a7e7d33ef89cd4bbb4396ed16108d55d9509`，二进制来源 `b92cd5bde59582c1f841d37da39958a226a47222`。对两者执行 `git merge-base --is-ancestor 253096b <提交>`，均退出 `0`。
- 共享清单 `tmp/shared-release-candidates/c2d6a7e/candidate.json` 的 SHA-256 为 `fc97340f8b11ab98ae5784fece65dbcfa9b4e4e1434db852583f75ba7991e4c7`。清单指定的 `tmp/shared-release-candidates/b92cd5b/me-editor.exe` 实测 SHA-256 为 `dbc26b11b004fa14e3aacd0a7d53e28d215f9ddbc525f93aeb9dd8b3a77fa380`。
- 固定输入 `assets/canvas-event-trigger/assets/scenes/ET-06-authoring.mscene.ron` 的 SHA-256 为 `5c7a8206cb6156e5713a85a1d677971aa1fb6e792801f0f3d1fb6c1b73e58ea8`。共享仓库对候选执行 `git diff --exit-code c2d6a7e -- assets/canvas-event-trigger scripts/canvas-event-trigger`，退出 `0`。使用候选配套的 `reconcile.py` 核对重绑与聚焦，回放只修改输出目录内的临时项目。

| 检查 | 复验判定 |
| --- | --- |
| 640／200 px，Available／Missing slot | 四种状态通过。五个完整事件名和计数、`Click to Focus`、绑定状态及行操作可读可达。布局断言确认控件在内容栏内，行操作命中预期控件，无横向滚动需求。两张新宽栏状态帧的 SHA-256 与 `33a93d6` 记录的宽栏帧一致。 |
| 200 px，`Method` 与 Tab 提示 | 两张聚焦帧目视确认 `Method` 完整，Tab 的 `onPointerClick` 提示显示在栏外，与删除图标同时可见。窄栏标签宽 45 px。四种状态的自动断言均确认提示无重叠且行操作可命中。 |
| 长名与同资产槽 | 内置长名回放通过悬停断言，可辨认 `Receivers/EventTrigger Authoring Receiver With A Long Hierarchy Name`。固定夹具可分别选中同资产 `assets/scripts/Receiver.js` 的 `#3`、`#1`，缺失态保留 `#3`。 |
| 缺失槽重绑 | 从缺失行选择有效槽 `#46` 并提交，一笔事务恢复 `Available`，方法仍为 `onPointerClick`，顺序为 `[46,1]`。一次撤销恢复 `Missing slot` 和 `[3,1]`，一次重做恢复 `Available` 和 `[46,1]`。 |
| 作者事务 | 添加组件、切换焦点、目标改绑清理下级字段、排序、删行撤销、删槽恢复、保存重开均通过。排序撤销为 `[1,3]`，重做、删行撤销及保存重开为 `[3,1]`。无变化的操作产生 0 笔事务，编辑回调为 0，Play 为只读。 |

从共享仓库根目录 `G:/work/github/MEgine` 执行。固定夹具回放、独立作者对账和内置长名回放的退出码均为 `0`。对账输出 `fixture valid: 28 cases, 189 steps, 246 truth records` 和 `author report matches`。

```powershell
$editor = 'G:/work/github/MEgine/tmp/shared-release-candidates/b92cd5b/me-editor.exe'
$out = 'G:/work/github/MEgine/tmp/docs-artifacts/task_5b2ac90d/c2d6a7e'
& $editor --nographics --verify-canvas-event-trigger-authoring "$out/author" --project assets/canvas-event-trigger --scene assets/scenes/ET-06-authoring.mscene.ron
python -B scripts/canvas-event-trigger/reconcile.py --author "$out/author/inspector-authoring.json"
& $editor --nographics --verify-canvas-event-trigger-authoring "$out/long-name"
```

| `$out` 下的证据 | SHA-256 或内容 |
| --- | --- |
| `author/inspector-authoring.json` | `8e025e51c772d1012ecbc2c8f9a336c48235a1961be421c978f86fab6f04244c` |
| `long-name/inspector-authoring.json` | `f0535843ea5a2a18294d60ee79a963cc21c46e7cf0a1da1f0318e850704b8786` |
| `author/inspector-200px-available.png` | `90f3fecb37c67bd1f47ce0d7e52cda80fa143a5de4c731d38742ed4ccad432f9` |
| `author/inspector-200px-missing.png` | `141c2ba8dff42f354e364a80634c6ede6f351fa82c8178c9049deedf0f62c101` |
| `author/inspector-200px-available-method-focused.png` | `625500358b9603e77c29af52547265a923ffbc23ec65fa51807fc39da21b999a` |
| `author/inspector-200px-missing-method-focused.png` | `622338f73842362d33c85d47814e5d9f0eff071d3e6ddaeee25782c3efd24ccb` |
| `author/inspector-wide-{available,missing}.png`、`author/inspector-wide-{available,missing}-method-focused.png` | 宽栏状态及 Tab 聚焦原帧。连同四张窄栏原帧，8 张 SHA-256 均与 `tmp/docs-artifacts/task_49dac797/author/` 同名原帧一致。 |
| `author.log`、`author-truth.log`、`long-name.log` | 本次回放与对账日志 |

本次返工范围无待测项，未触发构建。运行时和生产 Cook 沿用 [QA 冻结记录](task_02ea7c1c.md) 的对应候选证据。同名实体选择器、缺失实体、缺失方法及禁用／故障的 Inspector 状态仍在本次夹具覆盖范围外。

## 首轮走查 · `33a93d6` 历史记录

首轮候选 `40a856f` 的宽栏、长名、同资产槽区分及作者事务通过，200 px 标签与遮挡失败。以下保留首轮判定、复现命令及指纹。首轮 `$out` 的原帧未在当前工作树或共享临时目录找到，返工原帧见上节。

### 候选与输入

- 复用 QA 的 Windows MSVC Release Editor，候选提交 `40a856f96680e3ce5169c595c89e198cbebeb626`。实测清单 `G:/work/github/MEgine/tmp/shared-release-candidates/40a856f/candidate.json` SHA-256 为 `09f830826bef2858faa42e399ec83c27ba889e421f35b1233077e2263b231898`；同目录 `me-editor.exe` SHA-256 为 `2004a0868368d52e01b6352921fa3b5f69a4ca80b9e403399b822217c8b5d3cf`。
- 固定输入为 `assets/canvas-event-trigger/assets/scenes/ET-06-authoring.mscene.ron`，SHA-256 为 `5c7a8206cb6156e5713a85a1d677971aa1fb6e792801f0f3d1fb6c1b73e58ea8`。与候选比较，夹具、`scripts/canvas-event-trigger/` 和本次核对的 Inspector／回放源码无差异。回放把作者修改和另存场景写入输出目录下的临时项目。

### 实测判定

| 检查 | 结论 |
| --- | --- |
| 640 px 可用、缺失态 | 回放通过。五组完整事件名和计数均在内容栏内。可用态抽帧可同时阅读 `Click to Focus`、目标、槽 ID、方法和行操作。两种状态下字段和操作按钮均未越栏，行操作中心点命中预期控件。 |
| 200 px 可用、缺失态 | 四张报告帧的实测内容栏分别为 640、200、640、200 px。窄栏五组完整事件名可见，`Click to Focus` 可读，字段纵向堆叠；字段 141 px、行操作 24 px，横向边界及行操作命中断言通过。缺失态抽帧中 `Missing slot`、原槽 `#3` 和方法值保持可见。 |
| 200 px 遮挡与字段名 | **失败。** 缺失态原帧中，方法字段名显示为 `Meth…`，第一行的 `onPointerClick` 提示叠在行操作上并盖住删除图标。回放能命中行操作中心点，视觉上仍有遮挡。 |
| 长名称、同资产槽 | 同一 Editor 的内置长名夹具通过两宽度、两状态的悬停提示断言，可辨认 `Receivers/EventTrigger Authoring Receiver With A Long Hierarchy Name`。固定夹具两行同用 `assets/scripts/Receiver.js`，可见 `#3`／`#1`，且分别从槽选择器选中；可用时悬停显示完整槽路径。两次回放均验证 200 px 时 Tab 聚焦方法能显示完整 `onPointerClick`。 |
| 真实作者事务 | 回放通过 Inspector 点击添加组件、开焦点、选择目标、槽与方法、改绑目标并清空下级字段。重选相同值或取消选择新增事务 0。移动 `S3` 到前方，Ctrl+Z 恢复 `S1,S3`，Ctrl+Y 恢复 `S3,S1`，删除监听后撤销也恢复 `S3,S1`。删除脚本槽后仍保留原 ID，撤销恢复可用；保存重开顺序仍为 `S3,S1`。同资产新挂槽 `#46` 后，旧 `#3` 保持 `Missing slot`。编辑回调 0，Play 只读。 |

复验项：修复窄栏提示定位和方法标签后，以同样方式抓取窄栏可用与缺失态，并保留键盘聚焦和删除图标同时可见的原帧。冻结回放已点开缺失行槽选择器并取消，已实际提交现有行改绑目标；仍需补上从 `Missing slot` 选另一有效槽并提交、恢复 `Available` 的端到端断言。同名实体选择器及缺失实体、缺失方法、禁用／故障状态未在本次夹具中实测。Cook 与运行时对账沿用 QA 记录中各自对应的候选证据。

### 复现与证据

从仓库根目录执行下列命令，使用冻结 Editor 的离屏入口。本次固定夹具回放、独立作者真值、内置长名回放的退出码均为 `0`。独立真值输出 `author report matches`。抓帧与 QA 准备阶段同一候选的四张原帧逐一比对 SHA-256，一致。

```powershell
$editor = 'G:/work/github/MEgine/tmp/shared-release-candidates/40a856f/me-editor.exe'
$out = 'G:/work/github/MEgine/tmp/docs-artifacts/task_5b2ac90d'
& $editor --nographics --verify-canvas-event-trigger-authoring "$out/author" --project assets/canvas-event-trigger --scene assets/scenes/ET-06-authoring.mscene.ron
python -B scripts/canvas-event-trigger/reconcile.py --author "$out/author/inspector-authoring.json"
& $editor --nographics --verify-canvas-event-trigger-authoring "$out/long-name"
```

| `$out` 下的产物 | SHA-256 或内容 |
| --- | --- |
| `author/inspector-authoring.json` | `1d4127676e057739ae34e243aa2d3c3f3539e1fce9701a644e2ff77c70e83825` |
| `author/inspector-wide-available.png` | `61f584226c00f622d79cf40ef9f228760d7085bb5678633e960f2f6ad4824b05` |
| `author/inspector-wide-missing.png` | `1e77957cb6b94e4576b34f688628fa5d397b633f73f8cda70a833ee245abd3db` |
| `author/inspector-200px-available.png` | `041926aefd08c149c1edd008447f5b77a6e15010bd1892a8016c25ef8eba8ef2` |
| `author/inspector-200px-missing.png` | `1932a7fef742e7ac30bac1da08b758b38ec8e83e5b0590e50e5bd4c7ecb8f892` |
| `long-name/inspector-authoring.json` | `55e04bb67a8f6fae072319714bf68309093928ad1507fe60a7c2696855762030` |
| `review-wide-available.png`、`review-200px-missing.png` | 两张原帧的 Inspector 裁切图，后者可见行操作遮挡 |
| `author.log`、`author-truth.log`、`long-name.log` | Editor 与独立对账输出 |

提交范围为本任务记录。核对入口 `crates/me-editor/src/headless_canvas/event_trigger.rs`、作者回放 `crates/me-editor/src/headless_canvas_event_trigger_authoring.rs` 和界面 `crates/me-editor/src/inspector_event_trigger.rs`。本次使用 QA 二进制执行走查，未触发构建。
