# subtask_e36df757 表面效应器原帧验收

候选 `e3eab3896336ebeae10256a1c6da6425d966b8b0`；主工作区 `tmp/shared-release-candidates/e3eab38/candidate.json` SHA-256 `1c8af5692051e5bc09426b82fa8a2cfc6ac31c6b6b68c05220277d569af5cfad`。Editor SHA-256 `0df908a420ba2e7a42ac1ea9d4ca5697ef82ee0445f7e3fc55a05166ed766e54`；生产包 Player SHA-256 `b4d59b7b23554c1b53c62b58fbb5132b58a8320b759728ac31fa38162cf34f78`，与候选一致。生产输入 `G:/work/github/MEgine/tmp/docs-artifacts/task_a7a77bce/production/`。

## 实测

在本工作树运行 `python tmp/docs-artifacts/subtask_e36df757/capture.py`，退出 0；以生产包 `assets/scenes/Main.mscene.ron` 为基础复制生成 ±1.2、零速、取消选中及 800×900 窄窗口场景，使用冻结 Editor `--capture-editor ... --mscene ... --select ... --width ... --height 900`，五次退出码均 0。`python tmp/docs-artifacts/subtask_e36df757/extra.py` 退出 0：单向组件叠加场景 Editor 和生产 Player `--project ... --width 800 --height 450 --frames 0 --headless-capture ...` 各退出 0。原始 PNG、场景、逐次日志及完整命令在本工作树 `tmp/docs-artifacts/subtask_e36df757/`，供 task_9612d5af 读取；`results.json` 含前五次完整参数。Inspector 正向截图可见 Surface Effector 2D 及 Speed 1.2。

## 未通过／缺口

- 这些抓帧 Scene 实际为 3D 视图，不能验证方向、零速短线、取消选中或单向叠加；窄窗口也无法验证箭头优先级。`crates/me-editor/src/state.rs:392` 默认 `scene_is_2d=false`，`crates/me-editor/src/physics_2d/wireframe.rs:28` 仅在 2D 模式绘制；`crates/me-editor/src/headless.rs:327` 的 `--scene-perspective` 只将 2D 切回透视，抓帧入口没有设置 2D 的参数。建议给冻结候选对应源码增加可控制 2D、Gizmos 和选中状态的无头入口后重新冻结并重测。
- 无法只切换 Scene 辅助线条件，Game／Player 同态 RGBA 差异像素数及最大通道差**未测**，不能写成零。当前 Player 单帧仅证明生产包可离屏抓帧，并非对账通过；也未验证无新增物理事件。
- 实测仅调整窗口宽度，并未独立调整 Inspector 栏宽；不能将其认定为窄栏验收通过。单向场景原帧同样受 3D 限制。
