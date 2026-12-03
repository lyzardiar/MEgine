# subtask_2bf3d776 · 2D 拖尾 TR-08 作者与归档无头回放

## 变更与交接

- `crates/me-editor/src/headless_trail_renderer_2d/authoring.rs` 提供 `authoring::run`，返回 `EvidenceCase`。Game 入口声明 `mod authoring;` 并将 `Some(authoring::run)` 传给现有回调，合并 `TR-08.checks`。
- 作者回放通过正式控件命令完成搜索、Add／Remove、Enter 确认与拒绝、无效失焦、拖改、一笔 Undo／Redo、Esc 和删除撤销。每个用例独立打开初始场景，比较作者字段、脏标与撤销栈。RON／二进制分别通过 Ctrl+S 和场景打开命令核对全部字段，报告包含归档 SHA-256。
- 旧档基线为 `1939b8fce482201b5e0133b40009b2a0379d5306`。`assets/sprite-mask-2d/assets/scenes/Legacy.mscene.ron` 的 SHA-256 为 `f4509e7b43c533cec6c69acc340bf764951180a5fed55187eb61551fd36f5d54`，`assets/canvas-aspect-ratio-fitter-history/scenes/Legacy40.mscene.bin` 的 SHA-256 为 `721c13358f13bb610f77b43413e88244053e879549f2e3cb5a2fe0a80e56eb3f`。用 `git rev-parse <提交>:<路径>` 确认两条夹具在基线与当前提交的 blob ID 一致，退出 `0`。

## 已执行

- 临时将 `authoring.rs` 挂入 Editor crate 后执行 `cargo check -p me-editor --message-format=short -q`，退出 `0`。只有既有 `polygon_vertices` 警告和未接入 Game 调用时的未使用警告。
- 静态核对 Inspector 分片的命令及布局定义，搜索、增删、字段和状态提示共 9 个控件 ID 一致。
- 临时无头入口执行 `cargo run -q -p me-editor -- tmp/docs-artifacts/trail-renderer-2d/subtask_2bf3d776-editor --verify-trail-authoring-shard`，退出 `1`。十项中五项通过，`delete_undo` 恢复稳定 ID 8102 的全字段，`ron_roundtrip`、`binary_roundtrip` 保存并重开后全字段相等且撤销栈为空，`legacy_ron`、`legacy_binary` 分别确认 2 和 12 个实体的拖尾缺省 `None`。
- 本分支尚未合入 Inspector 分片。`add_remove` 缺少 `AddComponentSearch`，`field_commit`、`field_reject` 缺少 `Trail2DTeleportDistance`，`drag_undo_redo`、`drag_escape` 缺少 `Trail2DHeadWidth`。这五项均在控件查找时退出，合流后用下方正式命令重跑。Editor 本地报告为 `tmp/docs-artifacts/trail-renderer-2d/subtask_2bf3d776-editor/report.json`，SHA-256 为 `8f3ac2230d110c8ae74e4bd6bd760047805c985cf6721910a26afa07ac939a53`。
- 从任务工作树执行 `& 'G:/work/github/MEgine/target/debug/me-player.exe' --verify-trail-renderer-2d tmp/docs-artifacts/trail-renderer-2d/subtask_2bf3d776-player`，退出 `0`。现有 Player 报告确认旧 RON 的 2 个实体、旧 v40 二进制的 12 个实体全部缺省为 `None`。`tmp/docs-artifacts/trail-renderer-2d/subtask_2bf3d776-player/report.json` 的 SHA-256 为 `9498107d8f19cd829c869c638a28857afc746fdb2f42260200ad99553e6f12fc`。

## 待候选批次验证

- Inspector 与 Game 入口合流后，运行 `me-editor --verify-trail-renderer-2d tmp/docs-artifacts/trail-renderer-2d/editor`，检查 `report.json` 中 TR-08 的作者、归档和旧档检查。生成的归档位于输出目录下 `authoring/`。
- 使用同一候选验证两种旧档的画面逐像素与实际 Draw 顺序，并将结果与基线对账。
