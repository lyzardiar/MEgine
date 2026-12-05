# task_4c4dcd7d · SW-05 补证视觉复核

**通过。** 冻结 Release `14c7e3c` 的 340／200 px Inspector 均通过本单指定的视觉和交互复核。200 px 再次 Play F0 的组根补证已闭合，Badge Green #101 和 Sleeve Cyan #201 同帧完整可读。

按 [换装 Inspector UE §5](../designs/sprite-skinning-2d-part-swap-ue.md#5-sw-05-离屏走查交接) 复核。作者事务、无效绑定等独立用例沿用 [task_657f81f8](task_657f81f8.md) 的判读。签收远端 `agentcrew/task_8867d93e` 的 `d7c889f3ed4027b46580472634beaf98a049280a`，本轮以该 [QA 回执](task_8867d93e.md) 的 Release 原帧与输入日志统一判定。前次 [4b194a2 Release](task_e2171de3.md) 的窄栏 F0 取景判读和 [Debug 补证](task_122742d7.md) 保留于本记录的 Git 历史。

## 两档逐项判定

证据根目录为主工作区 `tmp/docs-artifacts/task_8867d93e/release-14c7e3c/`。340 px 对应 `inspect/`（1600×900），200 px 对应 `inspect-narrow/`（880×640）。帧名在两档目录下相同，日志行号取各自的 `steps.jsonl`，顺序为 340／200 px。

| 检查 | 340 px | 200 px | 原帧和操作日志 |
| --- | --- | --- | --- |
| Pause F14 组根及成员 | 通过。组根和成员显示当前 Cyan #201，Amber #202 排到下个固定步。 | 通过。组根同帧显示 Cyan #201 和排队 Amber #202，`step` 换行。成员帧取证区显示排队与 Request Part 焦点，当前值由组根帧和运行快照确认。 | `pause-f14-root.png`、`pause-f14-queued.png`。两档第 125–129 行。独立比较 `f14.png` 与 `pause-f14.png`，两档 RGBA 差异均为 0 像素；F15 才切换为 Amber。 |
| 再次 Play F0 组根及成员 | 通过。组根 #2 的 Badge／Sleeve Active Part 行 y=683／726，值端文字像素为 88／85。成员 #4 恢复 Cyan #201。 | 通过。组根 #2 两行矩形分别为 `[688,93,119,17]` 和 `[688,156,114,17]`，均完整落在 `[680,69,200,547]` 的 InspectorBody 内，值端像素为 88／85。成员 #4 恢复 Cyan #201。 | `restart-f0-root.png`、`restart-f0-member.png`。第 192–196／193–197 行。两档 step=tick=0，待消费部件、拒绝列表与 Inspector 请求结果均为空。 |
| F16 组根拒绝区 | 通过。Amber #202 仍显示，完整拒绝原因分两行，红色文字像素为 564／66。 | 通过。Amber #202 仍显示，拒绝 #101 与 `Sleeve #20` 两行均入镜，红色文字像素为 459／183。 | `play-f16-root.png`、`f16.png`。第 132、135–137／132、136–138 行。 |
| F16 成员拒绝区 | 通过。完整文案 `Rejected · #101 · Part is not in Sleeve #20` 单行可读，红色文字像素为 642。 | 通过。完整文案分两行，红色文字像素为 459／183。成员帧取证区显示请求与拒绝，Active Amber #202 由运行快照和组根帧确认。 | `play-f16-member.png`、`f16.png`。第 132–134／132–135 行。 |
| Tab／Shift+Tab 双向焦点 | 通过。Edit 组根、Shared 成员与 Independent Rig，Play／Pause 两卡及 Stop 后 Edit 两卡共 9 条链。 | 通过。与常规栏顺序一致。Stop 后组根焦点链滚动覆盖 10 到 296 px，焦点保持可见。 | `select-root-focus.png`、`tab-forward.png`、`tab-reverse.png`、`stop-root.png`、`stop-member.png`。两档各 125 条 `focus` 命中预期且有可见轮廓，9 条 `folded-focus` 均只保留卡头。正反链逐条对账。 |
| Stop 焦点 | 通过。恢复组根时焦点转到组根折叠头，留在成员时转到 Author Part，工具栏停止后焦点留在 PlayButton。 | 通过。三个落点一致。 | `pre-stop-queued.png`、`stop-root.png`、`stop-member.png`。第 155–157、172、191、197–200／156–158、173、192、198–201 行。作者 #201、选中 #2、Undo 1／Redo 0、dirty=false、Edit tick 7 均恢复。 |
| 按钮子节点点击 | 通过。三个文字子节点冒泡后依次选择 Badge #3、组根 #2、Sleeve #4，工具栏图标冒泡后停止 Play。 | 通过。四次点击目标及行为一致。 | 导航参见 `select-root-focus.png`，Stop 状态参见 `stop-root.png`、`stop-member.png`。第 17–19、200／17–19、201 行的 `child-click` 记录实际坐标、子节点、解析后的父按钮与选中项或 Play 状态。 |

## 候选与证据指纹

Windows x86_64 MSVC Release 源码 `14c7e3ce230a01c194c241914e0e41091c62ad25`，树 `162dbe5b41366a6737dd8a4157d56cdd9b17dee1`。实物来自主工作区 `tmp/shared-release-candidates/14c7e3c/`。

| 实读文件或输入 | SHA-256 |
| --- | --- |
| `candidate.json` | `f51862ff2f89bf602de6e3b8366b9a9e2744b130cdfda69d673d1940cc8c4588` |
| `me-editor.exe` | `44deecf6e2a4f63a22da2d0327d36074137c4dc6921e6708eac8769f5b0f695f` |
| `me-player.exe` | `e5021bd546f3329137e1e0e9f645b3d3eeda28fa89bdd6eaaa726071a0b37114` |
| `me-cli.exe` | `c0f46957eecfb88b7cc4fb62a26c3387d48ef4cada797caa691a119a10837f07` |
| 换装夹具 | `6dae3590904e5a3d89573256eab1ece4b1260ed801410d1fde4dadb71897c894` |
| `report.json` | `3163d0e1eb3876884dadf35290492cbd3fbe889246e1a2877150cedb78959167` |
| `inspect/restart-f0-root.png` | `73e6b3087faeb23c0f734f99fa3b81dfba28ddb481e04169e1ae2d43dd19cdea` |
| `inspect-narrow/restart-f0-root.png` | `c8a39fdfb940d11a70df4f8e4e51a563f798a772443740c146693d5294a36929` |
| `inspect/steps.jsonl` | `58c7cae0df6e1e41aa919fd86610b82957fe09a0448e32d0f04d633a291ce9ea` |
| `inspect-narrow/steps.jsonl` | `3602fb6b5a4e876c5a3db135707a25bbe422a31aaad9b3054cfdf760787eafd2` |

## 验证与交付范围

- 本次实跑 `python -B scripts/verify-sprite-skinning-2d-swap.py --fixture-only`，退出 0，覆盖 7 对资产、3 组网格和 6 帧探针。独立原帧、像素、SHA-256 与 JSONL 复核脚本退出 0，检查两档各 18 个检查点。脚本 `recheck.py` 和两张抽检图 `inspect-review.png`、`inspect-narrow-review.png` 位于主工作区 `tmp/docs-artifacts/task_4c4dcd7d/release-14c7e3c/`。
- `git merge-base --is-ancestor 8c6c427 14c7e3c` 退出 0。以 `git diff --quiet 14c7e3c HEAD -- Cargo.lock assets/sprite-skinning-2d-swap scripts/verify-sprite-skinning-2d-swap.py crates/me-editor/src/headless_skinning_2d/swap.rs docs/designs/sprite-skinning-2d-part-swap-ue.md` 确认复核输入一致，退出 0。
- 已复核 QA 原回放报告与两份进程日志 `inspect.log`、`inspect-narrow.log`。QA 驱动与两个 Editor 进程均退出 0。复现命令如下，输出另存以保留已签收证据。

```powershell
crew-build -- python -B scripts/verify-sprite-skinning-2d-swap.py --editor-probes-only --binary-dir G:/work/github/MEgine/tmp/shared-release-candidates/14c7e3c --commit 14c7e3ce230a01c194c241914e0e41091c62ad25 --output tmp/docs-artifacts/task_4c4dcd7d/replay-14c7e3c
```

本次提交范围为 `docs/test-records/task_4c4dcd7d.md`。本单补证项均已判定，所有指定检查点均已取证。Player、SW-01～04 与缺切片变体沿用各自候选验收记录，本轮复用了 Release 产物。
