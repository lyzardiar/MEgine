# task_ae36781a Scrollbar Prefab 归档绑定夹具

## 变更与范围

- `crates/me-scene/src/format/prefab_instance_tests.rs` 给共用 Prefab 模板补齐 `UiScrollbar`。Handle 指向带 `RectTransform` 和 `UiImage` 的子节点，ScrollRect 指向同 Canvas 内独立的 Clamped 目标及其内容节点。
- 保留 `CanvasBindingSlot::ALL` 全量断言，并直接核对每个运行时绑定保存的目标句柄和稳定 ID。新增两槽另外验证可解析性。覆盖多个实例、复制、场景快照恢复、RON／二进制场景往返和源 Prefab 状态变化。

## 校验回执

- `rustfmt --edition 2024 --config skip_children=true --emit stdout crates/me-scene/src/format/prefab_instance_tests.rs` 退出 `0`，只解析语法，保留原文件格式。
- `git diff --check` 退出 `0`。
- 复用共享 `target/`，定向运行 Prefab 两条原失败用例和六条 SB-05／SB-08 归档用例。

```powershell
cargo test -q -p me-scene --message-format=short --lib --test canvas_scrollbar_archive -- prefab_links_roundtrip_copy_and_restore_without_sources prefab_registry_tracks_four_states_and_rename_read_only sb05_ sb08_
```

退出 `0`。Prefab 单测 2 通过、0 失败、268 筛除。Scrollbar 归档测试 6 通过、0 失败，其中 SB-05 两条、SB-08 四条。两条 Prefab 用例的临时夹具由测试清理。原始回执在 `tmp/docs-artifacts/task_ae36781a/targeted-tests.log`，SHA-256 为 `a5bb968e9e6c1d442865bf28ba69de62f7aae3195649728723d4810b80df5742`。

本次只调整测试夹具。Editor／Player 的输入和离屏绘制仍按候选验证批次执行。
