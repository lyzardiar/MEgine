# subtask_31daa96d · SpriteShape2D 闭环几何核与诊断接口

## 变更路径

- `crates/me-base/src/lib.rs` 导出 `spline_shape_2d`。
- `crates/me-base/src/spline_shape_2d.rs` 定义作者数据、参数和诊断类型，完成环去重、自交检测、绕向归一和耳切。
- `crates/me-base/src/spline_shape_2d/sampling.rs` 提供有效切线、控制段中点二分和全环有界采样。
- `crates/me-base/src/spline_shape_2d/stroke.rs` 构建累计弧长、内外轨、三态连接和转角补片。
- `crates/me-base/src/spline_shape_2d/tests.rs` 覆盖规格 §5.3 的四个定向场景。

## 局部验证

| 命令 | 实际结果 | 退出码 |
| --- | --- | --- |
| `rustfmt --edition 2024 --emit stdout crates/me-base/src/spline_shape_2d.rs` | 模块及子模块可解析 | 0 |
| `python scripts/check-arch.py` | 检查 25 个 crate，0 错误，44 条警告均来自本次未改动的文件 | 0 |
| `cargo check --locked -p me-base --message-format=short` | 单包快检通过 | 0 |
| `cargo test --locked -q -p me-base --lib spline_shape_2d::tests::` | 4 通过，0 失败，27 过滤 | 0 |
| `git diff --cached --check` | 暂存区差异检查通过 | 0 |

## 待批次验证与风险

- 下游批次验证渲染、场景归档和 Scene Gizmo 的接口消费，以及 Editor 和 Player 的离屏像素一致性。
- 曲线在达到单段深度 5 或全环 512 条弦的上限后，部分叶片误差上界可能高于请求公差。采样接口保留每条弦的误差上界和深度。
- 本地验证使用命令输出，未生成截图或测试结果文件。
