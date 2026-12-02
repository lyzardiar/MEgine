# Scrollbar Game 与 Player 状态绘制

任务 `subtask_5ddc974b`，按 Canvas Scrollbar 主体 §2 和 UE「Game／Player 状态与命中」交付。

## 变更范围

- `crates/me-ui-bridge/src/canvas_draw/scrollbar.rs` 消费 `CanvasFrame::scrollbar_status` 与 `CanvasRuntime::selectable_visual_state`，使用同帧轨道和手柄局部矩形。实现默认色、握纹、Hover 内线、Pressed 压线、连续焦点线、满轨止位和禁用斜线。
- `crates/me-ui-bridge/src/canvas_draw.rs`、`canvas_draw/stream.rs`、`canvas_draw/effects.rs` 在共享 Canvas 顺序中提交状态，复用投影、矩形 Clip、图片遮罩和 CanvasGroup 透明度。原轨道和 Handle 图片的颜色提交由派生状态替换，作者字段与遮罩 stencil 边界保留。
- 断链按共享诊断显示短原因，纵轨文字沿长轴向下阅读。空间不足时回退到 `! Unavailable`，进一步缩窄时只显示 `!`。装饰只提交渲染图元。

## 验证范围

- 定向命令 `cargo test --locked --offline -q -p me-ui-bridge --lib --message-format=short scrollbar_paint -- --test-threads=1`，使用主工作区共享 `target/`。
- `crates/me-ui-bridge/src/canvas_draw/scrollbar/tests.rs` 覆盖状态优先级、几何和诊断回退，并通过真实共享绘制流离屏取样，核对 Track、Handle、祖先 Clip、旧手柄位置、Hover、Press、拖出、Cancel、满轨和禁用。像素读回在用例内断言。
- 首轮和第二轮的运行时快照编译均退出 101，用例未执行。首轮的 `canvas_scrollbar.rs` 访问 `CanvasNode` 私有字段触发 E0616，第二轮的同文件测试缺少 `UiImage` 导入触发 E0422／E0433。原始输出为 `tmp/docs-artifacts/canvas-scrollbar/subtask_5ddc974b/` 下的 `paint.log` 和 `paint-retry.log`。修订后的复跑输入由同批输入、几何、焦点和语义候选组成。
- 修订后以绘制提交 `ff6f51f`、输入 `2913f1f`、几何 `406594d` 与焦点／语义 `46a2990` 的组合快照复跑，退出 0，3 通过、0 失败。400×300 离屏用例确认实际裁剪、旧 Handle 原位无颜色或阴影、根命中、纵向短原因、Hover、两行连续焦点色叠加一行压线、越轨按压及取消、满轨和禁用色，作者 Handle 的 RectTransform 和 UiImage 等值。
- 通过日志为 `tmp/docs-artifacts/canvas-scrollbar/subtask_5ddc974b/paint-final.log`，SHA-256 为 `008012cede93e28affb14bb4cd624f850d9eea4f55df49d0f00b60c5234c728a`。同目录 `upstream-inputs-final.json` 记录 14 个依赖输入，SHA-256 为 `07e079850817240842176bf6f1ba80272cbc7f5c6ab2966f1309394439331fc1`。临时运行时文件已撤下，绘制分支需与上述运行时功能合流。
- 合流后由 `task_e7783d35` 使用冻结双端候选执行 SB-05～07，覆盖实际宿主同帧状态、输入与像素，以及 200 px Inspector。风险集中在待定轨道按压、失效帧的捕获清理和非整数缩放下的文字可读性。
