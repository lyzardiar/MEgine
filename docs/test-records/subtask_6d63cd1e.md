# subtask_6d63cd1e · 2D 相对关节无头验证

## 变更与入口

- `crates/me-editor/src/headless_relative_joint_2d.rs` 与 `crates/me-player/src/relative_joint_2d_replay.rs` 分派 `--nographics --verify-relative-joint-2d <报告> --relative-joint-project <工程>`。Editor 走场景文档与 Play。Player 从生产构建场景表读取 `.mscene.bin`。
- `crates/me-scene/src/relative_joint_2d_probe.rs` 记录各步的 solver 只读结果、场景路径、实际格式、归档版本、SHA-256 和可执行文件指纹。RJ-08 分别读取真实的旧 RON 与 MSCENE69，重存后交生产 Cook。
- `crates/me-editor/src/headless_relative_joint_2d/ui.rs` 分派 `--nographics --verify-relative-joint-2d-ui <报告> --relative-joint-project <工程>`。在 360／200 px 通过 Editor 应用内事件回放 RJ-UE-01～07，记录控件命中、焦点、诊断、撤销、Scene 投影及 PNG 路径。
- `assets/physics-2d-relative-joint/` 提供三份 UI 作者场景及其 `.meta`。`scripts/relative_joint_2d_fixture.py` 生成 RJ-01～08 场景及其 `.meta` 和 Prefab Variant。`scripts/verify-relative-joint-2d.py` 调用生产 Cook，独立逐步验两端真值，再互比。负例移走 Player 启动二进制并保留同名 RON。

## 本次快检

| 命令或操作 | 退出码 | 实际结果 |
| --- | --- | --- |
| `python -B scripts/verify-relative-joint-2d.py --help` | 0 | 参数解析成功 |
| `python -B scripts/verify-relative-joint-2d.py --stage-only --out tmp/docs-artifacts/subtask_6d63cd1e/stage-local` | 1 | 当前分支尚未合入 archive 的旧 RON 见证，报出缺失路径 |
| `python -B scripts/verify-relative-joint-2d.py --stage-only --legacy-fixtures ../subtask_cc086385/crates/me-scene/tests/fixtures --out tmp/docs-artifacts/subtask_6d63cd1e/stage-verified` | 0 | archive 子单的两份真实旧档均通过固定 SHA-256 检查，夹具已生成 |
| 对生成夹具和 oracle 注入缺步、步号错位和真值偏离 | 0 | 24 个物理场景与 sidecar 配对齐全，三个负例均被拒绝。夹具产物位于 `tmp/docs-artifacts/subtask_6d63cd1e/fixture-check/` |
| 对 Player 报告注入 RON 启动来源 | 0 | oracle 拒绝并给出 `player: wrong startup` |
| 对新增 Rust 模块执行 `rustfmt --edition 2024 --emit stdout <文件>` | 0 | Rust 语法解析通过 |
| `npm run check:asset-meta` | 0 | 仓库 152 个受支持资产无缺失和错误。另检查本单三份 UI 场景和配套 `.meta` 已暂存 |
| `git diff --cached --check` | 0 | 暂存差异通过。`git diff --cached --name-status -- docs` 仅列出本记录 |
| `cargo check -p me-editor -p me-player --message-format=short` | 待返回 | 已进入受管队列。当前分支基线 `7a2642d` 缺 solver 报告及相对关节归档字段，需在合入版本重跑 |

## 同一 Windows Release 候选待验

合入 solver、archive、作者态实现和本任务后，使用同目录的 `me-editor.exe`、`me-cli.exe`、`me-player.exe` 执行：

```powershell
python -B scripts/verify-relative-joint-2d.py --candidate <候选目录> --commit <候选提交> --out tmp/docs-artifacts/subtask_6d63cd1e/<新目录>
```

实际固定步、Prefab 重映射、旧档重存及重 Cook、Player 缺二进制和双栏宽的离屏结果待该批次验证。该命令按阶段保存 JSON、日志和运行退出码。UI 回放覆盖主要交互路径。规格还要求补测跨场景、冻结及提交时消失的拾取拒绝，目标槽位复用和 Play 缺句柄，以及失焦错误反馈与 Scene 点重合、穿过导引的拖动。作者子单当前的 Inspector 姿态读取取矩阵 X 轴角度，负 X 缩放时可能翻转角度。RJ-UE-06 用负 X 缩放后投影仍一致作为回归判定。运行结果与原始产物均留在 `tmp/docs-artifacts/`。
