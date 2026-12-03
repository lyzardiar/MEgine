# subtask_d601872b · Editor 3D 粒子无头验收与 Game 证据

## 变更范围

- `crates/me-editor/src/main.rs` 接入 `--nographics --verify-particles-3d <out>`。
- `crates/me-editor/src/headless_particles_3d.rs` 从 `assets/particles-3d` 复制夹具并记录输入 BLAKE3，汇总 Editor 五组判据和 Game 场景结果。
- `crates/me-editor/src/headless_particles_3d/ui.rs` 通过正式编辑器输入覆盖定步播控、Scrub 替换与取消、宽窄栏命中与诊断、全局 Play／Stop、双组件切换与池隔离。重复 Scrub 比对已发布的出生序号、计数和 Scene 像素。
- `crates/me-editor/src/headless_particles_3d/ui/author.rs` 验证 Add／Remove、字段、连续拖动、Burst、曲线、事务和保存重开，提供生产 Cook 归档回读入口。
- `crates/me-editor/src/headless_particles_3d/game.rs` 通过正式 Play 固定步、Game 合成器和帧调试器，记录六个场景的粒子、相机基向量和矩阵、提交数、PNG 和附件探针。Game 计数采用 Player 报告的字段命名和稳定实体 ID。

## 复现与产物

```powershell
cargo check -p me-editor --message-format=short
$proof = 'tmp/docs-artifacts/subtask_d601872b'
cargo run -q -p me-editor -- --nographics --verify-particles-3d "$proof/editor"
```

批次使用同一冻结候选的 `$editor` 与 `$cli`。先运行 Editor 入口生成作者场景，再用正式命令 Cook 和打包。`$package` 指向 QA 的包目录。

```powershell
& $editor --nographics --verify-particles-3d "$proof/editor"
crew-build -- $cli cook "$proof/editor/project" --clean
crew-build -- $cli build "$proof/editor/project" --target windows --out $package
& $editor --nographics --verify-particles-3d "$proof/editor" --cooked-authoring $package
```

- `$proof/editor/p3d-04.json` 记录各组观察与退出结论。Cook 往返补充 `p3d-04-cook.json`。
- `$proof/editor/game-*.json`、`game-*.png` 和 `scene-preview-f*.png` 是 Game 定步／相机／帧事件、Game 与 Scene 画面证据。与 Player 回执按场景、固定步、稳定 ID 对账。
- Game 颜色探针使用既有帧调试器的 RGBA8 sRGB 预览，RGB 反解后量化到线性 RGBA8，Alpha 直接读取。深度探针记录预览值并结合帧事件检查深度写状态。原始线性附件与深度精度仍由冻结候选的 P3D-03 独立对账确认。

## 本次实际结果

| 检查 | 结果 |
| --- | --- |
| `cargo check -p me-editor --message-format=short` | 基于父分支已合入 Scene 预览的 `0f1fd83`，退出码 0，编译阶段 31.04 秒。日志 `$proof/check-candidate.log`，SHA-256 `38af62d1751bd9c7cf33aaeba737c167a4d2faeeb1614663ef1b213c17429dde`。 |
| Rust 语法解析 | 5 个本任务 Rust 文件使用 `rustfmt --edition 2024 --config skip_children=true --emit stdout` 解析，5/5，退出码 0。 |
| 暂存区完整性 | `git diff --cached --check` 退出码 0。`git diff --cached --name-status -- docs` 仅列本任务记录。 |
| P3D-04 五组、Game 六场景、生产 Cook 往返 | 未执行，暂无运行退出码或抓帧。验收需同时纳入作者提交 `ecef02f` 和视口提交 `a862c69`，本次父分支基线只纳入了 Scene 预览。合入后按上方命令批次验证并生成报告。 |
