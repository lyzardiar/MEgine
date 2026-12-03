# subtask_7bde905e · RuleTile 变体资产与身份谓词

## 变更范围

- `crates/me-asset/src/rule_tile_variant.rs` 定义变体、基础引用和 Sprite 覆盖，提供读取、创建、更新及按稳定 ID 查询。
- `crates/me-asset/src/{lib,meta,rule_tile,tile}.rs` 和 `crates/me-asset/src/tile/dependencies.rs` 导出新类型、登记 importer、接入 GUID 索引并区分家族和实际 GUID。严格解析返回变体与基础各自的路径提示状态，作者入口保留断链源数据，活跃覆盖按基础规则枚举。
- `crates/me-asset/src/rule_tile/tests.rs` 增加稳定写序、休眠、移位、断链及邻域谓词回归用例。
- `scripts/check-frost-asset-meta.py` 校验新后缀的暂存配对与 importer。
- `crates/me-editor/src/tile_palette_assets.rs` 接收新的已解析类型并取实际变体路径。`crates/me-render/src/tile_assets.rs` 和 `crates/me-player/src/tilemap_capture.rs` 处理新枚举分支，运行时组合接入由后续任务完成。
- 更新入口保存完整作者快照，支持修复断链和恢复 Undo 状态。确认更换基础时清空原规则覆盖由作者事务负责。

## 验证

| 命令或操作 | 实际结果 |
| --- | --- |
| `git diff --check` | 通过，退出码 0 |
| `cargo check -p me-asset --message-format=short` | 通过，退出码 0，复用共享 Debug target |
| `cargo check -p me-asset --tests --message-format=short` | 通过，退出码 0，测试目标完成类型检查 |
| `npm run check:asset-meta` | 通过，退出码 0。检查 59 件资产，缺失、未跟踪和错误均为 0 |
| `python -` 调用 `scripts/check-frost-asset-meta.py` 的 `check(root)`，在隔离 Git 项目中分别暂存缺侧车、错误 importer、正确配对和孤立侧车 | 4/4 符合预期，退出码 0，临时项目已清理 |

## 待批次验证

- 运行 `cargo test -p me-asset variant_` 验证新增行为断言。按 RV-01、RV-03、RV-05、RV-07 验证使用变体 GUID 的渲染、碰撞、Cook 闭包和 Player 预检。
- 只读路径提示与 GUID 冲突诊断已由资产层提供。运行时覆盖合成和跨块失效接入后需要端到端验证。本轮无持久化原始产物。
