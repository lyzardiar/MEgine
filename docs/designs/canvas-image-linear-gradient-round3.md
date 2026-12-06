# Canvas Image 双色线性渐变与 Inspector 预览

任务 `task_01219559`。承接 [Canvas 投影与描边 §1–4](canvas-graphic-effects.md)、[Image Mask §3–4](canvas-image-mask.md)、[源纹理 Alpha 命中 §1–3](canvas-image-alpha-hit.md)及 [Prefab 受控字段与传播](prefab-instance-overrides.md)。本轮覆盖 Canvas 下的显式 `UiImage`，包括控件持有的 Image 与目标为 Render Texture 的 Canvas。

## 1. 宿主、字段与坐标

在 Image 内增加可选 `UiImage.linear_gradient`，每张图一份。未启用为 `None`，启用为 `Some({direction, reverse, start_color, end_color})`。默认启用值为 `Horizontal, false, [1,1,1,1], [0,0,0,1]`。方向仅 `Horizontal`、`Vertical`，颜色为有限 `[0,1]` 的 RGBA。移除 Image 随宿主一并移除设置；已有 Image 移出有效 Canvas 时保留设置，回到有效 Canvas 后恢复。控件辅助图元、Text、SpriteRenderer 及缺图诊断棋盘格沿用原绘制。

方向与端点基于 **最终布局的整个 Image 矩形**。在节点局部空间以左上为 `(L,T)`，以右、下为正向，宽高为 `W,H`。以绘制片元中心逆投影到局部点 `p=(x,y)`，水平 `t₀=clamp((x-L)/W,0,1)`，垂直 `t₀=clamp((y-T)/H,0,1)`，反向取 `t=1-t₀`，正向取 `t=t₀`。非正或无效尺寸按原空几何处理。布局及 Pixel Perfect 调整过的绘制矩形与取样共用同一映射，归一化坐标只计算一次，不额外取整。水平从左至右，垂直从上至下，反向不交换存储的颜色。

同一 Image 的所有图元共用这个坐标域。保比例留白没有片元，保比例后的有效像素仍按外框坐标求值。Sliced 的边、中、角和 Tiled 的每块及尾片连续跨缝，Filled 只揭示原外框内的对应部分，裁剪、填充动画及切片互换不重定标。图集 UV、纹理翻转、源切片边界保持原采样规则。局部坐标随 Canvas Scaler、节点旋转、镜像和三种 Canvas 投影变换，透视下使用同一局部平面点。Render Texture 回采样遵循现有的纹理取样、颜色空间及方向，渐变坐标仍来自消费该纹理的 Image。

## 2. 颜色、覆盖和输入

1. 先将两端点的作者 sRGB RGB 解码为线性 RGB，再按 `t` 对 **直通 Alpha RGBA** 各通道线性插值。Alpha 始终线性，Alpha 为零端点的 RGB 仍参与插值。记结果 `g`。原 Image 采样与 Image Tint 的计算保持既有路径，Tint 取控件状态解算后的有效颜色。在线性工作空间按 **纹理／实心源 × 有效 Tint × 渐变** 逐通道乘法计算，避免逐级量化。原宿主源覆盖 `A₀(p)` 含实际几何、纹理 Alpha、有效 Tint Alpha、圆角及自裁切。新可见宿主覆盖 `A(p)=A₀(p)×g.a`。叠加多个区域时沿基准对应用渐变后的各图元 Alpha 做正常 Alpha over。无组件及非法归档旁路原路径。
2. Shadow 与 Outline 共用 `A`。按基准 §2 计算 `shadow.a×A(p-offset)×G` 和 `outline.a×max(D_w(A)(p)-A(p),0)×G`，效果 RGB 只取各自效果色，原图 Alpha 为对应可见图元的 Alpha 再乘一次 `G`。保留 Shadow → Outline → 原图层序、色彩输出与 source-over。只启用渐变时沿既有 Image 绘制，不增设覆盖纹理、离屏 pass 或 CPU 逐像素读回。与效果同用时沿用已有覆盖预算。
3. RectMask2D（含 Softness）、ScrollRect、`clip_children`、目标视口和祖先模板按现有 ClipChain 执行。先形成局部渐变及效果覆盖，再对最终绘制应用硬裁剪或软裁剪覆盖；软裁剪对每层只乘一次。祖先 UiMask 只允许符合原模板深度的颜色通过。Image 自身为 UiMask 时，MaskPush／MaskPop 的模板写入与截止值仍取原遮罩采样，完全透明的渐变也保留原孔径和深度。可见遮罩图应用渐变，遮罩图隐藏时原图和效果颜色均为零输出。效果只读模板，不产生额外写入；无效遮罩沿用 fail-closed。
4. Image 的 Rectangle 和 Sprite Alpha 命中沿用原规则。Sprite Alpha 的 `a_src>0 && a_src>=threshold` 样本来自未着色源纹理，渐变 Alpha、Image Tint 和效果覆盖均不参与。Filled 保留矩形模式，祖先裁剪、遮罩、Raycast Target 与捕获规则继续按原逻辑判定。渐变编辑期间，同点、同源、同遮罩的命中接收者及事件序列保持一致，视觉透明区可命中合格源像素，投影或描边扩展不能新增命中。

## 3. 持久化与单步事务

- 新场景、新 Prefab 及旧 RON 缺字段默认为 `None`，写回时省略。当前参考 `MSCENE65`，以集成时版本 `N` 冻结旧归档布局并迁移到 `N+1`。覆盖旧 BIN、Prefab／Variant 内嵌 Image、实例物化、复制与撤销快照及 Cook。旧档缺字段后重开与旧图像基线一致。关闭渐变清除配置，重新开启取默认值，Undo 可恢复关闭前的完整设置。
- `ui_image.linear_gradient` 为单一可选值和单一 Prefab 覆盖键，整组端点、方向及反向均随该键保存、传播和还原。源变更传播到未覆盖实例；覆盖实例保留整组值，其他 Image 字段按原键传播。显式改回源值同笔消解键。字段还原只改本键，保留 Tint 等其他覆盖。丢源保留物化值与链接，Cook／Player 使用物化值。一次有效提交原子恢复作者值、Prefab 覆盖集及历史，Undo／Redo 各一步。
- 启用、关闭、合法方向或反向切换、一个色盘会话确认、Reset 各至多一笔。有限合法值写入前规范化负零；同值、取消、拒绝均为零笔。非法草稿保留最后一次合法预览；归档非法颜色保留原始数据，旁路渐变，显示字段错误和 Reset。可解析的未知方向不得回落为有效渐变；格式读取诊断遵循场景现有兼容规则。Reset 恢复已启用默认值，一次提交，Undo 恢复原异常值。Esc、编辑器窗口失焦、切选、进入 Play 取消未提交草稿。Play 查看运行快照，控件只读，Stop 恢复作者状态与历史。

## 4. Inspector 与预览 UE

- 在 Image 的 Tint 下方放置 `Linear Gradient` 开关。关闭态仅显示开关，开启后依次显示 `Direction`（Horizontal／Vertical）、`Reverse`、`Start Color`、`End Color`、预览和必要的状态提示。沿用编辑器颜色拾取器，包含 RGBA 数字输入与 Alpha；组件菜单中的渐变项显示渐变自己的 Reset／Prefab Revert，保留现有 Image 菜单行为。开始色／结束色各一个可聚焦入口，反向立即更新预览并保持字段标签与值稳定。
- 预览是只读色带，至少 `120×32` 逻辑像素，棋盘格底，以所选方向、反向及 §2 的相同插值展示 **渐变 × 有效 Tint**。竖向色带上／下对应宿主上／下；色带按自身宽高归一；参考底色和标题均清楚表明这是渐变色带。纹理、遮罩、投影、描边及 CanvasGroup 的最终结果在 Scene／Game 查看。草稿即时更新色带和 Scene 编辑预览，Game／Player、Cook、导出纹理及作者存档只见已提交状态。移动焦点到色盘子控件继续同一次会话，确认提交，Esc 关闭弹层并回焦原色块；有效确认后 Undo／Redo 同步刷新色带与 Scene。Play 期间色带读运行快照。
- **正常栏与窄栏**以 `880×640` 逻辑窗口为回放基准，栏宽分别 `320 px`、`200 px`。窄栏左右各 `8 px`，净宽 `184 px`。方向、反向、两色块及预览各占一行，字段标签和状态可在本行换行或另行显示。操作热区至少 `20×20 px`，独立、零横向溢出，必要时用 Inspector 竖向滚动，Tab 焦点滚入可见区域。拾色器依锚点放置并限制在窗口内，RGBA、Alpha、确认与取消可达。Tab／Shift+Tab 按显示顺序移动，Enter／Space 按控件既有语义激活，色带不占 Tab 位。可见焦点、非法值、只读和 Prefab 覆盖均沿用现有主题反馈。

## 5. 参考像素与验收

坐标以矩形左上角为原点，表内每列／行取 `(i+0.5)` 处。像素真值夹具在同一画面布置整数原点的 `4×4` Image，Overlay 1×，Point、无 MSAA、无后处理，RGBA8 sRGB 读回，除指定项外白色实心源、白 Tint、`G=1`、黑色不透明清屏和平直边缘。用标准 sRGB 分段函数 `D,E`。线性 source-over 完成后才用 `floor(255×clamp(E(rgb),0,1)+0.5)` 量化 RGB，Alpha 用相同舍入但不做 sRGB 编码。透明底仅比较最终合成 Alpha。表内 RGBA8 全部以四元组表示。

定义三条从索引 0 到 3 的像素序列。

| 序列 | 0 | 1 | 2 | 3 |
| --- | --- | --- | --- | --- |
| `C` 红 → 蓝，两端不透明 | (240,0,99,255) | (207,0,165,255) | (165,0,207,255) | (99,0,240,255) |
| `A` 红 Alpha 0 → 蓝 Alpha 1 | (93,0,34,255) | (133,0,105,255) | (133,0,168,255) | (93,0,227,255) |
| `M` 红 → 蓝，乘非白纹理及 Tint | (61,0,5,255) | (52,0,14,255) | (39,0,21,255) | (19,0,26,255) |

| 编号 | 回放与可验收结果 |
| --- | --- |
| CIG-01 方向、反向、端点 | 以 `x,y∈{0,1,2,3}` 表示 16 个像素。水平正向每点等于 `C[x]`，垂直正向等于 `C[y]`，水平反向等于 `C[3-x]`，垂直反向等于 `C[3-y]`。对 `A` 重跑四方向并套同一索引。透明底的水平 `A` 行 Alpha 为 `[32,96,159,223]`。实心与白纹理路线同判。用 `M` 校验乘法，纹理 sRGB RGBA8 为 `(255,255,128,255)`，Tint 为 `(128/255,1,128/255,0.5)`，`G=0.5`，水平正向每行等于 `M`。加入白纹理与白渐变关闭的旧输出对照。 |
| CIG-02 坐标域 | Simple 等比用 `8×4` 外框、方形纹理，X 有效列 `2..5` 的 `t` 为 `5/16,7/16,9/16,11/16`，两侧基线黑。Filled 右切至 50% 保留原前两列 `C[0..1]`；保持 0% 恢复原空绘制。Sliced／Tiled 用白纹理、正宽边框和非整倍尾片，跨每个分区用外框公式逐像素核对。覆盖图集邻片、断链棋盘格、Solid 圆角、Pixel Perfect、Scaler 0.5×／2×、旋转／镜像、Camera／World（含透视）和 Render Texture 的代表点。拐角、UV 和外部无片元沿用既有几何，套原几何控制组验证。 |
| CIG-03 裁剪、模板及效果 | 裁剪 `x<2` 得 `C[0], C[1], 黑, 黑`；以同场景无遮罩控制组实测的软覆盖 `s`，按 §2 将 Alpha 乘 `s`，另校验 `s=0.5`、`t=5/8` 的白色 Alpha 渐变 over 黑得到 `(152,152,152,255)`。送入独立祖先 UiMask，穿孔处保持控制背景，可见处使用原 `t`。以四列源 Alpha `[255,0,128,255]`、默认白 Tint、遮罩 cutoff `128/255` 测自身 Mask，Alpha 全零渐变与关闭渐变的模板事件、子图颜色和深度相同，验证两种 Show Mask Graphic 与无效遮罩。另用白色 Alpha `0→1` 渐变实心 `4×4`，红 Shadow 偏移 `(+4,0)`，背景黑，Y=1 时 X=4..7 的红通道为 `[99,165,207,240]`；透明底同段 Alpha 为 `[32,96,159,223]`。单独开青 Outline 宽 1，X=4、Y=1 为 `(0,240,240,255)`。两者同开验证层序和祖先裁剪外零输出。 |
| CIG-04 透明区命中 | 上层 Top 使用 CIG-03 的四列纹理，Point、Sprite Alpha 门限 `128/255`，同矩形 Under 接收穿透。四列中心的接收者为 `Top, Under, Top, Top`。关闭、Alpha 全零、反向和修改 Tint／效果的同源对照中，逐事件结果相同。Rectangle 四点均为 Top，祖先 Mask／RectMask2D 排除的点仍按原链被剔除；宿主外仅效果可见处由 Under 的扩展夹具或空目标接收。Top 捕获后改渐变，同点释放 Top 恰点击一次，Under 和 Cancel 均为 0。 |
| CIG-05 旧档、Cook 与 Prefab | 读独立冻结的旧 BIN 和缺字段旧 RON，确认 Image 字段缺省、旧画面零差，保存不写字段。场景、Prefab／Variant、当前 BIN／RON、Cook 往返并对账全部 RGBA、方向、反向及有／无值。两个同源实例分别为已覆盖和未覆盖，编辑开始色 Alpha 一笔写值和单一键，Undo／Redo 一步同时复原值、键与画面；源修改只传播到未覆盖实例，Revert 后两者跟源且独立 Tint 覆盖保留，最后测关闭、显式回源和丢源物化。 |
| CIG-UE-01 编辑与可达性 | 在 `320 px`、`200 px` 逐项检查开关、方向、反向、两色盘、RGBA、确认／取消、Reset／Revert 及预览。自动探针记录实际逻辑尺寸、控件矩形、内容区域、点击中心接收者、逐步焦点和横向溢出，全部按 §4。视觉复审核对两宽度正常、竖向反向、透明端点、拾色器展开及错误、Play 只读的真实离屏画面。 |
| CIG-UE-02 草稿、撤销与隔离 | 结合 CIG-05 在 Prefab 实例拖动 Alpha 并确认，只增加一笔；同值、非法、Esc、窗口失焦、切选、进入 Play 的回放均零新增。草稿只更新色带和 Scene，Game 对照像素与保存值保持，确认后两端更新，撤销恢复单笔。重放非法已存值、Reset 和 Undo，检查错误回现、预览旁路、Game 无作者导引。 |

## 6. 共享 Release 证据

程序提供生产路径的共用场景、Cook 输入和离屏回放，覆盖 CIG-01～05 及 CIG-UE-01～02。QA 在同一集成提交或默认三特性批次中只冻结一次 Release Editor／Player／CLI，复用 `tmp/shared-release-candidates/<shortSha>/`。运行 Editor Game 源工程、Player 源工程（未 Cook）及 Player Cook 工程；如 Cook 输出能由 Editor Game 直接加载，另做同投影回放。三条必跑路线使用同一帧尺寸、固定帧、清屏、选定 GPU 后端和夹具，比较 Editor 源与 Player 源、Editor 源与 Player Cook、Player 源与 Player Cook。Scene 同投影关闭作者导引后单独比 ROI。保存逐路命令与退出码、候选及输入／包指纹、ROI 与坐标、最大 RGBA 差、差异像素数、事件／模板／事务逐项判定。

基准 RGBA8 像素与公式的通道差 ≤1 LSB，裁剪外黑色、模板／命中事件和旧档逐值精确。双端同后台对应帧尺寸相同、全图最大通道差 ≤1 LSB，既有无渐变控制场景、透明渐变的模板深度与命中对照须零差。共享批次定向回归 Canvas Graphic Effects、Image Mask／RectMask、Image Alpha Hit 与归档／Prefab 受控字段。视觉使用同一冻结 Editor 和两档离屏回放产物。原始证据放在 `tmp/docs-artifacts/<执行任务 ID>/<shortSha>/`，任务记录保存复现命令和精简判定。
