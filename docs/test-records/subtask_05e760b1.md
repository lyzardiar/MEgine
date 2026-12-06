# subtask_05e760b1 LineRenderer2D 组件、几何与世界绘制

规格依据为 `docs/designs/line-renderer-2d-round3.md` §1、§2、§5 LR-01～04。

## 变更路径

- `crates/me-render/src/line_renderer_2d.rs`、`line_renderer_2d/tests.rs`、`lib.rs` 提供组件、字段校验、几何摘要、ECS 提取与定向测试。
- `crates/me-render/src/extract.rs`、`frame_2d.rs`、`sprite_pass.rs`、`sorting_group.rs`、`camera_stack_2d/{render,tests}.rs` 接入共用世界流和相机栈层过滤。绝对世界 XY 与线宽来自作者数据，绘制平面及排序键使用提取变换的 Z。
- `crates/me-render/src/frame_debugger.rs`、`frame_debugger/ordered.rs` 记录折线的实际提交事件、实例区间、排序键及分组路径。折线具有独立种类和可选场景记录 ID，实例区间长度即提交的三角形数。
- `crates/me-gpu/src/{draw_truncate,ordered_quad,projected_quad}.rs`、`ordered_quad/stream.rs` 提供纯色投影三角形并保留来源类型，沿用世界流的线性 alpha 混合。

## 验证

| 命令 | 覆盖范围 | 结果 |
| --- | --- | --- |
| `git diff --check`、`git diff --cached --check` | 工作树和暂存区差异 | 退出码 0 |
| `rustfmt --edition 2024 --emit stdout crates/me-render/src/line_renderer_2d.rs > $null` | 新模块与子测试文件语法解析 | 退出码 0 |
| `cargo check -p me-render --message-format=short` | 单包增量检查 | 退出码 0 |
| `cargo test -q -p me-render --lib line_renderer_2d` | 四个定向用例，含离屏渲染、像素回读和 Frame Debug | 最终退出码 0。4 通过、0 失败，88 项过滤，测试运行 1.43 秒。 |

开放与闭合分别得到 2、3 条有效边。半透明开放和闭环接缝的探针红通道均落在 187～189，重复点闭环与基准 RGBA8 完全相同。LR-04 中心像素随层秩、层内顺序、Z、层级和分组反转。Frame Debug 实际提交事件包含独立种类、场景记录 ID、完整排序键和两枚连续三角形。相机栈的 Base／Overlay 折线三角形数为 0／2，冻结回放逐像素一致。

折线无效字段或非有限世界 Z 写入每次提取最多 32 条的 `line_diagnostics_2d`。GPU 像素在内存回读，本单无本地留存的截图或导出包。Editor 与 Player CLI 独立进程对拍、作者编辑和归档验证由后续集成批次覆盖。

两次早期测试退出码为 1。测试闭包复用 `FrameTarget` 导致 E0382，随后 Game 夹具因缺少相机 `WorldTransform` 回退到默认相机。分别改为逐帧构造目标并补齐相机组件，加入活跃相机断言后通过重跑。
