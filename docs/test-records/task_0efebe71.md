# Canvas 拖放 DD-01 事件计数对账

任务 `task_0efebe71`，延续 `task_1bff877e` 的 Editor 无头包装器，按 `docs/designs/canvas-drag-drop.md` §3.2、§4.2.1 与 `docs/test-records/task_51b7bedf.md` 的 DD-01 回执复验。

## 变更与交接

- `crates/me-editor/src/headless_canvas/drag_drop.rs` 增加 `--canvas-drag-drop-dd01-only`，使用正式夹具运行 1280×720 和 960×540 的同一套包装器对账。
- `crates/me-editor/src/headless_canvas/drag_drop/truth.rs` 按接收区累计提交语义校验事件 `count`。Begin 携带 `count=0`，Equip 的 Drop 和 End 携带 `count=1`。源和会话快照核对实际开始、拖动、结束、取消和提交次数。离散事件按完整序列核对，快照要求每个键只出现一次。
- `crates/me-editor/src/headless_canvas/drag_drop/replay.rs` 通过共享 `CanvasTrace::step` 发出每步快照，去除 Editor 额外输出的同一组快照。
- 已检查同一对账器其他分支的计数判断。DD-02、DD-03 的拒绝路径断言继续保留。脚本 `ev.dropCount`、否决与提交路径无代码改动。
- 回执交 `task_d4f324bc`，沿用 `task_e5c466e8` 的共享候选批次。DD-02～DD-08、Editor／Player 对账及其他完整矩阵项待该批次执行。

## 验证命令

在任务工作树根目录使用继承的共享 `CARGO_TARGET_DIR`。

```powershell
cargo build --locked -q -p me-editor --bin me-editor --config profile.dev.package.me-script.codegen-units=113 --config profile.dev.package.me-gpu.codegen-units=113
$editor = Join-Path $env:CARGO_TARGET_DIR 'debug/me-editor.exe'
$out = 'tmp/docs-artifacts/task_0efebe71'
& $editor --nographics --verify-canvas-drag-drop "$out/dd01-default-stack-final" --canvas-drag-drop-dd01-only
& $editor16 --nographics --verify-canvas-drag-drop "$out/dd01-stack16-final" --canvas-drag-drop-dd01-only
```

`$editor16` 为同一 Debug 二进制在 `tmp/` 中的临时副本。通过 Python `struct` 按 PE32+ 可选头偏移 72 将八字节小端 `SizeOfStackReserve` 从 1,048,576 改为 16,777,216，`SizeOfStackCommit` 保持 4,096。PE 头偏移从文件偏移 `0x3c` 读取，可选头起点为 PE 头加 24 字节。运行使用 Python `subprocess.CREATE_NO_WINDOW`，临时副本在复验结束后删除。上述 PowerShell 记录等价的程序参数。

## 实测

首轮 `b2eea31f6759705ebca7213a5e046918f60ee347`，构建退出 0。默认 Debug 包装器退出 1，Worker 退出 `0xc00000fd`。16 MiB Worker 退出 0，包装器退出 1，两档回执的每步 `Canvas drag-step` 均重复发出。原始输出位于 `tmp/docs-artifacts/task_0efebe71/dd01-default-stack/` 和 `tmp/docs-artifacts/task_0efebe71/dd01-stack16/`。

代码候选为 `b9ab9258ec4fb7a0aa712efc1be67e49127d3363`，分支 `origin/agentcrew/task_0efebe71`。

| 检查 | 退出码 | 实际结果与原始证据（相对 `tmp/docs-artifacts/task_0efebe71/`） |
| --- | --- | --- |
| Debug Editor 定向构建 | 0 | 仅构建 `me-editor` 二进制，有既有未使用项警告。原二进制 SHA-256 `0de6a5d1b14373b01f058ab94f3a34d167c49fa063922a8b0ba6a7aec8d0c716`。 |
| 默认 Debug 1 MiB 栈 | 包装器 1，Worker `0xc00000fd` | Worker 主线程栈溢出，DD-01 未完成。证据为 `dd01-default-stack-final/wrapper.log`、`editor.log`、`editor.stderr.log`，包装器日志 SHA-256 `ae637d55bece2e10285a86fd351c1838a1e9c5bc48ad53456111118ff5a95a2e`。完整批次应使用满足栈要求的候选。 |
| Debug 16 MiB 栈 | 包装器 0，Worker 0 | 1280×720 与 960×540 均通过。证据为 `dd01-stack16-final/wrapper.log`、`editor.log`、`editor.stderr.log`、`dd01-720p.log` 和 `dd01-540p.log`。二进制 SHA-256 `caba88390c088037b9a40c69eb41ca8e9e617a2ba083cbb6e860521959d99013`。 |
| 提交检查 | 0 | 暂存差异无空白错误，架构检查通过。 |

两档 DD-01 Trace 各 112 行且逐字节一致，SHA-256 均为 `506a15387a072b4435b7a873274ceaf9a82b7976ad9dffc577ee66772f82af91`。阈值内点击一次、开始零次。跨阈值后按序记录捕获、Begin、Bag Enter／Exit、Equip Enter／Drop 和 Committed End。Begin 与 Drop 的载荷均为 `item / hp_potion / 3`。终态开始一次、拖动三次、结束一次、取消零次、Equip 提交一次，幽灵已清除。包装器退出码另存于 `exit-codes-final.txt`。
