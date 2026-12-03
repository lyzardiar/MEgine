# Canvas 矩形遮罩、滚动区域与文本输入规格

- **任务编号**：`task_87ebb39f`
- **所属分期**：[unity-capability-roadmap.md](unity-capability-roadmap.md) Phase 2B（复合控件与中文输入闭环）
- **前置规格**：[canvas-render-modes-and-input.md](canvas-render-modes-and-input.md)（`task_5fc516d7`）· [canvas-render-modes-and-input-ue.md](canvas-render-modes-and-input-ue.md) · [canvas-2d-mvp.md](canvas-2d-mvp.md)
- **实现基线**：`rewrite/v2` 提交 `d8883db`（含 `me-ui`、`me-ui-bridge`、`me-platform::InputState` 与 `cosmic-text` 排版底座）

---

## 1. 范围与模块切分

本规格在 [canvas-render-modes-and-input.md](canvas-render-modes-and-input.md) 定义的三模式投影（`ScreenSpaceOverlay / ScreenSpaceCamera / WorldSpace`）、子节点旋转、`CanvasClip` 裁剪链与 `CanvasRuntime` 事件队列基础上，定义 **`RectMask2D`**、**`ScrollRect`** 与 **`UiInputField`** 三个核心组件的数据结构、嵌套裁剪、滚轮与拖拽事件消费、子按钮点击取消、文本焦点生命周期及中文 IME 组合／提交／取消规则。滚动条（`Scrollbar`）、惯性回弹物理（`Elastic/Inertia`）、富文本标签及模板缓冲异形 `Mask` 不在本规格范围。

| Crate | 模块职责与 `scripts/check-arch.py` 合规边界 |
| --- | --- |
| `me-platform` | 在 `input.rs` 补齐 `is_mouse_just_released`、`is_key_just_released` 及 `Home / End` 键位映射；保留纯平台层无 ECS 依赖。 |
| `me-ui` | 新增单文件 `<= 600` 行的纯算法模块（`scroll_math.rs`、`text_edit.rs`）：提供无 ECS 的 `RectMask2D` 内缩求解、`ScrollRect` 局部空间增量与归一化位置换算、UTF-8 `char` 边界光标／选区／输入过滤与 IME `preedit` 合成状态机。 |
| `me-scene` | 在 `canvas.rs` 与 `format.rs` 持久化 `RectMask2D`、`ScrollRect`、`UiInputField` 及同场景 `CanvasEntityBinding` 引用；在 `canvas_transaction.rs` 支持组件增删改撤销与删除重连。 |
| `me-ui-bridge` | 扩展 `CanvasFrame`、`CanvasClip` 与 `CanvasRuntime`（拆分为 `canvas_scroll.rs`、`canvas_input_field.rs`）：统一驱动三模式下的多级裁剪、滚轮与拖拽捕获、子按钮取消、焦点管理、光标／选区／预编辑下划线绘制及动作回调。 |
| `me-editor` / `me-player` | 接入 `GameObject > UI` 新建模板与 Inspector 检视器；打通宿主滚轮、键盘与 `winit::event::Ime` 到聚焦 `CanvasRuntime` 的转发及 `Window::set_ime_cursor_area` 更新；提供 `--nographics --verify-canvas-controls <输出目录>` 与扩展后的 `--canvas-event-script <RON>`。 |

---

## 2. 组件数据字段与默认值

### 2.1 矩形遮罩（`RectMask2D`）

`RectMask2D` 声明 `#[require(RectTransform)]` 与 `#[serde(default)]`。与 `UiImage.clip_children` 不同，`RectMask2D` 自身**不产生任何绘制图元，也不作为 `raycast_target` 阻挡射线**（除非同实体显式挂载了开启 `raycast_target` 的 `UiImage` / `UiText`），仅向后代子树推入矩形裁剪边界。

| 字段 | 类型 | 缺省值 | 生效规则与非法值处理 |
| --- | --- | --- | --- |
| `enabled` | `bool` | `true` | 为 `false` 时跳过该遮罩，后代继承父级原 `ClipChainId`。 |
| `padding` | `[f32; 4]` | `[0.0, 0.0, 0.0, 0.0]` | 依次为 **`[left, bottom, right, top]`**（节点未旋转局部 Y-up 单位）。正值向内收缩可见区，负值向外扩展可见区；非有限分量在运行时按 `0.0` 处理并记一次诊断。 |
| `softness` | `[u32; 2]` | `[0, 0]` | `[soft_x, soft_y]` 的运行时单位、边缘柔化及旧档语义见 [RectMask2D Softness](canvas-rect-mask-softness.md)。零值保持硬裁剪，几何命中与软权重独立。 |

### 2.2 滚动区域（`ScrollRect`）

`ScrollRect` 声明 `#[require(RectTransform)]` 与 `#[serde(default)]`。实体引用复用 `CanvasEntityBinding`（`Unassigned` \| `Entity(u64)` \| `Missing(u64)`）。

| 字段 | 类型 | 缺省值 | 生效规则与非法值处理 |
| --- | --- | --- | --- |
| `enabled` | `bool` | `true` | 为 `false` 时不响应滚轮与拖拽，保持当前 `content` 局部坐标不变。 |
| `viewport` | `CanvasEntityBinding` | `Unassigned` | `Unassigned` 时默认取 **`ScrollRect` 自身实体**作为视口矩形；显式绑定时须指向同一 `UiCanvas` 根下的存活实体（含自身或其后代），否则报告一次 `InvalidScrollViewport` 并禁用滚动交互。 |
| `content` | `CanvasEntityBinding` | `Unassigned` | 必填引用，须指向同一 `UiCanvas` 根下且严格位于有效 `viewport` 后代链中的含 `RectTransform` 实体。`Unassigned`、`Missing` 或拓扑非法时分别报告一次 `ScrollContentUnassigned` / `InvalidScrollContent` 并跳过滚动。 |
| `horizontal` | `bool` | `false` | 是否启用水平轴（局部 X）滚动。 |
| `vertical` | `bool` | `true` | 是否启用垂直轴（局部 Y）滚动。两轴同为 `false` 时不捕获拖拽或消费滚轮。 |
| `movement_type` | `ScrollMovementType` | `Clamped` | `Clamped`（硬边界钳制，内容不越出视口）\| `Unrestricted`（无边界限制）。 |
| `scroll_sensitivity` | `f32` | `24.0` | 每标准滚轮行（`1.0` line）对应的 `viewport` 局部空间位移量。非有限值回退为 `24.0`。 |
| `drag_threshold_px` | `f32` | `6.0` | 触发拖拽接管并取消子控件点击的最小窗口物理像素位移。要求有限且 `>= 0.0`，负值钳制为 `0.0`。 |
| `normalized_position` | `[f32; 2]` | `[0.0, 1.0]` | 持久化初始／编辑态归一化位置（`x: 0=最左, 1=最右`；**`y: 1=最顶, 0=最底`**，对齐 Unity uGUI 约定）。`Clamped` 模式下每分量钳制至 `[0.0, 1.0]`。 |

### 2.3 文本输入框（`UiInputField`）

`UiInputField` 声明 `#[require(RectTransform)]` 与 `#[serde(default)]`。标准创建模板自动生成根实体（`UiImage` 底板 + `UiInputField`）→ 子节点 `TextArea`（挂载 `RectMask2D`）→ 孙节点 `Placeholder`（`UiText`）与 `Text`（`UiText`，`raycast_target = false`）。

| 字段 | 类型 | 缺省值 | 生效规则与非法值处理 |
| --- | --- | --- | --- |
| `interactable` | `bool` | `true` | 为 `false` 时禁止聚焦（若正持有焦点则立即失焦并清理 `preedit`），背景乘算 `disabled_color`。 |
| `text` | `String` | `""` | 已提交的 UTF-8 字符串。加载时按 `line_type`、`content_type` 与 `character_limit` 规范化。 |
| `character_limit` | `u32` | `0` | 最大 **Unicode 标量值（`char`）个数**。`0` 表示不设业务上限（底层固定硬上限为 `4096` 个 `char` 且不超过 `16384` UTF-8 字节）。严格按 `char` 计数截断，每个汉字或 ASCII 字符均计为 `1`。 |
| `line_type` | `InputLineType` | `SingleLine` | `SingleLine`（剥离 `\r`/`\n`，`Enter` 提交失焦）\| `MultiLineSubmit`（`Shift+Enter` 插入 `\n`，单独 `Enter` 提交失焦）\| `MultiLineNewline`（`Enter` 插入 `\n`，仅失焦结束编辑）。 |
| `content_type` | `InputContentType` | `Standard` | `Standard`（除控制字符外全放行）\| `IntegerNumber`（首位可选 `-` 及 `0..=9`）\| `DecimalNumber`（首位可选 `-`、数字及至多一个 `.`）\| `Password`（真实 `text` 不变，已提交字符在展示层替换为等数量 `'*'`）。 |
| `read_only` | `bool` | `false` | 为 `true` 时可聚焦移动光标与复制，忽略插入、删除与 IME 提交。 |
| `text_entity` | `CanvasEntityBinding` | `Unassigned` | 绑定显示正文的后代 `UiText`（`Unassigned` 或失效时记一次 `InputTextTargetMissing`，内存编辑仍可工作）。 |
| `placeholder_entity` | `CanvasEntityBinding` | `Unassigned` | 绑定占位符 `UiText`；仅当 `text.is_empty() && ime_preedit.is_empty()` 时显示该节点，否则跳过其绘制。 |
| `normal_color` / `focused_color` / `disabled_color` | `[f32; 4]` | `[1,1,1,1]` / `[0.88,0.94,1,1]` / `[0.55,0.55,0.58,0.65]` | 作用于同实体 `UiImage` 的状态乘算色；聚焦态额外绘制光标竖线（`2.0` 逻辑单位宽）与选区底色 `[0.24, 0.52, 0.96, 0.38]`。 |
| `on_value_changed` | `InputTextBinding` | `None` | `None` \| `SyncText { target_name, prefix }` \| `ScriptCallback { fn_name }`。仅当**已提交 `text`** 发生实际变化时触发。 |
| `on_submit` | `InputTextBinding` | `None` | 同上枚举；仅当用户在非组合态按 `Enter`（`SingleLine` / `MultiLineSubmit`）显式提交时触发。 |

---

## 3. 嵌套裁剪、滚动几何与事件分流规则

### 3.1 `RectMask2D` 与 `UiImage.clip_children` 统一嵌套裁剪

1. **局部裁剪框计算**：设节点未旋转局部矩形尺寸为 $(W, H)$、轴心为 $(v_x, v_y)$，`RectMask2D.padding = [L, B, R, T]`，则推入 `CanvasClip` 的局部矩形为：
   $$x_{\min} = -v_x W + L, \quad x_{\max} = (1 - v_x) W - R, \quad y_{\min} = -v_y H + B, \quad y_{\max} = (1 - v_y) H - T$$
   - 若 $W \le 0$、$H \le 0$、$x_{\min} \ge x_{\max}$ 或 $y_{\min} \ge y_{\max}$，该子树可见裁剪集为空，全部后代**既不生成绘制实例也不参与命中候选**。
   - 若同一实体同时启用 `UiImage.clip_children` 与 `RectMask2D`，先在局部空间对未内缩外框与带 `padding` 框求交，再推入 `CanvasClip`。
2. **多级与跨模式一致性**：
   - 任意层数嵌套（如外层带 `padding` 的 `RectMask2D` → 旋转子容器 `RectMask2D` → `ScrollRect` 视口 `RectMask2D` → `InputField` 文本区 `RectMask2D`）在 `ScreenSpaceOverlay`、`ScreenSpaceCamera` 与 `WorldSpace` 下均复用同一 `ClipChainId` 求交链。
   - 被任意祖先遮罩裁掉的后代区域对射线完全透明：点击落在某子按钮未裁剪框内但位于祖先遮罩可见交集之外时，该子按钮不命中，射线继续向下检测遮罩外或遮罩下方的其它可见控件。

### 3.2 `ScrollRect` 局部空间换算与钳制公式

在有效 `viewport` 的未旋转局部 Y-up 空间（左下角 `(0, 0)`，右上角 `(V_w, V_h)`）求解 `content` 包围框 $[c_{x\min}, c_{x\max}] \times [c_{y\min}, c_{y\max}]$，记内容宽高 $C_w = c_{x\max} - c_{x\min},\; C_h = c_{y\max} - c_{y\min}$，可滚动余量 $\Delta_x = \max(0, C_w - V_w),\; \Delta_y = \max(0, C_h - V_h)$：

1. **归一化位置映射（`Clamped` 模式）**：
   - 水平：$c_{x\min} = -n_x \cdot \Delta_x$（$n_x = 0$ 左对齐，$n_x = 1$ 右对齐；$\Delta_x = 0$ 时锁定初始对齐且读出 $n_x = 0$）。
   - 垂直：**$c_{y\max} = V_h + (1.0 - n_y) \cdot \Delta_y$**（$n_y = 1$ 内容顶边对齐视口顶边 $V_h$；$n_y = 0$ 内容底边对齐视口底边 $0$；$\Delta_y = 0$ 时不滚动且读出 $n_y = 1$）。
   - `begin_play` 初始化以及视口／内容尺寸变化（如窗口缩放、`CanvasScaler` 重算）后，在 `Clamped` 模式下立即重算边界并钳制 `content.anchored_position`，禁止窗口放大后内容悬空越界。
2. **拖拽增量映射**：
   同一指针样本的前一物理坐标 $P_{\text{prev}}$ 与当前物理坐标 $P_{\text{cur}}$ 通过 `CanvasFrame::window_to_local` 分别逆投影至**同一个 `viewport` 局部空间**得到 $p_{\text{prev}}, p_{\text{cur}}$（自动兼容父级旋转、`CanvasScaler` 缩放因子与 `WorldSpace` 透视投影）：
   $$\delta = p_{\text{cur}} - p_{\text{prev}}$$
   仅将启用轴的分量叠加至 `content.anchored_position`（若 `!horizontal` 则 $\delta_x = 0$；若 `!vertical` 则 $\delta_y = 0$），`Clamped` 模式下随即钳制至合法区间。

### 3.3 拖拽与子按钮／输入框分流及滚轮消费契约

1. **两阶段指针捕获与子控件取消（Drag vs Click Disambiguation）**：
   - **`Press(Left)` 阶段**：命中叶子可见节点 $H$ 后，同时记录最近祖先可交互控件 `pending_control`（`UiButton` 或 `UiInputField`）与从内到外的启用态 `ScrollRect` 祖先链 `pending_scrolls`（记录起点窗口物理像素 $P_0$）。此时子按钮正常进入 `Pressed` 视觉态，**尚不触发 `InputField` 聚焦**（焦点在未发生拖拽的 `Release` 时提交，防止按住列表内输入框拖移列表时误弹输入法）。
   - **`Move` 阶段（左键按住期间）**：
     - 计算窗口物理像素距离 $d = \|P - P_0\|_2$。
     - 当 $d < \text{drag\_threshold\_px}$ 时：保持候选点击态，不滚动 `content`。
     - 一旦 $d \ge \text{drag\_threshold\_px}$ 且存在启用轴与主位移方向匹配（$|\delta_x| \ge |\delta_y|$ 优先匹配 `horizontal`，否则优先匹配 `vertical`，再回退最内层启用 `ScrollRect`）的祖先 $S$：
       1) **$S$ 立即接管指针捕获（`active_scroll_drag = Some(S)`）并消费后续全部 `Move` 与 `Release` 事件**；
       2) **立即取消子控件点击候选**：向 `ButtonPointer` 发送取消（子按钮立刻从 `Pressed` 退回 `Normal`，即使后续把指针拖回原按钮上方松开左键，也**绝不触发 `CanvasClick` 或激活 `InputField` 焦点**）；
       3) 以当前点更新 `content.anchored_position` 并立即重算当前帧 `CanvasFrame`。
   - **`Release(Left)` 阶段**：
     - 若处于 `active_scroll_drag`：清空拖拽捕获并消费该次 `Release`，产生 `0` 次点击；
     - 若未触发拖拽接管（全程 $d < \text{drag\_threshold\_px}$）：正常执行 `ButtonPointer` 释放命中判定（触发 `UiButton` 点击或将焦点授予目标 `UiInputField`）。
2. **滚轮事件（`Wheel`）归一化与消费规则**：
   - 宿主将 `MouseScrollDelta::LineDelta(lx, ly)` 直接作为行数，`PixelDelta(px, py)` 按 `[px, py] / (24.0 * dpi_scale)` 折算为等效行数 `(wx, wy)`。
   - 换算至 `viewport` 局部内容位移：`Δcontent = [-wx * scroll_sensitivity, -wy * scroll_sensitivity]`（向下滚轮 `wy < 0` 使内容向上平移 `+Δy`，露出下方列表项）。
   - 在当前光标位置（须通过 `ClipChain` 可见性检查）自内向外查找首个启用对应滚动轴的 `ScrollRect`：命中后更新并钳制其 `content`，若左键正处于未升级拖拽的按下态则同步取消子按钮按下态，并**标记该滚轮事件已被游戏 Canvas 消费**（Editor Play 模式下不得穿透缩放视口或滚动面板）。

---

## 4. `UiInputField` 文本焦点与中文 IME 规范

### 4.1 焦点获取、编辑、提交与失焦矩阵

每个宿主视图在 `CanvasRuntime` 内最多持有 **1 个**聚焦输入框 `focused_input: Option<FocusedInputState>`：

| 触发动作 | `UiInputField` 状态与回调行为 |
| --- | --- |
| **点击（未升级拖拽的 `Press + Release`）落在可交互 `UiInputField` $F$ 内** | 若原聚焦为另一输入框 $F_0 \ne F$，先清理 $F_0$ 未提交的 `preedit` 并退出 $F_0$ 焦点。激活 $F$：保存编辑前快照 `original_text = F.text.clone()`，将释放点逆变换至 `text_entity` 局部坐标定位最近的 UTF-8 `char` 索引作为光标位置，开启宿主窗口 `set_ime_allowed(true)` 并更新 `ime_cursor_area`。 |
| **常规字符输入 / `Backspace` / `Delete`（`composing == false` 且 `!read_only`）** | 若存在选区先删除选区 `char` 范围；插入字符逐 `char` 经 `line_type` 与 `content_type` 过滤后截断至剩余 `character_limit`（按 `char` 计），更新 `F.text` 与光标；若 `F.text` 较修改前变化则触发一次 `on_value_changed`。 |
| **按 `Enter`（`composing == false`，`SingleLine` 或无 `Shift` 的 `MultiLineSubmit`）** | 保留当前已提交 `F.text`，**触发一次 `on_submit`**，清除焦点并关闭游戏侧 IME 请求。 |
| **按 `Escape`（`composing == false`）** | **取消本轮编辑**：将 `F.text` 还原为聚焦时的 `original_text`（若发生回退则触发一次 `on_value_changed`），**不触发 `on_submit`**，退出 `InputField` 焦点。在 Editor Play 模式下，本次 `Esc` 由 `CanvasRuntime` 消费，**不释放** `Game` 视口捕获；无输入框聚焦时再次按 `Esc` 才释放 `Game` 视口捕获。 |
| **点击 `Game` 视口内输入框外部（如空白处或另一枚 `UiButton` $B$）** | 丢弃 $F$ 未提交的残余 `preedit`，**保留已提交的 `F.text`**（不触发 `on_submit`），退出 $F$ 焦点；**同一次点击不吞事件**，继续正常命中并触发按钮 $B$。 |
| **窗口失焦（`Focused(false)`）、Editor 暂停／切面板、组件设 `interactable=false`、`SceneActive(false)` 或实体销毁** | 丢弃未提交的 `preedit`，保留已提交的 `F.text`，立即释放焦点与指针捕获；Editor 执行 `Stop` 时随 `edit_snapshot` 完整还原编辑态初始 `text`。 |

### 4.2 中文 IME 组合（Preedit）、提交（Commit）与取消规则

1. **组合更新 `Ime::Preedit(preedit_str, cursor_utf8)`**：
   - 当 `preedit_str` 非空时：标记 `composing = true`，校验 `cursor_utf8` 是否落在合法 UTF-8 字符边界及 `0..=preedit_str.len()` 内（越界则回退至末尾）。
   - **渲染与隔离保证**：展示层将 `preedit_str` 临时拼入 `F.text` 当前光标处渲染并附加 `1 px` 组合下划线，但 **`F.text` 字段本身保持不变，绝不触发 `on_value_changed`**。
   - **组合期按键保护**：当 `composing == true` 时，忽略同帧到达的普通 `typed_chars`、`Backspace`、`Delete`、`Enter`、`Escape` 与方向键对已提交 `F.text` 及焦点的直接修改，交由 IME 事件流独占驱动。
2. **组合取消 `Ime::Preedit("", _)` 或 `Ime::Disabled`（当 `composing == true` 时）**：
   - 清空 `preedit`，置 `composing = false`；已提交的 `F.text` 与 `original_text` 保持原样不变，不触发 `on_value_changed` 或 `on_submit`，且 **`UiInputField` 继续保持聚焦状态**（用户在候选框按 `Esc` 取消拼音后可立即继续打字）。
3. **候选上屏提交 `Ime::Commit(committed_str)`**：
   - 清空 `preedit`，置 `composing = false`；
   - 若 `!read_only && !committed_str.is_empty()`：替换当前选区，按 `line_type` 与 `content_type` 逐 `char` 过滤，并按剩余 `char` 配额截断（例如 `character_limit = 8`、已有 `"Hero"` 共 `4` 个 `char` 时，提交 `"张三丰李四"` 精确写入前 `4` 个汉字变为 `"Hero张三丰李"`，永不产生半个汉字或非法 UTF-8），光标推进至上屏文本末尾，刷新展示文本并触发一次 `on_value_changed`。
4. **单行光标水平跟随与缩放同步**：
   - `SingleLine` 模式下维护运行期 `text_scroll_x: f32`：当光标（或 `preedit` 内部光标）超出 `TextArea` 局部可见左右边界时自动平移文本绘制起点使光标始终可见；窗口缩放或 `CanvasScaler` 比例变化时，先更新布局再重算 `text_scroll_x` 与宿主 `ime_cursor_area`。

### 4.3 场景版本演进与兼容规则

- 在 `EntityRecord` 新增三个带 `#[serde(default, skip_serializing_if = "Option::is_none")]` 的可选字段：`ui_rect_mask_2d`、`ui_scroll_rect`、`ui_input_field`。
- RON 兼容读取全部历史版本（缺省为 `None`）；写出时按主干合入顺序单调递增 `SCENE_SCHEMA_VERSION` 与二进制魔数（衔接前置阶段并保留各历史魔数的独立冻结 `rkyv` 解码器）。
- 未挂载上述三组件的旧 `ScreenSpaceOverlay / Camera / WorldSpace` 场景与按钮交互保持逐像素与逐事件零变化。

### 4.4 需独立桌面会话验证的系统级 IME 行为边界

后台无头事件注入（`ImePreedit` / `ImeCommit`）可 100% 确定性验证引擎状态机、字符截断、排版裁剪与失焦规则，但以下 **5 项操作系统级（Windows TSF / IMM32）耦合行为无法由离屏脚本替代，必须在活动 Windows 桌面会话中独立验收**：

1. **系统候选窗跟随与高分屏对齐**：验证调用 `winit::window::Window::set_ime_cursor_area` 后，微软拼音／第三方输入法候选浮窗在 `me-editor` 停靠 `Game` 视口（含黑边偏移与 `1.25×` 渲染倍率）及 `me-player` 独立窗口、`100% / 150% / 200%` 系统 DPI 下均紧贴输入框光标下方弹出。
2. **OS 组合期硬件按键拦截**：验证真实键盘在拼音组合态按 `Space` / 数字键选词、`Backspace` 删拼音、`Enter` 上屏英文串、`Esc` 关闭候选窗时，操作系统不会向引擎重复派发导致双倍输入或误触编辑器快捷键的 `KeyboardInput` 事件。
3. **Editor 面板输入框与 Game 画布输入框焦点交接**：验证 Play 模式下从 Hierarchy 搜索框直接点击切换到 `Game` 视口内的 `UiInputField`（及反向切换）时，输入法预编辑串干净清理、不串台残留。
4. **候选框展开中途点击外部按钮或 `Alt+Tab` 切窗**：验证系统下发的 `Ime::Commit` / `Ime::Disabled` 与 `Focused(false)` 时序不会造成悬挂下划线或卡死捕获。
5. **中文全角标点与多词连续整句输入**：验证连续输入长句及 `，。！？` 全角标点时 `cosmic-text` 字体回退与光标定位准确无乱码。

---

### 4.5 内容自适应与导航接入契约

- 内容尺寸由布局系统更新。宿主用与渲染一致的 `CanvasView` 调用 `CanvasRuntime::layout_frame`，滚动范围和被裁区域在同一帧重算。`scroll_status(world, entity)` 返回视口、内容、当前归一化位置与两个轴的溢出量。垂直位置顶端为 1、底端为 0。`route_wheel` 返回 `consumed`、`layout_changed` 及更新后的滚动状态。宿主按 `consumed` 阻止事件继续流向视口缩放。`active_scroll_drag(pointer_id)` 和 `take_pointer_cancels` 提供拖拽接管及子控件取消结果。
- 导航可以用 `set_input_focus(world, Some(entity))` 聚焦当前帧中可见、有效、可交互的输入框，失败时保留原焦点。传入 `None` 清空焦点并丢弃预编辑，保留已提交文本。禁用、销毁或改动层级后重新布局会复核焦点。宿主通过 `focused_input`、`input_is_composing` 和 `ime_cursor_area` 同步键盘路由和输入法候选窗。
- `route_key`、`route_text` 与 `route_ime` 返回 `CanvasTextResult`，统一提供 `consumed`、`focused`、`value_changed`、`submitted` 与剪贴板写入请求。键盘与 IME 属于同一宿主事件批次时使用相同毫秒戳。预编辑仅更新显示。实际文本变化触发 `on_value_changed`，显式提交触发 `on_submit`。脚本回调接收实体标识、显示文本和对应事件次数，密码字段的回调只收到掩码。

## 5. Editor 与 Player 后台可复现验收

### 5.1 事件脚本扩展（`--canvas-event-script`）

在 [canvas-render-modes-and-input.md](canvas-render-modes-and-input.md) 第 5.3 节 RON 事件脚本枚举上增量扩展以下确定性动作：

- `Wheel(x, y, dx_lines, dy_lines)`：在物理像素 `(x, y)` 注入滚轮行数；
- `Text(string)`：注入常规可打印文本；
- `Key(Enter | Escape | Backspace | Delete | ArrowLeft | ArrowRight | Home | End)`：注入控制按键；
- `ImePreedit(text, Option<(usize, usize)>)` 与 `ImeCommit(text)`：注入 IME 预编辑与上屏事件；
- `FocusLost`：模拟窗口失焦。

### 5.2 固定验收夹具（`assets/canvas-mask-scroll-input/`）

实现提交提供 `assets/canvas-mask-scroll-input/scenes/Main.mscene.ron` 及配对 `.meta`。画布采用 `ScreenSpaceOverlay` + `ScaleWithScreenSize`（参考分辨率 `1280 × 720`，`match = 0.5`，在 `1280 × 720` 下 `1` 逻辑单位 `= 1 px`；缩放到 `960 × 540` 时精确按 `0.75×` 映射）：

| 区域与核心实体 | 布局与组件参数（`1280 × 720` 基准像素） | 验收覆盖点 |
| --- | --- | --- |
| **左侧底层防穿透参照 `Underlay_StripBtn` / `Outside_LegacyBtn`** | `Underlay_StripBtn` 位于左缘 `X ∈ [40, 80], Y ∈ [120, 440]`（品红 `#FF00FF`）；`Outside_LegacyBtn` 位于列表正下方 `X ∈ [100, 460], Y ∈ [480, 536]`（青色 `#00FFFF`，绑定 `SetText` 更新 `Legacy_Echo` 为 `"Legacy:1"`）。 | 验证被 `RectMask2D.padding` 或 `Viewport` 裁掉的子按钮区域不抢点击，且旧按钮逻辑零回归。 |
| **嵌套遮罩滚动列表 `Outer_Mask` → `Scroll_Root` → `Viewport` → `Content`** | `Outer_Mask` 覆盖 `X ∈ [40, 520], Y ∈ [100, 460]`，挂载 `RectMask2D(padding=[30, 0, 30, 0])` 将可见水平范围收窄至 **`X ∈ [70, 490]`**；子 `Viewport` 覆盖 `X ∈ [50, 510], Y ∈ [120, 440]`（高 `320`），挂载 `RectMask2D(padding=[0,0,0,0])`；**两级嵌套可见交集精确为 `X ∈ [70, 490], Y ∈ [120, 440]`**。<br/>`Scroll_Root`：`vertical=true, horizontal=false, Clamped, sensitivity=32.0, drag_threshold_px=6.0, normalized_position=[0.0, 1.0]`。<br/>`Content`（高 `640`，可滚余量 `320`）内含 4 枚高 `80` 的子按钮：`ItemBtn_0`（初态 `Y ∈ [120, 200]`）、`ItemBtn_2`（初态 `Y ∈ [340, 420]`）、`ItemBtn_3`（初态 `Y ∈ [480, 560]`，**初始被裁在 `Y > 440` 之外**，颜色纯绿 `#00FF00`）。 | 1) 点击 `(60, 160)`（在 `ItemBtn_0` 原框内但被 `Outer_Mask` 左 `padding=30` 裁掉）命中底层 `Underlay_StripBtn`；点击 `(280, 160)` 命中 `ItemBtn_0`。<br/>2) 初态点击 `(280, 500)` 命中 `Outside_LegacyBtn` 而非被裁掉的 `ItemBtn_3`。<br/>3) 在 `ItemBtn_2` 中心 `(280, 380)` 按下并上拖至 `(280, 220)`（位移 `160 px >= 6 px`）释放：`ItemBtn_2` 点击被取消（计数保持 `0`），`ItemBtn_3` 滚入 `Y ∈ [320, 400]` 显示纯绿并可点击触发。 |
| **右侧输入与按钮面板 `Name_InputField` + `Confirm_Btn`** | `Name_InputField` 位于 `X ∈ [600, 1080], Y ∈ [140, 196]`，`character_limit = 8`，`SingleLine`，`on_value_changed = SyncText("Live_Echo", "Val:")`，`on_submit = SyncText("Submit_Echo", "Sub:")`，占位符 `"输入角色名"`。<br/>`Confirm_Btn` 位于 `X ∈ [600, 820], Y ∈ [230, 286]`，绑定 `SetText("Confirm_Echo", "Confirm:{clickCount}")`。 | 覆盖聚焦隐藏占位符、ASCII 输入、中文 `ImePreedit` 取消不改值、中文 `ImeCommit` 按 `8` 个 `char` 精确截断、`Enter` 提交、`Esc` 回滚编辑前快照、点击外部 `Confirm_Btn` 同次保留文本并触发按钮。 |

### 5.3 Editor 后台无窗口验收步骤（`--nographics --verify-canvas-controls`）

验证器将夹具复制到 `<输出目录>/project/`，依次执行并断言以下 6 组检查（全部通过退出 `0`）：

1. **序列化、Inspector 编辑与撤销重做**：修改 `Outer_Mask.padding`、`Scroll_Root.normalized_position` 与 `Name_InputField.character_limit`，验证 `Undo / Redo` 往返一致；保存场景并重开（及 `.mscene.bin` 往返），核对 `.meta` 字节未变且四组 `CanvasEntityBinding` 完整恢复。
2. **嵌套裁剪命中边界**：进入 Play，点击 `(60, 160)` 断言仅 `Underlay_StripBtn` 计数为 `1`（`ItemBtn_0` 为 `0`）且像素 `(60, 160)` 为 `#FF00FF`；点击 `(280, 160)` 断言 `ItemBtn_0` 计数为 `1`；点击 `(280, 500)` 断言 `Legacy_Echo == "Legacy:1"` 且 `ItemBtn_3` 计数为 `0`。
3. **微抖点击、超阈值拖拽取消子按钮与滚轮消费**：
   - 在 `ItemBtn_2` `(280, 380)` 按下，微移 `3 px` 至 `(280, 377)`（`< 6 px`）释放：断言视为有效点击，`ItemBtn_2` 计数变为 `1`，滚动偏移不变；
   - 再次在 `(280, 380)` 按下，上拖 `160 px` 至 `(280, 220)`（`>= 6 px`）后移回或原地释放：断言 `ItemBtn_2` 计数**保持 `1`（点击已取消）**，`Content` 上移 `160`，像素 `(280, 360)` 变为 `ItemBtn_3` 的 `#00FF00`；点击 `(280, 360)` 断言 `ItemBtn_3` 计数变为 `1`；
   - 在 `(280, 300)` 注入 `Wheel(280, 300, 0.0, -10.0)`（请求继续下滚 `320`）：断言 `Content` 精确钳制在底部 `normalized_position.y == 0.0`，且 Scene／Editor 面板滚动状态未受污染。
4. **输入框焦点、中文 IME 组合／取消／提交、`Enter`、`Esc` 与点击外部按钮失焦**：
   - 点击 `(700, 168)` 聚焦输入框，输入 `Text("Hero")`：断言占位符隐藏、`Live_Echo == "Val:Hero"`；
   - 注入 `ImePreedit("ce'shi", Some((0, 6)))`：断言 `Live_Echo` 仍为 `"Val:Hero"`（未提前触发）；紧接注入 `ImePreedit("", None)`（取消组合）：断言 `text == "Hero"` 且输入框**仍持有焦点**；
   - 注入 `ImePreedit("zhang", Some((0, 5)))` 后注入 `ImeCommit("张三丰李四王五")`：断言按 `character_limit = 8` 精确保留 8 个 `char` 为 **`"Hero张三丰李"`**，`Live_Echo == "Val:Hero张三丰李"`，`Submit_Echo` 未触发；
   - 注入 `Key(Enter)`：断言 `Submit_Echo == "Sub:Hero张三丰李"` 且焦点已释放；
   - 再次点击 `(700, 168)` 重新聚焦，注入两次 `Key(Backspace)`（临时变为 `"Hero张三"`），注入 `Key(Escape)`：断言文本回滚为 `"Hero张三丰李"`、焦点释放，且 `Game` 视口仍保持输入捕获；
   - 第三次点击 `(700, 168)` 聚焦，注入两次 `Key(Backspace)`（`"Hero张三"`），直接点击外部 `Confirm_Btn` `(710, 258)`：断言输入框失焦并保留 `"Hero张三"`（`Live_Echo == "Val:Hero张三"`），同时 `Confirm_Echo == "Confirm:1"`。
5. **`CanvasScaler` 窗口缩放联动**：将 `Game` 内容槽调整为 `960 × 540`（`0.75×`），验证已滚到底部的 `ScrollRect` 仍保持 `normalized_position.y == 0.0` 不越界，缩放后坐标 `(210, 270)` 仍命中 `ItemBtn_3`，`(525, 126)` 聚焦输入框并正常接收 `ImeCommit("甲")`。
6. **Play → Stop 还原**：点击 `Stop`，断言 `Content` 回到顶部、`Name_InputField.text` 清空恢复初始值、占位符重新显示、`scene_dirty == false`。

### 5.4 Player 后台无窗口复现命令

所有生成的事件脚本、日志与 PNG 统一写入 `tmp/docs-artifacts/testing-batches/canvas-mask-scroll-input/`：

```powershell
$proof = 'tmp/docs-artifacts/testing-batches/canvas-mask-scroll-input'
New-Item -ItemType Directory -Force -Path $proof | Out-Null

cargo test --locked -p me-platform -p me-ui -p me-scene -p me-ui-bridge -p me-editor -p me-player
cargo build --locked --release -p me-editor -p me-player

$editor = '.\target\release\me-editor.exe'
$player = '.\target\release\me-player.exe'
Get-FileHash -Algorithm SHA256 $editor, $player | Tee-Object -FilePath "$proof/hashes.txt"

& $editor --nographics --verify-canvas-controls "$proof/editor" | Tee-Object -FilePath "$proof/editor-verify.log"
if ($LASTEXITCODE -ne 0) { throw "me-editor --verify-canvas-controls failed ($LASTEXITCODE)" }

$project = "$proof/editor/project"
$scene = 'assets/canvas-mask-scroll-input/scenes/Main.mscene.ron'

# 写入确定性事件脚本：覆盖嵌套遮罩左缘穿透、拖拽滚出 ItemBtn_3 并取消 ItemBtn_2、中文 IME 取消与截断提交、失焦点击按钮及 960x540 缩放
$events = @'
[
    Press(60.0, 160.0), Release(60.0, 160.0),
    Press(280.0, 500.0), Release(280.0, 500.0),
    Press(280.0, 380.0), Move(280.0, 220.0), Release(280.0, 220.0),
    Press(280.0, 360.0), Release(280.0, 360.0),
    Press(700.0, 168.0), Release(700.0, 168.0),
    Text("Hero"),
    ImePreedit("ce'shi", Some((0, 6))),
    ImePreedit("", None),
    ImePreedit("zhang", Some((0, 5))),
    ImeCommit("张三丰李四王五"),
    Key(Enter),
    Press(700.0, 168.0), Release(700.0, 168.0),
    Key(Backspace), Key(Backspace),
    Press(710.0, 258.0), Release(710.0, 258.0),
    Resize(960, 540),
    Wheel(210.0, 225.0, 0.0, -10.0)
]
'@
Set-Content -Encoding UTF8 -Path "$proof/events.ron" -Value $events

& $player --project $project --scene $scene --width 1280 --height 720 --headless-capture "$proof/player-initial-720p.png" |
    Tee-Object -FilePath "$proof/player-initial.log"
if ($LASTEXITCODE -ne 0) { throw "player initial capture failed" }

& $player --project $project --scene $scene --width 1280 --height 720 --canvas-event-script "$proof/events.ron" --headless-capture "$proof/player-final-540p.png" |
    Tee-Object -FilePath "$proof/player-events.log"
if ($LASTEXITCODE -ne 0) { throw "player event-script capture failed" }
```

- **Player 定量判据**：
  1. `player-initial-720p.png`：左内缩裁切外侧 `(60, 160)` 为底层品红色 `#FF00FF`；列表底部外侧 `(280, 500)` 为 `Outside_LegacyBtn` 青色 `#00FFFF`（被裁掉的绿色 `ItemBtn_3` 未溢出）。
  2. `player-events.log`：仅包含 `Underlay_StripBtn`、`Outside_LegacyBtn`、`ItemBtn_3` 与 `Confirm_Btn` 四次 `Canvas click:` 记录，**绝不包含 `ItemBtn_2`**（拖拽取消生效）。
  3. `player-final-540p.png`：输出图像尺寸精确为 `960 × 540`，滚到底部后 `ItemBtn_3` 在缩放后视口内可见，右侧 `Live_Echo`、`Submit_Echo` 与 `Confirm_Echo` 文本区域像素均已完成更新。
