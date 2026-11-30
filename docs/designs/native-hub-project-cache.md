# 原生 Hub 工程缓存诊断、安全隔离与重建规格

- **文档路径**：`docs/designs/native-hub-project-cache.md`
- **关联任务**：`task_daeb1e12`
- **所属分期**：Phase 4B（原生 MEngine Hub 工程级 `Library/Cache` 空间检视、占用门控、两阶段隔离清理与完整重建）
- **状态**：Approved Specification（供程序实现、视觉对账与 QA 批次验收执行）
- **上游对齐基线**：`scripts/check-arch.py` · `crates/me-project/src/{lib.rs, paths.rs, publish.rs, startup.rs}` · `crates/me-hub/src/{cli.rs, state.rs, projects_view.rs, install.rs, launch_runner.rs, headless_ui.rs}` · `crates/me-cli/src/{cook.rs, build_cmd.rs}` · `crates/me-asset/src/{cooker.rs, sprite_atlas.rs}` · `crates/me-editor/src/{asset_cache.rs, project_startup.rs, state.rs}` · `docs/designs/native-hub-project-launch.md` · `docs/designs/webgpu-player-build.md`
- **写作准则**：ASD-STE100（主动语态、单一职责短句、术语一致、零歧义）

---

## 0. 设计目标与跨模块单一真值口径

本规格以原生 Hub（`crates/me-hub`）与工程级 `Library/Cache` 约定为基线，定义可重建派生缓存的目录识别、确定性空间统计、跨进程活动锁与句柄占用反馈、两阶段原子隔离与完整重烘焙编排、只读／重解析点／中断异常恢复状态表，以及覆盖中文超长路径、旧工程与源资产零篡改的后台验收夹具。

全篇强制锁定以下七项跨章统一契约：
1. **唯一桌面受管可清理路径**：严格限定为 `<project_root>/Library/Cache` 与崩溃残留目录 `<project_root>/Library/.hub-cache-quarantine-<tx_id>`（固定前缀常量 `QUARANTINE_PREFIX = ".hub-cache-quarantine-"`）。
2. **内部事务与锁控制侧车**：固定置于 `<project_root>/Library/` 直接子级，包含 `0 B` 内核锁哨兵 `.project-active.lock`、存活会话侧写目录 `.active-sessions/<pid>-<nonce8>.ron` 与预写事务日志 `.hub-cache-journal.ron`；扫描器识别上述控制项，绝不将其混入未受管文件或可回收字节数。
3. **无环与全链路 RON 门禁**：`me-project` 与 `me-hub` 严守 `scripts/check-arch.py` 的 `ECS_FORBIDDEN_CRATES`（零 `me-ecs` / `me-app` 依赖）与 `NO_SERDE_JSON_CRATES`（零 `serde_json` 依赖），全部持久化结构与 CLI 输出统一采用 UTF-8 `ron`。
4. **父子零空窗排他锁委派**：Hub 执行完整重建时全程持有 `ExclusiveProjectLock`（句柄不可继承），通过环境变量 `MENGINE_HUB_LOCK_TX="<tx_id>:<hub_pid>"` 授权子进程 `me-cli cook <root> --clean` 安全执行，消除释放重获锁之间的竞态窗口。
5. **Hub 状态与构建日志目录**：统一位于 `<state_dir>/cache-ops/<tx_id>/{stdout.log, stderr.log}`（默认 `~/.mengine/cache-ops/`，自动化测试强制通过 `--state-dir` 隔离）。
6. **Windows 扩展路径与可读展示分离**：内部文件系统访问统一经 `to_verbatim_fs_path` 转换为 `\\?\` / `\\?\UNC\` 路径以突破 `MAX_PATH = 260` 限制；对外 RON 输出、错误消息与 UI 文本统一经 `to_display_path` 剥离 `\\?\` 前缀。
7. **无窗口 CLI 统一子命令**：固定为 `me-hub [--state-dir DIR] project cache-inspect | cache-clean | cache-rebuild | cache-recover`。

---

## 1. 受管缓存目录边界、分类空间统计与路径重解析安全契约

### 1.1 架构红线与跨包模块切分

#### 1.1.1 架构门禁不变量

1. `me-project` 保持基础契约层定位，仅依赖 `ron`、`serde`、`semver`、`getrandom` 与平台系统头（`windows-sys` / `libc`），严禁反向依赖 `me-asset`、`me-render`、`me-ecs`、`me-app` 或 `me-editor`。
2. 所有新增或修改的 Rust 源文件控制在 `<= 450` 行以内，低于 `scripts/check-arch.py` 的 `600` 行软上限。

#### 1.1.2 全链路模块切分总表

| 所属包 | 模块路径 | 行数预算 | 核心公开类型与职责边界 |
| :--- | :--- | :---: | :--- |
| `me-project` | `crates/me-project/src/cache_paths.rs`（新增） | `<= 280` 行 | `QUARANTINE_PREFIX`、`CACHE_JOURNAL_FILE`、`to_verbatim_fs_path`、`to_display_path`、`is_reparse_or_symlink`、`query_reparse_kind`、`verify_cache_ancestors`、`is_hub_internal_control_entry` |
| `me-project` | `crates/me-project/src/cache_inspect.rs`（新增） | `<= 320` 行 | `inspect_project_cache`、`CacheInspectionReport`、`CacheHealthState`、`CacheSubcategoryKind`、`CacheSubcategorySummary`、`QuarantineResidueEntry`、`UnmanagedLibrarySummary`、`ReparsePointViolation` |
| `me-project` | `crates/me-project/src/active_lock.rs`（新增） | `<= 260` 行 | `.project-active.lock` 与 `.active-sessions/` 双模 OS 文件锁（`SharedProjectLock`、`ExclusiveProjectLock`、`ActiveSessionRecord`、`CacheLockState`、`CacheLockConflict`、`probe_active_sessions`、`verify_delegated_lock_tx`） |
| `me-project` | `crates/me-project/src/cache_journal.rs`（新增） | `<= 280` 行 | `CacheJournal`、`CacheTxMode`、`CacheTxStage`、`scan_readonly_entries`、`quarantine_rename`、`rollback_rename`、`safe_remove_cache_tree`、`verify_rebuilt_cache`（轻量 44 字节 `MECOOK02` 头与 `catalog.ron` 核验） |
| `me-hub` | `crates/me-hub/src/path_fmt.rs`（新增） | `<= 140` 行 | `display_path`、`clean_error_text`、`middle_elide_path`、`format_byte_size`（对齐 `HUB-02` 中文长路径展示） |
| `me-hub` | `crates/me-hub/src/cache_tx.rs`（新增） | `<= 360` 行 | 封装 GUI 后台线程与 CLI 共用的四阶段事务：`inspect_hub_cache`（输出 `HubCacheInspectReport`）、`execute_clean`、`execute_rebuild`、`execute_recover` |
| `me-hub` | `crates/me-hub/src/cache_view.rs`（新增） | `<= 280` 行 | 渲染 `HubProjectDetailsScroll` 内的 `Project Cache` 诊断与操作块（五态徽标、确认行、占用重试卡、只读授权卡、隔离恢复卡） |
| `me-hub` | `crates/me-hub/src/headless_cache_ui.rs`（新增） | `<= 280` 行 | 实现 `--verify-hub-cache-ui <DIR>` 无窗口离屏 UI 状态机与几何命中验证 |
| `me-hub` | `crates/me-hub/src/{cli.rs, projects_view.rs, state.rs, input.rs, launch_runner.rs}` | 各 `<= 500` 行 | 接入 `project cache-*` 子命令、行菜单 `Manage Cache`、异步代际扫描与 `Attempt` 共享锁无缝交接 |
| `me-editor` / `me-player` / `me-cli` | `me-editor/src/project_startup.rs`、`me-player/src/main.rs`、`me-cli/src/{cook.rs, build_cmd.rs}` | 各 `<= 450` 行 | 接入 `SharedProjectLock` / `ExclusiveProjectLock`；修正 `cook.rs` 在 `--clean` 模式下源贴图或网格损坏必须返回非零退出码 |

---

### 1.2 受管可重建路径与受保护源数据硬边界

#### 1.2.1 受管理可重建缓存四子类与隔离残留定义

`<project_root>/Library/Cache` 内全部常规文件按相对 `Library/Cache` 的规范化首级路径归入四个互斥完备子类：

| 子类枚举 (`CacheSubcategoryKind`) | 相对 `<project_root>` 路径模式 | 产生模块与最小合法头特征 | 重建途径 |
| :--- | :--- | :--- | :--- |
| `CookedAssets` | `Library/Cache/<00..ff>/<64-hex>.mcook`<br/>`Library/Cache/sprites/<00..ff>/<64-hex>.mcook`<br/>`Library/Cache/<00..ff>/*.mcook.*.tmp`<br/>`Library/Cache/sprites/<00..ff>/*.mcook.*.tmp`<br/>`Library/Cache/*.ron` | `me-asset::CookCache`（`me-cli cook`、Editor 导入、运行时 Sprite 烘焙）；首部 8 字节魔数 `MECOOK02`，最小合法长度 `>= 44 B` | Editor / Player 按需重烘焙，或 `me-cli cook <root>` 全量并行烘焙 |
| `SpriteAtlases` | `Library/Cache/sprite-atlas/catalog.ron`<br/>`Library/Cache/sprite-atlas/generations/<guid>-<key>-<id>/{manifest.ron, page-<00..63>.mcook}`<br/>`Library/Cache/sprite-atlas/generations/.stage-*` | `me-asset::sprite_atlas`；`catalog.ron` 含魔数 `"ME-SPRITE-ATLAS-CATALOG"`，`manifest.ron` 含 `"ME-SPRITE-ATLAS"`，`page-*.mcook >= 44 B` | `me-cli cook <root>`（调用 `bake_sprite_atlases`）或 Editor 图集 `Repack`；未重建前运行态自动回退源散图 |
| `EditorFastCache` | `Library/Cache/fast_v4/m_<24-hex>.bin`<br/>`Library/Cache/fast_v4/t_<24-hex>.bin`<br/>`Library/Cache/fast_v4/h_<24-hex>.bin`<br/>`Library/Cache/fast_v4/*.tmp` | `me-editor::asset_cache`；`m_*.bin` 魔数 `MEMSH004` (`>= 56 B`)，`t_*.bin` 魔数 `METEX005` (`>= 16 B`)，`h_*.bin` 魔数 `MEHDR005` (`>= 12 B`) | Editor 打开 3D 场景或切换采样环境时按需重生 |
| `OtherCacheEntries` | `Library/Cache/` 下不属于上述三类的其余常规文件 | 根级未完成 `.tmp` 或历史扩展缓存分片 | 随 `Library/Cache` 整体纳入隔离清理，保证总字节精确守恒 |
| 独立残留项：`QuarantineResidue` | `Library/.hub-cache-quarantine-<tx_id>/**` | 上次 Hub 清理／重建在阶段 1 重命名后因崩溃或断电遗留的隔离目录 | 计入 `reclaimable_total_bytes`，通过 `cache-recover` 或后续清理回收 |

#### 1.2.2 针对 `cook.rs::clean_cache_except_atlases` 的完整图集清理补齐规则

核查 `crates/me-cli/src/cook.rs` 第 106–146 行，`me-cli cook <project> --clean` 内部的 `clean_cache_except_atlases` 显式跳过了 `Library/Cache/sprite-atlas` 目录。为消除历史图集旧代数堆积与已删除图集残留：
1. Hub 执行「清理缓存（`Clean`）」与「完整重建缓存（`Rebuild`）」时，阶段 1 先将**包含 `Library/Cache/sprite-atlas/` 在内的整个 `<project_root>/Library/Cache`** 同卷原子重命名为 `<project_root>/Library/.hub-cache-quarantine-<tx_id>`；
2. `Rebuild` 阶段 2 在空 `Library/Cache` 基线上调用匹配引擎的 `me-cli cook <project_root> --clean`，由 `bake_sprite_atlases` 从 `.spriteatlas.ron` 与 `.meta` 完整重烘焙纯净图集代数；
3. `me-cli cook --clean` 自身的原地行为保持不变，兼容既有 CLI 增量与单测预期。

#### 1.2.3 严禁触碰的受保护源数据、用户布局与兄弟目录硬边界表

Hub 缓存检视、隔离、清理、重建与恢复对以下全部路径执行**绝对只读保护（零删除、零重命名、零字节修改、零权限篡改）**：

| 保护类别 | 相对 `<project_root>` 路径范围 | 扫描统计行为 | 清理 / 重建硬约束 |
| :--- | :--- | :--- | :--- |
| **工程清单** | `meproject.ron` | 仅通过 `Project::open` 只读校验合法性，不计入缓存体积 | **严禁触碰**；前后 SHA-256 逐字节恒等 |
| **标准源资产与侧车** | `assets/**` 及全工程 `**/*.meta` | 不进入缓存空间扫描（仅 `Rebuild` 阶段由 `me-cli cook` 只读读取） | **严禁触碰**；严禁改动或重建任何 `.meta` 的 `AssetGuid` |
| **平铺旧工程源目录** | 无 `assets/` 目录时的 `<root>/scenes/**`、`Textures/**`、`Models/**`、`Materials/**`、`README.md` 等（如 `orca-bistro`） | 不扫描；缓存治理固定锚定 `<root>/Library`，**严禁通过 `asset_mount(root)` 推断清理范围** | **严禁触碰**；即使 `project.assets == project.root` 且源场景带只读属性，亦零触碰放行 |
| **脚本与工程配置** | `scripts/**`（含 `mengine.d.ts`）、`tsconfig.json`、`.vscode/**`、`.git/**`、`.gitignore` | 不扫描、不计入缓存 | **严禁触碰** |
| **用户自定义编辑器布局** | `Library/EditorLayouts/**`（如 `Library/EditorLayouts/custom.ron`） | 非跟随只读统计至 `protected_editor_layouts_bytes` / `protected_editor_layouts_files`，**严禁计入 `reclaimable_total_bytes`** | **严禁触碰**；因此**严禁对整个 `<root>/Library` 目录执行删除或重命名** |
| **`Library/` 下其他非受管目录或文件** | `Library/<其他>`（除 `Cache`、`EditorLayouts` 与 4 类 `.` 前缀内部控制项外的一切条目，含 `docs/designs/webgpu-player-build.md` 定义的独立 `Library/WebCache` 或第三方插件文件） | 非跟随只读统计至 `unmanaged_library`（`bytes`、`file_count`、`top_level_entries`），**不计入 `reclaimable_total_bytes`** | **严禁盲删或重命名**；执行桌面缓存清理／重建时原样保留在 `<root>/Library/` 下 |

---

### 1.3 确定性空间统计算法与分类健康度判定

#### 1.3.1 非跟随扫描与空间守恒等式

1. **只读零落盘遍历**：扫描器仅枚举 `<resolved_root>/Library` 子树；若 `<resolved_root>/Library` 不存在（`ErrorKind::NotFound`），立即返回 `Empty`（`0 B`）且**绝不创建 `Library/` 目录或锁文件**。
2. **字典序迭代栈**：全程仅调用 `std::fs::symlink_metadata`（严禁调用跟随链接的 `std::fs::metadata`），目录项按 `OsString` 升序排序后压入显式迭代栈（最大深度 `MAX_CACHE_SCAN_DEPTH = 32`），保证同磁盘状态多次输出 RON 逐字节一致。
3. **两条严格字节守恒不变量**（常规文件逻辑长度 `meta.len()` 饱和累加，目录本身计 `0`）：
   - `cache_root_bytes == subcategories.iter().map(|s| s.bytes).sum()` 且 `cache_file_count == subcategories.iter().map(|s| s.file_count).sum()`；
   - `reclaimable_total_bytes == cache_root_bytes + quarantine_bytes` 且 `reclaimable_file_count == cache_file_count + quarantine_file_count`。
4. **毫秒级文件头与脏分片快检（`dirty_file_count`）**：不读取大文件载荷，仅按元数据判定脏项：
   - 路径含 `.stage-` 段或文件名以 `.tmp` 结尾；
   - `.mcook`（含图集 `page-*.mcook`）长度 `< 44` 字节；
   - `fast_v4/` 下 `m_*.bin < 56 B`、`t_*.bin < 16 B`、`h_*.bin < 12 B` 或未知残片；
   - `Library/Cache/sprite-atlas/catalog.ron` 存在但缺失 `"ME-SPRITE-ATLAS-CATALOG"` 或 RON 语法损坏。

#### 1.3.2 `CacheHealthState` 六态严格全序优先级

| 优先级 | `CacheHealthState` | 精确触发判定条件 | 写操作（清理／重建）门控策略 |
| :---: | :--- | :--- | :--- |
| **1（最高）** | `ReparsePointBlocked` | `!reparse_violations.is_empty()` | **强制阻断**（CLI 写命令退出码 `3`，UI 红色阻断横幅并禁用清理／重建） |
| **2** | `ScanIoError` | 无重解析违规，且 `!io_errors.is_empty()` | **安全阻断**（CLI 写命令退出码 `3`，提示解除文件锁或权限错误后重试） |
| **3** | `QuarantineResidue` | 无上述错误，且 `!quarantine_entries.is_empty()` | 主 `Library/Cache` 为空时阻断常规清理并引导 `Restore Cache` / `Purge Residue`；主缓存非空时归入孤儿空间回收 |
| **4** | `PartialOrDirty` | 无上述三项，且任一子类 `dirty_file_count > 0` | 允许安全清理或完整重建，UI 提示存在中断临时分片 |
| **5** | `Healthy` | 无上述四项，且 `cache_file_count > 0` | 常态健康，允许清理或完整重建 |
| **6（最低）** | `Empty` | 无上述五项，且 `cache_file_count == 0 && quarantine_entries.is_empty()` | UI `Clean Cache` 置灰禁用，`Rebuild Cache` 在匹配 `me-cli` 可用时允许预烘焙 |

---

### 1.4 符号链接、Windows 重解析点与环路阻断契约

1. **工程根准入 vs 内部缓存树零容忍**：
   - 用户传入的工程根路径本身**允许**是合法符号链接或 Windows Directory Junction（对齐 `native-hub-project-launch.md` §2，`Project::open` 解析出 `resolved_root`）。
   - 从 `<resolved_root>/Library` 起（含 `Library` 自身、`Library/Cache/**`、`.hub-cache-quarantine-*/**` 及内部控制文件），**严禁存在任何符号链接、NTFS Directory Junction、Volume Mount Point、非目录根冲突或 `canonicalize` 容器外逃逸**。
2. **跨平台识别与环路守卫**：
   - Windows 快路径检查 `MetadataExt::file_attributes(&meta) & 0x0000_0400 != 0`（`FILE_ATTRIBUTE_REPARSE_POINT`）；命中后以 `FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_BACKUP_SEMANTICS` 读取 `ReparseTag`，区分 `ReparseKind::Symlink` (`0xA000_000C`)、`ReparseKind::JunctionOrMountPoint` (`0xA000_0003`) 与 `ReparseKind::OtherReparsePoint(tag)`。
   - Unix 检查 `symlink_metadata(path)?.file_type().is_symlink()` -> `ReparseKind::Symlink`。
   - 若 `Library` 或 `Library/Cache` 为普通文件，记 `ReparseKind::InvalidCacheRootKind`；若 `canonicalize` 结果不满足 `starts_with(&canonical_resolved_root)`，记 `ReparseKind::CanonicalEscape`；遍历栈维护祖先 `directory_id` 集合，命中重复节点记 `ReparseKind::DirectoryCycle`。
   - 一旦命中任一违规，**绝不跟随进入该节点**，立即置 `CacheHealthState::ReparsePointBlocked`；写操作在阶段 0 执行二次同步复检防 TOCTOU 竞态。

---

### 1.5 Windows 中文、空格与 `>= 260` UTF-16 超长路径规范

1. **内部 `to_verbatim_fs_path` 强制转换**：Windows 下所有缓存扫描、锁打开、日志原子写入、`rename_exclusive` 及目录清理在调用 OS API 前统一转换为规范化扩展路径（本地盘 `G:\...` -> `\\?\G:\...`，UNC `\\srv\share\...` -> `\\?\UNC\srv\share\...`，幂等不重复叠加，先在宽字符层折叠 `/`、`.` 与词法 `..`），支持最高 `32,767` 个 UTF-16 代码单元。
2. **外部展示零 `\\?\` 泄露**：`project_root`、`cache_root`、错误消息、CLI 标准输出与 Hub UI 统一调用 `to_display_path` 剥离 `\\?\` 前缀并保留原始中文与空格；工程内明细路径（`reparse_violations[].relative_path`、`quarantine_entries[].relative_path`）统一输出为 `/` 分隔的工程相对路径。

---

## 2. 跨进程工程活动锁协议、占用检测反馈与 Hub／CLI 操作契约

### 2.1 跨进程双模工程活动锁协议（补齐运行期与外部 CLI 盲区）

#### 2.1.1 磁盘锁哨兵与存活会话侧写分离布局

```text
<project_root>/Library/
├── .project-active.lock                  # 0 字节纯内核锁哨兵（永不写入、永不截断、释放时不删除）
├── .active-sessions/                     # 存活会话可读摘要目录（每进程独立文件，互不覆盖）
│   └── <pid>-<nonce8>.ron                # 写入 ActiveSessionRecord 后由该持有者施加共享锁
├── .hub-cache-journal.ron                # 两阶段缓存维护预写事务日志（提交/回滚后删除）
├── .hub-cache-quarantine-<tx_id>/        # 阶段 1 同卷原子重命名隔离目录
├── Cache/                                # 唯一受管桌面派生缓存根目录
└── EditorLayouts/                        # 受保护用户编辑器布局目录
```

1. **`.project-active.lock` 零字节与禁删不变量**：所有进程以 `read(true).write(true).create(true).truncate(false)` 打开该文件，仅调用 `File::try_lock_shared()`（共享会话锁）或 `File::try_lock()`（排他维护锁），**严禁写入字节、截断或 `unlink` 删除**，彻底规避 Windows `LockFileEx` 共享锁下的写入冲突（`os error 33`）与 Unix `flock` 删重建导致的双 inode 锁失效。
2. **`.active-sessions/<pid>-<nonce8>.ron` 内核级存活真值探测**：
   - 持有者拿锁后创建独立侧写文件写入 `ActiveSessionRecord { schema_version: 1, pid, role, mode, operation, engine_version, build_id, started_at_ms }`，并对该侧写句柄调用 `try_lock_shared()`；正常退出 `Drop` 时先解锁删除自身侧写，再关闭 `.project-active.lock`。
   - 观察者探测 `.active-sessions/*.ron` 时对每项调用非阻塞排他 `probe.try_lock()`：返回 `WouldBlock` 证明该进程在 OS 内核层面 **100% 存活**（免疫 PID 复用误报），随即只读解析其角色与 PID；返回 `Ok(())` 证明原进程已崩溃退出（OS 已自动释放全部内核锁句柄），立即解锁忽略并在排他维护时顺带清扫孤儿侧写，实现**强杀与断电零死锁恢复**。

#### 2.1.2 双模锁相容矩阵与四端接入生命周期

| 当前锁状态 ＼ 请求动作 | 请求 `SharedProjectLock`（Editor / Player / Hub `Attempt` / 增量 `cook` / `build`） | 请求 `ExclusiveProjectLock`（Hub `Clean` / `Rebuild` / `Recover` / 外部 `cook --clean`） | 只读 `cache-inspect` / UI 异步扫描 |
| :--- | :--- | :--- | :--- |
| **`Unlocked`** | 立即成功 -> `ActiveShared` | 立即成功 -> `ActiveExclusive`（顺带清理孤儿侧写） | 返回 `Unlocked`（零文件创建） |
| **`ActiveShared`** | 立即成功（支持 `Attempt` -> 子进程无缝叠加交接、Editor + Player 同开） | **立即非阻塞失败** -> 返回 `CacheInUse`（Exit `5`，`0` 文件删除） | 返回 `ActiveShared` 与存活 `active_holders` |
| **`ActiveExclusive`** | 退避重试 `3 × 10 ms` 后仍锁 -> 返回 `CacheMaintenanceInProgress`（Exit `5`） | **立即非阻塞失败** -> 返回 `CacheInUse`（Exit `5`） | 返回 `ActiveExclusive` 与维护操作信息 |

- **四端接入点**：
  1. **Hub `Attempt::start` -> `Editor / Player`**：`Attempt` 预检通过后先拿 `SharedProjectLock` 再 `spawn` 子进程；子进程在 `project_startup.rs`（Editor）或 `main.rs`（Player）挂载缓存前拿自身 `SharedProjectLock` 并汇报 `Ready`；Hub 收到 `Ready` 后释放 `Attempt` 锁，子进程持续持锁至窗口关闭，全程零空窗。
  2. **`me-cli cook / build`**：增量 `cook` 与 `build` 持 `SharedProjectLock`；外部直接运行 `me-cli cook <dir> --clean` 请求 `ExclusiveProjectLock`（被占则报 `CacheInUse` 退出 `5`）；Hub `Rebuild` 拉起的受控子进程通过 `MENGINE_HUB_LOCK_TX="<tx_id>:<hub_pid>"` 验证父进程排他锁身份后直接执行。

#### 2.1.3 双重占用防线（防外部无锁句柄造成“半删损坏”）

1. **第一道防线（`ConflictReason::ActiveLockHeld`）**：阶段 0 在 `.project-active.lock` 上 `try_lock()` 返回 `WouldBlock` 时，早于任何目录操作直接拦截，读取存活侧写列出具体角色与 PID（若侧写缺失或损坏，安全降级输出通用提示且绝不崩溃）。
2. **第二道防线（`ConflictReason::OsHandleSharingViolation`）**：阶段 1 对整个 `<root>/Library/Cache` 执行同卷原子 `rename_exclusive` 至 `.hub-cache-quarantine-<tx_id>`。在 Windows NTFS 上，只要缓存子树内任一 `.mcook` 或 `.bin` 被资源管理器、杀毒软件或旧进程以无 `FILE_SHARE_DELETE` 或 `memmap2::Mmap` 映射打开，整目录重命名在**删除 `0` 个文件前**立即原子失败并返回 `os error 32 / 33 / 5`，归一映射为 `CacheInUse`（Exit `5`），同目录其余全部缓存文件 100% 完好保留。

---

### 2.2 Hub 原生界面交互与窄窗可访问性契约

#### 2.2.1 双入口联动与五态徽标（`HubCacheBadge`）

1. **列表行菜单入口**：`HubRowMenu`（高 `28 px`）包含 `Run in Player` (`94 px`)、**`ProjMenuCache_<index> ("Manage Cache", 98 px)`**、`Reveal in Explorer` (`112 px`)、`Remove Record…` (`108 px`)，总宽 `430 px <= 508 px`，在 `640×480` 窄窗下完整单行容纳。点击 `Manage Cache` 展开详情抽屉、触发后台非阻塞扫描、将 `Project Cache` 滚入视口并聚焦首个可用操作钮。
2. **详情区 `Project Cache` 五态徽标与操作矩阵**：

| `CacheBadgeState` | 触发条件 | 徽标文案与色板 | 按钮门控与卡片交互 |
| :--- | :--- | :--- | :--- |
| `ReadyNonEmpty` | 无锁、无阻断、无待决回滚隔离，且 `cache_root_bytes > 0` | `"{size} ({n} files)"` (`CYAN` `#38BDF8`) | 展示四子类体积摘要；`HubCacheCleanBtn ("Clean Cache")` 启用；`HubCacheRebuildBtn ("Rebuild Cache")` 在匹配 `me-cli` 可用时启用（否则置灰并附引擎绑定入口）；点击任一按钮展开行内二次确认条 `HubCacheConfirmRow`（支持 `Esc` 取消） |
| `EmptyZero` | 无锁、无阻断、无隔离残留，且 `reclaimable_total_bytes == 0` | `"0 B · Empty"` (`MUTED` `#AAA8AF`) | **`HubCacheCleanBtn` 置灰禁用**；匹配 `me-cli` 可用时 `HubCacheRebuildBtn` 保持启用（支持一键预烘焙） |
| `LockedInUse` | 探测到活动锁占用，或刚因 `CacheInUse`（含 `os error 32`）中止 | `"Locked · In Use"` (`AMBER` `#F5A524`) | **禁用 `Clean` 与 `Rebuild`**；展开 `HubCacheLockCard`（`<= 3` 行，零 `\\?\`）显示占用角色与 PID；提供 `HubCacheRetryBtn`（`"Retry Clean"` / `"Retry Rebuild"` / `"Retry Check"`） |
| `QuarantinePending` | 无锁，存在 `.hub-cache-quarantine-*` 且主 `Library/Cache` 为空 | `"Recovery Needed"` (`RED` `#F04D58`) | 展开 `HubCacheRecoveryCard`：`can_rollback == true` 时启用 `HubCacheRollbackBtn ("Restore Cache")` 原子恢复原缓存，同时提供 `HubCachePurgeBtn ("Purge Residue")` 彻底清除残留 |
| `BlockedError` | `ReparsePointBlocked`、`ScanIoError` 或刚触发 `ReadOnlyBlocked` | `"Blocked · Check Path"` (`RED` / `AMBER`) | 重解析或 IO 错误时禁用写按钮并展示违规相对路径；`ReadOnlyBlocked` 时展开 `HubCacheReadOnlyCard` 提供 `HubCacheClearReadOnlyBtn ("Clear Read-Only & Continue")` |

3. **窄窗与键盘无障碍**：在 `1280×800`、`840×600`、`680×560`、`640×480` 与 `150% DPI` 下，`Project Cache` 所有卡片均纳入 `HubProjectDetailsScroll` 滚动计算并常驻直角滚动指示条；`Tab` 顺序遍历全部可见缓存按钮并自动滚入视口；缓存操作全程**绝不更新 `hub_projects.ron` 的 `last_opened_at`**。

---

### 2.3 `me-hub` 无窗口 CLI 语法、统一 RON 输出与退出码契约

#### 2.3.1 CLI 命令语法

```text
me-hub [--state-dir DIR] [--verify-hub-ui DIR] [--verify-hub-cache-ui DIR]
me-hub [--state-dir DIR] project cache-inspect DIR
me-hub [--state-dir DIR] project cache-clean DIR [--clear-readonly]
me-hub [--state-dir DIR] project cache-rebuild DIR [--engine DIR] [--clear-readonly] [--timeout-ms MS]
me-hub [--state-dir DIR] project cache-recover DIR --action rollback|purge [--clear-readonly]
```

#### 2.3.2 唯一权威 RON 输出结构（`stdout`）

```rust
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HubCacheInspectReport {
    pub schema_version: u32,                               // 固定为 1
    pub project_root: String,                              // 剥离 \\?\ 后的可读规范化路径
    pub cache_root: String,                                // <project_root>/Library/Cache
    pub health_state: CacheHealthState,                    // Empty | Healthy | PartialOrDirty | QuarantineResidue | ScanIoError | ReparsePointBlocked
    pub badge_state: CacheBadgeState,                      // ReadyNonEmpty | EmptyZero | LockedInUse | QuarantinePending | BlockedError
    pub lock_state: CacheLockState,                        // Unlocked | ActiveShared | ActiveExclusive
    pub active_holders: Vec<ActiveSessionRecord>,          // 存活持有者列表
    pub can_rollback: bool,                                // 形态 4A-1 时为 true
    pub reclaimable_total_bytes: u64,                      // cache_root_bytes + quarantine_bytes
    pub reclaimable_file_count: u64,
    pub cache_root_bytes: u64,
    pub cache_file_count: u64,
    pub cache_dir_count: u64,
    pub subcategories: Vec<CacheSubcategorySummary>,       // [CookedAssets, SpriteAtlases, EditorFastCache, OtherCacheEntries]
    pub quarantine_bytes: u64,
    pub quarantine_file_count: u64,
    pub quarantine_entries: Vec<QuarantineResidueEntry>,
    pub protected_editor_layouts_bytes: u64,               // 只读统计，不计入 reclaimable_total_bytes
    pub protected_editor_layouts_files: u64,
    pub unmanaged_library: UnmanagedLibrarySummary,        // 只读统计，不计入 reclaimable_total_bytes
    pub last_modified_unix_ms: Option<u64>,
    pub reparse_violations: Vec<ReparsePointViolation>,
    pub io_errors: Vec<CacheIoErrorEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CacheCleanReport {
    pub schema_version: u32,
    pub project_root: String,
    pub outcome: CleanOutcome,                             // Cleaned | AlreadyEmpty
    pub removed_bytes: u64,
    pub removed_files: u64,
    pub duration_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CacheRebuildReport {
    pub schema_version: u32,
    pub project_root: String,
    pub engine: EngineInfo,
    pub removed_bytes: u64,
    pub removed_files: u64,
    pub cache_root_bytes: u64,
    pub cache_file_count: u64,
    pub subcategories: Vec<CacheSubcategorySummary>,
    pub textures_cooked: usize,
    pub meshes_cooked: usize,
    pub sprite_atlases_cooked: usize,
    pub duration_ms: u64,
    pub log_dir: String,                                   // <state_dir>/cache-ops/<tx_id>
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CacheRecoverReport {
    pub schema_version: u32,
    pub project_root: String,
    pub action: RecoverAction,                             // Rollback | Purge
    pub processed_dirs: Vec<String>,
    pub affected_bytes: u64,
    pub cache_root_bytes: u64,
    pub cache_file_count: u64,
}
```

- `launch_runner::Failure` 新增可选字段 `#[serde(skip_serializing_if = "Option::is_none", default)] pub lock_conflict: Option<CacheLockConflict>`，保持既有 `H1`–`H10` 错误输出 100% 向后兼容。

#### 2.3.3 CLI 退出码与错误码完整映射表

| 退出码 | 类别 | 覆盖情况与 `Failure.error.code` | 磁盘副作用保证 |
| :---: | :--- | :--- | :--- |
| **`0`** | 成功 | `cache-inspect` 完成只读诊断（含工程被锁、含残留或含内部重解析点告警）；`cache-clean` 返回 `Cleaned` 或 `AlreadyEmpty`；`cache-rebuild` 与 `cache-recover` 正常收敛 | 源资产、`.meta`、`EditorLayouts` 与 `last_opened_at` 零改动 |
| **`2`** | 参数错误 | `InvalidArgument`（缺路径、未知或重复标志、`--action` 非 `rollback\|purge`、`--timeout-ms` 越界） | 0 磁盘写操作 |
| **`3`** | 工程／安全／前置状态阻断 | `ProjectMissing`、`ProjectUnreadable`、`ManifestMissing`、`InvalidManifest`、`UnsupportedProjectSchema`、`ReparsePointBlocked`、`InvalidCacheRootKind`、`ReadOnlyBlocked`、`QuarantinePending`、`QuarantineNotFound`、`RollbackConflict` | 0 缓存文件删除或覆盖 |
| **`4`** | 引擎安装不匹配 | `EngineUnavailable`、`EngineIdentityMismatch`、`VersionMismatch`、`SelectEngine`（仅 `cache-rebuild` 前置核验阶段触发） | 0 缓存文件改动（严格先于加锁与隔离） |
| **`5`** | 占用冲突或重建执行失败 | `CacheInUse`（活动锁 `ActiveLockHeld` 或底层句柄 `OsHandleSharingViolation`）、`CacheMaintenanceInProgress`、`RebuildFailedRestored`（已自动无损恢复原温缓存）、`RebuildFailedEmpty`、`RebuildRollbackFailed`、`CacheLogFailed`、`CacheIoFailed` | 锁冲突与自动回滚分支下原 `Library/Cache` 100% 完好 |

---

## 3. 两阶段原子隔离、重建编排、只读／重解析阻断与中断自愈状态表

### 3.1 预写事务日志（`.hub-cache-journal.ron`）契约

`CacheJournal` 固定落盘于 `<project_root>/Library/.hub-cache-journal.ron`，每次状态跃迁均调用 `me_project::atomic_ron`（同目录临时文件写入 -> `File::sync_all()` -> 原子替换）更新，杜绝断电产生半截日志：

```rust
pub const CACHE_JOURNAL_SCHEMA_VERSION: u32 = 1;
pub const CACHE_JOURNAL_FILE: &str = ".hub-cache-journal.ron";
pub const QUARANTINE_PREFIX: &str = ".hub-cache-quarantine-";
pub const CACHE_OPS_DIR: &str = "cache-ops";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CacheTxMode {
    Clean,
    Rebuild,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CacheTxStage {
    PreparingQuarantine,  // 已持排他锁并通过预检，准备执行同卷整目录 rename_exclusive
    Quarantined,          // Library/Cache 已原子迁入 quarantine_dir（原为空时 quarantine_dir == None）
    Rebuilding,           // 仅 Rebuild：受控子进程 me-cli cook <root> --clean 运行中
    CommittingPurge,      // 准备物理删除隔离目录（Clean 直入，或 Rebuild 校验通过后进入）
    RollingBack,          // 仅 Rebuild：子进程失败/超时/取消或新缓存校验失败，正在清理半成品并迁回原温缓存
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CacheJournal {
    pub schema_version: u32,
    pub tx_id: String,                   // 32 位小写十六进制唯一 ID
    pub mode: CacheTxMode,
    pub quarantine_dir: Option<String>,  // 如 Some("Library/.hub-cache-quarantine-<tx_id>")
    pub clear_readonly: bool,            // 是否授权在阶段 3A 解除隔离区内部文件只读位
    pub started_at: u64,                 // Unix 毫秒时间戳
    pub stage: CacheTxStage,
    pub op_log_dir: Option<String>,      // 如 Some("C:\\...\\cache-ops\\<tx_id>")
}
```

---

### 3.2 四阶段崩溃一致事务编排算法

```mermaid
stateDiagram-v2
    [*] --> Stage0Precheck: 发起 Clean / Rebuild
    Stage0Precheck --> AbortedIntact: 清单错误 (Exit 3) / 引擎不匹配 (Exit 4)\n重解析点越界 (Exit 3) / 排他锁被占 (Exit 5)\n可回滚残留待决 (Exit 3) / 只读未授权 (Exit 3)
    Stage0Precheck --> AlreadyEmpty: Clean 且无 Library/Cache 与孤儿残留 (Exit 0)
    Stage0Precheck --> Stage1Quarantine: 预检通过并持有 ExclusiveProjectLock

    Stage1Quarantine --> AbortedIntact: rename_exclusive 遇 os error 32/33/5\n删 Preparing 日志 -> CacheInUse (Exit 5, 零半删)
    Stage1Quarantine --> Stage3Commit: Clean 模式 (Quarantined -> CommittingPurge)
    Stage1Quarantine --> Stage2Rebuild: Rebuild 模式 (Quarantined -> Rebuilding)

    Stage2Rebuild --> Stage3Verify: me-cli cook <root> --clean 退出 0
    Stage2Rebuild --> Stage3Rollback: 启动失败 / 非零退出 / 超时 / 用户 Cancel\n(child.kill() + 同步 child.wait() 排空句柄)

    Stage3Verify --> Stage3Commit: CookCache + SpriteAtlasCatalog 完整性核验通过
    Stage3Verify --> Stage3Rollback: 残缺头 / .tmp 残留 / 图集目录不一致

    Stage3Commit --> DoneSuccess: 删除 .hub-cache-quarantine-* 与日志\n释放排他锁 -> Healthy / Empty (Exit 0)
    Stage3Rollback --> DoneRestored: 删半成品新缓存 + rename_exclusive 迁回原温缓存\n删日志 -> RebuildFailedRestored (Exit 5)
```

1. **阶段 0：零副作用前置预检（严格 7 步顺序）**：
   - **步骤 1（`Project::open` 豁免场景与脚本检查）**：仅验证 `meproject.ron` 合法性；明确**不调用 `project.scene` 且不阻断于 `script_warning`**，使缺失默认场景、平铺旧工程及旧 `.mscene` 3D 工程均可正常检视、清理与重烘焙缓存。
   - **步骤 2（`Rebuild` 前置 `me-cli` 核验）**：调用 `install::select(store, &project, explicit_engine, Role::Cli)` 校验平台、`me-engine.ron` 与版本匹配，并预创建 `<state_dir>/cache-ops/<tx_id>/{stdout,stderr}.log`；不通过直接退出 `4`（或 `5`），现有温缓存零改动。
   - **步骤 3（重解析点二次复检）**：非跟随扫描 `Library`、`Library/Cache` 与 `.hub-cache-quarantine-*`；命中重解析或越界立即报 `ReparsePointBlocked`（Exit `3`）。
   - **步骤 4（纯空工程零落盘快路径）**：`Clean` 模式下若 `<root>/Library` 不存在，直接返回 `AlreadyEmpty`（Exit `0`），不创建 `Library/`。
   - **步骤 5（获取 `ExclusiveProjectLock`）**：非阻塞 `try_lock()` 失败立即返回 `CacheInUse`（Exit `5`）。
   - **步骤 6（未决隔离拦截）**：若存在 `.hub-cache-quarantine-*` 且主 `Library/Cache` 为空，返回 `QuarantinePending`（Exit `3`）引导执行 `cache-recover`；若仅存孤儿日志则静默清除；若主缓存非空且含孤儿隔离区（形态 4B），将孤儿并入本次阶段 3A 一并回收。
   - **步骤 7（只读属性递归预扫）**：仅非跟随扫描 `Library/Cache/**` 与待并入的孤儿隔离区（**严格排除 `assets/**`、平铺源目录、`*.meta` 与 `EditorLayouts/**`**）。当 `clear_readonly == false` 且发现只读条目时，释放锁并返回 `ReadOnlyBlocked`（Exit `3`）；当 `clear_readonly == true` 时，将内部文件只读位解除**延迟至阶段 3A 提交删除前执行**，确保阶段 2 失败回滚时原温缓存只读位 100% 保持不变。
2. **阶段 1：同卷原子重命名隔离（`Quarantine`）**：
   - 写入 `PreparingQuarantine` 日志后调用 `me_project::publish::rename_exclusive(&verbatim_cache, &verbatim_quarantine)`；
   - 若遭遇 Windows 共享或 `Mmap` 句柄冲突（`os error 32 / 33 / 5`），删除 `PreparingQuarantine` 日志并释放锁，返回 `CacheInUse`（`OsHandleSharingViolation`，Exit `5`），原缓存零文件丢失；
   - 成功后原子更新日志为 `Quarantined`。
3. **阶段 2：子进程重烘焙与 `MENGINE_HUB_LOCK_TX` 锁委派**：
   - Hub 全程持有不可继承的 `ExclusiveProjectLock`，向子进程注入 `MENGINE_HUB_LOCK_TX="<tx_id>:<hub_pid>"`，设置 `CREATE_NO_WINDOW`，在超长路径（`>= 248` `WCHAR`）下将子进程 `current_dir` 回退至 `install.root` 并以显式参数传入工程根。
   - **修正 `me-cli cook --clean` 错误传播**：`crates/me-cli/src/cook.rs` 在 `clean_cache == true` 时遇到任何贴图、Sprite、瓦片、图集或 glTF 读取／烘焙错误，必须汇总输出至 `stderr` 并以非零退出码终止，禁止静默返回 `0`。
   - **超时与取消排空**：默认超时 `300 s`（支持 `--timeout-ms 1..=3600000`）；超时或用户取消时先 `child.kill()` 再**同步阻塞 `child.wait()`** 确保子进程线程池全部文件句柄与 `Mmap` 释放完毕，再转入阶段 3B 回滚。
4. **阶段 3A / 3B：双重完整性核验提交或无损自动回滚**：
   - **分支 3A（提交）**：`Rebuild` 子进程退出 `0` 后调用 `verify_rebuilt_cache` 核验：（a）无重解析违规且全部子类 `dirty_file_count == 0`、`.mcook >= 44 B` 且魔数为 `MECOOK02`；（b）存在可烘焙源贴图／网格时 `CookedAssets.valid_entry_count > 0`；（c）`SpriteAtlasCatalog` 代数数与源 `.spriteatlas.ron` 数量精确相等且全部 `page-*.mcook` 齐全（`0` 图集工程确认无历史图集残留）。核验通过后更新日志为 `CommittingPurge`，递归删除隔离目录与日志，释放锁退出 `0`。
   - **分支 3B（自动回滚）**：子进程非零退出、超时、取消或阶段 3A 核验未过时，更新日志为 `RollingBack`，清除半成品新 `Library/Cache`，调用 `rename_exclusive` 将隔离目录原子迁回 `<root>/Library/Cache`，删除日志并返回 `RebuildFailedRestored`（原为空缓存时返回 `RebuildFailedEmpty`），CLI 退出码 `5` 且附带 `cache-ops/<tx_id>/stderr.log` 路径。

---

### 3.3 阶段 4：断电与进程强杀重启自愈状态表

当 `.project-active.lock` 为 `Unlocked`（任何崩溃进程句柄已由 OS 内核自动回收）时，按磁盘现场确定性归入四种恢复形态：

| 中断形态 | 磁盘观测条件（锁均为 `Unlocked`） | 诊断状态与 `can_rollback` | 确定性恢复转换动作 |
| :--- | :--- | :--- | :--- |
| **形态 4-0**<br/>(`StaleJournalOnly`) | 存在 `.hub-cache-journal.ron`，但 `0` 个 `.hub-cache-quarantine-*` 目录 | 按当前 `Library/Cache` 正常报告，`can_rollback = false` | 只读 `inspect` 零写盘；下次任意写操作持排他锁后自动静默清理孤儿日志 |
| **形态 4A-1**<br/>(`MissingCacheCanRollback`) | 主 `Library/Cache` 不存在或 `0` 文件，存在唯一可定位隔离目录且 `stage != CommittingPurge` | `health_state = QuarantineResidue`，`badge_state = QuarantinePending`，**`can_rollback = true`**；直接调 `clean`/`rebuild` 报 `QuarantinePending` (Exit `3`) | • `cache-recover --action rollback`（UI `Restore Cache`）：原子迁回恢复 `Healthy` (Exit `0`)<br/>• `cache-recover --action purge`（UI `Purge Residue`）：销毁隔离区收敛至 `Empty` (Exit `0`) |
| **形态 4A-2**<br/>(`MissingCachePurgeOnly`) | 主 `Library/Cache` 不存在或 `0` 文件，但日志 `stage == CommittingPurge`（已半删）或存在多目录歧义 | `health_state = QuarantineResidue`，`badge_state = QuarantinePending`，**`can_rollback = false`** | • `rollback` 报 `RollbackConflict` (Exit `3`) 防半残缓存迁回<br/>• `cache-recover --action purge`：续清删尽残余目录收敛至 `Empty` (Exit `0`) |
| **形态 4B**<br/>(`LiveCacheWithOrphanQuarantine`) | 主 `Library/Cache` 非空（`cache_file_count > 0`），同时存在 `>= 1` 个孤儿 `.hub-cache-quarantine-*` | `health_state = QuarantineResidue`（计入可回收总额），**`can_rollback = false`** | • `rollback` 报 `RollbackConflict` (Exit `3`) 保护活跃新缓存<br/>• `cache-recover --action purge` 仅删孤儿保留主缓存，或直接执行 `Clean` / `Rebuild` 一并回收 (Exit `0`) |

---

### 3.4 全分支状态转换真值总表（`B-01 ~ B-12`）

| 编号 | 场景 | 触发条件 | 磁盘后态硬不变量 | 返回码 · CLI 退出码 · UI 徽标 | 恢复路径 |
| :--- | :--- | :--- | :--- | :--- | :--- |
| `B-01` | 空缓存幂等清理 | 无 `Library` 或 `0` 缓存文件执行 `Clean` | **零字节创建或修改**（`Empty` 模板保持精确 3 文件） | `AlreadyEmpty` · **Exit `0`** · `EmptyZero` | 可随时执行 `Rebuild` 预烘焙 |
| `B-02` | 正常隔离清理 | 温缓存 + `EditorLayouts/custom.ron` 执行 `Clean` | `Library/Cache` 归零，无隔离／日志残留；源资产与 `custom.ron` 100% 不变 | `Cleaned` · **Exit `0`** · `EmptyZero` | 启动 Editor/Player 懒生成或 `Rebuild` |
| `B-03` | 正常完整重烘焙 | 含旧图集代数与匹配 `me-cli` 执行 `Rebuild` | 旧代数净空，新 `MECOOK02` 与 `catalog.ron` 核验通过，`cache-ops` 日志落盘 | `CacheRebuildReport` · **Exit `0`** · `ReadyNonEmpty` | 直接命中全新温缓存 |
| `B-04` | 跨进程活动锁占用 | Editor / Player / CLI 持共享或排他锁时写缓存 | **`Library/Cache` 0 重命名、0 删除** | `CacheInUse (ActiveLockHeld)` · **Exit `5`** · `LockedInUse` | 关闭占用进程后点 `Retry` |
| `B-05` | 底层句柄 / `Mmap` 冲突 | 外部进程无 `FILE_SHARE_DELETE` 打开 `.mcook` | `rename_exclusive` 删除 `0` 文件前原子失败，兄弟 `.mcook` 100% 完好 | `CacheInUse (OsHandleSharingViolation)` · **Exit `5`** · `LockedInUse` | 关闭外部查看器／杀软后重试 |
| `B-06a` | 缓存只读默认阻断 | `Library/Cache/**` 含只读项且未传 `--clear-readonly` | 0 重命名、0 删除、原只读位保持不变 | `ReadOnlyBlocked` · **Exit `3`** · `BlockedError` | 确认弹窗或附加 `--clear-readonly` |
| `B-06b` | 授权解除缓存只读 | 同 `B-06a` 显式传 `--clear-readonly` | 阶段 3A 仅解除隔离区只读位后删净（若回滚则原只读位保留）；源资产只读位不变 | `Cleaned` / `CacheRebuildReport` · **Exit `0`** | 收敛至 `Empty` / `Healthy` |
| `B-07` | 重解析点／越界阻断 | `Library` 或 `Library/Cache/**` 含 Symlink / Junction | **绝不下潜外部目录**，外部诱饵文件与工程文件 100% 完好 | `ReparsePointBlocked` · `inspect` **Exit `0`** / 写命令 **Exit `3`** · `BlockedError` | 移除异常链接后刷新 |
| `B-08` | 引擎版本不匹配阻断重建 | `meproject.ron` 版本不匹配或缺失 `me-cli` 时调 `Rebuild` | 阶段 0 早于加锁拦截，现有温缓存 100% 保留（注：`Clean` 不受版本限制仍可用） | `VersionMismatch` / `EngineUnavailable` · **Exit `4`** | 绑定匹配引擎安装后重试 |
| `B-09` | `cook` 失败无损回滚 | 源贴图损坏致 `me-cli cook --clean` 非零退出 | 半成品清除，原温缓存原子迁回 `Library/Cache`（SHA-256 100% 相等），日志留存 | `RebuildFailedRestored` · **Exit `5`** · `ReadyNonEmpty` + 告警横幅 | 查看 `stderr.log` 修复坏资产后重跑 |
| `B-10` | 用户取消或超时回滚 | `Rebuild` 期间点击 `Cancel` 或超 `--timeout-ms` | `kill + wait` 排空子进程句柄，清除半成品，原温缓存 100% 恢复 | `RebuildFailedRestored` · **Exit `5`** | 原温缓存立即可用 |
| `B-11` | 崩溃／断电残留自愈 | 强杀或断电遗留 `.hub-cache-quarantine-*` 与日志 | 按 3.3 节形态 4A-1 / 4A-2 / 4B 精确执行 `rollback` 或 `purge` | `cache-recover` **Exit `0`**（非法回滚报 `RollbackConflict` **Exit `3`**） | 收敛至 `Healthy` 或 `Empty` |
| `B-12` | 只读源资产旧工程兼容 | 平铺旧工程或只读 `.mscene` 3D 工程（含缺失启动场景） | 豁免场景检查，只读预扫排除源目录，仅读写 `<root>/Library/Cache` | 全部正常完成 · **Exit `0`** | 源目录与只读位 100% 零篡改 |

---

## 4. 临时工程验收夹具矩阵、源资产零篡改校验与后台验证规程

### 4.1 零污染隔离与自清理五项硬约束

1. **动态隔离目录**：全部夹具工程、诱饵保险库、离屏抓图与回执限定创建于 `tmp/docs-artifacts/testing-batches/hub-project-cache/<run_uuid>/`，严禁写入 `docs/`、`assets/` 或 `crates/`。
2. **宿主 `~/.mengine` 零触碰**：所有 `me-hub` 命令强制显式传入 `--state-dir "$run/hub-state"`；测试前后对 `$env:USERPROFILE\.mengine` 采集快照断言零创建、零修改。
3. **全程无窗口静默执行**：Editor 使用 `--nographics`，Player 使用 `--headless`，Hub UI 走 `--verify-hub-cache-ui <out>`，后台锁持有进程使用 `-WindowStyle Hidden`，零桌面弹窗抢占。
4. **硬链接最小引擎包**：从 `target/release` 对 `me-hub.exe`、`me-cli.exe`、`me-editor.exe`、`me-player.exe` 建立同卷硬链接组装 `$run/engine-pack`，严禁拷贝 `.pdb` 符号或 `target/` 目录。
5. **结束时强制自清理**：脚本在 `finally` 块终止全部后台子进程，使用支持 `\\?\` 超长路径且安全剥离重解析点的清理器删除全部二进制硬链接、烘焙缓存、超长目录树与 PNG 原图，仅保留 `< 64 KB` 的 `receipt.ron` 与 `hub-cache-verify.log`。

---

### 4.2 八大验收夹具矩阵（`HC-01 ~ HC-08`）

| 编号 | 验收场景 | 动态夹具构造要点 | 执行命令与预期退出码 | 关键定量断言 |
| :--- | :--- | :--- | :--- | :--- |
| **`HC-01`** | 标准 2D 四子类统计与干净清理 | 2D 模板 + `HudVerify.spriteatlas.ron` 烘焙 + 注入 `fast_v4` (`224 B`) + `other` (`40 B`) + `EditorLayouts/custom.ron` (`120 B`) + `third_party/dcc_note.ron` (`48 B`) | `cache-inspect` (`0`) -> `cache-clean` (`0`) -> 二次 `cache-clean` (`0`, `AlreadyEmpty`) | 四子类字节与磁盘完全相等且总和等于 `cache_root_bytes`；清理后缓存 `0 B`，`custom.ron` (`120 B`) 与 `dcc_note.ron` (`48 B`) 逐字节完好 |
| **`HC-02`** | 中文 + 空格 + 超长路径（`>= 275` UTF-16 单元）重建与运行 | 两级中文含空格括号深目录使图集页 `.mcook` 总长 `>= 360` UTF-16 代码单元（突破 `MAX_PATH = 260`） | 连续 2 次 `cache-rebuild` (`0`) -> `project open --target player --headless` (`0`) | 覆盖超长路径下隔离、重烘焙与清理全链路；RON 输出零 `\\?\` 泄露；Player 产出合法 `1280×720` `capture.png` |
| **`HC-03`** | 平铺旧工程与只读 `.mscene` 无 `Library` 工程 | ① 无 `assets/` 平铺 2D 工程（`<root>/scenes` + `Textures`）；② 含只读 `LegacyRoom.mscene` 且无 `Library/` 的旧 3D 工程 | 首次 `cache-inspect` (`0`, `Empty`) -> `cache-rebuild` (`0`) -> `cache-clean` (`0`) | 首次 `inspect` 不创建 `Library/`；`rebuild` 不创建 `assets/`；平铺根 `scenes/`、`Textures/` 及只读位 100% 零改动 |
| **`HC-04`** | 双防线进程占用拦截与强杀重试 | ① 后台 `LockFileEx` 持 `.project-active.lock` + `.active-sessions` 共享锁；② 后台无 `FileShare.Delete` 打开单个 `.mcook` | 占用期 `cache-clean` & `cache-rebuild` 退出 **`5`** (`CacheInUse`)；强杀/释放后重试退出 **`0`** | 占用拦截零半删（兄弟 `.mcook` SHA-256 100% 未变）；强杀持锁进程保留孤儿侧写后重试立即成功且孤儿被清扫 |
| **`HC-05`** | 只读阻断／授权与 Junction 越界诱饵保护 | ① 缓存单文件设 `ReadOnly`；② 将 `Library/Cache` 及子目录 `sprite-atlas` 设为指向外部 `$decoyVault` 的 NTFS Junction (`mklink /J`) | ① 默认写命令退出 **`3`** (`ReadOnlyBlocked`)，加 `--clear-readonly` 退出 **`0`**；② `inspect` 退出 `0`、写命令退出 **`3`** (`ReparsePointBlocked`) | 外部诱饵目录内 `decoy-secret.txt` 与伪装 `MECOOK02` 文件 **100% 存活且 SHA-256 恒等** |
| **`HC-06`** | 坏贴图自动回滚与崩溃日志 `rollback`/`purge` | ① 温缓存工程注入 `10 B` 损坏 PNG；② 构造仅存 `.hub-cache-quarantine-*` + `.hub-cache-journal.ron` 崩溃现场 | ① `cache-rebuild` 退出 **`5`** (`RebuildFailedRestored`)；② `cache-clean` 拦退出 **`3`**，`cache-recover --action rollback\|purge` 退出 **`0`** | ① 隔离的原温缓存 100% 逐字节原位恢复；② `rollback` 完整还原温缓存，`purge` 清空残留且保留 `EditorLayouts` |
| **`HC-07`** | 源资产与 `.meta` SHA-256 横切守卫 | 在 `HC-01 ~ HC-06` 全部命令前后执行全树补集枚举（仅排除 `Library` 下 5 类受管缓存与锁控制项） | `Assert-ManifestEqual` + `hub_projects.ron` 比对 | 受保护文件数量、相对路径、字节长度、只读位、SHA-256、全部 `.meta` `guid` 及 `last_opened_at` **100% 恒等** |
| **`HC-08`** | 离屏 UI 面板与窄窗走查 | 覆盖 5 种徽标态 × (`1280×800`, `680×560`, `150% DPI`) | `me-hub --state-dir <tmp> --verify-hub-cache-ui <out>` (`0`) | 行菜单 `Manage Cache` 滚动聚焦、禁用门控、确认条 `Esc`、重试卡与恢复卡几何点击全可达，UI 文本树零 `\\?\` 泄露 |

---

### 4.3 后台自动化验证与强制自清理脚本（`scripts/verify-hub-project-cache.ps1`）

```powershell
#Requires -Version 7.0
[CmdletBinding()]
param(
    [string]$BinDir = $(if ($env:MENGINE_BIN_DIR) { $env:MENGINE_BIN_DIR } else { 'target/release' }),
    [switch]$KeepArtifactsOnFailure
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

if (-not ('MeHubCacheVerify.Win32Lock' -as [type])) {
    Add-Type -TypeDefinition @"
using System;
using System.IO;
using System.Runtime.InteropServices;
using System.Threading;
using Microsoft.Win32.SafeHandles;

namespace MeHubCacheVerify {
    public static class Win32Lock {
        [DllImport("kernel32.dll", SetLastError = true)]
        private static extern bool LockFileEx(
            SafeFileHandle hFile, uint dwFlags, uint dwReserved,
            uint nNumberOfBytesToLockLow, uint nNumberOfBytesToLockHigh,
            ref NativeOverlapped lpOverlapped);

        public static FileStream AcquireSharedLock(string verbatimPath) {
            var fs = new FileStream(verbatimPath, FileMode.OpenOrCreate, FileAccess.ReadWrite,
                FileShare.ReadWrite | FileShare.Delete);
            var ov = new NativeOverlapped();
            if (!LockFileEx(fs.SafeFileHandle, 0u, 0u, uint.MaxValue, uint.MaxValue, ref ov)) {
                int err = Marshal.GetLastWin32Error();
                fs.Dispose();
                throw new IOException("LockFileEx shared lock failed with Win32 error " + err);
            }
            return fs;
        }
    }
}
"@
}

function ConvertTo-VerbatimPath {
    param([Parameter(Mandatory)][string]$Path)
    if ($Path.StartsWith('\\?\')) { return $Path }
    $abs = [System.IO.Path]::GetFullPath($Path)
    if ($abs.StartsWith('\\')) { return '\\?\UNC\' + $abs.Substring(2) }
    return '\\?\' + $abs
}

function Remove-JunctionSafely {
    param([Parameter(Mandatory)][string]$Path)
    $vPath = ConvertTo-VerbatimPath $Path
    if (-not [System.IO.Directory]::Exists($vPath)) { return }
    $attr = [System.IO.File]::GetAttributes($vPath)
    if (($attr -band [System.IO.FileAttributes]::ReparsePoint) -eq 0) {
        throw "Refusing to treat normal directory as Junction: $Path"
    }
    [System.IO.Directory]::Delete($vPath, $false)
}

function Remove-TreeWithLongPaths {
    param([Parameter(Mandatory)][string]$RootPath)
    $vRoot = ConvertTo-VerbatimPath $RootPath
    if (-not [System.IO.Directory]::Exists($vRoot) -and -not [System.IO.File]::Exists($vRoot)) { return }
    if ([System.IO.File]::Exists($vRoot)) {
        [System.IO.File]::SetAttributes($vRoot, [System.IO.FileAttributes]::Normal)
        [System.IO.File]::Delete($vRoot)
        return
    }
    $stack = [System.Collections.Generic.Stack[string]]::new()
    $postOrder = [System.Collections.Generic.Stack[string]]::new()
    $stack.Push($vRoot)
    while ($stack.Count -gt 0) {
        $curr = $stack.Pop()
        $attr = [System.IO.File]::GetAttributes($curr)
        if (($attr -band [System.IO.FileAttributes]::ReparsePoint) -ne 0) {
            [System.IO.Directory]::Delete($curr, $false)
            continue
        }
        $postOrder.Push($curr)
        foreach ($f in [System.IO.Directory]::EnumerateFiles($curr)) {
            $fAttr = [System.IO.File]::GetAttributes($f)
            if (($fAttr -band [System.IO.FileAttributes]::ReadOnly) -ne 0) {
                [System.IO.File]::SetAttributes($f, ($fAttr -bxor [System.IO.FileAttributes]::ReadOnly))
            }
            [System.IO.File]::Delete($f)
        }
        foreach ($d in [System.IO.Directory]::EnumerateDirectories($curr)) {
            $stack.Push($d)
        }
    }
    while ($postOrder.Count -gt 0) {
        [System.IO.Directory]::Delete($postOrder.Pop(), $false)
    }
}

function Get-FileSha256Verbatim {
    param([Parameter(Mandatory)][string]$Path)
    $vPath = ConvertTo-VerbatimPath $Path
    $sha = [System.Security.Cryptography.SHA256]::Create()
    try {
        $stream = [System.IO.File]::Open($vPath, [System.IO.FileMode]::Open, [System.IO.FileAccess]::Read,
            [System.IO.FileShare]::ReadWrite -bor [System.IO.FileShare]::Delete)
        try {
            return [System.BitConverter]::ToString($sha.ComputeHash($stream)).Replace('-', '')
        } finally {
            $stream.Dispose()
        }
    } finally {
        $sha.Dispose()
    }
}

function Get-DirectoryBytesVerbatim {
    param([Parameter(Mandatory)][string]$DirPath)
    $vDir = ConvertTo-VerbatimPath $DirPath
    if (-not [System.IO.Directory]::Exists($vDir)) { return [pscustomobject]@{ Bytes = 0L; Files = 0L } }
    [long]$totalBytes = 0
    [long]$totalFiles = 0
    $dirs = [System.Collections.Generic.Stack[string]]::new()
    $dirs.Push($vDir)
    while ($dirs.Count -gt 0) {
        $curr = $dirs.Pop()
        $attr = [System.IO.File]::GetAttributes($curr)
        if (($attr -band [System.IO.FileAttributes]::ReparsePoint) -ne 0) { continue }
        foreach ($f in [System.IO.Directory]::EnumerateFiles($curr)) {
            $fInfo = [System.IO.FileInfo]::new($f)
            if (($fInfo.Attributes -band [System.IO.FileAttributes]::ReparsePoint) -eq 0) {
                $totalBytes += $fInfo.Length
                $totalFiles += 1
            }
        }
        foreach ($d in [System.IO.Directory]::EnumerateDirectories($curr)) {
            $dirs.Push($d)
        }
    }
    return [pscustomobject]@{ Bytes = $totalBytes; Files = $totalFiles }
}

function Get-ProtectedManifest {
    param([Parameter(Mandatory)][string]$ProjectRoot, [switch]$IncludeAllFiles)
    $vRoot = ConvertTo-VerbatimPath $ProjectRoot
    if (-not [System.IO.Directory]::Exists($vRoot)) { return @() }
    $prefixLen = $vRoot.TrimEnd('\').Length + 1
    $records = [System.Collections.Generic.List[object]]::new()
    $dirs = [System.Collections.Generic.Stack[string]]::new()
    $dirs.Push($vRoot.TrimEnd('\'))

    while ($dirs.Count -gt 0) {
        $curr = $dirs.Pop()
        foreach ($f in [System.IO.Directory]::EnumerateFiles($curr)) {
            $rel = $f.Substring($prefixLen).Replace('\', '/')
            if (-not $IncludeAllFiles) {
                if ($rel -eq 'Library/.hub-cache-journal.ron' -or
                    $rel -eq 'Library/.project-active.lock' -or
                    $rel.StartsWith('Library/Cache/') -or
                    $rel.StartsWith('Library/.hub-cache-quarantine-') -or
                    $rel.StartsWith('Library/.active-sessions/')) {
                    continue
                }
            }
            $info = [System.IO.FileInfo]::new($f)
            $isRo = ($info.Attributes -band [System.IO.FileAttributes]::ReadOnly) -ne 0
            $hash = Get-FileSha256Verbatim -Path $f
            $metaGuid = ''
            if ($rel.EndsWith('.meta', [System.StringComparison]::OrdinalIgnoreCase)) {
                $text = [System.IO.File]::ReadAllText($f, [System.Text.Encoding]::UTF8)
                if ($text -match 'guid:\s*"([^"]+)"') { $metaGuid = $Matches[1] }
            }
            $records.Add([pscustomobject]@{
                RelPath    = $rel
                ByteLength = [int64]$info.Length
                IsReadOnly = [bool]$isRo
                Sha256     = $hash
                MetaGuid   = $metaGuid
            })
        }
        foreach ($d in [System.IO.Directory]::EnumerateDirectories($curr)) {
            $dAttr = [System.IO.File]::GetAttributes($d)
            if (($dAttr -band [System.IO.FileAttributes]::ReparsePoint) -ne 0) { continue }
            $relDir = $d.Substring($prefixLen).Replace('\', '/')
            if (-not $IncludeAllFiles) {
                if ($relDir -eq 'Library/Cache' -or
                    $relDir -eq 'Library/.active-sessions' -or
                    $relDir.StartsWith('Library/.hub-cache-quarantine-')) {
                    continue
                }
            }
            $dirs.Push($d)
        }
    }
    return @($records | Sort-Object -Property RelPath -CaseSensitive)
}

function Assert-ManifestEqual {
    param(
        [Parameter(Mandatory)][AllowEmptyCollection()][object[]]$Before,
        [Parameter(Mandatory)][AllowEmptyCollection()][object[]]$After,
        [Parameter(Mandatory)][string]$ContextLabel
    )
    if ($Before.Count -ne $After.Count) {
        $bPaths = $Before | ForEach-Object { $_.RelPath }
        $aPaths = $After  | ForEach-Object { $_.RelPath }
        $diff = Compare-Object -ReferenceObject $bPaths -DifferenceObject $aPaths | Out-String
        throw "[HC-07 FAIL][$ContextLabel] File count changed ($($Before.Count) -> $($After.Count)):`n$diff"
    }
    for ($i = 0; $i -lt $Before.Count; $i++) {
        $b = $Before[$i]
        $a = $After[$i]
        if ($b.RelPath -cne $a.RelPath -or
            $b.ByteLength -ne $a.ByteLength -or
            $b.IsReadOnly -ne $a.IsReadOnly -or
            $b.Sha256 -ne $a.Sha256 -or
            $b.MetaGuid -cne $a.MetaGuid) {
            throw "[HC-07 FAIL][$ContextLabel] Mutation at '$($b.RelPath)'"
        }
    }
}

function Test-PngHeaderDimensions {
    param([Parameter(Mandatory)][string]$PngPath, [int]$ExpectedWidth = 1280, [int]$ExpectedHeight = 720)
    $bytes = [System.IO.File]::ReadAllBytes((ConvertTo-VerbatimPath $PngPath))
    if ($bytes.Length -lt 1024) { throw "PNG capture too small ($($bytes.Length) B): $PngPath" }
    $sig = @(0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A)
    for ($i = 0; $i -lt 8; $i++) {
        if ($bytes[$i] -ne $sig[$i]) { throw "Invalid PNG signature at byte $i in $PngPath" }
    }
    $w = ([int]$bytes[16] -shl 24) -bor ([int]$bytes[17] -shl 16) -bor ([int]$bytes[18] -shl 8) -bor [int]$bytes[19]
    $h = ([int]$bytes[20] -shl 24) -bor ([int]$bytes[21] -shl 16) -bor ([int]$bytes[22] -shl 8) -bor [int]$bytes[23]
    if ($w -ne $ExpectedWidth -or $h -ne $ExpectedHeight) {
        throw "Unexpected PNG dimensions ${w}x${h} (expected ${ExpectedWidth}x${ExpectedHeight})"
    }
}

function Write-DeterministicHeaderFile {
    param([Parameter(Mandatory)][string]$Path, [Parameter(Mandatory)][string]$AsciiMagic, [Parameter(Mandatory)][int]$TotalBytes)
    $vPath = ConvertTo-VerbatimPath $Path
    $parent = [System.IO.Path]::GetDirectoryName($vPath)
    if (-not [System.IO.Directory]::Exists($parent)) { [void][System.IO.Directory]::CreateDirectory($parent) }
    $buf = New-Object byte[] $TotalBytes
    $magicBytes = [System.Text.Encoding]::ASCII.GetBytes($AsciiMagic)
    [System.Array]::Copy($magicBytes, 0, $buf, 0, $magicBytes.Length)
    for ($i = $magicBytes.Length; $i -lt $TotalBytes; $i++) { $buf[$i] = [byte](($i * 31 + 7) -band 0xFF) }
    [System.IO.File]::WriteAllBytes($vPath, $buf)
}

function Add-TestSpriteAtlasAsset {
    param([Parameter(Mandatory)][string]$ProjectRoot, [string]$AtlasName = 'HudVerify', [string]$AtlasGuid = '11111111-2222-4333-8444-555555555501')
    $vSprites = ConvertTo-VerbatimPath (Join-Path $ProjectRoot 'assets/sprites')
    $firstMeta = [System.IO.Directory]::EnumerateFiles($vSprites, '*.png.meta') | Sort-Object | Select-Object -First 1
    if (-not $firstMeta) { throw "No template sprite .meta found under $ProjectRoot/assets/sprites" }
    $metaText = [System.IO.File]::ReadAllText($firstMeta, [System.Text.Encoding]::UTF8)
    if ($metaText -notmatch 'guid:\s*"([^"]+)"') { throw "Failed to parse sprite guid from $firstMeta" }
    $spriteGuid = $Matches[1]

    $vAtlasDir = ConvertTo-VerbatimPath (Join-Path $ProjectRoot 'assets/atlases')
    [void][System.IO.Directory]::CreateDirectory($vAtlasDir)
    $atlasRon = @"
(
    schema_version: 1,
    name: "$AtlasName",
    max_page_size: 1024,
    padding: 2,
    extrude: 1,
    filter: Nearest,
    include_in_build: true,
    sources: [
        Asset(guid: "$spriteGuid"),
    ],
)
"@
    $atlasMeta = @"
(
    guid: "$AtlasGuid",
    importer: "sprite_atlas",
)
"@
    [System.IO.File]::WriteAllText((Join-Path $vAtlasDir "$AtlasName.spriteatlas.ron"), $atlasRon, [System.Text.UTF8Encoding]::new($false))
    [System.IO.File]::WriteAllText((Join-Path $vAtlasDir "$AtlasName.spriteatlas.ron.meta"), $atlasMeta, [System.Text.UTF8Encoding]::new($false))
}

$repoRoot = (Resolve-Path -LiteralPath '.').Path
$resolvedBin = (Resolve-Path -LiteralPath $BinDir).Path
foreach ($exe in @('me-hub.exe', 'me-cli.exe', 'me-editor.exe', 'me-player.exe')) {
    if (-not (Test-Path -LiteralPath (Join-Path $resolvedBin $exe))) {
        throw "Missing required release binary: $(Join-Path $resolvedBin $exe)"
    }
}

$userHomeState = Join-Path $env:USERPROFILE '.mengine'
$userHomeExistedBefore = Test-Path -LiteralPath $userHomeState
$userHomeSnapshotBefore = if ($userHomeExistedBefore) { Get-ProtectedManifest -ProjectRoot $userHomeState -IncludeAllFiles } else { @() }

$proofRoot = (New-Item -ItemType Directory -Force -Path (Join-Path $repoRoot 'tmp/docs-artifacts/testing-batches/hub-project-cache')).FullName
$runId = [guid]::NewGuid().ToString('N')
$run = (New-Item -ItemType Directory -Path (Join-Path $proofRoot $runId)).FullName
$stateDir = Join-Path $run 'hub-state'
$packDir = (New-Item -ItemType Directory -Path (Join-Path $run 'engine-pack')).FullName
$fixturesDir = (New-Item -ItemType Directory -Path (Join-Path $run 'fixtures')).FullName
$decoyVault = (New-Item -ItemType Directory -Path (Join-Path $run 'external-decoy-vault')).FullName
$uiOutDir = Join-Path $run 'ui-offscreen'
$logFile = Join-Path $run 'hub-cache-verify.log'
$receiptFile = Join-Path $run 'receipt.ron'

$activeBgProcs = [System.Collections.Generic.List[System.Diagnostics.Process]]::new()
$testPassed = $false

foreach ($exe in @('me-hub.exe', 'me-cli.exe', 'me-editor.exe', 'me-player.exe')) {
    $srcExe = Join-Path $resolvedBin $exe
    $dstExe = Join-Path $packDir $exe
    try {
        New-Item -ItemType HardLink -Path $dstExe -Target $srcExe | Out-Null
    } catch {
        Copy-Item -LiteralPath $srcExe -Destination $dstExe
    }
}
$hubExe = Join-Path $packDir 'me-hub.exe'
$cliExe = Join-Path $packDir 'me-cli.exe'
$engineDescribe = (& $hubExe --state-dir $stateDir engine describe 2>&1 | Out-String).Trim()
if ($LASTEXITCODE -ne 0) { throw "engine describe failed: $engineDescribe" }
[System.IO.File]::WriteAllText((Join-Path $packDir 'me-engine.ron'), $engineDescribe, [System.Text.UTF8Encoding]::new($false))
if ($engineDescribe -notmatch 'engine_version:\s*"([^"]+)"') { throw "Cannot parse engine_version from me-engine.ron" }
$currentEngineVersion = $Matches[1]

function Invoke-HubCmd {
    param(
        [Parameter(Mandatory)][string[]]$Arguments,
        [int[]]$ExpectedExit = @(0),
        [string]$MatchPattern = '',
        [string]$ForbidPattern = '\\\?\\'
    )
    $rawOut = & $hubExe --state-dir $stateDir @Arguments 2>&1
    $code = $LASTEXITCODE
    $text = ($rawOut | Out-String).Trim()
    @("=== CMD: me-hub $($Arguments -join ' ') | EXIT=$code ===", $text) | Add-Content -LiteralPath $logFile -Encoding utf8
    if ($ExpectedExit -notcontains $code) {
        throw "Unexpected exit code $code (expected $($ExpectedExit -join '|')) for 'me-hub $($Arguments -join ' ')':`n$text"
    }
    if ($MatchPattern -and ($text -notmatch $MatchPattern)) {
        throw "Output missing pattern '$MatchPattern' for 'me-hub $($Arguments -join ' ')':`n$text"
    }
    if ($ForbidPattern -and ($text -match $ForbidPattern)) {
        throw "Output leaked forbidden pattern '$ForbidPattern' for 'me-hub $($Arguments -join ' ')':`n$text"
    }
    return $text
}

function Get-RonSubcategoryBytes {
    param([Parameter(Mandatory)][string]$RonText, [Parameter(Mandatory)][string]$Kind)
    if ($RonText -match "(?s)kind:\s*$Kind\s*,\s*bytes:\s*(\d+)") { return [int64]$Matches[1] }
    throw "Cannot extract bytes for '$Kind' from HubCacheInspectReport RON:`n$RonText"
}

function Get-RonTotalCacheBytes {
    param([Parameter(Mandatory)][string]$RonText)
    if ($RonText -match 'cache_root_bytes:\s*(\d+)') { return [int64]$Matches[1] }
    throw "Cannot extract cache_root_bytes from HubCacheInspectReport RON:`n$RonText"
}

Push-Location -LiteralPath $run
try {
    [void](Invoke-HubCmd -Arguments @('engine', 'add', $packDir))

    # HC-01: 标准 2D 工程空间分类统计与干净清理 (+ HC-07)
    $projHc01 = Join-Path $fixturesDir 'hc01-standard-2d'
    [void](Invoke-HubCmd -Arguments @('project', 'new', $projHc01, '--template', '2d', '--name', '标准2D缓存夹具', '--engine', $packDir))
    Add-TestSpriteAtlasAsset -ProjectRoot $projHc01 -AtlasName 'HudVerify'
    & $cliExe cook $projHc01 | Out-Null
    if ($LASTEXITCODE -ne 0) { throw "Initial me-cli cook failed on HC-01" }

    Write-DeterministicHeaderFile -Path (Join-Path $projHc01 'Library/Cache/fast_v4/m_0123456789abcdef01234567.bin') -AsciiMagic 'MEMSH004' -TotalBytes 128
    Write-DeterministicHeaderFile -Path (Join-Path $projHc01 'Library/Cache/fast_v4/t_fedcba9876543210fedcba98.bin') -AsciiMagic 'METEX005' -TotalBytes 64
    Write-DeterministicHeaderFile -Path (Join-Path $projHc01 'Library/Cache/fast_v4/h_112233445566778899aabbcc.bin') -AsciiMagic 'MEHDR005' -TotalBytes 32
    Write-DeterministicHeaderFile -Path (Join-Path $projHc01 'Library/Cache/misc_shard.dat') -AsciiMagic 'SHARD001' -TotalBytes 40
    Write-DeterministicHeaderFile -Path (Join-Path $projHc01 'Library/EditorLayouts/custom.ron') -AsciiMagic '(layout:' -TotalBytes 120
    Write-DeterministicHeaderFile -Path (Join-Path $projHc01 'Library/third_party/dcc_note.ron') -AsciiMagic '(plugin:' -TotalBytes 48

    $hc01ProtectedBefore = Get-ProtectedManifest -ProjectRoot $projHc01
    $hubCatalogPath = Join-Path $stateDir 'hub_projects.ron'
    $catalogBeforeHc01 = [System.IO.File]::ReadAllText($hubCatalogPath, [System.Text.Encoding]::UTF8)

    $diskTotal = (Get-DirectoryBytesVerbatim -DirPath (Join-Path $projHc01 'Library/Cache')).Bytes
    $diskAtlas = (Get-DirectoryBytesVerbatim -DirPath (Join-Path $projHc01 'Library/Cache/sprite-atlas')).Bytes
    $diskFast  = (Get-DirectoryBytesVerbatim -DirPath (Join-Path $projHc01 'Library/Cache/fast_v4')).Bytes
    $diskCook  = $diskTotal - $diskAtlas - $diskFast - 40L

    $ronHc01Inspect = Invoke-HubCmd -Arguments @('project', 'cache-inspect', $projHc01) -MatchPattern 'ReadyNonEmpty'
    if ((Get-RonTotalCacheBytes -RonText $ronHc01Inspect) -ne $diskTotal) { throw "[HC-01] cache_root_bytes mismatch ($diskTotal)" }
    if ((Get-RonSubcategoryBytes -RonText $ronHc01Inspect -Kind 'SpriteAtlases') -ne $diskAtlas) { throw "[HC-01] SpriteAtlases mismatch" }
    if ((Get-RonSubcategoryBytes -RonText $ronHc01Inspect -Kind 'EditorFastCache') -ne 224) { throw "[HC-01] EditorFastCache != 224" }
    if ((Get-RonSubcategoryBytes -RonText $ronHc01Inspect -Kind 'OtherCacheEntries') -ne 40) { throw "[HC-01] OtherCacheEntries != 40" }
    if ((Get-RonSubcategoryBytes -RonText $ronHc01Inspect -Kind 'CookedAssets') -ne $diskCook) { throw "[HC-01] CookedAssets mismatch" }

    [void](Invoke-HubCmd -Arguments @('project', 'cache-clean', $projHc01) -MatchPattern 'Cleaned')
    if ((Get-DirectoryBytesVerbatim -DirPath (Join-Path $projHc01 'Library/Cache')).Files -ne 0) { throw "[HC-01] Library/Cache not empty" }
    [void](Invoke-HubCmd -Arguments @('project', 'cache-inspect', $projHc01) -MatchPattern 'EmptyZero')
    [void](Invoke-HubCmd -Arguments @('project', 'cache-clean', $projHc01) -MatchPattern 'AlreadyEmpty')
    Assert-ManifestEqual -Before $hc01ProtectedBefore -After (Get-ProtectedManifest -ProjectRoot $projHc01) -ContextLabel 'HC-01'
    if ([System.IO.File]::ReadAllText($hubCatalogPath, [System.Text.Encoding]::UTF8) -cne $catalogBeforeHc01) {
        throw "[HC-07] cache-clean mutated hub_projects.ron"
    }

    # HC-02: 中文 + 空格 + Windows 超长路径 (>= 275 UTF-16 代码单元) 重建与无头运行
    $seg1 = '测试深层工程目录_含空格与中文符号 Alpha (第一层验证目录_突破Windows传统路径上限260字符_段A)'
    $seg2 = '子工程工作区_含空格与中文符号 Beta (第二层验证目录_验证扩展前缀隔离与图集重烘焙_段B)'
    $seg3 = '星海像素2D超长路径验收工程 (LongPath 空格测试)'
    $longParent = Join-Path (Join-Path $fixturesDir $seg1) $seg2
    [void][System.IO.Directory]::CreateDirectory((ConvertTo-VerbatimPath $longParent))
    $longProj = Join-Path $longParent $seg3

    [void](Invoke-HubCmd -Arguments @('project', 'new', $longProj, '--template', '2d', '--name', '星海超长路径2D', '--engine', $packDir))
    Add-TestSpriteAtlasAsset -ProjectRoot $longProj -AtlasName 'HudLongPath' -AtlasGuid '22222222-3333-4444-8555-666666666602'
    $hc02ProtectedBefore = Get-ProtectedManifest -ProjectRoot $longProj

    [void](Invoke-HubCmd -Arguments @('project', 'cache-rebuild', $longProj, '--engine', $packDir))
    [void](Invoke-HubCmd -Arguments @('project', 'cache-rebuild', $longProj, '--engine', $packDir))

    $vLongAtlasGen = ConvertTo-VerbatimPath (Join-Path $longProj 'Library/Cache/sprite-atlas/generations')
    $deepAtlasFiles = @([System.IO.Directory]::EnumerateFiles($vLongAtlasGen, 'page-*.mcook', [System.IO.SearchOption]::AllDirectories))
    if (-not $deepAtlasFiles) { throw "[HC-02] No rebuilt page-*.mcook found under long path" }
    $displayDeepPath = $deepAtlasFiles[0].Substring(4)
    if ($displayDeepPath.Length -lt 275) { throw "[HC-02] Deepest UTF-16 length ($($displayDeepPath.Length)) < 275" }
    Assert-ManifestEqual -Before $hc02ProtectedBefore -After (Get-ProtectedManifest -ProjectRoot $longProj) -ContextLabel 'HC-02-Rebuild'

    [void](Invoke-HubCmd -Arguments @('project', 'open', $longProj, '--target', 'player', '--headless') -MatchPattern 'Ready')
    $captures = @(Get-ChildItem -LiteralPath (Join-Path $stateDir 'launches') -Recurse -Filter 'capture.png' | Sort-Object LastWriteTimeUtc -Descending)
    if (-not $captures) { throw "[HC-02] Headless player open did not produce capture.png" }
    Test-PngHeaderDimensions -PngPath $captures[0].FullName -ExpectedWidth 1280 -ExpectedHeight 720
    Assert-ManifestEqual -Before $hc02ProtectedBefore -After (Get-ProtectedManifest -ProjectRoot $longProj) -ContextLabel 'HC-02-PlayerOpen'

    # HC-03: 平铺旧工程与无 Library 只读旧 3D 场景工程兼容
    $projFlat2D = (New-Item -ItemType Directory -Path (Join-Path $fixturesDir 'hc03-flat-2d')).FullName
    [void](New-Item -ItemType Directory -Path (Join-Path $projFlat2D 'scenes'))
    [void](New-Item -ItemType Directory -Path (Join-Path $projFlat2D 'Textures'))
    Copy-Item -LiteralPath (Join-Path $projHc01 'assets/scenes/Main.mscene.ron') -Destination (Join-Path $projFlat2D 'scenes/Main.mscene.ron')
    Copy-Item -LiteralPath (Join-Path $projHc01 'assets/scenes/Main.mscene.ron.meta') -Destination (Join-Path $projFlat2D 'scenes/Main.mscene.ron.meta')
    $samplePng = Get-ChildItem -LiteralPath (Join-Path $projHc01 'assets/sprites') -Filter '*.png' | Select-Object -First 1
    Copy-Item -LiteralPath $samplePng.FullName -Destination (Join-Path $projFlat2D 'Textures/flat_hero.png')
    Copy-Item -LiteralPath "$($samplePng.FullName).meta" -Destination (Join-Path $projFlat2D 'Textures/flat_hero.png.meta')
    $flatManifest = "(name: `"平铺2D旧工程`", engine_version: `"$currentEngineVersion`", startup_scene: `"assets/scenes/Main.mscene.ron`")`n"
    [System.IO.File]::WriteAllText((Join-Path $projFlat2D 'meproject.ron'), $flatManifest, [System.Text.UTF8Encoding]::new($false))

    $projLegacy3D = (New-Item -ItemType Directory -Path (Join-Path $fixturesDir 'hc03-legacy-readonly-3d')).FullName
    [void](New-Item -ItemType Directory -Path (Join-Path $projLegacy3D 'scenes'))
    [void](New-Item -ItemType Directory -Path (Join-Path $projLegacy3D 'Textures'))
    Copy-Item -LiteralPath $samplePng.FullName -Destination (Join-Path $projLegacy3D 'Textures/stone.png')
    Copy-Item -LiteralPath "$($samplePng.FullName).meta" -Destination (Join-Path $projLegacy3D 'Textures/stone.png.meta')
    Write-DeterministicHeaderFile -Path (Join-Path $projLegacy3D 'scenes/LegacyRoom.mscene') -AsciiMagic 'MSCENE01' -TotalBytes 96
    [System.IO.File]::WriteAllText((Join-Path $projLegacy3D 'scenes/LegacyRoom.mscene.meta'), '(guid: "33333333-4444-4555-8666-777777777703", importer: "scene")', [System.Text.UTF8Encoding]::new($false))
    Set-ItemProperty -LiteralPath (Join-Path $projLegacy3D 'scenes/LegacyRoom.mscene') -Name IsReadOnly -Value $true
    Set-ItemProperty -LiteralPath (Join-Path $projLegacy3D 'scenes/LegacyRoom.mscene.meta') -Name IsReadOnly -Value $true
    $legacy3dManifest = "(name: `"只读旧3D场景工程`", engine_version: `"$currentEngineVersion`", startup_scene: `"scenes/LegacyRoom.mscene`")`n"
    [System.IO.File]::WriteAllText((Join-Path $projLegacy3D 'meproject.ron'), $legacy3dManifest, [System.Text.UTF8Encoding]::new($false))

    foreach ($legacyProj in @($projFlat2D, $projLegacy3D)) {
        $hc03Before = Get-ProtectedManifest -ProjectRoot $legacyProj
        [void](Invoke-HubCmd -Arguments @('project', 'cache-inspect', $legacyProj) -MatchPattern 'EmptyZero')
        if (Test-Path -LiteralPath (Join-Path $legacyProj 'Library')) { throw "[HC-03] cache-inspect created Library/" }
        [void](Invoke-HubCmd -Arguments @('project', 'cache-rebuild', $legacyProj, '--engine', $packDir))
        if (Test-Path -LiteralPath (Join-Path $legacyProj 'assets')) { throw "[HC-03] cache-rebuild created assets/ in flat project" }
        [void](Invoke-HubCmd -Arguments @('project', 'cache-clean', $legacyProj) -MatchPattern 'Cleaned')
        Assert-ManifestEqual -Before $hc03Before -After (Get-ProtectedManifest -ProjectRoot $legacyProj) -ContextLabel "HC-03-$legacyProj"
    }

    # HC-04: 活动进程共享锁与底层 .mcook 句柄冲突拦截及恢复
    $projHc04 = Join-Path $fixturesDir 'hc04-lock-conflict'
    [void](Invoke-HubCmd -Arguments @('project', 'new', $projHc04, '--template', '2d', '--name', '锁冲突验证工程', '--engine', $packDir))
    Add-TestSpriteAtlasAsset -ProjectRoot $projHc04 -AtlasName 'HudLock' -AtlasGuid '44444444-5555-4666-8777-888888888804'
    [void](Invoke-HubCmd -Arguments @('project', 'cache-rebuild', $projHc04, '--engine', $packDir))
    $hc04ProtectedBefore = Get-ProtectedManifest -ProjectRoot $projHc04
    $hc04CacheBefore = Get-ProtectedManifest -ProjectRoot (Join-Path $projHc04 'Library/Cache') -IncludeAllFiles

    $readySignalA = Join-Path $run 'lock-a.ready'
    $holderScriptA = Join-Path $run 'holder-shared-lock.ps1'
    $holderCodeA = @"
param([string]`$Proj, [string]`$ReadyFile, [string]`$EngineVer)
Add-Type -TypeDefinition @'
using System;
using System.IO;
using System.Runtime.InteropServices;
using System.Threading;
using Microsoft.Win32.SafeHandles;
public static class ChildSharedLock {
    [DllImport("kernel32.dll", SetLastError = true)]
    public static extern bool LockFileEx(SafeFileHandle h, uint flags, uint res, uint low, uint high, ref NativeOverlapped ov);
    public static FileStream Hold(string p) {
        var fs = new FileStream(p, FileMode.OpenOrCreate, FileAccess.ReadWrite, FileShare.ReadWrite | FileShare.Delete);
        var ov = new NativeOverlapped();
        if (!LockFileEx(fs.SafeFileHandle, 0u, 0u, uint.MaxValue, uint.MaxValue, ref ov)) throw new Exception("LockFileEx failed");
        return fs;
    }
}
'@
`$lib = Join-Path `$Proj 'Library'
`$sessDir = Join-Path `$lib '.active-sessions'
[void][System.IO.Directory]::CreateDirectory(`$sessDir)
`$mainLock = [ChildSharedLock]::Hold((Join-Path `$lib '.project-active.lock'))
`$sessPath = Join-Path `$sessDir "`$PID-a1b2c3d4.ron"
`$ron = "(schema_version: 1, pid: `$PID, role: Editor, mode: SharedSession, operation: EditorSession, engine_version: `"`$EngineVer`", build_id: `"verify`", started_at_ms: 1796054400000)"
[System.IO.File]::WriteAllText(`$sessPath, `$ron)
`$sessLock = [ChildSharedLock]::Hold(`$sessPath)
[System.IO.File]::WriteAllText(`$ReadyFile, "`$PID")
Start-Sleep -Seconds 120
"@
    [System.IO.File]::WriteAllText($holderScriptA, $holderCodeA, [System.Text.UTF8Encoding]::new($false))
    $procA = Start-Process -FilePath (Get-Process -Id $PID).Path -ArgumentList @('-NoProfile', '-File', $holderScriptA, $projHc04, $readySignalA, $currentEngineVersion) -WindowStyle Hidden -PassThru
    $activeBgProcs.Add($procA)
    $deadline = [datetime]::UtcNow.AddSeconds(10)
    while (-not (Test-Path -LiteralPath $readySignalA) -and [datetime]::UtcNow -lt $deadline) { Start-Sleep -Milliseconds 30 }
    if (-not (Test-Path -LiteralPath $readySignalA)) { throw "[HC-04A] Shared lock holder failed to start" }

    [void](Invoke-HubCmd -Arguments @('project', 'cache-inspect', $projHc04) -ExpectedExit @(0) -MatchPattern 'LockedInUse')
    [void](Invoke-HubCmd -Arguments @('project', 'cache-clean', $projHc04) -ExpectedExit @(5) -MatchPattern 'CacheInUse')
    [void](Invoke-HubCmd -Arguments @('project', 'cache-rebuild', $projHc04, '--engine', $packDir) -ExpectedExit @(5) -MatchPattern 'CacheInUse')
    Assert-ManifestEqual -Before $hc04CacheBefore -After (Get-ProtectedManifest -ProjectRoot (Join-Path $projHc04 'Library/Cache') -IncludeAllFiles) -ContextLabel 'HC-04A-CacheUnchanged'

    Stop-Process -Id $procA.Id -Force
    $procA.WaitForExit(5000) | Out-Null
    [void](Invoke-HubCmd -Arguments @('project', 'cache-clean', $projHc04) -MatchPattern 'Cleaned')

    [void](Invoke-HubCmd -Arguments @('project', 'cache-rebuild', $projHc04, '--engine', $packDir))
    $hc04CacheRewarmed = Get-ProtectedManifest -ProjectRoot (Join-Path $projHc04 'Library/Cache') -IncludeAllFiles
    $targetMcook = Join-Path (Join-Path $projHc04 'Library/Cache') ($hc04CacheRewarmed[0].RelPath.Replace('/', '\'))
    $readySignalB = Join-Path $run 'lock-b.ready'
    $holderScriptB = Join-Path $run 'holder-mcook-handle.ps1'
    $holderCodeB = @"
param([string]`$TargetFile, [string]`$ReadyFile)
`$fs = [System.IO.File]::Open(`$TargetFile, [System.IO.FileMode]::Open, [System.IO.FileAccess]::Read, [System.IO.FileShare]::Read)
[System.IO.File]::WriteAllText(`$ReadyFile, "`$PID")
Start-Sleep -Seconds 120
`$fs.Dispose()
"@
    [System.IO.File]::WriteAllText($holderScriptB, $holderCodeB, [System.Text.UTF8Encoding]::new($false))
    $procB = Start-Process -FilePath (Get-Process -Id $PID).Path -ArgumentList @('-NoProfile', '-File', $holderScriptB, $targetMcook, $readySignalB) -WindowStyle Hidden -PassThru
    $activeBgProcs.Add($procB)
    $deadline = [datetime]::UtcNow.AddSeconds(10)
    while (-not (Test-Path -LiteralPath $readySignalB) -and [datetime]::UtcNow -lt $deadline) { Start-Sleep -Milliseconds 30 }
    if (-not (Test-Path -LiteralPath $readySignalB)) { throw "[HC-04B] mcook handle holder failed to start" }

    [void](Invoke-HubCmd -Arguments @('project', 'cache-clean', $projHc04) -ExpectedExit @(5) -MatchPattern 'CacheInUse')
    [void](Invoke-HubCmd -Arguments @('project', 'cache-rebuild', $projHc04, '--engine', $packDir) -ExpectedExit @(5) -MatchPattern 'CacheInUse')
    Assert-ManifestEqual -Before $hc04CacheRewarmed -After (Get-ProtectedManifest -ProjectRoot (Join-Path $projHc04 'Library/Cache') -IncludeAllFiles) -ContextLabel 'HC-04B-ZeroHalfDelete'

    Stop-Process -Id $procB.Id -Force
    $procB.WaitForExit(5000) | Out-Null
    [void](Invoke-HubCmd -Arguments @('project', 'cache-clean', $projHc04) -MatchPattern 'Cleaned')
    Assert-ManifestEqual -Before $hc04ProtectedBefore -After (Get-ProtectedManifest -ProjectRoot $projHc04) -ContextLabel 'HC-04-Final'

    # HC-05: 只读阻断 + --clear-readonly 授权 + Junction 越界拦截与外部诱饵存活
    $projHc05 = Join-Path $fixturesDir 'hc05-protection'
    [void](Invoke-HubCmd -Arguments @('project', 'new', $projHc05, '--template', '2d', '--name', '安全边界验证工程', '--engine', $packDir))
    Add-TestSpriteAtlasAsset -ProjectRoot $projHc05 -AtlasName 'HudSafe' -AtlasGuid '55555555-6666-4777-8888-999999999905'
    [void](Invoke-HubCmd -Arguments @('project', 'cache-rebuild', $projHc05, '--engine', $packDir))
    $hc05ProtectedBefore = Get-ProtectedManifest -ProjectRoot $projHc05
    $hc05CacheBefore = Get-ProtectedManifest -ProjectRoot (Join-Path $projHc05 'Library/Cache') -IncludeAllFiles

    $roTarget = Join-Path (Join-Path $projHc05 'Library/Cache') ($hc05CacheBefore[0].RelPath.Replace('/', '\'))
    Set-ItemProperty -LiteralPath $roTarget -Name IsReadOnly -Value $true
    [void](Invoke-HubCmd -Arguments @('project', 'cache-clean', $projHc05) -ExpectedExit @(3) -MatchPattern 'ReadOnlyBlocked')
    [void](Invoke-HubCmd -Arguments @('project', 'cache-rebuild', $projHc05, '--engine', $packDir) -ExpectedExit @(3) -MatchPattern 'ReadOnlyBlocked')
    Set-ItemProperty -LiteralPath $roTarget -Name IsReadOnly -Value $false
    Assert-ManifestEqual -Before $hc05CacheBefore -After (Get-ProtectedManifest -ProjectRoot (Join-Path $projHc05 'Library/Cache') -IncludeAllFiles) -ContextLabel 'HC-05A-ReadOnlyPreserved'
    Set-ItemProperty -LiteralPath $roTarget -Name IsReadOnly -Value $true
    [void](Invoke-HubCmd -Arguments @('project', 'cache-clean', $projHc05, '--clear-readonly') -MatchPattern 'Cleaned')

    [System.IO.File]::WriteAllText((Join-Path $decoyVault 'decoy-secret.txt'), 'DO_NOT_DELETE_EXTERNAL_DECOY_2026', [System.Text.UTF8Encoding]::new($false))
    Write-DeterministicHeaderFile -Path (Join-Path $decoyVault 'nested/decoy-page-00.mcook') -AsciiMagic 'MECOOK02' -TotalBytes 128
    $decoyBefore = Get-ProtectedManifest -ProjectRoot $decoyVault -IncludeAllFiles

    $cacheRootHc05 = Join-Path $projHc05 'Library/Cache'
    if (Test-Path -LiteralPath $cacheRootHc05) { Remove-TreeWithLongPaths -RootPath $cacheRootHc05 }
    & cmd.exe /c mklink /J "$cacheRootHc05" "$decoyVault" | Out-Null
    if ($LASTEXITCODE -ne 0) { throw "[HC-05B1] mklink /J failed" }

    [void](Invoke-HubCmd -Arguments @('project', 'cache-inspect', $projHc05) -ExpectedExit @(0) -MatchPattern 'ReparsePointBlocked')
    [void](Invoke-HubCmd -Arguments @('project', 'cache-clean', $projHc05) -ExpectedExit @(3) -MatchPattern 'ReparsePointBlocked')
    [void](Invoke-HubCmd -Arguments @('project', 'cache-rebuild', $projHc05, '--engine', $packDir) -ExpectedExit @(3) -MatchPattern 'ReparsePointBlocked')
    Assert-ManifestEqual -Before $decoyBefore -After (Get-ProtectedManifest -ProjectRoot $decoyVault -IncludeAllFiles) -ContextLabel 'HC-05B1-DecoySurvived'
    Remove-JunctionSafely -Path $cacheRootHc05

    [void](Invoke-HubCmd -Arguments @('project', 'cache-rebuild', $projHc05, '--engine', $packDir))
    $atlasSubHc05 = Join-Path $projHc05 'Library/Cache/sprite-atlas'
    Remove-TreeWithLongPaths -RootPath $atlasSubHc05
    & cmd.exe /c mklink /J "$atlasSubHc05" "$decoyVault" | Out-Null
    if ($LASTEXITCODE -ne 0) { throw "[HC-05B2] mklink /J failed" }

    [void](Invoke-HubCmd -Arguments @('project', 'cache-inspect', $projHc05) -ExpectedExit @(0) -MatchPattern 'ReparsePointBlocked')
    [void](Invoke-HubCmd -Arguments @('project', 'cache-clean', $projHc05) -ExpectedExit @(3) -MatchPattern 'ReparsePointBlocked')
    [void](Invoke-HubCmd -Arguments @('project', 'cache-rebuild', $projHc05, '--engine', $packDir) -ExpectedExit @(3) -MatchPattern 'ReparsePointBlocked')
    Assert-ManifestEqual -Before $decoyBefore -After (Get-ProtectedManifest -ProjectRoot $decoyVault -IncludeAllFiles) -ContextLabel 'HC-05B2-DecoySurvived'
    Remove-JunctionSafely -Path $atlasSubHc05
    Assert-ManifestEqual -Before $hc05ProtectedBefore -After (Get-ProtectedManifest -ProjectRoot $projHc05) -ContextLabel 'HC-05-Final'

    # HC-06: 重建失败自动回滚与崩溃隔离残留恢复
    $projHc06 = Join-Path $fixturesDir 'hc06-rollback-and-recover'
    [void](Invoke-HubCmd -Arguments @('project', 'new', $projHc06, '--template', '2d', '--name', '回滚与恢复工程', '--engine', $packDir))
    Add-TestSpriteAtlasAsset -ProjectRoot $projHc06 -AtlasName 'HudRecover' -AtlasGuid '66666666-7777-4888-8999-aaaaaaaaaa06'
    Write-DeterministicHeaderFile -Path (Join-Path $projHc06 'Library/EditorLayouts/custom.ron') -AsciiMagic '(layout:' -TotalBytes 120
    [void](Invoke-HubCmd -Arguments @('project', 'cache-rebuild', $projHc06, '--engine', $packDir))
    $warmCacheSnapshot = Get-ProtectedManifest -ProjectRoot (Join-Path $projHc06 'Library/Cache') -IncludeAllFiles

    $corruptPng = Join-Path $projHc06 'assets/sprites/corrupt_probe.png'
    $corruptMeta = "$corruptPng.meta"
    [System.IO.File]::WriteAllBytes($corruptPng, [byte[]]@(0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0xFF))
    [System.IO.File]::WriteAllText($corruptMeta, '(guid: "77777777-8888-4999-8aaa-bbbbbbbbbb07", importer: "texture")', [System.Text.UTF8Encoding]::new($false))
    $hc06SourceDuringCorrupt = Get-ProtectedManifest -ProjectRoot $projHc06

    [void](Invoke-HubCmd -Arguments @('project', 'cache-rebuild', $projHc06, '--engine', $packDir) -ExpectedExit @(5) -MatchPattern 'RebuildFailedRestored')
    Assert-ManifestEqual -Before $warmCacheSnapshot -After (Get-ProtectedManifest -ProjectRoot (Join-Path $projHc06 'Library/Cache') -IncludeAllFiles) -ContextLabel 'HC-06A-WarmCacheRestored'
    Assert-ManifestEqual -Before $hc06SourceDuringCorrupt -After (Get-ProtectedManifest -ProjectRoot $projHc06) -ContextLabel 'HC-06A-SourceUntouched'
    if (Get-ChildItem -LiteralPath (Join-Path $projHc06 'Library') -Force -Filter '.hub-cache-*') {
        throw "[HC-06A] Quarantine or journal residue remained after rollback"
    }

    Remove-Item -LiteralPath $corruptPng, $corruptMeta -Force
    $hc06CleanSource = Get-ProtectedManifest -ProjectRoot $projHc06

    $txId1 = '9f4c2e81a07b4d3e8812c6509ab34ef1'
    $qDir1 = Join-Path $projHc06 "Library/.hub-cache-quarantine-$txId1"
    Move-Item -LiteralPath (Join-Path $projHc06 'Library/Cache') -Destination $qDir1
    $journalPath = Join-Path $projHc06 'Library/.hub-cache-journal.ron'
    $journalRon1 = "(schema_version: 1, tx_id: `"$txId1`", mode: Rebuild, quarantine_dir: Some(`"Library/.hub-cache-quarantine-$txId1`"), clear_readonly: false, started_at: 1796058120450, stage: Rebuilding, op_log_dir: None)"
    [System.IO.File]::WriteAllText($journalPath, $journalRon1, [System.Text.UTF8Encoding]::new($false))

    [void](Invoke-HubCmd -Arguments @('project', 'cache-inspect', $projHc06) -MatchPattern 'QuarantineResidue')
    [void](Invoke-HubCmd -Arguments @('project', 'cache-clean', $projHc06) -ExpectedExit @(3) -MatchPattern 'QuarantinePending')
    [void](Invoke-HubCmd -Arguments @('project', 'cache-recover', $projHc06, '--action', 'invalid_mode') -ExpectedExit @(2) -MatchPattern 'InvalidArgument')
    [void](Invoke-HubCmd -Arguments @('project', 'cache-recover', $projHc06, '--action', 'rollback'))
    Assert-ManifestEqual -Before $warmCacheSnapshot -After (Get-ProtectedManifest -ProjectRoot (Join-Path $projHc06 'Library/Cache') -IncludeAllFiles) -ContextLabel 'HC-06B-RollbackRestored'
    if (Test-Path -LiteralPath $journalPath) { throw "[HC-06B] .hub-cache-journal.ron remained after rollback" }

    $txId2 = '9f4c2e81a07b4d3e8812c6509ab34ef2'
    $qDir2 = Join-Path $projHc06 "Library/.hub-cache-quarantine-$txId2"
    Move-Item -LiteralPath (Join-Path $projHc06 'Library/Cache') -Destination $qDir2
    $journalRon2 = "(schema_version: 1, tx_id: `"$txId2`", mode: Clean, quarantine_dir: Some(`"Library/.hub-cache-quarantine-$txId2`"), clear_readonly: false, started_at: 1796058125000, stage: CommittingPurge, op_log_dir: None)"
    [System.IO.File]::WriteAllText($journalPath, $journalRon2, [System.Text.UTF8Encoding]::new($false))

    [void](Invoke-HubCmd -Arguments @('project', 'cache-inspect', $projHc06) -MatchPattern 'QuarantineResidue')
    [void](Invoke-HubCmd -Arguments @('project', 'cache-recover', $projHc06, '--action', 'purge'))
    [void](Invoke-HubCmd -Arguments @('project', 'cache-inspect', $projHc06) -MatchPattern 'EmptyZero')
    if (Get-ChildItem -LiteralPath (Join-Path $projHc06 'Library') -Force -Filter '.hub-cache-*') {
        throw "[HC-06B] Quarantine residue or journal remained after purge"
    }
    Assert-ManifestEqual -Before $hc06CleanSource -After (Get-ProtectedManifest -ProjectRoot $projHc06) -ContextLabel 'HC-06B-PurgeSourceAndLayoutsIntact'

    # HC-08: Hub 离屏 UI 面板与窄窗走查 (1280x800 & 680x560 & 150% DPI)
    $uiStateDir = Join-Path $run 'hub-ui-state'
    [void](New-Item -ItemType Directory -Force -Path $uiStateDir)
    $uiOut = (& $hubExe --state-dir $uiStateDir --verify-hub-cache-ui $uiOutDir 2>&1 | Out-String).Trim()
    $uiExit = $LASTEXITCODE
    @("=== CMD: me-hub --verify-hub-cache-ui | EXIT=$uiExit ===", $uiOut) | Add-Content -LiteralPath $logFile -Encoding utf8
    if ($uiExit -ne 0 -or $uiOut -notmatch 'passed') {
        throw "[HC-08] Offscreen cache UI verification failed (exit=$uiExit):`n$uiOut"
    }
    if ($uiOut -match '\\\?\\') { throw "[HC-08] Offscreen UI leaked verbatim \\?\ prefix" }
    $uiPngs = @(Get-ChildItem -LiteralPath $uiOutDir -Recurse -Filter '*.png')
    if ($uiPngs.Count -lt 6) { throw "[HC-08] Expected >= 6 offscreen UI captures, got $($uiPngs.Count)" }

    if (-not $userHomeExistedBefore) {
        if (Test-Path -LiteralPath $userHomeState) { throw "Zero-pollution violation: ~/.mengine created" }
    } else {
        Assert-ManifestEqual -Before $userHomeSnapshotBefore -After (Get-ProtectedManifest -ProjectRoot $userHomeState -IncludeAllFiles) -ContextLabel 'UserHomeMengineZeroPollution'
    }

    $receiptRon = @"
(
    schema_version: 1,
    run_id: "$runId",
    engine_version: "$currentEngineVersion",
    long_path_utf16_len: $($displayDeepPath.Length),
    ui_captures_verified: $($uiPngs.Count),
    cases_passed: ["HC-01", "HC-02", "HC-03", "HC-04", "HC-05", "HC-06", "HC-07", "HC-08"],
    status: Passed,
)
"@
    [System.IO.File]::WriteAllText($receiptFile, $receiptRon, [System.Text.UTF8Encoding]::new($false))
    $testPassed = $true
    Write-Host "Hub project cache verification PASSED (HC-01..HC-08). Receipt: $receiptFile"
} finally {
    Pop-Location
    foreach ($p in $activeBgProcs) {
        if ($null -ne $p -and -not $p.HasExited) {
            try { Stop-Process -Id $p.Id -Force -ErrorAction SilentlyContinue; $p.WaitForExit(3000) | Out-Null } catch {}
        }
    }
    if (Test-Path -LiteralPath $packDir) { Remove-TreeWithLongPaths -RootPath $packDir }
    if ($testPassed -or (-not $KeepArtifactsOnFailure)) {
        foreach ($heavyDir in @($fixturesDir, $decoyVault, $uiOutDir, $stateDir, (Join-Path $run 'hub-ui-state'))) {
            if (Test-Path -LiteralPath $heavyDir) { Remove-TreeWithLongPaths -RootPath $heavyDir }
        }
        Get-ChildItem -LiteralPath $run -Filter 'holder-*.ps1' -ErrorAction SilentlyContinue | Remove-Item -Force
        Get-ChildItem -LiteralPath $run -Filter 'lock-*.ready' -ErrorAction SilentlyContinue | Remove-Item -Force
    }
}
```

---

### 4.4 测试批次登记与任务交付要求

1. **单任务提交前快速检查**：执行 `python scripts/check-arch.py`、`cargo check -p me-project -p me-hub -p me-cli`、`cargo test --offline -p me-project -p me-hub` 及 `git diff --cached --name-status -- docs`。
2. **批次验证登记**：下游程序实现任务完成提交时，在 `docs/testing-batches.md` 登记涉及模块路径、`HC-01 ~ HC-08` 场景、`pwsh -NoProfile -File scripts/verify-hub-project-cache.ps1` 命令与回执路径 `tmp/docs-artifacts/testing-batches/hub-project-cache/<run_uuid>/receipt.ron`，随 3 任务批次合并执行同源 Release 验证。
