# subtask_0d95e6ea Editor 附加场景预热、Stop 与无头入口

## 变更与验证范围

- `crates/me-editor/src/canvas_preview.rs` 在真实帧边界暂存提交后场景集合所需的 GPU 资源。提交发布暂存表并刷新绑定，附加变更保留 Canvas 交互运行时，Stop 后清除本次 Play 的渲染驻留。
- `crates/me-editor/src/play_scene_switch.rs` 按 `SceneChangeKind` 路由宿主清理和启动逻辑。`crates/me-editor/src/scene_ops.rs` 在结束主脚本会话前卸载附加场景，并通过现有编辑备份恢复场景和事务。
- `crates/me-editor/src/main.rs` 和 `crates/me-editor/src/play_scene_switch/verify_additive.rs` 为共享 A1–A5 探针提供 Editor 适配，使用离屏实帧、纹理槽及其分配代数、同一帧边界的失败回滚比较，以及 Stop 前后编辑快照和 Undo／Redo 证据。
- `crates/me-editor/src/script_ui_state.rs` 将无头探针会话的脚本日志交由探针读取，以便核对真实 Play 和 Stop 的生命周期顺序。

## 本次快速检查

- `rustfmt --edition 2024 --config skip_children=true --emit stdout <变更的 .rs>` 逐文件解析，退出码均为 0。
- `git diff --cached --check` 检查暂存差异，退出码 0。`git diff --cached --name-status -- docs` 确认暂存文档仅为本任务验证记录，退出码 0。

## 合流后定向检查

需在 `me-scene` 的事务和探针接口合入后验证类型检查、附加 A1–A5 和已有 Single 无头回归。本次未执行这三项，未生成运行回执。

```powershell
cargo check -p me-editor --message-format=short
cargo run -q -p me-editor -- --nographics --verify-additive-scene tmp/docs-artifacts/subtask_0d95e6ea/additive
cargo run -q -p me-editor -- --nographics --verify-project-scene-list tmp/docs-artifacts/subtask_0d95e6ea/single --verify-single-render-residency
```

附加验证回执为 `tmp/docs-artifacts/subtask_0d95e6ea/additive/verification.json`。重点复查共用纹理句柄及独占纹理释放、A4 失败回滚、A5 Stop 后运行实体与纹理清理，以及未保存编辑态恢复。同目录的 `editor-additive-rollback.json` 单独记录 Stop 前主场景和附加场景同时驻留时，注入卸载预检失败后的合成帧与纹理句柄判定。
