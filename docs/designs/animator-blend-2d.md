# Sprite 与 Canvas 2D Animator 双状态混合过渡规格（`animator-blend-2d`）

- **文档状态**：Draft（可交付研发实现）
- **关联任务**：`task_b2e2f282`
- **前置基线**：[sprite-canvas-animation.md](sprite-canvas-animation.md)（已交付 2D Clip 采样、硬切 Animator 状态机与图集引用解析）、`crates/me-anim`、`crates/me-scene/src/animation_2d`、`crates/me-editor`、`crates/me-player`
- **目标范围**：在既有固定子步（`Stage::FixedUpdate`）2D 动画管线上定义**首版双状态混合过渡（Two-State Crossfade）**，完整覆盖连续属性插值、离散 Sprite／UI 图像帧交接、缺轨基线过渡、中途打断折叠、退出时序（Exit Time）、零时长硬切、回环（Loop / 自转移 / 状态图往返）以及历史 `.controller.ron` 资产兼容与双端无头验收夹具。
- **非目标范围**：
  - 不引入多层动画混合树（1D/2D BlendTree）或 Avatar 遮罩层；
  - 不修改单实体单 `SpriteRenderer` / `UiImage` 组件的数据结构或新增双贴图交叉溶解着色器（单个渲染槽同一时刻仍绑定单一离散 `SpriteReference`，如透明交叉淡入淡出可通过 `SpriteOpacity` / `ImageOpacity` 轨道组合表达）；
  - 不改变既有 3D 骨骼／演示位移控制器（`AnimatorController::advance`）对旧 `transition.duration` 字段的消费逻辑。

---

## 1. 现状核对、架构边界与文件拆分契约

### 1.1 现有源码事实核对

核对当前仓库 `me-anim`、`me-scene`、`me-editor` 与验收资产，存在以下关键基线事实：

1. **历史 `.controller.ron` 已写入非零 `duration` 字段**：在已入库的 [Animation.controller.ron](../../assets/sprite-canvas-animation/Animations/Animation.controller.ron) 中，`Idle -> Alert` 转移已带有 3D 默认值 `duration: 0.25`，而既有 2D 验收基线强制断言该场景在 `F30` 瞬时硬切至 `Alert` 的 `tick 0`（见 [sprite-canvas-animation.md](sprite-canvas-animation.md) 第 5 节）。因此，**严禁直接把历史 `AnimatorTransition.duration` 当作 2D 混合时长生效**，必须新增默认值为硬切（`0.0 s`）的显式 2D 过渡配置字段 `blend_2d`。
2. **纯采样与 ECS 应用分层**：`crates/me-anim` 完全不依赖 `bevy_ecs::World` 或渲染组件，仅输出 `(slot: u32, property: TrackProperty2D, value: TrackValue2D)`；`crates/me-scene/src/animation_2d` 负责槽位解析、多播放器先序仲裁（`Overridden`）、会话作者基准值表 `baselines: HashMap<AnimationChannel2D, AnimationValue2D>` 与 `QuadVisualOverrides2D` 线性色彩标记。双状态混合必须保持该单向分层。
3. **文件行数门禁约束**：`crates/me-editor/src/animator_panel.rs` 当前已达 **590 行**（逼近 `scripts/check-arch.py` 的 600 行软上限）。新增混合逻辑与检视器控件必须拆入独立子模块，禁止将 `animator_panel.rs` 推过 600 行。

### 1.2 模块职责与行数预算

| Crate | 新增／修改文件 | 行数预算 | 核心职责 |
| :--- | :--- | :--- | :--- |
| `me-anim` | 新增 `src/anim2d/blend.rs`；修改 `src/controller.rs`、`src/anim2d/playback.rs`、`src/anim2d/mod.rs` | 各文件 `<= 420` 行 | 定义 `TransitionBlend2D`、`BlendCurve2D`、双时钟混合器、离散交接与 `FrozenSlotPose2D` 打断快照 |
| `me-scene` | 新增 `src/animation_2d/blend_pose.rs`；修改 `src/animation_2d/runtime.rs`、`src/animation_2d/pose.rs` | 各文件 `<= 320` 行 | 执行双侧轨道对齐、缺轨 `baselines` $C^0$ 连续插值、多播放器通道仲裁与 `Stop` 恢复 |
| `me-editor` | 修改 `src/inspector_anim2d.rs`；从 `src/animator_panel.rs` 抽离画布连线子模块 `src/animator_panel_canvas.rs` | `animator_panel.rs <= 500` 行 | 暴露 2D 转移时长、曲线、离散交接阈值与可打断开关编辑，支持单笔撤销事务与实时绿色混合连线进度展示 |
| `me-player` | 复用 `src/animation_capture.rs` 日志输出扩展 | `<= 300` 行 | 在无头捕获日志中追加 `active_transition`、`blend_weight` 与源／目标刻度，与 Editor 共用同一运行时 |

---

## 2. 作者数据模型、时长、权重与旧资产硬切兼容

### 2.1 `TransitionBlend2D` 作者结构与默认值

在 `crates/me-anim/src/controller.rs` 的 `AnimatorTransition` 上新增可选／默认省略字段 `blend_2d`：

```rust
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub enum BlendCurve2D {
    /// 线性权重：w(u) = u
    #[default]
    Linear,
    /// 三次 Hermite 平滑权重：w(u) = u^2 * (3.0 - 2.0 * u)
    SmoothStep,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TransitionBlend2D {
    /// 2D 状态混合时长（单位：秒，按播放器时间计）；默认 0.0 表示瞬时硬切。
    pub duration_sec: f32,
    /// 归一化进度 u -> 混合权重 w 的映射曲线。
    pub curve: BlendCurve2D,
    /// 离散轨道（SpriteFrame / ImageFrame）从源帧切往目标帧的权重阈值，值域 [0.0, 1.0]，默认 0.5。
    pub discrete_switch_weight: f32,
    /// 混合尚未完成时，是否允许目标状态（current_state）或 Any State 的后续转移打断当前混合。
    pub interruptible: bool,
}

impl Default for TransitionBlend2D {
    fn default() -> Self {
        Self {
            duration_sec: 0.0,
            curve: BlendCurve2D::Linear,
            discrete_switch_weight: 0.5,
            interruptible: true,
        }
    }
}

impl TransitionBlend2D {
    pub fn is_default_hard_cut(&self) -> bool {
        self.sanitized().duration_sec == 0.0
            && self.curve == BlendCurve2D::Linear
            && (self.discrete_switch_weight - 0.5).abs() <= 1e-6
            && self.interruptible
    }
}
```

`AnimatorTransition` 挂载方式：

```rust
pub struct AnimatorTransition {
    pub from_state: String,
    pub to_state: String,
    pub duration: f32, // 保留供 3D 骨骼/旧路径使用，2D 运行时不读取该字段
    #[serde(default, skip_serializing_if = "TransitionBlend2D::is_default_hard_cut")]
    pub blend_2d: TransitionBlend2D,
    pub has_exit_time: bool,
    pub exit_time: f32,
    pub condition: Option<ParamCondition>,
}
```

### 2.2 参数消毒、时长与权重精确计算规则

| 参数／边界场景 | 消毒与运行期确定性行为 |
| :--- | :--- |
| **`duration_sec` 消毒** | 若 `!duration_sec.is_finite() \|\| duration_sec <= 0.0`，统一消毒为 `0.0`；有限正值钳制至 `[0.0, 10.0]`（`MAX_BLEND_DURATION_2D = 10.0 s`）。 |
| **`discrete_switch_weight` 消毒** | 若 `!discrete_switch_weight.is_finite()` 回退 `0.5`；否则 `clamp(0.0, 1.0)`。 |
| **零时长（`duration_sec == 0.0`）** | **零帧延迟硬切**：命中转移的当个固定子步即刻令 `current_state = to_state`，目标时钟置 `0.0 s`（`tick = 0`），`active_transition = None`，当步输出 100% 目标状态 `tick = 0` 姿态，不创建混合上下文。 |
| **混合时钟步进速率** | 混合时钟复用 `FixedClock2D`（`f64` 整数步计数），每固定子步推进 $\Delta t_{\text{blend}} = \text{fixed\_dt} \times \text{player\_speed}$（受 `AnimationPlayer2D.speed` `[0, 16]` 缩放，**不受**单个状态节点的 `state.speed` 缩放；`player_speed == 0.0` 时完全冻结）。 |
| **触发当步即时响应与亚步收敛** | 在转移命中的首个固定子步 $k$，混合时钟立即推进第 1 步（`blend_steps = 1`），归一化线性进度 $u = \text{elapsed\_blend} / \text{duration\_sec}$；若 $|u - 1.0| \le 10^{-8}$ 或 $u \ge 1.0$（例如 `0.0 < duration_sec <= fixed_dt * player_speed` 的亚单步极短过渡），**当步即刻完成混合**（`u = 1.0, active_transition = None`），输出 100% 目标状态 `tick = 0` 姿态，保证 `duration_sec -> 0+` 与 `0.0` 硬切数学连续无跳变。 |
| **混合权重 $w(u)$** | 当 $0.0 < u < 1.0$ 时，`Linear` 取 $w = u$，`SmoothStep` 取 $w = u^2(3 - 2u)$；源姿态权重为 $1 - w$，目标姿态权重为 $w$，同步写入 `controller.active_transition = Some((transition_index, w as f32))`。 |

### 2.3 历史资产与场景完全兼容契约

1. **旧 `.controller.ron` 零改动硬切**：所有既有 `.controller.ron` 文件因未包含 `blend_2d` 键，反序列化自动取 `TransitionBlend2D::default()`（`duration_sec = 0.0`），行为与硬切基线逐帧逐位一致；未启用 2D 混合的转移在保存时因 `skip_serializing_if` 不写出冗余 `blend_2d` 字段。
2. **场景归档零版本膨胀**：过渡配置归属 `.controller.ron` 资产，运行期混合状态纯属 `AnimationRuntime2D` 内存瞬态，`EntityRecord` 与 `SCENE_SCHEMA_VERSION` 无需因本特性变更，一切历史 `.mscene.ron` / `.mscene.bin` 直接兼容。

---

## 3. 连续属性采样、缺轨基线回退与离散帧交接

### 3.1 连续数值轨插值公式

对任意已绑定有效目标实体的连续属性通道 $C = (\text{target}, \text{property})$，设混合两侧解析后的有效值分别为 $V_{\text{src}}$ 与 $V_{\text{dst}}$，当前权重为 $w \in (0, 1)$：

| `TrackProperty2D` | 值类型 | 双状态混合计算公式（`f32` 输出前执行有限值钳制） | 渲染与布局联动 |
| :--- | :--- | :--- | :--- |
| `SpriteRgb` / `ImageRgb` / `TextRgb` | `[f32; 3]`（线性 RGB） | $c_i = \operatorname{clamp}((1 - w)\, c_{\text{src}, i} + w\, c_{\text{dst}, i},\; 0.0,\; 1.0),\; i \in \{0,1,2\}$ | 继续调用 `QuadVisualOverrides2D::mark_linear_rgb` 保持线性空间着色一致 |
| `SpriteOpacity` / `ImageOpacity` / `TextOpacity` | `f32` | $\alpha = \operatorname{clamp}((1 - w)\, \alpha_{\text{src}} + w\, \alpha_{\text{dst}},\; 0.0,\; 1.0)$ | 仅改写 `color[3]`；`alpha == 0.0` 不改变 Canvas `raycast_target` |
| `AnchoredPosition` | `[f32; 2]` | $\mathbf{p} = \big((1 - w)\, x_{\text{src}} + w\, x_{\text{dst}},\; (1 - w)\, y_{\text{src}} + w\, y_{\text{dst}}\big)$ | 在 `Stage::Animation` 发布后触发同帧 Canvas 布局重算与指针命中同步 |

> [!NOTE]
> 各状态内部自身的轨道采样仍严格遵循 `CurveInterpMode`（`Stepped` / `Linear` / `Smooth`）：即先在源刻度 $t_{\text{src}}$ 采得 $V_{\text{src}}$、在目标刻度 $t_{\text{dst}}$ 采得 $V_{\text{dst}}$，再按过渡权重 $w$ 执行跨状态混合（即使某侧 Clip 内部是 `Stepped` 阶梯数值键，跨状态过渡期间也会按 $w$ 平滑过渡到另一状态的值）。

### 3.2 离散帧轨道（`SpriteFrame` / `ImageFrame`）阈值交接契约

针对 `TrackProperty2D::SpriteFrame` 与 `TrackProperty2D::ImageFrame`，设当前转移的消毒交接阈值为 $\tau = \text{discrete\_switch\_weight} \in [0.0, 1.0]$，采用**左开右闭阈值切换法则**：

$$F_{\text{out}}(w) = \begin{cases} F_{\text{src}}(t_{\text{src}}), & 0.0 \le w < \tau \\ F_{\text{dst}}(t_{\text{dst}}), & \tau \le w \le 1.0 \end{cases}$$

- **默认中点交接（$\tau = 0.5$）**：前半程（$w < 0.5$）继续播放源状态当前刻度对应的序列帧，自 $w = 0.5$ 当步起精确切换为目标状态当前刻度对应的序列帧；
- **首帧立即交接（$\tau = 0.0$）**：因触发首步 $w > 0.0 \ge 0.0$，离散贴图在触发当步立即切入目标状态 `tick = 0` 首帧，同时连续属性（位置／染色／透明度）按 `duration_sec` 平滑过渡；
- **尾帧延后交接（$\tau = 1.0$）**：混合全过程保持源状态序列帧，直至 $w = 1.0$ 完成步切入目标状态帧；
- **故障隔离与预检**：Player 启动预检阶段遍历控制器全部可达状态的 `motion_2d` 预热图集切片；Editor 预览期仅对当前步由 $F_{\text{out}}(w)$ 选中的那一侧帧执行 `sprite_faults` 校验与缺失占位渲染。

### 3.3 缺轨（Missing / One-Sided Track）四象限基线回退法则

当源状态 $S_{\text{src}}$ 与目标状态 $S_{\text{dst}}$ 驱动的轨道集合不一致（或其中一侧为 `motion_2d: None` 空姿态）时，为消除混合起止时刻的属性跳变（Pop），执行**会话基准值等价补齐法则**——设通道 $C$ 在 `AnimationRuntime2D::baselines` 中记录的会话初始作者值为 $V_{\text{base}}(C)$（若通道此前尚未被驱动，则在首次进入混合当步先从 `World` 读取当前作者值写入 `baselines[C]`）：

| 源侧是否有通道 $C$ | 目标侧是否有通道 $C$ | 混合期间（$0 < w < 1$）的有效输入对 $(V_{\text{src}}, V_{\text{dst}})$ | 混合完成步（$w = 1.0$）及之后的通道归属 |
| :---: | :---: | :--- | :--- |
| **有** | **有** | $\big(V_{S_{\text{src}}}(t_{\text{src}}),\; V_{S_{\text{dst}}}(t_{\text{dst}})\big)$ | 由 $S_{\text{dst}}$ 持续驱动，`baselines[C]` 保持不变 |
| **有** | **无**（源独有轨／目标空姿态） | $\big(V_{S_{\text{src}}}(t_{\text{src}}),\; V_{\text{base}}(C)\big)$ | 连续属性平滑收拢至 $V_{\text{base}}(C)$（离散帧在 $w \ge \tau$ 切回 $V_{\text{base}}(C)$）；**$w = 1.0$ 当步释放通道所有权并精确落回 $V_{\text{base}}(C)$，零视觉跳变** |
| **无**（源空姿态／目标新增轨） | **有** | $\big(V_{\text{base}}(C),\; V_{S_{\text{dst}}}(t_{\text{dst}})\big)$ | 从当前作者值 $V_{\text{base}}(C)$ 平滑淡入目标轨（离散帧在 $w < \tau$ 保持作者帧，$w \ge \tau$ 切入目标帧）；完成后由 $S_{\text{dst}}$ 持续接管 |
| **无** | **无** | 不产生写入 | 不占用通道；若被其他低先序播放器驱动，则该播放器正常生效 |

> [!IMPORTANT]
> **多播放器冲突仲裁不变性**：同一个 `AnimationPlayer2D` 在内部完成双状态合成后，对每个通道 $C$ 至多提交 **1 条** `AnimationWrite2D`。两个不同实体上的 `AnimationPlayer2D` 同时竞争同一通道时，仍按场景层级先序（`scene_preorder`）由前者获胜、后者记录去重诊断 `AnimationFaultKind2D::Overridden`。

---

## 4. 双时钟状态机、打断折叠、退出时序与回环契约

### 4.1 双状态运行期结构与单步推进流水线

```mermaid
flowchart TD
    A["Stage::FixedUpdate 进入 step()"] --> B{"player_speed <= 0 ?"}
    B -- 是 --> C["冻结源时钟、目标时钟与混合时钟，复采样当前姿态"]
    B -- 否 --> D["推进当前主状态(dest)时钟与活跃源(source)时钟"]
    D --> E{"当前是否存在活跃混合 active_blend ?"}
    E -- 否 --> F["计算主状态 exit_time，调用 take_matching_transition"]
    E -- 是 --> G{"active_blend.interruptible == true ?"}
    G -- 否 --> H["跳过转移匹配（已触发的 Trigger 参数保持 true 锁存不丢失）"]
    G -- 是 --> I["以主状态(current_state = to_state)的 exit_time 匹配后续转移"]
    F --> J{"是否命中新转移 T_new ?"}
    I --> J
    H --> K["推进混合时钟 blend_clock，计算 u 与 w"]
    J -- 否, 且存在活跃混合 --> K
    J -- 否, 且无活跃混合 --> L["输出纯 current_state(t_dst) 姿态"]
    J -- "是, 且 T_new.duration_sec == 0" --> M["硬切：清空 active_blend，current_state = T_new.to_state (tick=0)"]
    J -- "是, 且 T_new.duration_sec > 0" --> N["若原在混合中则先合成为 FrozenPose 快照作为新源；否则以旧主状态 LiveClip 为新源；目标置 tick=0，新混合推进第 1 步"]
    K --> O{"u >= 1.0 - 1e-8 ?"}
    N --> O
    O -- 是 --> P["混合完成：销毁 active_blend，active_transition = None，输出纯 current_state"]
    O -- 否 --> Q["输出 Source 与 Dest 按权重 w 合成的双状态姿态"]
```

### 4.2 打断（Interruption）与连续切换的 `FrozenPose` 折叠规则

首版双状态混合器严格维持 **O(1) 状态槽上限**（任意时刻至多 1 个源姿态＋1 个实时目标 Clip，绝不堆叠无限层 Clip 树）：

1. **`current_state` 立即归属目标态**：当转移 $T_1: A \to B$ 在子步 $k_1$ 启动时，`controller.current_state` 立即设为 `"B"`，目标时钟从 `0.0 s`（`tick = 0`）起算。因此后续帧的转移匹配自然以 `"B"` 的出边（`from_state == "B"`）及 `"Any State"`（`to_state != "B"`）为准。
2. **混合中途被打断（$A \to B$ 进行到 $w_1 \in (0, 1)$ 时命中 $T_2: B \to C$）**：
   - **若 $T_2$ 为零时长硬切（`duration_sec == 0.0`）**：立即丢弃 $A \to B$ 混合上下文，`active_transition = None`，`current_state = "C"`（`tick = 0`），当步直接输出 100% `"C"` 的首帧姿态，并立即归还 `"C"` 未驱动的基准通道。
   - **若 $T_2$ 为非零时长混合（`duration_sec > 0.0`）**：
     1. 先按子步 $k_2$ 切换前瞬间已推进的 $A$ 时钟、$B$ 时钟与 $T_1$ 当前进度权重 $w_1(k_2)$，求得当前正在输出的有效合成值快照 **`BlendSource2D::FrozenPose`**（记录各受控通道在该瞬间的精确混合结果值，含连续插值结果、离散已选帧以及正在向 `baselines` 收拢的缺轨中间值）；
     2. 将新混合的源设为该 `FrozenPose`，目标设为 `"C"`（`dest_clock = 0.0 s`，`tick = 0`），重置 `blend_clock` 并立即推进 $T_2$ 的第 1 个混合步（$u_2 = \Delta t_{\text{blend}} / T_2.\text{duration\_sec}$）；
     3. 随后在 $T_2$ 混合期间，源值恒取 `FrozenPose` 静态快照，目标值实时采样 `"C"` 的推进刻度，按 $w_2$ 平滑插值至 `"C"`。
   - **收益保证**：无论玩家在连续帧内高速来回切换 `Idle -> Walk -> Run -> Idle -> Jump` 多少次，每帧最多只采样 **1~2 个 Clip**，且所有数值轨在打断瞬间保持严格 **$C^0$ 位置／颜色／透明度连续，绝无反向弹跳**。
3. **不可打断模式（`interruptible: false`）与触发器保真**：
   - 若当前活跃转移配置了 `interruptible: false`，则在 $u < 1.0$ 的所有子步内暂停调用 `take_matching_transition`；
   - 在此期间脚本或 UI 调用 `fire_trigger("Jump")` 设置的 `AnimatorParamValue::Trigger(true)` **原样保留在 `controller.parameters` 中不被清空**；待当前混合在子步 $k_{\text{end}}$ 达到 $u = 1.0$ 完成后，下一子步立即正常评估并消费该触发器。

### 4.3 退出时序（Exit Time）与三类回环（Loop / Cycle / Self-Transition）行为

| 场景类别 | 确定性时序规则 |
| :--- | :--- |
| **混合期间的 `has_exit_time` 评估** | 当 $A \to B$ 处于可打断混合期时，`current_state` 为 $B$，用于匹配 $B \to C$ 的 `exit_time` 取自 **$B$ 的归一化时间**（从 $T_1$ 触发步的 `0.0` 开始随 $B$ 时钟增长；若 $B$ 为循环 Clip 且跨过尾端，当步 `exit_time` 记为 `1.0`）。若 $T_1$ 尚未混完而 $B$ 已到达 `exit_time`，按 4.2 节 `FrozenPose` 规则平滑切入 $C$。 |
| **源／目标 Clip 自身回环（Clip Wrap）** | 源为 `LiveClip` 时：若 `from_state.looping == true`，源刻度按 `rem_euclid(duration_ticks)` 正常循环播放并淡出；若 `from_state.looping == false`（`Once`），源刻度钳制停留在末键 `duration_ticks` 平滑淡出。目标状态同理按 `to_state.looping` 决定 `Loop` 或 `Once`。 |
| **状态图往返回环（`A -> B -> A`）** | 当从 $B$ 再次触发转移回到 $A$ 时，$A$ 作为新目标从 `tick = 0.0` 重新起播；此前在 $A \to B$ 中已释放或正在向基准收拢的通道无漂移衔接，多次往返后 `baselines` 恒等于会话初始作者值。 |
| **显式自回环转移（`A -> A`）** | 当作者显式配置 `from_state == "A"` 且 `to_state == "A"`（注：`Any State` 仍保持 `to_state != current_state` 不自触发）：若 `duration_sec == 0.0` 则硬切重置 `A` 至 `tick = 0`；若 `duration_sec > 0.0`，旧 `A` 的时钟移入独立 `LiveClip` 源继续推进，新 `A` 的目标时钟从 `tick = 0` 起算，实现同 Clip 尾首平滑自叠化过渡。 |

### 4.4 Editor 预览与 `Play / Pause / Step / Stop` 会话契约

1. **Animator 面板编辑与可视化**：
   - 在 `inspector_anim2d::animator_transition` 中替换原静态提示，提供 `Blend Duration (s)`（`0.00..=5.00`，步进 `0.05`）、`Blend Curve`（`Linear | SmoothStep`）、`Sprite Switch Weight`（`0.00..=1.00`，默认 `0.50`）与 `Interruptible` 复选框；修改提交单笔可撤销资产编辑并标记 `.controller.ron` 脏状态。
   - `Play` 模式下开启 `Auto Live Link` 时，`animator_panel` 读取 `controller.active_transition = Some((ti, w))` 高亮当前混合连线（绿色）并在连线胶囊旁显示实时权重百分比（如 `50%`）。
2. **`Play / Pause / Step / Stop` 严格对称**：
   - `Play` 启动时 `F0` 发布默认状态 `tick = 0`（`active_transition = None`）；
   - `Pause` 冻结双时钟与混合进度；`Step` 精确推进 1 个 `fixed_dt` 子步；
   - `Stop` 调用 `AnimationRuntime2D::stop` 销毁所有活跃混合、`FrozenPose` 与运行期控制器副本，将全部曾被驱动通道写回 `baselines` 作者值，并恢复进入 `Play` 前挂起的 Timeline 预览状态。

---

## 5. 原创双端验收夹具、逐帧真值表与验证方案

### 5.1 原创夹具资产结构（`assets/animator-blend-2d/`）

新增独立原创纯文本／轻量像素夹具包（所有受支持资产均配备配对 `.meta` 侧车并通过 `npm run check:asset-meta` 校验；同时完整保留既有 `assets/sprite-canvas-animation/` 不做破坏性修改，直接复用其 `Animator.mscene.ron` 验证旧资产硬切回归）：

```text
assets/animator-blend-2d/
├── BlendSheet.png                      # 32x8 Nearest PNG（4 个 8x8 纯色块：slice 1=红, 2=黄, 3=青, 4=蓝, PPU=8）
├── BlendSheet.png.meta
├── BlendAtlas.spriteatlas.ron
├── BlendAtlas.spriteatlas.ron.meta
├── Animations/
│   ├── Calm.anim2d.ron                 # 60 ticks Loop：驱动槽1(SpriteFrame/Rgb/Opacity) + 槽2(ImageRgb/Opacity/Pos)
│   ├── Calm.anim2d.ron.meta
│   ├── Focus.anim2d.ron                # 60 ticks Once：驱动槽1(SpriteFrame/Opacity, 缺省SpriteRgb!) + 槽2(ImageRgb/Opacity/Pos)
│   ├── Focus.anim2d.ron.meta
│   ├── Idle.anim2d.ron                 # 60 ticks Loop（供连续打断与回环夹具使用）
│   ├── Idle.anim2d.ron.meta
│   ├── Charge.anim2d.ron               # 60 ticks Once
│   ├── Charge.anim2d.ron.meta
│   ├── Dash.anim2d.ron                 # 30 ticks Once
│   ├── Dash.anim2d.ron.meta
│   ├── Cancel.anim2d.ron               # 30 ticks Once
│   ├── Cancel.anim2d.ron.meta
│   ├── BlendDual.controller.ron        # Calm -> Focus (exit_time=0.5, blend_2d.duration_sec=0.50, switch=0.50)
│   ├── BlendDual.controller.ron.meta
│   ├── BlendInterrupt.controller.ron   # Idle -> Charge -> Dash -> Idle(回环) + Any State -> Cancel(0s硬切)
│   └── BlendInterrupt.controller.ron.meta
└── scenes/
    ├── BlendDual.mscene.ron
    ├── BlendDual.mscene.ron.meta
    ├── BlendInterrupt.mscene.ron
    └── BlendInterrupt.mscene.ron.meta
```

### 5.2 夹具一：`BlendDual.mscene.ron`（Sprite／Canvas 连续轨＋离散中点交接＋缺轨基线回退）

- **场景绑定（`fixed_dt = 1/60 s`, `speed = 1.0`）**：
  - **槽 1（`WorldSprite`）**：作者初始 `SpriteRenderer.color = [0.5, 1.0, 0.5, 1.0]`（浅绿基准色）。
    - `Calm`（`60` ticks `Loop`）：`SpriteFrame`（`0 -> slice 1`, `30 -> slice 2`）、`SpriteRgb = (1.0, 1.0, 1.0)`、`SpriteOpacity = 1.0`。
    - `Focus`（`60` ticks `Once`）：`SpriteFrame`（`0 -> slice 3`, `30 -> slice 4`）、**不含 `SpriteRgb` 轨（验证缺轨回退作者基准 `(0.5, 1.0, 0.5)`）**、`SpriteOpacity = 0.50`。
  - **槽 2（`HudCard`）**：Canvas Overlay `UiImage`，作者初始 `color = [1.0, 1.0, 1.0, 1.0]`，`anchored_position = [0.0, 0.0]`。
    - `Calm`：`ImageRgb = (1.0, 0.0, 0.0)`，`ImageOpacity = 0.20`，`AnchoredPosition` 由 `0:(0.0, 0.0)` 线性移至 `60:(60.0, 0.0)`。
    - `Focus`：`ImageRgb = (0.0, 1.0, 0.0)`，`ImageOpacity = 0.80`，`AnchoredPosition = (0.0, 60.0)`。
  - **转移配置**：`Calm -> Focus`（`has_exit_time: true, exit_time: 0.50`，`blend_2d: (duration_sec: 0.50, curve: Linear, discrete_switch_weight: 0.50, interruptible: true)`，共 `30` 个固定子步）。

| 固定帧 | 当前状态／混合权重 $w$ | 槽 1 `slice_id` | 槽 1 `SpriteRgb`（缺轨回退）与 `Opacity` | 槽 2 `ImageRgb`、`Opacity`、`AnchoredPosition` | 关键验证点 |
| :---: | :--- | :---: | :--- | :--- | :--- |
| **F0** | `Calm`（无混合） | `1` | `(1.0, 1.0, 1.0)`、`1.0` | `(1.0, 0.0, 0.0)`、`0.20`、`(0.0, 0.0)` | 初始采样 |
| **F29** | `Calm`（无混合） | `1` | `(1.0, 1.0, 1.0)`、`1.0` | `(1.0, 0.0, 0.0)`、`0.20`、`(29.0, 0.0)` | 到达 `exit_time` 前一帧 |
| **F30** | `Focus`（$w = 1/30 \approx 0.03333$） | **`2`** | `(0.98333, 1.0, 0.98333)`、`0.98333` | `(0.96667, 0.03333, 0.0)`、`0.22`、**`(29.0, 2.0)`** | 触发首步即时响应；源 `Calm` 推进至 tick `30` 切到 `slice 2`，因 $w < 0.5$ 仍展示源帧 |
| **F43** | `Focus`（$w = 14/30 \approx 0.46667$） | **`2`** | `(0.76667, 1.0, 0.76667)`、`0.76667` | `(0.53333, 0.46667, 0.0)`、`0.48`、`(22.93333, 28.0)` | 离散中点交接前最后一帧仍保持 `slice 2` |
| **F44** | `Focus`（**$w = 15/30 = 0.50$**） | **`3`** | **`(0.75, 1.0, 0.75)`**、**`0.75`** | **`(0.50, 0.50, 0.0)`**、**`0.50`**、**`(22.0, 30.0)`** | **$w = 0.50$ 精确中点**：离散帧交接至 `Focus` 的 `slice 3`；所有连续轨精确命中中值 |
| **F59** | `Focus`（$u = 30/30 = 1.0$ 完成） | `3` | **`(0.50, 1.0, 0.50)`**、`0.50` | `(0.0, 1.0, 0.0)`、`0.80`、`(0.0, 60.0)` | 混合完成（`active_transition = None`），`SpriteRgb` 无跳变归还基准色 |
| **F60** | `Focus`（纯目标态 tick `30`） | **`4`** | `(0.50, 1.0, 0.50)`、`0.50` | `(0.0, 1.0, 0.0)`、`0.80`、`(0.0, 60.0)` | `Focus` 推进至 tick `30` 正常切入 `slice 4` |

### 5.3 夹具二：`BlendInterrupt.mscene.ron`（中途打断折叠＋立即帧交接＋状态回环＋零时长硬切） & 旧资产回归

- **状态定义**：
  - `Idle`（`60` ticks `Loop`）：`ImageFrame = slice 1`，`ImageOpacity = 0.20`，`AnchoredPosition = (0.0, 0.0)`；
  - `Charge`（`60` ticks `Once`）：`ImageFrame = slice 2`，`ImageOpacity = 0.80`，`AnchoredPosition = (120.0, 0.0)`；
  - `Dash`（`30` ticks `Once`）：`ImageFrame = slice 3`，`ImageOpacity = 1.00`，`AnchoredPosition = (60.0, 90.0)`；
  - `Cancel`（`30` ticks `Once`）：`ImageFrame = slice 4`，`ImageOpacity = 0.40`，`AnchoredPosition = (-40.0, 0.0)`。
- **四条转移配置**：
  - `T0: Idle -> Charge`：条件 `GoCharge == true`，`duration_sec = 0.50`（`30` 步），`discrete_switch_weight = 0.50`；
  - `T1: Charge -> Dash`：条件 `GoDash == true`，`duration_sec = 0.25`（`15` 步），`discrete_switch_weight = 0.0`（首帧立即交接）；
  - `T2: Dash -> Idle`：`has_exit_time = true, exit_time = 1.0`，`duration_sec = 0.25`（`15` 步），`discrete_switch_weight = 0.50`（**状态图回环**）；
  - `T3: Any State -> Cancel`：触发器 `DoCancel`，`duration_sec = 0.0`（**零时长硬切打断**）。

| 激励与固定帧 | 期望状态／混合权重 | `slice_id` | `Opacity` 与 `AnchoredPosition` | 必测边界断言（容差 `1e-5`） |
| :--- | :--- | :---: | :--- | :--- |
| `F1` 前置 `GoCharge=true` -> **F14** | `Charge`（$T_0, w_1 = 14/30$） | `1` | `0.48`、`(56.0, 0.0)` | $T_0$ 正常推进至中点前夕 |
| `F15` 前置 `GoDash=true` -> **F15** | `Dash`（$T_1$ 打断启动，$w_2 = 1/15$） | **`3`** | `0.53333`、**`(60.0, 6.0)`** | **`FrozenPose` 捕获 $w_1=0.5$ 处的 `(60.0, 0.0)` 作为新源**，X 坐标保持 `60.0` 不跳变至 `120.0`；$\tau=0.0$ 当步切 `slice 3` |
| **F19** | `Dash`（$T_1, w_2 = 5/15 = 1/3$） | `3` | `0.66667`、**`(60.0, 30.0)`** | 沿直线 `(60,0) -> (60,90)` 平滑上移 |
| **F29** | `Dash`（$T_1$ 完成，`active_transition=None`） | `3` | `1.00`、`(60.0, 90.0)` | $T_1$ 在第 15 步准时收束为纯 `Dash`（此时 `Dash` 位于 tick `14`） |
| **F45**（`Dash` 达 tick `30`, `exit_time=1.0`） | `Idle`（$T_2$ 回环启动，$w_3 = 1/15$） | `3` | `0.94667`、`(56.0, 84.0)` | **`exit_time = 1.0` 自动回环**至 `Idle` |
| **F52** / **F59** | `F52`: $w_3=8/15 \ge 0.5$；`F59`: $w_3=1.0$ 完成 | `1` | `F52`: `(28.0, 42.0)`；`F59`: `(0.0, 0.0)` | 回环中点切回 `slice 1`，`F59` 完全回到 `Idle` 稳态 |
| `F65` 重进 `T0`，`F70` 前触发 `DoCancel` -> **F70** | `Cancel`（`active_transition=None`） | **`4`** | **`0.40`**、**`(-40.0, 0.0)`** | **零时长硬切打断**：当步销毁活跃混合，触发器 `DoCancel` 消费归零 |
| **旧资产回归**：既有 `Animator.mscene.ron` **F29 / F30** | `F29`: `Idle`；**`F30`: `Alert`（无混合硬切）** | `F29: 7`<br>`F30: 19` | `F30` 槽 2 立即恢复 `(1,1,1), 1.0, (0,0)` | 含旧 3D `duration: 0.25` 的历史 `.controller.ron` 保持 100% 瞬时硬切 |

### 5.4 验证命令与产物隔离纪律

遵循 [AGENTS.md](../../AGENTS.md) 规范，临时采样截图与日志统一写入 `tmp/docs-artifacts/testing-batches/animator-blend-2d/`，严禁写入 `docs/`：

1. **单任务提交前快速检查**：
   ```powershell
   python scripts/check-arch.py
   npm run check:asset-meta
   ```
2. **批次验证命令（随实现任务登记至 `docs/testing-batches.md` 按批次合并运行）**：
   ```powershell
   cargo test -p me-anim anim2d
   cargo test -p me-scene animation_2d
   cargo run --release -p me-editor -- --nographics --verify-animator-blend-2d tmp/docs-artifacts/testing-batches/animator-blend-2d/editor
   cargo run --release -p me-player -- --project tmp/docs-artifacts/testing-batches/animator-blend-2d/editor/project --scene assets/animator-blend-2d/scenes/BlendDual.mscene.ron --width 320 --height 180 --frames 44 --headless-capture tmp/docs-artifacts/testing-batches/animator-blend-2d/BlendDual-f44.png
   ```
   验收通过判据：Editor 预览／Play 与 Player 无头运行在 `BlendDual`（`F0/F29/F30/F43/F44/F59/F60`）、`BlendInterrupt`（`F14/F15/F19/F29/F45/F52/F59/F70`）及既有 `Animator.mscene.ron`（`F29/F30`）的属性误差 `< 1e-5`、sRGB 非边缘像素偏差 `<= ±1`，且 `Stop` 后作者基准值与 Undo 栈 100% 无损恢复。
