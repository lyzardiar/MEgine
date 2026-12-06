# Canvas 拖放来源与接收区规格

- **任务编号**：`task_27267a26`
- **所属分期**：[unity-capability-roadmap.md](unity-capability-roadmap.md) Phase 2C（Canvas 2D 复合拖放会话、重叠接收区仲裁与脚本事件闭环）
- **写作标准**：ASD-STE100（主动语态、短句、单一语义、术语唯一、零歧义）
- **源码与门禁基线**：`crates/me-ui/src/{lib.rs, pointer.rs}` · `crates/me-scene/src/{canvas.rs, canvas_controls.rs, format.rs, format/binary.rs, canvas_transaction.rs, script_host.rs}` · `crates/me-ui-bridge/src/{canvas.rs, canvas_input.rs, canvas_scroll.rs, canvas_actions.rs, canvas_dropdown.rs, canvas_replay.rs, canvas_replay_trace.rs}` · `crates/me-script/src/{lifecycle.rs, host_api.rs, session.rs, vm_runtime.rs, sdk_behavior.d.ts}` · `crates/me-editor/src/scene_ops.rs` · [check-arch.py](../../scripts/check-arch.py) · [check-frost-asset-meta.py](../../scripts/check-frost-asset-meta.py)
- **前置规格**：[canvas-render-modes-and-input.md](canvas-render-modes-and-input.md) · [canvas-mask-scroll-input.md](canvas-mask-scroll-input.md) · [canvas-group.md](canvas-group.md) · [script-component-lifecycle.md](script-component-lifecycle.md) · [prefab-instance-overrides.md](prefab-instance-overrides.md)

---

## 1. 拖放输入会话状态机、捕获归属与重叠接收区仲裁

### 1.1 模块切分与架构合规边界

本规格定义 Canvas 同一指针的拖放来源（`UiDragSource`）与接收区（`UiDropZone`）会话状态机、物理像素升级阈值、标准控件与 `ScrollRect` 捕获竞争、裁剪孔径与 `CanvasGroup` 穿透、重叠接收区四级唯一仲裁、八类取消矩阵、瞬态幽灵预览、QuickJS 事件契约及 `DD-01..DD-08` 双分辨率验收夹具。鉴于 `crates/me-ui-bridge/src/canvas_input.rs`（`549` 行）、`crates/me-scene/src/format.rs`（`559` 行）及 `crates/me-scene/src/transaction.rs`（`803` 行）接近或处于高水位，新增逻辑严格拆入独立模块并通过 `python scripts/check-arch.py` 校验（`me-ui` 零 ECS 依赖，全链路零 `serde_json`）：

| 模块路径 | 行数预算 | 核心职责与依赖边界 |
| :--- | :---: | :--- |
| `crates/me-ui/src/drag_drop.rs` | `<= 280` 行 | 定义 `DragScrollConflictPolicy`、`DragPreviewMode`、规格常量、字符串／浮点／频道清洗纯函数及 `AxisSplit` 几何判定纯函数；零 `bevy_ecs`、零 `serde_json`。 |
| `crates/me-scene/src/canvas_drag_drop.rs` + `format/drag_drop.rs` | `<= 380` / `<= 220` 行 | 定义 `UiDragSourceData<B>`、`UiDropZoneData<B>`、声明式绑定枚举、`normalize_values`、两遍实体绑定解析及 `N -> N+1` 归档映射。 |
| `crates/me-scene/src/canvas_transaction.rs` | 增量 `<= 90` 行 | 扩展 `CanvasComponentEdit::{DragSource, DropZone}`、`AddedDependency::RectTransform` 对称回滚、`CanvasBindingSlot` 与删除重连 `rebind`（`transaction.rs` 保持 `0` 净增行）。 |
| `crates/me-ui-bridge/src/canvas_drag_drop.rs` | `<= 520` 行 | 维护每视图指针拖放会话、`ActiveDragPreview` 瞬态幽灵预览、`DropZoneVisualOverride` 状态色映射、接收区两步求交与 `CanvasTrace` 输出。 |
| `crates/me-script/src/drag_drop.rs` | `<= 260` 行 | 封装零 `serde_json` 冻结事件对象 `ev`、8 个 ES Module 实例钩子、`onCanvasDragAction` 根画布路由及 `ctx`/`ME` 受控读写桥接。 |

`crates/me-ui-bridge/src/canvas_input.rs` 的 `CanvasCancelReason` 新增变体 `DragCapture`（与既有 `Host`、`ViewChanged`、`ViewUnavailable`、`ReceiverInvalid`、`CanvasInvalid(CanvasIssue)`、`ScrollCapture`、`Wheel` 并列）。

### 1.2 同一指针拖放会话状态机与物理像素阈值

`CanvasRuntime` 在 `pointers: HashMap<u64, RoutedPointer>` 中按 `pointer_id: u64`（桌面鼠标左键固定为 `MOUSE_POINTER_ID = 0`）独立驱动会话状态机；同一 `UiDragSource` 在同一时刻最多允许 **1 条** `pointer_id` 进入 `ActiveDrag`（后续并发指针按压同一源时跳过 `PendingDrag` 登记）：

```mermaid
stateDiagram-v2
    [*] --> Idle
    Idle --> PendingDrag : Press(Left) 命中有效 UiDragSource 且无 UiSlider 抢占
    PendingDrag --> Idle : Release(Left) 且 d < threshold (0 拖放回调, 正常触发点击或聚焦)
    PendingDrag --> Idle : ScrollCapture 接管滚动 (0 拖放回调)
    PendingDrag --> SuppressedUntilRelease : 右键 / Escape / Wheel / 源失效 (left_down == true)
    PendingDrag --> Idle : FocusLost / ViewChanged / OS Cancel

    PendingDrag --> ActiveDrag : 外部 Move 满足 d >= threshold 且 UiDragSource 赢得捕获
    ActiveDrag --> ActiveDrag : Move 更新位置与 onDrag / Wheel 保活滚动并重算接收区

    state "Rejected* (NoTarget / DisabledTarget / ChannelMismatch / SelfDrop / ByScript)" as Rejected
    ActiveDrag --> CommitDrop : Release(Left) 命中匹配 UiDropZone 且脚本未否决
    ActiveDrag --> Rejected : Release(Left) 无目标、禁用阻断、频道/自投失配或脚本否决
    ActiveDrag --> Cancelled : 右键 / Escape / 源或画布失效 / FocusLost / ViewChanged

    CommitDrop --> Idle : 依次派发 Z.onDrop 与 S.onEndDrag(Committed), 销毁预览
    Rejected --> Idle : 派发 S.onEndDrag(Rejected*), 销毁预览
    Cancelled --> SuppressedUntilRelease : 派发 Z.onDropExit(如有) 与 S.onDragCancel, left_down == true
    Cancelled --> Idle : 物理左键已释放或指针表排空

    SuppressedUntilRelease --> SuppressedUntilRelease : 吞没后续 Move (consumed = true)
    SuppressedUntilRelease --> Idle : 吞没匹配 Release(Left) (0 点击 0 投递)
```

1. **物理像素阈值闭式公式**：记 `t_0 = source.drag_threshold_px.unwrap_or(6.0)`，有效阈值为 $\tau_S = 6.0$（当 `!t_0.is_finite()` 时）或 $\max(0.0, t_0)$（有限值）。设 `Press(Left)` 起点窗口物理像素为 $P_0 = [x_0, y_0]$，当前外部 `PointerAction::Move` 位置为 $P = [x, y]$，始终在**宿主窗口物理像素空间**（不乘除 `CanvasScaler` 或 `WorldSpace` 透视缩放）判定欧氏距离：
   $$d = \|P - P_0\|_2 = \sqrt{(x - x_0)^2 + (y - y_0)^2} \ge \tau_S \quad \Longleftrightarrow \quad (x - x_0)^2 + (y - y_0)^2 \ge \tau_S^2$$
2. **`threshold == 0.0` 两阶段结构一致性**：即便 $\tau_S == 0.0$，`Press(Left)` 仍仅登记 `PendingDrag`（不提前触发 `onBeginDrag`、不剥离按钮 `Pressed` 态）；收到首个真实外部 `PointerAction::Move` 时立即升级 `ActiveDrag`（内部 `refresh_pointers` 悬停重算不触发升级）；若未经任何 `Move` 直接 `Release(Left)`，产出 `0` 次拖放回调并正常触发点击。

### 1.3 与标准交互控件及 `ScrollRect` 捕获竞争仲裁

1. **标准控件协同规则**：
   - **`UiSlider` 按压即捕获优先**：同实体或内层命中可交互 `UiSlider`（`slider.interactable && I_eff && B_eff`）时，`SliderPointer` 在 `Press(Left)` 当刻独占捕获，不登记 `PendingDrag`；若 `slider.interactable == false` 而 `UiDragSource` 有效，则正常登记 `PendingDrag`。
   - **`UiButton` / `UiToggle` / `UiInputField` / `UiDropdown` 双轨待命与 `DragCapture` 剥离**：`Press(Left)` 同时登记控件按压与 `PendingDrag`（`UiInputField` 延至未越界 `Release` 再授焦）。若 $d < \tau_S$ 即释放，清除 `PendingDrag`（`0` 拖放事件）并正常触发 `CanvasClick`／翻转／展开／聚焦；一旦 `Move` 越过阈值由 `UiDragSource` 接管，立即调用 `cancel_child(..., CanvasCancelReason::DragCapture)` 释放 `ButtonPointer`、清空 `standard_press` 与 `input_press`（后续即使拖回原按钮上方松开也恒为 **`0` 次点击**）。
2. **`ScrollRect` 捕获竞争策略（`DragScrollConflictPolicy`）**：
   设 `UiDragSource` 位于启用态祖先 `ScrollRect` $R$（阈值 $\tau_R = \max(0.0, R.\text{drag\_threshold\_px})$）子树内：
   - **`SourceWins`（默认）**：`PendingDrag` 期间抑制祖先 `ScrollRect` 抢占；当 $d \ge \tau_S$ 时，`UiDragSource` 以 `DragCapture` 独占捕获并清空 `pending_scrolls`（`0` 滚动位移）。
   - **`AxisSplit`（正交主轴分流）**：若祖先链双轴全开（`horizontal && vertical`），自动回退为 `SourceWins`；若仅开启单轴（$H \oplus V$），在首次达到 $\tau_{\min} = \min(\tau_S, \tau_R)$ 时按窗口增量 `(dx, dy) = (x - x_0, y - y_0)` 裁决一次终身归属：
     - 仅开垂直轴（`!H && V`）：`|dy| > |dx|` 归 `ScrollRect`（发出 `Cancel(ScrollCapture)`，取消按钮与 `PendingDrag`）；`|dx| >= |dy|`（含对角线）归 `UiDragSource`（发出 `Cancel(DragCapture)`，锁定不滚动）；
     - 仅开水平轴（`H && !V`）：`|dx| >= |dy|` 归 `ScrollRect`；`|dy| > |dx|` 归 `UiDragSource`。
   - **`Wheel` 滚轮协同**：`PendingDrag` 收到滚轮滚动时以 `Cancel(Wheel)` 取消待决拖放并转入 `SuppressedUntilRelease`；**`ActiveDrag` 收到滚轮时保持拖放会话不断连**，驱动指针下方 `ScrollRect` 滚动并在同帧重建布局、重算接收区命中（若旧接收区滚走、新接收区滚入，同帧按序派发 `onDropExit -> onDropEnter -> onDropOver`）。

### 1.4 裁剪孔径、`CanvasGroup` 遮挡与重叠接收区四级唯一仲裁

1. **源起点孔径与跨遮罩逃逸**：`Press(Left)` 顶层命中节点 `H_top` 必须通过全部裁剪链（`RectMask2D` 含 `padding`、`UiImage.clip_children` 与 `UiMask` Alpha 孔径），且源实体 $S$ 满足 `source.enabled && source.interactable && I_eff(S) && B_eff(S)`。一旦升级为 `ActiveDrag`，源捕获脱离源裁剪框限制（即使滚轮将源滚出 `ScrollRect` 视口导致 `S.clipped_out == true`，会话依然保持有效），且瞬态预览 `ActiveDragPreview` 强制跳过射线求交（`raycast_target = false`）并逃逸局部 `RectMask2D` 裁剪。
2. **接收区两步求交与顶层硬阻断铁律**：
   - **步骤 ①**：在 `CanvasFrame.nodes` 中按渲染逆序定位跳过预览图元、满足 `raycast_target && B_eff && !clipped_out` 且通过全部 `ClipChain`/`UiMask` 孔径的唯一顶层可见节点 `H_top`（`B_eff == false` 的图层与遮罩孔径外区域自动穿透；`effective_alpha == 0.0` 且 `B_eff == true` 的隐形热区正常命中）。
   - **步骤 ②**：从 `H_top` 沿**同一 `UiCanvas`** 激活父链自内向外检索首个 `zone.enabled == true` 的 `UiDropZone` $Z$：
     - **顶层遮挡硬阻断**：若 `H_top` 同画布父链无启用态 `UiDropZone`（如模态黑幕 `Modal_Blocker` 或普通悬浮面板），射线立即在 `H_top` 终止，**严禁向下穿透命中底层重叠接收区**（松手返回 `RejectedNoTarget`）。
     - **内层嵌套唯一胜出（严禁过滤回退）**：当外层接收区 $Z_{\text{outer}}$ 嵌套内层启用接收区 $Z_{\text{inner}}$（含内嵌无接收区装饰子图元 `Nested_Badge` 向上归属父接收区）时，命中 $Z_{\text{inner}}$ 即终止回溯——即使 $Z_{\text{inner}}$ 处于禁用态、频道不匹配或禁止自投，也固定以 $Z_{\text{inner}}$ 结算拒绝原因，**绝不冒泡回退投递给外层 $Z_{\text{outer}}$**（仅 `Z_inner.enabled == false` 时跳过它继续上溯）。
   - **跨画布与兄弟排序**：跨 `UiCanvas` 按 `(ScreenSpaceOverlay > ScreenSpaceCamera > WorldSpace, sorting_order 降序, -depth, active_preorder 降序)` 选顶层，天然支持跨模式互拖；同画布重叠兄弟按后绘制（`sibling_sort_key` 较大）顶层唯一胜出。
3. **视觉候选与匹配悬停锁存分离（保障守恒不变量）**：
   - 设静态准入谓词 `can_accept_static(S, Z)` 为：`Z` 激活、`zone.enabled && zone.interactable && I_eff(Z) && B_eff(Z)`、`(Z != S || zone.allow_self_drop)`，且 `(zone.accepted_channels.is_empty() || zone.accepted_channels.contains(&session.channel))`。
   - 仅当 `can_accept_static(S, Z) == true` 时，`CanvasRuntime` 将 `Z` 记入匹配悬停槽 `hovered_zone = Some(Z)` 并触发 `onDropEnter / onDropOver / onDropExit`（渲染 `hover_accept_color`）；若 `Z` 因频道失配或禁止自投不满足准入，渲染层对 `Z` 显示 `hover_reject_color` 视觉提示，但 **`hovered_zone` 保持 `None`（接收区四个钩子调用次数严格为 `0`）**，松手时精确分类返回 `RejectedChannelMismatch`、`RejectedSelfDrop` 或 `RejectedDisabledTarget`。
4. **单帧四步调和与八类取消收敛**：每帧 `CanvasRuntime::layout_frame` 按 `① CanvasFrame::rebuild -> ② refresh_pointers（先复核源有效性，失效则触发 Cancel(ReceiverInvalid | CanvasInvalid)；再重算存活会话的 resolve_drop_zone 悬停差集，若顶层接收区在途失活则同帧触发旧区 onDropExit 并穿透触发下层区 onDropEnter）-> ③ 清理失效文本/下拉子会话 -> ④ sync_focus` 串行收敛。在途收到右键按压（`RightClick`）、`Escape` 按键（优先消费不退出 Editor Game 捕获）、源失效（`ReceiverInvalid`）或窗口失焦（`FocusLost`）时，若物理左键仍按住则转入 `SuppressedUntilRelease` 吞没后续 `Move + Release`，杜绝误点击。

---

## 2. 来源与接收区组件字段、瞬态预览与持久化兼容契约

### 2.1 Rust 组件与声明式绑定定义（`<B>` 双态参数化）

对齐 `crates/me-scene/src/canvas_controls.rs` 既有泛型双态模式：运行态 ECS 组件 `UiDragSource = UiDragSourceData<RuntimeCanvasEntityBinding>`、`UiDropZone = UiDropZoneData<RuntimeCanvasEntityBinding>`，归档序列化结构 `SerializedUiDragSource = UiDragSourceData<CanvasEntityBinding>`、`SerializedUiDropZone = UiDropZoneData<CanvasEntityBinding>`：

```rust
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
pub enum DragScrollConflictPolicy {
    #[default]
    SourceWins,
    AxisSplit,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
pub enum DragPreviewMode {
    None,
    #[default]
    CloneSourceGraphic,
    CustomEntity,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[serde(bound(deserialize = "B: Deserialize<'de> + Default"))]
pub enum DragSourceBindingData<B: Send + Sync + 'static> {
    #[default]
    None,
    SetText { #[serde(default)] target: B, #[serde(default)] template: String },
    SetEntityActive { #[serde(default)] target: B, #[serde(default = "default_true")] active_while_dragging: bool },
    SetCanvasGroupAlpha { #[serde(default)] target: B, #[serde(default = "default_dragging_alpha")] dragging_alpha: f32, #[serde(default = "default_one")] idle_alpha: f32 },
    ScriptCallback { #[serde(default)] target: B, #[serde(default)] fn_name: String },
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[serde(bound(deserialize = "B: Deserialize<'de> + Default"))]
pub enum DropZoneBindingData<B: Send + Sync + 'static> {
    #[default]
    None,
    SyncPayloadText { #[serde(default)] target: B, #[serde(default)] template: String },
    SwapOrCopySprite { #[serde(default)] swap_with_source: bool },
    ReparentSourceToZone { #[serde(default)] target_parent: B, #[serde(default = "default_true")] reset_anchored_position: bool },
    SetEntityActive { #[serde(default)] target: B, #[serde(default = "default_true")] active_on_drop: bool },
    ScriptCallback { #[serde(default)] target: B, #[serde(default)] fn_name: String },
}
```

### 2.2 `UiDragSource` 与 `UiDropZone` 字段默认值及清洗表

| 组件与字段名 | 类型 | 默认值 | 合法域、语义与非法值幂等清洗规则 |
| :--- | :--- | :---: | :--- |
| `UiDragSource.enabled` / `interactable` | `bool` | `true` / `true` | 组件启用与交互开关；在途变为 `false` 当帧触发 `DragCancel("ReceiverInvalid")`。 |
| `UiDragSource.channel` | `String` | `"default"` | 拖放频道标识；先 `trim()` 再按 UTF-8 字符边界 `floor_char_boundary(64)` 截断，空串归一为 `"default"`。 |
| `UiDragSource.payload_tag` | `String` | `""` | 业务载荷标签（允许空串）；按 `floor_char_boundary(256)` 安全截断。 |
| `UiDragSource.payload_quantity` | `u32` | `1` | 非负整数载荷数量（`0..=u32::MAX`）。 |
| `UiDragSource.drag_threshold_px` | `Option<f32>` | `None` | `None` 取全局 `6.0 px`；`Some(v)` 有限时钳制 `[+0.0, 256.0]`，`NaN/±Inf` 回退 `None` 并记单次诊断。 |
| `UiDragSource.scroll_conflict_policy` | `DragScrollConflictPolicy` | `SourceWins` | `SourceWins` \| `AxisSplit`。 |
| `UiDragSource.preview_mode` / `preview_entity` | `DragPreviewMode` / `B` | `CloneSourceGraphic` / `Unassigned` | `CustomEntity` 须指向同 `UiCanvas` 存活且含可绘制 `UiImage`/`UiText` 的实体（允许模板自身 `SceneActive(false)` 隐藏）；失效时记单次诊断并运行态无损回退 `CloneSourceGraphic`。 |
| `UiDragSource.preview_alpha` / `preview_offset` | `f32` / `[f32; 2]` | `0.75` / `[0.0, 0.0]` | `preview_alpha` 钳制 `[+0.0, 1.0]`（非有限回退 `0.75`）；`preview_offset` 为画布根平面 Y-up 逻辑偏移（非有限分量独立回退 `+0.0`）。 |
| `UiDragSource.on_drag_event` | `DragSourceBindingData<B>` | `None` | 声明式源动作或脚本回调（`SetText` 支持 `{phase}/{channel}/{tag}/{qty}/{dropCount}/{outcome}/{cancelReason}` 模板替换，不在高频 `"Drag"` 帧刷写）。 |
| `UiDropZone.enabled` / `interactable` | `bool` | `true` / `true` | 总开关与交互开关；`!interactable` 时拒绝接收并施加瞬态 `disabled_color`。 |
| `UiDropZone.accepted_channels` | `Vec<String>` | `vec![]` | **空数组通配任意频道**；非空时逐项 `trim`、64 字节截断、去空去重并限长 `32` 项；若原列表非空但全为空白串，防越权归一为 `vec!["default"]`。 |
| `UiDropZone.allow_self_drop` | `bool` | `false` | 为 `false` 时拒绝 `source == zone` 自投递（结算 `RejectedSelfDrop`）。 |
| `UiDropZone.target_graphic` | `B` | `Unassigned` | 状态色乘算目标 `UiImage`（`Unassigned` 或失效时回退同实体 `UiImage`，无 `UiImage` 时静默跳过）。 |
| `UiDropZone.{normal, hover_accept, hover_reject, disabled}_color` | `[f32; 4]` | `[1,1,1,1]` / `[0.72,1,0.78,1]` / `[1,0.68,0.68,1]` / `[0.55,0.55,0.58,0.65]` | 经 `normalize_state_color` 钳制 `[0.0, 1.0]`；通过渲染提取期瞬态覆盖表乘算，**严禁改写 `World` 中 `UiImage.color` 作者字段**。 |
| `UiDropZone.on_drop_event` | `DropZoneBindingData<B>` | `None` | 声明式落点动作或脚本回调（内置写世界动作仅在脚本未否决、确认为 `Committed` 后提交）。 |

### 2.3 瞬态幽灵预览（`ActiveDragPreview`）、归档升版与 `Play/Stop` 隔离

1. **零 `World` 污染幽灵预览**：`ActiveDragPreview` 纯内存驻留在 `me-ui-bridge` 会话中（**严禁向 `World` 生成临时 `Entity`**，不进 Hierarchy、不触发自动布局、不入场景存档、不写 `TransactionLog`）。每帧最多采集源或模板子树前 `16` 个可见 `UiImage`/`UiText` 图元，`CloneSourceGraphic` 按起拖偏移 `grab_offset = source_plane_center - press_plane_pos` 保持零初跳拾取，经 `project_popup_quad` 在所属 `CanvasRoot` 最顶层绘制（逃逸局部 `RectMask2D`），最终透明度为 $\alpha_{\text{out}} = \operatorname{clamp}(\alpha_{\text{graphic}} \cdot \alpha_{\text{group}} \cdot \alpha_{\text{preview}}, 0.0, 1.0)$。

   sRGB 帧缓冲的实色内点按线性空间混合。以 `D` 表示标准 sRGB 解码、`E` 表示逆变换，则逐通道像素期望为 `round(255 × E(D(source) × α + D(background) × (1 − α)))`。帧缓冲 alpha 按 `α + backgroundAlpha × (1 − α)` 合成，实色幽灵覆盖不透明黑底时，像素 alpha 为 255。DD-01／03 的 Potion 和 DD-05 的 Sword 在该背景上的有效绘制 alpha 均为 `1 × 1 × 0.75`，取整后分别为 `[66,139,225,255]` 和 `[207,152,57,255]`。
2. **参数化归档升版 `N -> N + 1` 与两遍绑定解析**：
   - `EntityRecord` 末尾追加 `#[serde(default, skip_serializing_if = "Option::is_none")] pub ui_drag_source: Option<SerializedUiDragSource>` 与 `pub ui_drop_zone: Option<SerializedUiDropZone>`（未挂载实体 RON 零新增行）。
   - 基于合入时刻主干最新 `SCENE_SCHEMA_VERSION = N`（当前工作区基线 `N = 19`，`b"MSCENE19"`）单调升至 `N + 1`（如 `20`，`b"MSCENE20"`），冻结 `legacy/v{N}.rs` 解码器；`spawn_records` 第一遍分配全部实体建立局部 `stable_id -> Entity` 映射，第二遍对 `preview_entity`、`target_graphic` 及声明式事件 `target` 统一执行 `map_bindings` 解析（Prefab 多实例天然内部隔离）。
3. **Editor 编辑、单事务撤销与 `Play/Stop` 恢复**：
   - 编辑态（`EditorMode::Edit`）冻结拖放会话，Scene 手柄与 UI 锚点编辑零误触；挂载新拖放组件自动补齐 `RectTransform` 时记录 `AddedDependency::RectTransform` 支持对称 `Undo`；删除被引用实体后 `Undo/Redo` 经 `rebind` 100% 重连句柄。
   - 点击 `Stop` 时先调用 `CanvasDragDropSession::reset()` 静默销毁幽灵预览与指针锁存（**不补发写世界回调**），再调用 `restore_scene_snapshot` 与 `rebind_scene_entities` 完整还原作者态层级、属性值、`scene_dirty` 与 `Undo/Redo` 栈。

---

## 3. 拖放事件次序、守恒不变量与零 `serde_json` QuickJS 脚本契约

### 3.1 8 个组件级 ES Module 钩子与两大守恒不变量

原样保留既有 `UiButton`（`onCanvasClick` / `onCanvasAction`）与标准值控件回调零回归。`me-script` 新增根画布路由钩子 `onCanvasDragAction(ctx, fnName, ev)` 及 8 个实例钩子：

- **来源侧 `UiDragSource`（4 个）**：
  1. `onBeginDrag(ctx, ev)`：越过阈值升级 `ActiveDrag` 时调用 **`1` 次`**；调用后重新读取一次 `(channel, payload_tag, payload_quantity)` 并锁定本轮会话 `channel`。
  2. `onDrag(ctx, ev)`：`ActiveDrag` 期间每次外部 `Move` 调用 **`1` 次**（含升级当次 `Move`，严格位于 `onBeginDrag` 之后、首次接收区求交之前；纯 `Wheel` 不触发 `onDrag`）。
  3. `onEndDrag(ctx, ev)`：正常 `Release(Left)` 结束时调用 **`1` 次**（位于匹配的 `Z.onDrop` 之后），`ev.outcome` 取 `"Committed"` | `"RejectedNoTarget"` | `"RejectedDisabledTarget"` | `"RejectedChannelMismatch"` | `"RejectedSelfDrop"` | `"RejectedByScript"`。
  4. `onDragCancel(ctx, ev)`：因外部或失效原因非正常中断且源实体仍存活且启用时调用 **`1` 次**（位于存活悬停区 `Z.onDropExit` 之后），`ev.outcome = "Cancelled"`，`ev.cancelReason` 取 `"ReceiverInvalid"` | `"CanvasInvalid"` | `"Escape"` | `"RightClick"` | `"FocusLost"` | `"Host"` | `"ViewChanged"` | `"ViewUnavailable"`。
- **接收区侧 `UiDropZone`（4 个，仅对满足 `can_accept_static` 的匹配接收区触发）**：
  1. `onDropEnter(ctx, ev)`：首次进入匹配接收区 `Z` 时调用 **`1` 次**（跨匹配区 `A -> B` 严格按 `A.onDropExit -> B.onDropEnter -> B.onDropOver` 排序）。
  2. `onDropOver(ctx, ev)`：每次 `Move` 或 `Wheel` 重命中仍位于匹配区 `Z` 时调用 **`1` 次**（含触发 `onDropEnter` 当次）。
  3. `onDropExit(ctx, ev)`：移出 `Z`、`Z` 在途失能／销毁／遮挡、或会话 `Cancel` 时调用 **`1` 次**；**正常 `Release(Left)` 触发 `Z.onDrop` 时绝不触发 `Z.onDropExit`！**
  4. `onDrop(ctx, ev)`：在匹配区 `Z` 内释放时调用 **`1` 次**（严格先于 `S.onEndDrag`）。采用**脚本否决优先、内置变更后置**：先执行声明式 `ScriptCallback` 与 `Z` 上全部健康脚本槽的 `onDrop`（逻辑与否决：任一回调显式返回 `false` 或抛错／超 `50 ms` 超时，结果置为 `"RejectedByScript"` 并单槽熔断回滚 `StagedOp`，绝不吞物品）；仅当最终确认为 `"Committed"` 时，递增 `Z.drop_count += 1` 并提交 `SyncPayloadText` / `SwapOrCopySprite` / `ReparentSourceToZone` / `SetEntityActive` 内置动作。

> [!IMPORTANT]
> **运行时两大守恒不变量**（Editor 点击 `Stop` 直接销毁会话还原快照除外，且源实体未被 `despawn` 物理删除）：
> - **守恒 A（源终态守恒）**：凡触发 `onBeginDrag`（`1` 次）的会话，必满足 `count(onEndDrag) + count(onDragCancel) == 1`。
> - **守恒 B（接收区配平守恒）**：对任意接收区 `Z`，必满足 `count(onDropEnter) == count(onDrop) + count(onDropExit)`；且禁用、频道失配或禁止自投的接收区上四钩子调用次数恒为 **`0`**。

### 3.2 冻结事件对象 `ev`、宿主 API 与 10 条典型路径真值表

`ev` 直接由 `rquickjs::Object` 栈上构造并递归 `Object.freeze`（零 `serde_json`）：含 `pointerId: number`、`phase: string`、`sourceEntity: EntityId`、`dropZoneEntity: EntityId | null`、`channel: string`、`payloadTag: string`、`payloadQuantity: number`、`windowPos: readonly [number, number]`、`sourceLocalPos: readonly [number, number]`、`dropLocalPos: readonly [number, number] | null`、`dropCount: number`、`outcome: string`、`cancelReason: string | null`。`ctx` 与 `ME` 同步提供 `getDragSource`、`setDragSourceInteractable`、`setDragChannel`、`setDragPayload`、`getDropZone`（含 `acceptedChannels: readonly string[]`）、`setDropZoneInteractable`、`setDropZoneChannels`。

| # | 典型交互序列 | 精确事件派发次序 | 源 `(Beg,Drg,End,Cnl)` | 接收区 `(Ent,Ovr,Ext,Drp)` | 终态 `outcome` / `cancelReason` |
| :---: | :--- | :--- | :---: | :---: | :--- |
| **1** | 阈值内轻点释放（`d < threshold`） | 无拖放回调 -> `UiButton` 正常点击 | `(0, 0, 0, 0)` | `(0, 0, 0, 0)` | 按钮零回归点击 `1` 次 |
| **2** | 拖至空白／越界释放（2 次 `Move`） | `S.Begin -> S.Drag -> S.Drag -> S.End` | `(1, 2, 1, 0)` | `(0, 0, 0, 0)` | `"RejectedNoTarget"` / `null` |
| **3** | 入匹配区 `Z`、区内移动并释放 | `S.Begin -> S.Drag -> S.Drag -> Z.Enter -> Z.Over -> S.Drag -> Z.Over -> Z.Drop -> S.End` | `(1, 3, 1, 0)` | `Z: (1, 2, 0, 1)` | `"Committed"`（无 `Exit`） |
| **4** | 越阈值当步已在 `Z` 内并释放 | `S.Begin -> S.Drag -> Z.Enter -> Z.Over -> Z.Drop -> S.End` | `(1, 1, 1, 0)` | `Z: (1, 1, 0, 1)` | `"Committed"` |
| **5** | 匹配区 `A -> B` 跨区 + `Wheel` + 释放 | `... -> A.Exit -> B.Enter -> B.Over -> B.Over(Wheel) -> B.Drop -> S.End` | `(1, 2, 1, 0)` | `A: (1,1,1,0)`<br/>`B: (1,2,0,1)` | `"Committed"`（`Wheel` 不触发 `S.Drag`） |
| **6** | 掠过禁用区 `Z_off` 与异频道区 `Z_bad` 释放 | `S.Begin -> S.Drag -> S.Drag -> S.End` | `(1, 2, 1, 0)` | `Z_off: (0,0,0,0)`<br/>`Z_bad: (0,0,0,0)` | `"RejectedChannelMismatch"` |
| **7** | 同实体 `allow_self_drop=false` 自投释放 | `S.Begin -> S.Drag -> S.End` | `(1, 1, 1, 0)` | `S_zone: (0,0,0,0)` | `"RejectedSelfDrop"` |
| **8** | `Z.onDrop` 返回 `false`（或抛错熔断） | `S.Begin -> S.Drag -> Z.Enter -> Z.Over -> Z.Drop(false) -> S.End` | `(1, 1, 1, 0)` | `Z: (1, 1, 0, 1)` | `"RejectedByScript"`（`dropCount` 不增） |
| **9** | 悬停 `Z` 时按 `Escape` 后物理松开左键 | `S.Begin -> S.Drag -> Z.Enter -> Z.Over -> Z.Exit -> S.Cancel`（松键被吞） | `(1, 1, 0, 1)` | `Z: (1, 1, 1, 0)` | `"Cancelled"` / `"Escape"` |
| **10** | 悬停 `Z` 时 `Z` 失能，再入 `B` 后 `S` 失能 | `... -> Z.Exit -> S.Drag -> B.Enter -> B.Over -> B.Exit -> S.Cancel` | `(1, 2, 0, 1)` | `Z: (1,1,1,0)`<br/>`B: (1,1,1,0)` | `"Cancelled"` / `"ReceiverInvalid"` |

---

## 4. 原创双分辨率验收夹具与确定性真值规程（`DD-01` 至 `DD-08`）

### 4.1 共享夹具拓扑与 `4` 倍数双分辨率无舍入几何（`assets/canvas-drag-drop/`）

夹具目录包含主场景 `scenes/Main.mscene.ron`（+ `.meta`）、控制脚本 `scripts/DragDropFixtureController.js`（+ `.meta`）及 `repros/dd01..dd05-{720p,540p}.ron`（+ `.meta`）。`Root_Canvas` 采用 `ScreenSpaceOverlay + ScaleWithScreenSize(1280×720)`，全部控件采用纯色 `UiImage`、左上锚点／枢轴 `[0.0, 1.0]`，且所有边界、中心与回放采样点在 `1280×720`（`scale = 1.0`）下均为 **`4` 的整数倍**，乘以 `0.75` 映射至 `960×540`（`scale = 0.75`）后 **100% 落入精确整数像素**，零跨分辨率浮点舍入差异：

| `stable_id` | 实体名称 | `parent / sib` | `1280×720` 物理像素框（中心） | `960×540` 物理像素框（中心） | 核心组件与验收职责 |
| :---: | :--- | :---: | :--- | :--- | :--- |
| `1` / `10` / `11` | `MainCamera2D` / `Root_Canvas` / `Echo_DragStatus` | — | `[0, 0]..[1280, 720]` / 回显栏 `[16, 16]..[1264, 56]` | `[0, 0]..[960, 540]` / `[12, 12]..[948, 42]` | 纯黑清屏 + `1280×720` 缩放根画布 + `DragDropFixtureController.js`（响应 `Key(B/D/I/W)`） |
| `101` | `Source_Potion` | `10 / 1` | `[160, 200]..[240, 280]` (`(200, 240)`) | `[120, 150]..[180, 210]` (`(150, 180)`) | `UiButton` + `UiDragSource(channel="item", tag="hp_potion", qty=3, threshold=Some(6.0), SourceWins, CloneSourceGraphic)` |
| `102` | `Slot_SelfCombo` | `10 / 2` | `[280, 200]..[360, 280]` (`(320, 240)`) | `[210, 150]..[270, 210]` (`(240, 180)`) | `UiDragSource("item")` + `UiDropZone(["item"], allow_self_drop=false)`（自投拒绝） |
| `103` | `Source_TempScroll` | `10 / 3` | `[160, 300]..[240, 380]` (`(200, 340)`) | `[120, 225]..[180, 285]` (`(150, 255)`) | `UiDragSource("item", tag="town_scroll")`（供 `Key(W)` 测在途销毁源实体） |
| `201` | `DropZone_Bag` | `10 / 4` | `[480, 200]..[640, 360]`（左独享 `(520, 280)`） | `[360, 150]..[480, 270]`（左独享 `(390, 210)`） | 先绘制底层兄弟；`UiDropZone(accepted_channels=[])`（空表通配） |
| `202` | `DropZone_Equip` | `10 / 5` | `[560, 200]..[720, 360]`（重叠 `(600, 280)`，右独享 `(680, 280)`） | `[420, 150]..[540, 270]`（重叠 `(450, 210)`，右独享 `(510, 210)`） | 后绘制顶层兄弟；`UiDropZone(accepted_channels=["item"])` |
| `203` | `DropZone_QuestOnly` | `10 / 6` | `[800, 200]..[920, 320]` (`(860, 260)`) | `[600, 150]..[690, 240]` (`(645, 195)`) | `UiDropZone(accepted_channels=["quest"])`（测异频道拒绝） |
| `204` / `205` / `206` | `DropZone_NestedOuter` / `Nested_Badge` / `DropZone_NestedInner` | `10 / 7` 及子节点 | 外 `[960, 200]..[1200, 360]`；徽章 `(1000, 280)`；内 `(1120, 280)` | 外 `[720, 150]..[900, 270]`；徽章 `(750, 210)`；内 `(840, 210)` | `205` 仅挂 `UiImage` 向上归属父 `204`；`206` 内层子 `UiDropZone` 唯一胜出不冒泡 |
| `400`..`403` | `Scroll_Inventory` → `Slot_ScrollSword` | `10 / 8` → `402 / 0` | 视口 `[120, 400]..[360, 600]`；槽初始 `[160, 420]..[320, 500]` (`(240, 460)`) | 视口 `[90, 300]..[270, 450]`；槽初始 `[120, 315]..[240, 375]` (`(180, 345)`) | 垂直 `ScrollRect(RectMask2D, n_y=0.5)` 内嵌 `UiButton + UiDragSource(AxisSplit)` |
| `301` | `Modal_Blocker` | `10 / 9` | `[560, 200]..[720, 360]` (`(640, 280)`) | `[420, 150]..[540, 270]` (`(480, 210)`) | 默认 `SceneActive(false)`；`Key(B)` 激活后作为无接收区顶层遮挡板拦截射线 |

### 4.2 `DD-01` 至 `DD-08` 逐步真值矩阵与后台零残留验收规程

#### 4.2.1 `DD-01..DD-07` 核心逐步真值汇总表

| 夹具编号与验收主题 | 关键输入步序列（`720p`；`540p` 精确 `×0.75`） | 确定性离散事件序列与终态计数断言 |
| :--- | :--- | :--- |
| **`DD-01`：同钮 `< 6px` 保点击 vs `>= 6px` 升级与兄弟重叠投递** | `D1.1..3`: `Press(200,240) -> Move(204,240) -> Release(204,240)`（`4px/3px < 6px`）<br/>`D1.4..8`: `Press(200,240) -> Move(216,240) -> Move(520,280) -> Move(600,280) -> Release(600,280)` | `D1.3`：`CanvasClick(Source_Potion, 1)`，`begin=0`；<br/>`D1.5..8`：`Cancel(DragCapture) -> Potion.Begin(1) -> Bag.Enter(1) -> Bag.Exit(1) -> Equip.Enter(1) -> Equip.Drop(1) -> Potion.End(1, Committed("DropZone_Equip"))`；终态 `Potion(click=1, begin=1, drags=3, end=1, cancel=0)`，`Bag(1,1,1,0)`，`Equip(1,2,0,1)`，`ghost=false`。 |
| **`DD-02`：异频道、父子嵌套、自投拒绝与 `Modal_Blocker` 顶层阻断** | ① 拖入 `QuestOnly(860,260)` 释放；<br/>② 拖经 `Nested_Badge(1000,280)` 滑入 `NestedInner(1120,280)` 释放；<br/>③ 拖动 `Slot_SelfCombo(320->336, 240)` 自释放；<br/>④ `Key(B)` 开遮罩后从 `Bag(520,280)` 滑入 `(600->680, 280)` 释放 | ① `QuestOnly(0,0,0,0)`，`Potion.End(1, RejectedChannelMismatch)`；<br/>② `Outer.Enter(1) -> Outer.Exit(1) -> Inner.Enter(1) -> Inner.Drop(1) -> Potion.End(2, Committed)`（`Outer.drop == 0`）；<br/>③ `SelfCombo` 接收钩子全 `0`，`End(1, RejectedSelfDrop)`；<br/>④ `Modal_Blocker` 阻断：`Bag.Enter(1) -> Bag.Exit(1) -> Potion.End(3, RejectedNoTarget)`，`Equip(0,0,0,0)`。 |
| **`DD-03`：空白释放、负坐标／超右底越界释放与后续点击恢复** | ① 拖至空白 `(420,240)` 释放；<br/>② 入 `Bag(520,280)` -> 移出左界 `(-40,240)` -> 移至超右下 `(1320,760)` 释放；<br/>③ 点击 `(200,240)` | ① `Potion.End(1, RejectedNoTarget)`，`ghost=false`；<br/>② `(-40,240)` 触发 `Bag.Exit(1)` 保持捕获，`(1320,760)` 释放触发 `Potion.End(2, RejectedNoTarget)`；<br/>③ 紧接短按立即触发 `CanvasClick(Source_Potion, 1)`，零残留抑制锁存。 |
| **`DD-04`：在途接收区失活穿透 + 源失能／实体销毁安全抑制** | ① 悬停重叠区 `(600,280)` 命中顶层 `Equip` -> `Key(D)` 失活 `Equip`；<br/>② `Key(I)` 禁用 `Potion.interactable=false` -> 残余 `Move+Release`；<br/>③ 拖 `TempScroll` 入 `Bag` -> `Key(W)` 销毁源实体 -> 残余 `Move+Release` | ① `Key(D)` 同帧触发 **`Equip.Exit(1) -> Bag.Enter(1) -> Bag.Over(1)`**（保持 `ActiveDrag`）；<br/>② `Key(I)` 同帧触发 `Cancel(ReceiverInvalid) -> Bag.Exit(1) -> Potion.Cancel(1)`，进入 `SuppressedUntilRelease` 吞没残余 `Move+Release`（`0` 点击）；<br/>③ `Key(W)` 触发 `Cancel(ReceiverInvalid) -> Bag.Exit(2) -> DragAbort(<despawned>)`（跳过已死源回调，零崩溃）并吞没残余释放。 |
| **`DD-05`：`ScrollRect` `AxisSplit` 正交分流与跨 `RectMask2D` 逃逸投递** | ① 在 `Slot_ScrollSword(240,460)` 竖拖 `(240,480)` 再拖回释放；<br/>② 横拖 `(260,460)` -> 越出 `RectMask2D` 至 `(400,460)` -> 入 `Equip(680,280)` 释放 | ① 竖拖 `|dy|>|dx|` 发出 `Cancel(ScrollCapture)`，列表滚动 `20 px`，`Sword(click=0, begin=0)`；<br/>② 横拖 `|dx|>=|dy|` 发出 `Cancel(DragCapture) -> Sword.Begin(1)`（滚动锁定 `n_y=0.50`）；在遮罩外 `(400,460)` 幽灵预览完整可见（像素非纯黑），最终 `Equip.Drop(1) -> Sword.End(1, Committed)`。 |
| **`DD-06`：`.mscene.ron` / `.mscene.bin` 保存重开与旧档零回归** | 连续两次保存重载 `.mscene.ron`、导出重载 `.mscene.bin`、半途拖拽抓快照、加载历史 `v18/v19` Canvas 场景 | 二次保存 RON `SHA-256` `100%` 一致；`.mscene.bin` 回放 `dd01` `CanvasTrace` `0` 差异；瞬态幽灵不入档（实体数恒为 `16`）；既有旧场景像素与 `CanvasTrace` 逐字节零变动。 |
| **`DD-07`：Editor `Play -> 投递 + 半途悬停 -> Stop -> 二次 Play`** | 编辑态 `Undo` 留栈 -> `Play` 投递改值 + 半途悬停按住左键不放 -> 直接 `Stop` -> `Redo/Undo` -> 二次 `Play` 首点 | `Stop` 瞬间静默清除幽灵与 `left_down` 锁存（不补发回调），还原作者值、`scene_dirty == false`、编辑视口像素 `±0` 一致且 `Redo/Undo` 有效；二次 `Play` 计数全归零，首次点击立即产出 `Potion.click == 1`。 |

#### 4.2.2 `DD-08`：`CanvasTrace` 对账格式与零 GB 残留后台验收脚本

`CanvasTrace` 仅在存在拖放组件或会话非 `Idle` 时输出拖放行（历史无拖放场景 `0` 新增行），离散行完全不含物理像素坐标以保证 `720p` 与 `540p` 逐字符全等：

```text
Canvas cancel: reason=<DragCapture|ScrollCapture|ReceiverInvalid|Wheel|Host|ViewChanged|ViewUnavailable>
Canvas drag-begin: source="<SceneName>" channel="<channel>" tag="<payload_tag>" qty=<u32> count=<u32>
Canvas drop-enter: target="<SceneName>" source="<SceneName>" channel="<channel>" count=<u32>
Canvas drop-exit: target="<SceneName>" source="<SceneName>" count=<u32>
Canvas drop: target="<SceneName>" source="<SceneName>" channel="<channel>" tag="<payload_tag>" qty=<u32> count=<u32>
Canvas drag-end: source="<SceneName>" outcome=<Committed|RejectedNoTarget|RejectedDisabledTarget|RejectedChannelMismatch|RejectedSelfDrop|RejectedByScript> target=<None|"<SceneName>"> count=<u32>
Canvas drag-cancel: source="<SceneName>" reason=<ReceiverInvalid|CanvasInvalid|Escape|RightClick|FocusLost|Host|ViewChanged|ViewUnavailable> count=<u32>
Canvas drag-abort: source="<despawned>" reason=ReceiverInvalid
Canvas drag-step: step=<index> capture=<Idle|ButtonPending|DragCapture|ScrollCapture|SuppressedUntilRelease> active_source=<None|"<SceneName>"> hover_target=<None|"<SceneName>"> ghost_visible=<true|false> begins=<u32> drops=<u32> ends=<u32> cancels=<u32>
Canvas drag-source: step=<index> entity="<SceneName>" enabled=<true|false> begins=<u32> drags=<u32> ends=<u32> cancels=<u32>
Canvas drop-zone: step=<index> entity="<SceneName>" enabled=<true|false> hovered=<true|false> enters=<u32> overs=<u32> exits=<u32> drops=<u32>
```

批次验证执行以下无窗口自清理 PowerShell 规程（若需人工调用 `view_image` 抽检截图，必须先降采样至长边 `<= 1024 px` 且体积 `<= 250 KB`；`finally` 块强制销毁全部临时目录与抓帧 PNG）：

```powershell
#Requires -Version 7.0
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

$RepoRoot  = (Resolve-Path 'G:\work\github\MEgine').Path
$RunId     = [guid]::NewGuid().ToString('N').Substring(0, 12)
$StageRoot = Join-Path ([System.IO.Path]::GetTempPath()) "mengine-drag-drop-qa-$RunId"

try {
    Push-Location $RepoRoot
    New-Item -ItemType Directory -Force -Path "$StageRoot/editor", "$StageRoot/player" | Out-Null

    python scripts/check-arch.py
    if ($LASTEXITCODE -ne 0) { throw "check-arch failed" }
    npm run check:asset-meta
    if ($LASTEXITCODE -ne 0) { throw "check:asset-meta failed" }

    cargo test --locked -p me-ui -p me-scene -p me-ui-bridge -p me-script -- drag_drop
    if ($LASTEXITCODE -ne 0) { throw "drag_drop unit tests failed" }
    cargo build --locked --release -p me-editor -p me-player
    if ($LASTEXITCODE -ne 0) { throw "release build failed" }

    .\target\release\me-editor.exe --nographics --verify-canvas-drag-drop "$StageRoot/editor" | Out-Null
    if ($LASTEXITCODE -ne 0) { throw "me-editor verify-canvas-drag-drop failed" }

    $tracePattern = '^Canvas (focus|click|cancel|drag-begin|drop-enter|drop-exit|drop|drag-end|drag-cancel|drag-abort|drag-step|drag-source|drop-zone|text):'
    foreach ($case in @('dd01', 'dd02', 'dd03', 'dd04', 'dd05')) {
        .\target\release\me-player.exe --project . --scene assets/canvas-drag-drop/scenes/Main.mscene.ron --width 1280 --height 720 --canvas-event-script "assets/canvas-drag-drop/repros/$case-720p.ron" --headless-capture "$StageRoot/player/$case-720p.png" | Set-Content "$StageRoot/player/$case-720p.log"
        .\target\release\me-player.exe --project . --scene assets/canvas-drag-drop/scenes/Main.mscene.ron --width 960 --height 540 --canvas-event-script "assets/canvas-drag-drop/repros/$case-540p.ron" --headless-capture "$StageRoot/player/$case-540p.png" | Set-Content "$StageRoot/player/$case-540p.log"

        $p720 = Select-String -Path "$StageRoot/player/$case-720p.log" -Pattern $tracePattern | ForEach-Object { $_.Line }
        $p540 = Select-String -Path "$StageRoot/player/$case-540p.log" -Pattern $tracePattern | ForEach-Object { $_.Line }
        $e720 = Select-String -Path "$StageRoot/editor/$case-720p.log" -Pattern $tracePattern | ForEach-Object { $_.Line }
        if (Compare-Object $p720 $p540) { throw "720p vs 540p trace mismatch on $case" }
        if (Compare-Object $e720 $p720) { throw "Editor vs Player trace mismatch on $case" }
    }
}
finally {
    Pop-Location -ErrorAction SilentlyContinue
    if (Test-Path -LiteralPath $StageRoot) {
        Remove-Item -LiteralPath $StageRoot -Recurse -Force -ErrorAction SilentlyContinue
    }
}
```
