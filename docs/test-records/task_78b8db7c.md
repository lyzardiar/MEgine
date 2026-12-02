# task_78b8db7c · Canvas Scrollbar 创建、Inspector 与作者事务

## 合入范围

- 当前任务分支已合入创建与挂载 `2084c01`、拾取与作者事务 `5971e78`、后台作者探针 `820804e`、200 px 布局与读数 `872788c`。规则来自 [主体规格 §4～6](../designs/canvas-scrollbar.md) 和 [窄栏与运行状态 UE](../designs/canvas-scrollbar-ue.md)。
- `crates/me-editor/src/canvas_menus.rs`、`canvas_ops.rs`、`canvas_ops/scrollbar.rs`、`canvas_ops/standard_controls.rs` 接入创建模板、组件挂载和控件互斥。创建事务包含需补建的 Canvas、200×24 轨道、Handle 和稳定引用。
- `crates/me-editor/src/inspector_standard_controls/scrollbar.rs` 及子模块提供 200 px 堆叠布局、轴、Handle／ScrollRect、独立值、有效读数和诊断。`inspector_standard_control_actions/scrollbar.rs`、`inspector_standard_control_actions/bindings.rs` 和标准控件输入入口处理模板转轴、稳定引用编辑、焦点回归及 Play 只读。
- `crates/me-editor/src/headless_canvas.rs` 和 `headless_canvas/scrollbar_authoring/` 通过实际 Editor 菜单、Hierarchy、Inspector、键盘和 Game 事件生成回执。SB-08 使用目标视口滚轮改变有效位置，核对绑定读数、作者字段和 Undo／Redo，再通过工具栏 Stop 验证恢复。轨道直跳和运行态取消在双端候选的运行态用例中验证。
- `crates/me-scene/src/format.rs` 和 `format/prefab_edit.rs` 的作者记录只序列化存活的场景父节点。删除事务仍保留原始父句柄用于 Undo 重映射。Play 下只读 Interactable 复选框保有自身点击区域，点中心不会折叠组件。

## 快速检查

```powershell
cargo run --locked --offline -q -p me-editor --bin me-editor -- --nographics --verify-canvas-scrollbar-authoring tmp/docs-artifacts/canvas-scrollbar/task_78b8db7c/attempt-3/authoring
```

- 首轮回放退出 `1`。SB-07 三组通过。SB-05 的 Redo 快照中，幸存 Viewport 的 `parent_id` 记录了已删除的 ScrollRect ECS 句柄。SB-08 在 Play 下点击只读 Interactable 后误折叠组件，随后找不到 Axis。两条路径均已修复。首轮报告 BLAKE3 `266f142c7ee5f0363fdbf0835be527ac032e6d0296cd47146152093327d0047d`。
- 第二轮回放退出 `1`，4 组通过。SB-05 已通过删除／Undo／Redo、Missing 诊断、RON／BIN 和显式重绑事务，停在替代目标有效进度断言。替代目标的作者内容位置已与 `0.75` 的纵向归一化值对齐，Edit Mode 可直接从作者几何得出 25%。第二轮报告 BLAKE3 `2eaa9efeee26beaf6d43aff338d61b05fcf202b0786361be530b1b89518dd682`。
- 最终 Debug 离屏回放 **5 组通过，0 组失败，退出 0**。SB-07 验证创建、Add Component、模板轴切换、定位、重绑与清空。创建、转轴和各引用修改各记一笔 Undo。SB-05 验证删除／Undo／Redo、稳定 ID、同名不误绑、RON／BIN 和回读 `25% / 25% / 300 px`。SB-08 验证 Play 中 Game 视口滚轮使绑定条显示 `16%`，Stop 精确恢复作者快照和 `Undo=1 / Redo=1`。
- 实测窄栏可用宽 `184 px`，两组引用定位和清空的矩形宽高均为 `90×24 px`。中心相对栏宽为 `x=53/147`，`x=100` 行缝、上下行间隙和测得边外点产生零作者事务。
- 差异检查及 6 个补改 Rust 文件的 `rustfmt --edition 2024 --emit stdout --config skip_children=true` 语法解析均退出 `0`。
- 原始日志和 3 张 `880×640` 离屏帧归档在主工作区 `tmp/docs-artifacts/canvas-scrollbar/task_78b8db7c/attempt-3/`。`authoring/scrollbar-authoring.json` BLAKE3 `dd818472b270e70f509ea2b2ce1c7bf4ae474f90fd9f1fb9f23f97063f5b3bc1`，SHA-256 `32bf2a096b2c97e5ac78fa72e002a22cba3a62388d343ff13483d85767151e03`。基础夹具 BLAKE3 `c90fc4742fea43c3f56cdf64bd1b6ca8d164bf66fa65ab4d2df6e8ab1c73bdfa`。

## 待批次验证

- `task_e7783d35` 基于同时包含作者入口和共享运行态的集成提交冻结 Release Editor／Player。共享运行态已进入基线 `d91a5f8`。复用 `headless_canvas::verify_scrollbar_authoring`，按主体 §6 覆盖 SB-05～08 的双端运行输入、焦点、语义、取消账本、轨道半开及 Clip 外点、旧 RON／MSCENE39 行为、Slider／Dropdown／ScrollRect 回归。
- `task_8128b0f1` 使用该候选生成的 200 px 正常／Missing／恢复离屏帧、命中表及运行态帧完成视觉走查。
