# subtask_ac82f7f9 Scrollbar 同帧几何与 ScrollRect 轴同步

## 变更范围

- `crates/me-ui-bridge/src/canvas_scrollbar.rs` 提供帧状态、类型化故障、Handle 呈现查询、根轨道命中和单轴设值。
- `crates/me-ui-bridge/src/canvas.rs` 与 `canvas_nodes.rs` 在最终布局后发布滚动条状态。轨道命中使用当前逆投影、半开矩形与 Clip 链。
- `crates/me-ui-bridge/src/canvas_scroll.rs` 与 `canvas_fit_scroll.rs` 用现有 ScrollRect 几何同步绑定轴，处理缩放后有溢出、内容容纳和恢复溢出的连续布局。

## 接线约定

- 路由单在 `crates/me-ui-bridge/src/lib.rs` 注册 `mod canvas_scrollbar;`，并公开导出 `CanvasScrollbarStatus`、`CanvasScrollbarIssue`。
- `CanvasFrame::scrollbar_status(entity)` 的矩形在根轨道 Y-up 局部空间。有效目标包含 ScrollRect、视口与内容实体。`CanvasFrame::scrollbar_handle_owner(entity)` 给出应按派生矩形呈现该 Handle 的根。断链状态也保留该呈现关系，根状态的 `handle_rect` 为空。
- 路由先确定反向绘制顺序下的命中根，再用 `scrollbar_hit` 区分手柄与裸轨道。`set_progress` 返回是否实际调整，由路由重建帧并读取真实结果。尺寸同步随帧布局完成。

## 校验

- `cargo check -p me-ui-bridge --message-format=short` 退出 `0`。复用共享 `target/`，本地按路由契约临时注册和导出模块。检查报告待接线的路由方法共 4 条未使用警告。
- `rustfmt --edition 2024 --config skip_children=true --emit stdout <五个 Rust 变更文件>` 语法解析退出 `0`，沿用文件原格式。
- `cargo test -q -p me-ui-bridge --lib canvas_scrollbar::tests::scrollbar_same_frame_geometry_and_axis_sync -- --exact` 首次退出 `1`，测试模块缺少 `UiImage` 导入。补齐后用 `cargo test -q -p me-ui-bridge --message-format=short --lib canvas_scrollbar::tests::scrollbar_same_frame_geometry_and_axis_sync -- --exact` 重跑，退出 `0`，1 通过、0 失败、102 筛除。两次均按路由契约在本地临时注册模块。
- SB-01 实测视口 `100 px`、内容 `400 px` 时手柄占 `25%`，设为中点后，目标轴位移 `150 px`。SB-03 在常规及 fitted 路径均通过 `400 → 250 → 80 → 400 px` 的缩放、容纳和恢复断言，位移为 `150 → 75 → 0 → 0 px`。同时通过轴隔离、同轴镜像、手柄作者字段、半开边界、旋转裁剪、零长手柄及 Missing 稳定 ID 断言。
- 批次候选仍需验证真实输入、捕获取消、运行绘制与双端一致性。该测试用例直接调用共享设值入口。
- 本次局部验证仅产生命令行输出，未生成抓帧或运行产物。
