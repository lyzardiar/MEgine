# RuleTile 变体碰撞资产代际与跨块刷新

任务 `subtask_85f11490`，对应 [RuleTile 外观变体](../designs/tilemap-rule-tile-variant.md) §2～3、RV-01～05 的碰撞范围。

- `crates/me-scene/src/tilemap_physics.rs` 记录块内格与规则读取的邻格实际 GUID，将资产变化纳入现有碰撞失效路径。
- `crates/me-scene/src/tilemap_physics/assets.rs` 从 `TileAssetIndex` 解析家族和基础规则，复用 `match_rule_tile` 与基础源 Sprite 校验。碰撞投影比较有效规则顺序、邻域条件、对称匹配、碰撞值和输出有效性。
- `crates/me-scene/src/tilemap_physics/tests.rs` 及 `tests/variants.rs` 增加三项无头用例，覆盖混铺、`Specific(V)`、擦除和 Undo、规则重排、基础重绑和失效恢复、坏覆盖、图集换页及远块修订。

## 本次静态检查

| 命令 | 实际结果 | 退出码 |
| --- | --- | --- |
| `git diff --cached --check` | 暂存差异通过 | 0 |
| `python scripts/check-arch.py` | 25 个 crate 通过，27 条既有文件长度软警告 | 0 |
| `rustfmt --edition 2024 --emit stdout --config skip_children=true crates/me-scene/src/tilemap_physics.rs crates/me-scene/src/tilemap_physics/assets.rs crates/me-scene/src/tilemap_physics/tests.rs crates/me-scene/src/tilemap_physics/tests/variants.rs` | 四个 Rust 文件解析通过，输出丢弃，工作树未重排 | 0 |
| `python scripts/check-frost-asset-meta.py` | 提交门禁检查 59 件资产，缺失、未跟踪和错误均为 0 | 0 |
| `git grep -n -E 'pub fn (iter_rule_tile_variants\|from_index\|changed_guids)\|Variant\(ResolvedRuleTileVariant' HEAD -- crates/me-asset/src/tile.rs crates/me-render/src/tile_assets/rule_tile.rs` | 单独候选缺少共享变体索引和匹配缓存接口 | 1 |
| `cargo check -p me-scene --tests --message-format=short` | 已送入受管队列。确认当前基线缺少共享接口后取消排队，未产出编译结果 | 1（取消） |

## 集成验证

- 将共享资产索引（`subtask_7bde905e`）、运行时匹配器（`subtask_4f857a69`）与本候选一并集成。先执行 `cargo check -p me-scene --tests --message-format=short`，验证共享接口与测试代码可编译。
- 批次执行 `cargo test -q -p me-scene rule_tile_variants`，并在同候选 Editor／Player 上执行 RV-01～05 离屏验收。三项定向用例尚未运行。
- 本次静态检查未生成原始产物。双端证据写入 `tmp/docs-artifacts/tilemap-rule-tile-variant/`。
