# 原生 Hub 工程缓存检查、安全清理与完整重建界面 UE 规格书

- **文档路径**：`docs/designs/native-hub-project-cache-ue.md`
- **关联任务**：`task_903863d3`
- **所属分期**：Phase 4B（原生 MEngine Hub 工程级 `Library/Cache` 空间检视、占用门控、两阶段隔离清理与完整重建界面）
- **上游权威规格**：[native-hub-project-cache.md](native-hub-project-cache.md)（`task_daeb1e12`，提交 `045fb06`）
- **关联界面基线**：[native-hub-project-launch-ue.md](native-hub-project-launch-ue.md) · [native-hub-polish-ue.md](native-hub-polish-ue.md)
- **写作准则**：ASD-STE100（主动语态、单一职责短句、术语一致、零歧义）

---

## 1. 架构落位、模块预算与公共视觉规范

### 1.1 独立原生窗口边界与模块切分

`me-hub` 保持物理零 `me-ecs`、零 `me-app`、零 `serde_json` 与零 WebView 依赖（严守 [check-arch.py](../../scripts/check-arch.py) 门禁），全部状态持久化与无窗口 CLI 输出统一使用 UTF-8 `ron`。为保证所有源文件严格低于 `600` 行软上限（目标 `<= 450` 行，避免撑大当前 `438` 行的 `state.rs`），界面与状态层按以下边界拆分：

| 模块路径 | 行数预算 | 核心界面与交互职责 |
| :--- | :---: | :--- |
| `crates/me-hub/src/cache_view.rs`（新增） | `<= 280` 行 | 在 `HubProjectDetailsScroll::content` 内构建 `Project Cache` 标题与五态徽标、项目范围提示、四子类空间清单、行内二次确认条、后台阶段进度卡及四类异常恢复／阻断卡。 |
| `crates/me-hub/src/state/cache.rs`（新增） | `<= 220` 行 | 维护每工程异步 `scan_generation`、缓存检视快照 `HubCacheInspectReport`、行内待确认动作、在途后台事务状态（`CacheTxStage`、已耗时、取消排空标志）与最近一次结果横幅。 |
| `crates/me-hub/src/cache_tx.rs`（新增） | `<= 360` 行 | 桥接 GUI 后台工作线程与 CLI 子命令，复用四阶段崩溃一致事务（`inspect_hub_cache`、`execute_clean`、`execute_rebuild`、`execute_recover`）并向 `State::rx` 推送阶段进度与完成回执。 |
| `crates/me-hub/src/headless_cache_ui.rs`（新增） | `<= 280` 行 | 实现 `me-hub --verify-hub-cache-ui <DIR>` 离屏 UI 状态机、四档分辨率几何断言、无 `\\?\` 文本扫描与焦点环自检。 |
| `crates/me-hub/src/{projects_view.rs, input.rs, shell.rs, path_fmt.rs}`（更新） | 各 `<= 480` 行 | 接入行级菜单 `ProjMenuCache_<index> ("Manage Cache")`、单工程粒度忙碌互斥门控、紧凑侧栏状态栏提示、六区 `Tab` 焦点环、四级 `Escape` 返焦与 `format_byte_size`。 |

### 1.2 色板令牌与两条渲染硬约束

1. **统一复用 `crates/me-hub/src/shell.rs` 常量（零私造色值）**：
   - 容器与边框：壳层 `SHELL` (`#181818`)、主列表 `LIST` (`#1F1F1F`)、详情侧栏与内联菜单底 `DETAIL` (`#1B1B1D`)、卡片与次按钮底 `CARD` (`#242427`)、悬停 `HOVER` (`#2A2D2E`)、输入框与进度槽 `INPUT` (`#2A2A2A`)、分割线 `LINE` (`#2B2B2B`)、卡片与菜单描边 `EDGE` (`#3A3A3A`)。
   - 文本与主强调色：主文本 `TEXT` (`#E4E3E6`)、次要说明与空态徽标 `MUTED` (`#AAA8AF`)、辅助元数据 `SLATE` (`#94A3B8`)、主操作按钮 `PINK` (`#F0507A`)、键盘 `1.5 px` 焦点框 `FOCUS_PINK` (`#F472B6`)。
   - 状态语义色：可回收缓存就绪与运行进度 `CYAN` (`#38BDF8`)、完成成功 `GREEN` (`#2FBF71`)、活动锁占用／脏分片／只读提示／回滚告警 `AMBER` (`#F5A524`)、崩溃恢复待决与安全阻断错误统一映射 `shell::RED` (`#F87171`)。
2. **装饰子节点命名穿透铁律**：任何交互按钮或可点击行内部的纯展示图标、标题与折行续行节点，其 `UiNode.name` **必须包含 `"::"`**（如 `"HubCacheCleanBtn::lbl"`、`"HubCacheScopeHint::line_1"`、`"HubCacheSub_0::size"`），确保 `Layout::hit` 命中测试统一冒泡至父交互节点，且不被误注册为独立焦点。
3. **`<= 4.0 px` 细条零圆角铁律**：所有厚度或宽度 `<= 4.0 px` 的分割线、详情区 `3.0 px` 滚动条（`::bar` / `::thumb`）及后台阶段进度条（`HubCacheProgressCard::bar` / `::fill`）**必须显式设置 `corner_radius: 0.0`**，防止 SDF 圆角裁切导致细条消失。

---

## 2. 双入口复用、项目范围提示与四子类缓存清单

### 2.1 列表行菜单与工程详情面板双入口联动

```text
宽窗 (>= 1040px, 详情栏 320px / 滚动内容净宽 299px)          中窗 (760..1039px, 详情栏 256px / 滚动内容净宽 235px)
+--------------------------------------------------+    +------------------------------------------+
| Startup Scene                                    |    | Startup Scene                            |
| [Main.mscene.ron                              ▾] |    | [Main.mscene.ron                      ▾] |
| ------------------------------------------------ |    | ---------------------------------------- |
| Project Cache         [14.8 MB (42 files)]  [↻]  |    | Project Cache       [14.8 MB (42)]  [↻]  |
| Managed: Library/Cache only. Protected:          |    | Managed: Library/Cache only.             |
| assets/, *.meta, meproject.ron & EditorLayouts.  |    | Protected: assets/, *.meta, layouts.     |
| Kept intact: EditorLayouts 120 B · Other 48 B    |    | Kept: Layouts 120 B · Other 48 B         |
|   Cooked Assets               31f ·  11.2 MB     |    | Cooked Assets            31f · 11.2 MB   |
|   Sprite Atlases               6f ·   3.4 MB     |    | Sprite Atlases            6f ·  3.4 MB   |
|   Editor Fast Cache            4f · 204.0 KB     |    | Editor Fast Cache         4f ·  204 KB   |
|   Other Entries                1f ·    40 B      |    | Other Entries             1f ·    40 B   |
| [Clean Cache]  [Rebuild Cache]                   |    | [Clean Cache] [Rebuild Cache]            |
| ------------------------------------------------ |    | ---------------------------------------- |
| [Reveal] [Remove Record]                         |    | [Reveal] [Remove Record]                 |
+--------------------------------------------------+    +------------------------------------------+
```

1. **入口一：列表行 `[⋯]`（`ProjMenu_<index>`）内联菜单 `HubRowMenu`**：
   - 在 `ProjMenuPlayer_<index>` 与 `ProjMenuReveal_<index>` 之间新增 **`ProjMenuCache_<index> ("Manage Cache")`**。
   - **全断点防溢出宽度预算**：在 `width = 760.0 px` 双栏临界点下，左侧列表区最小可用净宽为 `760 - 56 (导航栏) - 256 (详情栏) - 20 (左右内边距) = 428.0 px`（`840×600` 下为 `508.0 px`，`640×480` 下为 `628.0 px`）。`HubRowMenu` 固定尺寸设为 **`width: 420.0 px, height: 28.0 px`**（`gap: 4.0 px`，左右边框内留白 `3.0 px`），四枚按钮从左至右依次为：
     1) `ProjMenuPlayer_<index>` (`"Run in Player"`, 宽 `92.0 px`, 高 `24.0 px`)；
     2) **`ProjMenuCache_<index>` (`"Manage Cache"`, 宽 `96.0 px`, 高 `24.0 px`)**；
     3) `ProjMenuReveal_<index>` (`"Reveal in Explorer"`, 宽 `110.0 px`, 高 `24.0 px`)；
     4) `ProjMenuRemove_<index>` (`"Remove Record…"`, 宽 `104.0 px`, 高 `24.0 px`, 文字 `RED`)。
     总占用宽度 `92 + 4 + 96 + 4 + 110 + 4 + 104 + 6 = 420.0 px <= 428.0 px`，确保全分辨率单行完整显示零裁切。
   - **启用门控与点击联动**：只要 `row.project.is_ok()`（`meproject.ron` 合法，豁免场景缺失或脚本告警）且该工程未处于缓存事务运行中，`ProjMenuCache_<index>` 即保持启用。点击或按 `Enter` 激活后：收起 `row_menu` -> 选中该工程 -> 若处于窄窗折叠态（`width < 760.0 && !state.detail`）自动置 `state.detail = true` 展开底部抽屉 -> 触发后台缓存扫描 -> 请求 `DetailScroll::reveal` 将 `HubCacheHeader` 滚入可视区，并将键盘焦点置于缓存区首个可用操作按钮。
2. **入口二：复用 `HubProjectDetails` 详情滚动区（`HubProjectDetailsScroll::content`）**：
   - 缓存诊断与操作区拆分为独立顶层可滚块序列，插入在 `Startup Scene`（及可选 `HubScriptMissing`）之后、底部工具行 `HubDetailActions`（`HubRevealBtn` + `HubRemoveRecordBtn`）之前，顶部以 `1.0 px` 直角分割线 `HubCacheDivider`（`LINE`, `corner_radius: 0.0`）与上方启动配置分隔。
   - 当选中工程的 `row.project` 为 `Err(_)`（如 `ProjectMissing`、`ProjectUnreadable`、`ManifestMissing`、`InvalidManifest`、`UnsupportedProjectSchema`）时，不发起磁盘缓存扫描，仅渲染单行静音说明 `HubCacheUnavailable ("Project Cache · Resolve project path or manifest first", MUTED)`。

### 2.2 项目范围提示与受保护源数据边界呈现

为彻底消除用户对“清理缓存是否会误删资产、`.meta` 或编辑器窗口布局”的顾虑，缓存区常驻渲染两层边界提示：

1. **受管与受保护范围提示 `HubCacheScopeHint`**：
   - 紧随标题行下方，使用 `WrappedLabel::new(text, slot_w, 10.0, 3)`（颜色 `MUTED`，折行续行自动命名为 `HubCacheScopeHint::line_1`、`::line_2`）常驻展示：
     `"Managed: Library/Cache only. Protected: assets/, *.meta, meproject.ron & EditorLayouts stay untouched."`
   - 对无 `assets/` 子目录的平铺旧工程（如 `<root>/scenes/` + `<root>/Textures/`），文案含义同样精确成立：Hub 仅操作 `<root>/Library/Cache` 与 `<root>/Library/.hub-cache-quarantine-*`，绝不按 `asset_mount` 触碰根级源目录，也不会创建多余的 `assets/` 目录。
2. **非回收兄弟目录只读注记 `HubCacheProtectedNote`**：
   - 当检视报告满足 `protected_editor_layouts_bytes > 0 || unmanaged_library.bytes > 0`（如存在 `Library/EditorLayouts/custom.ron`、`Library/WebCache` 或第三方文件）时，在范围提示下方追加单行或多行 `WrappedLabel`（`10.0 px`, `SLATE`）：
     `"Kept intact (excluded from clean): EditorLayouts {layouts_size} · Other Library {unmanaged_size}"`（仅展示非零项）。
   - 明确向用户传达：上述受保护或未受管目录**不计入 `reclaimable_total_bytes`**，执行 `Clean Cache` 或 `Rebuild Cache` 时 `100%` 原地保留。

### 2.3 异步代际扫描、五态徽标（`HubCacheBadge`）与六态健康度映射

1. **非阻塞异步代际扫描（零副作用保证）**：
   - 当用户切换选中工程、点击 `HubRefreshBtn (F5)`、点击缓存标题栏右侧 `HubCacheRescanBtn ("↻", 22×20 px)` 或完成任意缓存写操作时，递增 `scan_generation: u64` 并在后台线程调用只读 `inspect_hub_cache`。
   - 扫描在途期间，`HubCacheBadge` 显示 `"Scanning…"`（`MUTED`），主界面搜索、滚动与工程切换零卡顿；旧代回执到达时若 `gen != state.cache.scan_generation` 或工程已切走则直接丢弃。若 `<root>/Library` 不存在，只读扫描直接返回 `EmptyZero` 且**绝不在磁盘创建 `Library/` 或锁哨兵文件**。
2. **`CacheBadgeState` 五态与 `CacheHealthState` 六态完整视觉矩阵**：

| `CacheBadgeState` | 对应 `CacheHealthState` / 触发条件 | `HubCacheBadge` 文案与色值 | `Clean Cache` 门控 | `Rebuild Cache` 门控 | 展开的专属反馈块 |
| :--- | :--- | :--- | :---: | :---: | :--- |
| **`ReadyNonEmpty`** | `Healthy` 或 `PartialOrDirty`（无锁、无阻断、无待决空主缓隔离，且 `reclaimable_total_bytes > 0`） | `"{size} ({n} files)"`（`CYAN` `#38BDF8`；最窄栏缩写 `"{size} ({n})"`） | **启用** | 匹配 `me-cli` 可用时**启用**（否则置灰并出引擎引导） | 四子类清单；若为 `PartialOrDirty`，清单顶部显示琥珀色 `HubCacheDirtyHint` |
| **`EmptyZero`** | `Empty`（无锁、无阻断、无隔离残留，且 `reclaimable_total_bytes == 0`） | `"0 B · Empty"`（`MUTED` `#AAA8AF`） | **置灰禁用** | 匹配 `me-cli` 可用时**保持启用**（支持空工程一键预烘焙） | 折叠四子类零值明细，显示单行 `"No derived cache files on disk"` |
| **`LockedInUse`** | 扫描测得 `lock_state != Unlocked`，或刚触发 `CacheInUse`（活动锁或 `os error 32`） | `"Locked · In Use"`（`AMBER` `#F5A524`） | **置灰禁用** | **置灰禁用** | 展开 `HubCacheLockCard`（占用进程角色 + PID + `HubCacheRetryBtn`） |
| **`QuarantinePending`** | `QuarantineResidue` 且主 `Library/Cache` 为空（形态 `4A-1` / `4A-2`） | `"Recovery Needed"`（`RED` `#F87171`） | **置灰禁用** | **置灰禁用** | 展开 `HubCacheRecoveryCard`（`Restore Cache` / `Purge Residue`） |
| **`BlockedError`** | `ReparsePointBlocked`、`ScanIoError`（`RED`），或刚触发 `ReadOnlyBlocked`（`AMBER`） | `"Blocked · Check Path"`（`RED` / 只读态 `AMBER`） | **置灰禁用**（只读态改走授权卡） | **置灰禁用**（只读态改走授权卡） | 重解析／IO 错误展开 `HubCacheBlockedCard`；只读拦截展开 `HubCacheReadOnlyCard` |

- **`PartialOrDirty` 脏分片提示行**：当 `health_state == CacheHealthState::PartialOrDirty`（存在 `.tmp`、`.stage-*`、`< 44 B` 残缺 `.mcook` 或损坏 `catalog.ron`）时，在四子类清单上方渲染 `HubCacheDirtyHint`（`10.5 px`, `AMBER`）：`"⚠ {dirty_total} incomplete or corrupt cache shard(s) found — Clean or Rebuild recommended"`。

### 2.4 四子类缓存清单与主操作按钮排布

1. **四子类空间清单（`HubCacheSub_0..3` + 可选形态 `4B` 孤儿行）**：
   - 当 `reclaimable_total_bytes > 0` 时，按固定字典序渲染 4 行常规子类（每行高 `18.0 px`，底色透明，左右两端对齐）：
     - `HubCacheSub_0`：`Cooked Assets`（对应 `CookedAssets`：贴图、网格与散图 `.mcook`）；
     - `HubCacheSub_1`：`Sprite Atlases`（对应 `SpriteAtlases`：`sprite-atlas/catalog.ron` 与全代数 `page-*.mcook`）；
     - `HubCacheSub_2`：`Editor Fast Cache`（对应 `EditorFastCache`：`fast_v4/{m,t,h}_*.bin`）；
     - `HubCacheSub_3`：`Other Entries`（对应 `OtherCacheEntries`：根级 `.tmp` 或扩展缓存分片）；
     - `HubCacheSub_quarantine`（**仅形态 `4B`**，即主缓存非空同时存在历史崩溃孤儿 `.hub-cache-quarantine-*` 时追加）：名称 `"Orphan Quarantine"`（`AMBER`），体积 `quarantine_bytes`。
   - **行内节点命名与字节守恒展示**：每行包含左标签 `HubCacheSub_<i>::name`（`10.5 px`, `TEXT`；若该类 `bytes == 0` 则用 `MUTED`）与右统计 `HubCacheSub_<i>::size`（`10.5 px`, `TEXT`，格式为 `"{file_count}f · {format_byte_size(bytes)}"`；若 `dirty_file_count > 0` 追加琥珀色标记 `" · !{dirty}"`）。界面显示数值严格服从上游两条守恒等式：`sum(subcategories.bytes) == cache_root_bytes`，且顶栏徽标总可回收量 `reclaimable_total_bytes == cache_root_bytes + quarantine_bytes`。
2. **`format_byte_size` 确定性格式化规则（`crates/me-hub/src/path_fmt.rs`）**：
   - `< 1024 B` 输出精确整数 `"{b} B"`（如 `"0 B"`、`"40 B"`）；
   - `1024 B .. 1048575 B` 按 `1024` 进制保留 1 位小数输出 `"{kb:.1} KB"`；
   - `>= 1048576 B` 按 `1048576` 进制保留 1 位小数输出 `"{mb:.1} MB"`（`>= 1 GiB` 输出 `"{gb:.2} GB"`）。
3. **常驻主操作行 `HubCacheActions` 与引擎绑定联动**：
   - 包含并排双按钮：`HubCacheCleanBtn ("Clean Cache", 98.0 × 25.0 px, CARD)` + `6.0 px` 间距 + `HubCacheRebuildBtn ("Rebuild Cache", 108.0 × 25.0 px, CARD)`，总宽 **`212.0 px <= 235.0 px`**（在中窗 `256 px` 详情栏的最窄 `235 px` 内容槽内依然单行完整排布）。
   - **`Clean` 与 `Rebuild` 的引擎解耦规则（对齐分支 `B-08`）**：
     - `Clean Cache` 属于纯本地文件系统原子隔离删除，**不依赖任何引擎安装**；即使工程处于 `VersionMismatch`、`EngineUnavailable` 或 `SelectEngine`，只要无锁无阻断，`Clean Cache` 始终正常可用。
     - `Rebuild Cache` 需要匹配的 `Role::Cli`（`me-cli`）执行重烘焙。当匹配 `me-cli` 缺失或存在多候选未选定（`SelectEngine`）时，`HubCacheRebuildBtn` 置灰禁用，并在下方渲染单行柔和引导钮 `HubCacheBindEngineBtn`（文案 `"Bind matching CLI engine to enable Rebuild ↗"`，点击后若有多候选则展开并聚焦上方 `HubProjEnginePickBtn`，若缺引擎则跳转 `Page::Installs` 聚焦 `HubAddEngineBtn`）；一旦用户完成改绑或补装返回，`HubCacheRebuildBtn` 即刻自动解锁启用。

---

## 3. 行内二次确认与跨进程工程忙碌反馈

### 3.1 行内非模态二次确认条（`HubCacheConfirmRow`）

点击 `Clean Cache` 或 `Rebuild Cache` 后，**禁止弹出全屏模态遮罩**（避免打断用户对照查看工程列表或路径信息），而是在 `HubCacheActions` 正下方原位展开 `HubCacheConfirmRow`（内边距 `4.0 px`，底色 `CARD`，描边 `1.0 px EDGE`）：

| 待确认模式 | `HubCacheConfirmRow::summary` 提示正文（`WrappedLabel`, `10.0 px`, `<= 3` 行） | 确认主按钮 `HubCacheConfirmGoBtn` | 取消次按钮 `HubCacheConfirmCancelBtn` |
| :--- | :--- | :--- | :--- |
| **`ConfirmClean`** | `"Clean {size} ({n} files) from Library/Cache (including sprite atlases)? Source assets, *.meta & EditorLayouts will not be touched."` | `"Confirm Clean"`（`102.0 × 24.0 px`, `AMBER` 底配深色字或描边强调） | `"Cancel"`（`64.0 × 24.0 px`, `DETAIL`） |
| **`ConfirmRebuild`** | `"Isolate cache & rebuild with me-cli {ver} [{build}]? Previous cache auto-restores intact if cook fails or is cancelled."` | `"Confirm Rebuild"`（`114.0 × 24.0 px`, `PINK` `#F0507A`） | `"Cancel"`（`64.0 × 24.0 px`, `DETAIL`） |

- 按钮行总宽最大为 `114 + 6 + 64 = 184.0 px <= 235.0 px`。按 `Escape`、点击 `Cancel` 或切换选中工程均立即收起 `HubCacheConfirmRow` 且零磁盘写入。

### 3.2 双重占用防线与工程忙碌卡片（`HubCacheLockCard`）

```text
+------------------------------------------+
| Project Cache       [Locked · In Use] ↻  |
| +--------------------------------------+ |
| | Cache Busy · 0 Files Modified        | | <- HubCacheLockCard::title (AMBER)
| | Held by Editor (PID 14820) + Player  | | <- HubCacheLockCard::holders (<=2 lines, no \\?\)
| | Close active sessions, then retry.   | | <- HubCacheLockCard::hint
| | [Retry Rebuild]  [Re-scan]           | | <- HubCacheRetryBtn + HubCacheRescanBtn
| +--------------------------------------+ |
+------------------------------------------+
```

当异步检视发现 `lock_state != Unlocked`，或用户发起 `Clean / Rebuild / Recover` 在阶段 0 / 阶段 1 遭遇 `CacheInUse`（CLI 退出码 `5`）时，界面立即切换至 `LockedInUse` 徽标并展开 `HubCacheLockCard`（底色 `CARD`，左/全框 `1.0 px AMBER` 描边，正文严格控制在 `<= 3` 行且经 `clean_error_text` 与 `display_path` 过滤，确保 **零 `\\?\` 前缀泄露**）：

1. **第一道防线（`ConflictReason::ActiveLockHeld` — 跨进程内核锁占用，对应 `B-04`）**：
   - 标题 `HubCacheLockCard::title`：`"Cache Busy · Project Is Open"`（若 `lock_state == ActiveExclusive` 则显示 `"Cache Busy · Maintenance Running"`），色值 `AMBER`。
   - 占用详情 `HubCacheLockCard::holders`（`WrappedLabel`, `10.0 px`, `TEXT`, 最多 `2` 行）：读取 `active_holders: Vec<ActiveSessionRecord>`，格式化每个存活会话的角色与 PID（如 `"Held by Editor (PID 14820)"`、`"Held by Editor (PID 14820), CLI cook (PID 16304)"`）；若侧写文件瞬时缺失或损坏，安全降级显示 `"Held by another active MEngine process"`，绝不恐慌崩溃。
   - 指引行 `HubCacheLockCard::hint`（`10.0 px`, `MUTED`）：`"Close active Editor/Player/CLI sessions, then click Retry."`
2. **第二道防线（`ConflictReason::OsHandleSharingViolation` — 阶段 1 整目录 `rename_exclusive` 句柄冲突，对应 `B-05`）**：
   - 当内核锁空闲，但 Windows NTFS 同卷重命名因外部资源管理器预览、杀毒扫描或残留 `Mmap` 返回 `os error 32 / 33 / 5` 时：
   - 标题显示 `"File Handle Busy · 0 Files Deleted"`（`AMBER`）；
   - 正文明确安抚并指引：`"A cache file is open in another program. Library/Cache remains 100% intact. Close external viewers or scanners and retry."`
3. **记忆意图的原位重试按钮 `HubCacheRetryBtn`**：
   - 若用户刚点击过 `Confirm Clean` 被拒，按钮文案为 **`"Retry Clean"`**（`92.0 × 24.0 px`, `PINK`），点击后无需再次展开确认条即直接重试 `Clean`；
   - 若用户刚点击过 `Confirm Rebuild` 被拒，按钮文案为 **`"Retry Rebuild"`**（`102.0 × 24.0 px`, `PINK`），点击直接重试 `Rebuild`；
   - 若仅由只读扫描探测到占用（尚未发起写操作），按钮文案为 **`"Retry Check"`**（`92.0 × 24.0 px`, `CARD`），点击立即触发新一轮只读探测，一旦外部进程退出释放锁即刻恢复 `ReadyNonEmpty` 并解锁 `Clean / Rebuild`。

### 3.3 单工程粒度双向忙碌互斥与 `last_opened_at` 不变式

1. **启动握手期阻断缓存写操作**：当工程正处于 `state.active.contains(&root)`（即刚点 `Open in Editor` / `Run in Player` 等待 `Ready` 握手，已持有 `Attempt` 共享锁）时，该工程的 `HubCacheCleanBtn` 与 `HubCacheRebuildBtn` 置灰禁用，辅助提示 `"Waiting for project launch handshake…"`。
2. **缓存维护期仅锁定当前工程启动入口（非全局锁）**：当某工程正在后台执行缓存 `Clean`、`Rebuild` 或 `Recover`（`state.cache.running.contains_key(&root)`）时：
   - 列表行状态微章显示 `"Maintaining…"`（`AMBER`），该行快捷按钮 `ProjQuick_<index>` 文案切换为 `"Maintaining…"` 并置灰禁用；
   - 该工程行菜单的 `ProjMenuPlayer_<index>`、`ProjMenuCache_<index>`、`ProjMenuRemove_<index>` 以及详情顶部的 `HubOpenEditorBtn`、`HubRunPlayerBtn`、`HubRemoveRecordBtn` 同步置灰禁用；
   - **跨工程完全并发自由**：用户仍可自由在列表中搜索、滚动、选中其他工程，或正常启动、新建其他无关工程。
3. **最近打开排序零干扰铁律**：无论是点击 `Manage Cache`、执行 `Clean / Rebuild / Recover` 还是点击 `Retry`，全程**严禁修改 `hub_projects.ron` 的 `last_opened_at` 字段**，最近工程列表名次保持 100% 稳定。

---

## 4. 后台四阶段重建进度与可恢复／阻断错误交互

### 4.1 后台清理与四阶段重建进度卡（`HubCacheProgressCard`）

```text
+--------------------------------------------------+
| Project Cache                  [Rebuilding…]     |
| +----------------------------------------------+ |
| | Stage 2/3 · Cooking assets & atlases…   14s  | | <- HubCacheProgressCard::stage + ::elapsed
| | [██████████████████████░░░░░░░░░░░░░░░░░░░░] | | <- 4px bar & fill (corner_radius: 0.0!)
| | Isolation ready · Running me-cli cook --clean| | <- HubCacheProgressCard::detail
| | [Cancel Rebuild]                             | | <- HubCacheCancelBtn (or "Cancelling & restoring…")
| +----------------------------------------------+ |
+--------------------------------------------------+
```

确认启动 `Clean`、`Rebuild` 或 `Recover` 后，原位收起 `HubCacheConfirmRow` 并渲染 `HubCacheProgressCard`（底色 `CARD`，`padding: 5.0 px`）：

1. **分阶段状态映射与 `0` 圆角进度条**：
   - 进度槽 `HubCacheProgressCard::bar`（高 `4.0 px`，全宽 `inner`，底色 `INPUT`，**`corner_radius: 0.0`**）内嵌进度条 `HubCacheProgressCard::fill`（高 `4.0 px`，**`corner_radius: 0.0`**）：

   | 事务模式与 `CacheTxStage` | 阶段标题 `HubCacheProgressCard::stage` | 填充比例与颜色 | 右侧计时 `::elapsed` | `HubCacheCancelBtn` 状态 |
   | :--- | :--- | :--- | :---: | :--- |
   | `Clean` · `PreparingQuarantine` | `"Step 1/2 · Locking & isolating cache…"` | `35%` · `CYAN` | — | 不显示（毫秒级原子操作） |
   | `Clean` · `CommittingPurge` | `"Step 2/2 · Removing isolated cache…"` | `85%` · `CYAN` | — | 不显示 |
   | `Rebuild` · `PreparingQuarantine` | `"Stage 1/3 · Prechecking & isolating…"` | `15%` · `CYAN` | `"0s / 300s"` | 禁用置灰 |
   | `Rebuild` · `Quarantined / Rebuilding` | `"Stage 2/3 · Cooking assets & atlases…"` | `55%` · `CYAN` | `"{s}s / 300s"` | **启用 `"Cancel Rebuild"`** (`106 px`) |
   | `Rebuild` · `CommittingPurge` | `"Stage 3/3 · Verifying MECOOK02 & committing…"` | `90%` · `CYAN` | `"{s}s / 300s"` | 禁用置灰（已进入核验提交） |
   | `Rebuild` · `Cancelling / RollingBack` | `"Cancelling · Restoring previous cache…"` | `100%` · `AMBER` | `"{s}s"` | **禁用 `"Cancelling & restoring…"`** (`154 px`) |

2. **取消排空防竞态反馈（对应分支 `B-10`）**：
   - 用户在 `Rebuilding` 阶段点击 `HubCacheCancelBtn ("Cancel Rebuild")` 后，按钮**立即就地置灰并切换文案为 `"Cancelling & restoring…"`**，严禁提前解锁按钮或直接把界面切回空闲态。
   - 后台工作线程执行 `child.kill()` 并**同步阻塞等待 `child.wait()`** 确认 `me-cli` 及其并行烘焙线程池全部文件句柄与 `Mmap` 释放完毕后，清除半成品新缓存、将 `.hub-cache-quarantine-<tx_id>` 原子重命名迁回 `Library/Cache`、删除事务日志并释放排他锁，随后才向 UI 发送回滚完成回执。

### 4.2 四类可恢复错误、崩溃自愈与安全阻断卡片

为确保每一种异常现场都给出明确的“数据是否安全”定性与一键闭环动作，定义以下四张互斥状态卡（内部按钮行统一采用 `LaunchDiagnosticsCard` 自适应流式折行，保证 `235 px` 最窄净宽零溢出）：

#### 1) 只读属性拦截与显式授权卡 `HubCacheReadOnlyCard`（对应 `B-06a -> B-06b`，Exit `3`）
- **触发条件**：阶段 0 递归预扫 `Library/Cache/**`（严格排除 `assets/**`、平铺源目录、`*.meta` 与 `EditorLayouts/**`）发现只读文件且尚未授权 `clear_readonly`。
- **视觉与文案**：徽标显示 `"Blocked · Check Path"`（`AMBER`）；标题 `HubCacheReadOnlyCard::title` 显示 `"Read-Only Cache Entries ({count})"`（`AMBER`）；路径行用 `middle_elide_path` 展示首条相对路径（如 `Library/Cache/0a/8f3c...mcook`）；正文说明 `"Clear read-only flags inside isolated cache on commit? Source assets & *.meta are never modified."`
- **恢复操作**：主按钮 **`HubCacheClearReadOnlyBtn ("Clear Read-Only & Continue", 168.0 × 24.0 px, PINK)`**（点击后以 `clear_readonly = true` 重新执行原挂起的 `Clean` 或 `Rebuild`；注意只读位解除延迟至阶段 3A 提交删除前执行，若阶段 2 烘焙失败回滚则原缓存只读位 100% 保持不变）+ 次按钮 **`HubCacheReadOnlyCancelBtn ("Cancel", 58.0 × 24.0 px, CARD)`**（总宽 `168 + 6 + 58 = 232.0 px <= 235.0 px`）。

#### 2) 崩溃／断电隔离残留自愈卡 `HubCacheRecoveryCard`（对应阶段 4 四形态与 `B-11`）

| 中断恢复形态 | 磁盘观测条件（锁已释放） | 徽标与卡片标题 | 提示正文要点 | 提供的恢复按钮与收敛结果 |
| :--- | :--- | :--- | :--- | :--- |
| **形态 `4-0`**<br/>`StaleJournalOnly` | 仅存孤儿 `.hub-cache-journal.ron`，无隔离目录 | 按当前主缓存正常展示（零告警打扰） | — | 只读检视零写盘；下次任意写操作持排他锁后静默清除孤儿日志 |
| **形态 `4A-1`**<br/>`MissingCacheCanRollback`<br/>(`can_rollback == true`) | 主 `Library/Cache` 为空，存在唯一完整隔离目录且 `stage != CommittingPurge` | 徽标 `Recovery Needed` (`RED`)<br/>标题 `"Interrupted Cache Operation"` (`RED`) | `"Found intact isolated cache ({size}, {n} files) from an interrupted run. Restore it or purge residue."` | • **`HubCacheRollbackBtn ("Restore Cache", 104 px, PINK)`** -> 原子迁回恢复 `ReadyNonEmpty`<br/>• **`HubCachePurgeBtn ("Purge Residue", 104 px, CARD)`** -> 彻底删除收敛至 `EmptyZero`<br/>（并排总宽 `214 px <= 235 px`） |
| **形态 `4A-2`**<br/>`MissingCachePurgeOnly`<br/>(`can_rollback == false`) | 主 `Library/Cache` 为空，但上次已进入 `CommittingPurge` 半删或存在多隔离目录歧义 | 徽标 `Recovery Needed` (`RED`)<br/>标题 `"Incomplete Cache Purge"` (`AMBER`) | `"Previous cleanup was interrupted mid-purge ({size} left). Partial data cannot be restored; purge residue to reset."` | • `Restore Cache` **不渲染（或置灰禁用）**，防止迁回半残缓存<br/>• 仅启用 **`HubCachePurgeBtn ("Purge Residue", 108 px, PINK)`** -> 续清收敛至 `EmptyZero` |
| **形态 `4B`**<br/>`LiveCacheWithOrphanQuarantine` | 主 `Library/Cache` 非空，且并存 `>= 1` 个历史孤儿隔离目录 | 徽标保持 `ReadyNonEmpty` (`CYAN`)<br/>内嵌轻量条 `"Orphan Residue ({q_size})"` (`AMBER`) | `"Leftover temp folder from an older run can be reclaimed safely."` | • 启用 **`HubCachePurgeBtn ("Purge Residue", 104 px, CARD)`** 仅删孤儿保留主缓存<br/>• 主 `Clean / Rebuild` 保持启用（执行时自动将孤儿并入阶段 3A 回收） |

#### 3) 重烘焙回滚与操作完成通告条 `HubCacheResultBanner`（对应 `B-01 ~ B-03`、`B-09`、`B-10`）
- **重烘焙失败／超时／取消无损回滚态（`RebuildFailedRestored` / `RebuildFailedEmpty`，CLI Exit `5`）**：
  - 顶栏徽标按已恢复的磁盘实况立即刷新回 `ReadyNonEmpty`（原为空缓存则 `EmptyZero`），并在清单上方置顶显示琥珀／红色告警卡 `HubCacheResultBanner`：
  - 标题 `HubCacheResultBanner::title`：**`"Rebuild Failed · Cache Restored Intact"`**（取消触发时为 `"Rebuild Cancelled · Cache Restored Intact"`；原为空时后缀为 `"Cache Remains Empty"`），第一时间消除用户对缓存损坏的担忧；
  - 错误详情 `HubCacheResultBanner::message`：通过 `WrappedLabel`（`10.0 px`, 最多 `3` 行，经 `clean_error_text` 剥离 `\\?\`）展示 `me-cli` 返回的首条关键资产错误（如 `"Failed to decode texture assets/textures/corrupt.png"` 或 `"Timed out after 300s"`）；
  - 操作按钮行：**`HubCacheRetryBtn ("Retry Rebuild", 102.0 × 24.0 px, PINK)`** + **`HubCacheOpenLogBtn ("Open Logs", 84.0 × 24.0 px, CARD)`**（触发 `Effect::Reveal(log_dir)` 在资源管理器打开 `<state_dir>/cache-ops/<tx_id>/` 查看完整 `stdout.log` 与 `stderr.log`）。
- **成功完成态（`Cleaned` / `AlreadyEmpty` / `CacheRebuildReport` / `CacheRecoverReport`）**：
  - 渲染柔和绿标摘要条（标题 `GREEN`）：
    - `Clean` 成功：`"Cleaned {removed_size} ({removed_files} files) in {ms} ms"` + `[Dismiss]`；
    - `Rebuild` 成功：`"Rebuilt {new_size} ({tex} tex · {mesh} mesh · {atlas} atlas) in {sec}s"` + **`HubCacheOpenLogBtn ("Open Logs", 84 px)`** + **`HubCacheDismissResultBtn ("Dismiss", 66 px)`**。

#### 4) 重解析点越界与扫描 IO 硬阻断卡 `HubCacheBlockedCard`（对应 `B-07`，写命令 Exit `3`）
- **触发条件**：`health_state` 为 `ReparsePointBlocked`（`Library`、`Library/Cache/**` 或 `.hub-cache-quarantine-*/**` 含符号链接、NTFS Junction、Mount Point、目录环路、非目录根冲突或 `canonicalize` 逃逸）或 `ScanIoError`。
- **视觉与文案**：徽标显示 `"Blocked · Check Path"`（`RED`）；标题 `"Unsafe Reparse Point Blocked"`（或 `"Cache Scan I/O Error"`，色值 `RED`）；路径行展示首个违规工程相对路径（统一 `/` 分隔且零 `\\?\`，如 `"Library/Cache/sprite-atlas (JunctionOrMountPoint)"`）；正文声明 `"Hub stopped before entering linked folder. External & project files are untouched. Remove the link outside Hub, then re-scan."`
- **门控与操作**：**强制置灰禁用 `Clean Cache` 与 `Rebuild Cache`**；仅提供 **`HubCacheRescanBtn ("Re-scan", 78.0 × 24.0 px, CARD)`**（外部移除异常链接后一键复检恢复）。

---

## 5. 键盘无障碍焦点环、多断点窄窗滚动与超长中文路径规范

### 5.1 全局六区 `Tab` 焦点环、四级 `Escape` 与无悬空返焦

1. **接入 `HUB-03` 六区确定性 `Tab / Shift+Tab` 循环**（窗口控制钮 `HubMinimize / HubMaximize / HubClose` 始终压在队尾第 ⑥ 区）：
   - **第 ④ 区（工程列表行）**：当第 `i` 行展开 `HubRowMenu` 时，焦点严格按视觉从左到右依次经过：`ProjRow_<i>` -> `[ProjImport_<i>]` -> `ProjQuick_<i>` -> `ProjMenu_<i>` -> `ProjMenuPlayer_<i>` -> **`ProjMenuCache_<i>`** -> `ProjMenuReveal_<i>` -> `ProjMenuRemove_<i>`。
   - **第 ⑤ 区（工程详情区）**：`[HubDetailsToggle]` -> `HubOpenEditorBtn` -> `HubRunPlayerBtn` -> `[LaunchDiagnosticsCard 按钮]` -> `HubProjEnginePickBtn` -> `[展开的候选引擎项]` -> `HubSceneOverridePickBtn` -> **`HubCacheRescanBtn` -> `[当前激活的状态卡按钮：如 HubCacheRollbackBtn / HubCachePurgeBtn / HubCacheClearReadOnlyBtn / HubCacheRetryBtn / HubCacheOpenLogBtn]` -> `HubCacheCleanBtn`（启用时）-> `HubCacheRebuildBtn`（启用时）-> `[HubCacheBindEngineBtn]` -> `[HubCacheConfirmGoBtn -> HubCacheConfirmCancelBtn]` -> `[HubCacheCancelBtn]`** -> `HubRevealBtn` -> `HubRemoveRecordBtn`。
   - **禁用与裁切节点零空焦点**：处于禁用态（`enabled == false`）的缓存按钮不响应激活；在 `HubProjectDetailsScroll` 中被上下视口边界完全裁切的按钮不进入可点击命中集合；用 `Tab / Shift+Tab` 聚焦到任何缓存按钮时，自动调用 `DetailScroll::reveal` 更新 `detail_offset` 将该按钮完整滚入可视窗口。
2. **点击／回车激活 `ProjMenuCache_<index>` 的确定性落焦优先级**：
   - 按以下顺序选择首个存在且启用的控件设置 `state.set_focus(id)`：
     `HubCacheRollbackBtn` > `HubCachePurgeBtn` > `HubCacheClearReadOnlyBtn` > `HubCacheRetryBtn` > `HubCacheCleanBtn` > `HubCacheRebuildBtn` > `HubCacheBindEngineBtn` > `HubCacheRescanBtn` > `HubRevealBtn`。
3. **四级 `Escape` 消解与状态切换无悬空焦点迁移**：
   - 按 `Escape` 键时按优先级依次处理：① 关闭顶层模态窗（`Modal::New / Path`）-> ② 收起 `HubRowMenu` 并将焦点归还对应 `ProjMenu_<i>` -> ③ 收起 `HubCacheConfirmRow` 并将焦点精确归还触发它的 `HubCacheCleanBtn` 或 `HubCacheRebuildBtn` -> ④ 收起临时展开的 `HubCacheReadOnlyCard` 并将焦点归还触发按钮。
   - **动态消失按钮继任焦点表**（杜绝后台事务状态跳变后焦点悬空或跳至 `HubMinimize`）：
     - 聚焦 `HubCacheConfirmGoBtn` 按 `Enter` 启动事务 -> 焦点平滑迁移至 `HubCacheCancelBtn`（若为不可取消的快速 `Clean` 则迁至 `HubCacheRescanBtn`）；
     - 聚焦 `HubCacheCancelBtn` 按 `Enter` 或后台 `Clean / Rebuild / Recover` 结束导致进度卡销毁 -> 焦点自动迁移至新状态下的首要可用按钮（如 `HubCacheRetryBtn`、`HubCacheRebuildBtn` 或 `HubCacheRescanBtn`）。

### 5.2 四档窗口断点、`150% DPI` 与超长中文路径几何预算

| 窗口断点与测试尺寸 | 导航与详情区形态 | `HubProjectDetailsScroll` 内容净宽 | 关键缓存布局与滚动适配规则 |
| :--- | :--- | :---: | :--- |
| **标准宽窗**<br/>`W >= 1040 px`<br/>（如 `1280×800`, `1120×720`） | 左导航 `192 px` + 中列表自适应 + 右侧栏 `320 px` | **`299.0 px`**<br/>(`320 - 16 - 5`) | 四子类完整名称单行展示；`Clean Cache` + `Rebuild Cache` 单行左对齐；卡片正文每行容纳约 `40` 个英文字符或 `22` 个汉字。 |
| **紧凑中窗**<br/>`760 px <= W < 1040 px`<br/>（如 `840×600`） | 左紧凑图标栏 `56 px` + 中列表（最小净宽 `428 px`）+ 右侧栏 `256 px` | **`235.0 px`**<br/>(`256 - 16 - 5`)<br/>**（全断点最窄槽位）** | • 列表 `HubRowMenu` 宽 `420 px <= 428 px` 不越界；<br/>• 详情双按钮行（`212 px`）、确认行（`184 px`）、恢复行（`214 px`）、只读授权行（`232 px`）均严格 `<= 235.0 px`；超宽组合自动按流式器折为 2 行；<br/>• 悬停 `ProjMenuCache_<i>` 或 `HubCacheBadge` 时，`HubStatusBar` 回显 `"<ProjectName> · Cache: <BadgeText> · <display_path(cache_root)>"`。 |
| **窄窗双档**<br/>`W < 760 px`<br/>（`680×560` / `640×480`） | 顶部分段导航 + 上方列表（保底可见 `>= 2` 行）+ 底部可折叠详情抽屉（高 `235.2 px` / **`210.0 px`**） | `659.0 px` / `619.0 px`<br/>（高度受限） | • 所有缓存块全部作为 `HubProjectDetailsScroll::content` 直接子块参与动态 `max_detail_offset` 求解；<br/>• `DetailScroll::finish` 自动为高卡片内部动作钮注入中间滚动停靠点，确保 `640×480`（抽屉仅 `210 px` 高）下滚至底端时，所有缓存恢复按钮及最末块 `HubRevealBtn` / `HubRemoveRecordBtn` 100% 满足 `rect.bottom <= scroll_rect.bottom - 4.0 * dpi` 且中心可命中；<br/>• 右侧常驻 `3.0 px` 直角轨道 `HubProjectDetailsScroll::bar` 与滑块 `::thumb`（`corner_radius: 0.0`）。 |
| **高分屏缩放**<br/>`1260×900 @ 150% DPI`<br/>（逻辑 `840×600`） | 与 `840×600` 逻辑布局一致，物理像素 `× 1.5` | 逻辑 `235.0 px`<br/>（物理 `352.5 px`） | `window.rs` 鼠标滚轮与点击命中统一在物理像素空间比对 `HubProjectDetails.computed_rect`，确保详情区滚轮精确驱动 `detail_offset` 而非误滚上方工程列表。 |

- **Windows 中文、空格与 `>= 260` UTF-16 超长路径展示规则**：
  1. **零扩展前缀泄露**：所有进入 `UiTree` 的文本节点（含徽标、路径槽、错误详情、状态栏回显）统一经 `path_fmt::display_path` 与 `clean_error_text` 处理，剥离内部 `\\?\` 与 `\\?\UNC\` 前缀并保留原始中文字符与空格。
  2. **首尾保留中间省略**：单行路径槽（如只读拦截卡、重解析阻断卡路径行）调用 `middle_elide_path(path, inner - 8.0, 10.0)`，保留盘符首段与**末尾关键子目录 + 文件名**（如 `Library/Cache/.../generations/.../page-00.mcook`），禁止尾部盲截丢失故障文件名。
  3. **多行 CJK／路径边界折行**：错误原因与范围提示统一调用 `WrappedLabel`，在空格、`/`、`\` 与汉字字符边界断行（每行 `computed_rect.right <= parent.computed_rect.right`）。

---

## 6. 端到端操作走查与离屏验收矩阵（`HCU-01 ~ HCU-10`）

下游实现任务通过无窗口离屏套件 `me-hub --state-dir <tmp_state> --verify-hub-cache-ui <tmp_out>` 与后台验证脚本 `scripts/verify-hub-project-cache.ps1` 执行以下 10 组确定性交互走查（临时验证产物统一写入 `tmp/docs-artifacts/testing-batches/hub-project-cache/`，严禁写入 `docs/`）：

| 走查编号 | 映射上游分支／夹具 | 前置状态与窗口规格 | 模拟操作步骤（鼠键序列） | 预期界面状态、几何命中断言与数据不变式 |
| :--- | :--- | :--- | :--- | :--- |
| **`HCU-01`** | `B-01` / `HC-03`<br/>空工程与平铺旧工程只读检视及预烘焙 | 无 `Library/` 的空白／平铺旧工程 + 已注册匹配 `me-cli`；`1280×800` | 1. 选中工程等待异步扫描完成；<br/>2. 检查 `HubCacheBadge` 与双按钮门控；<br/>3. 点击 `HubCacheRebuildBtn` -> `HubCacheConfirmGoBtn`。 | 1. 初始扫描后磁盘仍无 `Library/` 目录，徽标显示 `"0 B · Empty"` (`MUTED`)，`HubCacheCleanBtn` 禁用、`HubCacheRebuildBtn` 启用；<br/>2. 确认预烘焙后经历三阶段进度条收敛至 `ReadyNonEmpty`，平铺源目录与只读位 100% 零改动。 |
| **`HCU-02`** | `B-02` / `HC-01`<br/>行菜单联动、四子类核对、确认条 `Esc` 与干净清理 | 含四子类温缓存 + `EditorLayouts/custom.ron` (`120 B`) + `Library/other` (`48 B`)；`840×600` (`235 px` 最窄净宽) | 1. 点击 `ProjMenu_0 ("⋯")` -> 点击 `ProjMenuCache_0 ("Manage Cache")`；<br/>2. 核对范围提示、保护注记与四子类体积；<br/>3. 点击 `HubCacheCleanBtn` 展开确认条后按 `Esc`；<br/>4. 再次点击 `HubCacheCleanBtn` -> `HubCacheConfirmGoBtn`。 | 1. `HubRowMenu` (`420 px`) 在 `840×600` 下完整无越界，点击 `Manage Cache` 自动滚入并聚焦 `HubCacheCleanBtn`；<br/>2. `HubCacheProtectedNote` 准确回显 `120 B` 与 `48 B`；四子类之和等于 `cache_root_bytes`；<br/>3. 按 `Esc` 收起确认条且焦点归还 `HubCacheCleanBtn`；<br/>4. 确认清理后徽标归零 `"0 B · Empty"`，`custom.ron` 与 `48 B` 未受管文件逐字节完好，`last_opened_at` 未变。 |
| **`HCU-03`** | `B-03` / `HC-02`<br/>中文空格超长路径完整重建与打开日志 | `>= 360` UTF-16 代码单元中文空格深路径工程（含旧图集代数）；`1280×800` | 1. 选中工程核对路径与缓存展示；<br/>2. 点击 `Rebuild Cache` -> `Confirm Rebuild`；<br/>3. 观察 `HubCacheProgressCard` 阶段推进直至完成，点击 `HubCacheOpenLogBtn`。 | 1. 全树所有 `Label` / `Button` 文本 **0 处包含 `"\\?\"`**；进度条 `bar` 与 `fill` 的 `corner_radius == 0.0`；<br/>2. 重建期间仅本工程 `ProjQuick_0` 显示 `"Maintaining…"` 禁用，其他工程行可正常点击选中；<br/>3. 完成后旧图集代数净空，新图集与 `MECOOK02` 统计显示于 `HubCacheResultBanner`，`Open Logs` 返回有效 `<state_dir>/cache-ops/<tx_id>` 目录。 |
| **`HCU-04`** | `B-04`, `B-05` / `HC-04`<br/>双防线工程忙碌拦截与释放后一键重试 | 温缓存工程：① 后台持 `.project-active.lock` + `Editor` 侧写锁；② 外部无共享删除打开单个 `.mcook`；`840×600` | 1. 持锁态下检视并点击确认清理；<br/>2. 核对 `HubCacheLockCard` 角色与 PID；<br/>3. 释放内核锁、注入单文件句柄占用点 `HubCacheRetryBtn`；<br/>4. 释放文件句柄后再次点击 `HubCacheRetryBtn`。 | 1. 两次拦截均显示 `Locked · In Use` (`AMBER`)，正文 `<= 3` 行且零 `\\?\`；第 1 次列出 `Editor (PID ...)`，第 2 次明确提示 `"0 Files Deleted"` 且兄弟 `.mcook` SHA-256 100% 未变；<br/>2. 句柄释放后点击 `Retry Clean` 一次成功清空缓存。 |
| **`HCU-05`** | `B-06a`, `B-06b` / `HC-05`（上）<br/>缓存只读拦截与显式授权继续 | `Library/Cache` 内含只读 `.mcook`，`assets/` 内亦含只读源资产；`840×600` | 1. 点击 `Clean Cache` -> `Confirm Clean` 触发 `ReadOnlyBlocked`；<br/>2. 核对 `HubCacheReadOnlyCard` 宽度与提示；<br/>3. 点击 `HubCacheClearReadOnlyBtn ("Clear Read-Only & Continue")`。 | 1. 默认拦截零文件删除，展开 `HubCacheReadOnlyCard`（按钮不超出 `235 px` 右边界）；<br/>2. 点击授权后干净清除 `Library/Cache`，且 `assets/` 下源资产只读属性与 SHA-256 100% 保持不变。 |
| **`HCU-06`** | `B-07` / `HC-05`（下）<br/>内部 Junction／Symlink 越界硬阻断与重扫恢复 | `Library/Cache/sprite-atlas` 设为指向外部诱饵库的 NTFS Junction；`1280×800` | 1. 选中工程触发扫描；<br/>2. 验证 `Clean / Rebuild` 禁用门控与 `HubCacheBlockedCard`；<br/>3. 安全移除 Junction 后点击 `HubCacheRescanBtn`。 | 1. 徽标显示 `Blocked · Check Path` (`RED`)，卡片准确列出 `Library/Cache/sprite-atlas` 与 `JunctionOrMountPoint`，写按钮全部禁用，外部诱饵文件 100% 未触碰；<br/>2. 移除链接点 `Re-scan` 后立即恢复正常可操作态。 |
| **`HCU-07`** | `B-08`<br/>引擎版本不匹配下 `Clean` 可用与 `Rebuild` 改绑闭环 | 工程需要 `2.0.0-alpha.0`，初始仅绑定不匹配或缺失 `CLI` 角色的引擎；`1280×800` | 1. 核对 `Clean Cache`（启用）与 `Rebuild Cache`（禁用 + `HubCacheBindEngineBtn`）；<br/>2. 点击引导绑回完整匹配引擎；<br/>3. 点击解锁后的 `Rebuild Cache` 完成重烘焙。 | 1. 缺匹配引擎时仍可正常执行 `Clean Cache`；<br/>2. 改绑匹配引擎后 `HubCacheRebuildBtn` 即时自动启用，重烘焙一次成功且 `last_opened_at` 保持不变。 |
| **`HCU-08`** | `B-09`, `B-10` / `HC-06`（上）<br/>坏资产重烘焙失败与用户中途取消的无损自动回滚 | 温缓存工程注入 `10 B` 损坏贴图（及慢烘焙模拟取消）；`1280×800` | 1. 执行 `Rebuild` 触发 `me-cli` 非零退出，核对回滚结果卡；<br/>2. 修复贴图，再次 `Rebuild` 并在 `Stage 2/3` 点击 `HubCacheCancelBtn`。 | 1. 坏贴图失败与中途取消两分支均先进入排空回滚，最终原温缓存 `Library/Cache` 100% 逐字节恢复（徽标恢复 `ReadyNonEmpty`）；<br/>2. `HubCacheResultBanner` 醒目提示 `"Cache Restored Intact"` 并给出损坏贴图路径与可用 `Open Logs` / `Retry Rebuild`。 |
| **`HCU-09`** | `B-11` / `HC-06`（下）<br/>崩溃残留三形态（`4A-1 / 4A-2 / 4B`）精确恢复 | 依次构造 `4A-1`（可回滚）、`4A-2`（`CommittingPurge` 半删不可回滚）与 `4B`（主缓存 + 孤儿）现场；`840×600` | 1. `4A-1` 下点击 `HubCacheRollbackBtn ("Restore Cache")`；<br/>2. 重新构造 `4A-2` 验证无 `Restore Cache`，点击 `HubCachePurgeBtn ("Purge Residue")`；<br/>3. `4B` 下点击 `Purge Residue`。 | 1. `4A-1` 原子恢复温缓存至 `ReadyNonEmpty`；<br/>2. `4A-2` 严格隐藏/禁用回滚防半残数据迁回，点击 `Purge Residue` 收敛至 `EmptyZero`；<br/>3. `4B` 仅清除孤儿目录而主缓存 100% 保留。 |
| **`HCU-10`** | `HC-08`<br/>`680×560`、`640×480` 窄窗抽屉全量滚动、`150% DPI` 与完整 `Tab` 环 | 同时展开 `LaunchDiagnosticsCard` 与 `HubCacheRecoveryCard`（最拥挤高度场景）；分别置 `680×560`、`640×480` 与 `1260×900 @ 1.5 DPI` | 1. 在 `640×480` 下点击行菜单 `Manage Cache`；<br/>2. 连续向下滚轮至 `max_detail_offset` 并逐个测试按钮 `layout.hit(center)`；<br/>3. 重置 `detail_offset = 0`，从 `Nav_Projects` 起连续按 `Tab` 跑完一整圈焦点环。 | 1. 窄窗抽屉自动展开并显示 `3.0 px` 直角滑块 `HubProjectDetailsScroll::thumb`；<br/>2. 滚至底端时所有缓存按钮与最末行 `HubRevealBtn` / `HubRemoveRecordBtn` 完整进入视口并精确命中，视口外裁切按钮不响应误触；<br/>3. `150% DPI` 物理坐标滚轮与状态栏悬停回显准确；`Tab` 环完整经过全部可见缓存按钮且窗口三枚控制钮稳居队尾。 |
| **`HCU-DESK-01`** | 原生桌面会话人工复验边界 | 真实 Windows 桌面图形会话（随集成测试批次执行，不在无头单测伪造） | 1. 点击 `HubCacheOpenLogBtn` 验证资源管理器定位 `<state_dir>/cache-ops/<tx_id>`；<br/>2. 真实打开有窗口 `me-editor` 期间在 Hub 点击 `Clean Cache` 验证实时锁提示，关闭 Editor 窗口后点 `Retry Clean`；<br/>3. 鼠标拖拽窗口边缘连续缩放到 `640×480` 及跨 `100% / 150% DPI` 显示器移动。 | 在 `docs/testing-batches.md` 批次验收记录中如实区分无头离屏已通过项（`HCU-01 ~ HCU-10`）与原生桌面会话复验项（`HCU-DESK-01`）。 |

### 6.1 缓存诊断与恢复走查回填（task_a11ee928）

候选为 `b8b7438` Windows x64 Release Hub、CLI、Editor 和 Player。本轮复算四程序 SHA-256。Hub 路径为 `target/hub-cache-release-b8b7438/bin/me-hub.exe`，SHA-256 为 `881c8895e57e9352412b48647fc7de5c66fe96f4d69151672ae47c9759cb7748`。沿用 `e4930c1` 驱动的正式矩阵 18/18、退出 `0` 及 173 组指纹对账。两份正式留档实测为 44,749 B 和 1,185 B，均低于 64 KB。原 QA 隔离目录已自清理，两次退出 `1` 的历史回执仍可复核。 [冻结候选][hub-visual-candidate] · [正式回执][hub-visual-qa] · [台账提交][hub-visual-batch]

本轮从同候选新建中文空格名 2D 隔离工程、独立 `hub-state` 和 `engine-pack`。首次维护 CLI 的队列包装层等待 90 秒后超时，未产生缓存事务。直接重试后，`cache-rebuild`、`cache-inspect`、`project open --target player --headless` 均退出 `0`。重建后为 `ReadyNonEmpty`，14 个受保护文件的指纹全部保持，`last_opened_at` 仍为 `0`。随后 Player 返回匹配的 Ready，stdout 与 `result.ron` 八字段一致，PID 为 `20436`，启动场景为 `assets/scenes/Main.mscene.ron`，抓帧 `1280×720`，`last_opened_at` 更新为 `1796164024084`。 [隔离工程、命令与 Ready 索引][hub-visual-index]

| 编号 | 同候选 QA 操作与判定 | 证据 |
| --- | --- | --- |
| HCU-01 | 离屏通过。检视空工程与平铺工程时保持目录只读，空徽标为 `0 B · Empty`，Clean 禁用。确认 Rebuild 后回到 `ReadyNonEmpty`，源文件与属性保持。 | [UI 明细及 HC-03][hub-visual-log] |
| HCU-02 | 离屏通过。`840×600` 行菜单可完整显示，Manage Cache 滚到 Clean 并聚焦。四类缓存合计对账通过，保护范围回显 `EditorLayouts 120 B`、未受管 `48 B`。Esc 收起确认条并返焦 Clean，确认才清理，受保护文件字节与 `last_opened_at` 保持。 | [UI 明细及 HC-01][hub-visual-log] |
| HCU-03 | 离屏通过。HCU 的中文空格路径用例断言工程根至少 360 个 UTF-16 代码单元，显示无扩展前缀，进度细条直角，仅当前工程进入 Maintaining。完成后检查新图集、旧代清理及 Open Logs 的 Reveal 路径与日志存在。独立 HC-02 的工程根实测 347，最深图集页两轮均为 527。 | [UI 明细及 HC-02][hub-visual-log] |
| HCU-04 | 离屏通过。活动锁显示 Editor/PID，外部文件句柄拦截报告 `0 Files Deleted`，缓存文件守恒。释放后 Retry Clean 成功。HC-04 的活动锁和外部句柄两组 Clean／Rebuild 拦截均退出 `5`，释放后重建退出 `0`。 | [UI 明细及 HC-04][hub-visual-log] |
| HCU-05 | 离屏通过。只读缓存默认拦截，确认 `Clear Read-Only & Continue` 后继续。窄栏按钮布局与源资产只读位、指纹保持通过。 | [UI 明细及 HC-05][hub-visual-log] |
| HCU-06 | 离屏通过。Junction 显示 `Blocked · Check Path` 并禁止写入。移除后 Re-scan 恢复，外部诱饵文件指纹保持。 | [UI 明细及 HC-05][hub-visual-log] |
| HCU-07 | 离屏通过。缺匹配 CLI 时 Clean 可用、Rebuild 禁用。改绑后 Rebuild 解锁并成功，维护操作保持 `last_opened_at`。 | [正式 UI 结果][hub-visual-log] |
| HCU-08 | 离屏通过。坏贴图与中途取消均排空子进程并恢复温缓存，结果卡显示 `Cache Restored Intact`。同批后台坏资产与 1 ms 超时分支均退出 `5`，缓存指纹复核一致。 | [UI 明细及 HC-06][hub-visual-log] |
| HCU-09 | 离屏通过。4A-1 恢复温缓存，4A-2 隐藏回滚并清除半删残留，4B 清除孤儿并保留主缓存。重启回滚与重建后的 Player 均匹配 Ready。 | [UI 明细、恢复与 Ready][hub-visual-log] |
| HCU-10 | 离屏通过。`640×480`、`680×560`、`840×600`、`1260×900 @ 1.5` 验证抽屉滚动、按钮中心命中、裁切保护、Tab 焦点环和窗口控制钮队尾。滑块为 `3.0` 逻辑 px、直角。 | [正式 UI 结果][hub-visual-log] |

#### HCU-DESK-01 原生差额

现场使用同指纹 Hub 与隔离 `--state-dir`、独立工程，记录实际窗口客户区、DPI、操作前后状态与证据文件。实测窗口及 DPI 当前为空。原生证据目录为 `tmp/docs-artifacts/testing-batches/hub-project-cache/task_a11ee928/`。

| 现场项目 | 操作和采证 | 本轮结果 |
| --- | --- | --- |
| 资源管理器定位 | 重建后点击 Open Logs，核对资源管理器地址栏与本次 `cache-ops/<tx_id>`，确认 stdout／stderr 日志可见。 | 未执行。需 Windows Shell 窗口。离屏 Reveal 路径与日志存在已通过 HCU-03。 |
| 真实窗口持锁与释放 | 打开隔离工程的 Editor 窗口，在 Hub 确认 Clean，记下 Editor PID、零删除和受保护文件指纹。正常关闭 Editor 后点击 Retry Clean，记录徽标与缓存结果。 | 未执行。需真实 Editor 窗口及进程关闭交接。后台活动锁与句柄证据见 HCU-04。 |
| 窄窗键盘返焦 | 实拖窗口到 `640×480`，经行菜单进入 Manage Cache，展开确认后按 Esc，记录返焦 Clean、Tab 环与滚动后命中。 | 未执行。需真实窗口缩放与键盘输入。离屏 Esc 与 Tab 分别见 HCU-02、HCU-10。 |
| 混合 DPI | 在 `100%`／`150%` 显示器之间双向移动窗口，记录迁移前后 DPI，复点 Clean、Retry 与 Open Logs，检查裁切和命中。 | 未执行。需可切换的混合 DPI 显示器及桌面输入。离屏比例为 1.0 和 1.5。 |

**退回复验准备。** 保留的隔离工程通过同指纹 Hub 的后台 `project cache-inspect`，退出 `0`，状态为 `ReadyNonEmpty`。已核对现存事务目录及 stdout／stderr 日志的指纹，14 个受保护文件和工程列表均保持原字节。实际资源管理器定位、Editor 窗口持锁与释放、窄窗键盘返焦及跨 DPI 结果仍待交互式 Windows 桌面记录。本轮会话仅具备无头验收条件。 [现场准备回执][hub-visual-desk-preflight]

[hub-visual-candidate]: ../../tmp/docs-artifacts/testing-batches/hub-project-cache/task_5e17ed21/candidate.json
[hub-visual-qa]: ../../tmp/docs-artifacts/testing-batches/hub-project-cache/task_5e17ed21/retest-e4930c1/receipt.json
[hub-visual-log]: ../../tmp/docs-artifacts/testing-batches/hub-project-cache/task_5e17ed21/retest-e4930c1/formal/hub-cache-verify.log
[hub-visual-batch]: https://github.com/lyzardiar/MEgine/commit/24299eb6b3e3dd34913bf27de8a829d09fcf0188
[hub-visual-index]: ../../tmp/docs-artifacts/testing-batches/hub-project-cache/task_a11ee928/evidence-index.json
[hub-visual-desk-preflight]: ../../tmp/docs-artifacts/testing-batches/hub-project-cache/task_a11ee928/producer-recheck/desktop-preflight.json
