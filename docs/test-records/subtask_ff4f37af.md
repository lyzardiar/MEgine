# subtask_ff4f37af · Canvas 像素对齐共享绘制与命中

实现候选为包含本记录的提交。策划真值见 [Canvas 像素对齐 §2–§4](../designs/canvas-pixel-snap.md)。

## 变更与范围

- `crates/me-ui-bridge/src/canvas_projection.rs`、`canvas_nodes.rs`、`canvas.rs` 在实际 Overlay 目标逐边取整。父子布局沿用连续坐标。直角映射保留轴交换和方向。对齐后的本体和硬裁剪在目标像素中按左上包含、右下排除判定。
- `crates/me-ui-bridge/src/canvas_draw.rs`、`canvas_draw/effects.rs`、`canvas_draw/stream.rs` 和 `crates/me-ui/src/canvas_clip.rs` 传递轴对齐裁剪的目标边界。`canvas_mask.rs`、`canvas_scroll.rs`、`canvas_scrollbar.rs` 使用同一裁剪判定。
- `crates/me-ui-bridge/src/canvas_pixel_snap_tests.rs` 从 `canvas_raw_image.rs` 接入测试。程序生成红色 Image 和纯绿静态 RawImage。定向用例调用共享 `layout_screen`、`append_screen_primitives` 和指针派发入口。输入尺寸为 `640×360 @ 2×`、`480×270 @ 1.5×`。另测 `320×180` 窗口槽与 `640×270` 目标的双轴换算。

## 本次快速检查

| 命令 | 实际结果 | 退出码 |
| --- | --- | --- |
| `cargo check -p me-ui-bridge --message-format=short` | 通过。报告 1 条既有的 `canvas_virtual_list_script.rs` 未使用导入警告 | 0 |
| `cargo test -q -p me-ui-bridge --lib canvas_pixel_snap -- --nocapture` | 2 通过，0 失败，171 个用例由过滤器排除，耗时 2.66 秒 | 0 |
| `git diff --cached --check` | 通过 | 0 |

两档共通过 60 个 RGBA 采样点。定向用例共通过 80 组命中与实际 `Click` 断言。

- CPS-01～04 对齐边、共边归属、互换绘制顺序、硬裁剪和关闭后的连续边通过。
- CPS-05 拉伸子节点从连续父布局求解，目标边通过。
- CPS-07 两档 90° 左边命中、右边落空。45° 开关前后图形区域逐行 RGBA 相等，中心命中，外接框角点落空。
- CPS-08 两档裁剪宽度均为 0。开启时子节点像素为黑且落空，关闭裁剪时对应位置为红并派发 `Click`。

`cargo` 继承共享增量缓存 `G:\work\github\MEgine\target`。测试日志位于 `tmp/docs-artifacts/subtask_ff4f37af/cargo-test.log`，SHA-256 为 `6b35866f77e9f0027291f1cf822ee831aa8eede8775e5a869152e004da73c214`。RGBA 在内存中逐通道比较。

## 待批次验证

- 以同一候选完成 CPS-06 旧档重载和 CPS-09 Camera、World、Scene 冻结基线对比。
- Editor Game 与 Player 各自的离屏集成以及 Inspector 的撤销、重做、保存与重开，按策划和视觉用例执行。
