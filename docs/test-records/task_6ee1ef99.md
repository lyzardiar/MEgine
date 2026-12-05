# task_6ee1ef99 · Input Actions IME 退出边沿

## 变更与复现

- `crates/me-player/src/canvas.rs` 将输入队列中先到的 IME 提交交给 Canvas，再消费同一批次中随后到达的首次 Escape 按下并清除编辑和导航焦点。这与 Editor 已有的提交后退焦路径一致。仅有预编辑、没有待提交文字时，Escape 继续走 Canvas 的取消流程。两端继续由共享动作路由跟踪此前被取消的 D，直到物理释放。
- `assets/input-action-bindings/repros/action-truth.ron` 给 F10～F12 增加 Player 聊天框状态断言。F10 必须已入编辑，F11、F12 必须保留 ` 你好` 且已退出编辑。原输入序列、动作事件和按住集保持固定。离屏 Player 用例另检查真实导航焦点清除及预编辑结束。
- 复用 `docs/test-records/task_d910472d.md` 及 `G:/work/github/MEgine/tmp/docs-artifacts/task_d910472d/input-actions-{baseline,fixed}/f16.log`。两个回放退出 1。F10 为 `ChatInput/Editing`，F11 为 `ChatInput/Selected` 且提交文字为空，F12 再次变为 `ChatInput/Editing`，实际动作事件为空。日志 SHA-256 分别为 `9a2718d39b4bdf6d60a8c06eb7c55f7b527b23cc2a443bca1a5a5af790659aba` 和 `f4b7dd82517208fe9982f07f1fe07a5ff58ce1314a5f261f99d60dc2337c61c4`。

## 定向验证

以下命令从任务工作树执行。原始产物目录为 `G:/work/github/MEgine/tmp/docs-artifacts/task_6ee1ef99/`。

```powershell
cargo test --locked -q -p me-player canvas::tests::input_actions_resume_after_ime_commit_and_escape -- --exact --nocapture
cargo check --locked -p me-player --message-format=short
python scripts/check-input-action-truth.py
git diff --check
```

- 原样工作树的 `cargo check --locked -p me-player --message-format=short` 退出 0，见 `player-check.log`。共享夹具静态检查、`git diff --cached --check`、`npm run check:asset-meta` 和只读 `rustfmt --edition 2024 --emit stdout --config skip_children=true crates/me-player/src/canvas.rs` 均退出 0。
- Player 原样运行上述命令退出 101，见 `player-targeted.log`。基线 `crates/me-player/src/audio_capture/tests.rs:71` 将返回 `Option<SceneChangeKind>` 的 `advance_with(...)` 传给 `assert!`，触发 E0600。制作人需安排修正该基线断言。为执行本单定向验证，仅在重跑期间将该处改为 `assert!(advance_with(...).is_some())`，没有运行音频用例。验证脚本在完成后按原始字节恢复该文件。
- 首次临时适配重跑退出 101，见 `player-targeted-compat.log`。共享缓存提供的 `me-script` 缺少本工作树源码已有的附加场景接口，`me-scene` 报 E0425/E0599。仅刷新 `crates/me-script/src/lib.rs` 的修改时间后再次运行定向命令，退出 0，1 个用例通过。1280×720 和 1024×768 各自通过 F09～F13。F11 退焦且无动作，F12 的完整事件队列仅有一次 `Gameplay/Jump Started`，F13 失焦仅有 `Jump Canceled`。两种尺寸下重新获焦按 D 均产生一次 `MoveRight Started`，证明 F12 的物理松开解除锁存。`player-targeted-retry.log` SHA-256 `cb63dfca4bc71f407b6ed22397a8d92fe8c3a24832229f2bc6dc85f85a6c3eb8`。工作树已确认没有音频断言差异。
- Editor 复用同一 F10～F13 输入与动作真值的归档运行。`& 'G:/work/github/MEgine/tmp/shared-release-candidates/921d258/me-editor.exe' --nographics --verify-input-actions 'G:/work/github/MEgine/tmp/docs-artifacts/testing-batches/input-action-bindings/editor'` 在 `subtask_61d37798` 退出 0，1280×720 的 F10～F13 均通过，F11 另查中文提交和退焦。归档 `G:/work/github/MEgine/tmp/docs-artifacts/testing-batches/input-action-bindings/editor/editor-run.log` SHA-256 `a38e5981e1c626c49f721dc6e073d5cff3d2ab0ab6b0f23fbdc187901f4e23bc`。本单重新核对了有序检查点，未重新启动 Editor。通用 `--receipt` 检验把 `WARN fontdb: Failed to load a font face` 误计为失败，退出 1。限定只识别该字体警告后重查全部检查点和其他错误标记，退出 0。

## 交接 task_f22d7740

将本单合入正式候选后，按 §5.2 同提交复跑 Editor／Player F01～F18 和跨进程重开，覆盖双分辨率。正式 Player 回放会直接校验 `ChatInput` 的文本和光标状态。Editor 1024×768 和完整候选验收由 QA 本批补齐。当前证据使用离屏 IME 事件注入，覆盖宿主输入路由。
