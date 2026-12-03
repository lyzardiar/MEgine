# subtask_ccbdb658 · Canvas Image Alpha 命中与指针捕获

## 变更

- `crates/me-ui-bridge/src/canvas_image_alpha_hit.rs` 在布局帧中固定源 Alpha 快照，复用实际绘制分区并提供 `CanvasFrame::image_alpha_source` 和 `CanvasFrame::image_alpha_hit_probe`。回放可用 `hit_test_detail` 取得赢家，并从生产指针事件读取接收者、捕获和点击结果。
- `crates/me-ui-bridge/src/canvas{,_draw,_mask,_nodes,_group,_controls,_input}.rs` 共用图像几何，在既有裁剪链通过后过滤图像贡献，保留独立控件命中和原捕获生命周期。布局刷新重判当前指针的按压外观，资源与阈值问题沿用控件诊断并按视图去重。
- `crates/me-ui-bridge/src/lib.rs` 导出探针和失败类型，`crates/me-ui-bridge/src/canvas_image_alpha_hit/tests.rs` 增补单包回归。

## 单包验证

- `cargo test -q -p me-ui-bridge --lib canvas_image_alpha_hit` 使用主工作区共享 `target/`。实现提交 `972963b` 的修复后重测通过，退出码 `0`，12 通过、0 失败、128 筛除。覆盖 AH-01 阈值真值、AH-04 尾片与降级、AH-05 独立按钮／输入框／链接和裁剪、AH-06 采样变化与捕获。
- AH-06 在相同窗口坐标重建后即时退出按压外观并保留捕获。失靶释放上下层均为零次点击，命中恢复后原接收者点击一次。滚动接管后拖动连续，祖先 `UiMask` 失效时只产生一次 `ReceiverInvalid`。
- 首轮编译退出码 `1`。`CanvasMaskAssets::sync` 的同一匹配分支混用 `&String` 和 `&mut String`，触发 `E0308`。拆分两个错误分支后同命令重测通过。首轮日志 `tmp/docs-artifacts/subtask_ccbdb658/first-build.log`，通过回执 `tmp/docs-artifacts/subtask_ccbdb658/cargo-test.log`，SHA-256 `9dfff366671c1ff2b20093b32ac092893f3c6663b61837b4f6b753938fe9c7b5`。
- `git diff --cached --check` 通过，退出码 `0`。暂存区 `docs/` 仅包含本任务记录。提交钩子的架构与资产 sidecar 检查通过。

## 待批次验证

- 在同一 Editor Game／Player 候选复跑 AH-01–07，重点核对源图／图集／源图回退路线、Camera／World 局部反投影、窗口缩放与 Inspector 200 px。单包使用内存 Alpha 夹具，实际 Cook、热重载和双端输入事件时序留到集成验证。
