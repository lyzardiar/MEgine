# subtask_c956b27e：SpriteSwap SS-02／03／05 验收

- 候选：f8e7d265b9d1f8efc5a49b8a51cadc006f7c4f5d；candidate.json SHA-256 `e8588d3fb8207706616ab8317da137d18bc595091df510e04b9f6853c520d227`。Release x86_64-pc-windows-msvc。
- Editor `bc25d37e1cc9bdfb89263cc010c1ec475327141c9e5ac2c3148f6c96a39db427`；Player `ee2deb1746fc303ce1278bee9b6a616be8e96b5e236bd38de906adefc2ef7e66`；CLI `e09feedb4e33279a65c3d11d475604b4681a874f84cd9fd260445c75d75660dc`；均与清单一致，运行前后无变化。
- 工作树 HEAD `7cff93ace69dca83703ebafdd80b8d549c7f7fc5`；验收脚本与候选提交无差异。AMD Radeon RX 6800 XT，Vulkan，双端一致。
- 命令（退出 0）：`crew-build -- python -B scripts/verify-canvas-sprite-swap.py --editor G:/work/github/MEgine/tmp/shared-release-candidates/f8e7d26/me-editor.exe --player G:/work/github/MEgine/tmp/shared-release-candidates/f8e7d26/me-player.exe --cli G:/work/github/MEgine/tmp/shared-release-candidates/f8e7d26/me-cli.exe --output G:/work/github/MEgine/tmp/docs-artifacts/task_6f6a3e21/sprite-swap-matrix`
- 报告 `G:/work/github/MEgine/tmp/docs-artifacts/task_6f6a3e21/sprite-swap-matrix/report.json`，SHA-256 `d870b0a15ce721655982ccd8f5469a28998053ee1da6da80d0d47dd27ede5139`。逐步引用在报告 cases 的 steps/hosts/controls/resolved；逐帧在同目录 `<case>/editor/step-NN.{json,png}` 和 `<case>/player/step-NN.{json,png}`。
- 实测 55 步、359 组双端 ROI、304 次各端固定真值比较；双端及固定真值差异像素、最大通道差均为 0；各 case failures 均空。matrix 42、fallback 5、camera 2、world 2、repack 2、recovery 2。
- Cook：matrix、camera、world、repack、recovery-ready 使用 CLI 打包 BIN，命令和退出码见各 case 的 package-command.json；fallback 的 initial、invalid-slice、shared、press、no-cross-state，以及 recovery-missing 的 unavailable 未经过 Cook。恢复通过重载同一作者场景完成，不能证明同一运行进程内恢复。
- 已运行样本涵盖状态、坏引用与回退、图集重打包、Alpha Hit、遮罩、Camera 与 World。以下缺口使 §7.4 要求的 Overlay 全覆盖逐 ROI 固定真值及打包项目完整覆盖尚不能判定通过；脚本自身退出 0 不代表这些缺口通过。

## 缺少固定真值的逐步 ROI

- `matrix/initial`：RadioOld
- `matrix/button-hover`：Toggle, ToggleCheck, RadioOld, RadioNext, Mask
- `matrix/button-press`：Toggle, ToggleCheck, RadioOld, RadioNext, Mask
- `matrix/button-release`：Toggle, ToggleCheck, RadioOld, RadioNext, Mask
- `matrix/button-focus`：Toggle, ToggleCheck, RadioOld, RadioNext, Mask
- `matrix/off-hover`：Button, ToggleCheck, RadioOld, RadioNext, Mask
- `matrix/off-press`：Button, ToggleCheck, RadioOld, RadioNext, Mask
- `matrix/off-focus`：Button, ToggleCheck, RadioOld, RadioNext, Mask
- `matrix/turn-on-press`：Button, ToggleCheck, RadioOld, RadioNext, Mask
- `matrix/turn-on`：Button, ToggleCheck, RadioOld, RadioNext, Mask
- `matrix/on-focus-away`：Button, ToggleCheck, RadioOld, RadioNext, Mask
- `matrix/other-press`：ToggleCheck, RadioOld, RadioNext, Mask
- `matrix/other-release`：Button, ToggleCheck, RadioOld, RadioNext, Mask
- `matrix/on-pointer-hover`：Button, RadioOld, RadioNext, Mask
- `matrix/on-press`：Button, ToggleCheck, RadioOld, RadioNext, Mask
- `matrix/on-focus`：Button, ToggleCheck, RadioOld, RadioNext, Mask
- `matrix/on-disable-press`：Button, ToggleCheck, RadioOld, RadioNext, Mask
- `matrix/on-disabled`：ToggleCheck, RadioOld, RadioNext, Mask
- `matrix/enable-press`：ToggleCheck, RadioOld, RadioNext, Mask
- `matrix/enabled`：ToggleCheck, RadioOld, RadioNext, Mask
- `matrix/toggle-again`：Button, ToggleCheck, RadioOld, RadioNext, Mask
- `matrix/turn-off`：Button, ToggleCheck, RadioOld, RadioNext, Mask
- `matrix/keyboard`：Button, ToggleCheck, RadioOld, RadioNext, Mask
- `matrix/keyboard-up`：Button, ToggleCheck, RadioOld, RadioNext, Mask
- `matrix/pad`：Button, ToggleCheck, RadioOld, RadioNext, Mask
- `matrix/pad-up`：Button, ToggleCheck, RadioOld, RadioNext, Mask
- `matrix/off-disable-press`：Button, ToggleCheck, RadioOld, RadioNext, Mask
- `matrix/off-disabled`：Button, RadioOld, RadioNext, Mask
- `matrix/enable-again-press`：Button, ToggleCheck, RadioOld, RadioNext, Mask
- `matrix/enable-again`：Button, ToggleCheck, RadioOld, RadioNext, Mask
- `matrix/radio-press`：Button, Toggle, ToggleCheck, RadioNext, Mask
- `matrix/radio-arbitration`：Button, Toggle, ToggleCheck, Mask
- `matrix/mask-hole-hover`：Button, Toggle, ToggleCheck, RadioOld, RadioNext
- `matrix/mask-hole-press`：Button, Toggle, ToggleCheck, RadioOld, RadioNext
- `matrix/mask-hole-release`：Button, Toggle, ToggleCheck, RadioOld, RadioNext
- `matrix/mask-solid-hover`：Button, Toggle, ToggleCheck, RadioOld, RadioNext
- `matrix/mask-swap-to-hole`：Button, Toggle, ToggleCheck, RadioOld, RadioNext
- `matrix/mask-solid-hover-again`：Button, Toggle, ToggleCheck, RadioOld, RadioNext
- `matrix/mask-solid-press`：Button, Toggle, ToggleCheck, RadioOld, RadioNext
- `matrix/mask-solid-release`：Button, Toggle, ToggleCheck, RadioOld, RadioNext
- `matrix/cancel-press`：Toggle, ToggleCheck, RadioOld, RadioNext, Mask
- `matrix/cancel`：Toggle, ToggleCheck, RadioOld, RadioNext, Mask
- `fallback/invalid-slice`：Toggle, NoTarget
- `fallback/shared`：Button, NoTarget
- `fallback/press`：Button, NoTarget
- `fallback/no-cross-state`：Button, NoTarget

其余报告 ROI 均有固定真值。待补上述缺口的独立真值与对应 Cook 样本；复现即运行上方命令并检查 report.json 的 steps/roi（缺少 truth 字段）与各 case commands。未修改产品源码。
