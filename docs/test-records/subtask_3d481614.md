# subtask_3d481614 Sprite IK 双端离屏验收

候选 ba47efd9950393fcdb83a636749be2db49aec15b，Release x86_64-pc-windows-msvc 默认特性，复用 `G:/work/github/MEgine/tmp/shared-release-candidates/ba47efd/`。Editor SHA-256 `22b9a074e53d7c8227ea8eeca2a777453d4e8731baa28db7159d1ad825b5e61e`；Player `712983f11b55aad31968ccece1b1a92d0e603c4351c37786ee5f89fc9990a331`；CLI `22e5160138defd334f6641fa8f6b7d84a582c68d17dd72b619461e1fff6e36e5`。

执行：从仓库根目录运行候选 `me-editor.exe --nographics --verify-sprite-ik-2d G:/work/github/MEgine/tmp/docs-artifacts/task_71518dec/runtime/editor`，退出 0；复制 `assets/sprite-ik-2d` 到独立 `runtime/player/project/assets/`，运行候选 `me-cli.exe cook <project>`，退出 0；`python G:/work/github/MEgine/tmp/docs-artifacts/task_71518dec/runtime/compare.py` 逐点运行候选 Player（脚本内含完整参数），退出 0，16 次 Player 均退出 0。

各行两端结果相同；依次为角度、骨点、顶点与 RGB 最大绝对误差；像素列为解码 RGBA8 差异数 / 有效像素对数。角度阈值 1e-4 度，骨点及顶点阈值 1e-4，RGB 阈值 1。

| 检查点 | 角度 | 骨点 | 顶点 | RGB | 像素差 / 对 |
|---|---:|---:|---:|---:|---:|
| K1_ReachCcw-f0 | 0 | 1.19e-07 | 1.79e-07 | 0 | 0 / 57600 |
| K1_ReachCw-f0 | 0 | 1.19e-07 | 2.38e-07 | 0 | 0 / 57600 |
| K1_ThreeJointFree-f0 | 0 | 1.19e-07 | 4.77e-07 | 0 | 0 / 57600 |
| K1_ThreeJointConstrained-f0 | 0 | 1.19e-07 | 2.38e-07 | 0 | 0 / 57600 |
| K2_OverReach-f0 | 2.5e-06 | 2.38e-07 | 2.98e-07 | 0 | 0 / 57600 |
| K2_OverReach-f15 | 0 | 0 | 0 | 0 | 0 / 57600 |
| K2_OverReach-f30 | 6.82e-06 | 8.34e-08 | 9.83e-08 | 0 | 0 / 57600 |
| K2_InnerFold-f0 | 0 | 5.25e-08 | 1.43e-07 | 0 | 0 / 57600 |
| K3_Weight00-f0 | 0 | 0 | 0 | 0 | 0 / 57600 |
| K3_Weight05-f0 | 0 | 7.15e-08 | 1.43e-07 | 0 | 0 / 57600 |
| K3_Weight05-f15 | 0 | 3.57e-08 | 1.06e-07 | 0 | 0 / 57600 |
| K3_Weight10-f0 | 0 | 1.19e-07 | 1.79e-07 | 0 | 0 / 57600 |
| K4_MirrorFlipX-f0 | 0 | 1.19e-07 | 1.79e-07 | 0 | 0 / 57600 |
| K4_MirrorNegScaleX-f0 | 0 | 1.19e-07 | 1.79e-07 | 0 | 0 / 57600 |
| K5_TargetLifecycle-f15 | 7.63e-06 | 2.38e-07 | 2.38e-07 | 0 | 0 / 57600 |
| K5_TargetMissing-f30 | 0 | 1.19e-07 | 1.79e-07 | 0 | 0 / 57600 |

16/16 双端帧有效，无缺帧，无首差；合计 921600 像素对完全一致。K2 F0/F15/F30 均符合独立真值；K5 缺目标 F30 两端均报告一条 TargetMissing 且恢复动画姿态。Editor 生命周期删除及 Undo 重连由探针断言通过；作者回放 11 通过、0 失败。

逐端详细数值、探针数量、诊断、Player 命令、日志及帧见 `G:/work/github/MEgine/tmp/docs-artifacts/task_71518dec/runtime/`；证据清单 `SHA256SUMS.txt` 的 SHA-256：`5fa58b39c17de9939ac3d0a8b30d71ae2176dbbe81085ed3fa21349e9bac5253`；`comparison.json` SHA-256：`7a5647b89773f65f2289f68138508b4e2c59dfa5d20248aa2717ee55c3e4b8aa`。无失败复现项；本任务未修改产品代码。
