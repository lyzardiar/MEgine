# task_c3a0222b 2D 相机凸多边形边界

## 变更范围

- `crates/me-base/src/camera_polygon_2d.rs` 提供共用轮廓校验、正交视口足迹内缩、最近点求解和最小越界求解。校验保留作者索引。
- `crates/me-scene/src/camera_follow_2d.rs` 在固定步和 Snap 写回前约束世界 XY。主屏由 `crates/me-render/src/camera_stack_2d.rs` 和 `crates/me-ui-bridge/src/canvas_screen.rs` 按实际出图尺寸生成共同的世界渲染和 Canvas 取景。多边形自身取景暂停像素参考网格。
- `crates/me-scene/src/format/` 与 `crates/me-cli/src/package_scenes.rs` 覆盖 RON、MSCENE76 和 Cook。旧二进制使用冻结布局，矩形配置与多边形作者顺序都保留。
- `crates/me-editor/src/inspector_camera_follow_2d/polygon.rs`、`camera_follow_gizmos.rs` 和 `crates/me-scene/src/camera_follow_transaction.rs` 实现 World Bounds 作者草稿、Scene 手柄、定位、显式应用、取消、撤销与重做。Game 读取已提交值。
- `scripts/verify-camera-polygon-2d.py` 调用 Editor `--verify-camera-polygon-2d` 与原生 Player `--camera-polygon-replay`。双端各记录实际出图矩形、固定步中心、最终中心、投影、逆投影四角、最大越界、有效目标与诊断。脚本比对离屏 RGBA8。

## 本次快速检查

| 检查 | 命令或操作 | 实际结果 |
| --- | --- | --- |
| 差异与 Rust 语法 | `git diff --check`。变更 Rust 文件以 `rustfmt --edition 2024 --emit stdout --config skip_children=true` 逐个解析 | 退出码 0。84 个 Rust 文件，0 个语法错误 |
| 架构门禁 | `python scripts/check-arch.py` | 退出码 0。检查 26 个包，57 项软告警 |
| 历史归档布局 | 将冻结 MSCENE72 实体宏展开字段与基线归档比较 | 91 个字段的类型与顺序一致。含旧版矩形跟随字段 |
| 无头夹具生成 | `python scripts/verify-camera-polygon-2d.py --fixtures-only --run-id fixture-preflight` | 退出码 0。每端 13 个场景和 48 个采样点 |
| 共用几何定向单测 | `cargo test -p me-base -q camera_polygon_2d` | 首次退出码 1。修正 E0282 后复测退出码 0。4 项通过，0 项失败，31 项过滤 |
| 编辑器类型检查 | `cargo check -p me-editor --message-format=short -q` | 首次退出码 1。作者工具产生 E0106 和 E0502，已修正草稿生命周期和拖动借用。复测退出码 1，`version_check` 等依赖写入共享 `target/` 时触发 OS error 3。已提交重试 |

夹具预检产物位于 `tmp/docs-artifacts/task_c3a0222b/fixture-preflight/summary.json`，SHA-256 为 `408707c7cbb689d30a4fad1d13be638bc961bff22e76e1466adea179aad8defa`。新建同类回执时使用新的 `--run-id`。

## 合入返工

- 执行 `git merge -X ignore-cr-at-eol rewrite/v2`。合入基线更新后，以 `2d421ae0c49177977ebafa76242672263a151dce` 为合并父提交，解决 `scene_document.rs`、`scene_ops.rs`、`format/legacy/v72.rs` 的冲突。v72 保留 SpriteShape 迁移夹具、冻结的粒子布局和矩形边界见证。`format/particle_2d_tests.rs` 保留预热回归，当前输出断言跟随 `SCENE_BIN_MAGIC`。
- `crates/me-scene/src/format/legacy/v73.rs` 保留 MSCENE73／74 解码，新增 MSCENE75 旧矩形与 3D 导航链接的迁移。按主线核对字段类型和顺序，6 个场景字段、93 个实体字段、16 个 Sprite Renderer 字段和 33 个粒子字段一致。`format.rs`、`format/binary.rs` 将当前写入推进至 MSCENE76。自适应平铺及导航链接的归档与 Cook 测试以当前版本常量断言输出头。
- `crates/me-editor/src/scene_document.rs` 在改选时清除相机草稿与导航链接工具状态。`crates/me-editor/src/scene_ops.rs` 保留进入 Play 时清除相机草稿。`crates/me-editor/src/scene_ops/history.rs` 在主线统一预览清理入口处理撤销／重做时的相机草稿。
- `rustfmt --edition 2024 --emit stdout --config skip_children=true` 解析 14 个受影响 Rust 文件，退出码 0。`git diff --cached --check` 退出码 0，索引无未合并路径。
- 首轮 `cargo test -p me-scene --lib -q -- camera_follow sprite_adaptive_archive sprite_shape_2d prewarm_old_scene` 退出码 1。v42 测试夹具从 RON 构造历史归档时，冻结的相机和精灵类型缺少 `serde::Deserialize`。已为测试构建增加 RON 转换，并用具体相机和精灵字段扩充 v42 夹具。
- 第二轮 `cargo test -p me-scene --lib -q --message-format=short -- camera_follow sprite_adaptive_archive sprite_shape_2d prewarm_old_scene v42` 退出码 1。`me-render` 报两处 E0432，共享构建产物缺少当前源码声明的 `camera_polygon_2d`。
- 第三轮用 `crew-build -- pwsh` 在受管槽内刷新 `me-base`、`me-render`、`me-scene` 的 `src/lib.rs` 时间戳后执行同一命令。退出码 0，39 项通过，0 项失败，461 项过滤。用测试二进制的 `--list camera_follow_v75` 确认纳入 MSCENE75 矩形、精灵和导航链接迁移用例。

## 待批次验证

- 用 `cargo test -p me-render -q polygon_reports_pixel_grid_suspension_after_screen_plan_rebuild` 验证 Game 改变出图尺寸并重建计划后保留像素网格暂停状态。
- 用 `cargo test -p me-cli -q camera_follow_polygon_cook_keeps_author_order_and_dormant_rectangle` 验证相机多边形 Cook。批次同时回归导航链接的归档与 Cook 输出。
- 用当前候选二进制运行 `crew-build -- python scripts/verify-camera-polygon-2d.py --editor <editor.exe> --player <player.exe> --run-id candidate`。复验 CPC-01～09、CPC-U01～08。包括 200、260、300 px 布局，视口宽高比变化、插值、栈接管后恢复、轮廓过大和离屏画面对账。结果写入 `tmp/docs-artifacts/task_c3a0222b/candidate/`。
- 复跑历史 CF-02／05 的冻结矩形档、参考网格和像素对照。主要风险为冻结归档兼容、非整数实际目标尺寸的投影一致性，以及鼠标失焦后草稿捕获释放。
