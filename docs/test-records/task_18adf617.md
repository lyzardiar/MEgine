# task_18adf617 · 复合碰撞体 2D 静态并集与固定步运行时

## 合流与接口

- `30c15651e47f8bd27c006182a29b42fa24955721` 提供 `crates/me-physics/src/composite2d_geometry.rs` 及 `composite2d_geometry/` 的量化并集、离散岛与孔、面积和分解校验。`Cargo.toml`、`Cargo.lock` 声明该算法使用的锁定依赖。
- `56387452213289600aec20817b77b823397c3b50` 接入 `crates/me-physics/src/composite2d.rs`、`lib.rs`、`world2d.rs` 和 `world2d/composite.rs`。普通槽仅在组发布成功后接管。固定步和第 0 帧使用同一同步过程，组配置的材质及过滤可原地更新。
- `colliders2d.rs`、`queries2d.rs`、`events2d.rs`、`world2d/polygon.rs` 与 `world2d/step.rs` 在线接入最终边界查询、求解接缝过滤和窄相后的实体对事件。接管只影响普通槽，Tilemap 块保留自身归属。换代立即撤下旧句柄和反向索引，逻辑事件持续性在同一固定步结算。
- 父单在 `world2d/composite.rs`、`world2d/polygon.rs`、`world2d/step.rs` 与 `events2d.rs` 将被接管来源同实体的 Tilemap 块纳入步末传感器复核。从块进入组或从组回到块时，两侧依据同一时刻的姿态各自结算事件。块仍使用自身句柄、层、掩码和实体身份。
- 作者与后台探针共用 `PhysicsWorld2D::{composite_snapshot, composite_group_issue, composite_member_status}`。快照包含代次、世界空间环、填充面积、当前 Rapier 句柄。查询、诊断和回退均以当前已发布代次为准。
- `ec7fdf0a616aeeaee8806a91abb73eaaa199fcfc` 提供 CO-01～06 的固定步回归。`crates/me-physics/src/world2d/composite_tests.rs` 保留可独立执行的 11 个场景，并增加一个按名输出场景结果的定向入口。

## 快速检查

- 三条 `git merge-base --is-ancestor <子提交> HEAD` 均退出 0。基线 `origin/rewrite/v2@2e8fc51` 的合入预检退出 0。
- `git diff --check`、`git diff --cached --check` 和对父单 5 个 Rust 文件执行的 `rustfmt --edition 2024 --emit stdout --config skip_children=true <文件>` 均退出 0。
- 已复用运行时子单 `cargo check --locked --offline -p me-physics --tests --message-format=short` 的通过回执。父单以下命令运行一个 `me-physics` 定向无头用例，复用共享 `target/`。

```powershell
cargo test --locked --offline -q -p me-physics --lib --message-format=short -- world2d::composite_tests::composite_fixed_step_co_01_through_06 --exact --ignored --nocapture
```

- 首轮退出 101，10 项通过。CO-06 的 `MergedRects` 并存场景在固定步 3 只观测到组 Enter，缺少 Tilemap Exit。Tilemap 传感器事件当时仍使用 Rapier 步内早期交叠结果。初次日志位于主工作区 `tmp/docs-artifacts/composite-collider-2d/task_18adf617/co-01-06-initial.log`，SHA-256 为 `a433522229ffe8e9da2a6334bde25edb1107ce8411b7b22b274e8c58e8a5914d`。
- 修复后以同一命令复跑，退出 0。1 个定向测试通过，汇总 11 项通过、0 项失败，测试执行 0.17 秒。通过日志为同目录的 `co-01-06.log`，SHA-256 为 `34711d21d9ae803a6f778611a71f5e02456ce2572c578157e787e70afde4b92a`。

| 用例 | 复跑验证结果 |
| --- | --- |
| CO-01 | 210 个固定步的位置、速度及支撑法线均满足规格。组与圆仅 1 次 Enter，滑动期 0 次 Exit，代次和句柄保持。 |
| CO-02 | 重叠域面积、唯一查询归属、出入射线和双向掩码均通过，传感器穿越仅产生 1 次 Enter 和 1 次 Exit。 |
| CO-03 | 第 0／1 步的凹域空隙、射线 TOI／法线、Polygon 正逆绕序与继承镜像均通过。 |
| CO-04 | 一岛一孔、面积 12，孔中心无命中且边界包含，内孔射线法线及传感器事件均符合真值。 |
| CO-05 | 离散与点接岛共用组身份，点和射线只返回一组。圆及双轴胶囊的极点和曲边误差满足规格。 |
| CO-06 | 材质与过滤原地更新，换代撤销旧句柄与反向索引，持续接触 0 次重复事件。禁用／构建失败／解组／删除回退，以及矩形块和轮廓块的实际查询和传感器身份均通过。 |

## 待批次验证

`task_a8ed49a2` 交付规格 §6 的驱动和无头入口后，固定同一提交的 Release Editor／Player，在仓库根目录执行以下复跑。批次同时覆盖 CO-07、独立 Collider、Polygon 与 Tilemap 回归。近退化几何跨运行精度回退、碰撞求解法线、归档后第 0 帧身份仍是下游的重点。

```powershell
crew-build -- python scripts/verify-composite-collider-2d.py --editor $editor --player $player --output tmp/docs-artifacts/composite-collider-2d
```
