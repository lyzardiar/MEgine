# subtask_85a17aa9 SM-06 绘制来源光场切片

## 实现范围

- `crates/me-gpu/src/ordered_quad.rs` 从提交实例的材质标志解码光照启用位和切片。`crates/me-gpu/src/ordered_quad/stream.rs` 在临时流及持久缓冲中采集切片，仅合并相邻且切片相同的来源区间。`crates/me-gpu/src/draw_truncate.rs` 将切片随 `OrderedDrawSource` 交给观察器。
- `crates/me-render/src/frame_debugger.rs` 与 `crates/me-render/src/frame_debugger/ordered.rs` 公开 `QuadSourceSpan.lightmap_slice`，旧报告缺省读为 `None`，序列化时省略 `None`。沿用已有来源实体、Sprite 切片、排序键、法线页和绑定字段。
- `crates/me-render/src/frame_debugger_tests.rs` 增加旧 RON 来源区间兼容用例，覆盖缺省字段、`None` 省略和 `Some(0)` 往返。

## 检查与待测

- `git diff --check` 与 `git diff --cached --check` 退出 0。
- `cargo check -p me-render --tests --message-format=short` 使用平台共享 `target/`，退出 0，`dev` 阶段用时 37.25 秒。检查覆盖 `me-render` 测试目标和依赖 `me-gpu`。
- 兼容用例的运行留给批次。复跑命令为 `cargo test -q -p me-render frame_debug_source_span_lightmap_slice_ron_is_backward_compatible`。
- SM-06 离屏批次需核对 Lit 光场切片及同来源异切片分段、Unlit 字段省略、来源排序键和法线绑定，并按设计 §5 比较遮罩像素、硬阴影计数及末步回放。风险集中在临时流和持久缓冲的来源分段。批次原始取证放在 `tmp/docs-artifacts/sprite-mask-2d/`，本次快检未生成抓帧产物。
