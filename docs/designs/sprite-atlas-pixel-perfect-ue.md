# Sprite 图集、Sprite Editor 与像素相机 UE

任务 `task_04ea4ff6`，Phase 2A。使用者从 Project 整理 Sprite 和图集，在 Inspector 将子图用于场景或 Canvas，再到 Game 确认像素相机的输出。数据、采样和兼容规则见 [Phase 2A 功能规格](sprite-atlas-pixel-perfect.md)，面板、菜单和样式沿用 [Canvas 2D 编辑器 UE](canvas-2d-editor-ue.md) 与 [Editor Dock 规范](unity-editor-alignment.md)。

## 1. 布局与公共交互

| 入口 | 面板与默认位置 | 主要操作 |
| --- | --- | --- |
| `Assets > Create > 2D > Sprite Atlas`，Project 选中图集 | 右侧 Inspector，设置和成员在上，分页预览在下 | `Add`、`Apply`、`Pack` 或 `Repack` |
| Project 选中 Sprite，`Sprite Importer > Sprite Editor…` | 默认加入 Scene／Game 的中央 Dock 页签组，支持现有 Dock 最大化和还原 | 多子图、Pivot、九宫格 Border、`Apply` |
| Hierarchy 选中 Camera | Camera Inspector 内的 `Pixel Perfect 2D` 折叠段，Game 工具栏显示输出状态 | 启用、设置参考分辨率和 Assets PPU、查看实际倍数 |

沿用深色面板和细分隔线、22 逻辑像素列表行、24 逻辑像素属性行、28 逻辑像素页签与组件标题；字段标签用现有 96／72 逻辑像素宽度。聚焦和当前页签用现有粉色强调，选中矩形用橙实线，Pivot 用青色十字，Border 用青色虚线。错误或警告同时显示图标和文字，键盘焦点使用描边。预览画布支持棋盘格、`Fit`、`1:1`、滚轮以指针为中心缩放和中键平移；`1:1` 以一个源像素对应一个物理像素计算。缩放、平移、页切换和选中状态属于面板会话。

尺寸按面板内容区逻辑宽度计算。Inspector 宽度小于 260 时，长标签移到输入框上方，分辨率和 Border 等组合字段按轴或方向分行，按钮可换行，内容区纵向滚动。宽度 200 时要能访问主操作、读到完整错误原因并移动键盘焦点；长资产名可省略，聚焦或悬停时显示全名和路径。Game 工具栏空间不足时，把相机详情放入现有 Stats，而状态与倍率保留在工具栏。布局验收覆盖 1600×900、1024×720 和 880×640。源图坐标、预览 1:1 和 Game 输出使用物理像素，界面行高、手柄和拖拽命中使用逻辑像素。

## 2. Sprite Atlas 创建与分页预览

```text
Project / assets                  Inspector / Sprite Atlas
  + > 2D > Sprite Atlas           HUD.spriteatlas.ron
  HUD.spriteatlas.ron             Max Page Size  [2048 v]
  Sprites/                        Padding        [2] px
                                  Members                  [Add v]
                                    Folder  Sprites/          [...]
                                    Sprite  Hud / Panel #3    [...]
                                  [Revert] [Apply] [Pack / Repack]
                                  Status / details
                                  Preview   [<]  Page 1 of 3   [>]
                                  sRGB  |  Width x Height  |  Used %
                                  [Fit] [1:1] [Padding] [Entries v]
                                  +------------------------------+
                                  | checkerboard / page preview  |
                                  | selected item and gutters    |
                                  +------------------------------+
                                  Panel #3  |  rect  |  Nearest
```

1. 在 Project 当前可写的资产目录创建并命名，作者文件为 `*.spriteatlas.ron`，同时创建同名侧车并选中新资产。重名或写入失败时保留命名输入和原因。新建空图集显示 `Add Sprite or Folder`，Pack 待有有效成员时可用。
2. `Add` 提供 `Sprite` 和 `Folder`，Project 拖入同样走成员校验。拾取器将 `Whole Sprite (#0)` 与 Multiple 子图分开显示。成员按作者条目显示，目录行可展开当前解析结果，底部给出唯一键计数。显式 Sprite 与目录命中同一键只装入一次，详情列出它来自哪些成员。行菜单提供 `Locate Source` 和 `Remove`；移除目录成员会同步更新展开列表。
3. `Max Page Size` 选 2048 或 4096，`Padding` 输入 0 或 2–8 px 的整数，默认 2048／2 px。`Apply` 保存校验通过的作者配置，`Revert` 还原上次保存，离开有改动的资产时可选 `Apply / Discard / Stay`。首次用 `Pack`，后续用 `Repack`。有合法草稿时该主按钮先保存再烘焙，任一步失败便停止并定位对应字段或成员。烘焙中主按钮显示 `Packing…`，锁定同一图集的编辑与重复提交；输入由外部变化时，依赖快照已经过期的产物不发布。
4. 预览读取成功发布的一代。页号给人看从 1 开始，诊断和清单可查看从 0 开始的 `page_index`。页头显示实际像素宽高、sRGB／Linear、条目数和占用率（含 Padding 的分配面积之和除以实际页面积）。页内条目列表与图中高亮双向联动，详情显示源路径、子图名称与 ID、内容矩形及 Filter Mode。`Padding` 开关显示边缘扩展范围。重烘焙成功时按源 GUID 与子图 ID 恢复选中条目并跳到新页；条目已移除时清空选择并回到有效页。

### 状态与恢复

| 状态 | 可见反馈和动作 |
| --- | --- |
| 空图集、未 Pack、参数有误 | 空态给出 Add 入口，首次合法保存后显示 `Not packed`。非法 Padding 就地提示「允许 0 或 2–8 px」并阻止 Apply 和 Pack。 |
| 成员缺失、子图不存在、跨图集归属冲突 | 指定成员行显示源路径或键；归属冲突列出两张图集，可定位另一张图集和源图。成员无法解析或冲突时阻断 Pack，修正后可重试。 |
| 超页上限、超过 64 页、磁盘或发布失败 | 显示失败阶段、输入条目或页的实际值和上限（若适用），并给出修正入口或重试。保留上次发布的索引和页，可继续检查；有则标记 `Last successful pack`。 |
| 已保存的输入变化、任务过期 | 旧预览标记 `Out of date`，提示 `Repack`。过期任务结束后保持该状态，直到当前输入的一代发布完成。 |
| 运行命中的页缺失、损坏或上传失败 | 对受影响的页显示 `Source fallback` 和原因，详情指向受影响条目。其他有效页继续预览和使用。源图或子图无效时由引用字段显示明确的 Missing 状态。 |

## 3. Sprite Editor 多子图与九宫格

```text
Sprite Editor / Hud.png                           [Apply] [Cancel]
[Create Rect] [Grid Slice...] [Fit] [1:1] [Show Border]
+---------------------+--------------------------+-----------------+
| Slices             | Source image / alpha     | Slice: Panel #3 |
| Search             |     +--- rect ----+      | Name  [Panel]   |
|   Icon       #1    |     | - - - - - - |      | Rect  [X] [Y]   |
| > Panel      #3    |     | :   +   :   |      |       [W] [H]   |
|   Badge      #4    |     | - - - - - - |      | Pivot [Inherit] |
|                    |     +-------------+      | Border [Custom] |
|                    |  corners / edge handles  | L[2] B[3]       |
|                    |                          | R[4] T[1]       |
+---------------------+--------------------------+-----------------+
Source 96 x 48 px  |  selected 16 x 12 px  |  validation / references
```

推荐内容宽度从 760 起使用 160 宽列表、可伸缩画布和 240 宽属性列。低于 760 时把列表收进工具栏的 `Slices` 选择器，把属性放到画布下方两列并允许滚动；低于 520 时属性改为单列，其他工具放进 `…`。Apply／Cancel 固定在可见区域，画布可以通过 Dock 最大化获得更多编辑空间。列表、画布、字段及网格弹层之间按 Tab 顺序移动焦点；按 Esc 先取消正在进行的拖拽或关闭弹层，关闭改动中的页签时提示 `Apply / Discard / Stay`。

### 从源图到引用

1. Sprite Importer 增加 `Sprite Mode: Single / Multiple`。Sprite Editor 与 Importer 按源 GUID 共用导入草稿，`Apply` 一次写侧车。PPU、Filter Mode、sRGB 来自源图。`Single` 用整图编辑 Pivot 和 Border。`Multiple` 展开当前子图列表；切回 `Single` 时 Project 收起子图，保留切片表、ID 分配记录和已有子图引用。未应用的子图在编辑器草稿内预览，应用后才可在 Project 中选用。
2. `Create Rect` 后在源图上拖出整数像素矩形，选中后拖内部移动、拖八个柄改边。矩形可以重叠，画布先命中选中矩形的手柄，其次命中选中矩形，其他重叠项从列表直接选取。Rect 字段使用 PNG 左上原点，显示 `X, Y, W, H`；拖拽限制在源图内且宽高至少 1，字段允许输入草稿，失焦或确认时校验。键盘可在属性区完成改名、改矩形、改 Pivot／Border 和移除。
3. `Grid Slice…` 输入整数 `Cell Width / Height`，从源图左上角按行优先预览完整格，给出行列数、生成数和底部／右侧未使用像素。单独使用 `Use Grid` 更新草稿，`Cancel` 关闭预览。矩形完全相同的切片保留 ID、名称及已有覆盖参数。若重叠旧切片共享完全相同矩形，为该格保留 ID 最小者，其余列入移除预览。新格分配新 ID 和唯一名称，列出被移除的 ID 与已知场景引用，Apply 前确认。删除单个子图使用相同确认，重命名仅更新显示名称。
4. `Pivot` 支持 Inherit、九向预设和 Custom，归一化坐标从子图左下角开始。自定义时可拖中心十字或输入 X／Y。`Border` 单独提供 Inherit 与 Custom，输入按 `Left / Bottom / Right / Top` 排列并带 `px` 单位。新切片默认 Custom 且四边为零。打开 `Show Border` 时显示四条虚线并在对应边标方向和数值，选中 Border 句柄后可直接拖动。相对边的有效和限制为矩形宽高，允许中心为零；继承值在修改矩形后也重新校验。Pivot、矩形与 Border 都能通过字段操作，遇到画布上重合的线时由对应字段聚焦选择操作对象。
5. Apply 校验后原子写入侧车，刷新 Project 子资产和场景解析状态。失败时保留草稿和当前选择；Cancel 放弃本次草稿。同一拖拽释放时记一次草稿撤销，撤销删除恢复原 ID，撤销新增／重做保留分配高水位。Project 的展开子资产和 Inspector 拾取器都显示 `源图 / 子图名`，可查 ID；拖放进 SpriteRenderer 或 UiImage 保存源 GUID、相对路径和子图 ID。场景 Undo／Redo 切换引用或绘制模式，资产 Apply 写入侧车。
6. SpriteRenderer 和 UiImage 的 Sprite 字段旁提供 `Locate`，并显示 `Draw Mode: Simple / Sliced / Tiled`。SpriteRenderer 在 Sliced／Tiled 显示 `Size X / Y`（局部世界单位），空值按源尺寸与 PPU 求自然大小。UiImage 使用 RectTransform 外框，Simple 时可编辑 Preserve Aspect。全零 Border 在 Sliced 下提示单块拉伸，在 Tiled 下提示整图平铺。Tiled 超过分块上限时显示实际采用的 Sliced 和原因。

### 错误状态

- 空 Multiple、重复 ID／名称、无效 PPU、越界或零尺寸矩形、越界 Pivot、Border 为负或相对边之和超出矩形，均定位到切片／字段并禁用 Apply。会受影响的预览使用最后一个有效几何和可见错误提示。
- 源图或侧车在编辑期间丢失、被替换或发生外部编辑时保留草稿并显示源路径及原因。重载前确认是否丢弃草稿，应用前校验源身份和已应用版本，防止覆盖外部更改。
- 已绑定的子图删除后，Inspector 显示 `Missing Slice #N`，保留键以便识别，使用既有白色／纯色占位，提供 `Locate Source` 或重新选图。缺源图和 GUID 冲突各有独立原因。Player 对这些无效的显式引用报告错误并返回非零。

## 4. 像素相机 Inspector 与 Game

```text
Camera / Inspector                      Game toolbar
  Projection    [Orthographic v]        [Aspect: Free v] [Pixel Perfect 3x] [Stats]
  Clear         [Solid Color v]         +--------------------------------------+
  v Pixel Perfect 2D                    |  HUD  (full Game content slot)       |
    [x] Enable                          |    +----- Integer world rect ----+   |
    Reference Resolution                |    |  320 x 180 source at 3x     |   |
      W [320]   H [180] px              |    +-----------------------------+   |
    Assets PPU [32] px/u                +--------------------------------------+
    Active  /  320 x 180 RT             Stats: slot 1025 x 769 px
    View size 10 x 5.625 u              World rect (32, 114, 960, 540)
```

- 折叠段跟在投影与清屏字段之后。启用后默认参考分辨率 320×180、Assets PPU 32，三个输入独立校验整数 1–4096；输入无效时保留编辑缓冲和最近一次有效渲染。合法编辑按现有场景事务提交，保存、重开、Undo／Redo 和 Play／Stop 可追踪字段值。生效时普通正交尺寸字段旁显示其当前由像素设置求解，读出世界可见宽高（默认 10×5.625 u），近远裁面沿用 Camera。Scene 自由缩放并显示实际相机框。
- 按选中的 Camera 显示启用请求及原因，按实际渲染的主相机显示 Game 状态。生效状态为 `Active`、`Active · Cropped`，关闭时走标准相机并收起运行读数。启用请求遇到非主相机、透视、相机轴未对齐、Skybox、3D draw、非法持久化设置或设备限制时，Inspector 显示具体原因，Game 对有请求的主相机显示 `Pixel Perfect unavailable` 并走普通渲染。无主相机时显示 `No active camera`，省略倍率。短时不满足条件时保留已保存的设置，条件恢复后按实际槽尺寸重新计算。
- Game 在状态详情显示物理槽尺寸、参考 RT、倍数、完整世界矩形和裁切量。Sprite PPU 不匹配、Filter 为 Linear 或 Transform 使单精灵无法对齐时，在该 Sprite 的 Inspector 显示原因；世界 RT 仍按整数放大。Game 在零尺寸时暂停输出，恢复后重算矩形和状态。
- Game 固定宽高比先决定内容槽，再以物理槽尺寸求整数缩放。启用时画面以物理槽 1:1 合成，通用 Render Scale 对这一路径跳过。Canvas 独立覆盖整个内容槽，包括世界黑边，沿用自身 CanvasScaler、像素对齐和 DPI 输入换算。Editor 面板宽高比留边在内容槽外，点击在此处不命中 Canvas。

| Game 内容槽／Player 客户区（物理像素） | 倍率与完整世界矩形 `(x,y,w,h)` | 可见结果 |
| --- | --- | --- |
| 960×540 | 3×，`(0,0,960,540)` | 全幅，每参考像素为 3×3。 |
| 1280×720 | 4×，`(0,0,1280,720)` | 全幅，每参考像素为 4×4。 |
| 1025×769 | 3×，`(32,114,960,540)` | 左／右留 32／33，顶／底留 114／115。 |
| 240×135 | 1×，`(-40,-23,320,180)` | 左／右各裁 40，顶／底裁 23／22，保持 1:1。 |
| 逻辑槽 768×432、DPI 1.25、Render Scale 1.25 | 物理 960×540，3×，`(0,0,960,540)` | 与 DPI 1 的 960×540 世界色条一致；HUD 命中由当前 Canvas 和 DPI 换算。 |
| 0×0 后恢复到 1025×769 | 零尺寸暂停，恢复帧为 3×，`(32,114,960,540)` | 暂停时无世界纹理提交，恢复后读数、画面与命中同步。 |

## 5. 离屏验收检查表

实现后的候选固定同一 Git 提交及同一构建的 Release Editor、CLI、Player，记录三个 EXE SHA-256、GPU／后端、夹具版本或哈希、实际尺寸、DPI 和 Render Scale。复用 [Phase 2A 固定夹具、命令与像素断言](sprite-atlas-pixel-perfect.md#7-后台验收)。Editor 使用 `--nographics --verify-sprite-atlas-editor <输出目录>`（实现阶段接入），在临时项目副本通过正常菜单、控件命中和输入路由模拟操作；CLI 使用 `cook`，Player 使用 `--headless-capture` 和 `--simulate-click`。PNG 复核可见布局和反馈，报告读取实际控件边界、用户动作、所选资产键、运行分支及像素采样，以同一候选的保存副本验证 Editor 和 Player。

| 编号 | 模拟操作或输入 | 通过证据 |
| --- | --- | --- |
| A1 | 从 Assets 菜单创建图集，添加 Sprite 和目录（含重复键），编辑页上限或 Padding，Apply 后重开，再 Pack。 | 菜单、空态和完成态截图；作者文件与侧车配对、GUID 稳定。唯一条目去重；固定夹具 A／C 在页索引 0、B 在 1、Linear 在 2。页号、格式、矩形取自实际清单。 |
| A2 | 翻页、选 C、开启 Padding，先记录当前绘制顺序，再将 C 的独立源图从 sRGB 改为 Linear 并 Repack。 | 初始绘制绑定经过页 `0→1→0`。重烘焙后 C 的键和选中态保留，预览随 C 跳到线性页，按新清单核对范围、位置及占用率。报告确认父级绘制顺序仍为 A→B→C。 |
| A3 | 分别注入非法参数、缺失成员、跨图集冲突、超页与过期任务；单独破坏已发布一页。 | 保存或打包错误定位到输入，显示恢复动作。失败时发布索引、旧页哈希与之前一致；坏页条目报告源图回退，其他页保持命中。Preview 标示上次发布结果及过期原因。 |
| S1 | 打开 Multiple，手工切片、改名和重叠选取。用 35×26 输入预览 16×12 格网，使用格网后撤销／重做，再 Cancel。重开并重复操作后 Apply，切回 Single 后重新打开项目。 | 画布、Grid 预览和删除引用确认截图，格网为 2 列 2 行，右余 3 px、下余 2 px。取消时侧车哈希一致；保留矩形 ID 稳定，新 ID 不回收，旧显式子图和整图 ID 0 仍正确解析。 |
| S2 | 在位于 `(8,4,16,12)` 的子图 `#3` 拖动 Border 和 Pivot，撤销拖动；输入超边总和，再修正 Border 为 `[2,3,4,1]` 并 Apply。将子图赋给 SpriteRenderer 和 UiImage，比较 Simple、Sliced、Tiled。 | 每次拖动一次撤销，虚线与字段同步。L／B／R／T 对应源图虚线 X=10、20 和 Y=5、13，错误时 Apply 禁用。保存重开后两组件键、模式和尺寸一致；Game／Player 的 31×21 目标内，Tiled 中心分段为 `10+10+5` 和 `8+8+1`，取样验证四角、尾块及边缘。 |
| S3 | 制造空 Multiple、重复名称、无效矩形／Pivot、源侧车并发编辑，再删除被引用的子图。 | 无效时字段、错误文本和焦点位置可见，原侧车可比对。删除前列出已有引用，应用后占位显示 Missing Slice，Player 诊断指向原键并返回非零。 |
| P1 | Editor／Player 对照表中四个非零物理尺寸。Editor 额外模拟固定宽高比、DPI 1.25、Render Scale 1.25 及零槽尺寸后恢复。 | 报告核对实际槽、整数倍与带符号矩形。逐段采样固定夹具红／青色条，每段宽 `k`，起点为 `ox+156*k`。检查避开 HUD 的黑边、奇数不对称留边、小窗 1:1 裁切和零尺寸恢复。 |
| P2 | 在 1025×769 槽点击局部物理坐标 `(8,8)`、`(2,2)`，再从 Editor 槽外点按；在 1.25 DPI 下从实际按钮框反算逻辑坐标模拟点击。 | 世界黑边上的 `(8,8)` 命中并翻转一次，`(2,2)` 和槽外均无变化。高 DPI 按真实 Game 指针换算仍命中；以 Game 槽裁图与相同物理尺寸的 Player 世界区域对照。 |
| P3 | 编辑合法／非法值，切换投影／清屏、旋转、加入 3D draw、更换主相机；在副本注入非法设置或参考 RT 超限。再检查单精灵 PPU 失配、撤销、保存重开及 Play／Stop。 | 校验文字、启用状态及 Game 读数与实际分支一致。正常相机回退显示具体原因，恢复后倍数重新求解。单精灵失配有局部提示，世界倍数维持。Stop 恢复编辑设置与选中项。 |
| L1 | 以 1600×900、1024×720、880×640 的 Default／2 by 3 抓图，缩到 200 宽 Inspector、520 以下 Sprite Editor 并用 Tab／Esc 操作。 | 页签与按钮可访问，控件和焦点框在可视区内，滚动可达完整字段和错误行。报告记录关键控件实际边界，截图验证长名称、状态行、工具栏和纵向换行。 |

截图、控件边界、采样与诊断日志统一写入 `tmp/docs-artifacts/task_04ea4ff6/`。故障注入、保存与重烘焙只作用于复制的项目。真实键鼠捕获、系统焦点与 IME、原生 Dock 拖放以及跨屏 DPI 切换在独立会话验证或登记待测。本页为 UE 规格，表中运行结果待实现候选验收，并在功能交付时登记到 [测试批次](../testing-batches.md)。
