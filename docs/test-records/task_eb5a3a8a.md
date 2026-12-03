# RuleTile 外观变体物理、断链与旧版回放

## 合入范围

- `0fbb745` 经 `6af16cf` 合入固定步探针。`crates/me-editor/src/headless_canvas/rule_tile_variant/observations.rs` 与 `observations/physics.rs` 记录计算矩形、块修订、Rapier 槽与逐格点查询。`author.rs` 用带实际碰撞的远块对照接缝擦除和一次 Undo，并在同会话验证图集换页、缺页源回退及纯外观编辑。
- `bd8c1e1` 与 `8678dc8` 经 `f8f4ca3` 合入断链探针。`crates/me-editor/src/headless_canvas/rule_tile_variant.rs` 与 `rule_tile_variant/rv05.rs` 在隔离副本中，通过同一个 Editor Game 会话捕获合法、删除 A 与 sidecar、原样恢复三阶段。报告记录输入指纹和逐格 RGBA、原 GUID、规则碰撞及 Rapier 覆盖。
- `a93c078` 经 `3939e34` 合入旧版回放修正。`crates/me-editor/src/headless_canvas/rule_tile/ui.rs` 用 Sprite Editor 滚轮路由滚入创建按钮，再通过鼠标命中、按下和松开创建资产，读取切片 ID 与 sidecar。
- 更新 `scripts/verify-rule-tile-variant.py`。QA 从作者回执读取同会话 MergedRects 证据，保留 Cook／Player 的负例与像素检查，并收录旧版 Editor 回放的命令、日志和退出码。

## 上游对照

依据 [规格 §5～6](../designs/tilemap-rule-tile-variant.md) 和 [task_00181310](task_00181310.md)。主工作区 `tmp/docs-artifacts/tilemap-rule-tile-variant/task_00181310/release-4e0b94b/` 下的碰撞审计确认旧三份回执都缺少块证据，断链审计确认旧 viewport 合法与删除帧均为洋红，旧版日志记录了按钮命中 Game View 后退出 101。

## 定向复跑

在任务工作树使用已配置的共享 Cargo 缓存和主工作区证据目录。两个回放使用同一 Debug Editor，Rust 源码提交为 `ddc3167c46cd44ff6cf0b5b1e9e33f5018bbfd16`。

```powershell
$proof = Join-Path (Split-Path $env:CARGO_TARGET_DIR) 'tmp/docs-artifacts/tilemap-rule-tile-variant/task_eb5a3a8a/debug-ddc3167'
cargo run --locked --offline --message-format=short -p me-editor -- --nographics --verify-rule-tile-variant "$proof/editor-variant" --rule-tile-variant-project assets/tilemap-rule-tile-variant
$editor = Join-Path $env:CARGO_TARGET_DIR 'debug/me-editor.exe'
& $editor --nographics --verify-rule-tile "$proof/editor-legacy-integrated"
python -B "$proof/audit.py" $proof
```

## 实测结果

- `--verify-rule-tile-variant` 退出 0，5 组通过、0 组失败。RV-02／03／04／05／06 分别记录 73／46／4／6／148 步。命令参数、退出码和主报告分别在 `editor-variant-argv.json`、`editor-variant-exit.txt`、`editor-variant/editor-authoring.json`，主报告 SHA-256 为 `b8abf4174fd6d12df591a9819bd2fdb48b9a82f74b6c82a11d319decf3f88447`。
- RV-03 初始、擦除、一次 Undo 的两块接缝修订分别为 `(-1,0) 1 → 4 → 6` 与 `(0,0) 2 → 5 → 7`，两块形状随擦除变化并由 Undo 恢复，远块 `(2,0)` 始终保持修订 3、原形状和原 Rapier 槽。
- RV-04 橙色切片实际换入新图集，移去该页后走源图回退，两个 Game 帧相对原帧的最大通道差均为 0。RV-04 和 RV-06 的接缝两块分别始终保持修订 1 和 2，矩形形状及槽一致。RV-06 的画面完成橙、青、橙、青的 Apply／Undo／Redo。
- RV-05 固定步 1／2／3 的五格记录显示，删除 A 与 sidecar 后五格变为洋红，两块实碰撞消失，逻辑 GUID 均保留。恢复后五格颜色、原始资产与 sidecar 指纹均恢复，整帧最大通道差为 0。`(0,0)` 的橙 → 洋红 → 橙对应 Rapier 点查询真 → 假 → 真，原 V GUID 为 `fee4d6fa-79f7-53b9-aa7d-a39be9fda307`。
- `--verify-rule-tile` 退出 0。真实滚轮将按钮中心由 `[147,538]` 移到 `[147,427]`，实际点击创建了 Sprite GUID `9aae0d6f-0d13-487d-9f74-0d99c4370101`、切片 ID 3 的 RuleTile 和 sidecar。旧源场景帧 SHA-256 与 4e0b94b 一致。命令与前后核验的二进制指纹见 `editor-legacy-integrated-command.json`，日志在 `editor-legacy-integrated.log`，退出码在 `editor-legacy-integrated-exit.txt`。
- 定向审计退出 0，复核了同会话碰撞状态、全部五格断链真值及旧版实际创建的资产。`audit.json` SHA-256 为 `9b01929b75a205117e9eb5354b6bdc5cef54532045763811341cd8b315981b3d`，脚本和退出码位于同目录。
- 合入的六个 Rust 回放文件逐个执行 `rustfmt --edition 2024 --config skip_children=true --emit stdout --quiet <文件>`，退出 0。
- 驱动语法和入口检查 `python -B scripts/verify-rule-tile-variant.py --help` 退出 0。载入 4e0b94b 的真实回执执行负对照也退出 0，RV-03／06 因缺真实固定步数据被拒绝，RV-04／05 因缺同会话回执被拒绝。记录位于本任务证据目录的 `driver-negative-control.log` 与 `driver-negative-control-exit.txt`。
- `git diff --cached --check` 退出 0。暂存的 `docs/` 文件为本任务记录。

## 待批次验证

QA 使用同提交 Windows x64 Release Editor／Player／CLI 运行 `scripts/verify-rule-tile-variant.py`，验证 Cook／Player 负例、缺页双端像素、重开与 RV-07 独立包。已保留旧候选回执作为对照。
