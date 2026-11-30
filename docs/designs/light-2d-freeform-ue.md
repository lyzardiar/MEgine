# 2D 自由形状多边形光源（`Freeform Light2D`）顶点编辑与衰减预览 UE 规格

- **任务编号**：`task_66a462d9`（前置界面 UE 设计与实现后界面验收走查基准）
- **权威系统规格**：[light-2d-freeform.md](light-2d-freeform.md)（`task_79632958`，提交 `38c78e7`，凹／凸多边形 SDF 衰减、光层共存与非法轮廓回退）
- **关联界面基线**：[lighting-2d-ue.md](lighting-2d-ue.md) · [lighting-2d.md](lighting-2d.md) · [frame-debugger-ue.md](frame-debugger-ue.md)
- **对齐源码锚点**：[inspector_lighting_2d.rs](../../crates/me-editor/src/inspector_lighting_2d.rs) · [lighting_2d_gizmos.rs](../../crates/me-editor/src/lighting_2d_gizmos.rs) · [lighting_2d_actions.rs](../../crates/me-editor/src/lighting_2d_actions.rs) · [lighting_2d_input.rs](../../crates/me-editor/src/lighting_2d_input.rs) · [lighting_panel.rs](../../crates/me-editor/src/lighting_panel.rs) · [shadow_2d.rs](../../crates/me-base/src/shadow_2d.rs) · [theme_ext.rs](../../crates/me-editor/src/theme_ext.rs) · [check-arch.py](../../scripts/check-arch.py)

---

## 1. 创建挂载入口、模块拆分与自绘隔离铁律

### 1.1 四路创建入口、Hierarchy 微章与 `Lighting` 混音台联动

1. **创建与组件切型入口**（复用 [lighting_2d_actions.rs](../../crates/me-editor/src/lighting_2d_actions.rs) 单事务创建管线）：
   - **对象菜单（4 处同步）**：顶栏 `GameObject > Light > Freeform Light 2D`、Hierarchy 左上 `+ > Light > Freeform Light 2D`、Hierarchy 右键与 Scene 2D 右键 `Light > Freeform Light 2D`（固定 Action ID：**`Create_FreeformLight2D`**）。在 Scene 2D 右键点 `(x, y, 0)`（其余取原点）生成 `"Freeform Light 2D"` 实体，默认挂载 `Light2D { enabled: true, kind: Freeform, color: [1.0, 1.0, 1.0], intensity: 1.0, freeform_vertices: [[-0.5, -0.5], [0.5, -0.5], [0.5, 0.5], [-0.5, 0.5]], freeform_falloff_distance: 0.5, falloff_exponent: 1.0, target_sorting_layers: All, .. }`，创建当帧自动选中并记 **`1` 笔** `TransactionBatch`。
   - **组件与混音台入口**：已有实体挂载 `Light 2D` 后，在 `Fold_Light2D` 顶部点击 **`Seg_Light2dKind_Freeform`** 一键切换为 `Freeform`（切换至 `Global / Point` 时**完整保留内存中的 `freeform_vertices` 与 `freeform_falloff_distance` 不清空**，便于往返对比与 `Ctrl+Z` 还原）；`Lighting > 2D Lights` 混音台底部新增快捷钮 `Btn_Lighting2dAddFreeform`（`"+ Freeform Light 2D"`）。
2. **Hierarchy 行内图标与微章规范**：
   - 合法启用态：图标 `ic::PENTAGON`（或 `ic::SPARKLES`），着色翠青 `pk::IC_IMAGE`（`#4FC1A6`），右侧胶囊微章 **`2D Freeform`**（区别于 `Global` 的 `#38BDF8` 与 `Point` 的 `#E8C547`）。
   - 非法轮廓／越界停用态：图标与微章描绯红框 `pk::ERR`（`#F04D58`），显示 **`! Freeform`**，一眼定位自交或退化光源。

### 1.2 `600` 行架构门禁子模块拆分（`controls.rs` 净行数 `0` 增长）

当前 [inspector_lighting_2d.rs](../../crates/me-editor/src/inspector_lighting_2d.rs)（`347` 行）、[lighting_2d_gizmos.rs](../../crates/me-editor/src/lighting_2d_gizmos.rs)（`343` 行）与 [lighting_2d_actions.rs](../../crates/me-editor/src/lighting_2d_actions.rs)（`325` 行）均已超半数预算，且 `controls.rs`（`974` 行）逼近 `1000` 行硬上限。新增实现必须拆为同目录子模块，并直接复用 `lighting_2d_input.rs` 既有钩子（`controls.rs` **零新增代码行**）：

| 模块路径 | 行数预算 | 核心职责边界 |
| :--- | :---: | :--- |
| `crates/me-editor/src/inspector_lighting_2d/freeform.rs` | `<= 260` 行 | 构建 `Freeform` 衰减控件、形状预设栏、绕向／镜像只读状态行、`3..=64` 滚动顶点表、冲突边红框定位、有效形状恢复卡及 `< 260 px` 窄栏布局。 |
| `crates/me-editor/src/lighting_2d_gizmos/freeform.rs` | `<= 280` 行 | 在 `Scene 2D` 绘制核心多边形实线环、精确等距外扩衰减虚线环（凸圆弧＋凹内湾裁剪）、顶点／边中点／外扩宽度三类手柄、冲突边 `#i × #j` 高亮与交点 `✕` 标记。 |
| `crates/me-editor/src/lighting_2d_actions/freeform.rs` | `<= 220` 行 | 处理 `Create_FreeformLight2D`、顶点增删改、2-opt 自交解结、微短边合并、回退最近合法轮廓 `last_valid_vertices`、预设形状与 3D 旋转拍平事务。 |
| `crates/me-editor/src/headless_light_2d_freeform.rs` | `<= 440` 行 | 承载 `--nographics --verify-light-2d-freeform <out>` 编辑器交互、撤销、冲突恢复及双夹具像素对账。 |

### 1.3 自绘 UI 与双视口隔离三条铁律

1. **装饰子节点 `"::"` 命中冒泡**：所有模式切换钮、预设钮、顶点行 `[+]`/`[×]`、冲突修复按钮内部文本与图标名称必须带 `"::"` 后缀，确保指针点击零死区冒泡。
2. **细手柄与线框强制 `corner_radius: 0.0`**：`8×8 px` 顶点方形手柄、`7×7 px` 外扩衰减手柄、`1.0~2.5 px` 多边形实／虚线段及 `36 px` 衰减曲线柱条均显式设置 `corner_radius: 0.0`。
3. **编辑叠层与 `Game` 视口物理隔离**：多边形线框、手柄、自交红线与 `[☀ 2D Light]` 直通预览开关仅作用于 `Scene` 视口（`view_id = 0`），严禁写入 `Game` 视口（`view_id = 2`）或 `me-player` 离屏纹理。

---

## 2. Inspector 面板、顶点列表、衰减配置与窄栏自适应规范

### 2.1 `Fold_Light2D`（`kind == Freeform`）完整结构示意

当 `light.kind == Light2DKind::Freeform` 时，自动隐藏仅属 `Point` 的 `Inner/Outer Radius` 与 `2D Hard Shadows`（面光源不投射单点射线硬阴影），展开 **`Freeform Polygon & SDF Falloff`** 分区：

```text
[宽栏 iw >= 260 px · 选中 ConcaveRight_CW_Mirrored (6 顶点凹 L 形 + scale.x = -1)]
▾ [✓] [⬠] Light 2D                                                       [⋮]
  Light Type              [ Global | Point | ● Freeform ]                    <-- Seg_Light2dKind_{Global,Point,Freeform}
  Color (sRGB)            [■] [ #0000FF                             ]        <-- Btn_Light2dColorSwatch + Input_Light2dColorHex
  Intensity               [===●===============] [ 1.00              ]        <-- Slider_Light2dIntensity + Input_Light2dIntensity
  Freeform Polygon (3..64 Vertices)
  [ ● Editing Polygon in Scene 2D (Esc to exit) ]                            <-- Btn_Light2dEditFreeform (pk::PINK)
  Presets: [□ Box 1×1] [⬡ Hex 6v] [▛ L-Shape] [⤢ Match Sprite]              <-- Btn_FreeformPreset_{Box,Hex,L,Sprite}
  Vertices: 6 / 64 · Authored: CW → Auto-CCW · Mirrored (scale.x<0) ✓       <-- Lbl_FreeformWindingStatus
  ┌─ List_Light2dFreeformVerts (max_h: 160px, wheel scrollable) ───────────┐
  │ #0  [ -1.50     ] [ -1.50     ]  [ + ] [ × ]                           │ <-- FreeformVertRow_0 + Input_FreeformVert_0_{X,Y}
  │ #1  [ -1.50     ] [  1.50     ]  [ + ] [ × ]                           │     + Btn_FreeformMid_0 + Btn_FreeformDel_0
  │ ...                                                                    │
  └────────────────────────────────────────────────────────────────────────┘
  Edge Falloff (Exact Polygon SDF)
  Falloff Distance        [==●================] [ 1.00              ]        <-- Slider_Light2dFreeformFalloff + Input_Light2dFreeformFalloff
  World Falloff: 1.00 u (Soft SDF band; concave corners clamp single-edge)  <-- Lbl_FreeformWorldFalloff
  Falloff Exponent        [==●================] [ 1.00              ]        <-- Slider_Light2dFalloff + Input_Light2dFalloff
  [████████████▓▓▓▓▒▒▒▒░░░░░░░░░░░░]  (Core 1.0 → Smooth Hermite^exp)       <-- Light2dFalloffCurve (corner_radius: 0.0)
  Target Sorting Layers   [All] [None]  [✓] Gameplay (+100) ...
```

### 2.2 核心字段校验、绕向／镜像状态提示与硬边／软边反馈

| 字段／控件 | 固定 Widget ID | 值域与交互反馈规则 |
| :--- | :--- | :--- |
| **`Light Type` 三态切换** | `Seg_Light2dKind_Freeform` | 点击提交 `1` 笔 `"Edit Light 2D"` 事务；首次切入 `Freeform` 时若 `freeform_vertices` 为空自动填入单位正方形 `UNIT_BOX`。 |
| **场景多边形编辑开关** | `Btn_Light2dEditFreeform` | 点击进入／退出 `PolyEditTarget::FreeformLight` 子模式（自动聚焦 `Scene 2D` 并确保 `show_gizmos = true`）。 |
| **形状快捷预设** | `Btn_FreeformPreset_Box` / `Hex` / `L` / `Sprite` | 单击分别重置为 `1×1` 正方形、`6` 顶点正六边形、标准 `6` 顶点凹 `L` 形，或匹配同实体 `SpriteRenderer` 局部矩形包围盒（无精灵时置灰），各计 `1` 笔 Undo。 |
| **绕向与镜像状态行** | `Lbl_FreeformWindingStatus` | 实时解析 `ShadowPolygon2D` 与 `WorldTransform`：<br/>• 若局部录入为顺时针（$2A < 0$），显示 `"Authored: CW (auto-normalized to CCW)"`；<br/>• 若存在负缩放镜像（如 `scale = (-1, 1, 1)`，2D 行列式 $< 0$），追加 `"· Mirrored → World CCW ✓"`，明确无需手工倒序顶点。 |
| **顶点行列表（`3..=64`）** | `List_Light2dFreeformVerts`<br/>`Input_FreeformVert_{i}_{X,Y}`<br/>`Btn_FreeformMid_{i}`<br/>`Btn_FreeformDel_{i}` | • 单击行号 `#i` 同步高亮 Scene 2D 中对应第 `i` 号顶点手柄；<br/>• `[+]` 在边 $\overline{v_i v_{(i+1)\bmod N}}$ 中点插入新顶点（**`N >= 64` 时置灰禁用**并提示 `"Max 64 vertices reached"`）；<br/>• `[×]` 删除顶点 `v_i`（**`N <= 3` 时置灰禁用**，保底三角形）。 |
| **`Falloff Distance`** | `Slider_Light2dFreeformFalloff`<br/>`Input_Light2dFreeformFalloff`<br/>`Lbl_FreeformWorldFalloff` | • 默认 `0.50`，滑轨映射高频区间 `0.00..=10.00`，数值框硬钳制闭区间 **`[0.00, 1024.00]`**。<br/>• **`0.00` 硬边模式提示**：当设为 `0.00`（或缩放后 $F_{\text{world}} \le 10^{-5}$，如 `GreenFreeform`）时，下方显示青色微标 `"Hard-Edge Mode (0 falloff · fast ear-clipped triangles)"`，并置灰下方 `Falloff Exponent`（保留内存原值）。<br/>• 非 `1.0` 缩放时显示 `"World Falloff: <F_world> u (scale_xy = <s>)"`。 |
| **`Falloff Exponent`** | `Slider_Light2dFalloff`<br/>`Input_Light2dFalloff` | 与 `Point` 共用 `[0.10, 16.00]`（默认 `1.00`）及 `36 px` 衰减预览条 `Light2dFalloffCurve`。 |

### 2.3 `200 px` 极窄栏（`iw < 260 px`）零裁切响应式规则

沿用 `inspector_lighting_2d::property` 的 `< 260 px` 断点：
1. **标签上移与滑轨双行堆叠**：`Light Type` 三按钮缩写为 `[Global | Point | Free]`；`Intensity`、`Falloff Distance` 与 `Falloff Exponent` 标签置顶，下方紧接 `[滑轨 + 56px 数值框]`。
2. **预设栏与顶点行紧凑排布**：预设按钮折为 `2 × 2` 双行网格（`[□ Box] [⬡ Hex]` / `[▛ L] [⤢ Spr]`）；当 `iw < 240 px`（含 `200 px` 极限窄栏）时，每条顶点行 `FreeformVertRow_{i}` 自动拆为双层（首层 `#i` + 右侧 `[+ Mid] [× Del]`，次层双列等宽 `[X] [Y]` 数值框，每框净宽 `>= 78 px` 完整容纳 `-12.50` 无截断）；`< 230 px` 时五层排序掩码自动折叠为 `Drop_Light2dLayers` 下拉框。

---

## 3. Scene 2D 命中、拖拽、接管与取消状态机及衰减轮廓预览

### 3.1 核心多边形环与精确 SDF 外扩衰减等距轮廓预览

```text
[Scene 2D 视口 · 选中 ConcaveLeft_CCW (凹 L 形 + Falloff = 1.0)]
       ╭ ─ ─ ─ ─ ─ ─ ╮ (凸角光滑圆弧 R = F_world)
       ┆  #5 ■───────■ #4
       ┆     │       │  <-- 凹内湾缺口 P3 (-4, 0): 外扩虚线在内折处单次裁剪求交,
       ┆     │   ✕ P3│      直观呈现 Exact Polygon SDF 无双边交叠过亮 (sRGB 188)!
       ┆     │       ╰──────■ #2 ╮
       ┆     │        [+]        ┆ <-- 边外侧中点法向手柄 Handle::FreeformFalloff (◆)
       ┆  #0 ■──────────────■ #1 ╯
       ╰ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ╯
```

1. **未选中态轻量标记**：`show_gizmos == true` 时，场景内未选中的激活 `Freeform` 光源在局部质心世界投影处绘制 `14 px` 着色五边形图标 `"scene_view::freeform_light_icon"`（单击直接选中该光源实体）。
2. **选中态双层轮廓视觉编码**：
   - **内层满强核心环（Core Polygon，$\text{atten} = 1.0$）**：沿世界顶点环 $(W_0, \dots, W_{N-1})$ 绘制 **`2.0 px` 暖金实线** `pk::IC_LIGHT`（`#E8C547`，带微弱光源自身颜色内衬提示）。
   - **外层零光强截止边界（Outer SDF Iso-Contour，$d(P) = F_{\text{world}}$）**：当 $F_{\text{world}} > 10^{-5}$ 时，以 **`1.0 px` 亮青蓝虚线 `INNER`（`#5AA9FF`）** 绘制距离多边形外侧恰为 $F_{\text{world}}$ 的等距包络线——直边段沿世界 CCW 外法向 $\hat{n}_i^{\text{out}}$ 平移 $F_{\text{world}}$，**凸顶点处绘制半径 $F_{\text{world}}$ 的圆弧段**，**凹内角（Reflex Vertex）处按相邻外扩线段求交裁剪内折死角**，与片元 `sdPolygon` 辐射边界逐像素吻合。当 `freeform_falloff_distance == 0.0` 时不绘制外扩虚线，仅保留实线硬边轮廓。

### 3.2 三类画布手柄命中优先级与顶点增删移动交互

在 `lighting_2d_gizmos::press` 中，当选中挂载 `Light2D { kind: Freeform }` 的未锁定实体时，按以下**由高到低命中优先级**检测（热区半径 `6.0 px`，即 `8×8 px` 视觉块外扩 `2.0 px` 容差）：

| 优先级 | 手柄枚举与视觉形态 | 激活条件 | 左键点击／拖拽交互语义 |
| :---: | :--- | :--- | :--- |
| **1（最高）** | **`Handle::FreeformVertex(i)`**<br/>`8×8 px` 直角方柄（常态纯白 `pk::WHITE`，当前选中顶点 `#i` 高亮品红 `SELECTED` `#F0507A`） | 开启 `PolyEditTarget::FreeformLight`（选中 `Freeform` 实体时默认支持直接点选，或点 `Btn_Light2dEditFreeform` 锁定） | • **普通左键按下拖拽**：选中顶点 `vertex = Some(i)`，经 `collider_inverse`（宿主 XY 平面逆矩阵）实时反算局部 `[x, y]`（按住 `Shift` 锁水平／垂直轴，按住 `Alt` 临时吸附网格），光标旁跟随显示 `#i: (x, y)` 胶囊，每帧实时刷新 `LightMap2D`。<br/>• **`Ctrl + 左键单击`**（或选中后按 `Delete / Backspace`）：当 `N > 3` 时立即删除 `v_i` 并提交 **`1` 笔** `UpdateLight2D` 事务；`N <= 3` 时状态栏提示 `"Minimum 3 vertices required"`（`0` 事务）。 |
| **2** | **`Handle::FreeformMid(i)`**<br/>悬停边中点（或距边 `<= 6 px` 投影点）浮现 `12×12 px` 亮蓝 `[+]` 幽灵标 | 开启多边形编辑且 **`N < 64`**、未处于拖拽中 | 左键单击立即在边 $\overline{v_i v_{(i+1)\bmod N}}$ 的点击投影点（中点悬停取精确中点）插入新顶点 `v_{i+1}`，自动选中 `i + 1` 并可无缝继续按住拖动定位，松手合并为 **`1` 笔**事务（满 `64` 点时隐藏 `[+]`）。 |
| **3** | **`Handle::FreeformFalloff`**<br/>最长边外侧法向 $M_{\text{edge}} + F_{\text{world}}\hat{n}^{\text{out}}$ 处的 `7×7 px` 青蓝菱形／方柄 | 选中合法 `Freeform` 光源（无需进顶点编辑子模式即可直调衰减！） | 沿该边外法向拖拽实时更新 `freeform_falloff_distance = clamp(proj_dist / scale_xy, 0.0, 1024.0)`，光标旁跟随显示 `Falloff: 1.00`，松手合并为 **`1` 笔**事务。 |

### 3.3 多工具接管（Takeover）与中途取消（Cancel）完整状态机

将 `lighting_gizmo.polygon` 升级为 `Option<(Entity, PolyEditTarget)>`（`enum PolyEditTarget { FreeformLight, ShadowCaster }`），彻底消除同实体共存 `Light2D(Freeform)` 与 `ShadowCaster2D(Polygon)` 时的编辑冲突：

```mermaid
stateDiagram-v2
    [*] --> IdleSelected : 选中 Freeform Light2D 实体
    IdleSelected --> EditingPoly : 点击 Btn_Light2dEditFreeform (自动接管并退出同/跨实体 ShadowCaster 多边形模式)
    EditingPoly --> DraggingHandle : LMB 按中 Vertex / Falloff 手柄 (记录 before = Light2D 快照, 抢占标准 W/E/R Gizmo)
    IdleSelected --> DraggingHandle : LMB 直接按中 Falloff 手柄
    DraggingHandle --> DraggingHandle : CursorMoved (实时写 World 预览 + 重算 LightMap2D, 0 笔事务)
    DraggingHandle --> EditingPoly : LMB Released 且 after != before (先还原 before 再 commit 1 笔 UpdateLight2D, undo + 1)
    DraggingHandle --> EditingPoly : Esc / 窗口失焦 / 进入 Play / 切选 (还原 before + tick_edit_only, undo + 0, scene_dirty 不变)
    EditingPoly --> IdleSelected : 未拖拽时按 Esc / 点击完成钮 / 按 W,E,R,T 切换主变换工具 (保留实体选中)
    EditingPoly --> [*] : 切换选中实体 / 切换 Light2DKind 为 Global 或 Point
```

- **删除键防误删实体守卫**：在 `FocusPanel::Scene | FocusPanel::Inspector` 且 `PolyEditTarget::FreeformLight` 激活时，按 `Delete / Backspace` 由 `lighting_2d_gizmos::delete_vertex` 优先拦截——若已选中某顶点且 `N > 3` 则仅删该顶点（`1` 笔 Undo）；若 `N == 3` 或未选具体顶点则消费按键并提示，**绝不穿透误删整个光源实体**！

---

## 4. 非法轮廓冲突边定位与有效形状恢复机制

当手写 RON、脚本写入或画布拖拽触发 [light-2d-freeform.md](light-2d-freeform.md) §2.2 / §4.1 的几何非法条件时，运行时立即安全跳过该光源发光（输出单次去重告警，绝不崩溃或污染同场景其余光源；若为全场景唯一光源则自动走零激活光源直通保原画可见），同时编辑器提供**精准冲突定位＋一键恢复有效形状**：

```text
[Scene 2D 冲突边定位 · InvalidBowtieFreeform 自交蝴蝶结]     [Inspector 红色诊断与一键恢复卡]
    #3 (-1,1) ■               ■ #1 (1,1)                  ┌─ ✕ Invalid Freeform Polygon ───────────────────┐
               \   Edge #0   /                            │ Self-intersecting contour: Edge #0 (#0→#1)     │
                \     ✕     / <-- CIRCLE_X 红叉定位交点    │ crosses Edge #2 (#2→#3). Light output muted.   │
                 \  #0×#2  /                              │ [ ↺ Revert Last Valid ] [ ✂ Untangle Crossing ]│
                  \       /                               │ [ ⛙ Merge Short Edges ] [ □ Reset Unit Box    ]│
    #0 (-1,-1) ■───\─────/───■ #2 (1,-1)                  └────────────────────────────────────────────────┘
         (正常边 #1,#3 暗琥珀虚线; 冲突边 #0,#2 2.5px 绯红亮线!)   * 顶点列表中 #0,#1,#2,#3 行同步描红框自动滚入视口!
```

### 4.1 五类非法轮廓精确视觉定位与一键恢复全表

编辑器在 `lighting_gizmo` 会话态按实体维护最近一次通过 `polygon_world` 校验的顶点快照 `last_valid_freeform: HashMap<Entity, Vec<[f32; 2]>>`（组件首次读取或每次合法提交后更新），支撑任意复杂凹多边形误操作后的无损回退：

| 诊断错误码 | Scene 2D 画布定位表现 | Inspector 列表定位表现 | 一键恢复有效形状按钮（均提交 **`1` 笔** `UpdateLight2D` 事务） |
| :--- | :--- | :--- | :--- |
| **1. 边自交或 `180°` 折返**<br/>`IntersectingEdges { first, second }` | 非冲突边降为 `1.5 px` 暗琥珀虚线；**精确将冲突边 `e_{first}` 与 `e_{second}` 加粗为 `2.5 px` 绯红亮线 `pk::ERR`（`#F04D58`）**，在几何交点（或折返尖点）绘制 `14×14 px` `ic::CIRCLE_X` 图标与悬浮胶囊 `✕ Edge #first × #second` | 自动将 `List_Light2dFreeformVerts` 滚动至 `#first`，并将构成两条冲突边的顶点行（`#first`, `#(first+1)%N`, `#second`, `#(second+1)%N`）描红框 | • **`Btn_FreeformRevertValid`（`[↺ Revert Last Valid]`）**：存在会话合法快照时启用，一键恢复最近合法多边形；<br/>• **`Btn_FreeformUntangle`（`[✂ Untangle Crossing]`）**：对区间 `(first+1 ..= second)` 执行 2-opt 逆序解结（如将蝴蝶结 `[(-1,-1),(1,1),(1,-1),(-1,1)]` 一键解开为合法矩形），仅当解结后 `polygon_world` 校验为 `Ok` 时亮起可点；<br/>• **`Btn_FreeformResetBox`（`[□ Reset Unit Box]`）**：保底重置为 `1×1` 正方形。 |
| **2. 顶点数越界**<br/>`VertexCount(len)`（`< 3` 或 `> 64`，含去重后 `< 3`） | 原始顶点按序连 `1.5 px` 红色虚线折线 | 顶部计数标红 `Vertices: <len> / 64 (Out of range 3..64)` | • `len > 64`：提供 **`Btn_FreeformTrim64`（`[Trim to 64 Vertices]`）**；<br/>• `len < 3`：提供 `[↺ Revert Last Valid]` 与 `[□ Reset Unit Box]`。 |
| **3. 共线／零面积退化**<br/>`Degenerate`（$|2A| \le 2\times 10^{-6}$） | 共线退化线段绘为 `2.0 px` 红色虚线，标注 `✕ Zero Area` | 诊断卡提示共线或微短边合并后坍缩 | 提供 **`Btn_FreeformMerge`（`[Merge Duplicate Points]`）**、`[↺ Revert Last Valid]` 与 `[□ Reset Unit Box]`。 |
| **4. 非有限坐标／非法衰减**<br/>`NonFiniteVertex(idx)` / `FreeformFalloff` | 跳过世界投影避免 `NaN` 污染画布 | 自动滚动高亮第 `#idx` 行（或衰减框）描红框 | 提供 **`Btn_Light2dRepair`（`[Sanitize Parameters]`）**，将非有限顶点置 `0.0`、衰减夹回合法闭区间。 |
| **5. 3D 倾斜或零缩放**<br/>`InvalidTransform` | 原点显示琥珀／红色倾斜警示标 `⚠ Tilted 3D Rotation / Zero Scale` | 提示局部 XY 平面偏离世界 XY 平面或缩放含 `0` | 提供 **`Btn_FreeformFlatten`（`[Flatten Rotation to Z-Only]`）** 与 **`Btn_FreeformFixScale`（`[Restore Non-Zero XY Scale]`）**（单笔 `Transform` 事务修复，当帧恢复发光）。 |

---

## 5. 双端可复现验收走查清单（`FL-01 ~ FL-10`，映射双夹具像素真值）

> [!IMPORTANT]
> 所有验证工程副本、离屏抓图与日志统一输出至 `tmp/docs-artifacts/testing-batches/light-2d-freeform/`，严禁向 `docs/` 写入任何截图或 JSON，验证后按清理铁律回收临时文件。

### 5.1 编辑器交互、冲突恢复与双夹具像素走查全表（`640 × 360` sRGB，容差 `±2`）

| 走查编号 | 前置场景／夹具 | 可复现操作步骤 | 预期界面反馈与双端像素／状态必过判据 |
| :--- | :--- | :--- | :--- |
| **`FL-01`**<br/>创建、无损切型与混音台联动 | 新建 2D 场景（含 `Gameplay` `Lit` 白底精灵） | 1. 执行 `GameObject > Light > Freeform Light 2D`。<br/>2. 编辑为 5 顶点后切换 `Light Type` 为 `Point -> Global -> Freeform`。<br/>3. 检查 Hierarchy 微章与 `Lighting > 2D Lights` 面板。 | • 创建生成 `1×1` 正方形自由光（`undo + 1`），Hierarchy 显翠青 `2D Freeform` 微章。<br/>• 往返切换 `Light Type` 后 5 个自定义顶点与 `Falloff Distance` **100% 原样保留**。 |
| **`FL-02`**<br/>画布增删移顶点、接管与 `Esc` 取消 | `ConcaveAndMirror.mscene.ron` | 1. 选中 `ConcaveLeft_CCW`，点击边中点 `[+]` 插第 7 点并拖动，松手后按 `Ctrl+Z`。<br/>2. 拖动 `#2` 顶点途中按 **`Esc`**；非拖拽态按 `Esc` 退出多边形子模式，验证 `Delete` 防误删。 | • 插点与拖拽松手各计 **`1` 笔** `UpdateLight2D` Undo；满 `64` 点隐藏 `[+]`，剩 `3` 点禁删且按 `Delete` 不误删光源实体。<br/>• 拖拽途中按 `Esc` 立即还原按下前坐标与光强，`undo + 0`、`scene_dirty` 不变。 |
| **`FL-03`**<br/>凹多边形 SDF 防过亮与 CW+镜像等价 | `ConcaveAndMirror.mscene.ron`（`640×360`，相机 `(0,0,10), ortho=4.5`） | 1. 在 Scene 2D 检视左 `ConcaveLeft_CCW`（绿, CCW）与右 `ConcaveRight_CW_Mirrored`（蓝, CW + `scale.x=-1`）外扩等距虚线。<br/>2. 双端抓取 `640×360` 核对 7 个固定采样点。 | • Inspector 对右光显示 `Authored: CW → Auto-CCW · Mirrored ✓`；Scene 2D 凸角绘圆弧、凹内湾单次裁剪。<br/>• 像素真值：`P1(120,160)=(0,255,0)`、`P2(180,220)=(0,255,0)`、**凹内湾 `P3(160,180)=(0,188,0)`（绝非双倍过亮 `255`）**、`P4(232,184)=(0,188,0)`、`P5(200,140)=(0,0,0)`、镜像 `P6(520,160)=(0,0,255)`、**镜像凹湾 `P7(480,180)=(0,0,188)`**。 |
| **`FL-04`**<br/>外扩衰减手柄与 `0.0` 硬边切换 | `ConcaveAndMirror.mscene.ron` | 1. 在 Scene 2D 拖拽 `Handle::FreeformFalloff` 至 `0.00`。<br/>2. 检查外扩虚线与 Inspector 提示后按 `Ctrl+Z` 恢复 `1.00`。 | • `0.00` 时外扩虚线收拢消失，Inspector 显 `Hard-Edge Mode` 并置灰 `Falloff Exponent`，凹湾点 `(160,180)` 变为 `(0,0,0)`；`Ctrl+Z` 单步恢复 `(0,188,0)`。 |
| **`FL-05`**<br/>冲突边精准定位与一键恢复有效形状 | `CoexistMixedLights.mscene.ron`（选中 `InvalidBowtieFreeform`） | 1. 检视自交蝴蝶结 `[(-1,-1),(1,1),(1,-1),(-1,1)]`（黄光 `intensity=5.0`）。<br/>2. 点击 `[✂ Untangle Crossing]`（或拖拽交叉后点 `[↺ Revert Last Valid]`），再按 `Ctrl+Z` 复原夹具态。 | • 初态：Hierarchy 标 `! Freeform`，Scene 2D 精确高亮红边 `Edge #0 × Edge #2` 与交点 `✕`，Inspector 滚至并标红冲突行，中心 **`M4_BowtieSafe(540,260)` 严格保持环境灰 `(89,89,89)`（零黄光泄漏）**。<br/>• 点击 `[✂ Untangle Crossing]` 单步解结为合法矩形并立即点亮黄色光区；`Ctrl+Z` 单步退回安全回退态。 |
| **`FL-06`**<br/>多光源叠加、硬阴影共存与光层／Canvas 隔离 | `CoexistMixedLights.mscene.ron`（`640×360`） | 双端运行 `CoexistMixedLights` 并开启 `Frame Debugger (Ctrl+8)` 检视 `lightmap_2d` Pass 与 7 个采样点。 | • `Frame Debugger` 同一切片按 `Clear(Global) -> Point(ShadowStencil+Accum) -> Freeform(Accum)` 顺序提交，不破坏点光硬阴影。<br/>• 像素真值：三光叠加 **`M1(200,180)=(243,218,89)`**、点光本影内自由光 **`M2(320,180)=(89,218,89)`**、环境区 `M3(440,180)=(89,89,89)`、层隔离 `M5(300,52)=(89,89,89)`、未命中层 `M6(560,52)=(0,0,0)`、**Canvas 恒 Unlit `M7(24,24)=(0,255,255)`**。 |
| **`FL-07`**<br/>单非法光源零激活直通保护 | 仅含 1 盏 `Freeform` 的新建场景 | 将该唯一光源顶点拖成蝴蝶结自交，观察 Scene 与 Game 视口。 | • 因有效激活光源数降为 `0`，自动切回 **Zero-Light Passthrough（100% 原画可见）**，绝不将编辑视口锁死为全黑；拖回合法形状立即恢复光照管线。 |
| **`FL-08`**<br/>`Play / Pause / Step / Stop` 与保存重开 | `ConcaveAndMirror.mscene.ron` | 1. 编辑态改 1 点保留 `scene_dirty=true` -> 进 `Play` 动态改顶点与强度 -> 点 `Stop`。<br/>2. 显式保存重开核对 `.meta` GUID。 | • `Stop` 后 100% 恢复进入 `Play` 前的顶点数组、选中项、Undo 栈与 `scene_dirty == true`；保存重开保留原 `.meta` GUID 且像素零误差。 |
| **`FL-09`**<br/>`200 px` 极窄栏与 `880 × 640` 窗口 | `ConcaveAndMirror.mscene.ron` | 将窗口缩至 `880 × 640` 且 Inspector 压至 `200 px`，展开 6 顶点表与冲突恢复卡。 | • 预设折为 `2×2`，顶点行拆为上下双层（`X/Y` 框净宽 `>= 78 px`），排序层折叠为下拉框，全控件 `overflow_x == 0 px`、零文字重叠。 |
| **`FL-10`**<br/>既有 2D 光照 9 变体与历史归档零回归 | `assets/lighting-2d-mvp/` 及历史 `MSCENE` 样本 | 运行 `python scripts/verify-lighting-2d.py`、`python scripts/check-arch.py` 与 `npm run check:asset-meta`。 | • 非 `Freeform` 光源保存省略新字段，既有 9 个光照变体逐像素零回归，架构与侧车门禁 `100%` 通过。 |
