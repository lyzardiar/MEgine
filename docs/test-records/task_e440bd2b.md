# task_e440bd2b · Canvas 本地化 Float 参数行共享 Release 复验

## 范围与候选

- 验证 `docs/designs/canvas-localization-ue.md` §5.2、§6.2，包含上游修复 `6a9435546d11d48718e898b9fb4e68410038b822`（合入提交 `d2d3033`）。本任务未修改业务源码。
- 冻结集成提交 `b4bbc553ca315b65900b85cebc50b63cc44aac33`，tree `6871b10346694ddfb89968da20e260405970b81e`，Windows x64 MSVC、Release、默认 features、locked/offline。现有候选与当前源码不符，故通过受管 Cargo 构建一次。
- 共享 `G:/work/github/MEgine/tmp/shared-release-candidates/b4bbc55/candidate.json`（SHA-256 `7a30af9118e8abdb870493852cd965ec09a97a795561999b79ae59411674ef62`）；Editor `me-editor.exe` SHA-256 `ca7fbe97eab3e43fa9740ad175ff4d5b8e1d13f5593d90c6883d5a1ca9859105`。供 `task_95567b32` 复用。

## 命令和结果

```powershell
$env:CARGO_TARGET_DIR='G:/work/github/MEgine/target'
cargo build --release --locked --offline -p me-editor --bin me-editor --message-format=short
& G:/work/github/MEgine/tmp/shared-release-candidates/b4bbc55/me-editor.exe --nographics --verify-localization-author-routes tmp/docs-artifacts/task_e440bd2b/author
& G:/work/github/MEgine/tmp/shared-release-candidates/b4bbc55/me-editor.exe --nographics --verify-localization tmp/docs-artifacts/task_e440bd2b/full
```

三条命令退出码均为 0。构建日志 `G:/work/github/MEgine/tmp/build-task_e440bd2b.log`。首次调用验收时使用绝对输出路径被程序拒绝，退出码 1；以上相对路径重跑成功。

- 作者入口报告无失败：880 × 640 窗口、200 px Inspector，值框 `[688,331,124,24]`、精度框 `[816,331,56,24]`，间隔 4 px，溢出和重叠为 0。中心 `[750,343]` 和 `[844,343]` 分别命中各自输入框并获得焦点。
- 值 `132.25`、精度 `0` 和 `6` 各提交一笔事务，单次 Ctrl+Z 恢复；精度 `-1`、`7` 拒绝且事务深度不变。作者入口所有断言通过。
- 完整 Editor 报告 `failures=[]`，UE-LC-06 门禁通过；工具条 220～800 px 共 581 档、失败 0、最大溢出 0。覆盖范围内直接复验，不重复构建 task_f08b24e3 已通过的其他端。

## 证据与待测

- 原始报告及整窗原帧已复制至 `G:/work/github/MEgine/tmp/docs-artifacts/task_e440bd2b/`：`author/editor_localization.json` SHA-256 `b94c489d622a844c98251a51191c9b248eb5241ebb9c55e4cf9a1f63ce0bd0ae`；`author/author_float.png` SHA-256 `2e02668f60c73dbf1ee6bbec930f728a868223a76733c826e8d75aa218f73601`；`full/editor_localization.json` SHA-256 `c11fa2edf25d453edf0b791474cd99afa231914180bc6c3246ace8e546af5656`。
- 本次定向验收无失败项。系统中文输入法候选窗桌面抽检按设计留待批次验收；本单不涉及 Player 重测。
