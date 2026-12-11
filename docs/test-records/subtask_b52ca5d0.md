# subtask_b52ca5d0 · AE2 Inspector 与 Scene 2D 作者入口

## 变更与范围

- `crates/me-editor/src/physics_2d/area_force.rs` 复用组件、数字与掩码控件。添加要求选中场景实体。区域反馈按优先级显示，启用框始终读取组件值。编辑态使用即时物理变换，播放会话检查已注册的 Collider。
- `crates/me-editor/src/{controls.rs,controls/window.rs,physics_2d.rs}` 接入数值拖动草稿。释放时提交，Esc 或窗口失焦清除草稿。
- `crates/me-editor/src/physics_2d/wireframe.rs` 复用有效 Collider 的中心、物理角度与 `world_direction`。就绪画青色实线，停力画灰色虚线杆和实线箭翼。
- `crates/me-editor/src/{composite_scene.rs,viewport_tabs.rs,polygon_vertices/overlay.rs}` 保留选中 Sensor 的物理轮廓和编辑手柄，避免与 Composite 回退或顶点作者轮廓重复。
- `crates/me-editor/src/physics_2d/{area_force/tests.rs,wireframe_area_tests.rs}` 通过无窗口 Inspector 与 Scene 树、输入路由、事务和归档重开验证 [AE2-U01 至 U07](../designs/area-effector-2d-ue.md#5-无头验收)。

## 定向检查

```powershell
cargo test -q -p me-editor --bin me-editor --message-format=short -- physics_2d::area_force::tests physics_2d::wireframe::area_tests composite_scene::tests --show-output
git diff --cached --check
git diff --cached --name-status -- docs
```

无窗口定向测试退出 0，13 项通过、0 项失败。200、280、300 逻辑 px 内容区均通过控件位置与命中断言。正反 Tab、Layer 31、添加移除、撤销重做、拖动提交和取消、区域资格恢复、播放只读、Scene 与 Game 可见范围、场景与 Prefab 覆盖重开均通过。10 个变更的 Rust 文件通过 `rustfmt --edition 2024 --emit stdout --config skip_children=true` 语法解析，退出 0。暂存空白检查退出 0。暂存文档只有本回执。

| 世界锚点与朝向 | 缩放距离 | 屏幕锚点（逻辑 px） | 屏幕尖端（逻辑 px） |
| --- | ---: | --- | --- |
| `(3.5, 5)` / `120°` | 20 | `(566.667, 133.333)` | `(548.667, 102.156)` |
| `(3.5, 5)` / `120°` | 40 | `(508.333, 216.667)` | `(490.333, 185.490)` |
| `(3, 2)` / `300°` | 20 | `(550.000, 233.333)` | `(568.000, 264.510)` |
| `(3, 2)` / `300°` | 40 | `(500.000, 266.667)` | `(518.000, 297.844)` |

四组投影的箭杆长度与 36 逻辑 px 相差小于 0.01 px，锚点及尖端与独立投影各相差小于 0.01 px。停力虚线、箭翼、凹口和箭杆裁剪断言通过。单步发布后锚点更新为 `(-1, -0.5)`，屏幕锚点和尖端为 `(416.667, 316.667)`、`(447.844, 298.667)`。

日志为 `tmp/docs-artifacts/subtask_b52ca5d0/me-editor-ae2.log`，SHA-256 为 `b694c8f199fb0fa5cdf0b0f9d28fc275f2586cacaa81d9e16fe4e234e05d58f3`。本次重开夹具位于 `tmp/docs-artifacts/subtask_b52ca5d0/author-100968/`。

## 集成批次取证

以下项目待集成候选验证。定向 UI 树覆盖布局和输入路由，候选画面用于验证实际渲染效果及 Player 的可见范围。

- 使用同一集成提交的 Windows Editor 和 Player，记录两个二进制的 SHA-256。运行 `--nographics --verify-physics-2d-area-force`，通过 `--area-force-project assets/physics-2d-area-force` 复用固定步和作者事务夹具。对照 AE2-03 和 AE2-04 的运行与归档结果。
- Editor 用 `--capture-editor` 留存有效、停力、缺失、凹形区域和重开状态。按 AE2-U01 与 U05 记录三档 Inspector 宽度、两组物理位姿、两档缩放及投影坐标。保留 Gizmos 关闭、Scene 3D、Game 停靠与最大化的范围证据。
- 用同夹具执行 Player `--headless-capture`，检查区域轮廓和箭头均缺席。完整命令样式见 [AF 离屏回执](task_bf15c973.md#af-04-子单复核与冻结画面)。归档重开夹具写入 `tmp/docs-artifacts/subtask_b52ca5d0/author-<PID>/`，集成原始证据留在 `tmp/docs-artifacts/task_a566a19e/`。
