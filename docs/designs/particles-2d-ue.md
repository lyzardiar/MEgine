# 2D 粒子 Inspector 与 Scene 预览 UE

任务 `task_5880b7a5` · Phase 3C · 设计完成，待实现后离屏走查。

粒子作者参数、固定步进、排序和 Sprite 解析遵循 [2D 粒子技术规格](particles-2d.md)。沿用当前 MEgine 的停靠布局、属性行和焦点样式。[编辑器规范](unity-editor-alignment.md) · [Canvas 窄栏与全局播控](canvas-2d-editor-ue.md)

## 1. 创建与面板布局

| 入口 | 编辑器行为 |
| --- | --- |
| `GameObject > 2D Object > Particle System 2D` | 创建带默认 `ParticleSystem2D` 的实体并选中，Scene 切到 2D，展开组件和局部播控。沿用 2D 对象的放置规则。一次 Undo 移除整组，Redo 恢复实体与组件。 |
| `Component > Effects > Particle System 2D` 或 `Add Component > Effects` | 向选中实体添加组件；无实体或已有组件时禁用并给出原因。使用同一事务和组件默认值。组件菜单沿用 Reset／Remove；Reset 恢复默认。 |
| Hierarchy 或 Scene 选中发射器 | Inspector 展开该发射器，Scene 右下显示 `Particle Preview`，初态 `Ready · F0`。选中普通对象时去掉局部播控。 |

```text
Scene · 2D                                     Inspector / MainEmitter
[View] [Move] …  [2D] [Grid] [Gizmos]          ▾ [✓] Particle System 2D    ⋮
                                               ▾ Main
             发射范围与粒子画面                   Duration [0.10 s]   Loop [ ]
                                                  Awake [✓]          Max [3]
                                                  Space [Local ▾]    Seed [Fixed] [7]
                                               ▾ Emission
                                                  Rate [30 / s]      Bursts [2 ▸]
┌ Particle Preview · MainEmitter ─────────┐   ▸ Shape & Motion
│ [Play/Pause] [Step] [Restart]  F3  50 ms │   ▸ Appearance & Lifetime
│ F0 ────────────●───────────── F10       │   ▸ Rendering
│ Seed 7 · Alive 3/3 · Dropped 3           │
└─────────────────────────────────────────┘
```

Inspector 沿用 28 逻辑像素组件栏和 24 逻辑像素属性行。Main、Emission 默认展开；其余分组沿用折叠交互。错误所在分组在标题显示图标与原因，展开后提示贴着字段。局部播控靠 Scene 内容区右下，窗口再窄时在 Scene 内容区下方分配专用行。控件命中区与 Scene 取点、手柄互斥，装饰子节点沿用 `::` 命名。

## 2. Inspector 字段与校验

| 分组／控件 | 缺省与约束 | 字段状态 |
| --- | --- | --- |
| 标题 `Enabled`，Main `Play On Awake` | `enabled` 和 `play_on_awake` 均开启。 | Enabled 关闭或层级失活时停发、清空局部预览，Edit 仍可配置参数。关闭 Play On Awake 后，Scene 仍可手动预览，全局 Play 等待运行时启动命令。 |
| Main `Duration`、`Loop`、`Max Particles` | `duration` 5 s，有限且 `0 < d ≤ 300`；`looping` 开启；`max_particles` 256，整数 `1–16384`。 | Duration 的帮助注明发射区间，非循环到期后存量自然消亡。缩短 Duration 如使 Burst 越界，显示对应 Burst 行并拒绝提交。容量提示区分本发射器上限与会话预算。 |
| Main `Simulation Space`、`Seed Mode`、`Fixed Seed` | `simulation_space` 为 Local 或 World，缺省 Local；`seed` 为 Fixed(1) 或 RandomOnPlay，整数 `0–4294967295`。 | Fixed 显示种子输入；Random On Play 显示 `Chosen at session start`，播控显示本会话实际种子。 |
| Emission `Rate over Time`、`Bursts` | `rate_per_second` 10，有限 `0–100000`；`bursts` 默认空，最多 64 行。每行 `0 ≤ time_seconds < duration`，Count 为整数 `0–16384`。 | Rate 0 时提示 `Bursts still run`。新增 Burst 默认 `0 s × 1`。时间和数量整行提交，同时间可重复，保持行序。第 64 行后 Add 禁用，删除可撤销。 |
| Shape & Motion `Shape`、`Half Extents`、`Inner Radius`、`Radius` | `shape` 默认 Point。Box 显示半轴 X/Y；Disk 显示内／外半径。尺寸有限 `0–1024`，内半径 ≤ 外半径。选 Box 时默认 `(0.5,0.5)`，Disk 默认 `0 / 0.5`。 | Point 无尺寸输入。0 有效，提示当前形状退化为点、线段或圆周。只提交当前 Shape 的参数，一次撤销恢复上一形状和参数。 |
| Shape & Motion `Direction`、`Start Speed`、`Acceleration` | `direction_degrees` 默认 `0–360°`，有限、升序、跨度 ≤360°；`start_speed` 默认 `1–1`，有限 `0–1000`；`acceleration` 默认 `(0,0)`，每轴有限 `-1000–1000`。 | Direction 从局部 +X 逆时针。方向与速度用 Min／Max 成组校验，加速度为 X/Y。 |
| Appearance & Lifetime `Lifetime`、`Start Size`、`Start Color` | `lifetime` 默认 `1–1 s`，每个值有限且 `(0,300]`；`start_size` 默认 `0.25–0.25`，有限 `0–64`；`start_color` 线性 RGBA，默认白，各分量有限 `0–1`。 | 大小为方形边长。0 尺寸或 Alpha 0 仍占用活粒子名额。色块复用现有拾色器，精确数值注明 `Linear RGBA`。 |
| Appearance & Lifetime `Size over Lifetime`、`Color over Lifetime` | `size_curve` 默认 `(0,1),(1,1)`；`color_gradient` 两端白。每条 1–32 键。时间 `t` 有限、`0–1`、严格递增，大小倍率有限 `0–16`，颜色各通道有限 `0–1`。 | 同用一个曲线编辑入口，分别显示折线或带 Alpha 的颜色渐变。倍率乘初始尺寸，渐变色乘初始色。 |
| Rendering `Sprite`、`Ping` | `sprite_guid`、`sprite_path` 与 `sprite_slice_id` 复用现有 Sprite 选择器。缺省 `None (Solid Quad)`，切片 0 为整图。 | 选择器显示缩略图及子图名／ID。来源失效保留引用并可重绑，图集回退状态见第 4 节。 |
| Rendering `Sorting Layer`、`Order in Layer`、`Sort Mode`、`Blend` | `sorting_layer` 为 Default，`order_in_layer` 为 0（`i32`）；`sort_mode` 为 Oldest First／Youngest First，缺省前者；`blend_mode` 为 Alpha／Additive，缺省 Alpha。 | 复用项目排序层表。Status Bar 可查看当前模式全名。 |

- 一般数字字段以 Enter 或失焦提交，范围、轴对和 Burst 行作为同一事务。组内切换焦点保留草稿，Esc 恢复已提交值。非法文本、非有限值、逆序、越界和失败的跨字段校验均在对应字段显示具体原因。Enter 失败保留焦点供修改，失焦还原并给出提示。失败或原值重复提交不改预览、脏标记或历史。
- 颜色、曲线、渐变、参数和组件增删均通过场景事务。有效参数变化或 Undo／Redo 后丢弃旧预览并回到就绪状态，重新播放用当前作者数据。全局 Play／Pause 时作者字段、Apply 和组件增删锁定，仍可查看运行状态、当前字段和诊断。

### 曲线与渐变编辑器

```text
Size over Lifetime                                 ×
Multiplier 16 ┤
              │ ●───────●
              │          ╲
            0 └───────────●──── Normalized Age 0…1
Keys  [ t 0.50 ]  [ Value 1.00 ]          [+ Key] [Delete Key]
Selected key 2 of 3                       [Cancel] [Apply]
```

- 横轴为归一化粒子年龄 `0–1`，Scene 时间轴使用固定步，两处各自显示单位。大小纵轴为倍率，颜色页以棋盘格显示 Alpha，时间点下标与色块同一选择。逐段线性插值；外侧延用最近端点，单键显示常量。
- 拖大小曲线的关键点可改年龄和倍率，拖渐变关键点可改年龄。颜色通过选中键的色块或 RGBA 精确输入。拖曳限于合法范围及相邻键之间，保持严格递增。重复时间和逆序值由数字输入显式报错。两端可内移，外侧继续延用最近端点。
- `+ Key` 在图上指定空白的 t 处按插入位置创建，初值用曲线在该点的采样。键盘从对应键的时间输入精确调整，按方向键选择上一／下一键。选中后可删除，最后一键的 Delete 禁用，满 32 键时 Add 禁用。控件有焦点边框与状态文本。
- 弹层只编辑草稿。Apply 一次校验并提交整条曲线，Undo 回到 Apply 前。Esc／Cancel 撤销本弹层草稿。若拾色器或文字编辑正在用 Esc，先取消该子编辑。切换实体、换场景或切全局 Play 时关闭并丢弃未应用草稿。窄栏允许图及键值区纵向滚动，底部始终有可达的取消／应用。

## 3. 独立预览与全局播控

| Scene 状态 | Play／Pause、Step、Restart 与时间轴 |
| --- | --- |
| Ready · F0 | 合法且启用的已选发射器可显式 Play。初次启动创建预览会话，F0 为空。Step 也可启动并直接到 F1 暂停。尚无会话时 Restart 禁用，Scrub 可启动会话并重放到指定步。 |
| Playing | 同一按钮显示 Pause。按 Pause 冻结实际固定步、粒子和统计，Step 禁用。Restart 清空后回到本会话 seed 的 F0 并暂停。 |
| Paused | Play 继续同一会话，Step 通过独立预览的固定步入口推进恰好一步，状态保持暂停。Restart 清空回到 F0 暂停。非循环自然耗尽后显示 `Finished`，保留最后计数。Finished 的 Play 重开会话，Restart 仍保留本会话 seed，Step 推进一空步供审查。 |
| Seeking | 拖动、轨道点击或精确输入 F 后冻结实时播放，继续显示最近完成的画面和真实 `F`，另显示 `Seeking F<n>`。最新目标完成后提交画面并暂停。等待期间只接受新的定位或取消。 |
| 全局 Play／Pause | 局部条展示 `Scene Preview suspended · Use main toolbar`；局部控制及时间轴禁用。Game 及播放态 Scene 读取运行场景。顶栏 Pause 冻结全局步进，顶栏 Step 整个应用只执行一次固定子步。 |
| 全局 Stop | 还原 Edit 场景、选中项、历史和脏标记，按原实体身份重绑独立会话。恢复 seed、最近已完成的 F、状态与粒子画面。原暂停保持暂停；原播放以新墙钟起点继续，无挂起期间的补跑。 |

**时间轴。** 展示 `F<step>`、实际毫秒与 Alive／Max、Dropped，详情可读 Requested、Spawned、Expired 与实际 seed。轴初始化为 0 到发射步数，非循环再加最大寿命步数，包含尾粒子消亡。播放越过当前轴端时每次向后扩展至少 60 步，最多扩到 F18000。更长的实际运行仍显示真实步数，轴标记停留在端点。精确 `Go to Step` 可在限值内定位超出当前轴范围的位置并扩展轴。时间拖动按上游舍入至最近非负固定步，重复目标只保留一次请求。分段重放使用相同 seed、唯一作者参数版本和同一编辑位姿，从 F0 开始。请求校验预览代际及请求序号，旧结果无法覆盖最新完成画面。

**输入与清理。** 只在局部条聚焦时用 Tab／Shift+Tab 走控件，Enter／Space 激活按钮，时间轴焦点下 ←／→ 各寻一固定步，Home／End 定位轴端。指针拖动期间捕获在时间轴，Esc 丢弃本次拖动并恢复拖前完成的画面与播控状态。失焦废弃未完成目标并保持最近完成画面为暂停。普通 Scene 导航、文本输入和顶栏快捷键沿用原路由。切到隐藏 Scene 的其它页签时保留状态，隐藏期间停表，返回按当前状态恢复。

**会话与选择。** 改选另一发射器、普通实体、改动发射器或有效世界变换、移除组件和换场景都会清理旧预览并废弃延迟任务。同一已选实体的 Inspector 展开、相机导航、资产定位保留预览。独立会话的粒子只进入 Scene，预览、定位和控制不记场景历史。Random On Play 每次创建会话取一次实际 seed，Restart 和 Scrub 始终复用该值。全局 Play 开始时冻结最近完成的独立快照并废弃未完成的 Seek，Stop 只恢复该快照。同一个固定 seed 的全局 Play 每次从 F0 重放。

实现需复核顶栏 Step 接入唯一固定子步入口。现有实现对 `fixed_dt` 有 `1/120 s` 下限，粒子规格允许更小步长，验收同时覆盖 `1/60 s` 与 `1/240 s`。[当前顶栏 Step 实现](../../crates/me-editor/src/scene_ops.rs)

## 4. 异常反馈与窄栏

| 情况 | 提示与恢复 |
| --- | --- |
| 从场景加载的作者参数非法 | 标题显示 `Invalid particle settings` 并标首个字段。保留原值以便检查，发射器与局部播控停用。展开 `Repair Parameters` 形成整组件草稿，可一次修多个错误。Apply 对完整配置校验后一次提交，进入 Ready。Cancel 保留故障原值。Console 按实体和持续原因去重。 |
| 失活、停用或变换偏离 XY／退化 | Scene 控件禁用并显示实际原因。使用 Hierarchy 和 Transform 恢复启用或有效平面变换，新预览从 F0 开始。 |
| 缺 Sprite、侧车或指定 Slice ID | 播放可继续，以洋红 Quad 定位，Sprite 行显示 GUID、路径和子图 ID。通过 `Ping` 检查仍在的来源、选择器重绑或清空为纯色。恢复同 GUID／同切片后刷新画面。缺 Slice 按失效处理，保存保留原引用直到用户选择其余值。 |
| 图集页过期、缺失或无法上传 | Sprite 行提示 `Source Sprite fallback`，Scene 继续源图采样。可前往图集 Inspector 重烘焙或重新导入。 |
| 容量耗尽或目标超出寻址上限 | 播控显示实际 Dropped 与 Alive／Max。Go to Step 超出 `0–18000` 时保留最后完成取样并提示合法范围，拖动在端点钳制。 |

| 内容逻辑宽度 | Inspector 与曲线 | Scene 预览 |
| --- | --- | --- |
| ≥ 300 px | 标准属性双栏，范围同排，Burst 两列。曲线和预览字段有文字标签。 | 宽度充足时显示完整按钮与时间读数，时间轴独占一行。 |
| 260–299 px | 长标签置于控件上方，最大值与 Burst 列表可各自换行。完整原因折行。 | 图标提供焦点可读名和工具提示，F 与状态始终可读。 |
| 200–259 px | Min／Max、X／Y 及 Burst Time／Count 分行。曲线编辑器按窗口可用宽度定位，列表滚动，Apply／Cancel 可达。 | 用独立播控行保留 Play／Pause、Step、Restart；时间轴和 F 输入在下一行，seed 和计数进入可展开详情。 |

Inspector 与 Scene 分别按自身内容宽度响应。名字过长时可省略，焦点或悬停可读完整实体名。Tab 到隐藏在滚动区域的字段时滚至可见。图标与错误提示同时使用文字或形状，避免单靠颜色。

## 5. 后台走查

固定同一集成提交、Release Editor、图形后端和 [上游固定夹具](particles-2d.md#固定夹具与预期)。保持 `MainEmitter`、`SeedProbe` 和 `ZeroProbe` 原配置，各用例写各自临时副本。验证器从正常菜单和 UiTree 控件命中模拟键鼠及文本提交。仅固定时钟、文件故障注入与播放世界对照允许直接准备验证数据。记录状态、seed、F、粒子计数、控制框坐标、事务和 PNG；比较序号、作者数据或像素时沿用上游容差。

```powershell
# 从已构建的固定 Release 候选工作树运行。
$proof = Join-Path 'tmp/docs-artifacts/testing-batches/particles-2d/ue' ([guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Force -Path $proof | Out-Null
git rev-parse HEAD | Set-Content "$proof/commit.txt"
$editor = '.\target\release\me-editor.exe'
Get-FileHash -Algorithm SHA256 $editor | Format-List | Out-File "$proof/editor-sha256.txt"
& $editor --nographics --verify-particles-2d "$proof/editor" 2>&1 | Tee-Object -FilePath "$proof/editor.log"
if ($LASTEXITCODE -ne 0) { throw "Particles 2D verification failed ($LASTEXITCODE)" }
```

| 编号 | 后台操作 | 通过判据 |
| --- | --- | --- |
| P2D-01 创建与挂载 | 从 GameObject 新建；从 Component 和 Add Component 添加到空实体，检查重复添加、Reset、Undo／Redo。 | 默认参数及选中项正确，新实体出现 Scene 播控；重复项禁用，创建、挂载和 Reset 各一条事务。 |
| P2D-02 字段与修复 | 在 Main 尝试 Duration `0.03`（第二 Burst 越界），设置负值 Rate、倒置 Lifetime 及 `NaN`；切换 Point／Box／Disk，尝试内半径大于外半径。另用 RON 副本注入 Duration 0 与 Rate 100001，在 Repair Parameters 修复为 0.1 与 30。 | 字段拒绝并给出原因，预览与历史保持；合法回退和换形状可撤销。原始无效配置不发射、可查看、一次 Apply 修复并恢复 Ready。 |
| P2D-03 曲线／渐变 | Size 在 F3 暂停后插入 `t=0.5, value=0.75`。试重复 t、倍率 17、删除最后一键和添加第 33 键；编辑颜色 Alpha 后 Cancel。Apply Size，执行 Undo 并保存重开。 | 无效操作不提交；Apply 一条事务且让旧预览回到 Ready。Undo 和重开还原相应键值、场景侧车不变。测试单键和外侧常量取值。 |
| P2D-04 固定 seed 重放 | 选择 `SeedProbe`，Step 取 F1，再 Restart 到 F0 并 Step；改为 Fixed(8) 重放。Random On Play 用测试种子源依次返回 7 和 8，比较 Restart 与新会话。 | 固定 7 的位置／序号与像素一致；改 8 后位置改变。320×180 的基准世界视口分别覆盖 `(247,62)`、`(255,37)`。Random Restart 和 Seek 保留实际 7，新会话显示 8。 |
| P2D-05 Pause 与单步 | Main 预览 F1 后 Pause，刷新十次；Step 至 F2，再到 F3。独立预览与顶栏 Pause／Step 分别在 `1/60 s`、`1/240 s` 复测。 | 暂停刷新无固定子步、时钟和统计不动；每次 Step 只增一，步长 `1/240 s` 也不多步。默认步长 Main F1／F2／F3 的 Alive 为 2／3／3，F3 Dropped 为 3。Edit Game 无独立粒子。 |
| P2D-06 时间轴往返 | 预览停在 F3，拖到 F1 再到 F3；人为延迟旧请求，快速定位 F1→F4→F3。另测到 F18000、输入 18001、拖动时 Esc。 | 返回 F3 的 seed、粒子序号、计数与裁剪区域像素一致。寻址期间画面标签为真实完成步，只有最终请求可发布。越界有提示，Esc 恢复拖前快照。 |
| P2D-07 全局恢复 | Main 局部 F3 暂停，有一条编辑事务及脏标记。按顶栏 Play，在首步前 Pause；运行到 Game F6，切换选中并改变 Play 世界位姿后 Stop。重复一次从局部 Playing 及一次从未完成 Seek 进入全局。 | Game 只用运行会话，暂停可单步。Stop 还原原实体、作者数据、历史、脏标记和 F3 暂停画面。Playing 用新时钟从挂起状态继续，Seek 未完成请求被废弃。再次 Play 从 F0 重放。 |
| P2D-08 切换与失活 | Main 播放中改选 SeedProbe／普通实体，执行变换修改、禁用、祖先失活、换场景，并安排延迟 Seek 返回。另关闭 Play On Awake 后分别手动预览和进入全局 Play。 | 旧画面清除且无迟到覆盖。局部手动 Play 仍可用，全局会话等待运行时启动。无选中时 Scene 播控移除。 |
| P2D-09 缺图及回退 | 绑定已有 Sprite 切片，在副本分别移除源图／切片及只移除已烘焙图集页，抓前后状态。恢复资产，验证重绑和清空。 | 源图或切片失效显示洋红、引用与诊断稳定。单独缺页时像素保持源图取样。恢复同身份后恢复正常画面，清空显示纯色 Quad。 |
| P2D-10 窄栏与焦点 | 用 Default 和 2 by 3 在 1600×900、1024×720、880×640 抓图，模拟 Inspector 和 Scene 可用宽 200 px。Tab 走字段、曲线键、Apply／Cancel 和播控，用键盘定位。 | 状态／错误完整可读，所有必需动作可获焦且截屏无控件重叠。时间轴操作不转发给 Scene 拖拽、Game 或 Inspector 输入。 |

补充使用上游 Player 命令在同候选对照固定 seed 和指定步数，窗口实测的指针捕获／跨窗释放、系统焦点、中文 IME 与混合 DPI 登记为独立会话待测。所有产物写入 `tmp/docs-artifacts/`，测试台账仅保存结论与证据路径。[双端命令](particles-2d.md#editor-与-player-复现) · [测试台账](../testing-batches.md)
