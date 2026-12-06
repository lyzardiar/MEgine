# task_7eeea119 · Editor 约 2 FPS 复现首报

原桌面约 2 FPS 尚未验证，首个掉帧操作和受影响视口仍未知。Scene 编辑态和 Game 运行态的桌面性能签收保持挂起。首报复用了两份已冻结的 Release，完成同机、同默认场景的后台对照。

## 候选与环境

QA 执行前工作树 `98757a0cc26f7069bbdc9a7b5f658ddc234dadd3`，`git status --porcelain=v1 --untracked-files=all` 无输出。两份候选为 Windows x64 MSVC、`--release --locked --offline` 构建。核验清单内的完整源码 SHA 与 Git tree、运行前后的 EXE SHA-256 均一致。候选目录相对于主工作区 `G:/work/github/MEgine`。

| 候选与源码完整 SHA | `me-editor.exe` SHA-256 | 构建来源 |
| --- | --- | --- |
| `tmp/shared-release-candidates/98757a0/` · `98757a0cc26f7069bbdc9a7b5f658ddc234dadd3` | `b9899cafedbc5abcb38485c1337d125faa44999d4925eea93b803f59afa87996` | Git tree `8e19b434c6e49eb17689c4a10f1f2375d6d303ae`，清单未记录构建时的工作树状态。 |
| `tmp/shared-release-candidates/2dcbdcd/` · `2dcbdcd87ed46c91afb3acb3cd4c88a393360ae8` | `55f2a26105becd31941616882729a5867ea619fc290554053283d277de0c5bac` | Git tree `6091c3a63255a3f11d5ba8b46e8f36538d5dfc1e`，主程序单 `task_799ce97b` 回执记为干净来源。 |

两份候选实际选择 AMD Radeon RX 6800 XT（Vendor `0x1002`、Device `0x73BF`），后端 Vulkan，GPU 日志为 AMD proprietary driver `26.11.2`，系统驱动版本 `32.0.21045.29003`。两份候选均待核验原场景的桌面性能基线资格。老板实测 EXE 的配置、源码指纹、工作树及实际 GPU 后端待核对。

## 已执行的后台对照

从本任务工作树根运行冻结 EXE，设置 `RUST_LOG=me_gpu=info`。两份候选按相同参数交替执行。抓帧使用内置默认场景、默认画质和 1600×900 物理渲染目标。

| 两份 EXE 分别执行的参数 | `98757a0` | `2dcbdcd` |
| --- | --- | --- |
| `--nographics --capture-editor <scene.png> --width 1600 --height 900` | 退出 `0` | 退出 `0`，与 `98757a0` 的 Scene PNG SHA-256 相同 |
| `--nographics --capture-editor <game.png> --width 1600 --height 900 --game-tab --playing` | 退出 `0` | 退出 `0`，两份 Game PNG 指纹不同，未作画面对比判定 |
| `--nographics --verify-m3`，各三次 | `101` × 3 | `101` × 3 |

`--verify-m3` 实际输出 `resource does not exist: <Enable the debug feature to see the name>`。主程序回溯将其定位到独立 10,000 实体 Play/Stop 夹具缺少 `CanvasRuntime`。程序提交 `edf14e856177f90dcc4844d2d58d236e1f49f163` 修复探针夹具，当前对照的两份冻结 EXE 均早于该提交。

- **CPU**：记录了离屏命令的总进程时间，覆盖初始化、运行和退出。旧 M3 探针在打印帧耗时前退出。桌面启动和稳态的逐帧 CPU 时间尚未采集。
- **GPU**：日志确认实际适配器、驱动和后端。桌面逐帧 GPU 忙碌时间、队列及等待归因尚未采集。
- **Present**：`crates/me-editor/src/main.rs` 的桌面路径使用 surface acquire 和 `present`。本轮离屏路径未经过该交换链。Scene/Game 的桌面 Present FPS、逐帧时间和 p50／p95 均未测。主程序回执指出状态栏忽略 `>=500 ms` 的帧间隔，桌面对照需以外部逐帧采样为准。

原始参数、退出码、驱动、候选清单指纹见 `tmp/docs-artifacts/task_7eeea119/run.json`，SHA-256 为 `bd6969a01a7e27fa8ed1940904464d6516bd0332dd89d71fa47924a08cf57f84`。各轮 stdout、stderr 和 4 张 PNG 位于同一目录。25 个原始文件已逐项校验并保留在主工作区 `G:/work/github/MEgine/tmp/docs-artifacts/task_7eeea119/`，可在任务工作树回收后访问。

## 原桌面对照待补

- 缺失输入：老板故障 EXE 或可访问路径、源码 SHA 和构建时工作树、Debug／Release、完整命令与工作目录、工程和场景快照、触发顺序、原始症状对应的操作和视口、窗口客户区尺寸、显示缩放、画质和焦点状态。最近桌面实测正常的冻结候选及其原始回执也待确认。首报发出时本机可核对的 Editor 进程为 Hub 的 `--engine-info` 查询。
- 原场景取得后，两份制品先复算 SHA-256，在原机器上固定工程快照、场景、客户区物理尺寸、显示器与 DPI、画质、焦点、后台负载和采样设置。由原操作方重复同一序列并标记操作时间，顺序为启动到首帧、Scene 编辑态稳态、按原动作触发、Play 后 Game 稳态。QA 可对现有桌面会话后台采集，Windows WPR 已确认提供 `CPU`、`GPU`、`DesktopComposition` 配置。Present 应按 Editor PID 和主交换链保留逐帧 CSV 或可解码 ETL，同步保存 CPU、GPU 与操作标记。建议每段稳态至少 30 秒、两制品交替各三轮，启动窗口单列，逐段汇报 Present FPS、逐帧时间 p50／p95 和首个异常操作。
- 桌面验收需由原操作方提供输入并保留或重现前台会话。当前 Agent 的运行权限限定为后台、无头和离屏，原桌面操作与显示交换链取证无法从本轮产物补齐。后续恢复候选 `task_995926b9` 复用上述原场景与同一采样方式。
