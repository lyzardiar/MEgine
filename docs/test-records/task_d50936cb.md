# Canvas 像素对齐｜集成候选

任务 `task_d50936cb`。合流源码 `80a6a6661f702635c2b86655591e2e420b8a70a2` 包含共享绘制和命中 `e95402fb`、Inspector 与归档检查 `3892ea66`、双端回放 `12ff0002`。验收依据为 [Canvas 像素对齐 §2–§4](../designs/canvas-pixel-snap.md) 和 [Inspector UE](../designs/canvas-pixel-snap-ue.md)。

## 变更范围

- `crates/me-ui-bridge/src/canvas_projection.rs`、`canvas_nodes.rs`、`canvas.rs` 与 `crates/me-ui/src/canvas_clip.rs` 共用 Overlay 目标边界。父子布局保持连续，直角旋转保留轴交换和方向，目标边按左上包含、右下排除。零宽硬裁剪阻断后代绘制与输入。
- `crates/me-editor/src/inspector_2d.rs`、`inspector_2d_actions.rs` 与 `canvas_binding_ui/` 提供 Canvas 根的作者入口。World Space 的只读说明占原开关位置，屏幕模式恢复留存值。场景继续使用现有字段和版本。
- `assets/canvas-pixel-snap/`、`crates/me-ui-bridge/src/canvas_pixel_snap_replay.rs`、`crates/me-editor/src/headless_canvas_pixel_snap.rs`、`crates/me-player/src/headless_canvas_pixel_snap.rs` 提供生产链路回放，报告目标尺寸、栅格前几何、原始 RGBA、命中、Click 和逐项判定。`truth.json` 的 SHA-256 为 `1c26f535079b123b79b97bfc35b5f1d22e077484d0d9b2856d3a18831704b9aa`。

## 定向验证

| 命令 | 对象与结果 | 退出码 |
| --- | --- | --- |
| `cargo test -q -p me-ui-bridge --lib canvas_pixel_snap -- --nocapture` | `e95402fb` 回执，2 通过。两档离屏像素和 Click 覆盖共享边及排序反转、硬裁剪、开关关闭、直角和斜角、零宽裁剪。CPS-07 的 90° 左边命中、右边落空。CPS-08 裁剪开启时黑且无 Click，关闭后红且派发 Click。 | 0 |
| `cargo test -q -p me-editor --bin me-editor canvas_pixel_snap_inspector -- --nocapture` | `3892ea66` 回执，2 通过。覆盖 360／200 px 布局、键盘、模式切换、撤销／重做、保存重开、旧 RON 缺省及显式值、旧二进制 `false` 和无 Canvas 旧档。 | 0 |
| `python scripts/check-arch.py` | 合流候选通过。26 个 crate，50 条软限制警告。 | 0 |
| `npm run check:asset-meta` | 合流候选通过。152 项，缺失、未跟踪、错误各为 0。另从 Git 索引核对本任务 7 对夹具及 `.meta`，缺失和孤立各为 0。 | 0 |
| `git diff --check ea4d38f..80a6a66` | 合流候选通过。 | 0 |

共享、Inspector 和回放子单的原始验证范围见 [共享](subtask_ff4f37af.md)、[Inspector](subtask_ef3133a2.md) 和 [回放](subtask_624e3d17.md)。合流差异核对确认共享生产实现及其定向用例与子单一致，另外引入回放模块和模块声明。合流候选的 `cargo test --locked -q -p me-ui-bridge --lib canvas_pixel_snap -- --nocapture` 在记录时仍排队，未取得退出码。排队日志和架构门禁日志位于 `tmp/docs-artifacts/task_d50936cb/`。

## 待批次验证

- 通过 `candidate-validation` 使用同一候选的 CLI、Editor 和 Player，按 [回放复现步骤](subtask_624e3d17.md) 运行 Native Cook 和两档 `--nographics --verify-canvas-pixel-snap`。旧 Debug CLI 的 Cook 退出 `3`，报 `SceneCorruptOrUnsupported`。从候选构建 CLI 后重新 Cook，使用独立输出目录。
- CPS-09 的冻结源码为 `c7eefddf9f2738b30116096bf49b087365d6482e`。该提交含相同回放驱动，父提交为共享改动前的 `ea4d38f`。由 QA 在受管检出中用 `--freeze-baseline` 生成两端冻结数据，再用候选的 `--baseline` 对照。两轮使用相同夹具、目标尺寸、相机与 GPU 后端。比较 Camera、World 和 Editor Scene 的原始像素及事件序列。
- CPS-UE-05 和 CPS-UE-06 的 Game 画面随 Editor 回放验收。旧档恢复及开关在生产回放中的区别点击随 CPS-06 验收。按 [规格 §4](../designs/canvas-pixel-snap.md#4-实施后验收口径) 记录退出码、逐项结果与原始证据路径。
