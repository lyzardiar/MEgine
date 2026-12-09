# Canvas Image 按源纹理 Alpha 命中

适用 Editor Game 与原生 Player。沿用 `task_3c2931f7` 的源 Alpha 契约，`task_2303e295` 细化模式、翻转、叠层和验收边界。相关规则见 [Image Mask §3–4](canvas-image-mask.md) 和 [Canvas 三种渲染模式和输入](canvas-render-modes-and-input.md)。

## 1. 场景字段与 Inspector

- `UiImage.alpha_hit_threshold: Option<f32>`。`None` 使用既有矩形行为，也是新建和旧场景／Prefab 缺字段时的默认。`Some(τ)` 启用源 Alpha 命中，支持 `Simple`、`Sliced`、`Tiled`。`Raycast Target` 关闭时保留字段，图像不贡献命中。`Filled` 保留设置并沿用其 [矩形命中契约](canvas-image-fill.md)，切回支持的绘制模式恢复 Alpha 求值。
- `Raycast Target` 下方显示 `Hit Shape`，选项为 `Rectangle` 和 `Sprite Alpha`。选 `Sprite Alpha` 时初始化为 `0.05`，下方显示 `Alpha Threshold`；选 `Rectangle` 将字段设为 `None`。禁用 `Raycast Target` 或切到 `Filled` 时锁定这两项，已设置的值可见，并就地说明原因。有效绑定缺少可读源 Alpha 时在字段下显示 `Sprite alpha unavailable. Image pointer hits pass through.`，资产恢复后自动清除。200 逻辑像素宽允许标签与输入分行，选项、当前值、错误和键盘焦点均可见，支持确认与 Esc 取消。
- Inspector 接受有限 `0..=1`，`−0` 写为 `0`，非法输入保留上次值并提示有效范围。手写归档与运行配置的有限越界值按 `[0,1]` 求值，非有限值回退 `0.05` 并发去重诊断，运行求值不回写资产。选择模式或提交一个不同合法值各占一条场景事务；同值、取消和拒绝输入不产生事务。Prefab 实例把可选字段整体作为一个覆盖，撤销／重做与恢复覆盖回到原来的 `None` 或具体数值。保存重开和 Cook 往返保真；以 `MSCENE44` 为基线，按合入时实际版本冻结旧布局并迁移场景及嵌入的 UiImage，覆盖旧二进制场景和 Prefab 读取。

## 2. 采样源、映射与裁剪仲裁

1. 沿用 Canvas 命中逆投影、`RectTransform` 范围、`CanvasGroup`、绘制逆序、激活状态和 `ClipChain`。依次通过视口／视锥、现有矩形裁剪与 `UiMask` 命中链后，再评估图像贡献。在 `Sprite Alpha` 模式下，采样区域来自同一帧图像实际 `SpriteQuadRegion` 几何，坐标取渲染使用的目标空间，包含现有像素对齐；左／上包含，右／下剔除，相邻区由从该边开始的区接收。`Simple` 使用等比留白规则，`Sliced` 使用同比折叠的九宫格，`Tiled` 用各块的实际相位、尾片和原采样边界，超过 4096 块沿用绘制的 `Sliced` 回退。
2. 复用 Image Mask 的 CPU Alpha 存储及 `CpuMaskSampler`，扩展发布范围至启用 Alpha 命中的图像。按 Sprite 引用解析源切片，已 Cook 的有效图集页可提供相同基础层 Alpha，页不可用时走同一源图回退；页布局无法无损对应源切片时同样走源图。以 Sprite **源导入**的 `Point`／`Bilinear` 为命中滤波权威，打包页的绘制滤波覆盖值不改变结果。`Point` 取纹素，`Bilinear` 按半纹素中心钳制到切片或九宫子块，尾片沿用完整源子块边界。Alpha、切片布局、源滤波和资源版本必须作为同一快照发布；换图、丢失、重烘焙或热重载时下一次布局及输入使用新快照。
3. `A > 0 && A >= τ` 才命中，边界相等放行，`τ=0` 仍穿过纯透明，`τ=1` 仅完全不透明放行。使用源纹理 Alpha，忽略 tint、控件状态颜色、`CanvasGroup.alpha` 数值、圆角着色和绘制混合；已有整体可见性、Raycast 分组及模态规则照常判定。留白、未覆盖的九宫区域或点在图像区域外视为 `A=0`。空绑定、无效 GUID／切片、确实无可读 Alpha 均使图像贡献不命中并继续向下寻找，资源诊断按视图、实体与原因去重。矩形模式无需读取 Alpha，保持该节点原有命中结果。
4. Alpha 门限只过滤当前节点的 **UiImage** 候选。若一个按钮依赖同实体图像提供命中，过滤后也就没有由这张图像路由的按钮命中。后代或同节点的文本链接、独立输入框及其他有独立命中贡献的控件仍按自身区域和既有优先级判定。Alpha 门限不加入裁剪链，不修改绘制、后代布局、`UiMask` 阈值、`clip_children` 或 `RectMask2D`，也不改变导航／读屏通过语义渠道的激活。宿主同时挂 `UiMask` 时，宿主图像需要同时通过其既有 Mask 命中链及本门限，后代只受既有 Mask 链约束。

### 2.1 首期采样范围

| 场景 | 命中坐标与回退 |
| --- | --- |
| `Simple` | 将反投影点换算到该帧绘制矩形，按矩形内相对位置映射至图像源切片。启用 `Preserve Aspect` 时，采样矩形为居中的等比框，留白直接穿透。 |
| 图集裁切 | 按有效 `Sprite` 引用和切片 ID 确定源区域。首期支持保持尺寸与朝向的矩形图集子图。先映射至切片内，再加实际源图或图集页的像素偏移。padding 和相邻子图均在取样范围之外。页缺失或不能对应原切片（例如旋转打包或裁掉透明边）时，尝试原始源切片。两条路线都无可用像素时只跳过该图像贡献。 |
| 翻转 | `UiImage` 首期无独立 `Flip X/Y` 或负 UV 功能。`Simple`、`Sliced`、`Tiled` 都按本地绘制分区的源方向采样。若有效 World Canvas 变换使屏幕上的画面镜像，先按同一变换反投影回本地，再取样一次。局部纹素方向固定，屏幕上的透明孔随图像镜像。 |
| `Sliced` / `Tiled` | 先选绘制实际覆盖的分区，再用该区源矩形参数取样。`Sliced` 使用九宫边及压缩后的中心。`Tiled` 使用实际重复相位与尾片，滤波限制在完整源子块内。请求超过 4096 块时使用绘制回退后的 `Sliced` 分区。 |
| `Filled` | 首期使用完整 `RectTransform` 的既有矩形命中，仍通过视口、遮罩和 `Raycast Target`。水平、垂直和径向填充统一适用，含 `fill.amount=0` 和未绘出的区域。切回支持的模式时使用保留的阈值和当前源快照。 |
| 动态 GPU 像素 | 首期读取 Sprite 基础层源 Alpha。仅绑定 RenderTexture 时没有 Sprite Alpha 来源，启用门限的受支持模式按无可用像素处理。运行时 GPU 读回和 RenderTexture 覆盖 Sprite 后的逐像素匹配留待后续。 |

### 2.2 候选顺序与接收者

Editor Game 与 Player 都以 `me-ui-bridge` 的 `CanvasFrame::hit_test_detail` 和 `CanvasRuntime` 为准。候选按已发布节点的绘制逆序拾取。Canvas 根沿用相机顺序、渲染模式、`sorting_order`、深度及同键层级顺序，根内沿用父子和兄弟绘制顺序。通过 Alpha 门限的候选保留原位置。候选只有图像贡献且门限失败时，迭代继续扫描后面的候选，直至找到有效命中或返回空。禁用但仍挡射线的控件及模态阻挡按各自既有规则处理，原始命中实体与事件接收者由既有路由确定。

## 3. 捕获与采样更新

Press、未捕获 Move 和目标选取时的滚轮均使用最新的命中树。透明孔往下找到的对象可以接收新的完整手势。已捕获时，图像采样、阈值或绑定变化只改当前位置的悬停／按压命中结果，单凭它们不发 `Cancel`，也不把这次手势交给下面的对象。仍有效的既有拖动捕获继续收 Move／Release，沿用原有拖动坐标。释放型操作只在 Release 的当前有效命中仍路由到 Press 捕获的接收者时提交；若落空或改命中底层，释放并产生零次点击，期间恢复为同一接收者可正常提交一次。刷新后的同一窗口坐标也要重评估按压外观。节点失活、真正裁空、父遮罩失效、模态切换和滚动接管继续按旧有效性规则取消。诊断缺图时不得把图像自身的采样失败提升为接收者或 Canvas 整体失效。

## 4. Editor Game／Player 共享真值夹具

同一可重放工程及 Cook 输出。源图 `5×5` RGBA8、PPU `100`，四边各 1 纹素，每行 Alpha 从左到右 `[255,0,128,255,0]`。散图切片与图集子图使用相同内容，图集配置零 padding，子图右侧紧接不透明邻图。夹具含源 `Point` 与 `Bilinear` 两份配置，另测图集绘制滤波与源滤波不同。所有坐标是图像外框内左上为原点的目标坐标，Y 向下。表内基准缩放为 1，关闭像素对齐以保留小数边界，夹具阈值 `128/255` 使用同一 `f32` 归一值。每个区域上层为 `Top` 图像（可路由同实体按钮），下层同矩形为不透明 `Under` 按钮。除明确遮挡与覆盖的变体外，`Top` 未通过即由 `Under` 命中。命中 ID、事件次数和次序精确匹配，报告 Alpha 容差 `1e-6`。

| 编号 | 操作与双端期望 |
| --- | --- |
| AH-01 旧档、矩形与阈值 | `Simple` 50×50，Y=25，X=`5,15,25,35,45`。Point 真值分别为 `255,0,128,255,0`（单位 `1/255`）；阈值 `128/255` 的赢家为 `Top, Under, Top, Top, Under`。在 `129/255` 时 X=25 改为 `Under`；在 `0` 时透明列仍为 `Under`；在 `1` 时只保留两列 255。冻结旧档、缺字段 RON 及新档 `None` 的五点均为 `Top`，`Raycast Target` 关闭后纯图像五点均为 `Under`。 |
| AH-02 图集、散图、滤波与缺图 | 对 AH-01 全量复跑散图、图集、页缺失而源图可用，结果一致且报告资源路线。Bilinear 在 Y=25、X=`20,30,49.75` 的 Alpha 为 `64/255,191.5/255,0`，赢家为 `Under,Top,Under`；右侧不透明邻图无贡献。图集绘制滤波反转后输入结果仍按源滤波。空绑定、坏切片与图集及源均缺失分别验证只穿过图像、诊断去重，恢复有效源后 X=25 当次重建即可重新命中。 |
| AH-03 Simple 等比与 Sliced | `Simple` 外框 50×70，等比框 Y=`[10,60)`；X=25，Y=`5,10,59.5,60` 的赢家为 `Under,Top,Top,Under`。`Sliced` 框 11×5，Y=2.5，X=`2.5,5.5,8.5,10.5` 的 Point 赢家为 `Under,Top,Top,Under`，Alpha=`0,128,255,0`。横向压至 1.5 时中心宽为 0，X=`0.375,1.125` 为 `Top,Under`（255、0）。 |
| AH-04 Tiled 与尾片 | `Tiled` 框 9.5×5，Y=2.5，横向中心 `[1,8.5)`，周期 3。Point 的 X=`1.5,2.5,3.5,4,5.5,7.5,8.25` 命中 `Under,Top,Top,Under,Top,Under,Top`，Alpha=`0,128,255,0,128,0,128`。Bilinear 在 X=3.875 采 `255/255`，X=8.375 采 `112/255`，后一处从尾片按完整源子块求值并命中 `Under`。200×200 请求 4624 块，回退至 Sliced；Y=100、X=`34,100,166` 的 Point Alpha=`0,128,255`，赢家为 `Under,Top,Top`。 |
| AH-05 裁剪、独立贡献与投影 | 在 Overlay 以基准和 0.75 倍客户端运行 AH-01。Camera／World 各用既有投影把同样的局部点送入（World 加有向变换），赢家不变。祖先 `RectMask2D`、祖先 `UiMask` 分别排除本来通过的 X=5，图像均落选。图像自身 X=15 未通过时，放在其上同位置的独立子按钮、以及共址的独立输入区／文本链接分别仍可命中。宿主加 `UiMask` 后，将宿主阈值设 `129/255`、Mask 阈值设 `128/255`，X=25 子按钮仍可命中；移开子按钮后宿主图像落选。覆盖 tint 降为 0、分组禁止射线及 `Filled` 切回的兼容行为。 |
| AH-06 捕获期间变化 | 在 X=25 对依赖图像的 Top 按钮 Press。同坐标将阈值从 `128/255` 升为 `129/255`、换成透明切片、使绑定失效三组分别复跑。重建后立即失去按压外观，捕获仍为 Top，Cancel=0；Release 时 Top=0、Under=0，随后在该点重新 Press／Release 只使 Under 点击一次。另复跑松手前恢复原采样，Top 恰点击一次。由有效图像起手接管滚动的变体跨透明区域及采样变化后继续拖动，禁止底层串击。追加真正使 `UiMask` 祖先失效的变体，仍发一次 `ReceiverInvalid`。 |
| AH-07 Inspector 与序列化 | 200 px Inspector 做键盘开启、同值、Esc、合法值、非法值、`Raycast Target`／`Filled` 锁定和缺图恢复。检查撤销深度、Prefab 覆盖恢复、旧档 `None`、场景 RON 保存重开、新版 Cook 读取，Editor 和 Player 对恢复后的场景重跑 AH-01。 |
| AH-08 World 镜像 | 沿用 50×50 `Simple`、Point 和 `128/255`。正交相机正对 Canvas 并保持 1:1 屏幕尺度。将 Canvas 轴心设在两个图像的共同中心，根 X 轴缩放设为 `-1`，局部 `(x,y)` 映至屏幕框 `(50-x,y)`。用屏幕框内 X=`5,15,25,35,45`、Y=25 探测，局部 X=`45,35,25,15,5`，Alpha=`0,255,128,0,255`，赢家为 `Under,Top,Top,Under,Top`。 |
| AH-09 排序、缺图和完整手势 | 同一父节点下，重叠的 `Top`、`Under` 均可接收点击。按 AH-01 初始绘制顺序在 `(25,25)` 完整点击，累计 `(Top, Under)=(1,0)`。阈值升至 `129/255` 后在同点再完整点击，累计 `(1,1)`。清空源绑定后在 `(5,25)` 完整点击，累计 `(1,2)`。禁用 `Under` 的 `Raycast Target` 后同点原始命中为空。恢复初始绑定、阈值和 `Under` 的 `Raycast Target`，调换两者兄弟顺序，使 `Under` 后绘制。同点完整点击只增加 `Under`，累计 `(1,3)`。 |
| AH-10 Filled 回退 | 保持 `Top` 在上、门限 `128/255`，同一外框对 Horizontal、Vertical、Radial90、Radial180、Radial360 各设 `fill.amount=0`，在透明列 `(15,25)` 完整点击均只触发 `Top` 一次。设 `Horizontal + Left` 及 `fill.amount=0.25`，绘制只覆盖左侧 12.5 像素，在 `(15,25)` 完整点击仍只触发 `Top` 一次。恢复 `Simple` 后在同点完整点击只触发 `Under` 一次。 |

## 5. 无头证据与候选复用

程序提供 `me-editor --nographics --verify-canvas-image-alpha-hit <报告目录>` 和 `me-player --nographics --project <共享已 Cook 工程> --canvas-image-alpha-hit-report <报告目录>`，共用场景与事件序列并走生产输入。报告按用例记录窗口和局部点、源路线、滤波、Alpha 或失败原因、阈值、候选实体与最终接收者、捕获、Cancel 和实际点击计数。断言失败返回非零。AH-07 的 Inspector 作者操作使用 `me-editor --nographics --verify-canvas-image-alpha-hit-authoring <报告目录>`，需离屏取证时可加 `--canvas-image-alpha-hit-capture`。

QA 按集成提交或默认三特性批次复用已冻结 Release，统一位于 `tmp/shared-release-candidates/<shortSha>/`。仅缺同版本候选时由本候选单构建一次，记双方二进制和夹具／Cook 指纹。复用 AH-01～07 的回放和作者验证。AH-08～10 是新增规格断言，以相同的生产输入入口补测。批次同时覆盖既有 Canvas Image Mask、Image Fill 和指针捕获回归。报告和走查证据存于 `tmp/docs-artifacts/canvas-image-alpha-hit/`，视觉消费同一候选的 AH-05／07 取证。
