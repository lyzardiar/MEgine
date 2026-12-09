# task_35bf0ac4 · SFE-10 可见夹具与辅助线隔离

## 实现范围

- `assets/physics-2d-surface-effector/assets/scenes/Main.mscene.ron` 增加正交相机和两条随物体变换的可见轮廓。保留平台和受力体的稳定 ID、物理配置、零速初始值及场景 `.meta`。
- `crates/me-editor/src/headless_surface_effector_2d_capture.rs` 使用生产 Scene 和 Game 渲染入口。同一个 Play 会话在固定步 0 保留选择和相机，只抑制表面效应器预览。记录 Scene 节点、相机、Game 2D 提交和物理事件检查。在编辑态输出正向、反向、零速、父 X 镜像、子 X 镜像、窄视口、单向叠加、取消选择、禁用、空掩码和缺 Collider 原帧。
- `crates/me-player/src/headless_capture.rs` 增加固定步、2D 提交和事件计数。`scripts/verify-surface-effector-2d-overlay.py` 从同一作者项目生产 Cook，使用包内 Player 从同一个 BIN 抓取两个固定步 0 样本。脚本检查 Scene 记号实际改动像素、两端各自存在 2D 提交和非背景像素，并逐像素对账 RGBA。

## 本次快速检查

- `cargo check -p me-editor --bin me-editor --message-format=short` 最终退出 0。首轮退出 101，辅助线标记的 `Resource` 派生缺少 `bevy_ecs` 导入，已修复。一次复查因共享缓存路径缺失退出 101，同命令重试通过。最终日志 `tmp/docs-artifacts/task_35bf0ac4/editor-check-final.log`，SHA-256 `e9ae7c1186f1a617790500489c52c776d7f509a4d8a933b864fe153170ae8585`。
- `cargo check -p me-player --bin me-player --message-format=short` 退出 0。日志 `tmp/docs-artifacts/task_35bf0ac4/player-check.log`，SHA-256 `5d5478f0c1d4adbaada1fb13ebcb0e6beaa45c3701db9c436f46ec9eed7db799`。
- `npm run check:asset-meta` 退出 0，152 个受支持资产，缺失、未跟踪和错误计数均为 0。`git ls-files --error-unmatch assets/physics-2d-surface-effector/assets/scenes/Main.mscene.ron.meta` 退出 0。
- `python -B scripts/verify-surface-effector-2d-overlay.py --help` 与 `python -B tmp/docs-artifacts/task_35bf0ac4/comparator-check.py` 均退出 0。比较器定向检查使用临时合成像素，覆盖相同 RGBA、仅 Alpha 变化、无绘制、背景空帧、新增事件和提交数变化。
- `python -B scripts/check-arch.py` 退出 0，检查 26 个 crate，49 条软门槛警告。首次提交预检因 `main.rs` 增至 1002 行退出 1，已将新入口接入原有 Surface Effector 参数分发。`git diff --cached --check` 退出 0。

## 批次复现与待测

在 Windows 上使用同一源码候选冻结的 Editor 和生产 CLI，CLI 旁放同一候选的 Player。运行以下命令，指定尚未写入产物的目录。

```powershell
crew-build -- python -B scripts/verify-surface-effector-2d-overlay.py --editor "$candidate/me-editor.exe" --cli "$candidate/me-cli.exe" --out tmp/docs-artifacts/task_35bf0ac4/qa
```

完整流程退出 0 表示门禁通过。`report.json` 记录实际调用参数、子进程退出码、可执行文件与 Cook BIN 指纹、方向原帧指纹、两端同态 RGBA 指标及事件数。原帧分别为 `scene-overlay-{on,off}.png`、`game-overlay-{on,off}.png`、`player-overlay-{on,off}.png` 和 `editor.json` 中列出的 11 个状态 PNG。失败时保留已生成的原帧和日志。

当前执行角色完成单包快检和比较器检查。生产 Cook 与双端原帧对账由 QA 批次执行，本单尚无实际 GPU 像素、绘制或事件验收结论。批次需核对默认布局和窄视口下的预览投影，并复验经 Cook 恢复的可见几何。SFE-01～09 的历史回执沿用各自记录。
