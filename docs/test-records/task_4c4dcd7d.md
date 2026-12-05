# task_4c4dcd7d · SW-05 补证视觉复核

**当前结论：修复后的 Debug 候选两档补证复核通过，合入修复后的 Release 签收仍缺候选。** 200 px 再次 Play F0 的组根原帧已能同帧读到 Badge Green #101 和 Sleeve Cyan #201。补证记录见下节，旧 Release 的结果保留在后文。

## task_122742d7 补证复核

复核代码候选 `8c6c42759ff5eeaebd6f75fe17da0b5e99c5da2d` 的 Windows Debug 原帧。补证目录为 `G:/work/github/MEgine/tmp/docs-artifacts/task_122742d7/debug/`。[前置回执](task_122742d7.md)

- 实读报告 SHA-256 `f9d20eddaf7eba4491cb80f0d5b9c55cae5cb2768072795e01754f6540b6c7fd`，报告记录的 Debug Editor SHA-256 为 `4c3e4a584e4265fa43a2effc92f02ae24da89ea8d197f02df45e10fdbb086dd6`。两档 Editor 原回放退出 0。夹具实算 SHA-256 `6dae3590904e5a3d89573256eab1ece4b1260ed801410d1fde4dadb71897c894`，与旧 Release 一致。
- 实读 340／200 px 的组根 PNG SHA-256 分别为 `73e6b3087faeb23c0f734f99fa3b81dfba28ddb481e04169e1ae2d43dd19cdea`、`c8a39fdfb940d11a70df4f8e4e51a563f798a772443740c146693d5294a36929`。两档 `steps.jsonl` SHA-256 分别为 `58c7cae0df6e1e41aa919fd86610b82957fe09a0448e32d0f04d633a291ce9ea`、`3602fb6b5a4e876c5a3db135707a25bbe422a31aaad9b3054cfdf760787eafd2`。同屏裁图保存在 `G:/work/github/MEgine/tmp/docs-artifacts/task_4c4dcd7d/restart-f0-root-visual-recheck.png`。

下表帧名分别在 Debug 的 `inspect/` 和 `inspect-narrow/` 下，日志行号顺序为 340／200 px。

| 检查 | 两档 Debug 判定 | 帧与操作日志 |
| --- | --- | --- |
| Pause F14 | 通过。组根可读当前 Cyan #201 和排队 Amber #202，成员可读排队及请求焦点。两组 Inspector 帧与旧 Release 对应帧逐像素一致，Game 排队前后 0 像素差异。 | `pause-f14-root.png`、`pause-f14-queued.png`、`f14.png`、`pause-f14.png`。两档第 125–128 行。 |
| 再次 Play F0 组根 | **两档通过。** 340 px 的 Badge 和 Sleeve 行在 y=683／726，200 px 在 y=93／156。同一帧完整可读 `Green #101` 与 `Cyan #201`，逐帧重算值端文字像素为 88／85，两行完整落在 InspectorBody。组根 #2，step=0、tick=0，无排队、拒绝或上次结果。 | `restart-f0-root.png`。第 192–195／193–196 行。 |
| 再次 Play F0 成员 | 两档通过。成员 #4 的 Active Cyan #201 入镜，无上次请求。两帧与已复核的旧 Release 对应帧逐像素一致。 | `restart-f0-member.png`。第 192、196／193、197 行。 |
| F16 组根及成员拒绝区 | 两档通过。两处均显示完整的 #101 越类拒绝原因，Active 保持 Amber #202。四张原帧和对应拒绝像素记录与已复核的旧 Release 一致。 | `play-f16-root.png`、`play-f16-member.png`。第 132–137／132–138 行。 |
| 双向焦点 | 两档通过。各 125 条 `focus`、9 条 `folded-focus` 与旧 Release 的操作及结果一致。 | `tab-forward.png`、`tab-reverse.png`；`steps.jsonl` 的焦点记录。 |
| Stop 焦点 | 两档通过。切回组根时聚焦折叠头，留在成员时回到 Author Part，工具栏停止后保留 PlayButton。组根 Stop 原帧的 Inspector 区域与旧 Release 逐像素一致。 | `pre-stop-queued.png`、`stop-root.png`、`stop-member.png`。第 155–157、197–200／156–158、198–201 行。 |
| 按钮子节点点击 | 两档各四次通过。标签点击命中 Badge #3、组根 #2、Sleeve #4，工具栏图标命中父按钮并停止。 | 第 17–19、200／17–19、201 行的 `child-click`。 |

本轮原帧、日志和像素抽查、`python -B scripts/verify-sprite-skinning-2d-swap.py --fixture-only` 均退出 0。前置探针及验证脚本在修复候选和当前工作树一致，`git diff --exit-code 8c6c427 HEAD -- crates/me-editor/src/headless_skinning_2d/swap.rs scripts/verify-sprite-skinning-2d-swap.py` 退出 0。

共享冻结目录中可解析的 54 份候选清单均早于或未包含修复，包括 task_f22d7740 回执的 `4da3040c1008a8fc3371a42553e76da9575c8612` 和较新的 `50f0525099873a342b5306f9da00a55a63283af2`。源码已合入 `a1c9b24`。下一共享 Release 批次需冻结包含 `8c6c427` 的 Windows x86_64 MSVC Editor，并使用该候选同时生成两档原帧、`steps.jsonl` 和报告。本视觉单未另行构建 Release，未执行 Player 回归。

```powershell
crew-build -- python -B scripts/verify-sprite-skinning-2d-swap.py --editor-probes-only --binary-dir $releaseCandidateDir --commit $releaseCandidateSha --output tmp/docs-artifacts/task_4c4dcd7d/release
```

## 前次 Release 复核

旧候选两档运行状态、键盘焦点和按钮点击均通过。200 px 再次 Play F0 的组根帧缺少成员读数，同候选重放复现了原帧，组根选择及会话状态正确。

## 依据和指纹

按 [换装 Inspector UE §5](../designs/sprite-skinning-2d-part-swap-ue.md#5-sw-05-离屏走查交接) 复核，沿用 [task_657f81f8](task_657f81f8.md) 对作者事务及运行状态的判读和 [task_e2171de3](task_e2171de3.md) 的冻结输入。只提交本记录。

- Windows x86_64 MSVC Release 源码 `4b194a27e10910e686a36a3667aba67b2e957109`。二进制目录 `G:/work/github/MEgine/tmp/shared-release-candidates/4b194a2/`。实读 Editor SHA-256 `a89d1a80941273db6796eebfa83d49b692b196eecf181c39af88b7ba1a282476`，清单 SHA-256 `08c8fa43dc8467635ce5ea09e71334db1731d62b4e77fe96844aa2a0d5a69032`。
- 原帧和日志相对于 `G:/work/github/MEgine/tmp/docs-artifacts/task_e2171de3/4b194a2/`。实读 `report.json` SHA-256 `44af7fd5e402e69a8a44c2cf70a276a5bde73bce13ff02096af84a74aecf80f3`。夹具复核 SHA-256 `6dae3590904e5a3d89573256eab1ece4b1260ed801410d1fde4dadb71897c894`。
- 340 px 为 `inspect/`，1600×900，`steps.jsonl` SHA-256 `757f6832ef11e26f3fd848715ecf67237a7797b1cf62fefd976d3802449b2429`。200 px 为 `inspect-narrow/`，880×640，`steps.jsonl` SHA-256 `66a6d8449ea1770d933cffd7d8071a76f609066b07019761347bdba95f5f7d3d`。两档进程日志分别为 `inspect.log` 和 `inspect-narrow.log`，均退出 0。

## 逐项判定

表内帧名分别在两档目录中查阅，日志行号顺序为 340／200 px。

| 检查 | 340 px | 200 px | 帧与操作日志 |
| --- | --- | --- | --- |
| Pause F14 组根 | 通过。Cyan #201 仍生效，Amber #202 排到下个固定步。 | 通过。Cyan #201 和排队 Amber #202 均已入镜，`step` 换到下一行。 | `pause-f14-root.png`；两档日志第 125–128 行。 |
| Pause F14 成员及 Game | 通过。请求焦点可见，成员显示只读作者、当前 Cyan #201 和排队 Amber #202。 | 排队与请求焦点可见。该帧为排队区滚动取证，成员当前值被上方区域遮住，由第 126 行状态及组根帧确认 Cyan #201。 | `pause-f14-queued.png`；两档 `f14.png` 与 `pause-f14.png` 全帧 RGBA 差异均为 0 像素。第 129 行确认 F15 才生效。 |
| 再次 Play F0 组根 | 通过。组根 #2，Badge Green #101、Sleeve Cyan #201 均入镜，请求区为空。 | **截图未通过，状态通过。** 选中组根 #2，帧底只露出共享骨架卡头。Green #101、Cyan #201 的 y 分别为 792、855，超出 640 px 帧高。 | `restart-f0-root.png`；第 192–193／193–194 行。 |
| 再次 Play F0 成员 | 通过。成员 #4 恢复 Cyan #201，无排队、拒绝或上次结果。 | 通过。成员 #4 的 Active Cyan #201 已入镜（y=93），运行快照与常规一致。 | `restart-f0-member.png`；第 192、194／193、195 行，`step=0`、`tick=0`、pending 为空、rejections 为空。 |
| F16 组根拒绝区 | 通过。Amber #202 仍可见，拒绝 #101 的完整原因分两行，末行 `#20` 可读。 | 通过。Amber #202 仍可见，拒绝 #101 与 `Sleeve #20` 分两行入镜。 | `play-f16-root.png`、`f16.png`；第 132、135–137／132、136–138 行。两行红色像素 564／66 和 459／183。 |
| F16 成员拒绝区 | 通过。拒绝 #101 及完整原因单行可读，Active Amber #202 同时可见。 | 通过。两行拒绝文案完整入镜。此帧只露出请求与拒绝区，Active Amber #202 由 F16 组根帧和成员运行快照确认。 | `play-f16-member.png`、`f16.png`；第 132–134／132–135 行。拒绝行红色像素 642 和 459／183。 |
| 双向焦点 | 通过。Edit 组根、Shared 成员和 Independent Rig，Play／Pause 两卡及 Stop 后 Edit 两卡均覆盖。 | 通过。相同顺序，折叠时只留卡头。Stop 后组根跨屏导航时滚动位置从 10 到 296 px，焦点保持可见。 | `select-root-focus.png`、`tab-forward.png`、`tab-reverse.png`、`stop-{root,member}.png`。两档各 125 条 `focus`、9 条 `folded-focus`，逐条核对正反顺序、可见性和轮廓。 |
| Stop 焦点 | 通过。恢复组根时 Request Part 转到组根折叠头。同一成员下回到 Author Part。点击工具栏停止时保留 PlayButton 焦点。 | 通过。三个落点一致。 | `pre-stop-queued.png`、`stop-root.png`、`stop-member.png`；第 155–157、195–198／156–158、196–199 行。另确认作者 #201、选中 #2、Undo 1／Redo 0、dirty=false、Edit tick 7。 |
| 按钮子节点点击 | 通过。依次从文字 `::lbl` 到 Badge #3、组根 #2、Sleeve #4。工具栏由 `PlayButton::ic` 命中父按钮并退出 Play。 | 通过。四次目标与常规一致，均从子节点坐标派发。 | 第 17–19、198／17–19、199 行 `child-click` 记录坐标、解析后的按钮及选中项或 Play 状态。 |

## 定向复现与交接

```powershell
python -B scripts/verify-sprite-skinning-2d-swap.py --fixture-only
crew-build -- python -B scripts/verify-sprite-skinning-2d-swap.py --editor-probes-only --binary-dir G:/work/github/MEgine/tmp/shared-release-candidates/4b194a2 --commit 4b194a27e10910e686a36a3667aba67b2e957109 --output tmp/docs-artifacts/task_4c4dcd7d/repro
```

- 两条命令均退出 0。独立读取原始 PNG 和 JSONL 的尺寸、焦点顺序、F14 RGBA 差异及 F16 红色像素也退出 0。两张抽检对照图 `f14-restart.png`、`f16.png` 和复现摘要保存在 `G:/work/github/MEgine/tmp/docs-artifacts/task_4c4dcd7d/`。
- 复现报告 SHA-256 `f521f2352e61b07fa316984c2430a5668656fade2f2454f3fbc755079c5d403b`。原始与复现的 `inspect-narrow/restart-f0-root.png` SHA-256 均为 `ed0127b348c2bfa850700544ad1061d0f1b005d83ec2056739915c7884dcaaf5`。报告的自动通过仅校验控件树文本及实体，允许屏外控件通过。
- 当前探针在 `crates/me-editor/src/headless_skinning_2d/swap.rs` 的 `restart-f0-root` 捕获前直接选择组根并截图，成员捕获前会滚动到 Active。补证需在组根截图前滚动到 Sleeve Active，校验其文字包含在 InspectorBody 且实际渲染入帧；200 px 优先保留能同时读到两成员 Active 的一帧。建议将同样的截图边界断言覆盖 F14 组根 Active／Queued 与 F0 组根及成员 Active，避免文本存在即通过。
- 前次 340 px 的 `Select Root` 截字已在本候选的 `select-root-focus.png` 同步控件记录中得到完整文案，实测宽 64 px，并通过冻结探针的文字测宽断言。前次无效绑定摘要缺 Amber #202 的历史判读见 task_657f81f8，本次交接的两档正常场景包没有缺切片变体帧，该案沿用其独立验收证据。本轮复用 Release 产物，未编译、未重跑 Player 或 SW-01～04。
