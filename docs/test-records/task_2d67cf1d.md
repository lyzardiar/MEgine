# task_2d67cf1d · Player Input Actions 焦点与动作恢复

## 实现

- `crates/me-player/src/canvas_events.rs` 和 `crates/me-ui-bridge/src/canvas_input_field.rs` 从 Canvas 的真实编辑状态读取光标索引。4da3040 的双尺寸日志已经报告 `ChatInput/Editing`，缺少 `InputText` 子节点使旧的绘制快照查询提前返回。原 F01～F18 夹具和 `task_6ee1ef99` 的 IME 提交顺序保持原样。
- `crates/me-player/src/canvas.rs` 对齐 Editor 的绑定控件路由。指针点击启动重绑或修改覆盖后，Canvas 在下一条物理输入前交还焦点，旧 `Space` 不再误提交仍选中的重绑按钮。普通 HUD 按钮保留键盘提交。
- `crates/me-player/src/native_canvas.rs` 使用生产分派和帧刷新验证五键鼠标、键盘按放与连发、失焦清理与恢复、IME 预编辑及提交。鼠标、焦点和 IME 注入 winit `WindowEvent`。键盘从 `KeyboardInput` 分支共用的字段入口注入，覆盖物理键映射、合成事件过滤和文本路由。探针在离屏执行，覆盖范围止于 Player 的事件适配层。
- `scripts/run-input-action-truth.py` 增加回放尺寸参数并记录每个子进程的退出码。`scripts/check-input-action-truth.py` 与驱动共用失败判定，识别实测的 `fontdb` 损坏字体警告和 Vulkan 注册表层清单警告。`scripts/test-input-action-driver.py` 验证两类警告可以伴随通过回执，真正的错误、缺帧及基线改写仍导致失败。
- 已确认 `task_490f9f17` 的 `c1be923` 在当前分支祖先中，`crates/me-player/src/audio_capture/tests.rs` 精确断言 `Some(SceneChangeKind::Single)`。

## 实测

受管 Cargo 复用共享 `target/`。Debug Player 从代码集成版本 `5fcbe1f300c2e9d768e3050044187f1ef79a8e88` 构建，SHA-256 为 `d89a6b6829d319ce30839a71ff70679ba681dad3444890ac50da507fbad1c46e`。原始证据目录为 `G:/work/github/MEgine/tmp/docs-artifacts/task_2d67cf1d/`。

```powershell
$out = 'G:/work/github/MEgine/tmp/docs-artifacts/task_2d67cf1d'
cargo test --locked -q -p me-player --bin me-player native_canvas::tests -- --nocapture
cargo test --locked -q -p me-player --bin me-player audio_capture::tests::
cargo build --locked -p me-player --message-format=short
python scripts/run-input-action-truth.py --player "$out/me-player.exe" --width 1280 --height 720 --out "$out/final-1280"
python scripts/run-input-action-truth.py --player "$out/me-player.exe" --width 1024 --height 768 --out "$out/final-1024"
python scripts/check-input-action-truth.py --receipt "$out/final-1280/full.log" --receipt "$out/final-1024/full.log"
python scripts/test-input-action-driver.py
```

| 校验 | 退出码 | 实际结果与证据 |
| --- | --- | --- |
| Player 原生入口 | 0 | 7 通过，0 失败。五键各产生一对按放边沿，失焦仅 `Canceled`，重获焦点后新按放正常。预编辑和提交均屏蔽动作。`native-test.log` SHA-256 `31b30a650b363d351c7d243766bd3a2a587c0bf08a69261d8e6ca5c99de573a0` |
| Player 音频 | 0 | 2 通过，0 失败。`audio-test.log` |
| Debug Player 构建 | 0 | `player-build.log` |
| 1280×720 回放 | 0 | F01～F18 为 18/18，F16 保存与 `RB-REOPEN` 通过。`final-1280/full.log` SHA-256 `341eb8e1c2294f51d3593dc43ac7d65028bb6e4e407c196bde7bc8428ba85cf0` |
| 1024×768 回放 | 0 | F01～F18 为 18/18，F16 保存与 `RB-REOPEN` 通过。`final-1024/full.log` SHA-256 `b85480e5c361faafcec9d968a36be4bc9d72485cd14b0be333d97300f39eea47` |
| 夹具与回放驱动 | 0 | 真值检查验证 18 帧及两份完整回执。驱动回归包含预期失败的负例。 |

两尺寸均在 F10 获得 ChatInput 焦点和光标 `0`，仅产生 `MoveRight Canceled`。F11 提交 ` 你好` 后退出编辑和导航焦点且无动作。F12 仅 `Jump Started`，F13 失焦仅 `Jump Canceled`。F17 的 `Space` 未再次点击重绑按钮，`K` 精确产生 `Jump Started`、`Jump Released`。两次 F18 均恢复到 `Space` 并产生同一对边沿。两份 F16 快照由新 Player 进程读回，源配置和快照哈希均保持原样。

## 交接 task_f22d7740

使用本任务分支提交冻结同一正式 Release 候选，复验 Editor／Player 双尺寸与存储重开，并覆盖坏档回退、旧工程兼容和原批次打包项。驱动接受 `--editor`，同次调用将所选分辨率传给两端。候选风险集中在绑定控件同帧交还焦点的时机，以及原生宿主焦点和 IME 顺序。测试结果只针对上表的 Debug 集成候选。
