# 区域定向力｜Scene 方向箭头与投影验证

## 变更与验证范围

- `crates/me-editor/src/physics_2d/wireframe.rs` 在 Scene 2D 的物理线框层绘制方向箭头。编辑态复用 `effective_collider_2d`，Play/Pause 复用已发布 Collider 位姿，再由 `AreaDirectionalForce2D::world_direction` 计算世界方向。复用线框裁剪，箭头绘制节点对指针透明。
- `crates/me-editor/src/physics_2d/wireframe_area_tests.rs` 通过实际 Scene 面板、Game 停靠与最大化路径在离屏 UI 树断言位置、36 逻辑 px 箭杆、7 逻辑 px 箭翼、颜色、虚线间隔和隐藏条件。通过 `TransactionLog` 检查角度和掩码随撤销重做刷新，通过未发布的 ECS Transform 验证 Play/Pause 按物理位姿绘制。

## 复现与证据

```powershell
cargo test -q -p me-editor physics_2d::wireframe -- --nocapture
git diff --check
```

- 定向测试退出码 0，5 通过、0 失败（4 个箭头用例及 1 个既有线框用例），测试执行 0.21 秒。`git diff --check` 退出码 0。编译输出有既有的 `polygon_vertices.rs` 未读字段告警。
- 本地检查在内存中布局编辑器 UI 树，无截图或其他原始产物。冻结候选的实际画面、Inspector 作者链路、Play/Stop 归档恢复及 Player 对照待 AF-04 / AF-05 批次验证。

900 × 600 逻辑 px Scene 视口的定向测试输出。屏幕坐标相对视口左上角，端点与独立计算真值在 0.01 逻辑 px 容差内一致。

| 世界锚点与方向 | 相机距离 | 屏幕锚点 | 屏幕尖端 |
| --- | ---: | ---: | ---: |
| `(3.5, 5)` / `120°` | 20 | `(566.667, 133.333)` | `(548.667, 102.156)` |
| `(3.5, 5)` / `120°` | 40 | `(508.333, 216.667)` | `(490.333, 185.490)` |
| `(3, 2)` / `300°` | 20 | `(550.000, 233.333)` | `(568.000, 264.510)` |
| `(3, 2)` / `300°` | 40 | `(500.000, 266.667)` | `(518.000, 297.844)` |
