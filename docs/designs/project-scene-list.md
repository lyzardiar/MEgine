# 项目有序场景清单与双端运行态场景切换规格（`project-scene-list`）

- **文档状态**：Draft（可交付研发实现）
- **关联任务**：`task_e964576b`
- **前置基线**：[native-hub-project-launch.md](native-hub-project-launch.md)（`meproject.ron`、`me-project`、`me-cli build` 与 `StartupReporter` / `LaunchReport::Ready` 契约）、[script-component-lifecycle.md](script-component-lifecycle.md)（QuickJS `PlaySession` 事务与生命周期）、`crates/me-scene`、`crates/me-editor`、`crates/me-player`
- **目标范围**：
  1. 在 `meproject.ron` 上定义带稳定 `AssetGuid` 引用、启用开关与确定性构建索引（`Build Index 0..K-1`）的**有序场景清单**；
  2. 统一旧工程默认派生、启动场景解析优先级、GUID 重定位、`me-cli build` 构建预检以及重名／缺失／损坏诊断；
  3. 定义 Editor（`Play` 模式）与 Player 共用的**两阶段原子单场景替换事务（`LoadSceneMode::Single`）**，严格保证**替换失败保留当前场景全部运行状态**、**替换成功后确定性释放旧场景 ECS／物理／脚本／动画／GPU 资源**，且 Editor `Stop` 精确还原进入 `Play` 前的编辑场景。
- **非目标范围**：
  - 不在首版引入多场景叠加加载（`LoadSceneMode::Additive`）或跨场景 `DontDestroyOnLoad` 持久实体池；
  - 不引入后台多线程流式分块解压（首版在帧边界执行同步两阶段预检与提交）；
  - 不改变历史无清单目录的手动 `--scene` 或 Player 内置 3D Demo 兜底入口。

---

## 1. 现状核对与跨模块拆分契约

### 1.1 现有代码基线核对

1. **工程清单（`crates/me-project/src/paths.rs`）**：当前 `ProjectManifest`（`SCHEMA_VERSION = 1`）仅包含单一字符串 `startup_scene: String`，无多场景列表、启用状态与 `AssetGuid` 身份。
2. **CLI 脚手架与打包（`crates/me-cli/src/scaffold.rs`、`build_cmd.rs`）**：`build_project` 当前整目录拷贝 `assets/scenes`，并将输出 `build-manifest.ron` 的 `startup_scene` 硬编码为 `"assets/scenes/Main.mscene.ron"`，未按启用清单过滤、未对全部启用场景做损坏／缺侧车预检。
3. **Player 启动与资源驻留（`crates/me-player/src/main.rs`、`presentation.rs`）**：Player 仅在进程启动时加载一次初始场景并构建 `Presentation { renderer, sprites, text, primitives }`，尚无运行期场景替换入口及按场景引用集回收 GPU 贴图／图块缓存的机制。
4. **Editor `Play / Stop` 与大文件门禁（`crates/me-editor/src/scene_ops.rs`）**：`scene_ops.rs` 当前已达 **772 行**（超过 `scripts/check-arch.py` 的 600 行软上限），`crates/me-scene/src/format.rs` 已达 **676 行**。所有新增逻辑必须拆分为独立子模块，**严禁继续向 `scene_ops.rs` 或 `format.rs` 追加实现代码**。

### 1.2 模块边界与文件行数预算

保持单向无环依赖 `me-base -> me-project / me-asset -> me-scene / me-script / me-render -> me-cli / me-editor / me-player`：

| Crate | 新增／修改文件 | 行数预算 | 核心职责 |
| :--- | :--- | :--- | :--- |
| `me-project` | 新增 `src/scene_list.rs`；修改 `src/paths.rs`、`src/lib.rs` | 各文件 `<= 340` 行 | 定义 `ProjectSceneEntry`、`ResolvedSceneList`、旧清单默认合成、启用／重排同步、重名与路径安全校验 |
| `me-cli` | 新增 `src/scene_preflight.rs`；修改 `src/build_cmd.rs`、`src/scaffold.rs` | 各文件 `<= 280` 行 | `me-cli new` 初始化首条场景清单；`me-cli build` 执行启用场景全量预检、按 `Build Index` 导出 `build-manifest.ron` 并排除禁用场景 |
| `me-scene` | 新增 `src/scene_switch.rs` | `<= 360` 行 | 定义 `RuntimeSceneCatalog`、`SceneSwitchRequest`、`SceneSwitchQueue`、离线 `validate_scene_for_restore` 与 ECS 子系统拆卸／装配 |
| `me-script` | 修改 `src/host_api.rs`、`src/codegen.rs` | 单文件 `<= 550` 行 | 暴露 `me.scene.load` / `loadByIndex` / `current` / `lastError` 暂存指令及 `@mengine/sdk` `.d.ts` 类型声明 |
| `me-render` | 修改 `src/sprite_assets.rs`、`src/tile_assets.rs`、新增清理入口 | 各文件 `<= 360` 行 | 提供按活跃键集合 `retain_sprites` / `retain_tiles` 释放不再被引用的旧场景 GPU 纹理与绑定组 |
| `me-editor` | 新增 `src/build_settings_panel.rs`、`src/play_scene_switch.rs` | 各文件 `<= 420` 行 | Build Settings 场景清单增删／勾选／拖拽重排 UI（支持 `Undo / Redo`）、`Play` 期场景切换执行器与 `Stop` 跨场景快照还原 |
| `me-player` | 新增 `src/scene_switch.rs`；修改 `src/main.rs`、`src/presentation.rs` | 各文件 `<= 460` 行 | 启动加载 `RuntimeSceneCatalog`、帧边界执行两阶段原子替换与 `Presentation` 无关贴图回收 |

---

## 2. 工程场景清单模型、启用重排、旧工程默认与预检诊断

### 2.1 `meproject.ron` 清单字段扩展

保持 `SCHEMA_VERSION = 1` 向后兼容（使既有 Hub、CLI 与测试工具无需迁移 schema 版本即可互通），在 `ProjectManifest` 中新增可选字段 `scenes: Option<Vec<ProjectSceneEntry>>`：

```rust
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectSceneEntry {
    /// 场景资产侧车（.mscene.ron.meta）中的稳定 AssetGuid（主身份标识）。
    pub guid: AssetGuid,
    /// 相对于工程根的规范化 `/` 分隔路径提示（例如 "assets/scenes/Outpost.mscene.ron"）。
    pub path: String,
    /// 是否启用并分配运行时 Build Index；默认 true。
    #[serde(default = "default_true")]
    pub enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectManifest {
    #[serde(default = "schema_version")]
    pub schema_version: u32,
    pub name: String,
    pub engine_version: String,
    #[serde(default)]
    pub engine_build: Option<String>,
    #[serde(default)]
    pub template: Option<ProjectTemplate>,
    /// 与有效场景清单中 Build Index 0（首个启用项）保持同步的相对路径。
    pub startup_scene: String,
    #[serde(default)]
    pub script_entry: String,
    /// None 表示尚未保存显式清单的历史工程；Some([...]) 表示显式维护的有序场景清单。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scenes: Option<Vec<ProjectSceneEntry>>,
}
```

**RON 落盘示例**：

```ron
(
    schema_version: 1,
    name: "双场景冒险工程",
    engine_version: "0.1.0",
    engine_build: Some("dev-0.1.0-win64"),
    template: Some(Canvas2D),
    startup_scene: "assets/scenes/Outpost.mscene.ron",
    script_entry: "scripts/main.js",
    scenes: Some([
        (
            guid: ((104, 29, 182, 71, 12, 90, 65, 201, 144, 38, 19, 250, 81, 62, 11, 9)),
            path: "assets/scenes/Outpost.mscene.ron",
            enabled: true,      // Build Index = 0（启动场景）
        ),
        (
            guid: ((211, 84, 17, 63, 95, 140, 72, 18, 130, 205, 44, 91, 16, 77, 203, 5)),
            path: "assets/scenes/DraftSandbox.mscene.ron",
            enabled: false,     // 已禁用：Build Index = None，不参与打包与运行期按索引切换
        ),
        (
            guid: ((58, 193, 120, 4, 88, 31, 79, 142, 167, 12, 99, 214, 35, 180, 64, 27)),
            path: "assets/scenes/Sanctum.mscene.ron",
            enabled: true,      // Build Index = 1
        ),
    ]),
)
```

### 2.2 启用、禁用、重排与启动项（Startup Scene）同步规则

1. **连续构建索引（`Build Index`）分配**：
   - 遍历有序列表 `entries[0..N]`，按出现顺序仅为 `enabled == true` 的条目依次分配连续整数 `build_index = 0, 1, ..., K - 1`；
   - `enabled == false` 的条目保留其在列表中的行位置，但 `build_index = None`（UI 显示 `—`）。
2. **启动项唯一真源（`build_index == 0`）**：
   - **首个启用条目（`build_index == 0`）即为工程默认启动场景**；
   - 在 Editor `Build Settings` 或 CLI 工具中执行**拖拽重排、上移／下移、勾选／取消勾选、删除条目**并保存清单时：
     - 若存在至少 1 个启用条目，自动将 `manifest.startup_scene` 覆写同步为当前 `build_index == 0` 条目的最新工程相对路径；
     - 若将原 `build_index == 0` 条目取消勾选或下移，新的首个启用条目自动晋升为 `build_index == 0`；
     - 若用户在编辑器中将所有条目均设为 `enabled == false`（或清空 `scenes: Some([])`），允许在编辑态暂存（`startup_scene` 保留上一次非空合法相对路径以维持基础字段语法有效），但面板顶部常驻错误横幅 `NoEnabledStartupScene`，且阻断打包与无 `--scene` 覆盖的启动。
3. **GUID 优先重定位规则**：
   - 当工程内场景文件连同 `.meta` 被重命名或移动目录时：
     - Editor 资产库（`asset_db`）执行重命名事务时同步刷新内存及 `meproject.ron` 中对应 `guid` 条目的 `path`（若该条目为 `build_index == 0`，同步更新 `startup_scene`）；
     - 若用户在外部文件管理器移动了文件，读取清单时发现 `entry.path` 不存在，则扫描挂载资产根下的 `.mscene.ron.meta` 匹配 `entry.guid`：若唯一命中工程根内合法文件，内存解析自动重定位至新路径并产生 `ScenePathRelocated` 提示（只读打开／导入阶段绝不改写磁盘 `meproject.ron` 字节；仅在用户显式保存工程设置时落盘新路径）。
4. **启动场景解析优先级**：
   1. 命令行显式传入 `--scene <relative_path>`：最高优先级，仅对当次子进程生效，不修改 `meproject.ron`；
   2. 未传 `--scene` 且存在有效 `meproject.ron`：解析有效场景清单并取 `build_index == 0` 条目（含平铺布局 `assets/scenes/<f> -> scenes/<f>` 兼容回退）；若 `scenes: Some(_)` 中无任何启用项，立即失败并返回 `NoEnabledStartupScene`（进程不创建／退出码 `3`，通过 `--hub-result` 发布 `LaunchStatus::Failed`）；
   3. 无 `meproject.ron` 的裸目录运行：保留既有 `--mscene` / `--scene` 与内置 Demo 行为。

### 2.3 旧工程默认兼容规则（Legacy Project Default）

针对 `scenes == None` 的一切既有工程（含 `me-cli new` 历史产物、`assets/orca-bistro` 平铺样例及 Hub 导入工程）：

1. **零写盘内存合成**：调用 `Project::open` 与 `Project::scene_list` 时**只读不写盘**（确保 `meproject.ron` SHA-256 保持不变），按 `manifest.startup_scene`（含既有平铺回退逻辑）在内存中自动派生单元素清单：
   - 若对应 `.mscene.ron.meta` 存在且合法，取其 `meta.guid`；
   - 若历史样例尚未生成场景 `.meta`：在 Editor / Player 直接启动时按规范化相对路径哈希派生确定性会话 `AssetGuid` 并附带 `SceneMetaMissing` 警告，保持既有工程 100% 可打开运行；在执行 `me-cli build` 或首次在 Build Settings 保存清单时提示／要求补齐 `.meta`。
2. **`me-cli new` 脚手架对齐**：新建 `2d` / `3d` 模板工程在生成 `Main.mscene.ron` 与 `Main.mscene.ron.meta` 时，同步将 `[ProjectSceneEntry { guid: meta.guid, path: "assets/scenes/Main.mscene.ron", enabled: true }]` 写入 `meproject.ron` 的 `scenes: Some(...)`。

### 2.4 重名、缺失、损坏与构建预检诊断矩阵（`me-cli build` & Build Settings）

定义结构化诊断码，统一服务于 Editor Build Settings 面板、`me-hub` 启动预检、`me-cli build` 与运行时加载：

| 诊断码 | 触发条件 | 级别（启用项 / 禁用项） | `me-cli build` 与运行期处理规则 |
| :--- | :--- | :---: | :--- |
| `NoEnabledStartupScene` | `scenes: Some(_)` 中不存在 `enabled == true` 的条目 | **Error** | `me-cli build` 与无 `--scene` 启动直接阻断（退出码 `3`），不生成半成品输出目录 |
| `InvalidRelativePath` / `PathOutsideRoot` | `path` 含 `..`、盘符、保留设备名，或 `canonicalize` 后越出工程根 | **Error** / **Error** | 无论启用或禁用均立即拒绝（安全红线） |
| `DuplicateSceneGuid` | 清单中两条记录具有相同 `guid` 或指向同一物理文件（Volume + FileId 相同） | **Error** / **Error** | UI 添加时去重拦截并高亮已有行；手改 RON 导致重复时 `me-cli build` 阻断报错并列出冲突行号 |
| `DuplicateSceneShortName` | 两个不同 GUID／不同目录的**已启用**场景具有相同无扩展名短文件名（如 `world1/Boss.mscene.ron` 与 `world2/Boss.mscene.ron` 均叫 `"Boss"`） | **Warning** / Info | 允许打包与按完整相对路径／GUID／索引切换；但运行期若调用短名 `me.scene.load("Boss")` **确定性返回 `AmbiguousSceneName` 错误并保留当前场景**（绝不静默猜第一个） |
| `StartupSceneOutOfSync` | 手改 `meproject.ron` 导致 `startup_scene` 与 `build_index == 0` 条目路径不一致 | **Warning** | 以 `build_index == 0` 为准并发出警告；下次在 Editor 保存清单时自动对齐 |
| `SceneFileMissing` | 路径不存在且按 `guid` 全库扫描亦无法重定位 | **Error** / Warning | **启用项缺失阻断构建**；**禁用项缺失仅输出 Warning** 并跳过，不阻塞其余启用场景打包 |
| `SceneMetaMissing` / `SceneGuidMismatch` | 场景缺少 `.meta`、`importer != Scene`，或磁盘 `.meta` 的 GUID 与清单记录冲突 | **Error** / Warning | 启用项在 `me-cli build` 中阻断；Editor 提供一键“同步 `.meta` GUID”修复动作 |
| `SceneCorruptOrUnsupported` | 启用场景 RON／二进制解码失败、`InvalidTilemap`，或旧 `.mscene` 用于 `Role::Player` | **Error** / Warning | `me-cli build` 在写入临时 `StagingDir` 前逐一调用 `load_scene_ron` + `validate_scene_for_restore` 全量预检；任一启用项损坏则清理临时目录并非零退出 |

#### `me-cli build` 打包输出契约更新

1. 先通过 `StagingDir` 在同卷临时目录组装构建产物，全部启用场景预检＋资产 `cook` 成功后原子发布到 `out_dir`（若预检失败，目标目录原状态不受破坏）；
2. 仅将 `enabled == true` 的场景（及其运行所需脚本与 `Library/Cache`）按相对路径拷入打包目录，**严禁将 `enabled == false` 的草稿／测试场景打入发布包**；
3. `build-manifest.ron` 写入 `startup_scene`（对应 `build_index == 0`）及有序 `scenes: Vec<BuiltSceneEntry>`（含 `build_index`、`guid`、`short_name`、`bundle_path`），Player 从发布包启动时直接加载该表作为 `RuntimeSceneCatalog`。

---

## 3. 双端运行态单场景替换事务契约（`LoadSceneMode::Single`）

### 3.1 运行态寻址规则与宿主／脚本 API

`RuntimeSceneCatalog` 在 Player 启动及 Editor 进入 `Play` 模式时从工程有效场景清单构建（仅暴露 `enabled == true` 的 `0..K-1` 条目；若进程由命令行 `--scene <extra>` 临时指定了一个清单外／已禁用场景作为起点，该起点场景挂载为当前活跃场景 `build_index = None`，但清单内其他禁用项仍不可被脚本切入）。

#### 支持的三种确定性寻址方式

1. **按构建索引**：`loadByIndex(build_index: u32)` —— 精确匹配 `0 <= build_index < K`；越界返回 `IndexOutOfRange`。
2. **按路径或唯一短名**：`load(specifier: &str)` —— 先对输入做 `\` -> `/` 规范化：
   - 若包含 `/` 或以 `.mscene.ron` / `.mscene.bin` 结尾：按工程根相对路径（自动兼容省略 `.mscene.ron` 后缀，如 `"assets/scenes/Sanctum"` 匹配 `"assets/scenes/Sanctum.mscene.ron"`）精确匹配已启用条目；
   - 若不含 `/`（纯短名，如 `"Sanctum"`）：在已启用条目中匹配文件 stem：
     - 恰好命中 **1** 条：解析成功；
     - 命中 **0** 条：若匹配到了某个 `enabled == false` 条目则返回 `SceneDisabled`，否则返回 `SceneNotFound`；
     - 命中 **$\ge 2$** 条（同名不同目录场景）：返回 **`AmbiguousSceneName`**，要求调用方改传相对路径或索引。
3. **按 `AssetGuid`（Rust 宿主与 UI 绑定接口）**：`load_by_guid(guid: AssetGuid)` —— 精确匹配已启用条目的 `guid`。

#### QuickJS 脚本 API（`me.scene` 命名空间）

```ts
declare namespace me.scene {
  export interface ActiveSceneInfo {
    readonly name: string;
    readonly path: string;
    readonly buildIndex: number | null; // 清单外临时 --scene 启动时为 null
    readonly enabledCount: number;
  }

  /** 请求在本帧末尾替换为指定路径或唯一短名的已启用场景；语法非法时当场返回 false。 */
  export function load(pathOrUniqueName: string): boolean;
  /** 请求在本帧末尾替换为指定 Build Index (0..enabledCount-1) 的场景。 */
  export function loadByIndex(buildIndex: number): boolean;
  /** 查询当前正在运行的场景元信息。 */
  export function current(): ActiveSceneInfo;
  /** 读取最近一次失败的场景切换错误码与原因（无失败时返回 null）。 */
  export function lastError(): { code: string; message: string } | null;
}
```

- **帧内暂存与异常回滚语义**：脚本回调内调用 `me.scene.load(...)` 仅向 `ScriptHostAdapter` 推入 `StagedOp::RequestSceneSwitch`（同一回调或同一帧内多次调用采取**最后一次合法请求覆盖前次请求**，并输出一条 `SceneSwitchSuperseded` 调试日志；若该次脚本回调后续抛出未捕获异常，`StagedOp` 随回调事务一并回滚丢弃，不触发切换）。
- **析构期防重入**：在旧场景拆卸执行 `onDestroy()` 期间，任何新发起的 `me.scene.load*` 请求一律忽略并记录警告 `SceneSwitchIgnoredDuringTeardown`，杜绝无限递归切场。

### 3.2 两阶段原子替换流水线（失败 100% 保留当前场景）

所有挂起的 `SceneSwitchRequest` 统一在**帧边界**（当前帧渲染／脚本完成后、下一帧 `Stage::First` 与输入分发开始前）由宿主执行以下两阶段协议：

```mermaid
sequenceDiagram
    participant Script as 当前场景 SceneA (Frame N)
    participant Stage1 as 阶段一：只读离线预检与预热 (零副作用)
    participant Stage2 as 阶段二：逆序拆卸、资源释放与装配
    participant Next as 目标场景 SceneB (Frame N+1)

    Script->>Stage1: 帧末提交 PendingSceneSwitch(Target)
    Stage1->>Stage1: 1. 在 RuntimeSceneCatalog 解析 Target (拦截越界/禁用/重名歧义/越根)
    Stage1->>Stage1: 2. 离线读取 SceneAsset 并运行 validate_scene_for_restore (校验版本与 Tilemap)
    Stage1->>Stage1: 3. 离线执行 me_script::preflight 校验 SceneB 全部脚本语法与模块存在性
    Stage1->>Stage1: 4. 离线加载 AnimationAssets2D 并解析预检 SceneB 所需的 Sprite / Tile 贴图句柄
    alt 阶段一任一步骤返回 Err(code, detail)
        Stage1-->>Script: 丢弃离线临时对象，记录 lastError = {code, detail}，发出诊断日志
        Note over Script: SceneA 的 ECS 实体、刚体速度、脚本 this 状态、动画刻度、Canvas 焦点与 GPU 贴图 100% 原封不动继续运行！
    else 阶段一全部成功 (进入不可失败的阶段二提交)
        Stage1->>Stage2: 移交已验证的 TargetSceneAsset + StagedPresentationAssets
        Stage2->>Stage2: 1. 调用 end_play_session 触发 SceneA.onDestroy()，释放 JS 实例并执行 QuickJS GC
        Stage2->>Stage2: 2. 停止 AnimationRuntime2D、重置 Particle2D、CanvasRuntime、PhysicsWorld2D/3D
        Stage2->>Stage2: 3. 销毁 SceneA 全部场景实体，生成 SceneB 实体并更新 ActiveRuntimeScene
        Stage2->>Stage2: 4. 对比新旧资产键集，释放仅属 SceneA 的 GPU Sprite/Tile 纹理与帧捕获缓存
        Stage2->>Next: 5. 启动 SceneB 的 AnimationRuntime2D(F0)、ScriptSession(onAwake/onStart)、Canvas 与物理同步
    end
```

### 3.3 替换成功后的资源释放清单（Post-Switch Deterministic Cleanup）

阶段二提交完成时，必须逐项满足以下可观测的零泄漏不变量：

| 子系统 | 旧场景（`SceneA`）必须释放／清空的状态 | 跨场景保留的共享状态 |
| :--- | :--- | :--- |
| **ECS 世界（`app.world`）** | 销毁全部携带 `LocalTransform` 的旧场景实体及其组件；清空运行期 `TransactionLog` | 全局引擎插件注册表、`AppTypeRegistry`、窗口与 `GpuDevice` |
| **脚本虚拟机（`me-script`）** | 对旧场景槽位按确定序执行一次 `onDestroy()`，销毁持久 JS 实例句柄并触发 `QuickJsVm` 垃圾回收 | `QuickJsVm` 宿主实例本身（以干净模块环境加载 `SceneB` 脚本） |
| **2D / 3D 物理（`me-physics`）** | `reset_physics_2d` 清空刚体集、碰撞体集、接触流形、`PhysicsEvents2D` 与单向平台 `PassThroughTable2D`；`PhysicsWorld3D` 清空全部句柄，应用 `SceneB.physics_2d` | 物理管线分配器容量复用 |
| **2D 动画与粒子（`me-scene` / `me-vfx`）** | `AnimationRuntime2D::stop` 移除 `baselines`、`QuadVisualOverrides2D` 与旧 Clip 缓存；`reset_particle_simulation_2d` 清空活跃粒子池 | 无旧场景残留通道 |
| **UI 与输入（`me-ui-bridge`）** | 清空 `SceneA` 的指针按下捕获（pointer capture）、悬停链、焦点控件与 `UiInputField` 组合输入态 | 物理窗口尺寸与 DPI 缩放因子 |
| **GPU 渲染资源（`Presentation` / `SceneRenderer`）** | 计算保留集 $K_{\text{keep}} = K(\text{SceneB})$：对 $K(\text{SceneA}) \setminus K(\text{SceneB})$ 中仅被旧场景引用的 Sprite 切片／源贴图、Tile 贴图与粒子贴图移除 `LoadedSprite` / `wgpu::Texture` / `BindGroup` 缓存；清空 `ExtractedScene` 与 `FrameDebugger` 旧帧快照 | `SceneA` 与 `SceneB` **共同引用**的贴图／字体图集（`GlyphAtlas`）直接复用句柄，免除重复解码上传 |
| **时钟（`Time`）** | `Time.accumulator` 归零（防止加载耗时折算为额外固定物理步冲击 `SceneB` 首帧）；`ActiveRuntimeScene.scene_elapsed_seconds` 归零 | 进程级 `Time.elapsed_seconds` 单调递增 |

### 3.4 Editor 双端特殊边界：`Play -> 跨场景切换 -> Stop` 原场景保护

在 Editor 中，设计师可能正在编辑 `SceneA.mscene.ron`（甚至包含尚未保存的修改 `scene_dirty == true`），点击 `Play` 后在游戏运行过程中通过按钮或脚本切到了 `SceneB.mscene.ron`：

1. **运行期状态隔离**：`Play` 期间切往 `SceneB` 仅更新运行态 `ActiveRuntimeScene`（Hierarchy 面板顶部显示运行态徽标 `Playing: Sanctum.mscene.ron [Index 1]`），**严禁改写 `EditorState::active_scene_path`、`edit_snapshot`、`edit_transactions` 或磁盘上的任何 `.mscene.ron` 文件**。
2. **`Stop` 精确还原**：点击 `Stop` 时，`exit_play_mode` 先按 3.3 节完整拆卸当前正在运行的 `SceneB` 及其专属运行期贴图，再从进入 `Play` 前冻结的 `self.edit_snapshot` 完整还原 **`SceneA` 的全部编辑态实体、未保存修改、`scene_dirty` 标志、选中项与完整 `Undo / Redo` 历史栈**。
3. **`Build Settings` 面板支持**：菜单 `File -> Build Settings...` 打开可停靠／模态清单面板，提供“添加当前打开场景（Add Open Scene）”、勾选启用、上下拖拽重排、删除条目与“从启动场景开始试玩（Play From Index 0）”，所有清单编辑接入编辑器事务或显式 `Save Manifest` 原子写盘（`atomic_ron`）。

---

## 4. 原创双场景验收夹具与双端验证方案

### 4.1 原创验收工程夹具目录（`assets/project-scene-list/`）

提供一套完全原创、轻量自包含的双场景＋禁用场景＋损坏场景验收工程资产，所有受支持资产均附带配对 `.meta` 并通过 `npm run check:asset-meta` 校验（测试执行时先复制到 `tmp/docs-artifacts/testing-batches/project-scene-list/` 隔离沙箱内操作，保持仓库源资产零污损）：

```text
assets/project-scene-list/
├── meproject.ron                         # 含 3 条场景记录：Outpost(启用,Idx 0)、DraftSandbox(禁用)、Sanctum(启用,Idx 1)
├── assets/
│   ├── textures/
│   │   ├── outpost_emblem.png            # 16x16 湛蓝徽章（仅 Outpost 引用，用于验证切换至 Sanctum 后纹理释放！）
│   │   ├── outpost_emblem.png.meta
│   │   ├── sanctum_crest.png             # 16x16 绯红纹章（仅 Sanctum 引用）
│   │   └── sanctum_crest.png.meta
│   └── scenes/
│       ├── Outpost.mscene.ron            # Build Index 0：深蓝清屏 + Outpost 徽章 + 计数按钮 + 失败切场按钮 + 切往 Sanctum 按钮
│       ├── Outpost.mscene.ron.meta
│       ├── DraftSandbox.mscene.ron       # enabled: false 禁用草稿场景（验证打包排除与运行期拦截 SceneDisabled）
│       ├── DraftSandbox.mscene.ron.meta
│       ├── Sanctum.mscene.ron            # Build Index 1：绯红清屏 + Sanctum 纹章 + 返程切回 Outpost(Index 0) 按钮
│       ├── Sanctum.mscene.ron.meta
│       └── BrokenCorrupt.ron.fixture     # 供测试脚本在隔离沙箱内复制为损坏场景以验证预检与失败恢复（非 .mscene.ron 后缀免干扰常规扫描）
└── scripts/
    ├── main.js
    └── scene_portal.js                   # 维护实例级点击计数 this.clicks、响应按钮发起合法/非法切场并打印结构化探针日志
    └── scene_portal.js.meta
```

### 4.2 核心场景交互与像素／探针设计（`320×180` 正交视口）

1. **`Outpost.mscene.ron`（`Build Index = 0`，默认启动项）**：
   - 相机清屏色：`[0.06, 0.12, 0.24, 1.0]`；世界中心放置 `OutpostEmblem`（`outpost_emblem.png`）。
   - Overlay Canvas（`320×180` 逻辑像素）放置 4 个确定性按钮（绑定 `scene_portal.js`）：
     - `BtnIncrement`（中心 `(60, 140)`）：每次点击令脚本实例属性 `this.clicks += 1`，同步更新文本 `"Clicks: N"`；
     - `BtnFailMissing`（中心 `(130, 140)`）：调用 `me.scene.load("NonExistentVault")`；
     - `BtnFailDisabled`（中心 `(200, 140)`）：调用 `me.scene.load("DraftSandbox")`；
     - `BtnGoSanctum`（中心 `(270, 140)`）：调用 `me.scene.loadByIndex(1)`。
2. **`Sanctum.mscene.ron`（`Build Index = 1`）**：
   - 相机清屏色：`[0.26, 0.08, 0.14, 1.0]`；世界中心放置 `SanctumCrest`（`sanctum_crest.png`）。
   - Overlay Canvas 放置 `BtnReturnOutpost`（中心 `(160, 140)`）：调用 `me.scene.load("Outpost")` 切回 `Index 0`。

### 4.3 必测验收矩阵与逐项判据

| 编号 | 验收场景 | 执行入口（Editor & Player 双端覆盖） | 确定性通过判据 |
| :---: | :--- | :--- | :--- |
| **C1** | **双端后台默认启动与 `Ready` 契约** | 不传 `--scene`，分别运行：<br>① `me-editor --project <sandbox> --nographics --hub-result <ed.ron>`<br>② `me-player --project <sandbox> --width 320 --height 180 --headless-capture <f0.png> --hub-result <pl.ron>` | 两端退出码均为 `0`；`ed.ron` 与 `pl.ron` 均报告 `status: Ready` 且 `scene == "assets/scenes/Outpost.mscene.ron"`（命中 `Build Index 0`）；`f0.png` 呈现深蓝背景与湛蓝徽章；`meproject.ron` 文件哈希不变 |
| **C2** | **旧工程无 `scenes` 默认派生与重排同步** | ① 在沙箱副本移除 `meproject.ron` 的 `scenes` 字段后重跑 C1；<br>② 在 Editor 无头验证器中将 `Sanctum` 重排至第 0 行并保存清单后重跑 C1 | ① 旧清单零写盘合成单元素 `[Outpost(Idx 0)]`，两端正常 `Ready`；<br>② 保存重排后 `startup_scene` 自动同步为 `"assets/scenes/Sanctum.mscene.ron"`，无 `--scene` 启动自动进入绯红 `Sanctum` |
| **C3** | **重名、缺失、全禁用与 `me-cli build` 预检** | 在沙箱副本依次构造：<br>① 全部场景 `enabled: false`；<br>② 重复 `guid`；<br>③ 启用场景文件缺失或拷入 `BrokenCorrupt` 损坏 RON；<br>④ 两个不同目录启用场景同名 `"Boss"`；<br>⑤ 恢复正常三场景清单执行 `me-cli build` | ①～③ `me-cli build` 均以非零码拦截（返回对应 `NoEnabledStartupScene` / `DuplicateSceneGuid` / `SceneFileMissing` / `SceneCorruptOrUnsupported`）且不残留半成品目录；<br>④ 输出 `DuplicateSceneShortName` 警告，运行期 `me.scene.load("Boss")` 返回 `AmbiguousSceneName`；<br>⑤ 正常构建产物的 `build-manifest.ron` 仅含 `Outpost(0)` 与 `Sanctum(1)`，输出目录中**不存在** `DraftSandbox.mscene.ron` |
| **C4** | **运行态替换失败保留当前场景（Editor & Player）** | 通过 `--canvas-event-script`（Player）与 Editor 无头 `Play` 驱动依次执行：<br>Step 1: 点击 `(60, 140)`（`this.clicks` 变为 `1`）；<br>Step 2: 点击 `(130, 140)` 请求缺失场景；<br>Step 3: 点击 `(200, 140)` 请求已禁用场景 `DraftSandbox`（及损坏 RON 场景）；<br>Step 4: 再次点击 `(60, 140)` | Step 2 & Step 3 后 `me.scene.lastError().code` 分别为 `"SceneNotFound"` 与 `"SceneDisabled"`（损坏场景为 `"SceneCorruptOrUnsupported"`）；**当前场景始终保持 `Outpost`，未触发 `onDestroy`，Step 4 点击后 `this.clicks` 连续递增为 `2`（证明脚本实例与 UI／物理／渲染状态毫发无损）** |
| **C5** | **成功切换、GPU 资源释放与往返切换（Editor & Player）** | 接续 C4：点击 `(270, 140)` 触发 `loadByIndex(1)` 切入 `Sanctum`，推进 2 帧后抓图并读取渲染器统计；随后点击 `(160, 140)` 切回 `Outpost` | ① 切入 `Sanctum` 时：`Outpost` 槽位 `onDestroy` 精确执行 1 次，`Sanctum` 画面变为绯红纹章，**`Presentation` / `SceneRenderer` 已驻留 Sprite 纹理数精确为 `1`（`outpost_emblem.png` 已释放，仅留 `sanctum_crest.png`）**；<br>② 切回 `Outpost` 后：`sanctum_crest.png` 释放，`Outpost` 重新初始化 `Clicks == 0`，多次往返总纹理与实体数恒定无增长 |
| **C6** | **Editor `Play` 跨场景切换后 `Stop` 还原编辑态** | 在 Editor 打开 `Outpost`，新增 1 个未保存测试实体（`scene_dirty == true`，Undo 栈深度 `1`），进入 `Play` -> 切入 `Sanctum` -> 执行 `Stop` | `Stop` 后活跃编辑文档仍为 `Outpost.mscene.ron`，测试实体、`scene_dirty == true` 与 `Undo` 栈深度 `1` 完整保留，无任何 `Sanctum` 实体残留 |

### 4.4 验证命令与产物隔离规范

遵循 [AGENTS.md](../../AGENTS.md) 规范，所有无头运行截图、构建包与诊断日志统一写入 `tmp/docs-artifacts/testing-batches/project-scene-list/`，严禁写入 `docs/`：

1. **单任务提交前快速检查**：
   ```powershell
   python scripts/check-arch.py
   npm run check:asset-meta
   ```
2. **批次验证命令（随实现任务登记至 `docs/testing-batches.md` 合并运行）**：
   ```powershell
   cargo test -p me-project scene_list
   cargo test -p me-scene scene_switch
   cargo run --release -p me-editor -- --nographics --verify-project-scene-list tmp/docs-artifacts/testing-batches/project-scene-list/editor
   cargo run --release -p me-cli -- build tmp/docs-artifacts/testing-batches/project-scene-list/editor/sandbox tmp/docs-artifacts/testing-batches/project-scene-list/build-out
   cargo run --release -p me-player -- --project tmp/docs-artifacts/testing-batches/project-scene-list/build-out --width 320 --height 180 --canvas-event-script tmp/docs-artifacts/testing-batches/project-scene-list/editor/switch_flow.ron --headless-capture tmp/docs-artifacts/testing-batches/project-scene-list/player-sanctum.png
   ```
