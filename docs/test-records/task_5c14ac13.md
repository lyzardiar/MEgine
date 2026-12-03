# task_5c14ac13 多边形碰撞体候选驱动同步与定向复验

在原任务分支 `agentcrew/task_5c14ac13` 将 `fd2f1e9` 与主干 `f36763dd0827a7a1605bc1ad4a7ed5df5c838230` 同步。唯一手工冲突为 `scripts/verify-polygon-collider-2d.py`。保留已签收的 `19c6f8a` 驱动，解决后 blob 为 `d28a93f8b8fb1f4d35e5e414d8489e61d5036c0b`，与主干一致。`docs/testing-batches.md` 自动合并并保留原 `2b68222` 候选台账。共享 Rust 回归沿用 `task_2d60bbd5` 划分，由 QA 批次执行。

## 定向验证

证据位于主工作区 `tmp/docs-artifacts/polygon-collider-2d/task_5c14ac13/producer-261/`。以下命令在任务分支根目录执行，`$root` 为主工作区 `tmp/docs-artifacts/polygon-collider-2d` 的绝对路径，`$frozen` 为其 `task_5c14ac13/fd2f1e9`，`$out` 为其 `task_5c14ac13/producer-261`。

- `python -B scripts/verify-polygon-collider-2d.py --help` 退出 `0`。`driver-help.log` 保留命令输出。
- `python -B "$root/task_2d60bbd5/directed-replay.py" (Get-Location).Path $frozen $out` 退出 `0`，11 个场景断言通过。正常回放驱动退出 `0`，PC-01～08 全通过，两档各有 21 张图。10 个故障注入场景的驱动均退出 `1`，验证保存件、宿主、断言、帧、魔数或候选来源不符时阻断。两档 Editor 先于 Player，Player 显式加载主档保存件。PC-07 保存件及加载副本 SHA-256 均为 `da53f2819acc58b680ef0226f11edc0ebcb0603f9287ac64388d7b1c23356814`，PC-08 旧回执中的实际重存魔数及 schema 为 `MSCENE40` 和 `40`。回放用留存的真实报告、PNG 与归档作输入，子进程由测试替身提供。[定向回执](../../tmp/docs-artifacts/polygon-collider-2d/task_5c14ac13/producer-261/directed-88c733d6/directed-receipt.json)，SHA-256 `0103de978e28d78ecfa873f010dd4414245174976cb0333cca6017bdb602faac`。
- `python -B scripts/verify-polygon-collider-2d.py --editor "$frozen/me-editor.exe" --player "$frozen/me-player.exe" --candidate "$frozen/candidate.json"` 退出 `2`，源码预检以 `Tracked build or fixture inputs differ from the candidate` 拒绝将旧候选用于同步后的源码，未起宿主。见 `candidate-source-reject.log`。

## 原失败与待批次验证

- 原 `d4b5d59` 回执保留，`fd2f1e9` 总回执在同一证据根的 `fd2f1e9/evidence/final-qa.json`，SHA-256 `7ce531e0d3ca9fd73ba8abdc2d117f36f3b5aff7b56dbee46dce78ce71210ccc`。旧候选的 me-physics／me-scene Release 库回归命令退出 `101`，分别为 64/64 与 268/270。失败的两个 Prefab 测试涉及 Scrollbar 绑定。原 2D 关节驱动退出 `1`，JU-12 的作者场景名不符。同步时已纳入 Prefab 夹具修复 `04d7e1c` 与 JU-12 修复 `c2b14ed`。两项修复在本次合并树上的原生命令实跑仍待批次验证。
- 本次未重建 Release 双端。待同一当前集成提交冻结候选后，按 [PolygonCollider2D §6](../designs/polygon-collider-2d.md#6-执行分工和证据) 执行正式 PC-01～08 及受影响的共享、旧物理与关节回归，逐项登记真实退出码。后续视觉使用签收的同一 Editor 与两档取证。
