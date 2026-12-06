# subtask_18131d77 · Canvas 本地化编辑器门禁复核

- 范围：`docs/designs/canvas-localization-ue.md` §6.2，冻结候选 `db126e3d986eb9d01e43a08e0bf2522064733236`。当前源码的两个无头探针文件与该提交无差异（`git diff db126e3 -- crates/me-editor/src/headless_localization_authoring.rs crates/me-editor/src/headless_localization.rs`，退出 0）。
- Windows x64 Release Editor：`G:/work/github/MEgine/tmp/shared-release-candidates/db126e3/me-editor.exe`，SHA-256 `7b246742c1d9aa96e0f47899d5267d2ddc2ca950e4c1352c82394db1da635110`；复用上游报告 `G:/work/github/MEgine/tmp/docs-artifacts/task_c9a40580/db126e3/editor/editor_localization.json`，SHA-256 `68c80771dbb1e0d98bde45af71c647a2c85e3863d8f4438b6440c2f8bc55e177`，`failures=[]`，上游命令退出 0。候选清单见 `tmp/shared-release-candidates/db126e3/candidate.json`（主工作区），SHA-256 `c8b470b46e6c376c67b8f16789a0105f3f36fbb6d041240db8d286ad52b41494`。
- 本次复用同版本同输入报告，没有重复构建或重复执行相同探针；无头入口 `--nographics --verify-localization <dir>` 不提供这些缺口的单独断言。可复现既有探针：`G:/work/github/MEgine/tmp/shared-release-candidates/db126e3/me-editor.exe --nographics --verify-localization <隔离证据目录>`；既有结果见上游记录 `docs/test-records/task_c9a40580.md`。

| 门禁 | 已有实测和未覆盖项 |
| --- | --- |
| UE-LC-01 | 通过：创建 #6、两次 Apply、改名后 ID、RETRY 和未置脏均有断言（`headless_localization_authoring.rs:33-57`）。 |
| UE-LC-02 | 部分覆盖：四种非法输入调用 Apply 后磁盘字节不变；未断言输入框描红、Apply 置灰、Revert 后草稿恢复及警告消失（同文件 58-74 行）。源码 `localization_table_ui.rs:126,149-150,197-211` 有对应 UI 逻辑，但源码存在不等于运行验收通过。 |
| UE-LC-03 | 部分覆盖：创建新 ID、文本解除哨兵、恰好一笔事务及一次 Undo 恢复空 ID；未断言 `!Loc` 微章消失（探针 78-90 行）。 |
| UE-LC-04 | 部分覆盖：填参的单笔、同值、Undo/Redo 文本；数值拖动提交、取消和 Undo；开关与 Dropdown 单笔及 Undo 通过。拾取换词条的事务数、Undo/Redo 未断言（01 的 `select_entry` 未检查事务）；其余操作的完整 Redo、按钮宽高与滚动偏移同步也未断言（探针 44-46、91-134 行）。 |
| UE-LC-05 | 部分覆盖：旧工程打开设置后文件不存在、Play/Stop 语言和脏标隔离、已有脏场景的历史栈保持；旧工程关闭设置后未再次检查文件（探针 182-190 行；`headless_localization.rs:280-294`）。 |
| UE-LC-06 | 部分覆盖：200 px 合成表格及绑定控件树的水平边界、按钮/输入框互斥、部分指定控件中心命中；工具栏 7 个宽度的 4 个指定按钮边界及相邻间距。未覆盖完整 880×640 窗口与真实 Inspector 树、全部交互节点的冒泡命中、所有展示子孙节点命名，以及高度 ≤4 px 的横向细条（`headless_localization_authoring.rs:138-179` 只检查宽度且只检查按钮直接子节点；`headless_localization.rs:317-328` 仅测四个工具栏按钮）。 |

结论：UE-LC-01 可按现有探针签收；UE-LC-02～06 有上述证据缺口，现有 `true` 不能作为完整门禁通过。缺口属于自动化断言覆盖问题，不等同已证实业务功能失败；建议修订探针并在新候选上执行同一无头命令，记录每项断言、退出码和报告。现有冻结 Editor 与四张 Game 抓帧可供 `task_95567b32` 继续复用。
