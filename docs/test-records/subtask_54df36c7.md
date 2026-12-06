# subtask_54df36c7：拖放双端复验

- 候选：`6bf8a3eece9a5ed891de11951177e576213c6b72`；清单 SHA-256 `c03d2a5048884e0a1aa641025f5684715f1ab7dfc89a78a207584d61884a5a90`。Editor SHA-256 `a8f64edd664855a2fb1d142e1de52ab7c5cf250db79659e64fdbe092a19ea97f`，Player `f28a6fcc7df76e2969b1683fa9e26719bba9243c564310c42dda1b5115fd7607`，均匹配清单。当前夹具、Cargo.lock 和 Cargo.toml 相对候选无差异。
- 证据：`G:/work/github/MEgine/tmp/docs-artifacts/task_d4f324bc/6bf8a3e/trace/`；`verify.py` 由 `3ab8d0f-control/verify.py` 改为核对固定候选 Git 对象，不对当前 HEAD 作等同假设；不排序、不去重。`reconcile.json` SHA-256 `aa10b624b63b17326e1453249305741ee908dc9ec60e8df5b07d34c758c1fc87`。
- 复现（仓库根目录；无编译）：`python G:/work/github/MEgine/tmp/docs-artifacts/task_d4f324bc/6bf8a3e/trace/verify.py G:/work/github/MEgine/tmp/docs-artifacts/task_d4f324bc/6bf8a3e/trace G:/work/github/MEgine/tmp/shared-release-candidates/6bf8a3e`，退出 1。先前 `crew-build -- python ...` 排队未运行，已取消；此回放不触发构建。
- Editor 双分辨率命令：`<candidate>/me-editor.exe --nographics --verify-canvas-drag-drop <trace>/editor`，退出 1；DD-01 专项追加 `--canvas-drag-drop-dd01-only`、输出 `<trace>/dd01-editor`，退出 0。各完整命令在 `editor.command.json`、`dd01-editor.command.json`。
- Player 两档逐案命令：`<candidate>/me-player.exe --project . --scene assets/canvas-drag-drop/scenes/Main.mscene.ron --width <1280|960> --height <720|540> --frames 0 --canvas-event-script assets/canvas-drag-drop/repros/dd0<1..5>-<720p|540p>.ron --headless-capture <trace>/player/dd0<1..5>-<720p|540p>.png`；十次均退出 0，确切命令和退出码在每案 `.command.json`、`.exit`。

## 实测

- DD-01：通过。Editor 专项真值和双端两档 112 行一致。
- DD-02、DD-03：通过 Editor 内置真值检查；双端两档逐行分别为 211、135 行且一致。
- DD-04：不通过。第 3 步 Equip.Exit → Bag.Enter，Bag 的 enters=1、overs=1，保持拖动。第 4 步实际 Bag.Exit → Potion.DragCancel(ReceiverInvalid)，缺规格要求最前面的 `Canvas cancel: reason=ReceiverInvalid`；幽灵清除，第 5 步抑制、第 6 步恢复 Idle。第 9 步 Player 明确记录 `despawned_id=103`；双端均记录 Bag.Exit(source=<despawned>) → DragAbort(<despawned>, ReceiverInvalid)，缺最前面的独立 Canvas cancel 行。第 9、10 步 SuppressedUntilRelease、ghost=false，第 11 步 Idle；第 10～11 步点击和投递均为零，Bag drops=0。Editor 的死源回调及实体消失由 `<despawned>` 轨迹与夹具代码路径支持，未输出独立 stable ID 销毁回执。
- DD-05：双端两档轨迹 119 行一致；核对到 ScrollCapture、DragCapture、Sword.Begin、Equip.Drop 和 Committed、终态清除。内置真值检查因 DD-04 先失败未执行，滚动 20px、遮罩外幽灵像素未在本次独立判定，不能标记全部通过。
- DD-08：DD-01～05 各自两端同档逐行一致，且每端 720p/540p 逐行一致，行数分别 112/211/135/145/119；保留重复行。双端之间无首处分歧，但 DD-04 与规格首次分歧在第 4 步：期望独立 `Canvas cancel: reason=ReceiverInvalid`，实际首行是 `Canvas drop-exit: target="DropZone_Bag" source="Source_Potion" count=0`；第 9 步同样缺该取消行。最小复现为 `dd04-720p.ron` 前四步 Press、Move、Key(D)、Key(I)，完整复现命令见上述 Player 命令和 `player/dd04-720p.command.json`。核查 `crates/me-ui-bridge/src/canvas_drag_drop.rs:158`、`:201` 和断言 `crates/me-editor/src/headless_canvas/drag_drop/truth.rs:110`。旧场景零新增拖放行不在本子单运行范围。
