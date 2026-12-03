# subtask_ea37396e · 3D 粒子 Inspector 与作者事务

## 变更范围

- `crates/me-editor/src/inspector_particle_3d{,_fields,_ui,_tests}.rs` 实现四组作者字段、合并拖动、Burst、渐变和曲线草稿、Sprite 区域、纹理告警和双组件预览选择。
- `crates/me-editor/src/inspector_panel.rs`、`particle_2d_ops.rs`、`inspector_2d_actions.rs`、`control_actions.rs`、`controls{.rs,/wheel.rs,/window.rs}`、`keyboard.rs`、`workspace.rs`、`state.rs`、`scene_document.rs`、`scene_ops.rs`、`canvas_preview.rs` 接通 Inspector、菜单、输入、纹理解析和草稿生命周期。`inspector_particle_2d{,_curve,_fields,_ui}.rs` 提供共用控件与校验提示。
- `crates/me-scene/src/transaction.rs`、`transaction/{particle_3d,dry_run}.rs`、`canvas_transaction.rs`、`prefab_transaction.rs`、`format/prefab_edit.rs`、`prefab_diff/fields.rs` 接通 `SetParticle3D`、撤销／重做、实体重绑和 Prefab 对账。

## 本次快检

- `cargo check -p me-editor --tests --message-format=short` 退出码 0。检查借用 Scene 预览子单的接口代码与本地模块声明，复用主工作区共享 `target/`。
- `cargo test -q -p me-editor particle_3d_inspector -- --test-threads=1` 退出码 0，4 通过、0 失败、332 过滤。通过正式菜单和输入验证全部字段与 Sprite GUID／路径／区域的 RON/BIN 往返、添加／移除和曲线事务、拖动单次撤销／重做、无效或取消无脏标及历史、双组件默认 2D、五档宽度和纹理告警、矮窗口弹层焦点与滚动。
- `python scripts/check-arch.py` 退出码 0，检查 25 个 crate，39 项软告警。Editor 用例运行后，3D 粒子事务函数迁入独立子模块以满足 1,000 行硬门禁。
- `cargo check -p me-scene --message-format=short` 在事务模块拆分后执行，退出码 0。
- `git diff --cached --check` 退出码 0，文档暂存区仅含本任务验证记录。

## 父分支合并复验

- 合入 `agentcrew/task_d1d442a6` 的 `0f1fd837255e4a151bc18286e0b96820a95fa418`。在 `crates/me-editor/src/controls.rs` 和 `controls/particle_input.rs` 协调 Inspector 指针捕获、Scene 时间轴和相机导航。`inspector_particle_3d.rs` 分开处理已捕获事件和普通字段点击。
- `inspector_particle_3d_tests.rs` 覆盖从 Inspector 拖动数值到 Scene 播控区并松手。断言只新增一条作者历史，选中实体保持不变，Scene 预览保持 Ready。
- `cargo test -q -p me-editor -- particle_3d_inspector p3d_preview --test-threads=1` 退出码 0，8 通过、0 失败、328 筛除。复用共享 `target/`，测试时临时注册 `inspector_particle_3d` 模块，正式注册由验收子单接入。
- `python scripts/check-arch.py` 和 `git diff --cached --check` 均退出码 0。`controls.rs` 共 996 行。

## 批次待测

- 集成 Scene 预览接口与验收子单的 `main.rs` 模块注册后，运行 `me-editor --nographics --verify-particles-3d <out>`。核对 P3D-04 的 Cook 和 Play／Stop 往返、Scene 与 Game 池隔离及 Scene 播控联动。原始输出存放在 `tmp/docs-artifacts/`。
- 单包测试的项目夹具位于 `tmp/docs-artifacts/subtask_ea37396e/`，每次运行使用独立目录并自动清理。
