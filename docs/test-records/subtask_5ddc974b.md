# Scrollbar Game 与 Player 状态绘制

任务 `subtask_5ddc974b`，按 Canvas Scrollbar 主体 §2 和 UE「Game／Player 状态与命中」交付。

## 变更范围

- `crates/me-ui-bridge/src/canvas_draw/scrollbar.rs` 消费 `CanvasFrame::scrollbar_status` 与 `CanvasRuntime::selectable_visual_state`，使用同帧轨道和手柄局部矩形。实现默认色、握纹、Hover 内线、Pressed 压线、连续焦点线、满轨止位和禁用斜线。
- `crates/me-ui-bridge/src/canvas_draw.rs`、`canvas_draw/stream.rs`、`canvas_draw/effects.rs` 在共享 Canvas 顺序中提交状态，复用投影、矩形 Clip、图片遮罩和 CanvasGroup 透明度。原轨道和 Handle 图片的颜色提交由派生状态替换，作者字段与遮罩 stencil 边界保留。
- 断链按共享诊断显示短原因，纵轨文字沿长轴向下阅读。空间不足时回退到 `! Unavailable`，进一步缩窄时只显示 `!`。装饰只提交渲染图元。

## 验证范围

- 定向命令 `cargo test --locked --offline -q -p me-ui-bridge --lib --message-format=short scrollbar_paint -- --test-threads=1`，使用主工作区共享 `target/`。
- `crates/me-ui-bridge/src/canvas_draw/scrollbar/tests.rs` 覆盖状态优先级、几何和诊断回退，并通过真实共享绘制流离屏取样，核对 Track、Handle、祖先 Clip、旧手柄位置、Hover、Press、拖出、Cancel、满轨和禁用。像素读回在用例内断言。
- 首轮临时运行时快照编译退出 101，`canvas_scrollbar.rs` 访问 `CanvasNode` 私有字段触发 E0616，用例未执行。原始输出为 `tmp/docs-artifacts/canvas-scrollbar/subtask_5ddc974b/paint.log`。同命令切换到已修正的运行时快照复跑，待实测回填。
- 合流后由 `task_e7783d35` 使用冻结双端候选执行 SB-05～07，覆盖实际宿主同帧状态、输入与像素，以及 200 px Inspector。风险集中在待定轨道按压、失效帧的捕获清理和非整数缩放下的文字可读性。
