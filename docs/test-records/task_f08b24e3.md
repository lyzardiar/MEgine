# task_f08b24e3 · Canvas 本地化共享 Release 作者入口补验

作者入口九组通过，200 px Inspector 逐节点门禁通过。Editor 的 UE-LC-01～06 和 LC-01～08 同轮通过，允许 task_95567b32 复用原件进行视觉复审。依据 [Canvas 本地化 UE](../designs/canvas-localization-ue.md) §6.2 和 `task_95567b32@19392cbe3bc20803b53834604e630835f06d06f0` 的作者缺口清单。

## 候选与输入

- 源码 `10e6bc7eb3ab69a50055fc47a8b57a9e7c9176d6`，tree `4128d5d09b65aa0e3a6b753d72b7aac36c39d5fd`。包含上游 `9987e709b6a76b6278940f90f99c4789de251349` 和合入提交 `ff1a117a5577a06e1f8d18cc923920709ac7dc2d`，祖先检查退出 0。
- 启动时远端主干与工作树一致。未找到匹配冻结产物，使用共享 `target/` 缓存构建 Windows x64 MSVC Release、默认 features、locked/offline Editor。构建期间后续主干 `d3020d0` 变更为开放边缘碰撞体探针及其记录，保留启动时锁定的候选。
- 主工作区 `tmp/shared-release-candidates/10e6bc7/candidate.json` SHA-256 为 `6a818412136ec337397a5667efaeacff9798ba418fd8bda1e95438c17aa13096`。同目录 `me-editor.exe` SHA-256 为 `c314e6569f3f2b10c0d318f85f4c811c3755fc3566001f8bc78c5dad1ed8ee27`，回放前重新校验一致。
- 构建读任务工作树，回放从主工作区根启动，满足探针要求的 `tmp/docs-artifacts/` 路径约束。两处 `assets/canvas-localization/` Git tree 均为 `9099127b7f419b1866d59abec04ad1e44ede8319`，主工作区该目录无 Git 差异，探针复制夹具后写入隔离目录。检查了 `crates/me-editor/src/headless_localization.rs`、`crates/me-editor/src/headless_localization_routes.rs` 与 `crates/me-editor/src/headless_localization_workspace.rs`。

## 逐项结果

| 验收项 | 实测 |
| --- | --- |
| Project 两处创建 | `[+] > Localization` 和资产行右键 `Create > Localization` 都经实际鼠标路由点击 `String Table`。在 `assets/tables/` 依次创建 `NewStringTable.loctable.ron` 与 `NewStringTable 1.loctable.ron`，配对 `.meta`、独立 GUID、自动选中和内联重命名通过。 |
| Project F2 | `UiQuest` 输入无后缀名称，落盘为 `UiQuestRenamed.loctable.ron`。旧资源及其 sidecar 路径消失，新文件及 sidecar 与旧字节一致。GUID `9b50e314-2d11-58a9-a4c0-18f73d22b503` 保持，已有绑定即时解析至新路径的 `hud.btn_confirm` #1。 |
| InputField | 导览选中占位符 #62。正文误绑定迁移与一次 Ctrl+Z 后，正文和占位符绑定逐值还原，撤销／重做深度 `[0,0] → [1,0] → [0,1]`。 |
| L1～L4 | L1 到 `UiQuest` #1 `hud.btn_confirm`；L2、L3 聚焦同一词条的 `zh-TW`、`fr-CA` 单元格；L4 在 Edit 模式聚焦 #4 `status.server` 的 `fr-FR` 单元格。L2 Chain Settings 落到 `zh-TW → zh-CN` 的回退链区。 |
| Project Settings 四态 | 四个徽章的文案、颜色和有面积的节点均匹配。旧工程打开／关闭零写盘，初始化后一次撤销删除配置。已保存态修改／Undo／Redo 的磁盘、目录及下一帧 UI 分别同步至 `fr-FR → en-US → fr-FR`。环路两条边描红，磁盘字节及目录修订保持。损坏态显示 `1:18`，禁用常规写控件，Reload 保留原字节，Reset 恢复默认值。抽查环路和隔离态原帧。 |
| 200 px Inspector | 11 组几何报告均确认栏宽 200 px。90 条按钮矩形均高 23 px，达到 22 px 门槛。Float 值框 `[700,331,80,24]` 和精度框 `[784,331,80,24]` 均可命中，宽度达到 56 px 门槛，间隔 4 px。§5.2 像素算式中的 124／56 px 与实际 80／80 px 有差异，已保留实测矩形供视觉复审。 |

## 复现与原件

主工作区证据根为 `tmp/docs-artifacts/task_f08b24e3/10e6bc7/`。在候选任务工作树根重放构建封装，冻结产物匹配时直接校验并复用。

```powershell
$Root = 'G:/work/github/MEgine'
$Evidence = "$Root/tmp/docs-artifacts/task_f08b24e3/10e6bc7"
crew-build -- python -B "$Evidence/freeze-release.py"
python -B "$Evidence/replay-audit.py" --audit-only
```

构建封装调用 `cargo build --release --locked --offline -p me-editor --bin me-editor --message-format=short`。在主工作区根复跑 Editor，输出路径使用新的证据子目录。

```powershell
& './tmp/shared-release-candidates/10e6bc7/me-editor.exe' --nographics --verify-localization 'tmp/docs-artifacts/task_f08b24e3/10e6bc7/editor-rerun'
```

- 构建退出 0，日志为 `release-build.log`，退出码为 `release-build.exit`。首轮回放从任务工作树提交绝对输出路径，被探针目录校验拒绝并退出 1，原始日志见 `initial-editor.log`。切换回放工作目录后用同一二进制完成验证。
- 正式回放和独立审计均退出 0，`failures=[]`。原始报告 `editor/editor_localization.json` SHA-256 为 `a7dc12fc9348a779354e393132f7429e682a081513f817702c9be7d61bdca5f6`。命令输出与退出码见 `editor.log`、`editor.exit`、`audit.log` 和 `audit.exit`。
- `editor/` 中保留 32 张 PNG，其中 21 张为 880×640 作者入口及设置原帧，涵盖 `author_project_*`、`author_input_*`、`author_trace_*`、`author_float.png` 和 `author_settings_*`。`audit.json` 记录候选、命令、原始报告与 21 张原帧的 SHA-256，摘要 SHA-256 为 `c6f457c7f3dd9aa9bb1162af24273cc87f8309d5ba47e73534dde21635da607d`。
- 本单验证 Editor 作者入口及其内置门禁。Player 与 Cook 沿用各自批次的回执。提交范围为本任务分片记录。
