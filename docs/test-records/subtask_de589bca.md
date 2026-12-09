# subtask_de589bca · RawImage RI-UE-01～03 离屏回放

## 范围

按 `docs/designs/canvas-raw-image-round3-ue.md` §3 补齐 `a313907:docs/test-records/task_2ac3f212.md` 的交互与画面证据。复用 `docs/test-records/subtask_20fd8746.md` 的 RI-07 事务入口和 `scripts/replay-canvas-raw-image.py` 的源项目夹具。使用共享 `target/` 的单包 Debug Editor，所有回放均无头执行。

- `crates/me-editor/src/headless_canvas/raw_image.rs` 增加可选 `--ue`，保留原回放、`--layout-only` 与 `authoring.json` 字段。
- `crates/me-editor/src/headless_canvas/raw_image/inspector.rs` 记录 Tab、焦点、滚动后的命中矩形、裁剪和实际字形。
- `crates/me-editor/src/headless_canvas/raw_image/frames.rs` 记录 Scene 选框和 Game 像素，并返回事务前后的比较结果。

## 复现

在任务工作树运行。每条命令后的 `$LASTEXITCODE` 为该步退出码。原件保存在共享主工作区的任务临时目录。

```powershell
$out = 'G:/work/github/MEgine/tmp/docs-artifacts/subtask_de589bca'
python -B scripts/replay-canvas-raw-image.py --out $out
$LASTEXITCODE
cargo build -q -p me-editor --bin me-editor --message-format=short
$LASTEXITCODE
$ed = Join-Path $env:CARGO_TARGET_DIR 'debug/me-editor.exe'
& $ed --nographics --verify-canvas-raw-image-authoring "$out/source" assets/scenes/full.mscene.ron "$out/ue" --ue *> "$out/ue.log"
$LASTEXITCODE
(Get-Content "$out/ue/ue.json" -Raw | ConvertFrom-Json).failed_checks
& $ed --nographics --verify-canvas-raw-image-authoring "$out/source" assets/scenes/full.mscene.ron "$out/ri07" *> "$out/ri07.log"
$LASTEXITCODE
& $ed --nographics --verify-canvas-raw-image-authoring "$out/source" assets/scenes/full.mscene.ron "$out/layout-only" --layout-only *> "$out/layout-only.log"
$LASTEXITCODE
```

## 实测判定

| 验收 | 通过项 | 门禁失败项 |
| --- | --- | --- |
| RI-UE-01 | 360／200 px 各完成 10 个控件的全正反 Tab，折叠后跳过隐藏项，10 个中心与 40 个边外 1 px 样点均符合命中范围。两档各提交一次四字段草稿，Game 的 RawImage 区域各变化 2368 像素。Scene 的 8 个选框手柄位置保持一致，360 px 时选框为 15 × 14 px，200 px 时为 14 × 14 px。 | 两档 Picker 标签文本布局宽度为 0 px，发出 0 个字形。200 px 的 Raycast 标签可用 68 px，实测完整文本需要 75.81 px。 |
| RI-UE-02 | 200 px 下 None 白基底、局部 UV、长路径缺件与错误类型棋盘、非法 UV 全图回退和重置像素均通过。各状态 8～10 个可用控件全部中心命中，边外样点均未误击原控件。重绑首帧 Inspector 状态由 `Missing Texture` 更新为 `raw-image.png`，同一合成帧中 4 个 Game 样点与 320 × 180 恢复帧一致，恢复值为 `(0,137,0,255)`、`(0,0,99,255)`、`(0,137,99,255)`、`(71,137,99,255)`。 | None、缺件、错误类型和重绑后的 Picker 状态均存在于控件树，标签的 0 px 布局宽度阻止绘制。 |
| RI-UE-03 | RI-07 的 20 项事务断言通过。Prefab 单键还原使覆盖实例区域变化 4096 像素，源跟随实例区域零差。Play 初帧和 Stop 回到作者状态时均零差，运行时修改变化 4096 像素。RON／BIN 双宽重开共 4 组，每组 10 个控件通过中心、边界和相交检查，Raw 保留 UV `[0,0,0.5,1]`。 | 双宽重开仍复现 Picker 文本宽度问题，200 px 重开也复现 Raycast 标签截断。 |

两档使用相同作者数据与输出尺寸。选框像素尺寸来自实际 Scene RectTool 手柄中心，不同 Inspector 宽度对应各自的 Scene 布局。整批 Release 与双端回归由 QA 执行。

夹具生成、单包 Debug 编译、RI-07 原入口及 `--layout-only` 均退出 `0`。`--ue` 完成取证后退出 `1`，报告列出 13 处 Picker 文本绘制失败和 8 处 200 px Raycast 文本裁剪失败。长资产名在悬停与反向 Tab 聚焦 Picker 时，完整引用均可从已绘制的折行文本读取。制作人可派程序修复 Picker 文本宽度与窄栏 Raycast 标签，再用同一命令复验。

原件位于 `G:/work/github/MEgine/tmp/docs-artifacts/subtask_de589bca/`。`ue/` 内含双宽 Inspector、Scene 与 Game 抓帧、重绑同帧、双格式归档以及 `ue.json`。`ue.log`、`ri07.log`、`layout-only.log` 位于原件根目录。

| 文件 | SHA-256 |
| --- | --- |
| `ue/ue.json` | `3f0b60fe75694ea1dddd1ad6215b11d3de9a25b52048d4d4caa97c7414485d57` |
| `ue/authoring.json` 与 `ri07/authoring.json` | `fc9a47351797bc546e675659ddd2cc11eed6984dc5f1ca03264c92ec604eca6b` |
| 共享 `target/debug/me-editor.exe` | `8a5907dcf21fd1bc576dc33c2f12202059b0ef507436badc63763f20a1e0f507` |
