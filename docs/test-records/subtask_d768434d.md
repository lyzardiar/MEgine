# subtask_d768434d Canvas Image 渐变共享渲染

实现范围为 `canvas-image-linear-gradient-round3.md` §1–2、CIG-01～04。渲染分片依赖 `subtask_b2092f96`（`9e8527e`）提供的 `UiImage.linear_gradient`、方向枚举和合法性检查。离屏联检使用该提交的 `crates/me-scene` 树 `8588f6a7ef12326029f250ccef1997bece5668f5`。

## 变更

- `crates/me-ui-bridge/src/canvas_draw.rs` 及 `canvas_draw/{gradient,stream,drag}.rs` 给显式 Image 的绘制区域传递布局后的整框坐标。保比例、填充和切片只决定可见几何。渐变关闭或归档值非法时沿用原绘制。缺图、反馈诊断、Text 和辅助图元沿用原图元。
- `crates/me-gpu/src/{ordered_quad.rs,ordered_quad.wgsl,ordered_mask.rs}` 在现有材质内传递两端线性直通 RGBA 和可透视插值的轴坐标。普通 Image 与效果源使用同一乘法，效果仍走原覆盖预算。软裁剪对最终色层生效。遮罩片元先按原纹理 Alpha 判定模板接受，再对可见颜色乘渐变。输入端继续使用原始 Sprite Alpha 快照。
- Inspector 可用 `CanvasRuntime::effective_image_tint` 取控件解算后、CanvasGroup 前的 sRGB Tint，再用 `me_ui_bridge::evaluate_image_gradient` 取直通线性 RGBA。预览和 GPU 共用端点解码逻辑。
- Render Texture 写入端经 `crates/me-ui-bridge/src/render_texture.rs` 的 `append_primitives` 把同一套图元交给 `crates/me-render/src/render_texture/pool.rs`。消费端把成功取到的 Render Texture 送入原 Sprite 材质，渐变以消费 Image 的整框为基准。

## 验证

- `cargo test -q -p me-gpu ordered_quad_fragment_shaders_translate_to_gles_with_nearest_and_linear_samplers` 退出 0，1 项通过。覆盖软裁剪顶点入口及普通、遮罩片元的 GLES 转译。
- 暂存 Rust 文件用 `rustfmt --edition 2024 --config skip_children=true --emit stdout` 解析，退出 0。`git diff --cached --check` 退出 0。
- `cargo test -q -p me-ui-bridge --lib canvas_image_gradient -- --nocapture --test-threads=1` 退出 0，6 项通过、0 项失败，165 项按名称过滤。定向用例覆盖实心与纹理、Simple／Sliced／Tiled／Filled、直通 Alpha、非白 Tint、整框坐标、透视软裁剪、Shadow／Outline、源 Alpha 命中与捕获、模板写入和 Render Texture 消费。未启用渐变控制组逐像素一致。日志位于 `tmp/docs-artifacts/subtask_d768434d/bridge-tests.log`，SHA-256 为 `54afcebc7b1f4f29be2850eec21c278550d5b3e66194ee2be7cb4626d8485496`。测试编译报告 `canvas_virtual_list_script.rs` 的未使用导入警告。

## 待集成验证

由 QA 使用共用源场景和 Cook 夹具做冻结 Editor／Player 对照及像素校验。继续验证实际 Render Texture 写入后回采样、Camera Canvas、镜像／旋转、Scaler 与 Pixel Perfect、图集邻片、完整祖先裁剪和模板事件矩阵。
