# subtask_340d7ad7 · RectMask2D 柔化参数与投影接口

## 变更

- `crates/me-gpu/src/lib.rs` 导出 `CanvasSoftClip`。`crates/me-gpu/src/projected_quad.rs` 校验有效矩形，将每轴运行柔化值限制在 1024 和该轴半边宽以内，输出两行 shader 参数。零值或无有效矩形时返回 `None`。
- `ProjectedQuad` 保留原始单位四边形对应的 Canvas XY 原点和两轴向量，按需共享完整的 `Arc<[CanvasSoftClip]>`。空链无柔化载荷。硬裁剪仍使用原材料、单位坐标和齐次位置。
- `crates/me-gpu/src/projected_quad/canvas_soft_clip_tests.rs` 覆盖 MS-01 的硬裁剪三角形字节等值，MS-02 的单轴、角点、padding 和半宽钳制，MS-03 的四层乘积，以及 MS-04 的透视取点与裁剪顶点位置重建。

## 验证

- 定向命令为 `cargo test --locked --offline -q -p me-gpu --lib --message-format=short -- canvas_soft_clip_ms_`。原始日志位于主工作区 `tmp/docs-artifacts/canvas-rect-mask-softness/subtask_340d7ad7/me-gpu-ms-01-04.log`。
- 首轮退出 101，透视采样闭包的坐标类型触发 `E0271`。坐标参数已显式声明为 `f32`，首轮日志为同目录的 `me-gpu-ms-01-04-initial.log`。
- 复跑退出 0。4 项通过、0 项失败、25 项按过滤条件未运行。MS-03 验证四层覆盖率为 `1/16`，MS-04 验证透视点 `u=3.84` 的覆盖率为 `0.48`，并核对几何裁剪与近裁剪面新增顶点的平面位置。复跑日志 SHA-256 为 `6219ee36ec07f08bb50c15556dd78e024b6d969f443d6efe3b1167743cac8b85`。
- `rustfmt --edition 2024 --config skip_children=true --emit stdout --quiet <本单 Rust 路径>`、`git diff --cached --check` 与 `python scripts/check-arch.py` 的退出码均为 0。
- 批次回归核对真实 GPU 颜色合成、屏幕缩放和 DPI、三种 Canvas 模式，以及实际输入与模板的硬边等值。风险重点是 GPU 接入时采用透视校正插值、保留完整祖先链并且只施加一次覆盖率。
