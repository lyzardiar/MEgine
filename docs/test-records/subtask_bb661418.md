# subtask_bb661418：冻结候选粒子碰撞双端回归

- 候选源提交 `daf9c338700694b626db5b06ee9b15d9646316a5`，Release，`x86_64-pc-windows-msvc`；未重新构建。候选清单 `G:/work/github/MEgine/tmp/shared-release-candidates/daf9c33/candidate.json` SHA-256 `b2e0b3af49cfee23f91b6d4b7086fdce6e8f6c630589dbb1a50601970f17c623`。Editor `813544be632ca1e13ce611e09d943f54d9a23b6f56fd29bce88a2eaebdc27a51`，Player `d2463fa690c9a343f45afd147949e1575697fb0fbb3006097941441e44b749a2`，与清单一致。
- 验证输入 `scripts/verify-particles-2d-collision.ps1` SHA-256 `9d82c21d758710823e60b98a169fa56ad63f2296f8c8d625dbe3c8a775acce5a`，`assets/particles-2d-collision/verify.py` SHA-256 `21675fcb90d9c6024d85f521706c24de3b6807f04c4c055df9235e7138a652ee`；脚本及粒子夹具目录与候选提交无差异。
- 执行命令（输出目录必须为不存在的新目录）：

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/verify-particles-2d-collision.ps1 -Editor G:/work/github/MEgine/tmp/shared-release-candidates/daf9c33/me-editor.exe -Player G:/work/github/MEgine/tmp/shared-release-candidates/daf9c33/me-player.exe -Output tmp/docs-artifacts/subtask_bb661418/daf9c33 -LegacyEditorFrames G:/work/github/MEgine/tmp/docs-artifacts/particles-2d-noise/task_eeebe6b2/qa-49c145a/collision -LegacyPlayerFrames G:/work/github/MEgine/tmp/docs-artifacts/task_2d76ce45/legacy-player-1d6d721
```

- 脚本退出 0；Editor 一次退出 0，Player 64 次全部退出 0，Python 比较器退出 0（66 个 `.exit` 均为 0）。首次未加 `-ExecutionPolicy Bypass` 运行被本机策略拦截、退出 1，未运行测试；上方命令为实际成功复现方式。
- SweepAndFilter、TieAndCorner、BudgetAndRegression、BudgetAndRegressionT5b 各 6 个检查点，LegacyMain 8 个，共 32 个：CPU 真值、双端报告和像素检查通过；两轮同端一致，双端 RGBA 一致。LegacyMain 八帧分别与独立历史 Editor 和 Player 帧 RGBA 一致；历史对比仅适用于 LegacyMain。报告浮点双端容差 1e-4，其他像素探针按比较器规则检查。
- 比较日志 SHA-256 `d81a98359176f433dc848fb66fd8bc1df83c6d66c350d4b3c832c3c76509a1ba`；日志、逐次命令与退出码、JSON 和离屏帧共享归档 `G:/work/github/MEgine/tmp/docs-artifacts/task_2736f17b/daf9c33/particles/`，本工作树原始路径 `tmp/docs-artifacts/subtask_bb661418/daf9c33/`。无失败项；结论仅针对该冻结候选及脚本覆盖范围。
