# 活动音频监听器与 Scene 音源空间范围反馈 UE 规范

- **文档路径**：`docs/designs/spatial-audio-authoring-ue.md`
- **关联任务**：`task_4491c867`（前置界面 UE 设计与实现后界面走查基准）
- **上游系统规格**：[spatial-audio-authoring.md](spatial-audio-authoring.md)（`task_b6ba0fd2`）
- **关联音频与界面基线**：[audio-streaming.md](audio-streaming.md) · [audio-streaming-ue.md](audio-streaming-ue.md) · [audio-mixer-snapshots.md](audio-mixer-snapshots.md) · [audio-mixer-snapshots-ue.md](audio-mixer-snapshots-ue.md) · [prefab-instance-overrides-ue.md](prefab-instance-overrides-ue.md)
- **源码衔接锚点**：[inspector_components.rs](../../crates/me-editor/src/inspector_components.rs) · [inspector_actions.rs](../../crates/me-editor/src/inspector_actions.rs) · [menus.rs](../../crates/me-editor/src/menus.rs) · [context_menus.rs](../../crates/me-editor/src/context_menus.rs) · [viewport_tabs.rs](../../crates/me-editor/src/viewport_tabs.rs) · [lib.rs](../../crates/me-audio/src/lib.rs) · [check-arch.py](../../scripts/check-arch.py) · [check-frost-asset-meta.py](../../scripts/check-frost-asset-meta.py)
- **写作准则**：ASD-STE100（主动语态、单句单一规则、受控术语唯一、零歧义）

---

## 0. 模块切分、视觉令牌与视口／相机隔离铁律

### 0.1 架构预算与高水位文件保护边界

所有新增与修改代码必须通过 `python scripts/check-arch.py` 检查（退出码 `0`，新增软上限告警 `0`）。高水位文件 `asset_import.rs`（`970` 行）、`controls.rs`（`999` 行）、`scene_ops.rs`（`803` 行）、`transaction.rs`（`803` 行）、`panels.rs`（`623` 行）、`state.rs`（`639` 行）与 `control_actions.rs`（`631` 行）禁止内联空间音频界面与手柄逻辑（仅保留上游规格 §1.2.1 要求的 `AudioListener::default()` 字面量迁移与 `1..3` 行委托调用）。编辑器侧职责按表 0-1 拆分：

| 模块路径 | 行数预算 | 核心职责边界 |
| :--- | :---: | :--- |
| `crates/me-editor/src/inspector_audio.rs`（新增） | `<= 380` 行 | 沿用 `Fold_Audio` 与 `Fold_AudioLst` 既有入口，渲染 `AudioListener.enabled`、两级监听器仲裁状态卡、`AudioSource` 3D 距离衰减字段、衰减曲线微图、无监听器恢复横幅及 `< 260 px` 极窄栏堆叠布局。 |
| `crates/me-editor/src/inspector_audio_actions.rs`（新增） | `<= 340` 行 | 处理创建／挂载防重、`min_distance` 与 `max_distance` 双向联动校验、滑条与 Scene 半径手柄单事务合并、多监听器一键消解与无监听器一键挂载恢复。 |
| `crates/me-editor/src/audio_scene_gizmos.rs`（新增） | `<= 280` 行 | 在 `Scene` 视口（`view_id = 0`）绘制 `d_min / d_max` 衰减范围球／圆环、半径拖拽手柄、活动监听器右耳向坐标架及音源—监听器连线读数胶囊。 |
| `crates/me-editor/src/headless_spatial_audio.rs`（新增） | `<= 380` 行 | 承载 `--nographics --verify-spatial-audio <report_path>`，校验挂载撤销、字段联动、`200 px` 窄栏盒模型、`L-SEL-01..10` 仲裁反馈与 `SP-01..06` 双端采样真值。 |
| `inspector_components.rs` / `inspector_actions.rs` / `menus.rs` / `context_menus.rs` | 各 `<= 560` 行 | 薄委托转发至 `inspector_audio` 与 `inspector_audio_actions`。 |

### 0.2 空间音频界面与 Scene Gizmo 视觉令牌表

| 视觉元素 | 令牌／色值 | 几何与样式约束 |
| :--- | :--- | :--- |
| **音频组件图标与主强调色** | `AudioSource`：`ic::MUSIC`；`AudioListener`：`ic::BELL`；着色 `pk::IC_AUDIO`（`#F5A524`） | 沿用 `Fold_Audio`、`CompMenu_AudioSrc`、`Fold_AudioLst`、`CompMenu_AudioLst` 既有 ID。 |
| **活动监听器胜出徽标** | Tier 0 主胜出：`pk::OK`（`#2FBF71`）<br/>Tier 1 待命相机回退胜出：`pk::INFO`（`#5AA9FF`） | 字号 `11.0 px` `FontKind::SansSemibold`，搭配 `FontKind::Mono` 展示世界坐标与右向量。 |
| **待命副相机／冲突／无听者徽标** | Tier 1 正常待命：`pk::MUTED`（`#8B8B8B`）<br/>同层多听者冲突／无听者回退：`pk::WARN`（`#F5A524`） | 冲突与无听者横幅带 `1.0 px` 琥珀描边与低透明底色 `[0.24, 0.18, 0.08, 1.0]`。 |
| **Scene 内圈 `Min Distance` 线框** | 亮琥珀实线 `[0.96, 0.65, 0.14, 0.90]`（`#F5A524E6`） | 3D 模式下为 `XY / XZ / YZ` 三正交大圆（每环 `48` 段），2D 模式下为 `XY` 圆环；线宽 `1.5 px`，`corner_radius: 0.0`。 |
| **Scene 外圈 `Max Distance` 线框** | 半透明琥珀线 `[0.96, 0.65, 0.14, 0.42]`（`#F5A5246B`） | 同上正交圆环，线宽 `1.0 px`，`corner_radius: 0.0`；拖拽半径手柄时高亮为 `pk::PINK`（`#F0507A`）。 |
| **Scene 半径拖拽手柄** | 默认 `pk::IC_AUDIO` 填充 + `pk::HI` 描边；悬停／拖拽 `pk::PINK` | `8.0 × 8.0 px` 屏幕空间方形热区（命中检测半径 `10.0 px`），`corner_radius: 0.0`。 |
| **Scene 音源—听者连线与胶囊** | 范围内 `pk::OK`（`#2FBF71BF`）；`d >= d_max` 静音保活 `pk::MUTED`；`FallbackOrigin` `pk::WARN` | `1.0 px` 细线段（`corner_radius: 0.0`）连接音源中心与生效听者位置，中点附只读读数胶囊。 |
| **Scene 活动听者右耳向坐标架** | 前向 `-Z` 视线 `pk::IC_CANVAS`（`#38BDF8`）；右耳向 `+X` 轴 `pk::AXIS_X`（`#E5484D`） | 世界长度自适应屏幕 `36.0 px`，直观指示 `pan = +1.0`（右耳）与 `pan = -1.0`（左耳）正方向。 |

### 0.3 自绘 UI、相机隔离与视口纯净三条强制铁律

1. **装饰子节点 `"::"` 冒泡与细几何 `corner_radius: 0.0` 铁律**：所有按钮、拾取框、滑条、衰减微图内部子节点 ID 必须带 `"::"`；所有 `<= 4.0 px` 细线、衰减曲线段、距离游标竖线与 `8 × 8 px` 手柄必须显式设置 `corner_radius: 0.0`。
2. **`Scene View` 漫游相机物理隔离铁律**：编辑器 `EditorState::scene_camera_pose()` 仅用于 `Scene` 视口画面渲染。无论是编辑态 `AudioSpatialReadout` 预演还是 Play 态实时混音，系统**严禁**将 `Scene` 漫游相机坐标混入 `ActiveAudioListenerState`（Play 模式下切到 `Scene` 页签自由平移旋转观察时，左右耳声像与衰减距离严格保持由场景内胜出 `AudioListener` 决定）。
3. **默认 `Game` 视口与 `me-player` 绝对纯净铁律**：`AudioSource` 距离球／圆环、半径手柄与听者朝向架仅在 `Scene` 视口（`view_id = 0` 且 `state.show_gizmos == true`）渲染；默认状态下（`game_show_gizmos == false`）**严禁写入 `Game` 视口（`view_id = 2`）或 `me-player` 渲染目标**。

---

## 1. 监听器与音源创建、挂载入口及单次撤销规范

### 1.1 沿用既有创建与挂载入口全表

完整沿用编辑器既有菜单路径与固定 Action ID；当 `state.is_playing == true` 时，创建与组件挂载菜单项统一置灰并提示 `"Read-only while playing"`：

| 入口位置 | 菜单文案与图标 | 固定 Action ID | 前置守卫、默认字段与相机协同契约 |
| :--- | :--- | :--- | :--- |
| `GameObject > Audio > Audio Source`<br/>`Hierarchy 右键 > Audio > Audio Source` | `Audio Source`<br/>(`ic::MUSIC`, `pk::IC_AUDIO`) | `CreateAudioBtn` | • 编辑态可用。若当前选中未锁定父实体则挂为其子项，否则创建为根实体（置于当前视图焦点或原点）。<br/>• 在**唯一 `1` 笔** `"Create Audio Source"` `TransactionBatch` 内原子创建实体并挂载作者态 `SerializedAudioSource`：`clip = None`, `bus = Sfx`, `volume = 1.0`, `pitch = 1.0`, `looping = false`, `loop_region = None`, `priority = 128`, `play_on_awake = true`, `spatial = true`, `min_distance = 1.0`, `max_distance = 40.0`。 |
| `GameObject > Audio > Audio Listener`<br/>`Hierarchy 右键 > Audio > Audio Listener` | `Audio Listener`<br/>(`ic::BELL`, `pk::IC_AUDIO`) | `CreateAudioListenerBtn` | • 编辑态可用。在**唯一 `1` 笔** `"Create Audio Listener"` `TransactionBatch` 内原子创建实体并挂载 `AudioListener { enabled: true }`。<br/>• 若场景中已存在其他 Tier 0 活动监听器，允许创建并在 Inspector 立即展示多听者冲突仲裁与一键切换动作（不弹窗阻断）。 |
| `Component > Audio > Audio Source`<br/>`+ Add Component > Audio > Audio Source` | `Audio Source` | `AddComp_AudioSrc` | • 未选中实体置灰 `"Select a GameObject first"`；已挂载 `AudioSource` 置灰 `"Already added"`（单实体最多 `1` 个）。<br/>• 点击提交 `1` 笔 `"Add Audio Source"` 事务（`AudioComponentEdit::Source(Some(..))`），自动展开 `Fold_Audio`。 |
| `Component > Audio > Audio Listener`<br/>`+ Add Component > Audio > Audio Listener` | `Audio Listener` | `AddComp_AudioLst` | • 未选中实体置灰 `"Select a GameObject first"`；已挂载 `AudioListener` 置灰 `"Already added"`（单实体最多 `1` 个）。<br/>• 允许与 `Camera3D`、`AudioSource`、刚体或任意脚本组件同实体并存；点击提交 `1` 笔 `"Add Audio Listener"` 事务（`AudioComponentEdit::Listener(Some(AudioListener::default()))`），自动展开 `Fold_AudioLst`。 |
| 新建默认场景 vs 菜单新建副相机 | `MainCamera` vs `CreateCameraBtn` / `CreateCamera2DBtn` | — | • 新建默认 3D／2D 场景的主相机 `MainCamera`（`Camera3D { active: true }`）默认挂载 `AudioListener { enabled: true }`。<br/>• 通过 `GameObject > Camera` 新建辅助相机（`Camera3D { active: false }`）时**不自动挂载 `AudioListener`**，杜绝创建副相机即引发多听者冗余。 |

### 1.2 组件菜单（`CompMenu_AudioSrc` / `CompMenu_AudioLst`）与单步撤销

1. **`CompMenu_AudioSrc`（`AudioSource` 右上角 `[⋮]`）**：
   - `Reset`（`ResetComp_AudioSrc`）：恢复作者默认参数（保留或重置为 `clip = None, volume = 1.0, pitch = 1.0, looping = false, play_on_awake = true, spatial = true, min_distance = 1.0, max_distance = 40.0`），提交 `1` 笔事务；
   - `Copy Component` / `Paste Component Values`：复制粘贴作者态 `SerializedAudioSource`（粘贴记 `1` 笔事务，过滤瞬态 `play_requested`）；
   - `Remove Component`（`RemoveComp_AudioSrc`）：若当前正在试听或播放该音源，同栈停止语音释放句柄，并提交 `1` 笔 `AudioComponentEdit::Source(None)` 事务。
2. **`CompMenu_AudioLst`（`AudioListener` 右上角 `[⋮]`）**：
   - `Reset`（`ResetComp_AudioLst`）：当 `enabled == false` 时可用，恢复 `AudioListener { enabled: true }` 并提交 `1` 笔事务；
   - `Remove Component`（`RemoveComp_AudioLst`）：提交 `1` 笔 `AudioComponentEdit::Listener(None)` 事务，同帧重新选举下一顺位监听器（无候选时切入 `FallbackOrigin`）；按 `1` 次 `Ctrl+Z` 立即原位恢复监听器并重新接管拾音。

---

## 2. `AudioSource` 空间衰减字段布局、双向联动校验与窄栏规范

### 2.1 `Fold_Audio` 宽栏与 `< 260 px` 极窄栏线框

沿用 `Fold_Audio` 面板，在基础播控属性下方聚焦呈现 `3D Spatial` 开关、双向联动距离框、线性逆距离衰减微图与实时空间读数：

```text
【常规宽栏（iw >= 260 px）· 3D Spatial 开启态】
▾ ♪ Audio Source (Fold_Audio)                                           ⋮
  Audio Clip              [ ♪ sfx_beacon_tone.wav       ▾ ] [⌖] [✕]
  Output Bus              [ Sfx (Default)               ▾ ]
  [✓] Play On Awake       [✓] Loop
  Volume                  [━━━━━━━━━━●━━━━━━━━━━] [ 1.00 ] ( 0.0 dB)
  Pitch                   [━━━━━●━━━━━━━━━━━━━━━] [ 1.00 ]
  ──────────────────────────────────────────────────────────────────────
  [✓] 3D Spatial                                    (AudioSpatialToggle)
  Min Distance (u)        [ 2.00                          ] (AudioEdit_MinDist)
  Max Distance (u)        [ 22.00                         ] (AudioEdit_MaxDist)
  Attenuation Curve       ┌──────┐ 1.0                      (AudioAttenCurveBox)
                          │      ╲   ● d = 6.00 u (G = 0.80)
                          └───────╲──────┘ 0.0
                          0      2.0    22.0 u
  Spatial Readout         Listener: 'Cam_West' (#10 · Tier 0)
                          Dist 4.00 u · Gain 0.90 (-0.9 dB) · Pan +1.00 (R)
  ──────────────────────────────────────────────────────────────────────
  Edit Audition (Non-Dirty)                         [ ] Preview 3D
  [ ▶ Play ] [ ■ Stop ]   00:00.000 / 00:00.200

【常规宽栏 · 3D Spatial 关闭态（spatial == false，如 Emitter_UiFlat）】
  [ ] 3D Spatial
  ℹ 2D Non-Spatial · Bypass distance & listener · Gain 0.80 · Pan 0.00 (C)

【极限窄栏（200 <= iw < 260 px，如 880×640 下 200 px Inspector）】
▾ ♪ Audio Source                                                        ⋮
  Audio Clip                     [⌖] [✕]
  [ ♪ sfx_beacon_tone.wav            ▾ ]
  Output Bus
  [ Sfx (Default)                    ▾ ]
  [✓] Play On Awake
  [✓] Loop
  Volume                        [ 1.00 ]
  [━━━━━━━━━━●━━━━━━━━━━━━━━━]
  Pitch                         [ 1.00 ]
  [━━━━━●━━━━━━━━━━━━━━━━━━━━]
  ──────────────────────────────
  [✓] 3D Spatial
  Min Distance (u)              [ 2.00 ]   <-- 输入框宽 >= 68 px，零裁切
  Max Distance (u)             [ 22.00 ]
  ┌─────╲───────────┐ d=6.0u G=0.80
  Listener: 'Cam_West' (#10)
  Dist 4.0u · Gain 0.90 · Pan +1.00
  ──────────────────────────────
  [▶] [■]  [ ] 3D     00:00.0 / 00:00.2
```

### 2.2 空间衰减字段校验、双向联动与脏档消毒矩阵

| 字段／组件区域 | 固定 Widget ID | 默认值与合法域 | 校验联动、异常拦截与单事务 `Undo` 规则 |
| :--- | :--- | :--- | :--- |
| **`3D Spatial` 开关** | `AudioSpatialToggle` | `true` | • 取消勾选时隐藏 `Min / Max Distance` 与衰减微图，**内存与存档无损保留原 `min_distance`、`max_distance` 数值**（重新勾选立即恢复）；运行态固定输出 `(gain_eff = volume, pan_eff = 0.0)`。<br/>• 每次点击提交 `1` 笔事务。 |
| **`Min Distance (u)`** | `AudioEdit_MinDist` | 默认 `1.00`<br/>`[0.01, 100_000.00]` | • 输入非数字／`NaN`／`Inf`：编辑期实时描红框 `pk::ERR`（`#F04D58`）；按 `Enter` 保持焦点并提示 `"Enter a finite distance >= 0.01"`；按 `Esc` 或失焦回退原值且 **`0` 事务**。<br/>• 输入有限数值 `v`：先钳制 `min_d = v.clamp(0.01, 100_000.0)`；**若 `min_d > current_max - 0.01`，在同一笔 `TransactionBatch` 内同步将 `max_distance` 推高至 `min_d + 0.01`**！按 `1` 次 `Ctrl+Z` 同时还原修改前的 `min_distance` 与原 `max_distance`。 |
| **`Max Distance (u)`** | `AudioEdit_MaxDist` | 默认 `40.00`<br/>`[min + 0.01, 100_000.01]` | • 非数字／非有限值拦截规则同上。<br/>• 输入有限数值 `v`：下限锁定为 `min_distance + 0.01`（若用户输入 `v <= min_distance`，提交时钳制为 `min_distance + 0.01` 并在下方柔和提示 `"Clamped to Min Distance + 0.01"`，保持 `min_distance` 不变），记 `1` 笔事务。 |
| **手写 RON 脏范围提示** | `AudioInvalidRangeBanner`<br/>`AudioFixRangeBtn` | 触发条件：存档载入 `min <= 0.0` 或 `max <= min` | • 严格遵守系统规格 §1.2.3：加载含逆序距离（如 `min: 15.0, max: 5.0`）的 `.mscene.ron` 时**不报错中断、不自动置位 `scene_dirty`**。<br/>• 面板展示琥珀提示 `"⚠ Authored range [15.00, 5.00] is invalid; runtime sanitizes to [15.00, 15.01]"` 并提供 **`[Normalize Range]`**（`AudioFixRangeBtn`，点击记 `1` 笔事务写回合法范围）。运行态按实体 ID 去重仅记录 `1` 次 `InvalidDistanceRange`。 |
| **衰减微图与实时读数** | `AudioAttenCurveBox`<br/>`AudioSpatialReadout` | 只读实时遥测 | • 微图高 `36 px`，绘制 `[0, d_min]` 水平满增益段、`(d_min, d_max)` 线性斜坡段与 `[d_max, 1.25 * d_max]` 零底线，并以 `2 px` 竖线标出当前听者距离 $d$。<br/>• 当 $d \ge d_{\max}$ 时，读数明确显示 `"Dist 35.00 u >= Max · Gain 0.00 (-80 dB · Muted, Voice Kept Playing)"`，直观印证远界不断流契约。<br/>• **2D 正交相机 Z 偏移提示（`Audio2DZOffsetHint`）**：当 `state.scene_is_2d == true` 且胜出听者位于正交相机（`|\Delta z| >= 1.0`）导致平面重合点仍存在固定 Z 底距时，次行显示柔和说明 `"ℹ Active listener has ΔZ = 10.0 u; attach listener at Z = 0 for full ±1.0 pan"`。 |

---

## 3. 活动监听器选择反馈、无监听器回退与冲突恢复规范

### 3.1 `Fold_AudioLst` 展开布局与两级全序状态反馈（映射 `L-SEL-01`..`L-SEL-10`）

将 [inspector_components.rs](../../crates/me-editor/src/inspector_components.rs) 中原恒折叠的 `Fold_AudioLst` 升级为默认展开的可交互面板（折叠位 `!state.fold_audio_listener`），首行固定提供 `Enabled` 复选框（`AudioLstEnabledToggle`），下方实时渲染 `resolve_active_listener` 的六态仲裁卡片：

```text
【状态 A：唯一活动监听器胜出（L-SEL-01 / L-SEL-02 Cam_A / L-SEL-03 Cam_B / L-SEL-05 PlayerEar）】
▾ 🔔 Audio Listener (Fold_AudioLst)                                     ⋮
  Enabled                 [✓]                         (AudioLstEnabledToggle)
  ┌─ ● Active Spatial Listener (Tier 0 · Primary) ────────────────────┐
  │ Pos    (-10.00,  0.00,  0.00)   Right (+1.00,  0.00,  0.00)       │
  │ Host   Active Camera3D · 1 standby camera listener ready          │
  └───────────────────────────────────────────────────────────────────┘

【状态 B：挂载于待命副相机，零告警正常候补（L-SEL-02 Cam_B / L-SEL-03 Cam_A）】
▾ 🔔 Audio Listener (Fold_AudioLst)                                     ⋮
  Enabled                 [✓]
  ┌─ ◐ Standby on Inactive Camera (Tier 1 · No Conflict) ─────────────┐
  │ Active listener is 'Cam_West' (#10).                              │
  │ Automatically takes over when this Camera3D becomes active.       │
  │ [ Select Active Listener ('Cam_West') ]                           │
  └───────────────────────────────────────────────────────────────────┘

【状态 C：同层级多活动监听器冲突 — 当前为被遮蔽者（L-SEL-04 Cam_B / L-SEL-07 MainCamera）】
▾ 🔔 Audio Listener (Fold_AudioLst)                                     ⋮
  Enabled                 [✓]
  ┌─ ⚠ Shadowed Duplicate Listener (Tier 0 Conflict · 2 Active) ──────┐
  │ 'BoomMic' (#5, order 0) wins over this entity (order 2).          │
  │ [ Select 'BoomMic' ]          [ Make Primary (Disable Others) ]   │
  │ [ Disable This Listener ]     [ Remove Component ]                │
  └───────────────────────────────────────────────────────────────────┘
```

六种场景拓扑状态与恢复动作精确对应表：

| 仲裁状态 | 对应规格真值用例 | 状态卡徽标与说明文案 | 内置一键恢复按钮（编辑态各记 `1` 笔事务） |
| :--- | :---: | :--- | :--- |
| **1. Tier 0 唯一胜出** | `L-SEL-01`、`L-SEL-02`（主）、`L-SEL-03`（切镜后）、`L-SEL-05`、`L-SEL-06` | 绿标 `pk::OK` `"● Active Spatial Listener (Tier 0 · Primary)"`；等宽显示实时 `Pos` 与归一化 `Right`（退化零缩放时注 `"Right fallback +X"`）。 | 若场景同时存在 Tier 1 待命副相机，显示无告警说明 `"<M> standby camera listener(s) ready"`。 |
| **2. Tier 1 后备胜出**（无 Tier 0 候选，唯一待命相机接管） | `L-SEL-08`（单候选特例） | 蓝标 `pk::INFO` `"● Active Spatial Listener (Tier 1 · Standby Camera Fallback)"`，说明当前无活动相机或独立听者，由该副相机兜底拾音。 | 若同实体含未激活 `Camera3D`，提供 `[Activate This Camera]`（`AudioLstActivateCamBtn`）。 |
| **3. Tier 1 正常待命**（同实体 `Camera3D.active == false` 且存在 Tier 0 胜出者） | `L-SEL-02`（`Cam_B`）、`L-SEL-03`（`Cam_A`） | 柔和灰／蓝标 `"◐ Standby on Inactive Camera (Tier 1)"`。**严禁显示冲突警告或打印 Console `WARN`**，明确提示切镜激活该相机时将自动零中断接管。 | `[Select Active Listener]`（`AudioLstSelectWinnerBtn`，选中当前 Tier 0 胜出实体）。 |
| **4. 同层多听者冲突 — 当前为胜出者** | `L-SEL-04`（`Cam_A`）、`L-SEL-07`（`BoomMic`）、`L-SEL-08`（`Cam_A`）、`L-SEL-09`（`Lst_1`） | 琥珀标 `pk::WARN` `"⚠ Active Winner (1 of K in Tier <0\|1> · Duplicates muted)"`，列出其余同层冲突实体名称与层级序；Console 按冲突集合去重仅输出 **`1` 条** `MultipleActiveListeners`。 | • `[Select Next Duplicate]`（`AudioLstSelectConflictBtn`）<br/>• **`[Disable Other Listeners]`**（`AudioLstDisableOthersBtn`，同一笔 `TransactionBatch` 将其余 `K-1` 个同层冲突听者的 `enabled` 设为 `false`，单次 `Ctrl+Z` 全数还原）。 |
| **5. 同层多听者冲突 — 当前为被遮蔽者** | `L-SEL-04`（`Cam_B`）、`L-SEL-07`（`MainCamera`）、`L-SEL-08`（`Cam_B`）、`L-SEL-09`（`Lst_2`） | 琥珀标 `pk::WARN` `"⚠ Shadowed — '<WinnerName>' (#id) wins by Hierarchy Order"`。 | • `[Select Active Listener]`（`AudioLstSelectWinnerBtn`）<br/>• **`[Make Primary (Disable Others)]`**（`AudioLstMakeOnlyActiveBtn`，单笔事务禁用同层其余冲突听者，使本实体立即胜出）<br/>• `[Disable This Listener]`（`AudioLstDisableSelfBtn`） / `[Remove Component]`（`AudioLstRemoveSelfBtn`）。 |
| **6. 已禁用或层级失活** | `L-SEL-05`（`MainCamera` 禁听者）、`L-SEL-06`（`Rig_Off` 子项）、`L-SEL-10` | • `!listener.enabled`：灰标 `"○ Listener Disabled"`（同实体 `Camera3D` 画面渲染不受任何影响）。<br/>• `!SceneHierarchy::is_active(e)`：灰标 `"○ Inactive in Hierarchy"`。<br/>• 若此时全场景无其他有效听者，追加琥珀提示 `"Scene falls back to Origin (0, 0, 0), Right +X"`。 | `!listener.enabled` 时勾选 `Enabled` 即刻恢复竞选；层级失活时提供 `[Select Inactive Ancestor]`。 |

### 3.2 无监听器场景回退与 `Fold_Audio` 一键恢复（映射 `L-SEL-10` / `SP-05b..c`）

当场景有效 `AudioListener` 数量为 `0`（例如打开未挂听者的 `v2..v19` 旧场景、禁用或删除了最后一个听者）且用户选中启用了 `3D Spatial` 的 `AudioSource` 时，`Fold_Audio` 在 `Spatial Readout` 处展示琥珀回退与恢复卡 `AudioNoListenerBanner`：

```text
┌─ ⚠ No Active AudioListener · Using Fallback Origin (0, 0, 0), Right +X ─┐
│ Active voices keep playing without interruption around world origin.    │
│ [ Attach Listener to 'MainCamera' ]      [ Create Audio Listener ]      │
└─────────────────────────────────────────────────────────────────────────┘
```

1. **零私自污染旧档原则**：打开无监听器的历史场景时，仅显示上述只读提示并以 `(0, 0, 0), +X` 预演，**严禁**后台自动向相机插入组件污染 `scene_dirty`；Play 态存在在播空间音源时仅输出 **1 次**去重 `NoActiveListener` 告警。
2. **上下文智能恢复按钮**（编辑态点击均生成唯一 **`1` 笔** `TransactionBatch`）：
   - 若场景存在激活 `Camera3D` 且该相机未挂 `AudioListener`：首要按钮显示 **`[Attach Listener to '<CamName>']`**（`AudioFixAttachToCamBtn`），一键向活动相机挂载 `AudioListener { enabled: true }`；
   - 若场景存在 `enabled == false` 的既有 `AudioListener`（如 `SpatialArena` 中的 `BoomMic_Center`）：提供 **`[Enable '<LstName>']`**（`AudioFixEnableExistingLstBtn`）；
   - 常驻兜底按钮：**`[Create Audio Listener]`**（`CreateAudioListenerBtn`），新建独立监听器实体。
   - 一旦通过任一按钮（或 Play 期动态创建／`Ctrl+Z` 恢复）产生合法监听器，`ActiveAudioListenerState` **当帧**立即接管拾音并自动收起该警告卡。

---

## 4. Scene 音源范围预览、半径手柄与单步撤销规范

### 4.1 `Scene` 视口（3D 与 2D）空间范围与听者可视化规则

仅当 `view_id == 0` 且 `state.show_gizmos == true` 时，由 `audio_scene_gizmos::draw` 叠加渲染：

1. **未选中态轻量标示**：
   - 所有激活实体的 `AudioSource` 在世界坐标处渲染 `14 px` `ic::MUSIC` 图标（`pk::IC_AUDIO`，点击选中该实体），**不绘制**球体线框以免多音源场景视线杂乱；
   - 当前唯一胜出的活动 `AudioListener` 渲染 `ic::BELL` 图标及短轴向指示（`+X` 红耳向与 `-Z` 蓝前向，直观反映偏航旋转声像方向）。
2. **选中 `AudioSource`（`spatial == true`）完整范围反馈**：
   - **内圈 `Min Distance`（满增益平台界 $d_{\min}$）**：以音源世界位置 `p_src` 为球心、净化后 `d_min` 为半径，3D 视口绘制 `XY / XZ / YZ` 三正交亮琥珀实线圆环（`1.5 px`, `#F5A524E6`），`Scene · 2D` 视口绘制 `XY` 圆环。
   - **外圈 `Max Distance`（静音截止界 $d_{\max}$）**：以 `p_src` 为球心、净化后 `d_max` 为半径，绘制半透明琥珀外环（`1.0 px`, `#F5A5246B`）。
   - **音源—生效听者实时连线与胶囊（`SceneAudioLinkLine`）**：从 `p_src` 向当前生效听者位置 `p_lst`（若处于无听者回退则指向世界原点 `(0, 0, 0)` 并在原点绘制琥珀虚线耳标）连一条 `1.0 px` 直线，中点显示不挡点击的紧凑胶囊 `"d = 6.00u · G = 0.80 · Pan = -1.00"`（当 $d \ge d_{\max}$ 时胶囊变灰显示 `"d = 35.0u · Muted (Playing)"`）。
   - 当 `spatial == false` 时，隐藏双圈与连线，仅保留中心音源图标。

### 4.2 Scene 半径手柄交互与拖拽单事务合并

在编辑态（`!state.is_playing`）选中 `spatial == true` 的 `AudioSource` 时，在内圈 `d_min` 与外圈 `d_max` 的水平／相机切平面四象限端点各放置 `4` 枚 `8 × 8 px` 方形拖拽手柄（`SceneAudioMinHandle_{0..3}`、`SceneAudioMaxHandle_{0..3}`）：

| 交互阶段 | 实时行为与耦合约束 | `TransactionLog` 与 `scene_dirty` 契约 |
| :--- | :--- | :--- |
| **`PointerDown` 按下手柄** | 捕获半径拖拽会话 `AudioRadiusDragSession`，快照当前 `SerializedAudioSource` 为 `before`。 | `0` 入栈，`scene_dirty` 不变。 |
| **`PointerMove` 连续拖拽** | 将鼠标射线投影至过球心切平面求新半径 `r`（按住 **`Shift`** 按 `0.5 u` 步进吸附）：<br/>• 拖内圈手柄：`min_d = r.clamp(0.01, 100_000.0)`，若 `min_d > max_d - 0.01` 实时同步外推 `max_d = min_d + 0.01`；<br/>• 拖外圈手柄：`max_d = r.clamp(min_d + 0.01, 100_000.01)`。<br/>Inspector 数值框、衰减微图与编辑试听（若开启 `Preview 3D`）**`0` 帧延迟**同步刷新。 | **`0` 入栈**（严禁每移动帧压栈），不提前改写 `scene_dirty`。 |
| **中途取消（`Esc` / 失焦 / 进 `Play`）** | 拖拽中途按下 **`Escape`**、窗口失焦或点击 `Play` 时，立即将 `before` 写回 `World` 并释放捕获。 | **`0` 笔新增事务**，`scene_dirty` 保持拖拽前原值。 |
| **`PointerUp` 松开左键** | 若末态 `(min_distance, max_distance)` 相对 `before` 发生变化，先还原 `before` 再提交**唯一 `1` 笔 `TransactionBatch`**（标签 `"Edit Audio Source Distance"`）。 | 精确新增 **`1` 笔事务**；单次 `Ctrl+Z` 一步退回拖拽前双半径（含被内圈外推前的原 `max_distance`），单次 `Ctrl+Y` 一步重做。 |

---

## 5. 映射 `L-SEL-01..10` 与 `SP-01..06` 的可复现走查及验收清单

以下走查步骤直接绑定上游规格 [spatial-audio-authoring.md](spatial-audio-authoring.md) §2.2 与 §4.1–§4.4 的原创夹具 `assets/spatial-audio-mvp/scenes/SpatialArena.mscene.ron` 及整周期基准音 `assets/spatial-audio-mvp/audio/sfx_beacon_tone.wav`（`48_000 Hz, 1 ch, 16-bit, 9,600 frames = 0.200 s, 750 Hz`，正峰值 `0.500000`，周期 `RMS = 0.353552`；采样测量窗口取每 `800` 帧步的收敛尾部 `frames[512..768)`，误差容限 `<= 1.5e-3`）。

### 5.1 七步可复现界面与采样对账走查规程

#### 步骤 1 — 挂载防重、距离联动校验、`200 px` 窄栏与 Scene 手柄单步撤销走查
1. 打开 `SpatialArena.mscene.ron`（编辑态，干净场景 `scene_dirty == false`）。选中 `#100 Emitter_Beacon`（`min = 2.0, max = 22.0`），打开 `Component > Audio`：确认 `Audio Source`（`AddComp_AudioSrc`）置灰并提示 `"Already added"`。
2. **双向联动与单步撤销**：在 `AudioEdit_MinDist` 输入 `25.0` 按 `Enter`：核验 `Min Distance` 变为 `25.00` 且 `Max Distance` 同事务自动推高为 **`25.01`**；按 **`1` 次 `Ctrl+Z`**，核验两者同时一步恢复为 `(2.00, 22.00)`。输入 `"abc"` 验证描红框拦截，按 `Esc` 回退 `2.00` 且 `0` 事务。
3. **Scene 半径手柄与 `Esc` 取消**：在 `Scene` 视口（`show_gizmos = true`）拖拽 `Emitter_Beacon` 外圈手柄从 `22.0 -> 30.0`，松手前按 `Esc` 验证弹回 `22.0` 且 `scene_dirty == false`；再次拖至 `30.0` 松手，验证撤销栈精确仅增 `1` 笔，按 `Ctrl+Z` 恢复 `22.0`。
4. **`200 px` 极窄栏**：在 `880×640` 窗口下将右侧 Inspector 收窄至 `200 px`：核验 `Fold_Audio` 与 `Fold_AudioLst` 所有组合行纵向堆叠，输入框宽 `>= 64 px`、可交互节点 `>= 20×20 px`，零裁切、零交叠。

#### 步骤 2 — 映射 `L-SEL-01..09`：两级监听器选择反馈与冲突一键消解走查
1. **主／副相机待命零误报（`L-SEL-01 / 02 / 03`）**：
   - 初始选中 `#10 Cam_West`（`Camera3D.active = true, Lst.enabled = true`）：`Fold_AudioLst` 显示绿标 `Active Spatial Listener (Tier 0 · Primary)`；选中 `#20 Cam_East`（`Camera3D.active = false, Lst.enabled = true`）：显示 `Standby on Inactive Camera (Tier 1)`，**Console `0` 条冲突告警**。
   - 切换 `Cam_West.active = false, Cam_East.active = true`（`L-SEL-03`）：核验 `Cam_East` 立即变为绿标 Tier 0 胜出，`Cam_West` 退入 Tier 1 待命，全程 `0` 告警。还原初始状态。
2. **同层冲突与一键恢复（`L-SEL-04 / 07 / 08 / 09`）**：
   - 保持 `Cam_West.active = true`，同时勾选 `#30 BoomMic_Center`（无相机，`order = 2`）的 `Enabled = true`（或将 `Cam_East.active` 也设为 `true` 复现 `L-SEL-04`）：核验 Console 精确仅打印 **`1` 条**去重 `MultipleActiveListeners`；靠前胜出者显示 `Active Winner`，靠后被遮蔽者显示 `Shadowed` 并指明胜出者名称。
   - 在被遮蔽者面板点击 **`[Make Primary (Disable Others)]`**（`AudioLstMakeOnlyActiveBtn`）：核验单事务禁用其余同层冲突听者，本实体立即转绿胜出且警告消失；按 **`1` 次 `Ctrl+Z`** 完整还原冲突前状态。
3. **独立拾音与层级失活剔除（`L-SEL-05 / 06`）**：
   - 取消勾选 `Cam_West` 的 `AudioLstEnabledToggle` 并勾选 `BoomMic_Center`（`L-SEL-05`）：核验 `Game` 画面仍由 `Cam_West` 正常渲染，而 `Active Spatial Listener` 无告警切换至 `BoomMic_Center (0, 0, 5)`；若禁用监听器父节点 `SceneActive(false)`（`L-SEL-06`），自动连带剔除并由后备听者接管。

#### 步骤 3 — 映射 `SP-01` & `SP-02`：空间五向平移、重合死区与听者偏航旋转采样走查
1. 固定活动听者于原点 `(0, 0, 0), Right = (+1, 0, 0)`，进入 Play（兼顾对照 `Scene` 漫游相机任意转动绝不影响读数）：
   - **`SP-01a..f` 平移**：将 `Emitter_Beacon`（`min=2, max=22, vol=1`）依次移至极左 `(-6,0,0)`、左前 `(-3,0,-4)`、正前 `(0,0,-5)`、右前 `(+3,0,-4)`、极右 `(+6,0,0)` 与重合点 `(0,0,0)`：核验 `AudioSpatialReadout`、Scene 连线胶囊与无头稳态采样精确匹配：
     - `SP-01a`：`G=0.80, Pan=-1.00`，`peak=(0.565685, 0.000000)`；
     - `SP-01b`：`G=0.85, Pan=-0.60`，`peak=(0.537587, 0.268794)`；
     - `SP-01c`：`G=0.85, Pan=+0.00`，`peak=(0.425000, 0.425000)`；
     - `SP-01d`：`G=0.85, Pan=+0.60`，`peak=(0.268794, 0.537587)`；
     - `SP-01e`：`G=0.80, Pan=+1.00`，`peak=(0.000000, 0.565685)`；
     - `SP-01f` 重合死区（$d=0 \le 10^{-4}$）：零 `NaN`，`G=1.00, Pan=0.00`，`peak=(0.500000, 0.500000)`。
   - **`SP-02a..d` 听者偏航旋转**：固定音源在 `(+6, 0, 0)`，将听者绕 Y 轴依次旋转 `0° -> +90° -> +180° -> -90°`：观察 Scene 听者 `+X` 红耳向箭头同步旋转，声像与峰值依次精确经历 `+1.00 (0, 0.565685) -> 0.00 (0.400000, 0.400000) -> -1.00 (0.565685, 0) -> 0.00 (0.400000, 0.400000)`。

#### 步骤 4 — 映射 `SP-03`：近界钳制、线性中点、远界静音保活重入与非空间旁路走查
1. 听者固定 `(0, 0, 0), Right (+1, 0, 0)`，移动 `Emitter_Beacon`：
   - 近界内 `(+0.5, 0, 0)`（`SP-03a`）与临界 `(+2.0, 0, 0)`（`SP-03b`）：均钳为满增益 `G=1.00`，`peak=(0.0, 0.707107)`；
   - 衰减中点 `(+12.0, 0, 0)`（`SP-03c`）：`G=0.50 (-6.02 dB)`，`peak=(0.0, 0.353553)`；
   - 远界临界 `(+22.0, 0, 0)`（`SP-03d`）与远界外 `(+35.0, 0, 0)`（`SP-03e`）：`peak=(0.0, 0.0)` 静音，但 Inspector 运行态控制栏显示状态仍为 **`Playing` 且帧游标持续递增**；
   - 移回范围 `(+7.0, 0, 0)`（`SP-03f`）：无需重新触发起播，当帧 `10 ms` 平滑恢复发声 `G=0.75`，`peak=(0.0, 0.530330)`。
2. 触发 `#101 Emitter_UiFlat`（位于 `(100, 0, 0)`，`spatial = false, vol = 0.8`，`SP-03g`）：核验完全旁路距离衰减与声像，双声道居中输出 `peak=(0.400000, 0.400000)`。

#### 步骤 5 — 映射 `SP-04`、`SP-05` 与 `L-SEL-10`：多相机切镜、无监听器原点回退与动态恢复走查
1. **切镜与独立吊麦交接（`SP-04a..c`）**：音源置于 `(0, 0, 0)`。初始 `Cam_West (-10, 0, 0)` 激活时音源在右 `peak=(0.0, 0.424264)`；切为 `Cam_East (+10, 0, 0)` 激活后同帧反相至左耳 `peak=(0.424264, 0.0)`；再禁用 `Cam_East` 听者并启用 `BoomMic_Center (0, 0, 5)`，同帧切为居中 `G=0.85, peak=(0.425000, 0.425000)`，全程语音不断流。
2. **删除最后监听器回退与恢复（`SP-05a..c` + `L-SEL-10`）**：
   - 仅保留 `Cam_East (+10, 0, 0)` 有效，音源置于 `(+6, 0, 0)`（`SP-05a`：`d=4, G=0.90, Pan=-1.00, peak=(0.636396, 0.0)`）。
   - 移除或销毁 `Cam_East` 的 `AudioListener`（`SP-05b`）：核验语音保持 `Playing` 不断流，Console 仅输出 **`1` 条** `NoActiveListener`，`Fold_Audio` 弹出 `AudioNoListenerBanner` 显示回退至 **`FallbackOrigin (0, 0, 0), Right +X`**（相对 `(+6, 0, 0)` 立即变为 `d=6, G=0.80, Pan=+1.00, peak=(0.0, 0.565685)`）。
   - 在 `(+6, 0, 5)` 新建 `AudioListener`（或编辑态点击一键恢复按钮，`SP-05c`）：当帧立即接管拾音，横幅消失，输出变为居中 `d=5, G=0.85, peak=(0.425000, 0.425000)`。

#### 步骤 6 — 映射 `SP-06`：编辑试听隔离、归档升版往返与 `Play / Pause / Step / Stop` 走查
1. 编辑态选中位于 `(-6, 0, 0)` 的 `Emitter_Beacon` 点击 `Audition Play`（默认 `Preview 3D` 未勾选）：核验以居中 `pan = 0.0` 输出 `peak=(0.500000, 0.500000)`，`scene_dirty == false`，撤销栈零新增。
2. 点击顶栏 `Play` -> 运行中修改音源坐标、`min_distance`、切镜并移除 `Cam_West` 听者 -> 点击 `Pause` 验证游标增量 `0` -> 点击 `Step` 验证精确推进 `800` 帧 -> 点击 `Stop`：核验同帧 `active_voice_count == 0`，`Emitter_Beacon` 坐标与 `min_distance = 2.0`、`Cam_West` 激活位与 `AudioListener { enabled: true }`、`scene_dirty == false` 及编辑态撤销栈 **100% 完整还原**；加载 `v2..v19` 旧档验证零脏标、零私自补挂组件。

### 5.2 标准后台零残留复现命令

批次验证在临时目录执行并在 `finally` 块清理（严禁向 `docs/` 写入验证报告或采样文件）：

```powershell
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

$stage = Join-Path ([System.IO.Path]::GetTempPath()) ("me-spatial-audio-ue-" + [guid]::NewGuid().ToString('N').Substring(0, 12))
New-Item -ItemType Directory -Force -Path $stage | Out-Null

try {
    python scripts/check-arch.py
    if ($LASTEXITCODE -ne 0) { throw "check-arch.py failed" }
    npm.cmd run check:asset-meta
    if ($LASTEXITCODE -ne 0) { throw "check:asset-meta failed" }

    cargo test --locked -p me-audio -p me-scene -p me-editor -p me-player -- spatial
    if ($LASTEXITCODE -ne 0) { throw "spatial audio unit tests failed" }

    cargo build --locked --release -p me-editor -p me-player
    if ($LASTEXITCODE -ne 0) { throw "release build failed" }

    # 1) Editor 无窗口全链路验证（挂载防重、距离联动、Scene 半径手柄撤销、200px 窄栏、L-SEL-01..10 与 SP-01..06）
    & .\target\release\me-editor.exe --nographics --verify-spatial-audio "$stage\editor-spatial-report.ron"
    if ($LASTEXITCODE -ne 0) { throw "verify-spatial-audio failed ($LASTEXITCODE)" }

    # 2) Player 无窗口混音采样对账
    & .\target\release\me-player.exe --project . `
        --scene 'assets/spatial-audio-mvp/scenes/SpatialArena.mscene.ron' `
        --frames 30 --headless-audio-capture "$stage\player-capture.ron"
    if ($LASTEXITCODE -ne 0) { throw "me-player spatial capture failed ($LASTEXITCODE)" }
}
finally {
    if (Test-Path -LiteralPath $stage) {
        Remove-Item -LiteralPath $stage -Recurse -Force -ErrorAction SilentlyContinue
    }
}
```

### 5.3 实现后界面走查逐项验收清单（`SAAU-01`～`SAAU-12`）

| 编号 | 走查维度 | 具体通过判据 |
| :--- | :--- | :--- |
| **`SAAU-01`** | **架构门禁与入口连续性** | `check-arch.py` 与 `check-frost-asset-meta.py` 退出码均为 `0`；完整沿用 `CreateAudioBtn`、`CreateAudioListenerBtn`、`AddComp_AudioSrc`、`AddComp_AudioLst`、`Fold_Audio` 与 `Fold_AudioLst` 入口，新建副相机不自动附带冗余 `AudioListener`。 |
| **`SAAU-02`** | **距离双向联动与脏档消毒** | 编辑 `Min Distance > Max - 0.01` 同事务推高 `Max Distance`，`Max Distance` 下限锁在 `Min + 0.01`，非法文本描红拦截；手改逆序 `.mscene.ron` 加载不报错、不置脏并展示琥珀净化提示与 `[Normalize Range]`。 |
| **`SAAU-03`** | **`3D Spatial` 旁路与保留** | 取消勾选 `AudioSpatialToggle` 折叠距离行但无损保留作者 `min / max` 值，运行态输出 `(gain = volume, pan = 0.0)`（匹配 `SP-03g`）。 |
| **`SAAU-04`** | **两级监听器仲裁可视化** | `Fold_AudioLst` 精确区分 Tier 0 胜出、Tier 1 后备胜出、Tier 1 待命副相机（**零冲突告警**，匹配 `L-SEL-02/03`）、同层胜出／被遮蔽冲突（匹配 `L-SEL-04/07/08/09`）与禁用／失活态（匹配 `L-SEL-05/06`）。 |
| **`SAAU-05`** | **多听者冲突一键消解** | 同层多听者冲突仅输出 `1` 条去重告警；点击 `[Disable Other Listeners]` 或 `[Make Primary (Disable Others)]` 在 `1` 笔事务内消解冲突，`1` 次 `Ctrl+Z` 原样复原。 |
| **`SAAU-06`** | **无监听器原点回退与恢复** | 删除或禁用全部听者时不断流回退至 `(0, 0, 0), +X`（匹配 `L-SEL-10` / `SP-05b`），`Fold_Audio` 显示 `AudioNoListenerBanner`；点击 `[Attach Listener to '<Cam>']`、`[Enable '<Lst>']` 或新建听者当帧接管拾音（匹配 `SP-05c`）。 |
| **`SAAU-07`** | **Scene 范围球／圆环与手柄** | `Scene`（`view_id = 0, show_gizmos = true`）准确渲染 `d_min / d_max` 内外环、生效听者右耳轴与连线胶囊；拖拽内外圈手柄实时耦合预览，`Esc` 取消 `0` 事务，松手合并为 `1` 笔事务；默认 `Game` 与 `me-player` 零 Gizmo 污染。 |
| **`SAAU-08`** | **`Scene` 漫游相机严格隔离** | 编辑态与 Play 态任意平移／旋转 `Scene` 视口观察相机，绝不改变 `ActiveAudioListenerState`、`AudioSpatialReadout` 或混音采样结果。 |
| **`SAAU-09`** | **`SP-01..02` 平移与旋转采样** | 五向平移、重合点 `d <= 1e-4` 零 `NaN` 死区及听者 `0°/+90°/+180°/-90°` 偏航旋转下的 Inspector 读数与双端 `frames[512..768)` `(peak_L, peak_R, rms_L, rms_R)` 误差 `<= 1.5e-3`。 |
| **`SAAU-10`** | **`SP-03..04` 远界保活与切镜** | `d >= d_max` 时静音但保持 `Playing` 推进游标，移回范围无缝恢复（`SP-03d..f`）；`Cam_West -> Cam_East -> BoomMic` 切换 `10 ms` 平滑过渡零断流（`SP-04a..c`）。 |
| **`SAAU-11`** | **`SP-06` 试听、`Play/Stop` 与旧档** | 编辑态默认非空间独占试听零脏标、零撤销记录；`Pause` 游标零增量、`Step` 推进 `800` 帧；`Stop` 全停语音并 100% 恢复坐标、距离、相机激活位、听者组件与 `scene_dirty`；旧档升级无私自注入组件且重存零额外差异。 |
| **`SAAU-12`** | **`200 px` 极窄栏与零残留** | `880×640`（`200 px` Inspector）下全部字段、衰减微图与冲突恢复按钮无横向溢出、无重叠（热区 `>= 20×20 px`），输入框聚焦屏蔽全局单键快捷键，验证临时目录零残留。 |
