# Canvas 键盘与手柄焦点导航规格

- **任务编号**：`task_177ad0ca`
- **所属分期**：[unity-capability-roadmap.md](unity-capability-roadmap.md) Phase 2B（Canvas 交互事件与多设备焦点导航闭环）
- **前置规格**：[canvas-2d-mvp.md](canvas-2d-mvp.md) · [canvas-render-modes-and-input.md](canvas-render-modes-and-input.md) · [canvas-mask-scroll-input.md](canvas-mask-scroll-input.md) · [canvas-auto-layout.md](canvas-auto-layout.md) · [script-component-lifecycle.md](script-component-lifecycle.md)
- **代码核对基线**：`rewrite/v2`（`SCENE_SCHEMA_VERSION = 8` / `MSCENE08`，`scripts/check-arch.py` 单文件软上限 `600` 行、无环 DAG、物理零 ECS 隔离）

---

## 1. 现状核对、模块边界与双端输入接线

### 1.1 现有源码核对与缺口清单

| 模块与源码路径 | 已实现能力核对 | 待补齐缺口 |
| --- | --- | --- |
| `crates/me-platform/src/input.rs`<br/>`crates/me-platform/src/window.rs` | 提供 `KeyCode`、`MouseButton`、`Modifiers`、`ImeState`、`InputState` 与 `PlatformEvent`；`begin_frame` 每帧清空按键边沿、`ime.committed` 与 `typed_chars`。 | 1. `KeyCode::from_winit` 缺少 `Home`、`End`、`NumpadEnter` 及右侧修饰键，且 `me-editor/src/game_input.rs` 维护了重复私有映射。<br/>2. `InputState` 缺少 `is_key_just_released`、`is_mouse_just_released` 与只读边沿迭代器。<br/>3. 平台层缺少手柄标识、按钮、左摇杆状态与热插拔事件定义。 |
| `crates/me-scene/src/canvas.rs`<br/>`crates/me-scene/src/format.rs`<br/>`crates/me-scene/src/transaction.rs` | 持久化 `UiCanvas`、`RectTransform`、`UiImage`、`UiText`、`UiButton`、`UiLayoutGroup`、`UiLayoutElement`；当前为 `MSCENE08`，保留 `v2..=v7` 冻结解码器。 | 1. `format.rs`（`591` 行）与 `transaction.rs`（`599` 行）逼近 `600` 行软上限，新增绑定与升级逻辑必须拆入子模块。<br/>2. 需将相机专用 `CanvasCameraBinding` 泛化为通用同场景引用 `CanvasEntityBinding`。<br/>3. `UiCanvas` 缺少 `first_selected` 与 `send_navigation_events`；缺少 `UiNavigation` 组件与 `UiButton.focused_color`。 |
| `crates/me-ui/src/pointer.rs` | 提供无 ECS 的 `PointerAction`、`ButtonState` 与 `ButtonPointer<T>`。 | 缺少无 ECS 的方向几何评分、5 级同分仲裁、`Tab` 阅读序环绕与视觉状态合成函数。 |
| `crates/me-ui-bridge/src/canvas.rs`<br/>`crates/me-ui-bridge/src/canvas_input.rs`<br/>`crates/me-ui-bridge/src/canvas_draw.rs` | `CanvasRuntime` 管理单视图 `CanvasFrame`、指针捕获路由 `route_pointer`、取消队列与 `draw_commands`。 | 1. `Cargo.toml` 需将 `me-platform` 提升至正式 `[dependencies]`。<br/>2. `CanvasRuntime` 缺少统一键盘／IME／手柄帧入口 `CanvasNavInput`、单一活动焦点 `focused_entity`、确认锁存 `SubmitLatch`、摇杆迟滞与连发计时器及焦点失效自动恢复链。 |
| `crates/me-editor/src/game_input.rs`<br/>`crates/me-editor/src/keyboard.rs`<br/>`crates/me-editor/src/main.rs` | `game_pointer` 校验 `is_playing && !is_paused && !tools.frame_dbg.frozen(2)` 后捕获左键并置 `FocusPanel::Game`。 | 1. `flush_game_input` 尚未把键盘导航、IME 与手柄输入送入 `CanvasRuntime`，且在 UI 消费前即克隆了 `GameInputState`。<br/>2. `keyboard.rs` 漏判 `!state.tools.frame_dbg.frozen(2)`，且 `handle_ime_commit` 同时写 `ime.committed` 与 `typed_chars` 会造成双倍上屏。<br/>3. `Escape` 与 `Shift+Space` 需接入三级取消门控与文本编辑态保护。 |
| `crates/me-player/src/main.rs`<br/>`crates/me-player/src/canvas.rs` | `PlayerWindowApp` 驱动窗口与左键指针；`PlayerCanvas` 执行离屏 `--canvas-event-script`。 | `PlayerWindowApp` 未采集完整键盘边沿、修饰键、`WindowEvent::Ime` 与手柄输入；`ScriptEvent` 需扩展导航分相按键、手柄与虚拟毫秒步进原语。 |

### 1.2 六大 Crate 职责切分与 `scripts/check-arch.py` 合规边界

所有新增与拆分文件严格控制在 **单文件 `<= 600` 行**，遵守无环 DAG、底座零 ECS 依赖与热路径零 `serde_json`：

| Crate | 层级与依赖红线 | 职责边界与子模块切分（单文件 `<= 600` 行） |
| --- | --- | --- |
| `me-platform` | Layer 2；仅依赖 `me-base`、`winit`；**零 ECS、零 `serde_json`** | 1. `src/input.rs`：补齐 `Home / End / NumpadEnter / ShiftRight / ControlRight / AltRight` 及 `KeyCode::from_winit` 全键位映射；公开 `is_key_just_released`、`is_mouse_just_released`、边沿迭代器与 `clear_all_holds`。<br/>2. 新增 `src/gamepad.rs`：定义 `GamepadId`、`GamepadButton`、`GamepadButtonSet`、`GamepadState`、`NavDirection`、左摇杆死区迟滞状态机 `StickCardinalState` 与连发节拍器 `DirectionRepeatState`。 |
| `me-ui` | Layer 3；依赖 `me-base`、`me-platform`、`me-gpu`；**零 ECS、零 `serde_json`** | 1. 新增 `src/focus_nav.rs`：以纯泛型 ID 与 `UiRect` 实现 `Tab / Shift+Tab` 锚定行带阅读序环绕、四向锥角准入、闭式几何评分、`Horizontal / Vertical` `wrap_around` 及 5 级严格全序同分仲裁。<br/>2. `src/pointer.rs`：新增 `SelectableVisualState`（`Normal / Hovered / Focused / Pressed / Disabled`）及单调优先级合成函数。 |
| `me-scene` | Layer 3；依赖 `me-base`、`me-ecs`、`me-app`、`serde`、`ron`、`rkyv` | 1. 新增 `src/canvas_navigation.rs`：定义通用 `CanvasEntityBinding`、`RuntimeCanvasEntityBinding`、`NavigationMode`、`UiNavigation` 与 `SerializedUiNavigation`。<br/>2. `src/canvas.rs`：将 `CanvasCameraBinding` 设为 `CanvasEntityBinding` 别名；为 `UiCanvas` 增加 `first_selected` 与 `send_navigation_events`；为 `UiButton` 增加 `focused_color`。<br/>3. 新增 `src/format/canvas_bindings.rs`：承载跨实体引用两遍解析、删除事务降级 `Missing(stable_id)`、撤销重连与历史按钮配色兼容升级。 |
| `me-ui-bridge` | Layer 4；正式依赖 `me-platform`、`me-ui`、`me-scene`、`me-ecs`、`me-app`、`me-script` | 1. 新增 `src/canvas_nav_input.rs`：定义统一输入帧 `CanvasNavInput`、输出回执 `CanvasNavOutput`、输入消费掩码与 `CanvasImeRequest`。<br/>2. 新增 `src/canvas_focus.rs`：维护 `focused_entity`、`editing_input`、`submit_pressed`、`last_focus_snapshot`，驱动首帧默认落焦、空焦点唤醒、导航跳转、单次确认、三级取消、同帧失效恢复与 `ScrollRect` 自动露出。<br/>3. `src/canvas_draw.rs`：按 `SelectableVisualState` 渲染焦点与按压乘算色。 |
| `me-editor` | Layer 5；宿主编辑器 | 新增 `src/game_nav_bridge.rs`：统一 `game_live` / `game_captured` 谓词，按 L1–L6 顺序路由指针与 `CanvasNavInput` 后再写 `GameInputState`，落实快捷键隔离、三级 `Escape` 与宿主 `ime_cursor_area` 换算；提供 `--nographics --verify-canvas-focus <输出目录>`。 |
| `me-player` | Layer 5；独立播放器 | 扩展 `src/main.rs`（或拆分 `src/window_input.rs`）与 `src/canvas.rs`：窗口循环与离屏 `--canvas-event-script` 共用 `CanvasRuntime::route_nav_input` 唯一入口。 |

### 1.3 统一输入协议 `CanvasNavInput` 与双端接线

#### 1.3.1 统一帧输入与输出结构（`me-ui-bridge`）

Editor `Game` 视口（`view_id = 2`）与独立 `me-player`（`view_id = 1`，含窗口与离屏事件脚本模式）必须调用同一个 `CanvasRuntime::route_nav_input` 接口，禁止在宿主侧复制焦点状态机：

```rust
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CanvasImeRequest {
    pub allowed: bool,
    /// 宿主窗口物理像素坐标系下的光标矩形 [x, y, width, height]。
    pub cursor_area_px: Option<[f32; 4]>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct CanvasNavInput {
    /// 未乘算 time_scale 的真实帧间隔（秒，有限且 >= 0.0；time_scale = 0 暂停菜单下连发照常工作）。
    pub unscaled_dt_sec: f32,
    pub modifiers: me_platform::Modifiers,
    pub keys_down: Vec<me_platform::KeyCode>,
    /// 本帧首次物理按下边沿（已剔除 OS KeyEvent.repeat == true 的伪边沿）。
    pub keys_just_pressed: Vec<me_platform::KeyCode>,
    pub keys_just_released: Vec<me_platform::KeyCode>,
    /// 常规可打印字符（不含控制字符、不含 Ctrl/Alt/Super 组合，且与 ime_committed 严格分离）。
    pub typed_chars: String,
    pub ime_preedit: Option<(String, Option<(usize, usize)>)>,
    pub ime_committed: String,
    pub gamepads: Vec<(me_platform::GamepadId, me_platform::GamepadState)>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct CanvasNavOutput {
    pub clicks: Vec<CanvasClick>,
    pub layout_changed: bool,
    pub cancel_consumed: bool,
    pub ime_request: CanvasImeRequest,
}
```

#### 1.3.2 双端统一数据流

```mermaid
flowchart LR
    subgraph Editor["me-editor (Game 视口 ID = 2)"]
        EW["winit WindowEvent + 手柄轮询"] --> EG["门控: is_playing && !is_paused && !frame_dbg.frozen(2)"]
        EG -->|"game_input.captured && FocusPanel::Game"| EFlush["1. flush_game_pointer<br/>2. route_nav_input<br/>3. 掩码裁剪写入 GameInputState"]
    end

    subgraph Player["me-player (视图 ID = 1)"]
        PW["PlayerWindowApp 窗口 + 手柄"] --> PQueue["CanvasEvent 顺序流"]
        PS["--canvas-event-script (RON)"] --> PQueue
        PQueue --> PFlush["1. route_pointer<br/>2. route_nav_input<br/>3. 掩码裁剪写入 GameInputState"]
    end

    EFlush --> CR["me-ui-bridge::CanvasRuntime<br/>(单一焦点 / 编辑态 / 单次确认锁 / 连发计时器 / 失效恢复)"]
    PFlush --> CR
    CR --> Out["CanvasNavOutput + 同帧 layout_frame 刷新"]
```

#### 1.3.3 Editor `Game` 视口门控、刷新顺序与快捷键隔离矩阵

1. **统一门控谓词**：
   - `game_live(state)`：`state.is_playing && !state.is_paused && !state.tools.frame_dbg.frozen(2)`；
   - `game_captured(state)`：`game_live(state) && state.game_input.captured && state.focus_panel == FocusPanel::Game`。
   - 仅当 `game_live(state)` 为真且鼠标左键在 `"game_view"` 槽内按下时建立捕获（同步清理编辑器面板输入框焦点）；`Ctrl+2` 切换标签页只改 `FocusPanel::Game`，不自动置 `captured = true`。在 `"game_view"` 外部按下任意鼠标键、切离 `Game` 面板或视口不可见时立即调用 `release_game_input()`。
2. **每帧刷新强制顺序（`EditorState::flush_game_input`，`app.tick` 之前）**：
   1) 先执行 `flush_game_pointer(app)` 按采样时序路由本帧指针事件；
   2) 若 `game_captured(self)` 为真，构造 `CanvasNavInput`（修复 `keyboard.rs::handle_ime_commit`：捕获态下仅写 `ime.committed`，**禁止同时追加至 `typed_chars`**），调用 `CanvasRuntime::route_nav_input`；
   3) 若 `output.layout_changed == true`，立即重算 `sync_game_slot(app, slot)`；
   4) 按 L1–L5 返回的消费掩码从当帧输入快照中剔除已被 UI 消费的按键、滚轮与点击边沿，**最后将过滤后的净余快照写入 `GameInputState`**，杜绝点按钮或按 `Space` 确认 UI 时同帧误触游戏角色开火／跳跃；
   5) 同步 `output.ime_request` 至宿主窗口 `set_ime_allowed` / `set_ime_cursor_area`，最后执行 `platform.begin_frame()`。
3. **Editor 快捷键隔离表（当 `game_captured == true` 时）**：

| 按键或组合键 | 无 `UiInputField` 处于 `Editing` | `UiInputField` 处于 `Editing / Composing` | 隔离规则 |
| --- | --- | --- | --- |
| `Ctrl+P` / `Ctrl+Shift+P` / `Ctrl+Alt+P` | **Editor 全局拦截**（Stop / Pause / Step） | **Editor 全局拦截**（先清理编辑态再切换播控） | 保证开发者随时可控播控；被拦截键记入屏蔽集，释放沿不漏入游戏。 |
| `Ctrl+1..5` / `Ctrl+8` | **Editor 全局拦截**（切换面板／Frame Debugger） | **Editor 全局拦截**（离开 `Game` 时释放捕获与 IME） | 面板切换保持全局可达。 |
| `Shift+Space` | **Editor 拦截**（最大化／还原 `game_view`，保持捕获） | **转发至 `CanvasRuntime`**（输入大写／空格，不缩放面板） | 防止输入框打字按 `Shift+Space` 误放大视口。 |
| `Escape` | 先关编辑器浮层 $\to$ 若 `CanvasRuntime` 第 3 级取消未消费则调用 `release_game_input()` | **转发至 `CanvasRuntime`**（第 1 级清 `preedit`；第 2 级回滚 `original_text` 退回 `Selected`，**保持 `captured = true`**） | 再次按 `Escape`（已无 `Editing`）才释放 `Game` 视口捕获。 |
| `Ctrl+S`、`Ctrl+Z/Y/D/N/R`、`Ctrl+A/C/V/X` | **完全屏蔽 Editor 保存告警、场景撤销与实体剪贴板** | **完全屏蔽 Editor 操作**，`Ctrl+A/C/V/X` 驱动输入框文本选区剪贴板 | 彻底杜绝游戏内按键污染场景或撤销栈。 |
| `W/A/S/D/Q/E/R/T`、`Space`、`Delete`、`Backspace`、`F2`、`Tab`/`Shift+Tab`、`Arrow*`、`Enter`、`Home/End`、手柄 | **完全屏蔽 Editor 漫游、Gizmo、删实体与面板跳转**，送入 `CanvasNavInput` | **完全屏蔽 Editor 快捷键**，送入 `CanvasNavInput` | OS `KeyEvent.repeat == true` 不入 `keys_just_pressed`。 |

#### 1.3.4 独立 `me-player` 窗口与离屏事件脚本接线

1. **窗口模式（`PlayerWindowApp`）**：维护 `InputState`，通过统一的 `KeyCode::from_winit` 采集 `!event.repeat` 真实物理边沿、`ModifiersChanged`、`WindowEvent::Ime`（`Commit` 仅写 `ime.committed`）与手柄轮询状态；移除将 `Escape` 硬编码为 `PointerAction::Cancel` 的旧逻辑，在每帧指针事件之后构造 `CanvasNavInput` 传入 `CanvasRuntime::route_nav_input`，按钮确认统一输出 `Canvas click: button={button:?} count={count}`。
2. **离屏事件脚本模式（`PlayerCanvas`）**：将第 7.1 节定义的 `ScriptEvent` 原语统一转换为指针采样与 `CanvasNavInput`，与窗口模式共享同一套 `CanvasRuntime` 状态机。

### 1.4 生命周期契约：`Play / Pause / Stop`、Frame Debugger 冻结与窗口失焦

运行态焦点、编辑会话、确认锁存、摇杆迟滞与连发计时器**仅存于 `CanvasRuntime` 资源内存**，绝不写回持久化 ECS 组件：

| 生命周期节点 | `CanvasRuntime` 与宿主状态行为 | 场景、`scene_dirty` 与撤销栈保证 |
| --- | --- | --- |
| **进入 `Play` / Player 启动** | `begin_play` 清空旧运行态；首个有效视口 `layout_frame` 收敛后调用 `resolve_default_focus`：命中有效 `first_selected` 则授予 `Selected` 焦点，否则保持 `None`。 | Editor 先保存 `edit_snapshot`、`edit_transactions` 与 `pre_play_dirty`。 |
| **`Pause` / Frame Debugger `frozen(2)`** | **冻结并保留**当前 `focused_entity` 与连发相位；立即取消在途指针按压、清理 `SubmitPressed`（`0` 次点击）并丢弃未提交 `preedit`；冻结期间跳过 `route_nav_input`。 | 暂停／逐 Draw 回放画面稳定保留当前焦点乘算色；恢复首帧按真实按住态重验连发，无幽灵跳步。 |
| **`Step` 单步** | 以 `unscaled_dt_sec = fixed_dt` 推进恰好 `1` 帧后保持暂停。 | 仅更新运行态世界。 |
| **窗口失焦 `Focused(false)`** | 丢弃未提交 `preedit`、保留已提交 `text`、关闭宿主 IME，清空 `editing_input`、`submit_pressed`、指针与滚动拖拽捕获、`StickCardinalState`、`DirectionRepeatState`、`hovered_entity` 及 `focused_entity = None`；Editor 同步调用 `release_game_input()`。 | 切回窗口后零卡键连发、零悬挂预编辑下划线，下次导航按键按唤醒规则干净落焦。 |
| **执行 `Stop`** | 调用 `reset_interaction()` 彻底清零全部运行态焦点、编辑会话、确认锁存、计时器、捕获与诊断缓存；关闭 IME 并调用 `release_game_input()`。 | 从 `edit_snapshot` 完整还原实体与组件值，按 `id_map` 重绑 `edit_transactions`，恢复 `scene_dirty = pre_play_dirty` 与选中项，**100% 零污染**。 |

---

## 2. 平台手柄模型、组件持久化字段与旧场景默认规则

### 2.1 平台手柄输入、死区迟滞与方向连发节拍器（`me-platform`）

1. **手柄数据结构（`crates/me-platform/src/gamepad.rs`）**：
   - `GamepadId(pub u32)`：按槽位升序确定性遍历。
   - `GamepadButton`（12 枚标准物理方位键）：`South`（确认 Submit）、`East`（取消 Cancel）、`West`、`North`、`DPadUp`、`DPadDown`、`DPadLeft`、`DPadRight`、`LeftShoulder`、`RightShoulder`、`Start`、`Select`。
   - `GamepadState`：含 `connected: bool`、16 位位集 `pressed / just_pressed / just_released: GamepadButtonSet`，以及归一化 **Y-up** 左摇杆 `left_stick: Vec2`（`+X` 向右，`+Y` 向上；非有限分量置 `0.0`，模长 `> 1.0` 时径向归一化；硬件断连 `disconnect()` 时将原按住按钮转入 `just_released` 并归零摇杆）。
2. **左摇杆四向死区迟滞量化器（`StickCardinalState`）**：
   设清洗后左摇杆为 $(x, y)$，主轴幅值 $m = \max(|x|, |y|)$，次轴幅值 $n = \min(|x|, |y|)$，主轴方向为 $D_{\text{cand}} \in \{\text{Up}, \text{Down}, \text{Left}, \text{Right}\}$（$|x| \ge |y|$ 时取左右，否则取上下）：
   - **进入阈值**：`STICK_ENTER_THRESHOLD = 0.50`；**退出阈值**：`STICK_EXIT_THRESHOLD = 0.35`；**主轴优势比**：`STICK_AXIS_DOMINANCE_RATIO = 1.25`（防 $45^\circ$ 斜推串轴）。
   - 新方向进入判据：$\text{can\_enter} \iff (m \ge 0.50) \land (m \ge 1.25 \times n)$。
   - 状态转移：
     - 当 `current == None` 时：若 $\text{can\_enter}$ 为真，进入 `Some(D_cand)` 并标记本帧产生一次方向上升沿；否则保持 `None`。
     - 当 `current == Some(D)` 时：记当前向量沿 $D$ 正向投影为 $p_D$；若 $D_{\text{cand}} \ne D \land \text{can\_enter}$ 则立即换向至 `Some(D_cand)` 并标记新方向上升沿；否则若 $p_D \ge 0.35$ 则**稳态保持 `Some(D)`（`[0.35, 0.50)` 迟滞带内绝不重复触发上升沿）**；否则（$p_D < 0.35$）退回 `None`。
3. **统一方向与 `Tab` 连发节拍器（`DirectionRepeatState`）**：
   键盘 `Arrow*`、`Tab / Shift+Tab`、手柄 `DPad*` 与左摇杆量化方向统一汇入 `NavMove = Up | Down | Left | Right | Next | Prev`，屏蔽 OS 键盘字符连发速率差异：
   - **首次连发延迟**：`NAV_REPEAT_INITIAL_DELAY_SEC = 0.400`（`400 ms`，首次上升沿当帧立即走第 `1` 步，按住满 `400 ms` 走第 `2` 步）；
   - **持续连发间隔**：`NAV_REPEAT_INTERVAL_SEC = 0.120`（`120 ms`）；
   - **防卡顿跳步上限**：单帧最多触发 **`1` 步**（若同帧多上升沿并列按 `Up > Down > Left > Right > Next > Prev` 裁决；反向数字方向键同时按住且无新上升沿时互相抵消停发；松开全部同向源立即清零计时器）。

### 2.2 组件持久化字段与视觉配色契约（`me-scene`）

1. **通用同场景实体引用 `CanvasEntityBinding`**：
   磁盘枚举为 `Unassigned`（默认）| `Entity(u64)` | `Missing(u64)`；运行时枚举为 `RuntimeCanvasEntityBinding`（含代际校验 `Entity` 与 `stable_id`），原 `CanvasCameraBinding` 保留为其类型别名。编辑器删除被引用实体时在同一笔 `TransactionLog` 事务内自动降级为 `Missing(stable_id)`，`Undo` 恢复实体时无损重连。
2. **`UiCanvas` 新增持久化字段**：
   - `first_selected: CanvasEntityBinding`（默认 `Unassigned`，`#[serde(default)]`）：首帧默认焦点目标。
   - `send_navigation_events: bool`（默认 `true`，`#[serde(default = "default_true")]`）：为 `false` 时屏蔽该画布下的一切键盘／手柄导航移焦、唤醒与按键确认（鼠标直接点击及点击激活输入框打字不受影响）。
3. **独立可选组件 `UiNavigation`（`EntityRecord.ui_navigation: Option<SerializedUiNavigation>`）**：
   未挂载 `UiNavigation` 的 `UiButton` / `UiInputField` 运行时等效于 `UiNavigation::default()`：
   - `mode: NavigationMode`：`#[default] Automatic` | `Horizontal` | `Vertical` | `Explicit` | `None`；
   - `select_on_up / select_on_down / select_on_left / select_on_right: CanvasEntityBinding`（默认 `Unassigned`；仅在 `Explicit` 下生效，切换模式时保留已填值不清空）；
   - `wrap_around: bool`（默认 `false`；仅在 `Horizontal` 或 `Vertical` 模式下沿启用轴两端无候选时环绕至同轴最远端可聚焦控件）。
4. **焦点态配色与 5 级视觉合成优先级**：
   - `UiButton` 新增 `#[serde(default = "default_focused_color")] pub focused_color: [f32; 4]`，默认值 **`[0.88, 0.94, 1.0, 1.0]`**（与 `UiInputField.focused_color` 一致）。
   - `SelectableVisualState` 乘算色严格遵循单调优先级：**`Disabled > Pressed（含鼠标按压与 SubmitPressed） > Focused > Hovered > Normal`**。

### 2.3 场景版本演进与旧场景默认行为

1. **单调归档升版与历史纯色按钮保护**：
   - 按主干合入顺序递增 `SCENE_SCHEMA_VERSION` 与 `MSCENE*` 二进制魔数，在 `crates/me-scene/src/format/legacy/` 保留 `v2..=前一版本` 全部冻结解码器。
   - 读取历史版本场景升级时：`first_selected = Unassigned`、`send_navigation_events = true`、`ui_navigation = None`；若历史 `UiButton` 显式设 `hovered_color == normal_color`（纯色像素精确测试夹具），升级时置 `focused_color = normal_color`，其余历史按钮升级为 `[0.88, 0.94, 1.0, 1.0]`。
2. **旧场景首帧零差异与惰性唤醒铁律**：
   - 未配置 `first_selected`（`Unassigned`）的场景在 `begin_play` 与 `Player` 首帧布局收敛后，**`focused_entity` 严格保持 `None`**，无焦点乘算色、无光标、无 IME 请求，**首帧渲染像素与历史版本 100% 逐像素一致**；直至首次收到有效导航输入时才按第 3.3 节规则唤醒落焦。

---

## 3. 可聚焦准入、默认焦点、Tab 环绕、四向几何评分与显式邻接

### 3.1 统一屏幕坐标系与可见裁剪矩形 `clipped_screen_rect`

1. **坐标系定义**：导航几何统一使用当前 `CanvasView` 的 **Y-down 窗口物理像素空间**（原点 `(0, 0)` 位于左上角，`+X` 向右，`+Y` 向下；顶边 `y_min` 越小越靠上，左边 `x_min` 越小越靠左）。
2. **`clipped_screen_rect(E) -> Option<UiRect>` 求解**：
   结合节点所属 `CanvasRoot` 投影（`ScreenSpaceOverlay`、`ScreenSpaceCamera`、`WorldSpace` 含近远裁面 $0 \le z_c \le w_c, w_c > 0$）与完整 `ClipChain`（含嵌套 `RectMask2D.padding`、`UiImage.clip_children` 与视口边界）执行凸多边形裁剪后求目标空间外接框，再线性换算至 `view.viewport.window_slot`；仅当四分量全部有限且严格满足 **`width > 0.0 && height > 0.0`** 时返回 `Some(UiRect)`，完全被遮罩／滚动视口裁掉的节点返回 `None`。

### 3.2 可聚焦准入契约（`is_focusable`）与通道边界

实体 $E$ 满足导航可聚焦准入谓词 `is_focusable(E) == true` 当且仅当同时满足以下 6 项条件：
1. **$P_a$（组件）**：挂载 `UiButton` 或 `UiInputField`；
2. **$P_b$（层级激活）**：自身及全部祖先 `SceneActive != false` 且拥有有效 `CanvasNode`；
3. **$P_c$（画布有效且可导航）**：所属 `UiCanvas` 根有效（无相机或投影 `CanvasIssue`）且 `send_navigation_events == true`；
4. **$P_d$（可交互）**：控件 `interactable == true`；
5. **$P_e$（非禁用导航）**：`navigation.mode != NavigationMode::None`；
6. **$P_f$（可见正面积）**：`clipped_screen_rect(E)` 为 `Some(r)` 且 `r.width > 0.0 && r.height > 0.0`。

- **通道统一契约**：自动导航（首帧默认焦点、空焦点唤醒、`Tab / Shift+Tab`、四向几何搜索、失效自动恢复）与显式邻接（`Explicit` `select_on_*`、`first_selected`）均要求目标满足完整 `is_focusable(T) == true`（禁止将导航焦点送入 `NavigationMode::None` 死胡同）。**鼠标指针直接点击**仅要求 $P_a \land P_b \land P_{\text{canvas\_valid}} \land P_d \land P_f$：点击 `NavigationMode::None` 的 `UiButton` 正常触发 `CanvasClick` 但置 `focused_entity = None`；点击 `NavigationMode::None` 的 `UiInputField` 允许进入指针激活的 `Editing` 文本编辑态。

### 3.3 默认焦点优先级与空焦点首次唤醒仲裁

1. **多画布优先级与 `resolve_default_focus`**：
   按画布渲染逆序（最顶层交互画布优先），即严格全序键 $K_{\text{canvas}}(C) = (\text{mode\_order}(C), C.\text{sorting\_order}, -C.\text{depth}, \text{hierarchy\_order}(C))$ 从大到小遍历有效且 `send_navigation_events == true` 的画布 $C$：返回首个 `C.first_selected` 隶属于 $C$ 且满足 `is_focusable(T) == true` 的实体 `Some(T)`（若 `first_selected` 为 `Missing` 或不满足 `is_focusable`，记一次去重诊断 `CanvasIssue::FocusFirstSelectedInvalid` 并继续检查下一画布；若命中的 $T$ 为 `UiInputField`，首帧仅进入 **`Selected`（`editing = false`）**，不在启动瞬间自动弹出系统输入法）。
2. **空焦点（`focused_entity == None`）首次导航唤醒**：
   收到离散导航输入时：
   - 先调用 `resolve_default_focus`：若返回 `Some(T)`，选定 $E^* = T$；
   - 否则构造第 3.4 节全局阅读序列表 $L_{\text{tab}} = [E_0, \dots, E_{N-1}]$（多画布时先按 $K_{\text{canvas}}$ 降序归组，组内按阅读序）：正向唤醒（`Tab`、`Down`、`Right`）取首项 $E^* = E_0$，反向唤醒（`Shift+Tab`、`Up`、`Left`）取末项 $E^* = E_{N-1}$；
   - 置 `focused_entity = Some(E^*)`（对 `UiInputField` 进入 `Selected`；若为 `Tab / Shift+Tab` 落入 `UiInputField` 则按第 6.1 节进入 `Selected + Editing`），执行 `ScrollRect` 自动露出，并**当帧消费结束该次唤醒按键，严禁同帧二次跳过 $E^*$**。

### 3.4 `Tab` 与 `Shift+Tab` 严格全序环绕规则

对当前帧全部 `is_focusable` 控件集合 $\mathcal{F}$：
1. **预排序**：在同一画布优先级内按 $K_{\text{exact}}(E) = (y_{\min}(E), x_{\min}(E), \text{hierarchy\_order}(E), E.\text{to\_bits}())$（`f32::total_cmp`）升序排列。
2. **锚定行带划分（消除投影亚像素噪声且严格传递）**：固定容差 $\varepsilon_{\text{row}} = 0.5\text{ px}$。首项锚定 `band_id = 0, y_anchor = y_min(A_0)`；线性扫描后续项，若 $y_{\min}(A_i) - y_{\text{anchor}} \le 0.5\text{ px}$ 归入当前 `band_id`（保持 `y_anchor` 不漂移），否则递增 `band_id` 并更新 `y_anchor = y_min(A_i)`。
3. **最终全序与严格逆序环绕**：按 $K_{\text{tab}}(E) = (K_{\text{canvas\_desc}}(E), \text{band\_id}(E), x_{\min}(E), y_{\min}(E), \text{hierarchy\_order}(E), E.\text{to\_bits}())$ 升序生成 $L_{\text{tab}} = [E_0, \dots, E_{N-1}]$。`Tab` 取 $(k + 1) \bmod N$，`Shift+Tab` 取 $(k + N - 1) \bmod N$，恒满足 $P_{\text{Shift+Tab}} = P_{\text{Tab}}^{-1}$。

### 3.5 四向几何导航评分与 5 级同分决胜（Tie-Breaking）

当源控件 $S$ 为 `Automatic`、`Horizontal`（仅响应左右）或 `Vertical`（仅响应上下）且收到启用轴方向 $D \in \{\text{Up}(0,-1), \text{Down}(0,+1), \text{Left}(-1,0), \text{Right}(+1,0)\}$ 时，记主轴单位向量为 $\hat{d}$、侧轴正交向量为 $\hat{n} = (|\hat{d}_y|, |\hat{d}_x|)$、阈值 $\varepsilon_{\text{dir}} = 10^{-3}\text{ px}$：

1. **半空间与 $\pm 45^\circ$ 锥角准入**：设源出口边到候选入口边的有向净距为 $g_{\parallel}$（如 `Down` 为 $y_{C\min} - y_{S\max}$），侧轴区间重叠量为 $o_{\perp} = \min(s_{\perp\max}, t_{\perp\max}) - \max(s_{\perp\min}, t_{\perp\min})$，侧轴边净距 $d_{\perp\text{gap}} = \max(0.0, -o_{\perp})$，主轴前向距 $\text{primary} = \max(0.0, g_{\parallel})$，侧轴中心偏移 $d_{\perp\text{center}} = |(c_C - c_S) \cdot \hat{n}|$。候选 $C \in \mathcal{F} \setminus \{S\}$ 准入当且仅当：
   - **前向半空间**：$(c_C - c_S) \cdot \hat{d} > \varepsilon_{\text{dir}}$ 且候选入口边相对源中心 $c_S$ 的有向投影 $\Delta_{\text{entry}} \ge -\varepsilon_{\text{dir}}$；
   - **正交重叠或 $\pm 45^\circ$ 闭锥角**：$(o_{\perp} > \varepsilon_{\text{dir}}) \lor (g_{\parallel} > \varepsilon_{\text{dir}} \land d_{\perp\text{gap}} \le g_{\parallel})$。
2. **闭式几何评分函数（像素线性量纲，越大越优）**：
   $$\text{score}(S, C, D) = -\bigl(1.0 \cdot \text{primary} + 2.5 \cdot d_{\perp\text{gap}} + 0.5 \cdot d_{\perp\text{center}}\bigr)$$
   （若准入集为空：在 `Horizontal / Vertical` 且 `wrap_around == true` 时环绕取同轴反方向最远端可聚焦控件；其余情况保持原焦点 $S$ 不变。）
3. **5 级严格全序同分决胜链**：
   先求最高分 $s_{\max} = \max \text{score}$，提取同分池 $\mathcal{C}_{\text{top}} = \{C \mid s_{\max} - \text{score}(C) \le 10^{-4}\}$，在同分池内按严格字典序取最小元：
   - **第 1 级**：`score` 更高（差值 `> 1e-4`）；
   - **第 2 级**：中心欧氏距离平方 $d_2(C) = \|c_C - c_S\|_2^2$ 更小；
   - **第 3 级**：Y-down 屏幕阅读序更靠前（先比 `y_min` 更小，再比 `x_min` 更小）；
   - **第 4 级**：`CanvasFrame` 层级前序索引 `hierarchy_order` 更小；
   - **第 5 级**：`Entity::to_bits()` 稳定位值更小。

### 3.6 `Explicit` 显式邻接跳转与异常锁定规则

源控件 `navigation.mode == NavigationMode::Explicit` 时，四向按键 $O(1)$ 读取对应 `select_on_up / down / left / right`（支持跨容器、跨有效画布及环形邻接单步移交）：
- 若目标满足 `is_focusable(T) == true`：单步跳转至 $T$；
- 若绑定为 **`Unassigned`**：**保持当前焦点 $S$ 不变**（不报错，严禁回退几何搜索）；
- 若绑定为 **`Missing(stable_id)` 或目标已销毁**：**保持当前焦点 $S$ 不变**，按 `(view_id, S, D, stable_id)` 去重记录 **1 次** `CanvasIssue::FocusExplicitTargetMissing` 诊断；
- 若目标存活但 **`!is_focusable(T)`**（禁用、失活、`mode == None` 或被完全裁空）：**保持当前焦点 $S$ 不变**（不回退几何搜索，也不穿透查 $T$ 的邻接槽）。

---

## 4. 焦点失效判定、同帧自动恢复与 `ScrollRect` 联动

### 4.1 焦点驻留有效性与失效即时清理

每帧 `CanvasRuntime::layout_frame` 收敛后校验当前 `focused_entity == Some(E)`：若 $E$ 已销毁、自身或祖先 `!SceneActive`、`!interactable`、所属画布／相机失效、非指针编辑态下变为 `NavigationMode::None` / `!send_navigation_events`、或**被 `RectMask2D` / `ScrollRect` 完全裁出可见区（`clipped_screen_rect == None`）**，当帧立即判定焦点失效并执行原子清理：
1. 若 `submit_pressed` 指向 $E$，立即清为 `None` 并退回常规视觉态，后续松键触发 **`0` 次**回调；
2. 若 $E$ 处于 `UiInputField` 的 `Editing / Composing` 态，立即丢弃未上屏 `preedit`、**保留已提交 `E.text`**（不回滚 `original_text`，不触发 `on_submit`）、退出 `Editing` 并关闭宿主 IME。

### 4.2 基于 `LastFocusSnapshot` 的 5 级同帧自动恢复链

除 `Stop`、换场景、视口无效或全场景无可用导航画布（直接置 `None`）外，局部焦点失效后同帧基于上一有效帧记录的 `LastFocusSnapshot { entity, canvas, parent, sibling_rank, last_center }` 依次求取替代焦点（命中首个 `is_focusable` 实体 $R$ 即落焦至 `Selected` 态并刷新快照）：

1. **第 1 级（同父容器内紧邻的下一个可聚焦兄弟）**：在存活原父节点 `parent` 按 `sibling_sort_key` 排序的子列表中，从失效位置之后正序取首个 `is_focusable` 兄弟；
2. **第 2 级（同父容器内紧邻的上一个可聚焦兄弟）**：从失效位置之前逆序回溯取首个 `is_focusable` 兄弟；
3. **第 3 级（同 `UiCanvas` 内距 `last_center` 欧氏距离最近的可聚焦控件）**：取中心距离平方最小者（容差 `1e-4` 内按 `(y_min, x_min, hierarchy_order, to_bits)` 唯一决胜）；
4. **第 4 级（当前最高优有效画布的 `first_selected`）**：调用 `resolve_default_focus`（支持顶层弹窗关闭后焦点交还底层主画布）；
5. **第 5 级（回退 `None` 待机）**：清空焦点与快照，等待下次导航输入唤醒。

### 4.3 `ScrollRect` 裁剪边界与聚焦自动露出公式

- **裁剪边界**：完全位于 `ScrollRect` 视口遮罩外（可见交集面积为 `0`）的子项不参与首版方向候选；当焦点子项被滚轮或拖拽完全滚出可见区时，同帧触发 4.2 节自动恢复至可见项。
- **聚焦自动露出（仅键盘／手柄导航落焦触发，鼠标点击不触发自动平移）**：当部分可见的子项 $E$ 通过导航通道获焦时，沿启用态祖先 `ScrollRect` 自内向外投影至 `viewport` 左下原点局部 **Y-up** 空间 $[w_{x\min}, w_{x\max}] \times [w_{y\min}, w_{y\max}]$（已扣除 `RectMask2D.padding`），计算使 $E$ 边缘对齐进窗口的最小位移 $(\delta_x, \delta_y)$，按 [canvas-mask-scroll-input.md](canvas-mask-scroll-input.md) §3.2 边界区间钳制更新 `content.anchored_position` 与 `normalized_position`，并在同帧重跑一次 `CanvasFrame` 使高亮与 `ime_cursor_area` 同步到位。

---

## 5. 确认、取消、单次防连发与指针接管规则

### 5.1 单次确认（Single-Shot Submit）防连发与防双发契约

1. **合法触发源**：非 `Editing` 态下的键盘 `KeyCode::Enter`（含 `NumpadEnter`）、`KeyCode::Space` 与手柄 `GamepadButton::South`。
2. **`UiButton` 按下锁存与释放提交（Press-Latch & Release-Commit）**：
   - **首次上升沿锁存**：仅响应 `just_pressed == true`（宿主入口严格剔除 OS `KeyEvent.repeat == true`），记录 `submit_pressed = Some(SubmitLatch { entity: B, canvas, source })`（同帧多源并列按 `KeyEnter > KeySpace > GamepadSouth` 择一锁存），按钮呈现 `Pressed` 视觉态，当帧点击增量为 **`0`**；
   - **持续按住零连发**：按住期间后续帧、`StepMs` 及 `KeyRepeat` 均保持 `Pressed` 视觉态，触发 **`0` 次**回调；锁存期间其余确认源的按下与释放一律忽略；
   - **同源释放触发单次点击**：仅当原锁存源产生 `just_released` 且 $B$ 仍为有效当前焦点时，清空 `submit_pressed` 并通过单帧去重集 `clicked_this_tick` 保证当帧最多派发 **恰好 `1` 次** `CanvasClick`（事件脚本单步 `Key(Enter/Space)` 在同帧内依次注入按下与释放脉冲，当帧完成 `1` 次点击）；若按住期间鼠标左键已点击触发了 $B$，立即清空 `submit_pressed` 防止松键二次触发；
   - **异常中止**：锁存期间若发生焦点移走、目标失效、收到 Cancel、窗口失焦或暂停／Stop，立即清空 `submit_pressed` 且**绝不补发回调**。
3. **`Selected` 态 `UiInputField` 确认激活**：首次上升沿当帧立即从 `Selected` 升级为 `Selected + Editing`（保存 `original_text`、光标置末尾、开启 IME，并剥离激活键产生的空格或换行字符）。

### 5.2 取消（Cancel）动作三级回退链

触发源为 `KeyCode::Escape` 与 `GamepadButton::East`（仅响应首次上升沿，单次按下严格只推进 **1 级**）：

| 层级 | 命中守卫 | 状态转移、回调与宿主捕获行为 |
| --- | --- | --- |
| **第 1 级** | `UiInputField` 处于 **`Composing`**（`editing && ime.composing`） | 清空 `preedit`、置 `composing = false`；**保留 `Editing` 态、`F.text` 与 `original_text`**；触发 `0` 次回调；Editor 保持 `game_input.captured == true`。 |
| **第 2 级** | `UiInputField` 处于 **`Editing`**（`editing && !ime.composing`） | 将 `F.text` 回滚至 `original_text`（若值变化触发 `1` 次 `on_value_changed`，**`0` 次 `on_submit`**）；关闭宿主 IME，置 `editing = false`；**退回 `Selected` 态（`focused_entity` 保留 `Some(F)`）**；Editor 保持 `game_input.captured == true`。 |
| **第 3 级** | 无任何控件处于 `Editing` | 先清空任何挂起的 `submit_pressed`（`0` 次点击）。在独立 `Player` 或手柄 `East` 下派发画布级 Cancel 并**保留 `focused_entity`**；在 Editor Play 下按键盘 `Escape` 时调用 `release_game_input()` **释放 `Game` 视口捕获并将 `focused_entity` 清为 `None`**。 |

### 5.3 设备切换与指针接管（Pointer Takeover）

1. **`PointerAction::Move` 移动绝不抢焦点**：未按下左键的指针移动仅更新 `hovered_entity` 视觉高亮，**绝不修改或清空 `focused_entity`**，绝不打断 `Editing / Composing` 或 `SubmitPressed`（允许按钮 $A$ `Focused` 与按钮 $B$ `Hovered` 双态并存）。
2. **`Press(Left)` / `Release(Left)` 接管与 `ScrollRect` 两阶段分流**：
   - **命中可交互 `UiButton` $B$（未超阈值拖拽）**：`Press` 帧若存在原 `Editing` 输入框 $F_0$，立即丢弃残余 `preedit`、保留已提交 `F_0.text` 并关闭 IME，**同次点击不吞事件**；`Release` 帧仍命中 $B$ 时置 `focused_entity = Some(B)` 并触发 `1` 次 `CanvasClick`（移出 $B$ 释放则 `0` 次点击且置 `focused_entity = None`）。
   - **命中可交互 `UiInputField` $F$（未超阈值拖拽）**：遵循 [canvas-mask-scroll-input.md](canvas-mask-scroll-input.md) §3.3，`Press` 帧暂不弹 IME，`Release` 帧确认 $d < \text{drag\_threshold\_px}$ 后置 `focused_entity = Some(F)` 并直接激活 `Selected + Editing`（光标定位至点击 UTF-8 `char` 边界）。
   - **命中空白区或不可聚焦节点**：`Press` 帧安全结束任何 `Editing`（丢弃 `preedit`、保留已提交 `text`）并将 **`focused_entity` 清为 `None`**。
   - **升级为 `ScrollRect` 拖拽（$d \ge \text{drag\_threshold\_px}$）**：立即取消子按钮按压态，结束子输入框 `Editing` 并置 `focused_entity = None`，松手产生 `0` 次点击且不激活子输入框。

---

## 6. `UiInputField` 双层焦点状态机与六层事件优先级矩阵

### 6.1 `UiInputField` 三种进入路径与子状态契约

| 进入路径 | 落入初始子状态 | 交互与离开规则 |
| --- | --- | --- |
| **1. 鼠标左键点击** | **`Selected + Editing`** | 保存 `original_text`，光标置点击字符处，开启 IME。 |
| **2. `Tab / Shift+Tab` 顺序落入** | **`Selected + Editing`** | 保存 `original_text`，光标置已提交文本末尾，开启 IME（支持桌面表单直打字）；`Editing`（非组合态）下再按 `Tab / Shift+Tab` 保留已提交 `text`、关闭 IME 并跳往下一／上一控件。 |
| **3. 四向方向键／手柄 `D-Pad`／左摇杆落入** | **仅 `Selected`（`editing = false`）** | 显示焦点色但无光标、不开启 IME；继续按四向方向键或手柄直接导航离开**绝不卡死**；按 `Enter / Space / GamepadSouth`（或直接输入可打印字符／非空 `Ime::Preedit`）当帧升级为 `Selected + Editing`（首字零丢失）。 |

### 6.2 焦点与事件状态转移总表

| 编号 | 当前状态 | 触发事件与守卫 | 目标状态 | 回调、副作用与消费结果 |
| --- | --- | --- | --- | --- |
| `T01` | `focused = None` | 首个正向导航键（无 `first_selected`） | `Some(E_0)`（按钮或输入框 `Selected`，`Tab` 入输入框为 `Editing`） | 唤醒首项并当帧终止，不连跳；`0` 次回调。 |
| `T02` | 按钮 $A$ `Focused` | 指针 `Move` 命中按钮 $B$ | $A$ 保持 `Focused`，$B$ 呈 `Hovered` | 移动不抢焦点。 |
| `T03` | 按钮 $B$ `Focused` | `Enter / Space / South` 首次上升沿 | $B$ `Focused + SubmitPressed` | 锁存触发源，呈 `pressed_color`，`0` 次点击。 |
| `T04` | 按钮 $B$ `Focused + SubmitPressed` | `KeyRepeat`、持续按住或其它确认源按下 | 保持 `Focused + SubmitPressed` | 过滤连发与并发源，`0` 次点击。 |
| `T05` | 按钮 $B$ `Focused + SubmitPressed` | 原锁存源 `just_released` 且 $B$ 仍有效聚焦 | $B$ `Focused` | 触发 **恰好 `1` 次** `CanvasClick`。 |
| `T06` | 按钮 $B$ `Focused + SubmitPressed` | 焦点移走、目标失效、Cancel、失焦或暂停 | 清空 `submit_pressed`（按规则更新焦点） | 退出按压态，当帧及后续松键均 **`0` 次**点击。 |
| `T07` | 输入框 $F$ `Selected`（`editing=false`） | 四向方向键 / `D-Pad` / 左摇杆 | 移向邻居 $N$（无邻居留驻 $F$ `Selected`） | 顺畅路过输入框，不被光标拦截。 |
| `T08` | 输入框 $F$ `Selected`（`editing=false`） | `Enter / Space / South` 上升沿 | $F$ `Selected + Editing` | 保存 `original_text`，光标置末尾，开启 IME，`0` 次回调。 |
| `T09` | 输入框 $F$ `Editing`（`!composing`） | `ArrowLeft/Right/Up/Down`、`Home/End` | 保持 `Selected + Editing` | **L3 独占移光标**，消费方向键，绝不切换 `focused_entity`。 |
| `T10` | 输入框 $F$ `Editing`（`!composing`） | `SingleLine`（或无 `Shift` `MultiLineSubmit`）按 `Enter` | $F$ 退回 **`Selected`**（`editing=false`） | 保留 `F.text`，触发 **`1` 次 `on_submit`**，关闭 IME。 |
| `T11` | 输入框 $F$ `Editing`（`!composing`） | `Escape / East`（Cancel 第 2 级） | $F$ 退回 **`Selected`**（`editing=false`） | 回滚 `original_text`（值变则 `1` 次 `on_value_changed`，`0` 次 `on_submit`），Editor 保捕获。 |
| `T12` | 输入框 $F$ `Editing` | 非空 `Ime::Preedit` | $F$ `Selected + Editing + Composing` | 内联下划线显示预编辑串，不改 `F.text`，`0` 次回调。 |
| `T13` | 输入框 $F$ `Composing` | `Enter / Tab / Space / Arrow* / Backspace` | 保持 `Composing` | **L2 独占拦截**，不提交、不跳 `Tab`、不改 `F.text`。 |
| `T14` | 输入框 $F$ `Composing` | `Escape / East` 或空 `Ime::Preedit`（Cancel 第 1 级） | $F$ 退回 `Selected + Editing` | 清空 `preedit`，保留 `F.text`、`original_text` 与 `Editing` 态。 |
| `T15` | 输入框 $F$ `Composing` | `Ime::Commit(s)` | $F$ 退回 `Selected + Editing` | 按剩余 `char` 配额截断写入 `F.text`，值变触发 **`1` 次 `on_value_changed`**。 |
| `T16` | 任意聚焦（含 `Editing / Composing`） | 点击有效按钮 $B$ / 点击空白区 | `Some(B)`（触发 `1` 次点击） / `None` | 丢弃残余 `preedit`、保留已提交 `text`、关闭 IME，同次点击不吞没。 |
| `T17` | 焦点控件 $E$ 有效驻留 | $E$ 变 `!interactable`、`!SceneActive`、销毁或滚出裁剪区 | 同帧按 4.2 节 5 级链恢复至 `Some(R)` 或 `None` | 先清理 `submit_pressed` 与 `Editing/preedit`，同帧无缝接续焦点。 |

### 6.3 六层输入事件消费优先级矩阵（L1 → L6）

| 优先级 | 层级名称 | 拦截消费范围 | 向下一层放行范围 | 对 Editor 快捷键与 L6 `GameInputState` 的屏蔽契约 |
| --- | --- | --- | --- | --- |
| **L1（最高）** | **宿主生命周期、暂停冻结与失效守卫** | 窗口 `Focused(false)`、非 Play、`is_paused`、`frame_dbg.frozen(2)` 时拦截全部运行态输入并清理活动会话。 | 活动运行态且视口有效捕获时的实时输入。 | 冻结／失焦帧向 `GameInputState` 写入空边沿，防止恢复时爆发积压输入。 |
| **L2** | **`UiInputField` IME `Composing` 独占层** | **独占消费全部键盘按键（含 `Enter / Tab / Escape / Arrow* / Space / 数字字母`）、普通 `typed_chars` 与手柄动作键**。 | 指针 `Move / Press / Release / Wheel` 透传至 L4/L5（点击外部可安全终止组合态）。 | 100% 屏蔽 Editor 单键快捷键；写入 `GameInputState` 的键盘与手柄动作位清零。 |
| **L3** | **`UiInputField` `Editing` 文本与光标层** | 消费 `typed_chars`（含 `Space`）、`Backspace / Delete`、`Ctrl+A/C/V/X`、`Arrow* / Home / End`、`Enter`、`Escape / East`、`Tab / Shift+Tab` 及框内选词拖拽。 | 框外指针事件与 `Wheel` 透传至 L4/L5。 | 屏蔽 Editor 单键与 `Ctrl+Z` 快捷键；被消费按键从 `GameInputState` 剔除，打 `"wasd "` 绝不移动游戏角色。 |
| **L4** | **`ScrollRect` 拖拽捕获与滚轮层** | 消费 `active_scroll_drag` 下的全部 `Move / Release(Left)`，以及命中启用轴可见 `ScrollRect` 的 `Wheel`。 | 未超阈值微移点击、无匹配滚动区的 `Wheel` 及全部键盘／手柄事件。 | 被消费滚轮将 `GameInputState.scroll_delta` 清零，不穿透缩放视口；拖拽剥离鼠标点击边沿。 |
| **L5** | **Canvas 焦点导航、确认／取消与指针点击层** | 消费有效导航下的 `Tab / Shift+Tab / Arrow* / DPad* / 左摇杆`、`focused_entity.is_some()` 时的 `Enter / Space / South`、被消费的 `Escape / East` 及命中可见 `raycast_target` 的左键事件。 | 落在 UI 之外的纯场景空白点击、未被 UI 导航占用的业务键及右键／中键。 | 被 L5 消费的确认键、方向键、手柄键与 UI 命中左键从当帧 `GameInputState` 掩码剔除。 |
| **L6（最低）** | **`GameInputState` 业务脚本透传层** | 将经 L1–L5 掩码裁剪后的净余 `InputState` 写入 `Resource<GameInputState>`。 | 帧末 `begin_frame()` 清空单帧边沿。 | 保证同帧业务脚本只读到未被 Canvas UI 消费的纯净输入。 |

---

## 7. 确定性事件脚本、原创验收夹具与双端逐步真值

### 7.1 `--canvas-event-script` RON 语法扩展与标准输出日志协议

1. **`ScriptEvent` 枚举定义（100% 兼容前置脚本原语）**：
   - 保留既有原语：`Resize(u32, u32)`、`Move(f32, f32)`、`Press(f32, f32)`、`Release(f32, f32)`、`Wheel(f32, f32, f32, f32)`、`Text(String)`、`Key(ScriptKey)`（支持 `Tab, ShiftTab, Enter, Space, Escape, ArrowUp, ArrowDown, ArrowLeft, ArrowRight, Backspace, Delete, Home, End`）、`ImePreedit(String, Option<(usize, usize)>)`、`ImeCommit(String)`、`FocusLost`。
   - 新增分相、手柄与虚拟时钟原语：`KeyDown(NavKey)`、`KeyRepeat(NavKey)`、`KeyUp(NavKey)`、`GamepadButton(GamepadNavButton, bool)`（`South | East | DPadUp | DPadDown | DPadLeft | DPadRight`）、`GamepadStick(f32, f32)`、`StepMs(u32)`（推进 `unscaled_dt_sec = ms as f32 * 0.001`，非 `StepMs` 离散事件传 `0.0`）、`Frame(Vec<ScriptEvent>)`（同帧顺序合并注入，帧末统一执行一次 `layout_frame` 与失效恢复）。
2. **标准输出确定性诊断日志格式**：
   - 焦点状态变化（首帧必打 1 行，后续仅当 `(focused_entity, mode)` 实际改变时打 1 行）：
     - `Canvas focus: entity="<SceneName>" mode=<Selected|Editing|Composing>`
     - `Canvas focus: entity=None mode=None`
   - 按钮激活回调：`Canvas click: button="<SceneName>" count=<u32>`
   - 输入框显式提交：`Canvas submit: input="<SceneName>" text="<escaped>"`
   - 显式缺失目标去重诊断：`Canvas nav-missing: entity="<SceneName>" dir=<Up|Down|Left|Right> target_id=<u64>`（按 `(view_id, entity, dir, target_id)` 去重仅输出 `1` 次）

### 7.2 原创固定验收夹具（`assets/canvas-focus-navigation/`）

包含两套配对固定 GUID `.meta` 的场景（提交前通过 `npm run check:asset-meta`），均采用 `ScreenSpaceOverlay` + `ScaleWithScreenSize(1280, 720, match=0.5, pixel_perfect=true)`；`ButtonClickBinding` 新增声明式动作 `SetButtonInteractable { target_name, interactable }` 供纯数据自禁用验收：

1. **夹具一 `LegacyWake.mscene.ron`（旧场景默认无焦点与首次唤醒）**：
   `Legacy_Canvas`（`first_selected: Unassigned`）下含 `WakeAlpha_Btn`（`[240, 280, 480, 344]`，中心 `(360, 312)`，绑定 `SetText("Wake_Echo", "Alpha:{count}")`）、`WakeBeta_Btn`（`[560, 280, 800, 344]`，中心 `(680, 312)`，绑定 `SetText("Wake_Echo", "Beta:{count}")`）与只读 `Wake_Echo`（初值 `"Idle"`）。
2. **夹具二 `Main.mscene.ron`（四分区整数闭合布局，`first_selected: Entity(11)` 指向 `Start_Btn`）**：
   全部坐标为 `4` 的整数倍、宽高为 `8` 的整数倍，缩放至 `960 × 540`（`0.75×`）后边界与中心仍为精确整数像素：

| 分区 | `stable_id` 与实体名 | 父节点 / 序号 | `1280 × 720` 顶左像素框 `[x_min, y_min, x_max, y_max]`（中心） | 核心组件、邻接与回调配置 |
| --- | --- | --- | --- | --- |
| **顶部主菜单与对称同分区** | `11` `Start_Btn` | `TopMenu(100) / 0` | `[220, 72, 380, 128]`（`(300, 100)`） | `Automatic`；默认焦点；`SetText("Action_Echo", "Start:{count}")` |
| **顶部主菜单与对称同分区** | `12` `Hub_Btn` | `TopMenu(100) / 1` | `[220, 192, 380, 248]`（`(300, 220)`） | `Automatic`；向下同分测试源点 |
| **顶部主菜单与对称同分区** | `13` `TieRight_Btn` | `TopMenu(100) / 2` | `[320, 312, 480, 368]`（`(400, 340)`） | `Automatic`；故意设 `sibling_index=2` 先于左钮，防层级作弊 |
| **顶部主菜单与对称同分区** | `14` `TieLeft_Btn` | `TopMenu(100) / 3` | `[120, 312, 280, 368]`（`(200, 340)`） | `Automatic`；与右钮同分 `score=-114.0, d2=24400.0`，凭 `x_min=120 < 320` 胜出 |
| **中部显式与自禁用区** | `21` `ExplicitA_Btn` | `Middle(200) / 0` | `[540, 312, 700, 368]`（`(620, 340)`） | **`Explicit`**：`right=Entity(22)`，`left=Unassigned`，`up=Missing(99999)`，`down=Unassigned` |
| **中部显式与自禁用区** | `22` `ExplicitB_Btn` | `Middle(200) / 1` | `[740, 312, 900, 368]`（`(820, 340)`） | `Automatic`；`SetText("Explicit_Echo", "ExplicitB:{count}")` |
| **中部显式与自禁用区** | `23` `Volatile_Btn` | `SelfDisable(210) / 0` | `[740, 432, 900, 488]`（`(820, 460)`） | `Automatic`；`SetButtonInteractable("Volatile_Btn", false)` |
| **中部显式与自禁用区** | `24` `FallbackSibling_Btn` | `SelfDisable(210) / 1` | `[540, 592, 700, 648]`（`(620, 620)`） | `Automatic`；`Volatile_Btn` 同父紧邻后继兄弟 |
| **左下裁剪滚动区** | `30` `Clip_Scroll` $\to$ `31` `Viewport` $\to$ `32` `Content` | `Canvas(10) / 3` | 视口 `RectMask2D`：`[100, 568, 300, 688]`；`Content` 高 `320`（余量 `200`） | `vertical=true, Clamped, sensitivity=32.0, n=[0.0, 1.0]` |
| **左下裁剪滚动区** | `33` `ScrollItem_0` | `Content(32) / 0` | 初态 `[120, 592, 280, 648]`（`(200, 620)`） | 初态完全可见；滚到底（`n_y=0.0`）上移 `200` 至 `[120, 392, 280, 448]`（可见面积 `0`） |
| **左下裁剪滚动区** | `34` `ScrollItem_Hidden` | `Content(32) / 1` | 初态 `[120, 792, 280, 848]`（裁剪外，面积 `0`） | 初态剔除；滚到底后移入 `[120, 592, 280, 648]`（`(200, 620)`）完全可见 |
| **右侧表单与状态区** | `41` `Nickname_Input` | `RightForm(400) / 0` | `[940, 504, 1212, 560]`（`(1076, 532)`） | `UiInputField`：`limit=8, SingleLine`，`SyncText("Live_Echo", "Live:")` / `SyncText("Submit_Echo", "Sub:")` |
| **右侧表单与状态区** | `45` `Apply_Btn` | `RightForm(400) / 1` | `[940, 592, 1212, 648]`（`(1076, 620)`；`540p` 下 `[705, 444, 909, 486]`） | `Automatic`；`SetText("Apply_Echo", "Apply:{count}")`；右上另含 5 枚 `raycast_target=false` 回显文本 |

### 7.3 逐步焦点与回调真值表（Step-by-Step Ground Truth）

#### 7.3.1 `LegacyWake.mscene.ron` 逐步真值

| 步骤 | 注入事件 | 触发规则 | 执行后 `focused_entity` | 子状态 | 回显与累计回调真值 |
| --- | --- | --- | --- | --- | --- |
| `L0` | *（首帧 `begin_play` + `layout_frame`）* | `first_selected == Unassigned`，保持空焦点零像素差异 | `None` | `None` | `Wake_Echo="Idle"`；点击=`0` |
| `L1` | `Key(ArrowRight)` | 空焦点正向唤醒选中阅读序首项，当帧消费不越过首项 | `WakeAlpha_Btn` | `Selected` | `Wake_Echo="Idle"`；点击=`0` |
| `L2` | `Key(ArrowRight)` | `Automatic` 向右几何跳转 | `WakeBeta_Btn` | `Selected` | `Wake_Echo="Idle"`；点击=`0` |
| `L3` | `Key(Space)` | 单步脉冲触发确认点击 | `WakeBeta_Btn` | `Selected` | **`Wake_Echo="Beta:1"`**；点击=**`1`** |

#### 7.3.2 `Main.mscene.ron` 46 步连续无跳跃真值表

| 步骤 | 注入事件 | 触发规则分支 | 执行后 `focused_entity` | 子状态 | 关键回显与累计计数（点击 / 值变更 / 提交） |
| --- | --- | --- | --- | --- | --- |
| `S0` | *（首帧布局收敛）* | `first_selected = Entity(11)` 首帧自动落焦 | `Start_Btn` | `Selected` | `Start:0 \| ExplicitB:0 \| Live: \| Sub:- \| Apply:0`（`0 / 0 / 0`） |
| `S1` | `Key(Space)` | 脉冲确认触发初始焦点按钮 | `Start_Btn` | `Selected` | **`Action_Echo="Start:1"`**（**`1`** ` / 0 / 0`） |
| `S2` | `Key(ArrowDown)` | 向下移动至同分源点 | `Hub_Btn` | `Selected` | 不变（`1 / 0 / 0`） |
| `S3` | `Key(ArrowDown)` | **同分决胜**：左右候选同为 `score=-114.0, d2=24400.0`，第 3 级 `x_min=120 < 320` 决胜 | `TieLeft_Btn` | `Selected` | 不变（`1 / 0 / 0`） |
| `S4` | `Key(Tab)` | `L_tab` 同行带向右推进 | `TieRight_Btn` | `Selected` | 不变（`1 / 0 / 0`） |
| `S5` | `Key(ShiftTab)` | `L_tab` 严格逆序回退 | `TieLeft_Btn` | `Selected` | 不变（`1 / 0 / 0`） |
| `S6` | `GamepadStick(0.0, 0.62)` | 左摇杆 `>= 0.50` 越过进入阈值触发向上 | `Hub_Btn` | `Selected` | 不变（`1 / 0 / 0`） |
| `S7` | `GamepadStick(0.0, 0.42)` | 落在 `[0.35, 0.50)` 迟滞带保持 `Some(Up)`，**不重发**（未误跳 `Start_Btn`） | `Hub_Btn` | `Selected` | 不变（`1 / 0 / 0`） |
| `S8` | `GamepadStick(0.0, 0.20)` | `< 0.35` 低于退出阈值归回空闲 `None` | `Hub_Btn` | `Selected` | 不变（`1 / 0 / 0`） |
| `S9` | `Frame([GamepadButton(DPadDown, true), GamepadButton(DPadDown, false)])` | 手柄 D-Pad 向下再次验证同分决胜 | `TieLeft_Btn` | `Selected` | 不变（`1 / 0 / 0`） |
| `S10` | `GamepadButton(DPadRight, true)` | D-Pad 右键按下立移首跳，启动 `400 ms` 延迟 | `TieRight_Btn` | `Selected` | 不变（`1 / 0 / 0`） |
| `S11` | `StepMs(400)` | 满 `400 ms` 首次连发延迟，触发向右第 2 跳 | `ExplicitA_Btn` | `Selected` | 不变（`1 / 0 / 0`） |
| `S12` | `GamepadButton(DPadRight, false)` | 松开 D-Pad 右键，清零连发计时器 | `ExplicitA_Btn` | `Selected` | 不变（`1 / 0 / 0`） |
| `S13` | `Key(ArrowLeft)` | `Explicit` 且 `select_on_left = Unassigned`，**边界锁死不回退几何** | `ExplicitA_Btn` | `Selected` | 不变（`1 / 0 / 0`） |
| `S14` | `Key(ArrowUp)` | `Explicit` 且 `select_on_up = Missing(99999)`，记 **1 次** `nav-missing` 并锁死 | `ExplicitA_Btn` | `Selected` | 缺失诊断=`1`（`1 / 0 / 0`） |
| `S15` | `Key(ArrowRight)` | `Explicit` 显式跳转至 `Entity(22)` | `ExplicitB_Btn` | `Selected` | 不变（`1 / 0 / 0`） |
| `S16` | `KeyDown(Enter)` | **单次确认（1/5）**：上升沿锁存 `SubmitLatch`，按下帧点击增量 `0` | `ExplicitB_Btn` | `Selected` | `ExplicitB:0`（`1 / 0 / 0`） |
| `S17` | `KeyRepeat(Enter)` | **单次确认（2/5）**：屏蔽 OS `repeat` 事件，点击增量 `0` | `ExplicitB_Btn` | `Selected` | `ExplicitB:0`（`1 / 0 / 0`） |
| `S18` | `StepMs(500)` | **单次确认（3/5）**：长按 `500 ms` 不连发确认，点击增量 `0` | `ExplicitB_Btn` | `Selected` | `ExplicitB:0`（`1 / 0 / 0`） |
| `S19` | `Frame([GamepadButton(South, true), KeyUp(Enter)])` | **单次确认（4/5）**：忽略并发 `South`，原锁存源 `KeyUp(Enter)` 精确触发 **`+1` 次**点击 | `ExplicitB_Btn` | `Selected` | **`Explicit_Echo="ExplicitB:1"`**（**`2`** ` / 0 / 0`） |
| `S20` | `GamepadButton(South, false)` | **单次确认（5/5）**：锁存已空，`South` 释放被忽略 | `ExplicitB_Btn` | `Selected` | `ExplicitB:1`（`2 / 0 / 0`） |
| `S21` | `Key(ArrowDown)` | 向下移至自禁用按钮 | `Volatile_Btn` | `Selected` | 不变（`2 / 0 / 0`） |
| `S22` | `Key(Enter)` | **自我禁用恢复（第 1 级）**：点击令自身 `interactable=false`，同帧恢复至同父下一兄弟 | `FallbackSibling_Btn` | `Selected` | 点击=**`3`**（`Volatile_Btn` 已禁用） |
| `S23` | `Key(ArrowLeft)` | 向左移入滚动区可见子项 | `ScrollItem_0` | `Selected` | 不变（`3 / 0 / 0`） |
| `S24` | `Key(ArrowDown)` | **裁剪外剔除**：`ScrollItem_Hidden` 交集面积 `0`，不入候选，焦点不动 | `ScrollItem_0` | `Selected` | 不变（`3 / 0 / 0`） |
| `S25` | `Wheel(200.0, 620.0, 0.0, -8.0)` | **滚出裁剪区恢复**：`ScrollItem_0` 完全裁出，同帧恢复至滚入可见区的 `ScrollItem_Hidden` | `ScrollItem_Hidden` | `Selected` | 不变（`3 / 0 / 0`） |
| `S26` | `Key(ArrowRight)` | 向右回到 `FallbackSibling_Btn` | `FallbackSibling_Btn` | `Selected` | 不变（`3 / 0 / 0`） |
| `S27` | `Key(ArrowRight)` | 向右移入右侧 `Apply_Btn` | `Apply_Btn` | `Selected` | 不变（`3 / 0 / 0`） |
| `S28` | `Key(ArrowUp)` | **方向键路过输入框（1/3）**：四向移入仅进 `Selected`（`editing=false`） | `Nickname_Input` | `Selected` | 不变（`3 / 0 / 0`） |
| `S29` | `Key(ArrowDown)` | **方向键路过输入框（2/3）**：继续按方向键顺畅移出，不卡死 | `Apply_Btn` | `Selected` | 不变（`3 / 0 / 0`） |
| `S30` | `Key(ArrowUp)` | **方向键路过输入框（3/3）**：重新移入 `Nickname_Input (Selected)` | `Nickname_Input` | `Selected` | 不变（`3 / 0 / 0`） |
| `S31` | `Key(Enter)` | 确认键将输入框从 `Selected` 升级为 `Editing`（`original_text=""`） | `Nickname_Input` | `Editing` | 不变（`3 / 0 / 0`） |
| `S32` | `Text("Hero")` | 写入 `"Hero"`，触发 `on_value_changed` | `Nickname_Input` | `Editing` | **`Live_Echo="Live:Hero"`**（`3 / ` **`1`** ` / 0`） |
| `S33` | `Key(Enter)` | 单行 `Enter` 触发 `on_submit` 并退回 `Selected` | `Nickname_Input` | `Selected` | **`Submit_Echo="Sub:Hero"`**（`3 / 1 / ` **`1`**） |
| `S34` | `Key(Enter)` | 开启第 2 轮 `Editing`（保存 `original_text="Hero"`，光标在 `4`） | `Nickname_Input` | `Editing` | 不变（`3 / 1 / 1`） |
| `S35` | `Key(ArrowLeft)` | **L3 光标优先**：光标从 `4` 移至 `3`（`"Her\|o"`），不切换焦点 | `Nickname_Input` | `Editing` | 不变（`3 / 1 / 1`） |
| `S36` | `ImePreedit("zhang", Some((0, 5)))` | 进入 `Composing` 预编辑态，不改已提交 `text` | `Nickname_Input` | `Composing` | 保持 `Live:Hero`（`3 / 1 / 1`） |
| `S37` | `Frame([Key(Enter), Key(Tab)])` | **L2 独占拦截**：组合期吞掉 `Enter` 与 `Tab`（不提交、不跳焦点） | `Nickname_Input` | `Composing` | 不变（`3 / 1 / 1`） |
| `S38` | `Key(Escape)` | **Cancel 第 1 级**：清空 `preedit` 退回 `Editing`，Editor 保捕获 | `Nickname_Input` | `Editing` | 保持 `Live:Hero`（`3 / 1 / 1`） |
| `S39` | `ImePreedit("zhang", Some((0, 5)))` | 再次进入 `Composing` | `Nickname_Input` | `Composing` | 不变（`3 / 1 / 1`） |
| `S40` | `ImeCommit("张三丰李四王五")` | 在光标 `3` 处按 `limit=8` 剩余 `4` 个 `char` 精确截断写入 `"张三丰李"` | `Nickname_Input` | `Editing` | **`Live_Echo="Live:Her张三丰李o"`**（`3 / ` **`2`** ` / 1`） |
| `S41` | `Key(Escape)` | **Cancel 第 2 级**：回滚至 `original_text="Hero"` 退回 `Selected`，Editor 保捕获 | `Nickname_Input` | `Selected` | **`Live_Echo="Live:Hero"`**（`3 / ` **`3`** ` / 1`） |
| `S42` | `Move(300.0, 100.0)` | **移动不抢焦**：悬停 `Start_Btn`，`focused_entity` 严格保持 `Nickname_Input` | `Nickname_Input` | `Selected` | 不变（`3 / 3 / 1`） |
| `S43` | `Frame([Press(1076.0, 620.0), Release(1076.0, 620.0)])` | **点击接管焦点**：点击 `Apply_Btn` 夺取焦点并触发点击 `+1` | `Apply_Btn` | `Selected` | **`Apply_Echo="Apply:1"`**（**`4`** ` / 3 / 1`） |
| `S44` | `Frame([Press(640.0, 36.0), Release(640.0, 36.0)])` | **点击空白失焦**：清空 `focused_entity` 为 `None` | `None` | `None` | 不变（`4 / 3 / 1`） |
| `S45` | `Resize(960, 540)` | 缩放至 `0.75×`，保持 `Clip_Scroll` 钳制 `n_y == 0.0` | `None` | `None` | 不变（`4 / 3 / 1`） |
| `S46` | `Frame([Press(720.0, 465.0), Release(720.0, 465.0)])` | 命中 `540p` 缩放后的 `Apply_Btn [705,444,909,486]` 获焦并点击 `+1` | `Apply_Btn` | `Selected` | **`Apply_Echo="Apply:2"`**（**`5`** ` / 3 / 1`） |

### 7.4 Editor 无窗口自动验收（`--nographics --verify-canvas-focus`）与 Player 复现脚本

Editor 验证器依次执行并断言：① `LegacyWake` 首帧无焦点零像素差异与 `L1..L3` 唤醒；② `first_selected`、`UiNavigation` 编辑、删除实体降级 `Missing` 与 `Undo / Redo` 重连及 `.mscene.ron` / `.mscene.bin` 往返（`.meta` 字节不变）；③ `Main` 的 `S0..S46` 全链路逐步断言及 `S38 / S41` 下 `game_input.captured == true`；④ `Play -> Stop` 完整还原 `Volatile_Btn.interactable == true`、滚动位置、输入框空串、回显初值、`focused_entity == None`、撤销栈长度与 `scene_dirty == false`；⑤ 双端首帧像素一致性。

```powershell
$ErrorActionPreference = 'Stop'
$proof = 'tmp/docs-artifacts/testing-batches/canvas-focus-navigation'
New-Item -ItemType Directory -Force -Path $proof | Out-Null

python scripts/check-arch.py
if ($LASTEXITCODE -ne 0) { throw "check-arch.py failed ($LASTEXITCODE)" }

npm run check:asset-meta
cargo test --locked -p me-platform -p me-ui -p me-scene -p me-ui-bridge -p me-editor -p me-player
cargo build --locked --release -p me-editor -p me-player

$editor = '.\target\release\me-editor.exe'
$player = '.\target\release\me-player.exe'
Get-FileHash -Algorithm SHA256 $editor, $player | Tee-Object -FilePath "$proof/hashes.txt"

& $editor --nographics --verify-canvas-focus "$proof/editor" | Tee-Object -FilePath "$proof/editor-verify.log"
if ($LASTEXITCODE -ne 0) { throw "me-editor --verify-canvas-focus failed ($LASTEXITCODE)" }

$project = "$proof/editor/project"
$legacyScene = 'assets/canvas-focus-navigation/scenes/LegacyWake.mscene.ron'
$mainScene   = 'assets/canvas-focus-navigation/scenes/Main.mscene.ron'

@'
[
    Key(ArrowRight),
    Key(ArrowRight),
    Key(Space)
]
'@ | Set-Content -Encoding UTF8 -Path "$proof/legacy-wake-events.ron"

& $player --project $project --scene $legacyScene --width 1280 --height 720 `
    --canvas-event-script "$proof/legacy-wake-events.ron" `
    --headless-capture "$proof/legacy-final-720p.png" | Tee-Object -FilePath "$proof/legacy-events.log"
if ($LASTEXITCODE -ne 0) { throw "player legacy event-script failed" }

@'
[
    Key(Space),
    Key(ArrowDown),
    Key(ArrowDown),
    Key(Tab),
    Key(ShiftTab),
    GamepadStick(0.0, 0.62),
    GamepadStick(0.0, 0.42),
    GamepadStick(0.0, 0.20),
    Frame([GamepadButton(DPadDown, true), GamepadButton(DPadDown, false)]),
    GamepadButton(DPadRight, true),
    StepMs(400),
    GamepadButton(DPadRight, false),
    Key(ArrowLeft),
    Key(ArrowUp),
    Key(ArrowRight),
    KeyDown(Enter),
    KeyRepeat(Enter),
    StepMs(500),
    Frame([GamepadButton(South, true), KeyUp(Enter)]),
    GamepadButton(South, false),
    Key(ArrowDown),
    Key(Enter),
    Key(ArrowLeft),
    Key(ArrowDown),
    Wheel(200.0, 620.0, 0.0, -8.0),
    Key(ArrowRight),
    Key(ArrowRight),
    Key(ArrowUp),
    Key(ArrowDown),
    Key(ArrowUp),
    Key(Enter),
    Text("Hero"),
    Key(Enter),
    Key(Enter),
    Key(ArrowLeft),
    ImePreedit("zhang", Some((0, 5))),
    Frame([Key(Enter), Key(Tab)]),
    Key(Escape),
    ImePreedit("zhang", Some((0, 5))),
    ImeCommit("张三丰李四王五"),
    Key(Escape),
    Move(300.0, 100.0),
    Frame([Press(1076.0, 620.0), Release(1076.0, 620.0)]),
    Frame([Press(640.0, 36.0), Release(640.0, 36.0)]),
    Resize(960, 540),
    Frame([Press(720.0, 465.0), Release(720.0, 465.0)])
]
'@ | Set-Content -Encoding UTF8 -Path "$proof/main-focus-events.ron"

& $player --project $project --scene $mainScene --width 1280 --height 720 `
    --canvas-event-script "$proof/main-focus-events.ron" `
    --headless-capture "$proof/player-final-540p.png" | Tee-Object -FilePath "$proof/player-events.log"
if ($LASTEXITCODE -ne 0) { throw "player main event-script failed" }
```

### 7.5 需独立 Windows 桌面会话实测的物理手柄与系统级 IME 边界

以下 6 项硬件／OS 耦合项在活动桌面会话连接真实外设验收并单独记入 `docs/testing-batches.md`：
1. **XInput 与 HID 双驱动极性对齐与单手柄双节点去重**（Xbox / DualSense 连接时不发生双倍导航步进）；
2. **按住摇杆或按住确认键中途拔插 USB／蓝牙热插拔断连清理**（`disconnect()` 同帧归零摇杆、取消 `SubmitLatch` 且无幽灵连发）；
3. **硬件摇杆零点微漂移（`< 0.35`）与双物理手柄并存抗干扰**；
4. **Windows TSF / IMM32 候选浮窗在 `100% / 150% / 200%` DPI 及停靠视口黑边下的跟随对齐**；
5. **真实拼音组合期硬件 `Enter / Esc / Tab / Arrow` 被 OS 消费后的防残余穿透验证**；
6. **`Alt+Tab` 切窗与 Editor 面板跨框点击交接时的按键与预编辑清理验证**。
