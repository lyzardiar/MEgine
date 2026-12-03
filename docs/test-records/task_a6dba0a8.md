# task_a6dba0a8 · Canvas 读屏 DPI、密码隐私与焦点回归

## 判定

**本单补验通过。** 38 次定向回放、2 次 DPI 焦点遍历及 5 个焦点回归子进程均退出 0。上游验收驱动、独立 DPI 复核及最终汇总均退出 0。原始 DPI 驱动首次几何断言退出 1，保留原始报告与修正依据。

## 范围与候选

按 [Canvas 读屏 §4～5](../designs/canvas-screen-reader.md#4-固定夹具与验收矩阵)，复验 `500e0f359bed611ac1e3e617bc5814fdd099d347` 的 Windows x64 Release Editor Game 和 Player。两端程序位于 `target/candidate-validation/500e0f359bed611ac1e3e617bc5814fdd099d347/windows-x64-release/`。冻结构建树的 HEAD、tree、工作区状态、Cargo.toml、Cargo.lock、构建日志、工具链和双端程序均匹配清单。任务树中的读屏和焦点固定夹具与冻结树逐文件一致。复用候选和上游驱动，提交范围为本测试记录。

| 候选证据 | SHA-256 |
| --- | --- |
| `task_74e058ca/release-500e0f3/candidate.json` | `81b83aed87c3069d37791005444a6efab3ebdd43960fa04d207277954dbbc7ad` |
| `task_74e058ca/release-500e0f3/reuse-audit.json` | `030020b221a75203427c75f26495d20a0f8514e9daaf80d41f2fe38312e2c805` |
| `reuse-verification.json` | `dcc1ad72ef7fc92efdb60b97b29847bfd1459cb5cb182c1819da575a7b1f2451` |
| `acceptance.json` | `e6c3753f6c47a348096a63e23fecf23853b2f179892128ed79bdfe89875a92a6` |
| `focus/comparison.json` | `52993ae64e8373ec801121adbe0d8619d22a8815109a3782f07e0e07de8ad57b` |
| `dpi-walk/recheck.json` | `541ffee94156b3f2b08ec005ea14e069c3402f7b87a9e974bca0f0af140f69f9` |
| `supplemental-receipt.json` | `c877fa70e605f670e0ec91d91ceae714cc2e34fe992fb504c6d5008b5efe1879` |
| `me-editor.exe` | `e36a33c229899f72737c5d9cffb76d2269efe891524d171fef65c48c3e834705` |
| `me-player.exe` | `7ebf81ff30a35486765bdded81f236f7a68a9ca94a8b119227ba7ace5ddbfa8e` |

## 实测矩阵

| 分项 | 实际结果 |
| --- | --- |
| SR-01 基础树与 DPI 移位 | 双端退出 0。顺读树为开始、音乐、音量、昵称，首焦开始，语义 ID `1–4` 稳定，回调为 0。视口 `960×540`、DPI `1.5`、内容原点 `(36,24)`、客户区原点 `(80,40)`。开始边界 `[200,148,150,48]`，昵称边界 `[200,364,240,36]`，四个原始 TreeUpdate 节点均匹配期望。 |
| SR-01 DPI 顺序遍历 | 双端退出 0。从开始经 Tab 依次转到音乐、音量、昵称。规范化与原始语义 ID 稳定，事件与回调均为 0。逐帧客户区和屏幕边界最大误差 0 px，满足 0.001 px 容差。昵称获得焦点时滚动 8 逻辑 px，屏幕边界变为 `[200,352,240,48]`。 |
| SR-02 确认 | 键盘、手柄、指针竞态均达到累计点击 `0,0,0,1,1,2,2,3`。重复请求、独立下一帧确认、开关变值和必选组守恒通过。 |
| SR-03 数值 | 音量 `4 → 6 → 4 → 10`，仅真实变值触发回调。同值、边界和非有限数零回调，同帧合并保留一次变值回调。 |
| SR-04 编辑与密码 | 普通编辑、只读、IME 组合态写入阻断通过。短长合成密码节点均报 PasswordInput，SetValue 被拒，语义写入零回调。实体输入各产生一次值变与提交，回调载荷脱敏。两端报告、树差分、逐次回执及日志的密码负检均为零命中，转义形式探针正控通过。 |
| SR-06 生命周期 | 双端的失焦、重获焦点、刷新视口、换场景与销毁窗口通过。失焦和销毁时请求为 `blocked`，恢复、刷新或切场景后旧请求为 `stale`。Editor 暂停、Frame Debugger 冻结、Stop 与恢复、Scene／外壳快捷键隔离均通过。 |
| Canvas 焦点回归 | `scripts/check-canvas-focus.py` 退出 0。LegacyWake 和 Main 分别每端 4、47 步，四组首末帧均为 0 差异像素。Editor 两个场景的保存、重开及 Play／Stop 通过。 |

## DPI 断言复核

首次遍历的原生进程均退出 0，初始几何驱动退出 1。驱动将原始 TreeUpdate 以屏幕坐标核对，并沿用昵称聚焦前的裁后矩形。冻结源码中，双端 `headless_screen_reader.rs` 将客户区原点加到规范化报告坐标，`crates/me-ui-bridge/src/canvas_focus.rs` 在聚焦时调用滚动显现路径。依据夹具视口下沿 224 和昵称未裁下沿 232，复核按 8 逻辑 px 滚动推导末帧。保留 `dpi-walk/receipt.json` 与原始报告，以同一 SHA-256 的证据执行 `dpi-recheck.py`，复核退出 0。

## 复跑

在任务工作树执行。原始证据根为 `tmp/docs-artifacts/testing-batches/canvas-screen-reader/task_a6dba0a8/release-500e0f3/`。逐端参数、工作目录、进程退出码及输入、报告和日志指纹由回执索引。

```powershell
$root = 'G:/work/github/MEgine/tmp/docs-artifacts/testing-batches/canvas-screen-reader'
$upstream = "$root/task_74e058ca"
$proof = "$root/task_a6dba0a8/release-500e0f3"
$env:SR_CASES = 'tree race-keyboard race-gamepad race-pointer duplicate toggle toggle-group numeric numeric-coalesce nonfinite edit ime readonly password password-short password-physical window shell pause freeze stop'
Remove-Item Env:SR_SKIP_FOCUS -ErrorAction Ignore
crew-build -- python -B "$upstream/accept.py" $proof 2>&1 | Set-Content "$proof/driver.log" -Encoding utf8
$LASTEXITCODE | Set-Content "$proof/driver-exit.txt"
crew-build -- python -B "$proof/dpi-walk.py" $proof
$LASTEXITCODE | Set-Content "$proof/dpi-walk-exit.txt"
python -X utf8 -B "$proof/dpi-recheck.py" $proof
$LASTEXITCODE | Set-Content "$proof/dpi-recheck-exit.txt"
python -X utf8 -B "$proof/verify.py" $proof $upstream
```

`accept.py` 使用候选清单中的程序离屏生成 `reports/` 下的原始 TreeUpdate、差分与回调，另调用 `scripts/check-canvas-focus.py` 生成 `focus/comparison.json`。独立 DPI 回放及回执位于 `dpi-walk/`，复用依据位于 `reuse-verification.json`。既有 SR-05 指针缺陷及 Narrator 播报归对应任务，冻结候选的 SR-05 放行状态沿用 `task_27baf85f` 的回执。
