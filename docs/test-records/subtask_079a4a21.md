# subtask_079a4a21 · 2D 粒子拖尾 Scene 预览与无头复放

## 变更路径

- `crates/me-editor/src/particle_preview*.rs`、`crates/me-editor/src/particle_preview_ui/layout.rs` 与 `crates/me-editor/src/canvas_preview.rs`。Scene 从完成快照读取拖尾历史和会话统计，交给共享渲染入口，沿用 Scene 播控、寻址序号和顶栏运行挂起机制。
- `crates/me-editor/src/headless_particles_2d.rs`、`crates/me-editor/src/headless_particles_2d/narrow.rs` 与 `crates/me-editor/src/headless_particles_2d/narrow/pt2*`。两个现有入口均支持 `--pt2` 定向复放。记录适配器、Editor SHA-256、逻辑宽度、命中矩形、焦点、历史深度和帧统计。

## 单任务检查

| 命令 | 实际结果 | 退出码 |
| --- | --- | --- |
| `git diff --check` | 通过 | 0 |
| `rustfmt --edition 2024 --config skip_children=true --emit stdout <本任务 Rust 文件>` | 11 个文件通过语法解析 | 0 |
| `git merge-tree --write-tree 1c892b7 8141496` | 与共享渲染提交的合入预检通过 | 0 |
| `cargo check -p me-editor --tests --message-format=short` | 检查到 `me-editor` 后报 21 个接口错误。隔离候选缺少渲染和 Inspector 提交，编译器使用的 `me-vfx` 接口也缺少本工作树已有的拖尾定义 | 1 |

快检记录位于 `tmp/docs-artifacts/subtask_079a4a21/`。其中 `static-check.txt` 的 SHA-256 为 `73355A49FCE2ACE0109C4E5617D9F0C1F787EB6F9438FCF8CA946547BF959FBF`。同目录有 `render-merge-precheck.txt` 和 `cargo-check-excerpt.txt`。

## 合入批次

共享渲染与 Inspector 依赖分别由 `subtask_a6a4eb75` 和 `subtask_5656f01d` 交付。类型检查、定向测试和离屏复放在同一集成候选执行。运行产物记录实际候选提交和进程退出码。本次定向测试和离屏复放未执行。

```powershell
$env:MENGINE_BUILD_ID = git rev-parse HEAD
cargo check -p me-editor --tests --message-format=short
cargo test -q -p me-editor pt2_seek_keeps_frame_seed_history_and_stats_until_latest_publication
cargo run -q -p me-editor -- --nographics --verify-particles-2d tmp/docs-artifacts/subtask_079a4a21/editor --pt2
cargo run -q -p me-editor -- --nographics --verify-particles-2d-narrow tmp/docs-artifacts/subtask_079a4a21/narrow --pt2
```

- PT2-U01～U05。记录 360/200 px Inspector 路由、200 px Scene 播控、编辑事务、启停、暂停与重放、Stop 恢复及 RON/BIN 重开。补验非法键与 Apply Repair、旧 RON/BIN、Reset 和 Prefab 覆盖往返。
- PT2-U06。复放入口检查 65,536 点满额、继续滚动和 65,537 点净增长拒绝。批次补验 3 点预算的 F1～F4、死亡、环形替换和碰撞致死探针。
- PT2-U07。复放入口检查 F4 的排序、混合与色带/Quad 提交顺序。QA 在同一候选的 Editor／Player 运行 PT2-01～07 正交固定步像素对照，包含黑底、透明目标 Alpha 和 Sprite 遮盖。按上游规格记录适配器及原始像素证据。

输出目录为 `tmp/docs-artifacts/subtask_079a4a21/`。各复放目录的 `summary.json` 记录每项结果和离屏帧指纹。
