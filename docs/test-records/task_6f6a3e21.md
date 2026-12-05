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


## 主干 `c85ba26` 复验

远端 `rewrite/v2` 两次取样均为 `c85ba264d8d3ca360a6eb38182b25df5a13e24cd`，树为 `3c73cbd44a7a4fa39e79888dec5fd797477c4e01`。较上一候选，Editor／Player 的 Canvas 输入与 CLI 打包源码有改动。SpriteSwap 规格、验收脚本及 Cargo.lock blob `948a66a1ad00fbe03841a3bd0fdc911f80ff9454` 一致。工作树构建输入 `8f3d4564fabff497a0ba0fb877e0909e1263ff70` 与取样主干仅差三份 QA 记录。未找到匹配的冻结候选，使用受管队列和共享 `target/` 做一次增量构建，原生 `x86_64-pc-windows-msvc` Release。构建退出 `0`，Cargo 报告耗时 11 分 22 秒。

下列候选和证据目录相对于 `G:/work/github/MEgine/`。候选位于 `tmp/shared-release-candidates/c85ba26/`，本轮原始证据位于 `tmp/docs-artifacts/task_6f6a3e21/c85ba26/`。已核对 PE x64、内嵌候选提交和文件指纹。

| 候选文件 | SHA-256 |
| --- | --- |
| `candidate.json` | `3bb1eb72e38516572687ae727e58102f4eb3ed3292028d196df8038f1ed7761e` |
| `me-editor.exe` | `0157b47038726563fc96fb051afcd9343c172110a2c47a1480063b594fbd6a49` |
| `me-player.exe` | `96bd744cacaacfc99f028c458ff5d4e4d627a56b055004381bdb8d26964d0775` |
| `me-cli.exe` | `809f08ade98a5c8fbd7ce48b83950fc3735956121de9b9dd1d19fdbfb4cf8374` |

从任务工作树执行 `crew-build -- python -B G:/work/github/MEgine/tmp/docs-artifacts/task_6f6a3e21/c85ba26/run-candidate-verification.py`。冻结脚本调用 `cargo build --locked --offline --release --message-format=short --manifest-path Cargo.toml -p me-editor -p me-player -p me-cli`，随后并行运行 `scripts/verify-canvas-sprite-swap-baselines.py` 以及包含 `scripts/verify-canvas-sprite-swap.py` 和补充 Cook 的回放脚本。冻结、基线／Inspector、主矩阵、补充 Cook 依次记为 `0`、`0`、`1`、`0`。整条包装命令退出 `1`。所有使用的 Editor、Player、场景打包子命令均退出 `0`，矩阵脚本因断言失败退出 `1`。

| 用例 | 本轮实测 |
| --- | --- |
| SS-01 | 通过。AMD Radeon RX 6800 XT／Vulkan 下，旧 RON 和冻结 BIN 共 32 个双端检查点，96 组 ROI 的差异像素数和最大通道差均为 0。192 次各端历史 RGBA 哈希和 64 次回调对账均通过。变更前 Editor 的禁用 Off／On 未复跑，保留两次历史退出码 `101`。 |
| SS-02 | 失败。42 步 Overlay 主场景仅 `keyboard` 步出现偏差，涉及控制提取、Player 状态和切片、双端像素、Player 真值四条断言。Toggle 的 On 布尔值和回调序列一致。下一步 `keyboard-up` 两端均为 Focused／切片 13。 |
| SS-03 | 已执行的回退、缺资源、重载恢复、重打包、Alpha Hit 和遮罩断言通过。补充 Cook 回放回退 5 步及缺资源 1 步，16 组双端 ROI 和 16 次各端独立真值比较均为零差异。应打包的步骤均有执行记录。进程内资源恢复沿用上游解析探针，正式候选实测覆盖场景重载。 |
| SS-04 | 通过。Inspector 200 px，Button 五态与 Toggle 十组合及 RON／BIN、撤销／重做检查通过。两张 880×640 离屏帧与上一候选对应帧 SHA-256 一致。路径为 `sprite-swap-baselines/inspector/inspector.png` 和 `sprite-swap-baselines/inspector/inspector-narrow-fallback.png`。 |
| SS-05 | 发布门禁未通过。55 步、359 组双端 ROI 中 1 组有差异。304 次各端独立真值比较中 1 次有差异，均指向同一键盘按下样本。Camera 和 World 的有效换图及回退均通过。Overlay 另有 207 组 ROI 缺少独立真值。 |

**P1 回归**。Overlay `keyboard` 步输入 `KeyDown(Space)`。Editor 和固定真值均为 Pressed／切片 14，RGBA `[255,128,128,255]`。打包 Player 为 Focused／切片 13，RGBA `[128,128,255,255]`。矩形 `[98,30,104,38)` 中 48 个像素有差异，最大通道差 127。正式逐步证据在 `sprite-swap-matrix/report.json` 的 `cases.matrix.steps[22]` 及 `sprite-swap-matrix/matrix/{editor,player}/step-22.{json,png}`。复用正式回放的项目与打包目录，在后台运行 `python -B G:/work/github/MEgine/tmp/docs-artifacts/task_6f6a3e21/c85ba26/repro-keyboard.py` 即可复现。事件为对 Toggle 连续点按两次，再按下 Space。两端进程退出 `0`，五事件复现脚本因 Player 状态偏差退出 `1`，命令和实测值见 `keyboard-short/report.json`。

**P1 验收覆盖缺口**。单独执行 `python -B G:/work/github/MEgine/tmp/docs-artifacts/task_6f6a3e21/c85ba26/audit-release.py G:/work/github/MEgine/tmp/shared-release-candidates/c85ba26 G:/work/github/MEgine/tmp/docs-artifacts/task_6f6a3e21/c85ba26`，退出 `1`。覆盖缺口的最小例为矩阵报告 `cases.matrix.steps[0].roi.RadioOld` 缺少 `truth` 字段。完整清单位于 `release-audit.json` 的 `fixed_truth_missing`。

| 本轮证据文件 | SHA-256 |
| --- | --- |
| `sprite-swap-baselines/report.json` | `1c00e69aa46f922349317725730f77e10f56c7e176932e88c30d55b57782c3e2` |
| `sprite-swap-matrix/report.json` | `1d15347e9693cd67f61d576285dbf0ed04b1275ac2f20d0e069758bfbda6730d` |
| `cooked-fallback/report.json` | `9ff5c09169b7a06263364cab69f7e60bf196dd7d7f27da7383269e009fbb949d` |
| `sprite-swap-baselines/inspector/ss-04.json` | `03b72db655176763f59702b09819a4d5a371d3ae3bb07d3aa71c5162064896e9` |
| `release-audit.json` | `726bc72d15004333af484689ce885c0c8e7de2596766cf07240206b1b0716e60` |
| `keyboard-short/report.json` | `32afdb75fddaa4486ffcba45c12d82d2aff2900e8dc1db7439caaf7ed78583e5` |

## `4203219` 共享 Release 返工复验（2026-12-05）

- 候选构建输入 `42032195c1c0cb18da4ccb958fedec257546a3a6`，含 `26904f0` 的 Space 修复；冻结至 `G:/work/github/MEgine/tmp/shared-release-candidates/4203219/`。原生 `x86_64-pc-windows-msvc` Release，AMD Radeon RX 6800 XT / Vulkan。执行 `crew-build -- python -B G:/work/github/MEgine/tmp/docs-artifacts/task_6f6a3e21/4203219/freeze-release.py`，构建 `cargo build --locked --offline --release --message-format=short --manifest-path Cargo.toml -p me-editor -p me-player -p me-cli` 退出 0；未找到源码及锁文件匹配的现有候选。构建日志及状态位于下述证据目录。
- SHA-256：`candidate.json` `4054e76d084946fb126a999bd9f106a3ae8d0d54b36202fc9758812ed1ff4902`；Editor `a6d96cef221ee5ff6cf60ffd6347c668a961c1195d727e72fff9141dd60447ed`；Player `95326c9a535436a61e8ffac503737def60ae21aef476c33e86669fd18a43521e`；CLI `40a996e6d68a79e19a530405b34a3731bd2df3228ecde42066d14e379b34c9b1`。
- 证据根目录 `G:/work/github/MEgine/tmp/docs-artifacts/task_6f6a3e21/4203219/`。执行 `crew-build -- python -B G:/work/github/MEgine/tmp/docs-artifacts/task_6f6a3e21/4203219/run-candidate-verification.py`：候选重用校验、基线和 Inspector、矩阵、补充 Cook 依次退出 0；旧汇总审计退出 1（207 组 Overlay 未内嵌 truth），包装命令退出 1。此覆盖缺口以独立审计补验，不隐去旧审计退出码。
- SS-01：32 个双端检查点、96 组 ROI、192 次历史 RGBA 哈希及 64 次回调核对通过，差异像素和最大通道差均 0。变更前 Editor 禁用 Off/On 未复跑，历史两次退出 101，保持原有记录。
- SS-02/03：Overlay 42 步、fallback 5 步、recovery 2 步、Camera 2 步、World 2 步、repack 2 步均零失败。补充 Cook fallback 5 步及缺资源 1 步，16 组双端 ROI 和 16 次固定真值比较零差异。
- SS-04：200 px Inspector、Button 五态、Toggle 十组合、事务与 RON/BIN 往返通过；帧 `sprite-swap-baselines/inspector/inspector.png`、`inspector-narrow-fallback.png`；`ss-04.json` SHA-256 `03b72db655176763f59702b09819a4d5a371d3ae3bb07d3aa71c5162064896e9`。
- SS-05：55 步、359 组双端 ROI、304 次内嵌固定真值比较差异像素及最大通道差均 0，包含此前失败的 `matrix/keyboard/Toggle/player` Space 按下样本。逐步引用、命令、退出码和离屏帧见 `sprite-swap-matrix/`。执行 `python -B scripts/audit-canvas-sprite-swap-overlay.py G:/work/github/MEgine/tmp/docs-artifacts/task_6f6a3e21/4203219/sprite-swap-matrix G:/work/github/MEgine/tmp/docs-artifacts/task_6f6a3e21/4203219/release-audit.json --output G:/work/github/MEgine/tmp/docs-artifacts/task_6f6a3e21/4203219/overlay-audit.json`，退出 0：207/207 组有独立真值，688 次双端比较零失败。`python -B scripts/audit-canvas-sprite-swap-fallback.py G:/work/github/MEgine/tmp/docs-artifacts/task_6f6a3e21/4203219/sprite-swap-matrix` 退出 0，8 组、16 次比较零失败。
- 报告 SHA-256：基线 `443dadb8c65bcf4c926839841c53ba272493099962f0cd2cb27c72ce8837e356`；矩阵 `8a33f87e78a6a7020a55ace7000c5d4ded32164cb45ff536f2856fef59a40f0c`；补充 Cook `4d8545724fb3ee3027a1c2935e2593d3c40b03809515c29159db8fd4a3f98226`；旧汇总 `8ac996d7cf1170b5b9b8480c1dc2d4a3f1bf5d7d8adb3f72dc8810ef26869ad4`；Overlay 独立审计 `b02e96ea2a4c069f9fd4de5053f99660e1f48627f55ed3458b6729514f6a3d6b`。
- 验收期间 `rewrite/v2` 前进到 `778d8a9ce37294e724e88f45253e2f4a3b8650e4`；其与本候选在虚拟相机 Editor 两个文件、Input Actions Editor 一个文件及 Player 音频测试文件有差异，故结果仅对本冻结候选有效。视觉走查请复用该候选和上述 200 px 帧。
