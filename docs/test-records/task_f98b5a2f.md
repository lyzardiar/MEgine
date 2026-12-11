# task_f98b5a2f 2D 相对关节禁用夹具与无头界面入口

- `scripts/relative_joint_2d_fixture.py` 将 RJ-06-disabled 的目标 B 碰撞体标为传感器，保留禁用刚体、原始位姿与固定步恢复操作。
- `crates/me-editor/src/headless_relative_joint_2d/ui.rs` 在 16 MiB 栈的后台线程中运行原 Editor 离屏回放，等待回放完成并返回结果。回放用悬停事件展开 Physics 2D 子菜单，用退格事件清空 Transform 数值草稿。通过 Inspector 写入正缩放，再通过 Editor 变换事务设置镜像并校验导引。
- QA 基线记录可通过 `git show 7350364:docs/test-records/task_cb831a8c.md` 查看。修复提交可通过 `git log -1 --format=%H -- crates/me-editor/src/headless_relative_joint_2d/ui.rs` 查询。

## 定向验证

从任务工作树根目录运行。复跑时为 `$fixture` 选用新的暂存目录。原始证据目录为 `G:/work/github/MEgine/tmp/docs-artifacts/task_f98b5a2f/`。

```powershell
$out = 'G:/work/github/MEgine/tmp/docs-artifacts/task_f98b5a2f'
$baseline = 'G:/work/github/MEgine/tmp/shared-release-candidates/2746eca/task_cb831a8c/me-editor.exe'
$fixture = 'tmp/docs-artifacts/task_f98b5a2f/fixture'
python -B scripts/verify-relative-joint-2d.py --stage-only --out $fixture
& $baseline --nographics --verify-relative-joint-2d "$out/editor-physics.json" --relative-joint-project "$fixture/author"
python -B "$out/validate-disabled.py"
& $baseline --nographics --verify-relative-joint-2d-ui "$out/editor-ui-baseline.json" --relative-joint-project "$fixture/author"
cargo build --locked -p me-editor --bin me-editor --message-format=short
& "$env:CARGO_TARGET_DIR/debug/me-editor.exe" --nographics --verify-relative-joint-2d-ui "$out/ui-final/editor-ui.json" --relative-joint-project "$fixture/author"
python -B "$out/validate-ui.py" "$out/ui-final/editor-ui.json"
```

- 夹具布置、源场景固定步探针和独立真值检查各退出 `0`。RJ-06-disabled 的 F0～F4 全部通过。F1 的 A 横坐标为 `0.0 m`（容差 `2e-5 m`），线冲量为 `[0, 0] N·s`，角冲量为 `0 N·m·s`，实心接触数为 `0`。原始报告为 `editor-physics.json`，SHA-256 为 `c9d83e3ab813d0a0bfb58deda7f51348fb0765acf51a6f9dfbbe5249ade79827`。结果摘要见 `editor-physics-truth.log`。
- 冻结基线的无头界面回放退出 `-1073741571`（`0xC00000FD`），见 `editor-ui-baseline.log`。临时副本栈容量隔离试验执行了全部 14 项，8 项通过。6 项失败定位到窄栏菜单输入和 Transform 数值输入，见 `ui-stack-diagnostic/result.json`。
- 第一次 Debug 回放退出 `1`，12 项通过。两档 RJ-UE-06 均检测到 Inspector 将负缩放钳为正值，见 `editor-ui.json`。
- 最终 Debug 构建、无头回放和独立检查各退出 `0`。360 px 和 200 px 的 RJ-UE-01～07 各通过 7 项，实测栏宽通过对应断言。报告 `ui-final/editor-ui.json` 的 SHA-256 为 `c4f1e0adb08a84a8e7c4cacf5150afe51143a755401ea40eebe9d2088881bf61`。Debug Editor 的 SHA-256 为 `84977b0dbfee80598e86649efd0d16397262671b347fba0a25393cc4f1085c9d`。源码指纹、构建日志、退出码和离屏帧均在 `ui-final/`。

## 待批次验证

由 `task_cb831a8c` 在含本修复的共享 Windows Release 候选上复验 RJ 固定步真值、生产 Cook、Player 和两档无头界面回放。Debug 与 Release 候选使用各自的可执行文件指纹和报告。
