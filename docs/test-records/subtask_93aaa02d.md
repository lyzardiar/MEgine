# subtask_93aaa02d · SpriteShape2D 有序三角形提交

## 变更范围

- `crates/me-gpu/src/projected_quad.rs` 与 `crates/me-gpu/src/lib.rs` 公开 `WorldProjectedTriangle`，接收已投影的齐次裁剪坐标，沿用 quad 的材质和调试来源。
- `crates/me-gpu/src/ordered_quad.rs`、`crates/me-gpu/src/ordered_quad/stream.rs` 与 `crates/me-gpu/src/ordered_quad/primitive.rs` 接入两种有序提交形式，使用同一 Pass、纹理表分页、光照和 Draw Trace 路径。
- `crates/me-render/src/tilemap/pass.rs` 接受新增的流变体，按已有的外部绘制分支转交 GPU。
- `crates/me-gpu/src/projected_quad/world_tests.rs` 提交 §5.3 定向用例和裁剪坐标、UV 输入边界用例。

## 即时验证

| 命令 | 实际结果 | 退出码 |
| --- | --- | --- |
| `cargo test --locked -q -p me-gpu --lib world_projected` | 2 通过、0 失败、29 被过滤，用例耗时 1.26 秒。 | 0 |
| `python scripts/check-arch.py` | 25 个 crate，0 个错误，43 个现存文件行数告警。此次修改的 Rust 文件均低于告警阈值。 | 0 |
| `git diff --check` 与 `git diff --name-only -- '*.wgsl'` | 空白检查通过，着色器变更列表为空。 | 0 |

离屏用例分别以 `Projected` 和 `Primitives` 提交。各自记录 6 个绘制批次，核对 quad 与三角形交错后的来源顺序、纹理页 A→B→A、光照切片 1。两个 RGBA 像素探针覆盖不同的最近邻源纹素，允许每通道 2 个量化级误差。两个绕序在像素结果中均有贡献。

## 契约差异与待批次验证

- 当前基线的 `ProjectedTriangleInstance` 为 208 字节。`QuadMaterial` 在规格记录的 88 字节上增有 48 字节法线字段，现有 `vs_projected` 使用对应顶点属性。本单沿用现行顶点 ABI，保留同一管线与着色器。
- `me-render` 兼容分支的编译、Editor 与 Player 的 SpriteShape2D 整体离屏对拍、像素相机链路与发布构建由集成批次验证。
- 定向用例在内存读取离屏像素并断言，未产生截图或独立报告文件。
