# 粒子环形缓冲：生产 Cook 与离屏复验

- 候选：a5bea29fff5486ce564e518b7f486231d0fd7975；Windows x86_64，Release，默认特性。candidate.json：`G:/work/github/MEgine/tmp/shared-release-candidates/a5bea29/candidate.json`。
- SHA-256：CLI `b189533e44d4994007c33a4ae97e48e8b6ecae8cf5064d241f86a451f92f1729`；Editor `01e2e0860f45b170751340e6f7c003b5aaeef7fbaa0a21c424858bcc2512adb0`；Player `b4ab8577b91c117bfaa30cbec1fc0cfff92207f2c8d5d0d0aaefe58eba2cb564`。实测三者与候选清单一致。
- 验证目录：`G:/work/github/MEgine/tmp/docs-artifacts/task_4e9f4aa3/`，以下简写为 `$d`。工程包含 LoopUntilReplaced、seed 7、容量 2 的粒子场景。
- 生产 Cook：`me-cli.exe build "$d/project" --target windows --out "$d/package"`，退出码 0；`build.log`。包内 `assets/scenes/Main.mscene.bin` SHA-256 `425af79028737a3193d9cf81c4541a510b658987d44adbc551862a0fbd923207`。包内 Player SHA-256 与候选一致。
- 实际加载 BIN：包 manifest 的 startup_scene 为 `assets/scenes/Main.mscene.bin`。删除包内 RON，运行 `me-player.exe --project "$d/package" --headless-capture "$d/player.png" --frames 7 --width 640 --height 360`，退出码 0；Vulkan，AMD Radeon RX 6800 XT，`player.log`。再暂移 BIN，同命令退出码 1，报 `StartupSceneMissing`；见 `missing.log`，随后恢复 BIN。图 `player.png` 为黑底中央白色方形粒子，640×360；仅验证基本渲染，不代表 UI 走查。
- 固定步差异：上述 Player 的默认步长不是契约的 0.125 秒；F7 日志为 ID 0、alive 1，因此不能与 PRB F7 对账。Player 日志未给逐粒子年龄和替换序列，未完成作者与 Cooked Player 的逐步对账。

## 定向证据与覆盖

复用 `G:/work/github/MEgine/tmp/docs-artifacts/task_cb831a8c/` 下历史日志：`94ebec8/prb-vfx.log` 7 通过、`94ebec8/prb-author.log` 3 通过、`aaf6eef/prb-archive-public.log` 3 通过、`fc5dba9/prb-extreme.log` 1 通过。这些为对应历史提交的测试结果，不是冻结候选双端实测。原 `94ebec8/prb-archive.log` 编译失败，退出 101；后续 public 探针成功不能抹去该失败。

- PRB-01～03：历史固定步、随机 ordinal 测试通过；候选 Cooked Player 双端逐帧未覆盖。
- PRB-04～08、10：历史各项模拟测试通过；候选 Cooked Player 未逐项复验。混合有限初态历史证据为出生 `[2,5,6,8,12,14]`，替换 `[2→6,5→8,6→12,8→14]`，终态 `[12:1,14:1]`；非候选 Player 对账。
- PRB-09：历史旧档和往返 public 探针 3 通过；候选旧档双端逐步和局部 F5/F6 未复验。
- PRB-UE-01/02/05：历史作者测试覆盖 360/200 宽的控件矩形、命中、部分键盘与 Tab；冻结候选截图、错误换行/滚动及完整键盘流程未复验。
- PRB-UE-03/04/06：历史作者测试覆盖模式切换、无效范围、事务、Undo/Redo 的部分断言；保存重开、Prefab、预览状态等未全覆盖。
- PRB-UE-07/08：历史作者预览测试覆盖循环模式 F5 暂停、全局 Play/Stop 后恢复和 F6/F7 ordinal；其他模式、无效草稿、年龄与局部 F5/F6 的候选执行未覆盖。
- PRB-UE-09：历史 public 探针覆盖旧档及修复/拒绝；候选界面加载和修复重开未复验。

验收结论：未通过完整验收。需要固定候选的逐步粒子探针或等价无头驱动、双宽正常输入路径及 UI 离屏截图，补齐上述缺口后重测。工作树当前 HEAD 与候选不同，不能把当前源码编译的结果归属于候选。
