# subtask_1e56e10c · Scene 等距网格与画笔

- 规格核对覆盖 `docs/designs/tilemap-grid-topologies-ue.md` §3–5 和 `docs/designs/tilemap-grid-topologies.md` §2、§6 表 B。
- Scene 改动在 `crates/me-editor/src/` 的 `tile_brush.rs`、`tile_brush_overlay.rs`、`tile_brush_toolbar.rs`、`tile_palette.rs`、`rect_tool.rs` 与 `tile_brush_tests.rs`。画笔复用射线拾取和晶格多边形，Box Fill 可在整数闭区间内缩回、取消或以一笔事务提交。单笔上限为 65,536 格，超限反馈支持缩回，超限释放不会写入场景。
- 预览接线在 `crates/me-render/src/tilemap.rs`、`crates/me-render/src/tilemap/bands.rs` 和 `crates/me-render/src/tilemap/pass.rs`。Scene 临时等距预览与目标层的已放置瓦片使用同一画家序，包含空层预览及擦除遮罩。
- `git diff --check` 退出码 0。`python scripts/check-arch.py` 退出码 0，检查 25 个 crate，报告 36 条文件行数警告。
- `cargo test -q -p me-editor controls::tile_brush::tests:: -- --test-threads=1` 复跑退出码 0，13 通过、0 失败、300 筛选，测试执行 2.35 秒。首轮 E0433 已通过改用 `me_gpu::wgpu` 修复。
- 实测等距 `(-17,-1) → (16,-1)` 为 34 格／4 块，单次撤销清空、重做恢复。擦除末格后为 33 格／3 块，重复擦空与 Esc 均未新增历史或脏标。窄栏从 Scene 菜单激活 Box Fill，实际鼠标拖动预览 16 格、缩回 9 格，取消不写入，提交可单次撤销。
- 网格检查覆盖细格线阈值和 Grid 开关，Pick 保留四边地面框并按地面取样。64 × 64 离屏测试中心像素验证前排覆盖等距预览，遮罩隐藏前排后预览可见，空层也显示预览。
- 集成批次验证 Scene 与 Player 双端、实际素材和分辨率矩阵、表 B 保存重开。当前提交没有截图或其他本地产物。
