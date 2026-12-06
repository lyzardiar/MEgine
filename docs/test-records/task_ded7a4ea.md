# task_ded7a4ea · Canvas 拖放 Player DD-04.9

## 实现范围

- `crates/me-player/src/headless_capture.rs` 在 Player Canvas 脚本回放的 `W` 步内读取 `Echo_DragStatus` 的夹具请求，以场景稳定 ID `#103` 和夹具源名称校验目标并销毁实体。随后调用现有的 `PlayerCanvas::refresh`，在当前步检查点前由共享 Canvas 布局与输入协调逻辑取消拖动、清除预览并抑制残余输入。
- `docs/designs/canvas-drag-drop.md` §4.2、`docs/test-records/task_e5c466e8.md` 和 `docs/test-records/task_1a94f7a2.md` 提供验收真值、冻结候选对照和夹具契约。冻结候选 `b13f91f` 曾在两档分辨率收到请求却保留源和幽灵，并在第 11 步提交投递。

## 定向验证

从当前任务工作树根目录执行，使用受管共享 `target/`。

```powershell
cargo build --locked --offline -p me-player --bin me-player --message-format=short
$evidence = 'G:/work/github/MEgine/tmp/docs-artifacts/task_ded7a4ea'
python -B "$evidence/verify-dd04.py" G:/work/github/MEgine/target/debug/me-player.exe
```

完整回放命令如下。分别传入 `$size='540p'; $w=960; $h=540` 和 `$size='720p'; $w=1280; $h=720`。

```powershell
& G:/work/github/MEgine/target/debug/me-player.exe --project . --scene assets/canvas-drag-drop/scenes/Main.mscene.ron --width $w --height $h --frames 0 --canvas-event-script "assets/canvas-drag-drop/repros/dd04-$size.ron" --headless-capture "$evidence/dd04-player-$size-step11.png"
```

验证器另以相同命令运行截取到第 8、9 步的两个前缀，按 `visual-truth.json` 校验两档像素及幽灵覆盖点。命令、日志、退出码和前缀回放保存在主工作区 `tmp/docs-artifacts/task_ded7a4ea/`。验证器成功取样后立即删除 PNG。

### 实测结果

单包 Debug 构建退出 `0`，编译耗时 `3m 27s`。960×540 与 1280×720 各运行 3 次（第 8 步、第 9 步及完整回放），6 次 Player 进程和验证器均退出 `0`。18 项像素检查通过，第 8～11 步归一化拖放 Trace 两档逐行一致。

| 步骤 | 两档共同结果 |
| --- | --- |
| 8 | `Source_TempScroll` 已起拖，`Bag` 悬停，`DragCapture`，`ghost_visible=true`。幽灵覆盖点 RGBA `(232, 184, 101, 255)`。 |
| 9 | ECS 销毁成功并记录 `despawned_id=103`，源实体退出步快照。`Bag.Exit(<despawned>)` 先于 `DragAbort(<despawned>, ReceiverInvalid)`，`Bag` 累计退出为 `2`。当步进入 `SuppressedUntilRelease`，幽灵消失，源位置为黑底，覆盖点恢复 Bag 原色 `(184, 184, 184, 255)`。 |
| 10 | 残余 Move 保持 `SuppressedUntilRelease`，无点击、投递或拖动提交。 |
| 11 | 残余 Release 返回 `Idle`，无点击、投递或拖动提交，源与幽灵持续消失。 |

原始逐步事件在 `dd04-player-{540p,720p}-step11.log`。对应 `.command.json` 与 `.exit` 记录执行参数和进程退出码。`verify.log` SHA-256 为 `6586d489ccf9255f92d99d709b1a5bd3b676b29396c484e994cfd167cf69fb18`。Player Debug SHA-256 为 `f33410ade5039f16475a546fba13f7edd90228f14441235b74aeafa61be0937c`。

## 批次交接

`task_53550961` 使用远端 `origin/agentcrew/task_ded7a4ea` 的任务提交统一冻结 Release 候选，`task_d4f324bc` 用同一候选执行完整 Editor／Player 双分辨率矩阵及 DD-08 CanvasTrace 对账。本次证据来自 Debug Player 无头回放，Release 和完整双端矩阵列入上述批次。
