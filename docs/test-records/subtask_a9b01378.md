# subtask_a9b01378 空间音频 Inspector 作者工具

## 变更和验证范围

- `crates/me-editor/src/inspector_audio*.rs`、`audio_editor_input.rs`、`context_menus.rs`、`menus.rs` 与 `control_actions.rs` 接入空间距离编辑、衰减图和只读空间遥测、六态监听器卡、回退恢复与既有菜单入口。Scene 手柄使用 `state::audio::actions::{adjust_distance, commit_distance}`，将预览与最终提交分开。
- `crates/me-scene/src/{camera_follow_transaction,canvas_transaction,prefab_transaction,transaction}.rs` 和 `transaction/{dry_run,transient}.rs` 接入相机激活事务，沿用已有相机撤销、场景刷新与预制体覆盖记录。监听器启停和多实体冲突恢复复用 `SetAudioListenerState`。场景归档沿用 MSCENE61。
- `crates/me-editor/src/audio_editor_production_tests.rs` 新增一个无头定向用例，覆盖 200 px、非法输入和 Esc、共用距离提交、Mixer 分组保留、待命相机、原点回退及冲突的单次撤销。

## 本次检查

| 命令 | 实际结果 |
| --- | --- |
| `python scripts/check-arch.py` | 退出 `0`，26 crate，45 条基线行数告警，新增 `0`。 |
| `python scripts/check-frost-asset-meta.py` | 退出 `0`，119 项资产，缺失、未跟踪及错误均为 `0`。 |
| `git diff --check` | 退出 `0`。 |
| `rustfmt --edition 2024 --emit stdout --config skip_children=true <文件>` | 16 个变更 Rust 文件均成功解析，退出 `0`，未改写文件。 |
| `cargo check -p me-editor --message-format=short` | 对实现提交 `fc887dc` 最终退出 `0`，编译用时 `1m 12s`。首次与第二次分别在 `allocator-api2`、`me-scene` 写入共享缓存 `.d` 文件时遇到 Windows `os error 3` 并退出 `1`。第三次复用同一缓存通过，告警位于既有清单、Canvas 脚本、Polygon 和 Skin2D 代码。 |

## 待批次验证

- 运行 `cargo test -p me-editor -q audio_editor_production_spatial_inspector_transactions_and_narrow_layout`，以及同候选的 SAAU-01～06、SAAU-12 离屏操作和视觉走查。用例临时目录位于 `tmp/docs-artifacts/testing-batches/audio-streaming/`，由用例清理。
- AMX-04 覆盖缺失分组回退与重绑、场景／Mixer 两个撤销栈和自动重连。AMX-05 覆盖按所选组的非空间独占试听、零撤销与零脏标及 Play 接管。AMX-11 覆盖 200 px 下两面板的热区、分组键盘导航与数字框焦点屏蔽。当前未运行这些完整 Mixer 用例。
- 使用共享 Editor／Player 候选检查听者切换、冲突警告和远界保活。运行时已有 `MultipleActiveListeners` 与 `NoActiveListener` 去重，当前基线扫描未找到规格要求的 `InvalidDistanceRange` 去重诊断。原始报告存入 `tmp/docs-artifacts/spatial-audio/`。
