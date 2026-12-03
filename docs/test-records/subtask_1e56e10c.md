# subtask_1e56e10c · Scene 等距网格与画笔

- 规格核对覆盖 `docs/designs/tilemap-grid-topologies-ue.md` §3–5 和 `docs/designs/tilemap-grid-topologies.md` §2、§6 表 B。
- Scene 改动在 `crates/me-editor/src/` 的 `tile_brush.rs`、`tile_brush_overlay.rs`、`tile_brush_toolbar.rs`、`tile_palette.rs`、`rect_tool.rs` 与 `tile_brush_tests.rs`。画笔复用射线拾取和晶格多边形，Box Fill 可在整数闭区间内缩回、取消或以一笔事务提交。合并后沿用父分支的 16,384 格单笔上限，超限反馈支持缩回，超限释放不会写入场景。
- 预览接线在 `crates/me-render/src/tilemap.rs`、`crates/me-render/src/tilemap/bands.rs` 和 `crates/me-render/src/tilemap/pass.rs`。Scene 临时等距预览与目标层的已放置瓦片使用同一画家序，包含空层预览及擦除遮罩。
- `git diff --check` 与 `git diff --cached --check` 退出码 0。合并后 `python scripts/check-arch.py` 退出码 0，检查 25 个 crate，报告 37 条文件行数软警告。
- `cargo test -q -p me-editor controls::tile_brush::tests:: -- --test-threads=1` 复跑退出码 0，13 通过、0 失败、300 筛选，测试执行 2.35 秒。首轮 E0433 已通过改用 `me_gpu::wgpu` 修复。
- 实测等距 `(-17,-1) → (16,-1)` 为 34 格／4 块，单次撤销清空、重做恢复。擦除末格后为 33 格／3 块，重复擦空与 Esc 均未新增历史或脏标。窄栏从 Scene 菜单激活 Box Fill，实际鼠标拖动预览 16 格、缩回 9 格，取消不写入，提交可单次撤销。
- 网格检查覆盖细格线阈值和 Grid 开关，Pick 保留四边地面框并按地面取样。64 × 64 离屏测试中心像素验证前排覆盖等距预览，遮罩隐藏前排后预览可见，空层也显示预览。
- 合入父分支 `agentcrew/task_fe522d9c` 的 `a0fb0c7d43b88011279890c91211fd132f689ea2`，解决画笔、叠加层、工具条和 Palette 四处冲突。Scene 与 Palette 共用工具语义、层路径与拓扑徽标，保留等距预览的运行时画家序及 Box Fill 采集的事务原值。
- 合并后首轮定向测试退出码 1，编译报告 E0433 和 E0597。补齐 `tile_palette_ui.rs` 图标别名、`tile_palette_tests.rs` 的 `ViewportTab` 导入，并为窄栏路径测量闭包标注 `&str` 参数。
- 第二轮退出码 1，共享 `target` 写入 `unicode-ident` 依赖文件时遇到 Windows 路径不存在（os error 3），测试尚未启动。
- 第三轮退出码 1，共享 `target` 中 `num-complex`、`safe_arch` 的 `.d` 输出路径和 `futures_core`、`wgpu-hal` 依赖的 `.rmeta` 缺失，仍未进入测试执行。三轮均用 `cargo test -q -p me-editor --bin me-editor -- controls::tile_brush::tests:: tile_palette_isometric_creation_target_and_recovery --test-threads=1`。修复共享构建缓存后按此命令复验合并候选。
- 集成批次验证 Scene 与 Player 双端、实际素材和分辨率矩阵、表 B 保存重开。当前提交没有截图或其他本地产物。
