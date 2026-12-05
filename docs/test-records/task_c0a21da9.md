# task_c0a21da9｜相机栈 CS-01 共享候选验收汇总

**结论**　用原共享清单和同批 16 项宿主证据复核 CS-01，16/16 通过，汇总退出 `0`。历史帧、同宿主回放帧及双端对照帧的整图最大 RGBA 通道差均为 `0`。本次执行 Python 汇总和拒绝路径检查，复用原双端运行证据。

## 范围与候选

- 变更 `scripts/verify-camera-stack-cs01.py` 与本记录。按 `docs/designs/camera-stack-2d.md` §5～6、`docs/designs/camera-virtual-2d.md` §5 核验，既有全批驱动提供读取、指纹与像素差计算。
- `origin/rewrite/v2` 和本地生产工作区核对时均为 `921d2586c9dfa3b23a6da36849038781ac4ae480`，其共享 Release 清单、源码树、Cargo.lock、构建退出码和双端指纹验证通过。该版本的 Editor 源码及双端二进制与 `c85ba26` 有差异，本任务的 CS-01 结论仅对应指定的 `c85ba26`。本次复核使用冻结产物，无编译命令。
- 实测候选提交 `c85ba264d8d3ca360a6eb38182b25df5a13e24cd`，Git tree `3c73cbd44a7a4fa39e79888dec5fd797477c4e01`，Cargo.lock SHA-256 `6438a987dfca13b7aabe0214a3cb8574034ee5917209185e3fb4371d118d4f98`。目标为原生 `x86_64-pc-windows-msvc` Release，清单中受管构建退出码为 `0`。
- 原清单缺少构建后源码快照，汇总回执记录 `post_build_snapshot: missing`，构建期间源码是否变更无可核对的快照。旧宿主回执链接的兼容清单仅用于核对当次证据关联的提交和双端 SHA-256；候选验收读取原共享清单。

以下路径相对于 `G:/work/github/MEgine/tmp/`。

| 候选或证据 | 路径 | SHA-256 |
| --- | --- | --- |
| 原共享清单 | `shared-release-candidates/c85ba26/candidate.json` | `3bb1eb72e38516572687ae727e58102f4eb3ed3292028d196df8038f1ed7761e` |
| Editor | `shared-release-candidates/c85ba26/me-editor.exe` | `0157b47038726563fc96fb051afcd9343c172110a2c47a1480063b594fbd6a49` |
| Player | `shared-release-candidates/c85ba26/me-player.exe` | `96bd744cacaacfc99f028c458ff5d4e4d627a56b055004381bdb8d26964d0775` |
| 历史 CS-01 基线 | `docs-artifacts/testing-batches/camera-stack-2d/task_4667393c/release-016b3e1/cs01-04-09/run-525d14d2/acceptance.json` | `0cd4756cb977a2856a623222bb59ac77e83957957634361d5df053e3f8e6fe5e` |
| 原失败回执及同目录宿主抓帧 | `docs-artifacts/task_ec440f35/cs-regression-09ceadbe/receipt.json` | `a658ec1578f6b466afc5959ef245019255347674d6129669bad5d6b08bc2ae63` |
| 修正后的汇总回执 | `docs-artifacts/task_c0a21da9/aggregate/receipt.json` | `9d6e6cf35573e4adfacd937b4ae09fc2875b3cca7ed8a89b0b6a72a14a03a864` |

## 复核结果

| CS-01 变体 | Editor 320×180／400×240 | Player 320×180／400×240 | 最大 RGBA 差 |
| --- | --- | --- | --- |
| A→B | 2/2 通过 | 2/2 通过 | 0 |
| B→A | 2/2 通过 | 2/2 通过 | 0 |
| B 层屏蔽 | 2/2 通过 | 2/2 通过 | 0 |
| 恢复 B 掩码 | 2/2 通过 | 2/2 通过 | 0 |

16 项原宿主退出码均为 `0`。汇总逐项从原日志解析快照，对照历史回执的 `members`、`layer_masks` 及命名像素表。场景、输入、日志、抓帧和 Frame Debugger 报告核对指纹。Vulkan／AMD Radeon RX 6800 XT 的双端证据均符合相机及 Canvas 顺序、颜色 Clear／Load／Load、深度行为和精灵提交计数。帧调试事件按步骤、提交索引、阶段和精灵四边形数比较，运行时实体编号随宿主实例分配。

原汇总退出 `1`，16 条失败原因为 `'snapshots'`，原文件指纹复核一致。修正回执保留原回执链接、退出码和通过计数。CS-03 6/6、CS-05 12/12、CS-06 12/12 直接引用原批判定。

## 复现命令和退出码

在仓库根目录执行。每次复跑指定新的输出子目录。

```powershell
$tmp = 'G:/work/github/MEgine/tmp'
python -B scripts/verify-camera-stack-cs01.py `
  --candidate "$tmp/shared-release-candidates/c85ba26/candidate.json" `
  --host-receipt "$tmp/docs-artifacts/task_ec440f35/cs-regression-09ceadbe/receipt.json" `
  --baseline "$tmp/docs-artifacts/testing-batches/camera-stack-2d/task_4667393c/release-016b3e1/cs01-04-09/run-525d14d2/acceptance.json" `
  --output "$tmp/docs-artifacts/task_c0a21da9/aggregate"
```

正式汇总退出 `0`。负向复现命令为 `python -B "$tmp/docs-artifacts/task_c0a21da9/negative/check-rejections.py"`，原次套件退出 `0`，内部六次驱动均按预期退出 `1`。脚本及逐项回执保留在 `negative/`，复跑时将脚本复制到同一证据根下的新子目录执行。

| 注入故障 | 实际拒绝原因 |
| --- | --- |
| Player 指纹错误 | 二进制 SHA-256 不符 |
| 构建退出码非零 | 候选构建失败 |
| 回放帧缺失 | 缺少 `absent-preview.png` |
| 缺少一项宿主回执 | CS-01 矩阵缺项 |
| B 掩码从 4 改为 8，日志与回执同步更新 | 与历史相机层掩码不同 |
| 同时改写原帧和回放帧的非采样点 `(0,0)`，更新两份指纹 | 整图与历史帧差 1 |

本单无待补测项。最新主干 `921d258` 只核对了候选身份，本单的 CS-01 通过范围为 `c85ba26` 原批抓帧。
