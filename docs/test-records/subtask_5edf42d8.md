# subtask_5edf42d8｜CapsuleCast2D 无头探针与对账

- `crates/me-scene/src/capsule_cast_2d_probe.rs` 在 F0 和固定步 1～3 采集脚本回执，核对日志来源、帧号、60 Hz 步长、实际物理步数及 CC-01～08 顺序。在活动世界将命中句柄解析为实体名和场景 `stable_id`。报告保存有序样本和诊断。
- `crates/me-editor/src/headless_capsule_cast_2d.rs` 驱动源项目 Play 和逐步推进，在编辑器控制台消费日志前读取探针回执。`crates/me-player/src/capsule_cast_2d_replay.rs` 要求 Cook 清单把指定的源场景映射到 `.mscene.bin`，通过正式 Player 启动和脚本会话重放。接线见两个程序的 `main.rs`、Player 的 `args.rs` 及 `me-scene/src/lib.rs`。
- `scripts/verify-physics-2d-capsule-cast.py` 比较两个 `capsule-cast-2d.json`。阶段、用例及样本顺序、实体名、稳定 ID、传感器标志和空命中精确匹配。正距离数值按规格容差比较，零距离向量精确比较，CC-07 的 `global-tolerance-window` 距离另用 `2^-22`。

## 本次定向检查

- `cargo check -q -p me-editor -p me-player --message-format=short` 使用受管共享 `target/`，退出 0。输出 8 条既有警告，均位于本单未修改的源文件。
- `python tmp/docs-artifacts/subtask_5edf42d8/check-reconciliation.py` 退出 0。两个正例通过，22 个异常回执均按预期退出 1。日志 `tmp/docs-artifacts/subtask_5edf42d8/reconciliation.log` 的 SHA-256 为 `d6c17c38873400cfa194e62859c110952413ff993e2e2285da36407dbffd2366`。这些回执由合成数据生成。
- `python scripts/check-arch.py` 退出 0，共检查 26 个 crate，49 条既有文件行数告警。`git diff --check` 退出 0。

## 冻结候选复跑

由下游 QA 在包含探针、查询实现及夹具的同一集成提交运行。以下从仓库根目录执行，替换候选短 SHA 和输出任务 ID。Player 运行时使用隔离的 Cook 输出，QA 一并记录候选、夹具、Cook 包和两端回执指纹。

```powershell
$candidate = 'tmp/shared-release-candidates/<shortSha>'
$out = 'tmp/docs-artifacts/<验收任务ID>'
$source = 'assets/physics-2d-capsule-cast'
$cook = Join-Path $out 'cooked'
$editor = Join-Path $candidate 'me-editor.exe'
$player = Join-Path $candidate 'me-player.exe'
$cli = Join-Path $candidate 'me-cli.exe'
& $editor --nographics --verify-physics-2d-capsule-cast (Join-Path $out 'editor') --capsule-cast-project $source
crew-build -- $cli build $source --target windows --out $cook
& $player --nographics --verify-physics-2d-capsule-cast (Join-Path $out 'player') --capsule-cast-project $cook
python scripts/verify-physics-2d-capsule-cast.py (Join-Path $out 'editor/capsule-cast-2d.json') (Join-Path $out 'player/capsule-cast-2d.json')
```

待测范围包括冻结 Release 的源项目及正式 Cook 双端执行、32 条脚本用例回执对账和同批查询回归。
