# subtask_8b0accc5 LOD Group Inspector 与作者事务

- `crates/me-editor/src/inspector_lod_group.rs`、`crates/me-editor/src/inspector_lod_group/input.rs` 实现阈值条、纵向作者字段、成员选择、级增删、参考球编辑和 Scene 临时预览。菜单、指针、键盘和 Inspector 滚动接线位于 `crates/me-editor/src/`。
- `crates/me-scene/src/lod_group_transaction.rs` 接入事务、撤销重做与 Prefab 字段跟踪。重算把有效网格局部 AABB 的八角沿局部层级变换到组空间，合并后一次写入中心和直径。

## 本次快速检查

| 命令或操作 | 实际结果 |
| --- | --- |
| Inspector 源码契约核对 | 通过，退出码 0。核对 10 个探针 ID、Remove LOD → Add LOD → Reference Sphere → Scene Preview 的源码顺序、24 px 行高和 8 px 内边距。 |
| `cargo check -p me-editor --message-format=short` | 首轮退出码 101，共享缓存复用了缺少新事务接口的 `me-scene` 元数据。刷新该包输入时间戳后复查通过，退出码 0，耗时 1 分 29 秒。复查覆盖 `ab36b9c`，Scene 宿主来源为 `299b6b7`。 |
| 同批探针的定向 Editor 编译回执 | 首轮退出码 101，`SetLodGroup` 的事务封套尝试 Serde 编码运行时组件。本单已用 `#[serde(skip)]` 修正，作者数据继续走稳定 ID 场景归档。 |
| 同批 LD-07 离屏探针，基线 `efd4d45` | 退出码 1，4 组通过。关闭成员选择菜单后，同帧 Tab 仍使用菜单展开时的布局。已按当前菜单状态过滤临时焦点项，待对组合候选复跑。报告 SHA-256 为 `A8849387540168B2D8495D182EB4EFB643F60E2B9468071966273721405A5FAF`。 |
| `git diff --cached --check` | 通过，退出码 0。 |
| `git diff --cached --name-status -- docs` | 退出码 0，仅新增本任务记录。 |
| 提交门禁 | 架构与资产配对检查通过。 |

## 待批次验证

- LD-07 与 LD-UE-01 由同批探针在 `880×640` 的 `200 px` Inspector 运行。核对控件与裁剪交集、24 px 行高、Tab 滚动、阈值条撤销、1／8 级边界、缺失引用、Play／Pause 和预览隔离。
- 使用含探针的候选 Editor 在后台复跑 `me-editor.exe --nographics --verify-static-mesh-lod tmp/docs-artifacts/static-mesh-lod --no-gpu-timestamps`。首轮报告位于探针工作树的 `tmp/docs-artifacts/static-mesh-lod/subtask_8129b456-local-probe/ld-07-editor-report.json`。本单快检没有生成离屏图像。
