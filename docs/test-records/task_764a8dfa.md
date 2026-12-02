# task_764a8dfa — Canvas 标准控件保存探针的场景名称

`crates/me-editor/src/headless_canvas_standard_controls/authoring.rs` 在保存前从原始 RON 加载场景名，供保存前快照和 RON 重开快照共用。保留完整 `SceneAsset`、BIN 往返及侧车字节等值断言。离屏定向测试沿用探针的作者步骤及 720p 回放。

前序失败来自候选 `8da945bb91fcabacfde4f859dfa0b5edecad3aed` 的 `G:/work/github/MEgine/tmp/docs-artifacts/canvas-scrollbar/task_e7783d35/release-8da945b/producer-standard-controls-check/`。原始 `exit.txt` 为 101，`editor.log` 的 SHA-256 为 `7ae4f9c4c0bc1d9216f115c6484d9ea63a1fc74e789db6093de7b07af75660b7`。保存结果使用 `Canvas Standard Controls`，断言使用 `Main`。屏蔽顶层名称后，两侧完整场景调试输出逐字一致。

### 定向验证

```powershell
cargo check -p me-editor --message-format=short
cargo test -p me-editor --bin me-editor -q headless_canvas::standard_controls::authoring::standard_controls_save_reopen_and_replay -- --ignored --exact --nocapture
```

证据目录为 `G:/work/github/MEgine/tmp/docs-artifacts/canvas-standard-controls/task_764a8dfa/`。单包类型检查退出 0，日志为 `check-editor.log`。

离屏定向测试退出 0，1 通过、0 失败。完整场景保存与 RON 重开、BIN 往返、侧车字节均等值。720p 回放完成 33 步及初始样本，收到 29 条事件。Slider／Toggle／Dropdown／Button 最终回调数为 `[8, 4, 2, 1]`。

回执 `receipt.json` 的 SHA-256 为 `0bcf69a1e941e8d8cec6ec9fe760d62ed3d8fdcd2bb68466a1365e5ec85711de`。同目录保留 `targeted.log`、往返 BIN 和 720p 步骤及事件文件。

### 待批次验证

冻结候选的完整 Editor 探针由 `crew-build -- <Editor.exe> --nographics --verify-canvas-standard-controls tmp/docs-artifacts/canvas-standard-controls/task_764a8dfa/qa` 执行。本次定向测试覆盖存档断言及 720p 回放，540p 和后续输入、停止与旧 Canvas 场景组待批次验证。
