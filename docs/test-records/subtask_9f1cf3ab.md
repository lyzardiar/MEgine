# 输入动作 Player Release 验收：subtask_9f1cf3ab

候选 `921d2586c9dfa3b23a6da36849038781ac4ae480`；冻结清单 `G:/work/github/MEgine/tmp/shared-release-candidates/921d258/candidate.json` SHA-256 `9f8fae6eac78f0f76ed8db5b5e39e33c37fc2e830aa7701ebc336cef5c8831aa`；Player SHA-256 `2264b08164af6a70101b9191274ddeafdf5c7295742c6618d4a86806cfc6de36`，均匹配。目标 x86_64-pc-windows-msvc Release，未重建；全程离屏。

证据及临时探针根目录：`G:/work/github/MEgine/tmp/docs-artifacts/testing-batches/input-action-bindings/player/`。基础夹具为 `assets/input-action-bindings/repros/action-truth.ron`，真值检查涵盖有序事件、按住集和 Jump 标签；规格另要求的文本和专项由独立探针检查。

- `python scripts/run-input-action-truth.py --player G:/work/github/MEgine/tmp/shared-release-candidates/921d258/me-player.exe --out G:/work/github/MEgine/tmp/docs-artifacts/testing-batches/input-action-bindings/player/driver`：退出 1，F01–F11 检查点通过，F12 事件 `[]`，预期 `[(Gameplay/Jump, Started)]`，`driver/f16.log`。未到 F16，因此标准完整序列无法提取 F16 快照。
- `python G:/work/github/MEgine/tmp/docs-artifacts/testing-batches/input-action-bindings/player/probe.py`：脚本退出 0（各 Player 子进程退出码见 `results.json`）；两尺寸完整回放各退出 1，F01–F11 通过，均在 F12 同一差异停止。逐帧探针来自 `assets/input-action-bindings/repros/action-truth.ron:3`，F12 位于该文件第 14 行。F11 原夹具没有文本断言，不能据 F11 PASS 推定文本正确。
- 独立 F16 从基线单帧完成并保存覆盖；两尺寸各退出 0、F16 PASS，复制快照后启动新 Player，首帧 K 标签及 K 的 Started/Released 均 PASS、退出 0；快照 SHA-256 `768421e750646a9dfbe100ece1ee1a92575a2b8ca3e883783fbccad400fbb741`。这是为绕开 F12 所做独立验证，不能替代完整 F01–F16 顺序的提取。
- RB-SWAP 两尺寸退出 0，Jump=E、Interact=Space；RB-CORRUPT 两尺寸退出 0，各恰好 1 条 CorruptInputOverrides，回退 Space 且动作正常。损坏文件前后 SHA-256 均为 `ca9f13acef59cff98c874f2056324619772e390a4244834e467990a14fd3fa69`。
- `python G:/work/github/MEgine/tmp/docs-artifacts/testing-batches/input-action-bindings/player/supplement.py`：脚本退出 0；F01 后独立 F13 两尺寸通过；F14–F16 两尺寸通过，F17 两尺寸均退出 1，事件 `[]`，预期 Jump Started/Released。旧工程修正坐标后两尺寸退出 0，点击两次分别显示 `Clicks: 1 | Crate Order: 10 (Front)` 和 `Clicks: 2 | Crate Order: 1 (Behind)`，隔离工程未生成 ProjectSettings。首次 legacy 探针坐标落在按钮外、退出 1，见 `legacy-*.log`；有效结果见 `legacy-corrected-*.log`。本任务仅覆盖 Player，Editor Play/Stop 与 scene_dirty 不在本回执内。
- `python G:/work/github/MEgine/tmp/docs-artifacts/testing-batches/input-action-bindings/player/extra.py`：脚本退出 0；两尺寸 F16 后独立 F18 退出 1，事件 `[]`，预期 Jump Started/Released；两尺寸为 F11 增加 `ChatInput` 文本 ` 你好` 断言后退出 1，实际日志为空（`f11-text-*.log`）。场景 `assets/input-action-bindings/scenes/ActionArena.mscene.ron` 的 ChatInput 未配置文本目标，日志出现 InputTextTargetMissing(Unassigned)；文本断言字段定义于 `crates/me-player/src/canvas_events.rs:97`。F17/F18 的复现与完整序列不同，需修复后重跑完整序列定位。
- 源与隔离工程 InputActions.ron 最终 SHA-256 均为 `c4b7d3f8d7880123bcb4b977cdacba788df5fcfc4f96ea7b1fc7383f98ae1379`。旧工程源与副本未建档。

结论：候选 Player 未通过双尺寸完整验收。修复 F11 文本目标及 F12、F17、F18 事件差异后，重新执行原始完整双尺寸序列，在真实 F16 与 F18 之间提取覆盖并重开；不能将独立单帧成功视作全链通过。
