# subtask_ed472001 胶囊扫掠固定源与 Cook 夹具

## 变更

- `assets/physics-2d-capsule-cast/meproject.ron` 以 `assets/scenes/Main.mscene.ron` 启动 Canvas2D 工程。
- `assets/physics-2d-capsule-cast/assets/scenes/Main.mscene.ron` 使用现有 Debug Player 可读取的 schema 65，定义 22 个固定身份和两组反转作者排列的等距目标。场景和脚本各带独立 `.meta`，场景的 `stable_id=1`／`slot_id=1` 按脚本 GUID 和路径挂载。
- `assets/physics-2d-capsule-cast/assets/scripts/CapsuleCastChecks.js` 在 `onAwake` 采样 F0，在 `onFixedUpdate` 计步并由随后的 `onUpdate` 采样已同步的固定步 1～3。每个边界按序输出 CC-01～08。CC-08 按每步前移 1 世界单位计算解析真值，距离依次为 3.5、4.5、5.5、6.5。

## 本单静态检查

- `Get-Content assets/physics-2d-capsule-cast/assets/scripts/CapsuleCastChecks.js -Raw | node --input-type=module --check` 退出 0。
- `npm run check:asset-meta` 退出 0，152 项、零缺失、零错误。该命令覆盖本夹具的脚本侧车，场景侧车另用下列暂存区检查核对。暂存差异检查 `git diff --cached --check` 退出 0。
- `node tmp/docs-artifacts/subtask_ed472001/verify-static.mjs` 退出 0。模拟两种脚本入口和三次固定步，检查 32 条日志的键、顺序、成功与诊断分支、采样去重，以及 CC-08 的预期序列。模拟仅覆盖回调和回执契约。日志在同目录 `static.log`，SHA-256 为 `c81d90bb908a9832e7511210c28421afe4f91c0cd9b35fed25e7d1f145a7fc83`。

暂存身份、脚本引用和两个侧车的复跑命令如下。提交后也可从当前分支的 Git 索引读取。

```powershell
$fixture = 'assets/physics-2d-capsule-cast'
$scene = 'assets/scenes/Main.mscene.ron'
$script = 'assets/scripts/CapsuleCastChecks.js'
$sceneText = git show ":$fixture/$scene" | Out-String
$ids = [regex]::Matches($sceneText, 'stable_id: (\d+)').Groups |
    Where-Object Name -eq '1' | ForEach-Object Value
if ($ids.Count -ne 22 -or ($ids | Sort-Object -Unique).Count -ne 22) { throw 'Invalid stable identities' }
$guids = @{}
foreach ($asset in @($scene, $script)) {
    git cat-file -e ":$fixture/$asset"
    if ($LASTEXITCODE -ne 0) { throw "Missing asset $asset" }
    $meta = git show ":$fixture/$asset.meta" | Out-String
    $kind = if ($asset -eq $scene) { 'Scene' } else { 'Script' }
    $guid = [regex]::Match($meta, 'guid: \(\(([\d, ]+)\)\)').Groups[1].Value
    if ($meta -notmatch 'schema_version: 2,' -or $meta -notmatch "importer: $kind," -or
        ($guid -split ', ').Count -ne 16 -or ($guid -split ', ' | Where-Object { [int]$_ -gt 255 })) {
        throw "Invalid sidecar for $asset"
    }
    $guids[$asset] = $guid
}
if ($guids[$scene] -eq $guids[$script] -or $sceneText -notmatch
    ('stable_id: 1,.*\r?\n.*\r?\n.*\r?\n.*slot_id: 1, enabled: true, script_guid: Some\(\(\(' +
        [regex]::Escape($guids[$script]) + '\)\)\), script_path: "' + [regex]::Escape($script) + '"')) {
    throw 'Invalid script attachment'
}
'Scene and Script sidecar pairs and 22 stable identities verified'
```

## Player 源工程启动快检

- 首轮 schema 67 被已有 Debug Player 以退出码 1 拒绝。改用 schema 65 后，场景加载和三次固定步的进程退出码为 0。32 条引擎日志按 F0、fixed 1～3 和每组 CC-01～08 排列。32 条均报 `TypeError: not a function`，原因是该二进制尚无生产 CapsuleCast2D 查询桥。日志为 `tmp/docs-artifacts/subtask_ed472001/source-smoke.log`，SHA-256 为 `c5613676f759d7b211eb3d10bea98e66efcfec1a280f3c64a669333f2a0406b7`。
- 复跑命令为 `& (Join-Path $env:CARGO_TARGET_DIR 'debug/me-player.exe') --project tmp/docs-artifacts/subtask_ed472001/source --scene assets/scenes/Main.mscene.ron --nographics --headless-audio-capture tmp/docs-artifacts/subtask_ed472001/source-smoke.wav --frames 3`。此入口以固定步无图形启动脚本，进程退出码仅表明启动和步进成功。

## Cook 归档与启动快检

- 先把源夹具目录复制为 `tmp/docs-artifacts/subtask_ed472001/source`，然后执行 `crew-build -- (Join-Path $env:CARGO_TARGET_DIR 'debug/me-cli.exe') build tmp/docs-artifacts/subtask_ed472001/source --out tmp/docs-artifacts/subtask_ed472001/package`。首轮 schema 67 退出 3，报 `SceneCorruptOrUnsupported`。改为 schema 65 后复跑退出 0。首轮及复跑日志分别为同目录 `package.log`、`package-v65.log`。
- Cook 包启动路径为 `assets/scenes/Main.mscene.bin`，归档头为 `MSCENE65`，SHA-256 为 `5cf7f00c72e095709fc725d885e9181315a1108079184b8c39415663adb899fc`。包内脚本和两个侧车的 SHA-256 与源文件逐一相同。
- 移除生成包里的作者 RON 后，以源工程快检同样的无图形入口复跑，将 `--project` 改为 `tmp/docs-artifacts/subtask_ed472001/package`，省略 `--scene` 以走包内启动路径，输出到 `tmp/docs-artifacts/subtask_ed472001/package-smoke.wav`。进程退出 0，32 条分阶段诊断与源工程逐条一致，均为缺少生产查询桥的 `TypeError`。检查脚本及结果为同目录 `verify-package.ps1`、`package-verify.log`，结果 SHA-256 为 `d081461ff6a32802074c6222970fbe46cb381011cfccb10802bcde874fea37d8`。

## 待批次验收

- 接入生产 CapsuleCast2D 查询桥后，从冻结候选分别验证 Editor 源工程和仅可访问 Cook 包的 Player。每端核对 F0 与固定步 1～3，共 32 条日志，再按规格对账稳定身份及浮点字段。
- CC-07 的精确同层级实体位序、真实反序注册和同实体双盒子块由物理定向测试覆盖。作者场景的单个 `Collider2D` 只序列化一个形状。CC-05 的既有圆形查询对照由物理定向测试覆盖，脚本夹具使用独立的圆形真值。
