# subtask_827bae5b · LODGroup Scene 预览与参考球

实现范围依据 `docs/designs/static-mesh-lod-group.md` §2～3 和 `docs/designs/static-mesh-lod-group-ue.md` §2～3。

## 变更与下游接线

- `crates/me-editor/src/lod_viewport.rs` 提供 `EditorState::set_lod_scene_preview(app, group, mode)`、`lod_scene_preview(group)` 和 `lod_view_selection(view_id, group)`。Scene ID 为 0，Game ID 为 2。选择结果包含未取整覆盖率、级可用性、请求级、生效级及 Forward 视锥结果。`status_lines` 生成对应 HUD 文案。
- `crates/me-editor/src/compositor.rs`、`viewport_scene.rs`、`main.rs`、`headless.rs` 共用实时计划和实际渲染尺寸。单相机 Game 计划取相机栈实际成员；2D 堆叠沿用原呈现路径。零面积 Scene 发布暂停结果并跳过提交。
- `crates/me-editor/src/frame_debugger_{actions,capture,view}.rs` 冻结目标视图的计划、参考球及捕获时的 HUD 对象。Probe 可读冻结会话的 `lod_plan()` 和 `shared_report()`，并使用 `render_frame_with_debugger` 走与正式宿主相同的编排。
- `crates/me-render/src/frame_2d.rs`、`camera_stack_2d/render.rs`、`frame_debugger.rs`、`overlay.rs`、`lib.rs` 接通实时和冻结编码。参考球使用计划世界球和实际投影，球线取证单列为 `LODGroup reference sphere`，组 Draw 统计继续取正式编码点。报告记录手动预览模式和世界球。
- `crates/me-editor/src/state.rs`、`scene_document.rs`、`scene_ops.rs` 管理临时状态。切换选择、替换场景或进入 Play 清除覆盖，Pause 期间丢弃覆盖输入，Stop 回到 Auto。预览切换没有作者字段或事务操作。

## 检查与待测

- `git diff --check` 通过，退出码 0。使用平台共享 `target/`，所有检查为后台进程。
- `cargo check -q -p me-editor --bins --tests --message-format=short` 通过，退出码 0。已检查正式二进制和测试目标。普通二进制报告 author 接线前的 LOD 访问接口未使用警告，另有既有 `polygon_vertices.rs` 字段未读警告。首次检查发现的 `FrameTarget` 移动后读取（E0382）已修正。
- 实现提交 `299b6b71742fcf1445b381843812ac4725e9ed3b` 的架构和资产 sidecar 提交钩子通过，退出码 0。
- `crates/me-editor/src/lod_viewport/tests.rs` 新增离屏回归 `lod_viewport_scene_preview_and_frozen_report_share_selection`，覆盖强制缺失级回退、与 Game 同帧隔离、冻结 Forward 实际索引、辅助线计数排除、Cull／Auto、Play／Pause 防护、零面积暂停和 Undo 深度。批次复跑命令为 `cargo test -q -p me-editor lod_viewport_scene_preview_and_frozen_report_share_selection`。
- 待批次执行同候选双端 LD-01／04／05、冻结末步与正常 Scene 帧对照，以及 LD-UE-01～03 实际输入和离屏视觉验证。关注 LD-04 窄视口 Forward 为 0 时，主光仍提交 LOD1 的 48 三角。Inspector 值域的接线及命中由 author/probe 集成。
- 本次证据为差异审查及类型检查退出码。批次原始证据写入 `tmp/docs-artifacts/static-mesh-lod/`。
