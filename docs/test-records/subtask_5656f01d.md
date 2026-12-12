# subtask_5656f01d · 2D 粒子拖尾 Inspector

## 变更与验证范围

- `crates/me-editor/src/inspector_particle_2d_trails.rs` 新增 Trails 分组、独立开关、响应式字段、渐变色带、范围反馈和修复草稿接入。
- `crates/me-editor/src/inspector_particle_2d{,_ui,_fields,_curve}.rs` 接入粒子组件事务、Tab 与滚动、共享渐变弹层及 Play 作者快照。`crates/me-editor/src/screen_reader/shell.rs` 公布复选框状态和分组展开状态。
- `crates/me-editor/src/particle_prefab.rs` 接入 `particle_system_2d.trails` 的 Prefab Apply／Revert。测试位于 `crates/me-editor/src/inspector_particle_2d_trails_tests.rs`，由 `inspector_particle_2d_tests.rs` 注册。
- 对照 [获批 UE](../designs/particles-2d-trails-ue.md) 的 PT2-U01～03、U05。作者数据使用 pt2-sim 的 `ParticleTrails2D` 和 pt2-archive 的 `PrefabParticleField::Trails`。

## pt2-preview 控件入口

| 操作 | UiTree ID |
| --- | --- |
| 折叠、启用 | `Particle2DFoldTrails`、`Particle2DTrailsEnabled` |
| 数字 | `Particle2DField_trails.max_points_per_particle`、`Particle2DField_trails.min_vertex_distance`、`Particle2DField_trails.width` |
| 渐变 | `Particle2DTrailsEditGradient`、`Particle2DCurvePopup`、`Particle2DCurveScroll`、`Particle2DCurveKey_<index>` |
| 渐变编辑与确认 | `Particle2DField_key.t`、`Particle2DField_key.rgba[0..3]`、`Particle2DCurveInsert`、`Particle2DCurveDelete`、`Particle2DCurveApply`、`Particle2DCurveCancel` |
| 修复 | `Particle2DRepair`、`Particle2DRepairApply`、`Particle2DRepairCancel` |
| Prefab | `Particle2DPrefabOverrides`、`CanvasPick_Particle2DPrefabOverrides_ApplyTrails`、`CanvasPick_Particle2DPrefabOverrides_RevertTrails` |

## 本次快速检查

- `git diff --cached --check` 和 `git diff --cached --name-status -- docs` 均退出 `0`。暂存文档只有本记录。
- `cargo test -q -p me-editor --bin me-editor particle_2d_trails` 在父分支 `ccda0d0` 上无头复测，4 项通过、0 项失败，退出码 `0`。覆盖 200／360 px 命中、Tab 与弹层滚动、数值与渐变边界、事务、撤销重做、非法值修复、Play 锁定、RON／BIN 保存重开及 Prefab Apply／Revert。
- 首轮使用 pt2-sim `8cc4004` 和与 pt2-archive `7c5a4f9` 一致的归档输入，3 项通过、1 项失败，退出码 `101`。复选框尺寸已通过同步 Taffy 布局的接口修复，集成复测覆盖该回归。

## 待批次验证

- pt2-preview 在集成候选上执行 `--nographics --verify-particles-2d` 和 200 px 离屏抓帧，核对 Ready／F0、暂停、重播、会话统计和像素。pt2-archive 提供旧 RON／v72 BIN 固定迁移输入与归档验证。
- 单包用例的临时场景及 Prefab 位于 `tmp/docs-artifacts/subtask_5656f01d/`，由测试清理。集成抓帧证据由 pt2-preview 留存。
