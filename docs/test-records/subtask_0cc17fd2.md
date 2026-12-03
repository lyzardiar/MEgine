# subtask_0cc17fd2｜复合碰撞体 2D 定向回归

新增 `crates/me-physics/src/world2d/composite_tests.rs`，依据 `docs/designs/composite-collider-2d.md` §5 编写 10 个无头 ECS 用例。固定步为 `1/60 s`，用 `SceneRecordId` 绑定成员。运行时交付注册 `world2d::composite_tests`。

| 规格 | 断言范围 |
| --- | --- |
| CO-01 | 第 0 帧面积、外环和共享边消除。逐步核对 210 步的位置、横向速度与支撑法线，整个滑动期恰好一次 Enter、零 Exit，稳态组代次和句柄保持。 |
| CO-02 | 重叠域面积、点查唯一归属、入射与实心／非实心出射。组层、源层及组／来源排除，双向掩码分别阻断，传感器过重叠区只产生一对 Enter／Exit。 |
| CO-03 | 凹域的空隙、射线点位、TOI、法线、面积与外环／孔数量。第 0 帧和第一步复跑三个矩形与等价 Polygon 的两种绕序和继承镜像。 |
| CO-04 | 孔内为空、孔边界包含、孔壁两种射线的 TOI 与法线，面积 12，一岛一孔。孔心无事件，移入实心只产生一次 Enter。 |
| CO-05 | 离散岛与点接岛保持双环、点和射线按组去重。逐边计算圆和双轴胶囊到解析轴线的最大内接偏差，检查四向极点 TOI 与法线。 |
| CO-06 | 平移与移除成员、解组、禁用、超曲边分段上限的整组回退、恢复、删除和缺失绑定。核对代次、旧句柄、反向索引、查询及精确事件。共实体 Tilemap 的矩形块和轮廓块均保留块句柄、查询和事件身份。 |

## 快速检查

- `rustfmt --edition 2024 --emit stdout --quiet crates/me-physics/src/world2d/composite_tests.rs` 退出码 `0`，可解析新模块。
- `python -`（内联真值核对）退出码 `0`，核对 10 个入口、7 组矩形面积、传感器路径步序、210 步理想终点和两处曲率预算。
- 暂存区 `git diff --cached --check` 退出码 `0`。本轮无运行产物。

## 合流后验证

主程序在运行时模块注册合入后执行 `cargo test -q -p me-physics --lib world2d::composite_tests::co_`，可用 `world2d::composite_tests::co_06_` 单独复跑 CO-06。本任务未执行 Cargo 定向用例，无运行退出码。重点核对报表中的实际求解法线、换代后事件净变化及轮廓块传感器交叠。原生 Editor／Player Release 由 QA 验收，证据目录沿用 `tmp/docs-artifacts/composite-collider-2d/`。
