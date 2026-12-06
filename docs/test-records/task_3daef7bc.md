# task_3daef7bc · Editor 低帧率接续核查

2026-12-06。历史 MIYU 前台低帧率已核实。本轮执行机 `DESKTOP-LRV0OVI` 会话 1，开始时无运行中的 Editor；工作树 `b43fe1c22e9ad9c53d5650db7bb686a271223950`。本轮可执行范围为后台与离屏，Scene／Game 前台 Present 需在已就绪的现场会话采集。原场景和操作序列未齐，性能签收待定。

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
