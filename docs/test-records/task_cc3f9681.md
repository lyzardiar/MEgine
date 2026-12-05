# task_cc3f9681 · Canvas 本地化同帧折行与验收探针

## 变更与判据

- LC-04 使用 `task_c9a40580` 冻结候选 `4da3040` 的逐行对账和切换帧作为基线。旧候选在 160 px 下按 160／75 px 折行。将隔离副本的内容宽度临时设为 139 px 后，目标两段已分开，首行仍为 115 px。该对照的数值回执为 `tmp/docs-artifacts/task_cc3f9681/frozen-4da3040-139px.json`，SHA-256 为 `b9267afa6ac1547293a701465d493dbcbd4b2a04dd3d6e98b552ab01200e3b1f`。
- `crates/me-ui/src/text/canvas.rs` 在注册字体的中英混排恰好占满首行时，尝试将空格分隔的尾部汉字词整体移入第二行。确认仍为两行且宽差缩小后使用该断点，首行保留分隔空格的测量进位。两端同帧探针从实际行范围读取文本与宽度，断言 `任务 A{gold}`／`收集 120 金币` 各 120 px，并检查完整译文和补参结果。局部测试同时锁定 LC-03。
- LC-05 通过 `crates/me-ui/src/text.rs`、`crates/me-ui/src/text/canvas.rs`、`crates/me-gpu/src/glyph_atlas.rs` 与 `crates/me-ui-bridge/src/canvas_localization.rs` 累计缓存命中、塑形、字形上传和语言发布。Editor 与 Player 在脚本请求前后以及最终绘制后取差值。要求排队阶段四项均为零，最终帧只发布英文一次、字形零上传，英文 Quest 与 LC-01 使用同一 `CachedLayout` 实例。终态英文的其他已改参数仍可产生必要的塑形。
- `crates/me-editor/src/headless_localization.rs`、`crates/me-editor/src/headless_localization_authoring.rs`、`crates/me-player/src/localization_replay.rs`、`crates/me-player/src/presentation.rs` 接入离屏回执。局部夹具测试位于 `crates/me-ui-bridge/src/canvas_localization/tests.rs`。

## 编辑器专项断言

| 门禁 | 本单新增判据 |
| --- | --- |
| UE-LC-02 | 四种错误逐项检查输入边框、告警、Apply 置灰、磁盘字节及 Revert 后值与告警恢复。 |
| UE-LC-03 | 比较缺键创建前后的真实层级徽章节点，检查哨兵消失及单步 Undo 恢复空 ID。 |
| UE-LC-04 | 拾取、填参、拖动、开关和下拉逐项登记事务深度、同值或取消的零笔记录，以及提交、Undo、Redo 首帧的文本、按钮尺寸和 ScrollRect 数据。 |
| UE-LC-05 | 打开及关闭旧工程设置后分别查文件。登记 Play 中中文、Stop 后法语预览和事务栈、脏标及偏好文件隔离。 |
| UE-LC-06 | 构建 880×640 的真实工作区。表格、UiText、UiDropdown 检查 200／184 px 测量、横向溢出、相邻控件重叠、命中冒泡、槽位与按钮展示后代的 `::` 命名，以及横竖细条圆角。GameToolbar 扫描 220～800 px 的每个整数宽度。 |

## 快速检查与批次复验

- `python scripts/check-arch.py` 退出 0，检查 26 个 crate，报告 45 条软行数提示。日志位于 `tmp/docs-artifacts/task_cc3f9681/check-arch.log`。
- 9 个修改的 Rust 文件通过 `rustfmt --edition 2024 --config skip_children=true --emit stdout <file>` 解析，退出 0。`git diff --check` 退出 0。
- `cargo test -q -p me-ui-bridge --lib localization_fixture_wraps_parameter_edit_on_same_frame` 退出 0，1 通过、0 失败。复用同一测试二进制加 `--nocapture` 离屏复测，退出 0。LC-04 的实际行文为 `任务 A{gold}`／`收集 120 金币`，行宽 120／120 px。LC-05 排队期间塑形、图集上传均为 0，最终英文帧布局缓存命中 +35、塑形 +0、图集上传 +0、语言发布 +1，英文 Quest 复用切换前的布局实例。
- `cargo check -p me-editor --message-format=short` 和 `cargo check -p me-player --message-format=short` 均退出 0。两端仅出现既有 workspace 依赖和未使用代码警告。
- 由 `task_c9a40580` 使用包含本提交的候选执行 Editor `--nographics --verify-localization <RunDir>/editor`，再对发行包运行 Player `--nographics --project <PkgDir> --width <1280或1024> --height <720或768> --localization-replay assets/canvas-localization/inputs/replay.ron --localization-report <RunDir>/player`。请收录 `editor_localization.json`、两份 Player 报告的 LC-04、LC-05 计数与 UE-LC-02～06 独立结果，并沿用 `python scripts/compare-canvas-localization.py <RunDir>/editor <RunDir>/player` 对 LC-08 作批次对账。
