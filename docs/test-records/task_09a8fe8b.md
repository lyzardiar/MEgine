# 一维混合树集成候选

任务 `task_09a8fe8b`。按 `docs/designs/animator-blend-tree-1d.md`（`9cafe494`）的 BT1-01～06 交付。五个子单已合入 `7d571293714d1af332b2d2e9e56f3c23f363793c`，本任务记录以该实现树为验证输入。

## 变更范围

| 范围 | 相对路径 | 合入提交 |
| --- | --- | --- |
| Controller 数据与共享固定步 | `crates/me-anim/src/controller/`、`crates/me-anim/src/anim2d/`、`crates/me-scene/src/animation_2d/` | `c1afd1f` |
| 作者侧栏与撤销 | `crates/me-editor/src/inspector_anim2d_blend.rs`、`crates/me-editor/src/inspector_anim2d_blend/`、`crates/me-editor/src/timeline_2d_actions/`、`crates/me-ui/src/` | `7d57129` |
| 可达依赖与严格预检 | `crates/me-scene/src/animation_2d/assets.rs`、`crates/me-cli/src/sprite_normals/authored/`、`crates/me-cli/src/web_build/animation_tests.rs`、`crates/me-web-player/src/runner/` | `c8d0db3` |
| 固定夹具及 sidecar | `assets/animator-blend-tree-1d/` | `533ef23` |
| 双端逐步取证 | `crates/me-scene/src/animation_2d/blend_tree_evidence.rs`、`crates/me-editor/src/headless_animator_blend_tree_1d.rs`、`crates/me-player/src/headless_capture/animator_blend_tree_1d.rs` | `f5b9385` |

权重用 f64 计算，精确平局取高阈值。最低阈值子片段固定为 Exit Time 时钟基准。离散帧与事件使用同一主导子，连续通道缺轨取实例作者基准，过渡打断冻结已合成姿态。合法作者修改为单笔 `ControllerDoc` checkpoint，停用树恢复原 Clip。运行加载和 Cook 均收集所有可达子 Clip 与已配置回退，包括零权重子及关联纹理。可达无效树在 Cook 时拒绝，松散资产使用原 Clip 回退。

## 候选取证命令

在集成仓库根目录用 PowerShell 执行。把 `<shortSha>` 替换为 QA 冻结的共享候选目录名。

```powershell
$candidate = 'tmp/shared-release-candidates/<shortSha>'
$out = 'tmp/docs-artifacts/task_09a8fe8b'
& "$candidate/me-editor.exe" --nographics --project . --verify-animator-blend-tree-1d "$out/editor"
if ($LASTEXITCODE -ne 0) { throw "Editor trace failed ($LASTEXITCODE)" }
$scenes = @(
    'assets/animator-blend-tree-1d/scenes/BlendTree.mscene.ron',
    'assets/animator-blend-tree-1d/scenes/MissingTracks.mscene.ron',
    'assets/animator-blend-tree-1d/scenes/Interrupt.mscene.ron',
    'assets/animator-blend-tree-1d/scenes/InvalidTree.mscene.ron',
    'assets/sprite-canvas-animation/scenes/Animator.mscene.ron'
)
foreach ($scene in $scenes) {
    & "$candidate/me-player.exe" --nographics --project . --scene $scene --animator-blend-tree-1d-trace "$out/player"
    if ($LASTEXITCODE -ne 0) { throw "Player trace failed ($LASTEXITCODE): $scene" }
}
```

Editor 可追加 `--scene <工程相对场景路径>` 单选场景。两端期望分别输出 `weights.json`、`fractional.json`、`exit.json`、`missing-tracks.json`、`interrupt.json`、`invalid-tree.json`、`legacy.json`，帧范围分别为 F0–F9、F0、F0–F12、F0–F4、F0–F10、F0–F2、F0–F30。日志包含状态和时钟、输入与有效参数、树角色及所有子权重、过渡边界和权重、实际 Sprite/Canvas 通道与脚本槽成功送达顺序。`"NaN"` 保留输入值标记。结构和各字段说明见 [取证子单](subtask_b0932188.md)。

## 定向校验

- 本轮 `git diff --check 0bcaebd..7d57129`、`git diff --cached --check`、`python scripts/check-arch.py`、`npm run check:asset-meta` 和事件脚本 `node --check --input-type=module` 均退出 0。架构检查有 37 条文件行数软上限警告。另以 `git ls-files -- assets/animator-blend-tree-1d` 核对 16 对已跟踪资产和 `.meta`。
- 复用 [共享运行时回执](subtask_0d7e09ac.md)。`cargo test -q -p me-anim --lib` 44 通过，`cargo test -q -p me-scene --lib animation_2d` 20 通过，均退出 0。覆盖旧 Controller 省键、三阈值、平局、缺轨、尾头顺序、退出截断、过渡打断、无效树回退和 Pause/Stop。
- `git diff --quiet 37f484e..7d57129 -- crates/me-anim crates/me-scene/src/animation_2d/blend_tree_tests.rs crates/me-scene/src/animation_2d/runtime.rs crates/me-scene/src/animation_2d/runtime crates/me-scene/src/animation_2d/pose.rs crates/me-scene/src/animation_2d/events.rs` 退出 0，确认合入树保留已测的实现和混合树测试文件。`cargo test --locked -q -p me-scene --lib --message-format=short -- blend_tree_tests --test-threads=1` 在共享队列中主动取消，外层进程退出 1，未执行用例。该次复跑不计入通过或失败用例。
- 复用 [侧栏回执](subtask_86b7bbc6.md)。`cargo test --locked --offline -q -p me-editor --bin me-editor --message-format=short -- inspector_anim2d::blend::tests --test-threads=1` 3 通过，退出 0。覆盖 Undo/Redo、保存重开、非法提交与取消、228/200 px 键盘和滚动、Play 只读快照。子单测试日志 SHA-256 为 `f63d021a41ded22904cb0022df1e9af12eaee20ce56cafb3b49c6a56a9a16dc1`。
- 复用 [Cook 回执](subtask_8388f106.md)。`cargo test --locked -q -p me-cli web_animation -- --nocapture` 2 通过，退出 0，验证零权重子和回退 Clip 的 VFS 与纹理闭包及可达错误拒绝。
- 复用 [双端接线回执](subtask_b0932188.md)。`cargo check -p me-player --message-format=short` 和 `cargo check -q -p me-editor --message-format=short` 均退出 0。`cargo test -q -p me-editor --bin me-editor headless_blend_tree_trace_records_f0_nan_and_legacy_cut -- --nocapture` 1 通过，退出 0。旧场景 F29 为 Idle／slice 7，F30 硬切 Alert／tick 0／slice 19，无活跃过渡。Editor 子单 `legacy.json` 的 SHA-256 为 `5cfd54c242d59b81aab7ee464050f371f8b4883b3f8cc81af5999d492a46af0f`，原始 JSON 位于子单工作树的 `tmp/docs-artifacts/subtask_b0932188/editor-spot-check/`。

## 待批次验证

- `task_1b7a2e1f` 按规格逐端对真值并对比双端，连续量容差 `1e-5`，离散帧、步号、过渡边界和事件序列精确匹配。
- `task_71a172ce` 冻结同一提交的共享 Release，以两个入口跑全矩阵，核对原生 Player 离屏启动、旧 Controller、作者事务、Cook/VFS 与正式双端一致性。本轮没有完整 Player trace 或 Release 二进制，双端一致性待该候选实测。候选二进制与正式原始输出路径分别为 `tmp/shared-release-candidates/<shortSha>/` 和 `tmp/docs-artifacts/task_09a8fe8b/{editor,player}/`。
- `task_fda474af` 使用同一候选走查 228 px 与 200 px 作者态和 Play 布局。
