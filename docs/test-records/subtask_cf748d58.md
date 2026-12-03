# 旧 RuleTile 切片创建回放

变更路径为 `crates/me-editor/src/headless_canvas/rule_tile/ui.rs`。旧回放通过 Sprite Editor 选中 3 号切片，用原生滚轮路由将创建按钮滚进切片属性区，再用既有命中断言和鼠标按下／松开路由点击。提交创建后读取 `QA Slice.ruletile.ron`，检查默认 Sprite GUID、切片 ID 3 和 RuleTile sidecar。

对照 `docs/designs/tilemap-rule-tile-variant.md` §5 RV-07 及 `task_00181310/release-4e0b94b/old-rule-tile.log`。上游旧回放退出 `101`，按钮中心 `[147, 538]` 命中 `game_view`。上游日志 SHA-256 为 `d57b5ed51e84e49284848bfac6edc7779063e4a8fd6afd88c9391003a0dbdec5`。

## 复跑命令

在本任务源码工作树运行。`CARGO_TARGET_DIR` 沿用受管环境指向主工作区共享 `target/`，每次使用新输出目录。

```powershell
$proof = Join-Path (Split-Path $env:CARGO_TARGET_DIR) ('tmp/docs-artifacts/subtask_cf748d58/' + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Force -Path $proof | Out-Null
cargo run --locked --offline --message-format=short -p me-editor -- --nographics --verify-rule-tile "$proof/editor" *> "$proof/old-rule-tile.log"
$result = $LASTEXITCODE
Set-Content -LiteralPath "$proof/exit-code.txt" -Value $result
Get-Content -LiteralPath "$proof/old-rule-tile.log" -Tail 23
exit $result
```

## 本次结果

- `cargo run --locked --offline --message-format=short -p me-editor -- --nographics --verify-rule-tile <输出目录>` 退出 `0`。使用 AMD Radeon RX 6800 XT／Vulkan 完成完整旧版回放，末尾通过三个窗口尺寸下的 RT-01／11 命中与窄面板检查。
- RT-02 中 `SpriteSliceCreateRuleTileBtn` 中心由 `[147, 538]` 移至 `[147, 427]`，命中断言通过。实读生成资产的默认 Sprite GUID 为 `9aae0d6f-0d13-487d-9f74-0d99c4370101`，切片 ID 为 `3`，关联 `.meta` 存在。菜单、项目上下文菜单、切片三个入口以及重复名／缺源拒绝均通过。
- 本次 `editor/source.png` 和 `task_00181310/release-4e0b94b/old-rule-tile/source.png` 的 SHA-256 相同，均为 `337db76110f2e6e7a9a14f9b49f924ecad3ac28ddb38784ae32bbe75eec6e5fe`。
- `git diff --check` 退出 `0`。

主工作区产物目录为 `tmp/docs-artifacts/subtask_cf748d58/3e1fb860c70d4dec95c655a29097f60e/`。`exit-code.txt` 记录退出码，`old-rule-tile.log` 的 SHA-256 为 `3088b639892f6b1da5d2c0a36b49c65ecc3fb4964774525ff3f1d2faf77b2e4c`。生成资产及 sidecar 位于 `editor/edit/project/assets/tilemap-rule-tile/Textures/QA Slice.ruletile.ron` 及其 `.meta`。

## 待批次验证

Release Editor／Player／CLI 的同候选 RV-07 验收由 QA 批次复跑。本任务验证范围为单包 Debug Editor 的旧 RuleTile 无头回放。
