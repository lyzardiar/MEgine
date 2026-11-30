# Canvas 悬停提示与延迟显示规格

- **文档路径**：`docs/designs/canvas-tooltip.md`
- **关联任务**：`task_42ee196e`
- **状态**：Approved Specification（供程序实现、界面设计与批次验收执行）
- **所属分期**：[unity-capability-roadmap.md](unity-capability-roadmap.md) Phase 2C（Canvas 瞬态悬停提示、延迟计时、视口四边避让与多源取消闭环）
- **上游对齐基线**：`scripts/check-arch.py` · `scripts/check-frost-asset-meta.py` · [canvas-render-modes-and-input.md](canvas-render-modes-and-input.md) · [canvas-mask-scroll-input.md](canvas-mask-scroll-input.md) · [canvas-image-mask.md](canvas-image-mask.md) · [canvas-group.md](canvas-group.md) · [canvas-safe-area.md](canvas-safe-area.md) · [canvas-drag-drop.md](canvas-drag-drop.md) · `crates/me-ui/src/{dropdown_layout.rs, rect_layout.rs, text.rs}` · `crates/me-scene/src/{canvas.rs, canvas_controls.rs, format.rs, canvas_transaction.rs}` · `crates/me-ui-bridge/src/{canvas.rs, canvas_dropdown.rs, canvas_draw.rs, canvas_input.rs, canvas_replay.rs, canvas_replay_trace.rs}` · `crates/me-player/src/{canvas.rs, canvas_events.rs}`
- **写作准则**：ASD-STE100（主动语态、单句单一规则、受控术语、零歧义）

---

## 0. 设计目标与跨子系统统一契约

本规格基于现有 Canvas 命中测试（`hit_test_detail`）、多层裁剪链（`RectMask2D`、`UiImage.clip_children`、`UiMask`）、`CanvasGroup` 与瞬态顶层浮层投影（`project_popup_quad`），定义悬停提示组件（`UiTooltipTrigger`）、悬停来源解析、四态毫秒延迟状态机、同源鼠标移动、相邻目标快速切换、提示气泡双模式定位与视口四边避让，以及滚动、按压捕获、失焦和来源销毁时的即时取消规则。

全篇强制锁定以下六项核心契约：

1. **旧场景零回归与零字节差异兼容**：未挂载 `UiTooltipTrigger` 的既有场景与控件默认不产生任何悬停提示行为；旧 `.mscene.ron` 加载后 `ui_tooltip == None`，往返保存保持 **`0` 字节差异**；二进制归档按合入基线执行 `N -> N + 1` 参数化升版。
2. **两步悬停来源解析与气泡自身零射线阻挡**：悬停命中严格遵守全部祖先 `RectMask2D`、`UiImage.clip_children`、`UiMask` 透明孔径与 `CanvasGroup.effective_blocks_raycasts`（裁剪框外与透明孔内不触发提示）；命中后沿同画布激活父链上溯定位最近启用态 `UiTooltipTrigger`（子标签／图标不打断父按钮悬停，无触发器的上层遮挡面板硬阻断下层穿透）；瞬态提示气泡自身固定不参与 `hit_test`（`raycast_target = false`），杜绝光标靠近气泡引发进出震荡。
3. **四态毫秒计时与热切换宽限窗**：定义 `Hidden`（冷态）$\to$ `Pending`（默认冷延迟 `500 ms`，延迟前离开立即归零，同源内移动更新候选坐标而不重置已累计毫秒数）$\to$ `Open`（显示态）$\to$ `WarmGrace`（默认 `300 ms` 跨缝热宽限窗）。从 `Open(S_1)` 直接滑入相邻 `S_2` 或在 `<= 300 ms` 宽限窗内进入 `S_2` 均以 **`0 ms` 零延迟**即时切换至 `Open(S_2)`；离开超过 `300 ms` 退回冷态 `Hidden`。
4. **双锚点定位与视口四边闭式避让**：零 ECS 布局求解器 `TooltipLayout::solve` 支持 `CursorOffset`（光标偏移）与 `TargetEdge`（目标四边）两种模式，在画布有效可见安全框（向内留出 `8.0` 逻辑边距）内执行超界对侧翻转与四边硬钳制，确保气泡在左、右、上、下四边及四角均 100% 完整落于可见区内。
5. **跨遮罩顶层逃逸绘制与独立可读透明度**：提示气泡在所属 `CanvasRoot` 的全部常规节点与全部 `UiMask` `MaskPop` 结束（`stencil_depth = 0`）后经 `project_popup_quad` 置顶提交，完整逃逸宿主所在的窄工具栏或 `ScrollRect` 裁剪框；当禁用按钮（`show_when_disabled == true`）或半透明宿主触发提示时，气泡自身保持独立不透明度 `1.0` 确保文本清晰可读（仅当宿主 `effective_alpha <= 0.0` 全隐时抑制触发）。
6. **多源即时硬取消（零悬垂残留）**：任意鼠标按键按下、按钮／滑块／滚动拖拽／拖放／展开下拉框捕获、`Wheel` 滚轮或 `ScrollRect` 偏移变化、键盘／文本输入、`FocusLost` 失焦、零尺寸视口挂起、宿主被完全裁空（`clipped_out`）以及来源失活或 `despawn` 销毁，均在**同一帧**立即清零至冷态 `Hidden`（同步清空 `WarmGrace`）。

---

## 1. 模块切分、`UiTooltipTrigger` 组件字段与悬停计时仲裁契约

### 1.1 架构门禁边界与模块职责切分（`scripts/check-arch.py`）

鉴于 `crates/me-ui-bridge/src/canvas_input.rs`（`549` 行）、`crates/me-scene/src/format.rs`（`559` 行）及 `crates/me-scene/src/transaction.rs`（`803` 行）处于行数高水位，所有新增逻辑拆入独立子模块，严格遵守单文件 `<= 600` 行软上限、`me-ui` 物理零 ECS 及全链路热路径零 `serde_json` 门禁：

| 所属 Crate | 新增／修改模块路径 | 单文件行数预算 | 模块核心职责边界 |
| :--- | :--- | :---: | :--- |
| **`me-ui`** | 新增 `src/tooltip_layout.rs`；扩展 `src/lib.rs` | `<= 220` 行 | 物理零 ECS、零 `serde_json`。定义 `TooltipAnchorMode`、`TooltipPlacementSide`、`TooltipResolvedPlacement`、参数净化纯函数与 `TooltipLayout::solve` 四边翻转钳制闭式算法。 |
| **`me-scene`** | 新增 `src/canvas_tooltip.rs`、`src/format/legacy/v{N}.rs`<br>微调 `src/{canvas_transaction.rs, format.rs, lib.rs}` | 新增 `<= 200` 行<br>`format.rs <= 575` 行 | 定义 `UiTooltipTrigger` 组件；在 `EntityRecord` 增加 `ui_tooltip` 可选字段；执行 `MSCENE` 参数化 `N -> N + 1` 升版；在 `CanvasComponentEdit` 增加 `Tooltip(Option<UiTooltipTrigger>)` 单事务撤销变体（`transaction.rs` 零净增行）。 |
| **`me-ui-bridge`** | 新增 `src/canvas_tooltip.rs`<br>薄委托接入 `src/{canvas_input.rs, canvas_draw.rs, canvas_replay_trace.rs, lib.rs}` | 新增 `<= 360` 行<br>`canvas_input.rs <= 575` 行 | 维护每视图 `CanvasTooltipState` 四态毫秒计时器、两步悬停来源解析、输入／滚动／失焦／销毁即时取消、`reconcile` 同帧对账、跨遮罩顶层图元生成及 `CanvasTrace` 观测输出。 |
| **`me-script`** | 新增 `src/tooltip_api.rs`；微调 `src/{host_api.rs, codegen.rs}` | 新增 `<= 160` 行 | 零 `serde_json` 暴露 `ctx.getTooltipText` / `ctx.setTooltipText`（运行期派生文本覆写，不污染作者组件或场景脏标）与 `@mengine/sdk` `.d.ts` 声明。 |
| **`me-editor`** | 新增 `src/{inspector_tooltip_ui.rs, headless_canvas/tooltip.rs}`<br>薄委托接入 `src/{canvas_menus.rs, inspector_2d.rs, headless_canvas.rs}` | 新增各 `<= 300` 行 | 提供 `Component > UI > Tooltip Trigger` 挂载入口、Inspector 字段检视与单步撤销、`Play / Stop` 瞬态清理及 `--nographics --verify-canvas-tooltip` 后台验证器。 |
| **`me-player`** | 扩展 `src/canvas_events.rs` | `<= 320` 行 | 在 `Checkpoint` 新增可选 `tooltip` 断言字段，校验独立 Player 回放中每帧提示状态、来源名、放置方向与屏幕像素框。 |

---

### 1.2 `UiTooltipTrigger` 组件定义、默认值与旧档兼容契约

`crates/me-ui/src/tooltip_layout.rs` 定义布局枚举，`crates/me-scene/src/canvas_tooltip.rs` 定义可持久化作者组件 `UiTooltipTrigger`（公开重导出类型别名 `pub type SerializedUiTooltipTrigger = UiTooltipTrigger;`）：

```rust
pub const DEFAULT_TOOLTIP_DELAY_MS: u32 = 500;
pub const MAX_TOOLTIP_DELAY_MS: u32 = 60_000;
pub const TOOLTIP_WARM_GRACE_MS: u32 = 300;
pub const DEFAULT_TOOLTIP_MAX_WIDTH: f32 = 320.0;
pub const MIN_TOOLTIP_MAX_WIDTH: f32 = 64.0;
pub const MAX_TOOLTIP_MAX_WIDTH: f32 = 2048.0;
pub const TOOLTIP_VIEWPORT_MARGIN: f32 = 8.0;
pub const TOOLTIP_PADDING: [f32; 2] = [10.0, 8.0];
pub const TOOLTIP_FONT_SIZE: f32 = 16.0;
pub const TOOLTIP_LINE_HEIGHT_SCALE: f32 = 1.25;

#[derive(
    Clone, Copy, Debug, Default, Eq, PartialEq, Hash,
    Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize,
)]
pub enum TooltipAnchorMode {
    #[default]
    CursorOffset,
    TargetEdge,
}

#[derive(
    Clone, Copy, Debug, Default, Eq, PartialEq, Hash,
    Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize,
)]
pub enum TooltipPlacementSide {
    #[default]
    Bottom,
    Top,
    Right,
    Left,
}

#[derive(
    Component, Clone, Debug, PartialEq,
    Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize,
)]
#[require(RectTransform)]
#[serde(default)]
pub struct UiTooltipTrigger {
    pub enabled: bool,
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub delay_ms: Option<u32>,
    pub anchor_mode: TooltipAnchorMode,
    pub preferred_side: TooltipPlacementSide,
    pub offset: [f32; 2],
    pub follow_cursor: bool,
    pub max_width: f32,
    pub show_when_disabled: bool,
}

impl Default for UiTooltipTrigger {
    fn default() -> Self {
        Self {
            enabled: true,
            text: String::new(),
            delay_ms: None,
            anchor_mode: TooltipAnchorMode::CursorOffset,
            preferred_side: TooltipPlacementSide::Bottom,
            offset: [16.0, 20.0],
            follow_cursor: false,
            max_width: DEFAULT_TOOLTIP_MAX_WIDTH,
            show_when_disabled: true,
        }
    }
}
```

| 字段名 | 类型 | 默认值 | 运行态净化与精确语义契约 |
| :--- | :---: | :---: | :--- |
| `enabled` | `bool` | `true` | 组件总开关。为 `false` 时不响应悬停；若当前正显示该来源提示，当帧立即取消回 `Hidden`。 |
| `text` | `String` | `""` | 作者提示正文（上限 `4096` UTF-8 字节）。当有效文本满足 `effective_text.trim().is_empty()` 时视为无内容，不进入 `Pending` 或 `Open`（严禁弹出空白边框气泡）。 |
| `delay_ms` | `Option<u32>` | `None` | 冷启动悬停等待毫秒数。`None` 采用全局默认 `500 ms`；`Some(v)` 静默钳制至 `0..=60_000`（`Some(0)` 在悬停首帧即进入 `Open`）。 |
| `anchor_mode` | `TooltipAnchorMode` | `CursorOffset` | `CursorOffset` 相对开启时刻光标位置偏移；`TargetEdge` 相对宿主在根画布平面上的包围盒四边居中对齐。 |
| `preferred_side` | `TooltipPlacementSide` | `Bottom` | `TargetEdge` 模式下的首选弹出侧（`Bottom \| Top \| Right \| Left`）；超界时按 §2.2 自动翻转至对侧。 |
| `offset` | `[f32; 2]` | `[16.0, 20.0]` | 逻辑单位偏移：非有限分量回退默认并钳制至 `[0.0, 512.0]`。`CursorOffset` 下 `[dx, dy]` 为光标右下方正偏移（向上翻转时垂直间距固定取 `min(dy, 12.0)` 以防远离光标）；`TargetEdge` 下取 `gap = offset[0]` 为气泡与宿主外缘的法向间隙。 |
| `follow_cursor` | `bool` | `false` | 仅对 `CursorOffset` 生效：`false` 在进入 `Open` 帧锁死光标基准点使气泡静止易读；`true` 在同源内每次外部 `Move` 时实时重算气泡位置。 |
| `max_width` | `f32` | `320.0` | 气泡内容折行前最大外框逻辑宽度；非有限值回退 `320.0`，有限值静默钳制至 `[64.0, 2048.0]`。 |
| `show_when_disabled` | `bool` | `true` | 当宿主控件 `interactable == false` 或 `CanvasGroup.effective_interactable == false` 时是否仍允许显示提示（默认 `true`，支持向玩家解释按钮置灰原因；设为 `false` 时仅在完全可交互态触发）。 |

**持久化与旧场景兼容规则**：
1. `EntityRecord` 末尾追加 `#[serde(default, skip_serializing_if = "Option::is_none")] pub ui_tooltip: Option<UiTooltipTrigger>`。
2. 所有历史 `.mscene.ron` 与 `.mprefab.ron` 经 `#[serde(default)]` 解析为 `ui_tooltip: None`；未挂载 `UiTooltipTrigger` 的场景执行往返保存时保持 **`0` 字节差异**。
3. 二进制归档按合入主线当刻的实时 `SCENE_SCHEMA_VERSION = N`（当前主线为 `N = 19` / `MSCENE19`）参数化升至 `N + 1`（`MSCENE20`），并在 `crates/me-scene/src/format/legacy/v{N}.rs` 冻结前一版结构补齐 `ui_tooltip: None`。

---

### 1.3 两步悬停来源解析、裁剪孔径与遮挡／禁用准入矩阵

悬停提示仅响应主鼠标指针（`MOUSE_POINTER_ID = 0`）的窗口内位置样本，不因纯触摸点击或无位置事件滞留长驻气泡。给定物理坐标 $P = [x, y]$，系统按两步纯只读规则解析当前悬停来源 `resolve_hover_source(frame, world, P) -> Option<CanvasReceiver>`：

1. **步骤 1（顶层可见命中节点 `H_top`）**：
   - 调用 `frame.hit_test_detail(P)`，在全部活动 `CanvasRoot`（按 `ScreenSpaceOverlay > ScreenSpaceCamera > WorldSpace`、`sorting_order` 降序、层级后序）中查找首个满足以下全部条件的节点 `H_top`：
     - `node.raycast_target == true`；
     - `node.effective_group.effective_blocks_raycasts == true`（`B_eff == true`；`B_eff == false` 的装饰层自动穿透）；
     - `!node.clipped_out && node.local_from_plane.is_some()`；
     - 点 $P$ 严格落入 `H_top` 自身的绘制矩形以及全部祖先 `RectMask2D`（含 `padding`）、`UiImage.clip_children` 与 `UiMask` 有效非透明孔径（$A_{\text{tex}} > 0 \land A_{\text{tex}} \ge \tau$）交集内。
   - **裁剪抑制推论**：若宿主按钮有一半滚出 `ScrollRect` / `RectMask2D` 视口或被 `UiMask` 透明孔裁掉，当指针停留在被裁掉的不可见区域或透明孔内时，`hit_test_detail(P)` 不会命中该宿主，故**绝不触发提示**；若指针停留在未裁掉的可见半边，则正常命中并由顶层逃逸通道完整显示气泡。
   - **气泡自身零阻挡**：瞬态提示气泡仅在 `append_primitives` 渲染尾段生成绘制图元，不写入 `CanvasFrame.nodes`，永不拦截 `hit_test_detail`。
2. **步骤 2（同画布父链上溯与顶层遮挡硬阻断）**：
   - 从 `H_top.entity` 开始，沿**同一 `UiCanvas`**（`H_top.canvas`）的激活父链（`ParentEntity`）自内向外检索首个挂载了 `UiTooltipTrigger` 且 `trigger.enabled == true` 的实体 $S$：
     - **同宿主子件聚合**：按钮内部的图标 `UiImage` 或标签 `UiText` 即使开启 `raycast_target = true`，只要自身未挂独立启用态 `UiTooltipTrigger`，均确定性上溯归属至父按钮 $S$；指针在按钮底板与按钮文字间来回移动时，解析出的 `source.entity` 恒为 $S$，**绝不闪烁或重置计时器**。
     - **嵌套触发器内层优先**：若父面板 $S_{\text{outer}}$ 与子徽章 $S_{\text{inner}}$ 均挂载启用态 `UiTooltipTrigger`，指针移入 $S_{\text{inner}}$ 时命中更近的 $S_{\text{inner}}$，移回父面板空白处切换为 $S_{\text{outer}}$。
     - **上层无触发器遮挡硬阻断**：若 `H_top` 属于上层模态遮罩、弹出菜单（含展开态 `OpenDropdownState`）或无 `UiTooltipTrigger` 的悬浮面板，父链检索到达 `H_top.canvas` 根后立即终止并返回 `None`，**严禁向下穿透触发被遮挡底层按钮的悬停提示**。
3. **宿主可见性与禁用态准入条件**：
   设候选实体 $S$ 在 `frame` 中对应节点为 `node_S`，仅当同时满足下列四项条件时返回 `Some(CanvasReceiver { entity: S, canvas: H_top.canvas })`，否则返回 `None`：
   - `!effective_text(S).trim().is_empty()`；
   - `node_S.effective_group.effective_alpha > 0.0` 且 `node_S.effective_group.effective_blocks_raycasts == true`（全透明 `alpha == 0.0` 隐藏组不弹出幽灵提示）；
   - `!node_S.clipped_out`（且 `frame.clipped_screen_rect(S)` 面积 `> 0`）；
   - 若 `!trigger.show_when_disabled`，额外要求 `node_S.effective_group.effective_interactable == true` 且 $S$ 上挂载的交互组件（`UiButton` / `UiToggle` / `UiSlider` / `UiDropdown` / `UiInputField`）满足 `interactable == true`。

---

### 1.4 四态毫秒计时状态机、热切换宽限窗与多源取消仲裁

```mermaid
stateDiagram-v2
    [*] --> Hidden
    Hidden --> Pending : Move 命中有效源 S (delay > 0)
    Hidden --> Open : Move 命中有效源 S (delay == 0)

    Pending --> Pending : 同源 S 内 Move (更新 anchor_pos, 保留 elapsed_ms)
    Pending --> Pending : StepMs 推进且 elapsed_ms < delay_ms
    Pending --> Open : StepMs 推进达到 elapsed_ms >= delay_ms
    Pending --> Hidden : 未满延迟移至 None (0 帧闪现)
    Pending --> Pending : 未满延迟移至另一源 S2 (重置 elapsed_ms = 0, 取 S2 delay)
    Pending --> Open : 未满延迟移至 S2 且 S2 delay == 0

    Open --> Open : 同源 S 内 Move (follow_cursor ? 更新坐标 : 锁定原坐标)
    Open --> Open : 直接移入另一有效源 S2 != S (0ms 即时热切换!)
    Open --> WarmGrace : 移至空白区 None (隐藏气泡, 启动 300ms 宽限倒计时)

    WarmGrace --> Open : remaining_ms > 0 期间移入任意有效源 S2 (0ms 即时打开!)
    WarmGrace --> WarmGrace : 空白区内 Move 或 StepMs 后 remaining_ms > 0
    WarmGrace --> Hidden : StepMs 耗尽 remaining_ms == 0 (退回冷态)

    Pending --> Hidden : 硬取消 (Press / 捕获 / Wheel / 滚动 / 键盘 / FocusLost / 源失效或销毁)
    Open --> Hidden : 硬取消 (Press / 捕获 / Wheel / 滚动 / 键盘 / FocusLost / 源失效或销毁)
    WarmGrace --> Hidden : 硬取消 (Press / 捕获 / Wheel / 滚动 / 键盘 / FocusLost / 视口挂起)
```

#### 1.4.1 时钟推进与四态精确转换规则

`CanvasTooltipState` 内部使用整数毫秒累加器（无浮点累积误差）：
- **实时宿主帧**：将单调帧间隔 `dt_ms = (time.delta_seconds.max(0.0) * 1000.0).round() as u64`（单帧上限钳制 `<= 250 ms` 防断点恢复暴冲）推进计时器。
- **无头回放脚本（`CanvasEvent::StepMs(ms)`）**：精确推进 `u64::from(ms)` 毫秒，跨平台 100% 确定。
- **五条核心转换真值**：
  1. **延迟前提前离开（零闪现）**：处于 `Pending { source: S, elapsed_ms }` 且 `elapsed_ms < required_ms` 时，若指针移至空白区 `None` 或视口外，状态当即回到冷态 `Hidden`（`elapsed_ms` 清零，不进入 `WarmGrace`）。
  2. **同源内部移动不饿死计时**：处于 `Pending` 期间，指针在同一源 $S$ 内部发生任意次 `Move(P')`，刷新待开启光标基准点 `anchor_pos = P'`，**保留已累积的 `elapsed_ms` 继续累加**，一旦累计达到 `required_ms`（默认 `500 ms`）立即切入 `Open`。
  3. **`Pending` 跨源切换重置冷延迟**：处于 `Pending(S_1)`（尚未打开过任何提示）时直接移入另一源 $S_2 \ne S_1$，切换为 `Pending { source: S_2, elapsed_ms: 0, required_ms: delay(S_2), anchor_pos: P }`（若 `delay(S_2) == 0` 则直接进入 `Open(S_2)`）。
  4. **相邻目标 `0 ms` 即时热切换**：处于 `Open(S_1)` 时，`Move(P)` 直接命中另一有效源 $S_2 \ne S_1$，无需等待 $S_2$ 的 `delay_ms`，**当帧（`0 ms`）** 直接切换至 `Open { source: S_2, anchor_pos: P }` 并按 $S_2$ 重新测量与排版。
  5. **`300 ms` 跨缝宽限窗（`TOOLTIP_WARM_GRACE_MS = 300`）**：处于 `Open(S_1)` 时，`Move(P)` 离开 $S_1$ 落入两相邻按钮之间的空白缝隙 `None`，气泡当帧立即隐藏并转入 `WarmGrace { remaining_ms: 300 }`：
     - 若在 `remaining_ms > 0`（即离开时间 `< 300 ms`，注：恰好耗尽 `remaining_ms = 300 - dt == 0` 时当刻即退回 `Hidden`）期间移入任意有效源 $S_2$（含重回 $S_1$），以 **`0 ms` 零延迟**立即进入 `Open { source: S_2, anchor_pos: P }`；
     - 一旦空白区停留累计 `>= 300 ms` 使 `remaining_ms == 0`，状态退回冷态 `Hidden`，此后再次悬停任何目标重新执行完整冷延迟（默认 `500 ms`）。

#### 1.4.2 输入竞争与生命周期硬取消矩阵（全部清零回冷态 `Hidden`）

| 触发类别 | 具体事件或状态谓词 | 当帧动作与 `WarmGrace` 处置 | 后续重新触发条件 |
| :--- | :--- | :--- | :--- |
| **1. 指针按压与捕获** | 任一鼠标键 `Press(Left \| Right \| Middle)`；或存在活动 `ButtonPointer`、`SliderPointer`、`ScrollRect` 拖拽、`UiDragSource`（`PendingDrag / ActiveDrag`）、展开态 `OpenDropdownState` | 立即回冷态 **`Hidden`**（`warm = 0`），且在按住／模态期间置抑制锁存 `suppressed_by_capture = true` | 全部按键释放且模态关闭后，当前悬停源重新从 `elapsed_ms = 0` 冷计时（若点击激活了原按钮，须移出再移入或移动光标后重新冷计时，防点击后原地立即复弹遮挡视线）。 |
| **2. 滚轮与内容滚动** | 收到任意 `CanvasWheelSample`（无论是否实际推动滚动），或任一 `ScrollRect.normalized_position` / 内容偏移较上帧发生变化 | 立即回冷态 **`Hidden`**（`warm = 0`） | 收到下一次真实外部 `PointerAction::Move` 命中有效源后重新冷计时。 |
| **3. 键盘／手柄／输入法** | 收到 `CanvasEvent::Key`（含 `Escape`、方向导航）、`Gamepad*`、`Text` 或 `Ime` 预编辑／提交 | 立即回冷态 **`Hidden`**（`warm = 0`） | 下一次真实外部 `PointerAction::Move` 恢复悬停检测。 |
| **4. 窗口失焦与视口挂起** | `CanvasEvent::FocusLost`、`!viewport.is_valid()`（如 `0×0` 挂起）、`view.id` 切换或退出 `Play`（`Stop`） | 立即回冷态 **`Hidden`**（`warm = 0`），清除最后指针位置缓存 | 重新收到窗口内 `PointerAction::Move` 命中有效源后重新冷计时。 |
| **5. 来源失效、裁空或销毁** | 帧内 `reconcile` 检测到 `source.entity` 已 `despawn`、`!SceneHierarchy::is_active`、`!trigger.enabled`、文本变空、不再满足 `show_when_disabled`、`node.clipped_out == true`（被遮罩裁空），或布局变化使最后指针位置不再解析为 `source.entity` | **当帧**立即取消该来源气泡（若因布局微移使指针直接落到另一有效源 $S_2$，按当前冷／热态平滑交接至 $S_2$；否则回冷态 **`Hidden`**） | 零帧悬垂残留、零 `Entity` 越界访问。 |

---

## 2. 气泡几何测量、视口四边避让翻转与跨遮罩顶层渲染契约

### 2.1 气泡视觉样式与共享 `TextEngine` 折行测量公式

1. **确定性默认视觉样式（纯色不透明底框 + 1px 清晰描边）**：
   - 背景实色底板 `TOOLTIP_BG_COLOR`：RON `(0.0627451, 0.21960784, 0.28235295, 1.0)`，在 `Rgba8UnormSrgb` 下精确还原为整数 **`[16, 56, 72]`（`#103848`）**，`corner_radius = 0.0`（直角实心框配合 `1.0` 逻辑单位实线外框，消除圆角抗锯齿边缘漂移）。
   - 外框 `1 px` 描边色 `TOOLTIP_BORDER_COLOR`：`(0.0, 1.0, 1.0, 1.0)` $\to$ 精确 **`[0, 255, 255]`（`#00FFFF`）**。
   - 文本色 `TOOLTIP_TEXT_COLOR`：`(0.96, 0.98, 1.0, 1.0)`，字号 `TOOLTIP_FONT_SIZE = 16.0`，行高倍率 `1.25`（单行逻辑高 `20.0`），水平左对齐 `TextAlign::Left`，垂直居中 `TextAlignV::Middle`。
   - 内边距 `TOOLTIP_PADDING = [10.0, 8.0]`（左右各 `10.0`、上下各 `8.0` 逻辑单位，其中外侧 `1.0` 为描边，内侧 `[9.0, 7.0]` 为纯背景留白带，保证 `(rect.x + 4, rect.y + 4)` 采样点恒落在纯 `#103848` 留白带内而不受任何字体字形抗锯齿影响）。
2. **多行自适应宽高闭式计算**：
   设当前画布有效安全边界框为 `safe_bounds`（宽高 `safe_w = safe_bounds.max[0] - safe_bounds.min[0]`、`safe_h = safe_bounds.max[1] - safe_bounds.min[1]`），有效最大外框宽 $M_w = \operatorname{clamp}(\text{trigger.max\_width},\; 64.0,\; 2048.0)$：
   - 可用外框上限：$W_{\text{cap}} = \min(M_w,\; \max(\text{safe\_w},\; 1.0))$；
   - 传给 `TextEngine::measure_canvas_text(effective_text, 16.0, layout, Some(wrap_w))` 的最大文本折行宽：
     $$\text{wrap\_w} = \max(W_{\text{cap}} - 2 \times 10.0,\; 1.0)$$
   - 由测量结果 `ShapedTextMetrics { width: tw, height: th, .. }` 求得气泡逻辑外框尺寸 `(W_tip, H_tip)`：
     $$W_{\text{tip}} = \min\!\big(\max(\lceil tw \rceil + 20.0,\; 48.0),\; \max(\text{safe\_w},\; 1.0)\big)$$
     $$H_{\text{tip}} = \min\!\big(\max(\lceil th \rceil + 16.0,\; 32.0),\; \max(\text{safe\_h},\; 1.0)\big)$$

---

### 2.2 双模式定位与视口四边（左／右／上／下及四角）避让翻转闭式算法

`crates/me-ui/src/tooltip_layout.rs` 在 Y-up 画布根平面坐标系（左下原点，`+X` 向右，`+Y` 向上）中定义纯函数 `TooltipLayout::solve`：

1. **有效可见安全框 `safe_bounds: CanvasRect` 提取**：
   - `ScreenSpaceOverlay`：取画布根安全框 $S_{\text{canvas}}$（见 [canvas-safe-area.md](canvas-safe-area.md) §2.1.2；桌面零安全区时即 `[0, 0] -> [L_w, L_h]`），四边向内各缩进 `TOOLTIP_VIEWPORT_MARGIN = 8.0`（若某轴总跨度 `< 16.0`，退化取中点零宽框返回 `None`）。
   - `ScreenSpaceCamera`：取相机可见框 $V = R \cap T$ 经 `ScreenMap::to_plane` 逆映射并叠加安全区后的画布根安全框 $S_{\text{canvas}}^{\text{Camera}}$，四边向内各缩进 `8.0`。
   - `WorldSpace`：取根画布 `root.local_rect` 四边向内各缩进 `8.0`。
   记 `safe_bounds = [s_min_x, s_min_y] to [s_max_x, s_max_y]`，要求 `s_max_x > s_min_x` 且 `s_max_y > s_min_y`。

2. **模式 A · `TooltipAnchorMode::CursorOffset` 四边翻转与硬钳制**：
   将基准物理指针位置映射至当前根画布 Y-up 平面点 $(p_x, p_y)$，设净化偏移为 $(d_x, d_y)$（默认 `[16.0, 20.0]`），上方翻转间距 $d_{y,\text{above}} = \min(d_y,\; 12.0)$：
   - **水平轴（首选光标右侧 `Right`，右溢翻转至左侧 `Left`）**：
     记右侧余量 $R_{\text{right}} = s_{\max,x} - (p_x + d_x)$，左侧余量 $R_{\text{left}} = (p_x - d_x) - s_{\min,x}$：
     $$x_{\text{raw}} = \begin{cases} p_x + d_x, & p_x + d_x + W_{\text{tip}} \le s_{\max,x} \quad (\text{Right}) \\ p_x - d_x - W_{\text{tip}}, & p_x + d_x + W_{\text{tip}} > s_{\max,x} \;\land\; \big(p_x - d_x - W_{\text{tip}} \ge s_{\min,x} \;\lor\; R_{\text{left}} > R_{\text{right}}\big) \quad (\text{Left}) \\ p_x + d_x, & \text{otherwise} \end{cases}$$
     $$x_0 = \operatorname{clamp}\!\big(x_{\text{raw}},\; s_{\min,x},\; \max(s_{\min,x},\; s_{\max,x} - W_{\text{tip}})\big)$$
   - **垂直轴（Y-up，首选光标下方 `Bottom`，下溢翻转至上方 `Top`）**：
     记下方余量 $R_{\text{below}} = (p_y - d_y) - s_{\min,y}$，上方余量 $R_{\text{above}} = s_{\max,y} - (p_y + d_{y,\text{above}})$：
     $$y_{\text{raw}} = \begin{cases} p_y - d_y - H_{\text{tip}}, & p_y - d_y - H_{\text{tip}} \ge s_{\min,y} \quad (\text{Below}) \\ p_y + d_{y,\text{above}}, & p_y - d_y - H_{\text{tip}} < s_{\min,y} \;\land\; \big(p_y + d_{y,\text{above}} + H_{\text{tip}} \le s_{\max,y} \;\lor\; R_{\text{above}} > R_{\text{below}}\big) \quad (\text{Above}) \\ p_y - d_y - H_{\text{tip}}, & \text{otherwise} \end{cases}$$
     $$y_0 = \operatorname{clamp}\!\big(y_{\text{raw}},\; s_{\min,y},\; \max(s_{\min,y},\; s_{\max,y} - H_{\text{tip}})\big)$$
   最终气泡根平面框为 `CanvasRect { min: [x_0, y_0], max: [x_0 + W_tip, y_0 + H_tip] }`。

3. **模式 B · `TooltipAnchorMode::TargetEdge` 四向首选、对侧翻转与次轴居中钳制**：
   取宿主节点在根画布平面的轴对齐外包框 $H = [h_{x0}, h_{y0}] \;\text{to}\; [h_{x1}, h_{y1}]$（中心 $h_{cx} = \frac{1}{2}(h_{x0} + h_{x1})$，$h_{cy} = \frac{1}{2}(h_{y0} + h_{y1})$），法向间隙 $g = \operatorname{clamp}(\text{offset}[0],\; 0.0,\; 512.0)$。记四侧可用净空：
   $$R_B = (h_{y0} - g) - s_{\min,y}, \quad R_T = s_{\max,y} - (h_{y1} + g), \quad R_R = s_{\max,x} - (h_{x1} + g), \quad R_L = (h_{x0} - g) - s_{\min,x}$$
   - **主轴对侧翻转裁决**：
     - 首选 `Bottom`：若 $R_B < H_{\text{tip}} \land R_T > R_B$，翻转至 `Top`；否则保留 `Bottom`。
     - 首选 `Top`：若 $R_T < H_{\text{tip}} \land R_B > R_T$，翻转至 `Bottom`；否则保留 `Top`。
     - 首选 `Right`：若 $R_R < W_{\text{tip}} \land R_L > R_R$，翻转至 `Left`；否则保留 `Right`。
     - 首选 `Left`：若 $R_L < W_{\text{tip}} \land R_R > R_L$，翻转至 `Right`；否则保留 `Left`。
   - **未钳制初始坐标 `(x_raw, y_raw)`**：
     - `Bottom`：$(h_{cx} - \frac{1}{2} W_{\text{tip}},\; h_{y0} - g - H_{\text{tip}})$；
     - `Top`：$(h_{cx} - \frac{1}{2} W_{\text{tip}},\; h_{y1} + g)$；
     - `Right`：$(h_{x1} + g,\; h_{cy} - \frac{1}{2} H_{\text{tip}})$；
     - `Left`：$(h_{x0} - g - W_{\text{tip}},\; h_{cy} - \frac{1}{2} H_{\text{tip}})$。
   - **双轴四边硬钳制**：
     $$x_0 = \operatorname{clamp}\!\big(x_{\text{raw}},\; s_{\min,x},\; \max(s_{\min,x},\; s_{\max,x} - W_{\text{tip}})\big), \qquad y_0 = \operatorname{clamp}\!\big(y_{\text{raw}},\; s_{\min,y},\; \max(s_{\min,y},\; s_{\max,y} - H_{\text{tip}})\big)$$

---

### 2.3 九组确定性四边避让坐标验证算例（`1280 × 720`，`ConstantPixelSize = 1.0`）

设视口为 `1280 × 720`（`dpi_scale = 1.0`，零安全区内缩，`pixel_perfect = true`），根平面 `[0, 0] -> [1280, 720]`，内缩 `8.0` 后 `safe_bounds = [8.0, 8.0] -> [1272.0, 712.0]`（对应左上原点目标屏幕安全域 $x \in [8, 1272], y_{\text{td}} \in [8, 712]$）。设气泡逻辑尺寸固定为 `W_tip = 180.0, H_tip = 44.0`：

| 算例编号与场景 | 模式与输入参数（左上原点屏幕坐标） | 翻转裁决结果 | Y-up 根平面框 `[x0, y0] -> [x1, y1]` | 目标屏幕整数像素框 `(x, y, w, h)` |
| :--- | :--- | :--- | :--- | :--- |
| **L1 · 屏幕中部光标** | `CursorOffset (16, 20)`，光标 `(400, 300)`（$p_y = 420$） | 不翻转 `(Right, Below)` | `[416.0, 356.0] -> [596.0, 400.0]` | **`(416, 320, 180, 44)`** |
| **L2 · 贴近右边缘光标** | `CursorOffset (16, 20)`，光标 `(1220, 300)`（右余 `36 < 180`） | 水平左翻 `(Left, Below)` | `[1024.0, 356.0] -> [1204.0, 400.0]` | **`(1024, 320, 180, 44)`** |
| **L3 · 贴近下边缘光标** | `CursorOffset (16, 20)`，光标 `(400, 690)`（$p_y = 30$，下余 `2 < 44`） | 垂直上翻 `(Right, Above)` | `[416.0, 42.0] -> [596.0, 86.0]` | **`(416, 634, 180, 44)`** |
| **L4 · 右下死角光标** | `CursorOffset (16, 20)`，光标 `(1240, 700)`（$p_y = 20$） | 双轴同翻 `(Left, Above)` | `[1044.0, 32.0] -> [1224.0, 76.0]` | **`(1044, 644, 180, 44)`** |
| **L5 · 顶边按钮首选 `Top`** | `TargetEdge(Top, gap=8)`，宿主 `(580, 12, 120, 40)` | 对侧下翻 -> **`Bottom`** | `[550.0, 616.0] -> [730.0, 660.0]` | **`(550, 60, 180, 44)`** |
| **L6 · 底边按钮首选 `Bottom`** | `TargetEdge(Bottom, gap=8)`，宿主 `(580, 668, 120, 40)` | 对侧上翻 -> **`Top`** | `[550.0, 60.0] -> [730.0, 104.0]` | **`(550, 616, 180, 44)`** |
| **L7 · 左边按钮首选 `Left`** | `TargetEdge(Left, gap=8)`，宿主 `(12, 340, 80, 40)` | 对侧右翻 -> **`Right`** | `[100.0, 338.0] -> [280.0, 382.0]` | **`(100, 338, 180, 44)`** |
| **L8 · 右边按钮首选 `Right`** | `TargetEdge(Right, gap=8)`，宿主 `(1188, 340, 80, 40)` | 对侧左翻 -> **`Left`** | `[1000.0, 338.0] -> [1180.0, 382.0]` | **`(1000, 338, 180, 44)`** |
| **L9 · 左上窄角次轴钳制** | `TargetEdge(Bottom, gap=8)`，宿主 `(12, 12, 60, 40)`（居中 $x_{\text{raw}}=-48 < 8$） | 主轴保 `Bottom`，次轴左钳至 `8` | `[8.0, 616.0] -> [188.0, 660.0]` | **`(8, 60, 180, 44)`** |

---

### 2.4 同帧更新序、跨遮罩顶层提取与编辑器隔离

1. **单帧流水线顺序**：
   - **阶段 1（队列输入与 `StepMs` 路由）**：`Pointer(Move)` 先基于当前 `CanvasFrame` 解析悬停源驱动状态转换；`Press / Wheel / Key / FocusLost` 立即执行硬取消；`StepMs(ms)` 推进毫秒计数器，若 `Pending` 跨过阈值则升为 `Open`。
   - **阶段 2（`CanvasFrame::rebuild_with_text`）**：重算全树布局、安全区与 `ScrollRect` 钳制（若检测到任一 `ScrollRect` 偏移变化，立即取消活动提示）。
   - **阶段 3（`tooltip.reconcile(frame, world, text_engine)`）**：在 `CanvasRuntime::layout_frame_with_text` 尾部（紧随 `refresh_standard_controls` 之后），复核活动 `Pending / Open` 的 `source` 是否仍然存活、启用、非空、未被裁空且在最后指针坐标下仍命中同一宿主（若宿主动态销毁、失活或被遮罩裁空则同帧立即取消），并对 `Open` 态求解最新 `TooltipLayout`（`pixel_perfect == true` 时在根目标空间对气泡框执行 `snap_rect` 整数对齐）。
   - **阶段 4（`append_primitives` 顶层提交）**：在 [canvas_draw.rs](file:///G:/work/github/MEgine/crates/me-ui-bridge/src/canvas_draw.rs#L250-L263) 常规节点与全部 `UiMask` `MaskPop` 结束之后，复用 `project_popup_quad(root, quad)` 依次提交气泡底板（`#103848`）、`1 px` 外描边（`#00FFFF`）与内部字形 Quad（不透明度固定为 `1.0`，完全逃逸局部 `RectMask2D` 与 `UiMask` 模板）。
2. **编辑器事务与 `Play / Stop` 隔离**：
   - 编辑模式下不运行游戏 Canvas 悬停气泡计时；Inspector 对 `UiTooltipTrigger` 各字段的修改通过 `CanvasComponentEdit::Tooltip(Option<UiTooltipTrigger>)` 提交单笔可逆 `TransactionBatch`。
   - `Enter Play` 初始化干净 `CanvasTooltipState::default()`；`Stop` 立即清空瞬态气泡与计时器，还原编辑态快照、`scene_dirty` 与撤销栈。

---

## 3. 原创确定性夹具、逐步时序／像素真值表与双端零残留验证规程

### 3.1 原创夹具包规划（`assets/canvas-tooltip/`）

所有夹具采用无外部图片依赖的纯色 `UiImage`（仅 `UiMask` 圆孔槽使用程序化生成的单切片遮罩纹理 `Textures/hole_mask_64.png`：中心 `24×24` 像素 `px, py ∈ [20, 43]` 为全透明 `[0, 0, 0, 0]`，外圈为满不透明 `[255, 255, 255, 255]`），全部资产配齐 `schema_version: 2` 的 `.meta` 侧车并通过 `npm run check:asset-meta` 检查：

| 相对仓库根路径 | `ImporterKind` | 固定确定性 `AssetGuid` 字节组 | 用途 |
| :--- | :---: | :--- | :--- |
| `assets/canvas-tooltip/Textures/hole_mask_64.png` + `.meta` | `Sprite` | `((66, 145, 208, 19, 88, 174, 71, 201, 149, 33, 12, 95, 210, 44, 181, 7))` | `64×64` 中心 `24×24` 透明孔遮罩图，检验孔内抑制悬停与外环正常触发。 |
| `assets/canvas-tooltip/Scenes/TooltipLab.mscene.ron` + `.meta` | `Scene` | `((142, 57, 199, 84, 11, 226, 78, 163, 136, 91, 204, 48, 17, 129, 63, 250))` | 主验收场景（`ScreenSpaceOverlay`, `ConstantPixelSize = 1.0`, `pixel_perfect = true`, 清屏色 `#181C24` `[24, 28, 36]`），覆盖 `TT-01..TT-08`。 |
| `assets/canvas-tooltip/Repros/tooltip-flow-720p.ron` + `.meta` | `Raw` | `((91, 203, 44, 178, 165, 29, 82, 140, 173, 62, 118, 241, 8, 97, 154, 33))` | `1280×720` 全维度毫秒步进、四边翻转、裁剪、滚动、失焦与销毁事件脚本。 |
| `assets/canvas-tooltip/Repros/tooltip-flow-768p.ron` + `.meta` | `Raw` | `((205, 18, 137, 96, 244, 73, 69, 152, 141, 229, 35, 110, 186, 51, 9, 172))` | `1024×768` 双分辨率边缘避让与热切换回归脚本。 |

#### 主场景 `Scenes/TooltipLab.mscene.ron` 关键实体布局表（`1280 × 720` 屏幕像素坐标）

所有测试触发器的提示文本与 `max_width` 设定使其在默认双域字体下的气泡外框（或由 `Checkpoint` 精确校验外框 + 留白带像素采样 `(rect.x, rect.y) == #00FFFF` 与 `(rect.x + 4, rect.y + 4) == #103848`）100% 确定无歧义：

| `stable_id` | 实体名称 | 屏幕像素框 `(x, y, w, h)` | 组件与 `UiTooltipTrigger` 配置 | 验证职责 |
| :---: | :--- | :--- | :--- | :--- |
| `10` | `Skill_Q` | `(200, 180, 80, 40)` | `UiImage(#206040 [32,96,64])` + `UiButton`（内含子 `Label_Q` `raycast_target: true`）+ `UiTooltipTrigger(delay: None [500ms], CursorOffset (16, 20), text: "Pulse Bolt [Q]")` | 验证冷启动 `500 ms`、提前离开零闪现、父子间移动保计时与热切换起点。 |
| `11` | `Skill_W` | `(288, 180, 80, 40)`（与 `Skill_Q` 间隔 `8 px` 空白缝 `x ∈ [280, 288)`） | `UiImage(#403070 [64,48,112])` + `UiButton` + `UiTooltipTrigger(delay: None [500ms], CursorOffset (16, 20), text: "Phase Blink [W]")` | 验证直接滑入 `0 ms` 切换、`<= 300 ms` 跨 `8 px` 缝热恢复与 `>= 300 ms` 冷重置。 |
| `21..25` | `Edge_Top` / `Edge_Bottom` / `Edge_Left` / `Edge_Right` / `Corner_BR` | `(580, 12, 120, 40)` / `(580, 668, 120, 40)` / `(12, 340, 80, 40)` / `(1188, 340, 80, 40)` / `(1220, 680, 48, 32)` | `Edge_*` 采用 `TargetEdge`（首选指向近侧外缘，`delay: Some(0)`），`Corner_BR` 采用 `CursorOffset (16, 20), delay: Some(0)` | 逐一复现 §2.3 `L4..L8` 视口四边与右下死角翻转钳制。 |
| `30..33` | `TightScrollList` $\to$ `Viewport` (`RectMask2D`) $\to$ `Content` $\to$ `Item_HalfClipped` | `Viewport = (80, 440, 220, 80)`；`Item_HalfClipped` 初始未裁框 `(90, 490, 200, 60)`（可见上半 `(90, 490, 200, 30)`，裁掉下半 `y ∈ [520, 550)`） | `ScrollRect(vertical: true, sensitivity: 24)` + `Item_HalfClipped` 挂 `UiTooltipTrigger(TargetEdge(Bottom, gap=8), delay: Some(200), text: "Escapes Tight Clip")` | 验证裁掉区 `(190, 535)` 不触发、可见区 `(190, 505)` 触发且气泡跨出 `y = 520` 裁剪底界完整绘制，以及 `Wheel` 立即取消。 |
| `35` | `MaskedRingSlot` | `(360, 440, 128, 128)`（中心透明孔 `(400, 480, 48, 48)`） | `UiImage(hole_mask_64)` + `UiMask(cutoff: 0.2)` $\to$ 子项 `Item_BehindRing` 挂 `UiTooltipTrigger(delay: Some(200), text: "Ring Aperture")` | 验证中心透明孔 `(424, 504)` 不触发、实心外环 `(380, 504)` 正常触发。 |
| `40..41` | `Temp_BuffIcon` + `Btn_KillBuff` | `Temp_BuffIcon = (560, 440, 64, 64)`；`Btn_KillBuff = (640, 440, 80, 40)` | `Temp_BuffIcon` 挂 `UiTooltipTrigger(delay: Some(100), text: "Transient Buff")`；脚本／`ToggleEntityActive("Temp_BuffIcon")` 在指定步停用或 `despawn` 该源 | 验证 `Open` 态下来源失活或销毁当帧立即清除气泡，零悬垂残留。 |
| `50..51` | `Disabled_LockedBtn` + `Modal_Shield`（初始 `active: false`） | `Disabled_LockedBtn = (760, 440, 120, 40)`；`Modal_Shield = (180, 160, 220, 80)` | `Disabled_LockedBtn` 设 `interactable: false, show_when_disabled: true`；`Modal_Shield` 为无触发器拦截层 `#481828 [72,24,40]` | 验证禁用按钮可读提示（气泡满不透明 `1.0`）及上层遮挡层阻断底层提示。 |

---

### 3.2 标准可观测日志与 `TT-01..TT-08` 逐步时序／像素真值表

`crates/me-ui-bridge/src/canvas_replay_trace.rs` 在提示可见态或宿主／矩形发生变化时输出标准确定性日志行：
- 打开或切换：`Canvas tooltip: state=Open source="<EntityName>" side=<Bottom|Top|Right|Left> rect=(<x>,<y>,<w>,<h>)`
- 隐藏或取消：`Canvas tooltip: state=Hidden`

| 验收维度 | 输入事件与毫秒推进序列 | 期望状态与矩形／像素真值断言 |
| :--- | :--- | :--- |
| **`TT-01` · 冷启动延迟、提前离开与父子同源移动** | 1. `Move(220, 200)`（命中 `Skill_Q` 底板）`-> StepMs(300)`<br>2. `Move(100, 100)`（空白区）`-> StepMs(300)`<br>3. `Move(220, 200) -> StepMs(250) -> Move(245, 202)`（移至子 `Label_Q`）`-> StepMs(249)`<br>4. `StepMs(1)`（累计精确 `500 ms`） | 1–2. 全程 `state == Hidden`（输出 `0` 条 `state=Open`，像素 `(236, 220)` 保持背景 `[24, 28, 36]`）；<br>3. 第 `499 ms` 仍为 `Pending`（未重置已累计 `250 ms`）；<br>4. 第 `500 ms` 当帧输出 `state=Open source="Skill_Q"`，锚定在最新光标 `(245, 202)` 右下方 `rect.x = 261, rect.y = 222`：采样 `(261, 222) == [0, 255, 255]`、`(265, 226) == [16, 56, 72]`。 |
| **`TT-02` · 相邻目标热切换与 `300 ms` 宽限窗** | 承接 `Open(Skill_Q)`：<br>1. `Move(310, 200)`（直接进入 `Skill_W`）<br>2. `Move(284, 200)`（落入 `8 px` 空白缝）`-> StepMs(120) -> Move(230, 200)`（回 `Skill_Q`）<br>3. `Move(100, 100) -> StepMs(300) -> Move(310, 200)`（已满 `300 ms` 过期）<br>4. `StepMs(499)` vs `StepMs(1)` | 1. **`0 ms`** 当帧输出 `state=Open source="Skill_W"`，`rect.x = 326, rect.y = 220`；<br>2. 入缝当帧输出 `state=Hidden`（进入 `WarmGrace(300)`），`120 ms < 300 ms` 移入 `Skill_Q` 时 **`0 ms`** 当帧恢复 `state=Open source="Skill_Q"`；<br>3. 停留 `300 ms` 退回冷态 `Hidden`，移入 `Skill_W` 当帧保持 `Hidden`（处于 `Pending`）；<br>4. 再满 `500 ms` 方才输出 `state=Open source="Skill_W"`。 |
| **`TT-03` · 视口四边与右下角翻转钳制** | 依次 `Move` 至：<br>1. `Edge_Top (640, 32)`<br>2. `Edge_Bottom (640, 688)`<br>3. `Edge_Left (50, 360)`<br>4. `Edge_Right (1220, 360)`<br>5. `Corner_BR (1240, 700)` | 1. `side=Bottom`，`rect.y = 60`（下翻避顶）；<br>2. `side=Top`，`rect.y + rect.h = 660`（上翻避底）；<br>3. `side=Right`，`rect.x = 100`（右翻避左）；<br>4. `side=Left`，`rect.x + rect.w = 1180`（左翻避右）；<br>5. 双轴翻转，`rect.x + rect.w <= 1272` 且 `rect.y + rect.h <= 712`；五处气泡均满足 `x >= 8, y >= 8, x+w <= 1272, y+h <= 712`，描边首像素 `[0, 255, 255]`、留白像素 `[16, 56, 72]` 全部匹配。 |
| **`TT-04` · 遮罩裁剪孔径抑制与气泡顶层逃逸** | 1. `Move(190, 535)`（`Item_HalfClipped` 被 `RectMask2D` 裁掉区）`-> StepMs(300)`<br>2. `Move(424, 504)`（`MaskedRingSlot` 中心透明孔）`-> StepMs(300)`<br>3. `Move(190, 505)`（`Item_HalfClipped` 可见上半区）`-> StepMs(200)` | 1–2. 均保持 `Hidden`（`0` 触发）；<br>3. 输出 `state=Open source="Item_HalfClipped" side=Bottom`，气泡顶边 `rect.y = 558` 完全位于 `Viewport` 裁剪底界 `y = 520` **外部下方**，采样裁剪框外 `(rect.x + 4, 562) == [16, 56, 72]` 证实气泡成功逃逸 `RectMask2D` 未被截断。 |
| **`TT-05` · 滚轮滚动与按压／捕获硬取消** | 1. 承接 `Open(Item_HalfClipped)`，注入 `Wheel(190, 505, 0, -2)`<br>2. `Move(230, 200) -> StepMs(500)` 打开 `Skill_Q` 后注入 `Press(230, 200)` -> 按住左键 `Move(310, 200) -> StepMs(600)` -> `Release(310, 200)` | 1. `Wheel` 当帧立即输出 `state=Hidden`，`(rect.x + 4, 562)` 恢复背景 `[24, 28, 36]`；<br>2. `Press` 当帧立即输出 `state=Hidden`，按住左键移入 `Skill_W` 等待 `600 ms` 期间始终保持 `Hidden`（捕获抑制生效）。 |
| **`TT-06` · 失焦 `FocusLost` 与零尺寸视口挂起** | 1. 打开 `Skill_Q` 后注入 `FocusLost` -> 随后不移鼠标直接 `StepMs(600)`<br>2. 重新 `Move(230, 200) -> StepMs(500)` 打开后注入 `Resize(0, 0) -> Resize(1280, 720)` | 1. `FocusLost` 当帧输出 `state=Hidden` 且清空指针位置缓存，`StepMs(600)` 不复弹；<br>2. `Resize(0, 0)` 当帧取消并清零 `WarmGrace`，恢复 `1280×720` 后未收到新 `Move` 前保持 `Hidden`。 |
| **`TT-07` · 来源运行期失活／销毁当帧清理** | `Move(592, 472) -> StepMs(100)` 打开 `Temp_BuffIcon`（采样气泡 `[16, 56, 72]`）-> 在下一帧通过脚本／绑定停用或 `despawn` `Temp_BuffIcon` 并同帧抓图 | 停用／销毁**当帧**输出 `state=Hidden`，离屏抓图中原气泡像素立即恢复为背景 `[24, 28, 36]`，零帧滞留、零崩溃。 |
| **`TT-08` · 禁用控件可读性、遮挡阻断与保存重开／`Stop`** | 1. `Move(820, 460) -> StepMs(500)` 悬停 `Disabled_LockedBtn`（宿主 `alpha = 0.5`）<br>2. 激活 `Modal_Shield` 盖在 `Skill_Q` 之上后 `Move(230, 200) -> StepMs(600)`<br>3. RON／二进制保存重开与 `Play -> Stop` | 1. 禁用按钮正常弹出提示，且气泡底色精确为满不透明 `[16, 56, 72]`（未被宿主 `0.5` 透明度冲淡）；<br>2. `Modal_Shield` 硬阻断射线，全程 `Hidden`；<br>3. 不含 `UiTooltipTrigger` 的旧场景重存 `0` 字节差异，`Stop` 清空瞬态提示并恢复编辑快照。 |

---

### 3.3 定向单元测试与双端后台零残留验证规程

#### 3.3.1 五包定向单元测试清单（`cargo test --locked`）

| Crate 与模块 | 必测用例函数名 | 核心断言内容 |
| :--- | :--- | :--- |
| **`me-ui`** `src/tooltip_layout.rs` | `cursor_and_target_edge_flip_and_clamp_match_l1_to_l9` | 逐项验证 §2.3 `L1..L9` 四边翻转、右下死角双轴翻转、左上窄角次轴钳制及超窄视口宽度收敛，零 ECS 依赖。 |
| **`me-scene`** `src/canvas_tooltip.rs` | `tooltip_ron_zero_byte_diff_and_binary_upgrade`<br>`tooltip_component_transaction_undo_redo` | 验证旧场景 RON 往返 `0` 字节差异、`MSCENE{N+1:02}` 往返与冻结 `legacy/v{N}` 升级无损，以及挂载／编辑／删除 `Ctrl+Z` 原子回退。 |
| **`me-ui-bridge`** `src/canvas_tooltip.rs` | `cold_delay_early_leave_and_warm_grace_transitions`<br>`clip_aperture_modal_blocker_and_multi_source_cancellations`<br>`source_despawn_and_disable_clear_tooltip_same_frame` | 核对 `500 ms` 冷延迟、提前离开零闪现、同源移动保计时、`0 ms` 热切换、`300 ms` 宽限边界、裁剪孔径抑制、上层面板阻断，以及 `Press / Wheel / Scroll / Key / FocusLost / Despawn` 同帧清零。 |
| **`me-editor`** `src/headless_canvas/tooltip.rs` | `inspector_tooltip_authoring_and_play_stop_cleanup` | 核对菜单挂载、Inspector 字段单步撤销、`Play -> Open -> Stop` 瞬态清理且 `scene_dirty` 恢复。 |
| **`me-player`** `src/canvas_events.rs` | `headless_replay_verifies_tooltip_checkpoints_dual_res` | 核对 `1280×720` 与 `1024×768` 回放脚本的 `Canvas tooltip:` 日志序列、像素采样及既有 Canvas 回归脚本零退化。 |

#### 3.3.2 双端后台无窗口验证规程（`--nographics` 零前台干扰、零磁盘残留）

批次集成验证在系统临时目录下的独立随机工作夹 `$stageDir` 中运行，并在 `finally` 块强制回收子进程与删除 `$stageDir`：
1. 执行门禁检查：`python scripts/check-arch.py` 与 `npm run check:asset-meta`。
2. 执行按包单测与构建：`cargo test --locked -p me-ui -p me-scene -p me-ui-bridge -p me-script -p me-player` 及 `cargo build --locked --release -p me-editor -p me-player`。
3. 运行 Editor 后台全链路验收：`.\target\release\me-editor.exe --nographics --verify-canvas-tooltip "$stageDir\editor"`。
4. 运行 Player 双分辨率离屏回放验收：对 `TooltipLab.mscene.ron` 分别执行 `1280×720`（`tooltip-flow-720p.ron`）与 `1024×768`（`tooltip-flow-768p.ron`）离屏抓图与日志比对，逐项断言 `TT-01..TT-08` 状态切换、四边边界内缩 `>= 8 px`、遮罩外气泡像素 `[16, 56, 72]` 与取消后背景恢复 `[24, 28, 36]`，验证通过后彻底移除 `$stageDir`。
