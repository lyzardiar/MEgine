# Canvas 投影、裁剪与输入规格

任务 `task_5fc516d7`，对应路线图 Phase 2B 的多渲染模式与旋转命中。实现基线为 `rewrite/v2` 的 Canvas 集成 `8da98d5`、首帧 HUD 修复 `a847f15` 和台账 `17ccb13`。本规格交付 `ScreenSpaceCamera`、`WorldSpace`、子节点平面旋转、矩形裁剪和共用事件入口。`Mask`、`ScrollRect`、`InputField` 及自动布局组在后续任务接入。 [路线图](unity-capability-roadmap.md) · [Canvas MVP](canvas-2d-mvp.md) · [编辑器工作流](canvas-2d-editor-ue.md) · [图集与像素相机](sprite-atlas-pixel-perfect.md) · [批次台账](../testing-batches.md)

## 1. 场景字段和编辑行为

| 位置和字段 | 类型及缺省值 | 生效规则 |
| --- | --- | --- |
| `SerializedUiCanvas.render_mode` | `CanvasRenderMode`，`ScreenSpaceOverlay` | 枚举增加 `ScreenSpaceCamera`、`WorldSpace`。 |
| `SerializedUiCanvas.camera_binding` | `CanvasCameraBinding`，`Unassigned` | RON 取 `Unassigned`、`Entity(u64)`、`Missing(u64)`，数字为本场景相机实体记录 ID。Camera 模式需要显式相机，World 模式未指定时使用本视图实际出图的场景相机，Overlay 忽略绑定。 |
| `SerializedUiCanvas.plane_distance` | `f32`，`1.0` | Camera 模式根平面沿相机前向的距离，单位为世界单位。要求有限且 `near < distance < far`，区间使用实际投影的近远裁面。 |
| `SerializedUiCanvas.world_pixels_per_unit` | `f32`，`100.0` | World 模式每世界单位包含的画布布局单位数，要求有限且大于 0。 |
| `RectTransform.rotation_degrees` | `f32`，`0.0` | 非 Canvas 根节点绕局部 pivot 的 +Z 轴逆时针角度，单位为度，写入时归一化到 `[-180,180)`。运行时要求有限。 |
| 现有 `sorting_order`、`pixel_perfect`、`CanvasScaler` | `0`、`true`、`ScaleWithScreenSize`，参考 `[1920,1080]`、Match `0.5`、Scale Factor `1` | 排序适用三个模式。Scaler 作用于屏幕模式。像素吸附作用于屏幕模式中累积变换保持轴对齐的几何，World 始终按连续坐标投影。 |
| World 根的现有 `RectTransform` 和 `LocalTransform` | `size_delta=[100,100]`、`pivot=[0.5,0.5]`，局部 TRS 默认为单位变换 | `size_delta` 是固定布局尺寸，每轴有限且大于 0，pivot 每轴在 `[0,1]`。根 TRS 及场景祖先 TRS 决定空间姿态。 |

屏幕根铺满对应布局视口，忽略根 `RectTransform` 的位置、尺寸和角度及其场景 TRS。World 根使用 `size_delta` 和 pivot，忽略根的锚点、`anchored_position` 和 `rotation_degrees`。根的场景 TRS 由现有层级系统计算成 `WorldTransform`，其平移落在画布 pivot 上。子节点只用 `RectTransform` 表达布局和旋转。中间实体没有 `RectTransform` 时透传父空间、裁剪链和最近按钮。嵌套 Canvas 是独立绘制根，使用自身模式、排序和裁剪，仍服从场景祖先的启用状态。World 根若处在其他 Canvas 下，空间姿态仍取场景 TRS 链。循环层级由现有层级校验拒绝，运行时遍历须有防循环保护。

Inspector 在现有 Canvas 和 RectTransform 区域按模式显示有效字段，切换模式保留原有参数。相机选择器列出同场景 `Camera3D`，允许保存未绑定的草稿并显示原因。缺失槽显示保存的实体 ID。角度编辑、相机改绑和模式切换走场景事务，支持撤销和重做。Scene 视口的 RectTool 将拖拽起点和当前点逆投影至同一父空间，用两点差值更新 `anchored_position`。旋转节点用自身局部轴调整手柄。Scene 中 World 预览用编辑相机投影 World 根几何，Camera 根以 Game 相机的布局框供选取和编辑，预览相机不参与 Game 绑定或事件。切换到 World 时根尺寸小于等于零的草稿按无效几何处理，Inspector 应指出需填写的世界画布尺寸。

### 引用解析与版本

- 在 `crates/me-scene/src/format.rs` 的实体生成第二遍，用现有 `stable_id → Entity` 映射解析 `Entity(id)`，运行时持有含代际的 ECS 句柄。存盘时从同次快照的实体映射写回 ID。原本存在的实体暂时失活或缺少 `Camera3D` 时仍保留该引用。无法解析的 ID 保存为 `Missing(id)`，再次加载时保持缺失，避免误绑复用编号的实体。删除相机连同受影响的绑定作为一笔事务，撤销时用恢复实体的句柄重连，重做恢复缺失。场景快照和事务记录中的有效句柄随现有的恢复映射重绑。复制子树时重绑一起复制的相机，同场景可保留已验证身份的外部相机，跨场景的外部引用记录为缺失。
- 新 RON 字段用 `serde(default)`。v2 沿用按原文件同级顺序补索引的迁移，v3 保留既有同级序和 Canvas 参数，Phase 2A 的 v4 保留子图、Draw Mode 和像素相机设置。按 Phase 2A 先合入的路线，写出场景 schema `5` 和二进制魔数 `MSCENE05`。读取走无魔数 v2、`MSCENE03` 和 `MSCENE04` 的各自冻结归档布局，再补新字段默认值。新旧归档类型分开校验，识别到未知魔数或已知魔数下损坏归档时报格式错误。旧场景打开和 Play 仅在内存迁移，显式保存保留场景 `.meta` 字节和 GUID。既有旧 JSON 导入沿用原入口。
- Overlay 默认继续使用现有 `CanvasViewport`、`CanvasScaler`、边缘吸附、按子树裁剪、按钮和首帧 HUD 初始化。纯 Overlay 的零旋转路径保留现有坐标计算和目标像素取整顺序，包括窗口边界判定。加入旋转只改变指定子树的几何。旧场景的 Canvas 排序、布局与点击结果用 MVP 样例回归锁定。 [样例与命令](../../assets/canvas-2d-mvp/README.md)

## 2. 相机、视口与画布坐标

### 2.1 相机选择与失效

从同一帧场景提取结果取得出图相机的 `Entity`、视图矩阵、实际投影和视口。保持 `me-render` 现有的活动相机选择规则。默认编辑相机或运行时兜底相机的身份为空。有效相机要求存在 `Camera3D`、组件 `active=true`、场景层级启用，并且视图、投影及逆矩阵有限可用。正交和透视均支持。一个 Game 视图由一个场景相机出图。显式绑定的其他活动相机只有在该视图切换到它出图后才生效。绑定仅选择参考相机，不额外渲染相机或改变场景出图相机。

| 条件 | 对应画布结果与诊断 |
| --- | --- |
| Camera 为 `Unassigned` | 隐藏且无命中，`CameraRequired`。 |
| World 为 `Unassigned`，当前使用兜底相机 | 隐藏且无命中，`NoPresentedSceneCamera`。 |
| 绑定 `Missing` 或句柄已销毁、目标无 `Camera3D`、相机或其祖先失活 | 隐藏且无命中，分别给出 `CameraMissing`、`CameraComponentMissing`、`CameraInactive`。 |
| 有效的显式相机并非该视图出图相机 | 隐藏且无命中，`CameraNotPresented`。 |
| 无法求逆的相机或 World 平面、非有限值、非法根尺寸或平面距离 | 隐藏受影响根及其交互，`InvalidProjection`、`InvalidCanvasTransform` 或 `InvalidPlaneDistance`。非有限子节点角度只隐藏该子树。 |
| 游戏槽、目标或可见投影矩形面积为零 | 暂停该视图出图和交互并取消指针，恢复有效尺寸后重建。 |

诊断包含视图、画布名和实体 ID、模式、绑定 ID 及原因。同一连续故障只记一次，恢复再失败时记新事件。可修复的画布级故障不影响其他画布、世界渲染或 Player 退出码，Overlay 忽略无效相机字段。普通出视锥或裁剪为空属于可见性结果。

### 2.2 坐标与 DPI

- Game 内容槽 `S` 用左上原点的物理像素，排除编辑器面板和内容槽外的留边。输入先从宿主坐标换算到物理像素，再以 `(p - S.min) / S.size * T.size` 映射至最终目标纹理 `T`。Player 客户区即 `S`。Editor 渲染倍率只改变 `T`，DPI 只在宿主换算和现有 `ConstantPixelSize` 缩放中各按职责使用。新投影模式按目标屏幕矩形左上含、右下不含的规则过滤窗口点。
- 相机描述提供投影矩形 `R=(ox,oy,w,h)` 和实际可见矩形 `V`。普通相机 `R=V=T` 的全矩形。启用 Phase 2A Pixel Perfect 时，最终目标按内容槽物理尺寸输出，沿用 Phase 2A 的 1:1 合成。`R` 是参考 RT 经整数倍率映射后的完整矩形，`V=R∩T`。小窗口居中裁切时允许 `R` 的原点为负。World 和 Camera 按 `R` 投影后限制在 `V`，黑边不响应这两种画布。Overlay 仍覆盖完整 `T`，包括黑边。World Canvas 在最终目标绘制，沿用像素相机的实际世界投影和整数映射尺寸。
- 屏幕模式复用 `CanvasScaleSpec`。Camera 模式将 `R` 按 `S.size/T.size` 映回物理显示尺寸再求布局逻辑宽高 `(Lw,Lh)`，`V` 仅负责裁切。`ConstantPixelSize` 沿用 `clamp(scale_factor,.01,100)×max(DPI,.5)`。`ScaleWithScreenSize` 沿用 `exp2(lerp(log2(W/refW),log2(H/refH),clamp(Match,0,1)))`。World 忽略 Scaler，布局尺寸始终来自根 `size_delta`，窗口变化只改变投影和可见范围。

### 2.3 每种模式的投影

画布布局为 Y 向上。相机裁剪空间沿用引擎右手约定，前向为局部 `-Z`，WGPU NDC 深度为 `[0,1]`。相机模式以 `C = position + forward × plane_distance` 为根中心。从实际逆投影取视锥四角射线，与深度为 `plane_distance` 的相机平行面相交，按左下、右下、左上得到 `P00/P10/P01`。布局点 `(x,y)` 的世界位置为 `P00 + (P10-P00)×x/Lw + (P01-P00)×y/Lh`。输入使用同一平面逆变换。对于当前对称相机，`C` 映射至 `R` 中心。绑定相机的位姿变动后重建该映射。

World 根的局部布局区间为 `[-pivot×size,(1-pivot)×size]`。布局点 `(x,y)` 经 `WorldTransform × (x/PPU,y/PPU,0,1)` 转世界。顶点再经相机 `P×V_view`，透视除以 `w` 后映射到 `R`。根允许背面可见和命中，镜像保持几何和命中一致。近平面相交的四边形正常裁切，不能以某个角落在镜头后为由丢弃整个图元。

Overlay 使用原有像素映射，画布点 `(x,y)` 转为 `(x×Tw/Lw,(Lh-y)×Th/Lh)`。所有模式在窗口尺寸、DPI、内容槽、相机参数和层级变化后先更新投影及布局，再使用新的几何绘制和处理对应事件。

## 3. 节点变换、裁剪与绘制序

### 3.1 局部矩形和旋转

在父局部未旋转矩形上运行 `RectTransformSpec::solve`，令求得的最小点为 `a`，尺寸为 `s`，子节点 pivot 为 `v`。子节点自己的矩形为 `[-v×s,(1-v)×s]`，节点到父空间的变换为 `Translate(a+v×s) × RotateZ(rotation_degrees)`，父矩阵乘此矩阵得到节点到 Canvas 平面的仿射变换。子节点锚点针对父节点未旋转的局部矩形求解，祖先旋转逐层继承。零尺寸节点本体不绘制或命中，后代照常求解，若该节点开启子级裁剪则清空子级可见区域。

`UiImage`、九宫格分块、圆角和 `UiText` 都先在节点局部求形状，再用同一变换投影。文本的换行和对齐使用未旋转矩形，先在节点矩形内裁文字再投影。屏幕模式的 `pixel_perfect` 仅在累积变换为轴对齐时吸附最终目标边缘，命中、局部坐标反算和子级 Clip 使用同一吸附矩形。旋转后的斜边保留连续坐标。`preserve_aspect`、透明图素、圆角和字形只改变图元覆盖形状，输入区域仍为该节点矩形的可见部分。

### 3.2 裁剪契约

根默认继承有效视口裁剪。World 根矩形定义子节点布局空间，只有显式启用 `UiImage.clip_children` 时根矩形才裁后代。普通节点开启该值时，自己的图片及文字仍使用继承的 Clip，后代再叠加该节点的局部矩形。各级矩形在 Canvas 平面相交，旋转和透视下都保留边的实际形状。轴对齐场景继续走矩形相交和现有快路径。透视下用同一组局部裁剪面，可在投影前对凸多边形裁剪并保留纹理坐标、圆角坐标及字形插值，也可在片元用透视正确插值逐级测试。AABB 或 scissor 仅作粗裁。世界投影仍遵守视锥近远裁面。空交集使对应图元和命中候选不可见。命中矩形在局部空间包含左边和上边，排除右边和下边，以保证共边点击归属唯一。

### 3.3 合成与稳定顺序

以同一 `SceneRenderer::render_frame` 完成 `3D/正交清屏 → 世界 Sprite → WorldSpace → ScreenSpaceCamera → ScreenSpaceOverlay`。World Canvas 使用透明混合和画家顺序，场景物体、Sprite 和 Canvas 不共享深度测试或写入。本阶段交互遮挡与 Canvas 的绘制顺序一致，接入场景几何遮挡时需另有绘制和命中均可查询的遮挡契约。屏幕两种模式也不读写场景深度。

World 根按 `sorting_order` 升序、相机前向上的根 pivot 深度从远到近、层级先序号升序。深度相等由层级先序决定。屏幕模式分别按 `(sorting_order, 层级先序号)` 升序。各根内部以父先子后和现有同级序遍历，同级同序保留场景记录顺序。节点内先 Image（含所有九宫格块）后 Text。GPU 只可在原序列上局部合批或切换管线／纹理，同一模式的深度和 `sorting_order` 都不得跨越模式顺序。保留现有 2D 世界 Sprite 排序键。

## 4. 指针路由与控件接口

1. 从当前 Game 帧取窗口到目标的映射，按绘制序逆序查找可命中的节点。Camera 和 World 从 `R` 内的目标点求 NDC，逆投影 NDC 深度 `0` 和 `1` 得到近、远点，求线段与画布平面的交点。判断分母时按单位射线与单位法线点积，绝对值 `≤1e-6` 视为平行。非有限点、平行、线段之外以及 `V` 之外均无命中。将交点经画布平面和节点的逆变换还原至局部坐标，再检查节点矩形和同一裁剪链。Overlay 的零旋转快路径继续用既有目标像素命中，旋转时对映射后的画布点做逆变换。
2. `UiImage.raycast_target` 或 `UiText.raycast_target` 为真才进入候选。首个通过矩形和 Clip 检查的候选消费此次命中，返回该节点及其所属根和最近的 `UiButton` 祖先，按钮可以是节点本身。没有可交互按钮的挡板、禁用的按钮仍阻挡下面的画布。两个标志都关时继续搜索。不同模式或世界根的命中优先级只由绘制序决定，射线距离用于坐标和有效性计算。
3. 左键按下捕获可交互按钮。按下和释放都解析到同一可交互按钮才发一次 Click。在 Game 槽内移出再移回可释放触发，释放时被更上层元素挡住则取消本次点击。捕获随同一实体和根的有效代际保留，尺寸变化先重建布局，再用新坐标解析释放。节点销毁、停用、移到另一根、绑定失效、宿主取消、窗口失焦、编辑器暂停／停止及场景替换立即释放捕获。拖拽的 Move、Up 可送到捕获对象，点击判定仍使用即时 Hit。终止条件触发一次 Cancel，后续 Release 不补发点击。Play 初始化沿用首帧 HUD 同步，Stop 恢复编辑快照及选中项。
4. 宿主完成输入事件对应的视口、层级和相机同步后生成 `CanvasFrame`。排队事件按接收顺序使尺寸切换和按键可重放，旧视口的命中用于旧事件，新视口的命中用于切换后的事件。动作若改变启用、拓扑、遮挡顺序或者投影，下一事件和绘制前重新提取。编辑器只有已聚焦且未暂停的 Game 视口分发游戏事件，Scene 的拾取只操作编辑态。

### 共用运行时接口

| 接口职责 | 输入与输出 |
| --- | --- |
| `CanvasView` · `me-ui-bridge` | 用宿主的视图身份、`CanvasViewport` 和 `me-render` 的相机描述构造。相机描述包含出图实体、实际 `view_proj` 及逆、相机姿态、目标投影矩形和可见矩形。Editor、Player 和离屏入口共用描述构造。 |
| `CanvasFrame` · `me-ui-bridge` | `layout_frame(world, view)` 提取按绘制顺序排列的根和节点，记录布局矩形、节点到平面变换及逆、投影、`ClipChainId` 和场景实体。帧内提供 `project_local`、`window_to_local`、`hit_test`。`window_to_local` 附带视锥和 Clip 状态，支持捕获期间在矩形外继续求平面上的局部坐标。`hit_test` 返回可见节点、根、局部点、最近接收对象和阻挡结果。句柄限当前帧访问。 |
| `CanvasClip` · `me-ui` / `me-ui-bridge` | Clip 链条目带局部形状、变换及逆、父链。`push_rect` 及 `contains` 为 `UiImage.clip_children` 和后续 `RectMask2D` 共用。绘制与命中在同一父链上应用同一判定。以后接入模板或纹理 `Mask` 时，在该链增加相应的视觉裁剪和命中覆盖测试。 |
| `CanvasRuntime` · `me-ui-bridge` | 接收带 `pointer_id`、动作、物理坐标及时间顺序的样本。当前鼠标为 ID `0`。提供 `route_pointer`、`capture_pointer`、`release_pointer`、`cancel_pointer`。事件保留即时 Hit 与捕获接收者、视图/画布/节点、窗口/目标/局部点和旧点。层级接收链限定在当前 Canvas 根内。Button 以按下／释放／取消结果和既有 `CanvasClick` 动作桥兼容原逻辑。 |
| 后续控件接入 | `ScrollRect` 使用 Clip 链限定 viewport，在同一指针采样中把前后位置映射到同一个 viewport 局部空间后求增量，处理 Wheel 或取得拖拽捕获时明确消费事件并取消子按钮。本地 `focused_control` 按视图管理，`InputField` 点击用局部坐标定位光标，键盘与 `me-platform` IME 由聚焦的宿主视图转给该目标，暂停、失焦、隐藏和销毁时释放。 |

`me-ui` 持有纯数学和状态协议，`me-ui-bridge` 持有 ECS 投影与路由，`me-gpu` 消费保序几何和 Clip 数据。`canvas_draw.rs` 生成 Solid／Sprite／Glyph 的绘制数据，`frame_2d.rs` 合成各模式。Editor 的 `game_input.rs`、`canvas_preview.rs` 和 Player 的 `main.rs`、`presentation.rs` 提供宿主视图及输入，复用同一布局、命中和绘制入口。

## 5. 后台验收

本节命令验收功能实现后的同一候选。现有入口是 Editor 的 `--nographics --verify-canvas-editor`，以及 Player 的 `--headless-capture`、`--simulate-click`。实现任务提供新夹具、Editor 的 `--nographics --verify-canvas-render-modes <输出目录>` 和 Player 的 `--canvas-event-script <RON>`。新验收入口必须调用正式的编辑事务、场景加载、视口调整、输入路由和离屏渲染；用快照或纯数学测试补充断言。两端使用同一适配器和 sRGB 输出格式，记录候选提交、可执行文件 SHA-256、命令、退出码、样本尺寸、事件和诊断。所有生成的场景副本、事件脚本、日志和抓图写入 `tmp/docs-artifacts/testing-batches/canvas-render-modes/`。

### 5.1 固定夹具与预期

实现提交提供 `assets/canvas-render-modes/scenes/Main.mscene.ron` 和配对 `.meta`。夹具使用实色图元和无贴图的白 Quad Sprite，上色后可直接取样。背景使用正交 SolidColor 黑色清屏。基础场景的平面颜色使用下表对应的 0／1 RGB、alpha=1，圆角为 0。所有按钮的 Normal、Hover、Pressed、Disabled Tint 均为白色，每个按钮用 `ToggleEntityActive` 切换独立且远离采样点的状态标记，用实际变化和 Click 日志双重核对。

| 对象 | 场景数据 |
| --- | --- |
| 相机 `MainCamera` | 场景 ID `1`，位置 `(0,0,10)`，朝 `-Z`，正交半高 `3.6`，`near=0.1`、`far=100`，活动相机。基础夹具关闭像素相机。 |
| 世界 Sprite | 位置 `(0,0,0)`、缩放 `(10,4,1)`，无源图，红色，用于验证 Sprite 在 Canvas 下方。 |
| `WorldCenter` / `CenterButton` | `WorldSpace`，根位置 `(0,0,0)`，根尺寸 `200×120`、PPU 100，子按钮拉伸填满根，黄色。`camera_binding=Unassigned`。 |
| `WorldBack` / `BackButton` | `WorldSpace`，根位置 `(-3,0,0)`，世界 TRS 绕 Y 轴 `60°`，根尺寸 `200×120`、PPU 100，子按钮拉伸填满，蓝色。显式绑定 ID `1`。 |
| `WorldNear` / `NearButton` | 同 `WorldBack`，根深度改为世界 `z=2`，`WorldNear` 在层级中排于 `WorldBack` 之前。根下 `OuterClip` 居中 `120×60`、绕 Z 轴 `45°`，其子 `InnerClip` 尺寸 `80×40`、相对中心右移 10。两者 Image 透明、不开 Raycast、开启 `clip_children`。`NearButton` 在 `InnerClip` 下居中 `240×180`，绿色。 |
| `CameraCanvas` / `CameraButton` | `ScreenSpaceCamera`，绑定 ID `1`，`plane_distance=1`、`ConstantPixelSize=1`。按钮居中 `100×60`，青色。 |
| `OverlayCanvas` / `OverlayButton` | `ScreenSpaceOverlay`，`ConstantPixelSize=1`，按钮居中 `40×40`，品红色。 |

根 pivot 均为中心，根排序 `0`。非拉伸子节点锚点和 pivot 也为中心。`sorting_order` 同值时，`WorldNear` 后画，尽管层级比 `WorldBack` 靠前。在 `1280×720`，World 每单位投影为 100 px，`WorldNear` 中心为 `(340,360)`；在 `1024×768` 为 `(192,384)`。远离边界的下列 PNG 像素应精确匹配，点击应各产生一次表内按钮的动作。

| 检查 | `1280×720` | `1024×768` | 像素和命中 |
| --- | --- | --- | --- |
| 三模式叠放顶部 | `(640,360)` | `(512,384)` | `#FF00FF`，`OverlayButton` |
| Camera 覆盖 World | `(680,360)` | `(552,384)` | `#00FFFF`，`CameraButton` |
| World 覆盖 Sprite | `(720,360)` | `(592,384)` | `#FFFF00`，`CenterButton` |
| Sprite 可见且无 Canvas | `(800,360)` | `(672,384)` | `#FF0000`，无 Click |
| 等排序远近覆盖 | `(340,360)` | `(192,384)` | `#00FF00`，`NearButton` |
| 外层旋转裁剪排除 AABB 内点 | `(370,320)` | `(224,341)` | `#0000FF`，`BackButton`。在 1280 尺寸内点反算到根局部约 `(60,40)`，重投影闭环误差小于 `0.01 px`。 |
| 仅内层裁剪排除 | `(340,330)` | `(192,352)` | `#0000FF`，`BackButton`。根局部约 `(0,30)`，落在外层之内、内层上边之外。 |

### 5.2 Editor 无窗口验收

1. 验证器把夹具及侧车复制到 `<输出目录>/project/`。走现有打开场景、Inspector 编辑和保存入口。将 `OuterClip` 角度改 `0` 后撤销、重做，再恢复到 `45`，逐次断言字段值。另测模式切换、相机改绑、删除相机及撤销后重新绑定。保存基础夹具并重开，核对模式、距离、角度、根 TRS、同级序和相机实体关联，逐字节核对 `.meta`。输出副本由 Player 继续读取。
2. 进入 Play。在两种物理内容槽尺寸下抓取 Game 内容，验证 5.1 的取样及点击。把 `WorldBack.sorting_order` 临时改 `1`，`(340,360)` 应变为蓝色并命中 `BackButton`。再令两根距离相等、排序同为 0，验证层级靠后的根获胜。将 Overlay 按钮设为不可交互，中心点击无 Click 且 Camera 按钮不触发。关闭 Overlay 图元的 Raycast 后，中心点击透传到 `CameraButton`。为旋转节点加一行宽于矩形的 Text，验证局部换行、裁剪和原有 Image → Text 顺序。Play 内改动不落盘。暂停、失焦分别取消已按下指针，Stop 后核对编辑参数、脏状态和选中项。
3. 同一 Game 会话模拟尺寸、DPI 和 RT 改变。令 `S` 左上 `(120,70)`、物理尺寸 `1024×768`，`T=1280×960`、DPI=2。通过宿主输入逻辑点 `(336,227)`，断言其唯一物理点为 `(672,454)`、目标点为 `(690,480)`，命中 Camera，节点局部 x 为 `20`。槽外一点无命中。先在 `1280×720` 的 `(680,360)` 按下，再调整到 `1024×768` 并在 `(552,384)` 释放，应触发一次。将槽缩到 0 再恢复的过程中应取消捕获，释放无 Click，重新按下和释放正常。
4. 生成 `MissingCamera.mscene.ron` 副本，将 `CameraCanvas` 绑定改为 `Missing(999)`，其它字段相同。抓图预期 `(680,360)` 显示黄色，命中 `CenterButton`，只有一条 `CameraMissing`。另逐项在内存制造 `Unassigned`、相机组件缺失／与祖先失活、显式绑定到第二个活动且未出图的相机、距离等于 near、World 根零缩放和非有限子节点角度。断言原因码、无不可见根的命中、同视图 Overlay 始终可用。Camera 或 World 绑定故障在 Press 后发生时立即取消，修复后仅接受新的 Press。去掉所有活动相机时，World 自动绑定报告 `NoPresentedSceneCamera`。
5. 将相机临时改为透视，垂直 FOV 为 `2×atan(0.36)` 转成度，近远保持原值。`1280×720` 的 `(265,360)` 应命中 `NearButton`，并输出绿色，Camera 按钮在 `(680,360)` 保持原大小和输入。近平面隔离用例设 `near=1`，单个 Y 轴转 `60°` 的 World 根位于 `(0,0,9)`，按钮填满 `200×120`。可见的右半应绘制并在 `(700,360)` 命中，`(580,360)` 被近平面裁掉。根移到 `z=-101` 后应完全无绘制和命中。切换到无 3D draw、画面轴与世界 XY 对齐的正交相机，启用 Phase 2A 参考 `320×180`、PPU `32`，在 `1024×768` 验证 `R=V=(32,114,960,540)`。在 Overlay 临时加入左上角 `16×16`、距两边均为 0 的按钮，点击留边的 `(8,8)` 只命中该按钮。再以 `240×135` 验证 `R=(-40,-23,320,180)`、`V` 为完整目标，`R` 的中心射线映射到参考画面中心。

### 5.3 Player 无窗口复现命令

在仓库根目录运行下列 PowerShell 命令。`--canvas-event-script` 仅和 `--headless-capture` 一起使用，与 `--simulate-click` 互斥。事件脚本为 RON 顺序数组，`Resize(w,h)` 使用正式目标调整路径，`Move(x,y)`、`Press(x,y)` 和 `Release(x,y)` 使用正式物理像素左键路由。零尺寸事件挂起抓图目标，直至重新 Resize 到非零。每次点击输出既有 `Canvas click:` 行，Resize 事务和取消原因进入同次报告。每个独立命令都要求退出 `0`，可恢复的场景引用错误依照第 2 节记录。

```powershell
$proof = 'tmp/docs-artifacts/testing-batches/canvas-render-modes'
New-Item -ItemType Directory -Force -Path $proof | Out-Null
function Invoke-CheckedNative {
    param([string]$Exe, [string[]]$Arguments)
    & $Exe @Arguments 2>&1
    if ($LASTEXITCODE -ne 0) { throw "$Exe exited with $LASTEXITCODE" }
}
Invoke-CheckedNative -Exe 'cargo' -Arguments @('build','--locked','--release','-p','me-editor','-p','me-player')
$editor = '.\target\release\me-editor.exe'
$player = '.\target\release\me-player.exe'
Get-FileHash -Algorithm SHA256 $editor, $player
Invoke-CheckedNative -Exe $editor -Arguments @('--nographics','--verify-canvas-render-modes',"$proof/editor")
$project = "$proof/editor/project"
$scene = 'assets/canvas-render-modes/scenes/Main.mscene.ron'
$missing = 'assets/canvas-render-modes/scenes/MissingCamera.mscene.ron'
foreach ($view in @(@{W='1280'; H='720'; Points=@('640,360','680,360','720,360','800,360','340,360','370,320','340,330')},
                   @{W='1024'; H='768'; Points=@('512,384','552,384','592,384','672,384','192,384','224,341','192,352')})) {
    $base = @('--project',$project,'--scene',$scene,'--width',$view.W,'--height',$view.H)
    $size = $view.W + 'x' + $view.H
    Invoke-CheckedNative -Exe $player -Arguments ($base + @('--headless-capture',"$proof/$size-initial.png"))
    foreach ($point in $view.Points) {
        Invoke-CheckedNative -Exe $player -Arguments ($base + @('--simulate-click',$point,'--headless-capture',"$proof/$size-$point.png")) |
            Tee-Object -FilePath "$proof/$size-$point.log"
    }
}
Invoke-CheckedNative -Exe $player -Arguments @('--project',$project,'--scene',$missing,'--width','1280','--height','720',
    '--simulate-click','680,360','--headless-capture',"$proof/missing.png") | Tee-Object -FilePath "$proof/missing.log"
Set-Content -Encoding utf8NoBOM -LiteralPath "$proof/resize-events.ron" -Value @'
[
    Press(680,360), Resize(1024,768), Release(552,384),
    Press(552,384), Resize(0,0), Resize(1024,768), Release(552,384),
    Press(552,384), Move(620,500), Release(620,500),
]
'@
Invoke-CheckedNative -Exe $player -Arguments @('--project',$project,'--scene',$scene,'--width','1280','--height','720',
    '--canvas-event-script',"$proof/resize-events.ron",'--headless-capture',"$proof/resize.png") | Tee-Object -FilePath "$proof/resize.log"
Invoke-CheckedNative -Exe $editor -Arguments @('--nographics','--verify-canvas-editor',"$proof/overlay-editor")
```

验收时逐项比对 5.1 的初始 PNG 像素、按钮日志和状态标记。`missing.png` 的 `(680,360)` 为黄色，日志只有一次 `CameraMissing` 且仅 `CenterButton` 点击一次。`resize.png` 为 `1024×768`，`resize.log` 只出现一行 `Canvas click: button="CameraButton" count=1`，并记录零尺寸取消。Editor 在同尺寸、DPI=1 下的实际 Game 内容和 Player 的 5.1 非边缘采样逐点相同。旧 Overlay Player 使用两种尺寸复跑样例 README 的首帧、单击、双击、框外点击和精灵交叠检查。分别加载 v2、v3、v4 冻结二进制及对应 RON，核对第 1 节的默认值、场景同级序、Phase 2A 字段及 v5 RON／二进制往返，再用旧 3D 样例确认世界绘制及 HUD 合成。完成后在批次台账登记退出码、通过／失败／未执行项及证据目录。 [旧 Overlay 样例命令](../../assets/canvas-2d-mvp/README.md) · [批次台账](../testing-batches.md)
