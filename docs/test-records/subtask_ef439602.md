# subtask_ef439602 · Player 动作输入与 CLI 基线打包

## 变更与验证范围

- `crates/me-player/src/{action_input,args,main,canvas,canvas_input,native_canvas}.rs` 接入共享动作路由、脚本会话、窗口输入、焦点生命周期及覆盖落盘。`--input-overrides` 指定独立覆盖位置，默认位置为项目根或可执行文件目录下的 `Save/input_overrides.ron`。
- `crates/me-player/src/{canvas_events,headless_capture,headless_screen_reader}.rs` 接入离屏重放，支持有序动作事件、按住动作完整集合、绑定槽位标签和 Canvas checkpoint 回执。旧夹具的 `FocusLost` 在下一重放帧隐式恢复焦点。
- `crates/me-cli/Cargo.toml`、`crates/me-cli/src/{build_cmd,package_output,web_build,web_manifest}.rs` 打包时按字节复制现存的 `ProjectSettings/InputActions.ron`，允许旧工程缺档，按包清单哈希清理由历史打包写入且内容未被改动的旧文件。
- `crates/me-platform/src/{action_eval,action_rebind}.rs` 补齐集成时发现缺失的事务状态克隆和动作组启用状态查询。

## 本地证据与复现

证据目录为 `tmp/docs-artifacts/subtask_ef439602/`。固定夹具来自 `origin/agentcrew/task_01f33850` 的 `b3d10108af67d84cb96d744bf711b4a19278e792`，解包于该目录下的 `upstream-01f33850/`。

| 核对对象 | SHA-256 |
| --- | --- |
| `ProjectSettings/InputActions.ron` | `c4b7d3f8d7880123bcb4b977cdacba788df5fcfc4f96ea7b1fc7383f98ae1379` |
| `repros/action-truth.ron` | `1f4be280097c6764bb5ddfdfb5a418248d3313691a11ff6bece184519a6647c4` |
| `scripts/run-input-action-truth.py` | `5dcb2d2921cd8f41729095a2c770fdf44b43923832aa4f4a309868f0429ad5b0` |

| 命令或检查 | 实际结果 | 证据 |
| --- | --- | --- |
| `python scripts/check-arch.py` | 退出 0，25 个 crate，44 条软告警 | `arch.log` |
| 夹具目录内执行 `python scripts/check-input-action-truth.py` | 退出 0，18 个帧断言，0 条真实运行回执 | `fixture-contract.log` |
| 夹具目录内执行 `python scripts/test-input-action-driver.py` | 退出 0，模拟进程覆盖隔离和预期失败检测 | `driver-mock.log` |
| `Get-FileHash -Algorithm SHA256` 核对三项固定夹具 | 退出 0，哈希与上表一致 | `fixture-sha256.log` |
| 13 个变更 Rust 文件执行 `rustfmt --edition 2024 --config skip_children=true --emit stdout <file>` | 退出 0，语法解析通过 | 控制台 |
| `cargo test -q -p me-cli --lib package_input_actions_preserves_bytes_and_accepts_missing_baseline` | 退出 0，匹配 0 个用例。该用例位于 CLI 二进制目标 | 控制台 |
| `cargo test -q -p me-cli --bin me-cli package_input_actions_preserves_bytes_and_accepts_missing_baseline` | 集成候选首次编译退出 101，`me-script` 需要 `ActionEvaluator: Clone` 及 `is_action_map_enabled`，已补齐接口 | `cli-test.log` |
| `cargo check -p me-player --tests --message-format=short` | 独立候选 `332ced6` 退出 101，缺少共享路由与脚本 API，随后在 `8438fcd` 合入依赖 | `player-check.log` |
| `git diff --cached --check` 和文档暂存审查 | 退出 0，文档区仅新增本任务回执 | 控制台 |
| 修复后的定向 CLI 测试、Player 快检和重开单测 | 截至交付检查仍在受管队列，尚无退出码 | `cli-integrated-test.log`、`player-integrated-check.log`、`player-reopen-unit.log` |

## 集成验证

```powershell
cargo test -q -p me-cli --bin me-cli package_input_actions_preserves_bytes_and_accepts_missing_baseline
cargo check -p me-player --tests --message-format=short
cargo test -q -p me-player --bin me-player action_checkpoint_reads_override_and_checks_first_tap
cargo build -p me-player --message-format=short
$evidence = 'tmp/docs-artifacts/subtask_ef439602'
python "$evidence/upstream-01f33850/scripts/run-input-action-truth.py" --player "$env:CARGO_TARGET_DIR/debug/me-player.exe" --out "$evidence/player-truth"
```

真实回放截至交付检查尚未开始。回放要求使用含本单、共享路由 `9610786` 与脚本会话 API `1b7515d` 的同一候选。驱动先写 `f16-live.ron`，复制到 `f16-snapshot.ron`，使用独立的 `full-overrides.ron` 回放至 F18，再新起 Player 检查 K 标签和 `Started`、`Released`，核验源基线和快照哈希。固定 F18 同帧点击 Reset 后按 Space，须核验 Reset 按钮的 Canvas 提交键消费是否影响按键断言。正式双端 Release 回归由 `task_f22d7740` 执行。

若 F18 失败且先前的 F16 已产生快照，可在离屏进程中独立复现重开检查，并对比运行前后的 SHA-256。

```powershell
$run = "$evidence/player-truth"
$paths = @("$run/project/ProjectSettings/InputActions.ron", "$run/f16-snapshot.ron")
Get-FileHash -LiteralPath $paths
& "$env:CARGO_TARGET_DIR/debug/me-player.exe" --project "$run/project" --scene assets/input-action-bindings/scenes/ActionArena.mscene.ron --width 1280 --height 720 --event-script "$run/reopen-k.ron" --input-overrides "$run/f16-snapshot.ron" --headless-capture "$run/reopen.png"
Get-FileHash -LiteralPath $paths
```
