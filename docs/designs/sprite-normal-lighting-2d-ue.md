# Sprite 法线贴图绑定、异构双页图集与 Light2D 受光预览 UE 规格

- **任务编号**：`task_b4a794af`（前置界面 UE 设计与实现后走查基准）
- **正式系统规格**：[sprite-normal-lighting-2d.md](sprite-normal-lighting-2d.md)（`task_2b4946e9`，提交 `3e9ae21`，Phase 2D）
- **关联界面基线**：[lighting-2d-ue.md](lighting-2d-ue.md) · [sprite-atlas-pixel-perfect-ue.md](sprite-atlas-pixel-perfect-ue.md) · [tilemap-animated-tiles-ue.md](tilemap-animated-tiles-ue.md) · [frame-debugger-ue.md](frame-debugger-ue.md) · [canvas-render-modes-and-input-ue.md](canvas-render-modes-and-input-ue.md)
- **源码衔接锚点**：[sprite_importer.rs](../../crates/me-editor/src/sprite_importer.rs) · [sprite_atlas_ui.rs](../../crates/me-editor/src/sprite_atlas_ui.rs) · [inspector_lighting_2d.rs](../../crates/me-editor/src/inspector_lighting_2d.rs) · [lighting_2d_panel.rs](../../crates/me-editor/src/lighting_2d_panel.rs) · [lighting_2d_actions.rs](../../crates/me-editor/src/lighting_2d_actions.rs)（遵守 `scripts/check-arch.py` 单文件 `<= 600` 行门禁）

---

## 1. 设计范围、模块门禁拆分与实现防坑铁律

### 1.1 核心交互闭环

围绕上游规格“**主漫反射 `.meta` 唯一配对事实源、线性 `Rgba8Unorm` 严格色空间、sRGB／Linear 异构分页独立 UV、异常零拉伸平面回退**”四项契约，建立从资产导入到视口调光的完整工作流：
1. **单点配对与一键清除**：在 `Sprite Importer` 完成法线贴图拾取、拖放绑定、定位与清除，使静态精灵、序列帧动画与瓦片地图共享同一配对并自动继承 `Multiple` 子图切片。
2. **四类导入／采样异常可视化自愈**：明确呈现色空间／导入器误配（提供保 GUID 的 **`Fix Now`** 一键修复）、源尺寸不等、法线资产缺失及图集线性页缺失四类状态的回退表现与恢复动作。
3. **双层级实时受光预览**：在 `Sprite Importer` 提供内嵌 `[Albedo | Normal | Lit Orbit]` 环绕点光预览台；在 `Scene · 2D` 与 `Lighting` 面板提供点光三维高度 `Height (Z)`、实例 `Normal Scale`、六类切线翻转旋转及 `4×MRT` 方向光场实时核验。
4. **双页图集检视、双轨撤销与 `200 px` 极窄栏**：在 `SpriteAtlasInspector` 区分 sRGB 漫反射页与 Linear 法线页；严格隔离侧车资产草稿栈与场景 `TransactionLog`（滑条拖拽单笔合并）；保障 `200 px` 窄栏下全控件零裁切。

### 1.2 单文件 `<= 600` 行模块切分规划

当前 [sprite_importer.rs](../../crates/me-editor/src/sprite_importer.rs)（`241` 行）、[sprite_atlas_ui.rs](../../crates/me-editor/src/sprite_atlas_ui.rs)（`371` 行）、[inspector_lighting_2d.rs](../../crates/me-editor/src/inspector_lighting_2d.rs)（`347` 行）与 [lighting_2d_panel.rs](../../crates/me-editor/src/lighting_2d_panel.rs)（`131` 行）均留有清晰边界，新增 UI 拆入以下模块：

| 模块路径 | 行数上限 | 核心职责边界 |
| --- | --- | --- |
| `crates/me-editor/src/sprite_importer/normal_map.rs` | `<= 280` 行 | 构建 `Sprite Importer` 的 `Normal Map (2D Linear)` 拾取／清除／定位行、四类异常诊断卡、`Btn_SpriteNormalFixLinear` 线性侧车原位修复，以及内嵌预览台模式切换与环绕光方向控制。 |
| `crates/me-editor/src/sprite_atlas_ui.rs`（增量） | 总行数 `<= 480` 行 | 为图集页切换器与预览头部增加 `sRGB (Albedo)` / `Linear (Normal · #8080FF)` 标签、自动派生法线切片统计与切片矩形冲突报错提示。 |
| `crates/me-editor/src/inspector_lighting_2d.rs`（增量）<br/>`crates/me-editor/src/lighting_2d_actions/fields.rs` | 各 `<= 460` / `<= 240` 行 | 暴露 `SpriteRenderer` 的 `Normal Scale` 滑条、只读配对状态胶囊与 `Open Importer` 跳转；暴露点光 `Height (Z)` 滑条；承载 `SliderBefore2D` 单笔事务合并。 |
| `crates/me-editor/src/lighting_2d_panel.rs`（增量） | 总行数 `<= 200` 行 | 在 `Light2dMixerStats` 指示 `(4×MRT Directional)` 与 `(1×Flat)` 管线模式，并在点光摘要行显示 `H {height:.2}`。 |
| `crates/me-editor/src/headless_sprite_normal_2d.rs`<br/>`crates/me-editor/src/headless_sprite_normal_2d/pixels.rs` | 各 `<= 440` 行 | 承载 `--nographics --verify-sprite-normal-2d <out>` 全套绑定清除、`Fix Now`、单笔撤销、`200 px` 窄栏与四场景双端闭式像素校验。 |

### 1.3 三项强制实现防坑铁律

1. **装饰子节点 `"::"` 点击冒泡**：所有新增拾取框、清除钮、`Fix Now` 自愈钮、预览模式分段按钮及 `Open Importer` 跳转钮内部的图标与文本子节点命名必须包含 `"::"`（如 `"Btn_SpriteNormalFixLinear::lbl"`），保证 `resolve_hit` 精确冒泡至父按钮。
2. **细线与微角标显式 `corner_radius: 0.0`**：内嵌环绕光方向指示线、图集 `padding_px` 外扩边框线、衰减／高度微标及宽度或高度 `<= 4.0 px` 的状态色条必须显式设置 `corner_radius: 0.0`，防止 `SDF_UI_WGSL` 默认 `6.0` 圆角裁丢片元。
3. **2D 线性 Sprite 与 3D BC5 法线严格区分铁律**：
   - `Sprite Importer` 顶部的 `Texture Type = "Normal Map (BC5)"`（`ImporterKind::TextureNormal`）仅供 3D PBR 网格材质使用（强制 `4×4` 块对齐并丢弃 B 通道）；
   - **2D Sprite 法线贴图必须保持 `Texture Type = "Sprite (2D and UI)"`（`ImporterKind::Sprite`）且取消勾选 `sRGB Color`（`sprite.srgb = false`）**。当一张纹理已被其他 Sprite 绑定为 `normal_map_guid` 时，在其自身 `Sprite Importer` 顶部显示蓝色信息条提示 `"Referenced as 2D Normal Map · keep Sprite (2D and UI) + Linear (sRGB Off)"`。

---

## 2. `Sprite Importer` 法线绑定、异常恢复、重导入与内嵌预览规范

### 2.1 配对绑定、一键清除与重导入自愈布局

当 `Texture Type` 为 `Sprite (2D and UI)` 时，在 `sRGB Color`（`SpriteSrgbToggle`）正下方、`Revert / Apply` 正上方渲染 `Normal Map (2D Linear)` 分组：

```text
SpriteImporter: BevelGem.png *
  64 × 64 px · sRGB  /  2.00 × 2.00 u
  Texture Type      [ Sprite (2D and UI)                  ▾ ]
  Sprite Mode       [ Single                              ▾ ]
  Pixels Per Unit   [ 32                                    ]
  Filter Mode       [ Nearest                             ▾ ]
  Pivot             [ Center                              ▾ ]
  [x] sRGB Color
  ── Secondary Textures (2D Lighting) ──────────────────────
  Normal Map        [ 🖼 BevelGem_n.png (Linear)    ▾ ] [Locate] [✕]
                    Shares 1:1 source size & Multiple slices
  +--------------------------------------------------------+
  | ⚠ Normal Map 'BevelGem_n.png' has sRGB Color enabled   |
  |   Flat fallback (0,0,+1) active to prevent 38.8° skew. |
  |   [ Fix Now (Set Sprite · Linear) ]                    |
  +--------------------------------------------------------+
  [ Revert ]  [ Apply ]
  [ Sprite Editor… ]
  ── Preview: [ Albedo | Normal | ● Lit Orbit ] ────────────
  Light Height [═══●══════] 1.50   Angle: 35° (Drag in box)
  +--------------------------------------------------------+
  |                      ☀ (θ=35°)                         |
  |                       \                                |
  |                     [ 💎 ]                             |
  +--------------------------------------------------------+
```

#### 固定 Widget ID 与绑定／清除／重导入规则表

| 控件或状态项 | 固定 Widget ID | 交互行为与数据契约 |
| --- | --- | --- |
| `Normal Map` 拾取器 | `SpriteNormalMapPickBtn` | • 点击弹出可搜索分页菜单：首项固定为 **`None (Unpaired)`**（点击等价清除配对）；列表仅展示工程内图片纹理并**自动排除当前主漫反射源图自身**（防止自引用）。<br/>• 支持从 `Project` 面板直接将纹理拖放至该拾取框完成草稿绑定。<br/>• 选定纹理后在 `SpriteImportDraft` 中记录 `normal_map_guid = Some(guid)` 与规范相对路径 `normal_map_path`（推入草稿 `undo` 栈，标题附 `"*"` 激活 `Revert / Apply`）。 |
| 定位与一键清除按钮 | `SpriteNormalPingBtn` (`Locate`)<br/>`SpriteNormalClearBtn` (`[✕]`) | • `Locate`：在 `Project` 面板高亮定位配对法线资产（保持当前草稿不丢失）。<br/>• `Clear ([✕])`：仅在已配置非空配对时启用；单击将草稿置为 `normal_map_guid = None, normal_map_path = ""`，点击 `Apply` 后 `.meta` 经 `skip_serializing_if` 完全省略两字段，恢复零槽位开销与既有静态 `.meta` 零字节冗余。 |
| 1:1 切片共享与换肤共享提示 | `SpriteNormalShareHint::lbl` | 已配对且合法时显示次级灰字：`"Shares 1:1 size, PPU, Pivot & Multiple slices (reusable across skins)"`——明确告知美术无需对法线贴图重复执行 `Sprite Editor` 切分，且多张同尺寸换肤漫反射图可绑定同一张法线贴图。 |
| 外部文件改名与覆盖重导入 | 自动钩子（`asset_db` / `source_modified`） | • **改名／移动自愈**：法线贴图在工程内移动或重命名后，引擎按不变的 `normal_map_guid` 保持正常受光；下次打开主图 `Sprite Importer` 点 `Apply` 时自动将 `normal_map_path` 刷新为新路径。<br/>• **原位覆盖重导入**：外部改写主图或法线图 PNG 文件（`source_modified` 变化）或执行 `Reimport` 时，立即重读双端物理像素宽高 `[aw, ah]` 与 `[nw, nh]`、刷新 GPU 纹理缓存并重置诊断去重锁存：若原本失配的尺寸被修正为相等，当帧自动解除平面回退恢复凹凸受光；若被改为不等尺寸则当即转入 `[SpriteNormalSizeMismatch]` 平面回退。 |

### 2.2 四类导入与采样异常表现及一键恢复入口矩阵

严格对齐上游规格 §1.3–§1.5，任何副法线异常**绝不将主精灵染成 `MISSING_SPRITE` 洋红棋盘格，也绝不阻断 `me-player` 启动**，统一安全回退为 `(0, 0, +1)` 平面受光并在界面提供直达修复入口：

| 异常类别与去重诊断码 | Scene / Game 画面表现 | `Sprite Importer` 告警卡片与可执行恢复动作 | 关联事务与脏标边界 |
| --- | --- | --- | --- |
| **1. 色空间或导入器误配**<br/>`[SpriteNormalColorSpaceMismatch]`<br/>（法线 `.meta` 中 `sprite.srgb == true` 或误设为 `TextureNormal (BC5)` / `TextureColor`） | **严禁跨色空间强读**（防止 `128/255` 被伽马压低导致平面向左下偏斜 `38.79°`）；当帧强制 `effective_normal_scale = 0.0`，按 `(0, 0, +1)` 平面 `Light2D` 正常照亮主漫反射。 | 展开琥珀警告卡 `SpriteNormalSrgbWarn`（边／字 `pk::WARN` `#F5A524`）：<br/>• 文案：说明当前法线图开启了 `sRGB`（或使用了 3D BC5 导入器），已激活平面回退保护。<br/>• 主恢复按钮：**`[Fix Now (Set Sprite · Linear)]` (`Btn_SpriteNormalFixLinear`)**——单击后**原位保留该法线资产既有 `AssetGuid` 不变**，原子覆写其 `.meta` 为 `importer: Sprite, sprite.srgb: false`，刷新纹理与关联图集状态，**当帧解除回退恢复真实凹凸受光**！ | 直接修复法线资产侧车并刷新缓存；**不写入场景 `TransactionLog`，`scene_dirty` 保持不变**。 |
| **2. 源图物理尺寸不等**<br/>`[SpriteNormalSizeMismatch]`<br/>（`[nw, nh] != [aw, ah]`，如 `32×16` 配 `64×64`） | **严禁 UV 拉伸或越界裁剪**；当即回退 `(0, 0, +1)` 平面受光，主漫反射完整清晰显示。 | 展开琥珀／红诊断卡 `SpriteNormalSizeWarn`：<br/>• 文案：`"Size mismatch: Normal (<nw>×<nh> px) != Albedo (<aw>×<ah> px). Flat fallback active."`<br/>• 恢复入口：**`[Pick Matching Texture…]`**（重开拾取器）、**`[Clear Normal Map]`**（解除错误绑定）与 **`[Locate]`**（定位文件以便外部重导出正确尺寸后自动重导入恢复）。 | 草稿修改仅入 `SpriteImportDraft` 撤销栈。 |
| **3. 法线文件／侧车缺失、解码损坏或手写零 GUID／自引用**<br/>`[SpriteNormalMissing]` | 主漫反射正常显示并按平面 `Light2D` 受光（仅当主漫反射自身缺失时才显示 `Unlit` 洋红棋盘格）。 | 展开红色诊断卡 `SpriteNormalMissingCard`（`pk::ERR` `#F04D58`）：<br/>• 列出记录的 `normal_map_guid` 与最后已知 `normal_map_path`。<br/>• 恢复入口：**`[Rebind Normal…]`**（改绑有效线性法线图）或 **`[Clear Normal Map]`**（清理悬空引用）；若在磁盘恢复同 GUID 原文件与侧车则自动愈合。 | 草稿修改仅入 `SpriteImportDraft` 撤销栈。 |
| **4. 图集线性页缺失／陈旧，源法线 PNG 完好**<br/>（图集 `SourceFallback`） | 自动回退加载源法线散图（`Rgba8Unorm`），**完整保留真实切线凹凸受光**，画面与烘焙后差 `<= ±1 LSB`。 | 展开柔和琥珀提示条 `SpriteNormalAtlasFallback`：<br/>• 文案：`"Linear atlas page missing or stale — using source normal texture fallback."`<br/>• 恢复入口：**`[Open Sprite Atlas]` (`Btn_SpriteNormalOpenAtlas`)** 一键跳转对应 `SpriteAtlasInspector` 执行 `Repack`。 | 零资产改动，点击跳转图集检视器。 |

### 2.3 内嵌受光预览台（`SpritePreviewBox`，`VIEW_ID = 3`）交互规范

扩展 `Sprite Importer` 底部预览槽，让美术无需搭建测试场景即可在导入阶段验证右手切线方向与凹凸细节：
1. **三模式分段切换（`Seg_SpritePreviewMode`）**：
   - `Seg_SpritePreviewMode_Albedo`（默认未配对时）：棋盘格底显示原始漫反射图像（支持既有缩放平移与 `Multiple` 切片框预览）；
   - `Seg_SpritePreviewMode_Normal`：直接平铺显示配对法线源图的线性纹素（若处于异常回退态则叠加半透明 `"FLAT FALLBACK (128,128,255)"` 水印提示）；
   - `Seg_SpritePreviewMode_LitOrbit`（已配对有效法线时默认可选）：以 `0.08` 全局底光 + 单盏环绕点光渲染真实方向光场受光效果。
2. **环绕光拖拽与高度调节**：
   - 在 `LitOrbit` 模式下，**左键在 `SpritePreviewBox` 内按住拖拽**可直接改变虚拟点光围绕精灵中心的方位角 $\theta \in [0^\circ, 360^\circ)$（预览框边缘同步绘制金色小太阳指示标 `☀` 指示当前入射方向：拖至右侧 `0°` 照亮 `R > 128` 右斜面，拖至正上方 `90°` 照亮 `G > 128` 上斜面，直观检验是否误导出了 DirectX $Y-$ 翻转法线）；
   - 预览框上方提供 `Slider_SpritePreviewLightHeight`（`[0.10, 5.00]`，默认 `1.50`）与 `[Reset Light]`（恢复 `θ = 35°, H = 1.50`）。所有预览相机与虚拟光源状态均为编辑器瞬态视图变量，不写盘、不标脏。

---

## 3. `SpriteAtlasInspector` 异构双页状态与切片派生规范

扩展 [sprite_atlas_ui.rs](../../crates/me-editor/src/sprite_atlas_ui.rs)，清晰呈现 `SpriteAtlas` 自动将同目录漫反射与法线贴图拆入 sRGB 页与 Linear 页的装箱结果：

1. **页选择器色彩空间与背景语义标识**：
   - 页码切换按钮（`AtlasPagePrevBtn` / `AtlasPageNextBtn` / 页标签 `SpriteAtlasPageInfo`）显式输出页格式与清屏背景：
     - sRGB 漫反射页：`Page 00 / 02 · 128×64 · sRGB (Albedo · Clear Transparent)`；
     - Linear 法线页：`Page 01 / 02 · 64×64 · Linear (Normal · Clear Flat #8080FF)`（预览框内未占用间隙直观呈现淡紫蓝中性法线 `[128, 128, 255, 255]`，开启 `Padding Overlay` 时高亮展示 `padding_px` `2..=8 px` 边缘复制隔离带）。
2. **配对 `Multiple` 法线切片派生摘要与冲突定位**：
   - 在成员列表下方新增只读统计行 `SpriteAtlasNormalSummary`：`"Paired Normal Textures: <M> · Auto-derived Slices: <S>"`；
   - 若同一张未手工切分的法线贴图被两张定义了不同 `slice.rect_px` 的 `Multiple` 主漫反射图同时绑定，触发烘焙错误 `InvalidSpriteAtlas` 时，在状态区以红色 `pk::ERR` 列出冲突的 `(normal_path, slice_id)` 与两张主图路径，并提供 `[Locate]` 按钮直达修复。
3. **过期感知与一键 `Repack`**：
   - 当成员目录内任意主图修改了 `normal_map_guid`、执行了 `Fix Now` 切换 `srgb: false`，或在图集面板修改了 `AtlasPadding`（`2..=8`）时，`SpriteAtlasInspector` 状态行即时切换为琥珀 `"Out of date · Apply or Repack"`，点击 `SpriteAtlasPackBtn`（`Repack`）一键重生成双页 `.mcook` 并热更新视口。

---

## 4. 组件 `Inspector`、`Lighting` 面板、视口验证与单笔撤销／窄栏规范

### 4.1 `SpriteRenderer`、`TileAsset`、`Light2D` 与 `2D Lights` 混音台扩展

| 宿主面板 | 新增控件标签 | 固定 Widget ID | 默认值与合法域 | 交互联动与上下文反馈规则 |
| --- | --- | --- | --- | --- |
| `SpriteRenderer`（`inspector_lighting_2d.rs`） | `Normal Scale`<br/>`Normal Binding` 状态胶囊 + `Open Importer` | `Slider_SpriteNormalScale`<br/>`Input_SpriteNormalScale`<br/>`Lbl_SpriteNormalBinding`<br/>`Btn_SpriteOpenImporter` | `1.0`<br/>闭区间 **`[0.0, 2.0]`**（默认 `1.0` 时 `.mscene.ron` 省略写出） | • **仅在 `Seg_Renderer2dLightMode == Lit` 时展开**（`Unlit` 时隐藏或折叠说明 `"Unlit bypasses Light2D & Normal Map"`）。<br/>• `normal_scale == 0.0` 时下方附淡灰提示 `"0.00: E_flat planar lighting short-circuit"`；`> 1.0` 增强斜面明暗对比；手写越界或非有限值显示运行时钳制修复提示。<br/>• `Lbl_SpriteNormalBinding` 实时只读显示五种配对态：<br/>  1) `Unpaired (Flat 0,0,+1)`（灰 `pk::MUTED`）；<br/>  2) `● <file> (Atlas Linear Page #<p>)`（绿 `pk::OK`）；<br/>  3) `● <file> (Scatter Linear)` 或 `⚠ Source Fallback`（青／琥珀）；<br/>  4) `⚠ Flat Fallback · sRGB Mismatch`（琥珀 `pk::WARN`）；<br/>  5) `⚠ Flat Fallback · Size Mismatch / Missing`（红／琥珀）。<br/>• 点击 **`[Open Importer]` (`Btn_SpriteOpenImporter`)** 直接在 `Inspector` 打开主漫反射 `Sprite Importer` 以便绑定或点击 `Fix Now`。 |
| `TileAssetInspector`（瓦片资产基底区） | `Normal Scale` | `Slider_TileNormalScale`<br/>`TileNormalScaleInput` | `1.0`（`[0.0, 2.0]`） | 控制该瓦片所有放置格的凹凸强度（正交旋转／翻转格自动同步旋转切线基）；编辑走瓦片资产草稿栈，`Apply` 后刷新可见瓦片块。 |
| `Light2D`（`Point` 模式，`Fold_Light2D`） | `Height (Z)` | `Slider_Light2dHeight`<br/>`Input_Light2dHeight` | `1.0`<br/>滑轨 `[0.05, 10.0]`，数值框完整域 **`[0.05, 256.0]`** | • 位于 `Outer Radius` 下方（切换到 `Global` 模式时隐藏并保留原结构体值）。<br/>• 帮助提示明确：径向距离衰减仍按纯 2D 平面距离 $d_{xy}$ 计算，`Height (Z)` 仅决定三维入射仰角 $\mathbf{L}(P) = \operatorname{normalize}(L_{xy}-P_{xy}, H)$（低仰角如 `0.50` 拉大向背光反差，高仰角趋近顶光）。<br/>• 手写越界或非有限触发 `Light2DIssue::Height`，复用 `Light2dDiagnostic` 红卡与 `Btn_Light2dRepair` 单笔修复回 `1.0`。 |
| `Lighting > 2D Lights`（`lighting_2d_panel.rs`） | 方向光场统计与点光高度摘要 | `Light2dMixerStats`<br/>`Light2dMixerLayers_<bits>` | 只读实时遥测 | • 存在至少 1 个激活 `Lit` 法线图元（`has_active_normal_lit`）时显示：`Active 2D Lights: K · LightMap: 4×MRT Directional (4S slices)`；无激活法线图元时显示：`Active 2D Lights: K · LightMap: 1×Flat (S slices)`。<br/>• 点光次行摘要扩展为：`Point · R <in>–<out> · H <height> · Layers: <layers>`。 |

### 4.2 `Scene · 2D` 视口受光验证与 `Frame Debugger` 检视

1. **Scene 2D 实时调光与切线变换目视验证**：
   - 开启顶栏 `[☀ 2D Light]`（`Btn_SceneToggle2dLighting`）并拖动 `PointLight2D` 绕配对精灵四周移动时，向光斜面实时高亮、背光斜面截断回全局环境底光；选中 `PointLight2D` 时，中心灯泡图标旁附只读胶囊 `H: 1.50` 提示当前三维高度。
   - 勾选 `SpriteRenderer` 的 `Flip X`、`Flip Y`、绕 Z 旋转 `+90°` 或对父节点设置负缩放 `scale.x = -1` 配合 `flip_x = true` 时，世界切线基 $(\mathbf{T}_{\text{world}}, \mathbf{B}_{\text{world}})$ 同帧翻转旋转，**始终是物理靠近点光一侧的斜面变亮**；拖入 `ShadowCaster2D` 本影区后，四个斜面与中心核同步跌回纯全局环境光（零残余方向高光）。
   - 关闭 `[☀ 2D Light]` 时仅将 `Scene` 编辑视口切回 `100%` 原画直通便于暗场布景，不改写场景数据、不影响 `Game` 视口法线受光。
2. **`Frame Debugger` 方向光场与合批检视**：
   - 在 `Frame Debugger` 展开 `"lightmap_2d"` Pass 时，可逐层检视 `4*s + 0`（`E_flat`）与 `4*s + 1..3`（`E_B0..E_B2` 正交三基投影，四张附件均保持 `Alpha = 1.0` 可直接预览）；
   - 在 `"world_2d"` Pass 中核验混合材质流（法线 `Lit` $\to$ 半透平面 `Lit` $\to$ 法线 `Lit`）保持单一有序提交，未配对平面图元作为 `req_normal = None` 通配并入批次而不额外拆 Pass。

### 4.3 双轨可撤销编辑、`Play -> Stop` 恢复与 `200 px` 极窄栏规则

1. **双轨撤销隔离与 `SliderBefore2D` 单笔合并**：
   - **资产轨道（`SpriteImportDraft` / `AtlasDraft`）**：绑定／清除法线贴图、点击 `Fix Now`、重烘焙图集仅操作 `.meta` 或 `.mcook` 缓存，在 `Project / SpriteImporter` 内支持草稿 `Undo / Redo` 与 `Revert / Apply`，**严禁向场景 `TransactionLog` 写入记录或置位 `scene_dirty`**。
   - **场景轨道（`TransactionLog`）**：离散输入 `normal_scale` 或 `height` 产生 `1` 笔事务；连续拖动 `Slider_SpriteNormalScale` 或 `Slider_Light2dHeight` 时，在按下首帧记录 `SliderBefore2D { Light(Entity, Light2D) | SpriteNormal(Entity, SpriteRenderer) }` 并实时刷新画面，`PointerUp`（终值 $\ne$ 初值）仅提交**唯一 `1` 笔 `TransactionBatch`**；拖动中按 `Esc`、窗口失焦或进入 `Play` 时立即还原 `SliderBefore2D` 初值，撤销栈 `+0`、脏标不变。
   - **`Play -> Pause -> Stop` 确定性恢复**：进入 `Play` 前自动终止未释放滑条拖拽并拍摄 `edit_snapshot`；运行期修改 `normal_scale`、`height`、`flip_x` 或光源开关均在 `Stop` 后 `100%` 还原至进入 `Play` 前的组件值、`scene_dirty` 与 `(undo_len, redo_len)`。
2. **`200 px` 极窄栏响应式堆叠规则（`iw < 260 px`）**：
   - **`Sprite Importer`（`200 <= iw < 260 px`）**：`Normal Map` 标签上移独占一行；次行全宽放 `SpriteNormalMapPickBtn`；第三行双列并排 `[Locate]` 与 `[✕ Clear]`；四类异常告警卡文本按 `iw - 24.0` 自动折行，`[Fix Now]` 独占全宽 `24 px` 行；底部预览模式切为紧凑 `[Albedo | Norm | Orbit]`，预览框宽度自适应 `(iw - 24.0).max(120.0)`。
   - **`SpriteRenderer` / `Light2D` Inspector & `Lighting` 面板（`200 <= iw < 260 px`）**：`Normal Scale` 与 `Height (Z)` 标签置顶，滑轨与 `52 px` 数值框并排占满次行；`Lbl_SpriteNormalBinding` 自动折行，`[Open Importer]` 独占全宽次行；所有交互按钮保持 `width >= 22 px, height >= 22 px`，零水平截断、零控件重叠。

---

## 5. 四套场景真值对账、证据边界与 `NL-01 ~ NL-12` 走查清单

### 5.1 证据输出纪律与无窗口复现脚本

> [!IMPORTANT]
> 所有验证工程副本、散图／图集四阶段抓图、异常隔离副本输出与日志统一写入 `tmp/docs-artifacts/testing-batches/sprite-normal-lighting-2d/`，复现脚本与 `640 × 360` 闭式像素真值严格以 [sprite-normal-lighting-2d.md §4.2–§4.3](sprite-normal-lighting-2d.md#42-四套场景几何定义与双端闭式像素真值表) 为唯一事实源，严禁向 `docs/` 提交截图或测试 JSON。

- **独立 Windows 桌面会话待测边界（记入 `docs/testing-batches.md`）**：
  1. `DESK-NL-01`：在 `Sprite Importer` 的 `Lit Orbit` 预览框内用真实鼠标连续画圆拖拽环绕点光，以及从 `Project` 拖放法线 PNG 到 `SpriteNormalMapPickBtn` 的交互手感；
  2. `DESK-NL-02`：窗口化交换链下在 `Scene · 2D` 连续拖动点光源掠过多个法线精灵与 `ShadowCaster2D` 时的光影平滑度；
  3. `DESK-NL-03`：跨 `100% ↔ 150% / 200%` 混合 DPI 显示器拖移窗口后，`200 px` 窄栏下 `Normal Scale` 滑条、`Fix Now` 诊断卡与双页图集预览框的布局清晰度与点击命中。

### 5.2 实现后界面与功能走查逐项验收清单（`NL-01 ~ NL-12`）

| 编号 | 走查环节 | 可执行走查步骤 | 通过判据与闭式真值断言 |
| --- | --- | --- | --- |
| `NL-01` | **架构门禁、冒泡与圆角** | 运行 `python scripts/check-arch.py` 与 `npm run check:asset-meta`；检查新增子模块行数、按钮子标签命名与细线圆角。 | 全部源码单文件 `<= 600` 行，10 对夹具资产与 `.meta` 零错误；所有新增交互按钮子标签带 `"::"` 命中零死区；微细指示线显式 `corner_radius: 0.0`。 |
| `NL-02` | **法线绑定、排除自引用与一键清除** | 在 `FlatBadge.png` 的 `Sprite Importer` 打开 `SpriteNormalMapPickBtn`：核验列表已排除 `FlatBadge.png` 自身；绑定同尺寸法线图并 `Apply`；再点击 `SpriteNormalClearBtn ([✕])` 并 `Apply`。 | 绑定后 `.meta` 写出 `normal_map_guid` 与 `normal_map_path` 且原主图 GUID 不变；点击清除并 `Apply` 后 `.meta` 字节完全省略两字段（与初始静态侧车逐字节一致），运行时恢复 `Unpaired` 零法线槽位开销。 |
| `NL-03` | **正常受光、翻转旋转与透明边隔离**（场景 1 `FlipRotation`） | 在双端渲染 `FlipRotation.mscene.ron`（`640×360`），核对 `flip_x`、原向、`flip_y`、`+90°` 旋转四枚宝石的向光面、中心平坦核、背光面与外圈透明边像素，并测试负缩放 `scale=(-1,1) + flip_x` 双重镜像抵消。 | `GemWest_FlipX` 向光 `(336,180)=(241,241,241)` > 中心 `(320,180)=(198,198,198)` > 背光 `(303,180)=(80,80,80)`，外圈透明边 `(289,149)=(0,0,0)`；其余三枚宝石向光／中心／背光均在 `±2 LSB` 内命中 `(241 / 197..198 / 80)`。 |
| `NL-04` | **混合材质画家序与 UI 受光隔离**（场景 2 `MixedOrder`） | 核对底层白法线精灵 $\to$ 中层半透绿平面 `Lit` $\to$ 顶层不透明红法线精灵 $\to$ `Unlit` 洋红徽章 $\to$ `ScreenSpaceOverlay` 青色 HUD 文字交叠像素；开关全部 `Light2D` 对比 HUD。 | `(324,180)=(147,222,147)` 且 `(364,196)=(229,0,0)`（`G == 0`，锁死未拆 Pass 严格保序）；`Unlit` 点 `(384,196)=(255,0,255)`；开关光源前后 `HudTitleText` 区域 RGBA **0 LSB 差异**。 |
| `NL-05` | **三类异常平面回退与 `Fix Now` 一键恢复** | 1) 运行 `missing-normal`（删 `BevelGem_n.png`）与 `mismatch-size`（换 `32×16` 图）隔离副本；<br/>2) 在 `srgb-fix-now` 副本（`BevelGem_n.png.meta` 设 `srgb: true`）核对回退画面与琥珀卡，点击 `Btn_SpriteNormalFixLinear`（`Fix Now`）。 | 1) 缺失与异尺寸副本双端均正常退出 `0`、各仅输出 `1` 条去重告警，12 个采样点 **100% 为平面值 `(241,241,241)`**（零洋红块、零拉伸）；<br/>2) `srgb: true` 初始同样全为 `(241,241,241)`；点击 `Fix Now` 后法线图 GUID 保持不变、改写 `srgb: false`，当帧恢复 `(241 / 198 / 80)` 凹凸梯度且 **`scene_dirty == false`**。 |
| `NL-06` | **Importer 环绕光预览操作** | 在 `BevelGem.png` 的 `Sprite Importer` 依次切换 `Albedo`、`Normal`、`Lit Orbit` 模式；调整 `Slider_SpritePreviewLightHeight` 并旋转预览光方位角至 `0° / 90° / 180° / 270°`。 | 三模式正常切换；环绕光位于 `0°`（右）时右斜面最亮、`90°`（上）时上斜面最亮、中心平坦核无跳变，且预览操作不标脏资产与场景。 |
| `NL-07` | **Scene 视口受光开关、`Normal Scale`、点光高度与硬阴影本影**（场景 3 & 4） | 1) 切换 `Btn_SceneToggle2dLighting`；<br/>2) 核对 `ScaleAndShadow` 中 `normal_scale = 0.0 / 0.5 / 2.0` 与本影内 `ShadowedGem`；<br/>3) 核对 `AtlasFallbackCompat` 中 `height = 0.50` 低仰角及 `Lighting` 面板模式读数。 | 1) 关 `2D Light` 仅使 Scene 编辑视口直通原画，`Game` 保持受光；<br/>2) `scale=0` 退化 `(241,241,241)`，`0.5` 为 `(236/216/184)`，`2.0` 为 `(239/186/80)`，本影三点全为 **`(80,80,80)`**（零残余高光）；<br/>3) `height=0.50` 中心核降至 `(143,143,143)`，`Light2dMixerStats` 准确切换 `4×MRT Directional` 与 `1×Flat`。 |
| `NL-08` | **重导入、路径改名自愈与双页图集四阶段一致性** | 1) 移动重命名法线贴图验证 GUID 自愈；用正确 `64×64` PNG 覆盖曾失配的 `32×16` 文件触发重导入；<br/>2) 在 `SpriteAtlasInspector` 检视 `Page 00 (sRGB)` 与 `Page 01 (Linear #8080FF)`；依次跑散图 $\to$ `cook pad=2` $\to$ `cook pad=8` $\to$ 删 `page-01.mcook` 回退四阶段双端抓图。 | 1) 重命名不断链，覆盖重导入后自动解除 `SizeMismatch` 恢复凹凸受光；<br/>2) 双页格式与平坦紫蓝底色显示正确，缺线性页提示 `SourceFallback` 且可一键跳转 `Repack`；四阶段全部采样点跨阶段差值 **`<= ±1 LSB`**。 |
| `NL-09` | **单笔滑条撤销与双轨撤销隔离** | 连续拖动 `Slider_SpriteNormalScale`（`1.0 -> 0.2 -> 1.8`）与 `Slider_Light2dHeight`（`1.5 -> 0.5`）：先测拖动中按 `Esc`，再测松手提交后按 `Ctrl+Z / Ctrl+Y`；交叉在 `Sprite Importer` 修改侧车并测撤销。 | `Esc` 取消立即还原初值且 `undo_len + 0`、`scene_dirty` 不变；每次松手仅产生 **`1` 笔** `TransactionBatch`，单次 `Ctrl+Z` 直回按下前初值；侧车修改不进入场景撤销栈。 |
| `NL-10` | **`Play -> Pause -> Stop` 完整快照恢复** | 在干净场景与含预编辑脏标场景下进入 `Play`，运行期动态修改 `normal_scale`、`height`、`flip_x` 与光源开关，执行 `Pause` 检视后再点 `Stop`。 | `Stop` 后所有实体组件值、选中项、干净／预脏 `scene_dirty` 与 `(undo_len, redo_len)` 历史栈 `100%` 恢复至进入 `Play` 前状态。 |
| `NL-11` | **`200 px` 极窄栏响应式布局** | 在 `1600×900`、`1024×720` 与 `880×640`（将 `Inspector` 拖至 `200 px` 宽）下分别检视 `Sprite Importer`（含 `Fix Now` 告警卡）、`SpriteAtlasInspector`、`SpriteRenderer` 与 `Light2D`。 | 所有控件自动转为上下全宽堆叠，交互按钮 `width >= 22 px, height >= 22 px`，无文字重叠、无右缘越界截断，滚轮可完整抵达底部预览台。 |
| `NL-12` | **历史场景兼容与首版 `Light2D` 零回归** | 只读打开历史 `MSCENE` 二进制与旧 RON 场景；重跑 `--verify-lighting-2d`、`assets/lighting-2d-mvp/` 与 `assets/sprite-atlas-pixel-perfect/` 双端抓图。 | 旧场景默认补齐 `1.0` 且 `has_active_normal_lit == false` 自动走 `1×Flat` 单切片模式，只读打开 `scene_dirty == false`，既有黄金夹具 **0 LSB 退化**。 |
