# subtask_9ec542b5 · 文本溢出模式、旧档迁移与场景事务

## 实现

- `crates/me-scene/src/{canvas,canvas_transaction,lib}.rs` 公开 `UiTextOverflow` 和 `CanvasComponentEdit::TextOverflow`。`Clip`、`Ellipsis` 作为独立组件保存，缺省与显式 `Legacy` 在作者数据中统一为 `None`。有效切换是一笔可逆事务，同值保留现有 Undo／Redo 深度。
- `crates/me-scene/src/format.rs`、`format/{binary,spawn,upgrade}.rs` 和 `format/legacy/` 接入保存和恢复。新档使用 `MSCENE42`。V41 冻结结构与基线 `52ca4e91135ba6b01322da2ede971b9f3cf14a97` 的实体 66 个字段、场景 5 个字段及快照 ID 的 rkyv 跳过属性一致。以前版本解码时补缺省溢出字段。
- `crates/me-scene/src/prefab_diff.rs`、`prefab_diff/fields.rs`、`format/prefab_edit.rs` 将 `ui_text.overflow` 纳入字段差异、应用、继承和恢复。复制与 Play 快照沿用同一实体记录。
- `crates/me-scene/tests/canvas_text_overflow_archive.rs` 使用 `tests/fixtures/canvas_text_overflow_v41.{ron,bin}` 验证旧档及当代归档、Prefab 应用、复制、Play、Undo／Redo。二进制见证档由基线写入器生成，保留富文本、主／回退字体、链接回调、内联精灵和 AspectRatioFitter。

## 本次快速检查

原始证据位于主工作区 `tmp/docs-artifacts/canvas-text-overflow/subtask_9ec542b5/`。

- 在基线将证据目录的 `write-v41.rs` 放到 `crates/me-scene/tests/canvas_text_overflow_write_v41.rs`，执行 `cargo test --locked --offline -q -p me-scene --test canvas_text_overflow_write_v41`，1 项通过，0 项失败，退出 0。日志为 `write-v41.log`，见证档 SHA-256 为 `37ce1571c5686b34edf908141832cbfb7c1d8f285f462b35b1c38db1c5e3df4d`。
- `cargo test --locked --offline -q -p me-scene --test canvas_text_overflow_archive` 后台运行，使用共享 `target/`。首轮测试代码缺少 `PrefabFieldId` 类型标注，退出 101，见 `compile-attempt.log`。修正后 4 项通过，0 项失败，退出 0。`targeted.log` 的 SHA-256 为 `48be2e941c45f669275179911ae3c0a9b2691fda6a540756b5f1b262379df6ac`。
- 实测旧 RON／MSCENE41 读出的记录相等，打开和 Play 快照恢复前后源文件及 sidecar 字节相同。MSCENE42／RON 重开保留 Clip、Ellipsis、字体、链接回调及内联绑定。Prefab 的字段应用更新源档及同源实例。复制保留模式，Play 恢复作者模式、文本、尺寸及 Undo／Redo 深度。
- `git diff --cached --check` 退出 0。通过 `git diff --cached --name-status -- docs` 确认暂存文档只有本任务记录，退出 0。

## 待批次验证

TO-01 的同宿主旧档像素及链接事件等值、TO-08 的真实 200 px Inspector 输入与双端离屏验收由后续任务覆盖。归档编号在平台合流时复核占用。
