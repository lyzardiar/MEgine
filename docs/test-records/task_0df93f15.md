# task_0df93f15 · Canvas EventTrigger 固定 Cook 夹具与 ET-06 作者入口

## 交付范围

- 固定项目 `assets/canvas-event-trigger/meproject.ron` 配置 12 个当前格式场景，另随项目冻结 schema 65 的 `assets/scenes/ET-06-legacy.mscene.ron` 和 `ET-06-legacy.mscene.bin`。五个接收脚本与预故障动画位于项目的 `assets/scripts/` 和 `assets/animations/`。父任务为历史按钮引用的 `Receiver.js` 补齐 `onCanvasClick`，保留脚本 GUID 和两个旧档输入的字节。
- `scripts/canvas-event-trigger/cook-fixture-map.json` 将 `task_53496679` 的 28 个用例映射到场景、宿主、稳定实体 ID、24 个槽位／方法和生成路径。`host_input.py` 将 ET-06 同名替换翻译为同会话共享动作，Editor 和 Player 复用正式的脚本槽分配规则。
- `crates/me-editor/src/headless_canvas_event_trigger_authoring.rs` 用标准场景保存函数生成缺失副本及其独立 `.meta`，以便该场景单独作为 Cook 启动场景。三份作者输出的路径与 `inspector-authoring.json` 对齐。
- `crates/me-scene/src/format/legacy/v65.rs` 恢复 `MSCENE65` 与两种 `MSCENE66` 的声明边界，并显式初始化两种旧布局的测试数据。`crates/me-editor/src/headless_frame_debugger/camera_stack_probe/image_gradient.rs` 修正渐变验证探针闭包的可变借用。这些合流修复保留原编解码布局和功能路径。
- 已核对分片提交 `0116c53793e9d4e6b7ead1e9bc3ab23be889c0d8`、`2f478ffc45cbba28a997a1e5cdc148b7674c2790`、`79f69fdbf17952a5a09683dd7f0791ea8eb49b1e` 均是当前集成分支祖先；原定向证据见同目录 `subtask_89821fa1.md`、`subtask_7cad9147.md`、`subtask_cc35ca1d.md`。

## 父分支定向验证

原始输入、脚本和回执保存在 `tmp/docs-artifacts/task_0df93f15/`。

| 命令或操作 | 退出码 | 实际结果 |
| --- | --- | --- |
| `python -B tmp/docs-artifacts/task_0df93f15/check-fixture.py --author --traces` | 0 | 28 条映射与 `7e66f5c` 的场景清单一致，27 条宿主回放可转换，另 1 条走作者 CLI。12 个项目清单场景、24 条槽位映射、21 对资产及唯一 GUID、两个历史输入指纹、作者路径和回放计数断言均通过。 |
| `npm run check:asset-meta` | 0 | 提交完整性检查零缺失、零错误。 |
| 通过下方命令运行固定夹具的作者回放 | 0 | 保存重开顺序仍为 `3,1`。原绑定为 `101 → 201 / 3 / onPointerClick`，删除后同路径重新挂载得到槽 `46`，再次重开时原行仍显示 `Missing slot`。三份输出场景均有独立 `.meta`，Edit 回调计数为 0。 |
| 用当前 Debug Editor 按下方命令回放缺失副本、旧 RON 及原始 BIN | 0、0、0 | 缺失用例第 3、6 步各成功调用槽 1 一次，槽 3 两次 `SlotMissing`，槽 46 回调 0。两份旧档各在第 4 步记录 C 的 `BuiltInAction` 1 次，Trigger 回调 0 次。引擎日志各有 1 条 `Receiver.js#7` 的 `BuiltInAction:7`。 |
| `$env:RUST_MIN_STACK='16777216'; cargo test --locked --offline -q -p me-scene --lib format::legacy::v65:: --message-format=short` | 0 | 2 通过，0 失败。覆盖 `MSCENE65` 与两个 `MSCENE66` 分支布局。`archive.log` SHA-256 为 `fd5ce9c69c9edfa0789bb2ede92f56fa17ffcc156bf70a00a4fea089f7eb3d03`。 |
| `git merge-tree --write-tree origin/rewrite/v2 HEAD` 及 `git merge-tree --write-tree agentcrew/task_53496679 HEAD` | 0、0 | 候选 `3cde6a5` 与基线、子 QA 分支的合入预检通过。 |

集成分支的前两轮作者命令分别遇到归档声明语法错误和渐变探针闭包可变借用错误，均在编译阶段退出 `101`。归档首轮测试因两个 `MSCENE66` 测试输入依赖未实现的 `Default` 退出 `101`。修复后作者回放与归档测试复测均通过。失败日志见 `author-initial.log`、`author-gradient.log`、`archive-initial.log`。

当前 Debug Editor 的 SHA-256 为 `d25707f78bf70ed36c43361c9e625aad1a161441e0a21b3148eb17b03458e3b0`。作者报告 `author/inspector-authoring.json` 的 SHA-256 为 `68eb85c6984ec9c029d57917bf7cf9598b4025e2a35ae5ef4ee3c77c24fa1390`。事件报告 `current-missing.jsonl`、`current-legacy-ron.jsonl` 与 `current-legacy-binary.jsonl` 的 SHA-256 分别为 `3aed2a0897cc152bc250679041f1a7e195b1022c3368bea2a0562d6aa445760d`、`86190c16bd0bbc968890bc5b6b3d73e25508646a152d88b4e19394d6863b966a`、`a1696ef9355024060ed4853002d727964c16af63fbe7dbcb0f4e23c5c61e3307`。

```powershell
$out = 'tmp/docs-artifacts/task_0df93f15'
$fixture = 'assets/canvas-event-trigger'
cargo run --locked --offline -q -p me-editor -- --nographics --verify-canvas-event-trigger-authoring "$out/author" --project $fixture --scene assets/scenes/ET-06-authoring.mscene.ron
$editor = Join-Path $env:CARGO_TARGET_DIR 'debug/me-editor.exe'
& $editor --nographics --verify-canvas-event-trigger --project "$out/author/project" --scene assets/ET-06-missing.mscene.ron --canvas-event-script "$out/ET-06-missing.json" --canvas-event-trigger-report "$out/current-missing.jsonl" *> "$out/current-missing.log"
& $editor --nographics --verify-canvas-event-trigger --project $fixture --scene assets/scenes/ET-06-legacy.mscene.ron --canvas-event-script "$out/ET-06-legacy-ron.json" --canvas-event-trigger-report "$out/current-legacy-ron.jsonl" *> "$out/current-legacy-ron.log"
& $editor --nographics --verify-canvas-event-trigger --project $fixture --scene assets/scenes/ET-06-legacy.mscene.bin --canvas-event-script "$out/ET-06-legacy-binary.json" --canvas-event-trigger-report "$out/current-legacy-binary.jsonl" *> "$out/current-legacy-binary.log"
```

## QA 交接

- `task_53496679` 使用父分支最新的 `cook-fixture-map.json` 与 `host_input.py`。ET-08 转换传 `--b-mask BMask`，ET-06-missing 的第 4 步为 `{"action":"attach_replacement_slot","target_id":201,"missing_slot_id":3,"same_asset_as_slot_id":1}`。第 3、6 步各成功调用槽 1 一次，旧槽 3 两次均跳过，这是分片双端定向回放的判定。
- `task_02ea7c1c` 在同一共享候选执行生产 Cook、28 子例对账和宿主会话复验。作者 CLI 按映射运行，项目位于 `<authorOut>/project`，以 `assets/ET-06.mscene.ron` 为启动场景，Cook 后为 `assets/ET-06.mscene.bin`。对缺失副本、旧 RON、旧 BIN 分别复制映射所列项目到 `tmp/docs-artifacts/`，将各副本的 `meproject.ron` 中 `startup_scene` 设为 `isolatedCookInputs` 指定路径，`scenes` 设为 RON `None`。对每个副本各执行 `me-cli build <project> --target windows --out <cooked>`，输出目录分别命名。旧 RON 应生成当前归档，旧 BIN 的打包输入仍为原始 `MSCENE65`，对其独立核对输出指纹。
