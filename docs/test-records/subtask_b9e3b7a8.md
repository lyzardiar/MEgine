# subtask_b9e3b7a8 · 3D 粒子 Scene 独立会话与播控

规格为 `docs/designs/particles-3d-cpu-billboard.md` §4 和 `docs/designs/particles-3d-cpu-billboard-ue.md` 图 I3、S1–S4。

| 变更路径 | 验证范围 |
| --- | --- |
| `crates/me-editor/src/particle_preview.rs`、`particle_preview_3d.rs`、`particle_preview_scene.rs` | 共用固定步调度和已完成快照。3D 使用 4096 粒子的独立预览池。提供预览类型选择与 Scene 模拟读取接口。 |
| `crates/me-editor/src/particle_preview_input.rs`、`particle_preview_ui.rs`、`particle_preview_ui/layout.rs`、`controls.rs`、`controls/wheel.rs` | 播控、步号输入、时间轴捕获、键盘焦点、窄栏停靠、短栏滚动及诊断定位。 |
| `crates/me-editor/src/scene_document.rs`、`scene_ops.rs`、`workspace.rs` | 切选、撤销／重做、全局 Play／Stop 和 Inspector 定位。 |
| `crates/me-editor/src/particle_preview_collision_overlay.rs`、`particle_preview_tests.rs`、`particle_preview_subemitter_tests.rs`、`particle_preview_3d_tests.rs` | 保留 2D 模拟访问。3D 用例覆盖固定步、发布和取消、会话切换、布局和实际输入路由。 |

## 单包定向校验

| 命令 | 实际结果 |
| --- | --- |
| `cargo check -p me-editor --message-format=short` | 退出码 1。依赖构建阶段 `enumn` 的 `link.exe` 返回 1104，`windows` 在共享 `target/debug/build/windows-core/afa302567a3a45c5/out/` 缺少 `libwindows_core-afa302567a3a45c5.rmeta`。 |
| `cargo test -q -p me-editor particle_preview::tests` | 布局拆分前后均退出 0。候选 `dfe35cc46eebdf2d8b456fd6242f85af964860a9` 复用共享 `target/` 完成复测，22 通过，0 失败，310 筛除，用例耗时 2.47 秒。包含 4 项 3D 用例。 |
| `git diff --check` | 退出码 0。 |
| `git hook run pre-commit` | 首次提交因 `particle_preview_ui.rs` 超出 268 行上限被拒。将布局计算移入 `particle_preview_ui/layout.rs` 后，门禁退出码 0，检查 25 个包。 |

Seed 7 夹具从 F0 Step 到 F1，Alive 2、Dropped 0。F2 的 Alive 2、Dropped 1，F18000 重放中仍读取 F2；替换请求后一步发布 F4，Alive 1、Dropped 2，存活粒子出生序号为 4。重复重放对齐位置、大小和颜色。Esc、窗口失焦、转移到 Inspector、切走 Scene 页签均取消未完成请求。

2D→3D→2D 每次只暴露当前模拟，切换从 Ready F0 开始。切选和全局 Play／Stop 清理旧 3D 会话，全局 Play 的 Game 固定步正常推进，Stop 恢复 Seed 7 作者值。真实 `UiTree` 检查 378、300、299、260、259、200 六档宽度的控件中心命中，覆盖正反 Tab、168 高视口的滚轮和 Scene 相机拖动。

原始输出保留在受管命令回执，本次测试仅使用 CPU 布局与事件分发，无截图或导出产物。

## 共享候选待测

- 接入同批 Inspector 的实际预览类型选择及诊断定位，验证切换和相关焦点路由。
- 接入同批 Scene 广告牌绘制后，结合 P3D-04 报告核对像素、纹理告警及 Game 独立计数。组合验证需要同批 Inspector 和渲染提交。
