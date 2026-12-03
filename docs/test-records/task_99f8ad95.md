# task_99f8ad95 · RuleTile 活跃槽首屏与 Palette 整窗

## 变更范围

- `crates/me-editor/src/rule_tile_variant/ui.rs` 按 [预览规格 §1～3](../designs/tilemap-rule-tile-variant-ue.md) 把窄栏槽预览定位到 Inspector 正文顶部。首段显示基础、规则 ID、基础／覆盖／最终缩略图与来源，完整路径和 SpriteKey 可在下方继续查阅。
- `crates/me-editor/src/headless_canvas/rule_tile_variant/{author,input,observations}.rs` 复用真实输入回放。RV-03 整窗取证将 V2 的选中 GUID、默认切片、图标坐标和原像素绑定到 `palette-ready-editor.png`，保留 V 的 `scene-pick-editor.png`。RV-06 分别点击活跃和休眠的 ID 10 预览，核对 200 px 可视区和最终取图。

## 定向复跑

```powershell
cargo check -p me-editor --message-format=short
$proof = "tmp/docs-artifacts/tilemap-rule-tile-variant/task_99f8ad95"
$env:ME_RULE_TILE_VARIANT_TEST_OUTPUT = [IO.Path]::GetFullPath("$proof/debug-rerun")
cargo test --locked --offline -q -p me-editor --config 'profile.dev.package.me-asset.debug=1' --config 'profile.dev.package.me-render.debug=1' -- headless_canvas::rule_tile_variant::author_input_replays --exact --ignored --nocapture
Remove-Item Env:ME_RULE_TILE_VARIANT_TEST_OUTPUT
& $editor --nographics --verify-rule-tile-variant "$proof/frozen-rerun" --rule-tile-variant-project assets/tilemap-rule-tile-variant
```

最后一条使用包含本任务提交的冻结 Editor。正式视觉复核以候选清单、`editor-authoring.json` 和原始 PNG 为准，RV-05 断链及双端回归沿候选批次执行。
