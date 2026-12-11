# task_9b4d45a0 · SpriteShape2D Scene 控点编辑与无头回放

## 候选范围

- 代码候选 `6c1e219`，已同步 `rewrite/v2` 的 `dfa4efd`。前置归档 `39e9438` 和 Prefab `2b125af` 已在候选历史内。
- 接收 Scene 手柄 `53bc906`、创建与 Inspector `dd17575`、无头回放 `debc45d`。同步主线时保留 Sprite Renderer 自适应平铺、物理传感器叠层、导航链接、2D 相机多边形约束、Frame Debugger 像素拾取及主线历史取消钩子。
- `crates/me-editor/src/inspector_sprite_shape_2d.rs` 及其子模块负责四分区 Inspector、Fill 和 Edge 拾取与拖放、断链反馈及 Prefab 字段。
- `crates/me-editor/src/scene_2d_gizmo_input.rs`、`sprite_shape_gizmo*.rs`、`scene_ops/history.rs` 接入正式指针与历史路径。预览不入栈，取消恢复原数据与脏标，松手提交一笔。Scene 叠层和 Game 合成路径隔离。
- `crates/me-editor/src/headless_sprite_shape_2d.rs` 及其子模块生成用例判定、诊断、盒模型指标和离屏帧。退出码反映断言或抓帧失败。

## 检查与复现

| 命令 | 退出码 | 结果 |
| --- | --- | --- |
| `python scripts/check-arch.py` | 0 | 26 个 crate，59 项软告警。 |
| `npm run check:asset-meta` | 0 | 156 个受支持资产，缺失和错误均为 0。 |
| `python scripts/verify-sprite-shape-2d.py --static` | 0 | 5 个资产、5 个 sidecar 和 26 个像素探针通过。 |
| `cargo test --locked -q --config profile.test.package.me-base.debug=1 -p me-editor --bin me-editor sprite_shape` | 0 | 在 `7b67ae6` 上 11 通过、0 失败、412 过滤。覆盖创建与挂载守卫、窄栏边界、资源通道隔离、Prefab 键、Scene 手柄命中、切线耦合、插删及单笔撤销。 |
| `cargo run --locked -q --config profile.dev.package.me-base.debug=1 -p me-editor --bin me-editor -- --nographics --verify-sprite-shape-2d tmp/docs-artifacts/task_9b4d45a0/editor` | 1 | `7b67ae6` 首轮回放 15 通过、4 失败。失败 ID 为 `SS3-09`、`SS2U-03`、`SS2U-09`、`SS2U-12`。 |
| `cargo run --locked -q --config profile.dev.package.me-base.debug=1 -p me-editor --bin me-editor -- --nographics --verify-sprite-shape-2d tmp/docs-artifacts/task_9b4d45a0/editor-r2` | 0 | 在代码候选 `6c1e219` 上 19 通过、0 失败。覆盖 `SS3-01`～`SS3-10`、`SS2U-02`～`SS2U-09` 和 `SS2U-12` 的 Editor 范围。 |
| `git diff --check origin/rewrite/v2..HEAD` | 0 | 候选差异通过。 |
| `git merge-tree --write-tree origin/rewrite/v2 HEAD` | 0 | 基线 `dfa4efd` 合并预检无冲突。 |

`controls.rs` 为 989 行。相对基线 `dfa4efd` 增加和删除各 9 行，净增 0 行。`controls/window.rs` 复用主线输入分派，在 Frame Debugger 拾取后保留 SpriteShape2D 移动及指针优先级。

本地产物目录为 `tmp/docs-artifacts/task_9b4d45a0/`。沿用主工作区的共享 `target/`。

`editor-tests.log` 的 SHA-256 为 `e804ec73f7e73bb0b8ff833af42e950c1dd4ef7808d5e84bcb38f8e320e4053f`。

首轮报告 `editor/editor_verify_report.json` 的 SHA-256 为 `255461ef6a7960777648e1e8e9c47bed885c4e029a8b2991abf18365b0ac89dd`。归档复跑使用 SpriteShape2D 前置版本的 V72 RON，保留冻结的 MSCENE72 BIN 并与当前归档版本比较。布局断言只统计实际控件。图集断言分别比较 manifest 内容键和 catalog 发布代次。

复跑报告 `editor-r2/editor_verify_report.json` 的 SHA-256 为 `ddfeccb7559307f5084e126fcf3b588726a430736f3c22eeefe5f52ee12e131a`，控制台记录为 `editor-replay-r2.log`。同目录下的 `editor-r2/` 保存四张 Game 对拍帧、SourceFallback 帧、两张 Inspector 帧和 Scene 冲突帧。

- 200 px 与 360 px Inspector 各检查 49 个控件，横向溢出与交叠均为 0。
- 控点和 Inspector 滑块各提交一笔。Esc、右键和失焦取消恢复。3 点删除、64 点插入的历史增量均为 0。自交报告 1 条告警，解缠提交一笔。
- 完成 Prefab 单键恢复、保存重开、MSCENE72 至 MSCENE76 迁移、Play/Stop 及撤销重做。Game 手柄计数为 0。
- 图集重烘焙后局部网格重建为 0。两场景 Pad 2/8 对拍与 SourceFallback 对拍均为最大通道差 0、RGB MAE 0。

## 待批次验证

`task_5cab516b` 使用同候选的 Editor 和 Player Release 二进制执行双端离屏回归。保存 26 探针、断链 Player 预检、SourceFallback、图集重烘焙和临时沙箱清理结果。`task_da78d43f` 复用同候选证据走查 Scene 冲突样式、200 px 窄栏与 Game 手柄隔离。跨机器及显卡的帧差结论由批次提供。
