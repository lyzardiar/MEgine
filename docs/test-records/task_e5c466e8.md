# task_e5c466e8 第 3 轮共享 Release 候选

## 冻结与构建输入

- 从提交 `b13f91f7b28d95376fdb42bf5d0a799d66a9a2af` 的干净托管工作树构建。该提交等于启动时查询的远端 `rewrite/v2`，tree 为 `3ef57bc821d117a1e5d3b3ae904f2a3eda7bf572`。排队期间主干经文档合入 `7767f76` 又推进到含渲染纹理变更的 `c8f74b2`，本批固定原提交。
- 已扫描共享清单。旧候选 `14c7e3c`、`3c8c9e6` 与本批 Cargo.lock 相同，`crates/` 分别有 226、192 个路径差异。共享目录无匹配源码的候选。
- Windows `x86_64-pc-windows-msvc`，Cargo 1.100.1（`3acc79c0c`），rustc 1.100.1（`20ddd0171`），Release 默认特性、锁文件、离线构建，复用受管 `G:/work/github/MEgine/target`。Cargo.lock SHA-256 为 `99bfb8ba5c861735d036624d34deee80ba6cba4cd899a5c0d5214b3a25f69cb3`。
- 执行一次 `cargo build --release --locked --offline -p me-editor -p me-player -p me-cli --bins --message-format=short`，退出 `0`。Cargo 记录耗时 12m 20s，最终 5 条未使用代码告警。清单记录 Cargo.toml 指纹、工具链和构建退出码。复制冻结前后及复核时，三份二进制 SHA-256 一致。
- 工作目录和路径基准为 `G:/work/github/MEgine`。候选 `C = tmp/shared-release-candidates/b13f91f`，证据 `E = tmp/docs-artifacts/task_e5c466e8`。清单 `C/candidate.json` SHA-256 为 `1620d866c9c9b16bd57959fb0c6e4050c7c0a72a10df1adb67b4dccb8225c17f`。原始证据含 `E/build.log`、`E/build.exit`、`E/input-fingerprints.json`（26 个构建及验收输入）和 `E/probe.ps1`。

| 产物 | 字节 | SHA-256 |
| --- | ---: | --- |
| `C/me-editor.exe` | 101779968 | `df7849b4ba141de00a648d990b6629b0d2dec6ebb1b2cc0d337cf62e23c5a039` |
| `C/me-player.exe` | 62788608 | `1690de2212bde912a467a0987ffb7f82b498f043d694c4ba105b3764ea820099` |
| `C/me-cli.exe` | 49491456 | `3970d509630b3810d1a9c05cdf21b8283ae064243c3d4bcffa262db4c64b28a3` |

## 实际纳入的验收任务

下列远端送审提交均经 `git merge-base --is-ancestor <SHA> b13f91f` 验证，退出 `0`。

| 任务 | 送审提交 | 主干合入 |
| --- | --- | --- |
| task_1bff877e 拖放归档、输入与作者入口 | `50adf632aa8501ef9d90f927fba035caa0c65a99` | `3a83f7a` |
| task_1a94f7a2 拖放双分辨率夹具 | `e4d89d8701b5522bd3212e5b13ff8ece283d0dea` | `0a8a950` |
| task_a3cddf3a 混合树固定步夹具 | `f605fced9dd6c33495366ef33636653b23d78210` | `4ea09e7` |
| task_355c47ae 混合树 Motion、Cook 与双端取证 | `3913a025b637ff0be5e13107067737c4dec704f8` | `6da32a0` |
| task_3c07d3e9 混合树逐步对账 | `602a382eac418db030bd572c1737a6ad3f8cdffa` | `b13f91f` |
| task_75f7585a 场景叠加发布入口 | `df86e491a7ae1af1c5055b0516f94cd4633f5eef` | `fe38c95` |

## 入口检查与交接

所有运行采用无头或离屏入口。复现时在候选源码工作树执行，`C` 与 `E` 使用上述共享绝对路径。每条驱动命令和退出码分别留在 `E/*.command.txt` 和 `E/*.exit`。

### Canvas 拖放 · task_d4f324bc

- Editor 命令为 `& "$C/me-editor.exe" --nographics --verify-canvas-drag-drop "$E/dd-editor"`。离屏 worker 写出两尺寸 DD-01～05 日志、DD-06 归档及 DD-07 二次 Play 证据。worker 报告挂载、Undo/Redo、徽标、200 px Inspector 及 DD-06/07 通过。DD-06 二次 RON 保存 SHA-256 为 `d2d5c61d941e46c852c7a462c1d5de5c1f6d8f1b6c29860e386faa4212c6e064`。
- **Editor DD-01 失败，进程退出 1**。双尺寸 DD-01 日志中 `drag-begin: source="Source_Potion" channel="item" tag="hp_potion" qty=3 count=0`，验证器要求 `count=1`，首个离散断言即失败。证据为 `E/dd-editor.log`、`E/dd-editor/dd01-*.log`。DD-01～07 总验收仍需复验。
- **Player DD-04.9 失败，两次进程均退出 0**。运行 `& "$C/me-player.exe" --project . --scene assets/canvas-drag-drop/scenes/Main.mscene.ron --width <W> --height <H> --frames 0 --canvas-event-script "assets/canvas-drag-drop/repros/dd04-<SIZE>.ron" --headless-capture "$E/dd04-player-<SIZE>.png"`。尺寸分别为 1280×720（720p）和 960×540（540p）。第 9 步收到 `Fixture:DespawnRequested(#103)`，`Source_TempScroll` 仍存在、幽灵仍显示，第 11 步发生 `Bag.Drop` 与 `DragEnd(Committed)`。Editor 对应步骤记录 `DragAbort(<despawned>)`、`SuppressedUntilRelease` 与幽灵消失。证据为 `E/dd04-player-*.log` 和 `E/dd-editor/dd04-*.log`。两端 Trace 已出现差异，DD-08 全矩阵验收由下游继续。
- 已知固定步 Tab 失败沿用前置实测。命令 `cargo test --locked -q -p me-editor game_canvas_focus_step_advances_repeat_once_by_fixed_dt` 在主干 `d7ee032` 与送审 `8c77a32` 均退出 101，固定步之前的输入清理移除了 Tab 持有和按下边沿。原始对照在 [task_1bff877e.md](task_1bff877e.md#L47)。

### Animator 二维方向混合树 · task_54e7af1f

- `python -B scripts/test-verify-animator-blend-tree-2d.py` 退出 0，26 项通过。
- 使用冻结 Editor `--nographics --project . --scene <Scene> --verify-animator-blend-tree-2d-directional "$E/anim-editor"` 和冻结 Player `--nographics --project . --scene <Scene> --animator-blend-tree-2d-directional-trace "$E/anim-player"`，其中 `Scene = assets/animator-blend-tree-2d-directional/scenes/BlendTree.mscene.ron`。均退出 0，各输出 5 份、20 步。执行 `python -B scripts/verify-animator-blend-tree-2d.py "$E/anim-editor" "$E/anim-player" --identities scripts/animator-blend-tree-2d-directional-identities.json --upstream-samples`，退出 0，逐端真值及双端一致性均通过。证据为 `E/anim-reconcile-smoke.log` 和双端 trace 目录。
- 完整入口还需分别传入 `NoCenter`、`TwoDirections`、`MissingTracks`、`Transition`、`ExitCutoff`、`Interrupt` 六份场景，沿用相同输出目录。签收批注写每端 10 份／58 步，冻结源码中 `scripts/verify-animator-blend-tree-2d.py` 的 `native_cases()` 实际要求 11 份／58 步。按源码枚举保留全部用例，正式首次和独立复跑、Cook 的隔离 VFS、旧 Animator 对照与视觉走查待下游执行，`Cook` 场景属于独立入口。

### 场景叠加 · task_d451ba5c

- `python -B scripts/test-verify-additive-scene.py` 退出 0，6 项通过，覆盖包内场景身份、错误 GUID、诊断与故障隔离副本。
- 两端均执行 `& "$C/<me-editor 或 me-player>.exe" --nographics --verify-additive-scene <输出目录>`，退出 0。随后执行 `python -B scripts/verify-additive-scene.py --reconcile "$E/additive-editor/verification.json" "$E/additive-author/verification.json"`，退出 0，作者 RON 两端 A1～A5 各 27 步通过。Editor 回执 SHA-256 为 `0c8b53180718d0a16b36fb7b2fc9e59f8b91f5893a6d2fe7ba3a67a66a9bf41f`，Player 回执 SHA-256 为 `e0bb232eb61e0c617fc936f1de945308fd9c5caf1f3423cd643db1cda3293cf6`。
- `& "$C/me-player.exe" --nographics --prepare-additive-package-fixture "$E/additive-input"` 退出 0，生成六个作者 RON 场景及素材。
- `crew-build -- "$C/me-cli.exe" build "$E/additive-input/sandbox" --target windows --out "$E/additive-package"` 退出 0，含 6 个 BIN 场景及 6 张纹理。包内 Player 的 SHA-256 与冻结候选一致，`build-manifest.ron` SHA-256 为 `22738e196a990e23bc468f01faa4f7196dbbd8fc2c74156f55fec1ea38cfaa75`。
- `python -B scripts/verify-additive-scene.py --package "$E/additive-package" --output "$E/additive-validation"` 退出 0，包内 Player 退出 0，A1～A5 共 27 步通过。包内测试只复制已 Cook 的包、注入故障并执行无头 Player，故取消待执行的编译队列项后直接运行，队列退出与实际运行分别留在 `E/additive-package.exit` 和 `E/additive-runtime.exit`。验证后复算原包 42 个文件指纹，全部一致。发布回执 SHA-256 为 `427301c14fbcd5e39fc56c0329db2c9bcb9f94c1764907df7c9f88a01a2afa8a`，汇总 SHA-256 为 `5f800def39f8bc2614b789308dc83158be2bd5f9fae66d72e774ba0df13eeab3`。原包和汇总可由下游直接复用，补验受影响的作者探针。

### 下游复用

`task_d4f324bc`、`task_54e7af1f`、`task_d451ba5c` 及后续 `task_56a2173a`、`task_888034f9` 均以 `C/candidate.json` 为入口，在 `b13f91f` 验收输入上复算三端指纹并直接运行冻结二进制。三单共享一次 Release 构建。各自保留专项结果，拖放失败退回原程序单 `task_1bff877e`，修复后定向复验。

构建和运行入口检查覆盖 Editor、Player、CLI 及其三线共享依赖。脚本自测共 32 项。提交门禁架构检查 26 个 crate 通过，有 45 条软上限告警，资产侧车检查 118 项、0 错误。暂未执行全仓 Rust 测试，固定步 Tab 使用上述历史对照，专项矩阵使用同一冻结候选继续验证。
