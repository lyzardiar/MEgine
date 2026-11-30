# Canvas 字符串表编辑、文本词条绑定与多语种实时预览 UE 规格书

- **文档路径**：`docs/designs/canvas-localization-ue.md`
- **关联任务**：`task_abe0fcf0`
- **状态**：Approved UE Specification（供程序实现、无头自检与实现后界面走查执行）
- **权威上游规格**：[canvas-localization.md](canvas-localization.md)（`task_4e5ba4cb`，提交 `e0ec4cf`） · [canvas-font-assets.md](canvas-font-assets.md) · [canvas-content-fit.md](canvas-content-fit.md) · [canvas-standard-controls.md](canvas-standard-controls.md)
- **同系界面基线**：[canvas-font-assets-ue.md](canvas-font-assets-ue.md) · [canvas-content-fit-ue.md](canvas-content-fit-ue.md) · [canvas-standard-controls-ue.md](canvas-standard-controls-ue.md)
- **源码衔接锚点**：`crates/me-editor/src/{inspector_panel.rs, inspector_2d.rs, inspector_2d_actions.rs, inspector_canvas_controls.rs, inspector_standard_controls.rs, canvas_content_fit_ui.rs, viewport_tabs.rs, modal_windows.rs, project_panel.rs, panels.rs, theme_ext.rs}` · `crates/me-ui/src/{icons.rs, text.rs}` · `scripts/check-arch.py`
- **写作准则**：ASD-STE100（主动语态、单一职责短句、术语一致、定量零歧义）

---

## 0. 视觉令牌、模块切分与三条自绘防坑铁律

### 0.1 跨面板统一视觉令牌表

全编辑器（`Project` 资产面板、`StringTable` 检视器、`Project Settings > Localization`、`UiText / UiDropdown / UiInputField` 检视器及 `Scene / Game` 视口顶栏）统一采用以下语义令牌：

| 语义角色 | 图标 / 色值令牌 | Hex / RGBA | 统一使用范围 |
| :--- | :--- | :--- | :--- |
| **本地化资产与语言图标** | `ic::GLOBE` (`'\u{e0eb}'`) + `pk::IC_CANVAS` | `#38BDF8`（青蓝） | `.loctable.ron` 图标与 `"LOC"` 角标、词条绑定左侧 `3.0 px` 竖条、编辑态 `Preview Locale` 激活描边 |
| **L1 激活语种精确命中** | `pk::OK` | `#2FBF71`（底 `#162C22`） | `L1 Exact Match` 溯源徽章、合法占位符校验通过提示、全语种已译徽标 |
| **L2–L4 语言链回退命中** | `pk::INFO` | `#5AA9FF`（底 `#162436`） | `L2 Fallback Chain`、`L3 Parent Tag`、`L4 Default Locale` 溯源胶囊与回退路径高亮 |
| **缺参／未译槽／草稿未存** | `pk::WARN` | `#F5A524`（底 `#2A2115`） | `Missing Param {name}` 待补行、Hierarchy `!Param` 微章、空译文提示、`● Unapplied` 徽章 |
| **缺键／缺表／语法错误** | `pk::ERR` | `#F04D58`（底 `#2A1619`） | `L5 [!<key>]` 缺键红卡、Hierarchy `!Loc` 微章、`MalformedPlaceholderSyntax` 描红、环路阻断 |
| **运行态语言与主焦点色** | `pk::PINK` | `#F0507A` | `[Apply]` 主按钮、`Play` 期顶栏 `"▶ Locale"` 徽章、全编辑器统一 `1.5 px` 键盘焦点框 |

### 0.2 架构模块切分与 `<= 600` 行门禁表

当前 `controls.rs` 已触及 `1000` 行硬上限，`panels.rs`、`project_panel.rs`、`inspector_2d.rs`、`viewport_tabs.rs` 均接近或处于 `check-arch.py` 的 `600` 行门禁区间。实现阶段**严禁向 `controls.rs` 净增代码行**，将编辑器本地化界面拆分为五个高内聚独立子模块：

| 模块路径 | 行数预算 | 核心职责与隔离边界 |
| :--- | :---: | :--- |
| `crates/me-editor/src/localization_settings_ui.rs`（新增） | `<= 340` 行 | 承载 `Project Settings > Localization`（`SettingsCat_Localization`）：四态持久化徽章、`default_locale`、`supported_locales` 规范化增删调序、`StartupLocalePolicy`、`fallback_chains` 无环校验、全局 `tables` 列表及独立 64 步配置撤销栈。 |
| `crates/me-editor/src/localization_table_ui.rs`（新增） | `<= 380` 行 | 承载 `*.loctable.ron` 检视器（`StringTableDraft`）：`Revert / Apply` 草稿保护、搜索过滤、新增词条（单调 `entry_id`）、改可读 `key` 保绑定、多语种译文编辑、`{param}` EBNF 实时校验及 `200 px` 窄栏卡片布局。 |
| `crates/me-editor/src/localization_ui.rs`（新增） | `<= 380` 行 | 承载 `Fold_UiText` 本地化绑定区、命名参数编辑器、五级瀑布溯源卡 `UiTextLocTraceCard`、`EntryKeyPickerPopover`、`UiDropdown` 选项词条槽、`UiInputField` 占位符跳转卡及 `Scene / Game` 顶栏 `LocalePreview` 下拉框。 |
| `crates/me-editor/src/localization_actions.rs`（新增） | `<= 360` 行 | 处理 `Menu_CreateStringTable`、`F2` 双后缀重命名守卫、场景绑定单笔 `TransactionLog` 提交、一键建词条／补缺参／跳词条行、运行态／预览态语言切换与 `.loctable.ron` 热重导入联动。 |
| `crates/me-editor/src/headless_localization.rs`（新增） | `<= 420` 行 | 实现 `me-editor --nographics --verify-localization <dir>`，执行 `LC-01 ~ LC-08` 全链路定量断言与 `UE-LC-01 ~ UE-LC-06` 编辑器窄栏、撤销、脏标隔离自检。 |
| 既有宿主文件薄委托 | 各净增 `<= 8` 行 | `inspector_panel.rs`、`inspector_2d.rs`、`inspector_standard_controls.rs`、`canvas_content_fit_ui.rs`、`viewport_tabs.rs`、`modal_windows.rs`、`project_panel.rs`、`panels.rs`、`theme_ext.rs` 单行委托接入。 |

### 0.3 三条跨面板强制自绘与状态隔离铁律

1. **装饰子节点 `"::"` 命中冒泡铁律**：凡按钮、拾取槽、回退胶囊、参数行、下拉项与诊断卡内部的纯展示文本、图标、左侧色条及状态角标，其 `UiNode.name` **必须包含 `"::"`**（如 `"GameLocalePreviewBtn::lbl"`、`"Pick_UiTextLocKey::id"`、`"LocTableApplyBtn::lbl"`），确保点击事件 `100%` 冒泡至父交互节点，杜绝点击死区。
2. **`<= 4.0 px` 细条显式 `corner_radius: 0.0` 铁律**：所有宽度或高度 `<= 4.0 px` 的 `UiTree` 节点——包含 `1.0 px` 列表／菜单分隔线、`2.0 px` 诊断卡左边缘 `::AccentBar`、`3.0 px` 词条绑定覆写竖条 `::BindBar` 及 `4.0 px` 紧凑滚动条轨道／滑块——**必须显式设置 `corner_radius: 0.0`**，严防 `SDF_UI_WGSL` 圆角裁丢细片元。
3. **作者字面量零覆写与场景脏标隔离铁律**：切换视口 `Preview Locale`、编辑并 `Apply` 字符串表 `*.loctable.ron`、修改 `ProjectSettings/LocalizationSettings.ron` 或运行期调用 `Localization.setLocale`，仅更新派生缓存 `ResolvedCanvasTexts` 与布局帧，**严禁改写 `UiText.text` 作者字面量、严禁置位 `EditorState.scene_dirty`、严禁向场景 `TransactionLog` 压入伪记录**。

---

## 1. 三类语言的生效范围、优先级与保存隔离契约

编辑器严格区分**项目默认语言**、**临时预览语言**与**运行态语言**三层状态，彻底杜绝预览切语言污染场景文件或运行态改语言篡改工程配置。

### 1.1 三层语言作用域与持久化对照矩阵

```mermaid
flowchart TD
    P["1. 项目默认语言 (default_locale)\nProjectSettings/LocalizationSettings.ron"]
    V["2. 临时预览语言 (EditorState.preview_locale)\nOption<String> · 纯内存瞬态"]
    R["3. 运行态语言 (LocalizationRuntime.active_locale)\nPlay 会话 / 独立 me-player"]
    U["用户语言偏好存档\nSave/localization_user.ron"]

    P -->|"preview_locale == None 时跟随"| V
    P -->|"L4 终极译文回退兜底"| V
    P -->|"L4 终极译文回退兜底"| R
    P -->|"StartupLocalePolicy::DefaultLocale"| R
    U -->|"SavedUserPreferenceOrDefault"| R
    V -->|"!is_playing 驱动 Scene(0) + Game(2) + Inspector"| EOut["编辑态 ResolvedCanvasTexts\n(0 写盘 · scene_dirty 不变)"]
    R -->|"is_playing 接管 Game(2) + Scene(0) / Player(1)"| ROut["运行态 ResolvedCanvasTexts\n(Stop 当帧销毁并还原编辑态)"]
```

| 维度 | 1. 项目默认语言（Project Default Locale） | 2. 临时预览语言（Temporary Preview Locale） | 3. 运行态语言（Runtime Active Locale） |
| :--- | :--- | :--- | :--- |
| **权威状态字段** | `ProjectLocalizationSettings.default_locale`（默认 `"en-US"`） | `EditorToolState.preview_locale: Option<String>`（默认 `None` = 跟随默认语言） | `LocalizationRuntime.active_locale: String` |
| **用户操作入口** | `Edit > Project Settings... > Localization` 中的 `Drop_ProjLocDefault` | `Game` 顶栏 `GameLocalePreviewBtn`、`Scene 2D` 面包屑 `SceneLocalePreviewBtn` 及 `[‹][›]` 轮切钮 | `Enter Play` 初始化；运行期由脚本 `Localization.setLocale(tag)` 或 `GameLocalePreviewBtn`（运行态调试模式）切换 |
| **生效面板与视口** | ① 全工程所有词条求解的 **L4 兜底语言**；<br/>② `preview_locale == None` 时驱动编辑态视口；<br/>③ `DefaultLocale` 策略下的 `Play` / `Player` 初始语言 | **仅在 `!state.is_playing` 编辑态生效**：同步驱动 `Scene`（`view_id = 0`）、`Game`（`view_id = 2`）及 Inspector 溯源／度量预览 | **仅在 `state.is_playing` 或独立 `me-player` 生效**：接管运行态渲染与布局；`Play` 期间挂起编辑态 `preview_locale` |
| **磁盘保存行为** | 仅在 `Project Settings > Localization` 内显式编辑时原子写入 `ProjectSettings/LocalizationSettings.ron`；**打开无该文件的旧工程保持 `0` 字节写盘** | **零磁盘写入（Zero Disk Write）**。切换预览语言不写任何 `.ron` 文件；执行 `Save Scene` 时**绝不写入 `.mscene.ron`** | **严禁写回 `ProjectSettings/`、`*.loctable.ron` 或 `.mscene.ron`**；仅在配置允许保存用户偏好时写入沙箱 `Save/localization_user.ron` |
| **`scene_dirty` 与 `Undo` 影响** | 不置脏 `scene_dirty`；写入独立 64 步工程配置撤销栈（与场景撤销栈物理隔离） | **`scene_dirty` 100% 保持切换前原值**（未脏仍为 `false`，已脏仍为 `true`）；场景 `TransactionLog` **`0` 入栈** | `Enter Play -> setLocale(...) -> Stop` 后，100% 恢复进入 `Play` 前的 `preview_locale`、`scene_dirty`、场景撤销栈与作者组件值 |

---

## 2. `Project Settings > Localization` 与字符串表（`*.loctable.ron`）编辑规范

### 2.1 `Project Settings > Localization`（`SettingsCat_Localization`）

在 [modal_windows.rs](../../crates/me-editor/src/modal_windows.rs) 左侧导航新增 `SettingsCat_Localization`（图标 `ic::GLOBE`，标签 `"Localization"`），读写 `ProjectSettings/LocalizationSettings.ron`：

1. **四态持久化徽章（`ProjLocStateBadge`，对齐旧工程零磁盘污染铁律）**：
   - **状态 A `Legacy Default (Unsaved)`（`pk::INFO`）**：磁盘无 `LocalizationSettings.ron`，内存合成只读默认实例（`default_locale = "en-US"`, `supported_locales = ["en-US"]`, `tables = []`）。纯打开浏览、滚动、`Tab` 切焦或按 `Esc` 关窗**严格保持 `0` 字节写盘**；仅当用户首次增改语言／注册表或点击 `ProjLocInitBtn ("Initialize Localization Settings")` 时才原子创建文件并转入状态 B。在状态 A 首次创建文件后按面板 `ProjLocUndoBtn`，精确删除新建文件退回状态 A。
   - **状态 B `Configured · Saved`（`pk::OK`）**：配置合法且已原子落盘。
   - **状态 C `Fallback Cycle Blocked`（`pk::ERR`）**：编辑回退链出现有向环（如 `zh-TW -> zh-HK -> zh-TW`），实时描红阻断写盘并高亮环路边。
   - **状态 D `Config Error (Quarantined)`（`pk::ERR`）**：磁盘 RON 语法损坏或 `schema_version > 1`，锁定常规写控件保护现场，展示错误行列号并提供 `ProjLocReloadDiskBtn` 与 `ProjLocResetDefaultBtn`。
2. **核心分区控件与校验规则**：
   - **语言列表与默认语言**：`Drop_ProjLocDefault ("Default Locale")` 仅允许从 `supported_locales` 中选择。新增语言输入框 `Input_ProjLocAddTag` 实时预览 `normalize_locale_tag` 结果（如输入 `"zh_cn"` 下方实时提示 `"Normalized BCP-47: zh-CN"`），按 `Enter` 或点 `Btn_ProjLocAddLocale ("[+ Add]")` 去重追加；非法标签（如 `"english_123"`、空串）描红显示 `InvalidLocaleTag` 并禁用添加。当前被选为 `default_locale` 的语种行禁用 `[✕]` 删除钮（Tooltip：`"Switch Default Locale before removing this locale"`）。
   - **启动策略（`Drop_ProjLocStartupPolicy`）**：切换 `Default Locale (Deterministic)` 与 `Saved User Preference Or Default`；右侧附调试按钮 `Btn_ProjLocClearUserSave ("Clear Save/localization_user.ron")`（文件存在时激活，点击删除沙箱偏好以便复验初始态）。
   - **显式回退链（`ProjLocFallbackSection`）**：按激活语种配置有序候选链（如 `zh-TW`: `[zh-HK] -> [zh-CN]`），支持 `Btn_ProjLocChainAdd_<loc>`、`[←][→]` 调序与 `[✕]` 移除；下方只读提示 `"Implicit BCP-47 parent stripping (e.g. zh-Hant-TW → zh-Hant → zh) and Default Locale run automatically after explicit chains."`。
   - **全局字符串表注册顺序（`ProjLocTablesList`）**：展示 `tables: Vec<StringTableRef>`，支持从 `Project` 拖入 `.loctable.ron`、`Btn_ProjLocTableAdd`、`Btn_ProjLocTableUp_<i> / Down_<i>`（决定 `table: None` 时的跨表命中优先级）、`Btn_ProjLocTablePing_<i> ([Locate])` 与 `Btn_ProjLocTableRemove_<i> ([✕])`。缺失文件的槽位标红 `"Missing (<path> · GUID preserved)"`，外部放回文件当帧自愈。`Play` 期间整页置顶显示只读锁定横幅（仅 `[Locate]` 可点）。

### 2.2 字符串表资产创建、识别与 `StringTableInspector`（`*.loctable.ron`）

#### 2.2.1 Project 面板创建、筛选与 `F2` 双后缀守卫

1. **资产识别与菜单入口**：`*.loctable.ron` 映射为 `ImporterKind::StringTable`（强制配对非空 `.loctable.ron.meta`）。Project 网格／列表绘 `ic::GLOBE`（`pk::IC_CANVAS`）并叠加 `"LOC"` 角标；`ProjTypeFilterBtn` 新增 `ProjType_Localization ("Localization")`。
2. **新建入口（`Menu_CreateStringTable`）**：在 `Project [+] > Localization > String Table` 与 `Project 右键 > Create > Localization > String Table` 注册入口。点击在当前目录原子生成唯一文件名 `NewStringTable.loctable.ron`（`schema_version: 1, table_name: "NewStringTable", next_entry_id: 1, entries: []`）及配对 `.loctable.ron.meta`，自动选中并激活 `ProjRenameInput` 内联重命名。
3. **`F2` 重命名守卫**：用户输入新名称省略后缀时自动补齐 `.loctable.ron`，并在同一文件系统事务内同步重命名 `<old>.loctable.ron.meta -> <new>.loctable.ron.meta`，**`meta.guid` 100% 保持不变**。

#### 2.2.2 `StringTableInspector` 布局、新增词条、改键保绑定与 `{param}` 预检

在 Project 面板选中 `*.loctable.ron` 时，[inspector_panel.rs](../../crates/me-editor/src/inspector_panel.rs) 分流至 `localization_table_ui::build`，采用 `StringTableDraft`（`applied` 与 `author` 双副本 + 独立 64 步草稿撤销栈）：

```text
宽栏 StringTableInspector (iw >= 320px)
================================================================================
[🌐] UiQuest.loctable.ron  ● Unapplied             [Undo] [Redo] [Revert] [Apply]
Table Name: [ UiQuest                      ]  GUID: 9b50e314-…  [✓ In Project]
--------------------------------------------------------------------------------
[🔍 Search key / #id / text…        ] [All ▾]  Col: [en-US (Default)] ↔ [zh-CN ▾]
[+ Add Entry]                                         5 entries · next_id = #6
--------------------------------------------------------------------------------
▼ #1  Key: [ hud.btn_confirm               ]                          [Locate][🗑]
      ID #1 (immutable — renaming Key keeps scene bindings intact)
      en-US (Default) : [ CONFIRM ORDER                                        ]
      zh-CN (Active)  : [ 确认                                                  ]
      zh-TW (Preview) : "" (Empty → L2 Fallback zh-CN: "确认")     [Edit zh-TW]
--------------------------------------------------------------------------------
▼ #2  Key: [ quest.desc                    ]   Params: {gold} {player} [Locate][🗑]
      en-US (Default) : [ Quest {player}: collect {gold} gold coins...         ]
      zh-CN (Active)  : [ 任务 {player} 收集 {gold} 金币                        ]
--------------------------------------------------------------------------------
▼ #3  Key: [ hud.broken_demo               ] ✕ MalformedPlaceholderSyntax    [🗑]
      en-US (Default) : [ Bonus: {0} GP                                        ]
      ▌ ✕ Positional '{0}' at byte 7 is forbidden. Use named '{bonus}' or '{{0}}'.
================================================================================
```

1. **草稿保护与同帧热生效**：
   - `draft.dirty()` 为 `true` 时，标题右侧显示琥珀 `"● Unapplied"` 并激活 `LocTableRevertBtn ("Revert")` 与品红 `LocTableApplyBtn ("Apply")`（存在词条键非法、重复键或占位符语法错误时，`[Apply]` 置灰并在顶栏汇总 `"Cannot Apply: N error(s)"`）。
   - 未应用草稿下切换选中资产／实体时，顶部展开非模态拦截条 `LocTableUnsavedBanner`（`[Apply & Leave]` / `[Discard]` / `[Stay]`，按 `Esc` 等效 `Stay`）。
   - 点击 `[Apply]`（或外部编辑器修改 `.loctable.ron` 经写锁退避重扫）后，原子写盘并递增 `table_revision`，**当帧自动重跑 6 步布局刷新流水线**更新 Scene 与 Game 视口内全部引用控件，且 **`EditorState.scene_dirty` 保持不变**。
2. **新增词条（`LocTableAddEntryBtn`）**：
   - 点击 `[+ Add Entry]` 立即分配 `entry_id = draft.author.next_entry_id` 并将 `next_entry_id` 加 `1`（删除旧词条**绝不回退或复用**历史 `entry_id`）。
   - 自动生成不冲突初始键 `"new_entry_{entry_id}"`、插入表尾、自动滚入可视区，并将键盘焦点置入 `LocEntryKeyInput_{entry_id}` 全选状态，支持直接键入目标键名（如 `"hud.btn_cancel"`）后按 `Tab` 直达默认语种译文框。
3. **可读键校验与“改 `key` 不断场景绑定”**：
   - `LocEntryKeyInput_{entry_id}` 实时校验长度 `1..=128` 字节与 ASCII 正则 `^[A-Za-z0-9_]+([./:-][A-Za-z0-9_]+)*$`：遇到空串、首尾／内部空白、花括号、`..` 或同表重复 `key`（大小写敏感）时，输入框实时描红并在下方输出具体错误码（`InvalidEntryKey` / `DuplicateEntryKey`）。
   - 重命名已有词条的 `key` 时，`entry_id: u64` 保持不变；点击 `[Apply]` 后，当前已打开场景中通过 `(table_guid, entry_id)` 绑定的 `LocalizedTextBinding` 自动在 UI 回显最新 `key`（同时保留内存缓存同步；若用户随后主动保存场景则顺带刷新可读 `key` 副本，未保存亦零断链）。
   - 每行右侧 `[Locate]`（`Btn_LocEntryFindUsages_{entry_id}`）扫描当前场景内引用该 `(table_guid, entry_id | key)` 的实体，在 Hierarchy 高亮定位首个匹配节点并在状态栏提示 `"Used by N UI element(s) in open scene"`。
4. **多语种译文编辑、空串回退透视与 `{param}` 语法预检**：
   - 顶栏提供筛选下拉 `Drop_LocTableFilter`（`All` | `Untranslated in Active` | `Syntax Errors` | `Param Mismatch`）与对照语种选择器 `Drop_LocTableLocaleCol`（默认左／上展示 `default_locale`，右／下展示当前选定编辑语种，默认同步跟随视口 `Preview Locale`）。
   - **空串 `""` 回退透视**：某语种未填译文（空串 `""`）时，输入框内以灰色占位文本实时回显五级瀑布求值结果（如 `zh-TW` 空框显示 `'Empty — falls back via L2 zh-CN: "确认"'`；`status.server` 在 `zh-CN` 空框显示 `'Empty — falls back via L4 en-US: "SERVER ONLINE"'`）。
   - **占位符实时扫描**：译文变更时逐字节运行 EBNF 预检：
     - 合法 `{param_ident}` 提取为行头青蓝参数胶囊（如 `{gold}`, `{player}`）；若当前编辑语种相比 `default_locale` 漏写或多写参数（如英文含 `{gold}` 而中文漏写），显示琥珀非阻断提示 `"⚠ Missing placeholder {gold} present in en-US"`（允许保存，因为部分语言语序或省略属合法设计）；
     - 若含位置索引 `{0}`、空 `{}`、数字开头 `{1st}` 或孤立未配对 `{` / `}`，立即描红译文框并展开错误条 `LocEntrySyntaxErr_{entry_id}`（精确指出字节偏移与转义写法 `{{` / `}}`），阻断 `[Apply]`。

---

## 3. `UiText` 与复合控件词条绑定、命名参数及单事务撤销规范

### 3.1 `Fold_UiText` 本地化绑定区与可搜索词条拾取器

在 [inspector_2d.rs](../../crates/me-editor/src/inspector_2d.rs) 的 `Fold_UiText` 顶部（原 `Text` 字段位置）构建分层绑定界面：

```text
宽栏 Fold_UiText (iw >= 260px · 已启用本地化绑定)
--------------------------------------------------------------------------------
v [T] UI Text                                                                [⋮]
  ▌ [x] Localize Text                            [L2 Fallback · zh-CN] [Clear ✕]
  ▌ Table             [ UiQuest (tables/UiQuest.loctable.ron) ▾ ]       [Locate]
  ▌ Entry Key         [ quest.desc  (#2)                      ▾ ] [Locate Entry]
  ▌ ----------------------------------------------------------------------------
  ▌ Parameters (2 bound · 0 missing)                          [+ Add Param]
  ▌   {player}        [ Text  ▾ ] [ Hero                              ]      [✕]
  ▌   {gold}          [ Int   ▾ ] [ 120                               ]      [✕]
  ▌ ----------------------------------------------------------------------------
  ▌ +--------------------------------------------------------------------------+
  ▌ | 🌐 Preview: zh-TW  →  Hit L2 Explicit Chain (zh-TW ∅ → zh-CN ✓)          |
  ▌ | Resolved: "任务 Hero 收集 120 金币"                      [Edit zh-TW…]  |
  ▌ +--------------------------------------------------------------------------+
  ▸ Author Literal (Preserved on Save): "Quest Placeholder"
  Font                [ Project Default (MeLocLatin #0)       ▾ ] [Locate]  [↺]
  Font Size           [ 20        ]
  Line Height         [ 1.25      ]
  Word Wrap           [x]
  Intrinsic @ W 160 px: 2 lines × 25 px = Pref H 50 px (Natural W: 205 px)
--------------------------------------------------------------------------------
```

1. **作者字面量保护与模式切换**：
   - 未挂载 `LocalizedTextBinding` 或 `binding.enabled == false` 时：顶部直接展示常规可编辑多行框 `UiText`（`"Text"`），下方提供单行开关 `Chk_UiTextLocalize ("Localize Text")`。
   - 当 `binding.enabled == true` 时：左侧绘制 `3.0 px` 直角青蓝竖条 `UiTextLocGroup::BindBar`（`corner_radius: 0.0`）；原 `UiText.text` 收合至可折叠行 `Fold_UiTextAuthorLiteral ("Author Literal (Preserved on Save): \"...\"")`——展开可单独修改作者兜底字面量，收起则避免美术误以为改 `UiText.text` 能改多语种译文。取消勾选 `Chk_UiTextLocalize` 当帧恢复渲染 `UiText.text` 且保留已配好的 `table / entry_id / key / params`；点击 `Btn_UiTextLocClear ("[Clear ✕]")` 则单笔移除整个 `Option<LocalizedTextBinding>`。
2. **表选择与可搜索词条拾取浮层（`EntryKeyPickerPopover`）**：
   - `Pick_UiTextLocTable`：首项为 `"Auto (Project Tables Order)"`（设 `table = None`），其余列出工程内全部 `*.loctable.ron` 资产（优先按 `AssetGuid` 绑定 `StringTableRef`）；右侧 `Btn_UiTextPingLocTable ("[Locate]")` 在 Project 面板高亮该表。
   - `Pick_UiTextLocKey`：显示 `"<key>  (#<entry_id>)"`（若 `entry_id == None` 且仅设可读键则显示 `"<key>  (by key)"`）。点击打开 `OpenMenu::CanvasPicker` 宿主的 `EntryKeyPickerPopover`：
     - 打开即聚焦搜索框 `LocKeyPickerSearchInput`（支持 `key`、`#id`、默认语种或当前预览语种译文多词 `AND` 检索）；
     - 每页 `8` 条双行条目：首行显示 `key`、`#entry_id`、表名与 `{param}` 胶囊，次行对照显示当前有效译文摘要；支持 `ArrowUp/Down`、`PageUp/Down`、`Enter` 确认与 `Esc` 无副作用关闭；
     - **底部一键建词条并绑定**：当输入合法新键名 `<query>`（如 `"hud.btn_retry"`）在目标表内尚不存在时，浮层底部常驻操作项 **`Btn_LocPickerQuickCreate ("[+ Create '<query>' in <TargetTable> & Bind]")`**——点击先向目标 `.loctable.ron` 写入新词条（以当前 `UiText.text` 预填 `default_locale` 译文并递增 `table_revision`），随后生成 `1` 笔场景绑定事务绑定新 `(table, entry_id, key)`！
   - `Btn_UiTextLocateLocEntry ("[Locate Entry]")`：`0` 场景事务，直接在 Inspector 切换打开所属 `.loctable.ron`（若 Inspector 已锁定则仅在 Project 高亮并在状态栏提示解锁），自动滚动并闪烁高亮目标 `entry_id` 行。

### 3.2 显式命名占位参数绑定器（`UiTextLocParamsList`）

参数区自动求取当前词条全语种模板的参数并集 $P_{\text{expected}}$ 与组件 `binding.params` 的并集，按字典序稳定渲染：

1. **三类参数类型确定性控件**：
   - `Drop_LocParamType_<name>`：`Text` | `Int` | `Float`。切换类型时执行无损合理转换（如 `Int(120) -> Float { value: 120.0, precision: 0 }`、`Text("250") -> Int(250)`，无法解析时归零 `0` / `0.0`）。
   - `Text`：单行文本输入框 `Input_LocParamVal_<name>`（支持中文 IME）。若值内含花括号子串（如 `LC-04` 输入 `"A{gold}"`），行尾显示青色防注入确认提示 `"Literal (1-pass, no recursion)"`。
   - `Int`：整数框 `Input_LocParamVal_<name>`（支持左右拖拽微调，松手合并单笔事务）。
   - `Float`：数值框 `Input_LocParamVal_<name>` + 右侧精度框 `Input_LocParamPrec_<name>`（标签 `"Prec"`，整数闭区间 `0..=6`，实时预览格式化结果如 `1.50`；`-0.0` 显示为 `0.0`）。
2. **缺失参数（Missing Parameter）就地高亮与一键补全**：
   - 若当前生效译文模板引用了未在 `binding.params` 定义的 `{bonus}`（如 `LC-01` `BonusLabel`），参数区顶部置顶渲染琥珀待补行 `LocMissingParamRow_bonus`：左侧 `2.0 px` 直角琥珀竖条（`corner_radius: 0.0`），文案 `⚠ {bonus} — Unbound (renders literal "{bonus}")`，右侧提供 **`Btn_LocParamBind_bonus ("[+ Bind]")`**（点击单笔插入默认参数并自动聚焦其值框）；当缺失项 `>= 1` 时，参数区标题栏同步提供 **`Btn_LocParamFillAll ("[+ Bind All Missing]")`**。
3. **多余参数与自定义预绑**：
   - 当前预览语种未引用但存在于其他语种或动态脚本预留的参数保留原位，仅在参数名旁标注灰色 `"Unused in <locale>"`（零告警），点击 `Btn_LocParamDel_<name> ("[✕]")` 可单笔移除。
   - 点击 `Btn_LocParamAddCustom ("[+ Add Param]")` 展开内联命名框 `Input_LocParamNewName`，实时校验 `^[A-Za-z_][A-Za-z0-9_]{0,63}$`（禁止数字开头如 `0` 或空名），回车单笔新增。

### 3.3 复合控件（`UiDropdown` / `UiInputField`）绑定与运行期用户态保护

1. **`UiDropdown` 选项词条扩展（`Fold_UiDropdown`）**：
   - 在 [inspector_standard_controls.rs](../../crates/me-editor/src/inspector_standard_controls.rs) 的每条 `DropdownOptRow_<i>` 内新增词条键拾取槽 `Pick_DropdownOptLocKey_<i>`（空串显示 `"Literal (Use Option Text)"`，绑定后显示 `"🌐 <localization_key>"` + `Btn_DropdownOptLocPing_<i> ([⌖])` + `Btn_DropdownOptLocClear_<i> ([✕])`）。
   - **语言切换状态保持契约（映射 `LC-06`）**：无论编辑态切 `Preview Locale` 还是运行态调用 `Localization.setLocale`，当帧同步更新主按钮 `CaptionText` 的派生显示文本；若 `DropdownPopup` 当前正处于展开态，**保持浮层展开不收起、保持当前选中索引 `value` 不变（`0` 次 `OnValueChanged` 伪回调）、保持键盘／鼠标游标 `highlighted_index` 不变**，并在同帧刷新弹层内全部可见条目的本地化文本与勾号位置。
2. **`UiInputField` 占位符绑定与已输入内容保护（`Fold_UiInputField`）**：
   - 在 `Fold_UiInputField` 底部渲染只读导览卡 `InputLocSourceCard`：展示关联 `placeholder_entity` 的本地化状态（如 `"Placeholder: 🌐 hud.input_nick_hint"`），提供 `Btn_InputSelectPlaceholder` 一键跳转选中占位符子节点配置词条。
   - **已输入文本绝对保护铁律（映射 `LC-06`）**：当 `UiInputField.text` 为空且无预编辑串时，`placeholder_entity` 随语言切换同帧更换占位提示语；一旦用户已输入任何字符（如 `"User_9"`）或正在进行中文 IME 组字（`ime_preedit` 非空），语言切换**严禁修改、清空或重置 `UiInputField.text`、光标索引 `caret`、选区锚点 `selection_anchor` 及活动 `ime_preedit`**！若用户在正文 `text_entity` 上误勾选 `Localize Text`，Inspector 立即弹出琥珀护栏提示 `"Input text_entity displays user input; bind localization on Placeholder instead"` 并提供一键迁移按钮 `Btn_InputMoveLocToPlaceholder`。

### 3.4 场景绑定单笔 `TransactionLog` 撤销重做矩阵

全部场景侧本地化绑定修改均封装为**单笔原子 `TransactionLog` 事务**（重复设置完全相同的值短路返回 `NOOP_TRANSACTION_ID`，不刷空 `redo_stack`、不置脏 `scene_dirty`；`Play` 模式锁定 Inspector 场景绑定写控件）：

| 用户操作 | 固定事务名称 | 单次 `Ctrl+Z` / `Ctrl+Y` 同帧还原保证 |
| :--- | :--- | :--- |
| 勾选／取消 `Chk_UiTextLocalize` | `"Toggle UI Text Localization"` | 原子切换 `enabled`；关闭回退 `UiText.text`，撤回当帧重走 6 步布局恢复译文尺寸。 |
| 点击 `Btn_UiTextLocClear` 移除绑定 | `"Clear UI Text Localization"` | 单次 `Ctrl+Z` 完整恢复移除前的 `table`、`entry_id`、`key` 及整张 `params` 映射表。 |
| 在 `EntryKeyPickerPopover` 选择词条或切换 `Table` | `"Bind UI Text Localization Entry"` | 在同一事务内原子更新 `(enabled: true, table, entry_id, key)`，单步退回旧词条与旧按钮／滚动框尺寸。 |
| 新增／删除单个命名参数或点击 `[+ Bind All Missing]` | `"Add UI Text Localization Param"` / `"Remove UI Text Localization Param"` / `"Bind Missing Localization Params"` | `[+ Bind All Missing]` 合并为 **1 笔**批量事务，单次 `Ctrl+Z` 同时撤回全部补齐槽位并恢复 `{param}` 可见占位文本。 |
| 编辑参数值、切换参数类型或拖动 `Int / Float` 数值框松手 | `"Edit UI Text Localization Param"` | 连续拖拽期间每帧实时预览折行重排（`0` 入栈），松手合并为 **1 笔**事务；拖拽中途按 `Escape` 或失焦回滚且 **`0` 事务**。 |
| 配置或清空 `DropdownOption.localization_key` | `"Set Dropdown Option Localization Key"` | 原子更新选项 `localization_key` 并同帧刷新收起主框预览文本，单次 `Ctrl+Z` 还原。 |

---

## 4. 缺键、缺参、回退来源定位与长短文案同帧布局／滚动反馈

### 4.1 Hierarchy 微章、过滤搜索与 Inspector 五级瀑布溯源定位

1. **Hierarchy 行内状态微章与一键过滤（[panels.rs](../../crates/me-editor/src/panels.rs)）**：
   - 对挂载 `enabled == true` 的 `LocalizedTextBinding`（或含本地化选项的 `UiDropdown`）实体，在 `EntityRow_{bits}` 行尾追加紧凑胶囊微章（高 `15.0 px`, `corner_radius: 5.0`）：
     - **态 1 正常解析（L1–L4 且 `missing_params == 0`）**：宽栏 `>= 220 px` 显示 `Loc`（`28 px`），窄栏 `< 220 px` 显示 `L`（`16 px`），青蓝底 `#162C3D` · 边 `#38BDF8` · 字 `#79C0FF`；
     - **态 2 参数缺失（`missing_params > 0`，如 `BonusLabel`）**：宽栏 `!Param`（`46 px`），窄栏 `!P`（`22 px`），琥珀底 `#3B2E1A` · 边 `#D29922` · 字 `#F2CC60`，悬停 Tooltip 直报 `"Missing param(s): {bonus} -> renders 'Bonus: {bonus} GP'"`；
     - **态 3 缺键或断链表（命中 L5 `"[!<key>]"`，如 `MissingKeyLabel`）**：宽栏 `!Loc`（`34 px`），窄栏 `!L`（`22 px`），绯红底 `#3B1D22` · 边 `#F04D58` · 字 `#FF8E96`，悬停 Tooltip 直报 `"Missing key 'hud.missing_key' -> renders '[!hud.missing_key]'"`。
   - Hierarchy 顶栏搜索框支持过滤指令 **`t:loc`**（列出全部本地化绑定节点）与 **`t:missingloc`**（仅列出 `!Loc` 缺键与 `!Param` 缺参异常节点，供发版前一键清零走查）。
2. **Inspector 五级回退溯源与一键自愈矩阵（`UiTextLocTraceCard`）**：

| 命中阶段 | 卡片顶部徽章与轨迹展示示例 | 一键定位／自愈按钮（固定 ID） |
| :--- | :--- | :--- |
| **L1 精确命中** | `[L1 Exact · zh-CN]` · `UiQuest (#2 quest.desc)` | `Btn_LocTraceOpenEntry ("Locate Entry")`：直跳 `.loctable.ron` 对应行。 |
| **L2 显式回退链** | `[L2 Chain · zh-CN]` · 轨迹：`zh-TW (empty) → zh-CN (hit ✓)`（`LC-05`） | `Btn_LocTraceFillLocale ("Translate zh-TW…")`：打开 `UiQuest` 自动切至 `zh-TW` 列并聚焦该词条输入框；`Btn_LocTraceOpenSettings ("Chain Settings")`。 |
| **L3 父标签剥离** | `[L3 Parent · zh]` · 轨迹：`zh-SG (none) → zh (hit ✓)` | `Btn_LocTraceFillLocale ("Add & Translate zh-SG…")`。 |
| **L4 工程默认语言** | `[L4 Default · en-US]` · 轨迹：`fr-FR (empty) → fr (none) → en-US (hit ✓)`（`LC-02` `ServerFallbackLabel`） | `Btn_LocTraceFillLocale ("Translate fr-FR…")`：一键定位补齐空译文。 |
| **L5 缺键／全空哨兵** | 展开绯红诊断卡 **`UiTextMissingKeyCard`**（左 `2.0 px` 直角红条）：`[L5 Missing -> "[!hud.missing_key]"]`，列明已检索表范围 | • `Btn_LocRelinkExistingKey ("Pick Existing Key…")`：打开拾取浮层重绑；<br/>• `Btn_LocCreateMissingEntry ("+ Create 'hud.missing_key' in UiQuest")`：在目标表新建词条并单笔回绑新 `entry_id`；<br/>• `Btn_LocOpenTargetTable ("Open Table")`。 |
| **断链表资产** | 展开绯红卡 **`UiTextBrokenTableCard`**：保留原 `StringTableRef { guid, path }` 不篡改 | • `Btn_LocRelinkTable ("Relink String Table…")`；<br/>• `Btn_LocUseAutoTables ("Use Project Auto Order")`（外部放回原表与 `.meta` 时当帧自动恢复）。 |

### 4.2 长短文案切换对自适应布局与 `ScrollRect` 滚动的同帧即时反馈

当切换语言（预览切 `Preview Locale`、运行期调 `setLocale` 或热更新 `.loctable.ron`）时，引擎在同一帧内按 6 步流水线（`ResolvedCanvasTexts` $\to$ 复合控件同步 $\to$ 字体栈塑形 $\to$ `CanvasAutoLayout` 四遍求解 $\to$ Pass 5 `ScrollRect` 硬钳制 $\to$ 命中框与渲染提交）零延迟完成重排，三路界面提供同步定量反馈：

1. **自适应宽高与多分辨率折行反馈（`BtnConfirm` & `StretchBannerText`）**：
   - **`Scene 2D` 视口**：选中节点的橙色 `RectTransform` 外框 `scene_view::rect_box` 与尺寸读数气泡同帧伸缩（如 `BtnConfirm` 由 `en-US` `"CONFIRM ORDER"` **`149.0 × 41.0 px`** $\to$ `fr-FR` `"CONFIRMER"` **`114.0 × 41.0 px`** $\to$ `zh-CN` `"确认"` **`64.0 × 41.0 px`**），点击命中热区同帧跟随新矩形边界，绝无旧尺寸幽灵可点区。
   - **跨宽高比实时折行联调**：在 `Game` 顶栏组合切换 `GameAspectBtn`（如 `16:9` `1280×720` vs `4:3` `1024×768`）与 `GameLocalePreviewBtn` 时，水平比例拉伸锚点文本 `StretchBannerText`（`anchor_x = 0.35..0.65`）当帧重算逻辑宽 `final_w`（`384.00 px` vs `332.55 px`）并更新折行行数与垂直 `PreferredSize`（`en-US`: `2` 行 `50.0 px` vs `3` 行 `75.0 px`；`zh-CN`: `1` 行 `25.0 px` vs `2` 行 `50.0 px`）。
   - **Inspector 度量回显**：`Fold_UiText` 底部的 `UiTextIntrinsicSummary`（[canvas_content_fit_ui.rs](../../crates/me-editor/src/canvas_content_fit_ui.rs)）改为读取 `effective_ui_text` 并在前缀附带生效语种标记，实时显示 `"Intrinsic [zh-CN] @ W 160 px: 2 lines × 25 px = Pref H 50 px"`；同体或父级 `Fold_ContentSizeFitter` 的 `FitterResolvedSummary` 同帧刷新 Pass 1–4 求解值。
2. **`ScrollRect` 长切短防悬空硬钳制反馈（`QuestScroll`）**：
   - 设 `QuestScroll.Viewport` 固定高 $V_h = 75.0\text{ px}$（可视 `3` 行），`Content` 宽 `160.0 px` 且挂载垂直 `PreferredSize`：
     - **`LC-01`（`en-US` 长文案 `6` 行，$C_h = 150.0\text{ px}$）**：最大可滚距离 $\Delta_y = 75.0\text{ px}$；滚到底部时 `top_scroll = 75.0 px`、`vertical_normalized_position (n_y) = 0.0`。
     - **`LC-02`（切中等长 `fr-FR` `4` 行，$C_h = 100.0\text{ px}$）**：Pass 5 同帧将 $\Delta_y$ 收紧为 $25.0\text{ px}$，`top_scroll = clamp(75.0, 0.0, 25.0) =` **`25.0 px`**（`n_y = 0.0`），内容底边紧贴视口底边**零空白悬空**，右侧滚动条滑块高度按 $V_h / C_h = 75\%$ 同帧拉长。
     - **`LC-03`（切短文案 `zh-CN` `2` 行，$C_h = 50.0\text{ px} < V_h$）**：Pass 5 同帧计算 $\Delta_y = \max(0.0, 50.0 - 75.0) =` **`0.0 px`**，`top_scroll` 归零为 **`0.0 px`**，`n_y` 归一为 **`1.0`**，两行中文完整置顶呈现且不可再滚出空白。
   - **Inspector 滚动钳制摘要行**：在 `Fold_ScrollRect` 底部新增只读实时诊断行 `Lbl_ScrollLiveMetrics`：显示 `"Live Bounds: Content 100 × 160 · Viewport 75 × 160 · Max Scroll (0, 25) · Top Offset 25 px"`，让测试与美术无需手算像素即可核实 Pass 5 钳制真值。

---

## 5. `Game`／`Scene` 语言预览选择器与 `200 px` 极窄栏响应式规范

### 5.1 视口顶栏 `LocalePreview` 选择器与多态指示

在 [viewport_tabs.rs](../../crates/me-editor/src/viewport_tabs.rs) 的 `GameToolbar`（紧接 `GameAspectBtn` 右侧）与 `SceneBreadcrumb`（2D 模式下紧邻 `Btn_SceneToggleMaskClip` 左侧）同步挂载语言预览控件：

```text
GameToolbar 宽栏 (width >= 560px · 编辑态显式预览 vs 运行态调试)
[Display 1] [16:9 ▾] [‹][🌐 Preview: zh-CN ▾][›]            [Maximize On Play] [Mute Audio] [Stats] [Gizmos]
[Display 1] [16:9 ▾] [‹][▶ Locale: zh-CN ▾  ][›]  <-- Play 运行态 (品红边框, 仅改 LocalizationRuntime)

OpenMenu::LocalePreview 下拉弹层 (宽 228px)
+--------------------------------------------------+
| ✓ Follow Project Default (en-US)                 | <-- Btn_LocalePick_Default (置 preview_locale = None)
| ------------------------------------------------ | <-- 1px 分隔线 (corner_radius: 0.0)
|   en-US   (Project Default)                      | <-- Btn_LocalePick_0
|   fr-FR                                          | <-- Btn_LocalePick_1
|   zh-CN                                          | <-- Btn_LocalePick_2
|   zh-TW   (Chain → zh-CN)                        | <-- Btn_LocalePick_3
| ------------------------------------------------ |
| ⚙ Localization Settings…                         | <-- Btn_LocaleOpenProjSettings
+--------------------------------------------------+
```

1. **编辑态与运行态双模交互**：
   - **编辑态（`!state.is_playing`）**：`preview_locale == None` 时按钮呈常规 `pk::TEXT` 色，显示 `"🌐 Default (en-US)"`；显式选中某语种（如 `Some("zh-CN")`）时按钮描 `1.0 px` 青蓝边 `pk::IC_CANVAS`，提醒当前视口处于非默认临时预览态。点击两侧 `GameLocalePrevBtn`（`‹`）/ `GameLocaleNextBtn`（`›`）按 `supported_locales` 顺序循环秒切语言，**全程 `scene_dirty` 零变化、`TransactionLog` 零入栈**。
   - **运行态（`state.is_playing`）**：按钮自动切换为品红运行态样式 `"▶ Locale: <active_locale>"`，选择条目或点 `[‹][›]` 直接调用 `LocalizationRuntime::request_locale` 验证运行期动态切语言；点击 `Stop` 退出运行态后，自动恢复进入 `Play` 前的编辑态 `preview_locale`。
2. **视口工具栏窄宽折中等级**：
   - `width >= 560 px`：完整显示 `[‹]` + `"🌐 Preview: zh-CN ▾"` + `[›]`；
   - `360 px <= width < 560 px`：收起 `[‹][›]` 轮切微钮，主按钮缩写为 `"🌐 zh-CN ▾"`；
   - `240 px <= width < 360 px`：缩写为紧凑代码胶囊 `"zh-CN"`（高 `22 px`）；
   - `width < 240 px`：收合为 `22 × 22 px` 单图标钮 `ic::GLOBE`（悬停 Tooltip 显示完整生效语言），确保不挤压 `GameAspectBtn`、`GameStatsBtn` 与 `GameGizmosBtn`。

### 5.2 四面板 `200 px` 极窄栏（`iw = 200 px`）几何像素预算

当窗口缩至 `880 × 640` 或用户将右侧 Inspector 拖窄至最小宽度 **`iw = 200.0 px`**（扣除左右各 `8.0 px` 内边距后，净内容宽 **`inner_w = 184.0 px`**）时，切换 `iw < 260.0 px` 窄栏堆叠布局，保证全控件 `overflow_x == 0.0 px`、按钮高度 `>= 22.0 px`、数值框宽 `>= 56.0 px`：

```text
200px 极窄栏: StringTableInspector (inner_w = 184px)     200px 极窄栏: Fold_UiText 本地化区 (inner_w = 184px)
----------------------------------------------------     ----------------------------------------------------
[🌐] UiQuest.loctable.ron *                              v [T] UI Text                                    [⋮]
[      Revert (90)     ] [      Apply (90)      ]          ▌ [x] Localize               [L2·zh-CN] [✕]
[🔍 Search…                              (184) ]          ▌ Table
[All ▾ (88)         ] [zh-CN ▾ (92)            ]          ▌ [ UiQuest                      ▾ (158)] [⌖(22)]
[              + Add Entry (184)               ]          ▌ Entry Key
----------------------------------------------------      ▌ [ quest.desc (#2)              ▾ (158)] [⌖(22)]
▼ #2 [ quest.desc                      (132)][🗑]          ▌ Params (2)                        [+ Add (64)]
  ID #2 · {gold} {player}               [Locate]          ▌ {player}     [Text ▾ (68)]              [✕(22)]
  en-US: [ Quest {player}: collect...    (184) ]          ▌ [ Hero                                  (184) ]
  zh-CN: [ 任务 {player} 收集 {gold} 金币 (184) ]          ▌ {gold}       [Int  ▾ (68)]              [✕(22)]
----------------------------------------------------      ▌ [ 120                                   (184) ]
                                                          ▌ +--------------------------------------------+
                                                          ▌ | Preview zh-TW → L2 zh-CN                   |
                                                          ▌ | "任务 Hero 收集 120 金币"                    |
                                                          ▌ | [         Translate zh-TW… (172)         ] |
                                                          ▌ +--------------------------------------------+
```

| 面板／区域 | 宽栏（`iw >= 260 px`） | 极窄栏（`iw = 200 px`, `inner_w = 184.0 px`）像素算式 | 命中与零截断门禁 |
| :--- | :--- | :--- | :--- |
| **`StringTableInspector` 顶栏与词条行** | 标题 + `[Revert][Apply]` 同行；双语种输入框并排或宽行 | 首行文件名，次行 `Revert (90) + 4 + Apply (90) = 184 px`；筛选行 `Filter (88) + 4 + Locale (92) = 184 px`；词条拆为垂直卡片：`#id (26) + 4 + Key (132) + 4 + 🗑 (18..22)`，译文框独占 `184 px` 全宽多行折行 | 零水平溢出，全部输入框与删除钮中心 `100%` 可点 |
| **`Fold_UiText` 表／词条拾取行** | 左标签 `38%` + 右拾取槽 + `[Locate]` 同行 | 标签置顶独占 `16 px` 高次级行；下行操作条精确分配 `Pick (158) + 4 + [⌖] (22) = 184 px` | 槽位保留末尾键名与 `#id`，`[⌖]` 图标钮零挤压 |
| **`UiTextLocParamsList` 参数卡片** | `{name}` + `Type` + `Value` (+ `Prec`) + `[✕]` 单行横排 | 每项拆为双行卡片：首行 `{name} (86) + 4 + Type (68) + 4 + [✕] (22) = 184 px`；次行 `Text/Int` 值框独占 `184 px`，`Float` 值框分配 `Value (124) + 4 + Prec (56) = 184 px` | 数值框最小宽 `56..184 px`，拖拽与输入互不遮挡 |
| **溯源卡与缺键自愈卡按钮** | 双按钮并排 | 卡片内边距 `6 px`（内净宽 `172 px`），全部恢复按钮切换为单列 `172 × 24 px` 纵向堆叠，文案按 `wrap_caption` 折行 | 右缘留白 `>= 6 px`，装饰文本均带 `"::"` |
| **`Fold_UiDropdown` 选项词条槽** | 嵌入选项行右侧或次行宽槽 | 作为选项卡片末行：`Pick_DropdownOptLocKey_<i> (132) + 4 + [⌖] (22) + 4 + [✕] (22) = 184 px` | 调序／删除／绑键按钮 `0` 重叠 |

---

## 6. 映射 `LC-01`～`LC-08` 与编辑器门禁的可复现走查清单

### 6.1 `LC-01`～`LC-08` 全链路操作与定量验收真值映射表

基于 [canvas-localization.md](canvas-localization.md) §4.1 确定性夹具 `assets/canvas-localization/`（锁定 `allow_system_fallback = false`，`MeLocLatin` 可见 ASCII `10.0 px` / 空格 `5.0 px`，`MeLocCjk` 汉字 `20.0 px`，`font_size = 20.0, line_height = 25.0 px`），将编辑器界面操作与运行态行为逐项映射至 `LC-01`～`LC-08`：

| 用例编号 | 覆盖场景与可复现界面／脚本操作步骤 | 布局、折行与 `ScrollRect` 定量真值 | 状态、回退、脏标与保留性通过判据 |
| :--- | :--- | :--- | :--- |
| **`LC-01`**<br/>默认启动、滚到底部、缺参与缺键定位 | 1. 打开 `assets/canvas-localization/scenes/Main.mscene.ron`（默认 `en-US`）；<br/>2. 在 `Game`（`1280×720`）将 `QuestScroll` 滚至最底；<br/>3. 在 Hierarchy 执行 `t:missingloc` 分别选中 `BonusLabel` 与 `MissingKeyLabel` 检查 Inspector。 | • `BtnConfirm`: `"CONFIRM ORDER"`，按钮 **`(149.0, 41.0)`**<br/>• `QuestScroll.Content` (`w=160`): **`6` 行 · `pref_h = 150.0 px`**<br/>• `ScrollRect`: 初始 `(75.0, 0.0, 1.0)` $\to$ 滚到底 **`(75.0, 75.0, 0.0)`** | • `BonusLabel` 显 **`"Bonus: {bonus} GP"`**，挂琥珀 `!Param` 微章，Inspector 置顶 `LocMissingParamRow_bonus`（Console 仅 `1` 条去重 `WARN`）；<br/>• `MissingKeyLabel` 显 **`"[!hud.missing_key]"`**，挂绯红 `!Loc` 微章，展开 `UiTextMissingKeyCard`（`1` 条去重 `WARN`）；<br/>• `ServerFallbackLabel`: `"SERVER ONLINE"`（L1）；`LiteralVersionLabel`: **`"v2.0 LITERAL"`**。 |
| **`LC-02`**<br/>切中等长语种 `fr-FR` 与部分缩短滚动钳制 | 在运行态调用 `Localization.setLocale("fr-FR")`（或在编辑态点 `GameLocalePreviewBtn -> fr-FR`），同帧检查 `BtnConfirm`、`QuestScroll` 与 `ServerFallbackLabel` 溯源卡。 | • `BtnConfirm`: `"CONFIRMER"`，同帧缩至 **`(114.0, 41.0)`**<br/>• `QuestScroll.Content`: **`4` 行 · `pref_h = 100.0 px`**<br/>• `ScrollRect`: 同帧硬钳制为 **`(25.0, 25.0, 0.0)`**（底边紧贴视口无空白悬空） | • `BonusLabel`: `"Prime: {bonus} GP"`；`MissingKeyLabel`: `"[!hud.missing_key]"`；<br/>• `ServerFallbackLabel`: 仍显示 **`"SERVER ONLINE"`**，Inspector 溯源卡准确标注 **`[L4 Default · en-US]`**（`fr-FR (empty) -> en-US`）；<br/>• `LiteralVersionLabel` 保持 **`"v2.0 LITERAL"`** 不变。 |
| **`LC-03`**<br/>切紧凑短文案 `zh-CN` 与归零滚动钳制 | 继续切换至 `"zh-CN"`，检查按钮收缩、`QuestScroll` 短于视口 `75 px` 时的归零行为及 `Fold_ScrollRect` 摘要。 | • `BtnConfirm`: `"确认"`，同帧缩至 **`(64.0, 41.0)`**<br/>• `QuestScroll.Content`: `L0:"任务 Hero 收集"(130)` + `L1:"120 金币"(75)` = **`2` 行 · `pref_h = 50.0 px`**<br/>• `ScrollRect`: 同帧归零钳制 **`(0.0, 0.0, 1.0)`** | • `BonusLabel`: `"奖励 {bonus} GP"`；<br/>• `ServerFallbackLabel`: **`"SERVER ONLINE"`**（L4 回退 `en-US`）；<br/>• `Lbl_ScrollLiveMetrics` 实时回显 `Max Scroll (0, 0) · Top Offset 0 px`。 |
| **`LC-04`**<br/>占位参数补全与单遍防二次注入 | 在 `"zh-CN"` 下对 `BonusLabel` 绑定 `bonus = Int(250)`（Inspector 点击 `Btn_LocParamBind_bonus` 填入 `250` 或脚本 `setLocalizationParam("bonus", 250)`），并将 `QuestScroll` 的 `player` 改为 `Text("A{gold}")`。 | • `QuestScroll.Content`: `L0:"任务 A{gold}"(120)` + `L1:"收集 120 金币"(120)` = **`2` 行 · `50.0 px`**<br/>• `ScrollRect`: `(0.0, 0.0, 1.0)` | • `BonusLabel` 同帧刷新为 **`"奖励 250 GP"`**，琥珀 `!Param` 微章与待补行立即消失；<br/>• `QuestScroll` 中的 **`"{gold}"` 作为纯文本原样显示，绝不被二次展开为 `120`**。 |
| **`LC-05`**<br/>L2 显式回退链与同帧连续三连切合并 | 1. 切换至 `"zh-TW"` 核查 `UiQuest` 空译文回退；<br/>2. 重置 `player = "Hero"`，在同一帧连续调用 `setLocale("en-US") -> setLocale("fr-FR") -> setLocale("zh-CN") -> setLocale("en-US")`。 | • `"zh-TW"` 态：`BtnConfirm` `"确认"` **`(64.0, 41.0)`**，`QuestScroll` **`2` 行 · `50.0 px`**<br/>• 同帧连切终态 `"en-US"`：`BtnConfirm` **`(149.0, 41.0)`**，`QuestScroll` **`6` 行 · `150.0 px`** | • `"zh-TW"` 溯源卡标注 **`[L2 Chain · zh-CN]`**（`zh-TW (empty) -> zh-CN`）；<br/>• 同帧连续切换仅在帧末执行 **`1` 次** 求解，中间态产生 `0` 次塑形与 `0` 次图集上传；回到 `"en-US"` 100% O(1) 命中既有 `CachedLayout`。 |
| **`LC-06`**<br/>`UiInputField` 已输入内容与 `UiDropdown` 选中值／展开态保护 | 1. 聚焦 `UiInputField` 输入 `"User_9"`（另对第二个空输入框保持空态；含选区与活动 `ime_preedit` 子用例）；<br/>2. 点击展开绑定了本地化选项键的 `UiDropdown`（当前选中 `value = 1`，游标停在 `2`）；<br/>3. 切换语言至 `"zh-CN"`。 | • 空输入框占位符当帧切换为中文提示 `"请输入昵称"`；<br/>• 展开态 `DropdownPopup` 条目当帧切换为中文文本并保持原框位姿对齐 | • 已输入 **`UiInputField.text == "User_9"`、光标／选区与 `ime_preedit` 100% 原样保留未清空**；<br/>• `UiDropdown` **保持展开态不收起、`value == 1` 不变（`0` 次伪回调）、`highlighted_index == 2` 不变**，主按钮 `CaptionText` 同步换为中文。 |
| **`LC-07`**<br/>临时预览零脏标隔离与 `Save -> Reopen` 幂等 | 1. 在编辑态确认初始 `scene_dirty == false`，通过 `GameLocalePreviewBtn` 依次切换 `en-US -> fr-FR -> zh-CN`；<br/>2. 在 `"zh-CN"` 预览态执行 `Save Scene -> Reopen Scene`，比对 `.mscene.ron` 与烘焙 `.mscene.bin`；<br/>3. 加载 `v2..vN` 历史旧场景。 | • 预览切 `"zh-CN"` 时 `Scene` 与 `Game` 实时呈现 `BtnConfirm (64.0, 41.0)` 与 `QuestScroll` `2` 行 `50.0 px`；<br/>• 重开后默认回落工程语言（或当前会话预览），几何像素逐位一致 | • 编辑态切换 `Preview Locale` 全程 **`scene_dirty == false`**（若预置已脏场景则保持 `true`），`TransactionLog` `0` 新增；<br/>• 落盘 `.mscene.ron` 中各 `UiText.text` **仍为原作者默认字面量，绝未被中文译文覆写**；`Save -> Reopen` 字节级 `100%` 一致，`.mscene.ron` 与 `.mscene.bin` 解码结构 `PartialEq` 完全相等；旧场景无损加载且 `scene_dirty == false`。 |
| **`LC-08`**<br/>双分辨率（`1280×720` vs `1024×768`）响应式折行与 Editor／Player 像素零误差对账 | 1. 检查水平拉伸锚点 `StretchBannerText`（`"banner.notice"`）在 `1280×720`（`scale=1.0`, `final_w=384.00 px`）与 `1024×768`（`scale=0.923760`, `final_w=332.55 px`）下的 `"en-US"` / `"zh-CN"` 折行；<br/>2. 运行 `me-cli build` 启动独立 `me-player` 双分辨率抓帧比对 Editor `Game` 离屏 PNG。 | • **`1280×720` (`w=384.00`)**：`"en-US"` **`2` 行 · `50.0 px`**；`"zh-CN"` **`1` 行 · `25.0 px`**<br/>• **`1024×768` (`w=332.55`)**：`"en-US"` **`3` 行 · `75.0 px`**（`305 / 290 / 105 px`）；`"zh-CN"` **`2` 行 · `50.0 px`**（`320 / 60 px`） | • Editor `Game` 离屏渲染与独立 `me-player` 在 `1280×720`（`921,600` 像素）和 `1024×768`（`786,432` 像素）下 **整帧 RGBA `max_abs_diff == 0`**，且画面零编辑器辅助线框污染。 |

### 6.2 编辑器专项交互与窄栏门禁走查表（`UE-LC-01`～`UE-LC-06`）

`me-editor --nographics --verify-localization <dir>` 除执行上述 `LC-01 ~ LC-08` 外，同步断言以下六项编辑器交互门禁：

| 门禁编号 | 核验目标 | 可复现自检动作与精确通过判据 |
| :--- | :--- | :--- |
| **`UE-LC-01`** | 新增词条与改可读 `key` 不断绑定 | 在隔离副本打开 `UiQuest.loctable.ron`，点 `LocTableAddEntryBtn` 新增 `#6` 并设 `key = "hud.temp_btn"`、`en-US = "RETRY"` 点 `Apply`；绑定至 `UiText` 后回到表中将 `#6` 的 `key` 改为 `"hud.retry_v2"` 再点 `Apply`：场景 `UiText` 保持 `entry_id == Some(6)` **零断链**、继续显示 `"RETRY"` 且 `scene_dirty` 未因改表置脏。 |
| **`UE-LC-02`** | 键名非法、重复键与 `{0}` 语法拦截 | 在 `StringTableDraft` 输入含空格键名、重复键 `"quest.desc"`、位置占位符 `"{0}"` 或未闭合 `"{gold"`：对应输入框描红、`LocTableApplyBtn` 置灰拦截，磁盘原 `.loctable.ron` `0` 字节损坏；点 `Revert` 立即清警恢复。 |
| **`UE-LC-03`** | 缺键一键建词条自愈与单步撤销 | 选中 `MissingKeyLabel`（`"[!hud.missing_key]"`），点击 `Btn_LocCreateMissingEntry`：目标表新增词条且实体绑定更新，视口当帧消除 `[!...]` 哨兵与 `!Loc` 微章；按 `1` 次场景 `Ctrl+Z` 恢复原未绑定 `entry_id: None` 状态。 |
| **`UE-LC-04`** | 词条／参数绑定单事务 `Undo / Redo` | 依次测试勾选 `Chk_UiTextLocalize`、拾取换词条、`Btn_LocParamFillAll`、连续拖动数值参数松手、按 `Esc` 取消拖拽及修改 `DropdownOption.localization_key`：每次提交精确产生 **`1` 笔** `TransactionLog`（`Esc` 与重复同值为 `0` 笔），`Ctrl+Z / Ctrl+Y` 当帧同步还原文本、自适应按钮宽高与 `ScrollRect` 偏移。 |
| **`UE-LC-05`** | 旧工程零磁盘污染与 `Play -> Stop` 隔离 | 打开不含 `ProjectSettings/LocalizationSettings.ron` 的旧工程打开并关闭 `Project Settings > Localization`：磁盘 **`0` 新建配置文件**；设编辑态 `preview_locale = Some("fr-FR")` 后执行 `Enter Play -> setLocale("zh-CN") -> Stop`：退出当帧恢复 `preview_locale == Some("fr-FR")` 且 `scene_dirty` 不变。 |
| **`UE-LC-06`** | `200 px` 极窄栏、`"::"` 冒泡与细线 `0` 圆角 | 设窗口 `880 × 640`、Inspector 宽 `iw = 200.0 px`（`inner_w = 184.0 px`），遍历 `StringTableInspector`、`Fold_UiText`、`Fold_UiDropdown` 与 `GameToolbar`（`w = 220..800 px`）：全树 `overflow_x == 0.0 px`、相邻交互节点零重叠、全部 `<= 4.0 px` 细条 `corner_radius == 0.0`、全部按钮／槽位内部展示子节点均包含 `"::"`。 |

### 6.3 临时产物路径与零残留清理纪律

- **无窗口自动化与原生桌面复验边界**：`LC-01 ~ LC-08` 与 `UE-LC-01 ~ UE-LC-06` 全部由 `--nographics --verify-localization` 及独立 `me-player --headless-capture` 无窗口完成；原生桌面会话仅在批次集成验收时抽检真实系统中文输入法候选窗在运行期 `setLocale` 瞬间的稳定性（记入 [testing-batches.md](../testing-batches.md)，严禁混入 `docs/designs/`）。
- **零缓存残留红线**：凡涉及修改 `.loctable.ron` 或保存场景的测试（如 `LC-07`、`UE-LC-01..03`），一律先将夹具复制至 `tmp/docs-artifacts/testing-batches/canvas-localization/run-$PID/` 隔离目录内执行，并在验证脚本 `finally` 块中强制递归删除该临时目录与临时 Player 包，严禁修改 Git 跟踪源夹具或向 `docs/` 写入任何截图、JSON 与日志。
