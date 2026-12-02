# Timeline 2D 动画事件标记、同帧顺序与脚本接收槽反馈 UE 规格书

- **文档路径**：`docs/designs/animation-clip-events-ue.md`
- **关联任务**：`task_4d605157`
- **状态**：Approved UE Specification（供程序实现、无头自检与实现后界面走查复用）
- **权威上游规格**：[animation-clip-events.md](animation-clip-events.md)（`task_14eebaf5`，提交 `3ae7af2`）
- **关联动画与脚本基线**：[sprite-canvas-animation.md](sprite-canvas-animation.md) · [sprite-canvas-animation-ue.md](sprite-canvas-animation-ue.md) · [animator-blend-2d.md](animator-blend-2d.md) · [script-component-lifecycle-ue.md](script-component-lifecycle-ue.md)
- **源码衔接锚点**：`crates/me-editor/src/{timeline_2d_panel.rs, timeline_2d_actions.rs, inspector_anim2d.rs, inspector_script.rs, animator_panel.rs, theme_ext.rs}` · `crates/me-ui/src/icons.rs` · `scripts/check-arch.py`
- **写作准则**：ASD-STE100（主动语态、单一职责短句、术语一致、定量零歧义）

---

## 0. 视觉令牌、模块切分与三条自绘／隔离铁律

### 0.1 跨面板统一视觉令牌表

| 语义角色 | 图标 / 色值令牌 | Hex / RGBA | 统一使用范围 |
| :--- | :--- | :--- | :--- |
| **事件标记（就绪未选中）** | `ic::TAG` (`'\u{e182}'`) + `pk::IC_LIGHT` | `#E8C547`（琥珀金） | `Tl2dEventLane` 单事件旗帜、同刻度双层旗面、Animator 状态事件计数徽标 |
| **事件标记（当前选中态）** | `CYAN` (`0x5CE1E6`) + `pk::PINK` 焦点框 | `#5CE1E6` / 焦点 `#F0507A` | 选中旗帜高亮填充、同刻度激活序号胶囊、`1.0 px` 键盘焦点描边 |
| **预览游标命中（`CursorHit`）** | `pk::OK` | `#2FBF71`（底 `#142E22`） | Edit 态 Scrub 或局部预览踩中事件刻度时的旗帜脉冲环与预览横幅只读胶囊 |
| **接收槽／函数缺失预警** | `pk::WARN` | `#F5A524`（底 `#332718`） | `BindingMissing`、`TargetInactive`、`NoEnabledScript`、`MissingEventHandler` 警告角标与诊断条 |
| **非法输入阻断／单槽熔断** | `pk::ERR` | `#F04D58`（底 `#2E1A1E`） | 非法函数标识符／超长字符串红框、`TargetMissing` 断链槽、Play 期单槽抛错 `FAULTED · ROLLBACK` 徽章 |
| **运行态真实派发脉冲** | `MAGENTA` (`0xFF7A9C`) | `#FF7A9C` | 全局 `Play` 期间跨越刻度真实执行脚本回调时的 `150 ms` 旗帜闪光反馈 |

### 0.2 架构模块切分与 `<= 600` 行门禁表

当前 `controls.rs`（`999` 行）已触及硬上限，`animator_panel.rs`（`585` 行）与 `tool_actions.rs`（`590` 行）接近 `check-arch.py` 的 `600` 行软上限。实现阶段**严禁向 `controls.rs`、`animator_panel.rs` 堆叠业务逻辑**，按以下四个高内聚模块落盘（对齐上游规格表 1.1）：

| 模块路径 | 行数预算 | 核心职责与隔离边界 |
| :--- | :---: | :--- |
| `crates/me-editor/src/timeline_2d_panel/events_ui.rs`（新增） | `<= 360` 行 | 渲染置顶 `22.0 px` 高 `Tl2dEventHeader` + `Tl2dEventLane`、单旗帜与同刻度 `×{K}` 簇旗帜、同刻度顺序浮层 `Popover_Tl2dSameTickList`、脚本方法拾取浮层 `Popover_Tl2dEventMethodPicker`、互斥底栏 `Tl2dEventFooter` 及窄窗双行布局。 |
| `crates/me-editor/src/timeline_2d_actions/events.rs`（新增） | `<= 360` 行 | 维护 `EventSelection { tick, sub_index }`、前后定位跳转、事件增删、同刻度 `[↑]/[↓]` 重排、水平非覆盖追加拖移、`duration_ticks` 缩减同步钳制、6 步保存前校验与 `History<AnimationClip2D>` 单笔撤销。 |
| `crates/me-editor/src/inspector_anim2d_events.rs`（新增） | `<= 280` 行 | 扩展 `Fold_AnimPlayer2D` 槽位事件接收状态摘要、`*.anim2d.ron` 容错加载诊断卡 `ClipEventLoadDiagCard`、Animator 状态侧栏事件速览与转移截断提示及 `200 px` 窄栏卡片。 |
| `crates/me-editor/src/headless_anim2d_events.rs`（新增） | `<= 460` 行 | 承载 `me-editor --nographics --verify-animation-events <out_dir>`，验证 `UE-AE-01 ~ UE-AE-06` 界面交互门禁与上游场景 `(1)`～`(9)` 事件顺序及次数真值。 |
| 既有宿主文件薄委托 | 各净增 `<= 12` 行 | `timeline_2d_panel.rs`（现 `389` 行）、`timeline_2d_actions.rs`（现 `348` 行）、`inspector_anim2d.rs`（现 `303` 行）做子模块导出与单行挂载调用。 |

### 0.3 三条强制自绘与预览隔离铁律

1. **装饰子节点 `"::"` 命中冒泡铁律**：所有事件旗帜（`Tl2dEventMarker_{tick}`）、同刻度计数胶囊、方法下拉条目与自愈按钮内部的旗杆、旗面、图标和文本节点名称**必须包含 `"::"`**（如 `"Tl2dEventMarker_15::pole"`、`"Tl2dEventMarker_15::count"`、`"Btn_Tl2dEventMoveUp::lbl"`），保证点击 `100%` 冒泡至父交互节点。
2. **`<= 4.0 px` 细条显式 `corner_radius: 0.0` 铁律**：`1.0 px` 旗帜竖杆、`1.5 px` 播放头游标线、`1.0 px` 面板分隔线与诊断卡左侧 `2.0 px` 色条**必须显式设置 `corner_radius: 0.0`**，严防 `SDF_UI_WGSL` 圆角丢弃细片元。
3. **编辑预览零脚本副作用与双域撤销物理隔离铁律**：在非全局运行态（`!state.is_playing`）下，一切 Scrub 拖拽、局部 `Preview` 播放与单步 `◂/▸` **严禁启动 `QuickJsVm`、严禁调用任何 JS 方法、严禁修改场景 `World` 或置位 `state.scene_dirty`**；事件增删改重排仅写入 `History<AnimationClip2D>`（标亮 `Clip *`），槽位绑定与组件补挂仅写入场景 `TransactionLog`（标亮 `Scene *`）。

---

## 1. 事件标记创建、选择定位与同刻度多标记顺序规范

### 1.1 置顶事件子轨（Pinned Event Sub-Track）布局解剖

在 [timeline_2d_panel.rs](../../crates/me-editor/src/timeline_2d_panel.rs) 的 `Timeline2dRuler`（高 `27.0 px`）正下方、`Tl2dTracks` 垂直滚动视口正上方插入固定高 **`EVENT_ROW = 22.0 px`** 的常驻事件带（不随属性轨道上下滚动而隐藏）：

```text
宽窗 Timeline 2D (w >= 640px, headers = 280px · 以 ForwardLoop.anim2d.ron 为例)
========================================================================================
[Clip *] [● Preview] [◂][▶][▸] [○ Auto-Key] TPS[60] Dur[60] [Loop] [Dopesheet] [+Track▾][Save Clip]
----------------------------------------------------------------------------------------
ForwardLoop.anim2d               | 0          15          30          45          60
---------------------------------+------------------------------------------------------
⚡ Events (5)  [◂ Ev][Ev ▸][+Ev] | ⚑          ⚑⚑×2        ⚑                       ⚑
=================================+============|=========================================
🔒 Slot 0 → Self (PlayerHost)    |            |
Slot 1 → HeroSprite        [+Trk]| [#1        |][#2       ][#3        ][#4        ]
Slot 2 → HudBanner         [+Trk]| ♦──────────┼♦──────────♦───────────────────────♦
----------------------------------------------------------------------------------------
Tl2dEventFooter (选中 Tick 15 · 同刻度第 1/2 条):
[Order #1/2 @ T15 ▾] [‹][›] [↑][↓] [+Same] | Tick[15] Slot[0:Self ▾] Fn[onComboWindow  ][▾] Param[Int ▾][2  ] [🗑]
========================================================================================
```

1. **三种新建事件标记方式（单剪辑上限 `MAX_CLIP_EVENTS_2D = 1024`）**：
   - 点击左栏 `Btn_Tl2dAddEvent ("[+Ev]")` 或在 `FocusPanel::Timeline` 按快捷键 **`E`**：在当前游标 `tick = state.anim2d.cursor` 末尾插入新事件 `(tick, slot: 0, function: "onAnimEvent", param: None)` 并自动选中聚焦 `Input_Tl2dEventFunc`。
   - 双击 `Tl2dEventLane` 任意空白位置 `x`：按 `round((x / lane) * duration_ticks)` 吸附整数 `tick` 新建标记并对齐游标。
   - 点击底栏 `Btn_Tl2dEventAddSameTick ("[+Same]")`：在当前已选事件所在的同一 `tick` 尾部追加新事件（序号设为 `K`）。
   - 当 `clip.events.len() >= 1024` 时，新建按钮置灰并在状态栏提示 `"Maximum 1024 events per clip reached"`。

### 1.2 标记选择、互斥焦点与前后快速定位

1. **与属性轨关键帧互斥选中**：
   - `Timeline2D` 维护 `event_selection: Option<EventSelection>`（`EventSelection { tick: u32, sub_index: usize }`）。
   - 点击 `Tl2dEventMarker_{tick}` 选中该刻度事件（从其他刻度切入时置 `sub_index = 0`），同时清空属性轨 `selection: Option<KeySelection>` 并将底部栏切换为 **`Tl2dEventFooter`**，同步调用 `seek(tick)` 将预览播放头对齐至该刻度。点击下方属性轨或关键帧则清空 `event_selection` 切回 `Tl2dKeyFooter`。
2. **全序前后事件跳转（`Btn_Tl2dPrevEvent` / `Btn_Tl2dNextEvent`）**：
   - 点击 `[◂ Ev]` / `[Ev ▸]`（或按键盘 `[` / `]`）：沿 `(tick, sub_index)` 词典序在全剪辑事件间逐条跳转——若当前刻度有 2 条事件且位于 `#1/2`，按 `[Ev ▸]` 先切至同刻度 `#2/2`，再按一次跳至下一事件刻度（如 `T0 -> T15(#1) -> T15(#2) -> T30 -> T60`），每次跳转同步更新播放头 `cursor` 与视口预览姿态。

### 1.3 同刻度多标记簇（`×{K}`）、派发顺序重排与非覆盖拖移

1. **同刻度簇旗帜视觉表达（$K \ge 2$）**：
   - 当同一整数 `tick` 存在 $K \ge 2$ 条事件时，`Tl2dEventMarker_{tick}` 绘制双层错位旗面（偏移 `+3.0 px`）并在右侧紧贴渲染胶囊角标 `Tl2dEventMarker_{tick}::count ("×{K}")`。若该簇内任一子事件存在接收槽／函数告警，旗面外沿叠加琥珀提示点；若存在保存阻断语法错误，叠加绯红提示点。
   - **重复单击循环检视**：对当前已选中的簇旗帜再次单击（位移 `< 3.0 px`），`sub_index` 按 `(sub_index + 1) % K` 循环步进，画布上方浮现紧凑气泡 `"[#2/2] Slot 0 · onComboWeight(0.75)"`。
2. **同刻度确定性派发顺序编辑（1:1 映射运行时 `idx` 升序）**：
   - **底栏直调**：`Tl2dEventFooter` 左侧提供子项切换钮 `Btn_Tl2dEventSubPrev ("‹")` / `Btn_Tl2dEventSubNext ("›")` 与顺序移动钮 **`Btn_Tl2dEventMoveUp ("↑")`**（将当前事件在同刻度内前移一位，`sub_index == 0` 时置灰）、**`Btn_Tl2dEventMoveDown ("↓")`**（后移一位，末项置灰）。
   - **同刻度顺序浮层（`Popover_Tl2dSameTickList`）**：点击底栏左侧 **`Btn_Tl2dEventClusterBtn ("Order #{sub+1}/{K} @ T{tick} ▾")`** 或右键点击簇旗帜，弹出宽 `280 px` 的同刻度清单浮层，按实际运行时派发先后列出 `#1 .. #K` 全部条目（显示 `#序 · Slot · fn(param)`、行内 `[↑][↓][🗑]`），点击任一行直接定位编辑。
3. **水平拖移“尾部非覆盖追加”契约（防误删同帧事件）**：
   - 按住事件旗帜（当 $K \ge 2$ 时仅移动当前选中的 `sub_index` 那一条；按住 `Shift` 拖旗帜则整簇 $K$ 条一起平移）水平移动 `>= 3.0 px` 进入整数刻度吸附预览 `dragged_event_tick`。
   - 若目标刻度 `to_tick` 已有 $M \ge 1$ 条事件，游标上方显示青蓝胶囊 **`Append as #{M + 1} @ Tick {to_tick}`**——松手后将该事件追加至 `to_tick` 队列末尾（`sub_index = M`），**严禁像连续属性关键帧那样覆盖抹除 `to_tick` 原有事件**！
   - 拖拽中途按 `Escape` 或窗口失焦立即取消拖移回原刻度且 **`0` 笔撤销记录**；正常松手若 `(tick, sub_index)` 发生变化则合并提交 **`1` 笔** `History<AnimationClip2D>` 记录。
4. **缩减 `duration_ticks` 同步保序钳制**：
   - 当用户将 `Input_Tl2dDurationTicks` 改小至 `< max(max_key_tick, max_event_tick)` 时，顶部黄色确认条 `Tl2dDurationConfirm` 文案明确汇总 `"Clamp N keys & M events > Tick {new_dur} to Tick {new_dur}"`；点击 `Btn_Tl2dClampDuration` 在**同一笔 Clip 撤销记录**内将越界事件统一钳制至 `new_dur` 并保持其原有相对先后次序（单次 `Ctrl+Z` 完整还原原时长与各事件原刻度）。

---

## 2. 脚本接收槽绑定、方法拾取校验与失效／熔断反馈规范

### 2.1 `Tl2dEventFooter` 四字段编辑与公共方法拾取器

| 字段控件 ID | 标签与输入形态 | 实时校验与智能辅助行为 |
| :--- | :--- | :--- |
| `Input_Tl2dEventTick` | `Tick`（整数框 `0..=duration_ticks`） | 提交后若跨刻度移动，自动插入目标刻度尾部并保持选中；非整数或负数回退原值。 |
| `Pick_Tl2dEventSlot` | `Slot`（下拉框：`0:Self` \| `1..N:<Name>` \| `+ New Slot…`） | 与属性轨道共享 `AnimationPlayer2D.bindings`。选 `+ New Slot…` 自动分配最小未用正整数槽号并在 Inspector 聚焦该槽供绑实体。 |
| `Input_Tl2dEventFunc`<br/>`Btn_Tl2dPickEventFunc` | `Function`（ASCII 标识符输入框 + `[▾]` 拾取钮） | • 点击 `[▾]` 打开 **`Popover_Tl2dEventMethodPicker`**：基于 `script_ui.schema` 扫描目标实体 `ScriptComponents.slots` 中全部启用脚本导出的公共实例方法，**自动过滤剔除 `Hook::ALL` 保留钩子（`onAwake`、`onEnable`、`onStart`、`onFixedUpdate`、`onUpdate`、`onDisable`、`onDestroy`、`onCanvasClick`、`onTriggerEnter2D` 等）及 `fields` 字段名**；多槽同名方法标注 `"2 slots (#0 → #1)"`。<br/>• 实时执行 6 步保存门禁校验：空串（`EmptyFunction`）、`> 64` 字节（`FunctionTooLong`）、非 `^[A-Za-z_$][A-Za-z0-9_$]*$`（`InvalidFunctionIdentifier`）或命中保留钩子名时，输入框描红框、弹出内联错误原因并禁用 `Btn_Tl2dSave`。 |
| `Pick_Tl2dEventParamKind`<br/>`Input_Tl2dEventParamVal` | `Param`（`None \| Int \| Float \| Bool \| String` + 对应值框） | • `Float`：输入 `NaN` / `Inf` 描红阻断保存；输入 `-0.0` 提交时自动规范化为 `0.0`。<br/>• `String`：右侧实时显示 UTF-8 字节计数 `"{len}/256 B"`；`> 256` 字节描红报 `StringParamTooLong` 并禁用保存。 |

### 2.2 六类目标失效与单槽运行期熔断的可视化诊断及自愈矩阵

编辑器在 **`Tl2dEventMarker`**、**`Tl2dEventFooter` 状态槽** 与 **`Fold_AnimPlayer2D` 绑定行** 三处同步展示接收链路健康度（对应上游场景 `(8) InvalidTargets` 与场景 `(9) FaultIsolation`）：

| 异常／状态类别 | 触发判定条件 | 视觉表现与 Console 纪律 | 一键定位／自愈动作（固定 ID） |
| :--- | :--- | :--- | :--- |
| **`BindingMissing`** | `event.slot >= 1` 未在宿主 `bindings` 注册（如 `InvalidTargets` `slot=3`） | 旗帜标琥珀 `⚠`，底栏显示 `⚠ Slot 3 Unbound`；Play 期首次命中记 **`1` 条去重 `WARN`**，后续循环静默跳过 | `Btn_Tl2dEventBindSlot ("Pick Entity…")`：单笔场景事务绑定目标实体并当帧消警。 |
| **`TargetMissing`** | 槽绑定指向已删实体 `Missing(#9999)`（如 `slot=1`） | 旗帜与 `Fold_AnimPlayer2D` 槽行标红 `! Missing (#9999)`（原地保留 `stable_id`）；Play 期仅 **`1` 条去重 `WARN`** | • 误删目标后按 **`1` 次场景 `Ctrl+Z`** 原地复活自动重连；<br/>• 或点击 `Btn_Tl2dRebindSlot_{slot} ("Rebind…")`。 |
| **`TargetInactive` / `PlayerInactive`** | 目标实体或祖先 `SceneActive == false`（如 `slot=2`） | 旗帜降为半透暗琥珀，底栏提示 `"Target Inactive (skipped while inactive)"`；Play 期首次命中记 **`1` 条去重 `WARN`** | `Btn_Tl2dSelectSlotTarget ("Select in Hierarchy")`：`0` 事务高亮定位该失活实体。 |
| **`NoEnabledScript`** | 目标存活激活，但未挂载 `ScriptComponents` 或全部脚本槽均未赋值／已禁用（如 `slot=4`） | 旗帜标琥珀 `⚠`，底栏提示 `"No enabled Script on '<Target>'"`；Play 期首次命中记 **`1` 条去重 `WARN`** | `Btn_Tl2dInspectTargetScripts ("Inspect Target Scripts")`：跳转选中目标实体并在 Inspector 闪亮 `+ Add Script`。 |
| **`MissingEventHandler`** | 目标有健康启用脚本，但均未定义 `event.function`（如 `onUndefinedHandlerX`） | 旗帜叠琥珀问号点，底栏显示 `"Handler 'onUndefinedHandlerX' not found"`；Play 期首次命中记 **`1` 条去重 `WARN`** | • `Btn_Tl2dPickEventFunc ("Pick Existing Method ▾")`；<br/>• `Btn_Tl2dCopyHandlerStub ("Copy Method Stub")`：复制标准签名 `onUndefinedHandlerX(param, eventCtx, ctx) {}` 并高亮脚本资产。 |
| **运行态单槽抛错回滚与熔断（`Faulted`）** | `Play` 期某匹配槽 `Slot i` 抛异常、越界、超时或返回 `Promise`（如 `FaultIsolation` `slots[0]` 抛 `"Slot0EventBoom"`） | **四维隔离可见反馈**：`Slot i` 私有写入原子 `ROLLBACK`、记 **`1` 条带源码行列号 `ERR`** 并标红 **`FAULTED`**（后续循环跳过 `Slot i` 零重复报错）；同体健康 `slots[1]` 显翠绿 `COMMIT` 正常改字，同步后续事件与全部 Sprite／Canvas 属性轨 100% 正常播放！ | 点击 `Fold_Script_{id}` 错误定位跳转脚本行；点击顶栏 `Stop` 当帧清除运行期 `Faulted` 熔断态，下次 `Play` 重新初始化。 |
| **外部损坏事件容错加载** | 磁盘 `.anim2d.ron` 含越界 `tick`、非法函数名或 `> 1024` 溢出项 | `from_ron` 保留全部有效 `tracks` 与合法事件，Timeline 顶部展开琥珀横幅 `Tl2dClipLoadDiagBanner` 汇总 `ClipEventDiagnostic2D` 跳过条数与原因 | `Btn_Tl2dDismissLoadDiag ("Acknowledge")`（重新点 `Save Clip` 时写出清洗后的合规资产）。 |

---

## 3. 编辑预览、暂停、拖动（Scrub）与运行态／Animator 表现规范

### 3.1 四种运行与预览模态的行为与视觉对照表

| 模态场景 | 时间轴与视口可见表现 | 脚本 VM 执行与世界／脏标保证 |
| :--- | :--- | :--- |
| **1. Edit 态拖动播放头（Scrubbing：正向／反向／往返，场景 `(6)`）** | 播放头 `Timeline2dPlayhead::line` 跟随鼠标移动，实时刷新 Sprite 切帧与 Canvas 预览姿态；当 `cursor == event.tick` 时，对应旗帜点亮翠绿 `CursorHit` 外环，`Scene / Game` 左上角 `Anim2dPreviewBanner` 追加只读徽章 **`⚡ T15: onComboWindow(2), onComboWeight(0.75) [Muted]`**。 | **JS 回调触发严格 `0` 次**（不启动 `QuickJsVm`，`PendingAnimationEvents2D` 长度恒为 `0`）；场景作者组件（如 `Status_EventText == "Edit:Ready"`）零改动，`scene_dirty` 与双域 Undo 栈零变化。 |
| **2. Edit 态局部预览播放与单步（`● Preview` `▶ / ◂ / ▸`，场景 `(6)`）** | 播放头按 `ticks_per_second` 循环或单步推进，扫过事件刻度时旗帜呈现 `180 ms` 翠绿脉冲并更新横幅最近命中预览文案。 | **JS 回调触发严格 `0` 次**；点击 `Exit Preview` 立即剥离预览覆盖还原作者姿态。 |
| **3. 全局 `Play`、运行期 `Pause / Resume` 与 `speed = 0`（场景 `(1)–(5)`）** | • `Enter Play`：顶栏显 `"Play Mode"` 只读锁定编辑，播放头实时追踪 `runtime_tick`，真实派发帧旗帜闪现 `150 ms` 品红脉冲。<br/>• **`Pause` / `speed = 0`**：播放头定格于冻结刻度，状态显 `"⏸ Paused @ T15"` 或 `"Speed = 0 (Frozen)"`；`Once` 播完显 `"⏹ Ended @ T60"`。 | • `Pause` 期间（含回调内 `setAnimationPaused(true)` 自下一子步起冻结）与 `speed == 0` 期间触发 **`0` 次**事件；`Resume` 从原 `swept_raw_tick` 左开续扫，**零重复触发暂停点事件**。<br/>• **`Stop` 完整还原**：销毁 VM、事件队列与熔断态，100% 还原作者场景、场景 Undo 栈、`pre_play_dirty`、未存 `Clip *` 历史栈、`event_selection` 及挂起的编辑预览刻度。 |
| **4. Animator 2D 状态切换与混合期（`Ctrl+9`，场景 `(7)`）** | • 选中状态节点：右侧检视栏在 `Motion (2D Clip)` 下方列出只读 `Clip Events (N)` 摘要（点击条目直跳 Timeline 对应 `tick`）。<br/>• 选中状态转移边：根据 `has_exit_time` 与 `blend_2d.duration_sec` 动态展示事件移交规则徽章。 | • `has_exit_time == true`（如 `0.5 -> T30`）：先扫源态 `(prev, 30]`（禁回环重入 `T0`），同子步切入目标态触发目标 `T0` 事件，源态 `> 30` 事件（如 `45:onIdleLate`）不触发。<br/>• `has_exit_time == false`：源态当步 `0` 事件，直切目标态触发 `T0`。<br/>• `duration_sec > 0` 交叉混合期：**主导目标状态独占派发事件**，退场源态仅贡献视觉插值权重。 |

---

## 4. 双域撤销重做与窄窗／`200 px` 极窄栏响应式规范

### 4.1 双域撤销重做与 `Delete` 防误删契约

1. **Clip 资产域单笔撤销（`History<AnimationClip2D>`）**：
   - 新建事件、删除事件、修改 `Tick / Slot / Function / Param`、同刻度 `[↑]/[↓]` 重排、拖拽事件旗帜松手追加、缩减 `duration_ticks` 钳制，每次操作精确向 `state.anim2d.documents[guid]` 压入 **`1` 笔快照**（点亮 `Clip *`，场景 `TransactionLog` 新增 `0` 笔，`state.scene_dirty` 不变）；重复输入完全相同的值不压栈；拖拽中途按 `Escape` 回滚且 **`0` 笔压栈**。
   - 当焦点位于 `FocusPanel::Timeline` 时：按 `Ctrl+Z / Ctrl+Y` 撤销／重做 Clip 事件与轨道修改，按 `Ctrl+S`（或点 `Btn_Tl2dSave`）校验通过后原子写回 `.anim2d.ron` 并保留原 `.meta` `AssetGuid` 不变。
2. **场景绑定域单笔撤销（`TransactionLog`）**：
   - 在 `Tl2dEventFooter` 或 `Fold_AnimPlayer2D` 执行 `Pick Entity…`、`Rebind…`、`+ New Slot…` 均封装为 **`1` 笔** `CanvasComponentEdit::AnimationPlayer2D` 场景事务，支持聚焦 Hierarchy／Inspector 时按 `Ctrl+Z / Ctrl+Y` 撤销重做。
3. **`Delete / Backspace` 焦点隔离硬红线**：
   - 当 `state.focus_panel == FocusPanel::Timeline` 且 `event_selection.is_some()` 时，按 `Delete` 或 `Backspace` **仅删除当前选中的那 `1` 条事件标记**（若同刻度剩余 $K - 1 \ge 1$ 条则自动选中相邻 `sub_index.min(K - 2)`），**严禁穿透删除 Hierarchy 中选中的 `AnimationPlayer2D` 宿主或目标场景实体**！

### 4.2 `880 × 640` 窄窗 Timeline 与 `200 px` 极窄 Inspector 像素预算

1. **窄窗 Timeline 2D（`w < 640 px`，覆盖 `880 × 640` 下的 `380..516 px` 面板宽）**：
   - 顶栏维持双行（`Tl2dTransport` + `Tl2dMetadata`）；左栏 `Tl2dEventHeader` 随轨道头同步收窄至 **`144.0 px`**，仅保留 `"⚡ Ev ({len})"` 与 `Btn_Tl2dAddEvent ("+Ev")`（宽 `34 px`），将 `[◂ Ev][Ev ▸]` 下移至底栏。
   - 当 `event_selection.is_some()` 且 `w < 640 px` 时，底部 `Tl2dEventFooter` 自动展开为双行（总高 **`50.0 px`**，控件高 `20.0 px`）：

```text
窄窗 Timeline 2D 事件底栏 (w = 478px, 双行高 50px · 零截断零重叠)
------------------------------------------------------------------------------
行1: [◂Ev][Ev▸] [#1/2@T15▾] [‹][›][↑][↓][+Same]  ⚠ Handler missing  [Stub][🗑]
行2: T[15 ] S[0:Self▾] Fn[onComboWindow     ][▾] P[Int▾][2       ]
------------------------------------------------------------------------------
```

   - 当面板极窄至 `380 px <= w < 440 px` 时，行 1 诊断文案缩略为图标徽章 `⚠`（悬停／聚焦弹 Tooltip 显示完整原因与完整函数名），确保全部操作按钮与输入框处于可视边界内且鼠标中心 `100%` 可命中。
2. **`200 px` 极窄 Inspector（`iw = 200.0 px`, 净宽 `inner_w = 184.0 px`）**：
   - `Fold_AnimPlayer2D` 中每个绑定槽拆为紧凑垂直卡片：首行 `Slot #{s}` + 状态徽标（`184 px`），次行实体拾取钮 `136 + 4 + Clear 44 = 184 px`，若该槽存在事件接收告警则第 3 行展开单列全宽 `184 × 22 px` 修复／定位按钮；`*.anim2d.ron` 只读资产检视器的事件清单每条拆为双行（`T{tick} · Slot {s}` / `fn(param)`），满足 `overflow_x == 0.0 px`。

---

## 5. 映射系统规格 9 大真值场景与编辑器门禁的可复现走查清单

### 5.1 对应系统规格 9 大场景事件顺序与次数真值的走查矩阵

基于上游规格 §5.1 原创确定性夹具包 `assets/animation-clip-events/`，在 Editor（`--nographics --verify-animation-events`）与独立 `me-player` 双端逐行核验结构化追踪日志 `AnimEvent(Slot|Warn|Summary)?2D`（双端输出必须逐字符 `0` 差异）：

| 场景编号与目标场景 | 可复现运行／预览操作 | 关键刻度事件触发先后顺序断言 | 精确次数真值（`AnimEventSummary2D`） |
| :--- | :--- | :--- | :--- |
| **(1) 正向单次播放**<br/>`ForwardOnce.mscene.ron` | 分别执行 `Play` 首帧 `F0` 检查，以及推进 `F0..F60` 全程（`Once, D=60`）。 | `F0`: `onClipStart("boot")`（`F1` 零重触 `T0`）$\to$ **`F15`: `onComboWindow(2)` 紧接 `onComboWeight(0.750000)`（同刻度 `idx` 升序）** $\to$ `F30`: `onBannerPulse(true)`（`slot=2`）$\to$ `F60`: `onClipTail(none)`。 | • `F0`: `steps=0 dispatched=1`<br/>• `F60`: **`steps=60 dispatched=5 slot_commits=5 slot_rollbacks=0 skipped=0 warnings=0`** |
| **(2) 多圈回环首尾序**<br/>`LoopMultiCycle.mscene.ron` | 执行 `Play` 推进 `F0..F125`（`Loop, D=60`，跨越两次回环点 `F60`、`F120`）。 | `F0: Start` $\to$ `F15: Window->Weight` $\to$ `F30: Pulse` $\to$ **`F60`: 先 `onClipTail`（第 0 圈尾）后 `onClipStart`（第 1 圈首）** $\to$ `F61..F74` `0` 触发 $\to$ `F75: Window->Weight` $\to$ `F90: Pulse` $\to$ **`F120`: 先 `onClipTail` 后 `onClipStart`** $\to$ `F121..F125` `0` 触发。 | **`steps=125 dispatched=11 slot_commits=11 slot_rollbacks=0 skipped=0 warnings=0`** |
| **(3A) 4倍速跨刻度不漏检**<br/>`LargeStepSpeed4.mscene.ron` | 在 `speed = 4.0` 下推进 `F0..F32`（每步跨 `4` 刻度，不直接踩中 `15` 或 `30`）。 | `F0: Start` $\to$ `F4(12..16]: Window->Weight` $\to$ `F8(28..32]: Pulse` $\to$ `F15(56..60]: Tail->Start` $\to$ `F19: Window->Weight` $\to$ `F23: Pulse` $\to$ `F30(116..120]: Tail->Start`。 | **`steps=32 dispatched=11 slot_commits=11 slot_rollbacks=0 skipped=0 warnings=0`** |
| **(3B) 16倍速单步跨多圈**<br/>`LargeStepMultiWrap.mscene.ron` | 在 `D=12, speed = 16.0` 下推进 `F0..F3`（每子步跨 `1.33` 圈）。 | `F0: Head`；`F1(0..16]: Mid->Tail->Head`；`F2(16..32]: Mid->Tail->Head->Mid`；**`F3(32..48]`: `Tail -> Head -> Mid -> Tail -> Head`（单子步双回环完整展开 5 事件）**。 | **`steps=3 dispatched=13 slot_commits=13 slot_rollbacks=0 skipped=0 warnings=0`** |
| **(4) `Once` 停火与重播**<br/>`OnceReplay.mscene.ron` | 推进 `F0..F90` 验证末帧停火，`F91` 调用 `ctx.replayAnimation` 续跑至 `F160`。 | `F0..F60` 触发 `5` 次；**`F61..F90` 停火触发 `0` 次**；`F91` 重置游标当步触发 `onClipStart` 并完整重跑第二轮 `5` 次，`F151..F160` 再次停火 `0` 次。 | • `F90`: `steps=90 dispatched=5`<br/>• `F160`: **`steps=160 dispatched=10 slot_commits=10 slot_rollbacks=0 skipped=0 warnings=0`** |
| **(5) 暂停恢复与零速率**<br/>`PauseResume.mscene.ron` | 推进 `F0..F30` 与 `F0..F80`（含 `ZeroSpeedActor(speed=0)` 及 `F15` 回调自暂停、`F31` 恢复）。 | `ZeroSpeedActor` 全程 **`0` 次**；`PlayerHost` 在 `F15` 的 `onComboWindow` 内调 `setAnimationPaused(true)`，同刻度后续 `onComboWeight` 照常完成（累计 `3` 次），**`F16..F30` 冻结 `0` 次**，`F31` 恢复不重触 `0/15`，于 `F45: Pulse`、`F75: Tail` 触发。 | • `F30`: `steps=30 dispatched=3`<br/>• `F80`: **`steps=80 dispatched=5 slot_commits=5 slot_rollbacks=0 skipped=0 warnings=0`** |
| **(6) 编辑态拖动与预览静默**<br/>`ForwardOnce.mscene.ron`（Edit） | 在 Edit 态对标尺执行 `0 -> 60 -> 0 -> 15 -> 45` 往返 Scrub，再点 `● Preview ▶` 播放 2 圈。 | 视口姿态、旗帜翠绿 `CursorHit` 外环与 `Anim2dPreviewBanner` 只读事件提示实时更新；`PendingAnimationEvents2D` 恒空，**JS 回调执行严格 `0` 次**，`Status_EventText == "Edit:Ready"`，`scene_dirty == false`。 | Edit 态 **`0` 条 `AnimEvent*2D` 派发**，`0` 脚本调用，`scene_dirty == false` |
| **(7) Animator 状态转移**<br/>`AnimatorSwitch.mscene.ron` | 推进 `F0..F70` 验证 `exit_time=0.5`（`G2`）与条件硬切 `ForceAttack`（`G1`）。 | `F0: Idle/onIdleBegin` $\to$ `F15: Idle/onIdleBreath` $\to$ **`F30(G2)`: 先 `Idle/onIdleExitReady(30)` 后 `Attack/onAttackStart(0)`**（`onIdleLate(45)` 截断 `0` 次，`Slot 2` 同步归还 `(0,0)`；`G1` 条件分支在 `F30` 仅触发 `onAttackStart`）$\to$ `F42: onAttackHit(12)` $\to$ `F60: onAttackEnd` $\to$ `F61..F70` 停火。 | G2：`steps=70 dispatched=6 slot_commits=6 slot_rollbacks=0 skipped=0 warnings=0`；G1：`steps=70 dispatched=5 slot_commits=5 slot_rollbacks=0 skipped=0 warnings=0` |
| **(8) 目标失效单次去重**<br/>`InvalidTargets.mscene.ron` | 推进 `F0..F95`（3 圈又 5 刻度，覆盖 `TargetMissing / TargetInactive / MissingHandler / BindingMissing / NoEnabledScript`）。 | 健康槽在 `F0(1), F30(2,3), F60(4,5), F90(6,7)` 正常触发 `7` 次；第 0 圈 `F10/F15/F20/F25(×2)` 输出 `warn_seq=1..5` 共 **`5` 条 `WARN`**；第 1、2 圈重复跨越 10 次**新增告警 `0` 条**，Sprite 切帧全程正常。 | **`steps=95 dispatched=7 slot_commits=7 slot_rollbacks=0 skipped=15 warnings=5`** |
| **(9) 单槽抛错回滚熔断**<br/>`FaultIsolation.mscene.ron` | 推进 `F0..F60`（2 圈，同体 `slots[0]` 写脏值后抛错、`slots[1]` 正常写值）；随后执行 `Stop -> Play` 重跑。 | `F15`: `slots[0]` **`ROLLBACK ops=2`**（`Guard_StatusText` 保原值 `"Guard:CleanInit"`，记 `1` 条 `ERR` 并熔断），同体 `slots[1]` **`COMMIT ops=1`** 写入 `"Slot1:OK#1@T15:impact"`；`F20` 触发 `onBannerFollowUp`；第 2 圈 `F45` 跳过熔断 `slots[0]`（**`0` 新 `ERR`**）并执行 `slots[1]` `#2`；`Stop -> Play` 后熔断重置可重现首圈行为。 | **`steps=60 dispatched=4 slot_commits=4 slot_rollbacks=1 skipped=0 warnings=0`** |

### 5.2 编辑器交互、撤销与窄窗专项门禁表（`UE-AE-01`～`UE-AE-06`）

| 门禁编号 | 核验维度 | 可复现操作步骤与精确通过判据 |
| :--- | :--- | :--- |
| **`UE-AE-01`** | 选择、前后定位与互斥底栏 | 打开 `ForwardOnce.anim2d.ron`，依次点击 `[Ev ▸]` 遍历 `T0 -> T15(#1) -> T15(#2) -> T30 -> T60` 再按 `[◂ Ev]` 逆向返回；点击属性轨菱形键再点回事件旗帜：播放头 `cursor` 精确跟随，底栏在 `Tl2dEventFooter` 与 `Tl2dKeyFooter` 间无残留互斥切换。 |
| **`UE-AE-02`** | 同刻度 `×K` 重排与拖移非覆盖追加 | 在 `T15`（`×2`）点击 `Btn_Tl2dEventMoveDown` 交换 `onComboWindow` 与 `onComboWeight` 顺序，进入 `Play` 断言 `F15` 派发次序反转；撤回后将 `T30` 的 `onBannerPulse` 拖至 `T15` 松手：断言 `T15` 变为 **`×3`**（尾部追加为 `#3`，绝未覆盖原 2 条），按 `1` 次 `Ctrl+Z` 精确恢复 `T15(×2) + T30(×1)`。 |
| **`UE-AE-03`** | 方法拾取过滤与非法输入阻断保存 | 打开 `Popover_Tl2dEventMethodPicker` 确认列出公共导出方法且不含 `onUpdate / onAwake` 等保留钩子；依次输入空函数名、`"bad-name"`、`"onUpdate"`、`NaN` 浮点及 `260 B` 超长字符串：`Save Clip` 全部置灰阻断且磁盘 `.anim2d.ron` `0` 字节改动；输入 `-0.0` 保存后写出规范 `+0.0`。 |
| **`UE-AE-04`** | 失效槽一键自愈与误删实体 `Ctrl+Z` 重连 | 在 `InvalidTargets.mscene.ron` 点击 `Btn_Tl2dEventBindSlot` 补绑 `Slot 3`（记 `1` 笔场景事务并消警）；在 Hierarchy 删除 `Slot 5` 目标实体使槽变 `Missing(#id)`，按 `1` 次场景 `Ctrl+Z` 后实体复活并自动恢复事件接收就绪态。 |
| **`UE-AE-05`** | 双域撤销隔离、`Delete` 防误删与 `Stop` 还原 | 在预留 `scene_dirty == false` 下增改删事件并测试拖拽中途按 `Esc`：Clip 历史栈准确单步增减、`Esc` `0` 入栈、`scene_dirty` 恒为 `false`；聚焦 Timeline 按 `Delete` 仅删选中事件而宿主实体完好存活；未存 `Clip *` 且选中 `T15(#2)` 暂停预览下执行 `Play -> Stop`，`Clip *`、`T15(#2)` 选中态与 `scene_dirty == false` 100% 恢复。 |
| **`UE-AE-06`** | `880 × 640` 窄窗、`200 px` 窄栏与自绘铁律 | 在 `880 × 640`（Timeline 宽 `380..478 px`、Inspector 宽 `iw = 200.0 px`）遍历事件头、双行 `Tl2dEventFooter`、同刻度浮层与 `Fold_AnimPlayer2D`：全控件 `overflow_x == 0.0 px`、中心 `100%` 可命中、装饰子节点全含 `"::"`、全部 `<= 4.0 px` 细条 `corner_radius == 0.0`。 |

- **零残留自清理纪律**：所有自动化回执、追踪日志与离屏 PNG 一律输出至 `tmp/docs-artifacts/testing-batches/animation-clip-events/<run_id>/`，并在验证脚本 `try ... finally` 块内强制终止子进程、递归删除临时目录与打包产物，严禁污染 `docs/` 或残留构建缓存。
