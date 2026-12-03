# subtask_1312ca63｜QuickJS 生命周期、热重载与调试器回归

候选 `5651798143d9ef62e83795e64fdd50f03a7d99d6`，Windows x64 MSVC Release；复用 `G:/work/github/MEgine/tmp/shared-release-candidates/5651798/candidate.json`，未重建。Editor SHA-256 `0b86027bafea88cbbe0538a49fbabf89d12223e9ef78aae61d4e2268e22d5c7d`，Player `292098bfe9d068a2918c16adf1ed1f365e089b0c8290ca748fa16d080f000d03`，均与清单一致。测试工作树 HEAD `6ada881755e483cd18511c68438a43e68556d0f9`，回放实际代码以冻结二进制为准。

回执根目录 `$out = 'G:/work/github/MEgine/tmp/docs-artifacts/script-execution-priority/task_3bb5a493/lifecycle-debugger'`；`$editor`、`$player` 为候选目录内同名 exe。所有运行均为后台离屏；日志文件在该目录下。

| 命令（PowerShell，`$out` 如上） | 退出码与实测结果 |
| --- | --- |
| `& $editor --nographics --verify-script-lifecycle "$out/lifecycle"` | 0；6 组 PASS：作者字段、帧异常回滚、激活与点击、超时隔离、两轮 Play/Stop、旧 Canvas；超时 51.4 ms，健康槽到 F5。日志 `lifecycle.log`。 |
| `& $editor --nographics --verify-script-ui "$out/ui"` | 0；三个布局 1600×900、1024×720、880×640，最窄 Inspector 200 px，30 控件；`ui.log`。 |
| `& $editor --nographics --verify-script-hot-reload "$out/hot-reload" --capture-hr02` | 0；`hot-reload/run-8e4344c7de4163c07c04b6aebc2a4028/steps.jsonl` 41 条，包含拒绝、恢复、Editor 暂停、DAP 恢复和 Stop；两张 HR02 离屏图；`hot-reload.log`。内置断言通过，未额外复跑历史外部 `verify-review.py`。 |
| `& $editor --nographics --verify-script-debugger "$out/debugger"` | 0；入口报告 S1–S9、三档暂停几何及非插桩 TS 回放通过；20 样本 VM hook 0.126 ms、DAP p95 0.732 ms、Stop 1.469 ms；`debugger.log`。不将该摘要扩大解释为每项 D1–D12 均已独立核验。 |
| `& $player --project "$out/lifecycle/project" --scene assets/script-lifecycle-mvp/scenes/Main.mscene.ron --width 1280 --height 720 --frames 0 --headless-capture "$out/player-f00.png"` | 0；像素 (424,360)=(26,217,115)，(640,360)=(13,18,26)；`player-f00.log`。 |
| 同上改为 `--frames 30 --simulate-click 440,650 --simulate-click 840,650 --headless-capture "$out/player-f30.png"` | 0；两个点击各 1 次，(424,360)=(13,18,26)，(640,360)=(26,217,115)；`player-f30.log`。 |
| `& $player --project "$out/lifecycle/project" --scene assets/script-lifecycle-mvp/scenes/BrokenMissingScript.mscene.ron --width 320 --height 180 --headless-capture "$out/missing-result.png"` | 1，符合负例；夹具由 Main 拷贝，将 CounterMover 槽 `script_guid` 设 None、路径设 `assets/script-lifecycle-mvp/Scripts/DoesNotExist.js`；报 `script asset preflight failed`；`player-missing-script-noguid.log`。仅改路径保留原 GUID 会自动恢复旧路径并退出 0，见 `player-missing-script.log`，不能作为缺失资产负例。 |
| `& $player --project "$out/debugger/project" --scene assets/script-debugger-mvp/scenes/Main.mscene.ron --width 1280 --height 720 --frames 4 --headless-capture "$out/player-debugger.png"` | 0；`player-debugger.log`，确认加载和抓帧；未独立断言 Player 数值或网络监听状态。 |

变更路径仅本记录；原始证据均在上述共享 tmp 路径。规格 §5 的 SP-01～05 是另一分项，本记录不代其签收；实际 IDE 光标跳转、Player 调试监听状态未在本项复核。未发现本次覆盖内失败；日志中 BoomFrame2、ExecutionTimeout 和不支持语法为预期隔离测试。
