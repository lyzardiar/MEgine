# task_4b6a80c0｜Cocos Creator 3.8.5 真实工程验收

首期验收未全通过。真实工程识别、只读回放、预览像素、版本阻断和原生启动实测通过。发现一处原生目录选择器提示错误，部分 UI 子项缺少运行证据。验收依据为 [首期规格 §5](../designs/external-project-adapters.md#5-真实工程基准与验收) 和 [UE §6](../designs/external-project-adapters-ue.md#6-验收用例)。

## 候选和源工程

| 项目 | 实际值 |
| --- | --- |
| 冻结源码 | `7561a2324d8dd9905fbd1a804b997a5af9d417c1`，与验收开始时的 `origin/rewrite/v2` 一致，包含已签收的 CC-I `1f972fe41d0ecf38f89b50a374eb5c6b7fbb31a1` |
| 构建配置 | Windows `x86_64-pc-windows-msvc`、Release、默认特性。复用 `G:/work/github/MEgine/target/`。原冻结清单无精确匹配，本次只构建一份 Editor |
| Cargo.lock SHA-256 | `99377ccc077b0836254c04f5b22a7d02ba42d7a3974284d2d022f40fc7a33cc3` |
| 冻结清单 | `tmp/shared-release-candidates/7561a23/candidate.json`，SHA-256 `c277c571c5d13c1d4175e4963aab98ec1d111fb62f1328d3a7d551fbbbfbb4cf` |
| Editor | `tmp/shared-release-candidates/7561a23/me-editor.exe`，SHA-256 `602b3641faf422d900135a91d74adcc1eb7eba0abe8f1ed9a5c578cac04aa3e1` |
| 实测工程 | `fixtures/external-projects/Cocos385ReadOnlyDemo/`。`package.json → creator.version` 实测为 `3.8.5`，12 个规格源文件逐个匹配 Creator 保存原件 |
| Creator 保存原件 | `G:/work/github/MEgine/tmp/docs-artifacts/task_3873fb60/source/Cocos385ReadOnlyDemo/`，保存场景 UUID `1b838a2a-3512-4b8e-826c-fd28399a63d8` |
| 规格源清单 | 12 文件，SHA-256 `1c9a60d24233c0477feaedf30cb9f83b48bd1ab45967f98bd64ca37abcad7784` |
| 完整目录清单 | 含 `.gitattributes` 共 13 文件，前后 SHA-256 均为 `3f915f3f0aab907aecf0fa1eb8d2ccbfaf1433aca8cbdd232f85142ae9bfc78d`。实测新增 0、删除 0、内容变化 0 |

## 验收实测

回放通过 `File → Open Project…` 启用适配器并打开夹具，读取工程树、场景和引用，预览、刷新、导出、关闭及切回原生工程。独立脚本在整组操作前后检查文件清单与逐文件 SHA-256。实际路径、版本副本和原生启动命令见 `source-delta.json` 与候选回放目录。

工程树含 `assets/Main.scene`、`assets/Tile.png`、`assets/DemoMarker.ts`。回放校验 `Canvas/ParentSprite/ChildSprite` 的父子关系，父、子局部位置分别为 `(-64,32,0)`、`(128,-64,0)`，子世界位置为 `(224,88,0)`。父、子精灵均绘出，源场景的 `_spriteFrame` 指向 `Tile.png` 子资产 `282446ac-f4bc-495e-853f-dd5475b3fb43@f9941`。`DemoMarker.target` 可追踪到子节点，刷新后子节点 ID 稳定。脚本和 `cc.BlockInputEvents` 各有一条诊断，未生成脚本标记。

Creator 对照来自 Edge Headless `158.0.4370.61`、WebGL/ANGLE Vulkan SwiftShader。MEgine 使用离屏 CPU RGBA8 sRGB，`320×240`、DPR `1`。基准和缺失变体的三点最大通道差均为 `0 LSB`，可对照的精灵边界差均为 `0 px`。缺失时父精灵保留，子中心为规格清屏色 `(16,24,40,255)`。恢复 UUID 后帧指纹回到基准。

| 用例 | 判定和依据 |
| --- | --- |
| EXT-01 | 通过。真实工程版本、保存 UUID、12 个源文件及场景／图片／脚本树一致。 |
| EXT-02 | 通过。读取首页、层级和引用，刷新使旧代失效，关闭使旧句柄失效。取消打开、刷新时禁用、删除副本场景和源哈希复核通过。 |
| EXT-03 | 通过。层级、变换、脚本节点引用和刷新稳定 ID 通过运行断言。源场景参考数据通过夹具检查。 |
| EXT-04 | 通过。三点、两个基准精灵边界及渲染后端有证据，实际偏差为零。 |
| EXT-05 | 通过。初始禁用读取 0，启用后可打开，会话中禁用清除会话。定向测试验证启用和禁用状态跨注册表重建保留，以及失败保存保留旧状态。 |
| EXT-06 | 通过。缺失、空、非字符串、`unknown` 共 4 项未知，其他 3 项版本不支持，各报告字段和原值，发布会话数 0。 |
| EXT-07 | 通过。唯一新增 `ChildSprite._spriteFrame` 的 `ASSET_MISSING`，其余诊断、父精灵、清屏探针和恢复帧均符合规格。 |
| EXT-08 | 通过。`SCRIPT_UNSUPPORTED` 和 `COMPONENT_UNSUPPORTED` 各一次，保留原始类型及静态引用，脚本标记不存在。 |
| EXT-09 | 回放和定向测试通过。验证失败刷新保留旧代、重试、删除场景、输入变化检测、Windows junction 边界、重复 UUID、对象引用、层级坏边和上限。`LIMIT_EXCEEDED` 标记报告不完整由代码核对确认。 |

| 用例 | 已验证行为与覆盖缺口 |
| --- | --- |
| EXT-U01 | 初始显示设置、零读取及启用后可选路径通过。重启偏好与写入失败通过定向测试覆盖。重试提示未做 UI 回放。 |
| EXT-U02 | 回放通过打开忙碌取消、刷新时直接禁用。两种在途状态下的禁用确认与取消确认未做 UI 回放。 |
| EXT-U03 | 编辑器路径框的 `Esc` 和忙碌取消通过，`Esc` 焦点回到 `File`。含中文和空格的工程副本实际可打开。Windows `IFileDialog` 的取消、`Esc`、确认回传未实测。 |
| EXT-U04 | 真实工程首帧、树、脚本定位和选定写操作快捷键回放通过，保留原生草稿、选择和事务栈。完整快捷键矩阵及首次发布次数缺少独立计数。 |
| EXT-U05 | 双匹配等待选择由定向测试覆盖。空目录、单标记、坏 JSON 与 I/O 错误的完整 UI 提示矩阵未执行。 |
| EXT-U06 | 七个版本阻断报告实测通过。均含原值、支持版本与字段，未发布会话。阻断态 UI 未逐项回放。 |
| EXT-U07 | 基准帧和 `Partial preview` 语义通过。无相机的 `UNAVAILABLE` 与旧帧清除未做 UI 回放。 |
| EXT-U08 | 缺失 UUID、像素回退、恢复基准帧通过。缺失诊断 `Locate` 和修复后的同会话 UI 刷新未回放。 |
| EXT-U09 | `DemoMarker` 的 `Locate`、原始类型与目标引用通过，统计去重及标记文件检查通过。未单独回放 `cc.BlockInputEvents` 的 `Locate`。 |
| EXT-U10 | 失败刷新保留旧代、稳定 ID 和删除场景通过。界面过期标记、重试、整组切换、清除选择与帧未完整回放。 |
| EXT-U11 | 完整导出、拒绝源内目标、报告相对路径和源零变化通过。未遍历 UI 筛选及取消导出。 |
| EXT-U12 | **提示错误。** 通过回放验证拒绝错误目录及恢复当前原生草稿，冻结 Editor 原生启动收到 `Ready`。跨原生工程未保存确认、各外部状态切换及 Hub 实际派生进程未执行。 |
| EXT-U13 | 三档窗口的主要控件边界、200 px 侧栏的诊断定位及 880 px File 菜单离屏检查通过。完整键盘焦点序列、复制和全部控件裁切未执行。 |

### P2｜EXT-U12 原生工程清单提示错误

复现路径为 `File → Open Project… → Open MEgine Project…`。原生路径框提示用户找 `megine.project.json`。规格和实际预检要求根目录含 `meproject.ron`。将 `assets/canvas-image-alpha-hit/meproject.ron` 以提示中的文件名复制到独立目录 `release-replay/native-wrong-manifest-name/`，使用冻结 Editor 的 `--project <该目录> --hub-result <绝对回执路径> --nographics` 启动，实测退出 `1`，`native-wrong-manifest-name.ron` 返回 `ManifestMissing`。代码核对命令为 `rg -n 'megine\.project\.json|meproject\.ron' crates/me-editor/src/external_project_ui/view/dialogs.rs crates/me-project/src/paths.rs docs/designs/native-hub-project-launch.md`。提示定义在 `crates/me-editor/src/external_project_ui/view/dialogs.rs:104`。同一候选实际加载正确原生工程的 `assets/scenes/Overlay.mscene.ron` 成功。

## 执行命令及证据入口

证据相对路径均以主工作区 `G:/work/github/MEgine` 为根。回放从候选源码检出根运行，输出选择新的目录。

| 命令 | 退出与证据 |
| --- | --- |
| `cargo build --locked --release -p me-editor --bin me-editor --message-format=short` | `0`。受管编译和链接 11 分 11 秒，日志 `tmp/docs-artifacts/task_4b6a80c0/build-release.log` |
| `python -B scripts/verify-cocos385-fixture.py` | `0`。12 源文件和场景、资产、脚本引用清单，见 `tmp/docs-artifacts/task_4b6a80c0/fixture-manifest.log` |
| `me-editor.exe --verify-external-project-adapters <新证据目录> --nographics` | `0`。冻结 Editor 回放主入口，输出 `release-replay/external-f292a822bb39642d932f40d85687fc8f/summary.json`。SHA-256 `7564a631ee2a6c167d035673e0c1b3ef0d27df94404050f995d9b3fa631f832c` |
| `me-editor.exe --project <工程根> --hub-result <绝对回执路径> --nographics` | 原生样例 `0 / Ready`，传入 Creator 工程及仅有错误清单文件名的目录均为 `1 / ManifestMissing`。见 `release-replay/native-ready.ron`、`native-reject-creator.ron` 和 `native-wrong-manifest-name.ron` |
| `me-editor.exe --nographics --capture-editor <PNG> --open-menu file --submenu file-open-project --width 880 --height 640` | `0`。Vulkan 离屏渲染，复核原生打开和外部适配器入口。见 `release-replay/file-open-menu-880.png` |
| `cargo test --locked -q -p me-editor external_projects:: -- --nocapture` | `0`，14 通过、0 失败、435 按范围过滤。证据为 `tmp/docs-artifacts/task_4b6a80c0/` 下的 `external-unit.log` 和 `debug-test-summary.json` |

视觉走查入口为 `tmp/docs-artifacts/task_4b6a80c0/release-replay/`。其中 `creator-*-preview.png` 是规格锁定的 Creator 帧，`megine-*-hash-matched.png` 是由逐像素内容重建并与候选实测 RGBA8 哈希完全匹配的帧。`preview-comparison.json` 存探针和边界，`source-before.sha256`、`source-after.sha256`、`source-delta.json` 存源文件证据。汇总 `evidence-index.json` SHA-256 为 `150939a2e48557350b66d363472bf381a85a3827e1c2ae72ec17391fa2d14467`。

可复用完整脚本 `tmp/docs-artifacts/task_4b6a80c0/verify-release.py`，依赖 Pillow，以 `--candidate <绝对 candidate.json 路径> --creator-evidence <task_3873fb60 证据根> --out <新目录>` 调用。候选检出应处于 `7561a23`。本任务仅提交本分片。
