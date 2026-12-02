# Canvas 项目字体绑定、默认回退栈与字形预览交互规范

- **文档路径**：`docs/designs/canvas-font-assets-ue.md`
- **关联任务**：`task_ae4c49ca`
- **状态**：Approved UE Specification（供程序实现、无头自检与实现后走查执行）
- **权威上游规格**：[canvas-font-assets.md](canvas-font-assets.md)（提交 `68c114d`） · [canvas-content-fit.md](canvas-content-fit.md) · [webgpu-player-build.md](webgpu-player-build.md)
- **对齐源码基线**：`crates/me-editor/src/{inspector_panel.rs, inspector_2d.rs, inspector_2d_actions.rs, inspector_canvas_controls.rs, inspector_standard_controls/dropdown.rs, canvas_content_fit_ui.rs, modal_windows.rs, tool_actions.rs, project_panel.rs, panels.rs, asset_db.rs, menus.rs, theme_ext.rs, controls.rs}` · `crates/me-asset/src/meta.rs` · `crates/me-ui/src/{icons.rs, text.rs}` · `scripts/check-arch.py`
- **写作准则**：ASD-STE100（主动语态、单一职责短句、术语一致、定量零歧义）

---

## 0. 跨面板视觉统一令牌、模块门禁与自绘 UI 铁律

### 0.1 跨面板统一视觉令牌表

全编辑器（Project 面板、Font Importer、`Project Settings > Text & Fonts`、`UiText` Inspector 与字体拾取浮层）统一采用以下语义令牌：

| 语义角色 | 图标 / 色值令牌 | Hex / RGBA | 统一使用范围 |
| :--- | :--- | :--- | :--- |
| **字体资产专属图标** | `ic::TYPE` (`'\u{e197}'`) + `pk::IC_FONT` | `#A78BFA`（紫罗兰） | Project 列表／网格／收藏夹、Font Importer 标题、工程与局部字体槽、搜索拾取浮层条目 |
| **局部覆写与基线参考色** | `pk::IC_CANVAS` | `#38BDF8`（青蓝） | `UiText` 局部覆写左侧 `3.0 px` 竖条、样张预览井 `1.0 px` 首行基线参考线 |
| **主操作与键盘焦点色** | `pk::PINK` | `#F0507A` | `[Apply]` 主按钮、激活筛选项、全端统一 **`1.5 px`** 键盘焦点描边 |
| **确定性就绪／许可通过** | `pk::OK` | `#2FBF71` | `Deterministic · Saved` 徽章、`OS/2.fsType` 允许嵌入徽标、样张 100% 覆盖提示、合法拖放绿框 |
| **缺字／受限许可／系统回退警告** | `pk::WARN` | `#F5A524`（底 `#2A2115`） | `MissingGlyphDiagnostic` 琥珀卡、`FontEmbeddingRestricted` 预警卡、`Allow System Fallback` 跨端差异警告、`Unapplied` 标记 |
| **缺字体／冲突／损坏阻断** | `pk::ERR` | `#F04D58`（底 `#2A1619`） | `FontImportErrorCard`、失效槽红框、Hierarchy 红色 `!Font` 胶囊（底 `#3E1B20` · 边 `#F04D58` · 字 `#FF9EA5`） |
| **样张与验收统一底色** | 预览井固定底 / 字色 | 底 `#141820` (`[20,24,32]`) · 字 `#FFFFFF` | `Font Specimen Preview` 预览井与 `FA-01 ~ FA-08` 离屏验收画布共享完全相同的背景／前景色 |

### 0.2 模块切分与 `check-arch.py` 行数红线

鉴于当前 `controls.rs` 已达 `1000` 行上限，且 `panels.rs`、`asset_db.rs`、`state.rs` 已超 `600` 行软上限，实现阶段**严禁向 `controls.rs` 净增代码行**，全部字体 UI 逻辑拆入五个独立新模块：

| 模块路径 | 行数上限 | 核心职责边界 |
| :--- | :---: | :--- |
| `crates/me-editor/src/font_importer.rs` | **`<= 360` 行** | `FontImportDraft`、合法／8 步失败导入检视、`.ttc/.otc` 字面选择、`Revert / Apply`、未保存离开拦截、只读 `FontSummary`、`OS/2.fsType` 预警与中英混排样张预览。 |
| `crates/me-editor/src/font_watcher.rs` | **`<= 360` 行** | 监视磁盘字体与 `.meta` 变动，执行 `50 ms × 6` 防半写退避重试，驱动帧首 7 步原子热重导入流水线。 |
| `crates/me-editor/src/font_settings_ui.rs` | **`<= 360` 行** | `Project Settings > Text & Fonts` 主槽、`0..16` 回退栈排序、四态回退切换、7 类失效诊断与自愈、独立 64 步配置撤销栈及模态焦点环。 |
| `crates/me-editor/src/inspector_font_ui.rs` | **`<= 360` 行** | `UiText` 主槽与局部回退折叠栈、三级有效链摘要、四类复合控件字体来源直达行、共用 `ActiveFontPickerPopover`、缺字／缺字体双层卡片与单笔场景事务。 |
| `crates/me-editor/src/headless_font_assets.rs` | **`<= 360` 行** | `--verify-canvas-font-assets` 无窗口全链路验收（覆盖 `FA-01..FA-08`、`UE-FS-01..08` 与 `UE-UT-01..04`）。 |
| 既有宿主文件微调委托 | 各净增 `<= 6` 行 | `icons.rs` 导出 `TYPE = '\u{e197}'`；`theme_ext.rs` 新增 `pk::IC_FONT`、`AssetTypeFilter::Fonts`、`SettingsCategory::TextFonts`；`inspector_panel.rs`、`inspector_2d.rs`、`inspector_2d_actions.rs`、`modal_windows.rs`、`tool_actions.rs` 单行委托转发；`panels.rs` 链式追加 `!Font` 微章（净增 `0..1` 行）。 |

### 0.3 两项强制自绘命中与细线铁律

1. **装饰子节点 `"::"` 冒泡铁律**：所有按钮、拾取槽、步进钮、网格项与诊断卡内部的图标、文本、角标及折行续行节点名称必须包含 `"::"`（如 `"FontImportApplyBtn::lbl"`、`"ProjFontUp_0::ic"`、`"UiTextFontPickBtn::lbl"`），确保点击冒泡至父主键零死区。
2. **`<= 4.0 px` 细条 `corner_radius: 0.0` 铁律**：所有宽或高 `<= 4.0 px` 的节点（`1.0 px` 分割线／基线、`3.0 px` 局部覆写竖条与错误／警告卡左边缘色条、`4.0 px` 滚动条轨道／滑块）必须显式设置 `corner_radius: 0.0`。

---

## 1. Project 字体资产识别、合法／失败导入检视与热重导入恢复

### 1.1 Project 面板图标、筛选、重命名守卫与检视分流

1. **原生直导识别**：`.ttf`、`.otf`、`.ttc`、`.otc`（ASCII 大小写无关）映射为 `ImporterKind::Font`；网格视图缩略框中央绘 `ic::TYPE`（`pk::IC_FONT`）并在右下叠加 `"TTF" / "OTF" / "TTC" / "OTC"` 胶囊角标；`ProjTypeFilterBtn` 新增 `ProjType_Fonts ("Fonts")`，左侧收藏区新增 `Fav_Fonts ("All Fonts")`。
2. **`F2` 重命名配对守卫**：重命名省略后缀时自动补回原字体扩展名，并原子同步重命名 `<old>.meta -> <new>.meta`（侧车失败立即回滚主文件）。
3. **合法与被拒后缀统一分流**：`inspector_panel::build_inspector` 将 `.ttf/.otf/.ttc/.otc` 及常见非受支持后缀（`.woff`、`.woff2`、`.fon`、`.fnt`、`.eot`、`.bdf`、`.pcf`、`.pfb`、`.dfont`）统一分流至 `font_importer::build`（挂载于标准 `InspectorBody -> InspectorContent` 滚动宿主内），使被拒格式直接在顶部呈现 `UnsupportedFontFormat` 诊断卡且磁盘 **0 `.meta` 生成**。

### 1.2 合法导入、`Draft + Revert / Apply` 与只读 `FontSummary`

1. **`.meta` 稳定身份不变量**：仅通过全部 8 步校验后才创建 `<path>.meta`（`face_index == 0` 省略 `font` 键，既有 `.meta` 重存 `0` 字节变化）；重命名、跨目录移动、切换 `.ttc` `Face Index` 点击 `Apply` 或同名覆盖新版字体时，**`meta.guid` 100% 保持不变**。
2. **字面选择与草稿保护控件**：
   - 单字面 `.ttf/.otf`（`num_faces == 1`）：渲染只读锁定框 `FontFaceLockedBox`（`"0 (Single Face · 1 of 1)"`）。
   - 集合 `.ttc/.otc`（`num_faces ∈ 1..=256`）：渲染下拉框 `FontImportFacePicker`（每页 `14` 项展示 `"#{idx} — {family_name} ({style} · {weight})"`，超 14 项带翻页）及右侧步进钮 `FontFacePrevBtn` (`‹`) / `FontFaceNextBtn` (`›`)。
   - `draft.face_index != applied.face_index` 时顶栏显示琥珀 `"● Unapplied"`，激活 `FontImportRevertBtn ("Revert")` 与品红 `FontImportApplyBtn ("Apply")`；未应用草稿下切换选中对象时在顶部弹出内联 `FontUnsavedBanner`（`FontDraftPromptApplyBtn` / `FontDraftPromptDiscardBtn` / `FontDraftPromptStayBtn`，按 `Esc` 等效 `Stay`）。修改样张测试文本、字号或折行开关纯属预览会话态，不标脏草稿、不拦截离开。
3. **实时内存提取 `FontSummary` 与 `OS/2.fsType` 打包预警**：
   - 从 `draft.face_index` 实时解析展示 8 行只读属性（绝不落盘至 `.meta`）：`FontSum_Family`、`FontSum_PostScript`、`FontSum_StyleWeight`、`FontSum_Outline`（`TrueType (glyf)` / `OpenType CFF` / `CFF2`，含 `fvar` 标注 `Variable (Default)`）、`FontSum_Upem`、`FontSum_Metrics`（`+asc / desc / gap`）、`FontSum_Glyphs`、`FontSum_FsType`。
   - 当 `(fs_type & 0x000F) == 0x0002` 或 `(fs_type & 0x0200) != 0` 时，`FontSum_FsType` 标琥珀 `"Restricted"` 并展开 `FontFsTypeWarnCard`（左侧 `3 px` 直角琥珀竖条），明确告知编辑器预览可用但 `me-cli build` 独立打包将以 `FontEmbeddingRestricted` 阻断分发。

### 1.3 8 步短路失败导入错误卡（`FontImportErrorCard`）与单帧 7 步热重导入恢复

初次导入失败严禁创建孤立 `.meta`（若原路径已有合法 `.meta` 则原样保留其 `guid`），顶部渲染红框 `FontImportErrorCard`（左侧 `3 px` 直角红条）：

| 短路序 | 异常输入条件 | 错误码徽章 | 原因摘要与就地恢复动作 |
| :---: | :--- | :--- | :--- |
| **1** | `.woff/.woff2/.fon/.fnt/.eot/.bdf/.pcf/.pfb/.dfont/.svg` 或重解析点 | `UnsupportedFontFormat` | 后缀或重解析点不受支持；提示转为桌面矢量 `.ttf/.otf/.ttc/.otc` + `[Show in Explorer]` |
| **2** | `symlink_metadata.len() > 67_108_864`（`64 MiB`） | `FontFileTooLarge` | 体积超 `64 MiB` 上限（不读入内存）；提示提取字符子集 + `[Reimport]` · `[Show in Explorer]` |
| **3** | `bytes.len() < 12`（防半写退避后仍为空／截断） | `CorruptFontData` | 空文件或短于 12 字节 SFNT 头；提示覆盖完整文件 + `[Reimport]` · `[Show in Explorer]` |
| **4** | 伪装后缀的 `wOFF`/`wOF2`/`MZ`/Type1/BDF/PCF/EOT 魔数 | `UnsupportedFontFormat` | 伪装魔数头；提示转换为原生 SFNT 矢量轮廓字体 + `[Reimport]` · `[Show in Explorer]` |
| **5** | `.ttf/.otf` 装 `ttcf` 或 `.ttc/.otc` 装单字面魔数 | `UnsupportedFontFormat` | 扩展名与集合／单字面魔数混穿；提示按真实格式重命名后缀 + `[Show in Explorer]` |
| **6** | 非法魔数，或 `ttcf` 版本非 `1\|2`、`num_faces == 0 \| > 256`、目录越界 | `CorruptFontData` | SFNT 魔数或 TTC 目录损坏 + `[Reimport]` · `[Show in Explorer]` |
| **7** | `face_index >= num_faces`（含单字面 `.meta` 误设 `>= 1`） | `FaceIndexOutOfBounds` | 保留原 `.meta` 与 `guid`，描红越界索引并提供一键按钮 **`FontResetFaceZeroBtn ("[Reset Face Index to 0 & Apply]")`**，点击保持原 `guid` 重置为 `0` 并当帧恢复预览与全场景文本 |
| **8** | SFNT 核心表损坏／`glyph_count == 0`／`upem` 越界，或缺 `glyf/CFF/CFF2` 纯位图 | `CorruptFontData` / `UnsupportedFontFormat` | 核心表损坏或纯 `CBDT/sbix/EBDT` 位图字体无矢量轮廓 + `[Reimport]` · `[Show in Explorer]` |

- **单帧 7 步原子热重导入闭环**：外部覆盖文件（经 `50 ms × 6` 写锁退避并核对 `(blake3, settings)` 变化）、放回缺失字体或点击 `[Apply]` 时，在帧首同步执行：① 8 步预检与 `FontSummary` 刷新 $\to$ ② `registry_epoch + 1` 重建 `CanvasFontCatalog` $\to$ ③ 清空缺字与缺字体去重集 $\to$ ④ 清空 `LayoutKey::Canvas`、`canvas_swash_cache` 与 `glyph_cache` $\to$ ⑤ 调用 **`GlyphAtlas::reset(&gpu)`** 清零动态图集分配器与透明纹素 `[0,0,0,0]`（不动 Frame Debugger 冻结图集） $\to$ ⑥ 同帧重跑五阶段 `CanvasFrame::rebuild`（含 `ContentSizeFitter`、`ScrollRect` 与聚焦光标，零 `scene_dirty` 污染） $\to$ ⑦ 同帧上传新字形并重绘 Font Importer、Scene 与 Game 视口。

---

## 2. 中英混排 `Font Specimen Preview` 与 Importer 窄栏预算

1. **单字面物理隔离样张预览**：
   - 默认样张 `DEFAULT_FONT_SPECIMEN = "Play 按钮测试 OK · 0123456789"`，可编辑框 `FontSpecimenTextInput`（支持中文 IME 组字）+ 右上 `FontSpecimenResetBtn ("Reset")`；字号三档互斥按钮 `FontSpecimenSize14Btn` / `FontSpecimenSize20Btn`（默认 `20 px`）/ `FontSpecimenSize32Btn` + 折行复选框 `FontSpecimenWrapToggle`（默认 `true`）。
   - `FontSpecimenBox`（底 `#141820`，字 `#FFFFFF`，首行绘 `1.0 px` 青色基线 `FontSpecimenBox::baseline_0`）强制仅绑定单元素 `[DraftFace(path, draft.face_index)]` 且 `allow_system_fallback = false`：命中码位绘真实轮廓，未命中可见码位按 §5.1 绘主字面 `GlyphId(0)` 或 `TOFU_SENTINEL_TTF` **`0.50 * font_size` 双轮廓空心框**；下方 `FontSpecimenMetrics` 实时统计命中字数与前 3 个缺失 `U+XXXX`，**零 Console 日志刷屏**。
2. **四档窗口与 `200 px` 最小窄栏像素预算**：
   - `1600×900`（`w = 368, inner_w = 338`）：双列 `96 px` 标签，全页 `~556 px` 一屏免滚；
   - `1024×720`（`w = 235, inner_w = 219`）与 `880×640`（`w = 202, inner_w = 186`）：触发 `< 260 px` 紧凑拆行；
   - **`200 px` 极限窄栏（`inner_w = 184.0 px`）**：`.ttc` 选择行标签置顶，下行 `132 (Picker) + 4 + 22 (‹) + 4 + 22 (›) = 184 px`；`[Revert] / [Apply]` 均分 `89 + 6 + 89 = 184 px`；错误卡／未保存条按钮改为单列 `184 × 24 px` 纵向堆叠；字号三钮均分 `58 + 4 + 59 + 4 + 59 = 184 px`；`FontSpecimenBox` 外宽 `184 px`（内净宽 `168 px`），确保 `overflow_x == 0 px` 且滚轮／`Tab` 到底 100% 可点。

---

## 3. `Project Settings > Text & Fonts` 默认字体栈、四态回退与失效自愈

### 3.1 入口挂载与 `ProjectSettings/FontSettings.ron` 四态真值

在 `Edit / Window > Project Settings...` 左侧导航新增 `SettingsCat_TextFonts ("Text & Fonts")`，读写 `ProjectSettings/FontSettings.ron`：

| 状态 | 磁盘与内存求值 | 顶栏状态徽章 `ProjFontConfigStateBadge` | 持久化与跨端回退契约 |
| :--- | :--- | :--- | :--- |
| **状态 A：旧工程缺省** | 文件不存在；内存 `legacy_default()`（`allow_system_fallback = true`） | `Legacy Compat (Unsaved)` (`pk::INFO`) | **纯浏览、滚动、`Tab`、`Esc` 关窗保持 `0` 字节写盘**；首次绑定字体或点 `ProjFontInitDeterministicBtn` 时以 `default()`（`allow_system_fallback: false`）经 `atomic_ron` 创建文件转入状态 B |
| **状态 B：确定性默认** | 文件存在且 `allow_system_fallback == false` | `Deterministic · Saved` (`pk::OK`) | 物理隔离 OS 字库；有效链非空时未命中码位直达 `.notdef`（不含 `EngineBuiltinSans`），有效链为空时以 `EngineBuiltinSans (ASCII)` 垫底后接 `.notdef` |
| **状态 C：显式系统回退** | 文件存在且 `allow_system_fallback == true` | `Host Fallback · Saved` (`pk::WARN`) | 展开琥珀警告条 `ProjFontSysFallbackWarn`，说明桌面端末级回退 OS 字库可能引起跨系统与 WebGPU 折行差异 |
| **状态 D：配置损坏隔离** | 文件 RON 语法错误或 `schema_version > 1` | `Config Error (Quarantined)` (`pk::ERR`) | 锁定常规写操作保护磁盘原文件，展示错误行列号并提供 `ProjFontReloadDiskBtn` 与 `ProjFontOverwriteDefaultBtn`（`me-cli build` 直接报错阻断） |

### 3.2 主槽、`0..16` 有序回退栈排序与 `FontFaceKey` 保序去重

1. **主字体槽**：`ProjFontPrimaryPickBtn` + `ProjFontPrimaryPingBtn ([Locate])` + `ProjFontPrimaryClearBtn ([✕])`（未设时动态回显 `"None — Promotes Fallback #0 (...)"` 或 `"None — EngineBuiltinSans (ASCII) + .notdef"`）。
2. **有序回退栈（`MAX_FALLBACK_FONTS = 16`）**：标题右显 `ProjFontStackCountBadge ("{len} / 16")`；每行 `ProjFontRow_<i>` 含序号 `#0..#15`、双行选择钮 `ProjFontPick_<i>`、状态徽章、`ProjFontUp_<i> ([↑])`（`i == 0` 禁用）、`ProjFontDown_<i> ([↓])`（末行禁用）、`ProjFontPing_<i> ([Locate])`、`ProjFontRemove_<i> ([✕])`；底部 `ProjFontAddFallbackBtn ("[+ Add Fallback Font]")` 在满 `16/16` 时强制禁用并提示上限；底部常驻 `ProjFontSystemFallbackToggle` 与四象限 `Effective Chain Summary` 信息卡。
3. **`FontFaceKey { guid, face_index }` 自动保序去重**：追加或替换重复有效字面时保留靠前高优先级槽并提示跳过；将靠后回退项设为主字体或前移替换时自动合并移除后方重复槽；**未解析的失效槽不参与去重误删**。

### 3.3 七类 `FontAssetIssue` 顺延跳过、防张冠李戴与独立撤销／窄窗预算

1. **七类失效槽就地诊断与当帧自愈**（徽章码严格 1:1 映射后端 `FontAssetIssue`）：
   - `FileMissing`（红）、`SidecarMissing` / `SidecarInvalid`（琥珀，带 `[Repair .meta]`）、`DuplicateGuid`（红）、**`GuidConflict`（红，防张冠李戴硬红线：路径处存在不同 GUID 字体时严禁静默加载或改写原 GUID，必须跳过顺延并提供显式 `[Rebind]`）**、`CorruptFontBinary`（红）、`FaceIndexOutOfBounds`（琥珀，带 `[Locate]` 跳 Importer）、`UnsupportedFontFormat`（红／琥珀）；全链皆坏时显示 `AllChainExhausted` 并启用 `EngineBuiltinSans` 保底文字不消失。
   - 存在失效槽时底部按需显示 `ProjFontPurgeBrokenBtn ("[Remove Broken (K)]")`。外部放回完好字体与 `.meta`（含跨子目录按 `AssetGuid` 命中）后，帧首递增 `registry_epoch` **当帧**自动消警重排。
2. **独立历史栈、`Play` 锁定与 `880×640` 模态预算**：
   - 面板顶栏提供独立 64 步配置撤销 `ProjFontUndoBtn` / `ProjFontRedoBtn` / `ProjFontResetDefaultsBtn`（状态 A 首次落盘后按 `Ctrl+Z` 精确清理新建文件退回零文件状态 A，全程不置脏 `scene_dirty`）；`Play` 模式置顶显示只读锁定条（仅保留 `[Locate]` 可点）。
   - 支持模态 `Tab / Shift+Tab` 焦点隔离环（自动滚入可视区）、`Alt + ArrowUp/Down` 跟焦快速调序与双层 `Esc`（先关拾取浮层、再关模态窗）。`880×640` 窗口下弹窗 `720×470`（`0..2` 项免滚，`16/16` 满栈滚动行程 `527 px`；高 DPI 缩窄 `< 460 px` 时 `[Locate]` 自动收合为 `22 px` 图标钮）。

---

## 4. `UiText` 与复合控件局部字体拾取、共享浮层及单笔撤销

### 4.1 `UiText` 主槽、局部 `Fallback Overrides (0..16)` 与复合控件直达指引

1. **`UiText` 字体区（位于 `Fold_UiText` 内 `Text` 下方、`Font Size` 上方）**：
   - 主槽 `UiTextFontPickBtn` + `UiTextFontPingBtn` + `UiTextFontResetBtn`：默认态显示 `"Project Default (<ActivePrimary>)"` 且 `[Reset]` 禁用；局部覆写态左侧绘 `3.0 px` 直角青条 `UiTextFontRow::override_bar`、显示 `"<family> #<face>"`（集合加 `(of N)`）并激活 `[Reset]`（窄栏收合为 `ic::ROTATE_CCW`），支持 Project 拖放直绑。
   - 局部折叠栈 `Fold_UiTextFallbacks`（`0..16`）：含 `UiTextFbAddBtn`、`UiTextFbClearAllBtn` 与行级 `UiTextFbPick_<i> / Ping / Up / Down / Remove`；允许局部显式提权工程栈靠后字体（如 `FA-04b` 将 `MeTestExtra` 提至 `MeTestCjk` 前），下方 `UiTextEffectiveChainHint` 实时展示跨级 $\oplus$ 去重后的有效链并提供 `UiTextOpenProjFontsBtn`。
2. **四类复合组件字体继承提示与一键跳转**：
   - `UiButton`（`UiBtnFontSourceRow`）：展示自身或子标签字体摘要，提供 `Btn_FontSourceSelectBtnLabel`；
   - `UiInputField`（`InputFontSourceCard`）：分两行展示 `text_entity` 链（支配正文、IME 预编辑、光标选区及密码圆点探针 `U+2022 '•' -> '*'`）与独立 `placeholder_entity` 链，提供 `Btn_FontSourceSelectInputText` / `Placeholder`；
   - `UiDropdown`（`DropdownFontSourceCard`）：说明 `caption_text` 字体链同时支配收起标题与展开 `Options` 列表项，提供 `Btn_FontSourceSelectDropdownCaption`；
   - `ContentSizeFitter`（`FitterFontMetricsHint`）：展示当前字体行高驱动的 Pass 1 宽与 Pass 3 高。

### 4.2 共用搜索拾取浮层（`ActiveFontPickerPopover`）与单笔 `TransactionLog` 映射

1. **共用可搜索浮层（`OpenMenu::CanvasPicker`）**：打开即路由键盘至 `FontPickerSearchInput`（支持族名、样式、`#face`、文件名与路径多词 `AND` 过滤）；首项恒定置顶（`UiText` 主槽显示 `"None (Use Project Default)"`，工程主槽显示 `"None (Clear Primary Font)"`，回退槽替换显示 `"None (Remove Fallback Slot)"`）；每页 `8` 条双行卡片（显示 `ic::TYPE`、族名、`#face`、字形数、相对路径及 `(Active)` / `⚠ fsType` 标记），支持 `ArrowUp/Down`、`PageUp/Down`、`Enter` 提交与 `Esc` 零修改返焦关闭。
2. **8 类单事务原子映射与 `Play / Stop` 保护**：全部 `UiText` 字体改动统一经 `CanvasComponentEdit::Text` 提交 **1 笔** `TransactionLog`（`"Set UI Text Font"`、`"Reset UI Text Font"`、`"Add UI Text Fallback Font"`、`"Set UI Text Fallback Font"`、单步 `swap` `"Reorder UI Text Fallback Fonts"`、`"Remove UI Text Fallback Font"`、`"Clear UI Text Fallback Fonts"`、`"Rebind UI Text Font GUID"`）；重复选同值返回 `NOOP_TRANSACTION_ID` 不污染 `redo_stack` 与 `scene_dirty`；仅重算目标节点新 `font_stack_id` 而不清空全局图集；`Play` 期锁定 Inspector 字体写控件但保留运行态 `UiInputField` 编辑，点 `Stop` 100% 还原作者字体链、`scene_dirty` 与撤销栈。

---

## 5. 缺字与缺字体双层可见反馈及 `85 px` 混排／`200 px` 窄栏规范

### 5.1 视口确定性 `.notdef` 框、基线锚定与双层诊断卡片

1. **视口与 `UiInputField` 对齐**：未覆盖可见码位优先绘首有效字面 $F_0$ 的正宽非空 `GlyphId(0)`，否则绘 `TOFU_SENTINEL_TTF`（**推进宽恒为 `0.50 * font_size`**，外框 `[50,0]..[450,800]`、中心透明内孔 `[150,100]..[350,700]`）；混排行基线恒锚定 $F_0$（增删中文时同行英文垂直跳变 `0.0 px`）；`UiInputField` 中每个 `.notdef` 拥有独立正宽 `CharSpan`，支持左右半侧点击落点、方向键跨越、选区高亮与单次 `Backspace` 完整删除一个 Unicode 标量（此例占 3 个 UTF-8 字节）（如 `"A龘B" -> "AB"`）。
2. **第一层（缺字 · 琥珀非阻塞）**：Console 按 `(font_stack_hash, codepoint)` 在当前纪元内**仅输出 1 条** `MissingGlyph` 告警（多帧与多实体同栈零刷屏）；选中该实体时 Inspector 渲染琥珀卡 `UiTextMissingGlyphBanner`（列明缺失 `U+XXXX` 并提供 `[+ Add Local Fallback]` 与 `[Open Project Fonts]`），补齐回退字体当帧自动消失。
3. **第二层（缺字体资产 · 红色 `!Font`）**：局部槽解析失败时原样保留 `FontAssetRef { guid, path }`，Hierarchy 行尾挂载红色 `!Font` 胶囊微章，Inspector 槽位描红并展开 `UiTextBrokenFontCard`（提供 `[Restore Project Default]` 及 `GuidConflict` 下的显式 `[Rebind to Current File]`）；外部放回原字体与 `.meta` 后**当帧**自动清除 `!Font` 与红框并恢复原度量。

### 5.2 `UiText` `200 px` 最小窄栏与定宽 `85.0 px` 混排折行联动

- **`200 px` 最小窄栏（`inner_w = 184.0 px`）**：主槽拆为上标签 + 下操作行 `132 (Pick) + 4 + 22 (⌖) + 4 + 22 (↺) = 184 px`；局部回退行拆为双层卡片（内宽 `176 px`：上层 `#idx 22 + 4 + Pick 150`，下层路径 `76 + 3 + 四图标钮 97`）；诊断卡按钮单列全宽纵向堆叠，满足 `overflow_x == 0 px`。
- **定宽 `85.0 px` 混排断行预览（`Wrap_FA03_Mixed85` `"Play 按钮测试 OK"`，`font_size = 20, lh = 25`）**：标准态（`Latin 10 px, Cjk 20 px, Space 5 px`）第 0 行 `"Play 按钮"` (`85 px`) + 第 1 行 `"测试 OK"` (`65 px`) = **`2` 行，`ContentSizeFitter` 高 `50.0 px`**；同名覆盖宽体 `Latin` (`15 px`) 热重导入当帧跳变为第 0 行 `"Play 按"` (`85 px`) + 第 1 行 `"钮测试"` (`60 px`) + 第 2 行 `"OK"` (`30 px`) = **`3` 行，高 `75.0 px`**。

---

## 6. 映射 `FA-01 ~ FA-08` 的可复现走查清单与自清理规程

### 6.1 夹具基准与隔离副本变异铁律

走查基于 `assets/canvas-font-assets/` 程序化几何子集字体夹具（单文件 `< 16 KB`，`OS/2.fsType = 0x0000`，含 `FONTS-LICENSE.txt`；画布 `BG = [20, 24, 32]`、`FG = [255, 255, 255]`、`font_size = 20.0`：`MeTestLatin` 宽 `10 px` 上半块、`MeTestCjk` 宽 `20 px` 下半块、`MeTestCollection` `#0` 宽 `10 px` 上半块 / `#1` 宽 `15 px` 全高块、`MeTestExtra` `'！'` 宽 `30 px` 上半块 / ASCII 宽 `15 px` 下半块）。**凡涉及改 `.meta`、移走放回或同名覆盖字体的用例（`FA-02b / FA-06 / FA-07`），必须先复制到`tmp/docs-artifacts/` 下的隔离暂存目录 `$stageDir` 内执行，严禁修改受 Git 跟踪的源夹具文件。**

### 6.2 `FA-01 ~ FA-08` 逐项走查映射总表

| 走查项 | 受检节点与复现步骤 | 定量布局真值（`lines / lh / pref / rect`） | 关键像素判据 `(x, y) -> RGB` 与诊断／撤销断言 |
| :--- | :--- | :--- | :--- |
| **`FA-01a`**<br/>默认栈混排与标准行高 | 选中 `Label_FA01_ProjectDefault`（`"UI中文Test"`, `scale=1.25`），核对主槽显示 `"Project Default (MeTestLatin #0)"` 并双端抓帧。 | `lines = 1`, `lh = 25.0`, `pref = 100 × 25`, `rect =` **`(40, 40, 100, 25)`** | `'U'` 上半 `(45,46)->FG, (45,56)->BG`；`'中'` 下半 `(70,46)->BG, (70,56)->FG`；同基线零跳变，`Asset=0, Glyph=[]`。 |
| **`FA-01b`**<br/>紧凑行高钳制 | 选中 `Label_FA01_TightScale`（`"UI中文Test"`, `scale=1.0`）核对 `max(20×1.0, 22) = 22.0`。 | `lines = 1`, **`lh = 22.0`**, `pref = 100 × 22`, `rect =` **`(200, 40, 100, 22)`** | `(205,45)->FG`、`(230,55)->FG`；`Asset=0, Glyph=[]`，`scene_dirty == false`。 |
| **`FA-02a/b`**<br/>`.ttc` 字面切换与同帧 `Apply` | 在隔离副本选中 `Label_FA02_TtcWide` 核对 `#1` 宽体（`FA-02a`） $\to$ 点 `[Locate]` 在 Font Importer 将 `Collection Face` 由 `#1` 改 `#0` 点 `[Apply]`（`FA-02b`）。 | `face=1`: **`130 × 25`** `(40, 90, 130, 25)` $\to$ `face=0`: 同帧缩至 **`100 × 25`** `(40, 90, 100, 25)` | `face=1` 全高块 `(47,96)->FG` 且 `(47,106)->FG`；切 `0` 当帧 `(47,106)->BG, (162,96)->BG`；`.ttc.meta` `guid` 恒为 `4d3a8322-…` 不变，`GlyphAtlas::reset` 无残影。 |
| **`FA-03`**<br/>定宽 `85 px` 混排断行 | 选中 `Wrap_FA03_Mixed85`（`"Play 按钮测试 OK"`, `w=85, wrap=true`, 垂直 `PreferredSize`）核对双端断行与 `Fitter`。 | `L0:"Play 按钮"(85)` + `L1:"测试 OK"(65)`，**`lines = 2`**, `pref = 150 × 50`, `rect =` **`(40, 140, 85, 50)`** | `L0`: `(45,146)->FG, (115,156)->FG`；`L1`: `(50,181)->FG, (100,171)->FG`；第 3 行 `(45,196)->BG`；同帧使用同一字体解析快照，等价布局键复用同一 `Arc<CachedLayout>`。 |
| **`FA-04a/b/c`**<br/>局部回退调序与单步撤销 | 选中 `Label_FA04_SharedSymbol`（`"OK！"`, `[Cjk, Extra]`），点击 `UiTextFbUp_1` 上移 `Extra`（`04b`），再按 **`1` 次 `Ctrl+Z`**（`04c`）。 | `04a`: **`40 × 25`** `(40,220,40,25)` $\to$ `04b`: **`50 × 25`** `(40,220,50,25)` $\to$ `04c`: **`40 × 25`** | `04a` 命中 `Cjk` 下半 `(70,226)->BG, (70,236)->FG`；`04b` 命中 `Extra` 上半 `(70,226)->FG, (85,226)->FG`；精确记 **1 笔** `"Reorder UI Text Fallback Fonts"`，单次 `Ctrl+Z` 完整还原。 |
| **`FA-05a`**<br/>缺字 `.notdef` 空心框与琥珀提示 | 选中 `Label_FA05_MissingGlyph`（`"测龘试"`）检查视口空心框、Inspector `UiTextMissingGlyphBanner` 与 Console 去重。 | `20 + 10 + 20 =` **`50 × 25`**，`rect =` **`(40, 270, 50, 25)`** | `'龘'` 左壁 `(62,281)->FG`、**透明内孔 `(65,281)->BG`**、右壁 `(68,281)->FG`；`Glyph=[0x9F98]` 单次告警零刷屏。 |
| **`FA-05b`**<br/>`UiInputField` 可编辑 `.notdef` | 运行态聚焦 `Input_FA05_EditableNotdef`（`"A龘B"`），按 `Home -> ArrowRight×2 -> Backspace` 删 `'龘'`，Editor 再点 `Stop`。 | `"A龘B"(30)` $\to$ **`"AB"(20, caret=1)`**，外框 `(200, 270, 160, 32)` | `'B'` 左移点亮 `(221,280)->FG` 且 `(231,280)->BG`；与 `FA-05a` 共享去重全场景共 `1` 条告警；`Stop` 恢复 `"A龘B"` 且 `scene_dirty == false`。 |
| **`FA-06`**<br/>缺字体 `!Font` 降级与放回自愈 | 在隔离副本移走 `MeTestLatin.ttf(.meta)` 观察 `Label_FA06_ExplicitLatin` 与 `!Font` 微章，再放回（含移入新子目录）观察首个发布帧恢复。 | 缺失期顺延 `Extra`：**`130 × 25`** `(40,330,130,25)` $\to$ 放回当帧恢复 `Latin`：**`100 × 25`** `(40,330,100,25)` | 缺失期 `(47,346)->FG`、`Asset=1`（`FileMissing`）、显示 `!Font` 且原 `guid` 保全；放回当帧 `(45,336)->FG, (45,346)->BG`、`Asset=0`、`!Font` 自动消失。 |
| **`FA-07`**<br/>宽体覆盖单帧 7 步热重导入 | 在隔离副本用宽体 `15 px` 版同名覆盖 `MeTestLatin.ttf`，核对首个发布帧 `FA-01a`、`Wrap_FA03_Mixed85` 与 Font Importer 样张。 | `FA-01a`: `(40,40,130,25)`；`Wrap_FA03_Mixed85`: **`lines = 3`**, **`pref = 180 × 75`**, `rect =` **`(40, 140, 85, 75)`** | 新增第 3 行 `"OK"` 点亮 `(47,196)->FG`；`GlyphAtlas::reset(&gpu)` 清零无边缘残影，`scene_dirty == false`。 |
| **`FA-08`**<br/>旧场景回归与双端打包全等 | 跑 `--verify-canvas-editor` / `--verify-canvas-content-fit`；执行 `me-cli build` 独立运行 `1280×720` 与 `1024×768` 对账 Editor Game PNG（按系统规格 §3.5、§4.4 核对独立包闭包、WebGPU 首帧及 `fsType=0x0002` 阻断）。 | 双分辨率全节点度量与 `FA-01..05` 一致；`build-manifest.ron` `fonts_packaged == 4` | 旧工程 `0` 新建 `FontSettings.ron`；独立包 vs Editor Game 双分辨率 **RGBA `max_abs_diff == 0`**；受限嵌入字体准确报 `FontEmbeddingRestricted`。 |

- **配套编辑器 UI 自检与强制清理**：`--verify-canvas-font-assets` 同步断言 `Project Settings > Text & Fonts`（状态 A 零写盘、`16/16` 上限、`GuidConflict` 防误绑、`Play` 锁定、`880×640` 滚动）、Font Importer（8 步错误卡、一键重置 `face_index = 0`、样张隔离预览）及 `UiText`（拾取过滤、`NOOP` 幂等、四类复合组件跳转、密码框 `'*'` 回退与 `200 px` 窄栏 `"::"` 冒泡命中）。全部变异副本、打包二进制与抓帧 PNG 写入`tmp/docs-artifacts/` 下的隔离暂存目录 `$stageDir` 并在脚本 `finally` 块强制销毁，`docs/` 保持 `0` 临时文件污染。

### 6.3 Importer 与字体栈走查回填（task_fdf19896）

固定 Windows x64 Release Editor `target/canvas-font-editor-release-ef9ce8a/bin/me-editor.exe`，提交 `ef9ce8a`，SHA-256 `6137aa608709c9f96fa68e0aba26e54267a8a1af17676d8f79ce688d19835cb8`。本轮复算程序和三份 QA 上游回执指纹，从同提交提取 22 个 FA 夹具文件并验证 ZIP。以 `--nographics --verify-canvas-font-assets <证据目录>/offscreen --project <证据目录>/native-fixture` 执行，退出 `0`。固定夹具的两档 Game 抓帧均使用字体 epoch `1`，22 个项目文件指纹保持。 [离屏日志][fa-visual-log] · [证据索引][fa-visual-index] · [夹具 ZIP][fa-visual-zip]

| 走查项 | 操作、实测与判定 | 证据 |
| --- | --- | --- |
| Importer 字面 Apply（FA-02） | 离屏通过。真 TTC 通过步进和 Apply 从 `#0→#1`，GUID 恒定。固定 FA 回执另覆盖 `#1→#0` 后首个发布帧在两档均从 `130×25` 变为 `100×25`。 | [离屏日志][fa-visual-log] · [FA 回执][fa-visual-qa] |
| 错误与恢复 | 离屏通过已测场景。截断 TTC 后 Apply 保持上次侧车字节，场景干净。半写延迟发布，恢复完整字节后结束等待。构造 WOFF2 无新增侧车。6 个重试间隔保持 epoch，完整内容只发布一次，同指纹去重。8 类错误卡及越界重置按钮的原生逐键见下表。 | [离屏日志][fa-visual-log] |
| 工程字体栈 A／B | 离屏通过。打开 `Text & Fonts` 窄窗浏览零写盘，Initialize 创建确定性配置；独立 Undo 恢复无文件，Redo 后验证上限 `16/16`、`880×640` 最大滚动 `527.0 px`、系统回退开关中心命中及 Play 禁止写盘。 | [离屏日志][fa-visual-log] |
| 工程字体栈 C／D | 同源 `me-project` 定向测试 2/2 通过，验证 A/B/C/D 载入、保序去重、损坏 RON 和超版本隔离、拒绝普通写入且保留原字节，以及显式覆盖恢复 B。完整 Settings 页面仍需核对 C／D 徽章、警告条和 Reload／Overwrite 后的返焦。 | [配置四态定向日志][fa-visual-settings] |
| 局部拾取与调序（FA-04） | 离屏通过。拾取器使用 AND 查询，方向键和 Enter 选中。主槽提交 1 笔 `Set UI Text Font`，同值重选零事务，一次 Undo 还原。上移回退项提交 1 笔 `Reorder UI Text Fallback Fonts`，一次 Undo 恢复原顺序。固定 FA 两档宽度均为 `40→50→40 px`。 | [离屏日志][fa-visual-log] · [FA 回执][fa-visual-qa] |
| 缺字体与缺字（FA-05／06） | 同候选通过。缺字体首帧顺延，度量 `100→130→100 px`；缺字 U+9F98 的透明内孔与边线由固定像素探针通过。无头实测样张 20 个覆盖字符、5 个缺字，预览隔离。原生徽章阅读及恢复消隐待测。 | [离屏日志][fa-visual-log] · [FA 回执][fa-visual-qa] |
| 输入光标与热更（FA-05b／07） | 离屏通过。输入缺字删除后为 `AB`、caret `1`，Stop 恢复。实测半写期间 Scene／Game 像素、度量和光标保持；发布 epoch `1→2` 时布局宽 `48→74 px`、caret X `129.00→154.60 px`，两视口在各自 epoch 像素一致。样张收到内部重放的中文 IME 提交。 | [离屏日志][fa-visual-log] · [FA 回执][fa-visual-qa] |
| 200 px 显示与命中 | 离屏通过。Importer 7 个、UiText 11 个控件中心命中，各热区至少 `20×20 px`，水平溢出 `0 px`，样张井宽 `184 px`。测量来自离屏控件树。 | [离屏日志][fa-visual-log] |
| 默认度量、断行、独立包（FA-01／03／08） | 复用签收回执。默认栈两种行高为 `25/22 px`，`85 px` 混排两行。Windows 独立包两档与 Editor Game 全帧差 `0 LSB`。生产 WebGPU 两档帧 0 及四个预加载故障通过，原八组超差证据保留。 | [整单 QA 回执][fa-visual-qa] · [台账提交][fa-visual-ledger] |

#### 原生桌面差额

以下操作本轮未执行，实际 DPI、客户区和实际栏宽留空。现场使用同指纹 Editor 和隔离 FA 副本，证据写入 `tmp/docs-artifacts/testing-batches/canvas-font-assets/task_fdf19896/`。 [证据索引][fa-visual-index]

| 现场项目 | 复现与通过判据 |
| --- | --- |
| 字面 Apply 与错误卡 | 编辑 `MeTestCollection.ttc` 字面，观察 Unapplied、Revert、Apply 和首帧宽度。逐类注入 §1.3 的异常；对越界索引实际点击 Reset Face Index to 0 & Apply，并核对 GUID 与恢复画面。 |
| 工程字体栈四态 | 用独立副本执行缺省浏览、初始化、显式开启系统回退、损坏文件后 Reload／Overwrite。记录各状态徽章与警告、文件指纹、撤销隔离、键盘焦点。 |
| 局部拾取、调序、失效恢复 | 真实点击拾取与重排，单次撤销；移走／放回字体和侧车，采集 `!Font`、缺字横幅、状态恢复及诊断去重。 |
| 输入与窄栏 | 真实中文 IME 测样张和搜索框预编辑、候选锚点、提交及 Esc。实拖分栏至 `200 px`，登记 DPI 与实际栏宽、控件中心和文字截断情况。 |

**退回复验准备。** 从 22 文件的 FA ZIP 分别提取确定性基准（B）、TTC 字面越界（仅 `face_index: 2`）、旧工程缺省（A）、显式系统回退（C）和配置版本隔离（D）五个独立项目。每份变异仅改动或移除目标配置文件。固定 `ef9ce8a` Editor 以 `--nographics` 打开五份 Main，均退出 `0` 并返回 Editor Ready，预置文件指纹保持。当前会话仅具备无头验收条件，实际 Apply 与错误卡恢复、四态徽章与返焦、拾取调序撤销、缺字、IME 候选窗及 `200 px` 栏宽命中仍待 Windows 桌面实测。 [复验项目、注入点及启动回执][fa-desk-preflight]

[fa-visual-log]: ../../tmp/docs-artifacts/testing-batches/canvas-font-assets/task_fdf19896/offscreen/canvas-font-editor.txt
[fa-visual-index]: ../../tmp/docs-artifacts/testing-batches/canvas-font-assets/task_fdf19896/evidence-index.json
[fa-visual-zip]: ../../tmp/docs-artifacts/testing-batches/canvas-font-assets/task_fdf19896/native-fixture-ef9ce8a.zip
[fa-visual-qa]: ../../tmp/docs-artifacts/testing-batches/canvas-font-assets/task_4bbc6c87/final-review/receipt.json
[fa-visual-settings]: ../../tmp/docs-artifacts/testing-batches/canvas-font-assets/task_fdf19896/settings-tests.log
[fa-visual-ledger]: https://github.com/lyzardiar/MEgine/commit/e07ce09bfd6ae04d62d09b040cf17a7c8fff210b
[fa-desk-preflight]: ../../tmp/docs-artifacts/testing-batches/canvas-font-assets/task_fdf19896/producer-recheck/desktop-preflight.json
