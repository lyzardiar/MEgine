# task_5cab516b · SpriteShape2D Release 验收

## 返工复验（28f62dc）

原失败记录保留于下方。修复驱动后，使用原候选 `ed9c23a` 的 Editor 和 Player 重新执行标准矩阵，像素及沙箱清理门禁通过。当前工作树 `a88137fee9aed313582dc1b40c5dccaa73a4d196` 含修复提交，`origin/rewrite/v2` 为 `139b5047edf56cbd0b5157016b85227b72572402`；自候选后其他模块源码有变化，本次不将原候选称作新主干构建。Cargo.lock SHA-256 未变，三个二进制 SHA-256 与候选清单一致。

- `python scripts/verify-sprite-shape-2d.py --bin-dir G:/work/github/MEgine/tmp/shared-release-candidates/ed9c23a --evidence-dir tmp/docs-artifacts/task_5cab516b/matrix-driver-rerun`：退出 0，输出 `SPRITE_SHAPE_2D_ALL_7_DIMENSIONS_VERIFIED_OK`。标准比较器检查双端各 26 探针、四对双端全帧、四对重烘帧与 Player 缺页回退零差；复用原候选无需重建。
- `Test-Path tmp/docs-artifacts/task_5cab516b/matrix-driver-rerun/sandbox`：`False`。证据目录保留 13 PNG、6 日志和 1 Editor JSON。Player 日志记录页缺失及 `Using source Sprite`。
- `python scripts/test-verify-sprite-shape-2d.py` 退出 0；`python scripts/test-verify-sprite-shape-2d.py --fallback-alpha-delta 1` 退出 1（预期失败，MAE 0、MaxDiff 1）。
- `python scripts/check-arch.py` 与 `python scripts/check-frost-asset-meta.py` 均退出 0；前者 60 软告警。`git diff --numstat dfa4efd 02c3db4 -- crates/me-editor/src/controls.rs` 为 9 增、9 删，满足该功能提交净增 0。
- 补漏单测（当前工作树，使用共享 Cargo 缓存）：`cargo test --locked -q -p me-base --lib spline_shape_2d` 退出 0、4 通过；`cargo test --locked -q -p me-gpu --lib world_projected_triangles_interleave_and_split_across_bindless_pages` 退出 0、1 通过；`cargo test --locked -q -p me-render --lib fill_clipping_and_edge_seamless_stretch_preserve_first_level_cache_on_rebake` 退出 0、1 通过。原候选的 28 项 `sprite_shape` 过滤回归覆盖场景 `format::sprite_shape_2d_tests` 与 Player `player_preflight_blocks_broken_sprite_and_skips_self_intersecting_shape`，以及 Editor SpriteShape 用例；这两组重复任务因队列等待主动中止，不作为新结果。规格中场景和 Editor 的示例测试函数名与当前实现不同，分别由场景测试模块与 Editor 回放/过滤测试覆盖。
- 逐项：SS3-01～10 的新 Editor 报告均 `passed`，退出 0；SS2U-01 两项检查与功能提交净增检查通过；SS2U-09 重建 0、重烘及回退比较通过；SS2U-10、11 两场景的探针及双端全帧通过；SS2U-12 Editor 报告通过，原候选 Player 断链预检退出 1（符合预期），本次沙箱不存在。自交去重告警 1，Game 手柄 0。
- 复验帧、报告和日志：`tmp/docs-artifacts/task_5cab516b/matrix-driver-rerun/`；先前断链证据保留于 `tmp/docs-artifacts/task_5cab516b/matrix/player_broken.log`。

结论：不通过。候选源码 `ed9c23ab19cc506155060c8e98ebda17fe933636`，包含 `02c3db4`、`d250b40`；主干 `origin/rewrite/v2` 同 SHA。Windows x64、默认特性。`cargo build --locked --release -p me-cli -p me-editor -p me-player --bins --message-format=short` 退出 0。候选 `G:/work/github/MEgine/tmp/shared-release-candidates/ed9c23a/candidate.json`，SHA-256 `a9f08fc7ed8fe9250a01970a5137965461dc027ef7ee2f9acf180b1a0546057c`；Cargo.lock SHA-256 `99377ccc077b0836254c04f5b22a7d02ba42d7a3974284d2d022f40fc7a33cc3`。

- Editor SHA-256 `87e75ce67d4128cf457fe20df8db4912645e4ec3c12b94e269e2d30cd68c2825`
- Player SHA-256 `0f4ef5c4687548704972d8b1a5e47e522838a26d2668be1714cf7c37642d9e12`
- CLI SHA-256 `5f89a43cbd6076c6b3d4c5f902addaf333919ee99bf09345b2a9803461a557d5`

## 命令和结果

- `crew-build -- python scripts/check-arch.py`：退出 0，26 crate、60 软告警。
- `crew-build -- python scripts/check-frost-asset-meta.py`：退出 0，156 项，错误 0。
- `python scripts/verify-sprite-shape-2d.py --static`：退出 0，5 资产、5 sidecar。
- `python scripts/test-verify-sprite-shape-2d.py`：退出 0；`python scripts/test-verify-sprite-shape-2d.py --fallback-alpha-delta 1`：退出 1，MAE 0、MaxDiff 1，符合拒绝预期。
- `python scripts/verify-sprite-shape-2d.py --bin-dir G:/work/github/MEgine/tmp/shared-release-candidates/ed9c23a --evidence-dir tmp/docs-artifacts/task_5cab516b/matrix`：退出 1，Windows 长路径复制失败；Editor 和四次 Player 抓帧成功。短盘符重跑仍失败，Python resolve 展开了路径。
- `python tmp/docs-artifacts/task_5cab516b/fallback.py`：退出 0；通过扩展路径复制并删除两页，Player 退出 0，像素比较输出 `SPRITE_SHAPE_2D_ALL_7_DIMENSIONS_VERIFIED_OK`；Player 日志实际输出 `Using source Sprite`，不包含标准脚本要求的 `SourceFallback`。
- Player 断链预检：将 `fallback_long/assets/sprite-shape-2d/scenes/ConcaveCurveAndSeam.mscene.ron` 的 `edge_sprite_slice_id` 设为 99，使用候选 Player 的 `--project <fallback_long> --scene assets/sprite-shape-2d/scenes/ConcaveCurveAndSeam.mscene.ron --width 640 --height 360 --frames 0 --nographics --out <output>`；退出 1，报告实体 `ConcaveArchIsland`、edge、GUID、路径及 slice 99。

## 逐项判定

以下 SS3 项由 `matrix/editor_verify_report.json` 和 `matrix/editor.log` 判定，Editor 退出 0：

| ID | 结果 | 证据 |
|---|---|---|
| SS3-01 | 通过 | 创建及互斥 |
| SS3-02 | 通过 | 拖拽、取消、撤销重绑 |
| SS3-03 | 通过 | 切线耦合与命中 |
| SS3-04 | 通过 | 插点误差 2.3841858e-7 |
| SS3-05 | 通过 | 三点禁删 |
| SS3-06 | 通过 | 自交新增告警 1 |
| SS3-07 | 通过 | 断链引用与双通道 |
| SS3-08 | 通过 | Prefab 单字段还原 |
| SS3-09 | 通过 | 旧档差 0 字节 |
| SS3-10 | 通过 | Play/Stop 恢复，Game 手柄 0 |
| SS2U-01 | 部分通过 | 两项检查退出 0；相对 dfa4efd 的 controls.rs 增 15 删 35，集成净变化 -20，无法按字面判定净增 0；需按功能提交范围复核。 |
| SS2U-09 | 像素通过，标准门禁失败 | Editor 报告重建 0；补跑包含双端同端重烘及缺页零差；标准驱动复制失败且日志匹配错误。 |
| SS2U-10 | 通过 | 补跑比较器 13 个场景 1 探针及双端全帧通过。 |
| SS2U-11 | 通过 | 补跑比较器 13 个场景 2 探针及双端全帧通过，含镜像、排序。 |
| SS2U-12 | 不通过 | Editor 范围报告通过；Player 断链预检通过；标准驱动无 finally 回收，失败后遗留沙箱，零残留失败。 |

## 缺陷与证据

1. `scripts/verify-sprite-shape-2d.py:156` 使用普通路径复制长名称图集目录，在本工作树 Windows 路径上抛 WinError 3。使用扩展路径可以完成复制。
2. `scripts/verify-sprite-shape-2d.py:162` 只接受 `SourceFallback` 字符串，而候选实际回退日志为 `Using source Sprite`，会误判失败。证据 `matrix/player_fallback_long.log`。
3. `scripts/verify-sprite-shape-2d.py:144`、`:167` 创建沙箱但没有 finally 清理，与规格 §5.3 零残留不符。

证据根目录 `tmp/docs-artifacts/task_5cab516b/matrix/`：`editor_verify_report.json`、`editor.log`、`player_*.log`、`E_*.png`、`P_*.png`、`inspector_*.png`、`scene_conflict.png`。运行时 GPU 为 AMD Radeon RX 6800 XT / Vulkan。该目录包含复现工程副本，仅作临时验证，不提交。

- `cargo test --locked -q -p me-base -p me-gpu -p me-render -p me-scene -p me-editor -p me-player sprite_shape`：退出 0，28 通过、0 失败；按名称过滤，未覆盖所有名称不含 sprite_shape 的规格命名单测。
