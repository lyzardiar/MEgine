# subtask_45d6f9cc · 跨包兼容与 Tab 回归

- 候选 `90102ca932116fde1f54df13e4c9c7da1034b9e0`，tree `b285297eab91069122fdbcfaf1a1f3254c6ec2ee`。测试前 HEAD `7954c6dd196ec7c232f9b03a62316601baadc50a` 相对候选仅多两份测试记录；源码、资产、Cargo 配置一致。新增 `crates/me-ui-bridge/tests/canvas_virtual_list_runtime.rs` 测试探针，生产代码仍与候选一致。
- 未在项目知识目录、当前台账、共享任务产物目录及 Git 提交消息找到 `task_53550961` 的可核验同源码同用例实测，未复用旧分片结果。
- 以下均在本工作树根目录用 PATH 的受管 cargo、共享 target 无头执行；日志目录 `G:/work/github/MEgine/tmp/docs-artifacts/task_eb874c17/cross-package/`，日志末尾保存实际退出码。SHA-256 如下：

| 命令 | 退出码 / 通过 / 失败 | 日志及 SHA-256 |
| --- | --- | --- |
| `cargo test --locked -q -p me-ui --test virtual_list` | 0 / 8 / 0 | `ui.log` `629cc19afa482818ce0627b3bff32bf7b6ba2c6e21592544c74258bbae1f5df` |
| `cargo test --locked -q -p me-ui-bridge --test canvas_virtual_list_runtime --config profile.test.package.me-script.opt-level=1` | 0 / 7 / 0 | `bridge.log` `1b30a3821097a6afc1dccc795b841c05cb1f5509ddfaa007aac98e300a9e88c1` |
| `cargo test --locked -q -p me-scene --lib --config profile.test.package.me-script.opt-level=1 -- mscene58_preserves_both_parent_layouts virtual_list_upgrade_reads_mscene57_scroll_rect_without_changes render_texture_v57_ron_and_bin_use_public_loaders render_texture_v58_bin_preserves_bindings previous_archives_and_new_bindings_roundtrip` | 0 / 5 / 0 | `archive.log` `411359f1aa0e2379a45c7f7ebe024501e8c05a9639cec5c834e734e263389008` |
| `cargo test --locked -q -p me-script virtual_list_` | 0 / 3 / 0 | `script.log` `32a1160ef4a3ea808786c5f6eb866832d93266f8f2c72d5ef8078196fcdc1477` |
| `cargo test --locked -q -p me-scene virtual_list_script_` | 0 / 2 / 0 | `scene-script.log` `2ad6b95a532f703cbfc6ef9eb94b40ecf535c806d72bc5f4fb9051a9371a2507` |
| `cargo test --locked -q -p me-editor --bin me-editor game_canvas_focus_step_advances_repeat_once_by_fixed_dt` | 0 / 1 / 0 | `tab-step.log` `6acb2d37e43f43a5cf5560f136abc466fb0744683f7a81b06436bc6288985a10` |
| `cargo test --locked -q -p me-ui-bridge --test canvas_virtual_list_runtime --config profile.test.package.me-script.opt-level=1 cross_row_navigation_preserves_the_control_slot` | 101 / 0 / 1 | `slot.log` `451602abb52ebf482e1e91c910c90744762faa277876c5d2307f6085759d2a0a` |

- 通过：闭式可见边界、万行池上限、同键重排后原控件新位置释放和旧位置释放、MSCENE57/两种58/59 读取与 MSCENE60 往返、脚本桥接、普通行跨行滚动、Editor Tab 固定步连发。前六项的代码输入是冻结候选，日志来自测试构建，不是 Release 二进制。
- **缺陷／门禁失败**：`crates/me-ui-bridge/tests/canvas_virtual_list_runtime.rs` 新增 `cross_row_navigation_preserves_the_control_slot`；非组合态聚焦 d 行输入框后按 ArrowDown，预期 e 行对应输入框并最小滚动 25 px；实测焦点仍为 d 行原输入框（`d, 14v0`，期望 `e, 16v0`），断言失败，滚动断言未到达。规格 `docs/designs/canvas-virtual-list.md` §2.4 要求非组合态跨行保留 subtree_slot；排查入口 `crates/me-ui-bridge/src/canvas_nav_input.rs` 的焦点路由及 `crates/me-ui-bridge/src/canvas_virtual_list_input.rs` 的 `move_virtual_focus`。需程序修复并重跑上述命令。
- 未覆盖：Shift+Tab 多单步反向序列、删除持焦行后同槽恢复；候选 Editor/Player F06 回放失败与本项相互独立，见 `docs/test-records/subtask_f6f6405c.md`、`docs/test-records/subtask_dfcc3be5.md`。
