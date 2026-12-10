# subtask_516821af：表面效应器生产包与固定步交叉复核

候选 `e3eab3896336ebeae10256a1c6da6425d966b8b0`，Release、Windows x86_64 MSVC；复用 `G:/work/github/MEgine/tmp/shared-release-candidates/e3eab38/candidate.json`，清单 SHA-256 `1c8af5692051e5bc09426b82fa8a2cfc6ac31c6b6b68c05220277d569af5cfad`。范围：规格 §4.1–4.3 的 SFE-01～07，复用父单生产 Cook 及双端回放，不重新构建。

| 项目 | 判定和实际结果 |
| --- | --- |
| SFE-01 | 通过：静止基线独立真值及逐步对账。 |
| SFE-02 | 通过：正负、交换槽位、多子步共 5 变体。 |
| SFE-03 | 通过：旋转、镜像、父镜像、非均匀缩放共 5 变体。 |
| SFE-04 | 通过：双端 x[135]-x[120]=0.2999997，vx[135]=1.2；第 121 步唯一 collision_exit，122～135 无事件。 |
| SFE-05 | 通过：层筛选含 31 位、整对屏蔽及 Sensor 共 6 变体。 |
| SFE-06 | 通过：5 变体；wake_reverse 的 x[120]-x[90]=0.59999944，x[180]-x[150]=-0.59999943，61～180 无新增事件。 |
| SFE-07 | 通过：允许侧、背面及下穿；背面 0～20 位移 Y=1.9999993、零事件；下穿 120～135 位移 X=0.2999997，vx=1.2，第 121 步唯一 Exit，后续零事件。 |
| 覆盖与生产入口 | 通过：双端各 26 个不重名变体、3076 个连续步快照，逐帧均含稳定 ID 1、2。生产项目入口和 build-manifest 均指向存在的 `assets/scenes/Main.mscene.bin`（11268 字节）；生产 Player SHA-256 `b4d59b7b23554c1b53c62b58fbb5132b58a8320b759728ac31fa38162cf34f78` 与候选清单一致。 |

命令及实际退出码（当前仓库根目录，PowerShell）：

- `python scripts/verify-surface-effector-2d.py --editor G:/work/github/MEgine/tmp/docs-artifacts/task_a7a77bce/editor.json --player G:/work/github/MEgine/tmp/docs-artifacts/task_a7a77bce/player.json`：退出 0，输出 `PASS: 26 cases per endpoint, independent truth and per-step comparison`。
- `python G:/work/github/MEgine/tmp/docs-artifacts/subtask_516821af/audit.py`：退出 0；独立检查覆盖、连续步、重点位移和事件、生产入口与 Player 指纹。脚本与输出为 `G:/work/github/MEgine/tmp/docs-artifacts/subtask_516821af/audit.py`、`audit.log`。

原始证据：`G:/work/github/MEgine/tmp/docs-artifacts/task_a7a77bce/` 的 `production/`、`editor.json`、`player.json`、`comparison.log`、`cook.log`、`editor.log`、`player.log`。未发现差异；本次为对既有回放与生产包的交叉复核，未重新执行 Cook 或运行双端。SFE-08～10 不在本子单范围。
