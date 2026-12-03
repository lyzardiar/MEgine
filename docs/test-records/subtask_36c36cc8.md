# 等距 Tilemap 无头事件回放与 Editor Game

候选范围为 `crates/me-editor/src/headless_canvas/tilemap_verification.rs`、`headless_canvas/tilemap.rs`、`headless_canvas/tilemap/topologies.rs`、`headless_canvas/tilemap/topologies/{ui,spatial,frames}.rs` 和 `crates/me-editor/src/compositor.rs`。回放复用编辑器的自绘 UI 命中、菜单、指针、键盘、文档保存打开与 Game 相机栈。

## 候选运行

从仓库根目录运行。使用独立输出目录，默认夹具来自 `assets/tilemap-topologies`。单包调试可用 `--tilemap-topologies-fixture <夹具包目录>` 指定含 `scenes`、`Tiles`、`Textures` 的外部副本。

```powershell
$out = Join-Path 'tmp/docs-artifacts/testing-batches/tilemap-topologies' ([guid]::NewGuid().ToString('N'))
cargo run -q -p me-editor -- --nographics --verify-tilemap-topologies $out
```

QA 在冻结共享候选后用同一组参数运行候选 `me-editor`，或通过 `scripts/verify-isometric-candidate.py --editor <editor> --player <player> --cli <cli>` 进行对账。

| 产物 | 内容 |
| --- | --- |
| `isometric-report.json` | A1 本地与 TRS 真值、Scene 游标与 LOD、窄栏、表 B 实测、归档 SHA-256、抓帧采样与上传计数。独立阶段失败也写入 `failures`，进程返回非零。 |
| `default.png`、`saved.png`、`far.png`、`north.png`、`corner.png` | Editor Game 原生 320×180 RGBA。 |
| `project/`、`cases/{saved,far,north,corner}/project/` | 原始夹具、表 B 落盘副本和三个相机位置副本。各案例对应的 `missing-page/project/` 用于 Player 缺页回退。 |
| `events/` | 控件命中、指针／键盘事件与局部离屏断言产物。 |

## 本单与批次验证

- `python scripts/check-arch.py` 退出 0。架构检查列出 36 条既有文件大小警告。
- `cargo check -p me-editor --message-format=short` 退出 0，保留 `polygon_vertices.rs` 的既有未读字段警告。
- 首轮 Debug 离屏回放退出 1。A1 和表 B 通过，实测绘制 34 格／4 块，擦除后 33 格／3 块。Esc、重复擦空、两个格式逐格重开、二次保存 SHA-256 和 `.meta` 字节检查通过。Scene 在共享斜边得到 `(0,-1)`，期望 `(0,0)`。Editor Game 首帧得到 400×225，期望 320×180。等距创建和 Inspector 控件在本工作树缺失，三档窄栏验证止于 `TileGridLayoutPickBtn`。原始日志与报告位于 `tmp/docs-artifacts/testing-batches/tilemap-topologies/subtask_36c36cc8/f0a00f02e2f1459a8bb7324a3d258f64.log` 与同名目录的 `isometric-report.json`。
- 补充改动固定证据帧渲染倍率为 1.0，并把边界测试点放在正交视口正中心。复跑沿用上述命令，并加 `--tilemap-topologies-fixture tmp/docs-artifacts/testing-batches/tilemap-topologies/subtask_36c36cc8/assets/tilemap-topologies`。本地输出目录为该任务目录下的 `debug-r2/`。
- `task_a866d6c9` 使用合入等距编辑 UI 与夹具的冻结候选执行双端 RGBA 对账、Release 验收及历史矩形回归。
