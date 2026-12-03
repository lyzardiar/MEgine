# subtask_1d563ad0｜SE-04～05 共享回放证据与 Player

## 变更与 Editor 接线

- `crates/me-vfx/src/sub_emitters.rs`、`simulation.rs`、`simulation/sub_emitters.rs` 记录 Local 出生在粒子池中的 `local_xyz`，并从运行时告警去重分支取结构化证据。
- `crates/me-scene/src/particle_subemitter_evidence.rs` 及 `particle_subemitter_evidence/actions.rs` 提供共享报告和动作回放。帧内的 `subemitters.warnings` 包含 `parent_id`、`slot`、`target_id`、`reason`，`subemitters.rejections` 保留每步计数。帧内 `actions` 记录动作及前后场景记录 ID，`null` 表示当时没有该身份的实体。
- `crates/me-player/src/args.rs`、`headless_capture.rs` 接入 `--particle-2d-subemitter-actions <JSON>`。JSON 文件内容为 `truth.json` 中指定用例的带 `after_frame` 的 checkpoint 数组。动作在采样之后按固定步执行，同一步维持文件顺序。删除以独立场景事务保存原记录，恢复校验 Undo 返回的实体携带同一 ID。
- Editor 复用 `ACTIONS` 常量、`ReplayActions::load(&Path, u64)` 和 `Report::sample_with_actions(&mut World, u64, Option<&mut ReplayActions>)`。后者依次调用 `Report::sample`、`ReplayActions::after_sample(&mut World, u64)` 并附录动作回执。从 F0 起每步调用一次。Editor 接线后可把下例的 Player 报告参数换成 `--verify-particles-2d-subemitters`，并使用独立输出路径。

## 复跑

从仓库根运行。将 `$caseId` 设为 `SE-04-recovery`、`SE-04-missing`、`SE-04-self`、`SE-05`、`SE-05-stop`、`SE-05-disable`、`SE-05-boundaries` 或 `SE-05-query-zero` 可单独复跑。

```powershell
$out = 'tmp/docs-artifacts/subtask_1d563ad0'
$fixture = 'assets/particles-2d-subemitters'
$caseId = 'SE-04-recovery'
$truth = Get-Content "$fixture/truth.json" -Raw | ConvertFrom-Json
$case = $truth.cases | Where-Object id -eq $caseId
New-Item -ItemType Directory -Path $out -Force | Out-Null
$project = '.'
$scene = "$fixture/scenes/$($case.scene).mscene.ron"
if ($case.scene_variant) {
    if (!(Test-Path "$out/variants")) { python -B "$fixture/fixture.py" --stage "$out/variants" }
    $project = "$out/variants/$($case.scene_variant)"
    $scene = "scenes/$($case.scene).mscene.ron"
}
$flags = @($case.flags)
$actions = @($case.checkpoints | Where-Object { $null -ne $_.after_frame })
if ($actions.Count) {
    $actionFile = "$out/$caseId-actions.json"
    ConvertTo-Json -InputObject $actions | Set-Content -Encoding utf8NoBOM $actionFile
    $flags += @('--particle-2d-subemitter-actions', $actionFile)
}
cargo run -q -p me-player -- --nographics --particle-2d-subemitters-report "$out/$caseId.json" --project $project --scene $scene --frames $case.frames[-1].frame @flags
```

## 验证记录

- 夹具校验及隔离生成退出码 0。6 对场景及侧车、18 组回放与 1 组旧对照，夹具 SHA-256 `8e7d54924c68eb711296bdd4ec72c35ea361aca0da03f88ad944263d39fb9d1c`。
- `cargo run -q -p me-player` 使用共享 `target/` 完成 Debug 单包编译和 Recovery 无头回放，退出码 0。用同一 Debug Player 执行 `python -B tmp/docs-artifacts/subtask_1d563ad0/verify.py "$env:CARGO_TARGET_DIR/debug/me-player.exe"`，9 组 SE-04～05 用例逐步对账通过，退出码 0。原始报告、日志、动作输入及本地比对脚本位于 `tmp/docs-artifacts/subtask_1d563ad0/`。
- Recovery F1 删除 42，F2 拒绝一次并恢复 42，F3 零请求、零出生，F4 只接受父 ord 1，目标新生 ord 0、1。报告 SHA-256 `ed1c6915af398f577b5c75646129cc294490a3dd9f7e9d4d6d0044b3a418aadc`。
- missing、self 各在 F2 和 F4 拒绝一次，父记录 10 的 Collision 槽各只发出一条告警，所报目标分别为 42、10。结构化报告与运行日志均已核对。
- LocalPose F2 池内 `[4.75,-20,2]`、世界 `[0.5,0,3]`。Stop／disable F1 采样时父池各有 1 粒，F2 父池清空，当步及后续均无子请求。独立碰撞报告与同时启用子发射报告时的碰撞报告 SHA-256 均为 `67c062ad8ade3dbb4c77800835cd283a86a038847e6c2a45676f046377c055d7`。
- 批次验证范围为 Editor／Player 双端正式候选各运行两轮、预览会话和冻结旧 RON／BIN 对照。双端须使用相同夹具、预算和动作，并按规格精度对账。
