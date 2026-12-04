# subtask_d0898e2c · 原创双部件夹具与侧车

实现依据为 `adb00b9` 的 [共享骨架与部件换装 §4](../designs/sprite-skinning-2d-part-swap.md#4-双部件夹具与逐帧真值)。资产位于 `assets/sprite-skinning-2d-swap/`，每项均有配对 `.meta`。

| 相对资产路径 | 验收驱动 subtask_ac0a5567 的输入 |
| --- | --- |
| `assets/sprite-skinning-2d-swap/scenes/Swap.mscene.ron` | MSCENE50 对应 RON，黑底正交相机实体 1，抓帧尺寸 320 × 180。组根实体 2，Badge 实体 3，Sleeve 实体 4。 |
| `assets/sprite-skinning-2d-swap/Rigs/Swap.spriteskeleton.ron` | Root 关节 1，Forearm 关节 2，绑定轴心 (1,0)。 |
| `assets/sprite-skinning-2d-swap/Animations/SwapBend.anim2d.ron` | 场景播放器槽位 1 只绑定实体 2。60 ticks/s，F0～F30 的 Forearm 角度为 3n°。 |
| `assets/sprite-skinning-2d-swap/Rigs/Swap.spriteparts.ron` | 作者选择为 Badge 10/101 和 Sleeve 20/201。F15 入队 (2,20,202)，F16 入队 (2,20,101)，F16 预期拒绝且有效袖件保持 202。 |
| `assets/sprite-skinning-2d-swap/Sprites/Green.png` | 8 × 4，RGBA (0,255,0,255)，切片 1，Pivot (0.5,0.5)，绑定原点 (0,0)，四顶点全 Root。 |
| `assets/sprite-skinning-2d-swap/Sprites/Cyan.png` | 8 × 4，RGBA (0,255,255,255)，切片 1，Pivot (0,0.5)，绑定原点 (1,0)，四顶点全 Forearm。 |
| `assets/sprite-skinning-2d-swap/Sprites/Amber.png` | 8 × 8，RGBA (255,191,0,255)，切片 1，Pivot (0,0.5)，绑定原点 (1,0)，四顶点全 Forearm。 |

三个切片位于不同 Sprite GUID 下，均为 PPU 8、Nearest。组根和成员局部变换为单位矩阵，成员使用白 Tint、Unlit 和 Simple。袖件远端中心的世界坐标为 `(1 + cos(3n°), sin(3n°))`，Badge 保持静止。

| 快速校验与复跑命令 | 实际结果 |
| --- | --- |
| `python scripts/check-sprite-skinning-2d-swap-fixture.py` | 退出码 0。验证 7 对资产、3 组网格、6 帧解析探针，覆盖 PNG 像素、GUID 引用、Pivot、权重、绑定坐标和唯一动画组根。夹具 SHA-256 为 `6dae3590904e5a3d89573256eab1ece4b1260ed801410d1fde4dadb71897c894`。 |
| `git diff --cached --name-status -- assets/sprite-skinning-2d-swap` | 退出码 0。暂存区有 14 个新增文件，7 个资产均有侧车。 |
| `npm run check:asset-meta` | 退出码 0。通用门禁统计 77 个受支持资产，缺失、未暂存和错误均为 0。新夹具完整性由专用静态校验和上述暂存区核对覆盖。 |
| `git diff --cached --check` | 退出码 0。 |

本次静态校验直接输出结果和指纹，没有生成抓帧或运行日志文件。待集成批次用冻结候选执行引擎 RON 加载、Cook、Editor Game／Player 无头回放、F0～F30 日志和逐像素比较。并行 schema 发生变更时，在冻结候选前重新核对场景和侧车字段。
