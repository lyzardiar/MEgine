# 2D 拖尾 Inspector 与冻结视图 UE

任务 `task_ef644125`。字段、事务与画面真值依据 [2D 拖尾渲染规格 §1、§3、§4.3](trail-renderer-2d.md)。以下线框标注实现与离屏验收的预期。

## Inspector 字段与控件

选中实体，在 `Add Component` 中搜索并添加 `Trail Renderer 2D`。组件沿用常规折叠顶栏与组件菜单，复选框控制启用，菜单提供移除。三组属性按下图顺序纵排，默认可见。窄栏时标签移到控件上方，单位和字段提示可换行，Tab 顺序沿用图中从上到下的顺序。

```text
▾ [✓] Trail Renderer 2D                    [⋮]
  Sampling
  Min Sample Distance  [0.1        ] 世界单位
  Lifetime             [0.5        ] 秒
  Teleport Distance    [5.0        ] 世界单位
                        设为 0 时关闭瞬移检测（自动断段）。
  Max Samples          [128        ]
  Appearance
  Head Width           [0.2        ] 世界单位
  Tail Width           [0          ] 世界单位
  Head Color           [■ 白 · A 1 ] ▾
  Tail Color           [▧ 白 · A 0 ] ▾
  Sorting
  Sorting Layer        [Default    ] ▾
  Order in Layer       [0          ]
```

| 位置与标签 | 作者字段 | 控件与有效输入 |
| --- | --- | --- |
| 顶栏复选框 | `enabled` | 布尔开关，默认开启。 |
| Sampling → Min Sample Distance | `min_sample_distance` | 可拖改的浮点输入，`0.0001..=1000000` 世界单位。 |
| Sampling → Lifetime | `lifetime_seconds` | 可拖改的浮点输入，`0.0001..=600` 秒。 |
| Sampling → Teleport Distance | `teleport_distance` | 可拖改的浮点输入，`0` 或 `min_sample_distance..=1000000` 世界单位。常驻提示“设为 0 时关闭瞬移检测（自动断段）”，输入为 `0` 时追加状态“自动断段已关闭”，保留数值可编辑。 |
| Sampling → Max Samples | `max_samples` | 整数输入，`2..=4096`。上限按实体计，含各断段中的孤点。 |
| Appearance → Head Width | `head_width` | 可拖改的浮点输入，`0..=1000000` 世界单位，表示轨迹新端的全宽。 |
| Appearance → Tail Width | `tail_width` | 同 Head Width 的范围，表示轨迹旧端的全宽。 |
| Appearance → Head Color | `head_color` | 项目常规选色器，色块显示透明度，默认线性 RGBA `(1,1,1,1)`。 |
| Appearance → Tail Color | `tail_color` | 同一选色器，默认线性 RGBA `(1,1,1,0)`。 |
| Sorting → Sorting Layer | `sorting_layer` | 复用世界 2D 层选择器及层名约定，默认 `Default`。 |
| Sorting → Order in Layer | `order_in_layer` | 有符号整数输入，完整 `i32` 范围。 |

浮点输入均须有限。颜色各分量须有限且在 `[0,1]`，由常规选色器处理显示，作者值保存为线性 RGBA。组内拖尾使用自身层和顺序作为叶键，组外叠放使用 Sorting Group 的前缀。字段与错误都留在 Inspector，Game 色靶保留纯渲染输出。

## 字段错误、确认与取消

```text
TR-08 · Sampling（已保存间距 0.1，瞬移距离 5.0）
Min Sample Distance  [0.1] 世界单位
Teleport Distance    [0.05] 世界单位     ← 无效草稿
                     ! 请输入 0 或不小于最小采样间距（0.1）的距离。
Esc 后               [5.0] 世界单位      ← 恢复已提交值
                     设为 0 时关闭瞬移检测（自动断段）。
```

| 操作 | 字段反馈与事务 |
| --- | --- |
| 输入 `0` 后按 Enter | 显示“自动断段已关闭”。一次确认提交一个事务，可撤销。 |
| 输入非法文本、非有限值、越界值或非整数 | 输入框使用项目错误样式，并在本行下方提示具体原因和范围。例如 Max Samples 显示“请输入 2–4096 的整数”。颜色错误标在对应颜色行。错误需要有文字可读。 |
| 把间距提高到非零瞬移距离以上 | 在正在编辑的 Min Sample Distance 下标出与 Teleport Distance 的冲突。修改 Teleport Distance 造成冲突时，提示随该字段显示。整次编辑原子拒绝，两字段仍使用上次确认的值。 |
| Enter 确认失败或无效草稿失焦 | Enter 失败保留草稿和焦点，便于修改。失焦恢复已提交值，字段下保留本次拒绝原因，直到下一次编辑。失败时沿用原字段、脏标及撤销栈。 |
| 连续拖改、释放、Undo／Redo | 拖改期间控件更新候选值，释放时校验并合并为一条事务。Undo 恢复手势前的值，Redo 恢复提交值。 |
| 输入、选色或拖改中按 Esc | 取消当前草稿或手势，清除本次错误，恢复开始编辑前的显示和字段；脏标和撤销栈深度保持原值。 |

Add、Remove 与每次有效确认各自形成一个事务。保存重开、移除后 Undo、删除实体后 Undo 均核对全部作者字段。Edit 下 Game 保持编辑态画面。Play／Pause 时 Inspector 编辑使用 Play 世界，采样、寿命、预算在下一固定步生效，外观和排序在下一次抽取生效。

## TR-06 排序交叠与 TR-07 冻结末步

下图沿用规格的 128×96 色靶，列为像素坐标 `i`，行固定 `j=47`。B 为蓝、M 为品红、Y 为黄、G 为绿。排序夹具检查旧段，右侧新段仍按 TR-03 末步保留。

```text
                                               i     16 17 18 19
TR-06  Sorting Group 开启 · 实时 Game                 M  Y  G  M
       Sorting Group 禁用 · 实时 Game                 M  Y  Y  M

TR-07  Game · Frozen · 拖尾 Draw 之前                  B  ·  ·  ·
       Game · Frozen · 包含拖尾的 Draw               M  ·  M  ·
       Game · Frozen · 事件末步                       M  Y  G  M
       Game · Frozen · 替换实时几何并重用源缓冲后     M  Y  G  M
```

点号代表规格在该步未指定的探针。

| 用例与操作 | 要看见的字段、画面与报告 |
| --- | --- |
| **TR-06** 选中拖尾并切换父 Sorting Group 的开关 | 组键 `Gameplay:0`，拖尾 Inspector 的 Sorting 为 `Foreground` / `50`，组内黄精灵为 `Foreground:60`，根蓝和根绿为 `Gameplay:-1`、`Gameplay:1`。确认 `enabled` 仍开启。开启组的实际来源顺序为蓝 → 拖尾 → 黄 → 绿，禁用组后为蓝 → 绿 → 拖尾 → 黄。两端逐探针对照上图。同实体同键精灵子案在排序报告中检查 `Sprite` 先于 `Trail`。 |
| **TR-07** 在 TR-06 的组开启态记录完整实时 Game 色靶，启用 Frame Debugger 捕获 | 目标选择 `Game`，预览为 `Color0`、默认曝光、RGBA，沿用自动暂停和目标视口生命周期。用报告中包含拖尾来源的实际 Draw `event_id` 定位，拖尾与后续精灵使用不同的真实 Draw。 |
| **TR-07** 依次选择拖尾 Draw 前一事件、包含拖尾的 Draw、最后事件 | 前一事件 `(16,47)=B`，拖尾尚未画出。拖尾 Draw 时 `(16,47)=M`、`(18,47)=M`。末步 `(18,47)=G`，冻结整靶像素与同次实时完整帧逐字节一致。 |
| **TR-07** 保持冻结末步，由无头夹具替换实时抽取几何及重用源缓冲，再解除冻结 | 冻结末步重放仍保有原像素。解除冻结后实时色靶反映新输入。Player 离屏复用同一捕获／回放路径，用同夹具和探针对账。 |

## TR-08 Pause、单步与 Stop

图例使用 TR-01 夹具。灰值表示同值 RGB，输出 Alpha 为 255。Pause 与 Step 的探针按 [拖尾规格 §4.2](trail-renderer-2d.md#42-五组轨迹的逐步样本与像素) 核对，目标图为 Game。

```text
操作        Edit → Play → s2 → Pause → 呈现 ×3 → Step(s3) → Stop → Play
队列                      [0,4] ─────── [0,4]     [0,4,8]   清空    空
Game                      s2 帧 ─────── s2 帧     s3 帧    Edit 帧  新会话
                                                          同帧恢复  首步种点
```

| 状态或操作 | Game 画面 | Inspector 与报告 |
| --- | --- | --- |
| **Play → s2 → Pause → 无仿真呈现 ×3** | 保持 s2 画面，`(18,47)` 灰 207，三次呈现像素一致。 | 同步比对样本、出生时间和会话时钟。若在 Pause 后 Resume，按已有历史继续，暂停时长不计入会话。 |
| **Pause → Step(s3)** | 仍暂停，Game 更新到 s3，`(18,47)` 灰 152、`(22,47)` 灰 233。 | 恰好执行一个固定步，报告队列为 `[0,4,8]`。 |
| **Stop** | Stop 当帧恢复 Play 前 Edit 色靶，拖尾消失。 | 比对全部作者字段、场景脏标和 Play 前 Undo 的可用性。校验 Undo 确实能操作 Play 前事务。 |
| **再次 Play** | 首个固定步前无拖尾，首步仅种一个点。 | 新会话样本为空，首个有效固定步从 `s0` 开始。 |
| **补跑 Play 期调宽、禁用、重新启用** | 宽度下一次抽取生效；禁用当帧隐藏；重新启用后首个有效固定步重新种点。 | 比对 Appearance 的宽度及顶栏开关，Stop 后恢复 Play 前值。补跑缩短 Lifetime、收紧 Max Samples，核对下一固定步到期和预算结果。 |

同案记录字段确认、连续拖改 Undo／Redo、Esc、Add／Remove 及删除实体后 Undo。RON 与二进制写读核对所有作者字段。旧档对照保留合入前基线 SHA 和场景名，核对缺省 `None`、原 Draw 顺序和旧场景逐像素画面。TR-08 作者检查写入 Editor 报告的 `checks`。

走查使用共享候选的 Editor／Player Release 和 `--verify-trail-renderer-2d <out>` 离屏入口，以候选及夹具指纹、实际命令、退出码和 `report.json` 为证据。报告与抓帧存于 `tmp/docs-artifacts/trail-renderer-2d/`。本页线框用于抓帧定位和验收对照。
