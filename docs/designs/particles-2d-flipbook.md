# 2D CPU 粒子序列帧采样规格

- **任务编号**：`task_2bc7b8e0`
- **所属分期**：[unity-capability-roadmap.md](unity-capability-roadmap.md) Phase 2C／3B（2D 粒子表现扩展闭环）
- **源码与门禁基线**：`crates/me-vfx/src/{config.rs, sampling.rs, simulation.rs, runtime.rs}` · `crates/me-render/src/{particle_2d_assets.rs, particle_2d_frame.rs, sprite_assets.rs}` · `crates/me-gpu/src/{ordered_quad.rs, ordered_quad.wgsl}` · `crates/me-scene/src/{format.rs, particle_2d_transaction.rs}` · `crates/me-editor/src/{inspector_particle_2d.rs, particle_preview.rs}` · `crates/me-player/src/presentation.rs` · `crates/me-cli/src/{cook.rs, build_cmd.rs}` · [check-arch.py](../../scripts/check-arch.py)
- **前置规格**：[particles-2d.md](particles-2d.md) · [particles-2d-ue.md](particles-2d-ue.md) · [particles-2d-gpu.md](particles-2d-gpu.md) · [sprite-atlas-pixel-perfect.md](sprite-atlas-pixel-perfect.md) · [prefab-instance-overrides.md](prefab-instance-overrides.md)

---

## 1. 范围、模块切分与作者数据模型

### 1.1 范围与架构合规切分

本规格在 [particles-2d.md](particles-2d.md) 已落地的固定步模拟内核（`ParticleSimulation2D`）、无状态 PCG 出生抽样、画家保序四边形流及双端离屏验收入口基础上，定义 **`ParticleSystem2D` 序列帧（Flipbook / Texture Sheet Animation）** 的作者字段、五步帧槽解析、空帧表／空帧槽／缺帧双端非对称契约、离散帧推进算式、PCG 槽 `6` 相位隔离、容量淘汰不变性、画家保序分批、图集重烘焙无感刷新、参数化归档升版、单 Sprite 零回归保证、跨平台打包闭包及 `320×180` 双端帧号与像素真值夹具。子发射器（Sub-Emitters）与逐帧双线性插值混合（Frame Blending）不在本规格范围。

所有新增与修改源码必须通过 `python scripts/check-arch.py` 检查（单文件 `<= 600` 行，`me-vfx`／`me-gpu`／`me-render` 零 `serde_json` 依赖，`me-gpu`／`me-asset` 零 ECS 依赖）：

| 模块路径 | 行数预算 | 核心职责边界 |
| :--- | :---: | :--- |
| `crates/me-vfx/src/flipbook.rs`（新增）<br/>`crates/me-vfx/src/{config.rs, sampling.rs, simulation.rs}` | `flipbook.rs <= 180` 行<br/>其余 `<= 480` 行 | 定义 `ParticleFlipbook2D` 及枚举／上限常量、静态参数校验 `validate()`、PCG 槽 `6` 出生相位抽样、闭式帧推进纯函数，并在 `ParticleQuad2D` 输出 `frame_index: Option<u8>`。零渲染与文件系统 I/O 依赖。 |
| `crates/me-render/src/{particle_2d_assets.rs, particle_2d_frame.rs}` | 单文件 `<= 450` 行 | 将激活帧表解析为 `Vec<ParticleSpriteState>`，执行空表回退、空槽 `Solid` 与缺帧 `ParticleSpritePolicy` 分流，按逐粒子画家顺序组装单流 `OrderedQuad` 与 Frame Debugger 溯源标签。 |
| `crates/me-gpu/src/{ordered_quad.rs, ordered_quad/stream.rs}` | 单文件 `<= 550` 行 | 维持 `sizeof(QuadInstance) == 128` 字节与 `world_missing_sprite` 的 `color = [1.0; 4]` 不透明度契约；仅在相邻采样实例跨越 `BindlessTextureTable::binding_page(slot)` 时拆分绘制批次。 |
| `crates/me-scene/src/format/{legacy/v{N}.rs, upgrade.rs}`<br/>`crates/me-cli/src/{cook.rs, build_cmd.rs}` | 单文件 `<= 550` 行 | 执行参数化场景二进制升版 `N -> N + 1`、Prefab 复合覆盖键 `"particle_system_2d.flipbook"` 规范化判等，以及三端构建对有效序列帧子图与关联图集闭包的收集与预检。 |
| `crates/me-editor/src/{inspector_particle_2d_flipbook.rs, headless_particles_2d.rs}`<br/>`crates/me-player/src/presentation.rs` | 单文件 `<= 450` 行 | Editor 提供 `Flipbook` 折叠组、多切片拖放一键填充、帧边界图集刷新与 `--nographics --verify-particles-2d-flipbook`；Player 在 `F0` 前全量预检 `frames[0..N)` 并同步输出 `frame_indices=[...]` 诊断日志。 |

### 1.2 持久化数据结构与默认值

`crates/me-vfx/src/flipbook.rs` 定义以下同时实现 `serde` 与 `rkyv` 的作者数据结构：

```rust
pub const MAX_PARTICLE_FLIPBOOK_FRAMES: usize = 64;
pub const MAX_PARTICLE_FLIPBOOK_CYCLES: u32 = 64;
pub const MAX_PARTICLE_FLIPBOOK_FPS: f32 = 240.0;
pub const FLIPBOOK_FPS_EPSILON: f64 = 1.0e-9;

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[serde(default)]
pub struct ParticleFlipbookFrame2D {
    pub sprite_guid: Option<AssetGuid>,
    pub sprite_path: String,
    pub sprite_slice_id: u32,
}

impl ParticleFlipbookFrame2D {
    pub fn is_empty(&self) -> bool {
        self.sprite_guid.is_none() && self.sprite_path.is_empty()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
pub enum ParticleFlipbookMode2D {
    OverLifetime { cycles: u32 },
    FixedFps { fps: f32 },
    Static,
}

impl Default for ParticleFlipbookMode2D {
    fn default() -> Self { Self::OverLifetime { cycles: 1 } }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
pub enum FlipbookStartPhase2D {
    FixedFrame(u32),
    RandomFrame,
}

impl Default for FlipbookStartPhase2D {
    fn default() -> Self { Self::FixedFrame(0) }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
pub enum FlipbookWrap2D {
    #[default]
    Loop,
    Clamp,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[serde(default)]
pub struct ParticleFlipbook2D {
    pub enabled: bool,
    pub frames: Vec<ParticleFlipbookFrame2D>,
    pub mode: ParticleFlipbookMode2D,
    pub start_phase: FlipbookStartPhase2D,
    pub wrap: FlipbookWrap2D,
}

impl ParticleFlipbook2D {
    pub fn is_default(&self) -> bool { *self == Self::default() }
    pub fn is_active(&self) -> bool { self.enabled && !self.frames.is_empty() }
}
```

`ParticleSystem2D` 在结构体末尾新增 `#[serde(default, skip_serializing_if = "ParticleFlipbook2D::is_default")] pub flipbook: ParticleFlipbook2D;`；模拟内核输出的 `ParticleQuad2D` 新增 `pub frame_index: Option<u8>`（当 `!flipbook.is_active()` 时恒为 `None`，当 `flipbook.is_active()` 时为 `Some(i)` 且 $0 \le i < N \le 64$）。

**两项核心正交边界**：
1. **禁止隐式继承外层单图**：每个 `ParticleFlipbookFrame2D` 独立自足；当 `frames[i].is_empty()` 为真时，该槽位定义为**显式空帧槽（`Solid`）**，严禁隐式回退读取外层 `ParticleSystem2D.sprite_guid / sprite_path`。
2. **几何尺寸与帧纹理像素解耦**：粒子世界矩形始终以 `sample.center` 为中心、按 `start_size * size_curve(t)` 展开；各帧槽纹理的像素宽高、`pixels_per_unit`、`pivot` 与 `border` 仅决定采样 UV 与边缘钳制，不改变粒子世界空间坐标或尺寸。

### 1.3 静态参数校验与非法配置隔离

`ParticleSystem2D::validate(&self)` 先按既有字段顺序校验原字段，最后调用 `self.flipbook.validate()`（无论 `flipbook.enabled` 真假均校验内部合法性，拦截潜伏脏数据）：

| 校验序 | 错误字段路径 `error.field` | 合法值域 | 非法触发条件与返回 `ParticleValidationReason` |
| :---: | :--- | :--- | :--- |
| 1 | `"flipbook.frames"` | `0..=64` | `frames.len() > 64` $\to$ `OutOfRange("0 to 64 frames")` |
| 2 | `"flipbook.frames[{i}].sprite_path"` | 空串或 `/` 分隔工程相对路径 | 以 `'/'` 开头、含 `'\\'`／`':'`／`'\0'` 或含 `".."` 段 $\to$ `ProjectRelativeSpritePath` |
| 3a | `"flipbook.mode.cycles"` | `1..=64` | `OverLifetime { cycles }` 且 `cycles == 0 \|\| cycles > 64` $\to$ `OutOfRange("[1, 64]")` |
| 3b | `"flipbook.mode.fps"` | 有限且 `(0.0, 240.0]` | `!fps.is_finite()` $\to$ `NonFinite`；`fps <= 0.0 \|\| fps > 240.0` $\to$ `OutOfRange("(0, 240]")` |
| 3c | `mode == Static` | 无参数枚举 | 恒合法 |
| 4a | `"flipbook.start_phase"` | `0..=63` | `FixedFrame(k)` 且 `k >= 64` $\to$ `OutOfRange("[0, 63]")` |
| 4b | `"flipbook.start_phase"` | `0..frames.len()` | `flipbook.is_active()` 且 `FixedFrame(k)` 满足 `k as usize >= frames.len()` $\to$ `OutOfRange("[0, frames.len())")` |

手写非法 RON 加载后原样保留在组件上供 Inspector 修复，该发射器记录单次去重 `ParticleDiagnostic2D::InvalidParameters` 并停用模拟（`alive = 0, quads = 0`），同场景其余合法发射器正常运行；修复前 `save_scene_ron / save_scene_bin` 拒绝覆盖磁盘原文件。

---

## 2. 帧表解析、空帧与缺帧处理、保序分批及图集重烘焙契约

### 2.1 `ParticleFlipbookFrame2D` 五步确定性解析顺序

渲染资源层对任意帧槽 `frames[i]` 严格按以下五步解析为 `ParticleSpriteState`（同帧内相同 `SpriteReference` 复用解析结果）：

1. **第 1 步（空槽 `Solid` 短路）**：若 `frames[i].is_empty()`（`sprite_guid.is_none() && sprite_path.is_empty()`），忽略残留非零 `sprite_slice_id`，直接返回 `Ok(ParticleSpriteState::Solid)`，零磁盘与纹理表访问。
2. **第 2 步（GUID 优先、路径回退、冲突阻断）**：调用 `SpriteAssetIndex::resolve(guid, &path)`：
   - `Some(guid)` 唯一命中有效 `ImporterKind::Sprite` 源图时直接采用（若 `path` 过期则 `warn_once` 提示路径迁移，运行期不置脏）；重复 GUID 或目标路径存在不同 GUID 资产时立即报身份冲突错误，**严禁静默绑定异 GUID 纹理**；
   - `None` 且 `!path.is_empty()` 时按规范化相对路径回退查找有效 `Sprite` 源图（用户下次显式保存场景时回填 `sprite_guid`）。
3. **第 3 步（稳定 `slice_id` 校验）**：构造 `SpriteKey { guid, slice_id }` 并调用 `meta.sprite.region(size, slice_id)`：`slice_id == 0` 取整图 `[0, 0, w, h]`；`slice_id != 0` 精确匹配持久递增的 `SpriteSlice.id` 并校验矩形在源图边界内，缺失或越界则报错。
4. **第 4 步（图集优先与异常图集源图回退）**：查询 `SpriteAtlasCatalog::lookup(key)`：命中有效图集且 GPU 页就绪时返回 `Sampled { sampling: SpriteSampling::Atlas(atlas), .. }`；若图集 `.mcook` 页缺失／损坏／过期（`stale`），输出单次去重 `WARN` 并自动回退上传源图返回 `Sampled { sampling: SpriteSampling::SourceFallback { .. }, .. }`；未入图集则绑定源图 `SpriteSampling::Source`。
5. **第 5 步（`ParticleSpritePolicy` 错误分流）**：若第 2–4 步失败，构造携带 `frame_index: Option<u8>` 的 `ParticleSpriteError`：
   - `ParticleSpritePolicy::Editor`：返回 `Ok(ParticleSpriteState::Missing(error))`；
   - `ParticleSpritePolicy::Player`：立即返回 `Err(error)`。

### 2.2 四类边界状态双端真值矩阵

记帧表长度 $N = \text{flipbook.frames.len()} \in [0, 64]$，通过 `validate()` 后的四类边界行为严格如下：

| 边界状态与触发谓词 | 解析目标与 `frame_index` | Editor（Scene 预览 & Game Play）行为 | Player（`me-player`）启动预检与运行行为 |
| :--- | :--- | :--- | :--- |
| **(a) 序列帧禁用**<br/>`!flipbook.enabled` | 100% 取外层单图三元组，忽略 `flipbook.frames`；`frame_index = None`。 | 按外层单图绘制 `Solid`／`Sampled`／`Missing`；零序列帧告警。 | `Presentation::new` 仅预检外层单图（忽略 `flipbook.frames` 未填完项）：外层为空或有效正常退出 `0`，外层缺图非零退出。 |
| **(b) 空帧表回退**<br/>`flipbook.enabled && N == 0` | 回退外层单图三元组（外层为空则为 `Solid`）；`frame_index = None`。 | 画面回退外层单图或 `Solid`；按 `entity` 输出 **`1` 次去重 `WARN`（`EmptyFlipbookTable`）** 并在 Inspector 提示，绝不置脏场景。 | 输出单次 `EmptyFlipbookTable` `WARN`；预检外层回退单图：外层为空或有效**正常启动退出 `0`**，仅外层失效时非零退出。 |
| **(c) 显式空帧槽**<br/>`flipbook.is_active() && frames[i].is_empty()` | 槽位 $i$ 解析为 `ParticleSpriteState::Solid`；`frame_index = Some(i)`。 | 命中槽位 $i$ 的粒子经 `OrderedQuad::world_solid` 绘制纯色矩形（乘算 `start_color * color_gradient(t)`），其他有效槽位粒子同帧照常采样贴图；**零告警**。 | 预检 `frames[i]` 直接通过，运行渲染与 Editor 逐像素一致，退出码 `0`。 |
| **(d) 缺帧槽**<br/>`flipbook.is_active() && !frames[i].is_empty()` 解析失败 | Editor：`Missing(err)`；<br/>Player：`Err(err)`；<br/>`frame_index = Some(i)`。 | **逐粒子局部隔离**：仅命中槽位 $i$ 的粒子提交 `OrderedQuad::world_missing_sprite`（`color = [1.0; 4]`，`ordered_quad.wgsl` `kind == 3u` 绘制 `#FF00FF` 虚线框与 `8×8` 洋红／暗紫棋盘格且绕过 2D 光照乘算），**同发射器命中其他有效槽位 $j$ 的粒子同帧正常绘制，严禁整组连坐变洋红**；按 `(entity, guid, path, slice_id, reason)` 输出 **`1` 次去重 `WARN`**。 | **`Presentation::new` 在 `F0` 模拟与渲染前按 `i = 0..N` 全量预检全部 `frames[0..N)`**（即使 `F0` 存活粒子数为 `0` 或未到达第 $i$ 帧）：遇首个缺帧立即向 `stderr` 输出含 `entity`、`frames[i]`、引用与原因的错误，**不生成残缺截图并以非零退出码（`!= 0`）终止**。 |

### 2.3 逐粒子画家保序分批契约

1. **严禁跨帧聚簇重排**：同一发射器提取的可见切片 `emitter.quads` 严格保持 `OldestFirst`（`ordinal` 升序）或 `YoungestFirst`（`ordinal` 降序）画家顺序。即使相邻粒子命中不同 `frame_index`、不同图集页或混排 `Sampled`／`Solid`／`Missing`，渲染层**严禁按帧号或纹理槽桶排序重排**，同一发射器仅生成 `1` 个 `ParticleDrawGroup2D` 连续推入世界 2D 流。
2. **相邻绑定页拆段规则**：`OrderedQuadRenderer` 仅当相邻 `Sampled` 实例跨越 `BindlessTextureTable::binding_page(slot)` 时拆分 Draw Call：
   - 同图集页不同子切片（或 Bindless `slots_per_page > 1` 下同一绑定页内的多张散图／多图集页）：合为 **`1` 次 Draw Call**；
   - 中间穿插 `Solid`（空帧槽）或 `Missing`（缺帧槽）：因 `material.texture() == None` 不触发绑定页切换，保持同批 **`1` 次 Draw Call**；
   - 单槽回退设备（`slots_per_page == 1`）上画家序 `[Page0, Page0, Page1, Page0]`：按相邻边界拆为 **`3` 次保序 Draw Call**（`0..2`、`2..3`、`3..4`），绝不合并重排为 `2` 次。
3. **Frame Debugger 溯源**：每个粒子 `OrderedQuad` 写入命中帧槽的 `OrderedQuadSource { entity_bits, sprite_guid, sprite_slice_id, sprite_sort_key }`，相邻切帧边界自动在回放事件树中可辨识。

### 2.4 图集重烘焙与缺页回退无感刷新契约

当执行图集首次烘焙、修改参数重烘焙（如 `padding_px: 2 -> 8` 或跨页重排后 `me-cli cook`／Editor `Repack`）或图集页缺失回退原图时，严格满足四项不变量：
1. **帧边界原子切换**：Editor 在构建视口 Draw Packet 前通过 `SpriteAssets::refresh()` 淘汰过期页并原位更新纹理槽与 `sprite_binding_generation`，`Scene` 与 `Game` 同帧读取同一代图集描述，零半帧撕裂。
2. **UV 与防渗色重算**：按最新 `entry.content_rect_px`（不含两侧 `padding_px`）更新 `uv_rect`、`Linear` 模式的 `0.5` 纹素内缩 `uv_clamp` 及 `Nearest` 模式的整纹素偏移。
3. **模拟状态 100% 连续（零重置）**：`ParticleSystem2D` 不存图集句柄或 UV，重烘焙前后 `config_changed == false`；所有存活粒子的 `age_ticks`、`life_ticks`、`ordinal`、`start_offset`、`frame_index`、发射相位 `phase` 与 `actual_seed` 逐位连续（暂停态 `Paused` 预览停留在原步数并立即刷新新图集 UV）。
4. **作者资产零污染**：重烘焙与缺页回退绝不修改 `flipbook.frames`、不置位 `scene_dirty`、不写撤销栈，源 `.mscene.ron`、`.png` 及全部 `.meta` 侧车字节 SHA-256 保持 **0 差异**；图集页损坏回退原图时 Player 正常渲染并以退出码 `0` 结束（与源图／切片缺失严格区分）。

---

## 3. 固定步推进、PCG 槽 6 相位与容量淘汰契约

### 3.1 离散年龄不变量与 `ParticleFlipbookMode2D` 闭式算式

序列帧求值直接复用 `ParticleSimulation2D` 的整数步状态（默认 `fixed_dt = 1.0_f64 / 60.0`），严禁维护独立浮点帧累加器：
- 粒子出生当步设 `age_ticks: u64 = 0`（当步不执行位移积分，直接提取首帧），整数寿命 `life_ticks = ((lifetime / fixed_dt).round() as u64).max(1) ∈ [1, 3_000_000]`；
- 每次 `step()` 先对存量粒子执行 `age_ticks += 1`、回收 `age_ticks >= life_ticks` 的到期粒子并释放容量额度，再由 `emit()` 生成新粒子；故进入 `quad()` 的存活粒子恒满足 **`0 <= age_ticks < life_ticks`**。

对激活序列帧（帧数 $N = \text{frames.len()} \in [1, 64]$），三种模式的无漂移原始步进量 `raw_step: u64` 闭式定义为：

```rust
pub fn eval_flipbook_raw_step(
    mode: ParticleFlipbookMode2D,
    age_ticks: u64,
    life_ticks: u64,
    fixed_dt: f64,
    frame_count: usize,
) -> u64 {
    debug_assert!(life_ticks >= 1 && age_ticks < life_ticks && (1..=64).contains(&frame_count));
    match mode {
        ParticleFlipbookMode2D::OverLifetime { cycles } => {
            (age_ticks * u64::from(cycles) * (frame_count as u64)) / life_ticks
        }
        ParticleFlipbookMode2D::FixedFps { fps } => {
            let age_seconds = (age_ticks as f64) * fixed_dt;
            (age_seconds * f64::from(fps) + FLIPBOOK_FPS_EPSILON).floor() as u64
        }
        ParticleFlipbookMode2D::Static => 0,
    }
}
```

- `OverLifetime`：纯 `u64` 乘除（最大分子 $< 2^{38}$ 零溢出），出生步 `age_ticks = 0` 恒得 `0`，`life_ticks = 4, N = 4, cycles = 1` 在 `age_ticks = 0..=3` 精确映射 `0, 1, 2, 3`。
- `FixedFps`：由 `age_ticks * fixed_dt` 闭式计算，`+ 1.0e-9` 消除有理步长共振点（如 `31 * (1/60) * 60 = 30.999999999999996`）的 IEEE-754 负向舍入误差。
- `Static`：恒返回 `0`，使每颗粒子在完整存活期内保持出生起始帧 `start_offset` 不变（用于碎片、落叶等多形态随机单帧粒子）。

### 3.2 PCG 槽 `6` 起始相位抽样与 `FlipbookWrap2D` 合成

1. **起始偏移 `start_offset: u8`（值域 `0..N`）**：
   - `FixedFrame(k)`：`start_offset = (k as usize).min(N - 1) as u8`（不调用 `sample_unit`）。
   - `RandomFrame`：在 `Particle::new` 出生时以会话实际 `seed: u32` 与该粒子真实请求序号 `ordinal: u64` 独占读取无状态 PCG 纯函数 **`crates/me-vfx/src/sampling.rs::sample_unit(seed, ordinal, 6)`**（其中 `(slot + 1) * 0xC2B2AE35 = 0x52E2C373`）：
     ```rust
     let u6 = sample_unit(seed, ordinal, 6);
     let start_offset = ((u6 * (N as f64)).floor() as usize).min(N - 1) as u8;
     ```
   - **槽位正交隔离保证**：`sample_birth` 固定使用槽位 `0..=5`（形状、方向、速度、寿命、尺寸），`sample_unit` 无可变游标状态；因此切换 `FixedFrame`／`RandomFrame` 或开关 `flipbook.enabled`，同一 `(seed, ordinal)` 粒子的出生位置、速度、寿命与尺寸保持 **100% 逐比特恒等**。`start_offset` 在出生时存入 `Particle` 实例，后续存活步零哈希开销。
2. **`FlipbookWrap2D` 闭式组合**：
   - `Loop`：`frame_index = Some(((u64::from(start_offset) + raw_step) % (N as u64)) as u8)`；
   - `Clamp`：`frame_index = Some((u64::from(start_offset) + raw_step).min((N - 1) as u64) as u8)`。

### 3.3 容量淘汰（`dropped_capacity`）相位不变性与播控完全复现

1. **容量淘汰三条确定性不变量**：设某步进入 `emit` 前 `stats.requested = R_prev`，本步请求 $q$ 颗、可用剩余容量接纳前 $a$ 颗（分配 `ordinal ∈ [R_prev, R_prev + a)`）、尾部丢弃 $d = q - a$ 颗：
   - **序号照常推进**：`stats.requested` 推进至 `R_prev + q`（被丢弃请求占用 `[R_prev + a, R_prev + q)` 且绝不回退复用）；
   - **后续粒子相位零偏移**：容量腾出后新出生的粒子以其真实调度 `ordinal >= R_prev + q` 调用无状态 `sample_unit(seed, ordinal, 6)`，所得 `start_offset` 与无容量限制参考运行中同一 `ordinal` 粒子的相位完全相等；
   - **存量粒子零扰动**：既有存活粒子已在前序 `advance_particles` 完成 `age_ticks += 1`，其只读 `start_offset` 与当步 `frame_index` 不受本步尾部丢弃或新粒子出生影响。
2. **`Pause / Step / Scrub / Restart` 复现契约**：
   - `Pause` 冻结步进并清空墙钟累加器，任意次重绘保持 `(ordinal, age_ticks, start_offset, frame_index)` 恒定；
   - `Step` 精确推进 `1` 次 `simulation.step()`；
   - `Scrub(F_target)` 以当前会话锁定的 `actual_seed` 从 `F0` 重跑 `F_target` 步，任意往返拖动（如 `F4 -> F1 -> F4`）帧号与像素 100% 重合；
   - `Restart` 清零步数与粒子但复用当前会话 `actual_seed`（仅 `Stop` 后重进 `Play` 才为 `RandomOnPlay` 抽取新种子）。

---

## 4. 归档兼容、单 Sprite 零回归、Inspector 事务与跨端打包契约

### 4.1 默认零新增行、参数化升版（`N -> N + 1`）与单 Sprite 零回归证明

1. **未启用实体 `.mscene.ron` 零新增行**：新建或历史升级的单图粒子满足 `flipbook.is_default() == true`，序列化跳过 `flipbook` 字段（**0 新增行**）；若已配置非空 `frames` 后临时关闭 `flipbook.enabled = false`，因 `!is_default()`，保存场景完整保留已配帧表不丢失。
2. **参数化二进制升版**：设合入主干时刻 `SCENE_SCHEMA_VERSION` 为 `N`（当前仓库基线 `N = 18`、`MSCENE18`），新增 `crates/me-scene/src/format/legacy/v{N}.rs` 冻结历史粒子布局并在 `From<ParticleV*> for ParticleSystem2D` 填充 `ParticleFlipbook2D::default()`，将 `SCENE_SCHEMA_VERSION` 升至 `N + 1`、写出魔数升至 `b"MSCENE{N+1:02}"`。只读打开历史归档绝不改写磁盘文件或 `.meta`。
3. **单 Sprite 旧行为与双向无损切换铁律**：
   - 当 `!flipbook.enabled` 时，出生槽 `0..=5` 位模式、`Schedule2D` 请求与淘汰计数、`ParticleQuad2D` 几何颜色以及 `OrderedQuad` 提交流与接入序列帧前逐比特一致，`assets/particles-2d/` 全部 12 个既有场景在 `320×180` 下的日志文本与 RGBA8 像素满足 **`max_channel_diff == 0`**。
   - 外层 `(sprite_guid, sprite_path, sprite_slice_id)` 与内层 `flipbook` 物理分离：开启／编辑／清空序列帧**严禁改写外层单图字段**；关闭 `flipbook.enabled = false` 当帧立即无损切回外层单图，同时保留 `flipbook.frames` 供再次开启复用。

### 4.2 Inspector 序列帧面板、多切片拖放、Undo 与 Prefab 覆盖

1. **Inspector 控件与窄栏适配**：新增 `Flipbook` 折叠组（位于 `Appearance` 与 `Rendering` 之间），包含 `Particle2DFlipbookEnabled`、`Particle2DFlipbookDropZone`、键盘／无头可达快捷按钮 `Particle2DFlipbookFillSelected`（`"Fill Selected Slices"`）、模式下拉 `["Over Lifetime", "Fixed FPS", "Static"]`、起始相位下拉 `["Fixed Frame", "Random Frame"]`、包装下拉 `["Loop", "Clamp"]`、每页 `8` 行的分页帧槽列表（支持 `Up / Down / Delete / Add / Clear`；删除帧槽导致 `FixedFrame(k) >= N` 时同事务自动钳制 `k`）。在 `200 px` 窄栏下每行帧槽拆为上下双行，零裁切。
2. **多切片拖放一键填充与单笔事务**：
   - 向 `Particle2DFlipbookDropZone` 拖入 `SpriteMode::Multiple` 且非空切片的整图资产（或点击 `Fill Selected Slices`）：按 `meta.sprite.slices` 的 **`SpriteSlice.id` 严格升序**取前 `min(len, 64)` 项整表替换 `flipbook.frames` 并置 `flipbook.enabled = true`，外层单图字段 **100% 保留**，仅提交 **`1` 笔 `TransactionBatch`**（单次 `Ctrl+Z` 完整还原）；
   - 向 `DropZone` 拖入单个子切片或 `Single` 整图：未满 `64` 帧时末尾追加 `1` 帧并启用；向行槽 `Particle2DFlipbookFrame_{i}` 拖入则仅替换第 `i` 槽。
3. **Prefab 复合覆盖键与 `Play / Stop` 隔离**：
   - 整个 `ParticleFlipbook2D` 注册为复合单键 **`"particle_system_2d.flipbook"`**（与外层 `"particle_system_2d.sprite"` 正交独立；双端均有 `Some(guid)` 时 `canon_eq` 按 `(guid, slice_id)` 判等，忽略重命名路径差异）。
   - `Enter Play` 挂起 `ParticlePreview` 并封存 `edit_snapshot`；`Stop` 销毁运行态粒子与诊断锁存，完整恢复作者 `flipbook`、`scene_dirty`、撤销栈及独立预览步数与 `seed`。

### 4.3 `me-cli cook / build` 三端依赖闭包收集契约

`active_particle_sprite_references(particle)` 严格对齐 §2.2 边界：`!flipbook.enabled` 或空帧表仅收集非空外层单图（忽略未启用的 `flipbook.frames`，防止冗余打入发布包或误阻断）；`flipbook.is_active()` 时跳过 `frames[i].is_empty()` 空槽，收集全部非空 `frames[i]`（未被任何实体引用的孤立纹理严禁混入包内）。
- **构建预检阻断**：任一激活非空帧槽源图缺失、GUID 冲突或 `slice_id` 越界时，`me-cli build`（`windows` / `web-wasm` / `android`）立即输出含场景、实体与 `frames[i]` 的错误并以退出码 `1` 失败。
- **图集完整性闭包**：凡激活帧槽 `SpriteKey` 命中已烘焙图集，三端 `stage_runtime_payload` 自动将该图集的 `*.spriteatlas.ron` + `.meta`、图集 `.mcook` 页及全体成员源图 + `.meta` 一并纳入载荷（WebGPU 同步写入 `mengine-web-manifest.json` `blake3` 清单，Android 写入 `app/src/main/assets/`），确保独立运行包启动直接命中 `SpriteSampling::Atlas` 零过期回退。

---

## 5. 双端固定步夹具、逐帧帧号与像素真值及后台验证规程

### 5.1 原创确定性夹具集（`assets/particles-2d-flipbook/`）

所有夹具与 `schema_version: 2` `.meta` 侧车成对入库，离屏分辨率固定为 **`320 × 180`（`Rgba8UnormSrgb`）**，正交相机位于 `(0, 0, 10)`、`orthographic_size = 4.5`、黑底清屏 `RGBA(0, 0, 0, 255)`，世界坐标 `(x, y)` 到屏幕像素映射为 $x_{\text{px}} = \operatorname{round}(160 + 20x)$、$y_{\text{px}} = \operatorname{round}(90 - 20y)$，`fixed_dt = 1.0_f64 / 60.0`（`F0` 不步进，`alive = 0`）。

纯代码生成的 `32 × 8` 源纹理 `Textures/FlipbookStrip.png`（`Nearest`、`PPU = 8.0`、`Multiple` 4 切片，并由 `Flipbook.spriteatlas.ron` 以初始 `padding_px: 2` 收录打包）定义如下：
- `frame 0`（`slice_id = 1`, `"Red"`, `(0, 0, 8, 8)`）：sRGB `(255, 0, 0, 255)`；
- `frame 1`（`slice_id = 2`, `"Green"`, `(8, 0, 8, 8)`）：sRGB `(0, 255, 0, 255)`；
- `frame 2`（`slice_id = 3`, `"Blue"`, `(16, 0, 8, 8)`）：sRGB `(0, 0, 255, 255)`；
- `frame 3`（`slice_id = 4`, `"Yellow"`, `(24, 0, 8, 8)`）：sRGB `(255, 255, 0, 255)`。

**PCG 槽 `6`（`seed = Fixed(7), N = 4`）精确基准真值**：
- `ordinal = 0`：`u_6 = 0.0709806681` $\to$ **`start_offset = 0`（红）**；
- `ordinal = 1`：`u_6 = 0.2557885051` $\to$ **`start_offset = 1`（绿）**；
- `ordinal = 2`：`u_6 = 0.9400996566` $\to$ **`start_offset = 3`（黄，容量丢弃反事实）**；
- `ordinal = 3`：`u_6 = 0.2336251736` $\to$ **`start_offset = 0`（红，容量丢弃反事实）**；
- `ordinal = 4`：`u_6 = 0.5917392969` $\to$ **`start_offset = 2`（蓝，容量释放后出生）**。

### 5.2 夹具 A（`LifetimeLoop.mscene.ron`）逐帧帧号与像素真值表

三个静止点发射器（`start_size = 1.0` 即 `20×20 px`，白底不透明，`bursts = [(0.0, 1)]`，`FixedFrame(0)`，帧表 `[Slice 1..=4]`）：`Cycle1_Emitter`（`(-4, 0)` $\to$ `(80, 90)`，`life_ticks = 4`，`OverLifetime { cycles: 1 }`，`Clamp`）、`Cycle2Loop_Emitter`（`(0, 0)` $\to$ `(160, 90)`，`life_ticks = 8`，`OverLifetime { cycles: 2 }`，`Loop`）、`FixedFpsClamp_Emitter`（`(4, 0)` $\to$ `(240, 90)`，`life_ticks = 10`，`FixedFps { fps: 30.0 }`，`Clamp`）：

| 步数 | `Cycle1` `(age, frame)` 与 `(80, 90)` RGB | `Cycle2Loop` `(age, frame)` 与 `(160, 90)` RGB | `FixedFpsClamp` `(age, frame)` 与 `(240, 90)` RGB |
| :---: | :--- | :--- | :--- |
| `F0` | 未出生 `[]` · `(0, 0, 0)` | 未出生 `[]` · `(0, 0, 0)` | 未出生 `[]` · `(0, 0, 0)` |
| `F1` | `(0, 0)` · `(255, 0, 0)` | `(0, 0)` · `(255, 0, 0)` | `(0, 0)` · `(255, 0, 0)` |
| `F2` | `(1, 1)` · `(0, 255, 0)` | `(1, 1)` · `(0, 255, 0)` | `(1, 0)` · `(255, 0, 0)` |
| `F3` | `(2, 2)` · `(0, 0, 255)` | `(2, 2)` · `(0, 0, 255)` | `(2, 1)` · `(0, 255, 0)` |
| `F4` | `(3, 3)` · `(255, 255, 0)` | `(3, 3)` · `(255, 255, 0)` | `(3, 1)` · `(0, 255, 0)` |
| `F5` | 已到期 `[]` · `(0, 0, 0)` | `(4, 0)` · `(255, 0, 0)` | `(4, 2)` · `(0, 0, 255)` |
| `F6` | 已到期 `[]` · `(0, 0, 0)` | `(5, 1)` · `(0, 255, 0)` | `(5, 2)` · `(0, 0, 255)` |
| `F7` | 已到期 `[]` · `(0, 0, 0)` | `(6, 2)` · `(0, 0, 255)` | `(6, 3)` · `(255, 255, 0)` |
| `F8` | 已到期 `[]` · `(0, 0, 0)` | `(7, 3)` · `(255, 255, 0)` | `(7, 3)` · `(255, 255, 0)` |
| `F9..F10` | 已到期 `[]` · `(0, 0, 0)` | 已到期 `[]` · `(0, 0, 0)` | `(8..9, 3)`（`Clamp` 停末帧）· `(255, 255, 0)` |
| `F11` | 已到期 `[]` · `(0, 0, 0)` | 已到期 `[]` · `(0, 0, 0)` | 已到期 `[]` · `(0, 0, 0)` |

### 5.3 夹具 B（`CapacityPhase.mscene.ron`）容量淘汰相位与画家混色真值表

1. **上／中跑道容量淘汰探针**（起点 `x = -2.0` 即 `x_px = 120`，`start_speed = 60.0` 每步右移 `+20 px`，`start_size = 0.8` 即 `16×16 px`，`rate = 60.0`，`duration = 5/60` 在 `F1..F5` 各请求 `1` 颗，`max_particles = 2`，`life_ticks = 4`，`seed = Fixed(7)`，`start_phase = RandomFrame`）：
   - 上跑道 `RandomStatic_Capacity`（`y = 2.2 -> y_px = 46`，`mode = Static`）；
   - 中跑道 `RandomPhase_Capacity`（`y = 0.2 -> y_px = 86`，`mode = OverLifetime { cycles: 1 }, wrap = Loop`）：

| 步数 | `(req, spw, exp, drop, alive)` | `RandomStatic` `(ord, age, frame)` 与 `y=46` 像素 | `RandomPhase` `(ord, age, frame)` 与 `y=86` 像素 |
| :---: | :--- | :--- | :--- |
| `F1` | `(1, 1, 0, 0, 1)` | `[(0, 0, 0)]` · `(120,46)=(255,0,0)` | `[(0, 0, 0)]` · `(120,86)=(255,0,0)` |
| `F2` | `(2, 2, 0, 0, 2)` | `[(0,1,0),(1,0,1)]` · `(140,46)`红, `(120,46)`绿 | `[(0,1,1),(1,0,1)]` · `(140,86)`绿, `(120,86)`绿 |
| `F3` | `(3, 2, 0, 1, 2)`（丢 `ord=2`） | `[(0,2,0),(1,1,1)]` · `(160,46)`红, `(140,46)`绿, `(120,46)`黑 | `[(0,2,2),(1,1,2)]` · `(160,86)`蓝, `(140,86)`蓝, `(120,86)`黑 |
| `F4` | `(4, 2, 0, 2, 2)`（丢 `ord=3`） | `[(0,3,0),(1,2,1)]` · `(180,46)`红, `(160,46)`绿 | `[(0,3,3),(1,2,3)]` · `(180,86)`黄, `(160,86)`黄 |
| `F5` | `(5, 3, 1, 2, 2)`（`ord=0` 亡，`ord=4` 生） | `[(1,3,1),(4,0,2)]` · `(180,46)=(0,255,0)`, **`(120,46)=(0,0,255)`** | `[(1,3,0),(4,0,2)]` · `(180,86)=(255,0,0)`, **`(120,86)=(0,0,255)`** |
| `F6` | `(5, 3, 2, 2, 1)` | `[(4, 1, 2)]` · `(140,46)=(0,0,255)` | `[(4, 1, 3)]` · `(140,86)=(255,255,0)` |
| `F9` | `(5, 3, 3, 2, 0)` | `[]` · 全跑道 `(0, 0, 0)` | `[]` · 全跑道 `(0, 0, 0)` |

2. **下跑道同发射器异帧粒子画家混色探针**（静止重叠 `start_color.a = 0.5`，`F1` 生 `ord=0`、`F2` 生 `ord=1`，`life_ticks = 4`，线性混色 `0.5 * Top + 0.25 * Bottom` 对应 sRGB `188` 与 `137`，容差 `±1`）：
   - `SortOldest_Emitter`（`(120, 134)`）：`F2` 先绿后红 `frame_indices=[1,0]` $\to$ `(188, 137, 0)`；`F3` 先蓝后绿 `[2,1]` $\to$ `(0, 188, 137)`；`F4` 先黄后蓝 `[3,2]` $\to$ `(137, 137, 188)`；
   - `SortYoungest_Emitter`（`(200, 134)`）：`F2` 先红后绿 `frame_indices=[0,1]` $\to$ `(137, 188, 0)`；`F3` 先绿后蓝 `[1,2]` $\to$ `(0, 137, 188)`；`F4` 先蓝后黄 `[2,3]` $\to$ `(188, 188, 137)`。

### 5.4 夹具 C（空槽、缺帧、图集重烘焙与旧单 Sprite 回归）

- **C1（`EmptySlotSolid.mscene.ron`，帧表 `[Slice 1, Empty, Slice 3, Slice 4]`）**：双端零告警退出 `0`；白染色发射器 `(120, 90)` 在 `F1..F4` 输出红 $\to$ **纯白 `(255, 255, 255)`** $\to$ 蓝 $\to$ 黄；青染色 `(0, 1, 1, 1)` 发射器 `(200, 90)` 输出 `(0, 0, 0)` $\to$ **纯青 `(0, 255, 255)`** $\to$ `(0, 0, 255)` $\to$ `(0, 255, 0)`。
- **C2（隔离副本删除 `FlipbookStrip.png.meta` 中 `slice_id = 2`）**：
  - **Editor**：`F1` 正常红 `(255, 0, 0)`（`0` 告警）；`F2` 命中缺帧槽绘制 `world_missing_sprite` 洋红棋盘格（偶数格 `(80, 90)` 叠黑底线性 `0.85` 编码 sRGB **`(237, 0, 237) ± 1`**，相邻奇数格 `(79, 90)` 为 **`(56, 0, 56) ± 1`**，满足 `R == B && G == 0`），每受影响发射器仅记 **`1` 次去重 `WARN`**；`F3` 立即恢复纯蓝 `(0, 0, 255)`；`F6` 第二圈重入缺帧仍显示洋红棋盘格且新增告警为 **`0`**。
  - **Player**：执行 `--frames 0 --headless-capture missing-f0.png` 时，启动预检在 `F0` 前立即报错终止，**`exit_code != 0` 且不产出 PNG 文件**。
- **C3（图集 `padding_px: 2 -> 8` 重烘焙与缺页回退）**：重烘焙后作者场景、源 PNG 与 `.meta` SHA-256 逐字节不变，双端 `LifetimeLoop` `F1..F4` 与重烘焙前 `different_pixels == 0`；删除图集 `.mcook` 页后无感回退源图采样，Player 退出码 `0` 且像素零差异。
- **C4（既有 `assets/particles-2d/scenes/Main.mscene.ron` 回归）**：保存重开 `.mscene.ron` 零新增 `flipbook` 行，`F0..F10` 日志与像素与基线 100% 零差异。

### 5.5 双端诊断日志扩展与零残留验证规程

1. **离屏日志协议**：当 `!flipbook.is_active()`（未启用或空帧表回退）时，严格保持既有 9 字段 `Particle2D frame=...` 输出零变化；当 `flipbook.is_active()` 时，在行尾追加按当帧实际画家绘制顺序排列的 `frame_indices=[<u8>,...]`（`quads > 64` 时截断前 `64` 项并附 `,+<rem>`）。
2. **后台无窗口验证与强制自清理**：Editor 新增 `--nographics --verify-particles-2d-flipbook <out>` 自动完成保存重开、`Play / Pause / Step / Scrub / Restart / Stop` 及 C1–C4 断言；批次验证脚本统一在 `tmp/docs-artifacts/testing-batches/particles-2d-flipbook/<run_id>/` 下执行双端比对，并在 `try ... finally` 块中强制删除临时工程副本、烘焙缓存与大体积抓图，确保零 GB 残留且绝不污染 `docs/`。
