# task_d5efc6b4 · RI-06 Scene／Game 同帧离屏取证

## 变更范围

- `crates/me-scene/src/rigidbody_2d_interpolation_probe.rs` 从共享回放的 Hz128 和 Teleport 会话标记取证帧，沿用 `7c1ab50` 的夹具、固定步输入和位姿断言。
- `crates/me-editor/src/headless_rigidbody_2d_interpolation.rs` 和 `crates/me-editor/src/headless_rigidbody_2d_interpolation/frames.rs` 从同一显示帧保存独立的 Scene、Game PNG，记录帧 ID、模式、子步、α、位姿、读回判定和 BLAKE3 指纹。
- `crates/me-editor/src/physics_2d/wireframe.rs` 在 Play 中用 Rapier 已登记的几何和世界位姿绘制 Scene 碰撞线框，Edit 模式使用作者态几何。

## 复跑

在候选源码根目录执行。输出目录使用新路径，避免复用旧图。

```powershell
cargo check -q -p me-editor -p me-player --message-format=short
cargo run -q -p me-editor -- --nographics --verify-rigidbody-2d-interpolation tmp/docs-artifacts/rigidbody-2d-interpolation/task_d5efc6b4/replay-verified
```

正式候选通过 `me-editor --nographics --project <共享夹具工程> --verify-rigidbody-2d-interpolation <输出目录>` 运行。报告 `ri-06-frames.json` 以模式、回放用例及显示帧索引关联 `trace.json`，预期每模式六组，覆盖 F0、1.5H、2.5H、瞬移待提交、瞬移提交和恢复推进。

Scene 判定比较原图和同一提取关闭 Actor 线框后的读回，按绿色笔画的颜色增量隔离线框。笔画像素须位于权威圆环 ±2 px 内并覆盖四个象限。Game 判定核对实际提取相机、Actor、继承子节点及独立运动学子节点，逐个移除 Sprite 测量原图的像素贡献。独立子节点在部分帧位于夹具原始相机视域外，报告保留其世界姿态、投影中心及贡献像素数。

## 本次验证

- `cargo check -q -p me-editor -p me-player --message-format=short` 退出 0，有既有未使用项警告。日志 `tmp/docs-artifacts/rigidbody-2d-interpolation/task_d5efc6b4/cargo-check.log`，SHA-256 `110b3cc7f4ccc32c4c64c9ddfd8e64c6e1e1cef6ed7d7b36248db7665d63908a`。
- Debug Editor 无头回放退出 0。两种模式共 12 对、24 张 320×180 Scene／Game 原图，轨迹报告共 26 个用例运行。Scene 权威圆环每象限最少 10 个线框像素。Game 的 Actor 与继承节点每帧都有可见像素，独立节点在 2.5H 和瞬移待提交帧可见，其余关键帧通过提取姿态和投影检查。Debug Editor EXE SHA-256 `5461f39f408a80c649dc2aca0503832cd04fe4eae905490e72b22ecfb3a8fff6`。
- 原图、逐帧 BLAKE3 和轨迹归档到主工作区 `tmp/docs-artifacts/rigidbody-2d-interpolation/task_d5efc6b4/replay-verified/`，相邻的 `replay-verified.log` 记录无头运行。`ri-06-frames.json` SHA-256 `a40191fb730c65c2ef210422212f2130b6b63ae9d7f5f8a8a9b6006ffb845564`，`trace.json` SHA-256 `5e76e50f90b4efe4992453839131c2b756659154eeb30ea8e9f23e56ac920db4`。
- 从主工作区运行 `python tmp/docs-artifacts/rigidbody-2d-interpolation/task_d5efc6b4/audit-ri06.py tmp/docs-artifacts/rigidbody-2d-interpolation/task_d5efc6b4/replay-verified`，退出 0，复核 24 张 PNG 的尺寸和指纹，并将 12 组帧 ID、时间、位姿与相机对照轨迹。日志 `audit-ri06.log` 与脚本同目录。
- 夹具 `assets/rigidbody-2d-interpolation` 的 Git 树对象与 `7c1ab50` 一致，均为 `c59cbe0aea49c8e32d5f0027d72ccdd9442625e3`。

## 批次交接

`task_f5178fa2` 使用同候选补验 Release Editor，核对 12 对原图、报告指纹和既有 Editor／Player 回归范围。
