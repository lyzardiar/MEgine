# Canvas 渐变 Inspector 窄栏 Release 复验

CIG-UE-01 的 Prefab 覆盖态通过。范围为 200／320 px Inspector 的 Vertical＋Reverse On、覆盖标记、开关热区、横向溢出和 Esc 回焦。核查入口为 `crates/me-editor/src/inspector_image_fill/gradient_probe.rs` 和 `crates/me-editor/src/inspector_prefab_fields.rs`，前置 Debug 回执见 [task_07a566b3](task_07a566b3.md)。

## 候选及复用依据

- 同批冻结候选为 `90c8e17bf470c00fa49c675da6cdb86adeb94899`。实际构建源码为 `f15a30dc3f5aa234b780ed3a9d17742bdc15fe1c`，Git 树为 `3f98707a1522818bf0753b5ff8c7d51a785b878c`。它与前置获批提交 `351d3a6bc8726af3b9a3d02445c925fa0be615b8` 仅有两份测试记录差异，并包含标签修复 `e56b1b5`。
- 开单时目标工作树及远端 `rewrite/v2` 位于 `e7eded366ba9942a1de25a64808bad28012a8084`。它包含后续相对关节集成。本单以获批前置源码为复验基准，在确认同批候选匹配后取消了尚未进入 Cargo 的新构建请求。队列请求终止码为 `-1`，本次无新编译。随后主干合入的 `94ebec8` 属于 Canvas 脚本命中栈，留待其对应批次验证。
- 候选目录为 `G:/work/github/MEgine/tmp/shared-release-candidates/90c8e17/`。目标为 `x86_64-pc-windows-msvc`，Release，默认 features。当前 `Cargo.lock` 和清单的 SHA-256 均为 `3085ee56341ca117eaad8b24becf405dc275d341214837d692d30a16c0f8d888`。
- `candidate.json` SHA-256 为 `296e86441f84bca463fbf48df47afb1e69bde8fce63f6a65cb9a8eaf3debecd5`。`me-editor.exe` 为 121652736 字节，回放前后 SHA-256 均为 `4d53891bf620bb649f3914ad8b6bf8e3a13889c6308c6eb5fa0356ffde66f107`。
- 冻结清单登记的构建命令为 `cargo build --release --locked --offline -p me-editor -p me-player --bins --message-format=short`，退出 `0`。本单复用其中的 Editor。

## 命令及退出码

在本任务工作树执行。封装脚本在后台派发 `me-editor.exe --nographics --verify-canvas-image-gradient-authoring "$run" --capture`，并转存 stdout、stderr 与命令回执。

```powershell
$root = 'G:/work/github/MEgine/tmp/docs-artifacts/task_5507f6bc'
$run = Join-Path $root '90c8e17/editor-release'
git diff --exit-code --name-only 351d3a6 f15a30d -- . ':(exclude)docs/test-records'
pwsh -NoProfile -File "$root/replay-editor.ps1" -CandidateId 90c8e17 -Approved 351d3a6bc8726af3b9a3d02445c925fa0be615b8
# 独立复核已有报告与原帧时执行
pwsh -NoProfile -File G:/work/github/MEgine/tmp/docs-artifacts/task_07a566b3/audit-covered-toggle.ps1 -Run $run
```

源码差异检查、Editor 回放、封装内执行的独立证据审核均退出 `0`。封装首次启动时因 PowerShell 参数名和清单变量名冲突退出 `1`，修正后正式回放退出 `0`。

## 双宽实测

原帧均为 880×640。两档均以保存值 Vertical／Reverse On 和 Prefab 渐变覆盖键为前提。文字布局 94 px，实测文字 84 px。两帧裁图目视均见完整 `Linear Gradient`、蓝色覆盖标记、Vertical 和 Reverse On。

| Inspector | 覆盖标记 XYWH | 开关热区 XYWH | 中心命中 | 横向溢出 | Esc 回焦 | 原帧 |
| --- | --- | --- | --- | --- | --- | --- |
| 200 px | (682, 381, 3, 24) | (787, 381, 85, 24) | `UiImageGradientEnabled` | 0 px | `UiImageGradientStart` | `CIG-UE-01-200-vertical-reversed.png` |
| 320 px | (572, 383, 3, 24) | (677, 383, 191, 24) | `UiImageGradientEnabled` | 0 px | `UiImageGradientStart` | `CIG-UE-01-320-vertical-reversed.png` |

证据位于 `G:/work/github/MEgine/tmp/docs-artifacts/task_5507f6bc/90c8e17/editor-release/`。

| 文件 | SHA-256 |
| --- | --- |
| `CIG-UE-01-200-vertical-reversed.png` | `dc34e43add8d3a1f9b07dd65b502f25ad0ad047e616b89551044c67855f84ac3` |
| `CIG-UE-01-320-vertical-reversed.png` | `625eb444afa14791c72027eb5be3fbc2be30fa2e91ecee24c06f9639e27a8848` |
| `editor-gradient-authoring-report.json` | `46124ee8a1b8d876d45ce851c9b9b6e674849ea806bc981c36842cebce35870e` |
| `covered-toggle-audit.log` | `cfad55ab9cb7e94652a1bab3e2a36162f686cc7441ae5c5bdc34fc443e9834cc` |
| `replay-receipt.json` | `8bc8a569043bf33c9390bf62a2371d86ed82ea4e38e9a4294560d7b4db9b524d` |

两张原帧和报告与 `351d3a6` 的干净集成 Debug 回执逐文件 SHA-256 一致。目视辅助图为 `visual-200.jpg` 和 `visual-320.jpg`。本单范围无失败及待测项，原视觉走查单可直接引用。
