# task_4ceb6255 · Editor F01 首次动作

## 变更与首个失配

- `crates/me-editor/src/game_nav_bridge.rs` 恢复 Editor 的 Escape 退焦行为。Canvas 消费 Escape 且已经退出文本编辑时，清除残留的导航焦点，再向动作路由发布本帧键盘输入。若只是取消 IME 预编辑且文本仍在编辑，保留焦点。
- `crates/me-editor/src/headless_input_actions.rs` 在开场获取 Game 捕获后检查文本和导航焦点，在 F11 检查文本提交及两类焦点均已释放。回放使用原始 F01–F18 真值和生产键盘、指针及 Play 路径。
- `task_2d90962b` 的两份原始日志均通过 IAB-01、IAB-12，随后 F01 期望 `Gameplay/Jump Started`，实际事件为空。视口记录分别为 1280×720 和 1024×768。对照 `808b877` 确认首个失配发生在 F01 前的 Escape 退焦阶段。回放开场点击 `ChatInput` 后按 Escape，文本编辑结束，导航选择残留，下一次 Space 被 Canvas 的提交键消费，动作求值器收不到可用的按下事件。
- 原始日志在主工作区 `tmp/docs-artifacts/task_2d90962b/editor/`。1280×720 的 `1280x720.log` SHA-256 为 `a2bc985b8545fb41175647f31f9bb819104eb9d415cc5c9d7c9a0407bad415f1`。1024×768 的 `1024x768.log` SHA-256 为 `a50c6c709775f34a8001c65f84819498ced32170dfd8701463b03c7a1cfa0262`。

## 复验

从任务工作树执行，复用主工作区的共享 `target/`，原始日志和 JSONL 保存在主工作区 `tmp/docs-artifacts/task_4ceb6255/`。

修复前复用已冻结的 `tmp/shared-release-candidates/ef80ade/me-editor.exe`，以相同的 `--nographics --verify-input-actions <out> --width <w> --height <h>` 参数重现。两档均退出 1，首个失败均为 F01 动作事件为空。

| 档位 | 修复前日志 | SHA-256 |
| --- | --- | --- |
| 1280×720 | `pre-fix-1280x720.log` | `7559466b35f7e0b3334a01bb31158615702143e71a122cc06556925dacf248d2` |
| 1024×768 | `pre-fix-1024x768.log` | `ba46cf5d170e558bddf688aa61560d89a071b89cfc3e1efbaf96015854a6160` |

```powershell
$out = 'G:/work/github/MEgine/tmp/docs-artifacts/task_4ceb6255'
cargo run --locked -q -p me-editor --message-format=short -- --nographics --verify-input-actions "$out/baseline-1280" --width 1280 --height 720 *> "$out/baseline-1280.log"
& "$env:CARGO_TARGET_DIR/debug/me-editor.exe" --nographics --verify-input-actions "$out/editor-1024x768" --width 1024 --height 768 *> "$out/editor-1024x768.log"
```

修复后两档使用同一 Debug 二进制，SHA-256 为 `94a24daaf052df3bc34d1d25796880465ab00ff8b33f40473308a166358530c4`。1280 档沿用启动队列时指定的目录名 `baseline-1280`。

| 档位 | 退出码 | F01–F18 | 逐帧报告及 SHA-256 |
| --- | --- | --- | --- |
| 1280×720 | 0 | 18/18 | `baseline-1280/run-31420-1796529249780365400/input-actions.jsonl` · `f637c118973c690a9440e36fbaee1fe35e9b40313c4bc21dabe1bb972da14be6` |
| 1024×768 | 0 | 18/18 | `editor-1024x768/run-7764-1796529261135479800/input-actions.jsonl` · `586c5324f87548f3a1debe12283091e1ac4c4e928faf91e9c5e51886e4f31ff7` |

- 两档 F01 都只有一次 `Gameplay/Jump Started`，且脚本收到事件、指示器变绿。F02 无重复，F03 正常 `Released`，F07、F17、F18 同帧均按 `Started → Released` 顺序。
- 焦点复验通过。F10 仅取消原移动，F11 提交中文并退焦且无动作，F12 仅起跳一次，F13 失焦仅产生 `Canceled`。F14–F16 均无游戏动作，F16 仍保留覆盖项，F17 重按新键才触发。
- IAB-01、IAB-12、运行态重绑反馈、RB-SWAP、PLAY-STOP、HOST-CAPTURE、HOST-SHORTCUTS、RB-LEGACY 两档均通过。Stop 校验运行态动作资源回收、覆盖隔离和场景 dirty 状态恢复。
- `git diff --check` 与暂存区空白检查均退出 0。

## 待批次验证与范围

正式候选及跨端验证留待批次。定向证据来自无头 Editor 输入控制器，覆盖 Game 捕获、Canvas 焦点和 Play 动作发布，Windows 桌面原生输入投递未纳入本次运行。
