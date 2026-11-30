# Light2D 与 ShadowCaster2D 编辑器交互 UE 设计规格

- **关联任务**：`task_ad8e0662`（前置界面 UE 设计）
- **上游技术规格**：[lighting-2d.md](file:///G:/work/github/MEgine/docs/designs/lighting-2d.md)（`task_ad7d7b14`，Phase 2D）
- **同系 2D 基线**：[canvas-2d-editor-ue.md](file:///G:/work/github/MEgine/docs/designs/canvas-2d-editor-ue.md)、[sprite-atlas-pixel-perfect-ue.md](file:///G:/work/github/MEgine/docs/designs/sprite-atlas-pixel-perfect-ue.md)、[frame-debugger-ue.md](file:///G:/work/github/MEgine/docs/designs/frame-debugger-ue.md)
- **复用现有编辑器入口**：[menus.rs](file:///G:/work/github/MEgine/crates/me-editor/src/menus.rs)、[canvas_menus.rs](file:///G:/work/github/MEgine/crates/me-editor/src/canvas_menus.rs)、[lighting_panel.rs](file:///G:/work/github/MEgine/crates/me-editor/src/lighting_panel.rs)、[viewport_tabs.rs](file:///G:/work/github/MEgine/crates/me-editor/src/viewport_tabs.rs)、[inspector_2d.rs](file:///G:/work/github/MEgine/crates/me-editor/src/inspector_2d.rs)
- **本地视觉原型（仅存于本地 `tmp/docs-artifacts/`，不纳入 Git）**：
  - `tmp/docs-artifacts/lighting-2d-ue/01-light2d-shadowcaster-inspector-and-menus.svg`（创建菜单、Hierarchy 徽章、`Light2D`／`ShadowCaster2D` Inspector 与 `Lighting` 面板 2D 分栏）
  - `tmp/docs-artifacts/lighting-2d-ue/02-scene2d-gizmos-shadow-rays-and-pixel-perfect.svg`（Scene 2D 光照预览开关、点光半径手柄、多边形遮挡编辑与像素完美相机 `4 × 4` 块对齐）
  - `tmp/docs-artifacts/lighting-2d-ue/03-diagnostics-undo-narrow-and-frame-debugger.svg`（六类异常参数一键自愈、零光源直通辨析、Play/Stop 撤销保存往返与 `200 px` 窄栏布局）

---

## 1. 设计目标、创建挂载入口与架构门禁拆分

### 1.1 核心交互原则

1. **2D／3D 光源严格视觉隔离**：`Light2D`（`Global` / `Point`）与 `ShadowCaster2D` 仅驱动世界 2D 保序流（`SpriteRenderer`、`Tilemap`、显式 `Lit` 的 `ParticleSystem2D`），在菜单、Hierarchy 徽章与 `Lighting` 窗口分区上均与 3D URP `DirectionalLight / PointLight` 明确区分，杜绝混挂误调。
2. **零激活光源直通与全黑底光清晰可辨**：当全场景不存在启用且合法的 `Light2D` 时，UI 明确提示 **Zero-Light Passthrough（`100%` 原画直通）**；当存在启用光源但 `intensity == 0` 或排序层未命中时，明确提示该层处于线性 `[0, 0, 0]` 暗光模式；同时保证 `UiCanvas`（全部三种模式）与断链洋红占位图元（`MISSING_SPRITE`）永久 `Unlit` 不被压暗。
3. **所见即所得画布操纵与单步原子事务**：点光内外半径圆环手柄与遮挡体 `Rect / Polygon` 轮廓手柄拖拽全程实时刷新硬阴影预览，支持 `Esc` 途中无损放弃，松开左键合并提交为 `TransactionLog` 单笔原子事务。

### 1.2 创建与组件挂载入口矩阵

| 入口路径 | 新增菜单项 | 固定 Action ID | 默认生成行为与单步 Undo 约束 |
| --- | --- | --- | --- |
| `GameObject > Light ▸`<br>`Hierarchy + > Light ▸`<br>Hierarchy／Scene 2D 右键 `Light ▸` | *(分隔线后)*<br>`Global Light 2D`<br>`Point Light 2D` | `Create_GlobalLight2D`<br>`Create_PointLight2D` | • `Global Light 2D`：生成 `"Global Light 2D"` 实体，挂载 `Light2D { enabled: true, kind: Global, color: [1.0, 1.0, 1.0], intensity: 1.0, target_sorting_layers: All, .. }`。<br>• `Point Light 2D`：在 Scene 2D 右键处世界 `(x, y, 0)`（其余入口取视口中心 `(0, 0, 0)`）生成 `"Point Light 2D"`，挂载 `Light2D { enabled: true, kind: Point, color: [1.0, 1.0, 1.0], intensity: 1.0, inner_radius: 0.5, outer_radius: 5.0, falloff_exponent: 1.0, shadows_enabled: true, shadow_strength: 1.0, target_sorting_layers: All }`。<br>• 创建后自动选中新实体，整组入单步 `TransactionBatch`。 |
| `GameObject > 2D Object ▸`<br>`Hierarchy + > 2D Object ▸`<br>右键 `2D Object ▸` | `Shadow Caster 2D` | `Create_ShadowCaster2D` | 在目标父级或世界 `(0, 0, 0)` 生成 `"Shadow Caster 2D"`，默认挂载 `ShadowCaster2D { enabled: true, shape: Rect { size: [1.0, 1.0], offset: [0.0, 0.0] }, self_shadows: false, target_sorting_layers: All }`。 |
| `Component > Rendering 2D ▸`<br>Inspector `Add Component > Rendering 2D ▸` | `Light 2D`<br>`Shadow Caster 2D` | `AddComp_Light2D`<br>`AddComp_ShadowCaster2D` | • 单实体最多挂载 1 个 `Light2D` 与 1 个 `ShadowCaster2D`；已存在时菜单项置灰并提示 `Already added`。<br>• 向已含启用 `SpriteRenderer` 的实体挂载 `Shadow Caster 2D` 时，保持默认 `Rect` 或支持 Inspector 一键切换 `Sprite Bounds` / 匹配精灵尺寸。 |

### 1.3 Hierarchy 节点图标与徽章规范

| 实体组件状态 | 图标与主色 | 右侧胶囊徽章 | 说明 |
| --- | --- | --- | --- |
| `Light2D { kind: Global }` | `ic::GLOBE` (`pk::IC_CANVAS` `#38BDF8`) | `2D Global` | 区别于 3D 太阳图标 `DirectionalLight` |
| `Light2D { kind: Point }` | `ic::LIGHTBULB` (`pk::IC_LIGHT` `#E8C547`) | `2D Point` | 关闭 `enabled` 或父级失活时整体半透明降权 |
| `ShadowCaster2D`（有效） | 原实体渲染图标或 `ic::SQUARE` | `Shadow2D` | 与 `SpriteRenderer` 同挂时保留精灵主图标并追加胶囊 |
| `Light2D` / `ShadowCaster2D` 配置非法 | 对应图标 + 红色描边 | `! Light2D` / `! Shadow2D` | 如手写 `inner > outer` 或 `Polygon` 自相交被安全停用时高亮提醒 |

### 1.4 600 行单文件架构门禁拆分方案 (`scripts/check-arch.py`)

严禁向已接近上限的 [menus.rs](file:///G:/work/github/MEgine/crates/me-editor/src/menus.rs)（`500` 行）或 [inspector_2d_actions.rs](file:///G:/work/github/MEgine/crates/me-editor/src/inspector_2d_actions.rs) 堆叠大段逻辑，新增编辑器代码固定拆分为：

| 模块路径 | 行数上限 | 职责边界 |
| --- | --- | --- |
| `crates/me-editor/src/inspector_lighting_2d.rs` | `<= 380` 行 | 构建 `Fold_Light2D`、`Fold_ShadowCaster2D`、`SortingLayerMask2D` 五层选择器、渲染器 `LightMode2D` 行、六类异常恢复卡及 `iw < 260 px` 窄栏堆叠布局 |
| `crates/me-editor/src/lighting_2d_gizmos.rs` | `<= 360` 行 | 绘制 Scene 2D 点光内外圆环与 8 个轴向手柄、`ShadowCaster2D` `Rect / Polygon` 轮廓线框与顶点增删拖拽、`Esc` 取消及合并单笔事务提交 |
| `crates/me-editor/src/headless_lighting_2d.rs` | `<= 440` 行 | 承载 `--nographics --verify-lighting-2d <out>` 全套编辑器编辑、撤销、保存重开验证与 6 个派生场景导出 |
| [lighting_panel.rs](file:///G:/work/github/MEgine/crates/me-editor/src/lighting_panel.rs) | `<= 360` 行（现 `271` 行） | 在 `Realtime Lights` 页签下新增独立折叠分组 `"2D Lights & Shadow Summary"` (`LightSec_2D`) |

### 1.5 自绘 UI 两项强制渲染铁律

1. **子节点 `"::"` 点击命中冒泡**：所有菜单按钮、五层掩码勾选行、异常自愈按钮、多边形编辑开关及 `Lighting` 面板列表行内部的图标／文字子节点命名必须包含 `"::"`，确保点击准确冒泡至父按钮。
2. **细手柄与线框显式 `corner_radius: 0.0`**：Scene 2D 中的 `6 × 6 px` / `8 × 8 px` 半径与多边形顶点方形手柄、`1 px ~ 2 px` 轮廓线段及 Inspector 内的微型衰减示意条，凡经 `UiTree` 生成均**必须显式设置 `corner_radius: 0.0`**，防止默认圆角被 `SDF_UI_WGSL` 裁切丢弃。

---

## 2. Inspector 字段布局、受光开关与 Lighting 混音台规范

### 2.1 世界 2D 渲染器新增 `Light Mode` 行 (`Seg_Renderer2dLightMode`)

在 `SpriteRenderer`（及合入后的 `Tilemap`、`ParticleSystem2D`）Inspector 的 `Sorting Layer / Order in Layer` 正下方新增 `Light Mode` 分段切换行：

- **分段选项**：`Lit` \| `Unlit`（`SpriteRenderer` 与 `Tilemap` 默认 `Lit`；`ParticleSystem2D` 默认 `Unlit`；序列化时 `SpriteRenderer` 默认 `Lit` 省略写出以保持干净 diff）。
- **固定 `Unlit` 对象无此字段**：`UiCanvas` 下的 `UiImage / UiText / UiButton`（覆盖 `ScreenSpaceOverlay`、`ScreenSpaceCamera`、`WorldSpace`）永远固定 `Unlit`，Inspector 不暴露受光开关，确保暗光场景下 UI 绝不变黑。
- **动态上下文状态提示**：
  - 当选为 `Lit` 且当前场景 `active_lights_2d.is_empty()` 时，行下显示淡灰说明：`Zero-Light Passthrough active: renders at 100% albedo until a Light 2D is enabled.`
  - 当选为 `Lit`、场景已有激活 `Light2D`，但该渲染器所在 `sorting_layer` 未被任何激活光源的 `target_sorting_layers` 命中时，行下显示琥珀微标：`Sorting layer '<layer>' receives 0 light (renders pitch black).`

### 2.2 `Light 2D` 组件 Inspector (`Fold_Light2D`)

| 分区 | 字段标签 | 固定 Widget ID | 控件形态与有效域 | 交互状态与保留规则 |
| --- | --- | --- | --- | --- |
| 标题栏 | `Enabled` | `Chk_Light2dEnabled` | Checkbox | 默认 `true`。当全场景最后一个 `Light2D` 取消勾选时，画面立即无感切回 0 光源原画直通。 |
| 核心光源 | `Light Type` | `Seg_Light2dKind` | 分段按钮：`Global` \| `Point` | **无损切换规则**：从 `Point` 切到 `Global` 时隐藏下方径向衰减与硬阴影两组控件，但**保留结构体内的半径与阴影字段原值**，方便切回 `Point` 或按 `Ctrl+Z` 无损还原。 |
| 核心光源 | `Color` | `Btn_Light2dColorSwatch`<br>`Input_Light2dColorHex` | sRGB 色块拾取器 + `#RRGGBB` 输入框 | 默认 `[1.0, 1.0, 1.0]`（作者 sRGB `[0..1]^3`，GPU 端经 `srgb_to_linear` 转换）。 |
| 核心光源 | `Intensity` | `Slider_Light2dIntensity`<br>`Input_Light2dIntensity` | 滑轨（软区间 `0.0..=8.0`）+ 数值框（硬钳制 `[0.0, 64.0]`） | 默认 `1.0`。<br>• 当 `intensity == 0.0` 且 `enabled == true` 时，显示蓝灰提示胶囊 `Pitch-Black Base Light (0.0 radiance, pipeline active)`，清晰区分“强度调 0 压暗场景”与“关 `Enabled` 直通原画”。 |
| 径向衰减 *(仅 `Point`)* | `Inner Radius`<br>`Outer Radius` | `Input_Light2dInnerRadius`<br>`Input_Light2dOuterRadius` | 双 `f32` 拖拽步进框（步长 `0.1`，`0.0 <= inner <= outer <= 1024.0`） | 默认 `inner = 0.5, outer = 5.0`。<br>• **双向联动钳制**：在 UI 中上调 `Inner` 超过 `Outer` 时同步推高 `Outer`（或下调 `Outer` 低于 `Inner` 时同步压低 `Inner`），合并为单笔 Undo。<br>• 当实体含非 `1.0` XY 缩放时，右侧只读显示 `World R: [R_in, R_out]`；若缩放后 `R_out <= 1e-5`，提示 `World radius ~0: point quad skipped`。 |
| 径向衰减 *(仅 `Point`)* | `Falloff Exponent` | `Slider_Light2dFalloff`<br>`Input_Light2dFalloff` | 滑轨 + 数值框（`[0.1, 16.0]`，默认 `1.0`） | 下方附 `36 px` 高的平滑衰减曲线示意条（直观展示核心满强区 $d \le R_{\text{in}}$ 与 $(1 - u^2(3-2u))^{\text{exp}}$ 过渡斜率）。 |
| 硬阴影 *(仅 `Point`)* | `Cast Shadows`<br>`Shadow Strength` | `Chk_Light2dShadowsEnabled`<br>`Slider_Light2dShadowStrength` | Checkbox（默认 `true`）+ `[0.0, 1.0]` 滑轨（默认 `1.0`） | `Cast Shadows` 取消勾选时，`Shadow Strength` 滑轨置灰禁用但保留原数值。 |
| 层过滤 | `Target Sorting Layers` | `Btn_Light2dLayersAll`<br>`Btn_Light2dLayersNone`<br>`Chk_Light2dLayer_{0..4}` | `[All]` `[None]` 快捷按钮 + 5 个固定升序勾选行 | 按 `Background(-100)`、`Default(0)`、`Gameplay(100)`、`Foreground(200)`、`Overlay2D(300)` 顺序展示并标注 rank。全勾选自动归约为 `SortingLayerMask2D::All`，部分勾选规范化写为有序去重 `Layers([...])`。 |

### 2.3 `Shadow Caster 2D` 组件 Inspector (`Fold_ShadowCaster2D`)

| 分区 | 字段标签 | 固定 Widget ID | 控件形态与有效域 | 各形态专属规则 |
| --- | --- | --- | --- | --- |
| 标题栏 | `Enabled` | `Chk_Shadow2dEnabled` | Checkbox | 默认 `true`。取消勾选后立即释放该遮挡体对点光的本影阻断。 |
| 轮廓来源 | `Caster Shape` | `Drop_Shadow2dShape` | 下拉框：`Rect` \| `Sprite Bounds` \| `Polygon` \| `Tilemap Solid Cells` | 默认 `Rect { size: [1.0, 1.0], offset: [0.0, 0.0] }`。切换枚举记入单步 Undo。 |
| 形态 1：`Rect` | `Size (W / H)`<br>`Offset (X / Y)`<br>`Match Sprite` | `Input_Shadow2dRectW`<br>`Input_Shadow2dRectH`<br>`Input_Shadow2dOffsetX`<br>`Input_Shadow2dOffsetY`<br>`Btn_Shadow2dMatchSprite` | 双列 `f32` 步进框（`W, H ∈ (1e-4, 4096.0]`）+ 适配按钮 | 当同实体挂有有效 `SpriteRenderer` 时激活 **`[⤢ Match Sibling SpriteRenderer Size]`**，一键将 `size / offset` 对齐精灵局部包围盒。 |
| 形态 2：`Sprite Bounds` | `Live Bounds` | `Lbl_Shadow2dSpriteBounds` | 只读信息卡 | 实时显示从同实体启用 `SpriteRenderer` 读取的局部几何尺寸与绘制模式（兼容 `Simple / Sliced / Tiled` 与 `Pivot`）。 |
| 形态 3：`Polygon` | `Edit in Scene`<br>`Presets`<br>`Vertices (3..64)` | `Btn_Shadow2dEditPoly`<br>`Btn_Shadow2dResetBox`<br>`Btn_Shadow2dFromSprite`<br>`List_Shadow2dPolyVerts` | 模态编辑按钮 + 预设重置 + 限高 `160 px` 可滚动顶点行列表 | • 显示 `Vertices: N / 64 · Winding: World CCW`（负缩放镜像实体在世界空间自动反转为逆时针，无需用户手工倒序）。<br>• 每行支持直接编辑局部 `[X, Y]`、`[+ Mid]` 在当前边中点插点（`N == 64` 置灰）、`[×]` 删点（`N <= 3` 置灰）。 |
| 形态 4：`Tilemap Solid Cells` | `Merged Loops` | `Lbl_Shadow2dTilemapStats` | 只读统计行 | 显示合并跨 `16 × 16` 块共享内边后的闭合世界 CCW 多边形环数与缓存修订号。 |
| 遮蔽与层 | `Self Shadows`<br>`Target Sorting Layers` | `Chk_Shadow2dSelfShadows`<br>`Chk_Shadow2dLayer_{0..4}` | Checkbox（默认 `false`）+ 五层掩码器 | • `Self Shadows = false`（默认）：墙体自身正面保持受光（如红色 `WallCaster` 保持 `(255, 0, 0)`），仅背面外侧落入硬阴影，且不擦除上游其他遮挡体投射过来的阴影；闭合房间框内放点光时房内正常照亮。<br>• `Self Shadows = true`：多边形内部耳切三角写入模板，遮挡体本体一并压入本影（如 `WallCaster` 变为 `(137, 0, 0)`）。 |

### 2.4 可停靠 `Lighting` 窗口新增 `"2D Lights"` 混音台分区 (`LightSec_2D`)

在 [lighting_panel.rs](file:///G:/work/github/MEgine/crates/me-editor/src/lighting_panel.rs) 的 `Realtime Lights` 页签底部（位于 3D `Sun Source` 与 3D `PointLights` 下方），新增独立折叠面板 **`2D Lights & Shadow Summary`**：

- **顶栏实时统计徽标**：显示当前 `Active 2D Lights: K · LightMap Slices: S / 5`（无激活光源时显示 `0 Active · Passthrough`）。
- **快捷调光行列表**：逐行展示场景内所有 `Light2D` 实体的启用勾选框、`Global / Point` 标签、颜色块、强度紧凑数值框、目标层摘要及 `[Select]` 定位按钮，并附 `[+ Global Light 2D]` 与 `[+ Point Light 2D]` 快捷创建按钮。

---

## 3. Scene 2D 光照与硬阴影预览、画布手柄及像素相机对齐

### 3.1 Scene 2D 顶栏 `2D Lighting` 预览开关 (`Btn_SceneToggle2dLighting`)

在 `Scene` 视口处于 `2D` 模式时，于浮动工具条 `Gizmos` 按钮旁新增胶囊开关 **`[☀ 2D Light]`**：

- **开启态（默认，高亮暖金色 `pk::IC_LIGHT`）**：`Scene` 2D 视口执行完整的 `LightMap2D` 光照切片渲染与硬阴影合成，与 `Game` 视口视觉表现一致。
- **关闭态（灰底暗色）**：仅对 `Scene` 编辑视口绑定 `1 × 1 × 1` 纯白直通贴图，方便策划在全黑地牢或未受光 `Foreground` 层中看清并摆放精灵。**该开关属于纯编辑器会话视图状态：不写入 `.mscene.ron`、不触发 `scene_dirty`、且绝不影响 `Game` 视口或后台抓图输出**。

### 3.2 `PointLight2D` 与 `ShadowCaster2D` 画布交互 Gizmo (`lighting_2d_gizmos.rs`)

1. **`PointLight2D` 选中反馈与双圆环半径手柄**：
   - 未选中的启用 `PointLight2D`（`show_gizmos == true` 时）：在世界 `(L_x, L_y)` 处绘制着色灯泡小图标。
   - 选中 `PointLight2D` 时：
     - 绘制世界外半径 $R_{\text{out}} = \text{outer\_radius} \cdot \text{scale\_xy}$ **暖金实线圆**（`1.5 px`）及 `±X, ±Y` 四个 **`8 × 8 px` 外径拖拽手柄**；
     - 绘制世界内半径 $R_{\text{in}} = \text{inner\_radius} \cdot \text{scale\_xy}$ **亮蓝／浅金虚线圆**（`1.0 px`）及四个 **`7 × 7 px` 内径拖拽手柄**；
     - 拖拽手柄时按 `1.0 / scale_xy` 反算回局部半径并执行 `0.0 <= inner <= outer <= 1024.0` 钳制，光标旁跟随显示 `R_in: 5.00` / `R_out: 7.00` 读数胶囊，每帧实时刷新硬阴影。
2. **`ShadowCaster2D` 选中轮廓、本影辅助线与多边形顶点编辑**：
   - 选中含 `ShadowCaster2D` 的实体时：
     - 以青蓝色实线 `#22BCE8`（`2 px`）绘制当前世界 XY 闭合遮挡轮廓；若轮廓存在重叠点光，从点光中心向遮挡轮廓切点延伸两条 `35%` 半透明青色虚线射线，直观指示硬阴影锥张角（即使关掉了 `☀ 2D Light` 预览也能看清遮挡投射范围）。
     - **`Rect` 模式**：四边中点提供尺寸拖拽手柄，中心提供 `offset` 偏移小圆点（经 `WorldTransform` 逆变换换算回局部坐标）。
     - **`Polygon` 顶点编辑子模式（点击 `Btn_Shadow2dEditPoly` 激活）**：
       - 每个顶点绘制 `8 × 8 px` 方形手柄（当前选中顶点高亮品红 `#F0507A`），拖拽直接修改对应局部顶点 `[x, y]`；
       - 鼠标悬停任一多边形边中点时浮现蓝色 `[+]` 幽灵手柄（`N < 64`），单击即刻在该边插入新顶点；
       - 按住 `Ctrl` 单击顶点手柄（或选中顶点后按 `Delete`，当 `N > 3`）删除该顶点；
       - 若拖拽造成边自相交，轮廓立即切换为红色虚线 `#F04D58` 并在交点绘制红色 `✕` 警示环，安全跳过当帧模板写入而不崩溃。

### 3.3 `PixelPerfectCamera2D` 整数网格锁定表现

当场景激活相机启用 `PixelPerfectCamera2D`（例如基准 `320 × 180`、`PPU = 16`）时：
- `LightMap2D` 与模板硬阴影严格锁死在 `320 × 180` 参考目标尺寸与 `reference_projection` 下完成计算，再与受光后的世界 Sprite 一并做整数倍 `Nearest` 放大（如 `1280 × 720` 为 `4×`，斜向阴影边缘每个 `4 × 4` 输出像素块内 16 个像素逐字节恒等；`1024 × 768` 为 `3×` 居中且留黑边区域严格为纯黑 `(0, 0, 0)`）。
- `Game` 视口顶栏像素相机状态徽标在有激活 `Light2D` 时悬停补充显示 `LightMap2D locked to 320×180 reference grid`。

---

## 4. 异常参数诊断恢复、焦点规则、撤销与保存／Play-Stop 往返

### 4.1 六类异常参数提示与单步 Undo 一键恢复表

| 异常情形 | 运行时保护行为 | Inspector 视觉告警与一键恢复按钮 |
| --- | --- | --- |
| **1. `inner_radius > outer_radius` 或非有限值**（手写 `.mscene.ron`） | 标记 `!light.is_valid()` 停用该光源并输出 1 条实体去重告警 | 红色诊断卡：`Invalid radii: Inner (8.0) > Outer (5.0). Light is disabled.`<br>提供 **`[Swap Radii]` (`Btn_Light2dSwapRadii`)** 与 **`[Clamp Inner to Outer]`**。 |
| **2. `target_sorting_layers` 含未知层名**（如 `Layers(["Gmaeplay"])`） | 未知层名计 `0` 位并去重告警，**严禁回退至 `Default` 层** | 琥珀诊断卡：`Unknown sorting layer "Gmaeplay" ignored (0 bit).`<br>提供 **`[Remove Unknown Layer Names]` (`Btn_Light2dCleanLayers`)**。 |
| **3. `target_sorting_layers == Layers([])`（掩码为 `0`）** | 光源仍属激活集合（开启全黑底光管线），但不照亮任何排序层 | 蓝灰提示卡：`Empty layer mask: activates dark 2D lighting without lighting any layer.`<br>提供 **`[Select All 5 Layers]`** 与 **`[Disable Light]`**。 |
| **4. `SpriteBounds` / `TilemapSolidCells` 缺少有效同实体渲染器或 `0` 面积** | 跳过该阴影体模板生成并去重提示，不阻塞点光渲染 | 琥珀诊断卡：`Missing enabled SpriteRenderer (or 0 area); shadow skipped.`<br>提供 **`[Switch to Rect (1×1)]`** 与 **`[+ Add SpriteRenderer]`**。 |
| **5. `Polygon` 退化（合并 `<= 1e-5` 近邻点后 `< 3` 点、面积 `<= 1e-6`、边自相交）或 3D 旋转偏离 XY 平面** | 停用该 `ShadowCaster2D` 并报告实体与首对自交边索引 `#i × #j` | 红色诊断卡：`Invalid polygon (Edge #i intersects #j / degenerate area). Caster disabled.`<br>提供 **`[Reset to Unit Box]` (`Btn_Shadow2dResetBox`)**、**`[Merge Duplicate Points]`** 与（存在 X/Y 倾角时）**`[Flatten Rotation to Z-Only]`**。 |
| **6. 断链纹理／切片（`MISSING_SPRITE`）处于全黑 2D 场景** | `OrderedQuad::MISSING_SPRITE` 强制 `Unlit` 绕过 `LightMap2D` 乘算 | 在全黑洞穴场景中依然保持醒目的洋红棋盘格高亮显示，绝不因暗光环境掩盖资产缺失诊断。 |

### 4.2 焦点流转、编辑撤销、保存重开与 Play／Stop 规则

1. **手柄拖拽、多边形子模式与 `Esc` 焦点层级**：
   - **拖拽途中按 `Esc`**：无论是点光半径手柄还是 `Rect / Polygon` 手柄，按下 `Esc` 立即终止拖拽并还原按下瞬间的初始值，不产生脏标记、不向 `TransactionLog` 写入记录；正常松开鼠标左键则将整段连续拖拽提交为 **1 条 `TransactionBatch`**。
   - **多边形编辑子模式下的 `Esc` 与 `Delete`**：当 `Btn_Shadow2dEditPoly` 处于激活态且未在拖拽时，按一次 `Esc` 退出多边形顶点编辑子模式（保留当前实体选中）；选中某个多边形顶点且 `N > 3` 时按 `Delete` 仅删除该顶点（记 1 笔 Undo），不误删整个场景实体！
2. **删除恢复、旧场景兼容与保存重开**：
   - 删除挂有 `Light2D` 或 `ShadowCaster2D` 的实体后按 `Ctrl+Z`，完整恢复组件全部字段（含多边形顶点列表与层掩码）、层级父子关系与选中态。
   - 打开旧版场景（`v2..v4` RON／二进制及 3D JSON）仅在内存无损迁移，`light_2d = None` 自动走零激活光源直通，像素零变化且不自动写盘；显式执行 `Ctrl+S` 保存后重开，完整保留 `.mscene.ron.meta` 既有 `AssetGuid` 与全部光照阴影配置。
3. **全局 `Play -> Pause -> Stop` 与 `Frame Debugger` 协同**：
   - 进入 `Play` 前完整快照 `Light2D`、`ShadowCaster2D` 与渲染器 `light_mode`；`Play` 中动态开关光源、改强度或移动 `WallCaster` 实时更新光照与硬阴影；点击 `Stop` 后精确恢复编辑态快照、撤销重做栈与 `scene_dirty (*)` 状态。
   - 打开 `Frame Debugger (Ctrl+8)` 捕获含激活 `Light2D` 的帧时，Pass 树清晰显示 `"lightmap_2d"` Pass（含 `"light_2d_shadow_stencil"` 与 `"light_2d_accumulate"` 事件及 `Rgba16Float` 颜色附件预览）；当所有 `Light2D` 禁用时，`"lightmap_2d"` Pass 完全不生成。

### 4.3 `200 px` 极限窄栏 (`iw < 260 px`) 与 `880 × 640` 窗口自适应

- 当 `inspector_available_width < 260.0 px` 时：字段标签统一置顶独占一行，`Inner / Outer Radius`、`Size (W/H)` 与 `Offset (X/Y)` 排为双列紧凑数值框；当 `iw < 230.0 px` 时，`Target Sorting Layers` 五行列表自动收敛为多选下拉胶囊 `Layers (K / 5 Selected) ▾`（点击弹出五层勾选浮层）。
- 当 `Scene` 2D 面板宽 `< 580.0 px`（覆盖 `880 × 640` 最小窗口）时，`[☀ 2D Light: ON]` 自动缩写为亮金太阳图标胶囊 `[☀]` 并附完整 Tooltip，零截断、零横向溢出。

---

## 5. 可复现走查步骤与实现后界面验收清单

> [!IMPORTANT]
> 所有验证工程副本、派生场景抓图与日志统一写入 `tmp/docs-artifacts/testing-batches/lighting-2d/`，严禁向 `docs/` 提交任何截图或 JSON/RON 测试输出。

### 5.1 后台无窗口端到端走查步骤

主程序完成实现后，按以下步骤执行可复现核验（完整对齐 [lighting-2d.md §5](file:///G:/work/github/MEgine/docs/designs/lighting-2d.md#L298-L356)）：

1. **执行 Editor 全链路自动化编辑、撤销、保存重开与派生场景生成**：
   ```powershell
   $run = Join-Path 'tmp/docs-artifacts/testing-batches/lighting-2d' ([guid]::NewGuid().ToString('N'))
   New-Item -ItemType Directory -Force -Path $run | Out-Null
   cargo build --locked --release -p me-cli -p me-editor -p me-player
   .\target\release\me-editor.exe --nographics --verify-lighting-2d "$run/editor" | Tee-Object -FilePath "$run/editor.log"
   ```
   验证器必须在 `<out>/editor/project` 隔离副本上自动走查并断言通过：
   - 菜单创建 `Global Light 2D`、`Point Light 2D` 与 `Shadow Caster 2D`，测试半径钳制、多边形自相交停用与一键恢复、删除实体后 `Ctrl+Z` 完整还原；
   - 关闭／开启 `Scene` 视口 `2D Lighting` 预览开关，验证仅影响编辑视口而不改变 `Game` 视口或 `scene_dirty`；
   - 测试 `Play -> 修改光源开关与遮挡位置 -> Stop` 完整恢复作者快照、撤销栈与脏标；
   - 通过正式事务与保存链路写出 `TorchOff`、`GlobalOff`、`AllLightsOff`、`OccluderMoved`、`SelfShadowOn`、`PixelPerfect` 六个派生场景并核对 `.meta` GUID 未变，同时导出 `1600 × 900` 与 `880 × 640`（`200 px` 窄栏）编辑器界面快照至 `$run/editor/ui/`。
2. **执行 Player 源图采样、图集 `cook` 后采样、像素完美相机（`1280 × 720` `4×` 块恒等与 `1024 × 768` `3×` 黑边隔离）及旧 2D／3D 回归抓图**：运行 [lighting-2d.md §5.3](file:///G:/work/github/MEgine/docs/designs/lighting-2d.md#L332-L355) 脚本并逐点核对 10 个采样像素表。

### 5.2 实现后界面审核逐项检查表 (`L2D-01 ~ L2D-12`)

| 编号 | 审核维度 | 通过标准 |
| --- | --- | --- |
| `L2D-01` | 创建与挂载入口隔离 | `GameObject > Light`、`2D Object`、`Component > Rendering 2D` 入口齐全，Hierarchy 徽章清晰区分 2D 与 3D 光源，单文件行数通过 `check-arch.py` |
| `L2D-02` | 子标签冒泡与细手柄圆角 | 所有按钮／掩码行／自愈卡子标签带 `"::"` 点击零死区；Scene 2D `6..8 px` 半径与顶点手柄及轮廓细线显式 `corner_radius: 0.0` 无片元丢弃 |
| `L2D-03` | `LightMode2D` 与零光源直通 | `SpriteRenderer / Tilemap` 默认 `Lit`、`Particle2D` 默认 `Unlit`、`UiCanvas` 与 `MISSING_SPRITE` 固定 `Unlit`；全关光源 `AllLightsOff` 100% 恢复原画直通 |
| `L2D-04` | `Light2D` 字段与无损切型 | `Global <-> Point` 切换隐藏／展开点光字段且保留内存参数；颜色、强度、内外半径双向钳制、衰减指数与阴影强度实时生效 |
| `L2D-05` | 五层掩码与未知层隔离 | 5 个规范排序层勾选与 `[All]/[None]` 准确；`Foreground` 未勾选层呈纯黑 `(0,0,0)`；手写未知层名记 `0` 位并提供一键清理，绝不回退 `Default` |
| `L2D-06` | `ShadowCaster2D` 四形态与自阴影 | `Rect / SpriteBounds / Polygon / TilemapSolidCells` 切换正常；`Self Shadows` 关时 `WallCaster` 保 `(255,0,0)`、开时变 `(137,0,0)`；移走遮挡立即释放 `(0,0)` 本影 |
| `L2D-07` | Scene 2D 预览开关与画布手柄 | `[☀ 2D Light]` 开关仅影响 Scene 视口且不标脏；点光内外圆环手柄与 `Polygon` 顶点增删拖拽灵敏，拖拽途中按 `Esc` 无损还原初值 |
| `L2D-08` | 异常几何与非法参数自愈 | `inner > outer`、`Polygon` 自交／`< 3` 点、`SpriteBounds` 缺渲染器均有清晰诊断卡与单步 Undo 修复按钮，运行零崩溃 |
| `L2D-09` | 图集透明防溢色与像素相机对齐 | `CutoutBadge` 外圈透明纹素保持 `(0,0,0)` 零白边；`PixelPerfect` `1280 × 720` 斜向阴影每个 `4 × 4` 像素块恒等，`1024 × 768` 黑边纯黑且顶层绿色 HUD 清晰 |
| `L2D-10` | `Lighting` 面板分栏与帧调试 | `Lighting > Realtime Lights` 新增独立 `"2D Lights"` 混音台；`Frame Debugger` 在有光时呈现 `"lightmap_2d"` Pass、无光时零 Pass |
| `L2D-11` | 撤销重做、保存重开与 Play/Stop | 手柄拖拽合单笔事务，删实体 `Ctrl+Z` 完整还原；保存重开保留 `.meta` GUID；`Play -> Stop` 完整恢复快照、撤销栈与脏标 |
| `L2D-12` | `200 px` 窄栏与 `880 × 640` 窗口 | `iw < 260 px` 标签置顶、双列半径／尺寸框、`< 230 px` 排序层折叠下拉，Scene 工具栏图标化，全窗口零截断重叠 |
