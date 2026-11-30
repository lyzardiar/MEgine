# Tilemap 网格、瓦片资产与分块渲染规格

任务 `task_7903a9ae`，对应 Phase 2C。首版交付矩形 `Grid2D`、静态 `TileAsset`、稀疏 `Tilemap`、分块渲染和 Tile Palette 的单格画笔、擦除、取样及撤销。本次集成提供 RuleTile 八邻域派生接口、合并矩形碰撞和 SolidCell 轮廓。规则资产的编排与序列化、动画瓦片、等距／六边形网格及填充工具留给后续任务。 [路线图](unity-capability-roadmap.md) · [Sprite 图集规格](sprite-atlas-pixel-perfect.md) · [2D 物理规格](physics-2d.md)

## 1. 组件、坐标和分块

`Grid2D` 是场景实体上的组件，`Tilemap` 位于它的直接子实体，一个 Grid 可挂多张 Tilemap。Grid 的已传播 `WorldTransform` 定义共同的网格平面。Tilemap 子实体局部 TRS 固定为单位变换，排序属性独立。移动地图位置或旋转时编辑 Grid。父级有效性、组件启用和祖先激活沿用场景层级规则。无 Grid、非单位 Tilemap 局部 TRS、非有限或退化的 Grid 矩阵隐藏受影响层并记录诊断，其作者数据保持可编辑与保存。Grid 支持世界 XY 平面内的平移、绕 Z 旋转、非均匀缩放和镜像。平面倾斜、剪切和不可逆变换由编辑校验拦截，手写数据加载后按无效网格处理。

| 字段 | 类型和默认值 | 规则 |
| --- | --- | --- |
| `Grid2D.layout` | `GridLayout2D::Rectangular` | 首版唯一布局，局部 XY 从左下向右上，Z 为 `0`。 |
| `Grid2D.cell_size` | `[f32; 2]`，`[1.0, 1.0]` | 单位为网格局部世界单位，有限且每轴大于 `0`。单元无间距。 |
| `Tilemap.enabled` | `bool`，`true` | 与实体及祖先启用共同控制绘制和画笔目标。 |
| `Tilemap.sorting_layer` | `String`，`"Default"` | 复用 Sprite 的排序层表及未知层回退。 |
| `Tilemap.order_in_layer` | `i32`，`0` | 作用于整张 Tilemap。 |
| `Tilemap.color` | `[f32; 4]`，`[1.0, 1.0, 1.0, 1.0]` | 线性 RGBA 乘色，与 `TileAsset.tint` 相乘。分量须有限且在 `[0,1]`。 |
| `Tilemap.tiles`、`Tilemap.chunks` | 空的瓦片引用表与分块列表 | 只序列化当前有占用格的块和被引用的瓦片。 |

格坐标 `CellCoord { x, y }` 使用 `i32`，每轴有效范围为 `[-1048576,1048575]`。格 `(x,y)` 在局部空间覆盖 `[x·sx,(x+1)·sx) × [y·sy,(y+1)·sy)`，格中心为 `((x+0.5)·sx,(y+0.5)·sy)`。网格原点为 Grid 的世界原点。世界点通过相同 Grid 变换的逆变换得到局部 XY，再逐轴 `floor(local / cell_size)`。整数边界由右／上侧格取得。换算使用有限值检查及足够精度的中间量，先验范围再转整数。若相邻格边界在提交给渲染的精度下坍缩，跳过该块并给出诊断。Scene 视口先把鼠标转换为沿编辑相机的世界射线，再与 Grid 平面求交。平行射线、超出视口、无有效交点或坐标越界时不生成目标格。

固定块尺寸 `16×16`。各轴 `c = cell.div_euclid(16)`、`l = cell.rem_euclid(16)`，局部索引 `index = ly*16+lx`，范围 `0..=255`，反算为 `cell = chunk*16+local`。格、块和索引均从同一套换算入口取得。

| 世界格坐标中的轴值 | `-17` | `-16` | `-1` | `0` | `15` | `16` |
| --- | --- | --- | --- | --- | --- | --- |
| 块坐标 | `-2` | `-1` | `-1` | `0` | `0` | `1` |
| 块内轴值 | `15` | `0` | `15` | `0` | `15` | `0` |

例如 `(-1,-1)` 在块 `(-1,-1)` 的索引 `255`，`(16,-1)` 在块 `(1,-1)` 的索引 `240`。运行时按块坐标索引，非空块可用 256 槽及占用计数。格为 `Empty` 或一个 Tile 引用，未占用块直接缺省。首次刷写分配块，最后一格擦除释放块。重复擦空格不会生成块或变更。数据校验拒绝重复块、重复索引、引用越界、坐标溢出和非法几何字段。场景读入先验证整体，再生成实体与缓存，结构错误不留下半加载地图。

## 2. 静态瓦片和场景存档

作者文件命名为 `*.tile.ron`，位于项目 `assets/` 内，配同名 `.meta`，`importer: Tile`。侧车资产 GUID 是 Tile 身份。文件的 `version: u32` 为 `1`，`sprite_guid: AssetGuid` 必填，`sprite_slice_id: u32` 默认 `0`，`sprite_path: String` 默认空串，`tint: [f32; 4]` 默认白，`collision: TileCollision` 默认 `None`，支持 `SolidCell` 供后续物理接入。非有限颜色、非法相对路径或未知 schema 报资产诊断。示例中的 GUID 使用现有 `AssetGuid` RON 字节元组结构。

```ron
(
    version: 1,
    sprite_guid: ((154, 174, 13, 111, 13, 19, 72, 125, 159, 116, 13, 153, 196, 55, 0, 4)),
    sprite_path: "assets/tilemap-grid/Textures/Swatches.png",
    sprite_slice_id: 3,
    tint: (1.0, 1.0, 1.0, 1.0),
    collision: SolidCell,
)
```

场景使用 `Tile GUID + 项目内路径提示` 指向 Tile 资产，再经 `SpriteKey { guid, slice_id }` 解析纹理。`0` 始终表示整张源图，非零值是 Sprite Editor 持久化的子图 ID。Tile 创建通过 Project 的 Sprite／子图选择生成资产对。移动 Tile 或源图及侧车时保留 GUID，解析用实际 GUID 优先定位，过时路径只产生提示。若缺 GUID 对应文件且旧路径已被其他资产占用，报告身份冲突。子图删除报告失效，禁止自动当作整图。图集重烘焙、页迁移或源文件重命名无需重写格记录。页、UV、纹理槽和物理形状属于运行时派生数据。

`EntityRecord` 新增带缺省值的 `grid_2d: Option<SerializedGrid2D>` 和 `tilemap: Option<SerializedTilemap>`，使用既有 `parent_id` 连接 Grid 和层。`tiles` 是本层引用表，每项包含唯一的 `tile_guid: AssetGuid` 和缺省空串的 `tile_path: String`，路径约束沿用 Sprite。每个块以 `coord: [i32; 2]` 定位，保存非空格条目 `index: u8` 和从 `0` 起算的 `tile_index: u32`。场景写出时按 Tile GUID 字节序整理引用表、按 `(chunk_y,chunk_x)` 和 `index` 排序，重映射索引。空块及未引用条目不写出。运行时事务记录瓦片身份和路径提示，因此表压缩后仍可重放。以下是两个实体记录的字段节选。

```ron
// Grid entity, stable_id = 10
grid_2d: Some((layout: Rectangular, cell_size: (1.0, 1.0))),
// Tilemap entity
parent_id: Some(10),
tilemap: Some((
    enabled: true,
    sorting_layer: "Default",
    order_in_layer: 0,
    color: (1.0, 1.0, 1.0, 1.0),
    tiles: [
        (tile_guid: ((20, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1)), tile_path: "assets/tilemap-grid/Tiles/Red.tile.ron"),
    ],
    chunks: [
        (coord: (-1, -1), cells: [(index: 255, tile_index: 0)]), // (-1, -1)
        (coord: (0, -1), cells: [(index: 240, tile_index: 0)]),  // (0, -1)
    ],
)),
```

集成基线已包含动画 v7 和 Canvas 自动布局 v8，Tilemap 写出 v9／`MSCENE09`。v2 到 v8 的旧 RON 缺省为两个 `None`，保留已有排序、图集、Canvas、相机和物理字段。二进制按无魔数 v2 与 v3 至 v8 冻结布局读取后升级。读入和 Play 只做内存迁移，显式保存才写当前版本并保留场景侧车与 GUID。既有 3D JSON `.mscene` 仍走原加载入口。Editor 的复制 Grid 子树、场景快照、Play／Stop、删除再撤销，都按现有实体重绑流程恢复父关系和格数据。 [物理版本链](physics-2d.md#62-版本演进与旧场景兼容规则) · [Scene 格式入口](../../crates/me-scene/src/format.rs)

### 失效、恢复与导入

| 情况 | Editor | Player 离屏及独立启动 |
| --- | --- | --- |
| 空格 | 无图元、依照空格处理。 | 无图元。 |
| 已放置的 Tile 或侧车丢失、Tile 配置损坏、GUID 冲突 | 原格保留，显示占满该格的实色洋红占位。Console 和选中格显示 Tile GUID、路径及失效原因，同一持续故障去重。 | 启动预检覆盖场景中所有有占用的引用，包含屏外和禁用层。任一失效导致退出非零，输出引用身份及失败原因，至少包含一个使用位置。 |
| Tile 有效，源图、Sprite 侧车或指定子图失效 | 同一占位规则，诊断精确到源 GUID 和切片 ID。 | 复用 Sprite 严格预检，退出非零。 |
| 图集页缺失、过期、损坏或无法上传，原始 Sprite 有效 | 使用相同切片区域的源图采样，报告图集页回退。 | 源图回退，出图及退出码正常。 |

重新导入或恢复源资产后按同一 GUID 刷新关联块，原格和事务不变。绘制新的刷写只接受可解析的 Tile 资产，擦除仍可清理失效格，取样会显示其缺失状态。项目资产索引从场景保留路径提示，`me-cli cook` 校验 Tile→Sprite 引用及侧车。同一源切片可供多个 Tile 共用。Tile 本身只提供静态描述，无独立纹理和图集打包项。未使用的 Tile 失效不影响 Player 打开当前场景。 [Sprite 引用与图集回退](sprite-atlas-pixel-perfect.md#22-场景引用与解析顺序) · [现有解析器](../../crates/me-render/src/sprite_assets.rs)

## 3. 分块渲染与排序

每个占用格提交整个格矩形。使用 `SpriteKey` 对应区域的 UV、颜色格式和采样过滤，按 `Tilemap.color × TileAsset.tint` 上色。格几何由 `Grid2D.cell_size` 决定，Sprite 的 PPU、Pivot 和 Border 仍用于 SpriteRenderer／UiImage 各自的路径。格局部 `+Y` 对应原图上方。相邻格共享相同的边界计算。像素相机启用时地图和世界 Sprite 同进参考 RT，再按既有整数视口合成，Tilemap 保持整张网格的边界，不逐格套用 Sprite 的轴心吸附。Canvas 继续依照其各模式合成。 [像素相机规格](sprite-atlas-pixel-perfect.md#5-pixelperfectcamera2d) · [Canvas 合成顺序](canvas-render-modes-and-input.md#33-合成与稳定顺序)

1. 在共用 `SceneRenderer::render_frame` 将 Tilemap 作为一段世界绘制项，与现有 Sprite 使用同一排序键 `(排序层 rank, 层内序, 量化世界 Z, 层级先序号)`。Tilemap 的 Z 取 Grid 平面世界 Z，量化沿用 Sprite 公式。同一实体同时含两者时，Tilemap 先、Sprite 后。一个层的可见块保持连续，块按 `(cy,cx)`、格按 `index` 升序。保持 `URP／正交清屏 → 世界 Sprite 与 Tilemap 保序流 → Canvas`，跨纹理页保持同一提交顺序。
2. 从稀疏索引挑非空块。每块包围盒使用占用格最小／最大边界及 Grid 矩阵，按当前真实相机或像素相机的裁剪体测试。四角同处某一裁剪平面外才整体剔除，边界部分可见时留给 GPU 裁剪。Scene 与 Game 视口各做可见性判定，共用块几何。只移动相机不改变块网格或缓存内容。
3. 块缓存持有持久 GPU Quad 实例缓冲和连续绑定段。使用 `me-gpu` 通用保序绘制能力，单块、同 GPU 绑定页及管线的连续格合为一次实例绘制。图集的资产页与 `BindlessTextureTable` 的绑定页分别追踪，只有后者或管线／设备限制改变才切换提交段。多页不按纹理重排。缓存键含场景实例、代际实体、块坐标和内容修订。只有格变更、Grid 或层参数变化、关联 Tile／Sprite 解析结果变更、图集代际绑定变化才触发对应缓存重建。GPU 块缓冲在有效代际整体切换，旧缓冲在帧提交完成后释放。空块、删除层与换场景释放缓存，块代际变化避免复用同坐标旧内容。
4. 日志或验收计数报告可见块、剔除块、实际上传块、Quad 数、合批段数、Tile GUID／源键和图集或源图采样。空场景沿用既有世界 Sprite 路径。性能结论以真实 GPU 提交和同输入实测为准。 [世界 Sprite 排序](../../crates/me-render/src/sprite_pass.rs) · [保序 Quad](../../crates/me-gpu/src/ordered_quad.rs) · [共用合成入口](../../crates/me-render/src/frame_2d.rs)

## 4. 编辑与撤销事务

`GameObject → 2D Object → Tilemap` 创建 Grid 和其第一个 Tilemap，已有 Grid 被选中时仅创建子层。Tile Palette 显示有效 Tile 资产、缩略图、来源子图、当前层及 Paint／Erase／Pick。Scene 2D 视图显示目标格轮廓和预览，预览使用网格世界变换。仅在编辑态、有效目标层且左键在 Scene 槽内按下时起笔。取样从当前层拾取格引用，选中空格时清空画笔。取样、悬停和画笔切换不记事务。

- 一次按下到释放为一笔，锁定场景代际、目标层、工具及 Tile。相邻事件跨过多格时用整数 Bresenham 补齐，两端包含。用 `dx=abs(Δx)`、`dy=-abs(Δy)`、`err=dx+dy`，每步取 `e2=2*err`，当 `e2 >= dy` 时更新 X 和 `err += dy`，当 `e2 <= dx` 时更新 Y 和 `err += dx`。重复经过同格只记首次原值和最终目标值。覆盖写入新引用，擦除写入空值。超出 Scene 槽时断开插值，松开仍提交已接收的格。失焦、Esc、Play／Stop、换场景、目标层失效或网格变换被改动时取消预览。
- 拖动预览留在编辑器的临时笔划中。释放时以现有 `TransactionLog` 提交一个 `PatchTileCells`，逐格记录 `(coord, before, after)`，经 `dry_run` 校验实体代际、层、坐标、无重复和原值一致后一次应用。某个目标冲突则整笔取消。实际无变化不产生撤销项和脏标记。擦除产生的空块即时回收。提交、撤销、重做各发送一次带实体和变更格／块集合的通知，保留块 revision 单调性。Undo 应用反向补丁，Redo 应用正向补丁，双方都走同一格校验和缓存失效路径。
- 场景保存写入已提交格及现有场景侧车。Play 快照和 Stop 恢复保存同一场景格式。运行时派生的图集位置信息、GPU 缓冲和未释放的笔划都随会话销毁。删除层或 Grid 后撤销按原层级、排序及完整格数据恢复，同一历史中的实体句柄按现有事务重绑。 [事务入口](../../crates/me-scene/src/transaction.rs)

## 5. 后续接入与实现依赖

| 职责 | 接入点 |
| --- | --- |
| 网格和作者数据 | `me-ecs` 持有网格、Tile 引用、稀疏块和格读写接口，仅使用基础数学及资产身份。`me-scene` 定义归档记录、迁移和场景事务。 |
| 静态资产与解析 | `me-asset` 定义 Tile 文件、Importer、索引和依赖校验，复用 `SpriteAssetIndex` 与图集目录。`me-render` 复用 `SpriteAssets::resolve` 取得采样信息，接入 Tilemap 检视、分块缓存和世界排序。`me-gpu` 持有与 ECS 无关的持久保序 Quad 缓冲接口。 |
| 宿主与场景 | `me-editor` 接入创建菜单、Inspector、Tile Palette、Scene 画笔及无窗口入口。`me-player` 在现有场景预检及 `Presentation` 中接入瓦片引用，继续使用 `render_frame` 和现有抓图命令。图集 v4、Canvas v5 和物理 v6 的归档应先进入 Tilemap 集成候选。 |

- **RuleTile** 复用同一格入口 `tile_at(layer, cell)` 和本层 Tile GUID。`Tilemap::variant_input` 提供只读的八邻域输入，`TileAsset::variant_sprite_key` 按给定规则顺序返回第一个匹配的派生 SpriteKey。邻格坐标跨块查询，空格为无匹配。改变一格时通知该格和周围八格，并去重其块，保证接缝两边同时刷新。场景仍保存作者选择的逻辑瓦片，既有静态 Tile 返回自身 SpriteKey。规则求解、渲染和碰撞分别消费明确的结果，规则产物不落盘。
- **合并碰撞** 的输入是格占用和已解析 Tile 的 `collision`，`SolidCell` 表示整格实心。有效 Tile 的 Sprite 像素透明或采样失败不改其物理声明，丢失 Tile 资产时该格无派生形状。组件设置沿用物理规格中的 `tilemap_collider_2d` 和 `ComputedTileColliderChunks2D`，同时服从 Tilemap 与层级激活。`MergedRects` 在每个脏块内按固定 `(y,x)` 起点扩展宽后扩展高，合并无空洞的实心覆盖，产出网格局部 `(center,half_extents)`。形状使用整数格边界生成，在物理同步前提交同一代际，物理层统一映射到 Tilemap 实体并维护事件引用计数，避免跨块重复 Enter。变换或尺寸变化重建相关几何。`OutlinePolylines` 要以相邻格占用剔除共享边，包含跨块边界，闭环由所涉块中 `(cy,cx)` 最小的块拥有。分裂／合并时重新计算旧、新连通域的受影响所有者，轮廓跨块时允许扩展失效范围。渲染块序和物理形状不互相依赖。`TilemapPhysicsPlugin` 在 2D 物理同步前发布派生块。粒子通过 `World2dDraw`／`World2dOrder` 接入世界保序流，光照可通过 `SceneRenderer::visit_tile_surfaces` 遍历瓦片表面，并由 `TrackSolidCellOutlines2D` 与 `solid_cell_outlines` 读取按块归属的世界轮廓来源。 [物理分块几何契约](physics-2d.md#7-tilemap-碰撞体tilemapcollider2d预留接入契约)

## 6. 无窗口验收

实现任务提供 `assets/tilemap-grid/` 的夹具和 Editor `--nographics --verify-tilemap-editor <输出目录>`。夹具中的场景、Sprite、Tile 和图集作者文件均配侧车。验证器复制工程到输出目录，再通过正常的菜单、场景事务、保存和打开路径执行以下操作。Player 复用已有 `--project`、`--scene` 和 `--headless-capture`，离屏输出 Tilemap 提交统计和图集／原图来源。使用同一集成候选和 GPU 适配器，输出放在 `tmp/docs-artifacts/testing-batches/tilemap-grid/` 的独立运行目录。

### 6.1 固定夹具

- `Main.mscene.ron` 使用 Grid 单位变换、`1×1` 格。正交相机在 `(0,0,10)` 朝 `-Z`，半高 `11.25`，纯黑清屏。原始截图为 `320×180`，一个格为 `8×8` 像素。格 `(x,y)` 的中心是 `(164+8x,86-8y)`。`Swatches.png` 为 `16×8`，左、右各 `8×8`，不透明纯红和纯蓝，Nearest。Sprite 侧车的两个子图 ID 分别是 `3` 和 `7`。`Red.tile.ron` 和 `Blue.tile.ron` 指向两个子图，另建一个包含这两个子图的可烘焙图集。
- `Base` 层排序 `-1`，在 y=0 上放置 `x=-17,-16,-1,0,15,16` 六格，颜色依次为蓝、红、蓝、红、蓝、红。另在 `(320,0)` 放一个红格验证剔除。排序 `0` 的两个纯绿 Sprite 位于 `(0,0)` 和 `(15,0)` 两格中心且各覆盖一格。`Front` 层排序 `1`，在 `(15,0)` 放一个红格。三个排序层的 `sorting_layer` 字符串均为 `Default`，Grid 初态无 Pixel Perfect。
- 背景 y=-1 行初态为空。基准验收完成后，副本 `Pixel.mscene.ron` 从已保存状态启用像素相机，参考 `320×180`、PPU `8`。在 `1024×768` 的预期世界视口是从 `(32,114)` 开始的 `960×540`。基准采样点映射到 `(32+3x,114+3y)`，世界留边保持黑色。

### 6.2 Editor 保存／重开与统计

1. 通过创建菜单新建另一个空 Grid／Tilemap，核对组件默认值。打开夹具，抓取首帧，核对 6.3 的排序点。以非单位 Grid 验证取格，例如 Grid 平移 `(3,5)`、绕 Z 转 `90°`、缩放 `(2,3)` 时，世界点 `(1.5,4)` 应命中 `(-1,0)`。恢复夹具后对同一视口连续两帧抓取，第 2 帧上传块为 `0`。只移动相机一小格且可见集合不变时仍为 `0`。验证 `(320,0)` 所在块被剔除。
2. 通过真实画笔从 `(-17,-1)` 一次拖到 `(16,-1)`。高亮范围含 34 格，提交只生成 1 条事务并新增 4 个 y=-1 的块。撤销后 y=-1 四个块都释放，重做后格值与派生块重建一致。擦除 `(16,-1)` 后块 `(1,-1)` 释放，撤销和重做分别恢复及再次释放它。重复擦空格不增加历史。另做一次 Esc 取消的跨块拖动，场景哈希和历史长度保持原值。
3. 保存重开 `Main.mscene.ron`。核对 Base 共 40 个占用格、8 个非空块，其中第 `(20,0)` 块在当前视口剔除。Front 仍为 1 格、1 块。格值、层序、源 GUID、子图 ID 和场景侧车一致。重复保存时比较 Tilemap 子记录的序列化字节。做一次 Play／Stop，核对笔划历史能正确重绑场景实体。关闭后复用保存副本供 Player 进程加载。
4. 用同一夹具生成 `missing-tile/project`、`missing-slice/project`、`missing-page/project` 三份隔离副本，分别临时移除红 Tile 及侧车、从 Sprite 侧车移除 ID `3`、烘焙有效图集后单独移除命中的生成页。Editor 前两份以洋红显示红格并保留占用，第三份仍显示红色。恢复同 GUID 文件和侧车后，颜色和引用恢复。每份副本都完成相应的错误或回退原因验证。

### 6.3 Player 离屏与兼容检查

Editor 验证器在 `<输出目录>/project` 保存原图采样的主副本，故首次 Player 抓图使用源图，后续 `cook` 后改用图集页。下面的命令从仓库根执行。`Capture` 校验退出码，失败用例还须在日志中有相应的 Tile 或 Sprite 诊断，且本次运行没有输出 PNG。测试输出目录每次独立。

```powershell
$base = 'tmp/docs-artifacts/testing-batches/tilemap-grid'
$run = Join-Path $base ([guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Force -Path $run | Out-Null
function Invoke-CheckedNative {
    param([string]$Exe, [string[]]$Arguments)
    & $Exe @Arguments 2>&1
    if ($LASTEXITCODE -ne 0) { throw "$Exe exited with $LASTEXITCODE" }
}
Invoke-CheckedNative -Exe 'cargo' -Arguments @('build','--locked','--release','-p','me-cli','-p','me-editor','-p','me-player')
$cli = '.\target\release\me-cli.exe'
$editor = '.\target\release\me-editor.exe'
$player = '.\target\release\me-player.exe'
Get-FileHash -Algorithm SHA256 $cli, $editor, $player
Invoke-CheckedNative -Exe $editor -Arguments @('--nographics','--verify-tilemap-editor',"$run/editor") |
    Tee-Object -FilePath "$run/editor.log"
$project = "$run/editor/project"
$scene = 'assets/tilemap-grid/scenes/Main.mscene.ron'
function Capture {
    param([string]$ProjectDir, [string]$Label, [string]$ScenePath = $scene, [int]$W = 320, [int]$H = 180, [switch]$ExpectFailure)
    $png = "$run/$Label.png"
    & $player --project $ProjectDir --scene $ScenePath --width $W --height $H --headless-capture $png 2>&1 |
        Tee-Object -FilePath "$run/$Label.log"
    $code = $LASTEXITCODE
    if ($ExpectFailure) {
        if ($code -eq 0 -or (Test-Path -LiteralPath $png)) { throw "$Label expected a startup error and no PNG" }
    } elseif ($code -ne 0 -or -not (Test-Path -LiteralPath $png)) { throw "$Label failed with $code" }
}
Capture -ProjectDir $project -Label 'source'
Invoke-CheckedNative -Exe $cli -Arguments @('cook',$project) | Tee-Object -FilePath "$run/cook.log"
Capture -ProjectDir $project -Label 'atlas'
Capture -ProjectDir $project -Label 'integer-camera' -ScenePath 'assets/tilemap-grid/scenes/Pixel.mscene.ron' -W 1024 -H 768
Capture -ProjectDir "$run/editor/missing-tile/project" -Label 'missing-tile' -ExpectFailure
Capture -ProjectDir "$run/editor/missing-slice/project" -Label 'missing-slice' -ExpectFailure
Capture -ProjectDir "$run/editor/missing-page/project" -Label 'missing-page'
Invoke-CheckedNative -Exe $editor -Arguments @('--nographics','--verify-canvas-editor',"$run/overlay-regression")
```

| 断言 | 可重复结果 |
| --- | --- |
| `320×180` 首行和排序 | `(28,86)` 蓝、`(36,86)` 红、`(156,86)` 蓝、`(164,86)` 绿、`(284,86)` 红、`(292,86)` 红。这里红、绿、蓝分别为 `#FF0000`、`#00FF00`、`#0000FF`。Game 编辑器与 Player 的非边缘采样一致。 |
| 画笔与擦除保存 | `(28,94)`、`(164,94)`、`(284,94)` 红，`(292,94)` 黑。查看画笔事务中的原值和最终值，确认重开后格数据与事务提交一致。 |
| 分块合批 | 基准场景保存后，Tilemap 共 8 个可见非空块、1 个被剔除块。世界 Sprite 独立计数。单绑定页下 Tilemap 有 8 段、40 个可见 Tile Quad。定向 GPU 测试让同块连续三格使用 GPU 绑定页 `A→B→A`，期望 3 段且颜色和提交格序一致。 |
| 采样切换与故障 | `source`、`atlas`、`missing-page` 在上述取样点逐点相同，日志分别表示源图采样、图集页绑定和缺页回退；验证 Tile 与 SpriteKey 及实际绑定代际。`missing-tile` 和 `missing-slice` 退出非零并指出正确身份和原因。移动红 Tile 和源图并随行移动侧车后，旧引用仍显示原色。 |
| 旧场景 | 加载冻结 v2 至 v6 RON 与二进制，验证两个新字段默认 `None` 和 v7 往返。用现有验收入口复跑 Overlay 保存、Play／Stop 和旧 3D 打开，Player 对 Canvas MVP 的验收沿用其 README。 |

实现后在台账登记实际退出码和运行证据，记录是否命中图集、是否复用块缓存及场景迁移范围。 [Canvas 回归命令](../../assets/canvas-2d-mvp/README.md) · [测试台账](../testing-batches.md)
