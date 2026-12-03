# subtask_b02a68be · Scene 权重笔刷与 Rig 草稿事务

## 变更路径

- Scene 图层和证据探针位于 crates/me-editor/src/scene_skin2d_overlay.rs。笔刷面板、投影、路径计算、预览和事务位于 crates/me-editor/src/inspector_skin2d.rs 与同名目录。
- 正式输入接线位于 crates/me-editor/src/controls.rs、controls/weight_brush.rs、controls_ctx.rs、keyboard.rs、control_actions.rs、canvas_ops.rs、scene_document.rs、scene_ops.rs、tile_brush.rs 与 timeline_2d_bones.rs。Rig 草稿复用 timeline_2d_actions.rs 的历史。
- 绑定坐标计算复用 crates/me-render/src/sprite_skin.rs。四槽收尾及带基线的原子发布位于 crates/me-asset/src/sprite_rig.rs 与 sprite_rig/io.rs。
- 定向断言位于 crates/me-editor/src/skin2d_editor_tests.rs 与 inspector_skin2d/brush_math.rs。

## 本次验证

| 命令 | 结果 |
| --- | --- |
| git diff --cached --check | 通过，退出码 0 |
| python scripts/check-arch.py | 通过，退出码 0，25 个包，36 条文件长度软警告 |
| python scripts/check-frost-asset-meta.py | 通过，退出码 0，77 个资产，缺失或错误 0 |
| rustfmt --edition 2024 --emit stdout --config skip_children=true（本任务 Rust 文件，输出丢弃） | 语法解析通过，退出码 0 |
| cargo check -p me-editor --message-format=short | 通过，退出码 0，使用受管共享 target，运行于指针路由拆分前 |
| cargo test -q -p me-editor --bin me-editor weight_brush --message-format=short | 首次编译退出码 1。共享依赖产物缺少 5 个候选 API，另有 LocalTransform 夹具类型错误。修正夹具并更新依赖源码时间戳后，普通命令仍退出 101，仅报 me-asset 的 4 个候选 API 缺失。
| cargo test -q -p me-editor --bin me-editor weight_brush --message-format=short --config profile.dev.package.me-asset.opt-level=1 --config profile.dev.package.me-render.opt-level=1 | 已提交受管队列。命令级配置区分两个依赖的 Debug 产物指纹，复用同一共享 target。 | |

## 待批次验证

- 集成回放以指定 Inspector 按钮和生产探针驱动 WB-01～03，并用冻结候选核验 WB-04、WB-05 的双端离屏证据。Scene 与 Inspector 已按规格 979c114 及状态图例 7c23141 对齐。定向断言增加了 220、239、240 逻辑像素的控件布局及键盘焦点。冻结候选仍需离屏视觉复审。
- 定向测试使用现有临时工程根目录 tmp/docs-artifacts/testing-batches/，用例完成时清理其工程副本。此次无原始抓帧或发布产物。
