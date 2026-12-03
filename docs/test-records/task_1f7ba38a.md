# task_1f7ba38a · 2D 拖尾共享运行时与 Player 离屏入口

## 变更与交接

- `crates/me-render/src/trail_2d.rs` 保存固定步会话历史、执行过期和预算淘汰、生成世界 XY 三角形。`TrailRuntime2D::begin_session` 和 `end_session` 供宿主 Play / Stop 调用。
- `crates/me-render/src/sorting_group.rs` 及世界抽取、Tilemap、Frame Debugger 路径共享 SortingGroup 前缀。拖尾占一个连续世界流叶项，冻结拥有抽取几何并按实际 Draw 回放。`crates/me-gpu/src/ordered_quad*`、`projected_quad.rs` 和 `draw_truncate.rs` 承载线性直通 RGBA 插值和截断。
- `crates/me-scene/src/format*`、`prefab_diff/fields.rs` 和层级、事务及插件入口接入作者字段、schema 49 与历史归档迁移。旧记录缺省 `None`。
- `crates/me-scene/src/trail_evidence.rs` 提供 `TrailEvidenceHost`、`run`、`write_report` 和 `ensure_passed`。共用场景在 `crates/me-scene/src/format/fixtures/trail-renderer-2d.ron`。Player 适配位于 `crates/me-player/src/trail_evidence.rs` 和 `main.rs`。

## 定向验证

- `cargo check -p me-player --message-format=short -q` 退出 `0`，仅报告既有证据模块的三项未使用警告。
- `git diff --check` 退出 `0`。
- `cargo test -q -p me-player trail_renderer_2d_player_offscreen -- --nocapture` 最终退出 `0`，1 个测试通过。首轮退出 `1`，四项 TR-01 灰阶探针失败。修正片元颜色插值后原命令全通过。
- 从工作树根目录执行 `& 'G:/work/github/MEgine/target/debug/me-player.exe' --verify-trail-renderer-2d tmp/docs-artifacts/trail-renderer-2d/player`，退出 `0`。报告共 17 个用例、38 项通过断言及 67 张已核对 SHA-256 的 PNG。覆盖 TR-01～07 的固定步、角点网格、像素、排序、真实 Draw 截断与冻结隔离，以及 TR-08 旧 RON 和 v40 二进制缺省 `None`。
- 子案为 `TR-01.alpha`、`TR-01.multi_step`、`TR-01.parent`、`TR-02.acute`、`TR-02.reversal`、`TR-03.threshold`、`TR-04.same_step`、`TR-06.disabled_group` 和 `TR-06.same_entity`。
- 本地证据为 `tmp/docs-artifacts/trail-renderer-2d/player/report.json`，SHA-256 为 `9498107d8f19cd829c869c638a28857afc746fdb2f42260200ad99553e6f12fc`。PNG 通过报告中的相对路径引用。

## 待批次验证

- 在集成候选执行 Editor Game／Player 独立 CLI 对账，核对旧场景逐像素与 Draw 顺序，覆盖 Editor 作者操作及 Play/Pause/Step/Stop。旧归档核对选用基线 `1939b8fce482201b5e0133b40009b2a0379d5306` 中的 `assets/sprite-mask-2d/assets/scenes/Legacy.mscene.ron` 和 `assets/canvas-aspect-ratio-fitter-history/scenes/Legacy40.mscene.bin`。
- 冻结与图像回读依赖 GPU 后端的离屏支持，正式候选的运行结果以批次证据为准。
