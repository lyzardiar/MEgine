# task_6b1c049a QuickJS 脚本槽 200 px Inspector 视觉走查

**通过。** 依据 `docs/designs/script-slot-execution-priority.md` §1、§4 的 SP-04，签收 Windows x64 MSVC Release 候选 `7fa61fc965887c4889a10c49312cefe4d711eccb`。本单仅新增本记录。

| 验收项 | 结果 |
| --- | --- |
| 200 逻辑 px 标签与最小值 | 范围错误原帧完整显示 `Execution Priority` 和 `-2147483648`。Editor 报告记录标签在输入框上方、输入框宽 179 逻辑 px。候选抓帧前断言聚焦输入的文本正是该最小值，且输入框位于 200 px 内。 |
| Edit 键盘焦点 | Edit 原帧的输入框顶边呈粉色（取样 `#E94D77`）。最小值字形与错误原帧同一位置，亮度掩模交并比为 291/330。候选探针同时检查输入焦点和粉色边框。 |
| 范围错误 | 红色描边可见，`Enter an integer from -2147483648 to 2147483647.` 在两行完整显示。探针对空值、小数、指数和双向越界均保留旧值及撤销深度。 |
| Play／Pause 只读 | Play 原帧的 `-30` 和 `0` 仍清晰，文字弱化，边框为中性灰（取样 `#353535`）。候选的 Pause 保持 `is_playing`，使用同一个禁用渲染分支。JSONL 记录两态均锁定、Play 撤销深度为 0。Pause 的证据为渲染分支和锁定断言，交接包只有 Play 原帧。 |
| 槽与字段归属 | 两个展开槽均在自己的 `Script` 资产行下显示优先级。Play 原帧中 Shared #41 为 `-30`，Other #7 为 `0`。同次运行的 Fixed Update 和 Update 都在撤销后得到 `C B D A`，重做与保存重开后得到 `A C B D`。 |

## 验证与复现

- 复用 QA 的原始离屏运行。从仓库根运行 `me-editor.exe --nographics --verify-script-execution-priority <输出目录> --capture-script-execution-priority`，使用下列冻结 Editor 的绝对路径，输出到新的 `tmp/docs-artifacts/` 子目录。原运行退出 0。本单通过 PowerShell `Get-FileHash -Algorithm SHA256`、`System.Drawing.Bitmap` 和 `ConvertFrom-Json` 核对证据，最终核验退出 0。直接目视抽检错误态和 Play 态，Edit 态使用原帧像素与候选抓帧断言。
- 候选断言和样式取自 `crates/me-editor/src/headless_script_execution_priority/authoring.rs`、`crates/me-editor/src/inspector_script.rs` 和 `crates/me-editor/src/scene_ops.rs`，均按候选提交读取。
- 本单无代码或资产变更，无新增批次待测项。

## 冻结证据

以下相对路径以共享工作区 `G:/work/github/MEgine` 为根。交接清单及六个引用文件的 SHA-256 核验一致，三张原帧均为 200×500。

- 候选清单 `tmp/shared-release-candidates/7fa61fc/candidate.json`，SHA-256 `630b5d55230f0050bef2166679a7aaabb00bc9bd89227c599fe440bc5ab23420`。
- 冻结 Editor `tmp/shared-release-candidates/7fa61fc/me-editor.exe`，SHA-256 `df5cbb3bf850a855940c695c42e22c0bc98e03a3e3a8ff4a8ffd88f5bed71263`。
- 交接清单 `tmp/docs-artifacts/script-execution-priority/task_3bb5a493/retest-7fa61fc/handoff-task_6b1c049a.json`，SHA-256 `3525d8f646dd8de8e56d133d5764f99be69842f17a002b7f3264f8f5cddcc808`。
- 原帧目录 `tmp/docs-artifacts/script-execution-priority/task_3bb5a493/retest-7fa61fc/editor/run-e1730032e8eb07d3fa04e3452ba18e62/`，含 `inspector-200-edit.png`、`inspector-200-error.png`、`inspector-200-play.png` 和 `editor.jsonl`。各文件指纹见交接清单。
