# subtask_6ec30677 · 复合碰撞体 2D CO-04～06 固定步回放

按 [复合碰撞体 2D 规格 §5](../designs/composite-collider-2d.md#5-共用双端固定步验收) 与现有 `crates/me-physics/src/world2d/composite_tests.rs` 真值接入共享 `Replay`。

## 变更范围

- `crates/me-editor/src/headless_composite_collider_2d/runtime/remaining.rs` 提供 `co_04`、`co_05`、`co_06`。孔洞、离散岛、圆与双轴胶囊、成员移动、持续重叠、失效回退共六个独立 RON 夹具，保留 25 个 F0／固定步样本。
- `crates/me-physics/src/world2d.rs` 提供只读 Rapier 句柄存活检查。CO-06 同时检查旧代的求解器存活和反向索引，并以稳定作者 ID、计数、保留关系及事件类型写入回执。

| 用例 | 报告变体及固定步 |
| --- | --- |
| CO-04 | `co04-hole` F0–F3 |
| CO-05 | `co05-islands` F0–F1，`co05-curves` F0 |
| CO-06 | `co06-move` F0–F3，`co06-overlap` F0–F4，`co06-fallback` F0–F8 |

## 验证和复跑

- `git diff --cached --check` 与 `rustfmt --edition 2024 --config skip_children=true --emit stdout crates/me-editor/src/headless_composite_collider_2d/runtime/remaining.rs` 退出 `0`。既有物理真值曾在 `docs/testing-batches.md` 记录 11 个场景通过，覆盖基础物理行为。
- 本地无图形回放使用 `cargo run --locked --offline --message-format=short -q -p me-player --example co04_06_local -- --nographics`。临时驱动使用生产 RON 加载、场景还原、物理插件，以及 `26aa051a288e839682d788c4ec59f092b9be88b0` 的共享采样器。原始日志和回执位于 `tmp/docs-artifacts/composite-collider-2d/subtask_6ec30677/`。
- 首次命令退出 `101`。示例编译报 `E0599`，解析到的 `PhysicsWorld2D` 缺少源码中新增的 `collider_handle_is_live`。`cargo metadata --locked --offline --no-deps --format-version=1` 退出 `0`，确认 `me-physics` 来自本工作树并复用共享 `target`。第一次复跑的会话结束时没有退出码或回执，重新排队的票据在编译前取消，命令退出 `-1`。本任务未取得新增用例的运行通过证据，首轮诊断保存在 `headless-replay.log`。
- 同一冻结候选的真实 Editor／Player 入口和跨包回归归入 QA 批次。复跑命令为 `crew-build -- python scripts/verify-composite-collider-2d.py --editor <Editor.exe> --player <Player.exe> --output tmp/docs-artifacts/composite-collider-2d/<候选目录>`。验收对账应按稳定 ID、变体、固定步、句柄关系比较，忽略跨端分配的原始句柄数值。
