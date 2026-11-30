# 2D 粒子序列帧（Flipbook）帧表编辑、异常回退与逐帧预览 UE 规格书

- **文档路径**：`docs/designs/particles-2d-flipbook-ue.md`
- **关联任务**：`task_5c1d733c`
- **状态**：Approved UE Specification（供程序实现、无头自检与实现后界面走查执行）
- **权威上游规格**：[particles-2d-flipbook.md](particles-2d-flipbook.md)（`task_2bc7b8e0`，提交 `485e590`）
- **关联系统与界面基线**：[particles-2d.md](particles-2d.md) · [particles-2d-ue.md](particles-2d-ue.md) · [sprite-atlas-pixel-perfect-ue.md](sprite-atlas-pixel-perfect-ue.md) · [prefab-instance-overrides-ue.md](prefab-instance-overrides-ue.md)
- **源码衔接锚点**：`crates/me-editor/src/{inspector_particle_2d.rs, inspector_particle_2d_ui.rs, inspector_particle_2d_fields.rs, particle_2d_ops.rs, particle_preview.rs, particle_preview_ui.rs, timeline_2d_panel.rs}` · `scripts/check-arch.py`
- **写作准则**：ASD-STE100（主动语态、单一职责短句、术语一致、定量零歧义）

---

## 0. 视觉令牌、模块切分与三条自绘／正交铁律

### 0.1 跨面板统一视觉令牌表

| 语义角色 | 图标 / 色值令牌 | Hex / RGBA | 统一使用范围 |
| :--- | :--- | :--- | :--- |
| **序列帧激活与固定起始帧** | `ic::LAYERS` (`'\u{e52d}'`) + `pk::IC_CANVAS` | `#38BDF8`（青蓝） | `Particle2DFoldFlipbook` 标题图标、`FixedFrame(k)` 起始帧星标 `★`、多切片拖放待命虚线框 |
| **合法拖放命中与图集就绪** | `pk::OK` | `#2FBF71`（底 `#162C22`） | `DropZone` / 帧槽合法 Sprite 拖入绿框、图集采样正常状态 |
| **显式空帧槽（`Solid`）** | 中性实心块 `□` + `pk::MUTED` | 底 `#23272E` · 边 `#4B5263` · 字 `#9DA5B4` | `frames[i].is_empty()` 空槽行（显示 `"None (Solid Quad)"`，**零告警、零红框**） |
| **空帧表回退／图集源图回退** | `pk::WARN` | `#F5A524`（底 `#2A2115`） | `EmptyFlipbookTable`（`enabled && N == 0`）琥珀提示条、图集缺页／过期 `Source Sprite fallback` 提示 |
| **缺帧资产／切片或越界参数** | `pk::ERR` + 视口 `#FF00FF` 棋盘格 | `#F04D58`（底 `#2A1619`） | 源图丢失／GUID 冲突／切片被删红框与恢复卡、`InvalidParameters` 修复提示、局部缺帧粒子 `8×8` 洋红棋盘格 |
| **键盘焦点与覆盖标记** | `pk::PINK` / `PREFAB_BLUE` | `#F0507A` / `#4CA6FF` | 全控件统一 `1.0 px` 键盘焦点描边、Prefab 复合覆盖键 `"particle_system_2d.flipbook"` 左侧 `3.0 px` 蓝条 |

### 0.2 架构模块切分与 `<= 600` 行门禁表

当前 [inspector_particle_2d.rs](../../crates/me-editor/src/inspector_particle_2d.rs) 已达 `545` 行，`controls.rs` 已达 `999` 行。实现阶段**严禁向 `controls.rs` 净增代码行，且禁止把帧表逻辑塞入 `inspector_particle_2d.rs` 触发 `600` 行告警**，统一按以下模块拆分（对齐上游规格表 1.1）：

| 模块路径 | 行数预算 | 核心职责与隔离边界 |
| :--- | :---: | :--- |
| `crates/me-editor/src/inspector_particle_2d_flipbook.rs`（新增） | `<= 380` 行 | 渲染 `Particle2DFoldFlipbook` 折叠组、`Particle2DFlipbookDropZone`、`Fill Selected Slices`、模式／相位／包裹表单、每页 `8` 行分页帧表（含 `20×20` 缩略图、换序、置空、重绑）、四态诊断卡与 `200 px` 窄栏双行卡片。 |
| `crates/me-editor/src/inspector_particle_2d_flipbook_actions.rs`（新增） | `<= 320` 行 | 处理多切片按 `SpriteSlice.id` 升序填充、单帧追加／插入空槽、帧槽上下换序、缺帧重绑、删帧联动钳制 `FixedFrame(k)`、外层单图无损隔离与单笔 `ParticleEdit::Replace` 事务提交。 |
| `crates/me-editor/src/particle_preview_ui.rs`（薄扩展） | 净增 `<= 25` 行（总 `< 270` 行） | 在 `Scene` 预览条 `Details` 展开区新增 `ParticlePreview::Frames` 画家序帧号读数行（实时同步 `frame_indices`、空槽 `Solid` 与缺帧 `!Missing` 标记）。 |
| `crates/me-editor/src/headless_particles_2d_flipbook.rs`（新增） | `<= 450` 行 | 实现 `me-editor --nographics --verify-particles-2d-flipbook <out>`，执行夹具 A–C 双端帧号／像素断言及 `UE-PF-01 ~ UE-PF-06` 交互门禁。 |
| 既有宿主文件薄委托 | 各净增 `<= 10` 行 | `inspector_particle_2d.rs`（`FOLDS` 扩为 `7` 项并转发命令）、`inspector_particle_2d_ui.rs`（挂载 `Flipbook` 分组与外层单图旁路提示）。 |

### 0.3 三条强制自绘与正交隔离铁律

1. **装饰子节点 `"::"` 命中冒泡铁律**：`DropZone`、分页帧槽拾取钮、缩略图框、`[↑][↓][⌖][∅][✕]` 按钮及恢复卡内部的图标与文本节点名称**必须包含 `"::"`**（如 `"Particle2DFlipbookDropZone::hint"`、`"Particle2DFlipbookFrame_0::lbl"`、`"Particle2DFlipbookUp_1::ic"`），确保点击 `100%` 冒泡至父交互节点。
2. **`<= 4.0 px` 细条与缩略图显式 `corner_radius: 0.0` 铁律**：`1.0 px` 分隔线、`2.0 px` 诊断左竖条、`3.0 px` 预览进度条 `Range / Elapsed`、`3.0 px` Prefab 覆盖竖条及 `20×20 px` 子图缩略视口**必须显式设置 `corner_radius: 0.0`**。
3. **外层单图物理隔离与图集刷新零重置铁律**：启用、填充、编辑或清空 `flipbook` **严禁改写外层 `Rendering > Sprite` 单图三元组**；显式空帧槽（`frames[i].is_empty()`）固定渲染 `Solid` 纯色矩形，**严禁隐式回退外层单图**；图集 `Repack` 与缺页回退在帧边界无感刷新 UV，保持模拟步数、`actual_seed`、存活粒子 `age_ticks` 及 `EditorState.scene_dirty` 100% 不变。

---

## 1. 帧表创建、换序、模式参数与缺帧重绑规范（`Particle2DFoldFlipbook`）

### 1.1 面板挂载位置与外层单图无损协同

在 [inspector_particle_2d_ui.rs](../../crates/me-editor/src/inspector_particle_2d_ui.rs) 的 `Appearance & Lifetime` 与 `Rendering` 之间挂载第 5 个子折叠组 **`Flipbook`**（折叠按钮 ID：`Particle2DFoldFlipbook`）：

```text
宽栏 Particle2DFoldFlipbook (iw >= 260px · 以夹具 A/C1 四帧配置为例)
--------------------------------------------------------------------------------
v Flipbook
  Enable Flipbook     [x]                                    (4 / 64 frames)
  + - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - +
  | [🖼] Drop Multiple Sprite (fills all slices) or Single Slice (appends)    | <- Particle2DFlipbookDropZone
  + - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - +
  [⚡ Fill Selected Slices]   [+ Add Frame…]   [+ Solid Slot]   [Clear All]
  ------------------------------------------------------------------------------
  Mode                [ Over Lifetime                        ▾ ]
  Cycles              [ 1         ]
  Start Phase         [ Fixed Frame                          ▾ ]
  Start Frame         [ 0         ]   (0 .. 3)
  Wrap                [ Loop                                 ▾ ]
  ------------------------------------------------------------------------------
  Frames (4 / 64)                                      ‹ Page 1 / 1 ›
    #0★ [■] [ FlipbookStrip.png / Red #1                ▾ ] [↑] [↓] [⌖] [∅] [✕]
    #1  [□] [ None (Solid Quad — Tinted by Color)       ▾ ] [↑] [↓]     [✕]
    #2  [■] [ FlipbookStrip.png / Blue #3               ▾ ] [↑] [↓] [⌖] [∅] [✕]
    #3  [■] [ FlipbookStrip.png / Yellow #4             ▾ ] [↑] [↓] [⌖] [∅] [✕]
--------------------------------------------------------------------------------
v Rendering
  Sprite              [ Spark.png                           ▾ ] [Ping]
    ℹ Ignored while Flipbook is active (4 frames). Disable Flipbook to restore.
```

1. **双向无损切换提示**：
   - 当 `!flipbook.enabled` 时：仅显示 `Particle2DFlipbookEnabled` 复选框（若 `frames` 已含非空配置，右侧附加次级灰标 `"({N} saved frames — inactive)"` 提示帧表已保留未丢失），外层 `Rendering > Sprite` 正常生效。
   - 当 `flipbook.is_active()`（`enabled && !frames.is_empty()`）时：外层 `Rendering > Sprite` 下方自动展示只读说明 `Particle2D::note-outerSpriteBypassed`，明确告知外层单图当前仅作备用保留，随时取消勾选 `Enable Flipbook` 即可同帧无损恢复外层单图渲染。

### 1.2 四路帧表创建与多切片升序填充规则

1. **多切片整图一键升序建表（拖放 `Particle2DFlipbookDropZone` 或点击 `Particle2DFlipbookFillSelected`）**：
   - **触发方式**：① 从 `Project` 拖入 `SpriteMode::Multiple` 且 `slices` 非空的源纹理资产至 `Particle2DFlipbookDropZone`（悬停显绿框 `#2FBF71` 与文案 `"Replace with K slices sorted by Slice ID"`）；② 在 `Project` 选中该源图后直接点击按钮 **`Particle2DFlipbookFillSelected ("⚡ Fill Selected Slices")`**（支持纯键盘 `Tab -> Enter` 与无头脚本触发）。
   - **确定性填充语义**：读取 `meta.sprite.slices`，严格按持久 **`SpriteSlice.id` 升序**排序并取前 `min(slices.len(), 64)` 项（超 `64` 项时状态栏提示 `"Truncated to max 64 flipbook frames"`），整表写入 `flipbook.frames`、自动置 `flipbook.enabled = true`，若原 `FixedFrame(k)` 越界则同步钳制至 `new_len - 1`，**外层 `sprite_guid / sprite_path / sprite_slice_id` 保持 100% 不变**，合为 **1 笔事务**。
2. **单切片／单整图末尾追加**：
   - 向 `Particle2DFlipbookDropZone` 拖入单个展开子切片或 `SpriteMode::Single` 纹理，或点击 **`Particle2DFlipbookAddFrame ("[+ Add Frame…]")`** 从拾取浮层选择条目：当 `frames.len() < 64` 时追加至帧表末尾并置 `enabled = true`（满 `64` 帧时按钮置灰且拖放显琥珀框提示 `"Maximum 64 frames reached"`）。
3. **插入显式空帧槽（`Particle2DFlipbookAddEmpty`）**：
   - 点击 **`[+ Solid Slot]`** 在末尾追加 `ParticleFlipbookFrame2D::default()`（即 `is_empty() == true` 的纯色矩形槽，用于制作闪烁熄灭拍或纯色混合帧，对应夹具 `C1`）。
4. **整表清空（`Particle2DFlipbookClearAll`）**：
   - `frames` 非空时激活；点击单笔将 `frames` 清空（若 `start_phase == FixedFrame(k)` 且 `k > 0` 则同步重置为 `FixedFrame(0)`），保持 `enabled = true` 进入空表回退提示态。

### 1.3 分页帧槽换序、置空、删除联动钳制与推进参数

1. **分页帧槽行（每页 `8` 行，避免 64 帧撑爆滚动区）**：
   - 翻页控件 `Particle2DFlipbookPagePrev` / `Particle2DFlipbookPageNext` 属于面板会话态（不置脏场景）；新增帧时自动翻至末页。
   - 每行 `Particle2DFlipbookRow_{i}` 左侧显示 `#i`（若 `start_phase == FixedFrame(i)` 追加亮青 `★`）与 **`20 × 20 px` 实时缩略框**：有效帧复用 `timeline_2d_panel::thumbnail_id` 渲染真实切片纹素，空槽渲染实心小方块 `□`，缺帧渲染 `4×4` 洋红棋盘格 `!`。
   - **上下换序（`Particle2DFlipbookUp_{i}` / `Particle2DFlipbookDown_{i}`）**：点击 `[↑]`（`i > 0` 可用）或 `[↓]`（`i + 1 < N` 可用）执行 `frames.swap(i, target)`，单笔提交 `"Reorder Particle Flipbook Frame"` 并当帧触发预览重演（如在夹具 A 将 `#0 Red` 与 `#1 Green` 互换，`F1` 立即由纯红切为纯绿）。
   - **单槽替换与置空（`Particle2DFlipbookFrame_{i}` / `Particle2DFlipbookSetEmpty_{i}`）**：点击槽位打开拾取浮层（置顶首项为 `"None (Solid Quad)"`，其余列出工程全部 `Whole Sprite #0` 与已应用子图）或直接拖入单个子切片替换第 `i` 帧；点击 `[∅]` 一键将该槽置为显式 `Solid` 空槽；点击 `Particle2DFlipbookPing_{i} ("[⌖]")` 在 Project 展开并高亮源图及对应子切片。
   - **删除帧槽与 `FixedFrame(k)` 联动钳制（`Particle2DFlipbookDelete_{i}`）**：点击 `[✕]` 移除 `frames[i]`；若移除后剩余帧数 `new_len >= 1` 且 `start_phase == FixedFrame(k)` 满足 `k as usize >= new_len`，**在同一笔事务内自动将 `k` 钳制为 `(new_len - 1) as u32`**（`new_len == 0` 时归 `0`），严防删帧产生非法越界配置。
2. **推进模式、PCG 槽 `6` 相位与参数修复工作流**：
   - `Particle2DFlipbookMode` 下拉切换：
     - `"Over Lifetime"` $\to$ 显示整数框 `"Cycles"`（字段路径 `"flipbook.mode.cycles"`，合法域 `1..=64`）；
     - `"Fixed FPS"` $\to$ 显示浮点框 `"FPS"`（字段路径 `"flipbook.mode.fps"`，合法域 `(0.0, 240.0]`）；
     - `"Static"` $\to$ 隐藏速率框并将 `"Wrap"` 置灰显示 `"Static (Hold Birth Frame)"`。
   - `Particle2DFlipbookStartPhase` 下拉切换 `"Fixed Frame"`（显示 `"Start Frame"` 整数框 `0..N`）与 `"Random Frame"`（显示说明 `"Uses stateless PCG slot #6 — preserves particle trajectory"`）。
   - `Particle2DFlipbookWrap` 下拉切换 `"Loop"` 与 `"Clamp"`。
   - 外部手写非法 RON（如 `cycles: 0`、`fps: -5.0`、`FixedFrame(8)` 越界）加载后自动归入 `group_of("flipbook.*")` 分组标红，通过既有 `Particle2DRepair -> Particle2DRepairApply` 修复提交。

---

## 2. 空表、空槽、缺帧与图集重烘焙的可视反馈与恢复规范

四类边界与资源变动状态在 **Inspector**、**Editor 视口（Scene 预览 / Game）** 与 **独立 `me-player`** 上的表现及恢复入口严格定义如下：

| 状态类别 | Inspector 可见反馈与状态色 | Editor 视口（Scene / Game）渲染表现 | 独立 `me-player` 行为 | 一键恢复操作入口（固定 ID） |
| :--- | :--- | :--- | :--- | :--- |
| **1. 空帧表回退**<br/>`enabled && N == 0`<br/>(`EmptyFlipbookTable`) | 展开琥珀提示卡 `Particle2DFlipbookEmptyBanner`（`pk::WARN`）：`"⚠ Flipbook enabled with 0 frames — falling back to outer Sprite."` | 回退使用外层 `Rendering > Sprite` 单图（外层为空则绘 `Solid`）；按实体仅输出 **`1` 条去重 `WARN`**，绝不置脏场景。 | 输出单次 `WARN`，按外层单图预检渲染并以**退出码 `0`** 正常完成。 | • `Particle2DFlipbookFillSelected`<br/>• `Particle2DFlipbookAddFrame`<br/>• `Particle2DFlipbookDisableBtn ("Disable Flipbook")` |
| **2. 显式空帧槽**<br/>`is_active() && frames[i].is_empty()`<br/>（夹具 `C1`） | 帧槽行呈中性灰蓝 `"None (Solid Quad)"` 与 `□` 图标，**零红框、零警告条**。 | 命中槽 $i$ 的粒子绘 `world_solid` 纯色矩形（乘算 `start_color * gradient(t)`），同组其他贴图帧粒子同帧正常采样且保持同批 Draw Call；**`0` 告警**。 | 预检通过，渲染像素与 Editor `100%` 全等，**退出码 `0`**。 | 点击 `Particle2DFlipbookFrame_{i}` 或拖入切片随时替换为贴图帧。 |
| **3. 缺帧槽（缺源图／GUID 冲突／删切片）**<br/>`!frames[i].is_empty()` 解析失败（夹具 `C2`） | 对应行描 `pk::ERR` 红框显示 `"! Missing Slice #2"`（**原地保留断链 `guid / path / slice_id`**）；列表顶部展开红卡 `Particle2DFlipbookMissingCard` 列出全部失效帧号与原因。 | **逐粒子局部隔离**：仅当前步 `frame_index == Some(i)` 的粒子绘制 `world_missing_sprite` 洋红棋盘格（黑底上偶数格 sRGB **`(237,0,237)±1`**、奇数格 **`(56,0,56)±1`**）；**其余有效帧粒子同帧正常渲染原色贴图，绝不整组连坐变洋红**！每坏引用仅输出 **`1` 条去重 `WARN`**（次圈重入 `0` 新增告警）。 | **`F0` 前全量预检 `frames[0..N)` 硬阻断**：即使 `F0` 存活数为 `0`，立即向 `stderr` 打印实体与 `frames[i]` 错误，**不生成 PNG 且 `exit_code != 0`**（`me-cli build` 返回 `1`）。 | • `Particle2DFlipbookRebind_{i} ("Reselect Valid Slice…")`：单笔重绑（`1` 次 `Ctrl+Z` 退回原断链值）；<br/>• `Particle2DFlipbookLocateBroken_{i} ("Locate Source")`：跳源图开 `Sprite Editor` 补回切片；<br/>• `Particle2DFlipbookSetEmpty_{i} ("Convert to Solid")`。 |
| **4. 图集重烘焙（`Repack`）与缺页回退**<br/>（夹具 `C3`） | • 正常 `Repack`（如 `padding 2 -> 8`）：静默无错；<br/>• `.mcook` 图集页丢失／过期：显示柔和琥珀提示 `Particle2D::note-flipbookFallback ("Source Sprite fallback · ...")`。 | 帧边界通过 `SpriteAssets::refresh()` 原子切换最新 UV 或回退源图采样；**模拟步数、`seed` 与粒子 `age_ticks` 100% 连续零重置**，画面像素零撕裂零差异，`scene_dirty` 不变。 | 缺图集页而源图完好时自动回退源图正常渲染，**退出码 `0`** 且像素零差异。 | `Particle2DFlipbookOpenAtlas ("Open Sprite Atlas")`：跳转选中所属 `.spriteatlas.ron` 执行 `Repack`。 |

---

## 3. `Scene` 独立粒子预览条：暂停、逐帧、往返拖动与重置规范

在 [particle_preview_ui.rs](../../crates/me-editor/src/particle_preview_ui.rs) 现有 `Scene` 独立预览控制条（`Play / Pause`、`Step`、`Restart`、进度滑轨与 `Go to Step`）基础上，补齐序列帧逐帧检视闭环：

```text
Scene 右下角独立粒子预览浮层 (Wide >= 300px · 展开 Details 检视夹具 B F2 暂停态)
+----------------------------------------------------------------------+
| Particle Preview · SortOldest_Emitter                            [▴] |
| Paused · F2 · 33.3 ms                                                |
| [ ▶ Play ]  [ → Step ]  [ ↺ Restart ]                                |
| F0 [========●=========================] F60   Go to Step [ F2      ] |
| Seed 7 · Alive 2/2 · Dropped 0                                       |
| Requested 2 · Spawned 2 · Expired 0                                  |
| Frames (Oldest→Youngest): [1, 0]                                     | <-- 新增实时画家序帧号读数行!
+----------------------------------------------------------------------+
```

1. **暂停（`Pause`）与逐帧单步（`Step`）确定性行为**：
   - 初始选中处于 `Ready · F0 · 0.0 ms`（`alive = 0`，尚未执行 `step()`）。
   - 每点击 **`1` 次 `[→ Step]`**（`ParticlePreviewStep`）：若在 `F0` 则先锁定会话 `actual_seed` 初始化模拟，随后精确执行 **`1` 次** `simulation.step()` 转入 `Paused · F{k}`（存量粒子先 `age_ticks += 1` 与到期回收，再生成当步 `age_ticks = 0` 的新粒子）。
   - 在 `Paused` 态下：缩放／平移 `Scene` 视口、展开折叠面板或触发图集 `Repack`，存活粒子的 `(ordinal, age_ticks, start_offset, frame_index)` 保持绝对静止零漂移，且图集 `Repack` 后暂停帧立即采用新图集 UV 重绘。
2. **画家序实时帧号遥测行（`ParticlePreview::Frames`）**：
   - 当选中发射器 `flipbook.is_active() == true` 且点开右上角 `Details`（`ParticlePreviewDetails`）时，在 `Requested / Spawned / Expired` 下方渲染 `ParticlePreview::Frames`：
   - 直接读取 `CompletedFrame` 提取的可见 `quads`（已按 `OldestFirst` 或 `YoungestFirst` 排序），输出与无头诊断日志 `frame_indices=[...]` 完全一致的序列（最多展示前 `16` 项，超出追加 `,+<rem>`；显式空槽标注 `k(S)`，缺帧槽以琥珀／红字标注 `!k`），使美术在逐帧点 `Step` 时直观核对帧推进与画家叠色次序。
3. **往返拖动（`Scrub` / `Go to Step`）、`Restart` 与全局 `Play / Stop` 隔离**：
   - 拖动进度滑轨或在 `Go to Step` 输入目标步（如 `F4 -> F1 -> F4`）回车：以当前会话锁定的同一 `actual_seed` 从 `F0` 重跑至目标步，往返至同一帧号时的 `frame_indices` 与像素 `100%` 逐位一致。
   - 点击 `[↺ Restart]`：回到 `F0`（`alive = 0`）并保留当前会话 `actual_seed`。
   - 点击主工具栏 `Play` 进入全局运行态时挂起 `Scene` 预览；点击 `Stop` 销毁运行态粒子与缺帧告警锁存，100% 还原作者 `flipbook`、`scene_dirty`、场景撤销栈及进入 `Play` 前暂停的预览步数与 `seed`。

---

## 4. 单笔撤销重做、Prefab 覆盖与 `200 px` 极窄栏规范

### 4.1 全操作单笔 `TransactionLog` 撤销矩阵与 Prefab 复合覆盖

1. **单笔场景事务提交规则**：全部 `Flipbook` 编辑统一经 `particle_2d_ops::edit(..., ParticleEdit::Replace(Box::new(value)))` 提交为 **`1` 笔原子场景事务**（重复赋相同值短路 `0` 事务；数值框连续拖拽松手合并 `1` 笔，中途按 `Escape` 回滚且 **`0` 事务**）：
   - `"Toggle Particle Flipbook"`（启停开关，保留 `frames` 与外层单图）；
   - `"Fill Particle Flipbook Slices"`（多切片整图拖入或点 `Fill Selected Slices` 整表替换）；
   - `"Add Particle Flipbook Frame"` / `"Add Solid Flipbook Slot"` / `"Clear Particle Flipbook Frames"`；
   - `"Reorder Particle Flipbook Frame"`（`[↑]` / `[↓]` 换序）；
   - `"Set Particle Flipbook Frame"`（单槽拾取／拖放替换、置空 `[∅]` 或缺帧 `Reselect Valid Slice…` 重绑——重绑后按 `1` 次 `Ctrl+Z` 精确恢复原断链 `slice_id`）；
   - `"Remove Particle Flipbook Frame"`（删槽并同步钳制 `FixedFrame(k)`，按 `1` 次 `Ctrl+Z` 同时恢复被删帧与原 `k`）；
   - `"Edit Particle Flipbook Mode"`（修改 `Mode / Cycles / FPS / StartPhase / Wrap`）。
2. **Prefab 实例复合单键覆盖（`"particle_system_2d.flipbook"`）**：
   - 整个 `ParticleFlipbook2D` 作为单一复合覆盖键 `"particle_system_2d.flipbook"` 参与 Prefab 差异对账（与外层 `"particle_system_2d.sprite"` 完全独立：修改帧表不标脏外层单图，修改外层单图不标脏帧表）。当帧表发生覆盖时，`Particle2DFoldFlipbook` 折叠头左侧绘制 `3.0 px` 直角蓝条（`corner_radius: 0.0`），支持在 `Overrides` 浮层对整组 `flipbook` 执行一键 `Revert` 或 `Apply`。

### 4.2 `200 px` 极窄栏（`iw = 200 px`, `inner_w = 184.0 px`）几何像素预算

当窗口缩至 `880 × 640` 或右侧 Inspector 缩至最小 **`iw = 200.0 px`**（扣除左右内边距后净宽 **`inner_w = 184.0 px`**）时，帧槽行与操作栏自动切换为双行堆叠卡片，确保 `overflow_x == 0.0 px`：

```text
极窄栏 Particle2DFoldFlipbook (iw = 200px, inner_w = 184.0px)
--------------------------------------------------------
v Flipbook
  Enable Flipbook                              [x]
  + - - - - - - - - - - - - - - - - - - - - - - - - - +
  | [🖼] Drop Multiple / Slice                 (184)  |
  + - - - - - - - - - - - - - - - - - - - - - - - - - +
  [          ⚡ Fill Selected Slices          (184×24) ]
  [ + Add Frame (89) ]     [ + Solid Slot (89) ]
  [                Clear All                 (184×22) ]
  Mode
  [ Over Lifetime                            ▾ (184) ]
  Cycles              [       1 (76) ]
  Start Phase
  [ Fixed Frame                              ▾ (184) ]
  Start Frame         [       0 (76) ]
  Wrap
  [ Loop                                     ▾ (184) ]
  ------------------------------------------------------
  Frames (4 / 64)                          ‹ 1 / 1 ›
  +----------------------------------------------------+
  | #0★ [■20] [ FlipbookStrip / Red #1       ▾ (124) ] | <- 行1: 24+4+20+4+124 = 176px
  |     sRGB 8×8              [↑22][↓22][⌖22][∅22][✕22]| <- 行2: 摘要 + 按钮组 <= 176px
  +----------------------------------------------------+
--------------------------------------------------------
```

- **窄栏命中与零截断保证**：双行帧卡片内边距 `4.0 px`（内净宽 `176.0 px`）；首行拾取框宽 `124.0 px`，次行右侧操作按钮高 `20.0 px`、宽 `22.0 px`（间距 `2.0 px`，5 钮共 `118.0 px`），诊断恢复按钮全部改为单列 `172 × 24 px` 全宽堆叠，所有按钮中心 `100%` 可点击命中。

---

## 5. 映射夹具 A～C 双端帧号与像素真值的可复现走查清单

### 5.1 对应系统规格夹具 A～C 的全链路操作与帧号／像素断言总表

基于上游规格 §5.1 原创确定性夹具集 `assets/particles-2d-flipbook/`（离屏分辨率 **`320 × 180`**，黑底 `(0,0,0,255)`，`FlipbookStrip.png` 4 切片：`#1` 红 `(255,0,0)`、`#2` 绿 `(0,255,0)`、`#3` 蓝 `(0,0,255)`、`#4` 黄 `(255,255,0)`，`Flipbook.spriteatlas.ron` 初始 `padding_px = 2`），将编辑器界面操作与双端输出逐项对应如下：

| 夹具与子场景 | 可复现编辑器／命令行操作步骤 | 双端帧号序列（`frame_indices` / 预览条读数） | `320×180` 关键坐标 RGBA8 像素与退出码断言 |
| :--- | :--- | :--- | :--- |
| **夹具 A：固定步推进与包裹**<br/>`LifetimeLoop.mscene.ron` | 1. 打开场景，分别选中 `Cycle1_Emitter`、`Cycle2Loop_Emitter`、`FixedFpsClamp_Emitter`；<br/>2. 在 `Scene` 预览条连续点击 `[→ Step]` 从 `F0` 逐帧走完 `F11`（并测 `F4 -> F1 -> F4` 往返 `Scrub`）；<br/>3. 运行 `me-player` 逐帧抓图比对。 | • `F0`: 三发射器均未出生 `[]`<br/>• `Cycle1` (`life=4, cycles=1, Clamp`): `F1..F4` 依次 `[0],[1],[2],[3]`，`F5..` `[]`<br/>• `Cycle2Loop` (`life=8, cycles=2, Loop`): `F1..F8` 依次 `[0],[1],[2],[3],[0],[1],[2],[3]`，`F9..` `[]`<br/>• `FixedFpsClamp` (`life=10, 30fps, Clamp`): `F1..F8` 为 `[0],[0],[1],[1],[2],[2],[3],[3]`，**`F9..F10` 钳制末帧 `[3]`**，`F11` `[]` | • `F0` / `F11`: `(80,90),(160,90),(240,90)` 全黑 `(0,0,0)`<br/>• `(80,90)`: `F1..F4` 红$\to$绿$\to$蓝$\to$黄，`F5` 黑<br/>• `(160,90)`: `F5..F8` 第二圈红$\to$绿$\to$蓝$\to$黄，`F9` 黑<br/>• `(240,90)`: `F9..F10` 保持纯黄 `(255,255,0)`；Editor 与 Player 逐帧像素 `0` 差异，`Scrub` 往返 `100%` 重合。 |
| **夹具 B（上／中）：容量淘汰相位不变性**<br/>`CapacityPhase.mscene.ron` | 选中 `RandomStatic_Capacity`（`y_px=46`）与 `RandomPhase_Capacity`（`y_px=86`）（`max_particles=2, seed=Fixed(7), RandomFrame`），点 `Step` 核对 `F1..F9` 预览条 `Dropped` 与 `Frames` 读数。 | • `F1..F2`: `drop=0`, `ord=0(start=0), ord=1(start=1)`<br/>• `F3..F4`: 满容丢弃 `ord=2,3`（`Dropped` 升为 `1 -> 2`）<br/>• **`F5`**: `ord=0` 到期，新出生 **`ord=4` 精确抽中 PCG 槽 `6` `start_offset = 2`（蓝）**：`Static` 为 `[1, 2]`，`Phase` 为 `[0, 2]` | • `F3`: `(120,46)` 与 `(120,86)` 为黑 `(0,0,0)`（证无第 3 颗挤入）<br/>• **`F5`**: 新出生点 **`(120,46)` 与 `(120,86)` 均为纯蓝 `(0,0,255)`**，`(180,46)=(0,255,0)`、`(180,86)=(255,0,0)`<br/>• `F6`: `(140,46)` 保持纯蓝 `Static(2)`，`(140,86)` 推进为纯黄 `Phase(3)`。 |
| **夹具 B（下）：异帧粒子画家保序混色**<br/>`CapacityPhase.mscene.ron` | 选中 `SortOldest_Emitter` `(120,134)` 与 `SortYoungest_Emitter` `(200,134)`（半透 `a=0.5`），逐帧核对 `F2..F4` `Frames` 顺序与重叠中心像素。 | • `SortOldest`: `F2 [1,0]`、`F3 [2,1]`、`F4 [3,2]`<br/>• `SortYoungest`: `F2 [0,1]`、`F3 [1,2]`、`F4 [2,3]`（单流保序不按帧聚簇重排） | • `(120,134)`: `F2 (188,137,0)±1`、`F3 (0,188,137)±1`、`F4 (137,137,188)±1`<br/>• `(200,134)`: `F2 (137,188,0)±1`、`F3 (0,137,188)±1`、`F4 (188,188,137)±1`。 |
| **夹具 C1：显式空帧槽 `Solid`**<br/>`EmptySlotSolid.mscene.ron` | 检查帧表 `[#1 Red, None(Solid), #3 Blue, #4 Yellow]` 在 Inspector 的 `□` 无警显示，双端步进 `F1..F4`。 | `F1..F4` 依次输出 `frame_indices=[0], [1], [2], [3]`（预览条 `F2` 显 `[1(S)]`），双端 **`0` 告警**。 | • `F2` 空槽帧：白染色 `(120,90)` 输出**纯白 `(255,255,255)`**（绝未回退外层单图），青染色 `(200,90)` 输出**纯青 `(0,255,255)`**；Player `exit_code == 0`。 |
| **夹具 C2：缺帧局部隔离、Player 阻断与重绑自愈** | 在隔离副本删除 `FlipbookStrip.png.meta` 中 `slice_id = 2`：<br/>1) 在 Editor 步进 `F1 -> F2 -> F3 -> F6`；<br/>2) 运行 `me-player --frames 0`；<br/>3) 在 Inspector 点击 `Particle2DFlipbookRebind_1` 重绑为 `#4 Yellow` 并测 `Ctrl+Z`。 | • Editor `F1 [0]`、`F2 [!1]`、`F3 [2]`、`F6 [!1]`：每发射器仅打 **`1` 条去重 `WARN`**（`F6` 新增 `0` 条）；<br/>• 重绑 `#4` 后 `F2` 恢复正常 `[1]`。 | • **Editor**：`F1` 正常纯红 `(255,0,0)`；**`F2` 局部绘洋红棋盘格 `(80,90)=(237,0,237)±1`、`(79,90)=(56,0,56)±1`**；`F3` 立即恢复纯蓝 `(0,0,255)`；重绑后 `F2` 变纯黄 `(255,255,0)` 且 `1` 次 `Ctrl+Z` 退回洋红棋盘格；<br/>• **Player**：`F0` 前预检直接报错，**`exit_code != 0` 且不生成 PNG**。 |
| **夹具 C3：图集 `2 -> 8` 重烘焙与缺页回退** | 1) 在 `LifetimeLoop` 暂停于 `Paused · F3` 时，将 `Flipbook.spriteatlas.ron` `Padding` 改为 `8` 执行 `Repack`；<br/>2) 在隔离副本删除图集 `.mcook` 页运行 Editor 与 Player。 | 暂停步数保持 `Paused · F3`、会话 `seed` 与粒子年龄零重置；缺图集页时 Inspector 显琥珀 `Source Sprite fallback` + `[Open Sprite Atlas]`。 | • 重烘焙后 `.mscene.ron / .png / .meta` SHA-256 `0` 变化、`scene_dirty == false`，双端 `F1..F4` 与重烘焙前 **`different_pixels == 0`**；<br/>• 缺图集页回退源图采样后 Player **`exit_code == 0`** 且像素 `0` 差异。 |
| **夹具 C4：旧单 Sprite 零回归** | 打开既有 `assets/particles-2d/scenes/Main.mscene.ron` 保存重开，并跑 `F0..F10`；测试开启再关闭 `Enable Flipbook`。 | `!flipbook.enabled` 下日志不含 `frame_indices` 后缀，行为与接入前逐字符一致。 | `.mscene.ron` **零新增 `flipbook` 行**，`F0..F10` RGBA8 `max_channel_diff == 0`；开关 `Flipbook` 外层单图 `100%` 完好保留。 |

### 5.2 编辑器交互、撤销与窄栏专项门禁表（`UE-PF-01`～`UE-PF-06`）

| 门禁编号 | 核验维度 | 可复现断言与精确通过判据 |
| :--- | :--- | :--- |
| **`UE-PF-01`** | 多切片拖放／按钮填充与换序 | 将 `FlipbookStrip.png` 拖入 `Particle2DFlipbookDropZone`（及点 `Particle2DFlipbookFillSelected`）：按 `id 1..=4` 生成 4 帧并启用，外层单图不变，仅记 `1` 笔事务；点击 `Particle2DFlipbookDown_0` 交换 `#0/#1`，`F1` 像素立即变为纯绿 `(0,255,0)`，单次 `Ctrl+Z` 还原纯红。 |
| **`UE-PF-02`** | 空表三路恢复与显式空槽 `Solid` | 点击 `Particle2DFlipbookClearAll` 验证 `EmptyFlipbookTable` 琥珀卡与单次去重 `WARN`；点击 `Particle2DFlipbookAddEmpty` 验证空槽无错显示 `□ None (Solid Quad)`。 |
| **`UE-PF-03`** | 删帧联动钳制 `FixedFrame(k)` 单笔撤销 | 设 4 帧且 `Start Phase = FixedFrame(3)`，点击 `Particle2DFlipbookDelete_3` 删除末帧：剩余 `3` 帧且 `Start Frame` 自动同步钳制为 `2`（`validate() == Ok`），按 **`1` 次 `Ctrl+Z`** 同时恢复第 4 帧与 `FixedFrame(3)`。 |
| **`UE-PF-04`** | 非法参数修复草稿与 `Esc` 零事务 | 加载含 `cycles = 0` 或 `fps = 300.0` 的损坏组件：发射器停用显红条，点 `Particle2DRepair` 改合法后 `Apply Repair` 记 `1` 笔事务恢复模拟；数值框拖动中途按 `Esc` 回滚且 `0` 事务。 |
| **`UE-PF-05`** | Prefab 复合覆盖与 `Play -> Stop` 恢复 | 在 Prefab 实例上修改帧表仅产生单一 `"particle_system_2d.flipbook"` 覆盖键（不污染 `"particle_system_2d.sprite"`），一键 `Revert` 还原；在 `Paused · F3` 进 `Play` 再点 `Stop`，精确恢复 `Paused · F3`、`seed` 与原 `scene_dirty`。 |
| **`UE-PF-06`** | `200 px` 极窄栏、`"::"` 冒泡与细线 `0` 圆角 | 设窗口 `880 × 640`、Inspector `iw = 200.0 px`（`inner_w = 184.0 px`）：双行帧槽卡片、翻页器与恢复卡 `overflow_x == 0.0 px`、全部按钮中心可点、装饰子节点全含 `"::"`、`<= 4.0 px` 细条与缩略图 `corner_radius == 0.0`。 |

- **零残留自清理纪律**：所有无头验证工程副本、图集重烘焙目录与离屏 PNG 一律写入 `tmp/docs-artifacts/testing-batches/particles-2d-flipbook/<run_id>/`，并在脚本 `try ... finally` 块强制递归删除，严禁向 `docs/` 写入截图或遗留编译／烘焙缓存。
