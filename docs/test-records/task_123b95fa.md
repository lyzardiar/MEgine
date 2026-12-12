# task_123b95fa｜2D 区域效应器窄栏回归

## 修复范围

- `crates/me-editor/src/physics_2d/area_force.rs` 使用共享 Inspector 标题组件的换行布局。共享组件在窄栏把 `::lbl` 移到 `::title` 容器内，旧逻辑仍从标题栏直接查找 `::lbl`。前序 `18fe4b2` 在该查找处触发 panic，未进入键盘与遮罩断言。
- `crates/me-editor/src/physics_2d/area_force/tests.rs` 按共享组件的实际节点结构定位标题。回放检查 300、280、200 逻辑 px 的完整标题、边界和命中区，验证 200 px 的换行、正逆 Tab、自动滚动、折叠、Layer 31、取消回焦、Apply 单笔提交和撤销重做。
- 对照 [AE2-U01 至 U07](../designs/area-effector-2d-ue.md#5-无头验收)，复用前序 QA 原 Editor 定向过滤范围。

## 定向验证

```powershell
cargo test -q --locked -p me-editor --bin me-editor --message-format=short -- physics_2d::area_force::tests physics_2d::wireframe::area_tests composite_scene::tests --show-output
git diff --cached --check
git diff --cached --name-status -- docs
```

- 前序 `docs/test-records/task_e6fb9c51.md` 可从 `git show 4e070ea:docs/test-records/task_e6fb9c51.md` 查询。其 `18fe4b2` 定向结果为退出 101，12 通过，1 失败。
- 本次首轮退出 101，12 通过，1 失败。标题构建已通过，200 px 静态布局检查在 570 px 窗高下碰到视口裁剪。静态几何检查改用 700 px 窗高，键盘和遮罩回放保留 570 px 窗高。首轮日志为 `tmp/docs-artifacts/task_123b95fa/area-editor-tests-first.log`。
- 复跑退出 0，13 通过，0 失败，436 过滤。`af04_layout_keyboard_and_mask` 通过。300／280／200 px 标题均可定位，200 px 正逆 Tab、滚动和折叠通过。Layer 31 可达，取消回焦且零事务，Apply 单笔提交，撤销和重做通过。
- 复跑日志为 `tmp/docs-artifacts/task_123b95fa/area-editor-tests.log`，SHA-256 `bf6da961e5b1de8e04f65e72f992277d7320b1e1efd321fa19f73c368db14af8`。
- 暂存区两条 Git 检查均退出 0，`docs/` 仅新增本记录。
- 待批次验证为候选 Editor／Player 离屏画面与生产包运行。无头回放通过 UI 树和输入路由验证，实际字体渲染、线型和 Player 画面由候选批次覆盖。
