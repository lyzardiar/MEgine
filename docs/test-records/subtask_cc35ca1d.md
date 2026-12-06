# subtask_cc35ca1d · ET-06 历史场景夹具

## 固定输入

按 `docs/designs/canvas-event-trigger-round3.md` §3、§4 的 ET-06 冻结旧 RON 和 BIN。文件位于 `assets/canvas-event-trigger/assets/scenes/`，各自配独立 Scene 导入侧车。场景只有 Overlay Canvas（`100`）和子按钮 C（`104`），目标 320×180、DPI 1，默认焦点为空。C 图元命中范围为 `[200,20,260,60)`，导航为 Automatic。

C 的原有按钮动作使用 schema 65 的 `SetText`，指定目标 `C` 和模板 `{clickCount}`。C 的文本初值为 `0`，不参与射线命中。C 同时保留启用的脚本槽 `7` 和下一个槽 ID `8`，按 Cook 工程相对路径与脚本 GUID 引用 `assets/scripts/Receiver.js`。两份输入均无 Trigger。

| 文件 | SHA-256 |
| --- | --- |
| `ET-06-legacy.mscene.ron` | `2d3d6becdb8a6be3b4351e16085ccfe1024e036c2d9542e2fadcf67f27491465` |
| `ET-06-legacy.mscene.bin` | `6504f975611367c44a13e7f44e53f8d688048c9cd98d323b220bc23b487028ca` |
| `ET-06-legacy.mscene.ron.meta` | `5d858989e0145d8ba0f21ad21a494749de44c879965893073b3e92f66de712dd` |
| `ET-06-legacy.mscene.bin.meta` | `4431c0fa2bf5cdef303a735f3fdc5a9fd71a2aaf290447eb495d0af9f6eb6067` |

## 二进制来源和复现

RON 的版本字段为 `65`。BIN 共 11,116 字节，文件头是 `MSCENE65`，载荷由 EventTrigger 加入前的 schema 65 结构进行 rkyv 编码。原始 schema 来源为 `59e36cd503be1d49ca4685d93881622f06b5ec51` 的 `crates/me-scene/src/format.rs` 和 `crates/me-scene/src/format/binary.rs`。原始与冻结布局的场景 6 个字段、实体 86 个字段的顺序、类型及跳过字段一致。对照脚本 `python tmp/docs-artifacts/subtask_cc35ca1d/compare_schema.py` 退出 0，原始输出见同目录 `schema.log`。本次在当前分支复用 `crates/me-scene/src/format/legacy/v65.rs` 的冻结 `SceneV65`、`EntityV65`，以 RON 作为唯一源，先反序列化作者值，再按旧结构编码。

将以下测试临时追加到 `crates/me-scene/src/format/legacy/v65.rs`。执行 `$env:RUST_MIN_STACK='16777216'; $env:ME_ET06_GENERATE='1'; cargo test --locked --offline -q -p me-scene --lib et06_legacy_fixture --message-format=short -- --nocapture` 生成并读回。清除该环境变量后同命令只读回并比对字节。完成后移除临时测试。

```rust
#[test]
fn et06_legacy_fixture() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/canvas-event-trigger/assets/scenes");
    let ron_path = dir.join("ET-06-legacy.mscene.ron");
    let bin_path = dir.join("ET-06-legacy.mscene.bin");
    let authored: SceneAsset = ron::from_str(&std::fs::read_to_string(&ron_path).unwrap()).unwrap();
    assert_eq!(authored.schema_version, 65);
    let old = SceneV65 {
        schema_version: authored.schema_version,
        name: authored.name,
        physics_2d: authored.physics_2d,
        physics_3d: authored.physics_3d,
        audio_startup_snapshot: authored.audio_startup_snapshot,
        entities: authored.entities.into_iter().map(|row| EntityV65 {
            stable_id: row.stable_id, name: row.name, tag: row.tag, active: row.active, layer: row.layer,
            is_static: row.is_static, parent_id: row.parent_id, sibling_index: row.sibling_index,
            translation: row.translation, rotation: row.rotation, scale: row.scale,
            rect_transform: row.rect_transform, ui_canvas: row.ui_canvas, ui_image: row.ui_image, ui_text: row.ui_text,
            ui_button: row.ui_button, ui_navigation: row.ui_navigation, scripts: row.scripts,
            scripts_next_slot_id: row.scripts_next_slot_id, ..Default::default()
        }).collect(),
    };
    let mut bytes = b"MSCENE65".to_vec();
    bytes.extend_from_slice(&rkyv::to_bytes::<rkyv::rancor::Error>(&old).unwrap());
    if std::env::var_os("ME_ET06_GENERATE").is_some() {
        std::fs::write(&bin_path, &bytes).unwrap();
    }
    assert_eq!(std::fs::read(&bin_path).unwrap(), bytes);
    let ron = load_scene_ron(&ron_path).unwrap();
    let bin = load_scene_bin(&bin_path).unwrap();
    assert_eq!(ron, bin);
    assert!(bin.entities.iter().all(|row| row.ui_event_trigger.is_none()));
}
```

## 定向检查和待批次验证

- 单包生成与定向读回执行 `cargo test --locked --offline -q -p me-scene --lib et06_legacy_fixture --message-format=short -- --nocapture`，使用共享 `target/`。探针写出 11,116 字节，已通过编码字节比对、两种现有加载器读回等值及前置字段断言。随后临时探针把归一化的 `scripts_next_slot_id=None` 误判为失败，整体退出 101。该字段在 `crates/me-scene/src/format/scripts.rs` 由 `sparse_next_id` 省略可推导的编号。槽 7 推导下一编号 8。上面给出的复现测试使用归档等值断言。原始探针与日志位于 `tmp/docs-artifacts/subtask_cc35ca1d/` 的 `et06_legacy_fixture.rs`、`load.log`。
- 使用缓存中的 schema 66 Editor 做无头回放，执行两次 `me-editor.exe --nographics --verify-canvas-event-trigger --project <验证项目> --scene assets/scenes/ET-06-legacy.mscene.<ron|bin> --canvas-event-script <steps.json> --canvas-event-trigger-report <报告路径>`，两次均退出 0。验证项目复制最终输入与侧车，并使用 Cook 分片提供的原样 Receiver。先在 `(300,150)` 按下／抬起建立捕获，再在 `(220,40)` 按下／抬起。两份输入均在第二次按下／抬起命中并捕获 C，Trigger 回调各 0，唯一成功事件为 C 的 `BuiltInAction`。逐项回执校验 `python tmp/docs-artifacts/subtask_cc35ca1d/current-loader/check_trace.py` 退出 0。Editor 可执行文件 SHA-256 为 `61ec6389292bc9d2e3486287ac58ac3210c221c6953e4b002becf81aee37711a`，两份事件报告 SHA-256 均为 `4c8b751c8d5c13c36d8630ebe9f9a0f60d80a9c939fd5d42596aa25dc7027b5e`。回放输入、退出码和报告位于 `tmp/docs-artifacts/subtask_cc35ca1d/current-loader/`。

Cook 项目分片提交 `86fe3f8df135fbfb9e4519053ecc3aee07d00da4` 的 `Receiver.js.meta` 提供夹具引用的 GUID。该提交的 `Receiver.js` 只有五种 Trigger 方法，现有 `onCanvasClick` 位于同项目 `Button.js`。Cook 项目分片需在 `Receiver.js` 提供 `onCanvasClick(ctx)` 并沿用 `BuiltInAction:${ctx.slotId}` 日志，QA 才能把脚本日志列为通过。核对方法为 `git show 86fe3f8:assets/canvas-event-trigger/assets/scripts/Receiver.js` 和同目录的 `Button.js`，两条命令均退出 0。

待批次验证使用同一 Cook 工程对两个旧输入各开新会话，执行 `Down(220,40) → Up(220,40)`。逐份核对 Trigger 成功回调 0、按钮动作 1、C 文本从 `0` 变为 `1`，并在 Cook 项目补齐脚本后核对唯一一条 `BuiltInAction:7`。作者操作、生产 Cook 和 Editor／Player 双端回放纳入 ET-06 集成批次。

暂存差异检查与 `npm run check:asset-meta` 均退出 0。另从暂存区核对两份夹具、各自的 Scene 侧车、唯一 GUID 和 BIN 文件头，退出 0。
