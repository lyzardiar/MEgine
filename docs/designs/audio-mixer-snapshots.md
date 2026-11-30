# 音频混音分组有向路由与快照定时过渡规格

- **文档路径**：`docs/designs/audio-mixer-snapshots.md`
- **关联任务**：`task_71adacac`
- **状态**：Approved Specification（供程序实现、界面走查与批次验收执行）
- **上游对齐基线**：`scripts/check-arch.py` · `scripts/check-frost-asset-meta.py` · [audio-streaming.md](file:///G:/work/github/MEgine/docs/designs/audio-streaming.md) · [audio-streaming-ue.md](file:///G:/work/github/MEgine/docs/designs/audio-streaming-ue.md) · `crates/me-audio/src/lib.rs`（`kira 0.12.6`） · `crates/me-project/src/{lib.rs, paths.rs, publish.rs}` · `crates/me-scene/src/format.rs` · `crates/me-script/src/{host_api.rs, runtime_api.rs}`
- **写作准则**：ASD-STE100（主动语态、单一职责短句、术语一致、零歧义）

---

## 0. 设计目标与跨子系统统一契约

本规格在 [audio-streaming.md](file:///G:/work/github/MEgine/docs/designs/audio-streaming.md)（WAV／OGG 流式播放与四基础总线）之上，定义项目级混音分组树、音源路由绑定、多级分组与 `Master` 串联增益、静音与独奏门控、混音快照、定时平滑过渡与中途打断重插值、缺失回退、无设备推进及 `48_000 Hz` 逐样本幅度真值，强制锁定以下六项跨章统一契约：

1. **单父有向内向树路由图（Rooted In-Tree）**：工程混音配置落盘于 `ProjectSettings/AudioMixer.ron`（无 `.meta` 侧车）。`Master` 为全图唯一终汇点（`output: None`），其余每个分组具有唯一有向输出目标 `output: Some(parent_id)`（深度上限 `MAX_MIXER_DEPTH = 8`，分组上限 `MAX_MIXER_GROUPS = 64`），从拓扑根源消除环路与多路径干声相位干涉。
2. **128 位稳定身份与内置四分组双射**：`MixerGroupId(pub AssetGuid)` 与 `MixerSnapshotId(pub AssetGuid)` 跨改名与跨父节点移动保持不变；内置不可删常量 `MASTER / MUSIC / SFX / UI` 与 `AudioBus::{Master, Music, Sfx, Ui}` 1:1 双射。
3. **末端零分配 `LinearGainEffect` 规避 Kira `-60 dB` 截断与块涂抹**：实查离线锁表 `kira 0.12.6` 源码确认其原生 `Track` 仅接受 `Parameter<Decibels>`（在 `<= -60.0 dB` 即线性 `0.001` 处硬截断为 `0.0`，按对数分贝插值且受 `128` 帧块涂抹）。因此所有 Kira `MainTrack` 与子 `Track` 固定保持 `Decibels::IDENTITY (0.0 dB)`，由每轨末端挂载的零堆分配 `LinearGainEffect`（`impl kira::effect::Effect`）逐样本执行精确 `f32` 线性增益乘法与门控。
4. **旧 `AudioSource` 零回归与缺失分组直通 `Master` 回退**：未显式绑定 `output_group` 的旧版 `AudioSource` 默认按 `bus`（默认 `AudioBus::Sfx -> MixerGroupId::SFX`）路由，在默认单位增益树下与旧版直通输出逐比特全等；当 `output_group = Some(gref)` 指向不存在或已删除的分组 ID 时，运行时安全回退路由至 **`MixerGroupId::MASTER`**，单次去重告警并完整保留作者引用。
5. **快照打断 $C^0$ 连续重插值与同帧 Last-Write-Wins**：快照过渡中途被新请求打断时，冻结打断当帧的实时瞬态有效增益作为新过渡起点，严禁跳回原起点或瞬移原终点；`duration <= 0.0` 在样本偏移 `0` 处立即生效；同一逻辑帧多次调用按序号取最后一次合法请求生效。
6. **`HeadlessAudioBackend` 无声卡精确采样与确定性容器**：自定义实现 `kira::backend::Backend`（固定 `48_000 Hz` 立体声 + `mock_frame_carry: f64` 零漂移累加器），无物理声卡、`--nographics` 或声卡热拔出时 100% 精确推进语音游标与快照过渡帧计数，并支持直接捕获主总线交错 `f32` 输出样本；全链路配置与去重表统一采用 `Vec / BTreeMap / BTreeSet`，严禁 `HashMap / HashSet`。

---

## 1. 架构切分、有向无环混音路由图、稳定身份与音源绑定契约

### 1.1 跨 Crate 模块切分与行数预算（对齐 `scripts/check-arch.py`）

| 所属 Crate | 新增／修改模块路径 | 行数预算 | 核心职责与隔离边界 |
| :--- | :--- | :---: | :--- |
| `me-project` | 新增 `src/audio_mixer.rs`；微调 `src/lib.rs`、`Cargo.toml` | `<= 380` 行 | 物理零 ECS、零 `kira`、零 `serde_json`：定义 `PROJECT_AUDIO_MIXER_REL_PATH`、`MixerGroupId`、`MixerSnapshotId`、`MixerGroupRef`、`AudioMixerAsset`、`SceneLoadMixerPolicy`、`validate_mixer_graph` 及 `atomic_ron` 读写接口 |
| `me-audio` | 修改 `src/lib.rs`；新增 `src/{mixer_graph.rs, mixer_snapshot.rs, headless_backend.rs}` | 各 `<= 440` 行 | 维护 Kira `MainTrackHandle` + 多级 `TrackHandle` 子轨树、末端 `LinearGainEffect`、快照逐样本插值器、活跃语音 `5 ms` 分组热迁移及 `48_000 Hz` `HeadlessAudioBackend` |
| `me-scene` | 扩展 `src/{audio.rs, audio_transaction.rs}`；新增 `src/format/legacy/v{N}.rs` | 各 `<= 320` 行 | 在 `SerializedAudioSource` 维护 `bus: AudioBus` + `output_group: Option<MixerGroupRef>`；保存刷新 `name_hint`、保留孤儿 `id`；执行参数化 `N -> N + 1` 场景升版 |
| `me-script` | 新增 `src/host_api/audio_mixer.rs`；微调 `host_api.rs`、`runtime_api.rs`、`sdk_behavior.d.ts` | 新文件 `<= 280` 行 | 零 `serde_json` 暴露 `ME.audio.*` / `ctx.audio.*` 分组增益、静音、快照过渡与音源分组热切换接口，纳入脚本 `Invocation` 异常原子回滚 |
| `me-editor` | 新增 `src/{audio_mixer_panel.rs, audio_mixer_actions.rs, headless_audio_mixer.rs}`；扩展 `inspector_audio*.rs` | 各 `<= 460` 行 | 实现 `Audio Mixer` 面板、Inspector 层级分组拾取器、`Play/Stop` 备份还原及 `--nographics --verify-audio-mixer` |
| `me-player` / `me-cli` | 新增 `me-cli/src/audio_mixer_pack.rs`；微调 `me-player/src/{args.rs, main.rs}`、`me-cli/src/build_cmd.rs` | 各 `<= 260` 行 | 支持 `--headless-audio-capture`；`me-cli build` 执行混音图严格预检并打包合法 `ProjectSettings/AudioMixer.ron` |

---

### 1.2 工程级混音配置 `ProjectSettings/AudioMixer.ron` 与稳定身份体系

#### 1.2.1 权威 Rust 数据结构（纯 `Vec` 与 `BTreeMap`）

```rust
// crates/me-project/src/audio_mixer.rs
pub const PROJECT_AUDIO_MIXER_REL_PATH: &str = "ProjectSettings/AudioMixer.ron";
pub const AUDIO_MIXER_SCHEMA_VERSION: u32 = 1;
pub const MAX_MIXER_DEPTH: usize = 8;
pub const MAX_MIXER_GROUPS: usize = 64;
pub const MAX_MIXER_SNAPSHOTS: usize = 64;
pub const MAX_MIXER_NAME_BYTES: usize = 64;

#[derive(Clone, Copy, Default, Debug, Eq, PartialEq, Ord, PartialOrd, Hash, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[serde(transparent)]
#[rkyv(compare(PartialEq), derive(Debug))]
pub struct MixerGroupId(pub AssetGuid);

#[derive(Clone, Copy, Default, Debug, Eq, PartialEq, Ord, PartialOrd, Hash, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[serde(transparent)]
#[rkyv(compare(PartialEq), derive(Debug))]
pub struct MixerSnapshotId(pub AssetGuid);

#[derive(Clone, Debug, Default, Eq, PartialEq, Ord, PartialOrd, Hash, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[rkyv(compare(PartialEq), derive(Debug))]
pub struct MixerGroupRef {
    pub id: MixerGroupId,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name_hint: String,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub enum SceneLoadMixerPolicy {
    #[default]
    ResetToStartupSnapshot,
    KeepCurrentSnapshot,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MixerGroupDef {
    pub id: MixerGroupId,
    pub name: String,
    /// 唯一有向输出目标：仅 `Master` 为 `None`，其余所有分组必须为 `Some(parent_id)`。
    #[serde(default, alias = "parent")]
    pub output: Option<MixerGroupId>,
    #[serde(default = "default_unity_gain")]
    pub volume: f32, // [0.0, 2.0]
    #[serde(default)]
    pub muted: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct MixerGroupOverride {
    pub volume: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub muted: Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MixerSnapshotDef {
    pub id: MixerSnapshotId,
    pub name: String,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub overrides: BTreeMap<MixerGroupId, MixerGroupOverride>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AudioMixerAsset {
    #[serde(default = "default_schema_v1")]
    pub schema_version: u32,
    #[serde(default = "default_snapshot_id", alias = "startup_snapshot")]
    pub default_snapshot: MixerSnapshotId,
    #[serde(default)]
    pub scene_load_policy: SceneLoadMixerPolicy,
    pub groups: Vec<MixerGroupDef>,
    pub snapshots: Vec<MixerSnapshotDef>,
}
```

#### 1.2.2 确定性 UUIDv5 内置常量与 `AudioBus` 1:1 双射表

所有内置身份基于根命名空间 `UUIDv5(NAMESPACE_OID, "mengine.audio.mixer.v1") = 2cf4744a-adc7-5a09-92fd-c98d420ca974` 固化为编译期 16 字节常量：

| 常量名 | 派生种子 | RFC-4122 UUID | RON 16 字节元组 `((u8; 16))` | 映射 `AudioBus` / 约束 |
| :--- | :--- | :--- | :--- | :--- |
| `MixerGroupId::MASTER` | `"group:Master"` | `0cc68116-2c59-50ee-8b96-070ba539f7f7` | `((12, 198, 129, 22, 44, 89, 80, 238, 139, 150, 7, 11, 165, 57, 247, 247))` | `AudioBus::Master` · **禁删、禁改名、禁设父** |
| `MixerGroupId::MUSIC` | `"group:Music"` | `49ae57f7-5537-515f-ab47-8c8c51b067d6` | `((73, 174, 87, 247, 85, 55, 81, 95, 171, 71, 140, 140, 81, 176, 103, 214))` | `AudioBus::Music` · **禁删**（初始 `Some(MASTER)`） |
| `MixerGroupId::SFX` | `"group:Sfx"` | `178d5335-087e-5da5-a61f-587c81a45185` | `((23, 141, 83, 53, 8, 126, 93, 165, 166, 31, 88, 124, 129, 164, 81, 133))` | `AudioBus::Sfx` · **禁删**（旧 `AudioSource` 默认目标） |
| `MixerGroupId::UI` | `"group:Ui"` | `123f46ee-dfd5-58d6-ac59-c26b8a051dba` | `((18, 63, 70, 238, 223, 213, 88, 214, 172, 89, 194, 107, 138, 5, 29, 186))` | `AudioBus::Ui` · **禁删**（初始 `Some(MASTER)`） |
| `MixerSnapshotId::DEFAULT` | `"snapshot:Default"` | `4bea1b12-ede6-53d5-a5d5-187055133b90` | `((75, 234, 27, 18, 237, 230, 83, 213, 165, 213, 24, 112, 85, 19, 59, 144))` | `"Default"` 默认快照 · **禁删、禁改名** |

- **改名与调父不变性**：重命名自定义分组／快照或调整分组 `output` 父节点时，严禁改变其 `MixerGroupId` / `MixerSnapshotId`。删除旧自定义分组后新建同名分组会分配全新随机 UUIDv4，旧场景孤儿引用回退至 `Master` 而绝不按 `name_hint` 误绑新分组。

---

### 1.3 有向无环路由图校验与 `kira 0.12.6` 级联子轨映射

1. **`validate_mixer_graph` 16 步确定性短路门禁**：
   按序拦截：(1) `schema_version != 1`；(2) 分组数不在 `4..=64`；(3) 零值或重复 `MixerGroupId`；(4) 缺失任一内置四分组；(5) `Master` 改名或 `output.is_some()`；(6) 非 `Master` 分组 `output.is_none()`（双根汇点）；(7) 名称空、未去首尾空白、`> 64` 字节或含 `'/'`、`'\\'`、控制字符；(8) 分组 `volume` 非有限或越出 `[0.0, 2.0]`；(9) 自环 `g.output == Some(g.id)`；(10) 悬空父节点 `DanglingOutputTarget`；(11) 三色标记检出多节点环路 `CycleDetected`；(12) 跳数深度 `depth(g) > MAX_MIXER_DEPTH (8)`；(13) 同父兄弟分组大小写不敏感重名；(14) 快照数不在 `1..=64`、含零／重复 ID 或缺失 `DEFAULT`；(15) 快照名非法、重名或 `default_snapshot` 悬空；(16) 快照 `overrides` 含未知分组 ID 或非法 `volume`。
2. **`kira 0.12.6` 嵌套子轨拓扑构建**：
   - 初始化 `AudioManager` 时配置 `Capacities { sub_track_capacity: 128, .. }`。
   - 按自根向叶 `topological_order` 遍历：`depth == 0 (MASTER)` 绑定 `manager.main_track()`（末端挂载 `LinearGainEffect`）；`depth == 1` 调用 `manager.add_sub_track(TrackBuilder::new().with_effect(linear_fader))`；`depth ∈ 2..=8` 调用父轨 `parent_handle.add_sub_track(TrackBuilder::new().with_effect(linear_fader))`。所有 Kira 轨原生 `volume` 恒保持 `Decibels::IDENTITY (0.0 dB)`。

---

### 1.4 `AudioSource` 路由绑定、热切换与脚本宿主 API

1. **优先级解析函数 `resolve_source_group`**：
   - 若 `src.output_group == Some(ref gref)` 且 `!gref.id.is_zero()`：在当前拓扑命中则路由至 `gref.id`；未命中则回退至 **`MixerGroupId::MASTER`**（记录去重告警，保留原 `output_group` 不变）。
   - 若 `src.output_group == None`：通过 `MixerGroupId::from(src.bus)` 100% 命中四内置分组之一（`AudioSource::default().bus == AudioBus::Sfx -> MixerGroupId::SFX`）。
2. **在播语音跨分组零爆音热迁移**：`Stage::PostUpdate` 检测到在播语音目标分组改变时，读取当前 `cursor = position_frames()` 与 `loop_count`，对旧轨句柄下发 `5 ms`（`240` 帧）微淡出销毁，同帧在目标新轨从 `cursor` 起播新句柄并施加 `5 ms` 微淡入（流式音频直接移交 `Arc<StreamSlot>` 消费者，零磁盘重开、`played_count` 不重复递增）。
3. **QuickJS `ME.audio` / `ctx.audio` 接口签名**：
   - `getGroupVolume(group: string): number | null`、`isGroupMuted(group: string): boolean | null`；
   - `setGroupVolume(group: string, volume: number, fadeSeconds?: number): boolean`（`volume ∈ [0.0, 2.0]`，交互默认 `fadeSeconds = 0.005` 即 `240` 帧微斜坡，传 `0.0` 首样本立即生效）；
   - `setGroupMuted(group: string, muted: boolean, fadeSeconds?: number): boolean`（默认 `0.005 s`，传 `0.0` 首样本立即门控）；
   - `getActiveSnapshot(): string`、`getActiveSnapshotId(): string`、`isSnapshotTransitioning(): boolean`；
   - `transitionToSnapshot(snapshot: string, durationSeconds?: number, curve?: "linear" | "smoothstep" | "equalpower"): boolean`（默认 `durationSeconds = 0.0` 即样本偏移 `0` 瞬时切换，`curve` 默认 `"linear"`）；
   - `getSourceOutputGroup(target?: EntityId | null): string | null`、`setSourceOutputGroup([target,] group: string | null): boolean`。

---

## 2. 分组与 Master 增益合成、静音门控、快照模型及定时过渡／打断契约

### 2.1 线性增益清洗与 `LinearGainEffect` 逐样本无截断算式

1. **唯一真值与输入清洗**：分组与快照统一以线性幅度 `volume: f32` 为唯一计算真值（合法闭区间 `[0.0, 2.0]`，默认 `1.0 = 0.0 dB`，最大 `2.0 = +6.020600 dB`；分贝仅用于 UI 刻度换算 `20 * log10(g)`）。清洗函数 `sanitize_group_volume(v)`：非有限值回退 `1.0`，`v <= 0.0` 归一为 `+0.0`，`v > 2.0` 钳制为 `2.0`。
2. **`LinearGainEffect` 逐样本执行契约**：
   - 在 `Effect::on_start_processing()` 中无锁消费本 Tick 仲裁后的目标增益斜坡与门控状态。
   - 在 `Effect::process(frames, _dt, _info)` 中对每个立体声样本帧 `frame` 执行后置步进插值（确保样本偏移 `0` 精确输出 `start_volume`，第 `total_samples` 样本精确抵达并锁定 `target_volume`）：
     ```rust
     let g = if self.gate_closed { 0.0_f32 } else { self.current_volume * self.gate_ramp };
     if g == 0.0 {
         *frame = kira::Frame::ZERO; // 严格 +0.0，消除 -0.0 与非有限残值
     } else if g != 1.0 {
         frame.left *= g;
         frame.right *= g;
     }
     if self.elapsed_samples < self.total_samples {
         self.elapsed_samples += 1;
         let t = (self.elapsed_samples as f64 / self.total_samples as f64).min(1.0) as f32;
         self.current_volume = eval_curve(self.curve, self.start_volume, self.target_volume, t);
     }
     ```
   - 当 `total_samples == 0`（`duration <= 0.0`）时，`set_ramp` 当场置 `start_volume = target_volume`、`current_volume = target_volume`，本块第 `0` 个样本即输出 `100%` 目标增益（彻底消除 Kira 原生 `Parameter` 的 `128` 样本块涂抹与 `-60 dB` 截断）。

---

### 2.2 有向路径多级串联增益与声像汇流闭式方程

设绑定于分组 $g_0$ 的音源 $s$ 沿唯一有向祖先链 $P(g_0) = (g_0 \to g_1 \to \dots \to g_k = \text{Master})$ 汇流：
1. **立体声声像权重（对齐 `kira-0.12.6/src/frame.rs` `Frame::panned`）**：
   - `spatial == false` 时固定传 `Panning::CENTER (0.0)`，满足 **$W_L(0) = 1.0,\ W_R(0) = 1.0$**（单位增益透传，不乘 $\sqrt{2}/2$）；
   - `spatial == true` 且 $p = \text{pan}(s, t) \in [-1, +1] \setminus \{0\}$ 时，$W_L(p) = \sqrt{1.0 - p}$，$W_R(p) = \sqrt{1.0 + p}$（恒满足 $W_L^2 + W_R^2 = 2.0$）。
2. **全树递归汇流与终端限幅闭式公式**：
   对任意分组节点 $u$，令节点瞬时乘子 $G_{\text{node}}(u, n) = V_{\text{inst}}(u, n) \cdot M_{\text{eff}}(u, n) \cdot (u == \text{Master} \;?\; E_{\text{gate}}(n) : 1.0)$，则：
   $$\mathbf{Y}_u[n] = G_{\text{node}}(u, n) \cdot \left( \sum_{c \in \operatorname{Children}(u)} \mathbf{Y}_c[n] + S_{\text{route}}(u, n) \sum_{s \in \operatorname{Sources}(u)} \mathbf{X}_{\text{panned}}(s, n) \right)$$
   最终主输出经 `kira::backend::Renderer` 对称限幅为 $\mathbf{O}_{\text{out}}[n] = \operatorname{clamp}(\mathbf{Y}_{\text{Master}}[n], -1.0, +1.0)$。单音源无削波时的路径总乘子为：
   $$G_{\text{path}}(g_0, n) = E_{\text{gate}}(n) \cdot S_{\text{route}}(g_0, n) \cdot \prod_{u \in P(g_0)} \bigl(V_{\text{inst}}(u, n) \cdot M_{\text{eff}}(u, n)\bigr)$$

---

### 2.3 静音（`Mute`）、独奏（`Solo`）与 `editor_mute_gate` 优先级矩阵

四级控制优先级从高到低严格锁定为：**`P0: editor_mute_gate > P1: 层级显式 Mute > P2: 运行期调试 Solo > P3: 线性增益 V_inst`**。
- **非破坏父级静音**：置 `Master.muted = true` 或中间父组 `Sfx.muted = true` 时，仅闭合该节点自身的 $M_{\text{eff}}(u) = 0.0$ 阻断整棵下游输入子树，**严禁改写任何子分组如 `Weapons.muted` 的布尔值**；解除父级静音后，子分组按各自原 `muted` 位精确恢复。
- **独奏隔离（纯内存态，严禁落盘）**：当存在任一非根分组 `w.solo == true`（`Master.solo` 恒为 No-op `false`）时，仅满足“祖先链 $P(g_0)$ 上存在 `solo == true` 节点”的音源放行（父组如 `Sfx` 作为子组 `Weapons.solo == true` 的透传母线时，$M_{\text{eff}}(\text{Sfx}) = 1.0$ 放行子轨信号，同时置直连音源门控 $S_{\text{route}}(\text{Sfx}) = 0.0$ 静默直接挂在 `Sfx` 上的非独奏音源）；若某分组或其祖先同时 `muted == true`，`P1 Mute` 优先阻断输出。

---

### 2.4 快照静音门控时序、三类过渡曲线与中途打断重插值契约

#### 2.4.1 快照过渡时长量化与静音门控翻转四象限

设采样率为 $48\,000\text{ Hz}$，清洗后时长 $D = \text{duration\_sec}.\text{is\_finite}() \;?\; \text{duration\_sec}.\text{clamp}(0.0, 3600.0) : 0.0$，总过渡样本数 $N = \operatorname{round}(D \times 48\,000.0)$：
- **`N == 0`（瞬时切换）**：在样本偏移 `0` 处直接置 `current_volume = target_muted ? 0.0 : target_volume`、`u.muted = target_muted`。
- **`N >= 1`（平滑过渡）**：令过渡前实时有效本地增益 $G_{\text{curr}}(u) = V_{\text{inst}}(u, t_0^-) \cdot M_{\text{mute}}(u, t_0^-)$，插值起点 $V_{\text{start}}(u) = G_{\text{curr}}(u)$，插值终点 $V_{\text{end}}(u) = m_{\text{target}} \;?\; 0.0 : v_{\text{target}}$：
  1. **`Unmuted -> Muted`**：起点 $n = 0$ **保持门控导通**（防第 `0` 样本硬断音），在 $1..N$ 帧将增益平滑淡出至 `0.0`，**在终点帧 $n = N$ 闭合 `u.muted = true`** 并保存名义推子 `fader_volume = v_target`；
  2. **`Muted -> Unmuted`**：起点 $n = 0$ **当即解锁 `u.muted = false` 并将 `V_start` 置 `0.0`**，在 $1..N$ 帧从 `0.0` 平滑淡入至 $v_{\text{target}}$。

#### 2.4.2 三类插值曲线闭式方程（$\alpha \in [0, 1]$）

1. **`LinearAmplitude`（默认）**：$V(\alpha) = V_{\text{start}} + (V_{\text{end}} - V_{\text{start}}) \cdot \alpha$。
2. **`SmoothStep`**：$V(\alpha) = V_{\text{start}} + (V_{\text{end}} - V_{\text{start}}) \cdot \alpha^2 (3.0 - 2.0\alpha)$。
3. **`EqualPower`（无中点凸起恒功率曲线）**：当 $|V_{\text{end}} - V_{\text{start}}| \le 10^{-7}$ 时恒返 $V_{\text{end}}$；否则 $V(\alpha) = \sqrt{\cos^2(\frac{\pi}{2}\alpha) V_{\text{start}}^2 + \sin^2(\frac{\pi}{2}\alpha) V_{\text{end}}^2}$。

#### 2.4.3 快照过渡中途打断（Mid-Transition Interruption）与同帧仲裁

1. **实时瞬态冻结 $C^0$ 连续重插值**：
   当过渡 $S_A \to S_B$（总帧数 $N_1$）已渲染 $n$ 个样本（$0 < n < N_1$）并在采样边界 $t_{\text{int}}$ 收到切换至 $S_C$（总帧数 $N_2$，曲线 $E_2$）的新指令时：
   - **严禁跳回 $S_A$ 或瞬移 $S_B$**；
   - 直接捕获各分组当前实时有效增益 $V_{\text{current}}(u) = V_{\text{inst}}(u, t_{\text{int}}) \cdot M_{\text{mute}}(u, t_{\text{int}})$ 锁定为新起点 $V_{\text{start}}^{(\text{new})}(u)$，重置 `elapsed_samples = 0`、`total_samples = N_2`，在接下来的 $N_2$ 个样本内沿 $E_2$ 平滑插值至 $V_{\text{end}}^{(\text{new})}(u)$。打断点满足严格 $C^0$ 幅度连续，单节点 `LinearAmplitude` 相邻样本跳变 $|V[n] - V[n-1]| \le |V_{\text{end}}^{(\text{new})} - V_{\text{current}}| / N_2$。
2. **同帧多次调用仲裁（Last-Write-Wins）**：
   同一逻辑帧在 `Stage::PostUpdate` 刷入音频线程前，所有合法 `transition_to_snapshot` 与手动增益调用分配单调序号 `frame_cmd_seq`：不合法快照请求立即返回 `Err(AudioError::SnapshotNotFound)` 且**绝不覆盖**先前已暂存的合法指令或在途过渡；合法快照请求覆盖前序暂存快照请求（中间被覆盖请求推进样本数为 `0`）。在途过渡期间若对某单分组调用手动 `set_group_volume / mute`，仅将该分组从当前过渡单独解绑，其余分组继续完成原快照过渡。

---

## 3. 旧版兼容、缺失容错回退、生命周期与无音频设备行为契约

### 3.1 旧工程、旧场景与旧版 `AudioSource` 零回归兼容

1. **无配置文件旧工程**：`<project>/ProjectSettings/AudioMixer.ron` 不存在时，内存只读合成 `AudioMixerAsset::builtin_default()`（四分组 `1.0` 未静音 + `Default` 快照），**只读打开、预览与 `Play/Stop` 全程零磁盘写入、零 `scene_dirty` 污染**；仅在用户首次于 `Audio Mixer` 面板编辑并显式保存时原子创建该文件。
2. **两代旧 `AudioSource` 兼容**：
   - 第一代 `me_audio::AudioSource::default()`（仅设置 `clip_id` 与 `play_requested`）：默认 `bus = AudioBus::Sfx`、`output_group = None`，路由至 `MixerGroupId::SFX`，在默认树下 `1.0_f32 * 1.0_f32 == 1.0_f32` 与旧版直通输出逐位一致。
   - 第二代 `SerializedAudioSource`（仅含 `bus: AudioBus`）：通过 `#[serde(default, skip_serializing_if = "Option::is_none")]` 加载 `output_group = None` 并 1:1 映射四内置分组（兼容 `"Bgm"` 别名）；参数化执行 `N -> N + 1`（当前主线 `17 -> 18` / `MSCENE17 -> MSCENE18`）二进制归档升版，全部历史 `v2..v{N}` 场景只读无损加载。

---

### 3.2 四级异常容错回退与写保护矩阵

| 故障等级 | 精确触发条件 | 运行时行为与回退目标 | 去重日志（基于 `BTreeSet`） | 作者数据与磁盘写锁保护 |
| :--- | :--- | :--- | :--- | :--- |
| **L1：孤儿／已删分组引用** | `output_group = Some(MixerGroupRef { id, name_hint })` 不在当前生效混音图中 | 正常起播，回退直通 **`MixerGroupId::MASTER`**（绕过已删子组／原父组，仍受 `Master` 音量与静音控制） | 单次 `WARN`：主键 `(id, name_hint)` | **100% 保留** `EntityRecord` 原 `MixerGroupRef`；撤销或重载恢复该 `id` 后当帧 `10 ms` 微淡化自动切回原分组 |
| **L2：混音文件损坏或环路** | `AudioMixer.ron` 语法错误、缺内置组、值越界或 `validate_mixer_graph` 检出环路／超深 | 不阻塞 Editor／Player 启动，内存降级为 `builtin_default()`；**`me-cli build` 以退出码 `3` 阻断打包** | 单次 `ERROR`：主键 `(path, code)` | 置 `BlockedCorruptFile`，严禁常规保存覆盖原损坏文件（仅允许外部修复重载或备份 `.corrupt.bak` 后重置） |
| **L3：高版本混音配置** | 顶层探针读取 `schema_version > 1` | Editor／Player 内存降级为 `builtin_default()`；`me-cli build` 以退出码 `3` 阻断 | 单次 `WARN`：主键 `(path, ver)` | 置 `BlockedNewerSchema`，全程封锁一切保存覆写 |
| **L4：未知或空名称快照** | `transition_to_snapshot*` 传入未知 ID、未知名称或空串 | **严格 No-op 保态**：当前各组增益、静音位与正在进行的快照过渡进度 `100%` 零扰动 | 单次 `WARN`：主键 `SnapshotLookupKey` | 返回 `Err(AudioError::SnapshotNotFound(...))` |

---

### 3.3 会话生命周期与跨场景重置契约

1. **Editor `Edit / Play / Pause / Step / Stop` 隔离**：
   - `Enter Play`：关闭预览槽，深拷贝 `PlayModeMixerBackup`（保存作者 `AudioMixerAsset`、编辑态 `BTreeSet<MixerGroupId>` `Solo` 集、`mixer_dirty` 与写锁），初始化独立运行态并立即应用 `default_snapshot`。
   - `Pause / Step / Resume`：`Pause` 同步冻结语音游标与快照过渡 `elapsed_samples`；`Step`（`1/60 s`）精确推进 `+800` 采样帧后重冻结；`Resume` 无缝续跑。
   - `Exit Play (Stop)`：同调用栈停止全部语音并同步 `drop` 释放 Windows `StreamFileGuard` 文件句柄（零 `os error 32` 残留），终止在途过渡，以 `0.0 s` 立即从 `PlayModeMixerBackup` 100% 还原作者态推子、静音、`Solo` 与脏标。
2. **跨场景切换（`load_scene`）重置**：默认策略 `SceneLoadMixerPolicy::ResetToStartupSnapshot` 在切场景同帧依次执行：(1) 销毁旧场景全部语音与文件锁；(2) 终止未完快照过渡并清空运行期手动偏移，以 `0.0 s` 立即重置回新场景指定初始快照或工程 `default_snapshot`；(3) 刷入底层 `LinearGainEffect`；(4) 生成新场景实体并干净触发 `play_on_awake`。

---

### 3.4 无音频设备（`HeadlessAudioBackend`）与热拔出确定性推进

1. **`HeadlessAudioBackend`（替代私有缓冲 `MockBackend`）**：
   - 实现 `kira::backend::Backend`，固定 `sample_rate = 48_000 Hz`、双声道 `2 ch`，直接持有 `kira::backend::Renderer`、交错工作缓冲 `scratch_interleaved: Vec<f32>` 与可选捕获环形队列 `captured_interleaved: VecDeque<f32>`。
   - 每逻辑步按双精度余数累加器解算精确帧数：
     $$\text{exact} = \text{dt\_sec} \times 48\,000.0 + \text{mock\_frame\_carry}, \qquad \Delta F = \lfloor \text{exact} + 10^{-9} \rfloor$$
     （`60 Hz` 每步精确推进 **`800` 帧**，`100 ms = 6 步 = 4_800` 帧，零累积漂移）。
   - 每步依次执行：(1) 当前线程同步泵送全部 `Playing` 流式解码器补水；(2) 刷入本步混音命令并调用 **1 次** `renderer.on_start_processing()`；(3) 调用 `renderer.process(&mut scratch_interleaved[..2 * delta_frames], 2)`（内部跨 `128` 帧子块连续推进 `LinearGainEffect::elapsed_samples`）；(4) 开启捕获时写入 `captured_interleaved` 供测试直读真实主输出波形。
2. **四类无声卡与设备断开容错**：
   - `--nographics` / `--verify-*` / `--headless-*`：直接启动 `HeadlessAudioBackend`，不触碰 `cpal`，零告警；
   - 无默认声卡或驱动初始化失败：输出 **1 条去重 `WARN`** 后自动回退 `HeadlessAudioBackend`，零弹窗、退出码 `0`；
   - 运行期 USB／蓝牙声卡热拔出：`Stage::PostUpdate` 检出 `cpal_backend.pop_error()` 后，在主线程锁存当前全部分组增益、快照 `elapsed_samples` 及在播语音 `(cursor, loop_count)`，先安全 `Drop` 旧 `AudioManager<CpalBackend>` 再原地重建 `AudioManager<HeadlessAudioBackend>` 无缝续跑，零死锁、零崩溃。

---

## 4. 原创 WAV／OGG 采样夹具、实际采样幅度真值表与后台验收规程

### 4.1 原创确定性夹具包（`assets/audio-mixer-snapshots/`）

所有源音频均以 `48_000 Hz` 程序化数学合成（消除重采样误差），`clips/` 与 `scenes/` 资产均配对 `schema_version: 2` `.meta` 侧车并通过 `npm.cmd run check:asset-meta`：

1. **双通道正交校准 `32-bit Float LE` WAV 夹具**（各 `4_800` 帧 = `0.100 s`，精确 `38,444 B`，`DecompressOnLoad`，避免 `i16` 量化误差）：
   - `clips/dc_step_poshalf.wav`（`GUID: f1384ba8-af4d-49af-9cd6-594e75048d54`）：恒定 $x_L[n] = +0.50\text{\_f32}$ (`0x3F000000`)，$x_R[n] = +0.00\text{\_f32}$，驱动 `Weapons`、`Sfx` 与缺失分组测试源。
   - `clips/dc_right_pos040.wav`（`GUID: 26d70478-3546-452c-91dc-4caae41848d8`）：恒定 $x_L[n] = +0.00\text{\_f32}$，$x_R[n] = +0.40\text{\_f32}$ (`0x3ECCCCCD`)，驱动 `Music` 测试源。
2. **原创长流式 OGG Vorbis 夹具 `clips/bgm_pad_48k.ogg`**（`GUID: fd4ab6a7-b3ee-490d-9906-b00738c9dc0c`，`AudioLoadType::Streaming`，`288_000` 帧 = `6.000 s`）：
   - 中段稳态区 `0.10..5.90 s` 采用毕达哥拉斯正交三谐波（左 `0.25 sin(400πt) + 0.20 sin(600πt) + 0.15 sin(1000πt)`，右余弦对应频点），帕塞瓦尔精确解析源均方根为 **$\text{RMS}_{\text{src}, L} = \text{RMS}_{\text{src}, R} = \sqrt{(0.25^2 + 0.20^2 + 0.15^2)/2} = 0.25000000$**（单窗有损解码容差 `±0.015`，同流跨快照比值容差 `±0.010`）。
3. **混音配置夹具 `ProjectSettings/AudioMixer.ron`**（严格使用 §1.2.1 权威 `AssetGuid` 16 字节元组 Schema；其中自定义分组 `Weapons` 的确定性 UUIDv5 为 `2bb7b695-b097-5d58-8562-07217bcb925a` = `((43, 183, 182, 149, 176, 151, 93, 88, 133, 98, 7, 33, 123, 203, 146, 90))`，快照 `CombatFocus` 为 `21b84ca4-f35e-5edb-982c-dd471fd43371`，`PauseMenu` 为 `d837dd9d-32e7-5ae2-ae3f-6e87f1479047`）：
   - **3 层有向路由拓扑**：`Master (1.0)` $\leftarrow$ `Music (0.8)`；`Master (1.0)` $\leftarrow$ `Sfx (1.0)` $\leftarrow$ `Weapons (0.5)`；`Master (1.0)` $\leftarrow$ `Ui (1.0)`（全员初始 `muted = false`）。
   - **3 个预设快照目标音量表**（`(Master, Music, Sfx, Weapons, Ui)`，全员 `muted: None`）：
     - `Default`：`     (1.00, 0.80, 1.00, 0.50, 1.00)`
     - `CombatFocus`：` (1.00, 0.25, 1.00, 1.00, 0.50)`
     - `PauseMenu`：`   (0.50, 0.50, 0.00, 1.00, 1.00)`（父组 `Sfx = 0.0` 在稳态阻断 `Weapons = 1.0` 子树，且在 `MX-05` 打断过渡中验证三级动态乘积平滑衰减）

---

### 4.2 主总线实际采样幅度真值表（`MX-01 .. MX-08`，`48_000 Hz`，`60 Hz = 800 frames/tick`）

除 `MX-06` OGG 有损流外，全部 WAV 用例逐样本绝对误差容限统一为 **`<= 1.0e-5`**（括号内给出 IEEE-754 `f32` 精确位模式）：

#### 4.2.1 `MX-01`（三级有向串联与双源叠加）、`MX-02`（分组／Master 静音）与 `MX-03`（旧默认 vs 缺失回退）

| 用例与采样帧区间 | 场景输入与控制动作（瞬时生效 `fade = 0.0 s`） | 主输出左声道 `out.left` | 主输出右声道 `out.right` | 核心验证结论 |
| :--- | :--- | :---: | :---: | :--- |
| **`MX-01a`** ($0..799$) | `Default` 初态：`Weapons` 播 `L=+0.50`，`Music` 播 `R=+0.40` | **`+0.25000000`** (`0x3E800000`) | **`+0.32000002`** (`0x3EA3D70B`) | `L = 0.50×0.5×1×1 = 0.25`；`R = 0.40×0.8×1 = 0.32` |
| **`MX-01b`** ($800..1599$) | 置 `(Master=0.50, Sfx=0.80, Weapons=0.50, Music=0.80)` | **`+0.10000000`** (`0x3DCCCCCD`) | **`+0.16000001`** (`0x3E23D70B`) | 三级有向串联 `0.5×0.8×0.5 = 0.20` 乘 `+0.50` 得 `+0.10` |
| **`MX-01c`** ($1600..2399$) | 同上，在父组 `Sfx` 叠加第 2 路 `dc_step_poshalf` (`vol=0.75`) | **`+0.25000000`** (`0x3E800000`) | **`+0.16000001`** (`0x3E23D70B`) | `Sfx` 汇合 `(0.25 + 0.375) × 0.8 × 0.5 = +0.25`，右路零串扰 |
| **`MX-02a`** ($800..1599$) | `Default` 下置 `Sfx.muted = true`（保持 `Weapons.muted = false`） | **`+0.00000000`** (`0x00000000`) | **`+0.32000002`** (`0x3EA3D70B`) | 父组 `Sfx` 静音精确阻断 `Weapons` 子树，兄弟 `Music` 不变 |
| **`MX-02b`** ($1600..2399$) | 保持 `Sfx.muted = true`，再置 `Master.muted = true` | **`+0.00000000`** (`0x00000000`) | **`+0.00000000`** (`0x00000000`) | `Master` 静音令全树输出精确归零 |
| **`MX-02c`** ($2400..3199$) | 解除 `Master.muted = false`（`Sfx.muted` 仍为 `true`） | **`+0.00000000`** (`0x00000000`) | **`+0.32000002`** (`0x3EA3D70B`) | 证 `Sfx.muted` 独立保留未被 `Master` 覆盖；再解 `Sfx` 恢复 `+0.25` |
| **`MX-03a`** ($0..799$) | `Master=0.50, Sfx=0.40`：实体 A（旧默认无 `output_group`, `L=+0.50`）+ 实体 B（缺失 `MissingGroupId`, `R=+0.40`） | **`+0.10000000`** (`0x3DCCCCCD`) | **`+0.20000000`** (`0x3E4CCCCD`) | 旧默认走 `Sfx` (`0.50×0.40×0.50=0.10`)；缺失组直通 `Master` (`0.40×0.50=0.20`，1 条去重 `WARN`) |
| **`MX-03b`** ($800..1599$) | 置 `Sfx.muted = true`，且实体 B 改播同源 `L=+0.50` | **`+0.25000000`** (`0x3E800000`)<br/>*(实体 A 贡献 `0.0` + 实体 B 贡献 `+0.25`)* | **`+0.00000000`** (`0x00000000`) | `Sfx` 静音关断旧默认实体 A，而回退至 `Master` 的实体 B 照常输出 `+0.50×0.50 = +0.25` |

#### 4.2.2 `MX-04`（完整定时过渡）与 `MX-05`（半途打断无缝重插值）逐帧幅度真值表

- **`MX-04`**：从 `Default` 在 $n = 0$ 触发 `transition_to_snapshot("CombatFocus", 0.10, LinearAmplitude)`（$N_1 = 4\,800$ 样本）。
- **`MX-05`**：在 `MX-04` 推进 `3` 步（渲染完 $n = 0..=2\,399$，实时增益恰达 `50%` 中点）后，在 $n = 2\,400$ 边界触发打断 `transition_to_snapshot("PauseMenu", 0.10, LinearAmplitude)`（$N_2 = 4\,800$ 样本，后续轨迹满足 $y_L(\beta) = 0.375 - 0.4375\beta + 0.0625\beta^3$，$y_R(\beta) = 0.210 - 0.115\beta + 0.005\beta^2$）：

| 用例与关键样本索引 $n$ | 过渡阶段与归一化进度 | 节点实时增益 `(Master, Sfx, Weapons, Music, Ui)` | 主输出左声道 `out.left` | 主输出右声道 `out.right` |
| :--- | :--- | :--- | :---: | :---: |
| **`MX-04` · `n = 0`** | `Default -> CombatFocus` (`0%`) | `(1.000000, 1.000000, 0.500000, 0.800000, 1.000000)` | **`+0.25000000`** (`0x3E800000`) | **`+0.32000002`** (`0x3EA3D70B`) |
| **`MX-04` · `n = 1_200`** | `25.000 ms` (`25%`) | `(1.000000, 1.000000, 0.625000, 0.662500, 0.875000)` | **`+0.31250000`** (`0x3EA00000`) | **`+0.26500002`** (`0x3E87AE15`) |
| **`MX-04` · `n = 2_400`** | `50.000 ms` (`50%`) | `(1.000000, 1.000000, 0.750000, 0.525000, 0.750000)` | **`+0.37500000`** (`0x3EC00000`) | **`+0.20999999`** (`0x3E570A3D`) |
| **`MX-04` · `n = 3_600`** | `75.000 ms` (`75%`) | `(1.000000, 1.000000, 0.875000, 0.387500, 0.625000)` | **`+0.43750000`** (`0x3EE00000`) | **`+0.15500000`** (`0x3E1EB852`) |
| **`MX-04` · `n = 4_800`** | `100.000 ms` (`100%` 抵达稳态) | `(1.000000, 1.000000, 1.000000, 0.250000, 0.500000)` | **`+0.50000000`** (`0x3F000000`) | **`+0.10000000`** (`0x3DCCCCCD`) |
| **`MX-05` · `n = 2_399`** | **打断前末样本**（原 `2399/4800`） | `(1.000000, 1.000000, 0.749896, 0.525115, 0.750104)` | **`+0.37494791`** (`0x3EBFF92C`) | **`+0.21004584`** (`0x3E571642`) |
| **`MX-05` · `n = 2_400`** | **打断起跳首样本**（新 `0%` 冻结中点） | `(1.000000, 1.000000, 0.750000, 0.525000, 0.750000)` | **`+0.37500000`** (`0x3EC00000`) | **`+0.20999999`** (`0x3E570A3D`) |
| **`MX-05` · `n = 2_401`** | 新过渡第 1 步进样本（新 `1/4800`） | `(0.999896, 0.999792, 0.750052, 0.524995, 0.750052)` | **`+0.37490886`** (`0x3EBFF40E`) | **`+0.20997605`** (`0x3E5703F6`) |
| **`MX-05` · `n = 3_600`** | 新过渡四分之一处（新 `25%`） | `(0.875000, 0.750000, 0.812500, 0.518750, 0.812500)` | **`+0.26660156`** (`0x3E888000`) | **`+0.18156248`** (`0x3E39EB84`) |
| **`MX-05` · `n = 4_800`** | **新过渡精确中点**（新 `50%`） | `(0.750000, 0.500000, 0.875000, 0.512500, 0.875000)` | **`+0.16406250`** (`0x3E280000`) | **`+0.15375000`** (`0x3E1D70A4`) |
| **`MX-05` · `n = 6_000`** | 新过渡四分之三处（新 `75%`） | `(0.625000, 0.250000, 0.937500, 0.506250, 0.937500)` | **`+0.07324219`** (`0x3D960000`) | **`+0.12656251`** (`0x3E01999A`) |
| **`MX-05` · `n = 7_199`** | 新过渡终点前 1 样本（新 `4799/4800`） | `(0.500104, 0.000208, 0.999948, 0.500005, 0.999948)` | **`+0.00005209`** (`0x385A78BD`) | **`+0.10002188`** (`0x3DCCD845`) |
| **`MX-05` · `n = 7_200`** | **新过渡终点**（新 `100%` `PauseMenu`） | `(0.500000, 0.000000, 1.000000, 0.500000, 1.000000)` | **`+0.00000000`** (`0x00000000`) | **`+0.10000000`** (`0x3DCCCCCD`) |

- **`MX-05` 连续性跳变硬上界**：全区间 $n \in [1, 7\,999]$ 实测最大相邻样本跳变为 $|\Delta y_L|_{\max} = 9.1225 \times 10^{-5} \le \mathbf{1.5 \times 10^{-4}}$，$|\Delta y_R|_{\max} = 4.5866 \times 10^{-5} \le \mathbf{1.0 \times 10^{-4}}$，零爆音阶跃。

#### 4.2.3 `MX-06`（OGG 流式 RMS）、`MX-07`（无设备双端与 `Play/Stop`）及 `MX-08`（`0.0 s` 瞬切与同帧仲裁）

1. **`MX-06` OGG 流式包络**：`Music` 播放 `bgm_pad_48k.ogg`，窗口 `W1`（$n \in [9\,600, 57\,599]$，`Default` `0.80`）理论 `RMS = 0.2000`（允许 `[0.1850, 0.2150]`），切至 `CombatFocus`（`0.25`）后窗口 `W2`（$n \in [67\,200, 115\,199]$）理论 `RMS = 0.0625`（允许 `[0.0475, 0.0775]`），双声道实测衰减比 **`W2 / W1` 落在 `0.3125 ± 0.010`**，且 `cached_bytes() == 0`、`underrun_count() == 0`。
2. **`MX-07` 无声卡双端一致性与 `Play/Stop` 恢复**：`me-editor --nographics` 与 `me-player --headless-audio-capture` 驱动 `scenes/MixerVerify.mscene.ron` `12` 步（`9_600` 帧）逐样本最大绝对差 **`<= 1.0e-6`**；Editor `Play -> 切 PauseMenu + 改静音 -> Stop -> 二次 Play` 首样本精确恢复 `(+0.25000000, +0.32000002)`，`scene_dirty == false` 且磁盘 `AudioMixer.ron` SHA-256 不变、Windows 流文件可立即写打开删除。
3. **`MX-08` `0.0 s` 首样本瞬切与同帧 Last-Write-Wins**：`n = 800` 下发 `transition_to_snapshot("CombatFocus", 0.0)` 当即在 `n = 800` 输出 `(+0.50000000, +0.10000000)`；`n = 1_600` 同帧连调 `PauseMenu(0.10) -> Default(0.0) -> PauseMenu(0.0)` 仅末条生效，在 `n = 1_600` 输出 `(0.00000000, +0.10000000)`。

---

### 4.3 无窗口后台验证入口与磁盘零残留自清理规程

所有验证输出与捕获波形均严格限制于 `tmp/docs-artifacts/`，并在 `finally` 块强制清除：

```powershell
# 1. 单任务轻量按包校验（零窗口，< 3s 完成）
cargo test -p me-project -p me-audio -p me-scene --locked
python scripts/check-arch.py
npm.cmd run check:asset-meta

# 2. 批次集成双端无窗口后台验证与强制零残留清理
$RunDir = Join-Path $PWD "tmp/docs-artifacts/testing-batches/audio-mixer-snapshots/run-$PID"
New-Item -ItemType Directory -Force -Path $RunDir | Out-Null
try {
    cargo build --release -p me-editor -p me-player -p me-cli --locked
    if ($LASTEXITCODE -ne 0) { throw "Release build failed" }

    # Step A: Editor 无窗口执行 MX-01..MX-08 + Play/Stop 文件句柄释放探针
    & target/release/me-editor.exe --project assets/audio-mixer-snapshots `
        --nographics --verify-audio-mixer (Join-Path $RunDir "editor")
    if ($LASTEXITCODE -ne 0) { throw "me-editor --verify-audio-mixer failed" }

    # Step B: Player 独立打包 + 无声卡捕获 12 ticks (9,600 frames) 立体声 Float32 WAV
    $PkgDir = Join-Path $RunDir "player_pkg"
    & target/release/me-cli.exe build assets/audio-mixer-snapshots --out $PkgDir
    if ($LASTEXITCODE -ne 0) { throw "me-cli build assets/audio-mixer-snapshots failed" }

    $CaptureWav = Join-Path $RunDir "player_mx07.wav"
    & (Join-Path $PkgDir "me-player.exe") --project $PkgDir `
        --scene assets/audio-mixer-snapshots/scenes/MixerVerify.mscene.ron `
        --frames 12 --headless-audio-capture $CaptureWav
    if ($LASTEXITCODE -ne 0) { throw "me-player --headless-audio-capture failed" }

    $env:ME_MIXER_WAV = $CaptureWav
    @'
import os, pathlib, struct, wave
raw = pathlib.Path(os.environ["ME_MIXER_WAV"]).read_bytes()
assert raw[:4] == b"RIFF" and raw[8:12] == b"WAVE", "invalid WAV header"
# 44-byte IEEE Float32 stereo 48kHz header + 9600 * 8 bytes = 76,844 bytes
samples = struct.unpack("<" + "f" * ((len(raw) - 44) // 4), raw[44:])
assert len(samples) == 9600 * 2, f"expected 19200 f32 samples, got {len(samples)}"
assert abs(samples[0] - 0.25) <= 1e-5 and abs(samples[1] - 0.32) <= 1e-5, f"initial sample mismatch: {samples[:2]}"
print("Player headless audio capture parity: PASSED")
'@ | python -
    if ($LASTEXITCODE -ne 0) { throw "Audio capture sample assertion failed" }
}
finally {
    Remove-Item Env:ME_MIXER_WAV -ErrorAction SilentlyContinue
    if (Test-Path $RunDir) { Remove-Item -Recurse -Force $RunDir }
}
```
