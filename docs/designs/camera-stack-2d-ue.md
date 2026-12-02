# 2D 相机堆叠｜Inspector 交互与状态 UE

任务 `task_17fbb373`。以[系统规格](camera-stack-2d.md#1-屏幕相机与稳定身份) §1、[§4 Inspector、快照与归档](camera-stack-2d.md#4-inspector快照与归档)为准。本文描述 Camera Inspector 的作者交互，Game 当前生效状态取自同一目标的呈现计划。

## 1. 面板与行布局

- 在 Camera Inspector 加入 `Camera Stack 2D` 组件入口。首次添加后 `Enabled` 勾选，Base `Culling Mask` 为 `Everything`，Overlay 列表为空。区块顺序为组件标题与启用开关、Base 状态、Base 掩码、Overlay 列表、`Add Overlay`。空列表显示 `No overlays`，Base 仍可生效。
- 每个 Overlay 行按作者顺序编号，从 `1` 起。标题显示拖柄、顺序号、相机名及稳定 ID。随后显示本行 `Culling Mask`、状态文字和动作。动作顺序为 `Move Up`、`Move Down`、`Locate`、`Replace`、`Remove`。已跳过的行保留位置与序号。所有图标按钮提供可读动作名和焦点框。
- 标准宽度下行首放顺序、引用、掩码，诊断占独立行。`200 px` 逻辑栏宽采用 `8 px` 双侧内边距，`184 px` 内容宽。首行放拖柄、顺序与引用，下一行放掩码，再排五个动作。每个动作中心命中区至少 `24 × 24 px`，相邻间隔 `4 px`，五个动作至少占 `136 px`。诊断可换行，长相机名省略时保留稳定 ID，完整引用可从焦点提示读取。列表及弹层纵向滚动，弹层限制在客户区内。装饰子节点沿用现有命中透传命名，避免遮挡拖柄和按钮。

## 2. 拾取和层掩码

| 操作 | 可观察反馈 | 提交结果 |
| --- | --- | --- |
| `Add Overlay` | 打开拾取弹层，可按相机名或稳定 ID 查找。列表显示 `Camera name (#id)`，同名项各自保留 ID。无合格项时显示 `No eligible cameras` 和关闭入口。 | 选择合格项时追加到列表末尾，掩码为 `Everything`。一笔事务，选中并滚动至新行。 |
| `Replace` | 沿用同一拾取弹层，显示正在替换的行号。当前引用可显示为已选，失效项标明原因。 | 仅修改当前行引用，保留行位和掩码。一笔事务。相同引用操作为零笔。 |
| 拾取过滤 | 同场景、有效且可作 Overlay 的相机可提交。自身、已有 Base、其他行已引用的相机、相机组件缺失、相机或祖先失活、透视、无效投影、带 `CameraTargetTexture` 或 Pixel Perfect 均给出禁用原因。候选在提交前变化时保留弹层并刷新原因。其他 Base 列表已引用同一候选时，按本栈独立验证。 | 禁用选项及取消均零笔。验证同时核对稳定 ID 和当前代际句柄。替换当前行时，该行自身不计作重复。 |
| `Locate` | 引用对象仍存在时，在 Hierarchy 展开父链、滚动并高亮，当前 Base Inspector 保持选中。`Missing (#id)` 行显示 `Target deleted`，定位钮禁用并说明目标不存在。 | 定位零笔。断链行通过行号和 ID 定位到当前 Inspector 记录，可直接 Replace 或 Remove。 |
| Base／Overlay `Culling Mask` | 复用 32 位掩码弹层。按 0～31 排列，显示 `名称 (ID)`，未命名时用 `Layer N`。摘要显示 `Everything`、`Nothing` 或 `n / 32 layers`。帮助文字说明掩码作用于 2D 世界和 WorldSpace Canvas 层，ScreenSpace Canvas 沿用各自归属。 | 勾选，以及 `Everything`、`Nothing` 批量操作都写草稿。`Apply` 一次提交该掩码，值未改变或 Cancel／Esc／焦点离开弹层时零笔。`Nothing` 为有效配置，Layer 31 单选值是 `0x80000000`。关闭弹层返焦原掩码控件。 |

## 3. 行顺序、键盘与事务

- 顺序号表示作者提交顺序。拖柄主键捕获后显示行位占位及插入线，自动滚动时仍可辨落点。草稿可预览新顺序号，Game 画面和作者列表保持手势前状态。释放且落点有效时整体提交一笔，同一位置、非法落点、Esc、捕获丢失、换选、切场景或进入 Play 均丢弃草稿。取消后迟到松手不写入。
- 键盘按 Tab／Shift+Tab 到行内 `Move Up`／`Move Down`，Enter 或 Space 执行与拖至相邻插入位相同的重排。首行禁用上移，末行禁用下移。提交后焦点跟随被移动的行并滚入可见区。原动作在边界失效时焦点移到该行引用控件，继续可达另一方向按钮。
- 两种入口都移动整条作者记录，包括稳定引用、掩码和失效行。重复引用的占位按新顺序重算，之后有效行照常处理。Undo／Redo 在完整列表和掩码之间往返。Remove 删除整行并记一笔，删除后返焦下一行，末行删除则返焦上一行或 `Add Overlay`。
- 启用开关、增添组件、列表或掩码编辑走场景事务。切换到 Play 前取消活动拾取、掩码与重排草稿并解除捕获。保存只持久化已提交作者数据。状态、焦点、草稿及呈现计划均为会话信息。

## 4. 状态与可观察结果

状态显示文字及形状图标。颜色可按现有主题辅助强调。Base 顶部状态与 Overlay 行诊断各自保留，同时出现时都可读。

| 状态 | 面板显示 | 操作与呈现结果 |
| --- | --- | --- |
| Base 获胜 | `Active Base`；空列表显示 `No overlays`。 | Edit 下可编辑。Game 从 Base 开始，按有效行的相对顺序合成。 |
| Base 竞争落选 | `Skipped · Base conflict`，显示获胜相机名及 `#id`，可从该引用定位获胜者。 | 落选栈保持可编辑，作者行与掩码保留。本帧落选 Base 及其列表不提交。 |
| Base 停用／不合格 | `Disabled` 或 `Skipped · <原因>`。原因包括相机缺失、层级失活、非主屏、非正交或无效投影。 | Edit 下可修复配置。停用不让所列有效结构 Overlay 接管主屏，回退按系统 §1。 |
| 获胜 Base 使用 Pixel Perfect | `Stack paused · Pixel Perfect`。 | 使用该 Base 单相机路径，所有行保留，关闭 Pixel Perfect 后下一有效帧恢复堆叠。 |
| Overlay 有效 | `Ready`，实际贡献时显示 `Presented`。Base 停用、落选或暂停时保留行内诊断并由顶部说明未呈现原因。 | Edit 下可定位、替换、移除或重排。 |
| Overlay 断链 | 断链图标和 `Missing (#id)`。诊断与引用在同一行块，保留原顺序与掩码。 | 跳过该行。同名对象或复用句柄不自动重绑。撤销目标删除重连恢复的实体，重做删除再次显示 Missing。可换绑合格相机或移除。 |
| Overlay 跳过 | 感叹标和 `Skipped · <原因>`，如 `Duplicate · first row 1`、`Self reference`、`Is a Base`、`Missing Camera`、`Inactive`、`Perspective`、`Invalid projection`、`RenderTexture target`、`Pixel Perfect`。 | 行仍可修复、移除或调整顺序；目标仍存在时可定位。第一条重复引用占位，之后有效项继续提交。RT 相机继续走自身路径。 |
| Play／Pause 只读 | 标题显示锁形图标与 `Read only · Play` 或 `Read only · Paused`；引用、顺序、掩码和诊断可读。 | 添加、开关、拾取、掩码、重排及移除均禁用。Stop 恢复入场前作者配置和撤销记录。 |

## 5. 候选离屏走查布置

沿用系统 §5 的 Base／A／B 夹具。整窗截图包含 Inspector 与 Game，标准 `1280×720`，再取 `880×640` 配 `200 px` Inspector。Game 渲染尺寸依 CS 用例固定，避免手动缩窗改变内容采样口径。按以下操作保存候选指纹、夹具指纹、控件中心命中、每步行 ID／掩码／诊断、画面及事务前后值。

| 用例 | 取帧和判定 |
| --- | --- |
| CS-01 掩码 | 分别打开 Base 和 B 的掩码弹层，取 Layer 31、Nothing、Cancel、同值 Apply 和改值 Apply 状态。核对 Cancel 和同值零笔。去掉 B 第 2 层时中心色为 `[188,0,188]`，撤销恢复 `[137,188,137]`。 |
| CS-02 重排 | 从 `[A,B]` 将 B 拖至 A 上方，分别取草稿与提交帧。重置后聚焦 B 的 Move Up 并用键盘重复，同样得到 `[B,A]`。两种入口分别验证行掩码跟随、Undo 深度 `+1`、Undo／Redo 和 CS-01 对应像素。边界键、同位拖放和 Esc 零笔。 |
| CS-04 失效、拾取与落选 | 删除 A，取 Missing、替换弹层及 Undo 重连帧。加入同名相机确认零自动绑定。用隔离变体覆盖重复、自己、其他 Base、透视、无效投影、失活、RT 和 Pixel Perfect；另置第二个合格 Base，固定层级顺序确认落选行仍可编辑、获胜者可定位。各失效项后保留 B，核对有效行不被提前终止。 |
| CS-07 只读及恢复 | 保存非默认顺序和掩码。带草稿进入 Play，取 Play、Pause、Stop 并检查运行期间控件不可编辑。核对 Stop 作者顺序、掩码和入场撤销深度，再用重开场景验证持久化值。 |

执行沿用[系统 §6](camera-stack-2d.md#6-执行和证据)的离屏驱动，证据写入 `tmp/docs-artifacts/camera-stack-2d/`。本单交付状态规格与离屏验收布置，实际输入和像素由固定 Release 候选回填。
