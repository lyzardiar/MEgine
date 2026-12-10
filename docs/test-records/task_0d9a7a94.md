# task_0d9a7a94 · CT2-10 配对忽略与恢复

复用 `crates/me-scene/tests/contacts_2d_replay.rs` 的圆对夹具和 `crates/me-scene/tests/fixtures/ct2_probe.js` 的点位、法线、分离量与冻结断言。QuickJS 通过 `ctx.ignoreCollision2D(A, B)` 排队忽略，再通过 `ME.ignoreCollision2D(B, A, false)` 排队恢复。每个采样点分别记录 `ctx`、`ME` 双侧有序结果，以十进制字符串记录实体 `SceneRecordId`，并核对物理固定步号、碰撞事件、层和夹具几何。

## 本地检查

| 命令 | 实际结果 | 退出码 |
| --- | --- | --- |
| `git merge-base --is-ancestor b0ffe4c6d4909082e6989f07cedcdeb4b0126793 HEAD` | 配对忽略候选已包含在当前分支 | 0 |
| `git merge-base --is-ancestor 53649cb0475b1fa9713db9abe3d4d9587579fa27 HEAD` | 接触查询候选已包含在当前分支 | 0 |
| `Get-Content -Raw crates/me-scene/tests/fixtures/ct2_probe.js \| node --input-type=module --check` | 脚本语法检查通过 | 0 |
| `cargo test -p me-scene --test contacts_2d_replay -q -- --nocapture` | QuickJS 定向回放 2 项通过、0 项失败。CT2-10 五个样本均通过。`me-physics` 报告一条已有的 `fetch_update` 弃用警告 | 0 |
| `git diff --cached --check` | 暂存差异检查通过 | 0 |

F1 和忽略后的零步快照均为双侧各一点，点位 `(0.875, 0)`，双侧法线分别为 `(1, 0)` 和 `(-1, 0)`，分离量 `-0.25`。F2 双侧为空且恰有一次 Exit。恢复后的零步仍为 F2 空快照，F3 双侧恢复且恰有一次 Enter。两个零步帧均无碰撞事件。两层和夹具几何全程保持相同。

原始回执为 `tmp/docs-artifacts/task_0d9a7a94/quickjs-replay.txt`。SHA-256 为 `81a752c5a384b76617d445bcbba298eb6914205ef29debf5c1dedec9d1a9e24d`。

## task_e40018fd 批次交接

在无头 Editor Play、Cooked Player 和 Web 回放中复用同一圆对和探针。载入新场景后按下表推进固定步或零步帧，并在帧后向 A 的脚本派发对应的 `onCanvasClick` 计数。运行器应独立记录该帧的步号及 A/B 碰撞事件。探针在计数 4 查询后排队忽略，在计数 6 查询后排队恢复。

| 计数 | 帧 | 样本 | 步号 | A/B 接触 | 碰撞事件 |
| --- | --- | --- | --- | --- | --- |
| 4 | 固定一步 | `f1` | 1 | 双侧各 1 | 1 次 Enter |
| 5 | 零步 | `ignore-zero` | 1 | 与 F1 完全相同 | 0 |
| 6 | 固定一步 | `f2` | 2 | 双侧为空 | 1 次 Exit |
| 7 | 零步 | `restore-zero` | 2 | 双侧为空 | 0 |
| 8 | 固定一步 | `f3` | 3 | 双侧各 1 | 1 次 Enter |

本地 QuickJS 回放使用场景宿主和物理插件。跨端调度、脚本打包和 Web 载入仍由批次验证覆盖。按 `docs/designs/physics-2d-contact-query.md` 第 4 节收集各端证据。
