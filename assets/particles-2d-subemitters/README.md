# 2D CPU 粒子子发射验收夹具

依据 [子发射规格 §5](../../docs/designs/particles-2d-subemitters.md)，从 F0 空池开始，以 60 Hz 运行。父 seed 为 11，目标 seed 为 37。目标故意保留 F1 的普通 Burst 配置，期望触发专用模式压制普通出生。默认世界目标放在 `(10,10,0)`，子出生坐标直接对账至事件点。

| 门禁 | 场景与判定 |
| --- | --- |
| SE-01 | `Lethal` 的父 ord 0 在 F2 致死命中 `(0.5,0,0)`。出生子 ord 0、1。隔离副本 `fallback` 清除碰撞槽，改由寿命槽出生 ord 0。 |
| SE-02 | `SameTick` 的存盘顺序、稳定 ID 与层级先序分离。A 的 ID 20、B 的 ID 10，A 先于 B。隔离副本 `reordered` 只修改兄弟序，B 先消耗目标序号。 |
| SE-03 | `Capacity` 默认接受三笔。分别用固定步预算 2、目标容量 2、会话容量 5 重跑。会话容量组在 F2 先保留父 C，再给普通发射器 31 的两笔出生留位，剩余两个槽给子粒子。三个限制组均为 F2 请求／出生／丢弃 3／2／1，F3 无补发，F4 在 `(2,4,0)` 出生 ord 3。 |
| SE-04 | `Recovery` 的碰撞槽目标为 42，寿命槽为 50。用隔离副本验证初始断链和自引用重现。动态恢复组从健康副本启动，F1 后删除 42，F2 后恢复同一身份。F3 无补发，F4 仅由新父 ord 1 触发，目标 ord 从 0 开始。 |
| SE-05 | `LocalPose` 检查事件 Z、负 X 基与非均匀 Y 基。 `Boundaries` 包含自然到期、两次命中合一批、重叠投影与重叠致死、第二类目标的子粒子致死碰撞。查询预算为 0、Stop、停用分别从 `Lethal` 独立启动。 |
| SE-06 | `Lethal` 预览暂停于 F2，Play 到 F4 后 Stop，再步进和 Scrub。旧归档用 `truth.json` 的 `old_control`，沿用 `task_a98d2be4` 的冻结碰撞基线。 |

`truth.json` 的每个用例列出连续 F0 至终点的请求队列、出生及步末存活。整数、标签和列表顺序精确对账。世界坐标逐分量绝对差须 ≤ 1e-4。假如报告的 `drops` 或 `rejections` 含值为零的原因，比较前去掉零项。 `checkpoints` 中的父粒子、碰撞、告警与预览项从相应探针单独核对。

## 生成、隔离与回放

```powershell
python -B assets/particles-2d-subemitters/fixture.py --check
python -B assets/particles-2d-subemitters/fixture.py --stage tmp/docs-artifacts/particles-2d-subemitters/variants
```

`--stage` 需要全新目录，其中每个变体单独使用自己的 `scenes/`，并保留原侧车 GUID。动态删除、恢复、停止和停用在同一隔离运行会话的固定步之间执行。坏引用的结构化拒绝按步计数，会话告警另按同槽同原因去重。

从仓库根目录运行固定候选的单场景离屏入口。健康场景以当前目录为项目根，变体改用对应的隔离目录为项目根。按 `truth.json` 追加相应预算参数和终点帧。

```powershell
& $Editor --nographics --verify-particles-2d-subemitters tmp/docs-artifacts/se01-editor.json --project . --scene assets/particles-2d-subemitters/scenes/Lethal.mscene.ron --frames 3
& $Player --nographics --particle-2d-subemitters-report tmp/docs-artifacts/se01-player.json --project . --scene assets/particles-2d-subemitters/scenes/Lethal.mscene.ron --frames 3
```

连续固定步命令覆盖无交互的用例。恢复同一身份、Stop／停用以及 Edit 预览步骤由下游 `task_d35f1849` 在有对应会话控制的离屏入口对账。旧 BIN 使用子发射接入前的写入器，保留实际归档版本与包指纹。
