# task_c000cec9 · Editor／Player 共享输入动作与脚本重绑

## 集成范围

- 在父分支集成共享路由 `582f963`、QuickJS 事务 `0d17ef0`、Editor Game `5f8428d`、Player／CLI `046ab5a` 及固定夹具 `b3d1010`，对应 `docs/designs/input-action-bindings.md` §3–5。
- `crates/me-platform/src/action_{eval,model,rebind}.rs`、`crates/me-ui-bridge/src/{input_actions,canvas_pointer,canvas_replay}.rs`、`crates/me-ui-bridge/src/canvas_replay/actions.rs` 提供双端共享的五层消费顺序、按键所有权和回放协议。`E`、`K`、`ShiftLeft` 经过同一物理键解析。检查点比较有序 `action_events`、完整 `pressed_actions` 和指定槽位的 `binding_labels`。
- `crates/me-script/src/action_input.rs`、`crates/me-script/src/host_api/`、`crates/me-script/src/{host_api.js,sdk_behavior.d.ts}` 接通动作查询与重绑。脚本回调成功才应用暂存操作，保存由宿主在帧末兑现。
- `crates/me-editor/src/{game_actions,game_input,game_nav_bridge,headless_input_actions,keyboard,main,scene_ops}.rs` 接通 Game 五键、文本与 IME、捕获及暂停清理、保留快捷键和 `--verify-input-actions`。Play 默认使用内存覆盖，Stop 销毁会话并还原进入 Play 前的 `scene_dirty`。
- `crates/me-player/src/{action_input,args,canvas,canvas_events,headless_capture,native_canvas}.rs` 接通窗口动作路由、`--event-script` 和 `--input-overrides`。默认覆盖位于工程或可执行文件目录下的 `Save/input_overrides.ron`。`crates/me-cli/src/{build_cmd,package_output,web_build,web_manifest}.rs` 负责桌面及 Web 包的基线字节复制与旧工程缺档兼容。

## 夹具与定向证据

`assets/input-action-bindings/` 的双槽基线 SHA-256 为 `c4b7d3f8d7880123bcb4b977cdacba788df5fcfc4f96ea7b1fc7383f98ae1379`，真值 RON 为 `1f4be280097c6764bb5ddfdfb5a418248d3313691a11ff6bece184519a6647c4`，与 `task_01f33850` 固定夹具一致。该任务的原始驱动指纹为 `5dcb2d2921cd8f41729095a2c770fdf44b43923832aa4f4a309868f0429ad5b0`，本单补充运行工程基线保护断言后，驱动指纹为 `9c16a2decad9cecf3847468c6b5f71fc0a32e0e0ad7c1498f2068db329d3ac38`。

| 命令或证据 | 实际结果 |
| --- | --- |
| `python scripts/check-input-action-truth.py` | 退出 0，18 帧离线通过，运行回执 0 条。 |
| `python scripts/test-input-action-driver.py` | 退出 0，模拟验证 F16 快照和 K 重开，缺帧、异常回执与运行工程基线写入均被拒绝。`driver-final.log` 的 SHA-256 为 `4083a141081285f73c5253cd569e0a6c0544468bf455d0053f01ed1a957a714e`。 |
| `node scripts/test-input-action-controller.cjs`、`node --check assets/input-action-bindings/Scripts/ActionArenaController.js` | 均退出 0，覆盖 `ctx.input`、重绑策略、Completed 后保存、重置与解绑。 |
| `npm run check:asset-meta` | 退出 0，检查 95 项，缺失、未跟踪、错误均为 0。 |
| `python scripts/check-arch.py` | 退出 0，25 个 crate，45 条文件长度软告警，包含 `crates/me-editor/src/game_input.rs` 611 行。 |
| `git diff --check f3deb92`、`git diff --cached --name-status -- docs` | 均退出 0，文档暂存为精简测试记录。 |
| `cargo run --locked -q -p me-editor --message-format=short -- --nographics --verify-input-actions tmp/docs-artifacts/subtask_23022607` | 复用 Editor 分片 `f51c77a` 退出 0 的记录，F01–F18、RB-SWAP、PLAY-STOP、HOST-CAPTURE、HOST-SHORTCUTS、RB-LEGACY 共 23 项通过。已复核共享主工作区 `tmp/docs-artifacts/subtask_23022607/editor-1.log` 的 SHA-256 `bd52d474379ec24ddfb281ecf6ad91a25d6490e8c98243e4f7a0804953bbaba9`。 |
| `cargo test -q -p me-platform --test action_arena_fixture` | 复用夹具分支 `b3d1010` 的退出 0 回执，1 项通过，实测 `InputActionAsset::load` 的双槽格式。 |
| `cargo test -q -p me-ui-bridge --test action_routing -- --include-ignored`、`cargo test --locked -q -p me-script --lib action_input_` | 分片回执均退出 0，共享路由 5 项、脚本事务 3 项通过。见 `docs/test-records/subtask_95c31fe1.md` 与 `docs/test-records/subtask_5d9ec803.md`。 |

本分支增开一轮定向 Cargo 检查。首条 `cargo test --locked -q -p me-platform --test action_arena_fixture` 在共享构建队列中等待，随交接结束排队，未产生新的 Cargo 退出码。共享目录的 Editor 二进制已被其他构建覆盖，探测产生 0 个动作检查点。本单的真实 Editor 证据来自已复核的分片回执，Player 新进程与 CLI 打包留待冻结候选执行。

## F16 新进程交接

驱动先用 `through-f16.ron` 和 `f16-live.ron` 执行 F01–F16，将覆盖文件复制为 `f16-snapshot.ron`。F01–F18 全回放使用独立的 `full-overrides.ron`，F18 恢复默认后保留 F16 快照。新 Player 首帧回放 `reopen-k.ron`，断言槽 0 标签为 `K`、按压与释放事件有序出现、帧末按住集合为空。`scripts/run-input-action-truth.py` 在 F16、F18 和 RB-REOPEN 后分别校验实际运行的临时工程基线，另行核对源基线及 F16 快照的 SHA-256。`scripts/test-input-action-driver.py` 模拟 F16 写坏运行工程基线并断言立即退出。

```powershell
$run = 'tmp/docs-artifacts/testing-batches/input-action-bindings'
python scripts/run-input-action-truth.py --player $player --editor $editor --out $run
& $player --project "$run/project" --scene assets/input-action-bindings/scenes/ActionArena.mscene.ron --width 1280 --height 720 --event-script "$run/reopen-k.ron" --input-overrides "$run/f16-snapshot.ron" --headless-capture "$run/reopen-rerun.png"
```

`$player` 和 `$editor` 指向冻结候选可执行文件。第二条运行命令复用驱动生成的 F16 快照，可单独复现 RB-REOPEN。驱动默认执行 `1280×720`。`task_f22d7740` 负责冻结同一 Release 候选并核验两个 Player 分辨率、RB-REOPEN、RB-CORRUPT、旧工程双端兼容及桌面／Web 打包。原始日志同步至共享主工作区 `tmp/docs-artifacts/task_c000cec9/`。
