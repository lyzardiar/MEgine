# task_c295a5ff 静态 3D 导航取证

变更范围为 `crates/me-editor/src/headless_nav3d*`、`nav_actions.rs`、`nav_panel/surface.rs`、Editor 参数分发、`crates/me-scene/src/navigation/{bake,evidence}.rs`、`crates/me-asset/src/navmesh*`、`crates/me-player/src/nav_state_report*` 和 `scripts/check-static-navmesh-3d-pixels.py`。基准夹具沿用原 GUID。封门和部分可达输入分别写入独立项目 `project-n2-b`、`project-n4-b2`，脚本字段和起点都随场景进入 Cook。

## 无头复现

从仓库根目录运行。三个可执行文件取同一版本。定向回放用共享 Debug，跨端批次沿用原 QA 单冻结的 Release。

```powershell
$stage = 'tmp/docs-artifacts/task_c295a5ff'
$editor = Join-Path $env:CARGO_TARGET_DIR 'debug/me-editor.exe'
$player = Join-Path $env:CARGO_TARGET_DIR 'debug/me-player.exe'
$cli = Join-Path $env:CARGO_TARGET_DIR 'debug/me-cli.exe'
New-Item -ItemType Directory -Force $stage | Out-Null
$env:RUST_LOG = 'me_scene::navigation::registry=warn'
& $editor --nographics --verify-static-navmesh-3d $stage *> "$stage/editor.log"
$editorExit = $LASTEXITCODE
if ($editorExit -ne 0) { Get-Content "$stage/editor.log" -Tail 12 }

# 每组单独统计实际 WARN。前两组都是 MissingAsset，分别对应启动缺件和运行中热删。
$case = $null
$warnings = @{}
foreach ($line in Get-Content "$stage/editor.log") {
    if ($line -match '^N5 BEGIN (\S+)') { $case = $Matches[1]; $warnings[$case] = 0 }
    if ($case -and $line -match 'WARN.+navigation::registry.+NavMeshWarnKey') { $warnings[$case]++ }
    if ($line -match '^N5 END ') { $case = $null }
}
if ($warnings.Count -ne 4 -or @($warnings.Values | Where-Object { $_ -ne 1 }).Count) { throw 'N5 WARN count differs' }

foreach ($case in 'n1','n2-b','n4-b2') {
    $source = if ($case -eq 'n1') { "$stage/project" } else { "$stage/project-$case" }
    $cooked = "$stage/cooked-$case"
    $final = if ($case -eq 'n4-b2') { 300 } else { 190 }
    & $cli build $source --out $cooked
    if ($LASTEXITCODE -ne 0) { throw "Cook $case failed ($LASTEXITCODE)" }
    foreach ($inputProject in $source,$cooked) {
        $channel = if ($inputProject -eq $source) { 'source' } else { 'cooked' }
        $report = "$stage/player-$case-$channel.ron"
        & $player --project $inputProject --width 128 --height 96 --frames $final --headless-capture "$stage/$case-$channel.png" --nav-query-plan "$stage/$case-queries.ron" --nav-state-report $report
        if ($LASTEXITCODE -ne 0) { throw "Player $case $channel failed ($LASTEXITCODE)" }
        & $editor --nographics --compare-static-navmesh-3d "$stage/editor-$case.ron" $report
        if ($LASTEXITCODE -ne 0) { throw "Compare $case $channel failed ($LASTEXITCODE)" }
    }
}

foreach ($size in @(@(1280,720),@(1024,768))) {
    $w, $h = $size
    foreach ($frame in 0,90,150,190) {
        & $player --project "$stage/cooked-n1" --width $w --height $h --frames $frame --headless-capture "$stage/player_${w}x${h}_f$frame.png"
        if ($LASTEXITCODE -ne 0) { throw "Player pixel capture failed ($LASTEXITCODE)" }
    }
}
python scripts/check-static-navmesh-3d-pixels.py $stage $stage
if ($LASTEXITCODE -ne 0) { throw 'Navigation pixel comparison failed' }
if ($editorExit -ne 0) { throw "Editor replay failed ($editorExit), see editor.log" }
```

CPU 定向检查可添加 Editor 参数 `--nav-cpu-only`，输出全部 RON 和界面断言，省去 PNG。七帧为 F0、F30、F60、F90、F150、F183、F190，N4-B2 增加 F300 止挡。对账核对稳定 ID、路径与多边形、状态、世界坐标及旋转。四元数夹角比较接受等价的正负号。

## 界面与像素负例

| 验收项 | 独立复现步骤与判据 |
| --- | --- |
| NVU-07 | 打开 Navigation → Path Preview。封门工程输入 `(-15,0,-4) → (-21,0,-4)`，关闭 Allow Partial，检查四岛、红色 Unreachable 与 Scene 阻断虚线，Play 后选 #11 查看 Stopped／Unreachable／0.00 m/s。基准工程从 `(-40,0,4)` 查 `(-40,0,-3)`，包络 `(0.4,0.5,0.4)`，检查 InvalidTarget 与包络盒，再查询 `(-40,0,-7.5)`，检查后院 Unreachable。N4-A 从 `(-4,0,0)` 查 `(16,0,0)`，关闭 Allow Partial，检查悬空岛 Unreachable。 |
| NVU-08 | 对同一 N4 查询开启 Allow Partial，检查琥珀可达线、腐蚀边止挡标与红色剩余虚线。打开 `project-n4-b2` 按 Play，通过实际脚本绕北侧，核对最终零速和止挡。 |
| NVU-09/10 | 启用 #24 后检查 StaleGeometry 和重烘前后侧车字节。故障回放检查 MissingAsset、CorruptNavMesh、UnsupportedVersion 和 NavMeshUnavailable。Play 中检查 Bake 和 Clear 的交互状态。点击 Bake 后继续单步，确认原 Play 会话恢复移动。缺件 Cook 的退出 3 留给共享批次。 |
| NVU-11/12 | 基准 Play 后 Pause、逐帧 Step、Stop，核对回执和场景还原。200 px 栏检查按钮宽度、横向越界、重叠，聚焦数值字段后发送 Q/W/E/R/T/F/Delete。 |
| P2–P5 | 双分辨率逐帧检查绿色代理命中及离场的非绿／灰地面。负例可把 Player 某分辨率的 F0 图复制为独立目录中的 F90 图，其余图保持原样，像素脚本应报告 P2/P3 或 MAE 并退出 1。 |

## 定向结果及待批次验证

原始回执均放在 `tmp/docs-artifacts/task_c295a5ff/`。共享 Release 的源场景／Cook 全矩阵、缺件 Cook 退出 3 及平台启动沿原 QA 批次执行。

- 基线 Debug 封门定向回放的 Bake、Cook 和 Player 均退出 0。重烘后 363 个多边形、4 岛，Player F190 的 #11 在 `(-15,0,-4)`，为 `Unreachable / Stopped`，速度为零。基线 `baseline/n2-b.ron` SHA-256 为 `8034ef95e9f8f0c494664169d9488af5ed3624ef95b28ed506a792a37e6ad38a`。
- 基线 Debug N4-B2 Player 退出 0。F90 沿北侧 `Z=-3.6 m` 通过，F300 在 `(9.307756,0,-0.038614)` 停稳，距 `(9.400000,0,0)` 约 0.100000 m。实际折线长 `15.740833 m`，与 §4.2 的 `15.9684 m` 相差 `0.227567 m`。候选断言保留规格值并独立验证止挡。基线 `baseline/n4-b2.ron` SHA-256 为 `1618c81872b27f58a0ecd4d1133a3e927382cada3a29aec1cf59dfdffd6fef4c2`。
- 基线 Debug Editor Game／Player 源场景双分辨率检查退出 0，92 项像素断言通过，最大 RGB MAE 0.000056。将 1280×720 F0 替换为 F90 输入后，检查退出 1，报告 P2、P3 和 MAE 三处差异。基线原始图位于 `baseline/`，替换样本位于 `baseline/pixel-negative/`。
- `python scripts/check-arch.py`、`npm run check:asset-meta`、Rust 语法解析和 Git 暂存区差异检查均退出 0。资产检查覆盖 142 项，错误为 0。
- 候选 `cargo check --locked --offline -p me-player --message-format=short`、`cargo build --locked --offline -q -p me-player` 均退出 0。用上方 Player 命令去掉 `--nav-query-plan`，分别以 `baseline/cooked-n2-b` 和 `baseline/project-n4-b2` 为输入，离屏运行退出 0。`player-n2-b-smoke.ron` 导出七个指定帧的四元数，SHA-256 为 `8034ef95e9f8f0c494664169d9488af5ed3624ef95b28ed506a792a37e6ad38a`。`player-n4-b2-smoke.ron` 导出七帧及 F300，SHA-256 为 `1618c81872b27f58a0ecd4d1133a3e927382cada3a29aec1cf59dfdffd6fef4c2`。
- 候选 Player 用 `baseline/project` 重抓双分辨率 F0／F90／F150／F190。`python scripts/check-static-navmesh-3d-pixels.py "$stage/baseline" "$stage/player-pixels"` 退出 0，92 项像素断言通过，最大 RGB MAE `0.000056`。日志为 `player-pixels/check.log`，其 Editor 图为基线离屏图。
- 常规候选 `cargo build --locked --offline -q -p me-editor` 重现 `me-scene/src/navigation/bake.rs` 的 E0432，第二次退出 101。工作树源码已导出 `repair_navmesh`，候选 Player 检查与构建均通过。补充排队运行 `cargo check --locked --offline -p me-editor --message-format=short` 及 `cargo --config profile.dev.package.me-asset.debug=1 build --locked --offline -q -p me-editor`，沿用共享 `target/`。Editor N5 同会话恢复和双端对账需取得候选 Editor 回放结果。

## 同步 N4-B2 校准后复验

- 平台同步主干 `3bc2289` 后，Editor 生产回放采用 §4.2.3 的六个折点、`15.960768 m ± 0.0001 m`、`(+9.3,0,0)` 的 `1e-5 m` 位姿容差及 F300／F301 零速锁存。双端对账同步核对速度，Editor 零速帧要求 Player 也精确为零。上节的旧基线结果保留用于复现历史差异。
- 后台复用共享 Debug 工位测试，`debug/build/me-nav/2425091f1a80862f/out/workstations-2425091f1a80862f.exe --exact n1_and_n4_paths_match_archive_reload_bit_for_bit --nocapture` 退出 0，1 项通过。新烘焙、归档重载和随库归档实测均为 `15.960769 m`，F254 首次到达，锁存至 F360。`integrated/n4-workstations.log` 的 SHA-256 为 `0b18988f3226a3a989479ec2a0c3dd757f5106c85bdfd5b50c8ae54f9e60892c`。
