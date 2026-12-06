# subtask_787c3ed4 Canvas 本地化运行证据复核

- 范围：冻结候选 db126e3d986eb9d01e43a08e0bf2522064733236，Release x86_64-pc-windows-msvc；只复核 Editor LC-01～06，未修改业务源码，Player 与像素对账由主管执行。
- 候选清单：G:/work/github/MEgine/tmp/shared-release-candidates/db126e3/candidate.json。Editor SHA-256 `7b246742c1d9aa96e0f47899d5267d2ddc2ca950e4c1352c82394db1da635110`，Get-FileHash 实测一致。
- 复现：在 G:/work/github/MEgine 执行 `G:/work/github/MEgine/tmp/shared-release-candidates/db126e3/me-editor.exe --nographics --verify-localization G:/work/github/MEgine/tmp/docs-artifacts/subtask_787c3ed4/editor`，退出码 0，输出 Localization Editor verification passed。报告 `G:/work/github/MEgine/tmp/docs-artifacts/subtask_787c3ed4/editor/editor_localization.json` SHA-256 `68c80771dbb1e0d98bde45af71c647a2c85e3863d8f4438b6440c2f8bc55e177`，与共享 `G:/work/github/MEgine/tmp/docs-artifacts/task_c9a40580/db126e3/editor/editor_localization.json` 一致。探针文件与 db126e3 一致（`git diff --quiet db126e3 -- crates/me-editor/src/headless_localization.rs`，退出 0）。
- LC-01：报告英文按钮 149×41、6 行/150、滚动 75/75/0，缺参和缺键显示及警告总数 2；初始顶部可由 LC-08 英文记录支持。逐条警告去重和逐行文本缺证。
- LC-02：法文按钮 114×41、4 行/100、滚动 25/25/0、服务器英文回退符合；逐行分段及边界缺证。
- LC-03：中文按钮 64×41、2 行/50、滚动 0/0/1、服务器回退符合；逐行分段及边界缺证。
- LC-04：`奖励 250 GP` 和 `任务 A{gold} 收集 120 金币` 保持单次展开，报告 2 行/50；逐行分段缺证。
- LC-05：zh-TW 按钮显示中文，三连切终态英文按钮 149×41、6 行/150、滚动 75/0/1，epoch 从 3 到 4；但这不足以证明 L2 来源、中间语言零次塑形、英文缓存命中或图集上传次数。`crates/me-editor/src/headless_localization.rs:220` 至 226 仅断言文本、epoch、行数，无相关计数；需补充按语言塑形/缓存和 atlas 上传的运行计数，不能将 epoch 当作证明。
- LC-06：输入保持、选区和 IME 以及中文占位符断言通过；展开下拉 value/highlight 保持 (1,1)，报告中文三选项。断言检查选项非空和标题一致，未直接比对每个中文选项预期值，报告值可人工核对。
- 共性缺口：`crates/me-editor/src/headless_localization.rs:95` 至 107 仅采按钮中心命中、全文和行数，没有旧边界外/新边界内外采样或逐行文本及宽度；不能据此确认切换后命中边界及逐行分段。建议对候选增加离屏探针并重测；当前候选完整 LC-01～05 不可签通过。无对应计数是报告/探针覆盖不足，不推断运行时实际失败。
- 原始证据在上述 tmp 目录；未执行 Player 打包及跨端像素对账，避免重复主管任务。
