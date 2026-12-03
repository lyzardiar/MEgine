# task_8ed23bd5 RuleTile RV-05 同会话 Inspector 抓帧

`crates/me-editor/src/headless_canvas/rule_tile_variant/rv05.rs` 延用 subtask_89ca741f 的隔离夹具及真实删除／恢复流程。先取合法 Game 对照，再通过原有 Project 选中 V 并把 Inspector 调到 200 px。删除 A 与 sidecar 后获取 Game 与 880×640 整窗，恢复原字节和原 GUID 后再取一对。按 `docs/designs/tilemap-rule-tile-variant-ue.md` §1～3 的 RV-UE-02 核对原路径、GUID、断链提示和修复按钮的可见性。每态先发布一次固定步，整窗取证完成后核对资产代次与固定步。

| 阶段 | 发布代次 | 发布／抓帧后固定步 | 存活碰撞块（修订） | 与 `fff4dcb` Game 帧最大 RGBA 通道差 |
| --- | ---: | --- | --- | ---: |
| 合法对照 | 2 | 1／1 | 2（1／2） | 0 |
| 真实删除 | 3 | 2／2 | 0 | 0 |
| 原样恢复 | 4 | 3／3 | 2（3／4） | 0 |

删除帧显示 `Missing base` 和文件或 sidecar 缺失原因，保留 A 的原路径和 GUID，可更换基础，定位禁用。恢复帧的断链提示消失，定位可用。两张 Inspector 原帧解码、尺寸与文件 BLAKE3 核对均通过。对账还核对了夹具输入、Game RGBA 哈希、采样格和碰撞块数据。

## 定向命令与结果

在任务工作树执行下列命令。复跑使用新的输出目录。

```powershell
$proof = 'G:/work/github/MEgine/tmp/docs-artifacts/tilemap-rule-tile-variant/task_8ed23bd5'
$run = "$proof/run-01"
cargo build --release --locked --offline --message-format=short -p me-editor
& "$proof/me-editor.exe" --nographics --verify-rule-tile-variant $run --rule-tile-variant-project assets/tilemap-rule-tile-variant --rule-tile-variant-rv05-only
python -B "$proof/audit.py" $proof $run
```

- 构建、无头回放和独立对账均退出 `0`，RV-05 为 `1 通过／0 失败`。`git diff --cached --check` 退出 `0`。
- 构建使用共享 `target/`，基于 `cd5bba549d58f7a148eb836781a68995ccc68ae4` 加本单 Rust 变更，构建源码树 `bf20f46bd85ed484421970f1b93e4cd11873169b`。`me-editor.exe` 是该次构建的冻结副本，SHA-256 `5e4328b35b876f7d418859ccf849917c3b0fe274aa861bb69d3de170cc67366c`，BLAKE3 `84fff6ec5313f6432756d2a9f6f4b087d2ee8ba9b3ccabadc2056981890e7a47`。
- 构建日志保留 `polygon_vertices.rs` 的未读字段告警。运行日志记录系统字体 `mstmc.ttf` 解析告警，以及删除阶段预期的 RuleTile 缺失诊断。验证范围为 Release Editor 的 RV-05，视觉签收交 `task_07bf0626`，完整功能和发布批次沿前序回执。

## 交 task_07bf0626

原件均在 `$proof`。`handoff-task_07bf0626.json` 指向冻结 Editor、命令、退出码、对账和同会话原帧，SHA-256 `b584bfb9da8d81d29142e1b3f948f0f93bb5a7661d3a9e33f09f66742e043661`。`run-01/editor-authoring.json` SHA-256 `95cfe8649db93f8fc45b3a66e2b65f42969c4906196d3faf810c88e48e1bd674`。`build.json`、`build.log`、`run-01/command.json`、`run-01/editor.log` 和 `run-01/audit.log` 留存原始过程。

原帧目录为 `run-01/editor-authoring-81464-1796291506535515800/RV-05/`。

| Inspector 原帧 | 同态 Game 原帧 | Inspector SHA-256 |
| --- | --- | --- |
| `missing-base-deleted-editor.png` | `missing-base-deleted-game.png` | `b66a00533246048b3c2156cac14a051dde9b7dcc46335fe6813b1e99305d5a7a` |
| `missing-base-restored-editor.png` | `missing-base-restored-game.png` | `cb33c2ccf0994fd090e360b50b77f5cedfe8e6d710a8e326518ce758302adfe6` |
