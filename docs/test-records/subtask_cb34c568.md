# subtask_cb34c568 · RectMask2D GPU 混合与模板隔离

## 变更与验证范围

- `crates/me-gpu/src/ordered_quad.wgsl`、`ordered_quad.rs`、`ordered_quad/` 从透视正确插值的 unit corner 恢复共用 Canvas 点，遍历运行时长度的参数纹理。相邻图元可复用同一祖先链，绘制按原顺序提交。空链走原投影管线。
- `crates/me-gpu/src/ordered_mask.rs` 保留原纹理 Alpha／cutoff 判定。可见 Push 在通过判定后对直通颜色的 Alpha 乘覆盖率，隐藏 Push 和 Pop 走原模板管线。阴影、描边在最终颜色合成时应用柔化。
- `crates/me-gpu/src/resources.rs` 为参数纹理预留一个片元阶段绑定，使两组 bindless 页可继续用于柔化管线。
- `crates/me-gpu/tests/canvas_rect_mask_softness.rs` 使用生产渲染器验证 MS-01～05 的 GPU 像素子集、跨参数纹理行及最终效果颜色。硬裁剪链、逻辑矩形与投影由夹具输入。

## 单包检查

- 投影接口依赖提交 `6872a19`，来自父分支 `1792a98`。离屏运行所用 `lib.rs` 和 `projected_quad.rs` 与该提交的 Git 对象一致。
- `cargo test -q -p me-gpu --test canvas_rect_mask_softness -- --nocapture` 退出码 `0`，Vulkan 离屏 `4` 通过、`0` 失败。零值全帧最大通道差 `0`。轴向 `188`、角点和旋转嵌套 `137`、四层 `71`、透视 `184`、2× 映射 `183`、可见模板 `165` 与后序兄弟均通过。颜色真值容差 `1 LSB`，Alpha 精确为 `255`。日志 `tmp/docs-artifacts/subtask_cb34c568/gpu-tests.log`，SHA-256 `bd8dca6bbf8c99376585106889ddb34df3e982da740360c69ad7ba622fbc0a6f`。
- `cargo test -q -p me-gpu --lib ordered_quad_fragment_shaders_translate_to_gles_with_nearest_and_linear_samplers -- --nocapture` 退出码 `0`，`1` 通过、`0` 失败。Naga 成功输出 GLES 3.1 GLSL，涵盖柔化投影顶点、普通／可见模板片元和原片元入口。日志 `tmp/docs-artifacts/subtask_cb34c568/gles-shader.log`，SHA-256 `993dc13ee9cd0383b1eba672fc1d4a0f267385c6d55960c4b72b67c37a553d62`。

## 下游待测

- 父任务合入投影参数与 Canvas 接线后，复验真实旋转 AABB、旧 ScrollRect 滚动、模板 CPU 命中、Overlay／Camera／WorldSpace 和 Frame Debugger 回放。当前用例验证 GPU 输入后的渲染行为。GLES 静态翻译与原生适配器离屏读回分别覆盖各自路径，GLES 设备实跑及同提交 Release Editor／Player 由集成批次验证。
