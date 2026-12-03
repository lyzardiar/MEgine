# task_9cd42e47 · 3D 粒子预算告警键盘焦点

点击 Scene 预算告警时，3D Inspector 展开组件与 Renderer，将焦点交给 Max Alive，并在布局完成后滚入该字段。Enter 通过现有键盘路由进入数值编辑。Texture 定位使用同一套折叠、滚动和焦点处理。

## 变更路径

- `crates/me-editor/src/particle_preview_3d.rs` 将预算告警接到 Inspector 字段定位命令。
- `crates/me-editor/src/inspector_particle_3d.rs` 共用 Renderer 字段展开、聚焦和滚动请求。
- `crates/me-editor/src/headless_particles_3d.rs`、`crates/me-editor/src/headless_particles_3d/ui.rs`、`crates/me-editor/src/headless_particles_3d/ui/workspace_replay.rs` 原样复用 `de82f88291f8b558c5a957b802dd20f2dbbb849a` 的无头入口和工作区回放。

修复与本记录同一提交。在任务分支上用 `git log -1 --format=%H -- docs/test-records/task_9cd42e47.md` 获取提交标识。

## 定向复验

按 `docs/designs/particles-3d-cpu-billboard-ue.md` 的 I2／S2／S4 判据复验。夹具为 `assets/particles-3d/assets/scenes/FixedStep.mscene.ron` 的 `MainCount`，Scene 与 Inspector 各 200 逻辑像素。回放从 Renderer 折叠、F2 两类告警同时可见的状态点击定位入口，再通过 Editor 键盘路由发送 Enter。

```powershell
cargo run -q -p me-editor -- --nographics --verify-particles-3d tmp/docs-artifacts/task_9cd42e47/focus-fixed-debug --workspace-replay
```

实际退出码 `0`，工作区回放 3/3 通过。五份离屏帧的 Scene 和 Inspector 均为 200 逻辑像素。报告的 22 项输入 BLAKE3 与 `task_8caa8107/debug-first` 逐项一致。

| 用例 | 实测结果 |
| --- | --- |
| 预算定位 | 点击 `[8, 616, 108, 23]` 的中心后，Renderer 展开，Max Alive 完整可见，字段矩形为 `[1012, 877, 100, 24]`。Enter 激活 `Particle3DField_max_particles`，`focused_input=InspectorCanvas`。 |
| 纹理定位 | Texture 完整可见，Enter 打开 `Particle3DTexture` 的 Sprite 选择器。选 None 产生一笔作者事务，复位后再次步进至 F2，只出现预算告警。 |
| 播控 | 非循环预览自然结束于 Finished F7，停用后回 F0 并阻止播控发布模拟。 |

## 证据和待批次验证

- 共享证据在 `G:/work/github/MEgine/tmp/docs-artifacts/task_9cd42e47/focus-fixed-debug/`，包含 `p3d-04-workspace.json`、`focus-fixed-debug.log` 和五份 PNG。JSON 的 SHA-256 为 `a74876258491f97ffcdebcd4bf771b281b7ecdc4e2354fd6483e0bae81699d2a`。
- Debug Editor 的 SHA-256 为 `8ff7fa7e31205f2a2be14cca238be3dde745bcaa83fdef6a1c5deb954b5eaa8c`。GPU 为 AMD Radeon RX 6800 XT，Vulkan。
- 本次在 Debug 离屏验证 S2 两个定位入口和回放自带的播控用例。待 QA 在合入后的共享 Release 候选上用同一夹具和 `--workspace-replay` 复验。
