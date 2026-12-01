# 脚本挂载、字段检视与报错反馈界面 UE 规格

- **任务编号**：`task_594a2c41`
- **所属分期**：[unity-capability-roadmap.md](unity-capability-roadmap.md) Phase 3A（脚本组件创作与运行时闭环）
- **上游技术规格**：[script-component-lifecycle.md](script-component-lifecycle.md)（`task_cc7752c9`）
- **关联界面基准**：[unity-editor-alignment.md](unity-editor-alignment.md) · [canvas-2d-editor-ue.md](canvas-2d-editor-ue.md) · [canvas-render-modes-and-input-ue.md](canvas-render-modes-and-input-ue.md)
- **架构合规基线**：`scripts/check-arch.py`（`me-ui / me-asset` 零 ECS，`me-script / me-scene` 零 `serde_json`，单文件 `<= 600` 行）
- **本地原型示意图（不入库）**：
  - `tmp/docs-artifacts/script-component-lifecycle-ue/01-script-slots-and-fields.svg`
  - `tmp/docs-artifacts/script-component-lifecycle-ue/02-faults-orphans-and-console.svg`
  - `tmp/docs-artifacts/script-component-lifecycle-ue/03-play-stop-focus-and-narrow.svg`

---

## 1. 模块职责切分与挂载入口路径

### 1.1 单文件行数门禁与新增模块划分

当前 `crates/me-editor/src/state.rs`（`566` 行）、`asset_db.rs`（`571` 行）、`controls_ctx.rs`（`558` 行）、`control_actions.rs`（`545` 行）、`inspector_actions.rs`（`516` 行）均已逼近 `check-arch.py` 的 `600` 行软上限。实现脚本界面时禁止向上述大文件直接堆叠业务逻辑，统一拆分为以下独立子模块（每文件控制在 `<= 450` 行）：

| 模块路径 | 行数预算 | 核心职责 |
| --- | --- | --- |
| `crates/me-editor/src/script_ui_state.rs` | `<= 180` 行 | 定义 `ScriptUiState`（只读 Schema 缓存表、槽折叠集合、孤立字段抽屉展开态、输入草稿、当前活跃拾取器目标、高亮闪烁计时及 `ConsoleScriptOrigin` 日志源映射），在 `EditorState` 仅挂载单字段 `pub(crate) script_ui: ScriptUiState`。 |
| `crates/me-editor/src/inspector_script.rs` | `<= 420` 行 | 构建实体 `Inspector` 多脚本槽折叠区、9 类导出字段控件、覆写竖条、缺失脚本／语法错／运行期熔断横幅、类型冲突卡、孤立字段抽屉、`iw < 260px` 极窄折行布局，以及 `Project` 选中 `.js / .mjs / .ts` 时的脚本资产检视摘要。 |
| `crates/me-editor/src/inspector_script_actions.rs` | `<= 420` 行 | 处理 `Add Component > Scripts`、`.js` 资产拖拽挂载、槽位启停与上下调序、字段数值拖拽（Scrub）与文本提交、默认值重置、类型变更采纳、孤立字段清理，统一通过 `TransactionLog` 提交可撤销事务。 |
| `crates/me-editor/src/headless_script_ui.rs` | `<= 380` 行 | 承载 `--nographics --verify-script-lifecycle <输出目录>` 及多分辨率／`200px` 窄栏离屏布局与像素断言。 |
| `crates/me-editor/src/theme_ext.rs`（增量） | `+20` 行 | 扩展 `FocusedInput::InspectorScript`、`OpenMenu::{ScriptAssetPick, ScriptEntityPick, ScriptSlotMenu}`、`ColorTarget::ScriptField { slot_id: u32, field_name: String }` 及 `CompKind::ScriptSlot(u32)`。 |

- **命中冒泡硬约束（`controls_ctx.rs::resolve_hit`）**：所有按钮、折叠标题、选择框内部的纯装饰性图标、标签与状态胶囊，`UiNode.name` 必须包含 `"::"`（例如 `Fold_Script_1::lbl`、`ScriptEnable_1::ck`、`ScriptMenu_1::ic`），确保点击与悬停命中精确回溯至交互父节点。

### 1.2 脚本创建、挂载与检视入口

| 入口路径 | 触发控件 ID / 动作 | 交互结果与状态变更 |
| --- | --- | --- |
| **创建脚本资产** | `Assets > Create > JS Script (.js)`、`ProjCreateBtn`、`ProjectContext` 中的 `AssetCreate_Script` | 在当前 `assets/` 目录生成 ES Module 默认模板（含 `fields.speed` 与 `onAwake / onStart / onUpdate`），**同步生成配对 `.js.meta`（`ImporterKind::Script`）**，选中新资产并进入 `FocusedInput::ProjectRename` 内联重命名；确认后调用只读沙箱提取初始 Schema。 |
| **组件菜单挂载** | Inspector 底部 `OpenAddCompBtn`（`+ Add Component`）或顶栏 `Component > Scripts ▸` | 子菜单顶部提供过滤框 `ScriptMenuSearchInput`，下方依次列出：<br/>1) `AddScript_Empty`（`Empty Script Slot`，追加未赋值空槽）；<br/>2) `AddScript_Asset_<idx>`（工程 `assets/` 下全部 `.js / .mjs` 脚本，右侧灰字展示相对目录）；<br/>3) 分隔线后 `AddScript_CreateAndAttach`（`+ New JS Script…`，在 `assets/scripts/` 创建 `.js + .js.meta` 并立即挂载到当前选中实体）。<br/>无选中实体时菜单项置灰并显示 `Select a GameObject first`。 |
| **从 Project 拖拽 `.js / .mjs`** | 从 `ProjItem_<idx>` 或 `AssetRow_<idx>` 拖拽释放 | 按落点区分四种行为（均记 1 条 `TransactionBatch`）：<br/>1) 落于 `HierRow_<entity_bits>`：向目标实体末尾追加绑定 `(Some(guid), rel_path)` 的新 `ScriptSlot`；<br/>2) 落于 `InspectorBody` 空白区或 `OpenAddCompBtn`：向当前检视实体（支持 `🔒 Lock Inspector` 锁定态）末尾追加新 `ScriptSlot`；<br/>3) 落于已有槽的 `ScriptAssetPick_<slot_id>`：替换该槽脚本资产，保留同名同类型已存字段，未匹配旧字段转入该槽 `Orphaned Saved Fields`；<br/>4) 落于类型为 `"asset"` 的字段框 `ScriptField_Asset_<slot_id>_<name>`：赋值给该 `AssetRef` 字段。<br/>若拖入越界或非法路径，拒绝挂载并在 `Console` 输出 1 条 `WARN`（`InvalidScriptPath`）。 |
| **锁定 Inspector 拖拽实体引用** | 开启 `InspLockBtn` 后从 `Hierarchy` 拖拽 `HierRow_<bits>` 落于 `ScriptField_Entity_<slot_id>_<name>` | 将被拖实体的同场景 `stable_id` 写入 `ScriptFieldValue::EntityRef(Entity(stable_id))`，记 1 条事务。未锁定 Inspector 时点击 `ScriptField_Entity_<slot_id>_<name>` 通过弹窗列表搜索拾取。 |
| **Project 脚本资产检视** | `FocusPanel::Project` 单击选中 `.js / .mjs / .ts`（且 `!state.inspector_locked`） | 在 `AssetInspMeta` 展示路径、`GUID`、文件大小，提供 `AssetOpenScriptExternalBtn`（`Open in External Editor`）与 `AssetReloadSchemaBtn`（`Reload Schema`）；中部新增 `ScriptSchemaCard` 只读列出检测到的生命周期钩子与 `fields`（名称、类型、默认值）；底部保留前 14 行 `AssetCodePreview`。选中 `.ts` 时提示 `TypeScriptTranspilerUnavailable (Phase 3B reserved)`。 |

---

## 2. Inspector 多槽布局、启停排序与字段编辑撤销

### 2.1 标准面板布局与层级结构

`ScriptComponents` 各槽位紧接在 `build_extended_components` 之后、`InspAddSep`（`+ Add Component` 分隔线）之前渲染。同一实体允许挂载 `0..N` 个脚本槽（包括重复挂载同一 `.js` 模块的不同参数实例），每个槽拥有独立的折叠头、启用开关、排序按钮、`⋮` 菜单与字段体：

```text
Inspector (标准宽度 340px)                                              [🔒]
[✓] Mover_Actor                                              [ ] Static
Tag [ Untagged        ▾ ]    Layer [ Default (0)          ▾ ]
▸ Transform                                                              ⋮
▸ [✓] Sprite Renderer                                                    ⋮
──────────────────────────────────────────────────────────────────────────
▾ [✓] 📄 CounterMover (Script)              [Slot #1 · 0]  [▲] [▼] [⋮]
    Script               [ 📄 CounterMover.js        ▾ ] [Locate] [Open]
    ────────────────────────────────────────────────────────────────────
    autoLoop             [✓]
    spawnCount           [ 12                        ] [−] [+] [↺]
  ┃ stepPerFrame         [ 0.10                          ⇄ ] [↺]
    bounds               [ X -4.0        ] [ Y 4.0         ] [↺]
    spawnOffset          [ X 0   ] [ Y 1.5 ] [ Z 0   ]       [↺]
    tintColor            [ ████████████████ #1AD973FF      ] [↺]
  ┃ tagPrefix            [ Live                    4/16384B] [↺]
  ┃ statusLabel          [ 🎯 Script_StatusText (#11) ▾ ] [Locate] [↺]
    waveConfig           [ 📄 Wave01.ron             ▾ ] [Locate] [↺]
──────────────────────────────────────────────────────────────────────────
▸ [ ] 📄 ClickRelay (Script)         [Slot #2 · Disabled]  [▲] [▼] [⋮]
──────────────────────────────────────────────────────────────────────────
▾ [✓] 📄 Script (Unassigned)                [Slot #3 · 2]  [▲] [▼] [⋮]
    Script               [ None (Script Asset) — Pick or drop .js  ▾ ]
    Unassigned slot is skipped silently during Play Mode.
──────────────────────────────────────────────────────────────────────────
                     [ ＋ Add Component ]
```

### 2.2 槽位启停（`enabled`）、确定性排序与 `⋮` 菜单

1. **槽标题栏（`28px` 高，`Fold_Script_<slot_id>`）**：
   - **折叠开关**：点击标题空白处或左侧 `▾ / ▸` 切换该槽展开／收起（按 `(entity_bits, slot_id)` 存入 `script_ui.folded_slots`，新建槽默认展开）。
   - **启用复选框（`ScriptEnable_<slot_id>`，`16×16`）**：绑定 `ScriptSlot.enabled`。
     - `enabled == true`：勾选填充 `pk::PINK`（`#F0507A`），图标着 `pk::IC_CODE` / `pk::OK`，标题着 `pk::HI`（`#E7E7E7`），徽标显示 `Slot #<slot_id> · <下标>`。
     - `enabled == false`：复选框未勾选，图标降为 `pk::DIM`（`#5E5E5E`），标题降为 `pk::MUTED`（`#8B8B8B`），徽标显示 `Slot #<slot_id> · Disabled`。**编辑态下展开仍允许预先编辑各字段与更换脚本**；运行态下不触发 `onEnable / onStart / onFixedUpdate / onUpdate / onCanvasClick`。
     - **实体非激活提示**：当 `SceneHierarchy::is_active(entity) == false`（自身或祖先取消了 `InspActiveToggle`）时，在首个脚本槽上方展示单行灰字提示 `Inactive in Hierarchy · onAwake defers until entity becomes active`。
2. **槽位排序与执行顺序映射**：
   - 同实体严格按 `ScriptComponents.slots` 数组下标 `0..len` 升序执行 `onAwake / onEnable / onStart / onFixedUpdate / onUpdate / onCanvasClick`，Stop 或销毁时按 `len-1..=0` 逆序执行 `onDisable / onDestroy`。
   - 标题右侧提供 `ScriptMoveUp_<slot_id>`（`▲`，`idx == 0` 时置灰禁用）与 `ScriptMoveDown_<slot_id>`（`▼`，`idx + 1 == len` 时置灰禁用），点击或聚焦槽头按 `Alt+Up / Alt+Down` 交换相邻槽下标（`slot_id` 保持不变），写入 1 条 `move_script_slot` 事务。
3. **槽上下文菜单（`ScriptMenu_<slot_id>`，`OpenMenu::ScriptSlotMenu`）**：
   - `ScriptCtx_Reset`：`Reset Fields to Script Defaults`（清空当前槽全部与当前有效 Schema 匹配的覆写值，保留未决孤立字段或单独通过 Prune 清理；语法错／缺脚本时禁用）。
   - `ScriptCtx_MoveUp` / `ScriptCtx_MoveDown`：`Move Up (Alt+Up)` / `Move Down (Alt+Down)`。
   - `ScriptCtx_Locate`：`Locate Script in Project`（展开 `Project` 对应目录并高亮脚本文件）。
   - `ScriptCtx_OpenExt`：`Open Script in External Editor`（调用系统默认关联程序打开该相对路径文件；文件缺失时禁用）。
   - `ScriptCtx_Copy` / `ScriptCtx_PasteValues` / `ScriptCtx_PasteNew`：复制单槽 `ScriptSlot` 快照、粘贴覆盖当前槽字段值、粘贴追加为新槽（重分配新 `slot_id`）。
   - `ScriptCtx_Remove`：`Remove Script Slot (Del)`（移除该槽；若 `slots` 变空可同步移除空 `ScriptComponents` 或保留空容器，序列化时 `skip_serializing_if = "Vec::is_empty"` 保证落盘一致）。

### 2.3 九类可序列化字段控件、校验与覆写反馈

只读 Schema 提取器在 `16 MiB` 内存上限、`50 ms` 看门狗沙箱中读取 `export default.fields`（按文件 `content_blake3` 缓存，零编辑态业务副作用）。当已存 `ScriptSlot.fields` 中某字段值与脚本声明 `default`（未声明时取类型缺省值）不同时，行首绘制 **`3px` 宽 `pk::PINK`（`#F0507A`）覆写竖条**，并点亮行尾 `[↺]` 重置按钮 `ScriptFieldReset_<slot_id>_<name>`（与默认值一致时按钮呈 `pk::DIM` 禁用态）：

| Schema `type` | `ScriptFieldValue` | 控件结构与 `UiNode` ID 规范 | 缺省值与输入边界校验 |
| --- | --- | --- | --- |
| `"bool"` | `Bool(bool)` | `checkbox_box`：`ScriptField_<s_id>_<name>` | 缺省 `false`。单击或按 `Space` 切换布尔值。 |
| `"i32"` | `I32(i32)` | 可横向拖拽（Scrub）+ 点击输入整数框 `ScriptField_<s_id>_<name>`，附步进按钮 `ScriptDec_<s_id>_<name>`（`−`）/ `ScriptInc_<s_id>_<name>`（`+`） | 缺省 `0`。仅接受整数文本或浮点截断；超出 `i32::MIN..=i32::MAX` 时钳制到边界并提示 `Clamped to i32 range`。 |
| `"f32"` | `F32(f32)` | Scrub 拖拽 + 文本输入框 `ScriptField_<s_id>_<name>`（沿用 `fmt_num` 格式化） | 缺省 `0.0`。强制校验 `v.is_finite()`；输入 `NaN / Inf / 非法字符` 时拒绝提交，红框闪烁 `1.2 s` 并恢复原值。 |
| `"vec2"` | `Vec2([f32; 2])` | 双轴输入框 `ScriptField_<s_id>_<name>_X`（红标 `X`）、`_Y`（绿标 `Y`） | 缺省 `[0.0, 0.0]`。每分量独立校验 `is_finite()`。 |
| `"vec3"` | `Vec3([f32; 3])` | 三轴输入框 `ScriptField_<s_id>_<name>_X`（`X`）、`_Y`（`Y`）、`_Z`（蓝标 `Z`） | 缺省 `[0.0, 0.0, 0.0]`。每分量独立校验 `is_finite()`。 |
| `"color"` | `Color([f32; 4])` | `color_swatch_btn`：`ScriptField_<s_id>_<name>`（展示不透明色块预览 + 右侧 `#RRGGBBAA` 十六进制标签），点击打开 `ColorPicker` | 缺省 `[1.0, 1.0, 1.0, 1.0]`。sRGB RGBA 每通道有限且钳制至 `[0.0, 1.0]`。 |
| `"string"` | `Str(String)` | 单行文本输入框 `ScriptField_<s_id>_<name>`（支持中英文 IME `ime_preedit`），聚焦时右侧显示 `<bytes>/16384B` 计数 | 缺省 `""`。UTF-8 字节上限 `16384`；粘贴或输入超限时拒绝追加并闪烁红框提示 `Max 16384 UTF-8 bytes`。 |
| `"entity"` | `EntityRef(ScriptEntityRef)` | 下拉拾取框 `ScriptField_Entity_<s_id>_<name>` + `ScriptFieldPing_<s_id>_<name>`（`Locate`） | 缺省 `Unassigned`（显示 `None (Entity)`）。弹窗支持搜索并列出同场景存活实体的 `<SceneName> (#<stable_id>)`；点击 `Locate` 在 `Hierarchy` 滚动并闪烁目标行。 |
| `"asset"` | `AssetRef { guid, path }` | 下拉拾取框 `ScriptField_Asset_<s_id>_<name>` + `ScriptFieldPing_<s_id>_<name>`（`Locate`） | 缺省 `None (Asset)`。仅允许工程根内安全相对路径，优先写入资产 `.meta` 的 `AssetGuid`；点击 `Locate` 在 `Project` 定位该资产。 |

### 2.4 `TransactionLog` 撤销／重做（Undo / Redo）规则

1. **单次操作对应单条事务**：
   - 添加空槽／挂载脚本／创建并挂载：`label = "add_script_slot"`。
   - 移除脚本槽：`label = "remove_script_slot"`。**删除槽位绝不回退单体的 `next_slot_id` 计数器**；执行 `Ctrl+Z` 时按原下标恢复原 `slot_id`、原脚本引用及全部已存字段（含孤立字段与类型冲突备份）。
   - 切换 `enabled`、切换 `Script` 资产、上下移动槽序、单字段 `[↺]` 重置、整槽 `Reset Fields`、孤立字段 `[Remove] / [Prune All]`、类型冲突 `[Adopt Default]`：各自独立生成 `1` 条 `TransactionBatch`（基于 `SceneOp::SetScripts { entity_bits, before, after }` 完整前后快照，实现简单、零状态漂移且完全确定）。
2. **连续拖拽与文本草稿合并**：
   - **数值 Scrub 拖拽与拾色器拖拽**：`PointerDown`（或打开 `ColorPicker`）时锁存 `before: Vec<ScriptSlot>`，拖拽移动期间实时写 `World` 供视口预览但不推撤销栈；`PointerUp`（或关闭 `ColorPicker`）若 `after != before`，合成为 **唯一 1 条** `TransactionBatch` 入栈并置 `scene_dirty = true`。拖拽中途按 `Esc` 立即写回 `before` 并丢弃本次拖拽（零事务、不改 `scene_dirty`）。
   - **键盘文本／数值输入（`FocusedInput::InspectorScript`）**：按 `Enter`、`Tab`、`Shift+Tab`、点击外部失焦或按 `Ctrl+P`（进入 Play）时校验草稿；仅当解析合法且与编辑前值不相等时推入 `1` 条 `TransactionBatch`；按 `Esc` 放弃草稿还原原值。
3. **被动检视零脏写守卫**：
   - 选中实体、展开脚本槽、沙箱解析出脚本新增字段并以 `schema.default` 渲染 UI 时，**禁止**隐式改写 `World` 的 `ScriptSlot.fields` 或将 `scene_dirty` 标为 `true`。仅当用户显式发生上述修改事务时才置脏场景。

---

## 3. 缺失脚本、孤立字段、类型变更与运行异常反馈（Inspector × Console）

### 3.1 四类异常与 Schema 漂移状态设计矩阵

| 异常／漂移场景 | 触发条件 | 数据保护硬规则 | Inspector 视觉与恢复控件 | Console 面板反馈 |
| --- | --- | --- | --- | --- |
| **1. 缺失脚本资产 / 越界路径**<br/>(`Missing Script` / `InvalidScriptPath`) | `script_guid` 与 `script_path` 均无法解析到工程内有效脚本文件，或侧车身份冲突 | **原样保留** `script_guid`、`script_path` 及 `ScriptSlot.fields` 全部条目，Save Scene 时原样写回 | 槽标题底色 `#2E1A1E`、红标 `✖ Missing (<FileName>)`；`Script` 选择框描红边 `pk::ERR`（`#F04D58`）；展开红色诊断卡展示原 `GUID` 与原路径，附 `[Rebind Script…]`（`ScriptRebind_<s_id>`）与 `[Remove Slot]`（`ScriptRemove_<s_id>`）；下方以**只读灰底框**列出全部已存字段键值。<br/>*注*：若 `script_guid` 命中被移动／重命名后的脚本但 `script_path` 过期，不标红，仅显示浅蓝提示 `Moved -> <new_path> (updates on Save)`。 | **Edit 态**：首次检视或加载场景时记 `1` 条 `WARN`。<br/>**Editor Play**：`begin_play_session` 记 `1` 条 `ERR`，仅该槽标为 `Faulted(AssetMissing)`，其余槽照常运行。<br/>**独立 Player**：启动预检输出实体／槽／路径并退出码 `1`。 |
| **2. 孤立字段**<br/>(`Orphaned Saved Fields`) | 脚本模块沙箱解析**成功**，且 `ScriptSlot.fields` 存在当前 `export default.fields` 未声明的字段名 | 未手动清理前在内存与 `.mscene.ron` 中**完整保留**，防止临时注释／改名脚本冲掉场景调参 | 槽标题右侧展示琥珀胶囊 `⚠ N Drift`（`pk::WARN` `#F5A524`）；槽底部渲染折叠抽屉 `Fold_ScriptOrphans_<s_id>`（`Orphaned Saved Fields (N)`，`N <= 4` 默认展开，`N > 4` 默认折叠），抽屉头附 `[Prune All]`（`ScriptOrphanPrune_<s_id>`），每行只读显示 `<name> : <type> = <val>` 与单行 `[Remove]`（`ScriptOrphanDel_<s_id>_<name>`）。清理操作均入 `TransactionLog` 可 `Ctrl+Z` 恢复。 | 不刷错误；仅当点击 `[Prune All]` 或 `[Remove]` 时记 `1` 条 `INFO`（`Pruned N orphaned field(s) on <Entity>#<slot>`）。 |
| **3. 字段类型变更**<br/>(`TypeMismatch`) | 脚本模块解析成功，同名字段 `<k>` 的已存变体类型 `T_saved` 与新声明类型 `T_new` 不一致 | 被动检视与保存时**不覆盖**已存 `T_saved` 值；Play 实例化向 JS `this.<k>` 注入 `T_new` 的 `schema.default` | 槽标题计入 `⚠ Drift` 计数；该字段行包裹琥珀色警示卡（底 `#282014`、框 `#F5A524`）：<br/>· 首行：`⚠ <name> · Type Changed (Declared: <T_new>)`<br/>· 次行：`Saved: <T_saved> (<val>) -> Runtime uses default: <def>`<br/>· 末行：以 `schema.default` 初始化的 `<T_new>` 编辑控件 + `[Adopt Default]`（`ScriptFieldAdopt_<s_id>_<name>`）。<br/>修改该控件或点 `[Adopt Default]` 提交 1 条可 `Ctrl+Z` 的替换事务。 | **Editor Play** 启动实例化时每个未决类型冲突记 `1` 条 `WARN`（指明实体、槽号、字段名、旧类型与回退默认值）。 |
| **4A. 编辑态语法／加载错**<br/>(`SyntaxError` / `ModuleEval` / `.ts` 未启用) | 编辑态只读沙箱提取 Schema 时遇到语法错、顶层异常、`>50 ms` 超时、`>16 MiB` OOM 或 `.ts` 扩展名 | **严禁把已存字段归入可清理孤立区**！隐藏／禁用 `[Prune All]`，保留上次有效 Schema 或以只读态展示全部已存字段 | 槽标题标红 `✖ Compile Error`（`.ts` 显示琥珀色 `⚠ TS Transpiler Unavailable`）；槽内顶部展示红色错误卡：`<ErrorKind> at <path>:<line>:<col>` + 错误摘要 + `[Jump to Console]`（`ScriptJumpConsole_<s_id>`）+ `[Reload Schema]`（`ScriptReload_<s_id>`）。 | 沙箱求值失败时记 `1` 条带行列号的 `ERR`（同一文件 `content_blake3` 未变时不重复刷屏）。 |
| **4B. 运行期异常／超时／OOM**<br/>(`RuntimeException` / `ExecutionTimeout` / `OutOfMemory`) | Play 期间 `onAwake / onEnable / onStart / onFixedUpdate / onUpdate / onCanvasClick / onDisable / onDestroy` 抛错、超 `50 ms` 看门狗或触及 `128 MiB` 上限 | **原子丢弃当次回调未提交的全部 `StagedScriptOps`**；仅将该槽标为本轮会话 `Faulted(...)` 永久停调后续钩子；同实体健康槽与全局回调继续运行；`Stop` 后清除 `Faulted` | 故障槽标题变红底 `#2E1A1E` 并挂胶囊 `✖ FAULTED · #<s_id>`；槽内展开运行故障卡，写明触发钩子、帧号、`message`、`file:line:col` 及状态说明 `Uncommitted writes rolled back · Halted until Stop`，附 `[Jump to Console]`。<br/>**同实体健康槽对比**：其余未故障激活槽标题展示绿标 `● ACTIVE · A·E·S`（`pk::OK` `#2FBF71`），直观体现槽级隔离。 | 记 **唯一 1 条** `ERR`（附完整 `StackFrameMapper` 堆栈）；若工具栏开启 `Error Pause`，完成当次回滚与熔断后**立即暂停在当前帧**（`is_paused = true`）。 |

- **失效实体／资产字段引用（`Broken EntityRef / AssetRef`）**：当 `"entity"` 字段值为 `ScriptEntityRef::Missing(id)`（目标实体已被删除）或 `"asset"` 字段文件缺失时，槽本身不熔断（JS 侧注入 `null` 或保留冻结路径对象），仅将该字段拾取框描 `pk::ERR` 红边并显示 `✖ Missing Entity (stable #<id>)` 或 `✖ Missing Asset (<FileName>)`，右侧提供重新拾取或 `[↺]` 清空为 `Unassigned`。

### 3.2 Console 面板堆栈展示与双向跳转规范

在现有 `crates/me-editor/src/console_panel.rs` 基础上补齐脚本结构化来源与双向定位能力：

1. **统一日志前缀与结构化元数据（`ScriptLogOrigin`）**：
   - 所有来自 `ctx.log.{info,warn,error}`、模块编译求值、生命周期异常、死循环看门狗与旧全局 `ScriptCallback` 的日志，消息首部统一带 `[Script <rel_path>#<slot_id>]`（无槽位的全局 `script_entry` 带 `[Script <rel_path>]`）。
   - `ConsoleEntry` 附带可选 `origin: Option<ScriptLogOrigin>`，记录 `entity_stable_id`、`entity_bits`、`entity_name`、`slot_id`、`script_path`、映射后顶层 `(line, col)`、触发钩子名与多行 `stack_trace`（经 `StackFrameMapper` 转换，杜绝匿名 `<eval>`）。
2. **防刷屏与 `Collapse` 折叠规则**：
   - 因异常槽在首次抛错后立即进入 `Faulted` 熔断态，同一槽运行期异常天然每轮 Play 仅输出 `1` 条 `ERR`。
   - `ctx.log.*` 执行每帧每槽 `64` 条硬限流；超出时同帧第 `65` 次调用仅输出 `1` 条 `WARN`（`Rate limit 64 logs/frame reached; remaining logs dropped this frame`）。
   - 开启 `Collapse`（`ConsoleCollapseBtn`）时，按 `(level, script_path, slot_id, message)` 聚合重复日志并在行尾显示 `xN` 计数胶囊；搜索框 `ConsoleSearchInput` 同时匹配消息正文、脚本路径与实体名称。
3. **底部堆栈详情窗格（`ConsoleDetailPane`）与一键跳转**：
   - 当 `Console` 面板高度 `h > 180px` 时，`ConsoleDetailPane` 高度自适应扩展至 `96px`（`140px < h <= 180px` 保持 `62px`，`h <= 140px` 自动收起），支持滚轮滚动查看完整多行堆栈。
   - 选中含 `ScriptLogOrigin` 的日志行时，详情区顶栏右侧渲染三枚动作按钮：
     - `ConsoleSelectOriginBtn`（`🎯 Select Entity & Slot`，仅当关联实体存活时启用）：自动打开／聚焦 `Hierarchy` 与 `Inspector`，选中该实体（若此前开启了 `InspLockBtn` 锁定其它实体，点击此按钮同步更新 `locked_entity` 至该故障实体），自动展开 `Fold_Script_<slot_id>`、将 `insp_scroll` 滚动至该槽顶部，并对该槽边框施加 `1.2 s` 粉色／红色脉冲高亮。
     - `ConsoleLocateScriptBtn`（`📄 Locate Script`）：在 `Project` 面板展开脚本所在目录并选中对应 `.js` 文件。
     - `ConsoleCopyStackBtn`（`📋 Copy Stack`）：将时间戳、实体槽位元数据、错误消息与完整堆栈复制到剪贴板。
   - **双击日志行快捷动作**：双击 `ConsoleRow_<idx>` 等价于执行 `ConsoleSelectOriginBtn`（若为无实体的模块级日志，则等价于 `ConsoleLocateScriptBtn`）。

---

## 4. Play / Pause / Step / Stop 会话交互与控件状态矩阵

### 4.1 会话阶段流转与编辑策略

```mermaid
flowchart LR
    Edit["Edit Mode<br/>(ScriptHost 禁用 · 只读沙箱提取 Schema · TransactionLog 撤销)"]
    Enter["Enter Play (Ctrl+P)<br/>提交活跃草稿 -> 快照备份 -> 新建干净 QuickJsVm -> onAwake/onEnable"]
    Play["Playing<br/>(TITLE_PLAY #281720 · 实时刷新字段 · 槽熔断隔离 · 禁存盘)"]
    Pause["Paused / Error Pause<br/>(冻结调度与看门狗 · 支持 Step 单帧推进)"]
    Stop["Exit Play / Stop (Ctrl+P)<br/>逆序 onDisable/onDestroy -> 销毁 VM -> 还原快照并重绑撤销栈"]

    Edit -->|"PlayButton / Ctrl+P / StepButton"| Enter
    Enter --> Play
    Play -->|"PauseButton / Ctrl+Shift+P / Error Pause"| Pause
    Pause -->|"PauseButton / Ctrl+Shift+P"| Play
    Pause -->|"StepButton / Ctrl+Alt+P (推进 1 帧)"| Pause
    Play -->|"PlayButton / StopButton / Ctrl+P"| Stop
    Pause -->|"PlayButton / StopButton / Ctrl+P"| Stop
    Stop --> Edit
```

1. **`Enter Play` 前置草稿收敛与干净 VM 重建**：
   - 点击顶栏 `PlayButton`、`StepButton` 或按 `Ctrl+P / Ctrl+Alt+P` 时，先自动提交当前处于 `FocusedInput::InspectorScript`（及 `InspectorName / InspectorNumber / InspectorCanvas`）的未确认合法草稿，非法草稿立即丢弃还原，随后再调用 `capture_scene_snapshot` 备份完整编辑态世界（含全部 `ScriptSlot`）与 `edit_transactions`。
   - 若开启 `Clear on Play`，在运行 `begin_play_session` **之前**清空旧日志，确保 `onAwake / onEnable` 首帧日志与首帧异常完整保留在 `Console` 中。
   - 每次进入 Play 强制销毁旧 `QuickJsVm` 并从磁盘重读最新 `.js` 源码构建新 VM，彻底消除跨轮次的 `globalThis` 状态残留或首轮 `Faulted` 标记。
2. **Play / Pause / Step 期间的检视与修改边界**：
   - **醒目运行态横幅**：顶栏切换为 `pk::TITLE_PLAY`（`#281720`），`InspectorContent` 首行常驻粉色横幅 `InspectorPlayNotice`（`Playing · Scene & Script edits revert on Stop`，暂停时显示 `Paused (Step #N) · Edits revert on Stop`）。
   - **允许的实时调试操作**：
     - 勾选／取消 `ScriptEnable_<slot_id>`：立即驱动运行期槽实例调用 `onDisable(ctx)` 或 `onEnable(ctx)`（若此前从未激活，首次变为有效激活时按状态机先补调一次 `onAwake(ctx)`）。
     - 调整已导出字段值（数值、布尔、文本、颜色、实体／资产引用）：即时更新运行期组件并将深拷贝新值同步写回活跃 JS 实例的 `this.<field>`（数组重克隆），方便运行中实时观察参数效果；`Stop` 时随临时世界一并丢弃。
   - **禁止的结构性操作（置灰只读）**：Play 期间禁用更换槽位 `Script` 资产路径、槽位上下调序（`▲/▼`）、添加／移除脚本槽、类型冲突 `[Adopt Default]` 及孤立字段 `[Remove] / [Prune All]`，悬停提示 `Stop Play Mode to modify script slot structure`。
   - **防误覆写场景文件守卫（`Ctrl+S` / `SaveSceneBtn`）**：`state.is_playing == true` 时拦截保存请求，绝不用运行态世界或残缺状态覆盖磁盘 `.mscene.ron`，在状态栏与 `Console` 记录 `1` 条 `WARN`：`Cannot save scene during Play Mode; exit Play Mode first`。
3. **`Exit Play (Stop)` 完整还原**：
   - 先对仍存活且 `awake_called == true && fault.is_none()` 的实例按逆序执行 `(currently_enabled ? onDisable : skip) -> onDestroy`，随即丢弃其暂存或运行态世界变更并销毁 `QuickJsVm`；
   - 从 `edit_snapshot` 还原全部实体、变换、UI 文本、精灵排序、`ScriptComponents` 列表，调用 `rebind_scene_entities` 重绑 `TransactionLog`，恢复 Play 前的 `scene_dirty`、`insp_scroll`、`viewport_tab` 与选中实体。

### 4.2 控件与字段全状态视觉规范矩阵

| 状态名称 | 背景色 (`fill_color`) | 边框色 (`border_color`) | 文本／图标色 | 触发条件与交互反馈 |
| --- | --- | --- | --- | --- |
| **Default（默认）** | `pk::INPUT` `#2A2A2A` | `pk::INPUT_BORDER` `#3A3A3A` | `pk::HI` `#E7E7E7` | 编辑态未覆写字段；`[↺]` 呈 `pk::DIM` 禁用。 |
| **Hovered（悬停）** | `pk::HOVER` `#2A2D2E` | `pk::MUTED` `#8B8B8B` | `pk::WHITE` `#FFFFFF` | 鼠标位于控件命中框内；Scrub 数值框显示双向调节提示。 |
| **Focused / Editing（聚焦输入）** | `pk::INPUT` `#2A2A2A` | `pk::PINK` `#F0507A` (`1.5px`) | `pk::WHITE` `#FFFFFF` | `FocusedInput::InspectorScript` 激活，渲染光标与 IME 预编辑串。 |
| **Overridden（已覆写默认值）** | 同 Default / Hover | 行首 `3px` `pk::PINK` 竖条 | 标签加亮 `pk::HI` | `saved_value != schema_default`；点亮右侧 `[↺]` 一键还原默认值。 |
| **Disabled Slot（槽已停用）** | 槽头 `#202020` | `#2B2B2B` | 槽头 `pk::MUTED`、图标 `pk::DIM` | `slot.enabled == false`；Edit 态槽内字段仍可改，Play 态不调度钩子。 |
| **Read-Only / Locked（只读锁定）** | `#222222` | `#303030` | `pk::MUTED` `#8B8B8B` | 缺失脚本保护字段、语法错保护字段，或 Play 期间被锁定的槽结构按钮。 |
| **Warning / Drift（漂移告警）** | `#2B2316` | `pk::WARN` `#F5A524` | `pk::WARN` `#F5A524` | `TypeMismatch` 字段卡与 `Orphaned Saved Fields` 抽屉。 |
| **Error / Faulted（错误熔断）** | `#2E1A1E` | `pk::ERR` `#F04D58` | `pk::ERR` `#F04D58` | 缺失脚本、失效实体／资产引用、编译语法错、运行期异常／超时／OOM 熔断槽及输入越界 `1.2 s` 闪烁。 |

---

## 5. 键盘焦点流转与窄窗口／200px 极窄栏自适应

### 5.1 键盘焦点环与快捷键路由

当 `state.focus_panel == FocusPanel::Inspector` 时，按 `Tab / Shift+Tab` 按以下确定性顺序在可见且未禁用的控件间流转（收起的脚本槽直接跳过槽体内部控件，不存在任何键盘焦点死胡同）：

1. 实体头部：`InspActiveToggle` → `InspEntityName` → `InspStaticToggle` → `InspTagPick` → `InspLayerPick` → 前置组件折叠头及字段；
2. 对于 `ScriptComponents.slots` 中按 `0..len` 排列的每个脚本槽 `s`：
   - `Fold_Script_<s>`（`Space / Enter` 折叠展开；`Alt+Up / Alt+Down` 移动该槽顺序；`Delete` 在未进入文本编辑时移除该槽）
   - `ScriptEnable_<s>`（`Space` 切换启停）
   - `ScriptMoveUp_<s>` → `ScriptMoveDown_<s>` → `ScriptMenu_<s>`（窄栏隐藏 `▲/▼` 时自动跳过）
   - 若该槽处于展开态（`open == true`）：
     - `ScriptAssetPick_<s>`（`Enter / Space` 打开脚本选择列表） → `ScriptLocate_<s>` → `ScriptOpen_<s>`（缺失脚本时流转至 `ScriptRebind_<s>` → `ScriptRemove_<s>`）
     - 按脚本 `fields` 声明顺序依次遍历每个字段输入控件（`vec2` 按 `X -> Y`、`vec3` 按 `X -> Y -> Z`）及其激活态的 `ScriptFieldReset_<s>_<name>`（若该字段处于 `TypeMismatch`，紧接遍历 `ScriptFieldAdopt_<s>_<name>`）
     - 若存在故障卡且可见：遍历 `ScriptJumpConsole_<s>` / `ScriptReload_<s>`
     - 若存在孤立字段抽屉：遍历 `Fold_ScriptOrphans_<s>` → `ScriptOrphanPrune_<s>` → 展开态下的各行 `ScriptOrphanDel_<s>_<name>`；
3. 末尾：`OpenAddCompBtn`（`Enter / Space` 打开 `Add Component` 菜单并自动聚焦 `ScriptMenuSearchInput`）。

| 快捷键 | 生效上下文 | 精确行为 |
| --- | --- | --- |
| `Tab` / `Shift+Tab` | `Inspector` 字段编辑或控件聚焦 | 提交当前合法输入草稿，焦点移至下一／上一可交互节点。 |
| `Enter` | 字段编辑 / 按钮或下拉聚焦 | 文本／数值框内确认提交并退出编辑态；按钮或下拉框上触发点击／展开菜单。 |
| `Esc` | 文本编辑 / Scrub 拖拽 / 弹窗菜单 | 文本编辑态丢弃草稿恢复原值；Scrub 拖拽中立即回滚初值；菜单打开时关闭菜单。 |
| `Ctrl+A` | `FocusedInput::InspectorScript` | 选中整段草稿（下次键入直接替换全文）。 |
| `Alt+Up` / `Alt+Down` | 焦点位于某脚本槽标题或槽内非文本控件 | 将当前脚本槽在同实体内上移／下移一位（`FocusPanel::Hierarchy` 时保持原有移动兄弟节点行为）。 |
| `Ctrl+Z` / `Ctrl+Y` | 非 Play 编辑态且无活跃文本输入 | 撤销／重做最近一条 `TransactionLog` 事务（Play 期间禁用场景编辑撤销栈覆写）。 |
| `Ctrl+P` / `Ctrl+Shift+P` / `Ctrl+Alt+P` | 全局（自动先收敛输入框草稿） | 切换 `Play / Stop`、切换 `Pause / Resume`、单步推进 `1` 帧 `Step`。 |
| `Ctrl+Shift+C` | 全局 | 打开并激活 `Console` 停靠面板。 |
| `Shift+Space` | 任意聚焦停靠面板 | 最大化／还原当前面板（在 `880×640` 小窗口下可一键全屏展开 `Inspector` 或 `Console`）。 |

- **单键工具冲突守卫**：当 `state.focused_input == FocusedInput::InspectorScript` 时，字母键 `Q / W / E / R / T / F / X / Z`、数字键 `1..7`、`Space` 与 `Delete / Backspace` 一律由当前文本输入框消费，严禁穿透触发 Scene 视口 Gizmo 切换、着色模式切换或删除选中实体。

### 5.2 多窗口尺寸与 `200px` 极窄栏布局规则

界面必须在 `1600×900`（`2 by 3` 同屏双视口）、`1024×720`（`Default` 默认布局）、`880×640`（紧凑小窗）以及将 `Inspector` 拖拽收窄至 **`200px` 逻辑宽度**时保持零控件重叠、零横向溢出截断、全部按钮命中宽度 `>= 20px`：

1. **槽标题栏自适应（断点 `iw < 240px`）**：
   - 当 `iw >= 240px`：完整显示 `▾` + `[✓]` + `📄 <Name> (Script)` + `Slot #<s>` 胶囊 + `[▲][▼][⋮]`。
   - 当 `iw < 240px`（含 `200px` 极窄态）：自动收起行内 `[▲]`、`[▼]` 按钮与 `(Script)` 后缀（上下调序仍可通过 `⋮` 菜单与 `Alt+Up/Down` 完成），保留 `▾`（`12px`）+ `[✓]`（`14px`）+ 单行省略标题 `<Name>… #<s>`（或红点 `✖`／黄点 `⚠` 紧凑状态标）+ 右侧固定 `22×22` `[⋮]` 菜单钮，确保标题文本区始终留有 `>= 96px` 可读宽度。
2. **字段属性行折行堆叠（断点 `iw < 260px`）**：
   - 当 `iw >= 260px`：采用标准左右分栏 `prop_row`（左 `LABEL_W = 96px` 标签 + 右弹性输入区 + `[↺]`）。
   - 当 `iw < 260px`（含 `200px` 极窄态）：切换为上下堆叠 `stacked_prop_row`（上行 `16px` 高显示字段名与浅灰类型注记，下行 `24px` 高全宽铺满输入控件与右侧 `22×24` `[↺]` 钮；左侧 `3px` 粉色覆写竖条贯穿整组 `42px` 高度）：
     - `Script`、`entity`、`asset` 选择行的文字按钮 `[Locate]`、`[Open]` 自动收敛为 `22×24` 纯图标按钮（`ic::SEARCH`、`ic::EXTERNAL_LINK`）；
     - `vec2` 与 `vec3` 拆分为**每轴独占一行**（`22px` 高全宽 `X` 行、`Y` 行、`Z` 行），彻底杜绝三列挤压导致数值不可读；
     - `Missing Script`、`SyntaxError`、`RuntimeException`、`TypeMismatch` 与 `Orphaned Saved Fields` 卡片正文自动多行折行（`wrap`），底部恢复按钮（`[Rebind Script…]`、`[Jump to Console]`、`[Adopt Default]`、`[Prune All]`、`[Remove]`）改为全宽或两列自适应按钮；
     - 纵向高度增加后统一由 `InspectorBody` 的 `insp_scroll` 滚轮滚动承载，也可按 `Shift+Space` 临时最大化 `Inspector`。
3. **`880×640` 窄窗下的 `Console` 面板自适应**：
   - 当 `ConsoleBody` 宽度 `cw < 520px` 时，工具栏 `Collapse`、`Clear on Play`、`Error Pause` 从长文本按钮自动切换为紧凑短签／图标胶囊（`Col`、`ClrPlay`、`ErrPause`），搜索框收缩至 `100px`，保证右侧 `Info / Warn / Error` 三枚计数胶囊永远不被挤出视口。
   - 当 `ConsoleDetailPane` 宽度 `< 640px` 时，详情顶栏右侧动作按钮缩为紧凑文案 `[🎯 Entity]`、`[📄 Script]`、`[📋 Copy]`。

---

## 6. 后台可复现走查步骤与逐项验收清单

### 6.1 后台无窗口与离屏 UI 复现命令

实现阶段除执行上游规格 [script-component-lifecycle.md](script-component-lifecycle.md) 第 6.3 节的 `--nographics --verify-script-lifecycle` 与 `me-player` 定量像素检验外，同步提供离屏编辑器界面快照走查（全部临时产物输出至 `tmp/docs-artifacts/script-component-lifecycle-ue/`，严禁写入 `docs/`）：

```powershell
$out = 'tmp/docs-artifacts/script-component-lifecycle-ue/verify'
New-Item -ItemType Directory -Force -Path $out | Out-Null

cargo test --locked -p me-asset -p me-script -p me-scene -p me-ui-bridge -p me-editor -p me-player
cargo build --locked --release -p me-editor -p me-player

$editor = '.\target\release\me-editor.exe'

# 1) 执行生命周期、字段撤销、孤立字段保护、异常回滚隔离与重复 Play/Stop 自动化断言
& $editor --nographics --verify-script-lifecycle "$out/lifecycle" | Tee-Object -FilePath "$out/lifecycle.log"
if ($LASTEXITCODE -ne 0) { throw "verify-script-lifecycle failed ($LASTEXITCODE)" }

# 2) 导出多分辨率与 200px 极窄 Inspector 离屏界面走查图（1600x900 / 1024x720 / 880x640 / 200px 窄栏）
& $editor --verify-script-ui "$out/ui" | Tee-Object -FilePath "$out/ui-verify.log"
if ($LASTEXITCODE -ne 0) { throw "verify-script-ui failed ($LASTEXITCODE)" }
```

`--verify-script-ui <dir>` 在离屏 `OffscreenCaptureTarget` 上依次驱动真实 `UiTree` 布局与点击／键入事件，输出并断言以下 5 张关键状态图及几何指标：

1. `01_edit_multislot_1600x900.png`：`2 by 3` 布局（`1600×900`）选中 `Mover_Actor`，展示同实体双槽（`FaultyThrower` + `CounterMover`）、覆写粉色竖条、`EntityRef` 绑定与底部 `Console`。
2. `02_drift_missing_orphan_type_1024x720.png`：`Default` 布局（`1024×720`）展示 `Missing Script`（保留 GUID／路径与只读字段）、`TypeMismatch` 琥珀警示卡与 `Orphaned Saved Fields` 抽屉。
3. `03_play_fault_and_console_stack_1600x900.png`：Play 推进至第 `2` 帧触发 `Error Pause`，同实体槽 1 显示红色 `FAULTED · #1` 与回滚说明，槽 2 显示绿色 `ACTIVE · A·E·S`；底部 `Console` 选中 `BoomFrame2` 错误行并展开完整文件名行列号堆栈与 `[Select Entity & Slot]` 按钮。
4. `04_after_stop_restored_1024x720.png`：点击 `Stop` 后顶栏褪去播放染色，全部字段、文本、实体坐标与 `scene_dirty == false` 完整还原。
5. `05_narrow_200px_inspector_880x640.png`：`880×640` 窗口且 `Inspector` 逻辑宽度固定为 `200px`，验证紧凑槽头、上下折行标签、`vec3` 单轴分行、多行折行错误卡与 `Console` 紧凑工具栏无任何横向越界或节点重叠。

### 6.2 实现后界面审核逐项检查表（`S1`–`S12`）

程序提交实现后，界面审核对照本表逐项核验：

| 编号 | 走查维度 | 具体核验判据（通过标准） |
| --- | --- | --- |
| **S1** | **创建与配对 `.meta`** | `AssetCreate_Script` 与 `AddScript_CreateAndAttach` 创建 `.js` 时同步写出 `ImporterKind::Script` 的 `.js.meta`，`npm.cmd run check:asset-meta` 零报错。 |
| **S2** | **多入口挂载与多槽重排** | `Component > Scripts`、`+ Add Component > Scripts`、从 `Project` 拖 `.js` 到 `Hierarchy` 行或 `Inspector` 均可挂载；同实体挂 2 个以上脚本槽时，`[▲]/[▼]` 与 `Alt+Up/Down` 正确交换下标且保留各自 `slot_id`。 |
| **S3** | **9 类字段渲染与校验** | `bool / i32 / f32 / vec2 / vec3 / color / string / entity / asset` 全部可检视与编辑；`NaN/Inf` 与超 `16384B` 字符串被拦截并闪红回退；偏离默认值的字段显示左侧 `3px` 粉色覆写条与可用 `[↺]` 重置钮。 |
| **S4** | **单事务 Undo / Redo** | Scrub 连续拖拽释放仅产生 `1` 条撤销事务；字段文本回车、槽启停、槽调序、移除槽（含恢复原 `slot_id` 与孤立字段）、清理孤立项、采纳新类型默认值均支持 `Ctrl+Z / Ctrl+Y` 精确往返；被动选中检视绝不标脏场景。 |
| **S5** | **缺失脚本无损保护** | 删除或移走被引用 `.js` 后，Inspector 标红显示 `Missing (<name>)` 并完整保留原 `GUID`、原路径及只读已存字段；点击 `Save Scene` 不丢失数据；点击 `[Rebind Script…]` 重绑后同名同类型字段自动恢复可编辑。 |
| **S6** | **孤立字段与语法错防误删** | 脚本删减字段后旧值进入 `Orphaned Saved Fields` 抽屉，未清理前保存场景原样保留；当脚本存在 `SyntaxError` 或求值错误时，严禁将已存字段标为可清理孤立项，`[Prune All]` 处于隐藏或禁用保护态。 |
| **S7** | **字段类型变更反馈** | 脚本修改已有字段类型时，Inspector 显示琥珀色 `TypeMismatch` 卡（对比已存旧类型值与新声明默认值），被动检视不覆盖旧值，点击 `[Adopt Default]` 或新控件赋值后可 `Ctrl+Z` 退回旧值。 |
| **S8** | **运行期异常隔离与原子回滚** | Play 第 `2` 帧 `FaultyThrower.js` 抛错时，未提交的 `ctx.setText("DIRTY_UNCOMMITTED")` 被完整回滚；槽 1 显示红色 `FAULTED` 且后续帧零重复刷屏；同实体槽 2 `CounterMover.js` 保持绿色 `ACTIVE` 继续每帧移动实体。 |
| **S9** | **死循环看门狗与 OOM 隔离** | `while(true){}` 脚本在 `~50 ms` 被强制中断并标为 `Faulted(ExecutionTimeout)`，编辑器 UI 帧率保持流畅响应，健康槽不受影响。 |
| **S10** | **Console 堆栈与双向定位** | `Console` 正确聚合计数、支持 `Clear on Play` 与 `Error Pause`（异常回滚后即刻暂停在故障帧）；底部详情区展示规范相对路径行列号堆栈；双击错误行或点 `[Select Entity & Slot]` 自动选中实体并展开滚动至对应故障槽。 |
| **S11** | **Play / Pause / Step / Stop 闭环** | 进入 Play 自动收敛未回车输入草稿，Play 期间拦截 `Ctrl+S` 覆写磁盘场景并锁死槽结构按钮；`Step` 每次推进 `1` 帧；`Stop` 后实体变换、UI 文本、脚本槽与 `scene_dirty` 100% 恢复；再次 `Play` 重建全新 VM 无首轮残留。 |
| **S12** | **键盘无死角与 200px 窄栏** | 文本输入聚焦时不误触 `W/E/R/T/F/Delete` 全局快捷键；`Tab / Shift+Tab` 可遍历全部脚本槽控件；在 `880×640` 窗口及 `200px` 宽 `Inspector` 下，槽头收起 `▲/▼`、标签上下折行、`vec2/vec3` 单轴分行、错误卡多行折行，所有交互节点实测 `width >= 20px` 且零横向溢出。 |
