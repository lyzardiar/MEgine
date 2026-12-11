# subtask_7f04c2bc · AE2-04 归档、Prefab 与生产 Cook

依据 [归档及生产启动规格 §3、AE2-04](../designs/area-effector-2d.md) 和 [AE2-U07 保存与重开](../designs/area-effector-2d-ue.md)。

- `crates/me-scene/src/format/area_force_archive_tests.rs` 验证旧 RON 和 MSCENE49 的缺省组件、稳定 ID 和固定步一致性。Prefab 用生产实例化和作者事务生成关闭覆盖，重开 RON 与 BIN 并核对配置和覆盖键。
- `crates/me-scene/tests/fixtures/area-force-mvp-v49.mscene.bin` 固定历史归档的字节。用旧 RON 和既有 v49 测试写入器恢复的 27,504 字节，与历史生产 Cook 的 SHA-256 `1cb682a99385a5fc9241a83b678b05b8ded31d1fd584d00f4f96b5ef002324fe` 一致。 [历史生产 Cook 回执](task_ad1bc98c.md)
- `crates/me-cli/tests/area_force_cook.rs` 执行正常 `me-cli build`。验证打包目录、场景清单、BIN 读回、作者与 BIN 的固定步真值，以及作者场景、Prefab 和侧车的 SHA-256。新档在 `90° / 60 N / 1 << 2` 下分别验证启用、关闭和省略。另覆盖关闭继承、关闭覆盖、变体关闭与实例重新启用，并核对 MSCENE49 在包内的字节和解码结果。
- Editor 打开场景以 `reconcile_scene_prefabs` 的 `has_effective_change` 判定 Prefab 更新是否置脏。测试核对正常保存的场景无有效改动。变体另用过期的实例快照证明 Cook 读取来源并应用关闭值，再核对对账幂等及文件指纹。实际 Editor `scene_dirty` 和无编辑 Play／Stop 由集成候选复跑。

## 定向检查

```powershell
cargo test -q --locked --offline -p me-scene --lib area_force_archive_tests -- --nocapture
cargo test -q --locked --offline -p me-cli --test area_force_cook -- --nocapture
git diff --cached --check
```

- me-scene 退出 `0`，4 项通过，0 项失败。历史 RON 与 MSCENE49 按 5 个稳定刚体 ID 对照 F0–F60 的位姿、线速度、角速度、睡眠与事件，区域贡献均为 0。作者 Prefab 测试通过，既有 AF 固定步夹具通过。
- me-cli 退出 `0`，1 项通过，0 项失败。生产 Cook 读回 9 个场景，7 组作者／BIN 轨迹的 F0–F6 通过，25 个输入文件的 SHA-256 在重开和打包前后相同。MSCENE49 在包内逐字节一致。
- 暂存差异检查和两段 PowerShell 命令的语法检查均退出 `0`。复跑夹具保存在主工作区 `tmp/docs-artifacts/subtask_7f04c2bc/cook-input/`，25 个输入文件的复制指纹一致。

## 集成候选复现

从工作树根目录运行。`$candidate` 指同批冻结且包含 `me-cli.exe`、`me-player.exe` 和 `me-editor.exe` 的目录。每轮使用新输出目录。`ME_AE2_COOK_INPUT` 将测试生成的作者项目保留到指定路径。验证运行使用后台无头模式。

```powershell
$out = Join-Path (Resolve-Path .).Path "tmp/docs-artifacts/subtask_7f04c2bc/qa-$([guid]::NewGuid())"
New-Item -ItemType Directory -Path $out -Force | Out-Null
$env:ME_AE2_COOK_INPUT = Join-Path $out 'cook-input'
try {
    cargo test -q --locked --offline -p me-cli --test area_force_cook -- --nocapture
    if ($LASTEXITCODE) { throw "AE2 Cook input: $LASTEXITCODE" }
} finally {
    Remove-Item Env:ME_AE2_COOK_INPUT
}
$package = Join-Path $out 'cooked'
crew-build -- "$candidate/me-cli.exe" build "$out/cook-input" --target windows --out $package
if ($LASTEXITCODE) { throw "Candidate Cook: $LASTEXITCODE" }
$player = Join-Path $package 'me-player.exe'
foreach ($name in 'Enabled', 'Disabled', 'Absent', 'PrefabInherited', 'PrefabOverride', 'PrefabReenabled', 'PrefabVariant', 'LegacyRon', 'LegacyV49') {
    $relative = "assets/scenes/$name.mscene.bin"
    $selection = if ($name -eq 'Enabled') { @() } else { @('--scene', $relative) }
    $receipt = Join-Path $out "$name-startup.ron"
    & $player --nographics --project $package @selection --frames 6 --out "$out/$name" --hub-result $receipt
    if ($LASTEXITCODE) { throw "$name Player: $LASTEXITCODE" }
    $report = (Get-Content -LiteralPath $receipt -Raw).Replace('\', '/')
    if ($report -notmatch 'status:\s*Ready' -or $report -notmatch ('scene:\s*"' + [regex]::Escape($relative) + '"')) {
        throw "$name must resolve the packaged BIN"
    }
}
```

`Enabled` 依赖生产包默认启动条目。其余用例指定生产 BIN。启动回执核对正常 Player 启动和场景路径。定向测试中的固定步样本来自读回后的生产 BIN 和作者 RON。集成批次还需用候选 Player 对账加载后的配置和逐步真值，及用候选 Editor 核对实际脏标记、无编辑 Play／Stop 和 AE2-U07 显示状态。既有 `--verify-physics-2d-area-force` 可复跑作者回放和旧 RON 的实际脏标记。历史 Player 固定步对照沿用 [AF-04 旧归档回执](task_bf15c973.md)。
