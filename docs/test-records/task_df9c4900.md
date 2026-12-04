# task_df9c4900 · VC-05 Inspector 首帧与回放

依据 [Inspector UE §1–4](../designs/camera-virtual-2d-ue.md) 和 `1bd902b` 的候选走查。

## 实现

- 正式窗口和 VC-05 离屏布局共用 Inspector 焦点校正。打开 Preview 时把首焦点交给 From，以预览说明到取景底边的范围计算滚动。200px 窄栏将三个读数分行，取景维持 16:9。
- Play／Step 由播放切换逻辑取消未提交的数值草稿。回放分别经过真实工具栏 Play、Pause、Step、Stop，并在固定步和画面提交后读取 Inspector 标签、目的、进度、控件可用态和事务深度。
- 变更路径为 `crates/me-editor/src/{game_input.rs,workspace.rs,inspector_virtual_camera_2d.rs,headless_frame_debugger.rs}`、`crates/me-editor/src/headless_frame_debugger/virtual_camera_2d.rs`、`crates/me-editor/src/headless_frame_debugger/virtual_camera_2d/author.rs`、`scripts/verify-virtual-camera-2d.py`。

## 基线复现

冻结 Editor `c85ba26` 运行原 VC-05 输入和含投影标记的 4 帧输入，宿主均退出 0。标记输入在 0 步记录到 `(0,0,4)`，同帧 PNG 的 Inspector 区域没有洋红标记像素。2／4 步分别有 234／133 个。标记输入 SHA-256 为 `733cac568b35ade3ea0d9414e25be97cd9569d8bbeff407875d80a2f45108190`，帧报告 SHA-256 为 `9dff818054c393f8a812b2dd39b2bf6458ed5268c65f0ae2d93728bde0f0a8d4`。

正式窗口调用旧版焦点滚动，From 已完全可见时会提前结束，读数与取景可能仍在裁剪区外。抓帧路径原先完全绕过焦点滚动。本次以共享布局和离屏执行验证，正式 GUI 窗口未启动。

## 单包定向验收

原始证据位于主工作区 `tmp/docs-artifacts/task_df9c4900/`，下表路径相对此目录。基线可用冻结 Editor 运行 `--nographics --verify-virtual-camera-2d <证据根>/baseline-marker/baseline.json <新输出目录>`。原 VC-05 的冻结回执经 `--check-receipt` 复核退出 0。

| 检查 | 实际结果 | 证据 |
| --- | --- | --- |
| `cargo build -p me-editor --message-format=short` | 退出 0。使用共享 target 的 Debug 配置，有 2 条无关模块的未使用告警。 | Editor SHA-256 `2d96e5bb678bbedff2600722c876f8d12e2f898cca858cccea5e703e68842756` |
| VC-05 Inspector 专项 | 宿主与校验器均退出 0。79 步、79 张原图，逐步记录焦点、可用态、场景哈希、脏标记、Undo／Redo、Game 输入和固定步数。 | `inspector/run-baa9fea4c915/receipt.json`，SHA-256 `d8c75249510308a370da407570d0a01626dbb279f0db79f35a99a16f9bf359d2` |
| 原 VC-05 存档链 | 新 Debug Editor 与沿用的冻结 Player 均退出 0，校验器退出 0。覆盖保存重开、RON／二进制往返、旧档、Prefab／复制重映射和 Player 加载。 | `archive/run-afe36ba617fd/receipt.json`，SHA-256 `801a6db8b626ff9254dea93a9df411f99a68d6b7b347252aac18fa6aab8c201c` |
| 提交差异检查 | `git diff --check` 退出 0。 | 当前任务提交 |

专项输入为 `inspector/run-baa9fea4c915/VC-05-inspector.json`，同目录有作者夹具 `inspector.mscene.ron`。逐步记录 `editor/frames.json` 的 SHA-256 为 `f498b6b568713eed56352dbb1c725e6b67e967ac1fb21927853fd6839532005e`。关键检查点：

- F00–F24 实测空槽、双槽搜索绑定、重复诊断、两槽清除、拾取 Esc 与正反向 Tab。F25、F44、F70 的首焦点均为 From，0 步同帧包含完整读数和取景，画布无裁剪。F25／F70 的取景为 623×350／184×104。预演核对 2、4、0 步的投影中心标记，场景、脏标记、Undo／Redo 与 Game 输入保持一致。
- F48–F59 核对优先级和时长 Undo／Redo、拖动 Esc、断链及原位恢复。F50 拖动 4→8 只新增 1 笔，2/8 读数为 `(3,1.5,5)`。F54 取消后保留 2/4 的 `(6,3,6)`。F56 端点失格后焦点从 Tick 回 To。F73–F78 核对硬切、同名替代不重连和 Base 后备。
- F62–F68 分别采样 Play、切换中的 Play、Pause、Step 和 Stop。F64／F66 使用实际指针点击禁用的 Clear／Blend Ticks。Pause 保持目的 `Virtual10 (#10)` 和 `0/4 ticks`，Step 执行 1 固定步后显示 `1/4 ticks`。Stop 恢复入场场景哈希及 Undo 7／Redo 1，预览关闭。

```powershell
$editor = Join-Path $env:CARGO_TARGET_DIR 'debug/me-editor.exe'
$player = 'G:/work/github/MEgine/tmp/shared-release-candidates/c85ba26/me-player.exe'
$proof = 'G:/work/github/MEgine/tmp/docs-artifacts/task_df9c4900'
python -B scripts/verify-virtual-camera-2d.py --inspector-only --editor $editor --output "$proof/inspector"
python -B scripts/verify-virtual-camera-2d.py --local-replay --editor $editor --player $player --case VC-05-editor --case VC-05-player --output "$proof/archive"
```

待批次验证为同源冻结 Release 上的 VC-05 和受影响相机栈回归。定向存档验证使用冻结 Player，Editor 与 Player 的同源候选以批次为准。
