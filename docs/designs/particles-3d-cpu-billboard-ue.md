# 3D CPU 粒子｜Inspector 与 Scene 播控图例

适用于原生 Editor 的单实体作者编辑和 Scene 独立预览。字段默认值、范围、Sprite 引用和归档遵循母规格 §1，时钟及预算遵循 §2，预览遵循 §4。下列图例定义 P3D-04 的布局及操作判据。尺寸以各面板自身的内容逻辑宽度为准。 [粒子母规格](particles-3d-cpu-billboard.md) · [现有 2D 粒子 UE](particles-2d-ue.md)

## 1. Inspector

### 图 I1｜宽栏，≥ 300

```text
Inspector · Emitter A
Particle Preview     [ 2D | 3D ✓ ▾ ]   ← 同实体有两种组件时显示一次
▾ Particle System 3D                 [⋯]
▾ Main
  Enabled [✓]     Play on Awake [✓]
  Loop    [✓]     Duration [1 s]
  Seed    [1]
  Direction       X [0]   Y [1]   Z [0]
  Speed           Min [1]        Max [1]
  Lifetime        Min [1]        Max [1]
  Start Size      Min [0.25]     Max [0.25]
▾ Emission
  Rate [10 /s]
  Bursts          Time [0 s]  Count [2]  [Remove]
                  [+ Burst]
▸ Over Lifetime   Color · Size over Lifetime
▾ Renderer
  Texture         [Sprite / Region         ▾]
  Blend           [Alpha ▾]
  Max Alive       [256]
```

通过 Add Component → **Particle System 3D** 添加，组件菜单沿用现有 Remove。组件栏和属性行沿用 2D 的 28／24 逻辑像素节奏。Main、Emission 初始展开，Renderer 与 Over Lifetime 可独立折叠。Over Lifetime 展开后显示现有渐变／曲线预览与编辑入口，端点位置固定为 0 和 1，内部键严格递增。Texture 使用现有 Sprite 资产选择器，支持清空、选择 Sprite／区域和定位引用。Time、Duration、Lifetime 用秒，Speed 用世界单位／秒，Start Size 用世界单位，Size over Lifetime 用倍率。

### 图 I2｜窄栏，200–259

```text
Particle Preview
[ 3D ▾                  ]
▾ Particle System 3D [⋯]
▾ Main
  [✓] Enabled
  [✓] Play on Awake
  [✓] Loop
  Duration        [1 s  ]
  Seed            [1    ]
  Direction X    [0    ]
            Y    [1    ]
            Z    [0    ]
  Lifetime Min   [1 s  ]
           Max   [1 s  ]
▾ Emission
  Rate            [10 /s]
  Burst 1              [−]
    Time          [0 s  ]
    Count         [2    ]
  [+ Burst]
▸ Over Lifetime
▾ Renderer · ! Texture
  Texture
  [Smoke/Missing ▾] [Locate]
  ! Sprite 区域失效
    Scene 使用白纹理
    生产 Cook 将报错
  Blend           [Alpha ▾]
  Max Alive       [256  ]
```

260–299 使用过渡布局，长标签先移至控件上方，Min／Max、XYZ 和 Burst 行按实际可用宽度折行。200–259 固定将范围、XYZ、Burst Time／Count 拆行，纹理引用与定位入口可各占一行。省略长资源名时保留诊断正文，悬停或聚焦可读全名。告警贴近字段，组折叠时标题保留图标和字段名。渐变／曲线弹层沿用现有弹层约束，按窗口可用宽度定位，键列表可滚动，Apply／Cancel 始终可达。Tab 到滚动区内字段时滚入视口。

| 编辑动作 | 提交、撤销与预览 |
| --- | --- |
| Add／Remove Component，开关、Blend、纹理选择或清空 | 每次有效改动一次作者事务。Undo／Redo 恢复组件或字段及原引用，清理 Scene 预览。 |
| 数值、范围、XYZ、Burst 行 | Enter 或离开编辑组时校验提交，组内切焦保留草稿。成对范围、方向三轴、单条 Burst 分别整体提交。连续拖动合并为一次撤销，Esc 取消未提交手势。缩短 Duration 导致 Burst 越界时定位到对应行。 |
| Burst 增删、渐变／曲线 | Add 默认 `0 s × 1`，32 行时禁用，等时间保持表顺序。渐变／曲线在弹层中编辑草稿，Apply 整条提交，Esc／Cancel 取消草稿。2 键时禁删，16 键时禁增，端点时间只读。切选实体、换场景或切换全局 Play 时关闭并丢弃未提交草稿。 |
| 拒绝、取消或值相同 | 非有限、越界、零方向、逆序、无效键等在具体字段显示原因。Enter 校验失败保留焦点，离开编辑组时恢复已提交值并保留可定位提示。作者数据、脏标和撤销历史无变化，预览保持。 |

### 图 I3｜同实体预览选择

```text
Inspector · Emitter A
Particle Preview  [ Particle System 2D ▾ ]
                    ✓ Particle System 2D
                      Particle System 3D
          ↓ 选 3D 后仅替换这一条
Scene 右下 · Particle Preview · Emitter A · 3D · Ready F0
```

单组件自动使用对应预览。双组件首次默认 2D，保留现有作者工作流，用户显式切换到 3D。选择存于当前编辑会话，按实体记忆有效选项。旧目标的池、计时、捕获与未发布请求随切换清除。回选任一类型从 F0 开始。删掉当前类型后若另一种仍存在，切到该类型的 F0。选择器始终标明当前类型，禁用组件仍可被选来查看诊断。切换属于预览操作，作者保存、脏标与历史均不参与。

## 2. Scene 播控

沿用现有粒子浮层、按钮、时间轴、焦点边框、警告语义色及停靠行为。Scene 标题显示实体名与 2D／3D，播放条始终只有一份。下图 `[ ]` 表示完整可操作外框，`⟦ ⟧` 表示键盘焦点，`( )` 表示禁用或静态标签。

### 图 S1｜宽栏，≥ 300

```text
┌ Scene 内容区 ──────────────────────────────────┐
│                                                │
│       ┌ Particle Preview · Emitter A · 3D [⌄] ┐ │
│       │ Paused · F2 · 33.3 ms                 │ │
│       │ [Play] ⟦Step⟧ [Restart] [Stop]         │ │
│       │ F0 [────────●──────] F18000           │ │
│       │ Go to Step [F2     ]                  │ │
│       │ Alive 2/2 · Dropped 1                 │ │
│       │ ! 达到 Max Alive · 已丢弃请求           │ │
│       └───────────────────────────────────────┘ │
└────────────────────────────────────────────────┘
```

右下浮层沿用 8 逻辑像素边距和 378 最大宽。四个播放动作优先同排，轨道单独占行，帧输入可与轨道同排时才合并。260–299 复用现有图标档，Play／Pause、Step、Restart、Stop 各保留中心命中区并提供焦点／悬停文字。浮层高度不足时下停靠并保留 Scene 视口，附加内容可纵向滚动。

### 图 S2｜窄栏，200–259

```text
┌ Scene 视口 ─────────────┐
├ Particle Preview [⌄] ──┤
│ Emitter A · 3D          │
│ F2 · 33.3 ms            │
│ Seeking F18000…         │
│ (Play)      (Step)      │
│ (Restart)   [Stop]      │
│ F0 ⟦─────●────⟧ F18000 │
│ Go to Step [F2    ]     │
│ Alive 2/2 · Dropped 1   │
│ ! 达到 Max Alive        │
│ ! Sprite 区域失效       │
│   Scene 使用白纹理       │
└─────────────────────────┘
```

窄栏使用 Scene 视口下的专用行，四个动作分两行，步号输入单列。标题优先缩实体名，状态按语义分行。时间轴获焦且正在重放时，步号框保留最近发布的步号 `F2`，目标 `Seeking F18000…` 单列在状态区。步号框自身获焦时显示输入草稿。固定步／时间、Alive／Dropped 和诊断在详情折叠时仍可读。Details 展开显示 Seed、Requested／Spawned／Expired／Invalid 和适用上限。告警随可用宽度折行，同时有预算与纹理问题时分别展示。纵向空间不足时滚动内容，保留完整可达的控制区。拖动开始后固定轨道映射至释放或取消，避免折行或详情调整引发跳步。

### 图 S3｜动作和状态

| 状态 | 状态栏示意 | Play／Pause | Step | Restart | Stop | Scrub |
| --- | --- | --- | --- | --- | --- | --- |
| Ready | `Ready · F0 · 0.0 ms` | Play，从空池启动 | 单步到 F1，保持 Paused | 禁用 | 禁用 | 接受目标 |
| Playing | `Playing · F2 · 33.3 ms` | Pause，保持 F2 与计数 | 禁用 | 回 F0，保持 Playing | 清池回 Ready F0 | 停止自动步进，开始重放 |
| Paused | `Paused · F2 · 33.3 ms` | Play，从当前步继续 | 恰好加一步，保持 Paused | 回 F0，保持 Paused | 清池回 Ready F0 | 接受目标 |
| Seeking | `F2 · 33.3 ms / Seeking F18000` | 禁用 | 禁用 | 禁用 | 作废请求并清池 | 新目标替换旧目标，完成后 Paused |
| Finished | `Finished · F7 · 116.7 ms` | 从 F0 重播 | 恰好加一步，转为 Paused | 回 Paused F0 | 清池回 Ready F0 | 接受目标 |
| Unavailable | `Unavailable · F0 / ! 原因` | 禁用 | 禁用 | 禁用 | 禁用 | 禁用 |
| 全局 Play | `Scene Preview suspended · Use main toolbar` | 禁用 | 禁用 | 禁用 | 禁用 | 禁用 |

自动播放中，非循环发射窗口结束且存量清空时进入 Finished。手动 Step 或 Scrub 完成后一律显示 Paused，包括推进到发射结束后的空池。Pause 保持当前画面，非循环发射期结束时仍允许存量自然消亡。Restart 和 Stop 都清理画面与计数，Stop 另清独立会话。不可用时保留诊断及有效的定位入口。全局 Play 期间如显示原条位置，仅显示挂起提示。Scene 工具中的操作均走局部预览会话。Play on Awake 影响 Game／Player，Edit 预览依旧等待显式操作。

### 图 S4｜命中框与键盘顺序

```text
Inspector 一行  [ 标签 ] [ 数值或选择器 × ] [ 定位 × ]
Scene 按钮      [      播放动作 ×       ]   整个外框可点
Scene 时间轴 F0 [··········×············] F18000
                              ↑ 拇指与空白轨道同属一个命中框
Scene 步号输入  [ F2                 × ]
```

- 复用播放按钮 23 高、轨道与步号框 22 高。按钮、输入、移除、选择、定位及轨道的实际命中框至少 20×20 逻辑像素。关闭按钮和窄栏图标也按外框命中，图标、拇指、描边等装饰子节点沿用 `::` 命名并路由至所属控件。禁用控件保留布局、降低强调并跳过键盘焦点。
- Scene 局部焦点内，Tab 顺序为 Play／Pause → Step → Restart → Stop → 时间轴 → Go to Step → Details → 当前可用诊断定位，Shift+Tab 反向。Enter／Space 激活按钮，帧框 Enter 提交，轨道 ←／→ 每次一固定步，Home／End 到轴端。焦点边框覆盖实际命中框。Inspector 按显示顺序走字段，范围及三轴顺序在折行时保持。
- 左键按下轨道捕获指针，外拖按起始轨道夹取到端点，松开确认最后目标。控件、浮层背景及捕获中的移动、滚轮和释放由 Scene 局部条消费，Scene 选取、相机导航、手柄和顶栏均不接收这些输入。点击浮层外保留原面板路由。
- Scrub 将时间量化为 `round(seconds / dt)`，步号框接受 `0..18000` 的整数或 F 前缀，超界／非法输入显示原值可恢复的行内提示。重放从 F0 使用同一固定种子与当前作者位姿分段计算，进度文本可更新，画面和计数始终使用最近完成快照。仅最新完成目标可原子发布，同步更新画面、步号和计数，随后暂停。
- 拖动中 Esc 作废本轮请求并恢复拖前快照和原播放态。结束拖动后，待完成重放可用 Esc 取消，保留最近完成快照并暂停。步号输入尚未提交时 Esc 还原输入。焦点转到其他编辑控件或窗口失焦时丢弃未完成目标，已有快照保持 Paused。相机导航可释放控件键盘焦点，保留完成快照与播放时钟，导航仍走 Scene 原路由。

## 3. 诊断、复位与候选验收

| 图例 | 可定位反馈与恢复 |
| --- | --- |
| I2／S2 纹理为空 | 默认白纹理，无告警。 |
| I2／S2 引用失效 | 保留作者引用，Scene 使用白纹理，Renderer 字段和 Scene 条均用图标与文字提示。Scene 的定位入口聚焦 Renderer → Texture，已无法定位原资产时仍可打开选择器。修复或清空引用即清除提示。生产 Cook 失败时保留上次成功产物。 |
| S1／S2 预算丢弃 | `Alive 2/2 · Dropped 1` 表示活数及本预览累计容量丢弃。发生丢弃才显示预算说明，定位到 Renderer → Max Alive，说明发射器上限与 Scene 单发射器 4096 的约束。累计提示随场次重置而清除。Game 16384 属于独立会话。 |
| S3 不可用 | 停用、祖先停用、无效作者参数或退化发射变换显示对应原因。诊断可定位到组件开关、具体字段或实体变换。修复后回 Ready F0。 |
| I3／S3 复位 | 有效作者变更提交、有效发射世界位姿改变、切选实体／预览类型、移除组件、撤销／重做、换场景、切入与退出全局 Play，均废弃待发布请求、清池、计数、焦点与捕获。合格目标回 Ready F0，离开合法目标时隐藏条或按 S3 显示原因。全局 Stop 恢复 Play 前作者快照，Scene 独立预览从 F0 待命。 |
| S3 保留 | Inspector 折叠、资源定位、无效提交及 Scene 相机移动保留会话。临时切离 Scene 页签按现有模式停表并保留完成快照，清理捕获与未发布请求，返回时按保留的播放态恢复。跨面板主动输入仍遵循 S4 的局部失焦规则。 |

| P3D-04 离屏检查 | 图例与判据 |
| --- | --- |
| 作者入口及持久化 | I1／I2。从 Add Component 添加并编辑全部分组。验证组件增删、Burst 增删和一次连续拖动只产生对应事务，渐变／曲线 Apply 可撤销，无效方向／范围与取消无历史。保存重开、Cook 与全局 Play／Stop 往返全部作者字段和纹理引用。 |
| 播放及定步 | S1／S3。用母规格 P3D-01 的 Seed 7 夹具，从 F0 Step 到 F1，Alive 2、Dropped 0。Play 后 Pause 固定画面，Paused 再 Step 恰走一步。用 Scrub 重放至 F2 验证 Alive 2、Dropped 1。分别检查 Playing／Paused 执行 Restart，以及 Stop 回 Ready F0。 |
| Scrub、取消与并发请求 | S2／S4。以 F2 为完成快照，发起 F18000，在其完成前请求 F4，仅发布 F4，Alive 1、Dropped 2。重复 F2→F4 对账画面、出生序号及计数。拖出轨道检查捕获、端点及 Esc 回退，跨面板或窗口失焦检查最近完成快照。用选择切换／作者提交触发复位并验证旧任务无法迟到发布。 |
| 宽窄与焦点 | I1／I2、S1／S2／S4。各面板独立测 300、299、260、259、200 逻辑像素，另测宽而矮。对启用控件查坐标、最小矩形和中心命中，键盘正反走焦点。长实体名、完整步号、两类同时告警、折行与滚动均要覆盖。点击浮层空白和拖拽穿出验证 Scene 选取／手柄无动作。 |
| 双组件与全局隔离 | I3／S3。双组件 2D→3D→2D 每次只显示一条且重建于 F0。Scene Play、Step、Scrub 对 Edit Game 无影响。切选实体以及全局 Play→Stop 后回 F0，Game 使用自己的计数，局部预览操作无场景撤销项。 |

共享候选使用 Editor `--nographics --verify-particles-3d <out>` 获取作者及预览证据，图例对照使用同一候选的离屏布局与点击报告。有独立抓帧时保存到 `tmp/docs-artifacts/`，随回执记录候选 SHA、二进制和输入指纹、实际逻辑宽度、命中矩形及退出码。 [候选冻结与验收入口](particles-3d-cpu-billboard.md#5-共用验收与冻结候选)
