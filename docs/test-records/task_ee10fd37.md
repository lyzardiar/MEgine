# task_ee10fd37｜Canvas SR-05 宿主回放与候选溯源

按 [Canvas 读屏 §4 SR-05](../designs/canvas-screen-reader.md) 复用 `task_b12e4e13` 的 `Dynamic.mscene.ron`、透明／模态 JS 及原指针和手柄输入。宿主回放使用 640×360、DPR 1。`crates/me-editor/src/headless_screen_reader/tests.rs` 增加真实 Editor Game 无窗回放断言，使用现有宿主证据中的 `evidence.scrollbar.pointers`、`cancels` 和 `evidence.callbacks`。

## 首个分歧和修正边界

`qa-sr05-4e0b94b` 的八份回执中，四条指针用例第 2 帧均捕获音乐（场景 ID `21`）。第 3 帧语义焦点已转音量或确认，但宿主没有发出取消，这是首个与修复版共享层不同的检查点。第 4 帧旧语义请求为 `stale`，物理松开依然命中并交给 `21`，新增一条音乐开关值变。四条手柄对照第 2 帧各有一次合法值变，第 4 帧均无新增。

直接读取候选和旧归档两套实际程序，分别复算 SHA-256。标为 `4e0b94b` 的两个文件与动画验收归档 `79a0539` 字节一致。`git merge-base --is-ancestor bcd6e5b 79a0539` 退出 `1`，对 `4e0b94b` 退出 `0`。修复源只存在于后者，冻结程序仍是前者。冻结日志退出 `0`，耗时 0.62 秒，未记录编译 `me-ui-bridge` 或宿主。候选错配在两端分发前已发生。

| 程序 | `79a0539` 与误标 `4e0b94b` 共用的 SHA-256 |
| --- | --- |
| Editor | `9aed2cd145356891f7c8e6b69050a8ff2b421d66992bcebcf550ca5356333198` |
| Player | `a10d4ffabcf027f9eb136916b633c6ec97e43dbbc40f2271bf8a1cd4f50ec133` |

溯源及八份回执核对退出 `0`。原始证据位于主工作区 `tmp/docs-artifacts/canvas-screen-reader/task_ee10fd37/`，`candidate-provenance.json` SHA-256 为 `5346385526b5e9cdb4024990700eddc8463f6d8cef187a6c6e0da5a39265dbfe`。

## 当前源码的宿主结果

Editor Game Debug 定向命令退出 `0`，1 个测试通过、0 失败，覆盖 5 组无窗回放。实际场景、透明及模态 JS、手柄输入的 SHA-256 与前置回执一致，两份追加指针输入均保留原四帧的字节前缀。现有 `bcd6e5b` 运行时修复覆盖了本次复跑。

| 回放 | 第 3 帧 | 第 4 帧 | 后续控制 |
| --- | --- | --- | --- |
| 透明指针 | `ReceiverInvalid` 取消音乐，焦点转音量 | `stale`，松开已消费，命中／接收者／捕获均为空，零回调 | 按下开始零回调，松开恰一次 `click`，再次松开零回调 |
| 模态指针 | `ReceiverInvalid` 取消音乐，焦点转确认 | `stale`，松开已消费，命中／接收者／捕获均为空，零回调 | 按下确认零回调，松开恰一次 `click`，再次松开零回调 |
| 透明／模态手柄 | 焦点分别转音量／确认，第 2 帧各保留一次合法开关值变 | `stale`，松键零新增回调 | — |
| 滚动裁切 | 滚轮改变布局并取消音乐捕获，焦点转音量 | `stale`，松开已消费，命中／接收者／捕获均为空，零回调 | — |

逐帧报告、派生 RON、`command.log` 和 `command.exit` 位于 `editor-baseline/`。逐帧核对退出 `0`，`editor-frame-summary.json` SHA-256 为 `17385a60b8aa77b2482193766a0bed093e25e49eb7bd4bf21960b25ddb3ac1e8`。`command.log` SHA-256 为 `30bf9358dde6a987dacae8d68d8b3826bdb5981fe0e1f2d3a0b4b9271b5cc12e`。编译报告一条既有的 `InspectorStatus::rejected` 未读取字段警告。

`rustfmt --edition 2024 --config skip_children=true --emit stdout crates/me-editor/src/headless_screen_reader/tests.rs` 语法解析退出 `0`。暂存差异检查退出 `0`，`docs/` 只纳入此回执。

## 定向复跑命令

在任务工作树执行，用两个环境变量指定原夹具根目录和新的输出目录。用例通过 Editor 的正式场景加载、Game 指针路由、输入帧派发和游戏脚本运行路径。原指针序列的四个输入帧保留，并追加新点击及重复松开。滚动对照用同一场景，把第 3 帧 North 按下替换为原滚轮位移。

```powershell
$base = 'G:/work/github/MEgine/tmp/docs-artifacts'
$env:ME_SR05_HOST_FIXTURES = "$base/testing-batches/canvas-screen-reader/task_b12e4e13/input"
$env:ME_SR05_HOST_OUTPUT = "$base/canvas-screen-reader/task_ee10fd37/editor-$(Get-Date -Format yyyyMMdd-HHmmss)"
cargo test --locked --offline -q -p me-editor --bin me-editor -- headless_screen_reader::tests::sr05_editor_pointer_release --exact --ignored --nocapture
```

## 待批次验证

本单的新运行证据为 Debug Editor Game。修复后的 Player 和同源 Release 双端由 `task_74e058ca` 在集成提交复验。核对编译回执、两个程序的来源和实算指纹，以上两枚旧候选指纹均不得复用。使用原 `pointer.ron`、`gamepad.ron` 回放四条失效和四条手柄对照，另用本单产出的后续点击和滚动输入核对相邻行为。两端都要留第 3 帧取消、焦点及第 4 帧消费、命中、接收者、陈旧请求、零回调的逐帧记录。

在对应的透明或模态隔离工程根目录执行。`$editor`、`$player` 为本次冻结程序的绝对路径，`$script` 是对应原始或追加控制输入的绝对路径，`$editorReport`、`$playerReport` 指向新证据目录。

```powershell
$scene = 'assets/canvas-screen-reader/scenes/Dynamic.mscene.ron'
& $editor --nographics --mscene $scene --width 640 --height 360 --canvas-screen-reader-script $script --canvas-screen-reader-report $editorReport --canvas-screen-reader-evidence
$editorExit = $LASTEXITCODE
& $player --nographics --project . --scene $scene --width 640 --height 360 --canvas-screen-reader-script $script --canvas-screen-reader-report $playerReport --canvas-screen-reader-evidence
$playerExit = $LASTEXITCODE
```
