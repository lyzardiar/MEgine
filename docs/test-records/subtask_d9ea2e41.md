# subtask_d9ea2e41 · 复合碰撞体 2D 的 Player 加载与 CO-07 双端证据

## 改动与范围

- `crates/me-player/src/main.rs`、`polygon_collider_replay.rs`、`composite_collider_replay.rs` 与 `composite_collider_replay/co_runtime.rs` 接通 Player 无头验证，复用 `Project::open`、Player 场景加载和运行会话。三个用例分别写 `passed`、`error` 与 `steps`，任一失败将回执及进程退出码置为非零。
- `crates/me-editor/src/headless_composite_collider_2d.rs` 和同名目录下的 `archive.rs`、`author.rs`、`shared.rs` 共用冻结 `MSCENE41`／旧 RON、Tilemap 资产与侧车、固定步查询、触发和独立槽探针。Player 同时放入 Tile 引用的仓库纹理与 `seam_tile.png.meta` 供实际预检。Editor 继续执行原输入操作并使用原回执结构。
- `CO-07.saved` 从 Editor 作者回放取得 RON／二进制，按真实加载结果核对已有 collider 字段、有效引用、同名组缺失引用回退、并集和 F0 查询。`CO-07.legacy` 与 `CO-07.tilemap-slot` 用稳定 ID 对账触发及 Tilemap 槽归属，并在各自会话内检查旧句柄和保留块。

## 验证与证据

- `git diff --check` 与仓库架构检查退出 `0`。
- 首轮两端编译退出 `101`，已修正共用闭包的参数类型及 Player 源文件末尾的换行转义。首轮日志为 `player-initial.log` 与 `editor-initial.log`。复测正在排队。原始证据目录为 `tmp/docs-artifacts/composite-collider-2d/subtask_d9ea2e41/`。
- CO-01～06、跨包回归与 Release 候选留待集成批次。本实现验证范围为 CO-07 归档与运行时探针。
