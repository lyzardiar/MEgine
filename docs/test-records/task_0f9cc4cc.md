# 音频混音分组压缩器作者走查

任务 `task_0f9cc4cc`。冻结候选的 CMP-U 专项回放退出 `0`，报告 `passed=true`，生成 10 张离屏帧。常用作者流程通过。源码走查发现两项数字输入与显示偏差。下表记录各项实测范围和仍需补齐的断言。

## 候选与复现

- 候选 `d7b2d4758fc3a67354c20ec9c2b52da3983cac39`，QA 签收 `ad9644d02ba89001f193ae78d02f9b6aac89c0d6`，压缩器上游交付 `5ce8edf2c5b4d9e2cfd55bdfffdc8da56537d2c6`。冻结二进制构建提交 `a0a08175d86ca7e019d2fad0c39ed79c87151038`，Windows x64 MSVC Release 默认特性。
- `tmp/shared-release-candidates/d7b2d47/me-editor.exe` SHA-256 `bc68b728d7421c9b7ef38a56a49218211f3380d23d83b357d162a0f367b82df7`。清单 SHA-256 `c067bde3297822d26e6ca2f32818cd34e53ad074b441e7741547e74fb4c77ddf`。两项均与 [共享 QA 记录](task_f1ad6e6e.md) 一致。
- 对照候选与任务基线 `607eac7`，Editor、Audio、Project、作者夹具 `assets/audio-mixer-snapshots/`、UE 规格和 `Cargo.lock` 的差异检查退出 `0`。走查按 [CMP-U 规格](../designs/audio-mixer-compressor-ue.md#5-无头作者验收) 执行。

在托管任务工作树根目录运行以下 PowerShell。使用新的复现目录名可以保留前次回执。

```powershell
$candidate = 'G:/work/github/MEgine/tmp/shared-release-candidates/d7b2d47'
$out = 'tmp/docs-artifacts/task_0f9cc4cc/repro'
$process = Start-Process -FilePath "$candidate/me-editor.exe" -ArgumentList @('--nographics', '--verify-audio-mixer', $out, '--audio-mixer-compressor-only', '--capture-audio-mixer-frames') -WindowStyle Hidden -PassThru -Wait
$process.ExitCode
Get-Content "$out/audio-mixer-compressor-editor.json" -Raw | ConvertFrom-Json
```

本次实际输出目录为 `tmp/docs-artifacts/task_0f9cc4cc/replay/`。与共享 QA `mixer/audio-mixer-editor.json` 的 `checks.CMP-U.evidence` 逐项比较相等，比较退出 `0`。共享 Mixer 批次共 20 项通过、0 项失败。本次仅运行同一冻结 Editor 的压缩器专项入口。

## 逐项判定

| 用例 | 操作与通过项 | 整改或取证缺口 |
| --- | --- | --- |
| CMP-U01 添加与归属 | 在 Weapons 组保留低通、混响和回声并添加。默认值为 `-18 dBFS / 4:1 / 10 ms / 100 ms`，启用且焦点落到 Bypass。重复添加历史维持 `[1,0]`。同级组无插入，Master 显示不可用且无 Add。改长组名、换父到 Music、切快照后保持同一组配置。双入口布局检查压缩器跟在回声后。 | 探针以同一作者状态构建双入口。补测从一个入口改值、切到另一个入口逐项读回，以及快照试听前后对账。 |
| CMP-U02 参数与错误 | 写入 `-18.25 / 2.75 / 10.25 / 123.5`。四字段滑杆端点可达，端点重复和同值确认零事务。8 个越界值及四字段的空输入、`text`、`NaN`、`inf` 保留字段焦点、草稿、已接受配置、音频参数、脏标及历史。有效重提、Esc、Tab、换组可结束错误草稿。向右一次为 `-18.15 / 2.85 / 10.35 / 124.5`。 | 数字草稿长输入静默截断，见整改一。现有探针用同值确认覆盖文本端点，用向右键验证非端点步长。补测从不同值用文本提交两端、向左一步及无效输入前后的磁盘字节。 |
| CMP-U03 旁路、移除与历史 | 调参后旁路显示 `Bypassed` 和 `[x] Bypass`，四项值保留。移除回到空槽并聚焦 Add，撤销恢复四值和旁路，重做再回空槽，手动重加为默认值。添加撤销／重做和回到保存基线去脏通过。Threshold 拖拽松手只增加一条历史，落在 `-54.9`；Esc 和换组恢复起始配置及音频。5 ms 旁路过渡沿用上游 [CMP-04 单测证据](task_35a572ac.md)。 | 补测作者模式旁路中提交参数后仍保持旁路，以及旁路和参数单步撤销／重做的两侧值、结构操作的组入口焦点和其他组配置。 |
| CMP-U04 保存与重开 | 无文件、v3、v4 分别执行加载、试听和 Play／Stop，保持缺失状态或原文件字节。将 v4 保存为 v5 后重开，原组保留四项非默认值和旁路，回声原值、低通、混响保留，脏标清除。替换磁盘文件为 v999 后，保存返回错误、脏标保留、外部字节保持。重载出现 `Read-only`。 | `Saved`、`Unsaved changes` 和窄栏 `Save Mixer` 焦点提示已核对生产控件。专项尚未断言这些文案及独立磁盘写入失败的错误提示和旧档保留。 |
| CMP-U05 Play 临时编辑 | 带脏标和双向历史进入 Play，未松手拖拽恢复。运行中四项临时值 `-30 / 6 / 30 / 500` 和旁路位不写作者档。Add、Remove、Save、Undo、Redo 被拦截，Stop 恢复作者参数、运行参数、脏标和历史 `[1,1]`。 | 写保护样本只尝试空槽 Add，Play 自身也禁止结构写入。补测配置仍可读的锁定组，在 Play 中尝试改值和旁路，核对运行时值保持。 |
| CMP-U06 窄栏键盘 | 两入口各测 `560 / 300 / 200 px`，压缩器内容宽度分别为 `326 / 284 / 184 px`。200 px 双向 Tab 验证回声移除 → Bypass → 四字段 → Remove → `+ Group` → Clear Solo，以及焦点滚动。键盘旁路、移除、重加、撤销和重做通过。抽检 Settings 的旁路帧和 Mixer 的错误帧，长组名分成两行，可见字段、单位、焦点高亮及 Threshold 错误清楚，控件无横向交叠。锁定空槽没有压缩器 Tab 停靠点。 | 数值框可能裁掉有效位和光标，见整改二。补测两入口的 200 px 已配置写保护、锁定原因完整可见，以及逐字段左右键和历史操作后的焦点落点。 |

## 整改项

1. **CMP-U02 数字草稿静默截断。** `crates/me-editor/src/audio_mixer_compressor.rs:202` 的 `key` 和 `crates/me-editor/src/audio_mixer_number.rs:33` 的 `Draft::edit` 均把输入截到 32 字符。复现时聚焦 Threshold，按 Enter，输入 `-0.0000000000000000000000000000001`，再按 Enter。按源码推演，第 34 个字符 `1` 会丢失，提交值为 `-0`。该输入在合法范围内，完整值可表示为非零 `f32`。修复后用生产输入回放断言完整值、回显及历史，保留错误输入的草稿和焦点。
2. **CMP-U06 长数值缺少可见路径。** `crates/me-editor/src/audio_mixer_compressor.rs:240` 的 `parameter` 在 200 px 将数值框固定为 72 px，并在第 255 行开启子节点裁剪。`crates/me-editor/src/kit.rs:140` 的 `text_grow` 会对超宽标签启用省略号。复现时在任一 200 px 入口的 Threshold 输入 `-0.00000123456789` 并按 End，再确认和重新聚焦。源码显示文本和光标共用裁剪区，控件没有水平跟随光标或完整值提示。修复后以双入口离屏帧检查长值、末端光标和 `dBFS`，并保留原存储精度。

两项均为冻结候选源码判定。现有二进制专项入口固定回放序列，自定义长输入未纳入本次离屏复现。补齐断言的入口为 `crates/me-editor/src/headless_audio_mixer_compressor.rs` 的 `check_compressor`、`check_compressor_numbers` 和 `check_compressor_layouts`。共享保存与焦点涉及 `audio_mixer_actions.rs`、`audio_mixer_input.rs` 和 `audio_mixer_panel.rs`。

## 证据

路径相对共享仓库 `G:/work/github/MEgine`。本任务提交此记录，运行产物保存在 `tmp/docs-artifacts/`。

- `tmp/docs-artifacts/task_0f9cc4cc/editor.exit`（`0`）、`editor.log`、`editor.stderr.log`。Vulkan 离屏运行，stderr 为空。日志含系统字体加载告警及无文件夹具的旧 Weapons 引用回落到 Master；专项断言通过。
- `tmp/docs-artifacts/task_0f9cc4cc/replay/audio-mixer-compressor-editor.json` SHA-256 `7dd00c3b466c77441ffa851c2d07a8e7e7e6c0f0437e5a9e5a32cafa8b9be819`。包含六用例、保存 v5、恢复历史和所有帧的相对路径。
- `tmp/docs-artifacts/task_0f9cc4cc/replay/cmp-u-frames/` 包含 `compressor-{mixer,settings}-{560,300,200}.png`、`{mixer,settings}-200-error.png`、`play.png`、`read-only.png`。视觉抽检使用共享 `tmp/docs-artifacts/task_f1ad6e6e/d7b2d47/mixer/cmp-u-frames/` 的 `compressor-settings-200.png`（443 × 700）及 `mixer-200-error.png`（1000 × 475）。

## 修复后复验记录

### 候选核对

修复 `0fb0cc7238e8aff8b7831b18952d015481ffb240` 已合入 `rewrite/v2` 的 `2a4010d360bddd15b9852c9024b2475c913c46d2`。`git merge-base --is-ancestor 0fb0cc7 2a4010d` 退出 `0`。修复涉及压缩器控件、键盘路由、数字草稿和离屏探针，详见 [程序交付记录](task_2da6f9be.md)。任务基线与合入提交的四个相关 Editor 源文件、夹具和锁文件逐项比对，`git diff --exit-code` 退出 `0`。

共享 Release 和 Debug 目录共检查 53 份 `candidate.json`，构建提交或候选提交包含修复的清单为 0。最新冻结 Release `47a5e696f059f7d2efeddb3e4e511536b0864a3f` 的二进制构建提交为 `e0fb06ed4359c07961c891f54391117e8548245c`。`git merge-base --is-ancestor 0fb0cc7 e0fb06e` 退出 `1`。实测 Editor SHA-256 `2ace7bf08094554e9697087472cc27b171358a55ac1cf4bc53fa8042773ab5ac` 与该候选清单一致。首轮 `d7b2d47` 回执 SHA-256 复核一致，原退出码仍为 `0`。

对四个修复文件分别执行 `rustfmt --edition 2024 --emit stdout crates/me-editor/src/<文件名>`，四项语法解析均退出 `0`。源码夹具长度为 39，按 `f32` 表示约为 `-1.00000004e-36`，非零。候选核对日志 `tmp/docs-artifacts/task_0f9cc4cc/retest-candidate-audit.json` 的 SHA-256 为 `0fa167ffbf239e2568d42d9c7abc0aaf22aa8d8adec1d8a7ba8a8b9695d1fa0b`。

### 返工验收状态

| 判据 | 冻结 `d7b2d47` | 含修复候选 |
| --- | --- | --- |
| CMP-U01 添加与分组 | 默认值、组隔离和 Master 锁定通过。 | 沿用首轮证据。 |
| CMP-U02 参数编辑 | 常用精度、端点、错误草稿及键步进通过。 | 39 字符输入和非零作者／音频值尚未运行。 |
| CMP-U03 旁路、移除、撤销 | 旁路、移除、重加和历史通过。 | 长值撤销及运行态对账尚未运行。 |
| CMP-U04 保存重开 | v4 转 v5 后四值和旁路重开通过。 | 39 字符对应非零值保存重开尚未运行。 |
| CMP-U05 Play | 临时值与 Stop 恢复通过。 | 沿用首轮证据。 |
| CMP-U06 两入口窄栏键盘 | 三档布局和 200 px 双向 Tab 通过。 | 两入口 200 px 逐键输入、粘贴、左右键、Home／End 光标跟随及单位显示尚未运行。 |

修复后 Editor 进程未启动，退出码为空，尚无修复后报告和离屏帧。共享验证单需提供 **Windows x64 MSVC Release、默认特性、构建提交包含 `0fb0cc7`、具备压缩器专项离屏入口** 的冻结 `me-editor.exe`，附候选和实际构建提交、清单路径、二进制 SHA-256。建议以已合入的 `2a4010d` 或其后继主干为源。

收到共享清单后，在托管任务工作树根目录通过以下命令复跑。将 `$candidate` 设为共享清单所在目录。

```powershell
Get-FileHash "$candidate/candidate.json", "$candidate/me-editor.exe" -Algorithm SHA256
$base = 'tmp/docs-artifacts/task_0f9cc4cc'
$out = "$base/retest-long-number"
New-Item -ItemType Directory -Force $base | Out-Null
$p = Start-Process -FilePath "$candidate/me-editor.exe" -ArgumentList @('--nographics', '--verify-audio-mixer', $out, '--audio-mixer-compressor-only', '--capture-audio-mixer-frames') -WindowStyle Hidden -RedirectStandardOutput "$base/retest-editor.log" -RedirectStandardError "$base/retest-editor.stderr.log" -PassThru -Wait
$p.ExitCode | Set-Content "$base/retest-editor.exit"
Get-Content "$out/audio-mixer-compressor-editor.json" -Raw
```

判定要求为退出 `0`、`passed=true`、`long_threshold.characters=39`、`threshold_db` 非零、`undo_and_reopen=true`，并抽检 `retest-long-number/cmp-u-frames/{mixer,settings}-200-long-threshold.png` 的末端光标及 `dBFS`。复跑证据使用新目录，首轮 `replay/` 保留。
