# 2D 单向平台（OneWayPlatform2D）配置与 Scene 法向示意 UE 规格

- **任务编号**：`task_1756103d`（前置界面 UE 设计与实现后走查基准）
- **正式系统规格**：[physics-2d-one-way-platform.md](physics-2d-one-way-platform.md)（`task_b9d326eb`，Phase 2C）
- **关联界面基线**：[physics-2d-ue.md](physics-2d-ue.md) · [physics-2d-joints-ue.md](physics-2d-joints-ue.md) · [tilemap-grid-and-rendering.md](tilemap-grid-and-rendering.md) · [unity-editor-alignment.md](unity-editor-alignment.md) · [canvas-render-modes-and-input-ue.md](canvas-render-modes-and-input-ue.md)
- **源码衔接锚点**：[physics_2d.rs](../../crates/me-editor/src/physics_2d.rs) · [form.rs](../../crates/me-editor/src/physics_2d/form.rs) · [focus.rs](../../crates/me-editor/src/physics_2d/focus.rs) · [wireframe.rs](../../crates/me-editor/src/physics_2d/wireframe.rs)（遵守 `scripts/check-arch.py` 单文件 `<= 600` 行门禁）

---

## 1. 设计范围、模块门禁切分与创建挂载入口

### 1.1 核心交互闭环与单文件 `<= 600` 行切分

围绕上游规格“**声明式 `OneWayPlatform2D` 绑定同实体实心 2D 碰撞体、余向量逆转置世界法向、三态流形过滤、运行期瞬态下穿零落盘**”四项契约，在既有 `Physics 2D` 检视器与 `Scene · 2D` 线框体系上补齐以下闭环：
1. **快捷创建与防重挂载**：支持菜单一键创建带单向组件的静态平台，以及在任意含 `Collider2D` 或 `TilemapCollider2D` 的实体上挂载 `OneWayPlatform2D`。
2. **直觉化方向配置与冲突自愈**：在 `Inspector` 提供 `Local Up` 四向预设、`Surface Arc (°)` 滑条、`Max Penetration` 步进框、实时世界法向读数，以及针对传感器冲突（`is_sensor == true`）和缺失碰撞体的一键修复入口。
3. **Scene 2D 缩放无关法向扇弧线框**：直观区分正常启用实心单向态、旋转／镜像顶棚态、组件禁用虚线态、传感器冲突琥珀态与 Play 期暂时下穿脉冲态。
4. **单笔可撤销编辑、`200 px` 极窄栏与双端确定性复原**：连续滑条拖拽合并为单笔场景事务，全面兼容 `< 260 px` 与 `< 220 px` 极窄栏折行，保障 `Play -> Pause -> Step -> Stop` 零运行态残留。

鉴于现有 [physics_2d.rs](../../crates/me-editor/src/physics_2d.rs) 已达 `494` 行，严禁向其继续堆叠单向平台表单与线框代码，按表 1-1 拆入独立子模块：

| 新增或扩展模块路径 | 行数上限 | 核心职责边界 |
| --- | --- | --- |
| `crates/me-editor/src/physics_2d/one_way_form.rs` | `<= 280` 行 | 构建 `P2FoldOneWay` 折叠卡片、`Local Up` 双轴输入与四向预设、`Surface Arc (°)` 滑条、`Max Penetration` 输入、有效世界法向只读摘要、六态碰撞体诊断恢复卡、Play 态下穿遥测及 `200 px` 窄栏堆叠布局。 |
| `crates/me-editor/src/physics_2d/one_way_gizmo.rs` | `<= 260` 行 | 调用与 `me_physics` 同源的余向量逆转置公式在 `Scene · 2D` 绘制阻挡基座、单位外法向箭头 $\hat{\mathbf{n}}_p$ 与 $\pm \tfrac{1}{2}\text{surface\_arc\_deg}$ 允许支撑扇弧，处理五态色彩／虚实线切换与视口裁剪。 |
| `crates/me-editor/src/physics_2d.rs`（轻量接入） | 总行数 `<= 540` 行 | 在 `has_physics` 与 `Field` 中注册单向平台字段键及 `SliderBefore` 瞬态合并备份，委托 `one_way_form` 与 `one_way_gizmo` 渲染。 |
| `crates/me-editor/src/headless_canvas/physics_one_way.rs` | `<= 420` 行 | 承载无头校验入口，覆盖创建挂载、参数消毒、传感器冲突自愈、旋转镜像线框投影、单事务撤销、`200 px` 窄栏几何与 `S1 ~ S8` 固定步真值断言。 |

### 1.2 自绘 UI 与线框三条强制实现铁律

1. **装饰子节点冒泡与视口线框透传**：Inspector 所有复选框、方向预设与修复按钮内部图标／文本节点命名必须含 `"::"`（如 `"P2OneWayPreset_Up::lbl"`），确保点击命中冒泡至父按钮；`Scene · 2D` 生成的所有单向基座、箭头与扇弧图元命名统一采用 `"scene_view::one_way_gizmo"`（`overlay: true`），完全透传鼠标点击与框选，不拦截底层 Sprite 拾取或 Transform 手柄拖拽。
2. **细线段显式 `corner_radius: 0.0`**：沿用 [wireframe.rs](../../crates/me-editor/src/physics_2d/wireframe.rs) 契约，所有 `1 px ~ 2 px` 线框段与箭头翼面板必须显式设置 `corner_radius: 0.0`，防止 `SDF_UI_WGSL` 默认 `6.0` 圆角丢弃细线片元。
3. **视口隔离与余向量逆转置同源铁律**：
   - 单向平台法向与扇弧线框**仅在 `Scene · 2D` 渲染**，`Scene · 3D`、`Game` 视口与独立 `me-player` 画面严禁出现任何物理辅助线。
   - 编辑器计算世界支撑外法向 $\hat{\mathbf{n}}_p$ 必须直接调用 `me_physics` 公开的余向量变换函数（$g_x = \operatorname{sign\_nz}(s_x)/\max(|s_x|, 10^{-4})$，$g_y = \operatorname{sign\_nz}(s_y)/\max(|s_y|, 10^{-4})$），**严禁直接将局部法向乘切向量缩放矩阵 $(s_x u_x, s_y u_y)$**，确保非均匀缩放与父子镜像节点下视觉箭头与 Rapier 接触钩子法向 `100%` 重合。

### 1.3 创建与组件挂载入口

在顶栏菜单、Hierarchy 右键菜单与 Inspector `+ Add Component` 中同步提供以下入口（`Play / Pause` 态全部置灰禁用）：

| 触发位置 | 菜单文案 | 固定 Action ID | 默认生成结构与单事务规则 |
| --- | --- | --- | --- |
| `GameObject > 2D Object`<br/>Hierarchy 右键 `2D Object` | `Physics One-Way Platform` | `Menu_Create2DOneWayPlatform` | 单笔 `TransactionBatch` 创建可见纯色 Sprite 平台对象（初始局部缩放 `(4.0, 0.4, 1.0)`），默认挂载 `RigidBody2D::Fixed`、`Collider2D::Cuboid { half_extents: [0.5, 0.5] }`（`friction = 0.8, restitution = 0.0`）与 `OneWayPlatform2D::default()`；自动选中新实体、展开组件并切入 `Scene · 2D`。单次 `Ctrl+Z` 完整移除整组对象。 |
| `Component > Physics 2D`<br/>`Add Component > Physics 2D` | `One-Way Platform 2D` | `P2Add_OneWayPlatform2D` | • 未选中实体时置灰并提示 `Select an object`；同实体已挂载 `OneWayPlatform2D` 时置灰并提示 `Already added`（每实体限挂 `1` 个）。<br/>• 支持挂载在已有 `Collider2D`、`TilemapCollider2D` 或纯 `LocalTransform` 实体上（不强制自动改写已有碰撞体形状；若暂未挂碰撞体则在面板内提供一键补挂按钮）。单笔事务提交，单次 `Ctrl+Z` 移除组件。 |

---

## 2. Inspector 字段、碰撞体有效性诊断与可撤销编辑规范

### 2.1 `OneWayPlatform2D` 折叠面板布局（`P2FoldOneWay`）

组件面板紧接在 `Collider 2D`（或 `Tilemap Collider 2D`）下方、`+ Add Component` 上方渲染，复用 `component_header_checkable`（标题左侧复选框绑定 `enabled`，右侧 `[⋮]` 菜单 `P2OneWayMenu` 提供 `Reset`、`Flip Local Up (180°)`、`Remove Component`）：

```text
▾ [✓] One-Way Platform 2D (P2FoldOneWay)                                    ⋮
  Local Up                [ X  0.00      ] [ Y  1.00      ]
  Direction Presets       [ Up ] [ Down ] [ Left ] [ Right ]
  Effective World Up      (-0.50, +0.87) · Angle 120.0°     (Read-only summary)
  Surface Arc (°)         [════════●═════] [ 120.0        ] (±60.0° · cos 0.50)
  Max Penetration (m)     [ 0.08                          ]
  Runtime Status          Active · Supporting 1 body · Pass-through: 0 (Play 态)
```

### 2.2 字段定义、固定控件 ID、校验与运行时消毒提示全表

| 字段或控件行 | 固定控件键 / ID | 默认值与合法值域 | 交互行为、输入拦截与手写 RON 消毒回退提示 |
| --- | --- | --- | --- |
| 折叠头开关 `Enabled` | `P2FoldOneWay`<br/>`P2OneWayEnabled`（Play 态 `::readonly`） | `true` | Edit 态切换产生 `1` 条场景事务。置 `false` 时保留下方全部参数值，主体降为只读灰显，运行期移除 `MODIFY_SOLVER_CONTACTS` 退化为标准双向实心碰撞，Scene 法向扇弧切为暗灰虚线。 |
| `Local Up`（局部支撑外法向） | `P2OneWayUpRow`<br/>`CanvasEdit_P2_OneWayUp_0` (`X`)<br/>`CanvasEdit_P2_OneWayUp_1` (`Y`) | `[0.0, 1.0]`<br/>分量有限且 $\|\mathbf{u}\| \ge 10^{-5}$ | • 双轴成组草稿（在 `X` 与 `Y` 间按 `Tab` 切换保留草稿，失焦或按 `Enter` 整组校验提交 `1` 条事务，归一化写入单位向量）。<br/>• 输入非有限字符报错 `"Enter a finite number"`；双轴输入近似零向量（$\|\mathbf{u}\| < 10^{-5}$）按 `Enter` 拦截留焦并标红框报错 `"Local Up cannot be zero"`。<br/>• 手写 `.mscene.ron` 注入零向量或 `NaN` 触发上游 `sanitized()` 回退 `[0.0, 1.0]`（去重记 `InvalidOneWayNormal2D`）时，字段下方显示灰琥珀提示：`"Runtime uses (0, 1) · enter a non-zero vector to repair"`。 |
| `Direction Presets`（四向快捷预设） | `P2OneWayPreset_Up` (`[0, 1]`)<br/>`P2OneWayPreset_Down` (`[0, -1]`)<br/>`P2OneWayPreset_Left` (`[-1, 0]`)<br/>`P2OneWayPreset_Right` (`[1, 0]`) | 单击即写对应正交单位向量 | 若当前归一化 `local_up` 与某预设误差 `< 1e-4` 则对应按钮呈选中高亮态 `pk::SEL`；点击不同预设生成 `1` 条事务（相同预设无变更零事务）。 |
| `Effective World Up` | `P2OneWayWorldNormal::lbl` | 只读实时派生文本 | 按当前实体 `WorldTransform` 实时显示 `(<nx>, <ny>) · Angle <deg>°`；当 $n_y < -0.7$ 时附加 `[Inverted Ceiling]` 标签，辅助策划即时确认镜像或倒转顶棚方向。 |
| `Surface Arc (°)`（允许支撑扇区全角） | `P2OneWayArcRow`<br/>`Slider_P2OneWayArc`<br/>`CanvasEdit_P2_OneWayArc_0` | `120.0°`<br/>闭区间 **`[1.0, 180.0]`** | • 滑条与数值框双向同步，下方次级灰字显示半角与余弦阈值：`Half-angle ±<half>° · dot >= <cos>`。<br/>• 数值框输入 `< 1.0` 或 `> 180.0` 按 `Enter` 拦截提示 `"Surface Arc must be between 1 and 180"`；手写越界场景显示 `"Runtime uses <clamped>° · enter 1..180 to repair"`。 |
| `Max Penetration (m)`（最大初始等效穿透） | `P2OneWayPenRow`<br/>`CanvasEdit_P2_OneWayPenetration_0` | `0.08`<br/>闭区间 **`[0.0, 4.0]`** | 支持键入与标签横向拖拽微调（步进 `0.01 m`）；输入 `< 0.0` 或 `> 4.0` 按 `Enter` 拦截提示 `"Max Penetration must be between 0 and 4"`；手写越界场景显示运行时钳制提示。 |
| `Runtime Status`（仅 Play / Pause 态显示） | `P2OneWayTelemetry::lbl` | 只读运行遥测行 | 读取 `PhysicsWorld2D` 实时显示钩子挂载状态与当前对该平台生效的 `PassThroughTable2D` 豁免计数（如 `"Pass-through active: 1 actor"`）。 |

### 2.3 六类碰撞体有效性诊断与一键修复矩阵

严格对齐上游规格 §1.3 有效碰撞体范围，在 `P2FoldOneWay` 面板顶部实时检视同实体碰撞体配置并给出非阻塞自愈引导：

| 同实体碰撞体与层级状态 | Inspector 诊断呈现 | 运行时物理行为 | 一键修复动作（单笔 `SceneTransaction`） |
| --- | --- | --- | --- |
| **1. 启用态实心 `Collider2D`**（`enabled: true, is_sensor: false`） | 正常激活态，无告警条。 | 挂载 `MODIFY_SOLVER_CONTACTS`，单向支撑与 `CollisionEvent2D` 生效。 | 无需修复。 |
| **2. 启用态实心 `TilemapCollider2D`**（`enabled: true, is_sensor: false`） | 次级青色说明 `P2OneWayTilemapHint`：`"Shared across all solid Tilemap chunks"`。 | 所有瓦片分块均挂载单向钩子，跨分块滑行由 `Overlaps` 保持零接缝抖动。 | 无需修复。 |
| **3. 传感器冲突（同实体任一碰撞体 `is_sensor == true`）** | 醒目琥珀警告卡 `P2OneWaySensorWarn`（边／字 `pk::WARN` `#F5A524`）：`"⚠ Collider is Trigger Sensor — One-Way solid blocking is ignored (Trigger events stay two-sided)."` | `ActiveHooks::empty()`，保留双向 `TriggerEvent2D`；Console 按实体去重记 `1` 条 `OneWayOnSensorIgnored`。 | 提供 **`[Disable Is Trigger]` (`P2OneWayConvertSolidBtn`)**：点击后将同实体碰撞体 `is_sensor` 置 `false`，当帧恢复实心单向阻挡。 |
| **4. 缺失 2D 碰撞体（无 `Collider2D` 且无 `TilemapCollider2D`）** | 琥珀提示卡 `P2OneWayMissingColWarn`：`"⚠ Add a solid Collider 2D or Tilemap Collider 2D to enable one-way collision."` | 静默保留组件数据，不注册 Rapier 句柄，零报错。 | 提供 **`[Add Box Collider 2D]` (`P2OneWayAddBoxColBtn`)**：点击为当前实体补挂默认实心 `Collider2D::Cuboid`。 |
| **5. 碰撞体 `enabled == false` 或实体失活（`!is_active`）** | 次级灰字 `P2OneWayStandby`：`"Standby · Collider disabled or GameObject inactive in Hierarchy"`。 | 不生成物理句柄，保留作者配置值。 | 启用碰撞体或激活实体后自动生效。 |
| **6. 碰撞体几何非法或世界缩放退化（`collider_issue`）** | 沿用既有 `P2ColliderIssue` 红字报错。 | 剔除无效碰撞体与线框。 | 在 `Collider 2D` 或 `Transform` 中修复尺寸／缩放后即时恢复。 |

### 2.4 单笔事务合并与撤销／重做状态机

1. **离散动作单步成栈**：挂载／移除 `OneWayPlatform2D`、勾选 `Enabled`、点击四向预设、`[⋮] > Flip Local Up (180°)`、点击 `[Disable Is Trigger]` 或 `[Add Box Collider 2D]`、回车／失焦提交合法数值，每次操作精确向 `TransactionLog` 推入 **`1` 条**事务；值未变化或输入非法被拦截时产生 **`0` 条**事务且不改 `scene_dirty`。
2. **连续滑条与拖拽微调合并**：按住拖动 `Slider_P2OneWayArc` 或拖拽 `Max Penetration` 标签期间，缓存按下前快照 `one_way_before: OneWayPlatform2D` 并每帧直接写 ECS 驱动 Scene 扇弧实时张合；`PointerUp`（若终值 $\ne$ 初值）先还原 `one_way_before` 再提交 **`1` 条**合并事务；拖动中途按 `Esc`、窗口失焦或进入 `Play` 时立即写回 `one_way_before`，撤销栈 `+0`、脏标不变。
3. **撤销后当帧物理唤醒**：执行 `Ctrl+Z` / `Ctrl+Y`（含撤销删除带 `OneWayPlatform2D` 的整棵平台实体）后，当帧同步触发 `PhysicsWorld2D::synchronize` 更新 `ActiveHooks`、重算 $\hat{\mathbf{n}}_p$ 并强制 `wake_up(true)` 相邻接触刚体。

---

## 3. `200 px` 极窄栏响应式布局与 `Play / Pause / Step / Stop` 反馈

### 3.1 三档宽度（`>= 300 px` / `260–299 px` / `200–259 px`）自适应规则

严格复用 [form.rs](../../crates/me-editor/src/physics_2d/form.rs) 响应式断点，确保在 `880 × 640` 小窗及手动缩至 **`200 px`** 逻辑宽度的 `Inspector` 下全部控件完整可点、负号与小数零截断：

| 控件区域 | 宽栏态（`iw >= 300 px`） | 紧凑态（`260 <= iw < 300 px`） | 极窄栏态（`200 <= iw < 260 px`） |
| --- | --- | --- | --- |
| 属性标题与输入框 | 左 `126 px` 标签 + 右控件单行并排 | 左 `100 px` 标签 + 右控件并排 | 标签上移独占整行；下方控件占满 `100%` 内容净宽（`>= 176 px`） |
| `Local Up` 双轴输入 | `X` 与 `Y` 输入框单行双列并排 | `X` 与 `Y` 单行紧凑并排 | • `220 <= iw < 260 px`：`X / Y` 双列占满整行；<br/>• **`200 <= iw < 220 px`**：自动拆为上下独立两行（`P2OneWayUpRow` 与 `P2OneWayUpRowY`），每框高 `24 px`，完整容纳负号与多位小数 |
| `Direction Presets` 四向按钮 | 单行四列：`[Up] [Down] [Left] [Right]` | 单行四列紧凑间距 | **自动折为 `2 × 2` 双行网格**：首行 `[Up] [Down]`、次行 `[Left] [Right]`，每枚按钮宽 `>= 84 px`、高 `22 px` |
| `Surface Arc (°)` 滑条＋输入 | 滑条与 `56 px` 数值框同行 | 滑条压缩占比 + `52 px` 数值框同行 | **上下双行**：首行全宽 `Slider_P2OneWayArc`，次行全宽 `CanvasEdit_P2_OneWayArc_0` + 次行折行半角说明 |
| 冲突诊断卡与修复按钮 | 提示文案自动折行 + 底部修复按钮 | 同左 | 按 `iw - 22.0` 逐词折行，`[Disable Is Trigger]` / `[Add Box Collider 2D]` 独占全宽 `24 px` 行，面板纵向滚动完整可达 |

### 3.2 `Play / Pause / Step / Stop` 运行生命周期协同

| 会话模式 | Inspector 面板表现 | Scene 2D 法向扇弧线框与运行反馈 | 数据与快照保证 |
| --- | --- | --- | --- |
| **`Edit` 编辑态** | 全部启用态控件可编辑、可撤销。 | 实时跟随 `Transform` 旋转、位移与正负缩放重绘法向箭头与扇弧。 | 仅持久化 `OneWayPlatform2D` 四个作者字段；未挂载实体 `.mscene.ron` 零新增字段。 |
| **`Play` 运行态** | 面板顶部提示 `Read-only while playing`，所有开关、输入框与预设切 `::readonly` 锁定；底部展开 `P2OneWayTelemetry::lbl`。 | 随运动学旋转／移动平台实时更新位姿；当有角色对该平台触发 `allowOneWayPassThrough` 处于豁免／重叠保持期间，扇弧即时切换为琥珀脉冲虚线。 | 编辑点击不产生任何事务；脚本异常时 `StagedOp` 整批回滚。 |
| **`Pause / Step`** | 保持只读，提示 `Paused · Step advances one fixed tick`。 | `Pause` 冻结位姿与 `remaining_sec` 倒计时；每点一次 `Step` 精确推进 `1` 个固定步（`1/60 s`）并同步刷新遥测与线框状态。 | 便于逐帧核查第 `151` 步休眠唤醒下穿与第 `181` 步脱离回收。 |
| **`Stop` 停止还原** | 解除只读锁，隐藏运行遥测行，立即恢复可编辑。 | 彻底销毁 `PassThroughTable2D`、流形状态与物理事件，线框与位姿当帧还原至进入 `Play` 前状态。 | 完整恢复 `edit_snapshot`、选中项、干净／预脏 `scene_dirty` 及 `Undo / Redo` 栈。 |

---

## 4. `Scene · 2D` 单向法向扇弧线框、旋转镜像与禁用状态规范

### 4.1 几何构造与缩放无关屏幕像素尺度

在 [wireframe.rs](../../crates/me-editor/src/physics_2d/wireframe.rs) 绘制完基础碰撞体轮廓后，对满足可见性条件（当前选中实体，或开启顶栏 `Gizmos` 时的场景内激活实体）且挂载 `OneWayPlatform2D` 的对象叠加单向示意符号：

```text
                n_p = normalize(R(θ_w) · [g_x u_x, g_y u_y])
                           ▲  (主法向箭头 36 px)
                          /|\
                 -θ_max  / | \  +θ_max   (允许支撑扇弧 R = 26 px, 全角 surface_arc_deg)
                    `.  /  |  \  .'
                      `─── ● ───'        (切向实心阻挡基座 16 px, 锚定碰撞体有效中心)
             ┌──────────────────────────┐
             │     Deck_Flat (Box)      │  <-- 基础碰撞体轮廓 (#57E389 实线)
             └──────────────────────────┘
                           ▲
                    下方背向进入放行 (FORBIDDEN)
```

1. **有效锚点定位**：
   - 挂载 `Collider2D` 时：取 `effective_collider_2d(collider, local, world)` 的世界中心 `effective.center`；
   - 挂载 `TilemapCollider2D` 时：取该瓦片层所有非空实心分块的世界合并 `AABB` 中心（若当前为空瓦片层则回退实体世界原点）。
2. **恒定屏幕逻辑像素尺寸（自适应视口缩放）**：
   - 将世界锚点投影至 `Scene · 2D` 屏幕像素坐标 $\mathbf{p}_0 = (x_0, y_0)$，并将世界单位法向 $\hat{\mathbf{n}}_p = (n_x, n_y)$ 映射为屏幕空间单位方向 $\mathbf{d}_s = (n_x, -n_y)$（屏幕 $+Y$ 向下）；
   - **切向阻挡基座**：过 $\mathbf{p}_0$ 沿垂直方向 $(-\mathbf{d}_s.y, \mathbf{d}_s.x)$ 绘制长 **`16.0 px`** 短横杠；
   - **主法向箭头**：自 $\mathbf{p}_0$ 沿 $\mathbf{d}_s$ 延伸 **`36.0 px`** 至尖端 $\mathbf{p}_{\text{tip}}$，两侧绘长 **`7.0 px`**、后掠角 `30°` 的箭头翼；
   - **允许支撑扇弧（$\pm \theta_{\max}$）**：以 $\mathbf{p}_0$ 为圆心、半径 **`26.0 px`**，在 $[\phi_0 - \theta_{\max},\; \phi_0 + \theta_{\max}]$ 区间以 `16` 段折线绘制圆弧及两条起止半角边界射线（其中 $\theta_{\max} = \frac{\pi}{360}\cdot\text{surface\_arc\_deg}$），全部线段经 `clip_segment` 裁剪于 `Scene · 2D` 矩形内。

### 4.2 五种状态的线型、色彩与旋转／镜像表现矩阵

| 状态类别 | 触发条件 | 基础碰撞体轮廓 | 单向主箭头与扇弧视觉样式 | 典型旋转／镜像方向核验 |
| --- | --- | --- | --- | --- |
| **1. 正常启用态** | `ow.enabled == true` 且具启用实心碰撞体（`is_sensor == false`） | `SOLID` `#57E389` 实线（选中 `2 px` / 常态 `1 px`） | • 主箭头与基座：`#57E389` **实线**（选中 `2.0 px` / 常态 `1.2 px`）；<br/>• 扇弧与半角边线：`[0.34, 0.89, 0.54, 0.72]` **实线**（`1.0 px`）。 | 水平平台 `local_up = [0, 1]` 箭头垂直指向上方 `(0, +1)`，张开 `±60°` 翠绿扇区。 |
| **2. 旋转与镜像态** | 实体或父链含 Z 轴旋转、负缩放镜像或非均匀缩放 | 随有效几何旋转／缩放 | 样式同正常启用态，方向严格按余向量逆转置公式实时偏转。 | • 绕 Z 旋转 `+30°`（`Deck_Slope30`）：箭头指向左上法向 `(-0.50, +0.866)`；<br/>• 垂直镜像 `scale = [1, -1]` 或旋转 `180°`（`Deck_Inverted`）：箭头翻转指向正下方 `(0, -1)`（单向顶棚）；<br/>• 父级水平镜像 `scale = [-1, 1]`：对 `local_up = [0, 1]` 保持正上方 `(0, +1)` 不误翻，对侧墙 `local_up = [1, 0]` 精确翻转为 `(-1, 0)`。 |
| **3. 组件禁用态** | `ow.enabled == false`（双向实心碰撞） | 保持 `#57E389` 实线 | 仅在**当前选中该实体**时绘制（未选中隐藏）；主箭头与扇弧全部降为暗灰 `pk::MUTED` **虚线**（`DASH=5, PERIOD=9`，`1.0 px`）。 | 明确提示作者“单向过滤已停用，当前作为普通四向实心墙工作”。 |
| **4. 传感器冲突态** | `ow.enabled == true` 但碰撞体 `is_sensor == true` | `SENSOR` `#38BDF8` 青色虚线 | 主箭头与扇弧切换为琥珀警告色 `pk::WARN` `#F5A524` **虚线**（`1.2 px`）。 | 与 Inspector 琥珀警告卡形成跨面板双重提示，一眼识别误开 `Is Trigger`。 |
| **5. Play 下穿豁免态** | Play / Pause 期间存在针对该平台的活跃 `PassThroughEntry2D` | `#57E389` 实线 | 豁免生效及几何重叠保持（Overlap-Hold）子步内，主箭头与扇弧临时切为琥珀 `pk::WARN` **虚线**；角色完全脱离回收当步跳回 `#57E389` 实线。 | 支持在 `Pause + Step` 下逐帧直观验证下穿豁免的开启与自动回收边界。 |

---

## 5. 夹具真值核对、证据边界与 `OW-01 ~ OW-12` 可执行走查步骤

### 5.1 证据输出纪律与后台复现命令

> [!IMPORTANT]
> 所有无窗口验证输出、离屏截图与轨迹对比 JSON 统一写入 `tmp/docs-artifacts/testing-batches/physics-2d-one-way/`（上游夹具见 `assets/physics-2d-one-way/`，数值真值以 [physics-2d-one-way-platform.md §5.2](physics-2d-one-way-platform.md#52-八类必测边界逐场景数值与事件真值表) 为唯一事实源），严禁向 `docs/` 提交截图或测试 JSON。

```powershell
$ErrorActionPreference = 'Stop'
$proof = Join-Path 'tmp/docs-artifacts/testing-batches/physics-2d-one-way' ([guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Force -Path $proof | Out-Null

python scripts/check-arch.py
if ($LASTEXITCODE -ne 0) { throw "check-arch.py failed ($LASTEXITCODE)" }

npm run check:asset-meta
if ($LASTEXITCODE -ne 0) { throw "check:asset-meta failed ($LASTEXITCODE)" }

cargo test --locked -p me-physics one_way
if ($LASTEXITCODE -ne 0) { throw "me-physics one_way tests failed ($LASTEXITCODE)" }

cargo test --locked -p me-scene one_way
if ($LASTEXITCODE -ne 0) { throw "me-scene one_way tests failed ($LASTEXITCODE)" }

cargo build --locked --release -p me-editor -p me-player
if ($LASTEXITCODE -ne 0) { throw "release build failed ($LASTEXITCODE)" }

.\target\release\me-editor.exe --nographics --verify-physics-2d-one-way "$proof/editor" 2>&1 |
    Tee-Object -FilePath "$proof/editor.log"
if ($LASTEXITCODE -ne 0) { throw "me-editor one-way verification failed ($LASTEXITCODE)" }

.\target\release\me-player.exe --project "$proof/editor/project" `
    --scene assets/physics-2d-one-way/one_way_gym.mscene.ron --frames 240 `
    --headless-capture "$proof/player-f240.png" 2>&1 |
    Tee-Object -FilePath "$proof/player.log"
if ($LASTEXITCODE -ne 0) { throw "me-player one-way verification failed ($LASTEXITCODE)" }
```

- **独立 Windows 桌面会话待测边界（记入 `docs/testing-batches.md`）**：
  1. `DESK-OW-01`：真实键鼠下按“下＋跳”组合键实时触发单向平台下穿与连续跃上多层平台的操作手感；
  2. `DESK-OW-02`：窗口化连续拖拽 `Slider_P2OneWayArc` 与旋转 Scene `Rotate` Gizmo 手柄时，半角扇弧实时开合与旋转视觉平滑度；
  3. `DESK-OW-03`：跨 `100% ↔ 150% / 200%` 混合 DPI 显示器拖移窗口后，`200 px` 逻辑窄栏 `2×2` 方向预设与 `36 px` 屏幕恒定长度法向箭头的清晰度与命中精度。

### 5.2 实现后界面与功能走查逐项验收清单（`OW-01 ~ OW-12`）

| 编号 | 走查主题 | 可执行走查步骤 | 通过判据与真值断言 |
| --- | --- | --- | --- |
| `OW-01` | 架构门禁、冒泡与细线圆角 | 运行 `python scripts/check-arch.py` 与 `npm run check:asset-meta`；核查新增 `one_way_form.rs`、`one_way_gizmo.rs` 行数与 `UiTree` 节点属性。 | 单文件全部 `<= 600` 行；按钮子标签均含 `"::"` 命中零死区；`scene_view::one_way_gizmo` 显式设 `corner_radius: 0.0` 且不拦截 Scene 点击拾取。 |
| `OW-02` | 创建预设、组件去重与补挂碰撞体 | 1) 点击 `Menu_Create2DOneWayPlatform` 创建单向平台并测 `Ctrl+Z / Ctrl+Y`；<br/>2) 新建空对象挂载 `P2Add_OneWayPlatform2D`，核对 `P2OneWayMissingColWarn`，点击 `P2OneWayAddBoxColBtn`；再次尝试重复添加 `OneWayPlatform2D`。 | 预设对象含 `Fixed` 刚体、`Box` 碰撞体与默认 `OneWayPlatform2D`（`[0,1], 120°, 0.08`），整组占 `1` 条事务；空对象显示缺碰撞体提示且一键补齐成功；重复挂载项置灰显示 `Already added`。 |
| `OW-03` | 字段输入校验、四向预设与手写消毒提示 | 1) 点击 `Down / Left / Right / Up` 四向预设；<br/>2) 在 `Local Up` 输入 `(0, 0)` 与 `NaN`，在 `Surface Arc` 输入 `0` 与 `181`，在 `Max Penetration` 输入 `-0.1` 与 `5.0`；<br/>3) 加载手写含 `local_up: (0, 0), surface_arc_deg: 240` 的临时 RON。 | 四向预设各记 `1` 条事务并高亮当前方向；非法输入按 `Enter` 准确拦截报错且不写脏标、不增事务；手写异常 RON 安全消毒为 `(0, 1)` 与 `180°` 并在字段下方展示 `Runtime uses ...` 修复提示。 |
| `OW-04` | 传感器冲突告警与一键转实心修复 | 选中单向平台勾选 `Collider 2D` 的 `Is Trigger`（`P2Trigger`），观察 Inspector 与 Scene 2D；随后点击警告卡上的 `[Disable Is Trigger]`（`P2OneWayConvertSolidBtn`）并测 `Ctrl+Z`。 | 勾选 `Is Trigger` 后 Inspector 立即展开琥珀 `P2OneWaySensorWarn`、Console 去重记 `1` 次 `OneWayOnSensorIgnored`、Scene 法向扇弧变为琥珀虚线；点击修复按钮后 `1` 笔事务取消 `Is Trigger`，扇弧恢复翠绿实线，`Ctrl+Z` 精确回退。 |
| `OW-05` | 旋转、父子镜像与禁用态 Scene 线框 | 在 `one_way_gym` 依次选中水平 `Deck_Flat`、旋转 `+30°` 的 `Deck_Slope30`、垂直镜像 `scale=[1,-1]` 的 `Deck_Inverted` 及挂在 `scale=[-1,1]` 父节点下的平台；取消勾选 `P2OneWayEnabled`；切换至 `Scene · 3D` 与 `Game`。 | `Deck_Slope30` 箭头指向 `(-0.50, +0.87)`，`Deck_Inverted` 指向 `(0, -1)` 并标注 `[Inverted Ceiling]`，水平镜像父节点下 `[0,1]` 仍指向 `(0, +1)`；禁用后选中呈暗灰虚线、取消选中隐藏；`Scene · 3D` 与 `Game` 零物理线框。 |
| `OW-06` | 连续滑条拖拽单笔合并与 `Esc` 取消 | 按住 `Slider_P2OneWayArc` 从 `120°` 连续拖过多个中间值至 `90°`：第 1 次按 `Esc` 取消，第 2 次释放鼠标提交，再按 `1` 次 `Ctrl+Z` 与 `Ctrl+Y`。 | 拖动期间 Scene 扇弧从 `±60°` 实时收窄至 `±45°`；`Esc` 取消立即回 `120°` 且 `undo_len + 0`、`scene_dirty` 不变；释放提交仅使 `undo_len + 1`，单次 `Ctrl+Z` 直接回到 `120°`。 |
| `OW-07` | `200 px` 极窄栏几何与键盘可达性 | 在 `1600×900`、`1024×720` 与 `880×640`（将 `Inspector` 分隔条拖至 `200 px` 宽）下展开 `P2FoldOneWay` 与传感器警告卡，按 `Tab / Shift+Tab` 遍历全部控件。 | `200 px` 下 `Local Up` 自动拆为 `X`、`Y` 独立双行（负号完整可见），四向预设折为 `2×2` 网格（每钮宽 `>= 84 px`），滑条与输入框分占上下全宽行，所有控件零重叠、零越界截断，焦点自动滚动可见。 |
| `OW-08` | 上落支撑、下跳穿越与侧壁擦过（`S1, S2, S4`） | 运行 `one_way_gym` 推进固定步核对 `Actor_S1`、`Actor_S2` 与 `Actor_S4` 轨迹及事件。 | `S1` 上落停稳 `y ≈ 2.60`（`Enter=1, Exit=0`）；`S2` 第 `1..88` 步自下穿出零减速（`Enter=0`），第 `89..130` 步弧顶回落着陆（`Enter=1`）；`S4` 贴右侧壁上跳零横向弹开（`|x - 2.24| < 1e-5, Enter=0`）。 |
| `OW-09` | 旋转斜坡与倒置顶棚真值（`S3`） | 核对 `Deck_Slope30`（`+30°`）与 `Deck_Inverted`（`scale=[1,-1]`）上下双向测试体轨迹。 | 斜坡上方落体稳停（`Enter=1`，法向夹角 `< 1°`）、下方上跳体无阻穿过（`Enter=0`）；倒置顶棚放行上方落体（`Enter=0`）、阻挡下方上跳体（`Enter=1`）。 |
| `OW-10` | 休眠唤醒下穿、重叠保持与重入（`S5, S6`） | 在 `Pause / Step` 与连续运行下观察 `Actor_S5` 静置 `150` 步休眠后第 `151` 步触发 `duration=0.0` 下穿，并在脱离后于第 `185` 步再次上跳回落。 | 第 `151` 步强制唤醒并产出 `Exit=1`，Scene 扇弧变琥珀虚线、`P2OneWayTelemetry` 显示活跃下穿；随后 `29` 步 Overlap-Hold 持续放行直至第 `181` 步脱离回收恢复翠绿实线；二次上跳穿过无阻、回落稳停且累计 `Enter=2, Exit=1`。 |
| `OW-11` | 无效引用防御、跨瓦片分块与旧归档兼容（`S7, S8`） | 核对 `S7` 非法下穿调用与运行期 `despawn` 清理；加载 `legacy_two_way_ref.mscene.ron`（及 `MSCENE11` 二进制样本）与跨 `16×16` 分块单向 `TilemapCollider2D`。 | 非法下穿全部返回 `false` 零污染；旧双向平台下方撞击正常反弹（`Enter=1 -> Exit=1`）且只读打开 `scene_dirty == false`；跨瓦片分块水平滑行高度平稳且 `Exit == 0`。 |
| `OW-12` | `Play / Stop` 完整复原与双端一致性 | 在含未保存编辑与干净场景两种初始态下执行 `Play -> 触发下穿 -> Stop`，并对比 Editor 与独立 `me-player` `240` 步报告。 | `Stop` 后编辑态位姿、组件值、选中项、`scene_dirty` 与 `Undo / Redo` 栈 `100%` 还原，`PassThroughTable2D` 清零；Editor 与 Player 关键帧位置误差 `< 1e-5`、事件序列完全一致。 |
