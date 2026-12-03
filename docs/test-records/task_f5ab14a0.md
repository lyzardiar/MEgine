# task_f5ab14a0 2D 粒子 Inspector 窄栏曲线弹窗

## 实现范围

- `crates/me-editor/src/keyboard.rs` 在曲线弹窗打开时优先路由其键盘输入。基线中所选实体同时有 Camera Stack，其键盘导航截获了 Tab。
- `crates/me-editor/src/inspector_particle_2d.rs` 按标题、草稿区、底栏排列焦点。草稿控件以未滚动坐标登记，Tab／Shift+Tab 按当前偏移将目标显露到裁剪区域。
- `crates/me-editor/src/inspector_particle_2d_curve.rs` 在可用宽度低于 200 px 时将键选择和增删按钮拆成两行。底栏位于草稿裁剪区外。
- `crates/me-editor/src/inspector_particle_2d_tests.rs` 在 200 × 280 px 布局中通过编辑器输入路由检查滚轮、正反向 Tab、数值键获焦和底栏命中。保留原用例对换选和 Play 锁定的断言。

## 基线复现

以 `f75e133` 为基线，在原用例增加临时诊断。裁剪区高 126 px，草稿高 398 px，可滚动 272 px。18 次 Tab 全部停留在 Cancel，偏移为 0，测试退出 `101`。参考 `docs/test-records/task_4993d2c2.md`。

## 本次检查

```powershell
cargo test --locked --offline -q -p me-editor --bin me-editor --message-format=short -- particle_2d_inspector_narrow_rows_tab_and_play_lock particle_2d_inspector_curve_and_gradient_drafts_apply_cancel_and_validate_keys
git diff --check
```

Cargo 退出 `0`，2 通过、0 失败。200 px 用例确认滚轮可到达末尾 Alpha 键，Tab／Shift+Tab 可聚焦草稿键值，Apply／Cancel 可命中且位置固定。草稿 Apply、Cancel、校验与撤销回归通过。差异检查退出 `0`。

原始证据位于主工作区 `tmp/docs-artifacts/particles-2d-curve/task_f5ab14a0/`。其中 `baseline.log` 的 SHA-256 为 `708da6786de9335c4029338065e7c63c2c823ea0e53f1e649b84be37e069141c`，另有 `baseline-exit.txt`、`unit.log` 和 `unit-exit.txt`。

`unit.log` 的 SHA-256 为 `4dbef85bdfeca4c52860dbbaca95f98cac5685b1e79879a2a9230e205c18668b`。

## 待批次验证

按 `docs/designs/particles-2d-ue.md` 的 P2D-10 验证 Default 和 2 by 3 布局下的离屏截图、错误提示折行与 Scene 播控输入隔离。此次风险集中在曲线弹窗覆盖其他 Inspector 控件时的焦点切换。
