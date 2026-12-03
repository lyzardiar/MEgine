# task_2d76ce45 2D 粒子共享 Release 回归

## 候选与输入

集成树 `0bcaebd738bb2a49fe6a73e743b0051de8c84c3e` 包含 `954f79ae`、`a2b77304`、`85938098`；与冻结提交 `f54cc0548332e60a655454d6fa8494398160f088` 的差异仅限 docs。`agentcrew/task_3bb5a493` 当时为 `3fc25f06d46973c984f9876f66d75cf1d8440600`，其与 f54cc054 非 docs 差异为空。复用 `G:/work/github/MEgine/tmp/shared-release-candidates/f54cc054/candidate.json`，SHA-256 `49ec76869182f75bd1fff57c29d47cf0f9d55891310f256af8582f3e64c29143`，目标 `x86_64-pc-windows-msvc` Release。Editor `982e29e0127c2bc4c16de643ec94779fd8e169faff8fe5e3f872aaccc9b6895a`，Player `3750ebaee65572011b49a984fe45e30b916c0cdf69df3e26d7eafad9993a649c`，Cargo.lock `e0ca98fa1bea82013e0c2b907b9ed0eb54c242034be7c8f99fed2de114d95f25`。测试源 `inspector_particle_2d_tests.rs` SHA-256 `c6226a73415d533dbd4be798a212f5d8747ffbbd1e15ec3fb5510364cbce606e`，`keyboard.rs` `d4b9934c8219a5db6624d96e49740750ab13f3069e102b81c43009a21f928a08`。

## 实测

- `cargo test --locked --offline -q -p me-editor --bin me-editor --message-format=short -- flipbook_project_fill_drop_reorder_and_recovery_are_atomic`：退出 0，1 通过。
- `cargo test --locked --offline -q -p me-editor --bin me-editor --message-format=short -- particle_2d_inspector_narrow_rows_tab_and_play_lock`：退出 0，1 通过，覆盖曲线弹窗 Tab／Shift+Tab 与 Camera Stack 优先级。
- Release Editor `--nographics --verify-particles-2d-collision tmp/docs-artifacts/task_2d76ce45/collision`：退出 0。880×640、Inspector 200 px，Radius Scale 数值框 `[688,190,184,24]`，光标 `[719,198,1,12]`，文字裁剪 `[696,190,170,24]`。上游 `check-caret.py` 退出 0，12/12 行可见；Esc 恢复 0.5，Enter 提交 1.25、增加一笔撤销。交 task_3be73512：共享路径 `G:/work/github/MEgine/tmp/docs-artifacts/task_2d76ce45/inspector-radius-scale-focused.png`（SHA-256 `7ea1ee9969e7ea3e8267f458a1a836c8bfdccb2ca4cf84615f6710c268d23b41`）及同名 JSON（`24d7cbc57151045b27a27334fa5bc0bb95ae24c993095c7fa9e2fd4ab0a29ec7`）；光标裁剪几何在 JSON 中，原始上游光标回执 `G:/work/github/MEgine/tmp/docs-artifacts/particles-2d-collision/task_4993d2c2/check-caret.log`。
- `scripts/verify-particles-2d-collision.ps1` 使用以上二进制：Editor 和 64 次 Player 离屏调用退出 0；第一次总脚本退出 1，指定的 `task_4993d2c2/editor` 缺 `LegacyMain-r1-f0.png`。随后运行 `python assets/particles-2d-collision/verify.py tmp/docs-artifacts/task_2d76ce45/dual/editor tmp/docs-artifacts/task_2d76ce45/dual/player --legacy-editor G:/work/github/MEgine/tmp/docs-artifacts/particles-2d-noise/task_eeebe6b2/qa-49c145a/collision --legacy-player G:/work/github/MEgine/tmp/docs-artifacts/particles-2d-noise/task_eeebe6b2/qa-49c145a/collision` 退出 0，五场景 32 个检查点的 CPU、两轮重复和双端像素通过。两参数共用历史 Editor 帧，不能证明独立 Player 历史基线。日志 `G:/work/github/MEgine/tmp/docs-artifacts/task_2d76ce45/comparison-retry.log`；本工作树 `tmp/docs-artifacts/task_2d76ce45/dual/` 含命令及逐次退出码。
- 两项原基线失败保留于 `G:/work/github/MEgine/tmp/docs-artifacts/particles-2d-collision/task_4993d2c2/baseline.log`，SHA-256 `f1d73940acae36b1d135643b325ada14bfa40c5ee5ff1b9f84a62a73fa0516b8`：曲线 scroll 为 0；Flipbook 焦点落在 Enabled 而非 FillSelected。

## 未完成验收及风险

P2D-10 Default／2 by 3 三窗口截图、错误折行、Scene 播控对 Scene 拖拽／Game／Inspector 输入隔离，以及 P2DC-10 的三窗口 LayerPopup、T5 告警与 Tab／Shift+Tab 全路径尚无本次实测证据。现有 `crates/me-editor/src/headless_particles_2d/inspector_capture.rs:11` 固定 880×640、200 px；`headless_particles_2d_collision.rs:73` 只抓 Radius Scale，不能据此声称完整矩阵通过。需补无头探针并复验；独立 Player 历史帧亦需补证。业务源码未修改。


## 2026-12-03 前置探针合入后复验尝试

- 当前工作树提交 `066794dd93c6ac4589c4e3011f037bb337f7bac7`；核对主干 `176ad4db490ea55ff99e375e976b28148a38b8a2`，`git diff --quiet HEAD 176ad4db -- . ':!docs'` 退出 0。前置探针 `f43d5f07efb598011f90a9a1aa37890265b1c5f1` 为当前提交祖先。
- 扫描 `G:/work/github/MEgine/tmp/shared-release-candidates/*/candidate.json` 所列可识别源码提交，逐一执行 `git diff --quiet <commit> HEAD -- . ':!docs'`，无匹配候选。旧候选 `7fa61fc` 的 Cargo.lock、探针入口和矩阵源码均不同。当前 Cargo.lock SHA-256 `34de31af7b926dd102274163795a568b1c149a336f2e14c3c63cdfe7a51e5a88`；`crates/me-editor/src/headless_particles_2d/narrow.rs` SHA-256 `c716520e44adc7876688f0f80b73bf89dc2fe6378ebce956ac787771d72ede8f`。
- 执行 `cargo build --release --locked --offline --message-format=short -p me-editor -p me-player`，受管队列提示等待前置编译释放锁；等待超过 6 分钟后人工中断，退出 1，未启动编译，未产生当前候选。两项单测、当前 Release 双端对照和当前矩阵因此均未复跑，不能将上述旧候选结果作为新候选通过。
- 前置任务在提交 `769e1ba` 的离屏矩阵实际 26/27 组通过、退出 1：880×640、200 px Scene 停靠区 T5 F2 告警下沿裁切 34 px，F3 恢复断言通过。原报告 `G:/work/github/MEgine/tmp/docs-artifacts/task_c503a459/matrix-debug-r3/summary.json`，SHA-256 `5ac2f053af064c8e758206adf1d31cd89512b5c67c5e6833f9031419f607f76c`；复现 `me-editor.exe --nographics --verify-particles-2d-narrow tmp/docs-artifacts/task_2d76ce45/matrix`（需先构建当前 Release）。该结果属于前置任务实测，非本次新复验。
- 原 Radius Scale 原帧、宽度、光标裁剪、Enter／Esc 回执及两项基线失败见上节，供 task_3be73512 读取；本次确认原帧、光标日志和基线日志仍存在。仍需在同源冻结候选上补跑两项单测、完整矩阵及双端对照，并定位修复 T5 裁切。

## 2026-12-04 修复后 Release 复验

- 候选 `a212407dfabbb3d9d51d5ae08befa3f86ce79776`，冻结时主干 `0ead9e7c800d680abd980951635817d1c1b65f45` 非 docs 差异为零，包含修复 `31f427084aafc9d9ab2ca414c8d225e691981768`。锁文件 SHA-256 `34de31af7b926dd102274163795a568b1c149a336f2e14c3c63cdfe7a51e5a88`。扫描现存 candidate.json 无同源码候选；执行 `cargo build --release --locked --offline --message-format=short -p me-editor -p me-player`，退出 0。目标 x86_64-pc-windows-msvc，复用共享 target。
- 冻结目录 `G:/work/github/MEgine/tmp/shared-release-candidates/a212407/`；candidate.json SHA-256 `93f2789e6246650de9f3b29b656e9681ff81d2811dd90a4d777615e4104cc517`，Editor `a2866f511456481a87b56de1b7a43c9b31c1e22f72848b217405c6e33ef82a5e`，Player `cf39f3b1a09215885469f36d5ed67cee16f55129e131c5f50acf6c7d24d90bc7`。主干随后前进至 `cd2b29726c78b8cd12220a8e3cd565371df2d315`，与冻结候选非 docs 输入不同；以下结果归属 a212407。
- 冻结 Editor 执行 `--nographics --verify-particles-2d-narrow tmp/docs-artifacts/task_2d76ce45/matrix-a212407`：退出 0，27/27 组通过，48 帧；三档 Default／2 by 3／200 px、曲线与 Camera Stack 键盘优先级、Collision LayerPopup、Scene 播控输入隔离和 T5 F2／F3 均通过。Vulkan、AMD Radeon RX 6800 XT、DPI 1.0。报告 SHA-256 `1b6570bd7ed977d59a6e00c99a7fbef0846be80e3f25982be2ac8cb4ec6a3b3c`，共享副本 `G:/work/github/MEgine/tmp/docs-artifacts/task_2d76ce45/retest-a212407/matrix-summary.json`，原帧位于当前工作树 `tmp/docs-artifacts/task_2d76ce45/matrix-a212407/`。
- `scripts/verify-particles-2d-collision.ps1 -Editor G:/work/github/MEgine/tmp/shared-release-candidates/a212407/me-editor.exe -Player G:/work/github/MEgine/tmp/shared-release-candidates/a212407/me-player.exe -Output tmp/docs-artifacts/task_2d76ce45/dual-a212407 -LegacyEditorFrames G:/work/github/MEgine/tmp/docs-artifacts/particles-2d-noise/task_eeebe6b2/qa-49c145a/collision -LegacyPlayerFrames G:/work/github/MEgine/tmp/docs-artifacts/particles-2d-noise/task_eeebe6b2/qa-49c145a/collision`：退出 0，五场景 32 检查点 CPU 与双端像素通过。两项历史基线均引用旧 Editor 帧，不能证明独立 Player 历史基线。日志共享副本 `G:/work/github/MEgine/tmp/docs-artifacts/task_2d76ce45/retest-a212407/comparison.log`。
- 给 task_3be73512：共享 `G:/work/github/MEgine/tmp/docs-artifacts/task_2d76ce45/retest-a212407/inspector-radius-scale-focused.png` 和同名 JSON。原帧 SHA-256 `7ea1ee9969e7ea3e8267f458a1a836c8bfdccb2ca4cf84615f6710c268d23b41`；字段宽 184 px，光标 `[719,198,1,12]`，文字裁剪 `[696,190,170,24]`，Esc 恢复 0.5，Enter 提交 1.25 且一笔撤销。原光标回执及两项基线失败见前文。
- `cargo test --locked --offline -q -p me-editor --bin me-editor --message-format=short -- flipbook_project_fill_drop_reorder_and_recovery_are_atomic` 和同命令末尾替换为 `particle_2d_inspector_narrow_rows_tab_and_play_lock`：两项受管队列等待超过 15 分钟未启动，人工中断均退出 1；本轮未完成单测，前文旧版本通过不能替代。需在该候选相同源码补跑。

## 2026-12-04 当前集成提交复验

- 当前集成提交 `d2d7fc30c1429b09877a50c051865845bb67edb9`；本地主干与 `origin/rewrite/v2` 均为 `cd2b29726c78b8cd12220a8e3cd565371df2d315`，`git diff --quiet HEAD rewrite/v2 -- . ':!docs'` 退出 0。探针 `f43d5f07` 和 T5 修复 `31f42708` 均为 HEAD 祖先。
- 扫描 `G:/work/github/MEgine/tmp/shared-release-candidates/*/candidate.json` 中可识别的 `source.commit`，逐一比较非 docs 输入，无匹配候选。上节 `a212407` 与当前源码不同，包括 `crates/me-editor/src/keyboard.rs`，不能将其结果视为当前提交通过。当前 `Cargo.lock` SHA-256 `34de31af7b926dd102274163795a568b1c149a336f2e14c3c63cdfe7a51e5a88`；`crates/me-editor/src/headless_particles_2d/narrow.rs` 为 `c716520e44adc7876688f0f80b73bf89dc2fe6378ebce956ac787771d72ede8f`；`crates/me-editor/src/keyboard.rs` 为 `5b676f8cb6bdc60742c3864eb158d48302bd4d5208bccf27d6964ee13c1cbb63`。
- 设置 `CARGO_TARGET_DIR=G:/work/github/MEgine/target`，执行 `cargo build --release --locked --offline --message-format=short -p me-editor -p me-player`。输出 `[AgentCrew Build] 正在受管构建队列排队等待前置编译释放锁`；约六分钟仍未启动编译，手动中断，退出 1。未生成当前提交的候选、二进制或新报告。
- 本轮两项指定单测、P2D-10／P2DC-10 矩阵、Scene 输入隔离及 Release 双端对照均未执行。队列恢复后先以以上命令构建并冻结同源 Editor／Player，再按上节命令运行矩阵和双端对照；两项测试分别以 `cargo test --locked --offline -q -p me-editor --bin me-editor --message-format=short -- <测试名>` 运行。不得将旧候选结果标为当前版本通过。
- 既有 `a212407` 的 27/27、双端对照局限、Radius Scale 原帧及光标／Enter／Esc 回执、两项基线失败及路径均保留于上节和前文，供 task_3be73512 对账；当前版本尚无新回执。
