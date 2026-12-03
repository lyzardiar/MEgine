# Canvas Scrollbar｜窄栏与运行状态 UE

任务 `task_29bd3d9e`。以 [Canvas Scrollbar §2～5](canvas-scrollbar.md) 为行为契约，复用 [Canvas 标准控件 UE §5](canvas-standard-controls-ue.md#5-200-px-极窄栏响应式布局与面板键盘流规范) 的 Inspector 密度与 [Canvas 焦点导航 UE §3](canvas-focus-navigation-ue.md) 的状态优先级。供作者入口 `task_78b8db7c`、候选验收 `task_e7783d35` 和视觉走查 `task_8128b0f1` 使用。下文尺寸均为逻辑像素。

## 200 px Inspector

- 复用可折叠组件头 `Scrollbar`。头部复选框的可访问名为 `Interactable`。内容按 **Axis → Handle → ScrollRect → 进度与尺寸** 排列。作者设置用普通字段样式，有效读数用只读标签。Play 时作者字段与清空动作只读，引用定位沿用 Editor 的选择规则。
- 使用 `inspector_available_width` 和 `compact_inspector_section`。`iw < 260` 时标签独占一行，引用槽与动作行上下堆叠。`iw ≥ 260` 时标签与拾取采用标准控件同行布局，剩余动作适配可用宽度。窄栏故障正文换行。路径中段可省略，右侧优先保留 `#id` 与实体名称尾部，完整名称和路径放在槽位提示中。
- 200 px 栏的左右内边距各 8 px，可用宽 184 px。全宽字段 `x=[8,192)`、高 24 px。定位与清空同行，两个按钮各 90×24 px，中间留 4 px。定位 `x=[8,98)`，清空 `x=[102,192)`。隐藏或禁用动作保持对应位置。诊断按内容增高，面板使用原有纵向滚动。下图的纵坐标以引用组标题顶部为 0，每个引用组独立计量。

```text
200 px Inspector                x=0                         x=200
                                │   8      184 px      8       │
▾ [✓] Scrollbar                 │                               │
Axis                           │   [ Vertical           ▾ ]  │
                                │                               │
Handle                         │   Handle                     │ y=[0,16)
                                │   [ Scrollbar/Handle #41 ▾ ] │ y=[18,42)
                                │   [ Locate  ]  [ Clear    ]  │ y=[46,70)
                                │                               │
ScrollRect                     │   ScrollRect                 │ 每组重置 y
                                │   [ Missing(#57)        ▾ ]  │ y=[18,42)
                                │   [ Locate  ]  [ Clear    ]  │ y=[46,70)
                                │   ! Target deleted (#57).   │ y≥74
                                │   Pick a target or Clear.    │
                                │                               │
Bound / Independent / Unavailable
```

| 状态 | 字段显示与可执行动作 |
| --- | --- |
| Handle 有效 | `名称 #id`。拾取与拖入接受同 Canvas 根内当前条的严格后代，且具备 RectTransform 与 UiImage。Locate 展开 Hierarchy 并选中实体，Clear 只清本槽，清空后显示 `No handle`。 |
| ScrollRect 有效 | `名称 #id`。拾取与拖入只接受同根、对应轴启用、Clamped、内容／视口有效的目标，排除控制自身内容子树。Locate 同上，Clear 清此绑定。两个槽分别写一笔事务。 |
| ScrollRect 未分配 | 槽值 `None · Independent`，显示可编辑的作者 Value、Size。Locate、Clear 禁用。 |
| 缺失或失效 | 已删除显示 `Missing(#id)`，禁用 Locate，保留 Clear 与重新拾取。目标存活但不合规时保留其名称和 ID，Locate 可用。非法提交保留原引用，在本槽给出原因与修复动作。 |
| 绑定的有效读数 | `Bound` 下显示 `Progress 50%`、`Handle Size 25%`、`Overflow 300 px`。使用同帧实际几何。无有效帧时用 `—`。影响可用性的失效显示 `Unavailable` 和原因，保留作者初值以及已存的绑定。 |

诊断文案先说明原因，再给出下一步。ScrollRect 示例为 `Target deleted (#57). Pick a target or Clear.`、`Vertical axis is off. Enable it or pick another target.`、`Target uses Unrestricted. Set Clamped or pick another target.`。跨 Canvas、目标停用、视口或内容非法、自身内容子树等各自说明原因。Handle 缺失或不合格时提示 `Assign a child with RectTransform and Image.`。绑定清空后按有效 Handle 决定独立模式能否交互。恢复同一稳定 ID 后消除故障文案并显示最新有效读数。

可操作的键盘顺序为头部交互开关／折叠及组件原有动作，然后 Axis、Handle 拾取／Locate／Clear、ScrollRect 拾取／Locate／Clear、独立 Value／Size。关闭拾取器或清空槽后焦点回到该槽，定位时按现有 Hierarchy 焦点规则。装饰子节点统一使用 `::` 命名，诊断和只读读数退出 Tab 顺序。无效拖入、取消或同值复选为零事务。模板转轴联动尺寸作为一笔 Undo，手写尺寸保持作者值。

## Game／Player 状态与命中

沿用标准模板横向 200×24、纵向 24×200。轨道以根矩形为边界，默认深色 `#262A31`，轮廓 `#738094`。正常手柄 `#B8C2D0`，四角半径上限 3 px，同时限制在短边的四分之一内。矩形由当前 Canvas 帧的 `a`、`L` 派生。轨道内的线、握纹和文字是渲染装饰，随投影和 Clip 链裁剪，根持有唯一命中与语义，装饰和 Handle 子节点不产生额外焦点。

| 状态 | 视觉判据与反馈 |
| --- | --- |
| Normal / Hovered | 实心手柄有两条垂直于主轴的短握纹，手柄局部长、宽均达 12 px 才绘制。Hover 在边框内再加 1 px 实线，手柄使用 `#D7E2EF`。移入只改变 Hover。 |
| Pressed / Dragging | 手柄改为 `#AEBBCB`，根内侧增加 1 px 压线并将双握纹合为一条实线。手柄上按下时不跳位，拖出轨道仍显示按压直至 Release 或 Cancel。待定轨道按压采用同一压线，显示反馈时几何仍为原值。 |
| Focused | Tab 或导航只聚焦根。轨道内侧绘制 2 px 连续高对比轮廓 `#E0F0FF`，Pressed 时仍保留轮廓，压线置于其内侧。它与 1 px Hover 线可形状区分。焦点轮廓随轨道同帧投影裁剪。 |
| Zero overflow | 有效绑定且 `D=0` 时手柄满轨，`p=0、L=T、a=0`。用 `#8390A2` 连续实心条与两端深色止位短线替代握纹。Inspector 显示 `No overflow · Content fits`。无调整、捕获及 Tab 停留，滚轮继续原搜索。独立模式 `size=1` 用同一图形，Inspector 显示 `No travel · Size is 100%`。 |
| Disabled | 仍有效的绑定继续镜像手柄几何，使用 `#8896A8` 手柄与单条深色斜线，去除握纹和交互轮廓。Inspector 显示 `Disabled · Interactable off`。禁用态覆盖其他交互绘制。 |
| Broken / Unavailable | 轨道保留，手柄隐藏。轨道内部呈现 `! Unavailable`，可读时换为短原因如 `! Target missing` 或 `! Axis disabled`。横条从左到右，纵条将文字沿长轴旋转并保持同一轨道裁剪。空间不足时依次退为 `! Unavailable`、`!`，完整原因保留在 Inspector 和离屏诊断。标记和短文案颜色 `#F3C77B`，无捕获或值调整。 |

状态底色优先级为 Disabled > Pressed > Focused > Hovered > Normal。先判断引用和几何是否有效，再选择可用状态。断链隐藏手柄，禁用且无溢出时保留满轨几何并绘制禁用标记。焦点仅在有效、可调整的根上显示，失效帧同帧清除。零面积、不可逆投影或完全裁空时按原 Canvas 裁剪／输入规则处理。样式和状态装饰不进入作者数据，不新增动画延迟。完整语义输出依主规格 §3，禁用时调整动作不可用。

### 实际交互区

先求轨道与手柄的半开矩形，再用当前逆投影与 Clip 链判定。以 SB-01 中点为例，横条在 `[40,240) × [160,184)`，手柄在 `[115,165) × [160,184)`。纵条在 `[260,284) × [40,240)`，手柄在 `[260,284) × [115,165)`。轨道点击区为可见轨道减去可见手柄，手柄优先。取整外观、握纹、内圈和状态文字均不扩张上述区域。

```text
横条，沿 x 向右，y ∈ [160,184)
 x=40           x=115     x=165           x=240
  [ 轨道直跳区    [ 手柄拖动 ]   轨道直跳区  ) 外部

纵条，沿 y 向下，x ∈ [260,284)
 y=40    [ 轨道直跳区
 y=115   [ 手柄拖动
 y=165   [ 轨道直跳区
 y=240   ) 外部
```

直接按手柄使用原抓取偏移，轨道按下使用居中直跳。嵌套正交祖先接管时，待定压线消失，调整数为零。轨道可操作时内部点必须命中根，半开右／下边界与 Clip 链外点不能命中。捕获期间断链、尺寸变化、失焦或停用均取消一次，旧 Release 不补写。目标恢复时，同帧手柄读回其实际位置，焦点与捕获由新输入获得。

## SB-05～07 离屏验收交接

| 用例 | 应保留的状态与操作 | 判定 |
| --- | --- | --- |
| SB-05 断链及恢复 | 双端记录有效捕获、停用或删除的失效帧、旧 Release、同名替代、原 ID 恢复。Editor 补 200 px 缺失槽、Undo 恢复、Redo Missing、保存重开和显式重绑。 | 有效 → 保留轨道且手柄消失 → 成功恢复实际目标位置。文本含原因与原 ID，同名目标无误绑。取消恰一次，旧 Release 零变更。失效无滚动条焦点或可执行语义动作。 |
| SB-06 焦点与语义 | 双端记录 Tab 前后、ArrowDown、Home／End、边界重复、正交离焦、SetValue(50)，以及 Disabled 和 SB-03 的 Zero overflow 对照帧。 | 只聚焦根。首个 ArrowDown 同帧显示轮廓、`p=0.1、d_y=30、10%`，SetValue(50) 为 `p=0.5`，各一次变更。边界重复为零。零溢出呈满轨止位线，禁用与断链在灰度也可凭轮廓和文字区分。 |
| SB-07 Inspector 与轨道热区 | Editor 在 880×640、Inspector 200 px 记录创建、轴切换、绑定／清空、Missing 槽、诊断折行、Undo／Redo。双端记录纵横 200 px 轨道的起点内侧、末端内侧、半开尾边及 Clip 链外界。 | 从真实 UI 树导出实际控件矩形和可见裁剪区，逐项点中心与外点。参考定位中心 x=53、清空 x=147（相对栏），按钮行缝隙 x=100 无动作。实现按实测矩形计算中心。未裁切控件横向溢出为 0，互不重叠，所有可用中心命中本控件。创建、模板转轴、绑定和清空各一笔 Undo。 |

轨道边界测试用横轴 `(40.1,172)/(239.9,172)/(240,172)`、纵轴 `(272,40.1)/(272,239.9)/(272,240)`，在可操作且无遮挡夹具中独立重置后取样，前两点命中根，尾边不命中。Clip 外点选在轨道数学矩形内而实际 Clip 链外，并记录与内点的对照。每次输入后的抓帧与状态报告使用同一采样编号。

按 [候选命令 §6](canvas-scrollbar.md#6-候选与证据) 运行。建议最少三组并排状态图（断链前后与恢复、焦点／零溢出／禁用、200 px 正常／错误），同时保留原始单帧。机器回执至少含候选及夹具指纹、宿主、帧号、输入点、实际命中节点、裁剪区、轨道及手柄矩形、提示文字、焦点、语义值与可执行动作、捕获／变更／Undo 计数和退出码。产物放 `tmp/docs-artifacts/canvas-scrollbar/`，文档内的几何与状态图为设计真值。
