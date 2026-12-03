# subtask_d9ea2e41 · 复合碰撞体 2D 的 Player 加载与 CO-07 双端证据

## 改动与范围

- `crates/me-player/src/main.rs`、`polygon_collider_replay.rs`、`composite_collider_replay.rs` 与 `composite_collider_replay/co_runtime.rs` 接通 Player 无头验证，复用 `Project::open`、Player 场景加载和运行会话。三个用例分别写 `passed`、`error` 与 `steps`，任一失败将回执及进程退出码置为非零。
- `crates/me-editor/src/headless_composite_collider_2d.rs` 和同名目录下的 `archive.rs`、`author.rs`、`shared.rs` 共用冻结 `MSCENE41`／旧 RON、Tilemap 资产与侧车、固定步查询、触发和独立槽探针。Player 同时放入 Tile 引用的现有纹理及 `seam_tile.png.meta` 供生产预检。Editor 继续执行原输入操作并使用原回执结构。

## 本次后台验证

在任务工作树内使用共享 Debug 增量缓存。PowerShell 中 `$proof` 为 `tmp/docs-artifacts/composite-collider-2d/subtask_d9ea2e41`。目录中的回执、日志和必要输入已同步到主工作区的同相对路径。

- `cargo run --locked --offline -q -p me-editor --message-format=short -- --nographics --verify-composite-collider-2d "$proof/editor"` 退出 `0`，3 通过、0 失败。`CO-UE-03`、`CO-07.legacy` 和 `CO-07.tilemap-slot` 分别记录 141、8、17 条操作或检查点。
- `cargo run --locked --offline -q -p me-player --message-format=short -- --nographics --verify-composite-collider-2d "$proof/player" --composite-collider-saved-ron "$proof/editor/project/assets/author.mscene.ron" --composite-collider-saved-bin "$proof/editor/project/assets/author-saved.mscene.bin"` 退出 `0`，3 通过、0 失败。
- `python -B "$proof/compare-co07.py" "$proof/editor/editor-author-receipt.json" "$proof/player/player-archive-receipt.json"` 退出 `0`。两种新档的 F0 查询、有效引用、缺失回退、同名替代组和面积 2 的单外环一致。两种旧档各有 7 条 F0 射线、14 步触发和两块 Tilemap 的迁移结果。独立槽退役原 Collider2D 句柄，保留两块 Tilemap，3 步事件按组和 Tilemap 的稳定 ID 一致。集成驱动的 CO-07 归档门禁额外验证了 6 份 Player 暂存文件的指纹。
- 使用同一 Debug Player，执行 `& $exe --nographics --verify-composite-collider-2d "$proof/player-negative-probe" --composite-collider-saved-ron "$proof/editor/project/assets/author.mscene.ron" --composite-collider-saved-bin crates/me-scene/tests/fixtures/composite-collider-co07-v41.mscene.bin`。故意传入错档，`CO-07.saved` 在生产 Tilemap 预检失败，另外两项仍通过。进程和回执均为 `1`，详见 `negative-process.txt`、`player-negative-probe.log`。
- 首轮编译因闭包参数类型和 Player 文件末尾换行转义退出 `101`，修正后两端均通过。Player 另一次编译遇到共享缓存路径缺失并退出 `101`，通过受管队列重试恢复。原始日志为 `editor-initial.log`、`player-initial.log` 和 `player-cache-retry.log`。
- `git diff --cached --check`、架构检查和资产完整性检查均退出 `0`。

| 回执或输入 | SHA-256 |
| --- | --- |
| `editor/editor-author-receipt.json` | `f0f7e208fb57f150200997e1ad213c4107f7642baf5cab2edb77a6e3b9e92ae3` |
| `player/player-archive-receipt.json` | `d47aba6209ae35ce048d2e9f5a1035dd092045dcbc47b75c1e200df86fe3dc36` |
| `player-negative-probe/player-archive-receipt.json` | `8048d7c5240812f5b00a51f7c4eafaeb0ad496ee65f6945273ad95cf7c9b94ab` |
| `parity.log` | `6844f3b1d7cdabb36bb4caf9f9651565e8fce904754e46b292490375c071001e` |
| Editor 保存 RON | `00ed9c9399450ae57606b38053e364793a16fa648f4e52ce4641f9a7b0723917` |
| Editor 保存二进制 | `bf185e76d475a7ad0b50219c93c1b729e84536c897c5860f6e601c4564d1d015` |

## 待批次验证

CO-01～06、跨包回归、Release 候选及视觉验收由集成批次执行。本次实测覆盖 CO-07 归档、Editor 作者操作和两端运行时探针。
