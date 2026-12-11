# subtask_a6a4eb75 · 2D 粒子拖尾共享色带与世界绘制流

## 变更与验证范围

- `crates/me-render/src/particle_2d_frame.rs` 和 `particle_2d_frame/ribbons.rs` 消费 `pt2-sim` 的 `EmitterTrails2D`。世界提取与 `prepare_preview_emitters_with_trails` 共用几何、渐变和绘制准备。预览入口接受 `(order, system, quads, simulation.trails(key))`。
- `crates/me-render/src/tilemap/pass.rs` 保持同键画家序。每粒色带先于本体 Quad，色带保持 Unlit。`crates/me-gpu/src/ordered_quad*` 和 `projected_quad.rs` 复用世界矩阵、硬件裁切和线性颜色材质，支持 Alpha 与保留目标 Alpha 的 Additive。
- `crates/me-player/src/presentation/particles.rs` 在离屏统计中为有色带的帧附加 `trail_segments`。`--frame-debug-capture` 的 `particle_2d_order` 可按 `event_id` 与实例区间关联 `quad_sources.kind`，区别 `Trail` 和本体。

## 本次快速检查

- `cargo test -q -p me-render particle_ribbon -- --nocapture` 退出 `1`。Cargo 写入共享缓存的 `version_check`、`autocfg` 和 `find-msvc-tools` 依赖文件时遇到路径不存在（OS 错误 3）。测试未启动。已通过受管队列提交 `cargo test -q -p me-render --lib particle_ribbon -- --nocapture` 重试。
- 定向测试覆盖端头、接缝、折返、退化段、宽 0、线性颜色、镜像非均匀缩放、同粒绘制顺序、跨 Sprite 排序、像素相机、被裁本体和关闭零追加提交。
- 渲染验收使用 `pt2-sim` 提交 `8cc4004` 的 5 个运行时源文件。临时覆盖的 Git blob 已逐一核对，清单位于 `tmp/docs-artifacts/subtask_a6a4eb75/pt2-sim-blobs.txt`。SHA-256 为 `C8AF3838567C4A2FE5FCEC52B7C597C5AD79B0D4C42D04BBCCCD939486A098A6`。
- `python scripts/check-arch.py`、`git diff --cached --check` 与 `git diff --cached --name-status -- docs` 退出码为 `0`。暂存区的文档变更仅含本任务记录。

## PT2-07 批次验证

按 [逐粒子拖尾规格 §4](../designs/particles-2d-trails.md#4-可重放验收) 生成同一 F4 夹具。`crates/me-render/src/particle_2d_frame/trail_tests.rs` 的 `fixture` 提供四组排序与混合配置。每组使用独立输出目录，设置 `$out` 为 `tmp/docs-artifacts/subtask_a6a4eb75/` 下的组目录，`$scene` 为两端工程内同一路径的场景。在透明底、20 px/世界单位、320×180 的 Game 相机取样。Editor 的现有固定步回放入口可打开该场景并抓取第 4 步的 Game 帧。

```powershell
me-editor --nographics --verify-particles-2d-subemitters "$out/editor.json" --project $sourceProject --scene $scene --frames 4 --headless-capture "$out/editor-f4.png"
me-player --project $cookedProject --scene $scene --width 320 --height 180 --frames 4 --headless-capture "$out/player-f4.png"
```

对比两端 `(169,90)` 的 RGB，Alpha 两顺序分别取 `(137,188,0)` 与 `(188,137,0)`，Additive 两顺序均取 `(188,188,0)`，容差每通道 1。用透明底检查 Additive Alpha 为 0。Player 可附加 `--frame-debug-capture <目录> --replay-step 4` 核对 `trail_segments=5`、2 个 Quad 及逐粒子绘制顺序。另用同一场景的相邻排序层 Sprite 检查覆盖。

Editor 独立预览调用方、作者持久化及实际 Editor/Player 可执行端对照在集成批次执行。
