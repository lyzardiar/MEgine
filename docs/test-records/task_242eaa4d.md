# task_242eaa4d 原生工程目录清单提示

按 `docs/designs/external-project-adapters-ue.md` 的 EXT-U12 和 `9556e91:docs/test-records/task_4b6a80c0.md` 的 P2 复现记录，修改 `crates/me-editor/src/external_project_ui/view/dialogs.rs`。原生目录对话框从 `me_project::PROJECT_FILE` 取清单名，与原生预检共用 `meproject.ron`。

命令中的 `<产物目录>` 为 `tmp/docs-artifacts/task_242eaa4d/` 的绝对路径。`$editor` 为共享 Cargo 目标目录下已有的 `debug/me-editor.exe`。

| 验证 | 命令 | 实际结果 | 本地证据 |
| --- | --- | --- | --- |
| 目录提示静态检查 | `rg -n 'Folder::Native\|native_prompt\|ExternalFolderPrompt\|pub const PROJECT_FILE' crates/me-editor/src/external_project_ui/view/dialogs.rs crates/me-project/src/lib.rs`，并用 PowerShell 断言常量值、标签绑定及旧文件名已移除 | 退出 0，目录标签文本为 `Select the folder that contains meproject.ron.` | `ui-source.txt` |
| 有效原生工程 | `& $editor --project assets/canvas-image-alpha-hit --hub-result <产物目录>/native-ready.ron --nographics` | 退出 0，`Ready`，启动场景为 `assets/scenes/Overlay.mscene.ron` | `native-ready.ron` |
| 缺少清单的原生目录 | 在产物目录下创建空目录 `native-missing`，执行 `& $editor --project <产物目录>/native-missing --hub-result <产物目录>/native-missing.ron --nographics` | 退出 1，`ManifestMissing`，错误消息包含 `meproject.ron` | `native-missing.ron` |
| 编辑器单包快检 | `cargo check -p me-editor --message-format=short` | 提交前仍在受管构建队列中，暂无退出码 | `cargo-check.log` |

待批次验证项为候选构建中的对话框显示与 EXT-U12 其余切换路径。本次无头预检复用了现有 Debug 二进制，新提示通过源码断言验证。
