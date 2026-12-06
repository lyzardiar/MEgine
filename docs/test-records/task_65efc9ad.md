# task_65efc9ad · Sprite 双骨 IK 作者端合流

## 变更范围

- `crates/me-editor/src/inspector_ik2d.rs`、`inspector_ik2d/` 与组件菜单接入挂载、多链编辑、诊断修复、目标拾取和三档布局。
- `crates/me-editor/src/scene_ik2d_overlay.rs`、`scene_ik2d_overlay/` 与 Scene 输入入口提供仿射可达性反馈、目标位移和旋转，辅助线仅进入 Scene UI。Inspector 权重和 Scene 手柄的预览在松手时合并为一笔场景事务，焦点丢失、取消、进入 Play、历史快捷键及切换视图走回滚入口。
- `crates/me-scene/src/sprite_ik_transaction.rs` 及事务分发接入同级建点和稳定 ID 绑定。Undo 同时恢复槽位和删除新实体，Redo 复用稳定 ID。
- `crates/me-editor/src/timeline_2d_actions.rs` 让 IK 宿主及其父节点的 Ctrl+D 走原有子树事务。副本重映射内部目标，继续引用存活的外部目标。`inspector_ik2d/diagnostics.rs` 从共享求解读数向 Console 按稳定实体 ID、Rig GUID、故障码及关节 ID 去重写入告警。
- `crates/me-editor/src/headless_ik_2d.rs`、`headless_ik_2d/` 保留固定步取证，增加作者端输入回放。关联子单见 `subtask_3d0bc6cd.md`、`subtask_4cc98db1.md`、`subtask_e6743696.md` 和 `subtask_68b80c4b.md`。
- 父分支早期修复了 Edge Collider 归档探针所用 `SCENE_BIN_MAGIC` 的普通构建可见性。同步主干 `915a81b` 时，解决 `crates/me-scene/src/format.rs` 同位置冲突并采用主干已有的合并导出。

## 本次检查

| 命令 | 退出码 | 实际结果 |
| --- | --- | --- |
| `git diff --check` | 0 | 差异空白检查通过。 |
| `python -B scripts/check-arch.py` | 0 | 检查 26 个 crate，有 45 条软上限提示。`controls.rs` 实测 999 行。 |
| `python -B scripts/check-sprite-ik-2d-fixture.py --contract-root .` | 0 | 44 个文件、13 个场景、16 个取样，归档 v65 与 `LocalTranslation` 契约通过。夹具 SHA-256 `a1670a23397e4f35da6e2534a3b5eb641c8cb1403c9a37da80c706991f726bcb`。 |
| `npm run check:asset-meta` | 0 | 141 项，缺失、未跟踪和错误均为 0。 |
| `cargo run -q -p me-editor -- --nographics --verify-sprite-ik-2d tmp/docs-artifacts/testing-batches/sprite-ik-2d/task_65efc9ad-debug` | 101（首轮） | 普通 Debug 构建在 `edge_collider_2d_probe/archive.rs` 遇到 `SCENE_BIN_MAGIC` 的 E0432。已修复导入可见性。 |
| 同一无头命令，首次完成运行 | 1 | 作者回放 2 通过、9 失败。旋转吸附和 Game 隔离通过。之后接通 IK 复制和 Console 诊断，并纠正回放使用的菜单、Timeline、Rig 与运输控件上下文。 |
| 同一无头命令，合流复跑 | 1 | 作者回放 9 通过、2 失败。剩余断言分别使用了 Inactive 状态行的错误父节点，以及诊断色条的错误样式检查对象。 |
| Python/Pillow 对账 `geometry.json`、18 张 PNG 与 `assets/sprite-ik-2d/truth.json` | 0 | 按场景、步数及生命周期动作匹配 18 个样本，对照最终关节角度、骨点、顶点及 RGB 探针。最大世界坐标误差 `4.76837e-7 u`，最大角度误差 `7.62939e-6°`，198 个有效 RGB 探针的最大通道误差为 0。 |
| 同一无头命令，主干同步前 | 0 | 作者回放 11 通过、0 失败。覆盖单笔建点绑定、保存重开、旋转及平移吸附、靶标命中优先级、删除和失活的同帧回退、Undo/Redo 重连、复制重映射、目标与权重拖拽、七种中断输入、Timeline Delete、运输控制六要素、Game 隔离和 200 px 布局。 |
| `cargo run -q -p me-editor -- --nographics --verify-sprite-ik-2d tmp/docs-artifacts/testing-batches/sprite-ik-2d/task_65efc9ad-mainline` | 0 | 同步后的代码候选 `1cd9d06885696e37e761d7a965100f0e2c57e18c` 复跑 11 通过、0 失败。18 张 PNG、`geometry.json` 与 `authoring.txt` 共 20 份文件的 SHA-256 均与对账版本一致。 |

## 批次交接

- `task_71518dec` 用共享 Release 候选执行 Editor／Player 逐帧对照、旧 Bend、历史归档和资源集成回归。`task_db449359` 走查 Scene 状态反馈与窄栏视觉。
- UE-02 弯向切换、UE-07 镜像切换与 UE-10 故障注入／修复的完整操作矩阵留给批次验证。原生 Alt+Tab 未执行，当前回放通过窗口失焦事件覆盖同一取消入口。
- 最终定向证据位于 `tmp/docs-artifacts/testing-batches/sprite-ik-2d/task_65efc9ad-mainline/`。`authoring.txt` SHA-256 为 `8beec2da128651d02330c77e4c06c1b18c80dbc9b645a5301427d4c13260f485`。`geometry.json` SHA-256 为 `9af724fb4f395c87a6ee56f568a2efee40bf0f90620327cf3a5f9e8837d4ea81`。
