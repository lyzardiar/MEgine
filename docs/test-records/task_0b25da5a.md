# task_0b25da5a 旧双状态与单 Clip 兼容复核

承接 `task_71a172ce`，供二维方向混合树程序单 `task_355c47ae` 引用。依据 [二维实施前置](../designs/animator-blend-tree-2d-directional.md)、[双状态 §5.2～5.4](../designs/animator-blend-2d.md)、[事件 §5.1～5.2](../designs/animation-clip-events.md) 和 [冻结候选回执](task_b381e379.md#92e9e49-共享-release-复验2026-12-04)。本单只新增此分片。

## 候选与输入

复用 `92e9e49b09e8b9963f34e18b61fb693235c19cfc`，Release x86_64-pc-windows-msvc。候选目录为 `G:/work/github/MEgine/tmp/shared-release-candidates/92e9e49/`。`Get-FileHash` 复算清单和双端均匹配已签收指纹。候选清单的 Git tree 和 Cargo.lock blob 均与该提交匹配。本次执行冻结二进制，未重编译。

| 文件 | SHA-256 |
| --- | --- |
| `candidate.json` | `2a5ce2e646a4971dfceea1ad681ed83a6b90c2164e109d7626bb6fe0a15eda1a` |
| `me-editor.exe` | `be8490d725780af5a047bdaa7e4edac59ae904747d6adfb7a0e94ed04759afc2` |
| `me-player.exe` | `2ad744b1a3be1c35842d8c2ec8ca4c55377e0d8c8b35451a8efcd1639a2e0b58` |

任务基线 `0a8a950304706719c4e796d811f61159cefa98b8` 的 `assets/sprite-canvas-animation/`、`assets/animation-clip-events/`、`scripts/run-animation-event-verification.py`、`scripts/verify-animation-events.py`、`scripts/animation_event_truth.py` 共五个路径经 `git diff --exit-code 92e9e49 HEAD -- <上述路径>` 核对无差异，退出 0。事件脚本逐场景暂存同源夹具，所有宿主均以无头或离屏模式运行。

## 旧双状态与归档读回

Editor 和 Player 均成功读回 `assets/sprite-canvas-animation/scenes/Animator.mscene.ron`、其旧 `Animation.controller.ron` 与 Clip，双端 `legacy.json` 逐字节相同，SHA-256 `d0dde6c55f462772615bd96842507eb10c531b3542b56fae0ba9c4cf299ffe37`。旧边保留 `duration=0.25`，两端 F30 均显示转移当步完成、`transition.active=null`。两端事件摘要的派发、提交、回滚、跳过、告警均为 0，运行样本的动画诊断为空。

| 断点 | 预期 | Editor 实测 | Player 实测 |
| --- | --- | --- | --- |
| F29 | Idle / tick 29 / slice 7。Canvas RGB `(1/30,29/30,0)`、透明度 `11/15`、位置 `(58,29)` | 状态、刻度、切片、位置命中。RGB `(0.03333336,0.96666664,0)`，透明度 `0.73333335` | 同左 |
| F30 | Alert / tick 0 / slice 19，立即硬切。Canvas 恢复 `(1,1,1)`、`1`、`(0,0)` | 全部命中，无活跃混合 | 同左 |

双端属性最大绝对误差 `2.78e-8`。320×180 离屏取样双端每通道偏差均为 0，F29 世界 Sprite／Canvas 中心 RGB 分别为 `(0,255,0)`／`(43,219,0)`，F30 为 `(255,255,0)`／`(255,255,255)`。Editor 原生回放还通过旧 `Legacy/Frozen.timeline.ron` 的 Position／Rotation／Scale 采样和 `Legacy/HeroLocomotion.controller.ron` 的条件转移、触发器消费与 Play／Stop，日志见 `legacy/editor-authoring.log` 的 AN-01 legacy、AN-09、AN-10/11。Player 归档读回结论限于 `Animator.mscene.ron` 及其依赖。

**失败项**。候选 Git tree 缺少 `assets/animator-blend-2d/` 及 Editor 的 `--verify-animator-blend-2d` 入口。Player 对 `BlendDual`、`BlendInterrupt` 的离屏加载均退出 1，`SceneLoadFailed`，OS error 3。两场景及验证入口见 `b3e862668911aa6a31401c57dec76d28b559e112`，`git merge-base --is-ancestor b3e8626 92e9e49` 退出 1。规格 §5.2 的连续过渡和中点离散交接，以及 §5.3 的打断、状态回环、零时长取消及对应 Stop 恢复缺少同源实测。制作人可安排程序核对该提交的合入范围，并在含入口和夹具的新冻结候选补跑两场景。

## 单 Clip 事件与实际送达

两端按四类结构化记录逐行比对，含 `AnimEventSlot2D` 槽位回执和 `AnimEventSummary2D` 结算。13 个双端检查点均与真值一致，每个宿主和对账子进程退出 0。Editor Edit 对照回放退出 0，dispatch、Play VM 和作者写入均为 0。

| 夹具／检查点 | 预期 | Editor 实测 | Player 实测 |
| --- | --- | --- | --- |
| ForwardOnce F0／F60 | 1／5 | 1／5 次送达与提交 | 1／5 次送达与提交 |
| LoopMultiCycle F125 | 11 | 11，F60／F120 均先尾后头 | 11，顺序相同 |
| LargeStepSpeed4 F32／LargeStepMultiWrap F3 | 11／13 | 11／13，跨界无漏发 | 11／13，顺序相同 |
| OnceReplay F90／F160 | 5／10 | 5／10，F61～F90 静默，F91 重发头，F150 尾 | 5／10，边界相同 |
| PauseResume F30／F80 | 3／5 | 3／5，暂停期间无送达，恢复后 F45／F75 送达 Pulse／Tail | 3／5，边界相同 |
| AnimatorSwitch G1／G2 F70 | 5／6 | 5／6，G1 F30 仅目标头，G2 F30 源 `onIdleExitReady` → 目标 `onAttackStart` | 5／6，顺序相同 |
| InvalidTargets F95 | 7 提交、15 跳过、5 告警 | 7／15／5 | 7／15／5 |
| FaultIsolation F60 | 4 提交、1 回滚 | 4／1 | 4／1 |

双端 `ForwardOnce` 实际提交顺序为 F0 `onClipStart("boot")` → F15 `onComboWindow(2)` → 同刻度 `onComboWeight(0.75)` → F30 `onBannerPulse(true)`（slot 2，目标 520）→ F60 `onClipTail(none)`。两端 F1 均无头事件重发。普通 Loop 的 F60、F120 均在同一步先送达 tick 60 的 `onClipTail` 再送达 tick 0 的 `onClipStart`。MicroLoop 双端 F3 实际顺序均为 Tail → Head → Mid → Tail → Head。完整序列、稳定 ID 及接收槽回执见各宿主原始日志。

## 命令与证据

从任务工作树根执行。以下 `$o` 为共享原始证据根路径，原始 JSON、日志和离屏 PNG 均位于该目录。

```powershell
$c='G:/work/github/MEgine/tmp/shared-release-candidates/92e9e49'
$o='G:/work/github/MEgine/tmp/docs-artifacts/task_0b25da5a/92e9e49'
& "$c/me-editor.exe" --nographics --project . --verify-animator-blend-tree-1d "$o/legacy/editor"
& "$c/me-player.exe" --nographics --project . --scene assets/sprite-canvas-animation/scenes/Animator.mscene.ron --animator-blend-tree-1d-trace "$o/legacy/player"
& "$c/me-editor.exe" --nographics --verify-animation-2d-editor "$o/legacy/editor-authoring"
foreach ($n in 29,30) {
    & "$c/me-player.exe" --project . --scene assets/sprite-canvas-animation/scenes/Animator.mscene.ron --width 320 --height 180 --frames $n --headless-capture "$o/legacy/player-f$n.png"
}
python -B "$o/check-legacy.py"
python -B scripts/run-animation-event-verification.py --editor "$c/me-editor.exe" --player "$c/me-player.exe" --out-dir "$o/events" --case forward-f0 --case forward-f60 --case loop-f125 --case speed4-f32 --case multiwrap-f3 --case replay-f90 --case replay-f160 --case pause-f30 --case pause-f80
python -B scripts/run-animation-event-verification.py --editor "$c/me-editor.exe" --player "$c/me-player.exe" --out-dir "$o/events-additional" --case animator-g1-f70 --case animator-g2-f70 --case invalid-f95 --case fault-f60
foreach ($scene in 'BlendDual','BlendInterrupt') {
    & "$c/me-player.exe" --project . --scene "assets/animator-blend-2d/scenes/$scene.mscene.ron" --width 320 --height 180 --frames 44 --headless-capture "$o/legacy/$scene.png"
}
```

末尾两次缺件复现各退出 1，其余均退出 0。旧档取样结果在 `legacy/check.log`，失败日志在 `legacy/BlendDual.log`、`legacy/BlendInterrupt.log`。事件子进程的实际参数、工作目录、退出码和日志映射在 `events/verification.json`（SHA-256 `4870fe4bd27f7d624daf823b6e338952520be8b5ad914a717d3040f7e62c45ae`）和 `events-additional/verification.json`（SHA-256 `165be779f1ee5af4da00f627ac68e47f6a81740daf7115a98075a8ecba3a50a6`）。

上述缺口已由下方 07b42ea 补验；二维合入后的控制组回归仍待执行。

## 07b42ea 实施前补验（2026-12-05）

上文 92e9e49 的缺件失败为历史结果；本节完成当时缺失的两场景复验，保留旧归档、单 Clip 和两份缺件日志。`task_12cddaef` 的 `14c75d08a3b1` 已合入候选主干；`git diff --exit-code 07b42ea HEAD -- . ':(exclude)docs'` 退出 0。候选含修正真值、场景和双端入口，二维方向混合树的运行时代码尚未合入；已有方向混合树夹具不代表实现已合入。供 `task_355c47ae` 引用，二维合入后的控制组由 `task_54e7af1f` 执行。

实际构建提交 `d7ee032093ef11ae28c6836e362b32498f48ca17`，tree `01d072b6dfc5620d37908b5c6e6db23faffd5553`；`07b42ea84afbc80362ee3eb5ee70aa14e172ee5f` 是原始回放标签及候选目录名，其 tree 为 `70b721f3b61e2c048c58acd9c587e30939d9daf6`。两提交仅差四份 `docs/test-records/` 测试文档，业务源码及验证输入一致。Release、`x86_64-pc-windows-msvc`、共享 target。候选目录 `G:/work/github/MEgine/tmp/shared-release-candidates/07b42ea/`：

| 文件 | SHA-256 |
| --- | --- |
| candidate.json | `04aaf896c93e8d365ae61eee729be40ab5044ba1df5209afbe55ed9279787e9c` |
| me-editor.exe | `0df5b966cfdbf79563b87503da12c1bfd3a64f19acac24c7c5fa24b57c1d04e1` |
| me-player.exe | `9ee9c800c85cc3dc86647f7d8a65d5d0c41df6e600e38077eee2f8c70c2e7ba2` |
| me-cli.exe | `3211a2a17be812e2c9a0f190c3324d996c3c230a79b0165a97faa4ce54e31d6f` |
| 修正 truth.json | `dcf0edaf3b96e38e1ef6a94c03f348044a36b55c78d38e8c867b7354fa64815e` |

`cargo build --locked --offline --release --message-format=short -p me-editor -p me-player -p me-cli` 退出 0；既有候选均未包含 14c75d0，故使用受管队列与共享增量缓存构建并冻结。无头对账命令（工作目录为本任务工作树）：

```powershell
python -B scripts/verify-animator-blend-2d.py --editor G:/work/github/MEgine/tmp/shared-release-candidates/07b42ea/me-editor.exe --player G:/work/github/MEgine/tmp/shared-release-candidates/07b42ea/me-player.exe --candidate 07b42ea84afbc80362ee3eb5ee70aa14e172ee5f --out G:/work/github/MEgine/tmp/docs-artifacts/task_0b25da5a/07b42ea
```

退出 0：127 项通过，加载／真值／宿主失败和阻塞均为 0；19 个子进程全部退出 0。Play、Preview、Player 的全部 18 个断点均按规格真值及双端采样对账通过，最大真值绝对误差 `4e-6`（要求 `<1e-5`），非边缘像素检查符合每通道差 `<=1`。以下值为实测代表值，三种运行方式均通过相同真值对账：

| 场景与断点 | 预期与实测 |
| --- | --- |
| BlendDual F0/F29/F30 | Calm、slice 1；F29 位置 `(29,0)`；F30 Focus 权重 `1/30`、slice 2、位置 `(29,2)`，首步连续过渡通过。 |
| BlendDual F43/F44 | 权重 `14/30`／`15/30`；slice 2 → 3，位置 `(22.933332,28)` → `(22,30)`，中点交接通过。 |
| BlendDual F59/F60 | Focus 完成、位置 `(0,60)`；slice 3 → 4，目标态和缺轨基线回退通过。 |
| BlendInterrupt F14/F15/F19/F29 | Charge 权重 `14/30`；打断首步 Dash、slice 3、位置 `(60,6.0000005)`；F19 `(60,30)`；F29 `(60,90)`，冻结姿态和连续过渡通过。 |
| BlendInterrupt F45/F52/F59/F65/F70 | Idle 回环启动；F52 权重 `8/15`、slice 1、位置 `(27.999998,41.999996)`；F59 Idle `(0,0)`；F65 Charge 权重 `1/30`、`(4,0)`；F70 Cancel、slice 4、`(-40,0)`、无活跃混合且 Trigger 消费，零时长取消通过。 |
| 旧 Animator F29/F30 | Idle／slice 7／`(58,29)` → Alert／slice 19／`(0,0)`，旧 `duration=0.25` 仍硬切，三种运行方式通过。 |
| Stop | 三场景作者姿态、脏标记及 Undo／Redo 有序事务 ID 和标签恢复通过。 |

原始回执 `G:/work/github/MEgine/tmp/docs-artifacts/task_0b25da5a/07b42ea/receipt.json`，SHA-256 `22cde615c1cf6950ef7c0784583d8be9db58a156d62d25436e47ed68b3d3cd7b`；同目录保留双端日志、采样与离屏图片。原始 F60 撤销激励在回环期间导致 F52/F59/F65 偏差，作为独立历史观测保留于 `docs/test-records/task_12cddaef.md` 及其原始日志；本次 F46 撤销、F65 重拉、F70 Trigger 的修正事件表通过，未改 Bool 语义。当前无本范围失败项；待二维合入后复跑控制组。
