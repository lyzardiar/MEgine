# 运行态 Canvas 固定行高虚拟列表规格（`UiVirtualList`）

- **任务编号**：`task_fecea514`
- **文档状态**：正式设计规格（供实现与 `task_37ce6a10` UE 验收使用）
- **适用分支**：`rewrite/v2`（Rust `edition = "2024"`）
- **写作准则**：ASD-STE100（主动语态、短句、单一陈述、术语唯一）
- **关联源码与前置规格**：
  - 滚动与自动布局纯数学底座：[scroll_math.rs](file:///G:/work/github/MEgine/crates/me-ui/src/scroll_math.rs)、[auto_layout.rs](file:///G:/work/github/MEgine/crates/me-ui/src/auto_layout.rs)、[rect_layout.rs](file:///G:/work/github/MEgine/crates/me-ui/src/rect_layout.rs)
  - 编辑器固定行高虚拟化参照：[panels.rs](file:///G:/work/github/MEgine/crates/me-editor/src/panels.rs#L235-L275)、[widgets.rs](file:///G:/work/github/MEgine/crates/me-ui/src/widgets.rs#L34-L55)
  - 画布运行时与输入桥接：[canvas.rs](file:///G:/work/github/MEgine/crates/me-ui-bridge/src/canvas.rs)、[canvas_scroll.rs](file:///G:/work/github/MEgine/crates/me-ui-bridge/src/canvas_scroll.rs)、[canvas_fit_scroll.rs](file:///G:/work/github/MEgine/crates/me-ui-bridge/src/canvas_fit_scroll.rs)、[canvas_input.rs](file:///G:/work/github/MEgine/crates/me-ui-bridge/src/canvas_input.rs)
  - 场景归档、事务与脚本宿主：[format.rs](file:///G:/work/github/MEgine/crates/me-scene/src/format.rs)、[control_bindings.rs](file:///G:/work/github/MEgine/crates/me-scene/src/control_bindings.rs)、[canvas_controls.rs](file:///G:/work/github/MEgine/crates/me-script/src/canvas_controls.rs)
  - 前置设计文档：[canvas-mask-scroll-input.md](file:///G:/work/github/MEgine/docs/designs/canvas-mask-scroll-input.md)、[canvas-auto-layout.md](file:///G:/work/github/MEgine/docs/designs/canvas-auto-layout.md)、[canvas-content-fit.md](file:///G:/work/github/MEgine/docs/designs/canvas-content-fit.md)、[canvas-standard-controls.md](file:///G:/work/github/MEgine/docs/designs/canvas-standard-controls.md)、[prefab-instance-overrides.md](file:///G:/work/github/MEgine/docs/designs/prefab-instance-overrides.md)

---

## 0. 模块职责切分与架构门禁边界

为遵守 [check-arch.py](file:///G:/work/github/MEgine/scripts/check-arch.py) 的单文件 `600` 行软上限、`me-ui` 物理零 ECS 依赖及 `me-script` 物理零 `serde_json` 依赖门禁，禁止向已处高水位的 `format.rs`、`transaction.rs`、`scene_ops.rs`、`controls.rs`、`canvas_input.rs` 与 `canvas_nav_input.rs` 堆叠业务逻辑。实现必须按表 0-1 拆分为独立子模块。

| 所属 Crate | 新增／修改文件路径 | 行数预算 | 核心职责与依赖约束 |
| --- | --- | --- | --- |
| `me-ui` | `crates/me-ui/src/virtual_list_math.rs`（新增） | `<= 220` 行 | 提供 `VirtualListPadding`、`VirtualListMetrics`、闭式内容高度、首末可见行开闭区间、同帧偏移重钳制与池容量上界纯函数。**零 ECS 依赖，零 `serde_json`**。 |
| `me-ui` | `crates/me-ui/src/virtual_list_identity.rs`（新增） | `<= 220` 行 | 提供稳定行键 `VirtualRowKey`、键校验器与两遍 Key-Sticky 纯函数对账器。**零 ECS 依赖，零 `serde_json`**。 |
| `me-scene` | `crates/me-scene/src/canvas_virtual_list.rs`（新增） | `<= 280` 行 | 定义 `UiVirtualList`、`SerializedUiVirtualList`、`VirtualListRowBinding`、`VirtualListRuntimeData`、`TransientSceneEntity`、`VirtualListRowInstance`、参数消毒函数、拓扑校验器与去重诊断器 `VirtualListDiagnostics`。 |
| `me-scene` | `crates/me-scene/src/format/virtual_list.rs`（新增） | `<= 140` 行 | 处理 `EntityRecord.ui_virtual_list` 加载消毒、缺失引用 `Missing(id)` 降级、保存快路径判定与二遍绑定挂载。 |
| `me-scene` | `crates/me-scene/src/format/legacy/v{N}.rs`（新增，当前基线 `v18.rs`） | `<= 180` 行 | 冻结升版前 `SceneV{N}` 与 `EntityV{N}` 的 `rkyv` 二进制结构，向升级后的 `EntityRecord` 无损回填 `ui_virtual_list: None`。 |
| `me-scene` | `crates/me-scene/src/virtual_list_transaction.rs`（新增） | `<= 160` 行 | 提供瞬态实体写保护断言、Inspector 编辑事务与删除重连辅助函数；`transaction.rs` 仅做薄转发。 |
| `me-ui-bridge` | `crates/me-ui-bridge/src/canvas_virtual_list.rs`（新增） | `<= 480` 行 | 管理运行态行实例池、`row_template` 双遍克隆与局部引用重映射 $\Phi_{\text{clone}}$、行内声明式绑定与 `Play / Stop` 池销毁。 |
| `me-ui-bridge` | `crates/me-ui-bridge/src/canvas_virtual_list_input.rs`（新增） | `<= 420` 行 | 执行 `PressedRowIdentity` 按压捕获快照、过期点击取消判定、行内焦点与 IME 回收及跨行键柄导航跟随。 |
| `me-script` | `crates/me-script/src/virtual_list_api.rs`（新增） | `<= 340` 行 | 基于 `rquickjs` 强类型编解码列表读写命令与行级生命周期回调。**严禁引入 `serde_json`**。 |
| `me-editor` | `crates/me-editor/src/inspector_virtual_list.rs`（新增） | `<= 320` 行 | 实现 `GameObject > UI > Virtual List` 菜单预设、Inspector 检视、`200px` 窄栏适配、拖拽单事务合并及 `--verify-canvas-virtual-list` 离屏验收。 |
| `me-player` | `crates/me-player/src/canvas_events.rs`（薄扩展） | `<= +60` 行 | 在 `Checkpoint` 新增 `virtual_list: Option<VirtualListCheck>`，并令命名实体查找追加 `Without<TransientSceneEntity>` 过滤。 |

---

## 1. 闭式几何求解、首末行边界、同帧滚动钳制与复用池生命周期

### 1.1 统一符号表与参数规范化规则

全章几何算式在内部统一提升至 IEEE-754 `f64` 求值，输出到 `CanvasRect` 或 `f32` 字段时经有限饱和转换 $\operatorname{finite\_f32}(x) = \operatorname{clamp}(x, -\text{f32::MAX}, \text{f32::MAX}) \text{ as f32}$，并通过 `canon_zero(v)` 将 `-0.0` 归一为 `+0.0`。

| 符号 | 对应字段或变量 | 单位与值域 | 定义 |
| --- | --- | --- | --- |
| $N$ | `item_count: usize` | 行数，$N \in [0, 100\_000]$ | 当前生效的数据总行数（空列表 $N = 0$）。 |
| $H_r$ | `row_height: f32` | Canvas 逻辑单位，$H_r \in [1.0, 16\_384.0]$ | 规范化后的单行固定逻辑高度。 |
| $g$ | `row_spacing: f32` | Canvas 逻辑单位，$g \in [0.0, 16\_384.0]$ | 规范化后的相邻两行垂直逻辑间距。 |
| $S$ | `stride: f64` | Canvas 逻辑单位，$S = H_r + g \ge 1.0$ | 固定行步距（第 $i$ 行顶边至第 $i+1$ 行顶边的垂直跨度）。 |
| $P_l, P_r, P_t, P_b$ | `padding.{left, right, top, bottom}` | Canvas 逻辑单位，$\in [0.0, 16\_384.0]$ | `Content` 容器四边逻辑内边距。 |
| $V_w, V_h$ | `viewport_rect.size()` | Canvas 逻辑单位，$\ge 0.0$ | 当前帧 `ScrollRect.viewport` 在自身未旋转 Y-up 局部空间下的净宽高（扣除 `RectMask2D.padding` 后）。 |
| $C_w, C_h(N)$ | `content_size` | Canvas 逻辑单位，$\ge 0.0$ | 当前帧 `ScrollRect.content` 的运行时逻辑宽高。 |
| $\Delta_y$ | `overflow_y` | Canvas 逻辑单位，$\ge 0.0$ | 垂直可滚动余量 $\Delta_y = \max(0.0, C_h(N) - V_h)$。 |
| $s_y, s'_y$ | `scroll_offset_y` | Canvas 逻辑单位 | 钳制前／钳制后的顶部向下滚动偏移（$s'_y = 0.0$ 表示 `Content` 顶边对齐 `Viewport` 顶边；向下浏览后续行时 $s'_y > 0.0$）。 |
| $K$ | `overscan_rows: usize` | 行数，$K \in [0, 16]$ | 核心可见区间上下两端对称扩展的缓冲行数。 |
| $M_{\text{extra}}$ | `max_pool_extra: usize` | 实例数，$M_{\text{extra}} \in [0, 64]$ | 帧末允许驻留在空闲池中的最大休眠行子树根数量。 |

`VirtualListMetrics::new` 在构造阶段一次性完成参数消毒，后续全部查询方法保证零 `NaN`、零除零与零整数转换溢出：

| 输入参数 | 默认常量 | 非法输入条件 | 确定性规范化结果 |
| --- | --- | --- | --- |
| `item_count` | `0` | `> MAX_VIRTUAL_LIST_ITEMS`（`100_000`） | 钳制为 `100_000`。 |
| `row_height` | `DEFAULT_ROW_HEIGHT = 48.0` | `!is_finite()`（`NaN` 或 $\pm\infty$） | 回退为 `48.0`。 |
| `row_height` | `MIN_ROW_HEIGHT = 1.0` | 有限值超界 | 钳制至 `[1.0, 16_384.0]`，阻断 $V_h / S \to \infty$ 造成的实例爆炸。 |
| `row_spacing` | `0.0` | `!is_finite()` 或超界 | 非有限值回退 `0.0`；有限值钳制至 `[0.0, 16_384.0]`。 |
| `padding.{left, right, top, bottom}` | 全 `0.0` | 分量 `!is_finite()` 或超界 | 非有限分量回退 `0.0`；有限分量钳制至 `[0.0, 16_384.0]`。 |
| `overscan_rows` | `DEFAULT_OVERSCAN_ROWS = 1` | `> MAX_OVERSCAN_ROWS`（`16`） | 钳制为 `16`。 |
| `max_pool_extra` | `DEFAULT_MAX_POOL_EXTRA = 4` | `> MAX_POOL_EXTRA_LIMIT`（`64`） | 钳制为 `64`。 |

`crates/me-ui/src/virtual_list_math.rs` 公共签名定义如下：

```rust
use crate::rect_layout::CanvasRect;
use crate::scroll_math::ScrollMovement;
use std::ops::Range;

pub const MIN_ROW_HEIGHT: f32 = 1.0;
pub const DEFAULT_ROW_HEIGHT: f32 = 48.0;
pub const MAX_VIRTUAL_METRIC: f32 = 16_384.0;
pub const DEFAULT_OVERSCAN_ROWS: u32 = 1;
pub const MAX_OVERSCAN_ROWS: u32 = 16;
pub const DEFAULT_MAX_POOL_EXTRA: u32 = 4;
pub const MAX_POOL_EXTRA_LIMIT: u32 = 64;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct VirtualListPadding {
    pub left: f32,
    pub right: f32,
    pub top: f32,
    pub bottom: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VirtualListMetrics {
    item_count: usize,
    row_height: f32,
    row_spacing: f32,
    padding: VirtualListPadding,
    overscan_rows: usize,
    max_pool_extra: usize,
}

impl VirtualListMetrics {
    pub fn new(
        item_count: usize,
        row_height: f32,
        row_spacing: f32,
        padding: VirtualListPadding,
        overscan_rows: u32,
        max_pool_extra: u32,
    ) -> Self;

    pub fn content_height(self) -> f32;
    pub fn max_scroll(self, viewport_height: f32) -> f32;
    pub fn clamp_scroll_offset(
        self,
        viewport_height: f32,
        previous_scroll_y: Option<f32>,
        authored_normalized_y: f32,
        movement: ScrollMovement,
    ) -> f32;
    pub fn normalized_vertical(self, viewport_height: f32, scroll_y: f32, movement: ScrollMovement) -> f32;
    pub fn row_top_offset(self, index: usize) -> Option<f32>;
    pub fn row_rect(self, content_local: CanvasRect, index: usize) -> Option<CanvasRect>;
    pub fn visible_range(self, viewport_height: f32, scroll_y: f32) -> Range<usize>;
    pub fn overscan_range(self, viewport_height: f32, scroll_y: f32) -> Range<usize>;
    pub fn ensure_row_visible(self, viewport_height: f32, scroll_y: f32, index: usize) -> f32;
    pub fn max_active_rows_bound(self, viewport_height: f32) -> usize;
    pub fn max_total_instances_bound(self, viewport_height: f32) -> usize;
}
```

### 1.2 闭式内容高度、Y-up 行坐标映射与同帧滚动钳制

1. **栅栏无尾距 `content_height` 公式（$O(1)$ 闭式求解）**：
   $$C_h(N) = \begin{cases} 0.0, & N = 0 \\[6pt] \operatorname{finite\_f32}\!\Big(P_t + P_b + (N - 1) \cdot S + H_r\Big), & N \ge 1 \end{cases}$$
   - 当 $N \ge 1$ 时，$N$ 行之间仅有 $N - 1$ 个行间间距，末行 `N - 1` 之后禁止追加第 $N$ 个冗余 `row_spacing`（保证滚到底部时末行底边精确贴齐 $v_{y\min} + P_b$）。
   - 当 $N = 0$ 时强制 $C_h(0) = 0.0$（即使 $P_t + P_b > 0$），保证空列表在任意视口下恒有 $\Delta_y = 0.0$，零空白滚动行程。
2. **Y-up 局部空间下第 $i$ 行坐标与 `RectTransform` 写入算式**：
   设 `Content` 在自身 Y-up 局部空间的包围盒为 $[c_{x\min}, c_{x\max}] \times [c_{y\min}, c_{y\max}]$。对任意合法行 $0 \le i < N$：
   - 相对 `Content` 顶边的向下深度区间为：
     $$d_{\text{top}}(i) = P_t + i \cdot S, \qquad d_{\text{bottom}}(i) = P_t + i \cdot S + H_r$$
   - `Content` Y-up 局部空间矩形为：
     $$x_{\min} = \operatorname{finite\_f32}(c_{x\min} + P_l), \qquad x_{\max} = \operatorname{finite\_f32}\!\big(\max(c_{x\min} + P_l,\; c_{x\max} - P_r)\big)$$
     $$y_{\max}(i) = \operatorname{finite\_f32}\!\big(c_{y\max} - d_{\text{top}}(i)\big), \qquad y_{\min}(i) = \operatorname{finite\_f32}\!\big(c_{y\max} - d_{\text{bottom}}(i)\big)$$
   - 运行时对激活行子树根实体统一覆写顶边水平拉伸 `RectTransform`：
     `anchor_min = [0.0, 1.0]`、`anchor_max = [1.0, 1.0]`、`pivot = [0.0, 1.0]`、`rotation_degrees = 0.0`、`scale = [1.0, 1.0]`、`size_delta = [-(P_l + P_r), H_r]`、`anchored_position = [P_l, -(P_t + i * S)]`。行模板全部严格后代节点（深度 $\ge 1$）保留作者 `RectTransform` 不变。
3. **`FittedScrolls` 同帧滚动重钳制公式**：
   受启用态合法 `UiVirtualList` 托管的 `Content` 实体在 [canvas_fit_scroll.rs](file:///G:/work/github/MEgine/crates/me-ui-bridge/src/canvas_fit_scroll.rs) 中返回 `is_fitted_content == true`，与 `ContentSizeFitter` 共用同帧钳制管线：
   $$\Delta_y = \max(0.0,\; C_h(N) - V_h)$$
   $$s_y^{\text{raw}} = \begin{cases} s_y^{\text{prev}}, & s_y^{\text{prev}} = \texttt{Some}(v) \text{ 且作者 } n_y^{\text{auth}} \text{ 未发生外部覆写} \\[4pt] (1.0 - n_y^{\text{auth}}) \cdot \Delta_y, & s_y^{\text{prev}} = \texttt{None} \text{ 或作者 } n_y^{\text{auth}} \text{ 被外部修改} \end{cases}$$
   $$s'_y = \begin{cases} \operatorname{clamp}(s_y^{\text{raw}},\; 0.0,\; \Delta_y), & \text{movement} = \texttt{Clamped} \\ \operatorname{finite\_f32}(s_y^{\text{raw}}), & \text{movement} = \texttt{Unrestricted} \end{cases}, \qquad n'_y = \begin{cases} \operatorname{clamp}\!\left(1.0 - \dfrac{s'_y}{\Delta_y},\; 0.0,\; 1.0\right), & \Delta_y > 0.0 \land \texttt{Clamped} \\[6pt] 1.0 - \dfrac{s'_y}{\Delta_y}, & \Delta_y > 0.0 \land \texttt{Unrestricted} \\[6pt] 1.0, & \Delta_y = 0.0 \end{cases}$$
   在 `Clamped` 模式下：滚底后数据缩短（$0 < \Delta'_y < s_y^{\text{prev}}$）当帧重钳制为 $s'_y = \Delta'_y, n'_y = 0.0$；缩短至不足一屏或清空（$C_h(N') \le V_h$）当帧重钳制为 $s'_y = 0.0, n'_y = 1.0$；视口放大当帧重钳制填满新增高度；阅读顶中段时尾部追加数据保持 $s'_y = s_y^{\text{prev}}$ 像素级静止。

### 1.3 首末可见行与 `overscan` 窗口的开闭区间边界条件

第 $i$ 行在 `Viewport` 深度窗 $[s'_y, s'_y + V_h]$ 内的一维重叠测度为 $L(i) = \min(d_{\text{bottom}}(i), s'_y + V_h) - \max(d_{\text{top}}(i), s'_y)$。**几何可见性公理**：第 $i$ 行计入 `visible_range`，**当且仅当 $L(i) > 0$**（严格正测度相交；贴边相切 $L(i) = 0$ 不计可见，露出任意 $\varepsilon > 0$ 计入可见）。

1. **空列表与折叠视口短路**：若 $N = 0$ 或 $V_h \le 0.0$（或 $V_h$ 非有限），直接返回 `visible_range = 0..0`、`overscan_range = 0..0`。
2. **非退化闭式索引求解（$N \ge 1 \land V_h > 0.0$）**：
   $$r_0 = \left\lfloor \frac{s'_y - P_t - H_r}{S} \right\rfloor + 1, \qquad r_1 = \left\lceil \frac{s'_y + V_h - P_t}{S} \right\rceil$$
   （先在 `f64` 空间将比值钳制至 $[-(K + 1),\; N + K + 1]$ 再转整数，杜绝 `wasm32` 或极端 `Unrestricted` 偏移溢出；当 $s'_y$ 恰好落入第 $i$ 行与第 $i+1$ 行之间的间距带 $[P_t + i S + H_r,\; P_t + (i+1)S]$ 时，$r_0$ 精确跳过已滑出的第 $i$ 行并给出 $i + 1$。）
3. **半开区间输出**：
   $$i_{\text{vis\_start}} = \operatorname{clamp}(r_0, 0, N), \quad i_{\text{vis\_end}} = \operatorname{clamp}(r_1, 0, N), \quad \text{visible\_range} = \begin{cases} i_{\text{vis\_start}}\texttt{..}i_{\text{vis\_end}}, & i_{\text{vis\_start}} < i_{\text{vis\_end}} \\ \texttt{0..0}, & \text{otherwise} \end{cases}$$
   $$i_{\text{act\_start}} = \operatorname{clamp}(r_0 - K, 0, N), \quad i_{\text{act\_end}} = \operatorname{clamp}(r_1 + K, 0, N), \quad \text{overscan\_range} = \begin{cases} i_{\text{act\_start}}\texttt{..}i_{\text{act\_end}}, & i_{\text{act\_start}} < i_{\text{act\_end}} \\ \texttt{0..0}, & \text{otherwise} \end{cases}$$
   当 $0 < V_h < H_r$（超小正视口）且落在任一行实体内部时，保证 `visible_range.len() >= 1`，修复朴素 `floor(V_h / H_r) == 0` 漏画缺陷。

以参数 $H_r = 40.0,\; g = 8.0\; (S = 48.0),\; P_t = 10.0,\; P_b = 10.0,\; K = 1,\; \texttt{Clamped}$ 给出边界真值参考表：

| 边界工况 | $N$ | $V_h$ | 输入 $s_y^{\text{prev}}$ | $C_h(N)$ | $\Delta_y$ | 钳制后 $s'_y$ | $n'_y$ | `visible_range` | `overscan_range` |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 首帧顶对齐初态 | `100` | `160.0` | `None`（$n_y^{\text{auth}}=1$） | `4812.0` | `4652.0` | `0.0` | `1.000` | `0..4` | `0..5` |
| 顶边部分露出 `0.5` | `100` | `160.0` | `Some(49.5)` | `4812.0` | `4652.0` | `49.5` | `0.989` | `0..5` | `0..6` |
| 顶边精确相切（$d_{\text{bottom}}(0)=50$） | `100` | `160.0` | `Some(50.0)` | `4812.0` | `4652.0` | `50.0` | `0.989` | `1..5`（排除行 `0`） | `0..6` |
| 底边精确相切（$d_{\text{top}}(4)=202$） | `100` | `160.0` | `Some(42.0)` | `4812.0` | `4652.0` | `42.0` | `0.991` | `0..4`（排除行 `4`） | `0..5` |
| 底边部分露出 `0.5` | `100` | `160.0` | `Some(42.5)` | `4812.0` | `4652.0` | `42.5` | `0.991` | `0..5` | `0..6` |
| 滚底后缩短（`100 -> 5`） | `5` | `160.0` | `Some(4652.0)` | `252.0` | `92.0` | **`92.0`** | `0.000` | `1..5` | `0..5` |
| 缩短至不足一屏（`5 -> 2`） | `2` | `160.0` | `Some(92.0)` | `108.0` | `0.0` | **`0.0`** | `1.000` | `0..2` | `0..2` |
| 空列表退化（`N = 0`） | `0` | `160.0` | `Some(92.0)` | **`0.0`** | `0.0` | **`0.0`** | `1.000` | **`0..0`** | **`0..0`** |
| 超小正视口（$V_h = 2.0 < H_r$） | `100` | `2.0` | `Some(10.0)` | `4812.0` | `4810.0` | `10.0` | `0.998` | **`0..1`** | `0..2` |
| 零高度折叠视口（$V_h = 0.0$） | `100` | `0.0` | `Some(10.0)` | `4812.0` | `4812.0` | `10.0` | `0.998` | **`0..0`** | **`0..0`** |

### 1.4 复用池容量 $O(V_h / S)$ 硬上限证明与帧内五阶段收敛时序

设帧末活动行子树根数为 `active_count`（$C_{\text{active}} = \text{overscan\_range.len()}$），空闲池休眠行子树根数为 `pooled_inactive_count`（$C_{\text{inactive}} \le M_{\text{extra}}$），总驻留行子树根数为 `total_row_instances`（$C_{\text{total}} = C_{\text{active}} + C_{\text{inactive}}$）。

**无关数据规模 $N$ 的闭式硬上界定理**：对任意 $N \in \mathbb{N}_0$、任意 $s'_y \in \mathbb{R}$ 与任意合法参数 $S \ge 1.0, K \in [0, 16], M_{\text{extra}} \in [0, 64]$：
- 当 $V_h \le 0.0$ 时：$C_{\text{active}} = 0$，$C_{\text{total}} \le M_{\text{extra}}$；
- 当 $V_h > 0.0$ 时：令 $\frac{s'_y - P_t}{S} = m + f$（$m \in \mathbb{Z}, f \in [0, 1)$），$\beta = \frac{H_r}{S} \in (0, 1]$，$q = \lceil V_h / S \rceil \ge 1$。无论 $0 \le f < \beta$（$r_0 = m, r_1 \le m + q + 1 \implies r_1 - r_0 \le q + 1$）或 $\beta \le f < 1$（$r_0 = m + 1, r_1 \le m + q + 1 \implies r_1 - r_0 \le q$），恒有核心可见行数 $\le \lceil V_h / S \rceil + 1$。对称扩展 $K$ 行并经 `[0, N]` 非扩张钳制后：
  $$C_{\text{active}} \le \min\!\left(N,\; \left\lceil \frac{V_h}{S} \right\rceil + 1 + 2K\right) \le \left\lceil \frac{V_h}{S} \right\rceil + 1 + 2K$$
  $$C_{\text{total}} = C_{\text{active}} + C_{\text{inactive}} \le \left\lceil \frac{V_h}{S} \right\rceil + 1 + 2K + M_{\text{extra}} = O\!\left(\frac{V_h}{S}\right)$$
  默认 `max_pool_extra = 4 >= 1` 吸收连续滚动跨过相切点时的 $\pm 1$ 行波动，实现稳态连续滚动期 **`0` 次实体创建与 `0` 次实体销毁**。

每帧在 `CanvasRuntime::layout_frame_with_text` 内严格执行以下 **5 个串行收敛阶段**：

```mermaid
sequenceDiagram
    autonumber
    participant Host as "脚本 / 作者数据源"
    participant Bridge as "CanvasRuntime 虚拟列表调和器"
    participant Math as "me_ui::VirtualListMetrics"
    participant Fit as "FittedScrolls (ScrollRect)"
    participant Pool as "行实例复用池 (World)"
    participant Frame as "CanvasFrame::rebuild"

    Host->>Bridge: 阶段 1：解析生效行数 N、稳定键序列与 data_revision
    Bridge->>Math: 阶段 2a：计算闭式 content_height = C_h(N)
    Bridge->>Fit: 阶段 2b：结合当前帧 V_h 同帧重钳制 s'_y ∈ [0, Δ_y]
    Bridge->>Math: 阶段 3a：计算 overscan_range = [i_start, i_end)
    alt 稳态快路径 (窗口、data_revision、模板均未变 且 C_inactive <= M_extra)
        Bridge-->>Frame: 跳过池变动，直接复用当帧单次 CanvasFrame::rebuild
    else 调和路径 (跨行滚动 / 数据增删重排 / 视口缩放 / 池收紧)
        Bridge->>Pool: 阶段 3b：第 1 遍 Key-Sticky 保留命中键实例；未命中实例按旧索引降序清理并压入 free_pool 栈顶
        Bridge->>Pool: 阶段 4a：第 2 遍按目标索引升序执行 free_pool.pop() 热复用（空则双遍克隆 row_template），generation += 1
        Bridge->>Pool: 阶段 4b：第 3 遍若 free_pool.len() > M_extra，从栈底淘汰冷槽并递归 despawn 超额子树
        Bridge->>Pool: 阶段 5a：写入 SiblingIndex(i) 与顶边拉伸 RectTransform
        Pool->>Frame: 阶段 5b：执行幂等 CanvasFrame::rebuild_with_text 重算裁剪链与命中框
    end
```

---

## 2. 运行态列表数据、稳定行键重排、按压身份绑定与过期点击取消

### 2.1 稳定行键 `VirtualRowKey` 与运行态数据源模型

1. **稳定行键与唯一性规则（`crates/me-ui/src/virtual_list_identity.rs`）**：
   - `VirtualRowKey(String)` 按精确 UTF-8 字节序列判等（不隐式裁剪首尾空白），合法条件为 `1 <= bytes.len() <= 256` 且不含 `0x00`（`'\0'`）。
   - **脚本写入原子校验**：脚本调用写接口时，若条目总数 `> MAX_VIRTUAL_LIST_ITEMS`（`100_000`）、存在空键／超长键／含 NUL 字节键、同批含重复键或插入已存在键，`me-script` 立即抛出 JS `RangeError` 并回滚本次回调的全部暂存操作，原 `VirtualListRuntimeData` 保持不变。
   - **作者静态计数回退与引擎防御净化**：当宿主实体挂载了 `VirtualListRuntimeData` 时，运行时以 `runtime_data.items` 作为唯一权威数据源（支持 `0` 行空列表）；当未挂载 `VirtualListRuntimeData`（纯编辑器静态预览或无脚本场景）时，按清洗后的 `UiVirtualList.item_count` 合成缺省稳定键 `"row_0000" .. format!("row_{i:04}")`。内部接口 `commit_sanitized` 若收到重复键，保留最小下标首项并按 `(view_id, canvas, list_owner, issue)` 去重输出单次告警。
2. **运行态数据组件与瞬态行实例组件（`crates/me-scene/src/canvas_virtual_list.rs`）**：

```rust
#[derive(Clone, Debug, PartialEq)]
pub enum VirtualRowValue {
    Bool(bool),
    I32(i32),
    F32(f32),
    Text(String),
    Color([f32; 4]),
    Sprite { guid: Option<me_base::AssetGuid>, path: String, slice_id: u32 },
}

#[derive(Clone, Debug, PartialEq)]
pub struct VirtualRowRecord {
    pub key: VirtualRowKey,
    pub interactable: bool,
    pub fields: std::collections::BTreeMap<String, VirtualRowValue>,
}

#[derive(Component, Clone, Debug, Default)]
pub struct VirtualListRuntimeData {
    pub items: Vec<VirtualRowRecord>,
    pub key_to_index: std::collections::HashMap<VirtualRowKey, usize>,
    pub data_revision: u64,
    pub payload_revisions: std::collections::HashMap<VirtualRowKey, u64>,
}

#[derive(Component, Clone, Debug, PartialEq, Eq)]
pub struct VirtualListRowInstance {
    pub list_owner: Entity,
    pub bound_key: Option<VirtualRowKey>,
    pub bound_index: Option<usize>,
    pub generation: u64,
    pub slot_serial: u32,
}
```

- **双射与代数不变量**：任意时刻 `items.len() == key_to_index.len()`；仅因前序行增删导致某键 `K` 索引平移而载荷未变时，`payload_revisions[K]` 保持不变。池化行在活动态（`SceneActive(true)`）必满足 `bound_key == Some(key)`、`bound_index == Some(idx)`、`generation >= 1`；在空闲池态（`SceneActive(false)`）必满足 `bound_key == None`、`bound_index == None`。
- **后代归属索引**：`CanvasFrame::rebuild` 在前序遍历时构建 `row_owners: HashMap<Entity, Entity>`，以 $O(1)$ 将行子树内任意后代节点映射到所属 `row_entity`。

### 2.2 两遍 Key-Sticky 对账与热栈复用策略

记当前帧目标实例化区间为 `overscan_range = i_start..i_end`，目标键集合为 $S_W = \{\text{items}[i].\text{key} \mid i \in i_{\text{start}}..i_{\text{end}}\}$：

1. **第 1 遍（同键原位保留与降序回收入池）**：
   - **命中 $S_W$（原位保留）**：保持 `row_entity` 与 `instance.generation` **严格不变**，更新 `bound_index = Some(new_index)`、`SiblingIndex(new_index as u32)` 与 `RectTransform`。仅当 `applied_payload_rev != payload_revisions[&old_key]`（或声明式 `FormatChildText` 引用了变化的 `{index}`／`{number}`）时刷新字段并调用 `onVirtualListRowBind`；否则零回调保留行内按压态、焦点与 `UiInputField` 编辑／IME 组合态。
   - **未命中 $S_W$（失配回收）**：按旧 `bound_index` **降序**遍历失配活动行（使最小旧索引最后压入 `free_pool` 栈顶、优先在下一遍被热弹出复用）：先调用可选 `onVirtualListRowRecycle(row_entity, old_key, generation)`；关闭归属该子树的展开态 `UiDropdown`；若该子树持有文本焦点则执行 `cancel_preedit()` + `blur()`；若该子树持有在途指针或键柄按压则立即触发 `RowIdentityStale` 取消；随后置 `SceneActive(false)`、`bound_key = None`、`bound_index = None` 并执行 `free_pool.push(row_entity)`。
2. **第 2 遍（升序热分配与 `generation` 递增）**：
   - 按 `target_index` 从 `i_start` 到 `i_end - 1` 升序遍历尚未绑定实例的目标键：优先调用 `free_pool.pop()` 弹出栈顶空闲子树（池空时按 §3.2.2 双遍克隆 `row_template`，初值 `generation = 0`），执行 `instance.generation = instance.generation.wrapping_add(1)`，写入 `bound_key = Some(key)`、`bound_index = Some(target_index)`、`SiblingIndex(target_index as u32)`、`RectTransform` 与 `SceneActive(true)`，以静默模式（`notify = false`）应用声明式绑定后调用 `onVirtualListRowBind`。
3. **第 3 遍（栈底冷槽裁剪）**：
   - 若 `free_pool.len() > max_pool_extra`，从 `free_pool` 栈底移除最早入池的超额冷槽（`free_pool.drain(0 .. excess)`）并递归 `despawn` 整棵子树。

| 数据变更场景 | 第 1 遍（Key-Sticky）动作 | 第 2 遍／第 3 遍动作 | `generation` 真值 |
| --- | --- | --- | --- |
| **头部插入新行** | 仍在窗口内的原键原位保留并下移坐标；挤出底部的行入池。 | 弹出刚回收的热槽绑定新首行。 | 保留行**不变**；新首行槽 **`+1`**。 |
| **删除可见行** | 被删行回收压入栈顶；其余同窗存活键原位保留并上移填补。 | 弹出热槽绑定底部新滑入窗口的行。 | 存活行**不变**；新滑入行槽 **`+1`**。 |
| **万行骤缩至短表／空表** | 原末屏全部活动行降序回收入池。 | 弹出所需槽绑定顶部行，栈底超 `max_pool_extra` 的多余槽当帧递归销毁。 | 新绑定的顶部行槽 **`+1`**。 |
| **同窗口内局部重排** | 窗口内全部存活键 `100%` 命中原位保留，仅交换 `bound_index`、`SiblingIndex` 与纵向坐标。 | **`0` 次**池弹出，**`0` 次**实体新建。 | 全部实例**不变**。 |
| **滑出窗口后再滚回** | 滑出帧清空 `bound_key` 回收入池。 | 重入帧从池弹出实例重新绑定。 | 即使分回同一 `Entity`，`generation` 严格 **`+1`**。 |

### 2.3 指针按压身份绑定与过期点击取消（Stale Click Cancel）契约

当 `CanvasRuntime::route_pointer` 处理 `PointerAction::Press(Left)` 且命中的交互接收器 `pressed_entity`（`UiButton`、`UiToggle`、`UiDropdown`、`UiSlider` 或 `UiInputField`）位于 `CanvasFrame.row_owners` 映射的某行子树 `row_entity` 内时，`RoutedPointer` 同步记录不可变快照 `PressedRowIdentity`（键盘／手柄 `SubmitLatch` 同步记录同构快照）：

```rust
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PressedRowIdentity {
    pub pressed_entity: Entity,
    pub row_entity: Entity,
    pub list_owner: Entity,
    pub pressed_row_key: VirtualRowKey,
    pub pressed_generation: u64,
}
```

在 [canvas_input.rs](file:///G:/work/github/MEgine/crates/me-ui-bridge/src/canvas_input.rs#L44-L52) 的 `CanvasCancelReason` 新增变体 **`RowIdentityStale`**。在后续任意 `layout_frame`、`route_pointer` 或 `route_wheel` 调用中，**当且仅当满足表 2-1 六项条件之一（$C_1 \lor C_2 \lor C_3 \lor C_4 \lor C_5 \lor C_6$）时，立即判定该按压过期并取消捕获**：

| 条件 | 判定名称 | 精确触发谓词 | 典型运行时场景 | `CanvasCancelReason` |
| --- | --- | --- | --- | --- |
| **$C_1$** | **目标行键消失** | 当前生效键集不再包含 `pressed_row_key` | 按住期间脚本删除该行、缩短列表或清空列表。 | `RowIdentityStale` |
| **$C_2$** | **行实例回收入池或失活** | `!active_in_world(row_entity)` 或 `inst.bound_key.is_none()` | 按住期间行滑出 `overscan_range` 进入空闲池或被销毁。 | `RowIdentityStale` |
| **$C_3$** | **原槽换绑其他行键** | `inst.list_owner != list_owner \|\| inst.bound_key != Some(pressed_row_key)` | 原 `Entity` 在同一屏幕像素处被热复用给另一逻辑行（仍激活可见）。 | `RowIdentityStale` |
| **$C_4$** | **绑定代次断裂** | `inst.generation != pressed_generation` | 目标键短暂滑出后重入窗口并碰巧分回同一 `Entity`。 | `RowIdentityStale` |
| **$C_5$** | **子控件失能或遮罩全裁** | `!control_interactable(pressed_entity)` 或 `clipped_screen_rect(pressed_entity).is_none()` | 行仍在 `overscan` 缓冲内但已被 `Viewport` `RectMask2D` 完全裁出可见区，或控件被置灰禁用。 | `ReceiverInvalid` |
| **$C_6$** | **滚动拖拽接管或滚轮介入** | 指针位移 `>= effective_drag_threshold_px`（默认 `6.0 px`）或按住期间触发有效滚轮／程序滚动位移 | 用户在行按钮上按下后拖动列表或拨动滚轮。 | `ScrollCapture`（拖拽）／`Wheel`（滚轮） |

**过期取消原子清理与防串击锁存**：
1. 清空 `pressed_row`、`button`、`standard_press`、`slider`、`input_press` 与 `input_selection` 全部五条子捕获通道，向 `runtime.cancels` 推入 1 条携带对应 `cancel_reason` 的 `PointerAction::Cancel` 事件（`SubmitLatch` 同步清零）。
2. 若左键仍按下（`pointer.left_down == true`）：命中 $C_6$ 拖拽时转入 `ScrollGesture::Drag`；命中 $C_1 \dots C_5$ 或滚轮／程序跳转时强制转入 **`ScrollGesture::Suppressed`**，直至收到配对的物理 `Release(Left)` 或宿主 `Cancel` 前 `consumes_pointer()` 恒为 `true`。
3. **零误触硬保证**：即使同一屏幕坐标已被顶替行或热复用行的新启用控件占据，后续 `Move` 与 `Release(Left)` 对任何行内 `UiButton`、`UiToggle`、`UiDropdown`、`UiSlider`、`UiInputField` 严格产生 **`0` 次点击／翻转／展开／改值／聚焦**，且不显示伪 `Hovered / Pressed` 态。
4. **同键重排仍可见且未超拖拽阈值时的确定性边界**（$\neg(C_1 \lor \dots \lor C_6)$）：保留原 `pressed_entity` 捕获且不发伪 `Cancel`；若 `Release(Left)` 仍命中原 `pressed_entity` 热区，正常提交 1 次点击并传入重排后的最新 `bound_index`；若重排使原控件移开、释放点落在顶替该坐标的其他行上，原控件与其他行均触发 **`0` 次**点击且不产生 `Cancel`。

### 2.4 行内焦点、IME 组合态回收与键盘手柄跨行导航

1. **持焦行滑出视口 vs 数据删除**：
   - **滚轮／拖拽使持焦行滑出视口**（键仍存在但已入池、换绑或被视口完全裁切）：立即调用 `inputs.cancel_preedit()` **丢弃未上屏预编辑串**、**完整保留已提交 `field.text`**（`0` 次 `on_value_changed`、`0` 次 `on_submit`），调用 `inputs.blur()` 并下发 `CanvasImeRequest { allowed: false, cursor_area_px: None }`；将焦点置为 `CanvasFocusState::None`，**严禁自动抢焦新复用行，严禁反向拉回滚动条**。后续用户再次按方向键或 `Tab` 时，直接从当前视口可见行首／末项唤醒焦点。
   - **持焦行被数据删除或列表截断**：同样立即清理 `preedit`、`blur()` 并关闭系统 IME；若列表仍非空，按最小滚动露出 `old_index.min(len - 1)` 并在新行同 `subtree_slot` 处以 `Selected`（`editing = false`）恢复焦点；若列表已空，回退画布内列表外最近合法控件或置 `None`。
   - **持焦行同键重排仍在视口可见**：保持 `Editing / Composing` 会话不断开，同帧按新排布坐标更新 `cursor_area_px` 使系统输入法候选窗跟随移动。
2. **键盘与手柄跨行按需滚动跟随**：
   - `CanvasFocusState::Composing` 期间方向键与 `Tab` 由 IME 独占消费，禁止触发跨行移动或滚动。
   - 非组合态下收到 `ArrowDown / ArrowUp`（或手柄十字键／左摇杆）时：先尝试当前行子树内部 `directional_neighbor`；若无行内邻居，则在逻辑数据中沿方向扫描下一个 `interactable == true` 的目标索引 `target_idx`，调用 `VirtualListMetrics::ensure_row_visible` 以最小位移更新 `ScrollRect` 偏移，同帧执行两遍 Key-Sticky 对账实例化 `target_idx` 并聚焦其对应 `subtree_slot` 子控件；到达首尾边界且未开环绕时自然跳出虚拟列表。

### 2.5 `me-script` 零 `serde_json` 列表接口与生命周期钩子

`crates/me-script/src/virtual_list_api.rs` 严禁依赖 `serde_json`，全部参数与冻结回调对象通过 `rquickjs` 原生值直接编解码；只读调试求值期禁止写入，回调抛错时整批暂存 `VirtualListCommand` 原子丢弃；回调级联共享 `MAX_UI_CALLBACK_DEPTH = 4`。

| `@mengine/sdk` API 方法 | 类别 | 核心校验与执行语义 |
| --- | --- | --- |
| `setVirtualListItems(list, items)` | 暂存写入 | 支持完整记录 `{ key, interactable?, fields? }[]` 或纯字符串键简写 `string[]`（自动展开为 `{ key, interactable: true, fields: {} }`）；校验 `<= 100_000` 条与键唯一性，同帧触发两遍 Key-Sticky 对账、偏移钳制与过期按压校验。 |
| `insertVirtualListItem(list, index, item)` | 暂存写入 | `index` 钳制至 `0..=len`；键非法或已存在时抛 `RangeError`；窗口内既有键原位保留。 |
| `updateVirtualListItem(list, item)` | 暂存写入 | 原地更新匹配键的 `VirtualRowRecord` 并递增 `payload_revisions[key]`，保持 `generation`、按压态与焦点不变。 |
| `removeVirtualListItem(list, key)` | 暂存写入 | 删除匹配键；若该行正被按压立即触发 `Cancel(RowIdentityStale)`。 |
| `moveVirtualListItem(list, key, toIndex)` | 暂存写入 | 移动键至 `toIndex.min(len - 1)`，同窗保留 `generation` 不变。 |
| `clearVirtualListItems(list)` | 暂存写入 | 清空列表（$N = 0$），回收全部活动行并裁剪超额池槽，取消列表内一切在途按压与 IME。 |
| `scrollVirtualListToOffset(list, offsetY)` | 暂存写入 | 将请求偏移按 `ScrollRect` 模式同帧钳制写入；若产生实际位移且左键正按住行子控件，触发按压取消并置 `Suppressed`。 |
| `scrollVirtualListToIndex(list, index, align?)` | 暂存写入 | 按 `"nearest"`（默认）／`"start"`／`"center"`／`"end"` 计算目标偏移并同帧对账。 |
| `scrollVirtualListToKey(list, key, align?)` | 暂存写入 | 解析 `key_to_index[key]` 后按 `align` 滚动对齐；键不存在时安全忽略。 |
| `getVirtualListCount(list?)` | 快照只读 | 返回当前生效总行数 $N$（未挂载虚拟列表返回 `null`）。 |
| `getVirtualRowIdentity(target?)` | 快照只读 | 若 `target` 位于活动态 `VirtualListRowInstance` 子树内，返回冻结对象 `{ listEntity, rowEntity, key, index, generation }`，否则返回 `null`。 |
| `findRowChild(rowEntity, childName)` | 快照只读 | 在 `rowEntity` 子树内部按前序查找首个同名子实体，避免多池槽重名冲突。 |

挂载于 `list_owner` 的 `BehaviourModule` 支持四个可选行级钩子：
1. `onVirtualListRowBind?(ctx, row)`：新槽出池分配（`generation` 已 `+1`）或保留行载荷修订号更新时调用，传入 `{ rowEntity, key, index, generation, interactable, fields }`；内部调用控件写值默认 `notify = false`。
2. `onVirtualListRowRecycle?(ctx, rowEntity, lastKey, generation)`：行脱离窗口回收入池前调用。
3. `onVirtualListRowClick?(ctx, event)`：行内 `UiButton` 通过全部 $\neg(C_1 \lor \dots \lor C_6)$ 校验完成有效点击时调用，传入 `{ rowEntity, controlEntity, controlName, key, index, generation, clickCount }`；过期取消手势绝不触发。
4. `onVirtualListRowValueChanged?(ctx, event)`：行内 `UiToggle`、`UiSlider`、`UiDropdown`、`UiInputField` 发生有效用户改值时调用（密码框仅传掩码串）。

---

## 3. `UiVirtualList` 持久化、行模板克隆、旧档升版与 `Play / Stop` 隔离

### 3.1 `UiVirtualList` 持久化结构与拓扑校验契约

```rust
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
pub enum VirtualListRowBinding {
    #[default]
    None,
    /// 将行内同名 UiText 替换为模板字符串，支持 `{key}`、`{index}`（0 基）与 `{number}`（1 基）。
    FormatChildText { child_name: String, template: String },
}

#[derive(Component, Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct TransientSceneEntity;

pub type UiVirtualList = UiVirtualListData<RuntimeCanvasEntityBinding>;
pub type SerializedUiVirtualList = UiVirtualListData<CanvasEntityBinding>;

#[derive(Component, Clone, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[require(RectTransform)]
#[serde(default, bound(deserialize = "B: Deserialize<'de> + Default"))]
pub struct UiVirtualListData<B: Send + Sync + 'static> {
    pub enabled: bool,
    pub scroll_rect: B,
    pub row_template: B,
    pub item_count: u32,
    pub row_height: f32,
    pub row_spacing: f32,
    pub padding: LayoutPadding,
    pub overscan_rows: u32,
    pub max_pool_extra: u32,
    pub on_bind_row: VirtualListRowBinding,
}
```

- **默认初值**：`enabled: true`、`scroll_rect: Unassigned`（宿主自身挂载 `ScrollRect` 时自动解析为 `Self`）、`row_template: Unassigned`、`item_count: 0`、`row_height: 48.0`、`row_spacing: 0.0`、`padding: 0.0`、`overscan_rows: 1`、`max_pool_extra: 4`、`on_bind_row: None`。
- **绑定槽与拓扑校验（`CanvasBindingSlot` 新增 `VirtualListScrollRect`、`VirtualListRowTemplate`）**：
  1. `owner` 必须携带 `RectTransform`、不含 `TransientSceneEntity` 且隶属有效 `UiCanvas`；
  2. `scroll_rect` 必须指向同一 `UiCanvas` 下的非瞬态 `ScrollRect` 实体，其底层 `(viewport, content)` 合法，且 `owner` 不在 `content` 子树内部（拒绝自包含环）；若 `content` 同时启用了 `UiLayoutGroup` 或非自由态 `ContentSizeFitter`，返回 `ContentLayoutConflict`；同一 `(scroll_entity, content)` 按层级前序仅首个启用态 `UiVirtualList` 独占生效，其余或嵌套列表返回 `NestingConflict`；
  3. `row_template` 必须指向同一 `UiCanvas` 下的非瞬态 `RectTransform` 子树（节点数 `<= 128`），禁止等于或包含 `owner`、`scroll_entity`、`viewport`、`content`（阻断全部 4 类自引用闭环），禁止位于 `content` 子树内部，且子树内禁止包含 `UiVirtualList` 或嵌套 `UiCanvas`。
  4. `VirtualListDiagnostics` 按 `(owner_bits, slot, target_token, issue)` 状态集去重：同一错误仅在首次出现时输出 1 条 `InvalidVirtualList: ...` 告警，修复后自动复位。

### 3.2 行模板作者约定、双遍子树克隆 $\Phi_{\text{clone}}$ 与五道瞬态防泄漏防线

1. **行模板显隐约定**：`row_template` 根默认持久化 `SceneActive(false)`，常规编辑态与运行态产生 `0` 个布局节点与 `0` 次绘制；若作者在编辑态临时开启 `SceneActive(true)` 预览调参，Inspector 显示 `[Hide Template]` 快捷按钮，且进入运行态（`begin_play` 或 `me-player` 启动）时自动在运行世界将源模板强制置为 `SceneActive(false)`（`Stop` 时随快照恢复）。
2. **双遍克隆与局部引用重映射 $\Phi_{\text{clone}}$**：
   - 第 1 遍沿 `ParentEntity` 按前序与 `sibling_sort_key` 收集模板节点 $S = [s_0, \dots, s_{m-1}]$，分配克隆实体 $c_0 \dots c_{m-1}$ 建立双射 $\Phi_{\text{clone}}(s_k) = c_k$：全部节点强制挂载 `TransientSceneEntity`，剥离 `SceneRecordId` 与 `PrefabInstanceNode`，$c_0$ 挂载 `VirtualListRowInstance`，$c_k\; (k \ge 1)$ 保留源子节点 `SceneActive`。
   - 第 2 遍将 $c_0$ 挂入 `ParentEntity(content)`、$c_k$ 挂入 `ParentEntity(\Phi_{\text{clone}}(\text{parent}(s_k)))`，并对子树内全部跨实体绑定槽（`UiInputField`、`UiSlider`、`UiToggle`、`UiDropdown`、`UiNavigation`、正交子 `ScrollRect`、`AnimationPlayer2D`、`ScriptComponents`）执行闭合重映射：目标属于 $S$ 时重连至本行克隆节点 $\Phi_{\text{clone}}(s_t)$，目标属于 $S$ 外部时保留原公共引用；行内 `UiButton` 声明式 `target_name` 优先在本行 $c_0$ 子树内查找，未命中时回退查找排除 `row_template` 之外的外部激活同名实体。
3. **五道瞬态物理隔离防线**：
   - **防线 1（RON / BIN 落盘）**：`capture_scene`、`snapshot_record` 与 `assign_document_ids` 统一追加 `Without<TransientSceneEntity>`，写出 **`0` 个**瞬态行实体且不消耗 `SceneRecordId`；
   - **防线 2（复制粘贴）**：`capture_scene_subtree` 拒绝以瞬态节点为根，复制外层容器自动过滤瞬态行；
   - **防线 3（Prefab 导出与对账）**：禁止导出瞬态节点为 `.prefab.ron`，克隆行不含 `PrefabInstanceNode`，运行期改字改图产生 **`0` 条**伪覆盖；
   - **防线 4（`TransactionLog` 撤销栈）**：池扩缩与行坐标覆写直接写 `World`，向 `TransactionLog` 写入 **`0` 条**记录且不置 `scene_dirty`；对瞬态实体发起编辑事务返回 `TxError::TransientEntityUnsupported`；
   - **防线 5（Hierarchy 与 `RectTool`）**：编辑器层级树与视口拖拽工具过滤 `Without<TransientSceneEntity>`，池指标统一在 `UiVirtualList` Inspector 只读状态栏展示。

### 3.3 参数化归档升版（`N -> N + 1`）、旧 `ScrollRect` 兼容、Prefab 与 `Play / Stop` 恢复

1. **场景归档参数化升版（当前主工作区基线 `N = 18` -> `19`）**：
   - 记合入时刻 [format.rs](file:///G:/work/github/MEgine/crates/me-scene/src/format.rs#L86) 的 `SCENE_SCHEMA_VERSION` 为 `N`（当前为 `18` / `b"MSCENE18"`），升版至 `N + 1`（`19` / `b"MSCENE19"`）。
   - `EntityRecord` 末尾追加 `#[serde(default, skip_serializing_if = "Option::is_none")] pub ui_virtual_list: Option<SerializedUiVirtualList>`，未挂载该组件的实体保存 `.mscene.ron` 时**零新增字段行**。
   - 新增 `crates/me-scene/src/format/legacy/v{N}.rs`（当前 `v18.rs`）冻结旧二进制布局并向 `EntityRecord` 补填 `ui_virtual_list: None`，保持 `v2` 及 `MSCENE03 .. MSCENE{N}` 历史二进制归档与旧 `.mscene.ron` `100%` 无损加载；缺失目标 `stable_id` 转为 `Missing(id)` 而非静默清空。
2. **旧 `ScrollRect` 100% 零回归**：未绑定有效启用态 `UiVirtualList` 的全部 `ScrollRect` 保持既有 `canvas_scroll.rs` / `canvas_fit_scroll.rs` 路径，在 `assets/canvas-mask-scroll-input/` 与 `assets/canvas-content-fit/` 上逐像素与逐事件零差异。
3. **Editor 预设、Prefab 覆盖键与 `Play / Stop` 无损还原**：
   - `GameObject > UI > Virtual List` 以单笔原子事务创建 `VirtualList`（含 `ScrollRect` + `UiVirtualList`，初值 `item_count = 20, row_height = 48.0, row_spacing = 4.0, overscan_rows = 1, max_pool_extra = 4`）、`Viewport`（`RectMask2D`）、`Content` 与默认隐藏的 `RowTemplate/Label`；Inspector 连续拖拽合并为单笔 `TransactionBatch`，`200px` 窄栏下拾取行与四边 `Padding` 自动双行／`2×2` 折行；删除 `RowTemplate` 后 `Ctrl+Z` 通过 `RemovedEntity` 自动恢复原绑定。
   - Prefab 覆盖键纳入 `"ui_virtual_list"` 及子键 `"ui_virtual_list.{enabled, scroll_rect, row_template, item_count, row_height, row_spacing, padding, overscan_rows, max_pool_extra, on_bind_row}"`，内部引用经 `InternalPeer` 归一避免多实例串线。
   - `Enter Play` 前封存纯作者快照与 `pre_play_dirty`；`Stop` 时依次终止脚本会话、调用 `reset_virtual_lists` 销毁全部运行态行实例并清理 IME／捕获、还原作者快照、重绑 `edit_transactions` 并恢复 `scene_dirty = pre_play_dirty`（干净场景 `Play -> Stop` 后严格满足 `scene_dirty == false`）。

---

## 4. 确定性验收夹具、三档规模真值表与双端无头验证规程

### 4.1 免版权确定性验收夹具（`assets/canvas-virtual-list/`）

夹具仅使用纯数据场景、纯色 `UiImage`、内置无衬线 `UiText`、QuickJS 脚本与 RON 事件脚本，零外部版权资产。除 `meproject.ron` 外，全部资产均配对 `schema_version: 2`、16 字节元组 `guid` 的 `.meta` 侧车并通过 `npm.cmd run check:asset-meta` 校验：

| 仓库相对路径 | 配对 `.meta` 路径 | `ImporterKind` | 固定 `AssetGuid`（16 字节元组） | 用途 |
| --- | --- | --- | --- | --- |
| `assets/canvas-virtual-list/meproject.ron` | *无（工程清单不建 `.meta`）* | — | — | 隔离工程清单（`startup_scene: "assets/canvas-virtual-list/scenes/Main.mscene.ron"`）。 |
| `assets/canvas-virtual-list/scenes/Main.mscene.ron` | `Main.mscene.ron.meta` | `Scene` | `((219, 143, 122, 245, 112, 147, 92, 139, 138, 128, 7, 47, 11, 218, 121, 208))` | 主验收场景，含虚拟列表、外部防穿透哨兵按钮、8 枚控制按钮与状态回显文本。 |
| `assets/canvas-virtual-list/prefabs/VirtualRowItem.prefab.ron` | `VirtualRowItem.prefab.ron.meta` | `Raw` | `((71, 163, 95, 135, 64, 25, 88, 96, 143, 74, 82, 164, 39, 29, 168, 22))` | 固定行高 `50.0` 的行模板 Prefab（含底板 `RowRoot`、标签 `RowLabel` 与按钮 `RowActionBtn`）。 |
| `assets/canvas-virtual-list/scripts/VirtualListHarness.js` | `VirtualListHarness.js.meta` | `Script` | `((40, 218, 99, 172, 157, 178, 84, 118, 153, 170, 5, 13, 90, 159, 5, 66))` | 驱动 `0 / 3 / 10,000` 三档规模切换、按压期删行／跳转／骤缩、逆序重排与点击计数。 |
| `assets/canvas-virtual-list/repros/events-720p.ron` | `events-720p.ron.meta` | `Raw` | `((249, 66, 190, 51, 192, 241, 90, 32, 129, 104, 168, 197, 109, 159, 20, 84))` | `1280 × 720`（`1.0×`）双端共享 27 步确定性回放与逐帧断言脚本。 |
| `assets/canvas-virtual-list/repros/events-768p.ron` | `events-768p.ron.meta` | `Raw` | `((48, 12, 24, 203, 15, 144, 85, 24, 131, 12, 142, 49, 9, 252, 223, 190))` | `1024 × 768`（`0.8×`）双端共享 27 步确定性回放与逐帧断言脚本。 |

**双分辨率精确二进制定点参数**：`Root_Canvas` 采用 `ScreenSpaceOverlay`、`pixel_perfect = true`、`ScaleWithScreenSize(reference_resolution: (1280.0, 720.0), match_width_or_height: 0.0)`。所有逻辑坐标取 `10.0` 整数倍，纵向采样位移取 `30.0` 整数倍：
- **`1280 × 720`（`scale = 1.0`）**：`Viewport` 物理像素框 `[60, 120, 500, 300]`，单行物理高 `50 px` + 间距 `10 px` = 步距 `60 px`；
- **`1024 × 768`（`scale = 0.8`）**：`Viewport` 物理像素框 `[48, 96, 400, 240]`，单行物理高 `40 px` + 间距 `8 px` = 步距 `48 px`（`24 / 768 = 2^-5`，零浮点舍入漂移）。

**场景核心节点拓扑与锁定参数**：
- `MainCamera2D`（`stable_id = 1`）：清屏纯黑 `[0, 0, 0, 255]`。
- `Underlay_GuardBtn`（`stable_id = 20`）：位于视口底边外侧 `10` 逻辑单位（`720p: [60, 430, 500, 50]` / `768p: [48, 344, 400, 40]`），纯青色 `#00FFFF`，验证被视口裁切的缓冲行不拦截外部点击。
- `Scroll_Root`（`stable_id = 30`）：同时挂载 `ScrollRect(viewport=Entity(31), content=Entity(32), vertical=true, horizontal=false, Clamped, scroll_sensitivity=30.0, drag_threshold_px=6.0)` 与 **`UiVirtualList(enabled=true, scroll_rect=Entity(30), row_template=Entity(33), item_count=0, row_height=50.0, row_spacing=10.0, padding=0, overscan_rows=1, max_pool_extra=4)`**。
- `Viewport`（`stable_id = 31`）：逻辑净尺寸 `500.0 × 300.0`，`RectMask2D(padding=[0,0,0,0])`；`Content`（`stable_id = 32`）：顶对齐运行态行容器；`RowTemplate`（`stable_id = 33`，`SceneActive(false)`）：实例化自 `VirtualRowItem.prefab.ron`（偶数键底色钴蓝 `[0.16, 0.36, 0.68, 1.0]`，奇数键琥珀 `[0.68, 0.42, 0.16, 1.0]`，`row_9999` 专色纯绿 `[0.0, 1.0, 0.0, 1.0]`，`RowActionBtn` 位于行内 `[350, 10, 140, 30]`，屏幕点击中心 `720p: (480, 150 + 60*k)` / `768p: (384, 120 + 48*k)`）。
- `Btn_Set0 / Btn_Set3 / Btn_Set10k / Btn_JumpMid / Btn_JumpTop / Btn_JumpBottom / Btn_Reverse / Btn_Reorder3`（`stable_id = 40..47`）：右侧双列控制按钮（中心 `720p`: `(700,140)/(880,140)/(700,200)/(880,200)/(700,260)/(880,260)/(700,320)/(880,320)`；`768p` 精确乘 `0.8`）。

`VirtualListHarness.js` 直接调用第 2.5 节标准 API 驱动测试序列：
- `onStart` 调用 `ctx.setVirtualListItems(this.listEntity, [])` 初始化 `0` 行；
- `step === 6`（`F06` 按住 `row_0001` 期间）过滤删除 `"row_0001"` 并调用 `ctx.setVirtualListItems`；
- `step === 16`（`F16` 按住 `row_0000` 期间）调用 `ctx.scrollVirtualListToOffset(this.listEntity, 360.0)` 触发滚出与热栈原槽换绑；
- `step === 21`（`F21` 按住 `row_9998` 期间）调用 `ctx.setVirtualListItems(this.listEntity, ["row_0000", "row_0001", "row_0002"])` 将万行骤缩至 `3` 行；
- `onVirtualListRowClick` 累加有效点击次数 `this.rowClicks += 1`。

### 4.2 万行规模 `total_row_instances <= 12` 闭式上界核验

在夹具参数 $V_h = 300.0, H_r = 50.0, g = 10.0\; (S = 60.0), K = 1, M_{\text{extra}} = 4$ 下：
- 当 $N = 10,000$ 时，$C_h(10,000) = 10,000 \times 50.0 + 9,999 \times 10.0 = 599,990.0$，最大可滚余量 $\Delta_y = 599,990.0 - 300.0 = 599,690.0$。
- 将任意合法偏移分解为 $s'_y = 60 q + r\; (r \in [0, 60))$：当 $r = 0$ 或 $r \in [50, 60)$ 时核心可见 `5` 行、`active_count <= 7`；当 $r \in (0, 50)$（顶底同时跨切半行）时核心可见达峰值 `6` 行、`active_count` 达全局峰值 **`8`**（吻合 $\lceil 300/60 \rceil + 1 + 2 \times 1 = 8$）。
- 叠加每帧阶段 4b 池上限裁剪 `pooled_inactive_count <= 4`，在全行程任意位置及任意规模切换帧结束时恒满足：
  $$\text{total\_row\_instances} = \text{active\_count} + \text{pooled\_inactive\_count} \le 8 + 4 = 12 \ll 10,000$$

### 4.3 三档规模（`0` 行、`3` 行、`10,000` 行）与边界交互 28 步逐帧真值表

下表定义 `1280 × 720` 与 `1024 × 768` 双端 100% 同构的逐帧真值（`normalized_position.y` 容差 `<= 1e-6`，其余整数、区间、可见键序列及计数容差均为 `0`）：

| 步号 | 注入事件（`720p` 像素 / `768p` 像素） | 行数 $N$ | `content_height` | `scroll_offset_y` | `normalized_position.y` | 核心可见区间 | 含 overscan 实例化区间 | 精确可见 `VirtualRowKey` 列表 | `active_count` | `pooled_inactive_count` | `total_row_instances` (`<=12`) | 行按钮累计 `click_count` / `cancel_count (reason)` |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| **`F00`** | *`begin_play` 首帧初态（空列表）* | `0` | `0.0` | `0.0` | `1.000000` | `0..0` | `0..0` | `[]` | `0` | `0` | `0` | `0` / `0 (None)` |
| **`F01`** | `Wheel(310,270,0,-2)` / `Wheel(248,216,0,-2)` | `0` | `0.0` | `0.0` | `1.000000` | `0..0` | `0..0` | `[]` | `0` | `0` | `0` | `0` / `0 (None)` |
| **`F02`** | 点击 `Btn_Set3`: `(880,140)` / `(704,112)` | `3` | `170.0` | `0.0` | `1.000000` | `0..3` | `0..3` | `["row_0000", "row_0001", "row_0002"]` | `3` | `0` | `3` | `0` / `0 (None)` |
| **`F03`** | `Wheel(310,270,0,-4)` / `Wheel(248,216,0,-4)` | `3` | `170.0` | `0.0` | `1.000000` | `0..3` | `0..3` | `["row_0000", "row_0001", "row_0002"]` | `3` | `0` | `3` | `0` / `0 (None)` |
| **`F04`** | 点击 `row_0001` 按钮: `(480,210)` / `(384,168)` | `3` | `170.0` | `0.0` | `1.000000` | `0..3` | `0..3` | `["row_0000", "row_0001", "row_0002"]` | `3` | `0` | `3` | **`1`** / `0 (None)` |
| **`F05`** | 按住 `row_0001` 不放: `Press(480,210)` / `Press(384,168)` | `3` | `170.0` | `0.0` | `1.000000` | `0..3` | `0..3` | `["row_0000", "row_0001", "row_0002"]` | `3` | `0` | `3` | `1` / `0 (None)` |
| **`F06`** | `StepMs(16)`（脚本删 `row_0001`，`row_0002` 顶替该坐标） | `2` | `110.0` | `0.0` | `1.000000` | `0..2` | `0..2` | `["row_0000", "row_0002"]` | `2` | `1` | `3` | `1` / **`1 (RowIdentityStale)`** |
| **`F07`** | 在 `row_0002` 上松手: `Release(480,210)` / `Release(384,168)` | `2` | `110.0` | `0.0` | `1.000000` | `0..2` | `0..2` | `["row_0000", "row_0002"]` | `2` | `1` | `3` | **`1`（`+0`）** / `1 (RowIdentityStale)` |
| **`F08`** | 点击 `Btn_Set10k`: `(700,200)` / `(560,160)` | `10,000` | `599,990.0` | `0.0` | `1.000000` | `0..5` | `0..6` | `["row_0000", "row_0001", "row_0002", "row_0003", "row_0004"]` | `6` | `0` | `6` | `1` / `1 (RowIdentityStale)` |
| **`F09`** | 半行滚轮 `Wheel(310,270,0,-1)` / `Wheel(248,216,0,-1)` | `10,000` | `599,990.0` | `30.0` | `0.999950` | `0..6` | `0..7` | `["row_0000", "row_0001", "row_0002", "row_0003", "row_0004", "row_0005"]` | `7` | `0` | `7` | `1` / `1 (RowIdentityStale)` |
| **`F10`** | 再滚半行 `Wheel(310,270,0,-1)` / `Wheel(248,216,0,-1)` | `10,000` | `599,990.0` | `60.0` | `0.999900` | `1..6` | `0..7` | `["row_0001", "row_0002", "row_0003", "row_0004", "row_0005"]` | `7` | `0` | `7` | `1` / `1 (RowIdentityStale)` |
| **`F11`** | 按 `row_0005` 按钮上拖 `+240`: `(480,390)->(480,150)` / `(384,312)->(384,120)` | `10,000` | `599,990.0` | `300.0` | `0.999500` | `5..10` | `4..11` | `["row_0005", "row_0006", "row_0007", "row_0008", "row_0009"]` | `7` | `0` | `7` | **`1`（`+0`）** / **`2 (ScrollCapture)`** |
| **`F12`** | 半行滚轮达**峰值 8 激活**: `Wheel(...,0,-1)` | `10,000` | `599,990.0` | `330.0` | `0.999450` | `5..11` | `4..12` | `["row_0005", "row_0006", "row_0007", "row_0008", "row_0009", "row_0010"]` | **`8`** | `0` | **`8`** | `1` / `2 (ScrollCapture)` |
| **`F13`** | 点击 `Btn_JumpMid` 跳中点: `(880,200)` / `(704,160)` | `10,000` | `599,990.0` | `299,845.0` | **`0.500000`** | `4997..5003` | `4996..5004` | `["row_4997", "row_4998", "row_4999", "row_5000", "row_5001", "row_5002"]` | **`8`** | `0` | **`8`** | `1` / `2 (ScrollCapture)` |
| **`F14`** | 点击 `Btn_JumpTop` 回顶部: `(700,260)` / `(560,208)` | `10,000` | `599,990.0` | `0.0` | `1.000000` | `0..5` | `0..6` | `["row_0000", "row_0001", "row_0002", "row_0003", "row_0004"]` | `6` | `2` | `8` | `1` / `2 (ScrollCapture)` |
| **`F15`** | 按住 `row_0000` 不放: `Press(480,150)` / `Press(384,120)` | `10,000` | `599,990.0` | `0.0` | `1.000000` | `0..5` | `0..6` | `["row_0000", "row_0001", "row_0002", "row_0003", "row_0004"]` | `6` | `2` | `8` | `1` / `2 (ScrollCapture)` |
| **`F16`** | `StepMs(16)`（脚本跳 `360.0`，`row_0000` 原槽热复用给 `row_0006`） | `10,000` | `599,990.0` | `360.0` | `0.999400` | `6..11` | `5..12` | `["row_0006", "row_0007", "row_0008", "row_0009", "row_0010"]` | `7` | `1` | `8` | `1` / **`3 (RowIdentityStale)`** |
| **`F17`** | 在原坐标新槽 `row_0006` 上松手: `Release(480,150)` / `Release(384,120)` | `10,000` | `599,990.0` | `360.0` | `0.999400` | `6..11` | `5..12` | `["row_0006", "row_0007", "row_0008", "row_0009", "row_0010"]` | `7` | `1` | `8` | **`1`（`+0`）** / `3 (RowIdentityStale)` |
| **`F18`** | 点击 `Btn_Reverse` 万行逆序: `(700,320)` / `(560,256)` | `10,000` | `599,990.0` | `360.0` | `0.999400` | `6..11` | `5..12` | **`["row_9993", "row_9992", "row_9991", "row_9990", "row_9989"]`** | `7` | `1` | `8` | `1` / `3 (RowIdentityStale)` |
| **`F19`** | 再次 `Btn_Reverse` 恢复升序 + `Wheel(...,0,-19990)` 请求 `+599,700` | `10,000` | `599,990.0` | **`599,690.0`** | **`0.000000`** | `9995..10000` | `9994..10000` | `["row_9995", "row_9996", "row_9997", "row_9998", "row_9999"]` | `6` | `2` | `8` | `1` / `3 (RowIdentityStale)` |
| **`F20`** | 按住末屏 `row_9998` 不放: `Press(480,330)` / `Press(384,264)` | `10,000` | `599,990.0` | `599,690.0` | `0.000000` | `9995..10000` | `9994..10000` | `["row_9995", "row_9996", "row_9997", "row_9998", "row_9999"]` | `6` | `2` | `8` | `1` / `3 (RowIdentityStale)` |
| **`F21`** | `StepMs(16)`（脚本将万行骤缩至 `3` 行，同帧钳制归零并裁池） | `3` | `170.0` | **`0.0`** | **`1.000000`** | `0..3` | `0..3` | `["row_0000", "row_0001", "row_0002"]` | `3` | **`4`** | **`7`** | `1` / **`4 (RowIdentityStale)`** |
| **`F22`** | 松手验证过期点击取消: `Release(480,330)` / `Release(384,264)` | `3` | `170.0` | `0.0` | `1.000000` | `0..3` | `0..3` | `["row_0000", "row_0001", "row_0002"]` | `3` | `4` | `7` | **`1`（`+0`）** / `4 (RowIdentityStale)` |
| **`F23`** | 点击 `Btn_Set10k` + `Btn_JumpBottom` 恢复万行贴底 | `10,000` | `599,990.0` | `599,690.0` | `0.000000` | `9995..10000` | `9994..10000` | `["row_9995", "row_9996", "row_9997", "row_9998", "row_9999"]` | `6` | `1` | `7` | `1` / `4 (RowIdentityStale)` |
| **`F24`** | 点击 `Btn_Set0` 万行滚底骤缩至 `0` 行（同帧归零 + 销毁 `3` 个超额槽） | `0` | `0.0` | **`0.0`** | **`1.000000`** | `0..0` | `0..0` | `[]` | `0` | **`4`** | **`4`** | `1` / `4 (RowIdentityStale)` |
| **`F25`** | 点击 `Btn_Set3` 载入 `3` 行 | `3` | `170.0` | `0.0` | `1.000000` | `0..3` | `0..3` | `["row_0000", "row_0001", "row_0002"]` | `3` | `1` | `4` | `1` / `4 (RowIdentityStale)` |
| **`F26`** | 点击 `Btn_Reorder3` 局部重排: `(880,320)` / `(704,256)` | `3` | `170.0` | `0.0` | `1.000000` | `0..3` | `0..3` | **`["row_0002", "row_0001", "row_0000"]`** | `3` | `1` | `4` | `1` / `4 (RowIdentityStale)` |
| **`F27`** | 点击首槽重排后的 `row_0002` 按钮: `(480,150)` / `(384,120)` | `3` | `170.0` | `0.0` | `1.000000` | `0..3` | `0..3` | `["row_0002", "row_0001", "row_0000"]` | `3` | `1` | `4` | **`2`（`+1`）** / `4 (RowIdentityStale)` |

**关键像素与外部防穿透判据（`F19` 末行贴底对齐）**：
- `1280 × 720` 下：`row_9999` 物理框为 `[60, 370, 500, 50]`（底边 `420 == Viewport.y_max`），采样 `(200, 419)` 为纯绿 `[0, 255, 0, 255]`，采样 `(200, 420)` 为背景纯黑 `[0, 0, 0, 255]`，采样 `(200, 450)` 为 `Underlay_GuardBtn` 纯青 `[0, 255, 255, 255]` 且点击 `(200, 450)` 精确命中 `Underlay_GuardBtn`（`1024 × 768` 对应采样 `(160, 335)`、`(160, 336)`、`(160, 360)`）。

### 4.4 双端无窗口后台验收门禁与零残留清理规程

1. **`me-player --canvas-event-script` 检查点扩展**：
   `Checkpoint` 新增 `virtual_list: Option<VirtualListCheck>`，在每帧末尾直接校验 `entity`（`"Scroll_Root"`）、`content_height`、`scroll_offset_y`、`normalized_y`、`core_visible`、`instantiated`、`visible_keys`、`active_count`、`pooled_inactive_count`、`max_total_instances <= 12` 及累计行点击／取消计数。
2. **`me-editor --nographics --verify-canvas-virtual-list <out_dir>` 七项离屏门禁**：
   - `VL-01`：校验隔离工程 `meproject.ron` 与全部 `.meta` 字节哈希一致并正常打开场景；
   - `VL-02`：Inspector 修改 `row_height / overscan_rows / max_pool_extra` 各生成单笔 `TransactionBatch`，`Undo / Redo` 无损往返且不污染作者 `Content.RectTransform`；
   - `VL-03`：保存 `.mscene.ron` 并编译 `.mscene.bin` 重开，确认瞬态行实例写入数为 `0`、`.meta` 字节零改动；
   - `VL-04`：`10,000` 行模式下以 `7.0` 非整除步长从 `0.0` 全行程扫掠至 `599,690.0`，每步断言 `active_count <= 8` 且 `total_row_instances <= 12`；
   - `VL-05`：在 Editor `Game` 视口分别以 `1280 × 720` 与 `1024 × 768` 回放 `F00..F27`，逐帧对齐第 4.3 节真值表、`Row_9999` 贴底像素及三次 `RowIdentityStale` 零误触断言；
   - `VL-06`：万行中途执行 `Play -> Stop`，断言运行态行子树清零、`TransactionLog` 可用且 `scene_dirty == false`；
   - `VL-07`：同进程复跑 `canvas-mask-scroll-input` 与 `canvas-content-fit` 核心断言，确认旧 `ScrollRect` 行为零回归。
3. **PowerShell 7 后台验证与 `try ... finally` 零残留清理脚本**：

```powershell
$ErrorActionPreference = 'Stop'
$baseTemp = Join-Path (Get-Location) 'tmp/docs-artifacts/testing-batches/canvas-virtual-list'
$runDir   = Join-Path $baseTemp ([guid]::NewGuid().ToString('N'))

function Invoke-Step {
    param([string]$Exe, [string[]]$Arguments)
    $output = & $Exe @Arguments 2>&1
    if ($LASTEXITCODE -ne 0) {
        throw "Command failed (exit=$LASTEXITCODE): $Exe $($Arguments -join ' ')`n$(($output | Out-String).Trim())"
    }
    return $output
}

try {
    New-Item -ItemType Directory -Force -Path $runDir | Out-Null

    Invoke-Step 'python' @('scripts/check-arch.py') | Out-Null
    Invoke-Step 'npm.cmd' @('run', 'check:asset-meta') | Out-Null
    Invoke-Step 'cargo' @('test', '--locked', '-p', 'me-ui', '-p', 'me-scene', '-p', 'me-ui-bridge', '-p', 'me-script', '-p', 'me-editor', '-p', 'me-player') | Out-Null
    Invoke-Step 'cargo' @('build', '--locked', '--release', '-p', 'me-editor', '-p', 'me-player') | Out-Null

    $editor = '.\target\release\me-editor.exe'
    $player = '.\target\release\me-player.exe'
    $editorOut = Join-Path $runDir 'editor'
    Invoke-Step $editor @('--nographics', '--verify-canvas-virtual-list', $editorOut) | Out-Null

    $stagedProject = Join-Path $editorOut 'project'
    $sceneRel  = 'assets/canvas-virtual-list/scenes/Main.mscene.ron'
    $script720 = 'assets/canvas-virtual-list/repros/events-720p.ron'
    $script768 = 'assets/canvas-virtual-list/repros/events-768p.ron'

    Invoke-Step $player @('--project', $stagedProject, '--scene', $sceneRel, '--width', '1280', '--height', '720', '--frames', '0', '--headless-capture', (Join-Path $runDir 'init-720p.png')) | Out-Null
    $log720 = Invoke-Step $player @('--project', $stagedProject, '--scene', $sceneRel, '--width', '1280', '--height', '720', '--canvas-event-script', $script720, '--headless-capture', (Join-Path $runDir 'final-720p.png'))

    Invoke-Step $player @('--project', $stagedProject, '--scene', $sceneRel, '--width', '1024', '--height', '768', '--frames', '0', '--headless-capture', (Join-Path $runDir 'init-768p.png')) | Out-Null
    $log768 = Invoke-Step $player @('--project', $stagedProject, '--scene', $sceneRel, '--width', '1024', '--height', '768', '--canvas-event-script', $script768, '--headless-capture', (Join-Path $runDir 'final-768p.png'))

    $pass720 = @($log720 | Where-Object { $_ -match '^Canvas checkpoint F\d{2}-.* PASS$' })
    $pass768 = @($log768 | Where-Object { $_ -match '^Canvas checkpoint F\d{2}-.* PASS$' })
    if ($pass720.Count -ne 27) { throw "Expected 27 passed checkpoints at 1280x720, got $($pass720.Count)" }
    if (Compare-Object -ReferenceObject $pass720 -DifferenceObject $pass768) { throw "Checkpoint trace mismatch between 1280x720 and 1024x768!" }

    Write-Host "PASS: Canvas Virtual List verified across Editor and Player (1280x720 & 1024x768)."
}
finally {
    if (Test-Path -LiteralPath $runDir) {
        Remove-Item -LiteralPath $runDir -Recurse -Force -ErrorAction SilentlyContinue
    }
    if ((Test-Path -LiteralPath $baseTemp) -and @(Get-ChildItem -LiteralPath $baseTemp -Force).Count -eq 0) {
        Remove-Item -LiteralPath $baseTemp -Force -ErrorAction SilentlyContinue
    }
}
```
