# 原生 Hub 工程与启动规格

任务 `task_5de7df7a`，对应 Phase 4B。首版新增独立原生桌面应用 `me-hub`，复用 `me-ui`、`me-gpu` 和 `me-platform`，提供本机工程发现与最近列表、导入、2D／3D 创建、本地引擎选择和启动。引擎下载、工程迁移、额外模板、缓存清理和 MCP 管理留在路线图后续任务。 [路线图](unity-capability-roadmap.md) · [验证台账](../testing-batches.md)

## 1. 现有入口与接入点

| 入口 | 当前行为与首版接入 |
| --- | --- |
| `me-cli new <dir>` | `crates/me-cli/src/main.rs` 分发到 `build_cmd.rs::new_project`，写入清单、原生 RON 场景、脚本和 SDK 声明。现有脚手架为 3D，版本值硬编码，直接写入目标目录。首版保留命令形式和 3D 默认值，增加模板选择及原子创建。 |
| `meproject.ron` | 现有清单使用 `name`、`engine_version`、`startup_scene`、`script_entry`。`me-cli build` 单独写 `build-manifest.ron`，其场景路径也是固定值。Hub、CLI 脚手架、Editor 和 Player 共用工程清单定义。打包清单沿用现有发布流程。 |
| `me-editor --mscene <path>` | `crates/me-editor/src/main.rs` 接收显式场景。`state.rs` 从进程工作目录初始化资产根和布局。窗口入口可打开 `.mscene.ron` 或旧 `.mscene`，`--nographics --mscene` 通过 `scene_document.rs` 打开 RON。`--project-dir` 是 `headless.rs` 抓图时的资产目录入口。Hub 需要正式 `--project`、清单默认场景以及可观察的启动结果。 |
| `me-player --project <dir> --scene <path>` | `crates/me-player/src/args.rs` 已支持两个参数，`main.rs` 解析项目目录并加载 `.mscene.ron`／`.mscene.bin`。省略 `--scene` 时进入内置 Demo。首版使有效工程清单提供默认场景，保留无清单的手动场景和 Demo 用法。 |

工程清单、根路径解析和构建身份放在新建轻量库 `me-project`。脚手架仍由 `me-cli` 持有。Hub 原生界面和后台子命令调用同一套工程服务，启动由 Hub 进程层管理。Editor、Player 沿用自己的场景加载与资源初始化。 [`me-cli` 脚手架](../../crates/me-cli/src/build_cmd.rs) · [Editor 启动](../../crates/me-editor/src/main.rs) · [Player 参数](../../crates/me-player/src/args.rs)

## 2. 工程清单与路径

工程根以其中的 `meproject.ron` 为准。文件为 UTF-8 RON。新建工程写入下列字段，已有工程按缺省值读取。

| 字段 | 类型和规则 |
| --- | --- |
| `schema_version` | `u32`，缺省 `1`。未知版本报告 `UnsupportedProjectSchema`。工程清单版本独立于 `.mscene` 场景格式版本。 |
| `name` | `String`，必填，去除首尾空白后须非空，可为中文或含空格。显示名称与目录名分别处理。 |
| `engine_version` | `String`，必填，合法 SemVer。以解析后的完整版本值精确匹配，包含预发布后缀。 |
| `engine_build` | `Option<String>`，缺省 `None`。新模板记录所选安装的构建 ID。旧清单可只要求版本。 |
| `template` | `Option<ProjectTemplate>`，缺省 `None`。新模板写 `Some(Canvas2D)` 或 `Some(Basic3D)`。只用于来源展示。 |
| `startup_scene` | `String`，必填。相对于工程根的场景文件，写入时以 `/` 分隔。默认启动使用该字段。 |
| `script_entry` | `String`，缺省空串。保留现有脚手架字段和路径约定。已填写但文件缺失时显示 `ScriptEntryMissing` 提示，Hub 的导入或启动不执行脚本。 |

```ron
(
    schema_version: 1,
    name: "互动 UI 工程",
    engine_version: "2.0.0-alpha.0",
    engine_build: Some("alpha-win64-example"),
    template: Some(Canvas2D),
    startup_scene: "assets/scenes/Main.mscene.ron",
    script_entry: "scripts/main.js",
)
```

`startup_scene` 和非空 `script_entry` 禁止绝对路径、盘符相对路径、`..`、UNC、设备路径和备用数据流。读旧清单时兼容 `\` 分隔。访问已存在的场景时，校验规范化后的真实文件位于已解析的工程根内，防止 junction 或符号链接越界。项目根本身可由显式选择的 junction 指入，实际根用于去重、启动和比较。路径通过 `PathBuf`／`OsString` 传递，清单中的字符串保持原有 Unicode 内容。

- 标准工程挂载 `<root>/assets`。兼容现有平铺样例时，若 `<root>/assets` 不存在且 `<root>/scenes` 存在，挂载 `<root>`，排除 `Library`、版本控制目录和 Hub 临时目录。旧清单的 `assets/scenes/<file>` 在此布局下允许唯一回退到 `scenes/<file>`，要求原路径不存在且回退文件存在。`scenes/<file>` 可直接解析。显式 `--scene` 始终按给定的工程内相对路径查找。Editor 和 Player 的资产扫描共用解析后的挂载范围，资产引用仍相对于工程根。
- Hub 解析清单和路径时只读。已有工程清单、场景和 `.meta` 在发现、导入、启动、重新定位时保持原文件字节。Editor 的布局与缓存写在 `<root>/Library`，路径解析在初始化 EditorState 及创建缓存目录前完成。
- 常规 Editor 接受 `.mscene.ron` 和旧 `.mscene`。旧格式继续走现有 GPU 资产加载器。Player 接受 `.mscene.ron` 和 `.mscene.bin`。目标不支持当前场景格式时报告 `UnsupportedSceneForTarget`，可为该次启动显式选择兼容场景。Editor 的纯 `--nographics` 验收使用 RON，旧 `.mscene` 在此入口报告 `RendererRequired`。 [标准 Canvas 样例](../../assets/canvas-2d-mvp/README.md) · [平铺旧清单](../../assets/orca-bistro/meproject.ron)

## 3. 发现、导入与最近列表

- 启动后读取 `~/.mengine/hub_projects.ron`（Windows 为用户配置目录下 `.mengine`），并异步刷新曾导入的路径和用户设置的发现目录。每个发现目录只检查自身和一级子目录，跳过隐藏目录、临时生成目录和子目录的重解析点。对不可读目录报告原因并继续其他目录。搜索按名称和路径筛选，支持中文，列表项显示名称、路径、目标版本及状态。
- 「导入已有工程」接受目录或该目录内的 `meproject.ron`。先校验清单，再登记解析后的根。缺场景、版本不匹配等可修复项可登记并显示状态。缺清单、清单语法错误和未知 schema 当场报告，文件维持原样。发现候选只有在导入或打开后进入最近列表。只选择一个 `.mscene` 文件时提示选择工程根。
- Hub 状态使用 schema `1`，记录已登记项目的绝对根、最近一次可读名称和版本、登记时间、`last_opened_at`，以及可选的本机安装选择。发现目录和引擎安装目录也保存在同一状态文件。存在的根目录按真实文件系统身份去重，Windows 使用卷及文件 ID，目录名大小写保留。路径失效时继续保留原记录和最近一次元数据。用户可「重新定位」到有有效清单的新路径，先检查重复，再替换旧路径。重新定位时重核版本和场景，只移除列表项的操作无需访问工程文件。
- 最近列表按成功打开时间倒序，未打开项按登记时间倒序，同值按路径稳定排序。只在启动报告 `Ready` 后更新 `last_opened_at`。保存状态用同目录临时文件和原子替换，多实例修改通过短时互斥执行读、合并、写。状态损坏时保留原件并显示故障，用户执行恢复后才重新创建状态。

## 4. 创建工程与本地引擎匹配

### 4.1 工程模板

Hub 以绝对路径运行所选安装的 `me-cli new <dir> --template 2d|3d --name <名称>`，`new <dir>` 仍默认 3D 且使用目录名。模板随对应 `me-cli` 发行，新建时无需仓库路径或网络。两种模板均写 `meproject.ron`、`assets/scenes/Main.mscene.ron` 及相应 `.meta`、`scripts/main.js`、`scripts/sdk/mengine.d.ts`。脚本及 SDK 走当前生成入口，后续脚本启用由 Editor／Player 按脚本系统定义处理。

| 模板 | 内容及首帧预期 |
| --- | --- |
| `2d` · Canvas 2D Starter | 从 Canvas MVP 的原生 RON 和四张原创 Sprite 生成。保留正交相机、精灵排序、Overlay HUD、按钮及绑定。把贴图放入工程 `assets/textures/`，用场景数据类型重写路径及 GUID 引用。分配新工程的资产 GUID 并保留模板导入设置。启动首帧显示 0 次点击，按钮可将计数改为 1。 |
| `3d` · Basic 3D | 复用现有 CLI 的透视相机、方向光、地面和 `HeroCube`。首次打开可见地面及方块，Player 能加载同一场景。 |

创建只接受尚未创建的目标目录，包含空目录在内的已存在目标均报告 `DestinationExists`。验证父目录和有效文件夹名，支持中文与空格。生成内容先写入同卷的唯一临时目录，验证清单、场景往返和必要资产／侧车配对后，用无覆盖的原子重命名发布。失败只清理本次临时目录。并发创建同一路径至多成功一次。Hub 在 CLI 退出 `0` 且读回成功后登记工程。选择「创建并打开」时，项目生成成功而启动失败，列表保留已生成的工程并提示原因。

### 4.2 安装注册与匹配

本地安装的 `me-engine.ron` 包含 `schema_version: 1`、`engine_version`、`build_id`、`host_os`、`host_arch`，以及安装根相对路径 `editor`、`cli`、可选 `player`。`build_id` 由同次发布为各二进制注入，同一 SemVer 的不同候选有各自的 ID。Hub 自动检查自身所在安装目录，并允许用户显式注册其他本机安装目录。启动前检查所需二进制存在且位于实际安装根。`me-editor`、`me-cli`、`me-player` 都提供无窗口的 `--engine-info`，输出上述版本、构建 ID、平台及二进制角色的 RON，注册及启动时据此核对安装描述。项目清单不参与确定可执行文件路径。

先筛选宿主平台与操作所需角色可用的安装，再匹配 SemVer 和清单中已填写的构建 ID。一个候选直接使用。多个候选时使用仍然匹配的已选安装，否则提示选择并在 Hub 用户状态中记忆。未锁构建的旧清单也遵守此规则。可用安装中没有匹配项时报告 `VersionMismatch`，显示工程要求和本地候选版本／构建 ID。没有可用安装或显式安装缺少所需程序时报告 `EngineUnavailable`。安装描述与二进制报告不一致时报告 `EngineIdentityMismatch`。显式选择的安装也执行版本匹配，工程清单保持原值。创建时使用用户选择的可用安装及其 CLI，生成的清单写入 CLI 自己的版本和构建 ID。

## 5. 启动参数、就绪和失败处理

| 目标 | Hub 进程契约 |
| --- | --- |
| Editor | `<editor> --project <绝对工程根> --scene <解析后的根内相对路径> --hub-result <绝对结果路径>`。`--project` 要求有效清单，省略 `--scene` 时由清单确定。旧 `--mscene` 仍用于无 `--project` 的启动，按原工作目录解析，与新参数 `--scene` 互斥。 |
| Player | `<player> --project <绝对工程根> --scene <解析后的根内相对路径> --hub-result <绝对结果路径>`。存在清单时先解析清单，显式 `--scene` 优先于清单默认场景。无清单时保留已有显式场景和 Demo 分支。存在清单但读取或场景解析失败时给出错误。 |

Hub 先读取清单、解析实际场景、匹配安装，再以绝对 EXE 路径和独立 argv 项创建子进程。进程工作目录固定为已解析工程根，项目路径和场景路径各为一个参数，无需拼接 shell 命令或手工写引号。Editor 按 `--project` 构造工程状态和资产挂载，Player 使用相同解析结果。清单的兼容回退路径由 Hub 先解析并传给子进程，子进程再次验证路径与工程根。显式场景覆盖清单只影响本次启动。Editor 或 Player 启用 `--hub-result` 时，在初始化工程前重新核对清单对自身版本和构建的要求，并在结果中返回自身构建身份，Hub 对照选中安装确认。

每次尝试在 Hub 状态目录的 `launches/<attempt_id>/` 创建独立结果路径及 stdout／stderr 日志。子进程在 `--hub-result` 指定文件原子发布一次 RON 结果，包括 `schema_version: 1`、PID、目标角色、引擎版本与构建 ID、规范化工程根和实际场景、`status: Ready` 或 `status: Failed`、可选错误码和消息。窗口 Editor 在工程挂载、场景打开且视口初始化后写 `Ready`，无窗口 Editor 在真实 RON 打开和首个编辑 tick 后写。Player 在实际场景及资源初始化、首帧提交后写，抓图模式在 PNG 写入成功后写。Hub 验证结果来自本次 PID、工程、目标、场景和构建。后台命令同时要求短生命周期子进程退出 `0`，再记最近访问。

| 失败 | Hub 行为 |
| --- | --- |
| 根路径丢失或无法读取 | 显示 `ProjectMissing` 或 `ProjectUnreadable`，保留最近条目。可重新定位或移除列表记录。 |
| 清单或场景丢失、损坏 | 区分 `ManifestMissing`、`InvalidManifest`、`StartupSceneMissing` 和 `SceneLoadFailed`，显示具体路径。版本预检与路径预检失败时不创建子进程。 |
| 版本不匹配或安装失效 | 使用 `VersionMismatch`、`EngineIdentityMismatch` 或 `EngineUnavailable`，提供本地安装选择。 |
| 进程无法创建、退出或超时 | 分别报告 `SpawnFailed`、`ExitedBeforeReady`、`StartupTimeout`，展示原始 OS 错误／退出码及日志位置。收到结构化失败时优先展示子进程错误。运行中的超时进程可继续等待，或由用户取消本次 Hub 启动后重试。 |

Hub 在创建或启动期间禁用同项目的重复请求。首次等待 `Ready` 最多 30 秒，后台测试可用独立入口缩短超时。失败不更新最近时间。项目数据与引擎注册配置保持可重试状态。`--hub-result` 只影响诊断和就绪报告，场景加载走生产入口。

## 6. 无窗口验收

### 当前基线快检

使用工作区当时的 Release 二进制，对新建的 `Hub 中文 工程` 运行 `me-cli new`、在工程根运行 `me-editor --nographics --mscene assets/scenes/Main.mscene.ron`，两项退出 `0`。Editor 指向不存在的 `缺失 场景.mscene.ron` 退出 `1`。从仓库目录给 Player 传工程绝对路径，显式 `--scene` 和省略 `--scene` 的 `320×180` 抓图均退出 `0`，日志分别记录 2 和 3 个 draw，PNG 哈希不同。源码确认后者走内置 Demo。将主场景复制为 `启动 场景.mscene.ron` 后，两端显式打开均退出 `0`，Player 的 PNG 与原工程场景逐字节相同。本地诊断产物位于 `tmp/docs-artifacts/task_5de7df7a/`。 [当前 Player 加载入口](../../crates/me-player/src/main.rs)

### 实现候选的命令和断言

用同一构建打包的 `me-hub.exe`、`me-cli.exe`、`me-editor.exe`、`me-player.exe` 及 `me-engine.ron` 验收。后台子命令的输入输出如下。`--state-dir <dir>` 设置隔离状态及日志根，`--headless` 为 Editor 使用 `--nographics`，为 Player 使用 `--headless-capture`，在本次启动目录写 `1280×720` 的 `capture.png`。命令输出 RON，含匹配的构建身份、项目路径、结果状态或错误码。无窗口命令成功时退出 `0`，参数错误为 `2`，工程或路径预检失败为 `3`，安装或版本失败为 `4`，启动及就绪失败为 `5`。

| 命令 | 验收入口 |
| --- | --- |
| `engine add <install-dir>` | 验证并登记本机安装。 |
| `project scan <dir>`、`project list` | 登记发现目录、刷新并列出候选和最近项目，包含缺失状态。 |
| `project add <dir-or-manifest>`、`project relocate <old-dir> <new-dir>` | 登记、去重和重新定位。 |
| `project new <dir> --template 2d\|3d --name <name> --engine <install-dir>` | 从安装运行 CLI 脚手架，读回工程并登记。 |
| `project open <dir> --target editor\|player [--engine <install-dir>] [--scene <relative>] [--headless]` | 解析、匹配、启动并返回 `Ready` 或错误。 |

在仓库根目录运行以下 PowerShell 7 命令，先将待测安装放入 `$pack` 对应目录。每次建立独立验收目录，从与工程无关的工作目录调用 Hub，验证工程根不受父进程位置影响。

```powershell
$proof = (New-Item -ItemType Directory -Force 'tmp/docs-artifacts/testing-batches/native-hub').FullName
$pack = (Resolve-Path -LiteralPath "$proof/install").Path
$run = (New-Item -ItemType Directory -Path (Join-Path $proof ([guid]::NewGuid().ToString('N')))).FullName
$hub = Join-Path $pack 'me-hub.exe'
$cli = Join-Path $pack 'me-cli.exe'
$state = Join-Path $run 'Hub 状态'
$projects = (New-Item -ItemType Directory -Path (Join-Path $run '本地 工程')).FullName
$canvas = Join-Path $projects '互动 UI 工程'
$world = Join-Path $projects 'Basic 3D 工程'
$existing = Join-Path $projects '外部 已有工程'
$manifest = Join-Path $existing 'meproject.ron'
$missingScene = 'assets/scenes/缺失 场景.mscene.ron'
function Invoke-Hub {
    param([string[]]$Arguments, [int]$Expected = 0, [string]$Match = '')
    $output = & $hub --state-dir $state @Arguments 2>&1
    $code = $LASTEXITCODE
    $message = $output | Out-String
    @("exit=$code", $message) | Add-Content -LiteralPath "$run/hub.log" -Encoding utf8
    if ($code -ne $Expected -or ($Match -and $message -notmatch $Match)) {
        throw "Unexpected Hub exit $code or missing '$Match': $message"
    }
}
Get-ChildItem -LiteralPath $pack -File -Filter 'me-*.exe' | Get-FileHash -Algorithm SHA256
Push-Location -LiteralPath $run
try {
    Invoke-Hub -Arguments @('engine','add',$pack)
    Invoke-Hub -Arguments @('project','new',$canvas,'--template','2d','--name','互动 UI','--engine',$pack)
    Invoke-Hub -Arguments @('project','new',$world,'--template','3d','--name','基础 3D','--engine',$pack)
    Invoke-Hub -Arguments @('project','new',$world,'--template','3d','--name','覆盖检查','--engine',$pack) -Expected 3 -Match 'DestinationExists'
    & $cli new $existing
    if ($LASTEXITCODE -ne 0) { throw 'External scaffold failed' }
    $before = (Get-FileHash -LiteralPath $manifest).Hash
    Invoke-Hub -Arguments @('project','scan',$projects) -Match '外部 已有工程'
    Invoke-Hub -Arguments @('project','add',$manifest)
    Invoke-Hub -Arguments @('project','add',$existing)
    Invoke-Hub -Arguments @('project','open',$canvas,'--target','editor','--headless') -Match 'Ready'
    Invoke-Hub -Arguments @('project','open',$canvas,'--target','player','--headless') -Match 'Ready'
    Invoke-Hub -Arguments @('project','open',$world,'--target','editor','--headless') -Match 'Ready'
    Invoke-Hub -Arguments @('project','open',$world,'--target','player','--headless') -Match 'Ready'
    Invoke-Hub -Arguments @('project','open',$existing,'--target','editor','--headless') -Match 'Ready'
    Invoke-Hub -Arguments @('project','open',$existing,'--target','editor','--headless') -Match 'Ready'
    if ((Get-FileHash -LiteralPath $manifest).Hash -ne $before) { throw 'Import or open modified the manifest' }
    Invoke-Hub -Arguments @('project','open',$existing,'--target','editor','--scene',$missingScene,'--headless') -Expected 3 -Match 'StartupSceneMissing'
    $originalManifest = Get-Content -Raw -Encoding utf8 -LiteralPath $manifest
    Set-Content -Encoding utf8NoBOM -LiteralPath $manifest -Value ($originalManifest -replace 'engine_version:\s*"[^"]+"', 'engine_version: "99.0.0"')
    Invoke-Hub -Arguments @('project','open',$existing,'--target','editor','--headless') -Expected 4 -Match 'VersionMismatch'
    $moved = Join-Path $projects '迁移 后的 UI 工程'
    Move-Item -LiteralPath $canvas -Destination $moved
    Invoke-Hub -Arguments @('project','list') -Match 'ProjectMissing'
    Invoke-Hub -Arguments @('project','relocate',$canvas,$moved)
    Invoke-Hub -Arguments @('project','open',$moved,'--target','editor','--headless') -Match 'Ready'
} finally {
    Pop-Location
}
```

| 补充断言 | 预期结果 |
| --- | --- |
| 创建、导入和重开 | 两种模板有有效 `meproject.ron`、主场景、场景侧车和脚本。2D 的四组图片及侧车完整，场景引用匹配各自的新 GUID。外部工程只登记一次。两次打开均收到子进程的 `Ready`，最近时间前进。创建失败前后目标目录原文件哈希一致。 |
| 实际启动与 Unicode | 在独立结果目录核对 Editor 和 Player 的 PID、工程根、实际场景和构建 ID。Player 2D 抓图保留 MVP HUD 首帧，在相同项目上另用 `--simulate-click 640,666` 验证计数到 1。3D 抓图含地面与立方体。把临时工程的主场景和侧车成对改名为 `启动 场景.mscene.ron` 并更新清单，在同一流程重开，结果回报中文场景路径。只有一次场景覆盖时，清单哈希保持原值。 |
| 旧清单与版本 | 为隔离验收复制一个 v2 RON 场景，编写四字段旧清单。以平铺布局分别测试 `scenes/Main.mscene.ron`、`assets/scenes/Main.mscene.ron`，两者均解析到真实文件。旧版无 `engine_build` 时允许唯一同版本安装。另以两个同版本、不同构建 ID 的安装做定向匹配测试，验证精确选择、未锁版本提示选择、指定错误构建时阻断，以及实际二进制与描述文件不一致时拒绝。 |
| 缺失、加载失败和超时 | 对启动前的缺场景和版本不匹配，断言未启动 Editor／Player 工程进程且最近时间保持。把隔离副本的场景改为损坏 RON，保留文件名以通过路径预检，实际 Editor 报 `SceneLoadFailed`。用进程层测试替身重放创建失败、非零退出且无结果、超过期限未就绪，验证状态码、日志路径、可重试和最近时间。恢复一个可用安装后重试成功。 |
| 路径和状态安全 | 后台覆盖大小写或 junction 指向同一工程的去重、根外场景链接的拒绝、两个同时创建的请求只成功一个。采用已登记工程路径的缺失与重新定位流程，验证原列表项恢复并成功加载，源清单、场景和侧车哈希一致。 |

实现任务将候选提交、二进制哈希、实际命令、退出码、结果文件和抓图目录登记到测试台账。上述输出均保存在 `tmp/docs-artifacts/`。 [批次记录](../testing-batches.md)
