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

## MSCENE65 热修与 Editor Debug 返工复验

- 保留候选 `a0269a3`、N4-B2 `15.960769 m` 定向结果及上节 Player 回执。既有 `integrated/editor.log` 仅有排队提示。受管队列历史中的两次旧 Editor 构建已退出 101，对应作业 `4352-64806-3fcb95a4-1deb-41c2-9d68-fa6446aa8d45`、`84884-63739-d3a5c889-c583-4d56-ae45-1ce09511be2f`。
- 候选 `0f7e608` 执行 `cargo check --locked --offline -p me-editor --message-format=short`，退出 101。首次报错为 `crates/me-scene/src/format/legacy/v65.rs:14:1` 的 `archived_scene` 意外标记，随后报 6 条 E0425。该次未报告 E0432。日志 `rework/editor-check.log` 的 SHA-256 为 `60d8b5a0e0640de8ab9148f8179562548e62fdf657382acf18f58d2bf09a4f9e`。
- 本地候选合入 `task_f87395b2` 的 MSCENE65 热修 `b1391f2` 后，首轮 Debug 冒烟编译退出 101。已越过归档编译，未再出现 E0432。Editor 报导航抓帧参数 E0308 及渐变探针闭包 E0596。`crates/me-editor/src/headless_nav3d/views.rs` 统一使用固定步的 `u64` 帧号，`crates/me-editor/src/headless_frame_debugger/camera_stack_probe/image_gradient.rs` 将查询闭包声明为可变。日志 `rework/editor-cpu.log` 的 SHA-256 为 `c9fafd9ad3cc1d113c2ec7df435eb9988e47945e62ecc64b67c4fd3d521c13c9`。
- 修正后重跑 `cargo check --locked --offline -p me-editor --message-format=short`，退出 0。E0432、E0308、E0596 均未出现。日志 `rework/editor-check-hotfix.log` 的 SHA-256 为 `90d53721e9f62020dcd35eb604353d621eaf5cd287f64de201eb624bc0a6d421`。随后主干通过 `03bb2e6` 合入等价的 MSCENE65 修复和渐变探针修复，交付分支从该主干继承两项修复。
- 设置 `RUST_LOG=me_scene::navigation::registry=warn` 后执行 `cargo --config profile.dev.package.me-asset.debug=1 run --locked --offline -q -p me-editor --message-format=short -- --nographics --verify-static-navmesh-3d tmp/docs-artifacts/task_c295a5ff/rework/editor-cpu --nav-cpu-only`，退出 0。N2-B 的封门代理 #11 在 F190 仍为 `Unreachable / Stopped`，位姿 `(-15,0,-4)`、速度精确为零。N4-B2 的 #11 在 F300 到达 `(9.3, 1.4901161e-8, 0)`，速度精确为零，F301 锁存断言通过。N1、N2-B、N4-B2 的 Editor RON 都包含 F0／30／60／90／150／183／190 位姿和四元数，N4-B2 另含 F300。
- N5 在 F90 热删后于 F91 停在 `(-0.2510785, 1.4901161e-8, -3.6)`，与 F90 坐标相同，速度为 `(0,0,0)`，状态为 `Stopped / NavMeshUnavailable`。点击 Bake 后，绑定 GUID `5db822d2-4d13-448e-9b0c-c92d58a0071f`、路径及 `.meta` 字节保持恒等，同一 Play 会话转为 `Ready`，F93 恢复 `Moving / Complete` 并推进到 `(-0.24774516, 1.4901161e-8, -3.6)`。实际 WARN 按场景统计为启动缺件 `MissingAsset` 1 条、F90 热删 `MissingAsset` 1 条、校验和损坏 `CorruptNavMesh` 1 条、异版 `UnsupportedVersion` 1 条。其余三个故障场景均从 F1 急停恢复至 F3 移动。
- `rework/editor-cpu-retry.log` SHA-256 `892cce2cd045502a0c5d25809522f2f20c079282286df24e2d7b326528e20d70`，`rework/editor-cpu/editor-n5.ron` SHA-256 `db1988bb53cefe2830d7dfcf0e0d66a2ea5e498c85205ef88d3b3b32edda7235`。合并 `rewrite/v2@70fbfe1` 后，`python scripts/check-arch.py`、`npm run check:asset-meta` 和 `git diff --cached --check` 均退出 0，资产配对检查覆盖 151 项、0 错误。完整七帧源／Cook 对账及 P2–P5 双分辨率像素矩阵交 `task_58e54ca2` 用同一冻结 Release 验证。
- 已推送集成候选 `52d1082978a9a7b2191e0360ee1c95dc84a565af` 在 `rewrite/v2@70fbfe1` 上的合入预检退出 0。该候选执行 `cargo check --locked --offline -p me-editor --message-format=short` 退出 0，E0432、E0308、E0596 均未出现。`rework/editor-check-main.log` SHA-256 `566d52e16e2d8999510387bf1191486e32c63b3b2b31d91b590eb937704d1b39`。
