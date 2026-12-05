# task_b22e0c08 · 静态 3D 导航五工位夹具

## 交付范围

- `assets/static-navmesh-3d/NavObstacleCourse.mscene.ron[.meta]` 包含 20 个实体，场景版本为导航归档升版目标 57。保留固定场景 GUID、`Surface` 的固定导航 GUID 与路径，以及主相机、方向光、工位变换和默认烘焙参数。
- `assets/static-navmesh-3d/scripts/NavGoalDriver.js[.meta]` 保留固定脚本 GUID；#11 在 `onAwake` 提交默认目标 `(4, 0, 0)`，并转发 `allowPartial`。#12 是其非静态 Cube 子体。
- `assets/static-navmesh-3d/pixel-probes.json[.meta]` 记录 §4.3 P1～P6 的世界坐标、双分辨率采样中心、3×3 sRGB 均值规则、逐帧判据和 Game/Player 整图 MAE 阈值。场景地面保留规格指定的材质，红墙与绿代理使用无光照材质以保持颜色区分。

## 本次检查

| 命令或操作 | 实际结果 |
| --- | --- |
| `python -B tmp/docs-artifacts/task_b22e0c08/check-fixture.py` | 退出码 0。暂存场景与 §4.1 定值表的 20 个实体逐项匹配。核对 N2 北缝 0.70 m、南门 1.80 m、封门默认失活且边界对齐，N3 的 30°/60° 坡、高台顶 2.00 m、梁底 1.20 m，以及 N4 的 3.00 m 断口。固定引用与 3 对资产匹配。双分辨率 12 个世界坐标投影均位于 §4.3 指定的 3×3 邻域内，最大单轴偏差 0.654 px。 |
| Node ES module 加载 `NavGoalDriver.js`，用记录调用的 `setDestination` 执行两次 `onAwake` | 退出码 0。默认目标、部分路径开关覆盖都只提交一次，坐标与开关值保持一致。 |
| `npm run check:asset-meta` | 退出码 0。门禁覆盖 96 项，缺失、未暂存、错误均为 0。当前门禁识别脚本，场景和探针配对由上述暂存区静态检查覆盖。 |
| `git diff --cached --check`、`git diff --cached --name-status -- docs` | 退出码均为 0。文档暂存区只有本任务记录。 |

静态检查脚本位于本地 `tmp/docs-artifacts/task_b22e0c08/check-fixture.py`。

## 待共享候选验收

`task_60af40fb` 负责烘焙并成对提交 `assets/static-navmesh-3d/NavObstacleCourse_Surface.navmesh.bin[.meta]`。共享 Release 候选 `task_58e54ca2` 需包含导航场景归档升版、脚本桥接与上述导航资产对，再按规格 §4.4 运行 N1～N5 和双分辨率像素验收。当前证据覆盖场景数据与投影几何，导航运行值、实际 sRGB 色值、Scene 覆盖层隔离与 Game/Player MAE 尚未测量。
