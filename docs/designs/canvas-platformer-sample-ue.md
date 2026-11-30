# Phase 2 横版样例《萤石矿脉》HUD、背包、暂停与设置交互 UE 规格

- **任务编号**：`task_288fbaa5`（前置界面 UE 设计与实现后走查基准）
- **正式系统规格**：[canvas-platformer-sample.md](canvas-platformer-sample.md)（`task_6fb86113`，Phase 2 准出里程碑）
- **关联子系统规格**：[canvas-auto-layout.md](canvas-auto-layout.md) · [canvas-mask-scroll-input.md](canvas-mask-scroll-input.md) · [canvas-focus-navigation.md](canvas-focus-navigation.md) · [canvas-focus-navigation-ue.md](canvas-focus-navigation-ue.md) · [lighting-2d.md](lighting-2d.md) · [sprite-atlas-pixel-perfect.md](sprite-atlas-pixel-perfect.md) · [script-component-lifecycle.md](script-component-lifecycle.md)

---

## 1. 原创视觉基调、单页合批约束与 Canvas 节点拓扑

### 1.1 《萤石矿脉（Cavern Lantern）》原创 UI 视觉与 `Unlit` 隔离规范

样例位于 `assets/canvas-platformer-sample/`，全部 UI 视觉元素均由原创几何像素纹理 `Textures/PropsAndUi.png`（`128 × 32`, `Nearest`, `PPU = 16`）与现有 `UiCanvas` 标准组件构成，零外部版权素材、零演示专用硬编码分支：

1. **单页图集零拆批约束**：`PropsAndUi.png` 中的紫晶图标 `Crystal`（`slice_id = 1`）、火把图标 `Torch`（`slice_id = 2`）、传送门图标 `Portal`（`slice_id = 4`）、九宫格面板底板 `UiPanel_9Slice`（`slice_id = 6, border = (4,4,4,4)`）与槽位底板 `UiSlot_9Slice`（`slice_id = 7, border = (4,4,4,4)`）统一收录至 `Atlases/Platformer.spriteatlas.ron` 单张 `0` 号 sRGB 图集页，使 `Canvas` 叠加 Pass 在 `2560 × 1440` 下维持极低 DrawCall，支撑 `>= 240 FPS` 准出门禁。
2. **暗场矿洞对比色板与 `Unlit` 亮度恒定铁律**：
   - 面板主底色采用深岩蓝黑 `#161C2AE6`（高对比衬托底层幽暗矿壁），主标题与计数采用冷白 `#F0F6FCFF`（`Luma > 160`），未充能提示采用次级蓝灰 `#94A3B8FF`，紫晶强调色采用 `#C084FCFF`，充能提灯强调色采用暖金 `#FBBF24FF`，通关横幅采用青翠 `#34D399FF`。
   - **2D 光照 `Unlit` 隔离**：遵循 [lighting-2d.md](lighting-2d.md) §2.1，`HUD_Canvas`（`ScreenSpaceOverlay`）永远不采样 `LightMap2D`；在 `F0`（`GlobalLight2D.intensity = 0.12`）与 `F150`（调至 `0.28`）之间切换时，顶栏与弹窗 UI 像素 RGB **严格保持 `0` 变化**。
3. **五级交互状态乘算色**（对齐 `SelectableVisualState` 单调优先级 `Disabled > Pressed > Focused > Hovered > Normal`）：
   - `Normal`: `[1.00, 1.00, 1.00, 1.00]`
   - `Hovered`: `[0.92, 0.96, 1.00, 1.00]`
   - `Focused`: `[0.82, 0.94, 1.00, 1.00]`（冰青焦点乘算色，手柄／键盘驻留清晰可辨）
   - `Pressed`: `[0.68, 0.78, 0.92, 1.00]`（含鼠标左键按住与 `SubmitLatch` 按住）
   - `Disabled`: `[0.50, 0.52, 0.58, 0.60]`

### 1.2 场景 `HUD_Canvas` 实体层级与组件配置清单

`Main.mscene.ron` 与 `BenchmarkRun.mscene.ron` 共用同一棵 `HUD_Canvas` 层级树：
- **根节点 `HUD_Canvas`**：`UiCanvas { render_mode: ScreenSpaceOverlay, sorting_order: 10, pixel_perfect: true, send_navigation_events: true, first_selected: Unassigned }` + `CanvasScaler { scale_mode: ScaleWithScreenSize, reference_resolution: [1280.0, 720.0], match_width_or_height: 0.5 }` + `ScriptComponents`（挂载 `UiPanels.js`）。
- *首帧空焦点设计*：`first_selected` 显式保持 `Unassigned`，确保进入 `F0` 时 `focused_entity == None`，出生画面顶栏按钮呈纯净 `Normal` 色且 `Space / GamepadSouth` 直接归属角色跳跃。

```text
HUD_Canvas (ScreenSpaceOverlay · Ref 1280×720 · match=0.5 · first_selected=Unassigned)
├── TopBar_Root (Stretch Top, H=56, UiImage Sliced #6, UiLayoutGroup::Horizontal, pad=[16,16,8,8], spacing=12)
│   ├── Status_Group (Horizontal, spacing=14, raycast_target=false)
│   │   ├── Crystal_Chip (Icon #1 + UiText "Crystal_Text": "Crystals: 0/2")
│   │   └── Lantern_Chip (Icon #2 + UiText "Lantern_Text": "Lantern: Dim")
│   ├── Banner_Slot (UiLayoutElement flexible_width=1.0, raycast_target=false)
│   │   └── Banner_Text (Center Middle, "CAVERN LANTERN · COLLECT 2 LUMITE")
│   └── TopActions_Group (Horizontal, spacing=8)
│       ├── Bag_Btn (UiButton -> UiPanels.toggleInventory, child Badge "Bag_ReadyDot" + "Bag_Label")
│       ├── Settings_Btn (UiButton -> UiPanels.openSettings)
│       └── Pause_Btn (UiButton -> UiPanels.togglePause)
├── Modal_Backdrop (Stretch All, UiImage Solid #090C14B8, raycast_target=true, 初态 SceneActive=false)
├── Inventory_Panel (Center 520×360, UiImage Sliced #6, UiLayoutGroup::Vertical, 初态 SceneActive=false)
│   ├── Inv_Header (Horizontal: Title "Miner Satchel" + "Inv_CountText" + UiButton "Inv_Close_Btn")
│   ├── Inv_Scroll (H=184, ScrollRect vertical=true, Clamped, drag_threshold_px=6.0)
│   │   └── Inv_Viewport (Stretch All, RectMask2D padding=[4,4,4,4])
│   │       └── Inv_GridContent (Top Stretch, UiLayoutGroup::Grid cell=[104,84], spacing=[10,10], Flexible)
│   │           ├── Inv_Slot_0 (UiButton + Sliced #7: 萤石槽 "Lumite x0..2" / "Infused")
│   │           ├── Inv_Slot_1 (UiButton + Sliced #7: 提灯槽 "Lantern R:2.5m -> 6.5m")
│   │           ├── Inv_Slot_2 (UiButton + Sliced #7: 矿石预留空槽 "Empty Slot")
│   │           └── Inv_Slot_3 (UiButton + Sliced #7: 符文预留空槽 "Empty Slot")
│   ├── Inv_DetailText (UiText wrap=true, 选中槽位功能说明与充能条件提示)
│   └── Inv_Footer (Horizontal: 主按钮 "Infuse_Btn" [Infuse Lantern] + 次按钮 "Inv_Done_Btn" [Close])
└── Settings_Panel (Center 440×340, UiImage Sliced #6, UiLayoutGroup::Vertical, 初态 SceneActive=false)
    ├── Set_Header (Horizontal: 动态标题 "Set_Title" + UiButton "Set_Close_Btn")
    ├── Toggle_CaveVis_Btn (UiButton: "High Cave Visibility: OFF (0.12)" <-> "ON (0.28)")
    ├── Toggle_Shadows_Btn (UiButton: "Torch Hard Shadows: ON" <-> "OFF", 默认 ON)
    ├── Set_ControlsCard (只读键鼠／手柄键位速查说明, raycast_target=false)
    └── Set_Footer (Horizontal: "Resume_Btn" [Resume] + "Restart_Run_Btn" [Restart Stage])
```

> [!NOTE]
> 所有 `UiButton` 内部的文字与图标子节点（如 `Crystal_Icon`、`Bag_Label`、`Inv_Slot_0_Count`）均须显式设置 **`raycast_target = false`**，确保指针命中与焦点几何裁剪矩形精确落于外层 `UiButton` 底板上。

---

## 2. 跨系统状态联动、背包开合与暂停／设置恢复机制

### 2.1 四态运行控制器（`UiModalState`）与仿真冻结边界

为避免混淆“**游戏内模态暂停**”与“**编辑器顶栏 `Ctrl+Shift+P` 帧冻结暂停**”（后者令 `EditorState.is_paused == true` 并停止 `CanvasRuntime` 交互），样例脚本 `StageManager.js` 与 `UiPanels.js` 在应用运行期内维护以下四态状态机：

```mermaid
stateDiagram-v2
    [*] --> Playing : "进入 Play / Restart Stage (modal = None, gameplay_frozen = false)"
    Playing --> InventoryOpen : "点击 Bag_Btn 或按 I / B / GamepadNorth"
    InventoryOpen --> Playing : "点击 Infuse_Btn(充能成功) / Inv_Close_Btn / Esc / East / I"
    Playing --> SettingsPaused : "点击 Settings_Btn / Pause_Btn 或按 P / GamepadStart (Player 下含 Esc)"
    InventoryOpen --> SettingsPaused : "点击 Settings_Btn / Pause_Btn 或按 P / GamepadStart"
    SettingsPaused --> InventoryOpen : "点击顶栏 Bag_Btn 或按 I / GamepadNorth"
    SettingsPaused --> Playing : "点击 Resume_Btn / Set_Close_Btn 或按 Esc / East / P / Start"
    Playing --> StageCleared : "角色触碰已解锁 Goal_Portal (F210)"
    StageCleared --> SettingsPaused : "点击 Settings_Btn / Pause_Btn"
    SettingsPaused --> Playing : "点击 Restart_Run_Btn (重置本局状态)"
```

1. **模态互斥与仿真冻结（`InventoryOpen` / `SettingsPaused`）**：
   - 任一时刻 `Inventory_Panel` 与 `Settings_Panel` **至多激活一个**（切换打开另一面板时同帧隐藏原面板，`Modal_Backdrop` 随 `modal != None` 同步显隐）。
   - 当 `modal != None` 时，`StageManager.js` 置 **`gameplay_frozen = true`**：
     - **物理与角色冻结**：`PlayerController.js` 在进入冻结帧保存当前 `RigidBody2D` 速度 `(saved_vx, saved_vy)` 并将刚体速度与重力步进锁零（地面停驻时 `vy == 0.0` 恒定不变），暂停 `AnimationPlayer2D` 播放速率，屏蔽一切移动与起跳指令。
     - **UI 与 2D 光照保持实时渲染**：`App` 主循环、`CanvasRuntime`（使用 `unscaled_dt_sec` 驱动手柄／键盘方向连发）与 `SceneRenderer`（含 `LightMap2D`）每帧照常运行。因此在 `InventoryOpen` 点击 `[Infuse Lantern]` 或在 `SettingsPaused` 切换 `[High Cave Visibility]` 时，**遮罩后方的矿洞点光半径与全局环境光亮度在当帧立即刷新可见**！
   - 当关闭模态退回 `Playing` 时：置 `gameplay_frozen = false`，恢复保存的速度分量与动画播放，并将 **`CanvasRuntime` 活动焦点清为 `None`**（详见 3.2 节防误触设计）。
2. **`BenchmarkRun.mscene.ron` 第 `240..360` 帧性能基准兼容**：
   - 在 `auto_replay == true` 的 600 帧 1440p 基准场景中，第 `210` 帧已达成 `StageCleared` 角色停稳，第 `240..360` 帧自动置 `Inventory_Panel` 为 `SceneActive(true)`，真实压测 `Sliced UiImage + ScrollRect + RectMask2D + Grid` 自动布局与裁剪合成吞吐。

### 2.2 HUD、背包与设置全量数据联动矩阵

| 游戏事件或 UI 动作 | 触发条件与脚本入口 | 世界实体／光照／物理状态变更 | Canvas UI 实时视觉反馈 |
| --- | --- | --- | --- |
| **初始出生（`F0`）** | `StageManager.onStart` | `Hero` 位于 `(-7.50, -1.45)` `Idle`；`Crystal_1/2` 激活；`Goal_Portal` 未解锁；`Hero_Lantern.outer_radius = 2.5`；`GlobalLight2D.intensity = 0.12`。 | `Crystal_Text = "Crystals: 0/2"`；`Lantern_Text = "Lantern: Dim"`；`Banner_Text = "CAVERN LANTERN · COLLECT 2 LUMITE"`；两弹窗与 `Modal_Backdrop` 隐藏。 |
| **拾取 `Crystal_1`（`F45`）** | `TriggerEnter2D` 命中 `(-4.5, -1.2)` | `Crystal_1` 置 `SceneActive(false)`；计数 `crystals = 1`。 | `Crystal_Text` 即时更新为 **`"Crystals: 1/2"`**；背包 `Inv_Slot_0` 预备数据更新为 `"Lumite x1"`，`Infuse_Btn` 仍禁用（`"Need 2/2 Lumite"`）。 |
| **拾取 `Crystal_2`（`F115`）** | `TriggerEnter2D` 命中 `(1.5, 0.2)` | `Crystal_2` 置 `SceneActive(false)`；计数 `crystals = 2`。 | `Crystal_Text` 更新为 **`"Crystals: 2/2"`**；`Banner_Text` 提示 `"OPEN BAG TO INFUSE LANTERN"`；`Bag_Btn` 右上角亮起暖金提示点 `Bag_ReadyDot`，`Infuse_Btn.interactable` 置为 **`true`**。 |
| **展开背包并点击 `[Infuse Lantern]`（`F135`）** | 点击 `Bag_Btn` $\to$ 点击／确认 `Infuse_Btn` (`UiPanels.infuseLantern`) | **`Hero_Lantern.outer_radius` 从 `2.5` 扩增至 `6.5`**；激活 `Goal_Portal` 碰撞触发器、`Portal_Spin` 动画与终点青色 `PointLight2D`；角色保持 **`vy == 0.0` 零误跳**。 | 展开时 `Inv_Slot_0` 显示紫晶图标与 `"Lumite x2"`；点击 `Infuse_Btn` 后 `Lantern_Text` 变暖金 **`"Lantern: Charged"`**，`Bag_ReadyDot` 熄灭，`Banner_Text` 更新为 `"REACH THE ALTAR PORTAL"`，自动收起 `Inventory_Panel` 恢复游玩。 |
| **打开设置切换可见度并关闭（`F150`）** | 点击 `Settings_Btn` $\to$ 点击 `Toggle_CaveVis_Btn` $\to$ 点击 `Resume_Btn` | **`GlobalLight2D.intensity` 在 `0.12` 与 `0.28` 间即时切换**（`F150` 切至 `0.28`），背景岩壁亮度上升 `ΔLuma >= +15`。 | 按钮文案由 `"High Cave Visibility: OFF"` 变为 **`"High Cave Visibility: ON"`**（边框亮青）；`HUD_Canvas` 自身像素保持 `Unlit` 零变化；点 `[Resume]` 收起面板。 |
| **触碰终点祭坛（`F210`）** | `Hero` 跃上 `(6.8, 1.2)` 触发已解锁 `Goal_Portal` | 标记 `stage_cleared = true`；`Hero` 水平速度归零切回 `Idle`。 | 顶栏主横幅切换为青翠高亮 **`"STAGE CLEAR · 2/2"`**；`Pause_Btn` 文案可切为 `"Menu"` 供打开设置或点击 `[Restart Stage]` 重玩。 |
| **编辑器点击 `Stop`** | `Ctrl+P` / 顶栏 `Stop` | 销毁运行态 `ScriptHost` VM，从 `edit_snapshot` 完整还原 `Crystal_1/2` 激活、`Hero` 坐标、`GlobalLight2D = 0.12`、`Hero_Lantern = 2.5`。 | 弹窗隐藏、文本全部恢复 `F0` 初值、`focused_entity = None`、**`scene_dirty == false`** 且撤销栈零污染。 |

---

## 3. 输入归属矩阵、防穿透掩码与键鼠／手柄焦点流转

### 3.1 六层输入消费与防误触契约

在平台跳跃游戏中，`Space` 与手柄 `GamepadButton::South` 同时承担**“UI 按钮确认”**与**“角色起跳”**双重职责。必须严格按 [canvas-focus-navigation.md](canvas-focus-navigation.md) §1.3.3 的 L1–L6 掩码裁剪与焦点清退规则隔离输入归属：

| 运行上下文 | `Move`（`A/D`, `Arrow*`, `DPad*`, 左摇杆） | `Space` / `GamepadSouth` / `Enter` | `I` / `B` / `GamepadNorth` | `P` / `GamepadStart` | `Escape` / `GamepadEast` |
| --- | --- | --- | --- | --- | --- |
| **1. 常态游玩且无 UI 焦点**<br/>（`modal == None && focused_entity == None`） | **L6 归属 `PlayerController`**：驱动水平助跑（`Arrow* / DPad* / 摇杆` 在无焦点时不自动唤醒顶栏 HUD，防止按方向键跑图误抢顶栏焦点！）*（按 `Tab` 可显式唤醒顶栏 `Bag_Btn` 焦点）* | **L6 归属 `PlayerController`**：`Space / South`（及 `W`）执行地面射线检测起跳 | **归属 `UiPanels`**：打开 `Inventory_Panel` 并自动落焦 | **归属 `UiPanels`**：打开 `Settings_Panel (Paused)` 并自动落焦 | • **独立 `me-player`**：打开 `Settings_Panel (Paused)`<br/>• **Editor `Play`**：手柄 `East` 无动作；键盘 `Escape` 释放 `game_view` 捕获 |
| **2. 常态游玩但顶栏持有键盘焦点**<br/>（用户按 `Tab` 唤醒了 `Bag_Btn / Settings_Btn / Pause_Btn`） | `ArrowLeft/Right`、`DPadLeft/Right` 在顶栏三枚按钮间横向移焦（L5 消费）；`A/D` 仍可移动角色 | **L5 独占消费（单次确认锁存）**：触发当前聚焦顶栏按钮并**从 `GameInputState` 掩码剔除**，角色绝不同帧起跳 | 打开 `Inventory_Panel` | 打开 `Settings_Panel` | 清空顶栏 `focused_entity = None`，恢复纯跑图态（Editor 保捕获） |
| **3. 背包或设置弹窗打开态**<br/>（`modal != None && gameplay_frozen == true`） | **L5 独占消费**：在当前活动模态面板内部执行四向几何／显式邻接导航与 `ScrollRect` 自动露出；L6 角色完全冻结 | **L5 独占消费**：按下锁存呈现 `pressed_color`，松开触发 `Infuse / Toggle / Close / Restart`，掩码剔除防穿透 | 若在背包态则关闭背包回游玩；若在设置态则切换至背包 | 若在设置态则恢复游玩；若在背包态则切换至设置 | **第 3 级画布取消消费（`cancel_consumed = true`）**：关闭当前弹窗恢复游玩，**Editor `game_input.captured` 保持 `true`（品红框不灭）** |
| **4. 鼠标指针在任意态点击 UI 按钮或遮罩** | — | 左键命中 `TopBar_Root`、`Modal_Backdrop` 或弹窗按钮时由 **L5 消费左键边沿**，不穿透至世界层 | — | — | — |

### 3.2 弹窗开合焦点交接与“关窗即归零焦点”铁律

1. **打开弹窗时的智能默认落焦**：
   - 打开 `Inventory_Panel`：若 `crystals >= 2 && !lantern_charged`（`Infuse_Btn` 可交互），直接调用聚焦接口将 `focused_entity` 置为 **`Infuse_Btn`**（手柄玩家按 `North` 开包后仅需按一次 `South` 即可瞬间完成充能并自动关包，实现零多余步数的丝滑连招！）；否则默认落焦 **`Inv_Slot_0`**。
   - 打开 `Settings_Panel`：默认落焦首项 **`Toggle_CaveVis_Btn`**；面板内 4 枚可交互按钮（`Set_Close_Btn`、`Toggle_CaveVis_Btn`、`Toggle_Shadows_Btn`、`Resume_Btn` / `Restart_Run_Btn`）配置清晰上下邻接，开启 `Vertical wrap_around` 支持首尾循环。
2. **关闭弹窗返回 `Playing` 时的焦点归零保护**：
   - 无论通过鼠标点击 `[Close]` / `[Infuse Lantern]` / `[Resume]`，还是按 `Escape / East / I / Start` 关闭模态面板返回 `Playing` 态，`UiPanels.js` 必须同步将 **`focused_entity` 置为 `None`**（而非留驻在顶栏 `Bag_Btn` 或 `Settings_Btn` 上）！
   - **设计原因**：确保玩家关掉背包或设置后的下一帧按 `Space` 或手柄 `South (A)` 起跳跨越右侧断崖（阶段 5）时，按键 `100%` 进入 `PlayerController` 触发跳跃，绝不发生“想跳却把刚才点过的顶栏菜单重新弹开”的致命误触。

---

## 4. 多分辨率、窄画幅与 `PixelPerfect` 黑边响应式规范

### 4.1 四档标准与窄画幅视口适配矩阵

相机启用 `PixelPerfectCamera2D`（参考分辨率 `320 × 180`），而 `HUD_Canvas` 采用 `ScreenSpaceOverlay` + `ScaleWithScreenSize(1280 × 720, match = 0.5)`：

| 窗口／视口尺寸 | 世界 `PixelPerfect` 视口与缩放 | `HUD_Canvas` 逻辑尺寸与缩放因子 | 顶栏、背包 `Grid` 与设置弹窗响应式行为 |
| --- | --- | --- | --- |
| **`2560 × 1440`**<br/>（1440p 性能基准档 `16:9`） | **`8×`** 满屏无黑边 `(0, 0, 2560, 1440)` | 逻辑 `1280 × 720`，`scale = 2.00×` | 顶栏单行完整展示图标、完整状态文案与快捷键提示（`"Bag [I]"`、`"Settings"`、`"Pause"`）；`Inventory_Panel` 居中 `520 × 360`，`Inv_GridContent` 排为 **`1 行 × 4 列`**（无纵向溢出）。 |
| **`1280 × 720`**<br/>（720p 双端对账档 `16:9`） | **`4×`** 满屏无黑边 `(0, 0, 1280, 720)` | 逻辑 `1280 × 720`，`scale = 1.00×` | 与 1440p 逻辑布局 `100%` 同构，全部九宫格边角与文字落在整数像素网格上。 |
| **`1024 × 768`**<br/>（`4:3` 上下黑边档） | **`3×`** 居中视口 `(32, 114, 960, 540)`，上下左右留纯黑边 | 逻辑约 `1092 × 819`，`scale ≈ 0.938×` | `ScreenSpaceOverlay` 顶栏自然贴合整个 `game_view` 顶缘（点击黑边区内的顶栏按钮 `100%` 正常命中）；弹窗居中于视口正中，不裁切。 |
| **`880 × 640` 窗口内嵌窄 `Game` 槽**<br/>（如分屏 `Game` 宽 `420..540 px`） | 按槽实际物理尺寸取最大整数倍（`1×` 或 `2×`）居中留黑边 | 当逻辑宽度 `< 960`（或紧凑阈值触发）时进入**窄画幅自适应态** | 1. **顶栏防挤压**：按钮文案自动收短为 `"Bag"` / `"Set"` / `"Pause"`（最小热区 `>= 64 × 36`），`Banner_Text` 自动缩略次级副标保留核心状态（如 `"STAGE CLEAR · 2/2"`），零叠字越界。<br/>2. **背包网格自动折行与滚动**：`Inventory_Panel` 宽度自适应收敛至 `canvas_w - 32`（当内容宽 `< 446` 时），`Inv_GridContent`（`Flexible`）自动从 `1 × 4` **折行为 `2 行 × 2 列`**（包络高 `178..196`），配合 `Inv_Scroll (ScrollRect)` 与 `Inv_Viewport (RectMask2D)` 平滑滚动裁剪，手柄上下导航落焦第 2 行槽位时自动触发 `ScrollRect` 最小平移露出！<br/>3. **设置面板自适应**：宽度收敛至 `min(440, canvas_w - 32)`，开关按钮整宽排布，底部 `[Resume]` 与 `[Restart]` 双列等宽不溢出。 |

---

## 5. 可执行后台与交互走查规程（`PS-01 ~ PS-12`）及证据边界

### 5.1 双通道确定性走查步骤

> [!IMPORTANT]
> 临时日志、帧截图与 1440p 基准报告统一写入 `tmp/docs-artifacts/testing-batches/canvas-platformer-sample/`，严禁向 `docs/` 提交截图或 JSON。使用 `view_image` 抽检截图前须先确认文件 `<= 250 KB` 且长边 `<= 1024 px`（对 `1280×720` 与 `2560×1440` 原图必须先降采样至长边 `<= 1024 px` 再查看，单轮最多抽检 `2` 张对比图）。

除 [canvas-platformer-sample.md §4.4](canvas-platformer-sample.md#44-双端后台功能与-1440p-基准一键复现脚本) 定义的 `BenchmarkRun` 固定步对账（`F0 / F75 / F115 / F210`）与 `1440p 600` 帧性能基准外，`--verify-platformer-sample` 在 `Main.mscene.ron`（`auto_replay = false`）上按以下顺序执行完整 UI 交互与手柄／键鼠走查：

1. **Step 1（初态与 `Unlit` 核验，`F0`）**：启动 Play，断言 `Crystal_Text == "Crystals: 0/2"`、`Lantern_Text == "Lantern: Dim"`、`focused_entity == None`、两弹窗隐藏；采样顶栏按钮像素 `Luma > 160`、右侧祭坛 `(7.0, 1.0)` `Luma < 35`、石柱本影满足 `L_lit > 2.5 * L_shadow`。
2. **Step 2（跑跳拾取与 HUD 实时同步，`F0 -> F115`）**：注入向右移动拾取 `Crystal_1`（断言 `"Crystals: 1/2"`），在左台边缘注入 `Space` 起跳越渊（断言腾空 `Jump` 切片 `6`），落上中台拾取 `Crystal_2`（断言 `"Crystals: 2/2"` 且 `Bag_ReadyDot` 激活）。
3. **Step 3（背包开合、窄窗网格滚动、充能与防误跳，`F115 -> F135`）**：
   - 点击 `Bag_Btn`（或注入手柄 `North`）：断言 `Inventory_Panel` 激活、`gameplay_frozen == true`、`Inv_Slot_0` 显示 `"Lumite x2"`，且默认焦点自动落在可交互的 **`Infuse_Btn`** 上；
   - 在窄视口尺寸下校验 `Inv_GridContent` 折行且 `Inv_Viewport` `RectMask2D` 有效裁剪，手柄／键盘方向键切换 `Inv_Slot_0..3` 与底部按钮顺畅；
   - 触发 `Infuse_Btn`（注入 `KeyDown(Space) -> KeyUp(Space)` 或鼠标点击）：断言 **`Hero_Lantern.outer_radius == 6.5`**、`Goal_Portal` 解锁、`Lantern_Text == "Lantern: Charged"`、`Inventory_Panel` 自动收起、`focused_entity == None`，且**当帧及下一物理步角色 `vy == 0.0`（零穿透误跳！）**。
4. **Step 4（暂停设置调光、`Unlit` 零漂移与三级 `Esc` 保捕获，`F135 -> F150`）**：
   - 点击 `Settings_Btn`（或注入手柄 `Start`）：断言 `Settings_Panel` 激活、`gameplay_frozen == true`、默认落焦 `Toggle_CaveVis_Btn`；
   - 确认切换 `Toggle_CaveVis_Btn`：断言 `GlobalLight2D.intensity == 0.28`，背景暗部岩壁采样点 `ΔLuma >= +15`，而顶栏 `HUD_Canvas` 采样点 RGB **前后差值 `== 0`**；
   - 注入 `Key(Escape)`（或手柄 `East`）：断言 `Settings_Panel` 关闭、恢复 `gameplay_frozen == false`、`focused_entity == None`，且在 Editor 下 **`game_input.captured == true` 保持不丢**！
5. **Step 5（二段起跳通关、`Restart Stage` 与 Editor `Stop` 零污染，`F150 -> F210`）**：
   - 注入 `Space` + 向右移动跃上右侧祭坛 `(6.8, 1.2)`（验证关窗后首次按 `Space` 直接起跳而不误开顶栏菜单！），断言 `Banner_Text == "STAGE CLEAR · 2/2"`；
   - 打开设置测试 `[Restart Stage]` 验证局内重置回 `0/2`；随后恢复通关态并执行 Editor `Stop`，断言 `Crystal_1/2` 重现、`Hero` 回到 `(-7.50, -1.45)`、`GlobalLight2D == 0.12`、`Hero_Lantern == 2.5`、`scene_dirty == false` 且撤销栈长度不变。

### 5.2 实现后界面与交互验收检查表（`PS-01 ~ PS-12`）

| 编号 | 走查模块 | 通过判据 |
| --- | --- | --- |
| `PS-01` | 原创资产、侧车与单页图集 | `npm run check:asset-meta` 零错误；`me-cli cook` 将世界精灵、瓦片与 `PropsAndUi.png` 九宫格切片打包进单张 `0` 号图集页；世界 2D Pass DrawCall `<= 8`，稳态瓦片块重上传 `== 0`。 |
| `PS-02` | 顶栏 HUD 状态实时联动 | 出生、拾取第 1/2 枚萤石、提灯充能与抵达终点 5 个节点下，`Crystal_Text`、`Lantern_Text`、`Bag_ReadyDot` 与 `Banner_Text` 文案和配色与真值表 `100%` 一致。 |
| `PS-03` | 背包面板布局与裁剪滚动 | `Inventory_Panel` 正确组合 `Sliced UiImage + ScrollRect + RectMask2D + Grid`；窄画幅下网格自动折行且滚轮／拖拽／焦点导航自动露出无裁切错位。 |
| `PS-04` | 提灯充能与 L5 防误跳隔离 | 未满 `2/2` 时 `Infuse_Btn` 禁用置灰；满 `2/2` 时自动获焦可点；点击或按 `Space / South` 确认充能后 `Hero_Lantern.outer_radius` 扩至 `6.5`、解锁终点门，且角色 `vy == 0.0` 绝不误跳。 |
| `PS-05` | 模态互斥与仿真冻结恢复 | 打开背包或设置时 `Modal_Backdrop` 激活、`gameplay_frozen == true`（角色与动画冻结，但 UI 连发与 2D 光照实时刷新）；两弹窗严格互斥；关闭后无速度脉冲残留。 |
| `PS-06` | 设置调光与 `Canvas Unlit` 恒定 | 切换 `[High Cave Visibility]` 使 `GlobalLight2D.intensity` 在 `0.12 <-> 0.28` 即时切换，背景岩壁明显提亮（`ΔLuma >= +15`），而 `HUD_Canvas` 像素 RGB 保持 `0` 变化。 |
| `PS-07` | 手柄与键盘全路径无死角通关 | 仅用键盘或仅用手柄（左摇杆／`DPad` + `South` 跳／确认 + `North` 开包 + `Start` 设置 + `East` 返回）即可走完拾取、充能、调光与过关全流程；常态方向键跑图不误抢顶栏焦点。 |
| `PS-08` | 关窗归零焦点与三级 `Esc` 保捕获 | 关闭背包或设置返回游玩时 `focused_entity` 立即归为 `None`，随后按 `Space / South` 直接起跳；弹窗打开时按 `Escape` 仅关弹窗并保持 Editor `game_input.captured == true`。 |
| `PS-09` | 多分辨率、`PixelPerfect` 黑边与窄窗 | `2560×1440 (8×)`、`1280×720 (4×)`、`1024×768 (3× 留黑边)` 及 `880×640` 窄分屏下，Overlay 顶栏与弹窗零文字重叠或越界，点击黑边区内的顶栏按钮正常响应。 |
| `PS-10` | 双端关键帧对账与 `Play -> Stop` 还原 | `F0 / F75 / F115 / F210` 四帧 Editor 与 `me-player` 实体坐标差 `<= 1e-5`、UI 文本一致、非边缘像素差 `<= ±1`；`Stop` 后水晶、光源、坐标、`scene_dirty == false` 与撤销栈 `100%` 还原。 |
| `PS-11` | `1440p ≥ 240 FPS` 硬件与软件分列记账 | `BenchmarkRun`（含第 `240..360` 帧展开背包）预热 `120` 帧 + 采样 `600` 帧：真实硬件 GPU（`is_software == false`）下双端 `avg_fps >= 240.0`、`p50_ms <= 4.167 ms`；纯软件 WARP 会话如实分列记账，不冒充硬件性能过关。 |
| `PS-12` | 原生桌面外设与窗口化待测边界 | 真实 Xbox / DualSense 手柄操控通关、窗口化 `PresentMode::Immediate` 无撕裂／帧率核验、`Alt+Tab` 切窗自动暂停或释放捕获及跨屏混合 DPI 缩放单独记入 `docs/testing-batches.md` 桌面队列跟踪。 |
