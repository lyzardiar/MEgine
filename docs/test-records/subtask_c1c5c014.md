# subtask_c1c5c014 · AspectRatioFitter 共享逐帧脚本与采样

## 实现与调用

- `crates/me-ui-bridge/src/canvas_aspect_ratio_probe.rs` 暴露 `AspectRatioProbe::load`、`parse` 和帧字段。帧 ID 在脚本内唯一。节点和滚动查询使用场景中唯一的 `SceneName`。报告记录场景存档 ID 和名称，内存夹具可用唯一名称对账。
- `crates/me-ui-bridge/src/canvas_aspect_ratio_probe/edits.rs` 定义 `before` 操作。每帧先检查所有编辑目标和所需组件，再按脚本顺序修改。操作覆盖矩形尺寸、锚点、偏移和旋转、投影缩放、布局组和内容适配控制、矩形裁剪、Aspect 模式和原始比例。
- `crates/me-ui-bridge/src/canvas_aspect_ratio_probe/sample.rs` 定义用 Serde 序列化的报告。节点记录轴来源、降级原因、滚动前后父局部矩形、投影四角、裁剪、文本行数和作者值。点记录命中身份，滚动记录偏移、余量、归一化位置及内容和视口尺寸。
- `crates/me-ui-bridge/src/lib.rs` 导出模块，`crates/me-ui-bridge/src/canvas_content_fit.rs` 让现有轴来源枚举可直接序列化。`crates/me-ui-bridge/tests/canvas_aspect_ratio_probe.rs` 覆盖解析错误、整帧编辑预检及从已完成的滚动帧采样。

脚本示例

```ron
AspectRatioProbe(
    frames: [
        (
            id: "ar06-resize",
            before: [SizeDelta("Content", (320.0, 90.0))],
            input: "[Frame([Move(80.0, 130.0), StepMs(16)])]",
            nodes: ["Content", "Tail"],
            points: [(id: "tail", target: (80.0, 178.0))],
            scroll: ["Scroll"],
            capture: true,
        ),
    ],
)
```

Editor Game 和 Player 依次调用 `frame.apply_before(&mut world)`、通过现有回放路径调度 `frame.input`（需要转移所有权时用 `std::mem::take`），然后按正常宿主流程完成变换传播、输入和渲染更新。对将要捕获的视图调用 `frame.sample(&world, runtime)`。采样直接读取该 runtime 的 `CanvasFrame` 和滚动状态。探针点和投影输出统一为左上原点的渲染目标像素，采样内部映射到宿主窗口命中坐标。`capture` 由宿主执行离屏抓帧，点 ID 可作为像素采样键。

## 本次快速检查

- `cargo test --locked -q -p me-ui-bridge --test canvas_aspect_ratio_probe` 使用共享 `target/` 在后台执行，3 项通过、0 项失败，退出 0。确认错误会定位到帧或编辑序号，采样时不会重新布局，AR-06 缩宽首帧将滚动余量从 260 降为 80、偏移从 180 钳到 80，裁剪内点命中尾项、裁剪外点未命中。测试也核对了文本行数、场景存档 ID 和非法比例的 JSON 表示。
- `git diff --cached --check` 退出 0。`git diff --cached --name-status -- docs` 退出 0，暂存文档只有本任务记录。
- 原始日志和退出码已同步至主工作区 `tmp/docs-artifacts/canvas-aspect-ratio-fitter/subtask_c1c5c014/`。`targeted.log` 的 SHA-256 为 `fa3987b5c079e96d4a736af36f610b22efdcebe1b8bbe77593fcba816fed77aa`。

## 待批次验证

两宿主接线、AR-01～07 的逐帧像素对比、投影场景与 AR-08 历史档回放由验收批次执行。本模块要求调用方在下一帧编辑前采样，并且夹具选择器名称在场景内唯一。
