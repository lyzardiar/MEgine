# Canvas 本地化字符串表、占位参数与运行态语言切换规格

- **文档路径**：`docs/designs/canvas-localization.md`
- **关联任务**：`task_4e5ba4cb`
- **状态**：Approved Specification（供程序实现、界面走查与批次验收执行）
- **上游对齐基线**：`scripts/check-arch.py` · `scripts/check-frost-asset-meta.py` · `crates/me-scene/src/{canvas.rs, format.rs}` · `crates/me-ui/src/text.rs` · `crates/me-ui-bridge/src/{canvas.rs, canvas_content_fit.rs, canvas_fit_scroll.rs, canvas_draw.rs, canvas_dropdown.rs, canvas_input_field.rs}` · `docs/designs/{canvas-font-assets.md, canvas-content-fit.md, canvas-standard-controls.md}`
- **写作准则**：ASD-STE100（主动语态、单一职责短句、术语一致、零歧义）

---

## 0. 设计目标与跨模块统一契约

本规格在现有 [canvas.rs](file:///G:/work/github/MEgine/crates/me-scene/src/canvas.rs)（`UiText`）、[canvas-font-assets.md](file:///G:/work/github/MEgine/docs/designs/canvas-font-assets.md)（项目字体栈与多语种逐簇回退）以及 [canvas-content-fit.md](file:///G:/work/github/MEgine/docs/designs/canvas-content-fit.md)（四阶段共享布局与 `ScrollRect` 钳制）基础上，定义项目字符串表、稳定词条身份、显式命名占位参数、五级语言回退瀑布与同帧零延迟语言切换体系，强制锁定以下六项核心契约：

1. **作者字面量与派生译文严格隔离**：完整保留 `UiText.text: String` 为纯字面量作者字段。未启用本地化绑定的 `UiText` 100% 走原字面量快路径；启用本地化时，解析后的译文仅写入运行期派生缓存供测量与绘制共享读取，**绝不覆写 `UiText.text` 作者值，绝不污染场景脏标**。
2. **双键稳定词条身份**：每个词条同时具备不可变数值 ID `entry_id: u64`（改可读键名不断场景绑定）与唯一规范化可读键 `key: String`；字符串表资产 `*.loctable.ron` 配备 `.meta` 侧车（`AssetGuid` 主身份）。
3. **显式命名占位符与防注入单遍替换**：仅允许 `{param_name}` 显式命名占位符与 `{{` / `}}` 转义（禁止隐式位置 `{0}` 或 `{}`）；参数值执行单遍非递归替换，参数缺失时原样保留可见标记 `"{param_name}"` 并单次去重告警。
4. **五级确定性语言与缺键回退瀑布**：按“精确匹配 -> 显式回退链 -> BCP-47 父标签剥离 -> 工程默认语言 `default_locale` -> 纯 ASCII 可见缺键哨兵 `"[!<key>]"`”顺序求解，杜绝空白隐身控件。
5. **同帧 6 步零延迟布局刷新与连续切换合并**：同一帧内多次调用 `setLocale` 合并为最终目标语言执行 1 次求解，在同一帧内依次完成译文更新、复合控件同步、多语种塑形、四阶段 `CanvasAutoLayout` 重排、`ScrollRect` 可滚边界硬钳制与命中热区同步。
6. **单文件行数门禁合规**：[text.rs](file:///G:/work/github/MEgine/crates/me-ui/src/text.rs)（`587` 行）与 [canvas.rs](file:///G:/work/github/MEgine/crates/me-ui-bridge/src/canvas.rs)（`501` 行）均已接近 `check-arch.py` 的 `600` 行软上限，全部新增本地化逻辑必须拆入独立新子模块。

---

## 1. 模块切分、字符串表资产、键与语言规则及工程配置契约

### 1.1 跨 Crate 模块切分与行数预算（对齐 `scripts/check-arch.py`）

| 所属 Crate | 模块路径 | 行数预算 | 核心职责与隔离边界 |
| :--- | :--- | :---: | :--- |
| `me-project` | `crates/me-project/src/localization_settings.rs`（新增） | `<= 240` 行 | 定义零 ECS 依赖的 `ProjectLocalizationSettings`（`ProjectSettings/LocalizationSettings.ron`）、BCP-47 语言规范化函数 `normalize_locale_tag` 与回退链无环校验 |
| `me-asset` | `crates/me-asset/src/meta.rs`（微调） + `src/string_table.rs`（新增） | `<= 360` 行 | 新增 `ImporterKind::StringTable`；定义 `StringTableAsset`（`*.loctable.ron`）、占位符语法预检、`MECOOK02` 烘焙编解码与只读 `StringTableIndex` |
| `me-scene` | `crates/me-scene/src/localization.rs`（新增） + `format/legacy/v{N}.rs` | `<= 280` 行 | 定义 `StringTableRef`、`LocalizedParamValue`、`LocalizedTextBinding`、Dropdown 选项键扩展及参数化 `N -> N + 1` 场景升版 |
| `me-ui-bridge` | `crates/me-ui-bridge/src/canvas_localization.rs`（新增） | `<= 380` 行 | 维护 `LocalizationRuntime`、五级回退求解器、单遍参数格式化器、派生缓存 `ResolvedCanvasTexts` 与同帧布局失效联动 |
| `me-script` | `crates/me-script/src/localization_api.rs`（新增） | `<= 240` 行 | 暴露零 `serde_json` 的 QuickJS `Localization.*` 与 `uiText.setLocalizationKey / setLocalizationParam` 接口 |
| `me-editor` | `crates/me-editor/src/{localization_ui.rs, headless_localization.rs}`（新增） | 各 `<= 420` 行 | 实现 StringTable 检视／编辑器、Inspector `UiText` 词条绑定器、视口顶栏 `LocalePreview` 下拉框及 `--nographics --verify-localization` |
| `scripts` | `scripts/check-frost-asset-meta.py`（微调） | `<= 150` 行 | 在 `assets/` 原生资产检查中纳入 `.loctable.ron` 与非空 `.loctable.ron.meta` 配对门禁 |

---

### 1.2 稳定词条键（Entry Key）与 BCP-47 语言标签规则

#### 1.2.1 词条双键稳定身份与命名约束

1. **双键结构**：`StringTableEntry` 同时持久化 `entry_id: u64`（表内单调递增非零整数 ID，重命名可读 `key` 时保持不变）与 `key: String`（人类可读规范键）。
2. **`key` 合法性规则**：
   - 长度闭区间为 **`1..=128` 字节**，严格匹配 ASCII 正则：`^[A-Za-z0-9_]+([./:-][A-Za-z0-9_]+)*$`（例如 `"hud.btn_confirm"`、`"quest:main/step_01"`）。
   - 严禁首尾或内部空白字符、控制字符、花括号 `{}` 或连续分隔符 `..`。
   - **同表唯一性门禁**：同一 `StringTableAsset` 内若出现重复 `entry_id`（或 `entry_id == 0`）报 `LocalizationImportError::DuplicateOrZeroEntryId`；若出现重复 `key`（大小写敏感）报 `LocalizationImportError::DuplicateEntryKey`，导入期直接拒绝损坏表进入烘焙缓存。

#### 1.2.2 BCP-47 语言标签规范化规则（`normalize_locale_tag`）

所有输入语言标签（配置文件、字符串表列键、脚本 `setLocale` 参数）在入口统一执行规范化：
1. 修剪首尾 ASCII 空白并将下划线 `_` 替换为连字符 `-`；
2. 按 `-` 切分子标签校验语法 `language ["-" script] ["-" region]`：
   - `language`：`2..=3` 个 ASCII 字母，统一转为**全小写**（如 `"EN"` -> `"en"`，`"ZH"` -> `"zh"`）；
   - `script`（可选）：精确 `4` 个 ASCII 字母，转为**首字母大写、其余小写**（如 `"hans"` -> `"Hans"`）；
   - `region`（可选）：精确 `2` 个 ASCII 字母（转为**全大写**，如 `"cn"` -> `"CN"`）或 `3` 位数字（如 `"419"`）。
3. 示例：`"zh_cn"` -> `"zh-CN"`，`"EN_us"` -> `"en-US"`，`"zh_HANT_tw"` -> `"zh-Hant-TW"`。不满足上述结构的空串或非法字符串返回 `LocalizationError::InvalidLocaleTag`。

---

### 1.3 字符串表资产（`*.loctable.ron`）与工程配置（`ProjectSettings/LocalizationSettings.ron`）

1. **字符串表资产结构（配对 `schema_version: 2, importer: StringTable` 的 `.loctable.ron.meta`）**：
   ```rust
   #[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
   pub struct StringTableAsset {
       pub schema_version: u32,                    // 当前固定为 1
       pub table_name: String,                     // 逻辑表名（如 "UiQuest"）
       pub next_entry_id: u64,                     // 下一个待分配单调 entry_id (>= 1)
       pub entries: Vec<StringTableEntry>,         // 按 entry_id 升序稳定存储
   }

   #[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
   pub struct StringTableEntry {
       pub entry_id: u64,
       pub key: String,
       /// 键为规范化 BCP-47 标签，值为译文模板；未翻译语种省略键或设为空串 ""。
       pub translations: BTreeMap<String, String>,
       #[serde(default, skip_serializing_if = "String::is_empty")]
       pub comment: String,
   }
   ```
2. **工程级默认配置 `ProjectSettings/LocalizationSettings.ron`**（无 `.meta` 侧车，与 `FontSettings.ron` 同构）：
   ```rust
   pub const PROJECT_LOCALIZATION_REL_PATH: &str = "ProjectSettings/LocalizationSettings.ron";

   #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
   pub enum StartupLocalePolicy {
       #[default]
       DefaultLocale,               // 每次启动确定性进入 default_locale（自动化验收与默认项目行为）
       SavedUserPreferenceOrDefault // 优先读取 Save/localization_user.ron，不存在或不在支持列表时回退 default_locale
   }

   #[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
   pub struct ProjectLocalizationSettings {
       pub schema_version: u32,                          // 固定为 1
       pub default_locale: String,                       // 默认 "en-US"，必须属于 supported_locales
       pub supported_locales: Vec<String>,               // 有序去重规范化标签列表，默认 ["en-US"]
       #[serde(default)]
       pub startup_policy: StartupLocalePolicy,
       #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
       pub fallback_chains: BTreeMap<String, Vec<String>>, // 如 "zh-TW": ["zh-HK", "zh-CN"]
       #[serde(default)]
       pub tables: Vec<StringTableRef>,                  // 全局按序查找注册表（GUID 优先 + 路径回退）
   }
   ```
3. **旧工程零磁盘污染铁律**：当工程不存在 `ProjectSettings/LocalizationSettings.ron` 时，Editor 与 Player 在内存中只读合成默认实例（`default_locale = "en-US"`, `supported_locales = ["en-US"]`, `tables = []`），**严禁在打开旧工程或运行测试时自动向磁盘写入该文件或置脏场景**。运行期玩家切语言偏好仅允许写入可写沙箱 `Save/localization_user.ron`，严禁修改 `ProjectSettings/LocalizationSettings.ron`。

---

## 2. 显式占位参数语法、五级回退瀑布与字面量兼容契约

### 2.1 `UiText` 字面量 100% 兼容与绑定组件契约

1. **纯字面量零回归兼容**：
   - `crates/me-scene/src/canvas.rs` 中的 `UiText` 保持既有 8 个核心字段与默认值（`text: "New Text"` 等）不变。
   - 新增可选绑定组件 `LocalizedTextBinding`（在 `EntityRecord` 末尾挂载可选字段 `#[serde(default, skip_serializing_if = "Option::is_none")] pub localized_text: Option<LocalizedTextBinding>`，普通 `UiText` 落盘零额外行）：
     ```rust
     #[derive(Component, Clone, Debug, Default, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
     pub struct LocalizedTextBinding {
         pub enabled: bool,
         #[serde(default, skip_serializing_if = "Option::is_none")]
         pub table: Option<StringTableRef>,     // None 表示按工程 LocalizationSettings.tables 顺序检索
         #[serde(default, skip_serializing_if = "Option::is_none")]
         pub entry_id: Option<u64>,             // 优先按稳定 entry_id 命中，改键名不断链
         pub key: String,                       // 可读键（entry_id 未设或跨表回退时按 key 匹配）
         #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
         pub params: BTreeMap<String, LocalizedParamValue>,
     }
     ```
2. **字面量与本地化优先级规则**：
   - 当实体未挂载 `LocalizedTextBinding` 或 `binding.enabled == false` 时，100% 使用 `UiText.text` 字面量。
   - 当 `binding.enabled == true` 时，测量与渲染统一读取运行期派生表 `ResolvedCanvasTexts::get(entity)`，**`UiText.text` 保持原作者字面量只读不变**；停用或移除 `LocalizedTextBinding` 当帧立即恢复显示原 `UiText.text`。
   - 若旧脚本或 `ButtonClickBinding::SetText` 直接向挂载了活跃 `LocalizedTextBinding` 的实体执行显式字面量覆盖写入，自动置 `binding.enabled = false` 切回字面量模式，确保既有按钮改字行为零失效。

---

### 2.2 显式命名占位参数语法与参数缺失／多余处理

1. **模板语法（EBNF）**：
   ```ebnf
   template       = { literal_char | escaped_brace | placeholder } ;
   escaped_brace  = "{{" | "}}" ;                       (* 分别输出单个 '{' 或 '}' *)
   placeholder    = "{" , param_ident , "}" ;
   param_ident    = ( ALPHA | "_" ) , { ALNUM | "_" } ; (* 长度 1..=64，禁止数字开头如 {0} 及空 {} *)
   ```
   - 导入期校验：任何未配对的孤立 `{` 或 `}`、空 `{}` 或位置索引 `{0}` 在 `StringTableAsset` 解析时直接返回 `LocalizationImportError::MalformedPlaceholderSyntax { key, locale, byte_offset }`。
2. **参数值类型与确定性格式化（零宿主 OS 区域漂移）**：
   ```rust
   #[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
   pub enum LocalizedParamValue {
       Text(String),
       Int(i64),
       Float { value: f64, precision: u8 }, // precision 钳制 0..=6；-0.0 归一为 +0.0；非有限值输出 "0" 并单次 WARN
   }
   ```
   - **单遍非递归防注入铁律**：格式化器对模板扫描 **仅 1 遍**。当 `{player}` 替换为玩家输入的字符串 `"Hero {gold}"` 时，结果中的 `"{gold}"` 作为纯文本保留，**严禁二次展开**，彻底阻断占位符注入与递归死循环。
3. **参数缺失与多余参数确定性真值**：
   - **参数缺失（Missing Parameter）**：若译文模板含 `{bonus}` 而 `binding.params` 未提供 `"bonus"`，**绝不清空整句、绝不报错崩溃、绝不回退其他语言**——在该槽位原样输出字面量 **`"{bonus}"`**（例如 `"Bonus: {bonus} GP"`），并按 `(table_guid, key, resolved_locale, param_name)` 去重输出 **1 条 `WARN`**；脚本随后调用 `setLocalizationParam("bonus", Int(250))` 时同帧刷新为 `"Bonus: 250 GP"`。
   - **多余参数（Unused Parameter）**：`binding.params` 中未被当前语种模板引用的键值静默保留在 `params` 映射内（零告警），切回引用该参数的语种时立即生效。

---

### 2.3 五级语言与缺键回退瀑布（Fallback Waterfall）

设当前激活语言为 $L_{\text{active}}$，工程默认语言为 $L_{\text{default}}$。词条查询首先定位目标词条（指定 `table` 时仅查该表：`entry_id` 优先、`key` 回退；`table == None` 时按 `LocalizationSettings.tables` 注册序找到首个含该词条的表），随后按以下确定性瀑布构造去重候选语言链 $C = [L_0, L_1, \dots]$ 并取首个满足 **`translations.get(L)` 存在且非空串 `""`** 的译文（若确需显式渲染空文本，使用转义零宽语义或显式空字面量模式；空串 `""` 统一视为“该语种尚未翻译”自动继续向下回退）：

| 优先级 | 回退阶段 | 候选语言生成与判定规则 | 诊断日志纪律 |
| :---: | :--- | :--- | :--- |
| **L1** | **激活语言精确命中** | 尝试 $L_{\text{active}}$（如 `"zh-TW"`） | 无告警 |
| **L2** | **显式配置回退链** | 若 `fallback_chains` 定义了 $L_{\text{active}}$（如 `["zh-HK", "zh-CN"]`），按序追加（维护 `visited` 集合阻断配置环路） | 无告警 |
| **L3** | **BCP-47 父标签剥离** | 对前序语言从右向左剥离子标签（如 `"zh-Hant-TW" -> "zh-Hant" -> "zh"`） | 无告警 |
| **L4** | **工程默认语言兜底** | 追加工程 `default_locale`（如 `"en-US"`）及其父标签 `"en"` | 仅在开启调试开关时按 `(key, L_active)` 单次记 `DEBUG` |
| **L5** | **终极缺键／缺表哨兵** | 若：① `key` 为空串 -> 返回原 `UiText.text`；<br/>② 引用表资产缺失／损坏，或词条不存在，或全部语言译文均为空 -> 返回纯 ASCII 可见哨兵 **`"[!<key>]"`**（如 `"[!hud.missing_key]"`） | 按 `(table_guid, key)` 全局去重输出 **1 条 `WARN`**（采用纯 ASCII `[!...]` 确保在任意子集字体下零 `.notdef` 豆腐块且保持按钮可点体积） |

---

## 3. 运行态与编辑态语言切换、同帧布局刷新及保存重开契约

### 3.1 运行态连续切换合并与编辑态零脏标预览

1. **运行态 API 与同帧连续切换合并（Coalescing）**：
   - Rust `LocalizationRuntime` 与 QuickJS 全局对象 `Localization` 暴露：`getLocale(): string`、`setLocale(tag: string): boolean`、`getSupportedLocales(): string[]`、`resolve(key: string, params?: Record<string, string | number>): string`，以及组件级 `uiText.setLocalizationKey(key)`、`uiText.setLocalizationParam(name, value)`、`uiText.clearLocalizationParams()`。
   - **同帧合并铁律**：若同一逻辑帧内脚本连续执行多次切换（如 `setLocale("en-US") -> setLocale("fr-FR") -> setLocale("zh-CN")`），仅在内存更新 `pending_locale` 与单调世代号 `locale_epoch += 1`；直到本帧进入 `Stage::PostUpdate` / `CanvasFrame::rebuild` 前才执行 **1 次** 批量词条重解析与文本塑形，中间态 `"fr-FR"` 产生 **`0` 次塑形、`0` 次图集上传与 `0` 次布局重排**。若目标语言规范化后等于生效语言且无参数变化，直接短路为 No-op。
   - 若传入非法标签或不在 `supported_locales` 内的未知标签：`InvalidLocaleTag` 返回 `false` 并单次 `WARN` 保持当前语言不变；合法但未列入 `supported_locales` 的区域变体（如系统传入 `"zh-SG"`）允许通过第 2.3 节回退链解析至 `"zh"` / `"zh-CN"` / `default_locale`。
2. **Editor 编辑态语言预览隔离**：
   - Scene / Game 视口工具栏提供 `Preview Locale` 下拉选择器（默认跟随工程 `default_locale`）。
   - 切换 `EditorToolState.preview_locale` 仅刷新编辑视口派生缓存 `ResolvedCanvasTexts`，**严禁置位 `EditorState.scene_dirty`、严禁向 `TransactionLog` 压入撤销记录、严禁修改磁盘配置文件或 `UiText.text`**。
   - `Enter Play` 时按工程 `startup_policy` 初始化独立运行态语言；`Exit Play (Stop)` 时销毁运行态修改，同帧恢复编辑态原 `preview_locale`、原 `scene_dirty` 与撤销重做栈。

---

### 3.2 语言切换同帧 6 步零延迟刷新流水线

```mermaid
flowchart LR
    S1["1. 检测 locale_epoch / table_rev / param_rev 变更\n生成最新 ResolvedCanvasTexts"] --> S2["2. 同步复合控件派生文本\n(Dropdown 标题+展开项 / InputField 占位符)"]
    S2 --> S3["3. 接入 CanvasFontCatalog 多语种字体栈\n命中或填充 TextEngine 塑形缓存"]
    S3 --> S4["4. CanvasAutoLayout 四遍求解\n(Pass1 测宽 -> Pass2 排宽 -> Pass3 折行测高 -> Pass4 排高)"]
    S4 --> S5["5. Pass 5 ScrollRect 边界重算\ntop_scroll = clamp(top_scroll, 0, max(0, C_h - V_h))"]
    S5 --> S6["6. 同步裁剪框、点击命中盒与焦点环\n同帧提交 TextQuadInstance 渲染"]
```

1. **测量与绘制同源保证**：`CanvasAutoLayout::measure_node`（[canvas_content_fit.rs](file:///G:/work/github/MEgine/crates/me-ui-bridge/src/canvas_content_fit.rs)）与 `canvas_draw`（[canvas_draw.rs](file:///G:/work/github/MEgine/crates/me-ui-bridge/src/canvas_draw.rs)）统一调用 `effective_ui_text(world, resolved_texts, entity)` 获取同一 `&str` 切片。
2. **往返切换塑形缓存 100% 命中**：由于 `TextEngine` 的 `LayoutKey` 以解析后的最终显示字符串 `text: String`、量化字号与折行宽度为键，执行 `en-US -> zh-CN -> en-US` 连续切换时，第二次回到 `en-US` 直接 O(1) 命中已驻留的 `CachedLayout` 与 `GlyphAtlas` 纹素，零重复光栅化且几何像素 `100%` 逐位还原。
3. **复合控件联动边界**：
   - **`UiDropdown`**：`DropdownOption` 新增可选 `#[serde(default, skip_serializing_if = "String::is_empty")] pub localization_key: String`。语言切换当帧同步更新主按钮 `caption_text` 显示文本；若下拉弹层当前正处于展开态，当帧同步更新弹层内全部选项行文本与尺寸，**保留当前选中 `value` 索引、展开状态与键盘高亮项不变**。
   - **`UiInputField`**：关联的 `placeholder_entity` 若挂载 `LocalizedTextBinding`，在输入框为空时随语言切换实时更新占位提示语；但**用户已输入的 `UiInputField.text`、光标选区与正在进行的 IME 预编辑串严禁被语言切换覆盖或清空**。

---

### 3.3 场景保存重开（`N -> N + 1`）、撤销重做与热重导入契约

1. **参数化场景归档升版（`N -> N + 1`）**：合入时读取主线 `crates/me-scene/src/format.rs` 的 `SCENE_SCHEMA_VERSION` 记为 `N`（当前基线 `16` / `MSCENE16`），新增 `format/legacy/v{N}.rs` 冻结历史布局（填充 `localized_text: None` 及空 `DropdownOption.localization_key`），递增至 `N + 1`（`17` / `MSCENE17`）。所有 `v2..v{N}` 历史 `.mscene.ron` 与 `.mscene.bin` 无损加载且 `scene_dirty == false`。
2. **保存重开幂等**：`capture_scene_document` 同时保存原 `UiText.text` 作者字面量与 `localized_text: Option<LocalizedTextBinding>`；`Save -> Reopen` 产出的 `.mscene.ron` 字节级 100% 一致，且与 `.mscene.bin` 解码结构满足 `PartialEq` 完全相等。
3. **Inspector 单事务撤销与 `.loctable.ron` 热重导入**：在 Inspector 绑定／修改词条键或参数均封装为单笔 `TransactionLog` 操作，支持 `Ctrl+Z / Ctrl+Y` 同帧恢复文本与自适应布局；外部或面板保存更新 `.loctable.ron` 时递增 `table_revision`，当帧自动重跑第 3.2 节 6 步管线刷新全部引用节点。

---

## 4. 原创多语种双端验收夹具、折行真值表与后台验证规程

### 4.1 零系统字体漂移的确定性夹具设计（`assets/canvas-localization/`）

为彻底消除不同机器系统字体的字宽差异，夹具将 `allow_system_fallback` 锁为 `false`，使用与 [canvas-font-assets.md](file:///G:/work/github/MEgine/docs/designs/canvas-font-assets.md) 第 4.1 节同构的程序化几何子集字体构造器生成可分发测试字体（单文件 `< 8 KB`，`CC0-1.0 / MIT` 许可，`unitsPerEm = 1000, ascent = 800, descent = -200, lineGap = 0`）：
- **`Fonts/MeLocLatin.ttf`（主字体，`GUID: 31a8d042-7c91-54e0-9b14-62a51f09c301`）**：收录全部 95 个可打印 ASCII（`0x20..=0x7E`）；在 `font_size = 20.0` 下，空格 `' '`（`0x20`）精确推进 **`5.0 px`**（`250 units`），其余全部可见 ASCII（`0x21..=0x7E`）精确推进 **`10.0 px`**（`500 units`）。
- **`Fonts/MeLocCjk.ttf`（回退字体，`GUID: 74e2c119-5a08-5d32-8c61-90b42e18a402`）**：收录本夹具所需的简体／繁体汉字子集（`任务收集金币确认选择语言已切换且布局与滚动边界在同帧更新请输入昵称`）；在 `font_size = 20.0` 下，每个汉字精确推进 **`20.0 px`**（`1000 units`）。
- 全局文本测试参数统一设为 `font_size = 20.0`、`line_height_scale = 1.25`，单行高精确恒为：
  $$\text{line\_height} = \max(20.0 \times 1.25,\ 20.0 + 2.0) = 25.0\ \text{px}$$

#### 4.1.1 工程配置与字符串表 `tables/UiQuest.loctable.ron`（`GUID: 9b50e314-2d11-58a9-a4c0-18f73d22b503`）

- `ProjectSettings/LocalizationSettings.ron`：`default_locale = "en-US"`，`supported_locales = ["en-US", "fr-FR", "zh-CN", "zh-TW"]`，`fallback_chains = { "zh-TW": ["zh-CN"] }`，`tables = [UiQuest]`。
- `UiQuest.loctable.ron` 核心词条表：

| `entry_id` | `key` | `"en-US"`（默认兜底） | `"fr-FR"`（中等长度） | `"zh-CN"`（紧凑短文案） | `"zh-TW"`（测试回退链） |
| :---: | :--- | :--- | :--- | :--- | :--- |
| `1` | `"hud.btn_confirm"` | `"CONFIRM ORDER"` (`125 px`) | `"CONFIRMER"` (`90 px`) | `"确认"` (`40 px`) | `""` *(未译 -> L2 回退 `zh-CN` `"确认"`)* |
| `2` | `"quest.desc"` | `"Quest {player}: collect {gold} gold coins from dark ruins and return to base camp before dawn."` | `"Quete {player}: ramassez {gold} pieces et rentrez vite au camp."` | `"任务 {player} 收集 {gold} 金币"` | `""` *(未译 -> L2 回退 `zh-CN`)* |
| `3` | `"hud.bonus_tip"` | `"Bonus: {bonus} GP"` | `"Prime: {bonus} GP"` | `"奖励 {bonus} GP"` | `""` |
| `4` | `"status.server"` | `"SERVER ONLINE"` (`125 px`) | `""` *(未译 -> L4 回退 `en-US`)* | `""` *(未译 -> L4 回退 `en-US`)* | `""` *(L2 `zh-CN` 空 -> L4 回退 `en-US`)* |
| `5` | `"banner.notice"` | `"System language switched: layout bounds and scroll limits update same frame."` | `"Langue changee: limites mises a jour."` | `"语言已切换且布局与滚动边界已在同帧更新"` | `""` |

#### 4.1.2 主场景 `scenes/Main.mscene.ron`（`GUID: c418a720-6f33-51c8-9e42-55d01a88e604`）关键控件结构

画布 `HudCanvas` 配置 `ScreenSpaceOverlay` + `ScaleWithScreenSize(reference = (1280.0, 720.0), match_width_or_height = 0.5)`：
1. **`BtnConfirm`**：挂载 `HorizontalLayoutGroup(padding = [12, 12, 8, 8])` + `ContentSizeFitter(Horizontal = PreferredSize, Vertical = PreferredSize)`，内含子 `UiText` 绑定 `entry_id = 1 ("hud.btn_confirm")`（按钮总宽 `= text_pref_w + 24.0`，总高 `= 25.0 + 16.0 = 41.0 px`）。
2. **`QuestScroll`**：`ScrollRect(movement_type = Clamped)`，视口 `Viewport` 固定尺寸 `(160.0, 75.0)`（可视 `3` 行），`Content` 固定宽 `final_w = 160.0 px`、挂载垂直 `ContentSizeFitter(Vertical = PreferredSize)` 与 `UiText(wrap = true)`，绑定 `entry_id = 2 ("quest.desc")`，初始参数 `params = { "player": Text("Hero"), "gold": Int(120) }`。
3. **`BonusLabel`**：绑定 `entry_id = 3 ("hud.bonus_tip")`，初始 `params = {}`（**故意缺失 `"bonus"` 参数**）。
4. **`MissingKeyLabel`**：绑定 `entry_id = None, key = "hud.missing_key"`（**故意引用不存在键**）。
5. **`ServerFallbackLabel`**：绑定 `entry_id = 4 ("status.server")`（仅 `en-US` 有译文）。
6. **`LiteralVersionLabel`**：**未挂载 `LocalizedTextBinding`**，`UiText.text = "v2.0 LITERAL"`（验证字面量零回归）。
7. **`StretchBannerText`**：水平拉伸锚点 `anchor_min = [0.35, 0.85], anchor_max = [0.65, 0.85], size_delta = [0.0, 0.0]` + `ContentSizeFitter(Vertical = PreferredSize)`，`wrap = true`，绑定 `entry_id = 5 ("banner.notice")`——在 `1280×720` 下逻辑宽为 `0.30 × 1280 = 384.00 px`，在 `1024×768`（`scale = 0.923760`, 逻辑宽 `1108.51 px`）下逻辑宽为 **`332.55 px`**，直接检验双分辨率差异化自动折行！

---

### 4.2 全链路逐步真值表（`LC-01 .. LC-08`）与双端折行矩阵

#### 4.2.1 `LC-01 .. LC-08` 逐步交互、滚动钳制与诊断定量真值表

| 步骤与操作 | 激活语言 | `BtnConfirm` 显示文本与按钮 `(w, h)` | `QuestScroll.Content` 逐行切分（`final_w = 160 px`）、`lines` 与 `pref_h` | `ScrollRect`<br/>`(Δ_y, top_scroll, n_y)` | `Bonus` / `Missing` / `Server` / `Literal` 实际显示文本 |
| :--- | :---: | :--- | :--- | :---: | :--- |
| **`LC-01` 初始启动**<br/>默认 `en-US` + 滚到底部 | `"en-US"` | `"CONFIRM ORDER"`<br/>**`(149.0, 41.0)`** | `L0:"Quest Hero:"` (`105`)<br/>`L1:"collect 120 gold"` (`150`)<br/>`L2:"coins from dark"` (`140`)<br/>`L3:"ruins and return"` (`150`)<br/>`L4:"to base camp"` (`110`)<br/>`L5:"before dawn."` (`115`)<br/>**`6` 行 · `150.0 px`** | 初始 `(75.0, 0.0, 1.0)`<br/>滚到底后：<br/>**`(75.0, 75.0, 0.0)`** | `Bonus`: **`"Bonus: {bonus} GP"`** *(1 条去重 WARN)*<br/>`Missing`: **`"[!hud.missing_key]"`** *(1 条去重 WARN)*<br/>`Server`: `"SERVER ONLINE"`<br/>`Literal`: **`"v2.0 LITERAL"`** |
| **`LC-02` 切中等长语种**<br/>`setLocale("fr-FR")`（部分缩短钳制） | `"fr-FR"` | `"CONFIRMER"`<br/>**`(114.0, 41.0)`** | `L0:"Quete Hero:"` (`105`)<br/>`L1:"ramassez 120"` (`115`)<br/>`L2:"pieces et rentrez"` (`160`)<br/>`L3:"vite au camp."` (`120`)<br/>**`4` 行 · `100.0 px`** | 同帧部分钳制：<br/>**`(25.0, 25.0, 0.0)`**<br/>*(底边紧贴无悬空)* | `Bonus`: `"Prime: {bonus} GP"`<br/>`Missing`: `"[!hud.missing_key]"`<br/>`Server`: **`"SERVER ONLINE"`** *(L4 回退 en-US)*<br/>`Literal`: **`"v2.0 LITERAL"`** |
| **`LC-03` 切紧凑中文**<br/>`setLocale("zh-CN")`（短于视口归零钳制） | `"zh-CN"` | `"确认"`<br/>**`(64.0, 41.0)`** | `L0:"任务 Hero 收集"` (`130`)<br/>`L1:"120 金币"` (`75`)<br/>**`2` 行 · `50.0 px`** | 同帧归零钳制：<br/>**`(0.0, 0.0, 1.0)`** | `Bonus`: `"奖励 {bonus} GP"`<br/>`Missing`: `"[!hud.missing_key]"`<br/>`Server`: **`"SERVER ONLINE"`** *(L4 回退 en-US)*<br/>`Literal`: **`"v2.0 LITERAL"`** |
| **`LC-04` 参数补全与防注入**<br/>补 `bonus=Int(250)`，设 `player=Text("A{gold}")` | `"zh-CN"` | `"确认"`<br/>`(64.0, 41.0)` | `L0:"任务 A{gold}"` (`120`)<br/>`L1:"收集 120 金币"` (`120`)<br/>**`2` 行 · `50.0 px`** *(`{gold}` 未被二次展开！)* | `(0.0, 0.0, 1.0)` | `Bonus`: **`"奖励 250 GP"`** *(同帧消除占位符)*<br/>`Literal`: `"v2.0 LITERAL"` |
| **`LC-05` 显式链与同帧三连切**<br/>先测 `zh-TW`；再同帧调 `en-US -> fr-FR -> zh-CN -> en-US`（重置 `player="Hero"`） | `"zh-TW"` $\to$ `"en-US"` | `zh-TW`: `"确认"` `(64,41)` *(L2 命中 `zh-CN`)*<br/>终态 `en-US`: **`(149.0, 41.0)`** | 终态 `en-US` 100% 恢复 `LC-01` 的 **`6` 行 · `150.0 px`**（中间态 `0` 次冗余塑形，回 `en-US` 命中缓存） | `(75.0, 0.0, 1.0)` | `Bonus`: `"Bonus: 250 GP"`<br/>`Server`: `"SERVER ONLINE"`<br/>`Literal`: `"v2.0 LITERAL"` |
| **`LC-06` 复合控件保护**<br/>`InputField` 已输入 `"User_9"` 后切 `zh-CN` | `"zh-CN"` | `"确认"` `(64,41)` | `2` 行 · `50.0 px` | `(0.0, 0.0, 1.0)` | 空框占位符变为中文，已输入 **`"User_9"` 100% 保留未清空**；展开态 `UiDropdown` 选项实时换中文且选中 `value` 不变 |
| **`LC-07` 预览隔离与保存重开**<br/>编辑态切预览语言 -> `Save -> Reopen` | 预览切 `"zh-CN"` | 编辑态预览切语言 **`scene_dirty == false`** | 保存 `.mscene.ron` 中各 `UiText.text` 仍为原作者默认串未被译文覆写；重开字节 100% 幂等 | `(0.0, 0.0, 1.0)` | `.mscene.ron` 与烘焙 `.mscene.bin` 解码结构 `PartialEq` 完全相等 |

#### 4.2.2 双分辨率（`1280×720` vs `1024×768`）`StretchBannerText` 响应式折行真值表

| 物理分辨率 | `CanvasScaler` 因子与画布逻辑宽高 | `StretchBannerText` 最终逻辑宽 `final_w` (`0.30 × W_log`) | `"en-US"` 逐行切分、`line_count` 与 `final_h` | `"zh-CN"` 逐行切分、`line_count` 与 `final_h` | Editor Game vs 独立 `me-player` 离屏像素对账 |
| :---: | :---: | :---: | :--- | :--- | :---: |
| **`1280×720`** | `scale = 1.000000`<br/>`(1280.00, 720.00)` | **`384.00 px`** | `L0:"System language switched: layout bounds"` (`370 px`)<br/>`L1:"and scroll limits update same frame."` (`335 px`)<br/>**`2` 行 · `final_h = 50.0 px`** | `L0:"语言已切换且布局与滚动边界已在同帧更新"` (`380 px`)<br/>**`1` 行 · `final_h = 25.0 px`** | 整帧 `921,600` 像素<br/>**`max_abs_diff == 0`** |
| **`1024×768`** | `scale = 0.923760`<br/>`(1108.51, 831.38)` | **`332.55 px`** | `L0:"System language switched: layout"` (`305 px`)<br/>`L1:"bounds and scroll limits update"` (`290 px`)<br/>`L2:"same frame."` (`105 px`)<br/>**`3` 行 · `final_h = 75.0 px`** | `L0:"语言已切换且布局与滚动边界已在同"` (`320 px`)<br/>`L1:"帧更新"` (`60 px`)<br/>**`2` 行 · `final_h = 50.0 px`** | 整帧 `786,432` 像素<br/>**`max_abs_diff == 0`** |

---

### 4.3 无窗口后台验证入口与零残留自清理规程

遵循 `AGENTS.md` 规定，所有临时打包目录、离屏 PNG 与验证回执一律置于 `tmp/docs-artifacts/`，并在 `finally` 块强制清理：

```powershell
# 1. 单任务轻量按包校验（零窗口）
cargo test -p me-project -p me-asset -p me-scene -p me-ui-bridge --locked
python scripts/check-arch.py
npm.cmd run check:asset-meta

# 2. 批次集成双端无窗口后台验证（含异常强制自清理）
$RunDir = Join-Path $PWD "tmp/docs-artifacts/testing-batches/canvas-localization/run-$PID"
New-Item -ItemType Directory -Force -Path $RunDir | Out-Null
try {
    cargo build --release -p me-editor -p me-player -p me-cli --locked
    if ($LASTEXITCODE -ne 0) { throw "Release build failed" }

    # Step A: Editor 后台无窗口执行 LC-01..LC-08 全链路 + 200px 窄栏检查 + 导出双分辨率 PNG
    & target/release/me-editor.exe --nographics --verify-localization $RunDir
    if ($LASTEXITCODE -ne 0) { throw "Editor --verify-localization failed" }

    # Step B: 独立 Player 打包并在 1280x720 与 1024x768 下抓帧对账
    $PkgDir = Join-Path $RunDir "player_pkg"
    & target/release/me-cli.exe build assets/canvas-localization --out $PkgDir
    if ($LASTEXITCODE -ne 0) { throw "me-cli build assets/canvas-localization failed" }

    foreach ($Res in @(@(1280, 720), @(1024, 768))) {
        $W = $Res[0]; $H = $Res[1]
        & (Join-Path $PkgDir "me-player.exe") --project $PkgDir `
            --width $W --height $H --frames 2 `
            --headless-capture (Join-Path $RunDir "player_en_${W}x${H}.png")
        if ($LASTEXITCODE -ne 0) { throw "me-player ${W}x${H} capture failed" }
    }

    $env:ME_LOC_RUN_DIR = $RunDir
    @'
import os, pathlib, struct, zlib

def png_bytes(path: pathlib.Path) -> bytes:
    raw = path.read_bytes()
    pos, idat = 8, bytearray()
    while pos < len(raw):
        ln = struct.unpack(">I", raw[pos:pos+4])[0]
        ct = raw[pos+4:pos+8]
        if ct == b"IDAT": idat.extend(raw[pos+8:pos+8+ln])
        elif ct == b"IEND": break
        pos += 12 + ln
    return zlib.decompress(bytes(idat))

run = pathlib.Path(os.environ["ME_LOC_RUN_DIR"])
for tag in ["1280x720", "1024x768"]:
    ed = png_bytes(run / f"editor_en_{tag}.png")
    pl = png_bytes(run / f"player_en_{tag}.png")
    assert ed == pl, f"{tag} Editor vs Player raw scanlines differ"
print("Localization dual-resolution Editor/Player pixel parity: PASSED (max_abs_diff == 0)")
'@ | python -
    if ($LASTEXITCODE -ne 0) { throw "Localization parity check failed" }
}
finally {
    Remove-Item Env:ME_LOC_RUN_DIR -ErrorAction SilentlyContinue
    if (Test-Path $RunDir) { Remove-Item -Recurse -Force $RunDir }
}
```
