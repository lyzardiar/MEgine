# subtask_3c205273 复合碰撞体 2D 确定性并集与接触边界

## 实现与运行时接口

- `crates/me-physics/src/composite2d_geometry.rs` 的 `CompositeGeometry2D::build(&[EffectiveCollider2D])` 消费运行时按 `SceneRecordId` 排列的有效世界形状。`rings()` 返回 `CompositeRing2D { vertices, is_hole, island }`，`shape()` 提供世界 XY、单位位姿的 `SharedShape`，`area()` 返回同一运行轮廓的填充面积。
- `contains_point` 和 `cast_ray` 读取最终边界。`contact_normal(piece: u32, point: Vec2, direction: Vec2)` 以 Rapier 子片索引接收世界锚点及本侧外向法线，返回修正后的法线或 `None`。孔边朝孔内，共线边界片交点复用面法线，内部边拒绝支撑。`CompositeBuildError2D::code()` 提供整代回退原因，来源索引对应原输入序列。
- `crates/me-physics/src/composite2d_geometry/union.rs` 实现半偶量化、整数行列式、精确有理数相交及左右覆盖、共边消除与点接触分环。量化网格相对整世界单位原点，超出精确整数计算范围返 `grid_range`。`fill.rs` 验证 f32 转换后的点、嵌套及点接触拓扑，约束三角化后校验面积、边归属与片序，单凸环使用单求解片。
- `crates/me-physics/src/composite2d_geometry/tests.rs` 含 9 个定向用例。`crates/me-physics/Cargo.toml` 和 `Cargo.lock` 将已有锁定的 `num-rational`、`num-traits`、`robust`、`spade` 声明为直接依赖。

## 本次检查与待测

- `git diff --check` 和 `git diff --cached --check` 退出 0。`rustfmt --edition 2024 --emit stdout --config skip_children=true <四个几何模块文件>` 语法解析退出 0，保留仓库现有代码风格。
- 临时在 `crates/me-physics/src/lib.rs` 加入 `pub mod composite2d_geometry;` 后，`cargo check --locked --offline -p me-physics --tests --message-format=short` 复用平台共享 `target/`，退出 0，Cargo 用时 14.99 秒。9 个几何用例随测试目标完成编译。快检后移除临时声明，模块注册随运行时单交付。日志位于主工作区 `tmp/docs-artifacts/composite-collider-2d/subtask_3c205273/cargo-check.txt`。
- 后续批次在运行时注册后用 `cargo test -p me-physics --lib composite2d_geometry::tests` 运行几何断言，并按设计 §5 复验 CO-01／03／04／05 的固定步接缝滑动、镜像探针、孔内空域、曲边及实体归属。重点风险为近退化交点的 f32 运行拓扑转换与 Rapier 接触钩子的索引接线。批次证据目录为 `tmp/docs-artifacts/composite-collider-2d/`。
