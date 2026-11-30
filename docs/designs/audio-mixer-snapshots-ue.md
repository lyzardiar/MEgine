# 音频混音分组面板、音源路由拾取与快照试听交互 UE 规格书

- **文档路径**：`docs/designs/audio-mixer-snapshots-ue.md`
- **关联任务**：`task_a972cd4f`
- **上游权威规格**：[audio-mixer-snapshots.md](audio-mixer-snapshots.md)（`task_71adacac`，提交 `481bb09`）
- **关联视觉与交互基线**：[audio-streaming.md](audio-streaming.md) · [audio-streaming-ue.md](audio-streaming-ue.md) · [project-scene-list-ue.md](project-scene-list-ue.md)
- **写作准则**：ASD-STE100（主动语态、单一职责短句、术语一致、零歧义）

---

## 1. 架构拆分、入口复用与自绘渲染铁律

### 1.1 `600` 行架构门禁模块切分

为严守 [check-arch.py](../../scripts/check-arch.py) 单文件 `<= 600` 行软上限，避免膨胀 `panels.rs`、`dock_host.rs`、`controls.rs` 与 `scene_ops.rs`，编辑器侧混音与路由 UI 按以下高内聚模块落盘：

| 模块路径 | 行数预算 | 核心界面与交互职责 |
| :--- | :---: | :--- |
| `crates/me-editor/src/audio_mixer_panel.rs`（新增） | `<= 440` 行 | 承载可停靠 `Audio Mixer` 主面板（兼作 `Project Settings > Audio Mixer` 视图）：渲染快照列表与过渡预览控制栏、有向分组树、多通道推子／紧凑列表条、实时瞬态增益指示与三档窄栏自适应布局。 |
| `crates/me-editor/src/audio_mixer_actions.rs`（新增） | `<= 380` 行 | 管理 `ProjectSettings/AudioMixer.ron` 创建与原子保存、分组／快照增删改名调父、16 步拓扑防环／限深拦截、`MixerFaderDragSession` 单笔合并、独立 `MixerAssetHistory` 撤销重做栈及 `PlayModeMixerBackup` 快照隔离。 |
| `crates/me-editor/src/inspector_audio_routing.rs`（新增） | `<= 260` 行 | 升级 `Fold_Audio`（`AudioSource`）的层级分组拾取器 `AudioOutputGroupPickBtn`、串联有效增益回显、孤儿分组 `Fallback: Master` 琥珀诊断与一键重绑恢复，并同步更新 `Fold_AudioMixer` 摘要抽屉。 |
| `crates/me-editor/src/headless_audio_mixer.rs`（新增） | `<= 460` 行 | 实现 `me-editor --nographics --verify-audio-mixer <dir>`，驱动 `MX-01 ~ MX-08` 采样真值核验、面板增删调父与快照打断走查、`200 px` 窄栏几何命中检查及 `Play/Stop` Windows 文件锁释放探针。 |
| `crates/me-editor/src/{menus.rs, context_menus.rs, modal_windows.rs, viewport_tabs.rs}`（薄接入） | 各净增 `<= 15` 行 | 注册 `Window > Audio > Audio Mixer`（`Win_AudioMixer` / `DockAdd_audio_mixer`）与 `SettingsCat_AudioMixer`，保持窄 `Game` 栏 `GameMuteBtn` 图标可见。 |

### 1.2 语义色板与三条强制实现铁律

1. **视觉色板（统一复用 `crates/me-editor/src/theme_ext.rs::pk`）**：
   - 分组语义：`Master` 根分组强调色 `pk::PINK` (`#F0507A`)；内置分组（`Music / Sfx / Ui`）与常规音频图标 `pk::IC_AUDIO` (`#F5A524`)；自定义子分组与快照覆盖指示 `pk::INFO` (`#5AA9FF`)；实时信号／瞬态插值游标 `pk::OK` (`#2FBF71`)。
   - 门控与告警：显式静音 `M` 激活态 `pk::ERR` (`#F04D58`)；祖先继承静音、独奏 `S` 激活态、`GameMuteBtn` 门控与孤儿分组回退 `pk::WARN` (`#F5A524`)；损坏文件写锁横幅 `pk::ERR`。
2. **装饰子节点 `"::"` 命中冒泡铁律**：所有分组树节点、推子滑轨、静音／独奏按钮、快照行及分组拾取菜单项内部的图标、分贝标签、缩进线与活跃语音计数子节点名称**必须包含 `"::"`**（如 `"MixerMute_Weapons::lbl"`、`"MixerFader_Weapons::Track"`），确保点击命中 `100%` 冒泡至父交互控件。
3. **`<= 4.0 px` 细几何体零圆角铁律**：所有宽度或高度 `<= 4.0 px` 的节点——包含推子 `4.0 px` 轨道与填充条、`1.0 px` 单位增益（`1.00 / 0.0 dB`）刻度线、快照过渡 `3.0 px` 进度条、树形缩进 `1.0 px` 导轨及卡片 `2.0 px` 告警竖条——**必须显式设置 `corner_radius: 0.0`**。
4. **旧工程零写盘与坏档写锁铁律**：缺失 `ProjectSettings/AudioMixer.ron` 时内存只读使用 `AudioMixerAsset::builtin_default()`，打开、试听与 `Play/Stop` **零磁盘创建、零 `scene_dirty` 污染**；遇到损坏文件（`BlockedCorruptFile`）或高版本配置（`BlockedNewerSchema`）时内存回退默认并**强制封锁常规保存按钮**，防止覆盖损坏或截断高版本数据。

---

## 2. 分组管理面板、有向路由防呆与 `AudioSource` 拾取重绑

### 2.1 四处打开入口与旧工程建档横幅

1. **打开入口**：① `Window > Audio > Audio Mixer`（`Win_AudioMixer`，可停靠底部或右侧栏）；② 标签页右键 `Add Tab ▸ Audio Mixer`（`DockAdd_audio_mixer`）；③ `Edit > Project Settings... > Audio Mixer`（`SettingsCat_AudioMixer`）；④ `AudioSource` Inspector 内 `OpenMixerPanelBtn ("Open Mixer ↗")`。
2. **旧工程只读内存默认横幅**：磁盘无 `ProjectSettings/AudioMixer.ron` 时，面板顶栏显示柔和提示 `MixerBuiltinBanner`：`"Built-in Default Mixer (4 Groups · Read-only in memory)"` 与主按钮 **`Btn_CreateAudioMixer ("+ Create AudioMixer.ron", pk::PINK)`**；点击后或首次修改保存时，在 `ProjectSettings/AudioMixer.ron` 原子落盘 `schema_version: 1` 配置（无 `.meta`）。

### 2.2 `Audio Mixer` 标准宽面板布局与有向树增删调父交互

```text
+--------------------------------------------------------------------------------------------------+
| [〰] Audio Mixer [AudioMixer.ron *]  | Audition: [♪ bgm_pad ▾][▶][■] | [↶][↷] [💾 Save Mixer]    |
+-------------------------------------+------------------------------------------------------------+
| SNAPSHOTS              [+ Snapshot] | GROUP ROUTING & CHANNEL STRIPS     Transition: [0.25s ▾][~]|
| +---------------------------------+ | +-------------+ +-------------+ +-------------+ +--------+ |
| | ★ Default (Startup)      [Live] | | | Master      | | Music       | | Sfx         | |Weapons | |
| |   CombatFocus            [▶ Go] | | | Out: Device | | Out: Master | | Out: Master | |Out:Sfx | |
| |   PauseMenu              [▶ Go] | | |   [2v]      | |   [1v]      | |   [0v+1c]   | |  [1v]  | |
| +---------------------------------+ | |  [M]  [--]  | |  [M]  [S]   | |  [M]  [S]   | | [M][S] | |
| Scene Load: [Reset to Startup   ▾]  | |   2.0 ┬     | |   2.0 ┬     | |   2.0 ┬     | |  2.0 ┬ | |
| ----------------------------------- | |   1.0 ┼─●─  | |   1.0 ┼     | |   1.0 ┼─●─  | |  1.0 ┼ | |
| GROUPS (5 / 64 · Max Depth 3 / 8)   | |       │ █   | |   0.8 │─●─  | |       │ █   | |  0.5 ● | |
| +---------------------------------+ | |   0.0 ┴ █   | |   0.0 ┴ █   | |   0.0 ┴ █   | |  0.0 ┴ | |
| | ▼ Master (1.00)            [+]  | | |  [  1.00 ]  | |  [  0.80 ]  | |  [  1.00 ]  | | [0.50] | |
| |   ├─ Music (0.80)          [+]  | | |   0.0 dB    | |  -1.94 dB   | |   0.0 dB    | | -6.0dB | |
| |   ├─ ▼ Sfx (1.00)          [+]  | | |  Eff: 1.00  | |  Eff: 0.80  | |  Eff: 1.00  | |Eff:0.50| |
| |   │    └─ Weapons (0.50) [⋮][+] | | +-------------+ +-------------+ +-------------+ +--------+ |
| |   └─ Ui (1.00)             [+]  | | Path Preview: Weapons (0.50) -> Sfx (1.00) -> Master (1.00)|
| +---------------------------------+ | = Effective Path Multiplier G_path: 0.500 (-6.02 dB)       |
+-------------------------------------+------------------------------------------------------------+
```

| 分组操作 | 固定控件 ID | 拓扑防呆校验（对齐 `validate_mixer_graph`）与可见路由反馈 |
| :--- | :--- | :--- |
| **1. 新增子分组** | 树行尾 `Btn_MixerAddChild_<gid>` 或顶栏 `Btn_MixerAddGroup` | • 在所选父组下新建唯一默认名（如 `"New Group"`），分配全新随机 UUIDv4 `MixerGroupId`，默认 `volume = 1.0, muted = false, output = Some(parent_id)`。<br/>• **硬上限前置门控**：当总分组数已达 `MAX_MIXER_GROUPS = 64` 时全局置灰并提示 `"Max 64 groups reached"`；当所选父组自身已处第 `8` 层（`depth == 8 == MAX_MIXER_DEPTH`）时，该行的 `[+]` 置灰并提示 `"Max routing depth (8) reached"`。 |
| **2. 重命名分组** | 双击组名或点菜单 `MixerRename_<gid>` -> `Inp_MixerGroupName` | • **`Master` 锁定禁改名**（`Music / Sfx / Ui` 允许显示但锁定内置身份，规范禁止改名 `Master`；内置四组锁定标准名以保持与 `AudioBus` 一致）。<br/>• 实时去除首尾空白，拦截空串、`> 64` 字节、含 `'/'` 或 `'\\'` 控制字符及同父兄弟大小写不敏感重名（描红 `pk::ERR` 提示原因）。改名**保持 `MixerGroupId` 恒不变**，已绑定音源下次保存场景时自动刷新 `name_hint`。 |
| **3. 调整有向输出父组（调父）** | 条带顶部 `Btn_MixerRouteOut_<gid> ("Out: <Parent> ▾")` 或树内拖拽 | • **`Master` 固定 `Out: Device`（不可设父）**；其余所有分组必须指向唯一父组 `Some(parent_id)`（严禁双根）。<br/>• **零环路与限深动态过滤**：打开 `Out: ▾` 选择菜单（或拖拽悬停）时，自动将**自身**、**自身的全部后代子孙**（防 `CycleDetected`）以及**挂载后会使本子树最大深度 `> 8` 的候选节点**置灰禁用并标注 `"(Cycle)"` / `"(Exceeds Depth 8)"`。<br/>• 合法改父保持 `MixerGroupId` 不变；若有在播语音，底层自动重建子轨并无损保持播放。 |
| **4. 删除自定义分组** | 行菜单 `Btn_MixerDeleteGroup_<gid>` 或 `Delete` 键 | • **内置四组（`Master / Music / Sfx / Ui`）删除项永久置灰禁用**（提示 `"Built-in bus group cannot be deleted"`）。<br/>• 删除自定义组 $G$ 时：若 $G$ 含有直接子分组或当前打开场景有 `AudioSource` 引用 $G$，展开内联确认条说明：**① $G$ 的直接子分组将自动上移重挂至 $G.\text{output}$ 父组（不级联误删子组）；② 引用 $G$ 的场景音源保留原 ID 并安全回退直通 `Master`；③ 所有快照中关于 $G$ 的覆盖条目同步清理**。单次 `Ctrl+Z` 完整恢复 $G$、原父子拓扑、快照条目并使场景音源当帧自动重连！ |

### 2.3 `AudioSource` Inspector 层级分组拾取与失效路由重绑

升级 `Fold_Audio`（[audio-streaming-ue.md](audio-streaming-ue.md) §3.1）中的原四项 `Output Bus` 行，替换为完整支持多级分组树的 **`Output Group`** 行（固定控件 ID：`AudioOutputGroupPickBtn` + 快捷打开钮 `OpenMixerPanelBtn`）：

1. **层级树状拾取浮层（`OpenMenu::AudioGroupPick`）与旧字段无损兼容**：
   - 点击 `AudioOutputGroupPickBtn` 弹出带搜索框 `Inp_AudioGroupSearch` 的缩进树菜单，展示全图路径、内置标签与当前有效增益，例如：
     - `Master (Built-in · 1.00)`
     - `├─ Music (Built-in · 0.80)`
     - `├─ Sfx (Built-in · Default · 1.00)`
     - `│  └─ Weapons (0.50 · Eff 0.50)`
     - `└─ Ui (Built-in · 1.00)`
   - **写入与旧档兼容规则**：选定自定义分组（如 `Weapons`）时，单笔 `SceneOp::SetAudioSource` 写入 `output_group = Some(MixerGroupRef { id: WEAPONS_ID, name_hint: "Weapons" })`（同时将兼容字段 `bus` 同步为所属顶层内置分支如 `AudioBus::Sfx`）；选定顶层四内置分组且未被重挂时，支持归一表示并与历史无 `output_group` 的旧 `AudioSource`（默认 `AudioBus::Sfx -> MixerGroupId::SFX`）保持 `100%` 行为一致。
   - **运行期 `5 ms` 无爆音热切**：在 `Play` 模式下通过下拉菜单或脚本切换正在播放音源的 `Output Group` 时，语音从当前帧游标 `cursor` 经 `5 ms`（`240` 帧）微交叉淡化平滑迁入新分组轨，Inspector 底部 `Live Runtime Voice` 游标连续不断流、`played_count` 不重复加一。
2. **有效路径串联乘子回显与孤儿分组 `Fallback: Master` 恢复流（映射 `MX-03`）**：
   - **正常态副行 `AudioRouteReadout`**：在 `Output Group` 下方单行回显完整有向汇流链与串联乘子，如 `"Route: Weapons (0.50) → Sfx (0.80) → Master (0.50) · Path Gain 0.20 (-13.98 dB)"`（若路径上任一节点静音，高亮琥珀色 `"· Muted at 'Sfx'"`）。
   - **L1 孤儿／已删分组失效诊断卡 `AudioOrphanGroupCard`**（当 `output_group = Some(gref)` 的 `id` 不在当前混音图中时触发）：
     - `AudioOutputGroupPickBtn` 描琥珀框 `pk::WARN`，文案显示 **`"⚠ Missing '<name_hint>' (Fallback: Master)"`**（若 `name_hint` 为空则显示短 UUID 前 8 位）；
     - 展开琥珀卡片说明：`"Target group does not exist in AudioMixer.ron. Runtime routes directly to Master (bypasses Sfx/subgroups). Authored Group ID is preserved."`（严格对齐 `MX-03b`：此时静音 `Sfx` 不会关断该回退音源，静音 `Master` 仍正常关断它）；
     - 提供两枚一键恢复按钮（编辑态各生成 `1` 笔场景 `TransactionLog`，支持 `Ctrl+Z` 退回原孤儿 ID）：
       1) **`Btn_AudioRelinkGroup ("Relink Group…", pk::PINK)`**：直接展开层级分组拾取菜单重绑有效分组；
       2) **`Btn_AudioResetDefaultSfx ("Reset to Sfx")`**：清除失效 `output_group`，恢复默认 `Sfx` 路由。

---

## 3. 增益推子、四级静音／独奏状态与试听控制归属契约

### 3.1 线性推子、实时瞬态双游标与四级门控（`P0 > P1 > P2 > P3`）视觉规范

1. **无截断线性推子（`[0.00, 2.00]`）与双游标指示**：
   - 每个分组包含滑轨 `MixerFader_<gid>` + 精确数值框 `MixerGainEdit_<gid>` + 副分贝读数 `MixerDbLabel_<gid>`（`1.00 = 0.0 dB` 处刻有 `1.0 px` 直角基准白线，`2.00 = +6.02 dB`，`0.00 = -∞ dB`；底层直通 `LinearGainEffect` 精确 `f32` 乘法，无 `-60 dB` 截断）。
   - **目标推子 vs 瞬态增益双层可视化**：
     - **实心圆柄／横柄 `::Thumb`**：代表当前快照目标值或手动设定值；
     - **实时翠绿／青色细柱 `::LiveBar`（`corner_radius: 0.0`）**：实时读取底层 `LinearGainEffect.current_volume * M_eff`！当执行快照平滑过渡（`MX-04`）或半途打断重插值（`MX-05`）时，用户可直接目视 `::LiveBar` 从冻结瞬态点平滑滑向新 `::Thumb` 目标而绝无阶跃跳变。
2. **四级静音与独奏优先级状态表（`P0 > P1 > P2 > P3`）**：

| 优先级与控制源 | 触发控件 ID | 本节点与上下游子树的精确视觉与信号表现 | 持久化与非破坏保证 |
| :--- | :--- | :--- | :--- |
| **`P0` 编辑器静音门**<br/>`editor_mute_gate` | `Game` 视口栏 `GameMuteBtn`（窄栏保持 `22×22 px` 图标可见） | `GameMuteBtn` 亮粉红 `pk::PINK`；`Master` 条带顶部亮琥珀胶囊 **`"Muted by Game Bar"`**，全树 `::LiveBar` 归零；各分组自身 `M` 钮与推子读数保持原样。 | 纯编辑器会话开关，不改写任何分组 `muted` 或快照数据。 |
| **`P1` 层级显式静音**<br/>`group.muted` | 分组条 `MixerMute_<gid> ("M")` | • **本组显式静音（`muted == true`）**：`[M]` 呈实心红底 `pk::ERR`；<br/>• **父／祖先静音（如 `Sfx.muted = true` 时的子组 `Weapons`，映射 `MX-02a`）**：`Weapons` 的 `[M]` 呈**空心琥珀虚框**并带悬停提示 `"Muted via ancestor 'Sfx' (own Mute is Off)"`，条带半透变暗；解除 `Sfx` 静音后 `Weapons` 立即按自身未静音状态恢复（映射 `MX-02c`）。 | 写入当前编辑快照覆盖（或分组基线）；**严禁级联篡改子组 `muted` 布尔字段**。 |
| **`P2` 调试独奏门控**<br/>`solo_set` | 非根分组条 `MixerSolo_<gid> ("S")`（`Master` 无独奏或固定置灰） | • 激活组 `[S]` 亮实心琥珀 `pk::WARN`；<br/>• **透传母线（如 `Weapons.solo == true` 时的父组 `Sfx`）**：`Sfx` 显示青色虚框微章 `"Pass-Thru"`（放行 `Weapons` 子轨，但将直连在 `Sfx` 上的非独奏音源静默 `S_route = 0`）；<br/>• 其余无关分支（如 `Music`、`Ui`）显示灰标 `"Solo-Muted"`；若独奏组或其祖先同时 `P1` 静音，**`P1 Mute` 胜出保持静音**。顶栏亮起一键清除钮 **`Btn_MixerClearAllSolo ("Clear Solo")`**。 | **100% 纯内存调试态，严禁写入 `AudioMixer.ron`**。 |
| **`P3` 线性增益**<br/>`V_inst ∈ [0.0, 2.0]` | `MixerFader_<gid>` / `MixerGainEdit_<gid>` | 连续拖拽以 `5 ms`（`240` 帧）微斜坡实时平滑作用于音频轨，松手合并为 `1` 笔历史记录，中途按 `Escape` 零记录回退。 | 写入 `MixerAssetHistory`（Play 态仅改运行期沙箱）。 |

### 3.2 试听控制权归属矩阵（Edit 独占试听 vs Play 实时会话 — 核心边界契约）

在 [audio-streaming-ue.md](audio-streaming-ue.md) §3.3 基础上，明确 `Audio Mixer` 面板试听、快照过渡预览与运行态会话的控制权归属：

| 控制维度 | 编辑态（`!state.is_playing` · Authoring & Audition） | 运行态（`state.is_playing` · Live Sandbox / `me-player`） |
| :--- | :--- | :--- |
| **发声通道归属** | **共用全局唯一 `preview_slot`（最多 `1` 路）**：可由 `AudioSource` Inspector 的 `[▶ Audition]`（自动走该音源绑定的 `Output Group` 子轨！）发起，或直接点击 `Audio Mixer` 顶栏内置试听器 `MixerAuditionClipPick` + `MixerAuditionPlayBtn`（抢占同一 `preview_slot` 往所选分组注入测试循环音）。 | **绑定场景并发 `VoicePool`（`32` 路总池 / `8` 路流池）**：进入 `Play` 首步同栈关闭并清空 `preview_slot`，面板实时反映场景全部活跃实体语音计数 `"<k>v"`。 |
| **点击快照行 vs 点击 `[▶ Go]` 试听过渡** | • **单击快照行名称**：切换当前**静态编辑目标快照**（推子立即切到该快照作者值供编辑，`0` 过渡动画）；<br/>• **点击快照行右侧 `[▶ Go]`（`Btn_MixerPreviewSnap_<sid>`）**：按面板右上设定的预览时长（默认 `0.25 s`，可选 `0.0s / 0.1s / 0.25s / 1.0s`）与曲线（`Linear / SmoothStep / EqualPower`）在混音引擎中执行真实定时过渡试听（支持半途点击另一快照 `[▶ Go]` 直接预演 **`MX-05` $C^0$ 打断重插值**！）。 | 面板顶部亮起粉色横幅 **`● LIVE PLAY MIXER — Edits & transitions revert on Stop`**；点击任意快照 `[▶ Go]` 或脚本调用 `ME.audio.transitionToSnapshot(...)` 直接驱动运行态过渡，顶栏实时显示过渡进度条 `"CombatFocus → PauseMenu (50% · Linear)"`。 |
| **推子／静音修改的归属与解耦** | 修改推子或 `[M]` 写入当前选中快照的 `overrides`（选中 `Default` 时同步基础值），记入 **`MixerAssetHistory`** 并置 `mixer_dirty = true`（**绝不置位场景 `scene_dirty`**）。若正在执行快照试听过渡时手动拖动某单组推子，仅将该单组从在途过渡解绑，其余分组继续滑完过渡。 | 运行期手动推子、`[M]`、`[S]` 与快照切换仅作用于运行期内存沙箱（**`0` 笔 `MixerAssetHistory`、`mixer_dirty` 与 `scene_dirty` 均不变**）。 |
| **`Pause / Step / Stop` 生命周期与文件锁** | 切换场景、重导入音频或关闭面板试听器立即停止 `preview_slot` 并释放文件锁。 | • `Pause`：冻结全部语音游标与在途快照 `elapsed_samples`（进度条显示 `"Paused"`）；<br/>• `Step`：精确推进 `+800` 样本帧（`48 kHz @ 60 Hz`）并刷新 `::LiveBar`；<br/>• `Stop`：同栈销毁全部运行语音、**立即 `drop` 释放全部 OGG/WAV `StreamFileGuard` 句柄（零 Windows `os error 32`）**，并以 `0.0 s` 从 `PlayModeMixerBackup` 逐位还原编辑态推子、静音、`Solo` 与脏标。 |
| **无声卡／热拔出表现** | 自动运行于 `48_000 Hz` `HeadlessAudioBackend`：顶栏右侧显示柔和徽标 `[Headless 48kHz]`，试听游标与快照过渡 `::LiveBar` 照常按帧精确推进，零报错弹窗。 | 同左；USB／蓝牙声卡运行期热拔出时主线程锁存全图瞬态增益、过渡进度与语音游标无缝切入 `HeadlessAudioBackend` 续跑，输出 1 条去重 `WARN`。 |

---

## 4. 快照编辑、双撤销栈隔离、坏档保护与 `200 px` 窄栏适配

### 4.1 快照管理、稀疏覆盖标记与跨场景加载策略

1. **快照列表与启动项配置**：
   - 内置 `Default` 快照（`MixerSnapshotId::DEFAULT`）固定置顶，**禁止删除、禁止重命名**；默认带金色星标 `★ Startup`。
   - 点击 `Btn_MixerAddSnapshot ("+ Snapshot")`（上限 `MAX_MIXER_SNAPSHOTS = 64`）以当前选中快照参数为基线克隆新快照（分配随机 UUIDv4 `MixerSnapshotId`）；右键或行菜单提供 `Rename`、`Duplicate`、**`Set as Startup Default`**（更新 `AudioMixerAsset.default_snapshot`）与 `Delete`（若删掉的是原 `default_snapshot`，自动将 `default_snapshot` 回退至 `DEFAULT`）。
   - 快照列表下方常驻 `Scene Load Policy` 选择器 `Btn_MixerScenePolicy`：`Reset to Startup Snapshot`（默认，切场景同帧 `0.0 s` 重置回初始快照）与 `Keep Current Snapshot`。
2. **快照内分组稀疏覆盖（`MixerGroupOverride`）显式表达**：
   - 当编辑非 `Default` 快照（如 `CombatFocus` 或 `PauseMenu`）时：若某分组在 `snapshot.overrides` 中有显式条目，推子框顶亮起青蓝圆点 `● Overridden` 并提供单点还原小钮 `Btn_SnapClearOverride_<gid> ("↺")`（移除该覆盖键使其回退继承分组基础音量／静音）；拖动未覆盖分组推子或切换 `[M]` 时自动插入对应 `MixerGroupOverride`。

### 4.2 独立双撤销栈契约与坏档写锁保护

1. **`MixerAssetHistory` 与场景 `TransactionLog` 双栈解耦**：
   - **`Audio Mixer` 面板焦点下**：`Ctrl+Z / Ctrl+Y`（及面板顶栏 `[↶] / [↷]`）仅操作 `MixerAssetHistory`（覆盖分组增删改名调父、推子松手单笔合并、静音与快照编辑）；点击 **`Btn_SaveAudioMixer ("💾 Save Mixer", Ctrl+S)`** 调用 `me_project::atomic_ron` 原子写盘 `ProjectSettings/AudioMixer.ron` 并清零 `mixer_dirty`。关闭含未保存修改的面板或退出编辑器前提示 `[Save Mixer & Continue]` · `[Discard]` · `[Cancel]`。
   - **`Hierarchy / Scene / Inspector` 焦点下**：`Ctrl+Z / Ctrl+Y` 操作场景 `TransactionLog`（含 `AudioSource.output_group` 修改）。
2. **L2 损坏／环路文件与 L3 高版本文件写锁横幅**：
   - 当磁盘 `AudioMixer.ron` 触发 L2（RON 语法损坏或 `validate_mixer_graph` 检出环路／缺内置组／超深 -> `BlockedCorruptFile`）时：面板置顶渲染红底横幅 `MixerBlockedBanner`（展示具体校验错误与路径），内存只读运行 `builtin_default()`，**`Save Mixer` 按钮强制置灰锁死**，仅提供 `[Reload After External Fix]` 与 **`[Backup .corrupt.bak & Reset Default]`**（将坏原件备份后重建合法默认配置）。
   - 当触发 L3（`schema_version > 1` -> `BlockedNewerSchema`）时：渲染琥珀横幅说明文件来自更高版本引擎，**彻底封锁保存与重置写盘操作**以保护高版本字段不丢失。

### 4.3 三档响应式布局与 `200 px` 极限窄栏像素预算

```text
200px 极限窄栏 (停靠侧栏 Audio Mixer 宽 w = 200.0px, 左右 pad=[8,8], 净宽 inner = 184.0px):
+----------------------------+
| 〰 Mixer *     [↶][↷] [💾]  | <- 顶栏紧凑工具行: 标题 + Undo(22)+Redo(22)+Save(28) <= 184px
| Snap: [★ Default     ▾][▶] | <- 快照下拉 (152px) + 4px + [▶ Go] 试听钮 (28px) = 184px!
| Dur : [0.25s ▾] [Linear ▾] | <- 过渡时长 (84px) + 4px + 曲线 (96px) = 184px
|----------------------------|
| ▼ Master        [M] [1.00] | <- 分组子行 1: 树缩进+名(106px) + [M](22px) + 数值框(52px) = 184px
| [=========┼●=========]     | <- 分组子行 2: 全宽 184px 线性推子 + 实时 LiveBar (0圆角!)
|  ├─ Music    [M][S] [0.80] | <- 子组行 1: 缩进名(82)+[M](20)+2+[S](20)+4+数值框(52) <= 184px
|  [=======●─┼─────────]     |
|  ├─▼ Sfx     [M][S] [1.00] |
|  │ └─Weapons [M][S] [0.50] | <- 深层节点名自动 middle/tail ellipsis 保底 >= 56px 可读区
|  │ [====●────┼─────────]   |
| [+ Group]    [Clear Solo]  | <- 底栏双钮: 88px + 8px + 88px = 184px
+----------------------------+
```

- **宽面板（`w >= 560 px`）**：左栏 `210 px`（快照表 + 有向分组树）+ 右栏横向并排纵向推子通道条（每条宽 `78 px`）。
- **中面板（`300 <= w < 560 px`）**：上方快照横条 + 下方单行紧凑横推子列表（`树名 | [M][S] | 横推子 | [数值框] | Out:▾`）。
- **极限窄栏（`200 <= w < 300 px`）**：`Audio Mixer` 与 `Fold_Audio` Inspector 均按 `pad = [8, 8]` 收敛至 **`184.0 px` 净宽**：快照切换收缩为顶部下拉框 `152 px` + 右侧 `28 px` `[▶]` 试听钮；每个分组拆为上下双子行（上行缩进组名 + `M / S` + `52 px` 数值框；下行 **`184.0 px` 全宽横推子**）；`Fold_Audio` 的 `Output Group` 选择器与孤儿恢复按钮自动切为 `184.0 px` 全宽单列按钮，确保 `100%` 零文字截断、零控件重叠。

---

## 5. 全链路可复现走查与采样对账清单（`AMX-01 ~ AMX-12`）

下游实现在 `me-editor --nographics --verify-audio-mixer <tmp_dir>` 与 `me-player --headless-audio-capture <tmp_wav>` 中执行以下 12 组走查，完整映射上游规格 §4.2 的 `MX-01 ~ MX-08` 逐样本真值（全部临时产物写入 `tmp/docs-artifacts/testing-batches/audio-mixer-snapshots/`，严禁写入 `docs/`）：

| 走查编号 | 映射上游真值／专项维度 | 可复现操作步骤（UI／脚本／无头序列） | 预期界面状态、撤销真值与 `48 kHz` 采样幅度判据 |
| :--- | :--- | :--- | :--- |
| **`AMX-01`** | 旧工程零写盘、建档与分组增删调父防环 | 1. 打开无 `AudioMixer.ron` 工程检视 `Audio Mixer`；<br/>2. 点 `+ Create AudioMixer.ron`；<br/>3. 在 `Sfx` 下新建 `Weapons` -> 尝试将 `Sfx` 的 `Out` 指向子组 `Weapons`（测环路）-> 构造 8 层链测试第 9 层 `[+]` 门控；<br/>4. 检视内置四组删除门控。 | 1. 建档前零磁盘文件、`scene_dirty == false`；<br/>2. `Sfx` 的 `Out: ▾` 中 `Sfx` 与后代 `Weapons` 置灰标 `(Cycle)` 拒绝成环；第 8 层节点 `[+]` 置灰标 `(Max Depth 8)`；<br/>3. `Master / Music / Sfx / Ui` 删除按钮永久置灰，`Master` 禁改名禁设父。 |
| **`AMX-02`** | **`MX-01a..c`**<br/>三级有向串联增益与路径回显 | 加载 `AudioMixer.ron` 夹具，选中绑定 `Weapons` 的音源检视 `AudioRouteReadout`；依次按 `MX-01a/b/c` 调整 `(Master, Sfx, Weapons)` 推子并叠加父组 `Sfx` 第 2 路音源。 | Inspector 精确回显 `Weapons × Sfx × Master` 串联乘子（`0.50` -> `0.20`）；主输出采样逐帧匹配 `MX-01a` `(+0.25, +0.32)`、`MX-01b` `(+0.10, +0.16)`、`MX-01c` `(+0.25, +0.16)`（误差 `<= 1e-5`）；推子连续拖拽松手仅入 `MixerAssetHistory` **`1` 笔**，中途 `Esc` `0` 笔回退。 |
| **`AMX-03`** | **`MX-02a..c`** + `Solo` & `GameMuteBtn`<br/>四级门控非破坏隔离 | 1. 在 `Default` 下点 `MixerMute_Sfx`（`MX-02a`）-> 再点 `MixerMute_Master`（`MX-02b`）-> 再次点 `Master` 解除（`MX-02c`）；<br/>2. 开启 `MixerSolo_Weapons` 验证母线透传；<br/>3. 点击 `GameMuteBtn` 验证 `P0` 门控与保存检查。 | 1. `Sfx` 静音时子组 `Weapons` 显示空心琥珀继承静音且 `Weapons.muted` 保持 `false`；采样精确匹配 `(0.0, +0.32) -> (0.0, 0.0) -> (0.0, +0.32)`；<br/>2. `Weapons` 独奏时 `Sfx` 标 `Pass-Thru`（放行 `Weapons`、静默直连 `Sfx` 音源），保存 `AudioMixer.ron` 不含任何 `solo` 字段；<br/>3. `GameMuteBtn` 使 `Master` 显示 `"Muted by Game Bar"` 且不改任何分组 `[M]`。 |
| **`AMX-04`** | **`MX-03a..b`** + 跨栈撤销重连<br/>旧默认兼容与孤儿分组回退重绑 | 1. 同场放置旧默认无 `output_group` 音源 A 与指向不存在 ID 的孤儿音源 B，验证 `MX-03a/b`；<br/>2. 对音源 B 点击 `Btn_AudioRelinkGroup` 重绑 `Weapons` 后按场景 `Ctrl+Z`；<br/>3. 在 `Audio Mixer` 删除 `Weapons` 观察音源展示，再按混音面板 `Ctrl+Z`。 | 1. 音源 A 走 `Sfx`、孤儿音源 B 显示琥珀 `⚠ Missing → Fallback: Master`（静音 `Sfx` 时 B 仍输出 `+0.25`，仅记 1 条去重 `WARN`，保留原 ID）；<br/>2. 重绑与场景 `Ctrl+Z` 单步可逆；<br/>3. 面板删除 `Weapons` 后引用音源即刻显琥珀回退，面板 `1` 次 `Ctrl+Z` 恢复 `Weapons` 同帧自动重连消警！ |
| **`AMX-05`** | **试听控制归属边界**（Edit `preview_slot` vs Play `VoicePool`） | 1. 编辑态在 `AudioSource` 点 `[▶ Audition]`，随后在 `Audio Mixer` 点 `CombatFocus [▶ Go]` 试听过渡并开关 `[S]`；<br/>2. 点击顶栏 `Play` -> `Pause` -> `Step` -> `Stop`。 | 1. 编辑态试听走唯一 `preview_slot`，点击 `[▶ Go]` 试听过渡及开关 `Solo` 产生 **`0` 笔撤销记录、`scene_dirty == false`、`mixer_dirty == false`**；<br/>2. 进 `Play` 立即清 `preview_slot` 并亮 `LIVE PLAY MIXER`；`Pause` 冻结游标与过渡样本，`Step` 精确推进 `+800` 帧。 |
| **`AMX-06`** | **`MX-04` & `MX-08`**<br/>快照编辑、完整平滑过渡与 `0.0 s` 首样本瞬切 | 1. 新建／编辑快照覆盖项并测 `[↺]` 清除单组覆盖；<br/>2. 触发 `Default -> CombatFocus (0.10 s)`（`MX-04`）；<br/>3. 触发 `0.0 s` 瞬切与同帧连调三次仲裁（`MX-08`）。 | `MX-04` 期间各条带 `::LiveBar` 平滑移向 `::Thumb`，在 `n = 0, 1200, 2400, 3600, 4800` 左声道精确为 `0.25 -> 0.3125 -> 0.375 -> 0.4375 -> 0.50`；`MX-08` 在样本偏移 `0` 处立即达标且同帧 Last-Write-Wins（非法快照名返回错误且零扰动在途过渡）。 |
| **`AMX-07`** | **`MX-05`**<br/>快照过渡半途打断 $C^0$ 无缝重插值与手动推子解绑 | 1. `Default -> CombatFocus (0.10 s)` 推进至 `50%`（`n = 2400`）时打断切往 `PauseMenu (0.10 s)`；<br/>2. 另测过渡中途手动拖动 `Music` 单组推子。 | 1. 打断瞬间 `::LiveBar` 锁定在 `50%` 瞬态值 `(0.75, 0.525)` 起跳（绝不跳回 `Default` 或瞬移 `CombatFocus`），全区间相邻样本最大跳变 `<= 1.5e-4`，`n = 7200` 精确抵达 `(0.0, +0.10)`；<br/>2. 手动拖动 `Music` 仅解绑 `Music` 一组，其余组继续完成原快照过渡。 |
| **`AMX-08`** | **`MX-06`** + 运行期分组热迁移<br/>长流式 OGG 衰减与 `5 ms` 换轨 | `Music` 播放 `6.0 s` `bgm_pad_48k.ogg` 切 `CombatFocus`；并在播放途中将音源从 `Music` 热改绑至 `Weapons`。 | `W1` (`0.2000`) 与 `W2` (`0.0625`) 实测衰减比落在 `0.3125 ± 0.010`，`cached_bytes == 0`、`underrun == 0`；在播换轨 `5 ms` 交叉淡化游标连续、`played_count` 不误增。 |
| **`AMX-09`** | **`MX-07`**<br/>无声卡双端逐样本一致、`Play/Stop` 还原与文件锁释放 | 1. 对比 `me-editor --nographics` 与打包后 `me-player --headless-audio-capture` 的 `12` 步（`9600` 帧）波形；<br/>2. Editor `Play -> 切快照改静音 -> Stop` 后立即以独占写打开流文件。 | 双端 `9600` 帧立体声样本最大绝对差 `<= 1.0e-6`；`Stop` 后推子／静音／脏标 `100%` 还原 `PlayModeMixerBackup`，流文件立即写打开成功（零句柄泄漏）。 |
| **`AMX-10`** | L2 坏档／环路写锁、L3 高版封锁与 `me-cli build` 门禁 | 分别构造语法损坏／含环路的 `AudioMixer.ron` 与 `schema_version: 99` 文件打开编辑器并运行 `me-cli build`。 | 编辑器不崩溃，置顶显示 `MixerBlockedBanner` 并**灰锁 `Save Mixer`**（原文件零覆写）；`me-cli build` 以退出码 `3` 精确阻断非法混音包发布。 |
| **`AMX-11`** | **`200 px` 极限窄栏**与纯键盘操作 | 将停靠 `Audio Mixer` 与 `Inspector` 均收窄至 **`w = 200.0 px`**，遍历展开全部控件并用 `Tab / Space / Arrow` 操作。 | `184.0 px` 净宽下快照下拉 + `[▶]`、双子行推子与 `Fold_Audio` 拾取钮全部 `rect.right <= parent.right`、两两零重叠、中心 `100%` 命中；全部 `<= 4 px` 细条 `corner_radius == 0.0`，装饰节点全含 `"::"`。 |
| **`AMX-12`** | 原生桌面会话人工复验边界（`AMX-DESK-01`） | 真实物理声卡下试听快照交叉淡化听感、拖拽停靠面板缩放至 `200 px` 及热插拔 USB／蓝牙耳机无缝切换。 | 在 [docs/testing-batches.md](../testing-batches.md) 中如实区分无头离屏已验证项（`AMX-01 ~ AMX-11`）与原生桌面会话复验项（`AMX-DESK-01`）。 |
