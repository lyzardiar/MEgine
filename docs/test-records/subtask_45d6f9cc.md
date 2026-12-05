# subtask_45d6f9cc · 跨包兼容与 Tab 回归

- 冻结候选 `90102ca932116fde1f54df13e4c9c7da1034b9e0`，tree `b285297eab91069122fdbcfaf1a1f3254c6ec2ee`。本工作树 `7954c6dd196ec7c232f9b03a62316601baadc50a` 相对候选仅多两份 docs/test-records 文件，源码、资产及构建配置一致。
- 未在项目知识目录、当前台账和共享任务产物目录找到 `task_53550961` 的可核验同源码同用例实测，不引用其结果。`task_62f34ec1` 的测试属于较早提交，不能当作候选结果。
- 命令在仓库根执行，使用 PATH 中的受管 cargo 和共享 target；日志目录 `G:/work/github/MEgine/tmp/docs-artifacts/task_eb874c17/cross-package/`。队列被其他编译占用，以下任务仍在排队，未得退出码及通过／失败数，不能判定通过：
  - `cargo test --locked -q -p me-ui --test virtual_list`，`ui.log`。
  - `cargo test --locked -q -p me-ui-bridge --test canvas_virtual_list_runtime --config profile.test.package.me-script.opt-level=1`，`bridge.log`。
  - `cargo test --locked -q -p me-scene --lib --config profile.test.package.me-script.opt-level=1 -- mscene58_preserves_both_parent_layouts virtual_list_upgrade_reads_mscene57_scroll_rect_without_changes render_texture_v57_ron_and_bin_use_public_loaders render_texture_v58_bin_preserves_bindings previous_archives_and_new_bindings_roundtrip`，`archive.log`。
  - `cargo test --locked -q -p me-script virtual_list_`，`script.log`。
  - `cargo test --locked -q -p me-scene virtual_list_script_`，`scene-script.log`。
  - `cargo test --locked -q -p me-editor --bin me-editor game_canvas_focus_step_advances_repeat_once_by_fixed_dt`，`tab-step.log`。
- 前五项顺序执行，Tab 专项独立排队。尚未产生最终日志及指纹。需补交闭式边界、两种同键重排释放、MSCENE57/58/59 和 MSCENE60、脚本桥接、Tab 单步与原槽跟焦的实测计数及日志 SHA-256。
- `crates/me-ui-bridge/tests/canvas_virtual_list_runtime.rs:97` 静态包含原控件新位置释放和旧坐标释放两个断言；`crates/me-editor/src/game_input/text/tests.rs:304` 包含 Tab 固定步断言，均尚无本次测试结果。Shift+Tab 连续单步未见上述测试覆盖。
- 同候选 Editor/Player 回放的 F06 失败分别见 `docs/test-records/subtask_f6f6405c.md`、`docs/test-records/subtask_dfcc3be5.md`，不代替本次跨包测试。
