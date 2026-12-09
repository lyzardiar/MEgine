# subtask_89821fa1 Canvas EventTrigger 固定 Cook 夹具

## 交付

- `assets/canvas-event-trigger/meproject.ron` 启用 12 个 schema 66 场景。场景集中于 `assets/canvas-event-trigger/assets/scenes/`，5 个 JS 接收脚本和 F0 动画事件资产位于同一项目的 `assets/scripts/`、`assets/animations/`。19 个资产均有独立 GUID 和配对侧车。
- `scripts/canvas-event-trigger/cook-fixture-map.json` 来源为 `7e66f5c:scripts/canvas-event-trigger/scenarios.json`。含 28 个 case、24 个数字槽位／方法映射、Editor／Player／作者入口、Cook 输出路径及作者／历史来源。已通过 `agentcrew/subtask_89821fa1` 的 `954a88e` 向 `task_53496679` 提供初版映射，静态夹具见 `86fe3f8`，F0 故障接线见 `c88afae`。
- ET-05 已故障场景通过 S2 的 F0 动画事件 `onPrimeFault` 置故障。首次抛错场景通过 S2 的 `onPointerClick` 抛错。ET-07 指定 C（104）为默认焦点，ET-08 从 BMask 左界 80、左内边距 20 开始。

## 本单检查

原始证据目录为 `tmp/docs-artifacts/subtask_89821fa1/`，小型回执同步到主工作区同名目录。加载使用该目录中的隔离项目副本。

| 命令 | 退出码 | 实际结果 |
| --- | ---: | --- |
| `npm run check:asset-meta` | 0 | 暂存区门禁零缺失、零错误。 |
| `python tmp/docs-artifacts/subtask_89821fa1/check-fixtures.py --static` | 0 | 28 个 QA case 与源清单一致，24 个绑定、19 对资产和 12 个 manifest 场景核对通过。 |
| `python tmp/docs-artifacts/subtask_89821fa1/check-fixtures.py "$env:CARGO_TARGET_DIR/release/me-editor.exe"` | 0 | 复用已有 Editor 执行 12 个 `--nographics --verify-canvas-event-trigger` 定向加载，12 个均退出 0。挡板打开时零回调，关闭时 B 槽依次为 21、24、23。ET-05 七个变体的 S2 结果和后续 S3 成功均通过断言，ET-07 首帧 C 槽 34 成功。 |
| `git diff --cached --check` | 0 | 暂存文件格式检查通过。 |

共享 Debug Editor 初次定向加载退出 1，拒绝 schema 66。复用可读取 schema 66 的现有 Editor 后取消尚未取得受管队列锁的重复 Debug 构建，排队命令退出 -1。本单未执行 Release 构建。实测 Editor SHA-256 为 `61ec6389292bc9d2e3486287ac58ac3210c221c6953e4b002becf81aee37711a`，`summary.json` SHA-256 为 `a0cc41324eeca9898dfa4aab5b634446fd2debda7560973061ff4f58d9b549f6`。

## 下游验证

- 作者／历史分片就绪后，在各自隔离项目中接入映射的 ET-06 saved、missing、replaced 和 `ET-06-legacy.mscene.{ron,bin}`，再做生产 Cook 与双端对账。历史 RON 和原始历史 BIN 的生产构建应各自显式选择输入，避免同名输出覆盖。
- 当前作者 CLI 的完整事务入口 `me-editor.exe --nographics --verify-canvas-event-trigger-authoring <out>` 在实现中自建场景，保存 `project/assets/ET-06.mscene.ron` 及 `project/assets/ET-06-missing.mscene.ron`，缺少独立 replaced 产物。指定 `--project`、`--scene` 时走 Inspector 采证入口。可在 `crates/me-editor/src/headless_canvas/event_trigger.rs` 和 `crates/me-editor/src/headless_canvas_event_trigger_authoring.rs` 复核。生成链需要接通本单固定源场景及约定的三个输出，再作 ET-06 验收。本单范围为资产、映射和定向加载，生产 Cook、历史载荷和 28 例完整双端回放由批次验证。
