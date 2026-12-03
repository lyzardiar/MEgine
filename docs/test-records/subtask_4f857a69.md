# subtask_4f857a69 RuleTile 变体共享匹配、绘制与诊断

- `crates/me-render/src/tile_assets.rs`、`crates/me-render/src/tile_assets/rule_tile.rs`、`crates/me-render/src/sprite_assets.rs` 接入资产索引的家族和组名，统一格匹配、基础输出校验、覆盖取样、格诊断和活跃覆盖预检。
- `crates/me-render/src/tilemap/pass.rs`、`crates/me-render/src/tilemap/pass/animation.rs` 为缓存块记录自身与邻格资产依赖，纯覆盖更新仅重新采样使用该变体的块。
- `crates/me-editor/src/tile_brush_rule_preview.rs` 的格拾取和虚拟笔划共用运行时匹配入口。
- `crates/me-render/src/tile_assets/tests/variant.rs` 增加跨块换格、规则继承、活跃槽预检、覆盖回退、基础故障和图集缺页回源断言。

## 本次快速检查

| 命令 | 实际结果 |
| --- | --- |
| `cargo check -p me-render --tests --message-format=short` | 通过，退出码 0。共享目标目录增量检查用时 6.47 秒，已编译定向断言，未执行测试。 |
| `git diff --cached --check` | 通过，退出码 0。 |
| `git diff --cached --name-status -- docs` | 退出码 0，仅新增本任务记录。 |

## 待批次验证

运行 `cargo test -p me-render variants_match_across_chunks_and_preserve_base_failure_precedence -q` 执行定向离屏断言。集成批次按 RV-01～05 对账共享夹具的像素、格诊断、碰撞和块修订。

发布子单接入 `crates/me-player/src/tilemap_capture.rs` 的变体预检分支后，在同候选执行独立包 Cook、Player 和离屏取证。当前快速检查无持久化运行产物。
