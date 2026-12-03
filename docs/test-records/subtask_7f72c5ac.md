# subtask_7f72c5ac · Canvas Image Alpha 双端无头取证

## 交付范围

- me-editor 的 `--nographics --verify-canvas-image-alpha-hit <报告目录>` 通过 Game Slot、生产指针路由及 Canvas 资产发布回放。可用 `--project <源夹具>` 指定已存在的共享源工程。
- me-player 的 `--nographics --project <共享已 Cook 工程> --canvas-image-alpha-hit-report <报告目录>` 读取当前版本的 `*.mscene.bin`，通过 PlayerCanvas 和 Presentation 回放。Cook 根目录可附带同版 `manifest.json` 和 `replays/`。从仓库目录运行时也可读取 `assets/canvas-image-alpha-hit/` 下的同版回放输入。
- 两端以同一 manifest、事件及真值跑用例，按场景稳定 ID 对账。每步记录窗口点、局部点、生产探针的源路线、滤波、Alpha 或失败、阈值、赢家、接收者、捕获、Cancel、点击及诊断。报告保留原始路由观测、场景及输入指纹、退出码、工作目录和原始启动参数。
- 源文件、图集页的隔离操作只触及临时工程。反转绘制滤波用两端真实 Sprite 绘制绑定，另外核对 Alpha 仍读取源导入滤波。
- AH-07 的 Editor 生产事务生成 `ah07-reopened.mscene.ron`，原归档夹具的字段通过 Editor 保存和重开核对。Cook 前将该文件替换到私有 Cook 输入的 `assets/scenes/Authoring.mscene.ron`，保留原 sidecar。Player 要求同版本 Cook 归档及恢复后的阈值，再回放相同五点。200 px Inspector、键盘和 Prefab 独立作者回执由对应验收单补齐。

## 验证

- 上游 `python scripts/generate-canvas-image-alpha-hit-fixture.py --check` 通过，退出码 `0`，核对 7 个用例、46 个场景、559 个步骤和 31 对资产与 sidecar。四个新 Rust 文件通过 `rustfmt --emit stdout --edition 2024 --config skip_children=true` 语法解析，退出码 `0`。`git diff --cached --check` 通过，退出码 `0`。
- 目标包 `cargo check -p me-editor --message-format=short` 与 `cargo check -p me-player --message-format=short` 已提交受管队列，待记录退出码。
- Debug 无头取证使用 `tmp/docs-artifacts/canvas-image-alpha-hit/subtask_7f72c5ac/`，本文件只保留精简结论。
- 同候选 Release 双端、AH-05／07 视觉走查及跨包回归由 `task_3291335a` 和 `task_afa97b4f` 继续。
