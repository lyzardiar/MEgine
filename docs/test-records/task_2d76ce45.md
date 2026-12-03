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

