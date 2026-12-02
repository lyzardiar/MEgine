# 音频资源预览、`AudioImporter` 与 `AudioSource` Inspector 交互视觉规范

- **任务编号**：`task_726eb7bf`（前置界面 UE 设计与实现后界面走查基准）
- **权威系统规格**：[audio-streaming.md](audio-streaming.md)（`task_a5dfd3bd`，提交 `40f2be2`，Phase 2C WAV／OGG 流式音频与场景播放规格）
- **归档指向纠偏声明**：前置任务 `task_a5dfd3bd` 的唯一正式系统规格路径为 [docs/designs/audio-streaming.md](audio-streaming.md)（提交 `40f2be2`），纠正看板早期自动提取误指向的 `docs/designs/sprite-atlas-pixel-perfect.md`。场景归档版本演进严格遵循 [audio-streaming.md](audio-streaming.md) §4.1.3 动态升版规则（规格落盘时基线为 `MSCENE12`，当前主线已演进至 `SCENE_SCHEMA_VERSION = 16` / `MSCENE16`；实现合入时读取当时主线最新 `N`，将 `v{N}` 冻结至 `crates/me-scene/src/format/legacy/v{N}.rs` 并递增至 `N + 1`）。
- **关联界面基线**：[unity-editor-alignment.md](unity-editor-alignment.md) · [project-scene-list.md](project-scene-list.md) · [script-component-lifecycle-ue.md](script-component-lifecycle-ue.md) · [particles-2d-ue.md](particles-2d-ue.md)
- **源码衔接锚点**：[asset_db.rs](../../crates/me-editor/src/asset_db.rs) · [panels.rs](../../crates/me-editor/src/panels.rs) · [project_panel.rs](../../crates/me-editor/src/project_panel.rs) · [inspector_panel.rs](../../crates/me-editor/src/inspector_panel.rs) · [inspector_components.rs](../../crates/me-editor/src/inspector_components.rs) · [inspector_actions.rs](../../crates/me-editor/src/inspector_actions.rs) · [menus.rs](../../crates/me-editor/src/menus.rs) · [context_menus.rs](../../crates/me-editor/src/context_menus.rs) · [scene_ops.rs](../../crates/me-editor/src/scene_ops.rs) · [viewport_tabs.rs](../../crates/me-editor/src/viewport_tabs.rs) · [profiler_panel.rs](../../crates/me-editor/src/profiler_panel.rs) · [theme_ext.rs](../../crates/me-editor/src/theme_ext.rs) · [icons.rs](../../crates/me-ui/src/icons.rs)

---

## 1. 设计目标、模块拆分、自绘铁律与全局入口

### 1.1 核心体验目标与单文件门禁拆分

本规范基于 [audio-streaming.md](audio-streaming.md) 定义的 WAV／OGG 准入契约、三态驻留（`DecompressOnLoad | CompressedInMemory | Streaming`）、单流 `<= 512 KiB` 分块流式管线、`Master -> { Music, Sfx, Ui }` 四总线混音树及双端会话状态机，统一以下六个层面的视觉与交互口径：

1. **文件过滤修正与创建／挂载入口闭环**：清除编辑器遗留的 `.mp3` 误过滤，补齐 Project 收藏夹与类型筛选、场景创建菜单、组件挂载防重及 Project 资产拖放创建／绑定单事务流。
2. **Project `AudioImporter` 与独占试听器**：提供 `.meta` 三项导入配置（`Load Type`、`Force To Mono`、`Preload Audio Data`）的草稿编辑、`Apply / Revert`、离开未保存提示、`O(1)` 烘焙头信息摘要与包络波形拖拽试听。
3. **`AudioSource` 与 `AudioListener` 完整检视器**：覆盖三通道音频引用（`None`、内置 `chime / beep`、项目 `AssetGuid` 资产）、输出总线、唤醒播放、无缝循环与自定义帧区间、优先级、音量／音高、3D 距离衰减及多听者冲突定位。
4. **试听态与运行态控制权严格隔离**：明确区分编辑态 `Preview Slot`（单槽独占、零脏标、零撤销记录）与运行态 `Play Mode`（快照保护、多路并发语音池、主工具栏 `Play / Pause / Step / Stop` 统管、非破坏 `GameMuteBtn` 门控）。
5. **三级无设备容错、坏文件拦截与运行错误恢复**：对 13 类 `AudioImportError`、缺失资产、中途流损坏、语音池满额及无声卡／热拔出 `MockBackend` 回退给出精确诊断文案与一键恢复动作。
6. **`200 px` 极窄栏自适应与双端可量化走查**：沿用 `inspector_w < 260.0 px` 响应式换行规则，确保 `1600×900`、`1024×720`、`880×640` 及 `200 px` 宽 Inspector 无重叠、无裁切。

鉴于当前 `asset_import.rs`（`970` 行）、`asset_db.rs`（`665` 行）、`panels.rs`（`620` 行）、`project_panel.rs`（`582` 行）、`inspector_actions.rs`（`539` 行）与 `menus.rs`（`531` 行）已接近或超过 [check-arch.py](../../scripts/check-arch.py) 的 `600` 行软上限，编辑器新增逻辑必须拆入以下独立子模块：

| 模块路径 | 行数上限 | 核心职责边界 |
| --- | --- | --- |
| `crates/me-editor/src/audio_importer_ui.rs` | `<= 380` 行 | 构建 Project `.wav`/`.ogg` 资产的 `AudioImporter` 面板、非法音频只读拦截卡、`AudioClipHeader` 摘要行、64 柱峰值包络条与底部独占试听栏。 |
| `crates/me-editor/src/audio_importer_actions.rs` | `<= 280` 行 | 维护 `AudioImportDraft` 本地检查点（`Ctrl+Z / Ctrl+Y`）、未保存切换确认条、`.meta` 原子写入与重烘焙触发、试听 `preview_slot` 播控与同步解锁。 |
| `crates/me-editor/src/inspector_audio.rs` | `<= 420` 行 | 构建 `Fold_Audio`（`AudioSource`）、`Fold_AudioLst`（`AudioListener` 仲裁态）、`Fold_AudioMixer`（四总线推子与静音门控）及 `< 260 px` 窄栏堆叠布局。 |
| `crates/me-editor/src/inspector_audio_actions.rs` | `<= 340` 行 | 处理音频组件创建／挂载／重置／复制／粘贴／移除单笔 `TransactionBatch`、滑条拖拽合并（`AudioSliderDragSession`）、分页剪辑拾取与拖放绑定。 |
| `crates/me-editor/src/headless_audio_ue.rs` | `<= 460` 行 | 承载 `--nographics --verify-audio-streaming-editor <dir>` 下的导入校验、独占试听、控件几何边界、单事务撤销、`Play/Pause/Step/Stop` 与同帧文件解锁断言。 |

### 1.2 自绘 UI、图标令牌与视口纯净三条铁律

1. **装饰子节点强制含 `"::"` 冒泡后缀**：凡位于可点击按钮、拾取框、波形拖拽槽或折叠横幅内部的图标、文本与填充块，节点 ID 必须包含 `"::"`（例如 `"AudioClipPickBtn::lbl"`、`"AudioAssetWaveBar::fill"`、`"AudioAssetPreviewPlayBtn::ic"`），确保 `me_ui` 命中检测正确冒泡至父交互控件。
2. **细几何体显式声明 `corner_radius: 0.0`**：凡宽度或高度 `<= 4.0 px` 的几何节点——包括 `1.0 px` 分隔线、波形柱（宽 `2..3 px`）、`2.0 px` 播放游标线（`"AudioAssetWaveBar::head"` / `"AudioRuntimeSeek::head"`）、`2.0 px` 循环起止标尺线以及 `3.0 px` 时间轴／电平填充条——必须显式设置 `corner_radius: 0.0`（或对 `3.0 px` 进度槽设 `corner_radius: 1.5`），严禁继承 `UiStyle::default().corner_radius = 6.0` 导致 `SDF_UI_WGSL` 在低进度窄段裁空片元。
3. **仅使用已嵌入 Lucide 图标常量且严守 `Game` 视口纯净**：
   - 所有图标严格取自 [icons.rs](../../crates/me-ui/src/icons.rs) 现存常量：`ic::MUSIC`（音频资产／`AudioSource`）、`ic::BELL`（`AudioListener`／静音门控）、`ic::PLAY`、`ic::PAUSE`、`ic::SQUARE`（停止）、`ic::ROTATE_CW`（重播／循环开关）、`ic::REFRESH_CW`（重导入／重试设备）、`ic::LOCATE_FIXED`（定位资产）、`ic::ACTIVITY`（混音电平／性能）、`ic::CIRCLE_X`（错误）、`ic::TRIANGLE_ALERT`（警告）、`ic::CHECK`（就绪）、`ic::X`（清除）；音频主强调色统一采用 `pk::IC_AUDIO`（`#F5A524`）。
   - `Scene` 视口的 3D 最小／最大衰减线框球与听者朝向图标仅在 `Scene` 叠层（`state.show_gizmos`）绘制，严禁写入 `Game` 视口（`view_id = 2`）默认离屏渲染目标，保证 Editor `Game` 视口与独立 `me-player`（`view_id = 1`）画面逐像素一致。

### 1.3 全局入口矩阵、后缀修正与拖放契约

1. **Project 面板后缀过滤修正与收藏夹补齐**：
   - [asset_db.rs](../../crates/me-editor/src/asset_db.rs) 中 `AssetTypeFilter::Audio` 由 `"wav" | "ogg" | "mp3"` 修正为仅匹配 ASCII 大小写不敏感的 `"wav" | "ogg"`；同步新增 `AssetFavorite::AllAudio` 并在 [project_panel.rs](../../crates/me-editor/src/project_panel.rs) 左侧收藏栏注册 `("Fav_Audio", "All Audio", AssetFavorite::AllAudio)`。
   - [panels.rs](../../crates/me-editor/src/panels.rs) 中 `asset_icon` 将 `"wav" | "ogg"` 映射为 `(ic::MUSIC, pk::IC_AUDIO)`；移除 `"mp3"` 分支，使目录中遗留的 `.mp3`、`.flac`、`.m4a`、`.aac`、`.opus` 退回通用文件图标 `(ic::FILE, pk::MUTED)`，且不出现在音频拾取菜单中。
   - [inspector_panel.rs](../../crates/me-editor/src/inspector_panel.rs) 在未锁定 Inspector 且焦点位于 `Project | Assets` 时：若选中文件后缀为 `.wav | .ogg`，路由至 `audio_importer_ui::build`；若后缀属于非受支持常见音频扩展名（`mp3 | flac | m4a | aac | opus | wma | aiff | caf`），路由至只读拒绝说明卡（见 §4.2），严禁在磁盘生成 `.meta` 或 `.mcook`。

2. **场景对象创建、组件挂载与拖放操作全表**：

| 入口位置 | 菜单文案 / 交互动作 | 固定 Action ID | 启用守卫与单笔撤销契约（`TransactionLog`） |
| --- | --- | --- | --- |
| `GameObject > Audio > Audio Source` 及 Hierarchy 右键 `Audio > Audio Source` | `Audio Source`（`ic::MUSIC`, `pk::IC_AUDIO`） | `CreateAudioBtn` | 非 Play 态可用。必须在**同一笔** `"Create Audio Source"` `TransactionBatch` 内原子执行实体生成、可选父级挂载与默认作者态 `AudioSource` 插入（`clip = None`, `bus = Sfx`, `volume = 1.0`, `pitch = 1.0`, `looping = false`, `loop_region = None`, `priority = 128`, `play_on_awake = true`, `spatial = true`, `min_distance = 1.0`, `max_distance = 40.0`），修正旧实现将组件插入漏在事务外的缺陷；按 `1` 次 `Ctrl+Z` 完整移除新实体。 |
| `GameObject > Audio > Audio Listener` 及 Hierarchy 右键 `Audio > Audio Listener` | `Audio Listener`（`ic::BELL`, `pk::IC_AUDIO`） | `CreateAudioListenerBtn` | 非 Play 态可用。单笔 `"Create Audio Listener"` `TransactionBatch` 原子创建实体并挂载 `AudioListener`；若场景已有活动 `AudioListener`，创建后立即在 Inspector 显示多听者仲裁提示（不阻断创建）。 |
| `Component > Audio` 与 Inspector `Add Component > Audio` | `Audio Source`<br/>`Audio Listener` | `AddComp_AudioSrc`<br/>`AddComp_AudioLst` | • 无选中实体时置灰并显示 `"Select a GameObject first"`。<br/>• 选中实体已挂载同类组件时置灰并显示右侧提示 `"Already added"`（单实体限挂 `1` 个 `AudioSource` 与 `1` 个 `AudioListener`）。<br/>• 点击提交单笔 `"Add Audio Source"` 或 `"Add Audio Listener"` 事务，`1` 次 `Ctrl+Z` 撤销。 |
| Project 拖放合法 `.wav` / `.ogg` 资产 | 1) 拖入 `AudioClipPickBtn`<br/>2) 拖入 Hierarchy 已有实体行<br/>3) 拖入 Hierarchy 空白区或 Scene 视口 | `DropAudioAsset` | • 拖悬停期校验资产可读且无 `AudioImportError`：合法资产显示 `pk::OK` 绿描边，非法／坏文件显示 `pk::ERR` 红描边并禁放。<br/>• (1) 单事务替换 `AudioSource.clip = Asset { guid, path }`；(2) 若目标实体无 `AudioSource` 则单事务挂载并绑定 `clip`，否则单事务替换 `clip`；(3) 单事务新建以文件词干命名的实体并挂载已绑定该 `clip`、`play_on_awake = true` 的 `AudioSource`。 |

---

## 2. Project 音频资产 `AudioImporter` 与独占试听面板

### 2.1 宽栏与 `200 px` 极窄栏布局线框

```text
[常规宽栏 iw >= 260 px · 选中 bgm_horizon_stream.ogg]
[♪] bgm_horizon_stream.ogg                                  [Show in Explorer]
    assets/audio-streaming-mvp/audio/bgm_horizon_stream.ogg
    GUID: 8f4c...2a91                                        [Mock 48kHz / Ready]
--------------------------------------------------------------------------------
v Audio Importer (.meta)
  Load Type             [Streaming                       v]  <-- AudioImportLoadTypePickBtn
  [ ] Force To Mono                                          <-- AudioImportForceMonoToggle
  [x] Preload Audio Data (Header-only · 0 B sample RAM)      <-- AudioImportPreloadToggle (置灰说明)
                                         [Revert]  [Apply]   <-- AudioImportRevertBtn / ApplyBtn
--------------------------------------------------------------------------------
v Imported Clip Summary (MECOOK02 Header)
  Format & Codec        Ogg Vorbis I · 48,000 Hz -> 48k Mix
  Channels              Stereo (2 ch)
  Duration & Frames     01:04.000 (3,072,000 frames)
  Peak Level            -3.01 dBFS (Linear 0.7071)
  Memory Budget         0 B Static Cache · <= 512 KiB Active Stream Slot
--------------------------------------------------------------------------------
v Asset Audition (Exclusive Preview Slot · Non-Dirty)
  [▶ Play] [■ Stop] [↻ Loop: Off]          00:10.000 / 01:04.000 (F480,000)
  +------------------------------------------------------------------------+
  | ..||l||l|||l||l|||||l||l|┃||l|||l||l||||l||l|||l||l||||l||l|||l||l||.. |  <-- 64 柱包络 + 2px 游标
  +------------------------------------------------------------------------+

[极窄栏 200 px <= iw < 260 px · 零裁切纵向堆叠态]
[♪] bgm_horizon_stream…   [📂]
    GUID: 8f4c…2a91
------------------------------
v Audio Importer (.meta)
  Load Type
  [Streaming               v]
  [ ] Force To Mono
  [x] Preload (Header 0 B)
  [Revert]           [Apply]
------------------------------
v Clip Summary
  Ogg Vorbis I · 48 kHz · 2ch
  Duration   01:04.000 (3.07M)
  Peak       -3.01 dBFS
  Budget     <= 512 KiB Stream
------------------------------
v Audition (Preview Slot)
  [▶] [■] [↻]   00:10.0 / 01:04
  +--------------------------+
  | .||l||l|┃|l||l|||l||l|.. |
  +--------------------------+
```

### 2.2 导入字段、`.meta` 侧车同步与未保存保护规则

| 控件区域 / 标签 | 固定 Widget ID | 默认值与行为契约 |
| --- | --- | --- |
| 资产页眉与定位 | `AudioAssetHdr`、`AssetRevealBtn` | 显示 `ic::MUSIC`（`pk::IC_AUDIO`）、文件名（窄栏省略号截断，悬停提示完整相对路径与字节大小）、`GUID`（`FontKind::Mono` `11 px`，来自配对 `.meta`）及 `Show in Explorer`（窄栏缩为 `24×24 px` `ic::FOLDER_OPEN` 图标按钮）。 |
| `Load Type` | `AudioImportLoadTypePickBtn` | 下拉枚举 `Decompress On Load`、`Compressed In Memory`、`Streaming`。首次发现无 `.meta` 合法源文件时按 `total_frames * 8 <= 1_048_576 \|\| total_frames <= 5 * sample_rate_hz` 自动初始化，既有 `.meta` 严禁自动覆写。切换选项立即在下方 `Memory Budget` 预览行实时换算目标驻留估算值（未点 `Apply` 前标注 `"(Draft)"`）。 |
| `Force To Mono` | `AudioImportForceMonoToggle` | 默认 `false`。勾选后输出有效声道变为 `Mono (1 ch)`，双声道源按 $0.5 \times (L + R)$ 等权混缩；`Channels` 摘要预览显示 `"Mono (1 ch · Forced from Stereo)"`。 |
| `Preload Audio Data` | `AudioImportPreloadToggle` | 默认 `true`。当草稿 `Load Type == Streaming` 时，复选框置为只读半透明态并在同行／次行显示灰字提示 `"Header-only (0 B sample RAM)"`（内部保留原布尔值不丢失，切回前两种模式时恢复可编辑）。 |
| `Revert` / `Apply` | `AudioImportRevertBtn`<br/>`AudioImportApplyBtn` | • 草稿与磁盘已保存 `.meta` 完全一致时两按钮均禁用置灰；一旦修改任一字段，`Revert`（`pk::TEXT`）与 `Apply`（`pk::PINK` 主强调）立即激活。<br/>• 焦点位于 `AudioImporter` 时，`Ctrl+Z / Ctrl+Y` 在 `AudioImportDraft` 本地检查点栈内撤销／重做草稿修改，**绝不污染场景 `TransactionLog` 或置位 `state.scene_dirty`**。<br/>• 点击 `Apply`：(1) 若当前 `preview_slot` 正在试听本资产，主线程同栈调用 `stop_preview_voice()` 立即释放 `StreamFileGuard` 文件句柄；(2) 校验源文件身份未损坏后原子写入 `<asset>.meta`（保留原 `guid`）；(3) 按 27 字节 `CookKey` 触发 `cook_audio` 更新 `.mcook` 头与包络摘要，并刷新已加载缓存键。 |
| 未应用草稿切走保护 | `AudioImportDirtyBar`（`AudioImportDirtyApplyBtn` / `DiscardBtn` / `StayBtn`） | 当 `AudioImportDraft` 存在未应用修改且用户点击切换其他 Project 资产、切换场景或进入全局 `Play` 时，在面板顶部弹出非模态内联确认条 `"Unapplied Audio Import settings for '<name>'"`，提供 `[Apply]`、`[Discard]`、`[Stay]` 三选一，对齐 `SpriteImporter` 交互口径。 |

### 2.3 独占试听槽（`preview_slot`）与包络时间轴契约

1. **全局唯一 `preview_slot` 互斥规则**：
   - 编辑器在 `AudioSessionMode::Edit` 下仅维护 **1 个** 独占试听槽 `preview_slot`（由 Project `AudioImporter` 试听栏与 Inspector `AudioSource` 编辑态试听栏共享）。
   - 在任一入口点击 `Play` 时，若 `preview_slot` 已持有旧语音（无论是另一资产还是同一资产），先执行 `5 ms` 微淡出或同栈 `stop` 释放旧句柄与文件锁，再从帧 `0`（或当前冻结游标）起播新剪辑。
2. **试听播控与波形拖拽**：
   - `AudioAssetPreviewPlayPauseBtn`：`Stopped` 态显示 `ic::PLAY` `"Play"`（点击从帧 `0` 起播）；`Playing` 态显示 `ic::PAUSE` `"Pause"`（点击 `5 ms` 暂停并冻结 `cursor`，流式读取立即归零）；`Paused` 态显示 `ic::PLAY` `"Resume"`（从冻结 `cursor` 精确续播）。
   - `AudioAssetPreviewStopBtn`（`ic::SQUARE`）：立即停止试听、游标归零并**在主线程当前栈帧同步 `CloseHandle`**。
   - `AudioAssetPreviewLoopToggle`（`ic::ROTATE_CW`）：纯会话级试听循环开关（默认 `false`，选中高亮 `pk::PINK`），**严禁写回 `.meta`**。
   - `AudioAssetWaveBar`：读取烘焙摘要生成的 64 桶归一化峰值柱（`height: 48 px`，底色 `pk::ZEBRA`，已播段柱色 `pk::IC_AUDIO`，未播段柱色 `pk::DIM`，每柱显式 `corner_radius: 0.0`），叠加 `2.0 px` 宽 `pk::PINK` 游标竖线 `"AudioAssetWaveBar::head"`（`corner_radius: 0.0`）。鼠标点按或水平拖拽按归一化横坐标映射 `target_frame = round(u * total_frames)` 调用幂等 `seek(target_frame)`；拖拽中途按 `Esc` 恢复拖拽前帧位。
3. **试听总线与静音关系**：
   - Project 资产试听默认走 `Master` 直通（增益 `1.0`，不受 `GameMuteBtn` 的 `editor_mute_gate` 门控压制，确保用户在静音 Game 场景 BGM 时仍可在 Project 正常选片试听；若系统处于 `MockBackend` 无设备态，游标与电平条照常按 `48_000 Hz` 推进并显示 `"Mock 48kHz"` 提示）。

---

## 3. `AudioSource`／`AudioListener` Inspector、四总线混音与控制权归属

### 3.1 `Fold_Audio`（`AudioSource`）宽栏与 `200 px` 极窄栏布局

```text
[常规宽栏 iw >= 260 px · 编辑态 Edit Mode]
v [♪] Audio Source                                                       [⋮]
  Audio Clip            [♪ sfx_pulse_loop.wav          v] [⌖] [✕]  <-- AudioClipPickBtn + Ping + Clear
  Output Bus            [Sfx (Default)                  v]          <-- AudioBusPickBtn
  [x] Play On Awake                                                 <-- AudioPlayOnAwakeToggle
  [x] Loop              [ ] Custom Loop Region                      <-- AudioLoopToggle + CustomToggle
      Loop Start / End  [       0]  to  [   24000] frames           <-- (勾选 Custom 时展开)
  Priority              [=========●=========] [ 128] (Standard)     <-- Slider_AudioPriority + Edit
  Volume                [=========●=========] [1.00] ( 0.0 dB)      <-- Slider_AudioVol + Edit
  Pitch                 [====●==============] [1.00]                <-- Slider_AudioPitch + Edit
  [x] 3D Spatial                                                    <-- AudioSpatialToggle
      Min / Max Dist    Min [  1.00]   Max [ 40.00] u               <-- AudioEdit_MinDist / MaxDist
      Spatial Readout   Dist 6.50 u · Gain 0.86 · Pan -0.32 (L)     <-- AudioSpatialReadout
  -------------------------------------------------------------------------
  Edit Audition (Preview Slot · Non-Dirty)      [ ] Spatialize      <-- AudioSrcPreviewSpatialToggle
  [▶ Audition] [■ Stop]   [======●-------------]  00:00.125 / 00:00.500
  -------------------------------------------------------------------------
  > [〰] Audio Mixer (4 Buses · Master 1.00 · Game Unmuted)         <-- Fold_AudioMixer (可展开)

[运行态 Play Mode 切换后的底部控制区替换]
  -------------------------------------------------------------------------
  ● Live Runtime Voice (#3 · Playing · DecompressOnLoad 187.5 KiB)
  [↻ Restart] [⏸ Pause] [■ Stop]                  Loop #3 · Underrun 0
  [=======●----------------------------]  00:00.100 / 00:00.500 (F4,800)

[极窄栏 200 px <= iw < 260 px · 关键组合行纵向拆行]
v [♪] Audio Source                     [⋮]
  Audio Clip                     [⌖] [✕]
  [♪ sfx_pulse_loop.wav               v]
  Output Bus
  [Sfx (Default)                      v]
  [x] Play On Awake
  [x] Loop   [x] Custom Region
  Loop Start (f)               [       0]
  Loop End (f)                 [   24000]
  Priority                         [ 128]
  [=========●=========]
  Volume                           [1.00]
  [=========●=========]
  Pitch                            [1.00]
  [====●==============]
  [x] 3D Spatial
  Min Distance (u)                 [1.00]
  Max Distance (u)                [40.00]
  Dist 6.5u · Gain 0.86 · Pan -0.32
  ---------------------------------------
  Audition (Non-Dirty)     [ ] 3D
  [▶] [■]          00:00.12 / 00:00.50
  [======●-------------------]
```

### 3.2 `AudioSource` 作者态字段、校验边界与单事务契约全表

所有作者字段均序列化至 `SerializedAudioSource`（严禁混入 `play_requested`、游标或句柄 ID）。在编辑态下，每一次离散点击或滑条松手均提交 **1 笔** `TransactionBatch`（`SceneOp::SetAudioSource`）并置位 `state.scene_dirty = true`；滑条拖拽期间通过 `AudioSliderDragSession` 实时更新组件预览，松开鼠标左键合并为单笔事务，拖拽途中按 `Esc` 立即还原起始值且零事务入栈。

| 字段标签 | 固定 Widget ID | 类型与作者默认值 | 输入校验、钳制与视觉反馈规则 |
| --- | --- | --- | --- |
| `Audio Clip` | `AudioClipPickBtn`<br/>`AudioClipPingBtn`<br/>`AudioClipClearBtn` | `AudioClipRef`<br/>默认 `None` | • 点击 `AudioClipPickBtn` 弹出 `OpenMenu::AudioClipPick`：首项 `AudioClip_None`（`(None)`），次段内置合成音 `AudioClip_BuiltIn_chime`（`chime · 523.25 Hz · 0.25 s`）与 `AudioClip_BuiltIn_beep`（`beep · 440.0 Hz · 0.15 s`），分隔线后按相对路径升序列出项目内全部合法 `.wav`/`.ogg` 资产（每页 `16` 项，支持顶部搜索框 `AudioClipSearchInput` 与 `AudioClipPagePrevBtn / NextBtn` 翻页）。<br/>• `AudioClipPingBtn`（`24×24 px`, `ic::LOCATE_FIXED`）：仅当 `clip == Asset { .. }` 时可用，点击展开并高亮 Project 对应资产（资产缺失时定位最近存在父目录）。<br/>• `AudioClipClearBtn`（`24×24 px`, `ic::X`）：非 `None` 时可用，单事务清空为 `AudioClipRef::None`。 |
| `Output Bus` | `AudioBusPickBtn` | `AudioBus`<br/>默认 `Sfx` | 下拉四项：`Sfx (Default)`、`Music`、`Ui`、`Master`（反序列化兼容旧别名 `"Bgm" -> Music`）。若所选总线当前被静音或 `Master` 被静音，右侧附加琥珀提示 `"· Bus Muted"`。 |
| `Play On Awake` | `AudioPlayOnAwakeToggle` | `bool`<br/>场景创建默认 `true` | 控制进入 `Play` 首帧或 `me-player` 场景激活首帧是否自动起播（代码侧 `me_audio::AudioSource::default()` 保持 `false` 以零改动兼容 `me-cli bench`）。`Edit` 态下绝不自动触发。 |
| `Loop` & `Loop Region` | `AudioLoopToggle`<br/>`AudioLoopRegionCustomToggle`<br/>`AudioEdit_LoopStart`<br/>`AudioEdit_LoopEnd` | `looping: false`<br/>`loop_region: None` | • 勾选 `Loop` 后显示 `Custom Loop Region` 复选框；未勾选时 `loop_region = None`（全片 `[0, total_frames)` 无缝回绕）。<br/>• 勾选 `Custom Loop Region` 后展开 `Start / End` 无符号整数帧输入框（初始化为 `[0, total_frames]`）。若输入 `start >= end` 或已绑定剪辑满足 `start >= min(end, total_frames)`，字段描琥珀框并在下方显示非阻塞告警 `"⚠ Loop Start >= End; runtime normalizes to full clip [0, N)"`，严格对齐系统规格 §3.3 零跨度死循环防护。 |
| `Priority` | `Slider_AudioPriority`<br/>`AudioEdit_Priority` | `u8` `[0, 255]`<br/>默认 `128` | 整数滑条与数值框，`0` 最高优（关键过场／主 BGM），`128` 标准，`255` 最低优（环境碎音）；超界有限整数钳制至 `0..=255`。右侧显示档位简注（`0: Highest`、`1..=64: High`、`65..=191: Standard`、`192..=255: Low`）。 |
| `Volume` | `Slider_AudioVol`<br/>`AudioEdit_Volume` | `f32` `[0.0, 2.0]`<br/>默认 `1.00` | 滑轨覆盖线性增益 `[0.0, 2.0]`（`1.00 = 0.0 dB`，`2.00 = +6.02 dB`，`0.00 = -∞ / -80 dB`），右侧副标签实时换算 dB。键入有限超界值提交时钳制至 `[0.0, 2.0]`；键入非数字草稿（如 `"abc"`）编辑期描红 `pk::ERR`，按 `Enter` 留焦提示，失焦回退原提交值且零脏标。 |
| `Pitch` | `Slider_AudioPitch`<br/>`AudioEdit_Pitch` | `f32` `[0.05, 4.00]`<br/>默认 `1.00` | 滑轨常规区间 `[0.25, 3.00]`，精确数值框支持完整契约区间 `[0.05, 4.00]`；有限超界值提交钳制至 `[0.05, 4.00]`，非有限值按 `sanitize_pitch` 拒绝并回退 `1.00`。 |
| `3D Spatial` & `Min / Max Dist` | `AudioSpatialToggle`<br/>`AudioEdit_MinDist`<br/>`AudioEdit_MaxDist`<br/>`AudioSpatialReadout` | `spatial: true`<br/>`min: 1.00`<br/>`max: 40.00` | • 取消勾选 `3D Spatial` 时折叠距离行并显示单行说明 `"2D Non-Spatial · Gain 1.00 · Pan 0.00 (Center)"`。<br/>• 勾选时校验 `min_dist >= 0.01` 且 `max_dist >= min_dist + 0.01`；若键入 `max_dist <= min_dist`，提交时自动推高 `max_dist = min_dist + 0.01`（或将 `min_dist` 钳制）并显示 `1` 行温和提示，同时在下方 `AudioSpatialReadout` 实时列出相对当前生效 `AudioListener` 的距离、衰减系数与声像。 |

### 3.3 试听态与运行态的控制归属矩阵（核心边界契约）

```mermaid
flowchart LR
    subgraph EditMode["编辑态 (AudioSessionMode::Edit)"]
        E1["Project AudioImporter 试听栏"] -->|"抢占唯一槽"| P["独占 preview_slot (最多 1 路)<br/>零 scene_dirty · 零 Undo 记录"]
        E2["AudioSource Inspector 编辑试听栏"] -->|"抢占唯一槽"| P
    end
    subgraph PlayMode["运行态 (AudioSessionMode::Play / me-player)"]
        M1["顶栏 Play / Pause / Step / Stop"] -->|"会话级统管"| V["场景并发语音池 (32 路总池 / 8 路流池)<br/>快照备份 · Stage::PostUpdate 同步"]
        M2["AudioSource Inspector 运行态控制栏"] -->|"单实体幂等指令"| V
        M3["Game 工具栏 GameMuteBtn"] -->|"非破坏门控"| G["editor_mute_gate -> Master 有效增益"]
    end
    P -->|"点击顶栏 Play: 同栈 CloseHandle 清槽"| V
    V -->|"点击顶栏 Stop: 全停解锁 + 还原作者快照"| EditMode
```

| 维度 | 编辑态独占试听（`!state.is_playing`） | 运行态实时会话（`state.is_playing` 或 `me-player`） |
| --- | --- | --- |
| **底层通道归属** | 绑定编辑器唯一 `preview_slot`（最多 `1` 路活动语音），与 Project 资产试听互斥抢占。 | 绑定 `me-audio` 场景 `VoicePool`（最多 `32` 路并发语音、最多 `8` 路文件流），按实体句柄独立寻址。 |
| **Inspector 底部面板** | 渲染 `Edit Audition (Preview Slot · Non-Dirty)`：`AudioSrcPreviewPlayPauseBtn`、`AudioSrcPreviewStopBtn`、`AudioSrcPreviewScrub` 及默认不勾选的 `AudioSrcPreviewSpatialToggle`（默认按 2D 满增益试听以免远距音源无声，勾选后按当前听者位置预演 3D 衰减）。 | 渲染 `Live Runtime Voice`：`AudioRuntimePlayBtn`（`Play` / `Restart`）、`AudioRuntimePauseResumeBtn`、`AudioRuntimeStopBtn`、`AudioRuntimeSeekSlider` 及实时遥测（`VoiceId`、驻留模式、帧位置、`loop_count`、`underrun_count`）。 |
| **编辑字段实时性** | 修改 `Volume / Pitch / Loop / Spatial` 写入场景作者组件并记入 `TransactionLog`；若当前正在试听该组件，以 `10 ms` Tween 同步更新试听句柄。修改 `Audio Clip` 先同栈停止旧试听锁。 | 顶部常驻粉色提示条 `"Playing · Scene & Script edits revert on Stop"`；调整字段即时作用于当前运行语音（`Stage::PostUpdate` `10 ms` 平滑同步），点击顶栏 `Stop` 后由场景快照完整回滚至进入 `Play` 前的作者值。 |
| **与主工具栏 `Pause / Step` 协同** | 主工具栏处于未激活态；切换选中实体、切换场景、重导入资产或删除组件当帧立即销毁 `preview_slot` 并 `CloseHandle`。 | • 点击顶栏 `PauseBtn`：所有在播场景语音标记 `paused_by_editor_session = true` 并冻结游标，Inspector 运行态控制栏显示 `"Session Paused (Step #k)"`。<br/>• 点击顶栏 `StepBtn`：精确推进 `1 × fixed_dt`（`60 Hz` 下精确 `800` 帧），随后再次冻结。<br/>• 点击顶栏 `StopBtn`：主线程同栈 `stop_all_scene_voices` 释放全部文件锁，还原场景文档、`scene_dirty` 与撤销／重做栈。 |
| **脏标与撤销影响** | 纯试听播控（`Play / Pause / Stop / Scrub / Spatialize Preview`）**永远不置位 `scene_dirty`，不写 `TransactionLog`**。 | 运行期播控与参数微调均在 `Stop` 时随快照回滚，进入 `Play` 前为干净场景则 `Stop` 后 `scene_dirty == false` 且撤销栈深度零变化。 |

### 3.4 四总线混音抽屉（`Fold_AudioMixer`）与 `GameMuteBtn` 非破坏静音

1. **四总线拓扑与抽屉布局**：
   - 在 `Fold_Audio` 与 `Fold_AudioLst` 下方提供可折叠混音子段 `Fold_AudioMixer`（标题 `"Audio Mixer (4 Buses)"`，图标 `ic::ACTIVITY`，色 `pk::IC_AUDIO`；同时在 Profiler 选择 `ProfMod_Audio` 时于详情区展示同构总线表与缓存水位条）。
   - 固定展示四行：`Master`（主轨）及其下缩进 `12 px` 的三条子轨 `Music`、`Sfx`、`Ui`。每行包含：
     - 静音开关 `AudioBusMute_<Bus>`（`22×22 px` 图标按钮：未静音 `ic::BELL` `pk::TEXT`，静音 `ic::BELL` + 斜杠红底／`pk::ERR` 激活态 `"M"`）；
     - 线性增益滑条 `Slider_AudioBus_<Bus>` + `64 px` 数值框 `AudioEdit_BusGain_<Bus>`（范围 `[0.00, 2.00]`，默认 `1.00`，拖动以 `5 ms` Tween 实时作用于 Kira 对应轨）；
     - 活跃语音徽章 `"<k>v"`（`FontKind::Mono` `10.5 px`，`k > 0` 时高亮 `pk::OK`）。
2. **`Game` 工具栏 `GameMuteBtn` 非破坏门控与窄视口防隐身修正**：
   - 点击 `GameMuteBtn` 翻转 `state.game_mute_audio` 并每帧同步 `audio.set_editor_mute(state.game_mute_audio)`。
   - **非破坏表达**：当 `game_mute_audio == true` 时，`GameMuteBtn` 呈 `pk::PINK` 激活态，`Fold_AudioMixer` 的 `Master` 行右侧显示琥珀胶囊 `"Muted by Game Bar"`（`pk::WARN`），`ProfMod_Audio` 副标题显示 `"Editor Muted · <N> voices active"`；但四条总线的作者增益数值与独立 `AudioBusMute_*` 状态**保持原值不改写**，再次点击 `GameMuteBtn` 立即恢复原混音比例。
   - **窄 `Game` 工具栏修正（修复 `viewport_tabs.rs:329` 隐藏问题）**：当 `Game` 视口处于窄宽度（`200 px <= width < 360 px`）时，**严禁直接跳过隐藏 `GameMuteBtn`**，而是与 `GameStatsBtn`／`GameGizmosBtn` 一致退化为 `22×22 px` 紧凑图标按钮（`ic::BELL`，激活色 `pk::PINK`），彻底杜绝窄窗下场景被静音却无处可见、无处解除的交互死角。

### 3.5 `Fold_AudioLst`（`AudioListener`）展开检视与多听者冲突恢复

将 `inspector_components.rs` 中原本恒折叠的 `AudioListener` 升级为可展开状态组件（折叠键 `state.fold_audio_listener`，默认展开 `open = true`）：

| 场景听者拓扑状态 | `Fold_AudioLst` 内部状态条与可执行恢复动作 |
| --- | --- |
| 唯一活动 `AudioListener`（正常态） | 显示绿标 `ic::CHECK`（`pk::OK`）`"Active Spatial Listener"`，次行以 `FontKind::Mono` 展示实时世界坐标与右向量 `"Pos (x, y, z) · Right (rx, ry, rz)"`，并提供折叠入口跳转 `Fold_AudioMixer`。 |
| 当前实体未激活（`!SceneHierarchy::is_active(e)`） | 显示灰标 `ic::INFO`（`pk::MUTED`）`"Inactive (GameObject disabled in hierarchy)"`；若场景中无其他活动听者，补充说明 `"Runtime falls back to origin (0, 0, 0), Right +X"`。 |
| 存在 `> 1` 个活动 `AudioListener`（冲突仲裁态） | • 按 `(HierarchyOrder(e), record_id_or_bits(e))` 严格升序选出唯一优胜者，Console 按冲突集合去重打印 **1 次** `WARN`。<br/>• **优胜者 Inspector**：琥珀标 `ic::TRIANGLE_ALERT`（`pk::WARN`）`"Active Primary Listener (1 of K active · Duplicate listeners muted)"`，列出其余冲突实体名并提供 `[Select Next Duplicate]`（`AudioLstSelectConflictBtn`）。<br/>• **被遮蔽者 Inspector**：琥珀标 `ic::TRIANGLE_ALERT`（`pk::WARN`）`"Shadowed — '<WinnerName>' (#id) is active earlier in hierarchy"`，下方并排提供 `[Select Active Listener]`（`AudioLstSelectWinnerBtn`）与 `[Remove This Listener]`（`AudioLstRemoveSelfBtn`，单笔 `"Remove Audio Listener"` 撤销事务）。 |

---

## 4. 无设备容错、坏文件与运行错误恢复及窄栏键盘规范

### 4.1 三级无音频设备与热拔出确定性反馈

| 运行场景 | 底层后端切换（`me-audio`） | 编辑器／Player 可见反馈与恢复交互 |
| --- | --- | --- |
| `--nographics` / `--verify-*` / `--headless-capture` | 直接初始化 `48_000 Hz` `MockBackend`，零物理声卡探测 | 全程静默零告警弹窗、零非零退出码；无头每步同步泵送流式解码器并按双精度余数累加器 `mock_frame_carry` 精确推进（`60 Hz` 单步恒为 `800` 帧）。 |
| 桌面有窗口启动但无声卡或驱动初始化失败 | `AudioEngine::new_auto()` 打印 **1 次** `tracing::warn!` 并回退 `48_000 Hz` `MockBackend` | • **严禁弹出模态报错窗或中断启动**。<br/>• Console 记录 `1` 条去重 `WARN`；`AudioImporter` 页眉、`Fold_Audio` 试听栏与 `ProfMod_Audio` 右侧显示琥珀状态徽章 `"Mock 48kHz (No Device)"`。<br/>• 全部试听与运行态 `Play / Pause / Seek / Loop` 游标、帧计数与缓存指标正常推进；`Fold_AudioMixer` 提供 `[Retry Audio Device]`（`AudioRetryDeviceBtn`, `ic::REFRESH_CW`）供接入耳机／声卡后手动重连 `CpalBackend`。 |
| 运行途中物理声卡热拔出或后端流中断 | 下一帧 `Stage::PostUpdate` 自动无缝切至 `MockBackend`，继承原 `cursor` 与 `loop_count` | Console 记录 `1` 条去重 `WARN`（`"Audio output device lost; switched to 48 kHz MockBackend at current playback cursors"`），状态徽章切换为 `"Mock 48kHz (Device Lost)"`，正在播放的 BGM／音效逻辑游标零回跳、零崩溃，可随时点击 `AudioRetryDeviceBtn` 尝试重绑硬件输出。 |

### 4.2 13 类导入拒绝、缺失引用与运行期故障恢复全表

| 故障阶段与错误枚举 | 面板可见诊断样式与具体文案要素 | 磁盘／运行态保护红线与一键恢复动作 |
| --- | --- | --- |
| **非受支持扩展名**<br/>`UnsupportedExtension { ext }`（如 `.mp3`, `.flac`, `.aac`, `.opus`） | Project 选中该文件时，Inspector 渲染只读红框提示卡 `AudioUnsupportedBanner`（`ic::CIRCLE_X`, `pk::ERR`）：`"Unsupported audio format '.<ext>'. MEngine supports uncompressed PCM/Float '.wav' and single-stream Vorbis I '.ogg' only."` | **严禁生成 `.meta` 或 `.mcook`**；不渲染 `Apply` 与试听按钮，仅保留 `Show in Explorer` 方便外部转码为 `.wav`/`.ogg`。 |
| **容器伪装／编码／规格超界**<br/>`ContainerExtensionMismatch`、`Rf64Unsupported`、`UnsupportedWavEncoding`、`UnsupportedOggCodec`、`ChainedOrMultiplexedOgg`、`UnsupportedChannelCount`、`UnsupportedSampleRate` | `AudioImporter` 顶部渲染红色 `AudioImportErrorBanner`（`ic::CIRCLE_X`, `pk::ERR`），精确展示检测到的实际参数与合法范围（例如 `"Unsupported sample rate 192,000 Hz (expected 8,000..=96,000 Hz)"` 或 `"Chained Ogg streams (serial 0x... -> 0x...) are not supported"`）。 | • 新文件：**零 `.meta`、零 `.mcook` 残留**，`Apply` 与试听按钮禁用。<br/>• 已有合法 `.meta` 的资产被外部替换为超界文件：**保留既有 `.meta` 与 `AssetGuid` 绝不删除**；若存在上一代合法 `.mcook` 则标示 `"Last valid cook retained"`。<br/>• 提供 `[Reimport]`（`AudioImportReimportBtn`, `ic::REFRESH_CW`）与 `[Show in Explorer]`，外部修复文件后点击 `Reimport` 立即恢复。 |
| **截断、CRC 损坏、非有限样本或空音频**<br/>`TruncatedData`、`CorruptHeader`、`DecodeFailed`、`NonFiniteSample { frame_index }`、`EmptyAudio` | `AudioImportErrorBanner` 标红列出具体损坏位置（如 `"Non-finite sample (NaN/Inf) at frame 12,480"` 或 `"Corrupt Ogg page CRC checksum"`）。 | 同上：零半成品 `.mcook` 残留，同步释放文件句柄（零文件锁占用），外部覆盖正确音频后点 `[Reimport]` 一键清除红幅。 |
| **场景引用资产缺失**<br/>`AudioClipRef::Asset { guid, path }`（`ClipNotFound` / `AssetNotLoaded`） | `AudioClipPickBtn` 图标与描边变红（`ic::CIRCLE_X`, `pk::ERR`），文案显示 `"Missing Audio (<filename>)"`；下方展开 `AudioSourceDiagBanner` 显示 `GUID: <guid>` 与 `Last Path: <path>`。 | • 保存场景时**原样保留 `guid` 与 `path`**，一旦资产拷回项目目录自动按 `guid` 无感重连。<br/>• 提供 `[Rebind Clip…]`（打开拾取菜单替换）与 `[Clear]`。<br/>• Editor `Play` 与 `me-player` 遇缺失音频剪辑时按 `guid` 去重记录 `1` 条 `WARN` 并跳过该语音，不中断场景运行。 |
| **流式播放中途页面损坏或 I/O 断开**<br/>`StreamDecodeFailed { clip_id, frame_offset, reason }` | `Fold_Audio` 运行／试听栏显示红标 `"Stream halted at frame <frame_offset>: <reason>"`，Console 按剪辑去重打印 `1` 次错误。 | 后台线程置位 `corrupted = true` 并**当场释放解码器与文件锁**，混音线程 `32` 样本微衰减归零卸载语音，全程零 `panic`；提供 `[Retry Play]` 与 `[Locate Asset]`。 |
| **并发语音池／文件流池满额**<br/>`VoiceLimitExceeded { pool, active, limit }`（`32` 总路／`8` 流路） | 当新语音优先级不足以抢占池内最弱语音（或策略为 `RejectWhenFull`）时，`Fold_Audio` 运行态栏显示琥珀提示 `"Skipped: <pool> full (<active>/<limit>) · Lower Priority numeric value (< 128) to preempt"`。 | 既有高优 BGM／关键语音零中断，`rejected_voice_count += 1`；用户可将关键音源 `Priority` 调向 `0` 或将高频短音效改为 `DecompressOnLoad`。 |

### 4.3 `200 px` 窄栏自适应、键盘导航与焦点保护

1. **三档分辨率与 `< 260 px` 窄栏布局契约**：
   - 在 `1600×900`、`1024×720`、`880×640`（涵盖 `Default` 与 `2 by 3` 布局）及手动将右侧 Inspector 缩窄至 `200 px` 逻辑宽度时：
     - 所有组合输入行（滑条+数值框、`Min / Max Dist`、`Loop Start / End`、选择器+右侧操作图标）在 `inspector_w < 260.0 px` 时自动切为上下双行堆叠，确保每个数值输入框宽度 `>= 64.0 px`、滑轨宽度 `>= 172.0 px`、所有子控件右边界满足 `rect.x + rect.width <= inspector_w + 0.5`。
     - 试听栏与运行态播控栏在 `< 260 px` 时将 `[▶ Play] [■ Stop] [↻ Loop]` 文字按钮切换为 `24×24 px` 纯图标按钮，波形条／进度条独占下一整行，时间读数简化为 `MM:SS.d / MM:SS`（悬停显示精确帧号与循环圈数）。
     - 面板超出视口高度时通过 `state.insp_scroll` 纵向滚动可达最底部 `Apply`、运行态播控栏与完整错误诊断文本。
2. **键盘导航与多级 `Esc` 规则**：
   - `Tab / Shift+Tab` 在当前展开的 `AudioImporter` 或 `Fold_Audio` 可交互字段间按视觉自上而下顺序流转，焦点落入视口外控件时自动更新 `insp_scroll` 滚入可视区。
   - 数值输入框聚焦时：`Enter` 校验提交并保持焦点；`Esc` 第 1 级放弃未提交草稿还原原值，第 2 级释放输入框焦点；正在拖拽滑条或波形游标时按 `Esc` 立即取消拖拽恢复初值；弹层菜单（`AudioClipPick` / `AudioBusPick` / `LoadTypePick`）打开时按 `Esc` 仅关闭当前弹层而不影响正在进行的试听。
   - 输入框处于 `Editing` 态时屏蔽全局单键快捷键（`W/E/R/F/Delete/Space`）与 `Ctrl+Z` 场景误撤销，对齐编辑器全局文本焦点隔离规则。

---

## 5. 撤销／恢复矩阵与双端走查验收清单

### 5.1 操作类别、撤销栈与文件锁隔离总表

| 操作对象与动作 | 写入目标 | `TransactionLog` 场景撤销栈 | `state.scene_dirty` | Windows 文件锁保证 |
| --- | --- | --- | --- | --- |
| 创建／删除含音频组件的实体、挂载／重置／粘贴／移除 `AudioSource` 或 `AudioListener` | ECS `World` 场景组件 | 记 **1 笔**原子 `TransactionBatch`（`Ctrl+Z / Ctrl+Y` 完整往返） | `true` | 移除组件或撤销创建若命中在播预览／语音，同栈 `CloseHandle` |
| 编辑 `AudioSource` 作者字段（剪辑、总线、开关、连续拖动滑条后松手、距离、循环区间） | `AudioSource` 作者组件 | 离散点击或滑条松手记 **1 笔**事务；拖拽中按 `Esc` 记 **0 笔** | `true`（`Esc` 取消为原值） | 切换 `Audio Clip` 前同栈释放旧流式文件句柄 |
| 编辑 Project `AudioImporter` 草稿（未点 `Apply`） | `AudioImportDraft` 内存态 | **0 笔**（使用草稿自身本地 `undo/redo` 栈） | 不变（`false`） | 零磁盘写入 |
| 点击 `AudioImporter` 的 `Apply` | 原子更新 `<asset>.meta` 与 `.mcook` | **0 笔**（资产持久化操作，非场景快照） | 不变（`false`） | 写入前先同栈停止本资产试听并释放 `StreamFileGuard` |
| Project 资产试听／`AudioSource` 编辑态试听（`Play / Pause / Stop / Scrub / Loop`） | 独占 `preview_slot` | **0 笔** | **严禁置位（保持 `false`）** | `Stop`、换选中、换场景或进 `Play` 函数返回当刻即可 `remove_file` |
| 切换 `GameMuteBtn` 或拖动 `Fold_AudioMixer` 总线推子 | `AudioEngine` 混音器会话态 | **0 笔** | 不变（保持 `false`） | 不涉及文件句柄开关 |
| 全局 `Play -> 运行期播控／参数微调／Step -> Stop` | 运行期临时 `World` 与 `VoicePool` | `Stop` 后恢复进入 `Play` 前原撤销栈深度 | `Stop` 后完整恢复进入前原值 | `Stop` 与切换场景在入口同帧清零全部流句柄并 `CloseHandle` |

### 5.2 实现后双端走查与自动化验收清单（`AUD-01 ~ AUD-12`）

下游实现任务与后续界面走查统一以两套原创程序化夹具（`assets/audio-streaming-mvp/audio/sfx_pulse_loop.wav`：`48 kHz, 2ch, 16-bit, 24,000 帧 = 0.500 s, -6.0206 dBFS`；`assets/audio-streaming-mvp/audio/bgm_horizon_stream.ogg`：`48 kHz, 2ch, Vorbis I, 3,072,000 帧 = 64.000 s, <= 512 KiB 单流上限`）为基准，逐项核验以下 12 项用例：

| 编号 | 走查模块与操作步骤 | 可量化通过判据 |
| --- | --- | --- |
| **AUD-01** | **后缀过滤修正与非法文件零侧车拦截**：在临时项目副本放入伪造 `.mp3`、超采样率 `192 kHz .wav`、Chained `.ogg` 与 `NaN` 浮点 `.wav`；切换 Project `ProjType_Audio` 与 `Fav_Audio`，并逐一点选上述文件。 | `ProjType_Audio` 与 `AudioClipPick` 仅列出合法 `.wav`/`.ogg`（零 `.mp3` 混入）；选中非法文件时 Inspector 显示对应 `AudioImportError` 红幅，`Apply` 禁用，磁盘零新增 `.meta` 或 `.mcook`。 |
| **AUD-02** | **`AudioImporter` 默认启发式、草稿编辑与 `Apply / Revert`**：首次扫描 `sfx_pulse_loop.wav`（`0.5 s`）与 `bgm_horizon_stream.ogg`（`64 s`）；在 `sfx_pulse_loop.wav` 勾选 `Force To Mono`、切换 `CompressedInMemory`，先测切走弹出 `AudioImportDirtyBar` 选 `Stay` -> `Revert`，再改并 `Apply`。 | 首次默认分别为 `DecompressOnLoad` 与 `Streaming`；`Streaming` 下 `Preload` 显示只读 `"Header-only (0 B sample RAM)"`；`Revert` 还原侧车哈希不变；`Apply` 保留原 `AssetGuid`、重算单声道摘要且 `state.scene_dirty == false`。 |
| **AUD-03** | **独占 `preview_slot` 互抢、拖拽跳转与零脏标**：在干净场景下先试听 Project 中的 `bgm_horizon_stream.ogg` 并拖拽 `AudioAssetWaveBar` 至 `25%`（`16.0 s`），再选中场景 `AudioSource` 点击 `AudioSrcPreviewPlayPauseBtn`，随后点击 `Stop` 并立即对源 `.ogg` 副本执行覆盖写入／删除。 | 第二次试听自动终止前一路试听，`active_stream_count() <= 1`；全程 `state.scene_dirty == false`、`TransactionLog` 深度为 `0`；`Stop` 返回当帧覆盖／`remove_file` 立即成功（零 `os error 32`）。 |
| **AUD-04** | **创建、挂载防重、拖放绑定与单事务撤销**：通过 `CreateAudioBtn`、`CreateAudioListenerBtn`、`AddComp_AudioSrc` 及从 Project 拖放 `.wav`/`.ogg` 到 Inspector 槽、已有实体与空白 Hierarchy，逐步执行 `Ctrl+Z / Ctrl+Y`。 | 已挂组件实体菜单项置灰提示 `"Already added"`；每次创建、挂载或拖放均精确产生 `1` 笔 `TransactionBatch`，`1` 次 `Ctrl+Z` 干净回退组件与实体，无孤立组件残留。 |
| **AUD-05** | **`AudioSource` 字段边界、滑条拖拽合并与 `Esc` 取消**：连续拖动 `Slider_AudioVol` 经过 10 个中间值后松手；再次拖动中途按 `Esc`；分别输入 `Volume = 3.5`、`Pitch = 0.01`、`Pitch = "abc"`，以及勾选 `Custom Loop Region` 输入 `Start = 20000, End = 10000`。 | 松手合并为 `1` 笔事务；中途 `Esc` 恢复初值且 `0` 事务；数值钳制为 `Volume = 2.00`、`Pitch = 0.05`，`"abc"` 失焦回退原值零脏标；逆序循环区间显示琥珀回退告警并在运行期安全按 `[0, 24000)` 回绕。 |
| **AUD-06** | **短循环 WAV 精确回绕与静态缓存预算**：绑定 `sfx_pulse_loop.wav`（`Loop = true, Bus = Sfx`），进入运行态以 `60 Hz` 推进 `96` 步（`1.600 s = 76,800` 帧）。 | `cached_bytes()` 精确增加 `192,000 B`（`187.5 KiB`）；帧末 `PlaybackState == Playing`、`loop_count == 3`、`position_frames == 4,800`（`0.100 s`），Inspector 运行态读数与底层一致。 |
| **AUD-07** | **长流式 OGG `S0..S5` 生命周期、`<= 512 KiB` 红线与 `Play / Pause / Step / Stop`**：按系统 §5.4 使用仅保留 Horizon 的隔离副本，执行 `Play` -> 推进 `10 s` -> 顶栏 `Pause` -> `Step` 单步 -> `Resume` `2 s` -> `Seek(62.0 s)` 推进 `5 s` -> `Stop`。 | 全程 `cached_bytes() == 0`、`stream_pool_reserved_bytes() <= 524,288 B`；`Pause` 保持 `480,000` 帧且稳定后零新读，`Step` 到 `480,800`，`Resume` 两秒到 `576,800`。跨 `64 s` 后回绕 1 次、游标 `144,000` 帧；`Stop` 同帧清槽并解锁，Editor 恢复脏标与撤销栈。 |
| **AUD-08** | **四总线混音与 `GameMuteBtn` 非破坏门控**：同时播放 `Music` 与 `Sfx` 音源，调节 `Slider_AudioBus_Music = 0.50`、静音 `Sfx`，再开关两次 `GameMuteBtn`。 | 各子轨增益与静音独立生效；开启 `GameMuteBtn` 时总输出归零且 `Fold_AudioMixer` 显示 `"Muted by Game Bar"`，但 `Music = 0.50` 与 `Sfx` 静音位不被篡改，关闭 `GameMuteBtn` 后精确恢复。 |
| **AUD-09** | **多 `AudioListener` 确定性仲裁与一键定位移除**：在场景中创建 2 个活动 `AudioListener` 并调整层级顺序，核查双实体 Inspector 与 Console，点击被遮蔽者的 `AudioLstSelectWinnerBtn` 与 `AudioLstRemoveSelfBtn` 后 `Ctrl+Z`。 | 层级靠前者显示 `Primary`，靠后者显示 `Shadowed` 并指明优胜者名称，Console 仅输出 `1` 条去重 `WARN`；定位与单事务移除／撤销重算均在同帧完成。 |
| **AUD-10** | **场景切换同帧清零、缺失资产保留与中途坏流保护**：`bgm_horizon_stream.ogg` 播放中切换至另一场景；打开含缺失 `AssetGuid` 的场景并重存；注入中途页 CRC 损坏流播放。 | 切场景入口同帧 `active_voice_count() == 0` 且零跨场景残留 BGM；缺失资产显示红色 `Missing Audio` 且重存后 `guid` 与 `path` 原样保留；中途坏流 `32` 样本衰减停播、释放文件锁并在 Inspector 显示具体损坏帧偏移，零 `panic`。 |
| **AUD-11** | **双端一致性、构建包流式加载与无设备 `MockBackend`**：对比 Editor `Play` 与 `me-player --nographics` 在相同步数下的语音状态／帧游标，并校验 `me-cli build` 产物 `Library/AudioStreams/` 加载与旧版 `v2..MSCENE{N}` 场景升级。 | 双端状态机、游标与 `Game` 视口纯净度一致；发布包按 `AssetGuid` 分块流式读取且常驻内存合规；旧版 `.mscene.ron/.bin` 无损升级 `audio_source/listener = None`。 |
| **AUD-12** | **三档窗口与 `200 px` 极窄栏几何及细线条检查**：在 `1600×900`、`1024×720`、`880×640` 及 `200 px` 宽 Inspector、`220 px` 宽 `Game` 工具栏下遍历 `AudioImporter`、`Fold_Audio`、`Fold_AudioLst` 与 `Fold_AudioMixer`。 | 全部控件满足 `right <= panel_w + 0.5`、相邻控件零垂直／水平重叠；`GameMuteBtn` 在窄 `Game` 栏保留为 `22×22 px` 图标按钮不消失；波形柱与 `2 px` 游标线显式 `corner_radius == 0.0` 无低进度裁空。 |

### 5.3 自动化复现命令模板与独立桌面待测边界

实现阶段临时验证产物统一写入 `tmp/docs-artifacts/testing-batches/audio-streaming/`（严禁写入 `docs/`）：

```powershell
$ErrorActionPreference = 'Stop'
$candidate = (git rev-parse HEAD).Trim()
$bin = 'target/release'
# 从已构建并冻结三程序的集成检出执行。
crew-build -- python -B scripts/verify-audio-streaming.py --candidate $candidate --bin-dir $bin
if ($LASTEXITCODE -ne 0) { throw "Audio streaming verification failed ($LASTEXITCODE)" }
```

以下四项使用同一固定候选独立登记至 [docs/testing-batches.md](../testing-batches.md)，逐项记录设备、复现步骤和现场结果。缺少设备或独立桌面条件时写明未执行原因：
1. `DESK-AUD-01`（物理声卡／耳机实听走查）：实听 `sfx_pulse_loop.wav` 循环过零接缝、`bgm_horizon_stream.ogg` 跨 `64 s` MDCT 预卷回绕、`Seek` 32 样本交叉淡化及 3D 左右声像平移零咔哒爆音。
2. `DESK-AUD-02`（物理音频设备热拔插）：播放期间拔出 USB／蓝牙耳机确认零崩溃切入 `"Mock 48kHz (Device Lost)"`，重新插入后点击 `AudioRetryDeviceBtn` 恢复物理输出。
3. `DESK-AUD-03`（有窗口跨边界拖拽与外部热替换）：物理鼠标拖出波形条／音量滑条边界释放单事务合并，以及编辑器打开期间在资源管理器直接覆盖／重命名 `.ogg` 文件验证零文件锁冲突。
4. `DESK-AUD-04`（`150% / 200%` 高 DPI 缩放目视检查）：核验 64 柱峰值包络、`2 px` 播放游标与 `200 px` 窄栏停靠布局在高缩放倍率下的清晰度与命中精度。

### Importer／Inspector 走查回填（`task_b5dee2bf`）

固定 `72379da0d700584688f285141c4794478a23fc94` Windows x64 Release。`target/audio-streaming-release-72379da/bin/me-editor.exe` 实算 SHA-256 `9d6d94ded9944aa2db3b8b167da6ff8666f36fe833839a0223f8b5c57dc8462b`，Player、CLI 也匹配清单。复用 `task_2593f37f` 的 AUD-01～12 通过回执，Editor 测试后端为 `MockBackend`、`48 kHz`，QA 隔离工程的无头打开退出 `0`。本轮核对其 10 个文件，生成可独立解压的夹具 ZIP。无本轮原生窗口、物理输入、声卡或 DPI 实测。 [候选清单](../../tmp/docs-artifacts/testing-batches/audio-streaming/task_2593f37f/candidate.json) · [隔离夹具](../../tmp/docs-artifacts/testing-batches/audio-streaming/task_b5dee2bf/native-fixture-72379da.zip)

| 覆盖 | 固定候选已测结果 | 原生差额 |
| --- | --- | --- |
| 草稿、Apply／Revert（AUD-02） | `Stay`／Revert 草稿流程通过；Revert 保留侧车，Apply 保留 GUID 并更新为单声道，实测峰值 `-6.603823 dBFS`。 | 资源切换时草稿提示、实点 Apply／Revert、点击后的焦点和摘要可读性待查。 |
| 资产／组件试听及播控（AUD-03／06～08） | 资产波形跳至 `768,000` 帧（16 s），切组件试听时最多 1 路流，Stop 释放；固定步播放、暂停、单步、跳转及停止恢复已在 Mock 验证。预脏 Stop 后历史 `1/1`。 | 真实鼠标切换两个入口、拖过边界和工具栏播控待查。物理声音及设备热拔插由 `task_5f9e0128` 登记。 |
| 场景编辑和清理（AUD-05／10） | 音量／Pitch 钳制为 `2.00`／`0.05`，离屏松手合为一笔、Esc 零笔；切场景同栈清掉流和语音，隔离文件覆盖／删除通过。 | 真实跨窗口捕获、放开和资源管理器操作留 DESK-AUD-03。 |
| 窄栏（AUD-12） | `1600×900`、`1024×720`、`880×640` 离屏通过，Inspector `200 px`，波形 64 柱，220 px Game 栏的静音按钮为 `22×22 px`。 | 原生真实停靠、触点与 150%／200% 缩放留 DESK-AUD-04。 |

### DESK-AUD-03～04 原生差额

| 用例 | 原生操作与记录 | 判定 |
| --- | --- | --- |
| DESK-AUD-03 | 在解压副本打开 `Main.mscene.ron`。先在 Importer 上按住左键拖波形，移出控件／窗口后松手，记录试听游标、脏标和历史，波形定位预期零场景事务。再从 `Slider_AudioVol` 实拖出窗口，保留窗口焦点时松手应合并一笔，单次撤销回起点；分别记录实际失焦或 Esc 时的值、捕获和栈变化。在 Editor 保持打开时，用资源管理器对副本 `bgm_horizon_stream.ogg` 执行替换与重命名，记录试听／Stop 状态、文件操作结果、GUID、重导入诊断和句柄释放。 | **未执行。** 需可交互 Windows 桌面、真实鼠标和资源管理器。程序内文件覆盖或删除不计外部热替换。 |
| DESK-AUD-04 | 在 Windows 显示缩放 `150%` 和 `200%` 各走一轮，记录物理客户区、系统 DPI 和实际 Inspector `200 px` 逻辑栏宽。打开 Importer 与场景 AudioSource，逐个点中播控、波形、音量滑条与 Apply／Revert，核对 64 柱、2 px 游标、长信息折行和右缘裁切。 | **未执行。** 需人工调整显示缩放和停靠栏，现有离屏尺寸不计原生 DPI 证据。 |

本轮证据位于 `tmp/docs-artifacts/testing-batches/audio-streaming/task_b5dee2bf/`。索引 SHA-256 `f85b0850630a259500ab407c0cdce034fb417d8aea1c4a6242f442198fa24048`。 [QA Editor 结果](../../tmp/docs-artifacts/testing-batches/audio-streaming/task_2593f37f/release/editor/audio-ue.json) · [QA 总回执](../../tmp/docs-artifacts/testing-batches/audio-streaming/task_2593f37f/receipt.json) · [本轮证据索引](../../tmp/docs-artifacts/testing-batches/audio-streaming/task_b5dee2bf/evidence-index.json)

#### 制作人退回复验准备（`task_b5dee2bf`）

从原隔离 ZIP 各解压一份项目给 DESK-AUD-03 与 DESK-AUD-04，避免热替换和重命名改变高 DPI 走查初态。复算 `72379da` 冻结三程序、QA 回执及每份工程的 10 个文件。以固定 Editor 在无窗口模式分别打开 Main，两次退出 `0` 并返回 Editor Ready，文件散列保持。 [两套隔离项目、命令与启动回执][aud-desk-preflight]

本轮会话仅具备无头验收条件。波形及音量拖出窗口后的捕获、松手与撤销，资源管理器覆盖／重命名，以及 `150%`／`200%` DPI 下 `200 px` 停靠栏的实际命中和显示均未执行。实际 DPI、窗口、栏宽与输入结果待交互式 Windows 桌面记录。

[aud-desk-preflight]: ../../tmp/docs-artifacts/testing-batches/audio-streaming/task_b5dee2bf/producer-recheck/desktop-preflight.json

### 物理听测与热拔插回执（`task_5f9e0128`）

固定 `72379da0d700584688f285141c4794478a23fc94` Windows x64 Release，Editor `target/audio-streaming-release-72379da/bin/me-editor.exe`，实算 SHA-256 `9d6d94ded9944aa2db3b8b167da6ff8666f36fe833839a0223f8b5c57dc8462b`。Editor／Player／CLI 指纹和 AUD-01～12 回执全部匹配。隔离副本直接解压下列夹具 ZIP，10 个文件均与 QA `native-fixture` 一致。源 WAV 实查 48 kHz／2 声道／16-bit／24,000 帧；源 OGG 实查单一 Vorbis 逻辑流、48 kHz／2 声道、末页 granule `3,072,000`（64 s）。 [冻结候选](../../tmp/docs-artifacts/testing-batches/audio-streaming/task_2593f37f/candidate.json) · [隔离夹具](../../tmp/docs-artifacts/testing-batches/audio-streaming/task_b5dee2bf/native-fixture-72379da.zip)

只读设备枚举显示 `USB-Audio-1.0` 扬声器、S/PDIF 和 `U27P10` 音频输出端点可见。未启动原生窗口，实际 Cpal 输出、听测用耳机／声卡、设备支持的采样率及窗口 DPI 均未测。固定 QA Editor 运行使用 `MockBackend` 48 kHz。 [本机端点枚举](../../tmp/docs-artifacts/testing-batches/audio-streaming/task_5f9e0128/endpoint-inventory.json)

| 项目 | 已核对的后台证据 | 物理实测判定及取证 |
| --- | --- | --- |
| DESK-AUD-01 · 短 WAV 接缝 | `Wav96` 回绕 3 次、游标 `4,800`、欠载 `0`，归一化 PCM 接缝差 `0.009521484375`。 | **未执行。** 用物理耳机／声卡单独循环短 WAV，记录监听端点、回绕次数及每次是否可闻爆音或断续。 |
| DESK-AUD-01 · 长 OGG 跨 64 s | QA 先 Seek `62 s` 再推进 `5 s`。S4 回绕 1 次、游标 `144,000`、欠载 `0`，归一化 PCM 接缝差约 `2.59e-5`。 | **未执行。** 分别监听自然越过 64 s 与跳至 62 s 后的回绕，记录回绕前后游标及听感。 |
| DESK-AUD-01 · Seek 淡化 | AUD 播控和跳转完成。同一流程的 PCM RMS 双端差为 `0`。 | **未执行。** 持续播放时反复前后 Seek，记录跳转点和有无可闻爆音／断续。32 样本交叉淡化的听感待真机核验。 |
| DESK-AUD-01 · 左右声像 | 固定回执提供立体声 PCM，对照未覆盖移动声源的原生输出。 | **未执行。** 将 3D 音源从监听器左侧连续移到右侧，记录双耳方向、过中线时的连续性及是否有爆音。 |
| DESK-AUD-02 · 播放中拔出／重连 Retry | 设备丢失注入切至 48 kHz Mock，游标 `576,000 → 576,000`、循环 `0 → 0`，下一步推进到 `576,800`。 | **未执行。** 先确认 Cpal 正向待拔耳机／USB 声卡实际出声，播放中拔出或断开该设备，记录存活状态、`Mock 48kHz (Device Lost)` 徽章、警告次数、游标与循环。重连同一设备后点 `AudioRetryDeviceBtn`，记录恢复 Cpal、实际可闻输出、点击前后游标及端点名。 |

两项均需人工操作交互式 Windows 桌面、使用可断开的物理输出设备并实际监听。端点清单和 Mock 数字证据仅覆盖枚举与逻辑回退。证据目录 `tmp/docs-artifacts/testing-batches/audio-streaming/task_5f9e0128/`，索引 SHA-256 为 `9ed65a9fdbdc8998ac610ed5678e9ef36d35ca96796e57a67e6b867d82e208c3`。 [QA 音频数据](../../tmp/docs-artifacts/testing-batches/audio-streaming/task_2593f37f/release/editor/audio-ue.json) · [本轮证据索引](../../tmp/docs-artifacts/testing-batches/audio-streaming/task_5f9e0128/evidence-index.json)
