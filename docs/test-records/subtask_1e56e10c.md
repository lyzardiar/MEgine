# subtask_1e56e10c · Scene 等距网格与画笔

- 规格核对覆盖 `docs/designs/tilemap-grid-topologies-ue.md` §3–5 和 `docs/designs/tilemap-grid-topologies.md` §2、§6 表 B。
- Scene 改动在 `crates/me-editor/src/` 的 `tile_brush.rs`、`tile_brush_overlay.rs`、`tile_brush_toolbar.rs`、`tile_palette.rs`、`rect_tool.rs` 与 `tile_brush_tests.rs`。画笔复用射线拾取和晶格多边形，Box Fill 可在整数闭区间内缩回、取消或以一笔事务提交。单笔上限为 65,536 格，超限反馈支持缩回，超限释放不会写入场景。
- 预览接线在 `crates/me-render/src/tilemap.rs`、`crates/me-render/src/tilemap/bands.rs` 和 `crates/me-render/src/tilemap/pass.rs`。Scene 临时等距预览与目标层的已放置瓦片使用同一画家序，包含空层预览及擦除遮罩。
- `git diff --check` 退出码 0。`python scripts/check-arch.py` 退出码 0，检查 25 个 crate，报告 36 条文件行数警告。
- 定向命令 `cargo test -q -p me-editor controls::tile_brush::tests:: -- --test-threads=1` 首轮退出码 1，离屏用例的 `wgpu` 路径触发 E0433。已改用 `me_gpu::wgpu` 并重新提交到受管构建队列，复跑结果待补。覆盖矩形回归及等距 34 格／4 块、撤销与重做、擦除回收、Esc、地面取样、窄栏 Box Fill、网格 LOD 和离屏遮挡。
- 集成批次验证 Scene 与 Player 双端、实际素材和分辨率矩阵、表 B 保存重开。当前提交没有截图或其他本地产物。
