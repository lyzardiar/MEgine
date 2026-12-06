# task_799ce97b · Editor 约 2 FPS 排查

## 变更与当前判定

- `crates/me-editor/src/headless.rs` 修复 `--verify-m3` 的 10,000 实体 Play/Stop 夹具。旧夹具只注册 Core 和 Scene，进入 Play 时在 `scene_ops.rs` 请求未安装的 `CanvasRuntime`，导致整个基准以 101 退出。新夹具复用正式 Editor shell 的插件初始化，使用独立 Editor 状态，并断言 Enter/Exit 都完成。
- 默认场景的 30 帧离屏合成在 Play/Stop 夹具之前输出结果，分列 UI 构建与绘制数据收集、场景提取、CPU 渲染提交的平均耗时，以及最后一次 GPU 队列排空耗时。排空耗时是批末等待，真实桌面 GPU 逐帧耗时需另行采样。
- 原桌面约 2 FPS 尚无复现数据。QA 的 `task_7eeea119`（fps-repro）已提交默认场景离屏对照，仍缺原桌面复现输入与逐帧采样。本单当前修复范围为离屏基准。

## 构建与离屏复现

基线工作树为 `98757a0cc26f7069bbdc9a7b5f658ddc234dadd3`。共享 `target/release/me-editor.exe` 与 `tmp/shared-release-candidates/2dcbdcd/me-editor.exe` 都是 SHA-256 `55f2a26105becd31941616882729a5867ea619fc290554053283d277de0c5bac`。冻结清单指向干净来源 `2dcbdcd87ed46c91afb3acb3cd4c88a393360ae8`、Windows x64 锁定 Release，清单 SHA-256 为 `65edb605082f96b24fed7034e04a078f28d1fc0ef06fabbca34c0e8c8b81c2e2`。原共享 Debug 的 SHA-256 为 `d62a886444335e3535f6b410b64a458ce65405cf102dd2cac5ee49677a9697bd`，回溯中的编译路径为 `task_f647bf3c`，未找到对应的冻结清单。

以下二进制路径和证据目录以主工作区 `G:/work/github/MEgine` 为根。运行前设置 `RUST_LOG=me_gpu=info`。离屏日志记录实际适配器 AMD Radeon RX 6800 XT、Vulkan、AMD proprietary driver 26.11.2；Windows 列出的 AMD 驱动版本为 32.0.21045.29003。

| 实际命令 | 退出码与结果 | 原始证据 |
| --- | --- | --- |
| `target/release/me-editor.exe --nographics --verify-m3` | 101，Play 夹具缺少资源 | `tmp/docs-artifacts/task_799ce97b/release.log` |
| `tmp/shared-release-candidates/2dcbdcd/me-editor.exe --nographics --verify-m3` | 101 × 3，总进程耗时分别为 2934、2901、2909 ms，运行前后指纹一致 | `tmp/docs-artifacts/task_799ce97b/frozen-release.log` |
| `target/debug/me-editor.exe --nographics --verify-m3`，另以 `RUST_BACKTRACE=1` 复跑 | 101 × 2，回溯确认 `enter_play_mode_dispatching` 的 `CanvasRuntime` 访问失败 | `tmp/docs-artifacts/task_799ce97b/debug.log`、`debug-backtrace.log` |
| `git diff --check` | 0，无空白错误 | Git 差异检查 |

## 探针修复定向验证

原排队进程在上一轮结束后已不存在，旧日志无退出码，本轮在同一受管队列重提单包 Debug，复用共享 `target/`。构建输入为干净的托管工作树 `5520aa50ce3081126ea2c3e09706aa045a68b2b1`，Git tree `f00e6a1dae3307d8654caab5e7314ccbe9e24e30`。Cargo 的 `compiler-artifact` 指向本任务的 `crates/me-editor/Cargo.toml`，记录 `fresh=false`、`opt_level=0`、`debug_assertions=true` 和共享产物 `target/debug/me-editor.exe`。EXE 运行前后 SHA-256 一致，均为 `1780f7c8cf205c220ab8fdfab8dd1913c8d9f60024fb5eabc502c76ddd119f01`。

| 实际命令 | 退出码与结果 | 主工作区原始证据 |
| --- | --- | --- |
| `cargo build --locked -p me-editor --bin me-editor --message-format=json-render-diagnostics` | 0，产出已核验来源的 Debug EXE | `tmp/docs-artifacts/task_799ce97b/probe-build.log`、`probe-cargo.jsonl`、`probe-cargo.stderr.log` |
| `target/debug/me-editor.exe --nographics --verify-m3` | 0，30 帧分阶段输出齐全，万实体 Enter Play 与 Stop 两个断言均通过 | `tmp/docs-artifacts/task_799ce97b/probe-verify-m3.log`，SHA-256 `ad886e09ecc2a7519011c0b6d277ab05f144d9ef871bbb30593c71df7dadc41c` |

实测 RX 6800 XT／Vulkan。默认场景 1440p 离屏 30 帧平均 **13.075 ms（76.5 FPS）**，平均 UI **10.260 ms**、场景提取 **0.040 ms**、CPU 渲染提交 **2.400 ms**，批末等待 GPU 排空 **4.607 ms**。Debug 万实体 Play **1529.828 ms**、Stop **1431.782 ms**。日志原有的 5 ms 提示未达到。本轮探针通过条件为退出 0、分阶段输出齐全及 Play/Stop 断言通过。真实桌面性能由 `task_995926b9` 依原门禁判定。

## QA 离屏对照回执

QA 提交 `885fe8f057d28e6e0001425bd9969f7e4a1f6877` 对照冻结版 `98757a0` 与 `2dcbdcd`。两份 EXE 均使用 RX 6800 XT／Vulkan，以默认场景运行 `--nographics --capture-editor <scene.png> --width 1600 --height 900` 及 `--nographics --capture-editor <game.png> --width 1600 --height 900 --game-tab --playing`，四次退出码均为 0。两个二进制的旧 `--nographics --verify-m3` 各三次退出 101。实际命令、指纹和退出码见主工作区 `tmp/docs-artifacts/task_7eeea119/run.json`，SHA-256 为 `bd6969a01a7e27fa8ed1940904464d6516bd0332dd89d71fa47924a08cf57f84`。两份冻结版都早于本单的探针修复。

## 缺失证据与继续条件

制作人已通过 CloudLan 确认 `10.66.0.4` 为 **MIYU**。现场 Editor PID 为 `16348`，位于 Windows 会话 1，由 `cargo run --release -p me-editor` 启动。EXE 为 `G:/work/git/MEgine_new/target/release/me-editor.exe`，SHA-256 `1a7b4847a74898a3ea199b5eac17e907d8e820cca32cfa9a75dc016de20c3a50`。采样时检出 HEAD 为 `2dcbdcd87ed46c91afb3acb3cd4c88a393360ae8`，已跟踪文件无改动。现场 EXE 与同提交的本地冻结 Release 指纹不同，现场制品需单独追溯构建来源。预检列出的 RX 5700 XT 及虚拟适配器为系统设备清单，仍需确认该 Editor 实际采用的适配器与后端。原始回执在主工作区 `tmp/docs-artifacts/task_7eeea119/cloudlan-miyu-preflight.json` 和 `cloudlan-miyu-session.json`。

MIYU 已保存 CPU／GPU／桌面合成 ETL，路径为该机 `G:/work/git/MEgine_new/tmp/docs-artifacts/task_7eeea119/miyu-background-20261206-105406/CPU-GPU-DesktopComposition.etl`，SHA-256 `d07fd46cfb8b1a4280793ab616b120d19158e124304ff83516603d1dcc00e1ec`。WPR 停止命令的远程调用超时（`-1`），后续两个查询均退出 `0`，分别确认文件存在、WPR 已停止和文件指纹。两次焦点查询中 Editor 均未在前台。目前共享证据目录存有回执，仍缺可用于原症状的主交换链逐帧 Present 和同场景正常对照。原始回执为 `cloudlan-miyu-wpr.json`、`cloudlan-miyu-trace-check.json`、`cloudlan-miyu-trace-identity.json`。

制作人正在核查现场工程、场景与触发操作。看板当前显示 `task_7eeea119` 已取消，需由制作人恢复该 QA 单或指定采样接手方。已有 QA 的 `run.json` 与现场回执保留。`task_995926b9` 的原依赖和真实桌面性能门禁已核对。

| 缺失证据 | 提供方与继续条件 |
| --- | --- |
| 原故障复现输入 | 主机、PID、启动入口和 EXE 指纹已取得。现场方补齐实际工程与场景、首次掉帧的操作顺序及停留时间、受影响的 Scene／Game 视口，并确认启动工作目录和渲染相关环境。QA 取得这些输入后复跑原路径。 |
| 故障与正常版的来源及同场景采样 | QA 固定两份 EXE 的 SHA-256、源码 SHA、构建配置、实际 GPU、驱动和后端。复用同一机器、工程、场景、分辨率和 DPI、画质、焦点状态及操作序列。分别保留 Scene 编辑和 Game 运行的启动与稳态逐帧 Present 数据、FPS、帧间隔 p50/p95、重复次数和首个异常操作。正常对照需有桌面正常回执。 |
| 约 500 ms 帧间隔对应的首个异常阶段 | QA 将触发操作、重绘间隔、CPU 更新／UI／视图准备、surface acquire、渲染提交、present 和 GPU 时间对齐到同一时间轴，原始数据保存到 `tmp/docs-artifacts/` 并提供路径。当前 `main.rs` 的 CPU 数据包含 surface acquire，并在 present 前停止。状态栏忽略 500 ms 及以上的帧间隔，验收以逐帧 Present 数据为准。 |
| 根因修正效果 | 主程序收到同场景采样并定位首个异常阶段后，提交对应的最小代码修复或可复现的启动配置纠正。随后由 QA `task_995926b9` 冻结修正候选，按相同触发序列复测。在复测前根据正常对照的重复采样确定波动范围。通过条件为触发后约 2 FPS 不再出现，且 Scene、Game 的稳态 FPS 与 p95 均回到正常对照范围。 |

默认场景的离屏数据已交叉核对二进制指纹和实际后端，可复用来检查 UI、提取与渲染提交。原场景、桌面交换链和 Game 稳态的证据来自 fps-repro 与候选复验两张任务单。
