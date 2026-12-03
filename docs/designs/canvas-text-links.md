# Canvas 富文本链接与分行命中规格

- **文档路径**：`docs/designs/canvas-text-links.md`
- **关联任务**：`task_54170094`
- **状态**：Approved Specification（供程序实现、界面走查与批次验收执行）
- **上游对齐基线**：`scripts/check-arch.py` · `scripts/check-frost-asset-meta.py` · [canvas.rs](file:///G:/work/github/MEgine/crates/me-scene/src/canvas.rs) · [text.rs](file:///G:/work/github/MEgine/crates/me-ui/src/text.rs) · [text_edit.rs](file:///G:/work/github/MEgine/crates/me-ui/src/text_edit.rs) · [pointer.rs](file:///G:/work/github/MEgine/crates/me-ui/src/pointer.rs) · [canvas_nodes.rs](file:///G:/work/github/MEgine/crates/me-ui-bridge/src/canvas_nodes.rs) · [canvas_pointer.rs](file:///G:/work/github/MEgine/crates/me-ui-bridge/src/canvas_pointer.rs) · [canvas_input_field.rs](file:///G:/work/github/MEgine/crates/me-ui-bridge/src/canvas_input_field.rs) · [canvas_actions.rs](file:///G:/work/github/MEgine/crates/me-ui-bridge/src/canvas_actions.rs) · [canvas_replay_trace.rs](file:///G:/work/github/MEgine/crates/me-ui-bridge/src/canvas_replay_trace.rs) · [canvas-font-assets.md](file:///G:/work/github/MEgine/docs/designs/canvas-font-assets.md) · [canvas-localization.md](file:///G:/work/github/MEgine/docs/designs/canvas-localization.md)
- **写作准则**：ASD-STE100（主动语态、单一职责短句、术语一致、零歧义）

---

## 0. 设计目标与跨模块统一契约

本规格在 `UiText` 富文本内联 `<color>`、`<size>` 与折行契约基础上，定义 `<link=...>` 稳定链接标识、跨行离散可点击几何区段、空白与多层裁剪过滤、旋转与投影局部命中、按下捕获与按下后失效取消、同帧事件顺序及旧字面量兼容，强制锁定以下六项核心契约：

1. **显式富文本开关门控与旧文本零回归**：仅当 `UiText.rich_text == true` 时解析 `<link=...>`。旧场景默认 `rich_text == false`（及所有 `UiInputField` 编辑文本）一律走纯字面量快路径，不生成任何链接区段、不响应链接点击、不产生诊断告警，旧 `.mscene.ron` 重存保持 0 字节差异。
2. **`(entity, span_index, link_id)` 双键稳定身份**：每个合法闭合的 `<link=ID>...</link>` 按文档出现顺序分配唯一 `span_index: u32`（`0, 1, 2, ...`）并携带精确保留大小写的 `link_id: String`（`1..=256` 字节）。同一链接折行后的多行分片共享同一 `span_index`；相邻或同 `link_id` 的独立 `<link>` 标签拥有不同 `span_index`，严格隔离捕获与高亮。
3. **逐行离散半开矩形区段，禁止外包框合并**：跨行链接按视觉行逐行生成独立半开矩形 `[x, x + width) × [y, y + height)`，**严禁**将多行分片合并为单一轴对齐外包框，确保行首／行尾空白、纯文本及同行相邻链接精确分离。
4. **复用 `window_to_local` 旋转反投影与裁剪门禁**：屏幕坐标先经 `CanvasFrame::window_to_local` 校验 `in_view && in_frustum && in_clip && in_rect`（完整遵守 `RectMask2D`、`ScrollRect`、`UiImage.clip_children` 与任意 `RectTransform.rotation_degrees`／3D 投影），再映射至顶向下文本布局空间匹配逐行链接盒。
5. **精确单次释放触发与 8 类按下后失效零误触**：仅完整有效的左键 `Press(Left) -> Release(Left)` 触发精确 `1` 次 `CanvasLinkClick`。按下期间若发生源销毁、失活、禁用、`rich_text` 关闭、文本改写导致 `(span_index, link_id)` 改变、裁剪移出、`ScrollRect` 拖拽抢占或窗口失焦，当场清除捕获并记录 `CanvasLinkCancel`，释放时保证 `0` 次误触发。
6. **父级 `UiButton` 互斥抑制与确定性事件序**：命中有效链接分片时优先由链接消费指针序列并抑制祖先 `UiButton` 点击；释放触发严格按“计数递增 -> `CanvasPointerEvent`/`CanvasTrace` 记录 -> 声明式绑定 -> 实体脚本 `onCanvasLinkClick` -> 同帧重排校验”顺序执行。

---

## 1. 模块切分、组件字段与旧文本兼容契约

### 1.1 Crate 职责切分与行数预算（对齐 `scripts/check-arch.py`）

鉴于 [text.rs](file:///G:/work/github/MEgine/crates/me-ui/src/text.rs)（`587` 行）与 `canvas_input.rs`（`549` 行）已接近 `600` 行软上限，链接逻辑必须拆入独立子模块：

| 所属 Crate | 新增／修改模块路径 | 行数预算 | 核心职责与隔离边界 |
| :--- | :--- | :---: | :--- |
| `me-ui` | 新增 `src/text_links.rs`；微调 `src/{lib.rs, rich_text.rs, text.rs}` | 新文件 `<= 340` 行 | 零 ECS：解析 `<link=...>` 词法与栈配对，基于塑形 `CharSpan` 生成逐行 `LinkHitSegment`、下划线几何与半开区间命中纯函数 |
| `me-scene` | 新增 `src/canvas_text_links.rs`；微调 `src/{canvas.rs, format.rs, canvas_transaction.rs}`；新增 `src/format/legacy/v{N}.rs` | 新文件 `<= 260` 行 | 定义可选组件 `UiTextLinks`、`TextLinkClickBinding`、归档字段 `EntityRecord.ui_text_links`、参数化 `N -> N + 1` 升版及撤销事务 |
| `me-script` | 微调 `src/{host_api.rs, runtime_api.rs, sdk_behavior.d.ts}` | 原位微调 `< 60` 行 | 零 `serde_json` 暴露生命周期回调 `onCanvasLinkClick(linkId, spanIndex, count)` 与 Canvas 根动作路由 |
| `me-ui-bridge` | 新增 `src/canvas_text_links.rs`；微调 `src/{canvas_nodes.rs, canvas_pointer.rs, canvas_draw.rs, canvas_replay_trace.rs}` | 新文件 `<= 380` 行 | 维护 `ActiveLinkPress` 捕获状态机、8 类按下后失效校验、悬停／按下视觉染色与下划线绘制、同帧事件分发及 `CanvasTrace` 输出 |
| `me-editor` / `me-player` | 新增 `me-editor/src/{inspector_text_links.rs, headless_canvas_text_links.rs}`；微调 `me-player` 回放入口 | 各 `<= 360` 行 | 提供 `UiTextLinks` Inspector 编辑面板与双端 `--nographics` 无窗口像素／回放验收入口 |

---

### 1.2 组件数据结构与字段默认值契约

#### 1.2.1 权威 Rust 定义

```rust
// crates/me-scene/src/canvas_text_links.rs
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[rkyv(compare(PartialEq), derive(Debug))]
pub enum TextLinkClickBinding {
    #[default]
    None,
    /// 支持模板占位符 `{linkId}`、`{spanIndex}`、`{clickCount}`。
    SetText { target_name: String, template: String },
    ToggleEntityActive { target_name: String },
    ScriptCallback { fn_name: String },
}

#[derive(Component, Clone, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[require(UiText)]
#[serde(default)]
pub struct UiTextLinks {
    pub interactable: bool,
    pub underline: bool,
    pub underline_thickness: f32,
    pub normal_color: [f32; 4],
    pub hovered_color: [f32; 4],
    pub pressed_color: [f32; 4],
    pub disabled_color: [f32; 4],
    pub on_link_click: TextLinkClickBinding,
}

impl Default for UiTextLinks {
    fn default() -> Self {
        Self {
            interactable: true,
            underline: true,
            underline_thickness: 1.5,
            normal_color: [0.25, 0.72, 1.00, 1.00],   // #40B8FF
            hovered_color: [0.55, 0.86, 1.00, 1.00],  // #8CDCFF
            pressed_color: [0.16, 0.50, 0.82, 1.00],  // #2980D1
            disabled_color: [0.55, 0.58, 0.62, 0.65],
            on_link_click: TextLinkClickBinding::None,
        }
    }
}
```

#### 1.2.2 字段契约、无组件默认与颜色合成规则

| 字段路径 | 类型 | 默认值 | 运行期契约与边界规则 |
| :--- | :--- | :---: | :--- |
| `UiText.rich_text` | `bool` | `false` | 序列化 `skip_serializing_if = "Not::not"`；为 `false` 时完全关闭 `<color>`／`<size>`／`<link>` 解析 |
| `UiText.raycast_target` | `bool` | `false` | 当实体挂载了 `UiTextLinks` 组件时，节点射线开关按 `text.raycast_target \|\| has_ui_text_links` 生效；未挂 `UiTextLinks` 时需显式开启 `text.raycast_target = true` 方可点击 `<link>`（样式取 `UiTextLinks::default()`） |
| `UiTextLinks.interactable` | `bool` | `true` | 有效可交互态 `effective_interactable = links.interactable && group.effective_interactable && group.effective_blocks_raycasts` |
| `UiTextLinks.underline` | `bool` | `true` | `true` 时沿每个可见 `LinkLineRect` 基线下方绘制 `underline_thickness.clamp(0.5, 8.0)` 逻辑像素实线下划线，随节点旋转与裁剪同步提交 |
| `normal / hovered / pressed / disabled_color` | `[f32; 4]` | 见上式 | 若 `<link>` 内部未显式指定 `<color=...>`，字形与下划线直接采用当前状态色；若内部显式嵌套 `<color=C>`，Normal 态保留 `C.rgb`，Hovered／Pressed／Disabled 态按状态色亮度与不透明度比例乘算，总 Alpha 乘以 `ui_text.color[3] * group.effective_alpha` |
| `UiTextLinks.on_link_click` | `TextLinkClickBinding` | `None` | 声明式点击动作；与实体挂载的 `ScriptComponents` 生命周期钩子协同执行（见 §3.3） |

---

### 1.3 场景持久化、本地化协作与旧文本兼容契约

1. **归档字段与升版**：`EntityRecord` 末尾新增 `#[serde(default, skip_serializing_if = "Option::is_none")] pub ui_text_links: Option<UiTextLinks>`。合流写入 `MSCENE36`，保留主线多边形 `MSCENE35` 与两种历史 `MSCENE34` 布局的读取能力。未写入链接字段的旧档升级为 `ui_text_links: None`、`rich_text: false`，已写入链接字段的历史文本链接档保持原值。
2. **`UiInputField` 强制隔离**：绑定为 `UiInputField.text_entity` 或 `placeholder_entity` 的 `UiText` 节点，无论其 `rich_text` 字段为何值，运行时一律按纯字面量渲染与光标定位，**严禁**在输入框内触发链接捕获或吞吃选区拖拽。
3. **本地化参数安全拼接顺序**：启用 [canvas-localization.md](file:///G:/work/github/MEgine/docs/designs/canvas-localization.md) 时，先完成 `{param}` 占位符替换得到完整字符串，再在 `rich_text == true` 下解析 `<link=...>`；动态玩家昵称拼入富文本前通过 `escapeRichText` 转义 `<`、`>`、`\`，防止伪造恶意链接标签。

---

## 2. `<link>` 标记语法、解析边界与跨行几何契约

### 2.1 `<link>` 形式化语法（EBNF）与稳定身份

```text
link_open     := "<" ("l"|"L") ("i"|"I") ("n"|"N") ("k"|"K") "=" link_value ">" ;
link_close    := "</" ("l"|"L") ("i"|"I") ("n"|"N") ("k"|"K") ">" ;
link_value    := quoted_d | quoted_s | bare_id ;
bare_id       := 1*128( ALPHA | DIGIT | "_" | "-" | "." | ":" | "/" ) ;
quoted_d      := '"' 1*256( dchar | '\"' | '\\' ) '"' ;   (* 禁止未转义 '"'、'\r'、'\n'、'\0'、'<'、'>' *)
quoted_s      := "'" 1*256( schar | "\'" | "\\" ) "'" ;   (* 禁止未转义 "'"、'\r'、'\n'、'\0'、'<'、'>' *)
```

- **大小写与长度铁律**：标签名 `link` 大小写不敏感；参数解码后的 `link_id` **严格区分大小写**（如 `<LINK="Quest_A">` 解析为 `"Quest_A"`），UTF-8 字节长度须满足 `1 <= link_id.len() <= 256`（`MAX_LINK_ID_BYTES = 256`）。
- **稳定序号分配**：单次解析按左到右闭合完成对应开标签出现顺序，为每个含 `>= 1` 个可见标量字符的合法 `<link>` 分配递增 `span_index: u32`（从 `0` 起算），产出 `ParsedLinkSpan { span_index, link_id, char_range: Range<usize> }`（`char_range` 为剥离有效标签后的可见 Unicode 标量索引半开区间）。

---

### 2.2 解析边界与非破坏回退真值表

所有非法标签均遵循非破坏字面回退：失效标签保留原始字符参与测量与绘制，绝不吞字或清空整段，并按 `(Entity, text_hash)` 输出单次去重 `RichTextDiagnostic`：

| 编号 | 输入示例（`rich_text = true`） | 可见渲染文本 | 产出 `ParsedLinkSpan` | 诊断码（`RichTextDiagnosticCode`） |
| :--- | :--- | :--- | :--- | :--- |
| **P-01** | `前往<link=town_01>晨歌镇</link>补给` | `前往晨歌镇补给` | `[(0, "town_01", 2..5)]` | 无 |
| **P-02** | `<LINK="item:42/sword">霜刃</LINK>` | `霜刃` | `[(0, "item:42/sword", 0..2)]` | 无 |
| **P-03** | `<link="a">甲</link><link="a">乙</link>` | `甲乙` | `[(0, "a", 0..1), (1, "a", 1..2)]` | 无（同 `link_id` 具有独立 `span_index`） |
| **P-04** | `<link="s"><color=#FF3355><size=30>暴击</size></color></link>` | `暴击` | `[(0, "s", 0..2)]` | 无（与 `<color>`/`<size>` 正交 LIFO 互嵌） |
| **P-05** | `\<link="esc"\>字面\</link\> <link="ok">真链</link>` | `<link="esc">字面</link> 真链` | `[(0, "ok", 22..24)]` | 无（显式转义零告警，不生成伪链接） |
| **P-06** | `<link="">空标识</link>` / `<link=>空</link>` | `<link="">空标识</link>` | `[]` | `EmptyLinkId`（开闭对整体字面回退） |
| **P-07** | `<link="a...257B...">超长</link>` | 原文字面保留 | `[]` | `LinkIdTooLong` |
| **P-08** | `<link=bad space>含空格未加引号</link>` | `<link=bad space>含空格未加引号</link>` | `[]` | `InvalidLinkId` |
| **P-09** | `<link="out">外<link="in">内</link>尾</link>` | `外<link="in">内</link>尾` | `[(0, "out", 0..21)]` | `NestedLinkNotAllowed`（内层对退化为外层内字面文本） |
| **P-10** | `<link="a"><color=#FF0000>错位</link></color>` | `<link="a"><color=#FF0000>错位</link></color>` | `[]` | `MismatchedCloseTag` |
| **P-11** | `悬空闭合</link>与未闭合<link="u">尾部` | `悬空闭合</link>与未闭合<link="u">尾部` | `[]` | `OrphanCloseTag` + `UnclosedTag` |
| **P-12** | `<link="empty"></link>后续` | `后续` | `[]`（`0` 个可点击矩形） | 无（空内容合法剥离但不可被命中） |

---

### 2.3 跨行可点击区段、空白过滤、旋转与裁剪几何契约

1. **逐行离散 `LinkHitSegment` 构造公式**：
   复用 [text_edit.rs](file:///G:/work/github/MEgine/crates/me-ui/src/text_edit.rs#L233-L253) 的逐行塑形结果 `lines: Vec<TextEditLine>`（每行含 `top`、`height`、`baseline` 及标量边界 `CharSpan { index, leading, trailing }`）。对每个 `ParsedLinkSpan { span_index, link_id, char_range }`，遍历每一视觉行 `line_idx`：
   - 收集该行内满足 `char_range.contains(&span.index)` 的全部 `CharSpan` 序列 $C$；
   - **折行尾随空白修剪**：若 `line_idx` 不是该链接覆盖的最后一行，剔除 $C$ 行尾连续的折行空白字符（`' '`、`'\t'`），防止折行后右侧空白余量误判为可点区域；同一行两词之间的内部空格（如 `"Open Map"`）完整保留并连通为单一行内矩形；
   - 若修剪后 $C$ 非空，令 $x_{\min} = \min_{c \in C}\min(c.\text{leading}, c.\text{trailing})$，$x_{\max} = \max_{c \in C}\max(c.\text{leading}, c.\text{trailing})$。当 $x_{\max} > x_{\min}$ 且 $\text{line.height} > 0$ 时，发射一条行级命中分片：
     ```rust
     pub struct LinkHitSegment {
         pub span_index: u32,
         pub line_index: u32,
         pub rect: UiRect,         // [x_min, line.top, x_max - x_min, line.height]
         pub underline_y: f32,     // (line.baseline + 1.0).min(line.top + line.height - thickness)
     }
     ```
2. **半开区间点命中与紧邻链接零重叠保证**：
   给定文本顶向下局部坐标 $(tx, ty)$，分片命中判据固定为左闭右开、上闭下开：
   $$\text{hit}(tx, ty, \text{seg}) \iff (\text{seg.rect.x} \le tx < \text{seg.rect.x} + \text{seg.rect.width}) \;\land\; (\text{seg.rect.y} \le ty < \text{seg.rect.y} + \text{seg.rect.height})$$
   同行紧邻双链接 `<link="A">甲</link><link="B">乙</link>` 在分界线 $tx = x_{\text{boundary}}$ 处严格归属右侧链接 `"B"`（`span_index = 1`），绝不同时命中两个链接，也绝不产生分界死区。
3. **空白点击零命中契约**：以下四类点击位置 `hit_link` 恒为 `None`（触发 `0` 次链接事件）：(a) 行尾右侧空白区（$tx \ge \text{line\_end\_x}$）；(b) 末行下方或首行上方垂直留白区；(c) 非 `<link>` 包裹的普通字形或两链接间的普通空格；(d) 折行行尾被修剪掉的尾随空格区。
4. **旋转、投影与多层裁剪统一坐标映射**：
   复用 [canvas_input_field.rs](file:///G:/work/github/MEgine/crates/me-ui-bridge/src/canvas_input_field.rs#L74-L222) 同源投影链：
   - 调用 `let point = frame.window_to_local(text_entity, target_pos)?;`；
   - **硬门禁**：必须同时满足 `point.in_view && point.in_frustum && point.in_clip && point.in_rect`。任何落在 `RectMask2D`、`ScrollRect` 视口、`UiImage.clip_children` 之外的像素点（含半行被裁掉的下半行像素）在 `point.in_clip == false` 处立即淘汰；
   - **顶向下局部点换算**：
     $$[tx, ty] = \begin{cases} \text{point.target}, & \text{if } \text{node.legacy} \;\text{（未旋转轴对齐 Overlay）} \\ [\text{point.local}[0],\; -\text{point.local}[1]], & \text{if } !\text{node.legacy} \;\text{（含任意旋转角、Camera 与 WorldSpace）} \end{cases}$$

---

## 3. 链接指针状态机、按下后失效与事件顺序

### 3.1 指针捕获状态机与事件次数真值表

```mermaid
stateDiagram-v2
    [*] --> Idle
    Idle --> Hovered : Move 命中有效 (entity, span_index)
    Hovered --> Idle : Move 移出至空白/其他节点
    Hovered --> Hovered : Move 切至另一 span_index (同帧切换高亮)
    Idle --> Pressed : Press(Left) 命中有效 (entity, span_index, link_id)
    Hovered --> Pressed : Press(Left) 锁定 ActiveLinkPress
    Pressed --> Pressed : Move 仍在同一 span_index (含跨行另一分片) 或暂时移出但未释放
    Pressed --> Idle : Release(Left) 落在同一 (entity, span_index, link_id) -> 触发精确 1 次 CanvasLinkClick
    Pressed --> Idle : Release(Left) 落在空白/纯文本/另一 span_index -> 0 次事件
    Pressed --> Idle : I-1..I-8 按下后失效 / ScrollRect 抢占 / 右中键 / Cancel -> 立即清除并记 CanvasLinkCancel (0 次事件)
```

| 交互序列 | 触发 `CanvasLinkClick` 次数 | `CanvasLinkCancel` 记录 | 视觉与行为契约 |
| :--- | :---: | :---: | :--- |
| 仅 `Press(Left)` 未释放，或按住期间 `Move` | **`0`** | 无 | 该 `span_index` 全部跨行分片同步呈 `pressed_color` |
| 在同一 `span_index` 第 0 行按下，移至该 `span_index` 第 1 行分片释放 | **`1`** | 无 | 同一逻辑链接跨行分片互通，`count` 递增 `+1` |
| 连续两次完整 `Press(Left) -> Release(Left)` | **`2`** | 无 | 第 1 次 `count = 1`，第 2 次 `count = 2`（不吞连击） |
| 在 `span_index = 0` 按下，移至相邻 `span_index = 1`（即使同 `link_id`）释放 | **`0`** | 无 | 释放目标 `span_index` 不一致，不触发任何一方 |
| 在链接上按下后拖动触发外层 `ScrollRect` 滚动（`ScrollGesture::Active`）后释放 | **`0`** | `ScrollCapture` | 滚动接管当帧清除链接按压态，松手零误点 |
| 左键按住期间按下右键／中键或收到 `PointerAction::Cancel` | **`0`** | `Host` | 按 `PointerAction::cancels_capture()` 立即清零捕获 |

---

### 3.2 按下后来源失效的 8 类立即取消契约（`I-1` .. `I-8`）

在 `ActiveLinkPress { entity, canvas, span_index, link_id, origin }` 存活期间，每次 `layout_frame` 后的 `refresh_pointers` 以及 `Release(Left)` 结算前，强制执行 `validate_link_press`：

1. **`I-1 EntityDespawned`**：`entity` 或所属 `canvas` 实体已销毁。
2. **`I-2 HierarchyDeactivated`**：`entity` 或任一祖先变为 `SceneActive(false)`。
3. **`I-3 MarkupOrRaycastDisabled`**：`UiText` 被移除、`UiText.rich_text` 变为 `false`，或（无 `UiTextLinks` 且 `UiText.raycast_target` 变为 `false`）。
4. **`I-4 InteractableDisabled`**：`UiTextLinks.interactable == false`，或有效 `CanvasGroup` 的 `effective_interactable == false` / `effective_blocks_raycasts == false`。
5. **`I-5 LinkIdentityMutated`**：按下期间 `UiText.text` 或本地化译文更新，导致 `parsed_links.get(span_index)` 不存在或其 `link_id != active_press.link_id`（例如按下 `"claim_reward"` 期间脚本把文本改成 `"delete_save"`，绝不误触新链接）。
6. **`I-6 ClippedOrMovedOut`**：滚动、动画或布局变更导致释放时刻指针不再落在 `(entity, span_index, link_id)` 的可见未裁剪分片内。
7. **`I-7 ModalOccluded`**：`UiDropdown` 弹层或上层阻断节点遮挡指针位置。
8. **`I-8 HostFocusLostOrStopped`**：窗口失焦 `FocusLost`、会话暂停 `nav.paused` 或编辑器退出 `Stop`。

**单向不可复活铁律**：一旦任一条件触发，`active_link_press` 立即置 `None` 并追加 `CanvasLinkCancel { entity, span_index, link_id, reason }`；即便在松开左键前宿主又重新启用组件或改回原文本，本次 `Release(Left)` 仍固定产出 **`0`** 次点击，必须重新执行下一次 `Press(Left)`。

---

### 3.3 同帧确定性事件顺序与 `CanvasTrace` 观测格式

有效 `Release(Left)` 命中原捕获 `(entity, canvas, span_index, link_id)` 时，在同一调用栈内严格按以下 6 步执行：

1. **清除按压并递增计数**：清除 `pointer.link_press`；将该实体 `(span_index, link_id)` 累计点击计数自增为 `count >= 1`，构造 `CanvasLinkClick { entity, canvas, span_index, link_id, count }`。
2. **抑制祖先 `UiButton`**：本指针样本中将 `button_target` 置为 `None`，确保父级 `UiButton` 的 `CanvasClick` 计数保持不变（`0` 误触发）。
3. **写入返回事件与标准回放轨迹**：挂载至 `CanvasPointerEvent.link_click = Some(click.clone())`；`CanvasTrace` 输出确定性单行日志：
   ```text
   Canvas link-click: entity="Txt_WrapAdjacent" link_id="lore_north" span=0 count=1
   Canvas link-cancel: entity="Txt_Volatile" link_id="claim_once" span=0 reason=Disabled
   ```
4. **执行声明式 `TextLinkClickBinding`**：按 `SetText`（替换 `{linkId}`、`{spanIndex}`、`{clickCount}`）／`ToggleEntityActive`／`ScriptCallback` 更新目标状态。
5. **派发实体脚本回调**：若 `entity` 挂载有效 `ScriptComponents`，按槽位升序调用 `onCanvasLinkClick(linkId, spanIndex, count)`（单槽异常按 `me-script` 事务原子回滚，不中断宿主）。
6. **同帧布局重算与二次指针刷新**：若第 4 或第 5 步置位 `layout_changed == true`，当场重跑 `layout_frame` 与 `refresh_pointers`，保证紧随其后的渲染与下一输入样本读取最新几何。

---

## 4. 原创可测夹具、双分辨率真值与双端可失败断言

### 4.1 确定性几何测试字体与场景夹具（`assets/canvas-text-inline-sprites/`）

复用 [canvas-font-assets.md](file:///G:/work/github/MEgine/docs/designs/canvas-font-assets.md) 程序化实心矩形测试字体构造规程（配对 `.meta` 并通过 `npm run check:asset-meta`）：
- **测试字体度量**：`units_per_em = 1000`，`ascender = 800`，`descender = -200`，`line_gap = 0`；ASCII 可见字符与空格推进宽固定 `0.50 em`（`font_size = 20.0` 时精确 `10.0 px`），CJK 表意文字与全角标点推进宽固定 `1.00 em`（`font_size = 20.0` 时精确 `20.0 px`）。
- **画布基准配置**：`LinkMatrix.mscene.ron` 采用 `ScreenSpaceOverlay`，`CanvasScaler::ScaleWithScreenSize { reference_resolution: [1280.0, 720.0], match_width_or_height: 0.5 }`（`1280×720` 下 `scale = 1.00`，`960×540` 下 `scale = 0.75`）；统一 `font_size = 20.0`，`line_height_scale = 1.5`（单行高精确 `30.0` 逻辑像素），画布清屏底色 `[24, 28, 36, 255]`。

**五大测试工位精确布局**：
1. **`Txt_WrapAdjacent`**（左上锚定逻辑框 `[40, 40, 200, 120]`，`wrap = true, rich_text = true`，挂载 `UiTextLinks::default()`）：
   文案：`"公告：<link=\"lore_north\">北境长城烽火预警</link><link=\"act_join\">参战</link><link=\"act_skip\">略过</link>"`
   - 第 0 行（`y ∈ [40, 70)`）：`"公告："`（`x ∈ [40, 100)`，纯文本）+ `lore_north` 分片 `(span=0, line=0)` `"北境长城烽火预"`（`7` 字 = `140 px`，**`rect = [100, 40, 140, 30]`**）。
   - 第 1 行（`y ∈ [70, 100)`）：`lore_north` 折行尾分片 `(span=0, line=1)` `"警"`（**`rect = [40, 70, 20, 30]`**）+ 紧邻 `act_join` `(span=1, line=1)` `"参战"`（**`rect = [60, 70, 40, 30]`**）+ 紧邻 `act_skip` `(span=2, line=1)` `"略过"`（**`rect = [100, 70, 40, 30]`**）+ 行尾留白 `x ∈ [140, 240)`；底部留白 `y ∈ [100, 160)`。
2. **`Txt_Rotated`**（中心锚点位于屏幕逻辑 `(480, 120)` 即根平面 `(-160, +240)`，`pivot = (0.5, 0.5)`，`size_delta = (200, 60)`，**`rotation_degrees = 30.0`**，`h_align = Center, v_align = Middle, rich_text = true`）：
   文案：`"<link=\"rot_portal\">星门跃迁</link>"`（局部顶向下链接盒精确为 **`x ∈ [-40, +40), y ∈ [-15, +15)`**）。
3. **`Clip_Viewport` -> `Txt_Clipped`**（`RectMask2D` 逻辑裁剪窗 `[720, 40, 220, 60]`，即 `y ∈ [40, 100)`）。子文本从 `y=48` 开始，第 0 行为 `[720, 48, 120, 30]`。第 1 行 `<link="clip_half">半裁边链</link>` 为 `[720, 78, 80, 30]`，`[78, 100)` 内有固定字形可见，`[100, 108)` 被裁。第 2 行 `<link="clip_out">全裁外链</link>` 为 `[720, 108, 80, 30]`，整行被裁。
4. **`Txt_Volatile`**（逻辑框 `[40, 240, 240, 60]`，`rich_text = true`）：文案 `"<link=\"claim_once\">领取首通奖励</link>"`（`rect = [40, 240, 120, 30]`），用于验证按下后禁用、改词与失焦失效。
5. **`Txt_LegacyLiteral` & `Txt_EscapedBroken`**：
   - `Txt_LegacyLiteral`（逻辑框 `[40, 340, 360, 60]`，省略 `rich_text` 字段验证默认 `false`，`raycast_target = true`）：`"<link=\"legacy_id\">旧版字面量</link>"`。
   - `Txt_EscapedBroken`（逻辑框 `[40, 420, 460, 60]`，`rich_text = true`）：`"\\<link=\"esc\"\\>字面\\</link\\> <link=\"\">空</link> <link=\"ok\">有效</link>"`。

---

### 4.2 双分辨率回放与可失败断言真值总表（`LK-01` .. `LK-10`）

所有坐标均经 Python IEEE-754 精确验算；任一实现若将跨行链接合并为单外包框、忽略半开边界、跳过旋转逆矩阵、忽略裁剪门禁、在按下失效后仍触发点击或误解析旧字面量，对应断言将**立即确定性失败**：

| 用例编号 | 操作序列（`1280×720` 坐标 / 括号内为 `960×540` 坐标） | 局部映射 / 几何落点 | 期望 `CanvasLinkClick` | 期望取消／诊断与可失败反证断言 |
| :--- | :--- | :--- | :--- | :--- |
| **LK-01 跨行双分片同链点击** | 1) 点击 `(170, 55)` / `(127.5, 41.25)`<br/>2) 点击 `(50, 85)` / `(37.5, 63.75)`<br/>3) 在 `(170, 55)` 按下 -> 移至 `(50, 85)` 释放 | 1) `lore_north` 第 0 行分片<br/>2) `lore_north` 第 1 行分片<br/>3) 跨行同 `span=0` 释放 | 依次触发 `lore_north`：`count=1`、`count=2`、`count=3`（共 `3` 次） | 悬停任一分片时两行分片采样色同步由 `[61,185,255]` 升至 `[141,220,255]`（`±2` LSB） |
| **LK-02 同行紧邻双链与半开边界** | 1) 点击 `(80, 85)` / `(60, 63.75)`<br/>2) 点击精确分界 `(100, 85)` / `(75, 63.75)`<br/>3) 在 `(80, 85)` 按下 -> 移至 `(120, 85)` 释放 | 1) `act_join` `[60, 100)`<br/>2) 半开边界 `x=100` 归属 `act_skip` `[100, 140)`<br/>3) `span 1 -> span 2` 跨链释放 | 1) `act_join (span=1, count=1)`<br/>2) `act_skip (span=2, count=1)`<br/>3) **`0` 次事件** | 若采用闭区间 `[60, 100]` 将导致双触发或错中 `act_join` 而失败 |
| **LK-03 四类空白与纯文本点击** | 依次点击：行首纯文本 `(70, 55)`、第 1 行右侧空白 `(180, 85)`、末行下方空白 `(120, 130)` | 若误将 `lore_north` 两行合并为 `[40..240, 40..100]` 外包框，`(70, 55)` 与 `(180, 85)` 将误触发！ | **全部 `0` 次事件** | **外包框反证陷阱**：任何外包框合并实现必在 `(70, 55)` 与 `(180, 85)` 处失败 |
| **LK-04 `+30°` 旋转命中与 AABB 陷阱** | 1) 点击旋转中心 `(480, 120)` / `(360, 90)`<br/>2) 点击旋转右翼 `(505.98, 105.00)` / `(379.49, 78.75)`<br/>3) 点击陷阱点 `(510.00, 132.00)` / `(382.50, 99.00)`<br/>4) 点击框内留白 `(490.65, 88.45)` / `(367.99, 66.34)` | 1) `local=(0, 0)` 命中<br/>2) `local=(+30, 0)` 命中<br/>3) `local=(+19.98, +25.39)`（越出 `[-15,+15)` 行高）<br/>4) `local=(+25, -22)` 框内留白 | 1) `rot_portal (count=1)`<br/>2) `rot_portal (count=2)`<br/>3) **`0` 次事件**<br/>4) **`0` 次事件** | **旋转反证陷阱**：未旋转 `[440..520, 105..135]` 屏幕框实现会在 `(510, 132)` 产生伪命中而失败 |
| **LK-05 `RectMask2D` 半行可见与裁出拦截** | 1) 点击半裁行可见部 `(760, 96)` / `(570, 72)`<br/>2) 点击同一行裁出部 `(760, 101)` / `(570, 75.75)`<br/>3) 点击全裁行 `(760, 125)` / `(570, 93.75)` | 1) `y=96 < 100`（`in_clip=true`）<br/>2) `y=101 >= 100`（`in_clip=false`）<br/>3) `y=125 >= 100`（`in_clip=false`） | 1) `clip_half (count=1)`<br/>2) **`0` 次事件**<br/>3) **`0` 次事件** | `(750,96)` 取常态色，`(750,100)` 取底色。扫描裁剪线下方两个链接覆盖区域，验证无像素泄漏。 |
| **LK-06 按下后禁用与“禁用再恢复”取消** | 在 `Txt_Volatile` `(100, 255)` `Press(Left)` -> 置 `interactable = false` -> 再置回 `interactable = true` -> 同点 `Release(Left)` | 按下期间触发 `I-4` 单向失效 | **`0` 次事件** | 精确记录 `1` 条 `CanvasLinkCancel { reason: Disabled }`，验证单向不可复活铁律 |
| **LK-07 按下后文本改写防串号** | 在 `(100, 255)` `Press(Left)`（原 `claim_once`） -> 保持按住将文本改为 `"<link=\"wipe_all\">清空存档</link>"` -> 同点 `Release(Left)` | `link_id` 由 `"claim_once"` 变为 `"wipe_all"`，触发 `I-5` | **`0` 次事件**（严禁误触 `wipe_all`） | 精确记录 `1` 条 `CanvasLinkCancel { reason: LinkMutated }` |
| **LK-08 按下后失焦与 `ScrollRect` 抢占** | 1) 按下后注入 `FocusLost` 再释放<br/>2) 在可滚容器内链接按下后垂直拖拽 `24 px` 触发滚动再释放 | 1) 触发 `I-8`<br/>2) 触发 `ScrollCapture` | **全部 `0` 次事件** | 分别记录 `Host` 与 `ScrollCapture` 取消事件 |
| **LK-09 旧字面量 `rich_text: false` 兼容** | 点击 `Txt_LegacyLiteral` 内 `<link=` 标签字形处与 `"旧版字面量"` 中心 `(180, 355)` | `rich_text == false` 零链接区段 | **`0` 次事件** | 画面可见完整 `<link="legacy_id">` 字形，`0` 条诊断，重存 RON 零差异 |
| **LK-10 转义与损坏标签隔离** | 在 `Txt_EscapedBroken` 依次点击转义区、空 ID 区与尾部 `"有效"` 链接区 | 仅尾部 `<link="ok">有效</link>` 生成唯一 `span=0` | 前两处 `0` 次，第 3 处触发 `ok (span=0, count=1)` | 精确产出 `1` 条 `EmptyLinkId` 诊断（转义区 `0` 诊断），局部坏标签不波及后续好链接 |

LK-09 的保存门禁走 Editor `Save Scene` 命令。打开包含字面量标记、原有 `.meta`、注释及 CRLF 的旧场景后直接保存，逐字节对比两份原文件。通过 Editor 事务编辑文本，再保存、重开并核对值与场景标题。第二次直接保存核对场景与现有侧车再次保持字节一致。命令为 `cargo test --locked --offline -q -p me-editor --bin me-editor lk09_editor_save_preserves_legacy_ron_and_existing_sidecar -- --nocapture`。

---

### 4.3 定向检查与双端后台无窗口验收规程

遵循 [AGENTS.md](file:///G:/work/github/MEgine/AGENTS.md) 规则，临时回放日志与离屏截图统一输出至 `tmp/docs-artifacts/canvas-text-links/`，禁止写入 `docs/`：

1. **单任务快速检查命令**：
   ```powershell
   python scripts/check-arch.py
   npm run check:asset-meta
   cargo test --locked --offline -q -p me-ui-bridge --lib -- canvas_text_links_
   ```
2. **固定候选的双端无窗口共享回放**（`$editor`、`$player` 为同源候选程序）。每个入口运行 LK-01～10，覆盖 `1280×720` 与 `960×540`，输出 RON 事件与几何断言。固定字体场景的抓帧与像素采样另由批次按 §4.1 执行。
   ```powershell
   $outDir = "tmp/docs-artifacts/canvas-text-links"
   New-Item -ItemType Directory -Force -Path $outDir | Out-Null
   & $editor --nographics --verify-canvas-text-links "$outDir/editor-report.ron"
   & $player --nographics --verify-canvas-text-links "$outDir/player-report.ron"
   ```
   验收通过判据：Editor 与 Player 双端退出码均为 `0`，`LK-01..LK-10` 的 `Canvas link-click` 与 `Canvas link-cancel` 行序列双端逐行一致，祖先 `UiButton` 误触发计数为 `0`，双分辨率离屏 PNG 在链接常态／悬停／按压／裁剪采样点处与真值误差 `<= 2` LSB。

3. **固定字体 Editor Game 定向探针**复用 Game 指针回放，采集 LK-01 的跨行状态色和 LK-05 的裁剪像素与点击。复跑命令见 [共用夹具](../../assets/canvas-text-inline-sprites/README.md)。
