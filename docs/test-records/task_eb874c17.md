# task_eb874c17 Canvas 虚拟列表 Release 验收

判定：**修复后冻结 Release 的 Canvas 虚拟列表双端验收通过。** 依据 `docs/designs/canvas-virtual-list.md` §4.2～4.4 和 `docs/designs/canvas-virtual-list-ue.md` §5.2～5.3。正式回放使用原始夹具。历史隔离回执由本记录下方各节及提交 `6959791` 保留。

## 修复后候选 `ef80ade`

冻结时远端 `rewrite/v2` 为 `ef80ade4783c7f752196ebc5abb35b54abf4817b`，tree `6dae9cbdfdb7c7cc2de8e13fc736979ddd81e9c0`，包含 `31e3ba3112535d4dd312bf466620392b059ae42a`。构建工作树为 `4d033d84dd58f4398e913f2a63c3239232afb7d4`，相对当时主干仅有 QA 记录及 `crates/me-ui-bridge/tests/canvas_virtual_list_runtime.rs` 测试探针差异。`Cargo.lock` SHA-256 为 `99bfb8ba5c861735d036624d34deee80ba6cba4cd899a5c0d5214b3a25f69cb3`。汇总时主干 `b43fe1c22e9ad9c53d5650db7bb686a271223950` 与冻结提交的虚拟列表、脚本输入、桥接、夹具、工作区清单及锁文件定向差异检查退出 `0`。按制作人指定继续使用已经实测的 `ef80ade` 三端程序，汇总时未重编 Release。

以下路径相对于 `G:/work/github/MEgine`。`C3=tmp/shared-release-candidates/ef80ade`，`E3=tmp/docs-artifacts/task_eb874c17/ef80ade`。共享目录无匹配清单后，通过 `crew-build -- python -B G:/work/github/MEgine/tmp/docs-artifacts/task_eb874c17/ef80ade/freeze-release.py` 在共享 `target/` 执行一次 `cargo build --release --locked --offline -p me-editor -p me-player -p me-cli --bins --message-format=short`。Windows `x86_64-pc-windows-msvc` Release、默认特性，退出 `0`，Cargo 9m58s。队列内完成三份可执行文件复制和清单发布，日志和退出码为 `E3/release-build.log`、`E3/release-build.exit`。

| 文件 | 已复算 SHA-256 |
| --- | --- |
| `C3/candidate.json` | `8b08818a56539d7e7342f5fc0ed6a074de70f64b70d471a739b25607d56a7c24` |
| `C3/me-editor.exe` | `130c6e2453f9863bbe502b97c26cb9f1195f8149f224b54bbdb1da269cecefae` |
| `C3/me-player.exe` | `61d751587f65b670b54f1e6d506ca652015dedad1b90d22cd9cfb3905c4fc7eb` |
| `C3/me-cli.exe` | `b881b3694516e8346496b386edd53a328c34b53aaf060b1f5a03aa887f9add80` |

`python -B scripts/test-verify-canvas-virtual-list.py -q` 退出 `0`，合成用例 11 项通过。`E3/comparator-candidate.json` 从冻结清单派生对账输入，保留相同提交与二进制指纹。

### 正式门禁与双端对账

汇总复算清单和三端实物，复核 Editor 11 项关键证据和 Player 清单所列 23 项证据。子单分别为 `c8419bc`（`task_88a1449d`）和 `60778af`（`task_a9fb216a`）。Editor 组合命令为 `C3/me-editor.exe --nographics --verify-canvas-virtual-list E3/editor/virtual-list`。同一二进制另外运行 `--verify-canvas-controls E3/editor/canvas-controls` 和 `--verify-canvas-content-fit E3/editor/content-fit`。Player 每档以 `C3/me-player.exe --project <隔离工程> --scene assets/canvas-virtual-list/scenes/Main.mscene.ron --width <宽> --height <高> --canvas-event-script assets/canvas-virtual-list/repros/events-<高>p.ron --headless-capture <PNG>` 回放。两档均使用原始事件。各进程的实际工作目录、参数、日志与退出码见 `E3/editor/*.command.json`、`E3/player/{1280x720,1024x768}/*.command.json` 及相邻 `.exit` 文件。

| 进程或脚本 | 退出码 | 实测 |
| --- | --- | --- |
| Editor 组合门禁 | 0 | 14 条通过，VL-05 分双尺寸记两条 |
| Editor 独立 Canvas Controls／Content Fit | 0／0 | 9／11 通过，失败均为 0 |
| Player 1280×720／1024×768 | 0／0 | 每档 F00～F33 有序通过 |
| 四组 `scripts/collect-canvas-virtual-list.py` | 0／0／0／0 | 每组核对 34 条有序 PASS，保存 report/probe |
| Editor PNG 检查／Player 取证校验／Player 侧初次独立对账 | 0／0／0 | 双档像素及命中一致，四组前 28 帧通过 |
| 父单独立对账／原始日志与 PNG 复核 | 0／0 | 四组 112 帧真值对账，四组 24 条 F28～F33 原始检查点复核 |
| 键盘与手柄边沿源级专项 | 0 | 1 通过，`onUpdate` 和一次 `onFixedUpdate` 各消费一次按压边沿 |

| 门禁 | `ef80ade` 实测 |
| --- | --- |
| VL-01 | 通过。隔离工程夹具与五个侧车字节一致，场景正常打开。 |
| VL-02 | 通过。三个参数各生成一笔事务，Undo／Redo 保值，作者 Content 不变。 |
| VL-03 | 通过。RON、BIN 重开时实体 ID 集和数量与基准相等，瞬态行写入 0，侧车字节一致。 |
| VL-04 | 通过。万行每 7.0 px 检查并补含终点，共 85,671 步，从 0 到 599690 px。每步 `active≤8`、`free≤4`、`total≤12`，活动／总实例峰值均为 8。 |
| VL-05 | 两档通过。与 Player 合计四组 F00～F33，前三次目标过期取消在 F06／F16／F21，累计取消数 1／3／4，另有 F11 `ScrollCapture`。对应释放均无误点。 |
| VL-06 | 通过。299845 px 时 Stop，瞬态行清零、事务历史保留、Game 输入清理且 `scene_dirty=false`。 |
| VL-07 | 通过。旧 Mask／Scroll／Input 及 Content Fit 像素、事件回归通过，旧输入清焦通过。 |
| UE-VL-01／02 | 通过。四处创建入口、单步撤销、模板显隐和 Play／Stop 恢复、Prefab 拖放直绑。 |
| UE-VL-03／04 | 通过。拖动合并、Esc 回退、删模板撤销后重连、拓扑诊断与单笔自愈撤销。 |
| UE-VL-05／06 | 通过。回收时清焦、结束 IME、关闭浮层、保留已提交文本；ArrowDown 切到下一行同槽并最小滚动 50 px，200 px 窄栏通过。 |

| 回放组及 F19 实际画幅 | F00～F27 / F28～F33 | 原始日志和 F28～F33 PASS 行号 |
| --- | --- | --- |
| Editor 1280×720 | 28/28，6/6 | `E3/editor/virtual-list.log`，73／76／79／82／85／89 |
| Editor 1024×768 | 28/28，6/6 | `E3/editor/virtual-list.log`，162／165／168／171／174／178 |
| Player 1280×720 | 28/28，6/6 | `E3/player/1280x720/replay.log`，1018／1048／1080／1110／1140／1174 |
| Player 1024×768 | 28/28，6/6 | `E3/player/1024x768/replay.log`，1018／1048／1080／1110／1140／1174 |

四组 F19 均命中 `Underlay_GuardBtn`。1280×720 采样 `(200,419)/(200,420)/(200,450)`，1024×768 采样 `(160,335)/(160,336)/(160,360)`，依次为绿 `[0,255,0,255]`、黑 `[0,0,0,255]`、青 `[0,255,255,255]`。同尺寸双端原始 PNG 字节一致，720p SHA-256 为 `54d2391c41cb2d5493d3e2debfbca90c3275aa7173f21a70d30820bf5180674f`，768p 为 `510901d9fdccb60c02bdcea366d06d526d1decd74fecfd0864a80dc912ca50b3`。F27 回调为 `row_0002/index=0`。F30 原位置释放后点击累计仍为 2；F33 在同键新位置释放后累计为 3，回调 `row_0000/index=2`。F28～F33 的原始行号、键序、计数及回调见父单报告。

从任务工作树根执行 `python -B G:/work/github/MEgine/tmp/docs-artifacts/task_eb874c17/ef80ade/final-review/review.py`。父单独立对账的完整参数、退出码及输出分别为 `E3/final-review/reconcile.command.json`、`reconcile.exit`、`reconcile.log`。正式门禁报告 SHA-256 `d197965222302309fc7e1703d760e6bb86f85b7c678130bd6a998b544b8f70e5`，父单复核 `E3/final-review/review.json` 为 `9bc051877d9761da9639fd9a8dccf41fa38321f112846238b51017a81374176e`，独立对账日志为 `9efd3442d7966afec918bb48e501a8a297bf380f0c48f054a46b21567f97894f`。键盘与合成手柄边沿源级日志 `E3/editor/script-input.log` 为 `78a8247c3a21436302e7cfc4c0d46e45c5cb0a8141a0566a4cd2307a4321d73c`，复现命令见 Editor 子单记录。

历史隔离快照 `98757a0/task_eb874c17/candidate.json` 再次复算为 `1e5a24b8559d143516456dea8ee3b787549b4099a4a7026cbd3664de1e5e2505`。历史 F06 首差、栈溢出及范围内已通过项继续逐项保留于下文。

从 `98757a0` 到 `ef80ade`，几何／行身份算法、对应 `me-ui/tests/virtual_list.rs`、场景格式实现、工作区清单及锁文件的 `git diff --quiet` 退出 `0`。沿用历史算法 8 项及格式迁移 5 项的源级通过回执，本候选的正式扫掠和 RON／BIN 另有本轮实测。

在与候选相同的桥接及脚本生产源码上，受管 `cargo test --locked --offline -q -p me-ui-bridge --test canvas_virtual_list_runtime --config profile.test.package.me-script.opt-level=1` 退出 `0`，8 项通过、0 失败。包含历史失败的 `cross_row_navigation_preserves_the_control_slot` 和两种同键释放。退出码 `E3/final-review/bridge.exit`，`bridge.log` SHA-256 `ab6681b39c0dd705ac5f87d53c40c883f96421e077ab0287a4a9dd193fdb9dec`。

**放行 `task_2880787f`** 使用 `C3/me-editor.exe` 及 `E3/editor/`、`E3/final-review/` 原始证据。渲染纹理续测由 `task_d77c1f64` 承接。

## 主干复验候选 `98757a0`

历史判定为退修。正式回放沿用原始夹具，历史独立贴底探针以缩短事件序列分别检查像素与命中。

主干源码 `98757a0cc26f7069bbdc9a7b5f658ddc234dadd3`，tree `8e19b434c6e49eb17689c4a10f1f2375d6d303ae`。最初的 `a0f232a` 请求因排队时主干推进而取消，未构建或冻结。随后在同步后的托管工作树 `ae4b84783c217a0592843a898c0cdb18f474c9e3` 锁定生产输入。与目标主干的差异只有测试记录及既有桥接测试探针。复用共享 `target/`，Windows x64 MSVC Release、默认特性、`--locked --offline`，一次受管增量构建退出 `0`（Cargo 耗时 9m51s）。

以 `G:/work/github/MEgine` 为基准，`C2=tmp/shared-release-candidates/98757a0`、`E2=tmp/docs-artifacts/task_eb874c17/98757a0`。本单构建命令为 `crew-build -- cargo build --release --locked --offline -p me-editor -p me-player -p me-cli --bins --message-format=short`。下表是本单该次构建和运行的原始指纹。并发发布更新共享目录后，原始清单按相同 SHA-256 归档到 `E2/candidate-first-run.json`。下游接力使用下方“并发发布后的隔离复验”记录。

| 文件 | SHA-256 |
| --- | --- |
| `E2/candidate-first-run.json` | `c5b04f7e19d9db3d045e020c227efe92fe5d779afffb65fe5f719f2b27986978` |
| 首次运行 Editor | `f53e37698692182bc4c8c0f33a2db24ec8cb3901140afdd7d88bac2056bee48f` |
| 首次运行 Player | `d990578b2613d14ea76247620fd5ff1c231bdcc7fad605e3d9c36a3e770fb8c6` |
| 首次运行 CLI | `c017736c0f9635c68da991e96d37b048ae08564007d9c8c3b45fd4e92da3a9be` |

### 正式门禁与作者诊断

首次运行脚本是 `E2/run-release-gates.py`。脚本验证候选指纹，保留每个进程的 `.command.json`、`.exit` 与 `.log`，Editor 使用 `--nographics --verify-canvas-virtual-list`，Player 用原始 `events-{720,768}p.ron` 与 `--headless-capture`。正式 Editor 退出 `-1073741571`（`0xC00000FD`），两次正式 Player 退出 `1`。表中诊断结果来自同源 Editor 临时副本，仅将 PE 栈保留字段从 1 MiB 调到 32 MiB；该进程退出 `1`。复现请使用下方绑定隔离候选的脚本。

| 门禁 | `98757a0` 实测 |
| --- | --- |
| VL-01 | 通过。正式 Editor 校验 5 个侧车并打开工程；资产检查退出 0，119 项，缺失与错误均为 0。 |
| VL-02 | 正式未到达。诊断缺 Editor 事务日志，单笔 Undo／Redo 和作者 `Content` 判据未完成。 |
| VL-03 | 失败。预期万行初始化后内容高 599990、active=6，实测初始化断言失败，RON／BIN 零瞬态写入及二次侧车校验未到达。 |
| VL-04 | 失败。同一初始化断言阻断 Editor Game 中的 85,671 步全扫、容量和终点验证。算法扫掠与正式运行验收分别登记。 |
| VL-05 | 失败。四组均在 F06 首差，正式 F07～F33 未到达。 |
| VL-06 | 失败。万行初始化断言失败，Stop 后零残留和 `scene_dirty=false` 未到达。 |
| VL-07 | 组合进程栈溢出。独立 Mask/Scroll/Input 退出 101，8 通过、1 失败，预期 `focused_input().is_none()`，实测仍有焦点。独立 Content Fit 退出 0，11 通过。 |
| UE-VL-01 | 正式未到达。诊断首入口 `Menu_GameObject` 缺事务日志，单步撤销判据未完成。 |
| UE-VL-02 | 正式未到达。诊断点击 Edit Template 后源模板未显示，Play／Stop 显隐与 Prefab 直绑未到达。 |
| UE-VL-03 | 正式未到达。诊断缺事务日志，拖动合并、Esc 回退和删除重连判据未完成。 |
| UE-VL-04 | 正式未到达。诊断缺事务日志，自愈一笔撤销判据未完成。 |
| UE-VL-05 | 正式未到达。诊断缺少第 0 行 `FocusProbeInput`，IME、下拉和跟焦判据未到达。 |
| UE-VL-06 | 正式未到达。诊断 200 px 窄栏的已实现检查通过。 |

- F06 预期 `Digit1` 删除 `row_0001`，2 行、高 110、active/free/total=2/1/3、点击 1、取消 1 次且原因为 `RowIdentityStale`。四组实测 3 行、高 170、原三键、3/0/3、点击 1、取消 0。`E2/partial-replay-comparison.json` 的四组同尺寸双端观测相同，各自 F00～F05 匹配，F06 不符，对账退出 1。报告 SHA-256 `304ae1ee4675a882f7c909380502354f0040d50f7d1ae27c3b2e43926065d169`。四次正式采集均退出 1，逐帧工具因完整报告缺失退出 1，合成自测 11 项通过。
- 诊断报告 `E2/diagnostic-stack/verification/virtual-list-gates.json`，SHA-256 `c2113e9d7580df4b7decf320babf4fa2b7b6a395ad00bc5e0b87d2984700ab11`。诊断副本身份登记在 `E2/diagnostic-stack/identity.json`。
- `task_53550961` 的反向 Shift+Tab 固定步、失焦、冻结及重绑监听用例通过（Debug，1/1），引用 `tmp/docs-artifacts/task_53550961/reverse-tab-retry.log`，SHA-256 `f24f0e2d1cec8f6a52b6f48272b09d9f64d3e42fa24729721d1200591ffc7bea`。已核对 `game_input` 和 Canvas 导航桥在两候选之间无差异。虚拟列表行内控件的 ArrowDown 同槽跟焦另见桥接测试。
- 独立 F19 用缩短回放直达末行。Player 两尺寸退出 0，偏移 599690、active/free/total=6/0/6，三点 RGBA 依次为绿 `(0,255,0,255)`、黑 `(0,0,0,255)`、青 `(0,255,255,255)`，均命中 `Underlay_GuardBtn`。1280×720 探针坐标为 `(200,419)/(200,420)/(200,450)`，1024×768 为 `(160,335)/(160,336)/(160,360)`。抓帧 `E2/player-{720,768}/isolated-f19.png`，`E2/isolated-f19-samples.json` SHA-256 `6788f43c3be0a4820c82e33eb1a8de57a2915d58d34768371f1b8a6e4e595711`。Editor 两档同样命中哨兵，读取像素前均失败于 `offscreen target size mismatch`，见 `E2/editor-isolated/out.log`。
- 独立 F27～F33 复跑确认 F27 回调 `row_0002,index=0`。两种持按重排均失败，F29 预期键序 `0/1/2`，实测 `2/1/0`，F32 预期 `2/1/0`，实测 `0/1/2`。F30、F33 释放未到达。四次 Player 退出 1，两个 Editor 进程各跑两档后栈溢出。输入和参数见 `E2/player-{720,768}/isolated-reorder-*.command.json`、`E2/editor-reorder-{old-slot,new-slot}/out.command.json`。这两条独立路径使用临时事件脚本，完整夹具仍以 F06 首差为准。

退修优先级：P1 处理双端 F06/F29/F32 事件到脚本的回放路径、Editor 万行运行前置以及组合探针栈溢出。三者分别阻断正式逐帧对账、归档与中途 Stop、以及作者门禁。P2 跟进 Editor F19 画幅、旧输入清焦点及行内同槽跟焦。复验仍使用原始双端夹具和完整报告，补跑三次 `RowIdentityStale`、F30/F33 释放与全扫终点。

### 跨包证据复用范围

`git diff --quiet 318231b 98757a0 -- Cargo.toml Cargo.lock crates/me-ui crates/me-ui-bridge crates/me-scene/src/format.rs crates/me-scene/src/format crates/me-script assets/canvas-virtual-list scripts/collect-canvas-virtual-list.py scripts/verify-canvas-virtual-list.py` 退出 0。对应算法、桥接、格式和脚本用例沿用首轮及子 QA 已实测回执。重复提交的源级补跑在构建队列取得执行权前取消。源级结果的归属见下文 `318231b` 和 `90102ca`；`98757a0` 的正式双端门禁及旧控件回归均已重新执行。

### `98757a0` 同候选渲染纹理交接

Editor 的 `--nographics --verify-camera-render-texture` 退出 0，7 组作者检查与 9 状态 × 2 分辨率运行检查通过。Player 两档各六个合法状态退出 0。S2-5 两档均退出 1，报告 `MissingRenderTexture`，无 PNG。全画幅对账退出 0，12/12 像素完全相等，`MAE_RGB=0`、`MaxChannelDiff=0`。生成的 7 个 Player 临时工程已清理，留存报告及下游取证用的画面与复现参数。

| 门禁 | 实测范围 |
| --- | --- |
| CRTU-01 | 架构、资产检查退出 0。未单独测量新建未引用资产的显存字节数。 |
| CRTU-02 | 成对创建、尺寸拒绝与 Apply 到 512×256 后保槽通过。 |
| CRTU-03 | 绑定、清空、移除各一笔，取消与拒绝零事务，S1-A 两档主副隔离通过。 |
| CRTU-04 | 竞争诊断、获胜相机导航与 3 倍整数倍率通过。 |
| CRTU-05 | 作者态 Sprite 保值、清除与撤销通过。Sprite-Restore 两档恢复画面逐字节相等。 |
| CRTU-06 | S1-B 两档 Resize、信箱像素及生命周期断言通过。 |
| CRTU-07 | S2-1 两档五帧各一条去重告警，S2-2 恢复通过。 |
| CRTU-08 | S2-3 透明清屏与 S2-4 重启恢复通过。 |
| CRTU-09 | 作者失效边框、S2-5 Editor 棋盘格及 Player 硬阻断通过。 |
| CRTU-10 | 作者事务与 Play 写盘阻断通过，S1-Stop 两档首帧 256×256、原槽位、`scene_dirty=false`。 |
| CRTU-11 | 200 px 三档各 24 控件，裁切、重叠为 0。S2-1 `report.ron` 留有 `AuxCameraPass:Mirror128` 及附件信息。 |
| CRTU-12 | 12 对画面全等。复验暂存工程已清理，下游验收证据仍在 `E2`。 |

供 `task_d77c1f64` 与 `task_e0a87178` 复用。`E2/camera-render-texture/authoring-report.json` SHA-256 `c20c59d70a3b94b722c6f9e54d20786343f8462af1ba5f577f878e399cde9f7b`，`E2/rt-player-results.json` 为 `0e51e926a17194cfeed43ac5accae412dd1f799b856350965286b72f77fb6cc4`，`E2/rt-image-comparison.json` 为 `b71b9506430e17bf22e3b0509c081ed2563d281845e362e6696b0e1a49657474`。

### 并发发布后的隔离复验

最终复核时，同一主干 SHA 的共享根目录已被另一受管构建发布。共享根清单指纹更新为 `c2cc11500a3e53c317f72bae98f7639afbdc493f1205a458e282042fc2f95877`，其 Windows x64 MSVC Release 构建退出 0。原始记录与恢复出的首份清单留存于 `E2`。本单直接复用随后发布的三份文件，核对复制前后 SHA-256，冻结在 `C2/task_eb874c17/`，并对同一源提交的这套二进制重新执行离屏验收。该快照供 `task_2880787f`、`task_d77c1f64` 和 `task_e0a87178` 共用。

| 快照文件 | SHA-256 |
| --- | --- |
| `C2/task_eb874c17/candidate.json` | `1e5a24b8559d143516456dea8ee3b787549b4099a4a7026cbd3664de1e5e2505` |
| `C2/task_eb874c17/me-editor.exe` | `b9899cafedbc5abcb38485c1337d125faa44999d4925eea93b803f59afa87996` |
| `C2/task_eb874c17/me-player.exe` | `02b01efaf5f7c04fc8364d7199c46e410db99378dc7f7f9524bf913e4815d516` |
| `C2/task_eb874c17/me-cli.exe` | `7d0183264d2c56d9aa58cd1b6528cc724879bc088b85694cfab1c0239a0b9d18` |

复现从任务工作树根执行 `python -B G:/work/github/MEgine/tmp/docs-artifacts/task_eb874c17/98757a0/published/run-release-gates.py`。以下证据均在 `E2/published/`。`partial-replay-comparison.json` SHA-256 为 `6fc3b382864eddbe2adad5747ec7dda63f69bb03f773f5acae563974198040b3`，`diagnostic-stack/verification/virtual-list-gates.json` 为 `ff2f7d493080da3d5552cef1df48a216c7acfda470656ed0b2367fd9e08a1419`。

隔离快照复现同一判定。正式 Editor 退出 `-1073741571`，Player 双尺寸退出 `1`，四组均匹配 F00～F05、首差 F06。诊断副本退出 `1`，14 条门禁状态逐条一致。独立 Player F19 两档通过，Editor 命中哨兵后仍遇画幅不符。独立同键重排复现 F29、F32 失败，旧 Mask/Scroll/Input 退出 `101`，Content Fit 退出 `0`。渲染纹理 Editor 退出 `0`，Player 的 14 项合法与非法输入均符合各自预期，12 对画面像素完全一致。`isolated-f19-samples.json`、`rt-image-comparison.json` 和渲染纹理 `authoring-report.json` 分别复算，与首次实测的对应文件指纹相同。`driver.log` SHA-256 `bc9df6e6797cdcaf00c616eefada84bcb96a43bf11651af61e20e8a0130a7bf2`，保留每个子进程退出码。测试驱动退出 `0` 表示采集流程完成，功能判定以子门禁退出码为准。临时 RT 工程与诊断副本已清理，走查证据保留。

## 首轮候选与输入

- 启动时远端集成分支 `rewrite/v2` 为 `318231b86e463bff7e221d55b5f61676c3c794ef`，tree `f07120129257c8a39a1cbe8975e856fd9a320c67`。已验证包含实现回执 `5c7abda`、夹具 `f9b407a`、逐帧工具 `00037ce`。验收输入为 `assets/canvas-virtual-list/`、`scripts/collect-canvas-virtual-list.py`、`scripts/verify-canvas-virtual-list.py` 和固定真值。本工作树相对候选的差异是三份子 QA 记录与 `9a2c34f` 的桥接测试探针。
- 以 `G:/work/github/MEgine` 为路径基准，`C=tmp/shared-release-candidates/318231b`，`E=tmp/docs-artifacts/task_eb874c17/318231b`。复用 `task_53550961` 构建的 Windows x64 MSVC Release，默认特性、locked/offline。原命令 `crew-build -- cargo build --release --locked --offline -p me-editor -p me-player -p me-cli --bins --message-format=short` 退出 0。首轮未重复构建。
- 核对工作树 `Cargo.toml` 和 `Cargo.lock` 指纹与清单相同，分别为 `54d7dc41756d17918dc07570a7c1157108480fce954f026191087ca34b9fa6e3` 与 `99bfb8ba5c861735d036624d34deee80ba6cba4cd899a5c0d5214b3a25f69cb3`。主干在执行期间推进到 `75906d70798602fddd11dd977e4b9a9b01d44d44`，增量为本地化和音频；以下结果绑定启动时冻结候选。

| 候选文件 | 复算的 SHA-256 |
| --- | --- |
| `C/candidate.json` | `9d496632027bc3b465ec55625ebec2b07ed6262ce60a78662e75c761a21238f9` |
| `C/me-editor.exe` | `34471c69f8be8d16ba7d2309576e0b6899290aaf50eb1ef6e8d011422a8ec4eb` |
| `C/me-player.exe` | `62fd41a0a475167bc1c7cafcdf62b8b83eb79458477340eda3a3b49e86f85b68` |
| `C/me-cli.exe` | `c5e1293876eb23e858839922509520f555c12222234e52fe90ed85369cbf0748` |

## 虚拟列表逐项结果

| 门禁 | 实测 |
| --- | --- |
| VL-01 | 通过。Editor 校验工程及 5 个侧车，场景正常打开。资产完整性检查退出 0，119 项，缺失和错误 0。 |
| VL-02 | 未到达。组合门禁在作者用例之前栈溢出。Inspector 参数的独立单事务验收待复测。 |
| VL-03 | 失败。万行运行会话初始化断言失败，RON/BIN 零瞬态写入和二次侧车字节核验未执行。 |
| VL-04 | 失败。相同初始化断言失败，85,671 个预定采样点、每步 active≤8/free≤4/total≤12 与 599690 px 终点未获正式验证。 |
| VL-05 | 失败。Editor Game 与 Player 双尺寸四组均在 F06 首次不符。 |
| VL-06 | 失败。万行运行会话初始化断言失败，中途 Stop、零残留和 `scene_dirty=false` 未执行。 |
| VL-07 | 失败。正式组合进程栈溢出，退出 `-1073741571`（0xC00000FD）。独立 Mask/Scroll/Input 退出 101，8 通过、1 失败，C8/C9/C10/C11 预期清除输入焦点，实测 `focused_input().is_none()` 断言失败；包含裁切、命中、滚轮和拖动的其他组通过。独立 Content Fit 退出 0，11 通过、0 失败。 |
| UE-VL-01、02、03、04、06 | 各项正式门禁未到达。栈溢出发生在作者用例执行前，未生成正式 `virtual-list-gates.json`。 |
| UE-VL-05 | 正式门禁未到达。独立源级同槽跟焦探针由子 QA 复现失败，见跨包回执。 |

- F06 预期删除 `row_0001`，2 行、内容高 110、键 `row_0000,row_0002`、active/free/total 为 2/1/3、点击 1，取消 1 次且为 `RowIdentityStale`。四组实测均为 3 行、高 170、原三键、3/0/3、点击 1、取消 0。F00～F05 四组通过；正式序列 F07～F33 未到达，三次取消、F27 回调、F30/F33 两种同键重排释放均无正式双端实测。
- 将临时回放中的瞬时 `Key(DigitN)` 改为跨两帧的 KeyDown/KeyUp，F06 四组仍出现同一差异。输入副本及 Editor 日志在 `E/editor-key-edge/`，Player 日志在 `E/player-{720,768}/key-edge.log`。单纯延长按键保持无法让该夹具过关。
- 独立 F19 从空态经万行初始化直达底端，保留官方像素坐标和哨兵断言，去掉中间重排及历史点击/取消。Player 两尺寸均退出 0，`scroll_offset_y=599690`、active/free/total 为 6/0/6，命中 `Underlay_GuardBtn`。1280×720 在 (200,419)/(200,420)/(200,450) 分别为绿、黑、青；1024×768 在 (160,335)/(160,336)/(160,360) 实测同色，alpha 均 255。抓帧见 `E/player-{720,768}/isolated-f19.png`。Editor 在仅有虚拟列表夹具的副本中，用空输入补齐帧号，双尺寸均命中同一哨兵；像素读取前报 `offscreen target size mismatch`，套件随后栈溢出。该副本缺少旧回归夹具，VL-07 沿用正式独立入口的报告。
- Editor 与 Player 两档分别独立走查 F27～F33，缩短场景序列并重置历史累计值。F27 确认 `row_0002,index=0` 回调。两种按住释放路径在 F28/F31 固定行键通过后，都未得到 Digit4 所需的重排。F29 预期 0/1/2、实测 2/1/0；F32 预期 2/1/0、实测 0/1/2。第二条路径在升序时先输入一次 Digit4，再执行 F31/F32，以保留两次切换的脚本语义。F30、F33 的正式释放输入均未到达。Player 日志及事件在 `E/player-{720,768}/isolated-reorder-*.log` 和对应 `project/isolated-reorder-*.ron`，四次退出 1。Editor 临时输入、日志及退出码在 `E/editor-reorder-{old-slot,new-slot}/`，两次进程均以栈溢出退出。复现时在该目录的 `input` 下运行 Editor，参数沿用 `--nographics --verify-canvas-virtual-list <输出目录>`。
- 四次采集器退出均为 1，原因 `expected 34 ordered observations and PASS markers`。逐帧工具实跑退出 1，缺少正式报告输入；独立探针不作为正式 28 帧报告输入。合成自测 `python -B scripts/test-verify-canvas-virtual-list.py -q` 退出 0，11 项通过。
- 对四份原始观测的独立前缀对账 `python -B "$E/compare-partial-replay.py" "$E" scripts/canvas-virtual-list-truth.json "$C/candidate.json"` 退出 1。四组与固定真值均为 6/7，首差 F06；同尺寸 Editor/Player 的七帧观测完全一致。结果 `E/partial-replay-comparison.json` SHA-256 `76500afdb1fd7d271df001fd19d63b4b0afa62a85eb9422ecce2534a5c45c840`。

## 复现与交接

在仓库根执行。Player 暂存目录为 `E/player-<高度>/project`，其中 `assets/canvas-virtual-list` 为完整夹具副本，根部复制该夹具的 `meproject.ron`。保留每步的 `.exit` 与 `.log`。

```powershell
$C='G:/work/github/MEgine/tmp/shared-release-candidates/318231b'
$E='G:/work/github/MEgine/tmp/docs-artifacts/task_eb874c17/318231b'
& "$C/me-editor.exe" --nographics --verify-canvas-virtual-list "$E/editor"
foreach ($h in @(720,768)) {
    $w=if ($h -eq 720) { 1280 } else { 1024 }
    $d="$E/player-$h"
    & "$C/me-player.exe" --project "$d/project" --scene assets/canvas-virtual-list/scenes/Main.mscene.ron --width $w --height $h --canvas-event-script "assets/canvas-virtual-list/repros/events-${h}p.ron" --headless-capture "$d/final.png"
    & "$C/me-player.exe" --project "$d/project" --scene assets/canvas-virtual-list/scenes/Main.mscene.ron --width $w --height $h --canvas-event-script "$d/project/isolated-f19.ron" --headless-capture "$d/isolated-f19.png"
    python -B scripts/collect-canvas-virtual-list.py --candidate "$C/candidate.json" --host player --resolution "${w}x$h" --log "$d/player.log" --out "$E/collected"
    python -B scripts/collect-canvas-virtual-list.py --candidate "$C/candidate.json" --host editor --resolution "${w}x$h" --log "$E/editor.log" --out "$E/collected"
}
& "$C/me-editor.exe" --nographics --verify-canvas-controls "$E/canvas-controls"
& "$C/me-editor.exe" --nographics --verify-canvas-content-fit "$E/canvas-content-fit"
Push-Location "$E/editor-isolated/input"
try { & "$C/me-editor.exe" --nographics --verify-canvas-virtual-list "$E/editor-isolated/out" } finally { Pop-Location }
```

- 独立对账的完整参数见 `docs/test-records/task_5e28536c.md`；使用 `E/comparator-candidate.json` 增补清单字段 `profile`、`build_exit`，值直接来自正式清单，原清单和二进制保持原样。四组路径均位于预期的 `E/collected`，采集失败证据保存在该目录之外。
- 主要原始日志 SHA-256：`editor.log` `e7f23c5e886eb90aec9f1bcec1cce04bab35246d073c6423c6137bc46d929f92`；`player-720/player.log` `7462d8e1dcf6f2b83cb83bb21069c37cc5387e32600db9b24833935c8bec43af`；`player-768/player.log` `40d2cd78917042d4c02edd6bf4668bae5ba0a7c690d271cdb88e3fa6d2df6676`。
- `E/input-fingerprints.json` 记录 38 个验收输入的指纹，文件 SHA-256 为 `b29728af597a9dba080269c038e003f904bfc6e3041c0a8238bcad2af502aa1e`。Player 两个暂存工程各 11 个夹具文件逐字节指纹差异为 0。
- `task_2880787f` 可复用 `C/me-editor.exe`、候选清单、`E/editor.log`、`E/editor-isolated/editor.log` 和两张 Player 贴底离屏图。退修入口为按键到脚本的 F06 路径、Editor 万行会话初始化、抓帧尺寸、组合探针栈溢出、旧输入焦点和同槽跟焦。修复后的候选需复跑本单门禁。

## 跨包测试

- `cargo test --locked --offline -q -p me-ui --test virtual_list` 退出 0，8 项通过。几何／复用算法实扫 85,671 个位置，0～599690 px，步长 7.0 px，峰值 active=8、total=8，每次 free≤4，末行存在。该结果是算法测试证据，正式 Editor Game 全行程仍按 VL-04 失败登记。
- `cargo test --locked --offline -q -p me-ui-bridge --test canvas_virtual_list_runtime --config profile.test.package.me-script.opt-level=1` 在 `318231b` 生产源码及任务分支测试探针上实测退出 101，7 通过、1 失败。两种同键重排释放在桥接层通过。唯一失败 `cross_row_navigation_preserves_the_control_slot` 重现子 QA 同槽跟焦缺陷，实测 `(d, 14v0)`、预期 `(e, 16v0)`，25 px 最小滚动断言未到达。日志 `E/bridge.log` SHA-256 `15358867e4183a4fbc17c7fe997658f0ba1a218e0d392c327fcd48c8e42de1b2`。
- 子 QA 的 `90102ca` 基线回执位于 `docs/test-records/subtask_45d6f9cc.md`。复算 7 份日志均与回执 SHA-256 相同，包含 8 项算法、7 项运行态、5 项历史归档、3 项脚本、2 项场景脚本和 1 项固定步 Tab 通过；同槽跟焦探针退出 101。按 ArrowDown 后实测焦点仍在 d 行的输入框，预期 e 行同槽并最小滚动 25 px，滚动断言尚未到达。复现：`cargo test --locked --offline -q -p me-ui-bridge --test canvas_virtual_list_runtime --config profile.test.package.me-script.opt-level=1 cross_row_navigation_preserves_the_control_slot`。固定步 Tab 用例和完整 Shift+Tab、实体删除后跟焦属于不同覆盖范围。
- 提交首份退修回执时，`318231b` 源级桥接、归档、脚本与固定步 Tab 的补跑仍在受管队列。上方桥接结果为补跑后追加。

## 同候选渲染纹理并测

- `task_d77c1f64` 的旧回执候选为 `3ab8d0f`。本轮用 `C/me-editor.exe --nographics --verify-camera-render-texture "$E/camera-render-texture"` 实测 `318231b`，退出 1。架构、资产及夹具自检分别退出 0，日志 `arch.log`、`assets.log`、`rt-fixtures.log`。作者报告在 `E/camera-render-texture/authoring-report.json`。
- CRTU-01 架构、资产通过，零空闲显存未独立测量；02～05 已覆盖资产草稿应用、作者绑定、竞争和 Sprite 恢复子断言，03 的 S1-A 隔离两档通过；06 双尺寸 S1-B 的 P1-06/07/11 预期蓝/蓝/珊瑚，实测均为 [10,60,30]；07 S2-1 基准通过，S2-2 恢复像素 P2-05 预期白、实测黑；08 S2-3 清屏及 S2-4 的白块恢复失败；09 Editor S2-5 棋盘格失败，Player 两档均退出 1、报 `MissingRenderTexture` 且无 PNG；10 作者态写盘阻断断言通过，S1-Stop 两档在前置 Resize 断言失败；11 作者窄栏报告三档各 24 控件、裁切与重叠均为 0，S2-1 生成 Frame Debugger 证据；12 四对像素完全相等，八对缺 Editor 抓帧。
- Player 用 `python -B scripts/generate-camera-render-texture-fixtures.py --project <临时项目> --state <状态>` 生成各独立场景，再用 `C/me-player.exe --project <临时项目> --frames 2 --width <宽> --height <高> --headless-capture <PNG>`。六合法状态 × 两尺寸共 12 次退出 0；`E/compare-rt.py` 双端全画幅核对退出 1，`E/rt-image-comparison.json` 中 S1-A、S2-1 各两档 MAE_RGB=0、MaxChannelDiff=0。详细证据可供 `task_d77c1f64`、`task_e0a87178` 引用。

## 首轮栈溢出的诊断复跑

将 `318231b` Editor 复制到本地诊断目录，仅把 PE 栈保留从 1 MiB 扩大至 32 MiB。使用相同离屏门禁和夹具复跑，退出 1，生成 14 条逐项结果。正式 Editor 的栈溢出结论仍以原始冻结文件的回执为准。

| 门禁 | 诊断实测与复验判据 |
| --- | --- |
| VL-02 | 缺 Editor 事务日志。预期参数修改可单笔撤销、重做，且作者 `Content` 保持原样。 |
| UE-VL-01 | 首个入口 `Menu_GameObject` 缺 Editor 事务日志。预期四入口均可创建预设并单步撤回。 |
| UE-VL-02 | Edit Template 之后源模板未显示。Play／Stop 显隐和 Prefab 直绑断言未到达。 |
| UE-VL-03 | 缺 Editor 事务日志。单笔拖动、Esc 回退、删除重连尚未完成断言。 |
| UE-VL-04 | 缺 Editor 事务日志。一键自愈后应具备可单步撤销的事务。 |
| UE-VL-05 | 未找到第 0 行 `FocusProbeInput`。IME、下拉回收与同槽跟焦断言未到达。 |
| UE-VL-06 | 诊断进程内通过 200 px 宽度及结构检查。 |

复现脚本为 `E/authoring-diagnostic/run.py`。报告 `E/authoring-diagnostic/diagnostic-stack/verification/virtual-list-gates.json` 的 SHA-256 为 `f4a3014a252552a5181cdf4d013a5a28b2e4348ed018be45fd507cfb2204cccc`。同目录 `identity.json` 记录原文件、诊断副本和栈保留字段，`verification.command.json` 记录实际启动参数。
- 自动执行策略拒绝递归删除本单 14 个渲染纹理临时 Player 工程。约 300 KiB 生成工程留在工作树忽略目录 `tmp/docs-artifacts/testing-batches/camera-render-texture/`，未入版本。
