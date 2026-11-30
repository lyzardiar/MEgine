# CanvasGroup 透明度与交互继承规格

- **任务编号**：`task_0f720369`
- **所属分期**：[unity-capability-roadmap.md](unity-capability-roadmap.md) Phase 2B（Canvas 层级状态继承、面板淡入淡出与模态门控闭环）
- **前置规格**：[canvas-render-modes-and-input.md](canvas-render-modes-and-input.md) · [canvas-mask-scroll-input.md](canvas-mask-scroll-input.md) · [canvas-image-mask.md](canvas-image-mask.md) · [canvas-focus-navigation.md](canvas-focus-navigation.md) · [canvas-standard-controls.md](canvas-standard-controls.md) · [script-component-lifecycle.md](script-component-lifecycle.md)
- **源码与门禁基线**：`crates/me-ui/src/` · `crates/me-scene/src/{canvas.rs, canvas_controls.rs, format.rs, canvas_transaction.rs, removed_entity.rs}` · `crates/me-ui-bridge/src/{canvas.rs, canvas_draw.rs, canvas_input.rs, canvas_focus.rs, canvas_scroll.rs, canvas_replay_trace.rs}` · `crates/me-script/src/{host_api.rs, host_api.js, sdk_behavior.d.ts}` · `crates/me-editor/src/{inspector_2d.rs, headless_canvas.rs}` · `crates/me-player/src/{main.rs, canvas.rs}` · [check-arch.py](../../scripts/check-arch.py)

---

## 1. 范围、模块切分、组件字段与逐层继承真值

### 1.1 范围与非目标边界

本规格在现有三模式 Canvas（`ScreenSpaceOverlay / ScreenSpaceCamera / WorldSpace`）、有向几何与图像裁剪链（`RectMask2D`、`UiImage.clip_children`、`UiMask`）、指针与滚轮路由及双端键鼠／手柄焦点导航契约之上，定义 **`CanvasGroup`** 组件的数据结构、默认值、逐层继承闭式公式、渲染透明度乘算、射线阻断／穿透门控、单帧更新时序、在途捕获取消、同帧焦点迁移、旧场景无损兼容、单事务原子撤销及双端七场景验收夹具。

以下内容不在本规格范围：
- **离屏纹理整组混合（Offscreen Group RenderTarget）**：`CanvasGroup.alpha` 采用单流保序逐图元顶点 Alpha 乘算（零额外 RT 分配、零合批屏障打断），半透明组内部重叠子节点保持各自先后混合语义。
- **自动布局尺寸豁免**：`alpha == 0.0`、`!interactable` 或 `!blocks_raycasts` 均不改变 `RectTransform`、`UiLayoutGroup` 与 `UiLayoutElement` 的几何测量与排布结果（需移出布局流请使用 `SceneActive(false)` 或 `UiLayoutElement.ignore_layout`）。
- **非 Canvas 世界空间精灵组**：脱离 `UiCanvas` 祖先的 `SpriteRenderer` 不受 `CanvasGroup` 影响。

### 1.2 模块职责切分（遵守 `scripts/check-arch.py` 六项红线）

鉴于当前 `crates/me-scene/src/format.rs`（`683` 行）、`crates/me-ui-bridge/src/canvas.rs`（`598` 行）与 `canvas_input.rs`（`572` 行）已接近或触及单文件 `600` 行软上限，实现时必须按子模块拆分，保持 `me-ui` 零 ECS 依赖及热路径零 `serde_json`：

| Crate 与模块路径 | 行数预算 | 核心职责边界 |
| --- | --- | --- |
| `crates/me-ui/src/canvas_group_math.rs` | `<= 120` 行 | 零 ECS 纯函数层：定义 `CanvasGroupSpec`、`EffectiveCanvasGroup`、`normalize_group_alpha` 与单步继承求解器 `resolve_effective_group`。 |
| `crates/me-scene/src/{canvas_group.rs, format/canvas_group.rs, format/upgrade.rs, format.rs, format/legacy/, canvas_transaction.rs}` | 单文件 `<= 560` 行 | 定义持久化组件 `CanvasGroup`（别名 `UiCanvasGroup` / `SerializedCanvasGroup`）；将升级逻辑拆入 `format/upgrade.rs`；在 `EntityRecord` 增量追加 `ui_canvas_group: Option<SerializedCanvasGroup>`；单调递增 `SCENE_SCHEMA_VERSION` 与 `MSCENE` 二进制魔数；扩展 `CanvasComponentEdit::CanvasGroup` 与声明式回调。 |
| `crates/me-ui-bridge/src/{canvas_group.rs, canvas.rs, canvas_draw.rs, canvas_input.rs, canvas_focus.rs, canvas_scroll.rs}` | 单文件 `<= 580` 行 | 在 `CanvasNode` 缓存 `effective_group: EffectiveCanvasGroup`；驱动图元 Alpha 乘算、`effective_alpha <= 0.0` 抑制、射线与滚轮门控、在途捕获取消（`CanvasCancelReason::ReceiverInvalid`）及五级同帧焦点迁移。 |
| `crates/me-script/src/{host_api.rs, host_api.js, sdk_behavior.d.ts, codegen.rs}` | 单文件 `<= 550` 行 | 在 `ctx` 与 `ME` 暴露零 `serde_json` 的 8 个 `CanvasGroup` 读写接口，经 `StagedScriptOps` 缓冲提交并触发同帧重算。 |
| `crates/me-editor/src/{inspector_canvas_group.rs, headless_canvas/canvas_group.rs}` · `crates/me-player/src/canvas.rs` | 单文件 `<= 500` 行 | Editor 提供挂载／移除菜单、Inspector 四字段、`AlphaDragSession` 实时预览合并单事务、`Play / Stop` 恢复及 `--verify-canvas-group`；Player 在 `finish_frame` 同步布局、取消回执与焦点日志。 |

### 1.3 `CanvasGroup` 组件定义、默认值与数值规范化

```rust
#[derive(
    Component, Clone, Copy, Debug, PartialEq,
    Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize,
)]
#[require(RectTransform)]
#[serde(default)]
pub struct CanvasGroup {
    pub alpha: f32,
    pub interactable: bool,
    pub blocks_raycasts: bool,
    pub ignore_parent_groups: bool,
}

impl Default for CanvasGroup {
    fn default() -> Self {
        Self {
            alpha: 1.0,
            interactable: true,
            blocks_raycasts: true,
            ignore_parent_groups: false,
        }
    }
}
```

| 字段 | 类型 | 默认值 | 运行态规范化与语义契约 |
| --- | --- | --- | --- |
| `alpha` | `f32` | `1.0` | 经 `normalize_group_alpha(v)` 求得局部不透明度 $\hat{\alpha} \in [0.0, 1.0]$：若 `v.is_nan()` 回退为安全可见值 `1.0`；否则执行闭区间钳制 `v.clamp(0.0, 1.0)`（`-Inf -> 0.0`、`+Inf -> 1.0`），并将 `-0.0` 归一为 `+0.0`。运行态求值不反向覆盖 `World` 内存作者值；场景保存与事务写入统一调用 `CanvasGroup::normalized()`。 |
| `interactable` | `bool` | `true` | 控制当前节点及未豁免后代交互控件（`UiButton`、`UiInputField`、`ScrollRect`、`UiSlider`、`UiToggle`、`UiDropdown`）是否允许交互激活、滚轮响应、焦点驻留与文本编辑。 |
| `blocks_raycasts` | `bool` | `true` | 控制当前节点及未豁免后代具有 `raycast_target == true` 的节点是否参与指针射线求交（点击、悬停、拖拽按下）与滚轮命中。 |
| `ignore_parent_groups` | `bool` | `false` | `false` 时与直接父节点的有效状态做乘算／逻辑与合成；`true` 时截断全部严格祖先 `CanvasGroup` 的约束，以当前节点自身的 `CanvasGroup` 作为新继承子树根向下传递。 |

### 1.4 逐层继承闭式公式与八态真值表

定义运行态派生结构 `EffectiveCanvasGroup` 及其单位元 `IDENTITY`：

```rust
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EffectiveCanvasGroup {
    pub effective_alpha: f32,
    pub effective_interactable: bool,
    pub effective_blocks_raycasts: bool,
}

impl Default for EffectiveCanvasGroup {
    fn default() -> Self {
        Self { effective_alpha: 1.0, effective_interactable: true, effective_blocks_raycasts: true }
    }
}
```

在 `CanvasFrame::rebuild` 按激活层级（`SceneActive != false`）自顶向下前序遍历求解每个节点 $E$ 的有效状态 $E_{\text{eff}} = (\alpha_{\text{eff}}, I_{\text{eff}}, B_{\text{eff}})$：

1. **祖先基线 $P = (A_P, I_P, B_P)$**：
   - 若 $E$ 无激活父节点，取单位元 $P = (1.0, \text{true}, \text{true})$；
   - 若 $E$ 存在激活父节点（包括嵌套子 `UiCanvas` 挂载在父画布节点下的情形），取直接激活父节点已求得的有效状态 $P$（若中间存在非 `RectTransform` 的激活容器节点但挂载了 `CanvasGroup`，同样沿 `ParentEntity` 激活链参与折算）。
2. **单步合成函数 `resolve_effective_group(P, local)`**：
   - **分支 A（`local == None`，未挂载 `CanvasGroup`）**：直接透传父有效状态 $(\alpha_{\text{eff}}, I_{\text{eff}}, B_{\text{eff}}) = (A_P, I_P, B_P)$。
   - **分支 B（`local == Some(g)` 且 `g.ignore_parent_groups == false`）**：
     $$\alpha_{\text{eff}} = \operatorname{canon\_zero}\!\big(\operatorname{clamp}(A_P \cdot \hat{\alpha}(g.\text{alpha}),\, 0.0,\, 1.0)\big), \quad I_{\text{eff}} = I_P \land g.\text{interactable}, \quad B_{\text{eff}} = B_P \land g.\text{blocks\_raycasts}$$
   - **分支 C（`local == Some(g)` 且 `g.ignore_parent_groups == true`）**：
     $$\alpha_{\text{eff}} = \hat{\alpha}(g.\text{alpha}), \quad I_{\text{eff}} = g.\text{interactable}, \quad B_{\text{eff}} = g.\text{blocks\_raycasts}$$
     **子树重锚定规则**：当节点 $E$ 触发分支 C 时，$E$ 的严格后代以 $E_{\text{eff}}$ 作为新的父有效态继续按分支 A／B／C 递归；即未设置 `ignore_parent_groups = true` 的子孙节点严格受豁免组 $E$ 自身约束，不会绕过 $E$。

| 拓扑场景 | 父有效态 $P = (A_P, I_P, B_P)$ | 节点局部 `CanvasGroup` $(\alpha, \text{inter}, \text{block}, \text{ignore})$ | 输出有效态 $(\alpha_{\text{eff}}, I_{\text{eff}}, B_{\text{eff}})$ | 典型用途 |
| --- | --- | --- | --- | --- |
| `T01` 无组件默认透传 | `(0.50, false, true)` | `None` | **`(0.50, false, true)`** | 组内普通图文与子按钮 |
| `T02` 透明但可交互 | `(1.00, true, true)` | `Some((0.00, true, true, false))` | **`(0.00, true, true)`** | 隐形热区、淡入首帧可点防穿透 |
| `T03` 禁用但阻断射线 | `(1.00, true, true)` | `Some((0.60, false, true, false))` | **`(0.60, false, true)`** | 置灰模态面板屏蔽底层点击与滚轮 |
| `T04` 禁用且穿透射线 | `(1.00, true, true)` | `Some((0.50, false, false, false))` | **`(0.50, false, false)`** | 纯装饰半透明浮层、淡出退场弹窗 |
| `T05` 仅屏蔽指针保留键柄 | `(1.00, true, true)` | `Some((1.00, true, false, false))` | **`(1.00, true, false)`** | 纯手柄／键盘驱动 HUD 菜单，鼠标直穿世界 |
| `T06` 普通嵌套乘算与门 | `(0.50, false, false)` | `Some((0.50, true, true, false))` | **`(0.25, false, false)`** | 嵌套子面板叠加变暗并服从父组禁用 |
| `T07` `ignore_parent_groups` 孤岛 | `(0.50, false, false)` | `Some((0.80, true, true, true))` | **`(0.80, true, true)`** | 禁用遮罩层内保留可点的“返回／帮助”豁免按钮 |
| `T08` 豁免孤岛之普通孙组 | `(0.80, true, true)`（承接 `T07`） | `Some((0.50, true, true, false))` | **`(0.40, true, true)`** | 豁免子树内部继续正常做层级乘算与门控 |

### 1.5 渲染透明度合成与射线／滚轮门控规则

1. **逐图元非破坏性 Alpha 乘算（`canvas_draw.rs`）**：
   - 设节点有效透明度为 $\alpha_G = \text{node.effective\_group.effective\_alpha}$：
     - **零透明度提交抑制**：当 $\alpha_G \le 0.0$ 时，`draw_commands` 跳过该节点全部可见颜色图元（`UiImage`、`UiText`、`UiInputField` 边框／选区／光标／下划线、`UiToggle.graphic`），实现 `0` 颜色 Quad 提交。
     - **遮罩孔径正交性**：`RectMask2D`、`UiImage.clip_children` 与启用态 `UiMask` 的裁剪几何与源纹理 Alpha 阈值比较（$A_{\text{sprite}} \ge \tau$）**不受 $\alpha_G$ 缩放**；若节点含启用态 `UiMask` 且 $\alpha_G \le 0.0$，`MaskPush` 强制以 `ColorWrites::empty()` 写入 `Stencil8` 并在退出子树时配对 `MaskPop`，确保内部挂载 `ignore_parent_groups = true, alpha > 0` 的豁免后代仍按父遮罩孔径精确裁剪。
     - **正透明度通道乘算**：当 $\alpha_G > 0.0$ 时，保持图元 RGB 分量不变，仅将最终 Alpha 分量乘以 $\alpha_G$：
       - `UiImage`（含五态控件 `target_graphic`）：控件有效启用态取 `own_interactable && I_eff`（`!I_eff` 时 `SelectableVisualState` 立即解析为 `Disabled`），输出 `out_rgba = [img.r * state.r, img.g * state.g, img.b * state.b, img.a * state.a * alpha_G]`；
       - `UiText` 与占位符文本：`out_a = text.color[3] * placeholder_opacity * alpha_G`；
       - `UiInputField` 边框、正文（`text.color[3] * input_text_opacity(field) * alpha_G`）、选区矩形、预编辑下划线与光标：全部乘以所属节点的 $\alpha_G$；
       - 展开态 `UiDropdown` 瞬态顶层浮层 `DropdownPopup`：继承宿主节点的 $\alpha_G$。
     - 全程严禁把 $\alpha_G$ 或 `Disabled` 色写回 `World` 中的 `UiImage.color`、`UiText.color` 或控件 `interactable` 作者组件。
2. **射线求交、阻断与穿透四象限仲裁（`canvas.rs` & `canvas_input.rs`）**：
   - **`hit_test_detail` 准入谓词**：按渲染逆序遍历 `CanvasFrame.nodes` 时，节点参与射线求交当且仅当同时满足：
     $$\text{node.raycast\_target} \land \text{node.effective\_group.effective\_blocks\_raycasts} \land \neg\text{node.clipped\_out}$$
     且命中点位于可见视口、视锥、`local_rect`、几何 `ClipChain` 与 `UiMask` 有效孔径内。
   - **命中后交互分流**：
     - 当顶层命中节点满足 `B_eff == true` 但关联控件（自身或最近交互祖先）满足 `!own_interactable || !I_eff` 时，`hit_test_detail` **依然返回该 `CanvasHitDetail`（其中 `interactable = false`）并终止逆序搜索**：指针点击与滚轮事件（`route_wheel` 仅沿顶层 `hit.entity` 祖先链查找满足 `scroll.enabled && I_eff && B_eff` 的 `ScrollRect`）在此处被阻断，绝不穿透至正下方的兄弟或底层画布控件，同时该禁用控件自身亦不触发按压、聚焦或滚动。
     - 当节点 `B_eff == false` 时，`hit_test_detail` 直接跳过该节点，指针点击、悬停、拖拽与滚轮无缝穿透至正下方的下一层有效节点。

---

## 2. 单帧更新时序、在途捕获中断与同帧焦点迁移契约

### 2.1 单帧更新与同帧四步串行调和管线

`me-editor`（`Game` 视口 `view_id = 2`）与 `me-player`（视图 `view_id = 1`）在单帧内严格按以下闭环顺序执行：

```mermaid
flowchart TD
    S1["阶段 1: 基于当前有效 CanvasFrame 执行输入路由 (route_pointer / route_wheel / route_nav_input)"] --> S2["阶段 2: 声明式回调、属性动画采样与 QuickJS 脚本修改 CanvasGroup"]
    S2 --> S3["阶段 3: 呈现前同帧执行 CanvasRuntime::layout_frame 四步串行调和"]
    S3 --> S3A["步骤 3.1: CanvasFrame::rebuild 全树重算几何、裁剪链与 EffectiveCanvasGroup"]
    S3A --> S3B["步骤 3.2: refresh_pointers / validate_pointer 取消失效捕获并刷新悬停态"]
    S3B --> S3C["步骤 3.3: 清理失效 SubmitLatch、UiInputField 预编辑/IME 与 OpenDropdownState 浮层"]
    S3C --> S3D["步骤 3.4: sync_focus 执行五级同帧焦点恢复链与 ScrollRect 自动露出"]
    S3D --> S4["阶段 4: 下发宿主 CanvasImeRequest 并执行 draw_commands 提取渲染图元"]
```

1. **批内与帧末双重同步保证**：
   - 在阶段 1（`apply_frame`）内，若按钮点击声明式动作（如 `SetCanvasGroupState`）、值变更绑定或输入同步回调修改了 `CanvasGroup`，当即置 `layout_changed = true` 并在处理后续采样或本批结束前立即调用 `layout_frame(world, view)`。
   - 在阶段 2（`app.tick` / `app.tick_fixed_once`）内，若 `Stage::ScriptUpdate`（`onFixedUpdate / onUpdate`）或属性动画器修改了 `CanvasGroup`，宿主在 `finish_frame` 立即调用 `sync_layout`（内部执行 `layout_frame`、输出取消日志并调用 `report_focus`），确保阶段 4 渲染前完成全部捕获清理与焦点迁移，**零单帧残影、零悬挂按压态、零延迟日志**。
2. **`CanvasRuntime::layout_frame` 四步串行依赖**：
   - **步骤 3.1（`CanvasFrame::rebuild`）**：若 `view.id` 改变先执行 `cancel_all(ViewChanged)` 与 `clear_focus()`；前序重建全树 `EffectiveCanvasGroup`；若初始化滚动钳制改变了 `content.anchored_position`，立即二次 `rebuild` 收敛几何。
   - **步骤 3.2（`refresh_pointers` / `validate_pointer`）**：基于步骤 3.1 的新 `EffectiveCanvasGroup` 校验全部活动指针捕获；失效捕获立即发出 `PointerAction::Cancel` 并转入抑制态，随后重算悬停目标以剥离失效控件上的 `Hovered / Pressed` 态。
   - **步骤 3.3（活动会话与浮层清理）**：对不再满足可交互条件的控件清空 `nav.submit`（`SubmitLatch`）、调用 `inputs.blur()` 丢弃未提交 `preedit` 并置 `ime_allowed = false`，以及关闭失效 `OpenDropdownState` 瞬态浮层。
   - **步骤 3.4（`sync_focus` 同帧焦点恢复）**：最后基于已刷新的全树 `EffectiveCanvasGroup` 校验 `focused_entity`；因整组所有未豁免兄弟在步骤 3.1 已同步置为 `!effective_interactable`，五级恢复链天然跳过同批失效兄弟，一步落入合法目标。

### 2.2 六类在途交互与拖拽中失效清理矩阵

1. **统一取消原因（`CanvasCancelReason::ReceiverInvalid`）**：
   - 沿用 `crates/me-ui-bridge/src/canvas_input.rs` 的 `invalidation_reason` 优先级：视口无效取 `ViewUnavailable` $\to$ 画布根／相机诊断异常取 `CanvasInvalid(issue)` $\to$ 实体失活、控件自身禁用、遮罩裁空、**`!effective_interactable` 或 `!effective_blocks_raycasts`** 统一产出 **`CanvasCancelReason::ReceiverInvalid`**（标准输出日志为 `Canvas cancel: reason=ReceiverInvalid`）。
2. **指针抑制锁存（`ScrollGesture::Suppressed`）防串击铁律**：
   - 当左键处于按住状态（`was_down == true`）期间因 `!effective_interactable` 或 `!effective_blocks_raycasts` 触发 `validate_pointer` 取消时，保留 `pointer.left_down = true` 并将 `pointer.scroll` 置为 **`ScrollGesture::Suppressed`**。
   - 在收到匹配的物理 `PointerAction::Release(Left)` 或宿主 `Cancel` 前，`pointer.scroll.consumes_pointer()` 恒为 `true`：后续 `Move` 与 `Release(Left)` 不会滚动内容、不会在指针滑过的底层或组外其他按钮上建立伪悬停／按压，松开左键产生 **`0` 次**点击、**`0` 次**值变更与 **`0` 次**焦点切换。
   - **豁免子按钮独立保留特例**：若父 `ScrollRect` 尚处于 `ScrollGesture::Pending`（未超 `drag_threshold_px` 升级为 `Drag`），当父 `CanvasGroup` 失效而当前按下的子按钮挂载了 `CanvasGroup { ignore_parent_groups: true, interactable: true, blocks_raycasts: true }` 时，仅从 `Pending.targets` 剔除失效 `ScrollRect`，豁免子按钮自身的 `button_capture` 保持有效。

| 在途交互类型 | 变为 `!effective_interactable` 时的同帧清理动作 | 仅变为 `!effective_blocks_raycasts`（`effective_interactable == true`）时的同帧动作 | 数据保留与零副作用保证 |
| --- | --- | --- | --- |
| **1. `UiButton` 左键按住捕获** | 发出 `Cancel(ReceiverInvalid)`，释放 `button` 捕获并置 `Suppressed`；视觉态退回 **`Disabled`**。 | 发出 `Cancel(ReceiverInvalid)`，释放 `button` 捕获并置 `Suppressed`；视觉态退回 **`Normal`**（持焦则为 **`Focused`**）。 | 后续 `Move + Release(Left)` 产生 **`0` 次** `CanvasClick`，绝不误触正下方底层按钮。 |
| **2. 键柄 `SubmitLatch` 按住未松** | 清空 `nav.submit = None`；视觉态退回 **`Disabled`**；步骤 3.4 迁移焦点。 | **保持有效**：保留 `SubmitLatch` 与 `Pressed` 态，按键松开正常触发 `1` 次点击。 | 清空锁存后，原物理键释放对旧按钮与新获焦按钮均产生 **`0` 次**点击。 |
| **3. `ScrollRect` 拖拽中（`Drag`）或待分流（`Pending`）** | `Drag` 立即发出 `Cancel(ReceiverInvalid)` 并置 `Suppressed`；`Pending` 剔除失效 `ScrollRect`（子控件同失效则同步取消并置 `Suppressed`）。 | 与左列相同：当帧发出 `Cancel(ReceiverInvalid)` 终止 `Drag` 并置 `Suppressed`；后续滚轮亦跳过该 `ScrollRect`。 | `content.anchored_position` 与 `normalized_position` 严格锁定在失效前最后一帧合法钳制值（零回弹、零跳变），松手 **`0` 次**内外按钮误触。 |
| **4. `UiInputField` 选区拖拽、`Editing` 或中文 IME `Composing`** | 若含 `input_press` 发出 `Cancel(ReceiverInvalid)` 并置 `Suppressed`；调用 `cancel_preedit()` **丢弃未上屏 `preedit`**，`blur()` 退出编辑并清除光标／选区；下发 `CanvasImeRequest { allowed: false, cursor_area_px: None }`；步骤 3.4 迁移焦点。 | 仅取消鼠标 `input_press` 与框内选区拖拽（发出 `Cancel(ReceiverInvalid)` 并置 `Suppressed`）；已激活的键盘 `Editing / Composing` 与 `ime_allowed == true` 保持有效。 | **完整保留已提交 `field.text`**（绝不回滚编辑前快照），触发 **`0` 次** `on_value_changed` 与 **`0` 次** `on_submit`。 |
| **5. `UiSlider` 轨道／手柄拖拽**（与标准控件集成契约） | 发出 `Cancel(ReceiverInvalid)`，清空 `active_slider_drag` 并置 `Suppressed`；退回 **`Disabled`**。 | 发出 `Cancel(ReceiverInvalid)`，释放指针拖拽并置 `Suppressed`；键柄步进保持有效。 | 严格保留失效前最后已提交 `value`，后续 `Move + Release` 产生 **`0` 次**回调。 |
| **6. `UiDropdown` 展开浮层**（与标准控件集成契约） | 当帧置 `open_dropdown = None` 销毁 `DropdownPopup` 与 `Blocker`（若正按压／拖滚动条同步发出 `Cancel(ReceiverInvalid)`）；退回 **`Disabled`** 并迁移焦点。 | 若正处于浮层指针按压／滚动拖拽则发出 `Cancel(ReceiverInvalid)` 并置 `Suppressed`，后续指针穿透浮层；键柄模态子焦点保持有效。 | 保留原已选有效索引 `value`，触发 **`0` 次** `on_value_changed`，无残留 `Blocker`。 |

### 2.3 同帧焦点迁移、豁免孤岛与非抢焦铁律

1. **可聚焦准入谓词 `candidate / focusable` 扩展**：
   - 在 `crates/me-ui-bridge/src/canvas_focus.rs` 的 `candidate(frame, world, entity, navigation)` 中，将交互门控扩展为：
     $$\text{interactable\_ok}(E) = \text{own\_interactable}(E) \land \text{node.effective\_group.effective\_interactable}$$
   - **正交边界**：`effective_alpha == 0.0` 或 `effective_blocks_raycasts == false` 单独出现时**不剥夺**键柄焦点与 `Tab`／四向导航资格（仅鼠标直接点击额外要求 `effective_blocks_raycasts == true`）。
2. **五级同帧焦点失效恢复链（与 `recover` 衔接）**：
   - 当 `focused_entity == Some(E_0)` 因自身或祖先 `CanvasGroup.interactable` 置 `false` 而失效时，基于步骤 3.1 已刷新的全树 `EffectiveCanvasGroup` 与上一有效帧快照 `FocusSnapshot { receiver: (C_0, E_0), parent: P_0, sibling: k_0, center: c_0 }` 依次求取替代焦点 $R$：
     - **第 1 级（同父 `P_0` 下一个可聚焦兄弟）**：按 `sibling_sort_key > k_0` 升序查找；普通同父兄弟因继承 `!effective_interactable` 自动跳过，若存在挂载 `CanvasGroup { ignore_parent_groups: true, interactable: true, .. }` 的**同父豁免孤岛兄弟**，立即选中首个该兄弟为 $R$。
     - **第 2 级（同父 `P_0` 上一个可聚焦兄弟）**：第 1 级未命中时，按 `sibling_sort_key < k_0` 逆序查找同父豁免孤岛兄弟。
     - **第 3 级（同画布 `C_0` 欧氏距离最近的可聚焦控件）**：遍历同画布全部 `focusable` 候选（含组外有效控件及禁用组内更深层的 `ignore_parent_groups = true` 豁免子孙），取中心距离平方 $\|c(C) - c_0\|_2^2$ 最小者（差值 `<= 1e-4` 时按 `(rect.y, rect.x, hierarchy_order, stable_id)` 唯一决胜）。
     - **第 4 级（最高优有效画布的 `first_selected`）**：同画布无候选时，按画布渲染逆序调用 `resolve_default_focus`（目标亦须满足 `effective_interactable == true`）。
     - **第 5 级（回退 `None` 待机）**：全场景无有效候选时置 `focused_entity = None`，输出 `Canvas focus: entity=None mode=None`。
   - **落焦子态保护**：若替代目标 $R$ 为 `UiInputField`，恢复链仅调用 `select_focus(world, R, false)` 使其处于 **`Selected`（非 `Editing`）** 态，严禁在被动迁焦瞬间自动拉起系统输入法。
   - **`NavigationMode::Explicit` 锁定**：当前焦点 $S$ 的显式方向槽指向因 `CanvasGroup.interactable = false` 禁用的存活目标 $T$ 时，按该方向键保持焦点在 $S$ 不变，且不报 `FocusExplicitTargetMissing`。
3. **重启用（`interactable: false -> true`）零抢焦铁律**：
   - 若当前已有合法焦点 `Some(F_cur)`，重启用任何 `CanvasGroup`（即便含 `first_selected` 或原失焦控件）**严禁抢夺 `F_cur`**；
   - 若当前焦点为 `None`，重启用当帧 `focused_entity` **保持 `None`**，直至后续帧收到首次离散导航输入（`Tab / Shift+Tab / 方向键 / DPad / 左摇杆越过 0.50 上升沿`）才按标准唤醒规则落焦。

---

## 3. 场景归档兼容、脚本／绑定接口与编辑器单事务撤销

### 3.1 `EntityRecord` 增量持久化与历史归档零回归兼容（`me-scene`）

1. **序列化字段签名**：
   - 在 `crates/me-scene/src/format.rs` 的 `EntityRecord` 末尾新增：
     ```rust
     #[serde(default, skip_serializing_if = "Option::is_none")]
     pub ui_canvas_group: Option<SerializedCanvasGroup>,
     ```
   - 鉴于 `SceneRecordData` 顶层查询元组已达 Bevy `15` 项上限，`snapshot_record` 直接通过 `world.get::<CanvasGroup>(e).copied().map(CanvasGroup::normalized)` 采集：未挂载组件输出 `None`（RON 省略该键）；已挂载组件（即使四字段全为默认值）保留 `Some(group.normalized())`，禁止静默剥离用户显式挂载的默认组件。
2. **版本单调演进与旧档 `100%` 兼容**：
   - 合入主线时基于当时最新 `N = SCENE_SCHEMA_VERSION`（当前主线基线 `N = 13` / `MSCENE13`），在 `crates/me-scene/src/format/legacy/` 冻结 `v{N}.rs` 归档镜像（转换至新 `EntityRecord` 时映射 `ui_canvas_group: None`），并将 `SCENE_SCHEMA_VERSION` 升至 `N + 1`、`SCENE_BIN_MAGIC` 升至对应 `b"MSCENE<N+1>"`。
   - 全部历史 `.mscene.ron`、`.mprefab.ron`（`schema_version: 2..=N`）与 `MSCENE05..MSCENE{N}` 二进制归档无损加载为 `ui_canvas_group: None`，首帧像素、射线命中、滚轮偏移与焦点序列与合入前逐字节一致。

### 3.2 声明式动作扩展与 QuickJS 宿主读写 API

1. **按钮声明式动作 `ButtonClickBinding::SetCanvasGroupState`**：
   - 在 `crates/me-scene/src/canvas.rs` 的 `ButtonClickBinding` 新增变体（将派生中的 `Eq` 调整为 `PartialEq` 以容纳 `Option<f32>`）：
     ```rust
     SetCanvasGroupState {
         target_name: String,
         #[serde(default, skip_serializing_if = "Option::is_none")]
         alpha: Option<f32>,
         #[serde(default, skip_serializing_if = "Option::is_none")]
         interactable: Option<bool>,
         #[serde(default, skip_serializing_if = "Option::is_none")]
         blocks_raycasts: Option<bool>,
         #[serde(default, skip_serializing_if = "Option::is_none")]
         ignore_parent_groups: Option<bool>,
     }
     ```
   - 按 `(HierarchyOrder, Entity::to_bits())` 升序匹配首个存活且 `SceneName.0 == target_name` 的已挂载 `CanvasGroup` 实体，仅覆写 `Some(_)` 字段并执行 `normalized()`；一旦值发生实质改变，置 `layout_changed = true` 触发同帧重算（目标为空、不存在或未挂 `CanvasGroup` 时安全静默跳过）。
   - 标准控件合入时同步支持 `FloatValueBinding::SetCanvasGroupAlpha { target_name }` 与 `BoolValueBinding::SetCanvasGroupInteractable / SetCanvasGroupBlocksRaycasts { target_name, invert }`。
2. **QuickJS 零 JSON 宿主 API（`ctx.*` 支持省略 `target` 默认取 `ctx.entity`；`ME.*` 必传 `target`）**：
   - 只读即时查询（目标为 `null`、已销毁或未挂 `CanvasGroup` 返回 `null`）：
     - `getCanvasGroupAlpha(target?) -> number | null`
     - `getCanvasGroupInteractable(target?) -> boolean | null`
     - `getCanvasGroupBlocksRaycasts(target?) -> boolean | null`
     - `getCanvasGroupIgnoreParentGroups(target?) -> boolean | null`
   - 缓冲原子写入（推入当前回调私有 `StagedScriptOps`，回调无异常返回后原子提交；类型不符抛 `TypeError`，`!Number.isFinite(alpha)` 抛 `RangeError` 并回滚当次回调全部暂存操作；存活目标未挂 `CanvasGroup` 时忽略并按 `(slot_key, target_bits)` 去重输出单次 `WARN`）：
     - `setCanvasGroupAlpha(target_or_val, val?) -> void`（提交时钳制 `[0.0, 1.0]` 并归一 `+0.0`）
     - `setCanvasGroupInteractable(target_or_val, val?) -> void`
     - `setCanvasGroupBlocksRaycasts(target_or_val, val?) -> void`
     - `setCanvasGroupIgnoreParentGroups(target_or_val, val?) -> void`

### 3.3 编辑器挂载、单事务原子撤销与 `Play / Stop` 恢复（`me-editor`）

1. **挂载／移除与 Inspector 四字段契约（`inspector_canvas_group.rs`）**：
   - `Component > UI > Canvas Group` 与 Inspector `Add Component > UI > Canvas Group` 派发 `"Add2D_CanvasGroup"`（单实体限挂 `1` 个；若缺 `RectTransform` 则在同一笔 `"Add Canvas Group"` 事务内一并补挂 `RectTransform::default()`，一次 `Undo` 同步移除两者）。
   - 折叠头 `"Fold_CanvasGroup"` 右侧菜单提供 `"Remove2D_CanvasGroup"`（单笔 `"Remove Canvas Group"` 事务，保留 `RectTransform` 与子层级）。
   - 四项稳定控件 ID：滑条 `"CanvasGroupAlphaSlider"` + 数值框 `"CanvasEdit_CanvasGroupAlpha"`（`[0.0, 1.0]`）、复选框 `"CanvasGroupInteractableToggle"`、`"CanvasGroupBlocksRaycastsToggle"`、`"CanvasGroupIgnoreParentToggle"`；当祖先继承使有效态偏离局部值时显示只读提示行 `"CanvasGroupEffectiveHint"`。
2. **`TransactionLog` 单事务与滑条拖拽合并（`AlphaDragSession`）**：
   - `CanvasComponentEdit` 新增 `CanvasGroup(Option<CanvasGroup>)`；`RemovedEntity` 完整捕获并还原 `ui_canvas_group`。
   - 拖动 `"CanvasGroupAlphaSlider"` 时：按下记录 `before`，移动期间每帧直接更新 `world` 驱动 Scene 与 Game 双视口整树实时半透明预览但**不压入撤销栈**；松手时若 `current_alpha.to_bits() != before.alpha.to_bits()`，先写回 `before` 再通过 `edit_components` 提交**恰好 `1` 条** `"Edit Canvas Group Alpha"` 事务（中途按 `Escape`、切选实体或进 `Play` 则还原 `before` 且产生 `0` 条事务）。
   - 任意编辑、`Undo` 或 `Redo` 后当帧立即执行 `app.tick_edit_only()` 并重建 Scene／Game `CanvasFrame`，确保整棵后代子树透明度与命中状态同帧刷新。
3. **`Play / Pause / Stop` 快照恢复**：
   - `Enter Play` 将全场景作者态 `ui_canvas_group` 冻结至 `edit_snapshot` 并记录 `pre_play_dirty`；运行期脚本或回调修改不写入编辑态 `TransactionLog`；`Stop` 时调用 `CanvasRuntime::reset_interaction()` 与 `restore_scene_snapshot` 精确还原全部 `CanvasGroup` 作者值、重绑 `TransactionLog` 实体句柄并恢复 `scene_dirty = pre_play_dirty`。

---

## 4. 双端共享原创验收夹具与七场景逐步真值表

### 4.1 夹具资产清单与全局对齐约束（`assets/canvas-group/`）

全部夹具均为原创纯数据与脚本文件（零外部纹理依赖，采用纯色 `UiImage` 以消除纹素滤波误差，全部附带固定 GUID 的 `.meta` 并通过 `npm run check:asset-meta`）：

| 仓库相对路径 | 配对 `.meta` | 用途说明 |
| --- | --- | --- |
| `assets/canvas-group/scenes/Main.mscene.ron` | `Main.mscene.ron.meta` | `1280 × 720` 主验收场景（五大交互分区 + 底部四档 Alpha 纯色校准条）。 |
| `assets/canvas-group/scripts/ScrollTripWatcher.js` | `ScrollTripWatcher.js.meta` | 挂载于 `S4` 两个滚动组，按字段 `tripAtFrame` 与 `disableRaycastsOnly` 在滚动拖拽中途置 `interactable = false` 或 `blocks_raycasts = false`。 |
| `assets/canvas-group/scripts/FormFocusGate.js` | `FormFocusGate.js.meta` | 挂载于 `S5_Form_Group`，在 `frame == 21` 中文 IME `Composing` 期间将父组 `interactable` 置 `false`。 |
| `assets/canvas-group/repros/events-720p.ron` | `events-720p.ron.meta` | `1280 × 720`（`1.0×`）双端共享 23 步确定性事件回放脚本。 |
| `assets/canvas-group/repros/events-540p.ron` | `events-540p.ron.meta` | `960 × 540`（`0.75×` 精确整数像素）缩放同构复验脚本。 |

- **全局几何与配色约定**：
  - `MainCamera2D`（`stable_id = 1`）：正交清屏纯黑 `[0.0, 0.0, 0.0, 1.0]`（`RGBA8 = [0, 0, 0, 255]`）。
  - `Root_Canvas`（`stable_id = 10`）：`ScreenSpaceOverlay`、`pixel_perfect = true`、`first_selected = Unassigned`、`send_navigation_events = true`，`CanvasScaler` 为 `ScaleWithScreenSize { reference_resolution: [1280.0, 720.0], match_width_or_height: 0.5 }`。
  - 全部控件顶左像素框 `[x_min, y_min, x_max, y_max]` 四分量均为 **`4` 的整数倍**（`720p` 与 `540p` 下边界与中心均为精确整数像素），子节点统一采用左上锚点／枢轴 `anchor_min = [0.0, 1.0], anchor_max = [0.0, 1.0], pivot = [0.0, 1.0]`。参与像素比对的按钮五态乘算色统一显式设为 `[1.0, 1.0, 1.0, 1.0]`，使输出 Alpha 严格等于 `image.color.a * effective_alpha`。

### 4.2 `Main.mscene.ron` 实体拓扑与初始参数表

| `stable_id` | 实体名称 | `parent / sib` | `1280 × 720` 顶左框 `[x_min, y_min, x_max, y_max]`（中心） | 初始 `CanvasGroup` `(α, inter, block, ignore)` | 核心组件与回调配置 |
| --- | --- | --- | --- | --- | --- |
| `1` | `MainCamera2D` | `None / 0` | `[0, 0, 1280, 720]` | `None` | `Camera3D(Orthographic, SolidColor=[0,0,0,1])` |
| `10` | `Root_Canvas` | `None / 1` | `[0, 0, 1280, 720]` | `None` | `UiCanvas(ScreenSpaceOverlay)` + `CanvasScaler(1280×720)` |
| `11..15` | `Echo_S1` .. `Echo_S5` | `10 / 0..4` | 顶栏 `Y ∈ [8, 40]`（`raycast_target=false`） | `None` | 5 枚状态回显 `UiText` |
| `101` | `S1_Under_Btn` | `10 / 5` | `[48, 80, 352, 176]`（`(200, 128)`；左 `(104, 128)` 未遮挡） | `None` | 钴蓝 `UiImage([32/255, 160/255, 240/255, 1.0])` + `UiButton`，`SetText("Echo_S1", "S1:Under={clicks}")` |
| `102` | `S1_Ghost_Group` | `10 / 6` | `[160, 80, 352, 176]`（覆盖 `101` 右半） | **`(0.0, true, true, false)`** | 透明但可交互组 |
| `103` | `S1_Ghost_Btn` | `102 / 0` | `[160, 80, 352, 176]`（`(256, 128)`） | `None`（有效 `0.0, T, T`） | 绯红 `UiImage([240/255, 51/255, 51/255, 1.0])` + `UiButton`，`SetText("Echo_S1", "S1:Ghost={clicks}")` |
| `201` | `S2_UnderA_Btn` | `10 / 7` | `[432, 80, 616, 176]`（`(524, 128)`） | `None` | 底层按钮，`SetText("Echo_S2", "S2:UnderA={clicks}")` |
| `202` | `S2_BlockerA_Group` | `10 / 8` | `[432, 80, 616, 176]`（全覆盖 `201`） | **`(0.6, false, true, false)`** | 禁用但阻断射线组（组 A） |
| `203` | `S2_ShieldA_Btn` | `202 / 0` | `[432, 80, 616, 176]`（`(524, 128)`） | `None`（有效 `0.6, F, T`） | 顶层屏蔽按钮，`SetText("Echo_S2", "S2:ShieldA={clicks}")` |
| `210` | `S2_UnderB_Scroll` | `10 / 9` | `[640, 80, 824, 272]`（`(732, 176)`） | `None` | `ScrollRect(vertical=true, Clamped, sensitivity=32.0)`，含 `211 Viewport(RectMask2D)`、`212 Content [640,80,824,400]`（可滚 `128 px`）及 `213 S2_UnderB_Btn [656,96,808,160]`（初态 `(732, 128)`） |
| `220` | `S2_PassB_Group` | `10 / 10` | `[640, 80, 824, 272]`（全覆盖 `210`） | **`(0.5, false, false, false)`** | 禁用且穿透射线组（组 B） |
| `221` | `S2_OverlayB_Btn` | `220 / 0` | `[640, 80, 824, 272]`（`(732, 176)`） | `None`（有效 `0.5, F, F`） | 顶层穿透按钮，`SetText("Echo_S2", "S2:OverB={clicks}")` |
| `300` | `S3_Backdrop` | `10 / 11` | `[856, 64, 1248, 352]` | `None` | 纯黑底板 `UiImage([0,0,0,1], raycast_target=false)` |
| `301` | `S3_UnderNormal_Btn` | `10 / 12` | `[960, 96, 1048, 160]`（`(1004, 128)`） | `None` | 置于 `322` 正下方的底层按钮，`SetText("Echo_S3", "S3:UnderNorm={clicks}")` |
| `310` | `S3_Nested_OuterGroup` | `10 / 13` | `[864, 80, 1240, 344]` | **`(0.5, false, false, false)`** | 嵌套外层父组；含纯青色块 `311 S3_Outer_Swatch [1064,96,1224,160]`（`(1144,128)`，有效 `α=0.50`） |
| `320` | `S3_Normal_ChildGroup` | `310 / 1` | `[872, 96, 1048, 160]` | **`(0.5, true, true, false)`** | 普通子组 -> 有效 **`(0.25, F, F)`**；含色块 `321 [872,96,952,160]`（`(912,128)`）与按钮 `322 S3_NormalChild_Btn [960,96,1048,160]` |
| `330` | `S3_Exempt_ChildGroup` | `310 / 2` | `[872, 184, 1224, 336]` | **`(0.8, true, true, true)`** | 豁免子组 -> 有效 **`(0.80, T, T)`**；含色块 `331 [872,192,952,256]`（`(912,224)`）与按钮 `332 S3_ExemptChild_Btn [960,192,1216,256]`（`(1088,224)`） |
| `340` | `S3_Exempt_GrandchildGroup` | `330 / 2` | `[872, 268, 1224, 332]` | **`(0.5, true, true, false)`** | 豁免子组之孙组 -> 有效 **`(0.40, T, T)`**；含色块 `341 [872,268,952,332]`（`(912,300)`）与按钮 `342 S3_ExemptGrand_Btn [960,268,1216,332]`（`(1088,300)`） |
| `405` | `S4_UnderInteract_Btn` | `10 / 14` | `[48, 384, 368, 496]`（`(208, 440)`） | `None` | `400` 正下方防穿透哨兵按钮，`SetText("Echo_S4", "S4:UnderA={clicks}")` |
| `400` | `S4_InteractScroll_Group` | `10 / 15` | `[48, 384, 368, 496]`（高 `112`） | **`(1.0, true, true, false)`** | 挂载 `ScrollTripWatcher.js(tripAtFrame=13, disableRaycastsOnly=false)`；含 `401 S4_Interact_Scroll`（`402 Viewport`、`403 Content [48,384,368,696]` 可滚 `200 px`、内嵌按钮 `404 S4_InteractInner_Btn [64,400,352,464]`） |
| `420` | `S4_UnderRaycast_Btn` | `10 / 16` | `[48, 520, 368, 632]`（`(208, 576)`） | `None` | `410` 正下方穿透与防误触哨兵按钮，`SetText("Echo_S4", "S4:UnderB={clicks}")` |
| `410` | `S4_RaycastScroll_Group` | `10 / 17` | `[48, 520, 368, 632]`（高 `112`） | **`(1.0, true, true, false)`** | 挂载 `ScrollTripWatcher.js(tripAtFrame=17, disableRaycastsOnly=true)`；含 `411 S4_Raycast_Scroll`（`412 Viewport`、`413 Content [48,520,368,832]` 可滚 `200 px`、内嵌按钮 `414 S4_RaycastInner_Btn [64,536,352,600]`） |
| `500` | `S5_Form_Group` | `10 / 18` | `[512, 392, 960, 648]` | **`(1.0, true, true, false)`** | 挂载 `FormFocusGate.js(tripAtFrame=21)` |
| `501` | `S5_Name_Input` | `500 / 0` | `[528, 408, 880, 464]`（`(704, 436)`） | `None` | `UiInputField(text="Hero", limit=16, SingleLine)`，`on_value_changed = SyncText("Echo_S5", "S5:Live=")` |
| `504` | `S5_Submit_Btn` | `500 / 1` | `[528, 480, 880, 536]`（`(704, 508)`） | `None`（随父组一同禁用） | 普通组内按钮，`SetText("Echo_S5", "S5:Submit={clicks}")` |
| `510` | `S5_Island_Btn` | `500 / 2` | `[528, 552, 880, 608]`（`(704, 580)`） | **`(1.0, true, true, true)`** | 同父豁免孤岛按钮，点击执行 `SetCanvasGroupState(target_name="S5_Island_Btn", interactable=Some(false))` |
| `530` | `S5_OutsideFallback_Btn` | `10 / 19` | `[984, 552, 1232, 608]`（`(1108, 580)`） | `None` | 组外欧氏最近距离后备按钮（距 `510` 中心 $d^2 = 163216.0$ 全场唯一最小），`SetText("Echo_S5", "S5:Out={clicks}")` |
| `600..604` | `Ref_Backdrop` + `Ref_Alpha025/040/050/080` | `10 / 20..24` | 底栏 `[32, 672, 480, 708]`；色块中心 `(92,690)/(196,690)/(300,690)/(404,690)` | `None` | 无 `CanvasGroup` 单层纯青 `UiImage([0, 1, 1, 0.25/0.40/0.50/0.80])` 校准基准 |

两份验收脚本源码如下：

```javascript
// assets/canvas-group/scripts/ScrollTripWatcher.js
export default {
  fields: {
    tripAtFrame: { type: "i32", default: 13 },
    disableRaycastsOnly: { type: "bool", default: false },
  },
  onUpdate(ctx, _dt) {
    if (ctx.time.frame === this.tripAtFrame) {
      if (this.disableRaycastsOnly) {
        ctx.setCanvasGroupBlocksRaycasts(false);
      } else {
        ctx.setCanvasGroupInteractable(false);
      }
    }
  },
};

// assets/canvas-group/scripts/FormFocusGate.js
export default {
  fields: { tripAtFrame: { type: "i32", default: 21 } },
  onUpdate(ctx, _dt) {
    if (ctx.time.frame === this.tripAtFrame) {
      ctx.setCanvasGroupInteractable(false);
    }
  },
};
```

### 4.3 七大必测场景覆盖矩阵与 23 步双端共享回放真值表

| 必测场景 | 对应实体与步骤 | 核心像素与交互真值断言 |
| --- | --- | --- |
| **1) 透明但可交互** | `101..103` · `G0..G4` | `(256, 128)` RGBA8 与未遮挡区 `(104, 128)` `±0` 相等（`[32, 160, 240, 255]`，零绯红渗出）；点击与 `ShiftTab -> Tab -> Space` 均触发顶层 `S1_Ghost_Btn`（`count = 2`），底层 `S1_Under_Btn` 恒为 **`0`**。 |
| **2) 禁用与穿透** | `201..221` · `G5..G7` | 组 A `(0.6, F, T)` 点击被阻断，`S2_ShieldA_Btn = 0` 且 `S2_UnderA_Btn = 0`；组 B `(0.5, F, F)` 点击与 `Wheel(0, -2)` 穿透触发 `S2_UnderB_Btn = 1` 并驱动 `S2_UnderB_Scroll` 上移 **`64.0 px`**（`n_y = 0.5`）。 |
| **3) 嵌套父组与豁免** | `300..342` · `G0, G8..G11` | `(1144,128)`、`（912,128)`、`(912,224)`、`(912,300)` 四处色块分别匹配 `Ref_Alpha050 / 025 / 080 / 040`（`±1`）；点击 `(1004,128)` 穿透 `S3_NormalChild_Btn` 命中 `S3_UnderNormal_Btn = 1`；`Tab` 跳过 `322` 落焦 `S3_ExemptChild_Btn`（`Space` 触发 `1` 次），点击孙组 `S3_ExemptGrand_Btn` 触发 `1` 次。 |
| **4) 拖拽中失效** | `400..420` · `G12..G19` | `S4_Interact_Scroll` 上拖 `48 px` 同帧置 `interactable = false`：立即输出 `reason=ReceiverInvalid`，继续 `Move + Release` 偏移锁定 **`48.0 px`**、内外按钮 **`0` 次**误触，后续新点击 `G15` 仍被 `blocks_raycasts = true` 阻断（`UnderA = 0`）；`S4_Raycast_Scroll` 上拖 `48 px` 同帧置 `blocks_raycasts = false`：立即输出 `reason=ReceiverInvalid`，继续 `Move + Release` 偏移锁定 **`48.0 px`**、`0` 误触，后续新点击 `G19` 穿透触发 `S4_UnderRaycast_Btn = 1`。 |
| **5) 焦点迁移与 IME** | `500..530` · `G20..G23` | `S5_Name_Input` 在 `Composing("zhang")` 期间父组置 `interactable = false`：同帧丢弃 `"zhang"`、保留已提交 `"Hero!"`、关闭 IME，按第 1 级恢复链跳过 `S5_Submit_Btn` 迁入同父豁免孤岛 `S5_Island_Btn`；按 `Enter` 自禁用后同帧按第 3 级欧氏最近距离（$d^2 = 163216.0$）迁往 `S5_OutsideFallback_Btn`，`Space` 确认 `Out = 1`。 |
| **6) 撤销与 Play/Stop** | Editor `--verify-canvas-group` | 空实体挂载／移除单事务往返；父组 `Alpha` 滑条 3 步拖动实时变暗且合并为 **`1` 条**事务（豁免子树像素 `±0` 不变）；移除父组与 `Undo` 同帧整树透明度与穿透状态翻转；`Play` 期四组失效后 `Stop` 完整还原 `(1.0, true, true)`、像素 `±0` 一致且 **`scene_dirty == false`**。 |
| **7) 旧场景零回归** | `canvas-2d-mvp` · `canvas-mask-scroll-input` · `canvas-focus-navigation` | 全部实体 `ui_canvas_group == None`，首帧像素、交互计数、焦点回放与归档保存往返 `100%` 零差异。 |

`assets/canvas-group/repros/events-720p.ron`（`events-540p.ron` 将所有指针像素坐标精确乘以 `0.75`）23 步真值表：

| 步骤 | 注入事件（`720p` 顶左物理像素） | 帧末 `focused_entity (mode)` | 关键运行态不变量 | 标准输出日志（按行序） |
| --- | --- | --- | --- | --- |
| `G0` | *（`begin_play` + 首帧 `refresh`）* | `None (None)` | `(256,128)` RGBA8 == `[32,160,240,255]` | `Canvas focus: entity=None mode=None` |
| `G1` | `Frame([Press(256.0, 128.0), Release(256.0, 128.0)])` | `S1_Ghost_Btn (Selected)` | 透明按钮拦截：`Ghost=1, Under=0` | `Canvas click: button="S1_Ghost_Btn" count=1`<br/>`Canvas focus: entity="S1_Ghost_Btn" mode=Selected` |
| `G2` | `ShiftTab` | `S1_Under_Btn (Selected)` | 同行带逆序回退至 `101` | `Canvas focus: entity="S1_Under_Btn" mode=Selected` |
| `G3` | `Tab` | `S1_Ghost_Btn (Selected)` | `α=0.0` 仍在 `Tab` 环内 | `Canvas focus: entity="S1_Ghost_Btn" mode=Selected` |
| `G4` | `Key(Space)` | `S1_Ghost_Btn (Selected)` | 键盘确认：`Ghost=2, Under=0` | `Canvas click: button="S1_Ghost_Btn" count=2` |
| `G5` | `Frame([Press(524.0, 128.0), Release(524.0, 128.0)])` | `None (None)` | 组 A 阻断射线：`ShieldA=0, UnderA=0` | `Canvas focus: entity=None mode=None` |
| `G6` | `Frame([Press(732.0, 128.0), Release(732.0, 128.0)])` | `S2_UnderB_Btn (Selected)` | 组 B 穿透点击：`OverB=0, UnderB=1` | `Canvas click: button="S2_UnderB_Btn" count=1`<br/>`Canvas focus: entity="S2_UnderB_Btn" mode=Selected` |
| `G7` | `Wheel(732.0, 176.0, 0.0, -2.0)` | `S2_UnderB_Btn (Selected)` | 组 B 穿透滚轮：`y = 64.0, n_y = 0.5` | *（无新增焦点／点击／取消行）* |
| `G8` | `Frame([Press(1004.0, 128.0), Release(1004.0, 128.0)])` | `S3_UnderNormal_Btn (Selected)` | 普通子组 `(0.25,F,F)` 穿透：`Norm=0, UnderNorm=1` | `Canvas click: button="S3_UnderNormal_Btn" count=1`<br/>`Canvas focus: entity="S3_UnderNormal_Btn" mode=Selected` |
| `G9` | `Tab` | `S3_ExemptChild_Btn (Selected)` | 跳过禁用 `322`，落入豁免子组 `332` | `Canvas focus: entity="S3_ExemptChild_Btn" mode=Selected` |
| `G10` | `Key(Space)` | `S3_ExemptChild_Btn (Selected)` | 激活豁免子组：`Exempt=1` | `Canvas click: button="S3_ExemptChild_Btn" count=1` |
| `G11` | `Frame([Press(1088.0, 300.0), Release(1088.0, 300.0)])` | `S3_ExemptGrand_Btn (Selected)` | 点击孙组 `(0.40,T,T)`：`Grand=1` | `Canvas click: button="S3_ExemptGrand_Btn" count=1`<br/>`Canvas focus: entity="S3_ExemptGrand_Btn" mode=Selected` |
| `G12` | `Press(208.0, 440.0)` | `S3_ExemptGrand_Btn (Selected)` | 按下 `404`，`401` 进入 `Pending` | *（无新增行）* |
| `G13` | `Move(208.0, 392.0)`（`frame == 13`） | `None (None)` | 滚动接管上移 `48 px` 后脚本置 `interactable=false`：**同帧取消拖拽并置 `Suppressed`** | `Canvas cancel: reason=ScrollCapture`<br/>`Canvas focus: entity=None mode=None`<br/>`Canvas cancel: reason=ReceiverInvalid` |
| `G14` | `Frame([Move(208.0, 344.0), Release(208.0, 344.0)])` | `None (None)` | 偏移锁定 `48.0`，`InnerA=0, UnderA=0` | *（无新增行）* |
| `G15` | `Frame([Press(208.0, 440.0), Release(208.0, 440.0)])` | `None (None)` | `blocks_raycasts=true` 阻断新点击：`UnderA=0` | *（无新增行）* |
| `G16` | `Press(208.0, 568.0)` | `None (None)` | 按下 `414`，`411` 进入 `Pending` | *（无新增行）* |
| `G17` | `Move(208.0, 520.0)`（`frame == 17`） | `None (None)` | 滚动接管上移 `48 px` 后脚本置 `blocks_raycasts=false`：**同帧取消拖拽并置 `Suppressed`** | `Canvas cancel: reason=ScrollCapture`<br/>`Canvas cancel: reason=ReceiverInvalid` |
| `G18` | `Frame([Move(208.0, 472.0), Release(208.0, 472.0)])` | `None (None)` | 偏移锁定 `48.0`，`InnerB=0, UnderB=0` | *（无新增行）* |
| `G19` | `Frame([Press(208.0, 576.0), Release(208.0, 576.0)])` | `S4_UnderRaycast_Btn (Selected)` | 新点击穿透 `410` 命中底层 `420`：`UnderB=1` | `Canvas click: button="S4_UnderRaycast_Btn" count=1`<br/>`Canvas focus: entity="S4_UnderRaycast_Btn" mode=Selected` |
| `G20` | `Frame([Press(704.0, 436.0), Release(704.0, 436.0), Text("!"), ImePreedit("zhang", Some((0, 5)))])` | `S5_Name_Input (Composing)` | 提交 `"Hero!"`，进入预编辑 `"zhang"`（`ime_allowed=true`） | `Canvas value-changed: input="S5_Name_Input" text="Hero!" count=1`<br/>`Canvas focus: entity="S5_Name_Input" mode=Composing` |
| `G21` | `StepMs(16)`（`frame == 21`） | **`S5_Island_Btn (Selected)`** | 父组禁用：丢弃 `"zhang"`、保 `"Hero!"`、关 IME，第 1 级迁入同父孤岛 `510` | `Canvas focus: entity="S5_Island_Btn" mode=Selected` |
| `G22` | `Key(Enter)` | **`S5_OutsideFallback_Btn (Selected)`** | 孤岛自禁用（`count=1`），第 3 级最近距离迁往组外 `530` | `Canvas click: button="S5_Island_Btn" count=1`<br/>`Canvas focus: entity="S5_OutsideFallback_Btn" mode=Selected` |
| `G23` | `Key(Space)` | `S5_OutsideFallback_Btn (Selected)` | 确认组外后备按钮：`Out=1` | `Canvas click: button="S5_OutsideFallback_Btn" count=1` |

### 4.4 双端无头自动验收与批次复现命令

临时验证产物统一输出至 `tmp/docs-artifacts/testing-batches/canvas-group/`（严禁写入 `docs/`）：

```powershell
$ErrorActionPreference = 'Stop'
$proof = 'tmp/docs-artifacts/testing-batches/canvas-group'
New-Item -ItemType Directory -Force -Path $proof | Out-Null

python scripts/check-arch.py
npm run check:asset-meta
cargo test --locked -p me-ui -p me-scene -p me-ui-bridge -p me-script -p me-editor -p me-player
cargo build --locked --release -p me-editor -p me-player

.\target\release\me-editor.exe --nographics --verify-canvas-group "$proof/editor" | Tee-Object "$proof/editor.log"
.\target\release\me-player.exe --project . --scene assets/canvas-group/scenes/Main.mscene.ron --width 1280 --height 720 --canvas-event-script assets/canvas-group/repros/events-720p.ron --headless-capture "$proof/player-final-720p.png" | Tee-Object "$proof/player-720p.log"
.\target\release\me-player.exe --project . --scene assets/canvas-group/scenes/Main.mscene.ron --width 960 --height 540 --canvas-event-script assets/canvas-group/repros/events-540p.ron --headless-capture "$proof/player-final-540p.png" | Tee-Object "$proof/player-540p.log"
```

- **双分辨率同构门槛**：`player-720p.log` 与 `player-540p.log` 中匹配 `^Canvas (focus|click|value-changed|cancel):` 的 `28` 行事件序列必须 `100%` 逐行一致。
- **活动桌面待测登记项**（纳入 `docs/testing-batches.md` 窗口级走查，不阻塞无头验收）：1) Windows 原生中文输入法候选浮窗在父 `CanvasGroup.interactable = false` 同帧立即收起；2) 有窗口鼠标拖出 Inspector 边界松开 `"CanvasGroupAlphaSlider"` 稳定合并为单条撤销事务。
