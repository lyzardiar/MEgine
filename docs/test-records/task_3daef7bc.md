# task_3daef7bc · Editor 低帧率接续核查

2026-12-06。MIYU 历史前台实测 1.164 FPS，原机 CPU 栈定位到 Canvas 本地化每帧扫描资产树。修复候选 `3d0f5ebb92fa0b8c116fdd83478f67c822d6e4ac` 已推送。本轮执行机为 `DESKTOP-LRV0OVI` 会话 1，可执行范围为后台与离屏。Scene／Game 前台 Present 对照待 QA 在 MIYU 现场采集。原场景和操作序列未随历史样本记录。

## 历史前台证据

MIYU 会话 1 的 Editor PID `16348` 由 `cargo run --release -p me-editor` 启动，检出 HEAD `2dcbdcd87ed46c91afb3acb3cd4c88a393360ae8`，当时已跟踪文件无变更。现场 EXE `G:/work/git/MEgine_new/target/release/me-editor.exe` 的 SHA-256 为 `1a7b4847a74898a3ea199b5eac17e907d8e820cca32cfa9a75dc016de20c3a50`，制品来源尚未与检出 SHA 绑定。系统清单含 RX 5700 XT（Windows 驱动 `32.0.21030.2001`）及虚拟适配器。PresentMon 记录 DXGI／Composed: Flip，现场实际选中的 wgpu 适配器与后端待从启动日志核实。

原始证据路径相对主工作区 `G:/work/github/MEgine`。以 `MsBetweenPresents` 的 `1000 / mean` 计算 FPS，p50 取中位数、p95 取最近秩。核对 PID 和交换链 `0x1AE11FE8BC0`。`python G:/work/github/MEgine/tmp/docs-artifacts/task_3daef7bc/analyze-historical-present.py` 退出 `0`，校验以下两个 CSV 的 SHA-256，并写出 `tmp/docs-artifacts/task_3daef7bc/historical-present-analysis.json`，SHA-256 `ad7d4b743d8153bf0f35f2c4c47205eb3379ec35a18a46be317b9a968275d056`。

| 视口／条件 | 帧数 | 实际 Present FPS | p50 ms | p95 ms | 原始路径 |
| --- | ---: | ---: | ---: | ---: | --- |
| 视口未标记，点击后 42 次抽样均为 Editor 前台 | 21 | 1.1640 | 854.6378 | 906.3752 | `tmp/docs-artifacts/task_7eeea119/miyu-after-click-present.csv` |
| 视口未标记，前台未持续核验 | 30 | 1.1042 | 903.3184 | 958.4622 | `tmp/docs-artifacts/task_7eeea119/miyu-110658-present.csv` |
| Scene，本轮前台 | 0 | 未采集 | 未采集 | 未采集 | 待现场采样 |
| Game，本轮前台 | 0 | 未采集 | 未采集 | 未采集 | 待现场采样 |

前台采样发生于 2026-12-06 11:21:10–11:21:31（UTC+8），PresentMon 退出 `0`。同目录 `miyu-after-click-present-summary.json` 保存焦点回执。前台 CSV SHA-256 `86523209237553876c1d206e86e93b3522bc0cca99be379d5276edbe2a87aad4`，早期 CSV SHA-256 `d2fb93c37b70d9f58b9d76f1259a99dfb5f87cab3754b73cbe2f2d8759bc20e4`。两份 CSV 中分别有 15 和 24 个以 Present 时刻为起点、完全落在样本内的 5 秒窗口，最高均为 1.2 FPS。

前台样本的 Present API p50／p95 为 0.0965／0.1208 ms，GPU Busy 为 3.1626／3.2707 ms。Profiler 帧 #4266 的 CPU 总耗时 934.238 ms 来自另一个时间窗。`crates/me-editor/src/main.rs` 的 CPU 总耗时覆盖更新、UI、视图准备、`surface.get_current_texture()` 与渲染提交，截止于 `queue.present()` 前。`crates/me-editor/src/tool_state.rs` 的 pass 显示值按比例估算。现有证据将排查重点缩小到 Present 调用之外。更新、UI、surface acquire 和线程调度之间仍缺同窗证据；暂未提交故障修复。

## 本机离屏定向检查

复用冻结 Windows x64 MSVC Release `tmp/shared-release-candidates/9c71bae/me-editor.exe`，来源 `9c71bae4687ca0954293a705434e6231301cb437`，tree `e5dddc4ddc38fa258d5a4509ebd53e1fc694be3c`。核对候选清单与运行前后的 EXE SHA-256，均为 `b5a53381706622d8612c79db6a94a489e2c000604dacf237bd0b626f72fc1526`。候选配置为 `--release --locked --offline`；该制品早于本任务检出。设置 `RUST_LOG=me_gpu=info`，从任务工作树运行。两轮实际使用 RX 6800 XT／Vulkan、AMD proprietary driver 26.11.2、内置默认场景，渲染目标 1600×900。

| 视口参数，均追加至 `me-editor.exe --nographics --capture-editor <输出 PNG> --width 1600 --height 900` | 退出码 | 进程总耗时 | 原始日志及参数 |
| --- | ---: | ---: | --- |
| Scene，默认编辑态 | 0 | 3573 ms | `tmp/docs-artifacts/task_3daef7bc/scene.log`、`scene-run.json` |
| Game，`--game-tab --playing` | 0 | 4665 ms | `tmp/docs-artifacts/task_3daef7bc/game.log`、`game-run.json` |

两项耗时含进程初始化和离屏读回，供检查候选的独立场景入口。离屏路径没有桌面交换链。`git diff --cached --check` 与文档暂存路径检查退出 `0`；未触发构建。

## 交 task_995926b9 的现场复测条件

在 MIYU 原会话补齐场景与项目快照、实际后端、视口物理尺寸和 DPI、点击对象及前后操作时点。已有 ETL 在 MIYU 的 `G:/work/git/MEgine_new/tmp/docs-artifacts/task_7eeea119/miyu-background-20261206-105406/CPU-GPU-DesktopComposition.etl`，时间早于这份前台 CSV。按 QA 门禁对 Scene、Game 分开运行 `PresentMon-2.6.1-x64.exe --process_id <pid> --timed <秒数> --terminate_after_timed --qpc_time --output_file <csv> --no_console_stats`，记录主交换链、前台采样及触发标记，同时采集慢帧同窗的 CPU 栈／调度与 GPU 跟踪；将实际候选、原场景及操作顺序固定后比较。两视口的原生桌面数据、具体瓶颈和修复前后对照仍待现场证据。

## 返工复核与慢帧诊断

- 12:50（UTC+8）重新核对本机。两个 `me-editor.exe` PID 584、53912 均为 Hub 的 `--engine-info` 查询，窗口句柄为 0。CloudLan 路由存在，读取授权配置时当前用户 DPAPI 返回「数据无效」，本次未在 MIYU 执行命令。现场预检 `tmp/docs-artifacts/task_3daef7bc/rework-field-preflight.json` SHA-256 为 `556e8c5814b534ae6b75b2dade53371e48dc4f3d32ab60f88c95a8fda9cb4420`。
- 复核前序 `task_06b1973f` 提交 `14a9257da48d753a1ce976bb8681d7a6389b3fed`。21 帧从模型帧起点到 GPU 开始的 p95 为 904.6275 ms，Present 到显示的 p95 为 34.3806 ms。其前台 ETL 比 CSV 结束晚约 45 秒，WPR 报 41,470,400 个丢失事件。延迟集中在 GPU 开始工作前，CSV 中的 CPU Busy 字段无法区分实际执行、就绪和阻塞。
- `crates/me-editor/src/main.rs` 接入 `crates/me-editor/src/slow_frame.rs`。在 QA 已就绪的桌面会话启动候选前设置 `RUST_LOG=info,me_gpu=info,me_editor::slow_frame=debug` 并保留标准输出。诊断默认关闭，打开时输出重绘处理与上次重绘结束后间隔合计达到 100 ms 的样本。每条标出活动 Scene／Game、Play 状态、场景路径、surface 与各视口尺寸、是否成功 Present，以及更新、UI、视口准备、acquire、渲染提交、Present 和帧尾的墙钟耗时。对齐同窗 PresentMon 与 CPU WPR 后即可区分应用阶段和线程等待。本次代码提交用于定位现场，性能修复需针对实测异常调用。
- `rustfmt --edition 2024 --config skip_children=true --emit stdout crates/me-editor/src/main.rs crates/me-editor/src/slow_frame.rs` 仅解析，退出 0。诊断提交 `8e5148b2f7e1516a6e0bff7e9e8558a558610289` 已通过受管 `cargo check --locked -p me-editor --bin me-editor --message-format=short`，退出 0，复用共享 target。编译器报告五项警告，均来自本单未改动的文件。日志为 `tmp/docs-artifacts/task_3daef7bc/slow-frame-cargo-check.log`，SHA-256 `24d6345fa95189365d9388a07713a5422cdddfa0fdfa7144ec9978b8e572d087`。桌面日志和同窗 Present 验证仍待 MIYU 会话就绪。

## MIYU 通道恢复与原机补查

- 历史进程命令行仅 `"target\release\me-editor.exe"`，无 `--project`、`--scene` 或 `--mscene`。原版启动路径未传入场景时会选中内置 `HeroSphere`，只据此固定启动入口，故障时用户是否另行打开场景仍无记录。原始进程回执 `tmp/docs-artifacts/task_7eeea119/cloudlan-miyu-preflight.json`。
- 历史现场 Profiler 帧 #4266 记录 Editor 帧工作耗时 934.238 ms、64 实体。核对 `2dcbdcd` 的 `main.rs`，该计时覆盖重绘回调内的更新、UI、交换链取帧及渲染提交，截止到 `queue.present` 前。Profiler 的各渲染 pass 数字为固定比例估值。该帧与 11:21 PresentMon 使用独立采样窗，不能按帧配对。前序证据说明 `tmp/docs-artifacts/task_7eeea119/miyu-profiler-frame-4266.md`。
- 13:28（UTC+8）按 CloudLan 客户端 `SettingsStore.cs` 的配置读取方式复用既有授权。先前预检遗漏客户端传给 DPAPI 的参数，导致错误报告授权配置不可解。CloudLan 作业退出 0，确认目标为 MIYU 会话 1、检出仍为 `2dcbdcd87ed46c91afb3acb3cd4c88a393360ae8`。当时无 Editor 进程且前台 PID 为 27960。设备清单、原 EXE 文件及历史 ETL 均已从原机读取。预检 `tmp/docs-artifacts/task_3daef7bc/miyu-live-preflight.json` SHA-256 `3549453caec5d74e85c7f412f9cec77c26db18c8c18e61088abf27c66d094409`。
- MIYU 原 `target/release/me-editor.exe` SHA-256 仍为 `1a7b4847a74898a3ea199b5eac17e907d8e820cca32cfa9a75dc016de20c3a50`。直接在原机用该 EXE 执行 `--nographics --capture-editor <PNG> --width 1600 --height 900`。内置默认场景 Scene 编辑态退出 0、进程总耗时 2207 ms，追加 `--game-tab --playing` 的 Game Play 态退出 0、进程总耗时 3015 ms。日志确认两者实际选用 RX 5700 XT／Vulkan、AMD driver 25.10.30.02。原机日志位于 `G:/work/git/MEgine_new/tmp/docs-artifacts/task_3daef7bc/{scene,game}.log`，共享回执为 `tmp/docs-artifacts/task_3daef7bc/miyu-original-exe-offscreen.json`。实际历史前台后端、原场景、原视口及点击目标仍缺证据。本次两视口为离屏单帧，进程总耗时含初始化和读回。
- 在 MIYU 执行 `PresentMon-2.6.1-x64.exe --etl_file <原 ETL> --process_id 16348 --output_file <CSV> --no_console_stats` 两次，均退出 0。以下 CSV 已传回共享证据目录并校验原机 SHA-256。以正帧间隔的均值计算 FPS、中位数计算 p50、最近秩计算 p95。复算 `python G:/work/github/MEgine/tmp/docs-artifacts/task_3daef7bc/analyze-miyu-etl-present.py` 退出 0。

| 原 ETL | 有效间隔／CSV 行数 | 解码 FPS | p50 ms | p95 ms | 共享原始 CSV |
| --- | ---: | ---: | ---: | ---: | --- |
| 10:54 `CPU-GPU-DesktopComposition.etl` | 9／9 | 0.5205 | 937.1363 | 9770.6722 | `tmp/docs-artifacts/task_3daef7bc/miyu-1054-present.csv` |
| 11:22 `miyu-foreground-20261206-112215.etl` | 94／95 | 0.7620 | 936.8977 | 4839.8817 | `tmp/docs-artifacts/task_3daef7bc/miyu-1122-present.csv` |

两个 ETL 都缺少视口标签。长间隔可能包含漏记录或状态变化，11:22 的 WPR 回执确认丢失 41,470,400 个事件。表中数值只用于定位取证区间。两段采样的 GPU 开始延迟中位数为 934.11／920.76 ms，GPU Busy 中位数为 4.27／3.25 ms，Present API 中位数为 0.30／0.31 ms，均指向 GPU 开始工作之前的长间隔。QA 的有效历史前台判定继续使用单独的 11:21 CSV（1.164 FPS）。复算 JSON `tmp/docs-artifacts/task_3daef7bc/miyu-etl-present-summary.json` SHA-256 `b69494f162a7cf2d7387580535881c08a6acff58f901191379b69acc05ef51c1`。

在 MIYU 执行 `xperf -i <ETL> -a profile -detail`，11:22 ETL 另加 `-tle -tti`，两个均退出 `-2147024846`（`0x80070032`）。10:54 ETL 另用 `wpaexporter.exe -i <ETL> -profile <AppLaunch.wpaProfile>`，退出 `-2147008507` 并报告事件处理失败，未导出 CPU 栈。原机日志位于本轮证据目录，CloudLan 回执为 `miyu-1054-xperf.json`、`miyu-1122-xperf.json`、`miyu-1054-wpa-profile.json`。当前没有可用于根因归属的慢帧同窗线程栈。

## 离屏性能探针修复

MIYU 原 EXE 执行 `--nographics --verify-m3` 复现退出 101，原机日志 `G:/work/git/MEgine_new/tmp/docs-artifacts/task_3daef7bc/miyu-original-verify-m3.log`。将未合入的前序修法 `edf14e8` 接入 `crates/me-editor/src/headless.rs`。10,000 实体的 Play／Stop 夹具使用完整 Editor shell 注册 Canvas 运行时，以独立状态执行并断言 Play／Stop。30 帧离屏循环在进入独立夹具前输出 UI、场景提取、渲染提交均值与末次 GPU 排空耗时。桌面性能仍需实际 Present 复验。

`d9f3e8fa15647bc72409cae16354e01a7105e820` 上执行 `cargo build --locked -p me-editor --bin me-editor --message-format=json`，退出 0。Cargo 制品位于主工作区 `target/debug/me-editor.exe`，Debug `opt_level=0`、`debuginfo=2`、断言开启。运行前后 EXE SHA-256 均为 `c21aa2032bad6ebee11e913306c3c6266038f9ae32ac5a39859fa5cf3428a283`。

在 `DESKTOP-LRV0OVI` 上执行该 EXE 的 `--nographics --verify-m3`，退出 0。实际后端 RX 6800 XT／Vulkan，AMD 驱动 26.11.2。内置场景、离屏目标 2560×1440、单 Scene 渲染槽 1280×720。30 帧均值 12.711 ms（离屏吞吐 78.7 FPS），UI、场景提取、渲染提交各为 10.104、0.035、2.270 ms，末次 GPU 排空 2.522 ms。10,000 实体确实完成 Play／Stop，快照 1411.747 ms（未达到探针标示的 <5 ms 目标），恢复 1336.438 ms。该场景与现场帧 #4266 的 64 实体不同，两份回执无法判定同一瓶颈。当前无可比的 MIYU 前台修复前后数据。

共享原始产物位于 `tmp/docs-artifacts/task_3daef7bc/`。构建流 `m3-build.jsonl`，执行回执 `m3-run.json`（SHA-256 `aceb36013d812997b91d1e7e7d90ac93b742db6759e5f230738956f0fd316a98`），运行日志 `m3-verify.log`（SHA-256 `2d98096acedca0ad7480eb171ab085d552f85a30b2e41b847f7df6874c30c915`）。

## 再次核对呈现与显示延迟

- MIYU 会话 2026-12-06 13:55:47（UTC+8）被动查询退出 0，无 `me-editor.exe`。回执 `tmp/docs-artifacts/task_3daef7bc/miyu-rework2-session.json`。现场未产生新的 Scene／Game 前台样本。
- 对 11:21 有效前台 CSV 的 21 帧重算，显示内容变化间隔 p50／p95 为 850.6933／900.7841 ms，提交 Present 到上屏为 27.1263／34.3806 ms，GPU 开始延迟为 852.9265／904.6275 ms。视口仍未标记。这组时序将约 0.85 秒的长间隔缩小到 GPU 工作开始前，桌面合成和上屏耗时明显较短。两份补解 ETL 有同样的量级差异。复算 `tmp/docs-artifacts/task_3daef7bc/display-timing-summary.json` SHA-256 `19e116ada03d96b8e164c89503f2c22d85ffaf955f19d1d0f36e059dfcc1368d`。
- `git merge-base --is-ancestor a4c71eb 2dcbdcd` 退出 0。故障检出已包含 Vulkan 跳过未用交换链信号量等待的修法。当前依赖 `wgpu-core 30.0.2` 的交换链 acquire 协议等待上限为 1000 ms。`get_current_texture` 仍是待归因区段，时间接近无法判定是否命中该等待。
- 对 10:54 ETL 执行 `xperf -i <ETL> -o <CSV> -a dumper -range 1500000 2500000 -provider {3d6fa8d1-fe05-11d0-9dda-00c04fd7ba7c} {def2fe46-7bd6-4b80-bd94-f57fe20d0ce3}`，以及仅设短时间窗的导出，均退出 `-2147024846`（`0x80070032`），在 PID 11644 的事件上中止。原机回执 `tmp/docs-artifacts/task_3daef7bc/miyu-xperf-thread-range-retry.json`。独立 `Get-WinEvent` 的原机作业超时，回执 `miyu-etl-native-query.json`。

## 原机 CPU 栈归因与性能修复

- 在 MIYU 后台用 `EditorEtw.exe <ETL> <CSV>` 解析两份原始 WPR，`ProcessTrace` 两次成功。读取器与调度复算脚本保存在共享证据目录，读取器 SHA-256 为 `27c0438fb19620480d6876d5b936323ad97783b4f05f41b0e4737f82fa98f1a2`。原机原始提取在 `G:/work/git/MEgine_new/tmp/docs-artifacts/task_3daef7bc/editor-etw-{1054,1122}.csv`，SHA-256 分别为 `91244a9bbb9cb8ddc788da26935ce2d6f2c66ec35ec031b6cb428605d7ce7f9a`、`8aecf4515b531b8c40d609f4922d087bf512146ce21fe7369586f93b47c44e7a`。
- 对 PID `16348` 的 DXGI Present 线程 TID `29984`，筛选 500–2000 ms 且调度覆盖差不超过 0.1 ms 的完整帧。10:54 的 8 帧中，Present 间隔、线程实际在 CPU 上运行、离开 CPU 的 p50 分别为 936.075、935.7345、0.413 ms。11:22 的 9 帧分别为 986.585、970.202、0.475 ms，原跟踪丢失 41,470,400 个事件，仅用于佐证。这两段 ETL 与 11:21 的前台 CSV 为不同采样窗。
- 10:54 慢帧范围收集到 13,790 条栈记录，其中 6,823 条可映射用户栈，3,050 条命中 `ntdll.dll+0xa0b74`（`NtCreateFile` 调用桩）。用故障 EXE 和原机 PDB 解得 `build_scene_pane → rect_tool::draw → viewport_frame → CanvasFrame::rebuild → canvas_localization::refresh → StringTableIndex::paths → project_asset_files → normalize_asset_path`。检查故障版源码，`refresh` 每次执行本地化资产状态轮询，枚举项目资产树并查询文件元数据。约 0.94 秒的长帧集中在帧线程执行这条路径。共享原始复算为 `tmp/docs-artifacts/task_3daef7bc/miyu-etw-{scheduling-summary,1054-hot-stacks,1054-symbols,ntdll-exports}.json`。调度复算 SHA-256 为 `80e83282da2039cb588db2119e86fdcd7c9d3dccc6cfff223c22971f50ec02a9`。
- `crates/me-ui-bridge/src/canvas_localization.rs` 将原生平台的外部变更扫描与目录加载移到后台，扫描完成后的下一次探测至少间隔 500 ms。Canvas 布局继续读取已发布目录，只接收已经完成的扫描结果。`crates/me-editor/src/localization_actions.rs`、`localization_settings_ui.rs`、`localization_table_ui.rs` 在作者实际保存时立即重载，并丢弃可能基于旧文件的后台结果。首次加载仍同步。`crates/me-ui-bridge/src/canvas_localization/tests.rs` 覆盖扫描未完成时继续使用现有目录、完成后更新目录以及保留脚本切换的语言。

### 单包检查

- 首次 `cargo test --locked -q -p me-ui-bridge --lib canvas_localization::tests` 退出 101，编译依赖时共享 target 内的两条 `.d` 写入路径报 `os error 3`。路径恢复后通过原队列重试。首次 `cargo check --locked -p me-editor --bin me-editor --message-format=short` 退出 101，`me-scene` 的运行时探针引用只在 `cfg(test)` 下暴露的 `SCENE_BIN_MAGIC`。按上游 `17d000b` 已有的导出方式同步 `crates/me-scene/src/format.rs` 的 crate 内可见性，使 Editor 的正常构建能引用该常量。初次日志见 `tmp/docs-artifacts/task_3daef7bc/fix-{localization-tests,editor-cargo-check}.log`。
- 更正导出后，原命令的 Editor 类型检查退出 0，日志 `tmp/docs-artifacts/task_3daef7bc/fix-editor-cargo-check-retry.log`，SHA-256 `b05d8d2337076ac87982ee9ccbd38a2277b5398c2ffaa8d76df19b7efb65fec7`。第一次成功运行本地化测试时有 3 项通过、1 项失败（退出 101）。新增用例仅强制了文件状态变更，目录内容相同，运行时按设计保留了原目录。回归用例改为在隔离目录实际修改磁盘设置，再检查新目录是否发布和活动语言是否保留。前次用例日志 `tmp/docs-artifacts/task_3daef7bc/fix-localization-tests-retry.log`。
- 更新夹具后重跑 `cargo test --locked -q -p me-ui-bridge --lib canvas_localization::tests`，退出 0，4 项通过、0 项失败、162 项过滤，测试用时 1.10 秒。日志 `tmp/docs-artifacts/task_3daef7bc/fix-localization-tests-changed-fixture.log`，SHA-256 `e13f975848f0d1afa2f206c5c767514717bb343cd3f017a2ddb9f29ef7587c68`。定向检查均复用共享 target。

### 性能签收范围

| 现场前台 Present | 修复前实际 FPS／p50／p95 | 修复后实际 FPS／p50／p95 |
| --- | --- | --- |
| 原机历史样本，活动视口未记录 | 1.164／854.638 ms／906.375 ms | 未采集 |
| Scene | 未采集 | 未采集 |
| Game | 未采集 | 未采集 |

执行环境仅允许后台运行。MIYU 于 14:50:13（UTC+8）再次被动检查，退出 0，无运行中的 Editor，回执 `tmp/docs-artifacts/task_3daef7bc/miyu-candidate-session.json`。本轮未产生候选 Release 制品或分视口桌面样本。历史故障原场景与操作序列没有记录，现场若无法还原，需为两版选择并固定可重放的统一工况。

1. 在 MIYU 固定工程快照、打开同一场景并复用相同布局。记下源码 SHA、运行 EXE 指纹、Release 构建配置、实际 GPU 适配器和后端、窗口 DPI 与两个视口的物理尺寸。
2. Scene 切到编辑态并选中同一 Canvas 对象，点击视口取得焦点并记录点击时间。按上文 PresentMon 命令采集 30 秒，保持焦点，保存主交换链的 CSV 和同窗 CPU 栈。
3. 停止上一轮采集，切 Game 并进入 Play，等待场景加载后点击视口。另存 30 秒 PresentMon CSV 和同窗 CPU 栈。每个构建均按相同顺序重复 Scene 与 Game 两轮。分别计算实际 FPS、p50、p95，核实帧线程是否仍出现本地化资产树扫描。
