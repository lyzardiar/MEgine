# task_92c4edc4 · Canvas 虚拟列表回放、规模门禁与焦点回归

## 变更路径

- `crates/me-script/src/{lib.rs,runtime_api.rs,action_input_tests.rs}`：分别累积和消费帧更新与固定步的脚本输入边沿，增加 QuickJS 生命周期回归。
- `crates/me-ui-bridge/src/{canvas_nav_input.rs,canvas_pointer.rs,canvas_virtual_list.rs,canvas_virtual_list_input.rs}`：非组合编辑可沿纵向把焦点移交下一行同槽。程序滚动先处理行身份失效，再取消其余捕获。同一接收控件随行重排后，释放仍按实际命中决定点击。
- `crates/me-editor/src/{controls.rs,headless_virtual_list.rs,headless_virtual_list/authoring.rs,headless_canvas_controls.rs}`：保留 Prefab 拖动期间的 Inspector 绑定目标，修正组合门禁栈空间、Play 初始化、归档探针、抓帧尺寸、菜单和 Inspector 命中及旧输入清焦路径。
- `assets/canvas-virtual-list/scripts/VirtualListHarness.js`：万行批量提交键，颜色由可见行绑定回调计算。原回放 RON 与断言保持原样。

## 本次验证

- `git diff --check` 退出 0。
- `python scripts/check-arch.py` 退出 0，检查 26 个包，报告 45 条软警告。日志 `tmp/docs-artifacts/task_92c4edc4/architecture.log`。
- `node --check assets/canvas-virtual-list/scripts/VirtualListHarness.js` 退出 0。
- `cargo test --locked -q -p me-script input_edges_reach_frame_update_and_exactly_one_fixed_step` 退出 0，1 项通过。日志 `tmp/docs-artifacts/task_92c4edc4/script-test.log`。
- `cargo run --locked -q -p me-editor -- --nographics --verify-canvas-virtual-list tmp/docs-artifacts/task_92c4edc4/editor-r2` 退出 1。两档原回放 F00–F32 通过，F19 每档 3 个像素探针和遮挡命中通过。万行扫描到底部偏移 599690，峰值活动 8、实例总数 8。VL-02/03/04/06/07 及 UE-VL-03/04/05/06 通过。两档 F33 因同一接收控件重排后释放时滚动接管失败，UE-VL-01 和 UE-VL-02 分别因 Scene 二级菜单入口和 Prefab 拖放失败。三处随后修复。报告 `tmp/docs-artifacts/task_92c4edc4/editor-r2/virtual-list-gates.json`，日志 `tmp/docs-artifacts/task_92c4edc4/editor-r2.log`。
- 同命令输出到 `tmp/docs-artifacts/task_92c4edc4/editor-r3`，退出 1。四处创建和 Prefab 拖放事务定向通过，12 个门禁通过。两档 F06 复现按键边沿丢失，F06 之后的检查点本轮未执行。报告 `tmp/docs-artifacts/task_92c4edc4/editor-r3/virtual-list-gates.json`，日志 `tmp/docs-artifacts/task_92c4edc4/editor-r3.log`。
- `cargo build --locked -p me-player --message-format=short` 退出 0。构建日志 `tmp/docs-artifacts/task_92c4edc4/player-build-r2.log`。两档分别退出 0，各 34 个检查点通过。F30 点击累计 2、取消累计 4；F32 键序为 `row_0002, row_0001, row_0000`；F33 点击累计升至 3、取消仍为 4。F19 每档 3 个像素探针通过。日志和退出码位于 `tmp/docs-artifacts/task_92c4edc4/player-r2-{720p,768p}.{log,exit}`。

```powershell
$out = 'tmp/docs-artifacts/task_92c4edc4'
$player = Join-Path $env:CARGO_TARGET_DIR 'debug/me-player.exe'
& $player --project "$out/player-project" --scene assets/canvas-virtual-list/scenes/Main.mscene.ron --width 1280 --height 720 --canvas-event-script assets/canvas-virtual-list/repros/events-720p.ron --headless-capture "$out/player-r2-720p.png"
& $player --project "$out/player-project" --scene assets/canvas-virtual-list/scenes/Main.mscene.ron --width 1024 --height 768 --canvas-event-script assets/canvas-virtual-list/repros/events-768p.ron --headless-capture "$out/player-r2-768p.png"
```

`player-project` 是夹具项目的临时副本。也可使用下面 Editor 命令自动准备的 `editor-r4/project` 复现 Player 回放。

```powershell
cargo run --locked -q -p me-editor -- --nographics --verify-canvas-virtual-list tmp/docs-artifacts/task_92c4edc4/editor-r4
```

第四轮两档 Editor 回放各通过 34 个检查点。F06 删除 `row_0001` 并触发一次 `RowIdentityStale`，F07 释放没有新增点击或取消。F29 序列恢复升序，F32 重排为 `row_0002, row_0001, row_0000`。F30 旧槽零新增点击，F33 新槽新增一次点击。Editor 的 F19 两张抓帧与 Player 对应画幅 SHA-256 相同，分别为 `54d2391c41cb2d5493d3e2debfbca90c3275aa7173f21a70d30820bf5180674f` 与 `510901d9fdccb60c02bdcea366d06d526d1decd74fecfd0864a80dc912ca50b3`。

第四轮退出 0，14/14 个门禁通过。万行初始化得到 599990 内容高和 6 个活动实例，7 像素扫掠到底部 599690，峰值活动 8、实例总数 8。RON/BIN 回读零瞬态行，运行期零 Undo 写入，中途 Stop 回收运行行并复原事务深度。旧 Mask／Scroll／Input 清焦、Inspector 事务、模板显隐和行内 IME／Dropdown／ArrowDown 同槽跟焦均通过。报告 `tmp/docs-artifacts/task_92c4edc4/editor-r4/virtual-list-gates.json`，SHA-256 `d197965222302309fc7e1703d760e6bb86f85b7c678130bd6a998b544b8f70e5`。命令日志与退出码分别为 `tmp/docs-artifacts/task_92c4edc4/editor-r4.log` 和 `tmp/docs-artifacts/task_92c4edc4/editor-r4.exit`。

## 待批次验证

由 `task_eb874c17` 对同一集成候选执行双端完整矩阵。共享脚本输入路径同时覆盖键盘和手柄边沿，批次需核对使用固定步与帧更新的调用方。

本地验证产物目录 `tmp/docs-artifacts/task_92c4edc4/`。
