# 项目场景清单、启动项提示与构建预检反馈 UE 规格

- **任务编号**：`task_0db2b915`（前置界面 UE 设计与实现后界面验收走查基准）
- **权威系统规格**：[project-scene-list.md](project-scene-list.md)（`task_e964576b`，有序场景清单、构建预检与双端两阶段原子场景切换）
- **关联界面基线**：[native-hub-project-launch-ue.md](native-hub-project-launch-ue.md) · [native-hub-project-launch.md](native-hub-project-launch.md) · [script-component-lifecycle-ue.md](script-component-lifecycle-ue.md)
- **对齐源码锚点**：[modal_windows.rs](../../crates/me-editor/src/modal_windows.rs) · [project_startup.rs](../../crates/me-editor/src/project_startup.rs) · [scene_ops.rs](../../crates/me-editor/src/scene_ops.rs) · [menus.rs](../../crates/me-editor/src/menus.rs) · [context_menus.rs](../../crates/me-editor/src/context_menus.rs) · [tool_actions.rs](../../crates/me-editor/src/tool_actions.rs) · [paths.rs](../../crates/me-project/src/paths.rs) · [startup.rs](../../crates/me-project/src/startup.rs) · [build_cmd.rs](../../crates/me-cli/src/build_cmd.rs) · [theme_ext.rs](../../crates/me-editor/src/theme_ext.rs) · [check-arch.py](../../scripts/check-arch.py)

---

## 1. 既有入口复用、模块拆分与自绘只读铁律

### 1.1 双入口同源复用与 `600` 行架构门禁拆分

本设计零新增独立顶层菜单，直接升级既有 **`File > Build Settings…`（`Ctrl+Shift+B`）** 与 **`Edit > Project Settings…`** 两大模态入口共用同一场景清单组件，并在 `Project` 资产面板右键菜单提供快捷加入入口。鉴于当前 `crates/me-editor/src/scene_ops.rs` 已达 **`799` 行**、`controls.rs` 已达 **`974` 行**、`modal_windows.rs` 已达 **`457` 行**，必须按表 1-1 独立拆分模块：

| 模块路径 | 修改形式与行数预算 | 核心职责边界 |
| :--- | :---: | :--- |
| `crates/me-editor/src/build_settings_panel.rs` | 新增，`<= 420` 行 | 承载共享有序场景清单组件（增删、勾选、拖拽／快捷键重排、启动项横幅、预检诊断抽屉、一键重绑／补 `.meta`）、`SceneListHistory` 撤销栈及三档窄窗布局。 |
| `crates/me-editor/src/play_scene_switch.rs` | 新增，`<= 420` 行 | 驱动 Editor `Play` 模式帧边界两阶段原子换场、失败保留与结构化控制台日志、Hierarchy 运行态切场横幅，以及 `Stop` 跨场景还原 `edit_snapshot`。 |
| `crates/me-editor/src/headless_scene_list.rs` | 新增，`<= 420` 行 | 实现 `--nographics --verify-project-scene-list <dir>` 全套清单编辑、撤销、旧工程零写盘、预检定位与跨场景 `Play/Stop` 自动化核验。 |
| `crates/me-editor/src/modal_windows.rs` | 抽离瘦身，`<= 360` 行 | 将原静态 `build_build_settings`（L258–389）替换为 `build_settings_panel::build`；在 `Project Settings` 左栏新增 `SettingsCat_Scenes`（`"Scenes & Startup"`）嵌入同源清单视图。 |
| `crates/me-editor/src/{context_menus.rs, menus.rs, keyboard.rs, controls.rs}` | 薄接入，各增量 `<= 15` 行 | 在 `.mscene.ron` 右键菜单注册 `"ProjCtx_AddSceneToBuild"`，在模态焦点环内路由键盘导航与清单 `Ctrl+Z / Ctrl+Y / Ctrl+S`（`controls.rs` 净行数保持 `<= 0`）。 |

### 1.2 跨面板统一语义色板与自绘三条铁律

| 状态类别 | 颜色令牌 / Hex | 视觉微章与适用元素 |
| :--- | :--- | :--- |
| **默认启动项（`Build Index == 0`）** | `pk::OK` (`#2FBF71`) · 底 `#193226` | 行尾 **`[★ Startup · 0]`** 胶囊、顶部 `StartupBanner`、`Project` 面板场景行 `★0` 角标 |
| **普通已启用场景（`Build Index 1..K-1`）** | `pk::PINK` (`#F0507A`) / `pk::HI` | 勾选态复选框、行尾等宽索引胶囊 **`[ #1 ]`**、拖拽插入线 `pk::INFO` (`#5AA9FF`) |
| **已禁用场景（`enabled == false`）** | `pk::MUTED` (`#8B8B8B`) / `pk::DIM` | 行路径变暗、行尾显示 **`[ — Excluded ]`**（打包剔除且运行期不可按索引或短名切入） |
| **自动重定位／旧工程隐式派生／短名重名警告** | `pk::WARN` (`#F5A524`) · 底 `#332614` | `[↻ Relocated]`、`[Legacy Implicit]`、`[⚠ Dup Name 'Boss']`、禁用项缺失非阻断提示 |
| **阻断级预检错误／无启动项／运行态切场失败** | `pk::ERR` (`#F04D58`) · 底 `#36181D` | `NoEnabledStartupScene` 顶栏红幅、启用项缺失／损坏／GUID 冲突红框、禁用 `[Build Player]` |

1. **装饰子节点 `"::"` 命中冒泡铁律**：所有场景行 `BuildSceneRow_{i}`、复选框 `Chk_BuildScene_{i}`、上移／下移／移除按钮及诊断条目内部的图标、路径与索引子节点名称必须包含 `"::"`（如 `"BuildSceneRow_0::path"`、`"Btn_BuildRelink_1::lbl"`），保证点击零死区冒泡。
2. **细几何体显式 `corner_radius: 0.0` 铁律**：所有宽度或高度 `<= 4.0 px` 的节点（含拖拽重排 `2.0 px` 水平插入线 `BuildSceneDrag::line`、诊断行左侧 `3.0 px` 严重度色条及 `1.0 px` 分隔线）必须显式设置 `corner_radius: 0.0`，防止 `SDF_UI_WGSL` 圆角裁切。
3. **只读打开零写盘铁律**：打开 `scenes: None` 历史工程、弹出 `Build Settings` 检视、触发外部移动内存重定位或执行 `Play / Stop`，**严禁改写磁盘 `meproject.ron` 的任何字节（SHA-256 恒不变）**；仅用户显式点击 **`[Save Manifest]`（或 `Ctrl+S` / 确认 `Save & Build`）** 时才经 `me_project::atomic_ron` 原子落盘。

---

## 2. 场景清单增删、启用、重排与独立撤销保存工作流

### 2.1 `Build Settings` 标准布局示意（`mw = 620 px`）

```text
+--------------------------------------------------------------------------------+
| [📦] Build Settings · 双场景冒险工程 [Manifest *]                        [✕]   | <-- ModalHeader + 脏标
+--------------------------------------------------------------------------------+
| ★ Startup Scene [Index 0]: assets/scenes/Outpost.mscene.ron  [▶ Play Idx 0]   | <-- StartupBanner (pk::OK)
| SCENES IN BUILD (2 enabled · 1 excluded)     [+ Add Open] [+ Add Asset…] [↶][↷]| <-- BuildScenesToolbar
| +----------------------------------------------------------------------------+ |
| | ≡ [✓] 🔥 assets/scenes/Outpost.mscene.ron          [Open] [★ Startup · 0] [✕]| <-- BuildSceneRow_0
| | ≡ [ ] 🔥 assets/scenes/DraftSandbox.mscene.ron            [ — Excluded ]  [✕]| <-- BuildSceneRow_1 (enabled=false)
| | ≡ [✓] 🔥 assets/scenes/Sanctum.mscene.ron                 [     #1     ]  [✕]| <-- BuildSceneRow_2 (Build Index=1)
| +----------------------------------------------------------------------------+ |
| ┌─ ✓ Build Preflight Ready ──────────────────────────────────────────────────┐ | <-- BuildPreflightDrawer
| │ 2 enabled scenes verified · 'DraftSandbox' excluded from bundle.           │ |
| └────────────────────────────────────────────────────────────────────────────┘ |
| PLATFORM: [🖥 Windows x64 (Active)] [🌐 WebWasm] [🎮 Android APK]  [✓] Dev     |
| [Revert]  [💾 Save Manifest (Ctrl+S)]               [Close]  [ Build Player ]  | <-- BuildFoot
+--------------------------------------------------------------------------------+
```

### 2.2 四路添加、防重复去重、启用切换、拖拽重排与安全移除规则

| 操作维度 | 入口与固定 Widget ID | 精确交互反馈与数据不变量 |
| :--- | :--- | :--- |
| **1. 添加场景**（去重防呆） | • `[+ Add Open Scene]` (`Btn_BuildAddOpenScene`)<br/>• `[+ Add Asset…]` (`Btn_BuildAddScenePicker`)<br/>• 从 `Project` 拖入 `.mscene.ron` 或右键 `ProjCtx_AddSceneToBuild` | • 当前打开场景未保存（无磁盘路径与 `.meta`）时，`Add Open` 提示先保存场景；已存在于清单时按钮置灰显示 `"In List (#idx)"`。<br/>• 若拖入或选择已存在的 `AssetGuid`／同一物理文件（`DuplicateSceneGuid`），**拒绝重复插入（`0` Undo）**，自动滚动并以 `pk::WARN` 闪烁既有行 `200 ms`。<br/>• 合法新项默认以 `enabled: true` 追加至末尾，立即分配 `Build Index = K`。 |
| **2. 启用／禁用切换** | 行首复选框 `Chk_BuildScene_{i}` 或键盘 `Space` | • 取消勾选仅将 `enabled` 置为 `false`，**保留原行位置不变**，右侧索引实时变为 `— Excluded`，后续启用项自动前移重编连续索引 `0..K-1`。<br/>• 若取消勾选了原 `Index 0` 行，下方首个 `enabled == true` 的行**当帧自动晋升为 `[★ Startup · 0]`** 并同步刷新顶部 `StartupBanner`。 |
| **3. 拖拽与按钮重排** | 左端抓手 `BuildSceneRow_{i}::grip` 拖拽、行内/工具栏 `[↑]/[↓]`（`Btn_BuildMoveUp / Down`）或 `Alt+ArrowUp/Down` | • 拖拽越过 `5.0 px` 阈值后，按目标行上下 `50%` 热区在顶层 `ModalDragOverlay` 绘制 `2.0 px` 蓝线 `BuildSceneDrag::line`（`corner_radius: 0.0`）+ 左端 `6×6 px` 圆点 + 预计索引气泡（如 `"Move 'Sanctum' to Row 0 → Becomes Startup [Index 0]"`）。<br/>• 松手后重算连续 `Build Index 0..K-1`；拖拽中途按 `Escape` 零改动取消。 |
| **4. 从清单移除** | 行尾 `[✕]` (`Btn_BuildRemove_{i}`) 或键盘 `Delete / Backspace` | • 仅从清单草稿中移除该 `ProjectSceneEntry` 并重算后续 `Build Index`，**绝不删除磁盘上的 `.mscene.ron` 或 `.meta` 资产文件**。 |

### 2.3 清单级 `SceneListHistory` 撤销重做与原子保存契约

1. **与场景 ECS 撤销栈严格解耦**：`Build Settings`（及 `Project Settings > Scenes`）维护独立的 `SceneListHistory { saved: Option<Vec<ProjectSceneEntry>>, current: Vec<ProjectSceneEntry>, undo: Vec<...>, redo: Vec<...> }`。当焦点位于该模态窗时，按 **`Ctrl+Z` / `Ctrl+Y`**（或点击工具栏 `Btn_BuildListUndo` / `Btn_BuildListRedo`）仅回退／重做场景清单的增删、勾选、重排与路径修复，绝不误撤销底层 2D/3D 场景中的实体操作。
2. **显式保存与未保存拦截**：
   - 当 `current != saved` 时，模态标题显示琥珀色 `Manifest *`，底部点亮 `[Revert]`（`Btn_BuildRevertManifest`）与 `[💾 Save Manifest]`（`Btn_BuildSaveManifest`，支持 `Ctrl+S`）。
   - 点击 `[Save Manifest]` 时：若存在 `Build Index 0` 条目，自动将 `manifest.startup_scene` 对齐为该条目规范化相对路径；随后调用 `me_project::atomic_ron` 原子写入 `meproject.ron` 并刷新 `saved` 快照。
   - 若清单含未保存草稿时用户点击 `[Build Player]`，自动先验证并原子保存清单再启动构建；若点击 `[Close]` 或按 `Escape`，在底部展开内联确认条 **`[Save & Close]` · `[Discard Draft]` · `[Cancel]`**，杜绝误丢配置。

---

## 3. 启动项提示、旧工程零写盘兼容、无启动项阻断与运行态换场恢复

### 3.1 旧工程首次打开（`scenes: None`）与显式保存演进

| 生命周期阶段 | 磁盘 `meproject.ron` 状态 | 界面呈现与交互行为 |
| :--- | :--- | :--- |
| **1. 首次只读打开旧工程** | `scenes` 字段缺省（`None`），**文件字节与 SHA-256 保持 100% 不变** | • `Project::scene_list` 在内存中按 `startup_scene`（含平铺布局 `assets/scenes/<f> -> scenes/<f>` 回退）派生单元素 `[Startup (Idx 0)]`。<br/>• `Build Settings` 顶栏显示柔和信息标 **`[Legacy Implicit List]`**（说明 `"Derived from startup_scene in memory; click Save Manifest to persist scenes[]"`），标题**不显示**脏标 `*`。<br/>• 若该历史场景缺少 `.meta` 侧车，编辑器与 Player 仍允许直接启动运行，并在行内显示琥珀提示 `SceneMetaMissing` + **`[Create .meta]`** 按钮。 |
| **2. 用户编辑并显式保存** | 写入 `scenes: Some([...])`，`schema_version` 保持 `1`，同步更新 `startup_scene` | • 若首次保存或点击 `[Build Player]` 时某启用场景尚无 `.meta`，内联提示一键生成配对 `schema_version: 2` `.meta` 后再原子写盘，确保入库清单 100% 具备稳定 `AssetGuid`。 |

### 3.2 无可用启动项（`NoEnabledStartupScene`）硬阻断反馈

当 `current` 清单为空，或全部条目均被取消勾选（`enabled == false`）时：
1. **顶部红色阻断横幅**：`StartupBanner` 切换为绯红告警态（边框 `pk::ERR` `#F04D58`，底色 `#36181D`）：
   **`⊗ NoEnabledStartupScene — At least one scene must be enabled to assign Build Index 0.`**
   右侧内嵌一键恢复按钮：若列表非空则显示 **`[Enable First Scene]`**（`Btn_BuildEnableFirst`，单步勾选第 0 行并计 `1` 笔 Undo）；若列表为空则显示 **`[+ Add Open Scene]`**。
2. **双端入口门控对齐**：
   - `Build Settings` 中 **`[Build Player]`（`RunBuildBtn`）与 `[▶ Play From Startup (Idx 0)]`（`Btn_PlayFromStartup`）立即置灰禁用**（注：工具栏主按钮 `[▶ Play]` 仍允许单测当前已打开的编辑场景，并在状态栏提示 `"Playing current open scene (no Build Index)"`）；
   - 若用户已将该空启用清单保存至磁盘，后续在无 `--scene` 参数下执行 `me-cli build`、`me-editor --project`、`me-player --project` 或从 `me-hub` 点击启动，均在预检阶段直接拦截（退出码 `3`，`LaunchReport { status: Failed, error_code: Some("NoEnabledStartupScene") }`），`0` 个半成品目录残留。

### 3.3 运行态两阶段换场失败恢复与 `Play -> 跨场景切换 -> Stop` 保护

```mermaid
stateDiagram-v2
    [*] --> EditingSceneA : 打开 Outpost.mscene.ron (含未保存改动 Scene * + Undo=1)
    EditingSceneA --> PlayingSceneA : 点击 [Play] (冻结 edit_snapshot 与 edit_transactions)
    PlayingSceneA --> Stage1Preflight : 脚本调用 me.scene.load / loadByIndex
    Stage1Preflight --> PlayingSceneA : 阶段一失败 (SceneNotFound / SceneDisabled / AmbiguousSceneName / Corrupt)
    note right of Stage1Preflight : 零副作用回退: Outpost 实体、this.clicks、物理、音频与贴图 100% 保持原状!
    Stage1Preflight --> PlayingSceneB : 阶段一全通过 -> 阶段二执行 onDestroy + 释放独有贴图 + 装配 Sanctum(F0)
    PlayingSceneB --> EditingSceneA : 点击 [Stop] (拆卸 Sanctum -> 还原 Outpost 快照 + Scene * + Undo=1)
```

1. **运行态活跃场景可视提示**：进入 `Play` 模式后，`Hierarchy` 面板顶栏下方常驻翠绿运行态场景条 `PlayRuntimeSceneBar`：**`▶ Runtime Scene: Outpost [Index 0 / 2]`**；当成功切换至 `Sanctum` 后，当帧实时更新为 **`▶ Runtime Scene: Sanctum [Index 1 / 2] · (Stop restores 'Outpost *')`**，彻底消除“切场后误以为编辑文档被覆盖”的困惑。
2. **运行态换场失败非破坏反馈**：当脚本请求缺失场景、禁用场景（`DraftSandbox`）、越界索引、同名歧义短名或损坏场景时：
   - 画面与交互**零闪烁、零中断**，原场景 `Outpost` 继续运行（如 `this.clicks` 保持原值继续递增）；
   - `Hierarchy` 运行态条右侧闪现 `3.0 s` 琥珀胶囊 `⚠ Switch Rejected: SceneDisabled ('DraftSandbox')`，同时向 `Console` 输出带定位动作的去重日志（点击日志右侧 `[Open Build Settings]` 直接打开清单定位对应禁用／重名行）。
3. **`Stop` 跨场景无损还原**：在 `Sanctum` 运行期间点击 `Stop`，完整销毁 `Sanctum` 实体并释放 `sanctum_crest.png` 独有贴图，精确恢复进入 `Play` 前冻结的 `Outpost` 编辑快照、未保存实体、`scene_dirty` 脏标、选中项与完整 ECS `TransactionLog` 历史栈。

---

## 4. GUID 自动重定位、缺失重绑与构建预检诊断定位

### 4.1 场景重命名／外部移动自动重定位与八类诊断定位矩阵

`BuildPreflightDrawer` 对当前清单实时执行增量静态校验（点击 `[Build Player]` 前再追加全量启用场景 RON 解码与 `validate_scene_for_restore` 深检）。点击抽屉内任意诊断项 `PreflightItem_{k}`，列表自动滚动使目标 `BuildSceneRow_{i}` 居中并闪烁高亮框：

| 诊断码 | 触发场景 | 行内微章与严重度（启用项 / 禁用项） | 行内一键修复动作与阻塞策略 |
| :--- | :--- | :--- | :--- |
| **`ScenePathRelocated`** | 外部移动／改名 `.mscene.ron` + `.meta`，按 `guid` 在工程根内唯一寻回新路径 | 琥珀提示 `[↻ Relocated]`（Info） | 内存自动指向新路径保证正常启动；点击 **`[Accept New Path]`**（或直接 `Save Manifest`）将新路径写入草稿（打开阶段零写盘）。 |
| **`SceneFileMissing`** | 路径不存在且全库 `guid` 扫描无匹配 | **启用：红框 Error `[! Missing]`**<br/>禁用：琥珀 Warning `[⚠ Missing (Excluded)]` | • **启用项阻断构建**；行尾提供 **`[Relocate…]` (`Btn_BuildRelink_{i}`)** 弹窗拾取工程内现有 `.mscene.ron` 原位重绑（保留行序与 `Build Index`），或点 `[✕]` 移除。<br/>• **禁用项不阻断构建**，仅提示已跳过。 |
| **`SceneMetaMissing`** /<br/>**`SceneGuidMismatch`** | 缺 `.meta`、`importer != Scene`，或磁盘 `.meta` GUID 与清单记录不一致 | **启用：红框 Error `[! Meta/GUID]`**<br/>禁用：琥珀 Warning | 启用项阻断构建；行内提供 **`[Sync .meta GUID]` (`Btn_BuildSyncMeta_{i}`)**，单步补齐侧车或将清单条目 GUID 与磁盘权威 `.meta` 对齐。 |
| **`DuplicateSceneShortName`** | 两条**已启用**场景位于不同子目录但短文件名相同（如 `w1/Boss` 与 `w2/Boss`） | 琥珀 Warning **`[⚠ Dup Name 'Boss']`** | **不阻断构建**；悬停与预检抽屉明确提示：`"Short name 'Boss' is ambiguous at runtime; call me.scene.load('assets/.../Boss') or loadByIndex(i)"`。 |
| **`DuplicateSceneGuid`** /<br/>**`StartupSceneOutOfSync`** | 手改 `meproject.ron` 注入重复 GUID，或 `startup_scene` 与 `Index 0` 不符 | `DuplicateGuid`：红框 Error<br/>`OutOfSync`：琥珀 Warning | 提供 **`[Deduplicate Rows]`**（保留首次出现行）与 **`[Sync Startup Path]`** 一键修复。 |
| **`InvalidRelativePath`** /<br/>**`PathOutsideRoot`** | 手改清单注入 `..`、盘符或越出工程根符号链接 | **启用与禁用均为红框 Error（安全红线）** | 无条件阻断构建与加载，提供 **`[Remove Unsafe Entry]`** 一键清除。 |
| **`SceneCorruptOrUnsupported`** | 启用场景 RON 语法错误、`InvalidTilemap`，或旧 `.mscene` JSON 用于 `Player` 构建 | **启用：红框 Error `[! Corrupt / Legacy]`**<br/>禁用：琥珀 Warning | `me-cli build` 与 `[Build Player]` 在写入 `StagingDir` 前拦截并保留旧输出目录完好；若为旧 `.mscene`，提供 **`[Open & Resave as .ron]`** 引导升级。 |

---

## 5. 全键盘操作流、三档窄窗适配与可复现走查清单

### 5.1 模态焦点陷阱与全键盘操作映射

打开 `Build Settings`（`Ctrl+Shift+B`）时，键盘焦点严格封闭在 `ModalDialog` 内循环，聚焦控件统一绘制 `1.5 px` `pk::PINK`（`#F0507A`）外描边：

| 按键组合 | 作用域 | 确定性执行动作 |
| :--- | :--- | :--- |
| `Tab` / `Shift + Tab` | `ModalDialog` 全局 | 按 `StartupBanner [Play Idx 0] -> 工具栏添加/撤销钮 -> BuildScenesBox 当前选中行 -> 预检修复钮 -> 平台卡 -> Dev 勾选 -> Save Manifest -> Build Player -> Close` 循环切换。 |
| `ArrowUp` / `ArrowDown` | 聚焦 `BuildScenesBox` | 上下移动当前高亮场景行 `selected_scene_row` 并自动滚入可视区（`Home / End` 跳首尾行）。 |
| **`Space`** | 聚焦 `BuildScenesBox` | 切换当前选中行的 `enabled` 复选框，当帧重算 `Build Index 0..K-1` 与 `StartupBanner`（`1` 笔清单 Undo）。 |
| **`Alt + ArrowUp / ArrowDown`** | 聚焦 `BuildScenesBox` | 将当前选中场景行上移／下移一行（触顶／触底为 `NOOP` `0` Undo），当帧重算 `Build Index`（`1` 笔清单 Undo）。 |
| `Delete` / `Backspace` | 聚焦 `BuildScenesBox` | 从清单草稿中移除当前选中行（不删磁盘文件，`1` 笔清单 Undo），焦点自动落于相邻行。 |
| `Enter` | 聚焦缺失／诊断行或按钮 | 若当前行含唯一修复动作（如 `Relocate…` / `Sync .meta GUID`）则直接触发该修复，否则激活当前聚焦按钮。 |
| `Ctrl + Z` / `Ctrl + Y` | `ModalDialog` 全局 | 撤销／重做 `SceneListHistory` 中的清单编辑（完全隔离底层场景 `TransactionLog`）。 |
| `Ctrl + S` | `ModalDialog` 全局 | 立即执行 `Save Manifest` 原子写盘并清除 `Manifest *` 脏标。 |
| `Escape` | `ModalDialog` 全局 | 若正在拖拽重排或打开添加弹窗则先取消子状态；若无未保存草稿则关闭模态窗；若有未保存草稿则聚焦底部 `[Save & Close] \| [Discard]` 确认条。 |

### 5.2 三档窄窗自适应布局（覆盖 `880 × 640` 最小窗口与高分屏）

`ModalDialog` 逻辑尺寸按 `mw = 620.min(win_w - 40).max(320)`、`mh = 460.min(win_h - 60).max(260)` 自适应，确保全档位 `overflow_x == 0 px` 且列表区具备独立垂直滚轮 `BuildScenesScroll`：

| 断点档位 | 标准档（`mw >= 560 px, mh >= 420 px`） | 紧凑档（`420 <= mw < 560 px` 或 `880×640` 最小窗） | 极限窄高档（`320 <= mw < 420 px` 或 `mh < 360 px`） |
| :--- | :--- | :--- | :--- |
| **顶栏与工具栏** | `StartupBanner` 单行完整路径；工具栏显示 `+ Add Open Scene` · `+ Add Asset…` · `Undo / Redo` | `StartupBanner` 路径采用中段省略保留 `<dir>/<Stem>.mscene.ron`；按钮精简为 `+Open` · `+Asset…` · `[↶][↷]` | `StartupBanner` 拆为紧凑双行；工具栏图标化，保证触控高 `>= 24 px` |
| **场景行 `BuildSceneRow_{i}`** | 完整显示 `assets/scenes/Outpost.mscene.ron` + `[★ Startup · 0]` + `[↑][↓][✕]` | 路径 `ellipsis_mid(26)` 强制完整保留场景短名与后缀；微章缩写为 **`[★ 0]`** / **`[—]`**，隐去行内 `[↑][↓]`（保留拖拽与 `Alt+Up/Down`） | 路径优先显示 `<Stem>.mscene.ron`（悬停 Tooltip 显示全路径与 GUID 前 8 位），微章 `[★0]` 宽 `36 px` 零裁切 |
| **平台选择与底部栏** | 3 张 `64 px` 图标平台卡横排 + 单行底部动作栏 | 3 张平台卡压紧至 `44 px` 横排；底部 `[Revert][Save]` 居左、`[Close][Build]` 居右 | 平台卡自动折叠为 **`26 px` 水平分段条 `[Win64 \| Web \| APK]`**，将宝贵纵向高度优先让给 `BuildScenesScroll`（保底可视 `>= 4` 行）与预检抽屉 |

### 5.3 双端全链路可复现验收走查清单（`PSL-01 ~ PSL-10`，对齐 `C1 ~ C6`）

> [!IMPORTANT]
> 所有验证沙箱工程副本、构建输出包、离屏抓图与日志统一写入 `tmp/docs-artifacts/testing-batches/project-scene-list/`，严禁写入 `docs/`，验证后严禁留存临时 `target/` 或 `.pdb` 符号文件。

| 走查编号 | 对应主题与沙箱输入 | 具体 UI／CLI 可复现操作步骤 | 预期界面反馈与双端状态／像素必过判据 |
| :--- | :--- | :--- | :--- |
| **`PSL-01`**<br/>入口同源、增删防重与清单级撤销 | `assets/project-scene-list/` 沙箱副本 | 1. 按 `Ctrl+Shift+B` 打开 `Build Settings`，再切 `Edit > Project Settings > Scenes & Startup` 核对同源展示。<br/>2. 点击 `[+ Add Open Scene]` 测试已存在去重；移除 `Sanctum` 后按 `Ctrl+Z -> Ctrl+Y -> Ctrl+Z`。<br/>3. 验证底层场景 `TransactionLog` 步数。 | • 两入口状态完全同步；重复添加不增行，闪烁既有行（`0` 清单 Undo）。<br/>• 移除仅改草稿不删磁盘 `.mscene.ron`；`Ctrl+Z` 精准恢复 `Sanctum` 及 `Index 1`，底层场景 ECS `undo_len` 全程零变化。 |
| **`PSL-02`**<br/>勾选、重排、启动项晋升与保存同步 | 三场景清单（`Outpost(0)`、`DraftSandbox(Off)`、`Sanctum(1)`） | 1. 取消勾选 `Outpost`，观察 `Sanctum` 索引变化后恢复。<br/>2. 用拖拽（或聚焦列表按 `Alt+ArrowUp`）将 `Sanctum` 移至首行，按 `Ctrl+S` 保存清单。<br/>3. 不传 `--scene` 分别后台启动 Editor 与 Player（`320×180`）。 | • 取消 `Outpost` 当帧 `Sanctum` 自动晋升为 `[★ Startup · 0]`；移至首行保存后 `meproject.ron` 的 `startup_scene` 自动同步为 `"assets/scenes/Sanctum.mscene.ron"`。<br/>• 双端 `--hub-result` 均回报 `Ready` 且进入绯红 `Sanctum` 首帧。 |
| **`PSL-03`**<br/>旧工程首次只读打开与显式保存 | 移除 `meproject.ron` 中 `scenes` 字段的旧工程副本（含平铺样例） | 1. 记录 `meproject.ron` 初始 SHA-256；打开 Editor 并弹出 `Build Settings` 检视，再直接关闭。<br/>2. 重新打开 `Build Settings` 点击 `[Save Manifest]`。 | • 步骤 1 后 `meproject.ron` **SHA-256 逐位不变**，界面显示 `[Legacy Implicit List]` 且 `Index 0` 正常可用。<br/>• 步骤 2 显式保存后原子写入 `scenes: Some([...])` 且 `schema_version == 1`。 |
| **`PSL-04`**<br/>`NoEnabledStartupScene` 阻断与一键恢复 | 将全部场景取消勾选（及清空列表） | 1. 取消勾选全部条目，检查顶栏与按钮门控。<br/>2. 保存该全禁用清单后运行 `me-cli build` 与无 `--scene` 的 Player 启动。<br/>3. 点击横幅 `[Enable First Scene]` 并保存。 | • 全部禁用时顶栏亮红幅 `NoEnabledStartupScene`，`[Build Player]` 与 `[▶ Play Idx 0]` 置灰禁用；CLI 构建与无 `--scene` 启动均以退出码 `3` 阻断且零半成品目录。<br/>• 点击 `[Enable First Scene]` 立即恢复 `Index 0` 并解除阻断。 |
| **`PSL-05`**<br/>GUID 自动重定位与缺失文件原位重绑 | 移动／删除场景文件副本 | 1. 在外部将 `Sanctum.mscene.ron` + `.meta` 移入 `assets/scenes/sub/` 后重开 `Build Settings`。<br/>2. 彻底移走某启用场景文件触发 `SceneFileMissing`（再将其取消勾选对比禁用态），随后点击 `[Relocate…]` 重绑。 | • 步骤 1 内存按 `guid` 自动寻回并标 `[↻ Relocated]`（磁盘 `meproject.ron` 未被静默改写）。<br/>• 步骤 2 启用态缺失标红阻断构建，改为禁用态后降为琥珀警告且放行其余启用项构建；点击 `[Relocate…]` 原位恢复路径与 `Build Index`。 |
| **`PSL-06`**<br/>构建预检定位（损坏 RON、重名短名、剔除禁用项） | 注入 `BrokenCorrupt`、双目录同名 `"Boss"` 及禁用 `DraftSandbox` | 1. 启用损坏场景点 `[Build Player]` / `me-cli build`，点击预检抽屉报错项。<br/>2. 配置 `w1/Boss` 与 `w2/Boss` 均启用。<br/>3. 恢复正常三场景清单执行 `me-cli build`。 | • 损坏启用项阻断构建且不污染原输出目录，点击报错自动滚动高亮故障行。<br/>• 双 `"Boss"` 显示琥珀 `DuplicateSceneShortName` 警告，运行期 `me.scene.load("Boss")` 确定性返回 `AmbiguousSceneName`。<br/>• 正常构建产物 `build-manifest.ron` 仅含 `Outpost(0)` 与 `Sanctum(1)`，输出包内**物理不存在** `DraftSandbox.mscene.ron`。 |
| **`PSL-07`**<br/>运行态换场失败 100% 保留当前场景 | `Outpost.mscene.ron`（Editor Play & `me-player`） | 1. 点击 `BtnIncrement (60,140)` 使 `Clicks == 1`。<br/>2. 依次点击 `BtnFailMissing (130,140)` 与 `BtnFailDisabled (200,140)`。<br/>3. 再次点击 `BtnIncrement (60,140)`。 | • 两次非法切场后 `me.scene.lastError().code` 精确为 `"SceneNotFound"` 与 `"SceneDisabled"`，Console 输出带跳转入口的结构化告警。<br/>• `Outpost` 未触发 `onDestroy`，第 3 步点击后 **`Clicks` 连续变为 `2`**，物理／UI／贴图状态零丢失。 |
| **`PSL-08`**<br/>成功换场、GPU 贴图释放与往返闭环 | `Outpost (Idx 0)` $\leftrightarrow$ `Sanctum (Idx 1)` | 接续 `PSL-07`：点击 `BtnGoSanctum (270,140)` 切往 `Index 1`，推进 2 帧抓图并读纹理统计；再点 `BtnReturnOutpost (160,140)` 切回 `Index 0`。 | • 切入 `Sanctum` 后 `Outpost.onDestroy` 精确执行 `1` 次，画面变为绯红纹章，**驻留 Sprite 纹理数精确为 `1`（`outpost_emblem.png` 已释放）**。<br/>• 切回 `Outpost` 后 `sanctum_crest.png` 释放，`Clicks` 重置为 `0`，多次往返零泄漏。 |
| **`PSL-09`**<br/>Editor `Play` 跨场景切换后 `Stop` 还原 | Editor 打开 `Outpost` | 1. 在 `Outpost` 新建 1 个未保存实体（`Scene *`，ECS `undo_len == 1`）。<br/>2. 点击 `Play` -> 切入 `Sanctum`（核对 Hierarchy 翠绿运行态条）-> 点击 `Stop`。 | • `Play` 切场期间磁盘文件零改动；`Stop` 后拆卸 `Sanctum`，100% 还原 `Outpost` 编辑快照、未保存实体、`scene_dirty == true` 与 ECS `undo_len == 1`。 |
| **`PSL-10`**<br/>全键盘闭环与 `880 × 640` 窄窗几何 | `880 × 640` 最小窗口 | 将编辑器窗口缩至 `880 × 640`，用纯键盘 `Ctrl+Shift+B -> Tab -> ArrowDown -> Space -> Alt+ArrowUp -> Ctrl+S -> Esc` 走完全流程。 | • 窄高下平台区自动折叠紧凑条，列表可滚且场景短名与索引微章零裁切（`overflow_x == 0 px`），`1.5 px` 焦点环全程清晰可见。 |
