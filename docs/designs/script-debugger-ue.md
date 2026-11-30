# 脚本调试会话状态、断点保活与源码定位界面 UE 规格

- **任务编号**：`task_77b1fcc8`
- **所属分期**：[unity-capability-roadmap.md](unity-capability-roadmap.md) Phase 3A（脚本创作与断点调试闭环）
- **上游系统规格**：[script-debugger.md](script-debugger.md)（`task_b9a3f6e6`，提交 `01745d9`） · [script-component-lifecycle.md](script-component-lifecycle.md)
- **关联界面基线**：[script-component-lifecycle-ue.md](script-component-lifecycle-ue.md) · [unity-editor-alignment.md](unity-editor-alignment.md) · [canvas-render-modes-and-input-ue.md](canvas-render-modes-and-input-ue.md)
- **架构合规基线**：`scripts/check-arch.py`（`me-script` 零 `serde_json`、`me-player` 零 `me-script-dap` 依赖、单文件 `<= 600` 行）
- **本地交互示意图（存放于 `tmp/`，不入库）**：
  - 会话入口、断点冻结横幅与 VS Code 双向布局：`tmp/docs-artifacts/script-debugger-ue/01-debugger-entry-and-paused-banner.svg`
  - 六态徽章、暂停期 `Stop` 连接保留与看门狗豁免时序：`tmp/docs-artifacts/script-debugger-ue/02-session-states-and-stop-disconnect.svg`
  - `Console` 源码定位、SourceMap 降级与窄窗布局：`tmp/docs-artifacts/script-debugger-ue/03-console-sourcemap-and-narrow.svg`

---

## 1. 设计原则、壳层复用边界与模块拆分

### 1.1 核心交互分工（Editor 轻壳层 × VS Code 专业调试器）

本规格遵循**优先复用现有编辑器壳层、不重复造外部 IDE 已具备的重型调试面板**原则，明确双端交互职责：

1. **MEngine Editor 承担会话控制、运行态感知与场景联动**：
   - 复用底部 `StatusBar`（会话状态胶囊 + 锚定配置弹层）与顶栏 `Edit` 菜单管理本地 `127.0.0.1` DAP 服务启停、`.vscode/launch.json` 生成及客户端连接诊断；
   - 复用顶栏 `PlayTransportPill` 与 `Game` 视口顶部非遮挡横幅呈现断点冻结位置、窗口 `16 ms` 保活状态，并提供 `[Continue / Step Over / Step In / Step Out / Stop]` 快捷脱困控制；
   - 复用 `Console` 底部详情区（`ConsoleDetailPane`）与 `Inspector` 脚本槽，展示经 `StackFrameMapper` 还原的 `.ts / .js` 堆栈行列号、支持单击直接调起 VS Code 定位精确行列，并承接断连恢复、非法 TS 语法拦截与 SourceMap 缺失回退提示。
2. **VS Code 标准 Run and Debug 视图承担源码级深度检视**：
   - 行断点／条件断点／异常断点设置、多帧 `Call Stack` 切换、`Locals / Instance (this) / Global (ME)` 变量树展开（含 `TypedArray` 分页）及 `Hover / Watch / Debug Console` 只读求值统一在 VS Code 内通过标准 `"debugServer"` TCP 连接完成，Editor 内**不新建冗余的独立调用栈或变量监视停靠窗**。

### 1.2 源码模块划分与行数预算（严守单文件 `<= 600` 行）

鉴于现有 `workspace.rs`（`425` 行）、`viewport_tabs.rs`（`497` 行）、`menus.rs`（`500` 行）、`keyboard.rs`（`514` 行）体积较高，调试界面逻辑集中收口至独立模块：

| 文件路径 | 行数预算 | 核心职责与接入方式 |
| --- | --- | --- |
| `crates/me-editor/src/script_debug_ui.rs` | `<= 420` 行 | 维护 `ScriptDebugUiState`（服务开关、监听端口、连接状态、缓存断点数、当前暂停栈顶位置、延迟统计摘要）；构建 `StatusDebugPill`、`ScriptDebugPopover`、`GameDebugPausedBar`、`Console` 可点击堆栈行及外部 `code --goto` 启动器。 |
| `crates/me-editor/src/headless_script_debugger.rs` | `<= 420` 行 | 实现 `--nographics --verify-script-debugger <输出目录>`，驱动内置回环 TCP DAP 客户端完成 `S1`–`S9` 真实协议往返、`D1`–`D12` 离屏 `UiTree` 几何/截图断言及 20 轮完整协议延迟采样。 |
| `workspace.rs` / `viewport_tabs.rs` / `console_panel.rs` / `menus.rs` / `keyboard.rs` | 各 `<= +15` 行 | 仅在对应挂点插入单行函数委托（如 `script_debug_ui::build_status_pill`、`script_debug_ui::build_paused_banner`、`script_debug_ui::build_stack_rows`）。 |
| `inspector_script.rs` / `context_menus.rs` | `<= +25` 行 | 新增 `Assets > Create > TS Script (.ts)`（生成 `.ts + .ts.meta`，显式排除 `.d.ts`）；移除 Phase 3A 预留的 `.ts` 未启用占位，开放 `.ts` 的 `ScriptSchemaCard`、字段编辑与 `[↗ Open in VS Code]`。 |

### 1.3 视觉令牌、图标与命中冒泡约束

- **语义色复用 `theme_ext::pk`**：监听待机 `pk::INFO (#5AA9FF)`、已连接运行 `pk::OK (#2FBF71)`、断点暂停冻结 `pk::WARN (#F5A524)`（底色 `#2A2012`）、端口冲突／转译错误 `pk::ERR (#F04D58)`（底色 `#2E1A1E`）、Play 染色 `pk::TITLE_PLAY (#281720)`。
- **内嵌字形约束**：仅使用 `crates/me-ui/src/icons.rs` 已内置的 `lucide` 常量（`ic::TERMINAL`、`ic::FILE_CODE_2`、`ic::PLAY`、`ic::PAUSE`、`ic::SQUARE`、`ic::ARROW_RIGHT`、`ic::CORNER_DOWN_RIGHT`、`ic::CIRCLE`、`ic::CIRCLE_X`、`ic::TRIANGLE_ALERT`、`ic::INFO`、`ic::COPY`、`ic::CROSSHAIR`、`ic::REFRESH_CW`）。
- **防吞点击约定**：所有交互按钮、胶囊内部的图标与文本子节点名称**必须包含 `"::"`**（如 `"StatusDebugPill::ic"`、`"StatusDebugPill::lbl"`、`"DbgResumeBtn::lbl"`、`"ConsoleOpenIdeBtn::ic"`），保证 `resolve_hit` 精确冒泡至按钮本体。

---

## 2. 调试会话入口、六态状态流转与 Play / Stop / 断连交互

### 2.1 会话入口布局：状态栏胶囊 + 配置弹层 + 顶栏菜单

```text
[StatusBar 底部右侧区域 (高 24px)]
... StatusMsg                 [● VS Code Attached (:9229 · 2 BPs)]  PLAYING   60 FPS  Vulkan
                                        ▲ 点击展开 OpenMenu::ScriptDebugPopover (宽 272px)
                              +----------------------------------------------------+
                              | Script Debugger (Local Loopback DAP)               |
                              | [✓] Enable Server · 127.0.0.1:9229 (TCP_NODELAY)   |
                              | Client : Connected (VS Code · 2 Verified BPs)      |
                              | Session: Library/Temp/dap-session.json             |
                              | Latency: Hook 0.11 ms · DAP 4-Step p95 2.4 ms      |
                              | [⚙ Generate / Update .vscode/launch.json         ] |
                              | [↗ Open Project in VS Code] [📋 Copy 127.0.0.1:p ] |
                              | [↻ Rebuild Script & Map Cache                    ] |
                              | [✕ Disconnect VS Code Client                     ] |
                              +----------------------------------------------------+
```

| 入口与控件节点 ID | 所在容器 | 交互行为与安全约束 |
| --- | --- | --- |
| `StatusDebugPill` | `StatusBar`（位于 `StatusMsg` 右侧、`StatusPlayBadge` 左侧） | 单击切换 `OpenMenu::ScriptDebugPopover`（锚定于胶囊正上方 `y = height - STATUS_H - pop_h - 4.0`）。不占用顶栏 `TitleCenterGroup` 宽度。 |
| `DbgToggleServiceBtn` | `ScriptDebugPopover` / `Edit > Script Debugger ▸` | 切换本地 DAP 监听启停。默认关闭（若命令行传入 `--dap-port <port>` 则启动即开启）。仅绑定 `127.0.0.1:<port>`，开启后写出 `<project>/Library/Temp/dap-session.json`，关闭或退出时删除该文件。 |
| `DbgBindDynamicPortBtn` | `ScriptDebugPopover`（仅端口占用时显示） | 当默认 `9229` 返回 `AddrInUse` 时显示 `[Use Free OS Port (:0)]`，一键改绑 `127.0.0.1:0` 获取空闲端口并同步刷新 `dap-session.json` 与 `.vscode/launch.json` 端口。 |
| `DbgWriteLaunchJsonBtn` | `ScriptDebugPopover` / `Edit > Script Debugger ▸` | 在 `<project>/.vscode/launch.json` 写入或无损合并 `"Attach to MEngine Editor"` 配置（含 `"request": "attach"`, `"debugServer": <actual_port>`, `"localRoot": "${workspaceFolder}"`），`StatusMsg` 提示 `"Updated .vscode/launch.json (debugServer: <port>)"`。 |
| `DbgOpenProjectInVscBtn` / `DbgCopyEndpointBtn` | `ScriptDebugPopover` | 分别执行 `code "<project_root>"` 打开工程目录、将 `"127.0.0.1:<actual_port>"` 复制到剪贴板。 |
| `DbgRebuildCacheBtn` | `ScriptDebugPopover` | 清空并重转译 `<project>/Library/Cache/scripts/` 下的 `.mjs` 与 `.mjs.map`，用于 SourceMap 异常时手工强制修复。 |
| `DbgDetachClientBtn` | `ScriptDebugPopover`（仅存在活动连接时启用） | 主动断开当前 VS Code 客户端连接；若当前处于 `PausedAtSite`，立即清零 `__me_ctrl` 与 `__me_bp` 并恢复 `Play` 实时运行。 |

### 2.2 会话六态视觉反馈矩阵

| 会话状态 | 触发条件 | `StatusDebugPill` 样式与文案 | `PlayTransportPill` 与 `StatusPlayBadge` 协同 |
| --- | --- | --- | --- |
| **1. `Disabled`** | 默认态（编辑器未开调试；`me-player` 永久固定此态） | 底 `pk::CLEAR`、字 `pk::MUTED`、图标 `ic::TERMINAL`：`Debug: Off` | 常态；点击 `Play` 以 `VmExecutionMode::Uninstrumented` 零损耗运行。 |
| **2. `ListeningIdle`** | Edit 态已开启服务，等待 VS Code 接入 | 底 `#1C2634`、边 `pk::INFO`、字 `pk::INFO`：`Debug :9229 (Waiting)` | Edit 常态；点击 `Play` 以 `DebugInstrumented` 启动（进入 `Debug Armed` 子态，允许运行中途随时 `Attach`）。 |
| **3. `AttachedEdit`** | Edit 态 VS Code 已建立 TCP DAP 连接（或从 `Play` 执行 `Stop` 退回） | 底 `#1B2E24`、边 `pk::OK`、字 `pk::OK`：`● VS Code (:9229 · K BPs)` | Edit 常态；Edit 期收到的 `setBreakpoints` 记入 `PendingBreakpoints` 并在已有转译缓存上即时校验行号。 |
| **4. `RunningPlay`** | Play 运行中且调试服务开启（已连接或 `Debug Armed` 待连接） | 已连：绿标 `● Debugging (:9229 · K BPs)`；未连：蓝标 `Debug Armed (:9229)` | 顶栏切 `pk::TITLE_PLAY`；`PlayButton` 呈粉色停止方块 `■`；`StatusPlayBadge` 显示 `PLAYING`。 |
| **5. `PausedAtSite`** | 命中行断点、条件断点、`debugger;`、单步、`pause` 请求或异常断点 | 底 `#3A2B14`、边 `pk::WARN` (`1.5px`)、字 `pk::WARN`：`● DAP :9229 · PAUSED (:L)` | `PauseButton` 高亮琥珀色 `pk::WARN`（区分于普通帧暂停的粉色）；`StatusPlayBadge` 醒目显示 `⏸ BREAKPOINT · <File>:<L>`；展开 `GameDebugPausedBar`。 |
| **6. `PortConflict`** | 绑定 `127.0.0.1:<port>` 失败（如 `AddrInUse`） | 底 `#2E1A1E`、边 `pk::ERR`、字 `pk::ERR`：`⚠ Port 9229 Busy` | 不阻塞正常未插桩 `Play`；点击胶囊弹层展示错误详情与 `[Use Free OS Port (:0)]`。 |

### 2.3 断点冻结横幅（`GameDebugPausedBar`）与 `16 ms` 保活输入守卫

当脚本主线程在 `__me_hit` 进入 `PausedAtSite` 时，主线程通过 `16 ms` `recv_timeout` 轻量保活回调刷新编辑器窗口，严守以下界面与交互规则：

1. **非遮挡横幅位置与构成（`viewport_tabs.rs` 挂点）**：
   - `GameDebugPausedBar` 插入在 `GamePane` 的 `GameToolbar` 分隔线正下方、`GameViewportStage`（含 `game_view`）**正上方**（高度 `28px`，窄视口折双行时 `48px`，底色 `#2A2012`，底部分隔线 `1px pk::WARN`）。**严禁叠绘在 `game_view` 渲染目标内部**，确保冻结帧画面完整可见且零像素污染（若当前中央激活页签为 `Scene`，在 `SceneBreadcrumb` 下方同步显示同款横幅）。
   - 横幅左侧显示琥珀图标 `ic::PAUSE` + 停止原因短签（`Breakpoint` / `Step` / `Debugger Stmt` / `Exception`）+ 可点击源码定位胶囊 **`DbgPausedLocBtn ("<FileName>:<line> · <fnName>()")`**（单击调用外部 VS Code 跳至 `<abs_path>:<line>:<col>`，并在 `Hierarchy` 高亮当前 `ctx.entity`）。
   - 横幅右侧排列 5 枚即时控制按钮：
     - `DbgResumeBtn`：`▶ Continue (F5)`（底 `#233829`、字 `pk::OK`）
     - `DbgStepOverBtn`：`↷ Step Over (F10)`
     - `DbgStepIntoBtn`：`↓ Step In (F11)`
     - `DbgStepOutBtn`：`↑ Step Out (Shift+F11)`
     - `DbgStopPlayBtn`：`■ Stop (Ctrl+P)`（底 `#3A1E24`、字 `pk::ERR`）
2. **自动释放游戏指针捕获**：
   - 进入 `PausedAtSite` 当帧，若 `state.game_input.captured == true`，立即强制置 `captured = false` 并释放系统窗口光标限制，移除 `game_view::capture` 粉框，使开发者可直接移出鼠标操作 VS Code。
3. **暂停期受限事件白名单与编辑锁**：
   - **允许交互（白名单）**：`GameDebugPausedBar` 全部按钮、顶栏 `PlayButton`（执行 `Stop`）与 `PauseButton`（等价 `Continue`）、`StatusDebugPill` 及弹层内的 `Copy / Open VS Code / Disconnect`、`Console` 列表滚动／筛选／堆栈行点击跳转／复制、停靠面板页签切换与 `Shift+Space` 最大化还原、宿主窗口移动与缩放重绘，以及快捷键 `F5 / F10 / F11 / Shift+F11 / Ctrl+P`。
   - **冻结拦截（防重入保护）**：在 `PausedAtSite` 期间，`Inspector` 顶部横幅切换为琥珀色 `"⏸ Paused at script breakpoint (<File>:<line>) — Scene & Inspector edits locked until Continue or Stop"`；屏蔽 `Hierarchy` 增删拖拽、`Scene` Gizmo 拖拽、`Inspector` 组件字段改写、`File` 新建/打开/保存场景及再次重入 `app.tick`。点击被锁控件不在撤销栈产生任何记录，仅在 `StatusMsg` 提示先继续或停止调试。

### 2.4 暂停中 `Stop`、客户端主动断连与意外断连恢复规则

为保证多轮调试零重连摩擦且永不卡死编辑器，严格统一以下三条退出路径语义：

| 触发动作 | 运行时与快照恢复行为 | DAP 协议事件与 TCP 连接策略 | Editor UI 状态落点 |
| --- | --- | --- | --- |
| **A. 暂停中点击 Editor `Stop`**（`PlayButton` / `DbgStopPlayBtn` / `Ctrl+P`）或收到 DAP **`terminate`** | 置 `abort_for_stop = true` 令 `JSInterruptHandler` 返回 `1`，`< 1 ms` 不可捕获中断退栈；丢弃未提交 `StagedScriptOps`，跳过剩余钩子，销毁 `QuickJsVm`；从 `edit_snapshot` 完整还原实体变换、UI 文本、`ScriptComponents`、选中项、`scene_dirty == false` 与 `TransactionLog`。 | 向已连接 VS Code 发送 **`event: "thread" { reason: "exited", threadId: 1 }`**（若此前处于停止态可先附带恢复清理句柄池），**保持底层 `127.0.0.1` TCP 连接不断开**（不发送会强制关闭会话的 socket 断开）；保留客户端已设断点于 `PendingBreakpoints`。下一轮点击 `Play` 时自动推送 `event: "thread" { reason: "started", threadId: 1 }` 与 `breakpoint` 校验事件。 | 收起 `GameDebugPausedBar`；顶栏褪去 `TITLE_PLAY`；`StatusDebugPill` 平滑回落至绿标 **`● VS Code (:9229 · K BPs)`（`AttachedEdit`）**，`StatusMsg` 显示 `"Stopped Play Mode (VS Code connection retained)"`。 |
| **B. 用户在 VS Code 点击 `Disconnect`**（收到 DAP `disconnect`）或点击弹层 `DbgDetachClientBtn` | 清零 `__me_ctrl[0] = 0` 与整张 `__me_bp` 字节表；若正停在断点处，顺延外层看门狗截止时刻并立即解除阻塞恢复执行；当前 `Play` 世界继续实时运行，不退回 Edit。 | 正常回包 `disconnect` response 后关闭当前客户端 `TcpStream`；监听 socket 继续保持存活以接受后续新连接。 | 收起 `GameDebugPausedBar`；`StatusDebugPill` 切回蓝标 **`Debug :9229 (Waiting)`**（Play 中显示 `Debug Armed (:9229)`）；`Console` 记 `1` 条 `INFO`：`"[Debugger] VS Code detached; execution resumed"`。 |
| **C. VS Code 进程崩溃 / 连接异常中断**（I/O 线程捕获 EOF / `ConnectionReset`） | 与路径 B 相同：立即投递 `ClientDisconnected`，原子清零 `__me_ctrl` 与 `__me_bp`、补偿暂停耗时并唤醒主线程，当前帧无损跑完，后续帧全速运行。 | 回收失效连接句柄，监听端口立即可重新 `Attach`（消除僵死半开占用）。 | 收起 `GameDebugPausedBar`；`StatusDebugPill` 切回 `Debug :9229 (Waiting)` / `Debug Armed`；`Console` 记 `1` 条去重 `WARN`：`"[Debugger] Connection lost; cleared active breakpoints and resumed Play"`。 |

---

## 3. 与 VS Code 断点、单步、调用栈、变量及只读求值的衔接规范

| 调试环节 | VS Code 侧用户操作与展示 | Editor / `me-script-dap` 协同反馈与边界规则 |
| --- | --- | --- |
| **断点设置与 `.ts` 正向吸附** | 在 `.ts` 或 `.js` 行号槽打红点（包括在 Edit 态预打点、Play 态动态增删，或落在 `interface` / `type` / 注释 / 空行，如 `DebugMover.ts:18` `type LocalVec`）；或打条件断点 `this.frameCount > 2`；或在源码写 `debugger;`。 | 1) 落在同函数内非可执行行时，正向吸附至同函数内首个真实可执行语句（如 `line: 18 -> line: 19`），回包 `verified: true, line: 19`，VS Code 红点自动跳至第 19 行；<br/>2) 落在函数/文件末尾无后续语句处，回包 `verified: false, message: "No executable statement at or after line L"`（VS Code 显示灰心空圈与原因悬停提示）；<br/>3) Play 态增删断点直接改写内存 `__me_bp` 字节表，零模块重编译；<br/>4) `StatusDebugPill` 实时刷新已验证断点计数 `K BPs`。 |
| **单步与继续双向同步** | 在 VS Code 调试浮条点击 `Continue (F5)`、`Step Over (F10)`、`Step Into (F11)`、`Step Out (Shift+F11)`，或在 Editor 点击 `GameDebugPausedBar` 同名按钮。 | 双端完全等价互通：在 Editor 点击 `Step In` 发送内部步进指令后，`me-script-dap` 向 VS Code 推送新位置的 `event: "stopped" { reason: "step", threadId: 1 }`，VS Code 光标自动跨文件跳入 `MathHelper.js:2`，同时 Editor `DbgPausedLocBtn` 更新为 `MathHelper.js:2 · clampStep()`。 |
| **多帧调用栈（`Call Stack`）** | 在 VS Code `CALL STACK` 展开 `MEngine Script Main` 线程，点击顶层帧 `clampStep (MathHelper.js:2)` 或调用者帧 `onUpdate (DebugMover.ts:21)`。 | `stackTrace` 按影栈返回经 SourceMap 映射后的精确 `.ts / .js` 路径与 `1`-based 行列；切换栈帧时 VS Code 自动跳转对应文件并请求该 `frameId` 的词法闭包作用域。 |
| **作用域、TDZ 与大数组分页（`Variables`）** | 展开 `Locals`、`Instance (this)`、`Global (ME)`，点开嵌套对象（如 `stats`）或大容量 `Float32Array`。 | 1) 当前块内尚未执行声明初始化的 `let / const` 变量安全显示为浅灰字符串 `"<uninitialized (TDZ)>"`，绝不抛未捕获异常中断检视；<br/>2) `Instance (this)` 同时展示 Inspector 覆写字段（如 `speed: 30`, `maxStep: 0.25`）与运行期动态属性（如 `frameCount: 1`）；<br/>3) `Array / TypedArray` 按 `indexedVariables` 每页 `100` 项惰性展开，恢复执行时一次性清空引用句柄池。 |
| **只读求值、`25 ms` 子超时与 `50 ms` 看门狗豁免** | 在 VS Code 悬停变量、`WATCH` 面板添加表达式（如 `stats.appliedDelta * 4`、`this.speed`）或在 `DEBUG CONSOLE` 输入表达式求值。 | 1) **覆盖局部变量与对象状态**：在选中帧的词法闭包内求值，精确读取块级局部变量、形参、`this` 及嵌套对象属性；<br/>2) **只读写屏障（`HostApiReadOnlyGuard`）**：若表达式调用 `ctx.setPosition / setText / setActive` 等写宿主 API，立即拦截并在 VS Code 求值区返回 `"Error: World mutation is disabled during debugger evaluation"`，ECS 世界零改动且**不将脚本槽标为 `Faulted`**；<br/>3) **`25 ms` 子超时 × `50 ms` 帧看门狗豁免协同**：暂停期间 `paused_in_debugger = true` 豁免外层 `50 ms` 帧看门狗；单次 `evaluate` 独立武装 **`25 ms` 子超时**——若求值陷入 `while(true){}`，在 `25 ms` 准时中止本次求值并返回超时错误，当前暂停栈帧保持完好可继续单步；待 `Continue` 恢复后，外层截止时刻顺延总暂停时长，后续正常帧执行若遇死循环仍在 `50.0 ms` 准时熔断。 |

---

## 4. `Console` 源码定位、TS 转译报错与 SourceMap 异常恢复

### 4.1 `ConsoleDetailPane` 映射堆栈展示与一键源码定位

在 [script-component-lifecycle-ue.md](script-component-lifecycle-ue.md) 第 3.2 节基础上，将 `Console` 面板升级为支持 `.ts / .js` 精确行列直达外部 IDE 的源码定位中枢：

```text
+--------------------------------------------------------------------------------------------------+
| ⊗ [15:16:08] ERR · DebugActor (#2) · Slot #1   [↗ VS Code :21:25] [🎯 Entity] [📄 Asset] [📋 Copy]|
| RangeError: Step overflow in onUpdate                                                            |
|   ↳ at clampStep (assets/script-debugger-mvp/Scripts/MathHelper.js:2:9)              [↗ :2:9 ]   |
|   ↳ at onUpdate  (assets/script-debugger-mvp/Scripts/DebugMover.ts:21:25)            [↗ :21:25]  |
+--------------------------------------------------------------------------------------------------+
```

1. **统一映射格式**：无论是 `DebugInstrumented` 调试运行还是 `Uninstrumented` 普通运行，所有脚本日志与未捕获异常堆栈均先经 `StackFrameMapper` 还原为工程内规范相对路径与 `1`-based 行列号（格式 `at <fnName> (<rel_path>:<line>:<col>)`）。
2. **可点击堆栈帧列表（`ConsoleStackList`）**：
   - 当选中日志包含结构化堆栈帧时，`ConsoleDetailPane` 下半区以纵向可滚列表渲染每帧按钮 `ConsoleStackRow_<idx>`（高 `18px`，等宽字体 `FontKind::Mono`，悬停底色 `pk::HOVER`、文字 `pk::IC_CANVAS` `#38BDF8`）。
   - **单击任意 `ConsoleStackRow_<idx>`**，或点击详情顶栏主动作按钮 **`ConsoleOpenIdeBtn ("↗ VS Code :<top_line>:<top_col>")`**（图标 `ic::FILE_CODE_2`）：
     1) 校验目标路径位于当前工程 `assets/` 安全边界内且文件存在；
     2) 优先以后台无阻塞进程调用 `code --reuse-window --goto "<abs_file_path>:<line>:<col>"`，直接将 VS Code 光标定位于目标文件对应行列；
     3) **无 `code` CLI 回退**：若系统 `PATH` 未找到 `code` 可执行文件，自动回退调用操作系统默认关联程序打开 `<abs_file_path>`，同时将 `"<rel_path>:<line>:<col>"` 写入剪贴板并在 `StatusMsg` 提示 `"Opened <file> (copied <rel_path>:<line>:<col>; install VS Code 'code' CLI for line jump)"`。
3. **行双击与修饰键分工**：
   - 普通双击 `ConsoleRow_<idx>`：若日志关联存活场景实体，执行 `ConsoleSelectOriginBtn`（选中实体、展开并滚动高亮 `Fold_Script_<slot_id>`）；若为无实体关联的编译/转译错误，定位 `Project` 中对应脚本资产。
   - **`Alt + 双击` `ConsoleRow_<idx>`**：直接对栈顶第一帧执行 `ConsoleOpenIdeBtn` 打开 VS Code 对应行列。

### 4.2 TypeScript 不支持语法与源码映射失败（SourceMap Fallback）恢复

| 异常类型 | 触发条件 | `Console` 与 `Inspector` 视觉呈现 | 数据保护与恢复路径 |
| --- | --- | --- | --- |
| **`TsUnsupportedSyntax` / TS 转译语法错** | `.ts` 使用首版拦截的 `@decorator`、`namespace`、`const enum`、构造函数参数属性 `constructor(private x: number)` 或语法未闭合 | 1) `Console` 输出 `1` 条带精确行列的 `ERR`：`"[Script <rel_path>] TsUnsupportedSyntax at <rel_path>:<line>:<col> — '<feature>' is not supported"`；<br/>2) `Inspector` 对应脚本槽标题呈红底 `✖ TS Compile Error (:<line>)`，槽内顶部展示红色诊断卡，附 `[↗ Open <File>:<line> in VS Code]`（`ScriptOpenIde_<s_id>`）与 `[↻ Reload Schema]`。 | **严禁静默生成错位 JS，严禁清空已存字段**：保留原 `ScriptSlot.fields` 全部键值并隐藏/禁用 `[Prune All]`；作者点击打开按钮在 VS Code 改回标准 ES Module / TS 类型语法后，保存或重进 `Play` 即刻自动重转译恢复。 |
| **SourceMap 缺失 / 损坏 / 哈希失配**（`SourceMapFallback`） | `Library/Cache/scripts/<hash>.mjs.map` 被外部清理、JSON 截断或 VLQ 段解码失败 | 1) 若源 `.ts` 仍在磁盘，加载器优先即时重跑 `ts_strip` 重建缓存并静默自愈；<br/>2) 若运行期异常栈回溯时某帧无法读取 `.map`，**严禁崩溃或丢弃堆栈**：利用 `ts_strip` **1:1 保行特性**回退显示原 `.ts` 路径与恒等 `line`、列标注 `(col ?)`，行尾带琥珀标签 `[SourceMap fallback]`；<br/>3) `Console` 仅记 `1` 条去重 `WARN`，`ScriptDebugPopover` 与 `Project` 脚本检视卡提供 `[↻ Rebuild Script Cache]`。 | Play 会话与变量检视不中断；点击 `[↻ Rebuild Script Cache]` 重新生成完整 `.mjs + .mjs.map` 后立即恢复列级精确映射。 |
| **断点源码文件已在磁盘被删除/改名** | VS Code 对旧路径发 `setBreakpoints` 或暂停帧原文件缺失 | DAP 对不存在路径返回 `verified: false, message: "Source file not found in project"`；`ConsoleOpenIdeBtn` 置灰并提示 `"Source file missing (<rel_path>)"`，引导通过 `Project` 或槽位 `[Rebind Script…]` 修复。 | 不影响其余健康脚本模块的断点命中与单步执行。 |

---

## 5. 快捷键路由与窄窗（`1024×720` / `880×640` / `200px` 窄栏）自适应

### 5.1 调试快捷键路由优先级表（`keyboard.rs`）

| 快捷键 | 生效条件 | 精确动作 | 冲突守卫规则 |
| --- | --- | --- | --- |
| `F5` | `state.is_playing && debug_ui.is_paused_at_site()` | 执行 `Continue` 恢复脚本执行 | 非断点暂停态不劫持 `F5`；文本输入框聚焦时若处于 `PausedAtSite`（仅 `ConsoleSearch` 可聚焦）仍放行 `F5` 脱困。 |
| `F10` | `state.is_playing && debug_ui.is_paused_at_site()` | 执行 `Step Over`（`next`） | 仅在 `PausedAtSite` 消费，Edit 态不误触发系统菜单栏焦点。 |
| `F11` / `Shift+F11` | `state.is_playing && debug_ui.is_paused_at_site()` | 分别执行 `Step Into`（`stepIn`）与 `Step Out`（`stepOut`） | 仅在 `PausedAtSite` 消费，不触发全屏切换。 |
| `Ctrl+P` | 全局（含 `PausedAtSite` 阻塞保活循环内） | `Edit -> Play`；`Playing / PausedAtSite -> Stop`（触发不可捕获中断退栈并保留 TCP 连接回 `AttachedEdit`） | 进入 Play 前先收敛合法输入框草稿。 |
| `Shift+Space` | 任意聚焦停靠面板（含 `PausedAtSite` 期） | 最大化／还原当前聚焦面板（如在小窗下临时全屏展开 `Console` 查看长堆栈） | 仅改变 Dock 视图显示，不修改任何场景 ECS 数据。 |

### 5.2 三档分辨率与 `200px` 极窄面板响应式规则

| 窗口 / 容器尺寸断点 | `StatusBar`（`StatusDebugPill`） | `GameDebugPausedBar`（视口宽 `gw`） | `ConsoleDetailPane` & `200px` `Inspector` |
| --- | --- | --- | --- |
| **宽屏态**（`1600×900`，`gw >= 620px`，`Inspector >= 300px`） | 完整显示：`● VS Code (:9229 · 2 BPs)` / `● DAP :9229 · PAUSED (:21)`，同时保留 `StatusPlayBadge`、`StatusPerf`、`StatusGpu`。 | 单行 `28px` 高：左侧 `⏸ PAUSED · [DebugMover.ts:21 · onUpdate()]`，右侧完整按钮 `[▶ Continue] [↷ Step Over] [↓ Step In] [↑ Step Out] [■ Stop]`。 | `ConsoleDetailPane` 顶栏完整显示 `[↗ VS Code :21:25] [🎯 Select Entity] [📄 Locate Script] [📋 Copy Stack]`；`Inspector` 标准双栏。 |
| **紧凑态**（`1024×720`，`420px <= gw < 620px`，`230px <= Inspector < 300px`） | 窗口宽 `< 1100px` 时自动隐藏尾部静态 `StatusGpu`，胶囊缩为 `● DAP :9229 (2)` / `⏸ BP :21`。 | 单行 `28px` 紧凑文案：左侧缩为 `[⏸ DebugMover.ts:21]`，右侧按钮缩为 `[▶ F5] [↷ F10] [↓ F11] [↑ Out] [■ Stop]`，确保右侧 `■ Stop` 留足 `>= 6px` 内边距零裁边。 | `ConsoleDetailPane` 宽 `< 640px` 时动作钮缩为 `[↗ IDE :21] [🎯 Entity] [📄 Asset] [📋 Copy]`；`Inspector < 260px` 标签上移叠放。 |
| **极窄态**（`880×640`，或 `gw < 420px`，或 **`200px <= Inspector < 260px`**） | 窗口宽 `< 900px` 时胶囊缩为 `● :9229` / `⏸ :21`（鼠标悬停时在左侧 `StatusMsg` 输出完整状态文本），`StatusPlayBadge` 缩为 `PLAY` / `⏸ BP`。 | **自动切换双行 `48px` 布局**：第 1 行（`22px`）全宽展示可点击 `⏸ DebugMover.ts:21 · onUpdate()`（超出省略）；第 2 行（`24px`）排布 5 枚紧凑动作钮（每钮宽 `>= 24px`），`gw < 280px` 时切纯图标钮。横幅始终位于 `game_view` 上方零压盖。 | `ConsoleDetailPane` 宽 `< 440px` 时四枚动作钮切换为 `22×20px` 图标钮；`200px` `Inspector` 中 `.ts` 检视卡、错误行列说明与 `[↗ Open in VS Code]` / `[↻ Rebuild Cache]` 全部按词折行全宽纵向排布，`InspectorBody` 滚轮完整可达。 |

---

## 6. 延迟口径区分、后台复现命令与逐项走查清单

### 6.1 探针延迟与完整 DAP 协议延迟双口径规范

验收与界面统计（`ScriptDebugPopover` 及 `<输出目录>/latency-report.ron`）**必须明确区分并分别记录两类延迟指标**，严禁以内存微探针数值替代真实协议延迟：

1. **VM 探针挂起延迟（`vm_hook_probe_ms`）**：同一进程内从 `__me_hit` 捕获闭包到 Rust 影栈提取局部变量的纯内核耗时（基线约 `0.105 ms`），用于监控插桩与闭包求值自身有无退化。
2. **完整 DAP 四步协议延迟（`dap_roundtrip_ms`，硬门禁 `p95_ms < 50.0`）**：按 [script-debugger.md](script-debugger.md) 第 5.3 节定义，测量从脚本线程确认命中时刻 $t_{\text{hit}}$ 起，经真实 `127.0.0.1` TCP Socket 完整完成 **`stopped` 事件读取 → `stackTrace` 请求/响应 → `scopes` 请求/响应 → `variables` 请求/响应并解析完栈顶局部变量 JSON** 到达客户端时刻 $t_{\text{vars}}$ 的端到端耗时 $\Delta t_{\text{dap}} = t_{\text{vars}} - t_{\text{hit}}$（连续采样 20 轮输出 `first_ms / min_ms / median_ms / p95_ms / max_ms`）。

### 6.2 后台无窗口走查复现命令

在仓库根目录同一固定 Release 候选上执行以下命令（所有截图、日志与延迟报告写入 `tmp/docs-artifacts/testing-batches/script-debugger/`，二阶段视觉走查写入 `tmp/docs-artifacts/task_77b1fcc8/`，严禁写入 `docs/`）：

```powershell
$out = 'tmp/docs-artifacts/testing-batches/script-debugger/ui-verify'
New-Item -ItemType Directory -Force -Path $out | Out-Null

python scripts/check-arch.py
cargo build --locked --release -p me-editor -p me-player

# 1) 执行 S1..S9 真实回环 TCP DAP 会话 + D1..D12 离屏 UI 抓图与几何校验 + 20 轮完整协议延迟门禁
.\target\release\me-editor.exe --nographics --verify-script-debugger "$out/editor" |
    Tee-Object -FilePath "$out/editor-debugger.log"
if ($LASTEXITCODE -ne 0) { throw "verify-script-debugger failed ($LASTEXITCODE)" }

# 2) 验证独立 me-player 加载同一 .ts 场景（未插桩执行、零网络监听、第 4 帧结果一致）
.\target\release\me-player.exe --project "$out/editor/project" `
    --scene assets/script-debugger-mvp/scenes/Main.mscene.ron `
    --width 1280 --height 720 --frames 4 `
    --headless-capture "$out/player-ts-f4.png" |
    Tee-Object -FilePath "$out/player-ts.log"
if ($LASTEXITCODE -ne 0) { throw "me-player TS verification failed ($LASTEXITCODE)" }
```

### 6.3 逐项界面与交互走查检查表（`D1`–`D12`）

| 编号 | 关联协议步 | 模拟场景与界面操作 | 通过判据（UI 布局几何 + 协议状态 + 数据安全） |
| --- | --- | --- | --- |
| **D1** | 会话入口 | 在 Edit 态点击 `StatusDebugPill` 打开 `ScriptDebugPopover`，开启 `DbgToggleServiceBtn`，点击 `DbgWriteLaunchJsonBtn`；另测端口占用冲突场景。 | `StatusDebugPill` 由 `Debug: Off` 变为蓝标 `Debug :port (Waiting)`；生成 `Library/Temp/dap-session.json` 与含 `"debugServer": <port>` 的 `.vscode/launch.json`；端口冲突时显示 `⚠ Port Busy` 且点 `DbgBindDynamicPortBtn` 可自愈重绑空闲端口。 |
| **D2** | `S1` | Edit 态接入 DAP 客户端，在 `DebugMover.ts:18`（`type LocalVec`）与 `:21` 设断点，点击顶栏 `PlayButton`。 | `StatusDebugPill` 在 Edit 态显示绿标 `● VS Code (2 BPs)`；第 18 行断点正向吸附返回 `verified: true, line: 19`；进入 `Play` 后第 1 帧停在 `DebugMover.ts:19`，输出离屏图 `01-paused-ts-line19-1600x900.png`。 |
| **D3** | `S1`–`S2` | 断点暂停期核查 `GameDebugPausedBar`、`game_view` 像素、鼠标捕获释放及 `Inspector` 编辑锁。 | `GameDebugPausedBar` 位于 `game_view` 正上方（`bar.y + bar.height <= game_view.y`，`0` 像素遮挡）；`game_input.captured == false`；`Inspector` 展示琥珀色只读提示且尝试点击改写字段被安全拦截不污染撤销栈；点击 `Continue` 推进停在 `DebugMover.ts:21`。 |
| **D4** | `S3`–`S5` | 依次通过 DAP 与点击 Editor 横幅按钮执行 `Step In (F11)` → `Step Over (F10)` → `Step Out (Shift+F11)`。 | `Step In` 跨模块进入 `MathHelper.js:2`（横幅 `DbgPausedLocBtn` 同步刷新为 `MathHelper.js:2 · clampStep()`），`Step Over` 停在 `:3`（`clamped == 0.25`），`Step Out` 返回 `DebugMover.ts:22`（`applied == 0.25`），双端位置 100% 同步。 |
| **D5** | `S3`, `S6` | 在双帧栈下请求 `stackTrace`、`scopes`、`variables`，展开 `this`、嵌套对象 `stats`、TDZ 变量与分页 `TypedArray`。 | 顶层帧与调用者帧 `onUpdate` 局部变量均精确可读；未初始化 `let/const` 显示 `"<uninitialized (TDZ)>"`；`this` 含 `speed=30, maxStep=0.25, frameCount=1`；`stats` 展开含 `frame=1, appliedDelta=0.25`；大 `TypedArray` 支持按 `100` 项分页读取。 |
| **D6** | `S6`–`S7` | 在暂停态执行只读求值 `stats.appliedDelta * 4`、写操作 `ctx.setText(...)`、死循环求值 `while(true){}`，并保持暂停 `250 ms` 后 `Continue`，再测恢复后真死循环脚本。 | 只读表达式返回 `"1"`；写操作被 `HostApiReadOnlyGuard` 拒绝且 `HudStatusText` 保持 `"TS:Edit"`、槽未熔断；死循环求值在 **`~25 ms`** 子超时独立中止且暂停会话存活；暂停 `250 ms` 后恢复完成第 1 帧零看门狗误杀（`TS:F1:D0.25`），而恢复后的非暂停死循环仍在 `~50 ms` 准时熔断。 |
| **D7** | `S9` | 推进至断点 `PausedAtSite` 状态，直接点击 Editor 顶栏 `PlayButton`（或横幅 `DbgStopPlayBtn` / 按 `Ctrl+P`）执行 **`Stop`**，随后再次点击 `Play`。 | `< 50 ms` 无死锁退栈，DAP 客户端收到 `event: "thread" { reason: "exited", threadId: 1 }` 且**底层 TCP 连接保持不断开**；Editor 收起暂停横幅、状态回落 `AttachedEdit`，`DebugActor` 还原 `(-2.0, 0, 0)`、`HudStatusText == "TS:Edit"`、`scene_dirty == false`；再次点击 `Play` 无需重连直接命中原第 21 行断点。 |
| **D8** | `S8` | 在停于 `DebugMover.ts:21` 期间强制断开客户端 TCP Socket（模拟 VS Code 崩溃）。 | Editor 自动清空 `__me_ctrl` 与 `__me_bp`、收起 `GameDebugPausedBar`、切回 `ListeningIdle / Debug Armed`、记 `1` 条 `WARN` 并无缝跑完当前帧（`HudStatusText == "TS:F2:D0.25"`），端口立即可重新连接。 |
| **D9** | 源码定位 | 触发 `.ts -> .js` 跨文件运行期异常，在 `Console` 选中该 `ERR` 行，核验 `ConsoleDetailPane` 堆栈行与 `ConsoleOpenIdeBtn`、`ConsoleSelectOriginBtn`。 | 堆栈帧精确显示 `MathHelper.js:2:9` 与 `DebugMover.ts:21:25`；点击 `ConsoleStackRow_0` 或 `ConsoleOpenIdeBtn` 正确组装 `code --reuse-window --goto "<abs_path>:<line>:<col>"`（无 `code` 时回退打开并复制行列至剪贴板 + 更新 `StatusMsg`）；点击 `ConsoleSelectOriginBtn` 定位并高亮实体脚本槽。输出 `02-console-mapped-stack-1600x900.png`。 |
| **D10** | 错误恢复 | 1) 导入含 `@decorator` 或 `namespace` 的非法 `.ts`；2) 删除缓存 `.mjs.map` 或注入损坏 VLQ 段触发异常回溯，再点 `DbgRebuildCacheBtn`。 | 非法 `.ts` 报精确行列 `TsUnsupportedSyntax`，槽标红且原已存 `ScriptSlot.fields` 100% 保留、`[Prune All]` 禁用；`.map` 损坏时不崩溃、回退显示保行行号与 `[SourceMap fallback]`，点击重建缓存后恢复完整映射。输出 `03-ts-error-and-fallback-1024x720.png`。 |
| **D11** | 窄窗布局 | 在 `1600×900`（`2 by 3`）、`1024×720`（`Default`）与 `880×640`（`Default` + `200px` 宽 `Inspector`）下同时激活 `PausedAtSite` 横幅、`StatusDebugPill` 与 `ConsoleDetailPane` 抓图断言。 | 三档尺寸下 `StatusBar`、`GameDebugPausedBar`（`< 420px` 自动折为双行 `48px`）、`ConsoleToolbar`、`ConsoleDetailPane` 与 `200px` `Inspector` 所有交互节点 `width >= 20px`、相邻控件零重叠、右缘零越界截断。输出 `04-paused-compact-1024x720.png` 与 `05-paused-narrow-880x640-200px.png`。 |
| **D12** | 延迟与隔离 | 检查 `<输出目录>/latency-report.ron` 与 `me-player` 产物及依赖树。 | 报告同时区分记录 `vm_hook_probe_ms` 与 20 轮完整四步协议 `dap_roundtrip_ms` 且 **`p95_ms < 50.0`**；`me-player` 无 `me-script-dap` 依赖、零监听端口，离屏运行同一 `.ts` 场景退出码 `0`。 |
