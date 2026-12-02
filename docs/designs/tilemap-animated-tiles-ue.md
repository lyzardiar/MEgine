# 矩形动画瓦片帧表、Tile Palette 混排与跨块预览 UE 规格

- **任务编号**：`task_2626df28`（前置界面 UE 设计与实现后走查基准）
- **正式系统规格**：[tilemap-animated-tiles.md](tilemap-animated-tiles.md)（`task_00762ca8`，Phase 2C）
- **关联界面基线**：[tile-palette-scene-brush-ue.md](tile-palette-scene-brush-ue.md) · [tilemap-rule-tile-ue.md](tilemap-rule-tile-ue.md) · [tilemap-grid-and-rendering.md](tilemap-grid-and-rendering.md) · [sprite-atlas-pixel-perfect-ue.md](sprite-atlas-pixel-perfect-ue.md) · [sprite-canvas-animation-ue.md](sprite-canvas-animation-ue.md)
- **代码核对基线**：`rewrite/v2`（遵守 `scripts/check-arch.py` 单文件 `<= 600` 行门禁，复用 `TilePalette`、`insp_widgets` 与 `theme_ext::pk` 视觉令牌）

---

## 1. 设计范围、模块切分与实现防坑铁律

### 1.1 核心交互闭环

围绕上游规格“**作者数据唯一存 `*.tile.ron`、场景仅存逻辑 `AssetGuid`、运行与预览时钟零落盘、单帧损坏静态基底回退**”四项契约，在既有 `Tile Palette`、资产 `Inspector` 与 `Scene 2D` 画笔工作流上建立完整闭环：
1. **四路创建与静态瓦片无损升降级**：打通菜单、Project 精灵右键、Sprite Editor 多切片选中创建动画瓦片流程，支持任意既有静态 `*.tile.ron` 一键启用或移除 `TileAnimation`（移除后序列化回纯静态零冗余格式）。
2. **帧表拖放重排、批量设时长与内嵌逐帧预览**：在 `TileAssetInspector` 提供 `1..=64` 帧拖放追加、手柄拖拽／按钮调序、逐帧与批量 `duration_ticks` 编辑、三循环与三相位配置，以及支持播停、前后跳帧、单刻度步进、周期滑杆拖拽与坐标相位探针的内嵌预览台。
3. **Tile Palette 三态混排与 Scene 隔离预览时钟**：在 `Tile Palette` 同盘混排静态 `Tile`、动画 `Tile` 与 `RuleTile`；在 `Scene 2D` 顶栏提供默认关闭的隔离预览时钟开关，并与 `Play / Pause / Step / Stop` 固定步计数器自动交接。
4. **跨 `16×16` 块画笔相位实时检查**：画笔悬停与跨正负块接缝拖刷期间，实时渲染目标格欧氏相位命中帧并在底部状态栏输出 `(x, y)`、`(cx, cy)`、`φ` 与当前帧切片读数。
5. **双轨撤销隔离、`200 px` 极窄栏与缺帧一键恢复**：严格隔离 `TileAssetDraft` 资产撤销栈与场景 `TransactionLog`；保障 `200 px` 窄栏下帧表、控制条与恢复按钮零裁切；提供损坏帧高亮定位、重绑切片、回用基底与删除坏帧四项自愈动作。

### 1.2 `me-editor` 单文件 `<= 600` 行模块落位

当前 [tile_palette.rs](../../crates/me-editor/src/tile_palette.rs)（`588` 行）、[tile_palette_ui.rs](../../crates/me-editor/src/tile_palette_ui.rs)（`400` 行）、[inspector_panel.rs](../../crates/me-editor/src/inspector_panel.rs)（`386` 行）与 [tile_brush.rs](../../crates/me-editor/src/tile_brush.rs)（`373` 行）已承载静态瓦片与 `RuleTile` 逻辑。新增动画瓦片界面代码必须拆入以下独立模块：

| 新增或扩展模块 | 行数上限 | 职责边界 |
| --- | --- | --- |
| `crates/me-editor/src/tile_inspector_ui.rs` | `<= 420` 行 | 构建 `TileAssetInspector`（同时服务静态与动画 `*.tile.ron`）：基底属性、动画折叠区、循环与按格相位参数、帧序列列表与拖放接收带、内嵌逐帧预览台、缺帧告警卡及 `< 260 px` 极窄栏堆叠布局。 |
| `crates/me-editor/src/tile_inspector_actions.rs` | `<= 380` 行 | 维护 `TileAssetDraft`（含 64 步独立 `undo_stack / redo_stack`、多资产未保存草稿缓存与 `Apply / Revert` 原子写盘，保持 `.tile.ron.meta` 原 GUID 不变）、处理 `Create Animated Tile…` 多切片组帧、帧增删重排、时长 scrub 合并与预览时钟步进。 |
| `crates/me-editor/src/tile_anim_scene_preview.rs` | `<= 240` 行 | 维护 `EditorTilePreviewClock`、构建 `Scene 2D` 顶栏 `SceneTileAnimToggle` / `SceneTileAnimResetBtn`、计算画笔悬停与拖刷格的实时欧氏相位预览帧及 `Status Bar` 相位诊断文本。 |
| `crates/me-editor/src/headless_canvas/animated_tiles.rs` | `<= 450` 行 | 承载 `--nographics --verify-animated-tiles <dir>` 下的四路创建、帧表拖放重排、播停逐帧预览、双轨撤销、缺帧回退、`200 px` 窄栏几何与 `F00..F60` 跨块像素及上传数核验。 |

### 1.3 三项强制实现防坑铁律

1. **装饰子节点 `"::"` 命中冒泡**：帧卡片调序／复制／删除按钮、拖拽握把、内嵌预览传输按钮及 `Tile Palette` 动画角标（`"TilePaletteTile_<guid>::anim_badge"`）内部的所有图标、缩略图与折行文本节点命名必须包含 `"::"`，确保鼠标点击无死区冒泡至父按钮。
2. **微型角标、游标细线与插入线显式 `corner_radius: 0.0`**：`Tile Palette` `7 × 7 px` 动画角标、帧重排 `2 px` 水平插入线、时间轴刻度线、`PingPong` 中点折返线及宽度或高度 `<= 4.0 px` 的状态色条必须显式设置 `corner_radius: 0.0`，防止 `SDF_UI_WGSL` 默认 `6.0` 圆角裁丢片元。
3. **预览零污染与正负坐标欧氏相位同源铁律**：
   - 推进 `TileAssetInspector` 内嵌预览或 `Scene 2D` 动画预览时，**严禁改写 `Tilemap` 格数据、严禁递增 `TileChunk.revision`、严禁置位 `EditorState.scene_dirty`、严禁向场景 `TransactionLog` 推入记录**。
   - 编辑器内任何相位预览与状态栏读数对负坐标格（如 `(-17, -1)`、`(-1, -1)`）必须直接复用 `me-asset` / `me-render` 同源的 `i64::rem_euclid(P)` 与 `cell_hash_phase(seed, x, y, P)`，**严禁使用 `%` 余数算子导致 `x = 0` 或 `y = 0` 跨块接缝处出现负余数镜像断层**。

---

## 2. 创建入口、`TileAssetInspector` 帧表与逐帧预览规范

### 2.1 四路创建与原地动画升降级入口

在 [context_menus.rs](../../crates/me-editor/src/context_menus.rs)、Sprite Editor 工具栏与 `TileAssetInspector` 提供统一入口（`Play / Pause` 态全部置灰禁用并提示 `"Asset editing is disabled in Play Mode"`）：

| 触发位置 | 菜单或按钮文案 | 固定 Action ID | 初始基底与帧序列预填行为 |
| --- | --- | --- | --- |
| `Assets > Create > 2D` 及 Project 空白右键 `Create > 2D` | `Animated Tile` | `AssetCreate_AnimatedTile` | 打开动画模式 `TileCreateDialog`；若当前选中有效 `Sprite` 则预填该源图，否则预选当前目录首个 `Sprite`；生成 `animation: Some(...)`，含 `1` 帧（继承基底切片，`duration_ticks = 15`）。 |
| Project 选中 `Sprite` 资产右键菜单 | `Create Animated Tile…` | `AssetCreateAnimTileBtn` | 紧随 `Create Tile…`（`AssetCreateTileBtn`）下方；若该源图含 `Multiple` 切片（按 `slice.id` 升序排列），自动取首切片为基底 `(sprite_guid, sprite_slice_id)`，并按序预填前 `min(slices.len(), 64)` 帧（每帧 `sprite_guid: None` 继承基底源图，`duration_ticks = 15`）；`Single` 源图则预填 `1` 帧 `slice_id = 0`。 |
| Sprite Editor 选中单切片或多切片 | `Create Animated Tile…` | `SpriteSliceCreateAnimTileBtn` | 紧随 `SpriteSliceCreateTileBtn` 右侧；以当前选中首切片为基底，按选中切片序列生成 `1..=64` 帧（`sprite_guid: None`，`duration_ticks = 15`）。未保存切片草稿时提示先 `Apply` 切片。 |
| `TileAssetInspector` 检视静态 `*.tile.ron` | `+ Enable Animation` / `Remove Animation` | `TileAnimAttachBtn` / `TileAnimRemoveBtn` | 点击 `+ Enable Animation` 在草稿中初始化 `Some(TileAnimation)`（`enabled: true, tps: 60, speed: 1.0, Loop, Synchronized`，首帧继承当前基底切片、`duration_ticks = 15`）；点击 `Remove Animation` 置 `animation = None`，`Apply` 后省略 `animation` 键，无损还原纯静态 `*.tile.ron`。 |

- **创建弹窗校验与连贯流转**：复用并扩展 `TileCreateDialog`（目录拾取 `TileCreateFolderPick`、源图拾取 `TileCreateSpritePick`、名称输入 `TileCreateName`、确认 `TileCreateConfirm`、取消 `TileCreateCancel`）。文件名非法、未选源图或目标路径已存在同名 `.tile.ron` / `.meta` 时留驻弹窗并显示琥珀错误提示，绝不覆盖既有文件与 GUID。创建成功后原子写出 `<Name>.tile.ron` 与同名 `.meta`（`importer: Tile`），将 `selected_asset` 指向新资产展开 `TileAssetInspector`，同步选中 `TilePalette.chosen`（画笔等待显式点击激活）。

### 2.2 `TileAssetInspector` 面板布局与控件矩阵

当 [inspector_panel.rs](../../crates/me-editor/src/inspector_panel.rs) 检测到当前检视资产为 `*.tile.ron`（或从 `Tile Palette` 点击 `[Edit Tile]`）时，统一渲染 `TileAssetInspector`：

```text
TileAssetInspector: WaveLoop.tile.ron *             [Revert] [Apply]
+------------------------------------------------------------------+
| v Base & Shared Settings (Fold_TileBase)                         |
|   Base Sprite   [🖼 AnimSwatches / #1 Red ▾] [Locate]            |
|                 Used as static icon & missing-frame fallback     |
|   Tint          [■ #FFFFFFFF]                                    |
|   Collider      [None                   ▾] (Constant across anim)|
+------------------------------------------------------------------+
| v Frame Animation (Fold_TileAnimation)        [Remove Animation] |
|   [x] Enabled                Loop Mode   [Loop              ▾]   |
|   Ticks / Sec   [ 60     ]   Speed       [──●──────] [ 1.00 ]    |
|   Cell Phase    [Spatial Linear         ▾]                       |
|   Step X (ticks)[  5     ]   Step Y      [ 10     ] (rem_euclid) |
|   Cycle Summary: 4 frames · D = 40 ticks (0.67 s) · P = 40 ticks |
+------------------------------------------------------------------+
| v Frames (4 / 64)                      Batch [ 10 ]t [Set All]   |
|   [+ Drop Sprite / Slices here to append frames]  [+ Add Frame]  |
|   +------------------------------------------------------------+ |
|   | ≡ #0 [🟥] [Inherit Base ▾] [#1 Red    ▾] [ 10 ]t [▲][▼][⧉][✕]| |
|   | ≡ #1 [🟩] [Inherit Base ▾] [#2 Green  ▾] [ 10 ]t [▲][▼][⧉][✕]| |
|   | ≡ #2 [🟦] [Inherit Base ▾] [#3 Blue   ▾] [ 10 ]t [▲][▼][⧉][✕]| |
|   | ≡ #3 [🟨] [Inherit Base ▾] [#4 Yellow ▾] [ 10 ]t [▲][▼][⧉][✕]| |
|   +------------------------------------------------------------+ |
+------------------------------------------------------------------+
| v Preview · Frame #2/4 (Slice #3) · t=25 / P=40 (u=25)           |
|   +--------------+  [⏮] [◀|] [▶ Play] [|▶] [⏭]                   |
|   |              |  Tick [══════════●═════] 25 / 39              |
|   |    [ 🟦 ]    |  [░░░#0░░░|░░░#1░░░|░░░#2░░░|░░░#3░░░]        |
|   |              |  Probe Cell X [ -17 ] Y [ -1 ] -> φ = 25      |
|   +--------------+                                               |
+------------------------------------------------------------------+
```

#### 固定 Widget ID、值域边界与交互规则全表

| 分区 | 字段或控件 | 固定 Widget ID | 值域校验与交互规则 |
| --- | --- | --- | --- |
| 顶栏动作区 | 标题 + 脏标 + 还原／应用 | `TileAssetTitle`<br/>`TileAssetRevertBtn`<br/>`TileAssetApplyBtn` | 草稿 `draft != disk` 时标题附 `"*"` 并激活 `Revert / Apply`；点击 `Apply` 先执行全字段合法性校验，通过后原子覆写 `.tile.ron`（保留 `.meta` GUID 字节不变）并刷新 `TileAssets` 与关联块缓存。 |
| 基底配置区 | `Base Sprite` + `Locate`<br/>`Tint`<br/>`Collider` | `TileBaseSpritePickBtn`<br/>`TileBasePingBtn`<br/>`OpenColor_TileTint`<br/>`TileCollisionPickBtn` | `Base Sprite` 必填有效非零 `AssetGuid` + `slice_id`（附次级文字说明其承担静态回退与缺帧回退源）；`Tint` 限有限 `[0.0..=1.0]`；`Collider` 为 `None \| Solid Cell`，附提示 `"Constant across all animation frames"`。 |
| 动画头部与速率 | `Enabled` 复选框<br/>`Ticks / Sec`<br/>`Speed` 滑杆与输入 | `TileAnimEnabledToggle`<br/>`TileAnimTpsInput`<br/>`Slider_TileAnimSpeed`<br/>`TileAnimSpeedInput` | • `Enabled` 为 `false` 时保留下方帧表可编辑，置灰预览自动播放并提示 `"Disabled — runtime renders Base Sprite"`。<br/>• `Ticks / Sec` 钳制整数 **`1..=240`**（越界输入失焦时钳回边界并在状态栏提示）。<br/>• `Speed` 钳制有限浮点 **`0.0..=16.0`**；设为 `0.0` 时显示次级提示 `"Frozen at t = 0 (cell phase φ still applies)"`。 |
| 循环与相位区 | `Loop Mode`<br/>`Cell Phase`<br/>`Step X / Step Y`<br/>`Seed` + `Reseed` | `TileAnimLoopModePickBtn`<br/>`TileAnimPhaseModePickBtn`<br/>`TileAnimStepXInput`<br/>`TileAnimStepYInput`<br/>`TileAnimSeedInput`<br/>`TileAnimReseedBtn` | • `Loop Mode`：`Loop`（$P=D$）、`Ping-Pong`（$P=2D$，单帧时 $P=1$）、`Once`（错峰延迟基准 $P=D$，播完停驻末帧 $N-1$）。<br/>• `Cell Phase`：<br/>  1) `Synchronized`：隐藏子参数，显示 $\phi(x,y) = 0$；<br/>  2) `Spatial Linear`：显示 `Step X` 与 `Step Y`（各钳制整数 **`[-65536, 65536]`**，支持标签横向拖拽 scrub）；<br/>  3) `Cell Hash`：显示 `Seed`（支持十进制与 `0x` 十六进制解析为 `u32`）及 `[Reseed]` 随机生成新种子。 |
| 帧表顶栏与拖放带 | 批量时长设置<br/>拖放接收带<br/>新增帧按钮 | `TileFrameBatchDurationInput`<br/>`TileFrameBatchApplyBtn`<br/>`TileFrameDropZone`<br/>`TileFrameAddBtn` | • 拖入 `Sprite` 至 `TileFrameDropZone`：拖拽悬停时描亮 `pk::PINK` 虚线框；若源图为与基底同 GUID 的 `Multiple` 图集源图，自动以 `sprite_guid: None` 追加切片帧（若跨源图则填 `Some(guid)` 与相对路径）；总帧数超过 **`64`** 时截断至 `64` 帧并提示 `"Frame count capped at 64"`。<br/>• 点击 `+ Add Frame`：若末帧切片在同一源图存在下一相邻切片则自动递推下一 `slice_id`，否则复制末帧；`N == 64` 时按钮置灰。<br/>• 点击 `[Set All]`：将批量框合法刻度值一次性写入全部帧（单步草稿撤销）。 |
| 单帧卡片行 | 拖拽握把、源图、切片、时长与行动作 | `TileFrameRow_<k>`<br/>`TileFrameGrip_<k>`<br/>`TileFrameSourcePick_<k>`<br/>`TileFrameSlicePick_<k>`<br/>`TileFrameTicks_<k>`<br/>`TileFrameUp_<k>` / `Down_<k>`<br/>`TileFrameDup_<k>` / `Del_<k>` | • **拖拽与按钮重排**：按住 `TileFrameGrip_<k>` 上下移动时在目标行缝隙绘制 `2 px` 亮粉线 `TileFrameInsertLine`（`corner_radius: 0.0`），释放交换顺序；`[▲]` / `[▼]` 单步上移／下移（首帧置灰 `▲`，末帧置灰 `▼`）。<br/>• **源图继承省填**：`TileFrameSourcePick_<k>` 首项固定为 `"Inherit Base Sprite"`（写 `sprite_guid: None, sprite_path: ""`），切换为其他源图时写入 `Some(guid)`。<br/>• **帧时长校验**：`TileFrameTicks_<k>` 支持输入与标签横向拖拽 scrub，单帧范围 **`1..=(tps * 3600)`**，同时动态钳制保证全序列总和 $D = \sum d_j \le u32::MAX / 2$（彻底阻断 `0` 刻度帧与 `PingPong` $2D$ 溢出）。<br/>• **防空帧表保护**：当 `frames.len() == 1` 时，`TileFrameDel_0` 强制置灰禁用（提示使用 `Remove Animation` 退回静态瓦片）；`N == 64` 时 `TileFrameDup_<k>` 置灰禁用。 |

### 2.3 内嵌播停、逐帧步进与相位探针预览台（`TileAnimPreviewBox`）

`TileAnimPreviewBox` 在资产检视器底部提供独立、零场景副作用的确定性验算台：
1. **传输控制条（5 按钮 + 刻度滑杆）**：
   - `TilePreviewFirstBtn`（`[⏮]`）：暂停并将本地刻度 `preview_tick` 置 `0`；
   - `TilePreviewPrevFrameBtn`（`[◀|]`）：暂停并跳至上一帧起始刻度 $S_{k-1}$（若当前位于帧内 $u > S_k$ 则先对齐回本帧起点 $S_k$；按住 `Shift` 点击则精确退 `1` 个刻度 `(preview_tick - 1).rem_euclid(P)`）；
   - `TilePreviewPlayBtn`（`[▶ Play]` / `[⏸ Pause]` / `[↻ Replay]`）：切换自动播放与暂停（焦点在预览区时支持 `Space` 切换）；`Once` 模式下当 $\tau = \text{preview\_tick} - \phi \ge D - 1$ 停驻末帧后，按钮切换为 `[↻ Replay]`，点击归零重播；
   - `TilePreviewNextFrameBtn`（`[|▶]`）：暂停并跳至下一帧起始刻度 $S_{k+1} \bmod P$（按住 `Shift` 点击则精确进 `1` 个刻度）；
   - `TilePreviewLastBtn`（`[⏭]`）：暂停并跳至单趟末刻度 $D - 1$（`PingPong` 模式下再次点击切换至往返末刻度 $2D - 1$）；
   - `Slider_TilePreviewTick`：滑杆范围 `0..=(P - 1)`，下方紧贴按各帧 `duration_ticks` 比例切分的彩色帧段条 `TilePreviewTimelineBar`（`PingPong` 模式在 $D$ 处绘制白色折返中线），拖拽滑杆时自动暂停并实时采样对应帧。
2. **坐标相位探针（`TilePreviewProbeX` / `TilePreviewProbeY`）**：
   - 默认为 `(0, 0)`；作者输入任意正负测试格坐标（如夹具 `(-17, -1)` 或 `(-18, 4)`）时，右侧即时按上游闭式公式显示 `-> φ = <phi> · u = <u> · Frame #<k>`，无需先在场景铺砖即可核验 `SpatialLinear` 与 `CellHash` 的负坐标相位结果。

---

## 3. `Tile Palette` 动画标识混排与 `Scene 2D` 播停预览规范

### 3.1 `Tile Palette` 三类瓦片同盘混排与快捷检视联动

扩展 [tile_palette_assets.rs](../../crates/me-editor/src/tile_palette_assets.rs) 与 [tile_palette_ui.rs](../../crates/me-editor/src/tile_palette_ui.rs)，使静态 `Tile`、动画 `Tile` 与 `RuleTile` 在同一网格／列表中清晰区分且保持零闪烁选片体验：

| 资产类别与状态 | Palette `16×16` 缩略图源 | 右下 `7×7 px` 角标（`corner_radius: 0.0`） | 窄栏（`< 420 px`）右侧短标 | Palette 底部选中详情与快捷动作 |
| --- | --- | --- | --- | --- |
| 纯静态 `Tile`（`animation: None`） | 基底 `(sprite_guid, slice_id)` | 无角标 | 无额外短标 | `<Name> · <Source> / #<id>` + `[Ping]` + **`[Edit Tile]` (`TilePaletteEditTileBtn`)** |
| 启用态动画 `Tile`（`enabled: true`） | 固定采样基底静态精灵（列表内不闪烁跳帧） | 翠绿角标 `"TilePaletteTile_<guid>::anim_badge"`（底 `pk::OK` `#2FBF71`） | `"Anim · <N>f"` | `<Name> (Animated · <N>f · <LoopMode> · <PhaseShort>)` + `[Ping]` + **`[Edit Tile]`** |
| 禁用态动画 `Tile`（`enabled: false`） | 基底静态精灵 | 中性暗灰角标（底 `pk::DIM`） | `"Anim (Off)"` | `<Name> (Animated Off · <N>f)` + `[Ping]` + **`[Edit Tile]`** |
| 含缺帧退化的动画 `Tile`（基底完好，某帧缺失） | 基底静态精灵（**保持允许 `Paint`**） | 琥珀告警角标（底 `pk::WARN` `#F5A524`） | `"Anim ⚠"` | 琥珀提示 `"Frame #<k> missing -> Base fallback"` + `[Ping]` + **`[Edit Tile]`** |
| `RuleTile`（既有契约） | `default_sprite` | 青蓝 `"R"` 角标 `"TilePaletteTile_<guid>::rule_badge"`（`pk::IC_CANVAS` `#38BDF8`） | `"Rule"` | 保持既有 `[Ping]` + `[Edit Rules]`（`TilePaletteEditRulesBtn`） |
| 基底失效或 RON 损坏 | 洋红 `#FF00FF` 占位（**禁用 `Paint`**，允许 `Erase`） | 红色错误角标（`pk::ERR` `#F04D58`） | `"Broken"` | 置顶错误诊断卡（列出 GUID、路径与缺失切片号） |

- **`[Edit Tile]` (`TilePaletteEditTileBtn`) 保层跳转契约**：在 `Tile Palette` 点击 `[Edit Tile]` 时，保留当前 `TilePalette.target` 目标层与已激活画笔模式不丢失，仅将 `selected_asset` 设为该 `.tile.ron` 并将右侧 `Inspector` 切换至 `TileAssetInspector`，便于边刷图边微调 `step_ticks_x / step_ticks_y` 或 `speed`。

### 3.2 `Scene 2D` 顶栏动画预览播停与 `Play / Pause / Step / Stop` 协同

在 `Scene 2D` 视口工具栏右侧（紧邻 `2D`、`Grid` 开关）新增隔离预览控制组：

| 编辑器运行模式 | `SceneTileAnimToggle` 状态与文案 | 时钟源与画面表现 | 分块上传与脏标保证 |
| --- | --- | --- | --- |
| **编辑态 · 预览关闭（默认）** | 未激活常规按钮：`[▶ Anim]` | 不推进时钟；全场景动画瓦片执行**静态回退**，稳定显示基底静态精灵。 | 稳态每帧 `uploaded_chunks == 0`，刷图对位零闪烁干扰。 |
| **编辑态 · 预览开启** | 激活态（翠绿描边 `pk::OK`）：`[⏸ Anim · t=<step>]` + 旁附重置钮 `[⏮]` (`SceneTileAnimResetBtn`) | 推进隔离的 `EditorTilePreviewClock`（点击 `[⏮]` 归零对齐 `F00`）；视锥内动画块按闭式公式实时切帧。 | 屏外块与非切帧步 `uploaded_chunks == 0`；**`scene_dirty` 恒不变，零撤销项写入**。 |
| **进入 `Play` 运行态** | 置灰只读胶囊：`Play · Step #<N>` | 自动挂起编辑态预览，切换至与 `me-player` 共用的 `Stage::FixedUpdate` `TileAnimationClock`（首帧 `completed_steps = 0`）。 | 严格匹配 [tilemap-animated-tiles.md §5.2](tilemap-animated-tiles.md#52-逐步帧相位像素颜色与-animlayer-局部上传统计真值表) 逐帧 `uploaded_chunks` 预算。 |
| **`Play` 下 `Pause` / `Step`** | 置灰只读胶囊：`Paused · Step #<N>` | `Pause` 冻结 `completed_steps`；每次点击顶部 `Step` 精确递增 `completed_steps += 1` 推进单步。 | `Pause` 驻留期连续刷新 `uploaded_chunks == 0`；`Step` 仅上传当步实际切帧的可见块。 |
| **点击 `Stop` 返回编辑态** | 恢复进入 `Play` 前的开关状态 | 销毁运行态时钟与块帧签名缓存，还原编辑态场景快照；若进 `Play` 前预览关闭则回基底静态视图，若原开启则从 `t = 0` 重启预览。 | 精确还原 `pre_play_dirty` 与编辑态 `TransactionLog`。 |

---

## 4. 跨 `16×16` 块画笔相位检查与碰撞稳定反馈

### 4.1 跨正负块画笔悬停与拖刷的实时相位预览

```mermaid
flowchart LR
    Hover["Scene 2D 画笔悬停格 (x,y) 或跨块拖刷集 ΔG"] --> Mode{"SceneTileAnimToggle<br/>是否开启预览?"}
    Mode -- "关闭 (默认静态编辑)" --> BasePrev["按 0.55 半透明渲染基底静态精灵 + 1.6px 橙框"]
    Mode -- "开启 (实时相位预览)" --> PhaseEval["对每格 c=(x,y) ∈ ΔG 计算 CellCoord::split(x,y)<br/>与欧氏非负相位 φ(x,y) = L(x,y).rem_euclid(P)"]
    PhaseEval --> FramePick["结合 preview_steps 求 u 与命中帧 frames[k]<br/>(若 frames[k] 缺失则回退基底切片)"]
    FramePick --> EmitQuad["遮罩原格并以 0.55 半透明绘制实时相位帧 + 1.6px 橙框<br/>(未松手前零 TileChunk.revision 递增)"]
```

1. **跨负正块接缝无断层目视校验**：
   - 当作者选中 `WaveLoop.tile.ron`（`SpatialLinear(5, 10)`，$D=40$）开启 `[⏸ Anim]` 预览，并从负块 `(-2, -1)` 的 `(-17, -1)` 横向拖刷至正块 `(1, -1)` 的 `(16, -1)` 时，笔划覆盖层对整条 34 格（横跨 `(-2,-1), (-1,-1), (0,-1), (1,-1)` 四个块）实时按 `rem_euclid(40)` 渲染彩色波纹推进；在零点接缝 `(-1, -1) [φ=25]` 与 `(0, -1) [φ=30]` 处色带平滑衔接，直观排除任何负坐标取模翻折错误。
   - 松开左键时仅提交 `1` 条 `SceneOp::PatchTileCells`（写入逻辑 `tile_guid`）；按 `Esc`、窗口失焦或进入 `Play` 取消笔划时，预览层即时清空，底层块缓冲零重上传恢复原状。
2. **底部 `Status Bar` 跨块相位检查读数与 `Pick` 契约**：
   - 当目标层有效且指针位于 `Scene 2D` 格 `(x, y)` 时，`Status Bar` 实时输出块坐标与相位诊断：
     - **预览关闭（静态态）**：`AnimLayer · Paint · Cell (-17,-1) · Chunk (-2,-1) · WaveLoop (Anim 4f · φ=25/40 · Preview Off)`
     - **预览开启或 `Play / Pause` 态**：`AnimLayer · Paint · Cell (-17,-1) · Chunk (-2,-1) · φ=25/40 · t=0 -> Frame #2/4 (Slice #3)`（若命中缺帧回退则尾段追加琥珀 `Fallback -> Base #1`）。
   - **`Pick` 吸管恒取逻辑资产**：在任意时刻用 `Pick` 点击动画瓦片格，始终读取 `Tilemap` 格内逻辑 `TileAsset` GUID 更新 `TilePalette.chosen`，绝不因动画切帧或缺帧回退改变拾取到的资产身份。

### 4.2 跨块碰撞线框与 2D 遮光轮廓恒定反馈

开启 Scene `Physics 2D` 或 `Shadow 2D` 辅助线观察挂载 `TilemapCollider2D(MergedRects)` 的动画层（如夹具 `ConveyorLayer` 横跨 `(-1, -1)` 与 `(0, -1)` 铺设的 4 格 `ConveyorSolid`）时：
- 合并碰撞绿框与遮光轮廓仅消费 `TileAsset.collision` 与 `TileChunk.revision`；
- 在编辑态开启 `[⏸ Anim]` 预览或进入 `Play` 连续运行 `F00..F60` 切帧期间，跨块碰撞合并矩形线框保持静止不变（`0` 次几何重算），上方动态刚体 `CrateBox` 平稳休眠贴合台面无微弹跳。

---

## 5. 双轨撤销隔离、`200 px` 极窄栏与缺帧恢复规范

### 5.1 焦点感知的双轨撤销协议

| 维度 | 轨道 A：Scene 瓦片画笔与图层编辑 | 轨道 B：`TileAssetInspector` 帧表与参数编辑 |
| --- | --- | --- |
| **状态宿主** | `app.world.resource::<TransactionLog>()`（`SceneOp::PatchTileCells` 等） | `EditorState::tile_asset_draft` 独立环形栈 `(undo_stack, redo_stack)`（上限 `64` 步） |
| **持久化目标** | `.mscene.ron` / `.mscene.bin`（**仅含逻辑 `tile_guid` 与 `tile_path`，零运行态帧号落盘**） | `assets/.../<Name>.tile.ron`（**严格保持 `.tile.ron.meta` 原 GUID 字节不变**） |
| **快捷键路由** | `FocusPanel` 为 `Scene`、`Hierarchy`、`TilePalette` 或检视场景实体时按 `Ctrl+Z / Ctrl+Y` | `FocusPanel::Inspector` 检视 `*.tile.ron` 且无活跃画笔笔划时按 `Ctrl+Z / Ctrl+Y` |
| **连续拖拽合并与取消** | 活跃画笔笔划中按 `Ctrl+Z` 或 `Esc` 仅取消未落盘预览，既有撤销栈不变 | 连续拖拽 `Speed`、`Step X / Y` 或单帧 `duration_ticks` 标签时实时刷新内嵌预览，`PointerUp`（终值 $\ne$ 初值）仅记 **`1` 步**草稿撤销；拖拽中按 `Esc` 回退按下前初值且撤销栈 `+0` |
| **`Apply / Revert` 与跨面板联动** | 提交／撤销画笔改动后仅递增受影响 `16×16` 块 `revision` | 点击 `[Apply]`（或对已落盘状态执行资产 `Undo / Redo` 写回磁盘）即时刷新 `ReadyTile` 与可见动画块帧签名，**`scene_dirty` 保持不变**；点击 `[Revert]` 丢弃未保存修改还原磁盘版本；未 `Apply` 切选其他资产时保留内存草稿并在重回该瓦片时恢复 `"*"` 标记 |

### 5.2 `200 px` 极窄栏响应式布局规则

以 `insp_widgets::inspector_available_width(tree, body) < 260.0 px` 为窄栏断点（覆盖 `1600×900`、`1024×720`、`880×640` 窗口及手动缩至 `200 px` 逻辑宽度的 `Inspector` 与 `Tile Palette`）：

| 面板区域 | 宽栏态（`iw >= 260 px`） | 极窄栏态（`200 px <= iw < 260 px`） | 可点尺寸与零溢出硬约束 |
| --- | --- | --- | --- |
| `TileAssetInspector` 顶栏与参数行 | 左标签 + 右控件单行并排；`Step X / Step Y` 双列同行 | 标签置顶独占一行，`Base Sprite`、`Loop Mode`、`Cell Phase`、`Step X`、`Step Y`、`Seed` 控件各占 `100%` 宽；`Revert / Apply` 双列等分整行 | 拾取框与输入框宽 `>= 140 px`、高 `24 px`，右缘留白 `>= 6 px` |
| 帧表顶栏与拖放带 | `Frames (N/64)` 与 `Batch [10]t [Set All]` 同行 | 首行显示 `Frames (N/64)` + `[+ Add]`；次行全宽排 `Batch [10]t` + `[Set All]`；`TileFrameDropZone` 折行显示短提示 `"+ Drop Sprite / Slices"` | 按钮高 `22..24 px`，支持纵向滚动全量抵达 |
| 单帧卡片 `TileFrameRow_<k>` | 单行横排：`≡ #k [缩略图] [源图▾] [切片▾] [Ticks] [▲][▼][⧉][✕]` | **双行紧凑卡片**：<br/>• 第 1 行：`≡ #k` + `24×24 px` 缩略图 + 右对齐 `[▲][▼][⧉][✕]`（各 `22×22 px`）；<br/>• 第 2 行：切片拾取器（弹性占满剩余宽，源图继承切换并入切片菜单首分组）+ 右侧固定 `62 px` 宽 `TileFrameTicks_<k>` | 操作按钮恒 `>= 22 × 22 px`，缩略图不压缩，零水平截断 |
| 内嵌预览台 `TileAnimPreviewBox` | 左侧 `112×112 px` 预览框，右侧纵向排传输钮、滑杆与探针 | **上下纵向堆叠**：<br/>1) 居中 `96×96 px` 预览画布；<br/>2) 居中 5 枚传输按钮 `[⏮][◀|][▶/⏸][|▶][⏭]`（每枚 `28×24 px`、`gap=4 px`，总宽 `156 px <= 188 px` 净宽）；<br/>3) 全宽 `Slider_TilePreviewTick` 与帧段色带；<br/>4) 双列等分 `Probe X` / `Probe Y` + 次行 `-> φ` 读数 | 全部 5 枚播停逐帧按钮完整可见可点，绝不溢出 `200 px` 面板 |
| 失效诊断横幅与 `Tile Palette` | 横幅同行附修复按钮；Palette `>= 420 px` 多列网格 | 横幅按 `(iw - 20.0).max(120.0)` 自动折行，`[Rebind Slice]`、`[Use Base]`、`[Locate Sprite]` 全宽纵向堆叠；Palette `< 420 px`（含 `200 px`）切 `22 px` 单列列表附 `"Anim · Nf"` 短标 | 悬停或键盘聚焦显示完整相对路径与切片名 |

### 5.3 五态分级失效诊断与帧丢失一键恢复矩阵

> [!IMPORTANT]
> **与 `RuleTile` 的关键语义边界**：`TileAsset` 帧动画在基底静态精灵完好、仅某动画帧子图缺失（`missing-frame`）时，**绝不整格变洋红，也绝不阻断 `me-player` 启动**——双端统一在采样命中该损坏帧期间回退渲染 `TileAsset` 基底静态精灵，其余完好帧照常播放！仅当 `.tile.ron` 自身损坏或**基底静态精灵失效（`missing-base`）**时，才触发 Editor 洋红占位与 `me-player` 非零预检拦截。

| 故障状态与注入场景 | Scene / Game 画面表现 | `Tile Palette` 与 `TileAssetInspector` 诊断及一键恢复动作 | 独立 `me-player` 表现 |
| --- | --- | --- | --- |
| **1. 静态瓦片、`enabled: false`、`speed == 0.0` 或关闭 Scene 预览** | 稳定渲染基底静态精灵 `(sprite_guid, sprite_slice_id)`，稳态 `uploaded_chunks == 0`。 | 零告警正常编辑。 | 渲染基底静态精灵，退出码 `0`。 |
| **2. `SpriteAtlas` 重烘焙（如 `padding_px: 2 -> 8`）** | 帧边界原子更新 `ReadyTile` 绑定代际并重传关联可见块 1 次，相位与刻度不断流。 | `.tile.ron` 与 `.mscene.ron` 零修改。 | 烘焙前后像素逐点一致（非边缘容差 `<= ±1`），退出码 `0`。 |
| **3. 图集页 `.mcook` 缺失／过期，源 PNG 完好（`missing-page`）** | 自动切 `SpriteSampling::SourceFallback` 采样源图切片，动画正常播放，`Paint` 正常可用。 | Palette 详情区与 `TileAssetInspector` 顶部显示琥珀提示 `"Source Sprite fallback"` 与 **`[Open Sprite Atlas]` (`TileOpenAtlasBtn`)** 一键跳转重烘焙。 | 无缝回退源图采样，画面一致，退出码 `0`。 |
| **4. 单帧或多帧丢失（`missing-frame`：基底完好，但 `frames[k]` 子图被删或跨图源缺失）** | **按帧静态基底回退**：采样命中完好帧 $j \ne k$ 时正常显示第 $j$ 帧；**命中损坏帧 $k$ 期间自动回退显示基底静态精灵**（例如删除 `slice_id = 3` 蓝后，`WaveLoop` 在 `F00` 原蓝格显示基底纯红 `#FF0000`，而同层 `φ=30` 格正常显示纯黄 `#FFFF00`，`F05` 全员正常变纯黄 `#FFFF00`）。 | • Palette 标琥珀 `"Anim ⚠"` 角标，保持允许 `Paint`；Console 按 `(tile_guid, k)` 去重输出 `1` 条 `TileAnimationFrameFallback` 告警。<br/>• `TileAssetInspector` 顶部展开琥珀横幅 `TileAnimBrokenBanner`，将损坏行 `TileFrameRow_<k>` 描琥珀框标明 `"⚠ Missing Slice #<id>"`，并在行内提供三项一键恢复：<br/>  1) **`[Rebind Slice]` (`TileFrameRebind_<k>`)**：重选有效切片；<br/>  2) **`[Use Base]` (`TileFrameUseBase_<k>`)**：一键改绑基底 `sprite_slice_id`；<br/>  3) **`[✕]` (`TileFrameDel_<k>`)**：当 `N > 1` 时移除该坏帧；<br/>  点击 `[Apply]`（或外部恢复原 `.meta` 切片 ID）后全场景即时恢复完整序列播放。 | 与 Editor 同规执行缺帧静态基底回退，输出单次去重 `TileAnimationFrameFallback` 告警，**正常生成 PNG 且退出码为 `0`**。 |
| **5. `.tile.ron`／`.meta` 缺失损坏、GUID 冲突，或基底静态精灵自身失效（`missing-base`）** | 保留格占用供擦除与撤销，整格渲染实色**洋红 `#FF00FF`** 占位块。 | Palette 置顶红色错误卡，禁用 `Paint`、允许 `Erase`；`TileAssetInspector` 将 `TileBaseSpritePickBtn` 标红 `pk::ERR` 并提供重绑有效基底入口。 | `TileAssets::preflight` 拦截并输出瓦片 GUID、原因与首个格坐标，**非零退出且不写残损 PNG**。 |

---

## 6. 夹具真值核对、证据边界与 `AT-01 ~ AT-12` 走查清单

### 6.1 固定夹具 `assets/tilemap-animated-tiles/` 跨块测点与关键步核对表

严格以 [tilemap-animated-tiles.md §5.1–§5.2](tilemap-animated-tiles.md#51-原创固定夹具assetstilemap-animated-tiles) 为唯一数值事实源（分辨率 `320 × 180`，每格 `8 × 8 px`，格 `(x, y)` 像素中心 `(164 + 8x, 86 - 8y)`；`slice_id 1..5` 依次为纯红 `#FF0000`、纯绿 `#00FF00`、纯蓝 `#0000FF`、纯黄 `#FFFF00`、纯青 `#00FFFF`）：

| 测点组与格坐标 `(x, y)` | 所属 `16×16` 块 | 绑定瓦片与相位 $\phi$ | 关键步像素期望（编辑静态态 $\to$ `F00` $\to$ `F05` $\to$ `F10` $\to$ `F25` $\to$ `F30` $\to$ `F60`） | 核心走查意图 |
| --- | --- | --- | --- | --- |
| `(-17, -1), (-1, -1), (15, -1)`<br/>中心 `(28,94), (156,94), (284,94)` | `(-2,-1), (-1,-1), (0,-1)` | `WaveLoop` · $\phi = 25$ | 静态**红** $\to$ `F00` **蓝** $\to$ `F05` **黄** $\to$ `F10` **黄** $\to$ `F25` **绿** $\to$ `F30` **绿** $\to$ `F60` **红**（`missing-frame` 删 `#3` 时 `F00` 回退**红**，`F30` 仍为**绿**） | 验证负块跨零点正块 `rem_euclid(40)` 相位一致与缺帧按格回退 |
| `(-16, -1), (0, -1), (16, -1)`<br/>中心 `(36,94), (164,94), (292,94)` | `(-1,-1), (0,-1), (1,-1)` | `WaveLoop` · $\phi = 30$ | 静态**红** $\to$ `F00` **黄** $\to$ `F05` **黄**（块 `(1,-1)` `uploaded=0`）$\to$ `F10` **红** $\to$ `F25` **绿** $\to$ `F30` **蓝** $\to$ `F60` **绿**（`missing-frame` 删 `#3` 时 `F30` 回退**红**） | 验证跨块接缝相邻格 $+5$ 刻度连续推进及未切帧块零重传 |
| `(-18, 4)` / `(-17, 4)`<br/>中心 `(20, 54)` / `(28, 54)` | `(-2, 0)` | `SparkHash` · $\phi = 34 / 0$ | 静态**红/红** $\to$ `F00` **黄/红** $\to$ `F06` **红/红**（单块重传 `1`）$\to$ `F10` **红/绿** $\to$ `F30` **蓝/黄** $\to$ `F40` **黄/红** | 验证负坐标 `SplitMix64` 双端比特级一致错相 |
| `(-4, 2)` 中心 `(132, 70)` | `(-1, 0)` | `GateOnce` · $\phi = 0$ | 静态**红** $\to$ `F00` **红** $\to$ `F10` **绿** $\to$ `F20..F60` 恒停驻**蓝**（`F21..F60` 该块 `uploaded=0`） | 验证 `Once` 播完停驻末帧且后续零块重传 |
| `(0, 2)` 中心 `(164, 70)` | `(0, 0)` | `BeaconPingPong`（`10t,15t,5t`，$2D=60$） | 静态**红** $\to$ `F00` **红** $\to$ `F10` **绿** $\to$ `F25..F34` **蓝**（正向 `5t` + 反向 `5t` 共 `10` 步）$\to$ `F35..F49` **绿** $\to$ `F50..F60` **红** | 验证不等长帧对称往返无跳帧与 `60` 步精确闭合 |
| `(18, 2)` 中心 `(308, 70)` | `(1, 0)` | `LegacyStone`（纯静态） | 全程恒为**青 `#00FFFF`**，`F01..F60` 累计 `uploaded_chunks == 0` | 验证旧静态瓦片零字节差异兼容与静态块短路 |
| `(320, 0)`（屏外） | `(20, 0)` | `WaveLoop`（视锥外） | 全程计入 `culled_chunks == 1`，`0` 次相位求值、`0` 次上传；平移编辑器相机入屏当帧直接显示准确当前帧 | 验证第 1 级视锥剔除短路与无状态即时追帧 |
| `(-2,-6)..(1,-6)` + `CrateBox` `(0,-4.6)` | `(-1,-1)` 跨 `(0,-1)` | `ConveyorSolid`（`SolidCell`） | `F00..F60` 经历 6 次红／绿切帧，`CrateBox` 全程 `\|y - (-4.6)\| <= 0.005`，碰撞重建次数 `0`，额外碰撞事件 `0` | 验证动画切帧与物理碰撞、遮光轮廓完全解耦 |

### 6.2 无窗口离屏与独立桌面会话证据边界

> [!NOTE]
> 所有验证副本、离屏抓图与统计 JSON 统一输出至 `tmp/docs-artifacts/testing-batches/tilemap-animated-tiles/`（执行脚本见 [tilemap-animated-tiles.md §5.3](tilemap-animated-tiles.md#53-双端后台验收断言与一键复现命令)），严禁将截图或测试 JSON 写入 `docs/`。多模态走查读取截图前须校验单图 `<= 250 KB` 且长边 `<= 1024 px`（`320 × 180` 抓图天然满足约束）。

- **无窗口离屏可完整证明范围（`--nographics --verify-animated-tiles` + `me-cli cook` + `me-player`）**：四路创建与静态升降级、帧表拖放追加／重排／防空保护／时长编辑、内嵌预览播停与逐帧跳转、Tile Palette 三态混排与保层 `[Edit Tile]`、Scene 预览开关与 `Play / Pause / Step / Stop` 步进、跨四块接缝画笔相位预览与状态栏读数、双轨撤销隔离与 `.mscene.ron` 零派生落盘、三级分块上传预算、跨块刚体静置零重建、图集重烘焙／缺页源图回退、`missing-frame` 基底回退 vs `missing-base` 洋红／Player 预检拦截，以及 `1600×900 / 1024×720 / 880×640`（`200 px` 窄栏）控件几何零裁切。
- **独立 Windows 桌面会话待测边界（记入 `docs/testing-batches.md`）**：
  1. `DESK-AT-01`：从 `Project` 面板真实鼠标拖拽多切片 `Sprite` 进入 `TileFrameDropZone` 及按住 `TileFrameGrip_<k>` 跨滚动区上下重排的物理光标与滚动跟随手感；
  2. `DESK-AT-02`：窗口化交换链下同时开启 `Scene 2D` `[⏸ Anim]` 与 `TileAssetInspector` 内嵌预览时的双视口帧率平滑度；
  3. `DESK-AT-03`：`TileCreateName` 在真实系统中文 IME 下的预编辑候选窗定位与 `Esc` 取消预编辑不误关弹窗；
  4. `DESK-AT-04`：跨 `100% ↔ 150% / 200%` 混合 DPI 显示器拖移窗口后，`200 px` 逻辑窄栏下 5 枚播停按钮与 `7 × 7 px` Palette 动画角标的清晰度与点击命中。

### 6.3 实现后界面走查逐项验收清单（`AT-01 ~ AT-12`）

| 编号 | 走查主题 | 操作步骤与通过判据 |
| --- | --- | --- |
| `AT-01` | 架构门禁、冒泡与微圆角 | `python scripts/check-arch.py` 与 `npm run check:asset-meta` 均退出 `0`（新增模块单文件 `<= 600` 行）；所有新增帧行按钮、预览按钮与 Palette 角标装饰子节点含 `"::"` 命中零死区；`7×7 px` 角标与时间轴细线显式 `corner_radius: 0.0`。 |
| `AT-02` | 四路创建与静态无损升降级 | 分别从 `Assets > Create > 2D`、Project `Multiple` 源图右键、Sprite Editor 多切片选中创建 `.tile.ron` + `.meta`；在 `LegacyStone.tile.ron` 点击 `+ Enable Animation` 后再点 `Remove Animation` 并 `Apply`，断言磁盘字节与原纯静态文件 `100%` 一致（无残留 `animation` 键）。 |
| `AT-03` | 帧表拖放追加、重排与边界保护 | 向 `TileFrameDropZone` 拖入多切片源图追加帧（验证超出 `64` 帧上限自动截断提示）；用 `TileFrameGrip_<k>` 与 `[▲]/[▼]` 重排帧序；验证 `[Set All]` 批量改时长、单帧 `0` 刻度拦截，以及仅剩 `1` 帧时 `TileFrameDel_0` 强制置灰防空。 |
| `AT-04` | 内嵌播停、逐帧步进与相位探针 | 在 `BeaconPingPong` 与 `WaveLoop` 的 `TileAnimPreviewBox` 中依次触发 `[⏮]`、`[▶/⏸]`、`[|▶]`、`[◀|]`、`Shift+[|▶]`、`[⏭]` 与 `Slider_TilePreviewTick` 拖拽；在 `Probe X/Y` 输入 `(-17, -1)`，断言实时读出 `φ = 25` 且 `t = 0` 预览蓝色 `#0000FF`。 |
| `AT-05` | Tile Palette 三态混排与保层跳转 | 打开 `TilePalette` 核对静态 `LegacyStone`（无标）、动画 `WaveLoop`（翠绿标／窄栏 `"Anim · 4f"`）与 `RuleTile`（青蓝 `"R"` 标）同盘混排与搜索过滤；先选定目标层 `AnimLayer` 与 `Paint`，点击 `[Edit Tile]` 切入 `TileAssetInspector`，断言 `Target Layer` 与 `Paint` 保持激活不丢。 |
| `AT-06` | Scene 预览开关与 `Play / Pause / Step / Stop` | 编辑态默认 `[▶ Anim]` 关闭时，全图动画格呈基底红 `#FF0000` 且连续帧 `uploaded_chunks == 0`；开启 `[⏸ Anim]` 实时切帧且 `scene_dirty == false`；进入 `Play` 后测 `Pause`（`uploaded_chunks == 0`）、`Step`（推进 `1` 步）与 `Stop`（完整恢复编辑态静态视图与原脏标）。 |
| `AT-07` | 跨四块接缝画笔相位检查 | 开启 `[⏸ Anim]` 选 `WaveLoop`，在空行从 `(-17, -1)` 悬停并拖刷至 `(16, -1)`（横跨 `(-2,-1)..(1,-1)` 四块）：释放前验证 `(-1, -1)` 与 `(0, -1)` 半透明预览帧色符合 `φ=25 / φ=30` 无镜像翻折且状态栏准确显示块号与帧号；释放后单笔生成 `1` 条 `PatchTileCells` 事务。 |
| `AT-08` | 双轨撤销隔离与场景存档纯洁性 | 在 `TileAssetInspector` 连续 scrub 帧时长后松手，按 `Ctrl+Z / Ctrl+Y` 验证 `1` 步回退／重做草稿且不消耗场景 `TransactionLog`；在经历 `Play -> F30 -> Stop` 后保存副本并重开，断言 `.mscene.ron` 仅存逻辑 `tile_guid`、与初始场景字节恒等。 |
| `AT-09` | 分块上传预算与跨块碰撞稳定 | 核对 `F00..F60` 双端像素与 `AnimLayer` 每步 `uploaded_chunks`（`F01..F04 = 0`、`F05 = 3`、`F10 = 6`、`F21..F24 = 0`、`F30 = 4`、静态块 `(1,0)` 全程 `0`、屏外块 `(20,0)` 全程剔除）；核对 `ConveyorLayer` 上 `CrateBox` 全程静置且碰撞重建 `0` 次。 |
| `AT-10` | 缺帧静态基底回退与一键修复恢复 | 在 `missing-frame` 副本删除 `slice_id = 3`：验证双端 `F00` 原蓝格回退基底纯红 `#FF0000`、同层黄格正常、Player 退出码 `0`；在 `TileAssetInspector` 通过 `[Rebind Slice]` 将坏帧改绑为 `slice_id = 2` 并 `Apply`，验证琥珀告警消失且 `F00` 即时渲染新绑定纯绿 `#00FF00`；另在 `missing-base` 副本验证 Editor 洋红 `#FF00FF` 与 Player 非零预检拦截。 |
| `AT-11` | 图集重烘焙与缺页源图回退 | 执行 `me-cli cook`、修改 `AnimTiles.spriteatlas.ron` `padding_px: 8` 重烘焙，以及删除 `.mcook` 触发 `SourceFallback`（核对 `[Open Sprite Atlas]` 提示），断言双端 `F00, F10, F25, F30` 像素差 `<= ±1` 且 `.tile.ron` 零改动。 |
| `AT-12` | `200 px` 极窄栏响应式布局 | 在 `1600×900`、`1024×720`、`880×640` 及 `200 px` 宽 `Inspector` / `Tile Palette` 下，验证帧行转为双行卡片、内嵌预览 5 按钮居中完整可点、缺帧恢复按钮全宽折行无横向截断或重叠。 |

### 6.4 Inspector 与 Palette 走查回填（task_11c9133c）

原生补验固定 Windows x64 Release Editor `target/animated-tiles-release-e44e3e4/bin/me-editor.exe`，源码 `e44e3e4`，SHA-256 `ea4a3dac7a2e06edf6b2b5817d3e3e025d59e63061b7f17e3e31c80a4cef7dbe`。本轮复算 Editor、Player、CLI 三枚指纹，核对 QA 汇总判定与首轮回执，从 `native-fixture` 复制 25 个文件并逐字节核对解压内容。干净副本以 `assets/tilemap-animated-tiles/scenes/Main.mscene.ron` 为启动场景，含动画、静态和 RuleTile 资产。 [冻结候选][at-native-candidate] · [隔离工程][at-native-fixture] · [夹具 ZIP][at-native-zip] · [指纹索引][at-native-index]

以下后台结论沿用 QA 台账 `6752400` 的最终签收范围。AT-06 使用 `e44e3e4` Editor 与 `aa7a412` Player。AT-09 使用 `e44e3e4` 对账驱动核对 `aa7a412` 留存的帧与报告。其余条目沿用首轮 `aa7a412` 的通过证据及 AT-11 定向补跑。 [QA 台账][at-native-ledger] · [最终汇总][at-native-final]

| 编号 | 操作与实际结果 | 证据 |
| --- | --- | --- |
| AT-01 | 后台通过。架构和资产侧车门禁通过。中心命中、装饰节点冒泡、时间轴细线和 `7×7 px` 动画角标方角通过。 | [首轮门禁][at-native-first] · [Editor 断言][at-native-editor] |
| AT-02 | 后台通过。依次从 Assets 菜单、Project 空白右键、Project 多切片源图右键、Sprite Editor 多选创建，帧切片分别为 `[1]`、`[1]`、`[1,2,3,4,5]`、`[1,2]`。新资产均生成有效侧车 GUID。LegacyStone 加上动画再移除并 Apply，资产与侧车字节均恢复。 | [Editor 创建断言][at-native-editor] |
| AT-03 | 后台通过。拖入多切片、用箭头及抓手重排，顺序为 `[1,3,2,4]`。批量 12t、0t 校验、64 帧截断提示和单帧删除禁用通过。原生拖放与跨滚动区持续拖动见 DESK-AT-01。 | [Editor 帧表断言][at-native-editor] |
| AT-04 | 后台通过。首末帧、前后步进、Shift 步进、播停与拖轨通过。探针 `(-17,-1)` 在 `t=0` 显示 `φ=25` 及蓝色切片 `#3`。双预览流畅度见 DESK-AT-02。 | [Editor 预览断言][at-native-editor] |
| AT-05 | 后台通过。LegacyStone、WaveLoop 与 Wall RuleTile 混排，搜索可过滤。选定 AnimLayer 后执行 Edit Tile，打开 WaveLoop Inspector，原目标层与 Paint 状态保持。 | [Editor Palette 断言][at-native-editor] |
| AT-06 | 后台通过。Scene 开关、Play／Pause／Step／Stop 及恢复已覆盖。新 Editor 的 TP-01～12 通过，TP-02 按钮滚轮后由 `Y=526` 到 `415` 并命中。保存重开副本在冻结 Player 中的 F00／F60 最大 RGBA 通道差与变化像素均为 `0`。 | [Scene 播放断言][at-native-editor] · [定向复验][at-native-at06] |
| AT-07 | 后台通过。跨 `(-2,-1)..(1,-1)` 四块拖刷，第 `-1`／`0` 列状态栏相位分别为 `25`／`30`，笔刷预览与一次落笔事务通过，Undo／Redo 可恢复占格。 | [Editor 跨块笔刷断言][at-native-editor] |
| AT-08 | 后台通过。Inspector 草稿 Undo／Redo 保持场景历史和脏标，Apply 前资产字节恒定。Playback 后副本保存重开与逻辑场景归档通过。 | [Editor 草稿与场景断言][at-native-editor] |
| AT-09 | 后台通过。61 对帧全帧 RGBA 零差异，每步上传坐标与字节吻合，F00 全图上传 10 块，F05／F10／F30 的 AnimLayer 上传 3／6／4 块。静态块后续零上传，屏外块全程剔除，CrateBox 最大 Y 偏差 `0.00002146`，额外接触为 0。 | [正式对账][at-native-at09] · [稳定性汇总][at-native-final] |
| AT-10 | 后台通过。删除切片 `#3` 后，F00 原蓝格回退基底红，同层黄格正常，Player 可抓帧。Rebind Slice 选绿 `#2` 后 Apply，告警消失，F00 恢复为绿。缺基底另测 Editor 洋红和 Player 非零退出且无输出。 | [Editor 诊断与修复断言][at-native-editor] · [双端故障回执][at-native-first] |
| AT-11 | 后台通过。图集初烘、padding 2→8 重烘和缺页回源 24/24，最大差 `0 LSB`。作者资产守恒由定向补跑覆盖。 | [图集复验汇总][at-native-final] · [定向日志][at-native-atlas] |
| AT-12 | 后台通过。三档逻辑窗口 `1600×900`、`1024×720`、`880×640` 的 Inspector／Palette 分栏目标为 `200 px`，断言容差 `±2 px`。帧卡双行，5 枚播放按钮无重叠且中心命中，缺帧按钮纵排并处于栏内。原生 DPI 和命中见 DESK-AT-04。 | [Editor 三档布局断言][at-native-editor] |

#### DESK-AT-01～04 原生差额

本轮通过无头环境复核候选和回执。以下项目仍需交互式 Windows 桌面。窗口实际尺寸、DPI、Inspector／Palette 实际逻辑宽度均未测，请分项记录环境、操作和现场证据。原始证据存入 `tmp/docs-artifacts/testing-batches/tilemap-animated-tiles/task_11c9133c/`。 [待测条件与候选指纹][at-native-index]

| 编号 | 现场操作与采证 | 本轮判定 |
| --- | --- | --- |
| DESK-AT-01 | 从 Project 实拖 `AnimSwatches.png` 至 `TileFrameDropZone`，记录追加切片顺序。持按帧行抓手拖至列表上、下滚动边缘，记录滚动方向、释放前后顺序和误放情况。 | 未执行。需要物理鼠标与真实窗口内拖拽、滚动捕获。 |
| DESK-AT-02 | Scene 2D 打开 `[⏸ Anim]`，在 WaveLoop Inspector 同时内嵌播放，记录两处连续换帧和可见卡顿。单独暂停 Inspector 后确认 Scene 仍播放。 | 未执行。需要窗口化交换链与双预览并行的现场证据。 |
| DESK-AT-03 | 聚焦 `TileCreateName`，用 Windows 中文输入法进入预编辑。记录候选窗相对字段的位置，按 Esc 检查预编辑取消、弹窗保持，再选字确认。 | 未执行。需要系统中文 IME 与原生焦点。 |
| DESK-AT-04 | 在 `100%` 与 `150%`／`200%` 显示器之间双向拖移窗口，记录每次迁移前后实际 DPI、窗口大小和 200 px 逻辑栏宽。点击 5 枚预览按钮中心与动画角标处的 Palette 条目，检查裁切及角标清晰度。 | 未执行。需要混合 DPI 显示器与真实窗口迁移。 |

**退回复验准备。** 同指纹 `e44e3e4` Release Editor 用 `--project <隔离工程> --scene assets/tilemap-animated-tiles/scenes/Main.mscene.ron --hub-result <回执> --nographics` 启动，退出 `0` 并返回 Editor Ready，25 个夹具文件指纹保持。AT-01～12 沿用签收回执。当前会话仅具备无头验收条件，真实拖放与滚动、窗口化双预览、中文 IME、混合 DPI 命中四项仍未采证。 [现场准备回执][at-desk-preflight]

[at-native-candidate]: ../../tmp/docs-artifacts/testing-batches/tilemap-animated-tiles/task_b6654b4e/retest-e44e3e4/candidate.json
[at-native-final]: ../../tmp/docs-artifacts/testing-batches/tilemap-animated-tiles/task_b6654b4e/retest-e44e3e4/receipt.json
[at-native-at06]: ../../tmp/docs-artifacts/testing-batches/tilemap-animated-tiles/task_b6654b4e/retest-e44e3e4/at06-receipt.json
[at-native-at09]: ../../tmp/docs-artifacts/testing-batches/tilemap-animated-tiles/task_b6654b4e/retest-e44e3e4/at09/acceptance-cc20f3a6bd31/summary.json
[at-native-first]: ../../tmp/docs-artifacts/testing-batches/tilemap-animated-tiles/task_b6654b4e/receipt.json
[at-native-atlas]: ../../tmp/docs-artifacts/testing-batches/tilemap-animated-tiles/task_b6654b4e/followup.log
[at-native-editor]: ../../tmp/docs-artifacts/testing-batches/tilemap-animated-tiles/task_b6654b4e/matrix/acceptance-f91ec99d2df6/editor/editor-cases.json
[at-native-ledger]: https://github.com/lyzardiar/MEgine/commit/6752400efeee154f5bad0ff8bea1379c152cea82
[at-native-fixture]: ../../tmp/docs-artifacts/testing-batches/tilemap-animated-tiles/task_11c9133c/native-fixture/meproject.ron
[at-native-zip]: ../../tmp/docs-artifacts/testing-batches/tilemap-animated-tiles/task_11c9133c/native-fixture-e44e3e4.zip
[at-native-index]: ../../tmp/docs-artifacts/testing-batches/tilemap-animated-tiles/task_11c9133c/evidence-index.json
[at-desk-preflight]: ../../tmp/docs-artifacts/testing-batches/tilemap-animated-tiles/task_11c9133c/producer-recheck/desktop-preflight.json
