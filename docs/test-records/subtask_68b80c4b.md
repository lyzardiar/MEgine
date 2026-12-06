# Sprite 双骨 IK 作者端无头回放

任务 `subtask_68b80c4b`。候选以本记录所在提交为准。

- `crates/me-editor/src/headless_ik_2d.rs` 保留固定步 `geometry.json` 及帧文件名，追加作者端结果，并清理每次运行创建的夹具工程。
- `crates/me-editor/src/headless_ik_2d/replay.rs` 复用离屏编辑器的 UI 树、指针、滚轮、修饰键和键盘入口。每个检查使用独立的编辑器状态及共享的无头 GPU，逐项写入 `authoring.txt`。失败时 CLI 非零退出。
- `gestures.rs` 覆盖 IK-UE-03～05、09 的旋转和位移吸附、重叠命中、松手合并事务、Escape／失焦／Play／撤销／重做／保存／切出 2D 的回滚。
- `lifecycle.rs` 覆盖 IK-UE-08～09、11 的 K5 同帧删除回退、重复跨代际重连、失活和克隆、Timeline Delete、Play／Pause／Step／Stop 及 Game Gizmos 隔离。
- `inspector.rs` 覆盖 IK-UE-01、12 的添加组件防重、关节绑定、建点绑定原子事务、保存重开、200 px 控件几何和输入焦点隔离。

## 本分支快速检查

| 命令 | 实际结果 |
| --- | --- |
| `cargo check -q -p me-editor --message-format=short` | 退出 0。使用共享 `target/`，仅报告既有告警。 |
| `python scripts/check-arch.py` | 退出 0，26 个 crate，45 条软告警。脚本当前仅对超过 1000 行报错。 |
| `[IO.File]::ReadAllLines((Resolve-Path crates/me-editor/src/controls.rs)).Count` | 1000 行，未满足 IK-UE-12 的 `< 1000` 行要求。 |
| `npm run check:asset-meta` | 退出 0，141 项资产，缺失／未跟踪／错误均为 0。 |
| `rustfmt --edition 2024 --emit stdout crates/me-editor/src/headless_ik_2d.rs` | 退出 0，仅解析语法并输出到标准输出。 |
| `git diff --cached --check` | 退出 0。暂存的 `docs/` 只有本任务记录。 |

## 合流后定向复跑

作者控件与 Scene 接线依赖 `task_65efc9ad`。本分支没有运行作者端 CLI。合流后在仓库根目录使用新的 run ID。

```powershell
$run = "tmp/docs-artifacts/testing-batches/sprite-ik-2d/$([DateTime]::UtcNow.ToString('yyyyMMddTHHmmssfff'))"
cargo run -p me-editor -- --nographics --verify-sprite-ik-2d $run
$LASTEXITCODE
Get-Content -LiteralPath (Join-Path $run 'authoring.txt')
```

报告按验收 ID 记录具体检查及失败原因。固定步 `geometry.json` 和 PNG 与作者报告同目录，供 `task_71518dec` 消费。双端像素对照、归档兼容和旧 Bend 回归由该任务统一执行。QA 完成取证后在 `finally` 中清理当次运行的 PNG 和 JSON，仅保留精简文本回执。
