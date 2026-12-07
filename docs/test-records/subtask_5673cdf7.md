# subtask_5673cdf7 · 2D 表面效应器物理实现

## 变更范围

- `crates/me-physics/src/lib.rs`、`crates/me-physics/src/surface_effector2d.rs` 公开作者组件和世界方向 helper，支持 Serde 与 rkyv。
- `crates/me-physics/src/world2d.rs`、`crates/me-physics/src/world2d/{one_way,step,surface_effector}.rs` 同步平台资格和速度，按位合并接触钩子，在边界与单向过滤后写入每条保留接触的切向速度。配置变更唤醒输送目标发生变化的动态接触体。效应器移除时保留接触钩子到清除旧目标的固定步完成。
- `crates/me-physics/src/world2d/surface_effector/tests.rs` 覆盖 SFE-01～08 的单包定向场景，以同一物理步骤的位移、速度、事件、查询或原生求解接触字段作断言。

## 本次快速检查

| 命令 | 实际结果 | 退出码 |
| --- | --- | --- |
| `rustfmt --edition 2024 --emit stdout crates/me-physics/src/surface_effector2d.rs crates/me-physics/src/world2d/surface_effector.rs > $null` | Rust 语法解析通过 | 0 |
| `git diff --cached --check` | 暂存差异检查通过 | 0 |
| `cargo check -p me-physics --message-format=short`（首次） | `world2d/one_way.rs` 共享钩子更新触发 E0502，已拆分句柄收集与更新 | 1 |
| `cargo check -p me-physics --message-format=short`（复查） | 通过，Cargo 报告 dev 检查耗时 2.59 s | 0 |
| `cargo test -q -p me-physics sfe_` | 11 通过，0 失败，107 已过滤 | 0 |
| `& $testBinary --quiet one_way2d_tests::` | 13 通过，0 失败 | 0 |
| `& $testBinary --quiet world2d::edge::tests::` | 5 通过，0 失败 | 0 |
| `& $testBinary --quiet world2d::polygon::tests::` | 7 通过，0 失败 | 0 |

使用共享 Cargo 缓存 `G:/work/github/MEgine/target/`，在同一测试产物上执行单向与边界回归。`$testBinary` 为 `$env:CARGO_TARGET_DIR/debug/build/me-physics/fb4439f6e2d7e833/out/me_physics-fb4439f6e2d7e833.exe`，SHA-256 为 `b1bff471a97d367729840c46883d147e2cbdd4d518266c88a6e7aef8a6a6523f`。定向日志由命令直接输出。

## 待批次验证

制作人合批时结合作者组件归档、独立真值夹具及双端候选运行验证。重点对账导出后组件字段以及 Editor 和 Player 的固定步轨迹与事件。
