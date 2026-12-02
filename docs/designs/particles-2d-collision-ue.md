# 2D CPU 粒子碰撞配置与 Scene 轨迹反馈界面 UE 规格

- **关联任务**：`task_fc6f9365`（设计粒子碰撞配置与 Scene 轨迹反馈）
- **本轮校准**：`task_767493de`，依据系统规格 §5.5（`task_e3d053d3`）。固定 Release 双端验收 `task_a98d2be4` 与原生走查 `task_7609bf88` 共用下列用例编号和证据口径。
- **上游技术规格**：[particles-2d-collision.md](particles-2d-collision.md)（`task_55d63361`，基线提交 `917240f`）
- **前置视觉基线**：[particles-2d-ue.md](particles-2d-ue.md) · [particles-2d-gpu-ue.md](particles-2d-gpu-ue.md) · [unity-editor-alignment.md](unity-editor-alignment.md) · [canvas-2d-editor-ue.md](canvas-2d-editor-ue.md)
- **对齐源码基线**：`crates/me-editor/src/{inspector_particle_2d.rs, inspector_particle_2d_ui.rs, inspector_particle_2d_fields.rs, particle_preview.rs, particle_preview_ui.rs, particle_preview_scene.rs, physics_2d.rs}`

---

## 1. 模块边界、自绘 UI 铁律与色板令牌

### 1.1 单文件 `<= 600` 行架构拆分契约（`scripts/check-arch.py`）

当前 `crates/me-editor/src/inspector_particle_2d.rs` 已达 `545` 行，`controls.rs` 已达 `974` 行。粒子碰撞配置与 Scene 轨迹反馈按以下子模块切分，确保 `controls.rs` 净增 `0` 行且全部文件满足 `<= 600` 行门禁：

| 模块路径 | 行数预算 | 核心职责边界 |
| --- | --- | --- |
| `crates/me-editor/src/inspector_particle_2d_collision.rs` | `<= 320` 行 | 新增子模块：承载 `Particle2DFoldCollision` 分组构建、连续滑轨草稿合并、32 层掩码浮窗适配（复用 `physics_2d::layer_label` 与 `UNITY_LAYERS`）及场景可用碰撞体四态诊断扫描；保持 `inspector_particle_2d.rs <= 570` 行、`inspector_particle_2d_ui.rs <= 380` 行。 |
| `crates/me-editor/src/inspector_particle_2d_fields.rs` | `<= 250` 行 | 增补 `collision.radius_scale`、`collision.restitution`、`collision.dampen`、`collision.lifetime_loss`、`collision.max_bounces_per_step`、`collision.max_queries_per_step` 六项文本草稿读写与区间解析。 |
| `crates/me-editor/src/particle_preview_collision.rs` | `<= 290` 行 | 新增子模块：维护 Edit 态只读 `PreviewPhysicsSnapshot2D`、`physics_snapshot_generation` 代际失效检测，以及 `Scene` 2D 视口专属碰撞圆、触点法线、消亡叉标与预算降级虚线叠加层。 |
| `crates/me-editor/src/particle_preview.rs` & `particle_preview_ui.rs` | 各 `<= 360` 行 | 将预览步进切换至 `step_with_collision(&snapshot)`，在播控条与 `Details` 折叠区展示查询预算、命中、消亡、降级计数及 `[Contacts]` 叠加层开关。 |
| `crates/me-editor/src/headless_particles_2d_collision.rs` | `<= 480` 行 | 承载 `--nographics --verify-particles-2d-collision <dir>`，执行 `P2DC-01 ~ P2DC-10` 界面命中、撤销合并、`PreviewPhysicsSnapshot2D` 往返及 `T1 ~ T6` 双端校验。 |

### 1.2 `me_ui` 自绘 UI 三项强制铁律

1. **装饰子节点 `"::"` 零死区冒泡**：所有开关、层掩码选择器、快捷修复按钮、滑轨与预览胶囊内的图标、折行文本和徽章节点，命名必须包含 `"::"`（如 `Particle2DCollisionMask::value`、`Particle2DCollisionFixAllLayers::text`、`ParticlePreviewContacts::icon`），确保 `controls_ctx::resolve_hit` 将指针命中准确冒泡至父级交互节点。
2. **细几何 `corner_radius: 0.0` 防 SDF 片元丢弃**：所有宽或高 `<= 4.0 px` 的 `UiStyle` 节点（含滑轨槽与填充条、预算水位条、`Scene` 碰撞圆线段、表面法线刻度、反射速度线段、消亡 `✕` 笔画及预算跳过虚线段）必须显式设置 `corner_radius: 0.0`，禁止沿用默认 `6.0 px` 圆角导致 `SDF_UI_WGSL` 丢弃片元。
3. **`Scene` 与 `Game` 视口严格纯净隔离**：碰撞预览粒子、有效碰撞圆、触点法线、消亡标记、预算跳过虚线与 `Particle Preview` 浮窗仅挂载于 `Scene` 视口（`view_id = 0`）覆盖层，严禁写入 `Game` 视口（`view_id = 2`）离屏纹理，确保 `Game` 视口与独立 `me-player`（`view_id = 1`）保持逐像素一致。

### 1.3 碰撞与轨迹语义色板令牌

| 语义角色 | 令牌／RGBA 常量 | 适用控件与 Scene 2D 叠加图元 |
| --- | --- | --- |
| 实心触点与外法线 | `physics_2d::SOLID`（`[0.341, 0.890, 0.537, 1.0]`，翠绿） | 正常反弹／初始重叠推出的表面触点菱形、`12 px` 单位外法线刻度线、已匹配碰撞体正常徽章 |
| 有效碰撞圆与反射矢 | `pk::IC_CANVAS`（亮青，圆周 Alpha `0.55`） | `radius_scale > 0` 时的有效世界碰撞圆 $r_{\text{world}}$ 轮廓、反弹后速度方向短箭头 |
| 寿命折损消亡标记 | `pk::ERR`（绯红） | `lifetime_loss` 致死触点 `7×7 px` 正交 `✕` 叉标、`100% Instant Kill` 徽章、非法参数边框 |
| 预算降级与空掩码告警 | `pk::WARN`（琥珀黄） | `CollisionBudgetExhausted` 诊断横幅、分支 A 跳过自由弹道虚线、分支 B 接触点钳制框、`Nothing` 空掩码提示 |
| 焦点与编辑高亮 | `pk::PINK` | 当前获焦字段／按钮 `1.0 px` 焦点框、滑轨已填充段、`[Contacts]` 开启态边框 |
| 模块关闭与被覆盖项 | `pk::MUTED` / `pk::DIM` | `collision.enabled == false` 时的折叠头副标、当 `lifetime_loss == 1.0` 时被首次即死覆盖的反弹／阻尼副说明 |

---

## 2. Inspector `Collision` 模块：默认关闭、字段联动、层过滤与可撤销编辑

### 2.1 默认关闭与历史场景零回归门控

在 `Particle System 2D` 组件内新增 `Collision` 分组，排在 `Flipbook` 后、`Rendering` 前。按分组身份保存折叠状态，既有分组继续使用原身份：

1. **新建与旧场景默认关闭**：`ParticleCollision2D::default().enabled == false`，`Collision` 分组默认折叠。打开不含 `collision` 键的历史场景（如 `assets/particles-2d/scenes/Main.mscene.ron` 或 `T6_LegacyEmitter`）时，折叠头右侧显示中性静默胶囊 `[Off]`，`scene_dirty` 保持 `false`，每固定步发起 `0` 次物理查询。
2. **折叠头勾选即启停**：分组标题采用带独立复选框的 `component_header_checkable`（折叠按钮 `Particle2DFoldCollision` + 启用开关 `Particle2DCollisionEnabled` + 右侧状态胶囊 `Particle2DFoldCollision::badge`）。用户无需先展开分组即可一键切换 `enabled`，也无需因关闭开关而丢失已调好的子参数。
3. **关闭态可预配与归档保真**：遵循上游规格 [particles-2d-collision.md §1.2–1.3](particles-2d-collision.md)，当 `collision.enabled == false` 且展开分组时，顶部显示静默横幅 `"Collision disabled (0 queries/step). Sub-fields are saved when modified and validated on commit."`，子字段标签使用 `pk::MUTED` 弱化视觉权重，但在 Edit 态与 `Repair Parameters` 草稿态仍保持可编辑与校验；执行 `Ctrl+S` 时，若 `collision.is_default() == true` 则省略 `collision` 键，否则完整写出 `collision` 块。

```text
▾ [✓] Particle System 2D                                 [CPU]  ⋮
  ▸ Main
  ▸ Emission
  ▸ Shape & Motion
  ▸ Appearance & Lifetime
  ▸ Flipbook
  ▾ [✓] Collision                                 [On · 1 Layer]
      Collides With          [ TransparentFX (1)              ▾ ]
      ⓘ Matched 1 active solid collider (1 Trigger ignored)
      Radius Scale           [════●═══════════]  [ 0.50         ]
      Bounce (Restitution)   [════════●═══════]  [ 0.50         ]
      Dampen (Tangent Loss)  [●═══════════════]  [ 0.00         ]
      Lifetime Loss          [═══════════════●]  [ 1.00 ] [Kill!]
      ⓘ Instant Kill on 1st hit: Bounce, Dampen & extra bounces do not run
      Max Bounces / Step     [ - ]  [ 2 ]  [ + ]
      Max Queries / Step     [ 512                              ]
      Step Budget            [═══░░░░░░░░░░░░░]  1 / 64 · Sess 1 / 4096
  ▸ Rendering
```

### 2.2 作者字段、Widget ID 与跨字段联动矩阵

| 声明序 | 作者字段（默认值／合法域） | Inspector 标签 | 固定 Widget ID | 控件形态与跨字段联动规则 |
| :---: | --- | --- | --- | --- |
| 1 | `enabled: bool`<br/>（默认 `false`） | 分组头复选框 `Collision` | 折叠头：`Particle2DFoldCollision`<br/>复选框：`Particle2DCollisionEnabled`<br/>胶囊：`Particle2DFoldCollision::badge` | 切换提交单笔事务 `"Toggle Particle Collision 2D"`。胶囊四态：`!enabled` 显示 `[Off]`（`pk::MUTED`）；开启且正常显示 `[On · All]`／`[On · K]`（`pk::TEXT`）；无可用碰撞体或空掩码显示 `[On · No Match]`（`pk::WARN`）；预算降级显示 `[Budget !]`（`pk::WARN`）。 |
| 2 | `collides_with: u32`<br/>（默认 `u32::MAX`） | `Collides With` | 选择器：`Particle2DCollisionMask`<br/>弹层：`Particle2DLayerPopup` | 摘要文本严格对齐 `Collider 2D`：`0` 显示 `"Nothing"`（附 `ic::TRIANGLE_ALERT` 琥珀图标），`u32::MAX` 显示 `"Everything"`，单层显示 `"{Name} ({k})"`，多层显示 `"{n} layers"`。点击打开 32 层滚动多选浮窗。 |
| 3 | `radius_scale: f32`<br/>（默认 `1.0`，`[0.0, 8.0]`） | `Radius Scale` | 滑轨：`Particle2DSlider_collision.radius_scale`<br/>输入框：`Particle2DField_collision.radius_scale` | 滑轨快捷映射 `[0.0, 2.0]`，数值框支持输入完整合法域 `[0.0, 8.0]`。**联动说明**：当 `radius_scale == 0.0`（或当前粒子尺寸使 $r_{\text{world}} \le 10^{-5}$）时动态提示 `"Zero-radius raycast (intersect_ray)"`（对应 `T2 / T3 / T4a / T5`）；`> 0.0` 时提示 `"Disc sweep radius = 0.5 × min(size.x, size.y) × scale"`（对应 `T1 / T4b`）。 |
| 4 | `restitution: f32`<br/>（默认 `0.5`，`[0.0, 1.0]`） | `Bounce (Restitution)` | 滑轨：`Particle2DSlider_collision.restitution`<br/>输入框：`Particle2DField_collision.restitution` | 法向恢复系数。`0.0` 提示 `"Slide on surface (vn' = 0)"`（如 `T3a`）；`1.0` 提示 `"Full elastic reflection"`。当 `lifetime_loss == 1.0` 时滑轨填充退为 `pk::MUTED`（仍可改值保存）并共享即死联动提示。 |
| 5 | `dampen: f32`<br/>（默认 `0.0`，`[0.0, 1.0]`） | `Dampen (Tangent Loss)` | 滑轨：`Particle2DSlider_collision.dampen`<br/>输入框：`Particle2DField_collision.dampen` | 切向衰减比例 $\vec{v}'_t = (1 - \text{dampen})\vec{v}_t$（如 `T4a / T4b` 取 `0.2`）。当 `lifetime_loss == 1.0` 时同上弱化显示。 |
| 6 | `lifetime_loss: f32`<br/>（默认 `0.0`，`[0.0, 1.0]`） | `Lifetime Loss` | 滑轨：`Particle2DSlider_collision.lifetime_loss`<br/>输入框：`Particle2DField_collision.lifetime_loss`<br/>徽章：`Particle2DCollision::killBadge` | **三段式联动反馈**：① `0.0`：无寿命折损；② `(0.0, 1.0)`：提示 `"Deducts ceil(loss × life_ticks) ticks per hit (min 1 tick)"`；③ `1.0`：右侧亮起绯红胶囊 `[Kill!]` 并显示联动行 `"Instant Kill on 1st hit: frees capacity slot immediately; Bounce, Dampen & extra bounces do not run"`（对应 `T2`）。 |
| 7 | `max_bounces_per_step: u8`<br/>（默认 `2`，`1..=4`） | `Max Bounces / Step` | 步进减：`Particle2DBounceDec`<br/>输入框：`Particle2DField_collision.max_bounces_per_step`<br/>步进加：`Particle2DBounceInc` | 整数 `1..=4`；在 `1` 时禁用 `[-]`，在 `4` 时禁用 `[+]`。底部副注 `"Parks safely at contact point if bounce cap is hit"`（对应 `T4a` 墙角 `max=3` 畅通弹出 vs `max=2` 安全停驻）。 |
| 8 | `max_queries_per_step: u32`<br/>（默认 `512`，`1..=65536`） | `Max Queries / Step` | 输入框：`Particle2DField_collision.max_queries_per_step`<br/>水位条：`Particle2DQueryBudgetBar` | `4 px` 高只读水位条（`corner_radius: 0.0`）。活跃会话显示 `Emitter <step_q>/<max_q> · Session <session_step_q>/<session_limit>`，两者均为当前固定步，使用真实会话上限（默认 `4096`）。无会话时读数显示 `—`。发生跳过或钳制才转琥珀，刚好触顶仍沿用常态色；会话上限 `0` 用 `0/0` 文本，填充宽为 `0`。 |

### 2.3 32 层过滤浮窗与无可用碰撞体四态状态提示

#### 1. 32 层位掩码多选浮窗（`Particle2DLayerPopup`）

点击 `Particle2DCollisionMask` 打开复用 `physics_2d/popup.rs` 交互范式的独立草稿浮窗：
- 顶部显示标题 `"Particle Collides With (32 Layers)"` 与说明行 `"Solid Collider 2D & Tilemap Collider 2D only · Triggers ignored"`；
- 快捷行提供 `P2ColPopupAll`（`[Everything]`，置 `0xFFFF_FFFF`）与 `P2ColPopupNothing`（`[Nothing]`，置 `0`）；
- 中部 `P2ColLayerList`（`corner_radius: 0.0, clip_children: true`）展示 `0..=31` 层（读取 `UNITY_LAYERS` 名称，且标注每层当前场景内激活实心碰撞体数量，如 `Default (0) · 3 solid`）；支持滚轮、`ArrowUp / ArrowDown`、`Space` 勾选切换与 `Tab` 循环焦点；
- 底部提供 `[Cancel]`（`P2ColPopupCancel`）与 `[Apply]`（`P2ColPopupApply`）：浮窗内勾选仅修改内存 `mask` 草稿；点击 `[Apply]` 且掩码实际变化时提交 **1 笔**撤销事务 `"Edit Particle Collision Mask"`；按 `Esc`、点击 `[Cancel]` 或点击浮窗外区域丢弃草稿（`0` 笔事务）。

第 31 层必须可选，单选显示 `0x8000_0000` 对应层名，运行中的 `SceneLayer >= 32` 归入第 31 位。浮窗以当前已提交掩码起草，打开时聚焦首个已选层（`Nothing` 时聚焦层 0），方向键移动并将目标滚入可视区。套用或取消后返焦 `Particle2DCollisionMask`，切换发射器、窗口失焦或进入 Play 丢弃草稿。无变化的 Apply 为零事务。草稿勾选只更新浮窗摘要。

#### 2. 无可用碰撞体与过滤状态非阻塞提示矩阵（`Particle2DCollisionStatusCard`）

当 `collision.enabled == true` 时，编辑器实时扫描当前场景内激活实体上的 `Collider2D` 与 `TilemapCollider2D`（不修改任何运行时世界），按以下四态给出明确提示与一键引导，绝不弹窗阻断编辑：

| 诊断状态码 | 判定条件 | Inspector 状态卡文案与色板 | 快捷引导按钮（各记 `1` 笔可撤销事务） |
| --- | --- | --- | --- |
| **`MaskNothing`** | `collides_with == 0` | 琥珀告警 `pk::WARN`：`"Collides With is Nothing (0x0): 0 queries/step, all particles fly unimpeded."` | `Particle2DCollisionFixAllLayers`：`[Select Everything]`（将 `collides_with` 设为 `u32::MAX`）。 |
| **`SceneHasNoSolidColliders`** | `collides_with != 0`，但全场景激活实心 2D 碰撞体总数为 `0` | 琥珀提示 `pk::WARN`：<br/>- 若存在传感器或禁用碰撞体：`"0 active solid 2D colliders in scene (<S> Trigger / <D> disabled ignored)."`<br/>- 若完全无碰撞体：`"No Collider 2D or Tilemap Collider 2D in scene — particles fly unimpeded."` | 无自动改参按钮；提供只读引导说明 `"Add a solid Collider 2D (Is Trigger = off) to an obstacle entity."` |
| **`LayerMismatchZeroHits`** | 场景内存在激活实心 2D 碰撞体（层集合 $M_{\text{scene}} \neq 0$），但 `collides_with & M_scene == 0` | 琥珀告警 `pk::WARN`：`"0 solid colliders on selected layers. Active solid colliders exist on: <LayerSummary>."` | `Particle2DCollisionMatchLayers`：`[Include Active Layers]`（执行 `collides_with \|= M_scene`）。 |
| **`MatchedReady`** | `collides_with & M_scene != 0`（匹配数 $N \ge 1$） | 静默正常行 `pk::MUTED`（左侧翠绿圆点 `SOLID`）：`"Matched <N> active solid 2D collider(s) (<C> Collider2D, <T> Tilemap) · One-way read-only sweep."` | 无（一切就绪）。 |

状态卡和层计数按系统 §2.3 的实际查询资格统计，忽略失活祖先、禁用刚体／碰撞体、传感器及无效几何。Tilemap 统计以具备有效实心块的组件为单位。碰撞体的刚体对 `collision_mask` 与发射器自身层不影响过滤，自身实心碰撞体亦可被命中。`MaskNothing` 与无可查询几何走零查询旁路；有实心几何但选层不匹配时，只要发起扫掠就计费，状态卡文案用「无匹配」，不承诺零查询。`Include Active Layers` 对当前可查询层取并集，保留作者已选其他层。

### 2.4 可撤销编辑、滑轨合并、非法校验与 `Esc` 取消状态机

```mermaid
stateDiagram-v2
    [*] --> Idle
    Idle: Idle · 显示已提交 ParticleCollision2D
    TextDraft: TextDraft · 数值框焦点草稿
    SliderDrag: SliderDrag · 记录 drag_before 实时预览
    MaskPopup: MaskPopup · 32 层位掩码草稿

    Idle --> TextDraft: 点击数值框或 Tab 聚焦
    TextDraft --> Idle: Enter 或失焦且合法且值改变 · 提交 1 笔 TransactionBatch 并复位预览至 F0
    TextDraft --> TextDraft: Enter 但越界或非有限 · 保留焦点并标红 pk::ERR
    TextDraft --> Idle: Esc 或失焦非法或值未变 · 还原原值且 0 笔事务

    Idle --> SliderDrag: PointerDown 滑轨
    SliderDrag --> SliderDrag: PointerMove · 更新草稿并刷新 F0 预览且 0 笔事务
    SliderDrag --> Idle: PointerUp 且值改变 · 合并提交 1 笔 TransactionBatch
    SliderDrag --> Idle: Esc 或窗口失焦或进入 Play · 回滚 drag_before 且 0 笔事务

    Idle --> MaskPopup: 点击 Collides With
    MaskPopup --> MaskPopup: 切换层或 Everything 或 Nothing · 仅改草稿
    MaskPopup --> Idle: Apply 且掩码改变 · 提交 1 笔 TransactionBatch
    MaskPopup --> Idle: Cancel 或 Esc 或外部点击 · 丢弃草稿且 0 笔事务
```

- **单事务一致性**：离散开关（`Enabled`）、步进钮（`[-]`/`[+]`）、快捷修复钮、组件 `Reset`（将 `collision` 一并重置为 `ParticleCollision2D::default()`）均通过 `particle_2d_ops::edit` 写入 `1` 笔 `ParticleEdit::Replace`；`Ctrl+Z` / `Ctrl+Y` 单步精确往返并同步递增 `ParticlePreview.generation` 复位至 `Ready · F0`。
- **越界与手写损坏场景修复**：输入 `NaN`、`Inf`、负数、`radius_scale = 9.0`（超 `[0, 8]`）、`restitution = 1.5`（超 `[0, 1]`）、`max_bounces_per_step = 0` 或 `5`（超 `[1, 4]`）、`max_queries_per_step = 0` 或 `70000`（超 `[1, 65536]`）时，`group_of("collision.*")` 定向高亮 `Particle2DFoldCollision` 标题错误图标 `ic::CIRCLE_X`（`pk::ERR`）并在对应字段下方打印精确范围；从磁盘加载含非法 `collision.*` 的场景时保留原值停用发射器，支持通过 `Repair Parameters -> Apply Repair` 一次性批量修复。

数值提交检查覆盖关闭态。整数项拒绝小数，字段错误区分非有限值、非法语法与越界；Enter 保留非法草稿与焦点，Esc／非法失焦返回提交值。滑轨和修复使用原始场景快照与临时预览状态，取消恢复已提交值和拖前局部预览的模式、步号、种子及统计。按住左键失焦后再移鼠标或松手，旧捕获不能恢复。未修复的存档参数阻止场景保存及 Prefab 实例化；`Apply Repair` 须通过完整发射器校验才提交一笔，取消和无变化均为零笔，既有非碰撞字段的错误优先级保持原约定。

---

## 3. Scene 独立预览、轨迹触点可视化、暂停单步与 `Play / Stop` 复位

### 3.1 `PreviewPhysicsSnapshot2D` 独立预览与 `Pause / Step / Scrub` 播控

在既有 `Scene` 右下角／底部 `Particle Preview` 条基础上扩展碰撞可观测能力：

```text
┌ Particle Preview · T5_Emitter ─────────────────────── [▴] ┐
│ Paused · F2 · 33.3 ms · [Collision On · 1 Hit Wall]       │
│ [Play] [Step] [Restart]                  [Contacts: On]   │
│ F0 ────────●────────────────────── F6    Go to [F2      ] │
│ Seed 89 · Alive 4/4 · Hits 2/2 · Killed 0/0               │
│ Queries 4/4 (Tot 4) · Skipped 2/2 · Last: BarrierWall     │
│ !  particle 2D collision query budget exhausted; degraded │
└───────────────────────────────────────────────────────────┘
```

1. **只读物理快照与代际热更新**：
   - `Edit` 态局部预览通过 `PreviewPhysicsSnapshot2D` 采集场景内激活且启用的实心 `Collider2D` 与 `TilemapCollider2D`（含 `ComputedTileColliderChunks2D` 分块几何），绝不步进刚体、绝不改写实体变换、绝不置位 `scene_dirty` 或污染撤销栈。
   - 碰撞体新增／删除／改参、障碍物及祖先的变换／层级／激活态变化、层位变化、瓦片碰撞块更新、选中发射器配置或变换变化（含 Undo／Redo），均递增 `physics_snapshot_generation`，重建只读快照。旧代际返回结果不得覆盖新帧。局部预览不读写运行态 `PhysicsWorld2D` 或 `PhysicsEvents2D`；运行期碰撞体变更由当前物理步更新查询几何，不重启存活粒子。
2. **`Pause`、`Step` 与 `Scrub` 精确语义**：
   - **`Pause`**：冻结局部预览时钟、存活粒子坐标／速度、当步计数（`step_queries_used`、`step_collided_hits`、`step_killed_collision`、`step_budget_skipped_particles`）及 `Scene` 触点标记；窗口重绘 `N` 次产生 `0` 次额外子步。
   - **`Step`**：在 `Ready` 或 `Paused` 态点击 `[Step]`（`ParticlePreviewStep`），精确推进 **1 个 `fixed_dt`**（从 `Ready · F0` 首按先建会话再步进至 `F1` 暂停），逐帧核验 `F1` 出生零查询、`F2` 连续扫掠反射／消亡／预算降级及 `F3` 预算自动恢复。
   - **`Timeline Scrub` 与 `Go to Step`**：捕获当前 `Arc<PreviewPhysicsSnapshot2D>` 与 `actual_seed` 从 `F0` 确定性重放至目标步 $F_k \in [0, 18000]$；同一快照代际下 `F5 -> F1 -> F2` 往返拖动的坐标、速度与碰撞计数同顺序单步至 `F2` 逐位一致；拖拽途中按 `Esc` 立即还原拖前帧与播控模式。
3. **预算耗尽提示与下一步自动恢复**：
   - 当某步触发分支 A（`step_budget_skipped_particles > 0`）或分支 B（`step_budget_clamped_substeps > 0`）时，`ParticlePreview::Diagnostic0` 行以琥珀色 `pk::WARN` 显示 `"!  particle 2D collision query budget exhausted; degraded remaining sweeps"`。`Skipped <step>/<total>` 与 `Clamped <step>/<total>` 分列，同一步允许同时出现；参数／变换／非有限状态诊断优先于预算诊断。
   - 当后续步（如 `T5` 的 `F3`）存量粒子所需查询数回落至配额内（`4 <= 4, step_skipped == 0`）时，琥珀告警行在当步**立即自动消失**（`diagnostic == None`），保留累计 `Skipped 0/2` 历史统计供复盘。

### 3.2 `Scene` 2D 专属轨迹与触点叠加反馈（`[Contacts]` 开关）

在 `Particle Preview` 按钮行右侧新增独立开关 `ParticlePreviewContacts`（宽面板文案 `Contacts`，紧凑面板十字准星图标 `ic::CROSSHAIR`；仅当 `collision.enabled == true` 时显示，默认 `On`，状态存于编辑器会话而不污染场景文件）：

| 事件类型 | 触发条件 | `Scene`（`view_id = 0`）叠加图元规格（全部细线段显式 `corner_radius: 0.0`） | 典型对应场景 |
| --- | --- | --- | --- |
| **有效碰撞圆轮廓** | `collision.radius_scale > 0.0` 且 $r_{\text{world}} > 10^{-5}$ | 围绕存活粒子中心绘制 `1.0 px` 亮青圆周（`pk::IC_CANVAS`, Alpha `0.55`，16 段折线裁剪至视口内）；当 `radius_scale == 0.0` 时隐藏圆周，表示零半径射线模式。 | `T1`（$r=0.10$）、`T4b`（$r=0.10$） |
| **反弹／推出触点与外法线** | 当步发生实心命中且粒子存活（含 `toi > 0` 反弹与 `toi == 0` 浅层推出） | 在 `hit_point` 绘制 `6×6 px` 翠绿空心方框（`SOLID`, `border_width: 1.5, corner_radius: 0.0`），沿 `hit_normal` 向外绘制 `12 px` 单位法线刻度线（宽 `2.0 px`），并从粒子新位置沿反射速度方向绘制 `10 px` 亮青短线。 | `T1`、`T3a`、`T3b`、`T4a`、`T4b` |
| **碰撞消亡叉标** | 当步因 `lifetime_loss` 致死（`step_killed_collision > 0`） | 在致死 `hit_point` 绘制 `7×7 px` 绯红 `✕` 标记（`pk::ERR`，两条 `2.0 px` 宽正交斜线分段，均 `corner_radius: 0.0`），直观指示已回收粒子的最后灭失点。 | `T2` 于 `Kill_Wall` 左表面 `(-0.5, -2.0)` |
| **预算降级轨迹标记** | 当步触发 `CollisionBudgetExhausted` | **分支 A（首扫跳过）**：从降级粒子上一步位置至当前自由弹道位置绘制琥珀色虚线（`pk::WARN`，`4 px` 实 / `4 px` 空，线宽 `1.5 px`）；<br/>**分支 B（二次扫掠钳制）**：在停驻接触点外围绘制 `8×8 px` 琥珀色方括号框，区分于正常畅通反弹。 | `T5` `F2`（`ord 2, 3` 琥珀虚线）、`T5b` `F2`（`ord 1` 钳制框） |

### 3.3 全局 `Play -> Pause -> Step -> Stop` 六要素对称恢复

| 顶栏动作 | `ParticlePreview`、运行态物理／粒子与作者数据行为 |
| --- | --- |
| **点击 `Play`（`Ctrl+P`）** | 原子冻结 Edit 态六要素快照（① 编辑场景作者组件与变换、② `TransactionLog` 撤销／重做栈、③ `selected` 选中实体、④ `scene_dirty` 脏标记、⑤ 局部预览模式／步号 $F_k$／`actual_seed`／`[Contacts]` 开关、⑥ 最近已完成预览帧与碰撞统计），挂起局部预览（显示 `"Scene Preview suspended · Use main toolbar"`），销毁在途 `Replay`，从 `F0` 初始化全新运行态 `PhysicsWorld2D` 与 `ParticleRuntime2D`（绝不混入预览粒子）。 |
| **Play 期间 `Pause` / `Step`** | `Pause` 同时冻结运行态 `PhysicsWorld2D` 与 `ParticleRuntime2D`；每次点击顶栏 `Step` 恰好执行 **1 次** `Stage::FixedUpdate`（`ScriptUpdate -> PhysicsFixedUpdate -> propagate_transforms -> particle_fixed_update_2d`），Inspector 字段保持只读锁定（`WidgetKind::Panel`）。 |
| **点击 `Stop`** | 调用 `reset_particle_simulation_2d` 与 `reset_physics_2d` 清空运行态存活粒子、当步／累计查询计数、预算告警锁存与渲染缓冲；原子还原 Edit 态六要素，基于还原后的编辑场景重建 `PreviewPhysicsSnapshot2D`，并无损恢复挂起前的局部预览步号 $F_k$、种子与画面（原 `Paused` 保持暂停在原 $F_k$，原 `Playing` 以新墙钟起点继续，不补跑挂起时长）。 |

---

## 4. `200 px` 极限窄栏与 `880×640` 窄窗自适应规范

严格对齐 [particles-2d-ue.md §4](particles-2d-ue.md) 三档内容宽度断点，保证 `1600×900`、`1024×720`、`880×640` 窗口及手动收窄至 `200 px` 的极限面板下 `overflow_x == 0 px`、零控件裁切重叠：

| 可用内容宽度 `w` | Inspector `Collision` 分组自适应表现 | Scene `Particle Preview` 条自适应表现 |
| --- | --- | --- |
| **`w >= 300 px`**<br/>（如 `1600×900` 默认布局） | 标准双栏属性行：左侧 `120 px` 标签，右侧同排放置滑轨（`flex_grow: 1.0`）+ `58 px` 精确数值框（或下拉框／步进器）；折叠头显示完整胶囊 `[On · K Layers]`。 | `Density::Wide`：右下角悬浮面板（宽 `<= 378 px`），显示文字按钮 `[Play/Pause] [Step] [Restart] [Contacts]`、`Go to Step` 标签及双行基础／碰撞摘要。 |
| **`260 px <= w < 300 px`**<br/>（如 `1024×720` 紧凑布局） | 长标签（如 `"Bounce (Restitution)"`、`"Dampen (Tangent Loss)"`、`"Max Bounces / Step"`）自动置顶独占一行，下方滑轨 + 数值框占满 `100%` 内容宽；四态诊断卡按词折行。 | `Density::Icons`：播控与 `[Contacts]` 切换为 `23×23 px` 图标按钮（悬停或键盘 `Tab` 聚焦显示 `ParticlePreview::Tooltip` 完整可读名），隐藏 `"Go to Step"` 前缀标签。 |
| **`200 px <= w < 260 px`**<br/>（`880×640` 窄窗／`200 px` 极窄栏） | **全单列无溢出堆叠**：① 标签置顶；② 滑轨与数值输入框拆分为上下两行全宽显示（滑轨高 `18 px`，数值框宽 `100% >= 168 px`），杜绝滑轨被挤压至 `< 48 px` 不可拖；③ 快捷修复按钮（如 `[Include Active Layers]`）占满整行；④ 折叠头胶囊缩写为 `[Off]`／`[On]`／`[!]`；⑤ `Particle2DLayerPopup` 宽度钳制为 `min(242.0, window_w - 8.0)` 并在 `640 px` 窗高内自动上下翻转防越界。 | `Density::Docked`（或视口可用高度不足时）：自动下沉为 `Scene` 画布正下方的停靠专用兄弟行（宽 `= scene_width`，`corner_radius: 0.0`，不遮挡视口中央轨迹与顶栏工具条）；默认仅展开状态行、图标播控行与时间轴行，将 `Seed / Alive / Queries / Hits / Killed / Skipped / Last Hit` 收纳进 `Details [▾]` 可展开区。 |

`200 px` 以逻辑栏宽计算。滑轨可视轨道沿用现有尺寸，外层有效热区至少 `20×20 px`；数值框、浮窗行、快捷修复和播控键同样满足此下限。各控件滚至可视区后验中心命中、零横向溢出、无重叠裁切。弹层翻转后保留 `Cancel`／`Apply` 可见，层 31 可滚至并命中，Esc 后焦点框完整显示。长层名、数值错误和预算说明可换行，`Details` 收纳 `Skipped` 与 `Clamped` 的独立统计。

---

## 5. 可复现走查步骤与 `T1 ~ T6` 后台验收映射

### 5.1 `T1 ~ T6` 后台验收场景与界面走查双向映射总表

所有走查断言严格绑定上游 [particles-2d-collision.md §5.2–5.4](particles-2d-collision.md) 冻结的三份夹具场景、固定步序列（`dt = 1/60 s`）、碰撞计数与 `320×180` 像素真值：

| 后台场景代号 | 承载场景资产与发射器 | 核心物理与边界覆盖点 | 关键步真值（`queries / hits / killed / skipped` · 世界坐标 · `320×180` 像素） | 对应走查项编号 |
| :---: | --- | --- | --- | :---: |
| **`T1`** | `SweepAndFilter.mscene.ron`<br/>`T1_Emitter`（青，`radius_scale = 0.5`, $r=0.10$） | **正常碰撞**：有限半径圆扫掠拦截超薄墙 `ThinWall`（厚 `0.04`）+ 反弹后剩余步长二次畅通扫掠 | `F1`: `0/0, 0/0`, `(0.0000, 2.0000)`, `(160,50)=(0,255,255)`；<br/>`F2`: **`2/2, 1/1, 0/0, 0/0`**, 命中 `ThinWall`, 落位 **`(0.0999, 2.0000)`**, `(162,50)=(0,255,255)` 且穿墙点 `(180,50)=(0,0,0)` | `P2DC-04`<br/>`P2DC-08` |
| **`T2`** | `SweepAndFilter.mscene.ron`<br/>`T2_Emitter`（绿，`collides_with = 1<<1`, `lifetime_loss = 1.0`, `max = 1`） | **层过滤 + 传感器穿透 + 即死让位**：零半径射线跳过 `Layer2_Wall` 与 `Sensor_Zone`，命中 `Kill_Wall` 当步消亡并释放唯一槽位供 `ord 1` 同步出生 | `F2`: `req/spw/exp/drop/alive = 2/2/1/0/1`，**`1/1, 1/1, 1/1, 0/0`**, 命中 `Kill_Wall`, `ord 1` 出生在 `(-3.0000, -2.0000)`, `(100,130)=(0,255,0)` 且沿途 `(114/130/150/160, 130)` 全黑 | `P2DC-03`<br/>`P2DC-04`<br/>`P2DC-08` |
| **`T3a`** | `TieAndCorner.mscene.ron`<br/>`T3a_Emitter`（红，`restitution = 0.0`） | **初始重叠推出**：出生嵌入 `OverlapBox` 内部（`toi == 0.0`），投影最近右表面浅层推出并单步强制终止防卡死 | `F2`: **`1/1, 1/1, 0/0, 0/0`**, 命中 `OverlapBox`, 推出至 **`(-2.9499, 0.0000)`**, `v = (0, 0)`, `(101,90)=(255,0,0)` | `P2DC-05`<br/>`P2DC-08` |
| **`T3b`** | `TieAndCorner.mscene.ron`<br/>`T3b_Emitter`（黄，共面 `TieWall_A / B`） | **同距决胜**：`1e-6` 窗口内按 `HierarchyOrder(10) < HierarchyOrder(20)` `100%` 确定性归属 `TieWall_A` | `F2`: **`2/2, 1/1, 0/0, 0/0`**, 命中 **`TieWall_A`**, 落位 **`(-6.0000, 1.9001)`**, `(40,52)=(255,255,0)` 且穿墙 `(40,70)=(0,0,0)` | `P2DC-05` |
| **`T4a`** | `TieAndCorner.mscene.ron`<br/>`T4a_Emitter`（青，`dampen = 0.2`, `max_bounces = 3`） | **90° 凹墙角双轴反射与反弹上限停驻**：单步内连撞 `Corner_Right` 与 `Corner_Top` 后执行第 3 次畅通余量扫掠（降为 `max_bounces = 2` 时停驻接触点） | `F2`: **`3/3, 2/2, 0/0, 0/0`**, 命中序 **`Corner_Right,Corner_Top`**, 落位 **`(1.9949, 2.3199)`**, `v = (-24,-24)`, `(200,44)=(0,255,255)` 且穿角 `(220,30)=(0,0,0)` | `P2DC-05` |
| **`T4b`** | `TieAndCorner.mscene.ron`<br/>`T4b_Emitter`（绿，$r=0.10$, `SeamTilemap`） | **跨块瓦片平直接缝无伪边**：圆扫掠正中跨分块接缝 `(3.0, -2.5)` 单次干净反射，次段掠过邻块 `0` 误撞 | `F2`: **`2/2, 1/1, 0/0, 0/0`**, 命中 **`SeamTilemap`**, 落位 **`(3.4800, -2.0999)`**, `(230,132)=(0,255,0)` 且伪竖边逆弹点 `(214,132)=(0,0,0)` | `P2DC-05`<br/>`P2DC-08` |
| **`T5`**<br/>（含 `T5b`） | `BudgetAndRegression.mscene.ron`<br/>`T5_Emitter`（洋红，`burst=4`, `max_queries_per_step = 4`） | **预算耗尽降级与自动恢复**：`F2` 前 2 颗用满 `4` 次查询反弹，后 2 颗触发分支 A 自由弹道并告警；`F3` 4 颗仅需 `4` 次查询，告警自动清除（`T5b` 设 `max_queries = 3` 验证分支 B 接触点钳制） | `F2`: **`4/4, 2/2, 0/0, 2/2`**, `ord 0,1` 于 `x=0.0999` `(162,60/75)`、`ord 2,3` 于 `x=1.0000` `(180,26/41)`，暴露 `CollisionBudgetExhausted`；<br/>`F3`: **`4/8, 0/2, 0/0, 0/2`**, `step_skipped = 0`，告警恢复 `None` | `P2DC-06`<br/>`P2DC-08` |
| **`T6`**<br/>（及旧 `Main`） | `BudgetAndRegression.mscene.ron`<br/>`T6_LegacyEmitter`（白，省略 `collision`）及 `particles-2d/scenes/Main.mscene.ron` | **默认关闭零开销与旧场景零回归**：排在 `T5` 前（`HierarchyOrder(5)`）不抢占任何查询配额，直穿实心墙 `T6_SolidWall` | `F0..F5` 全程 **`queries = 0/0, hits = 0/0`**；`F2` 直穿至 **`(1.0000, -2.5000)`** `(180,140)=(255,255,255)`；旧 `Main` `F0..F10` 五元组与像素零差异 | `P2DC-02`<br/>`P2DC-06`<br/>`P2DC-09` |

### 5.2 逐项可复现走查清单（`P2DC-01 ~ P2DC-10`）

| 走查编号 | 关联 `T1~T6` | 走查模块 | 可复现操作步骤 | 验收通过判据 |
| :---: | :---: | --- | --- | --- |
| **`P2DC-01`** | 全局基线 | 架构门禁、资产侧车与自绘三铁律 | 运行 `python scripts/check-arch.py` 与 `npm run check:asset-meta`；在 `--verify-particles-2d-collision` 遍历 `Collision` 面板与 `Particle Preview` 全部节点。 | 架构与侧车检查退出码均为 `0`；所有交互控件子装饰节点包含 `"::"`（中心与边缘命中零死区）；所有 `<= 4 px` 滑轨、水位条与 `Scene` 碰撞线段显式 `corner_radius: 0.0`；`Game`（`view_id = 2`）零叠加图元泄露。 |
| **`P2DC-02`** | **`T6`** + 旧 `Main` | 默认关闭、子字段预配保真与旧场景兼容 | 1. 打开 `BudgetAndRegression.mscene.ron` 选中 `T6_LegacyEmitter`，以及打开旧 `assets/particles-2d/scenes/Main.mscene.ron`；<br/>2. 在副本新建 `Particle System 2D`，保持 `Collision` 关闭但将 `Bounce` 改为 `0.8` 后保存重开；再执行 `Reset` 保存。 | 新建与旧发射器默认 `collision.enabled == false`、折叠头显示 `[Off]`、`scene_dirty == false`、`T6` 步进 `F0..F5` 全程 `queries == 0/0` 直穿 `T6_SolidWall`；关闭态改 `Bounce = 0.8` 保存重开不丢参，`Reset` 后 `.mscene.ron` 重新省略 `collision` 键，`.meta` GUID 不变。 |
| **`P2DC-03`** | **`T2`** | 32 层过滤、传感器剔除与无可用碰撞体四态提示 | 1. 在 `SweepAndFilter.mscene.ron` 选中 `T2_Emitter`（`collides_with = 1<<1`），打开 `Particle2DLayerPopup` 检查层计数；<br/>2. 依次验证将掩码设为 `Nothing`、设为无碰撞体的 `UI (5)` 层（点击 `[Include Active Layers]` 修复），以及在空场景仅放 `Is Trigger = true` 碰撞体时的状态卡。 | `T2` 在 `F2` 连续穿透 `Layer2_Wall`（层 2）与 `Sensor_Zone`（层 1 传感器），仅命中实心 `Kill_Wall`；`MaskNothing`、`SceneHasNoSolidColliders`（准确区分传感器数量）与 `LayerMismatchZeroHits` 三类琥珀提示及一键修复按钮行为、单步 Undo 均精确符合 §2.3。 |
| **`P2DC-04`** | **`T1`**, **`T2`** | 正常碰撞、字段联动、即死让位与 Scene 触点反馈 | 1. 在 `SweepAndFilter` 分别选中 `T1_Emitter` 与 `T2_Emitter`，用局部预览 `[Step]` 逐步推进 `F0 -> F1 -> F2 -> F3`；<br/>2. 核查 `Lifetime Loss = 1.0` 时的 Inspector 即死联动徽章与 `Scene` 叠加图元。 | `T1` 显示亮青有效碰撞圆（$r=0.10$），`F2` 拦截薄墙落位 `(0.0999, 2.0000)`，在 `(0.5000, 2.0000)` 绘制翠绿触点框与 `-X` 外法线，`Queries 2/64 · Hits 1/1`；`T2` 在 `Lifetime Loss = 1.0` 时亮起 `[Kill!]` 徽章，`F2` 在 `(-0.5000, -2.0000)` 绘制绯红 `✕` 叉标且 `ord 1` 同步复用唯一容量出生在 `(-3.0, -2.0)`（`Dropped 0`）。 |
| **`P2DC-05`** | **`T3a`**, **`T3b`**, **`T4a`**, **`T4b`** | 初始重叠推出、同距决胜、凹墙角反射与瓦片接缝 | 在 `TieAndCorner.mscene.ron` 依次选中 `T3a`、`T3b`、`T4a`、`T4b` 执行局部 `Step` 至 `F2`，并在 `Scene` 移动 `Corner_Right` 验证 `PreviewPhysicsSnapshot2D` 代际刷新及 `F4 -> F1 -> F2` Scrub 往返。 | 四条轨迹 `F2` 的命中实体名（`OverlapBox`、`TieWall_A`、`Corner_Right,Corner_Top`、`SeamTilemap`）、查询／命中计数与世界坐标误差 `<= ±1e-4`；移动障碍物立即递增快照代际刷新落点且不改写运行态物理；`F4 -> F1 -> F2` 往返与顺序步进至 `F2` 逐位一致。 |
| **`P2DC-06`** | **`T5`**, **`T5b`**, **`T6`** | **预算耗尽降级与自动恢复** | 1. 打开 `BudgetAndRegression.mscene.ron` 选中 `T5_Emitter`（`max_queries_per_step = 4`），局部预览逐步 `Step`：`F0 -> F1 -> F2 -> F3 -> F4`；<br/>2. 在副本将 `Max Queries / Step` 改为 `3`（`T5b`）重测 `F2`。 | `T6` 排在 `T5` 前消耗 `0` 配额；`T5` 在 `F2` 显示 `Queries 4/4 · Hits 2/2 · Skipped 2/2`、琥珀诊断横幅及 `ord 2, 3` 自由弹道琥珀虚线；步进至 **`F3` 时 `Queries 4/4 · Skipped 0/2`，琥珀告警自动清除恢复正常**；`T5b`（配额 `3`）在 `F2` 报告 `Clamped 1/1` 且 `ord 1` 安全停驻接触点 `(0.3999, 0.7259)` 不穿墙。 |
| **`P2DC-07`** | **`T1`**, **`T4a`** | 可撤销编辑、滑轨合并、中途 `Esc` 与非法修复 | 1. 拖拽 `Bounce` 滑轨连续移动 10 次后松手，检查 `TransactionLog`；再次拖拽途中按 `Esc`；<br/>2. 在 `Particle2DLayerPopup` 勾选多层后按 `Esc`，再重开点 `Apply`；<br/>3. 输入 `radius_scale = 9`、`max_bounces = 5`、`NaN`，并测试损坏 `.mscene.ron` 的 `Repair Parameters`。 | 连续滑轨松手仅产生 **`1` 笔**撤销事务，`Ctrl+Z / Ctrl+Y` 单步往返并复位预览至 `Ready · F0`；滑轨或层浮窗中途 `Esc` 产生 **`0` 笔**事务且完整回滚 `drag_before` 与 `scene_dirty`；越界输入标红保留焦点拒绝提交，`Repair Parameters` 一次修复恢复 `Ready`。 |
| **`P2DC-08`** | **`T1`**, **`T2`**, **`T5`** | **`Play / Pause / Step / Stop` 全局运行与预览复位** | 1. 在 `BudgetAndRegression` 选中 `T5_Emitter`，局部预览步进至 `F2` 暂停（保留 `1` 笔编辑事务与 `scene_dirty == true`）；<br/>2. 点击顶栏 `Play`（确认局部条显示挂起），在 `Play` 中执行顶栏 `Pause`、连续两次顶栏 `Step`，并在运行世界修改障碍物位姿后点击顶栏 `Stop`；<br/>3. 另从局部 `Playing` 及未完成 `Seeking` 态各执行一次 `Play -> Stop`。 | `Play` 期间局部预览粒子与触点叠加层零混入运行世界，Inspector 字段锁定只读；顶栏 `Pause` 冻结物理与粒子，每次顶栏 `Step` 精确推进 1 个固定步；点击 **`Stop` 后运行态粒子、查询计数与预算告警锁存彻底清零，编辑场景作者数据、`TransactionLog`、`scene_dirty`、选中项及挂起的 `T5` 局部 `F2` 预览画面与统计 100% 对称恢复**；再次 `Play` 从 `F0` 确定性重放。 |
| **`P2DC-09`** | **`T1 ~ T6`** + 旧 `Main` | Editor 与独立 Player 双端 `320×180` 像素及日志对等 | 对 `SweepAndFilter`、`TieAndCorner`、`BudgetAndRegression` 的 `F0..F5` 以及旧 `Main.mscene.ron` 的 `F0..F6, F10` 执行 `me-player --headless-capture` 与 Editor 离屏比对。 | 首行 `Particle2D` 与次行 `Particle2DCollision` 结构化日志格式、计数、命中实体序列与表 5-1～5-3 完全一致；双端 `320×180` 断言像素通道差 `<= ±1`，所有穿墙／穿角／伪竖边反事实采样点严格为纯黑 `RGB(0, 0, 0)`。 |
| **`P2DC-10`** | **`T1`**, **`T5`** | `200 px` 极限窄栏与 `880×640` 窗口自适应 | 在 `1600×900`、`1024×720`、`880×640` 窗口及 `200 px` 宽 Inspector 下展开 `Collision`、打开 `Particle2DLayerPopup`、触发 `T5` 预算告警并测试键盘 `Tab / Shift+Tab` 流转。 | `200 px` 下标签置顶、滑轨与数值框双行全宽无挤压，`Particle2DLayerPopup` 不越出 `880×640` 窗口，Scene `Particle Preview` 自动切为底部停靠行 `Density::Docked`（`corner_radius: 0.0`），`overflow_x == 0 px`、零重叠裁切，全部控件键盘可达。 |

### 5.3 后台无窗口端到端复现命令

`task_a98d2be4` 以系统 §5.5 为双端失败门禁，对账两档预算、两次同端重放及跨端未舍入轨迹。`task_7609bf88` 用固定同一候选复核 P2DC-03／07／08／10，补记层 31、同值套用、按住鼠标时失焦、200 px 命中及实际 DPI。T5b F2 的 `queries/hits/skipped/clamped = 3/2/2/1` 四项均须记实，T5 F3 的触顶无降级须单列。Scene `Contacts` 开关和局部预览步进不得改变同一运行帧 Game 捕获，Game／Player 叠层图元计数为零。真实输入与窗口条件需要人工原生记录，后台只执行无窗口入口。

> [!IMPORTANT]
> 所有临时验证工程副本、结构化日志与 PNG 截图必须输出至 `tmp/docs-artifacts/testing-batches/particles-2d-collision/`，严禁写入 `docs/`；批次验收完毕后清理临时目录，测试台账 [testing-batches.md](../testing-batches.md) 仅记录结论、关键指标与复现命令。

```powershell
$ErrorActionPreference = 'Stop'
$proof = Join-Path 'tmp/docs-artifacts/testing-batches/particles-2d-collision' ([guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Force -Path $proof | Out-Null

python scripts/check-arch.py
npm run check:asset-meta

$editor = '.\target\release\me-editor.exe'
$player = '.\target\release\me-player.exe'
Get-FileHash -Algorithm SHA256 $editor, $player | Tee-Object -FilePath "$proof/hashes.txt"

# 1. 运行 Editor 离屏全链路验收（覆盖 P2DC-01 ~ P2DC-10：默认关闭、层过滤、无碰撞体四态、滑轨撤销合并、PreviewPhysicsSnapshot2D、T1~T6、预算恢复、Play/Stop 复位与 200px 窄栏）
& $editor --nographics --verify-particles-2d-collision "$proof/editor" 2>&1 |
    Tee-Object -FilePath "$proof/editor-verify.log"
if ($LASTEXITCODE -ne 0) { throw "me-editor --verify-particles-2d-collision failed ($LASTEXITCODE)" }

# 2. 运行独立 Player 320x180 离屏抓图与双行碰撞诊断日志复核（T1~T6 F0..F5 + LegacyMain F0..F10；--headless-capture 不与 --nographics 同传）
$project = "$proof/editor/project"
foreach ($scene in @(
    @{ Path = 'assets/particles-2d-collision/scenes/SweepAndFilter.mscene.ron'; Tag = 'SweepAndFilter' },
    @{ Path = 'assets/particles-2d-collision/scenes/TieAndCorner.mscene.ron';   Tag = 'TieAndCorner' },
    @{ Path = 'assets/particles-2d-collision/scenes/BudgetAndRegression.mscene.ron'; Tag = 'BudgetAndRegression' }
)) {
    foreach ($f in 0..5) {
        & $player --project $project --scene $scene.Path --width 320 --height 180 --frames $f `
            --headless-capture "$proof/$($scene.Tag)-f$f.png" 2>&1 |
            Tee-Object -FilePath "$proof/$($scene.Tag)-f$f.log"
        if ($LASTEXITCODE -ne 0) { throw "me-player $($scene.Tag) F$f failed ($LASTEXITCODE)" }
    }
}
foreach ($f in 0, 1, 2, 3, 4, 5, 6, 10) {
    & $player --project $project --scene 'assets/particles-2d/scenes/Main.mscene.ron' --width 320 --height 180 --frames $f `
        --headless-capture "$proof/LegacyMain-f$f.png" 2>&1 |
        Tee-Object -FilePath "$proof/LegacyMain-f$f.log"
    if ($LASTEXITCODE -ne 0) { throw "me-player LegacyMain F$f failed ($LASTEXITCODE)" }
}
```

### 5.4 固定候选走查回填（task_7609bf88）

固定 Windows x64 Release Editor `target/particles-collision-release-1d6d721/bin/me-editor.exe`，提交 `1d6d721`，SHA-256 `eec3bf3906fde394f4540054bcf9a0912a53bd74d5a40cadc0ecb0104adc05c5`。复算双端指纹并核对正式 QA 回执。冻结资产提取成 `projects/main` 与 `projects/budget-3`，后者的 T5 场景仅把查询上限从 4 改为 3。固定 Editor 无窗口分别打开三个主夹具和预算变体，四次退出 `0` 并返回 Ready，预置文件指纹保持。固定 Editor 另跑五组轨迹，两轮各组 JSON 逐字节相同。 [候选与隔离工程][p2dc-visual-index] · [正式 QA 回执][p2dc-visual-qa]

| 编号 | 同候选证据与实际覆盖 | 原生差额 |
| --- | --- | --- |
| P2DC-01 | 固定源码架构与资产侧车门禁均退出 0。固定探针在 T1 检查 Scene 碰撞层，Game 局部预览批次为空，切 Contacts 时 Game 像素不变。 | 原生装饰命中与细条外观未测。 |
| P2DC-02 | QA 默认关闭零查询、旧景及归档通过。关闭状态预配保存重开、Reset 省略 RON 键由同源跨包回执覆盖。 | 原生启停、保存与重新载入未测。 |
| P2DC-03 | T2 穿过另层墙与同层传感器，只命中 Kill_Wall。同源 Inspector 单测验证 Layer 31 写入掩码高位、Apply 一笔、同值 Apply 与 Esc 零笔。 | 原生 Layer 31、弹层返焦、过滤状态卡和 Include Active Layers 未测。 |
| P2DC-04 | T1 F2 命中薄墙，落位约 `(0.0999,2.0)`，两次查询、一次命中。T2 F2 即死并复用唯一容量，双端轨迹吻合。 | 原生 Step、Kill 徽章、触点及外法线反馈未测。 |
| P2DC-05 | T3a／b、T4a／b 轨迹对账通过。同源通用预览测试通过 F3 顺播与回拖的统计及粒子图元比对、舍弃过期请求和发射器变换使旧请求失效。 | 同一快照下顺播 F2 与 `F2→F1→F2` 的原生逐项对账未测。移动 Corner_Right 后的代际刷新与拒绝旧结果仍需现场采证。 |
| P2DC-06 | T5／T5b F2 的查询／命中／跳过／钳制分别为 `4/2/2/0`、`3/2/2/1`。T5 F3 为 4/0/0/0，达到查询上限且无降级，诊断清空。T5b F3 仍有诊断，F5 才清除。T5b ord 1 的 X 为 `0.39989998936653137`、vx 为 `−30`。 | 原生预算条、横幅、琥珀虚线和恢复时机未测。 |
| P2DC-07 | 同源 Inspector 测试覆盖启用一笔、拒绝 radius_scale=9、滑轨 Esc 零笔，以及 radius_scale 滑轨松手单笔 Undo／Redo。 | 原生 Bounce 滑轨、Esc／失焦、非法输入与 Repair Parameters 未测。 |
| P2DC-08 | 固定探针在 T1 F2 验证 Play 挂起、运行态一步及 Stop。同源定向测试通过 Pause、固定步进及通用挂起恢复。核对发射器配置与墙壁位姿、Undo 深度、选中发射器、脏标、F2／seed、碰撞统计与 Contacts 设置，运行粒子资源释放。 | T5 预脏、Playing／Seeking、真实 Pause／两次 Step 及六要素全量原生恢复未测。 |
| P2DC-09 | 两端各跑两轮，32 个 `320×180` 抓帧检查点通过。未舍入轨迹最大差 `0`，命中顺序、计数、寿命 tick 和图元顺序一致。旧版本 72 组同宿主全帧差 `0`。 | 双端后台证据通过。 |
| P2DC-10 | 同源 200 px Inspector 单测验证五个控件中心命中、最小 20×20 和数值框／滑轨分行。`a57246c` 修正后，Scene 预览在六档宽度下验证碰撞关闭时隐藏 Contacts、开启时中心命中，以及窄栏和高度不足时的底部停靠。 | 三档实际窗口、DPI、`200 px` 实拖、弹层与预算卡点击、Tab／Shift+Tab 待测。 |

修正前的固定源码自测中，Inspector 碰撞测试 2/2 通过，Scene 粒子预览测试 14/15 通过。P2DC-10 相关测试 `tree_layout_keeps_all_controls_reachable_and_narrow_strip_below_scene` 在 `particle_preview_tests.rs:321` 查找控件时触发 `None.unwrap()`。源码显示测试用关闭碰撞的默认发射器遍历 `Control::ALL`，其中包含仅在碰撞开启时生成的 `ParticlePreviewContacts`。首次定向复现使用固定源码 `1d6d721`，退出 `101`。

```powershell
cargo test --locked --offline -p me-editor --bin me-editor --config profile.dev.package.me-physics.debug=1 particle_preview::tests::tree_layout_keeps_all_controls_reachable_and_narrow_strip_below_scene -- --exact --test-threads=1
```

首次定向构建因共享缓存中的依赖接口不匹配退出 101。使用上述包级配置重新编译依赖后，按 Rust 模块名完成定向测试。日志及退出码见证据索引。 [候选与隔离工程][p2dc-visual-index]

修正回执已签收。`a57246c` 仅修改测试夹具和台账。复核原始日志，P2DC-10 单项 1/1、`particle_preview::tests` 15/15，均退出 `0`。原退出 `101` 的单项日志及指纹已保留。冻结 Editor 的 `--engine-info` 退出 `0`，build ID、SHA-256 及两套隔离工程共 28 项文件指纹均匹配，本轮复用已签收的离屏和单测结果。 [夹具修正回执][p2dc-visual-fix] · [原失败日志][p2dc-visual-failure]

原生桌面未执行。当前验收仅能后台运行，实际窗口、DPI 和栏宽无实测值。使用同指纹 Editor 及隔离工程副本，按 §5.2 补齐上表各项并将截图、录屏与检查记录存入 `tmp/docs-artifacts/testing-batches/particles-2d-collision/task_7609bf88/`。现场采证重点如下。 [正式轨迹及预算复核][p2dc-visual-audit]

- P2DC-03／06／07／10 在 `projects/main` 记录层 31、传感器过滤反馈、预算条与告警、滑轨拖拽和失焦后的字段与历史，并用 `projects/budget-3` 对照 T5b。三档窗口分别记客户区尺寸、实际 DPI／缩放与 Inspector 逻辑宽，记录 200 px 实拖后的中心命中及弹层关闭前后焦点。
- P2DC-05 在 `TieAndCorner` 对账相同代际和种子下顺序 F2 与 `F2→F1→F2` 的位置、速度、命中序、碰撞统计和图元。移动 `Corner_Right` 前后记录代际、落点与完成请求，核对旧请求是否回填。
- P2DC-08 在 `BudgetAndRegression` 预留一次编辑事务并标脏，对比 `Play→Pause→Step×2→Stop` 前后的作者数据与变换、撤销／重做栈、选中项、脏标、局部预览模式／步号／种子／Contacts、最近完成画面和碰撞统计。另记 Playing／Seeking 起步的恢复结果。

[p2dc-visual-index]: ../../tmp/docs-artifacts/testing-batches/particles-2d-collision/task_7609bf88/evidence-index.json
[p2dc-visual-qa]: ../../tmp/docs-artifacts/testing-batches/particles-2d-collision/task_a98d2be4/receipt.json
[p2dc-visual-audit]: ../../tmp/docs-artifacts/testing-batches/particles-2d-collision/task_a98d2be4/formal-audit.json
[p2dc-visual-fix]: ../../tmp/docs-artifacts/testing-batches/particles-2d-collision/task_09902f73/handoff.json
[p2dc-visual-failure]: ../../tmp/docs-artifacts/testing-batches/particles-2d-collision/task_7609bf88/particle-preview-layout-repro.log
