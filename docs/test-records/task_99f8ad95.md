# task_99f8ad95 · RuleTile 活跃槽首屏与 Palette 整窗

## 变更范围

- `crates/me-editor/src/rule_tile_variant/ui.rs` 按 [预览规格 §1～3](../designs/tilemap-rule-tile-variant-ue.md) 把窄栏槽预览定位到 Inspector 正文顶部。首段显示基础、规则 ID、基础／覆盖／最终缩略图与来源，完整路径和 SpriteKey 可在下方继续查阅。
- `crates/me-editor/src/headless_canvas/rule_tile_variant/{author,input,observations}.rs` 复用真实输入回放。RV-03 在 `palette-ready-editor.png` 同帧核对 Palette 选中的 V2 GUID、V2 和未选中 V 的行填充像素，以及 V2 红色默认切片。保留 V 的 `scene-pick-editor.png` 和格诊断。
- RV-06 在 `880×640`／`200 px` 下点击活跃、休眠的 ID 10 `Preview Slot`。三张活跃缩略图须是预期 SpriteKey 的视口且颜色采样正确。休眠态显示完整原因文本与空最终值，覆盖缩略图仍须通过同帧核验。整窗 BLAKE3 和发布代次与回放检查点一并记录。
- `crates/me-editor/src/compositor.rs` 与 `crates/me-gpu/src/viewport_blit.rs` 复用同切片纹理，为同帧重复绘制分配可跨帧复用的独立目标矩形缓冲。

## Debug 执行记录

本节证据路径相对于共享仓根 `G:/work/github/MEgine`。

- 首轮 `cargo check -p me-editor --message-format=short` 退出 `0`。下方 Debug 作者回放退出 `101`，RV-02、RV-03、RV-04、RV-05 通过，RV-06 失败。活跃覆盖缩略图在 `[703,265]` 读到 `[25,25,25,255]`，切片 6 的青色仅画在最终缩略图上。原帧、命令日志和回执保存在 `tmp/docs-artifacts/tilemap-rule-tile-variant/task_99f8ad95/debug-20261203-145919/`。首轮回执 BLAKE3 为 `b47d46d8e664c03d252cfd3cd7f0d7824747371171e54bb6d2d11d0b8285f3ce`。
- 修复后 `cargo check -p me-editor --message-format=short` 退出 `0`，报告已有的 `polygon_vertices.rs` 未读字段警告。Debug 作者回放退出 `0`，1 个定向测试通过，RV-02～RV-06 共 5 通过、0 失败。独立 PNG 对账退出 `0`，逐点重读 4 张整窗原帧和 7 个采样点，并核对帧指纹和发布代次。
- 复跑目录为 `tmp/docs-artifacts/tilemap-rule-tile-variant/task_99f8ad95/debug-final-20261203-153547/`。目录内 `command.log`、`exit-code.txt` 和 `source-input-sha256.json` 保存命令输出、回放退出码和改动源码指纹。回执 `editor-authoring.json` 的 BLAKE3 为 `0dac418a2f6691f020c6342bcf1eb84175978d69a64f0b2d5c0d39973ea8ea4d`，Debug 测试二进制的 BLAKE3 为 `3d8f6e433c6735d0615a62e1ba465b7309f2905c42ca2d49e7294b063ba23f83`。夹具 `assets/tilemap-rule-tile-variant` 的输入指纹见回执 `inputs`。独立对账 `same-frame-audit.json` 保存逐帧 BLAKE3 和采样结论。

原帧位于复跑目录下的 `editor-authoring-54080-1796283552551399400/`。

| 原帧相对路径 | 同帧实测 |
| --- | --- |
| `RV-03/palette-ready-editor.png` | `tile_palette.chosen` 解析为 V2 `7c5bf947-d556-598b-b10f-4a9bb231429b`。V2 选中填充 `[671,237]` 为 RGBA `[124,44,64,255]`，V 未选中填充 `[671,215]` 为 `[37,37,37,255]`。默认切片 7 在 `[536,228]` 为红色。 |
| `RV-03/scene-pick-editor.png` | Scene 拾取 `(0,0)` 后读到 V `fee4d6fa-79f7-53b9-aa7d-a39be9fda307`，格诊断命中规则 ID 10。 |
| `RV-06/cyan-applied-editor.png` | 点击 ID 10 的 `Preview Slot` 后，在 `880×640` 整窗的 `200 px` Inspector 首屏核对 ID、来源与采样行。基础切片 2 在 `[703,192]` 为蓝；覆盖和最终均为切片 6，分别在 `[703,265]`、`[703,316]` 为青。 |
| `RV-06/reopened-dormant-preview-editor.png` | 重开后点击 ID 10 的 `Preview Slot`，首屏原因行完整显示 `Dormant · Rule missing`，最终值为 `—` 且无最终图节点，覆盖切片 6 在 `[703,236]` 仍为青。 |

待批次验证为冻结 Release 候选的同帧复验。Debug 回放覆盖重复缩略图绘制；共用 blit 路径的其他面板由批次按影响范围抽查。

## 定向复跑

```powershell
cargo check -p me-editor --message-format=short
$proof = "G:/work/github/MEgine/tmp/docs-artifacts/tilemap-rule-tile-variant/task_99f8ad95"
$env:ME_RULE_TILE_VARIANT_TEST_OUTPUT = [IO.Path]::GetFullPath("$proof/debug-rerun")
cargo test --locked --offline -q -p me-editor --config 'profile.dev.package.me-asset.debug=1' --config 'profile.dev.package.me-render.debug=1' -- headless_canvas::rule_tile_variant::author_input_replays --exact --ignored --nocapture
Remove-Item Env:ME_RULE_TILE_VARIANT_TEST_OUTPUT
python "$proof/audit-same-frame.py" "$proof/debug-rerun/editor-authoring.json"
& $editor --nographics --verify-rule-tile-variant "$proof/frozen-rerun" --rule-tile-variant-project assets/tilemap-rule-tile-variant
```

最后一条使用包含本任务提交的冻结 Editor。正式 Release 由 `task_5606dd50` 统一执行，按冻结候选清单、`editor-authoring.json` 和原始 PNG 核对同帧证据。
