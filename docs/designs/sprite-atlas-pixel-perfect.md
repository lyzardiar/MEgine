# Sprite 图集、切片与像素相机规格

任务 `task_fe34eb7f`，路线图 Phase 2A。基线为 `rewrite/v2` 的 Canvas 集成 `8da98d5`、首帧 HUD 修复 `a847f15` 和验收台账 `17ccb13`。[路线图](unity-capability-roadmap.md) · [Canvas MVP](canvas-2d-mvp.md) · [编辑器工作流](canvas-2d-editor-ue.md) · [验证台账](../testing-batches.md)

## 1. 范围与模块

交付 Sprite 源图及多子图导入、离线图集与分页、SpriteRenderer 和 Screen Space Overlay UiImage 的九宫拉伸／平铺、正交游戏相机的整数放大。Editor 的 Game 视口、独立 Player 和后台抓图复用运行时。Tilemap、动画、图集变体、有损压缩、旋转或紧轮廓装箱以及 Camera／World Space Canvas 沿用路线图的后续阶段。

| 模块 | 接入点和职责 |
| --- | --- |
| `me-asset`、`me-cli` | 扩展 `meta.rs`、`cooker/sprite.rs`、`cook.rs`。定义子图和图集格式、扫描侧车、解析依赖、确定性烘焙、验证和发布缓存。Editor 和 CLI 调用同一套烘焙器。 |
| `me-scene` | 在 `format.rs`、`canvas.rs` 和场景事务中持久化引用、尺寸和相机设置，迁移旧归档，覆盖 Play 快照及撤销。 |
| `me-render`、`me-gpu` | 扩展 `sprite_pass.rs`、`frame_2d.rs`、`ordered_quad.rs` 和着色器。解析图集采样描述，按父精灵顺序发出连续 Quad，合成像素相机的世界画面。 |
| `me-ui`、`me-ui-bridge` | 在 `me-ui` 提供纯数学的九宫几何求解，世界精灵与 Canvas 共用。由 `canvas_draw.rs` 将结果接入 `UiImage` 绘制和裁剪。 |
| `me-editor`、`me-player` | 扩展 Sprite Importer、Inspector、Project 子资产选择、Game 视口和 `presentation.rs`。两端共用 GUID 解析、图集回退和相机布局。 |

遵守 `scripts/check-arch.py`。资产、几何求解和 GPU 底座保持物理零 ECS，ECS 到 UI 的访问留在桥接层。烘焙与文件解析在载入、导入或重烘焙阶段完成，帧路径只读运行时描述和 GPU 句柄。

## 2. 源图、子图和场景引用

### 2.1 源图侧车

`AssetMeta.schema_version` 保留现有版本 `2`，在 `SpriteImportSettings` 增加带缺省值的 `mode: Single | Multiple`（缺省 `Single`）和 `slices: Vec<SpriteSlice>`（缺省空）。继续使用 `ImporterKind::Sprite`。源图及 `.meta` 成对移动和纳入版本，保留源图 GUID、PPU、Pivot、Border、Filter Mode 和 sRGB。原始像素沿用单 mip、原尺寸的 RGBA8 烘焙。

| 字段 | 类型与规则 |
| --- | --- |
| `id` | 非零 `u32`。新建子图时从侧车持久化的 `next_slice_id` 分配（缺省 `1`），递增且绝不回收。导入校验其大于现有最大 ID，溢出时拒绝新增。撤销删除恢复同一 ID，重建同名子图分配新 ID。撤销新增或重做时保留 ID 分配高水位。 |
| `name` | 非空，去除首尾空白后在同一源图内唯一，按大小写精确比较。仅作显示用途。 |
| `rect_px` | `[u32; 4]`，依次为 `x, y, width, height`。PNG 左上角为原点，Y 向下，半开区间。宽高大于零，检查加法溢出和源图边界。允许重叠切片，各自按完整矩形烘焙。 |
| `pivot` | `Option<[f32; 2]>`，子图左下角为 `[0, 0]`，缺省继承源图 Pivot。值须有限且在 `[0, 1]`。 |
| `border` | `Option<[f32; 4]>`，左、下、右、上，单位为源像素，缺省继承源图 Border。值须有限、非负，左右之和不超过子图宽，上下之和不超过子图高。允许零宽／零高中心。 |

PPU、Filter Mode 和 sRGB 在同一源图内共用。Sprite Editor 提交时要求 PPU 有限且至少为 `1`，新建子图默认写入零 Border，方便小切片独立设置。非法矩形、重复 ID／名称及空 `Multiple` 阻断保存导入设置和图集烘焙。旧 `Single` 素材的 Simple 继续使用现有 PPU／Pivot 处理，非法旧 Border 在运行时按零 Border 处理并告警。切换回 Single 时保留子图表和计数器，已存在的显式子图引用仍可解析，Project 面板在 Single 模式只展示整图。清空切片表属于显式删除。

下例为源图 `.meta` 中的 `sprite` 段，沿用当前 RON 定长数组的元组写法。

```ron
sprite: (
    pixels_per_unit: 100.0,
    pivot: (0.0, 1.0),
    border: (0.0, 0.0, 0.0, 0.0),
    filter_mode: Nearest,
    srgb: true,
    mode: Multiple,
    next_slice_id: 4,
    slices: [
        (id: 3, name: "Panel", rect_px: (8, 4, 16, 12), pivot: None, border: Some((2.0, 3.0, 4.0, 1.0))),
    ],
),
```

### 2.2 场景引用与解析顺序

保留 SpriteRenderer 和 UiImage 的 `sprite_guid: Option<AssetGuid>`、`sprite_path: String`，新增 `sprite_slice_id: u32`，缺省 `0`。解析出的键为 `(源图 AssetGuid, slice_id)`。ID `0` 始终表示原始整图，包含切换为 Multiple 的旧引用。图集只是该键的可选采样来源，场景保存时只写源图引用和切片 ID。

1. GUID 存在时，使用项目资产索引解析；路径是同一 GUID 的定位提示。索引可从资产与侧车对重新建立，移动资产时随侧车保留 GUID。若旧路径位置已被新素材占用，仍使用正确 GUID 对应的当前路径并报告路径过期。GUID 无法解析且提示路径指向不同 GUID 时，报告身份冲突。
2. 缺 GUID 的旧路径引用允许以侧车解析并在用户下次显式保存时补齐。作者新选子图时同时写 GUID、路径及 ID。路径按项目相对路径保存，统一 `/`，拒绝通过绝对路径、父目录或链接跳出项目资产目录。
3. 先验证子图 ID 和裁剪数据，再选择图集页或源图。已删除子图、缺失源图／侧车和身份冲突有独立诊断。Editor 显示缺失引用和现有白色／纯色占位。Player 继续对已赋值但无法解析的源图报启动错误，显式子图解析失败同样返回非零；无引用的 SpriteRenderer 和 UiImage 分别保留现有白色 Quad 和可着色／圆角矩形。

## 3. 图集定义、分页与重烘焙

### 3.1 作者文件

作者文件 `*.spriteatlas.ron` 使用版本 `1`，配同名 `.meta`，侧车 `importer: SpriteAtlas` 的 GUID 作为图集身份。字段及示例枚举写法如下。

```ron
(
    schema_version: 1,
    max_page_size: 2048,
    padding_px: 2,
    entries: [
        Folder(path: "assets/Phase2A/Sprites"),
        Sprite(guid: ((165, 92, 17, 216, 197, 129, 84, 107, 143, 65, 74, 20, 242, 125, 231, 142)), path: "assets/Phase2A/Hud.png", slice_id: 3),
    ],
)
```

- `max_page_size` 允许 `2048` 或 `4096`（默认 `2048`），`padding_px` 允许整数 `0` 或 `2..=8`（默认 `2`）。设置为 `0` 时无扩边。设置为 `2..=8` 时每侧留出对应像素并复制最近边缘像素，含角点及原始 alpha。
- `Sprite` 精确引用一个键，`slice_id: 0` 显式收录整图。`Folder` 递归展开规范化项目路径下、已有 Sprite 侧车的文件。仅扫描普通文件／目录，跳过符号链接、junction、隐藏目录和生成缓存。Single 展开整图，Multiple 展开全部显式子图。图集文件、非 Sprite 纹理与无侧车的图像不进入目录展开。
- 单图与目录展开按键去重；目录与文件缺失、显式子图无效、空图集均报错。一个 Sprite 键只能属于一个图集，跨图集冲突列出两个图集 GUID 和冲突键，拒绝发布新目录索引。不同切片可归属不同图集。

### 3.2 装箱和运行时描述

按 sRGB／线性格式分组并分别装箱。相同格式的 Linear 和 Nearest 条目可共享一页，采样方式随条目保存。每组按带 Padding 的高度降序、宽度降序、源 GUID 字节序和子图 ID 升序固定顺序。逐页从低序号尝试现有页，使用固定版本的矩形分配器（`etagere`）在 `max_page_size × max_page_size` 内分配，放不下则开新页。页序为 sRGB 组先于线性组，组内按创建顺序，`page_index` 从 `0` 连续编号。页输出裁到已使用的最大右、下边界（含 Padding），空白 RGBA 置零，保留一个 mip。禁用条目旋转、修边与自动缩放，使用 `Rgba8Srgb` 或 `Rgba8Unorm`，由页格式统一解码。

带 Padding 的单条目超过页上限、尺寸／字节数算术溢出或图集超过 `64` 页时烘焙失败，日志注明键、尺寸与上限。GPU 按实际页尺寸和设备上限检查，只上传当前场景引用命中的页。GPU 纹理表的绑定分页与资产分页各自使用原有职责，图集页得到普通纹理槽。

烘焙产物清单包含格式版本、图集 GUID、内容键、页序号／尺寸／格式／载荷哈希，以及从 Sprite 键到 `(page_index, content_rect_px, source_size_px, ppu, pivot, border, filter_mode)` 的映射。`content_rect_px` 排除 Padding，宽高等于原切片宽高。`source_size_px` 指裁剪后的精灵尺寸。采样 UV 按实际页宽高归一化，散图以原纹理尺寸执行同一换算。页号、UV 和 GPU 槽位均为运行时描述。

### 3.3 缓存、提交与回退

1. `me-cli cook <project> [--clean]` 与 Editor 的 Pack／Repack 使用同一入口。扫描 `assets/` 下作者文件和侧车。Sprite 图像沿无损 cook 路径，非 Sprite 资产继续走原有 cook。生成物写到项目 `Library/Cache/sprite-atlas/`，页复用 `.mcook` 纹理载荷。项目目录索引、图集清单使用带魔数和版本的 RON；进程载入时解析并校验，产物无独立资产 GUID 或侧车。
2. 内容键覆盖图集 GUID、格式／装箱器版本、规范化作者参数、展开后的排序键、涉及的源图字节哈希及有效导入参数和切片数据。文件枚举顺序、时间戳、绝对路径和未改变展开结果的路径提示不进入内容键。导入、增删文件、切片／设置修改及作者文件修改触发依赖检查，重复触发以同一个输入快照收敛。相同输入应得到逐字节相同的清单和页数据。
3. 先写并验证临时代际，再通过同卷原子替换发布项目目录索引。索引引用完整且不可变的一代，发布前核对依赖快照仍是当前输入，过期任务丢弃。失败保留上一次已发布索引和页，CLI 返回非零。普通 warm cook 跳过仍完整的同键代际。`--clean` 重新生成并验证后发布，原先清理整个 `Library/Cache` 的分支须避开图集目录，图集缓存回收避开当前目录索引与活跃渲染引用。
4. Editor 在帧边界整体切换 CPU 查找表与 GPU 页句柄，重建 Draw Packet，旧 GPU 资源保留至队列使用结束。每次载入／资产变更时验证命中的当前依赖键、版本、条目边界、页大小和内容哈希。代际过期、页丢失或损坏、设备超限、上传／槽位失败时，受影响的条目按原图及切片矩形绘制，用统一诊断记录图集／页和采用的源图。其它有效页可继续服务。相同故障每次载入或每一代只记录一次。有效源图可以独立运行，Player 启动无需先执行 cook，且启动时无需现场打包。源图与侧车仍随项目交付。
5. 旧资产改图集成员、重烘焙、缺页回退和恢复只影响采样描述。图集不改 PPU、Pivot、Border、色彩格式、采样选择、颜色或透明度，不串改场景和侧车。

## 4. Simple、Sliced、Tiled

### 4.1 尺寸和分块

SpriteRenderer 和 UiImage 增加 `draw_mode: Simple | Sliced | Tiled`，缺省 `Simple`。SpriteRenderer 增加 `size: Option<[f32; 2]>`，Sliced／Tiled 下以局部世界单位指定宽高，缺省为子图像素尺寸除以 PPU；运行时保留实体的世界变换及 Pivot。UiImage 以 RectTransform 求解出的外框为尺寸，Simple 沿用 `preserve_aspect`，Sliced／Tiled 填满外框。源切片 Pivot 只决定 SpriteRenderer 的几何原点，UiImage 由 RectTransform 的 Pivot 决定位置。

世界精灵边框和单 tile 的基准长度为源像素长度除以素材 PPU。UiImage 以 `源像素长度 × 100 / PPU` 换算为 Canvas 参考空间长度，再乘布局求得的每轴目标比例。对每轴，设目标长度为 `D`，换算后的两侧边长为 `a, b`。若 `a + b > D`，两侧同时乘 `D / (a+b)`，中心目标长度为零；否则中心取 `D-a-b`。压缩只改目标几何，源边框 UV 仍覆盖完整源边框。

- **Simple** 使用一个 Quad，保持既有外框算法、路径回退和 UV 翻转行为。
- **Sliced** 以两轴边框和中心为界拆成九个区域。角保留两轴边框基准长度并遵循缩小时的比例压缩；边沿长轴拉伸，中心双轴拉伸。跳过源或目标面积为零的区域。Border 全零时绘制一个拉伸 Quad。
- **Tiled** 的四角与 Sliced 相同；上下边横向重复，左右边纵向重复，中心双轴重复。重复区以未裁剪区域左上角为相位原点，尾部不足一个 tile 时裁减目标长度及对应 UV，原点和相位不受可见范围影响。Border 全零时平铺整个切片。源中心轴为零时对应区域跳过。计算发出的 Quad 数时使用受检算术，每对象上限 `4096`（含角、边及部分 tile），超限或溢出整对象回退为 Sliced 并告警。零尺寸不绘制；负数、非有限 SpriteRenderer 尺寸由 Inspector 拒绝，导入手写旧值时记录诊断并按自然尺寸绘制。

`flip_x`／`flip_y` 保留 SpriteRenderer 外框和 Pivot，按对应轴镜像内部的几何分区（含不对称边框、最后一块部分 tile）及采样。UiImage 保留原有 `clip_children`、`raycast_target`、按钮着色和矩形命中。每个分块共享继承裁剪，绘制分块不产生新的命中节点。画布像素对齐启用时，从未吸附的分割坐标计算 UV 并把共享目标边界一次性取整，丢弃坍缩块；裁剪发生在目标像素空间，保持已确定的平铺相位。

### 4.2 纹理边界和排序

切片坐标使用左上原点。若源切片左上为 `(sx, sy)`，其左、下、右、上边宽为 `(L,B,R,T)`，源 X 分割为 `sx, sx+L, sx+w-R, sx+w`，源 Y 分割为 `sy, sy+T, sy+h-B, sy+h`。Quad 在采样前按矩形边缘插值 UV；Simple 与 Sliced 的采样坐标限制在**整个切片**的首末 texel 中心以内，Tiled 限制在**完整源分块**边缘向内半个 texel 的范围（尾块用其裁短 UV，钳制范围沿用完整源分块）。例如内容横向像素区间 `[x, x+w)` 的采样钳制范围是 `[(x+0.5)/page_w, (x+w-0.5)/page_w]`；若某轴的源分块小于一个像素，该轴固定采样区间中点。裁剪、透明度和纹理色彩处理沿用有序 Quad 管线，所有页和散图均以 Clamp 采样，并禁用硬件 Repeat。

世界精灵父级沿用 `(SortingLayer, order_in_layer, quantized_world_z, hierarchy_order)` 排序，分块在同一父级位置连续提交，固定从上到下、从左到右。Canvas 沿用画布排序与层级绘制，节点内部图片分块完成后绘制文字。GPU 只在原提交序列内切换纹理绑定或分批，禁止按图集、页、纹理或 Draw Mode 重排。混合场景仍按 URP、世界精灵、Canvas 合成。

## 5. PixelPerfectCamera2D

### 5.1 启用条件和整数视口

在相机记录增加 `pixel_perfect_2d: Option<PixelPerfectCamera2D>`。字段 `reference_resolution: [u32; 2]` 缺省 `[320,180]`、每轴 `1..=4096`，`assets_pixels_per_unit: u32` 缺省 `32`、允许 `1..=4096`。缺设置或禁用时走现有相机。只对当前选出的正交主相机及无 3D 绘制项的 2D 场景启用，沿世界 `-Z` 观察且画面轴与世界 XY 对齐（相机提取后的 right/up/forward 分别与 +X/+Y/−Z 距离不超过 `1e-5`），启用时使用 SolidColor 清屏。相机仍沿用现有主相机选择及近远裁面。透视、旋转、Skybox、存在 3D draw、非法设置或参考 RT 超设备限制时使用正常渲染，并对已请求的设置告警；最小化到零尺寸时暂停绘制，恢复尺寸后重新求解。

以实际显示的 Game 内容槽或 Player 客户区物理像素 `W × H` 为准，参考分辨率记作 `Rw × Rh`。统一执行下列步骤。

1. `k = max(1, min(W div Rw, H div Rh))`，世界矩形尺寸为 `k × (Rw, Rh)`。居中偏移 `ox = floor((W-k*Rw)/2)`，`oy = floor((H-k*Rh)/2)`，用有符号整数计算。右／下侧承受多出的 1 个留边像素；偏移为负就把超出目标的部分裁掉，采样仍以完整矩形为基准。
2. 世界以 `Rw × Rh` 的离屏 RT 合成。每像素为 `1/A` 世界单位，`A = assets_pixels_per_unit`，正交半高为 `Rh/(2*A)`，半宽为 `Rw/(2*A)`。世界画面通过 Nearest 映射至上述整数矩形；外侧填充不透明黑色。窗口变更及 DPI 变更均用最新物理像素计算。
3. Game 视口在生效时直接输出物理槽尺寸、按 1:1 交给 Editor 合成器，跳过通用 `render_scale` 和额外的线性缩放。Game 面板自己的固定宽高比留边在此计算之前完成。Scene 作者视口继续使用原自由缩放，显示实际相机框。Player 窗口和抓图使用同一合成步骤。
4. 世界合成后，Canvas 覆盖整个游戏内容槽（包括世界画面的黑边），仍用自己的 CanvasScaler、像素对齐、命中路由和 DPI 桥接。窗口指针照常从槽位换算至画布。槽外的 Editor 面板留边或 Player 客户区外不产生 Canvas 点击。若后续提供世界拾取，使用 `(screen_px - [ox,oy])/k` 映射到参考 RT，世界留边无命中。

| 实际显示尺寸 | 倍率 | 世界矩形 `(x, y, width, height)` | 预期 |
| --- | --- | --- | --- |
| 960 × 540 | 3 | `(0, 0, 960, 540)` | 全屏每源像素为 3 × 3。 |
| 1280 × 720 | 4 | `(0, 0, 1280, 720)` | 全屏每源像素为 4 × 4。 |
| 1025 × 769 | 3 | `(32, 114, 960, 540)` | 右边 33 px、下边 115 px。 |
| 240 × 135 | 1 | `(-40, -23, 320, 180)` | 居中裁掉四周，保留 1:1 像素。 |

### 5.2 网格对齐

对启用的相机，设提取的世界位置为 `(cx,cy)`。参考 RT 左、上边对应的世界像素坐标为 `left=round(cx*A-Rw/2)`、`top=round(cy*A+Rh/2)`。世界点 `(x,y)` 的参考像素边界坐标为 `(x*A-left, top-y*A)`。使用双精度计算，`round` 对半值取远离零方向，奇数参考尺寸也能使世界网格对齐像素边缘。只修改渲染相机的数据，保留序列化设置、实体 Transform、Z、物理和排序键。

世界 Sprite 的有效 PPU 等于 `A`、Filter Mode 为 Nearest，且世界矩阵的局部 XY 基向量分别与世界 +X、+Y 单位向量距离不超过 `1e-5` 时，将外框左上角在参考 RT 坐标中取整，把同一偏移平移整个精灵，保留旋转等作者数据和九宫分块的相对几何。严格整像素覆盖还要求源子图像素网格对应整数的目标分割边界，适用于 Simple 的原尺寸、以及整数分区和周期的 Sliced／Tiled。PPU 不同、源图用 Linear、几何旋转、镜像 Transform 或非单位缩放时沿用作者几何和 Sprite 采样，世界 RT 仍作整数放大。Inspector 提示失配条件，UV Flip 可保持像素网格对齐。

## 6. Editor 工作流和旧版迁移

- Project 选择 Sprite 可切换 Single／Multiple、打开 Sprite Editor、手动创建或以等格网格生成切片、查看／编辑名称、矩形、Pivot 和 Border。格网按行优先创建完整网格，忽略不足一格的边余量；在 Apply 前预览并校验。重新切格时，对完整相同的矩形保留其 ID，其它新矩形分配新 ID；被移除的 ID 在 Apply 前列出引用警告。Apply 原子写回侧车并刷新子资产，Cancel 丢弃草稿。选择子资产或拖到 Inspector 时持久化源 GUID 和子图 ID。
- `Assets > Create > 2D > Sprite Atlas` 创建作者文件及侧车。Inspector 可编辑成员、页上限和 Padding，Pack／Repack 后显示各页尺寸、占用和条目；导入及烘焙失败显示到对应资源的诊断。SpriteRenderer Inspector 的 Size 在 Sliced／Tiled 模式可编辑；UiImage 的 Preserve Aspect 在 Simple 模式可编辑。正交相机 Inspector 提供启用项、参考分辨率与 Assets PPU，Game 视口报告实际倍率和裁切尺寸。
- 场景 RON 的新增字段使用 `serde(default)`。保留 v2 按文件同级顺序补索引的迁移，v3 保留已存的同级顺序，缺新字段时读取为整图／Simple／无像素相机。写入使用 schema v4。归档因组件布局变化写入 `MSCENE04`，保留 `MSCENE03` 的独立 v3 归档类型及现有无魔数 v2 解码，转换后补默认值。未知或损坏归档明确报错。继续使用现有旧 JSON 场景导入路径，旧 .meta 的 GUID 识别分支保留。
- RON、归档、撤销／重做和 Play→Stop 快照都包含新字段。读取和运行旧场景不写盘，显式保存保留场景 GUID 和侧车。Play 在快照后的世界中运行动作，Stop 恢复编辑数据、场景脏标记和选中项。旧场景未启用像素相机时保留当前 Game 缩放和 URP 合成，原 Canvas 样例 HUD 层序继续取自运行初始化。

## 7. 后台验收

本节定义 Phase 2A 实现后的验收。当前可用入口为 `me-cli cook`、Player `--headless-capture`／`--simulate-click` 和 Editor `--nographics --verify-canvas-editor`。`--verify-sprite-atlas-editor` 与新增图集输出由实现任务提供，验收通过要求 CLI、Editor、Player 来自同一候选。

### 7.1 固定夹具

实现提交提供 `assets/sprite-atlas-pixel-perfect/` 的源项目，以及用于 v2、v3 归档迁移测试的最小冻结输入。归档输入用旧版 Writer 生成后固定，用于验证真实旧字节布局。样例每个图片、发布给用户的场景和图集资产均带配对侧车。新增后台 Editor 验证将样例复制到输出目录的 `project/`，完成编辑后保存 `assets/sprite-atlas-pixel-perfect/scenes/Main.mscene.ron` 供 Player 使用。

| 夹具 | 固定输入与观察点 |
| --- | --- |
| 多页和格式 | sRGB 源图 `A`、`B` 各 `1536 × 1536`，页上限 `2048`、Padding `2`，GUID 字节序 A < B；同一图集中一个更小的 sRGB 切片 `C` 放入页 0，`A,C` 页 0、`B` 页 1，另一个线性小图独占页 2。两层以上的交叠绘制顺序为 `A(页0) → B(页1) → C(页0)`，取三个各自最上层的纯色采样点和一个半透明叠色采样点，以散图首帧为对照。 |
| 多子图与九宫 | 一张不对称高对比测试图使用稳定子图 ID `3`，尺寸 `16×12`、PPU `100`、Border `[2,3,4,1]`，四角使用四种纯色，中心使用逐行逐列可区分的色块。世界尺寸 `0.31×0.21` 与 Canvas 参考尺寸 `31×21` 的中心目标为 `25×17`，Tiled 应覆盖 `10+10+5` 列和 `8+8+1` 行。缩到 `3×2` 像素等价值时，左右边宽 `1、2`，上下边高 `0.5、1.5`，中心面积为零。验证 Horizontal／Vertical Flip、零 Border、单像素切片、零源中心及超出 `4096` Quad 的回退。 |
| 像素相机和输入 | 参考 `320×180`、A=32、相机在 `(0,0,10)`；Nearest 色条在参考 RT `[156,164) × [88,92)` 内，8 列红／青交替，首列纯红，邻列纯青。世界留边为黑色，Canvas 在目标顶边显示一个可点击的 `TopLeft` 按钮，`ConstantPixelSize` 且 `scale_factor=1`，固定像素框 `[4,28) × [4,24)`（后台 DPI=1）。按钮使用现有 `ToggleEntityActive`，在固定底色上切换纯色状态标记的可见性。 |
| 错误与重烘焙 | 准备重复切片 ID、越界矩形、重复图集归属、单条目超页、损坏页、缺页、有效源图但旧缓存过期、删除子图等可单独变更的副本。改一个源像素与一个 Border、在成员收录范围内移动源图及侧车、加入足以改变原有条目位置的新条目，始终保留有效引用的键，保存前后校验场景侧车字节。 |

九宫截图使用同一副本中的 `scenes/Slicing.mscene.ron`。以 `960×540` 抓取，正交半高 `2.7`、相机在 `(0,0,10)`、像素相机关闭，故世界每单位为 100 像素。目标矩形的左上角分别为世界 Sprite 的 `(100,120)` 和 Canvas UiImage 的 `(200,120)`（输出像素），两者外框均为 `31×21`。Tiled 世界中心末列从 `x=122` 开始，末行从 `y=137` 开始。Canvas 末列相对世界右移 100 px，末行一致。

### 7.2 命令

在仓库根目录执行。后台验证器负责创建输出目录和夹具副本，并在每次调用失败时返回非零。所有缓存破坏、故障注入、重复 cook 和保存都在该副本内执行。

```powershell
$ErrorActionPreference = 'Stop'
function Invoke-CheckedNative {
    param([string]$Program, [string[]]$Arguments)
    & $Program @Arguments
    if ($LASTEXITCODE -ne 0) { throw "$Program exited $LASTEXITCODE" }
}
$proof = 'tmp/docs-artifacts/testing-batches/sprite-atlas-pixel-perfect'
$editor = '.\target\release\me-editor.exe'
$player = '.\target\release\me-player.exe'
$cli = '.\target\release\me-cli.exe'
$project = "$proof/editor/project"
$scene = 'assets/sprite-atlas-pixel-perfect/scenes/Main.mscene.ron'
Invoke-CheckedNative cargo @('build','--locked','--release','-p','me-cli','-p','me-editor','-p','me-player')
Invoke-CheckedNative $editor @('--nographics','--verify-sprite-atlas-editor',"$proof/editor")
Invoke-CheckedNative $cli @('cook',$project,'--clean')
foreach ($size in @('960,540','1280,720','1025,769','240,135')) {
    $w,$h = $size.Split(',')
    Invoke-CheckedNative $player @('--project',$project,'--scene',$scene,'--width',$w,'--height',$h,
        '--headless-capture',"$proof/player-$w-$h.png")
}
Invoke-CheckedNative $player @('--project',$project,'--scene',$scene,'--width','1025','--height','769',
    '--simulate-click','8,8','--headless-capture',"$proof/player-click.png")
Invoke-CheckedNative $player @('--project',$project,'--scene',$scene,'--width','1025','--height','769',
    '--simulate-click','2,2','--headless-capture',"$proof/player-miss.png")
Invoke-CheckedNative $player @('--project',$project,'--scene','assets/sprite-atlas-pixel-perfect/scenes/Slicing.mscene.ron',
    '--width','960','--height','540','--headless-capture',"$proof/player-slicing.png")
Invoke-CheckedNative $editor @('--nographics','--verify-canvas-editor',"$proof/canvas-mvp")
```

### 7.3 逐项断言

| 验收 | 操作与通过条件 |
| --- | --- |
| Editor 保存与运行链 | 后台验证器通过 Project／Inspector 的正常编辑动作创建或重命名切片、应用、选入 SpriteRenderer 和 UiImage，编辑 Border、Draw Mode 和相机。执行 Repack、Undo／Redo、保存、关闭重开，比较引用三元组、设置、侧车 GUID、场景脏状态。通过 Game 视口正常输入进入 Play 并点击按钮，Pause 确认输入暂停，Stop 恢复编辑态和选中项。输出固定物理尺寸的 Game RT，分别验证常规 DPI、非 1 DPI、`render_scale=1.25` 的整数世界倍率及按钮命中。 |
| 图集路径及顺序 | 对同一副本执行 clean cook、warm cook 和二次 clean cook，比较排序后清单及页载荷 SHA-256。断言 3 页、A/B/C 页序、源裁剪与 Padding 像素、页格式和两种采样。开启图集后对照散图 RGBA，内部纯色采样精确一致，同一适配器下相同输入的线性／混合采样每通道误差至多 1。验证报告须读取实际精灵解析及绘制入口中的页、源矩形、纹理绑定顺序和四边形数量，覆盖 `0→1→0` 的父级提交顺序及 Canvas 图片、文字的遮挡，防止散图回退伪装成图集通过。 |
| 增量与异常 | 分项写入 7.1 的错误副本，逐项记录退出码和对应诊断。移动源与侧车后断言 GUID、子图 ID、场景引用和有效图集内容键一致。编辑源像素／Border 或加入导致重排的条目后重烘焙，断言键变化、条目可重新定位、GPU 切换前后帧各自引用完整同代数据。校验失败时发布索引和已发布载荷哈希保持原值。独立破坏一页再启动 Player，期望退出 0、缺页条目回退且其它页仍命中。删除子图和伪造冲突 GUID 分别触发明确错误及非零退出。 |
| 九宫几何与采样 | Editor 报告记录四角、边框、中心及尾块的目标端点、UV 和 Quad 数，验证 7.1 的分块数值。Editor Game 抓图和 Player 抓图检查四角、尾块、子图边缘无邻图串色；镜像后不对称边框位置对调。比较裁剪前后重叠可见区域，平铺相位一致。零源中心跳过对应区域，超限仅产生一次告警且输出匹配 Sliced。 |
| Player 整数像素与留边 | 检查每张截图的尺寸与第 5 节矩形。参考色条的首个纯红列在 `x=ox+156*k` 开始、宽 `k`，紧随的青色列同宽，取 `y=oy+90*k` 扫描 8 段。黑边取避开 Canvas 的像素，`240×135` 仍保持单像素色条。点击 `(8,8)` 位于世界留边且命中 HUD，标记翻转一次；`(2,2)` 与无点击画面相同。在 Editor 重复同一物理槽尺寸，与 Player 比较整个世界采样区及倍率，排除编辑器边框。 |
| 旧资产与归档 | 加载冻结 v2/v3 二进制和对应 RON，比较旧字段、同级顺序、默认 Simple／整图／相机关闭，完成 v4 RON 与二进制往返。打开未改的 Canvas MVP，在 1280×720 和 1024×768 通过其 README 的首帧、点击、重叠颜色与 HUD 检查。旧 3D 场景通过现有 Canvas 验证器的打开／Play 路径，对关闭像素功能的同输入做同适配器抓图对照。 |

验收记录包括候选提交、三个 Release EXE SHA-256、GPU／后端、物理槽尺寸、DPI、逐命令退出码、断言值和产物位置。原始 PNG、报告及日志留在 `tmp/docs-artifacts/`。实施时将变更路径、风险与待测项登记至 [docs/testing-batches.md](../testing-batches.md)，按功能任务合并批次记录实际结果。本规格为文档交付，运行验收待实现。
