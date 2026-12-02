# subtask_22174e55 · Scrollbar 200 px Inspector 布局与有效读数

- `crates/me-editor/src/inspector_standard_controls.rs`、`inspector_standard_controls/scrollbar.rs` 及其子模块使用标准组件头、同批作者事务 ID 和 `::` 冒泡。绑定槽显示稳定 ID，保留定位、重绑、清空与槽位诊断。`inspector_canvas_controls.rs` 和 `inspector_canvas_controls/appearance.rs` 复用路径省略和悬浮提示。`screen_reader/shell.rs` 映射头部复选框的 `Interactable` 名称和状态。
- `scrollbar/readings.rs` 从已有 Canvas 帧读取对应 ScrollRect 的实际滚动几何，并校验目标、视口、内容和 Canvas 同源。绑定时显示只读进度、手柄比例和溢出，缺有效帧显示 `—`。独立值沿现有作者事务，Play 保留定位和只读值。
- 定向验证命令为 `cargo test --locked --offline -q -p me-editor --bin me-editor --message-format=short --config profile.test.package.me-script.debug=0 --config profile.test.package.me-editor.debug=0 -- inspector_standard_controls::scrollbar::tests --test-threads=1`。覆盖 200 px 边距、字段及按钮矩形、间隙及中心命中、宽栏布局、Missing 文案、Play 热区和固定 Canvas 帧的进度／尺寸／溢出。
- `git diff --check`、七个 Rust 文件的语法解析及 `python scripts/check-arch.py` 均退出 0。候选以创建 `79b914c` 和作者命令 `7ffb10e` 为依赖。首轮退出 101，修复字体参数和测宽闭包类型后成功编译。第二轮退出 101，读数与 Play 用例通过，窄栏用例测得标题 17 px、引用行 y=19 px。改用 `UiTree::set_style` 同步标题与诊断高度后已排队复跑。主工作区原始产物放 `tmp/docs-artifacts/subtask_22174e55/`。
- 待固定 Editor／Player 候选跑 SB-05～07，复核实际 Dock 滚动和遮挡、键盘焦点及实时输入后 HUD、Inspector 与轨道同帧一致。 [200 px 设计真值](../designs/canvas-scrollbar-ue.md#200-px-inspector)
