# subtask_ea6f3302 · RuleTile 变体创建、Inspector 与资产撤销

## 变更范围

- `crates/me-editor/src/rule_tile_variant.rs` 和 `rule_tile_variant/{input,ui,tests}.rs` 实现独立变体草稿、按 GUID 的基础和 Sprite 切片选择、按稳定规则 ID 的编辑事务、资产快照 Undo／Redo 及 200 px Inspector。
- `crates/me-editor/src/{rule_tile_actions,rule_tile_create,rule_tile_ui,context_menus,control_actions,inspector_panel}.rs` 复用 RuleTile 创建对话框、主题控件及资产历史，并接入 Assets > Create > 2D。
- `crates/me-editor/src/{controls,controls_ctx,keyboard,main,menu_engine,menus,scene_ops,workspace}.rs` 接入鼠标、滚动、键盘焦点、Play／Pause 和弹出选择器。
- `crates/me-editor/src/{tile_palette,tile_palette_assets}.rs` 复用现有索引、源 Sprite 诊断和 Atlas 查询。Scene 格诊断由 Palette 子单接入。
- `crates/me-asset/src/rule_tile_variant.rs` 复用原子替换并在发布前复查目标资产和侧车快照。

## 验证

| 命令或操作 | 实际结果 |
| --- | --- |
| `git diff --check` | 通过，退出码 0 |
| `git ls-remote origin refs/heads/agentcrew/task_1e59dd02` 和 `git diff a83ce37 HEAD -- docs/designs/tilemap-rule-tile-variant-ue.md` | 通过，退出码 0，当前规格与远端 `a83ce377891ed1ab68c85f2bb9ab7f62cd924e41` 一致 |
| `python -` 静态核对 `rule_tile_variant/{input,ui}.rs`、`context_menus.rs`、`controls.rs` | 通过，退出码 0。核对 200 px 预算、24 px 动作、独立控件 ID、启用焦点顺序和预览状态分支 |
| 首次 `cargo check -p me-editor --message-format=short -q` | 退出码 1。修正提示控件参数与 Sprite 查询返回类型，刷新本工作树的资产和渲染依赖时间戳以便共享缓存复检 |
| `cargo check -p me-editor --tests --message-format=short -q` | 退出码 1。依赖 `me-scene` 读取的共享缓存元数据缺少本分支已有的 `TileAssetIndex::iter_rule_tile_variants`、`ResolvedTileAsset::Variant` 和 `RuleTileGroups::from_index` |
| `cargo check -p me-editor --tests --message-format=short -q --config 'profile.dev.package.me-asset.debug=1' --config 'profile.dev.package.me-render.debug=1'` | 通过，退出码 0。复用共享 target，单独更新两个直接依赖的元数据指纹。只有现有 `polygon_vertices.rs:61` 未读字段警告 |
| 提交门禁 `check-arch` 和 `check:asset-meta` | 通过。25 个 crate，30 条软限警告。59 件资产，缺失与错误均为 0 |

## 探针入口

- 菜单命令 `AssetCreate_RuleTileVariant`，创建基础 `RuleTileCreateVariantBasePick`，复用 `RuleTileCreateName` 和 `RuleTileCreateConfirm`。
- Inspector 根 `RuleTileVariantInspector`，变更基础 `RuleTileVariantChangeBaseBtn`，定位基础 `RuleTileVariantLocateBaseBtn`，确认和取消 `RuleTileVariantConfirmBaseBtn`、`RuleTileVariantCancelBaseBtn`。
- 槽按钮 `RuleTileVariantChooseSprite_<槽>`、`RuleTileVariantLocateSprite_<槽>`、`RuleTileVariantClearOverride_<槽>`、`RuleTileVariantPreview_<槽>`，槽使用 `Default` 或十进制稳定规则 ID。选择项 ID 为 `CanvasPick_<按钮ID>_<GUID>` 或 `CanvasPick_<按钮ID>_<GUID>~<slice_id>`。
- 写盘按钮 `RuleTileVariantApplyBtn`、`RuleTileVariantRevertBtn`。焦点位于 Inspector 时，使用 Ctrl+Z／Ctrl+Y 验证发布历史。

## 待批次验证

- `cargo test -p me-editor rule_tile_variant::tests` 执行隔离项目中的创建、草稿历史、外部改写和窄栏命中断言。本轮范围为单包类型检查与静态检查。
- 使用冻结 Editor 和配套夹具复跑 RV-UE-01～03，核对 880×640 窗体的 200 px 实际裁剪与输入命中、Palette 和 Scene 发布代际、独立包结果。Slot Preview 为条件式静态取图，Scene 的实际命中、姿态和碰撞由 Palette 接入验证。
- 本轮无持久化原始产物。批次离屏证据写入 `tmp/docs-artifacts/tilemap-rule-tile-variant/`。

## 父分支合入复检

- `git merge -X ignore-cr-at-eol agentcrew/task_fbd4d61b` 合入 `7227fcfb1ffd5321f496a90487f76205d83c21f0` 时，`crates/me-editor/src/tile_palette_assets.rs` 出现一处文件冲突，初次合入退出码 1。
- 保留父分支的变体 Palette 默认图、基础校验和回退逻辑；Sprite 解析复用父分支的成功结果转换，并保留 Inspector 所需的错误原因。静态接线检查通过，核对 12 个探针控件和 GUID／切片选择键。暂存差异检查通过，退出码 0。
- 合入后首次执行上表带两个依赖 Debug 配置的 `cargo check -p me-editor --tests`，退出码 1。共享 `target/debug/build` 下 `windows-link`、`unicode-ident` 的依赖文件写入报 Windows 错误 3。原命令重试通过，退出码 0，报告父分支探针未使用的 `PathBuf` 与既有未读字段两条警告。
- 提交门禁通过。架构检查覆盖 25 个 crate，31 条软限警告；侧车门禁覆盖 59 件资产，缺失与错误均为 0。父分支头已验证为合并提交的祖先。
