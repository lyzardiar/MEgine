# Canvas 富文本链接编辑（UiText / UiTextLinks）与 Game 命中反馈 UE 规范

- **文档路径**：`docs/designs/canvas-text-links-ue.md`
- **关联任务**：`task_0b1e1f92`（前置界面 UE 设计与实现后界面走查基准）
- **上游系统规格**：[canvas-text-links.md](canvas-text-links.md)（`task_54170094`，提交基线 `1350946`）
- **关联界面基线**：[canvas-font-assets-ue.md](canvas-font-assets-ue.md) · [canvas-localization-ue.md](canvas-localization-ue.md) · [canvas-mask-scroll-input-ue.md](canvas-mask-scroll-input-ue.md) · [canvas-content-fit-ue.md](canvas-content-fit-ue.md) · [canvas-group-ue.md](canvas-group-ue.md) · [script-component-lifecycle-ue.md](script-component-lifecycle-ue.md) · [prefab-instance-overrides-ue.md](prefab-instance-overrides-ue.md)
- **源码衔接锚点**：[inspector_2d.rs](../../crates/me-editor/src/inspector_2d.rs) · [inspector_2d_actions.rs](../../crates/me-editor/src/inspector_2d_actions.rs) · [inspector_canvas_controls.rs](../../crates/me-editor/src/inspector_canvas_controls.rs) · [appearance.rs](../../crates/me-editor/src/inspector_canvas_controls/appearance.rs) · [canvas_transaction.rs](../../crates/me-scene/src/canvas_transaction.rs) · [text_edit.rs](../../crates/me-ui/src/text_edit.rs) · [check-arch.py](../../scripts/check-arch.py) · [check-frost-asset-meta.py](../../scripts/check-frost-asset-meta.py)
- **写作准则**：ASD-STE100（主动语态、单句单一规则、受控术语唯一、零歧义）

---

## 0. 模块切分、视觉令牌与视口／输入框隔离铁律

### 0.1 架构预算与高水位文件零净增门禁

所有新增与修改代码必须通过 `python scripts/check-arch.py` 检查（退出码 `0`，新增软上限告警 `0`）。高水位文件 `controls.rs`、`scene_ops.rs`、`transaction.rs`、`panels.rs`、`state.rs`、`control_actions.rs`、`main.rs` 与 `text.rs`（`587` 行）禁止堆叠链接界面逻辑。编辑器侧职责按表 0-1 拆分：

| 模块路径 | 行数预算 | 核心职责边界 |
| :--- | :---: | :--- |
| `crates/me-editor/src/inspector_text_links.rs`（新增） | `<= 340` 行 | 在 `Fold_UiText` 扩展 `Rich Text` 开关、标记快捷插入栏与 `ParsedLinkSpan`／`RichTextDiagnostic` 诊断卡；构建独立 `Fold_UiTextLinks` 样式与 `On Link Click ()` 绑定编辑器、`Scene · 2D` 逐行热区辅助框、Play 态遥测卡及 `200 px` 极窄栏折行布局。 |
| `crates/me-editor/src/inspector_text_links_actions.rs`（新增） | `<= 280` 行 | 处理 `Add2D_TextLinks` 对称依赖补齐、`<link>` 快捷包裹与剥离、回调目标拾取与一键清除、四态颜色拖拽单事务合并、`Reset2D_TextLinks` 与 `Remove2D_TextLinks`。 |
| `crates/me-editor/src/headless_canvas_text_links.rs`（新增） | `<= 360` 行 | 承载 `--nographics --verify-canvas-text-links <report_path>`，覆盖绑定与清除、长文案跨行、`200 px` 窄栏、单步撤销、`P-01..P-12` 异常定位及 `LK-01..LK-10` 双分辨率对账。 |
| `crates/me-editor/src/inspector_canvas_controls/appearance.rs` | `<= 150` 行 | 在既有 `badges(world, e)` 追加 `Links`／`!Links` 行尾徽标，保持 `panels.rs` 与 `state.rs` 零净增行。 |
| `canvas_menus.rs` / `inspector_2d.rs` / `inspector_2d_actions.rs` | 各 `<= 580` 行 | 各仅执行 `1` 至 `3` 行薄委托接入。 |

### 0.2 文本链接视觉与状态色彩令牌表

| 视觉元素 | 默认色值／令牌 | 渲染与合成规则 |
| :--- | :--- | :--- |
| **Hierarchy 行尾徽标** | • 正常有效 `"Links"`：`[0x162C3BFF, 0x38BDF8FF, 0x7DD3FCFF]`<br/>• 含标签语法告警或绑定断链 `"!Links"`：琥珀 `[0x3B2E1AFF, 0xD29922FF, 0xF2CC60FF]`<br/>• `!interactable` 禁用态 `"Links"`：暗灰 `[0x23272EFF, 0x4B5263FF, 0x7F8796FF]` | 挂载 `UiTextLinks`（或 `rich_text == true` 且含 `<link>`）时由 `appearance::badges` 输出。 |
| **链接常态色 `normal_color`** | `[0.25, 0.72, 1.00, 1.00]`（`#40B8FF`） | 未内嵌 `<color>` 时直接用于字形与下划线；内嵌 `<color=C>` 时 Normal 态保留 `C.rgb`。 |
| **链接悬停色 `hovered_color`** | `[0.55, 0.86, 1.00, 1.00]`（`#8CDCFF`） | 指针命中任一可见分片时，**同一 `(entity, span_index)` 的全部跨行字形与下划线分片同步高亮**。 |
| **链接按下色 `pressed_color`** | `[0.16, 0.50, 0.82, 1.00]`（`#2980D1`） | `ActiveLinkPress` 存活期间同步作用于该 `span_index` 的全部分片；一旦触发 `I-1..I-8` 取消，**当帧立即退回**常态或悬停色。 |
| **链接禁用色 `disabled_color`** | `[0.55, 0.58, 0.62, 0.65]` | 当 `!links.interactable` 或祖先 `CanvasGroup` 令 `effective_interactable == false` 时常驻显示。 |
| **逐行实线下划线** | 厚度默认 `1.5` 逻辑像素（钳制 `[0.5, 8.0]`） | 沿每个 `LinkHitSegment` 的 `underline_y = (baseline + 1.0).min(top + height - thickness)` 逐行提交，随旋转与遮罩同步裁剪。 |
| **`Scene · 2D` 逐行分片辅助框** | 常态青色 `#38BDF8BF`（`1.0 px`）；Inspector 悬停／定位某 `span` 时品红 `pk::PINK` `#F0507A`（`1.5 px`） | `corner_radius: 0.0`；仅在 `Scene · 2D`（`view_id = 0, show_gizmos = true, !is_playing`）选中该文本实体时显示。 |

### 0.3 自绘控件、视口纯净与输入框隔离三条强制铁律

1. **装饰子节点 `"::"` 冒泡与细几何 `corner_radius: 0.0` 铁律**：所有按钮、色块、分片芯片、占位符按钮内部的图标与文本节点 ID 必须包含 `"::"`；所有 `<= 4.0 px` 分隔线、错误卡左侧 `3 px` 竖条与 `Scene · 2D` 分片辅助框必须显式设置 `corner_radius: 0.0`。
2. **`Game` 视口与 `me-player` 绝对纯净铁律**：`Scene · 2D` 逐行 `LinkHitSegment` 线框仅在 `view_id = 0` 绘制，**严禁进入 `Game`（`view_id = 2`）或 `me-player`（`view_id = 1`）渲染目标**；运行态状态变色仅在渲染提取期合成，**严禁回写 `World` 中 `UiText.color` 或 `UiText.text` 作者字段**。
3. **`UiInputField` 强制纯字面量隔离铁律**：凡作为 `UiInputField.text_entity` 或 `placeholder_entity` 的 `UiText` 实体，运行期一律强制按纯字面量渲染与选区定位，Inspector 明确锁定提示并禁用链接交互，严禁吞吃文本输入光标点击与拖选。

---

## 1. 组件挂载入口、`UiText` 协同与对称撤销规范

### 1.1 挂载入口与自动依赖补齐契约

在 `Component > UI`、`+ Add Component > UI` 以及 `Fold_UiText` 内联引导条注册 `Text Links` 入口（`state.is_playing == true` 时统一置灰并提示 `"Read-only while playing"`）：

| 入口路径 | 菜单／按钮文案 | 固定 Action ID | 前置守卫与单事务对称依赖补齐 |
| :--- | :--- | :--- | :--- |
| `Component > UI > Text Links`<br/>`+ Add Component > UI > Text Links`<br/>`Fold_UiText` 内联快捷钮 | `Text Links` | `Add2D_TextLinks` | • 未选中实体或已锁定时置灰；选中 `UiCanvas` 根实体时置灰并提示 `"Attach to a child UI element under Canvas"`；已挂载 `UiTextLinks` 时置灰 `"Already added"`；绑定于 `UiInputField` 子文本的实体置灰并提示 `"Input Field text uses literal mode"`。<br/>• **单事务对称补齐（`#[require(UiText)]`）**：点击 `Add2D_TextLinks` 在**唯一 `1` 笔 `TransactionBatch`**（标签 `"Add Text Links"`）内按需补齐缺失的 `RectTransform::default()`、缺失的 `UiText { rich_text: true, ..Default::default() }`（若已有 `UiText` 且 `rich_text == false` 则同事务将其置为 `true`），并插入 `UiTextLinks::default()`。<br/>• 按 **`1` 次 `Ctrl+Z`** 同时撤除 `UiTextLinks`、恢复原 `rich_text` 布尔值并剥离本次自动补建的 `UiText`／`RectTransform`。 |

### 1.2 无 `UiTextLinks` 组件时的轻量默认与射线提示

严格对齐上游规格 [canvas-text-links.md](canvas-text-links.md) §1.2.2：
1. 当实体仅挂载 `UiText`（未挂 `UiTextLinks`）且 `rich_text == true`、文本包含合法 `<link=...>` 时：
   - 若 `ui_text.raycast_target == true`：运行期自动按 `UiTextLinks::default()` 默认蓝青四态色与 `1.5 px` 下划线生效并派发 `onCanvasLinkClick` 脚本钩子；`Fold_UiText` 底部显示信息条与快捷按钮 `[+ Customize Styles & On Link Click]`（即 `Add2D_TextLinks`）。
   - 若 `ui_text.raycast_target == false`：链接不可被射线命中；`Fold_UiText` 底部弹出琥珀提示卡 `UiTextLinkNoRaycastWarn`：`"⚠ <link> tags detected, but Raycast Target is off and Text Links is not attached."`，并排提供 **`[Enable Raycast Target]`**（`UiTextRaycastToggle`）与 **`[+ Add Text Links]`**（`Add2D_TextLinks`，挂载后节点有效射线按 `text.raycast_target || has_ui_text_links` 自动开启）。
2. 当 `ui_text.rich_text == false`（历史旧场景默认值）时：完全走纯字面量快路径，即使文本含有 `"<link=\"legacy_id\">"` 字符串也**不弹出任何告警、不生成命中分片、保存 RON 保持 `0` 字节差异**。

---

## 2. `Fold_UiText` 链接标记编辑、实时分片表与异常定位规范

### 2.1 `Rich Text` 开关、标记快捷栏与实时分片检视布局

在 [inspector_2d.rs](../../crates/me-editor/src/inspector_2d.rs) 的 `Fold_UiText` 内新增 `Rich Text` 复选框（`UiTextRichToggle`）。当 `rich_text == true` 且非 `UiInputField` 子节点时，在 `Text` 多行框紧下方展开标记快捷工具条与解析摘要：

```text
▾ 📄 UI Text (Fold_UiText)                                              ⋮
  Text                    ┌─────────────────────────────────────────────┐
  (CanvasEdit_UiText)     │ 公告：<link="lore_north">北境长城烽火预警   │
                          │ </link><link="act_join">参战</link>         │
                          └─────────────────────────────────────────────┘
  Markup Tools            [ + Wrap <link> ]  [ Strip <link> ]           (Btn_UiTextInsertLink / StripLinks)
  Font / Size / Line H    ...
  Word Wrap               [✓]                        (UiTextWrapToggle)
  Rich Text               [✓]                        (UiTextRichToggle)
  Raycast Target          [✓]  (Auto-enabled by Text Links)
  ┌─ Parsed Links: 2 spans · 3 line segments ─────────────────────────┐ (Card_ParsedLinkSummary)
  │ [#0] id="lore_north"  "北境长城烽火预警"  (2 lines: L0, L1)  [⌖]  │ (Btn_FocusLinkSpan_0)
  │ [#1] id="act_join"    "参战"              (1 line:  L1)      [⌖]  │ (Btn_FocusLinkSpan_1)
  └───────────────────────────────────────────────────────────────────┘
```

1. **快捷包裹与剥离动作（各记 `1` 笔 `TransactionBatch`）**：
   - **`[+ Wrap <link>]`（`Btn_UiTextInsertLink`）**：若当前 `CanvasEdit_UiText` 存在文本选区 `[sel_start..sel_end]`，将其包裹为 `<link="link_N"><选区文本></link>`（`N` 取当前已存在链接数，自动避重）；若无选区则在光标或末尾插入 `<link="link_0">Link</link>` 并自动选中 `"link_0"` 供直接改写 ID。
   - **`[Strip <link>]`（`Btn_UiTextStripLinks`）**：剥离文本中所有合法 `<link=...>` 与 `</link>` 标签外壳，**100% 保留内部可见正文与 `<color>`／`<size>` 标签**；按 `1` 次 `Ctrl+Z` 立即还原完整链接标签。
2. **分片行交互定位（`Btn_FocusLinkSpan_<i>`）**：
   - 悬停或点击某行 `[⌖]` 时，`Scene · 2D` 视口将该 `span_index` 对应的全部逐行 `LinkHitSegment` 线框加亮为 `1.5 px` 品红色 `pk::PINK`，同时聚焦 `CanvasEdit_UiText` 定位至该标签起始字符偏移。
   - 当两个独立标签使用相同 `link_id`（如 `P-03`：`<link="a">甲</link><link="a">乙</link>`）时，列表清晰分列 `[#0] id="a"` 与 `[#1] id="a"`，注明独立 `spanIndex` 不串号；当标签内容为空（`P-12`：`<link="empty"></link>`）时，标注灰字 `"0 visible chars · Not clickable"`。

### 2.2 六类富文本链接语法异常定位与一键修复矩阵（映射 `P-05`..`P-11`）

当 `rich_text == true` 且解析器返回 `RichTextDiagnostic` 时，文本保持非破坏字面回退（绝不吞字），Console 按 `(Entity, text_hash)` 去重仅输出 `1` 次告警，同时 `Fold_UiText` 渲染琥珀诊断卡 `LinkMarkupDiagCard`（左侧 `3 px` 直角琥珀条）：

| 诊断码（`RichTextDiagnosticCode`） | 对应规格用例 | 面板定位信息（行:列 + 原文片段） | 就地快捷动作（编辑态各记 `1` 笔事务） |
| :--- | :---: | :--- | :--- |
| **`EmptyLinkId`** | `P-06`（`<link="">` / `<link=>`） | `"Line 1, Col 7: Empty link ID in '<link=\"\">' (rendered literally)"` | • `[Locate]`（`Btn_LocateLinkDiag_i`，光标跳至错误标签）<br/>• **`[Fill ID "link_0"]`**（`Btn_FixEmptyLinkId_i`） |
| **`LinkIdTooLong`** | `P-07`（`> 256` UTF-8 字节） | `"Line 1, Col 1: Link ID exceeds 256 UTF-8 bytes (actual: <N> B)"` | • `[Locate]`<br/>• **`[Trim ID to 256 B]`**（按 UTF-8 字符边界安全截断） |
| **`InvalidLinkId`** | `P-08`（`<link=bad space>` 未加引号含空白或非法字符） | `"Line 1, Col 1: Unquoted whitespace or illegal char in link ID"` | • `[Locate]`<br/>• **`[Wrap ID in Quotes]`**（自动转为 `<link="bad space">`；含 `<`/`>`/`\n` 时提示移除非法字符） |
| **`NestedLinkNotAllowed`** | `P-09`（`<link="out">...<link="in">`） | `"Line 1, Col 14: Nested <link> inside span #0 'out' is rendered literally"` | • `[Locate]`（定位至内层 `<link="in">`，便于作者闭合外层后再开新链） |
| **`MismatchedCloseTag`** | `P-10`（`<link="a"><color=#F00>...</link></color>`） | `"Line 1, Col 28: Closing </link> crosses unclosed <color>; LIFO order required"` | • `[Locate]` |
| **`OrphanCloseTag` / `UnclosedTag`** | `P-11`（悬空 `</link>` 或缺 `</link>`） | `"Line 1, Col 18: Unclosed <link=\"u\"> at end of text"` | • `[Locate]`<br/>• 缺闭合时提供 **`[Append </link>]`**（`Btn_FixAppendCloseLink_i`） |
| *(显式反斜杠转义)* | `P-05`（`\<link="esc"\>`） | **`0` 条诊断卡、`0` 条日志**（正常渲染字面 `<link="esc">`，不生成伪链接） | — |

---

## 3. `Fold_UiTextLinks` 样式、回调绑定、清除与窄栏规范

### 3.1 `Fold_UiTextLinks` 面板结构与回调绑定／清除流

`Fold_UiTextLinks` 紧随 `Fold_UiText` 下方渲染，采用 `component_header_checkable`（左侧复选框 `Chk_TextLinksInteractable` 绑定 `interactable`，右侧菜单 `CompMenu_TextLinks` 提供 `Reset` 与 `Remove Component`）：

```text
【常规宽栏（iw >= 260 px）· 绑定 Set Text 态】
▾ [✓] Text Links (Fold_UiTextLinks)                                     ⋮
  Underline               [✓]                        (Chk_TextLinksUnderline)
  Underline Width (px)    [ 1.5                    ] (CanvasEdit_LinkUnderlineWidth)
  Normal Color            [ ■ rgba( 64, 184, 255, 255) ] (OpenColor_LinkNormal)
  Hovered Color           [ ■ rgba(140, 220, 255, 255) ] (OpenColor_LinkHover)
  Pressed Color           [ ■ rgba( 41, 128, 209, 255) ] (OpenColor_LinkPress)
  Disabled Color          [ ■ rgba(140, 148, 158, 166) ] (OpenColor_LinkDisabled)
  ──────────────────────────────────────────────────────────────────────
  On Link Click ()        [ Set Text             ▾ ] [✕] (Pick_TextLinkAction / Btn_ClearLinkBinding)
    Target Entity         [ Echo_LinkLog      ▾ ] [⌖] [✕] (CanvasEdit_LinkActionTarget / Pick / Ping / Clear)
    Text Template         [ {linkId}#{spanIndex} ({clickCount}) ] (CanvasEdit_LinkActionTemplate)
    Insert Placeholder    [ +{linkId} ] [ +{spanIndex} ] [ +{clickCount} ]

【极限窄栏（200 <= iw < 260 px，如 880×640 下 200 px Inspector）】
▾ [✓] Text Links                                                        ⋮
  [✓] Underline
  Underline Width (px)          [ 1.5 ]
  Normal            [ ■ #40B8FF       ]
  Hovered           [ ■ #8CDCFF       ]
  Pressed           [ ■ #2980D1       ]
  Disabled          [ ■ #8C949EA6     ]
  ──────────────────────────────
  On Link Click ()                [✕]
  [ Set Text                        ▾ ]
  Target Entity               [⌖] [✕]
  [ Echo_LinkLog                    ▾ ]
  Text Template
  [ {linkId}#{spanIndex} ({clickCo…   ]
  [ +{linkId} ]     [ +{spanIndex}    ]
  [ +{clickCount}                     ]
```

### 3.2 回调绑定四模式与三级清除契约（核心可复验流程）

| 绑定模式 / 清除层级 | 固定控件 ID | 行为、校验诊断与单步撤销契约 |
| :--- | :--- | :--- |
| **1. `None`（默认／仅脚本钩子）** | `Pick_TextLinkAction` 项 `0` | `on_link_click = TextLinkClickBinding::None`。隐藏子参数行；若同实体挂载了含 `onCanvasLinkClick` 的 `ScriptComponents`，下方显示柔和提示 `"ℹ Entity script hook onCanvasLinkClick(linkId, spanIndex, count) active"`。 |
| **2. `Set Text`（模板回显绑定）** | `Pick_TextLinkAction` 项 `1`<br/>`CanvasEdit_LinkActionTarget`<br/>`Btn_PickLinkTargetEntity`<br/>`CanvasEdit_LinkActionTemplate` | • 初始默认模板 `"{linkId} (#{spanIndex}) x{clickCount}"`；点击占位符胶囊 `[+{linkId}]`、`[+{spanIndex}]`、`[+{clickCount}]` 在模板末尾／光标处追加对应占位符（`1` 笔事务）。<br/>• 点击 `[▾]`（`Btn_PickLinkTargetEntity`）弹出当前场景含 `UiText` 的实体列表供一键点选名称，也支持直接输入 `target_name`。<br/>• **断链诊断**：当 `target_name` 为空时显示琥珀提示 `"Assign a Target Entity name"`；当非空但当前场景找不到匹配名称的 `UiText` 实体时，输入框描琥珀框并提示 `"⚠ No UiText entity named '<target_name>' in current scene"`（保存不丢原名字，重命名恢复即自愈）。 |
| **3. `Toggle Entity Active`** | `Pick_TextLinkAction` 项 `2`<br/>`CanvasEdit_LinkActionTarget` | 展开 `Target Entity` 行（支持场景任意实体拾取、输入、`[⌖]` 定位选中与断链提示）。 |
| **4. `Script Callback`** | `Pick_TextLinkAction` 项 `3`<br/>`CanvasEdit_LinkActionScript` | 展开 `JS Function` 输入框（如 `"onQuestLinkClick"`）；为空时显示柔和提示 `"Enter exported JS function name"`。 |
| **三级显式清除机制** | ① `Btn_ClearLinkTarget` / `Btn_ClearLinkScriptFn`<br/>② `Btn_ClearLinkBinding`<br/>③ `Reset2D_TextLinks` / `Remove2D_TextLinks` | • **字段级清除（子行右侧 `[✕]`）**：仅将 `target_name` 或 `fn_name` 置为空串 `""`，保留当前绑定枚举变体与 `template`（记 `1` 笔事务）。<br/>• **绑定级一键清除（`On Link Click ()` 右侧 `[✕]` `Btn_ClearLinkBinding`，仅在非 `None` 时启用）**：一键将 `on_link_click` 重置回 `TextLinkClickBinding::None`（记 `1` 笔事务，标签 `"Clear Text Link Binding"`）；按 **`1` 次 `Ctrl+Z`** 完整恢复清除前的 `SetText / ToggleEntityActive / ScriptCallback` 及其全部目标名与模板文本！<br/>• **组件级重置／移除（右上 `[⋮]`）**：`Reset2D_TextLinks` 将颜色、下划线、交互位与绑定整体恢复为 `UiTextLinks::default()`（`1` 笔事务）；`Remove2D_TextLinks` 移除组件（`1` 笔事务）。 |

### 3.3 字段校验、窄栏几何预算与键盘焦点隔离

1. **下划线与四态颜色校验**：
   - `Chk_TextLinksUnderline` 为 `false` 时隐藏 `CanvasEdit_LinkUnderlineWidth`，但无损保留作者厚度数值；输入有限数提交时钳制至 `[0.5, 8.0]`，非数字描红框 `pk::ERR` 拦截（`Esc` 还原且 `0` 事务）。
   - 四态颜色拾取器拖动期间实时更新 `Scene / Game` 画面（`0` 事务入栈），确认关闭拾取器时合并提交 `1` 笔事务。
2. **`200 px` 极窄栏硬约束**：
   - 在 `1600×900`、`1024×720` 与 `880×640`（`200 px` 宽 Inspector）下，`iw < 260.0 px` 自动触发纵向拆行：所有可交互按钮、拾取框、图标钮（`[⌖]`、`[✕]` 尺寸 `20 × 22 px`）与占位符胶囊均满足 `width >= 20.0 px, height >= 20.0 px`，零横向溢出裁切、零垂直重叠。
3. **键盘输入焦点屏蔽**：
   - 当焦点位于 `CanvasEdit_UiText`、`CanvasEdit_LinkUnderlineWidth`、`CanvasEdit_LinkActionTarget`、`CanvasEdit_LinkActionTemplate` 或 `CanvasEdit_LinkActionScript` 时，严格屏蔽 `Q / W / E / R / T / F / Delete / Backspace` 触发视口工具切换或删除实体。

---

## 4. `Scene` 分行几何预览与 `Game` 状态／取消反馈规范

### 4.1 `Scene · 2D` 逐行离散分片可视化（反外包框合并直观核验）

在 `Scene · 2D`（`view_id = 0`）编辑态开启 `show_gizmos` 并选中 `rich_text == true` 的 `UiText` 时：
1. 系统读取 `me_ui::text_links` 产出的 `Vec<LinkHitSegment>`，经该节点的 `plane_from_local` 变换（精确包含任意 `rotation_degrees` 如 `+30°` 与 `ScreenSpaceCamera / WorldSpace` 投影）及祖先 `ClipChain`（`RectMask2D`、`ScrollRect`、`UiImage.clip_children`）求交后，绘制每个分片的 `1.0 px` 青色有向四边形辅助框。
2. **直观几何验证效果**：
   - 跨行链接（如 `Txt_WrapAdjacent` 的 `lore_north`）清晰呈现为第 0 行右侧 `[100, 40, 140, 30]` 与第 1 行左侧 `[40, 70, 20, 30]` **两个互不相连的独立框**（第 0 行行首 `"公告："` 与第 1 行右侧空白完全在框外）；
   - 半裁行链接（如 `Txt_Clipped` 的 `clip_half`）清晰在 `RectMask2D` 底边 `y = 100` 处齐平截断（仅上半 `[720, 85, .., 15]` 显示实线有效框）。

### 4.2 `Game` 视口五态运行反馈、父按钮互斥与点按取消矩阵

| 交互与状态场景 | `Game` 视口字形／下划线视觉表现 | 命中结算、父按钮关系与取消回执 |
| :--- | :--- | :--- |
| **1. 常态与同行紧邻链接分离**（`LK-02`） | 每个有效 `<link>` 分片显示 `normal_color`（`#40B8FF`）与逐行下划线；非链接纯文本保持 `UiText.color` 且无下划线。 | 同行紧邻 `<link="act_join">参战</link><link="act_skip">略过</link>` 在半开分界 `x = 100` 处：`(80, 85)` 唯一命中 `span=1`，精确边界点 `(100, 85)` 唯一归属右侧 `span=2`，零重叠、零死区。 |
| **2. 悬停同 `span_index` 跨行联动高亮**（`LK-01`） | 鼠标移入跨行链接 `lore_north` 的第 0 行分片 `(170, 55)` **或**第 1 行分片 `(50, 85)` 时，**两行全部分片及各自下划线在同一帧同步变为亮青色 `hovered_color`（`#8CDCFF`）**；紧邻的 `act_join` 保持常态色不变。 | 移至行首纯文本 `(70, 55)`、折行右侧空白 `(180, 85)` 或末行下方空白 `(120, 130)` 时，全部链接立即退回常态色，点击产出 **`0` 次事件**（`LK-03`）。 |
| **3. 按下跨分片保持 vs 跨链／移出释放**（`LK-01`、`LK-02`） | `Press(Left)` 命中 `span=0` 时，该 `span=0` 全部跨行分片同步变深蓝 `pressed_color`（`#2980D1`）。按住移至同一 `span=0` 另一行分片保持深蓝；按住移至空白或 `span=1` 时视觉退回常态（捕获仍锁存直至释放）。 | • 在同一 `(entity, span_index, link_id)` 任意可见分片内 `Release(Left)`：触发精确 **`1` 次** `CanvasLinkClick`（连点两次产 `count=1, 2`）。<br/>• 在空白、纯文本或另一 `span_index`（含同 `link_id` 的另一标签）释放：产出 **`0` 次事件**，不报异常。 |
| **4. 祖先 `UiButton` 点击互斥抑制**（契约 6） | 当富文本作为说明标签挂在父级 `UiButton` 卡片内部时：指针在 `<link>` 字形上悬停／按下仅改变该 `<link>` 状态色，**父级 `UiButton` 不进入 `pressed_color`**。 | 点击 `<link>` 分片仅触发 `CanvasLinkClick`，**父级 `UiButton` 的 `CanvasClick` 计数严格增加 `0`**；点击同一 `UiText` 内的普通非链接文字或留白处则正常冒泡触发父级 `UiButton` 点击。 |
| **5. 按下后 8 类失效即刻取消与单向不可复活**（`I-1..I-8`，`LK-06..08`） | 按住左键期间若发生：① 实体销毁（`I-1`）、② 层级失活（`I-2`）、③ 关闭 `rich_text`（`I-3`）、④ `interactable = false` 或 `CanvasGroup` 禁交互（`I-4`，变 `disabled_color`）、⑤ 文本改写使 `(span_index, link_id)` 变化（`I-5`，如 `"claim_once" -> "wipe_all"`）、⑥ 滚动／动画移出裁剪框（`I-6`）、⑦ 弹层遮挡（`I-7`）、⑧ `FocusLost`／右键／`ScrollRect` 滚动抢占（`I-8 / ScrollCapture`），**当帧立即撤除 `pressed_color`**。 | **当帧**发出 `1` 条 `CanvasLinkCancel { reason }` 并清空 `ActiveLinkPress`。**即使松手前组件被重新启用（`LK-06`）或文本改回原词，本次 `Release(Left)` 依然固定产出 `0` 次点击**，杜绝误触新链接或失效奖励。 |

### 4.3 Play 态实时遥测卡（`TextLinksRuntimeTelemetry`）与 `Stop` 恢复

处于 `Play / Pause` 态且选中挂载 `UiTextLinks`（或含 `<link>`）的实体时，`Fold_UiTextLinks` 底部展示只读遥测卡：
```text
┌─ Runtime Link Telemetry ────────────────────────────────────────────┐
│ Hovered     span #0 "lore_north" (2 visible segments)               │
│ ActivePress None                                                    │
│ Last Click  id="lore_north" · span=0 · count=3                      │
│ Last Cancel id="claim_once" · span=0 · reason=Disabled              │
└─────────────────────────────────────────────────────────────────────┘
```
点击顶栏 `Stop` 时，立即清空所有视图的 `ActiveLinkPress`、悬停态与累计点击计数器，并从编辑态快照 100% 还原作者 `UiText`、`UiTextLinks`、目标实体文本／显隐、`scene_dirty` 与撤销栈。

---

## 5. 对应 `LK-01`～`LK-10` 的可复现界面走查步骤与验收清单

以下走查步骤直接绑定上游规格 [canvas-text-links.md](canvas-text-links.md) §4.1–§4.2 的原创确定性夹具 `assets/canvas-text-links/scenes/LinkMatrix.mscene.ron`（程序化实心测试字体：ASCII `10 px`、CJK `20 px`、`font_size = 20.0`、单行高 `30.0`；`ScaleWithScreenSize 1280×720` 在 `1280×720` 下 `scale = 1.00`，在 `960×540` 下精确 `×0.75`）。

### 5.1 七步可复现走查规程

#### 步骤 1 — 挂载、标记编辑、绑定与清除、`200 px` 窄栏及单步撤销走查
1. **挂载与对称撤销**：在编辑态新建空 UI 子节点，点击 `Component > UI > Text Links`（`Add2D_TextLinks`）：核验单事务自动补齐 `RectTransform`、`UiText (rich_text = true)` 与 `UiTextLinks`；按 `1` 次 `Ctrl+Z` 验证三者同步剥离；按 `Ctrl+Y` 恢复。
2. **标记快捷编辑与异常定位（`P-01..P-12`）**：
   - 点击 `[+ Wrap <link>]` 验证生成 `<link="link_0">Link</link>` 并在 `Parsed Links` 表列出 `[#0] id="link_0"`；点击 `[Strip <link>]` 验证剥离标签保留 `"Link"`，`Ctrl+Z` 一步恢复。
   - 选中 `Txt_EscapedBroken`：确认 `\<link="esc"\>` **零告警**，`<link="">空</link>` 显示唯一 `1` 张 `EmptyLinkId` 琥珀定位卡，点击 `[Fill ID "link_0"]` 单事务修复，`Ctrl+Z` 恢复原样。
3. **回调绑定与三级清除**：
   - 选中 `Txt_WrapAdjacent`，在 `Fold_UiTextLinks` 将 `On Link Click ()` 设为 `Set Text`，`Target Entity` 选回显文本实体，点击 `[+{linkId}]`、`[+{spanIndex}]`、`[+{clickCount}]` 组合模板。
   - 点击子行 `[✕]`（`Btn_ClearLinkTarget`）验证清空目标并触发琥珀未赋值提示，`Ctrl+Z` 恢复；再点击 `On Link Click ()` 行右侧 **`[✕]`（`Btn_ClearLinkBinding`）**，验证一键清除回 `None`（隐藏子行），按 **`1` 次 `Ctrl+Z`** 验证完整恢复原 `Set Text` 目标与模板字符串！
4. **`200 px` 极窄栏**：将窗口设为 `880×640` 并收窄右侧 Inspector 至 `200 px`：核验 `Fold_UiText` 与 `Fold_UiTextLinks` 所有控件纵向拆行，热区 `>= 20×20 px`，零横向溢出、零重叠；文本与模板框聚焦时屏蔽 `Q/W/E/R/T/F/Delete`。

#### 步骤 2 — 对应 `LK-01` & `LK-03`：长文案跨行双分片联动命中与外包框空白陷阱走查
1. 进入 Play（`1280×720`；`960×540` 坐标乘 `0.75`），检视 `Txt_WrapAdjacent`：
   - 移至 `lore_north` 第 0 行分片 `(170, 55)`：核验第 0 行 `"北境长城烽火预"` `[100, 40, 140, 30]` 与第 1 行折行尾字 `"警"` `[40, 70, 20, 30]` 的字形及下划线同步由 `[61, 185, 255]` 升亮为 `[141, 220, 255] ± 2`。
   - 依次点击第 0 行 `(170, 55)`、点击第 1 行 `(50, 85)`、再于 `(170, 55)` 按下左键拖至 `(50, 85)` 释放：核验精确触发 `lore_north (span=0)` **`count = 1, 2, 3`**。
   - **反外包框陷阱（`LK-03`）**：依次点击第 0 行纯文本 `"公告："` `(70, 55)`、第 1 行右侧空白 `(180, 85)`、末行下方空白 `(120, 130)`：核验**全部产出 `0` 次链接事件**。

#### 步骤 3 — 对应 `LK-02`：同行紧邻双链接半开边界与跨链释放取消走查
1. 在 `Txt_WrapAdjacent` 第 1 行：
   - 点击 `(80, 85)` $\to$ 命中 `act_join (span=1, count=1)`；
   - 点击两链精确分界线 `(100, 85)`（`540p` 下 `(75, 63.75)`）$\to$ 按左闭右开 `[100, 140)` 唯一命中右侧 **`act_skip (span=2, count=1)`**（`act_join` 绝不重复触发）；
   - 在 `(80, 85)` 按下左键（`span=1` 变深蓝），移至 `(120, 85)`（`span=2`）释放 $\to$ 核验产出 **`0` 次事件**。

#### 步骤 4 — 对应 `LK-04`：`+30°` 旋转文本局部反投影命中走查
1. 检视 `Txt_Rotated`（中心 `(480, 120)`，`rotation_degrees = 30.0`，局部链接盒 `[-40..+40, -15..+15)`）：
   - 点击旋转中心 `(480, 120)` 与旋转右翼 `(505.98, 105.00)` $\to$ 依次触发 `rot_portal` **`count = 1, 2`**；
   - 点击未旋转屏幕框内但旋转后越出行高的陷阱点 `(510.00, 132.00)` 及框内留白 `(490.65, 88.45)` $\to$ 核验**均为 `0` 次事件**。

#### 步骤 5 — 对应 `LK-05`：`RectMask2D` 裁剪后半行命中与裁出区硬拦截走查
1. 检视 `Clip_Viewport`（裁剪底边 `y = 100`）内的 `Txt_Clipped`：
   - 点击半裁行 `clip_half`（`y ∈ [85, 115)`）的**可见上半部 `(760, 92)`**（`y = 92 < 100`）$\to$ 正常触发 **`clip_half (count=1)`**；
   - 点击同一行越过裁剪线 `8 px` 的**被裁下半部 `(760, 108)`**（`y = 108 >= 100`）与全裁行 `(760, 125)` $\to$ 核验**全部产出 `0` 次事件**。

#### 步骤 6 — 对应 `LK-06`、`LK-07` & `LK-08`：点按后失效、改词防串号、失焦与滚动抢占取消走查
1. **按下后禁用再恢复不可复活（`LK-06`）**：在 `Txt_Volatile (100, 255)` `Press(Left)` -> 将 `interactable` 置为 `false`（当帧退出按下色并输出 `1` 条 `Canvas link-cancel: entity="Txt_Volatile" link_id="claim_once" span=0 reason=Disabled`）-> 松手前再将 `interactable` 改回 `true` -> 在同点 `Release(Left)`：核验 **`0` 次点击**。
2. **按下后改词防串号（`LK-07`）**：在 `(100, 255)` `Press(Left)`（捕获 `"claim_once"`）-> 保持按住将文本改为 `"<link=\"wipe_all\">清空存档</link>"`（当帧触发 `reason=LinkMutated` 取消）-> 同点 `Release(Left)`：核验 **`0` 次点击**（严禁误触 `"wipe_all"`）。
3. **失焦与 `ScrollRect` 拖拽取消（`LK-08`）**：按下链接后触发 `FocusLost` 再释放，以及在 `ScrollRect` 内按下链接后竖拖 `24 px` 启动滚动再释放：核验当帧分别记录 `Host` 与 `ScrollCapture` 取消，释放均产出 **`0` 次点击**。

#### 步骤 7 — 对应 `LK-09`、`LK-10`、父按钮抑制与 `Play / Stop` 恢复走查
1. 点击 `Txt_LegacyLiteral (180, 355)`（`rich_text == false`）：确认画面显示原样 `<link="legacy_id">` 字形，点击 `0` 事件、`0` 诊断，RON 往返保存 `0` 字节差异（`LK-09`）。
2. 在 `Txt_EscapedBroken` 依次点击转义段、`EmptyLinkId` 段与尾部 `<link="ok">有效</link>`：确认前两处 `0` 事件，尾部正常触发 `ok (span=0, count=1)`（`LK-10`）。
3. 在挂载于 `UiButton` 子级的富文本上点击 `<link>` 分片：确认仅触发 `CanvasLinkClick`，父 `UiButton` 点击计数为 `0`。点击顶栏 `Stop`：确认回显文本、`UiTextLinks` 作者值与 `scene_dirty == false` 100% 恢复。

### 5.2 标准无窗口双分辨率复现命令

验证统一在临时目录执行并在 `finally` 块销毁（**严禁向 `docs/` 写入日志或截图；人工抽检 PNG 前必须先缩放压缩至长边 `<= 1024 px` 且体积 `<= 250 KB`，单轮最多读取 `2` 张**）：

```powershell
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

$stage = Join-Path ([System.IO.Path]::GetTempPath()) ("me-text-links-ue-" + [guid]::NewGuid().ToString('N').Substring(0, 12))
New-Item -ItemType Directory -Force -Path $stage | Out-Null

try {
    python scripts/check-arch.py
    if ($LASTEXITCODE -ne 0) { throw "check-arch.py failed" }
    npm.cmd run check:asset-meta
    if ($LASTEXITCODE -ne 0) { throw "check:asset-meta failed" }

    cargo test --locked -p me-ui -p me-scene -p me-ui-bridge -p me-script -p me-editor -p me-player -- text_links
    if ($LASTEXITCODE -ne 0) { throw "text_links unit tests failed" }

    cargo build --locked --release -p me-editor -p me-player
    if ($LASTEXITCODE -ne 0) { throw "release build failed" }

    # 1) Editor 无窗口全链路验证（挂载撤销、绑定与清除、异常定位、200px 窄栏、Play->Stop 与 LK-01..10 对账）
    & .\target\release\me-editor.exe --nographics --verify-canvas-text-links "$stage\editor-report.ron"
    if ($LASTEXITCODE -ne 0) { throw "verify-canvas-text-links failed ($LASTEXITCODE)" }

    # 2) Player 1280x720 与 960x540 双分辨率回放与像素验证
    & .\target\release\me-player.exe --project assets/canvas-text-links `
        --scene scenes/LinkMatrix.mscene.ron --width 1280 --height 720 `
        --canvas-event-script assets/canvas-text-links/repros/links-720p.ron `
        --headless-capture "$stage\player-720p.png"
    if ($LASTEXITCODE -ne 0) { throw "me-player 720p text-links replay failed ($LASTEXITCODE)" }

    & .\target\release\me-player.exe --project assets/canvas-text-links `
        --scene scenes/LinkMatrix.mscene.ron --width 960 --height 540 `
        --canvas-event-script assets/canvas-text-links/repros/links-540p.ron `
        --headless-capture "$stage\player-540p.png"
    if ($LASTEXITCODE -ne 0) { throw "me-player 540p text-links replay failed ($LASTEXITCODE)" }
}
finally {
    if (Test-Path -LiteralPath $stage) {
        Remove-Item -LiteralPath $stage -Recurse -Force -ErrorAction SilentlyContinue
    }
}
```

### 5.3 实现后界面走查逐项验收清单（`CTLU-01`～`CTLU-12`）

| 编号 | 走查维度 | 具体通过判据 |
| :--- | :--- | :--- |
| **`CTLU-01`** | **架构门禁与高水位零净增** | `check-arch.py` 与 `check-frost-asset-meta.py` 退出码均为 `0`；`controls.rs`、`scene_ops.rs`、`transaction.rs`、`panels.rs`、`state.rs` 零净增行，新增模块均 `<= 360` 行。 |
| **`CTLU-02`** | **对称依赖挂载与输入框隔离** | `Add2D_TextLinks` 单事务对称补齐 `RectTransform`、`UiText (rich_text=true)` 与 `UiTextLinks`，单次 `Ctrl+Z` 全数剥离；`UiInputField` 子文本强制纯字面量隔离。 |
| **`CTLU-03`** | **标记快捷编辑与六类异常定位** | `[+ Wrap <link>]` 与 `[Strip <link>]` 单步可逆；`P-06..P-11` 异常标签非破坏字面保留、Console 单次去重告警、Inspector 精准定位行列并提供一键修复，`P-05` 转义零误报。 |
| **`CTLU-04`** | **回调绑定、断链提示与三级清除** | `Set Text`（含占位符快捷插入）、`Toggle Entity Active`、`Script Callback` 绑定生效；子字段 `[✕]`、`Btn_ClearLinkBinding`（一键清回 `None`）与 `Reset` 均支持单次 `Ctrl+Z` 无损还原。 |
| **`CTLU-05`** | **`LK-01` & `LK-03` 跨行分片与空白隔离** | 跨行链接悬停／按下时全部分片与下划线同步变色（误差 `<= 2` LSB），跨分片按下释放正常计点；行首纯文本、折行右侧空白与末行下方空白点击恒为 `0` 事件（证伪外包框合并）。 |
| **`CTLU-06`** | **`LK-02` 紧邻链接半开边界与跨链释放** | 同行紧邻双链接在分界点 `x = 100` 唯一归属右侧链接；从 `span=1` 按下移至 `span=2` 释放恒产出 `0` 事件。 |
| **`CTLU-07`** | **`LK-04` 旋转反投影命中** | `+30°` 旋转节点在局部字形盒内精确命中，未旋转屏幕 AABB 角落陷阱点 `(510, 132)` 恒为 `0` 事件。 |
| **`CTLU-08`** | **`LK-05` 裁剪后半行命中与外侧拦截** | `RectMask2D` 内可见上半行 `(760, 92)` 正常触发，越过裁剪线 `y >= 100` 的下半行 `(760, 108)` 与全裁行恒为 `0` 事件。 |
| **`CTLU-09`** | **`LK-06..08` 按下后失效单向取消** | 按下期间禁用（含松手前再启用）、改写 `link_id`、失焦或被 `ScrollRect` 拖拽抢占时，当帧退回非按下色并记录唯一 `CanvasLinkCancel`，释放恒为 `0` 次点击。 |
| **`CTLU-10`** | **父级 `UiButton` 互斥抑制** | 点击嵌套于 `UiButton` 内的 `<link>` 分片仅触发 `CanvasLinkClick`，父级 `UiButton` 零按压染色、零点击误触发；点击非链接区域正常冒泡至父按钮。 |
| **`CTLU-11`** | **`LK-09..10` 旧档兼容、`Play/Stop` 与双分辨率** | `rich_text: false` 旧文本 `0` 事件、RON 往返 `0` 字节差异；`Stop` 清空瞬态捕获与计数并还原编辑快照；`1280×720` 与 `960×540` 双端轨迹逐行全等。 |
| **`CTLU-12`** | **`200 px` 极窄栏、`Scene` 辅线与零残留** | `880×640`（`200 px` Inspector）下全部控件纵向拆行热区 `>= 20×20 px`、零裁切零重叠，输入框聚焦屏蔽单键快捷键；`Scene · 2D` 逐行辅线不泄漏至 `Game`／`me-player`，临时目录零残留。 |
