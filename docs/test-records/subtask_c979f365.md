# subtask_c979f365：BT2D 双端对账与作者事务

- 候选：`6bf8a3eece9a5ed891de11951177e576213c6b72`，Windows x86_64 Release，清单 `G:/work/github/MEgine/tmp/shared-release-candidates/6bf8a3e/candidate.json`。Editor SHA-256 `a8f64edd664855a2fb1d142e1de52ab7c5cf250db79659e64fdbe092a19ea97f`；Player SHA-256 `f28a6fcc7df76e2969b1683fa9e26719bba9243c564310c42dda1b5115fd7607`；实测复算与清单一致。夹具、身份表、对账脚本与侧栏探针源码相对候选无差异。
- 工作目录为本任务工作树根目录。原始证据：`G:/work/github/MEgine/tmp/docs-artifacts/task_54e7af1f/directional/`。未修改业务代码。

## 固定步采集与对账

对 `BlendTree NoCenter TwoDirections MissingTracks Transition ExitCutoff Interrupt` 逐场景执行下列命令，首跑及独立复跑使用四个不同输出目录；28 次采集均退出 0。`C=G:/work/github/MEgine/tmp/shared-release-candidates/6bf8a3e`，`E=G:/work/github/MEgine/tmp/docs-artifacts/task_54e7af1f/directional`，`Scene=assets/animator-blend-tree-2d-directional/scenes/<场景>.mscene.ron`。

```powershell
& "$C/me-editor.exe" --nographics --project . --scene $Scene --verify-animator-blend-tree-2d-directional "$E/editor"
& "$C/me-player.exe" --nographics --project . --scene $Scene --animator-blend-tree-2d-directional-trace "$E/player"
# 独立复跑分别将输出目录替换为 $E/editor-repeat 和 $E/player-repeat。
python -B scripts/verify-animator-blend-tree-2d.py "$E/editor" "$E/player" --identities scripts/animator-blend-tree-2d-directional-identities.json --editor-repeat "$E/editor-repeat" --player-repeat "$E/player-repeat"
```

四组各 11 份 JSON、58 步。对账退出 0，独立真值、身份、实收事件、双端和复跑一致性通过；日志 `reconcile.log`，各进程退出码及输出分别在 `exits.txt` 和 `<端>-<场景>.log`。

## 作者事务

`& "$C/me-editor.exe" --nographics --project . --verify-animator-blend-tree-2d-directional-sidebar "$E/sidebar"` 退出 0，228 和 200 px 均执行。探针对重复方向非法提交检查错误、原方向、Undo 深度和文件字节不变；Esc 恢复，合法修改产生一笔 checkpoint，排序后焦点及 Tab 保留；Undo／Redo、保存重开、Center 清除恢复、轴交换、二维转一维及 Undo 恢复二维均通过。Play 控件只读、Pause 保留 F6、Stop 恢复作者态均通过。结果与离屏图位于 `sidebar/228/`、`sidebar/200/`，日志 `sidebar.log`。本次探针的文件字节不变断言针对重复方向非法操作；其他非法类型未由本入口逐项断言。

失败项：无。日志包含系统字体加载警告；采集与断言均正常完成。视觉走查使用同一 Editor 指纹及上述侧栏产物，属于下游范围。
