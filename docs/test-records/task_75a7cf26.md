# task_75a7cf26｜开放边缘碰撞体 Release 复验

状态：未完成。目标集成版本 `c94e7168588a7b58a38788b8dd08f0955e2f6728`，包含 `3b4fc2f48f53a7e435f08de8a45f4bbc12e72e73`（`git merge-base --is-ancestor` 退出 0）。本单未修改业务源码。

共享目录无该版本候选；`f6cff84/candidate.json` 仅含 me-cli，不能用于本单。`CARGO_TARGET_DIR` 为 `G:\work\github\MEgine\target`。按队列执行 `crew-build -- python -B G:/work/github/MEgine/tmp/docs-artifacts/task_75a7cf26/freeze-release.py`，提示等待前置编译释放锁，持续排队期间未产生构建日志或候选；本次中止排队，无编译退出码。脚本使用当前集成 SHA、共享 target 和 `cargo build --release --locked --offline -p me-editor -p me-player --bins --message-format=short`，构建成功后在队列内冻结二进制及 SHA-256。

规格和回放源码已核对：`docs/designs/edge-collider-2d-ue.md` 的双栏、开口、非法回滚与只读要求，在 `crates/me-editor/src/headless_polygon_collider_2d/replay/edge_cases.rs` 中有相应断言。静态检查不代表运行通过。

待执行：重新排队冻结该集成版本（先检查同 SHA 候选是否已出现）；使用 `scripts/verify-edge-collider-2d.py` 对同一候选分别传入 `--case EC-07` 和 `--case EC-08`，记录夹具及候选指纹、退出码、双栏原帧与逐步回执，核对视觉修复、末首开口输入、非法回滚和 Stop 恢复。原物理回执沿用 `docs/test-records/task_4e74c75e.md`，不能代替本单复验。尚无可交 task_ac4fd380 的本次候选或原帧。

风险：队列排队期间主干可能更新，重跑前须重新核对主干 SHA。临时脚本路径 `G:/work/github/MEgine/tmp/docs-artifacts/task_75a7cf26/freeze-release.py`。
