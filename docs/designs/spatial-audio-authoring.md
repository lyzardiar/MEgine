# 活动音频监听器与空间衰减配置规格

- **文档路径**：`docs/designs/spatial-audio-authoring.md`
- **关联任务**：`task_b6ba0fd2`
- **状态**：Approved Specification（供程序实现、界面走查与批次验收执行）
- **上游对齐基线**：`scripts/check-arch.py` · `scripts/check-frost-asset-meta.py` · [lib.rs](file:///G:/work/github/MEgine/crates/me-audio/src/lib.rs)（`kira 0.12.6`） · [format.rs](file:///G:/work/github/MEgine/crates/me-scene/src/format.rs)（`SCENE_SCHEMA_VERSION = 19`） · [extract.rs](file:///G:/work/github/MEgine/crates/me-render/src/extract.rs)（`Camera3D`） · [scene_ops.rs](file:///G:/work/github/MEgine/crates/me-editor/src/scene_ops.rs) · [audio-streaming.md](file:///G:/work/github/MEgine/docs/designs/audio-streaming.md) · [audio-mixer-snapshots.md](file:///G:/work/github/MEgine/docs/designs/audio-mixer-snapshots.md)
- **写作准则**：ASD-STE100（主动语态、单一职责短句、术语一致、零歧义）

---

## 0. 设计目标与跨模块统一契约

本规格基于 [lib.rs](file:///G:/work/github/MEgine/crates/me-audio/src/lib.rs) 已有的 `AudioListener`、`AudioSource`、`compute_spatial_gain_pan` 与 `linear_to_decibels` 实现，定义音频监听器与空间音源的场景持久化、旧场景默认兼容、多监听器与多相机确定性选择、音源距离参数校验、相机变化响应、无监听器回退及 `Play / Pause / Step / Stop` 生命周期，强制锁定以下六项统一契约：

1. **100% 复用既有空间衰减与声像核函数**：直接复用 `me_audio::compute_spatial_gain_pan`（分段线性逆距离增益 + 右向轴点积立体声声像）与 `me_audio::linear_to_decibels`，仅在外围补充非有限浮点数消毒包装，严禁引入重复计算路径或改动既有有限输入下的数值输出。
2. **`me-audio` 零渲染依赖分层隔离**：`me-audio` 保持零 `me-render`、零 `me-gpu`、零 `me-scene` 依赖。由 `me-scene` 在 `Stage::PostUpdate` 收集 `Camera3D.active`、`SceneHierarchy::is_active`、`HierarchyOrder` 与稳定 `record_id` 注入 `ActiveAudioListenerState`；`me-audio` 独立单测与 `me-cli bench` 无桥接资源时自动走纯 ECS 回退。
3. **两级全序活动监听器仲裁**：对所有满足 `SceneHierarchy::is_active(e) && listener.enabled` 的 `AudioListener` 实体，按 `(camera_tier, hierarchy_order, stable_id_or_bits)` 严格升序选出唯一活动监听器。挂载于 `Camera3D { active: false }` 的待命相机监听器归入次级层（`camera_tier = 1`），使多相机切换自动联动且不误报重复监听器告警。
4. **持续语音句柄同步与远界不断流**：运行态在播音源在 `Stage::PostUpdate`（紧随 `propagate_transforms_system` 之后）每帧重算空间增益与声像，超 `1e-4` 死区时以 `10 ms` `Tween::default()` 平滑更新句柄。当距离 `dist >= max_distance` 时有效增益降为 `0.0`，语音保持 `Playing` 并继续推进采样游标，移回 `< max_distance` 时无缝恢复发声。
5. **无监听器确定性原点回退**：当有效 `AudioListener` 数量为 `0`（旧场景未挂监听器、监听器被禁用或被删除）时，同帧回退至世界原点姿态 `(pos = Vec3::ZERO, right = Vec3::X)`，非空间音源（`spatial == false`）保持原音量居中输出，空间音源不断流、不崩溃，并在 Play 态存在活动空间音源时输出单次去重告警。
6. **纯作者态归档与 `Play / Stop` 零污染恢复**：场景归档仅保存纯作者态 `SerializedAudioSource` 与 `SerializedAudioListener`，不含任何瞬态请求位或播放句柄；编辑器 `Stop` 同帧停止全部活动语音并从 `SceneAsset` 快照完整还原组件参数、监听器增删状态、选中态、撤销栈与脏标。

---

## 1. 模块边界、组件字段与场景持久化契约

### 1.1 Crate 职责切分与行数预算（对齐 `scripts/check-arch.py`）

所有新增与修改源码文件严格控制在单文件软上限 `<= 600` 行以内，并满足无环依赖与热路径零 `serde_json` 门禁：

| 所属 Crate | 新增／修改模块路径 | 行数预算 | 核心职责与依赖边界 |
| :--- | :--- | :---: | :--- |
| `me-audio` | 修改 `src/lib.rs`；新增 `src/{listener.rs, spatial_sync.rs}` | 各 `<= 320` 行 | 定义 `AudioListener`、`ListenerCandidate`、`ListenerResolution`、`ActiveAudioListenerState`、`sanitize_spatial_params`，复用 `compute_spatial_gain_pan` 每帧驱动活动句柄音量与声像 |
| `me-scene` | 新增 `src/{audio.rs, audio_transaction.rs}`；修改 `src/{format.rs, format/upgrade.rs, format/binary.rs}`；新增 `src/format/legacy/v{N}.rs` | 新文件各 `<= 300` 行 | 定义 `SerializedAudioListener`、`SerializedAudioSource`、场景升版、撤销事务 `AudioComponentEdit`，并在 `Stage::PostUpdate` 同步 `Camera3D.active` 与层级序至 `ActiveAudioListenerState` |
| `me-editor` | 新增 `src/{inspector_audio.rs, inspector_audio_actions.rs, headless_spatial_audio.rs}`；微调 `asset_import.rs`、`scene_ops.rs`、`tool_state.rs` | 新文件各 `<= 380` 行 | 提供 `AudioListener.enabled` 与 `AudioSource` 空间距离 Inspector 控件、编辑态非空间独占预览、`Play/Pause/Step/Stop` 会话控制及 `--nographics --verify-spatial-audio` |
| `me-player` / `me-cli` | 微调 `me-player/src/main.rs`、`me-cli/src/bench.rs` | 原文件 `<= 560` 行 | `me-player` 接入 `AudioPlugin`、`SceneAudioBridgePlugin` 与 `--headless-audio-capture`；迁移仓内 `AudioListener` 单元字面量为 `AudioListener::default()` |

---

### 1.2 组件数据结构、字段默认值与消毒规则

#### 1.2.1 `AudioListener` 与 `SerializedAudioListener`

```rust
// crates/me-audio/src/listener.rs
#[derive(Component, Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[rkyv(compare(PartialEq), derive(Debug))]
pub struct AudioListener {
    #[serde(default = "default_true")]
    pub enabled: bool,
}

impl Default for AudioListener {
    fn default() -> Self {
        Self { enabled: true }
    }
}

// crates/me-scene/src/audio.rs
pub type SerializedAudioListener = me_audio::AudioListener;
```

- **仓内既有字面量同步清单**：将 `AudioListener` 从单元结构体升级为含 `pub enabled: bool` 的具名结构体时，同步将仓内全部 5 处构造点更新为 `AudioListener::default()`：
  1. [lib.rs](file:///G:/work/github/MEgine/crates/me-audio/src/lib.rs#L322)
  2. [bench.rs](file:///G:/work/github/MEgine/crates/me-cli/src/bench.rs#L180)
  3. [tool_state.rs](file:///G:/work/github/MEgine/crates/me-editor/src/tool_state.rs#L333)（随场景快照统一备份后可移除冗余旁路数组）
  4. [scene_ops.rs](file:///G:/work/github/MEgine/crates/me-editor/src/scene_ops.rs#L340) 与 [scene_ops.rs](file:///G:/work/github/MEgine/crates/me-editor/src/scene_ops.rs#L641)

#### 1.2.2 `AudioSource` 与 `SerializedAudioSource`（对齐上游流式与混音规格）

```rust
// crates/me-scene/src/audio.rs
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[rkyv(compare(PartialEq), derive(Debug))]
pub struct SerializedAudioSource {
    #[serde(default)]
    pub clip: AudioClipRef,
    #[serde(default)]
    pub bus: AudioBus,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output_group: Option<MixerGroupRef>,
    #[serde(default = "default_one")]
    pub volume: f32,
    #[serde(default = "default_one")]
    pub pitch: f32,
    #[serde(default)]
    pub looping: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub loop_region: Option<[u64; 2]>,
    #[serde(default = "default_priority")]
    pub priority: u8,
    #[serde(default = "default_true")]
    pub play_on_awake: bool,
    #[serde(default = "default_true")]
    pub spatial: bool,
    #[serde(default = "default_min_distance")]
    pub min_distance: f32,
    #[serde(default = "default_max_distance")]
    pub max_distance: f32,
}
```

#### 1.2.3 权威字段、RON 默认值与参数消毒契约表

| 组件与字段 | Rust 类型 | 作者态 RON 默认值 | Rust `Default` 值 | 合法取值域与运行期非破坏消毒规则 |
| :--- | :--- | :---: | :---: | :--- |
| `AudioListener.enabled` | `bool` | `true` | `true` | `false` 时该组件不参与活动监听器竞选，无需禁用宿主 `SceneActive` 或同实体 `Camera3D` |
| `AudioSource.clip` / `clip_id` | `AudioClipRef` / `String` | `AudioClipRef::None` | `None` / `""` | 运行时优先解析 `clip`（`Asset { guid, path }` 或 `BuiltIn("chime" \| "beep")`）；`clip == None && !clip_id.is_empty()` 时按内存注册键回退查找 |
| `AudioSource.volume` | `f32` | `1.0` | `1.0` | `!volume.is_finite()` 回退 `1.0`；运行期钳制至 `[0.0, 2.0]`（Inspector 滑条范围 `0.0..=1.0`，数值框允许输入至 `2.0`） |
| `AudioSource.pitch` | `f32`（运行态兼容 `f64`） | `1.0` | `1.0` | `!pitch.is_finite()` 回退 `1.0`；运行期钳制至 `[0.05, 4.0]` |
| `AudioSource.looping` | `bool` | `false` | `false` | `true` 时语音到达片尾自动无缝回绕至帧 `0`（或 `loop_region`），支撑持续空间移动采样 |
| `AudioSource.play_on_awake` | `bool` | `true` | `false` | 场景新建／反序列化默认 `true`（进入 Play 或 Player 首帧自动触发）；代码直接 `AudioSource::default()` 保持 `false` 以兼容既有基准测试 |
| `AudioSource.spatial` | `bool` | `true` | `true` | `true` 启用 3D 距离衰减与立体声声像；`false` 旁路空间计算，固定输出 `(gain = volume, pan = 0.0)` |
| `AudioSource.min_distance` | `f32` | `1.0` | `1.0` | `MIN_DISTANCE_FLOOR = 0.01`，`MAX_DISTANCE_CEILING = 100_000.0`。`!is_finite()` 回退 `1.0`；运行期取 `min_d = min_distance.clamp(0.01, 100_000.0)` |
| `AudioSource.max_distance` | `f32` | `40.0` | `40.0` | `MIN_MAX_GAP = 0.01`。`!is_finite()` 回退 `40.0.max(min_d + 0.01)`；运行期取 `max_d = max_distance.clamp(min_d + 0.01, 100_000.01)` |
| `AudioSource.play_requested` | `bool`（仅运行态） | **禁止落盘** | `false` | 仅存于 ECS 运行态组件，单帧触发消费后清零，严禁写入 `.mscene.ron` 或 `.mscene.bin` |

**距离参数编辑与脏档消毒规则**：
1. **Inspector 双字段联动**：在编辑器修改 `min_distance` 时，若新值 `> max_distance - 0.01`，同一 `TransactionBatch` 同步将 `max_distance` 推高至 `min_distance + 0.01`；修改 `max_distance` 时下限锁在 `min_distance + 0.01`，支持单步 `Ctrl+Z` 原子撤销。
2. **手改 RON 脏数据容错**：若手写场景文件出现 `min_distance <= 0.0` 或 `max_distance <= min_distance`（如 `min_distance: 15.0, max_distance: 5.0`），场景加载**不报错中断**、**不置位 `scene_dirty`**；运行期 `sanitize_distance_range` 计算 `(min_d = 15.0, max_d = 15.01)` 并按实体 ID 输出 **1 次**去重告警 `AudioDiagnostic::InvalidDistanceRange`。

---

### 1.3 场景归档升版与旧场景默认契约

1. **挂载字段与零额外行**：在 [format.rs](file:///G:/work/github/MEgine/crates/me-scene/src/format.rs) 的 `EntityRecord` 末尾新增：
   ```rust
   #[serde(default, skip_serializing_if = "Option::is_none")]
   pub audio_source: Option<SerializedAudioSource>,
   #[serde(default, skip_serializing_if = "Option::is_none")]
   pub audio_listener: Option<SerializedAudioListener>,
   ```
2. **参数化版本演进（`N -> N + 1`）**：当前主线 `SCENE_SCHEMA_VERSION = 19`（`b"MSCENE19"`）。合入时读取当时最新 `N`，将 `v{N}` 解码器冻结至 `crates/me-scene/src/format/legacy/v{N}.rs`，并将 `SCENE_SCHEMA_VERSION` 升至 `N + 1`（基准 `20` / `b"MSCENE20"`）。
3. **旧场景与预制体 100% 兼容默认**：
   - 加载 `v2..=N` 的 `.mscene.ron`、`.prefab.ron` 及 `MSCENE03..MSCENE{N}` 的 `.mscene.bin` 时，`audio_source` 与 `audio_listener` 自动填充为 `None`，`scene_dirty` 保持 `false`；不含音频组件的场景重存 RON 时既有实体保持 0 行新增差异。
   - **新建场景默认监听器规则**：编辑器 [asset_import.rs](file:///G:/work/github/MEgine/crates/me-editor/src/asset_import.rs) 的 `populate_default_scene` 与 `me-player` 的 `spawn_demo` 在主相机 `MainCamera`（`Camera3D { active: true }`）上默认挂载 `AudioListener::default()`；编辑器菜单新建辅助相机 `Create -> Camera`（`Camera3D { active: false }`）**不自动附加** `AudioListener`，避免新建副相机即产生多监听器冲突。
   - **旧场景无监听器运行默认**：历史 `v2..=N` 场景未挂载 `AudioListener` 组件时，加载期**严禁**私自向相机注入未持久化的隐式组件污染层级结构，统一按 §2.4 原点回退契约确定性运行。

---

## 2. 活动监听器选择、相机变化联动与无监听器行为

### 2.1 两级全序监听器选择算法（`resolve_active_listener`）

```mermaid
flowchart TD
    A["查询全部含 (AudioListener, WorldTransform) 实体"] --> B{"hierarchy.is_active(e)<br/>且 listener.enabled == true ?"}
    B -- "否" --> X["剔除候选"]
    B -- "是" --> C{"同实体含 Camera3D<br/>且 camera.active == false ?"}
    C -- "否 (独立监听器 或 活动相机)" --> T0["归入 Tier 0 (主竞选池)"]
    C -- "是 (待命副相机)" --> T1["归入 Tier 1 (后备相机池)"]
    T0 --> D{"Tier 0 非空 ?"}
    T1 --> D
    D -- "是" --> E["按 (hierarchy_order, stable_id_or_bits) 升序取首项<br/>若 Tier 0 数量 > 1 则去重告警 MultipleActiveListeners"]
    D -- "否" --> F{"Tier 1 非空 ?"}
    F -- "是" --> G["按 (hierarchy_order, stable_id_or_bits) 升序取首项<br/>若 Tier 1 数量 > 1 则去重告警 MultipleActiveListeners"]
    F -- "否" --> H["返回 FallbackOrigin: pos=(0,0,0), right=(1,0,0)<br/>Play 态若有在播空间音源则去重告警 NoActiveListener"]
```

**确定性排序键定义**：
对每个满足 `SceneHierarchy::is_active(e) == true` 且 `listener.enabled == true` 的实体 `e`：
1. **`camera_tier(e): u8`**：若 `e` 挂载了 `Camera3D` 且 `camera.active == false`，则 `camera_tier = 1`（待命副相机层）；否则（`e` 无 `Camera3D`，或 `e` 的 `Camera3D.active == true`）`camera_tier = 0`（主活动层）。
2. **`hierarchy_order(e): u32`**：读取 `HierarchyOrder(ord)`（场景树 DFS 前序索引）；同帧刚生成尚未刷新的实体取 `u32::MAX`。
3. **`stable_id_or_bits(e): u64`**：优先取 `me_scene::scene_record_id(world, e)`，无归档 ID 时取 `e.to_bits()`，消除 `bevy_ecs` 原型表（Archetype）迁移导致的遍历乱序。
4. **右向轴提取与退化保护**：从胜出实体的列主序 `WorldTransform.matrix` 第 0 列提取 `raw_right = Vec3::new(m[0], m[1], m[2])`；若 `!raw_right.is_finite() || raw_right.length_squared() <= 1e-4`（如缩放为 `0`），回退 `Vec3::X`，否则归一化为 `raw_right.normalize()`。

---

### 2.2 多监听器选择真值表（`L-SEL-01` .. `L-SEL-10`）

| 用例编号 | 场景候选配置（按 `HierarchyOrder` 排列） | 胜出监听器 | 生效姿态来源 | 诊断告警预期 |
| :--- | :--- | :--- | :--- | :--- |
| **L-SEL-01** | `MainCamera`（`order=0, id=1, Cam(active=true), Lst(enabled=true)`） | `MainCamera` (`id=1`) | `MainCamera` `WorldTransform` | `0` 条告警 |
| **L-SEL-02** | `Cam_A`（`order=0, id=10, Cam(active=true), Lst(true)`）<br/>`Cam_B`（`order=1, id=20, Cam(active=false), Lst(true)`） | `Cam_A` (`id=10`) | Tier 0 击败 Tier 1 | **`0` 条告警**（待命副相机不误报） |
| **L-SEL-03** | 切镜后：`Cam_A`（`order=0, id=10, Cam(active=false), Lst(true)`）<br/>`Cam_B`（`order=1, id=20, Cam(active=true), Lst(true)`） | **`Cam_B` (`id=20`)** | Tier 0 跨层级序胜出 | **`0` 条告警** |
| **L-SEL-04** | `Cam_A`（`order=0, id=10, Cam(active=true), Lst(true)`）<br/>`Cam_B`（`order=1, id=20, Cam(active=true), Lst(true)`） | `Cam_A` (`id=10`) | 同属 Tier 0，`order 0 < 1` | **精确 `1` 条** `MultipleActiveListeners([10, 20])` |
| **L-SEL-05** | `MainCamera`（`order=0, id=1, Cam(active=true), Lst(enabled=false)`）<br/>`PlayerEar`（`order=3, id=30, 无 Cam, Lst(enabled=true)`） | **`PlayerEar` (`id=30`)** | `MainCamera` 继续渲染画面，`PlayerEar` 独立拾音 | `0` 条告警 |
| **L-SEL-06** | `Rig_Off`（`SceneActive(false)`）之子 `Lst_Child`（`order=1, id=11, SceneActive(true), Lst(true)`）<br/>`Lst_Backup`（`order=4, id=40, SceneActive(true), Lst(true)`） | **`Lst_Backup` (`id=40`)** | 父节点失活连带剔除 `Lst_Child` | `0` 条告警 |
| **L-SEL-07** | `BoomMic`（`order=0, id=5, 无 Cam, Lst(true)`）<br/>`MainCamera`（`order=2, id=1, Cam(active=true), Lst(true)`） | **`BoomMic` (`id=5`)** | 同属 Tier 0，`order 0 < 2` | **精确 `1` 条** `MultipleActiveListeners([5, 1])` |
| **L-SEL-08** | `Cam_A`（`order=1, id=10, Cam(active=false), Lst(true)`）<br/>`Cam_B`（`order=2, id=20, Cam(active=false), Lst(true)`），无其他监听器 | `Cam_A` (`id=10`) | Tier 0 为空，回退 Tier 1 首项 | **精确 `1` 条** `MultipleActiveListeners([10, 20])` |
| **L-SEL-09** | 同帧动态生成未赋 `HierarchyOrder` 的 `Lst_1`（`bits=101`）与 `Lst_2`（`bits=205`） | `Lst_1` (`bits=101`) | `order` 同为 `u32::MAX`，按 `bits` 升序决胜 | **精确 `1` 条** `MultipleActiveListeners` |
| **L-SEL-10** | 场景无 `AudioListener`，或全部候选 `enabled=false`／`SceneActive(false)`／已销毁 | **`FallbackOrigin`** | `pos=(0,0,0), right=(1,0,0)` | Play 态有在播空间音源时输出 **精确 `1` 条** `NoActiveListener` |

---

### 2.3 五类相机变化响应规则

1. **相机位移、偏航／俯仰／滚转与父级带动**：`Stage::PostUpdate` 严格按 `propagate_transforms_system -> collect_audio_listener_frame_system -> sync_audio_sources_system` 顺序执行。脚本、Timeline、动画或物理在当帧修改相机（或其父节点）`LocalTransform` 后，同一帧内即以更新后的 `WorldTransform` 重算距离与右向轴，**延迟固定为 `0` 帧**。
2. **多相机 `Camera3D.active` 切换**：切换主副相机 `active` 布尔位时，若两相机均挂有 `AudioListener { enabled: true }`，`camera_tier` 在当帧翻转，活动监听器立即切换至新激活相机，在播循环音源以 `10 ms` 微斜坡平滑过渡至新相机视角下的增益与声像，不断流、不重头起播。
3. **相机光学投影参数变更无关性**：修改 `Camera3D` 的 `projection`（`Perspective` / `Orthographic`）、`fov_y_degrees`、`orthographic_size`、`near`、`far`、`clear_color` 或 `pixel_perfect_2d` **绝不改变** `AudioListener` 的三维欧氏距离与声像结果。
   - *2D 正交相机 Z 偏移布设约定*：2D 场景若将正交相机置于 `z = +10.0` 而精灵置于 `z = 0.0`，三维欧氏距离包含 `|\Delta z| = 10.0` 分量；需获得平面零底距与 `±1.0` 硬极值声像的 2D 场景，应将 `AudioListener` 挂在 `z = 0.0` 的玩家／中心锚点或相机下 `local_translation = (0.0, 0.0, -10.0)` 的子节点上。
4. **移除 `Camera3D` 组件 vs 销毁相机实体**：
   - 仅从实体移除 `Camera3D` 组件而保留 `AudioListener { enabled: true }` 时，该实体自动转为独立监听器（`camera_active = None`，仍属 Tier 0），继续在原位拾音。
   - 销毁整个相机实体或移除其 `AudioListener` 组件时，立即按 §2.1 重新选举下一顺位监听器；若无剩余候选则转入 §2.4 原点回退。
5. **编辑器 `Scene View` 漫游相机严格物理隔离**：编辑器 `EditorState::scene_camera_pose()` 独立服务于编辑视口渲染，任何时刻（含 Play 模式下切回 Scene 页签自由漫游观察）**严禁**覆盖或混入 ECS `ActiveAudioListenerState`。

---

### 2.4 无监听器与监听器删除行为契约

1. **零中断降级**：当活动监听器在播放途中被删除（`remove::<AudioListener>()` 或 `despawn`）、禁用（`enabled = false`）或失活（`SceneActive(false)`），且无其他候选监听器接替时：
   - `ActiveAudioListenerState` 同帧切换为 `ListenerResolution::FallbackOrigin { pos: Vec3::ZERO, right: Vec3::X }`；
   - 所有在播语音保持 `PlaybackState::Playing` 且采样游标连续推进，严禁强停语音、严禁抛出未捕获错误；
   - 空间音源（`spatial == true`）以 `(Vec3::ZERO, Vec3::X)` 计算衰减与声像；非空间音源（`spatial == false`）始终输出 `(gain = volume, pan = 0.0)`。
2. **去重诊断与自动恢复**：
   - 状态由“有监听器”变为 `FallbackOrigin`（或进入 Play 首帧即处于 `FallbackOrigin`）且存在至少 `1` 路在播空间音源时，发射 `1` 次 `AudioDiagnostic::NoActiveListener` 告警；维持无监听器状态期间不重复刷屏。
   - 一旦后续帧重新生成、撤销恢复或重新启用任意合法 `AudioListener`，当帧立即接管拾音并重置无监听器告警锁存器。

---

## 3. 距离衰减、立体声声像复用与运行态同步契约

### 3.1 既有空间核函数核对与非有限值防护

核对 [lib.rs](file:///G:/work/github/MEgine/crates/me-audio/src/lib.rs#L187-L220) 现有实现，保持核心数学公式完全不变：

1. **距离与分段线性逆距离增益**：
   $$\Delta = \mathbf{p}_{\text{src}} - \mathbf{p}_{\text{lst}}, \quad d = \|\Delta\|_2, \quad d_{\min} = \max(\text{min\_dist}, 0.01), \quad d_{\max} = \max(\text{max\_dist}, d_{\min} + 0.01)$$
   $$G_{\text{spatial}}(d) = \begin{cases} 1.0, & d \le d_{\min} \\ 0.0, & d \ge d_{\max} \\ 1.0 - \dfrac{d - d_{\min}}{d_{\max} - d_{\min}}, & d_{\min} < d < d_{\max} \end{cases}$$
2. **右向轴投影声像与重合点防 `NaN` 死区**：
   $$\text{pan} = \begin{cases} \operatorname{clamp}\!\left(\dfrac{\Delta}{d} \cdot \operatorname{normalize\_or\_zero}(\mathbf{r}_{\text{lst}}),\; -1.0,\; +1.0\right), & d > 10^{-4} \\ 0.0, & d \le 10^{-4} \end{cases}$$
3. **非有限输入消毒外衣（`evaluate_source_spatial`）**：调用 `compute_spatial_gain_pan` 前执行：
   - 若 `source_pos` 任一分量 `!is_finite()`，回退至 `listener_pos`（使 $d = 0 \implies G_{\text{spatial}} = 1.0,\; \text{pan} = 0.0$，杜绝 `NaN` 传入混音器）；
   - `min_dist` 与 `max_dist` 先经 §1.2.3 `sanitize_distance_range` 钳制至有限区间 `[0.01, 100_000.01]`，消除 `f32::INFINITY - f32::INFINITY = NaN` 边界隐患。

---

### 3.2 `kira 0.12.6` 分贝转换与恒功率立体声输出定律

核对离线锁表 `kira 0.12.6` 源码（`decibels.rs`、`frame.rs`、`static_sound/sound.rs`、`parameter.rs`），单源有效线性增益 $G_{\text{eff}} = (\text{spatial} \;?\; G_{\text{spatial}} \cdot V : V)$（其中 $V = \operatorname{clamp}(\text{volume}, 0.0, 2.0)$）与有效声像 $P_{\text{eff}} = (\text{spatial} \;?\; \text{pan} : 0.0)$ 到底层双声道样本 $(y_L, y_R)$ 的精确变换链如下：

1. **线性增益转分贝与 Kira `-60 dB` 静音门限**：
   $$\text{dB}(G_{\text{eff}}) = \begin{cases} -80.0, & G_{\text{eff}} \le 10^{-4} \\ 20 \log_{10}(G_{\text{eff}}), & G_{\text{eff}} > 10^{-4} \end{cases}, \qquad A(\text{dB}) = \begin{cases} 1.0, & \text{dB} = 0.0 \\ 0.0, & \text{dB} \le -60.0 \;\text{（即 } G_{\text{eff}} \le 10^{-3}\text{）} \\ 10^{\text{dB}/20}, & \text{otherwise} \end{cases}$$
2. **恒功率立体声声像因子（`Frame::panned`）**：设 $p = \operatorname{clamp}(P_{\text{eff}}, -1.0, +1.0)$，$m = 0.5 \times (p + 1.0) \in [0.0, 1.0]$：
   $$K_L(p) = \begin{cases} 1.0, & p = 0.0 \\ \sqrt{2(1 - m)} = \sqrt{1 - p}, & p \neq 0.0 \end{cases}, \qquad K_R(p) = \begin{cases} 1.0, & p = 0.0 \\ \sqrt{2m} = \sqrt{1 + p}, & p \neq 0.0 \end{cases}$$
   满足恒功率不变量 $K_L(p)^2 + K_R(p)^2 \equiv 2.0$：居中 $p = 0.0$ 时 $(K_L, K_R) = (1.0, 1.0)$；极左 $p = -1.0$ 时 $(K_L, K_R) = (\sqrt{2}, 0.0)$；极右 $p = +1.0$ 时 $(K_L, K_R) = (0.0, \sqrt{2})$。
3. **单声道／对称源样本 $(s, s)$ 的稳态输出样本**：
   $$y_L = s \cdot A\bigl(\text{dB}(G_{\text{eff}})\bigr) \cdot K_L(P_{\text{eff}}), \qquad y_R = s \cdot A\bigl(\text{dB}(G_{\text{eff}})\bigr) \cdot K_R(P_{\text{eff}})$$

---

### 3.3 每帧空间同步、`10 ms` 微斜坡收敛与双端会话生命周期

1. **每帧句柄缓存与死区更新**：
   - `AudioEngine` 为每个活动音源维护 `ActiveVoiceEntry { entity, handle, last_gain_eff, last_pan_eff, last_pitch, is_spatial }`。
   - 每帧 `Stage::PostUpdate` 对所有 `Playing`／`Paused` 语音重算 `(gain_eff, pan_eff, pitch)`：仅当 `|gain_eff - last_gain_eff| > 1e-4` 时下发 `handle.set_volume(Decibels(db), Tween::default())`，仅当 `|pan_eff - last_pan_eff| > 1e-4` 时下发 `handle.set_panning(Panning(pan_eff), Tween::default())`。
   - **块级收敛窗口**：`Tween::default()` 时长为 `10 ms`（`48_000 Hz` 下为 `480` 采样帧）。Kira 内部混音块大小为 `128` 帧，前 `4` 块 `[0..512)` 完成无咔哒平滑插值；单个 `60 Hz` 逻辑帧（`800` 采样帧 = `16.667 ms`）的尾部窗口 **`[512..800)`（共 `288` 帧）已 100% 到达精确目标稳态值**。
2. **宿主失活／移除清理与远界保活区分**：
   - 若音源实体被销毁、`!SceneHierarchy::is_active(source_entity)` 或 `AudioSource` 组件被移除，当帧立即 `stop` 并回收语音句柄；
   - 若音源实体仍处于激活态，仅因位移使 `dist >= max_distance`（`gain_eff == 0.0`），**严禁销毁句柄**，保留游标持续推进。
3. **Editor `Edit / Preview / Play / Pause / Step / Stop` 行为**：
   - **编辑态（`Edit`）**：不执行 `play_on_awake`；Inspector `Preview` 按钮在独占预览槽以非空间模式（`gain = volume`, `pan = 0.0`）试听，不置脏场景，切换选中或进入 `Play` 时自动关停。
   - **进入 `Play`**：先拍摄 `SceneAsset` 快照，再初始化音频会话并对所有激活且 `play_on_awake == true` 的 `AudioSource` 按当帧解析出的活动监听器姿态直接以精确初始 `(Decibels(db), Panning(pan))` 起播（首帧起播零过渡滞后）。
   - **`Pause / Step / Resume`**：`Pause` 冻结活动语音游标；`Step` 精确推进 `1` 个固定步（`fixed_dt = 1/60 s` 即 `800` 采样帧）后重新冻结；`Resume` 恢复续播。
   - **退出 `Stop`**：同帧停止并清空全部活动语音句柄，从编辑态快照完整还原所有实体的 `LocalTransform`、`AudioSource` 距离／音量参数、`Camera3D.active`、`AudioListener` 存在性与 `enabled` 状态、选中实体、撤销栈及 `scene_dirty`。

---

## 4. 原创可测空间音频夹具、采样真值表与验收规程

### 4.1 夹具目录与 `.meta` 侧车规范

夹具统一置于 `assets/spatial-audio-mvp/`，所有受支持资产与 `.meta` 侧车成对纳入版本并通过 `npm run check:asset-meta`：

- `assets/spatial-audio-mvp/audio/sfx_beacon_tone.wav` 及 `sfx_beacon_tone.wav.meta`（`schema_version: 2, importer: Audio`）
- `assets/spatial-audio-mvp/scenes/SpatialArena.mscene.ron`

### 4.2 原创整周期基准音 `sfx_beacon_tone.wav` 与场景拓扑

1. **音频波形数学规格（`64` 样本精确整周期，零量化误差峰值）**：
   - 格式：标准 RIFF PCM `.wav`，采样率 $F_s = 48\,000\text{ Hz}$，单声道 `1 ch`（加载为对称 `Frame::from_mono(s)`），`16-bit Signed LE`，总帧数 **$N = 9\,600$ 帧**（精确 `0.200000 s` = `150` 个完整周期，文件大小 `19_244 B`）。
   - 合成公式（$f_0 = 750.0\text{ Hz}$，周期 $T_0 = 48\,000 / 750 = 64$ 帧，$n \in [0, 9\,599]$）：
     $$x(n) = 0.5 \sin\!\left(\frac{2\pi n}{64}\right), \quad q(n) = \operatorname{clamp}\bigl(\operatorname{round}(32768.0 \cdot x(n)), -32768, 32767\bigr) \in \text{i16}, \quad s(n) = \frac{\text{f32}(q(n))}{32768.0}$$
   - 单周期关键样本真值：$n = 0 \mapsto (0, 0.0)$；$n = 8 \mapsto (+11585, +0.35354614)$；$n = 16 \mapsto (+16384, +0.50000000)$；$n = 32 \mapsto (0, 0.0)$；$n = 48 \mapsto (-16384, -0.50000000)$；$n = 63 \mapsto (-1606, -0.04901123)$；任意连续 `64` 帧整周期有效值 $\text{RMS}_0 = 0.35355226$。
   - **稳态采样测量窗口**：每个 `1/60 s`（`800` 帧）推进步内，取尾部整周期窗口 **`frames[512..768)`**（`256` 帧 = `4` 个完整 `64` 帧周期，位于 `10 ms` Tween 完全收敛之后）统计左右声道最大绝对值 $(\text{peak}_L, \text{peak}_R)$ 与均方根 $(\text{rms}_L, \text{rms}_R)$，断言容差 `<= 1.5e-3`。

2. **`SpatialArena.mscene.ron` 初始实体配置**：
   - `Cam_West`（`stable_id = 10, order = 0`）：`translation = (-10.0, 0.0, 0.0)`，`rotation = Identity`，`Camera3D { active: true }`，`AudioListener { enabled: true }`。
   - `Cam_East`（`stable_id = 20, order = 1`）：`translation = (10.0, 0.0, 0.0)`，`rotation = Identity`，`Camera3D { active: false }`，`AudioListener { enabled: true }`。
   - `BoomMic_Center`（`stable_id = 30, order = 2`）：`translation = (0.0, 0.0, 5.0)`，`rotation = Identity`，无 `Camera3D`，`AudioListener { enabled: false }`。
   - `Emitter_Beacon`（`stable_id = 100, order = 3`）：引用 `sfx_beacon_tone.wav`，`volume = 1.0, pitch = 1.0, looping = true, play_on_awake = true, spatial = true, min_distance = 2.0, max_distance = 22.0`，初始 `translation = (-6.0, 0.0, 0.0)`。
   - `Emitter_UiFlat`（`stable_id = 101, order = 4`）：引用 `sfx_beacon_tone.wav`，`volume = 0.8, pitch = 1.0, looping = false, play_on_awake = false, spatial = false, min_distance = 2.0, max_distance = 22.0`，`translation = (100.0, 0.0, 0.0)`。

---

### 4.3 空间移动、旋转、远近边界、切换与删除采样真值总表（`SP-01` .. `SP-05`）

以下真值均基于 `48_000 Hz` `HeadlessAudioBackend` 混音输出及 `sfx_beacon_tone.wav`（正峰值 `0.500000`，周期 `RMS = 0.353552`）经 IEEE-754 `f32` 精确验算：

| 用例与步骤 | 活动监听器姿态 `(pos, right)` | 音源位置 / 参数状态 | 距离 $d$ | 有效增益 $G_{\text{eff}}$ (`dB`) | 有效声像 $P_{\text{eff}}$ | 稳态峰值 `(peak_L, peak_R)` | 稳态有效值 `(rms_L, rms_R)` |
| :--- | :--- | :--- | :---: | :---: | :---: | :---: | :---: |
| **SP-01a 极左** | `(0,0,0)`, `(+1,0,0)` | `(-6, 0, 0)` | `6.00` | `0.8000` (`-1.938`) | `-1.0000` | `(0.565685, 0.000000)` | `(0.399999, 0.000000)` |
| **SP-01b 左前** | `(0,0,0)`, `(+1,0,0)` | `(-3, 0, -4)` | `5.00` | `0.8500` (`-1.412`) | `-0.6000` | `(0.537587, 0.268794)` | `(0.380130, 0.190065)` |
| **SP-01c 正前居中** | `(0,0,0)`, `(+1,0,0)` | `(0, 0, -5)` | `5.00` | `0.8500` (`-1.412`) | `+0.0000` | `(0.425000, 0.425000)` | `(0.300519, 0.300519)` |
| **SP-01d 右前** | `(0,0,0)`, `(+1,0,0)` | `(+3, 0, -4)` | `5.00` | `0.8500` (`-1.412`) | `+0.6000` | `(0.268794, 0.537587)` | `(0.190065, 0.380130)` |
| **SP-01e 极右** | `(0,0,0)`, `(+1,0,0)` | `(+6, 0, 0)` | `6.00` | `0.8000` (`-1.938`) | `+1.0000` | `(0.000000, 0.565685)` | `(0.000000, 0.399999)` |
| **SP-01f 重合死区** | `(0,0,0)`, `(+1,0,0)` | `(0, 0, 0)`（$d \le 10^{-4}$） | `0.00` | `1.0000` (`0.000`) | `+0.0000` | `(0.500000, 0.500000)` | `(0.353552, 0.353552)` |
| **SP-02a 偏航 `0°`** | `(0,0,0)`, `(+1,0,0)` | 固定 `(+6, 0, 0)` | `6.00` | `0.8000` (`-1.938`) | `+1.0000` | `(0.000000, 0.565685)` | `(0.000000, 0.399999)` |
| **SP-02b 偏航 `+90°`** | `(0,0,0)`, `(0,0,-1)` | 固定 `(+6, 0, 0)`（转至脑后） | `6.00` | `0.8000` (`-1.938`) | `+0.0000` | `(0.400000, 0.400000)` | `(0.282842, 0.282842)` |
| **SP-02c 偏航 `+180°`** | `(0,0,0)`, `(-1,0,0)` | 固定 `(+6, 0, 0)`（声像反相至左耳） | `6.00` | `0.8000` (`-1.938`) | `-1.0000` | `(0.565685, 0.000000)` | `(0.399999, 0.000000)` |
| **SP-02d 偏航 `-90°`** | `(0,0,0)`, `(0,0,+1)` | 固定 `(+6, 0, 0)`（转至正前） | `6.00` | `0.8000` (`-1.938`) | `+0.0000` | `(0.400000, 0.400000)` | `(0.282842, 0.282842)` |
| **SP-03a 近界内钳制** | `(0,0,0)`, `(+1,0,0)` | `(+0.5, 0, 0)`（$< d_{\min}=2$） | `0.50` | `1.0000` (`0.000`) | `+1.0000` | `(0.000000, 0.707107)` | `(0.000000, 0.499998)` |
| **SP-03b 近界临界点** | `(0,0,0)`, `(+1,0,0)` | `(+2.0, 0, 0)`（$= d_{\min}$） | `2.00` | `1.0000` (`0.000`) | `+1.0000` | `(0.000000, 0.707107)` | `(0.000000, 0.499998)` |
| **SP-03c 衰减中点** | `(0,0,0)`, `(+1,0,0)` | `(+12.0, 0, 0)` | `12.00` | `0.5000` (`-6.021`) | `+1.0000` | `(0.000000, 0.353553)` | `(0.000000, 0.249999)` |
| **SP-03d 远界临界点** | `(0,0,0)`, `(+1,0,0)` | `(+22.0, 0, 0)`（$= d_{\max}$，保持 `Playing`） | `22.00` | `0.0000` (`-80.000`) | `+1.0000` | `(0.000000, 0.000000)` | `(0.000000, 0.000000)` |
| **SP-03e 远界外静音** | `(0,0,0)`, `(+1,0,0)` | `(+35.0, 0, 0)`（游标继续推进） | `35.00` | `0.0000` (`-80.000`) | `+1.0000` | `(0.000000, 0.000000)` | `(0.000000, 0.000000)` |
| **SP-03f 远界重入恢复** | `(0,0,0)`, `(+1,0,0)` | 移回 `(+7.0, 0, 0)`（零重播无缝恢复） | `7.00` | `0.7500` (`-2.499`) | `+1.0000` | `(0.000000, 0.530330)` | `(0.000000, 0.374999)` |
| **SP-03g 非空间旁路** | `(0,0,0)`, `(+1,0,0)` | `Emitter_UiFlat` `(100,0,0), spatial=false, vol=0.8` | `100.00` | `0.8000` (`-1.938`) | `+0.0000` | `(0.400000, 0.400000)` | `(0.282842, 0.282842)` |
| **SP-04a 初始西相机** | `Cam_West (-10,0,0)` | 音源置于 `(0, 0, 0)` | `10.00` | `0.6000` (`-4.437`) | `+1.0000` | `(0.000000, 0.424264)` | `(0.000000, 0.299999)` |
| **SP-04b 切至东相机** | `Cam_East (+10,0,0)` | `Cam_West.active=false, Cam_East.active=true` | `10.00` | `0.6000` (`-4.437`) | `-1.0000` | `(0.424264, 0.000000)` | `(0.299999, 0.000000)` |
| **SP-04c 切独立吊麦** | `BoomMic (0,0,5)` | `Cam_East.lst=false, BoomMic.lst=true` | `5.00` | `0.8500` (`-1.412`) | `+0.0000` | `(0.425000, 0.425000)` | `(0.300519, 0.300519)` |
| **SP-05a 删除前** | `Cam_East (+10,0,0)` | 仅 `Cam_East` 有效，音源置于 `(+6,0,0)` | `4.00` | `0.9000` (`-0.915`) | `-1.0000` | `(0.636396, 0.000000)` | `(0.449999, 0.000000)` |
| **SP-05b 删除监听器** | **`FallbackOrigin (0,0,0)`** | 移除／销毁 `Cam_East` 监听器（单次 `NoActiveListener`） | `6.00` | `0.8000` (`-1.938`) | `+1.0000` | `(0.000000, 0.565685)` | `(0.000000, 0.399999)` |
| **SP-05c 新建恢复** | `NewLst (+6,0,5)` | 动态生成新 `AudioListener` 于 `(+6,0,5)` | `5.00` | `0.8500` (`-1.412`) | `+0.0000` | `(0.425000, 0.425000)` | `(0.300519, 0.300519)` |

---

### 4.4 `SP-06` 持久化往返、旧档加载与 `Play / Pause / Step / Stop` 真值表

| 阶段步骤 | 操作描述 | 状态与数据完整性硬断言 |
| :--- | :--- | :--- |
| **1. 编辑态加载与归档往返** | 打开 `SpatialArena.mscene.ron`，另存为 `.mscene.ron` 与 `.mscene.bin` 后重新加载；同时加载 `v2..v19` 历史场景夹具 | 新场景 `min_distance=2.0, max_distance=22.0, spatial=true, enabled` 往返完全一致；历史场景 `audio_source == None && audio_listener == None`、`scene_dirty == false`；编辑态 `active_voice_count == 0` |
| **2. 编辑态 Preview 隔离** | 选中 `Emitter_Beacon`（位于 `(-6, 0, 0)`）点击 Inspector `Preview` | 独占预览以居中 `pan = 0.0` 输出（`peak_L == peak_R == 0.500000`），`scene_dirty == false`，`TransactionLog` 零新增记录 |
| **3. 进入 Play 与运行期变更** | 点击顶栏 `Play`：自动关停编辑预览，触发 `Emitter_Beacon` `play_on_awake`；运行中将音源移至 `(+12, 0, 0)`、改 `min_distance = 4.0`、切换 `Cam_West -> Cam_East` 并删除 `Cam_West` 的 `AudioListener` | `Play` 首帧 `active_voice_count == 1`；运行期修改实时驱动输出样本与监听器切换 |
| **4. Pause 与单帧 Step** | 点击 `Pause` 推进空转，再点击 `Step` 单步执行 1 次 | `Pause` 期间语音游标增量 `== 0`；`Step` 精确推进 `800` 采样帧（`1/60 s`）后恢复冻结 |
| **5. 退出 Stop 完整还原** | 点击顶栏 `Stop` 返回编辑态 | 同帧 `active_voice_count == 0`；`Emitter_Beacon` 位置恢复 `(-6.0, 0.0, 0.0)`、`min_distance == 2.0`；`Cam_West.camera.active == true` 且 `Cam_West` 的 `AudioListener { enabled: true }` 完整复原；选中实体、撤销栈与 `scene_dirty == false` 100% 恢复 |

---

### 4.5 实现阶段定向检查与批次后台验收规程

实现任务交付时遵循 [AGENTS.md](file:///G:/work/github/MEgine/AGENTS.md)“逐任务提交，按批次测试”规则，所有临时验证日志与采样回执统一写入 `tmp/docs-artifacts/spatial-audio/` 并在临时暂存验证后清理测试工作目录：

1. **单任务快速检查命令**：
   ```powershell
   python scripts/check-arch.py
   npm run check:asset-meta
   cargo test --offline -p me-audio -p me-scene
   ```
2. **批次合并双端无窗口验收命令（`--nographics`，零前台弹窗、零残留进程）**：
   ```powershell
   $outDir = "tmp/docs-artifacts/spatial-audio"
   New-Item -ItemType Directory -Force -Path $outDir | Out-Null
   cargo run --offline -p me-editor -- --nographics --verify-spatial-audio "$outDir/editor-spatial-report.ron"
   cargo run --offline -p me-player -- --project assets/spatial-audio-mvp --scene scenes/SpatialArena.mscene.ron --frames 30 --headless-audio-capture "$outDir/player-capture.ron"
   ```
   验收通过判据：双端进程退出码均为 `0`，`L-SEL-01..L-SEL-10` 与 `SP-01..SP-06` 全部断言通过，稳态窗口 `frames[512..768)` 的 `(peak_L, peak_R, rms_L, rms_R)` 与 §4.3 真值误差 `<= 1.5e-3`，且 `Stop` 后零残留活动语音与零文件句柄占用。
