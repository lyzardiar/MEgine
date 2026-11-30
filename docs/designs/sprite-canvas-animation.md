# Sprite 序列帧与 Canvas 属性动画规格

任务 `task_7dc76295`，对应 Phase 2D。首版支持 `SpriteRenderer` 和 `UiImage` 序列帧、Sprite／Canvas RGB 与 Alpha、`RectTransform.anchored_position`，以及 Timeline 编辑预览和 Animator 状态切换。采样基线为已验收的 Sprite Atlas／像素相机 `3007ddb`。骨骼蒙皮、动画事件、材质轨道和 2D 轨道的渐变过渡留给后续任务。 [路线图](unity-capability-roadmap.md) · [图集规格](sprite-atlas-pixel-perfect.md) · [图集验收](../testing-batches.md#sprite-图集切片与像素相机task_ca428ff9)

## 1. 现有路径与复用边界

| 当前入口 | 已有行为与接入 |
| --- | --- |
| `crates/me-anim/src/clip.rs` | `AnimationClip::sample_into` 采样骨骼 `JointTrack`。`TimelinePlayer` 采样同实体 `LocalTransform` 的 Position／Rotation／Scale，支持 `Stepped`、`Linear`、`Smooth`。2D 复用插值权重及键区间搜索。旧 `upsert_key` 的 `0.03 s` 合并规则只用于旧轨道，连续两帧的 2D 键可独立保存。 |
| `crates/me-anim/src/controller.rs`、`lib.rs` | `AnimatorController` 按列表顺序匹配当前状态／Any State、条件和 Exit Time，消费触发器。`advance` 还驱动演示位移／旋转并通知骨骼状态机。现有 `AnimatorStateNode.motion` 为字符串，2D 使用显式资产引用。2D 复用状态条件匹配和触发器消费，接入独立时钟与属性应用。 |
| `crates/me-editor/src/{timeline_panel,timeline_curves,tool_actions,asset_db}.rs` | Timeline 提供标尺、拖键、曲线和录制，旧 Scrub 直接写 Transform。Project 双击 `.timeline.ron`／`.controller.ron` 挂到选中对象，保存工具写旧 RON。新增 2D 数据使用同一工具窗和显式轨道绑定。 |
| `crates/me-editor/src/{scene_ops,tool_state}.rs`、`crates/me-player/src/main.rs` | Editor 注册 `AnimPlugin`，通过编辑快照与 `PlayModeRuntimeBackup` 恢复旧 Timeline／Animator。现有 `SceneAsset` 不保存这两种旧组件，Player 的 `build_app` 当前也未注册 `AnimPlugin`。2D 场景持久化及 Player 接线在本任务的实现范围。 |

`me-anim` 保持纯采样、时钟和状态判定，用 `me-base::AssetGuid` 表达资产身份。`me-scene` 持有场景绑定和属性应用，使用已依赖的 `me-render` 类型写 `SpriteRenderer`，直接使用已有 Canvas 组件；接入 `me-anim` 时保持单向依赖。`me-render` 和 `me-ui-bridge` 消费原有组件字段，继续使用 `SpriteAssets`、Canvas 布局和保序 Quad。Editor 与 Player 共用同一资产加载、帧采样和属性应用入口。 [采样](../../crates/me-anim/src/clip.rs) · [状态转移](../../crates/me-anim/src/controller.rs) · [动画调度](../../crates/me-anim/src/lib.rs)

## 2. 作者数据、轨道与持久化

### Clip 和资产引用

新作者文件 `*.anim2d.ron` 配相应 `.meta`，Importer 为 `Animation2DClip`。`ClipRef` 和 `ControllerRef` 均保存 `guid: AssetGuid` 与缺省空串的 `path: String`，路径为项目相对定位提示。字段 `version: u32` 默认 `1`，`name: String` 默认 `"Animation 2D"`，`ticks_per_second: u32` 默认 `60`（`1..=240`），`duration_ticks: u32` 默认 `60`（`1..=ticks_per_second×3600`），`wrap_mode` 默认 `Once`，可设 `Loop`，`tracks` 缺省空列表。时间用整型刻度和 Clip 内的刻度率表达。以秒显示时值为 `tick/ticks_per_second`。未知 Clip 版本不加载并诊断。

每条轨道以 `slot: u32` 与属性类型组合标识。`keys` 按 `tick: u32` 升序，值域 `[0,duration_ticks]`，同轨刻度唯一。若用户向同一刻度插入新键，只替换该键。拖键到已占用刻度按显式替换提交单笔事务。结构错误、重复轨道或非有限属性值禁止保存。加载时 RON 结构错误拒绝该 Clip，可解码但值非法的轨跳过，重复轨取同标识的首个有效轨并诊断。空轨道不写目标值。每个离散帧引用 `sprite_guid: AssetGuid`（必填）、`sprite_path: String`（默认空）、`sprite_slice_id: u32`（默认 0）。采样时原子更新目标的 GUID、路径提示、子图 ID，整图 ID 始终为 `0`。导入设置、Sprite 排序、Draw Mode 和 Canvas 布局配置保持作者值。

| 轨道 | 目标属性 | 键值和默认插值 |
| --- | --- | --- |
| `SpriteFrame` | `SpriteRenderer` 的 Sprite 三元组 | `SpriteFrameRef`，固定 `Stepped`。 |
| `ImageFrame` | `UiImage` 的 Sprite 三元组 | 同上。 |
| `SpriteRgb`／`ImageRgb`／`TextRgb` | `color[0..3]` | 线性 RGB `[f32;3]`，各分量 `[0,1]`；默认 `Linear`。 |
| `SpriteOpacity`／`ImageOpacity`／`TextOpacity` | `color[3]` | `f32`，`[0,1]`；默认 `Linear`。 |
| `AnchoredPosition` | `RectTransform.anchored_position` | 有限 `[f32;2]`，Canvas 逻辑单位、Y 向上；默认 `Linear`。 |

RGB 和透明度写入不同通道，可并行在同一组件播放。颜色仍按现有图像、文本及按钮 Tint 路径合成，Alpha 为 `0` 不改变 Raycast Target、指针捕获或子节点透明度。位置轨道只修改锚点相对位置，布局在当前视口重新求解，绘制和命中读取同一有效布局。屏幕量化沿用现有 Canvas 选项。 [Canvas 布局与输入](canvas-render-modes-and-input.md)

```ron
(
    version: 1,
    name: "PanelMotion",
    ticks_per_second: 60,
    duration_ticks: 60,
    wrap_mode: Loop,
    tracks: [
        (slot: 1, kind: SpriteFrame(keys: [
            (tick: 0, value: (sprite_guid: ((154, 174, 13, 111, 13, 19, 72, 125, 159, 116, 13, 153, 196, 55, 0, 4)), sprite_slice_id: 3)),
            (tick: 15, value: (sprite_guid: ((154, 174, 13, 111, 13, 19, 72, 125, 159, 116, 13, 153, 196, 55, 0, 4)), sprite_slice_id: 7)),
        ])),
        (slot: 2, kind: ImageOpacity(keys: [(tick: 0, value: 0.25), (tick: 30, value: 0.75), (tick: 60, value: 0.25)])),
        (slot: 2, kind: AnchoredPosition(interpolation: Linear, keys: [(tick: 0, value: (0.0, 0.0)), (tick: 60, value: (120.0, 60.0))])),
    ],
)
```

### 场景绑定和控制器

`EntityRecord` 新增 `animation_player_2d: Option<SerializedAnimationPlayer2D>`，缺省 `None`。组件字段为 `driver`（`Timeline(ClipRef)` 或 `Animator(ControllerRef)`，新增时缺省 `Unassigned`）、`enabled=true`、`play_on_awake=true`、`speed: f32=1.0`（`[0,16]`）、`bindings=[]`。槽 `0` 固定指向播放器自身，其他槽在 `bindings` 以 `(slot, target: Entity(stable_id) | Missing(stable_id))` 映射到同一场景的实体记录。每槽唯一，可以有多个不同属性。加载或 Play 快照恢复跟随现有 ID 映射解析，运行时只持有含代际的句柄。保存由同次场景快照重写有效 ID。无实体及被删除的引用写 `Missing`，恢复目标或显式重绑才恢复该引用。删除目标的事务同步处理引用，Undo 用恢复后的句柄重连。复制子树时优先重绑复制范围内的目标，跨场景的外部引用保留缺失状态。重命名和同场景重挂父级不改绑定。

2D 控制器继续使用 `.controller.ron`，增加 `AnimatorStateNode.motion_2d: Option<ClipRef>`（缺省 `None`）。用作 2D 驱动的控制器须有 GUID 侧车，Importer 为 `AnimatorController`。旧文件沿用原打开／导出逻辑。新状态选取资产时写 `motion_2d`，保留现有 `motion` 字符串供旧路径使用。作为 2D 驱动时，初态取 `default_state`，时间、过渡和触发器归零，其他参数使用作者值。状态的有效时长取引用 Clip，播放速度为状态与播放器速度乘积，`state.looping` 控制循环。2D 状态切换在命中条件的固定步硬切到目标态 tick `0`。`transition.duration` 继续用于旧骨骼路径，2D 检视显示瞬时切换。`motion_2d=None` 是空姿态，仍按状态时长和 `looping` 运行状态图。非空但失效的引用按缺失 Clip 处理。

场景版本由集成基线递增一次，保留各已发布魔数的冻结二进制类型。历史 RON／归档读取时补 `animation_player_2d=None`，已有 3D 动画资产和 Clip 的时序、默认值和打开方式沿用原逻辑。读取旧场景不写盘，显式保存保留场景侧车及 GUID。2D Clip 及控制器新引用走资产索引，首次挂接及字段保存走现有事务。 [Scene 格式](../../crates/me-scene/src/format.rs) · [旧资产打开](../../crates/me-editor/src/asset_db.rs)

## 3. 采样、诊断与图集绑定

1. **时钟。** 2D 播放器使用完成的固定子步计数。双端由相同 `Stage::FixedUpdate` 源推进时钟，逐子步判断转移，最终属性应用在布局和 `RenderExtract` 前完成。窗口宿主按真实帧间隔和引擎子步上限推进，离屏使用固定步入口。每个会话固定 `fixed_dt`，默认精确 `1/60 s`。时钟用 `f64`，从一次播放或速度修改的起点按整数步数乘步长和速度计算，避免反复累加造成整刻度漂移。循环或钳制前，原始时钟距整数刻度 `≤1e-8` 时取该整数。播放器 `speed=0` 时冻结时钟和状态切换。启用且自动播放时先应用 tick `0`，然后才推进第一步。`play_on_awake=false` 保留作者值直至显式 Play。暂停保持最近有效值，退出或停用后释放受控属性。 [宿主固定子步](../../crates/me-app/src/lib.rs)
2. **区间。** `Once` 钳制到 `[0,duration_ticks]` 并停在末值，`Loop` 用 `rem_euclid(duration_ticks)` 进入 `[0,duration_ticks)`。恰好到尾端回到刻度 `0`。Editor 手动 Scrub 到 `duration_ticks` 可以检查最后键。各轨在首键前持有首值，末键后持有末值，恰好命中键返回该键。区间离散值取左键，属性插值复用 `CurveInterpMode` 的 `Stepped`、`Linear`、`Smooth`（`u²(3−2u)`），RGB／Alpha 按线性通道插值。2D Animator 每步按现有转移顺序匹配条件与触发器，循环跨过尾点时本步 Exit Time 读取 `1`，这样 `exit_time=1` 可触发；未切换才按循环余数采样。
3. **写入与恢复。** 每步对已绑定属性形成一次写入。两个播放器尝试写同一目标属性时，层级先序较前者优先，跳过冲突轨并记诊断。同一有效属性首次被驱动时保存该会话的基准值。切换到缺本属性的状态、停止或失活时归还基准，仍被其他有效播放器接管的属性按新赢家采样。RGB、Alpha 各自归还。2D 播放不改旧 `LocalTransform` 动画系统。Canvas 布局与指针命中用帧内已发布的 `anchored_position`，随 Play 继续的输入使用该次路由对应的有效布局。
4. **失效。** `BindingMissing`（未绑定槽）、`TargetMissing`（目标被删除或无法解析）、`ComponentMissing`（目标组件缺失）、`TargetInactive`（目标或祖先停用）只跳过对应轨道，相关状态依第 3 条释放。Canvas 属性轨要求目标归属 Canvas，根节点的位置由 Canvas 模式决定，绑定到根的 `AnchoredPosition` 轨报告 `UnsupportedTargetProperty`。读取到无效句柄不按名字猜测目标。`MotionMissing`（Clip／Controller 缺失）暂停该播放器并恢复其属性。诊断按每个连续故障去重，包含播放器、资产、槽、目标记录 ID、属性和原因，重新绑定或目标有效后清除故障并从当前时间取样。
5. **Sprite 预检。** Editor 与 Player 共用源 GUID 和子图 ID 的解析。路径提示落后时以 GUID 为准，移动资产时随侧车保留身份。Clip 保存源引用，图集页号、UV 和 GPU 槽随烘焙更新。Player 在首帧前收集已配置有效 Clip 及控制器可达状态的所有 Sprite 键并复用 `SpriteAssets::resolve` 预检，覆盖未来帧，避免切帧时才出现未加载纹理。源图、GUID 冲突或显式子图失效按现有 Sprite 合约返回非零，Editor 显示占位和键错误。缺页或过期图集继续按该子图原图采样。图集重烘焙后在帧边界交换解析代际，离散动画时间、键和绑定保持原值。 [图集解析入口](../../crates/me-render/src/sprite_assets.rs) · [Player 资源准备](../../crates/me-player/src/presentation.rs)

## 4. 编辑预览与运行会话

- Timeline 增加 2D Clip 模式，复用标尺、拖键和曲线画布。绑定行列出 `slot → 实体 → 组件属性`，丢失时保留原槽，允许重新选择。Sprite 键选择 Project 中的整图或子图，离散轨用阶梯展示。属性轨录制只响应显式添加键或开启 Auto-Key 后的用户属性修改。键编辑与重绑可撤销，播放时的写入和 Scrub 不触发录制或脏标记。
- Edit 中的 2D 播放、暂停、单步和拖标尺使用独立预览时钟，同一采样器生成有效属性。属性应用到预览数据或临时预览 World，只给选定视口绘图，作者 World、主场景保存和 Play 快照读作者值。停止预览、换场景或换 Clip 时回收预览状态。已存在的旧 Timeline 仍走旧入口与旧 Scrub 行为。
- 全局 Play 前挂起预览并保存作者快照、选中项、Undo 栈与脏状态。Play 先绑定并发布 tick `0`，然后进入固定更新。Pause／`tick_edit_only` 保持采样点，Step 恰好推进一个固定子步。全局 Stop 销毁 Play 动画时钟、属性所有权、状态机和引擎句柄，恢复作者快照并重绑挂起的预览和历史。预览若在进入前暂停，Stop 后用原时间点恢复并保持暂停。重复 Play 的直接 Clip 从 tick `0` 开始，Animator 从默认状态重启。Clip 的属性状态不随 scene RON 落盘。
- Player 加载后运行同一 2D 插件、预检和初始化逻辑。无窗口使用物理／脚本共用的 `--frames N` 契约，无输入模拟时第 `0` 帧只显示初始采样，第 `N` 帧恰含 N 个固定子步。当前 Player 尚无该参数，实现时共用一个入口。带 `--simulate-click` 仍沿既有脚本的附加步数语义，本规格的动画夹具固定无输入模拟。Play 中改写资产时沿用该会话冻结的 Clip 数据，图集换代仍可更新采样描述。 [Play／Stop 入口](../../crates/me-editor/src/scene_ops.rs) · [旧动画备份](../../crates/me-editor/src/tool_state.rs) · [共用帧数规格](script-component-lifecycle.md#63-player-后台无窗口复现命令)

## 5. 无窗口验收

实现任务提供 `assets/sprite-canvas-animation/` 及带侧车的场景、Clip、控制器、图集和源 Sprite。Editor `--nographics --verify-animation-2d-editor <out>` 将其复制到 `<out>/project/` 并通过正式的 Timeline、Animator、场景保存和渲染入口验证。同一候选的 Editor 和 Player 使用同一适配器与 `320×180` sRGB 目标。输出保存在 `tmp/docs-artifacts/testing-batches/sprite-canvas-animation/`。

### 固定夹具和期望值

`Loop.mscene.ron` 引用 `Animations/Loop.anim2d.ron`，采用清屏黑色的正交相机 `(0,0,10)`、朝 `−Z`、半高 `4.5`。槽 1 是世界 `SpriteRenderer`，中心 `(-3,1)`，屏幕采样点 `(100,70)`。一张 `40×8` PNG 含五个 `8×8` 不透明色块，Nearest、PPU=8。按从左到右将子图 ID `3/7/11/19/23` 对应红／绿／蓝／黄／品红。帧键位于 `0/15/30/45/60`。槽 2 是 Overlay 内无纹理纯色 `UiImage`，中心锚点、中心 pivot、`ConstantPixelSize=1`、大小 `32×24`，初始作者色白、位置 `[0,0]`。该图像 RGB 键 `0/30/60` 为红／绿／蓝，Alpha 同刻度为 `0.25/0.75/0.25`，位置从 `[0,0]` 在 tick `60` 线性到 `[120,60]`。三条连续轨使用 `Linear`。Game 视口的中心 `(160,90)`，RectTransform 的 +Y 上移。`Once.mscene.ron` 使用相同键的 Once Clip。

| 场景／步数 | 采样刻度及 Sprite ID | Overlay RGB、Alpha、位置 | Overlay 中心及预期 sRGB 像素 |
| --- | --- | --- | --- |
| Loop F0 | `0`／`3` | `(1,0,0)`、`0.25`、`(0,0)` | `(160,90)` → `(137,0,0)` |
| Loop F15 | `15`／`7` | `(0.5,0.5,0)`、`0.50`、`(30,15)` | `(190,75)` → `(137,137,0)` |
| Loop F30 | `30`／`11` | `(0,1,0)`、`0.75`、`(60,30)` | `(220,60)` → `(0,225,0)` |
| Loop F45 | `45`／`19` | `(0,0.5,0.5)`、`0.50`、`(90,45)` | `(250,45)` → `(0,137,137)` |
| Loop F60 | `0`／`3` | `(1,0,0)`、`0.25`、`(0,0)` | `(160,90)` → `(137,0,0)` |
| Loop F75 | `15`／`7` | `(0.5,0.5,0)`、`0.50`、`(30,15)` | `(190,75)` → `(137,137,0)` |
| Once F60、F75 | `60`／`23` | `(0,0,1)`、`0.25`、`(120,60)` | `(280,30)` → `(0,0,137)` |

属性比较容差 `1e-5`，非边缘像素每通道允许 `±1`。另检查 F14 仍取 `3`、下一帧 F15 切 `7`。`Animator.mscene.ron` 初态为 `Idle`，用 Loop Clip，`Idle → Alert` 只有 `has_exit_time=true`、`exit_time=0.5`。在 F29 仍属 `Idle`，F30 立即切到 `Alert` 的 tick `0`。`Alert` 只驱动槽 1，首键是 `19`。槽 2 归还作者白色、Alpha `1` 和位置 `(0,0)`。

### Editor 操作、Player 命令与检查

1. 通过 Project 挂接 Clip，绑定两个槽，编辑并撤销一次键，保存到临时副本后重开。确认 Clip、控制器、场景及 Sprite 引用 GUID，检查相邻刻度 `14/15` 都可作为独立键。重命名槽 2 实体再重开，绑定仍有效。为 Stop 复验，在已保存场景做一次可撤销的无渲染编辑，保留脏标记后选主播放器。
2. Scrub 到 tick `45` 暂停，记录预览像素、时间和作者字段。进入 Play，先采 F0，再用生产单步入口取表中固定帧。Pause 后调用多次编辑刷新，画面和时钟保持。验证移动后的 Image 新位置可命中、旧位置无命中。Stop 后核对选中项、作者值、Undo 栈及脏状态，恢复 tick `45` 的暂停预览。再 Play 可重复 F0 和 F15。用另一个定向夹具覆盖 `ImageFrame`、`TextRgb`、`TextOpacity` 和相同字段被两个播放器写入。检查透明度为 `0` 时命中沿用组件开关。
3. 重烘焙前取 `$project` 的图集命中截图和绑定记录，再将副本的图集 Padding `2→8` 并重新 `cook`。验证生成代际与至少一个键的图集页内像素区域变化，`(GUID,slice_id)`、Clip 和场景引用字节保持。重取 F15、F30 和 F60，对照主表像素与有效属性。单独移除生成页时，源图仍输出同值。单独从源 Sprite 侧车删除 ID `7`，Editor 从 F15 给出占位和诊断，Player 即使只捕获 F0 也启动失败。
4. 验证 `MissingTarget.mscene.ron` 将槽 2 序列化为 `Missing(9999)`，F15 的槽 1 仍出绿，槽 2 保留作者值，一次连续故障只打一条对应轨诊断。Editor 删除／撤销目标、移除／恢复组件并显式重绑，恢复时按当前 Tick 采样。旧动画用集成前冻结的 `.timeline.ron` 和 `.controller.ron`，至少核对 Position／Rotation／Scale 与原 Animator 条件／触发器，并从 Project 双击加载及导出往返，验证 Play／Stop 旧组件恢复。旧无动画 Canvas 用已有后台入口复验。

Player 命令从仓库根运行。Editor 验证器提供 `project`、`missing-slice/project` 两个隔离副本；`project` 的图集为已烘焙基线，`missing-slice` 保留原始 Clip 与失效的 Sprite 侧车。Capture 的日志应由实际属性写入及采样路径输出 `frame`、`clip_tick`、`state`、目标、属性值、`sprite_guid`、`slice_id`、图集代际／区域，足以核对表格及重烘焙。PNG 按下列命名。

```powershell
$run = Join-Path 'tmp/docs-artifacts/testing-batches/sprite-canvas-animation' ([guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Force -Path $run | Out-Null
function Invoke-CheckedNative {
    param([string]$Exe, [string[]]$Arguments)
    & $Exe @Arguments 2>&1
    if ($LASTEXITCODE -ne 0) { throw "$Exe exited with $LASTEXITCODE" }
}
Invoke-CheckedNative -Exe 'cargo' -Arguments @('build','--locked','--release','-p','me-cli','-p','me-editor','-p','me-player')
$cli = '.\target\release\me-cli.exe'
$editor = '.\target\release\me-editor.exe'
$player = '.\target\release\me-player.exe'
Get-FileHash -Algorithm SHA256 $cli, $editor, $player
Invoke-CheckedNative -Exe $editor -Arguments @('--nographics','--verify-animation-2d-editor',"$run/editor") |
    Tee-Object -FilePath "$run/editor.log"
$project = "$run/editor/project"
$sceneRoot = 'assets/sprite-canvas-animation/scenes'
function Capture-Animation {
    param([string]$Scene, [int]$Frame, [string]$Suffix = '')
    $name = "$Scene-f$Frame$Suffix"
    Invoke-CheckedNative -Exe $player -Arguments @('--project',$project,'--scene',"$sceneRoot/$Scene.mscene.ron",
        '--width','320','--height','180','--frames',"$Frame",'--headless-capture',"$run/$name.png") |
        Tee-Object -FilePath "$run/$name.log"
    if (-not (Test-Path -LiteralPath "$run/$name.png" -PathType Leaf)) { throw "Missing capture $name" }
}
foreach ($frame in 0,14,15,30,45,60,75) { Capture-Animation -Scene Loop -Frame $frame }
foreach ($frame in 60,75) { Capture-Animation -Scene Once -Frame $frame }
foreach ($frame in 29,30) { Capture-Animation -Scene Animator -Frame $frame }
Capture-Animation -Scene MissingTarget -Frame 15
$packRoot = "$project/assets/sprite-canvas-animation"
$atlas = "$packRoot/Animation.spriteatlas.ron"
$authored = @("$packRoot/Animations/Loop.anim2d.ron", "$packRoot/scenes/Loop.mscene.ron")
$before = (Get-FileHash -LiteralPath $authored).Hash -join ','
$old = Get-Content -LiteralPath $atlas -Raw -Encoding utf8
$repacked = $old -replace '\bpadding_px:\s*2\b', 'padding_px: 8'
if ($old -eq $repacked) { throw 'Unexpected atlas padding' }
Set-Content -LiteralPath $atlas -Encoding utf8NoBOM -Value $repacked
Invoke-CheckedNative -Exe $cli -Arguments @('cook',$project) | Tee-Object -FilePath "$run/repack.log"
if (((Get-FileHash -LiteralPath $authored).Hash -join ',') -ne $before) { throw 'Repack rewrote authored references' }
foreach ($frame in 15,30,60) { Capture-Animation -Scene Loop -Frame $frame -Suffix '-repacked' }
& $player --project "$run/editor/missing-slice/project" --scene "$sceneRoot/Loop.mscene.ron" `
    --width 320 --height 180 --frames 0 --headless-capture "$run/missing-slice.png" 2>&1 |
    Tee-Object -FilePath "$run/missing-slice.log"
$code = $LASTEXITCODE
if ($code -eq 0 -or (Test-Path -LiteralPath "$run/missing-slice.png")) { throw 'Expected missing slice startup failure' }
Invoke-CheckedNative -Exe $editor -Arguments @('--nographics','--verify-canvas-editor',"$run/legacy-canvas")
```

在实现候选记录实际固定子步数、Clip 键、读回的目标属性、真实绘制结果、失效码和退出码。测试通过要求双端在固定步对齐、重烘焙后命中正确切片、Stop 恢复和旧动画回归同时成立。 [现有 Player 参数](../../crates/me-player/src/args.rs) · [Canvas 回归命令](../../assets/canvas-2d-mvp/README.md) · [批次台账](../testing-batches.md)
