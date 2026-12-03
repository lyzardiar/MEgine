# subtask_a4271bab RuleTile 变体 Cook、Build 与 Player 预检

- `crates/me-cli/src/sprite_normals/authored.rs` 从 `PackageScenes` 和现有 Prefab 解析器遍历实际占用格，覆盖隐藏层及屏外块。Sprite Mask、内嵌 Sprite 与 Tilemap 共用 Prefab 遍历。
- `crates/me-cli/src/cook.rs`、`crates/me-cli/src/cook/rule_tile_variants.rs` 按 GUID 解析变体及基础，严格校验基础默认和启用规则、默认覆盖与启用规则覆盖。`crates/me-cli/src/sprite_normals/payload.rs` 复用 Sprite 和图集打包闭包，发布源图、资产及侧车、图集作者文件和已发布页。`crates/me-cli/src/build_cmd.rs` 记录变体依赖，`crates/me-cli/src/package_scenes.rs` 由闭包统一收录规则瓦片文件。
- `crates/me-cli/src/package_output.rs` 在重用发布目录时按旧清单指纹清理退出闭包的变体载荷，避免基础移位后留下重复 GUID。
- `crates/me-render/src/tile_assets/rule_tile.rs` 提供 Cook 和 Player 共用的源图校验与统一槽位诊断。`crates/me-player/src/tilemap_capture.rs` 在两种启动模式分流前预检所有占用引用，离屏资产回执和 `crates/me-player/src/presentation/sprite_normals.rs` 的预热包含活跃覆盖。

## 本次快速检查

| 命令 | 验证范围 | 实际结果 |
| --- | --- | --- |
| `cargo test -q -p me-cli --test rule_tile_variant_package --message-format=short` | Cook、Windows Build 目录、停用场景、Prefab 和屏外依赖、侧车及图集、断开作者目录后独立解析、缺页、坏引用与原目录重建 | 1 通过，0 失败，测试命令退出码 0 |
| `cargo test -q -p me-player --test rule_tile_variant_startup --message-format=short` | 离屏进程拒绝未命中活跃覆盖、坏基础切片和同路径换 GUID，失败路径检查未生成 PNG | 1 通过，0 失败，测试命令退出码 0 |
| `git diff --cached --check` | 提交差异完整性 | 退出码 0 |

定向日志位于 `tmp/docs-artifacts/subtask_a4271bab/cli-package.log` 和 `tmp/docs-artifacts/subtask_a4271bab/player-startup.log`。测试退出后清理临时夹具目录。共享缓存曾复用缺少变体 API 的 `me-asset` 产物，刷新当前工作树的相关源码时间戳后两项均通过。

## 待批次验证

QA 按规格 RV-04／05／07 对同一集成候选执行双端 Release 与独立 Windows 包验收。需要确认实际绘制使用缺页源回退、像素和碰撞等值，以及冻结候选的二进制和载荷指纹。定向用例直接验证发布目录解析和进程预检退出行为。
