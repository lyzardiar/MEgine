# subtask_7f72c5ac · Canvas Image Alpha 双端无头取证

## 交付范围

- me-editor 的 `--nographics --verify-canvas-image-alpha-hit <报告目录>` 通过 Game Slot、生产指针路由及 Canvas 资产发布回放。可用 `--project <源夹具>` 指定已存在的共享源工程。
- me-player 的 `--nographics --project <共享已 Cook 工程> --canvas-image-alpha-hit-report <报告目录>` 读取当前版本的 `*.mscene.bin`，通过 PlayerCanvas 和 Presentation 回放。Cook 根目录可附带同版 `manifest.json` 和 `replays/`。从仓库目录运行时也可读取 `assets/canvas-image-alpha-hit/` 下的同版回放输入。
- 两端以同一 manifest、事件及真值跑用例，按场景稳定 ID 对账。每步记录窗口点、局部点、生产探针的源路线、滤波、Alpha 或失败、阈值、赢家、接收者、捕获、Cancel、点击及诊断。报告保留原始路由观测、场景及输入指纹、退出码、工作目录和原始启动参数。
- 源文件、图集页的隔离操作只触及临时工程。反转绘制滤波用两端真实 Sprite 绘制绑定，另外核对 Alpha 仍读取源导入滤波。
- AH-07 的 Editor 生产事务生成 `ah07-reopened.mscene.ron`，原归档夹具的字段通过 Editor 保存和重开核对。Cook 前将该文件替换到私有 Cook 输入的 `assets/scenes/Authoring.mscene.ron`，保留原 sidecar。Player 要求同版本 Cook 归档及恢复后的阈值，再回放相同五点。200 px Inspector、键盘和 Prefab 独立作者回执由对应验收单补齐。

## 验证

- 上游 `python scripts/generate-canvas-image-alpha-hit-fixture.py --check` 通过，退出码 `0`，核对 7 个用例、46 个场景、559 个步骤和 31 对资产与 sidecar。四个新 Rust 文件通过 `rustfmt --emit stdout --edition 2024 --config skip_children=true` 语法解析，退出码 `0`。`git diff --cached --check` 通过，退出码 `0`。
- `cargo check -p me-editor --message-format=short` 通过，退出码 `0`。`cargo check -p me-player --message-format=short` 首轮退出 `1`，`format/legacy/v11.rs:55` 报 `ScriptSlot.execution_priority` 缺失。此任务工作树的 `ScriptSlot` 定义无该字段，已刷新该源文件的时间戳触发共享缓存定向重检，源码无改动。
- 官方夹具首次运行 `cargo run -q -p me-editor -- --nographics --verify-canvas-image-alpha-hit <报告目录> --project <共享源夹具>`，退出 `1`。两份图集 `max_page_size: 64` 被生产 Cook 拒绝，允许值为 2048 或 4096。AH-07 首版解析未接受共享脚本的 `undo` 和 `redo`，候选已补齐这两个作者操作的解析。原始报告 `tmp/docs-artifacts/canvas-image-alpha-hit/subtask_7f72c5ac/editor/editor-alpha-hit.json`，SHA-256 `dafddb79a42d018bf1f84b9420df364940d0d32f455c73d60b06b2d9bbd9679b`。
- 临时副本仅将两份图集页尺寸上限改为 2048，旧版 Debug Editor 实际通过 AH-01 的 90 步，随后进入 AH-02 时出现 wgpu Out of Memory，退出 `1`。候选改为复用 Editor Compositor，并在两端切换场景前等待上一场景的 GPU 工作完成。诊断报告 `tmp/docs-artifacts/canvas-image-alpha-hit/subtask_7f72c5ac/editor-production-cap/editor-alpha-hit.json`，SHA-256 `66bb55fd2f43b94b7af440a92bf2b012675b49c278d6ca626cfc2c812c651c15`。
- 将 AH-04／06 调至临时清单首位的旧版 Debug Editor 进程提前终止，退出 `0xC0000409`。候选提前写入含原始参数的失败回执，便于定位驱动级提前退出，新候选复跑待记录。
- 另一次旧版 Debug Editor 诊断将 AH-07 排首位，并在临时副本中把两个由作者单验收的 Undo／Redo 操作映射为旧版可解析的作者操作。Editor 实际保存并重开 RON，恢复阈值为 `128/255`，AH-07 生产输入 10 步和 AH-01 90 步均无断言失败。其余场景因同一 wgpu Out of Memory 未完成，进程退出 `1`。报告 `editor-archive-first/editor-alpha-hit.json`，SHA-256 `49a9a20c66d7c9968b048adca6ec39200760dfae72bb22d1f09d745591cbf956`。真实重开场景 `editor-archive-first/ah07-reopened.mscene.ron`，SHA-256 `487d0068f4af1168c6de4de57c5987409d38bd451626b6971f42a253fa9caa30`，用于后续定向 Cook。
- 新版 Editor 复跑、Player 快检复跑和 `crew-build -- <共享 Debug me-cli.exe> build <私有 Cook 输入> --target windows --out <Cook 输出>` 已进入受管队列。本次记录时三项均未产生退出码。Cook 后接 `cargo run -q -p me-player -- --nographics --project <Cook 输出> --canvas-image-alpha-hit-report <报告目录>`。对应日志在 `tmp/docs-artifacts/canvas-image-alpha-hit/subtask_7f72c5ac/` 下的 `editor-reused.log`、`player-check-retry.log`、`cook.log`、`player-run.log`。
- 正式 fixture 需先将两份图集及生成脚本的 `max_page_size` 设为生产允许值，保留零 padding 并验证不透明邻图。当前正式 AH-02／04／06 和 AH-07 Player 生产验收未通过门禁。
- 同候选 Release 双端、AH-05／07 视觉走查及跨包回归由 `task_3291335a` 和 `task_afa97b4f` 继续。
