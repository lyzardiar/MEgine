# Canvas 拖放双端验收记录

任务 `task_d4f324bc`。验收依据为 `docs/designs/canvas-drag-drop.md` §4.2、`docs/designs/canvas-drag-drop-ue.md` §4.3、`assets/canvas-drag-drop/repros/visual-truth.json` 与前三项上游回执。

## 候选与判定

本次**未取得正式批次通过结论**。QA 工作树以启动时的远端集成分支 `origin/rewrite/v2` 提交 `3ab8d0f9cf16927d1b8b322234a75e7ce20c273e` 测试。远端 `main` 为 `35136de2abb3e12b8db41807f030dd4621dd4684`，仅有初始提交。QA 测试起点包含 DD-01 修复 `b9ab925`。核验期间，Player 的 DD-04.9 修复 `c6212ca` 通过 `5d578b6` 合入集成主线。最后检查的集成主线为 `318231b86e463bff7e221d55b5f61676c3c794ef`。检查远端任务分支、共享候选清单和知识归档均未找到 `task_53550961` 的冻结交付，`task_fc0d6af8` 远端头 `d48bab5fb47bef35af0f86cd72b0db4ddf19cf52` 的祖先检查退出 1。按统筹规定的合入顺序，本单未提前冻结 Release。

历史对照复用 `tmp/shared-release-candidates/b13f91f/candidate.json` 的 Windows x86_64 MSVC、locked Release，提交 `b13f91f7b28d95376fdb42bf5d0a799d66a9a2af`，tree `3ef57bc821d117a1e5d3b3ae904f2a3eda7bf572`。拖放夹具目录通过 `git diff --name-only b13f91f HEAD -- assets/canvas-drag-drop` 核对无差异，当前锁文件指纹与历史清单一致。该候选早于 DD-01 修复。以下相对产物路径以共享主工作区根目录为基准。

| 产物 | SHA-256 |
| --- | --- |
| `tmp/shared-release-candidates/b13f91f/candidate.json` | `1620d866c9c9b16bd57959fb0c6e4050c7c0a72a10df1adb67b4dccb8225c17f` |
| `tmp/shared-release-candidates/b13f91f/me-editor.exe` | `df7849b4ba141de00a648d990b6629b0d2dec6ebb1b2cc0d337cf62e23c5a039` |
| `tmp/shared-release-candidates/b13f91f/me-player.exe` | `1690de2212bde912a467a0987ffb7f82b498f043d694c4ba105b3764ea820099` |
| `tmp/docs-artifacts/task_d4f324bc/b13f91f-control/control.json` | `f1c1a2fa37581538342064fab1e8998d91099b590a6b2fe72cd47ccecb06e4ef` |
| `tmp/docs-artifacts/task_d4f324bc/b13f91f-control/pixels.json` | `ae067fae3a001206b95fd545e2026d2fb0194efbd53b1df5a4ca779a549155a2` |

## DD-01～08 历史候选证据

Editor 原始回执位于 `tmp/docs-artifacts/task_e5c466e8/dd-editor/`，复现命令为 `me-editor.exe --nographics --verify-canvas-drag-drop <输出目录>`，包装器退出 1。复用原来的 DD-04 Player 两档日志，本次另执行 DD-01、02、03、05 的八组 Player 回放，进程均退出 0。对账保留原顺序和行数。候选路径沿用上表，在带有夹具的工作树根目录运行。

```powershell
& "$C/me-player.exe" --project . --scene assets/canvas-drag-drop/scenes/Main.mscene.ron --width <W> --height <H> --frames 0 --canvas-event-script "assets/canvas-drag-drop/repros/<ddNN>-<720p或540p>.ron" --headless-capture "$E/<ddNN>-<分辨率>.png"
python "$E/control.py" $E G:/work/github/MEgine
python "$E/resolutions.py" $E G:/work/github/MEgine/tmp/docs-artifacts/task_e5c466e8
python "$E/archive.py" G:/work/github/MEgine/tmp/docs-artifacts/task_e5c466e8/dd-editor $E
python "$E/pixels.py" $E G:/work/github/MEgine
```

`C` 为历史候选目录，`E` 为 `tmp/docs-artifacts/task_d4f324bc/b13f91f-control/`。控制组采集脚本退出 0，逐项业务断言见下表。像素脚本用回放前缀抓取目标步，退出 1，52 张离屏帧均正常生成。112 个 RGBA 断言中通过 90 个、失败 22 个，逐点坐标、预期、实测和原命令在 `pixels.json`。

| 用例 | 1280×720 与 960×540 历史对照 |
| --- | --- |
| DD-01 | 点击、阈值捕获、重叠区唯一投递的离散事件双端一致。Editor 旧断言把 Begin 的提交计数 0 当作失败，正确语义与上游修复见 `task_0efebe71.md`。Player 零初跳边界内有幽灵、边界外为黑，幽灵内部颜色未达夹具真值。 |
| DD-02 | 双端离散事件一致。Player 所抽拒绝色、内层唯一高亮、模态遮挡像素均符合夹具，拒绝区四钩子为零。 |
| DD-03 | 双端离散事件一致。越界释放后首次回点成功，两档空白处幽灵取色未达夹具真值。 |
| DD-04 | 第 3 步 Equip 失活同帧穿透，第 4 步禁用源后抑制输入。第 9 步 Editor 记录 `Bag.Exit → DragAbort(<despawned>)` 且无幽灵。Player 仍显示 #103，继续保持捕获和悬停，第 11 步发生 `Bag.Drop`。两档第 9 步源色实测 `[255,184,82,255]`，期望黑色，Bag 仍为接受色。第 10 步 Bag 仍为接受色，第 11 步源图元仍在。 |
| DD-05 | 双端离散事件一致。竖拖滚动与横拖捕获互斥。第 7 步跨裁剪框五个内点非黑、外点为黑，五个内点的颜色均未达夹具真值。 |
| DD-06 | 历史 Editor 内部探针通过，场景 16 个作者实体，幽灵不入档。两份 RON 同为 `d2d5c61d941e46c852c7a462c1d5de5c1f6d8f1b6c29860e386faa4212c6e064`。BIN 与作者 RON 的 DD-01 回放 211 行逐行相同。v18、v19 各自迁移前后像素相同，本单核对留存 Trace 分别 6 行和 2 行全等。未补做历史版本引擎的独立对照。 |
| DD-07 | 历史 Editor 内部探针通过。按住拖动时 Stop 静默清除捕获、按键和幽灵，恢复作者场景、dirty 和编辑视口，Undo/Redo 有效，二次 Play 首点正确。见 `dd07-second-play.log` 与 worker PASS 行。 |
| DD-08 | 十组双端完整 Trace 全部失败，第一处均在第 14 行的重复快照。双端各自跨分辨率均逐行相同。拿掉三类快照后，DD-01、02、03、05 的有序事件一致，DD-04 两档仍有真实分歧。该诊断不替代原 DD-08。 |

幽灵色差和 DD-04 持有状态分别记账。DD-01／03 的幽灵像素为 `[66,139,225,255]`，夹具为 `[57,119,191,255]`。DD-05 为 `[206,152,57,255]`，夹具为 `[176,130,50,255]`。值与线性空间混色的结果相符，需正式候选复核后按渲染契约定责。

## 集成源码起点 Release 复验

核验期间由 `task_d77c1f64` 冻结的 `tmp/shared-release-candidates/3ab8d0f/candidate.json` 与本 QA 工作树源码、tree `8f94bb677d58a046fa6555a4a274c85848a41093`、锁文件和 Cargo.toml 一致。其目标为 Windows x86_64 MSVC，locked/offline Release；原构建退出 0，本单直接复用。该版本含 DD-01 修复，早于 Player DD-04.9 修复。

| 文件（相对 `tmp/shared-release-candidates/3ab8d0f/`） | SHA-256 |
| --- | --- |
| `candidate.json` | `4ccb7501f0c7ba224d474935331ddca26eaaf96387080ec6ec7a1b7ef806c0ff` |
| `me-editor.exe` | `ab7fc3451900fa45db25217904de3142885ae0b3efd47864af6d671157d1ed40` |
| `me-player.exe` | `0d301997fd99a63d99c905fb448e055fbba2e48f939faa7d449cba8dbca14160` |

在 QA 工作树根目录运行 `python "$E/verify.py" $E "G:/work/github/MEgine/tmp/shared-release-candidates/3ab8d0f"`，其中 `E=G:/work/github/MEgine/tmp/docs-artifacts/task_d4f324bc/3ab8d0f-control`。完整命令和退出码分别保存在各项的 `.command.json` 和 `.exit`。驱动退出 1，结果清单 `reconcile.json` SHA-256 为 `044c5dc0a32378450361746a16158dd317f378740ff1b1e6cc67a55e679caa4c`。

- **DD-01 修复经 Release 验证**。Editor `--nographics --verify-canvas-drag-drop <目录> --canvas-drag-drop-dd01-only` 退出 0，两档均通过。完整双端 Trace 对账中，DD-01、02、03、05 两档各逐行全等，对应每份 112、211、135、119 行。十次 Player 进程均退出 0。
- **DD-04 与 DD-08 仍失败**。两档在第 113 行首次分歧。Editor 当步记录 `Bag.Exit(<despawned>)`，Player 仍为 `DragCapture`。两档完整 Trace 各为 Editor 145 行、Player 149 行。Player 的 W 回放复现属于修复前版本。
- **P1 · DD-04 Editor 规格断言失败**。完整 Editor 入口退出 1，报 `dd04: missing or out-of-order event cancel: reason=ReceiverInvalid`。`editor/dd04-{720p,540p}.log` 显示 I 步有 `Bag.Exit → Potion.DragCancel(ReceiverInvalid)`，W 步有 `Bag.Exit → DragAbort(<despawned>)`。两步均缺少规格 §4.2.1 要求先输出的 `Canvas cancel: reason=ReceiverInvalid`。请程序检查共享输入终止路径和 Trace，核对通知语义与顺序后重跑完整入口。
- **DD-06/DD-07 单项探针通过**。`editor/editor.log` 还记录挂载、撤销、徽标、200 px Inspector 以及 Esc／右键／失焦通过。两次 RON 保存的 SHA-256 同为 `723f2c65ea3addf8715e458e9e05eb4d0908b3e160efb394b8dfe978c7d81cb2`。DD-01 RON/BIN 112 行全等。v18、v19 各按原版／迁移版比对，像素获 Editor 探针通过，留存 Trace 分别 6 行、2 行全等。对账文件为 `archive.json`。
- **Player 像素复验**。`python "$E/pixels.py" $E G:/work/github/MEgine` 退出 1。52 张离屏帧的 112 个断言仍为 90 过、22 失败，与 `b13f91f` 的差异点相同。报告 `pixels.json` SHA-256 为 `28f24a517b677f31b2e7364419f407a3e5e5e50ad8422eb6b46ec619b61b454c`。其中 14 个幽灵内点色值与几何轮廓分开判定，8 个失败像素来自修复前的 DD-04。

## CDDU-01～12 证据边界

| 编号 | 实测判定 |
| --- | --- |
| CDDU-01 | 当前架构和资产门禁通过。DD-06 历史回执确认幽灵零入档。以 `d7ee032..50adf632` 核对拖放交付，`controls.rs` 净增 0 行，`scene_ops.rs` 净减 4 行，`transaction.rs` 无差异。没有单独取证接收区状态色与作者属性。 |
| CDDU-02 | 历史 Editor 同实体双挂、自动 RectTransform、对称 Undo/Redo 和两个徽标探针通过。 |
| CDDU-03 | 历史 Editor 通过频道裁剪与全空白列表归一探针。缺失槽恢复及射线快捷修复未取得专项运行证据。 |
| CDDU-04 | 历史 DD-01 阈值前点击和升级后的颜色恢复有回执。内部幽灵色偏离夹具。升级后拖回原钮的分支未取得独立证据。 |
| CDDU-05 | 历史 DD-05 正交互斥与滚动几何通过。DD-01 滚轮保持捕获和悬停有 Trace。双轴回退及滚轮遮住源的专项待补。 |
| CDDU-06 | 两档零初跳边界和跨遮罩空间范围符合采样条件。幽灵色未达真值，源槽滚出视口的专项待补。 |
| CDDU-07 | 历史 DD-01/02 重叠、内层唯一和模态阻断获离散事件与 Player 像素证据。 |
| CDDU-08 | 历史 DD-02 两档被拒目标呈拒绝色，接收四钩子为零，匹配目标事件与投递守恒。 |
| CDDU-09 | 历史 DD-04 两档失活穿透和源禁用路径有回执。Player 源销毁失败。禁用色专项待补。 |
| CDDU-10 | 历史 DD-03 越界后首点通过。Editor 的 Esc／右键／FocusLost 内部取消探针通过，日志在 worker PASS 行。 |
| CDDU-11 | 历史 Editor DD-06/07 内部门禁通过，包括作者状态、档案兼容和 Stop 恢复。 |
| CDDU-12 | 历史 Editor 的 880×640、200 px Inspector 通过 25 个控件布局以及 Q/W/E/R/T/F/Delete/Backspace 焦点门禁。无独立窄栏像素回执。双端逐行对账失败。 |

## 本轮源码测试

当前工作树的日志位于 `tmp/docs-artifacts/task_d4f324bc/current-3ab8d0f/`。

| 命令 | 退出码与结果 |
| --- | --- |
| `python scripts/check-arch.py` | 0，26 个 crate 通过、45 条软上限告警。 |
| `npm.cmd run check:asset-meta` | 0，119 项、0 错误。 |
| `cargo test --locked -q -p me-ui -p me-scene -p me-ui-bridge -p me-script -p me-editor -p me-player -- drag_drop` | 首轮 101，`me-script` 链接前出现 9 项 `me-platform` API 编译错误。当前 `me-platform` 源码含对应实现，已刷新相关文件时间戳以触发受管共享缓存更新。 |
| 同上，刷新共享缓存后重试 | 0，17 项通过、0 失败，包含归档、绑定、输入协调及脚本回滚。原始输出在 `drag-drop-retry.log`。 |
| `cargo test --locked -q -p me-editor -- game_canvas_ --nocapture` | 0，9 项通过、0 失败。覆盖固定步 Tab 只按固定 dt 推进一步、文本／IME、游戏视图输入归属、Esc 后首点、失焦与 Stop 恢复。此前在 `d7ee032`／`8c77a32` 的固定步 Tab 失败，本轮在 `3ab8d0f` 未复现。原始输出在 `editor-input.log`。 |
| 复用专项重试生成的 Player 测试程序，参数 `focus_lost_discards_queued_and_late_text_and_keys_but_applies_geometry` | 0，1 项通过、0 失败。使用 `CREATE_NO_WINDOW` 执行，程序为共享 `target/debug/build/me-player/928fb5bc028a87eb/out/me_player-928fb5bc028a87eb.exe`，SHA-256 `5710e14bbeeaca327a27779499a9f60bb548e954f773f55caf4af45de21918dc`。日志为 `player-input-prebuilt.log`。取得等价结果后取消本单重复排队的 Player Cargo 调用。 |

## 合入修复与流转

已复核 `task_ded7a4ea` 的 Debug Player 定向回执和两档原始日志。W 当帧记录 `despawned_id=103` 和 `Bag.Exit → DragAbort(<despawned>)`，第 10～11 步零点击零投递。两档日志也都缺少 `Canvas cancel: reason=ReceiverInvalid`，与 Editor 的规格差异一致。上游 6 次进程与驱动退出 0，18 个像素断言通过，证据为 `tmp/docs-artifacts/task_ded7a4ea/`。命令见 `git show 5d578b6:docs/test-records/task_ded7a4ea.md`。

正式冻结 `task_53550961` 批次后，以同一候选重跑 DD-01～08、CDDU 未覆盖项及双端 Trace，并补齐 200 px Inspector 像素证据。向 `task_56a2173a` 交接诊断用 `3ab8d0f` Editor 路径和指纹见上表，完整原始证据在 `tmp/docs-artifacts/task_d4f324bc/3ab8d0f-control/editor/`，采样在同级目录。正式视觉走查使用批次交付的 Editor 路径、SHA-256 和同版无头原始证据。

## 6bf8a3e 获批候选复验（task_d4f324bc）

结论：**未通过，不放行 task_56a2173a**。使用制作人指定候选 `6bf8a3eece9a5ed891de11951177e576213c6b72`，未重复构建。当前工作树 HEAD `b1e03466481714dcd2da834aaee45a3980a9ff91` 和本机远端集成引用 `64e96194984d91567c74305ce86166d812222500` 已推进；本次判定只适用于获批快照，不宣称为当前主干的整版验收。候选到工作树在 Canvas、场景、Player、夹具及 Cargo 锁文件等指定路径无差异，其他音频和本地化源码有差异。

候选清单 `G:/work/github/MEgine/tmp/shared-release-candidates/6bf8a3e/candidate.json` SHA-256 `c03d2a5048884e0a1aa641025f5684715f1ab7dfc89a78a207584d61884a5a90`；Windows MSVC x64 Release、locked/offline，构建退出 0。实物复算 Editor SHA-256 `a8f64edd664855a2fb1d142e1de52ab7c5cf250db79659e64fdbe092a19ea97f`，Player `f28a6fcc7df76e2969b1683fa9e26719bba9243c564310c42dda1b5115fd7607`，CLI `fbd2184e6633deec9b81df53f0386448020413552aab70898b7f61bb6f85fd7a`，与清单一致。原始证据根目录 `G:/work/github/MEgine/tmp/docs-artifacts/task_d4f324bc/6bf8a3e/`。

- DD-01～03：双端、720p/540p 每组分别 112、211、135 条 CanvasTrace，逐行一致，回放退出 0；DD-01 专项 Editor 退出 0。DD-03 越界后首点有回执。
- DD-04：两尺寸双端各 145 条逐行一致；Equip 失活穿透、源失能以及 W 当帧销毁源后 `Bag.Exit → DragAbort(<despawned>)` 有轨迹，第 10～11 步无残余误投递。**失败：**两种失效路径均缺少其前的独立 `Canvas cancel: reason=ReceiverInvalid`。规格 `docs/designs/canvas-drag-drop.md:237`，验证断言 `crates/me-editor/src/headless_canvas/drag_drop/truth.rs:112`，相关取消路径 `crates/me-ui-bridge/src/canvas_drag_input.rs:170`、`:218`。最小复现：在仓库根运行 `G:/work/github/MEgine/tmp/shared-release-candidates/6bf8a3e/me-editor.exe --nographics --verify-canvas-drag-drop G:/work/github/MEgine/tmp/docs-artifacts/task_d4f324bc/6bf8a3e/trace/editor`；退出 1，输出 `dd04: missing or out-of-order event cancel: reason=ReceiverInvalid`。例如 `trace/editor/dd04-720p.log` 第 52～53、113～114 行仅有 Exit 和 DragCancel/DragAbort。交程序修复并重测。
- DD-05：双端两尺寸各 119 条逐行一致、回放退出 0。DD-08 的十组 DD-01～05 原序逐行对账成立，但不能覆盖 DD-04 自身缺失的共同事件，整体门禁失败。`trace/reconcile.json` SHA-256 `aa10b624b63b17326e1453249305741ee908dc9ec60e8df5b07d34c758c1fc87`。
- DD-06/07：同版 Editor 内部探针日志 PASS：幽灵零入档、BIN 回放、历史档迁移及 Play/Stop。RON 双存均为 `8f0aa0ed42f8c3644ccb3055b76d7102b43b41ecf268995f5c2fcb898919acbf`。完整包装器仍退出 1，不能将内部 PASS 当作完整验收通过。
- CDDU-01～12：保留上文各项的具体证据边界；同版 Editor 的作者探针覆盖同实体双挂、Undo/Redo、徽标与 200 px Inspector 布局，取消专项覆盖 Escape/右键/失焦。两尺寸 Player 的 52 个离屏帧、112 个像素断言中 98 通过、14 失败，失败为幽灵颜色；`visual/pixels.json` SHA-256 `d3272dced4bd7fc52ee0fc62ceab07e571e53c8468726d9bf48f387b063f2c8b`。CDDU-03 缺失槽/射线修复、04 拖回原钮、05 双轴回退/滚轮遮源、06 源槽滚出、09 禁用色、12 的 880×640/200 px Inspector 像素仍未取得独立证据，不能判通过。
- 固定步 Tab：上游在 d7ee032 与 8c77a32 同断言失败；本记录上文 `3ab8d0f` 源码定向 9 项通过。获批候选 Release 的 Shift+Tab 生命周期回放通过（`editor/reverse-tab-release.log`），不等价于在该候选重新执行普通 Tab 单测。本轮相关源码测试日志仅有队列等待，不能报通过。

复现双端矩阵：`crew-build -- python G:/work/github/MEgine/tmp/docs-artifacts/task_d4f324bc/6bf8a3e/trace/verify.py G:/work/github/MEgine/tmp/docs-artifacts/task_d4f324bc/6bf8a3e/trace G:/work/github/MEgine/tmp/shared-release-candidates/6bf8a3e`；原报告记录完整入口退出 1，单独 DD-01 退出 0，十个 Player 回放退出 0。各命令与日志在同目录。修复并完整通过后，视觉单应复用上述 Editor 指纹及同版原始回执。

## 28016e3 获批候选复验

结论：**DD-01～08 的现有自动门禁通过；CDDU 全矩阵尚未证实，不放行 task_56a2173a。** 本轮按制作人指定复用候选 `28016e38e00e8e046356016c475e335ce81f3bf0`，不重建。验收工作树 HEAD 为 `d038b75f75ce43665332cac3cfa71241e8b3c366`，集成引用 `origin/rewrite/v2` 为 `1f3bc3a0b0aadc6f5aa6c15a7c4a32045c1ddfe3`；本次只判定指定快照，非当前集成版本。夹具 `assets/canvas-drag-drop` 与候选无差异。工作树锁文件已变化，脚本改为核对候选 Git 对象的锁文件和 Cargo.toml，均匹配清单。

共享根 `G:/work/github/MEgine/` 下的 `tmp/shared-release-candidates/28016e3/candidate.json` SHA-256 `9ea89ee0a79e016bf6036c48cbb5e364ca7ec15547006af15a7aae98af78f57f`；Editor `1309630912295a5a210d8f709ae696b01ec797872a3bf8697cbee44c0cf585ab`，Player `60b9d8fc8b8a34e717fb1a786862c7521a134e4769018260ccebd859bd8c502a`，CLI `6b1fa137053f8b8d2dfd7eefcce963e4bf8e9f95b9f687f82c3b241da020d91b`；清单及三端实物复算一致。配置为 Windows x86_64 MSVC、locked/offline、默认特性 Release，原构建退出 0。

证据根目录 `G:/work/github/MEgine/tmp/docs-artifacts/task_d4f324bc/28016e3/`，以下命令在本工作树根运行，脚本仅运行冻结二进制，无编译；输出进程使用 `CREATE_NO_WINDOW`：

```powershell
python G:/work/github/MEgine/tmp/docs-artifacts/task_d4f324bc/28016e3/trace/verify.py G:/work/github/MEgine/tmp/docs-artifacts/task_d4f324bc/28016e3/trace G:/work/github/MEgine/tmp/shared-release-candidates/28016e3
python G:/work/github/MEgine/tmp/docs-artifacts/task_d4f324bc/28016e3/visual/pixels.py G:/work/github/MEgine/tmp/docs-artifacts/task_d4f324bc/28016e3/visual G:/work/github/MEgine
```

两命令均退出 0。第一个脚本先执行 Editor `--nographics --verify-canvas-drag-drop` 和 DD-01 专项，再以 `--headless-capture` 执行 Player 十个回放；各进程均退出 0。Editor/Player 的 DD-01～05 在两尺寸分别为 112、211、135、147、119 条 CanvasTrace，均保序逐行全等，各端两尺寸也逐行相等。报告 `trace/reconcile.json` SHA-256 `1a7da53f8c4214437b5b074ff2b194b5dbe6d54c8dd2eb6dd6135a8934d3a063`。DD-04 的 Player 720p 第 9 步明确 `despawned_id=103`，随后依次为 `cancel: ReceiverInvalid`、Bag.Exit、`DragAbort(<despawned>)`；两端两尺寸一致，后续残余输入无投递。DD-03 越界后首点和 DD-05 互斥由回放及内置真值断言覆盖。DD-08 对账通过，不能替代下列未覆盖的 CDDU 子项。

52 张 Player 离屏帧的 116 个固定 RGBA 检查全部通过，包括旧候选失败的 14 个幽灵色采样和 DD-04 清场；报告 `visual/pixels.json` SHA-256 `bea5ebd2c7352f47ed5ccb4c335b03ef5be85ab9f29d7cd6d5a22c24e8e8bd0e`。Editor 同版 DD-06/07 worker PASS；两份 RON SHA-256 均为 `8f0aa0ed42f8c3644ccb3055b76d7102b43b41ecf268995f5c2fcb898919acbf`，RON/BIN 的 DD-01 均为 112 行且相等；v18/v19 原版与迁移版分别 6/2 行相等，像素由内置探针检查。Stop 静默清场、恢复及二次 Play 有内部断言。

| CDDU | 本候选结果与边界 |
| --- | --- |
| 01 | 幽灵零入档由 DD-06 通过；架构门禁和净增行沿用上文历史证据，接收区状态色不改写作者属性未有独立本版运行证据。 |
| 02 | 同实体双挂、自动组件、Undo/Redo、徽标的 Editor 作者探针通过。 |
| 03 | 频道裁剪与全空白归一探针通过；Missing 重连及射线快捷修复缺专项运行证据。 |
| 04 | 阈值前点击、升级状态和像素通过；升级后拖回原按钮释放缺独立证据。 |
| 05 | 单轴 AxisSplit 和滚动几何通过；双轴回退及滚轮遮住源的专项缺证据。 |
| 06 | 零初跳和跨遮罩采样通过；源槽滚出视口缺专项证据。 |
| 07 | 重叠、嵌套和模态阻断的事件及像素通过。 |
| 08 | 拒绝色、钩子和投递守恒由回放真值及像素通过。 |
| 09 | 失活穿透、禁用及销毁源、幽灵清场与残余输入通过；disabled_color 缺专项像素。 |
| 10 | 越界后首点及 Esc、右键、失焦和残余松键的内部探针通过。 |
| 11 | 同版 DD-06/07 探针通过，范围如上。 |
| 12 | 880×640、200 px 的 25 控件几何和焦点键门禁内部通过，双端双尺寸 Trace 全等；缺独立窄栏 PNG 像素证据。 |

**首个剩余未满足项为 CDDU-01 作者属性不变的独立运行证据缺失**，不是已观察到的产品断言失败；接续应给冻结候选增加可复用无头验证或由程序提供带相同输入与产物指纹的回执，再补上表缺项及 880×640 窄栏离屏帧。最小现有入口为上述第一条命令，查看 `trace/editor/editor.log` 的 authoring 和 DD-06 PASS；它不输出作者色前后值，故仅凭退出 0 无法证明该子项。视觉单待缺口补齐后使用上述 Editor 指纹及同目录原始回执。

固定步 Tab：保留上游 d7ee032/8c77a32 同断言失败及本记录上文 3ab8d0f 的 9 项通过；本轮未重新运行该源码单测。`task_53550961` 的 6bf8a3e Release Shift+Tab 专项通过并非本候选普通 Tab 的独立结果；本候选普通 Tab 实测状态未更新。

## 28016e3 CDDU 补验（制作人返工）

复核候选清单及 Editor、Player 实物 SHA-256，均与上节一致。工作树 HEAD `07cde86be4bcab4030a78fef0e0f4648faab9a17`、`origin/rewrite/v2` `2e3907f0b522d24f5b1bb6970d79b66b8d28a748`；仍按指定冻结版本测试，不编译。保留上节 DD-01～08 和 116 像素通过回执。本轮原始脚本、隔离 RON、命令、日志和离屏 PNG 均在共享根 `tmp/docs-artifacts/task_d4f324bc/28016e3/supplement/`。

**首个实际失败：CDDU-09 禁用色与夹具真值不符。** 在工作树根运行 `python G:/work/github/MEgine/tmp/docs-artifacts/task_d4f324bc/28016e3/supplement/disabled-truth.py`，退出 1；调用同版 Player 的八次无头进程均退出 0。该脚本直接按 `visual-truth.json` 的 disabled 补充回放，720p 的 `(812,216)` 和 540p 的 `(609,162)` 在 Key(X) 后四步均实测 `[91,91,97,255]`，期望 `[73,73,77,255]`、容差 3，8/8 失败。最小复现是单步 `Key(X)`；完整命令和逐步值在 `disabled-truth.json`，SHA-256 `90155fd61583ce99c5ddc5b29cb2e6d3b043c58c95c1080d06c70cd86a91a951`。四步末尾 `RejectedDisabledTarget`、四钩子均为零、幽灵清除；色差归因需程序核对渲染混色契约与真值，不预判修哪一侧。不得放行 task_56a2173a。

| 补验项 | 实测结果与剩余边界 |
| --- | --- |
| CDDU-01 | 回查冻结源码 `crates/me-editor/src/headless_canvas/drag_drop/replay.rs:159-173`：DD-07 在拖入 Bag 后捕获场景，逐实体比较全部 `UiImage` 与拖前值，断言相等；此前同版完整入口退出 0、`trace/editor/editor.log` 的 DD-06/07 PASS 可证明该状态切换未写作者色。 |
| CDDU-03 | 现有作者探针执行频道清洗但没有删除引用实体、Undo 重连或射线快捷修复驱动，也没有对应 PASS。复现入口 `me-editor.exe --nographics --verify-canvas-drag-drop <新输出目录>` 退出 0 仍不覆盖此两项。所需探针：稳定 ID 删除目标、断言 Missing、Undo 后检查重新绑定，并对无射线图元实际点击修复按钮及检查结果。 |
| CDDU-04 | `python .../supplement/probe.py` 退出 0；`return.ron` 执行 Press(200,240)、Move(216,240)、Move(200,240)、Release(200,240)，`return.log` 一次 Begin、一次 RejectedNoTarget、零 Canvas click，终态 Idle、无幽灵。 |
| CDDU-05 | 同一命令的隔离 `both.mscene.ron` 将 ScrollRect 水平、垂直均设 true；竖向移动取得 DragCapture，滚动归一值持续 `[0.0,0.5]`，验证回退 SourceWins。`wheel.log` 的滚轮使纵向归一值 0.5→0.0、捕获保持且幽灵存在；由于滚轮坐标从 Bag 移到列表，Bag 正确 Exit，尚未证明来源被遮住时同一目标持续悬停。需要同点可滚动且可接收的隔离夹具，记录滚动前后来源几何、捕获和目标。 |
| CDDU-06 | `python .../supplement/scroll-out.py` 退出 0；滚轮后列表归一值为 0.0，原来源点 `(240,460)` 为背景 `[20,31,41,255]`，再将幽灵移到裁剪区外：中心及四个边缘内点均 `[206,152,57,255]`，边外点为黑；`scroll-out.png` SHA-256 `918defbefa3de9f7c5b80f20e6933075859b9739740aee2986702626e6628173`，轨迹保持 DragCapture。 |
| CDDU-09 | 见上方真实像素失败；原 DD-04 的失活、销毁与取消事件通过不等于禁用色通过。 |
| CDDU-12 | 同版作者探针记录 25 项实际控件几何和焦点通过，但未输出该工作区 PNG。冻结的 `--capture-editor` 初始化默认世界，不能加载该作者探针的选择和滚动状态；不能把默认画面作为证据。需要在既有 `author_reveal` 检查后离屏导出 880×640 工作区截图，并标记对应裁剪区域和滚动状态。 |

`probe.py` 的四次 Player 均退出 0，`supplement.json` SHA-256 `e8cb08f7797ffc23d112d03dd9d10d3e17bf6fd0f4d11e604609ee50f4bfd42a`。测试脚本首轮因 Windows 默认 GBK 解码真值 JSON 退出 1，指定 UTF-8 后产生上述有效结果；所有运行均为无头离屏。

## 禁用色修正回执复核（task_5fdbef47）

工作树 HEAD `feddd9e5d51b7799f7c258fc78ca7d6535a3e6f4` 已包含修正提交 `3634151856378dc73d6f7493d179b3acdd1bdb1b`。修正仅将夹具 `assets/canvas-drag-drop/repros/visual-truth.json` 的 disabled 真值由 `[73,73,77,255]` 校准为 `[91,91,97,255]`；与冻结候选相比该夹具目录只有此文件发生变化。上节原始失败保留作为旧真值的历史记录，不再作为修正后的失败。

本次重新计算 `G:/work/github/MEgine/tmp/shared-release-candidates/28016e3/candidate.json`、`me-editor.exe`、`me-player.exe` 的 SHA-256，分别为 `9ea89ee0a79e016bf6036c48cbb5e364ca7ec15547006af15a7aae98af78f57f`、`1309630912295a5a210d8f709ae696b01ec797872a3bf8697cbee44c0cf585ab`、`60b9d8fc8b8a34e717fb1a786862c7521a134e4769018260ccebd859bd8c502a`，与原回执一致。修正单的 `tmp/docs-artifacts/task_5fdbef47/28016e3/report.json` 实物 SHA-256 `db78e42bf10b7155f102d1195e571e02cb53594af1d6ffd12971ea49295c3e59`；读取报告确认候选为 `28016e38e00e8e046356016c475e335ce81f3bf0`、12 次进程退出码均为 0、失败列表为空。原执行命令 `python -B G:/work/github/MEgine/tmp/docs-artifacts/task_5fdbef47/28016e3/verify.py`，退出 0；其中两尺寸四步的 8 个禁用色采样均匹配校准真值，释放与复启检查通过。该回执和上节同候选 DD-04 回执共同覆盖 CDDU-09，本次未重复运行或编译。

当前结论：CDDU-01、04、06、09 的上述定向缺项已有同候选证据；CDDU-03 的 Missing 撤销重连与射线快捷修复、CDDU-05 的滚轮遮住来源后持续捕获和悬停、CDDU-12 的 880×640／200 px Inspector 独立离屏图仍缺证据，最小复现及所需探针见上节。首个剩余未满足项为 CDDU-03；现有 `me-editor.exe --nographics --verify-canvas-drag-drop <输出目录>` 虽退出 0，但没有执行上述两个操作。需程序补充同版本可观测探针后复验；不能据此放行 `task_56a2173a`。固定步普通 Tab 仍沿用此前已知失败及其版本边界，不将 Shift+Tab 通过等同普通 Tab 通过。当前集成树已有多处源码及锁文件变化，本次结论仅针对制作人指定的冻结候选。

## 915a81b 共享 Release：CDDU 补验及交接

**拖放本批 DD-01～08 和 CDDU-01～12 按下述范围通过，放行 task_56a2173a 使用同一 Editor 和原始回执。** 工作树 `8892ffe65ac5ff6df40eb73a121c3f8bf9c8e7ba` 的非文档内容与集成主干 `915a81b04fa3cf57ad2eef4b5922238986be66d1` 一致，包含已签收探针 `67fb7de72c5f3b834b5bb55833eb438998abc4cf`。未找到该源码的共享候选，执行 `crew-build -- python -B G:/work/github/MEgine/tmp/docs-artifacts/task_d4f324bc/915a81b/freeze-release.py`，共享 target 下的 `cargo build --release --locked --offline -p me-editor -p me-player -p me-cli --bins --message-format=short` 退出 0；构建记录为同目录 `release-build.log`。Windows x86_64 MSVC、默认特性、locked/offline。候选 `tmp/shared-release-candidates/915a81b/` 的 `candidate.json` SHA-256 `4d6e00a511bc9ad7484cc5fba39208c21e6d36c4521f8a5542fcda76beb8bcac`；Editor `1a46d3bc58749dd0c8688f3fe4967ed6a6f4c011c4d51be0a40ee4be28b7bef0`，Player `f7230f09e1c6f5ebe49a374035967cd9a6f547fabd46e36672ae1ab86790ea74`，CLI `0ca6d12501ab119641f5ba343797099f6c1661ffb8b8d0b1f9921b7e29c0361b`；均复算一致。以下 E 指共享根 `G:/work/github/MEgine/tmp/docs-artifacts/task_d4f324bc/915a81b`，C 指上述候选目录。

- `C/me-editor.exe --nographics --verify-canvas-drag-drop E/supplement --canvas-drag-drop-supplement-only` 退出 0，CDDU-03/05/12 均 PASS。`supplement/cddu-03-authoring.json` SHA-256 `f1069e659707632a081b97a6ff8da766b6787df9da7cbfb1f3944ecc5f8d6044`：删除 #202 后 Missing，同一次 Undo 恢复；禁用／缺失射线图元均实际点击修复并重获命中。`cddu-05-wheel.json` SHA-256 `2f396d502a5569a43e4116908b0dcc6300ec0fc247faf1e836737df1c1863ff2`：双尺寸、单双轴四组滚出 #403 后仍捕获且悬停 #401，Over 增加，释放提交并清场。`cddu-12-workspace.json` SHA-256 `6d4c56192d2f525061d218d338e0006cddae06a68a091166098f0f580d78a750`，原帧 `cddu-12-author-workspace.png` SHA-256 `3ea8d6f992a02258ff08632dc72da27915590037606ff69872f9dba29348a16a`：880×640、Inspector `[680,69,200,547]`，25 控件几何与 8 个焦点键检查通过。
- `python -B E/trace/verify.py E/trace C` 退出 0；完整 Editor、DD-01 专项、10 次 Player 均退出 0。双端 DD-01～05 两尺寸分别 112、211、135、147、119 行逐行全等，另复核同端跨尺寸全等；`trace/reconcile.json` SHA-256 `a3810b28f4b2d273f4ef8f8e960d289bb2fc75c12f5df85bec24325056811eaf`。DD-04.9 两端同帧销毁 #103，依次 `ReceiverInvalid → Bag.Exit → DragAbort(<despawned>)`，余下松键无投递；DD-03 首点、DD-05 捕获互斥和 DD-08 跨尺寸对账通过。完整 Editor 的 CDDU-10 Escape／右键／FocusLost、DD-06/07 断言通过。两次 RON SHA-256 均 `f98730db901ea392d58496c9e501d54e5021d5dfb5e920b9cc2c4eb56106212a`，BIN 回放、v18/v19 原档与迁移图对比、Stop 和再次 Play 均通过。
- `python -B E/visual/pixels.py E/visual G:/work/github/MEgine` 退出 0，52 帧、116 个像素断言全部通过；`visual/pixels.json` SHA-256 `96957496fd3552b6b611c681d2808e80a1f8b4db5fdb0f3833723ace4e13d4fe`。
- `python -B E/player-supplement/probe.py`、`scroll-out.py`、`disabled-truth.py` 均退出 0，各 Player 进程退出 0；分别在 `player-supplement/` 保留命令、日志和 PNG。拖回原钮日志显示一次 Begin、RejectedNoTarget、Idle 且无 Canvas click；双轴回退和来源滚出后幽灵中心与四边内点可见。Player 禁用色两尺寸各四步均 `[91,91,97,255]`，报告 `disabled-truth.json` SHA-256 `50b7f217287299feda5b4212af87e36ad61c6e1fc82f385b02a73ac6999252ac`。
- `python -B E/disabled-editor/probe.py` 最终退出 0：隔离夹具在 DD-04 的 I 键同时禁用 Quest，保留原事件并在第 4 步新增 Quest 采样；Editor 两档均实测 `[91,91,97,255]`，与真值一致。该脚本首次退出 1，原因是隔离目录缺 v18/v19 历史夹具；复制 `assets/canvas-group` 和 `assets/sprite-normal-lighting-2d` 后复跑通过。隔离输入及完整日志保留于同目录；脚本与输入的指纹打印在运行结果中。

逐项判定：01 作者 UiImage 状态色前后不变和幽灵零入档由完整 Editor 的 DD-07、DD-06 断言覆盖，架构及资产门禁沿用本记录既有回执；02 双挂、撤销和徽标通过；03 Missing/Undo、射线修复及频道归一通过；04 阈值前点击和拖回原钮无误点通过；05 单轴分流、双轴回退及滚轮遮源捕获／悬停通过；06 零初跳、跨裁剪及源滚出通过；07 重叠、嵌套及模态阻断通过；08 拒绝色和钩子守恒通过；09 双端禁用色、失活穿透、销毁和清场通过；10 越界首点及取消通过；11 归档、兼容与 Stop 恢复通过；12 窄栏原帧、几何、焦点和双端双尺寸对账通过。原有完整 CDDU 范围和各具体断言见本记录前节及 `E/trace/editor/editor.log`。

共享输入边界：本候选的 Escape／右键／失焦及残余输入通过上述 Editor 内置探针；Input Actions F01～F18 沿用 `task_19520129` 在 28016e3 的双尺寸回执，不宣称在 915a81b 重跑。固定步普通 Tab 在 d7ee032 与 8c77a32 同断言失败，在 3ab8d0f 的定向 9 项测试通过；915a81b 未重新执行该源码单测，旧版 Shift+Tab 回执也不等同本版普通 Tab 实测。
