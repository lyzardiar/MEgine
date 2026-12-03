# task_5ff25d62 · 2D 拖尾 Editor 作者事务与 Game 验收入口

## 实现范围

- `crates/me-editor/src/inspector_trail_2d.rs` 和 `inspector_trail_2d/ui.rs` 接入 Add Component 搜索、顶栏及 Sampling／Appearance／Sorting。复用世界排序层和线性 RGBA 选色器，支持字段确认、拒绝反馈、拖改和 Esc。
- `crates/me-scene/src/trail_2d_transaction.rs` 接入作者增删和字段编辑的原子事务，Play／Pause 改值调用同一校验并作用于运行世界。`crates/me-editor/src/scene_ops.rs` 在 Play 开始与结束时建立和清理拖尾历史，作者字段、脏标及撤销栈沿用场景快照恢复。
- `crates/me-editor/src/main.rs`、`headless_trail_renderer_2d.rs` 和同名目录下的 `authoring.rs`、`lifecycle.rs` 提供统一 Editor 无头入口。TR-01～07 走正式 Game 抽取、离屏绘制和冻结回放。TR-08 将真实作者输入及 Play 生命周期检查写入同一 `checks`，运行态字段与开关回放走正式 Inspector 命令。
- 子单提交 `10af01bc703db6269606b5802a046a685cd9eb0e`、`5fd8492196b2fc058bdc5a713d38844a0dec591f`、`fa14e08`、`f61cab468f67498aeabfb2b6eac82f96f11d6d04` 均已由平台合入。各自的检查记录见 `docs/test-records/subtask_8348a9ef.md`、`docs/test-records/subtask_c737fbf2.md`、`docs/test-records/subtask_2bf3d776.md`。

## 定向验证

- 在代码候选 `e135855af9a9722279e4a42d92eb92ebe7a462bd` 上执行 `cargo run -q -p me-editor --message-format=short --config profile.dev.package.me-render.debug=1 --config profile.dev.package.me-scene.debug=1 -- --verify-trail-renderer-2d tmp/docs-artifacts/trail-renderer-2d/editor-task_5ff25d62`，退出 `0`。前两次默认配置复用了早于当前工作树的 `me-scene` 和 `me-render` 产物，均因 9 个接口解析错误退出非零，其中第二次原生命令退出 `101`。加入包级调试配置后在同一受管共享 `target/` 更新构建指纹。最终运行保留既有未使用字段、Vulkan 层清单及系统字体警告。
- Editor 报告共 17 个用例、53 项通过断言、78 张 PNG，`report.json` SHA-256 为 `58e72a81483b1f8b898d15f804c5b155697dc23ca45b2607ba7516602b8994b4`。TR-08 全部 17 项通过，含 Add／Remove、确认／拒绝、拖改撤销重做、Esc、删除撤销、双归档保存重开、Pause 三次静止呈现、固定单步、运行态 Inspector 调整、Stop 同帧还原及重播空历史。Stop 色靶 SHA-256 为 `632e645f01cada83c7cf4236c4b2aad3a8faf1f02ed5833a69ff1ac45cd2025b`，与 Play 前一致，恢复 `dirty=false` 和可用的 `Author rename` 撤销记录。
- 复用冻结 Player `7fa61fc965887c4889a10c49312cefe4d711eccb`，执行 `me-player.exe --verify-trail-renderer-2d tmp/docs-artifacts/trail-renderer-2d/player-7fa61fc-task_5ff25d62`，退出 `0`，得到 17 个用例。`report.json` SHA-256 为 `9498107d8f19cd829c869c638a28857afc746fdb2f42260200ad99553e6f12fc`。
- 使用 Python JSON 与 Pillow 对照当前 Debug Editor 和冻结 Release Player 的两个报告，核验共享用例编号、固定步、真实 Draw、探针、PNG SHA-256 并逐通道比较解码 RGBA，退出 `0`。TR-01～07 含子案共 16 个用例、63 个固定步和 67 张色靶，最大通道差 `0`。Editor TR-08 的 11 张 PNG 同步核验指纹。摘要位于 Editor 输出目录的 `shared-player-comparison.json`。
- 通过 `git rev-parse <提交>:<路径>` 确认当前树和基线 `1939b8fce482201b5e0133b40009b2a0379d5306` 上的 `assets/sprite-mask-2d/assets/scenes/Legacy.mscene.ron` 与 `assets/canvas-aspect-ratio-fitter-history/scenes/Legacy40.mscene.bin` 各自具有相同 blob ID，退出 `0`。Editor TR-08 确认两份旧档的 2 和 12 个实体分别缺省为 `None`。
- `python scripts/verify-trail-renderer-2d.py --editor tmp/docs-artifacts/trail-renderer-2d/editor-task_5ff25d62/report.json --player tmp/docs-artifacts/trail-renderer-2d/player-7fa61fc-task_5ff25d62/report.json --output tmp/docs-artifacts/trail-renderer-2d/editor-task_5ff25d62/comparator.json` 仍退出 `1`。诊断包括 Draw 字段、子案名和 Player 旧档检查名偏差，以及本批尚缺的旧档基线／候选色靶。
- 将同一份冻结 Player 的报告同时作为 `--editor` 和 `--player` 传给 `python scripts/verify-trail-renderer-2d.py`，退出 `1`。诊断位于该报告旁的 `comparator-schema-control.json`。其中 `Player/` 差异可复现独立比较器对 Draw 来源 `id`／`kind` 与实际 `object`／`type`、子案及旧档证据的契约偏差。
- 暂存区 `git diff --cached --check` 及 `git diff --cached --name-status -- docs` 通过，退出 `0`。提交钩子检查 25 个 crate 并报告 37 条文件大小软限制警告，资产检查报告 `errors=0`。

## 候选批次

- 在同一冻结 Release 提交运行两端 `--verify-trail-renderer-2d <out>`，校准独立比较器后逐步、逐 Draw 和逐像素对账。
- 对指定旧 RON 和 v40 二进制执行合入前基线与候选画面、真实 Draw 顺序对账。留存报告和抓帧至 `tmp/docs-artifacts/trail-renderer-2d/`。
