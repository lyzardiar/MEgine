# subtask_7ba65484 · Input Actions 草稿、独立历史与绑定事务

## 变更路径

- `crates/me-editor/src/main.rs` 注册数据模块。
- `crates/me-editor/src/input_actions_ops.rs` 提供工程草稿、名称输入校验、编辑命令、独立历史和工程文件读写。
- `crates/me-editor/src/input_actions_ops/bindings.rs` 提供双槽标识、跨组提示、覆盖对比和恢复变更回执。
- `crates/me-editor/src/input_actions_ops/tests.rs` 覆盖 IAB-01 数据层及绑定事务。

## 面板与薄接入契约

- 每个项目共享一个 `InputActionsDraft::open(project_root: &Path) -> Self`。用 `access() -> DraftAccess` 区分 `Preview`、`Editable`、`Unreadable`，用 `project_file() -> &Path` 识别资源入口，用 `load_error() -> Option<&ActionStorageError>` 显示读取失败原因。
- `model() -> &InputActionAsset` 提供始终有效的展示模型，`edit(InputActionsEdit) -> Result<bool, DraftError>` 返回是否提交了模型变更。名称编辑返回 `Ok(false)` 时，从 `validation_errors() -> &BTreeMap<NameField, NameError>` 读取原输入及错误，按字段回显。新建名称使用 `NewMap`、`NewAction(map)`，现有行使用 `Map(map)`、`Action { map, action }`。取消单个错误输入调用 `revert_name_input(NameField)`。
- `create() / save() -> Result<(), DraftError>` 分别对应显式建档和保存。`is_dirty()` 驱动关闭确认，`can_save()` 驱动保存按钮。Discard 调用 `discard()`，Cancel 维持当前草稿。面板快捷键调用 `undo() / redo() -> bool`，用 `history().can_undo() / can_redo()` 控制按钮。
- 工程槽位用 `BindingSlot::new(map, action, index)` 标识。调用 `edit(InputActionsEdit::Bind { slot, binding, policy })`，从 `DraftError::Binding(BindingError::SameMapExactConflict { conflicting_action, conflicting_slot })` 渲染同组冲突卡。确认时以相同候选和新策略重试，取消直接关闭卡片。组名或动作名修改后更新已选槽位标识。
- `shared_trigger_slots(&InputActionAsset, &BindingSlot, InputBinding) -> Vec<BindingSlot>` 可传草稿模型或运行态 `ActionBindings::effective()`。运行态用 `compare_binding(&ActionBindings, &BindingSlot) -> Option<SlotComparison>` 读取工程默认、有效值和显式覆盖，用 `reset_overrides(&mut ActionBindings, OverrideReset<'_>) -> Result<Vec<OverrideChange>, BindingError>` 获取单槽、动作、组或全工程恢复变化，回执包含联动槽。运行时锁存、监听和覆盖持久化由现有运行时接入负责。

## 定向检查

- 命令 `cargo test -q -p me-editor --bin me-editor input_actions_ops::tests`。
- 范围为 IAB-01 只读预览零写盘、原子建档、名称阻保存、双槽保存重读、独立撤销／重做和草稿丢弃。另核对场景哨兵、无 sidecar、损坏及过期文件保护、组内冲突三策略、跨组共享和覆盖恢复。
- 实现提交 `76a1770ba2efc3bb16a94254e571eaf53696c0de`。共享 Debug 缓存下通过 4 项，失败 0 项，过滤 347 项，退出码 `0`。现有 `polygon_vertices.rs` 与 `inspector_skin2d/actions.rs` 各报一条未使用代码警告。
- 原始回执 `tmp/docs-artifacts/subtask_7ba65484/iab01.log`。
- 日志 SHA-256 为 `2ab6d2522b8821162681402a06a973349b62963a74fd44b894cab2ce9d3f16b3`。
- Rust 语法解析、暂存差异检查、提交钩子的架构与资产元数据检查通过。

## 待批次验证

- 三个界面入口共享一个草稿、保留键与捕键、关闭确认条、Play 期间的工程文件只读保护，以及双端运行态交互。此提交提供数据层，范围内未接入 UI 或宿主路由。
- 工程文件读写在同一 Editor 进程内串行，保存前核对磁盘字节版本。外部进程在版本检查与原子替换之间同时写入时仍存在竞争窗口。
