# 区域定向力｜Inspector 与 Scene 视觉规格

界面遵循 [区域定向力 §3](physics-2d-area-force.md#3-inspectorscene-与归档) 与 [AF-04](physics-2d-area-force.md#af-04-作者操作与旧档对照)，复用 [2D 物理组件卡、层掩码与线框](physics-2d-ue.md)。

## 1. Inspector

从 `Component > Physics 2D` 或 `Add Component > Physics 2D` 添加 `Area Directional Force 2D`。成功后展开卡片，保留当前实体及其 Collider、RigidBody 配置。已有组件时禁用重复添加。卡片沿用现有折叠标题、启用复选框、`⋮` 与数值框样式。菜单中的 `Remove Component` 只移除施力组件。

```text
宽栏 · 300 逻辑 px 及以上             极窄栏 · 200 逻辑 px
┌─────────────────────────────────┐   ┌─────────────────────────┐
│ ▾ [✓] Area Directional Force 2D ⋮│   │ ▾ [✓] Area Directional ⋮│
│ Direction (°)   [ 90           ]│   │       Force 2D          │
│ Force (N)       [ 60           ]│   │ Direction (°)           │
│ Affected Layers [ Layer 2    ▾ ]│   │ [ 90                  ]│
│ Ready to apply force            │   │ Force (N)               │
└─────────────────────────────────┘   │ [ 60                  ]│
                                      │ Affected Layers         │
                                      │ [ Layer 2            ▾ ]│
                                      │ No Collider 2D on this │
                                      │ object                  │
                                      │ Enable Is Trigger on a  │
                                      │ Collider 2D to use it   │
                                      │ as the Sensor.          │
                                      └─────────────────────────┘
```

| 可用逻辑宽度 | 排版 |
| --- | --- |
| ≥ 300 px | 标签与输入同排，状态在字段下方整行显示。 |
| 260–299 px | 缩短标签列，较长标签置于控件上方，掩码摘要与展开箭头保留。 |
| 200–259 px | 标签上移，输入及掩码按钮独占一行。标题需要时换行，折叠、启用与菜单保持独立命中区。状态和修复提示折行。 |

Inspector 纵向滚动，焦点轮廓沿用现有主题。焦点移动时滚动至控件完整可见。200 px 下检查无横向溢出、控件重叠，能读取完整数值、单位与 `Layer 31`。掩码弹层限制在窗口内，列表独立滚动，底部 `Cancel` 和 `Apply` 保持可达，长层名沿用现有工具提示。

| 字段 | 显示与提交 |
| --- | --- |
| 标题复选框 | 控制 `enabled`，默认勾选。停用组件后仍可编辑方向、力和作用层。 |
| `Direction (°)` | 默认 `0`，本地 +X 为 0°，逆时针为正。提交有限值后显示归一到 `[0, 360)` 的角度，例如 `-90` 显示 `270`。 |
| `Force (N)` | 默认 `0`，提交有限值后按规格钳制，负值显示 `0`。 |
| `Affected Layers` | 默认 `Everything`，空掩码显示 `Nothing`，单层显示层名或 `Layer N`，部分多选显示 `N layers`。弹层按 0–31 排列，`Everything` 和 `Nothing` 只改草稿。此字段筛选施力目标层，Collider 的 `Collision Mask` 仍控制双方碰撞过滤。 |

数值框以 Enter 或失焦提交，Esc 放弃草稿。空白、非法字符或非有限输入显示 `Enter a finite number`，Enter 校验失败保留焦点供修正，失焦恢复有效值。旧档数值按上游规范化后的值显示。掩码仅在 `Apply` 时提交，`Cancel`、Esc、点击弹层外均放弃草稿。添加、删除、每次有效字段变更及整张掩码确认各记一笔事务。取消、无变化和校验失败均为零笔。

**键盘顺序**为折叠标题 → 启用 → `Direction (°)` → `Force (N)` → `Affected Layers` → `⋮` → `Add Component` 或下一组件入口。Shift+Tab 逆向，折叠后跳过字段。Space/Enter 操作当前按钮或复选框。打开掩码时，弹层内顺序为 `Everything` → `Nothing` → 层列表 → `Cancel` → `Apply`，列表内 ↑/↓ 移动、Space 勾选，关闭后回到掩码按钮。打开 `⋮` 后用方向键定位 `Remove Component`，Enter 确认。删除后焦点落到 `Add Component` 或紧随原卡片的组件标题。输入框和弹层中的按键由当前控件处理，防止触发 Scene 快捷键。

## 2. 状态图例

状态放在 `Affected Layers` 下。有效与停用使用现有中性状态文字，缺有效 Sensor 用现有警告样式，零力与空掩码用中性提示。多项并存时按表中顺序显示首个命中的状态，字段保留各自实际值。`Ready to apply force` 表示配置就绪，实际施力仍取决于固定步的重叠、目标及层过滤。

| 状态（从上到下判定） | Inspector 文案 | Scene · 2D 箭头 |
| --- | --- | --- |
| 实体或祖先停用 | `Object or parent is inactive` | 隐藏 |
| 缺同实体 Collider | `No Collider 2D on this object`。提示 `Enable Is Trigger on a Collider 2D to use it as the Sensor.` | 隐藏 |
| Collider 停用 | `Collider 2D is disabled`。提示启用 Collider。 | 隐藏 |
| Collider 为实心 | `Collider 2D is not a Sensor`。提示开启 `Is Trigger`。 | 隐藏 |
| Sensor 几何或位姿无效 | `Sensor geometry is invalid`。提示检查 `Shape` 与 `Transform`。 | 隐藏 |
| 有效 Sensor，施力组件停用 | `Area force is disabled` | 灰色虚线 |
| 有效 Sensor，力为零 | `Force is 0 N` | 灰色虚线 |
| 有效 Sensor，作用层为空 | `No affected layers selected` | 灰色虚线 |
| 有效 Sensor，组件启用、力大于零且作用层非空 | `Ready to apply force` | 青色实线 |

## 3. Scene 箭头与锚点

- 仅在 `Scene · 2D` 选中区域实体、`Gizmos` 开启且存在有效 Sensor 时显示箭头。Sensor 轮廓始终沿用物理线框自己的显示规则及青色虚线。箭头从有效 Collider 世界原点（含 Offset）起笔，直接使用共享物理位姿提取的旋转加配置角。多分片 Sensor 也只画一支箭，锚点在 Collider 原点。
- 箭杆从锚点到尖端固定 **36 逻辑 px**，开放箭头翼各 **7 逻辑 px**、向后各偏 30°。用同一 Scene 投影计算锚点与单位方向的屏幕朝向，再按屏幕长度绘制。启用就绪为 `#38BDF8` 实线，停力为 `pk::MUTED` 灰色虚线，虚线按 `5 px` 线段与 `4 px` 间隔绘制箭杆，箭翼保留连续短线以辨识朝向。两态均为 `2 px` 线宽，沿用物理线框的直角线段、视口裁剪和指针透传，绘在 Sensor 轮廓上方、交互手柄和工具条下方。
- 场景变换、字段有效提交及撤销重做后，在下次绘制刷新，无需推进固定步。Play、Pause 和 Step 的 Inspector 沿用 2D 物理只读规则，Scene 箭头取当前有效运行位姿。Stop 恢复编辑配置与事务栈后刷新。`Scene · 3D`、`Game`（含停靠和最大化预览）及 Player 在所有播放状态均隐藏箭头和 Sensor 线框，切回 Scene 时按当前选择与 Gizmos 开关重算。

以下两例均使用有效 Box Sensor，子实体局部缩放 `(1, 1)`，配置 `Direction = 30°`、`Force = 60 N`，并勾选至少一层。角度为世界 XY 中从 +X 逆时针计，位姿以物理提取结果为准。

| 场景 | 位姿与 Offset | 箭头锚点（世界 XY） | 世界朝向 |
| --- | --- | --- | --- |
| 偏移与实体旋转 | 无父节点，实体平移 `(3, 4)`、旋转 `+90°`，Offset `(1, -0.5)` | `(3.5, 5)` | `120°`，左上 |
| 父级旋转与非均匀镜像 | 父平移 `(3, 4)`、旋转 `+90°`、缩放 `(-2, 3)`，子局部平移与旋转为零，Offset `(1, 0)` | `(3, 2)` | `300°`，右下。有效物理旋转为 `270°`。 |

## 4. AF-04 离屏走查

| 检查 | 操作与通过条件 |
| --- | --- |
| 布局与键盘 | 在 300 px 及以上、280 px、200 px 逻辑宽度抓卡片。200 px 下用 Tab/Shift+Tab 遍历字段与删除入口，用键盘滚到 `Layer 31`，确认取消回焦及 Apply 单笔事务。记录控件矩形和焦点序列。 |
| 状态与同步 | 从有效 60 N 开始，分别停用组件、写 0 N、确认 `Nothing`、缺失/停用 Collider、关 `Is Trigger`、停用祖先、使几何退化。对照状态表，每次恢复基准值后进入下一例。验证状态、线型与箭头缺席，并检查撤销和重做同步刷新。 |
| 投影与隐藏 | 用两组锚点夹具，离屏记录有效世界中心和角度、投影锚点与箭头尖端。改变相机缩放后，锚点仍吻合、箭杆仍为 36 逻辑 px。核验取消选中、关闭 Gizmos、切 Scene · 3D、Game 与 Player 后箭头缺席。 |
| 作者链路 | 添加、改角度、改掩码、撤销重做、删除及保存重开，核对字段值、事务数与线框恢复。由运行夹具在 Play 删除组件，核验 Stop 恢复编辑快照、脏标记与事务栈。旧档对照沿用 AF-04 的基线与候选证据。 |

冻结候选按 AF-05 复用 QA 提供的提交、Editor 与 Player 二进制 SHA-256、运行命令和产物路径。走查记录逻辑宽度、UI 缩放与用例判定，原始截图和报告进入 `tmp/docs-artifacts/`。
