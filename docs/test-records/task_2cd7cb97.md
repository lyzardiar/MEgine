# Animator 覆盖层窄窗保存与骨骼专项

## 合流范围

- `ad0531c` 已合入。`crates/me-editor/src/animator_panel.rs` 将窄窗的页签与 Save 放在首行，图标题与图操作移到第二行。Save 沿用原保存事务与草稿校验。
- `crates/me-editor/src/headless_animator_blend_tree_1d.rs` 与 `crates/me-editor/src/headless_animator_blend_tree_1d/sidebar/override_layer.rs` 支持按宽度回放。每档使用独立工程副本，回执分列作者操作、保存重开、Preview 和 Play。
- `9c8d6fc` 已合入。`scripts/verify-animator-override-layer.py` 生成权重 `0`、`0.25`、`0.5`、`1` 的场景，并对账 Editor 与 Player。`crates/me-scene/src/animation_2d/blend_tree_evidence.rs` 记录 F0 已发布的关节姿态和 Stop 后的实际状态。

## 定向检查

| 命令或检查 | 实际结果 | 退出码 |
| --- | --- | --- |
| `git merge-base --is-ancestor ad0531c HEAD`、`git merge-base --is-ancestor 9c8d6fc HEAD` | 两项提交均可达 | 各 `0` |
| `git diff --check origin/rewrite/v2...HEAD` | 合流差异检查通过 | `0` |
| `python scripts/verify-animator-override-layer.py --prepare tmp/docs-artifacts/task_2cd7cb97/author-project` | 作者回放工程生成，日志为 `prepare-author.log` | `0` |
| `python scripts/verify-animator-override-layer.py --prepare-bone tmp/docs-artifacts/task_2cd7cb97/bone-fixture` | 四个骨骼场景和资产侧车生成，日志为 `prepare-bone.log` | `0` |
| `cargo build --locked -p me-editor --bin me-editor --message-format=short` | 为复测 Save 命中构建单个 Debug Editor。首次写入共享 `target` 的 `pkg-config` 依赖文件时遇到 Windows 路径错误 3，日志为 `editor-debug-build.log` | `101` |
| 同一 Debug 构建命令重试 | `bitflags` 编译时缺少共享 `target` 下的 `libserde_core-37f7faa77b3e3291.rmeta`，日志为 `editor-debug-retry.log` | `101` |
| `& (Join-Path $env:CARGO_TARGET_DIR 'debug/examples/aol_bone_fixture_probe.exe') tmp/docs-artifacts/task_2cd7cb97/bone-fixture tmp/docs-artifacts/task_2cd7cb97/bone-probe` | 复用子单编译的探针，加载本次生成的四个场景，输出 F0 与 Stop 轨迹 | `0` |
| `python -B tmp/docs-artifacts/task_2cd7cb97/check-bone-probe.py tmp/docs-artifacts/task_2cd7cb97` | 使用候选脚本中的同一姿态断言，四案通过。实测角依次为 `170°`、`175°`、`180°`、`−170°`，四案 Stop 后均无关节覆盖 | `0` |

本次原始证据位于 `tmp/docs-artifacts/task_2cd7cb97/`。`bone-probe-verdict.json` SHA-256 为 `f51db9deeb881ad4aaaccfa0bdf41335a64cf28c8080a6a3d23da4969457a724`。Debug 构建日志 SHA-256 依次为 `f2c85b21091eb23b346a1f7669444b27d3a9bd87aec2b8d50b66dcf6d3311b66`、`6dfe89c514f2e597b056c6f6fdfe024a2fa5ea2db7be29070d3c7632534fd560`。

子单回执记录 `me-editor` 单包检查退出 `0`、骨骼定向单测 1 通过。命令与证据见 [窄窗保存](subtask_239250d6.md) 和 [骨骼专项](subtask_a547e584.md)。骨骼探针使用共享运行时，Editor 与 Player 的候选轨迹留待双端验收。

### 返工快检

- 检查源码提交 `8c82163f6577b78f0990e1f133e9d63d123bf000`，开始时工作树干净。
- `cargo check --locked -p me-editor --bin me-editor --message-format=short` 通过受管队列复用 `G:/work/github/MEgine/target`，退出 `0`，Cargo 报告耗时 `2m 27s`。6 条警告均位于任务改动范围外。
- 日志 `tmp/docs-artifacts/task_2cd7cb97/editor-locked-check-8c82163.log`，SHA-256 `62bf7798dc18289b93b9c7fc1d62c09a27ad4994b7f4bef63826be380a15d2ea`。

## QA 候选验证

由 `task_f1ad6e6e` 通过 `candidate-validation` 使用同一冻结 Release 的 Windows Editor 与 Player。以下 `$candidate` 为冻结候选目录的绝对路径，`$out` 为本轮新建回执目录。

```powershell
$out = 'tmp/docs-artifacts/task_2cd7cb97/candidate'
$editor = Join-Path $candidate 'me-editor.exe'
$player = Join-Path $candidate 'me-player.exe'
python scripts/verify-animator-override-layer.py --prepare "$out/author-project"
"prepare exit=$LASTEXITCODE"
foreach ($width in 409, 381, 200) {
    & $editor --nographics --verify-animator-override-layer-authoring "$out/author-single" --project "$out/author-project" --width $width
    "${width}px exit=$LASTEXITCODE"
}
& $editor --nographics --verify-animator-override-layer-authoring "$out/author-all" --project "$out/author-project"
"all exit=$LASTEXITCODE"
python scripts/verify-animator-override-layer.py --bone $editor $player "$out/bone"
"bone exit=$LASTEXITCODE"
```

- 作者验证读取 `author-single/{409,381,200}/verdict.json` 及 `author-all/{409,381,200}/verdict.json`。逐档检查 Save 中心命中、保存重开、Preview 和 Play。200 px 额外核对短视口滚动到目标控件与 Graph 返回。
- 骨骼验证读取 `bone/bone-comparison.json` 及 `bone/{editor,player}/bone-weight-*.json`。四案期望角依次为 `170°`、`175°`、`180°`、`−170°`。同时核对平移、缩放、Stop 后覆盖为空及两个关节恢复绑定姿态。
- 两次 Debug 构建均在共享依赖产物阶段失败，三档作者命令未执行。Release 候选的布局、抓帧及双端对账待上述定向验收。
