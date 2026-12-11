# task_89c7c74e · Canvas 虚拟列表空态与 Prefab 夹具

依据 `docs/designs/canvas-virtual-list-ue.md` §3.1、`505bc1f:docs/test-records/task_2880787f.md` 和 `docs/test-records/task_98a4b5b5.md`。基线为 `e94aab9`。

- `crates/me-editor/src/canvas_virtual_list_gizmos.rs` 将选中空列表的胶囊放入 Scene 2D 叠加层。普通 UI 层会先于视口合成，因此原标签会被视口覆盖。位置按列表 Viewport 中心投影，胶囊透传指针。
- `crates/me-editor/src/inspector_virtual_list.rs` 和 `inspector_virtual_list/input.rs` 在遥测卡顶部显示零行、内容高度、活动行数和实际闲置池数。编辑态卡内按钮复用 20 行预设事务。宽栏并排，窄栏按钮在摘要下方右对齐。
- `crates/me-scene/src/format/prefab_instance_tests.rs` 为原 Prefab 添加 Virtual List 的 Scroll Rect 与 Row Template 记录引用，保留对 `CanvasBindingSlot::ALL` 的逐槽校验。
- `crates/me-scene/src/lighting_transaction_tests.rs` 补充 `SpriteRenderer` 的测试导入。定向 Prefab 命令首次编译退出 `101`，14 处诊断均由此导入缺失触发，原始日志为 `prefab-instance-tests-before-import.log`。
- `crates/me-editor/src/headless_canvas.rs` 和 `headless_virtual_list/authoring.rs` 复用离屏合成器、真实 Inspector 指针事件和撤销栈执行窄范围回归。

## 验证

- `cargo test -q -p me-scene --lib format::prefab_instance_tests` 退出 `0`，7 通过、0 失败、386 项被过滤。原两条失效用例均通过，覆盖链接实例的 RON/BIN、复制、恢复和资源注册表状态。日志 `prefab-instance-tests.log` 的 SHA-256 为 `b47ee2b01dd57e8bde8cdcc8ece803b91d60a40ccffd1e491fca52437de16ffe`。
- `cargo test -q -p me-editor --bin me-editor canvas_virtual_list_empty_state_offscreen -- --ignored --nocapture` 退出 `0`，1 通过、0 失败、378 项被过滤。Scene 2D 中胶囊中心与列表 Viewport 的投影中心相差不超过 1 px，胶囊内 2,912 个像素变化。Game 选中与取消选中的视口像素差为 0。摘要文本吻合，实际点击与单步撤销为 0 → 20 → 0，200 px 窄栏按钮在边界内且命中正确。前一次窄栏探针使用通用滚轮助手时越过控件，退出 `101`，复验用布局坐标定位滚动位置。最终日志 `editor-empty-state.log` 的 SHA-256 为 `1913af4c3e4b8faa4e37f55eaac948afc9925dd7fd7725f10f046ec842429f2e`，四张离屏帧在 `5b345914137af0cc12cc18794edc8855/`。
- Player 复用 `G:/work/github/MEgine/tmp/shared-release-candidates/ef80ade/me-player.exe`，SHA-256 `61d751587f65b670b54f1e6d506ca652015dedad1b90d22cd9cfb3905c4fc7eb`。以 `--project <本单 player-project 绝对路径> --scene assets/canvas-virtual-list/scenes/Main.mscene.ron --width 1280 --height 720 --canvas-event-script <工程绝对路径>/assets/canvas-virtual-list/repros/empty-720p.ron --headless-capture <本单产物目录>/player-empty.png` 执行，事件文件保留正式 720p 夹具的前两帧。F00、F01 均通过，进程退出 `0`。Pillow 检查 Viewport `[60,560) × [120,420)`，150,000 像素全部为 RGBA `(0,0,0,255)`，脚本退出 `0`。帧 SHA-256 `fe19915da97d74e60b90d2a690f843ffb43d1e7d1d5b99ccee82b54628e06f41`。
- 原始日志、输入与离屏帧保存在主工作区 `G:/work/github/MEgine/tmp/docs-artifacts/task_89c7c74e/`。完整双档 F00～F33 和整合候选跨包回归纳入后续批次。
