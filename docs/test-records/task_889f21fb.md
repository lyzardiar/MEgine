# task_889f21fb · Canvas Scrollbar 组件模型、稳定引用与归档

## 合流范围

- `crates/me-scene/src/{canvas_controls,control_bindings,canvas_transaction,record_keys,removed_entity,scene_copy}.rs` 提供共享作者字段、两类绑定槽、目标诊断、删除恢复和子树复制。复制直接复用快照已捕获的绑定，并为子树外目标记录作者 ID。显式 `Missing(id)` 保留，清空绑定才进入独立模式。
- `crates/me-scene/src/format.rs`、`format/{binary,canvas_bindings,legacy/v39}.rs` 与 Prefab 引用／字段接线共用 `ui_scrollbar` 和第二遍解算。新写入使用 `MSCENE40`，旧 `MSCENE39` 按冻结布局内存迁移；旧 RON 缺字段时为 `None`。
- `assets/canvas-scrollbar/assets/scenes/` 提供 400×300 共用 `Main.mscene.ron` 及旧 `Legacy39.mscene.{ron,bin}`，各带对应 sidecar。完整旧二进制由归档子单使用 `8bd5bfafc1beea0fc600f1125ea9a107eb58d207` 的写入器生成，父分支核对旧 RON 来源字节一致后，将固定二进制与 `.meta` 纳入版本。新检出可直接执行归档测试。
- 固定 MSCENE39 的 SHA-256 为 `03d7c7e60578b8e3d39f02e0d9605491f394c72e1417cd553aeaf725917ab7eb`。旧 RON 的 SHA-256 为 `7fa0aabe9d074be86a096e726967c520dff378df22c5b912de1f2b301befaf67`。来源、编码器及子单回执见 `subtask_7d6e8621.md` 和 `assets/canvas-scrollbar/encode-legacy39.ps1`。

## 父分支验证

- `git merge-base --is-ancestor` 对 `f4df95e`、`e4673c2`、`06c86f7` 均退出 0，三项实现已进入合流基准 `c8c0c7c`。`git diff --cached --check`、`npm run check:asset-meta` 均退出 0。旧文件头为 `MSCENE39`，三个夹具 sidecar GUID 各自独立。

- `cargo test --locked --offline -q -p me-scene --message-format=short --config profile.test.package.me-script.debug=0 --config profile.test.package.me-scene.debug=0 --test canvas_scrollbar_archive -- --test-threads=1` 退出 0，6 项通过，0 项失败。覆盖 SB-08 的旧 BIN／RON 等值且不改原文件、新场景 RON／BIN 和 Prefab 往返、Play 快照作者数据和历史；覆盖 SB-05 的同名新实体不接管、保存重开保留 Missing、Undo 重绑新句柄、Redo 再断链及整树／跨场景复制。日志 `tmp/docs-artifacts/task_889f21fb/integration.log`，SHA-256 `df0584f76d22d23de156f469fa2a685845360dc09369a81ef55b76a897aa6a73`。

- `cargo test --locked --offline -q -p me-scene --message-format=short --config profile.test.package.me-script.debug=0 --config profile.test.package.me-scene.debug=0 --lib -- scrollbar --test-threads=1` 退出 0，9 项通过，0 项失败。覆盖绑定诊断、默认值与钳制、删除恢复、MSCENE40 和 Prefab 字段补丁。日志 `tmp/docs-artifacts/task_889f21fb/unit.log`，SHA-256 `7eff6b0b4d4727ba9ce2fd60fba9a309d59e1d0ca6642599eeab444d69165b71`。

## 候选交接

运行时与 Inspector 可使用 `UiScrollbar`、`ScrollbarAxis`、`CanvasBindingSlot::{ScrollbarHandle, ScrollbarScrollRect}`、`resolve_scrollbar_scroll_rect` 与 `CanvasComponentEdit::Scrollbar`。双端验收以 `assets/canvas-scrollbar/meproject.ron` 为项目入口，在项目内 `assets/scenes/` 取共用场景和 `Legacy39.mscene.ron`／`Legacy39.mscene.bin` 对照组。运行时捕获、输入路由、绘制、焦点、实际 Play／Stop 宿主和既有控件回归由 `task_e7783d35` 使用同提交 Release Editor／Player 按 `docs/designs/canvas-scrollbar.md` §6 执行。
