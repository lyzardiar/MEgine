# task_bb6d1f97 2D 粒子序列帧填充按钮键盘焦点

## 变更范围

- `crates/me-editor/src/keyboard.rs` 让已聚焦的粒子 Inspector 控件先收到 Tab、Enter 和空格键。基线夹具在同一实体上挂有 2D 相机和粒子组件，相机堆叠先处理 Tab，粒子焦点因此停留在启用复选框。
- `crates/me-editor/src/inspector_particle_2d_tests.rs` 扩展原定向用例。200 px Inspector 内的填充按钮为 184×24 px，按 Tab 聚焦后按钮中心可命中。按 Enter 得到与整图拖放相同的六个升序切片，外层 Sprite 引用一致。撤销栈增加一笔 `Fill Particle Flipbook Slices`，再次按 Enter 不增加事务，撤销和重做恢复整表。
- 对照 `docs/designs/particles-2d-flipbook-ue.md` §1.2、§4.2 和 `docs/test-records/task_4993d2c2.md` 的基线复现。

## 无头定向验证

```powershell
cargo test --locked --offline -q -p me-editor --bin me-editor --message-format=short -- flipbook_project_fill_drop_reorder_and_recovery_are_atomic
cargo test --locked --offline -q -p me-editor --bin me-editor --message-format=short -- inspector_particle_2d::tests::flipbook_ particle_2d_inspector_narrow_rows_tab_and_play_lock
```

- 指定用例单独运行 1 项通过，退出 `0`。同包定向回归 5 项通过，退出 `0`，覆盖 4 项 Flipbook 用例和此前失败的曲线弹窗 Tab 滚动用例。
- 原始记录位于 `tmp/docs-artifacts/task_bb6d1f97/`。`focused.log`、`focused.exit` 为指定用例结果，`unit.log`、`unit.exit` 为定向回归结果。

## 待批次验证

键盘路由调整会同时覆盖打开曲线编辑器时的焦点导航。批次可复核已有相机堆叠和粒子 Inspector 键盘交互，以及 Flipbook 离屏 Editor／Player 验收矩阵。
