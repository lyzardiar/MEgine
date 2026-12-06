# task_7b7976ec · Canvas 本地化 200 px Float 参数行

## 变更与验证范围

- `crates/me-editor/src/localization_ui.rs` 按 `docs/designs/canvas-localization-ue.md` §3.2、§5.2 在窄栏给参数区使用 Inspector 的内容宽度。Float 精度框固定 56 px，值框分配余宽，两框相隔 4 px。词表和词条拾取区保留独立内边距。
- `crates/me-editor/src/localization_actions.rs` 将 Float 精度编辑的事务名称与 §3.4 的参数编辑名称对齐。
- `crates/me-editor/src/headless_localization_routes.rs` 在 880 × 640、200 px Inspector 的现有离屏回放中增加精确几何、真实中心点击、焦点、输入提交、精度边界和单笔撤销断言。
- 上游基线 `tmp/docs-artifacts/task_f08b24e3/10e6bc7/editor/editor_localization.json` 的 `author_routes.float` 记录值框 `[700, 331, 80, 24]`、精度框 `[784, 331, 80, 24]`。

## 复现

在任务工作树运行下列命令。Cargo 使用共享增量目录。

```powershell
cargo run -q -p me-editor -- --nographics --verify-localization-author-routes tmp/docs-artifacts/task_7b7976ec/editor
git diff --check
```

## 实测

- 定向离屏回放退出 `0`，作者入口 9/9 通过，`failures` 为空。最终 `git diff --check` 退出 `0`。首轮编译曾因共用标签函数签名变动退出 `101`，已恢复签名，并在 Float 精度框自己的容器中设置宽度。
- 窗口 880 × 640，Inspector 矩形 `[680, 69, 200, 547]`。值框 `[688, 331, 124, 24]`、精度框 `[816, 331, 56, 24]`。间距 4 px，横向溢出和重叠均为 0 px。
- 值框中心 `[750, 343]`、精度框中心 `[844, 343]` 分别从生产鼠标路由获得焦点。值 `132.25` 和精度 `0`、`6` 均可提交，每次仅新增一笔事务，一次 `Ctrl+Z` 恢复完整绑定。精度 `-1`、`7` 均被拒绝，绑定和撤销／重做深度未变化。
- 原始报告、原帧和命令日志位于主工作区 `tmp/docs-artifacts/task_7b7976ec/editor/`。目录包含 22 张离屏原帧、`command.log` 和 `compile-first-attempt.log`。下列文件已与任务工作树原件逐一核对 SHA-256。

| 文件 | SHA-256 |
| --- | --- |
| `editor_localization.json` | `b94c489d622a844c98251a51191c9b248eb5241ebb9c55e4cf9a1f63ce0bd0ae` |
| `author_float.png` | `2e02668f60c73dbf1ee6bbec930f728a868223a76733c826e8d75aa218f73601` |
| `author_float_precision_6.png` | `c83372fd8672bcfc92d2d433bfe3cee81d0e9cdf3151807a6de1b7e9c86696ee` |

## 待批次验证

共享 Release 下复验作者入口和 UE-LC 相关用例。此次定向回放使用 Debug，产物限于本地证据目录。
