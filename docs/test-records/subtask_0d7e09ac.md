# subtask_0d7e09ac · 一维混合树 Controller 与共享固定步

依据 `docs/designs/animator-blend-tree-1d.md`（`9cafe494`）§1–4 实现共享运行时，并交付 §5 取证读口。

## 变更路径

- `crates/me-anim/src/controller.rs` 与 `controller/blend_tree_1d.rs` 增加可选数据、作者校验、排序及 f64 权重。旧 RON 读写省略未启用的键。
- `crates/me-anim/src/anim2d/{playback,blend,tests}.rs` 支持主机选定状态参考时序、活源未回环秒数和退出秒数。
- `crates/me-scene/src/animation_2d/` 接入固定步姿态合成、主导片段事件、会话诊断、依赖遍历和无头定向用例。
- `crates/me-cli/src/sprite_normals/{authored.rs,authored/motions.rs}` 接入 Cook 及严格打包预检。`crates/me-editor/src/{tool_actions.rs,inspector_skinned_3d/tests.rs}` 补齐既有状态字面量。

## 对接接口

- `me_anim::controller::{BlendTree1D, BlendTreeChild1D, BlendTreeError1D, BlendTreeWeights1D}`。作者草稿调用 `BlendTree1D::canonicalize(&controller.parameters)`，成功后返回新顺序对应的原行索引。读取时调用 `validate` 获取有限作者默认值，资源身份由场景资产解析器校验。
- `AnimationRuntime2D::animator_fixed_frame(entity)` 给出状态时钟、归一化时间、活树角色与子项 raw/local tick、权重、主导标记、参数原值及有效值，以及过渡开始、完成、打断和权重。NaN 保存在 `AnimatorParamValue::Float` 中，由取证写入器转为文本哨兵。
- `AnimationRuntime2D::frame(entity)` 的 Clip 与 tick 指向目标状态当步主导子。用 `steps()` 取全局步号，用 `pose().writes()` 取经仲裁后的槽位、通道和值，用 `delivered_events()` 取当步成功送达的事件及序号，用 `blend_tree_diagnostics()` 取会话级树诊断。

## 本单检查

- `rustfmt --edition 2024 --config skip_children=true --emit stdout <变更核心 Rust 文件>` 解析通过，退出码 0。`git diff --check` 通过，退出码 0。
- `cargo test -q -p me-anim --lib` 通过 44 项，失败 0 项，退出码 0。覆盖旧 Controller 省键、作者草稿数值拒绝及排序、f64 主导平局与近似平局。
- `cargo test -q -p me-scene --lib animation_2d` 通过 20 项，失败 0 项，过滤 297 项，退出码 0。覆盖 BT1-04/05、参考时钟退出截断、Once 尾点、缺轨、零速、Pause/Stop、无效树回退和旧固定步回归。首轮共享缓存复用了旧的 `me-anim`，同时检出轨道属性访问编译错误。更正访问后，通过 `crew-build` 持锁刷新本单 `me-anim` 源文件时间戳，再运行同一测试命令。

## 待集成验证

- 侧栏草稿事务与 Undo/Redo、正式共享固定夹具、Editor Game／Player 同候选逐步对账、CLI 打包入口及 Cook 后资源读取、离屏视觉验收由各下游任务合并验证。本单使用临时测试夹具，测试完成自动清理，无持久原始产物。
