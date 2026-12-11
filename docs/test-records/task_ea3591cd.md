# task_ea3591cd｜Canvas 多点触控 UE 验证记录

## 变更与审查范围

- `docs/designs/canvas-multi-touch-ue.md` 定义 Button、Slider、ScrollRect 的并发反馈、终止和焦点规则，以及 CMT-U01～CMT-U15 的验收条件。
- 审查以获批路由提交 `54c15124e4772e5b1b5bb3456a518b845f31683c` 为基准。对照现有焦点导航、标准控件、裁剪滚动规格，以及 `crates/me-ui-bridge/src/canvas_input.rs`、`crates/me-ui/src/pointer.rs` 的状态求值。

## 本次检查

| 检查 | 命令或操作 | 实际结果 |
| --- | --- | --- |
| 获批规格一致性 | `git diff --exit-code 54c1512 -- docs/designs/canvas-multi-touch.md` | 退出码 0。当前路由规格与获批版本一致。 |
| UE 用例与引用 | PowerShell 提取上游 JSON 的用例 ID，检查 UE 行编号、CMT 映射和相对文档链接。复现命令见下方。 | 退出码 0。15 个 UE 用例编号连续且唯一，覆盖上游 10 个用例，5 个相对文档链接可解析。 |
| 暂存范围与空白检查 | `git diff --cached --name-status -- docs`、`git diff --cached --check` | 退出码均为 0。仅新增本规格与本记录。 |
| 回放入口检查 | `git grep -n -e 'verify-canvas-multi-touch' -e 'canvas_multi_touch_replay' -- crates` | 退出码 1，无匹配。当前分支尚无规格中的多点触控回放入口。 |

```powershell
$ErrorActionPreference = 'Stop'
$ue = Get-Content -Raw -Encoding utf8 docs/designs/canvas-multi-touch-ue.md
$spec = Get-Content -Raw -Encoding utf8 docs/designs/canvas-multi-touch.md
$fixture = [regex]::Match($spec, '(?ms)^\x60\x60\x60json\r?\n(.*?)^\x60\x60\x60\s*$').Groups[1].Value | ConvertFrom-Json
$rows = [regex]::Matches($ue, '(?m)^\| (CMT-U\d{2}) \| ([^|]+) \| (.+) \|\r?$')
$expected = 1..15 | ForEach-Object { 'CMT-U{0:D2}' -f $_ }
$actual = $rows | ForEach-Object { $_.Groups[1].Value }
$refs = $rows | ForEach-Object { [regex]::Matches($_.Groups[2].Value, 'CMT-\d{2}').Value } | Sort-Object -Unique
if (($actual -join ',') -cne ($expected -join ',')) { throw 'UE case IDs differ' }
if ($fixture.cases.Count -ne 10 -or (Compare-Object $fixture.cases.id $refs)) { throw 'CMT coverage differs' }
$links = [regex]::Matches($ue, '\]\(([^)#]+)(?:#[^)]+)?\)')
foreach ($link in $links) {
    if (!(Test-Path -LiteralPath (Join-Path 'docs/designs' $link.Groups[1].Value) -PathType Leaf)) { throw "Missing document: $link" }
}
'{0} UE cases, {1} CMT references, {2} document links' -f $rows.Count, $refs.Count, $links.Count
```

## 待批次验证

- 未执行运行态回放或离屏抓帧。本次为文档验收。
- 当前 `control_visual_state` 的 Button、Slider 按压读取鼠标状态。程序候选须覆盖多指绘制状态合成、独占 Slider 恢复和 ScrollRect 争用收尾。可用 `rg -n 'control_visual_state|MOUSE_POINTER_ID|pointer.slider.pressed_receiver' crates/me-ui-bridge/src/canvas_input.rs` 定位当前路径。
- 共享验证单使用含独立触点路由与控件状态实现的 Editor Game、原生 Player（含 Android）和 Web Player 候选。按路由规格 §5.2 执行相同无头回放，扩展 CMT-U01～CMT-U15 的状态断言。记录候选配置、产物指纹、回放结果和实际退出码。计划产物目录为 `tmp/docs-artifacts/canvas-multi-touch-ue/`，本次未生成原始产物。
