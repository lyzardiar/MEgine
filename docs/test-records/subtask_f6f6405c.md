# subtask_f6f6405c · Canvas 虚拟列表 Editor 离屏门禁

- 候选：`90102ca932116fde1f54df13e4c9c7da1034b9e0`，Release x86_64-pc-windows-msvc；清单 `G:/work/github/MEgine/tmp/shared-release-candidates/90102ca/candidate.json`；工作树 HEAD 一致。Editor SHA-256 实测 `33991d20dfcf8f909798e192c0b2b51a1c12de1f20b51014acd94939a73a9dde`，与清单一致。
- 范围：设计 §4.2–4.4、UE §5.2–5.3，Editor 双尺寸与 VL-01–07、UE-VL-01–06。未修改引擎或候选。
- 从仓库根执行：`G:/work/github/MEgine/tmp/shared-release-candidates/90102ca/me-editor.exe --nographics --verify-canvas-virtual-list G:/work/github/MEgine/tmp/docs-artifacts/task_eb874c17/editor-run/editor`；合并日志 `G:/work/github/MEgine/tmp/docs-artifacts/task_eb874c17/editor-run/editor.log`，SHA-256 `b4c2862d258018e2381601ca372f7e12ca1f7a6e010bc6698dc774bdc8ef4b2f`。退出码 `-1073741571`（0xC00000FD，栈溢出）。
- VL-01：程序报告 PASS。VL-05：两尺寸 F00–F05 的 checkpoint 报 PASS，F06 失败。预期 2 行、高 110、键 row_0000/row_0002、active/free/total=2/1/3、cancel=1 RowIdentityStale；实测 3 行、高 170、键 row_0000/row_0001/row_0002、3/0/3、cancel=0。两尺寸相同。`crates/me-editor/src/headless_virtual_list.rs:130` 的回放首次不符即停止。
- VL-03、VL-04、VL-06：均报告 FAIL `10,000-row list failed to instantiate`，初始化断言在 `crates/me-editor/src/headless_virtual_list.rs:159`；归档、全行程逐步 active≤8/free≤4/total≤12、Stop 零残留及 scene_dirty=false 均未获验证。
- VL-07：进入旧 Mask/Scroll/Input 检查后主线程栈溢出（日志末尾）；旧 Mask/Scroll/Input、Content Fit 的像素与事件均未得结果。`crates/me-editor/src/headless_virtual_list.rs:61`；崩溃发生在写出门禁 JSON（同文件第 71 行）之前，因此没有候选程序生成的 `virtual-list-gates.json`。
- VL-02、UE-VL-01、UE-VL-02、UE-VL-03、UE-VL-04、UE-VL-05、UE-VL-06：因上述崩溃而未运行，不能判定通过；门禁调用顺序见 `crates/me-editor/src/headless_virtual_list.rs:64`。
- 双尺寸原始日志仅含 F00–F06；F07–F33、F19 三点像素与哨兵命中、F27 和 F30/F33 点击均未到达，不能伪造报告。
- 采集命令分别运行两次：`python -B scripts/collect-canvas-virtual-list.py --candidate G:/work/github/MEgine/tmp/shared-release-candidates/90102ca/candidate.json --log G:/work/github/MEgine/tmp/docs-artifacts/task_eb874c17/editor-run/editor.log --out G:/work/github/MEgine/tmp/docs-artifacts/task_eb874c17/editor-run/collected --host editor --resolution 1280x720`，以及分辨率替换为 `1024x768`。两次均退出 1，提示 `expected 34 ordered observations and PASS markers`，未生成对账输入。
- 风险与待复测：修复 F06、万行初始化和栈溢出后以新冻结候选重跑全门禁、双尺寸采集及独立对账；当前证据不足以判定未到达的专项。
