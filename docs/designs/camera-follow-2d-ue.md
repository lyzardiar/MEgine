# 正交相机 2D 跟随 Inspector 与 Scene 引导线交互规范（`CameraFollow2D`）

- **文档路径**：`docs/designs/camera-follow-2d-ue.md`
- **关联任务**：`task_96c25d18`
- **状态**：Approved UE Specification（供程序实现与实现后走查执行）
- **权威上游规格**：[camera-follow-2d.md](camera-follow-2d.md)（提交 `6cad489`） · [sprite-atlas-pixel-perfect.md](sprite-atlas-pixel-perfect.md) · [physics-2d.md](physics-2d.md)
- **对齐源码基线**：`crates/me-editor/src/{canvas_menus.rs, menus.rs, inspector_panel.rs, inspector_2d_actions.rs, panels.rs, viewport_tabs.rs, rect_tool.rs, rect_tool_layout/strokes.rs, controls.rs, keyboard.rs, scene_ops.rs, theme_ext.rs}` · `crates/me-scene/src/{format.rs, transaction.rs, removed_entity.rs}` · `scripts/check-arch.py`
- **写作准则**：ASD-STE100（主动语态、单一职责短句、术语一致、零歧义）

---

## 0. 模块职责切分、跨面板语义色板与自绘 UI 铁律

### 0.1 模块切分与 `check-arch.py` 行数门禁边界

鉴于当前 `crates/me-editor/src/controls.rs` 已达 `999` 行（距 `1000` 行硬阻断仅差 `1` 行），实现阶段严禁向 `controls.rs` 直接追加代码行，必须按以下模块边界切分：

| 模块路径 | 行数预算 | 核心职责边界 |
| :--- | :---: | :--- |
| `crates/me-editor/src/inspector_camera_follow_2d.rs` | `<= 450` 行 | 构建 `Fold_CameraFollow2D` 折叠段、透视相机警告卡、全部分组字段、搜索拾取浮层 `CamFollowTargetPickerPopup`、四态目标重绑与内联恢复卡、Hierarchy `!Follow` 微章推导、焦点环注册及 `200 px` 窄栏拆行布局。 |
| `crates/me-editor/src/camera_follow_gizmos.rs` | `<= 450` 行 | 在 `Scene` 2D 视口（`view_id == 0`）绘制四层引导线、三组可拖拽手柄（`Offset` / `DeadZone` / `Bounds`）、光标读数浮签、运行态动态观察框与最近 `90` 步轨迹折线。 |
| `crates/me-editor/src/scene_2d_gizmo_input.rs` | `<= 120` 行 | 承接从 `controls.rs` 抽离的 Scene 2D 自定义手柄 `press / motion / release / focus_lost` 统一分发（串联 `camera_follow_gizmos` 与 `lighting_2d_gizmos`，使 `controls.rs` 净减至 `<= 975` 行）。 |
| `crates/me-editor/src/headless_camera_follow_2d.rs` | `<= 450` 行 | 实现 `--verify-camera-follow-2d` 无头全链路验收（覆盖 `CF-01..CF-06` 与 `CF-UE-01..CF-UE-10`）。 |
| `crates/me-editor/src/{canvas_menus.rs, menus.rs, inspector_2d_actions.rs, inspector_panel.rs, panels.rs, viewport_tabs.rs}` | 各增量 `<= 25` 行 | 注册创建与组件挂载入口、挂载 Inspector 折叠段、追加 Hierarchy `!Follow` 微章及挂载 Scene 视口绘制入口。 |

### 0.2 跨面板统一语义色板表

| 视觉元素 | 语义令牌 / Hex | RGBA `[f32; 4]` | 适用位置（Inspector / Hierarchy / Scene 2D） |
| :--- | :--- | :--- | :--- |
| **世界边界实框（`World Bounds`）** | `pk::WARN` `#F5A524` | `[0.961, 0.647, 0.141, 0.92]` | Scene 第 1 层规范化边界外框、透视相机警告卡、反向区间描边 |
| **小边界居中锁定线与徽标** | `#FFBF3C` | `[1.000, 0.749, 0.235, 1.00]` | Scene 第 1 层 `0.5 * (B_min + B_max)` 锁定基准线与 `Center Locked` 徽标 |
| **有效相机视野框** | `pk::HI` `#E7E7E7` | `[0.906, 0.906, 0.906, 0.92]` | Scene 第 2 层标准正交框与像素完美 `reference_grid` 实际采样框（连续参考框取 `alpha = 0.45`） |
| **死区矩形与耳柄（`Dead Zone`）** | `#22BCE8` | `[0.133, 0.737, 0.910, 0.95]` | Scene 第 3 层死区实线框（内部填充 `alpha = 0.08`）与八向死区手柄 |
| **目标偏移连线与像素摘要** | `pk::IC_CANVAS` `#38BDF8` | `[0.220, 0.741, 0.973, 1.00]` | Scene 第 4 层 $T \to p^*$ 天蓝虚线、Inspector `Pixel Perfect Active` 摘要 |
| **期望锚点菱形与主焦点环** | `pk::PINK` `#F0507A` | `[0.941, 0.314, 0.478, 1.00]` | Scene 第 4 层 $p^* = T + \text{offset}$ 菱形锚点、分段激活框、`1.5 px` 键盘焦点描边 |
| **存活激活目标点** | `pk::OK` `#2FBF71` | `[0.184, 0.749, 0.443, 1.00]` | Scene 目标实体中心点、Inspector `Active` 准星图标、合法拖拽悬停绿框 |
| **失活目标冻结态** | `pk::MUTED` `#8B8B8B` | `[0.545, 0.545, 0.545, 1.00]` | `Inactive` 目标槽文本、Scene 灰色虚线连线与 `Target Inactive` 提示 |
| **丢失／非法层级阻断态** | `pk::ERR` `#F04D58` | `[0.941, 0.302, 0.345, 1.00]` | `Missing(#id)` 槽描边与 Scene 角标、自绑／子孙拖入红框、退化父变换警告 |
| **Hierarchy `!Follow` 胶囊微章** | 琥珀警示组 | 底 `#3B2E1A` · 边 `#D29922` · 字 `#F2CC60` | 目标处于 `Missing(stable_id)` 或自绑／子孙非法层级时显示于 Hierarchy 相机行右侧 |

### 0.3 自绘 UI 与作者数据三条铁律

1. **装饰子节点 `"::"` 冒泡铁律**：所有可交互按钮、复选框、拾取槽、分段按钮内部的图标、文本与轴标节点名称必须包含 `"::"`（如 `"CamFollow2DTargetPickBtn::lbl"`、`"CamFollow2DAlignNowBtn::lbl"`、`"CamFollow2DOffsetX::axis"`），确保点击命中冒泡至父节点零死区。
2. **细线段与微手柄 `corner_radius: 0.0` 铁律**：所有线宽 `<= 4.0 px` 的线段／分隔线／滚动条以及尺寸 `<= 14.0 px` 的 Scene 手柄块与状态角标，必须在 `UiStyle` 中显式设置 `corner_radius: 0.0`，防止 `SDF_UI_WGSL` 默认圆角裁剪细元素。
3. **作者内存只读展示铁律**：手写或外部导入场景含非有限数、负数或反向边界时，Inspector 与 Scene 引导线仅展示运行态清洗提示与规范化预览，**严禁在渲染或仿真期间静默覆写 `CameraFollow2D` 作者字段**；仅用户显式提交编辑或点击规范化按钮时写入事务。

---

## 1. 创建入口与组件挂载准入规范

### 1.1 一键创建正交跟随相机预设（`CreateCameraFollow2DBtn`）

在 `crates/me-editor/src/canvas_menus.rs::camera_menu` 中新增预设项，同步覆盖全部 **4 处**场景创建入口（`GameObject > Camera`、Hierarchy `+ > Camera`、Hierarchy 右键 `Camera`、Scene 右键 `Create Here > Camera`）：

- **固定 Action ID 与文案**：`CreateCameraFollow2DBtn`，图标 `ic::VIDEO`（`pk::IC_CAMERA` `#E8A33D`），文案 **`"Orthographic Follow Camera 2D"`**（`state.is_playing == true` 时置灰禁用并标注 `"Read-only while playing"`）。
- **新建实体与默认组件**：
  - 实体名 `"Follow Camera 2D"`（Hierarchy 右键选中非 Canvas 实体时挂为其子节点，其余置于根级）；
  - `LocalTransform`：Scene 2D 右键触发取 `[snap(ctx_x), snap(ctx_y), 10.0]`，其余取 `[0.0, 0.0, 10.0]`，`rotation = IDENTITY`，`scale = [1.0, 1.0, 1.0]`；
  - `Camera3D`：`projection = Orthographic`，`orthographic_size = 5.0`，`clear_flags = SolidColor`，`clear_color = [0.08, 0.10, 0.15, 1.0]`，`near = 0.1`，`far = 100.0`，`active = true`；
  - `CameraFollow2D`：`CameraFollow2D::default()`（`enabled = true`，`target = Unassigned`，`offset = [0.0, 0.0]`，`dead_zone = [0.0, 0.0]`，`damping = [0.15, 0.15]`，`snap_on_start = true`，`on_target_changed = Smooth`，`teleport_distance = 0.0`，`bounds_enabled = false`，`bounds_min = [-10.0, -10.0]`，`bounds_max = [10.0, 10.0]`）。
- **原子单事务与视图联动**：将建实体、挂 `Camera3D` 与挂 `CameraFollow2D` 合并为 **1 笔** `TransactionBatch`（标签 `"Create Orthographic Follow Camera 2D"`），立即选中新相机、自动切入 Scene 2D 正交视图（`scene_is_2d = true, scene_is_iso = false`）并开启 `show_gizmos = true`；`Ctrl+Z / Ctrl+Y` 单步完整销毁或重建。

### 1.2 组件挂载入口与五态准入反馈（`Add2D_CameraFollow`）

在顶栏 `Component > Rendering 2D > Camera Follow 2D` 与 Inspector 底部 `+ Add Component > Rendering 2D > Camera Follow 2D` 注册固定 ID **`Add2D_CameraFollow`**（图标 `ic::VIDEO`；若 `Rendering` 分类子菜单存在则同步映射同一 ID）：

| 优先级 | 当前上下文判定 | `enabled` | 右侧原因提示 | 点击与后端 `dry_run` 契约 |
| :---: | :--- | :---: | :--- | :--- |
| **1** | 未选中存活实体（`entity.is_none()`） | `false` | `"Select a GameObject"` | 忽略点击，`0` 笔事务 |
| **2** | `state.is_playing == true`（含 `Paused`） | `false` | `"Read-only while playing"` | 禁止运行期增删组件，`0` 笔事务 |
| **3** | 选中实体无 `Camera3D` 组件 | `false` | `"Requires a Camera component"` | 菜单置灰；`SceneOp::AddCameraFollow2D` `dry_run` 同步拒绝无 `Camera3D` 实体 |
| **4** | 选中实体已挂载 `CameraFollow2D` | `false` | `"Already added"` | 单实体限挂 `1` 个；`dry_run` 同步拒绝重复挂载 |
| **5** | `Edit` 态选中含 `Camera3D` 且未挂本组件的实体 | `true` | `""` | 提交 **1 笔** `"Add Camera Follow 2D"` 事务，自动展开 `Fold_CameraFollow2D`（透视相机允许挂载并置顶显示琥珀警告卡） |

- **宿主 `Camera3D` 移除拦截保护**：当同实体挂载 `CameraFollow2D` 时，执行 `CompMenu_Camera > Remove Component` 必须拦截删除并提示 `"Cannot remove Camera while Camera Follow 2D depends on it"`。

---

## 2. Inspector 面板布局、正交准入与全字段交互规范

### 2.1 面板结构示意图（宽栏 `w >= 300 px` 基准）

```text
▾ [✓] Camera Follow 2D (Fold_CameraFollow2D)                        [📌] [⋮]
  ┌─ ⚠ NonOrthographicCameraFollow (仅 Camera3D.projection == Perspective 时显示) ─┐
  │ Camera uses Perspective projection. Follow 2D is skipped until Orthographic.   │
  │ [                     Switch to Orthographic                     ]             │
  └────────────────────────────────────────────────────────────────────────────────┘
  Target                  [ ⌖ Player_Hero (#12)            ▾ ] [Locate] [✕]
  Offset                  [ X  0.00        ] [ Y  0.50        ]
  Dead Zone               [ W  2.00        ] [ H  1.00        ]
  Damping (s)             [ X  0.00        ] [ Y  0.15        ]
                          X: Instant Lock (α = 1.0)
  ▾ Transitions (Fold_CamFollow2DTransitions)
    Snap On Start         [✓]
    On Target Changed     [     Smooth     |      Snap      ]
    Teleport Distance     [ Disabled (0)                    ]
  ▾ World Bounds (Fold_CamFollow2DBounds)
    Bounds Enabled        [✓]
    Bounds Min            [ X -8.00        ] [ Y -1.00        ]
    Bounds Max            [ X 12.00        ] [ Y  3.00        ]
    [                  Set From Current View                  ]
    ℹ Pixel Perfect Active (320×180 @ 32 PPU) · View 10 × 5.625 u · Safe Texel Clamp On
    ℹ Small Bounds (Y): span 4 u < view 5.625 u · Y locked to midpoint 1
  [                Align Camera to Target Now                 ]
```

### 2.2 标题栏控件、固定显示图钉与 `⋮` 菜单契约

| 控件位置 | 固定控件 ID | 交互与事务规范 |
| :--- | :--- | :--- |
| **折叠头** | `Fold_CameraFollow2D` | 高 `28.0 px`，`corner_radius: 0.0`（含顶部分割线 `Fold_CameraFollow2D::top` `1.0 px, corner_radius: 0.0`）。点击切换展开／折叠。 |
| **启用复选框** | `CamFollow2DEnabled` | `16 × 16 px`，绑定 `follow.enabled`。切换记 **1 笔** `"Toggle Camera Follow 2D"` 事务；关闭时运行态暂停写回，Scene 引导线降为 `0.40` 半透明虚线。 |
| **引导线常驻图钉** | `CamFollow2DPinGizmoBtn` | `20 × 20 px` 图标钮（子图标 `CamFollow2DPinGizmoBtn::icon` `ic::PIN`），绑定编辑器会话态 `state.pin_camera_follow_gizmos: bool`（激活态描 `pk::PINK`；开启后即使选中目标实体保持 Scene 引导线常驻可见，切换不修改 `scene_dirty`）。 |
| **组件菜单钮** | `CamFollow2DMenuBtn` | `22 × 22 px`（`ic::MORE_VERTICAL`），展开三项菜单：<br/>• `CamFollow2DCtx_Reset`（`"Reset"`，仅 `Edit` 态启用，记 `1` 笔 `"Reset Camera Follow 2D"`）；<br/>• `CamFollow2DCtx_AlignNow`（`"Align Camera to Target Now"`，与底部 `CamFollow2DAlignNowBtn` 共用同一对齐处理器）；<br/>• `CamFollow2DCtx_Remove`（`"Remove Component"`，仅 `Edit` 态启用，记 `1` 笔 `"Remove Camera Follow 2D"`）。 |
| **显式对齐按钮** | `CamFollow2DAlignNowBtn` | 全宽按钮（高 `24.0 px`，子文本 `CamFollow2DAlignNowBtn::lbl` **`"Align Camera to Target Now"`**）。仅当 `!state.is_playing`、同实体为正交 `Camera3D`、相机父矩阵 $|\det_{xy}| \ge 10^{-8}$ 且 `target` 为合法存活实体（`Active` 或 `Inactive`，非自身／非子孙且世界 XY 有限）时启用；点击调用 `snap_camera_follow_2d` 求得目标偏移与连续边界钳制位点，经保局部 `Z`、旋转与缩放逆变换提交 **1 笔** `SceneOp::SetTransform`（标签 `"Align Camera to Target"`）。 |

### 2.3 透视相机警告卡与退化父变换诊断

1. **透视相机非阻塞警告卡（`CamFollow2DPerspectiveCard`）**：当 `Camera3D.projection == Perspective` 时置顶渲染琥珀框卡片，显示 `"NonOrthographicCameraFollow: Camera uses Perspective projection. Follow 2D is skipped until Projection is Orthographic."` 与全宽按钮 **`CamFollow2DSwitchOrthoBtn`（`"Switch to Orthographic"`）**。下方字段保持可编辑；点击按钮以 **1 笔** `"Switch Camera to Orthographic"` 事务将投影切为 `Orthographic`（非法 `orthographic_size` 回退 `5.0`），当帧收起警告卡并清除门闩，`Ctrl+Z` 一步退回 `Perspective`。
2. **父矩阵退化诊断条（`CamFollow2DDegenerateParentCard`）**：当相机存在父节点且 $|\det_{xy}| < 10^{-8}$ 时，顶部显示红框只读提示 `"DegenerateCameraParentTransform: Parent XY transform is non-invertible. Follow writeback is paused."`。

### 2.4 全字段控件 ID、值域钳制与内联只读摘要表

> **运行期调参隔离契约**：`Play / Pause` 期间禁用结构性菜单项与 `CamFollow2DAlignNowBtn`，但允许在仿真世界上实时编辑下方参数预览手感；点击 `Stop` 时完整丢弃临时改动并逐 bit 还原编辑态快照。

| 分组 | 字段标签 | 固定控件 ID | 默认值 | 校验、钳制反馈与辅助说明契约 |
| :--- | :--- | :--- | :--- | :--- |
| **核心组** | `Target` | `CamFollow2DTargetPickBtn`<br/>`CamFollow2DPingBtn`<br/>`CamFollow2DClearBtn` | `Unassigned` | 拾取槽 + `[Locate]` 定位钮 + `[✕]` 清空钮（详见 §3）。 |
| **核心组** | `Offset` | `CamFollow2DOffsetX` / `Y` | `[0.0, 0.0]` `u` | 接受任意有限 `f32`；手写非有限值描 `pk::WARN` 框并提示 `"Non-finite Offset: runtime uses 0.0"`。 |
| **核心组** | `Dead Zone` | `CamFollow2DDeadZoneW` / `H` | `[0.0, 0.0]` `u` | 提交 `< 0.0` 时自动钳制为 `0.0`，闪琥珀框 `200 ms` 并显示 `CamFollow2DDeadZoneClampNote`：`"Clamped to 0 (Dead Zone W/H must be >= 0)"`。 |
| **核心组** | `Damping (s)` | `CamFollow2DDampingX` / `Y` | `[0.15, 0.15]` `s` | 提交 `< 0.0` 钳制为 `0.0`；当两轴或单轴 `<= 1e-5` 时，在下方显示 `CamFollow2DDampingHint`：**`"Instant Lock (α = 1.0)"`**（或 `"X: Instant Lock (α = 1.0)"` / `"Y: Instant Lock (α = 1.0)"`）。 |
| **`Transitions`**<br/>`Fold_CamFollow2DTransitions` | `Snap On Start` | `CamFollow2DSnapOnStart` | `true` | 取消勾选时显示次级说明 `"Converges smoothly from initial position on Play"`。 |
| **`Transitions`** | `On Target Changed` | `CamFollow2DModeSmooth`<br/>`CamFollow2DModeSnap` | `Smooth` | 互斥双按钮分段组 `CamFollow2DTargetChangeRow`；激活项描 `pk::PINK` + `pk::SEL` 底色。 |
| **`Transitions`** | `Teleport Distance` | `CamFollow2DTeleportDist` | `0.0` `u` | 提交 `< 0.0` 钳制为 `0.0`；未聚焦且值 `== 0.0` 时固定显示灰字 **`"Disabled (0)"`**，聚焦编辑时填入 `"0"`。 |
| **`World Bounds`**<br/>`Fold_CamFollow2DBounds` | `Bounds Enabled` | `CamFollow2DBoundsEnabled` | `false` | 启用轴对齐世界矩形钳制与 Scene 琥珀色边界框；关闭时下方 `Min/Max` 降饱和但仍可预编辑。 |
| **`World Bounds`** | `Bounds Min / Max` | `CamFollow2DBoundsMinX` / `Y`<br/>`CamFollow2DBoundsMaxX` / `Y` | `[-10, -10]`<br/>`[10, 10]` `u` | 任一轴 `min > max` 时描 `pk::WARN` 框，展开 `CamFollow2DBoundsInvertedNote` 与按钮 **`CamFollow2DNormalizeBoundsBtn`（`"Normalize Bounds"`）**，点击单事务规范化为 `min <= max`（含修复非有限分量）。 |
| **`World Bounds`** | 取景设界与状态摘要 | `CamFollow2DSetViewBoundsBtn`<br/>`CamFollow2DPixelSummary`<br/>`CamFollow2DSmallBoundsSummary` | — | • **`Set From Current View`**：按当前正交相机中心与有效半宽高一键写入 `[C - H, C + H]` 并置 `bounds_enabled = true`（`1` 笔事务）；<br/>• **像素摘要**：像素完美生效时青字显示 `"Pixel Perfect Active (<Rw>×<Rh> @ <A> PPU) · View <2W> × <2H> u · Safe Texel Clamp On"`（待机时灰字说明原因）；<br/>• **小边界摘要**：当某轴跨度 `< 2 H_a` 时蓝字显示 `"Small Bounds (X|Y|X, Y): span <S> u < view <2H> u · Locked to midpoint <M>"`。 |

---

## 3. 目标拾取浮层、循环防护与四态生命周期重绑流程

### 3.1 搜索拾取浮层（`CamFollowTargetPickerPopup`）与防循环引用

点击 `CamFollow2DTargetPickBtn` 或缺失恢复按钮 `CamFollow2DRebindBtn` 打开搜索拾取浮层：
1. **搜索与列表**：顶部 `CamFollowTargetSearchInput` 支持按 `SceneName` 或 `#<stable_id>` 实时过滤；首项固定为 `CamFollowPick_None`（`"None (Unassigned)"`）；同屏最多 `9` 行（每行 `24.0 px`），超出显示 `4.0 px` 直角滚动条 `CamFollowTargetPickerPopup::scrollbar`（`corner_radius: 0.0`），近底沿自动向上翻转。
2. **相机自身与子孙闭包硬禁选**：求取禁止集合 $\mathcal{D}(\text{cam}) = \{\text{cam}\} \cup \operatorname{Descendants}(\text{cam})$（深度上限 `128`）：
   - 对 $e \in \mathcal{D}(\text{cam})$，浮层**保留显示该行但强制置灰禁选**（`WidgetKind::Panel`, `pk::DIM`），右侧固定标注 **`"Self / Child of Camera"`**，点击或按 `Enter` 不绑定，`ArrowUp / ArrowDown` 自动跨越；
   - Hierarchy 行拖拽至 `Target` 槽时，$e \notin \mathcal{D}(\text{cam})$ 描绿框 `pk::OK` 松手单事务绑定，$e \in \mathcal{D}(\text{cam})$ 描红框 `pk::ERR` 显示 `"Self / Child of Camera"` 松手拒绝（`0` 笔事务）；
   - 若绑定后在 Hierarchy 将目标改挂为相机子孙，槽位立即变红框显示 `InvalidCameraFollowTargetHierarchy` 错误条与 `[Clear to Unassigned]`，Hierarchy 相机行显示 `!Follow` 微章，运行态去重仅输出 `1` 次告警。

### 3.2 四态目标生命周期 UI 表现与 `Undo` 自动重连表

| 状态 | 槽位视觉与次级说明 | 按钮与 Hierarchy 微章 | 重绑恢复与 `Ctrl+Z` 撤销重连契约 |
| :--- | :--- | :--- | :--- |
| **`Unassigned`** | 常规框，灰字 `"None (Entity)"` | `[Locate]` 灰禁、`[✕]` 灰禁；无微章 | 点击槽位或拖入合法实体单事务绑定 |
| **`Active(Entity)`** | 绿准星图标 + 亮白 `"<SceneName> (#<id>)"` | `[Locate]` 启用、`[✕]` 启用；无微章 | 点击 `[Locate]` 自动展开目标父链、滚入 Hierarchy 视口并高亮 `1.2 s`（保持相机选中态；`Alt+Click` 直接切换选中至目标） |
| **`Inactive(Entity)`** | 保留绑定，灰闭眼图标 + `"<SceneName> (#<id>)"`，次行显示 **`"(Inactive · Follow Frozen)"`** | `[Locate]` 启用、`[✕]` 启用；无微章，运行态 `0` 告警静默冻结于 $c_{\text{last}}$ | 重新激活目标或其祖先 `SceneActive(true)` 后即刻无损切回 `Active` |
| **`Missing(stable_id)`** | **严禁清空为 `Unassigned`**；红框 `pk::ERR` + `16%` 红底，红叉图标 + **`"Missing (#<stable_id>)"`** | `[Locate]` 灰禁、`[✕]` 启用；**Hierarchy 相机行右侧挂载琥珀微章 `"!Follow"`** | 下方展开内联恢复卡 `CamFollow2DMissingCard`：<br/>1) **`CamFollow2DRebindBtn ("Rebind Target...")`**：弹窗改绑新目标 $B$（记 `1` 笔事务，消隐 `!Follow` 与恢复卡）；<br/>2) **`CamFollow2DClearMissingBtn ("Clear to Unassigned")`**：单事务置空消警；<br/>3) **`Ctrl+Z` 撤销删除自动重连**：`RemovedEntity::restore` 经 `referencing_camera_follows` 将 `Missing(stable_id)` 自动重连为复活实体句柄并消隐 `!Follow`；`Ctrl+Y` 重做删除再次回到 `Missing(stable_id)`。 |

---

## 4. Scene 2D 引导线图形、手柄命中优先级与修饰键拖拽规范

### 4.1 视口门控与 `Game` / `me-player` 绝对零污染铁律

1. **Scene 2D 唯一门控**：`camera_follow_gizmos::draw` 仅在宿主为 `scene_view`（`view_id == 0`）、`scene_is_2d == true`、`show_gizmos == true`、`tile_brush.mode().is_none()`、`!frame_dbg.frozen(0)`、相机存活未隐藏且（`state.selected == Some(cam)` 或 `state.pin_camera_follow_gizmos == true`）时生成节点。
2. **双端运行画面零污染**：严禁向 `build_game_pane`（`view_id == 2`）或 `ViewportOverlayConfig` 写入任何跟随引导线。即便开启 `state.game_show_gizmos == true`，`Game` 视口、`capture_game` 与 `me-player` 均严格保持 **`0` 像素线框污染**。
3. **降级显示**：`!follow.enabled` 或相机失活时仅在选中态绘 `0.40` 半透明只读虚线框（无手柄）；`Perspective` 相机跳过框线，仅在相机右上 `(+10, -20) px` 绘琥珀签 `2D Follow Inactive (Perspective)`。全部线段使用 `"scene_view::cam_follow_stroke"` 并在 `strokes::finalize_strokes` 注册保真。

### 4.2 四层引导线自底向上绘制规格

| 层级（底 -> 顶） | 图形内容 | 几何与状态反馈契约 |
| :--- | :--- | :--- |
| **第 1 层**：世界边界组 | • 外框 `[B_min, B_max]`（`2.0 px` 琥珀实线 `#F5A524`）<br/>• 中心漫游虚线框 `[B_min + H, B_max - H]`（`1.0 px`）<br/>• 小边界居中锁定线 `0.5 * (B_min + B_max)`（`2.0 px` 亮琥珀 `#FFBF3C`） | 仅 `bounds_enabled == true` 时绘制。当任一轴跨度 $B_{\max, a} - B_{\min, a} < 2.0 H_a$ 时，隐藏该轴漫游虚线，沿房间中点绘制贯通锁定实线并贴附 `Center Locked X / Y / XY` 直角徽标。 |
| **第 2 层**：有效相机视野框 | `[C_x - W_half, C_x + W_half] × [C_y - H_half, C_y + H_half]`（`1.5 px` 柔白实线 `#E7E7E7`） | 标准正交按 `orthographic_size` 与目标宽高比计算；**生效 `PixelPerfectCamera2D` 时严格按 $W_{\text{half}} = R_w/(2A), H_{\text{half}} = R_h/(2A)$ 计算（与窗口倍率及黑边无关）**，同时以 `0.45` 虚线绘连续参考框、以 `1.5 px` 实线绘 `reference_grid` 安全内缩对齐框。 |
| **第 3 层**：青色死区框 | 以相机中心（Edit 取作者 XY，Play 取 `continuous_center_xy`）为原点的 `[dz_w, dz_h]`（`#22BCE8` `1.5 px` 实线 + `8%` 底色） | 双轴 `> 1e-4` 绘矩形与中心十字；单轴 `<= 1e-4` 退化为正交单轴 `2.0 px` 锁定线配 `8 px` T 型端帽；双轴 `<= 1e-4` 退化为 `12 × 12 px` 青色中心十字准星。 |
| **第 4 层**：目标连线与锚点 | 目标世界中心 $T$ -> 虚线 -> 期望锚点 $p^* = T + \text{offset}$ | • `Active`：$T$ 绘 `6×6 px` 绿点，$T \to p^*$ 绘 `#38BDF8` 虚线，$p^*$ 绘对角 `10×10 px` 品红菱形（Play 溢出死区时补绘粉红溢出矢量 $\Delta_{\text{req}}$）；<br/>• `Inactive`：灰虚线 `#8B8B8B` + 空心菱形 + `Target Inactive`；<br/>• `Missing(id)` / 非法子孙：**不绘错误连线**，在相机右上贴红框直角角标 `Missing(#id)` 或 `Invalid Target`。 |

### 4.3 三组交互手柄、零死区耳柄与 0～7 级命中优先级表

仅在 `!state.is_playing`、相机未锁定、`follow.enabled` 且正交投影时生成三组直角手柄（`corner_radius: 0.0`，悬停时放大 `+2.0 px` 并填纯白 `#FFFFFF`）：
- **默认零死区防重叠展开**：当某轴死区屏幕半尺寸 `< 8.0 px` 时，隐藏四角手柄，将该轴边中点手柄沿 `±X / ±Y` 从中心外推 **`12.0 px`** 绘制 `7 × 7 px` 青色耳柄，支持直接从 `0.0` 拉开死区。

| 优先级（高 -> 低） | 命中对象 | 视觉尺寸 | 屏幕命中热区 | 拖拽更新与约束规则 |
| :---: | :--- | :---: | :--- | :--- |
| **0** | 视图平移（`Space + LMB` / `GizmoMode::View`） | 全视口 | `scene_view` 内 | 仅平移编辑器观察相机，不改组件 |
| **1** | `Handle::Offset`（期望偏移锚点 $p^*$） | `10 × 10 px` 菱形 | 欧氏距离 `<= 10.0 px` | `offset = p_world - T_world`（仅 `Active / Inactive` 存活目标生成） |
| **2** | `Handle::DeadZone` 四角手柄（`sx != 0 && sy != 0`） | `8 × 8 px` 方块 | `max(\|dx\|, \|dy\|) <= 10.0 px` | 绕相机中心对称更新 `dead_zone[a] = (2 * (p[a] - C[a]) * sign[a]).max(0.0)` |
| **3** | `Handle::DeadZone` 四边／外推耳柄 | `7 × 7 px` 方块 | `max(\|dx\|, \|dy\|) <= 9.0 px` | 仅更新对应单轴 `dead_zone[a] >= 0.0`，另一轴保持 `before` |
| **4** | `BoundsMin / BoundsMax / BoundsCorner` 四角手柄 | `8 × 8 px` 方块 | `max(\|dx\|, \|dy\|) <= 10.0 px` | 更新世界边界被拖角并实时规范化 `bounds_min <= bounds_max` |
| **5** | `Handle::BoundsEdge` 四边中点手柄 | `7 × 7 px` 方块 | `max(\|dx\|, \|dy\|) <= 9.0 px` | 仅更新单轴世界边界并规范化 `bounds_min[a] <= bounds_max[a]` |
| **6** | 标准变换 Gizmo / `RectTool` | 既有规格 | 既有热区 | 移动或旋转相机实体自身（生成 `SetTransform`） |
| **7** | 场景实体点选 | 包围盒 | 射线／矩形拾取 | 切换 `state.selected` |

### 4.4 修饰键（`Shift` / `Alt`）、实时读数浮签与取消回滚纪律

1. **`Shift` 单轴正交锁定**：拖拽 `Offset`、死区四角或边界四角时，比较相对按下起点位移 $|\Delta x|$ 与 $|\Delta y|$，仅修改较大轴，另一轴严格保持 `before` 原值并绘 `1.0 px` 锁定延长线。
2. **`Alt` 绕中心对称缩放边界**：在 `scene_is_2d == true` 下 `Alt + LMB` 不触发 3D 轨道旋转；拖拽边界手柄期间按住 `Alt`，以按下瞬间边界中心 $M_0 = 0.5(B_{\min, 0} + B_{\max, 0})$ 为对称轴同步更新 `M_0 - h` 与 `M_0 + h`。
3. **实时读数浮签**：拖拽期间在光标右上 `(cursor.x + 12, cursor.y - 24)`（视口内钳制）渲染 `18 px` 等宽胶囊，分别显示 `Offset: (+x, +y)`、`Dead Zone: w × h` 或 `Bounds: [x0, y0]..[x1, y1]`（触发小边界时追加 `[Center Locked]`）。
4. **取消零残留与松手单事务**：拖拽中仅刷新预览且相机 `LocalTransform` 绝对静止；途中按 **`Esc`**、窗口失焦 `Focused(false)` 或切入 `Play` 时立即还原 `before`（**新增事务 `0` 笔，`scene_dirty` 不变**）；左键释放且 `after != before` 时合并提交 **唯一 `1` 笔** `"Adjust Camera Follow 2D"`（`SceneOp::UpdateCameraFollow2D`）。

---

## 5. 键盘矩阵、`200 px` 窄栏预算与 `Play / Pause / Step / Stop` 预览恢复

### 5.1 Inspector 键盘焦点环、草稿回退与单笔撤销矩阵

1. **确定性 `Tab / Shift+Tab` 焦点序**：`Fold_CameraFollow2D` $\to$ `CamFollow2DEnabled` $\to$ `CamFollow2DPinGizmoBtn` $\to$ `CamFollow2DMenuBtn` $\to$ `[CamFollow2DSwitchOrthoBtn]` $\to$ `CamFollow2DTargetPickBtn` $\to$ `CamFollow2DPingBtn` $\to$ `CamFollow2DClearBtn` $\to$ `[CamFollow2DRebindBtn -> CamFollow2DClearMissingBtn]` $\to$ `OffsetX/Y` $\to$ `DeadZoneW/H` $\to$ `DampingX/Y` $\to$ `Fold_CamFollow2DTransitions` $\to$ `SnapOnStart` $\to$ `ModeSmooth/Snap` $\to$ `TeleportDist` $\to$ `Fold_CamFollow2DBounds` $\to$ `BoundsEnabled` $\to$ `BoundsMinX/Y` $\to$ `BoundsMaxX/Y` $\to$ `[NormalizeBoundsBtn]` $\to$ `SetViewBoundsBtn` $\to$ `CamFollow2DAlignNowBtn`（折叠子组与禁用节点自动跳过，越出视口自动滚入）。
2. **数值框与轴标拖数事务**：输入聚焦期屏蔽单键工具快捷键；`Enter` / `Tab` 校验有限值与非负域后提交 `1` 笔事务（非法文本闪红框保留焦点，`0` 笔事务）；按 `Esc` 丢弃草稿还原原值（`0` 笔事务）；轴标 `::axis` 连续拖数松手合并为 `1` 笔事务，中途 `Esc` 零事务回滚。

### 5.2 标准窗口与 `300 / 260 / 200 px` 窄栏零溢出像素预算表

| 控件行类别 | 宽栏 `w >= 300 px`（`inner_w >= 270 px`） | 中窄栏 `260 <= w < 300 px`（`inner_w = 240 px`） | 极限窄栏 `200 <= w < 260 px`（`w = 200` 时 `inner_w = 184 px`） |
| :--- | :--- | :--- | :--- |
| **折叠头 `Fold_CameraFollow2D`** | 固定钮组（箭头+勾选+图标+图钉+`⋮`+间距）`133.5 px`，标题享 `>= 136.5 px` | 固定钮组 `133.5 px`，标题享 `106.5 px` | 图钉自动折入 `⋮` 菜单（固定项缩至 `109.5 px`），标题享 `90.5 px`（安全省略，`⋮` 完整可点） |
| **`Target` 拾取行** | 标签 `96` + 槽 `>= 118` + `[Locate] 20` + `[✕] 20` + 间距 | 标签 `76` + 槽 `111` + `[Locate] 20` + `[✕] 20` + 间距 | `"Target"` 标题置顶独占一行；次行槽 **`136 px`**（中间省略保尾部 `#<id>`）+ `[Locate] 20` + `[✕] 20` + 间距 = `184 px` |
| **双轴数值对**（`Offset` / `Dead Zone` / `Damping` / `Bounds`） | 同行双列：标签 `96` + 双框各 `>= 80.5 px` | 短标题同行双框各 `77 px`；长标题置顶 + 双框各 `117.5 px` | **强制拆分为上下两行单列**（`Offset X`、`Offset Y` 等）：短标题左置 + 单框 `107 px`；长标题置顶 + 单框满宽 `184 px` |
| **`On Target Changed` 分段与单值框** | 标签 `96` + `[Smooth] 81` + `[Snap] 81`；单框 `166 px` | 标题置顶 + 双钮各 `118 px`；单框满宽 `240 px` | 标题置顶 + `[Smooth] 90` + 间距 `4` + `[Snap] 90` = `184 px`；单框满宽 `184 px` |
| **快捷／恢复按钮与摘要卡** | 全宽按钮 `>= 270 px` | 全宽按钮 `240 px` | 全宽按钮 `184 px`，告警与摘要按 `wrap_w = 168 px` 自动多行折行，`overflow_x == 0 px` |

### 5.3 `Play / Pause / Step / Stop` 预览状态流转与逐位恢复契约

- **Edit 态静默铁律**：`!state.is_playing` 下任何参数或手柄修改仅更新 `CameraFollow2D` 字段与 Scene 线框，绝不自动移动相机 `LocalTransform`（仅显式点击 `CamFollow2DAlignNowBtn` 生成 `SetTransform` 事务）。
- **四阶段双视口协同与恢复表**：

| 阶段动作 | ECS 与仿真行为 | `Game` 视口（`view_id == 2`） | `Scene` 视口（`view_id == 0`）与 Inspector 读数 | 撤销栈与 `scene_dirty` |
| :--- | :--- | :--- | :--- | :--- |
| **`Enter Play`** | 取消未决手柄拖拽，快照 `edit_snapshot` 与 `pre_play_dirty`；执行 `begin_play_camera_follow_2d`（`snap_on_start == true` 且目标 `Active` 时首帧零延迟吸附并传播变换）。 | 首帧即呈现就位画面（激活像素完美时执行单向 `PixelGrid2D` 对齐与安全内缩防露底）；**零引导线污染**。 | 切换**只读动态观察模式**：隐藏全部拖拽手柄，实时绘制 `continuous_center_xy`、动态死区、溢出矢量 $\Delta_{\text{req}}$ 及最近 `90` 个固定步的淡青渐隐轨迹折线。 | 编辑事务栈移存 `edit_transactions`，挂载空运行临时栈。 |
| **`Pause`** | `sim_tick_active == false`，固定步与 `PostUpdate` 执行 **`0` 次**，`continuous_center_xy` 逐 bit 冻结。 | 画面与 `PixelGrid2D (left, top)` 绝对静止，零亚像素漂移。 | 允许自由平移缩放观察相机检视冻结瞬间的死区余量与像素采样框偏差。 | 禁用编辑撤销，不改 `edit_transactions`。 |
| **`Step`** | 调用 `app.tick_fixed_once()` 精确推进 **`1 × fixed_dt`**（含物理写回、固定步阻尼、脚本与同帧 `PostUpdate` 瞬移）。 | 精确前移 `1` 个固定步画面。 | 死区中心与轨迹点前移 `1` 步；Inspector 底部运行态只读栏实时刷新 `Continuous XY` 与 `PixelGrid (left, top)`。 | 仅作用于仿真世界。 |
| **`Stop`** | 置 `session_playing = false`，清空轨迹缓冲与全部运行态单次告警门闩；从 `edit_snapshot` 重建全部实体，**100% 逐 bit 还原**相机 `LocalTransform`（含 `X/Y/Z`、旋转、缩放）与 `CameraFollow2D` 作者字段。 | 恢复编辑态原机位画面，零残留。 | 恢复编辑态原坐标引导线与三组可交互手柄。 | 经 `rebind_scene_entities` 重绑插回 `edit_transactions`，恢复 `scene_dirty = pre_play_dirty`，`Ctrl+Z / Ctrl+Y` 立即可用。 |

---

## 6. 映射 `CF-01 ~ CF-06` 的可复现走查清单（`CF-UE-01 ~ CF-UE-10`）

### 6.1 标准无窗口复现与磁盘零残留命令

全部验证临时文件限定写入 `tmp/docs-artifacts/testing-batches/camera-follow-2d/`，严禁污染 `docs/`，验证归档后立即清理大体积抓图与临时构建目录：

```powershell
$ErrorActionPreference = 'Stop'
$proof = 'tmp/docs-artifacts/testing-batches/camera-follow-2d'
New-Item -ItemType Directory -Force -Path $proof | Out-Null

python scripts/check-arch.py
npm run check:asset-meta
cargo test --locked -p me-base -p me-render -p me-scene -p me-script -p me-editor -p me-player
cargo build --locked --release -p me-editor -p me-player

.\target\release\me-editor.exe --nographics --verify-camera-follow-2d "$proof/editor" | Tee-Object "$proof/editor.log"
.\target\release\me-player.exe --project assets/camera-follow-2d --scene scenes/Case01_DeadZoneDamping.mscene.ron --width 1280 --height 720 --frames 30 --headless-capture "$proof/p1280_case01_f30.png"
.\target\release\me-player.exe --project assets/camera-follow-2d --scene scenes/Case01_DeadZoneDamping.mscene.ron --width 1024 --height 768 --frames 30 --headless-capture "$proof/p1024_case01_f30.png"
.\target\release\me-player.exe --project assets/camera-follow-2d --scene scenes/Case02_BoundsClampAndCenter.mscene.ron --width 1280 --height 720 --frames 20 --headless-capture "$proof/p1280_case02_f20.png"
.\target\release\me-player.exe --project assets/camera-follow-2d --scene scenes/Case02_BoundsClampAndCenter.mscene.ron --width 1024 --height 768 --frames 20 --headless-capture "$proof/p1024_case02_f20.png"
```

### 6.2 逐项界面交互与 `CF-01 ~ CF-06` 定量真值走查矩阵

（表中连续坐标绝对误差容差 `<= 1e-5`，`PixelGrid2D (left, top)` 整数纹素容差 `== 0`，Editor `Game` 世界槽与 `me-player` 同帧 RGBA8 `max_diff == 0`。）

| 走查编号 | 映射真值 | 复现步骤 | 视觉与定量通过判据 |
| :--- | :--- | :--- | :--- |
| **`CF-UE-01`** | 创建预设、准入拦截与 `CF-05` 透视跳过 | 1) 执行 `CreateCameraFollow2DBtn` 新建跟随相机并 `Ctrl+Z / Ctrl+Y`；<br/>2) 选中无 `Camera3D` 精灵检查 `Add2D_CameraFollow`；<br/>3) 打开 `Case05_LegacyPerspective` 运行 `60` 帧，Stop 后点击 `CamFollow2DSwitchOrthoBtn` 并 `Ctrl+Z`。 | 1) 单笔事务创建正交相机+默认 `CameraFollow2D` 并自动切 Scene 2D；<br/>2) 无相机实体置灰显示 `"Requires a Camera component"`，宿主 `Camera3D` 禁误删；<br/>3) 透视相机 `F0..F60` 位姿逐 bit 不变、仅报 `1` 次 `NonOrthographicCameraFollow`，Scene 显示琥珀签；一键切正交后立现四层引导线，`Ctrl+Z` 单步还原。 |
| **`CF-UE-02`** | 手柄优先级、修饰键、`Esc` 回滚与对齐 | 1) 测试零死区 `12 px` 外推耳柄及 `p*` 与死区角重合点击；<br/>2) `Shift` 拖 `Offset` 途中按 `Esc`（另测失焦 `Focused(false)`）；<br/>3) 拖死区角至 `[3.0, 1.5]` 松手并 `Ctrl+Z / Ctrl+Y`；<br/>4) 相机位于 `(-2.0, 1.5, 10.0)` 改 `offset = [1.0, -0.5]`，点击 `CamFollow2DAlignNowBtn` 并 `Ctrl+Z`。 | 1) 重合点优先命中 `Handle::Offset`（`1 > 2 > 3 > 4 > 5 > 6`），零死区耳柄顺滑拉开；<br/>2) `Shift` 锁定单轴，`Esc` 与失焦均 `0` 事务、`scene_dirty` 不变还原 `before`；<br/>3) 松手仅记 `1` 笔 `"Adjust Camera Follow 2D"`；<br/>4) Edit 改 `offset` 相机不动，点对齐钮记 `1` 笔 `SetTransform` 保 `Z = 10.0` 吸附，`Ctrl+Z` 退回原位。 |
| **`CF-UE-03`** | **`CF-02` + `CF-02b`**（大边界钳制、小边界居中、防露底） | 1) 打开 `Case02_BoundsClampAndCenter`（`[-8, -1]..[12, 3]`，视野 `10 × 5.625`），核验 Scene 第 1 层锁定线、Inspector 摘要、`Alt` 对称拖界及反向区间 `Normalize Bounds`；<br/>2) 运行 `F0..F50` 核对真值，并跑 `CF-02b` `[0.01, -1]..[20.02, 3]`。 | 1) Scene 绘 `Y = 1.00` 亮琥珀锁定线与 `Center Locked Y` 徽标，Inspector 显示 `"Small Bounds (Y): span 4 u < view 5.625 u · Y locked to midpoint 1"`；<br/>2) `F0=(0, 1)/(-160, 122)`，`F10=(3.61777, 1)/(-44, 122)`，`F15..F20=(7, 1)/(64, 122)`，`F30->F31` 由 `(7, 1)/(64, 122)` 零延迟脱离至 `(6.84648, 1)/(59, 122)`，`F46..F50=(-3, 1)/(-256, 122)`；<br/>3) `CF-02b` 左右极限 `left == 1` 与 `left == 320`，`0` 纹素露底。 |
| **`CF-UE-04`** | **`CF-01`**（死区、阻尼与单向像素取整防停滞） | 打开 `Case01_DeadZoneDamping`（`dead_zone = [2, 1]`，`damping = [0.10, 0.10]`，`320×180 @ 32 PPU`）运行 `F0..F150`。 | `F0..F10`: `0.00000 (-160, 90)`；`F11`: `0.01535 (-160, 90)`；`F12`: `0.04370 (-159, 90)`；`F15`: `0.18824 (-154, 90)`；`F30`: `1.46828 (-113, 90)`；`F60`: `4.44874 (-18, 90)`；穿透停滞区 `F70 (-3, 90) -> F75 (-1, 90) -> F81..F82 (-1 -> 0, 90) -> F150 = 5.0_f32 (0, 90)`。 |
| **`CF-UE-05`** | **`CF-03`**（超阈值瞬移与 `Smooth` / `Snap` 切镜） | 运行 `Case03_SwitchSmooth` 与 `Case03_SwitchSnap`（`teleport_distance = 8.0`，`F5` 单步移 `13 m`，`F10` `onUpdate` 改绑 `Target_B(-6, 0)`）。 | `F0..F4 = +2.0 (-96, 90)`；`F5..F9 = +7.0 (64, 90)`；`F10` 切镜帧：`Smooth` 保持 `+7.0 (64, 90)` 零跳变（`F11 = +5.15778 (5)`、`F15 = +0.21518 (-153)`、`F21..F30 = -3.0 (-256)`），`Snap` 在 `F10` 同帧 `PostUpdate` 立即吸附 `-3.0 (-256, 90)` 零撕裂。 |
| **`CF-UE-06`** | **`CF-04`**（四态重绑、防自绑与丢失冻结／`Undo` 重连） | 1) 测试搜索拾取弹窗自绑／子孙行灰禁 `"Self / Child of Camera"` 及 `[Locate]` 跳转；<br/>2) Edit 态删目标核验 `Missing(#id)`、`!Follow` 微章、`Rebind` 与 `Ctrl+Z` 自动重连；<br/>3) 运行 `Case04_TargetLifecycle` 分支 `4A`（失活）与 `4B`（销毁）`F0..F60`。 | 1) 自绑与子孙在弹窗及拖拽中 100% 拦截；<br/>2) 删目标保留 `Missing(stable_id)`（绝不变 `Unassigned`），显示 `!Follow` 与恢复卡，`Ctrl+Z` 自动重连消警；<br/>3) 运行态 `F21..F30` 连续 10 帧冻结于 `cx = 0.55276 (-142, 90)`（`4A` `0` 告警，`4B` 仅 `1` 次 `CameraFollowTargetMissing`），`F31` 恢复后平滑推进 `0.63677 (-140) -> F40 1.46828 (-113) -> F60 3.44931 (-50)`。 |
| **`CF-UE-07`** | **`CF-05`**（旧相机零回归与双视口隔离） | 运行 `Case05_LegacyOrtho` 与既有 `sprite-atlas-pixel-perfect` 场景；在 `Case02` 同开 `Scene` 与 `Game`（同时开启 `show_gizmos` 与 `game_show_gizmos`）。 | 旧正交相机恒保 `[-1.25, +0.75, 10.0] / (-200, 114)` 且 RGBA8 零差异；`Scene` 四层引导线清晰无圆角裁剪，`Game` 与 `me-player` 严格零线框污染。 |
| **`CF-UE-08`** | **`CF-06`**（`Play -> Pause -> Step -> Stop` 恢复闭环） | 打开 `Case06_EditorLifecycle`（初态 `(-2.0, +1.5, 10.0)`）：Edit 改 `damping = [0.10, 0.10]` -> `Play` -> `Pause` 5 帧 -> `Step` 15 次 -> 试拖手柄并改 `offset` -> `Stop` -> `Ctrl+Z / Ctrl+Y`。 | `Play` 首帧吸附 `(0, 0, 10)`，`Pause` 零漂移，`Step #11 = (0.01535, 0, 10)`、`Step #15 = (0.18824, 0, 10)`，运行期手柄拒拖；`Stop` 逐 bit 还原 `(-2.0, +1.5, 10.0)`、`offset = [0, 0]`、`damping = [0.10, 0.10]`、`pre_play_dirty` 与栈深 `1 / 0`，`Ctrl+Z / Ctrl+Y` 精确往返。 |
| **`CF-UE-09`** | 双分辨率像素完美缩放不变性 | 对比 `1280×720`（`4×` 满幅）与 `1024×768`（`3×` + 黑边 `[32, 114]`）下 `Case01 F30` 与 `Case02 F20` 的双端输出。 | 两分辨率下 `(cx, cy)` 与 `PixelGrid2D` 100% 恒等，黑边纯黑 `(0, 0, 0)` 且边缘 `0` 纹素露底，Editor `Game` 世界槽与 `me-player` `max_diff == 0`。 |
| **`CF-UE-10`** | `200 px` 极窄栏、键盘焦点与归档保真 | 将窗口设为 `880×640` 并收窄 Inspector 至 `200 px`，遍历 `Tab / Esc` 与保存重开，运行门禁脚本。 | `200 px` 下双轴拆单列、`overflow_x == 0 px`、全控件可点；保存重开字段与 `.meta` GUID 不变；新增模块均 `<= 450` 行且 `controls.rs < 1000` 行通过 `check-arch.py`。 |
