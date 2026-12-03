# subtask_3f353055 · Rigidbody2D Editor／Player 无头入口

规格采用 [固定步显示插值 §4–5](../designs/rigidbody-2d-interpolation.md#5-候选和证据)。本单交付双端启动适配和会话回放。共享时序、物理断言、夹具和 Inspector 回放随同批次子单合入。

## 变更路径

- `crates/me-editor/src/main.rs`、`compositor.rs`、`headless_rigidbody_2d_interpolation.rs`、`headless_rigidbody_2d_interpolation/session.rs` 接入后台命令、Game 渲染输入、RI-07 真实 Play／Pause／Step／Stop 和 RI-08 `author::run`。
- `crates/me-player/src/args.rs`、`main.rs`、`canvas.rs`、`headless_capture.rs`、`presentation.rs`、`rigidbody_2d_interpolation_report.rs` 接入 Cook 工程启动、生产离屏会话、实际渲染输入和 RI-07 重载验证。

## 冻结候选复跑

QA 在同一集成提交冻结 `me-editor.exe`、`me-player.exe` 和 `me-cli.exe`。从匹配源码仓库根目录执行。`$candidate` 指向这三个二进制所在目录。每轮使用新的证据目录。Windows `build` 阶段会 Cook 夹具、生成 `.mscene.bin` 并更新输出清单中的启动场景。

```powershell
$candidate = Join-Path $env:AGENTCREW_SHARED_CARGO_TARGET_DIR 'release'
$stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
$out = "tmp/docs-artifacts/rigidbody-2d-interpolation/$stamp"
$source = Join-Path $out 'source'
$cooked = Join-Path $out 'cooked'
$editor = Join-Path $candidate 'me-editor.exe'
$player = Join-Path $candidate 'me-player.exe'
$cli = Join-Path $candidate 'me-cli.exe'
New-Item -ItemType Directory -Path $out -ErrorAction Stop | Out-Null
Copy-Item -LiteralPath 'assets/rigidbody-2d-interpolation' -Destination $source -Recurse -ErrorAction Stop
git rev-parse HEAD | Set-Content (Join-Path $out 'commit.txt')
Get-FileHash -Algorithm SHA256 -LiteralPath $editor,$player,$cli |
    Export-Csv -NoTypeInformation (Join-Path $out 'binaries-sha256.csv')
Get-ChildItem -LiteralPath $source -Recurse -File | Get-FileHash -Algorithm SHA256 |
    Export-Csv -NoTypeInformation (Join-Path $out 'source-sha256.csv')
crew-build -- $cli build $source --target windows --out $cooked *> (Join-Path $out 'cook.log')
$cookExit = $LASTEXITCODE
@{ cook = $cookExit } | ConvertTo-Json | Set-Content (Join-Path $out 'exit-codes.json')
if ($cookExit -ne 0) { throw "Cook exited $cookExit" }
Get-ChildItem -LiteralPath $cooked -Recurse -File | Get-FileHash -Algorithm SHA256 |
    Export-Csv -NoTypeInformation (Join-Path $out 'cooked-sha256.csv')
& $editor --nographics --project $source --verify-rigidbody-2d-interpolation (Join-Path $out 'editor') *> (Join-Path $out 'editor.log')
$editorExit = $LASTEXITCODE
& $player --nographics --project $cooked --rigidbody-2d-interpolation-report (Join-Path $out 'player') *> (Join-Path $out 'player.log')
$playerExit = $LASTEXITCODE
@{ cook = $cookExit; editor = $editorExit; player = $playerExit } | ConvertTo-Json |
    Set-Content (Join-Path $out 'exit-codes.json')
if ($editorExit -ne 0 -or $playerExit -ne 0) { throw "Editor=$editorExit Player=$playerExit" }
```

Editor 省略 `--project` 时将仓库内夹具复制到输出下的 `project/`，可直接用于同一 Cook 命令。Player 从 Cook 输出的清单选择二进制启动场景。两个输出目录各有 `trace.json`，使用稳定 ID 对齐显示帧和固定步，区分实际 Draw、Rapier、射线、相机和事件。`editor-ri07.json`、`player-ri07.json` 记录会话边界，`ri-08-authoring.json` 记录 Inspector 回放。`*-game-*-1.5H.png` 和 `editor-game-ri07-step.png` 使用当前帧的离屏渲染输入。

## 验证记录

- `git diff --check`、10 个改动 Rust 文件的 `rustfmt --edition 2024 --config skip_children=true --emit stdout` 语法解析、上方 PowerShell 脚本语法解析均退出 `0`。
- `cargo check -p me-player --message-format=short` 已进入受管队列，本分支仍缺共享 `ProbeHost`、运行时显示组件与归档接口，因此在编译前取消本任务票据。命令退出 `1`，无编译诊断。Editor `author.rs` 同属待合入输入。
- 合入上述子单后复跑 `cargo check -p me-editor --message-format=short`、`cargo check -p me-player --message-format=short`、`cargo test -q -p me-player rigidbody_2d_interpolation_report_requires_cooked_project_and_headless_schedule`。冻结候选 Cook、RI-01–08 双端运行、抓帧及既有物理／相机跨包回归纳入 QA 批次，原始结果保存于上文证据目录。
