# task_ee75df7a：Canvas 本地化 Release 定向复验

- 候选源码：`2dcbdcd87ed46c91afb3acb3cd4c88a393360ae8`（`origin/rewrite/v2`，包含 `907abfd`）；Windows x86_64 MSVC、release、locked、offline。
- 清单：`G:/work/github/MEgine/tmp/shared-release-candidates/2dcbdcd/candidate.json`；Editor SHA-256：`55f2a26105becd31941616882729a5867ea619fc290554053283d277de0c5bac`。
- 构建：`cargo build --release --locked --offline -p me-editor --bin me-editor --message-format=short`，退出 0；日志 `G:/work/github/MEgine/tmp/docs-artifacts/task_ee75df7a-build.log`。使用共享 target。
- 验证：`G:/work/github/MEgine/tmp/shared-release-candidates/2dcbdcd/me-editor.exe --nographics --verify-localization tmp/docs-artifacts/task_ee75df7a/editor`，退出 0，`failures=[]`。首次使用绝对输出目录被参数检查拒绝，退出 1；改为上述相对目录后通过。
- 原始报告：`G:/work/github/MEgine/tmp/docs-artifacts/task_ee75df7a/editor/editor_localization.json`，SHA-256 `aad1a954814192c4568f065bf23dabf11a5f4dee90a0becac553a23fc1c75d0d`。运行日志 `G:/work/github/MEgine/tmp/docs-artifacts/task_ee75df7a-run.log`。

## 实测

- UE-LC-03：项目顺序 UiQuest → Controls、指定 Controls、断链路径及无译文截断均符合预期；四类范围均找到修复入口及 2px 方角条；创建、重绑及撤销断言通过。
- UE-LC-05：预览 fr-FR，Play 启动 en-US、运行切换 zh-CN，Stop 恢复 fr-FR；脏状态保留，Play/Stop Undo/Redo 深度 [0,0]，脏预览切换深度 [1,1]。
- UE-LC-06：Scene 560px 默认、预览、运行及 Stop 文案通过；220/359px 图标、360/559px 简写及命中通过。240/560px 菜单 228×176，6 行、分隔线、装饰子节点命中与选择 fr-FR 均通过。200px Inspector Content、StringTable、Dropdown 未绑定/绑定几何均通过，无横向溢出、重叠或命中缺失。Game 顶栏 220–800px 共 581 宽度通过。
- 覆盖缺口：`crates/me-editor/src/headless_localization_authoring.rs:133` 的 `missing_scope` 只检查标签、按钮存在和样式，没有计算 200px 布局或实际命中；因此两种表搜索范围和修复入口在 200px 下的显示、几何与命中未获证明，需补探针复测。200px Inspector 现有几何检查不能代替上述两种状态。
- 抓帧：`G:/work/github/MEgine/tmp/docs-artifacts/task_ee75df7a/editor/` 内六张 `editor_*.png` 为 Game 离屏图（见 `crates/me-editor/src/headless_localization.rs:103`），并非 Scene 菜单或缺键卡截图。所要求目标界面抓帧未生成，需补充对应离屏抓帧。报告中的几何与命中是程序探针结果。
- 业务源码未修改。上述覆盖及抓帧缺口交下游修复验证；不得将其视为全部验收通过。

## a00cbf1 共享 Release 补缺复验

- 上述 2dcbdcd 原始回执和已通过断言保留；其中 200 px 两种查表范围和目标离屏帧的覆盖缺口由本轮补齐。
- 固定候选 `a00cbf10e2b47b2e2e0eb1d5d56541ea55c8624e`，包含 `907abfdec698c2e6102d247c33a5ffdfc51df68c`；清单 `G:/work/github/MEgine/tmp/shared-release-candidates/a00cbf1/candidate.json`，Windows x86_64 MSVC Release，Editor SHA-256 `fb5ee70bbca45d143bc2c8e0ea2cd2fc789049a3b10f75f43e270b4ee8363288`，Cargo.lock SHA-256 `99bfb8ba5c861735d036624d34deee80ba6cba4cd899a5c0d5214b3a25f69cb3`。当前工作树 HEAD `5b7ea11fb46a1c9b345d22057be1ecc53e5cb9ce` 含其他模块后续修改，按统筹指定固定候选复验，不冒充当前 HEAD 的全量构建。
- 命令：`G:/work/github/MEgine/tmp/shared-release-candidates/a00cbf1/me-editor.exe --nographics --verify-localization tmp/docs-artifacts/task_ee75df7a/a00cbf1/editor`；退出码 `0`，报告 `failures=[]`。日志 `G:/work/github/MEgine/tmp/docs-artifacts/task_ee75df7a/a00cbf1/run.log`。
- UE-LC-03／06：880×640、Inspector 200 px。项目顺序显示 `UiQuest → Controls`，卡片 `[688,258,184,170]`；指定表显示 `Controls`，卡片 `[688,268,184,150]`。两者完整可见、横向溢出 0、控件重叠 0，三个修复按钮实际点击命中，创建、重绑及撤销、打开目标表均通过。
- UE-LC-06 Scene 菜单：整窗菜单 `[406,94,228,176]`，6 个控件无横向溢出或重叠；实际点击 `SceneLocalePreviewBtn` 展开并点击 `Btn_LocalePick_1` 选择 `fr-FR`。宽窄栏及 240／560 px 菜单探针均通过。
- UE-LC-05：编辑预览 `fr-FR`，Play `en-US`、运行 `zh-CN`、Stop 恢复 `fr-FR`；脏状态保留，Undo/Redo `[0,0]`。
- 原始报告 `G:/work/github/MEgine/tmp/docs-artifacts/task_ee75df7a/a00cbf1/editor/editor_localization.json`，SHA-256 `9587318376b9408b68e698a9d7a5677f153efff9e781f6c6238314005dcef9f8`。同目录原帧：`editor_missing_project_order.png` SHA-256 `c0de28639dbcbf27a5872b4f7fca6fe819503a88655f363dabea98b6887700a2`；`editor_missing_specified_table.png` SHA-256 `994b2739a3122ecd41170ba278c66b27505aa003e4c9d67ec3fc662048a6e801`；`editor_scene_locale_menu.png` SHA-256 `fcd3104b81eaf394384e6c5741f5c545eebff65b1f16e49f9b00d9b7d69ea00f`。可交 task_95567b32 使用同一 Editor 复审。
