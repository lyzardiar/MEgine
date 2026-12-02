# Canvas 项目字体资产、多语种按序回退与共享字形度量规格

- **文档路径**：`docs/designs/canvas-font-assets.md`
- **关联任务**：`task_3a05551e`
- **状态**：Approved Specification（供程序实现、界面走查与批次验收执行）
- **上游对齐基线**：`scripts/check-arch.py` · `scripts/check-frost-asset-meta.py` · `crates/me-base` · `crates/me-project` · `crates/me-asset` · `crates/me-ui/src/{text.rs, text_edit.rs}` · `crates/me-gpu/src/glyph_atlas.rs` · `crates/me-scene/src/{canvas.rs, format.rs, canvas_transaction.rs}` · `crates/me-ui-bridge/src/{canvas_draw.rs, canvas_content_fit.rs, canvas_input_field.rs}` · `docs/designs/canvas-content-fit.md` · `docs/designs/webgpu-player-build.md`
- **写作准则**：ASD-STE100（主动语态、单一职责短句、术语一致、零歧义）

---

## 0. 设计目标与跨子系统统一口径

本规格基于 `UiText` 共享测量与四阶段自适应布局管线，定义 Canvas 2D 项目的字体资产直导格式、稳定 `AssetGuid` 双键身份、工程默认字体栈与组件局部覆写、确定性按序多语种回退、混排行高与基线锚定、缺字（`.notdef`）与缺字体诊断、三级缓存同帧热刷新、独立打包门禁，以及零版权风险可分发中英文子集夹具与数学真值。

全篇强制执行以下六项跨章统一约定：
1. **双域 `FontSystem` 物理隔离**：`TextEngine` 内部拆分为编辑器外壳域（`editor_font_system`，保留宿主 OS 字体与 `lucide.ttf`）与游戏 Canvas 域（`canvas_font_system`，在 `allow_system_fallback == false` 下使用空 `fontdb::Database` + `CanvasIsolatedFallback` 封死跨面漫游，实现 Windows / Linux / Web 三端 100% 确定性一致）。
2. **纯离线纯 Rust 解析**：复用 `Cargo.lock` 已锁定的 `ttf-parser = "0.25.1"`、`cosmic-text = "0.19.0"` 与 `unicode-segmentation = "1.13.3"`，严禁引入 C/FFI `*-sys` 依赖，严禁向 `ECS_FORBIDDEN_CRATES` 或 `NO_SERDE_JSON_CRATES` 引入违规依赖。
3. **三级有效回退链与垫底边界**：当用户有效字体链 $C_{\text{user}}$ 非空且 `allow_system_fallback == false` 时，未命中码位直接落入 `.notdef` 并记录单次去重 `MissingGlyphDiagnostic`；仅当 $C_{\text{user}}$ 为空（未配置或全部字体资产失效）时启用内嵌最小 ASCII 兜底字体 `EngineBuiltinSans`，确保旧工程零回归与新工程确定性缺字检出互不干扰。
4. **`.notdef` 几何与推进宽单一真值**：优先采用主字面 $F_0$ 合法非空的 `GlyphId(0)` 矢量轮廓；若 $F_0$ 的 `GlyphId(0)` 宽度为 `0` 或无轮廓（或无有效字面），绑定内置 `TOFU_SENTINEL_TTF`（`units_per_em = 1000`，`advance_width = 500` 即 `0.50 * font_size`，外框 `[50, 0]..[450, 800]`，内孔 `[150, 100]..[350, 700]`），保证测量、折行、渲染与 `UiInputField` 光标跨越完全一致。
5. **三级缓存同帧原子失效**：字体重导入、缺失资产恢复或 `ProjectFontSettings` 变更时，单调递增 `registry_epoch`，同帧清空 `LayoutKey::Canvas`、重置 `canvas_swash_cache` 与 `glyph_cache`，并调用新增的 `GlyphAtlas::reset(&gpu)` 同时清零分配器与 GPU `Rgba8Unorm` 纹素，消除线性采样边缘残影。
6. **单文件行数门禁**：严守 `scripts/check-arch.py` 的 `<= 600` 行软上限；`crates/me-ui/src/text.rs`（现 587 行）与 `crates/me-scene/src/format.rs`（现 728 行）禁止继续膨胀，新增逻辑全部拆入独立子模块。

---

## 1. 字体资产支持格式、稳定 GUID 身份、工程默认字体栈与 `UiText` 局部覆写契约

### 1.1 跨 Crate 模块切分总表

保持单向无环依赖 `me-base -> me-project -> me-asset -> me-scene -> me-ui-bridge -> me-editor / me-player / me-cli`（`me-ui` 仅依赖 `me-base`、`me-platform`、`me-gpu`）：

| Crate | 新增／修改模块路径 | 行数预算 | 核心职责边界 |
| :--- | :--- | :---: | :--- |
| `me-base` | 新增 `src/font_ref.rs`；修改 `src/lib.rs` | `<= 120` 行 | 定义跨工程配置、场景归档与 UI 内核共用的 `FontAssetRef`、`FontFaceKey { guid, face_index }` 与 `MAX_FALLBACK_FONTS = 16` |
| `me-project` | 新增 `src/font_settings.rs`；修改 `src/lib.rs`、`Cargo.toml` | `<= 240` 行 | 定义 `ProjectFontSettings`（`ProjectSettings/FontSettings.ron`）、`legacy_default()` 与 `default()` 四态真值、保序去重与 `atomic_ron` 落盘 |
| `me-asset` | 新增 `src/{font.rs, font_index.rs, font_fixture_builder.rs}`；修改 `src/{meta.rs, lib.rs}`、`Cargo.toml` | 各新文件 `<= 380` 行 | 新增 `ImporterKind::Font`、`FontImportSettings`、`FontSummary`、`FontImportError`、`FontAssetIndex`（支持磁盘 `scan` 与 Web `from_vfs`）、`OS/2.fsType` 校验与测试夹具构造器 |
| `me-gpu` | 修改 `src/glyph_atlas.rs` | `<= 200` 行 | 为动态图集纹理添加 `RENDER_ATTACHMENT` 用途，保留 `clear()` 并新增清零 GPU 纹素的 `reset(&mut self, gpu: &GpuDevice)` |
| `me-ui` | 新增 `src/{canvas_font.rs, font_fallback.rs}`；微调 `src/{text.rs, lib.rs}` | 新文件 `<= 400` 行；`text.rs < 595` 行 | 双域 `FontSystem` 隔离、`CanvasFontCatalog`、`FontCodepointMap`、逐簇回退切分 `segment_fallback_spans`、尾随换行修正、`TOFU_SENTINEL_TTF` 与 `MissingGlyphDiagnostic` |
| `me-scene` | 新增 `src/format/{font.rs, font_tests.rs}`、`src/format/legacy/v{N}.rs`；微调 `src/canvas.rs`、`src/format.rs`（净增 `<= 4` 行） | 新文件各 `<= 260` 行 | 扩展 `UiText { font, fallback_fonts }`；推进 `MSCENE{N} -> MSCENE{N+1}`（当前基线 `16 -> 17`）并保留历史无损升级；复用 `CanvasComponentEdit::Text` 单笔撤销 |
| `me-ui-bridge` | 修改 `src/{canvas_draw.rs, canvas_input_field.rs, canvas_content_fit.rs}` | 各 `<= 520` 行 | 消除 `CanvasInputFields` 私有 `TextEngine`，使 Pass 1、Pass 3、`UiText`、`UiDropdown` 与 `UiInputField`（正文／占位符／IME／光标／密码圆点探测）100% 共享同一 `TextEngine` 与 `Arc<CachedLayout>` |
| `me-editor` | 新增 `src/{font_settings_ui.rs, inspector_font_ui.rs, font_importer.rs, font_watcher.rs, headless_font_assets.rs}` | 各 `<= 360` 行 | 实现 `Project Settings > Text & Fonts`、`UiText` 字体栈检视与调序、Font Importer（`Draft + Revert / Apply` + 预览）、防半写热重导入及 `--verify-canvas-font-assets` |
| `me-cli` | 新增 `src/font_pack.rs`；微调 `src/{cook.rs, build_cmd.rs, export.rs}` | 新文件 `<= 280` 行 | 四源字体依赖闭包扫描、`OS/2.fsType` 嵌入许可门禁、Windows 与 `web-wasm` 独立包字体及 `.meta` 落盘 |
| `scripts` | 修改 `scripts/check-frost-asset-meta.py` | `<= 160` 行 | 将 `.ttf`、`.otf`、`.ttc`、`.otc` 纳入 `samples/frostbound-realms/Assets/` 与原生 `assets/` 侧车配对及孤立 `.meta` 检查 |

---

### 1.2 支持字体格式、拒绝边界与确定性导入错误码

#### 1.2.1 原生直导模型与准入格式矩阵

工程资产目录下的 `.ttf`、`.otf`、`.ttc`、`.otc`（ASCII 大小写不敏感）常规文件直接映射为 `ImporterKind::Font`，配对侧车固定为 `<asset_path>.meta`。硬性容量上限为：
- 单字体文件上限：`MAX_FONT_ASSET_BYTES = 64 * 1024 * 1024`（`64 MiB`，读取字节前先由 `symlink_metadata` 拒绝重解析点与超限文件）；
- 单集合最大字面数：`MAX_FONT_COLLECTION_FACES = 256`。

| 格式类别 | 允许扩展名 | 首部 4 字节魔数（Big-Endian） | `num_faces` 与 `face_index` 约束 | 必需 SFNT 核心表与轮廓表约束 |
| :--- | :--- | :--- | :--- | :--- |
| **TrueType 静态／可变矢量轮廓** | `.ttf`, `.otf` | `0x00010000` 或 `b"true"` | `num_faces == 1`；仅允许 `face_index == 0` | 必含 `head`、`hhea`、`maxp`、`cmap` 及 `glyf` + `loca`（或 `CFF2`）；`glyph_count >= 1`；`units_per_em ∈ 16..=16384` |
| **OpenType CFF / CFF2 矢量轮廓** | `.otf`, `.ttf` | `b"OTTO"` | `num_faces == 1`；仅允许 `face_index == 0` | 必含 `head`、`hhea`、`maxp`、`cmap` 及 `CFF ` 或 `CFF2`；`glyph_count >= 1`；`units_per_em ∈ 16..=16384` |
| **OpenType Font Collection 集合** | `.ttc`, `.otc` | `b"ttcf"`（主版本 `1` 或 `2`） | `num_faces ∈ 1..=256`，偏移表不越界；要求 `face_index < num_faces` | 所选 `face_index` 子字面完整满足上述 TrueType 或 CFF/CFF2 矢量轮廓约束 |

- 单字面 `.ttf` / `.otf` 允许互装单字面 SFNT 魔数，但**单字面扩展名与集合魔数 `b"ttcf"` 严禁混穿**。含 `fvar` 表的可变矢量字体合法准入，首版按默认实例轴坐标光栅化。

#### 1.2.2 短路校验顺序与确定性错误码表（`FontImportError`）

导入失败时严禁创建孤立 `.meta` 或写入半成品缓存，按序号 `1 -> 8` 严格短路判定：

| 求值序 | 异常输入场景 | 触发条件 | 错误码 (`code()`) |
| :---: | :--- | :--- | :--- |
| **1** | 非受支持字体后缀 | `.woff`、`.woff2`、`.fon`、`.fnt`、`.eot`、`.bdf`、`.pcf`、`.pfb`、`.dfont`、`.svg` 等 | `UnsupportedFontFormat` |
| **2** | 文件体积超 `64 MiB` | `metadata.len() > 67_108_864` | `FontFileTooLarge` |
| **3** | 空文件或短于 12 字节 | `bytes.len() < 12` | `CorruptFontData` |
| **4** | 伪装后缀的网页／位图／Type1 字体 | 头部命中 `b"wOFF"`、`b"wOF2"`、`b"MZ"`、PostScript Type 1、`b"STARTFONT"`、`b"\x01fcp"` 或 EOT `"LP"` | `UnsupportedFontFormat` |
| **5** | 单字面与集合后缀／魔数错配 | `.ttf/.otf` 装 `b"ttcf"`，或 `.ttc/.otc` 装单字面魔数 | `UnsupportedFontFormat` |
| **6** | 未知魔数或畸形 TTC 头部 | 非法 4 字节头，或 `ttcf` 版本非 `1\|2`、`num_faces == 0`、`num_faces > 256`、目录偏移越界 | `CorruptFontData` |
| **7** | 字面索引越界 | `face_index >= num_faces`（含单字面设 `face_index >= 1`） | `FaceIndexOutOfBounds` |
| **8** | SFNT 表损坏或纯位图无矢量轮廓 | `ttf_parser::Face::parse` 失败、缺 `cmap`、`glyph_count == 0`、`units_per_em` 越界报 `CorruptFontData`；同时缺 `glyf`、`CFF `、`CFF2`（如纯 `CBDT`/`sbix`/`EBDT` 位图字体）报 `UnsupportedFontFormat` | `CorruptFontData` / `UnsupportedFontFormat` |

---

### 1.3 `.meta` 稳定身份、`FontImportSettings` 与只读 `FontSummary`

1. **侧车扩展（`ASSET_META_SCHEMA_VERSION = 2`）**：
   - `ImporterKind` 新增 `Font`；`AssetMeta` 新增 `#[serde(default, skip_serializing_if = "FontImportSettings::is_default")] pub font: FontImportSettings`（含 `pub face_index: u32`，默认 `0` 省略序列化，仓库既有 `.meta` 重存 **0 字节变化**）。
   - 重命名、跨目录移动或修改 `face_index` 点击 `Apply` 时，**`meta.guid` 100% 保持不变**；兼容 v1 JSON 侧车无损继承 UUID。
2. **即时提取只读摘要 `FontSummary`**（不落盘至 `.meta`，防同名覆盖替换字体文件后元数据失步）：
   - 提取 `family_name`（优先 `name` ID 16，次选 ID 1；优先 `language_id` `0x0409` / `0x0000` Unicode 记录，未命中回退文件主干名）、`postscript_name`（ID 6）、`weight`（`1..=1000`）、`style`（`Normal | Italic | Oblique`）、`units_per_em`、`ascender`、`descender`、`line_gap`、`glyph_count`、`face_index`、`num_faces`、`outline_kind` 及 `fs_type: u16`。

---

### 1.4 双键引用 `FontAssetRef`、工程配置 `ProjectFontSettings` 与 `UiText` 覆写契约

#### 1.4.1 `FontAssetRef` 与 `FontAssetIndex::resolve` 优先级

```rust
#[derive(Clone, Debug, Default, Eq, PartialEq, Hash, Ord, PartialOrd, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[rkyv(compare(PartialEq), derive(Debug))]
pub struct FontAssetRef {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub guid: Option<AssetGuid>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub path: String,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash, Ord, PartialOrd, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[rkyv(compare(PartialEq), derive(Debug))]
pub struct FontFaceKey {
    pub guid: AssetGuid,
    pub face_index: u32,
}
```

- **解析顺序**：
  1. `guid == Some(g)`（非零）优先查 `FontAssetIndex.by_guid`：唯一命中直接返回（即使文件已移至新目录，加载期保持 `scene_dirty == false`）；若工程内多份 `.meta` 冲突同 GUID，返回 `DuplicateGuid` 拒绝随机猜测。
  2. `guid == None` 时按规范化工程内相对 `path`（拦截 `..`、盘符与重解析点）匹配。
  3. **防张冠李戴（`GuidConflict`）**：若 `guid == Some(expected)` 未在 `by_guid` 命中，而 `path` 处存在另一份 `actual != expected` 的字体文件，严格返回 `GuidConflict` 并按失效槽跳过，**严禁静默绑错字体或覆写作者 GUID**。

#### 1.4.2 工程默认配置 `ProjectSettings/FontSettings.ron` 与 `allow_system_fallback` 四态真值

```rust
pub const PROJECT_FONT_SETTINGS_REL_PATH: &str = "ProjectSettings/FontSettings.ron";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectFontSettings {
    #[serde(default = "default_schema_v1")]
    pub schema_version: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_font: Option<FontAssetRef>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fallback_fonts: Vec<FontAssetRef>,
    #[serde(default)]
    pub allow_system_fallback: bool,
}
```

| 配置状态 | 加载方式与磁盘行为 | `allow_system_fallback` | 跨平台行为契约 |
| :--- | :--- | :---: | :--- |
| **状态 A：旧工程（文件不存在）** | `legacy_default()` 纯内存合成，**零磁盘写入** | **`true`** | 保持宿主默认无衬线链与系统回退，既有 20+ 套 Canvas 场景 **100% 零像素回归** |
| **状态 B：新建／首次保存字体设置** | `atomic_ron` 写入 `ProjectSettings/FontSettings.ron` | **`false`**（默认） | 物理隔离禁用宿主 OS 字库；未覆盖码位在全平台一致渲染 `.notdef` 并发出缺字诊断 |
| **状态 C：显式开启系统回退** | 文件显式设 `allow_system_fallback: true` | **`true`** | 工程字体栈优先，末级在桌面端回退 OS 字库（UI 显示跨端外观差异提示） |
| **状态 D：配置文件语法或版本损坏** | Editor/Player 告警并内存降级保留原文件；**`me-cli build` 直接报错阻断** | 开发态 `true` | 防止手改错误覆写文件，同时阻断带病打包 |

#### 1.4.3 `UiText` 局部覆写与复合控件（`UiInputField` / `UiDropdown` / `ContentSizeFitter`）继承契约

- `UiText` 新增 `pub font: Option<FontAssetRef>` 与 `pub fallback_fonts: Vec<FontAssetRef>`（默认 `(None, [])` 省略 RON 序列化；单列表上限 `MAX_FALLBACK_FONTS = 16`）。
- **`UiInputField` 零冗余字段完整复用**：不新增组件字段，直接由 `text_entity` 的 `Chain(text_entity.UiText)` 统一支配输入正文、IME 预编辑串与下划线、光标与框选几何（消除硬编码 `FontKind::Sans` 偏移）及密码圆点探针（栈内支持 `'•'` `U+2022` 则用 `'•'`，否则自动回退 ASCII `'*'`）；`placeholder_entity` 独立消费其自身 `UiText` 字体链。

#### 1.4.4 三级有效字体回退链合成公式

$$\text{Chain}(\text{UiText}) = [\text{UiText.font}] \oplus \text{UiText.fallback\_fonts} \oplus [\text{Project.default\_font}] \oplus \text{Project.fallback\_fonts} \oplus \text{EngineFallback}$$

- 保序去重算子 $\oplus$ 按顺序扫描四段用户候选引用：跳过空槽与解析失效项（失效项记录单次 `MissingFontAssetDiagnostic`），对解析成功的 `FontFaceKey(guid, face_index)` 按**首次出现位置保序去重**得到 $C_{\text{user}}$。
- 末尾拼接规则：
  - 当 `allow_system_fallback == false` 且 $C_{\text{user}} \neq \varnothing$ 时，不追加任何额外字库，未覆盖可见码位直接进入 `.notdef`；
  - 当 `allow_system_fallback == false` 且 $C_{\text{user}} == \varnothing$ 时，以 `[EngineBuiltinSans]`（内嵌最小 CC0 ASCII 字面）垫底后再接 `.notdef`；
  - 当 `allow_system_fallback == true` 时，在 $C_{\text{user}}$ 之后拼接宿主系统字体回退与 `EngineBuiltinSans`。

---

## 2. 共享字形按序回退求解、行高与混排折行度量、缺字诊断及三级缓存失效契约

### 2.1 `CanvasFontCatalog` 零系统字体防漫游机制

针对 `cosmic-text 0.19.0` 内部机制，确定性模式下的 `canvas_font_system` 强制执行三重隔离：
1. 以空 `fontdb::Database::new()` 配合自定义 `CanvasIsolatedFallback` 调用 `FontSystem::new_with_locale_and_db_and_fallback("en-US", db, CanvasIsolatedFallback)`（禁止调用会自动扫描 `C:\Windows\Fonts` 的 `FontSystem::new_with_fonts`）。
2. 每个有效字面通过 `db.push_face_info` 单独注册选定的 `index: face_index`，赋予唯一合成族名 `"__me_canvas_face_{slot}"` 与禁漫游标签 `"__me_canvas_no_roam"`，并在构造 `Attrs` 时同步填入该字面真实的 `(weight, style, stretch)`，消除粗体／窄体字面因 `font_weight_diff != 0` 匹配失败。
3. `CanvasIsolatedFallback::forbidden_fallback()` 返回 `&["__me_canvas_no_roam"]`，封死 `FontFallbackIter` 的 `other_i` 全库漫游循环，确保实体 A 绝不会偷借实体 B 加载的字体。

---

### 2.2 确定性按序逐簇回退算法（`segment_fallback_spans`）

1. **码位预索引（`FontCodepointMap`）**：注册字面时通过 `ttf_parser` 提取 `ascii_mask: [u64; 2]`、排序合并区间 `non_ascii_ranges: Box<[(u32, u32)]>` 与变体序列对 `variation_pairs`；仅当 `glyph_index(ch)` 返回 `Some(gid)` 且 **`gid != 0`** 时视为支持该字符。
2. **UAX #29 扩展字素簇四类裁决**：
   - **换行与格式控制符**（`\n`、`\r\n`、`ZWSP`、`ZWNJ`、孤立 `ZWJ`、`BOM`、变体选择符）：继承前序相邻簇绑定，**不拆断连续 Span、不画 `.notdef`、不报缺字诊断**。
   - **空白与制表符**（`' '`、`'\t'`、`U+00A0`、全角空格 `U+3000`）：按序取首个含该空白字形的 $F_k$（如拉丁主字体不含 `U+3000` 时落入中文回退字体获得 `1.0 em` 全角推进宽），均无时使用空格宽度保底，**永不画可见 `.notdef` 框、永不报缺字诊断**。
   - **基字符 + 组合附加符号／变体选择符簇**：严禁拆散基字符与 Combining Marks；优先取整簇全覆盖的首个 $F_k$（Tier 1），次取覆盖基字符 $c_0$ 的首个 $F_k$（Tier 2），整链均不含 $c_0$ 时判定为缺字（`.notdef`）。
   - **ZWJ 连接簇与国旗簇**：优先将整簇（含 `U+200D`）绑定至覆盖全部可见标量的首个 $F_k$ 以保持连字塑形；整链未命中时按可见标量落入 `.notdef`。
3. **连续同绑定合并与 `set_rich_text` 尾随换行修正**：
   - 相邻同绑定字素簇合并为单个连续 `(&str, Attrs)`，完整保留拉丁词内 `kern` 与 `liga`。
   - 调用 `Buffer::set_rich_text` 后执行 `fixup_rich_text_line_endings`：写回每行真实 `LineEnding`（`CrLf` / `Lf` / `Cr`），并在文本以 `\n` 或 `\r` 结尾时补齐末尾空 `BufferLine`，使尾随空行与 `\r\n` 标量偏移同 `set_text` 100% 全等。

---

### 2.3 缺字（`.notdef`）确定性几何与单次去重诊断

1. **主字面 `.notdef` 与内置 `TOFU_SENTINEL_TTF` 统一几何契约**：
   - 若主字面 $F_0$ 的 `GlyphId(0)` 同时满足 `advance_width > 0` 且拥有非空可缩放轮廓，缺失簇使用该字面的原生轮廓和推进宽。FA-05 固定使用 `MeTestLatin #0` 主字面，其缺字形为空心框、在 `20 px` 字号下推进 `10 px`。
   - 若 $F_0$ 的 `GlyphId(0)` 宽度为 `0` 或无轮廓（或无有效字面），绑定内置 `TOFU_SENTINEL_TTF`：固定 `units_per_em = 1000`，`ascent = 800`，`descent = -200`，**`advance_width = 500`（即 `0.50 * font_size`）**，双轮廓空心方框外框 `[50, 0]..[450, 800]`、内孔 `[150, 100]..[350, 700]`。
   - 每个缺失可见 Unicode 标量均拥有严格正宽度 `CharSpan`，在 `UiInputField` 中支持鼠标左右半侧点击落点、`ArrowLeft / ArrowRight` 跨越、框选与 `Backspace / Delete` 单标量删除。
2. **`MissingGlyphDiagnostic` 单次去重**：
   - 结构包含 `{ entity_or_context, entity_bits, font_stack_hash, codepoint, char_repr, tried_fonts }`。
   - 在当前 `CanvasFontCatalog` 纪元内按 **`(font_stack_hash, codepoint)`** 去重：首次出现输出 **唯一 1 条** 结构化告警，后续稳态重绘或多组件同栈共享该缺字时 **0 日志分配、零刷屏**；字体热更新递增 `registry_epoch` 后重新开放首报。

---

### 2.4 行高锁定、混排主字体基线锚定与三路缓存共享

1. **行高公式**：
   - 普通文本（`edit == false`）：$\text{line\_height} = \max\big(\text{font\_size} \times \max(\text{line\_height\_scale}, 0.5),\; \text{font\_size} + 2.0\big)$；空串高 `0.0`，非空 $N$ 行总高 $N \times \text{line\_height}$。
   - 编辑文本（`edit == true`）：$\text{line\_height}_{\text{edit}} = \max\big(\text{font\_size} \times \max(\text{line\_height\_scale}, 0.01),\; 1.0\big)$；空串 `N = 1`。
2. **主字体 $F_0$ 基线锚定公式（消除单字中文混入基线跳变）**：
   设首字体 $F_0$ 归一化上沿 $a_0 = \max(F_0.\text{ascent}, 0) / \text{upem}_0$、正下沿 $d_0 = \max(-F_0.\text{descent}, 0) / \text{upem}_0$，第 $i$ 视觉行固定为：
   $$\text{line\_top}_i = i \times \text{line\_height}, \qquad \text{baseline}_i = \text{line\_top}_i + \frac{\text{line\_height} - (a_0 + d_0) \times \text{font\_size}}{2.0} + a_0 \times \text{font\_size}$$
   同行拉丁主字体、CJK 回退字体与 `.notdef` 框严格对齐同一 $\text{baseline}_i$，增删中文字符时同行英文垂直跳变为 **`0.0 px`**。
3. **三路 `LayoutKey::Canvas` 100% 共享**：
   - `LayoutKey::Canvas` 以 `(text, canonical_bits(font_size), canonical_bits(max_width), canonical_bits(line_height), font_stack_id, registry_epoch, wrap, edit)` 为键；
   - 测量、绘制与输入几何从同一帧字体解析快照取栈。等价键在缓存驻留期间复用同一 `Arc<CachedLayout>`，可用 `Arc::ptr_eq` 验证。无宽约束的首选宽度与定宽折行的实际行宽分别查询，`preferred_w` 取未折行宽度，`preferred_h` 取指定宽度下的行数乘行高。编辑态的光标、选区、IME 与绘制使用相同编辑键，密码框以掩码字形参与度量。
   - 基线 `746624d` 的 `me-ui/src/text.rs` 已有 `shape_canvas_cached`，接线覆盖 `me-ui-bridge` 的 `canvas_content_fit.rs`、`canvas_draw.rs`、`canvas_input_field.rs`，以及 Editor 的 `canvas_scene_camera.rs`、`canvas_clip_ghost.rs` 和 Game／Player 共享绘制路径。保留旧项目缺省字体行为及 Editor 外壳文字字体。

---

### 2.5 三级缓存精确失效矩阵与 `GlyphAtlas::reset`

| 变更事件 | `registry_epoch` | `layout_cache` | `canvas_swash_cache` & `glyph_cache` | `GlyphAtlas` | 同帧联动行为 |
| :--- | :---: | :--- | :--- | :--- | :--- |
| **① 字体重导入／字节替换／`.meta` `face_index` Apply** | **`+1`** | 清空 `LayoutKey::Canvas` | 重置 `canvas_swash_cache` + 清空 `glyph_cache` + 清空缺字去重表 | 调用 **`atlas.reset(&gpu)`**（清零分配器与 GPU 透明纹素） | 同帧重跑五阶段布局（含 `ContentSizeFitter` + `ScrollRect` 钳制 + 输入框光标）并重绘 |
| **② 缺失字体资产放回磁盘恢复** | **`+1`** | 清空 `LayoutKey::Canvas` | 同上 | 调用 **`atlas.reset(&gpu)`** | 同帧自动纳入恢复字面并刷新布局与像素 |
| **③ `ProjectFontSettings` 修改或撤销** | **`+1`** | 清空 `LayoutKey::Canvas` | 同上 | 调用 **`atlas.reset(&gpu)`** | 同帧全局重算继承实体栈 ID 并重绘 |
| **④ 单个 `UiText` 局部 `font` / `fallback_fonts` 修改** | 不变 | 不清全局（仅该实体生成新 `font_stack_id` 自然建新项） | 不清空（跨栈复用已光栅化字形） | 不重置（增量上传新字形） | 当帧常规重算该节点布局与绘制 |

- **Frame Debugger 快照隔离**：`GlyphAtlas::reset(&gpu)` 对 `allocator.is_none()` 的冻结回放图集安全空操作，保留无参 `clear()` 兼容既有快照单测。

---

## 3. 场景归档迁移、缺失降级恢复、热重导入、Editor 检视事务与双端打包契约

### 3.1 场景归档版本迁移与旧场景零回归（`MSCENE{N} -> MSCENE{N+1}`）

1. **零膨胀拆分 `crates/me-scene/src/format/font.rs`**：
   - 归一化规则：将 `guid == Some(AssetGuid::ZERO)` 折算为 `None`；将非空 `path` 中的 `\` 转为 `/`；`UiText.font` 为空引用时归一化为 `None`；`fallback_fonts.len() > MAX_FALLBACK_FONTS (16)` 时截断至前 `16` 项并输出单次 `FallbackFontLimitExceeded` 警告。
   - `crates/me-scene/src/format.rs` 仅新增模块声明与一行 `normalize_ui_text_fonts` 调用，净增不超过 `4` 行。
2. **前序二进制布局无损升级**：
   - 以实际合入时的 `SCENE_SCHEMA_VERSION = N` 为准，冻结前序二进制布局，迁移时填充 `font: None, fallback_fonts: Vec::new()`，魔数推进至 `MSCENE{N+1}`。基线 `746624d` 为 `MSCENE24`，回归保留当前及 `MSCENE22/23` 历史读取见证。
   - `PrefabAsset`（`.prefab.ron`）、`SceneSubtree`（复制粘贴）与 `capture_scene_snapshot`（Play／Stop 快照）复用同一 `SerializedUiText` 完整保留字体链。
   - 未绑定局部字体的 `UiText` 在保存 `.mscene.ron` 时省略 `font` 与 `fallback_fonts` 键，旧工程只读打开保持 `scene_dirty == false` 且不自动创建 `ProjectSettings/FontSettings.ron`。

---

### 3.2 七类字体资产失效顺延降级与当帧恢复状态表

任何槽位引用异常均**严禁中断场景或 Prefab 加载，严禁覆写或清空作者 `FontAssetRef { guid, path }`**，在同一 `registry_epoch` 内按 `(epoch, scope, guid, path, issue)` 严格单次去重输出 `MissingFontAssetDiagnostic`：

| `FontAssetIssue` | 触发条件 | 排版与渲染顺延行为 | 修复动作与当帧自动恢复 |
| :--- | :--- | :--- | :--- |
| `FileMissing` | `guid` 未命中且规范化 `path` 文件不存在 | 跳过该槽位顺延下一顺位字体；保存场景仍原样保留 `guid` 与 `path` | 放回原文件与 `.meta`（含移入新子目录按 GUID 命中）后递增 `registry_epoch` **当帧**恢复 |
| `SidecarMissing` / `SidecarInvalid` | 字体文件存在但缺 `.meta`、RON 损坏或 `importer != Font` | Editor 自动为合法新字体补建 `.meta`；损坏 `.meta` 跳过该槽顺延 | 修复 `.meta` 或点击 `Reimport` 后当帧恢复 |
| `GuidConflict` | `guid == Some(G1)` 未命中，但 `path` 处存在 `G2 != G1` 的字体 | 拒绝误绑错字体，跳过该槽顺延；Inspector 提供显式 `Rebind` 按钮 | 放回原 `G1` 字体或点击 `Rebind`（走单笔撤销事务）后当帧恢复 |
| `DuplicateGuid` | 工程内多份 `.meta` 声明同一 `AssetGuid` | 拒绝歧义解析，跳过该槽顺延（`me-cli build` 阻断报错） | 清理重复副本 `.meta` 后当帧恢复 |
| `CorruptFontBinary` | `0 B`、超 `64 MiB`、非法魔数或 SFNT 核心表损坏 | `ttf-parser` 安全捕获错误，跳过该槽顺延，绝不 `panic!` | 用完好字体覆盖同名文件触发热重导入当帧恢复 |
| `FaceIndexOutOfBounds` | `.meta` 中 `face_index >= num_faces` | 跳过该槽顺延；Font Importer 高亮越界索引 | 将 `Face Index` 改回 `0..num_faces-1` 并点 `Apply` 当帧恢复 |
| `AllChainExhausted` | 整条链全部失效且 `allow_system_fallback == false` | 自动启用 `EngineBuiltinSans`（基础 ASCII）+ `TOFU_SENTINEL_TTF` 垫底 | 文字不消失、行高不坍缩、`UiInputField` 光标与编辑 100% 持续可用 |

---

### 3.3 单帧 7 步原子热重导入契约（Hot Reimport）

1. **防半写守卫**：监视器按 `(blake3_hash, FontImportSettings)` 合并重复通知，相同输入保持纪元不变。写锁或瞬时空／截断文件按 `50 ms × 6` 退避，期间继续使用上次发布的字形和度量。重试完成后在首个可发布帧提交有效字面或失效回退。Inspector `Apply` 同步校验，失败保留旧侧车与已发布状态。
2. **帧首 7 步原子刷新顺序**（早于 `CanvasFrame::rebuild` 与 `render_frame`，同一变更只发布一次纪元）：
   - **Step 1**：读取完整字节并执行 §1.2 预检（若 `Apply` 校验失败则拒绝改写 `.meta` 并保留内存旧字面；若外部文件损坏则转入 `CorruptFontBinary` 降级）；
   - **Step 2**：构建新纪元 `Arc<CanvasFontCatalog>`（`registry_epoch + 1`），更新 `FontCodepointMap` 与 `canvas_font_system`；
   - **Step 3**：清空历史 `MissingGlyphDiagnostic` 与 `MissingFontAssetDiagnostic` 去重集；
   - **Step 4**：清空 `TextEngine` 的 `LayoutKey::Canvas` 条目、重置 `canvas_swash_cache` 并清空 `glyph_cache`；
   - **Step 5**：调用 **`GlyphAtlas::reset(&gpu)`** 原地重置分配器并将 GPU 图集纹理清零为透明 `[0, 0, 0, 0]`（不触碰 Frame Debugger 冻结快照纹理）；
   - **Step 6**：同帧强制重跑五阶段 `CanvasFrame::rebuild`（同步刷新水平／垂直 `ContentSizeFitter`、父级 `UiLayoutGroup`、`ScrollRect` 滚动钳制及聚焦 `UiInputField` 光标选区几何，且不置脏 `scene_dirty`）；
   - **Step 7**：同帧上传新字形纹素并提交绘制，实现**文件替换或点击 `Apply` 当帧即见最终折行与像素**。

---

### 3.4 Editor 检视面板与 `TransactionLog` 单事务撤销契约

1. **三大编辑器交互入口**：
   - **`Edit > Project Settings... > Text & Fonts`**（`font_settings_ui.rs`）：管理 `default_font`、`fallback_fonts` 有序列表（增删／上下调序／定位）与 `allow_system_fallback` 开关；仅打开浏览零写盘，修改时经 `atomic_ron` 落盘并同帧刷新全视口。
   - **`UiText` Inspector 字体栈控件**（`inspector_font_ui.rs`）：提供主字体选择器 `UiTextFontPickBtn`（支持重置 `None (Project Default)`、拖放绑定与缺失告警提示）及有序列表 `Fallback Fonts (0..16)`（`+`、`↑`、`↓`、`×`、`Locate`，适配 `200 px` 窄栏省略不挤出按钮）。
   - **Font Importer 资产检视器**（`font_importer.rs`）：采用 `FontImportDraft + Revert / Apply` 非破坏范式，提供 `.ttc/.otc` `Collection Face` 下拉选择、只读度量／字符覆盖率／`OS/2.fsType` 许可徽章，以及 `14 / 22 / 32 px` 中英文实时预览窗。
2. **原子撤销／重做保证**：所有 `UiText` 字体改动统一经 `SceneOp::SetCanvasComponent(CanvasComponentEdit::Text)` 提交 `TransactionLog`：
   - 点击 `↑` / `↓` 调换回退槽顺序提交为**单笔 `swap` 事务**（`1` 次 `Ctrl+Z` 即还原顺序并当帧重排）；
   - 重复选择相同字体返回 `NOOP_TRANSACTION_ID`，不污染 `redo_stack` 与 `scene_dirty`；
   - `Play -> Stop` 100% 还原进入 `Play` 前的作者字体链、脏标与撤销栈。

---

### 3.5 `me-cli cook` 与 `me-cli build` 双端独立分发打包契约

1. **引用闭包扫描（`crates/me-cli/src/font_pack.rs`）**：
   扫描工程主槽、工程回退槽、启用场景内所有 `UiText`（含非激活实体）以及所有 `.prefab.ron` 内 `UiText`。按 §1.4.1 解析后按规范化项目相对路径去重，字体与侧车一并入包。宿主系统字体和未引用字体不入包。闭包独立子夹具应包含工程设置、非激活实体、仅 Prefab 引用与游离字体的见证项，各项须能从清单追溯到引用来源。
2. **构建期严格预检与 `OS/2.fsType` 嵌入许可门禁**：
   - 任一被引用字体命中重解析点越界、文件或 `.meta` 缺失、`GuidConflict`、`DuplicateGuid`、二进制损坏或 `face_index >= num_faces` 时，`me-cli build` 立即销毁 `StagingDir` 报错阻断；
   - **嵌入许可门禁**：解析 `OS/2.fsType`，当 `(fs_type & 0x000F) == 0x0002`（Restricted License Embedding）或 `(fs_type & 0x0200) != 0`（Bitmap-only）时，`me-cli build` 以错误码 `FontEmbeddingRestricted` 阻断独立打包，防止误分发受限商业系统字库。
3. **双端输出载荷对齐**：
   - **Windows（`--target windows`）**：原路径 1:1 拷入被引用字体及其 `.meta` 侧车（保留 `AssetGuid` 与 `face_index`）和可选 `ProjectSettings/FontSettings.ron`；`build-manifest.ron` 新增 `#[serde(default)] fonts_packaged: usize` 与 `font_bytes: u64`。
   - **WebGPU（`--target web-wasm`，对齐 `docs/designs/webgpu-player-build.md`）**：被引用字体、配对 `.meta` 与可选 `ProjectSettings/FontSettings.ron` 全部以 `required: true, vfs: true` 记入 `mengine-web-manifest.json` 的 `files` 数组（含精确字节长度与 64-hex `blake3`），在 `pkg/me_web_player_bg.wasm` 进入第 `0` 帧渲染前完成并发拉取校验并挂载至 `MemoryMount`（`Vfs`），实现**首帧零 FOUT（零闪烁／零重排跳变）**。

---

## 4. 零版权风险可分发中英文子集字体夹具、数学真值表与双端无窗口验收规程

### 4.1 100% 程序化几何子集字体夹具规格（`assets/canvas-font-assets/`）

#### 4.1.1 版权红线与许可侧车

1. 严禁拷入任何闭源系统字体或其提取子集，严禁提交 MB 级完整字库。
2. `assets/canvas-font-assets/assets/Fonts/` 下全部 4 个字体文件（共 5 个字面）由纯 Rust 确定性构造器 `crates/me-asset/src/font_fixture_builder.rs` 从整数矩形坐标直接合成，单文件严格 **`< 16 KB`**，`OS/2.fsType = 0x0000`（Installable），随附 `FONTS-LICENSE.txt`（`CC0-1.0 / MIT` 双许可声明）。

#### 4.1.2 夹具目录树与固定 `AssetGuid` 配对表

```text
assets/canvas-font-assets/
├── meproject.ron                               # startup_scene: "assets/scenes/Main.mscene.ron"
├── ProjectSettings/
│   └── FontSettings.ron                        # default_font: MeTestLatin, fallback_fonts: [MeTestCjk], allow_system_fallback: false
├── assets/
│   ├── Fonts/
│   │   ├── FONTS-LICENSE.txt
│   │   ├── MeTestLatin.ttf(.meta)              # GUID 4cf7b9cc-372c-478e-8065-63210577aab0 (face_index: 0, ~5.0 KB)
│   │   ├── MeTestCjk.ttf(.meta)                # GUID 87472ece-858e-4ebb-a9c5-0906c2fd58f0 (face_index: 0, ~2.2 KB)
│   │   ├── MeTestCollection.ttc(.meta)         # GUID 4d3a8322-f69b-418f-8259-d7090164f9fc (默认 face_index: 1, ~10.0 KB)
│   │   └── MeTestExtra.ttf(.meta)              # GUID 65433d87-7004-45b2-bdcc-615adbd38881 (face_index: 0, ~5.1 KB)
│   └── scenes/
│       └── Main.mscene.ron(.meta)              # GUID fbdb669b-1b4c-475d-a450-0f5e80ee87a0
└── scripts/
    ├── fa_truth_720p.ron(.meta)                # GUID c98cab86-9cc9-4f36-be7d-812b22f93602
    ├── fa_truth_768p.ron(.meta)                # GUID f91592ac-0250-4dfa-abed-4fd564e6eb77
    └── fa_input_notdef.ron(.meta)              # GUID 8e04bd91-f2f4-4e0b-9141-eb09f8102822
```

#### 4.1.3 四套几何测试字体（5 个字面）的精确度量与防混淆轮廓

全部字面统一 `unitsPerEm = 1000`、`ascent = 800`、`descent = -200`、`lineGap = 0`、`usWeightClass = 400`、`usWidthClass = 5`，无 `kern / GPOS / GSUB` 表。在 `font_size = 20.0` 下 `50 units == 1.0 px` 精确对齐整数像素网格：

| 字体与字面 | 收录码位范围 | 故意排除的测试码位 | `advanceWidth`（`@20px` 宽） | `glyf` 矩形轮廓（`Y-up`）与像素判别特征 |
| :--- | :--- | :--- | :--- | :--- |
| **通用 `.notdef`** (`glyph_id = 0`) | 未映射码位回退 | — | Latin `500` (`10 px`) / Wide `750` (`15 px`) / CJK `1000` (`20 px`) | 外框 `[50, 0]..[adv-50, 800]`，内孔 `[150, 100]..[adv-150, 700]`（**空心豆腐框**：边框亮、中心孔透明） |
| `MeTestLatin.ttf` (`#0`) | 95 个 ASCII (`0x20..=0x7E`) | 全部中文、`'！'`、`'龘'` (`U+9F98`) | `0x20`: `250` (`5 px`)；其余: **`500` (`10 px`)** | `x∈[50,450], y∈[400,800]`（**仅上半部实心块**） |
| `MeTestCjk.ttf` (`#0`) | 精确 32 个简体字与标点：`。中体功回字宽序成按换排文断标测混缺英行认诊试退钮顺题默！，：？` | 全部 ASCII、`'龘'` (`U+9F98`) | 全部固定：**`1000` (`20 px`)** | `x∈[50,950], y∈[-200,300]`（**仅下半部实心块**，与 Latin 垂直零重叠） |
| `MeTestCollection.ttc` (`#0`) | 95 个 ASCII (`0x20..=0x7E`) | 全部中文、`'龘'` | `0x20`: `250` (`5 px`)；其余: **`500` (`10 px`)** | `x∈[50,450], y∈[400,800]`（**上半部标准块**） |
| `MeTestCollection.ttc` (`#1`) | 95 个 ASCII (`0x20..=0x7E`) | 全部中文、`'龘'` | `0x20`: `250` (`5 px`)；其余: **`750` (`15 px`)** | `x∈[50,700], y∈[0,800]`（**上下全贯通实心高块**） |
| `MeTestExtra.ttf` (`#0`) | 共享 `'！'` (`U+FF01`)、`'。'` (`U+3002`) + ASCII (`0x20..=0x7E`) | 全部汉字、`'龘'` (`U+9F98`) | `'！'/'。'`: **`1500` (`30 px`)**；`0x20`: `250` (`5 px`)；ASCII: **`750` (`15 px`)** | `'！'/'。'` 为**上半部超宽块** `y∈[400,800]`；ASCII 为**下半部块** `y∈[-200,300]` |

---

### 4.2 行高、中英混排折行与 FA-01 至 FA-08 精确数学真值表

#### 4.2.1 `"Play 按钮测试 OK"` 在定宽 `85.0 px` 下的断行闭式推导

1. **FA-03 标准状态（`MeTestLatin` 宽 `10 px`）**：
   - 第 0 行容纳 `"Play"` (`40`) + `" "` (`5`) + `"按"` (`20`) + `"钮"` (`20`) = **`85.0 px <= 85.0 px`**；遇 `"测"` (`+20 > 85`) 软断行；
   - 第 1 行容纳 `"测"` (`20`) + `"试"` (`20`) + `" "` (`5`) + `"OK"` (`20`) = **`65.0 px <= 85.0 px`**；
   - 精确产出 **`line_count = 2`**，垂直 `ContentSizeFitter` 高度 **`preferred_height = 2 × 25.0 = 50.0 px`**。
2. **FA-07 宽体热重导入状态（同名覆盖 `MeTestLatin` 为宽 `15 px`）**：
   - 第 0 行容纳 `"Play"` (`60`) + `" "` (`5`) + `"按"` (`20`) = **`85.0 px`**；
   - 第 1 行容纳 `"钮测试"` (`60.0 px`，末尾空格因 `"OK"` `30 px` 溢出自动剥离）；
   - 第 2 行容纳 `"OK"` (`30.0 px`)；
   - 同帧跳变为 **`line_count = 3`**，垂直 `ContentSizeFitter` 高度 **`preferred_height = 3 × 25.0 = 75.0 px`**。

#### 4.2.2 FA-01 至 FA-08 全量定量真值表（背景 `BG = [20, 24, 32]`，前景 `FG = [255, 255, 255]`，`font_size = 20.0`）

| 用例编号 | 目标节点与操作 | 文本与逐行切分 | `lines` / `lh` | `pref_w` / `pref_h` | `target_rect (x, y, w, h)` | 关键像素采样判据 `(x, y) -> RGB` | 诊断断言 |
| :--- | :--- | :--- | :---: | :---: | :---: | :--- | :--- |
| **FA-01a** | `Label_FA01_ProjectDefault` (`scale=1.25`) | `"UI中文Test"` (`100 px`) | `1` / `25.0` | `100.0` / `25.0` | **`(40, 40, 100, 25)`** | `'U'`: `(45,46)->FG, (45,56)->BG`<br/>`'中'`: `(70,46)->BG, (70,56)->FG` | `Asset=0, Glyph=[]` |
| **FA-01b** | `Label_FA01_TightScale` (`scale=1.0`) | `"UI中文Test"` (`100 px`) | `1` / **`22.0`** | `100.0` / **`22.0`** | **`(200, 40, 100, 22)`** | `'U'`: `(205,45)->FG`；`'中'`: `(230,55)->FG` | 同上 |
| **FA-02a/b** | `Label_FA02_TtcWide` (`.ttc` `face=1` $\leftrightarrow$ `face=0` Apply) | `face=1`: `130 px`<br/>`face=0`: `100 px` | `1` / `25.0` | `130.0` $\leftrightarrow$ `100.0` / `25.0` | `(40, 90, 130, 25)` $\leftrightarrow$ `(40, 90, 100, 25)` | `face=1` `'U'`: `(47,96)->FG` 且 `(47,106)->FG`；切 `0` 后 `(47,106)->BG, (162,96)->BG` | `Asset=0, Glyph=[]` |
| **FA-03** | `Wrap_FA03_Mixed85` (`w=85, wrap=true`) | `L0:"Play 按钮"` (`85`)<br/>`L1:"测试 OK"` (`65`) | **`2`** / `25.0` | `150.0` / **`50.0`** | **`(40, 140, 85, 50)`** | `L0`: `(45,146)->FG, (115,156)->FG`；`L1`: `(50,181)->FG, (100,171)->FG`；第 3 行 `(45,196)->BG` | `Asset=0, Glyph=[]` |
| **FA-04a/b/c** | `Label_FA04_SharedSymbol` (`[Cjk, Extra]` 调序 + `Ctrl+Z`) | `"OK！"`：`40 px` $\to$ `50 px` $\to$ `40 px` | `1` / `25.0` | `40` $\to$ `50` $\to$ `40` / `25.0` | `(40,220,40,25)` $\to$ `(40,220,50,25)` $\to$ 还原 | 初始 `'！'` 命中 `Cjk` 下半 `(70,226)->BG, (70,236)->FG`；调序命中 `Extra` 上半 `(70,226)->FG, (85,226)->FG`；`Ctrl+Z` 还原 | `Asset=0, Glyph=[]` |
| **FA-05a** | `Label_FA05_MissingGlyph` | `"测龘试"` (`20+10+20 = 50 px`) | `1` / `25.0` | **`50.0`** / `25.0` | **`(40, 270, 50, 25)`** | `'龘'` 空心 `.notdef`：左框 `(62,281)->FG`、**内孔 `(65,281)->BG`**、右框 `(68,281)->FG` | `Glyph=[0x9F98]`（去重仅 `1` 条） |
| **FA-05b** | `Input_FA05_EditableNotdef` (`"A龘B"` 跨框退格) | `"A龘B"` (`30`) $\to$ `"AB"` (`20`, `caret=1`) | `1` / `25.0` | `30.0` $\to$ **`20.0`** / `25.0` | 外框 `(200, 270, 160, 32)` | `Backspace` 删 `'龘'` 后 `'B'` 左移点亮 `(221, 280)->FG` 且 `(231, 280)->BG` | 全场景共仅 `1` 条 `0x9F98` |
| **FA-06** | `Label_FA06_ExplicitLatin`（移走 `MeTestLatin.ttf` 再放回） | 缺失期顺延 `[Cjk,Extra]` (`130 px`) $\to$ 放回当帧 (`100 px`) | `1` / `25.0` | `130.0` $\to$ `100.0` / `25.0` | `(40,330,130,25)` $\to$ `(40,330,100,25)` | 缺失期 `'U'` 为 `Extra` 下半 `(47,346)->FG`；放回当帧恢复 `Latin` 上半 `(45,336)->FG, (45,346)->BG` | 缺失期 `Asset=1`（GUID 保留），恢复后 `0` |
| **FA-07** | 覆盖同名宽体 `MeTestLatin.ttf` 热重导入 | `FA01` 变 `130 px`；`FA03` 变 `3` 行 (`"Play 按"` / `"钮测试"` / `"OK"`) | `FA03`: **`3`** / `25.0` | `FA03`: `180.0` / **`75.0`** | `FA01`: `(40,40,130,25)`<br/>`FA03`: **`(40,140,85,75)`** | `FA03` 新增第 3 行 `"OK"` 点亮 `(47, 196)->FG`；`GlyphAtlas::reset` 无边缘残影 | `epoch + 1` 三级缓存同帧刷新 |
| **FA-08** | 旧场景回归 + `me-cli build` 双端独立运行 (`1280×720` & `1024×768`) | 同 `Main.mscene.ron` | 同 FA-01..05 | 同 FA-01..05 | 画布根 `(1280,720)` 与 `(1024,768)` | 独立包 `me-player.exe` 与 Editor Game 视口离屏 PNG **`max_abs_diff == 0`** | 旧工程 `0` 新建配置；`fonts_packaged == 4` |

---

### 4.3 `Checkpoint` 断言扩展与双端后台验收规程

#### 4.3.1 `crates/me-player/src/canvas_events.rs` 向后兼容扩展

```rust
#[derive(Deserialize)]
pub struct Checkpoint {
    // 保留既有字段...
    #[serde(default)]
    pub text_metrics: Vec<(String, usize, f32, f32)>,     // (entity_name, line_count, preferred_w, preferred_h)
    #[serde(default)]
    pub font_diagnostics: Option<(usize, Vec<u32>)>,      // (missing_font_asset_count, sorted_missing_codepoints)
    #[serde(default)]
    pub input_state: Vec<(String, String, Option<usize>)>,// (input_entity_name, committed_text, caret_index)
}
```

#### 4.3.2 后台无窗口集成验收脚本（零外部依赖 + 强制 `$stageDir` 自清理）

由候选验收单执行。若已有同一候选的 Release 三程序，可复用并跳过对应构建。变异用例从基线副本派生独立工作副本后执行，保留基线供两端对账。下列脚本覆盖基线入口及像素对账，完整回执按 §4.4 补齐各用例、闭包和失败判定。

```powershell
$ErrorActionPreference = 'Stop'
$runId = [guid]::NewGuid().ToString('N').Substring(0, 12)
$artifactDir = [IO.Path]::GetFullPath((Join-Path 'tmp/docs-artifacts/testing-batches/canvas-font-assets' $runId))
$stageDir = Join-Path $artifactDir 'stage'
New-Item -ItemType Directory -Force -Path $artifactDir, $stageDir | Out-Null
$docsBefore = @(git status --porcelain -- docs) -join "`n"

function Invoke-Checked {
    param([string]$Exe, [string[]]$Arguments)
    & $Exe @Arguments 2>&1
    if ($LASTEXITCODE -ne 0) { throw "$Exe $($Arguments -join ' ') exited with code $LASTEXITCODE" }
}

try {
    Invoke-Checked 'python' @('scripts/check-arch.py')
    Invoke-Checked 'npm.cmd' @('run', 'check:asset-meta')
    Invoke-Checked 'cargo' @('test', '--locked', '-p', 'me-asset', '-p', 'me-ui', '-p', 'me-ui-bridge', '--', 'font')
    Invoke-Checked 'cargo' @('build', '--locked', '--release', '-p', 'me-editor', '-p', 'me-player', '-p', 'me-cli')

    $editor = (Resolve-Path '.\target\release\me-editor.exe').Path
    $player = (Resolve-Path '.\target\release\me-player.exe').Path
    $cli    = (Resolve-Path '.\target\release\me-cli.exe').Path

    $projectDir = Join-Path $stageDir 'canvas-font-assets'
    Copy-Item -LiteralPath 'assets/canvas-font-assets' -Destination $projectDir -Recurse
    Get-ChildItem (Join-Path $projectDir 'assets/Fonts') -Include *.ttf,*.ttc -Recurse | ForEach-Object {
        if ($_.Length -ge 16384) { throw "Font fixture $($_.Name) exceeds 16 KB limit: $($_.Length) bytes" }
    }

    $editorOut = Join-Path $stageDir 'editor'
    Invoke-Checked $editor @('--project', $projectDir, '--nographics', '--verify-canvas-font-assets', $editorOut) |
        Tee-Object -FilePath (Join-Path $artifactDir 'editor-fa.log')

    Invoke-Checked $player @(
        '--project', $projectDir, '--scene', 'assets/scenes/Main.mscene.ron',
        '--width', '1280', '--height', '720',
        '--canvas-event-script', (Join-Path $projectDir 'scripts/fa_input_notdef.ron'),
        '--headless-capture', "$stageDir/player-input-notdef.png"
    )

    Invoke-Checked $editor @('--nographics', '--verify-canvas-editor', "$stageDir/legacy-mvp")
    Invoke-Checked $editor @('--nographics', '--verify-canvas-content-fit', "$stageDir/legacy-fit")
    foreach ($legacyRoot in @('assets/canvas-2d-mvp', 'assets/canvas-content-fit')) {
        if (Test-Path (Join-Path $legacyRoot 'ProjectSettings/FontSettings.ron')) {
            throw "Legacy fixture polluted with FontSettings.ron: $legacyRoot"
        }
    }

    $pkgDir = Join-Path $stageDir 'standalone-pkg'
    $isolatedWorkDir = Join-Path $stageDir 'isolated-cwd'
    New-Item -ItemType Directory -Force -Path $isolatedWorkDir | Out-Null
    Invoke-Checked $cli @('build', $projectDir, '--target', 'windows', '--out', $pkgDir)

    $pkgPlayer = Join-Path $pkgDir 'me-player.exe'
    $script720 = Join-Path $projectDir 'scripts/fa_truth_720p.ron'
    $script768 = Join-Path $projectDir 'scripts/fa_truth_768p.ron'
    Push-Location $isolatedWorkDir
    try {
        Invoke-Checked $pkgPlayer @('--project', $pkgDir, '--width', '1280', '--height', '720', '--canvas-event-script', $script720, '--headless-capture', "$stageDir/pkg-1280x720.png")
        Invoke-Checked $pkgPlayer @('--project', $pkgDir, '--width', '1024', '--height', '768', '--canvas-event-script', $script768, '--headless-capture', "$stageDir/pkg-1024x768.png")
    } finally {
        Pop-Location
    }

    Invoke-Checked 'python' @('-c', @"
import json, pathlib, struct, zlib

def decode_rgba(path: pathlib.Path):
    try:
        from PIL import Image
        with Image.open(path) as im:
            rgba = im.convert('RGBA')
            return rgba.size, rgba.tobytes()
    except ImportError:
        pass
    data = path.read_bytes()
    pos, w, h, ctype, idat = 8, 0, 0, 6, bytearray()
    while pos < len(data):
        (ln,) = struct.unpack('>I', data[pos:pos+4])
        tag, chunk = data[pos+4:pos+8], data[pos+8:pos+8+ln]
        pos += 12 + ln
        if tag == b'IHDR':
            w, h, _, ctype, _, _, _ = struct.unpack('>IIBBBBB', chunk)
        elif tag == b'IDAT':
            idat.extend(chunk)
        elif tag == b'IEND':
            break
    bpp = 4 if ctype == 6 else 3
    stride = w * bpp
    raw = zlib.decompress(bytes(idat))
    out, prev, src = bytearray(w * h * 4), bytearray(stride), 0
    for y in range(h):
        ft = raw[src]
        cur = bytearray(raw[src+1:src+1+stride])
        src += 1 + stride
        for i in range(stride):
            a = cur[i - bpp] if i >= bpp else 0
            b = prev[i]
            c = prev[i - bpp] if i >= bpp else 0
            if ft == 1: cur[i] = (cur[i] + a) & 0xFF
            elif ft == 2: cur[i] = (cur[i] + b) & 0xFF
            elif ft == 3: cur[i] = (cur[i] + ((a + b) >> 1)) & 0xFF
            elif ft == 4:
                p = a + b - c
                pa, pb, pc = abs(p - a), abs(p - b), abs(p - c)
                pr = a if (pa <= pb and pa <= pc) else (b if pb <= pc else c)
                cur[i] = (cur[i] + pr) & 0xFF
        prev = cur
        if bpp == 4:
            out[y*w*4:(y+1)*w*4] = cur
        else:
            for x in range(w):
                out[(y*w+x)*4:(y*w+x)*4+4] = bytes([cur[x*3], cur[x*3+1], cur[x*3+2], 255])
    return (w, h), bytes(out)

stage = pathlib.Path(r'$stageDir')
pairs = [
    ('1280x720', stage / 'editor/game-1280x720.png', stage / 'pkg-1280x720.png'),
    ('1024x768', stage / 'editor/game-1024x768.png', stage / 'pkg-1024x768.png'),
]
summary = {'status': 'PASS', 'comparisons': []}
for label, ed_path, pl_path in pairs:
    sz1, b1 = decode_rgba(ed_path)
    sz2, b2 = decode_rgba(pl_path)
    assert sz1 == sz2, f'{label} size mismatch: {sz1} vs {sz2}'
    max_diff = max(abs(x - y) for x, y in zip(b1, b2))
    assert max_diff == 0, f'{label} RGBA max_abs_diff={max_diff} != 0'
    summary['comparisons'].append({'resolution': label, 'size': list(sz1), 'max_abs_diff': max_diff})

out_json = pathlib.Path(r'$artifactDir') / 'summary.json'
out_json.write_text(json.dumps(summary, indent=2), encoding='utf-8')
print('PIXEL_PARITY_OK', json.dumps(summary))
"@)

    $docsAfter = @(git status --porcelain -- docs) -join "`n"
    if ($docsAfter -cne $docsBefore) { throw 'docs/ status changed during verification' }
} finally {
    if (Test-Path -LiteralPath $stageDir) {
        $resolvedStage = Get-Item -LiteralPath $stageDir
        if ($resolvedStage.FullName -ne (Join-Path $artifactDir 'stage') -or ($resolvedStage.Attributes -band [IO.FileAttributes]::ReparsePoint)) { throw 'Invalid stage cleanup path' }
        Remove-Item -LiteralPath $resolvedStage.FullName -Recurse -Force
    }
}
```

#### 4.3.3 批次测试登记规范

下游程序实现任务落盘提交时，按仓库《测试批次与任务交付》规则在 `docs/testing-batches.md` 登记涉及模块与夹具路径、`FA-01 ~ FA-08` 覆盖场景、4.3.2 节后台无窗口验证脚本及回执路径 `tmp/docs-artifacts/testing-batches/canvas-font-assets/<run_id>/summary.json`，随累计 3 任务批次合并执行完整构建与双端像素对账。

### 4.4 候选对账口径

- `FA-01..08` 逐项记录候选 Git 提交、采样帧、字体与侧车指纹、选中字面、行文本和行宽、首选尺寸、实际矩形以及诊断。热重导入以发布帧为锚，校验发布帧前后各一次，并验证重复事件、失败 Apply 和冻结图集。
- `FA-08` 用同一 Release Editor／Player／CLI，对照相同状态与分辨率。Windows 包从空工作目录启动，项目根指向包本身，字体全部从包内读取。两档要求行文本、度量与矩形一致，全图 RGBA `max_abs_diff == 0`。另核对 WebGPU 清单与首帧 VFS 字体可见性，单独记录 Web 启动结果。旧档记录字段、像素和写盘检查，保留历史基准。
- 发布回执汇总 4 个主夹具字体文件（5 个字面）、配对侧车、可选配置、两档图像差值与闭包子夹具结果。诊断负例需分别验证运行时保留引用并顺延、打包阻断且无半成品。视觉使用该候选和回执执行 UE §6。
