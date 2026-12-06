# task_799ce97b · Editor 约 2 FPS 排查

## 变更与当前判定

- `crates/me-editor/src/headless.rs` 修复 `--verify-m3` 的 10,000 实体 Play/Stop 夹具。旧夹具只注册 Core 和 Scene，进入 Play 时在 `scene_ops.rs` 请求未安装的 `CanvasRuntime`，导致整个基准以 101 退出。新夹具复用正式 Editor shell 的插件初始化，使用独立 Editor 状态，并断言 Enter/Exit 都完成。
- 默认场景的 30 帧离屏合成在 Play/Stop 夹具之前输出结果，分列 UI 构建与绘制数据收集、场景提取、CPU 渲染提交的平均耗时，以及最后一次 GPU 队列排空耗时。排空耗时是批末等待，真实桌面 GPU 逐帧耗时需另行采样。
- 原桌面约 2 FPS 尚无复现数据。QA 对应 `task_7eeea119`（fps-repro），核查时看板为待执行，原始 EXE、完整启动命令、工程、场景与触发操作尚未提供。当前修复范围为离屏基准。

## 构建与离屏复现

基线工作树为 `98757a0cc26f7069bbdc9a7b5f658ddc234dadd3`。共享 `target/release/me-editor.exe` 与 `tmp/shared-release-candidates/2dcbdcd/me-editor.exe` 都是 SHA-256 `55f2a26105becd31941616882729a5867ea619fc290554053283d277de0c5bac`。冻结清单指向干净来源 `2dcbdcd87ed46c91afb3acb3cd4c88a393360ae8`、Windows x64 锁定 Release，清单 SHA-256 为 `65edb605082f96b24fed7034e04a078f28d1fc0ef06fabbca34c0e8c8b81c2e2`。原共享 Debug 的 SHA-256 为 `d62a886444335e3535f6b410b64a458ce65405cf102dd2cac5ee49677a9697bd`，回溯中的编译路径为 `task_f647bf3c`，未找到对应的冻结清单。

以下二进制路径和证据目录以主工作区 `G:/work/github/MEgine` 为根。运行前设置 `RUST_LOG=me_gpu=info`。离屏日志记录实际适配器 AMD Radeon RX 6800 XT、Vulkan、AMD proprietary driver 26.11.2；Windows 列出的 AMD 驱动版本为 32.0.21045.29003。

| 实际命令 | 退出码与结果 | 原始证据 |
| --- | --- | --- |
| `target/release/me-editor.exe --nographics --verify-m3` | 101，Play 夹具缺少资源 | `tmp/docs-artifacts/task_799ce97b/release.log` |
| `tmp/shared-release-candidates/2dcbdcd/me-editor.exe --nographics --verify-m3` | 101 × 3，总进程耗时分别为 2934、2901、2909 ms，运行前后指纹一致 | `tmp/docs-artifacts/task_799ce97b/frozen-release.log` |
| `target/debug/me-editor.exe --nographics --verify-m3`，另以 `RUST_BACKTRACE=1` 复跑 | 101 × 2，回溯确认 `enter_play_mode_dispatching` 的 `CanvasRuntime` 访问失败 | `tmp/docs-artifacts/task_799ce97b/debug.log`、`debug-backtrace.log` |
| `git diff --check` | 0，无空白错误 | Git 差异检查 |

修正后的单包 Debug 命令为 `cargo build --locked -p me-editor --bin me-editor --message-format=short`。提交时在共享受管队列等待，尚无构建退出码，完成后运行 `target/debug/me-editor.exe --nographics --verify-m3`。

## 与 QA 对齐的待复验项

1. 由 fps-repro 固定故障和正常编辑器的 EXE 指纹、源码、配置及实际后端，复用同一工程、场景、窗口尺寸、DPI、画质、焦点和触发序列。启动与稳态分开采样，Scene 编辑与 Game 运行各留逐帧 Present 数据、FPS、p50/p95 及首个异常操作。
2. 对齐重绘间隔、CPU 更新/UI/视图准备、surface acquire、渲染提交、present 和 GPU 队列。当前 `main.rs` 的 CPU 计时包含 surface acquire，计时在 present 前停止，且只在成功取得 surface 纹理时更新。状态栏的 `record_frame_timing` 忽略 500 ms 及以上的帧间隔，验收需以外部逐帧 Present 数据为准。
3. 根因修复后的同场景性能 A/B 由 `task_995926b9` 复用 QA 冻结候选与上述输入。默认场景的离屏基准可用于快速回归 UI、提取和渲染提交；桌面交换链、实际操作及 Game 稳态仍待取证。
