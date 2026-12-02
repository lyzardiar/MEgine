# Scrollbar｜SB-05／07／08 后台作者探针

- `crates/me-editor/src/headless_canvas.rs` 提供 `--verify-canvas-scrollbar-authoring` 和供总验收调用的 `headless_canvas::verify_scrollbar_authoring(output)`。实现与回放位于 `crates/me-editor/src/headless_canvas/scrollbar_authoring.rs` 和同名子目录。
- 从 `assets/canvas-scrollbar` 隔离副本加载普通场景与同名不同 ID 的候选变体。SB-07 核对创建、Add Component、模板转轴、绑定与清空各自的 Undo／Redo，记录 `880×640`／`200 px` 实际矩形、祖先裁剪交集、中心、行缝与边外点击。SB-05 核对删除、同名不误绑、Undo 重映射到新句柄、Redo Missing、断链提示、RON／BIN、显式重绑及恢复后的实际进度、尺寸、溢出读数。SB-08 核对 Play 只读、Game 轨道输入及 Stop 恢复作者值和双向撤销栈。
- 仓库根目录复跑 `cargo run --locked --offline -q -p me-editor --bin me-editor -- --nographics --verify-canvas-scrollbar-authoring tmp/docs-artifacts/canvas-scrollbar/subtask_4b6a8e79/authoring`。输出 `scrollbar-authoring.json`、可达的 `inspector-200-*.png` 和报告 BLAKE3。正常、断链和修复的抓帧均使用 Editor 离屏合成器。
- `rustfmt --edition 2024 --emit stdout --config skip_children=true` 对三个探针源码执行语法解析，退出 `0`。`git diff --cached --check` 退出 `0`。Debug 单包类型检查和回放使用主工作区共享 `target/` 的受管队列。
- 基线 `b197537`、探针 `7c4b8a7` 的首次 Debug 回放在 Vulkan／AMD Radeon RX 6800 XT 上退出 `1`，确认 `Menu_CreateUiScrollbar`、`AddComp_UiScrollbar` 尚未接入该基线。其余三组停在 Hierarchy 行中心被折叠箭头拦截。选择点已改为实际名称节点的中心，并断言命中冒泡到实体行。首次报告 BLAKE3 `3df77c65ea48db880447e32110eb44d946aa1d2b2f07b7f3714b9601c2b3ee18`，主工作区保留路径为 `tmp/docs-artifacts/canvas-scrollbar/subtask_4b6a8e79/authoring/first-run/`。
- 父分支集成创建、Inspector 和运行态后复跑同一作者函数。`task_e7783d35` 全量候选负责同提交双端、捕获取消账本、语义、轨道半开与 Clip 外点、旧档及标准控件回归。 `task_8128b0f1` 复用该候选的窄栏截图和命中报告。 [主体规格](../designs/canvas-scrollbar.md) [视觉交接](../designs/canvas-scrollbar-ue.md)
