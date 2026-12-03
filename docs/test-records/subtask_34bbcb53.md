# subtask_34bbcb53 · Scene 权重笔刷无头取证

依据 `979c114` 的 `docs/designs/sprite-skinning-2d-weight-brush.md` §§4–5。Scene 正式工具由 `wb-scene` 子单提供，本单使用 `Btn_Skin2dPaintWeights` 和 `weight_brush_probe` 接缝。

## 变更路径

- `crates/me-editor/src/headless_skinning_2d.rs` 注册 `--nographics --verify-sprite-skin-weight-brush <out>`。
- `crates/me-editor/src/headless_skinning_2d/{weight_brush,weight_brush_replay}.rs` 复制夹具、回放正式输入、核对权重和历史、保存及重开、注入故障并输出报告与离屏证据。
- `crates/me-editor/src/{canvas_preview,compositor}.rs` 将 Editor 实际使用的图集绑定交给几何报告，字段与 Player `--sprite-skin-report` 对齐。

## 验证范围

- WB-01 使用固定坐标、距离和四槽常量比对实际悬停、拖动与释放，检查重复和共线事件、缩放翻转、减少、唯一影响以及四槽淘汰。对比笔画活动前后的 Editor Game RGBA。
- WB-02 检查草稿与场景历史、Esc、空笔后的 Redo、同 GUID 多实体及 Inspector 共用历史、保存和重开，记录权重、拓扑、UV、骨架、GUID 与 BLAKE3 磁盘指纹。
- WB-03 在工程副本中检查六类非法权重、Play 禁写和外部改盘。失败写入 `report.json` 并返回非零。

## 本次检查

- `rustfmt --edition 2024 --emit stdout crates/me-editor/src/headless_skinning_2d/weight_brush.rs` 退出 `0`，仅用来校验语法，未重排源码。
- `cargo check -p me-editor --message-format=short` 对首个接缝快照退出 `1`。当时 `me-asset/src/sprite_rig/io.rs` 返回了 `&SpriteRigAssetSource`，编译在进入 `me-editor` 前终止。Scene 子单后续快照修正了该处返回值。
- 使用 Scene 子单 `8f39c0f` 的源码运行 `cargo run -q -p me-editor --message-format=short -- --nographics --verify-sprite-skin-weight-brush tmp/docs-artifacts/subtask_34bbcb53/replay`。首次联合编译退出 `1`，出现接缝 `E0432`／`E0599`。刷新时间戳后同一命令退出 `1`，`me-render` 的接缝已识别，`me-asset` 产物仍缺少接缝 API。本单也修正了四槽淘汰夹具的关节分配调用。
- 在父分支 Scene 接缝 `864c91a` 上，使用两项 Debug 依赖配置复用共享 `target/`。命令为 `cargo run -q -p me-editor --message-format=short --config profile.dev.package.me-asset.opt-level=1 --config profile.dev.package.me-render.opt-level=1 -- --nographics --verify-sprite-skin-weight-brush tmp/docs-artifacts/subtask_34bbcb53/replay`。成功编译并启动 Vulkan 离屏回放。首次实测退出 `1`，WB-01、WB-02、六类非法权重及外部改盘通过，WB-03 的 Play 分项报 `missing scene_view`。`replay/report.json` 的 SHA-256 为 `8ee3d44ef97d5050dd987fdcdc39b9c5d90f2c027e3cdd5b2168b6ab0a7c61de`。
- 首次实测生成全部四张 `880×640` Scene 图，Inspector 实测宽 `230 px`，四组 `320×180` Game 图及几何报告齐全。Editor 的 tick 0 编辑前后 PNG 指纹一致，tick 30 指纹变化。对 tick 30 四个固定像素读取 RGBA，结果依次为红→绿、红→青、青→青、蓝→蓝，alpha 均为 `255`。tick 30 的编辑后几何在夹具相机下对应 `(165,95)` 和 `(172.5,87.5)`，误差小于 `1e-3 px`。
- Play 分项切换到并排 Scene/Game 布局后，使用同一命令和新目录 `tmp/docs-artifacts/subtask_34bbcb53/replay-play-layout` 复测。首个复测进程退出 `1`，编译器写入 `log` 和 `allocator-api2` 的共享依赖文件时返回系统错误 `3`。同一受管命令重试退出 `0`，WB-01～03 全部通过，Play 时探针为 `disabled` 并报告 `Paint Weights requires Edit Mode`。最终报告、工程快照和离屏证据已复制到主工作区同一相对路径，逐项核对指纹。最终 `report.json` 的 SHA-256 为 `294356239174f15ccc786eb801ac55a9df9af7abea79d6276bc0a9b8b4471678`。
- `NaN` 在进入无效笔画前和保存拒绝后均由 Scene 探针报告 `dirty=true`，其撤销、重做计数均为 `0`，磁盘指纹保持一致。独立脚本 `ad4c95c` 的 `check_faults` 当前要求这六项一律 `dirty=false`，会在 `faults.nan.scene.dirty` 处拒绝这份实测。需对齐无效草稿的脏标判定后再跑 WB-04。

## 待批次验证

在项目根目录使用集成后的冻结候选执行 `me-editor --nographics --verify-sprite-skin-weight-brush tmp/docs-artifacts/subtask_34bbcb53/replay`。每次使用新产物目录，避免复用已有工程副本。该目录收集 `report.json`、`{before,after}/project/`、`{before,after}/editor-f{0,30}.{png,json}` 和 `scene/{hover,drag,cancel,invalid}.png`。Scene 设备尺寸为 `880×640`，Game 为 `320×180`。

WB-04 由 QA 在同一冻结候选和同一适配器下运行 `scripts/verify-sprite-skin-weight-brush.py`，核对 Editor 与 Player 的几何、RGBA 及固定像素。WB-05 视觉复审使用该候选产出的四张 Scene 图。
