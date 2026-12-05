# task_355c47ae Animator 二维方向混合树

## 上游实测回执

采用 [二维方向混合树 §1–5](../designs/animator-blend-tree-2d-directional.md) 和 [已签收兼容回执](task_0b25da5a.md)。`dba88aa` 已进入本任务基线。兼容单沿用 `92e9e49` 的旧归档和单 Clip 事件证据，并以 `07b42ea` 标记实施前冻结候选。实际构建提交为 `d7ee032093ef11ae28c6836e362b32498f48ca17`，tree 为 `01d072b6dfc5620d37908b5c6e6db23faffd5553`。

兼容单以 `python -B scripts/verify-animator-blend-2d.py --editor G:/work/github/MEgine/tmp/shared-release-candidates/07b42ea/me-editor.exe --player G:/work/github/MEgine/tmp/shared-release-candidates/07b42ea/me-player.exe --candidate 07b42ea84afbc80362ee3eb5ee70aa14e172ee5f --out G:/work/github/MEgine/tmp/docs-artifacts/task_0b25da5a/07b42ea` 验证，退出 0，127 项通过，19 个子进程均退出 0。归档、单 Clip 命令及逐项结果见原回执。

| 前置候选文件 | SHA-256 |
| --- | --- |
| candidate.json | `04aaf896c93e8d365ae61eee729be40ab5044ba1df5209afbe55ed9279787e9c` |
| me-editor.exe | `0df5b966cfdbf79563b87503da12c1bfd3a64f19acac24c7c5fa24b57c1d04e1` |
| me-player.exe | `9ee9c800c85cc3dc86647f7d8a65d5d0c41df6e600e38077eee2f8c70c2e7ba2` |
| me-cli.exe | `3211a2a17be812e2c9a0f190c3324d996c3c230a79b0165a97faa4ce54e31d6f` |

## 变更路径与验证范围

- `crates/me-anim/src/controller.rs`、`crates/me-anim/src/controller/blend_tree_2d_directional.rs`。可选 RON 字段、参数及射线校验、规范序写回、中心及跨缝扇区权重，旧档省略空字段。
- `crates/me-scene/src/animation_2d/assets.rs`、`runtime/player*.rs`、`runtime/player/{animator,blend_pose}.rs` 和 `runtime/readout.rs`（同目录）。以首方向为参考时钟，使用当步 XY 选择主导 Clip，按实际权重合成连续通道，缺轨取作者基准。事件和外层过渡走共享固定步。可达闭包包含方向、中心和回退 Clip，继续收集既有传递依赖。
- `crates/me-editor/src/inspector_anim2d*.rs`、`inspector_anim2d_blend/{directional,ui}.rs`、`controls.rs`、`animator_panel.rs`（同目录）。Motion 类型事务、XY 草稿与焦点、Center 与 Clip 选择、参数保护、Undo／Redo 和 Play 读数。
- `crates/me-scene/src/animation_2d/blend_tree_evidence.rs`、`crates/me-player/src/args.rs`、`crates/me-editor/src/headless_animator_blend_tree_1d.rs` 及其 `sidebar.rs`。共享固定步取证和离屏回放。复用已存在的 `assets/animator-blend-tree-2d-directional/` 夹具及 `scripts/animator-blend-tree-2d-directional-identities.json`。
- `crates/me-scene/src/animation_2d/blend_tree_tests.rs`、`crates/me-cli/src/web_build/animation_tests.rs`。异常回退、Exit Time 与事件边界、Web 与原生 Cook 拒绝及打包隔离 VFS 读回。

## 静态检查和复跑

`git diff --check`、`git merge-base --is-ancestor dba88aa HEAD` 和 `git diff --exit-code dbd0aa0 -- docs/designs/animator-blend-tree-2d-directional.md` 均退出 0。Rust 语法检查采用只读 rustfmt，不重排文件。运行复现命令：

```powershell
$files = git diff-tree --no-commit-id --name-only -r HEAD -- ':(glob)crates/**/*.rs'
foreach ($f in $files) {
    rustfmt --edition 2024 --config skip_children=true --emit stdout $f > $null
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
}
git show --format= --check HEAD
```

## 定向运行与交付接口

工作目录为任务项目根。以下 Editor 命令省略 `--scene` 时遍历八个二维夹具场景。Player 按场景逐次执行。两个入口均写 `<case>.json`；一维入口继续使用独立输出目录。

```powershell
cargo check -p me-scene --message-format=short
cargo test --locked --offline -q -p me-anim --lib directional_ -- --test-threads=1
cargo test --locked --offline -q -p me-scene --lib directional_runtime_ -- --test-threads=1
cargo test --locked --offline -q -p me-cli web_animation_directional_cook -- --test-threads=1
$scene = 'assets/animator-blend-tree-2d-directional/scenes/BlendTree.mscene.ron'
$out = 'tmp/docs-artifacts/task_355c47ae'
cargo run --locked --offline -q -p me-editor -- --nographics --project . --scene $scene --verify-animator-blend-tree-2d-directional "$out/editor"
cargo run --locked --offline -q -p me-player -- --nographics --project . --scene $scene --animator-blend-tree-2d-directional-trace "$out/player"
cargo run --locked --offline -q -p me-editor -- --nographics --project . --verify-animator-blend-tree-2d-directional-sidebar "$out/sidebar"
```

供 `task_3c07d3e9` 消费的 schema 1 trace 保留 BT1 的 `steps`、`transition`、`channels`、实际送达的 `events` 和 `diagnostics`。二维 `parameter_input` 与 `parameter_effective` 为 `[X,Y]`，缺值为 `null`，Float 异常为 `"NaN"`、`"Infinity"` 或 `"-Infinity"`，错类型沿用 BT1 标记（如 `{"bool":true}`）。`trees` 逐角色附 `parameters` 和 `parameter_fallback`，`children` 逐行附 `center`、`direction_index`（中心为 `null`）和 `coordinates`（中心为 `null`）。保持 Clip GUID、raw/local tick、权重、主导和规范输出顺序。外层过渡中同时保留各活跃树的角色，冻结源在 `transition.frozen_channels`。

| 场景 | case 文件（JSON） |
| --- | --- |
| BlendTree | weights、partial-radius、fractional、near-boundary、invalid-axes |
| NoCenter、TwoDirections、MissingTracks | no-center、two-directions、missing-tracks |
| Transition、ExitCutoff、Interrupt、Cook | transition、exit-cutoff、interrupt、cook |

侧栏入口输出 `sidebar/{228,200}/` 内的帧、断言辅助 JSON 和同档的 `weights.json`。共享 Release 候选、二维完整双端矩阵、旧控制组复跑及视觉走查由 `task_54e7af1f` 和 `task_888034f9` 验收。当前受管队列中的编译、定向运行、Cook 及 trace 均待返回，尚无本任务的双端实测结果或运行退出码。
