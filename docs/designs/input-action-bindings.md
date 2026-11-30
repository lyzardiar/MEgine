# 键鼠游戏动作与可重绑配置规格（`input-action-bindings`）

- **任务编号**：`task_923c2eca`（下游衔接交互与界面 UE 任务：`task_01e68c2a`）
- **所属分期**：[unity-capability-roadmap.md](unity-capability-roadmap.md) Phase 2C／4A（命名动作映射、运行态按键重绑、Canvas 文本与 IME 优先级协同闭环）
- **前置规格**：[canvas-mask-scroll-input.md](canvas-mask-scroll-input.md) · [canvas-focus-navigation.md](canvas-focus-navigation.md) · [canvas-standard-controls.md](canvas-standard-controls.md) · [canvas-platformer-sample.md](canvas-platformer-sample.md) · [script-component-lifecycle.md](script-component-lifecycle.md)
- **源码与门禁基线**：`crates/me-platform/src/{lib.rs, input.rs, window.rs, vfs.rs}` · `crates/me-ui-bridge/src/{canvas_nav_input.rs, canvas_input_field.rs, canvas_replay.rs}` · `crates/me-script/src/{host_api.rs, codegen.rs, sdk_behavior.d.ts}` · `crates/me-editor/src/{game_input.rs, game_nav_bridge.rs, scene_ops.rs}` · `crates/me-player/src/{main.rs, args.rs, canvas_input.rs, canvas_events.rs, native_canvas.rs}` · `crates/me-cli/src/build_cmd.rs` · [check-arch.py](../../scripts/check-arch.py)

---

## 1. 范围、现状缺口与模块切分

### 1.1 目标范围与非目标边界

本规格在现有 `me-platform::InputState` 物理键鼠状态与 `me-ui-bridge` Canvas 指针／焦点／文本输入路由之上，定义**命名动作（Input Action）**、**动作组（Action Map）**、**双槽键鼠触发与修饰键仲裁**、**绑定冲突检测与消解**、**五层事件消费优先级（含 `UiInputField` 与中文 IME 屏蔽）**、**切窗与失焦时的在途动作 `Canceled` 清理与捕获释放**、**运行态交互监听重绑（Listen-to-Rebind）**、**工程基线与用户本地覆盖分离持久化**、**三级默认恢复**、**旧项目零配置默认回退**及**双端共用逐步动作事件真值夹具**。

以下内容不在首版范围（预留扩展接口）：
- 手柄轴／按键重绑与触屏虚拟摇杆映射（手柄继续沿用 `GamepadState` 与 `CanvasNavInput` 既有通道）；
- 多键顺序搓招（Chord Sequence）与长按蓄力时长阈值状态机（长按计时由业务脚本基于 `Started / Pressed / Released / Canceled` 四态计算）。

### 1.2 现有双端输入链路缺口核对

1. **双端 `GameInputState` 重复定义且鼠标按键不对称**：`crates/me-player/src/canvas_input.rs` 与 `crates/me-editor/src/game_input.rs` 各自维护私有的 `GameInputState`；且 Editor `flush_game_pointer`（`game_input.rs:90-95`）仅向游戏侧转发 `MouseButton::Left`，遗漏了 `Right / Middle / Back / Forward`。
2. **聚焦 `UiInputField` 未彻底阻断物理按键动作且修饰键被误清**：`canvas_input.rs:175-178` 在 `consumption.typed_chars == true` 时将 `clean.modifiers` 清零；且当玩家按住移动键（如 `D`）途中点击聚焦 `UiInputField` 输入文字时，缺少将已按住动作转为 `Canceled`（而非伪造 `Released`）并屏蔽全部后续物理键盘动作的统一门控。
3. **Editor 宿主全局快捷键边界**：`game_nav_bridge.rs:26-38` 在 Game 视口捕获态下优先拦截 `Ctrl+P`、`Ctrl+Digit1..5/8` 与非文本编辑态的 `Shift+Space`（最大化面板），规格需明确宿主保留快捷键与运行态重绑监听期的协同规则。

### 1.3 模块职责切分（遵守 `scripts/check-arch.py` 六项红线）

`me-platform` 属于**物理零 ECS 依赖且零 `serde_json` 包**，`me-script` 属于**零 `serde_json` 包**，全部新增源码单文件严格控制在 `<= 600` 行：

| Crate | 新增／修改模块路径 | 行数预算 | 核心职责边界 |
| --- | --- | --- | --- |
| `me-platform` | 新增 `src/action_model.rs`、`src/action_eval.rs`、`src/action_rebind.rs`；修改 `src/lib.rs` | 新文件各 `<= 380` 行 | 物理零 ECS、零 `serde_json`：定义 `InputActionAsset`、`ActionMapDef`、`ActionDef`、`InputBinding`、`ModifierMask`、`ConflictPolicy`、`UserInputOverrides`（RON 编解码）、四态求值器 `ActionEvaluator`、防幽灵重入锁存（`AwaitingNeutral`）与交互监听状态机 `RebindSession`。 |
| `me-ui-bridge` | 新增 `src/input_actions.rs`；修改 `src/canvas_replay.rs`、`src/lib.rs` | 新文件 `<= 280` 行 | 定义 Editor 与 Player 共用的 ECS 资源 `GameActionRuntime` 与单帧过滤汇流函数（统一消费 `CanvasNavConsumption`、聚焦 `UiInputField` 与指针遮挡结果）；扩展 `ScriptEvent / ScriptKey` 支持全字母、数字、修饰键、鼠标五键与失焦／重获焦点回放。 |
| `me-script` | 新增 `src/host_api/input_actions.rs`；修改 `src/host_api.rs`、`src/codegen.rs`、`src/sdk_behavior.d.ts` | 新文件 `<= 260` 行 | 零 `serde_json` 暴露 `ME.input.*` 与 `ctx.input.*` 即时状态查询与 `StagedScriptOps` 受控重绑／开关／重置／保存接口，单槽异常自动原子回滚。 |
| `me-editor` / `me-player` / `me-cli` | 新增 `me-editor/src/headless_input_actions.rs`；修改 `game_input.rs`、`game_nav_bridge.rs`、`me-player/src/{args.rs, canvas_input.rs, canvas_events.rs}`、`me-cli/src/build_cmd.rs` | 新文件 `<= 420` 行 | 补齐 Editor Game 视口五键鼠标转发；接入 `Play / Pause / Step / Stop` 隔离；Player 新增 `--input-overrides <path>` 参数与动作事件 `Checkpoint` 断言；`me-cli build` 自动打包 `ProjectSettings/InputActions.ron`。 |

---

## 2. 动作标识、修饰键精确仲裁、冲突规则与旧项目默认

### 2.1 稳定动作标识、动作组与双槽绑定模型

```rust
use crate::input::{KeyCode, MouseButton};
use serde::{Deserialize, Serialize};

pub const INPUT_ACTIONS_SCHEMA_VERSION: u32 = 1;
pub const SLOTS_PER_ACTION: usize = 2; // Slot 0 = Primary, Slot 1 = Secondary

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Hash, Ord, PartialOrd, Serialize, Deserialize)]
pub struct ModifierMask {
    #[serde(default)]
    pub ctrl: bool,
    #[serde(default)]
    pub shift: bool,
    #[serde(default)]
    pub alt: bool,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Hash, Serialize, Deserialize)]
pub enum InputTrigger {
    #[default]
    Unbound,
    Key(KeyCode),
    Mouse(MouseButton),
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Hash, Serialize, Deserialize)]
pub struct InputBinding {
    pub trigger: InputTrigger,
    #[serde(default)]
    pub modifiers: ModifierMask,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActionDef {
    pub name: String,
    pub bindings: [InputBinding; SLOTS_PER_ACTION],
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActionMapDef {
    pub name: String,
    #[serde(default = "default_true")]
    pub default_enabled: bool,
    pub actions: Vec<ActionDef>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct InputActionAsset {
    #[serde(default = "schema_v1")]
    pub schema_version: u32,
    pub maps: Vec<ActionMapDef>,
}
```

1. **命名与全限定标识契约**：
   - `map.name` 与 `action.name` 均须满足：长度 `1..=64` 字节，仅允许 ASCII 字母、数字、下划线 `_` 与连字符 `-`（`[A-Za-z0-9_-]+`），**严格区分大小写**，禁止含 `/` 或空白字符。
   - 运行时与脚本 API 统一采用全限定动作标识 `"<map_name>/<action_name>"`（如 `"Gameplay/Jump"`、`"Gameplay/Dash"`、`"UI/Pause"`）。非法格式或未定义名称在查询时返回 `false / null` 并记录单次去重告警 `UnknownOrInvalidActionId`，在写入接口抛出确定性错误。
   - 同一 `InputActionAsset` 内 `map.name` 必须唯一；同一 `ActionMapDef` 内 `action.name` 必须唯一。每个动作固定拥有 `Slot 0`（主绑定 Primary）与 `Slot 1`（副绑定 Secondary），任一槽位满足触发条件即激活该动作。
2. **可绑定触发源边界**：
   - 允许绑定 `KeyCode` 具名枚举值（`A..Z`、`Digit0..Digit9`、功能键、方向键、修饰键等）与全部 5 个鼠标键 `MouseButton::{Left, Right, Middle, Back, Forward}`，或置为 `InputTrigger::Unbound`。
   - **禁止绑定未知扫描码 `KeyCode::Other(_)` 与系统 `Super/Win` 键**：尝试写入或监听收到 `KeyCode::Other(_)` 时忽略并提示 `UnsupportedPhysicalKey`。

### 2.2 修饰键规范化、最长修饰集优先仲裁与保持锁存规则

1. **左右修饰键折叠与自修饰归一化**：
   - 实时硬件修饰态由 `InputState` 物理按住集合计算：`ctrl = is_key_down(ControlLeft) || is_key_down(ControlRight)`，`shift = is_key_down(ShiftLeft) || is_key_down(ShiftRight)`，`alt = is_key_down(AltLeft) || is_key_down(AltRight)`（不依赖平台失步的 `ModifiersChanged` 事件）。
   - **主键自身为修饰键时的自豁免规则**：若 `trigger` 本身为 `Key(ShiftLeft | ShiftRight)`，归一化自动强制 `modifiers.shift = false`（`Control*`、`Alt*` 同理），从而天然支持“单独绑定 `ShiftLeft` 为冲刺”或“绑定 `Ctrl + ShiftLeft`”。
2. **同组精确修饰匹配与最长修饰集独占仲裁（Specificity Precedence）**：
   - 在**同一个已启用 `ActionMap`** 内，当某主键 $T$（如 `Key(E)` 或 `Mouse(Left)`）在本帧发生**新物理按下**时：
     - 候选槽位必须满足 `binding.modifiers == current_modifiers`（**精确匹配**：若某动作仅绑定无修饰 `E`，当玩家按住 `Shift` 再按 `E` 时，`current_modifiers.shift == true != false`，无修饰 `E` **绝不触发**；若同时绑定了 `E` 与 `Shift + E`，按下 `Shift + E` 精确且唯一命中 `Shift + E`）。
     - **纯修饰键单绑与组合键共存仲裁**：若动作 $A_1$ 绑定单键 `Key(ShiftLeft)`（`modifiers = NONE`），动作 $A_2$ 绑定 `Shift + Key(E)`：当按下 `ShiftLeft` 瞬间 $A_1$ 正常激活；随后按下 `E` 触发 $A_2$ 时，$A_1$ 保持按住或按业务读取，$A_2$ 精确触发，互不阻塞。
3. **按住锁存（Active Latch）与“先松修饰键、后松主键”确定性规则**：
   - 一旦某绑定槽 `(action_id, slot_idx)` 在帧 $t_0$ 通过精确修饰匹配进入激活锁存态，其锁存释放条件**仅绑定于该槽主键 $T$ 的物理按住态**：
     - 在帧 $t > t_0$，只要主键 $T$ 仍处于物理按住且未被高优先级层抢占取消，即使玩家**先松开了修饰键 `Shift`**，该槽位继续保持 `Pressed`（杜绝先松 `Shift` 导致角色空中冲刺提前断掉或漏发释放事件）；
     - 同时，因主键 $T$ 在松开 `Shift` 的那一帧并无新的 `just_pressed` 物理按下边沿，同组内绑定在裸键 $T$（`modifiers = NONE`）上的另一动作**绝不会在松开 `Shift` 瞬间凭空触发 `Started`**；
     - 当主键 $T$ 最终物理松开时，原锁存动作正常产出 `Released` 并解除锁存。
   - **双槽接力不中断规则**：同一动作若 `Slot 0 = Key(W)`、`Slot 1 = Key(ArrowUp)`，按住 `W` 期间再按下 `ArrowUp` 不重复发出 `Started`；随后松开 `W` 但仍按住 `ArrowUp` 时动作保持 `Pressed`（不发 `Released`），直至最后一个激活槽 `ArrowUp` 也松开才发出 `1` 次 `Released`。

### 2.3 绑定冲突分类与仲裁真值表

规范化后的非空绑定 `InputBinding { trigger != Unbound, modifiers }` 按以下四类规则判定冲突：

| 冲突类别 | 触发条件 | 默认仲裁与运行态行为 |
| --- | --- | --- |
| **同组完全相同绑定冲突**<br/>`SameMapExactConflict` | 同一 `ActionMap` 内两个不同动作（或同一动作的两槽）拥有完全相同的 `(trigger, normalized_modifiers)` | • **交互／脚本重绑**：按传入策略执行——`ConflictPolicy::Reject`（默认：拒绝写入并返回冲突动作标识 `conflicting_action` 供设置面板提示确认）、`ConflictPolicy::Swap`（将原绑定换给对方冲突槽，实现无损互换）、`ConflictPolicy::UnbindExisting`（将对方冲突槽置为 `Unbound` 并夺取该键）。<br/>• **手写／损坏 RON 文件加载**：保留同组内按声明顺序首次出现的绑定，将后续重复槽降级为 `Unbound` 并输出 1 次去重告警 `DuplicateActionBinding`。 |
| **跨动作组同键共享**<br/>`CrossMapSharedTrigger` | 不同 `ActionMap`（如 `"Gameplay/Interact"` 与 `"Vehicle/Exit"` 均绑 `Key(E)`，或 `"Gameplay"` 与 `"UI"`）使用相同绑定 | **合法非阻塞**：允许保存与重绑。若两个 `ActionMap` 在运行期互斥启用则仅启用组响应；若两组同时处于 `enabled == true`，同一帧按 `maps` 声明顺序各自独立更新状态。 |
| **交互监听保留取消键**<br/>`EscapeCancelReserved` | 运行态交互重绑会话（`RebindSession::Listening`）期间用户按下无修饰 `Key(Escape)` | 固定解释为**取消本次重绑监听**（原绑定不变），不将 `Escape` 写入目标槽；若业务确需将某动作绑为 `Escape`（如 `"UI/Pause"` 默认值），通过资产配置或显式 `bindAction` API 直接设置。 |
| **Editor 宿主外壳保留快捷键**<br/>`EditorHostShortcut` | 仅在 `me-editor` 窗口捕获态下：`Ctrl+P`、`Ctrl+Digit1..5/8`、非编辑且非重绑监听态的 `Shift+Space` | 由 Editor 外壳优先消费以保障停止运行与面板切换安全；独立 `me-player` 无此限制。夹具与工程默认绑定避开上述 3 组 Editor 保留组合（如组合动作默认采用 `Shift + E` 或 `Ctrl + R`）。 |

### 2.4 旧项目零配置默认动作表（`InputActionAsset::builtin_default()`）

当打开或运行不包含 `ProjectSettings/InputActions.ron` 的历史工程（如 `assets/canvas-2d-mvp`、`assets/orca-bistro` 等）时，运行时在内存中只读合成以下内置默认表，**严禁在只读打开、Play 或打包前向源工程目录自动创建文件或将 `scene_dirty` 置为 `true`**：

| 动作组（`default_enabled`） | 动作名（全限定 ID） | `Slot 0`（Primary） | `Slot 1`（Secondary） | 默认用途 |
| --- | --- | --- | --- | --- |
| `"Gameplay"` (`true`) | `"Gameplay/MoveUp"` | `Key(W)` | `Key(ArrowUp)` | 向上／前进 |
| `"Gameplay"` (`true`) | `"Gameplay/MoveDown"` | `Key(S)` | `Key(ArrowDown)` | 向下／后退／下蹲 |
| `"Gameplay"` (`true`) | `"Gameplay/MoveLeft"` | `Key(A)` | `Key(ArrowLeft)` | 向左移动 |
| `"Gameplay"` (`true`) | `"Gameplay/MoveRight"` | `Key(D)` | `Key(ArrowRight)` | 向右移动 |
| `"Gameplay"` (`true`) | `"Gameplay/Jump"` | `Key(Space)` | `Unbound` | 跳跃 |
| `"Gameplay"` (`true`) | `"Gameplay/Sprint"` | `Key(ShiftLeft)` | `Unbound` | 冲刺／加速 |
| `"Gameplay"` (`true`) | `"Gameplay/SpecialInteract"` | `Shift + Key(E)` | `Unbound` | 带修饰键交互／蓄力技 |
| `"Gameplay"` (`true`) | `"Gameplay/Interact"` | `Key(E)` | `Unbound` | 普通交互 |
| `"Gameplay"` (`true`) | `"Gameplay/PrimaryFire"` | `Mouse(Left)` | `Key(J)` | 主攻击／开火 |
| `"Gameplay"` (`true`) | `"Gameplay/SecondaryAction"` | `Mouse(Right)` | `Key(K)` | 副动作／瞄准 |
| `"UI"` (`true`) | `"UI/Pause"` | `Key(Escape)` | `Key(P)` | 暂停／返回菜单 |
| `"UI"` (`true`) | `"UI/Inventory"` | `Key(I)` | `Key(Tab)` | 打开／关闭背包 |

---

## 3. 五层事件消费优先级、Canvas 文本／IME 屏蔽与失焦取消契约

### 3.1 单帧五层严格输入消费瀑布（Editor 与 Player 100% 共用）

```mermaid
flowchart TD
    Raw["平台原始事件流<br/>(Key Down/Repeat/Up, Mouse 5 Buttons, Modifiers, Text, IME, Focus)"] --> L0["L0 宿主门控与窗口生命周期<br/>(失焦 Focused(false) / Editor 非捕获或 Pause / Editor 全局保留键)"]
    L0 --> L1{"L1 RebindSession<br/>处于 Listening?"}
    L1 -- "是 (独占拦截)" --> Reb["蓄积修饰键并捕获单次键/鼠完成重绑<br/>(Escape 取消监听; 0 事件漏入 Canvas 或游戏动作)"]
    L1 -- "否" --> L2["L2 Canvas 聚焦 UiInputField 文本编辑与 IME 组合门控<br/>(focused_input.is_some() || input_is_composing())"]
    L2 --> L3["L3 Canvas 指针射线阻断与焦点导航控件<br/>(blocks_raycasts 屏蔽鼠标键; CanvasNavConsumption 屏蔽已消费导航键)"]
    L3 --> L4["L4 游戏动作组求值器 (GameActionRuntime)<br/>产出 Started / Pressed / Released / Canceled"]
```

各层精确拦截与透传规则如下：

1. **L0 宿主门控**：
   - `me-player`：窗口未获焦点时忽略新输入；收到 `WindowEvent::Focused(false)` 时立即执行 §3.3 失焦全清。
   - `me-editor`：仅当 `state.game_captured()`（即 `is_playing && !is_paused && !frame_dbg.frozen(2) && game_input.captured && focus_panel == FocusPanel::Game`）为真时向 L1–L4 输送输入；同时将 `MouseButton::{Left, Right, Middle, Back, Forward}` 全部接入 `game_input.rs` 转发链路。
2. **L1 运行态交互重绑独占层（`RebindSession::Listening`）**：
   - 处于 `Listening` 期间，所有新到达的键盘按下／松开与鼠标按键事件由重绑监听器**独占消费**（禁止触发 Canvas 按钮点击、禁止触发 `UI/Pause` 或任何游戏动作）。
   - 进入 `Listening` 的同一帧，若目标动作或其他已启用动作正处于 `Pressed` 按住态，立即对其结算 `Canceled` 并解除保持。
3. **L2 Canvas `UiInputField` 文本编辑与中文 IME 最高 UI 键盘优先级**：
   - 判定条件：`let text_editing = canvas_runtime.focused_input().is_some() || canvas_runtime.input_is_composing() || nav_output.consumption.typed_chars || nav_output.consumption.ime;`。
   - **全键盘动作硬屏蔽规则**：只要 `text_editing == true`，**全部 `InputTrigger::Key(_)` 触发器（含 `W/A/S/D`、`Space`、数字键、方向键、`Enter`、`Escape`、`Backspace` 及 `Ctrl+C/V/X/A`）对 L4 游戏动作求值器完全不可见**——玩家在输入框内打字或使用中文输入法选词（`Ime::Preedit` / `Ime::Commit`）时，绝不触发跳跃、移动、打开背包或暂停！
   - **按住途中聚焦文本框的即时取消**：若帧 $t-1$ 玩家正按住 `Key(D)` 触发 `"Gameplay/MoveRight"`，在帧 $t$ 用鼠标点击激活了某个 `UiInputField` 使 `text_editing` 变为 `true`，则 `"Gameplay/MoveRight"` 在帧 $t$ **立即产出 `Canceled`（`just_canceled = true, is_pressed = false, just_released = false`）**。
   - **文本框外鼠标点击规则**：当 `text_editing == true` 时，鼠标点击 `UiInputField` 外部区域会先由 Canvas 指针路由解除 `UiInputField` 焦点：若该点击命中其他 `blocks_raycasts` UI 控件则按 L3 屏蔽鼠标动作；若点击落在无 UI 遮挡的世界空白区，则解除文本焦点并允许世界鼠标动作按配置响应。
4. **L3 Canvas 指针命中遮挡与焦点导航消费**：
   - **鼠标按键遮挡**：对任一鼠标按键 `btn`，当 `PointerAction::Press(btn)` 命中 `effective_blocks_raycasts == true` 的 Canvas 节点（`event.consumed == true`）时，置 `owned_mouse_buttons.insert(btn)` 直至该键物理释放，期间屏蔽 L4 中绑定在 `Mouse(btn)` 上的游戏动作（点击 HUD 按钮绝不误触发 `"Gameplay/PrimaryFire"`）；未命中 UI 的世界空白区点击正常传入 L4。
   - **键盘导航按需消费与修饰键保真**：对非文本编辑态下的焦点控件（`UiButton / UiSlider / UiToggle / UiDropdown`），仅屏蔽 `nav_output.consumption.consumes_key(key) == true` 的具体导航／提交键（如聚焦按钮消费 `Enter / Space`、聚焦滑块消费对应方向键），**其余未被消费的游戏按键（如按住 `ShiftLeft` 或按 `E`、`J`）及实时硬件修饰键状态原样透传至 L4**（修复旧 `canvas_input.rs` 误清 `modifiers` 的缺陷）。

### 3.2 动作四态边沿定义（`ActionState`）

每个命名动作在每帧 `Stage::Input`（早于 `FixedUpdate` 与 `ScriptUpdate`）求值后暴露四个布尔标志与有序事件记录 `ActionEvent { action_id, phase, frame }`：

| 状态查询／事件相位 | 精确触发条件与持续帧数 | 关键防呆约束 |
| --- | --- | --- |
| `just_pressed` / `ActionPhase::Started` | 动作在上一帧 `is_pressed == false`，且本帧至少有 1 个未处于 `AwaitingNeutral` 的绑定槽通过 L0–L3 过滤与精确修饰匹配发生新物理按下。仅持续 **1 帧**。 | OS 键盘自动连发（`KeyPhase::Repeat` / `repeat == true`）在 `InputState::set_key_event` 层直接过滤，**严禁重复产生 `Started`**。 |
| `is_pressed` / `ActionPhase::Pressed` | 动作当前至少有 1 个已锁存绑定槽的主键仍处于有效按住态且未被强制取消。在按住的首帧及后续保持帧均为 `true`。 | 在同帧快点（`KeyPhase::Tap`，同帧按下并正常释放）中，同一帧内 `just_pressed == true`、`just_released == true`、帧末残余 `is_pressed == false`，事件队列按序产出 `[Started, Released]`。 |
| `just_released` / `ActionPhase::Released` | 动作在上一帧（或同帧 `Tap` 前半拍）处于已锁存按住态，且本帧因最后一个锁存槽的**主键正常物理松开**而退出按住态。仅持续 **1 帧**。 | **仅限正常物理松开**；任何失焦、切窗、UI 抢占、禁用动作组或重绑中断均严禁产生 `Released`！ |
| `just_canceled` / `ActionPhase::Canceled` | 动作原本处于已锁存按住态，在本帧因 §3.3 任一中断条件被强制剥夺输入所有权。仅持续 **1 帧**，同帧 `is_pressed = false` 且 **`just_released = false`**。 | 供蓄力弓箭、拖拽瞄准、持续施法等逻辑安全中止动作而不误发射。 |

### 3.3 切窗、失焦、抢占清理与重获焦点防幽灵（`AwaitingNeutral`）真值表

| 中断或切换场景 | 平台／Canvas 捕获清理动作 | 在途按住动作状态转换 | 恢复／重获焦点防幽灵规则（`AwaitingNeutral`） |
| --- | --- | --- | --- |
| **1. 操作系统切窗／窗口失焦**<br/>`WindowEvent::Focused(false)` / `CanvasEvent::FocusLost` | 立即调用 `InputState::clear_all_holds()` 清空按键、鼠标保持集、修饰键与未提交 `ImeState`；释放 Canvas 指针拖拽捕获（触发 `PointerAction::Cancel`）。若正处于 `RebindSession::Listening`，自动取消重绑并保留原绑定。 | 所有当前 `is_pressed == true` 的动作同帧统一产出 **`ActionPhase::Canceled`**（`just_canceled = true, just_released = false, is_pressed = false`）。 | 窗口重获焦点后，若玩家在窗口外早已按住某键且重获焦点后收到保持或后续释放：未见新 `Down` 边沿绝不触发 `Started`；释放未锁存键亦不产生孤立 `Released`。 |
| **2. Editor Game 视口释放捕获／暂停／Stop**<br/>点击其它面板、`Esc` 退出捕获、点击 `Pause` 或 `Stop` | `release_game_input()` 清空 `held_keys`、释放指针捕获与 IME 光标区；`Stop` 销毁运行期临时重绑状态。 | `Pause` 或释放捕获当帧，所有在途按住动作立即产出 **`Canceled`**；`Pause` 冻结期间 L4 输出全 `false`。 | 取消 `Pause` 或重新点击进入 Game 视口时，点击瞬间若仍在物理按住旧键，记入 `awaiting_neutral` 锁存集，**必须先物理松开一次再按下才允许重新触发 `Started`**。 |
| **3. 按住键盘动作途中聚焦 `UiInputField` 或启动 IME** | 键盘所有权移交 L2 文本编辑层。 | 所有由 `InputTrigger::Key(_)` 锁存的在途动作同帧立即产出 **`Canceled`**。 | 点击空白处退出 `UiInputField` 焦点时，当时仍物理按住的键盘键自动加入 `awaiting_neutral`，防止刚关掉聊天框角色就因残留按住态失控冲出。 |
| **4. 运行期禁用所属动作组**<br/>`setActionMapEnabled(map, false)` | 保持其他动作组与底层硬件状态不变。 | 该 `map` 下所有 `is_pressed == true` 的动作同帧产出 **`Canceled`** 并清空锁存。 | 重新设 `setActionMapEnabled(map, true)` 时，当时已处于物理按住的触发源记入 `awaiting_neutral`，须重新按下才触发。 |
| **5. 按住期间重绑／重置该动作或启动 `Listening`** | 更新绑定表或进入 L1 独占监听。 | 被修改绑定槽所支撑的在途按住动作同帧产出 **`Canceled`**。 | 重绑完成后，正在物理按住的刚刚用于完成重绑的那枚按键自动置入 `awaiting_neutral`，**绝不在完成重绑的同帧或下一帧立刻误触发新绑定的动作**！ |

---

## 4. 运行态重绑、双层本地持久化、默认恢复与脚本宿主接口

### 4.1 工程基线资产与用户本地覆盖分离架构

1. **层 1 · 工程只读基线配置（`ProjectSettings/InputActions.ron`）**：
   - 由开发者纳入 Git 版本管理；缺失时在内存使用 §2.4 `InputActionAsset::builtin_default()`。
   - `me-cli build` 打包独立 Player（Windows / Web）时，若源工程存在 `ProjectSettings/InputActions.ron`，原样复制至 `<out_dir>/ProjectSettings/InputActions.ron`。
   - **运行态保护铁律**：游戏运行期（无论在 Editor `Play` 还是独立 `me-player`）的任何重绑或恢复默认操作**严禁修改 `ProjectSettings/InputActions.ron`**。
2. **层 2 · 用户本地稀疏覆盖配置（`UserInputOverrides`）**：
   - 文件格式为 UTF-8 RON（`schema_version: 1`），仅按 `(map, action, slot)` 稀疏存储相对基线发生变更的槽位（支持覆写为新键鼠组合，或覆写为 `Unbound` 显式解绑某默认键）：
     ```ron
     (
         schema_version: 1,
         overrides: [
             (map: "Gameplay", action: "Jump", slot: 0, binding: (trigger: Key(K), modifiers: (ctrl: false, shift: false, alt: false))),
             (map: "Gameplay", action: "PrimaryFire", slot: 1, binding: (trigger: Unbound, modifiers: (ctrl: false, shift: false, alt: false))),
         ],
     )
     ```
   - **双端落盘路径与隔离契约**：
     - 独立 `me-player`：默认路径为 `<project_root_or_executable_dir>/Save/input_overrides.ron`；同时在 `crates/me-player/src/args.rs` 新增可选参数 **`--input-overrides <path>`**，供自动化无窗口验收指定 `tmp/docs-artifacts/...` 下的独立路径，实现零全局污染。写入采用同目录 `.tmp` 临时文件 + 原子重命名。
     - `me-editor` Play 模式：默认在内存沙箱运行（若测试显式挂载临时覆盖路径则读写该临时路径）；点击 `Stop` 退出 Play 模式时，彻底重置运行期 `GameActionRuntime`，**绝不将 `EditorState.scene_dirty` 置为 `true`，绝不污染编辑器自身快捷键**。
   - **加载合并、孤儿忽略与损坏自愈**：
     - 启动时先加载层 1 基线，再按序套用 `overrides`：
       1) 若文件不存在：静默使用基线，零告警；
       2) 若文件 RON 语法错误或 `schema_version != 1`：输出 1 次去重告警 `CorruptInputOverrides`、**保留磁盘原损坏文件不静默覆写**（直到用户主动执行下一次保存覆盖），内存安全回退至层 1 基线；
       3) 若某条 `override` 指向的 `map` 或 `action` 在当前工程基线中不存在，或 `slot >= 2`：输出 1 次去重提示并忽略该孤立条目，其余合法覆盖照常生效；
       4) 若套用某条 `override` 后与同组另一动作的基线默认槽产生同键冲突，优先保留用户显式 `override` 并将被冲突的基线未覆盖槽临时退让为 `Unbound`（输出 1 次去重告警），确保用户自定义键位必生效。

### 4.2 交互监听重绑状态机（`RebindSession`）与三级默认恢复

1. **修饰键蓄积与完成判定状态机**：
   - 调用 `start_interactive_rebind(action_id, slot, conflict_policy)` 进入 `RebindStatus::Listening { action_id, slot, held_modifiers }`：
     - **取消分支**：收到无修饰 `Key(Escape)` Down、窗口失焦、调用 `cancel_interactive_rebind()` 或超出可选超时（默认 `10.0s`）时，状态转为 `RebindStatus::Canceled { reason }`，原绑定 **100% 不变**。
     - **非修饰主键／鼠标键分支**：当玩家按下任意非修饰键 `Key(K)`（如先按住 `ShiftLeft` 再按 `K`）或任意 `MouseButton` 时，立即合成候选绑定 `InputBinding { trigger, modifiers: current_modifiers }` 并执行 §2.3 冲突仲裁：
       - 若 `conflict_policy == Reject` 且存在同组冲突：状态转为 `RebindStatus::RejectedConflict { candidate, conflicting_action }`（供 UI 弹窗展示“与 XX 冲突：是否交换／替换／重试”），原绑定保持不变；
       - 若无冲突或策略为 `Swap / UnbindExisting`：原子更新绑定表，将刚按下的触发键置入 `awaiting_neutral` 锁存集，状态转为 `RebindStatus::Completed { action_id, slot, binding }`。
     - **纯修饰键单绑分支**：若玩家按下 `ShiftLeft`（或 `ControlLeft / AltLeft`）期间**未按下任何其他键**，并在随后**松开该修饰键**时，识别为用户意图单独绑定该修饰键本身，合成 `InputBinding { trigger: Key(ShiftLeft), modifiers: NONE }` 执行同一冲突校验与提交！
2. **三级默认恢复契约**：
   - `reset_binding_slot(action_id, slot)`：将该槽位恢复为层 1 基线默认值，并移除对应 `(map, action, slot)` 覆盖项（若恢复后基线默认键正被同组另一用户覆盖槽占用，按 `Swap` 或将冲突覆盖槽一并提示／退让以保持同组无重复硬冲突：规范固定为**若基线默认键与同组另一自定义覆盖槽冲突，同步将该冲突槽恢复为基线默认**，保证恢复默认永远成功且零同组冲突）。
   - `reset_action_bindings(action_id)`：同时恢复该动作的 `Slot 0` 与 `Slot 1`。
   - `reset_all_bindings(optional_map)`：恢复指定 `ActionMap` 或全工程全部动作的基线默认值并清空对应覆盖条目。

### 4.3 零 `serde_json` 的 QuickJS 脚本宿主接口（供游戏逻辑与 `task_01e68c2a` 设置面板调用）

在 `ME.input`（及组件上下文 `ctx.input`）暴露以下强类型接口（只读查询即时返回当前帧快照；修改操作写入 `StagedScriptOps`，若同一回调后续抛错或超时则整批原子回滚）：

| 接口签名（`@mengine/sdk` TypeScript 声明） | 运行时语义与异常校验契约 |
| --- | --- |
| `isActionPressed(actionId: string): boolean` | 返回动作本帧是否处于持续按住态（`Pressed`）。未知 ID 返回 `false`。 |
| `wasActionJustPressed(actionId: string): boolean` | 返回动作本帧是否刚触发按下边沿（`Started`）。 |
| `wasActionJustReleased(actionId: string): boolean` | 返回动作本帧是否正常物理松开（`Released`）。失焦或 UI 抢占取消时为 `false`。 |
| `wasActionJustCanceled(actionId: string): boolean` | 返回动作本帧是否因失焦、切窗、聚焦文本框、禁用组或重绑而被强制中断（`Canceled`）。 |
| `isActionMapEnabled(mapName: string): boolean` | 查询指定动作组当前是否启用。 |
| `getActionBindingLabel(actionId: string, slot: 0 \| 1): string \| null` | 返回规范化人类可读键名（如 `"Space"`、`"Shift + E"`、`"Mouse Left"`、`"Unbound"`）；未知动作返回 `null`。 |
| `getRebindState(): { status: "Idle" \| "Listening" \| "Completed" \| "Canceled" \| "Conflict"; actionId?: string; slot?: number; candidateLabel?: string; conflictingAction?: string; reason?: string }` | 返回原生 JS 冻结对象（零 `serde_json`），驱动设置面板实时刷新“请按键…”提示与冲突弹窗。 |
| `setActionMapEnabled(mapName: string, enabled: boolean): void` | 参数类型非法抛 `TypeError`；未知组名抛 `RangeError`；禁用时对组内在途按住动作触发 `Canceled`。 |
| `startInteractiveRebind(actionId: string, slot: 0 \| 1, policy?: "Reject" \| "Swap" \| "UnbindExisting"): void` | 启动 L1 交互监听（默认 `"Reject"`）；非法 `actionId` 或 `slot` 越界抛 `RangeError`。 |
| `cancelInteractiveRebind(): void` | 安全中止当前 `Listening` 会话，保留原绑定。 |
| `bindAction(actionId: string, slot: 0 \| 1, spec: string, policy?: "Reject" \| "Swap" \| "UnbindExisting"): boolean` | 规范化字符串直绑（如 `"KeyK"`、`"Shift+KeyE"`、`"MouseRight"`、`"Unbound"`）；`Reject` 遇冲突返回/标记失败且不改原值。 |
| `resetActionBindings(actionId?: string, slot?: 0 \| 1): void` | 传 `(id, slot)` 恢复单槽，传 `(id)` 恢复单动作，无参恢复全部动作组默认绑定。 |
| `saveInputOverrides(): void` | 请求在帧末将当前稀疏覆盖原子持久化至 `input_overrides.ron`（Editor 默认沙箱内存槽，Player 写入本地覆盖路径）。 |

---

## 5. 双端共用输入夹具、18 步动作事件真值表与后台验收规程

### 5.1 原创确定性夹具（`assets/input-action-bindings/`）

所有夹具资产均配齐 `schema_version: 2` `.meta` 侧车并通过 `npm run check:asset-meta`（固定 128 位 `AssetGuid` 前缀 `[73, 78, 80, 65, 198, 42, 77, 145, 161, 88, 34, 210, 12, 90, 0, <id>]`）：
- `ProjectSettings/InputActions.ron`（无 `.meta`，工程配置）：包含默认启用的 `"Gameplay"` 组（`MoveRight = [Key(D), Key(ArrowRight)]`、`Jump = [Key(Space), Unbound]`、`SpecialInteract = [Shift + Key(E), Unbound]`、`Interact = [Key(E), Unbound]`、`PrimaryFire = [Mouse(Left), Key(J)]`）与 `"UI"` 组（`Pause = [Key(Escape), Key(P)]`）。
- `scenes/ActionArena.mscene.ron` + `.meta`（`<id>=1`）：正交主相机 + `ScreenSpaceOverlay` Canvas（`1280×720` 参考分辨率），包含：
  - 世界状态精灵 `ActorIndicator`（默认蓝 `[0,0,255]`，`Jump` 按住时变绿 `[0,255,0]`，`Canceled` 当帧闪黄 `[255,255,0]`，`PrimaryFire` 计数递增）；
  - Canvas `ChatInput`（`UiInputField`，矩形 `(40, 40, 320, 44)`，点击中心 `(200, 62)` 聚焦编辑）；
  - Canvas 按钮：`Btn_HudPing`（矩形 `(40, 110, 180, 44)`，中心 `(130, 132)`，`blocks_raycasts = true`）、`Btn_RebindJump_Reject`（中心 `(130, 190)`，调用 `startInteractiveRebind("Gameplay/Jump", 0, "Reject")`）、`Btn_RebindJump_Swap`（中心 `(330, 190)`，调用 `"Swap"`）、`Btn_ResetDefaults`（中心 `(530, 190)`，调用 `resetActionBindings()` + `saveInputOverrides()`）；
  - HUD 诊断文本 `Txt_JumpBinding`（显示 `getActionBindingLabel("Gameplay/Jump", 0)`）与 `Txt_EventCounters`。
- `Scripts/ActionArenaController.js` + `.meta`（`<id>=2`）：订阅并记录每帧动作事件与计数器供双端断言。
- `repros/action-truth.ron` + `.meta`（`<id>=3`）：Editor `--nographics` 与 `me-player` 共用的 18 帧确定性回放与检查点脚本（扩展 `Checkpoint` 新增 `action_events: Vec<(String, String)>`、`pressed_actions: Vec<String>`、`binding_labels: Vec<(String, u8, String)>` 精确断言）。

### 5.2 Editor 与 Player 共用 18 帧逐步动作事件真值总表（`F01–F18`）

以下真值在 `me-editor --nographics`（Game 视口捕获态）与 `me-player`（`1280×720` 及 `1024×768`）双端执行结果 **100% 逐帧逐事件恒等**：

| 帧号 | 注入原始输入事件序列 | 焦点／重绑状态 | 本帧产出的动作边沿事件（有序） | 当前 `is_pressed` 集合 | 关键屏蔽与状态必过断言 |
| :-: | --- | --- | --- | --- | --- |
| `F01` | `KeyDown(Space)` | 常规游戏态 | `[("Gameplay/Jump", Started)]` | `["Gameplay/Jump"]` | `ActorIndicator` 变绿 `[0,255,0]` |
| `F02` | `KeyRepeat(Space)` | 常规游戏态 | **`[]`（空）** | `["Gameplay/Jump"]` | OS 自动连发不重入 `Started` |
| `F03` | `KeyUp(Space)` | 常规游戏态 | `[("Gameplay/Jump", Released)]` | `[]` | 正常物理释放产出 `Released`，`just_canceled == false` |
| `F04` | `Frame([KeyDown(ShiftLeft), KeyDown(E)])` | 常规游戏态 | `[("Gameplay/SpecialInteract", Started)]` | `["Gameplay/SpecialInteract"]` | **精确修饰匹配**：绑定无修饰 `E` 的 `"Gameplay/Interact"` **0 触发** |
| `F05` | `KeyUp(ShiftLeft)`（仍按住 `E`） | 常规游戏态 | **`[]`（空）** | `["Gameplay/SpecialInteract"]` | **先松修饰键锁存保持**：`SpecialInteract` 不断开，且无修饰 `Interact` 绝不误触发 `Started` |
| `F06` | `KeyUp(E)` | 常规游戏态 | `[("Gameplay/SpecialInteract", Released)]` | `[]` | 主键 `E` 松开后正常产出 `Released` |
| `F07` | 世界空白区 `(900, 360)` `Press -> Release`（同帧左键点击） | 常规游戏态 | `[("Gameplay/PrimaryFire", Started), ("Gameplay/PrimaryFire", Released)]` | `[]` | 无 UI 遮挡时 `Mouse(Left)` 正常触发 `PrimaryFire`（计数 `= 1`） |
| `F08` | `Btn_HudPing` 中心 `(130, 132)` `Press -> Release` | 命中 Canvas 按钮 | **`[]`（空）** | `[]` | **L3 指针遮挡优先级**：`Btn_HudPing` 点击计数 `+1`，**`PrimaryFire` 0 触发**（计数仍为 `1`） |
| `F09` | `KeyDown(D)` | 常规游戏态 | `[("Gameplay/MoveRight", Started)]` | `["Gameplay/MoveRight"]` | 角色进入向右移动按住态 |
| `F10` | 点击 `ChatInput` `(200, 62)` `Press -> Release`（仍按住 `D`） | **`ChatInput` 获焦（L2 激活）** | **`[("Gameplay/MoveRight", Canceled)]`** | `[]` | **L2 抢占即取消**：`MoveRight` 当帧产出 `Canceled` 且 **`Released == false`** |
| `F11` | `Frame([KeyTap(Space), Text(" "), ImePreedit("ni", Some((0,2))), ImeCommit("你好"), KeyTap(Escape)])` | `ChatInput` 编辑与 IME 态 | **`[]`（空）** | `[]` | **文本与 IME 屏蔽**：`ChatInput.text` 含 `" 你好"`（末拍 `Escape` 退出编辑态），全程 `Jump` 与 `UI/Pause` **0 触发**；原未松开的物理 `D` 进入 `awaiting_neutral` 不自发重入 |
| `F12` | `Frame([KeyUp(D), KeyDown(Space)])` | 常规游戏态 | `[("Gameplay/Jump", Started)]` | `["Gameplay/Jump"]` | `D` 释放清除中性锁存且不发孤立 `Released`；新按 `Space` 再次起跳 |
| `F13` | `FocusLost`（模拟 `Alt+Tab` 切窗失焦） | 窗口失焦 | **`[("Gameplay/Jump", Canceled)]`** | `[]` | **切窗失焦清理**：当帧 `Jump` 产出 `Canceled`（`Released == false`），硬件保持集全清 |
| `F14` | 重获焦点后点击 `Btn_RebindJump_Reject` `(130, 190)`，随后注入 `KeyTap(Escape)` | `Listening -> Canceled` | **`[]`（空）** | `[]` | **L1 保留 `Escape` 取消重绑**：`RebindState` 转为 `Canceled`，`Txt_JumpBinding` 仍为 `"Space"`，且 `UI/Pause` **0 触发** |
| `F15` | 点击 `Btn_RebindJump_Reject` `(130, 190)`，注入 `KeyDown(E) -> KeyUp(E)` | `Listening -> Conflict` | **`[]`（空）** | `[]` | **同组冲突拒绝**：因 `E` 已绑在 `"Gameplay/Interact"`，`RebindState` 报告 `status = "Conflict", conflictingAction = "Gameplay/Interact"`，`Jump` 仍保持 `"Space"` |
| `F16` | 点击 `Btn_RebindJump_Reject` `(130, 190)`，注入 `KeyDown(K)`（保持按住 `K`）并在脚本收到 `Completed` 时调 `saveInputOverrides()` | `Listening -> Completed("K")` | **`[]`（空）** | `[]` | **重绑成功且防同帧幽灵触发**：`Txt_JumpBinding` 更新为 `"K"`，`K` 自动进入 `awaiting_neutral`，完成重绑当帧 `Jump` **不误触发** |
| `F17` | `Frame([KeyUp(K), KeyTap(Space), KeyTap(K)])` | 常规游戏态 | `[("Gameplay/Jump", Started), ("Gameplay/Jump", Released)]` | `[]` | 旧键 `Space` 彻底失效（0 事件），松开并重按新键 `K` 精确触发 `Jump` |
| `F18` | 点击 `Btn_ResetDefaults` `(530, 190)`，随后注入 `Frame([KeyTap(K), KeyTap(Space)])` | 恢复默认后游戏态 | `[("Gameplay/Jump", Started), ("Gameplay/Jump", Released)]` | `[]` | **默认恢复**：`Txt_JumpBinding` 当帧回到 `"Space"`，`K` 失效、`Space` 恢复触发，覆盖文件清空 |

**附加跨进程重开与损坏容错必测项（随同自动套件执行）**：
1. **`RB-REOPEN`（覆盖落盘与新进程重开恢复）**：在 `F16` 写出 `<out>/input_overrides.ron` 后，启动全新 `me-player` 进程传入 `--input-overrides <out>/input_overrides.ron`，首帧即断言 `getActionBindingLabel("Gameplay/Jump", 0) == "K"` 且 `KeyTap(K)` 触发 `Jump`；同时校验源工程 `ProjectSettings/InputActions.ron` SHA-256 **零变化**。
2. **`RB-SWAP`（冲突互换策略）**：在 `Btn_RebindJump_Swap`（`policy = "Swap"`）下按 `E`，断言 `"Gameplay/Jump"` 变为 `"E"` 且 `"Gameplay/Interact"` 的 `Slot 0` 原子互换为 `"Space"`。
3. **`RB-CORRUPT`（损坏本地覆盖自愈）**：向 `<out>/corrupt_overrides.ron` 写入非法文本 `"broken_ron((("` 后启动 `me-player`，断言进程退出码 `0`、输出 `1` 条 `CorruptInputOverrides` 告警、原损坏文件未被覆写且动作回退基线 `"Space"`。
4. **`RB-LEGACY`（旧项目默认零污染回归）**：对无 `ProjectSettings/InputActions.ron` 的 `assets/canvas-2d-mvp` 运行 Editor `Play -> Stop` 与 `me-player`，断言内存自动启用 `builtin_default()`、工程目录未生成 `ProjectSettings/`、`scene_dirty == false`，且既有 `1280×720` / `1024×768` 点击翻转回归 100% 通过。

### 5.3 双端后台验证命令与自清理规程

所有临时工程副本、本地覆盖文件、离屏截图与日志统一写入 `tmp/docs-artifacts/testing-batches/input-action-bindings/`，严禁污染 `docs/` 或复制 `target/` 与 `.pdb`：

```powershell
$ErrorActionPreference = 'Stop'
python scripts/check-arch.py
npm run check:asset-meta
cargo test --locked -p me-platform -p me-ui-bridge -p me-script -p me-editor -p me-player --lib
cargo build --locked --release -p me-editor -p me-player

$out = 'tmp/docs-artifacts/testing-batches/input-action-bindings'
# 1. Editor 无窗口后台全量验证（执行 F01..F18、Play/Stop 隔离、冲突互换与旧项目回归）
.\target\release\me-editor.exe --nographics --verify-input-actions "$out/editor"

# 2. Player 双分辨率逐步真值回放与持久化重开恢复验证
foreach ($res in @(@(1280, 720), @(1024, 768))) {
    $ov = "$out/player-overrides-$($res[0])x$($res[1]).ron"
    .\target\release\me-player.exe --project . `
        --scene assets/input-action-bindings/scenes/ActionArena.mscene.ron `
        --event-script assets/input-action-bindings/repros/action-truth.ron `
        --input-overrides $ov `
        --width $res[0] --height $res[1] `
        --headless-capture "$out/player-truth-$($res[0])x$($res[1]).png"
}

# 3. 旧项目无 InputActions.ron 默认兼容回归
.\target\release\me-player.exe --project . `
    --scene assets/canvas-2d-mvp/scenes/Main.mscene.ron `
    --width 1280 --height 720 --simulate-click 640,666 `
    --headless-capture "$out/legacy-canvas-2d-mvp.png"
```
