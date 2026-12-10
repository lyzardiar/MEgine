# CD2 双端 47 对回放（task_7bdceb95）

## 实现范围

- `crates/me-physics/src/world2d/collider_distance2d/replay.rs` 复用 CD2-01～12 的独立解析真值。逐对记录用例、变体、发布阶段、固定步索引、有效性、重叠、见证点、法线和有符号距离。重复查询前后比较刚体和碰撞体的数量、位姿、休眠状态以及碰撞、触发事件队列。另有 10 条登记检查。
- `crates/me-scene/src/collider_distance_2d_probe.rs` 共用无头参数与 JSON 回执。`crates/me-editor/src/headless_physics_queries_2d.rs` 打开源场景，从 Play 第 0 帧开始并走编辑器固定步。`crates/me-player/src/collider_distance_2d_replay.rs` 验证 Cook 启动目录和二进制场景，走 Player 启动及固定步。两端验证失败均返回非零退出码。
- `assets/physics-2d-collider-distance/` 提供 CD2-07 的场景和刚体。其余场景由共同夹具在已启动的应用中构造，并在各场景之间清理实体、重置物理发布。CD2-11 同时保留两个物理世界，对具有相同实体键和槽位、不同会话的引用执行查询。祖先用例保持两级父子链接，通过切换祖父节点的活动状态执行撤下和恢复。

## 快速验证

证据目录为主工作区 `G:/work/github/MEgine/tmp/docs-artifacts/task_7bdceb95/`。

| 命令 | 实际结果 | 退出码 | 证据 |
| --- | --- | ---: | --- |
| `rustfmt --edition 2024 --config skip_children=true --emit stdout <改动文件>` | 9 个 Rust 文件通过语法解析 | 0 | 本任务命令回执 |
| `npm run check:asset-meta` | 检查通过，缺失 0、未跟踪 0、错误 0 | 0 | `asset-meta.log` |
| `git diff --cached --check` | 暂存差异检查通过 | 0 | 本任务命令回执 |
| `cargo check --locked --offline -p me-editor --message-format=short` | 首轮依赖产物缺少 `collider_distance_replay` 导出，报 E0432 | 101 | `check-editor.log` |
| `cargo test --locked --offline -q -p me-scene --lib collider_distance_2d_source_and_binary_replay -- --nocapture --test-threads=1` | 首轮快照辅助函数的 `impl Trait` 生命周期捕获错误。已改用独立函数 | 101 | `scene-matrix.log` |

## 待批次验证

由 `task_b0300635` 使用同源冻结候选执行。命令从仓库根目录运行，`$candidate` 指向冻结候选，`$evidence` 指向本批证据目录。

```powershell
$fixture = (Resolve-Path assets/physics-2d-collider-distance).Path
$cooked = Join-Path $evidence 'cooked-cd2-matrix'
crew-build -- "$candidate/me-cli.exe" build $fixture --target windows --out $cooked
& "$candidate/me-editor.exe" --nographics --verify-physics-2d-collider-distance "$evidence/editor" --collider-distance-project $fixture
& "$cooked/me-player.exe" --nographics --verify-physics-2d-collider-distance "$evidence/player" --collider-distance-project $cooked
```

两份 `collider-distance-2d.json` 的 `side` 分别为 `editor-play` 和 `cooked-player`。两端各应有 47 对（35 有效、12 无效、7 重叠）、10 条登记检查、0 条错误。对照 `samples` 和 `registrations`，记录两端实际退出码和报告指纹。Cook 包内的 Player 须与冻结候选指纹一致。
