# 矩形 TileAsset 帧动画规格

- **任务编号**：`task_00762ca8`
- **所属分期**：[unity-capability-roadmap.md](unity-capability-roadmap.md) Phase 2C（矩形瓦片帧序列动画、按格相位与局部块缓存更新）
- **实现基线**：`rewrite/v2`（已合入矩形 `Grid2D / Tilemap`、`TileAsset` 静态资产、`SpriteAtlas` 分页缓存与 `TilemapCollider2D` 派生几何）
- **前置规格**：[tilemap-grid-and-rendering.md](tilemap-grid-and-rendering.md) · [tile-palette-scene-brush-ue.md](tile-palette-scene-brush-ue.md) · [tilemap-rule-tile.md](tilemap-rule-tile.md) · [sprite-atlas-pixel-perfect.md](sprite-atlas-pixel-perfect.md) · [sprite-canvas-animation.md](sprite-canvas-animation.md) · [testing-batches.md](../testing-batches.md)

---

## 1. 现状核对、模块边界与持久化隔离铁律

### 1.1 现有源码核对与接入点

| 模块与源码路径 | 已落地能力核对 | 本规格增量接入内容 |
| --- | --- | --- |
| `crates/me-asset/src/tile.rs`<br/>`crates/me-asset/src/sprite_atlas.rs` | `TileAsset`（`version = 1`，带 `#[serde(deny_unknown_fields)]`）持有基底 `(sprite_guid, sprite_slice_id, sprite_path)`、`tint` 与 `collision`；`TileAssetIndex` 扫描并解析项目内 `*.tile.ron`。 | 在 `TileAsset` 上以 `#[serde(default, skip_serializing_if = "Option::is_none")]` 新增可选 `animation: Option<TileAnimation>`（拆分子模块 `tile/animation.rs` 保持单文件 `<= 600` 行）；扩展 `sprite_dependencies` 与 `me-cli cook` 覆盖全部动画帧 `SpriteKey`。 |
| `crates/me-ecs/src/tilemap.rs` | 定义 `CHUNK_SIZE = 16`、欧氏正负分块换算 `CellCoord::split`（坐标域 `[-1048576, 1048575]`）及稀疏 `TileChunk` 格存储。 | **零数据结构破坏**：`Tilemap` 与 `TileChunk` 继续只保存逻辑瓦片引用 `(tile_guid, tile_path)`，动画切帧永不修改 `TileChunk` 或递增 `TileChunk::revision()`。 |
| `crates/me-scene/src/format.rs`<br/>`crates/me-scene/src/tilemap_physics.rs` | `SerializedTilemap` 持久化瓦片表与非空块；`TilemapPhysicsPlugin` 按 `TileAsset.collision` 生成合并矩形或闭合轮廓。 | **零场景 Schema 升版负担**：场景文件原样读写逻辑瓦片 GUID；物理碰撞与 2D 遮光轮廓仅消费 `TileAsset.collision`，动画切帧期保持 `0` 次重建。 |
| `crates/me-render/src/tile_assets.rs`<br/>`crates/me-render/src/tilemap/pass.rs` | `ReadyTile` 解析单个 `SpriteTexture` 与 `TileGpuBinding`；`TilemapCache` 按 `(scene, layer, coord, chunk.revision)` 缓存持久 `OrderedQuadBuffer` 并执行视锥剔除。 | `ReadyTile` 扩展解析基底精灵 + 动画帧表（含缺帧静态基底回退标记）；`CachedBlock` 增加 `has_animated_cells` 与 64 位 `anim_signature`，仅在可见块内至少 1 格发生实际切帧时局部重建该 `16×16` 块缓冲。 |
| `crates/me-editor` / `crates/me-player` | 提供 Tile Inspector、Tile Palette、Scene 画笔、`Play / Pause / Step / Stop` 与 `--frames N --headless-capture`。 | Tile Inspector 增加帧序列、循环与按格相位编辑（单事务撤销）；Scene 视口提供独立预览时钟开关；双端 Play 运行态共享 `Stage::FixedUpdate` 步进计数；新增 `--nographics --verify-animated-tiles <out>`。 |

All crates strictly obey `scripts/check-arch.py`: `me-asset` and `me-gpu` remain 100% free of `me-ecs / me-app` and `serde_json`, and every new or modified Rust source file stays `<= 600` lines.

### 1.2 作者数据与运行数据的持久化隔离边界

1. **作者数据唯一事实源（Authored Data）**：
   - `*.tile.ron` 持有基底静态精灵 `(sprite_guid, sprite_slice_id, sprite_path)`、`tint`、`collision` 以及可选的声明式 `animation: Option<TileAnimation>`。
   - `.mscene.ron` 与 `.mscene.bin` 的 `SerializedTilemap` **仅存储每格的逻辑 `TileAsset` 引用 `(tile_guid, tile_path)`**，与静态瓦片完全同构。
2. **运行时派生状态严禁落盘（Runtime Ephemeral State）**：
   - 会话累计固定子步数 `completed_fixed_steps: u64`、编辑器预览时钟、每格计算出的相位偏移 $\phi(x, y)$、当前命中帧下标 `frame_index`、块内帧摘要 `anim_signature` 以及图集页号／UV／GPU 槽位均属于纯运行时状态。
   - 动画播放或编辑器预览期间：**绝不改写 `Tilemap` 组件格数据、绝不递增 `TileChunk.revision`、绝不置位 `scene_dirty`、绝不向 `TransactionLog` 推入撤销项**。在任意播放刻度执行场景保存再重新打开，输出的 `SerializedTilemap` 与场景 `.meta` 侧车字节与播放前 100% 逐字节恒等。

---

## 2. `TileAsset` 帧动画数据结构、校验与旧资产兼容

### 2.1 `*.tile.ron` 字段扩展规范

保持 `TileAsset.version = 1` 与 `#[serde(deny_unknown_fields)]` 不变，在 `TileAsset` 结构体末尾增量添加可选字段 `animation`：

| 字段路径 | 类型 | 缺省值 | 职责与严格校验规则 |
| --- | --- | --- | --- |
| `version` | `u32` | `1` | 固定为 `1`；非 `1` 拒绝加载并报告 `unsupported Tile version`。 |
| `sprite_guid` | `AssetGuid` | 必填（非零） | **基底静态精灵源图 GUID**。同时承担：1) 旧静态瓦片本体；2) Tile Palette 缩略图标；3) 动画禁用或编辑态默认静态视图；4) **单帧子图失效时的缺帧静态回退源**。 |
| `sprite_slice_id` | `u32` | `0` | 基底静态精灵子图切片 ID（`0` 为整图，非 `0` 为 `SpriteSlice.id`）。 |
| `sprite_path` | `String` | `""` | 基底源图的项目内规范化相对路径提示（`assets/...`）。 |
| `tint` | `[f32; 4]` | `[1.0, 1.0, 1.0, 1.0]` | 线性 RGBA 乘色（每分量有限且位于 `[0.0, 1.0]`），统一作用于基底与全部动画帧。 |
| `collision` | `TileCollision` | `None` | `None` \| `SolidCell`。物理碰撞在整个动画生命周期内恒定取该声明值，不随帧切换改变。 |
| `animation` | `Option<TileAnimation>` | `None` | `None` 表示纯静态瓦片（序列化时经 `skip_serializing_if = "Option::is_none"` 省略该键，**保证全部既有静态 `*.tile.ron` 往返保存零字节差异**）。 |

#### `TileAnimation` 与 `TileAnimationFrame` 结构定义

| 字段 | 类型 | 缺省值 | 值域边界与非法值处理 |
| --- | --- | --- | --- |
| `enabled` | `bool` | `true` | 为 `false` 时保留已配置的帧序列供编辑器开关调试，运行时直接走基底静态回退。 |
| `ticks_per_second` | `u32` | `60` | 动画时间轴刻度率，合法范围 **`1..=240`**（对齐 `*.anim2d.ron`）。越界拒绝校验。 |
| `speed` | `f32` | `1.0` | 播放速率倍率，合法范围有限且位于 **`0.0..=16.0`**。`0.0` 表示冻结在初始刻度 `0`（仍应用按格初始相位 $\phi(x, y)$）；负数或 `NaN/Inf` 拒绝校验。 |
| `loop_mode` | `TileAnimationLoopMode` | `Loop` | `Loop`（首尾循环）\| `PingPong`（对称往返）\| `Once`（单次播放后停驻末帧）。 |
| `phase_mode` | `TilePhaseMode` | `Synchronized` | `Synchronized` \| `SpatialLinear { step_ticks_x: i32, step_ticks_y: i32 }`（每参数限 `[-65536, 65536]`）\| `CellHash { seed: u32 }`。 |
| `frames` | `Vec<TileAnimationFrame>` | 必填非空 | 当 `animation` 为 `Some` 时，帧数上限 **`1..=64`**（空数组 `[]` 拒绝资产校验；Inspector 点击“启用帧动画”时自动填入 `1` 帧继承基底切片、`duration_ticks = 15` 的初始项）。 |
| `frames[k].sprite_guid` | `Option<AssetGuid>` | `None` | **`None` 时自动继承外层 `TileAsset.sprite_guid` 与 `TileAsset.sprite_path`**（同张 Tile Sheet 多切片序列帧无需重复书写 GUID）；`Some(guid)` 时须非零，允许跨源图组帧。 |
| `frames[k].sprite_path` | `String` | `""` | 当 `frames[k].sprite_guid` 为 `Some` 时的相对路径提示；为 `None` 时必须为空串或与外层一致。 |
| `frames[k].sprite_slice_id` | `u32` | `0` | 第 `k` 帧采样的稳定子图 ID（`0` 表示整图）。 |
| `frames[k].duration_ticks` | `u32` | `15` | 第 `k` 帧持续的整数刻度数，合法范围 **`1..=(ticks_per_second * 3600)`**，且全序列总刻度 $D = \sum d_k \le u32::MAX / 2$（防 `PingPong` $2D$ 溢出）。`0` 刻度帧拒绝校验。 |

```ron
// 示例：跨块水波斜向相位循环瓦片 assets/tilemap-animated-tiles/Tiles/WaveLoop.tile.ron
(
    version: 1,
    sprite_guid: ((172, 34, 91, 16, 13, 19, 72, 125, 159, 116, 13, 153, 196, 55, 2, 1)),
    sprite_path: "assets/tilemap-animated-tiles/Textures/AnimSwatches.png",
    sprite_slice_id: 1,
    tint: (1.0, 1.0, 1.0, 1.0),
    collision: None,
    animation: Some((
        enabled: true,
        ticks_per_second: 60,
        speed: 1.0,
        loop_mode: Loop,
        phase_mode: SpatialLinear(step_ticks_x: 5, step_ticks_y: 10),
        frames: [
            (sprite_slice_id: 1, duration_ticks: 10),
            (sprite_slice_id: 2, duration_ticks: 10),
            (sprite_slice_id: 3, duration_ticks: 10),
            (sprite_slice_id: 4, duration_ticks: 10),
        ],
    )),
)
```

### 2.2 依赖收集与 `me-cli cook` 契约

- `TileAsset::sprite_dependencies()` 按确定性顺序产出基底 `(sprite_guid, sprite_slice_id)` 以及 `animation`（无论 `enabled` 真假）中全部帧解析后的有效 `SpriteKey`，按 `(guid, slice_id)` 去重。
- `me-cli cook` 校验所有被工程内 `TileAsset` 引用的源图与侧车：若基底精灵失效则 `cook` 返回非零；若某动画帧子图缺失则输出明确资产告警并记录该瓦片存在退化帧。

---

## 3. 确定性时间采样、循环与正负坐标按格相位规则

### 3.1 固定步时钟与双端生命周期契约

1. **防漂移整数子步时钟**：
   - Editor `Play` 模式与独立 `me-player` 共享 `Stage::FixedUpdate` 完成的固定子步计数器 `TileAnimationClock { completed_steps: u64, fixed_dt: f64 }`（会话 `fixed_dt` 默认精确为 `1.0 / 60.0` 秒）。
   - 对任一启用动画的 `TileAsset`，由已完成总步数一次性乘算当前全局整数刻度 $t \in \mathbb{Z}_{\ge 0}$（严禁每帧累加 `f32` 增量造成长时漂移）：
     $$t_{\text{raw}} = \text{completed\_steps} \times \text{fixed\_dt} \times \text{f64}(\text{speed}) \times \text{f64}(\text{ticks\_per\_second})$$
     $$t = \begin{cases} \text{round}(t_{\text{raw}}) & \text{若 } |t_{\text{raw}} - \text{round}(t_{\text{raw}})| \le 10^{-8} \\ \lfloor t_{\text{raw}} \rfloor & \text{其它情况} \end{cases}$$
   - 在标准 `fixed_dt = 1/60 s`、`ticks_per_second = 60`、`speed = 1.0` 下，完成 $N$ 个固定步后恒有 **$t == N$**（零舍入误差）。
2. **双端各模式行为矩阵**：
   - **Editor 默认编辑态（Scene 动画预览关闭，默认态）**：不推进动画时钟，所有动画瓦片执行**静态回退**（固定渲染 `TileAsset` 基底静态精灵，稳态 `uploaded_chunks == 0`，避免刷图对位时画面闪烁干扰）。
   - **Editor Scene 动画预览开启态**：使用仅属于编辑器的隔离预览步数计数器（按真实帧间隔折算固定步），不触碰运行态时钟，不修改场景脏标；切换场景或进入 `Play` 时自动挂起预览。
   - **Editor `Play / Pause / Step / Stop`**：
     - 进入 `Play`：挂起 Scene 预览，`completed_steps` 归 `0`，首帧渲染刻度 `t = 0` 初态；
     - `Pause`（或 Frame Debugger 冻结）：保持当前 `completed_steps` 不变，多次 `tick_edit_only` 画面恒定且 `uploaded_chunks == 0`；
     - `Step` 单步：`completed_steps += 1`，精确推进 `1` 个 `fixed_dt`；
     - `Stop`：销毁运行态时钟与块帧签名缓存，恢复作者快照、挂起的预览状态、`scene_dirty` 与撤销栈。
   - **独立 `me-player`**：启动时 `completed_steps = 0`；`--frames 0` 捕获 `0` 子步初态（`t = 0`），`--frames N`（$N \ge 1$）精确执行 $N$ 次固定步后捕获第 $N$ 步画面。

### 3.2 按格相位（Per-Cell Phase）与三循环模式闭式公式

设 `frames` 长度为 $N \ge 1$，时长前缀和数组为 $S_0 = 0,\; S_{k+1} = S_k + d_k$（$k = 0 \dots N-1$），单趟总刻度为 $D = S_N \ge 1$。记模式有效周期 $P$：对 `Loop` 与 `Once` 取 $P = D$，对 `PingPong` 取 $P = 2D$（均转为 `i64` 计算）。

#### 1. 正负全坐标域无断层相位函数 $\phi(x, y) \in [0, P)$

对任意合法格坐标 $(x, y) \in [-1048576, 1048575]^2$（含负块如 `(-2, -1)` 与跨零点接缝 `(-1, -1) -> (0, -1)`）：

- **`Synchronized`（全场同步）**：
  $$\phi(x, y) = 0$$
- **`SpatialLinear { step_ticks_x, step_ticks_y }`（跨块连续空间线性波）**：
  采用 64 位有符号乘法与**欧氏非负取模 `rem_euclid`**（严禁使用 C/Rust `%` 负余数算子导致负坐标在 `x = 0` 处镜像翻折）：
  $$L(x, y) = \text{i64}(x) \times \text{i64}(\text{step\_ticks\_x}) + \text{i64}(y) \times \text{i64}(\text{step\_ticks\_y})$$
  $$\phi(x, y) = L(x, y).\text{rem\_euclid}(P) \in [0, P)$$
- **`CellHash { seed }`（跨平台确定性按格伪随机错相）**：
  采用零浮点、跨架构比特一致的 64 位 `SplitMix64` 纯整数混合函数：
  ```rust
  pub const fn cell_hash_phase(seed: u32, x: i32, y: i32, period: u64) -> i64 {
      if period <= 1 { return 0; }
      let ux = (x as u32) as u64;
      let uy = (y as u32) as u64;
      let s = (seed as u64).wrapping_mul(0xD6E8_FEB8_6659_FD93);
      let mut z = ((ux << 32) | uy) ^ s;
      z = z.wrapping_add(0x9E37_79B9_7F4A_7C15);
      z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
      z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
      z = z ^ (z >> 31);
      (z % period) as i64
  }
  ```

#### 2. 三种循环模式的序列内局部刻度映射 $u \in [0, D)$ 与帧定位

- **`Loop`（首尾循环，周期 $P = D$）**：
  $$u = \bigl(t + \phi(x, y)\bigr).\text{rem\_euclid}(D)$$
- **`PingPong`（等权对称往返，周期 $P = 2D$）**：
  当 $N == 1$ 时恒取帧 `0`；当 $N \ge 2$ 时，令 $w = \bigl(t + \phi(x, y)\bigr).\text{rem\_euclid}(2D) \in [0, 2D)$：
  $$u = \begin{cases} w & \text{若 } 0 \le w < D \quad\text{（正向遍历 } 0 \to N-1\text{）} \\ 2D - 1 - w & \text{若 } D \le w < 2D \quad\text{（反向镜像 } N-1 \to 0\text{）} \end{cases}$$
  > 该对称定义保证每一帧 $k$ 在前半程正向精确持续 $d_k$ 个刻度，在后半程反向同样精确持续 $d_k$ 个刻度，不等长帧序列无任何跳帧或边界卡顿。
- **`Once`（单次播放停驻末帧，延迟相位基准 $P = D$）**：
  令按格错峰启动后的局部进度为 $\tau = t - \phi(x, y)$：
  - 若 $\tau \le 0$：尚未到达该格启动相位，取首帧刻度 $u = 0$（帧 `0`）；
  - 若 $0 < \tau < D$：取 $u = \tau$；
  - 若 $\tau \ge D$：**永久钳制在末帧 `N - 1`**（$u = D - 1$），此后不再发生帧切换。
- **离散帧二分查找**：在前缀和表 $S_0 \dots S_N$ 中查找唯一满足 $S_k \le u < S_{k+1}$ 的下标 $k \in \{0, \dots, N-1\}$，输出第 $k$ 帧绑定的有效采样描述。

---

## 4. 分块局部更新管线、性能预算与碰撞稳定契约

### 4.1 `16×16` 分块局部更新与性能预算（Chunk Performance Budget）

在 `crates/me-render/src/tilemap/pass.rs` 的 `TilemapCache::prepare` 中，严禁因场景含动画瓦片而每帧全表重建块缓冲，必须严格执行以下三级短路预算：

1. **第 1 级 — 视锥剔除先于动画采样（屏外块零开销）**：
   - 先用既有 `grid.world_rect_corners(min, max)` 与 `intersects_clip(view_proj, bounds)` 执行块级视锥剔除。
   - **预算硬指标**：所有被剔除的屏外块（即使内部铺满动画瓦片）在本帧执行 **`0` 次按格相位计算、`0` 次顶点构建、`0` 次 GPU 缓冲上传**（计入 `culled_chunks`）。当相机平移使该块重新进入视口时，因采样函数关于全局步数 $t$ 完全无状态，进入视口当帧一步直接算出准确当前帧，无需后台追赶积分。
2. **第 2 级 — 纯静态块零复核短路（静态块零上传）**：
   - `CachedBlock` 在解析本块 `chunk.references` 时计算布尔标志 `has_animated_cells`（仅当块内存在至少 1 个 `ReadyTile` 满足 `animation.is_some_and(|a| a.enabled && a.speed > 0.0 && a.frames.len() > 1)` 且当前视口开启运行或预览时钟时为 `true`）。
   - **预算硬指标**：凡 `has_animated_cells == false` 的纯静态块（含全部旧静态瓦片块、单帧动画块、`enabled=false` 块及编辑态未开预览的全部块），在初始上传后只要 `chunk.revision`、网格变换、层颜色与图集绑定代际未变，后续每帧 **`uploaded_chunks` 贡献恒为 `0`**。
3. **第 3 级 — 可见动画块的帧签名门控（非切帧刻度零上传）**：
   - 通过视锥测试后为可见动画块选帧，按通常的局部索引顺序比较各格有效采样签名，包含回退后实际使用的切片、UV、纹理绑定及其代际。按格帧下标可供 UI 和快速比较。用哈希时仍须在等值判断中消除碰撞风险，例如复用 `CachedBlock` 的 `same_geometry` 逐项核对。
   - 有效签名不变时复用既有 `OrderedQuadBuffer`。同一切片重复配置，或从有效基底切至同一基底回退时，帧号和诊断可变，上传增量仍为零。
   - 有效签名或既有网格、作者块修订、层颜色等几何输入变化时，只重建受影响的可见块。当前每实例 `128 B`，每块每个实例流上限 `256 × 128 B = 32 KiB`。`uploaded_chunks` 按实际重建并上传的 `(layer, chunk_x, chunk_y)` 去重计一次，另记实际上传字节数供预算核验。

### 4.2 图集重烘焙、静态回退与缺帧回退（Missing-Frame Fallback）五态矩阵

| 资产或缓存状态 | Editor 表现与诊断 | 独立 `me-player` 表现与退出码 |
| --- | --- | --- |
| **1. 静态瓦片（`animation: None`）、`enabled: false`、`speed == 0.0` 或编辑态关闭预览** | **静态回退**：渲染 `TileAsset` 基底静态精灵 `(sprite_guid, sprite_slice_id)`，零告警，稳态 `uploaded_chunks == 0`。 | 渲染基底静态精灵，零告警，退出码 `0`。 |
| **2. `SpriteAtlas` 重烘焙（如 `padding_px` `2 -> 8` 或页迁移）** | 在帧边界原子更新 `ReadyTile` 内基底及各帧的 `SpriteTexture` 与 `TileGpuBinding.generation`，触发关联块一次重传，动画刻度与相位不中断，`.tile.ron` 与场景文件零修改。 | 图集烘焙前后各刻度输出像素逐点一致（非边缘容差 `<= ±1`），退出码 `0`。 |
| **3. 图集页 `.mcook` 缺失／过期，但源 PNG 与切片完好（`missing-page`）** | 受影响的基底或动画帧自动回退至源 PNG 对应切片采样（`SpriteSampling::SourceFallback`），按图集去重报告 `1` 次回退提示，动画正常播放。 | 无缝回退源图采样，动画画面正常，退出码 `0`。 |
| **4. 缺帧回退（`missing-frame`：`TileAsset` 及基底静态精灵完好，但 `frames[k]` 引用的子图切片已删除或附加帧源图缺失）** | **缺帧静态基底回退**：`ReadyTile` 保持可用；当某格在当前刻度采样到正常帧 $j \ne k$ 时照常显示第 $j$ 帧；**当采样落入损坏帧 $k$ 时，自动回退显示该 `TileAsset` 已验证有效的基底静态精灵**（绝不整层变洋红或崩溃！），并按 `(tile_guid, k)` 去重输出 `1` 条 `TileAnimationFrameFallback` 告警。 | 与 Editor 遵循同一缺帧静态基底回退规则（损坏帧 $k$ 期间稳定显示基底静态精灵、其余帧正常播放），向日志输出单次去重 `TileAnimationFrameFallback` 告警，正常出图且退出码 `0`。 |
| **5. `TileAsset` 丢失／RON 损坏／GUID 冲突，或基底静态精灵自身失效（`missing-tile` / `missing-base-slice`）** | 完全沿用 [tilemap-grid-and-rendering.md](tilemap-grid-and-rendering.md) §2：保留格占用供擦除／撤销，整格显示实色**洋红 `#FF00FF` 占位块**，输出单次去重错误。 | 启动 `TileAssets::preflight` 拦截所有被占用瓦片的基底有效性（含隐藏层与屏外块），输出瓦片 GUID、原因与首个格坐标，**不生成 PNG 并以非零退出码终止**。 |

### 4.3 物理碰撞与 2D 阴影轮廓绝对稳定契约

1. `TilemapPhysicsPlugin`（`crates/me-scene/src/tilemap_physics.rs`）与 2D 硬阴影轮廓（`SolidCellOutlines2D`）仅依赖两项输入：每块逻辑格占用修订号 `TileChunk.revision` 与 `TileAsset.collision`（`None | SolidCell`）。
2. 动画瓦片在帧序列切换、按格错相或触发缺帧回退期间，既不改变格逻辑 GUID 也不递增 `TileChunk.revision`；因此 **`MergedRects` 与 `OutlinePolylines` 在播放全程执行 `0` 次几何重算、`0` 次 Rapier 碰撞体增删、`0` 次休眠刚体异常唤醒、`0` 次伪 `CollisionEnter2D / TriggerEnter2D` 抖动**。只有画笔增删格、修改 `Grid2D` 变换或在 Inspector 修改 `TileAsset.collision` 时才触发物理块更新。

---

## 5. 原创正负跨块夹具、逐步真值表与双端无窗口验收

### 5.1 原创固定夹具（`assets/tilemap-animated-tiles/`）

全部资产文件均配对固定 GUID 的同名 `.meta` 侧车并通过 `npm run check:asset-meta`。场景沿用 [tilemap-grid-and-rendering.md](tilemap-grid-and-rendering.md) §6.1 整数像素相机标定：`Grid2D { layout: Rectangular, cell_size: (1.0, 1.0) }` 单位变换，正交相机 `(0, 0, 10)` 朝 `-Z`，`orthographic_size = 11.25`，纯黑清屏 `#000000`，离屏尺寸 **`320 × 180`**，每格精确占 **`8 × 8` 像素**，格 `(x, y)` 像素中心恒为 **`(164 + 8*x, 86 - 8*y)`**（可视世界范围 `X ∈ [-20, +20], Y ∈ [-11.25, +11.25]`）。

1. **纹理与图集**：
   - `Textures/AnimSwatches.png`（`40 × 8` RGBA8，`Nearest`，`PPU = 8`，`Multiple` 模式共 5 个 `8 × 8` 不透明纯色切片，避开故障洋红 `#FF00FF`）：
     - `slice_id = 1`：纯红 `#FF0000` `(255, 0, 0)`；
     - `slice_id = 2`：纯绿 `#00FF00` `(0, 255, 0)`；
     - `slice_id = 3`：纯蓝 `#0000FF` `(0, 0, 255)`；
     - `slice_id = 4`：纯黄 `#FFFF00` `(255, 255, 0)`；
     - `slice_id = 5`：纯青 `#00FFFF` `(0, 255, 255)`；
   - `Atlases/AnimTiles.spriteatlas.ron`：`max_page_size: 2048, padding_px: 2`，收录 `Textures/AnimSwatches.png`。
2. **六枚瓦片资产（均设 `ticks_per_second: 60, speed: 1.0`）**：
   - `Tiles/WaveLoop.tile.ron`：基底 `slice_id = 1`（红），`collision: None`，`Loop`，`SpatialLinear(step_ticks_x: 5, step_ticks_y: 10)`，等长 4 帧 `[ID 1: 10t, ID 2: 10t, ID 3: 10t, ID 4: 10t]`（总周期 $D = 40$）；
   - `Tiles/SparkHash.tile.ron`：基底 `slice_id = 1`（红），`collision: None`，`Loop`，`CellHash(seed: 0x2026_A11E)`，等长 4 帧 `[ID 1: 10t, ID 2: 10t, ID 3: 10t, ID 4: 10t]`（$D = 40$）；
   - `Tiles/GateOnce.tile.ron`：基底 `slice_id = 1`（红），`collision: None`，`Once`，`Synchronized`，3 帧 `[ID 1: 10t, ID 2: 10t, ID 3: 10t]`（$D = 30$）；
   - `Tiles/BeaconPingPong.tile.ron`：基底 `slice_id = 1`（红），`collision: None`，`PingPong`，`Synchronized`，不等长 3 帧 `[ID 1: 10t, ID 2: 15t, ID 3: 5t]`（$D = 30$，往返周期 $2D = 60$）；
   - `Tiles/LegacyStone.tile.ron`：**旧格式纯静态瓦片**（`version: 1`，无 `animation` 键，`sprite_slice_id: 5` 纯青 `#00FFFF`，`collision: SolidCell`）；
   - `Tiles/ConveyorSolid.tile.ron`：**带实心碰撞的动画瓦片**（基底 `slice_id = 1` 红，`collision: SolidCell`，`Loop`，`Synchronized`，2 帧 `[ID 1: 10t, ID 2: 10t]`）。
3. **主场景 `scenes/Main.mscene.ron` 分块布局**：
   - **子层 1 `AnimLayer`（共 9 个非空块：8 个视口内可见块 + 1 个屏外剔除块）**：
     - **跨 4 个正负块接缝行（`y = -1`）**：铺放 6 格 `WaveLoop.tile.ron`：
       `(-17, -1)`［块 `(-2, -1)` 槽 `255`，中心 `(28, 94)`，$\phi = (-95).\text{rem\_euclid}(40) = 25$］、
       `(-16, -1)`［块 `(-1, -1)` 槽 `240`，中心 `(36, 94)`，$\phi = (-90).\text{rem\_euclid}(40) = 30$］、
       `(-1, -1)`［块 `(-1, -1)` 槽 `255`，中心 `(156, 94)`，$\phi = (-15).\text{rem\_euclid}(40) = 25$］、
       `(0, -1)`［块 `(0, -1)` 槽 `240`，中心 `(164, 94)`，$\phi = (-10).\text{rem\_euclid}(40) = 30$］、
       `(15, -1)`［块 `(0, -1)` 槽 `255`，中心 `(284, 94)`，$\phi = 65.\text{rem\_euclid}(40) = 25$］、
       `(16, -1)`［块 `(1, -1)` 槽 `240`，中心 `(292, 94)`，$\phi = 70.\text{rem\_euclid}(40) = 30$］；
     - **块 `(-2, 0)`（哈希错相隔离块）**：`(-18, 4)`（中心 `(20, 54)`，`SplitMix64` $\phi = 34$）与 `(-17, 4)`（中心 `(28, 54)`，$\phi = 0$）放置 `SparkHash.tile.ron`；
     - **块 `(-1, 0)`（`Once` 终态停驻隔离块）**：`(-4, 2)`（中心 `(132, 70)`，$\phi = 0$）放置 `GateOnce.tile.ron`；
     - **块 `(0, 0)`（`PingPong` 不等长往返隔离块）**：`(0, 2)`（中心 `(164, 70)`，$\phi = 0$）放置 `BeaconPingPong.tile.ron`；
     - **块 `(1, 0)`（纯静态瓦片隔离块）**：`(18, 2)`（中心 `(308, 70)`）放置 `LegacyStone.tile.ron`；
     - **块 `(20, 0)`（屏外视锥剔除动画块）**：`(320, 0)` 放置 `WaveLoop.tile.ron`。
   - **子层 2 `ConveyorLayer`（跨块碰撞稳定测试层，挂载 `TilemapCollider2D(MergedRects)`）**：
     - 在 `(-2, -6), (-1, -6), (0, -6), (1, -6)`（横跨负块 `(-1, -1)` 与正块 `(0, -1)` 接缝）铺设 4 格 `ConveyorSolid.tile.ron`（台面顶边世界 `Y = -5.0`）；
     - 上方 `(0.0, -4.6)` 放置 `CrateBox`（`RigidBody2D::Dynamic`，`Collider2D::Cuboid { half_extents: [0.4, 0.4] }`，`restitution: 0.0`），底面恰好贴合跨块动画台面。

### 5.2 逐步帧、相位、像素颜色与 `AnimLayer` 局部上传统计真值表

下表列出在 `fixed_dt = 1/60 s` 下双端连续推进 `F0..F60` 的精确真值（简记：`红=#FF0000[ID1]`, `绿=#00FF00[ID2]`, `蓝=#0000FF[ID3]`, `黄=#FFFF00[ID4]`, `青=#00FFFF[ID5]`；`AnimLayer` 恒有 `visible_chunks == 8, culled_chunks == 1`）：

| 步号 (`t`) | `WaveLoop` $\phi=25$<br/>`(-17,-1) (-1,-1) (15,-1)` | `WaveLoop` $\phi=30$<br/>`(-16,-1) (0,-1) (16,-1)` | `SparkHash`<br/>`(-18,4)[φ=34]` / `(-17,4)[φ=0]` | `GateOnce`<br/>`(-4,2)` | `BeaconPingPong`<br/>`(0,2)` | `LegacyStone`<br/>`(18,2)` | `AnimLayer` 当步 `uploaded_chunks` 与重传块集合 |
| --- | --- | --- | --- | --- | --- | --- | --- |
| **`F00`** (`0`) | $u=25 \to$ **蓝** | $u=30 \to$ **黄** | $u=34$ **黄** / $u=0$ **红** | $u=0$ **红** | $w=0,u=0$ **红** | **青** | **`8`**（首次上传全部 8 个可见块；屏外 `(20,0)` 为 `0`） |
| **`F01..F04`** | $u=26..29$ **蓝** | $u=31..34$ **黄** | **黄** / **红** | **红** | **红** | **青** | **`0`**（非切帧刻度零上传！） |
| **`F05`** (`5`) | $u=30 \to$ **黄** | $u=35$ **黄** | $u=39$ **黄** / $u=5$ **红** | $u=5$ **红** | $u=5$ **红** | **青** | **`3`**（仅含 $\phi=25$ 的 `(-2,-1),(-1,-1),(0,-1)`；纯 $\phi=30$ 的 `(1,-1)` 保持 `0`！） |
| **`F06`** (`6`) | $u=31$ **黄** | $u=36$ **黄** | $u=0 \to$ **红** / $u=6$ **红** | $u=6$ **红** | $u=6$ **红** | **青** | **`1`**（仅 `(-2,0)`） |
| **`F07..F09`** | **黄** | **黄** | **红** / **红** | **红** | **红** | **青** | **`0`** |
| **`F10`** (`10`) | $u=35$ **黄** | $u=0 \to$ **红** | $u=4$ **红** / $u=10 \to$ **绿** | $u=10 \to$ **绿** | $u=10 \to$ **绿** | **青** | **`6`**（`(-1,-1),(0,-1),(1,-1),(-2,0),(-1,0),(0,0)`；静态块 `(1,0)` 恒为 `0`！） |
| **`F15`** (`15`) | $u=0 \to$ **红** | $u=5$ **红** | $u=9$ **红** / $u=15$ **绿** | $u=15$ **绿** | $u=15$ **绿** | **青** | **`3`**（`(-2,-1),(-1,-1),(0,-1)`） |
| **`F20`** (`20`) | $u=5$ **红** | $u=10 \to$ **绿** | $u=14$ **绿** / $u=20 \to$ **蓝** | $u=20 \to$ **蓝** | $u=20$ **绿** | **青** | **`5`**（`(-1,-1),(0,-1),(1,-1),(-2,0),(-1,0)`——`GateOnce` 末次上传！） |
| **`F21..F24`** | **红** | **绿** | **绿** / **蓝** | **蓝**（停驻） | **绿** | **青** | **`0`** |
| **`F25`** (`25`) | $u=10 \to$ **绿** | $u=15$ **绿** | $u=19$ **绿** / $u=25$ **蓝** | **蓝**（停驻） | $w=25,u=25 \to$ **蓝** | **青** | **`4`**（`(-2,-1),(-1,-1),(0,-1),(0,0)`） |
| **`F30`** (`30`) | $u=15$ **绿** | $u=20 \to$ **蓝** | $u=24$ **蓝** / $u=30 \to$ **黄** | $\tau=30$ **蓝** | $w=30,u=29$ **蓝** | **青** | **`4`**（`(-1,-1),(0,-1),(1,-1),(-2,0)`；`GateOnce` `(-1,0)` 与折返顶 `(0,0)` 均为 `0`！） |
| **`F35`** (`35`) | $u=20 \to$ **蓝** | $u=25$ **蓝** | $u=29$ **蓝** / $u=35$ **黄** | **蓝** | $w=35,u=24 \to$ **绿** | **青** | **`4`**（`(-2,-1),(-1,-1),(0,-1),(0,0)`） |
| **`F40`** (`40`) | $u=25$ **蓝** | $u=30 \to$ **黄** | $u=34$ **黄** / $u=0 \to$ **红** | **蓝** | $w=40,u=19$ **绿** | **青** | **`4`**（`(-1,-1),(0,-1),(1,-1),(-2,0)`——`WaveLoop` 与 `SparkHash` 精确回绕至 `F00`！） |
| **`F50`** (`50`) | $u=35$ **黄** | $u=0 \to$ **红** | $u=4$ **红** / $u=10 \to$ **绿** | **蓝** | $w=50,u=9 \to$ **红** | **青** | **`5`**（`(-1,-1),(0,-1),(1,-1),(-2,0),(0,0)`） |
| **`F59`** (`59`) | $u=4$ **红** | $u=9$ **红** | $u=13$ **绿** / $u=19$ **绿** | **蓝** | $w=59,u=0$ **红** | **青** | **`0`** |
| **`F60`** (`60`) | $u=5$ **红** | $u=10 \to$ **绿** | $u=14$ **绿** / $u=20 \to$ **蓝** | **蓝** | $w=0,u=0$ **红** | **青** | **`4`**（`(-1,-1),(0,-1),(1,-1),(-2,0)`——`BeaconPingPong` 完成 60 步完整对称周期！） |

### 5.3 双端后台验收断言与一键复现命令

实现候选通过 `me-editor --nographics --verify-animated-tiles <out>` 与 `me-player --frames N --headless-capture` 逐项验证以下 6 组闭环（全部临时产物仅写入 `tmp/docs-artifacts/testing-batches/tilemap-animated-tiles/`）：

1. **编辑态静态回退与旧静态瓦片零回归**：打开 `Main.mscene.ron`（默认未开 Scene 动画预览），核对 6 格 `WaveLoop`、`SparkHash`、`GateOnce`、`BeaconPingPong` 全部渲染为基底纯红 `#FF0000`，`LegacyStone` 为纯青 `#00FFFF`，连续两帧 `uploaded_chunks == 0`；重跑 `assets/tilemap-grid/` 旧场景 100% 通过。
2. **跨正负块播放、`Play -> Pause -> Step -> Stop` 与局部上传预算**：进入 `Play` 逐帧推进至 `F60`，逐点核对 5.2 节全部像素 RGB 与每步精确 `uploaded_chunks`（断言 `F01..F04`、`F07..F09`、`F21..F24`、`F59` 总上传块为 `0`，纯静态块 `(1, 0)` 在 `F01..F60` 累计上传 `0` 次，屏外块 `(20, 0)` 全程剔除）；测试 `Pause` 连续刷新 3 次画面不变、`Step` 精确前进 1 步、`Stop` 后完整恢复编辑态静态基底与干净 `scene_dirty == false`。
3. **跨块画笔涂刷、单事务 `Undo / Redo` 与保存重开字节恒等**：在编辑态跨块拖刷动画瓦片再执行 `Undo / Redo`；在经历一次完整 `Play -> F30 -> Stop` 后保存副本并重新加载，断言 `SerializedTilemap` 与场景侧车字节和初始文件 100% 一致，仅存逻辑瓦片 GUID。
4. **碰撞稳定性断言**：在 `Play` 模式下连续运行 `F00..F60`（`ConveyorLayer` 经历 `F10..F60` 共 6 次红／绿切帧），断言静置于跨块接缝 `(0.0, -4.6)` 的 `CrateBox` 世界 `Y` 坐标全程满足 `|y - (-4.6)| <= 0.005`、`TilemapPhysicsPlugin` 派生碰撞块重建次数在 `F01..F60` 恒为 **`0`**，且初始接触稳定后额外 `CollisionEnter2D / Exit2D` 事件数为 **`0`**。
5. **图集烘焙、重烘焙（`padding_px` `2 -> 8`）与缺页源图回退**：对比散图抓图、`me-cli cook` 图集命中抓图、修改 `AnimTiles.spriteatlas.ron` `padding_px: 8` 重烘焙后抓图，以及删除图集 `.mcook` 页触发 `SourceFallback` 抓图，在 `F00, F10, F25, F30` 四个检查点的双端像素 RGBA 差 `<= ±1`。
6. **缺帧静态基底回退（`missing-frame`）与缺失基底预检对比**：
   - 隔离副本 `missing-frame/project`：从 `AnimSwatches.png.meta` 中删除 `slice_id = 3`（纯蓝），保留基底 `slice_id = 1`（纯红）与 `2, 4, 5`。在 Editor 与 Player 捕获 `F00`、`F05`、`F25`、`F30`：断言在 `F00` 原应显示蓝色的 `(-17,-1), (-1,-1), (15,-1)` **精确回退显示基底纯红 `#FF0000`**（而同层 `(-16,-1), (0,-1), (16,-1)` 正常显示纯黄 `#FFFF00`！），到 `F05` 时 6 格全部正常切换为纯黄 `#FFFF00`，`GateOnce` 在 `F20..F30` 回退显示纯红 `#FF0000`，日志仅输出去重后的 `TileAnimationFrameFallback` 告警且进程退出 `0`；
   - 隔离副本 `missing-base/project`：删除基底 `slice_id = 1`，验证 Editor 整格显示洋红 `#FF00FF`、`me-player` 启动预检非零退出且不产出残损 PNG。

```powershell
$ErrorActionPreference = 'Stop'
$proof = Join-Path 'tmp/docs-artifacts/testing-batches/tilemap-animated-tiles' ([guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Force -Path $proof | Out-Null

python scripts/check-arch.py
if ($LASTEXITCODE -ne 0) { throw "check-arch.py failed ($LASTEXITCODE)" }

npm run check:asset-meta
if ($LASTEXITCODE -ne 0) { throw "check:asset-meta failed ($LASTEXITCODE)" }

cargo test --locked -p me-asset -p me-ecs -p me-scene -p me-render -p me-editor -p me-player
if ($LASTEXITCODE -ne 0) { throw "unit tests failed ($LASTEXITCODE)" }

cargo build --locked --release -p me-cli -p me-editor -p me-player
if ($LASTEXITCODE -ne 0) { throw "release build failed ($LASTEXITCODE)" }

$cli = '.\target\release\me-cli.exe'
$editor = '.\target\release\me-editor.exe'
$player = '.\target\release\me-player.exe'
Get-FileHash -Algorithm SHA256 $cli, $editor, $player | Tee-Object -FilePath "$proof/hashes.txt"

& $editor --nographics --verify-animated-tiles "$proof/editor" 2>&1 | Tee-Object -FilePath "$proof/editor-verify.log"
if ($LASTEXITCODE -ne 0) { throw "me-editor --verify-animated-tiles failed ($LASTEXITCODE)" }

$project = "$proof/editor/project"
$scene = 'assets/tilemap-animated-tiles/scenes/Main.mscene.ron'

# 单帧进程只补冷启动像素对照。连续上传以 §5.4 报告为准。
foreach ($f in @(0, 5, 10, 20, 25, 30, 40, 60)) {
    & $player --project $project --scene $scene --frames $f --width 320 --height 180 `
        --headless-capture "$proof/source-f$f.png" 2>&1 | Tee-Object -FilePath "$proof/source-f$f.log"
    if ($LASTEXITCODE -ne 0) { throw "player source capture F$f failed ($LASTEXITCODE)" }
}

& $cli cook $project 2>&1 | Tee-Object -FilePath "$proof/cook.log"
if ($LASTEXITCODE -ne 0) { throw "me-cli cook failed ($LASTEXITCODE)" }

foreach ($f in @(0, 5, 10, 25, 30)) {
    & $player --project $project --scene $scene --frames $f --width 320 --height 180 `
        --headless-capture "$proof/atlas-f$f.png" 2>&1 | Tee-Object -FilePath "$proof/atlas-f$f.log"
    if ($LASTEXITCODE -ne 0) { throw "player atlas capture F$f failed ($LASTEXITCODE)" }
}

& $player --project "$proof/editor/missing-frame/project" --scene $scene --frames 0 --width 320 --height 180 `
    --headless-capture "$proof/missing-frame-f0.png" 2>&1 | Tee-Object -FilePath "$proof/missing-frame-f0.log"
if ($LASTEXITCODE -ne 0) { throw "player missing-frame fallback F0 failed ($LASTEXITCODE)" }

& $player --project "$proof/editor/missing-base/project" --scene $scene --frames 0 --width 320 --height 180 `
    --headless-capture "$proof/expect-fail.png" 2>&1 | Tee-Object -FilePath "$proof/missing-base.log"
if ($LASTEXITCODE -eq 0 -or (Test-Path -LiteralPath "$proof/expect-fail.png")) {
    throw "Expected player preflight failure when base static sprite is invalid"
}
```

### 5.4 当前接线与固定候选判据（`task_2f7bd767`）

核验点为 `rewrite/v2@746624d`。下列提交均可读且尚未进入 HEAD，按差异迁移，保留当前 Tilemap、RuleTile、图集以及静态资产行为。

| 范围 | 复用与集成差额 |
| --- | --- |
| 共享资产、时钟与局部上传 | 先复用 `8ee8902` 的 TileAsset 动画模型、采样和 Cook 依赖。接入 `crates/me-render/src/tile_assets.rs` 的解析、`tilemap/pass.rs` 的视锥与持久块缓存，以及双端固定步。图集页失效沿用原 Sprite 回源。碰撞与阴影继续读逻辑格和物理输入，动画时钟、帧表和图集代际均不进入其失效键。 |
| Inspector、Palette 与画笔 | `5d2695d` 和 `bd5cc0d` 同以 `8ee8902` 为父。分别移植帧表和 Palette／Scene 预览，合并资产选择、输入、视口与 Play／Stop 共用文件时保留两条入口。按 UE §6 验证预览、刷图、拾取逻辑 GUID、双轨撤销和窄栏。 |
| 夹具与双端测量 | 复用 `77419ec` 的九对夹具资产、`scripts/verify-animated-tiles.py` 和 Editor 验收驱动。历史 Player 路径只在 `--frames N` 末尾渲染一次，所得上传计数属于冷缓存。保留该入口，在 Player 增加验收专用 `--animated-tiles-report <out>`，在单进程复用设备、视口与缓存，按 F00→F60 每步恰好渲染和采样一次。两端按实际上传点记录层名、块坐标、数量和字节。Editor 逐块诊断及 Player 单帧冷抓可作为辅助证据。 |

- **主轨迹。** 同候选 Editor Game 与 Player 均从各自空渲染缓存渲染 F00，此后连续对账 F01～F60。F00 的 AnimLayer 上传 8 块，ConveyorLayer 上传 2 块，全图 10 块。逐步比对两层的实际上传集合、像素和独立预言机，AnimLayer 的 F05／F10／F30 为 3／6／4，重复渲染同一步增量为零。屏外 `(20,0)` 在主轨迹中零相位求值、构建与上传，重新入屏当帧命中当前帧。静态 `(1,0)` 在 F01～F60 零重传。缺步、重步、仅有冷缓存计数、错块或越差均失败。固定源图路径双端逐帧全量 RGBA 差为零，图集重烘焙和缺页回源按 §5.3 的四个检查点最大通道差 ≤1 LSB。
- **故障和稳定性。** 缺切片 #3 时 F00 的 φ25 组和 F30 的 φ30 组回退红，其他能解析的帧继续正常前进。缺基底时 Player 预检非零且无 PNG。为零重建对账冻结 F00 之后的碰撞块修订、轮廓内容及 Rapier 句柄，逐步核对 F01～F60 与缺帧隔离控制组。记录阴影轮廓等值、CrateBox 位移容差、额外接触事件零与场景／瓦片及侧车指纹。
- **交付与走查。** 实现和夹具就绪后，由独立候选单从同一集成提交一次构建 Release Editor／Player／CLI。执行系统 §4～5 与 [UE §6](tilemap-animated-tiles-ue.md)，记录 AT-01～12、候选、三程序指纹、实际命令和证据位置到 `docs/testing-batches.md`。视觉用同一 Editor 和双端回执复查 AT 与 DESK-AT，原始证据留在 `tmp/docs-artifacts/testing-batches/tilemap-animated-tiles/`。
