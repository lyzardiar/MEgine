# 2D 样条精灵形状（SpriteShape2D）创建、Scene 控制点与资源绑定 UE 规范

- **文档路径**：`docs/designs/sprite-shape-2d-ue.md`
- **关联任务**：`task_750b81e5`（前置界面 UE 设计与实现后界面走查基准）
- **上游系统规格**：[sprite-shape-2d.md](sprite-shape-2d.md)（`task_8cf6737a`，提交基线 `d943056`）
- **关联界面基线**：[sprite-atlas-pixel-perfect-ue.md](sprite-atlas-pixel-perfect-ue.md) · [light-2d-freeform-ue.md](light-2d-freeform-ue.md) · [lighting-2d-ue.md](lighting-2d-ue.md) · [asset-reference-inspector-ue.md](asset-reference-inspector-ue.md) · [prefab-instance-overrides-ue.md](prefab-instance-overrides-ue.md)
- **源码衔接锚点**：[canvas_menus.rs](../../crates/me-editor/src/canvas_menus.rs) · [inspector_2d.rs](../../crates/me-editor/src/inspector_2d.rs) · [lighting_2d_gizmos.rs](../../crates/me-editor/src/lighting_2d_gizmos.rs) · [lighting_2d_input.rs](../../crates/me-editor/src/lighting_2d_input.rs) · [sprite_pass.rs](../../crates/me-render/src/sprite_pass.rs) · [check-arch.py](../../scripts/check-arch.py) · [check-frost-asset-meta.py](../../scripts/check-frost-asset-meta.py)
- **写作准则**：ASD-STE100（主动语态、单句单一规则、受控术语唯一、零歧义）

---

## 0. 模块切分、视觉令牌与双视口隔离铁律

### 0.1 架构预算与高水位文件零净增门禁

所有新增与修改源码必须通过 `python scripts/check-arch.py` 校验（退出码 `0`，新增软上限告警 `0`）。高水位文件 `controls.rs`（`999` 行）、`scene_ops.rs`（`803` 行）、`transaction.rs`（`803` 行）、`panels.rs`（`623` 行）与 `state.rs`（`639` 行）**严禁净增业务代码行**（`controls.rs` 保持 **`0` 行净增**，统一接入既有 2D 视口输入分派钩子）。编辑器侧职责按表 0-1 拆分：

| 模块路径 | 行数预算 | 核心职责边界 |
| :--- | :---: | :--- |
| `crates/me-editor/src/inspector_sprite_shape_2d.rs`（新增） | `<= 380` 行 | 构建 `Fold_SpriteShape2D` 四分区面板（`Spline & Control Point`、`Fill`、`Edge`、`Sorting & Lighting`）、双通道精灵拾取／拖放／重绑、非法轮廓诊断卡及 `200 px` 极窄栏折行布局。 |
| `crates/me-editor/src/sprite_shape_gizmo.rs`（新增） | `<= 420` 行 | 在 `Scene · 2D`（`view_id = 0`）绘制样条轮廓线、`q_0` 闭合双环标、P1/P2/P3 三级手柄、`#F04D58` 红虚线冲突段与交点 `CIRCLE_X`，处理切线耦合拖拽、De Casteljau 中点无变形分割、`3` 点禁删守卫与单事务合并。 |
| `crates/me-editor/src/headless_sprite_shape_2d.rs`（新增） | `<= 360` 行 | 承载 `--nographics --verify-sprite-shape-2d <sandbox_dir>`，执行 `SS3-01..SS3-10` 编辑器交互自检、窄栏盒模型断言及 `pad=2 -> pad=8` 图集重烘焙零重建对拍。 |
| `canvas_menus.rs` / `inspector_2d.rs` / `viewport_tabs.rs` | 各 `<= 580` 行 | 各仅执行 `1` 至 `3` 行薄委托接入菜单、Inspector 渲染与 `Scene · 2D` Gizmo 叠层。 |

### 0.2 控件与 Scene 2D 样条手柄视觉令牌表

| 视觉元素 | 色彩令牌／精确色值 | 几何与形态约束 |
| :--- | :--- | :--- |
| **组件图标与 Hierarchy 微章** | 正常：`ic::SHAPES` + `pk::IC_IMAGE`（`#4FC1A6`），微章 `"Shape"`<br/>自交／退化／断链：`pk::ERR`（`#F04D58`），微章 `"!Shape"` | Hierarchy 行尾胶囊高 `15.0 px`，`FontKind::Mono` `10.0 px`。 |
| **Scene 合法样条中心线** | 青蓝实线 `[0.13, 0.74, 0.91, 0.85]`（`#22BCE8D9`） | 沿采样折线环 $(q_0 \dots q_{M-1})$ 绘制 `1.5 px` 实线，`corner_radius: 0.0`。 |
| **P2 控制点锚点手柄** | 未选中：`#22BCE8` 填充 + `#FFFFFF` `1 px` 描边<br/>当前选中 `selected_point`：品红 `pk::PINK`（`#F0507A`）<br/>首点 $i = 0$（闭合／UV 接缝起点）：外围叠加 `12×12 px` 青／品红双环标记 | 方形锚点视觉尺寸 `8.0 × 8.0 px`（`corner_radius: 0.0`），屏幕命中半径 **`6.5 px`**。 |
| **P1 切线手柄与连杆** | • `Continuous`（$G^1$ 共线）：亮天蓝 `#5AA9FF`<br/>• `Broken`（独立尖角）：琥珀金 `#F5A623`<br/>• 切线连杆：`1.0 px` 半透明同色细线连接 $C_i \to C_i + T$ | 仅对当前选中且 `mode != Linear` 的控制点渲染；手柄尺寸 `7.0 × 7.0 px`（屏幕命中半径 **`6.0 px`**，高于 P2 锚点防重叠锁死）。 |
| **P3 闭合段参数中点 `[+]`** | 悬停前微弱青点 `5×5 px`；悬停距点 `<= 6.0 px` 浮现 `12×12 px` 亮蓝 `[+]` 胶囊 | 位于每条控制段 $B_{\text{seg}}(0.5)$（$N < 64$ 时激活，$N == 64$ 时隐藏），命中半径 **`6.0 px`**。 |
| **自交／退化非法轮廓警示** | 绯红 `pk::ERR`（`#F04D58`）`2.5 px` 虚线 + 交点 `14×14 px` `ic::CIRCLE_X` | 精确高亮 `first_segment` 与 `second_segment`（非冲突段降为暗灰青虚线），交点附胶囊 `"✕ Seg #a × #b"`。 |
| **断链精灵占位渲染** | `MISSING_SPRITE`（`8×8` 洋红 `#FF00FF`／纯黑棋盘格，强制 `Unlit`） | 按通道独立生效（Fill 断链不牵连正常 Edge，反之亦然），同时槽位描红框 `pk::ERR`。 |
| **Prefab 18 键覆盖竖条** | 左侧 `2.0 px` 宽 `pk::IC_CANVAS`（`#38BDF8`）直角竖条 | 独立标识 `"sprite_shape_2d.control_points"`、`"fill_sprite"`、`"edge_sprite"` 及 15 个标量字段。 |

### 0.3 自绘 UI 与双视口纯净三条强制铁律

1. **装饰子节点 `"::"` 命中冒泡铁律**：所有分段模式钮、控点切换钮、精灵拾取槽、预设钮与错误修复钮内部的图标及文本节点 ID 必须包含 `"::"`（如 `"Seg_ShapeMode_Cont::lbl"`、`"ShapeFillSpritePickBtn::lbl"`）。
2. **细线与方形手柄 `corner_radius: 0.0` 铁律**：所有 `8×8 px` 控制点手柄、`7×7 px` 切线手柄、`1.0..2.5 px` 样条／切线连杆／红虚线段及 Prefab `2 px` 覆盖条必须显式设置 `corner_radius: 0.0`。
3. **`Game` 视口与 `me-player` 绝对纯净铁律**：样条中心线、控制点／切线／中点手柄及 `#F04D58` 自交红虚线仅在 `Scene` 视口（`view_id = 0` 且 `state.show_gizmos == true && !state.is_playing`）绘制，**严禁写入 `Game` 视口（`view_id = 2`）离屏目标或 `me-player` 画面**，确保双端像素差满足 `MAE_RGB <= 0.50, MaxChannelDiff <= 2`。

---

## 1. 创建与挂载入口、拖放绑定及前置拦截规范

| 入口路径 | 菜单文案 | 固定 Action ID | 前置守卫、默认初始化与单笔撤销契约 |
| :--- | :--- | :--- | :--- |
| `GameObject > 2D Object > Sprite Shape`<br/>`Hierarchy + / 右键 > 2D Object > Sprite Shape`<br/>`Scene 2D 右键 > Create Here > 2D Object > Sprite Shape` | `Sprite Shape` | `CreateSpriteShapeBtn` | • `state.is_playing == true` 时置灰并提示 `"Read-only while playing"`。<br/>• 提交唯一 **`1` 笔** `SceneOp::SpawnSpriteShape2D` 事务（标签 `"Create Sprite Shape"`）：生成实体 `"Sprite Shape"`（右键 Scene 2D 取点击世界 XY，否则取视图中心或原点），挂载 `SpriteShape2D::default()`（逆时针 `2×2` 四点正方形 `[[-1,-1], [1,-1], [1,1], [-1,1]]`，`fill_enabled = true` 白纯色，`edge_enabled = true`）。<br/>• 创建后自动选中新实体，置 `selected_point = Some(0)`、`scene_is_2d = true`、`show_gizmos = true`。按 `1` 次 `Ctrl+Z` 原子移除实体。 |
| `Component > Rendering 2D > Sprite Shape 2D`<br/>`+ Add Component > Rendering 2D > Sprite Shape 2D` | `Sprite Shape 2D` | `Add2D_SpriteShape2D` | • 未选中实体、已锁定或 `is_playing` 时置灰。<br/>• **防重拦截**：已挂载 `SpriteShape2D` 时置灰并提示 `"Already added"`。<br/>• **Canvas 互斥拦截**：目标实体含有 `RectTransform`（或 `UiCanvas`）时**强制置灰禁用**，提示 `"UI RectTransform uses Canvas"`。<br/>• 点击提交 **`1` 笔** `SceneOp::AddSpriteShape2D` 事务，自动展开 `Fold_SpriteShape2D` 并选中 `selected_point = Some(0)`。 |
| Project 面板拖放 `.png/.jpg/.webp` 精灵或展开子切片 `#slice_id` | 拖入 `Fill Sprite` 槽或 `Edge Sprite` 槽 | `DropSpriteToShapeFill`<br/>`DropSpriteToShapeEdge` | • 悬停合法精灵／子切片时槽位描绿框 `pk::OK`；非图片资产描红框 `pk::ERR` 拒收。<br/>• 释放时写入对应通道 `(Some(meta.guid), rel_path, slice_id)` 并提交 **`1` 笔** `UpdateSpriteShape2D` 事务（`Ctrl+Z` 单步还原原绑定）。 |

---

## 2. Inspector 四分区正常与 `200 px` 窄窗布局及资源重绑规范

### 2.1 正常宽栏（`iw >= 230 px`）与 `200 px` 极窄栏双态布局图例

`Fold_SpriteShape2D` 采用左侧带 `enabled` 勾选框（`Chk_SpriteShapeEnabled`）、右侧带 `[⋮]` 菜单（`CompMenu_SpriteShape2D`：`Reset` / `Copy` / `Paste` / `Remove Component`）的折叠头，内部按四大功能区组织：

```text
【正常宽栏（iw >= 260 px）· 选中 ConcaveArchIsland (#6 Broken 控点）】
▾ [✓] ⬠ Sprite Shape 2D (Fold_SpriteShape2D)                            ⋮
  ── 1. Spline & Control Point ─────────────────────────────────────────
  [ ● Editing Spline in Scene 2D (Esc to exit) ]   (Btn_SpriteShapeEditSpline)
  Presets          [ □ Square ] [ ⬡ Octagon ] [ ◠ Arch ]
  Contour          9 / 64 pts · CCW (Seam q0=#0) · 30 / 512 verts
  Detail Tol       [━━━━●━━━━━━━━━━━━━━━] [ 0.010 ] (Slider/Input_ShapeDetailTol)
  Selected Point   [‹] [ Point #6 / 9 ▾ ] [›]  [+ Mid] [× Del]
    Position       [ X  -1.50     ] [ Y   1.50    ] (Input_ShapePtPosX/Y)
    Tangent Mode   [ Linear | Continuous | ● Broken ] (Seg_ShapeMode_*)
    Left Tangent   [ X   0.00     ] [ Y   0.00    ] (Input_ShapeLeftTanX/Y)
    Right Tangent  [ X   0.00     ] [ Y   2.00    ] (Input_ShapeRightTanX/Y)
    Edge Scale     [━━━━━━●━━━━━━━━━━━━━] [ 1.00  ] (Slider/Input_ShapePtEdgeScale)
  ── 2. Fill (Interior Grid Tiling) ────────────────────────────────────
  [✓] Fill Enabled                                  (Chk_ShapeFillEnabled)
  Fill Sprite      [ 🖼 TerrainFill.png         ▾ ] [⌖] [✕] (ShapeFillSpritePickBtn)
  Fill Color       [ ■ rgba(255, 255, 255, 255)   ] (OpenColor_ShapeFill)
  Fill PPU Scale   [ 1.00                         ] (Input_ShapeFillPpuScale)
  Fill UV Offset   [ U   0.00     ] [ V   0.00    ] (Input_ShapeFillUvOffX/Y)
  ── 3. Edge (Closed Contour Strip) ────────────────────────────────────
  [✓] Edge Enabled                                  (Chk_ShapeEdgeEnabled)
  Edge Sprite      [ 🖼 GrassEdge.png           ▾ ] [⌖] [✕] (ShapeEdgeSpritePickBtn)
  Edge Color       [ ■ rgba(255, 255, 255, 255)   ] (OpenColor_ShapeEdge)
  Edge Width       [━━━━●━━━━━━━━━━━━━━━] [ 0.60  ] (Slider/Input_ShapeEdgeWidth)
  Edge Offset      [━━━━━━━━━━●━━━━━━━━━] [ 0.00  ] [-1 In] [0 Mid] [+1 Out]
  Edge UV Mode     [ Seamless Stretch (13×)     ▾ ] (Pick_ShapeEdgeUvMode)
  Miter Limit      [━━━━━●━━━━━━━━━━━━━━] [ 2.00  ] (Slider/Input_ShapeMiterLimit)
  ── 4. Sorting & Lighting ─────────────────────────────────────────────
  Sorting Layer    [ Default                    ▾ ] (ShapeSortingLayerPickBtn)
  Order in Layer   [ 0                     ] [−] [+] (Input_ShapeOrderInLayer)
  2D Lighting      [ Lit                        ▾ ] (Pick_ShapeLightMode)

【极限窄栏（200 <= iw < 230 px，如 880×640 下 200 px Inspector，净内宽 184..188 px）】
▾ [✓] ⬠ Sprite Shape 2D                 ⋮
  [ ● Edit Spline (Esc) ]
  [ □ Square ]     [ ⬡ Octagon ]
  9/64 pts · CCW · 30/512 verts
  Detail Tol            [ 0.010 ]
  [━━━━●━━━━━━━━━━━━━━━━━━━━━━━]
  [‹] [ Pt #6/9 ▾ ] [›] [+][×]
  Position X            [ -1.50 ]   <-- 双分量自动折为上下双子行，零截断!
  Position Y            [  1.50 ]
  [ Linear | Cont. | ● Broken ]     <-- 紧凑三段总宽 174 px <= 188 px!
  Left Tan X            [  0.00 ]
  Left Tan Y            [  0.00 ]
  Right Tan X           [  0.00 ]
  Right Tan Y           [  2.00 ]
  Edge Scale            [  1.00 ]
  [━━━━━━●━━━━━━━━━━━━━━━━━━━━━]
  ── Fill ──────────────────────
  [✓] Fill Enabled       [⌖] [✕]
  [ 🖼 TerrainFill.png        ▾ ]
  Fill Color        [ ■ #FFFFFF ]
  Fill PPU Scale        [  1.00 ]
  Fill UV Offset U      [  0.00 ]
  Fill UV Offset V      [  0.00 ]
  ── Edge ──────────────────────
  [✓] Edge Enabled       [⌖] [✕]
  [ 🖼 GrassEdge.png          ▾ ]
  Edge Color        [ ■ #FFFFFF ]
  Edge Width            [  0.60 ]
  [━━━━●━━━━━━━━━━━━━━━━━━━━━━━]
  Edge Offset           [  0.00 ]
  [━━━━━━━━●━━━━━━━━━━━━━━━━━━━]
  [-1 In]    [0 Mid]    [+1 Out]
  Edge UV Mode
  [ Seamless Stretch          ▾ ]
  Miter Limit           [  2.00 ]
  [━━━━━●━━━━━━━━━━━━━━━━━━━━━━]
  ── Sorting & Lighting ────────
  Sorting Layer
  [ Default                   ▾ ]
  Order in Layer  [   0 ] [−][+]
  2D Lighting     [ Lit       ▾ ]
```

- **极窄栏硬几何约束**：当面板内宽 `< 230 px`（最低至 `200 px` 外宽、`184..188 px` 内净宽）时，所有 `[X, Y]` / `[U, V]` 双分量行自动拆为上下独立两行（每数值框宽 `>= 68 px`），滑条折至标题＋数值框下一整行，`[ Linear | Cont. | Broken ]` 紧凑总宽固定 `174 px <= 188 px`，所有可交互按钮热区 `width >= 20 px, height >= 20 px`，横向溢出恒为 `0 px`。

### 2.2 双通道资源绑定、断链保护与重绑恢复矩阵

| 通道与状态 | 槽位视觉展示 | 视口渲染与 `Player` 行为 | 保存保护与重绑恢复流程（各记 `1` 笔事务） |
| :--- | :--- | :--- | :--- |
| **1. `Fill Sprite` 未赋图（默认空）** | 显示 `"None (Solid Color)"`，`[⌖]` 与 `[✕]` 置灰 | 零告警；按 `Fill Color` 渲染 $M - 2$ 个纯色基底三角形。 | 点击 `ShapeFillSpritePickBtn` 打开精灵／子切片拾取浮层（支持搜索与翻页）或从 Project 拖入即可绑定。 |
| **2. `Edge Sprite` 未赋图（默认空）** | 显示 `"None (No Edge Strip)"`，`[⌖]` 与 `[✕]` 置灰 | 零告警；静默跳过铺边三角形，仅绘制内部填充（便于先白模调地形轮廓）。 | 点击 `ShapeEdgeSpritePickBtn` 或拖入横向铺边精灵（如 `GrassEdge.png`）即刻生成闭合条带；点击 `[✕]`（`ShapeEdgeClearBtn`）一键清空回无铺边态。 |
| **3. 正常绑定散图或图集切片** | 显示 `<filename>` 或 `<filename> / <slice> #<id>`；若命中图集附加青标 `Atlas`（缺 `.mcook` 页时显示琥珀 `SourceFallback`） | 按网格凸裁剪（Fill）或 `SeamlessStretch / ContinuousArcLength`（Edge）精确绘制。图集 `pad=2 -> pad=8` 重烘焙刷新时第 1 级局部网格缓存 **100% 命中（`0` 次重剖分）**。 | 点击 `[⌖]` 在 Project 高亮定位源资产；点击槽位可跨精灵或同图跨切片切换重绑。 |
| **4. 源文件缺失、`.meta` 冲突或 `slice_id` 失效** | 槽位描红框 `pk::ERR`（`#F04D58`），显示 `✖ Missing (<filename>)` 或 `✖ Missing Slice #<id>`，下方展开 `ShapeBrokenSpriteCard` | • **Editor**：单通道独立替换为 `MISSING_SPRITE` 洋红黑棋盘格（强制 `Unlit`），**另一正常通道照常渲染不受牵连**，Console 按槽去重报 `1` 次告警。<br/>• **Player**：启动预检 `Presentation::new` 直接报错阻断退出（防线上包带洋红贴图运行）。 | • **铁律**：执行 `Ctrl+S` 保存场景时，未处于 `Resolved` 的槽位 **100% 字节级原样保留 `(guid, path, slice_id)`**，严禁静默将失效 `slice_id` 归零！<br/>• **重绑恢复**：① 点击卡片内 **`[Rebind Sprite…]`** 选择新有效精灵／合法切片（`1` 笔事务，当帧消除棋盘格）；② 或点击 `[Clear]` 退回纯色／无边；③ 或外部拷回缺失文件／修复 `.meta` 切片，热重导入当帧自动恢复原画面。 |

### 2.3 核心数值字段边界与切线模式面板联动

1. **参数硬钳制**：面板输入框对有限超界值提交时夹取至合法闭区间：`Detail Tolerance ∈ [0.001, 0.500]`、`Edge Scale ∈ [0.10, 8.00]`、`Fill PPU Scale ∈ [0.05, 64.00]`、`Edge Width ∈ [0.001, 64.00]`、`Edge Offset ∈ [-1.00, +1.00]`、`Miter Limit ∈ [1.00, 8.00]`；输入非数字／`NaN` 描红框 `pk::ERR` 拦截，按 `Esc` 回退原值且 `0` 事务。
2. **切线模式往返无损保留**：
   - 将控制点从 `Continuous` 或 `Broken` 切为 `Linear` 时，Inspector 隐藏 `Left / Right Tangent` 输入行，**但保留 `SplineControlPoint2D.{left_tangent, right_tangent}` 原存储数值不归零**（求值器在 `Linear` 下按零向量计算直线弦），再次切回 `Broken` 或 `Continuous` 时原切线立即恢复！
   - 从初始全零切线的 `Linear` 首次切入 `Continuous` 或 `Broken` 时，自动按前后邻点弦向初始化 $\mp \frac{1}{3}$ 邻边弦长的平滑切线（单笔事务，`Ctrl+Z` 一步还原）。
   - 在 `Continuous` 模式下修改 Inspector 的 `Left Tangent`（或 `Right Tangent`）数值并回车时，若新向量模长 $> 10^{-5}$，自动将对侧切线方向投影为严格反向共线 $-\|\mathbf{T}_{\text{opp}}\|_2 \cdot \hat{\mathbf{u}}$，保持对侧原有模长不变。

---

## 3. Scene 2D 控制点与切线命中、增删、拖拽及取消规范

### 3.1 防穿透三级手柄命中优先级（`P1 > P2 > P3`）

在 `Scene · 2D`（`!state.is_playing && state.show_gizmos`）选中含 `SpriteShape2D` 的未锁定实体时，左键按下按以下严格顺序裁决命中（命中任意一级即拦截标准 `W/E/R` 实体平移手柄）：

| 优先级 | 手柄类别 | 屏幕命中半径 | 选择、拖拽与耦合行为 |
| :---: | :--- | :---: | :--- |
| **P1（最高）** | 当前选中点 `i_sel` 的激活切线手柄<br/>`LeftTangent(i_sel)` / `RightTangent(i_sel)` | **`6.0 px`** | • 仅当 `control_points[i_sel].mode != Linear` 时参与命中；因优先级高于 P2，即使切线缩短至接近锚点也绝不被锚点吞噬无法拉出。<br/>• **`Continuous` 拖拽**：设按下瞬间快照的对侧切线固有模长为 $L_{\text{opp}} = \|C_{i,\text{before}}.T_{\text{opp}}\|_2$；拖动主动侧至局部偏移 $\Delta$（$\|\Delta\|_2 > 10^{-5}$）时，对侧实时置为 $-L_{\text{opp}} \cdot \Delta / \|\Delta\|_2$（**严格 $180^\circ$ 共线反向且零模长累积漂移**）；拖拽中按住 **`Alt`** 可在同次拖拽内无缝升级为 `Broken` 独立折角！<br/>• **`Broken` 拖拽**：仅更新被拖侧切线向量，对侧纹丝不动。 |
| **P2（次高）** | 控制点锚点<br/>`ControlPoint(i)`（$i \in 0..N$） | **`6.5 px`** | • **单击／按下**：将 `selected_point` 切换为 `Some(i)`（Inspector 同步跳至 `#i` 点属性），记录组件快照 `before`。<br/>• **拖动**：经宿主 `WorldTransform` XY 平面逆矩阵反算局部 `position`（两侧切线为相对偏移向量，随锚点刚体平移保持局部形状）；按住 `Shift` 锁水平／垂直轴，按住 `Ctrl`（或开启 `Snap`）按 `snap_increment` 吸附。<br/>• **`Ctrl + 右键`（或选中后按 `Delete / Backspace`）**：执行删点守卫（见 §3.2）。 |
| **P3（第三）** | 闭合段参数中点插点标<br/>`SegmentMidpoint(seg)`（位于 $B_{\text{seg}}(0.5)$） | **`6.0 px`** | • 仅当 **`N < 64`** 时激活（`N == 64` 时自动隐藏并禁插）。<br/>• **左键点击无变形分割**：① 若段 `seg` 为直线段，在弦中点插入 `mode = Linear`、`edge_scale = 0.5*(s_i + s_j)` 的新点；② 若段 `seg` 为三次贝塞尔段，执行 **De Casteljau $t = 0.5$ 精确二分**——将起点出切缩半为 $\frac{1}{2}T_{\text{out}}(C_i)$，插入 `mode = Continuous` 新控点 $C_{\text{new}}$（`pos = P_mid`, `left = P_{012} - P_mid`, `right = P_{123} - P_mid`, `edge_scale = 0.5*(s_i + s_j)`），并将终点入切缩半为 $\frac{1}{2}T_{\text{in}}(C_j)$。插点前后曲线几何轨迹误差为 **`0.0`**，自动选中新点 `i + 1`，提交 **`1` 笔** `UpdateSpriteShape2D` 事务！ |

### 3.2 增删边界守卫、拖拽取消与单事务撤销闭环

1. **保底 `3` 点禁删与防误删实体守卫**：
   - 当焦点位于 `Scene` 或 `Inspector` 且 `selected_point == Some(idx)`（或开启了 `Edit Spline` 模式）时，按下 **`Delete` 或 `Backspace`** 由 `sprite_shape_gizmo` 优先拦截消费，**严禁穿透触发 `HierDelBtn` 删除整个 `SpriteShape` 实体**！
   - 当 $N \ge 4$ 时：移除第 `idx` 个控制点，将 `selected_point` 更新为 `Some(idx.min(N - 2))`，提交 **`1` 笔** `UpdateSpriteShape2D` 事务（Inspector `[× Del]` 按钮行为完全一致）。
   - 当 **$N \le 3$** 时：Inspector `[× Del]` 按钮置灰禁用；按 `Delete / Backspace` 被拦截消费，组件数据与撤销栈保持 **`0` 变化**，状态栏与面板底部闪现温和提示 `"SpriteShape2D requires at least 3 control points"`。
   - 当 **$N == 64$** 时：Inspector `[+ Mid]` 置灰提示 `"Max 64 control points reached"`，Scene 隐藏全部 P3 `[+]` 中点标。
2. **连续拖拽零入栈预览、中途取消与松手单事务合并**：
   - **拖拽中（`CursorMoved`）**：直接更新 `World` 内 `SpriteShape2D` 组件，同帧驱动填充／铺边网格或 `#F04D58` 自交红虚线实时刷新，`TransactionLog` 新增 **`0` 笔**，`scene_dirty` 暂不改写。
   - **中途取消（`Escape` / 鼠标右键 / `Ctrl+Z` / 窗口失焦 / 点击 `Play`）**：在松开左键前触发任一取消动作，立即将按下瞬间克隆的 `before` 完整写回 `World` 并释放捕获，撤销栈新增 **`0` 笔**，`scene_dirty` 100% 保持拖拽前原状态！
   - **正常释放（`LMB Release`）**：若末态与 `before` 存在实际差异，先将 `World` 复位为 `before`，再提交**唯一 `1` 笔 `SceneOp::UpdateSpriteShape2D`**（滑条拖拽与拾色器拖动采用同一合并机制）；若零改动松手则 `InverseOp::Noop` 零入栈。
   - **跨删除实体撤销重绑**：执行“拖拽修改控点 $\to$ 删除该 `SpriteShape` 实体 $\to$ `Ctrl+Z` 恢复实体 $\to$ 再按 `Ctrl+Z` 回退控点”时，经 `sprite_shape_transaction::rebind_op` 100% 精确命中恢复后的新 `Entity` 句柄，零悬空失效。

---

## 4. 非法轮廓视觉定位与一键自交恢复规范

当轮廓命中 [sprite-shape-2d.md](sprite-shape-2d.md) §2.5 的任一 `SplineShapeError` 时，渲染器当帧安全跳过该实体三角形提交（同场景其余合法实体 100% 正常渲染，Console 按 `(Entity, SplineShapeError)` 去重仅打印 `1` 次 `WARN`），同时编辑器保留全部控制点可交互并在双面板同步给出精准定位与一键恢复：

```text
[Scene 2D 冲突段定位 · SelfIntersectingShape]      [Inspector 顶部红色定位与恢复卡]
    #3 (-1.5,1.5) ■           ■ #1 (1.5,1.5)       ┌─ ✕ Self-Intersecting Spline Contour ────────────┐
                   \  Seg #0 /                     │ Segment #0 (#0→#1) crosses Segment #2 (#2→#3). │
                    \   ✕   / <-- CIRCLE_X 交点标  │ Rendering paused safely; other shapes intact.   │
                     \ 0×2 /                       │ [ ↺ Revert Last Valid ] [ ✂ Untangle Crossing ] │
    #0 (-1.5,-1.5) ■──\───/──■ #2 (1.5,-1.5)       │ [ Select Seg #0 (#0)  ] [ □ Reset 2×2 Square  ] │
      (Seg #0 与 #2 染 2.5px #F04D58 红虚线!)      └─────────────────────────────────────────────────┘
```

编辑器会话按实体缓存最近一次合法轮廓快照 `last_valid_points: HashMap<Entity, Vec<SplineControlPoint2D>>`，针对五类异常提供就地恢复（每个恢复按钮均提交 **`1` 笔**原子事务，支持 `Ctrl+Z` 回退）：

| 错误类型 (`SplineShapeError`) | Scene 2D 定位表现 | Inspector 诊断卡与定位 | 一键恢复动作 |
| :--- | :--- | :--- | :--- |
| **1. 自交／折返／单段自环**<br/>`SelfIntersecting { first_segment, second_segment }` | 冲突段 `first_segment` 与 `second_segment`（单段 8 字自环时两者相等）染为 **`2.5 px` `#F04D58` 红虚线**，首个交点绘 `14×14 px` `ic::CIRCLE_X` 与胶囊 `"✕ Seg #a × #b"`；非冲突段显暗青虚线 | 标出冲突段号及端点索引，提供 `[Select Seg #first]` 一键跳选对应控制点 | • **`[↺ Revert Last Valid]`**（`Btn_ShapeRevertValid`）：回退至最近合法控点快照；<br/>• **`[✂ Untangle Crossing]`**（`Btn_ShapeUntangle`）：当 `first != second` 时对区间 `(first+1 ..= second)` 逆序重排并交换各点 `left_tangent <-> right_tangent`（如将蝴蝶结一键解开为合法矩形）；当 `first == second`（单段切线过长打环）时重置该段两端切线为平滑弦长 `1/3`；预检合法时高亮可点；<br/>• **`[□ Reset 2×2 Square]`**（`Btn_ShapeResetSquare`）。 |
| **2. 零面积／共线退化**<br/>`DegenerateContour` | 整条退化控制折线绘为 `2.0 px` `#F04D58` 红虚线并标 `"✕ Zero Area"`，控制点正常可拖拉 | 提示微短边合并后少于 3 点或 $|A| \le 10^{-6}$ | 拉开任意控制点当帧立即自愈；或点 `[↺ Revert Last Valid]` / `[□ Reset 2×2 Square]`。 |
| **3. 控制点数越界**<br/>`ControlPointCount(n)`（手写 RON `< 3` 或 `> 64`） | 前 `min(n, 64)` 点连 `#F04D58` 红虚线 | 标红点数 `Points: <n> / 64 (Expected 3..64)` | `n > 64` 提供 **`[Trim to 64 Points]`**；`n < 3` 提供 `[□ Reset 2×2 Square]`。 |
| **4. 非有限值或超界参数**<br/>`NonFiniteValue(field)` / `OutOfRangeParameter(field)` | 若锚点含 `NaN` 跳过投影防崩溃，其余高亮异常点 | 自动定位并描红对应字段输入框（文档未改动前不静默覆写原值） | 提供 **`[Sanitize Parameters]`**（`Btn_ShapeSanitizeParams`），将非有限值置默认并将超界参数钳回合法闭区间。 |
| **5. 3D 倾斜旋转或零缩放**<br/>`InvalidTransform` | 实体中心显示琥珀／红色警示胶囊 `"⚠ 3D Tilt / Zero XY Scale"` | 说明 `WorldTransform` 偏离世界 XY 平面或 $J_{xy} == 0$ | 提供 **`[Flatten to 2D XY]`**（清除 X/Y 轴旋转分量）与 **`[Fix Zero Scale]`**（单笔 `Transform` 事务修复，当帧恢复绘制）。 |

---

## 5. 可复现界面与双端像素走查规程（映射 `SS3-01..10` 与 26 探针真值）

以下走查直接绑定上游规格 [sprite-shape-2d.md](sprite-shape-2d.md) §5.1–§5.3 的原创夹具包 `assets/sprite-shape-2d/`（`640 × 360`，正交相机 `(0,0,10), ortho=4.5`，清屏深空蓝 `(18, 24, 38, 255)`，岩石填充 `TerrainFill.png` 深褐 `(92,64,51)`／暖棕 `(140,98,57)`，草土铺边 `GrassEdge.png` 翠绿 `(34,197,94)`／青绿 `(16,185,129)`／金土 `(217,119,6)`）。

### 5.1 七步可复现走查步骤

#### 步骤 1 — 创建入口、互斥拦截、正常与 `200 px` 窄窗布局走查（`SS3-01`）
1. 在新建 2D 场景点击 `GameObject > 2D Object > Sprite Shape`（`CreateSpriteShapeBtn`）：核验单事务生成 `"Sprite Shape"`（`2×2` 四点正方形，#0 点带双环接缝标，白底纯色填充显示），按 `Ctrl+Z` 移除、按 `Ctrl+Y` 恢复。
2. 选中已挂 `SpriteShape2D` 实体核验 `Add2D_SpriteShape2D` 置灰提示 `"Already added"`；选中 Canvas `UI Image`（含 `RectTransform`）核验 `Add2D_SpriteShape2D` 置灰提示 `"UI RectTransform uses Canvas"`。
3. 打开场景 1 `ConcaveCurveAndSeam.mscene.ron` 选中 `ConcaveArchIsland`：对比 `1600×900` 正常宽栏与 `880×640`（`200 px` 极窄 Inspector）布局，核验 `< 230 px` 时双分量坐标／切线拆为上下两行，`[ Linear | Cont. | Broken ]` 宽 `174 px <= 188 px` 完整可点，横向溢出为 `0 px`。

#### 步骤 2 — 控制点／切线三级命中、De Casteljau 无变形插点与 `3` 点禁删走查（`SS3-03 / 04 / 05`）
1. **P1 > P2 切线防穿透与 `Continuous` 零漂移耦合**：选中 `ConcaveArchIsland` 的 `#6` 点，切换为 `Continuous`，确认初始左切（如 `(-0.5, 0.0)`）与右切反向共线；在 Scene 2D 拖动右切手柄至 `(0.6, 0.8)`，核验左切实时更新为 `[-0.3, -0.4]`（固有模长恒保 `0.5`）；切为 `Broken` 后拖右切，核验左切保持不动；切为 `Linear` 再切回 `Broken`，核验原切线数值无损恢复。
2. **P3 De Casteljau 中点无变形插点**：点击圆拱曲线段 `#6 -> #7` 中点 `[+]` 标：核验控制点数由 `9 -> 10`，新点 `#7` 位于拱顶 `(-4.2, +3.0)` 且采样环曲线几何与插点前误差为 `0.0`，撤销栈精确 `+1`，按 `Ctrl+Z` 退回 `9` 点。
3. **保底 `3` 点禁删守卫**：选中三角形实体 `AcuteMiterBevelSpire`（$N = 3$），确认 Inspector `[× Del]` 置灰；在 Scene 2D 选中 `#0` 点按键盘 **`Delete`**：核验按键被消费，**实体未被误删**、控制点仍为 `3` 个、撤销栈 `+0` 并显示保底提示。

#### 步骤 3 — 连续拖拽实时预览、`Esc` 中途取消与跨删重绑撤销走查（`SS3-02`）
1. 在干净场景（`scene_dirty == false`）按住 `ConcaveArchIsland` 的 `#3` 点连续拖动经过 10 个位置（观察凹湾填充与草皮实时跟随且 `TerrainFill` 其余区域局部网格静止不漂移），**松手前按下 `Esc`**（或右键）：核验控点与画面当帧弹回初值，`scene_dirty == false`，撤销栈 `+0`。
2. 再次拖动 `#3` 点后松开左键：核验合并为**唯一 `1` 笔** `UpdateSpriteShape2D` 事务；随后删除 `ConcaveArchIsland` 实体，连续按两次 `Ctrl+Z`：第 1 次恢复实体，第 2 次精确重绑并回退 `#3` 点位移。

#### 步骤 4 — 自交红虚线精准定位与一键恢复走查（`SS3-06` + 场景 2 探针）
1. 打开场景 2 `TransformMirrorAndSelfIntersect.mscene.ron`，观察右侧 `#5 SelfIntersectingShape`（蝴蝶结 `[(-1.5,-1.5), (1.5,1.5), (1.5,-1.5), (-1.5,1.5)]`）：
   - Hierarchy 显示红标 `!Shape`；`Scene · 2D` 将冲突段 `Seg #0` 与 `Seg #2` 染为 **`#F04D58` 红色虚线** 并在中心 `(5.0, 0.0)` 绘制 `CIRCLE_X`；
   - `Game` 视口与 `me-player` 640×360 抓帧中，交点 `S2-P12 (520, 180)` 与上叶 `S2-P13 (520, 148)` 严格为清屏深空蓝 **`(18, 24, 38, 255)`**，且左侧 3 个合法旋转／镜像平台 100% 正常渲染（`S2-P01..P11` 全部命中草绿／金土／岩石真值，含水平镜像 `scale.x = -1` 与垂直镜像天花板 `scale.y = -1` 草顶朝外零翻转！）。
2. 在 Inspector 红色错误卡点击 **`[✂ Untangle Crossing]`**：核验单事务解结为合法 `3×3` CCW 正方形，红虚线立即消失并渲染完整岩石填充与草皮铺边；按 **`1` 次 `Ctrl+Z`** 退回蝴蝶结安全拦截态。

#### 步骤 5 — 双通道资源绑定、断链棋盘格隔离、原样保存与图集重绑走查（`SS3-07` + 场景 1/3）
1. **清空与重绑**：选中 `ConcaveArchIsland`，点击 `Edge Sprite` 右侧 `[✕]` 清空铺边：核验零报错仅显示岩石填充；从 Project 将 `GrassEdge.png` 拖回 `Edge Sprite` 槽：当帧恢复闭合铺边（核对场景 1 闭合接缝探针 `S1-P10 (159,305) = (16,185,129,255)` 与 `S1-P11 (160,305) = (34,197,94,255)` 零断缝，锐角平切探针 `S1-P12 (480,76) = (34,197,94,255)` 与截断外 `S1-P13 (480,60) = (18,24,38,255)` 零尖刺）。
2. **断链隔离与保存保护**：在沙箱副本将 `Edge Sprite` 指向不存在的 `slice_id = 99`（或移走 `GrassEdge.png`）：
   - 核验 `ShapeEdgeSpritePickBtn` 描红框报错，视口内**仅外圈铺边条带变为洋红黑棋盘格，内部 `TerrainFill` 岩石填充丝毫不受影响**；
   - 按 `Ctrl+S` 保存 `.mscene.ron`，核验文件内原 `(guid, path, slice_id: 99)` **字节级原样保留未归零**；点击卡片内 `[Rebind Sprite…]` 选回合法 `GrassEdge.png`（`slice_id = 0`），当帧消除棋盘格恢复草皮。
3. **图集 `pad=2 -> pad=8` 重烘焙与缺页回退**：执行沙箱插入 `DecoyBanner.png` 重烘焙 `TerrainShape.spriteatlas.ron`（`padding_px = 8`）：核验 `rebake_mesh_rebuilds == 0`，重烘焙前后及删 `.mcook` 页 `SourceFallback` 全画幅 `MAE_RGB == 0.0, MaxChannelDiff <= 1`。

#### 步骤 6 — Prefab 覆写还原、旧档零差异与 `Play / Stop` 走查（`SS3-08 / 09 / 10`）
1. 在 Prefab 实例上增删控点并修改 `Edge Width`，验证分别标出 `"sprite_shape_2d.control_points"` 与 `"sprite_shape_2d.edge_width"` 蓝色覆盖竖条，右键单字段 `Revert 'Control Points' to Prefab` 仅还原轮廓而保留修改后的 `Edge Width`。
2. 进入 `Play` 动态修改控点、宽度与绑定精灵后点击 `Stop`：核验 100% 逐字节恢复进入 `Play` 前的组件数据、选中点索引、撤销栈与 `scene_dirty`；对不含 `SpriteShape2D` 的旧场景打开保存，确认 `.mscene.ron` `0` 字节 diff。

### 5.2 标准后台零残留复现命令

完整复用 [sprite-shape-2d.md](sprite-shape-2d.md) §5.3 的无窗口跟踪回收脚本（所有沙箱文件位于临时目录并在 `finally` 块强制销毁；**严禁向 `docs/` 写入截图或 JSON；人工抽检 PNG 前必须先压缩至长边 `<= 1024 px` 且体积 `<= 250 KB`，单轮最多读取 `2` 张**）：

```powershell
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

$stage = Join-Path ([System.IO.Path]::GetTempPath()) ("me-sprite-shape-ue-" + [guid]::NewGuid().ToString('N').Substring(0, 12))
New-Item -ItemType Directory -Force -Path $stage | Out-Null

try {
    python scripts/check-arch.py
    if ($LASTEXITCODE -ne 0) { throw "check-arch.py failed" }
    npm.cmd run check:asset-meta
    if ($LASTEXITCODE -ne 0) { throw "check:asset-meta failed" }

    cargo test --locked -p me-base -p me-gpu -p me-render -p me-scene -p me-editor -p me-player -- sprite_shape
    if ($LASTEXITCODE -ne 0) { throw "sprite_shape unit tests failed" }

    cargo build --locked --release -p me-cli -p me-editor -p me-player
    if ($LASTEXITCODE -ne 0) { throw "release build failed" }

    # 1) Editor 无窗口全链路验证（覆盖 SS3-01..SS3-10、200px 窄栏盒模型、pad2/pad8 重烘焙零重建与 E_*.png 产出）
    & .\target\release\me-editor.exe --nographics --verify-sprite-shape-2d $stage
    if ($LASTEXITCODE -ne 0) { throw "verify-sprite-shape-2d failed ($LASTEXITCODE)" }

    # 2) Player 无窗口双场景对拍（640x360 S1-P01..P13 与 S2-P01..P13 像素真值校验）
    & .\target\release\me-player.exe --project "$stage\proj_pad2" `
        --scene 'assets/sprite-shape-2d/scenes/ConcaveCurveAndSeam.mscene.ron' `
        --width 640 --height 360 --frames 0 --nographics --out "$stage\player_s1"
    if ($LASTEXITCODE -ne 0) { throw "me-player s1 failed ($LASTEXITCODE)" }

    & .\target\release\me-player.exe --project "$stage\proj_pad2" `
        --scene 'assets/sprite-shape-2d/scenes/TransformMirrorAndSelfIntersect.mscene.ron' `
        --width 640 --height 360 --frames 0 --nographics --out "$stage\player_s2"
    if ($LASTEXITCODE -ne 0) { throw "me-player s2 failed ($LASTEXITCODE)" }
}
finally {
    if (Test-Path -LiteralPath $stage) {
        Remove-Item -LiteralPath $stage -Recurse -Force -ErrorAction SilentlyContinue
    }
}
```

### 5.3 实现后界面走查逐项验收清单（`SS2U-01`～`SS2U-12`）

| 编号 | 走查维度 | 具体通过判据 |
| :--- | :--- | :--- |
| **`SS2U-01`** | **架构门禁与 `controls.rs` 零净增** | `check-arch.py` 与 `check-frost-asset-meta.py` 退出码均为 `0`；`controls.rs` 净增 `0` 行，`scene_ops.rs` 与 `transaction.rs` 无业务堆叠，新增模块均 `<= 420` 行。 |
| **`SS2U-02`** | **双创建入口与 Canvas 互斥拦截** | `CreateSpriteShapeBtn` 单事务生成默认 `2×2` CCW 正方形并默认选中 `#0` 点；`Add2D_SpriteShape2D` 在已挂载或目标含 `RectTransform` 时准确置灰拦截。 |
| **`SS2U-03`** | **正常与 `200 px` 极窄栏几何** | 四分区结构清晰；`< 230 px`（最低 `200 px`）时双分量坐标／切线拆为上下双子行，`[ Linear \| Cont. \| Broken ]` 宽 `174 px <= 188 px` 无截断，全控件 `overflow_x == 0 px`、零交叠。 |
| **`SS2U-04`** | **三级手柄防穿透命中 (`P1>P2>P3`)** | 非 `Linear` 切线手柄（`6.0 px`）优先于锚点（`6.5 px`）防锁死，`#0` 点显示双环接缝标；`Continuous` 拖拽严格保持对侧固有模长反向共线，`Linear` 切换无损保留存储切线。 |
| **`SS2U-05`** | **无变形插点与 `3` 点禁删守卫** | 点击 `SegmentMidpoint`（$N < 64$）执行 De Casteljau $t=0.5$ 分割，前后曲线轨迹零变形（`1` 笔 Undo，$N=64$ 禁插）；$N \le 3$ 时禁删并消费 `Delete` 按键，绝不误删实体。 |
| **`SS2U-06`** | **拖拽实时预览、`Esc` 取消与跨删撤销** | 拖拽控点／切线／滑条实时刷新且历史栈 `+0`；中途 `Esc`／右键／失焦还原 `before` 且 `scene_dirty` 不变；松手合并为 `1` 笔事务，删除实体后连续 `Ctrl+Z` 正常重绑回退。 |
| **`SS2U-07`** | **自交红虚线定位与一键恢复** | 自交／折返／单段自环当帧安全跳过本实体绘制（同场其他实体零影响），`Scene · 2D` 精确染红冲突段 `#F04D58` 与交点 `CIRCLE_X`，点击 `[✂ Untangle Crossing]` 或拖回合法区同帧自愈。 |
| **`SS2U-08`** | **双通道资源绑定、断链隔离与重绑** | Fill 空为纯色、Edge 空静默无边；单通道断链仅该通道渲染洋红黑棋盘格（Player 预检阻断），`Ctrl+S` 100% 保留失效 `(guid, path, slice_id)`，重绑或补回文件当帧恢复。 |
| **`SS2U-09`** | **图集重烘焙第 1 级缓存零重建** | `pad=2 -> pad=8 + Decoy` 重烘焙刷新时 `rebake_mesh_rebuilds == 0`，重烘焙前后与删 `.mcook` 页 `SourceFallback` 全图 `MAE_RGB == 0.0, MaxChannelDiff <= 1`。 |
| **`SS2U-10`** | **场景 1 凹湾、圆拱、接缝与平切真值** | `640×360` 下 `S1-P01..P13`（凹湾零误填、圆拱误差 `<= 0.01`、$q_0$ 左右邻像素无缝衔接、`Bevel` 平切零尖刺）双端逐探针通道差 `<= 1`。 |
| **`SS2U-11`** | **场景 2 旋转、负缩放镜像与画家序真值** | `640×360` 下 `S2-P01..P13`（`+90°` 旋转、`scale.x=-1` 与 `scale.y=-1` 零背面剔除且草顶朝外、`order_in_layer` 覆盖及蝴蝶结清屏蓝拦截）双端逐探针通道差 `<= 1`。 |
| **`SS2U-12`** | **Prefab 覆写、旧档兼容、`Play/Stop` 与零残留** | Prefab 18 键支持单键还原；`Stop` 100% 恢复编辑态数据与脏标；旧 `.mscene.ron` 往返 `0` 字节 diff；`Scene` 手柄零泄漏至 `Game`／`me-player`，验证临时目录零残留。 |
