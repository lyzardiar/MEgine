# Sprite Renderer｜自适应平铺作者 UE

任务 `task_58c7ce69`。适用于世界空间 Sprite Renderer。数据、分块、采样和归档以 [自适应平铺规格](sprite-adaptive-tiling.md) §2～4 为准。复用 [Sprite 图集与像素相机 UE](sprite-atlas-pixel-perfect-ue.md) §3 的 Sprite 字段、Size 与诊断位置。下文引号中的英文为界面文案。

## 1. Inspector 字段与布局

沿用组件内的 `Draw Mode` 选择器，选项依次为 `Simple`、`Sliced`、`Tiled`。紧接其后按下表显示字段。隐藏字段从布局、命中和焦点顺序移除。

| 当前绘制模式 | Draw Mode 后的字段顺序 |
| --- | --- |
| `Simple` | 无。旧世界 `Filled` 按有效 `Simple` 呈现，打开 Inspector 不改档。 |
| `Sliced` | `Size X (u)`、`Size Y (u)`、`Use Natural Size`。 |
| `Tiled + Continuous` | `Tile Mode`、`Size X (u)`、`Size Y (u)`、`Use Natural Size`。 |
| `Tiled + Adaptive` | `Tile Mode`、`Stretch Value`、`Size X (u)`、`Size Y (u)`、`Use Natural Size`。 |

- `Tile Mode` 复用选择器，选项依次为 `Continuous`、`Adaptive`。新组件为 `Simple`，首次切到 `Tiled` 显示 `Continuous`。首次选择 `Adaptive` 显示 `0.5`。旧档两个缺失字段各自补 `Continuous` 和 `0.5`。
- 切换绘制或平铺模式只修改对应枚举。返回 `Tiled` 恢复原 Tile Mode，返回 `Adaptive` 恢复已提交的阈值。Size 沿用既有输入与 `Use Natural Size` 行为，仍以局部世界单位显示。零尺寸保持为有效输入。
- 宽度使用逻辑 px。内容净宽扣除左右边距和实际滚动条。净宽 ≥ `280 px` 时 `Stretch Value` 标签、轨道、数值框同行，轨道伸缩，数值框宽 `88 px`，相邻控件间距 `8 px`。净宽 < `280 px` 时，标签、全宽轨道、数值框依次分行。此段的选择器和 Size 字段同样采用标签上置，`Use Natural Size` 独占一行。控件行高至少 `24 px`，错误文案占独立行并可换行。以 `200 px` Inspector 验收滚动、完整文案和可见焦点框。
- `Stretch Value` 提示文本为 `Each axis starts tiling when its center reaches the source center size × (1 + Stretch Value).`。悬停或键盘聚焦可查阅。轨道左端 `0` 对应一个中心周期，右端 `1` 对应两个。使用实际局部尺寸判断各轴中心区，中心尺寸达到门槛即开始平铺。

## 2. 输入、键盘与事务

| 操作 | 预览与提交 |
| --- | --- |
| 指针点按或拖动轨道 | 按轨道位置线性映射到 `[0,1]`，触及两端得到精确 `0`／`1`。数值框、Scene 和 Game 即时使用同一有效草稿。按下保存起值，按住拖出轨道仍跟踪并限制到端点。有效释放后将最终改变量提交为一笔 Sprite 整组件事务，未改变则零笔。 |
| 轨道持键盘焦点 | `Left/Down` 减 `0.01`，`Right/Up` 加 `0.01`，`Home/End` 跳到 `0`／`1`。结果限制在闭区间。一次独立按键提交一次有效变化，忽略长按自动重复，停在端点继续按同方向时零笔。 |
| 数值框 | 编辑期间保留文本，预览使用最近有效阈值。`Enter` 或常规失焦提交，`Tab` 和 `Shift+Tab` 按顺序离开。解析有限 `f32`，接受闭区间 `[0,1]`。值区间亦需在舍入为 `f32` 前校验，避免越界文本被舍入成合法端点。有效变化一笔，原值零笔。已确认值采用可往返的小数表示，避免重显时截掉可能改变分支的精度，负零显示为 `0`。 |
| 数值无效 | 空白、无法解析、`NaN`、无穷及越界均拒绝。确认时恢复当前有效值，显示 `Enter a finite value from 0 to 1.`，并保持画面和撤销计数。`Enter` 保留输入焦点，失焦允许正常离开。下次编辑或隐藏字段时清除提示。 |
| 取消及切换上下文 | `Esc` 或指针捕获取消恢复起值、零事务。隐藏字段、折叠组件、切换被检对象或进入 Play 时，先取消该控件的草稿，再处理上下文切换。失效草稿不得写入新的对象或模式。保存只归档已提交值。 |

- 此段正向焦点顺序为 `Draw Mode` → `Tile Mode` → `Stretch Value` 轨道 → `Stretch Value` 数值框 → `Size X` → `Size Y` → `Use Natural Size`，按显隐跳过，`Shift+Tab` 反向。选择器沿用弹层键盘交互。`Enter` 或 `Space` 开启，上下键移动，`Enter` 确认，`Esc` 取消并返回触发器。聚焦后滚动到完整可见。若 Undo／Redo 等刷新移除当前焦点，优先回到仍可见的 `Tile Mode`，其次回到 `Draw Mode`。组件折叠时回到组件头。
- 模式变更、合法文本提交、独立轨道按键和完整拖动均复用 `Edit::Sprite` 整组件事务。Undo／Redo 恢复事务快照并同步刷新字段显隐与两视图。忽略无变化的提交。保存重开恢复合法隐藏值，本地草稿、焦点和预览提示无需归档。
- Inspector 拒绝非法输入。场景手写值或运行时输入已存在异常时，读取和保存遵守规格 §2 的有效值规则。Inspector 以有效阈值显示，刷新预览与打开 Inspector 均不隐式写作者事务。

## 3. Scene 与 Game 反馈

Scene 与 Game 使用同一份当前有效 Sprite 数据，包括轨道拖动期间的覆盖值。Scene 的作者提示读取真实分块分支。相机缩放、裁切、翻转和像素吸附只改变呈现，X／Y 状态仍对应 Sprite 的局部轴。提交、取消、Undo／Redo、尺寸、PPU 或切片变化后，在下一次两视图可见渲染时使用最新状态。未打开的页签在重新显示时刷新。

| 条件 | Scene / Inspector 反馈 | Game 反馈 |
| --- | --- | --- |
| 选中可预览的 `Tiled + Adaptive` | Scene 在 Gizmos 开启时显示选中 Sprite 的只读轴状态。显示 `X: Stretch` 或 `X: Tile`，Y 同理。中心分区无源面积或无目标面积时该轴显示 `No center`。到达门槛即从 `Stretch` 变为 `Tile`。沿用选框，状态放在 Scene 视口内，空间不足时分行，不接收指针或 Tab。 | 显示生产 Sprite 画面。按 SAT 真值呈现拉伸、完整重复和裁尾，Game 画面与正式抓帧不含作者状态。 |
| 任一有效尺寸轴为 `0` | Scene 状态显示 `Zero size · No geometry`，沿用选中对象操作入口。 | 该 Sprite 不产生 Quad。 |
| 超过分块上限 | Inspector 在尺寸段下方显示 `Tile limit exceeded. Rendering as Sliced.`。Scene 作者读数显示同一原因，替换轴状态，沿用诊断去重。 | 整对象按现有 `Sliced` 路径呈现。 |
| 尺寸或 Border 非法 | Inspector 复用现有诊断样式，分别提示 `Invalid size. Using natural size.`、`Invalid border. Using zero borders.`。如仍有有效 Sprite 分块，Scene 提示按回退后的分支显示。 | 使用同一回退后的有效数据。 |
| 切片缺失、Renderer 未启用或者对象在层级中未启用 | 隐藏 Adaptive 轴读数。切片缺失沿用既有缺资源提示。关闭 Gizmos、取消选中或离开 `Tiled + Adaptive` 时也收起轴读数。 | 沿用既有回退及可见性规则。 |

诊断来自实际求值。正常的拉伸或单轴平铺无需警告。超限和零尺寸整体状态优先于逐轴读数。诊断行使用已有的非颜色文案，窄栏允许换行。

## 4. 无头验收矩阵

用规格 §4 的非对称切片与图集。基准和紧邻浮点探针以原 SAT 计数、分段及 UV 为真值。作者 UI 回放宽栏用 `1600×900` 输出、`360 px` Inspector，窄栏用 `880×640` 输出、`200 px` Inspector。宽度按实测栏宽记载。使用应用内键盘和指针事件，保留控件与焦点矩形、组件有效值与草稿值、撤销数、视图分支和关键帧。原始证据放入 `tmp/docs-artifacts/task_58c7ce69/`，渲染探针复用功能规格的证据目录。

| 用例 | 操作与通过条件 | 上游 |
| --- | --- | --- |
| SAT-U01 模式与默认值 | 新增组件，依次切到 `Sliced`、`Tiled`、`Adaptive`。核对 §1 的字段显隐、默认 `Continuous` 和初始 `0.5`。设 `0.75` 后切 `Continuous`、`Simple`，再逐步返回 `Tiled + Adaptive`。`0.75` 和 Size 保留，Canvas `UiImage` 无本功能字段。 | SAT-11、12 |
| SAT-U02 边界与拒绝 | 数值框提交 `0`、`1` 和 `0.75`，核对两端、回显和各自一次事务。用 `Enter` 试空白、`NaN`、`inf`、`abc`、`-0.01`、`1.01`、`1.00000001`，再用 `Tab` 重试一项。均反馈错误并保留值与画面，撤销栈不变。提交同值时零事务。端点的预览匹配参考夹具，PPU `8` 复测等号。 | SAT-08、10、11 |
| SAT-U03 窄栏键盘 | `200 px` 栏经滚动到该段，从 `Draw Mode` 用键盘选择 `Tiled`、`Adaptive`。逐项正反向遍历焦点，验证选择器 `Esc` 回归、轨道方向键及 `Home/End`、数值 `Enter/Esc`、错误行换行及底部按钮可达。Undo 隐藏当前轨道时焦点退回可见选择器，隐藏控件不可命中。 | SAT-11 |
| SAT-U04 拖动、取消与撤销 | 固定 `21.5×14`，从 `0.5` 拖到 `0.75`，Scene X 从 `Tile` 变 `Stretch`，Game 从 `12` Quad 变 `9`，释放前撤销计数不变，释放后只加一笔。Undo、Redo 各一次恢复各自分支。重测 `Esc`、捕获取消、切对象、文本草稿取消，均恢复起值并产生零事务。对 Draw Mode、Tile Mode、合法数值各做一次 Undo／Redo，显隐和预览随快照更新。 | SAT-01、03、11 |
| SAT-U05 双轴门槛与图集 | `t=0.5` 下复跑 X 的 `20.5 / 21 / 21.5`（Y 固定 `14`）和 Y 的 `15.5 / 16 / 16.5`（X 固定 `17`）。两组应分别从 `9` → `12` → `12` Quad，只改变对应轴状态。补跑相邻 `f32`、Flip X/Y、图集与源图恢复、Nearest/Linear 和裁切重叠区，核对尾块相位及采样。Game 和正式抓帧内无作者状态。 | SAT-01～04、06、07 |
| SAT-U06 窄尺寸与诊断 | 比较 `3×2`、`6×14`、`3×16.5`、零尺寸及空源中心，核对 `No center`、几何数量与零尺寸文案。复测 `4096` 块与超限回退、非法 Border、自然尺寸及非法尺寸。诊断与两视图的有效分支一致，超限诊断可去重。 | SAT-05、09、10 |
| SAT-U07 保存重开与旧档 | 设 `Tiled + Adaptive / 0.75` 和 `21.5×14`，切到 `Sliced`，分别保存 RON 和 BIN 并冷重开。阈值保持隐藏，切回 `Tiled` 恢复 `Adaptive / 0.75`、原 Size 和 `9` Quad。分别读取旧 RON、冻结 BIN 和只缺一个字段的新 RON，核对独立默认与 `Continuous` 的旧分段及采样。 | SAT-11、12 |

任何用例失败时记录候选提交、失败步骤、期望与实测、最小无头复现命令。几何与 UV 容差沿用功能规格。SAT-U01～07 由实现候选的作者回放验收。
