# subtask_955646d4 · Canvas 拖放 Editor 无窗口验收

## 变更与验证范围

- `crates/me-editor/src/headless_canvas.rs` 注册 `--nographics --verify-canvas-drag-drop <out>`。
- `crates/me-editor/src/headless_canvas/drag_drop.rs` 检查挂载、自动补齐 RectTransform、撤销／重做、同实体双挂、频道清洗、200 px Inspector 控件盒和键盘焦点。正式入口读取 `assets/canvas-drag-drop/`，补充模式通过原生组件菜单创建程序化最小场景。
- `crates/me-editor/src/headless_canvas/drag_drop/replay.rs` 走 Editor Game 输入和 Play/Stop 路径，检查 ScrollRect 正交分流、离屏遮罩逃逸像素、在途销毁、主动取消、归档与停止后的会话恢复。
- `crates/me-editor/src/headless_canvas/drag_drop/truth.rs` 断言每步状态、事件顺序与终态计数，生成 DD-08 所需的 `dd01..dd05-{720p,540p}.log`。同内容重复行和行顺序参与比对。
- DD-06 比较两次保存的原始 RON 字节并输出 SHA-256，核对 BIN 回放，并比较历史 v18/v19 场景迁移前后的离屏像素和离散 Trace。DD-07 在拖拽保持左键时调用 Stop，观察回调、输入锁存、作者快照、撤销记录和二次 Play 首击。

## 本轮执行

| 命令 | 退出码 | 实际结果 |
| --- | --- | --- |
| `python scripts/check-arch.py` | 0 | 26 个 crate 检查完成，45 条文件体量软提醒 |
| `rustfmt --edition 2024 --emit stdout crates/me-editor/src/headless_canvas/drag_drop.rs \| Out-Null` | 0 | 新模块及子模块语法可解析 |
| `git diff --cached --check` | 0 | 暂存差异检查通过 |
| `git -C G:/work/github/MEgine ls-tree -r --name-only e4d89d8 assets/canvas-drag-drop` | 0 | 正式场景与 DD-01 至 DD-05 的两套分辨率脚本均在夹具提交中 |
| `cargo check --locked -p me-editor --message-format=short` | 未返回 | 交付时仍在共享构建队列中，无编译结论。隔离基线 `260854a` 缺 `UiDragSource`、`UiDropZone` 和拖放 Trace API |
| `crew-build -- rustc --edition 2024 --test -A dead_code --crate-name canvas_drag_drop_trace_tests tmp/docs-artifacts/subtask_955646d4/trace-tests.rs -o tmp/docs-artifacts/subtask_955646d4/trace-tests.exe` | 未返回 | 交付时仍在共享构建队列中，暂无 Trace 比较器单测结果 |

## 待批次验证

在包含归档、运行时、QuickJS 与宿主生命周期、作者界面和正式夹具的集成版本执行。正式夹具已由 `task_1a94f7a2` 提交 `e4d89d8`。使用独立输出目录保留失败证据。

```powershell
cargo check --locked -p me-editor --message-format=short
cargo test --locked -q -p me-editor -- headless_canvas::drag_drop::truth::tests
cargo run --locked -q -p me-editor -- --nographics --verify-canvas-drag-drop tmp/docs-artifacts/subtask_955646d4/minimum --canvas-drag-drop-minimal
cargo run --locked -q -p me-editor -- --nographics --verify-canvas-drag-drop tmp/docs-artifacts/subtask_955646d4/editor
```

- 成功返回 0，任何缺夹具、回放或断言失败返回非零。完整输出为 `editor.log` 和 `editor.stderr.log`。正式运行产生 10 份 Editor 对账日志及归档、二次 Play、旧档探针日志。
- DD-04 按正式控制器的 `Fixture:DespawnRequested(#103)` 请求，由无头宿主在同一回放帧销毁对应源实体。Player 侧需消费相同请求并输出相同的离散 Trace。
- 运行依赖产品组件入口与拖放 Runtime API 接入。当前未实测 DD-01～DD-07、归档像素与双端 Trace。正式冻结及 Editor／Player 逐行比对由 `task_d4f324bc` 执行。
