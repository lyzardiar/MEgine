# Sprite 序列帧与 Canvas 属性动画界面 UE 设计规格

- **关联任务**：`task_8d9e9627`（前置界面 UE 设计）
- **上游技术规格**：[sprite-canvas-animation.md](file:///G:/work/github/MEgine/docs/designs/sprite-canvas-animation.md)（`task_7dc76295`，Phase 2D）
- **关联图集与画布基线**：[sprite-atlas-pixel-perfect.md](file:///G:/work/github/MEgine/docs/designs/sprite-atlas-pixel-perfect.md)、[canvas-render-modes-and-input-ue.md](file:///G:/work/github/MEgine/docs/designs/canvas-render-modes-and-input-ue.md)
- **复用现有编辑器入口**：[timeline_panel.rs](file:///G:/work/github/MEgine/crates/me-editor/src/timeline_panel.rs)、[timeline_curves.rs](file:///G:/work/github/MEgine/crates/me-editor/src/timeline_curves.rs)、[animator_panel.rs](file:///G:/work/github/MEgine/crates/me-editor/src/animator_panel.rs)、[inspector_components.rs](file:///G:/work/github/MEgine/crates/me-editor/src/inspector_components.rs)、[tool_state.rs](file:///G:/work/github/MEgine/crates/me-editor/src/tool_state.rs)
- **本地视觉原型（仅存于本地 `tmp/docs-artifacts/`，不纳入 Git）**：
  - `tmp/docs-artifacts/sprite-canvas-animation-ue/01-timeline-2d-tracks-and-slice-picker.svg`（`AnimationPlayer2D` 槽位绑定、Timeline 2D 整数刻度轨道、阶梯序列帧与子图拾取浮层）
  - `tmp/docs-artifacts/sprite-canvas-animation-ue/02-broken-bindings-and-animator-2d.svg`（六类失效绑定逐轨跳过与一键恢复、图集重烘焙兼容与 2D Animator 瞬时硬切）
  - `tmp/docs-artifacts/sprite-canvas-animation-ue/03-preview-play-stop-focus-and-narrow.svg`（独立预览隔离、全局 `Play / Pause / Step / Stop` 六要素恢复、双域撤销与 `880 × 640` 窄窗适配）

---

## 1. 设计目标、现有入口复用与架构门禁边界

### 1.1 核心 UE 原则

1. **零重复窗口，无缝升级既有动画工作台**：直接复用现有 `Timeline (Ctrl+6)`、`Animator (Ctrl+9)`、`Project` 与 `Inspector` 四大入口，当选中实体挂载 `AnimationPlayer2D`（或检视 `*.anim2d.ron`）时自动切换至 **2D Clip 模式**，同时 100% 保持历史 `.timeline.ron` / 3D `TimelinePlayer` 的原有打开、Scrub 与保存行为。
2. **整数刻度精确阶梯与多属性并行**：时间轴以整型 `tick: u32` 与 `ticks_per_second: u32` 为基准，取消旧 3D 轨道 `0.03 s` 合并窗口，确保相邻刻度（如 `tick 14` 与 `tick 15`）独立保存；离散序列帧固定阶梯保持，RGB、Alpha 与 `AnchoredPosition` 支持线性／平滑插值并行播放。
3. **编辑预览与作者基线硬隔离**：Timeline 预览时钟与 Scrub 拖拽严禁污染场景作者属性、`scene_dirty` 标记与撤销栈；全局 `Play -> Stop` 必须完整恢复作者值、选中态、撤销栈、脏标记及进入 Play 前挂起的编辑预览进度。

### 1.2 现有编辑器四处入口复用映射

| 入口区域 | 交互动作 / 菜单路径 | 固定控件 ID | 行为规范 |
| --- | --- | --- | --- |
| **Project 面板** | 右键 `Create > Animation > Animation 2D Clip`<br>双击 `*.anim2d.ron` | `ProjCreate_Anim2dClip` | • 在当前目录新建默认 `NewAnimation2D.anim2d.ron`（`version: 1, ticks_per_second: 60, duration_ticks: 60, wrap_mode: Once`）及配对 `.meta`（`ImporterKind::Animation2DClip`），立即进入 `F2` 行内重命名。<br>• 双击 `*.anim2d.ron`：若当前选中了场景实体，以 **1 笔场景事务**挂载／更新 `AnimationPlayer2D { driver: Timeline(ClipRef) }` 并激活 `Timeline` 面板 2D 模式；若未选中实体，在右侧 Asset Inspector 展示 Clip 轨道摘要并打开 `Timeline` 只读检视。双击旧 `.timeline.ron` 仍走旧 3D 逻辑。 |
| **Add Component / Inspector** | `Add Component > Animation > Animation Player 2D` | `AddComp_AnimationPlayer2D`<br>`Fold_AnimPlayer2D` | 挂载 `AnimationPlayer2D`（默认 `driver: Unassigned, enabled: true, play_on_awake: true, speed: 1.0, bindings: []`），支持单步 `Ctrl+Z` 撤销。 |
| **Timeline 面板 (`Ctrl+6`)** | 选中含 `AnimationPlayer2D` 实体（或空态一键创建） | `Timeline2dRoot`<br>`Btn_Tl2dCreateClip` | • 实体已挂 `AnimationPlayer2D` 时渲染 2D 整数刻度时间轴（若同实体兼有旧 `TimelinePlayer`，顶栏提供 `[2D Clip \| Legacy 3D]` 切换胶囊）。<br>• 实体含 `SpriteRenderer / UiImage / UiText / RectTransform` 但未挂动画组件时，空态引导卡提供 **`[Create 2D Animation Clip...]`**，一键创建 `.anim2d.ron` + `.meta`、挂载 `AnimationPlayer2D` 并自动进入编辑。 |
| **Animator 面板 (`Ctrl+9`)** | 状态节点检视 `Motion (2D Clip)` 与转移检视 | `Slot_AnimStateMotion2D` | 复用蓝图状态图与条件／触发器边；选中状态侧栏新增 `Motion (2D Clip)` GUID 拾取槽（写 `motion_2d: Option<ClipRef>`，保留旧 `motion` 字符串不动）；2D 转移检视显示 **`Instant Cut -> tick 0`** 徽章。 |

### 1.3 600 行架构门禁模块拆分方案 (`scripts/check-arch.py`)

鉴于 [animator_panel.rs](file:///G:/work/github/MEgine/crates/me-editor/src/animator_panel.rs)（`585` 行）与 [tool_actions.rs](file:///G:/work/github/MEgine/crates/me-editor/src/tool_actions.rs)（`590` 行）已临近 `600` 行上限，新增 2D 动画编辑界面必须按以下四个模块独立落盘：

| 模块路径 | 行数上限 | 职责边界 |
| --- | --- | --- |
| `crates/me-editor/src/timeline_2d_panel.rs` | `<= 460` 行 | 构建 2D 时间轴工具栏、整数刻度标尺、按 `Slot` 分组的离散阶梯轨与连续属性轨、`Curves` 曲线适配、故障徽章与窄窗堆叠布局 |
| `crates/me-editor/src/timeline_2d_actions.rs` | `<= 420` 行 | 处理轨道增删、整数 Tick 吸附拖键与同刻度替换、Sprite 子图拾取浮层、Clip 撤销栈、独立 `PreviewSession2D` 及 Play/Stop 预览挂起恢复 |
| `crates/me-editor/src/inspector_anim2d.rs` | `<= 340` 行 | 构建 `Fold_AnimPlayer2D` 组件检视器、`Slot 0..N` 绑定表、`*.anim2d.ron` 资产检视卡以及抽离的 Animator 2D 状态／转移检视子视图 |
| `crates/me-editor/src/headless_anim2d.rs` | `<= 450` 行 | 承载 `--nographics --verify-animation-2d-editor <out>` 全套编辑器端自动化验证 |

### 1.4 自绘 UI 两项强制防坑铁律

1. **子节点 `"::"` 点击命中冒泡**：所有轨道头按钮、阶梯键块（`Tl2dStepKey_{track}_{tick}`）、属性菱形键（`Tl2dDiamond_{track}_{tick}`）、子图拾取瓦片内部的缩略图色块与标签名称必须包含 `"::"`，确保点击穿过装饰子元素准确命中父级交互控件。
2. **细线与色带显式 `corner_radius: 0.0`**：时间轴垂直播放头游标线（`1.5 px` 宽）、标尺刻度竖线（`1 px` 宽）、离散帧阶梯条及曲线采样线段在 `UiStyle` 中**必须显式指定 `corner_radius: 0.0`**，严禁使用默认圆角导致 `SDF_UI_WGSL` 将细长图元丢弃。

---

## 2. 实体槽位绑定、轨道创建、Sprite 子图选取与关键帧编辑

### 2.1 `AnimationPlayer2D` Inspector 与显式槽位绑定 (`Fold_AnimPlayer2D`)

| 字段分区 | 标签 | 固定 Widget ID | 交互与持久化规则 |
| --- | --- | --- | --- |
| 基础开关 | `Enabled`<br>`Play On Awake`<br>`Speed` | `Chk_Anim2dEnabled`<br>`Chk_Anim2dPlayOnAwake`<br>`Input_Anim2dSpeed` | • `Enabled` 默认 `true`；关闭或失活时立即释放该播放器接管的全部目标属性并归还基准值。<br>• `Play On Awake` 默认 `true`；设为 `false` 时进入 Play 保持作者值直至脚本或逻辑显式启动。<br>• `Speed` 范围 `0.0..=16.0`（默认 `1.0`）；`0.0` 时冻结时钟与状态切换，负数或非有限输入钳制拦截。 |
| 驱动源 | `Driver`<br>`Asset Slot` | `Seg_Anim2dDriver`<br>`Slot_Anim2dClip`<br>`Slot_Anim2dController` | • 分段切换 `Unassigned` \| `Timeline Clip` \| `Animator Controller`。<br>• 资产槽均以 `(AssetGuid, relative_path_hint)` 绑定，支持从 Project 拖入或点击 `[◎]` 列表选取，右侧附 `[Open]` 快捷跳转对应工具窗。 |
| 目标绑定表 | `Target Bindings` | `Btn_Anim2dAddSlot`<br>`Slot_Anim2dBind_{slot}`<br>`Btn_Anim2dClearSlot_{slot}` | • **`Slot 0` 固定只读行**：显示 `🔒 Slot 0 → Self (<宿主名>)`，不可删除或改绑。<br>• **`Slot 1..N` 映射行**：每槽 `slot: u32` 唯一，支持从 Hierarchy 拖入同场景实体或弹窗拾取，保存为 `Entity(stable_id)`；右侧实时汇总当前 Clip 在该槽上的轨道短标（如 `SpriteFrame`、`RGB · A · Pos`）。<br>• **稳定性保证**：同场景实体重命名或更改父节点不改变绑定；`Ctrl+D` 复制子树时自动将子树内部的目标槽重映射到克隆实体。 |

### 2.2 八类 2D 动画轨道创建规范 (`Btn_Tl2dAddTrack`)

在 Timeline 左栏槽位头或顶栏点击 **`[+ Track ▾]`**，弹出按 `Slot` 分组的轨道菜单。每条轨道由 **`(slot: u32, TrackKind)`** 唯一标识（已存在的组合自动置灰标注 `✓ Added`，从源头阻止创建重复轨道）：

| 轨道枚举 (`TrackKind`) | 要求的槽目标组件 | 驱动属性 | 值类型与合法域 | 插值模式 |
| --- | --- | --- | --- | --- |
| `SpriteFrame` | `SpriteRenderer` | `(sprite_guid, sprite_path, sprite_slice_id)` | `AssetGuid` 必填；整图 `slice_id = 0`，切片取 `.meta` 稳定子图 ID | **固定 `Stepped`**（左键阶梯保持） |
| `ImageFrame` | `UiImage` | 同上 | 同上 | **固定 `Stepped`** |
| `SpriteRgb`<br>`ImageRgb`<br>`TextRgb` | `SpriteRenderer`<br>`UiImage`<br>`UiText` | `color[0..3]` | 线性 RGB `[f32; 3]`，每通道钳制 `[0.0, 1.0]`（禁止 `NaN/Inf`） | 默认 `Linear`（可选 `Stepped` / `Smooth`） |
| `SpriteOpacity`<br>`ImageOpacity`<br>`TextOpacity` | `SpriteRenderer`<br>`UiImage`<br>`UiText` | `color[3]` | `f32`，钳制 `[0.0, 1.0]`（`0.0` 不改变 `raycast_target` 与子节点透明度） | 默认 `Linear`（可选 `Stepped` / `Smooth`） |
| `AnchoredPosition` | 非根 `UiCanvas` 下的 `RectTransform` | `anchored_position` | 有限 `[f32; 2]`（Canvas Y-up 逻辑单位，实时驱动布局重算与射线命中） | 默认 `Linear`（可选 `Stepped` / `Smooth`） |

### 2.3 Sprite 子图拾取器 (`Popover_Tl2dSpriteSlicePicker`) 与批量铺帧

1. **唤起时机**：在 `SpriteFrame` / `ImageFrame` 轨道点击 `[+ Key]`（或按 `K`）、双击任一阶梯键块、或点击 Timeline 底栏的 `Slice` 字段（`Btn_Tl2dOpenSlicePicker`）。
2. **双层清晰选取**：
   - 顶栏选择源纹理资产（默认继承该轨道上一关键帧或绑定实体当前挂载的 `sprite_guid`，支持搜索切换工程内任意 `Sprite` 纹理）。
   - 主体网格平铺展示 **`#0 Full Rect`（整图）** 以及该纹理 `.meta` 内定义的全部切片瓦片（显示真实子图缩略图、切片名与稳定 `#slice_id`，如 `#3 / #7 / #11 / #19 / #23`），支持按切片名或数字 ID 过滤，单击瓦片即刻写入当前 `tick` 关键帧并刷新视口预览。
3. **批量序列帧铺设快捷栏**：
   - 拾取器底部提供 `Step Interval: [ 15 ] ticks` + **`[⚡ Append All Slices]` (`Btn_Tl2dBatchAppendSlices`)**：从当前游标 `tick` 起按指定间隔依次铺入所选纹理的全部有效子图（若超出当前 `duration_ticks` 自动提示同步扩展 `duration_ticks`），整组生成 **1 笔原子 Clip Undo**。

### 2.4 整数刻度标尺与关键帧编辑交互规则

1. **整型刻度标尺 (`Timeline2dRuler`)**：
   - Clip 元数据顶栏控件：`Input_Tl2dTps`（`ticks_per_second: 1..=240`，默认 `60`）、`Input_Tl2dDurationTicks`（`duration_ticks: 1..=tps*3600`，默认 `60`）、`Seg_Tl2dWrapMode`（`Once` \| `Loop`）。
   - 标尺同时支持 `[Ticks]`（默认，主刻度标 `0, 15, 30, 45, 60`）与 `[Seconds]`（显示 `tick / tps` 秒数）切换，时间胶囊固定等宽显示 `Tick 45 / 60 (0.75s)`。
   - 若用户将 `duration_ticks` 改小至小于已有末键 `tick`，弹出非破坏确认条 **`[Clamp Keys to New Duration]` \| `[Cancel]`**，严禁无提示静默删键。
2. **离散阶梯轨 vs 连续属性轨视觉表达**：
   - **`SpriteFrame` / `ImageFrame`**：绘制为从当前键 `tick_i` 延伸至下一键 `tick_{i+1}`（末键延伸至 `duration_ticks`）的**水平阶梯保持块**，块内左端内嵌子图微缩色块与 `#slice_id`，直观表达“左键保持直到下一键精确刻度才切换”（例如 `F14` 仍处于 `T0..T15` 块内取 `#3`，`F15` 跨入下一块立即切 `#7`）。
   - **连续属性轨（`RGB / Opacity / AnchoredPosition`）**：在 `Dopesheet` 模式下绘制彩色菱形键（`*Rgb` 菱形内部填充该键对应的 sRGB 预览色），选中后在 Timeline 底栏直接展示精确数值编辑框（RGB 拾色器、`Opacity` `0..1` 步进框或 `X / Y` 坐标框）；切换到 `Curves` 模式时绘制对应的平滑／折线／阶梯函数曲线（`SpriteFrame` 离散轨固定吸附在曲线画布底部作帧参考条）。
3. **无合并吸附与同刻度替换事务**：
   - 严禁套用旧 3D 轨道的 `0.03 s` 合并规则：**任意两个不同整数刻度（如 `tick 14` 与 `tick 15`）均作为完全独立的关键帧保存**。
   - 在已存在关键帧的同一 `tick` 插入新键时，直接更新替换该键的值；鼠标水平拖拽关键帧实时吸附整数 `tick`，若目标刻度已被同轨另一关键帧占用，游标旁显示琥珀胶囊 `Replace @ Tick T`，松手后合并提交为 **1 笔 Clip Undo**（按一次 `Ctrl+Z` 同时恢复被覆盖的原键与原位置）。

---

## 3. 失效绑定提示、异常隔离与一键恢复操作

严格遵循“**单轨故障仅跳过该轨并归还其基准值，绝不中断同播放器其他有效轨道采样**”的运行与预览准则，所有连续故障按 `(player, clip, slot, target_id, property, fault_kind)` 严格去重输出单条日志：

| 故障类型 | 触发场景 | Timeline 轨道头 / 键块视觉反馈 | 一键恢复操作（全部支持单步 Undo） |
| --- | --- | --- | --- |
| **`TargetMissing`**<br>(`Missing(stable_id)`) | 槽位绑定的目标实体在场景中被删除，或加载了含失效 ID 的场景（如 `Missing(9999)`） | 槽位头与 Inspector 绑定行高亮红框：`! Slot 2 → Missing (#9999)`；其下属轨道置灰标 `(Skipped)`，同播放器的 `Slot 1` 照常绿色高亮运行！ | 1. **删除与 `Ctrl+Z` 原地重连**：删除场景实体时将绑定转为 `Missing(stable_id)` 保留原 ID；用户按 **`Ctrl+Z` 撤销删除**后，原实体复活自动重连并立即按当前 `tick` 恢复采样！<br>2. 显式点击 **`[Rebind...]` (`Btn_Tl2dRebindSlot`)** 重选实体，或点 **`[Clear]`** 清空槽位。 |
| **`BindingMissing`** | Clip 内含有 `Slot N` 的轨道，但当前 `AnimationPlayer2D.bindings` 尚未添加 `Slot N` | 槽位头琥珀描边：`⚠ Slot N → (Unbound)` | 支持直接将 Hierarchy 实体拖入该轨道头，或点击行内 **`[Pick Entity...]` (`Btn_Tl2dPickUnbound`)** / **`[Bind Selected]`** 立即完成绑定并采样。 |
| **`ComponentMissing`** | 绑定的实体存在，但缺少该轨道所需的 `SpriteRenderer` / `UiImage` / `UiText` / `RectTransform` | 具体轨道行显示琥珀胶囊：`! Missing <Component>`（同槽其他组件正常的轨道不受影响） | 点击轨道行右侧 **`[+ Add <Component>]` (`Btn_Tl2dAddMissingComp`)** 以单笔场景事务在目标实体上补齐组件，当帧自动清除故障并恢复采样。 |
| **`UnsupportedTargetProperty`** | 将 `AnchoredPosition` 轨道所在槽绑定到了根 `UiCanvas` 实体 | 轨道行琥珀告警：`! Root Canvas position is driven by RenderMode` | 点击 **`[Rebind to Child...]`** 引导改绑至 Canvas 下的子 Panel／控件。 |
| **`TargetInactive`** | 目标实体或其祖先 `active == false` | 轨道行淡灰显示 `Paused (Target Inactive)` | 无报错刷屏；重新勾选激活目标实体后当即恢复当前时刻采样。 |
| **`MissingSpriteSlice`** | 源纹理缺失、GUID 冲突，或从源 Sprite `.meta` 删除了某键引用的 `slice_id`（如删去 `#7`） | Timeline 对应阶梯键块变更为品红警示块 **`[! Slice #7 Missing]`**；Editor 视口到达该刻度时渲染洋红棋盘格占位并记 1 条诊断（独立 `me-player` 首帧预检直接返回非零退出码拒绝启动） | 选中该异常键后，点击底栏高亮按钮 **`[Reselect Valid Slice...]` (`Btn_Tl2dFixMissingSlice`)** 打开子图拾取器替换为合法切片。<br>*注：若仅图集缺页或过期而源图与 `.meta` 切片完好，底层静默回退源图正常显示，不报键错误。* |
| **多播放器同属性冲突** & **`MotionMissing`** | ① 两播放器同写同一实体的同一属性；<br>② `ClipRef` / `ControllerRef` 资产丢失或版本未知 | ① 后序被跳过的轨道显示琥珀徽标 `⚡ Overridden by '<WinnerName>'`；<br>② `MotionMissing` 在 Inspector 资产槽标红并暂停整个播放器、归还全部受控属性 | ① 点击 **`[Select Winner]`** 一键跳转选中优胜播放器实体排查冲突；<br>② 点击 **`[Relink Asset...]`** 重新指定有效 `.anim2d.ron` / `.controller.ron`。 |

---

## 4. 独立编辑预览、焦点撤销隔离与全局 Play／Stop 状态恢复

### 4.1 编辑态独立预览隔离 (`PreviewSession2D`)

1. **零污染预览沙盒**：
   - 在 Edit 模式下点击 Timeline `[● Preview]` (`Btn_Tl2dTogglePreview`)、`[▶ / ⏸]`、`[◄ / ►]` 或拖拽标尺游标时，启动轻量 `PreviewSession2D { player_entity, clip_guid, tick: u32, playing: bool }`。
   - 预览采样生成的 `Sprite`、`RGB`、`Alpha` 与 `anchored_position` **仅写入视口临时预览覆盖表供当帧渲染与 Canvas 预览布局使用**，严禁覆盖 ECS 世界中的作者组件基准字段、严禁将 `state.scene_dirty` 置为 `true`、严禁向场景或 Clip 撤销栈压入记录。
   - 预览激活期间，`Scene` 与 `Game` 视口左上角显示清爽的青色状态胶囊 `🎞 TIMELINE 2D PREVIEW · Tick 45 / 60 (Paused)` + **`[⏹ Exit Preview]`** 按钮；此时即使执行 `File > Save Scene (Ctrl+S)`，写入 `.mscene.ron` 的仍是 100% 纯净的作者基准值。
2. **显式建键 vs `Auto-Key` 录制边界**：
   - 未开启 `[○ Auto-Key]` 时，用户在预览状态下到 Inspector 修改目标实体的作者属性，会更新该实体的作者基线（若该属性正被当前预览轨道驱动，Inspector 字段旁显示青色小点提示 `Driven by Timeline Preview`）。
   - 显式点亮 **`[● Auto-Key]` (`Btn_Tl2dAutoKey`)** 后，用户修改已绑定槽位实体的 `Sprite`、`Color` 或 `anchored_position` 时，自动在当前 `preview_tick` 插入或更新对应 2D 轨道的关键帧（计入 Clip Undo 并标亮 `Clip *`），而不篡改未受控的作者基线。

### 4.2 全局 `Play -> Pause -> Step -> Stop` 六要素精确恢复流

```mermaid
sequenceDiagram
    participant User as 用户操作
    participant Preview as PreviewSession2D (编辑预览)
    participant Snapshot as Play 快照与备份栈
    participant Runtime as Play 固定子步运行时 (1/60s)

    User->>Preview: 1. 编辑场景留脏(*) + 1笔Undo，Scrub 暂停于 Tick 45
    Note over Preview: 视口预览显示 Tick 45 姿态，作者组件仍保原值
    User->>Snapshot: 2. 点击主栏 [▶ Play] (Ctrl+P)
    Snapshot->>Preview: 挂起并保存 suspended = {player_id, tick: 45, paused: true, sel_key}，剥离预览覆盖
    Snapshot->>Snapshot: 备份纯净作者 SceneAsset + selected_id + TransactionLog(Undo栈) + pre_play_dirty
    Snapshot->>Runtime: 启动 Play：先绑定并发布 F0 (Tick 0)，随后按 FixedUpdate 整数步推进
    User->>Runtime: 3. 点击 [⏸ Pause] / [⏭ Step]
    Note over Runtime: Pause 锁定采样点(多次 UI 刷新零漂移)；Step 精确走 1 固定子步；动画位移后按钮按新位置命中
    User->>Snapshot: 4. 点击主栏 [⏹ Stop] (Ctrl+P)
    Runtime-->>Snapshot: 销毁全部 Play 时钟、状态机与属性所有权
    Snapshot->>Preview: 恢复作者 SceneAsset + 选中项 + 完整 Undo 栈 + dirty(*) + 自动重绑 Tick 45 暂停预览!
```

- **Animator 2D 状态切换归还核验**：在全局 Play 运行 `Animator.mscene.ron` 时，`F0..F29` 处于 `Idle`（同时驱动 `Slot 1` 与 `Slot 2`）；到达 `F30`（`exit_time = 0.5`）当步立即硬切至 `Alert` 的 `tick 0`；由于 `Alert` 仅含 `Slot 1` 轨道，`Slot 2` 在 `F30` 同一子步立即自动归还作者白色 `(1, 1, 1)`、Alpha `1.0` 与 `anchored_position = (0, 0)`。
- **重复进入 Play 确定性**：Stop 恢复 `Tick 45` 编辑暂停预览后，若用户再次点击全局 `Play`，`Timeline` 驱动器依然严格从 `tick 0`（`F0`）重新起播，`Animator` 严格从 `default_state` 重新起播，绝不把编辑预览的 `Tick 45` 泄露进运行时初态。

### 4.3 焦点隔离、双域撤销重做与窄窗响应式规则

1. **焦点隔离与快捷键防误删 (`FocusPanel::Timeline` / `Animator`)**：
   - `Space`：在 `FocusPanel::Timeline`（且非全局 Play）下启停独立 `PreviewSession2D`。
   - `,` / `.` 或 `◄` / `►`：预览游标精确步进 `-1 / +1` 个整数 `tick`；`Home` / `End` 跳至 `0` / `duration_ticks`。
   - `K`：在当前选中轨道与当前 `preview_tick` 插入／更新关键帧。
   - **`Delete` / `Backspace` 防误删铁律**：当焦点位于 `FocusPanel::Timeline` 时，按 `Delete` **仅删除当前选中的关键帧（或选中的空轨道）**，严禁穿透删除 Hierarchy 当前选中的播放器或目标实体！
2. **双域脏标与 Undo/Redo 路由**：
   - **Clip 资产域（`*.anim2d.ron` / `*.controller.ron`）**：关键帧增删改、拖键改 `tick`、改 `TPS / Duration / Wrap`、轨道增删写入 `ClipUndoStack`，在 Timeline／Animator 页签标题显示 `Clip *`；聚焦 Timeline／Animator 时按 `Ctrl+Z / Y` 撤销／重做 Clip 操作，点击 `[💾 Save Clip]`（或聚焦该面板时按 `Ctrl+S`）原子保存至磁盘并保留既有 `.meta` GUID。
   - **场景绑定域（`*.mscene.ron`）**：组件挂载、`bindings` 槽修改、`Speed / PlayOnAwake` 修改走场景 `TransactionLog` 事务并标亮窗口标题栏 `Scene *`；聚焦 Scene / Hierarchy / Inspector 时按 `Ctrl+Z / Y` 撤销／重做场景事务。
3. **窄窗与窄栏自适应（`880 × 640` 窗口 & `iw < 260 px`）**：
   - Timeline 面板宽 `< 640 px` 时：顶栏自动拆分为双行（第 1 行预览传输与 `[+Trk▾][💾]`，第 2 行 `TPS / Dur / Wrap / View`），左侧轨道头列宽由 `280 px` 收窄至 `144 px`（实体名采用中间省略保留首尾），底部选中键属性栏折为两行。
   - Inspector 宽 `< 260 px`（含 `200 px` 极限窄栏）时：`Driver Mode` 自动折叠为紧凑下拉框，`Target Bindings` 每槽拆为上下两行（上行 `Slot #` + 轨道短标，下行全宽实体拾取槽），零文字截断重叠。

---

## 5. 逐项可复现走查步骤与验收检查表

> [!IMPORTANT]
> 所有编辑器自检产物、Player 逐帧抓图与日志必须统一写入 `tmp/docs-artifacts/testing-batches/sprite-canvas-animation/`，严禁写入 `docs/`。

### 5.1 完整可复现实验与走查流程

1. **编辑器全链路无头自检（覆盖创建、挂接、相邻刻度、保存重开、故障恢复与 Stop 还原）**：
   ```powershell
   $run = Join-Path 'tmp/docs-artifacts/testing-batches/sprite-canvas-animation' ([guid]::NewGuid().ToString('N'))
   New-Item -ItemType Directory -Force -Path $run | Out-Null
   cargo build --locked --release -p me-cli -p me-editor -p me-player
   .\target\release\me-editor.exe --nographics --verify-animation-2d-editor "$run/editor" | Tee-Object -FilePath "$run/editor.log"
   ```
   该命令必须在隔离工程副本上逐项完成并断言通过：
   - **步骤 A（轨道与相邻刻度往返）**：创建／挂接 `.anim2d.ron`，绑定 `Slot 1`（`SpriteRenderer`）与 `Slot 2`（`UiImage + RectTransform`），在 `tick 14` 与 `tick 15` 写入相邻独立键，执行一次建键后 `Undo` 再保存重开，重命名 `Slot 2` 实体再重开，核对 GUID 与绑定完好。
   - **步骤 B（独立预览与全局 Play/Pause/Step/Stop 恢复）**：做一笔可撤销场景编辑保留 `scene_dirty = true`，在 Timeline Scrub 到 `tick 45` 暂停（断言作者字段仍为原值）；进入全局 `Play` 核对 `F0`，用 `Step` 推进至 `F15 / F30 / F45` 并核对移动后的 `UiImage` 新位置可命中、旧位置无命中；`Pause` 后多次 `tick_edit_only` 零漂移；执行全局 `Stop`，断言选中项、作者基线、完整 `Undo` 栈、`scene_dirty == true` 以及 **`tick 45` 暂停预览** 100% 恢复；二次 `Play` 仍从 `F0` 起播。
   - **步骤 C（失效绑定与 `Ctrl+Z` 复活重连）**：删除 `Slot 2` 实体使槽位变为 `Missing(id)`，断言 `Slot 1` 仍正常采样输出而 `Slot 2` 仅打 1 条去重日志；执行 `Ctrl+Z` 恢复实体后断言当帧自动重连并按当前 `tick` 采样；移除／补齐 `UiImage` 组件验证 `ComponentMissing` 自愈。
   - **步骤 D（旧 3D 动画回归与多分辨率 UI 截图）**：加载冻结的历史 `.timeline.ron` 与 `.controller.ron` 往返验证 Play/Stop 无退化，并导出 `1600 × 900` 与 `880 × 640` 下的 Timeline 2D / Animator 2D / Inspector 窄栏截图至 `$run/editor/ui/`。
2. **双端固定子步像素对齐、图集重烘焙（`padding 2 -> 8`）与缺失切片预检验证**：
   严格执行 [sprite-canvas-animation.md §5](file:///G:/work/github/MEgine/docs/designs/sprite-canvas-animation.md#L104-L150) 给出的 `Loop`（`F0, 14, 15, 30, 45, 60, 75`）、`Once`（`F60, 75`）、`Animator`（`F29, 30`）、`MissingTarget`（`F15`）、`me-cli cook` 重烘焙零改写校验以及 `missing-slice` 非零退出校验。

### 5.2 实现后界面审核逐项检查表 (`AN-01 ~ AN-12`)

| 编号 | 审核维度 | 通过标准 |
| --- | --- | --- |
| `AN-01` | 入口复用与旧 3D 兼容 | 复用 `Project / Inspector / Timeline / Animator` 四处入口；双击 `.anim2d.ron` 与旧 `.timeline.ron` 各走其道零回归；单文件行数通过 `check-arch.py` |
| `AN-02` | 子标签冒泡与细线圆角 | 轨道头按钮、关键帧块／菱形、切片瓦片子标签含 `"::"` 点击零死区；播放游标线、刻度线、阶梯条显式 `corner_radius: 0.0` 清晰不丢片元 |
| `AN-03` | 槽位绑定与复制重映射 | `Slot 0` 锁定 `Self`，`Slot 1..N` 支持拖拽／拾取绑定；实体改名或换父级不丢绑定；`Ctrl+D` 复制子树正确重绑内部槽 |
| `AN-04` | 八类轨道与防重校验 | 完整支持 `SpriteFrame / ImageFrame / *Rgb / *Opacity / AnchoredPosition`；同 `(slot, kind)` 防重；RGB 与 Opacity 并行互不覆盖 |
| `AN-05` | 整数刻度与阶梯／曲线编辑 | 相邻刻度 `14` 与 `15` 独立共存（零 `0.03 s` 合并）；拖键吸附整数 `tick` 且覆盖同刻度键合为单笔 Undo；`SpriteFrame` 显示含切片号的阶梯保持条 |
| `AN-06` | Sprite 子图拾取与图集重烘焙 | 子图拾取器支持整图 `#0` 与全部稳定 `slice_id` 选取及批量铺帧；图集 `padding 2 -> 8` 重烘焙不改写 `.anim2d.ron` / `.mscene.ron` 字节且热更新 UV |
| `AN-07` | 失效绑定隔离与 `Ctrl+Z` 重连 | `TargetMissing / BindingMissing / ComponentMissing / UnsupportedTargetProperty` 仅跳过单轨不阻断兄弟轨；删实体变 `Missing(#id)` 后按 `Ctrl+Z` 原地恢复重连 |
| `AN-08` | 缺失切片反馈与预检分界 | 侧车删去 `slice_id=7` 后 Timeline 键块标品红告警、Editor 渲染占位并支持重选切片；Player 启动预检返回非零退出码 |
| `AN-09` | Animator 2D 瞬时硬切与归还 | 状态侧栏支持 `motion_2d` 拾取与 `Empty Pose` 显示，转移栏标注 `Instant Cut -> tick 0`；`F29 -> F30` 硬切准确且新状态未覆盖槽立即归还作者值 |
| `AN-10` | 独立预览零污染隔离 | Scrub 与 Preview 播放期间显示青色预览横幅，不改写作者组件基线、不标脏场景、不污染 Undo 栈；`Exit Preview` 立即还原 |
| `AN-11` | 全局 Play／Stop 六要素恢复 | Play 中移动的 UI 按新位置命中；Stop 后 100% 恢复作者值、选中项、场景 Undo 栈、`scene_dirty` 及进入 Play 前暂停在 `Tick 45` 的预览状态 |
| `AN-12` | 焦点防误删与 `880 × 640` 窄窗 | `FocusPanel::Timeline` 下按 `Delete` 仅删关键帧不误删场景实体；`880 × 640` 窗口与 `200 px` 窄 Inspector 下自动折叠换行，零文字截断重叠 |
