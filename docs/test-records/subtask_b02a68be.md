# subtask_b02a68be · Scene 权重笔刷与 Rig 草稿事务

## 变更路径

- Scene 图层和证据探针位于 crates/me-editor/src/scene_skin2d_overlay.rs。笔刷面板、投影、路径计算、预览和事务位于 crates/me-editor/src/inspector_skin2d.rs 与同名目录。
- 正式输入接线位于 crates/me-editor/src/controls.rs、controls/weight_brush.rs、keyboard.rs、control_actions.rs、canvas_ops.rs、scene_document.rs、scene_ops.rs、tile_brush.rs 与 timeline_2d_bones.rs。Rig 草稿复用 timeline_2d_actions.rs 的历史。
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
| cargo test -q -p me-editor --bin me-editor weight_brush --message-format=short | 首次编译退出码 1。共享依赖产物缺少候选中的四个新 API，另有测试夹具将 LocalTransform 数组字段初始化为 Vec3。已修正测试夹具，刷新改动依赖的源码时间戳后通过受管队列重试。 |

## 待批次验证

- 集成回放以指定 Inspector 按钮和生产探针驱动 WB-01～03，并用冻结候选核验 WB-04、WB-05 的双端离屏证据。任务分支与远端未发现 task_a0b4f719 的图例提交，当前 Scene 状态按规格 979c114 的 §1 和 WB-05 实现，图例合入后进行视觉复审。
- 定向测试使用现有临时工程根目录 tmp/docs-artifacts/testing-batches/，用例完成时清理其工程副本。此次无原始抓帧或发布产物。
