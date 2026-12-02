# Sprite 与 Canvas 动画片段事件规格

- **任务编号**：`task_14eebaf5`
- **所属分期**：[unity-capability-roadmap.md](unity-capability-roadmap.md) Phase 3A／3B（2D 动画时间轴与脚本事件闭环）
- **源码与门禁基线**：`crates/me-anim/src/{controller.rs, anim2d/{asset.rs, playback.rs, track.rs}}` · `crates/me-scene/src/{hierarchy.rs, script_host.rs, animation_2d/{assets.rs, binding.rs, pose.rs, runtime.rs}}` · `crates/me-script/src/{lib.rs, lifecycle.rs, session.rs, host_api.rs}` · `crates/me-editor/src/{timeline_2d_panel.rs, timeline_2d_actions.rs, scene_ops.rs}` · `crates/me-cli/src/build_cmd.rs` · [check-arch.py](../../scripts/check-arch.py)
- **前置规格**：[sprite-canvas-animation.md](sprite-canvas-animation.md) · [sprite-canvas-animation-ue.md](sprite-canvas-animation-ue.md) · [animator-blend-2d.md](animator-blend-2d.md) · [script-component-lifecycle.md](script-component-lifecycle.md)

---

## 1. 范围、模块切分与 `*.anim2d.ron` 事件数据模型

### 1.1 范围、非目标与架构合规边界

本规格在 [sprite-canvas-animation.md](sprite-canvas-animation.md) 定义的 2D 剪辑（`*.anim2d.ron`）、固定步时钟（`FixedClock2D`）、槽位绑定表与 `Stage::FixedUpdate` 属性采样管线基础上，定义**带强类型参数的动画片段事件标记（`AnimationEventMarker2D`）**、闭式区间扫掠与回环／跨步边界、同帧跨实体与同刻度确定性顺序、`slot: u32` 脚本接收槽解析、目标失效去重与单槽回滚隔离、旧资产兼容、Timeline 2D 编辑事务及双端 9 场景日志真值。3D 骨骼 `.timeline.ron` 事件与异步协程回调不在本规格范围。

新增与修改文件必须通过 `python scripts/check-arch.py` 门禁（单文件 `<= 600` 行，无环依赖，热路径及 `me-anim`／`me-script` 零 `serde_json`）：

| Crate | 新增／修改文件 | 行数预算 | 核心职责边界 |
| :--- | :--- | :---: | :--- |
| `me-anim` | 新增 `src/anim2d/{events.rs, event_sweep.rs}`；修改 `src/anim2d/{asset.rs, playback.rs, mod.rs}` | 单文件 `<= 240` 行 | 定义 `AnimationEventMarker2D`、`AnimationEventParam2D`、静态校验、容错加载清洗与纯数学扫掠函数 `sweep_initial_head_2d`／`sweep_interval_2d`。零 ECS、零脚本、零正则库依赖。 |
| `me-scene` | 新增 `src/animation_2d/events.rs`；修改 `src/animation_2d/{assets.rs, runtime.rs}`、`src/script_host.rs` | 单文件 `<= 320` 行 | 维护每播放器扫掠游标、待派发队列 `PendingAnimationEvents2D`、会话级单次去重故障集、结构化日志输出及 `restart_player` 重播命令。 |
| `me-script` | 新增 `src/anim_events.rs`；修改 `src/{lib.rs, host_api.rs, host_api.js, sdk_behavior.d.ts, codegen.rs}` | 单文件 `<= 550` 行 | 定义零 `serde_json` 载荷 `ScriptAnimationEventParam`、深度冻结 `eventCtx`、`call_animation_event` 多槽遍历回滚隔离及 `replayAnimation` 接口。 |
| `me-cli` | 新增 `src/anim2d_package.rs`；修改 `src/build_cmd.rs` | 单文件 `<= 390` 行 | 收集启用场景 `AnimationPlayer2D` 引用的 `*.anim2d.ron(.meta)`、可达 `*.controller.ron(.meta)` 与子图闭包，打入 Windows／WebGPU／Android 产物。 |
| `me-editor` / `me-player` | 新增 `src/timeline_2d_panel/events_ui.rs`、`src/timeline_2d_actions/events.rs`、`src/headless_anim2d_events.rs` | 单文件 `<= 460` 行 | Editor 提供置顶事件轨、多事件同刻度检视重排、Clip 本地单笔撤销、Scrub 零脚本隔离及 `--nographics --verify-animation-events`；Player 共用同一运行时与追踪日志。 |

### 1.2 事件标记数据结构与字段合法域

在 `crates/me-anim/src/anim2d/events.rs` 定义以下类型并挂载至 `AnimationClip2D`：

```rust
pub const MAX_CLIP_EVENTS_2D: usize = 1024;
pub const MAX_EVENT_FUNCTION_BYTES: usize = 64;
pub const MAX_EVENT_STRING_BYTES: usize = 256;
pub const MAX_EVENTS_PER_STEP_PER_PLAYER: usize = 64;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum AnimationEventParam2D {
    #[default]
    None,
    Int(i32),
    Float(f32),      // 序列化前强制将 -0.0 归一为 +0.0 (0x0000_0000)
    Bool(bool),
    String(String),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AnimationEventMarker2D {
    pub tick: u32,
    #[serde(default)]
    pub slot: u32,
    pub function: String,
    #[serde(default)]
    pub param: AnimationEventParam2D,
}
```

`AnimationClip2D`（保持 `version: 1` 不升版）在末尾追加 `#[serde(default, skip_serializing_if = "Vec::is_empty")] pub events: Vec<AnimationEventMarker2D>;`：

| 字段路径 | 类型与默认值 | 合法值域与规范化不变量 |
| :--- | :--- | :--- |
| `AnimationClip2D.version` | `u32`（`1`） | 固定为 `1`；严禁因新增可选 `events` 递增版本号。 |
| `AnimationClip2D.events` | `Vec<AnimationEventMarker2D>`（`[]`） | 长度 `0..=1024`；内存中始终按 `tick` 升序稳定排列（同 `tick` 多标记保持作者先后次序）；为空时 `to_ron()` 完全省略该字段（**0 新增行**）。 |
| `event.tick` | `u32`（必填） | 整数刻度闭区间 `0..=clip.duration_ticks`（含首点 `0` 与尾点 `duration_ticks`）。 |
| `event.slot` | `u32`（默认 `0`） | `0` 固定指向 `AnimationPlayer2D` 宿主实体自身（`Self`）；`>= 1` 映射 `AnimationPlayer2D.bindings` 中的目标槽位。 |
| `event.function` | `String`（必填） | 纯 ASCII 合法 JS 标识符 `^[A-Za-z_$][A-Za-z0-9_$]*$`，字节长度 `1..=64`（零正则库纯字节判定，加载不隐式裁空白）。 |
| `event.param` | `AnimationEventParam2D`（默认 `None`） | `None` \| `Int(i32)` \| 有限 `Float(f32)`（`-0.0` 自动清洗为 `+0.0`，零告警）\| `Bool(bool)` \| UTF-8 字节长 `<= 256` 的 `String`。 |

规范 `*.anim2d.ron` 片段示例：

```ron
events: [
    (tick: 0, slot: 0, function: "onClipStart", param: String("boot")),
    (tick: 15, slot: 0, function: "onComboWindow", param: Int(2)),
    (tick: 15, slot: 0, function: "onComboWeight", param: Float(0.75)),
    (tick: 30, slot: 2, function: "onBannerPulse", param: Bool(true)),
    (tick: 60, slot: 0, function: "onClipTail", param: None),
],
```

### 1.3 严格保存校验与容错加载去重契约

单条事件按固定 7 步优先级校验首个错误：`TickOutOfBounds`（`tick > duration_ticks`）$\to$ `EmptyFunction` $\to$ `FunctionTooLong`（`> 64 B`）$\to$ `InvalidFunctionIdentifier` $\to$ `ReservedFunction`（`fields` 或脚本生命周期／系统钩子名）$\to$ `NonFiniteFloat` $\to$ `StringParamTooLong`（`> 256 B`）：
1. **严格保存（`validate` / `to_ron`）**：先校验头部与 `tracks`，再逐条校验 `events` 及总数 `<= 1024`（超限报 `TooManyEvents { limit: 1024 }`）；任一项失败立即返回 `Err(ClipError2D::InvalidEvent)` 拒绝覆写磁盘文件；通过后在克隆副本稳定排序并归零 `-0.0` 写出。
2. **容错加载（`from_ron`）**：头部与 RON 语法合法时，单条非法事件或超 `1024` 溢出事件被跳过且**绝不影响有效 `tracks` 与其余合法事件的加载**（非法事件不占用 `1024` 有效配额）。加载诊断 `ClipEventDiagnostic2D` 在单份剪辑内按 `(slot, tick, function_preview_64b, reason)`（以及单桶 `TooManyEvents`）聚合累加 `skipped_count`，最后对保留事件按 `tick` 执行稳定升序排序。

### 1.4 旧资产兼容与三端构建打包规则

1. **历史资产与场景零迁移兼容**：
   - 既有无 `events` 的 `version: 1` `*.anim2d.ron` 直接解码为 `events: []`，零告警；无修改保存保留原字节（含手写格式和注释），规范格式的旧片段往返序列化保持逐字节零差异，`.anim2d.ron.meta` 的 `AssetGuid` 永不重写。
   - 旧 3D `.timeline.ron`、3D／2D `.controller.ron` 保持原结构零变更；事件存于剪辑资产内且复用现有 `bindings`，**`SCENE_SCHEMA_VERSION` 与 `MSCENE*` 魔数零递增**。
2. **`me-cli build` 三端（Windows / WebGPU / Android APK）闭包与预检**：
   - 扫描启用场景内 `AnimationPlayer2D` 引用的 `Timeline(ClipRef)` 与 `Animator(ControllerRef)` 可达状态的全部 `*.anim2d.ron(.meta)`、`*.controller.ron(.meta)` 及 `clip.sprite_frames()` 纹理闭包，原样打入目标包（WebGPU 同步登记 `mengine-web-manifest.json` 的字节数与 `blake3`，Android 写入 `assets/mengine/` 并登记 `asset-index.ron`）。
   - 缺失剪辑／控制器／源 Sprite 或 Clip 头部／RON 语法损坏时以非零退出码 `3` 硬阻断构建；单条容错事件告警、场景槽位未绑定或目标未挂脚本在构建期均放行（退出码 `0`，交由运行期单次去重 `WARN` 处理）。

---

## 2. 防漂移刻度扫掠、回环跨步边界、预览隔离与状态切换契约

### 2.1 防漂移 `f64` 时钟、`1e-8` 整数吸附与规范事件序列

1. **有效速率与无漂移刻度**：Timeline 模式下有效速率 $v_{\text{eff}} = v_{\text{player}} = \operatorname{clamp}(\text{player.speed}, 0.0, 16.0)$（非有限取 `0.0`）；Animator 模式下 $v_{\text{eff}} = v_{\text{player}} \cdot \max(\text{state.speed}, 0.0)$。`FixedClock2D` 以 `segment_start + (steps * fixed_dt) * speed` 计算精确秒数 $t$，经 `ClipTiming2D::raw_tick(t)` 映射为单调非减未回环刻度 $\tau(t)$（设 $R = \text{ticks\_per\_second},\; D = \text{duration\_ticks}$）：
   $$\tilde{\tau}(t) = t \cdot R, \qquad \tau(t) = \begin{cases} \operatorname{round}(\tilde{\tau}(t)), & |\tilde{\tau}(t) - \operatorname{round}(\tilde{\tau}(t))| \le 10^{-8} \\ \tilde{\tau}(t), & \text{otherwise} \end{cases}$$
   实现时强制执行单调钳制 `curr_raw_tick = raw_tick(curr_seconds).max(swept_raw_tick)`。
2. **首／体尾正交划分**：已稳定排序的 `clip.events`（下标 `idx` 为 `0..len`）划分为周期首子序列 $E_{\text{head}} = [e \mid e.\text{tick} == 0]$ 与周期体／尾子序列 $E_{\text{body}} = [e \mid 1 \le e.\text{tick} \le D]$。每个运行期播放器状态维护 `(swept_raw_tick: f64, head_dispatched: bool)`，初值为 `(0.0, false)`。

### 2.2 两阶段闭式扫掠算子

1. **算子 A — 初始起点闭点评估 `sweep_initial_head_2d`（对应点区间 `[0, 0]`）**：
   当播放器满足 `enabled && ancestry_active && mode == Playing && v_eff > 0.0 && !head_dispatched` 时，按 `idx` 升序产出 $E_{\text{head}}$ 中全部 `tick == 0` 标记（受 `budget` 限制），**严禁触发任何 `tick > 0`（含 `Loop` 的 `tick == duration_ticks`）标记**，随后立即置 `head_dispatched = true, swept_raw_tick = 0.0`。
2. **算子 B — 子步左开右闭扫掠 `sweep_interval_2d`（对应区间 $(\tau_0, \tau_1]$，$\tau_1 \ge \tau_0 \ge 0$）**：
   - 若 `events.is_empty() || tau_1 <= tau_0`：更新 `swept_raw_tick = tau_1`，产出 `0` 条。
   - **`WrapMode2D::Once`**：若 $\tau_0 \ge D$ 则短路产出 `0` 条；若 $0 \le \tau_0 < D$，令 $b = \min(\tau_1, D)$，按序产出 $E_{\text{body}}$ 中满足 $\tau_0 < e.\text{tick} \le b$ 的标记，最后无条件置 `swept_raw_tick = tau_1`。
   - **`WrapMode2D::Loop`（逐周期展开）**：从起始周期 $c = \lfloor \tau_0 / D \rfloor$（若浮点舍入使 $cD > \tau_0$ 且 $c > 0$ 则减 `1`）递增循环，记 $S_c = cD,\; T_c = (c + 1)D$：
     1) 若 $S_c \ge \tau_1$ 退出循环；否则取本周期局部左开右闭区间 $a_c = \max(\tau_0 - S_c, 0.0),\; b_c = \min(\tau_1 - S_c, D)$；
     2) **先扫本周期体与周期尾**：按序产出 $E_{\text{body}}$ 中满足 $a_c < e.\text{tick} \le b_c$ 的标记（当 $b_c == D$ 时精确触发第 $c$ 圈 `tick == duration_ticks` 尾点标记 `1` 次）；
     3) **后扫下一周期回环首**：当且仅当 $b_c == D \land (\tau_1 > T_c \lor \text{allow\_terminal\_reentry})$ 为真时，按序产出 $E_{\text{head}}$（第 $c + 1$ 圈 `tick == 0` 首点标记）；
     4) 若产出数达当步配额 `budget`（`64`）且仍有命中，置 `truncated = true` 并立即退出循环；若 $T_c \ge \tau_1$ 退出循环，否则 $c \leftarrow c + 1$；循环结束无条件置 **`swept_raw_tick = tau_1`**。

### 2.3 九类关键时序场景事件次数与顺序真值契约

| 场景类别 | 精确触发次数、先后次序与状态边界规则 |
| :--- | :--- |
| **(a) 正向常规播放** | `F0`（`step = 0`）触发 `tick == 0` 恰好 `1` 次；后续每个 `FixedUpdate` 子步扫描 $(\tau_0, \tau_1]$，`F1` 从 `(0.0, \tau_1]` 开始绝不重触 `tick == 0`；分数刻度推进跨过整数 `k` 当步触发 `1` 次，精确踩中整数 `k` 当步触发 `1` 次且下步左开排除不重触。 |
| **(b) `Loop` 多圈回环** | 跨越或恰好到达回环边界 $T_c = (c + 1)D$（如 $D=60$ 的 `F60`）时，**严格先按 `idx` 升序触发第 $c$ 圈全部 `tick == duration_ticks` 尾标记 `1` 次，紧接着按 `idx` 升序触发第 $c + 1$ 圈全部 `tick == 0` 首标记 `1` 次**；下一子步 `F61` 扫描 `(60, 61]` 局部 `(0, 1]`，首尾标记触发 **`0` 次**。 |
| **(c) 大步跨多刻度／多整圈** | 高倍速（如 `speed = 4.0` 或 `16.0`）单子步跨过多个非采样刻度或 $K \ge 1$ 个完整周期时，按周期号递增完整展开每圈 `E_body -> 下一圈 E_head`。单播放器单步硬上限为 **`MAX_EVENTS_PER_STEP_PER_PLAYER = 64`**（保早弃晚，记 `1` 次去重 `WARN`，游标仍强制前移至 $\tau_1$ 防后续帧补发积压，最多迭代 $\le 66$ 圈保证 $O(1)$ 上界）。 |
| **(d) `Once` 末帧停火与显式重播** | 首次满足 $\tau_0 < D \le \tau_1$ 当步触发 `tick == duration_ticks` 恰好 `1` 次；后续继续保持末帧姿态的所有子步因 $\tau_0 \ge D$ 触发 **`0` 次**。仅当显式调用 `restart_player`（JS `ctx.replayAnimation`）、`stop -> play`、非 `Paused` 态调用 `play`、切换 `driver` 或全局 `Stop -> Play` 时重置 `(0.0, false)`，重新完整触发 `tick == 0..=duration_ticks`。 |
| **(e) `Paused`、`speed == 0` 与 `tick_edit_only`** | `pause_player` 冻结时钟并保留游标，暂停期与 `tick_edit_only`／`Stage::Animation::refresh` 恒触发 **`0` 次**；`resume_player` 从原 `swept_raw_tick` 续扫 `(prev, curr]`，不重触 `0` 或暂停刻度。`F0` 即 `speed == 0` 时保持 `head_dispatched = false` 触发 `0` 次，待 `speed > 0` 当步补发 `tick == 0`；中途降速为 `0` 期间触发 `0` 次。 |
| **(f) Editor Timeline 预览与拖动（Scrub）** | 非全局 Play 态（`!state.is_playing`）下，一切标尺正向／反向／往返 Scrub、局部预览 `▶` 播放与单步 `◂/▸` **严禁启动 `QuickJsVm` 或执行任何用户脚本回调（恒为 `0` 次）**、严禁改写作者 `World` 或置位 `scene_dirty`，仅驱动视觉姿态采样与事件旗帜 UI 高亮。 |
| **(g) Animator 状态切换（硬切与混合）** | • **无退出时间硬切（`G1`: `has_exit_time == false`）**：源状态当步产出 **`0` 条**事件，同子步切入目标状态 `tick = 0` 并触发目标态 `tick == 0` 事件 `1` 次。<br/>• **带退出时间转移（`G2`: `has_exit_time == true`）**：令 $\tau_{\text{exit}} = \max(\tau_{\text{prev}}, \min(\tau_{\text{curr}}, \operatorname{snap}((c_{\text{prev}} + e_{\text{norm}})D_{\text{src}})))$；先对源状态扫描 $(\tau_{\text{prev}}, \tau_{\text{exit}}]$ 且强制传 **`allow_terminal_reentry = false`**（命中退出点及 `exit_time=1.0` 源尾点事件，禁止源态回环重入下一圈 `tick=0`，越过退出点后的源事件不触发），随后同子步切入目标状态触发目标态 `tick == 0` 事件 `1` 次。<br/>• **`blend_2d.duration_sec > 0.0` 双状态混合兼容**：触发转移当步同 G1／G2；后续交叉混合进行期（$u \in (0, 1)$）由**主导目标状态独占派发事件**，退场源状态仅采样视觉混合姿态、不再触发后续事件。 |
| **(h) 同帧跨播放器与同刻度全序** | 跨播放器严格按实时树深度优先先序 `me_scene::hierarchy::scene_preorder`（`(preorder_rank, entity.to_bits())`，覆盖含纯 Canvas／空节点在内的全部场景实体，父先于子、同级按 `SiblingIndex` 升序）排列；同播放器按状态切换先后与周期展开序；同刻度多标记按 `clip.events` 声明下标 `idx` 升序。 |

---

## 3. 帧内五阶段管线、脚本接收槽协议与四维故障隔离

### 3.1 `Stage::FixedUpdate` 子步五阶段顺序与回调修改生效拍点

每个固定子步 $k$ 内严格串行执行以下 5 个阶段（`F0` 初始化在 `begin_play_session` 完成 `onAwake -> onEnable` 后立即执行一次初始阶段 `4a -> 4b -> 5`）：

1. **`me_script::ScriptFixedUpdate`**：执行 `onStart -> onFixedUpdate(ctx, fixed_dt)`（此处提交的 `replayAnimation`、`setAnimationPaused`、`setAnimatorBool/Float` 在本子步阶段 4a 立即生效）；
2. **`me_app::PhysicsFixedUpdate`**：同步刚体并推进物理步；
3. **`me_script::ScriptPhysicsEvents`**：派发 `onTriggerEnter2D` 等物理事件；
4. **`AnimationPlugin2D::fixed_step`**：
   - **4a（步进与收集）**：按 `scene_preorder` 推进活动播放器时钟与状态机，将命中事件追加至 `PendingAnimationEvents2D`；
   - **4b（采样与写姿态）**：完成全部通道属性采样、`baselines` 归还与 `World`／`QuadVisualOverrides2D` 写入，释放 `AnimationRuntime2D` 借用；
5. **`AnimationPlugin2D::dispatch_animation_events_2d`**：`take()` 取出当步队列，在每条事件派发前复核所属播放器仍激活且非 `Stopped`，逐条解析目标并调用脚本（因此回调内读取 `getTransform / getText` 观测到的恒为本子步阶段 4b 已落地的最新姿态）。

**回调内宿主写入生效拍点**：
- `setText`、`setPosition / setTransform`、`setSpriteOrder`：当前槽 `commit` 瞬间写入 `World` 并刷新 `HostBridge` 快照，**同子步后续脚本槽立即可见，且在当前渲染帧立即呈现**；
- `setActive(target, active)`：当前槽 `commit` 时立即执行 `PlaySession::reconcile` 结算 `onDisable` 或 `onAwake -> onEnable`，同子步队列中尚未派发的后续事件立即按新激活态执行跳过判定；
- `setAnimationPaused`、`setAnimatorBool / Float`、`replayAnimation`：在阶段 5 回调内调用时不回溯重跑本子步阶段 4a，**自下一固定子步 $k + 1$ 起精确生效**（本子步已入队的同刻度后续标记照常完成派发，且单步累计受 `64` 条硬上限约束防自重播死循环）。

### 3.2 `slot: u32` 目标解析与接收脚本槽扫描规则

1. **目标实体解析（与属性轨共享 `bindings`，严禁按名称猜测）**：
   - 先复核 `player` 存活、`player.enabled`、非 `Stopped` 且 `ancestry_active(player)`（否则判为 **`PlayerInactive`**）；
   - **`slot == 0`**：固定解析为宿主实体自身 `target_entity = player`；
   - **`slot >= 1`**：查询 `player.bindings().get(&slot)`：`None` 判为 **`BindingMissing`**；`Missing(id)` 或句柄已销毁／缺 `LocalTransform` 判为 **`TargetMissing`**；目标存活但 `!ancestry_active(target)` 判为 **`TargetInactive`**；存活且激活则进入脚本槽扫描。
2. **接收脚本槽 `0..S-1` 升序扫描与保留名拦截**：
   - 若 `event.function` 命中 `fields` 或 `Hook::ALL` 内置生命周期／系统钩子名（`onAwake`、`onEnable`、`onStart`、`onFixedUpdate`、`onUpdate`、`onDisable`、`onDestroy`、`onCanvasClick`、`onTriggerEnter2D` 等），严禁调用内置钩子，直接按未实现处理。
   - 按 `target_entity` 的 `ScriptComponents.slots[0..S-1]` 升序遍历：未赋值或 `slot.enabled == false` 跳过；已 `Faulted` 熔断槽记 `had_faulted = true` 跳过；对健康启用槽检查实例自有属性 `instance[event.function]`：
     - `undefined` 或 `null`：该槽未实现此事件，静默跳过（零报错、零熔断）；
     - 非函数值：触发该槽 `TypeError` 单槽回滚熔断；
     - JS `Function`：以该槽专属 `instance` 为 `this` 同步执行 `fn.call(instance, param, eventCtx, ctx)`（返回 `Promise` 视为异步违规触发单槽回滚熔断）。
   - 若无任何健康启用槽且 `!had_faulted`，返回 **`NoEnabledScript`**；若全部启用槽此前已熔断，返回 `SkippedFaultedSlots`（不叠加次生 `WARN`）；若存在健康启用槽但均未导出该函数，返回 **`MissingEventHandler`**。

### 3.3 零 `serde_json` 参数与深度冻结 `eventCtx` 契约

`QuickJsVm` 直接通过 `rquickjs` 原生 API 构造参数并调用 `Object.freeze` 深度冻结 `eventCtx` 及 `eventCtx.playerEntityId`（尝试修改立即抛严格模式 `TypeError`）：

```typescript
export type AnimationEventParam = number | boolean | string | undefined;

export interface AnimationEventContext {
  readonly clipName: string;
  readonly stateName: string | null; // Animator 填源状态名，Timeline 填 null
  readonly tick: number;             // 0..=duration_ticks
  readonly slot: number;             // 0 为播放器自身，>= 1 为绑定槽
  readonly playerEntityId: EntityId; // 冻结 { readonly lo: number, readonly hi: number }
}

export type AnimationEventHandler = (
  param: AnimationEventParam,
  eventCtx: AnimationEventContext,
  ctx: ScriptContext,
) => void;
```

### 3.4 六类目标失效单次去重 `WARN` 与单槽故障四维隔离

1. **跨循环持久去重告警**：`PlayerInactive`、`BindingMissing`、`TargetMissing`、`TargetInactive`、`NoEnabledScript`、`MissingEventHandler` 六类跳过条件全部定级为 **`WARN`**（绝不升格为 `ERR` 或触发 `Error Pause`），以 `AnimationEventFaultKey2D { player, clip, slot, target_id, function, kind }` 在会话期持久去重——即使 `Loop` 剪辑重复跨越同一失效标记千次，仅在首次命中时输出 **`1` 条 `WARN`**；待该 `(player, clip, slot, function)` 修复并成功派发一次（或 `Stop -> Play` 重建会话）后清除锁存。
2. **单槽异常四维 100% 隔离**：当某个匹配槽 `Slot i` 抛错、宿主写入越界抛 `RangeError`、超过 `50 ms` 看门狗超时或触发 `128 MiB` OOM 时：
   - **本槽原子回滚**：直接销毁 `Slot i` 当次私有 `Invocation.ops`（`World`、动画与 UI 零脏写），输出 **`1` 条带源码行列号的 `ERR`**，将 `Slot i` 标为本轮会话 `Faulted`（后续循环帧不再调用 `Slot i`）；
   - **同实体前后槽隔离**：前序 `Slot 0` 已提交的写入完整保留，后续健康 `Slot 1` 新建干净 `Invocation` 照常执行并提交；
   - **其余事件隔离**：同子步队列内剩余事件继续按 FIFO 完整派发；
   - **视觉属性轨隔离**：同子步及后续帧的全部 Sprite／Canvas 属性轨道采样 100% 正常生效。

---

## 4. Timeline 2D 事件编辑、单笔撤销与 `Play / Stop` 会话隔离

1. **置顶事件子轨与多事件同刻度检视**：
   - 在 `Timeline2dRuler` 正下方常驻固定 `22.0 px` 高事件行（左侧 `Tl2dEventHeader` + `Btn_Tl2dAddEvent`，右侧泳道 `Tl2dEventLane` 与刻度旗帜 `Tl2dEventMarker_{tick}`；内部装饰子节点强制带 `"::"` 冒泡，细线显式设 `corner_radius: 0.0`）。
   - 同一整数刻度存在 $K \ge 2$ 条事件时绘制双层旗帜与 `×{K}` 胶囊，重复单击循环切换同刻度子项，底部 `Tl2dEventFooter` 提供 `[◂]/[▸]` 切换、`[↑]/[↓]` 同刻度派发重排、`[+ Same Tick]` 追加及 `Tick / Slot / Function / Param` 编辑（新建默认函数名 `"onAnimEvent"`）。
   - **水平拖移非覆盖追加**：将事件拖至已有 $M$ 条事件的刻度 `to_tick` 时，追加至该刻度末尾变为 $M + 1$ 条，**严禁覆盖丢失目标刻度原有事件**。改小 `duration_ticks` 时，在同一笔 `Clip` 编辑事务内将越界关键帧与越界事件统一钳制至 `new_duration_ticks`（保持原先后顺序）。
2. **双域撤销与 `Play / Stop` 物理隔离**：
   - 一切事件增删改、重排与松手拖移仅向 `state.anim2d.documents`（`History<AnimationClip2D>`）压入 **`1` 笔记录**，场景 `TransactionLog` 压栈数为 **`0`** 且 `state.scene_dirty` 保持不变。
   - `Enter Play` 挂起 `PreviewSession2D`、封存编辑场景快照并从磁盘加载冻结剪辑与全新 `QuickJsVm`（Play 期间 Timeline 只读跟随 `runtime_tick`）；`Stop` 彻底销毁运行期队列、`AnimationRuntime2D` 与 `QuickJsVm`，100% 还原作者场景、`TransactionLog`、`pre_play_dirty`、未保存 `Clip *` 历史栈、`event_selection` 及挂起的预览刻度。

---

## 5. 原创验收夹具、全场景日志真值表与双端后台验证规程

### 5.1 原创确定性夹具包（`assets/animation-clip-events/`）

夹具包包含纯代码生成的 `32×8` 四格纯色纹理 `Textures/EventStrip.png`（切片 `1..=4`）、7 份 `*.anim2d.ron`、1 份 `Combat.controller.ron`、5 份 ES Module `.js` 脚本及 9 份 `*.mscene.ron`（共 23 对资产与 `schema_version: 2` `.meta` 侧车，视口 `320×180`）：
- **`ForwardOnce.anim2d.ron` / `ForwardLoop.anim2d.ron`**（`ticks_per_second: 60, duration_ticks: 60`，分别 `Once` / `Loop`）：含 `SpriteFrame`（`slot 1`）、`ImageOpacity + AnchoredPosition`（`slot 2`）及 5 条事件：`idx=0 (tick=0, slot=0, onClipStart, String("boot"))`、`idx=1 (tick=15, slot=0, onComboWindow, Int(2))`、`idx=2 (tick=15, slot=0, onComboWeight, Float(0.75))`、`idx=3 (tick=30, slot=2, onBannerPulse, Bool(true))`、`idx=4 (tick=60, slot=0, onClipTail, None)`。
- **`MicroLoop.anim2d.ron`**（`D=12, Loop`）：含 `(0, onMicroHead, Int(1))`、`(5, onMicroMid, String("mid"))`、`(12, onMicroTail, Bool(true))`。
- **`Combat.controller.ron`**：默认态 `"Idle"`（`CombatIdle.anim2d.ron`, `D=60, Loop`，含 `0:onIdleBegin`, `15:onIdleBreath`, `30:onIdleExitReady`, `45:onIdleLate`）到 `"Attack"`（`CombatAttack.anim2d.ron`, `D=30, Once`，含 `0:onAttackStart`, `12:onAttackHit(slot=2)`, `30:onAttackEnd`）配置两条硬切转移（`blend_2d.duration_sec = 0.0`）：① `has_exit_time: true, exit_time: 0.5, condition: None`；② `has_exit_time: false, condition: Some((param: "ForceAttack", op: IfTrue, threshold: 0.0))`。
- **`InvalidTargets.anim2d.ron`**（`D=30, Loop`）：含 `0:onCycleHealthyStart(slot=0)`、`10:onMissingEntityHit(slot=1 -> Missing(9999))`、`15:onInactivePanelHit(slot=2 -> active:false)`、`20:onUndefinedHandlerX(slot=0)`、`25:onUnboundSlotHit(slot=3)`、`25:onScriptlessTargetHit(slot=4)`、`30:onHealthyBannerEnd(slot=5)`。
- **`FaultIsolation.anim2d.ron`**（`D=30, Loop`）：含 `15:onImpactCheck(slot=0)`（宿主同挂 `slots[0]=FaultyEventSlot0.js` 先写脏文本与脏坐标再 `throw Error("Slot0EventBoom")`、`slots[1]=HealthyEventSlot1.js` 写正常文本）与 `20:onBannerFollowUp(slot=2)`，并带 `SpriteFrame` 与 `UiImage` 连续轨道。

### 5.2 双端一致结构化追踪日志协议（零 `serde_json`、零句柄位漂移）

当活动剪辑包含事件时，Editor 与 `me-player` 共用 `crates/me-scene/src/animation_2d/events.rs` 格式化输出以下四类确定性单行记录（统一输出 `SceneName` 与 `record_id: u64`，双端逐字符全等）：

```text
AnimEventSlot2D seq=<u64> sub=<usize> step=<u64> target="<name>" target_id=<u64> script_slot_idx=<usize> script_slot_id=<u32> fn="<fn>" status=<COMMIT|ROLLBACK> ops=<usize> error=<"-"|"<msg>">
AnimEvent2D seq=<u64> step=<u64> player="<name>" player_id=<u64> state=<"<state>"|-> clip="<clip>" tick=<u32> idx=<usize> slot=<u32> target="<name>" target_id=<u64> fn="<fn>" param=<none|int(v)|float(v:.6)|bool(b)|str("s")> slots_ok=<u32> slots_err=<u32>
AnimEventWarn2D warn_seq=<u64> step=<u64> kind=<FaultKind> player="<name>" player_id=<u64> state=<"<state>"|-> clip="<clip>" tick=<u32> idx=<usize> slot=<u32> target_id=<u64|-> fn="<fn>"
AnimEventSummary2D steps=<u64> dispatched=<u64> slot_commits=<u64> slot_rollbacks=<u64> skipped=<u64> warnings=<u64>
```

### 5.3 九大验收场景逐帧事件次数、顺序与摘要真值总表

| 场景与目标文件 | 运行步数与关键节点 | 精确派发顺序（`step: fn`）与核心边界真值 | `AnimEventSummary2D` 真值 |
| :--- | :---: | :--- | :--- |
| **(1) 正向播放**<br/>`ForwardOnce.mscene.ron` | `F0..F60`<br/>（另单独测 `F0`） | `F0(0): onClipStart("boot")` $\to$ `F15: onComboWindow(2) -> onComboWeight(0.750000)`（同刻度升序）$\to$ `F30: onBannerPulse(true)`（`slot=2`）$\to$ `F60: onClipTail(none)`；`F1` 零重触 `tick=0`。 | `F0`: `steps=0 dispatched=1`<br/>`F60`: `steps=60 dispatched=5 slot_commits=5 slot_rollbacks=0 skipped=0 warnings=0` |
| **(2) 多圈回环**<br/>`LoopMultiCycle.mscene.ron` | `F0..F125` | `F0: Start`；`F15: Window->Weight`；`F30: Pulse`；**`F60: onClipTail -> onClipStart`（先第 0 圈尾后第 1 圈首）**；`F61..F74` 零触发；`F75: Window->Weight`；`F90: Pulse`；**`F120: onClipTail -> onClipStart`**；`F121..F125` 零触发。 | `steps=125 dispatched=11 slot_commits=11 slot_rollbacks=0 skipped=0 warnings=0` |
| **(3A) 4倍速跨步**<br/>`LargeStepSpeed4.mscene.ron` | `F0..F32`<br/>（`speed=4.0`） | 采样点全为 `4` 的倍数但零漏检：`F0: Start`；`F4(12..16]: Window->Weight`；`F8(28..32]: Pulse`；`F15(56..60]: Tail->Start`；`F19: Window->Weight`；`F23: Pulse`；`F30(116..120]: Tail->Start`。 | `steps=32 dispatched=11 slot_commits=11 slot_rollbacks=0 skipped=0 warnings=0` |
| **(3B) 单步超整圈**<br/>`LargeStepMultiWrap.mscene.ron` | `F0..F3`<br/>（`D=12, speed=16`） | `F0: Head`；`F1(0..16]: Mid -> Tail -> Head`；`F2(16..32]: Mid -> Tail -> Head -> Mid`；**`F3(32..48]`: `Tail -> Head -> Mid -> Tail -> Head`（单步双回环 5 事件）**。 | `steps=3 dispatched=13 slot_commits=13 slot_rollbacks=0 skipped=0 warnings=0` |
| **(4) 停火与显式重播**<br/>`OnceReplay.mscene.ron` | `F0..F90` / `F0..F160` | 首轮 `F0..F60` 派发 `5` 次；**`F61..F90` 钳制停火派发 `0` 次**；`F91` 阶段 1 调用 `replayAnimation` 当步触发 `onClipStart` 并推进至 `1.0`，随后 `F105: Window->Weight`、`F120: Pulse`、`F150: Tail`、`F151..F160` 再次停火。 | `F90`: `steps=90 dispatched=5`<br/>`F160`: `steps=160 dispatched=10 slot_commits=10 slot_rollbacks=0 skipped=0 warnings=0` |
| **(5) 暂停与 `speed=0`**<br/>`PauseResume.mscene.ron` | `F0..F30` / `F0..F80` | `ZeroSpeedActor(speed=0)` 全程 **`0` 次**；`PlayerHost` 在 `F15` 的 `onComboWindow` 置 `Paused`，同刻度 `onComboWeight` 正常完成（累计 `3` 次），**`F16..F30` 冻结 `0` 次**，`F31` 恢复后不重触 `0/15`，顺延至 `F45: Pulse`、`F75: Tail`。 | `F30`: `steps=30 dispatched=3`<br/>`F80`: `steps=80 dispatched=5 slot_commits=5 slot_rollbacks=0 skipped=0 warnings=0` |
| **(6) 编辑预览拖动**<br/>`ForwardOnce.mscene.ron`（Edit） | 正向／反向／往返 Scrub + 局部预览 2 圈 | 视口姿态与 `CursorHit` 旗帜正常刷新，`PendingAnimationEvents2D` 长度恒为 `0`，**JS 回调触发严格 `0` 次**，`Status_EventText == "Edit:Ready"`，`scene_dirty == false`。 | Edit 态零 `AnimEvent*2D` 派发 |
| **(7) Animator 硬切**<br/>`AnimatorSwitch.mscene.ron` | `F0..F70` | `F0: Idle/onIdleBegin`；`F15: Idle/onIdleBreath`；**`F30` 命中 `exit_time=0.5`：先 `Idle/onIdleExitReady(tick=30)` 后 `Attack/onAttackStart(tick=0)`**（`onIdleLate(45)` 永不触发，`HudBanner` 归还基准 `(0,0)`）；`F42: Attack/onAttackHit(tick=12)`；`F60: Attack/onAttackEnd`；`F61..F70` 停火 `0` 次。（条件硬切 `G1` 分支在 `F30` 仅触发 `onAttackStart`）。 | G2：`steps=70 dispatched=6 slot_commits=6 slot_rollbacks=0 skipped=0 warnings=0`；G1：`steps=70 dispatched=5 slot_commits=5 slot_rollbacks=0 skipped=0 warnings=0` |
| **(8) 目标失效去重**<br/>`InvalidTargets.mscene.ron` | `F0..F95`（3 圈又 5 刻度） | 健康槽在 `F0(1), F30(2,3), F60(4,5), F90(6,7)` 正常派发 `7` 次；第 0 圈 `F10/F15/F20/F25(×2)` 首次命中 5 类失效输出 `warn_seq=1..5`；**第 1、2 圈重复命中 10 次全部静默跳过（新增告警 `0` 条）**，`SpriteFrame` 正常切帧。 | `steps=95 dispatched=7 slot_commits=7 slot_rollbacks=0 skipped=15 warnings=5` |
| **(9) 单槽故障隔离**<br/>`FaultIsolation.mscene.ron` | `F0..F60`（2 圈） | `F15`: `slots[0]` 抛错触发 **`ROLLBACK ops=2`**（`Guard_StatusText` 保持 `"Guard:CleanInit"`、坐标保持 `(0,0,0)`，记 `1` 条 `ERR` 并熔断 `slots[0]`），同实体 `slots[1]` **`COMMIT ops=1`** 更新 `"Slot1:OK#1@T15:impact"`；`F20` 触发 `onBannerFollowUp`；第 2 圈 `F45` 跳过已熔断 `slots[0]`（**`0` 条新 `ERR`**）并执行 `slots[1]` `#2`；全程 Sprite／UiImage 轨道 100% 生效。 | `steps=60 dispatched=4 slot_commits=4 slot_rollbacks=1 skipped=0 warnings=0` |

### 5.4 双端无窗口验证规程与零残留清理契约

1. **Editor 自动验收入口 `--nographics --verify-animation-events <out_dir>`**：在隔离临时目录依次验证 Timeline 事件增删／同刻度重排／非覆盖拖移单笔撤销、场景 `(6)` Scrub 零触发、场景 `(1)`～`(5)` 与 `(7)`～`(9)` 的追踪日志导出、`Stop` 快照与双域脏标 100% 恢复，以及连续两轮 `Play -> F15 -> Stop` 下熔断槽重建恢复。
2. **双端逐行对账与强制自清理**：批次验证脚本调用 `me-player --headless-capture` 跑完上述全部帧点，提取双端 `AnimEvent(Slot|Warn|Summary)?2D` 行，比较条数和每个索引的原行，任意漏行、增行、换序或计数差均非零退出；所有临时工程副本、日志与 PNG 置于临时隔离目录并在 PowerShell `try ... finally` 块中强制清理进程与目录，严禁污染 `docs/` 或残留编译／烘焙缓存。

### 5.5 当前入口与执行交接（`task_9a7780a9`）

核验基线 `rewrite/v2@746624d`。共用 §1～5 和 [UE §5](animation-clip-events-ue.md)。九类场景包括 (3A)、(3B) 两组独立速度夹具，(6) 复用 `ForwardOnce` 在 Editor Edit 态验收。固定候选汇合下列交付。

| 交付 | 复用入口与边界 |
| --- | --- |
| 片段、共享运行时与脚本 | 在 `crates/me-anim/src/anim2d/{asset,playback}.rs` 扩展 v1 可选事件与纯扫掠，沿用现有时钟及排序。`crates/me-scene/src/animation_2d/runtime.rs` 的固定步已排在 `ScriptPhysicsEvents` 后，复用 `scene_preorder`、`AnimationPlayer2D.bindings` 和姿态发布。完成本步姿态后释放运行时借用再向脚本派发。脚本接收复用 `me-script` 单槽 `Invocation`、`VmRuntime` 的 `this`、同步检查及熔断。保留名校验使用共同纯规则，和 `Hook::ALL` 一致，片段解析与验收无需脚本 VM。 |
| F0 与 Edit 预览 | Editor `scene_ops.rs` 的 Play 启动和 Player `main.rs`／`presentation.rs` 将 F0 派发接到脚本会话就绪、Clip 加载且姿态发布之后，首个输入或渲染之前。每次会话仅执行一次、不推进固定步。普通 `AnimationRuntime2D::refresh`、资源重建、捕获和 Timeline 局部预览没有派发权限。 |
| Timeline 与原生交互 | `crates/me-editor/src/timeline_2d_{panel,actions}` 延用 Clip 文档历史和预览覆盖，Inspector 绑定延用场景事务。两类历史独立。可先以 §1.2 字段与 §5.3 真值准备事件布局和控件断言，汇合后验证实际绑定、保存与 Play／Stop。方法候选只使用可静态取得的脚本信息，Edit 预览和拾取器均无需实例化用户脚本。 |
| 夹具与载荷 | 夹具资产与侧车按 §5.1 并行准备。CLI 依 §1.4 复用 `AnimationAssets2D` 的可达 Clip 规则和现有构建收集入口，核对独立片段、控制器间接引用、Sprite 和侧车的产物闭包。缺失或整体损坏资产阻断出包，单条可恢复事件或未绑定槽允许出包。 |

### 5.6 固定候选判据与旧档控制组

- **旧资产。** 既有 `.anim2d.ron` 加载出空事件、零事件告警，无修改的保存保留原文件与侧车字节。已有 2D／3D Controller、Timeline、场景和 `MSCENE24` 读写维持当前结果，功能本身不占用新场景版本。含合法语法和有效类型但业务校验失败的单条事件按 §1.3 容错；整体语法或类型解码失败仍按损坏资产处理。保留名在保存时拒绝，在容错加载时隔离，运行时保留防御性拦截。
- **双端机器验收。** 同一固定 Release Editor／Player 在 §5.3 各帧点核对有序事件、槽位提交／回滚、跳过与告警。日志使用稳定实体 ID，按序逐项对账。G1 用隔离副本只保留条件转移，在 F30 启用 `ForceAttack`，避免与 G2 的转移优先级互相影响。追加同刻度多标记、跨播放器、状态切换与 64 条截断控制组，确认游标前移、下一步无补发。预览零派发、零 VM 调用、零作者写入，单独在 Editor Edit 验收。有效回调必须读到本步已发布姿态。
- **Editor 交互与打包。** Editor 的 `--nographics --verify-animation-events` 输出 UE-AE-01～06 的真实控件和事务结果；视觉走查复用同一 Editor 及九类事件回执。符合 §1.4 时，固定 CLI 输出 Windows／WebGPU／Android 载荷证据，分别标注构建、闭包和原生运行的实际覆盖。回执留在 `tmp/docs-artifacts/testing-batches/animation-clip-events/`，摘要登记 `docs/testing-batches.md`。
