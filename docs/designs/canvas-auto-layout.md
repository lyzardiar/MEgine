# Canvas 自动布局与尺寸规则首版规格

任务 `task_6ff98eb9`。本规格盘点当前 `RectTransform` 与双端布局入口，定义横向（`Horizontal`）、纵向（`Vertical`）和规则网格（`Grid`）三种自动布局容器的首版规则、作者持久化、运行时矩形推导、绘制／裁剪／命中统一取值及原创夹具验收方案。基线为 `rewrite/v2`（提交 `4c6c9a5`），遵守 [check-arch.py](../../scripts/check-arch.py) 架构门禁。关联上游规格：[Canvas MVP](canvas-2d-mvp.md) · [Canvas 渲染模式与输入](canvas-render-modes-and-input.md) · [矩形遮罩与滚动](canvas-mask-scroll-input.md)。

---

## 1. 现状盘点、复用入口与模块职责

### 1.1 现有 `RectTransform` 与双端布局链路

| 现有源码入口 | 已有职责与不变量 |
| --- | --- |
| [rect_layout.rs](../../crates/me-ui/src/rect_layout.rs) | 零 ECS 纯数学求解器：`CanvasRect`（Y 向上 `[min, max]`）、`RectTransformSpec::solve(parent)`（锚点区间、Pivot、位置、负尺寸钳制为 `0`）、`CanvasScaleSpec::solve`（`ConstantPixelSize` / `ScaleWithScreenSize`）、`CanvasLayout::to_target` 与共享边像素对齐 `snap_rect`。 |
| [canvas.rs](../../crates/me-scene/src/canvas.rs) · [format.rs](../../crates/me-scene/src/format.rs) | 持久化作者组件 `UiCanvas`、`CanvasScaler`、`RectTransform`、`UiImage`、`UiText`、`UiButton`；当前无布局容器或子项布局属性组件。 |
| [me-ui-bridge/src/canvas.rs](../../crates/me-ui-bridge/src/canvas.rs) | **Editor 与 Player 共用布局入口**：`CanvasRuntime::layout_frame` -> `CanvasFrame::rebuild` 遍历激活 `UiCanvas` 根并按 `sibling_sort_key` 前序调用 `place_node` 生成唯一 `CanvasNode` 列表；`hit_test_detail` 按 `nodes.iter().rev()` 路由点击。 |
| [canvas_draw.rs](../../crates/me-ui-bridge/src/canvas_draw.rs) · [canvas_input.rs](../../crates/me-ui-bridge/src/canvas_input.rs) | 绘制与指针交互完全消费 `CanvasFrame.nodes` 的 `local_rect`、`target_rect`、`clip` 与 `clip_chain`，确保“画、裁、点”同源。 |

### 1.2 模块职责与架构边界

- **`me-ui`**（新增 `auto_layout.rs`，物理零 ECS）：定义纯数据结构与两遍确定性求解算法（横向／纵向主轴分配、交叉轴对齐、规则网格折行与溢出坐标），可直接执行纯 Rust 单元测试。
- **`me-scene`**（扩展 `canvas.rs`、`format.rs`、`canvas_transaction.rs`）：定义持久化组件 `UiLayoutGroup` 与 `UiLayoutElement`；在 `EntityRecord` 新增可选字段并随集成基线递增场景版本号，保留 `MSCENE03..05` 旧归档解码器；纳入 `TransactionLog` 撤销／重做与 Play／Stop 快照。
- **`me-ui-bridge`**（扩展 `canvas.rs`）：在 `CanvasFrame::rebuild` 中接入两遍求解（自底向上测量 + 自顶向下排布），推导受控子项的运行时 `CanvasRect` 并直接喂入 `place_node`，**零改动** `canvas_draw.rs` 与 `hit_test_detail` 的下游消费契约。
- **`me-editor` / `me-player`**：复用同一 `CanvasRuntime::layout_frame` 入口；Editor 提供 `Component > Layout` 挂载、Inspector 配置与受控子项只读提示，以及无窗口验收入口 `--verify-canvas-auto-layout`。

---

## 2. 首版容器与子项规则

### 2.1 组件定义与互斥约束

采用单一互斥容器组件 `UiLayoutGroup` 与可选子项属性组件 `UiLayoutElement`（均挂载于含 `RectTransform` 的 Canvas 节点上）。单实体至多挂载一个 `UiLayoutGroup`，从类型层面杜绝同节点同时挂载横向、纵向与网格容器的冲突。

- **`UiLayoutGroup` 公共字段**：
  - `enabled: bool`（默认 `true`；为 `false` 时容器休眠，所有子项回退为各自作者 `RectTransform`）
  - `padding: LayoutPadding { left: f32, right: f32, top: f32, bottom: f32 }`（默认全 `0.0`；非有限或负值钳制为 `0.0` 并记去重告警）
  - `child_alignment: LayoutAlignment`（9 宫对齐：`UpperLeft` 默认、`UpperCenter`、`UpperRight`、`MiddleLeft`、`MiddleCenter`、`MiddleRight`、`LowerLeft`、`LowerCenter`、`LowerRight`）
  - `kind: LayoutGroupKind`（`Horizontal` / `Vertical` / `Grid`）

- **`UiLayoutElement` 可选子项字段**：
  - `ignore_layout: bool`（默认 `false`；为 `true` 时脱离父容器排布，不占槽位与间距，照常按自身作者 `RectTransform` 相对父容器求解）
  - `min_width / min_height: Option<f32>`（有限且 `>= 0.0`）
  - `preferred_width / preferred_height: Option<f32>`（有限且 `>= 0.0`）
  - `flexible_width / flexible_height: Option<f32>`（有限且 `>= 0.0`）

### 2.2 横向（`Horizontal`）与纵向（`Vertical`）容器

参数：`spacing: f32`（默认 `0.0`，`>= 0.0`）、`reverse_arrangement: bool`（默认 `false`）、`child_control_width / child_control_height: bool`（默认 `true`）、`child_force_expand_width / child_force_expand_height: bool`（默认 `false`）。

设父容器运行时矩形尺寸为 `(W, H)`，扣除内边距后内容可用区为 `inner_w = max(0, W - pad.left - pad.right)`、`inner_h = max(0, H - pad.top - pad.bottom)`。设参与排布的激活子项有 $N$ 个，总间距 $G = \max(0, N - 1) \cdot \text{spacing}$，可用主轴空间 $A = \text{inner\_main} - G$。

1. **子项尺寸来源与回退**：
   - 若某轴 `child_control_* == false`：该子项在该轴直接使用其自身 `RectTransform` 相对父容器求得的尺寸，不参与弹性缩放（主轴仍顺次排布位置，交叉轴按 `child_alignment` 对齐）。
   - 若某轴 `child_control_* == true`：
     - `min` 取 `UiLayoutElement.min_*`，缺省时嵌套容器取自底向上测量的最小尺寸，叶子节点取 `0.0`。
     - `pref` 取 `UiLayoutElement.preferred_*`，缺省时嵌套容器取测量首选尺寸，叶子节点取 `max(0.0, rect.size_delta[axis])`（若该轴为拉伸锚点 `anchor_min != anchor_max` 且 `size_delta <= 0`，回退为 `0.0`）。定义有效首选尺寸 $\text{eff\_pref}_i = \max(\min_i, \text{pref}_i)$。
     - 弹性权重 $f_i$：若 `UiLayoutElement.flexible_*` 为 `Some(v)` 则取 `v`；否则当 `child_force_expand_* == true` 时取 `1.0`，为 `false` 时取 `0.0`。
2. **主轴确定性分配**：
   - 若 $A \le \sum \min_i$：所有子项取 $\min_i$（溢出按第 2.5 节处理）。
   - 若 $\sum \min_i < A \le \sum \text{eff\_pref}_i$：令 $t = (A - \sum \min_i) / \max(\sum \text{eff\_pref}_i - \sum \min_i, 10^{-6})$，子项 $i$ 尺寸为 $\min_i + t \cdot (\text{eff\_pref}_i - \min_i)$。
   - 若 $A > \sum \text{eff\_pref}_i$：剩余空间 $R = A - \sum \text{eff\_pref}_i$。若总弹性 $F = \sum f_i > 0$，则子项 $i$ 尺寸为 $\text{eff\_pref}_i + R \cdot (f_i / F)$；若 $F == 0$，子项保持 $\text{eff\_pref}_i$，整段内容按 `child_alignment` 在 `inner_main` 内左/中/右（横向）或上/中/下（纵向）对齐。
3. **交叉轴分配**：
   - 若 `child_control_cross == true`：当 `child_force_expand_cross == true` 或 $f_{\text{cross}, i} > 0$ 时，子项交叉轴尺寸撑满 `max(min_cross, inner_cross)`；否则取 `clamp(eff_pref_cross, min_cross, inner_cross)`，并按 `child_alignment` 在交叉轴对齐。
4. **顺序**：`reverse_arrangement = true` 仅翻转子项沿主轴的排列位置，**不改变** ECS `SiblingIndex` 与画家绘制前后遮挡顺序。

### 2.3 规则网格（`Grid`）容器

参数：`cell_size: [f32; 2]`（默认 `[100.0, 100.0]`，各轴 `> 0.0`，非法值钳制为 `1.0` 并告警）、`spacing: [f32; 2]`（默认 `[0.0, 0.0]`，`>= 0.0`）、`start_corner: UpperLeft | UpperRight | LowerLeft | LowerRight`（默认 `UpperLeft`）、`start_axis: Horizontal | Vertical`（默认 `Horizontal`）、`constraint: Flexible | FixedColumnCount(u32) | FixedRowCount(u32)`（默认 `Flexible`，固定数 `< 1` 钳制为 `1`）。

- **行列计算**（$N$ 为参与排布的激活子项数）：
  - `FixedColumnCount(c)`：`cols = c`，`rows = ceil(N / c)`。
  - `FixedRowCount(r)`：`rows = r`，`cols = ceil(N / r)`。
  - `Flexible`：若 `start_axis == Horizontal`，`cols = max(1, floor((inner_w + sx) / (cw + sx)))`，`rows = ceil(N / cols)`；若 `start_axis == Vertical`，`rows = max(1, floor((inner_h + sy) / (ch + sy)))`，`cols = ceil(N / rows)`。
- **排布与对齐**：
  - 实际使用列数 `used_cols = min(N, cols)`（行优先时，反之亦然），内容包络盒尺寸为 `grid_w = used_cols * cw + max(0, used_cols - 1) * sx`、`grid_h = used_rows * ch + max(0, used_rows - 1) * sy`。
  - 整体内容包络盒按 `child_alignment` 在 `inner_w × inner_h` 内定位，格子按 `start_corner` 与 `start_axis` 填充，所有受控子项强制为 `cell_size`（忽略 `UiLayoutElement` 尺寸字段，仍尊重 `ignore_layout: true`）。

### 2.4 子项排序、禁用子项与嵌套测量顺序

1. **排序与禁用**：直接子项严格按 `CanvasHierarchy` 的 `sibling_sort_key` 升序收集。`SceneActive(false)` 的禁用子项、缺少 `RectTransform` 的节点、独立子 `UiCanvas` 根以及 `UiLayoutElement.ignore_layout == true` 的节点均跳过，不占槽位、不占间距、不计入测量。
2. **两遍确定性嵌套求解（零迭代振荡）**：
   - **Pass 1（自底向上 Measure）**：对每个激活 `UiCanvas` 子树执行后序遍历，计算每个节点的 `(min_size, pref_size, flex)`。嵌套 `UiLayoutGroup` 汇总其参与子项测量值并叠加自身 `padding` 与 `spacing`（横向主轴求和、交叉轴取最大；纵向同理；网格按当前约束得出包络尺寸）。若嵌套容器自身同时挂有 `UiLayoutElement`，显式非 `None` 字段覆盖汇总值。
   - **Pass 2（自顶向下 Arrange）**：执行前序遍历确定最终运行时 `CanvasRect`。父容器先确定自身 `local_rect`，再一次性计算所有参与子项的运行时 `placed: CanvasRect` 并传入子节点继续递归，因此内层嵌套容器（如 `Vertical` 内的 `Horizontal` 与 `Grid`）始终基于外层分配后的准确宽高进行排布。

### 2.5 溢出规则

当内容总最小尺寸或固定网格包络超出父容器 `inner_w` / `inner_h` 时：**允许子项矩形超出父容器边界**（按起始边或对齐基准顺延，绝不产生负宽高）。未启用裁剪时溢出子项正常绘制与命中；当父容器或祖先启用 `UiImage.clip_children = true`（或后续 `RectMask2D`）时，溢出部分被严格裁剪且裁剪区外不响应点击。

---

## 3. 持久化、运行时推导与绘制／裁剪／命中统一取值

1. **作者配置与运行时解耦（严禁回写 `RectTransform`）**：
   - 场景保存只持久化作者编写的 `RectTransform`、`UiLayoutGroup` 与 `UiLayoutElement`。
   - `CanvasFrame::rebuild` 计算出的子项布局矩形仅写入运行期 `CanvasNode`，**绝不覆盖 ECS 中的作者 `RectTransform`**。因此：改变视口大小、切换子项激活态或进入 Play 均不会误标脏场景或污染 Undo 栈；关闭或移除 `UiLayoutGroup` 后所有子项立即还原至原作者 `RectTransform`。
2. **旧场景兼容**：
   - `EntityRecord` 新增 `layout_group: Option<UiLayoutGroup>` 与 `layout_element: Option<UiLayoutElement>`（`#[serde(default, skip_serializing_if = "Option::is_none")]`）。集成时递增 `SCENE_SCHEMA_VERSION` 并保留 `MSCENE03..05` 与无魔数 v2 解码器；旧场景缺省读为 `None`，走 100% 原有 `RectTransform` 路径。
3. **绘制、裁剪与指针命中统一取值**：
   - 受控子项在 `CanvasFrame::rebuild` 中用运行时 `placed: CanvasRect` 与自身 `rect.pivot`、`rotation_degrees` 生成 `local_rect`、`plane_from_local`、`paint_to_plane` 与 `target_rect`（支持 `ScreenSpaceOverlay`、`ScreenSpaceCamera` 与 `WorldSpace` 三种 Canvas 模式）。
   - `UiImage.clip_children` 直接压入该运行时矩形至 `clips` 链；`canvas_draw.rs` 与 `CanvasFrame::hit_test_detail` 直接消费同一 `CanvasNode`。开启 `pixel_perfect` 时沿用 `snap_rect` / `snap_to_screen` 共享边缘取整，相邻子项零 1 px 缝隙。

---

## 4. 仍需独立规格的后续布局能力

以下能力不在本首版范围，后续需独立出规格与验收夹具：
1. **`ContentSizeFitter`**：依据子项汇总或 `UiText` 测量结果反推自身容器尺寸（需明确与锚点拉伸冲突及父子约束优先级）。
2. **`UiText` 固有尺寸测量回流**：多行自动换行高度随分配宽度动态变化（需引入宽度确定后的二次高度测量与字体度量缓存）。
3. **[`AspectRatioFitter`](canvas-aspect-ratio-fitter.md)**：以固定宽高比约束单轴、适配或覆盖父框。
4. **`ScrollRect` 内容区自动撑开联动**：`UiLayoutGroup` + `ContentSizeFitter` 驱动可滚动内容尺寸并与滚动条同步。
5. **进阶网格与流式布局**：跨行列（`colspan`/`rowspan`）、不等宽自动折行 `FlowLayout` 与 RTL 镜像排版。

---

## 5. 原创固定夹具与双端验收方案

实现任务提供 `assets/canvas-auto-layout/scenes/Main.mscene.ron` 及配对 `.meta`。Editor `--nographics --verify-canvas-auto-layout <out>` 与 Player `--headless-capture` / `--simulate-click` 使用同一候选在 `DPI = 1.0` 下运行，产物输出至 `tmp/docs-artifacts/testing-batches/canvas-auto-layout/`。

### 5.1 夹具结构

- **Canvas**：`ScreenSpaceOverlay`，`ConstantPixelSize { scale_factor: 1.0 }`，`pixel_perfect = true`（Canvas 逻辑单位与像素 1:1）。
- **`RootColumn`**（锚点全屏拉伸、四周留 `20 px` 边距，`UiLayoutGroup::Vertical { padding: (10,10,10,10), spacing: 10, UpperLeft, control_w/h: true, force_expand_w: true }`）：
  1. **`HeaderRow`**（`preferred_height = 40`，`UiLayoutGroup::Horizontal { padding: (8,8,4,4), spacing: 8, MiddleLeft, control_w/h: true, force_expand_h: true }`）：
     - `BtnA`（红，`min_w = 80, pref_w = 100, flex_w = 0`，`UiButton` 绑定 `ToggleEntityActive(BtnHidden)`）
     - `BtnHidden`（紫，初始 **`SceneActive(false)`**，`min_w = 80, pref_w = 100, flex_w = 0`）
     - `SpacerFlex`（绿，`min_w = 40, pref_w = 40, flex_w = 1`）
     - `BtnB`（蓝，`min_w = 80, pref_w = 80, flex_w = 0`）
  2. **`BadgeIgnore`**（黄，`UiLayoutElement { ignore_layout: true }`，右上角锚点 `[1,1]`、`pivot [1,1]`、`anchored_position [-4, -4]`、`size [24, 24]`）。
  3. **`CardGrid`**（`preferred_height = 180, flexible_height = 1`，`UiImage { clip_children: true }`，`UiLayoutGroup::Grid { padding: (10,10,10,10), cell_size: [100, 60], spacing: [10, 10], UpperLeft, Horizontal, Flexible }`）：内含 5 个激活卡片 `Card_0..Card_4`（`Card_4` 为青色 `UiButton`）。

### 5.2 不同视口子项矩形与点击预期表（单位：目标像素 `(x, y, w, h)`，容差 `0 px`）

| 节点 | `640 × 360`（初始） | `640 × 360`（点击 `BtnA` 激活 `BtnHidden` 后） | `400 × 300`（初始） |
| --- | --- | --- | --- |
| `RootColumn` | `(20, 20, 600, 320)` | `(20, 20, 600, 320)` | `(20, 20, 360, 260)` |
| `BadgeIgnore` | `(592, 24, 24, 24)` | `(592, 24, 24, 24)` | `(352, 24, 24, 24)` |
| `HeaderRow` | `(30, 30, 580, 40)` | `(30, 30, 580, 40)` | `(30, 30, 340, 40)` |
| `BtnA` | `(38, 34, 100, 32)` | `(38, 34, 100, 32)` | `(38, 34, 100, 32)` |
| `BtnHidden` | *禁用跳过（无节点）* | `(146, 34, 100, 32)` | *禁用跳过（无节点）* |
| `SpacerFlex` | `(146, 34, 368, 32)` | `(254, 34, 260, 32)` | `(146, 34, 128, 32)` |
| `BtnB` | `(522, 34, 80, 32)` | `(522, 34, 80, 32)` | `(282, 34, 80, 32)` |
| `CardGrid` | `(30, 80, 580, 250)`（`5` 列） | `(30, 80, 580, 250)`（`5` 列） | `(30, 80, 340, 190)`（`3` 列） |
| `Card_0` | `(40, 90, 100, 60)` | `(40, 90, 100, 60)` | `(40, 90, 100, 60)` |
| `Card_3` | `(370, 90, 100, 60)` | `(370, 90, 100, 60)` | `(40, 160, 100, 60)` |
| `Card_4` | `(480, 90, 100, 60)` | `(480, 90, 100, 60)` | `(150, 160, 100, 60)` |

**点击与裁剪断言**：
1. `640 × 360` 点击 `(88, 50)`（`BtnA` 中心）→ 激活 `BtnHidden`；像素 `(196, 50)` 由绿（`SpacerFlex`）变为紫（`BtnHidden`），`SpacerFlex` 宽由 `368` 缩至 `260`。
2. `640 × 360` 点击 `(530, 120)` 命中 `Card_4`；`400 × 300` 点击 `(200, 190)` 命中折行至第二行的 `Card_4`。
3. 溢出裁剪：在 `400 × 210` 下（`CardGrid` 底边位于 `y = 180`，`Card_4` 占 `y = 160..220`），点击 `(200, 170)`（裁剪内）命中 `Card_4`，点击 `(200, 195)`（裁剪外）**不命中**且像素为底色。

### 5.3 验收步骤与复现命令

1. **嵌套布局与响应式重排**：用 Player 分别在 `640×360`、`400×300`、`400×210` 抓图与模拟点击，校验第 5.2 节全部矩形、像素颜色与命中日志。
2. **保存重开与撤销重做**：Editor 打开工程副本，修改 `HeaderRow.spacing`（`8 -> 16`）并撤销还原，核对修改前后子项 `RectTransform` 作者字段零改写；保存副本并重开，核对 `UiLayoutGroup`、`UiLayoutElement` 与场景 `.meta` GUID 完整保留。
3. **Play／Stop 恢复**：Editor 进 Play 点击 `BtnA (88, 50)` 验证 `BtnHidden` 激活与 `SpacerFlex` 重排；Stop 后验证 `BtnHidden` 恢复禁用、子项矩形回归初始表、选中项／Undo 栈／脏标完整还原。
4. **旧 Canvas 回归**：运行 `me-ui`、`me-ui-bridge` 单元测试及既有 `--verify-canvas-editor`，确保未挂载布局容器的旧 Canvas 零行为变化。

```powershell
$ErrorActionPreference = 'Stop'
$run = Join-Path 'tmp/docs-artifacts/testing-batches/canvas-auto-layout' ([guid]::NewGuid().ToString('N'))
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

Invoke-Checked $editor @('--nographics','--verify-canvas-auto-layout',"$run/editor") | Tee-Object -FilePath "$run/editor.log"
$project = "$run/editor/project"
$scene = 'assets/canvas-auto-layout/scenes/Main.mscene.ron'

Invoke-Checked $player @('--project',$project,'--scene',$scene,'--width','640','--height','360','--headless-capture',"$run/layout-640x360.png")
Invoke-Checked $player @('--project',$project,'--scene',$scene,'--width','640','--height','360','--simulate-click','88,50','--headless-capture',"$run/layout-640x360-toggle.png")
Invoke-Checked $player @('--project',$project,'--scene',$scene,'--width','400','--height','300','--simulate-click','200,190','--headless-capture',"$run/layout-400x300-card4.png")
Invoke-Checked $player @('--project',$project,'--scene',$scene,'--width','400','--height','210','--simulate-click','200,195','--headless-capture',"$run/layout-400x210-clipped.png")

# 旧 Canvas 与布局单元回归
Invoke-Checked 'cargo' @('test','--locked','-p','me-ui','-p','me-ui-bridge')
Invoke-Checked $editor @('--nographics','--verify-canvas-editor',"$run/legacy-canvas")
```
