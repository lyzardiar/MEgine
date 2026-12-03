# subtask_1b78c8dc｜QuickJS 事件与 Prefab 回归

冻结候选 `5651798143d9ef62e83795e64fdd50f03a7d99d6`，Windows x64 Release；Editor SHA-256 `0b86027bafea88cbbe0538a49fbabf89d12223e9ef78aae61d4e2268e22d5c7d`，Player `292098bfe9d068a2918c16adf1ed1f365e089b0c8290ca748fa16d080f000d03`，与 candidate.json 一致。当前源码 HEAD `720f74330059eb46d515a9acd81db380e3c4cf8f`。未重建候选或修改业务代码。回执根 E 为 `G:/work/github/MEgine/tmp/docs-artifacts/script-execution-priority/task_3bb5a493/events-prefab/`；所有宿主无头或离屏。

## 冻结候选

- 动画脚本事件：`crew-build -- python -B scripts/run-animation-event-verification.py --editor G:/work/github/MEgine/tmp/shared-release-candidates/5651798/me-editor.exe --player G:/work/github/MEgine/tmp/shared-release-candidates/5651798/me-player.exe --out-dir <E>/animation`，退出 0，13 个双端检查点及 Edit 零派发 1 项通过、0 失败；双端日志按固定真值逐行核对。`animation/verification.json` SHA-256 `b3565d8d6e090986338ff23de63343c6d545f3485fd44a3969733279bc7f0d76`，日志 `animation-driver.log`。
- Canvas 旧点击及生命周期：`crew-build -- <Editor> --nographics --verify-script-lifecycle <E>/canvas-editor`，退出 0，6 组通过、0 失败，包含旧 Canvas 点击和槽顺序；`canvas-editor.log`。Player 的 Canvas、物理脚本触发器见下一项，不单独宣称通过。
- Canvas／2D 物理脚本示例：`crew-build -- python -B scripts/verify-canvas-platformer-sample.py --binary-dir G:/work/github/MEgine/tmp/shared-release-candidates/5651798 --output <E>/platformer --skip-benchmark`，退出 1。Editor 5 项中 3 通过、2 失败，均报告 `Save did not persist the changed edit transform`，断言位置 `crates/me-editor/src/headless_platformer_sample.rs:200`；Editor 提前退出使 4 个双端帧对账缺少 Editor 文件（0/4），不能判断差异。Cook 与 6 次 Player 进程均退出 0，但键盘、手柄两项通关真值均失败；键盘结果仅收集 1/2 水晶、角色掉落，脚本故障槽为 0。详见 `platformer/summary.json`、`platformer/editor/verify-platformer-sample.json` 及各日志；summary SHA-256 `80a23ceb4a0fc478905b77e9755e3464655de0df2d98bcc878e2c2b807bf1336`。使用当前集成树夹具，尚未证明故障根因或归属于优先级实现。
- 补充 3D 物理事件：`crew-build -- python -B assets/physics-3d-events-layers/verify.py --editor <Editor> --player <Player> --proof tmp/docs-artifacts/testing-batches/physics-3d-events-layers/subtask_1b78c8dc`，退出 0，驱动 6 通过／0 失败，Editor 8 通过／0 失败；`physics-retry/comparison.json` SHA-256 `bf4828e697fdf9805018362f0fdc35404d2c6b5c7e60770ae3e184760a433e65`。驱动从当前 checkout 读取 HEAD 填入 candidate 字段，该字段不是二进制版本，以上述冻结指纹为准。本回放不证明 2D JS 触发器通过。首轮指定 `<E>/physics` 被脚本目录约束拒绝，退出 1、宿主未启动，保留 `physics-driver.log`。

## 当前源码定向单测

以下均退出 0，各 1 通过／0 失败，原日志和退出码在 E 同名 `.log`／`.exit`。未将其作为 Release 候选运行结论。

- `cargo test --locked --offline -q -p me-script --lib script_priority_changes_from_a_host_write_take_effect_at_the_next_phase -- --nocapture`：`snapshot`，派发快照。
- `cargo test --locked --offline -q -p me-scene --lib script_priority_migrates_v45_slots_and_keeps_interpolation -- --nocapture`：`migration45`，MSCENE45 槽迁移。
- `cargo test --locked --offline -q -p me-scene --lib script_priority_prefab_whole_slot_override_survives_save_refresh_and_revert -- --nocapture`：`prefab-priority`，整槽覆盖保存、刷新和恢复。
- `cargo test --locked --offline -q -p me-scene --lib prefab_links_roundtrip_copy_and_restore_without_sources -- --nocapture`：`prefab-links`，按 task_e564dd69 原命令。
- `cargo test --locked --offline -q -p me-scene --lib prefab_registry_tracks_four_states_and_rename_read_only -- --nocapture`：`prefab-registry`，按 task_e564dd69 原命令。

待修复并重测：Editor 保存断言、Player 两输入设备的通关真值和四帧双端对账；当前无法签收本项 Canvas／2D 物理脚本事件双端回归。原始回执均在 E；3D 驱动原产物还在工作树 `tmp/docs-artifacts/testing-batches/physics-3d-events-layers/subtask_1b78c8dc/`，已复制轻量 JSON／日志到 E。
