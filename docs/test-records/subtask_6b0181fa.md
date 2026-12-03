# subtask_6b0181fa · RigidBody2D Game／Player 显示提取接线

## 变更与范围

- `crates/me-render/src/` 的相机、场景绘制和 2D 光照从 `RuntimeDisplayTransforms` 读取本帧位姿，实体缺项时读取权威 `WorldTransform`。Editor Scene 持有权威提取，两种视图共用 Tilemap 区块缓存。
- `crates/me-ui-bridge/src/canvas.rs` 和 `canvas_screen.rs` 使用同一份场景提取选择 Canvas 投影。World Space 根节点应用显示位姿，Camera Canvas 使用已选相机的最终投影，Overlay 使用屏幕投影。
- `crates/me-editor/src/main.rs`、`viewport_scene.rs` 和 `rect_tool_projection.rs` 为 Scene 与编辑工具选择权威提取。Collider Gizmo 读取权威组件。`game_input.rs` 把重新规划后的主相机保留在 Game 提取结果中。Game compositor 和 Player presentation 都消费生产提取，现有无头入口可读取准备提交的场景及已选相机。

## 快检

- `git diff --check` 通过，退出码 0。
- 改动的 Rust 源码使用 `rustfmt --edition 2024 --config skip_children=true --emit stdout <文件>` 解析，退出码 0。
- `cargo test -q -p me-ui-bridge --lib canvas_modes_tests::runtime_display_aligns_sprites_camera_and_canvas_with_authoritative_fallback -- --exact` 通过，1 个通过、0 个失败，退出码 0。覆盖 Sprite 子节点、独立位姿边界、显示相机、三种 Canvas、相机栈、显示缺项、边界及像素取整和会话资源卸载。
- 快检使用共享 `target/`，临时引用同批运行时子单 `subtask_06ea0c68` 的 `crates/me-ecs/src/transform/display.rs`，SHA-256 `677fe9951126f07230ab28f54223ff6e5b2c770cdcf9abb6029476a3707ab5d2`。复验使用合入该生产端后的集成提交。

## 待批次验证

- 随同批显示树生产端及无头入口集成后，按规格 §4–5 运行 RI-06、RI-07 及 Editor／Player 跨包回归。核对实际跟随阻尼和会话切换、Collider Gizmo 对齐及 Canvas 投影。
- 批次产物目录 `tmp/docs-artifacts/rigidbody-2d-interpolation/`。本子单无抓帧或导出包。
