# task_65def7de Canvas 读屏 SR-06 Editor 外壳取证

按 [Canvas 读屏 §4 SR-06](../designs/canvas-screen-reader.md) 扩展 `crates/me-editor/src/headless_screen_reader.rs`。`SceneClick` 用当前 Scene 布局坐标调用生产鼠标移动、按下和释放。快捷键通过生产 `route_key`，包括 Ctrl+1／2 和 Ctrl+S。保存探针记录实际场景路径、磁盘内容 BLAKE3、dirty 状态和选中 ID。隔离夹具在 Edit Mode 用 F2、文本和 Enter 生成一次可重开的改名，以验证实际写盘。

沿用外壳复核的 Editor 离屏范围。历史 `task_74e058ca/release-72995a9/reports/inputs/shell.ron` 及 `acceptance.json` 的 `shell` 回执记录 Game 放弃捕获、撤下和 Ctrl+1，旧命令退出 `0`，报告 SHA-256 `69d8ccd6a749298311b98fa96ead5b0f75d6aa25ea88afd62606b78225253867`。

`crates/me-editor/src/headless_screen_reader/shell.ron` 是共享回放输入。`tests.rs` 复制场景和原侧车，给稳定 ID 1 增补可点选网格并将相机改为透视，起始无选择。探针验证从 Game 回到 Scene 后拾取到 ID 1，失焦期间新请求无法命中，重获 Game 捕获后旧请求 `stale`，另一个已排队请求在 Scene 返回 `blocked`。各帧 Game 实际回调为空。Stop 后再次鼠标选中并保存，重读场景检查改名，核对原有侧车字节。

## 本次快速检查

```powershell
cargo check --locked --offline -p me-editor --message-format=short
cargo test --locked --offline -q -p me-editor -- headless_screen_reader::tests::sr06_scene_selection_and_ctrl_save --exact --nocapture
```

隔离夹具和原始 `Shell.json` 输出到当前工作树的 `tmp/docs-artifacts/testing-batches/canvas-screen-reader/task_65def7de/<运行ID>/`。

两个 Rust 文件分别经 `rustfmt --edition 2024 --config skip_children=true --emit stdout <文件>` 解析，退出均为 `0`。`git diff --check` 退出 `0`。

首次单包 `cargo check` 退出 `1`，在 `crates/me-scene/src/tilemap_physics/assets.rs` 报五项 `E0599`，涉及 RuleTile 变体接口。定向 `cargo test` 随后编译了这些依赖并进入实际回放，首次退出 `1`，Scene 中心点命中 Canvas 容器 ID 13。语义回执已包含 `unknown_target`、`stale`、`blocked`，Ctrl+S 已写盘。将隔离相机网格和点击点移到控件右侧后重跑同一测试。首轮报告保存在主工作区证据目录 `tmp/docs-artifacts/testing-batches/canvas-screen-reader/task_65def7de/first-fixture-shell.json`，SHA-256 `6da78c88fa2f3158fbf4ffd9732cad33b2a7f7dfa6c7db3cc12b64b03ac9c08a`。

校准后定向 `cargo test` 退出 `0`，1 通过、0 失败，7 帧，2.28 秒。Scene 两次点击均为 `null → 1`，位置约 `(733.18, 288)`。Game 实际回调总计 `0`，请求依次回报 `unknown_target`、`stale`、`blocked`。Ctrl+S 后 dirty 从 `true` 变为 `false`，BLAKE3 从 `2823d652e945cb56ff993454625e2635926e94085c15be83b21c300da1922619` 变为 `7d11e79fb0fb3a8efd6e1a47265882ba8508679b92354937400e630493057e9c`，重读确认 ID 1 改名及侧车字节一致。已将 `Shell.json`、保存后的场景和侧车归档到主工作区同一任务证据目录。`Shell.json` SHA-256 `615ce195ae98bc7c18539f21022f7d5df8da1fb9a6e683633d02f33eae3c51be`。

## 现有 QA 单固定 Release Editor 复验

从包含探针的集成提交冻结 Release Editor。`$editor` 指冻结二进制的绝对路径，以下命令在仓库根运行，每次复制一份全新的夹具。

```powershell
$source = 'assets/canvas-screen-reader/scenes/Main.mscene.ron'
$run = Join-Path (Get-Location).Path ('tmp/docs-artifacts/testing-batches/canvas-screen-reader/task_65def7de/release-' + [guid]::NewGuid().ToString('N'))
$scene = Join-Path $run 'assets/scenes/Shell.mscene.ron'
New-Item -ItemType Directory (Split-Path $scene) -Force | Out-Null
$body = (Get-Content -Raw -LiteralPath $source).Replace('translation: (0.0, 0.0, 10.0)', 'translation: (1.86, 0.7, -0.67)').Replace('projection: Orthographic', 'projection: Perspective')
$mesh = 'mesh: Some((mesh_id: 0, base_color: (1.0, 1.0, 1.0, 1.0), metallic: 0.0, roughness: 0.6, emissive: (0.0, 0.0, 0.0), shading_model: 0, cast_shadows: 0)),'
$body.Replace('camera: Some(', "$mesh camera: Some(") | Set-Content -LiteralPath $scene -Encoding utf8NoBOM -NoNewline
Copy-Item -LiteralPath "$source.meta" -Destination "$scene.meta"
'(name: "SR-06 shell", engine_version: "2.0.0-alpha.0", startup_scene: "assets/scenes/Shell.mscene.ron")' | Set-Content -LiteralPath "$run/meproject.ron" -Encoding utf8NoBOM
& $editor --nographics --project $run --width 640 --height 360 --canvas-screen-reader-evidence --canvas-screen-reader-script crates/me-editor/src/headless_screen_reader/shell.ron --canvas-screen-reader-report "$run/Shell.json"
$LASTEXITCODE
```

核对 `frames[2]` 的 Scene 点击为 `null → 1`、Game 撤下、`unknown_target`，`frames[3]` 恢复捕获且旧请求 `stale`，`frames[5]` 的排队请求 `blocked`。`frames[6]` 的 Ctrl+S 保留选中 ID 1、dirty `true → false`，落盘哈希改变且重开读到 `Main Camera SR-06`，侧车字节一致。所有帧的 `evidence.callbacks` 为空。留存命令、退出码、候选指纹和 JSON 回执。
