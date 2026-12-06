# task_98a4b5b5 · LineRenderer2D 与 Scene 折点编辑

## 集成范围

- `crates/me-render/src/line_renderer_2d.rs` 按作者世界 XY 点序生成恒定全宽描边。使用实体世界 Z、既有世界排序键和 SortingGroup，在 Camera/Game、相机栈及 Frame Debug 的世界流中以独立种类连续提交。几何诊断记录有效边数和切平角的作者索引。
- `crates/me-scene/src/format.rs`、`format/{binary,legacy,spawn,upgrade}.rs` 及事务模块共享作者组件快照。新二进制为 `MSCENE62`，保留 `MSCENE61` 和更早的解码链。`format/fixtures/line-renderer-legacy-v61.{ron,bin}` 来自 `6bf8a3eece9a5ed891de11951177e576213c6b72` 的 DD-06 旧编码结果。夹具含 16 个实体，保留原始字节。点序与字段用于 RON/BIN、复制、删除恢复和 Prefab。
- `crates/me-editor/src/inspector_line_renderer_2d.rs` 及同名目录承载 Inspector、Scene 与输入回放。Inspector 与 Scene 共用作者索引。拖动预览留在作者工具中，释放通过完整组件事务提交。Game 和保存读取已提交状态。父任务修正 `crates/me-editor/src/headless_line_renderer_2d.rs` 对作者回放模块的调用路径。
- `crates/me-ui-bridge/src/line_renderer_2d_evidence.rs` 及 `line_renderer_2d_evidence/fixtures.rs` 定义 256×256 共用场景、探针和逐状态报告。夹具复制 Sprite 源及其引用的法线图和 `.meta`，排序遮挡场景使用 Unlit。`crates/me-editor/src/headless_line_renderer_2d.rs` 取 Game 输出并附 LR-05 Scene 证据。`crates/me-player/src/line_renderer_2d_evidence.rs` 取离屏 Player 输出并通过正式路径载入 BIN。Editor 用独立进程重开 RON。
- 当前分支包含渲染 `22d1157`、归档 `c192e8e`、作者工具 `a808cbb` 和验收驱动 `308603a`，四条 `git merge-base --is-ancestor <commit> HEAD` 均退出 `0`。

## 子任务已执行的针对性检查

| 覆盖 | 命令 | 实际结果 |
| --- | --- | --- |
| LR-01～04 几何、离屏像素、排序与 Frame Debug | `cargo test -q -p me-render --lib line_renderer_2d` | 4 通过，退出 `0`。含开放、闭合、线宽、尖角、切平、退化、alpha 接缝、Sprite 遮挡、SortingGroup 与相机栈。见 `subtask_05e760b1.md`。 |
| LR-05 真实 Scene 输入与事务 | `cargo test -q -p me-editor line_renderer_2d_authoring_offscreen` | 作者子任务在联检快照上 1 测试、26 条判定通过，退出 `0`。证据 `G:/work/github/MEgine/tmp/docs-artifacts/subtask_70438860/report.json`，SHA-256 `5edf67f5deb6d675fefbbaf3decb9108ed709d9cdedf4a5fcaf6fdf942aba88c`。 |
| LR-06 保存、重开、迁移和原子失败 | `cargo test -q -p me-scene --lib format::` | 折线新增 4 例均通过。归档子任务全过滤范围 258 通过、2 失败，退出 `101`。见 `subtask_bdeec929.md`。 |

归档子任务的两条失败为 `prefab_links_roundtrip_copy_and_restore_without_sources` 和 `prefab_registry_tracks_four_states_and_rename_read_only`。均在 `crates/me-scene/src/format/prefab_instance_tests.rs:63` 对缺失绑定执行 `unwrap()`。基线夹具已缺少 `CanvasBindingSlot::ALL` 所要求的 Virtual List 绑定，归档子任务完成了静态核对。复现命令为 `cargo test -q -p me-scene --lib format::prefab_instance_tests`。

## 父分支检查

- `git diff --check`、`git diff --check 7f444e6...HEAD` 和 `python scripts/check-arch.py` 均退出 `0`。架构检查覆盖 26 个 crate，报告 45 条文件行数软限制警告。
- `cargo check -p me-editor --message-format=short` 与 `cargo check -p me-player --message-format=short` 均退出 `0`。使用受管队列和继承的共享 `G:/work/github/MEgine/target`，完成双端无头入口、作者工具、归档和渲染依赖的类型检查。
- `cargo test -q -p me-ui-bridge --lib line_renderer_2d_fixture_geometry` 退出 `0`，1 通过、0 失败、164 过滤。覆盖 30 个夹具状态的场景构造、折线字段、几何图元数和指定的有效边数。
- `Get-FileHash -Algorithm SHA256` 实测两件旧档与 DD-06 原始产物逐文件哈希一致。BIN 为 `a9e0b74c0242fbd1317e36ba12e501e129513f90f086bb97e9e8156cad3425b7`，RON 为 `8f0aa0ed42f8c3644ccb3055b76d7102b43b41ecf268995f5c2fcb898919acbf`。本轮复核子任务 LR-05 报告实有 26 条通过判定、4 张 PNG 引用。

## 共享候选复现

在包含本任务交付提交的同一集成版本上，使用 `candidate-validation` 冻结或复用成对的 Release 可执行文件。从该版本的仓库根目录执行，`<shortSha>` 替换为候选的集成短 SHA。

```powershell
& 'G:/work/github/MEgine/tmp/shared-release-candidates/<shortSha>/me-editor.exe' --nographics --verify-line-renderer-2d 'tmp/docs-artifacts/task_4ec9bd36/<shortSha>/editor'
& 'G:/work/github/MEgine/tmp/shared-release-candidates/<shortSha>/me-player.exe' --nographics --verify-line-renderer-2d 'tmp/docs-artifacts/task_4ec9bd36/<shortSha>/player'
```

每条命令预期退出 `0`。报告保存在各输出目录的 `report.json`，对应 Game PNG 以用例 ID 和状态命名。按 `(id, state)` 配对 LR-01～04 及 LR-06 的 `before-save`、`reopened`、`binary-loaded`，核对适配器、后端、256×256 sRGB 目标与独立探针后，逐通道比较解码后的 RGBA8。Editor 的 LR-05 报告记录点表、历史深度、脏状态及 Scene 离屏 PNG，供 `task_924108f5` 走查。正式候选中的双端退出码、报告指纹、LR-04 Tilemap Z／层级反转和 LR-07 整帧比较留待 `task_4ec9bd36` 登记。
