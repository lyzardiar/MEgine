# task_898e2a3c · 共享骨架与部件换装验收

正式验收通过，范围限定于与 task_b381e379 共用的集成提交 `92e9e49b09e8b9963f34e18b61fb693235c19cfc`。复用冻结 Windows x86_64 MSVC Release，未重新编译或修改业务源码。当前 `origin/rewrite/v2` 为 `3f0f1ebbcae92658378d71a57f3f21d8de3c5d55`，包含该候选但已有后续源码变更，本回执不代表后续提交已验收。换装脚本和夹具与候选一致：`git diff --quiet 92e9e49 HEAD -- scripts/verify-sprite-skinning-2d-swap.py assets/sprite-skinning-2d` 退出 0。

候选 `G:/work/github/MEgine/tmp/shared-release-candidates/92e9e49/`，清单 SHA-256 `2a5ce2e646a4971dfceea1ad681ed83a6b90c2164e109d7626bb6fe0a15eda1a`；Editor `be8490d725780af5a047bdaa7e4edac59ae904747d6adfb7a0e94ed04759afc2`，Player `2ad744b1a3be1c35842d8c2ec8ca4c55377e0d8c8b35451a8efcd1639a2e0b58`，CLI `9067837b5136856333be68d5c1dedd2e61be508e55d85d4dc59194cdf791c356`。换装夹具聚合 SHA-256 `6dae3590904e5a3d89573256eab1ece4b1260ed801410d1fde4dadb71897c894`。旧夹具逐文件指纹见报告。

实现前同源基线 `e7f8c3ee551912b420010b8d924fd4dbffcb5c3d`：Editor 实际构建来源 `b7a4f1a`，SHA-256 `a76aa38933cd33ebb24298dd040ca96d501ea5e9199079cd7d722a5b4a580619`；Player 来源 `e289dba`，SHA-256 `fcd542f71be2c7f0801094ec9100f3fa3efc9251db3ddf42705e7d5606e81091`。两个来源与基线的 Cargo、源码、依赖及旧蒙皮资产一致，既有基线清单 `G:/work/github/MEgine/tmp/docs-artifacts/task_898e2a3c/baseline/baseline.json` SHA-256 `8db8a6f4cf9199e2827a133ec6c24e36b14b55cfd7e5940ecf2680b1812933d2`。

## 执行和结果

```powershell
crew-build -- python -B scripts/verify-sprite-skinning-2d-swap.py --binary-dir G:/work/github/MEgine/tmp/shared-release-candidates/92e9e49 --commit 92e9e49b09e8b9963f34e18b61fb693235c19cfc --baseline-dir G:/work/github/MEgine/tmp/docs-artifacts/task_898e2a3c/baseline/bin --baseline-commit e7f8c3ee551912b420010b8d924fd4dbffcb5c3d --output tmp/docs-artifacts/task_898e2a3c/92e9e49
```

总退出码 0，15 项检查通过、0 失败；51 条子命令均符合预期，38 条退出 0、13 条负向拒绝退出 1，逐条参数和退出码见报告。首次使用共享绝对输出路径在参数预检退出 2（脚本要求工作树内 `tmp/docs-artifacts`），未执行用例；上述修正命令为正式结果。

| 验收项 | 实测结果 |
| --- | --- |
| SW-01 | 通过：Editor／Player 各 31 步和 F0、F14、F15、F16、F17、F30 六帧对账，暂停排队、生效、拒绝符合真值，子命令退出 0。 |
| SW-02 | 通过：未知类别、未知部件、不同骨架、缺失切片、非法权重、重复类别和未启用损坏部件均符合预期诊断及回退；六类损坏 Editor 退出 0、Player 和 Cook 各退出 1，未启用损坏部件 Editor／Player 退出 0、Cook 退出 1。 |
| SW-03 | 通过：Release 作者 RON／Cook 回放、Undo／Redo、保存重开及 GUID、Stop 恢复和重新 Play，以及 v18～20 历史归档读取；相关子命令退出 0。 |
| SW-04 | 通过：同 Vulkan / AMD Radeon RX 6800 XT（vendor 4098、device 29631）比较实现前与候选，Editor／Player 的 Bend F0、F15、F30 和 PixelPerfect 两种分辨率 F30 共 10 对全帧 RGBA 差异像素数均为 0；抓帧子命令退出 0。历史归档读取通过。 |
| SW-05 | 自动检查通过：340 和 200 px 两档各覆盖 14 个交互／截图检查点及正反向键盘焦点，相关子命令退出 0；原始证据交 task_657f81f8 做视觉复核。 |

复用 task_f8195b11 的 Scene 25 项和 Cook 1 项定向通过证据；本次已补跑此前 E0432 未启动的正式 Release 作者回放。无本单失败项；视觉人工判读由 task_657f81f8 执行。

## 证据与交接

共享证据根 `G:/work/github/MEgine/tmp/docs-artifacts/task_898e2a3c/92e9e49/`。报告 `report.json` SHA-256 `e2cc83ead6ee6f39f3025a2e76031c35c807b2ed0f733f60efec5cfdd7989334`，含完整子命令、适配器、旧夹具指纹和逐帧 RGBA 指纹。两档截图与交互原始日志分别为 `inspect/`、`inspect-narrow/` 及其 `steps.jsonl`；旧蒙皮对照帧为 `legacy-editor-baseline/`、`legacy-editor-candidate/` 和 `baseline-player-*`、`candidate-player-*`。原始报告中的工作树路径记录执行时位置，共享副本保留了报告、日志与抓帧；隔离项目、打包目录和可执行副本未复制。
