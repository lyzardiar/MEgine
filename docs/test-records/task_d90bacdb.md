# task_d90bacdb · 2D CPU 子发射动态取证

## 集成范围

- 平台已合入共享／Player 子单 `868d085` 和 Editor 子单 `1f35e4a`。在集成树 `551fc92` 核对 `035b034` 的六个场景、18 条真值和一项旧档对照。继续使用 `assets/particles-2d-subemitters/truth.json`。
- `crates/me-vfx/src/{sub_emitters.rs,simulation.rs,simulation/sub_emitters.rs}` 从粒子池取 Local 出生坐标，从运行时去重分支采集父 ID、槽、目标 ID、原因。`crates/me-scene/src/particle_subemitter_evidence{.rs,/actions.rs}` 统一逐步字段及动作顺序。每步采样后执行动作，恢复时验证原场景记录 ID。
- `crates/me-player/src/{args.rs,headless_capture.rs}` 和 `crates/me-editor/src/headless_particles_2d/subemitters{.rs,/session.rs}` 接入同一动作输入。Editor 通过 `crates/me-editor/src/particle_preview.rs` 采集实际模拟状态并走离屏 Scene／Game 路径。
- `scripts/verify-particle-subemitter-replay.py` 从真值生成动作与隔离变体，逐帧校验报告，保留每个进程的日志、退出码和 JSON。旧档口径为有序粒子及 Quad、整数计数和诊断精确一致，浮点逐分量容差 `1e-4`。

## 本轮快检

| 探针或命令 | 实际结果 | 退出码 |
| --- | --- | --- |
| `python -B assets/particles-2d-subemitters/fixture.py --check` | 6 对场景与侧车、18 条轨迹和 1 项旧对照。夹具 SHA-256 `8e7d54924c68eb711296bdd4ec72c35ea361aca0da03f88ad944263d39fb9d1c` | 0 |
| 下方 `--player` 动态矩阵 | 9 组，共 47 帧通过。Recovery 在 F1 删除 42，F2 拒绝一次并恢复 42，F3 无补发，F4 仅由父 ord 1 产生子 ord 0、1。Missing 和 Self 的 Collision 槽各告警一次，F2、F4 分别拒绝。Local F2 为 `[4.75,-20,2]`，世界为 `[0.5,0,3]`。Stop／Disable 后父池为空 | 0 |
| 下方 `cargo run -q -p me-editor` 会话探针及 `--editor` 矩阵 | 集成 Editor 单包通过编译。SE-04／05 共 9 组 47 帧，与 Player 的完整逐帧对象全等。SE-06 两次会话报告 SHA 相同，Play F0～F4 通过，Stop 恢复暂停的 F2，首次 Step 等于独立 F3，Scrub `0→3→2→1→2` 各步等于独立回放，9 项会话断言全过 | 0 |
| 下方旧 RON 对照 | `BudgetAndRegression` 的 Debug Editor／Player 均与冻结 Player 的 F0～F5 对账通过。Player 最大 JSON 数值差 `3.99e-8`，浮点转回 f32 后 412 项全等，子发射计数和列表为空 | 0 |
| 下方旧 BIN 对照 | 原 `1d6d721` 写入的 `particle_collision_v31.bin`，文件头 `MSCENE31`，SHA-256 `04cb31b324d9411e616ee99196836f64391e3c62a2d6ed9c26c82a0ef5cc7af5`。Debug Editor／Player 均与冻结 Player 的 F0～F5 对账通过。Player 最大 JSON 数值差 `7.25e-9`，浮点转回 f32 后 144 项全等。冻结 Player 初次仅用 `--nographics` 退出 1，改用下方原版离屏入口后退出 0 | 0 |

Player 复用共享 Debug 可执行文件，SHA-256 `1e048912d0291738dab8800723f5e4b6252d7c071d82dafcff44a0da5411a93d`。`git diff --name-only 868d085 HEAD -- crates/me-player crates/me-vfx crates/me-scene` 输出为空。Recovery 报告 `SE-04-recovery-player.json` SHA-256 `ed1c6915af398f577b5c75646129cc294490a3dd9f7e9d4d6d0044b3a418aadc`，Local 报告 `SE-05-player.json` SHA-256 `f56f3352e14bcb631849d7f41baa243d43869c979e095676b000305dc996fef4`。

Debug Editor SHA-256 `d67282d8beb01097f7c58dc21a2d09f891a158eae93850c5b9aca5f58029a45a`。会话报告 `session.json` SHA-256 `3522362ef4fdf8f5d30e87a37e7e2bd0fb14efc7a22db829f67d1aa54f812111`，包含实际池、种子与序号、Scene／Game 离屏哈希、撤销重做事务及脏标。原始报告、动作输入、日志、退出码和 SHA-256 清单保存在主工作区 `tmp/docs-artifacts/testing-batches/particles-2d-subemitters/task_d90bacdb/`，随工作树回收仍可复用。

## 复跑命令

以下命令从仓库根执行。每轮矩阵使用全新输出目录。`$Editor`、`$Player` 指向对应候选，可替换为 QA 同源冻结可执行文件。

```powershell
$out = 'tmp/docs-artifacts/task_d90bacdb'
$Editor = Join-Path $env:CARGO_TARGET_DIR 'debug/me-editor.exe'
$Player = Join-Path $env:CARGO_TARGET_DIR 'debug/me-player.exe'
python -B scripts/verify-particle-subemitter-replay.py --output "$out/player-pass1" --player $Player
python -B scripts/verify-particle-subemitter-replay.py --output "$out/editor-pass1" --editor $Editor

cargo run -q -p me-editor -- --nographics --verify-particles-2d-subemitters "$out/session.json" --project assets/particles-2d-subemitters --scene scenes/Lethal.mscene.ron --frames 4 --particle-2d-subemitter-preview-session
cargo test -q -p me-editor sub_emitter_inspector_preserves_invalid_records_and_revalidates_choices
```

旧档的冻结 Player 使用 `task_a98d2be4` 的 `1d6d721`。以下命令为每种档案各采集两份报告，并校验 F0～F5。旧 RON 冻结回执也可直接复用 `tmp/docs-artifacts/testing-batches/particles-2d-subemitters/task_cb8ffccb/old-player-budget-and-regression-f0-f5.json`，SHA-256 `6fba3996b6b97cc8b6b0e3e22e05d9d5d2e7ca033ff6dac35884b8316426b650`。

```powershell
$FrozenPlayer = Join-Path $env:CARGO_TARGET_DIR 'particles-collision-release-1d6d721/bin/me-player.exe'
$oldRon = 'assets/particles-2d-collision/scenes/BudgetAndRegression.mscene.ron'
$oldBinProject = "$out/old-bin-project"
New-Item -ItemType Directory -Force $oldBinProject | Out-Null
Copy-Item crates/me-scene/src/format/fixtures/particle_collision_v31.bin "$oldBinProject/Legacy.mscene.bin"

& $FrozenPlayer --project . --scene $oldRon --frames 5 --width 320 --height 180 --headless-capture "$out/old-ron-frozen.png" --particle-2d-collision-report "$out/old-ron-frozen.json"
& $Player --nographics --project . --scene $oldRon --frames 5 --particle-2d-subemitters-report "$out/old-ron-player.json"
& $Editor --nographics --project . --scene $oldRon --frames 5 --verify-particles-2d-subemitters "$out/old-ron-editor.json"
python -B scripts/verify-particle-subemitter-replay.py --compare-old "$out/old-ron-frozen.json" "$out/old-ron-player.json"
python -B scripts/verify-particle-subemitter-replay.py --compare-old "$out/old-ron-frozen.json" "$out/old-ron-editor.json"

& $FrozenPlayer --project $oldBinProject --scene Legacy.mscene.bin --frames 5 --width 320 --height 180 --headless-capture "$out/old-bin-frozen.png" --particle-2d-collision-report "$out/old-bin-frozen.json"
& $Player --nographics --project $oldBinProject --scene Legacy.mscene.bin --frames 5 --particle-2d-subemitters-report "$out/old-bin-player.json"
& $Editor --nographics --project $oldBinProject --scene Legacy.mscene.bin --frames 5 --verify-particles-2d-subemitters "$out/old-bin-editor.json"
python -B scripts/verify-particle-subemitter-replay.py --compare-old "$out/old-bin-frozen.json" "$out/old-bin-player.json"
python -B scripts/verify-particle-subemitter-replay.py --compare-old "$out/old-bin-frozen.json" "$out/old-bin-editor.json"
```

## 交接给 task_eeebe6b2

使用同源 Release Editor／Player 各跑两轮，核对双方对 `truth.json` 的逐步判定并比较两轮报告。Inspector 自引用拒绝按上方定向测试复查。旧档快检使用两个历史场景，正式门禁再用 `1d6d721` 的 `me_scene::load_scene_ron`／`save_scene_bin` 把同一份 `BudgetAndRegression` RON 写为 MSCENE31，沿用上述命令对比同一场景的 RON／BIN 及双端，保留原写入器、档案和候选指纹。
