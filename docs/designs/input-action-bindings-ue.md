# 项目输入动作编辑、本地覆盖对比与运行态重绑反馈 UE 规格书

- **文档路径**：`docs/designs/input-action-bindings-ue.md`
- **关联任务**：`task_01e68c2a`
- **上游权威规格**：[input-action-bindings.md](input-action-bindings.md)（`task_923c2eca`，提交 `661107f`）
- **关联视觉基线**：[canvas-focus-navigation-ue.md](canvas-focus-navigation-ue.md) · [canvas-standard-controls-ue.md](canvas-standard-controls-ue.md) · [project-scene-list-ue.md](project-scene-list-ue.md)
- **写作准则**：ASD-STE100（主动语态、单一职责短句、术语一致、零歧义）

---

## 1. 入口复用、模块拆分与自绘渲染红线

### 1.1 同源三入口复用与 `600` 行架构预算

本设计复用编辑器既有 `Project Settings` 模态窗、可停靠面板／资产 `Inspector` 与运行态 Canvas 设置组件，**零新增顶层菜单栏条目**。鉴于 `crates/me-editor/src/{controls.rs, scene_ops.rs, asset_db.rs, state.rs, control_actions.rs}` 均已超过 `600` 行软上限，严格按以下子模块边界拆分（同时遵守 [check-arch.py](../../scripts/check-arch.py) 对 `me-platform` 零 ECS／零 `serde_json` 与 `me-script` 零 `serde_json` 的门禁）：

| 模块路径 | 行数预算 | 核心界面与状态职责 |
| :--- | :---: | :--- |
| `crates/me-editor/src/input_actions_panel.rs`（新增） | `<= 440` 行 | 承载共享 `Input Actions` 编辑器视图（同时适配 `720×470` `Project Settings` 宽窗与 `w >= 200 px` 侧栏／Inspector 窄栏），渲染动作组栏、动作与主副双槽列表、键鼠下拉选择器、内联冲突卡及 Play 运行期覆盖监控状态。 |
| `crates/me-editor/src/input_actions_ops.rs`（新增） | `<= 360` 行 | 封装旧项目只读内存默认预览、`+ Create InputActions.ron` 原子建档、标识符校验、同组冲突仲裁（`Reject / Swap / UnbindExisting`）、独立 `InputActionsHistory` 撤销重做栈及原子落盘。 |
| `crates/me-editor/src/headless_input_actions.rs`（新增） | `<= 420` 行 | 实现 `me-editor --nographics --verify-input-actions <dir>`，自动执行面板创建／双槽编辑／`200 px` 窄栏几何命中检查、`F01–F18` 逐步真值回放与 `Play/Stop` 沙箱隔离断言。 |
| `crates/me-editor/src/{modal_windows.rs, menus.rs, inspector_panel.rs, game_nav_bridge.rs}`（薄接入） | 各增量 `<= 20` 行 | 在 `Project Settings` 左栏新增 `SettingsCat_Input ("Input Actions")`，在 `Window > General` 注册可停靠面板 `Win_InputActions`，在选中 `ProjectSettings/InputActions.ron` 时直连同源视图，并在 L1 监听期豁免 `Shift+Space`。 |
| `assets/input-action-bindings/Scripts/ActionArenaController.js`（夹具脚本） | `<= 280` 行 | 驱动双端验收场景 `ActionArena.mscene.ron` 的运行态重绑卡片、监听倒计时、冲突选择、三级恢复与 `saveInputOverrides()` 持久化反馈。 |

### 1.2 语义色板与三条渲染硬约束

1. **视觉色板（统一复用 `crates/me-editor/src/theme_ext.rs::pk`）**：
   - 层 1 工程默认绑定槽：常态底色 `pk::INPUT` (`#2A2A2A`)、描边 `pk::INPUT_BORDER` (`#3A3A3A`)、文字 `pk::TEXT` (`#CCCCCC`)；空槽 `"Unbound"` 使用静音灰 `pk::DIM` (`#5E5E5E`)。
   - 层 2 用户本地覆盖标记：左侧 `3.0 px` 青蓝竖条与 `● Custom` 微章使用 `pk::INFO` (`#5AA9FF`)，覆盖键值提亮为半粗体 `pk::HI` (`#E7E7E7`)。
   - 运行态监听与结果反馈：正在监听（`Listening`）使用 `pk::PINK` (`#F0507A`) 脉冲描边与 `pk::SEL` 底色；重绑成功（`Completed`）闪烁 `pk::OK` (`#2FBF71`)；同组冲突、监听超时、Editor 保留键与旧项目内存默认横幅使用 `pk::WARN` (`#F5A524`)；非法标识符与损坏配置文件警示使用 `pk::ERR` (`#F04D58`)。
2. **装饰子节点 `"::"` 命中穿透铁律**：所有槽位胶囊、动作行、下拉项与冲突按钮内部的纯展示文本、修饰键前缀、图标与进度条子节点名称**必须包含 `"::"`**（如 `"Btn_BindSlot_0_1_0::lbl"`、`"Btn_BindSlot_0_1_0::ovr_bar"`），保证点击命中统一路由至父按钮。
3. **`<= 4.0 px` 细几何体零圆角铁律**：所有厚度或宽度 `<= 4.0 px` 的元素——包含本地覆盖 `3.0 px` 竖条、监听 `2.0 px` 倒计时进度条、`1.0 px` 分割线与 `3.0 px` 滚动条——**必须显式设置 `corner_radius: 0.0`**。
4. **旧项目零配置只读铁律**：打开缺失 `ProjectSettings/InputActions.ron` 的历史工程、弹出 `Input Actions` 检视或执行 `Play -> Stop`，**严禁自动在磁盘创建 `ProjectSettings/` 目录或将 `EditorState.scene_dirty` 置为 `true`**；仅在用户显式点击 `+ Create InputActions.ron` 或 `Save Asset` 时才原子写盘。

---

## 2. 创建入口、旧项目基线预览与双槽动作表编辑

### 2.1 三处同源打开入口与旧项目一键建档流程

1. **三处编辑器打开入口**：
   - **主配置入口**：点击顶部菜单 `Edit > Project Settings...`（`OpenProjectSettingsBtn`），在左侧 `SettingsNav` 选择新增分类 **`SettingsCat_Input ("Input Actions", ic::GAMEPAD_2)`**。
   - **可停靠面板入口**：点击 `Window > General > Input Actions`（`Win_InputActions`），支持停靠在右侧 `Inspector` 同组或 `200 px` 侧栏，方便边看 `Game` 视口边观察动作实时激活态。
   - **文件直选入口**：在 `Project` 面板点击 `<project_root>/ProjectSettings/InputActions.ron`（注：工程级配置文件，不生成 `.meta` 侧车）时，`Inspector` 直接嵌入同一编辑器视图。
2. **旧项目只读内存默认态与创建入口**：
   - 当磁盘不存在 `ProjectSettings/InputActions.ron` 时，面板顶部渲染琥珀色横幅 `InputLegacyBanner`：
     - 标题：`"Using Built-in Default Actions (Read-Only in Memory · 0 Disk Files)"`；
     - 说明：`"12 built-in actions (Gameplay & UI) are active automatically. Create an asset to customize project bindings."`；
     - 右侧主按钮：**`Btn_CreateInputActions ("+ Create InputActions.ron", pk::PINK)`**。
   - 下方列表以只读预览态完整展示上游规格 §2.4 的 2 个动作组（`"Gameplay"` 10 项 + `"UI"` 2 项）及主副双槽默认键。点击 `+ Create InputActions.ron` 后，立即以内置默认表为初始内容在 `<project_root>/ProjectSettings/InputActions.ron` 原子落盘 `schema_version: 1` UTF-8 RON 文件，并解锁全部增删改控件。

### 2.2 `Input Actions` 标准宽窗布局与双槽（`Primary / Secondary`）编辑

```text
+------------------------------------------------------------------------------------+
| [⚙] Project Settings · Input Actions [InputActions.ron *]          [↶][↷] [💾 Save]|
+---------------------+--------------------------------------------------------------+
| ACTION MAPS  [+Map] | Map: [Gameplay        ]  [✓] Default Enabled    [🗑 Delete]  |
| +-----------------+ | ------------------------------------------------------------ |
| |▍Gameplay   (10) | | ACTION (ID)          PRIMARY (SLOT 0)    SECONDARY (SLOT 1)  |
| | UI          (2) | | +----------------------------------------------------------+ |
| +-----------------+ | | MoveRight [⧉]      [ D          |▾]    [ Right Arrow |▾]🗑| |
|                     | | Jump      [⧉]      [ Space      |▾]    [ — Unbound   |▾]🗑| |
|                     | | SpecialInteract[⧉] [ Shift + E  |▾]    [ — Unbound   |▾]🗑| |
|                     | | PrimaryFire [⧉]    [ Mouse Left |▾]    [ J           |▾]🗑| |
| [Reset All Maps…]   | +----------------------------------------------------------+ |
|                     | [+ Add Action]                        [Revert Unsaved Edits] |
+---------------------+--------------------------------------------------------------+
```

1. **动作组（`ActionMapDef`）与动作（`ActionDef`）管理**：
   - **新增／删除／默认启用**：左栏 `Btn_InputAddMap ("+ Map")` 新建唯一组名（如 `"Vehicle"`）；右栏顶部复选框 `Chk_MapDefaultEnabled_<m>` 控制 `default_enabled`；底部 `Btn_InputAddAction_<m> ("+ Add Action")` 追加新动作（初始两槽均为 `Unbound`）；行内 `[⧉]`（`Btn_CopyActionId_<m>_<a>`）一键将全限定字符串 `"Gameplay/Jump"` 复制到剪贴板并提示 `"Copied 'Gameplay/Jump'"`。
   - **标识符实时校验**：编辑 `Inp_MapName_<m>` 或 `Inp_ActionName_<m>_<a>` 时实时校验规则 `^[A-Za-z0-9_-]{1,64}$`（区分大小写、禁 `/` 与空格）及同级唯一性；违例时输入框描红 `pk::ERR`，下方展开单行红字原因（如 `"Action name cannot contain '/' or spaces"` 或 `"Duplicate action 'Jump' in map 'Gameplay'"`），禁止写入草稿并置灰 `Save`。
2. **双槽（`Slot 0` / `Slot 1`）双通道编辑机制**：
   每个动作行固定提供主绑定 `Slot 0` 与副绑定 `Slot 1` 两组分段胶囊（主捕键钮 `Btn_BindSlot_<m>_<a>_<s>` + 右侧 `20 px` 下拉钮 `Btn_SlotDropdown_<m>_<a>_<s> ("▾")`）：
   - **通道 A · 单击主钮直接物理捕键（Listen Mode）**：点击左主钮立即进入交互监听态，支持单键、修饰组合键（`Ctrl / Shift / Alt + 主键`）、鼠标五键（`Left / Right / Middle / Back / Forward`）及纯修饰键单绑（按下 `ShiftLeft` 不按他键直接松开 -> 录入 `"Left Shift"`，自修饰位自动归一化清零）。
   - **通道 B · 点击 `"▾"` 下拉选择器精确指定（Picker Mode）**：弹出 `InputTriggerPickerPopup`，顶部提供修饰键开关行 `[Ctrl] [Shift] [Alt]`（当下方选定触发器自身为 `ShiftLeft/Right` 等修饰键时自动置灰取消对应修饰位）+ 即时过滤搜索框 `Inp_TriggerSearch` + 分类列表（`Unbound (Clear)`、`Mouse (5 Buttons)`、`Letters A–Z`、`Digits 0–9`、`Navigation & Editing (含 Escape / Space / Enter / Tab)`、`Function Keys F1–F12`、`Modifiers`）。**该通道允许开发者在无需触发物理快捷键的前提下，直接为 `"UI/Pause"` 绑定 `Key(Escape)` 或配置 `Shift+Space` 等组合键**。
3. **独立撤销栈与未保存草稿保护**：
   - 编辑态维护独立于场景 ECS `TransactionLog` 的 `InputActionsHistory`；焦点位于本面板时按 `Ctrl+Z` / `Ctrl+Y`（或点 `Btn_InputUndo` / `Btn_InputRedo`）仅撤销／重做动作表编辑，绝不误改底层 2D/3D 场景实体。
   - 存在未保存草稿时标题显示 `InputActions.ron *`；关闭模态窗或按 `Escape` 退出前展开底部确认条 `[Save & Close]` · `[Discard]` · `[Cancel]`。

---

## 3. 工程默认绑定与用户本地覆盖双层显示及三级恢复入口

运行期（含独立 `me-player` 游戏内按键设置页与 `me-editor` Play 模式下的 `Input Actions` 实时监控页）严格区分 **层 1 工程只读基线（`InputActions.ron`）** 与 **层 2 用户本地稀疏覆盖（`UserInputOverrides` / `input_overrides.ron`）**：

```text
运行态重绑面板 (含本地覆盖对比、显式解绑区分与三级恢复入口):
+------------------------------------------------------------------------------+
| CONTROLS · Gameplay                                  [Reset Gameplay Map]    |
| ---------------------------------------------------------------------------- |
| Jump             ▍[ K          ● ] [↺]    [ — Unbound      ]        [Reset]  |
|   ↳ Custom primary · Project default: Space                                  |
| Primary Fire      [ Mouse Left   ]       ▍[ Unbound (J)  ● ] [↺]    [Reset]  |
|   ↳ Secondary cleared locally · Project default: J                           |
| Move Right        [ D            ]        [ Right Arrow    ]                 |
| ---------------------------------------------------------------------------- |
| [Reset All to Defaults]                             [💾 Save Keybinds]       |
+------------------------------------------------------------------------------+
```

### 3.1 默认态 vs 本地覆盖态（含显式解绑）视觉对比表

| 槽位数据状态 | 槽位胶囊视觉表现 | 副文本／悬停对比提示 | 单槽还原钮 `[↺]` |
| :--- | :--- | :--- | :---: |
| **层 1 默认非空**<br/>（未覆盖，如 `MoveRight = D`） | 常态暗底 `pk::INPUT`，描边 `pk::INPUT_BORDER`，常规白字 `"D"` | `"Project default: D"` | **隐藏**（零冗余控件） |
| **层 1 默认空槽**<br/>（未覆盖，如 `Jump Slot 1`） | 常态暗底，静音灰字 `pk::DIM` `"— Unbound"` | `"Project default: Unbound"` | **隐藏** |
| **层 2 覆盖为新键**<br/>（如 `Jump Slot 0` 改为 `K`） | 左内沿 **`3.0 px` `pk::INFO` (`#5AA9FF`) 直角竖条**（`corner_radius: 0.0`）+ 半粗体亮白 `"K"` + 右端青点 `●` | 常驻／悬停回显基线默认值：**`"Custom · Project default: Space"`** | **显示启用** (`Btn_ResetSlot_*`) |
| **层 2 显式覆盖为空**<br/>（将原默认 `J` 显式解绑为 `Unbound`） | 左内沿 **`3.0 px` `pk::INFO` 直角竖条** + 斜体／亮灰 `"Unbound (was J)"` + 青点 `●`（明确区别于天生空槽！） | **`"Cleared locally · Project default: J"`** | **显示启用**（一键恢复 `J`） |

- **Editor `Play` 沙箱只读保护横幅**：在 `me-editor` 点击 `Play` 期间打开 `Input Actions` 面板时，顶部固定显示青色横幅 `InputPlaySandboxBanner`：`"▶ Play Mode Sandbox — Runtime rebinds stay in memory & reset on Stop (ProjectSettings/InputActions.ron untouched)"`，同时在每个动作名左侧显示实时四态指示灯（空闲灰、按住 `Pressed` 亮绿 `pk::OK`、当帧 `Canceled` 闪黄 `pk::WARN`），禁止在 Play 期间直接改写层 1 工程资产文件。

### 3.2 三级默认恢复入口与无冲突回退闭环

1. **第 1 级 · 单槽恢复**（`Btn_ResetSlot_<map>_<action>_<slot>` -> 调用 `resetActionBindings(actionId, slot)`）：
   - 仅当该槽存在本地覆盖时渲染于槽位紧右侧（`18×20 px`，图标 `ic::ROTATE_CCW`）；点击后当帧移除该槽覆盖项、熄灭 `3 px` 青蓝竖条并恢复工程基线键名。
2. **第 2 级 · 单动作双槽恢复**（`Btn_ResetAction_<map>_<action>` -> 调用 `resetActionBindings(actionId)`）：
   - 当某动作的 `Slot 0` 或 `Slot 1` 任一存在覆盖时在动作行尾启用 `"Reset"` 按钮，一键同时还原该动作主副两槽。
3. **第 3 级 · 动作组／全工程恢复**（`Btn_ResetMap_<map>` / 底部 `Btn_ResetAllDefaults ("Reset All to Defaults")` -> 调用 `resetActionBindings()` + `saveInputOverrides()`）：
   - 点击 `"Reset All to Defaults"` 展开行内确认 `"Restore all controls to project defaults?"` -> `[Confirm Reset]` / `[Cancel]`（自动化测试与快速 HUD 按钮如 `ActionArena` 的 `Btn_ResetDefaults` 支持直接单次调用完成重置与覆盖清空，映射 `F18`）。
4. **恢复默认时的同组键位冲突自动联动**：
   - 若单槽恢复 `"Gameplay/Interact"` 的基线默认键 `"E"` 时，发现同组 `"Gameplay/Jump"` 当前已被用户自定义覆盖占用了 `"E"`，底层按规格 §4.2 自动将冲突槽 `"Gameplay/Jump"` 同步还原回其基线默认 `"Space"`，并在面板状态栏弹出 `2.5 s` 说明条 `"Restored 'Interact' to E (also reset conflicting 'Jump' back to Space)"`，确保恢复操作永远一次成功且零同组重复绑定。
5. **本地覆盖文件损坏自愈提示（映射 `RB-CORRUPT`）**：
   - 启动加载 `input_overrides.ron` 遇到语法损坏或未知 `schema_version` 时，内存自动回退工程基线（全部槽位恢复无覆盖默认态），原损坏文件保留在磁盘不被静默抹除，直至用户在设置页主动执行下一次保存覆盖；面板顶部显示琥珀色提示条 `"⚠ Ignored unreadable local keybinds — Using project defaults"`。

---

## 4. 运行态监听重绑状态机与冲突处理可见反馈

点击任一绑定槽启动 `startInteractiveRebind(actionId, slot, policy)` 后，界面围绕 `ME.input.getRebindState()` 呈现完整的五态视觉闭环：

```text
1) 监听蓄积态 (Listening, 含 10s 0圆角倒计时条):
   Jump   [ ● Shift + … (Press key/mouse · Esc cancels)  [✕] ]
          [████████████████████████████░░░░░░░░░░░░░░░░░░░░░░] <- 2.0px 直角进度条 (corner_radius: 0.0)

2) 同组精确冲突拦截卡 (Conflict / SameMapExactConflict, 映射 F15 & RB-SWAP):
   Jump   [ Space ]  <-- 原绑定暂保持不变
   +------------------------------------------------------------------------+
   | ⚠ 'E' is already bound to Gameplay/Interact (Primary).                 |
   | [Swap Keys (Jump ↔ Interact)]   [Unbind Interact & Bind]   [Cancel]    |
   +------------------------------------------------------------------------+
```

| 重绑阶段与 `getRebindState().status` | 触发条件 | 槽位与面板可见反馈 | 游戏动作与焦点保护保证 |
| :--- | :--- | :--- | :--- |
| **1. 监听开始与修饰蓄积**<br/>`Listening` | 点击槽位启动 L1 监听 | • 目标槽切换为 `1.5 px pk::PINK` 边框与 `pk::SEL` 底色，初始显示 `"Press key/mouse…"`；<br/>• 玩家按住修饰键未松时实时拼接预览 **`"Ctrl + Shift + …"`**；<br/>• 底部 `2.0 px` 直角倒计时条从 `100%` 匀速缩减（默认 `10.0 s`），右侧提供 `[✕]` (`Btn_CancelRebind`)；其余槽位按钮临时置灰禁用。 | 进入同帧将所有在途按住的游戏动作结算为 **`Canceled`**；L1 独占吃掉后续全部物理键鼠输入，**0 事件漏入 Canvas 按钮或 L4 游戏动作**。 |
| **2. 主动取消或切窗中断**<br/>`Canceled` (`Escape` / `UserCanceled` / `FocusLost`) | 按无修饰 `Escape`（`F14`）、点 `[✕]` 或 `Alt+Tab` 切窗失焦（`F13`） | 立即收起监听框与进度条，槽位恢复原键名（如 `"Space"`），底部状态条显示 `1.5 s` 柔和灰字 `"Rebind canceled — Kept 'Space'"`。 | **`Escape` 在 L1 被完整消费，绝不触发 `"UI/Pause"` 弹出暂停菜单**（`F14`）。 |
| **3. 监听超时回退**<br/>`Canceled` (`Timeout`) | 满 `10.0 s` 未收到合法按键或鼠标点击 | 自动退出监听并保留原键名不变，槽位边框轻闪 1 次琥珀色 `pk::WARN`，状态条显示 `"Listening timed out (10s) — Kept '<OldLabel>'"`，焦点保持在当前槽位以便直接按 `Enter` 重试。 | 零配置污染，游戏输入恢复正常 L2–L4 路由。 |
| **4. 不支持物理键拦截**<br/>`UnsupportedPhysicalKey` | 按下系统 `Win / Super` 键或未知扫描码 `KeyCode::Other` | 保持 `Listening` 继续等待（不改写槽位），副文本闪烁琥珀色提示 `"System / unknown key is not supported — Press another key"`。 | 防止写入跨平台无法持久化的裸扫描码。 |
| **5. 同组冲突拦截与三选一消解**<br/>`Conflict` (`SameMapExactConflict`) | 默认 `"Reject"` 模式下按下的 `(trigger, modifiers)` 已被同 `ActionMap` 另一槽占用（如 `F15` 按 `E` 撞上 `"Gameplay/Interact"`） | 退出 L1 监听（原槽仍显示 `"Space"`），紧贴该动作行下方展开琥珀色内联卡 **`InputConflictCard`**：<br/>• 标题：`"'<Candidate>' is already used by <ConflictingAction> (Slot <k>)"`；<br/>• **`Btn_ConflictSwap ("Swap Keys", pk::PINK)`**：调用 `bindAction(..., "Swap")` 无损互换两槽键位（`RB-SWAP`）；<br/>• **`Btn_ConflictReplace ("Unbind Other & Bind")`**：调用 `bindAction(..., "UnbindExisting")` 夺取该键并将对方置 `Unbound`；<br/>• **`Btn_ConflictCancel ("Cancel / Retry")`**（或按 `Esc`）：关闭卡片保留原绑定不变（`F15`）。<br/>*(注：不同 `ActionMap` 间同键属于合法 `CrossMapSharedTrigger`，不弹阻断卡，仅在槽旁显示非阻断提示 `ℹ Shared with <OtherMap>/<Action>`)*。 | 冲突决策完成前原绑定表 `100%` 原子保持不变。 |
| **6. 重绑成功与防幽灵锁存**<br/>`Completed` | 捕获无冲突键（如 `F16` 按 `K`）或确认 `Swap / Replace` | 槽位同帧更新为规范化可读标签（如 `"K"`、`"Shift + E"`、`"Mouse Right"`），点亮左侧 `3.0 px` 青蓝覆盖条与 `[↺]` 按钮，外框显示 `300 ms` `pk::OK` 绿色完成反馈并可立即调用 `saveInputOverrides()` 原子落盘。 | 刚按下用于完成重绑的物理键（如仍按住的 `K`）自动进入 `awaiting_neutral` 锁存集，**重绑完成当帧绝不误触发新动作**（`F16`）；直至物理松开再重按才首次触发 `Started`（`F17`）。 |

---

## 5. Editor 保留键、Canvas 文本／IME 边界、键盘操作与 `200 px` 窄栏

### 5.1 Editor 宿主保留快捷键与 Canvas 文本／IME 交互边界

1. **Editor 宿主外壳保留键透明化提示（L0 边界）**：
   - 在 `me-editor` 的 `Game` 视口运行捕获态下，`Ctrl+P`（切换 Play/Stop）与 `Ctrl+Digit1..5/8`（切换编辑器面板）始终由 L0 编辑器外壳优先消费以防死锁；`Shift+Space`（最大化面板）在常态游戏下由编辑器消费，但在 `RebindSession::Listening` 与 `UiInputField` 编辑态下自动让渡。
   - 当开发者在 `Input Actions` 编辑器中通过下拉选择器配置了 `Ctrl+P`、`Ctrl+1..5/8` 或 `Shift+Space` 时，槽位右侧显示琥珀色信息标 `[Editor Host Key]`（悬停说明：`"Active in Standalone Player; intercepted by MEngine Editor shortcuts during Game View Play"`），消除“为什么在 Editor Play 里按 `Ctrl+2` 切了面板而没放技能”的困惑。
2. **Canvas `UiInputField` 文本输入与中文 IME 绝对优先反馈（L2 边界，映射 `F09–F12`）**：
   - **按住途中点进输入框即刻取消**：玩家按住 `D` 移动（`F09`）期间点击聚焦 `ChatInput`（`F10`），输入框亮起焦点光标的**同一帧**，`"Gameplay/MoveRight"` 立即结算为 `Canceled`（状态指示灯闪黄归零，绝不伪造 `Released`）。
   - **打字与中文输入法选词零串扰**：`ChatInput` 处于聚焦编辑或中文 IME 组合（`Ime::Preedit("ni")` -> `Ime::Commit("你好")`，`F11`）期间，所有键盘游戏动作（含 `Space` 跳跃、`WASD` 移动、`I` 背包、`Escape` 暂停）在 L2 被彻底拦截屏蔽；按 `Escape` 仅退出 `ChatInput` 编辑焦点而不触发 `"UI/Pause"`。
   - **退出文本框防失控重入**：退出 `ChatInput` 瞬间若物理 `D` 键仍未松开，底层保持 `awaiting_neutral` 静默状态，角色原地不动，直至玩家松开并重新按下（`F12`）才恢复响应。

### 5.2 纯键盘操作流与防自录保护

1. **确定性 `Tab / Shift+Tab` 焦点序列**：
   - `SettingsNav` 分类项 -> 动作组栏（`+ Map` -> 各 `MapRow_<m>` -> `Chk_MapDefaultEnabled`）-> 动作行序列（`Inp_ActionName` -> `Btn_CopyActionId` -> `Btn_BindSlot_0` -> `Btn_SlotDropdown_0` -> `[Btn_ResetSlot_0]` -> `Btn_BindSlot_1` -> `Btn_SlotDropdown_1` -> `[Btn_ResetSlot_1]` -> `[Btn_ResetAction]` -> `Btn_ActionDelete`）-> 底部 `+ Add Action` -> `Reset All` -> `Save Asset`。
2. **键盘激活重绑的“防自录（Activation Edge Swallow）”硬规则**：
   - 当用户通过 `Tab` 将键盘焦点移至 `Btn_BindSlot_<m>_<a>_<s>` 并按下 `Enter` 或 `Space` 激活该按钮以启动 `Listening` 时：**触发激活的这一次 `Enter / Space` 按下与随后对应的释放边沿由 UI 激活层直接消费（或置入忽略集），严禁在同一帧把 `Enter / Space` 当作候选键录进重绑槽位**！必须等待进入 `Listening` 后的**下一次新物理按键按下**才执行录入（若用户确想绑定 `Space`，只需在看到 `"Press key/mouse…"` 后再按一次 `Space` 即可）。
   - 聚焦槽位未进入监听时，按 `Delete / Backspace` 快捷将该槽置为 `Unbound`；`Escape` 严格按四级优先消解：`Listening` 取消 -> `InputConflictCard` 关闭 -> `InputTriggerPickerPopup` 关闭 -> 模态窗关闭，每步均将焦点精确归还原触发槽位按钮。

### 5.3 三档响应式断点与 `200 px` 极限窄栏像素预算

```text
200px 极限窄栏 (w = 200.0px, 左右 pad=[8,8], 可用净宽 184.0px):
+----------------------------+
| Map: [Gameplay (10)     ▾] | <- 顶栏全宽 184px 下拉切换动作组 + [+Map] 紧凑行
| [✓] Default   [+Act] [💾]  |
|----------------------------|
| [Jump          ] [⧉] [↺]   | <- 子行 1 (22px): 名称 136 + 4 + 复制 20 + 4 + 还原/删 20 = 184px
|▍P [ K          ● ][▾] [↺]  | <- 子行 2 (24px): "P"(14)+4 + 主钮(122>=102px!)+2 + "▾"(20)+4 + [↺](18) = 184px!
| S [ — Unbound    ][▾]      | <- 子行 3 (24px): "S"(14)+4 + 主钮(122) + 2 + "▾"(20) + 22(留空对齐) = 184px
|----------------------------|
| [PrimaryFire   ] [⧉] [↺]   |
| P [ Mouse Left   ][▾]      |
|▍S [ Unbound (J)● ][▾] [↺]  | <- 本地覆盖 3px 直角竖条绘于左 8px 内边距槽 (x=2..5px), 占 0px 内容流宽!
+----------------------------+
```

| 面板宽度断点 | 动作组导航形态 | 动作与双槽排布几何验算 | 冲突卡与下拉选择器适配 |
| :--- | :--- | :--- | :--- |
| **宽窗模态**<br/>`mw >= 560 px`<br/>（默认 `720×470`） | 左侧独立列表 `160 px` + 右侧编辑区 `>= 536 px` | 单行表格：动作名 `156 px` + `Primary` 胶囊 `152 px` + `Secondary` 胶囊 `152 px` + 行尾操作区 | `InputConflictCard` 三按钮单行横排；`InputTriggerPickerPopup` 宽 `260 px` |
| **紧凑中窗**<br/>`320 <= w < 560 px` | 顶部单行动作组下拉切换条 | 双子行卡片：上行动作名 + 操作钮，下行并排紧凑 `P: [...]` 与 `S: [...]` | 冲突卡按钮双行流式折行 |
| **极限窄栏**<br/>**`200 <= w < 320 px`**<br/>（停靠侧栏／窄 Inspector） | 顶栏全宽 `184.0 px` 下拉选择器（左右 `pad = [8.0, 8.0]`） | **三子行零溢出结构（净宽 `184.0 px`）**：<br/>• 子行 1：名称框 `136 px` + `4` + `[⧉]` `20 px` + `4` + `[↺/🗑]` `20 px` = `184.0 px`；<br/>• 子行 2（`Primary`）与子行 3（`Secondary`）：左 `8 px` 内边距区嵌入 `3.0 px` 直角覆盖竖条（不占流宽）+ 槽标 `"P"/"S"` `14 px` + `4` + **捕键主钮 `122.0 px`（严格 `>= 102 px` 保底，完整容纳 `"Mouse Right"` / `"Shift + E"`）** + `2` + 下拉 `"▾"` `20 px` + `4` + 单槽还原 `[↺]` `18 px` = **`184.0 px`** | `InputConflictCard` 宽 `184 px`，标题采用 `2..3` 行自动折行，下方 `Swap Keys`、`Unbind Other`、`Cancel` 垂直堆叠为 3 行全宽按钮（`172×22 px`）；`InputTriggerPickerPopup` 钳制宽 `192 px` 不越窗口右缘 |

---

## 6. 可复现操作走查清单（映射 `F01–F18` 与重开后本地覆盖恢复）

下游实现通过 `me-editor --nographics --verify-input-actions <tmp_dir>` 与 `me-player --event-script assets/input-action-bindings/repros/action-truth.ron --input-overrides <ov_path>` 执行以下 12 组端到端走查（临时验证产物统一写入 `tmp/docs-artifacts/testing-batches/input-action-bindings/`，严禁写入 `docs/`）：

| 走查编号 | 映射上游 `F01–F18` ／专项用例 | 前置环境与面板状态 | 可复现操作步骤（键鼠／UI 序列） | 预期可见反馈、几何断言与数据不变式 |
| :--- | :--- | :--- | :--- | :--- |
| **`IAB-01`** | `RB-LEGACY` + 创建与双槽编辑 | 打开无 `ProjectSettings/InputActions.ron` 的工程；随后打开 `Input Actions` 面板 | 1. 核查 `InputLegacyBanner` 只读预览与磁盘状态；<br/>2. 点击 `Btn_CreateInputActions` 建档；<br/>3. 新增动作，测试输入 `"Jump/2"` 非法名与 `"Dash"` 合法名；<br/>4. 分别通过单击捕键与 `"▾"` 下拉选择器配置 `Slot 0 = ShiftLeft`（纯修饰单绑）与 `Slot 1 = Mouse(Right)`，执行 `Ctrl+Z -> Ctrl+Y -> Ctrl+S`。 | 1. 建档前磁盘无 `ProjectSettings/`、`scene_dirty == false`；<br/>2. 非法名称描红 `pk::ERR` 并阻断保存；<br/>3. 单按松开 `ShiftLeft` 归一存为无修饰 `Key(ShiftLeft)`；面板 `Ctrl+Z/Y` 不影响场景撤销栈；保存后生成合法 `InputActions.ron`（无 `.meta`）。 |
| **`IAB-02`** | **`F01` – `F03`**<br/>基础起跳、防连发与正常释放 | `ActionArena.mscene.ron`（`1280×720` & `1024×768` 双端捕获态） | `F01` 按下 `Space` -> `F02` 注入 OS `KeyRepeat(Space)` -> `F03` 松开 `Space`。 | `F01` 产出 `Started`、`ActorIndicator` 变绿 `[0,255,0]`；`F02` 事件为空且保持绿；`F03` 正常产出 `Released`（`just_canceled == false`）。 |
| **`IAB-03`** | **`F04` – `F06`**<br/>精确修饰匹配与先松修饰锁存 | 同上（`SpecialInteract = Shift + E`，`Interact = E`） | `F04` 同按 `ShiftLeft + E` -> `F05` 先松开 `ShiftLeft`（保持按住 `E`）-> `F06` 松开 `E`。 | `F04` 唯一触发 `SpecialInteract (Started)`，无修饰 `Interact` **0 触发**；`F05` 保持 `SpecialInteract` 按住不断开且 `Interact` 不误触发；`F06` 产出 `SpecialInteract (Released)`。 |
| **`IAB-04`** | **`F07` – `F08`**<br/>世界左键开火 vs HUD 按钮射线阻断 | 同上（`PrimaryFire = [Mouse(Left), Key(J)]`） | `F07` 点击世界空白 `(900, 360)` -> `F08` 点击 Canvas 按钮 `Btn_HudPing` `(130, 132)`。 | `F07` 触发 `[Started, Released]`（开火计数 `= 1`）；`F08` 仅 `Btn_HudPing` 计数 `+1`，L3 遮挡屏蔽使 `PrimaryFire` **0 触发**（开火计数仍为 `1`）。 |
| **`IAB-05`** | **`F09` – `F12`**<br/>聚焦 `UiInputField` 即时取消与中文 IME 屏蔽 | 同上（含 `ChatInput` 文本框） | `F09` 按住 `D` 移动 -> `F10` 保持按住 `D` 点击 `ChatInput` `(200, 62)` -> `F11` 输入空格、中文 IME `Preedit("ni") -> Commit("你好")` 并按 `Escape` 退焦 -> `F12` 松开 `D` 并按 `Space`。 | `F10` 聚焦文本框同帧 `MoveRight` 产出 **`Canceled`**（闪黄，`Released == false`）；`F11` 文本写入 `" 你好"` 且全程 `Jump` 与 `UI/Pause` **0 触发**，退焦时未松开的 `D` 保持 `awaiting_neutral` 不自发冲出；`F12` 松 `D` 无孤立 `Released`，按 `Space` 正常起跳。 |
| **`IAB-06`** | **`F13`**<br/>切窗失焦与暂停清理 | `F12` 按住 `Space` 起跳中 | `F13` 注入 `FocusLost`（及 Editor 下点击 `Pause` 或切走面板）。 | 当帧 `Jump` 立即产出 **`Canceled`**（`Released == false`），全部按住集与修饰态清零；重获焦点后残留按住键不产生幽灵触发。 |
| **`IAB-07`** | **`F14`** + 超时分支<br/>监听脉冲、`Esc` 取消与 `10s` 超时 | 点击 `Btn_RebindJump_Reject` `(130, 190)` 启动 `"Gameplay/Jump"` 主槽监听 | 1. 核查槽位 `"Press key/mouse…"` 高亮与 `2.0 px` `0` 圆角倒计时条，按 `Escape`（`F14`）；<br/>2. 再次启动监听，静置超过超时阈值。 | 1. `F14` 按 `Escape` 立即退出监听，`Txt_JumpBinding` 保持 `"Space"`，且 **`UI/Pause` 0 触发**；<br/>2. 超时分支自动退回原 `"Space"` 并显示琥珀色超时提示。 |
| **`IAB-08`** | **`F15` & `RB-SWAP`**<br/>同组冲突拦截卡与互换／夺取 | `"Gameplay/Interact"` 已占 `"E"` | 1. （`F15`）启动 `"Reject"` 监听后按 `E`，核查冲突状态与 `InputConflictCard` 后取消；<br/>2. （`RB-SWAP`）点击 `Btn_RebindJump_Swap`（或冲突卡 `Swap Keys`）按 `E`；<br/>3. 测试 `Unbind Other` 分支。 | 1. `F15` 报告 `status = "Conflict", conflictingAction = "Gameplay/Interact"`，`Jump` 原绑定 `"Space"` 完好未改；<br/>2. `Swap` 分支原子完成 `Jump = "E"` 且 `Interact = "Space"`；`Unbind Other` 分支将 `Interact` 置为显式覆盖 `Unbound (was E)`。 |
| **`IAB-09`** | **`F16` – `F17`**<br/>重绑成功、覆盖标记与防同帧幽灵触发 | 点击 `Btn_RebindJump_Reject` 启动监听 | 1. `F16` 按下并保持按住 `K`，在 `Completed` 回调执行 `saveInputOverrides()`；<br/>2. `F17` 松开 `K` -> 敲击旧键 `Space` -> 敲击新键 `K`。 | 1. `F16` `Txt_JumpBinding` 变为 `"K"`，槽位亮起 `3.0 px` 青蓝覆盖竖条、`● Custom`（提示 `"Project default: Space"`）与单槽 `[↺]`；按住中的 `K` 处于 `awaiting_neutral`，**`F16` 当帧 `Jump` 0 触发**；<br/>2. `F17` 旧键 `Space` 零响应，重按 `K` 精确产出 `[Started, Released]`。 |
| **`IAB-10`** | **`RB-REOPEN` & `RB-CORRUPT`**<br/>**跨进程重开后本地覆盖恢复**与坏档自愈 | `F16` 已将覆盖落盘至 `<out>/input_overrides.ron` | 1. 退出当前进程，启动**全新 `me-player` 进程**挂载 `--input-overrides <out>/input_overrides.ron`，首帧检视绑定标签与覆盖标记并按 `K`；<br/>2. 另用损坏文件 `"broken_ron((("` 启动 `me-player`。 | 1. **重开首帧无需重新设置即自动恢复本地覆盖**：`Gameplay/Jump` 显示 `"K"` + 本地覆盖标记与默认 `"Space"` 对比提示，按 `K` 立即触发 `Jump`；同时校验源工程 `ProjectSettings/InputActions.ron` SHA-256 **100% 零改动**；<br/>2. 坏档进程正常退出 `0`、输出 1 条 `CorruptInputOverrides` 告警、保留原坏文件且回退默认 `"Space"`。 |
| **`IAB-11`** | **`F18`** + Play/Stop 隔离<br/>三级默认恢复与 Editor 沙箱复原 | 已存在本地覆盖 `"Jump = K"` | 1. 分别验证单槽 `[↺]`、单动作 `[Reset]`，以及 `F18` 点击 `Btn_ResetDefaults` `(530, 190)` 后依次敲击 `K` 与 `Space`；<br/>2. 在 Editor `Play` 下执行重绑后点击 `Stop`。 | 1. `F18` 槽位同帧恢复 `"Space"`、熄灭 `3 px` 青蓝覆盖条与 `[↺]`，`K` 失效、`Space` 恢复起跳，磁盘 `input_overrides.ron` 覆盖列表归空；<br/>2. Editor `Stop` 后运行期沙箱覆盖清空，`scene_dirty == false`。 |
| **`IAB-12`** | **`200 px` 窄栏与纯键盘防自录** | 编辑器右侧停靠 `Win_InputActions` 设宽 **`w = 200.0 px`** | 1. 校验三子行卡片、覆盖竖条与展开的 `InputConflictCard` 几何边界；<br/>2. 用 `Tab` 聚焦 `Btn_BindSlot` 按 `Enter`（及 `Space`）启动监听，观察是否误自录，再按 `J` 完成重绑。 | 1. `w = 200 px` 下主捕键钮宽 `122 px >= 102 px`，全部可见按钮 `rect.right <= parent.right` 且两两零重叠、中心 `100%` 命中，全部 `<= 4 px` 细条 `corner_radius == 0.0`；<br/>2. 键盘 `Enter / Space` 激活监听时**绝不自录激活键本身**，随后按 `J` 才完成录入。（真实物理多键防鬼键硬件手感与系统级中文输入法浮窗跟随纳入批次桌面复验项 `IAB-DESK-01`）。 |
