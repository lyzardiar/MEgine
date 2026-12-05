# subtask_69fa61da · Input Actions F17 重绑恢复

修复 `crates/me-player/src/canvas.rs`。参照 `crates/me-editor/src/game_input.rs` 的 Game 视口指针路由，左键点击启动重绑或改变动作覆盖后，先交还 Canvas 焦点，再处理下一条物理键盘边沿。普通控件继续按 Canvas 导航规则消费键盘，文本、IME 和重绑中性门控继续沿用原有路径。`assets/input-action-bindings/repros/action-truth.ron` 沿用原文件。

## 复现与验证

在任务工作树执行以下命令，沿用队列提供的共享 `CARGO_TARGET_DIR`。`probe.py` 从版本化夹具提取 F14～F18 原始行，另生成分键探针核对单键归属和 HUD 键盘提交。每次启动均使用独立覆盖文件和同一份临时工程副本。

```powershell
cargo build --locked -p me-player --message-format=short
python tmp/docs-artifacts/subtask_69fa61da/probe.py
python scripts/check-input-action-truth.py
git diff --exit-code -- assets/input-action-bindings
git diff --check
```

探针按 1280×720、1024×768 启动候选 `me-player.exe`，传入 `--project`、`--scene assets/input-action-bindings/scenes/ActionArena.mscene.ron`、`--width`、`--height`、`--event-script`、`--input-overrides` 和 `--headless-capture`。每份日志首行记录完整命令，第二行记录进程退出码。

旧候选 `4da3040` 在两尺寸的原始序列均到 F16 通过，F17 实际 `[]`，退出 `1`。分键复现的 `OldSpace` 动作列表为空，但产生重绑按钮额外点击，随后 `ReboundK` 仍得到 `[]`，两尺寸均退出 `1`。

## 实测结果

Debug 单包构建退出 `0`，候选 SHA-256 为 `44f6473bdd2220d61803fa0175ced56e04540cae0c104baff38fac518b996ddc`。探针脚本退出 `0`。

| 尺寸 | 同帧 F14～F18 | 分键及普通 HUD 导航 | Player 退出码 |
| --- | --- | --- | --- |
| 1280×720 | 5/5 | 9/9 | `0`、`0` |
| 1024×768 | 5/5 | 9/9 | `0`、`0` |

- F16 绑定为 `K`，无动作边沿且无动作保持。
- F17 松开捕获的 `K` 无边沿。旧 `Space` 无动作且未再次点击重绑按钮。重按 `K` 刚好产生 `Gameplay/Jump` 的 `Started`、`Released`，帧末无保持。
- F18 恢复 `Space`。`K` 无动作，`Space` 刚好产生同一对边沿。两尺寸的 Player 覆盖文件均保存为空列表，工程绑定基线字节一致。
- 分键探针中，普通 HUD 按钮仍能用 `Space` 提交并消费该键。夹具静态检查确认 18 帧顺序正确，夹具差异与空白检查均退出 `0`。

本地回执位于主工作区 `tmp/docs-artifacts/subtask_69fa61da/`。`probe-summary.log` 记录汇总退出码与日志指纹。`tail-1280.log`、`tail-1024.log` 保存同帧回放，`split-1280.log`、`split-1024.log` 保存分键回放，`baseline/` 保存旧候选复现。

待集成批次验证 Editor／Player 全量回放、持久化重开、打包及旧项目兼容。本次变更风险集中在绑定控件交还 UI 焦点与键盘边沿恢复的同帧顺序。
