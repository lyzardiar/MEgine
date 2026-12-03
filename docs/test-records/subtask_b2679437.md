# subtask_b2679437 · RectMask2D Softness 双端矩阵

通用矩阵通过；完整 MS-06 作者事务仍因父单已记录的格式断言失败，不能据此签收完整功能。未修改产品代码，未重编 Release。

候选 `42e5858cea282261b92aed34e2801f881bbc3221`，Windows x86_64 Release；冻结清单 `G:/work/github/MEgine/tmp/shared-release-candidates/42e5858/candidate.json` SHA-256 `4e1644eea1cc0cc50274bdf9398dcb25e2f6ccc883821e085a8a7d4f12ffdb41`。Editor SHA-256 `025804464fea03691fd31fee413984d1e833b3690731b9f0e7fff7a27d247469`，Player `e13bb8992f9c4c5389084698b80a9ec1bc24354eb0a17eb0a7e6322f1539563a`。历史基线提交 `4e0b94ba5498ae9989ae8f7fb844c3d146deb871`，baseline.json SHA-256 `f39991d4f806ba2b54694aa34ea6f9e0fe663197632426788fcd5192b5590024`。

```powershell
crew-build -- python scripts/verify-canvas-rect-mask-softness.py --editor G:/work/github/MEgine/tmp/shared-release-candidates/42e5858/me-editor.exe --player G:/work/github/MEgine/tmp/shared-release-candidates/42e5858/me-player.exe --output G:/work/github/MEgine/tmp/docs-artifacts/canvas-rect-mask-softness/task_65ec9988/release-42e5858/matrix --baseline G:/work/github/MEgine/tmp/docs-artifacts/canvas-rect-mask-softness/softness-baseline/baseline.json --candidate 42e5858cea282261b92aed34e2801f881bbc3221
```

实际退出码 0，failures 0。MS-01～06 通用矩阵在 Editor 和 Player 各 34 例、156 帧、458 个像素采样通过；每端 17 帧历史基线对比最大通道差均为 0。逐帧像素、命中目标、计数、事件、历史差、图片 SHA-256，以及 35 条实际宿主命令和退出码见下列 report；原帧、日志与重放输入保留在同目录。无本矩阵失败复现。

证据：`G:/work/github/MEgine/tmp/docs-artifacts/canvas-rect-mask-softness/task_65ec9988/release-42e5858/matrix/softness-hosts/run-_c7nqh2j/report.json`，SHA-256 `8ce8d63b62e2b8399ef7b845b80407726b1ec1320e2f8423ffce87b1be961d38`。报告的 `ms06_authoring` 是驱动中旧引用，不能作为本候选作者事务通过证据。

待修复与重测：父单 `docs/test-records/task_65ec9988.md` 已记录本候选作者回放退出 1：`crates/me-editor/src/headless_canvas/rect_mask_softness_authoring.rs` 的 reopen 对所有二进制要求 MSCENE44，而当前保存件为 MSCENE45，二进制重开及后续阶段未执行。父单保留命令、日志及原帧；程序修复后重跑作者回放。该问题不改变本次通用矩阵结果。
