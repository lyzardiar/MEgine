# Phase 2 原创横版样例与准出验收规格（萤石矿脉 · Cavern Lantern）

- **任务编号**：`task_6fb86113`
- **所属分期**：[unity-capability-roadmap.md](unity-capability-roadmap.md) Phase 2 里程碑准出总验（全 2D 生产管线 + Canvas UI + 脚本闭环 + 1440p 性能门禁）
- **关联前置规格**：[sprite-atlas-pixel-perfect.md](sprite-atlas-pixel-perfect.md) · [tilemap-grid-and-rendering.md](tilemap-grid-and-rendering.md) · [tilemap-rule-tile.md](tilemap-rule-tile.md) · [physics-2d.md](physics-2d.md) · [sprite-canvas-animation.md](sprite-canvas-animation.md) · [lighting-2d.md](lighting-2d.md) · [script-component-lifecycle.md](script-component-lifecycle.md) · [canvas-mask-scroll-input.md](canvas-mask-scroll-input.md) · [canvas-auto-layout.md](canvas-auto-layout.md) · [canvas-focus-navigation.md](canvas-focus-navigation.md)

---

## 1. 样例定位、可玩通关路径与全栈组件覆盖

### 1.1 样例定位与架构合规边界

原创横版平台跳跃样例 **《萤石矿脉（Cavern Lantern）》** 位于 `assets/canvas-platformer-sample/`，在不引入任何第三方版权素材或硬编码演示专用引擎分支的前提下，通过标准数据资产与 QuickJS 脚本组件将 Phase 1–2 全部核心 2D 与 Canvas 子系统串联为一个**可交互通关、可保存重开、可 Play／Stop 无损还原、且通过 `2560 × 1440 ≥ 240 FPS` 准出门禁**的里程碑工程模板（同步供原生 Hub 的 `2D Pixel Platformer` 模板复用）。

### 1.2 精简关卡空间布局与 5 步可玩通关闭环

相机采用开启 `PixelPerfectCamera2D`（参考分辨率 `320 × 180`，`assets_pixels_per_unit = 16`）的正交 `Camera3D`（位于 `(0.0, 0.0, 10.0)` 朝 `-Z`，`orthographic_size = 5.625`，世界可视域精确为 `X ∈ [-10.0, +10.0], Y ∈ [-5.625, +5.625]`；在 `1280 × 720` 下为 `4×` 满屏整数放大，在 `2560 × 1440` 下为 **`8×` 满屏无黑边整数放大**）：

1. **阶段 1 — 出生与首枚萤石拾取（左矿台 `X ∈ [-9.0, -3.0], Y_top = -2.0`）**：
   - 玩家角色 `Hero` 出生在 `(-7.5, -1.45)`，站立于挂载 `TilemapCollider2D` 的规则瓦片石台上，初始处于 `Idle` 呼吸序列帧动画，随身挂点 `Hero_Lantern`（`PointLight2D`，初始外半径 `2.5`）照亮脚下局部矿壁。
   - 向右助跑（`D` / `ArrowRight` / 手柄右，水平速度 `4.5 m/s`，切换 `Run` 跑动序列帧）经过 `(-4.5, -1.2)` 触碰传感器 `Crystal_1`，触发 `TriggerEnter2D`：水晶隐藏并向 Canvas 背包写入第 `1` 枚萤石，顶栏 HUD 更新为 `"Crystals: 1/2"`。
2. **阶段 2 — 跨坑物理跳跃与硬阴影穿行（深渊 `X ∈ (-3.0, -1.0)` $\to$ 中段石台 `X ∈ [-1.0, +3.5], Y_top = -0.5`）**：
   - 在左台边缘 `x ≈ -3.4` 按跳跃键（`W / Space / GamepadSouth`）：`PlayerController.js` 先通过 `PhysicsWorld2D::raycast` 向下检测脚底接地，赋予初始起跳速度 `vy = +8.5 m/s`（有效重力 `g = -19.62 m/s²`，最大跃升 `+1.84 m` 越过 `+1.50 m` 台阶高差，切换 `Jump` 动画态）平稳落上中段石台。
   - 中段石台上方 `(0.5, 1.2)` 悬挂暖橙色 `Cave_Torch`（`PointLight2D`, `shadows_enabled = true`），石台右侧遮光石柱 `Shadow_Pillar`（`(2.0, 0.4)`，挂载 `ShadowCaster2D`）在后方背景岩壁与右侧地面 `(3.0, 0.0)` 投射清晰的 2D 实时硬阴影；角色继续前行至 `(1.5, 0.2)` 拾取 `Crystal_2`（`"Crystals: 2/2"`）。
3. **阶段 3 — Canvas 背包检视与充能提灯（`Inventory_Panel`）**：
   - 点击顶栏 `[Bag]` 按钮（或按快捷键／焦点导航确认）展开屏幕空间 `Inventory_Panel`（采用 `UiImage` 九宫格 `Sliced` 边框 + `ScrollRect` + `RectMask2D` + `UiLayoutGroup::Grid` 4 槽网格）：槽 0 显示已收集的 `"Lumite x2"` 图标与数量。
   - 点击／键盘确认 `[Infuse Lantern]` 按钮：脚本将 `Hero_Lantern.outer_radius` 从 `2.5` 扩增至 `6.5`（瞬间照亮右侧原本漆黑的终点祭坛），激活终点门 `Goal_Portal`，更新状态文本为 `"Lantern: Charged"` 并收起背包（UI 点击被 L5 消费，角色在打开／点击背包期间绝不误触发跳跃）。
4. **阶段 4 — Canvas 设置面板实时调参（`Settings_Panel`）**：
   - 打开 `[Settings]` 面板（`UiLayoutGroup::Vertical` 纵向自动排布）：切换 `[High Cave Visibility]` 开关将场景 `GlobalLight2D.intensity` 从幽暗档 `0.12` 调至明亮档 `0.28`（验证 UI 回调实时驱动 2D 全局光照且 `UiCanvas` 自身保持 `Unlit` 亮度恒定），点击 `[Close]` 关闭面板并归还焦点。
5. **阶段 5 — 二段登台抵达终点（右祭坛 `X ∈ [+5.0, +9.0], Y_top = +0.5`）**：
   - 从中段石台右缘 `x ≈ +3.1` 起跳越过第 2 道断崖落上右侧祭坛，在 `(6.8, 1.2)` 触碰已解锁的青色发光传感器 `Goal_Portal`，顶栏横幅切换为 **`"STAGE CLEAR · 2/2"`**，角色停稳切回 `Idle`，完成单局闭环。

### 1.3 子系统与 ECS 组件全覆盖映射表

| 能力域 | 样例内实际挂载的组件与资产类型 | 覆盖验证目标 |
| --- | --- | --- |
| **Tilemap 与自动拼接** | `Grid2D(Rectangular, 1×1)`、双层 `Tilemap`（`BackWall` 排序层 `Background`、`SolidGround` 排序层 `Gameplay`）、`CavernStone.ruletile.ron`、`BackBrick.tile.ron` | 跨 `16×16` 块（`X < 0` 与 `X >= 0`）规则瓦片边缘／内凹角拼接与图集合批绘制。 |
| **2D 物理与查询** | `PhysicsSettings2D(0, -9.81)`、`RigidBody2D`（`Dynamic` 玩家、`Fixed` 墙地）、`Collider2D`（`CapsuleY`、`Cuboid` 传感器）、`TilemapCollider2D(OutlinePolylines)`、`raycast` | 跨块轮廓无卡边滑行、地面射线检测防无限连跳、`TriggerEnter2D` 水晶拾取与传送门判定。 |
| **Sprite 图集与 2D 动画** | `Platformer.spriteatlas.ron`、`SpriteRenderer`、`AnimationPlayer2D`、`Hero.controller.ron` + `Hero_Idle / Run / Jump.anim2d.ron`、`Portal_Spin.anim2d.ron` | 离线 `etagere` 单页合批、状态机条件硬切（`speed_x`、`grounded`）与序列帧图集 UV 采样。 |
| **2D 光照与硬阴影** | `Light2D(Global)`、`Light2D(Point)` × 3（随身提灯、中台火把、终点青光）、`ShadowCaster2D`（`Rect` 石柱 + `TilemapSolidCells` 地形）、`PixelPerfectCamera2D` | 暗场环境底光、点光径向衰减、硬阴影本影遮挡、像素相机参考 RT 对齐及 `Canvas` `Unlit` 隔离。 |
| **脚本系统** | `ScriptComponents` 挂载 `PlayerController.js`、`StageManager.js`、`UiPanels.js` | `onStart / onFixedUpdate / onUpdate`、物理事件与 UI 回调联动、`Play -> Stop` 新建 VM 零残留。 |
| **Canvas 背包与设置** | `UiCanvas(ScreenSpaceOverlay)`、`CanvasScaler(1280×720)`、`UiImage(Sliced)`、`UiText`、`UiButton`、`UiNavigation`、`UiLayoutGroup(Horizontal/Vertical/Grid)`、`RectMask2D`、`ScrollRect` | 顶栏 HUD、可滚动裁剪背包格子、设置面板开关、键鼠与手柄焦点导航及 L5 事件防穿透。 |

---

## 2. 原创资产与 `.meta` 侧车清单（`assets/canvas-platformer-sample/`）

所有资产均为引擎内原创几何像素与纯配置文本生成，**严禁引入外部未授权素材**；每个可导入资产文件必须配对固定 GUID 的同名 `.meta` 侧车文件并通过 `npm run check:asset-meta` 校验：

| 相对路径（`assets/canvas-platformer-sample/...`） | 配对 `.meta` `ImporterKind` | 尺寸／格式与职责说明 |
| --- | --- | --- |
| `meproject.ron`（可选独立工程清单） | 无 `.meta` | `startup_scene = "assets/canvas-platformer-sample/scenes/Main.mscene.ron"`，供 Hub 与独立 `me-player --project` 直接启动。 |
| `README.md` | 无 `.meta` | 操作键位说明、编辑器打开路径与一行复现命令。 |
| `Textures/HeroSheet.png` + `.meta` | `Sprite`（`Multiple`, `Nearest`, `PPU=16`） | `96 × 32` RGBA8：含 `Idle`（2 帧：切片 ID `1, 2`）、`Run`（3 帧：ID `3, 4, 5`）、`Jump`（1 帧：ID `6`），角色主体高饱和青白配色便于像素断言。 |
| `Textures/CavernTiles.png` + `.meta` | `Sprite`（`Multiple`, `Nearest`, `PPU=16`） | `96 × 16` RGBA8：含岩壁外凸角、直边、内凹角、实心中心、背景砖与发光矿石共 6 个 `16 × 16` 切片。 |
| `Textures/PropsAndUi.png` + `.meta` | `Sprite`（`Multiple`, `Nearest`, `PPU=16`） | `128 × 32` RGBA8：含紫晶 `Crystal`（ID `1`）、火把 `Torch`（ID `2, 3`）、传送门环 `Portal`（ID `4, 5`）及带 `border=(4,4,4,4)` 的九宫格面板底板 `UiPanel_9Slice`（ID `6`）与槽底板 `UiSlot_9Slice`（ID `7`）。 |
| `Atlases/Platformer.spriteatlas.ron` + `.meta` | `SpriteAtlas` | `max_page_size = 2048, padding_px = 2`，收录 `Textures/` 全目录，烘焙后全部世界精灵、瓦片与 UI 贴图合并至 **单张 `0` 号 sRGB 图集页**！ |
| `Tiles/CavernStone.ruletile.ron` + `.meta` | `RuleTile` | `default_collision = SolidCell`，配置外凸角、直边、内凹角与内部中心规则。 |
| `Tiles/BackBrick.tile.ron` + `.meta` | `Tile` | `collision = None`，深蓝灰背景岩壁静态瓦片。 |
| `Animations/Hero_Idle.anim2d.ron` + `.meta`<br/>`Animations/Hero_Run.anim2d.ron` + `.meta`<br/>`Animations/Hero_Jump.anim2d.ron` + `.meta`<br/>`Animations/Portal_Spin.anim2d.ron` + `.meta` | `Animation2DClip` | `60` ticks/s 循环／单次 `SpriteFrame` 轨道动画。 |
| `Animations/Hero.controller.ron` + `.meta` | `AnimatorController` | 默认态 `Idle`，按浮点参数 `speed` 与布尔参数 `grounded` 瞬时硬切 `Idle <-> Run <-> Jump`。 |
| `Scripts/PlayerController.js` + `.meta`<br/>`Scripts/StageManager.js` + `.meta`<br/>`Scripts/UiPanels.js` + `.meta` | `Raw`（脚本资产） | 分别负责角色物理移动跳跃与射线检测、传感器拾取统计与过关判定、背包充能与设置面板光照切换（支持确定性无头自动巡航字段 `auto_replay: bool` 或外部输入驱动）。 |
| `scenes/Main.mscene.ron` + `.meta` | `Scene` | 完整可玩关卡主场景（`auto_replay = false`，预置全部层级、Tilemap 块、光源、阴影体、脚本槽与隐藏初态的背包／设置弹窗）。 |
| `scenes/BenchmarkRun.mscene.ron` + `.meta` | `Scene` | 固定步自动巡航与 1440p 性能基准场景（与 `Main.mscene.ron` 同构，`auto_replay = true`，保障无头抓图与 600 帧基准 100% 确定性复现）。 |

---

## 3. Editor 与 Player 双端确定性输入剧本与逐帧真值

### 3.1 统一确定性回放机制

为保证后台无窗口环境不依赖人工按键时序即可 100% 复现上述全部 5 个游玩阶段，提供两种等价确定性验证通道：
1. **UI 与窗口交互通道**：通过扩展后的 `--canvas-event-script`（键盘按住／释放移动跳跃 + 鼠标点击／焦点确认背包与设置按钮 + `StepMs` 推进固定步）驱动完整游玩闭环；
2. **固定帧基准通道（`--frames N`）**：当无外部键鼠注入且用于纯 `me-player --frames N` 抓图／1440p 性能基准时，支持加载同目录下的回放巡航场景 `scenes/BenchmarkRun.mscene.ron`（仅将 `PlayerController.js` 的导出序列化字段 `auto_replay: bool` 设为 `true`，按固定步号确定性执行同一套助跑、起跳、拾取、开包充能与通关动作，每帧活跃渲染与物理负载 100% 真实运行）。

### 3.2 关键固定步真值表（双端状态与 `1280 × 720` / `2560 × 1440` 画面断言）

| 固定步阶段 | 玩家 `Hero` 世界坐标区间与动画态 | 拾取物与通关状态 | 2D 光照与阴影特征区域真值 | Canvas HUD 与面板状态真值 |
| --- | --- | --- | --- | --- |
| **`F0`（初始态）** | `(-7.50, -1.45 ± 0.05)`<br/>状态：`Idle`（切片 `1`） | `Crystal_1/2` 均存活激活；`Goal_Portal` 未解锁 | `GlobalLight2D.intensity == 0.12`；`Hero_Lantern.outer_radius == 2.5`；右侧祭坛 `(7.0, 1.0)` 处于点光射程外（暗底色 `Luma < 35`）；石柱背光点 `(3.0, 0.0)` 处于本影暗区（显著暗于石柱向光侧 `(1.2, 0.0)`，`L_lit > 2.5 * L_shadow`）。 | 顶栏显示 `"Crystals: 0/2"`、`"Lantern: Dim"`；`Inventory_Panel` 与 `Settings_Panel` 均为 `SceneActive(false)`；`UI` 按钮像素为 `Unlit` 标准亮色（`Luma > 160`）。 |
| **`F45`（拾取首枚水晶）** | 向右跑过 `x ∈ [-4.6, -4.0], y ≈ -1.45`<br/>状态：`Run` | `Crystal_1` 触发 `TriggerEnter2D` 后置 `SceneActive(false)` | 随身提灯随 `Hero` 同步右移，原出生点 `(-7.5, -1.5)` 亮度回落至全局暗光。 | 顶栏 `Crystal_Text == "Crystals: 1/2"`。 |
| **`F75`（跨坑腾空最高点附近）** | 位于深渊上方 `x ∈ [-2.2, -1.4], y > -0.60`（高于中段台面 `-0.50`）<br/>状态：`Jump`（切片 `6`） | 已拾 `1/2` | 空中角色受中台 `Cave_Torch` 暖光叠加照亮。 | 顶栏保持 `"Crystals: 1/2"`。 |
| **`F115`（登中台拾取第 2 枚水晶）** | 落稳中台，`x ≈ 1.125, y ≈ +0.05`<br/>状态：`Run`。继续前进到 `F119` 时进入 `x ∈ [1.4, 2.0]`。 | `Crystal_2` 触发 `TriggerEnter2D` 后隐藏，累计 `2/2` | 穿过火把高光区靠近石柱阴影前缘。 | 顶栏 `Crystal_Text == "Crystals: 2/2"`。 |
| **`F135`（展开背包并充能提灯）** | 停驻中台 `Idle` | 消耗背包充能，解锁 `Goal_Portal` | **`Hero_Lantern.outer_radius` 扩至 `6.5`**，中右区域被大范围点亮！ | 展开 `Inventory_Panel`（断言 `ScrollRect` 与 `Grid` 槽 0 可见）$\to$ 点击 `[Infuse Lantern]`（角色 `vy == 0.0` 未误跳！）$\to$ `"Lantern: Charged"`。 |
| **`F150`（打开设置调亮环境并关闭）** | 停驻中台 `Idle` | `Goal_Portal` 已激活旋转动画 | **`GlobalLight2D.intensity` 升至 `0.28`**，全屏暗部背景岩壁均匀提亮（`ΔLuma >= +15`），而顶栏 `UiCanvas` 像素 RGB **保持 `0` 变化**！ | `Settings_Panel` 打开切换 `[High Cave Visibility]` 后关闭，两个弹窗均恢复隐藏。 |
| **`F210`（跃上右祭坛通关）** | 跃上右侧高台触碰 `(6.8, 1.2)`，`y ≈ +1.05` | 触发 `Goal_Portal` `TriggerEnter2D`，标记 `stage_cleared = true` | 终点青色 `PointLight2D` 点亮祭坛。 | 顶栏主横幅 `Banner_Text == "STAGE CLEAR · 2/2"`！ |

- **双端一致性与 `Play -> Stop` 还原铁律**：
  1. 在 `F0`、`F75`、`F115`、`F210` 四个检查点，Editor `Game` 视口与独立 `me-player` 在 `1280 × 720` 下的实体坐标差 `<= 1e-5`、UI 文本完全一致、非边缘采样点像素差 `<= ±1`。
  2. 在 `F210`（两枚水晶已消失、提灯已扩径、环境光已改、横幅已变更为通关）执行 Editor `Stop` 后：**`Crystal_1` 与 `Crystal_2` 重新变为 `SceneActive(true)`**，`Hero` 回到 `(-7.50, -1.45)`，`GlobalLight2D.intensity` 还原为 `0.12`，`Hero_Lantern.outer_radius` 还原为 `2.5`，`Banner_Text` 还原初值，`scene_dirty == false` 且撤销栈零污染；再次点击 `Play` 可精确重放相同轨迹。

`F115` 的角色位置按出生点 `x = -7.5`、速度 `4.5 m/s` 与 `60 Hz` 固定步计算，即 `-7.5 + 115 × 4.5 / 60 = 1.125`。胶囊与水晶传感器先于角色中心抵达水晶时相交。原始 `x ∈ [1.4, 2.0]` 区间在 `F119` 验证，四帧双端对账仍保留 `F115`。

---

## 4. 固定候选 `1440p ≥ 240 FPS` 性能基准验收规程

### 4.1 固定基准场景与全栈开启约束

性能验收严禁在空场景或裁剪掉物理／脚本／光照的降级模式下采样，必须同时满足以下真实负载条件：
1. **被测场景**：已执行 `me-cli cook` 完成 `Platformer.spriteatlas.ron` 图集烘焙的 `assets/canvas-platformer-sample/scenes/BenchmarkRun.mscene.ron`（为了覆盖 UI 合成开销，顶栏 HUD 全程显示，且在第 `240..360` 帧自动展开含 `ScrollRect + Grid + Sliced UiImage` 的 `Inventory_Panel`）。
2. **输出分辨率与格式**：固定 **`2560 × 1440`**（`Rgba8UnormSrgb`，关闭垂直同步 `PresentMode::Immediate` 或无窗口离屏渲染目标连续提交，避免 `60 Hz / 144 Hz` 显示器刷新率锁帧封顶）。
3. **全栈每帧必跑阶段**：每个采样帧固定推进 `1` 次完整应用帧（含 `PhysicsWorld2D` 固定步与射线检测、`ScriptHost` 三个脚本组件更新、`AnimationPlayer2D` 状态机与序列帧采样、`CanvasRuntime::layout_frame` 自动布局与裁剪求解、`LightMap2D` 点光+硬阴影模板 Pass、世界 `Tilemap + Sprite` 保序合批 Pass、`PixelPerfect` `8×` 整数合成 Pass 及 `Canvas` 叠加 Pass）。

### 4.2 采样方法、GPU 同步口径与设备元数据记录

1. **预热与采样窗口**：
   - **预热阶段（Warmup）**：连续运行 **`120` 帧**，不计入统计（消除首次管线编译缓存读取、描述符分配与冷启动波动）。
   - **正式采样阶段（Measurement）**：紧接连续运行 **`600` 帧**，逐帧记录端到端帧耗时数组 `frame_ms[0..600]`。
   - **防异步虚高同步规则**：在无窗口离屏基准循环中，禁止只计时 `queue.submit` CPU 提交开销而让数千帧在驱动队列积压；每帧（或按双缓冲在途上限 `<= 2` 帧配合末尾 `device.poll(Maintain::Wait)` 及硬件 `TimestampQuery`）测量真实 GPU 完成吞吐：
     - `wall_avg_ms = total_600_frames_elapsed_ms / 600.0`，`avg_fps = 1000.0 / wall_avg_ms`；
     - 对排序后的 600 帧耗时计算中位数 **`p50_ms`**、**`p95_ms`** 与 **`p99_ms`**；
     - 当 `caps.supports_timestamp_query == true` 时，同步采集 GPU 侧各 Pass 耗时拆解（`gpu_light2d_ms`、`gpu_world2d_ms`、`gpu_canvas_ms`、`gpu_total_ms`）。
2. **强制设备与候选身份记录字段（输出为 `tmp/docs-artifacts/testing-batches/canvas-platformer-sample/bench-1440p.txt`）**：
   - 代码提交：`git rev-parse HEAD` 完整哈希与工作区干净状态；
   - 二进制指纹：`target/release/me-editor.exe`、`target/release/me-player.exe`、`target/release/me-cli.exe` 的 SHA-256；
   - 宿主硬件与系统：OS 版本、CPU 型号、逻辑核心数、内存容量；
   - GPU 适配器详情：`GpuCapabilities.adapter_name`、`backend`（如 `Dx12` / `Vulkan`）、`is_software`（区分真实硬件 GPU 与 `Microsoft Basic Render Driver` WARP 软件光栅）、`supports_bindless_textures`、`supports_timestamp_query`；
   - 合批健康度指标：世界 `Tilemap + Sprite` 单帧实际 DrawCall 数、上传块数（稳态相机/静态地形下块重上传数须为 **`0`**）、Canvas DrawCall 数与总顶点数。

### 4.3 量化通过条件（Pass Criteria）与受限会话记账规则

| 验收项 | 独立 `me-player`（1440p 全屏／离屏） | `me-editor` Play 模式（`Game` 视口 1440p） | 判定与门禁规则 |
| --- | --- | --- | --- |
| **硬件 GPU 吞吐门槛**（`caps.is_software == false`） | **`avg_fps >= 240.0`**（`wall_avg_ms <= 4.167 ms`）且 **`p50_ms <= 4.167 ms`**、**`p95_ms <= 5.50 ms`** | **`avg_fps >= 240.0`**（`wall_avg_ms <= 4.167 ms`）且 **`p50_ms <= 4.167 ms`**、**`p95_ms <= 6.00 ms`** | **Phase 2 硬性准出条件**（须为 `--release` 构建）。 |
| **合批与缓存健康度** | 世界 2D Pass DrawCall **`<= 8`**；第 `2..600` 帧静态 Tilemap 块重上传 **`== 0`** | 同左（Scene 视口未激活或最小化时零冗余重绘） | 证明 `Platformer.spriteatlas.ron` 单页合批与 Tilemap 块缓存实际生效。 |
| **功能与稳定性** | 600 帧退出码 `0`、`Faulted` 脚本槽 `== 0`、通关终态 `Banner_Text == "STAGE CLEAR · 2/2"` | 同左，且 `Stop` 后完整恢复编辑快照、`scene_dirty == false` | 性能测试同时校验终态画面非黑屏（`mean_luma > 8.0`）且通关状态正确。 |
| **无硬件 GPU 会话边界**（`caps.is_software == true`，如纯 WARP 虚拟机） | 功能、合批数与像素真值必须 100% 通过并如实记录 WARP 实测 FPS | 同左 | 依据仓库测试批次规范，软件光栅成绩**不得冒充硬件 GPU 通过性能门禁**，在 `docs/testing-batches.md` 标记“功能通过，1440p≥240FPS 硬件实测待物理 GPU 会话复核”。 |

### 4.4 双端后台功能与 1440p 基准一键复现脚本

所有日志、性能报表与截图统一输出至 `tmp/docs-artifacts/testing-batches/canvas-platformer-sample/`（严禁写入 `docs/`）：

```powershell
python scripts/check-arch.py
npm run check:asset-meta
cargo build --locked --release -p me-cli -p me-editor -p me-player
python scripts/verify-canvas-platformer-sample.py
```

复现脚本使用 Pillow 比较四张 Editor 与 Player 的 720p RGB 图像，核对实体坐标、动画、光照与 HUD 状态，并以 `Main` 的合成键盘、手柄事件各驱动一次 Player 通关。`summary.json` 记录候选、三端 SHA-256、实际命令、退出码与逐帧差值。`editor/bench-1440p.txt` 与 `player/bench-1440p.txt` 分别保存适配器、600 帧统计、GPU Pass 计时、绘制门槛及终态。
