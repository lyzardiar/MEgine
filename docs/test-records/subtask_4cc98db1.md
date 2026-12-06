# subtask_4cc98db1 · Sprite 双骨 IK Inspector

依据 `docs/designs/sprite-ik-2d-ue.md` §1–2。范围为 IK-UE-01、02、06、07、10、12 的 Inspector 部分。Editor / Player 像素真值与 Scene 手柄由父单汇总。

## 变更

- `crates/me-editor/src/inspector_ik2d.rs` 与 `inspector_ik2d/{author,commands,diagnostics,input,tests}.rs` 实现 U1–U4、按宿主与 cid 隔离的链折叠、三档布局、诊断修复、实时预览、固定 ID、目标操作和无窗口定向用例。
- `main.rs`、`inspector_panel.rs`、`inspector_skin2d.rs` 接入面板与快捷挂载。`canvas_menus.rs`、`menus.rs`、`menu_engine.rs` 接入双组件菜单。`control_actions.rs`、`inspector_2d_actions.rs` 分发命令、弹层选项及字段提交。
- 增删调序、关节推填、诊断修复与目标绑定复用 `SceneOp::SetSpriteIk2D`。修复退化源时可在同一事务更新变换和非有限偏移。诊断卡在 Rig 就绪时构建，运行期日志仍由共享求解器负责。

## 父单合流接口

| 接线 | 契约 |
| --- | --- |
| UI 状态 | 当前 `inspector_ik2d::UiState` 暂存于 World Resource。字段为 `folded: HashSet<(Entity,u32)>`、`search: String`、`show_gizmos: bool`（默认 true）、`drop_feedback: Option<(Entity,u32,bool)>`、`target_request`、输入预览 `session`。组件折叠沿用 `canvas_fields_folded`，字段焦点和搜索翻页沿用现有 Inspector / CanvasPicker 状态。合流时以 Scene 单的 `state.ik2d_show_gizmos` 替换当前读取及切换写入。 |
| 末端建点 | 点击 `Btn_IkCreateTarget_<cid>` 后调用 `take_target_request(app)` 即时取出 `TargetRequest { host, cid, parent, name, local }`，由父单提交 `ik-target-tx` 的 `CreateSpriteIkTarget2D`。可在当前姿态所在 World 直接调用 `target_request(world, host, cid)`。请求采样 FinalPose，回退 AnimatedPose 或 bind pose，应用 Sprite 翻转与宿主世界矩阵后将点和方向变换至同级父空间。 |
| 滑轨 | 仅在命中 `Slider_IkGlobalWeight` / `Slider_IkChainWeight_<cid>` 时调用 `press_slider(state, app, id, fraction)` 并捕获指针，移动调用 `move_slider(app, fraction)`，左键抬起调用 `release_slider(state, app)`。fraction 由轨道两端 3 px 内边距映射到 [0,1]。 |
| 键盘 | InspectorCanvas 每次文本（含 IME）变更或 Backspace 更新草稿后调用 `preview_field(state, app)`。提交已接现有 `inspector_2d_actions::commit_field`。拖动／编辑期间，Esc、窗口失焦、进 Play、离开视图前调用 `cancel(state, app)`，并清理指针捕获。Undo、保存及切换宿主前也应结束当前预览。 |
| 搜索／拖放 | 目标弹层将字符、Backspace、Ctrl+A、Escape 转发到 `picker_key`，IME 提交可传 `code=None` 和文本。`keep_picker_open(state,id)` 处理搜索节点和分页。Hierarchy 拖动时用 `hover_target(state,app,slot,entity)`，离开传 `None`，落下用 `drop_target(state,app,slot,entity)`。slot 使用冒泡后的 `Slot_IkTarget_<cid>`。 |

## 验证

- `rustfmt --edition 2024 --emit stdout --config skip_children=true <新增 Rust 文件>` 仅解析，六个文件退出码均为 0。`git diff --cached --check` 退出码 0。
- `python scripts/check-arch.py` 退出码 0，26 个 crate、45 条软上限提示。当前基线 `controls.rs` 为 1000 行，IK-UE-12 的严格小于 1000 行仍由父单接线时处理。
- `npm run check:asset-meta` 退出码 0，资产 141，缺失、未跟踪 sidecar、错误均为 0。
- `cargo check -p me-editor --message-format=short` 首次退出码 1，发现 `Resource` 派生路径和偏移控件 ID 临时字符串的生命周期错误。修正后复跑退出码 0，共享 Debug 缓存检查耗时 1m 05s，另有受管队列等待。父单待接入口仍有未使用警告，待接线后验证。
- 待批次执行 `cargo test -q -p me-editor sprite_ik_inspector_authoring_and_compact_geometry`，随后通过父单集成版本验收真实快捷键、滑轨、Hierarchy 拖放、建点单撤和 Scene 偏好。用例覆盖挂载防重、U1/U2、关节推填、目标绑定与自绑定拒绝、偏移提交、滑轨回滚、cid 调序与删除后不回收，以及三档控件几何与中心命中。没有生成截图或运行产物。
