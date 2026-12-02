# subtask_96c4f765 · SM-06 Mixed 同会话光照与回放

## 变更与判定

- `crates/me-editor/src/headless_frame_debugger/sprite_mask_evidence.rs` 和 `crates/me-player/src/sprite_mask_evidence.rs` 分别通过 Game 与 Player 的正常固定步、提取、离屏抓帧和冻结回放入口运行 Mixed。每档创建一次会话，固定推进到 tick 2。记录 ECS World ID、接收者稳定 ID／句柄、世界矩阵和时钟。将 21 停用、22 启用后走提取刷新，核对同一 World、同一 tick 和同一变换。
- `crates/me-editor/src/headless_frame_debugger/sprite_mask_evidence/shared.rs` 增加 `--case SM-06` 并沿用默认 SM-02／05。两档各复制一个 Mixed 工程，包含原始 `Replay.tile.ron` 和侧车。
- `crates/me-editor/src/headless_frame_debugger/sprite_mask_evidence/mixed.rs` 从 `assets/sprite-mask-2d/repros/sm-truth.json` 读取 SM-06。使用实际 Draw 中的实体与实例区间、Sprite 切片、排序键和法线页。直接消费父单光照合约 `QuadSourceSpan.lightmap_slice`，按光场 pass 的目标切片统计实际硬阴影绘制。单独核对并记录 `ReplayTiles`（52）和 `ReplayParticles`（53）的实体、提交、pass、事件和实例区间。
- 各宿主核对常规帧与末步冻结回放 RGBA 零差、Lit 同位置控制 RGB 非零及逐通道差 ≤1 LSB、Lit 拒绝点和 Unlit 的 G／K。任何必需证据缺失或声称不符返回非零。每次运行保留 `report.json` 和两档 `masked.png`、`replay-last.png`、`control.png`。

## 本次检查

- `python -B scripts/generate-sprite-mask-2d-fixture.py check` 退出 0。25 个生成文件逐字节一致、7 个用例、每档 99 个探针、6144 个纹素。真值 SHA-256 为 `fbcb8cf39b438d6372104ffb12239badefce2719f04df9fe3c9d80ba1265a919`。
- `cargo check --locked --offline -p me-player --message-format=short --config profile.dev.package.me-render.opt-level=1 --config profile.dev.package.me-scene.opt-level=1 --config profile.dev.package.me-physics.opt-level=1` 退出 0，使用主工作区共享 `target/`，Cargo 报告 44.80 秒。该包同时编译共用 Mixed 驱动。
- `rustfmt --check --edition 2024 --config skip_children=true,max_width=160,use_small_heuristics=Max crates/me-editor/src/headless_frame_debugger/sprite_mask_evidence/mixed.rs` 退出 0。
- `git diff --cached --check` 与 `git diff --cached --name-status -- docs` 退出 0。暂存文档只有本记录。
- 对照前置 `mixed-recheck/` 的同尺寸 Editor／Player 冻结报告核实了 World Sprite、Canvas 和硬阴影事件的标签、法线页字段，以及 directional 光场每逻辑切片四个物理层的归属。此次分支同步了父单 `c0a113d` 中已合入的实际切片字段。

## 父单实跑

在仓库根目录将同一合流提交的候选路径赋给 `$editor` 与 `$player`，运行以下两条定向命令。每端生成两档证明，输出目录按运行唯一编号分配。

```powershell
crew-build -- $editor --nographics --verify-sprite-mask-evidence tmp/docs-artifacts/sprite-mask-2d/subtask_96c4f765/editor --case SM-06 --no-gpu-timestamps
crew-build -- $player --nographics --verify-sprite-mask-evidence tmp/docs-artifacts/sprite-mask-2d/subtask_96c4f765/player --case SM-06 --no-gpu-timestamps
```

当前任务留待主程序做同源双端原生实跑，核对两端两档的回放零差、光照和独立绘制来源。默认 SM-02／05 命令沿用 `docs/test-records/task_5d7116b4.md`。本单不重复 Release 构建和跨包回归。
