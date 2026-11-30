# Canvas 内容自适应与文本固有尺寸规格

任务 `task_42988c70`。本规格基于 [Canvas 自动布局与尺寸规则](canvas-auto-layout.md) 与 [Canvas 矩形遮罩、滚动区域与文本输入](canvas-mask-scroll-input.md)，定义 `ContentSizeFitter`、`UiText` 固有尺寸测量与 `ScrollRect` 滚动内容自适应的完整规则、四阶段确定性求解顺序、轴控制权、循环依赖阻断、滚动钳制及双端无窗口验收方案。基线为 `rewrite/v2`（提交 `b103013`），遵守 [check-arch.py](../../scripts/check-arch.py) 架构门禁。

---

## 1. 模块职责与复用边界

| Crate | 新增与复用职责（严守零 ECS 与无环 DAG） |
| --- | --- |
| `me-ui`（物理零 ECS） | 1) 在 [text.rs](../../crates/me-ui/src/text.rs) 新增带缓存的 `TextEngine::measure_canvas_text(text, font_size, CanvasTextLayout, max_width) -> ShapedTextMetrics`，与绘制路径共用 `Metrics`、`Wrap` 与 `layout_cache`，保证测量宽高与实际渲染逐像素一致且稳态帧零重复 shaping。<br>2) 在 `auto_layout.rs` 新增纯函数 `ContentFitMode` 求解与 `ScrollRect` 内容变化后的顶部/左侧锚定钳制数学函数。 |
| `me-scene` | 在 [canvas.rs](../../crates/me-scene/src/canvas.rs) 与 [format.rs](../../crates/me-scene/src/format.rs) 新增持久化组件 `ContentSizeFitter`（`EntityRecord.content_size_fitter: Option<ContentSizeFitter>`）；集成时递增场景版本号并保留旧冻结归档解码；纳入 `TransactionLog` 撤销与 Play／Stop 快照。 |
| `me-ui-bridge` | 在 [canvas.rs](../../crates/me-ui-bridge/src/canvas.rs) 的 `CanvasFrame::rebuild` 中升级为**四阶段单帧求解 + 同帧 `ScrollRect` 边界重算钳制**，传入 `&mut TextEngine` 执行 `UiText` 固有尺寸测量；保持绘制、裁剪与指针命中 100% 消费同一 `CanvasNode`。 |
| `me-editor` / `me-player` | 共用 `CanvasRuntime::layout_frame_with_text` 入口；Editor 提供 `Component > Layout > Content Size Fitter` 挂载、Inspector 冲突告警与 `--nographics --verify-canvas-content-fit <out>`；Player 使用相同测量字体配置与事件脚本执行双端一致验收。 |

---

## 2. 组件契约与 `UiText` 固有尺寸测量

### 2.1 `ContentSizeFitter` 组件

`ContentSizeFitter` 声明 `#[require(RectTransform)]` 与 `#[serde(default)]`：

| 字段 | 类型 | 缺省值 | 规则 |
| --- | --- | --- | --- |
| `enabled` | `bool` | `true` | 为 `false` 时停用，节点尺寸立即恢复为作者 `RectTransform` 或父容器分配值。 |
| `horizontal_fit` | `ContentFitMode` | `Unconstrained` | `Unconstrained`（不干预该轴）\| `MinSize`（采用该轴最小测量值）\| `PreferredSize`（采用该轴首选测量值）。 |
| `vertical_fit` | `ContentFitMode` | `Unconstrained` | 同上。 |

**运行时尺寸应用不变量**：`ContentSizeFitter` 仅修改运行期 `CanvasNode` 矩形（绕节点 `rect.pivot` 展开并保持锚点基准），**绝不回写 ECS 中的作者 `RectTransform`**。停用或移除组件后，节点当帧无损恢复作者 `RectTransform` 尺寸；切换文本或视口尺寸不标脏场景。

### 2.2 `UiText` 固有尺寸测量规则

凡挂载 `UiText` 且启用该节点（`SceneActive(true)`）的叶子节点自动参与测量，其测量在 **Canvas 逻辑单位** 下执行（直接使用作者 `UiText.font_size` 与 `line_height_scale`，与 `CanvasScaler` 物理倍率解耦）：

1. **水平固有尺寸（Pass 1）**：
   - 以 `max_width = None` 调用 `TextEngine::measure_canvas_text`：
     - `preferred_width = shaped.width.ceil()`（无自动折行时所有显式 `\n` 分段的最大行宽；空字符串 `""` 为 `0.0`）。
     - `min_width = 0.0`（允许在窄容器中折行或裁剪）。
2. **垂直固有尺寸（Pass 3，消费 Pass 2 最终宽度 `final_w`）**：
   - 若 `text.is_empty()`：`preferred_height = 0.0`、`min_height = 0.0`。
   - 若 `text.wrap == true`：以 `max_width = Some(final_w.max(1.0))` 调用 `measure_canvas_text`，返回 `preferred_height = (line_count as f32) * line_height`（其中 `line_height = (font_size * line_height_scale.max(0.5)).max(font_size + 2.0)`，与绘制路径一致）。
   - 若 `text.wrap == false`：以 `max_width = None` 测量显式换行行数，返回 `preferred_height = (line_count as f32) * line_height`。
   - `min_height = 0.0`（若同实体同时挂载 `UiLayoutElement`，其非 `None` 字段覆盖对应 `min_* / preferred_* / flexible_*`）。

---

## 3. 四阶段求解顺序、轴控制权与循环依赖处理

### 3.1 四阶段单帧确定性求解（Zero-Iteration）

为精确解决自动换行文本（`wrap = true`）与弹性网格（`Grid(Flexible)`）“高度依赖宽度”的耦合，同时杜绝多轮迭代振荡，`CanvasFrame::rebuild` 按固定顺序在单帧内执行以下 4 遍 + 滚动钳制：

1. **Pass 1 · 水平测量（Measure X，自底向上后序）**：计算每个节点的 `(min_w, pref_w, flex_w)`。`UiText` 取无宽限自然宽；`UiLayoutGroup` 汇总子项水平度量并叠加水平 `padding` 与 `spacing`；`UiLayoutElement` 显式覆盖。
2. **Pass 2 · 水平排布（Arrange X，自顶向下前序）**：确定每个节点最终运行时水平区间 `[min_x, max_x]` 与 `final_w`。驱动优先级：**父级 `UiLayoutGroup` 控制 > 自身 `ContentSizeFitter.horizontal_fit` > 作者 `RectTransform`**。
3. **Pass 3 · 垂直测量（Measure Y，自底向上后序）**：使用 Pass 2 已确定的 `final_w` 计算每个节点的 `(min_h, pref_h, flex_h)`。`UiText(wrap=true)` 在 `final_w` 下折行求精确高度；`Grid(Flexible, Horizontal)` 在 `final_w` 下求列数与精确行数高度；`Horizontal`/`Vertical` 汇总子项垂直度量并叠加垂直 `padding` 与 `spacing`；`UiLayoutElement` 显式覆盖。
4. **Pass 4 · 垂直排布（Arrange Y，自顶向下前序）**：确定每个节点最终运行时垂直区间 `[min_y, max_y]` 与 `final_h`。驱动优先级同 Pass 2。
5. **Pass 5 · 滚动内容边界重算与位置钳制**：在 4 遍得出全部 `Viewport` 与 `Content` 运行时尺寸后，立即在同一帧内执行第 4 节的 `ScrollRect` 范围与位置钳制，并平移 `Content` 子树的 `CanvasNode` 矩阵，确保绘制、裁剪与命中零滞后。

### 3.2 轴控制权与循环依赖阻断

| 冲突或环路情形 | 确定性处理规则与诊断 |
| --- | --- |
| **父 `UiLayoutGroup` 与子 `ContentSizeFitter` 争夺同一轴** | 父容器独占胜出：若子项未设 `ignore_layout` 且父容器控制该轴（`Grid` 控双轴，`Horizontal`/`Vertical` 在 `child_control_* == true` 时控该轴），忽略子项该轴的 `ContentSizeFitter`，记录去重告警 `LayoutAxisConflict`（Inspector 提示该轴受父容器控制）。非受控轴（如 `ScrollRect.content` 的垂直轴）由 `ContentSizeFitter` 合法接管。 |
| **拉伸子项依赖自适应父容器** | 父容器 $P$ 在某轴启用 `ContentSizeFitter` 且子项 $C$ 同轴为拉伸锚点（`anchor_min[a] != anchor_max[a]`）且无显式 `UiLayoutElement.preferred_*`：测量 $C$ 时禁止回读 $P$ 的待求尺寸，退化取 `max(0.0, size_delta[a])` 并记录去重诊断 `LayoutCycleDetected`，彻底杜绝递归环或帧间闪烁。 |
| **`ContentSizeFitter` 挂在 `ScreenSpace` 画布根** | `ScreenSpaceOverlay` 与 `ScreenSpaceCamera` 根尺寸由视口与 `CanvasScaler` 锁死，忽略根上 `ContentSizeFitter` 并记录 `UnsupportedCanvasRootFitter`；`WorldSpace` 根允许使用 `ContentSizeFitter` 自适应面板宽高。 |
| **`Grid(Flexible, Vertical)` + 水平 `ContentSizeFitter`** | 列数依赖高度而高度在 Pass 4 才确定：Pass 1 测量水平尺寸时使用节点作者基准高度估算列数，不做反向回流迭代，保证严格 $O(N)$ 收敛。 |

---

## 4. 内容变化后的 `ScrollRect` 滚动范围与位置钳制

衔接 [canvas-mask-scroll-input.md](canvas-mask-scroll-input.md) 第 3.2 节，设视口局部尺寸为 $(V_w, V_h)$，经 Pass 1–4 求解出的 `content` 运行时尺寸为 $(C_w, C_h)$，新可滚余量 $\Delta_x = \max(0, C_w - V_w)$、$\Delta_y = \max(0, C_h - V_h)$。

1. **保持当前视觉滚动偏移并硬钳制（`Clamped` 模式）**：
   - 在 `CanvasRuntime` 中维护每个 `ScrollRect` 的当前逻辑滚动偏移 `(left_scroll, top_scroll)`（`left_scroll = -c_xmin >= 0`，`top_scroll = c_ymax - V_h >= 0`；Play 启动首帧由作者 `normalized_position` 初始化：`left_scroll = n_x * Δ_x`、`top_scroll = (1.0 - n_y) * Δ_y`）。
   - 当文本换行、视口缩放或子项增删导致 $(C_w, C_h)$ 或 $(V_w, V_h)$ 变化时，同帧执行：
     $$\text{left\_scroll}' = \text{clamp}(\text{left\_scroll}, 0, \Delta_x), \quad \text{top\_scroll}' = \text{clamp}(\text{top\_scroll}, 0, \Delta_y)$$
   - 反算归一化位置供查询与检视器展示：
     $$n'_x = \begin{cases} \text{left\_scroll}' / \Delta_x & \Delta_x > 0 \\ 0.0 & \Delta_x = 0 \end{cases}, \qquad n'_y = \begin{cases} 1.0 - \text{top\_scroll}' / \Delta_y & \Delta_y > 0 \\ 1.0 & \Delta_y = 0 \end{cases}$$
   - **语义效果**：
     - 滚到底后内容部分缩短（$\Delta'_y > 0$ 且原 `top_scroll > Δ'_y`）：`top_scroll` 立即钳制为 $\Delta'_y$（$n'_y = 0.0$），新末尾紧贴视口底边，绝不出现底部空白悬空；
     - 滚到底后内容缩至小于等于视口（$\Delta'_y = 0$）：`top_scroll` 立即归 `0`（$n'_y = 1.0$），内容顶边回归视口顶边；
     - 停留在顶部或中段时尾部追加内容：`top_scroll` 保持不变，当前阅读画面静止不跳动。
2. **`Unrestricted` 模式**：内容尺寸变化不强制钳制偏移，保持原有 `left_scroll / top_scroll`。
3. **旧场景兼容**：未挂载 `ContentSizeFitter` 且未启用 `UiLayoutGroup` 的既有 `ScrollRect` 与 `UiText` 场景，`Content` 仍使用作者 `RectTransform` 尺寸，行为零变化。

---

## 5. 原创固定夹具与双端验收方案

实现任务提供 `assets/canvas-content-fit/scenes/Main.mscene.ron` 及配对 `.meta`。Editor `--nographics --verify-canvas-content-fit <out>` 与 Player 在 `DPI = 1.0` 下使用同一内置无衬线字体配置运行，产物写入 `tmp/docs-artifacts/testing-batches/canvas-content-fit/`。

### 5.1 夹具结构

- **Canvas**：`ScreenSpaceOverlay`，`ConstantPixelSize { scale_factor: 1.0 }`，`pixel_perfect = true`。
- **顶栏控制区（`y ∈ [8, 38]`，位于滚动视口之外）**：
  - `Btn_ToggleText`：在短文（`"Short note"`，1 行）与长文（预设 ASCII 词串，在宽 `260 px` 下精确折为 2 行、宽 `140 px` 下精确折为 4 行）间切换 `StoryText.text`。
  - `Btn_ToggleItem3`：切换 `Item_3` 的 `SceneActive`（初始 `false`）。
  - `Btn_ShortenPartial`：禁用 `Item_2`（保留 2 枚按钮）。
  - `Btn_ShortenUnder`：切短文并禁用 `Item_1`、`Item_2`（仅剩 1 枚按钮）。
- **滚动区域 `Scroll_Root` / `Viewport`**：位于 `x = 20, y = 50, w = vw - 40, h = 160`（挂载 `RectMask2D(padding = 0)`，`vertical = true, Clamped, normalized_position = [0.0, 1.0]`）。
- **`Content`**（顶部拉伸锚点 `anchor_min = [0, 1], anchor_max = [1, 1], pivot = [0.5, 1.0]`，宽随 `Viewport`，挂 `UiLayoutGroup::Vertical { padding: (10,10,10,10), spacing: 10, control_w/h: true, force_expand_w: true }` + **`ContentSizeFitter(Unconstrained, PreferredSize)`**）：
  - `StoryText`：`UiText { font_size: 16.0, line_height_scale: 1.25, wrap: true }`（单行高精确 `20 px`，无手动 `UiLayoutElement` 高度）。
  - `Item_0`（红）、`Item_1`（绿）、`Item_2`（蓝）、`Item_3`（黄，初始 `SceneActive(false)`）：均为固定高 `60 px` 的可点击 `UiButton`。

### 5.2 六种状态矩形、滚动偏移与命中预期表（`line_height = 20 px`）

| 验收场景 | 视口 `vw × vh` | `StoryText` 高 | `Content` 高 / `Δy` | `top_scroll` / `n_y` | 关键子项屏幕矩形 `(x, y, w, h)` 与点击命中预期 |
| --- | --- | --- | --- | --- | --- |
| **1. 短文（宽）** | `320 × 240` | `20`（1 行） | `250` / `90` | `0` / `1.000` | `StoryText (30,60,260,20)`、`Item_0 (30,90,260,60)`、`Item_1 (30,160,260,60)`；点 `(160,120)` 命中 `Item_0`。 |
| **2. 长文（宽）** | `320 × 240` | `40`（2 行） | `270` / `110` | `0` / `1.000` | `StoryText (30,60,260,40)`、`Item_0 (30,110,260,60)`、`Item_1 (30,180,260,60)`；点 `(160,140)` 命中 `Item_0`。 |
| **3. 视口变窄** | `200 × 240` | `80`（4 行） | `310` / `150` | `0` / `1.000` | `StoryText (30,60,140,80)`、`Item_0 (30,150,140,60)`、`Item_1 (30,220,140,60)` 被裁在 `y > 210` 外；点 `(100,180)` 命中 `Item_0`。 |
| **4. 新增 `Item_3`** | `320 × 240` | `40`（2 行） | `340` / `180` | `0` / `1.000` | `top_scroll` 保持 `0` 不跳动，`Δy` 增至 `180`，`Item_0` 维持 `(30,110,260,60)`。 |
| **5a. 滚到底部** | `320 × 240` | `40`（2 行） | `270` / `110` | `110` / `0.000` | `Item_2` 滚入 `(30,140,260,60)`；点 `(160,170)` 命中 `Item_2`（蓝）。 |
| **5b. 滚底后部分缩短（禁 `Item_2`）** | `320 × 240` | `40`（2 行） | `200` / `40` | **`40`** / `0.000` | 同帧钳制 `110 -> 40`，`Item_1` 落至 `(30,140,260,60)`；点 `(160,170)` 命中 `Item_1`（绿），底部无空白。 |
| **5c. 滚底后缩至小于视口（短文 + 仅 `Item_0`）** | `320 × 240` | `20`（1 行） | `110` / `0` | **`0`** / `1.000` | 同帧钳制 `110 -> 0`，`Item_0` 回归 `(30,90,260,60)`；点 `(160,120)` 命中 `Item_0`，点 `(160,170)` 无按钮命中。 |

### 5.3 作者值恢复、保存重开与双端验收命令

1. **作者值恢复与保存重开**：在 Editor 中关闭 `Content.content_size_fitter.enabled`，核对 `Content` 立即恢复为作者 `RectTransform.size_delta` 高度；撤销还原、保存副本并重开，核对 `ContentSizeFitter` 字段、`.meta` GUID 与场景脏状态一致；进入 Play 执行滚动与缩短后点击 Stop，核对 `StoryText.text`、`Item_*` 激活态、滚动偏移、作者 `RectTransform` 与撤销栈完整还原。
2. **双端一致与回归命令**：

```powershell
$ErrorActionPreference = 'Stop'
$run = Join-Path 'tmp/docs-artifacts/testing-batches/canvas-content-fit' ([guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Force -Path $run | Out-Null
function Invoke-Checked {
    param([string]$Exe, [string[]]$Arguments)
    & $Exe @Arguments 2>&1
    if ($LASTEXITCODE -ne 0) { throw "$Exe exited with $LASTEXITCODE" }
}

Invoke-Checked 'cargo' @('build','--locked','--release','-p','me-editor','-p','me-player')
$editor = '.\target\release\me-editor.exe'
$player = '.\target\release\me-player.exe'
Get-FileHash -Algorithm SHA256 $editor, $player

Invoke-Checked $editor @('--nographics','--verify-canvas-content-fit',"$run/editor") | Tee-Object -FilePath "$run/editor.log"
$project = "$run/editor/project"
$scene = 'assets/canvas-content-fit/scenes/Main.mscene.ron'

# Player 执行短文、长文、窄窗、滚到底及缩短钳制事件脚本
Invoke-Checked $player @('--project',$project,'--scene',$scene,'--width','320','--height','240','--canvas-event-script','assets/canvas-content-fit/scripts/wide_scroll_and_shorten.ron','--headless-capture',"$run/player-wide-shortened.png")
Invoke-Checked $player @('--project',$project,'--scene',$scene,'--width','200','--height','240','--canvas-event-script','assets/canvas-content-fit/scripts/narrow_long_text.ron','--headless-capture',"$run/player-narrow-long.png")

# 旧 Canvas 与布局单元回归
Invoke-Checked 'cargo' @('test','--locked','-p','me-ui','-p','me-ui-bridge')
Invoke-Checked $editor @('--nographics','--verify-canvas-editor',"$run/legacy-canvas")
```
