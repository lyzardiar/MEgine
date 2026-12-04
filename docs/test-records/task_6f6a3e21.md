# task_6f6a3e21 · Canvas SpriteSwap 共享 Release 验收

## 候选和范围

- 按 `docs/designs/canvas-standard-controls.md` §7.4，使用 `docs/test-records/task_62cf03c6.md` 指定的两条入口执行 SS-01～SS-05。本单仅提交此验收分片。
- 已复核同批 `f8e7d26` 的两份初验 `docs/test-records/subtask_ad93f567.md` 和 `docs/test-records/subtask_c956b27e.md`。远端 `rewrite/v2` 本轮取样为 `3f0f1ebbcae92658378d71a57f3f21d8de3c5d55`。相较初验，锁文件及 CLI、Player、Sprite 资源等运行相关源码有变动，且共享目录当时没有匹配候选，因此复用共享 `target/` 增量构建一次。构建工作树 `39b25b312c7015225eb67eea8e0e71bdeda92caf` 与主干取样仅差两份 QA 分项记录，锁文件 blob 一致。
- Release 配置为原生 `x86_64-pc-windows-msvc`，内嵌构建 ID 为主干取样完整 SHA。三端均核验 PE x64、内嵌 ID 和 SHA-256。
- 以下候选和证据路径均相对于 `G:/work/github/MEgine/`。候选目录 `tmp/shared-release-candidates/3f0f1eb/`，证据目录 `tmp/docs-artifacts/task_6f6a3e21/3f0f1eb/`。

| 候选文件 | SHA-256 |
| --- | --- |
| `candidate.json` | `d57deea1fa95ec28b8f5a51681249cadef78e3af31e57028e21d03d984a217ad` |
| `me-editor.exe` | `a0f21c79da1546e5bb92adef65e0baf3bbc9f99037906cc9a42d912f3d3a3cee` |
| `me-player.exe` | `30a3a429afa13926828f472961cae4f0a1b78431601fb330894382383654dec9` |
| `me-cli.exe` | `2083709920db35d7412541b9c5933667443a1f4e6ab869f30b897fa2bd5d275f` |

## 执行命令和原始证据

下列命令在任务工作树执行。冻结命令对应候选表中的构建工作树。复跑用例保留 `$bins` 和工具所在目录，为每条回放命令指定新的输出目录。

```powershell
$bins = 'G:/work/github/MEgine/tmp/shared-release-candidates/3f0f1eb'
$out = 'G:/work/github/MEgine/tmp/docs-artifacts/task_6f6a3e21/3f0f1eb'
crew-build -- python -B "$out/freeze-release.py"
python -B scripts/verify-canvas-sprite-swap-baselines.py --editor "$bins/me-editor.exe" --player "$bins/me-player.exe" --output "$out/sprite-swap-baselines"
crew-build -- python -B scripts/verify-canvas-sprite-swap.py --editor "$bins/me-editor.exe" --player "$bins/me-player.exe" --cli "$bins/me-cli.exe" --output "$out/sprite-swap-matrix"
crew-build -- python -B "$out/probe-cooked-fallback.py" $bins "$out/cooked-fallback"
python -B "$out/audit-release.py" $bins $out
```

- 冻结脚本执行 `cargo build --locked --offline --release --message-format=short --manifest-path Cargo.toml -p me-editor -p me-player -p me-cli`，退出 `0`。Cargo 报告耗时 11 分 25 秒。证据目录下保留 `build-status.json` 和 `cargo-release.log`。
- 基线与 Inspector 脚本退出 `0`。报告 `sprite-swap-baselines/report.json` SHA-256 `52ee9132ec0669c722c68feceb3186a9383a793e373b5a2bf8ede3532dda3fe3`。SS-01 的逐步 PNG、命令、回调顺序和 ROI 哈希见该目录及 `case-*-{ron,bin}/{editor,player}/step-*`。两端均使用 AMD Radeon RX 6800 XT 与 Vulkan。
- 状态矩阵脚本退出 `0`。报告 `sprite-swap-matrix/report.json` SHA-256 `d8435e6350d381ba4f9b3a342a9ed76788c714602f24018194a8d4903692c034`。矩阵分辨率 320×180，各场景同设备、同后端回放。每步实际引用见 `cases.*.steps[*].hosts.*.controls[*].resolved`，对应 `<case>/{editor,player}/step-NN.{json,png}` 保留逐帧证据，命令、退出码和日志位于各场景目录。
- 补充 Cook 脚本退出 `0`。报告 `cooked-fallback/report.json` SHA-256 `d07cb5f954c58b95a9d7feb72505acd638bd0c750c0d6004bbb981150f361169`。沿用主矩阵夹具与回放，补测 `fallback` 五步和 `recovery-missing/unavailable`。两场景的 Cook、Editor、Player 命令各自退出 `0`，16 组双端 ROI 和 16 次各端固定真值比较的不同像素总数和最大通道差均为 0。这 6 步与主矩阵重复，补的是 BIN 打包路径。
- 汇总核对脚本退出 `1`，报告 `release-audit.json` SHA-256 `c70d85b5bf40f262fa91742dcf0ac73329e44ef393d454d2c4e380a97bf4f82f`。核对了候选及报告中的二进制指纹并重新统计差异。主矩阵报告的 6 个未 Cook 样本由上述报告补齐，真值缺口仍见 `fixed_truth_missing`。
- SS-04 的同候选视觉证据位于 `sprite-swap-baselines/inspector/`，供 `task_82d5fee5` 使用。`inspector.png` 和 `inspector-narrow-fallback.png` 原始帧均为 880×640，栏宽实测 200 px。抽检看到失效切片 `#27` 从 On Pressed 回退到 Off Pressed 的 `#23`，资源恢复后重新命中 `#27`。`ss-04.json` SHA-256 `03b72db655176763f59702b09819a4d5a371d3ae3bb07d3aa71c5162064896e9`。

## 逐项结论

| 用例 | 结果 | 实测 |
| --- | --- | --- |
| SS-01 | 通过 | 旧 RON 和变更前冻结 BIN 共 32 个双端检查点，96 组 ROI 的不同像素总数和最大通道差均为 0。192 次各端历史 RGBA 哈希及 64 次各端回调序列核对均一致。旧 Editor 的 Off／On 禁用态历史退出码分别为 101、101，原指纹产物未找到，本轮仍未复跑旧 Editor。 |
| SS-02 | 已执行样本通过 | Overlay 的 42 步覆盖 Button 五态、Toggle 十组合及状态优先级、捕获取消、键盘和手柄、组仲裁与勾选图显示，逐步引用和回调断言无失败。 |
| SS-03 | 已执行样本通过 | 引用与回退、缺资源后同作者场景重载、初态未用切片、图集重打包、Alpha Hit 和遮罩通过。补测 6 步均使用打包 BIN。恢复覆盖重载路径，前置解析探针另覆盖同一实例内的可用性变化，见 `docs/test-records/task_62cf03c6.md`。 |
| SS-04 | 通过 | Button 五态、Toggle 十组合和 200 px 栏宽通过。回放检查目标提示、槽位选清、回退预览、撤销／重做、模式和 RON／BIN 往返以及回调和事务约束。 |
| SS-05 | 发布门禁未通过 | 55 步、359 组双端 ROI 的不同像素总数和最大通道差均为 0。具有独立真值的 152 组 ROI 在两端共 304 次比较，差异也均为 0。Camera 和 World 各覆盖一次有效换图和一次回退。Overlay 还有 207 组逐步 ROI 缺少独立真值。 |

P1 发布验收缺口为 SS-05 的 Overlay 独立真值覆盖。无需重跑即可复现，执行上面的 `audit-release.py` 命令，实际退出 `1` 并列出全部 207 组。最小单步例为 `sprite-swap-matrix/report.json` 中 `cases.matrix.steps[0].roi.RadioOld`，该项有两端 RGBA SHA-256 和零差异结果，缺少 `truth` 字段。待补独立真值后再用同候选复验受影响的 Overlay 样本。

## 主干 `406a21d` 复验

本轮远端 `rewrite/v2` 取样为 `406a21d64afc9e0463349f92b4c859afe94a4c15`。相比 `3f0f1eb`，锁文件、输入、音频、场景序列化和 Player 源码均有改动，SpriteSwap 规格及两条验收入口无变更。共享目录当时缺少同提交候选，使用共享 `target/` 增量构建一次。构建工作树 `dacfd8bd86829494098ef8516b95a212a3b1865a` 与主干仅差三份验收记录，锁文件 blob 一致。Windows x64 MSVC Release 的构建退出 `0`，Cargo 报告耗时 11 分 18 秒。

候选目录为 `tmp/shared-release-candidates/406a21d/`，证据目录为 `tmp/docs-artifacts/task_6f6a3e21/406a21d/`，均相对于 `G:/work/github/MEgine/`。候选三端均核对 PE x64、内嵌构建 ID 及 SHA-256。

| 文件 | SHA-256 |
| --- | --- |
| `candidate.json` | `670099916b5e2948af6cb923b1e28a3b955bc6fab44f1b50365a75707b77b140` |
| `me-editor.exe` | `42cd8d0f719704e064e707a13acf746bc51cb79083455c00535da0179c7abc89` |
| `me-player.exe` | `654da666e63908af60357ea0ab9310eb6ff9bbf8a74cf1a5903f02267720d36f` |
| `me-cli.exe` | `0af200814c66d96ed59afe1fefa3474afccf9121d64ff3a6cd1e04e32ac27b03` |

```powershell
$bins = 'G:/work/github/MEgine/tmp/shared-release-candidates/406a21d'
$out = 'G:/work/github/MEgine/tmp/docs-artifacts/task_6f6a3e21/406a21d'
crew-build -- python -B "$out/freeze-release.py"
python -B scripts/verify-canvas-sprite-swap-baselines.py --editor "$bins/me-editor.exe" --player "$bins/me-player.exe" --output "$out/sprite-swap-baselines"
crew-build -- python -B "$out/run-cook-replays.py" $bins $out
python -B "$out/audit-release.py" $bins $out
```

- 冻结脚本执行 `cargo build --locked --offline --release --message-format=short --manifest-path Cargo.toml -p me-editor -p me-player -p me-cli`，原始记录为 `build-status.json` 和 `cargo-release.log`。Cook 包装脚本在同一个受管队列许可中顺序运行状态矩阵和补充 Cook，分别写入退出码。两条主要验收入口并行提交。
- SS-01 和 SS-04 退出 `0`。AMD Radeon RX 6800 XT／Vulkan 上 32 个双端检查点、96 组 ROI 的不同像素数和最大通道差均为 0。两个旧 Editor 禁用样本仍沿用上文历史退出记录。200 px 栏宽回放通过，覆盖 Button 五态和 Toggle 十组合。报告 `sprite-swap-baselines/report.json` SHA-256 `3e8fc63efa3250ad955fdd2d88b9cf16468ad00f44d00d4b62693c4980234d38`。走查帧位于 `sprite-swap-baselines/inspector/{inspector.png,inspector-narrow-fallback.png}`，尺寸均为 880×640。`ss-04.json` SHA-256 `03b72db655176763f59702b09819a4d5a371d3ae3bb07d3aa71c5162064896e9`。
- SS-02 状态矩阵的 Overlay 主场景 42 步通过。SS-03 的引用与回退、重载恢复、图集重打包 UV、Alpha Hit 和遮罩样本通过，进程内恢复仅有前置解析探针证据。主矩阵退出 `0`，报告 `sprite-swap-matrix/report.json` SHA-256 `604bc5b11ac0474b98fedf8d3827fbd4f04dcdfc2682a47afacb87ae2013e5cb`，各场景目录的双端 `step-NN.{json,png}` 及 `*-command.json` 保留逐步引用、帧和退出码。
- 补充 Cook 退出 `0`，重复回放回退 5 步及缺资源 1 步，覆盖主矩阵的全部 6 个未 Cook 样本。16 组双端 ROI 和 16 次各端固定真值比较的不同像素数及最大通道差均为 0。报告 `cooked-fallback/report.json` SHA-256 `c3c67a7c3e4cb17053965c91606af4a23e109f9e587d750b30e3451df971d534`。
- SS-05 发布门禁未通过。55 步共 359 组双端 ROI，已有的 304 次各端独立真值比较均通过，两类比较的不同像素数和最大通道差均为 0。Camera 与 World 的有效换图和回退通过。Overlay 仍有 207 组 ROI 缺少独立真值。执行本节 `audit-release.py` 复现，退出 `1`，逐项清单见 `release-audit.json` 的 `fixed_truth_missing`，未覆盖的 Cook 样本数为 0。审计报告 SHA-256 `747a8eecd4f7dd1f67873e0c80891fa864a09420b41dc38e0fbbe635b1e87f13`。

## 主干 `e480287` 复验

远端 `rewrite/v2` 本轮取样为 `e480287fffc8b15790e1c71d9c3894f3b3d07bd4`。相较 `406a21d`，场景迁移、音频及编辑器源码有变更，锁文件与 SpriteSwap 验收输入一致。共享目录未找到匹配候选，因此复用共享 `target/` 增量构建一次。工作树 `2dda9137e3455f23cae881f4704aa59da4f09afc` 与主干仅差三份验收记录。候选为原生 `x86_64-pc-windows-msvc` Release，三个可执行文件均核对 PE x64、内嵌构建 ID 和 SHA-256。

以下目录均相对于 `G:/work/github/MEgine/`。候选位于 `tmp/shared-release-candidates/e480287/`，本轮原始证据位于 `tmp/docs-artifacts/task_6f6a3e21/e480287/`。

| 文件 | SHA-256 |
| --- | --- |
| `candidate.json` | `672bb5bed2c15c7fb16a961e2d6ab469b73bff9f1ec1c8d458cf571c497d6afa` |
| `me-editor.exe` | `39ad9265e908aa40caf6fbc8037089701419036c75fcdbc7255891326c8e88d6` |
| `me-player.exe` | `29ed7dc431b88296733b999861682c91edd936c3393c9ad42fde3c46a4d786ab` |
| `me-cli.exe` | `c66a81974d942245b5ad60951609200b6ef890415991a56b18d2b16e0847fbbb` |

在任务工作树执行 `crew-build -- python -B G:/work/github/MEgine/tmp/docs-artifacts/task_6f6a3e21/e480287/run-candidate-verification.py`。包装脚本先调用 `freeze-release.py` 执行 `cargo build --locked --offline --release --message-format=short --manifest-path Cargo.toml -p me-editor -p me-player -p me-cli`。构建退出 `0`，Cargo 报告耗时 11 分 24 秒。候选冻结后并行发起 `scripts/verify-canvas-sprite-swap-baselines.py` 和 `run-cook-replays.py`，后者顺序调用 `scripts/verify-canvas-sprite-swap.py` 及 `probe-cooked-fallback.py`，每项退出码单独保存。

| 用例 | 结果与证据 |
| --- | --- |
| SS-01 | 脚本退出 `0`，AMD Radeon RX 6800 XT／Vulkan 实测 32 个检查点、96 组 ROI 零差异。两端合计 192 次历史 RGBA 哈希及 64 次回调核对均通过。旧 Editor 禁用态未复跑，沿用历史退出码 `101`、`101`。 |
| SS-02／03 | Overlay 主场景 42 步通过。缺失资源以同一作者场景重载验证恢复。补充 Cook 的回退 5 步和资源缺失 1 步全部通过，16 组双端 ROI 与 16 次各端固定真值比较均零差异。 |
| SS-04 | 200 px 栏宽下 Button 五态、Toggle 十组合、撤销／重做及 RON／BIN 往返均通过。`sprite-swap-baselines/inspector/{inspector.png,inspector-narrow-fallback.png}` 两张原始帧的 SHA-256 逐张与上一候选对应帧匹配。 |
| SS-05 | 状态矩阵、补充 Cook 均退出 `0`。55 步、359 组 ROI 双端零差异，已有的 304 次各端独立真值比较均零差异。Camera 和 World 均通过有效换图及回退。207 组 Overlay ROI 仍缺少独立真值，审计及整条包装命令退出 `1`，发布门禁未通过。 |

基线报告 `sprite-swap-baselines/report.json` SHA-256 `a02dcef31f4d71596cf6c43ecf0f9994b8877ed4d983e31c21e071c19a2182b4`。矩阵报告 `sprite-swap-matrix/report.json` SHA-256 `15b87287ba95447c029b7f2b3c9435f1d071b5f619a31fdcc86fd03b6afd62c5`。补充 Cook 报告 `cooked-fallback/report.json` SHA-256 `4e90ee44caf0dd49c6c73f314b89c08c80fce95983b9e8418e705a2013183305`。矩阵和补充 Cook 各场景目录的双端 `step-NN.{json,png}` 及 `*-command.json` 保留逐步引用、离屏帧与退出码。

仅复现门禁缺口时，直接运行 `python -B G:/work/github/MEgine/tmp/docs-artifacts/task_6f6a3e21/e480287/audit-release.py G:/work/github/MEgine/tmp/shared-release-candidates/e480287 G:/work/github/MEgine/tmp/docs-artifacts/task_6f6a3e21/e480287`。报告 `release-audit.json` SHA-256 `84246ad9f65763a9c046acc382566aa1f19ced67d7514ab8e69e4f8b3e31997c`，逐项缺口见 `fixed_truth_missing`。最小例为矩阵 `cases.matrix.steps[0].roi.RadioOld` 缺少 `truth`。补充 Cook 后所有应打包步骤均有报告。
