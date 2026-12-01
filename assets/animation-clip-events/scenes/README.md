# 动画片段事件场景绑定

场景使用 `MSCENE24` 对应的 RON schema。每份场景的 schema v2 侧车及所有引用 GUID 均取 UUIDv5 URL，名称输入为大小写原样的项目相对路径，例如 `assets/animation-clip-events/scenes/ForwardOnce.mscene.ron`。

| 场景 | 播放驱动 | 速率 | 控制值 |
| --- | --- | ---: | --- |
| `ForwardOnce` | `ForwardOnce.anim2d.ron` | 1 | 正向单次。Editor Edit 复用此场景，状态文字为 `Edit:Ready`。 |
| `LoopMultiCycle` | `ForwardLoop.anim2d.ron` | 1 | 多圈首尾顺序。 |
| `LargeStepSpeed4` | `ForwardLoop.anim2d.ron` | 4 | 3A 跨事件刻度。 |
| `LargeStepMultiWrap` | `MicroLoop.anim2d.ron` | 16 | 3B 单步跨圈。 |
| `OnceReplay` | `ForwardOnce.anim2d.ron` | 1 | `replay_step = 91`。 |
| `PauseResume` | `ForwardOnce.anim2d.ron` | 1 | `pause_on_combo = true`，`resume_step = 31`，另有独立零速播放器。 |
| `AnimatorSwitch` | `Combat.controller.ron` | 1 | 作者态 G2，`force_attack_step = -1`。G1 验收副本只保留条件转移，将该字段设为 `30`。 |
| `InvalidTargets` | `InvalidTargets.anim2d.ron` | 1 | 五类失效，Slot 6 继续驱动 Sprite。 |
| `FaultIsolation` | `FaultIsolation.anim2d.ron` | 1 | 同一宿主的故障槽先于健康槽。 |

每份场景共用 `Camera=490`、`HudCanvas=500`、`PlayerHost=501`、`HeroSprite=510`、`HudBanner=520`、`Guard_StatusText=598` 和 `Status_EventText=599`。常规动画槽为 `0=Self(501)`、`1=HeroSprite(510)`、`2=HudBanner(520)`。Slot 0 由运行时解析为自身，无需显式绑定。

| 分支 | 动画槽或稳定 ID |
| --- | --- |
| `PauseResume` | `ZeroSpeedActor=530`，速率 0。独立绑定 `1→ZeroSpeedSprite(531)`、`2→ZeroSpeedBanner(532)`。 |
| `InvalidTargets` | `1→Missing(9999)`，`2→InactivePanel(521)`（失活），`3` 缺省，`4→ScriptlessTarget(522)`，`5→HudBanner(520)`，`6→HeroSprite(510)`。Slot 0 的 `onUndefinedHandlerX` 留给缺方法诊断。 |
| `FaultIsolation` | `Guard_StatusText(598)` 的初始文本为 `Guard:CleanInit`，局部平移为 `(0,0,0)`。HudBanner 的 UiText 接收跟进回调，UiImage 继续接收透明度轨。 |

| 实体 | 脚本顺序（数组索引／稳定 `slot_id`） |
| --- | --- |
| `PlayerHost(501)`，常规 | 0／1 `PlayerEvents.js`，1／2 `EventControl.js`。前者持有 Bool 字段 `pause_on_combo`，后者持有 I32 字段 `replay_step`、`resume_step`、`force_attack_step`。本组场景用 `false` 和 `-1` 表示对应控制项未启用。 |
| `PlayerHost(501)`，`FaultIsolation` | 0／1 `FaultyEventSlot0.js`，1／2 `HealthyEventSlot1.js`。 |
| `HudBanner(520)`、`InactivePanel(521)`、`ZeroSpeedBanner(532)` | 0／1 `BannerEvents.js`。后两者只在各自场景中出现。 |
| `ZeroSpeedActor(530)` | 0／1 `PlayerEvents.js`，`pause_on_combo = false`。 |
| `ScriptlessTarget(522)` | 无脚本槽。 |

## 场景完整性检查

在基线 97a161a 上，me-scene 无头检查加载了 9 份 RON 和 9 份 schema v2 侧车，重建 68 条实体记录并验证稳定 ID、动画绑定、脚本槽和控制字段。UUIDv5 URL 检查覆盖 9 个场景 GUID 及 62 处引用。与 f0c4cc2 的动画和纹理、c3bd53c 的脚本在隔离目录汇合后，23 对资产与 80 处引用全部匹配。无头固定步按 §5.3 核对九条事件序列，共 72 次派发、5 条失效告警和 1 次槽回滚。固定 Release Editor／Player 和三端打包仍由后续验收覆盖。
