# subtask_5ce8ba39 · 区域定向力 Inspector

实现范围为 Editor 的 `Component > Physics 2D`、`Add Component > Physics 2D` 和 `Area Directional Force 2D` 组件卡。添加、启用、删除和受影响层使用 Canvas 组件事务。角度与力沿用共享规范化。同实体 Collider、RigidBody 和碰撞掩码由原卡片管理。

## 路径

- `crates/me-editor/src/physics_2d.rs` 与 `physics_2d/{area_force,form,focus,popup}.rs` 涵盖菜单、字段、状态、焦点与掩码草稿。
- `crates/me-editor/src/{controls,controls_ctx,keyboard,menus,scene_document,state,theme_ext,workspace}.rs` 接通输入、弹层关闭、选择切换和滚动定位。
- `crates/me-editor/src/physics_2d/area_force/tests.rs` 提供 AF-04 的无头 Editor UI 树与真实输入路由检查。

## 复现

```powershell
cargo test -q -p me-editor physics_2d::area_force::tests
git diff --cached --check
git diff --cached --name-status -- docs
npm run check:asset-meta
```

- `af04_layout_keyboard_and_mask` 检查 300/280/200 逻辑 px 的标签和输入框位置、200 px 正逆 Tab 与滚动、折叠跳过字段、Layer 31 可见性、取消与确认回焦、草稿提交数和撤销重做。
- `af04_menu_transactions_validation_and_read_only` 检查两条添加路径、重复禁用、有限数校验、字段及键盘删除事务、Play/Pause/Step 只读、Stop 恢复和保存重开。
- `af04_status_priority` 检查九种 Inspector 状态与重叠失效条件的优先级。

暂存差异检查与资产配对检查通过，退出码均为 0。资产检查覆盖 77 个资产，缺失、未跟踪和错误均为 0。文档暂存列表仅包含本任务记录。候选 `fe3aa58082be27c99427f0ee3b2858888f07e608` 的 AF-04 定向测试退出码为 0，3 通过、0 失败、0 忽略，309 个无关用例经筛选。保存重开证据为 `tmp/docs-artifacts/subtask_5ce8ba39/author-55584.mscene.ron`。

首次定向命令退出码为 1，`me-scene` 编译报告 7 处错误，找不到当前物理源码已提供的 `AreaDirectionalForce2D` 和 `body_area_force_contributions`。更新本工作树 `crates/me-physics/src/lib.rs` 的本地修改时间后，以同一命令复用共享缓存重跑通过。

待批次验证为冻结候选的渲染走查、Scene 箭头及 Game/Player 对照和旧档跨版本对账。焦点和矩形测试使用逻辑尺寸，像素样式由视觉走查验证。
