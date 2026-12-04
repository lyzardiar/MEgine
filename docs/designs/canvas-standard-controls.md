# Canvas 标准交互控件（Slider / Toggle / Dropdown）规格

- **任务编号**：`task_fe9cee2d`
- **所属分期**：[unity-capability-roadmap.md](unity-capability-roadmap.md) Phase 2B（Canvas 标准复合交互控件闭环）
- **关联前置规格**：[canvas-2d-mvp.md](canvas-2d-mvp.md) · [canvas-render-modes-and-input.md](canvas-render-modes-and-input.md) · [canvas-auto-layout.md](canvas-auto-layout.md) · [canvas-mask-scroll-input.md](canvas-mask-scroll-input.md) · [canvas-focus-navigation.md](canvas-focus-navigation.md) · [script-component-lifecycle.md](script-component-lifecycle.md)
- **源码与门禁基线**：`crates/me-ui/src/` · `crates/me-scene/src/{canvas,format,canvas_transaction,removed_entity}.rs` · `crates/me-ui-bridge/src/{canvas,canvas_draw,canvas_input,canvas_actions}.rs` · `crates/me-editor/src/{canvas_ops,headless_canvas}.rs` · [check-arch.py](../../scripts/check-arch.py)

---

## 1. 范围、路线图缺口对齐与模块职责

### 1.1 范围与边界

本规格承接三渲染模式投影（`ScreenSpaceOverlay / ScreenSpaceCamera / WorldSpace`）、有向嵌套裁剪链（`ClipChainId`）、`ScrollRect` 拖拽分流、自动布局与统一键鼠／手柄焦点导航底座（[canvas-focus-navigation.md](canvas-focus-navigation.md)），定义 **`UiSlider`**、**`UiToggle`**、**`UiToggleGroup`** 与 **`UiDropdown`**（含 **`DropdownOption`**）四类标准交互控件的数据模型、值域边界、新建层级模板、运行态交互、瞬态顶层浮层绘制、互斥事件顺序、QuickJS 宿主契约、旧场景兼容及编辑器单事务原子撤销规则。

以下内容不在本规格范围内：
- 独立滚动条组件（`UiScrollbar`）与 `ScrollRect` 外部双向绑定见 [Canvas Scrollbar](canvas-scrollbar.md)；`UiDropdown` 弹出列表内嵌滚动条由本规格闭环。
- 多选下拉框（`MultiSelect`）与选项内富文本标签解析；
- `Animation` 状态过渡。第 3 轮仅为 `UiButton` 与 `UiToggle` 增加可选 `SpriteSwap`，见 §7。

### 1.2 路线图缺口对齐矩阵

| 路线图条目（`unity-capability-roadmap.md`） | 现状缺口 | 本规格闭环交付内容 |
| --- | --- | --- |
| **§1.1 目标一 & §3.6 缺口 4 / §4.2 Phase 2B** | 仅有 `UiButton` 与 `UiInputField`，缺失数值滑块、复选／单选框及下拉菜单标准控件。 | 落地 `UiSlider`、`UiToggle`、`UiToggleGroup`、`UiDropdown` 组件模型、`GameObject > UI` 标准层级模板与三模式统一键鼠／手柄交互。 |
| **§3.6 缺口 2 & 缺口 3（同流绘制与遮罩逃逸）** | 展开态下拉菜单若作为常规子节点挂载会被外层 `RectMask2D` / `ScrollRect` 裁切，或被后序兄弟节点遮挡并穿透点击。 | 在 `me-ui-bridge` 建立单实例瞬态顶层浮层通道（`OpenDropdownState` + `Blocker`），脱离祖先 `ClipChainId` 置顶合成、支持超界翻转与内嵌滚动。 |
| **§3.8 缺口 2（UI 宿主脚本 API）** | 脚本无法读写滑块值、开关态或下拉索引，也无法接收强类型值变更回调。 | 在 `me-script` 暴露零 `serde_json` 的 `ctx / ME` 宿主读写 API（默认 `notify = false`）与声明式／组件级回调桥。 |
| **§1.1 目标二 & §3.12（场景持久化与原子撤销）** | 复合控件涉及跨实体引用与多字段联动钳制，分步写入会导致 `Ctrl+Z` 半途失步。 | `EntityRecord` 增量兼容旧 RON/BIN 归档；三类多字段／跨实体联动编辑统一封装为 `TransactionLog` 单条 `TransactionBatch` 原子事务。 |

### 1.3 模块职责切分表

| Crate | 新增或扩展模块路径 | 核心职责边界 |
| --- | --- | --- |
| `me-ui` | `crates/me-ui/src/slider_math.rs`<br/>`crates/me-ui/src/dropdown_layout.rs` | 纯无 ECS 数学与布局求解模块（单文件严格 `<= 600` 行）：<br/>1) `slider_math.rs`：`SliderDirection` 四向映射、非有限值回退、`whole_numbers` `f32::round()` 舍入、零跨度防 `NaN` 保护、单步增量与局部坐标逆映射；<br/>2) `dropdown_layout.rs`：下拉浮层上下翻转判定、可视项高度钳制（`1..=32` 项）、条目矩形排布与 `ensure_item_visible` 滚动偏移求解。 |
| `me-scene` | `crates/me-scene/src/canvas_controls.rs`<br/>`crates/me-scene/src/format/` 子模块<br/>`crates/me-scene/src/canvas_transaction.rs`<br/>`crates/me-scene/src/removed_entity.rs` | 1) 定义持久化组件 `UiSlider`、`UiToggle`、`UiToggleGroup`、`UiDropdown`、`DropdownOption`、同场景引用 `CanvasEntityBinding` / `RuntimeCanvasEntityBinding` 及三类声明式值回调枚举；<br/>2) `EntityRecord` 增量序列化、单调递增 `SCENE_SCHEMA_VERSION` 与 `MSCENE*` 魔数并保留全部历史冻结解码器；<br/>3) 扩展 `CanvasComponentEdit`、`SpawnCanvas` 批内后向引用绑定、`RemovedEntity` 删除重连与联动编辑单事务提交。 |
| `me-ui-bridge` | `crates/me-ui-bridge/src/canvas_slider.rs`<br/>`crates/me-ui-bridge/src/canvas_toggle.rs`<br/>`crates/me-ui-bridge/src/canvas_dropdown.rs` | 单文件严格 `<= 600` 行，负责 ECS 到 `CanvasFrame` 的运行态桥接：<br/>1) 驱动滑块轨道直跳／手柄 `grab_offset` 拖拽、`ScrollRect` 互斥分流、方向键／手柄步进及非破坏性 `Fill / Handle` 锚框派生；<br/>2) 驱动 `UiToggle.graphic` 绘制抑制（不改写 `SceneActive`）、`UiToggleGroup` 确定性互斥顺序与 `InvalidToggleGroup` 单次去重诊断；<br/>3) 管理 `UiDropdown` 瞬态浮层、模态子焦点陷阱、列表滚动、阻断层防穿透及值实质变更去重派发。 |
| `me-script` | `crates/me-script/src/` UI 宿主绑定与 `codegen.rs` | 提供零 `serde_json` 的 `get/setSliderValue`、`get/setToggleOn`、`get/setDropdownValue`、`setDropdownOptions` 宿主接口（写入走 `StagedScriptOps` 缓冲提交，默认 `notify = false`，显式通知受 `MAX_UI_CALLBACK_DEPTH = 4` 守卫）及 `onSliderChanged / onToggleChanged / onDropdownChanged` 钩子。 |
| `me-editor` / `me-player` | `crates/me-editor/src/canvas_ops.rs`、检视器子模块、`headless_canvas.rs`<br/>`crates/me-player/src/{main,canvas}.rs` | 1) `me-editor`：提供 `GameObject > UI > Slider / Toggle / Dropdown` 与 `Component > UI > Toggle Group` 菜单、Inspector 联动单事务编辑、`Play / Stop` 快照恢复及 `--nographics --verify-canvas-standard-controls` 验证入口；<br/>2) `me-player`：挂载同一桥接插件，支持 `--canvas-event-script` 确定性键鼠／滚轮／手柄回放与 `--headless-capture` 离屏截图。 |

### 1.4 架构门禁合规核对（`scripts/check-arch.py` 六条红线）

1. **单文件行数限制（`[file-size]`）**：全部新增模块单文件严格 `<= 600` 行；鉴于 `crates/me-scene/src/format.rs`、`crates/me-editor/src/controls.rs`、`crates/me-editor/src/scene_ops.rs` 已超 600 行软限，新增序列化升级、检视器 UI 与场景操作必须拆入独立子模块，严禁继续膨胀既有大文件。
2. **无环依赖图（`[acyclic-dag]`）**：保持 `me-base -> me-ui -> me-ui-bridge -> me-editor / me-player` 与 `me-base -> me-ecs -> me-scene -> me-ui-bridge` 单向 DAG。
3. **物理零 ECS 隔离（`[ecs-isolation]`）**：`me-ui` 零 `me-ecs / me-app` 依赖，`slider_math.rs` 与 `dropdown_layout.rs` 仅接收纯数值参数。
4. **热路径零 JSON（`[no-serde-json]`）**：`me-ui`、`me-ecs`、`me-app`、`me-gpu`、`me-render`、`me-script` 严禁引入 `serde_json`；持久化与事件脚本统一使用 RON 与 `rkyv`。
5. **内核纯净度（`[core-purity]`）**：零历史遗留领域符号。
6. **单一 GPU 设备（`[single-gpu-device]`）**：标准控件与 `DropdownPopup` 全部复用既有 `Canvas` 同流保序渲染管线。

---

## 2. 组件数据模型、值边界规范化、创建模板、旧场景兼容与单事务撤销

### 2.1 共享基础类型契约

#### 2.1.1 同场景实体引用（`CanvasEntityBinding`）

所有跨节点引用统一复用与 [canvas-focus-navigation.md](canvas-focus-navigation.md) §2.1 完全一致的代数类型：
- **磁盘序列化态 `CanvasEntityBinding`**：`#[default] Unassigned | Entity(u64) | Missing(u64)`；
- **运行态内存句柄 `RuntimeCanvasEntityBinding`**：`#[default] Unassigned | Entity { entity: Entity, stable_id: u64 } | Missing(u64)`。
- **解析与同画布约束**：快照保存时存活目标写为 `Entity(entity.to_bits())`，已销毁目标保留 `Missing(stable_id)`；加载时若 `stable_id` 不存在于当前场景 `EntityRecord` 集合中，解析为 `Missing(stable_id)`（严禁静默抹除为 `Unassigned`）。视觉子节点引用（`fill_rect`、`handle_rect`、`graphic`、`caption_text`、`caption_image`、`target_graphic`）必须指向**同一 `UiCanvas` 根**下的存活实体，跨画布或指向自身／祖先时安全跳过视觉覆盖，不产生崩溃。

#### 2.1.2 五态乘算色（5-State Multiplicative Color）

`UiSlider`、`UiToggle` 与 `UiDropdown` 共享相同的五态乘算色字段与缺省值：

| 字段 | 类型 | 缺省值（RGBA） | 作用与优先级规则 |
| --- | --- | --- | --- |
| `normal_color` | `[f32; 4]` | `[1.0, 1.0, 1.0, 1.0]` | 可交互且无悬停、按下或聚焦时的常态乘算色（优先级最低）。 |
| `hovered_color` | `[f32; 4]` | `[0.92, 0.95, 1.0, 1.0]` | 指针悬停于有效控件区域时的乘算色。 |
| `pressed_color` | `[f32; 4]` | `[0.76, 0.80, 0.88, 1.0]` | 指针按下捕获期间或展开触发瞬间的乘算色。 |
| `focused_color` | `[f32; 4]` | `[0.88, 0.94, 1.0, 1.0]` | 控件持有键盘／手柄焦点（`focused_entity == Some(E)`）时的乘算色。 |
| `disabled_color` | `[f32; 4]` | `[0.55, 0.55, 0.58, 0.65]` | `interactable == false` 时的禁用态乘算色（优先级最高）。 |

- **合成优先级与非破坏性原则**：状态优先级固定为 **`Disabled > Pressed > Focused > Hovered > Normal`**。任一颜色分量非有限（`NaN / ±Inf`）时回退为该状态缺省分量并钳制至 `[0.0, 1.0]`。绘制提取时仅在内存中计算 `out_rgba = target_image.color * state_color`，**严禁改写作者 `UiImage.color` 组件值**。

#### 2.1.3 强类型声明式值变更回调枚举

定义于 `crates/me-scene/src/canvas_controls.rs`，均派生 `Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize`：

```rust
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
pub enum FloatValueBinding {
    #[default]
    None,
    SyncText { target_name: String, prefix: String, decimals: u8 },
    SetSpriteAlpha { target_name: String },
    ScriptCallback { fn_name: String },
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
pub enum BoolValueBinding {
    #[default]
    None,
    SyncText { target_name: String, on_text: String, off_text: String },
    SetEntityActive { target_name: String, invert: bool },
    ScriptCallback { fn_name: String },
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
pub enum IntValueBinding {
    #[default]
    None,
    SyncText {
        target_name: String,
        prefix: String,
        #[serde(default)]
        use_option_text: bool,
    },
    ScriptCallback { fn_name: String },
}
```

- **初始化静默准则**：场景加载、`begin_play` 首帧同步及窗口 `Resize` 仅刷新控件视觉子节点，触发 **`0` 次** `on_value_changed`。

---

### 2.2 滑动条组件（`UiSlider`）与值边界数学流水线

#### 2.2.1 方向枚举与字段定义

`SliderDirection` 包含四个变体：`#[default] LeftToRight`、`RightToLeft`、`BottomToTop`、`TopToBottom`。`UiSlider` 声明 `#[require(RectTransform)]` 与 `#[serde(default)]`：

| 字段 | 类型 | 缺省值 | 职责与非法值规范化规则 |
| --- | --- | --- | --- |
| `interactable` | `bool` | `true` | `false` 时忽略指针捕获与键柄步进（若正处于拖拽态立即释放捕获），应用 `disabled_color`。 |
| `direction` | `SliderDirection` | `LeftToRight` | 控制有效最小值至最大值的推进轴向及 `Fill / Handle` 锚点映射方向。 |
| `min_value` | `f32` | `0.0` | 区间下界作者值。非有限值（`NaN / ±Inf`）回退为 `0.0`，`-0.0` 归零为 `+0.0`。 |
| `max_value` | `f32` | `1.0` | 区间上界作者值。非有限值（`NaN / ±Inf`）回退为 `1.0`，`-0.0` 归零为 `+0.0`。 |
| `whole_numbers` | `bool` | `false` | `true` 时有效上下界与有效 `value` 强制经 `f32::round()` 约束为整数浮点值。 |
| `value` | `f32` | `0.0` | 当前滑块数值。`NaN` 回退为 `effective_min`，经区间钳制与可选整数舍入后消除 `-0.0`。 |
| `step_size` | `f32` | `0.0` | 方向键／手柄单步增量。`<= 0.0` 或非有限时按第 2.2.2 节公式自动推导。 |
| `fill_rect` | `CanvasEntityBinding` | `Unassigned` | 绑定填充条 `RectTransform` 子节点（模板默认绑定 `Fill`）。 |
| `handle_rect` | `CanvasEntityBinding` | `Unassigned` | 绑定滑块手柄 `RectTransform` 子节点（模板默认绑定 `Handle`）。 |
| `target_graphic` | `CanvasEntityBinding` | `Unassigned` | 绑定接收五态乘算色的 `UiImage` 节点（模板默认绑定 `Handle`）。 |
| `normal_color` .. `disabled_color` | `[f32; 4]` × 5 | 见 §2.1.2 | 五态乘算色。 |
| `on_value_changed` | `FloatValueBinding` | `None` | 规范化有效 `value` 发生实质变化时触发的回调。 |

#### 2.2.2 严格值边界（Value Boundaries）五步流水线

`me_ui::slider_math` 按以下确定性流水线计算 `(effective_min, effective_max, effective_value, normalized, effective_step)`：

1. **零符号规范化**：定义 $\text{canon\_zero}(x) = +0.0$（当 $x == 0.0$，消除 `-0.0` 位模式 `0x8000_0000`），否则为 $x$。
2. **上下界有限性回退与整数化**：
   $$m_0 = \begin{cases} \text{canon\_zero}(\text{min\_value}), & \text{min\_value.is\_finite()} \\ 0.0, & \text{其它} \end{cases}, \qquad M_0 = \begin{cases} \text{canon\_zero}(\text{max\_value}), & \text{max\_value.is\_finite()} \\ 1.0, & \text{其它} \end{cases}$$
   若 `whole_numbers == true`，采用半远离零舍入 `f32::round()`：$\text{effective\_min} = \text{canon\_zero}(m_0.\text{round}()),\; M_1 = \text{canon\_zero}(M_0.\text{round}())$；否则 $\text{effective\_min} = m_0,\; M_1 = M_0$。
3. **反转与退化零跨度区间保护（严禁除零产生 `NaN`）**：
   $$\text{effective\_max} = \max(\text{effective\_min}, M_1)$$
   当 $M_1 \le \text{effective\_min}$ 时进入**退化零跨度区间**（$\text{effective\_max} == \text{effective\_min}$）：有效值恒为 $\text{effective\_value} = \text{effective\_min}$，归一化比例恒为 $\text{normalized} = 0.0$，单步增量恒为 $\text{effective\_step} = 0.0$，跳过一切跨度除法。
4. **有效值钳制、`f32::round()` 舍入与 `-0.0` 消除**：
   - 若 `value.is_nan()`，先替换为 `effective_min`（`±Inf` 由 `clamp` 收敛至上下界）；
   - 执行区间钳制 $v_1 = \text{value.clamp}(\text{effective\_min}, \text{effective\_max})$；
   - 若 `whole_numbers == true`，执行 $v_2 = v_1.\text{round}().\text{clamp}(\text{effective\_min}, \text{effective\_max})$；否则 $v_2 = v_1$；
   - 输出 $\text{effective\_value} = \text{canon\_zero}(v_2)$。
5. **`f64` 中间精度归一化比例与单步增量**：
   $$\text{normalized} = \begin{cases} 0.0, & \text{effective\_max} \le \text{effective\_min} \\ \text{clamp}_{[0,1]}\!\left(\dfrac{\text{f64}(\text{effective\_value}) - \text{f64}(\text{effective\_min})}{\text{f64}(\text{effective\_max}) - \text{f64}(\text{effective\_min})}\right) \text{ as f32}, & \text{effective\_max} > \text{effective\_min} \end{cases}$$
   当 $\text{effective\_max} > \text{effective\_min}$ 时：若 `!step_size.is_finite() || step_size <= 0.0`，在 `whole_numbers == true` 下取 `effective_step = 1.0`，否则取 `(f64(effective_max) - f64(effective_min)) * 0.1` 转 `f32`；若 `step_size > 0.0`，在 `whole_numbers == true` 下取 `step_size.round().max(1.0)`，否则取 `step_size`。

---

### 2.3 开关与单选组组件（`UiToggle` 与 `UiToggleGroup`）

#### 2.3.1 `UiToggle` 字段定义（`#[require(RectTransform)]`、`#[serde(default)]`）

| 字段 | 类型 | 缺省值 | 职责与边界规则 |
| --- | --- | --- | --- |
| `interactable` | `bool` | `true` | `false` 时忽略点击与 `Enter / Space / South` 切换，`target_graphic` 乘算 `disabled_color`。 |
| `is_on` | `bool` | `false` | 当前勾选状态。隶属有效启用态 `UiToggleGroup` 时受组互斥与非空不变量约束。 |
| `group` | `CanvasEntityBinding` | `Unassigned` | 可选绑定同画布 `UiToggleGroup` 实体。`Unassigned` 时作为独立复选框工作。 |
| `graphic` | `CanvasEntityBinding` | `Unassigned` | 绑定勾选标记节点（如 `Checkmark`）。`is_on == false` 时仅在绘制提取层抑制其图元输出，**严禁修改作者 `SceneActive` 组件**。 |
| `target_graphic` | `CanvasEntityBinding` | `Unassigned` | 绑定接收五态乘算色的底板 `UiImage`（如 `Background`）。 |
| `normal_color` .. `disabled_color` | `[f32; 4]` × 5 | 见 §2.1.2 | 五态乘算色。 |
| `on_value_changed` | `BoolValueBinding` | `None` | 有效 `is_on` 翻转时触发的回调。 |

#### 2.3.2 `UiToggleGroup` 字段定义与 `InvalidToggleGroup` 诊断

`UiToggleGroup` 标注 `#[serde(default)]`（可挂载于任意带 `LocalTransform` 的同画布实体，自身不进入可聚焦 `Selectable` 集合）：

| 字段 | 类型 | 缺省值 | 职责与组约束规则 |
| --- | --- | --- | --- |
| `enabled` | `bool` | `true` | `false`（或组实体 `!SceneActive`）时暂停组约束，成员暂时退化为独立复选框且不报错。 |
| `allow_switch_off` | `bool` | `false` | `false` 时非空激活成员组必须保持恰好 `1` 项 `is_on == true`（再次点击已勾选成员不将其关断）；`true` 时允许点击已勾选成员变为全关态（`0` 或 `1` 项为 `true`）。 |

- **非法组绑定诊断（`InvalidToggleGroup`）**：当 `UiToggle.group` 非 `Unassigned`，但解析为 `Missing(id)`、目标已销毁、跨 `UiCanvas` 绑定或目标未挂载 `UiToggleGroup` 时，以 `(toggle_entity, raw_target_id)` 为键输出 **1 次**去重告警 `InvalidToggleGroup`（改绑合法组或置回 `Unassigned` 时清除去重键），该 `UiToggle` 自动退化为独立复选框。

---

### 2.4 下拉选择框组件（`UiDropdown` 与 `DropdownOption`）

#### 2.4.1 `DropdownOption` 条目结构（`#[serde(default)]`）

| 字段 | 类型 | 缺省值 | 说明 |
| --- | --- | --- | --- |
| `text` | `String` | `""` | 选项显示文本（UTF-8）。 |
| `sprite_guid` | `Option<AssetGuid>` | `None` | 可选条目图标资产持久化 GUID。 |
| `sprite_path` | `String` | `""` | 相对工程虚拟路径（GUID 缺失时的回退路径）。 |
| `sprite_slice_id` | `u32` | `0` | 多子图 Sprite 稳定切片 ID（`0` 表示整图或主切片）。 |
| `interactable` | `bool` | `true` | `false` 时该条目在展开列表中呈禁用态，不可被点击或键柄选中。 |

#### 2.4.2 `UiDropdown` 字段定义（`#[require(RectTransform)]`、`#[serde(default)]`）

| 字段 | 类型 | 缺省值 | 职责与非法值规范化规则 |
| --- | --- | --- | --- |
| `interactable` | `bool` | `true` | `false` 时禁止展开浮层（若已展开则同帧立即收起回收），`target_graphic` 乘算 `disabled_color`。 |
| `options` | `Vec<DropdownOption>` | `[]` | Rust `Default` 为空；编辑器菜单新建模板预填 `["Option A", "Option B", "Option C"]`。单控件上限 `1024` 项。 |
| `value` | `i32` | `0` | 当前选中索引，经 §2.4.3 规范化（`options` 为空时强制为 `-1`）。 |
| `placeholder_text` | `String` | `"Select..."` | `options.is_empty()`（有效 `value == -1`）时显示在 `caption_text` 的占位文本。 |
| `max_visible_items` | `u32` | `6` | 展开浮层免滚动最大同屏行数，运行态强制钳制至闭区间 **`1..=32`**。 |
| `item_height` | `f32` | `32.0` | 浮层单行逻辑高度，非有限值回退为 `32.0`，运行态强制钳制至 **`>= 16.0`**。 |
| `caption_text` | `CanvasEntityBinding` | `Unassigned` | 绑定主按钮内显示当前选中文本的后代 `UiText`（模板默认绑定 `CaptionText`）。 |
| `caption_image` | `CanvasEntityBinding` | `Unassigned` | 绑定主按钮内显示当前选中图标的后代 `UiImage`（模板默认绑定 `CaptionImage`）。 |
| `target_graphic` | `CanvasEntityBinding` | `Unassigned` | 绑定接收五态乘算色的主按钮底板 `UiImage`（模板默认绑定 `Dropdown` 自身）。 |
| `normal_color` .. `disabled_color` | `[f32; 4]` × 5 | 见 §2.1.2 | 五态乘算色。 |
| `on_value_changed` | `IntValueBinding` | `None` | 规范化有效索引 `value` 发生实质变化时触发的回调。 |

#### 2.4.3 空选项与越界索引规范化（Empty & Out-of-Bounds Contract）

1. **空选项分支（`options.is_empty()`）**：有效索引强制规范化为 **`effective_value = -1`**；`caption_text` 展示 `placeholder_text`；`caption_image` 在绘制提取层自动隐藏（跳过图元生成，严禁修改 `SceneActive`）。
2. **非空选项分支（`!options.is_empty()`）**：令 $N = \min(\text{options.len()}, 1024)$，有效索引强制钳制至闭区间 **`0..=(N as i32 - 1)`**（原 `-1` 或负数自动升至 `0`，`>= N` 自动钳制为 `N - 1`）；`caption_text` 同步为 `options[effective_value].text`；仅当选中项配置了 `sprite_guid.is_some() || !sprite_path.is_empty()` 时同步并绘制 `caption_image`，否则绘制层隐藏 `caption_image`。

---

### 2.5 `GameObject > UI` 标准创建模板层级树

沿用 `crates/me-editor/src/canvas_ops.rs` 规则：优先挂载至当前选中的 Canvas 子树节点或首个激活 `UiCanvas`，无激活画布时在同一 `SceneOp::SpawnCanvas` 批次首项自动补建默认根 `Canvas`（`layer = 5`）。

1. **`GameObject > UI > Slider`（根 `200 × 28`，`layer = 5`）**：
   - `Slider`（`anchor=[0.5,0.5], pivot=[0.5,0.5], size=[200,28]`，`UiSlider { min: 0.0, max: 1.0, value: 0.0, fill_rect: Fill, handle_rect: Handle, target_graphic: Handle, ..Default }`）
   - `├─ Background`（`anchor_min=[0.0,0.25], anchor_max=[1.0,0.75], size=[0,0]`，`UiImage { color:[0.16,0.19,0.26,1.0], corner_radius:7.0, raycast_target:true }`）
   - `├─ Fill Area`（`anchor_min=[0.0,0.25], anchor_max=[1.0,0.75], size=[0,0]`，纯 `RectTransform`）
     - `└─ Fill`（`anchor_min=[0.0,0.0], anchor_max=[0.0,1.0], size=[0,0]`，`UiImage { color:[0.22,0.58,0.98,1.0], corner_radius:7.0, raycast_target:false }`）
   - `└─ Handle Slide Area`（`anchor_min=[0.0,0.0], anchor_max=[1.0,1.0], size=[-20.0,0.0]`，纯 `RectTransform`）
     - `└─ Handle`（`anchor_min=[0.0,0.0], anchor_max=[0.0,1.0], size=[20.0,0.0]`，`UiImage { color:[0.94,0.96,1.0,1.0], corner_radius:10.0, raycast_target:true }`）
2. **`GameObject > UI > Toggle`（根 `200 × 32`，`layer = 5`）**：
   - `Toggle`（`size=[200,32]`，`UiToggle { is_on:false, graphic:Checkmark, target_graphic:Background, ..Default }`）
   - `├─ Background`（`anchor=[0.0,0.5], pivot=[0.0,0.5], pos=[4.0,0.0], size=[24,24]`，`UiImage { color:[0.16,0.19,0.26,1.0], corner_radius:4.0, raycast_target:true }`）
     - `└─ Checkmark`（`anchor=[0.5,0.5], pivot=[0.5,0.5], size=[14,14]`，`UiImage { color:[0.22,0.58,0.98,1.0], corner_radius:2.0, raycast_target:false }`，`SceneActive(true)` 保持开启）
   - `└─ Label`（`anchor_min=[0.0,0.0], anchor_max=[1.0,1.0], pos=[18.0,0.0], size=[-36.0,0.0]`，`UiText { text:"Toggle", font_size:18.0, h_align:Left, v_align:Middle, raycast_target:true }`）
3. **`GameObject > UI > Dropdown`（根 `220 × 40`，`layer = 5`）**：
   - `Dropdown`（`size=[220,40]`，`UiImage { color:[0.16,0.19,0.26,1.0], corner_radius:6.0, raycast_target:true }` + `UiDropdown { options:["Option A","Option B","Option C"], value:0, placeholder_text:"Select...", max_visible_items:6, item_height:32.0, caption_text:CaptionText, caption_image:CaptionImage, target_graphic:Dropdown, ..Default }`）
   - `├─ CaptionImage`（`anchor=[0.0,0.5], pivot=[0.0,0.5], pos=[10.0,0.0], size=[20,20]`，`UiImage { preserve_aspect:true, raycast_target:false }`）
   - `├─ CaptionText`（`anchor_min=[0.0,0.0], anchor_max=[1.0,1.0], pos=[1.0,0.0], size=[-70.0,0.0]`，`UiText { text:"Option A", font_size:18.0, h_align:Left, v_align:Middle, raycast_target:false }`）
   - `└─ Arrow`（`anchor=[1.0,0.5], pivot=[1.0,0.5], pos=[-10.0,0.0], size=[12,8]`，`UiImage { color:[0.78,0.82,0.90,1.0], corner_radius:2.0, raycast_target:false }`）

---

### 2.6 数据迁移与旧场景兼容契约

1. **`EntityRecord` 增量字段**：在 `EntityRecord` 末尾追加 `ui_slider: Option<SerializedUiSlider>`、`ui_toggle: Option<SerializedUiToggle>`、`ui_toggle_group: Option<UiToggleGroup>`、`ui_dropdown: Option<SerializedUiDropdown>`，全部标注 `#[serde(default, skip_serializing_if = "Option::is_none")]`。
2. **历史归档零改动读取**：全部旧版 `.mscene.ron`、`.mprefab.ron` 与 5 套只读 JSON 3D 场景直接加载，新字段自动反序列化为 `None`；写出二进制场景时基于主干当前版本单调递增 `SCENE_SCHEMA_VERSION` 与 `MSCENE*` 魔数，并在 `crates/me-scene/src/format/legacy/` 保留全部历史版本 `rkyv` 冻结解码器。
3. **`upgrade_scene` 规范化**：加载与保存时将指向不存在 `stable_id` 的 `Entity(id)` 转为 `Missing(id)`，并执行第 2.2–2.4 节值边界与空选项 `-1` 规范化。

---

### 2.7 编辑器单事务原子撤销（Undo/Redo）硬性契约

1. **`TransactionLog` 与删除重连扩展**：
   - `CanvasComponentEdit` 新增 `Slider`、`Toggle`、`ToggleGroup`、`Dropdown` 四个变体，在 `rebind` 中同步重映射内部全部 `RuntimeCanvasEntityBinding`；
   - `SceneOp::SpawnCanvas` 两遍分配与绑定（第一遍分配全部实体句柄，第二遍回填父子与跨节点 `CanvasEntityBinding`），保证菜单新建整棵模板仅产生 **1 条** `TransactionBatch`；
   - `RemovedEntity` 删除被引用子节点或 `UiToggleGroup` 时自动将关联引用降级为 `Missing(stable_id)` 并记录反向观察表，撤销删除时自动恢复为 `Entity { entity, stable_id }`。
2. **三类联动编辑强制打包单条 `TransactionBatch`**：
   - **联动场景 A（`UiSlider` 值域收缩或 `whole_numbers` 切换连带 `value` 钳制／舍入）**：同一 `TransactionBatch` 原子写入新 `(min_value, max_value, whole_numbers)` 与规范化后的新 `value`；一次 `Ctrl+Z` 同时还原原值域与原 `value`（如 `max: 10->5` 使 `value: 7.4->5.0`，一次 `Ctrl+Z` 完整还原 `(10.0, 7.4)`）；跨水平／垂直组切换默认模板 `direction` 时同步转置子树几何亦包含在同一批次内。
   - **联动场景 B（`UiToggleGroup` 单选互斥或 `allow_switch_off` 兜底连带同组成员翻转）**：同一 `TransactionBatch` 包含主修改目标及同组所有被连带置 `false`（或兜底置 `true`）成员的 `SetCanvasComponent::Toggle`；一次 `Ctrl+Z` 同步恢复勾选前全组成员状态。
   - **联动场景 C（`UiDropdown.options` 增删重排连带 `value` 钳制与 `CaptionText / CaptionImage` 同步）**：同一 `TransactionBatch` 包含新 `options`、规范化后的新 `value`（如删末项钳制或删空置 `-1`）及同步刷新的标题／图标组件；一次 `Ctrl+Z` 同步恢复原列表、原索引与原标题。
   - **Inspector 连续拖拽合并**：按住拖动数值框时基于按下前快照预览，松手时仅提交 **1 条** `TransactionBatch`。

---

## 3. 标准控件几何求解、浮层裁剪逃逸与列表超界布局

### 3.1 `UiSlider` 四向非破坏性几何派生与指针逆投影

#### 3.1.1 非破坏性 `CanvasFrame` 派生公式

`CanvasFrame::rebuild` 仅在内存布局阶段按归一化比例 $t = \text{normalized} \in [0.0, 1.0]$ 构造瞬态派生 `RectTransformSpec` 覆盖有效同画布子节点 `fill_rect` 与 `handle_rect` 的锚点与主轴零偏移，**绝不覆写 `World` 中子节点的持久化 `RectTransform` 组件**（保障 `Play -> Stop` 零脏标残留）：

| `direction` | `fill_rect` 派生 `(anchor_min', anchor_max', anchored_pos')` | `handle_rect` 派生 `(anchor_min', anchor_max', anchored_pos')` | 参考轨道 $E_{\text{track}}$ 主轴锚点坐标 $q_{\text{anchor}}(t)$ |
| --- | --- | --- | --- |
| `LeftToRight` | `([0.0, 0.0], [t, 1.0], [0.0, p_fy])` | `([t, 0.0], [t, 1.0], [0.0, p_hy])` | $T_{x\min} + t \cdot T_w$ |
| `RightToLeft` | `([1.0 - t, 0.0], [1.0, 1.0], [0.0, p_fy])` | `([1.0 - t, 0.0], [1.0 - t, 1.0], [0.0, p_hy])` | $T_{x\max} - t \cdot T_w$ |
| `BottomToTop` | `([0.0, 0.0], [1.0, t], [p_fx, 0.0])` | `([0.0, t], [1.0, t], [p_hx, 0.0])` | $T_{y\min} + t \cdot T_h$ |
| `TopToBottom` | `([0.0, 1.0 - t], [1.0, 1.0], [p_fx, 0.0])` | `([0.0, 1.0 - t], [1.0, 1.0 - t], [p_hx, 0.0])` | $T_{y\max} - t \cdot T_h$ |

#### 3.1.2 轨道直跳、手柄 `grab_offset` 防跳变与 `ScrollRect` 互斥分流

1. **参考轨道 $E_{\text{track}}$ 与逆投影**：优先取 `handle_rect` 直接父节点（`Handle Slide Area`），其次取 `fill_rect` 直接父节点，否则回退取 `UiSlider` 自身。调用 `CanvasFrame::window_to_local(E_track, P_win)` 统一兼容 `ScreenSpaceOverlay / Camera / WorldSpace` 求取 Y-up 局部主轴坐标 $q$。若返回 `None`、轨道跨度 $L \le 10^{-5}$ 或 `effective_max <= effective_min`，保持原值不变且 `0` 次回调。
2. **`grab_offset` 防边缘跳变**：按下点 $P_0$ 命中 `handle_rect` 可见矩形内部时记录 $\text{grab\_offset} = q_0 - q_{\text{anchor}}(t_0)$（按下瞬间零跳变）；落在 `handle_rect` 外轨道区时取 $\text{grab\_offset} = 0.0$（轨道直跳）。移动期以补偿坐标 $q_{\text{eff}} = q - \text{grab\_offset}$ 按方向反求 $t_{\text{raw}} \in [0, 1]$，经 `f64` 线性插值与第 2.2.2 节规范化求得 `new_value`。
3. **嵌套于 `ScrollRect` 内部的拖拽归属规则**：
   - 无启用正交轴的祖先 `ScrollRect`，或 `Press(Left)` 直接命中 `handle_rect` 内部：**`UiSlider` 立即独占捕获指针**，屏蔽全部祖先 `ScrollRect`；
   - 存在启用正交轴的祖先 `ScrollRect` 且 `Press(Left)` 落在轨道区：先进入待定候选态（呈 `Pressed` 态但暂不跳变 `value`）；首次位移 $d \ge \text{drag\_threshold\_px}$（默认 `6.0 px`）时，若沿滑块主轴分量 $|\Delta_{\parallel}| \ge |\Delta_{\perp}|$ 则锁定归属 `UiSlider` 并立即更新数值，若 $|\Delta_{\perp}| > |\Delta_{\parallel}|$ 则取消滑块按压态（`0` 次回调）并交由正交祖先 `ScrollRect` 接管滚屏；全程 $d < \text{threshold}$ 松手时提交轨道直跳。

---

### 3.2 `UiDropdown` 瞬态顶层浮层合成与脱离祖先裁剪链（Clipping Escape）

#### 3.2.1 单一展开态 `OpenDropdownState` 与根平面合成

每个宿主视图的 `CanvasRuntime` 最多同时持有 **1 个**瞬态展开下拉框 `open_dropdown: Option<OpenDropdownState>`（不在 ECS `World` 动态增删实体，零 Hierarchy 与撤销栈污染）：

```mermaid
flowchart TD
    Root["所属 UiCanvas 根 C (复用 C.projection 平面矩阵与根视口裁剪)"] --> Normal["1. 常规层级子树 CanvasNode 序列 (含 RectMask2D / ScrollRect / 兄弟按钮)"]
    Normal --> Blocker["2. 瞬态全画布透明拦截层 Blocker (脱离祖先 ClipChainId，拦截框外点击)"]
    Blocker --> Popup["3. 瞬态弹出层 DropdownPopup 外框 (脱离祖先 ClipChainId，仅受 C 根视口裁剪)"]
    Popup --> InnerClip["4. 推入单层浮层内视口裁剪 popup_clip (绘制可见选项行、勾选标记、图标与文本)"]
    InnerClip --> Scrollbar["5. 浮层右侧内嵌滚动条 (仅当 H_content 大于 H_viewport 时绘制)"]
```

1. **彻底脱离祖先裁剪链**：`Blocker` 与 `DropdownPopup` 外框**不继承**宿主 `UiDropdown` 节点的 `node.clip_chain`，不受外层 `RectMask2D`、`ScrollRect` 视口或父级 `UiImage(clip_children = true)` 裁切，仅受所属 `CanvasRoot` 的根视口（及 `WorldSpace` 根级可选裁剪）约束；浮层内部列表区 `PopupViewport` 独立推入 `1` 层 `popup_clip` 裁切滚动半行与超长文本。
2. **三渲染模式投影严格同构**：`DropdownPopup` 直接构建于所属 `CanvasRoot` $C$ 的二维公共根逻辑平面，绘制与射线求交统一复用 `C.projection`（在 `ScreenSpaceOverlay` 缩放、`ScreenSpaceCamera` 透视距离及 `WorldSpace` 三维旋转平面下几何完全一致）。
3. **置顶绘制与 `Blocker` 防穿透**：在所属画布 $C$ 全部常规节点绘制完毕后置顶绘制 `DropdownPopup`（透明 `Blocker` 不提交冗余像素 DrawCall）；射线检测在画布 $C$ 层级优先命中 `DropdownPopup`，未命中浮层时由 `Blocker` 独占消费画布 $C$ 内外的点击并收起浮层，**严禁同次点击穿透触发浮层下方的 `UiButton`、`UiToggle`、`UiSlider` 或 `UiInputField`**。

---

### 3.3 `UiDropdown` 列表超界自动翻转、视口钳制、内嵌滚动与异常收起

#### 3.3.1 超界自动翻转与画布边界钳制公式（`me_ui::dropdown_layout`）

在所属 `CanvasRoot` 的 **Y-up** 根逻辑平面 $[B_{x\min}, B_{x\max}] \times [B_{y\min}, B_{y\max}]$（宽高 $B_w, B_h$）中，设宿主 `UiDropdown` 根平面外接框为 $[h_{x\min}, h_{x\max}] \times [h_{y\min}, h_{y\max}]$（宽 $h_w$），固定上下左右内边距 `popup_padding = 4.0`，有效选项数 $N = \min(\text{options.len()}, 1024) \ge 1$，最大可见行数 $K_{\max} = \text{max\_visible\_items.clamp}(1, 32)$，单行高 $h_{\text{item}} = \max(16.0, \text{finite\_or}(\text{item\_height}, 32.0))$：

1. **上下可用空间与理想高度**：
   $$\text{space\_below} = \max(0.0,\; h_{y\min} - B_{y\min}), \quad \text{space\_above} = \max(0.0,\; B_{y\max} - h_{y\max}), \quad H_{\text{ideal}} = \min(N, K_{\max}) \cdot h_{\text{item}} + 8.0$$
2. **展开方向判定与高度钳制**：
   - **默认向下（`PopupPlacement::Below`）**：当 $\text{space\_below} \ge H_{\text{ideal}}$ 时，$H_{\text{popup}} = H_{\text{ideal}}$，纵向区间 $[h_{y\min} - H_{\text{popup}},\; h_{y\min}]$；
   - **自动上翻（`PopupPlacement::Above`）**：当 $\text{space\_below} < H_{\text{ideal}} \land \text{space\_above} > \text{space\_below}$ 时选定 `Above`；若 $\text{space\_above} \ge H_{\text{ideal}}$，取 $H_{\text{popup}} = H_{\text{ideal}}$，纵向区间 $[h_{y\max},\; h_{y\max} + H_{\text{popup}}]$；
   - **双侧受限钳制**：当两侧均 $< H_{\text{ideal}}$ 时，取较大侧方向（相等取 `Below`），按保底单行高度 $H_{\min} = \min(h_{\text{item}} + 8.0, B_h)$ 钳制 $H_{\text{popup}} = \min(\max(H_{\min}, \max(\text{space\_below}, \text{space\_above})), H_{\text{ideal}})$，并将 $[y_{\min}, y_{\max}]$ 钳制入 $[B_{y\min}, B_{y\max}]$。
3. **水平钳制**：$W_{\text{popup}} = \min(\max(h_w, 64.0), B_w)$，$x_{\min} = \text{clamp}(h_{x\min}, B_{x\min}, B_{x\max} - W_{\text{popup}}),\; x_{\max} = x_{\min} + W_{\text{popup}}$。

#### 3.3.2 内嵌滚动偏移 `popup_scroll_offset` 与 `ensure_item_visible`

记内视口高 $H_{\text{viewport}} = \max(0.0, H_{\text{popup}} - 8.0)$，总内容高 $H_{\text{content}} = N \cdot h_{\text{item}}$，最大滚动量 $S_{\max} = \max(0.0, H_{\text{content}} - H_{\text{viewport}})$：
- 当 $S_{\max} > 0.0$ 时，右侧预留 `8.0` 逻辑宽滚动条，仅提取与内视口相交的 $O(K_{\max})$ 条可见项参与渲染与命中；
- 指针在 `DropdownPopup` 内触发 `Wheel(dx, dy)` 时，按 $s \leftarrow \text{clamp}(s - dy \cdot h_{\text{item}}, 0.0, S_{\max})$ 更新 `popup_scroll_offset` 并**独占消费滚轮事件**；
- 初次展开或键柄高亮移至第 $i$ 项（顶距 $t_i = i \cdot h_{\text{item}}$，底距 $b_i = (i + 1) \cdot h_{\text{item}}$）时执行 `ensure_item_visible(i)`：若 $t_i < s$ 置 $s = t_i$，若 $b_i > s + H_{\text{viewport}}$ 置 $s = b_i - H_{\text{viewport}}$，再钳制入 $[0.0, S_{\max}]$。

#### 3.3.3 空选项零展开与展开期异常同帧收起守卫

1. **空选项零展开**：`options.is_empty()` 时，任何点击或确认键均不创建 `OpenDropdownState`（保持 `Closed`，`0` 次回调）。
2. **展开期同帧失效收起**：展开期间每帧自动跟随宿主新坐标（支持非零 `Resize` 实时重投影跟随）；一旦发生宿主销毁／移除组件、`!interactable`、自身或祖先 `!SceneActive`、画布失效或零面积视口 `Resize(0, 0)`、宿主被父遮罩／`ScrollRect` 完全裁空（`clipped_screen_rect == None`）、`options` 被清空、窗口失焦 `Focused(false)` 或执行 `Stop`，**当帧立即将 `open_dropdown` 置为 `None`（输出 `state=Closed`，保持原 `value` 触发 `0` 次伪回调）**，若宿主不可再聚焦则衔接 `LastFocusSnapshot` 5 级同帧恢复链。

---

## 4. 键鼠、手柄与统一焦点导航交互状态机

### 4.1 统一 `Selectable` 准入与参数继承

严格对齐 [canvas-focus-navigation.md](canvas-focus-navigation.md)：
- 可聚焦准入谓词扩展为挂载 `UiButton | UiInputField | UiSlider | UiToggle | UiDropdown` 且满足层级激活、画布可导航、`interactable == true`、`navigation.mode != None` 及可见裁剪面积 `> 0` 的实体（`UiToggleGroup` 不入列）；
- 完整复用左摇杆迟滞量化器 `StickCardinalState`（**进入阈值 `0.50`、退出复位阈值 `0.35`、主轴优势比 `1.25`**）与方向连发节拍器 `DirectionRepeatState`（首次 `400 ms`、持续 `120 ms`、单帧最多 `1` 步）；未按下左键的指针 `Move` 绝不抢夺 `focused_entity`。

### 4.2 三类控件键鼠与手柄交互细则

1. **`UiSlider` 有效轴步进与正交轴离焦**：
   - 水平滑块消费 `ArrowLeft / ArrowRight / DPadLeft / DPadRight`、左摇杆水平量化及 `Home / End`（`LeftToRight` 下左减右加，`RightToLeft` 下**左加右减**）；垂直滑块消费 `ArrowDown / ArrowUp / DPadDown / DPadUp`、左摇杆垂直量化及 `Home / End`（`BottomToTop` 下下减上加，`TopToBottom` 下**下加上减**）。抵达上下界继续按同向有效轴键时触发 `0` 次回调，但**仍由滑块消费按键，禁止越界误跳邻近控件**。
   - **正交轴方向输入与 `Tab / Shift+Tab`** 放行至画布焦点导航器正常移焦；聚焦滑块时按 `Enter / Space / GamepadButton::South` 由 L5 空消费防业务穿透。
2. **`UiToggle` 单次上升沿切换**：
   - 鼠标未超阈值 `Press + Release` 命中子树，或聚焦态收到 `Enter / Space / GamepadButton::South` **首次物理按下上升沿 `just_pressed`**（剔除 `KeyRepeat`，持续按住、`StepMs` 与 `KeyUp` 触发 **`0` 次**重复切换）时执行一次切换。
3. **`UiDropdown` 闭合态与展开态模态子焦点陷阱（Modal Sub-Focus）**：
   - **闭合态**：四向输入与 `Tab` 正常移焦；点击或按 `Enter / Space / South` 上升沿（`!options.is_empty()`）展开浮层，初始 `highlighted_index` 优先取 `v_0`（若 `options[v_0]` 禁用则先向后、再向前取首个可用项；全禁用列表取 `None` 仍允许展开浏览），展开瞬间触发 **`0` 次**回调。
   - **展开态（L3.5 模态独占层）**：
     - 无条件拦截消费横向方向输入（防焦点逃逸）；
     - 纵向输入（方向键／`D-Pad`／左摇杆／`Home`／`End`）仅在 `option.interactable == true` 的可用项间移动 `highlighted_index`（**自动跳过禁用项**，首尾不环绕）并调用 `ensure_item_visible`；
     - 按 `Enter / Space / South` 上升沿或左键点击可用项 `i`：收起浮层并归还焦点至宿主，**仅当 `i as i32 != old_value` 时**更新 `value` 并触发 **`1` 次**回调（相同项 `0` 次回调）；点击禁用项保持浮层展开且 `0` 次回调；
     - 按 `Escape / GamepadButton::East` 上升沿或点击 `Blocker`：收起浮层、保持原 `value`（`0` 次回调）、归还宿主焦点；在 Editor Play 下置 `cancel_consumed = true` **保持 `Game` 视口捕获**（不退回编辑器）；
     - 按 `Tab / Shift+Tab`：同帧先收起浮层（不改值，`0` 次回调），再沿 $L_{\text{tab}}$ 向前／向后推进 `1` 步焦点。

### 4.3 分层输入消费优先级矩阵

| 优先级 | 层级名称 | 标准控件拦截职责与对 `GameInputState` 的隔离保证 |
| --- | --- | --- |
| **L1** | 宿主生命周期、暂停冻结与失效守卫 | `Focused(false)`、`Stop` 或宿主／可见性失效同帧回收 `open_dropdown` 与滑块捕获；`Pause / frozen(2)` 冻结输入并保留静态浮层画面。 |
| **L2 / L3** | `UiInputField` `Composing` / `Editing` | 点击外部标准控件时安全结束 `Editing` 并放行同次点击。 |
| **L3.5** | **`UiDropdown` 展开态模态浮层独占层** | 独占消费 `DropdownPopup + Blocker` 点击／拖拽／滚轮、四向键柄、`Home / End`、`Enter / Space / South`、`Escape / East` 及 `Tab / Shift+Tab`。 |
| **L4** | `ScrollRect` 与 `UiSlider` 拖拽捕获层 | 按 §3.1.2 裁决 `active_slider_drag` 与 `active_scroll_drag` 互斥捕获，消费在途 `Move / Release` 与滚动区 `Wheel`。 |
| **L5** | 焦点导航、滑块轴步进与控件确认层 | 消费聚焦滑块有效主轴输入、`UiToggle`／闭合 `UiDropdown` 确认键及命中 UI 的左键点击，从当帧 `GameInputState` 剥离。 |
| **L6** | `GameInputState` 业务脚本透传层 | 仅接收 L1–L5 过滤后的净余输入，操作 UI 期间角色零误跳／零误开火。 |

---

## 5. 互斥分组仲裁、变更事件顺序、脚本回调契约与双端生命周期

### 5.1 `UiToggleGroup` 确定性归组与三步互斥事件顺序

1. **有效成员排序键**：对同一 `UiCanvas` 下绑定有效启用态 `UiToggleGroup` $G$（`G.enabled && SceneHierarchy::is_active(G)`）且自身层级激活（`SceneHierarchy::is_active == true`）的成员，严格按 **`(hierarchy_preorder_index, Entity::to_bits())`** 升序排列。
2. **静默初始化与重启用收敛（`0` 次回调）**：在 `begin_play`、场景加载、组重启用或当前唯一勾选成员运行期失活／销毁时，若存在多勾选则保留排序第 `1` 项为 `true` 其余静默置 `false`；若全为 `false` 且 `!G.allow_switch_off` 且激活成员数 $\ge 1$，将排序第 `1` 项静默置 `true`。
3. **运行态跨项切换严格三步协议（从 `T_old` 切至可交互未选中项 `T_new`）**：
   - **第 1 步（原子状态提交）**：在派发任何回调前，先在 `World` 中同时写入 `T_old.is_on = false` 与 `T_new.is_on = true`（确保任意回调内调用 `getToggleOn` 遍历整组时始终观测到唯一一致的新选中态，零双 `true` 或双 `false` 中间态）；
   - **第 2 步（旧项关闭回调）**：派发 **`1` 次** `T_old.on_value_changed(false)`（若有多个旧勾选成员按先序升序依次派发）；
   - **第 3 步（新项开启回调）**：派发 **`1` 次** `T_new.on_value_changed(true)`。
   - **重复点击已勾选成员 `T_cur`**：当 `!G.allow_switch_off` 时拒绝关闭（保持 `true`，**`0` 次**回调）；当 `G.allow_switch_off` 或无有效启用组时置 `false` 并派发 `1` 次 `T_cur.on_value_changed(false)`。

### 5.2 实质变化判重、声明式动作与单控件两阶段派发

1. **实质变化去重条件**：`UiSlider` 要求 `(new_val - old_val).abs() > 1e-6_f32`（同帧多次指针 `Move` 合并至帧末最多派发 `1` 次）；`UiToggle` 要求 `new_on != old_on`；`UiDropdown` 要求 `new_idx != old_idx`（先提交 `value`、同步标题并收起 `open_dropdown = None`，再派发回调）。
2. **声明式绑定动作语义**：
   - `FloatValueBinding::SyncText`：格式化 `{prefix}{new_val:.prec$}`（`prec = decimals.min(6)`）写入首个同名 `UiText`；`SetSpriteAlpha` 将 `new_val.clamp(0.0, 1.0)` 写入首个同名 `SpriteRenderer.color[3]`（无则回退 `UiImage.color[3]`）。
   - `BoolValueBinding::SyncText`：写入 `on_text` 或 `off_text`；`SetEntityActive` 写入 `SceneActive(is_on ^ invert)` 并立即刷新层级激活、受影响脚本槽钩子与关联 `UiToggleGroup` 静默收敛。
   - `IntValueBinding::SyncText`：`use_option_text == false` 时写入 `{prefix}{new_idx}`；`use_option_text == true` 时写入 `{prefix}{option_or_placeholder_text}`。
3. **单控件两阶段顺序**：**阶段 1** 先执行控件自身的 `on_value_changed` 声明式绑定；**阶段 2** 按槽下标升序遍历该实体健康激活的 `ScriptComponents.slots` 调用组件级钩子。

### 5.3 QuickJS 脚本回调签名、受控宿主接口与防重入／异常隔离

1. **回调签名契约**（`entityId` 为冻结 `{ lo: u32, hi: u32 }`）：
   - `UiSlider`：组件方法 `onSliderChanged(ctx, value: number)` / 全局 `globalThis[fn_name](entityId, value: number)`；
   - `UiToggle`：组件方法 `onToggleChanged(ctx, isOn: boolean)` / 全局 `globalThis[fn_name](entityId, isOn: boolean)`；
   - `UiDropdown`：组件方法 `onDropdownChanged(ctx, index: number, optionText: string)` / 全局 `globalThis[fn_name](entityId, index: number, optionText: string)`（`index == -1` 时 `optionText == ""`）。
2. **受控宿主读写 API（`ctx.*` 与 `ME.*` 同名，写入经 `StagedScriptOps` 缓冲提交）**：
   - `getSliderValue(target?) -> number | null` / `setSliderValue(target, value, notify = false) -> void`（非有限抛 `RangeError`）；
   - `getToggleOn(target?) -> boolean | null` / `setToggleOn(target, isOn, notify = false) -> void`（非布尔抛 `TypeError`，遵守有效 `UiToggleGroup` 原子仲裁）；
   - `getDropdownValue(target?) -> number | null` / `setDropdownValue(target, index, notify = false) -> void`（非有限抛 `RangeError`，向零截断后规范化）；
   - `setDropdownOptions(target, options) -> void`（零 `serde_json` 解析字符串或 `{ text, interactable?, spriteGuid?, spritePath?, spriteSliceId? }` 数组，上限 `1024` 项，替换后立即规范化 `value` 并静默刷新，固定 `0` 次回调）。
3. **防死循环与异常隔离**：
   - 所有写接口默认 **`notify = false`**；显式传 `notify = true` 时受单调计数器 **`MAX_UI_CALLBACK_DEPTH = 4`** 守卫，深度 `> 4` 保留新值但截断后续级联回调并记录 `1` 条 `WARN`；
   - 单脚本槽抛错、参数异常或超 `50 ms` 看门狗超时时，仅丢弃该故障槽当次未提交的 `StagedScriptOps` 并将该槽熔断为 `Faulted`，**已提交的用户交互新值保持生效，且 `UiToggleGroup` 第 2 步 `T_old` 故障绝不阻断第 3 步 `T_new(true)` 执行**。

### 5.4 双端 `Play / Pause / Stop` 生命周期恢复契约

- **Edit Mode**：`ScriptHost.enabled == false`，修改字段仅刷新视觉预览并记录单条 `TransactionBatch`，`0` 次运行态回调，禁止展开运行期浮层。
- **`Enter Play`**：Editor 冻结 `edit_snapshot` 与原 `scene_dirty`；新建干净 `QuickJsVm`；`CanvasRuntime::begin_play` 清空 `open_dropdown`、拖拽捕获、`focused_entity` 与计数表，执行全控件静默规范化与分组收敛（`0` 次回调）。
- **`Pause / Step`**：进入 `Pause` 立即释放 `active_slider_drag / active_scroll_drag`，若 `open_dropdown` 已展开则保留只读静态画面冻结输入；`Step` 精确推进 `1` 帧。
- **`Stop`**：逆序销毁脚本与 `QuickJsVm` $\to$ 强制回收 `open_dropdown = None`、拖拽捕获与焦点 $\to$ 完整覆盖还原 `edit_snapshot`、重绑 `TransactionLog` 句柄并恢复进 Play 前的 `scene_dirty`（干净场景经历交互、浮层展开、拖拽与脚本改值后 `Stop`，`scene_dirty` 严格保持 `false`）。

---

## 6. 原创验收夹具、逐步真值表与双端无头复现规程

### 6.1 `--canvas-event-script` 语法与标准输出日志协议

#### 6.1.1 事件脚本语法衔接

在 [canvas-focus-navigation.md](canvas-focus-navigation.md) §7.1 基础上，`crates/me-player/src/canvas.rs` 统一支持顶左物理像素坐标 `(x, y)` 的 `Press(x, y)`、`Release(x, y)`、`Move(x, y)`、`Wheel(x, y, dx_lines, dy_lines)`、`Resize(w, h)`、`Key(key)`、`KeyDown(key)`、`KeyRepeat(key)`、`KeyUp(key)`、`Tab`（与 `Key(Tab)` 等价）、`ShiftTab`（与 `Key(ShiftTab)` 等价）、`GamepadButton(South | East | DPadLeft | DPadRight | DPadUp | DPadDown, pressed)`、`GamepadStick(lx, ly)`（遵循 `0.50` 进入／`0.35` 退出死区迟滞）、`StepMs(ms)` 与同帧组合 `Frame([...])`。

#### 6.1.2 确定性标准输出日志格式

当标准控件发生有效状态变更时，按固定格式向 `stdout` 输出单行回执（`fmt_canvas_f32` 先消除 `-0.0`，四舍五入至小数点后 `4` 位并剥离多余尾零且至少保留 `1` 位小数，如 `50.0`、`0.25`、`0.0`）：

```text
Canvas slider: entity=<quoted_name> value=<formatted_f32> count=<n>
Canvas toggle: entity=<quoted_name> is_on=<true|false> count=<n>
Canvas dropdown: entity=<quoted_name> value=<i32> text=<quoted_str> count=<n>
Canvas popup: entity=<quoted_name> state=<Open(Below|Above)|Closed> visible_items=<k> scroll=<formatted_f32>
```

- **时序硬约束**：① `begin_play`、禁用控件点击、零跨度滑块、极值饱和按键与 `allow_switch_off == false` 下重复点击已勾选单选框均不递增 `count` 且不输出日志；② `UiToggleGroup` 跨项切换必须先输出旧项 `is_on=false` 再输出新项 `is_on=true`；③ `UiDropdown` 选中新值收起时必须**先输出 `Canvas dropdown:`，紧接输出 `Canvas popup: ... state=Closed visible_items=0 scroll=0.0`**（未改值收起仅输出 `state=Closed`）；④ 浮层展开期仅在初始展开及 `|new_scroll - old_scroll| > 1e-4` 时输出 `state=Open(...)`。

---

### 6.2 原创固定验收夹具（`assets/canvas-standard-controls/scenes/Main.mscene.ron` + `.meta`）

根 `Canvas` 采用 `ScreenSpaceOverlay` + `CanvasScaler(ScaleWithScreenSize, [1280.0, 720.0], match=0.5)`（在 `1280 × 720` 下 `1.0×` 像素一一对应，在 `960 × 540` 下精确 `0.75×` 无二进制舍入误差）。三枚可测滑块的 `Handle Slide Area` 设 `size_delta = [0.0, 0.0]` 使轨道外框与归一化区间严格重合；下拉框 `item_height = 32.0`、`popup_padding = 4.0`（`4` 行可视容量时外框高 `4 × 32 + 8 = 136.0`）：

| 验证区 | 核心实体名称（按层级先序） | `1280 × 720` 顶左像素矩形 | 关键属性与声明式回显绑定 | 核心验收覆盖点 |
| --- | --- | --- | --- | --- |
| **(a) 滑块值域与轴向区** | `Volume_Slider`<br/>（`Volume_Echo` 初值 `"Vol:25"`） | `[80, 100, 380, 132]` | `LeftToRight, min=0, max=100, whole_numbers=true, value=25, step=5`<br/>`SyncText("Volume_Echo", "Vol:", 0)` | 中点直跳 `50.0`、`X=343`（`87.6667`）`round()` 为 `88.0`、键盘／摇杆／十字键 `+5` 步进、`100.0` 饱和去重、正交 `ArrowDown` 离焦。 |
| **(a) 滑块值域与轴向区** | `Degenerate_Slider`<br/>（`Degenerate_Echo` 初值 `"Deg:5.0"`） | `[80, 180, 380, 212]` | `LeftToRight, min=5.0, max=5.0, whole_numbers=false, value=5.0, step=1.0`<br/>`SyncText("Degenerate_Echo", "Deg:", 1)` | 零跨度 `[5.0, 5.0]` 点击、拖拽与方向键防除零 `NaN` 且回调恒为 `0` 次。 |
| **(a) 滑块值域与轴向区** | `VerticalMix_Slider`<br/>（`Mix_Echo` 初值 `"Mix:0.00"`） | `[420, 100, 452, 300]` | `BottomToTop, min=-1.0, max=1.0, whole_numbers=false, value=0.0, step=0.25`<br/>`SyncText("Mix_Echo", "Mix:", 2)` | 垂直 `BottomToTop` 点击 `Y=150`（`t=0.75 -> 0.50`）、`ArrowDown` `-0.25` 步进与 `-0.0` 归零。 |
| **(b) 互斥组与独立开关区** | `Quality_Group` (`allow_switch_off=false`)<br/>`├─ Toggle_Low` (`true`)<br/>`├─ Toggle_Med` (`false`)<br/>`└─ Toggle_High` (`false`) | `Low`: `[80, 340, 300, 372]`<br/>`Med`: `[80, 384, 300, 416]`<br/>`High`: `[80, 428, 300, 460]` | 共享 `Quality_Echo`（初值 `"Quality:Low"`）：各成员绑定 `SyncText("Quality_Echo", "Quality:<Tag>", "Quality:<Tag>->Off")` | 切至 `High` 严格验证先 `Low(false)` 后 `High(true)`（回显终值为 `"Quality:High"`）；再次点击 `High` 拒绝关断且 `0` 次回调。 |
| **(b) 互斥组与独立开关区** | `Mute_Toggle`<br/>（`Mute_Echo` 初值 `"Mute:Off"`） | `[80, 496, 300, 528]` | `group=Unassigned, is_on=false`<br/>`SyncText("Mute_Echo", "Mute:On", "Mute:Off")` | 独立开关切换，以及长按 `Space`（`KeyDown + KeyRepeat + StepMs + KeyUp`）单次防连发。 |
| **(c) 遮罩浮层逃逸区** | `Header_Mask` (`RectMask2D`, `Y ∈ [80, 152]`)<br/>`└─ Masked_Dropdown`<br/>兄弟 `Under_Popup_Btn` | 下拉框：`[600, 104, 860, 144]`<br/>展开浮层：`[600, 144, 860, 280]`<br/>底层按钮：`[600, 180, 960, 260]` | `options = ["Sword", "Bow", "Staff (Locked)"(!interactable), "Dagger"]`, `value=0, max_vis=6`<br/>`SyncText("Weapon_Echo", "Wpn:", false)` | 浮层跨越 `Y=152` 遮罩底边完整露出并可点第 4 项 `"Dagger"` `(730, 260)`；点击禁用项 `(730, 228)` 保持展开不改值；`ArrowUp` 跳过禁用项；点击 `(910, 220)` 被 `Blocker` 吞没收起不误触底层按钮。 |
| **(d) 空选项与禁用区** | `Empty_Dropdown`<br/>`Disabled_Slider`<br/>`Disabled_Dropdown` | `Empty`: `[80, 560, 340, 600]`<br/>`DisSlider`: `[80, 612, 340, 644]`<br/>`DisDrop`: `[356, 640, 580, 680]` | `Empty`: `options=[], placeholder="No Saves", value=-1`<br/>后两者：`interactable=false` | 空列表初态 `-1` 显示 `"No Saves"`，点击／`Enter` 不展开且 `0` 次回调；两禁用控件忽略点击且在 `Tab` 焦点环中被连续跳过。 |
| **(e) 底部超界翻转与滚动区** | `BottomOverflow_Dropdown`<br/>（`Res_Echo` 初值 `"Res:0"`） | 主框：`[600, 640, 860, 680]`<br/>上翻浮层：`[600, 504, 860, 640]` | `options = ["Res_0".."Res_9"]` (10 项), `value=0, max_visible_items=4`<br/>`SyncText("Res_Echo", "Res:", false)` | 下方仅余 `40 px < 136 px` 自动触发 `Open(Above)`；`Wheel` 上下钳制 `[0.0, 192.0]`；手柄 `East` 取消收起；连按 `ArrowDown` 自动滚至 `128.0` 并由手柄 `South` 选中 `"Res_7"`。 |

---

### 6.3 33 步连续闭环输入、状态与标准输出日志真值表（`1280 × 720` / `960 × 540` 双端同构）

下表记录 `events-720p.ron`（及 `0.75×` 坐标缩放后的 `events-540p.ron`）每一步的精确真值。全局累计列 `(S/T/D/B)` 依次表示 `Slider / Toggle / Dropdown / Button` 有效回调总数：

| 步 | 注入事件 | 焦点控件 | 状态与回显变化摘要 | 本步标准输出日志与累计 `(S/T/D/B)` |
| --- | --- | --- | --- | --- |
| `0` | `begin_play` 首帧 | `None` | 初值规范化（`Empty_Dropdown=-1`），全部初始回显就位 | 无日志 · `(0/0/0/0)` |
| `1` | `Press(230,116), Release(230,116)` | `Volume_Slider` | 轨道中点直跳 `25 -> 50`，`Vol:50` | `Canvas slider: entity="Volume_Slider" value=50.0 count=1` · `(1/0/0/0)` |
| `2` | `Press(230,116), Move(343,116), Release(343,116)` | `Volume_Slider` | 拖拽 `87.6667.round() -> 88.0`，`Vol:88` | `Canvas slider: entity="Volume_Slider" value=88.0 count=2` · `(2/0/0/0)` |
| `3` | `Key(ArrowRight)` | `Volume_Slider` | 键盘步进 `88 -> 93`，`Vol:93` | `Canvas slider: entity="Volume_Slider" value=93.0 count=3` · `(3/0/0/0)` |
| `4` | `GamepadStick(0.85,0.0), GamepadStick(0.0,0.0)` | `Volume_Slider` | 左摇杆量化步进并回 `0.0 <= 0.35` 解锁 `93 -> 98`，`Vol:98` | `Canvas slider: entity="Volume_Slider" value=98.0 count=4` · `(4/0/0/0)` |
| `5` | `GamepadButton(DPadRight,true), GamepadButton(DPadRight,false)` | `Volume_Slider` | 十字键步进上界钳制 `98 -> 100`，`Vol:100` | `Canvas slider: entity="Volume_Slider" value=100.0 count=5` · `(5/0/0/0)` |
| `6` | `Key(ArrowRight)` | `Volume_Slider` | 上界 `100` 饱和驻留不移焦、不重发 | 无日志 · `(5/0/0/0)` |
| `7` | `Key(ArrowDown)` | `Degenerate_Slider` | 正交方向键脱离水平滑块下移聚焦 | 无日志 · `(5/0/0/0)` |
| `8` | `Press(120,196), Move(350,196), Release(350,196), Key(ArrowRight)` | `Degenerate_Slider` | 零跨度 `[5,5]` 防 `NaN`，保持 `"Deg:5.0"` | 无日志 · `(5/0/0/0)` |
| `9` | `Press(436,150), Release(436,150)` | `VerticalMix_Slider` | `BottomToTop` `t=0.75 -> 0.50`，`Mix:0.50` | `Canvas slider: entity="VerticalMix_Slider" value=0.5 count=1` · `(6/0/0/0)` |
| `10` | `Key(ArrowDown)` | `VerticalMix_Slider` | 同轴减步长 `0.5 -> 0.25`，`Mix:0.25` | `Canvas slider: entity="VerticalMix_Slider" value=0.25 count=2` · `(7/0/0/0)` |
| `11` | `Key(ArrowDown)` | `VerticalMix_Slider` | `0.25 -> +0.0`（消除 `-0.0`），`Mix:0.00` | `Canvas slider: entity="VerticalMix_Slider" value=0.0 count=3` · `(8/0/0/0)` |
| `12` | `Press(150,444), Release(150,444)` | `Toggle_High` | 原子互斥：先 `Low(false)` 后 `High(true)`，终显 `"Quality:High"` | `Canvas toggle: entity="Toggle_Low" is_on=false count=1`<br/>`Canvas toggle: entity="Toggle_High" is_on=true count=1` · `(8/2/0/0)` |
| `13` | `Press(150,444), Release(150,444)` | `Toggle_High` | `allow_switch_off=false` 拒绝关断 | 无日志 · `(8/2/0/0)` |
| `14` | `Press(150,512), Release(150,512)` | `Mute_Toggle` | 独立复选 `false -> true`，`Mute:On` | `Canvas toggle: entity="Mute_Toggle" is_on=true count=1` · `(8/3/0/0)` |
| `15` | `KeyDown(Space)` | `Mute_Toggle` | 上升沿单次翻转 `true -> false`，`Mute:Off` | `Canvas toggle: entity="Mute_Toggle" is_on=false count=2` · `(8/4/0/0)` |
| `16` | `KeyRepeat(Space), StepMs(500), KeyRepeat(Space), KeyUp(Space)` | `Mute_Toggle` | 忽略长按连发与松键 | 无日志 · `(8/4/0/0)` |
| `17` | `Press(730,124), Release(730,124)` | `Masked_Dropdown` | 逃逸 `Y=152` 遮罩向下展开 | `Canvas popup: entity="Masked_Dropdown" state=Open(Below) visible_items=4 scroll=0.0` · `(8/4/0/0)` |
| `18` | `Press(730,228), Release(730,228)` | `Masked_Dropdown` | 点击第 3 项禁用项 `"Staff (Locked)"` 保持展开 | 无日志 · `(8/4/0/0)` |
| `19` | `Press(730,260), Release(730,260)` | `Masked_Dropdown` | 选中遮罩外第 4 项 `"Dagger"` (`0 -> 3`)，`Wpn:3` | `Canvas dropdown: entity="Masked_Dropdown" value=3 text="Dagger" count=1`<br/>`Canvas popup: entity="Masked_Dropdown" state=Closed visible_items=0 scroll=0.0` · `(8/4/1/0)` |
| `20` | `Press(730,124), Release(730,124)` | `Masked_Dropdown` | 再次展开（高亮 `3`） | `Canvas popup: entity="Masked_Dropdown" state=Open(Below) visible_items=4 scroll=0.0` · `(8/4/1/0)` |
| `21` | `Key(ArrowUp)` | `Masked_Dropdown` | 游标跳过禁用项 `2` 移至 `1 ("Bow")`，`value=3` 未提交 | 无日志 · `(8/4/1/0)` |
| `22` | `Press(910,220), Release(910,220)` | `Masked_Dropdown` | `Blocker` 吞没点击收起浮层，未穿透 `Under_Popup_Btn`（`Under:0`） | `Canvas popup: entity="Masked_Dropdown" state=Closed visible_items=0 scroll=0.0` · `(8/4/1/0)` |
| `23` | `Press(910,220), Release(910,220)` | `Under_Popup_Btn` | 浮层已关，同坐标正常点击底层按钮（`Under:1`） | `Canvas click: button="Under_Popup_Btn" count=1` · `(8/4/1/1)` |
| `24` | `Press(210,628), Release(210,628), Press(468,660), Release(468,660)` | `None` | 点击两枚禁用控件均不响应且清空焦点 | 无日志 · `(8/4/1/1)` |
| `25` | `Press(210,580), Release(210,580), Key(Enter)` | `Empty_Dropdown` | 空选项保持 `-1`（`"No Saves"`），不展开浮层 | 无日志 · `(8/4/1/1)` |
| `26` | `Tab` | `BottomOverflow_Dropdown` | 焦点环连续跳过 `Disabled_Slider` 与 `Disabled_Dropdown` | 无日志 · `(8/4/1/1)` |
| `27` | `GamepadButton(South,true), GamepadButton(South,false)` | `BottomOverflow_Dropdown` | 下方 `40 < 136`，自动上翻 `Open(Above)` | `Canvas popup: entity="BottomOverflow_Dropdown" state=Open(Above) visible_items=4 scroll=0.0` · `(8/4/1/1)` |
| `28` | `Wheel(730,572,0.0,-10.0)` | `BottomOverflow_Dropdown` | 滚轮触底硬钳制 `320 - 128 = 192.0` | `Canvas popup: entity="BottomOverflow_Dropdown" state=Open(Above) visible_items=4 scroll=192.0` · `(8/4/1/1)` |
| `29` | `Wheel(730,572,0.0,10.0)` | `BottomOverflow_Dropdown` | 滚轮触顶硬钳制 `0.0` | `Canvas popup: entity="BottomOverflow_Dropdown" state=Open(Above) visible_items=4 scroll=0.0` · `(8/4/1/1)` |
| `30` | `GamepadButton(East,true), GamepadButton(East,false)` | `BottomOverflow_Dropdown` | 手柄 `East` 取消收起，`value=0` 不变 | `Canvas popup: entity="BottomOverflow_Dropdown" state=Closed visible_items=0 scroll=0.0` · `(8/4/1/1)` |
| `31` | `Key(Enter), Key(ArrowDown), Key(ArrowDown), Key(ArrowDown)` | `BottomOverflow_Dropdown` | 重开后游标 `0 -> 3`（仍在首屏 4 行内） | `Canvas popup: entity="BottomOverflow_Dropdown" state=Open(Above) visible_items=4 scroll=0.0` · `(8/4/1/1)` |
| `32` | `Key(ArrowDown), Key(ArrowDown), Key(ArrowDown), Key(ArrowDown)` | `BottomOverflow_Dropdown` | 游标 `3 -> 7`（`"Res_7"`），`ensure_item_visible` 逐级推进 | 依次输出 `4` 行 `state=Open(Above)`（`scroll=32.0, 64.0, 96.0, 128.0`） · `(8/4/1/1)` |
| `33` | `GamepadButton(South,true), GamepadButton(South,false)` | `BottomOverflow_Dropdown` | 手柄 `South` 确认选中 `7 ("Res_7")`，`Res:7` | `Canvas dropdown: entity="BottomOverflow_Dropdown" value=7 text="Res_7" count=1`<br/>`Canvas popup: entity="BottomOverflow_Dropdown" state=Closed visible_items=0 scroll=0.0` · **`(8/4/2/1)`** |

---

### 6.4 Editor 与 Player 双端后台无窗口验收规程与复现脚本

#### 6.4.1 Editor `--nographics --verify-canvas-standard-controls` 六组硬性断言

1. **菜单创建、RON/BIN 往返与 `.meta` 字节守恒**：依次验证 `Slider / Toggle / Dropdown / ToggleGroup` 创建模板单次 `Undo / Redo`、`Empty_Dropdown.value == -1`、`InvalidToggleGroup` 连续 3 帧单次去重告警及二进制归档往返（`Main.mscene.ron.meta` 字节零改动）。
2. **三类联动编辑单事务 `Undo / Redo`**：逐一执行 §2.7 第 2 条的三类联动编辑（`VerticalMix_Slider` 收缩 `max_value` 连带钳制 `value`、`Quality_Group` 勾选 `Toggle_Med` 连带关断 `Toggle_Low`、`Masked_Dropdown` 删末项连带钳制 `value` 与同步标题），断言每次 **1 步 `undo`** 同步还原全部关联字段与子节点。
3. **Play 模式 33 步全链路回放与离屏像素核验**：校验第 17 步 `Masked_Dropdown` 浮层跨越 `Y=152` 遮罩完整渲染、第 27 步 `BottomOverflow_Dropdown` 向上翻转渲染，以及第 33 步终态累计计数 `(8, 4, 2, 1)`。
4. **展开中途禁用／父容器失活即时清理**：展开浮层后置 `interactable = false`（及置 `Header_Mask` `SceneActive(false)`），断言同帧输出 `state=Closed` 且无残留 `Blocker` 阻塞底层按钮。
5. **展开浮层 + 滑块按住拖拽中途执行 `Stop` 无损还原**：保持浮层开启且滑块未松手直接执行 `Stop`，断言瞬态状态全清、快照 100% 还原进 Play 前状态且 **`scene_dirty == false`**。
6. **历史 Canvas 夹具零回归**：同进程加载 `canvas-2d-mvp` 与 `canvas-render-modes` 验证点击与三模式裁剪零回归。

#### 6.4.2 双端后台一键复现 PowerShell 脚本

所有验证产物统一输出至 `tmp/docs-artifacts/testing-batches/canvas-standard-controls/`（严禁写入 `docs/`）：

```powershell
$ErrorActionPreference = 'Stop'
$proof = 'tmp/docs-artifacts/testing-batches/canvas-standard-controls'
New-Item -ItemType Directory -Force -Path $proof | Out-Null

python scripts/check-arch.py
if ($LASTEXITCODE -ne 0) { throw "check-arch.py failed ($LASTEXITCODE)" }

npm run check:asset-meta
if ($LASTEXITCODE -ne 0) { throw "check:asset-meta failed ($LASTEXITCODE)" }

cargo test --locked -p me-platform -p me-ui -p me-scene -p me-ui-bridge -p me-script -p me-editor -p me-player
if ($LASTEXITCODE -ne 0) { throw "cargo test failed ($LASTEXITCODE)" }

cargo build --locked --release -p me-editor -p me-player
if ($LASTEXITCODE -ne 0) { throw "cargo build failed ($LASTEXITCODE)" }

$editor = '.\target\release\me-editor.exe'
$player = '.\target\release\me-player.exe'
Get-FileHash -Algorithm SHA256 $editor, $player | Tee-Object -FilePath "$proof/hashes.txt"

& $editor --nographics --verify-canvas-standard-controls "$proof/editor" | Tee-Object -FilePath "$proof/editor-verify.log"
if ($LASTEXITCODE -ne 0) { throw "me-editor --verify-canvas-standard-controls failed ($LASTEXITCODE)" }

$project = "$proof/editor/project"
$scene   = 'assets/canvas-standard-controls/scenes/Main.mscene.ron'

@'
[
    Press(230.0, 116.0), Release(230.0, 116.0),
    Press(230.0, 116.0), Move(343.0, 116.0), Release(343.0, 116.0),
    Key(ArrowRight),
    GamepadStick(0.85, 0.0), GamepadStick(0.0, 0.0),
    GamepadButton(DPadRight, true), GamepadButton(DPadRight, false),
    Key(ArrowRight),
    Key(ArrowDown),
    Press(120.0, 196.0), Move(350.0, 196.0), Release(350.0, 196.0), Key(ArrowRight),
    Press(436.0, 150.0), Release(436.0, 150.0),
    Key(ArrowDown),
    Key(ArrowDown),
    Press(150.0, 444.0), Release(150.0, 444.0),
    Press(150.0, 444.0), Release(150.0, 444.0),
    Press(150.0, 512.0), Release(150.0, 512.0),
    KeyDown(Space),
    KeyRepeat(Space), StepMs(500), KeyRepeat(Space), KeyUp(Space),
    Press(730.0, 124.0), Release(730.0, 124.0),
    Press(730.0, 228.0), Release(730.0, 228.0),
    Press(730.0, 260.0), Release(730.0, 260.0),
    Press(730.0, 124.0), Release(730.0, 124.0),
    Key(ArrowUp),
    Press(910.0, 220.0), Release(910.0, 220.0),
    Press(910.0, 220.0), Release(910.0, 220.0),
    Press(210.0, 628.0), Release(210.0, 628.0), Press(468.0, 660.0), Release(468.0, 660.0),
    Press(210.0, 580.0), Release(210.0, 580.0), Key(Enter),
    Tab,
    GamepadButton(South, true), GamepadButton(South, false),
    Wheel(730.0, 572.0, 0.0, -10.0),
    Wheel(730.0, 572.0, 0.0, 10.0),
    GamepadButton(East, true), GamepadButton(East, false),
    Key(Enter), Key(ArrowDown), Key(ArrowDown), Key(ArrowDown),
    Key(ArrowDown), Key(ArrowDown), Key(ArrowDown), Key(ArrowDown),
    GamepadButton(South, true), GamepadButton(South, false)
]
'@ | Set-Content -Encoding UTF8 -Path "$proof/events-720p.ron"

@'
[
    Press(172.5, 87.0), Release(172.5, 87.0),
    Press(172.5, 87.0), Move(257.25, 87.0), Release(257.25, 87.0),
    Key(ArrowRight),
    GamepadStick(0.85, 0.0), GamepadStick(0.0, 0.0),
    GamepadButton(DPadRight, true), GamepadButton(DPadRight, false),
    Key(ArrowRight),
    Key(ArrowDown),
    Press(90.0, 147.0), Move(262.5, 147.0), Release(262.5, 147.0), Key(ArrowRight),
    Press(327.0, 112.5), Release(327.0, 112.5),
    Key(ArrowDown),
    Key(ArrowDown),
    Press(112.5, 333.0), Release(112.5, 333.0),
    Press(112.5, 333.0), Release(112.5, 333.0),
    Press(112.5, 384.0), Release(112.5, 384.0),
    KeyDown(Space),
    KeyRepeat(Space), StepMs(500), KeyRepeat(Space), KeyUp(Space),
    Press(547.5, 93.0), Release(547.5, 93.0),
    Press(547.5, 171.0), Release(547.5, 171.0),
    Press(547.5, 195.0), Release(547.5, 195.0),
    Press(547.5, 93.0), Release(547.5, 93.0),
    Key(ArrowUp),
    Press(682.5, 165.0), Release(682.5, 165.0),
    Press(682.5, 165.0), Release(682.5, 165.0),
    Press(157.5, 471.0), Release(157.5, 471.0), Press(351.0, 495.0), Release(351.0, 495.0),
    Press(157.5, 435.0), Release(157.5, 435.0), Key(Enter),
    Tab,
    GamepadButton(South, true), GamepadButton(South, false),
    Wheel(547.5, 429.0, 0.0, -10.0),
    Wheel(547.5, 429.0, 0.0, 10.0),
    GamepadButton(East, true), GamepadButton(East, false),
    Key(Enter), Key(ArrowDown), Key(ArrowDown), Key(ArrowDown),
    Key(ArrowDown), Key(ArrowDown), Key(ArrowDown), Key(ArrowDown),
    GamepadButton(South, true), GamepadButton(South, false)
]
'@ | Set-Content -Encoding UTF8 -Path "$proof/events-540p.ron"

@'
[
    Press(730.0, 124.0), Release(730.0, 124.0),
    Resize(960, 540),
    Press(547.5, 147.0), Release(547.5, 147.0),
    Press(547.5, 93.0), Release(547.5, 93.0),
    Resize(0, 0),
    Resize(960, 540),
    Press(682.5, 165.0), Release(682.5, 165.0)
]
'@ | Set-Content -Encoding UTF8 -Path "$proof/events-resize.ron"

& $player --project $project --scene $scene --width 1280 --height 720 --frames 0 --headless-capture "$proof/player-initial-720p.png" | Tee-Object -FilePath "$proof/player-initial-720p.log"
& $player --project $project --scene $scene --width 1280 --height 720 --canvas-event-script "$proof/events-720p.ron" --headless-capture "$proof/player-final-720p.png" | Tee-Object -FilePath "$proof/player-events-720p.log"
& $player --project $project --scene $scene --width 960 --height 540 --frames 0 --headless-capture "$proof/player-initial-540p.png" | Tee-Object -FilePath "$proof/player-initial-540p.log"
& $player --project $project --scene $scene --width 960 --height 540 --canvas-event-script "$proof/events-540p.ron" --headless-capture "$proof/player-final-540p.png" | Tee-Object -FilePath "$proof/player-events-540p.log"
& $player --project $project --scene $scene --width 1280 --height 720 --canvas-event-script "$proof/events-resize.ron" --headless-capture "$proof/player-resize-540p.png" | Tee-Object -FilePath "$proof/player-resize.log"

$lines720 = Select-String -Path "$proof/player-events-720p.log" -Pattern '^Canvas (slider|toggle|dropdown|popup|click):' | ForEach-Object { $_.Line }
$lines540 = Select-String -Path "$proof/player-events-540p.log" -Pattern '^Canvas (slider|toggle|dropdown|popup|click):' | ForEach-Object { $_.Line }
if ($lines720.Count -ne 29) { throw "expected 29 Canvas event log lines, got $($lines720.Count)" }
if (Compare-Object -ReferenceObject $lines720 -DifferenceObject $lines540) { throw "720p and 540p deterministic Canvas event logs diverged!" }
```

### 6.5 需独立活动桌面会话验证的系统级边界

以下 4 项宿主 OS 与物理外设耦合行为在批次验证阶段登记入活动桌面会话待测项：① 物理 XInput / DualSense 手柄热插拔与摇杆中心漂移实测；② `Alt+Tab` 失焦与跨 DPI 显示器拖窗实时收起浮层及释放拖拽捕获；③ OS 原生键盘重复速率（Typematic Rate）下长按滑块步进与开关防连发体感；④ 有窗口 `me-editor` Play 模式下多面板鼠标切换与全局快捷键隔离。

## 7. Button 与 Toggle 的 SpriteSwap

### 7.1 模式、目标与图集引用

- `UiButton` 与 `UiToggle` 的过渡模式包含 `ColorTint`（默认）及 `SpriteSwap`。缺少新字段的旧 RON 和全部受支持的历史 BIN 继续走各自原有 ColorTint 路径。新 BIN 可往返保存模式与槽位，归档布局变化时使用新的版本和魔数，按原历史布局解码并迁移到默认模式。切换模式保留两套配置，场景保存与重新载入也保留当前未启用的配置。
- `Button` 的替换目标为控件实体上的 `UiImage`。`Toggle` 使用已有 `target_graphic`，解析结果必须是同画布、有效的后代 `UiImage`。无有效目标时跳过替换并按原规则渲染，Inspector 给出目标提示。
- 两个控件均有 `Normal / Hovered / Focused / Pressed / Disabled` 五个可选槽位。Toggle 追加五个 `On` 槽位，共用五槽即为 Off 行。各槽沿用 `UiImage` 的 Sprite 引用语义（资产 GUID、现有路径兼容规则及稳定 `slice_id`），使用同一导入和图集解析链。引用与发布依赖以源 Sprite 及切片为准，所有已配置槽位均纳入 Player 资产收集，包括初态不可达和 ColorTint 模式下保留的槽位。图集重新打包后继续解析当前页和 UV。

### 7.2 状态与缺图回退

| 从上到下取首个匹配条件 | Button / Toggle Off 槽 | Toggle On 首选槽 | Toggle On 次选槽 |
| --- | --- | --- | --- |
| 控件或有效 CanvasGroup 不可交互 | Disabled | On Disabled | Disabled |
| 路由器判定有效按下或确认 | Pressed | On Pressed | Pressed |
| 持有焦点 | Focused | On Focused | Focused |
| 有效指针悬停 | Hovered | On Hovered | Hovered |
| 其余 | Normal | On Normal | Normal |

- 使用同一 Canvas 路由器的五态结果。打断捕获、释放、失焦及组交互变化按现有状态机重新求值。Toggle 使用完成互斥仲裁后的 `is_on`，确认与回调顺序沿用原交互契约。
- 槽位未填、资产未就绪或缺失、切片失效及图集解析失败均继续向右回退。没有可用槽位时回到目标 `UiImage` 作者 Sprite，随后沿用 UiImage 自身的缺图行为。每次回退限于同一状态，无可用切片时不得偷偷取图集首片。资源恢复后按资源更新重新求值，保留作者填入的引用。
- SpriteSwap 在绘制提取阶段替换目标图片的 Sprite，使用其作者 RGBA 及现有 Canvas 合成、遮罩和裁剪规则。缺槽时同样使用作者 RGBA。如图片参与 Alpha Hit 或遮罩形状取样，交互和遮罩仍取作者图片，避免鼠标悬停换图改变命中反馈。布局、排序与作者组件数据沿用原值。
- Toggle 的 `graphic` 继续由 `is_on` 控制显隐。它与 `target_graphic` 分离时，禁用且已选中的勾选图形沿用原禁用乘色。两者引用同图时，Off 抑制绘制优先，On 采用目标替换规则且不叠加禁用乘色。

### 7.3 Inspector

- `Transition` 提供 `Color Tint / Sprite Swap`。切到 Sprite Swap 后展示状态槽、Sprite／切片选择与清除、有效目标，以及当前预览解析出的实际 Sprite 和回退原因。Toggle 可预览 Off／On 与五个交互状态的任意组合，即使该组合当前无法靠输入触发。
- 预览与运行态共享图像选择规则。预览仅影响当前检视器，不写组件、不触发事件、不进入撤销栈。每次提交模式变更、选择／替换或清除槽位各用一个现有场景事务。一次 Undo/Redo 恢复或重做该操作，预览随当前数据刷新。

### 7.4 验收

| 用例 | 通过条件 |
| --- | --- |
| SS-01 旧场景 | 用同一输入和同一渲染后端比较变更前记录的 Button／Toggle 帧与候选帧，目标和勾选图形 ROI 的 RGBA 像素差为 0。覆盖旧 RON、变更前冻结 BIN 和五态，检查原事件顺序与计数。 |
| SS-02 状态真值 | Button 五态和 Toggle Off／On 各五态逐项命中不同颜色或图案的槽位。额外覆盖按下＋聚焦＋悬停、聚焦＋悬停、禁用覆盖及恢复、捕获取消、键盘／手柄确认与组仲裁后同帧呈现。核对独立勾选图与同图绑定。 |
| SS-03 引用与回退 | 覆盖空槽、坏 GUID、失效切片、未就绪／恢复、作者图和无目标。验证 On 槽缺失时使用同态共用槽、异态 Normal 已配置也不会串入。用打包项目验证初态未用切片与重新打包后的 UV，检查换图前后的 Alpha Hit 和遮罩结果。 |
| SS-04 编辑与持久化 | 通过无头 Inspector 回放检查目标提示、槽位选／清、回退预览、全组合预览及 Undo/Redo 步数；执行模式往返及 RON／BIN 往返，确认引用保留、预览未序列化、无回调和额外事务。 |
| SS-05 双端像素 | 同一冻结候选、同一回放步、适配器、分辨率及场景相机下，Editor Game 离屏帧与打包 Player 帧的控件 ROI 逐 RGBA 像素相同，并各自匹配固定真值；在 Overlay 全覆盖 SS-02／03，并在 Camera 和 World 各取一次有效换图与回退样本。输出设备和后端、提交和双端二进制指纹、命令及退出码、每状态实际引用、ROI 差异像素数与最大通道差。 |

测试数据使用分辨率固定的独色原创新图及区分相邻切片的对照纹理，输入沿用 §6.1。先记录变更前 ColorTint 基线，再在同一主干提交或同批公用 `tmp/shared-release-candidates/<shortSha>/` 下的冻结 Editor／Player Release 候选。抓帧、日志与对账报告存入 `tmp/docs-artifacts/`。全部运行以后台无头或离屏方式完成。
